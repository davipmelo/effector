//! App settings (language, theme, export defaults…) and the support folder.
//! Stored in the same "EFFECTOR" folder as the macOS app (Application Support on Mac, AppData on Windows).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};


pub fn support_dir() -> PathBuf {
    // tests use their own folder so they never touch the user's settings / session
    if let Ok(d) = std::env::var("EFFECTOR_SUPPORT_DIR") {
        let d = PathBuf::from(d);
        let _ = std::fs::create_dir_all(&d);
        return d;
    }
    let base = dirs::data_dir().unwrap_or_else(std::env::temp_dir);
    let d = base.join("EFFECTOR");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Appends a line to `effector.log` in the support folder (errors that would otherwise be lost:
/// the Windows build has no console). The log is restarted when it grows past 1 MB.
pub fn log_error(msg: &str) {
    use std::io::Write;
    eprintln!("{msg}");
    let path = support_dir().join("effector.log");
    if std::fs::metadata(&path).map(|m| m.len() > 1 << 20).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "[{t}] v{} {msg}", env!("CARGO_PKG_VERSION"));
    }
}

/// Writes through a temp file so a crash never leaves a half-written file.
pub fn write_atomic(path: &Path, data: &[u8]) {
    let tmp = path.with_extension("tmp~");
    if std::fs::write(&tmp, data).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Pt,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    /// Last export settings (the Export dialog opens with them).
    pub export: crate::export::ExportSettings,
    /// Saved export settings (the list on the left of the Export dialog).
    pub export_presets: Vec<crate::export::ExportPreset>,
    /// Reopen the last image and its layers when the app starts.
    pub reopen_last_session: bool,
    /// Hovering effects / presets previews them on the image.
    pub hover_preview: bool,
    pub show_filmstrip: bool,
    pub factory_presets_visible: bool,
    pub presets_open: bool,
    pub presets_split: f64,
    pub left_width: f64,
    pub right_width: f64,
    pub browser_list: bool,
    pub presets_list: bool,
    /// Favourite items in pickers (keys "picker:id").
    pub favorites: Vec<String>,
    /// Look for a new version on GitHub every time the app opens.
    pub check_updates: bool,
    pub last_update_check: u64,
    /// "Skip This Version" in the update pop-up: no pop-up again until a newer one comes out.
    pub skipped_version: String,
    /// Background around the image in the central canvas ("" = theme default, else a swatch id).
    pub canvas_backdrop: String,
    /// Custom shortcuts: action id → shortcut string.
    pub shortcuts: std::collections::BTreeMap<String, String>,
    /// Histogram panel at the top of the right sidebar: open, and what it shows
    /// ("rgb", "luma", "red", "green", "blue", "all").
    pub histogram_open: bool,
    pub histogram_mode: String,
    /// HSL effect tab (0.9.1): "h", "s" or "l" — the 8 colours of one adjustment, like Lightroom.
    pub hsl_tab: String,
    /// Masks tool: show the selected mask as a red overlay on the image.
    pub mask_overlay: bool,
    /// Custom crop ratios typed lately (as typed, e.g. "2,39x1"), newest first.
    pub crop_custom: Vec<String>,
    /// Monitoring panel tab: "histogram" or "vectorscope".
    pub monitor_tab: String,
    /// Vectorscope zoomed 2×.
    pub scope_zoom: bool,
    // 1.0: albums and the Gallery
    /// Album open when the app last quit (reopened on launch).
    pub last_album: String,
    pub recent_albums: Vec<String>,
    /// The 0.9 session was turned into the "Previous Session" album.
    pub session_migrated: bool,
    /// Grid cell width in points.
    pub grid_size: f64,
    pub gallery_sort: String,
    pub gallery_sort_desc: bool,
    pub show_filter_bar: bool,
    /// Fields of the 4 metadata filter columns.
    pub filter_columns: Vec<String>,
    /// Gallery grid: show file name / settings under each photo.
    pub grid_info: bool,
    /// Gallery side panels open.
    pub gallery_left: bool,
    pub gallery_right: bool,
    /// Collapsed sections of the Gallery panels ("folders", "collections", set ids…).
    pub collapsed: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Language::En,
            theme: Theme::Dark,
            export: Default::default(),
            export_presets: vec![],
            reopen_last_session: true,
            hover_preview: true,
            show_filmstrip: true,
            factory_presets_visible: true,
            presets_open: false,
            presets_split: 0.5,
            left_width: 270.0,
            right_width: 300.0,
            browser_list: true,
            presets_list: true,
            favorites: vec![],
            canvas_backdrop: String::new(),
            check_updates: true,
            last_update_check: 0,
            skipped_version: String::new(),
            shortcuts: Default::default(),
            histogram_open: true,
            histogram_mode: "rgb".into(),
            hsl_tab: "h".into(),
            mask_overlay: true,
            crop_custom: vec![],
            monitor_tab: "histogram".into(),
            scope_zoom: false,
            last_album: String::new(),
            recent_albums: vec![],
            session_migrated: false,
            grid_size: 180.0,
            gallery_sort: "captured".into(),
            gallery_sort_desc: false,
            show_filter_bar: true,
            filter_columns: vec!["date".into(), "camera".into(), "lens".into(), "orientation".into()],
            grid_info: true,
            gallery_left: true,
            gallery_right: true,
            collapsed: vec![],
        }
    }
}

fn file() -> PathBuf { support_dir().join("settings.json") }

pub fn settings() -> &'static Mutex<Settings> {
    static S: OnceLock<Mutex<Settings>> = OnceLock::new();
    S.get_or_init(|| {
        let s: Settings = std::fs::read(file()).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        apply_language(s.language);
        Mutex::new(s)
    })
}

pub fn get() -> Settings { settings().lock().unwrap().clone() }

pub fn update(f: impl FnOnce(&mut Settings)) {
    let mut s = settings().lock().unwrap();
    let before = s.language;
    f(&mut s);
    if s.language != before {
        apply_language(s.language);
    }
    if let Ok(d) = serde_json::to_vec_pretty(&*s) {
        write_atomic(&file(), &d);
    }
}

pub fn apply_language(l: Language) {
    crate::l10n::set_portuguese(match l {
        Language::En => false,
        Language::Pt => true,
        Language::System => crate::l10n::system_is_portuguese(),
    });
}
