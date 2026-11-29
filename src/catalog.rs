//! Albums (1.0): EFFECTOR's catalogs, modelled on Lightroom Classic's `.lrcat`. One SQLite file
//! holds, for every photo, where its file is, what the Gallery knows about it (EXIF), its edits and
//! their history, flags / stars / color labels, virtual copies and collections. The photos stay where
//! they are: paths inside the album's folder tree (or next to it, `../00 - BRUTAS/…`) are stored
//! relative to the album, so copying the whole job folder to another disk keeps every link working.
//! Previews live in `<name> Previews/` next to the album, backups in `<name> Backups/`.
//!
//! Writes go through one background thread (WAL journal, batched transactions), so the UI never
//! waits for the disk; reads that happen later (the undo history of a photo) use a second connection.

use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::ingest::PhotoMeta;

pub const EXT: &str = "album";
/// Format version written in the album (`meta.version`); older albums are migrated on open.
pub const VERSION: i64 = 1;
/// Undo steps of each photo kept in the album.
pub const HISTORY_KEEP: usize = 40;
const BACKUPS_KEEP: usize = 6;

/// One photo (or virtual copy) as stored.
#[derive(Clone, Debug, Default)]
pub struct PhotoRow {
    pub id: Uuid,
    /// Path as stored: relative to the album folder with `/` separators, or absolute.
    pub path: String,
    pub file_name: String,
    pub file_size: u64,
    /// Modification time of the file when imported (seconds since 1970).
    pub mtime: i64,
    /// Import time (naive local seconds, see `ingest::naive_secs`).
    pub imported: i64,
    pub meta: PhotoMeta,
    /// Virtual copies point to their master photo (which owns the base previews).
    pub master: Option<Uuid>,
    pub copy_name: String,
    /// `DocumentState` JSON.
    pub state: String,
    /// Base previews: 0 none yet, 1 from the file (embedded JPEG for RAW), 2 EFFECTOR's own develop.
    pub previews: u8,
    /// Hash of the edits the edited previews were made from (0 = none).
    pub edit_hash: u64,
    /// Import order (ties in sorting).
    pub seq: i64,
    // mirrors of the state, for queries / future Lightroom catalog matching
    pub flag: i64,
    pub rating: i64,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    pub id: Uuid,
    pub parent: Option<Uuid>,
    pub name: String,
    /// A collection set (a folder of collections) instead of a collection of photos.
    pub is_set: bool,
    pub sort: i64,
}

pub struct AlbumData {
    pub photos: Vec<PhotoRow>,
    pub collections: Vec<Collection>,
    /// (collection, photo) in the collection's order.
    pub members: Vec<(Uuid, Uuid)>,
}

pub enum Op {
    Photos(Vec<PhotoRow>),
    /// State (+ flag/rating/label mirrors) and history of one photo.
    State { id: Uuid, state: String, history: Option<String>, flag: i64, rating: i64, label: String },
    Previews { id: Uuid, previews: u8 },
    EditHash { id: Uuid, hash: u64 },
    Path { id: Uuid, path: String },
    Delete(Vec<Uuid>),
    Collection(Collection),
    DeleteCollection(Uuid),
    /// Replaces the members of a collection.
    Members { collection: Uuid, photos: Vec<Uuid> },
    Meta(String, String),
    Backup,
    Flush(Sender<()>),
}

pub struct Album {
    pub path: PathBuf,
    pub dir: PathBuf,
    pub name: String,
    tx: Option<Sender<Op>>,
    thread: Option<JoinHandle<()>>,
    reader: Option<Connection>,
}

impl Drop for Album {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn open_conn(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    c.pragma_update(None, "foreign_keys", "OFF")?;
    Ok(c)
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS photos (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    file_name TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    mtime INTEGER NOT NULL DEFAULT 0,
    imported INTEGER NOT NULL DEFAULT 0,
    width INTEGER NOT NULL DEFAULT 0,
    height INTEGER NOT NULL DEFAULT 0,
    taken INTEGER NOT NULL DEFAULT 0,
    camera TEXT NOT NULL DEFAULT '',
    lens TEXT NOT NULL DEFAULT '',
    iso INTEGER NOT NULL DEFAULT 0,
    aperture REAL NOT NULL DEFAULT 0,
    shutter REAL NOT NULL DEFAULT 0,
    focal REAL NOT NULL DEFAULT 0,
    bias REAL NOT NULL DEFAULT 0,
    master TEXT,
    copy_name TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT '{}',
    history TEXT,
    previews INTEGER NOT NULL DEFAULT 0,
    edit_hash INTEGER NOT NULL DEFAULT 0,
    seq INTEGER NOT NULL DEFAULT 0,
    flag INTEGER NOT NULL DEFAULT 0,
    rating INTEGER NOT NULL DEFAULT 0,
    label TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS photos_path ON photos(path);
CREATE TABLE IF NOT EXISTS collections (
    id TEXT PRIMARY KEY,
    parent TEXT,
    name TEXT NOT NULL,
    is_set INTEGER NOT NULL DEFAULT 0,
    sort INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS collection_photos (
    collection TEXT NOT NULL,
    photo TEXT NOT NULL,
    sort INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (collection, photo)
);
";

fn uuid(s: &str) -> Uuid { Uuid::parse_str(s).unwrap_or_else(|_| Uuid::new_v4()) }

impl Album {
    pub fn previews_dir(&self) -> PathBuf { self.dir.join(format!("{} Previews", self.name)) }

    /// Creates a new, empty album at `path` (`<folder>/<name>.album`).
    pub fn create(path: &Path) -> Result<Album, String> {
        if path.exists() {
            return Err(crate::l10n::tr("An album with this name already exists here."));
        }
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let c = open_conn(path).map_err(|e| e.to_string())?;
        c.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        c.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('version', ?1)", params![VERSION.to_string()]).map_err(|e| e.to_string())?;
        c.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('app', 'EFFECTOR')", []).map_err(|e| e.to_string())?;
        c.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('created', ?1)", params![crate::ingest::now_secs().to_string()]).map_err(|e| e.to_string())?;
        drop(c);
        let (a, _) = Album::open(path)?;
        Ok(a)
    }

    /// Opens an album and reads everything in it.
    pub fn open(path: &Path) -> Result<(Album, AlbumData), String> {
        let c = open_conn(path).map_err(|e| e.to_string())?;
        c.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        let version: i64 = c
            .query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| r.get::<_, String>(0))
            .optional()
            .map_err(|e| e.to_string())?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if version > VERSION {
            return Err(crate::l10n::tr("This album was made by a newer version of EFFECTOR. Update the app to open it."));
        }
        if version < VERSION {
            c.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('version', ?1)", params![VERSION.to_string()]).map_err(|e| e.to_string())?;
        }
        let data = read_all(&c).map_err(|e| e.to_string())?;
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Album".into());
        let (tx, rx) = channel::<Op>();
        let backups = dir.join(format!("{name} Backups"));
        let thread = std::thread::Builder::new()
            .name("effector-album".into())
            .spawn(move || writer(c, rx, backups))
            .map_err(|e| e.to_string())?;
        let reader = open_conn(path).ok();
        Ok((Album { path: path.to_path_buf(), dir, name, tx: Some(tx), thread: Some(thread), reader }, data))
    }

    pub fn send(&self, op: Op) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(op);
        }
    }

    /// Waits until every write sent so far is on disk.
    pub fn flush(&self) {
        let (tx, rx) = channel();
        self.send(Op::Flush(tx));
        let _ = rx.recv_timeout(std::time::Duration::from_secs(30));
    }

    /// The saved undo history of a photo (oldest first).
    pub fn history(&self, id: Uuid) -> Vec<crate::model::DocumentState> {
        let Some(c) = &self.reader else { return vec![] };
        let s: Option<Option<String>> = c.query_row("SELECT history FROM photos WHERE id = ?1", params![id.to_string()], |r| r.get(0)).optional().ok().flatten();
        s.flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
    }

    /// Absolute path of a stored path.
    pub fn resolve(&self, stored: &str) -> PathBuf { resolve(&self.dir, stored) }
    /// Stored form of an absolute path.
    pub fn store(&self, abs: &Path) -> String { store(&self.dir, abs) }
}

pub fn resolve(dir: &Path, stored: &str) -> PathBuf {
    let p = Path::new(stored);
    if p.is_absolute() || stored.starts_with("\\\\") || (stored.len() > 1 && stored.as_bytes()[1] == b':') {
        return PathBuf::from(stored);
    }
    let mut out = dir.to_path_buf();
    for part in stored.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            x => out.push(x),
        }
    }
    out
}

/// Relative to `dir` (with `..` as needed) when both are on the same drive, else absolute.
pub fn store(dir: &Path, abs: &Path) -> String {
    match relative(dir, abs) {
        Some(r) => r,
        None => abs.to_string_lossy().to_string(),
    }
}

fn relative(dir: &Path, abs: &Path) -> Option<String> {
    let a: Vec<Component> = dir.components().collect();
    let b: Vec<Component> = abs.components().collect();
    // must share the root (same drive / volume)
    let root = |c: &[Component]| c.iter().take_while(|x| matches!(x, Component::Prefix(_) | Component::RootDir)).map(|x| x.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    if root(&a) != root(&b) || root(&a).is_empty() {
        return None;
    }
    let eq = |x: &Component, y: &Component| {
        if cfg!(windows) { x.as_os_str().to_string_lossy().to_lowercase() == y.as_os_str().to_string_lossy().to_lowercase() } else { x == y }
    };
    let mut i = 0;
    while i < a.len() && i < b.len() && eq(&a[i], &b[i]) {
        i += 1;
    }
    let ups = a.len() - i;
    // more than 3 levels up is not a "job folder" layout: keep it absolute
    if ups > 3 {
        return None;
    }
    let mut parts: Vec<String> = std::iter::repeat_n("..".to_string(), ups).collect();
    parts.extend(b[i..].iter().map(|c| c.as_os_str().to_string_lossy().to_string()));
    Some(parts.join("/"))
}

fn read_all(c: &Connection) -> rusqlite::Result<AlbumData> {
    let mut st = c.prepare(
        "SELECT id, path, file_name, file_size, mtime, imported, width, height, taken, camera, lens, iso, aperture, shutter, focal, bias,
                master, copy_name, state, previews, edit_hash, seq, flag, rating, label FROM photos ORDER BY seq",
    )?;
    let photos = st
        .query_map([], |r| {
            Ok(PhotoRow {
                id: uuid(&r.get::<_, String>(0)?),
                path: r.get(1)?,
                file_name: r.get(2)?,
                file_size: r.get::<_, i64>(3)? as u64,
                mtime: r.get(4)?,
                imported: r.get(5)?,
                meta: PhotoMeta {
                    width: r.get::<_, i64>(6)? as u32,
                    height: r.get::<_, i64>(7)? as u32,
                    taken: r.get(8)?,
                    camera: r.get(9)?,
                    lens: r.get(10)?,
                    iso: r.get::<_, i64>(11)? as u32,
                    aperture: r.get::<_, f64>(12)? as f32,
                    shutter: r.get::<_, f64>(13)? as f32,
                    focal: r.get::<_, f64>(14)? as f32,
                    bias: r.get::<_, f64>(15)? as f32,
                },
                master: r.get::<_, Option<String>>(16)?.map(|s| uuid(&s)),
                copy_name: r.get(17)?,
                state: r.get(18)?,
                previews: r.get::<_, i64>(19)?.clamp(0, 9) as u8,
                edit_hash: r.get::<_, i64>(20)? as u64,
                seq: r.get(21)?,
                flag: r.get(22)?,
                rating: r.get(23)?,
                label: r.get(24)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut st = c.prepare("SELECT id, parent, name, is_set, sort FROM collections ORDER BY sort, name")?;
    let collections = st
        .query_map([], |r| {
            Ok(Collection {
                id: uuid(&r.get::<_, String>(0)?),
                parent: r.get::<_, Option<String>>(1)?.map(|s| uuid(&s)),
                name: r.get(2)?,
                is_set: r.get::<_, i64>(3)? != 0,
                sort: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut st = c.prepare("SELECT collection, photo FROM collection_photos ORDER BY collection, sort")?;
    let members = st.query_map([], |r| Ok((uuid(&r.get::<_, String>(0)?), uuid(&r.get::<_, String>(1)?))))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(AlbumData { photos, collections, members })
}

fn put_photo(tx: &rusqlite::Transaction, p: &PhotoRow) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO photos (id, path, file_name, file_size, mtime, imported, width, height, taken, camera, lens, iso, aperture, shutter, focal, bias,
                             master, copy_name, state, previews, edit_hash, seq, flag, rating, label)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25)
         ON CONFLICT(id) DO UPDATE SET path=?2, file_name=?3, file_size=?4, mtime=?5, imported=?6, width=?7, height=?8, taken=?9, camera=?10,
             lens=?11, iso=?12, aperture=?13, shutter=?14, focal=?15, bias=?16, master=?17, copy_name=?18, state=?19, previews=?20,
             edit_hash=?21, seq=?22, flag=?23, rating=?24, label=?25",
        params![
            p.id.to_string(),
            p.path,
            p.file_name,
            p.file_size as i64,
            p.mtime,
            p.imported,
            p.meta.width as i64,
            p.meta.height as i64,
            p.meta.taken,
            p.meta.camera,
            p.meta.lens,
            p.meta.iso as i64,
            p.meta.aperture as f64,
            p.meta.shutter as f64,
            p.meta.focal as f64,
            p.meta.bias as f64,
            p.master.map(|m| m.to_string()),
            p.copy_name,
            p.state,
            p.previews as i64,
            p.edit_hash as i64,
            p.seq,
            p.flag,
            p.rating,
            p.label,
        ],
    )?;
    Ok(())
}

fn apply(tx: &rusqlite::Transaction, op: &Op) -> rusqlite::Result<()> {
    match op {
        Op::Photos(list) => {
            for p in list {
                put_photo(tx, p)?;
            }
        }
        Op::State { id, state, history, flag, rating, label } => {
            match history {
                Some(h) => tx.execute(
                    "UPDATE photos SET state = ?2, history = ?3, flag = ?4, rating = ?5, label = ?6 WHERE id = ?1",
                    params![id.to_string(), state, h, flag, rating, label],
                )?,
                None => tx.execute("UPDATE photos SET state = ?2, flag = ?3, rating = ?4, label = ?5 WHERE id = ?1", params![id.to_string(), state, flag, rating, label])?,
            };
        }
        Op::Previews { id, previews } => {
            tx.execute("UPDATE photos SET previews = ?2 WHERE id = ?1", params![id.to_string(), *previews as i64])?;
        }
        Op::EditHash { id, hash } => {
            tx.execute("UPDATE photos SET edit_hash = ?2 WHERE id = ?1", params![id.to_string(), *hash as i64])?;
        }
        Op::Path { id, path } => {
            tx.execute("UPDATE photos SET path = ?2 WHERE id = ?1", params![id.to_string(), path])?;
        }
        Op::Delete(ids) => {
            for id in ids {
                tx.execute("DELETE FROM photos WHERE id = ?1", params![id.to_string()])?;
                tx.execute("DELETE FROM collection_photos WHERE photo = ?1", params![id.to_string()])?;
            }
        }
        Op::Collection(c) => {
            tx.execute(
                "INSERT INTO collections (id, parent, name, is_set, sort) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET parent = ?2, name = ?3, is_set = ?4, sort = ?5",
                params![c.id.to_string(), c.parent.map(|p| p.to_string()), c.name, c.is_set as i64, c.sort],
            )?;
        }
        Op::DeleteCollection(id) => {
            tx.execute("DELETE FROM collections WHERE id = ?1", params![id.to_string()])?;
            tx.execute("DELETE FROM collection_photos WHERE collection = ?1", params![id.to_string()])?;
        }
        Op::Members { collection, photos } => {
            tx.execute("DELETE FROM collection_photos WHERE collection = ?1", params![collection.to_string()])?;
            for (i, p) in photos.iter().enumerate() {
                tx.execute(
                    "INSERT OR REPLACE INTO collection_photos (collection, photo, sort) VALUES (?1, ?2, ?3)",
                    params![collection.to_string(), p.to_string(), i as i64],
                )?;
            }
        }
        Op::Meta(k, v) => {
            tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)", params![k, v])?;
        }
        Op::Backup | Op::Flush(_) => {}
    }
    Ok(())
}

fn writer(mut c: Connection, rx: Receiver<Op>, backups: PathBuf) {
    while let Ok(first) = rx.recv() {
        // batch everything that is already waiting into one transaction
        let mut ops = vec![first];
        while let Ok(op) = rx.try_recv() {
            ops.push(op);
        }
        let mut acks = vec![];
        let mut backup = false;
        let r = (|| -> rusqlite::Result<()> {
            let tx = c.transaction()?;
            for op in &ops {
                apply(&tx, op)?;
            }
            tx.commit()
        })();
        if let Err(e) = r {
            crate::settings::log_error(&format!("album write failed: {e}"));
        }
        for op in ops {
            match op {
                Op::Flush(a) => acks.push(a),
                Op::Backup => backup = true,
                _ => {}
            }
        }
        if backup {
            make_backup(&c, &backups);
        }
        for a in acks {
            let _ = a.send(());
        }
    }
    // closing: fold the WAL back into the album file
    let _ = c.pragma_update(None, "wal_checkpoint", "TRUNCATE");
}

fn make_backup(c: &Connection, dir: &Path) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let (y, mo, d, h, mi, _) = crate::ingest::civil(crate::ingest::now_secs());
    let stem = dir.file_name().map(|n| n.to_string_lossy().replace(" Backups", "")).unwrap_or_else(|| "Album".into());
    let path = dir.join(format!("{stem} {y:04}-{mo:02}-{d:02} {h:02}{mi:02}.{EXT}"));
    if path.exists() {
        return;
    }
    let p = path.to_string_lossy().to_string();
    if let Err(e) = c.execute("VACUUM INTO ?1", params![p]) {
        crate::settings::log_error(&format!("album backup failed: {e}"));
        return;
    }
    // keep the newest few
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == EXT).unwrap_or(false)).collect();
        files.sort();
        while files.len() > BACKUPS_KEEP {
            let f = files.remove(0);
            let _ = std::fs::remove_file(f);
        }
    }
}

/// Last backup time of an album (`meta.backup`), to back up once a day on open.
pub fn read_meta(path: &Path, key: &str) -> Option<String> {
    let c = Connection::open(path).ok()?;
    c.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get(0)).optional().ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_folder_paths_are_relative() {
        let dir = if cfg!(windows) { PathBuf::from(r"E:\Fotos\Job\01 - CATALOGO") } else { PathBuf::from("/Volumes/E/Fotos/Job/01 - CATALOGO") };
        let photo = dir.parent().unwrap().join("00 - BRUTAS").join("R62_0001.CR3");
        let s = store(&dir, &photo);
        assert_eq!(s, "../00 - BRUTAS/R62_0001.CR3");
        assert_eq!(resolve(&dir, &s), photo);
        // the same job on another disk
        let moved = if cfg!(windows) { PathBuf::from(r"F:\Arquivo\Job\01 - CATALOGO") } else { PathBuf::from("/Volumes/SSD/Job/01 - CATALOGO") };
        assert_eq!(resolve(&moved, &s), moved.parent().unwrap().join("00 - BRUTAS").join("R62_0001.CR3"));
    }

    #[test]
    fn far_paths_stay_absolute() {
        if cfg!(windows) {
            let dir = PathBuf::from(r"E:\a\b\c\d\e");
            let other = PathBuf::from(r"C:\x\y.jpg");
            assert_eq!(store(&dir, &other), r"C:\x\y.jpg");
            assert_eq!(resolve(&dir, r"C:\x\y.jpg"), other);
        }
    }

    #[test]
    fn album_round_trip() {
        let dir = std::env::temp_dir().join(format!("effector-album-test-{}", Uuid::new_v4()));
        let path = dir.join("Teste.album");
        let a = Album::create(&path).unwrap();
        let id = Uuid::new_v4();
        a.send(Op::Photos(vec![PhotoRow { id, path: "x.jpg".into(), file_name: "x.jpg".into(), state: "{}".into(), ..Default::default() }]));
        let cid = Uuid::new_v4();
        a.send(Op::Collection(Collection { id: cid, parent: None, name: "Melhores".into(), is_set: false, sort: 0 }));
        a.send(Op::Members { collection: cid, photos: vec![id] });
        a.send(Op::State { id, state: "{\"rating\":3}".into(), history: Some("[]".into()), flag: 1, rating: 3, label: "red".into() });
        a.flush();
        drop(a);
        let (_a, data) = Album::open(&path).unwrap();
        assert_eq!(data.photos.len(), 1);
        assert_eq!(data.photos[0].rating, 3);
        assert_eq!(data.collections[0].name, "Melhores");
        assert_eq!(data.members, vec![(cid, id)]);
        drop(_a);
        let _ = std::fs::remove_dir_all(dir);
    }
}
