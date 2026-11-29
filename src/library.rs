//! Background services of the album (1.0): the import pool (metadata + previews of new photos),
//! the preview loader (cached JPEGs → pixels for textures), the source loader (the full original for
//! the Lab, decoded off the UI thread) and the file check (missing photos). Each one is a small pool
//! of threads fed by a queue the UI can reorder, so whatever is on screen is always done first.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

use image::RgbaImage;
use uuid::Uuid;

use crate::imageio::SourceImage;
use crate::ingest::{self, PhotoMeta};

// MARK: - Cache layout

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Base thumbnail (unedited, `THUMB_SIDE`).
    Thumb,
    /// Base preview (unedited, `PREVIEW_SIDE`).
    Preview,
    /// Thumbnail with the photo's edits.
    EditedThumb,
    /// Preview with the photo's edits.
    EditedPreview,
}

impl Kind {
    fn dir(&self) -> &'static str {
        match self {
            Kind::Thumb => "t",
            Kind::Preview => "p",
            Kind::EditedThumb => "et",
            Kind::EditedPreview => "ep",
        }
    }
    pub fn is_thumb(&self) -> bool { matches!(self, Kind::Thumb | Kind::EditedThumb) }
}

/// `<album> Previews/<kind>/<2 hex>/<id>.jpg`
pub fn cache_path(root: &Path, kind: Kind, id: Uuid) -> PathBuf {
    let s = id.simple().to_string();
    root.join(kind.dir()).join(&s[..2]).join(format!("{s}.jpg"))
}

pub fn write_cache(root: &Path, kind: Kind, id: Uuid, img: &RgbaImage) -> bool {
    let p = cache_path(root, kind, id);
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let q = if kind.is_thumb() { 80 } else { 84 };
    let bytes = ingest::encode_jpeg(img, q);
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &p).is_ok()
}

pub fn remove_cache(root: &Path, id: Uuid) {
    for k in [Kind::Thumb, Kind::Preview, Kind::EditedThumb, Kind::EditedPreview] {
        let _ = std::fs::remove_file(cache_path(root, k, id));
    }
}

fn workers(n_min: usize, n_max: usize) -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(1).clamp(n_min, n_max)
}

// MARK: - Priority queue shared by the pools

struct Queue<J> {
    jobs: VecDeque<J>,
    /// Ids to take first (most important first).
    urgent: Vec<Uuid>,
    closed: bool,
}

struct Shared<J> {
    q: Mutex<Queue<J>>,
    cv: Condvar,
}

impl<J> Shared<J> {
    fn new() -> Arc<Shared<J>> { Arc::new(Shared { q: Mutex::new(Queue { jobs: VecDeque::new(), urgent: vec![], closed: false }), cv: Condvar::new() }) }
    fn lock(&self) -> std::sync::MutexGuard<'_, Queue<J>> { self.q.lock().unwrap_or_else(|e| e.into_inner()) }
}

fn take<J>(s: &Shared<J>, id_of: impl Fn(&J) -> Uuid, lifo: bool) -> Option<J> {
    let mut q = s.lock();
    loop {
        if q.closed {
            return None;
        }
        if !q.jobs.is_empty() {
            // urgent ids first, in order
            while let Some(u) = q.urgent.first().copied() {
                if let Some(i) = q.jobs.iter().position(|j| id_of(j) == u) {
                    q.urgent.remove(0);
                    return q.jobs.remove(i);
                }
                q.urgent.remove(0);
            }
            return if lifo { q.jobs.pop_back() } else { q.jobs.pop_front() };
        }
        q = s.cv.wait(q).unwrap_or_else(|e| e.into_inner());
    }
}

// MARK: - Import pool

pub struct IngestJob {
    pub id: Uuid,
    pub path: PathBuf,
    /// Previews folder of the album.
    pub root: PathBuf,
}

pub enum IngestResult {
    Done { id: Uuid, meta: PhotoMeta, thumb: RgbaImage },
    Failed { id: Uuid, missing: bool, error: String },
}

pub struct IngestPool {
    shared: Arc<Shared<IngestJob>>,
    pub results: Receiver<IngestResult>,
    pending: Arc<AtomicUsize>,
    /// Jobs queued since the pool was last idle (for the progress bar).
    pub batch_total: usize,
    queued: HashSet<Uuid>,
}

impl IngestPool {
    pub fn start(repaint: egui::Context) -> IngestPool {
        let shared = Shared::<IngestJob>::new();
        let (tx, results) = channel();
        let pending = Arc::new(AtomicUsize::new(0));
        // RAW previews are mostly disk reads: a few threads keep a hard disk busy without thrashing it
        for i in 0..workers(2, 6) {
            let (s, tx, p, r) = (shared.clone(), tx.clone(), pending.clone(), repaint.clone());
            let _ = std::thread::Builder::new().name(format!("effector-import-{i}")).spawn(move || {
                while let Some(job) = take(&s, |j: &IngestJob| j.id, false) {
                    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_ingest(&job))).unwrap_or_else(|_| IngestResult::Failed {
                        id: job.id,
                        missing: false,
                        error: "crash".into(),
                    });
                    let _ = tx.send(res);
                    p.fetch_sub(1, Ordering::Relaxed);
                    r.request_repaint();
                }
            });
        }
        IngestPool { shared, results, pending, batch_total: 0, queued: HashSet::new() }
    }

    pub fn push(&mut self, jobs: Vec<IngestJob>) {
        if self.pending() == 0 {
            self.batch_total = 0;
            self.queued.clear();
        }
        let jobs: Vec<IngestJob> = jobs.into_iter().filter(|j| self.queued.insert(j.id)).collect();
        if jobs.is_empty() {
            return;
        }
        self.batch_total += jobs.len();
        self.pending.fetch_add(jobs.len(), Ordering::Relaxed);
        let mut q = self.shared.lock();
        q.jobs.extend(jobs);
        drop(q);
        self.shared.cv.notify_all();
    }

    /// These photos (on screen) are imported next.
    pub fn prioritize(&self, ids: &[Uuid]) {
        if self.pending() == 0 {
            return;
        }
        let mut q = self.shared.lock();
        q.urgent = ids.to_vec();
    }

    pub fn pending(&self) -> usize { self.pending.load(Ordering::Relaxed) }
    pub fn done_ack(&mut self, id: Uuid) { self.queued.remove(&id); }

    /// Drops every queued job (another album opened).
    pub fn clear(&mut self) {
        let mut q = self.shared.lock();
        let n = q.jobs.len();
        q.jobs.clear();
        q.urgent.clear();
        drop(q);
        self.pending.fetch_sub(n.min(self.pending()), Ordering::Relaxed);
        self.queued.clear();
        self.batch_total = 0;
    }
}

impl Drop for IngestPool {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.cv.notify_all();
    }
}

fn run_ingest(job: &IngestJob) -> IngestResult {
    if !job.path.exists() {
        return IngestResult::Failed { id: job.id, missing: true, error: "missing".into() };
    }
    match ingest::ingest(&job.path) {
        Ok(r) => {
            write_cache(&job.root, Kind::Preview, job.id, &r.preview);
            write_cache(&job.root, Kind::Thumb, job.id, &r.thumb);
            IngestResult::Done { id: job.id, meta: r.meta, thumb: r.thumb }
        }
        Err(e) => IngestResult::Failed { id: job.id, missing: false, error: e },
    }
}

// MARK: - Preview loader (cached JPEGs)

pub struct LoadJob {
    pub id: Uuid,
    pub kind: Kind,
    pub path: PathBuf,
}

pub struct Loaded {
    pub id: Uuid,
    pub kind: Kind,
    pub image: Option<RgbaImage>,
}

pub struct Loader {
    thumbs: Arc<Shared<LoadJob>>,
    big: Arc<Shared<LoadJob>>,
    pub results: Receiver<Loaded>,
}

impl Loader {
    pub fn start(repaint: egui::Context) -> Loader {
        let thumbs = Shared::<LoadJob>::new();
        let big = Shared::<LoadJob>::new();
        let (tx, results) = channel();
        let spawn = |s: Arc<Shared<LoadJob>>, tx: Sender<Loaded>, r: egui::Context, name: String, lifo: bool| {
            let _ = std::thread::Builder::new().name(name).spawn(move || {
                while let Some(j) = take(&s, |j: &LoadJob| j.id, lifo) {
                    let image = ingest::decode_cached(&j.path);
                    let _ = tx.send(Loaded { id: j.id, kind: j.kind, image });
                    r.request_repaint();
                }
            });
        };
        // thumbnails: newest request first (what was just scrolled into view)
        for i in 0..workers(2, 4) {
            spawn(thumbs.clone(), tx.clone(), repaint.clone(), format!("effector-thumbs-{i}"), true);
        }
        for i in 0..2 {
            spawn(big.clone(), tx.clone(), repaint.clone(), format!("effector-previews-{i}"), false);
        }
        Loader { thumbs, big, results }
    }

    pub fn load(&self, job: LoadJob) {
        let s = if job.kind.is_thumb() { &self.thumbs } else { &self.big };
        let mut q = s.lock();
        if job.kind.is_thumb() && q.jobs.len() > 600 {
            // scrolled far away: forget the oldest requests
            q.jobs.drain(..200);
        }
        q.jobs.push_back(job);
        drop(q);
        s.cv.notify_one();
    }

    /// Previews wanted right now (the loupe photo and its neighbours, in order).
    pub fn prioritize_big(&self, ids: &[Uuid]) { self.big.lock().urgent = ids.to_vec(); }


    pub fn clear(&self) {
        self.thumbs.lock().jobs.clear();
        self.big.lock().jobs.clear();
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        for s in [&self.thumbs, &self.big] {
            s.lock().closed = true;
            s.cv.notify_all();
        }
    }
}

// MARK: - Source loader (full originals for the Lab)

pub struct SourceJob {
    pub id: Uuid,
    pub path: PathBuf,
    pub name: String,
}

pub struct SourceLoaded {
    pub id: Uuid,
    pub result: Result<Arc<SourceImage>, String>,
}

pub struct SourceLoader {
    shared: Arc<Shared<SourceJob>>,
    pub results: Receiver<SourceLoaded>,
    pub in_flight: HashSet<Uuid>,
}

impl SourceLoader {
    pub fn start(repaint: egui::Context) -> SourceLoader {
        let shared = Shared::<SourceJob>::new();
        let (tx, results) = channel();
        // two threads: the photo you open and the neighbour being prefetched decode side by side
        for i in 0..2 {
            let (s, tx, r) = (shared.clone(), tx.clone(), repaint.clone());
            let _ = std::thread::Builder::new().name(format!("effector-source-{i}")).spawn(move || {
                while let Some(j) = take(&s, |j: &SourceJob| j.id, false) {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let data = std::fs::read(&j.path).map_err(|e| e.to_string())?;
                        SourceImage::load_data(Arc::new(data), &j.name).map(Arc::new)
                    }))
                    .unwrap_or_else(|_| Err("crash".into()));
                    let _ = tx.send(SourceLoaded { id: j.id, result });
                    r.request_repaint();
                }
            });
        }
        SourceLoader { shared, results, in_flight: HashSet::new() }
    }

    /// Loads a photo; `urgent` puts it before every prefetch.
    pub fn load(&mut self, job: SourceJob, urgent: bool) {
        if !self.in_flight.insert(job.id) {
            if urgent {
                self.shared.lock().urgent.insert(0, job.id);
            }
            return;
        }
        let mut q = self.shared.lock();
        if urgent {
            q.urgent.insert(0, job.id);
        }
        q.jobs.push_back(job);
        drop(q);
        self.shared.cv.notify_one();
    }

    /// Drops queued prefetches that are no longer neighbours.
    pub fn retain(&mut self, keep: &HashSet<Uuid>) {
        let mut q = self.shared.lock();
        let before: HashSet<Uuid> = q.jobs.iter().map(|j| j.id).collect();
        q.jobs.retain(|j| keep.contains(&j.id));
        let after: HashSet<Uuid> = q.jobs.iter().map(|j| j.id).collect();
        drop(q);
        for id in before.difference(&after) {
            self.in_flight.remove(id);
        }
    }
}

impl Drop for SourceLoader {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.cv.notify_all();
    }
}

// MARK: - File check

/// Checks in the background which photos are missing on disk; answers once with the full list.
pub fn check_files(list: Vec<(Uuid, PathBuf)>, repaint: egui::Context) -> Receiver<Vec<Uuid>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        use rayon::prelude::*;
        let missing: Vec<Uuid> = list.par_iter().filter(|(_, p)| !p.exists()).map(|(id, _)| *id).collect();
        let _ = tx.send(missing);
        repaint.request_repaint();
    });
    rx
}

/// Every file under `dir` by lowercased name (for relinking photos that moved around).
pub fn index_folder(dir: &Path) -> std::collections::HashMap<String, Vec<PathBuf>> {
    let mut out: std::collections::HashMap<String, Vec<PathBuf>> = Default::default();
    for p in ingest::collect_photos(&[dir.to_path_buf()]) {
        if let Some(n) = p.file_name() {
            out.entry(n.to_string_lossy().to_lowercase()).or_default().push(p);
        }
    }
    out
}
