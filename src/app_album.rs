//! Album side of the app state (1.0): Gallery / Lab modules, the sorted and filtered view, import,
//! previews and thumbnails, collections, virtual copies, relinking and saving to the album.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use uuid::Uuid;

use super::*;
use crate::catalog::{self, Album, Collection, Op, PhotoRow};
use crate::library::{self, IngestJob, IngestResult, Kind, LoadJob, SourceJob};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Module {
    #[default]
    Gallery,
    Lab,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GalleryView {
    #[default]
    Grid,
    Loupe,
}

/// What the Gallery shows.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum SourceSel {
    #[default]
    All,
    /// A folder and its subfolders.
    Folder(PathBuf),
    Collection(Uuid),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Captured,
    FileName,
    Imported,
    Rating,
    Flag,
    Label,
    Camera,
    Lens,
    FileType,
    Edited,
}

impl SortKey {
    pub const ALL: [SortKey; 10] = [
        SortKey::Captured,
        SortKey::FileName,
        SortKey::Imported,
        SortKey::Rating,
        SortKey::Flag,
        SortKey::Label,
        SortKey::Camera,
        SortKey::Lens,
        SortKey::FileType,
        SortKey::Edited,
    ];
    pub fn id(&self) -> &'static str {
        match self {
            SortKey::Captured => "captured",
            SortKey::FileName => "name",
            SortKey::Imported => "imported",
            SortKey::Rating => "rating",
            SortKey::Flag => "flag",
            SortKey::Label => "label",
            SortKey::Camera => "camera",
            SortKey::Lens => "lens",
            SortKey::FileType => "type",
            SortKey::Edited => "edited",
        }
    }
    pub fn from_id(s: &str) -> SortKey { SortKey::ALL.iter().copied().find(|k| k.id() == s).unwrap_or(SortKey::Captured) }
    pub fn label(&self) -> &'static str {
        match self {
            SortKey::Captured => "Capture Time",
            SortKey::FileName => "File Name",
            SortKey::Imported => "Import Order",
            SortKey::Rating => "Rating",
            SortKey::Flag => "Pick",
            SortKey::Label => "Color Label",
            SortKey::Camera => "Camera",
            SortKey::Lens => "Lens",
            SortKey::FileType => "File Type",
            SortKey::Edited => "Edit Status",
        }
    }
}

/// Columns of the metadata filter (Lightroom's Library Filter).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetaField {
    Date,
    Camera,
    Lens,
    Orientation,
    Focal,
    Iso,
    Aperture,
    Shutter,
    FileType,
    Label,
}

impl MetaField {
    pub const ALL: [MetaField; 10] = [
        MetaField::Date,
        MetaField::Camera,
        MetaField::Lens,
        MetaField::Orientation,
        MetaField::Focal,
        MetaField::Iso,
        MetaField::Aperture,
        MetaField::Shutter,
        MetaField::FileType,
        MetaField::Label,
    ];
    pub fn id(&self) -> &'static str {
        match self {
            MetaField::Date => "date",
            MetaField::Camera => "camera",
            MetaField::Lens => "lens",
            MetaField::Orientation => "orientation",
            MetaField::Focal => "focal",
            MetaField::Iso => "iso",
            MetaField::Aperture => "aperture",
            MetaField::Shutter => "shutter",
            MetaField::FileType => "type",
            MetaField::Label => "label",
        }
    }
    pub fn from_id(s: &str) -> Option<MetaField> { MetaField::ALL.iter().copied().find(|k| k.id() == s) }
    pub fn label(&self) -> &'static str {
        match self {
            MetaField::Date => "Date",
            MetaField::Camera => "Camera",
            MetaField::Lens => "Lens",
            MetaField::Orientation => "Orientation",
            MetaField::Focal => "Focal Length",
            MetaField::Iso => "ISO",
            MetaField::Aperture => "Aperture",
            MetaField::Shutter => "Shutter Speed",
            MetaField::FileType => "File Type",
            MetaField::Label => "Color Label",
        }
    }
    /// The value of a photo in this column ("" = unknown).
    pub fn value(&self, d: &DocSlot) -> String {
        let m = &d.meta;
        match self {
            MetaField::Date => {
                if m.taken == 0 {
                    String::new()
                } else {
                    let (y, mo, dd, ..) = crate::ingest::civil(m.taken);
                    format!("{y:04}-{mo:02}-{dd:02}")
                }
            }
            MetaField::Camera => m.camera.clone(),
            MetaField::Lens => m.lens.clone(),
            MetaField::Orientation => match m.orientation() {
                crate::ingest::Orientation::Landscape => "landscape".into(),
                crate::ingest::Orientation::Portrait => "portrait".into(),
                crate::ingest::Orientation::Square => "square".into(),
                crate::ingest::Orientation::Unknown => String::new(),
            },
            MetaField::Focal => m.focal_text(),
            MetaField::Iso => m.iso_text(),
            MetaField::Aperture => m.aperture_text(),
            MetaField::Shutter => m.shutter_text(),
            MetaField::FileType => d.ext().to_uppercase(),
            MetaField::Label => if d.state.label.is_empty() { "none".into() } else { d.state.label.clone() },
        }
    }
    /// Numeric order for the value list (None = alphabetical).
    pub fn order(&self, d: &DocSlot) -> f64 {
        let m = &d.meta;
        match self {
            MetaField::Focal => m.focal as f64,
            MetaField::Iso => m.iso as f64,
            MetaField::Aperture => m.aperture as f64,
            MetaField::Shutter => m.shutter as f64,
            MetaField::Label => LABELS.iter().position(|l| l.0 == d.state.label).map(|p| p as f64).unwrap_or(99.0),
            _ => 0.0,
        }
    }
    pub fn numeric(&self) -> bool { matches!(self, MetaField::Focal | MetaField::Iso | MetaField::Aperture | MetaField::Shutter | MetaField::Label) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MetaColumn {
    pub field: MetaField,
    /// Selected values (empty = all). For dates a year "2026" or month "2026-08" selects everything in it.
    pub selected: BTreeSet<String>,
}

impl MetaColumn {
    pub fn matches(&self, v: &str) -> bool {
        if self.selected.is_empty() {
            return true;
        }
        if self.field == MetaField::Date {
            self.selected.iter().any(|s| if s.is_empty() { v.is_empty() } else { v.starts_with(s.as_str()) })
        } else {
            self.selected.contains(v)
        }
    }
}

/// Library filter shared by the Gallery and the Lab filmstrip.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryFilter {
    pub text: String,
    /// Show-only toggles: picked / unflagged / rejected (none on = all).
    pub picked: bool,
    pub unflagged: bool,
    pub rejected: bool,
    pub stars: Option<u8>,
    pub op: StarOp,
    /// Color labels to show ("none" = without a label; empty = all).
    pub labels: BTreeSet<String>,
    /// Only edited (Some(true)) / unedited (Some(false)).
    pub edited: Option<bool>,
    /// Virtual copies only.
    pub copies: bool,
    pub columns: Vec<MetaColumn>,
    /// The metadata columns are applied (and shown).
    pub metadata_on: bool,
}

impl Default for LibraryFilter {
    fn default() -> Self {
        let cols = settings::get().filter_columns;
        let mut fields: Vec<MetaField> = cols.iter().filter_map(|c| MetaField::from_id(c)).collect();
        if fields.len() != 4 {
            fields = vec![MetaField::Date, MetaField::Camera, MetaField::Lens, MetaField::Orientation];
        }
        LibraryFilter {
            text: String::new(),
            picked: false,
            unflagged: false,
            rejected: false,
            stars: None,
            op: StarOp::Gte,
            labels: BTreeSet::new(),
            edited: None,
            copies: false,
            columns: fields.into_iter().map(|field| MetaColumn { field, selected: BTreeSet::new() }).collect(),
            metadata_on: false,
        }
    }
}

impl LibraryFilter {
    pub fn attributes_active(&self) -> bool {
        self.picked || self.unflagged || self.rejected || self.stars.is_some() || !self.labels.is_empty() || self.edited.is_some() || self.copies
    }
    pub fn metadata_active(&self) -> bool { self.metadata_on && self.columns.iter().any(|c| !c.selected.is_empty()) }
    pub fn is_active(&self) -> bool { self.attributes_active() || self.metadata_active() || !self.text.trim().is_empty() }

    /// Clears every filter, keeping which columns are shown.
    pub fn clear(&mut self) {
        let cols: Vec<MetaColumn> = self.columns.iter().map(|c| MetaColumn { field: c.field, selected: BTreeSet::new() }).collect();
        let on = self.metadata_on;
        *self = LibraryFilter { columns: cols, metadata_on: on, ..LibraryFilter::default() };
    }

    pub fn passes_attributes(&self, d: &DocSlot) -> bool {
        let s = &d.state;
        if self.picked || self.unflagged || self.rejected {
            let ok = (self.picked && s.flag) || (self.rejected && s.reject) || (self.unflagged && !s.flag && !s.reject);
            if !ok {
                return false;
            }
        }
        if let Some(v) = self.stars {
            let r = s.rating;
            let ok = match self.op {
                StarOp::Lte => r <= v,
                StarOp::Lt => r < v,
                StarOp::Eq => r == v,
                StarOp::Gt => r > v,
                StarOp::Gte => r >= v,
            };
            if !ok {
                return false;
            }
        }
        if !self.labels.is_empty() {
            let key = if s.label.is_empty() { "none" } else { s.label.as_str() };
            if !self.labels.contains(key) {
                return false;
            }
        }
        if let Some(e) = self.edited {
            if s.is_edited() != e {
                return false;
            }
        }
        if self.copies && d.master.is_none() {
            return false;
        }
        true
    }

    pub fn passes_text(&self, d: &DocSlot) -> bool {
        let t = self.text.trim().to_lowercase();
        if t.is_empty() {
            return true;
        }
        let hay = format!(
            "{} {} {} {} {}",
            d.file_name,
            d.copy_name,
            d.meta.camera,
            d.meta.lens,
            d.file_path.as_ref().and_then(|p| p.parent()).map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
        )
        .to_lowercase();
        t.split_whitespace().all(|w| hay.contains(w))
    }

}

/// Color labels: id, name, color.
pub const LABELS: [(&str, &str, [u8; 3]); 5] = [
    ("red", "Red", [228, 72, 72]),
    ("yellow", "Yellow", [232, 196, 52]),
    ("green", "Green", [86, 186, 92]),
    ("blue", "Blue", [72, 132, 232]),
    ("purple", "Purple", [160, 98, 220]),
];

pub fn label_name(id: &str) -> &'static str {
    match id {
        "red" => "Red Label",
        "yellow" => "Yellow Label",
        "green" => "Green Label",
        "blue" => "Blue Label",
        "purple" => "Purple Label",
        _ => "No Label",
    }
}

pub fn label_color(id: &str) -> Option<egui::Color32> { LABELS.iter().find(|l| l.0 == id).map(|l| egui::Color32::from_rgb(l.2[0], l.2[1], l.2[2])) }

/// Thumbnails are drawn much smaller than they are: mipmaps keep them smooth.
pub fn thumb_options() -> egui::TextureOptions { egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR } }

/// Results of album work done on other threads.
pub enum AlbumMsg {
    /// Files found by an import: (path, size, mtime).
    Found(Vec<(PathBuf, u64, i64)>),
    /// EFFECTOR's own develop of a RAW was written as its base preview.
    Developed(Uuid),
    /// Photos found again after "Locate…".
    Relinked { moved: Vec<(Uuid, PathBuf)>, still_missing: usize },
    /// The full-size picture of the loupe (embedded JPEG of a RAW, or the decoded file).
    Full(Uuid, Option<image::RgbaImage>),
}

/// Grid thumbnail sizes (cell width in points).
pub const GRID_MIN: f64 = 90.0;
pub const GRID_MAX: f64 = 460.0;

impl AppState {
    // MARK: - Lookup

    pub fn idx(&self, id: Uuid) -> Option<usize> {
        match self.index.get(&id) {
            Some(&i) if self.docs.get(i).map(|d| d.id == id).unwrap_or(false) => Some(i),
            _ => self.docs.iter().position(|d| d.id == id),
        }
    }
    pub fn slot(&self, id: Uuid) -> Option<&DocSlot> { self.idx(id).map(|i| &self.docs[i]) }
    pub fn slot_mut(&mut self, id: Uuid) -> Option<&mut DocSlot> { self.idx(id).map(move |i| &mut self.docs[i]) }

    pub(super) fn push_doc(&mut self, d: DocSlot) {
        self.index.insert(d.id, self.docs.len());
        self.docs.push(d);
        self.mark_view_dirty();
    }

    pub(super) fn reindex(&mut self) { self.index = self.docs.iter().enumerate().map(|(i, d)| (d.id, i)).collect(); }

    /// The photo the current module is on.
    pub fn current_id(&self) -> Option<Uuid> { if self.module == Module::Lab { self.active_id.or(self.focus) } else { self.focus.or(self.active_id) } }
    pub fn current_doc(&self) -> Option<&DocSlot> { self.current_id().and_then(|id| self.slot(id)) }

    /// Photos an action applies to: the selection, or the current photo.
    pub fn target_photos(&self) -> HashSet<Uuid> {
        if self.strip_selection.is_empty() { self.current_id().into_iter().collect() } else { self.strip_selection.clone() }
    }

    pub fn has_album(&self) -> bool { self.album.is_some() }
    pub fn album_name(&self) -> Option<String> { self.album.as_ref().map(|a| a.name.clone()) }

    // MARK: - View (source + filters + sort)

    pub fn mark_view_dirty(&mut self) { self.view_dirty = true; }

    /// After flags / stars / labels changed: only matters when the filter or sort looks at them.
    pub fn mark_view_dirty_soft(&mut self) {
        if self.filter.attributes_active() || self.filter.metadata_active() || matches!(self.sort, SortKey::Rating | SortKey::Flag | SortKey::Label | SortKey::Edited) {
            self.view_dirty = true;
        } else {
            // the counts of the label column may still change
            self.view_dirty |= self.filter.metadata_on && self.filter.columns.iter().any(|c| c.field == MetaField::Label);
        }
    }

    pub fn set_filter(&mut self, f: LibraryFilter) {
        if f != self.filter {
            let cols: Vec<String> = f.columns.iter().map(|c| c.field.id().to_string()).collect();
            if cols != settings::get().filter_columns {
                settings::update(|s| s.filter_columns = cols);
            }
            self.filter = f;
            self.mark_view_dirty();
        }
    }

    pub fn set_sort(&mut self, k: SortKey, desc: bool) {
        if k != self.sort || desc != self.sort_desc {
            self.sort = k;
            self.sort_desc = desc;
            settings::update(|s| {
                s.gallery_sort = k.id().into();
                s.gallery_sort_desc = desc;
            });
            self.mark_view_dirty();
            self.scroll_to_focus = true;
        }
    }

    pub fn set_source(&mut self, s: SourceSel) {
        if s != self.source_sel {
            self.source_sel = s;
            self.mark_view_dirty();
        }
    }

    fn in_source(&self, d: &DocSlot, members: Option<&HashSet<Uuid>>) -> bool {
        match &self.source_sel {
            SourceSel::All => true,
            SourceSel::Folder(f) => d.file_path.as_ref().map(|p| p.starts_with(f)).unwrap_or(false),
            SourceSel::Collection(_) => members.map(|m| m.contains(&d.id)).unwrap_or(false),
        }
    }

    pub fn ensure_view(&mut self) {
        if self.view_dirty {
            self.rebuild_view();
        }
    }

    fn rebuild_view(&mut self) {
        self.view_dirty = false;
        self.view_gen += 1;
        let members: Option<HashSet<Uuid>> = match &self.source_sel {
            SourceSel::Collection(c) => Some(self.members.get(c).map(|m| m.iter().copied().collect()).unwrap_or_default()),
            _ => None,
        };
        let f = self.filter.clone();
        let ncols = f.columns.len();
        // docs in the source that pass attributes + text (before the metadata columns)
        let base: Vec<usize> = (0..self.docs.len())
            .filter(|&i| {
                let d = &self.docs[i];
                self.in_source(d, members.as_ref()) && f.passes_attributes(d) && f.passes_text(d)
            })
            .collect();
        // cascading column counts: each column counts the photos the columns before it let through
        let mut counts: Vec<Vec<(String, usize)>> = vec![];
        let mut pass: Vec<usize> = base.clone();
        for ci in 0..ncols {
            let col = &f.columns[ci];
            let mut m: HashMap<String, (usize, f64)> = HashMap::new();
            for &i in &pass {
                let d = &self.docs[i];
                let v = col.field.value(d);
                if col.field == MetaField::Date && !v.is_empty() {
                    for key in [&v[..4], &v[..7]] {
                        m.entry(key.to_string()).or_insert((0, 0.0)).0 += 1;
                    }
                }
                let o = col.field.order(d);
                let e = m.entry(v).or_insert((0, o));
                e.0 += 1;
            }
            let mut list: Vec<(String, usize, f64)> = m.into_iter().map(|(k, (n, o))| (k, n, o)).collect();
            if col.field.numeric() {
                list.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));
            } else {
                list.sort_by(|a, b| (a.0.is_empty(), a.0.to_lowercase()).cmp(&(b.0.is_empty(), b.0.to_lowercase())));
            }
            counts.push(list.into_iter().map(|(k, n, _)| (k, n)).collect());
            if f.metadata_on && !col.selected.is_empty() {
                pass.retain(|&i| col.matches(&col.field.value(&self.docs[i])));
            }
        }
        self.column_counts = counts;
        let mut ids: Vec<usize> = pass;
        // sort
        let master_seq: HashMap<Uuid, i64> = self.docs.iter().map(|d| (d.id, d.seq)).collect();
        let key = self.sort;
        let docs = &self.docs;
        let tie = |d: &DocSlot| (d.master.and_then(|m| master_seq.get(&m).copied()).unwrap_or(d.seq), d.master.is_some(), d.imported, d.id);
        ids.sort_by(|&a, &b| {
            let (x, y) = (&docs[a], &docs[b]);
            use std::cmp::Ordering;
            let primary = match key {
                SortKey::Captured => {
                    let t = |d: &DocSlot| if d.meta.taken != 0 { d.meta.taken } else { d.mtime };
                    t(x).cmp(&t(y))
                }
                SortKey::FileName => natural_cmp(&x.file_name, &y.file_name),
                SortKey::Imported => (x.imported, x.seq).cmp(&(y.imported, y.seq)),
                SortKey::Rating => y.state.rating.cmp(&x.state.rating),
                SortKey::Flag => y.state.flag_value().cmp(&x.state.flag_value()),
                SortKey::Label => {
                    let l = |d: &DocSlot| LABELS.iter().position(|l| l.0 == d.state.label).unwrap_or(99);
                    l(x).cmp(&l(y))
                }
                SortKey::Camera => x.meta.camera.to_lowercase().cmp(&y.meta.camera.to_lowercase()),
                SortKey::Lens => x.meta.lens.to_lowercase().cmp(&y.meta.lens.to_lowercase()),
                SortKey::FileType => x.ext().cmp(&y.ext()),
                SortKey::Edited => y.state.is_edited().cmp(&x.state.is_edited()),
            };
            let o = if primary == Ordering::Equal { tie(x).cmp(&tie(y)) } else { primary };
            if self.sort_desc { o.reverse() } else { o }
        });
        let old = std::mem::take(&mut self.view);
        self.view = ids.into_iter().map(|i| self.docs[i].id).collect();
        // the focused photo left the view (filtered out): move to its neighbour
        if let Some(f) = self.focus {
            if !self.view.contains(&f) && !self.view.is_empty() {
                let pos = old.iter().position(|x| *x == f).unwrap_or(0);
                let set: HashSet<Uuid> = self.view.iter().copied().collect();
                let next = old[pos..].iter().chain(old[..pos].iter().rev()).find(|x| set.contains(x)).copied();
                if self.module == Module::Gallery {
                    self.focus = next.or(self.view.first().copied());
                    if let Some(n) = self.focus {
                        if self.strip_selection.contains(&f) && self.strip_selection.len() <= 1 {
                            self.strip_selection = [n].into_iter().collect();
                        }
                    }
                }
            }
        }
        if self.focus.is_none() {
            self.focus = self.view.first().copied();
        }
        self.rebuild_folders();
    }

    fn rebuild_folders(&mut self) {
        let mut m: HashMap<PathBuf, (usize, usize)> = HashMap::new();
        for d in &self.docs {
            if d.master.is_some() {
                continue;
            }
            if let Some(p) = d.file_path.as_ref().and_then(|p| p.parent()) {
                let e = m.entry(p.to_path_buf()).or_insert((0, 0));
                e.0 += 1;
                if d.missing {
                    e.1 += 1;
                }
            }
        }
        let mut v: Vec<(PathBuf, usize, usize)> = m.into_iter().map(|(p, (n, x))| (p, n, x)).collect();
        v.sort_by(|a, b| natural_cmp(&a.0.to_string_lossy(), &b.0.to_string_lossy()));
        self.folder_counts = v;
    }

    /// The photo `delta` places away from `from` in the view.
    pub fn step_from(&self, from: Option<Uuid>, delta: i64) -> Option<Uuid> {
        if self.view.is_empty() {
            return None;
        }
        let Some(pos) = from.and_then(|f| self.view.iter().position(|x| *x == f)) else { return self.view.first().copied() };
        let n = self.view.len() as i64;
        let p = (pos as i64 + delta).clamp(0, n - 1) as usize;
        if p == pos { None } else { Some(self.view[p]) }
    }

    /// Moves the Gallery (or the Lab) to a photo.
    pub fn set_focus(&mut self, id: Uuid, select: bool) {
        self.focus = Some(id);
        if select {
            self.strip_selection = [id].into_iter().collect();
            self.grid_anchor = Some(id);
        }
        self.scroll_to_focus = true;
        if self.module == Module::Lab {
            self.activate(id);
        }
    }

    /// Photos next to the active one in the view (`n` on each side, nearest first).
    pub fn neighbours(&self, n: usize) -> Vec<Uuid> {
        let Some(a) = self.active_id else { return vec![] };
        let Some(pos) = self.view.iter().position(|x| *x == a) else { return vec![] };
        let mut out = vec![];
        for k in 1..=n {
            if pos + k < self.view.len() {
                out.push(self.view[pos + k]);
            }
            if pos >= k {
                out.push(self.view[pos - k]);
            }
        }
        out
    }

    // MARK: - Modules

    pub fn show_grid(&mut self) {
        self.leave_lab();
        self.module = Module::Gallery;
        self.gallery_view = GalleryView::Grid;
        self.scroll_to_focus = true;
    }

    pub fn show_loupe(&mut self) {
        self.leave_lab();
        if self.focus.is_none() {
            self.focus = self.view.first().copied();
        }
        self.module = Module::Gallery;
        self.gallery_view = GalleryView::Loupe;
    }

    pub fn show_lab(&mut self) {
        let target = self.focus.filter(|f| self.slot(*f).is_some()).or(self.view.first().copied());
        let Some(id) = target else {
            self.flash(&tr("Import photos first"));
            return;
        };
        self.module = Module::Lab;
        if self.presenting {
            self.presenting = false;
        }
        self.activate(id);
    }

    fn leave_lab(&mut self) {
        if self.module != Module::Lab {
            return;
        }
        if self.is_cropping {
            self.commit_crop();
        }
        self.show_effect_browser = false;
        self.show_command_palette = false;
        self.set_preview_layers(None);
        if let Some(a) = self.active_id {
            self.focus = Some(a);
            if self.slot(a).map(|d| d.state.is_edited() && d.edit_hash != d.state.hash_value()).unwrap_or(false) && !self.edit_pending.contains(&a) {
                self.make_strip_thumb(a);
            }
        }
        self.save_session(false);
    }

    pub fn grid_size_step(&mut self, dir: i32) {
        let g = settings::get().grid_size;
        let n = (g * if dir > 0 { 1.18 } else { 1.0 / 1.18 }).clamp(GRID_MIN, GRID_MAX);
        settings::update(|s| s.grid_size = n);
        self.scroll_to_focus = true;
    }

    // MARK: - Pictures (thumbnails, previews, originals)

    /// Asks for the grid / filmstrip thumbnail of a photo (call for the photos on screen).
    pub fn want_thumb(&mut self, id: Uuid) {
        let frame = self.frame;
        let Some(i) = self.idx(id) else { return };
        self.docs[i].thumb_frame = frame;
        if self.docs[i].thumb.is_some() || self.thumb_pending.contains(&id) {
            return;
        }
        let Some(root) = self.album.as_ref().map(|a| a.previews_dir()) else { return };
        let d = &self.docs[i];
        let base = d.base_id();
        let base_ready = self.slot(base).map(|b| b.previews > 0).unwrap_or(false);
        if d.state.is_edited() {
            let hash = d.state.hash_value();
            let p = library::cache_path(&root, Kind::EditedThumb, id);
            if d.edit_hash == hash && p.exists() {
                self.thumb_pending.insert(id);
                self.loader.load(LoadJob { id, kind: Kind::EditedThumb, path: p });
                return;
            }
            if base_ready && !self.edit_pending.contains(&id) {
                self.make_strip_thumb(id);
            }
        }
        if base_ready {
            self.thumb_pending.insert(id);
            self.loader.load(LoadJob { id, kind: Kind::Thumb, path: library::cache_path(&root, Kind::Thumb, base) });
        }
    }

    /// Asks for the big preview of a photo (loupe, Lab placeholder).
    pub fn want_big(&mut self, id: Uuid) {
        let frame = self.frame;
        let Some(root) = self.album.as_ref().map(|a| a.previews_dir()) else { return };
        let Some(d) = self.slot(id) else { return };
        let base = d.base_id();
        let edited = d.state.is_edited();
        let kind = if edited && d.edit_hash == d.state.hash_value() && !self.edit_pending.contains(&id) { Kind::EditedPreview } else { Kind::Preview };
        if let Some(b) = self.big.get_mut(&id) {
            b.2 = frame;
            if b.0 == kind {
                return;
            }
        }
        if self.big_pending.contains(&(id, kind)) {
            return;
        }
        let base_ready = self.slot(base).map(|b| b.previews > 0).unwrap_or(false);
        if !base_ready {
            return;
        }
        let path = if kind == Kind::EditedPreview { library::cache_path(&root, kind, id) } else { library::cache_path(&root, kind, base) };
        self.big_pending.insert((id, kind));
        self.loader.load(LoadJob { id, kind, path });
    }

    pub fn big_texture(&self, id: Uuid) -> Option<&egui::TextureHandle> { self.big.get(&id).map(|b| &b.1) }

    /// Starts decoding the original of a photo (urgent = the one the Lab waits for).
    pub(super) fn request_source(&mut self, id: Uuid, urgent: bool) {
        let Some(d) = self.slot(id) else { return };
        if d.source.is_some() {
            return;
        }
        // virtual copies share their master's decoded pixels
        if let Some(src) = d.master.and_then(|m| self.slot(m)).and_then(|m| m.source.clone()) {
            if let Some(d) = self.slot_mut(id) {
                d.source = Some(src);
            }
            if Some(id) == self.active_id {
                self.finish_activation(id);
            }
            return;
        }
        let Some(path) = d.file_path.clone() else { return };
        let name = d.file_name.clone();
        let key = d.base_id();
        self.sources.load(SourceJob { id: key, path, name }, urgent);
    }

    pub(super) fn prefetch_neighbours(&mut self) {
        let n = self.neighbours(1);
        let mut keep: HashSet<Uuid> = n.iter().filter_map(|id| self.slot(*id).map(|d| d.base_id())).collect();
        keep.extend(self.active_id.and_then(|a| self.slot(a).map(|d| d.base_id())));
        self.sources.retain(&keep);
        if self.module == Module::Lab {
            for id in n {
                self.request_source(id, false);
                self.want_big(id);
            }
        }
    }

    /// Writes EFFECTOR's develop of a RAW (decoded in the Lab) as its base previews.
    pub(super) fn store_developed_previews(&mut self, id: Uuid) {
        let (Some(root), Some(src)) = (self.album.as_ref().map(|a| a.previews_dir()), self.slot(id).and_then(|d| d.source.clone())) else { return };
        if let Some(d) = self.slot_mut(id) {
            d.previews = 2;
        }
        let tx = self.album_tx.clone();
        let repaint = self.ctx.clone();
        std::thread::spawn(move || {
            let (px, w, h) = src.rgba8_thumbnail(crate::ingest::PREVIEW_SIDE as usize * 2);
            let Some(img) = image::RgbaImage::from_raw(w as u32, h as u32, px) else { return };
            let preview = crate::ingest::downscale(&img, crate::ingest::PREVIEW_SIDE);
            let thumb = crate::ingest::downscale(&preview, crate::ingest::THUMB_SIDE);
            if library::write_cache(&root, Kind::Preview, id, &preview) && library::write_cache(&root, Kind::Thumb, id, &thumb) {
                let _ = tx.send(AlbumMsg::Developed(id));
                repaint.request_repaint();
            }
        });
    }

    /// Canvas placeholder while the Lab's original decodes.
    pub fn placeholder(&mut self) -> Option<egui::TextureId> {
        let id = self.active_id?;
        self.want_big(id);
        self.big.get(&id).map(|b| b.1.id()).or_else(|| self.slot(id).and_then(|d| d.thumb.as_ref().map(|t| t.id())))
    }

    pub fn is_loading_source(&self) -> bool {
        self.active_id.and_then(|a| self.slot(a)).map(|d| d.source.is_none() && !d.missing).unwrap_or(false)
    }

    // MARK: - Tick

    pub(super) fn tick_album(&mut self, ctx: &egui::Context) {
        self.caps_lock = caps_lock_on();
        let now = Instant::now();
        // album work done on other threads
        while let Ok(m) = self.album_rx.try_recv() {
            match m {
                AlbumMsg::Found(files) => self.add_found(files),
                AlbumMsg::Developed(id) => {
                    if let Some(a) = &self.album {
                        a.send(Op::Previews { id, previews: 2 });
                    }
                    let copies: Vec<Uuid> = self.docs.iter().filter(|d| d.id == id || d.master == Some(id)).map(|d| d.id).collect();
                    for c in copies {
                        if let Some(d) = self.slot_mut(c) {
                            if d.thumb_kind == Some(Kind::Thumb) {
                                d.thumb = None;
                                d.thumb_kind = None;
                            }
                        }
                        if self.big.get(&c).map(|b| b.0 == Kind::Preview).unwrap_or(false) {
                            self.big.remove(&c);
                        }
                        self.thumb_pending.remove(&c);
                    }
                }
                AlbumMsg::Relinked { moved, still_missing } => self.apply_relink(moved, still_missing),
                AlbumMsg::Full(id, img) => {
                    if self.loupe_full_pending == Some(id) {
                        self.loupe_full_pending = None;
                        if let Some(img) = img {
                            let (w, h) = (img.width() as usize, img.height() as usize);
                            let tex = ctx.load_texture(format!("full-{id}"), egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw()), egui::TextureOptions::LINEAR);
                            self.loupe_full = Some((id, tex));
                        }
                    }
                }
            }
        }
        // import results
        let mut rows: Vec<Uuid> = vec![];
        let mut got = 0;
        while let Ok(r) = self.ingest.results.try_recv() {
            got += 1;
            match r {
                IngestResult::Done { id, meta, thumb } => {
                    self.ingest.done_ack(id);
                    let (w, h) = (thumb.width() as usize, thumb.height() as usize);
                    let tex = ctx.load_texture(format!("t-{id}"), egui::ColorImage::from_rgba_unmultiplied([w, h], thumb.as_raw()), thumb_options());
                    let copies: Vec<Uuid> = self.docs.iter().filter(|d| d.id == id || d.master == Some(id)).map(|d| d.id).collect();
                    for c in copies {
                        let edited = {
                            let Some(d) = self.slot_mut(c) else { continue };
                            d.meta = meta.clone();
                            d.previews = d.previews.max(1);
                            d.missing = false;
                            d.failed = false;
                            if !d.state.is_edited() {
                                d.thumb = Some(tex.clone());
                                d.thumb_kind = Some(Kind::Thumb);
                            }
                            d.state.is_edited()
                        };
                        self.thumb_pending.remove(&c);
                        if edited {
                            self.make_strip_thumb(c);
                        }
                    }
                    rows.push(id);
                }
                IngestResult::Failed { id, missing, error } => {
                    self.ingest.done_ack(id);
                    if let Some(d) = self.slot_mut(id) {
                        if missing {
                            d.missing = true;
                        } else {
                            d.failed = true;
                        }
                    }
                    if !missing {
                        settings::log_error(&format!("import failed: {error}"));
                    }
                }
            }
        }
        if got > 0 {
            if let Some(a) = &self.album {
                let list: Vec<PhotoRow> = rows.iter().filter_map(|id| self.slot(*id)).map(|d| self.row(d)).collect();
                if !list.is_empty() {
                    a.send(Op::Photos(list));
                }
            }
            // the metadata columns count the new values; sorting waits for the end of the batch
            if self.filter.metadata_on {
                self.view_dirty = true;
            }
        }
        let pending = self.ingest.pending();
        if pending > 0 {
            let total = self.ingest.batch_total.max(pending);
            self.import_progress = Some((total - pending, total));
            ctx.request_repaint_after(Duration::from_millis(250));
        } else if self.import_progress.is_some() {
            self.import_progress = None;
            if self.import_resort {
                self.import_resort = false;
                self.mark_view_dirty();
                self.scroll_to_focus = true;
            }
        }
        // cached pictures decoded
        while let Ok(l) = self.loader.results.try_recv() {
            match l.kind {
                Kind::Thumb | Kind::EditedThumb => {
                    self.thumb_pending.remove(&l.id);
                    match l.image {
                        Some(img) => {
                            let (w, h) = (img.width() as usize, img.height() as usize);
                            let tex = ctx.load_texture(format!("t-{}", l.id), egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw()), thumb_options());
                            if let Some(d) = self.slot_mut(l.id) {
                                // an edited render that landed meanwhile wins over the base thumbnail
                                if !(l.kind == Kind::Thumb && d.thumb_kind == Some(Kind::EditedThumb)) {
                                    d.thumb = Some(tex);
                                    d.thumb_kind = Some(l.kind);
                                }
                            }
                        }
                        None => self.cache_lost(l.id, l.kind),
                    }
                }
                Kind::Preview | Kind::EditedPreview => {
                    self.big_pending.remove(&(l.id, l.kind));
                    match l.image {
                        Some(img) => {
                            let (w, h) = (img.width() as usize, img.height() as usize);
                            let tex = ctx.load_texture(format!("b-{}", l.id), egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw()), egui::TextureOptions::LINEAR);
                            let keep = match self.big.get(&l.id) {
                                Some(b) => !(b.0 == Kind::EditedPreview && l.kind == Kind::Preview),
                                None => true,
                            };
                            if keep {
                                self.big.insert(l.id, (l.kind, tex, self.frame));
                            }
                        }
                        None => self.cache_lost(l.id, l.kind),
                    }
                }
            }
        }
        // edited previews rendered
        while let Ok(r) = self.edit_thumbs.results.try_recv() {
            if let ThumbResult::Strip { doc, rgba, w, h, hash, written } = r {
                self.edit_pending.remove(&doc);
                let tex = ctx.load_texture(format!("e-{doc}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), thumb_options());
                let current = self.slot(doc).map(|d| d.state.is_edited() && d.state.hash_value() == hash).unwrap_or(false);
                if let Some(d) = self.slot_mut(doc) {
                    d.thumb = Some(tex);
                    d.thumb_kind = Some(Kind::EditedThumb);
                    if written && current {
                        d.edit_hash = hash;
                    }
                }
                if written && current {
                    if let Some(a) = &self.album {
                        a.send(Op::EditHash { id: doc, hash });
                    }
                    // the loupe / placeholder reloads with the edits
                    if self.big.get(&doc).map(|b| b.0 == Kind::Preview || b.0 == Kind::EditedPreview).unwrap_or(false) {
                        if let Some(b) = self.big.get_mut(&doc) {
                            b.0 = Kind::Preview;
                        }
                        self.big_pending.remove(&(doc, Kind::EditedPreview));
                    }
                }
            }
        }
        // decoded originals
        while let Ok(r) = self.sources.results.try_recv() {
            self.sources.in_flight.remove(&r.id);
            let targets: Vec<Uuid> = self.docs.iter().filter(|d| d.base_id() == r.id).map(|d| d.id).collect();
            match r.result {
                Ok(src) => {
                    for t in &targets {
                        if let Some(d) = self.slot_mut(*t) {
                            d.source = Some(src.clone());
                            d.missing = false;
                        }
                    }
                    if let Some(a) = self.active_id.filter(|a| targets.contains(a)) {
                        self.finish_activation(a);
                    }
                    // a neighbour that is no longer near the active photo is dropped again
                    let keep: HashSet<Uuid> = self.neighbours(1).into_iter().chain(self.active_id).collect();
                    if !targets.iter().any(|t| keep.contains(t)) {
                        for t in &targets {
                            if let Some(d) = self.slot_mut(*t) {
                                d.source = None;
                            }
                        }
                    }
                }
                Err(e) => {
                    let missing = self.slot(r.id).and_then(|d| d.file_path.clone()).map(|p| !p.exists()).unwrap_or(true);
                    for t in &targets {
                        if let Some(d) = self.slot_mut(*t) {
                            d.missing |= missing;
                        }
                    }
                    if self.active_id.map(|a| targets.contains(&a)).unwrap_or(false) {
                        if missing {
                            self.flash(&tr("The original file is missing: use Locate in the Gallery to find it"));
                        } else {
                            self.alert(&tr("Could not open file"), &e);
                        }
                    }
                    if missing {
                        self.rebuild_folders();
                    }
                }
            }
        }
        // missing-file check
        if let Some(rx) = &self.missing_rx {
            if let Ok(list) = rx.try_recv() {
                self.missing_rx = None;
                let set: HashSet<Uuid> = list.into_iter().collect();
                for d in self.docs.iter_mut() {
                    d.missing = set.contains(&d.base_id());
                }
                self.rebuild_folders();
                if !set.is_empty() {
                    self.flash(&trf("%d photos are missing: use Locate in Folders", &[&set.len()]));
                }
            }
        }
        // keep GPU memory in check: drop thumbnails not drawn lately, keep a few big previews
        if self.frame % 90 == 0 {
            let with: Vec<(u64, usize)> = self.docs.iter().enumerate().filter(|(_, d)| d.thumb.is_some()).map(|(i, d)| (d.thumb_frame, i)).collect();
            if with.len() > 900 {
                let mut w = with;
                w.sort();
                for &(_, i) in w.iter().take(w.len() - 600) {
                    self.docs[i].thumb = None;
                    self.docs[i].thumb_kind = None;
                }
            }
            if self.big.len() > 8 {
                let mut v: Vec<(u64, Uuid)> = self.big.iter().map(|(k, b)| (b.2, *k)).collect();
                v.sort();
                let keep_active = self.active_id;
                for (_, k) in v.iter().take(v.len() - 8) {
                    if Some(*k) != keep_active {
                        self.big.remove(k);
                    }
                }
            }
        }
        self.ensure_view();
        let _ = now;
    }

    /// A cached picture could not be read (cache deleted): import the photo's previews again.
    fn cache_lost(&mut self, id: Uuid, kind: Kind) {
        let Some(d) = self.slot(id) else { return };
        let base = d.base_id();
        if kind == Kind::EditedThumb || kind == Kind::EditedPreview {
            if let Some(d) = self.slot_mut(id) {
                d.edit_hash = 0;
            }
            self.make_strip_thumb(id);
            return;
        }
        let Some(root) = self.album.as_ref().map(|a| a.previews_dir()) else { return };
        let Some(path) = self.slot(base).and_then(|d| d.file_path.clone()) else { return };
        if let Some(b) = self.slot_mut(base) {
            b.previews = 0;
        }
        self.ingest.push(vec![IngestJob { id: base, path, root }]);
    }

    // MARK: - Saving

    pub fn row(&self, d: &DocSlot) -> PhotoRow {
        PhotoRow {
            id: d.id,
            path: d.stored_path.clone(),
            file_name: d.file_name.clone(),
            file_size: d.file_size,
            mtime: d.mtime,
            imported: d.imported,
            meta: d.meta.clone(),
            master: d.master,
            copy_name: d.copy_name.clone(),
            state: serde_json::to_string(&d.state).unwrap_or_else(|_| "{}".into()),
            previews: d.previews,
            edit_hash: d.edit_hash,
            seq: d.seq,
            flag: d.state.flag_value(),
            rating: d.state.rating as i64,
            label: d.state.label.clone(),
        }
    }

    /// Writes every photo changed since the last write (state, marks and undo history).
    pub fn flush_album(&mut self) {
        let Some(a) = &self.album else { return };
        let mut ops = vec![];
        for d in self.docs.iter_mut().filter(|d| d.is_dirty) {
            d.is_dirty = false;
            let history = if d.history_loaded || !d.undo.is_empty() { Some(history_json(&d.undo)) } else { None };
            ops.push(Op::State {
                id: d.id,
                state: serde_json::to_string(&d.state).unwrap_or_else(|_| "{}".into()),
                history,
                flag: d.state.flag_value(),
                rating: d.state.rating as i64,
                label: d.state.label.clone(),
            });
        }
        for op in ops {
            a.send(op);
        }
    }

    /// Loads the saved undo history of a photo the first time it is edited in this session.
    pub(super) fn load_history(&mut self, id: Uuid) {
        let Some(i) = self.idx(id) else { return };
        if self.docs[i].history_loaded {
            return;
        }
        self.docs[i].history_loaded = true;
        if self.docs[i].undo.is_empty() {
            if let Some(a) = &self.album {
                self.docs[i].undo = a.history(id);
            }
        }
    }

    // MARK: - Albums

    /// Opens an album (closing the current one first).
    pub fn open_album(&mut self, path: &Path) {
        if self.album.as_ref().map(|a| a.path == path).unwrap_or(false) {
            return;
        }
        match Album::open(path) {
            Ok((album, data)) => {
                self.close_album();
                self.load_album(album, data);
            }
            Err(e) => {
                self.album_error = Some(e.clone());
                self.alert(&tr("Could not open the album"), &e);
                settings::update(|s| s.recent_albums.retain(|r| Path::new(r) != path));
            }
        }
    }

    /// Creates a new album and opens it.
    pub fn create_album(&mut self, path: &Path) -> Result<(), String> {
        let path = if path.extension().map(|e| e == catalog::EXT).unwrap_or(false) { path.to_path_buf() } else { path.with_extension(catalog::EXT) };
        let album = Album::create(&path)?;
        self.close_album();
        let data = catalog::AlbumData { photos: vec![], collections: vec![], members: vec![] };
        self.load_album(album, data);
        Ok(())
    }

    fn load_album(&mut self, album: Album, data: catalog::AlbumData) {
        let t0 = Instant::now();
        // state JSON is parsed on all cores (thousands of photos open in a fraction of a second)
        use rayon::prelude::*;
        let dir = album.dir.clone();
        let mut docs: Vec<DocSlot> = data
            .photos
            .into_par_iter()
            .map(|r| {
                let path = catalog::resolve(&dir, &r.path);
                let mut d = DocSlot::new(&r.file_name, Some(path));
                d.id = r.id;
                d.stored_path = r.path;
                d.state = serde_json::from_str(&r.state).unwrap_or_default();
                d.meta = r.meta;
                d.file_size = r.file_size;
                d.mtime = r.mtime;
                d.imported = r.imported;
                d.seq = r.seq;
                d.master = r.master;
                d.copy_name = r.copy_name;
                d.previews = r.previews;
                d.edit_hash = r.edit_hash;
                d
            })
            .collect();
        docs.sort_by_key(|d| d.seq);
        self.docs = docs;
        self.reindex();
        self.collections = data.collections;
        self.members.clear();
        for (c, p) in data.members {
            self.members.entry(c).or_default().push(p);
        }
        let path = album.path.clone();
        settings::update(|s| {
            let p = path.to_string_lossy().to_string();
            s.last_album = p.clone();
            s.recent_albums.retain(|r| *r != p);
            s.recent_albums.insert(0, p);
            s.recent_albums.truncate(12);
        });
        // a backup once a day, on open
        let today = {
            let (y, m, d, ..) = crate::ingest::civil(crate::ingest::now_secs());
            format!("{y:04}-{m:02}-{d:02}")
        };
        if catalog::read_meta(&path, "backup").as_deref() != Some(today.as_str()) && !self.docs.is_empty() {
            album.send(Op::Backup);
            album.send(Op::Meta("backup".into(), today));
        }
        self.album = Some(album);
        self.source_sel = SourceSel::All;
        self.filter.clear();
        self.strip_selection.clear();
        self.focus = None;
        self.active_id = None;
        self.module = Module::Gallery;
        self.gallery_view = GalleryView::Grid;
        self.mark_view_dirty();
        self.ensure_view();
        // photos whose previews never finished (the app closed during an import) continue now
        let root = self.album.as_ref().map(|a| a.previews_dir()).unwrap_or_default();
        let jobs: Vec<IngestJob> =
            self.docs.iter().filter(|d| d.previews == 0 && d.master.is_none()).filter_map(|d| Some(IngestJob { id: d.id, path: d.file_path.clone()?, root: root.clone() })).collect();
        if !jobs.is_empty() {
            self.import_resort = true;
            self.ingest.push(jobs);
        }
        let list: Vec<(Uuid, PathBuf)> = self.docs.iter().filter(|d| d.master.is_none()).filter_map(|d| Some((d.id, d.file_path.clone()?))).collect();
        self.missing_rx = Some(library::check_files(list, self.ctx.clone()));
        self.scroll_to_focus = true;
        if t0.elapsed() > Duration::from_millis(300) {
            settings::log_error(&format!("album opened in {} ms ({} photos)", t0.elapsed().as_millis(), self.docs.len()));
        }
    }

    /// Saves and closes the open album.
    pub fn close_album(&mut self) {
        if self.album.is_none() {
            return;
        }
        self.save_session(true);
        self.ingest.clear();
        self.loader.clear();
        self.album = None;
        self.docs.clear();
        self.index.clear();
        self.view.clear();
        self.collections.clear();
        self.members.clear();
        self.big.clear();
        self.thumb_pending.clear();
        self.big_pending.clear();
        self.edit_pending.clear();
        self.strip_selection.clear();
        self.active_id = None;
        self.focus = None;
        self.set_selected(None);
        self.output = None;
        self.original = None;
        self.display = None;
        self.display_original = None;
        self.histogram = None;
        self.folder_counts.clear();
        self.module = Module::Gallery;
    }

    pub fn open_album_panel(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter(&tr("EFFECTOR Album"), &[catalog::EXT]).pick_file() {
            self.open_album(&p);
        }
    }

    /// New album: the file goes where you choose (e.g. `<job>/01 - CATALOGO/<job>.album`).
    pub fn new_album_panel(&mut self) {
        let start = settings::get().last_album;
        let mut dlg = rfd::FileDialog::new().set_file_name(format!("{}.{}", tr("New Album"), catalog::EXT)).add_filter(&tr("EFFECTOR Album"), &[catalog::EXT]);
        if let Some(d) = Path::new(&start).parent().and_then(|p| p.parent()) {
            if d.exists() {
                dlg = dlg.set_directory(d);
            }
        }
        if let Some(p) = dlg.save_file() {
            if let Err(e) = self.create_album(&p) {
                self.alert(&tr("Could not create the album"), &e);
            }
        }
    }

    /// Reopens the last album on launch; on the first 1.0 launch, the 0.9 session becomes an album.
    pub fn startup(&mut self) {
        let s = settings::get();
        if !s.session_migrated {
            settings::update(|s| s.session_migrated = true);
            if self.migrate_session() {
                return;
            }
        }
        if s.reopen_last_session && !s.last_album.is_empty() && Path::new(&s.last_album).exists() {
            self.open_album(Path::new(&s.last_album));
        }
    }

    /// Imports the images that were open in 0.9 into a "Previous Session" album (originals that only
    /// existed in the session folder are copied next to the album).
    fn migrate_session(&mut self) -> bool {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Doc {
            file_name: String,
            original_file: String,
            state: DocumentState,
            #[serde(default)]
            file_path: Option<String>,
        }
        #[derive(serde::Deserialize)]
        struct File {
            docs: Vec<Doc>,
        }
        let dir = session_dir();
        let Ok(bytes) = std::fs::read(dir.join("session.json")) else { return false };
        let Ok(f) = serde_json::from_slice::<File>(&bytes) else { return false };
        if f.docs.is_empty() {
            return false;
        }
        // test runs (EFFECTOR_SUPPORT_DIR) keep everything in their own folder
        let docs = if std::env::var("EFFECTOR_SUPPORT_DIR").is_ok() { settings::support_dir() } else { dirs::document_dir().unwrap_or_else(settings::support_dir) };
        let base = docs.join("EFFECTOR").join(tr("Previous Session"));
        let path = base.join(format!("{}.{}", tr("Previous Session"), catalog::EXT));
        let album = if path.exists() { Album::open(&path).map(|(a, _)| a) } else { Album::create(&path) };
        let Ok(album) = album else { return false };
        let originals = base.join(tr("Originals"));
        let mut rows = vec![];
        for (i, d) in f.docs.into_iter().enumerate() {
            let src = d.file_path.map(PathBuf::from).filter(|p| p.exists());
            let file = match src {
                Some(p) => p,
                None => {
                    let _ = std::fs::create_dir_all(&originals);
                    let target = originals.join(&d.file_name);
                    let target = if target.exists() { originals.join(format!("{}-{}", i + 1, d.file_name)) } else { target };
                    if std::fs::copy(dir.join(&d.original_file), &target).is_err() {
                        continue;
                    }
                    target
                }
            };
            let md = std::fs::metadata(&file).ok();
            rows.push(PhotoRow {
                id: Uuid::new_v4(),
                path: album.store(&file),
                file_name: d.file_name,
                file_size: md.as_ref().map(|m| m.len()).unwrap_or(0),
                mtime: md.as_ref().and_then(mtime_secs).unwrap_or(0),
                imported: crate::ingest::now_secs(),
                state: serde_json::to_string(&d.state).unwrap_or_else(|_| "{}".into()),
                seq: i as i64,
                flag: d.state.flag_value(),
                rating: d.state.rating as i64,
                label: d.state.label.clone(),
                ..Default::default()
            });
        }
        if rows.is_empty() {
            return false;
        }
        album.send(Op::Photos(rows));
        album.flush();
        drop(album);
        // the old session folder is kept (renamed) in case something went wrong
        let _ = std::fs::rename(&dir, settings::support_dir().join("Session (0.9)"));
        self.open_album(&path);
        self.flash(&tr("The images of the previous version are in the album “Previous Session”"));
        true
    }

    // MARK: - Import

    pub fn import_panel(&mut self) {
        if self.album.is_none() {
            self.flash(&tr("Open or create an album first"));
            return;
        }
        let mut dlg = rfd::FileDialog::new();
        if let Some(d) = self.album.as_ref().map(|a| a.dir.clone()) {
            dlg = dlg.set_directory(d.parent().unwrap_or(&d));
        }
        if let Some(dirs) = dlg.pick_folders() {
            self.import_paths(dirs);
        }
    }

    pub fn import_files_panel(&mut self) {
        if self.album.is_none() {
            self.flash(&tr("Open or create an album first"));
            return;
        }
        let mut exts: Vec<&str> = crate::imageio::IMAGE_EXTS.to_vec();
        exts.extend(crate::imageio::RAW_EXTS);
        if let Some(files) = rfd::FileDialog::new().add_filter(&tr("Images"), &exts).pick_files() {
            self.import_paths(files);
        }
    }

    /// Adds files and folders (walked recursively) to the album: listed off the UI thread, then
    /// every photo shows in the grid at once and its previews arrive in the background.
    pub fn import_paths(&mut self, paths: Vec<PathBuf>) {
        if self.album.is_none() {
            self.flash(&tr("Open or create an album first"));
            return;
        }
        let tx = self.album_tx.clone();
        let repaint = self.ctx.clone();
        self.flash(&tr("Looking for photos…"));
        std::thread::spawn(move || {
            use rayon::prelude::*;
            let files = crate::ingest::collect_photos(&paths);
            let found: Vec<(PathBuf, u64, i64)> = files
                .into_par_iter()
                .map(|p| {
                    let md = std::fs::metadata(&p).ok();
                    let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
                    let mtime = md.as_ref().and_then(mtime_secs).unwrap_or(0);
                    (p, size, mtime)
                })
                .collect();
            let _ = tx.send(AlbumMsg::Found(found));
            repaint.request_repaint();
        });
    }

    fn add_found(&mut self, files: Vec<(PathBuf, u64, i64)>) {
        let Some(album) = &self.album else { return };
        let norm = |p: &Path| if cfg!(windows) { p.to_string_lossy().to_lowercase() } else { p.to_string_lossy().to_string() };
        let have: HashSet<String> = self.docs.iter().filter(|d| d.master.is_none()).filter_map(|d| d.file_path.as_deref().map(norm)).collect();
        let root = album.previews_dir();
        let now = crate::ingest::now_secs();
        let mut seq = self.docs.iter().map(|d| d.seq).max().unwrap_or(0) + 1;
        let mut new_docs = vec![];
        let mut skipped = 0;
        for (p, size, mtime) in files {
            if have.contains(&norm(&p)) {
                skipped += 1;
                continue;
            }
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let mut d = DocSlot::new(&name, Some(p.clone()));
            d.stored_path = album.store(&p);
            d.file_size = size;
            d.mtime = mtime;
            d.imported = now;
            d.seq = seq;
            seq += 1;
            new_docs.push(d);
        }
        if new_docs.is_empty() {
            self.flash(&if skipped > 0 { trf("All %d photos are already in the album", &[&skipped]) } else { tr("No photos found") });
            return;
        }
        let n = new_docs.len();
        let rows: Vec<PhotoRow> = new_docs.iter().map(|d| self.row(d)).collect();
        let jobs: Vec<IngestJob> = new_docs.iter().map(|d| IngestJob { id: d.id, path: d.file_path.clone().unwrap(), root: root.clone() }).collect();
        if let Some(a) = &self.album {
            a.send(Op::Photos(rows));
        }
        let first = new_docs.first().map(|d| d.id);
        for d in new_docs {
            self.index.insert(d.id, self.docs.len());
            self.docs.push(d);
        }
        self.ingest.push(jobs);
        self.import_resort = true;
        // show what was just imported (all photos, no filters)
        self.source_sel = SourceSel::All;
        self.filter.clear();
        self.mark_view_dirty();
        self.ensure_view();
        if let Some(f) = first {
            if self.module == Module::Gallery {
                self.focus = Some(f);
                self.strip_selection = [f].into_iter().collect();
                self.scroll_to_focus = true;
            }
        }
        let msg = if skipped > 0 { format!("{} · {}", trf("%d photos imported", &[&n]), trf("%d already in the album", &[&skipped])) } else { trf("%d photos imported", &[&n]) };
        self.flash(&msg);
    }

    /// Photos on screen are imported first.
    pub fn prioritize_import(&self, ids: &[Uuid]) {
        if self.ingest.pending() > 0 {
            let todo: Vec<Uuid> = ids.iter().filter_map(|id| self.slot(*id)).filter(|d| d.previews == 0).map(|d| d.base_id()).collect();
            if !todo.is_empty() {
                self.ingest.prioritize(&todo);
            }
        }
    }

    pub fn loupe_prefetch(&self, ids: &[Uuid]) { self.loader.prioritize_big(ids); }

    // MARK: - Virtual copies

    pub fn create_virtual_copies(&mut self) {
        if self.album.is_none() {
            return;
        }
        let ids: Vec<Uuid> = self.view.iter().filter(|i| self.target_photos().contains(i)).copied().collect();
        if ids.is_empty() {
            return;
        }
        let mut made = vec![];
        let now = crate::ingest::now_secs();
        for id in ids {
            let Some(d) = self.slot(id) else { continue };
            let master = d.base_id();
            let n = self.docs.iter().filter(|x| x.master == Some(master)).count() + 1;
            let mut c = DocSlot::new(&d.file_name, d.file_path.clone());
            c.stored_path = d.stored_path.clone();
            c.state = d.state.clone();
            c.meta = d.meta.clone();
            c.file_size = d.file_size;
            c.mtime = d.mtime;
            c.imported = now + made.len() as i64;
            c.seq = d.seq;
            c.master = Some(master);
            c.copy_name = trf("Copy %d", &[&n]);
            c.previews = d.previews;
            c.missing = d.missing;
            c.thumb = d.thumb.clone();
            c.thumb_kind = d.thumb_kind;
            c.source = d.source.clone();
            made.push(c);
        }
        let rows: Vec<PhotoRow> = made.iter().map(|d| self.row(d)).collect();
        if let Some(a) = &self.album {
            a.send(Op::Photos(rows));
        }
        let ids: Vec<Uuid> = made.iter().map(|d| d.id).collect();
        // copies made inside a collection belong to it too
        if let SourceSel::Collection(c) = self.source_sel.clone() {
            self.add_to_collection(c, &ids);
        }
        for d in made {
            let id = d.id;
            let edited = d.state.is_edited();
            self.push_doc(d);
            if edited {
                self.make_strip_thumb(id);
            }
        }
        self.mark_view_dirty();
        self.ensure_view();
        if let Some(last) = ids.last().copied() {
            self.strip_selection = ids.iter().copied().collect();
            if self.module == Module::Lab {
                self.activate(last);
            } else {
                self.focus = Some(last);
                self.scroll_to_focus = true;
            }
        }
        self.flash(&if ids.len() == 1 { tr("Virtual copy created") } else { trf("%d virtual copies created", &[&ids.len()]) });
    }

    pub fn rename_copy(&mut self, id: Uuid, name: &str) {
        let Some(d) = self.slot_mut(id) else { return };
        d.copy_name = name.trim().to_string();
        let row = self.slot(id).map(|d| self.row(d));
        if let (Some(a), Some(r)) = (&self.album, row) {
            a.send(Op::Photos(vec![r]));
        }
    }

    // MARK: - Collections

    pub fn new_collection_prompt(&mut self, parent: Option<Uuid>, is_set: bool) {
        if self.album.is_none() {
            return;
        }
        let add: Vec<Uuid> = if is_set || self.module == Module::Lab && self.strip_selection.len() <= 1 { vec![] } else { self.view.iter().filter(|i| self.strip_selection.contains(i)).copied().collect() };
        let (title, label) = if is_set { (tr("New Collection Set"), tr("Name")) } else { (tr("New Collection"), if add.is_empty() { tr("Name") } else { trf("Name · the %d selected photos go in it", &[&add.len()]) }) };
        self.dialog = Some(Dialog::Prompt { title, label, text: String::new(), kind: PromptKind::NewCollection { parent, is_set, add } });
    }

    pub fn create_collection(&mut self, name: &str, parent: Option<Uuid>, is_set: bool, add: &[Uuid]) -> Uuid {
        let sort = self.collections.iter().filter(|c| c.parent == parent).map(|c| c.sort).max().unwrap_or(0) + 1;
        let c = Collection { id: Uuid::new_v4(), parent, name: name.trim().to_string(), is_set, sort };
        let id = c.id;
        if let Some(a) = &self.album {
            a.send(Op::Collection(c.clone()));
        }
        self.collections.push(c);
        if !is_set && !add.is_empty() {
            self.add_to_collection(id, add);
        }
        id
    }

    pub fn rename_collection(&mut self, id: Uuid, name: &str) {
        let Some(c) = self.collections.iter_mut().find(|c| c.id == id) else { return };
        c.name = name.trim().to_string();
        let c = c.clone();
        if let Some(a) = &self.album {
            a.send(Op::Collection(c));
        }
    }

    /// Deletes a collection (or a set with everything in it). The photos stay in the album.
    pub fn delete_collection(&mut self, id: Uuid) {
        let mut gone = vec![id];
        let mut i = 0;
        while i < gone.len() {
            let p = gone[i];
            gone.extend(self.collections.iter().filter(|c| c.parent == Some(p)).map(|c| c.id));
            i += 1;
        }
        for g in &gone {
            if let Some(a) = &self.album {
                a.send(Op::DeleteCollection(*g));
            }
            self.members.remove(g);
        }
        self.collections.retain(|c| !gone.contains(&c.id));
        if let SourceSel::Collection(c) = self.source_sel {
            if gone.contains(&c) {
                self.set_source(SourceSel::All);
            }
        }
    }

    /// Moves a collection into a set (or to the top level).
    pub fn move_collection(&mut self, id: Uuid, parent: Option<Uuid>) {
        // never into itself or its own children
        let mut p = parent;
        while let Some(x) = p {
            if x == id {
                return;
            }
            p = self.collections.iter().find(|c| c.id == x).and_then(|c| c.parent);
        }
        let Some(c) = self.collections.iter_mut().find(|c| c.id == id) else { return };
        c.parent = parent;
        let c = c.clone();
        if let Some(a) = &self.album {
            a.send(Op::Collection(c));
        }
    }

    pub fn add_to_collection(&mut self, coll: Uuid, ids: &[Uuid]) {
        if self.collections.iter().find(|c| c.id == coll).map(|c| c.is_set).unwrap_or(true) {
            return;
        }
        let m = self.members.entry(coll).or_default();
        let before = m.len();
        for id in ids {
            if !m.contains(id) {
                m.push(*id);
            }
        }
        let added = m.len() - before;
        let list = m.clone();
        if let Some(a) = &self.album {
            a.send(Op::Members { collection: coll, photos: list });
        }
        if matches!(self.source_sel, SourceSel::Collection(c) if c == coll) {
            self.mark_view_dirty();
        }
        let name = self.collections.iter().find(|c| c.id == coll).map(|c| c.name.clone()).unwrap_or_default();
        if added > 0 {
            self.flash(&format!("{} → {name}", trf("%d photos added", &[&added])));
        }
    }

    pub fn remove_from_collection(&mut self, coll: Uuid, ids: &HashSet<Uuid>) {
        let Some(m) = self.members.get_mut(&coll) else { return };
        m.retain(|x| !ids.contains(x));
        let list = m.clone();
        if let Some(a) = &self.album {
            a.send(Op::Members { collection: coll, photos: list });
        }
        self.mark_view_dirty();
    }

    pub fn collection_count(&self, id: Uuid) -> usize {
        let c = self.collections.iter().find(|c| c.id == id);
        match c {
            Some(c) if c.is_set => self.collections.iter().filter(|x| x.parent == Some(id)).map(|x| self.collection_count(x.id)).sum(),
            _ => self.members.get(&id).map(|m| m.len()).unwrap_or(0),
        }
    }

    // MARK: - Missing photos

    /// Points the photos of a folder to where they are now: same relative layout first, then by
    /// file name anywhere under the new folder.
    pub fn relink_folder(&mut self, old: PathBuf, new: PathBuf) {
        let list: Vec<(Uuid, PathBuf, String, u64)> = self
            .docs
            .iter()
            .filter(|d| d.master.is_none())
            .filter_map(|d| {
                let p = d.file_path.clone()?;
                p.starts_with(&old).then(|| (d.id, p, d.file_name.clone(), d.file_size))
            })
            .collect();
        if list.is_empty() {
            return;
        }
        let tx = self.album_tx.clone();
        let repaint = self.ctx.clone();
        self.flash(&tr("Looking for the photos…"));
        std::thread::spawn(move || {
            let mut moved = vec![];
            let mut rest = vec![];
            for (id, p, name, size) in list {
                let rel = p.strip_prefix(&old).map(|r| r.to_path_buf()).unwrap_or_default();
                let cand = new.join(&rel);
                if cand.exists() {
                    moved.push((id, cand));
                } else {
                    rest.push((id, name, size));
                }
            }
            if !rest.is_empty() {
                let idx = library::index_folder(&new);
                for (id, name, size) in rest.drain(..).collect::<Vec<_>>() {
                    let found = idx.get(&name.to_lowercase()).and_then(|c| {
                        if c.len() == 1 {
                            return c.first().cloned();
                        }
                        // several files with that name: the one with the same size
                        c.iter().find(|p| std::fs::metadata(p).map(|m| m.len() == size).unwrap_or(false)).cloned()
                    });
                    match found {
                        Some(p) => moved.push((id, p)),
                        None => rest.push((id, name, size)),
                    }
                }
            }
            let _ = tx.send(AlbumMsg::Relinked { moved, still_missing: rest.len() });
            repaint.request_repaint();
        });
    }

    fn apply_relink(&mut self, moved: Vec<(Uuid, PathBuf)>, still_missing: usize) {
        let Some(album) = &self.album else { return };
        let mut ops = vec![];
        let mut updates: Vec<(Uuid, PathBuf, String)> = vec![];
        for (id, p) in &moved {
            let stored = album.store(p);
            ops.push(Op::Path { id: *id, path: stored.clone() });
            updates.push((*id, p.clone(), stored));
        }
        for op in ops {
            album.send(op);
        }
        let n = updates.len();
        let mut reingest = vec![];
        let root = album.previews_dir();
        for (id, p, stored) in updates {
            let copies: Vec<Uuid> = self.docs.iter().filter(|d| d.id == id || d.master == Some(id)).map(|d| d.id).collect();
            for c in copies {
                if let Some(d) = self.slot_mut(c) {
                    d.file_path = Some(p.clone());
                    d.stored_path = stored.clone();
                    d.missing = false;
                    d.failed = false;
                }
                if c != id {
                    if let Some(a) = &self.album {
                        a.send(Op::Path { id: c, path: stored.clone() });
                    }
                }
            }
            if self.slot(id).map(|d| d.previews == 0).unwrap_or(false) {
                reingest.push(IngestJob { id, path: p, root: root.clone() });
            }
        }
        if !reingest.is_empty() {
            self.ingest.push(reingest);
        }
        self.rebuild_folders();
        self.mark_view_dirty();
        let msg = if still_missing > 0 { format!("{} · {}", trf("%d photos found", &[&n]), trf("%d still missing", &[&still_missing])) } else { trf("%d photos found", &[&n]) };
        self.flash(&msg);
    }

    /// "Locate…" on a missing folder.
    pub fn locate_folder(&mut self, old: PathBuf) {
        if let Some(new) = rfd::FileDialog::new().set_title(tr("Where is this folder now?")).pick_folder() {
            self.relink_folder(old, new);
        }
    }

    /// "Locate…" on a missing photo: its folder is relinked with it.
    pub fn locate_photo(&mut self, id: Uuid) {
        let Some(d) = self.slot(id) else { return };
        let Some(old) = d.file_path.clone() else { return };
        let name = d.file_name.clone();
        if let Some(new) = rfd::FileDialog::new().set_title(trf("Where is %@ now?", &[&name])).pick_file() {
            let (Some(od), Some(nd)) = (old.parent(), new.parent()) else { return };
            if new.file_name() == old.file_name() {
                self.relink_folder(od.to_path_buf(), nd.to_path_buf());
            } else {
                self.apply_relink(vec![(self.slot(id).map(|d| d.base_id()).unwrap_or(id), new)], 0);
            }
        }
    }

    /// Full-size picture for the loupe at 100 % (unedited photos; edited ones zoom their preview).
    pub fn want_full(&mut self, id: Uuid) {
        if self.loupe_full.as_ref().map(|f| f.0 == id).unwrap_or(false) || self.loupe_full_pending == Some(id) {
            return;
        }
        let Some(d) = self.slot(id) else { return };
        if d.state.is_edited() || d.missing {
            return;
        }
        let Some(path) = d.file_path.clone() else { return };
        self.loupe_full = None;
        self.loupe_full_pending = Some(id);
        let tx = self.album_tx.clone();
        let repaint = self.ctx.clone();
        std::thread::spawn(move || {
            let img = crate::ingest::full_picture(&path);
            let _ = tx.send(AlbumMsg::Full(id, img));
            repaint.request_repaint();
        });
    }

    /// Undo / redo of a Gallery photo (flags, stars, labels or pasted settings).
    pub fn undo_photo(&mut self, id: Uuid, redo: bool) {
        if Some(id) == self.active_id {
            if redo { self.redo() } else { self.undo() }
            return;
        }
        self.load_history(id);
        let Some(d) = self.slot_mut(id) else { return };
        let next = if redo { d.redo.pop() } else { d.undo.pop() };
        let Some(next) = next else { return };
        let cur = std::mem::replace(&mut d.state, next);
        if redo { d.undo.push(cur) } else { d.redo.push(cur) }
        d.is_dirty = true;
        self.make_strip_thumb(id);
        self.mark_view_dirty();
        self.schedule_session_save();
    }

    pub fn missing_count(&self) -> usize { self.docs.iter().filter(|d| d.missing && d.master.is_none()).count() }
}

fn history_json(undo: &[DocumentState]) -> String {
    // the newest steps, at most HISTORY_KEEP and about 8 MB (states can carry pictures)
    let mut parts: Vec<String> = vec![];
    let mut total = 0;
    for s in undo.iter().rev().take(catalog::HISTORY_KEEP) {
        let j = serde_json::to_string(s).unwrap_or_default();
        total += j.len();
        if total > 8 << 20 {
            break;
        }
        parts.push(j);
    }
    parts.reverse();
    format!("[{}]", parts.join(","))
}

pub fn mtime_secs(m: &std::fs::Metadata) -> Option<i64> {
    let t = m.modified().ok()?;
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(secs + crate::ingest::naive_secs(1970, 1, 1, 0, 0, 0))
}

/// "R62_0010" after "R62_0009" (numbers compared by value).
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n1 = String::new();
                while let Some(c) = x.peek().copied().filter(|c| c.is_ascii_digit()) {
                    n1.push(c);
                    x.next();
                }
                let mut n2 = String::new();
                while let Some(c) = y.peek().copied().filter(|c| c.is_ascii_digit()) {
                    n2.push(c);
                    y.next();
                }
                let (t1, t2) = (n1.trim_start_matches('0'), n2.trim_start_matches('0'));
                let o = t1.len().cmp(&t2.len()).then(t1.cmp(t2));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Caps Lock state (Lightroom's auto advance), read from the OS each frame.
#[cfg(target_os = "windows")]
fn caps_lock_on() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    unsafe { (GetKeyState(0x14) & 1) != 0 }
}

#[cfg(target_os = "macos")]
fn caps_lock_on() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }
    // kCGEventSourceStateHIDSystemState = 1, kCGEventFlagMaskAlphaShift = 0x10000
    unsafe { CGEventSourceFlagsState(1) & 0x10000 != 0 }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn caps_lock_on() -> bool { false }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["R62_0010.CR3", "R62_0002.CR3", "r62_0001.cr3", "R62_0100.CR3"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["r62_0001.cr3", "R62_0002.CR3", "R62_0010.CR3", "R62_0100.CR3"]);
    }

    #[test]
    fn date_column_matches_years_and_months() {
        let mut c = MetaColumn { field: MetaField::Date, selected: BTreeSet::new() };
        assert!(c.matches("2026-08-21"));
        c.selected.insert("2026-08".into());
        assert!(c.matches("2026-08-21") && !c.matches("2026-09-01"));
        c.selected.clear();
        c.selected.insert("".into());
        assert!(c.matches("") && !c.matches("2026-08-21"));
    }

    #[test]
    fn flag_filters_combine() {
        let mut d = DocSlot::new("a.jpg", None);
        let mut f = LibraryFilter { columns: vec![], ..LibraryFilter::default() };
        assert!(f.passes_attributes(&d));
        f.picked = true;
        assert!(!f.passes_attributes(&d));
        d.state.flag = true;
        assert!(f.passes_attributes(&d));
        f.picked = false;
        f.rejected = true;
        f.unflagged = true;
        assert!(!f.passes_attributes(&d));
        d.state.flag = false;
        d.state.reject = true;
        assert!(f.passes_attributes(&d));
        f.stars = Some(3);
        assert!(!f.passes_attributes(&d));
        d.state.rating = 4;
        assert!(f.passes_attributes(&d));
        f.labels.insert("red".into());
        assert!(!f.passes_attributes(&d));
        d.state.label = "red".into();
        assert!(f.passes_attributes(&d));
    }
}
