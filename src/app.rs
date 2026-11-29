//! Application state and actions (the equivalent of the macOS app's AppState): open images
//! (filmstrip), editing with undo, layer operations, preview rendering, sessions, projects, export.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::effects::{self, Look};
use crate::gpu::T;
use crate::imageio::{self, SourceImage};
use crate::l10n::{tr, trf};
use crate::model::*;
use crate::presets::{self, Preset};
use crate::settings;
use crate::shortcuts::Action;
use crate::worker::{RenderMsg, RenderRequest, RenderWorker, ThumbJob, ThumbResult, ThumbWorker};

/// One photo of the album (or a virtual copy): where its file is, what the Gallery knows about
/// it, its edits and undo history. The original is only read and decoded while the Lab uses it.
pub struct DocSlot {
    pub id: Uuid,
    pub file_name: String,
    /// Absolute path of the original (resolved from `stored_path`).
    pub file_path: Option<PathBuf>,
    /// Path as written in the album (relative to it when possible).
    pub stored_path: String,
    /// Decoded pixels (only for the Lab photo and its neighbours).
    pub source: Option<Arc<SourceImage>>,
    pub state: DocumentState,
    pub undo: Vec<DocumentState>,
    pub redo: Vec<DocumentState>,
    /// Changed since the last write to the album.
    pub is_dirty: bool,
    pub selected_id: Option<Uuid>,
    pub zoom: Option<f64>,
    pub pan: egui::Vec2,
    pub last_used: Instant,
    pub thumb: Option<egui::TextureHandle>,
    /// Which kind of cached picture `thumb` shows, and the frame it was last drawn in (eviction).
    pub thumb_kind: Option<crate::library::Kind>,
    pub thumb_frame: u64,
    pub meta: crate::ingest::PhotoMeta,
    pub file_size: u64,
    pub mtime: i64,
    pub imported: i64,
    pub seq: i64,
    /// Virtual copy of this photo (shares its file and base previews).
    pub master: Option<Uuid>,
    pub copy_name: String,
    /// Base previews level (see `catalog::PhotoRow::previews`).
    pub previews: u8,
    /// Hash of the edits the edited previews show.
    pub edit_hash: u64,
    /// The file was not found where the album says it is.
    pub missing: bool,
    /// `undo` holds the history saved in the album.
    pub history_loaded: bool,
    /// The import of this photo failed (unreadable file).
    pub failed: bool,
}

impl DocSlot {
    pub fn new(file_name: &str, file_path: Option<PathBuf>) -> DocSlot {
        DocSlot {
            id: Uuid::new_v4(),
            file_name: file_name.into(),
            file_path,
            stored_path: String::new(),
            source: None,
            state: DocumentState::default(),
            undo: vec![],
            redo: vec![],
            is_dirty: false,
            selected_id: None,
            zoom: None,
            pan: egui::Vec2::ZERO,
            last_used: Instant::now(),
            thumb: None,
            thumb_kind: None,
            thumb_frame: 0,
            meta: Default::default(),
            file_size: 0,
            mtime: 0,
            imported: 0,
            seq: 0,
            master: None,
            copy_name: String::new(),
            previews: 0,
            edit_hash: 0,
            missing: false,
            history_loaded: false,
            failed: false,
        }
    }

    /// Id that owns the base previews (the master for virtual copies).
    pub fn base_id(&self) -> Uuid { self.master.unwrap_or(self.id) }

    /// Lower-case extension of the file ("cr3", "jpg"…).
    pub fn ext(&self) -> String { Path::new(&self.file_name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }

    /// Name shown in the Gallery ("R62_0001.CR3 · Copy 1" for virtual copies).
    pub fn display_name(&self) -> String {
        if self.master.is_some() { format!("{} · {}", self.file_name, if self.copy_name.is_empty() { tr("Virtual Copy") } else { self.copy_name.clone() }) } else { self.file_name.clone() }
    }

    /// Reads and decodes the original now (headless tools; the app uses the background loader).
    pub fn load_source(&mut self) -> Result<Arc<SourceImage>, String> {
        if let Some(s) = &self.source {
            return Ok(s.clone());
        }
        let p = self.file_path.clone().ok_or_else(|| tr("The original file is missing"))?;
        let data = std::fs::read(&p).map_err(|e| e.to_string())?;
        let s = Arc::new(SourceImage::load_data(Arc::new(data), &self.file_name)?);
        self.source = Some(s.clone());
        Ok(s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPosition {
    Above,
    Below,
    Inside,
}

/// Tools of the right sidebar (the icon row under the histogram), Lightroom-style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    /// The selected layer's settings (or the image info).
    #[default]
    Edit,
    Crop,
    /// Canvas & Borders.
    Canvas,
    Masks,
}

/// Drawing tools of the Masks panel (Lightroom Classic: K, M, ⇧M).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskDraw {
    Brush,
    Linear,
    Radial,
}

/// Brush settings (the next strokes use them). Size is a fraction of the photo's long side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrushSettings {
    pub size: f32,
    pub feather: f32,
    pub flow: f32,
}

impl Default for BrushSettings {
    fn default() -> Self { BrushSettings { size: 0.035, feather: 0.6, flow: 0.8 } }
}

#[derive(Clone, Copy, Default)]
pub struct SyncOptions {
    pub layers: bool,
    pub crop: bool,
    pub canvas: bool,
    pub add_on_top: bool,
}

/// Modal dialogs the UI shows on behalf of actions.
pub enum Dialog {
    Alert { title: String, message: String },
    Prompt { title: String, label: String, text: String, kind: PromptKind },
    ConfirmClose { ids: HashSet<Uuid> },
}

pub enum PromptKind {
    SaveStackPreset,
    SaveLayersPreset(Vec<LayerNode>),
    RenamePreset(Uuid),
    SaveGradient { layer: Uuid, key: String, gradient: GradientSpec },
    SavePalette { layer: Uuid, key: String, palette: PaletteSpec },
    NewCollection { parent: Option<Uuid>, is_set: bool, add: Vec<Uuid> },
    RenameCollection(Uuid),
    RenameCopy(Uuid),
}

pub struct AppState {
    pub docs: Vec<DocSlot>,
    pub active_id: Option<Uuid>,
    /// Images selected in the filmstrip (for sync / batch export).
    pub strip_selection: HashSet<Uuid>,
    /// Library filter (attributes, metadata columns, text), shared by the Gallery and the Lab.
    pub filter: LibraryFilter,
    pub show_sync: bool,

    // Album (1.0)
    pub album: Option<crate::catalog::Album>,
    pub collections: Vec<crate::catalog::Collection>,
    /// Photos of each collection, in order.
    pub members: HashMap<Uuid, Vec<Uuid>>,
    pub module: Module,
    pub gallery_view: GalleryView,
    /// What the Gallery shows: all photos, a folder or a collection.
    pub source_sel: SourceSel,
    pub sort: SortKey,
    pub sort_desc: bool,
    /// The photo the Gallery is on (the Lab's photo when in the Lab).
    pub focus: Option<Uuid>,
    /// Anchor of shift-click ranges in the grid.
    pub grid_anchor: Option<Uuid>,
    /// Sorted + filtered photo ids (recomputed when `view_dirty`).
    view: Vec<Uuid>,
    view_dirty: bool,
    /// Bumped whenever `view` is rebuilt.
    pub view_gen: u64,
    /// Meta-column counts for the filter bar (rebuilt with the view).
    pub column_counts: Vec<Vec<(String, usize)>>,
    /// Photo id → index in `docs`.
    index: HashMap<Uuid, usize>,
    ingest: crate::library::IngestPool,
    loader: crate::library::Loader,
    sources: crate::library::SourceLoader,
    /// Cached pictures being decoded (thumbnails and big previews).
    thumb_pending: HashSet<Uuid>,
    big_pending: HashSet<(Uuid, crate::library::Kind)>,
    /// Big previews (loupe, Lab placeholder): id → (kind, texture, last frame used).
    pub big: HashMap<Uuid, (crate::library::Kind, egui::TextureHandle, u64)>,
    pub frame: u64,
    missing_rx: Option<std::sync::mpsc::Receiver<Vec<Uuid>>>,
    edit_thumbs: ThumbWorker,
    /// Edited previews being rendered.
    edit_pending: HashSet<Uuid>,
    /// Caps Lock is on: flags, stars and labels move to the next photo (Lightroom's auto advance).
    pub caps_lock: bool,
    /// Scroll the grid so the focused photo is visible on the next frame.
    pub scroll_to_focus: bool,
    pub show_filter_bar: bool,
    /// Welcome screen dialogs (new album name, etc.).
    pub album_error: Option<String>,
    /// Import counter shown in the toolbar (done, total).
    pub import_progress: Option<(usize, usize)>,
    /// Photos whose import just finished: the view is re-sorted when the batch ends.
    import_resort: bool,
    album_tx: std::sync::mpsc::Sender<AlbumMsg>,
    album_rx: std::sync::mpsc::Receiver<AlbumMsg>,
    /// Folders of the album's photos: (folder, photos, missing), sorted.
    pub folder_counts: Vec<(PathBuf, usize, usize)>,
    /// Loupe zoomed to 100 % (with the full-size picture once it is loaded) and its pan.
    pub loupe_zoom: bool,
    pub loupe_pan: egui::Vec2,
    /// Point of the photo (0..1) the loupe zoomed into.
    pub loupe_anchor: egui::Vec2,
    pub loupe_full: Option<(Uuid, egui::TextureHandle)>,
    loupe_full_pending: Option<Uuid>,
    /// Columns of the grid as last drawn (↑ / ↓ move by a row).
    pub grid_cols: usize,

    /// Primary selection (shown in the inspector).
    pub selected_id: Option<Uuid>,
    /// All selected layers (shift / cmd-click).
    pub selected_ids: HashSet<Uuid>,
    selection_anchor: Option<Uuid>,
    /// Temporary layers drawn on top while hovering / browsing effects and presets.
    pub preview_layers: Option<Vec<LayerNode>>,
    hover_pending: Option<(Option<Vec<LayerNode>>, Instant)>,
    /// Bumped when a real edit drops the hover preview (see `state_changed`).
    pub hover_epoch: u64,
    /// `textures::generation()` seen last (the library arrived: render and thumbnails again).
    tex_gen: u64,

    // View
    pub show_original: bool,
    pub compare_split: bool,
    pub split_pos: f64,
    pub presenting: bool,
    /// Tab hides the side panels, Shift+Tab every panel (Lightroom).
    pub hide_side_panels: bool,
    /// Lightroom-style clipping warnings on the canvas (J).
    pub show_clipping: bool,
    /// Histogram of the current result (None until measured, or while the panel is closed).
    pub histogram: Option<Arc<crate::histogram::Histogram>>,
    /// The update installer was started: quit now (the UI closes the window).
    pub quit_for_update: bool,
    update_announced: bool,
    /// On-screen size the last display copy was made for (a new zoom makes a new copy).
    last_display_target: Option<(usize, usize)>,
    /// The launch check is running: when it finds a new version, the update pop-up opens.
    pub update_check_auto: bool,
    /// The "update available" pop-up is open.
    pub show_update_popup: bool,
    subject_gen: u64,
    subject_missing_warned: bool,
    /// Masks tool: drawing a new linear / radial gradient or painting with the brush.
    pub mask_draw: Option<MaskDraw>,
    /// Where the next drawn part goes: an existing mask (with a mode) or a new mask (None).
    pub mask_draw_into: Option<(Uuid, MaskMode)>,
    /// The part of the selected mask whose handles show on the image.
    pub selected_part: Option<Uuid>,
    pub brush: BrushSettings,
    /// Brush erases (the Erase button; holding ⌥/Alt also erases).
    pub brush_erase: bool,
    pub hide_all_panels: bool,
    pub fit_zoom: f64,
    pub viewport: egui::Vec2,
    pub pixels_per_point: f64,
    pub output: Option<T>,
    pub original: Option<T>,
    pub display: Option<T>,
    pub display_original: Option<T>,
    pub crop_view: Option<T>,
    /// Red overlay of the selected mask (Masks tool).
    pub mask_view: Option<T>,
    pub display_gen: u64,
    pub is_rendering: bool,
    pub is_cropping: bool,
    pub crop_draft: CropRect,
    pub crop_aspect: String,
    pub show_effect_browser: bool,
    pub show_preset_browser: bool,
    pub show_command_palette: bool,
    pub show_export: bool,
    pub show_settings: bool,
    /// Active tool of the right sidebar.
    pub tool: Tool,
    /// Mask selected in the Masks tool.
    pub selected_mask: Option<Uuid>,
    /// Layer that a mask created next in the Masks tool is applied to (set from the layer's mask slot).
    pub mask_new_for: Option<Uuid>,
    pub is_exporting: bool,
    pub export_progress: Option<String>,
    /// Files done / total of the running export.
    pub export_counter: Option<(Arc<std::sync::atomic::AtomicUsize>, usize)>,
    pub effect_thumbs: HashMap<String, egui::TextureHandle>,
    pub preset_thumbs: HashMap<Uuid, egui::TextureHandle>,
    pub toast: Option<(String, Instant)>,
    pub dialog: Option<Dialog>,
    copied_settings: Option<DocumentState>,

    // Undo
    last_coalesce_key: Option<String>,
    last_coalesce_time: Instant,
    browsing: bool,
    browse_undo_pushed: bool,

    // Rendering
    render: RenderWorker,
    thumbs: ThumbWorker,
    render_pending: bool,
    render_running: bool,
    /// When the in-flight render was sent (watchdog).
    render_started: Instant,
    render_gen: u64,
    pub preview_scale: f64,
    interactive_until: Instant,
    refine_at: Option<Instant>,
    effects_gen: u64,
    presets_gen: u64,
    thumb_due: Option<Instant>,
    session_due: Option<Instant>,
    pub headless: bool,
    ctx: egui::Context,
    export_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    copy_rx: Option<std::sync::mpsc::Receiver<Option<(Vec<u8>, usize, usize)>>>,
}

pub fn now() -> Instant { Instant::now() }

impl AppState {
    pub fn new(ctx: egui::Context) -> AppState {
        let s = settings::get();
        let (album_tx, album_rx) = std::sync::mpsc::channel();
        AppState {
            docs: vec![],
            active_id: None,
            strip_selection: HashSet::new(),
            filter: LibraryFilter::default(),
            show_sync: false,
            album: None,
            collections: vec![],
            members: HashMap::new(),
            module: Module::Gallery,
            gallery_view: GalleryView::Grid,
            source_sel: SourceSel::All,
            sort: SortKey::from_id(&s.gallery_sort),
            sort_desc: s.gallery_sort_desc,
            focus: None,
            grid_anchor: None,
            view: vec![],
            view_dirty: true,
            view_gen: 0,
            column_counts: vec![],
            index: HashMap::new(),
            ingest: crate::library::IngestPool::start(ctx.clone()),
            loader: crate::library::Loader::start(ctx.clone()),
            sources: crate::library::SourceLoader::start(ctx.clone()),
            thumb_pending: HashSet::new(),
            big_pending: HashSet::new(),
            big: HashMap::new(),
            frame: 0,
            missing_rx: None,
            edit_thumbs: ThumbWorker::start(ctx.clone()),
            edit_pending: HashSet::new(),
            caps_lock: false,
            scroll_to_focus: false,
            show_filter_bar: s.show_filter_bar,
            album_error: None,
            import_progress: None,
            import_resort: false,
            album_tx,
            album_rx,
            folder_counts: vec![],
            loupe_zoom: false,
            loupe_pan: egui::Vec2::ZERO,
            loupe_anchor: egui::vec2(0.5, 0.5),
            loupe_full: None,
            loupe_full_pending: None,
            grid_cols: 1,
            selected_id: None,
            selected_ids: HashSet::new(),
            selection_anchor: None,
            preview_layers: None,
            hover_pending: None,
            hover_epoch: 0,
            tex_gen: 0,
            show_original: false,
            compare_split: false,
            split_pos: 0.5,
            presenting: false,
            hide_side_panels: false,
            show_clipping: false,
            histogram: None,
            quit_for_update: false,
            update_announced: false,
            last_display_target: None,
            update_check_auto: false,
            show_update_popup: false,
            subject_gen: 0,
            subject_missing_warned: false,
            mask_draw: None,
            mask_draw_into: None,
            selected_part: None,
            brush: BrushSettings::default(),
            brush_erase: false,
            hide_all_panels: false,
            fit_zoom: 1.0,
            viewport: egui::Vec2::ZERO,
            pixels_per_point: 1.0,
            output: None,
            original: None,
            display: None,
            display_original: None,
            crop_view: None,
            mask_view: None,
            display_gen: 0,
            is_rendering: false,
            is_cropping: false,
            crop_draft: CropRect::default(),
            crop_aspect: "free".into(),
            show_effect_browser: false,
            show_preset_browser: s.presets_open,
            show_command_palette: false,
            show_export: false,
            show_settings: false,
            tool: Tool::Edit,
            selected_mask: None,
            mask_new_for: None,
            is_exporting: false,
            export_progress: None,
            export_counter: None,
            effect_thumbs: HashMap::new(),
            preset_thumbs: HashMap::new(),
            toast: None,
            dialog: None,
            copied_settings: None,
            last_coalesce_key: None,
            last_coalesce_time: Instant::now() - Duration::from_secs(10),
            browsing: false,
            browse_undo_pushed: false,
            render: { crate::textures::set_notify(ctx.clone()); RenderWorker::start(ctx.clone()) },
            thumbs: ThumbWorker::start(ctx.clone()),
            render_pending: false,
            render_running: false,
            render_started: Instant::now(),
            render_gen: 0,
            preview_scale: 0.25,
            interactive_until: Instant::now(),
            refine_at: None,
            effects_gen: 0,
            presets_gen: 0,
            thumb_due: None,
            session_due: None,
            headless: false,
            ctx,
            export_rx: None,
            copy_rx: None,
        }
    }

    // MARK: - Active document

    pub fn active_index(&self) -> Option<usize> { self.docs.iter().position(|d| Some(d.id) == self.active_id) }
    pub fn doc(&self) -> Option<&DocSlot> { self.active_index().map(|i| &self.docs[i]) }
    pub fn doc_mut(&mut self) -> Option<&mut DocSlot> { self.active_index().map(move |i| &mut self.docs[i]) }
    pub fn has_image(&self) -> bool { self.doc().and_then(|d| d.source.as_ref()).is_some() }
    pub fn source(&self) -> Option<Arc<SourceImage>> { self.doc().and_then(|d| d.source.clone()) }
    pub fn state(&self) -> DocumentState { self.doc().map(|d| d.state.clone()).unwrap_or_default() }
    pub fn layers(&self) -> &[LayerNode] { self.doc().map(|d| d.state.layers.as_slice()).unwrap_or(&[]) }
    pub fn is_dirty(&self) -> bool { self.doc().map(|d| d.is_dirty).unwrap_or(false) }
    pub fn can_undo(&self) -> bool { self.doc().map(|d| !d.undo.is_empty()).unwrap_or(false) }
    pub fn can_redo(&self) -> bool { self.doc().map(|d| !d.redo.is_empty()).unwrap_or(false) }
    pub fn zoom(&self) -> Option<f64> { self.doc().and_then(|d| d.zoom) }
    pub fn pan(&self) -> egui::Vec2 { self.doc().map(|d| d.pan).unwrap_or_default() }
    pub fn set_pan(&mut self, p: egui::Vec2) {
        if let Some(d) = self.doc_mut() {
            d.pan = p;
        }
    }

    /// Adds a decoded image as a photo of the album (headless tests) and makes it active.
    pub fn open_image(&mut self, img: SourceImage, path: Option<PathBuf>, initial: DocumentState, _project: Option<PathBuf>, activate: bool) -> Uuid {
        let img = Arc::new(img);
        let mut slot = DocSlot::new(&img.file_name.clone(), path);
        slot.meta.width = img.width as u32;
        slot.meta.height = img.height as u32;
        slot.source = Some(img);
        slot.state = initial;
        slot.seq = self.docs.len() as i64;
        let id = slot.id;
        self.push_doc(slot);
        if activate {
            self.activate(id);
        }
        self.make_strip_thumb(id);
        id
    }

    /// Switches the Lab to another photo. The original loads in the background; until it is decoded
    /// the canvas shows the cached preview, so switching never waits.
    pub fn activate(&mut self, id: Uuid) {
        let Some(i) = self.idx(id) else { return };
        if Some(id) == self.active_id && self.docs[i].source.is_some() {
            return;
        }
        if self.is_cropping {
            self.cancel_crop();
        }
        if Some(id) != self.active_id {
            self.stash_selection();
        }
        self.active_id = Some(id);
        self.focus = Some(id);
        self.docs[i].last_used = Instant::now();
        self.load_history(id);
        self.preview_layers = None;
        self.last_coalesce_key = None;
        self.output = None;
        self.display = None;
        self.display_original = None;
        self.original = None;
        self.histogram = None;
        if !self.strip_selection.contains(&id) {
            self.strip_selection = [id].into_iter().collect();
        }
        if self.docs[i].source.is_some() {
            self.finish_activation(id);
        } else {
            self.set_selected(None);
            self.request_source(id, true);
            self.want_big(id);
        }
        self.prefetch_neighbours();
    }

    /// The original of the active photo is decoded: show it.
    fn finish_activation(&mut self, id: Uuid) {
        let Some(i) = self.idx(id) else { return };
        let sel = self.docs[i].selected_id.filter(|s| self.docs[i].state.layers.find(*s).is_some());
        self.set_selected(sel);
        self.update_preview_scale(true);
        self.request_render();
        self.regenerate_thumbnails();
        self.unload_inactive_sources();
        // a RAW seen in the Lab for the first time: its previews become EFFECTOR's own develop
        // (the embedded JPEG is the camera's rendering), so the Gallery matches the export
        let d = &self.docs[i];
        if crate::imageio::is_raw_ext(&d.ext()) && d.previews < 2 && d.master.is_none() {
            self.store_developed_previews(id);
        }
        if self.docs[i].state.is_edited() && self.docs[i].edit_hash != self.docs[i].state.hash_value() {
            self.make_strip_thumb(id);
        }
    }

    fn stash_selection(&mut self) {
        let sel = self.selected_id;
        if let Some(d) = self.doc_mut() {
            d.selected_id = sel;
        }
    }

    /// Keeps decoded pixels only for the active photo, its neighbours and the last one used.
    fn unload_inactive_sources(&mut self) {
        let keep: HashSet<Uuid> = self.neighbours(1).into_iter().chain(self.active_id).collect();
        let mut loaded: Vec<(Instant, Uuid)> = self.docs.iter().filter(|d| d.source.is_some() && !keep.contains(&d.id)).map(|d| (d.last_used, d.id)).collect();
        loaded.sort_by(|a, b| b.0.cmp(&a.0));
        let extra: HashSet<Uuid> = loaded.iter().take(1).map(|x| x.1).collect();
        for d in self.docs.iter_mut() {
            if !keep.contains(&d.id) && !extra.contains(&d.id) {
                d.source = None;
            }
        }
    }

    /// Left / Right: the previous / next photo of the view (sorting + filters).
    pub fn activate_next(&mut self, delta: i64) {
        let from = if self.module == Module::Lab { self.active_id.or(self.focus) } else { self.focus.or(self.active_id) };
        let Some(id) = self.step_from(from, delta) else { return };
        if self.module == Module::Lab {
            self.strip_selection = [id].into_iter().collect();
            self.activate(id);
        } else {
            self.set_focus(id, true);
        }
    }

    /// Photos the Gallery / filmstrip show, in order.
    pub fn visible_docs(&self) -> Vec<Uuid> { self.view.clone() }
    pub fn view(&self) -> &[Uuid] { &self.view }

    /// Asks before removing photos from the album (the files stay on disk).
    pub fn request_close(&mut self, ids: HashSet<Uuid>) {
        if ids.is_empty() {
            return;
        }
        self.dialog = Some(Dialog::ConfirmClose { ids });
    }

    /// Removes photos from the album (and their virtual copies when a master goes). Files stay.
    pub fn close_documents(&mut self, ids: &HashSet<Uuid>) {
        let mut ids = ids.clone();
        for d in &self.docs {
            if d.master.map(|m| ids.contains(&m)).unwrap_or(false) {
                ids.insert(d.id);
            }
        }
        let was_active = self.active_id.map(|a| ids.contains(&a)).unwrap_or(false);
        let next = self.focus.and_then(|f| {
            if !ids.contains(&f) {
                return Some(f);
            }
            let pos = self.view.iter().position(|x| *x == f)?;
            self.view[pos..].iter().chain(self.view[..pos].iter().rev()).find(|x| !ids.contains(x)).copied()
        });
        if let Some(a) = &self.album {
            a.send(crate::catalog::Op::Delete(ids.iter().copied().collect()));
            let root = a.previews_dir();
            let gone: Vec<Uuid> = ids.iter().copied().collect();
            std::thread::spawn(move || {
                for id in gone {
                    crate::library::remove_cache(&root, id);
                }
            });
        }
        self.docs.retain(|d| !ids.contains(&d.id));
        self.reindex();
        for m in self.members.values_mut() {
            m.retain(|x| !ids.contains(x));
        }
        self.strip_selection.retain(|x| !ids.contains(x));
        for id in &ids {
            self.big.remove(id);
        }
        if was_active {
            self.active_id = None;
            self.set_selected(None);
            self.output = None;
            self.original = None;
            self.display = None;
            self.display_original = None;
        }
        self.focus = next;
        if let Some(n) = next {
            if self.strip_selection.is_empty() {
                self.strip_selection.insert(n);
            }
        }
        self.mark_view_dirty();
        if was_active && self.module == Module::Lab {
            if let Some(n) = next {
                self.activate(n);
            }
        }
        let n = ids.len();
        self.flash(&if n == 1 { tr("Photo removed from the album") } else { trf("%d photos removed from the album", &[&n]) });
    }

    // MARK: Filmstrip helpers

    /// Pictures of a photo with its own edits (grid, filmstrip, loupe): rendered in the background
    /// from the decoded original when there is one, else from the base preview.
    pub fn make_strip_thumb(&mut self, id: Uuid) {
        let Some(i) = self.idx(id) else { return };
        let d = &self.docs[i];
        if !d.state.is_edited() {
            // back to the plain previews
            if d.thumb_kind == Some(crate::library::Kind::EditedThumb) {
                self.docs[i].thumb = None;
                self.docs[i].thumb_kind = None;
            }
            if self.big.get(&id).map(|b| b.0 == crate::library::Kind::EditedPreview).unwrap_or(false) {
                self.big.remove(&id);
            }
            if self.docs[i].edit_hash != 0 {
                self.docs[i].edit_hash = 0;
                if let Some(a) = &self.album {
                    a.send(crate::catalog::Op::EditHash { id, hash: 0 });
                }
            }
            if self.album.is_none() && self.docs[i].thumb.is_none() {
                let d = &self.docs[i];
                self.thumbs.send(ThumbJob::Strip { doc: id, source: d.source.clone(), base: None, state: d.state.clone(), root: None, hash: 0 });
            }
            return;
        }
        let Some(root) = self.album.as_ref().map(|a| a.previews_dir()) else {
            // no album (headless): a plain small render for the strip
            self.thumbs.send(ThumbJob::Strip { doc: id, source: d.source.clone(), base: None, state: d.state.clone(), root: None, hash: 0 });
            return;
        };
        let base = crate::library::cache_path(&root, crate::library::Kind::Preview, d.base_id());
        if d.source.is_none() && !base.exists() {
            return;
        }
        self.edit_pending.insert(id);
        self.edit_thumbs.send(ThumbJob::Strip { doc: id, source: d.source.clone(), base: Some(base), state: d.state.clone(), root: Some(root), hash: d.state.hash_value() });
    }

    /// Filmstrip / grid click: plain = select + focus, cmd = toggle, shift = range.
    pub fn strip_click(&mut self, id: Uuid, m: egui::Modifiers) {
        if m.command {
            if self.strip_selection.contains(&id) && self.strip_selection.len() > 1 {
                self.strip_selection.remove(&id);
                if self.focus == Some(id) {
                    self.focus = self.view.iter().find(|x| self.strip_selection.contains(x)).copied();
                }
            } else {
                self.strip_selection.insert(id);
                self.focus = Some(id);
            }
            self.grid_anchor = Some(id);
            return;
        }
        if m.shift {
            let anchor = self.grid_anchor.or(self.focus).or(self.active_id);
            if let (Some(a), Some(b)) = (anchor.and_then(|a| self.view.iter().position(|x| *x == a)), self.view.iter().position(|x| *x == id)) {
                self.strip_selection = self.view[a.min(b)..=a.max(b)].iter().copied().collect();
                self.focus = Some(id);
                return;
            }
        }
        self.strip_selection = [id].into_iter().collect();
        self.grid_anchor = Some(id);
        if self.module == Module::Lab {
            self.activate(id);
        } else {
            self.focus = Some(id);
        }
    }

    /// Copies the active image's settings to other images (each gets its own undo step).
    pub fn sync_settings(&mut self, ids: &HashSet<Uuid>, opt: SyncOptions) {
        let st = self.state();
        let active = self.active_id;
        let mut n = 0;
        let mut touched = vec![];
        for t in self.docs.iter_mut().filter(|d| ids.contains(&d.id) && Some(d.id) != active) {
            t.undo.push(t.state.clone());
            t.redo.clear();
            if opt.layers {
                let copy: Vec<LayerNode> = st.portable(&st.layers).iter().map(|l| l.reidentified()).collect();
                t.state.layers = if opt.add_on_top {
                    let mut c = copy;
                    c.extend(t.state.layers.drain(..));
                    c
                } else {
                    copy
                };
            }
            if opt.crop {
                t.state.crop = st.crop;
            }
            if opt.canvas {
                t.state.canvas = st.canvas.clone();
            }
            t.state.adopt_masks();
            t.is_dirty = true;
            touched.push(t.id);
            n += 1;
        }
        if n == 0 {
            return;
        }
        for id in touched {
            self.make_strip_thumb(id);
        }
        self.flash(&trf("Settings synced to %d images", &[&n]));
        self.schedule_session_save();
    }

    pub fn has_copied_settings(&self) -> bool { self.copied_settings.is_some() }

    pub fn copy_settings(&mut self) {
        self.copied_settings = Some(self.current_doc().map(|d| d.state.clone()).unwrap_or_else(|| self.state()));
        self.flash(&tr("Settings copied"));
    }

    /// Pastes copied settings (layers, crop and canvas) onto the selected images.
    pub fn paste_settings(&mut self, ids: &HashSet<Uuid>) {
        let Some(c) = self.copied_settings.clone() else { return };
        let active = self.active_id;
        let mut touched = vec![];
        for t in self.docs.iter_mut().filter(|d| ids.contains(&d.id) && Some(d.id) != active) {
            t.undo.push(t.state.clone());
            t.redo.clear();
            t.state.layers = c.portable(&c.layers).iter().map(|l| l.reidentified()).collect();
            t.state.crop = c.crop;
            t.state.canvas = c.canvas.clone();
            t.state.adopt_masks();
            t.is_dirty = true;
            touched.push(t.id);
        }
        if active.map(|a| ids.contains(&a)).unwrap_or(false) {
            self.edit(None, |s| {
                s.layers = c.portable(&c.layers).iter().map(|l| l.reidentified()).collect();
                s.crop = c.crop;
                s.canvas = c.canvas.clone();
            });
        }
        for id in touched {
            self.make_strip_thumb(id);
        }
        self.flash(&trf("Settings pasted to %d images", &[&ids.len()]));
        self.schedule_session_save();
    }

    /// Flag (P / X / U), stars (0–5) and color label of the selected photos (or the active one),
    /// one undo step per photo. With Caps Lock on, moves to the next photo (Lightroom auto advance).
    pub fn set_marks(&mut self, flag: Option<i64>, stars: Option<u8>, label: Option<&str>) {
        let mut ids = self.strip_selection.clone();
        let cur = if self.module == Module::Lab { self.active_id } else { self.focus };
        if ids.is_empty() || cur.map(|c| !ids.contains(&c)).unwrap_or(false) && ids.len() <= 1 {
            ids = cur.into_iter().collect();
        }
        if ids.is_empty() {
            return;
        }
        // a label pressed again on photos that all have it removes it
        let label = label.map(|l| {
            let all = ids.iter().filter_map(|id| self.slot(*id)).all(|d| d.state.label == l);
            if all { String::new() } else { l.to_string() }
        });
        let apply = |s: &mut DocumentState| {
            if let Some(f) = flag {
                s.flag = f > 0;
                s.reject = f < 0;
            }
            if let Some(r) = stars {
                s.rating = r.min(5);
            }
            if let Some(l) = &label {
                s.label = l.clone();
            }
        };
        let active = self.active_id;
        for t in self.docs.iter_mut().filter(|d| ids.contains(&d.id) && Some(d.id) != active) {
            let before = t.state.clone();
            apply(&mut t.state);
            if t.state != before {
                t.undo.push(before);
                t.redo.clear();
                t.is_dirty = true;
            }
        }
        if active.map(|a| ids.contains(&a)).unwrap_or(false) {
            self.edit(None, apply);
        }
        let n = ids.len();
        let msg = match (flag, stars, &label) {
            (Some(1), _, _) => tr("Flagged"),
            (Some(-1), _, _) => tr("Rejected"),
            (Some(_), _, _) => tr("Flag removed"),
            (_, Some(0), _) => tr("Stars cleared"),
            (_, Some(1), _) => tr("1 star"),
            (_, Some(s), _) => trf("%d stars", &[&s]),
            (_, _, Some(l)) if l.is_empty() => tr("Label removed"),
            (_, _, Some(l)) => tr(label_name(l)),
            _ => String::new(),
        };
        if !msg.is_empty() {
            self.flash(&if n > 1 { format!("{msg} · {}", trf("%d images", &[&n])) } else { msg });
        }
        self.mark_view_dirty_soft();
        self.schedule_session_save();
        if self.caps_lock && n == 1 {
            self.activate_next(1);
        }
    }

    pub fn set_rating(&mut self, flag: Option<bool>, stars: Option<u8>) { self.set_marks(flag.map(|f| if f { 1 } else { 0 }), stars, None); }

    pub fn reset_settings(&mut self, ids: &HashSet<Uuid>) { self.reset_parts(ids, ResetParts::ALL); }

    /// Resets only the chosen parts (effects, masks, crop, canvas) of the given images; one undo step each.
    pub fn reset_parts(&mut self, ids: &HashSet<Uuid>, parts: ResetParts) {
        let active = self.active_id;
        let mut touched = vec![];
        for t in self.docs.iter_mut().filter(|d| ids.contains(&d.id) && Some(d.id) != active) {
            t.undo.push(t.state.clone());
            t.redo.clear();
            parts.apply(&mut t.state);
            t.is_dirty = true;
            touched.push(t.id);
        }
        if active.map(|a| ids.contains(&a)).unwrap_or(false) {
            self.edit(None, |s| parts.apply(s));
            if parts.masks {
                self.selected_mask = None;
            }
        }
        for id in touched {
            self.make_strip_thumb(id);
        }
        self.schedule_session_save();
    }

    // MARK: - Saving (the album saves itself)

    /// Edits are written to the album shortly after they happen (batched).
    pub fn schedule_session_save(&mut self) {
        if self.album.is_none() {
            return;
        }
        if self.session_due.is_none() {
            self.session_due = Some(Instant::now() + Duration::from_millis(600));
        }
    }

    /// Writes every changed photo to the album; `sync` waits until it is on disk (quitting).
    pub fn save_session(&mut self, sync: bool) {
        self.session_due = None;
        self.flush_album();
        if sync {
            if let Some(a) = &self.album {
                a.flush();
            }
        }
    }

    /// Files dropped / opened / pasted: imported into the album.
    pub fn open_paths(&mut self, paths: Vec<PathBuf>) {
        let (albums, others): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.into_iter().partition(|p| p.extension().map(|e| e.eq_ignore_ascii_case(crate::catalog::EXT)).unwrap_or(false));
        if let Some(a) = albums.into_iter().next() {
            self.open_album(&a);
        }
        if !others.is_empty() {
            self.import_paths(others);
        }
    }

    pub fn open_panel(&mut self) { self.open_album_panel(); }

    /// ⌘V: files copied in the file manager are imported; a copied picture is saved into the
    /// album's folder first (`Pasted/`), then imported.
    pub fn paste_image(&mut self) {
        let Ok(mut cb) = arboard::Clipboard::new() else { return };
        if let Ok(files) = cb.get().file_list() {
            let imgs: Vec<PathBuf> = files.into_iter().filter(|p| p.is_dir() || crate::ingest::is_photo_path(p)).collect();
            if !imgs.is_empty() {
                self.import_paths(imgs);
                return;
            }
        }
        if let Ok(img) = cb.get_image() {
            let Some(dir) = self.album.as_ref().map(|a| a.dir.join("Pasted")) else {
                self.flash(&tr("Open or create an album first"));
                return;
            };
            let _ = std::fs::create_dir_all(&dir);
            let (y, mo, d, h, mi, sec) = crate::ingest::civil(crate::ingest::now_secs());
            let path = dir.join(format!("Pasted {y:04}-{mo:02}-{d:02} {h:02}{mi:02}{sec:02}.png"));
            let s = imageio::from_rgba8(img.bytes.into_owned(), img.width, img.height, "Pasted.png");
            if std::fs::write(&path, s.data.as_slice()).is_ok() {
                self.import_paths(vec![path]);
            }
            return;
        }
        self.flash(&tr("No image on the clipboard"));
    }

    // MARK: - Editing & undo

    /// Applies an edit. Edits with the same `coalesce` key in quick succession share one undo step.
    pub fn edit(&mut self, coalesce: Option<String>, body: impl FnOnce(&mut DocumentState)) {
        let browsing = self.browsing;
        let push_merge = self.browse_undo_pushed;
        let now = Instant::now();
        let merge_key = coalesce.is_some()
            && coalesce == self.last_coalesce_key
            && now.duration_since(self.last_coalesce_time) < Duration::from_secs(1);
        let Some(i) = self.active_index() else { return };
        let d = &mut self.docs[i];
        let mut s = d.state.clone();
        body(&mut s);
        // layers that arrive carrying a mask (presets, pasted layers, old depth masks) get a document mask
        s.adopt_masks();
        if s == d.state {
            return;
        }
        let mut merge = merge_key;
        if browsing {
            // all changes made while browsing a picker form one undo step
            merge = push_merge;
            self.browse_undo_pushed = true;
            self.interactive_until = now + Duration::from_millis(200);
        }
        if !merge {
            d.undo.push(d.state.clone());
            if d.undo.len() > 300 {
                d.undo.remove(0);
            }
            d.redo.clear();
        }
        self.last_coalesce_key = coalesce.clone();
        self.last_coalesce_time = now;
        if coalesce.is_some() {
            self.interactive_until = now + Duration::from_millis(250);
        }
        let old = std::mem::replace(&mut d.state, s);
        self.state_changed(&old);
    }

    /// Picker browsing session: every change until `end_browse` is a single undo step.
    pub fn begin_browse(&mut self) {
        self.browsing = true;
        self.browse_undo_pushed = false;
    }
    pub fn end_browse(&mut self) {
        self.browsing = false;
        self.browse_undo_pushed = false;
        self.last_coalesce_key = None;
    }

    pub fn undo(&mut self) {
        let Some(i) = self.active_index() else { return };
        let d = &mut self.docs[i];
        let Some(prev) = d.undo.pop() else { return };
        let cur = std::mem::replace(&mut d.state, prev);
        d.redo.push(cur.clone());
        self.last_coalesce_key = None;
        self.state_changed(&cur);
        if let Some(id) = self.selected_id {
            if self.layers().find(id).is_none() {
                self.set_selected(None);
            }
        }
    }

    pub fn redo(&mut self) {
        let Some(i) = self.active_index() else { return };
        let d = &mut self.docs[i];
        let Some(next) = d.redo.pop() else { return };
        let cur = std::mem::replace(&mut d.state, next);
        d.undo.push(cur.clone());
        self.last_coalesce_key = None;
        self.state_changed(&cur);
    }

    fn state_changed(&mut self, old: &DocumentState) {
        // A real edit always shows the real stack: a hover preview left behind (e.g. a preset
        // highlighted while its search field kept focus) would be drawn on top and hide the edit.
        self.hover_pending = None;
        self.preview_layers = None;
        // browsers forget their highlighted card, so hovering it again previews it again
        self.hover_epoch += 1;
        let new = self.state();
        if let Some(d) = self.doc_mut() {
            d.is_dirty = true;
        }
        self.thumb_due = Some(Instant::now() + Duration::from_millis(700));
        self.schedule_session_save();
        if old.crop != new.crop || old.canvas != new.canvas {
            self.update_preview_scale(true);
        }
        self.request_render();
    }

    /// Changes that should not create undo steps (UI state like expansion).
    pub fn update_layer_silently(&mut self, id: Uuid, body: impl FnMut(&mut LayerNode)) {
        let mut body = body;
        if let Some(d) = self.doc_mut() {
            d.state.layers.update(id, &mut body);
        }
        self.schedule_session_save();
        self.request_render();
    }

    // MARK: - Layer operations

    pub fn selected_layer(&self) -> Option<LayerNode> { self.selected_id.and_then(|id| self.layers().find(id).cloned()) }

    /// Setting the primary selection collapses a multi-selection.
    pub fn set_selected(&mut self, id: Option<Uuid>) {
        self.selected_id = id;
        self.selected_ids = id.into_iter().collect();
    }

    pub fn add_effect(&mut self, id: &str) {
        if !self.has_image() {
            return;
        }
        let node = LayerNode::effect(id, None, None);
        self.insert_above_selection(node);
    }

    pub fn add_lut_layer(&mut self, l: LutData) {
        let mut p = Params::default();
        p.set("lut", ParamValue::Lut(l.clone()));
        let node = LayerNode::effect("lut", Some(l.name.clone()), Some(p));
        self.insert_above_selection(node);
        self.flash(&trf("LUT added: %@", &[&l.name]));
    }

    /// A LUT & Presets layer holding a Lightroom preset → a group of editable layers that rebuild
    /// it (same mask, blend and visibility; the group's opacity is the layer's Amount).
    pub fn convert_preset_layer(&mut self, id: Uuid) {
        let Some(node) = self.layers().find(id).cloned() else { return };
        let Some(pr) = node.params.lr_preset("preset") else { return };
        let mut children = crate::lrpreset::layers(&pr);
        if children.is_empty() {
            self.flash(&tr("This preset has no settings EFFECTOR can rebuild"));
            return;
        }
        // children are listed top first (applied last)
        children.reverse();
        let mut g = LayerNode::group(&pr.name, children);
        g.opacity = (node.params.num("amount", 100.0) / 100.0).clamp(0.0, 1.0);
        g.enabled = node.enabled;
        g.blend = node.blend;
        g.mask = node.mask;
        let gid = g.id;
        self.edit(None, |s| {
            s.layers.update(id, &mut |n: &mut LayerNode| *n = g.clone());
        });
        self.selected_id = Some(gid);
        self.flash(&trf("%@ converted to layers", &[&pr.name]));
    }

    /// Adds a LUT & Presets layer with a Lightroom preset.
    pub fn add_preset_layer(&mut self, pr: crate::lrpreset::LrPreset) {
        let mut p = Params::default();
        let name = pr.name.clone();
        p.set("preset", ParamValue::Preset(pr));
        let node = LayerNode::effect("lut", Some(name.clone()), Some(p));
        self.insert_above_selection(node);
        self.flash(&trf("Preset added: %@", &[&name]));
    }

    pub fn insert_above_selection(&mut self, node: LayerNode) {
        let sel = self.selected_id;
        let nid = node.id;
        self.edit(None, |s| {
            if let Some(sel) = sel {
                if let Some((parent, index)) = s.layers.location(sel) {
                    let is_open_group = s.layers.find(sel).map(|n| n.is_group && n.expanded).unwrap_or(false);
                    if is_open_group {
                        s.layers.insert_node(node, Some(sel), 0);
                    } else {
                        s.layers.insert_node(node, parent, index);
                    }
                    return;
                }
            }
            s.layers.insert(0, node);
        });
        self.set_selected(Some(nid));
    }

    pub fn update_layer(&mut self, id: Uuid, coalesce: Option<String>, body: impl FnMut(&mut LayerNode)) {
        let mut body = body;
        self.edit(coalesce, |s| {
            s.layers.update(id, &mut body);
        });
    }

    pub fn set_param(&mut self, id: Uuid, key: &str, value: ParamValue, coalesce: bool) {
        let c = if coalesce { Some(format!("{id}-{key}")) } else { None };
        let key = key.to_string();
        self.update_layer(id, c, |n| n.params.set(&key, value.clone()));
    }

    // MARK: Selection

    pub fn is_multi_selection(&self) -> bool { self.selected_ids.len() > 1 }

    /// Click on a layer row: plain = select, shift = range, cmd = toggle.
    pub fn click(&mut self, id: Uuid, m: egui::Modifiers) {
        if m.shift {
            if let Some(anchor) = self.selection_anchor.or(self.selected_id) {
                let order: Vec<Uuid> = self.layers().flattened().iter().map(|r| r.0.id).collect();
                if let (Some(a), Some(b)) = (order.iter().position(|x| *x == anchor), order.iter().position(|x| *x == id)) {
                    self.selected_ids = order[a.min(b)..=a.max(b)].iter().copied().collect();
                    self.selected_id = Some(id);
                    return;
                }
            }
        }
        if m.command {
            if self.selected_ids.contains(&id) {
                self.selected_ids.remove(&id);
                if self.selected_id == Some(id) {
                    self.selected_id = self.order(&self.selected_ids).first().copied();
                }
            } else {
                self.selected_ids.insert(id);
                self.selected_id = Some(id);
            }
            self.selection_anchor = Some(id);
            return;
        }
        self.set_selected(Some(id));
        self.selection_anchor = Some(id);
    }

    pub fn select_all_layers(&mut self) {
        let all: Vec<Uuid> = self.layers().flattened().iter().map(|r| r.0.id).collect();
        self.selected_ids = all.iter().copied().collect();
        self.selected_id = all.first().copied();
    }

    fn all_ids(nodes: &[LayerNode], out: &mut Vec<Uuid>) {
        for n in nodes {
            out.push(n.id);
            Self::all_ids(&n.children, out);
        }
    }

    fn order(&self, ids: &HashSet<Uuid>) -> Vec<Uuid> {
        let mut all = vec![];
        Self::all_ids(self.layers(), &mut all);
        all.into_iter().filter(|i| ids.contains(i)).collect()
    }

    /// Selected nodes that are not inside another selected node, top-first.
    pub fn selection_roots(&self) -> Vec<Uuid> {
        let sel: HashSet<Uuid> = if self.selected_ids.is_empty() { self.selected_id.into_iter().collect() } else { self.selected_ids.clone() };
        let layers = self.layers();
        self.order(&sel).into_iter().filter(|id| !sel.iter().any(|o| o != id && layers.contains_inside(*id, *o))).collect()
    }

    pub fn delete_selected(&mut self) {
        let roots = self.selection_roots();
        let Some(first) = roots.first().copied() else { return };
        let loc = self.layers().location(first);
        let r2 = roots.clone();
        self.edit(None, |s| {
            for id in &r2 {
                s.layers.remove_node(*id);
            }
        });
        match loc {
            Some((parent, index)) => {
                let siblings: Vec<LayerNode> =
                    parent.and_then(|p| self.layers().find(p).map(|n| n.children.clone())).unwrap_or_else(|| self.layers().to_vec());
                if siblings.is_empty() {
                    self.set_selected(parent);
                } else {
                    self.set_selected(Some(siblings[index.min(siblings.len() - 1)].id));
                }
            }
            None => self.set_selected(None),
        }
    }

    pub fn duplicate_selected(&mut self) {
        let roots = self.selection_roots();
        if roots.is_empty() {
            return;
        }
        let mut copies = vec![];
        let copy_word = tr("copy");
        self.edit(None, |s| {
            for id in &roots {
                let (Some(n), Some((parent, index))) = (s.layers.find(*id).cloned(), s.layers.location(*id)) else { continue };
                let mut c = n.reidentified();
                c.name = format!("{} {}", n.name, copy_word);
                copies.push(c.id);
                s.layers.insert_node(c, parent, index);
            }
        });
        self.selected_ids = copies.iter().copied().collect();
        self.selected_id = copies.first().copied();
    }

    /// Groups the selection (all selected layers go into one new group, keeping their order).
    pub fn group_selected(&mut self) {
        if !self.has_image() {
            return;
        }
        let roots = self.selection_roots();
        let loc = roots.first().and_then(|f| self.layers().location(*f));
        let Some((parent, index)) = loc else {
            let g = LayerNode::group(&tr("Group"), vec![]);
            let gid = g.id;
            self.edit(None, |s| s.layers.insert(0, g));
            self.set_selected(Some(gid));
            return;
        };
        let nodes: Vec<LayerNode> = roots.iter().filter_map(|r| self.layers().find(*r).cloned()).collect();
        let g = LayerNode::group(&tr("Group"), nodes);
        let gid = g.id;
        self.edit(None, |s| {
            for id in &roots {
                s.layers.remove_node(*id);
            }
            let parent_ok = parent.map(|p| s.layers.find(p).is_some()).unwrap_or(true);
            if parent_ok {
                let count = parent.and_then(|p| s.layers.find(p).map(|n| n.children.len())).unwrap_or(s.layers.len());
                s.layers.insert_node(g, parent, index.min(count));
            } else {
                s.layers.insert(0, g);
            }
        });
        self.set_selected(Some(gid));
    }

    /// Applies a change to every selected layer as one undo step.
    pub fn update_selected(&mut self, coalesce: Option<String>, body: impl FnMut(&mut LayerNode)) {
        let ids = self.selection_roots();
        let mut body = body;
        self.edit(coalesce, |s| {
            for id in &ids {
                s.layers.update(*id, &mut body);
            }
        });
    }

    pub fn toggle_selected_visibility(&mut self) {
        let ids = self.selection_roots();
        let Some(first) = ids.first().and_then(|f| self.layers().find(*f)) else { return };
        let on = !first.enabled;
        self.edit(None, |s| {
            for id in &ids {
                s.layers.update(*id, &mut |n| n.enabled = on);
            }
        });
    }

    pub fn ungroup_selected(&mut self) {
        let Some(id) = self.selected_id else { return };
        let Some(g) = self.layers().find(id).cloned() else { return };
        if !g.is_group {
            return;
        }
        let Some((parent, index)) = self.layers().location(id) else { return };
        let g2 = g.clone();
        self.edit(None, |s| {
            s.layers.remove_node(id);
            for (i, c) in g2.children.iter().enumerate() {
                let mut c = c.clone();
                if g2.opacity < 1.0 {
                    c.opacity *= g2.opacity;
                }
                s.layers.insert_node(c, parent, index + i);
            }
        });
        self.set_selected(g.children.first().map(|c| c.id));
    }

    pub fn toggle_visibility(&mut self, id: Uuid) { self.update_layer(id, None, |n| n.enabled = !n.enabled); }

    pub fn reset_params(&mut self, id: Uuid) {
        let Some(n) = self.layers().find(id).cloned() else { return };
        if n.is_group {
            return;
        }
        let fresh = LayerNode::effect(&n.effect_id, None, None);
        self.update_layer(id, None, |l| l.params = fresh.params.clone());
    }

    /// Resets the layer to the effect defaults and applies a look's values.
    pub fn apply_look(&mut self, id: Uuid, look: &Look) {
        let Some(n) = self.layers().find(id).cloned() else { return };
        if n.is_group {
            return;
        }
        let mut p = LayerNode::effect(&n.effect_id, None, None).params;
        for (k, v) in &look.values {
            p.set(k, v.clone());
        }
        // keep the seed so browsing looks doesn't reshuffle noise
        if let Some(seed) = n.params.get("seed") {
            p.set("seed", seed.clone());
        }
        p.set("_look", ParamValue::Text(look.id.clone()));
        self.update_layer(id, None, |l| l.params = p.clone());
    }

    /// Moves several layers (kept in order) relative to `target`.
    pub fn move_layers(&mut self, ids: &[Uuid], target: Uuid, pos: DropPosition) {
        let layers = self.layers().to_vec();
        let ids: Vec<Uuid> = ids.iter().copied().filter(|id| *id != target && !layers.contains_inside(target, *id)).collect();
        if ids.is_empty() {
            return;
        }
        self.edit(None, |s| {
            let nodes: Vec<LayerNode> = ids.iter().filter_map(|id| s.layers.remove_node(*id)).collect();
            let Some((parent, index)) = s.layers.location(target) else {
                for n in nodes.into_iter().rev() {
                    s.layers.insert(0, n);
                }
                return;
            };
            for (i, n) in nodes.into_iter().enumerate() {
                match pos {
                    DropPosition::Above => s.layers.insert_node(n, parent, index + i),
                    DropPosition::Below => s.layers.insert_node(n, parent, index + 1 + i),
                    DropPosition::Inside => s.layers.insert_node(n, Some(target), i),
                }
            }
        });
        if pos == DropPosition::Inside {
            self.update_layer_silently(target, |n| n.expanded = true);
        }
    }

    pub fn move_to_root_bottom(&mut self, ids: &[Uuid]) {
        let ids = ids.to_vec();
        self.edit(None, |s| {
            let nodes: Vec<LayerNode> = ids.iter().filter_map(|id| s.layers.remove_node(*id)).collect();
            s.layers.extend(nodes);
        });
    }

    /// Move selected layer up / down among siblings (keyboard).
    pub fn nudge_selected(&mut self, delta: i64) {
        let Some(id) = self.selected_id else { return };
        let Some((parent, index)) = self.layers().location(id) else { return };
        self.edit(None, |s| {
            let Some(n) = s.layers.remove_node(id) else { return };
            s.layers.insert_node(n, parent, (index as i64 + delta).max(0) as usize);
        });
    }

    /// Saves the whole layer stack as a user preset (asks for a name).
    pub fn save_stack_as_preset(&mut self) {
        if !self.has_image() || self.layers().is_empty() {
            return;
        }
        self.dialog = Some(Dialog::Prompt { title: tr("Save as Preset"), label: tr("Name"), text: tr("My Preset"), kind: PromptKind::SaveStackPreset });
    }

    /// Adds layers as a user preset with a thumbnail rendered from the current image.
    pub fn add_preset(&mut self, name: &str, layers: &[LayerNode]) {
        // masks travel inside the preset, so it works on other images too
        let layers = &self.state().portable(layers);
        let thumb = self.render_thumbnail_blocking(&resolve_masks(layers, &[]), 240.0).and_then(|(px, w, h)| {
            let rgb: Vec<u8> = px.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            let mut out = vec![];
            jpeg_encoder::Encoder::new(&mut out, 80).encode(&rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb).ok()?;
            Some(out)
        });
        presets::add(name, layers, thumb);
        self.regenerate_preset_thumbs();
    }

    /// Temporary preview while hovering / browsing (None clears it, with a short delay so moving
    /// between cards doesn't flicker back to the original).
    pub fn hover_preview(&mut self, layers: Option<Vec<LayerNode>>) {
        if !settings::get().hover_preview && layers.is_some() {
            return;
        }
        let delay = if layers.is_none() { 180 } else { 60 };
        self.hover_pending = Some((layers, Instant::now() + Duration::from_millis(delay)));
        // the pointer may stop right on the card: without this no frame comes to apply it
        self.ctx.request_repaint_after(Duration::from_millis(delay + 5));
    }

    pub fn set_preview_layers(&mut self, layers: Option<Vec<LayerNode>>) {
        self.hover_pending = None;
        if self.preview_layers != layers {
            self.preview_layers = layers;
            self.request_render();
        }
    }

    pub fn preset_preview_layers(&self, p: &Preset) -> Vec<LayerNode> {
        let mut g = LayerNode::group(&p.display_name(), p.layers.clone());
        g.expanded = false;
        vec![g]
    }

    pub fn apply_preset(&mut self, p: &Preset) {
        if !self.has_image() {
            return;
        }
        let mut g = LayerNode::group(&p.display_name(), p.layers.iter().map(|l| l.reidentified()).collect());
        g.expanded = false;
        let gid = g.id;
        self.edit(None, |s| s.layers.insert(0, g));
        self.set_selected(Some(gid));
        self.flash(&trf("Preset applied: %@", &[&p.display_name()]));
    }

    // MARK: - Rendering

    pub fn request_render(&mut self) { self.render_pending = true; }

    /// Dev/test: one frame of a simulated slider drag on the selected layer.
    pub fn debug_drag_step(&mut self, n: u64) {
        let Some(id) = self.selected_id else { return };
        let Some(node) = self.layers().find(id).cloned() else { return };
        let Some(eff) = effects::effect(&node.effect_id) else { return };
        let sliders: Vec<_> = eff.params.iter().filter_map(|d| match &d.kind {
            ParamKind::Slider { min, max, .. } => Some((d.key.clone(), *min, *max)),
            _ => None,
        }).collect();
        if sliders.is_empty() { return; }
        let (k, min, max) = &sliders[(n / 40) as usize % sliders.len()];
        let t = ((n % 40) as f64) / 39.0;
        self.set_param(id, k, ParamValue::Number(min + (max - min) * t), true);
    }

    /// Dev/test: browse to gradient number `n` on the selected layer (like the gradient picker).
    pub fn debug_gradient_step(&mut self, n: usize) {
        let Some(id) = self.selected_id else { return };
        let all = crate::swatches::all_gradients();
        let g = all[n % all.len()].clone();
        self.set_param(id, "gradient", ParamValue::Gradient(g), false);
    }

    pub fn debug_render_state(&self) -> String {
        format!(
            "render: gen={} pending={} running={} is_rendering={} display_gen={} has_output={}",
            self.render_gen, self.render_pending, self.render_running, self.is_rendering, self.display_gen, self.output.is_some()
        )
    }

    /// Does the stack (or the effect / preset being previewed) draw a fine pixel pattern?
    fn has_fine_pattern(&self) -> bool {
        fn any(nodes: &[LayerNode]) -> bool {
            nodes.iter().any(|n| n.enabled && (any(&n.children) || (!n.is_group && crate::effects::effect(&n.effect_id).map(|e| e.fine_pattern).unwrap_or(false))))
        }
        any(self.layers()) || self.preview_layers.as_deref().map(any).unwrap_or(false)
    }

    /// Size of the image on screen in physical pixels (None before the first layout).
    fn display_target(&self) -> Option<(usize, usize)> {
        let (w, h) = self.output_size();
        let z = self.display_zoom() * self.pixels_per_point;
        if w == 0 || z <= 0.0 || self.viewport.x <= 10.0 {
            return None;
        }
        Some((((w as f64 * z).round() as usize).max(1), ((h as f64 * z).round() as usize).max(1)))
    }

    fn current_scale(&mut self) -> f64 {
        let mut s = self.preview_scale;
        // dots, dither and characters at a reduced scale make patterns the export doesn't have:
        // render them at full resolution and let the display copy shrink them properly
        let fine = self.has_fine_pattern();
        if fine {
            s = 1.0;
        }
        let big = self.source().map(|x| x.width.max(x.height) > 4500).unwrap_or(false);
        if Instant::now() < self.interactive_until && s > 0.3 && (!fine || big) {
            s *= 0.5;
            self.refine_at = Some(Instant::now() + Duration::from_millis(300));
        }
        s
    }

    fn kick_render(&mut self) {
        if !self.render_pending || self.render_running {
            return;
        }
        let Some(src) = self.source() else { return };
        self.render_pending = false;
        self.render_running = true;
        self.render_started = Instant::now();
        self.is_rendering = true;
        let st = self.state();
        let mut layers = st.render_layers();
        if let Some(pv) = &self.preview_layers {
            let mut l = resolve_masks(pv, &st.masks);
            l.extend(layers);
            layers = l;
        }
        let scale = self.current_scale();
        self.render_gen += 1;
        self.render.request(RenderRequest {
            generation: self.render_gen,
            layers,
            source: src,
            crop: st.crop,
            canvas: st.active_canvas().cloned(),
            scale,
            want_crop_view: self.is_cropping,
            show_clipping: self.show_clipping,
            want_histogram: settings::get().histogram_open,
            mask_overlay: self.mask_overlay(),
            display_size: self.display_target(),
        });
        self.last_display_target = self.display_target();
    }

    /// Starts subject detection on the active image when something needs it; re-renders when it lands.
    fn tick_subject(&mut self, ctx: &egui::Context) {
        let Some(src) = self.source() else { return };
        let st = self.state();
        let mut needs = self.mask_overlay().map(|m| m.needs_subject()).unwrap_or(false) || crate::subject::layers_need_subject(&st.render_layers());
        if let Some(pv) = &self.preview_layers {
            needs |= crate::subject::layers_need_subject(&resolve_masks(pv, &st.masks));
        }
        if needs && crate::subject::get(src.id).is_none() {
            if !crate::subject::model_available() {
                if !self.subject_missing_warned {
                    self.subject_missing_warned = true;
                    self.flash(&tr("Subject detection model not found: reinstall EFFECTOR"));
                }
            } else {
                let c = ctx.clone();
                crate::subject::request(&src, move || c.request_repaint());
            }
        }
        let g = crate::subject::generation();
        if g != self.subject_gen {
            self.subject_gen = g;
            self.request_render();
            if let Some(id) = self.active_id {
                self.make_strip_thumb(id);
            }
        }
        if crate::subject::is_running(src.id) {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    /// Subject detection is running on the active image.
    pub fn subject_busy(&self) -> bool { self.source().map(|s| crate::subject::is_running(s.id)).unwrap_or(false) }

    /// Picks a preview resolution matching what is on screen (quantized to avoid churn).
    pub fn output_size(&self) -> (usize, usize) {
        let Some(src) = self.source() else { return (0, 0) };
        let st = self.state();
        let (w, h) = src.cropped_size(&st.crop);
        match st.active_canvas() {
            None => (w, h),
            Some(c) => {
                let (s, _) = c.layout(w as f64, h as f64);
                (s.0 as usize, s.1 as usize)
            }
        }
    }

    pub fn update_preview_scale(&mut self, force: bool) {
        if self.source().is_none() || self.viewport.x <= 10.0 {
            return;
        }
        let (cw, ch) = self.output_size();
        let long_side = cw.max(ch) as f64;
        let fit = (self.viewport.x as f64 / cw as f64).min(self.viewport.y as f64 / ch as f64);
        self.fit_zoom = fit;
        let z = self.zoom().unwrap_or(fit);
        let mut needed = z * self.pixels_per_point;
        needed = needed.max(600.0 / long_side).min(1.0);
        // quantize to 1/4 octave steps
        let q = 2f64.powf((needed.log2() * 4.0).ceil() / 4.0);
        let new_scale = q.min(1.0);
        if force || (new_scale - self.preview_scale).abs() > 1e-6 {
            self.preview_scale = new_scale;
            self.request_render();
        }
    }

    pub fn display_zoom(&self) -> f64 { self.zoom().unwrap_or(self.fit_zoom) }

    pub fn set_zoom(&mut self, z: Option<f64>) {
        if let Some(d) = self.doc_mut() {
            match z {
                Some(z) => d.zoom = Some(z.clamp(0.02, 32.0)),
                None => {
                    d.zoom = None;
                    d.pan = egui::Vec2::ZERO;
                }
            }
        }
        self.update_preview_scale(false);
    }

    pub fn zoom_in(&mut self) { self.set_zoom(Some(self.display_zoom() * 1.25)); }
    pub fn zoom_out(&mut self) { self.set_zoom(Some(self.display_zoom() / 1.25)); }
    pub fn zoom_actual(&mut self) { self.set_zoom(Some(1.0 / self.pixels_per_point)); }

    /// Called every frame: timers, worker results, pending renders.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        self.tick_album(ctx);
        let now = Instant::now();
        // Image Overlay: the built-in textures are downloaded the first time a layer uses them
        if !crate::textures::is_ready() && crate::textures::download_state() == crate::textures::Download::Idle {
            let uses = self.has_image()
                && (crate::textures::layers_use_library(self.layers()) || self.preview_layers.as_deref().map(crate::textures::layers_use_library).unwrap_or(false));
            if uses {
                crate::textures::ensure_library(false);
            }
        }
        if crate::textures::generation() != self.tex_gen {
            self.tex_gen = crate::textures::generation();
            self.request_render();
            self.regenerate_thumbnails();
        }
        for name in crate::model::take_removed_notice() {
            self.flash(&trf("%@ was removed from EFFECTOR and was left out", &[&tr(name)]));
        }
        // render results
        // Watchdog: a render thread that died or hangs must never freeze the preview for good.
        if self.render_running && (self.render.is_dead() || now.duration_since(self.render_started) > Duration::from_secs(20)) {
            settings::log_error(if self.render.is_dead() { "render thread died, restarting it" } else { "render took over 20 s, restarting the render thread" });
            self.render = RenderWorker::start(ctx.clone());
            self.render_running = false;
            self.render_pending = true;
        }
        while let Ok(msg) = self.render.results.try_recv() {
            self.render_running = false;
            let r = match msg {
                RenderMsg::Done(r) => r,
                RenderMsg::Failed(generation) => {
                    settings::log_error(&format!("render {generation} failed"));
                    self.is_rendering = self.render_pending;
                    continue;
                }
            };
            if r.generation == self.render_gen || self.output.is_none() {
                self.output = Some(r.output);
                self.original = Some(r.original);
                self.display = Some(r.display);
                self.display_original = Some(r.display_original);
                if r.histogram.is_some() {
                    self.histogram = r.histogram;
                }
                if r.crop_view.is_some() {
                    self.crop_view = r.crop_view;
                }
                self.mask_view = r.mask_view;
                self.display_gen += 1;
            }
            self.is_rendering = self.render_pending;
        }
        // thumbnails
        while let Ok(t) = self.thumbs.results.try_recv() {
            match t {
                ThumbResult::Effect { generation, id, rgba, w, h } => {
                    if generation == self.effects_gen {
                        let tex = ctx.load_texture(format!("fx-{id}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), Default::default());
                        self.effect_thumbs.insert(id, tex);
                    }
                }
                ThumbResult::Preset { generation, id, rgba, w, h } => {
                    if generation == self.presets_gen {
                        let tex = ctx.load_texture(format!("pr-{id}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), Default::default());
                        self.preset_thumbs.insert(id, tex);
                    }
                }
                ThumbResult::Strip { doc, rgba, w, h, .. } => {
                    let tex = ctx.load_texture(format!("strip-{doc}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), thumb_options());
                    if let Some(d) = self.slot_mut(doc) {
                        d.thumb = Some(tex);
                        d.thumb_kind = None;
                    }
                }
            }
        }
        if let Some((layers, at)) = self.hover_pending.clone() {
            if now >= at {
                self.set_preview_layers(layers);
            } else {
                ctx.request_repaint_after(at - now);
            }
        }
        if let Some(at) = self.refine_at {
            if now >= at {
                self.refine_at = None;
                self.request_render();
            } else {
                ctx.request_repaint_after(at - now);
            }
        }
        if let Some(at) = self.thumb_due {
            if now >= at {
                self.thumb_due = None;
                if let Some(id) = self.active_id {
                    if !self.edit_pending.contains(&id) {
                        self.make_strip_thumb(id);
                    } else {
                        // one render at a time per photo: try again when the running one lands
                        self.thumb_due = Some(now + Duration::from_millis(300));
                    }
                }
            } else {
                ctx.request_repaint_after(at - now);
            }
        }
        if let Some(at) = self.session_due {
            if now >= at {
                self.session_due = None;
                self.save_session(false);
            } else {
                ctx.request_repaint_after(at - now);
            }
        }
        if let Some((_, at)) = &self.toast {
            if now.duration_since(*at) > Duration::from_millis(2200) {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        if let Some((c, total)) = &self.export_counter {
            self.export_progress = Some(format!("{} / {total}", c.load(std::sync::atomic::Ordering::Relaxed).min(*total)));
        }
        if let Some(rx) = &self.export_rx {
            if let Ok(r) = rx.try_recv() {
                self.export_rx = None;
                self.is_exporting = false;
                self.export_progress = None;
                self.export_counter = None;
                self.show_export = false;
                match r {
                    Ok(msg) => self.flash(&msg),
                    Err(e) => self.alert(&tr("Export failed"), &e),
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        if let Some(rx) = &self.copy_rx {
            if let Ok(r) = rx.try_recv() {
                self.copy_rx = None;
                self.is_exporting = false;
                if let Some((px, w, h)) = r {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_image(arboard::ImageData { width: w, height: h, bytes: std::borrow::Cow::Owned(px) });
                        self.flash(&tr("Image copied to clipboard"));
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.tick_subject(ctx);
        if self.update_check_auto && !self.update_announced {
            match crate::updater::current() {
                crate::updater::State::Available { version, .. } => {
                    self.update_announced = true;
                    if settings::get().skipped_version != version {
                        self.show_update_popup = true;
                    }
                }
                crate::updater::State::UpToDate | crate::updater::State::Failed(_) => self.update_announced = true,
                _ => {}
            }
        }
        // the display copy is made for the on-screen size: zooming asks for a new one (the layers
        // come from the render cache, so only the shrinking runs again)
        if self.has_image() && !self.render_pending && self.display_target() != self.last_display_target {
            self.request_render();
        }
        self.kick_render();
        if self.render_running || self.render_pending {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    // MARK: Randomize / copy & paste layers

    /// Rolls new random values for a layer's sliders, menus and seed (one undo step).
    pub fn randomize_params(&mut self, id: Uuid) {
        let Some(n) = self.layers().find(id).cloned() else { return };
        if n.is_group {
            return;
        }
        let Some(eff) = effects::effect(&n.effect_id) else { return };
        let mut rng = crate::swatches::SplitMix::new(rand_seed());
        let mut p = n.params.clone();
        for d in &eff.params {
            match &d.kind {
                ParamKind::Slider { min, max, step, curve, .. } => {
                    let mut v = min + (max - min) * rng.unit().powf(*curve);
                    if *step > 0.0 {
                        v = (v / step).round() * step;
                    }
                    p.set(&d.key, ParamValue::Number(v.clamp(*min, *max)));
                }
                ParamKind::Choice(o, _) | ParamKind::Segmented(o, _) => {
                    if !o.is_empty() {
                        let r = (rng.next() % o.len() as u64) as usize;
                        p.set(&d.key, ParamValue::Choice(o[r].id.clone()));
                    }
                }
                ParamKind::Seed => p.set(&d.key, ParamValue::Number((1 + rng.next() % 9999) as f64)),
                _ => {}
            }
        }
        p.values.remove("_look");
        self.update_layer(id, None, |l| l.params = p.clone());
    }

    pub fn copy_layers(&mut self) {
        let nodes: Vec<LayerNode> = self.selection_roots().iter().filter_map(|id| self.layers().find(*id).cloned()).collect();
        if nodes.is_empty() {
            return;
        }
        let nodes = self.state().portable(&nodes);
        if let (Ok(json), Ok(mut cb)) = (serde_json::to_string(&nodes), arboard::Clipboard::new()) {
            let _ = cb.set_text(format!("{LAYERS_CLIP_PREFIX}{json}"));
            self.flash(&trf("%d layers copied", &[&nodes.len()]));
        }
    }

    pub fn paste_layers(&mut self) {
        if !self.has_image() {
            return;
        }
        let nodes: Option<Vec<LayerNode>> = arboard::Clipboard::new()
            .ok()
            .and_then(|mut c| c.get_text().ok())
            .and_then(|t| t.strip_prefix(LAYERS_CLIP_PREFIX).map(|s| s.to_string()))
            .and_then(|j| serde_json::from_str(&j).ok());
        let Some(nodes) = nodes else {
            self.flash(&tr("No layers to paste"));
            return;
        };
        let fresh: Vec<LayerNode> = nodes.iter().map(|n| n.reidentified()).collect();
        let sel = self.selected_id;
        let f2 = fresh.clone();
        self.edit(None, |s| {
            let (mut parent, mut index) = (None, 0);
            if let Some((p, i)) = sel.and_then(|x| s.layers.location(x)) {
                parent = p;
                index = i;
            }
            for (i, n) in f2.into_iter().enumerate() {
                s.layers.insert_node(n, parent, index + i);
            }
        });
        self.selected_ids = fresh.iter().map(|n| n.id).collect();
        self.selected_id = fresh.first().map(|n| n.id);
        self.flash(&trf("%d layers pasted", &[&fresh.len()]));
    }

    pub fn toggle_presentation(&mut self, ctx: &egui::Context) {
        if !self.has_image() && !self.presenting {
            return;
        }
        self.show_effect_browser = false;
        self.show_command_palette = false;
        self.presenting = !self.presenting;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.presenting));
        if self.presenting {
            self.set_zoom(None);
            self.flash(&format!("{} · F {} {}", tr("Full screen preview"), tr("or"), if crate::shortcuts::IS_MAC { "⎋" } else { "Esc" }));
        } else {
            self.set_zoom(None);
        }
    }

    // MARK: - Thumbnails

    pub fn regenerate_thumbnails(&mut self) {
        let Some(src) = self.source() else { return };
        self.effects_gen += 1;
        self.effect_thumbs.clear();
        self.thumbs.send(ThumbJob::Effects { source: src, crop: self.state().crop, generation: self.effects_gen });
        self.regenerate_preset_thumbs();
    }

    pub fn regenerate_preset_thumbs(&mut self) {
        let Some(src) = self.source() else { return };
        self.presets_gen += 1;
        let list: Vec<(Uuid, Vec<LayerNode>)> = presets::all().into_iter().map(|p| (p.id, p.layers)).collect();
        self.thumbs.send(ThumbJob::Presets { source: src, crop: self.state().crop, presets: list, generation: self.presets_gen });
    }

    pub fn render_thumbnail_blocking(&self, layers: &[LayerNode], size: f64) -> Option<(Vec<u8>, usize, usize)> {
        let src = self.source()?;
        let (tx, rx) = std::sync::mpsc::channel();
        self.thumbs.send(ThumbJob::Render { source: src, crop: self.state().crop, layers: layers.to_vec(), size, reply: tx });
        rx.recv_timeout(Duration::from_secs(20)).ok().flatten()
    }

    // MARK: - Export

    /// The images to export (in filmstrip order), with what the export needs from each.
    pub fn export_jobs(&self, ids: &HashSet<Uuid>) -> Vec<crate::export::Job> {
        let order: Vec<Uuid> = self.view.iter().filter(|i| ids.contains(i)).copied().chain(self.docs.iter().map(|d| d.id).filter(|i| ids.contains(i) && !self.view.contains(i))).collect();
        order
            .iter()
            .filter_map(|id| self.slot(*id))
            .map(|d| crate::export::Job {
                name: d.file_name.clone(),
                data: None,
                source: d.source.clone(),
                state: d.state.clone(),
                file_path: d.file_path.clone(),
                project_path: None,
                full_size: d.source.as_ref().map(|s| crate::export::full_size(s, &d.state)).unwrap_or((0, 0)),
                taken: (d.meta.taken != 0).then(|| {
                    let (year, month, day, hour, minute, second) = crate::ingest::civil(d.meta.taken);
                    crate::exif::DateTaken { year, month, day, hour, minute, second }
                }),
            })
            .collect()
    }

    /// Exports in the background; the dialog closes and a message shows when it is done.
    pub fn start_export(&mut self, s: crate::export::ExportSettings, jobs: Vec<crate::export::Job>, planned: Vec<crate::export::Planned>, existing: crate::export::Existing) {
        if planned.is_empty() {
            return;
        }
        self.is_exporting = true;
        let total = planned.len();
        let progress = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        self.export_counter = Some((progress.clone(), total));
        self.export_progress = Some(format!("0 / {total}"));
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_rx = Some(rx);
        let repaint = self.ctx.clone();
        std::thread::spawn(move || {
            let r = crate::export::run(&s, jobs, planned, existing, progress);
            let _ = tx.send(r);
            repaint.request_repaint();
        });
    }

    pub fn copy_result(&mut self) {
        let Some(src) = self.source() else { return };
        self.is_exporting = true;
        let st = self.state();
        let (tx, rx) = std::sync::mpsc::channel();
        self.copy_rx = Some(rx);
        let repaint = self.ctx.clone();
        std::thread::spawn(move || {
            let tex = src.make_texture(&st.crop, 1.0);
            let mut layers = st.render_layers();
            let extras = crate::renderer::Extras::for_render(&src, &st.crop, &layers, true);
            let out = crate::renderer::Renderer::new(false).render(&layers, &tex, crate::worker::content_key(src.id, &st.crop), true, st.active_canvas(), extras);
            let px = imageio::read_rgba8(&out);
            let _ = tx.send(Some((px, out.width(), out.height())));
            repaint.request_repaint();
        });
    }

    // MARK: - Crop

    pub fn begin_crop(&mut self) {
        if !self.has_image() {
            return;
        }
        self.crop_draft = self.state().crop;
        self.is_cropping = true;
        self.tool = Tool::Crop;
        self.show_original = false;
        self.request_render();
    }

    pub fn commit_crop(&mut self) {
        let c = self.crop_draft;
        self.is_cropping = false;
        if self.tool == Tool::Crop {
            self.tool = Tool::Edit;
        }
        self.edit(None, |s| s.crop = c);
        self.set_zoom(None);
        self.regenerate_thumbnails();
    }

    pub fn cancel_crop(&mut self) {
        self.is_cropping = false;
        if self.tool == Tool::Crop {
            self.tool = Tool::Edit;
        }
        self.request_render();
    }

    // MARK: - Tools (right sidebar)

    /// Switches the right sidebar tool. Leaving Crop applies the crop (like Lightroom).
    pub fn set_tool(&mut self, t: Tool) {
        if t == self.tool && !(t == Tool::Crop && !self.is_cropping) {
            return;
        }
        if self.is_cropping && t != Tool::Crop {
            self.commit_crop();
        }
        if t != Tool::Masks {
            self.mask_draw = None;
            self.mask_draw_into = None;
        }
        self.tool = t;
        match t {
            Tool::Crop => {
                if !self.is_cropping {
                    self.begin_crop();
                }
            }
            Tool::Masks => {
                let st = self.state();
                if self.selected_mask.map(|id| st.mask(id).is_none()).unwrap_or(true) {
                    // the mask of the selected layer, else the first one
                    let from_layer = self.selected_layer().and_then(|l| l.mask).map(|r| r.id).filter(|id| st.mask(*id).is_some());
                    self.selected_mask = from_layer.or(st.masks.first().map(|m| m.id));
                }
            }
            _ => {}
        }
        self.request_render();
    }

    /// Same tool again goes back to Edit (shortcuts toggle, like Lightroom).
    pub fn toggle_tool(&mut self, t: Tool) {
        if !self.has_image() {
            return;
        }
        self.set_tool(if self.tool == t { Tool::Edit } else { t });
    }

    // MARK: - Masks

    /// What the Masks tool shows as a red overlay (the selected mask), if anything.
    pub fn mask_overlay(&self) -> Option<Mask> {
        if self.tool != Tool::Masks || !settings::get().mask_overlay {
            return None;
        }
        let id = self.selected_mask?;
        self.state().mask(id).cloned().filter(|m| m.is_active())
    }

    pub fn update_mask(&mut self, id: Uuid, coalesce: Option<String>, body: impl FnOnce(&mut Mask)) {
        self.edit(coalesce, |s| {
            if let Some(m) = s.masks.iter_mut().find(|m| m.id == id) {
                body(m);
            }
        });
    }

    /// Deletes a mask; the layers that used it go back to the whole image.
    pub fn delete_mask(&mut self, id: Uuid) {
        self.edit(None, |s| {
            s.masks.retain(|m| m.id != id);
            fn clear(nodes: &mut [LayerNode], id: Uuid) {
                for n in nodes.iter_mut() {
                    if n.mask.map(|r| r.id == id).unwrap_or(false) {
                        n.mask = None;
                    }
                    clear(&mut n.children, id);
                }
            }
            clear(&mut s.layers, id);
        });
        if self.selected_mask == Some(id) {
            self.selected_mask = self.state().masks.first().map(|m| m.id);
        }
    }

    pub fn duplicate_mask(&mut self, id: Uuid) {
        let Some(mut m) = self.state().mask(id).cloned() else { return };
        let copy_word = tr("copy");
        m.id = Uuid::new_v4();
        m.name = format!("{} {}", m.name, copy_word);
        for p in m.parts.iter_mut() {
            p.id = Uuid::new_v4();
        }
        let nid = m.id;
        self.edit(None, |s| s.masks.push(m));
        self.selected_mask = Some(nid);
    }

    /// Arms a drawing tool of the Masks panel (or disarms with None). Opens the Masks tool.
    pub fn start_mask_draw(&mut self, d: Option<MaskDraw>) {
        if !self.has_image() {
            return;
        }
        if self.tool != Tool::Masks {
            self.set_tool(Tool::Masks);
        }
        self.mask_draw = if self.mask_draw == d && d.is_some() { None } else { d };
        if d != Some(MaskDraw::Brush) {
            return;
        }
        // the brush keeps painting into the selected brush part, if there is one
        let st = self.state();
        let sel_is_brush = self
            .selected_mask
            .and_then(|m| st.mask(m))
            .and_then(|m| m.parts.iter().find(|p| Some(p.id) == self.selected_part))
            .map(|p| matches!(p.shape, MaskShape::Brush { .. }))
            .unwrap_or(false);
        if !sel_is_brush && self.mask_draw_into.is_none() {
            self.selected_part = None;
        }
    }

    /// Adds a part: to `into` (mask, mode) or as a new mask (applied to the layer whose mask slot
    /// asked for it). Selects it. Returns (mask, part).
    pub fn add_mask_part(&mut self, shape: MaskShape, into: Option<(Uuid, MaskMode)>) -> (Uuid, Uuid) {
        if self.tool != Tool::Masks {
            self.set_tool(Tool::Masks);
        }
        let label = tr(shape.kind_label());
        let part = MaskPart::new(shape, into.map(|i| i.1).unwrap_or(MaskMode::Add));
        let pid = part.id;
        let mid = match into.filter(|(m, _)| self.state().mask(*m).is_some()) {
            Some((m, _)) => {
                self.edit(None, |s| {
                    if let Some(mm) = s.masks.iter_mut().find(|x| x.id == m) {
                        mm.parts.push(part);
                    }
                });
                m
            }
            None => {
                let name = self.state().new_mask_name(&label);
                let m = Mask { id: Uuid::new_v4(), name, parts: vec![part] };
                let id = m.id;
                let apply_to = self.mask_new_for.take();
                self.edit(None, |s| {
                    s.masks.push(m);
                    if let Some(l) = apply_to {
                        s.layers.update(l, &mut |n| n.mask = Some(MaskRef { id, invert: false }));
                    }
                });
                id
            }
        };
        self.selected_mask = Some(mid);
        self.selected_part = Some(pid);
        self.request_render();
        (mid, pid)
    }

    /// Changes one part of a mask.
    pub fn update_part(&mut self, mask: Uuid, part: Uuid, coalesce: Option<String>, body: impl FnOnce(&mut MaskPart)) {
        self.edit(coalesce, |s| {
            if let Some(p) = s.masks.iter_mut().find(|m| m.id == mask).and_then(|m| m.parts.iter_mut().find(|p| p.id == part)) {
                body(p);
            }
        });
    }

    /// Removes a part (the whole mask when it was the last one).
    pub fn delete_part(&mut self, mask: Uuid, part: Uuid) {
        let last = self.state().mask(mask).map(|m| m.parts.len() <= 1).unwrap_or(false);
        if last {
            self.delete_mask(mask);
        } else {
            self.update_mask(mask, None, |m| m.parts.retain(|p| p.id != part));
        }
        if self.selected_part == Some(part) {
            self.selected_part = None;
        }
    }

    /// Keys of the Masks tool, before the global shortcuts (Lightroom Classic): [ ] brush size,
    /// ⇧[ ⇧] brush feather, ' inverts the selected part, ⌫ deletes it, Esc stops drawing.
    /// Also: Enter / Esc leave the Masks and Canvas tools back to Edit (Crop handles its own:
    /// Enter applies, Esc cancels, both return to Edit).
    pub fn mask_key(&mut self, combo: &crate::shortcuts::KeyCombo) -> bool {
        if combo.cmd || combo.opt {
            return false;
        }
        let leave = matches!(combo.key.as_str(), "escape" | "return") && !combo.shift;
        if self.tool == Tool::Canvas && leave {
            self.set_tool(Tool::Edit);
            return true;
        }
        if self.tool != Tool::Masks {
            return false;
        }
        if leave && self.mask_draw.is_none() {
            self.set_tool(Tool::Edit);
            return true;
        }
        let brush = self.mask_draw == Some(MaskDraw::Brush);
        match (combo.key.as_str(), combo.shift) {
            ("[", false) if brush => self.brush.size = (self.brush.size / 1.15).max(0.002),
            ("]", false) if brush => self.brush.size = (self.brush.size * 1.15).min(0.5),
            ("[", true) if brush => self.brush.feather = (self.brush.feather - 0.1).max(0.0),
            ("]", true) if brush => self.brush.feather = (self.brush.feather + 0.1).min(1.0),
            ("escape", false) | ("return", false) if self.mask_draw.is_some() => self.mask_draw = None,
            ("'", false) => {
                let (Some(m), Some(p)) = (self.selected_mask, self.selected_part) else { return false };
                self.update_part(m, p, None, |x| x.invert = !x.invert);
            }
            ("delete", false) => {
                let (Some(m), Some(p)) = (self.selected_mask, self.selected_part) else { return false };
                self.delete_part(m, p);
            }
            _ => return false,
        }
        true
    }

    /// Links a layer to a mask (None = whole image).
    pub fn set_layer_mask(&mut self, layer: Uuid, mask: Option<MaskRef>) { self.update_layer(layer, None, |n| n.mask = mask); }
    pub fn reset_crop(&mut self) { self.crop_draft = CropRect::default(); }

    // MARK: - Messages

    pub fn flash(&mut self, s: &str) { self.toast = Some((s.to_string(), Instant::now())); }

    pub fn alert(&mut self, title: &str, msg: &str) { self.dialog = Some(Dialog::Alert { title: title.into(), message: msg.into() }); }

    // MARK: - Actions (menus, shortcuts, command palette)

    pub fn perform(&mut self, a: Action, ctx: &egui::Context) {
        let has = self.has_image();
        match a {
            Action::Open => self.open_album_panel(),
            Action::NewAlbum => self.new_album_panel(),
            Action::Import => self.import_panel(),
            Action::Export => {
                if self.module == Module::Gallery && !self.strip_selection.is_empty() || has {
                    self.show_export = true;
                }
            }
            Action::CopyResult => self.copy_result(),
            Action::Paste => self.paste_image(),
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::CommandPalette => {
                if has {
                    self.show_command_palette = !self.show_command_palette;
                }
            }
            Action::AddEffect => {
                if has {
                    self.show_effect_browser = !self.show_effect_browser;
                    if !self.show_effect_browser {
                        self.set_preview_layers(None);
                    }
                }
            }
            Action::BeforeAfter => {
                if has {
                    self.show_original = !self.show_original;
                    if self.show_original {
                        self.compare_split = false;
                    }
                }
            }
            Action::Crop => self.toggle_tool(Tool::Crop),
            Action::ToolEdit => self.set_tool(Tool::Edit),
            Action::ToolCanvas => self.toggle_tool(Tool::Canvas),
            Action::ToolMasks => self.toggle_tool(Tool::Masks),
            Action::Group => self.group_selected(),
            Action::Ungroup => self.ungroup_selected(),
            Action::Duplicate => self.duplicate_selected(),
            Action::Delete => self.delete_selected(),
            Action::ToggleVisibility => self.toggle_selected_visibility(),
            Action::MoveUp => self.nudge_selected(-1),
            Action::MoveDown => self.nudge_selected(1),
            Action::ZoomIn => self.zoom_in(),
            Action::ZoomOut => self.zoom_out(),
            // Z toggles between fit and 100% (Lightroom)
            Action::ZoomFit => {
                if self.zoom().is_none() {
                    self.zoom_actual()
                } else {
                    self.set_zoom(None)
                }
            }
            Action::Zoom100 => self.zoom_actual(),
            Action::Present => self.toggle_presentation(ctx),
            Action::PrevImage => self.activate_next(-1),
            Action::NextImage => self.activate_next(1),
            Action::Filmstrip => settings::update(|s| s.show_filmstrip = !s.show_filmstrip),
            Action::SyncSettings => self.show_sync = self.strip_selection.len() > 1,
            Action::CloseImage => {
                let ids = self.target_photos();
                self.request_close(ids);
            }
            Action::Compare => {
                if has {
                    self.compare_split = !self.compare_split;
                    if self.compare_split {
                        self.show_original = false;
                    }
                }
            }
            Action::Randomize => {
                if let (Some(id), false) = (self.selected_id, self.is_multi_selection()) {
                    self.randomize_params(id);
                }
            }
            Action::CopyLayers => self.copy_layers(),
            Action::PasteLayers => self.paste_layers(),
            Action::ShowLayers => {
                self.show_effect_browser = false;
                self.set_preview_layers(None);
            }
            Action::ShowPresets => {
                if has {
                    self.set_show_presets(!self.show_preset_browser);
                }
            }
            Action::CopySettings => {
                if has || self.module == Module::Gallery && self.current_id().is_some() {
                    self.copy_settings();
                }
            }
            Action::PasteSettings => {
                let ids = self.target_photos();
                self.paste_settings(&ids);
            }
            Action::ResetSettings => {
                let ids = self.target_photos();
                self.reset_settings(&ids);
            }
            Action::TogglePanels => {
                if self.hide_all_panels {
                    self.hide_all_panels = false;
                    self.hide_side_panels = false;
                } else {
                    self.hide_side_panels = !self.hide_side_panels;
                }
            }
            Action::ToggleAllPanels => {
                self.hide_all_panels = !self.hide_all_panels;
                self.hide_side_panels = self.hide_all_panels;
            }
            Action::ShowClipping => {
                self.show_clipping = !self.show_clipping;
                self.request_render();
            }
            Action::ToggleHistogram => {
                settings::update(|s| s.histogram_open = !s.histogram_open);
                self.request_render();
            }
            Action::SelectAll => self.select_all_layers(),
            Action::MaskBrush => self.start_mask_draw(Some(MaskDraw::Brush)),
            Action::MaskLinear => self.start_mask_draw(Some(MaskDraw::Linear)),
            Action::MaskRadial => self.start_mask_draw(Some(MaskDraw::Radial)),
            Action::MaskSubject => {
                if has {
                    let into = self.mask_draw_into.take();
                    self.add_mask_part(MaskShape::subject_default(), into);
                }
            }
            Action::MaskBackground => {
                if has {
                    let into = self.mask_draw_into.take();
                    self.add_mask_part(MaskShape::background_default(), into);
                }
            }
            Action::FlagPick => self.set_marks(Some(1), None, None),
            Action::FlagReject => self.set_marks(Some(-1), None, None),
            Action::Unflag => self.set_marks(Some(0), None, None),
            Action::Rate0 => self.set_marks(None, Some(0), None),
            Action::Rate1 => self.set_marks(None, Some(1), None),
            Action::Rate2 => self.set_marks(None, Some(2), None),
            Action::Rate3 => self.set_marks(None, Some(3), None),
            Action::Rate4 => self.set_marks(None, Some(4), None),
            Action::Rate5 => self.set_marks(None, Some(5), None),
            Action::LabelRed => self.set_marks(None, None, Some("red")),
            Action::LabelYellow => self.set_marks(None, None, Some("yellow")),
            Action::LabelGreen => self.set_marks(None, None, Some("green")),
            Action::LabelBlue => self.set_marks(None, None, Some("blue")),
            Action::LabelPurple => self.set_marks(None, None, Some("purple")),
            Action::GridView => self.show_grid(),
            Action::LoupeView => self.show_loupe(),
            Action::LabModule => {
                if self.module == Module::Lab {
                    self.set_tool(Tool::Edit);
                } else {
                    self.show_lab();
                }
            }
            Action::VirtualCopy => self.create_virtual_copies(),
            Action::NewCollection => self.new_collection_prompt(None, false),
            Action::ToggleFilterBar => {
                self.show_filter_bar = !self.show_filter_bar;
                let v = self.show_filter_bar;
                settings::update(|s| s.show_filter_bar = v);
            }
            Action::ThumbBigger => self.grid_size_step(1),
            Action::ThumbSmaller => self.grid_size_step(-1),
            Action::ShowInExplorer => {
                if let Some(p) = self.current_doc().and_then(|d| d.file_path.clone()) {
                    crate::ui::filmstrip::reveal(&p);
                }
            }
            Action::MaskLuminance => {
                if has {
                    let into = self.mask_draw_into.take();
                    self.add_mask_part(MaskShape::luminance_default(), into);
                }
            }
            Action::Deselect => {
                if self.module == Module::Gallery {
                    self.strip_selection.clear();
                } else {
                    self.set_selected(None);
                    self.selected_ids.clear();
                    self.strip_selection = self.active_id.into_iter().collect();
                }
            }
        }
    }

    pub fn set_show_presets(&mut self, on: bool) {
        self.show_preset_browser = on;
        if on {
            self.show_effect_browser = false;
        }
        self.set_preview_layers(None);
        settings::update(|s| s.presets_open = on);
    }

    pub fn ctx(&self) -> &egui::Context { &self.ctx }
}

pub const LAYERS_CLIP_PREFIX: &str = "EFFECTOR-LAYERS:";

/// Folder of the 0.9 session (imported once into the "Previous session" album).
pub fn session_dir() -> PathBuf {
    settings::support_dir().join("Session")
}

fn rand_seed() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(42);
    t ^ 0x5DEECE66D
}

/// Which parts of an image the Reset button clears.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ResetParts {
    pub effects: bool,
    pub masks: bool,
    pub crop: bool,
    pub canvas: bool,
}

impl ResetParts {
    pub const ALL: ResetParts = ResetParts { effects: true, masks: true, crop: true, canvas: true };

    pub fn any(&self) -> bool { self.effects || self.masks || self.crop || self.canvas }

    pub fn apply(&self, s: &mut DocumentState) {
        if self.effects {
            s.layers.clear();
        }
        if self.masks {
            s.masks.clear();
            // effects that stay lose the (now gone) mask they were limited to
            fn clear(nodes: &mut [LayerNode]) {
                for n in nodes.iter_mut() {
                    n.mask = None;
                    n.embedded_mask = None;
                    clear(&mut n.children);
                }
            }
            clear(&mut s.layers);
        }
        if self.crop {
            s.crop = CropRect::default();
        }
        if self.canvas {
            s.canvas = None;
        }
    }
}

/// How the star filter compares (0.9.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StarOp {
    Lte,
    Lt,
    Eq,
    Gt,
    #[default]
    Gte,
}

impl StarOp {
    pub const ALL: [StarOp; 5] = [StarOp::Lte, StarOp::Lt, StarOp::Eq, StarOp::Gt, StarOp::Gte];
    pub fn symbol(&self) -> &'static str {
        match self {
            StarOp::Lte => "≤",
            StarOp::Lt => "<",
            StarOp::Eq => "=",
            StarOp::Gt => ">",
            StarOp::Gte => "≥",
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            StarOp::Lte => "Rating is less than or equal to",
            StarOp::Lt => "Rating is less than",
            StarOp::Eq => "Rating is equal to",
            StarOp::Gt => "Rating is greater than",
            StarOp::Gte => "Rating is greater than or equal to",
        }
    }
}

#[path = "app_album.rs"]
mod album;
pub use album::*;
