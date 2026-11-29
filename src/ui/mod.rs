//! User interface (egui): main window layout, toolbar, menus, info bar, keyboard shortcuts,
//! file drops and the bridge between rendered GPU textures and the screen.

pub mod browsers;
pub mod canvas_view;
pub mod dialogs;
pub mod export_dialog;
pub mod filmstrip;
pub mod gallery;
pub mod histogram;
pub mod icons;
pub mod image_picker;
pub mod cursors;
pub mod inspector;
pub mod layers;
pub mod mask_canvas;
pub mod theme;
pub mod tools;
pub mod widgets;

use std::path::PathBuf;
use std::sync::Arc;

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use crate::app::{AppState, GalleryView, Module};
use crate::gpu::T;
use crate::l10n::{tr, trf};
use crate::model::LayerTreeRead;
use crate::settings::{self, Theme};
use crate::shortcuts::{self, Action, KeyCombo};
use theme::*;
use widgets::*;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

struct DisplayTex {
    id: Option<egui::TextureId>,
    tex: Option<T>,
    nearest: bool,
}

impl DisplayTex {
    fn new() -> DisplayTex { DisplayTex { id: None, tex: None, nearest: false } }

    /// Registers / updates the egui texture for `t` (identity- and filter-aware).
    fn sync(&mut self, rs: &egui_wgpu::RenderState, t: Option<&T>, nearest: bool) -> Option<egui::TextureId> {
        let t = t?;
        let same = self.tex.as_ref().map(|x| Arc::ptr_eq(x, t)).unwrap_or(false);
        if same && self.nearest == nearest {
            return self.id;
        }
        let filter = if nearest { eframe::wgpu::FilterMode::Nearest } else { eframe::wgpu::FilterMode::Linear };
        let mut r = rs.renderer.write();
        match self.id {
            Some(id) => r.update_egui_texture_from_wgpu_texture(&rs.device, &t.view, filter, id),
            None => self.id = Some(r.register_native_texture(&rs.device, &t.view, filter)),
        }
        self.tex = Some(t.clone());
        self.nearest = nearest;
        self.id
    }
}

pub struct EffectorUi {
    app: AppState,
    out_tex: DisplayTex,
    orig_tex: DisplayTex,
    crop_tex: DisplayTex,
    mask_tex: DisplayTex,
    checker: egui::TextureHandle,
    last_theme: Option<bool>,
    last_title: String,
    first_frame: bool,
    pending_open: Vec<PathBuf>,
    allow_close: bool,
    presets_rect: Rect,
    filmstrip_rect: Rect,
    /// Where the last click happened: Delete acts on that area (images in the filmstrip, else layers).
    strip_focused: bool,
    /// Dev/test: save a screenshot of the window here, then quit (`--ui-screenshot <png> [script]`).
    shot: Option<(PathBuf, String)>,
    shot_start: Option<std::time::Instant>,
    shot_step: usize,
    /// Dev/test: frames left of simulated slider dragging (`drag:N` script step).
    shot_drag: usize,
    shot_grad: usize,
    /// Tab presses taken out of egui's input before it uses them to move keyboard focus
    /// (Tab toggles the panels, Lightroom-style). Handled in `handle_keys`.
    tab_presses: Vec<egui::Modifiers>,
    /// ⌘/Ctrl+V seen by the OS-level fallback (see `raw_input_hook`), edge-detected.
    paste_key_down: bool,
}

impl EffectorUi {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Vec<PathBuf>) -> EffectorUi {
        let rs = cc.wgpu_render_state.as_ref().expect("wgpu");
        crate::gpu::init(rs.device.clone(), rs.queue.clone());
        // compile every compute kernel in the background (first use is then instant)
        std::thread::spawn(|| crate::gpu::gpu().warm_up());
        install_fonts(&cc.egui_ctx);
        let checker = cc.egui_ctx.load_texture(
            "checker",
            egui::ColorImage::from_rgba_unmultiplied(
                [2, 2],
                &[71, 71, 71, 255, 92, 92, 92, 255, 92, 92, 92, 255, 71, 71, 71, 255],
            ),
            egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Nearest, wrap_mode: egui::TextureWrapMode::Repeat, mipmap_mode: None },
        );
        let app = AppState::new(cc.egui_ctx.clone());
        EffectorUi {
            app,
            out_tex: DisplayTex::new(),
            orig_tex: DisplayTex::new(),
            crop_tex: DisplayTex::new(),
            mask_tex: DisplayTex::new(),
            checker,
            last_theme: None,
            last_title: String::new(),
            first_frame: true,
            pending_open: open,
            allow_close: false,
            presets_rect: Rect::NOTHING,
            filmstrip_rect: Rect::NOTHING,
            strip_focused: false,
            shot: std::env::var("EFFECTOR_SHOT").ok().map(|p| (PathBuf::from(p), std::env::var("EFFECTOR_SHOT_SCRIPT").unwrap_or_default())),
            shot_start: None,
            shot_step: 0,
            shot_drag: 0,
            shot_grad: 0,
            tab_presses: vec![],
            paste_key_down: false,
        }
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let dark = match settings::get().theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => ctx.system_theme().map(|t| t == egui::Theme::Dark).unwrap_or(true),
        };
        if self.last_theme != Some(dark) {
            set_dark(dark);
            apply_style(ctx);
            self.last_theme = Some(dark);
        }
    }

    // MARK: - Keyboard

    fn handle_keys(&mut self, ctx: &egui::Context) {
        if dialogs::is_recording_shortcut(ctx) || self.app.dialog.is_some() || self.app.show_export {
            return;
        }
        // Tab (taken out of egui's input in `raw_input_hook`): always toggles the panels, even when a
        // widget has keyboard focus, and drops that focus so the next press works too.
        for m in std::mem::take(&mut self.tab_presses) {
            let Some(combo) = KeyCombo::from_event(egui::Key::Tab, m) else { continue };
            if let Some(action) = shortcuts::action_for(&combo) {
                if let Some(f) = ctx.memory(|mem| mem.focused()) {
                    ctx.memory_mut(|mem| mem.surrender_focus(f));
                }
                if !self.app.show_command_palette {
                    self.app.perform(action, ctx);
                }
            }
        }
        // egui-winit turns ⌘/Ctrl + C / X / V into Copy / Cut / Paste events and never sends the key
        // itself, so those shortcuts are rebuilt here (Paste Image is ⌘V).
        let events: Vec<(egui::Key, egui::Modifiers)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } => Some((*key, *modifiers)),
                    egui::Event::Paste(_) | egui::Event::PasteImage(_) => Some((egui::Key::V, egui::Modifiers::COMMAND)),
                    egui::Event::Copy => Some((egui::Key::C, egui::Modifiers::COMMAND)),
                    egui::Event::Cut => Some((egui::Key::X, egui::Modifiers::COMMAND)),
                    _ => None,
                })
                .collect()
        });
        let editing = ctx.egui_wants_keyboard_input();
        let focused = ctx.memory(|m| m.focused().is_some());
        let picker_open = widgets_picker_open(ctx);
        for (key, m) in events {
            let Some(mut combo) = KeyCombo::from_event(key, m) else { continue };
            // forward-delete (Del on Windows keyboards) works like Backspace
            if combo.key == "fdelete" {
                combo.key = "delete".into();
            }
            if combo.key == "escape" && !combo.has_modifier() && self.app.presenting && !editing {
                self.app.toggle_presentation(ctx);
                continue;
            }
            // a focused dropdown field uses the arrows, W / S, Space and Enter itself; every other
            // plain key still reaches the shortcuts (before, any focused widget blocked them all)
            let focus_eats = focused && matches!(combo.key.as_str(), "up" | "down" | "left" | "right" | "w" | "s" | "space" | "return") && !combo.has_modifier();
            if !editing && !focus_eats && !picker_open && self.app.mask_key(&combo) {
                continue;
            }
            let Some(action) = shortcuts::action_for(&combo) else { continue };
            if editing && (!combo.has_modifier() || action.is_text_editing_standard()) {
                continue;
            }
            if !combo.has_modifier() {
                let tool_key = matches!(action, Action::Crop | Action::ToolEdit | Action::ToolCanvas | Action::ToolMasks | Action::GridView | Action::LoupeView | Action::LabModule);
                if picker_open || focus_eats || self.app.show_command_palette || (self.app.is_cropping && !tool_key) {
                    continue;
                }
            }
            let gallery = self.app.module == Module::Gallery;
            if action == Action::SelectAll && (gallery || self.strip_focused) && !self.app.docs.is_empty() {
                self.app.strip_selection = self.app.view().iter().copied().collect();
                continue;
            }
            if gallery && matches!(action, Action::Delete) {
                let ids = self.app.target_photos();
                self.app.request_close(ids);
                continue;
            }
            if gallery && matches!(action, Action::Undo | Action::Redo) {
                if let Some(f) = self.app.focus {
                    self.app.undo_photo(f, action == Action::Redo);
                }
                continue;
            }
            // Z in the loupe zooms to 100 % (Lightroom); in the grid it opens the loupe
            if gallery && action == Action::ZoomFit {
                if self.app.gallery_view == GalleryView::Loupe {
                    self.app.loupe_zoom = !self.app.loupe_zoom;
                    self.app.loupe_anchor = vec2(0.5, 0.5);
                    self.app.loupe_pan = egui::Vec2::ZERO;
                } else {
                    self.app.show_loupe();
                }
                continue;
            }
            // Lab-only commands do nothing in the Gallery (F, J, mask keys…)
            if gallery && action.lab_only() {
                continue;
            }
            if action == Action::Delete && self.strip_focused && settings::get().show_filmstrip && !self.app.docs.is_empty() {
                // Delete in the filmstrip closes the selected images (asks first when they have edits)
                let mut ids = self.app.strip_selection.clone();
                if ids.is_empty() {
                    ids.extend(self.app.active_id);
                }
                self.app.request_close(ids);
                continue;
            }
            if action == Action::CommandPalette || action == Action::Export || !self.app.show_command_palette {
                self.app.perform(action, ctx);
            }
        }
        // select all layers (⌘⌥A / Ctrl+Alt+A)
        if !editing && ctx.input(|i| i.modifiers.command && i.modifiers.alt && i.key_pressed(egui::Key::A)) {
            self.app.select_all_layers();
        }
        // ⌘0 always fits; ⌘, opens settings
        if self.app.module == Module::Lab && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Num0)) {
            self.app.set_zoom(None);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Comma)) {
            self.app.show_settings = !self.app.show_settings;
        }
    }

    // MARK: - Toolbar

    fn toolbar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let rect = ui.available_rect_before_wrap();
        let has = self.app.has_image();
        let lab = self.app.module == Module::Lab;
        // centre: Gallery | Lab
        gallery::module_tabs(ui, &mut self.app, pos2(rect.center().x, rect.center().y));
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(8.0);
            self.main_menu(ui);
            // album: name + menu (new, open, recent)
            let name = self.app.album_name().unwrap_or_else(|| tr("No album"));
            let resp = ui.add(
                egui::Button::new(rich_job(&format!("{}  {name}  {}", icon_text("photo.stack"), icon_text("chevron.down")), medium(12.0), text(), None))
                    .fill(field())
                    .corner_radius(CornerRadius::same(7))
                    .min_size(vec2(0.0, 28.0)),
            );
            let resp = resp.on_hover_text(self.app.album.as_ref().map(|a| a.path.display().to_string()).unwrap_or_else(|| tr("Create or open an album")));
            let app = &mut self.app;
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(240.0);
                if ui.add(egui::Button::new(tr("New Album…")).shortcut_text(shortcuts::display(Action::NewAlbum))).clicked() {
                    app.new_album_panel();
                    ui.close();
                }
                if ui.add(egui::Button::new(tr("Open Album…")).shortcut_text(shortcuts::display(Action::Open))).clicked() {
                    app.open_album_panel();
                    ui.close();
                }
                let cur = app.album.as_ref().map(|a| a.path.to_string_lossy().to_string());
                let recents: Vec<String> = settings::get().recent_albums.into_iter().filter(|p| Some(p) != cur.as_ref() && std::path::Path::new(p).exists()).take(8).collect();
                if !recents.is_empty() {
                    ui.separator();
                    ui.label(egui::RichText::new(spaced_upper(&tr("Recent"))).font(section_font()).color(text_faint()));
                    for p in recents {
                        let n = std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        if ui.button(n).on_hover_text(&p).clicked() {
                            app.open_album(std::path::Path::new(&p));
                            ui.close();
                        }
                    }
                }
                if let Some(p) = app.album.as_ref().map(|a| a.path.clone()) {
                    ui.separator();
                    let label = if shortcuts::IS_MAC { tr("Show in Finder") } else { tr("Show in Explorer") };
                    if ui.button(label).clicked() {
                        filmstrip::reveal(&p);
                        ui.close();
                    }
                    if ui.button(tr("Close Album")).clicked() {
                        app.close_album();
                        settings::update(|s| s.last_album.clear());
                        ui.close();
                    }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                if tool_button(ui, "gearshape", &format!("{}  {}", tr("Settings"), if shortcuts::IS_MAC { "⌘," } else { "Ctrl+," }), true, self.app.show_settings).clicked() {
                    self.app.show_settings = !self.app.show_settings;
                }
                if lab {
                    if tool_button(ui, "square.split.2x1", &format!("{}  {}", tr("Toggle Before / After"), shortcuts::display(Action::BeforeAfter)), has, self.app.show_original).clicked() {
                        self.app.perform(Action::BeforeAfter, &ctx);
                    }
                    if tool_button(ui, "rectangle.split.2x1", &format!("{}  {}", tr("Split Before / After"), shortcuts::display(Action::Compare)), has, self.app.compare_split).clicked() {
                        self.app.perform(Action::Compare, &ctx);
                    }
                }
                let (cu, cr) = if lab { (self.app.can_undo(), self.app.can_redo()) } else { self.gallery_undo_state() };
                if tool_button(ui, "arrow.uturn.forward", &format!("{}  {}", tr("Redo"), shortcuts::display(Action::Redo)), cr, false).clicked() {
                    self.app.perform(Action::Redo, &ctx);
                }
                if tool_button(ui, "arrow.uturn.backward", &format!("{}  {}", tr("Undo"), shortcuts::display(Action::Undo)), cu, false).clicked() {
                    self.app.perform(Action::Undo, &ctx);
                }
            });
        });
    }

    fn gallery_undo_state(&self) -> (bool, bool) {
        match self.app.focus.and_then(|f| self.app.slot(f)) {
            Some(d) => (!d.undo.is_empty() || !d.history_loaded, !d.redo.is_empty()),
            None => (false, false),
        }
    }

    fn main_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let resp = tool_button(ui, "line.3.horizontal", &tr("Menu"), true, false);
        let has = self.app.has_image();
        let album = self.app.has_album();
        let app = &mut self.app;
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(240.0);
            let mut item = |ui: &mut Ui, app: &mut AppState, a: Action, enabled: bool| {
                let b = egui::Button::new(tr(a.label())).shortcut_text(shortcuts::display(a));
                if ui.add_enabled(enabled, b).clicked() {
                    app.perform(a, &ctx);
                    ui.close();
                }
            };
            ui.menu_button(tr("File"), |ui| {
                item(ui, app, Action::NewAlbum, true);
                item(ui, app, Action::Open, true);
                ui.separator();
                item(ui, app, Action::Import, album);
                if ui.add_enabled(album, egui::Button::new(tr("Import Files…"))).clicked() {
                    app.import_files_panel();
                    ui.close();
                }
                ui.separator();
                let n = app.target_photos().len();
                item(ui, app, Action::Export, n > 0);
                item(ui, app, Action::CopyResult, has);
                ui.separator();
                item(ui, app, Action::CloseImage, n > 0);
            });
            ui.menu_button(tr("Edit"), |ui| {
                item(ui, app, Action::Undo, true);
                item(ui, app, Action::Redo, true);
                ui.separator();
                item(ui, app, Action::Paste, album);
                ui.separator();
                let sel = !app.selected_ids.is_empty();
                item(ui, app, Action::CopyLayers, sel);
                item(ui, app, Action::PasteLayers, has);
                let b = egui::Button::new(tr("Select All Layers")).shortcut_text(if shortcuts::IS_MAC { "⌥⌘A" } else { "Ctrl+Alt+A" });
                if ui.add_enabled(has, b).clicked() {
                    app.select_all_layers();
                    ui.close();
                }
                item(ui, app, Action::Deselect, true);
            });
            ui.menu_button(tr("Photo"), |ui| {
                let n = app.target_photos().len() > 0;
                item(ui, app, Action::FlagPick, n);
                item(ui, app, Action::FlagReject, n);
                item(ui, app, Action::Unflag, n);
                ui.separator();
                for a in [Action::Rate0, Action::Rate1, Action::Rate2, Action::Rate3, Action::Rate4, Action::Rate5] {
                    item(ui, app, a, n);
                }
                ui.separator();
                for a in [Action::LabelRed, Action::LabelYellow, Action::LabelGreen, Action::LabelBlue, Action::LabelPurple] {
                    item(ui, app, a, n);
                }
                ui.separator();
                item(ui, app, Action::VirtualCopy, n);
                item(ui, app, Action::NewCollection, album);
                item(ui, app, Action::ShowInExplorer, n);
                ui.separator();
                let many = app.strip_selection.len() >= 2;
                item(ui, app, Action::SyncSettings, many);
                item(ui, app, Action::CopySettings, has);
                let can_paste = app.has_copied_settings();
                item(ui, app, Action::PasteSettings, can_paste);
                item(ui, app, Action::ResetSettings, n);
            });
            ui.menu_button(tr("Image"), |ui| {
                item(ui, app, Action::ToolEdit, has);
                item(ui, app, Action::Crop, has);
                item(ui, app, Action::ToolCanvas, has);
                item(ui, app, Action::ToolMasks, has);
                ui.separator();
                item(ui, app, Action::BeforeAfter, has);
                item(ui, app, Action::Compare, has);
            });
            ui.menu_button(tr("Layer"), |ui| {
                item(ui, app, Action::CommandPalette, has);
                item(ui, app, Action::AddEffect, has);
                ui.separator();
                let sel = app.selected_layer();
                item(ui, app, Action::Group, has);
                item(ui, app, Action::Ungroup, sel.as_ref().map(|l| l.is_group).unwrap_or(false));
                item(ui, app, Action::Duplicate, sel.is_some());
                item(ui, app, Action::Delete, !app.selected_ids.is_empty());
                item(ui, app, Action::ToggleVisibility, !app.selected_ids.is_empty());
                item(ui, app, Action::Randomize, sel.as_ref().map(|l| !l.is_group).unwrap_or(false));
                ui.separator();
                item(ui, app, Action::MoveUp, sel.is_some());
                item(ui, app, Action::MoveDown, sel.is_some());
            });
            ui.menu_button(tr("View"), |ui| {
                item(ui, app, Action::GridView, album);
                item(ui, app, Action::LoupeView, album);
                item(ui, app, Action::LabModule, album);
                ui.separator();
                item(ui, app, Action::ToggleFilterBar, album);
                item(ui, app, Action::ThumbBigger, album);
                item(ui, app, Action::ThumbSmaller, album);
                ui.separator();
                item(ui, app, Action::ZoomIn, has);
                item(ui, app, Action::ZoomOut, has);
                item(ui, app, Action::ZoomFit, has);
                item(ui, app, Action::Zoom100, has);
                item(ui, app, Action::Present, has);
                ui.separator();
                item(ui, app, Action::Filmstrip, true);
                let many = app.view().len() >= 2;
                item(ui, app, Action::PrevImage, many);
                item(ui, app, Action::NextImage, many);
                ui.separator();
                item(ui, app, Action::ShowLayers, true);
                item(ui, app, Action::ShowPresets, has);
                ui.separator();
                item(ui, app, Action::MaskSubject, has);
                item(ui, app, Action::ShowClipping, has);
                item(ui, app, Action::ToggleHistogram, true);
                item(ui, app, Action::TogglePanels, true);
                item(ui, app, Action::ToggleAllPanels, true);
            });
            ui.separator();
            if ui.button(tr("Settings…")).clicked() {
                app.show_settings = true;
                ui.close();
            }
        });
    }
    // MARK: - Info bar

    fn info_bar(&mut self, ui: &mut Ui) {
        let font = regular(11.0);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.add_space(12.0);
            let sep = |ui: &mut Ui| {
                let (r, _) = ui.allocate_exact_size(vec2(1.0, 12.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::ZERO, separator());
            };
            if let Some(src) = self.app.source() {
                let st = self.app.state();
                let (w, h) = src.cropped_size(&st.crop);
                let n = self.app.view().len();
                if n > 1 {
                    if let Some(i) = self.app.active_id.and_then(|a| self.app.view().iter().position(|x| *x == a)) {
                        ui.label(egui::RichText::new(format!("{} / {}", i + 1, n)).font(value_font()).color(text_dim()))
                            .on_hover_text(trf("Image %d of %d · ← → to switch", &[&(i + 1), &n]));
                        sep(ui);
                    }
                }
                info_item(ui, "photo", &src.file_name, "File");
                sep(ui);
                info_item(ui, "aspectratio", &format!("{w} × {h} px"), "Size");
                sep(ui);
                ui.label(egui::RichText::new(format!("{} · {}", aspect(w, h), megapixels(w, h))).font(font.clone()).color(text_faint())).on_hover_text(tr("Aspect ratio and megapixels"));
                if !st.crop.is_full() {
                    sep(ui);
                    info_item(ui, "crop", &trf("Cropped from %@", &[&format!("{} × {}", src.width, src.height)]), "Crop");
                }
                if st.active_canvas().is_some() {
                    let (cw, ch) = self.app.output_size();
                    sep(ui);
                    info_item(ui, "aspectratio", &trf("Canvas %@", &[&format!("{cw} × {ch}")]), "Canvas & Borders");
                }
                sep(ui);
                let ext = std::path::Path::new(&src.file_name).extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| src.kind.clone());
                ui.label(egui::RichText::new(format!("{}{}", ext, if src.has_alpha { format!(" · {}", tr("Alpha")) } else { String::new() })).font(font.clone()).color(text_faint()))
                    .on_hover_text(tr("File type"));
                sep(ui);
                let n = st.layers.flattened().iter().filter(|r| !r.0.is_group).count();
                info_item(ui, "square.3.layers.3d", &trf("%d layers", &[&n]), "Layers");
                if let Some(d) = self.app.doc() {
                    if d.master.is_some() {
                        sep(ui);
                        info_item(ui, "doc.on.doc", &d.copy_name.clone(), "Virtual Copy");
                    }
                }
            } else {
                let msg = if self.app.is_loading_source() { tr("Loading the original…") } else { tr("No image open") };
                if self.app.is_loading_source() {
                    ui.add(egui::Spinner::new().size(11.0));
                }
                ui.label(egui::RichText::new(msg).font(font.clone()).color(text_faint()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(12.0);
                self.zoom_control(ui);
                let fs = settings::get().show_filmstrip;
                if ui
                    .add(egui::Label::new(egui::RichText::new(icon_text("photo.stack")).font(icon_font(12.0)).color(if fs { accent_text() } else { text_dim() })).sense(Sense::click()))
                    .on_hover_text(format!("{}  {}", tr("Show / Hide Filmstrip"), shortcuts::display(Action::Filmstrip)))
                    .clicked()
                {
                    settings::update(|s| s.show_filmstrip = !s.show_filmstrip);
                }
                if self.app.is_rendering {
                    ui.add(egui::Spinner::new().size(11.0)).on_hover_text(tr("Rendering…"));
                }
            });
        });
    }

    fn zoom_control(&mut self, ui: &mut Ui) {
        let has = self.app.has_image();
        let ctx = ui.ctx().clone();
        let frame = egui::Frame::new().fill(field()).corner_radius(CornerRadius::same(255)).inner_margin(egui::Margin::symmetric(12, 2));
        ui.add_enabled_ui(has, |ui| {
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if small_icon(ui, "rectangle.inset.filled", &format!("{}  {}", tr("Full Screen Preview"), shortcuts::display(Action::Present))).clicked() {
                        self.app.toggle_presentation(&ctx);
                    }
                    if small_icon(ui, "arrow.up.left.and.arrow.down.right", &format!("{}  {}", tr("Fit to Window"), shortcuts::display(Action::ZoomFit))).clicked() {
                        self.app.set_zoom(None);
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(1.0, 12.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::ZERO, separator());
                    if small_icon(ui, "plus", &format!("{}  {}", tr("Zoom In"), shortcuts::display(Action::ZoomIn))).clicked() {
                        self.app.zoom_in();
                    }
                    let pct = if has { format!("{}%", (self.app.display_zoom() * self.app.pixels_per_point * 100.0).round() as i64) } else { "—".into() };
                    let zr = ui.add_sized(vec2(44.0, 18.0), egui::Label::new(egui::RichText::new(pct).font(value_font())).sense(Sense::click()));
                    let zr = zr.on_hover_text(tr("Zoom level · Z fits the image"));
                    egui::Popup::menu(&zr).show(|ui| {
                        if ui.button(format!("{}  Z", tr("Fit to Window"))).clicked() {
                            self.app.set_zoom(None);
                            ui.close();
                        }
                        ui.separator();
                        for (l, z) in [("50%", 0.5), ("100%", 1.0), ("200%", 2.0), ("400%", 4.0)] {
                            if ui.button(l).clicked() {
                                let ppp = self.app.pixels_per_point;
                                self.app.set_zoom(Some(z / ppp));
                                ui.close();
                            }
                        }
                    });
                    if small_icon(ui, "minus", &format!("{}  {}", tr("Zoom Out"), shortcuts::display(Action::ZoomOut))).clicked() {
                        self.app.zoom_out();
                    }
                });
            });
        });
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if files.is_empty() {
            return;
        }
        ctx.input_mut(|i| i.raw.dropped_files.clear());
        let (luts, others): (Vec<PathBuf>, Vec<PathBuf>) = files.into_iter().partition(|p| p.extension().map(|e| e.eq_ignore_ascii_case("cube")).unwrap_or(false));
        let (presets, mut others): (Vec<PathBuf>, Vec<PathBuf>) = others.into_iter().partition(|p| crate::lrpreset::is_preset_path(p));
        if self.app.has_image() && !luts.is_empty() {
            if let Some(l) = inspector::add_luts(&luts) {
                self.app.add_lut_layer(l);
            }
        }
        // Lightroom presets: each one becomes a LUT & Presets layer (and is kept in the library)
        if self.app.has_image() {
            for p in &presets {
                match crate::lrpreset::add_to_library(std::slice::from_ref(p)) {
                    Some(pr) => self.app.add_preset_layer(pr),
                    None => self.app.flash(&tr("This is not a Lightroom preset.")),
                }
            }
        }
        if !others.is_empty() {
            others.sort_by_key(|p| p.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default());
            self.app.open_paths(others);
        }
    }
}

fn widgets_picker_open(ctx: &egui::Context) -> bool { egui::Popup::is_any_open(ctx) || picker_open_flag(ctx) }

fn picker_open_flag(ctx: &egui::Context) -> bool {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<u64>(Id::new("picker-open-frame")).map(|f| f + 1 >= frame).unwrap_or(false))
}

fn tool_button(ui: &mut Ui, symbol: &str, help: &str, enabled: bool, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    let hover = resp.hovered() && enabled;
    if active {
        ui.painter().rect_filled(rect, CornerRadius::same(7), field_strong());
    } else if hover {
        ui.painter().rect_filled(rect, CornerRadius::same(7), row_hover());
    }
    let c = if !enabled { with_alpha(text_dim(), 0.35) } else if active { accent_text() } else { text_dim() };
    paint_icon(ui, rect, symbol, 16.0, c);
    resp.on_hover_text(help)
}

fn small_icon(ui: &mut Ui, symbol: &str, help: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::click());
    paint_icon(ui, rect, symbol, 11.0, if resp.hovered() { text() } else { text_dim() });
    resp.on_hover_text(help)
}

fn info_item(ui: &mut Ui, symbol: &str, text_: &str, help: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(egui::RichText::new(icon_text(symbol)).font(icon_font(11.0)).color(text_faint()));
        ui.add(egui::Label::new(egui::RichText::new(text_).font(regular(11.0)).color(text_dim())).truncate());
    })
    .response
    .on_hover_text(tr(help));
}

fn aspect(w: usize, h: usize) -> String {
    fn gcd(a: usize, b: usize) -> usize { if b == 0 { a } else { gcd(b, a % b) } }
    let g = gcd(w, h).max(1);
    let (a, b) = (w / g, h / g);
    if a <= 32 && b <= 32 { format!("{a}:{b}") } else { format!("{:.2}:1", w as f64 / h.max(1) as f64) }
}
fn megapixels(w: usize, h: usize) -> String { format!("{:.1} MP", (w * h) as f64 / 1_000_000.0) }

impl eframe::App for EffectorUi {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // egui-winit swallows ⌘/Ctrl+V and only emits Paste / PasteImage when the clipboard holds
        // text or a bitmap. Files copied in Explorer carry neither, so on Windows the key itself is
        // read from the OS and turned into a paste event (only when nothing is being typed).
        let got_paste = raw.events.iter().any(|e| matches!(e, egui::Event::Paste(_) | egui::Event::PasteImage(_)));
        let v_down = os_ctrl_v_down();
        if v_down && !self.paste_key_down && !got_paste && !ctx.egui_wants_keyboard_input() {
            raw.events.push(egui::Event::Paste(String::new()));
        }
        self.paste_key_down = v_down || got_paste;
        // Leave Tab alone while typing, in dialogs and while recording a shortcut.
        if ctx.egui_wants_keyboard_input() || dialogs::is_recording_shortcut(ctx) || self.app.dialog.is_some() || self.app.show_export || self.app.show_settings {
            return;
        }
        let mut presses = vec![];
        raw.events.retain(|e| match e {
            egui::Event::Key { key: egui::Key::Tab, pressed, repeat, modifiers, .. } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                if *pressed && !*repeat {
                    presses.push(*modifiers);
                }
                false
            }
            _ => true,
        });
        self.tab_presses.extend(presses);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.app.pixels_per_point = ctx.pixels_per_point() as f64;
        if self.first_frame {
            self.first_frame = false;
            // automatic update check every time the app opens (never in test runs); a new version
            // opens the update pop-up
            let st = settings::get();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            if st.check_updates && self.shot.is_none() {
                settings::update(|s| s.last_update_check = now);
                self.app.update_check_auto = true;
                let c = ctx.clone();
                crate::updater::check(move || c.request_repaint());
            }
            let files = std::mem::take(&mut self.pending_open);
            self.app.startup();
            if !files.is_empty() {
                self.app.open_paths(files);
            }
        }
        // window title
        let title = self.app.album_name().unwrap_or_else(|| "EFFECTOR".into());
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(if title == "EFFECTOR" { title.clone() } else { format!("{title} — EFFECTOR") }));
            self.last_title = title;
        }
        // close requests
        // the album saves itself: closing only waits for the last writes
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            self.app.save_session(true);
        }
        self.app.tick(&ctx);
        if self.app.quit_for_update {
            self.app.quit_for_update = false;
            self.app.save_session(true);
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.handle_keys(&ctx);

        // GPU textures → egui
        let mut texs = canvas_view::CanvasTextures { output: None, original: None, crop: None, mask: None, checker: self.checker.id(), out_size: vec2(0.0, 0.0) };
        if let Some(rs) = frame.wgpu_render_state() {
            let zoom_px = self.app.display_zoom() * self.app.pixels_per_point;
            let nearest = self.app.output.as_ref().map(|o| {
                let (ow, _) = self.app.output_size();
                let tex_per_screen = o.width() as f64 / (ow as f64 * zoom_px).max(1.0);
                tex_per_screen < 0.5
            }).unwrap_or(false);
            texs.output = self.out_tex.sync(rs, self.app.display.as_ref(), nearest);
            texs.original = self.orig_tex.sync(rs, self.app.display_original.as_ref(), nearest);
            texs.crop = self.crop_tex.sync(rs, self.app.crop_view.as_ref(), false);
            let mask = if self.app.tool == crate::app::Tool::Masks { self.app.mask_view.as_ref() } else { None };
            texs.mask = self.mask_tex.sync(rs, mask, false);
        }

        let presenting = self.app.presenting && self.app.module == Module::Lab;
        let (hide_all, hide_side) = (self.app.hide_all_panels, self.app.hide_side_panels || self.app.hide_all_panels);
        if !presenting && !hide_all {
            egui::Panel::top("toolbar").exact_size(46.0).frame(egui::Frame::new().fill(panel_bg())).show_separator_line(true).show(ui, |ui| self.toolbar(ui));
        }
        // no album open: the welcome card (you always work inside an album)
        if !self.app.has_album() {
            egui::CentralPanel::no_frame().show(ui, |ui| gallery::welcome(ui, &mut self.app));
        } else if self.app.module == Module::Gallery {
            self.gallery_layout(ui, hide_all, hide_side);
        } else {
            if !presenting {
                let s = settings::get();
                let total = ui.available_width();
                let max_left = 200f32.max(480f32.min(total - s.right_width as f32 - 420.0));
                let max_right = 240f32.max(520f32.min(total - s.left_width as f32 - 420.0));
                if !hide_side {
                    let left = egui::Panel::left("left")
                        .resizable(true)
                        .default_size(s.left_width as f32)
                        .size_range(200.0..=max_left)
                        .frame(egui::Frame::new().fill(panel_bg()))
                        .show(ui, |ui| self.sidebar(ui));
                    let right = egui::Panel::right("right")
                        .resizable(true)
                        .default_size(s.right_width as f32)
                        .size_range(240.0..=max_right)
                        .frame(egui::Frame::new().fill(panel_bg()))
                        .show(ui, |ui| self.right_sidebar(ui));
                    let (lw, rw) = (left.response.rect.width() as f64, right.response.rect.width() as f64);
                    if (lw - s.left_width).abs() > 1.0 || (rw - s.right_width).abs() > 1.0 {
                        settings::update(|s| {
                            s.left_width = lw;
                            s.right_width = rw;
                        });
                    }
                }
                self.filmstrip_rect = Rect::NOTHING;
                if !hide_all {
                    egui::Panel::bottom("infobar").exact_size(28.0).frame(egui::Frame::new().fill(panel_bg())).show_separator_line(true).show(ui, |ui| self.info_bar(ui));
                    self.strip_panels(ui);
                }
                if let Some(p) = ctx.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None }) {
                    self.strip_focused = self.filmstrip_rect.contains(p);
                }
            }
            egui::CentralPanel::no_frame().show(ui, |ui| {
                canvas_view::canvas(ui, &mut self.app, &texs);
            });
        }
        if self.app.show_command_palette {
            browsers::command_palette(&ctx, &mut self.app);
        }
        if self.app.show_export {
            export_dialog::export_dialog(&ctx, &mut self.app);
        }
        if self.app.show_settings {
            dialogs::settings_window(&ctx, &mut self.app);
        }
        dialogs::dialogs(&ctx, &mut self.app);
        if self.app.show_update_popup && self.app.dialog.is_none() && !self.app.show_export {
            dialogs::update_popup(&ctx, &mut self.app);
        }
        self.handle_drops(&ctx);
        self.screenshot_mode(&ctx);
        // repaint while files hover (drop highlight)
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self) {
        self.app.save_session(true);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = panel_bg();
        let [r, g, b, _] = c.to_normalized_gamma_f32();
        [r, g, b, 1.0]
    }
}

impl EffectorUi {
    /// Dev/test helper: runs a tiny script of UI actions, then saves a screenshot and quits.
    /// Script: comma-separated steps like `effect:film`, `preset:Neon Noir`, `browser`, `presets`, `select:0`, `wait`.
    fn screenshot_mode(&mut self, ctx: &egui::Context) {
        let Some((path, script)) = self.shot.clone() else { return };
        let start = *self.shot_start.get_or_insert_with(std::time::Instant::now);
        ctx.request_repaint();
        let steps: Vec<&str> = script.split(',').filter(|s| !s.is_empty()).collect();
        let t = start.elapsed().as_secs_f32();
        // one step per 1.2 s after a 3 s warm-up
        let due = if t < 3.0 { 0 } else { ((t - 3.0) / 1.2) as usize + 1 };
        while self.shot_step < due.min(steps.len()) {
            let st = steps[self.shot_step];
            let (cmd, arg) = st.split_once(':').unwrap_or((st, ""));
            match cmd {
                "effect" => self.app.add_effect(arg),
                "preset" => {
                    if let Some(p) = crate::presets::all().into_iter().find(|p| p.name == arg) {
                        self.app.apply_preset(&p);
                    }
                }
                "drag" => self.shot_drag = arg.parse().unwrap_or(60),
                "grad" => {
                    self.shot_grad = arg.parse().unwrap_or(60);
                    self.app.begin_browse();
                }
                "doc" => {
                    let i: usize = arg.parse().unwrap_or(0);
                    if let Some(id) = self.app.view().get(i).copied() {
                        self.app.set_focus(id, true);
                    }
                }
                "browser" => self.app.show_effect_browser = true,
                // xmp:<file>: a LUT & Presets layer with that Lightroom preset; xmpconvert: converts
                // the selected one to layers
                "xmp" => {
                    if let Ok(pr) = crate::lrpreset::read_file(std::path::Path::new(arg)) {
                        self.app.add_preset_layer(pr);
                    }
                }
                "xmpconvert" => {
                    if let Some(id) = self.app.selected_id {
                        self.app.convert_preset_layer(id);
                    }
                }
                // resetmenu: the Reset pop-up of the right sidebar; texlist: the texture list of the
                // selected Image Overlay layer
                // flag / rate:<0-5>: the active photo; ffilter:<flag|noflag> / sfilter:<n>: filmstrip filters
                "flag" => self.app.set_rating(Some(true), None),
                "rate" => self.app.set_rating(None, Some(arg.parse().unwrap_or(0))),
                "ffilter" => {
                    let mut f = self.app.filter.clone();
                    if arg == "noflag" { f.unflagged = true } else { f.picked = true }
                    self.app.set_filter(f);
                }
                "sfilter" => {
                    let mut f = self.app.filter.clone();
                    f.stars = arg.parse().ok();
                    self.app.set_filter(f);
                }
                // album:<path>: opens (or creates) an album; import:<folder>; grid / loupe / lab;
                // meta: the metadata columns; colour:<red…>: label of the current photo; vcopy
                "album" => {
                    let p = std::path::Path::new(arg);
                    if p.exists() {
                        self.app.open_album(p);
                    } else {
                        let _ = self.app.create_album(p);
                    }
                }
                "import" => self.app.import_paths(vec![std::path::PathBuf::from(arg)]),
                "grid" => self.app.show_grid(),
                "loupe" => self.app.show_loupe(),
                "lab" => self.app.show_lab(),
                "next" => self.app.activate_next(1),
                "meta" => {
                    let mut f = self.app.filter.clone();
                    f.metadata_on = true;
                    self.app.set_filter(f);
                }
                "colour" => self.app.set_marks(None, None, Some(arg)),
                "reject" => self.app.set_marks(Some(-1), None, None),
                "vcopy" => self.app.create_virtual_copies(),
                "coll" => {
                    let ids: Vec<uuid::Uuid> = self.app.view().iter().take(5).copied().collect();
                    let id = self.app.create_collection(arg, None, false, &ids);
                    self.app.set_source(crate::app::SourceSel::Collection(id));
                }
                "selall" => self.app.strip_selection = self.app.view().iter().copied().collect(),
                // relink:<old folder>|<new folder>
                "relink" => {
                    if let Some((a, b)) = arg.split_once('|') {
                        self.app.relink_folder(std::path::PathBuf::from(a), std::path::PathBuf::from(b));
                    }
                }
                // group: groups every layer; label:<colour>: colour label of the selected layer
                "group" => {
                    self.app.select_all_layers();
                    self.app.group_selected();
                }
                "label" => {
                    if let Some(id) = self.app.selected_id {
                        let l = (!arg.is_empty()).then(|| arg.to_string());
                        self.app.update_layer(id, None, |n| n.label = l.clone());
                    }
                }
                "resetmenu" => egui::Popup::open_id(ctx, Id::new("reset-menu")),
                "texlist" => {
                    if let Some(lid) = self.app.selected_id {
                        egui::Popup::open_id(ctx, Id::new(("img-picker", lid, "image")).with("list"));
                    }
                }
                "clip" => self.app.perform(Action::ShowClipping, ctx),
                "scope" => crate::settings::update(|s| s.monitor_tab = "vectorscope".into()),
                // mask:<subject|background|linear|radial|brush>: a new mask on the selected layer
                "mask" => {
                    if let Some(shape) = crate::rendertest::test_mask_shape(arg) {
                        self.app.mask_new_for = self.app.selected_id;
                        self.app.add_mask_part(shape, None);
                    }
                }
                // maskadd:<kind> / masksub:<kind>: a part added to / subtracted from the selected mask
                "maskadd" | "masksub" => {
                    if let (Some(shape), Some(m)) = (crate::rendertest::test_mask_shape(arg), self.app.selected_mask) {
                        let mode = if cmd == "maskadd" { crate::model::MaskMode::Add } else { crate::model::MaskMode::Subtract };
                        self.app.add_mask_part(shape, Some((m, mode)));
                    }
                }
                // draw:<brush|linear|radial>: arms a mask drawing tool
                "draw" => self.app.start_mask_draw(match arg {
                    "brush" => Some(crate::app::MaskDraw::Brush),
                    "linear" => Some(crate::app::MaskDraw::Linear),
                    _ => Some(crate::app::MaskDraw::Radial),
                }),
                "presets" => self.app.set_show_presets(true),
                "palette" => self.app.show_command_palette = true,
                "export" => self.app.show_export = true,
                "settings" => self.app.show_settings = true,
                "update" => {
                    crate::updater::debug_set_available("9.9.9", "## Patch notes

### Novidades
- **Uma coisa nova** muito boa.
- Outra coisa.

---

## Instalação
...");
                    self.app.show_update_popup = true;
                }
                "crop" => self.app.begin_crop(),
                "split" => self.app.compare_split = true,
                "canvas" => self.app.set_tool(crate::app::Tool::Canvas),
                "masks" => self.app.set_tool(crate::app::Tool::Masks),
                "edit" => self.app.set_tool(crate::app::Tool::Edit),
                "hsladj" => settings::update(|s| s.hsl_tab = "s".into()),
                "light" => settings::update(|s| s.theme = Theme::Light),
                "pt" => settings::update(|s| s.language = settings::Language::Pt),
                "select" => {
                    let i: usize = arg.parse().unwrap_or(0);
                    let id = self.app.layers().flattened().get(i).map(|r| r.0.id);
                    self.app.set_selected(id);
                }
                _ => {}
            }
            self.shot_step += 1;
        }
        if self.shot_grad > 0 {
            self.shot_grad -= 1;
            if self.shot_grad % 3 == 0 {
                self.app.debug_gradient_step(self.shot_grad / 3);
            }
            if self.shot_grad == 0 {
                self.app.end_browse();
            }
            self.shot_start = Some(start + std::time::Duration::from_millis(16));
        }
        if self.shot_drag > 0 {
            self.shot_drag -= 1;
            self.app.debug_drag_step(self.shot_drag as u64);
            // keep the step clock paused while dragging
            self.shot_start = Some(start + std::time::Duration::from_millis(16));
        }
        let done_at = 3.0 + steps.len() as f32 * 1.2 + 2.5;
        if t > done_at && self.shot_step != usize::MAX {
            self.shot_step = usize::MAX;
            let c2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Ok(b) = crate::imageio::encode(&rgba, w, h, crate::imageio::Format::Png, 1.0, false) {
                    let _ = std::fs::write(&path, b);
                }
                c2.data_mut(|d| d.insert_temp(Id::new("shot-done"), true));
                c2.request_repaint();
            });
        }
        if ctx.data(|d| d.get_temp::<bool>(Id::new("shot-done")).unwrap_or(false)) {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn strip_panels(&mut self, ui: &mut Ui) {
        if settings::get().show_filmstrip && !self.app.docs.is_empty() {
            let fr = egui::Panel::bottom("filmstrip").exact_size(84.0).frame(egui::Frame::new().fill(panel_bg())).show_separator_line(false).show(ui, |ui| filmstrip::filmstrip(ui, &mut self.app));
            // the filter bar sits right above the strip
            let fb = egui::Panel::bottom("filterbar").exact_size(26.0).frame(egui::Frame::new().fill(panel_bg())).show_separator_line(false).show(ui, |ui| filmstrip::filter_bar(ui, &mut self.app));
            self.filmstrip_rect = fr.response.rect.union(fb.response.rect);
        }
    }

    /// Gallery: folders & collections | toolbar, filter bar, grid or loupe | information.
    fn gallery_layout(&mut self, ui: &mut Ui, hide_all: bool, hide_side: bool) {
        let s = settings::get();
        let total = ui.available_width();
        if !hide_side {
            let max_left = 200f32.max(420f32.min(total - s.right_width as f32 - 480.0));
            let max_right = 220f32.max(440f32.min(total - s.left_width as f32 - 480.0));
            egui::Panel::left("gallery-left")
                .resizable(true)
                .default_size(s.left_width.min(300.0) as f32)
                .size_range(200.0..=max_left)
                .frame(egui::Frame::new().fill(panel_bg()))
                .show(ui, |ui| gallery::left_panel(ui, &mut self.app));
            egui::Panel::right("gallery-right")
                .resizable(true)
                .default_size(s.right_width.min(300.0) as f32)
                .size_range(220.0..=max_right)
                .frame(egui::Frame::new().fill(panel_bg()))
                .show(ui, |ui| gallery::right_panel(ui, &mut self.app));
        }
        self.filmstrip_rect = Rect::NOTHING;
        if !hide_all {
            egui::Panel::top("gallery-tools").exact_size(36.0).frame(egui::Frame::new().fill(panel_bg())).show_separator_line(false).show(ui, |ui| gallery::toolbar(ui, &mut self.app));
            if self.app.show_filter_bar && self.app.gallery_view == GalleryView::Grid {
                let h = gallery::filter_bar_height(&self.app);
                egui::Panel::top("gallery-filter").exact_size(h).frame(egui::Frame::new().fill(panel_bg2())).show_separator_line(false).show(ui, |ui| gallery::filter_bar(ui, &mut self.app));
            }
            if self.app.gallery_view == GalleryView::Loupe {
                self.strip_panels(ui);
            }
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let rect = ui.available_rect_before_wrap();
            match self.app.gallery_view {
                GalleryView::Grid => gallery::grid(ui, &mut self.app),
                GalleryView::Loupe => gallery::loupe(ui, &mut self.app),
            }
            gallery::canvas_toast(ui, &self.app, rect);
        });
    }

    /// Histogram, tool strip and tool panel, with Reset / Export pinned to the bottom (the mirror of
    /// Effects / Presets at the top of the left sidebar).
    fn right_sidebar(&mut self, ui: &mut Ui) {
        const FOOTER_H: f32 = 28.0 + 2.0 * 10.0;
        let rect = ui.available_rect_before_wrap();
        let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - FOOTER_H));
        let foot = Rect::from_min_max(pos2(rect.left(), rect.bottom() - FOOTER_H), rect.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            ui.set_clip_rect(top);
            histogram::panel(ui, &mut self.app);
            tools::tool_strip(ui, &mut self.app);
            tools::tool_panel(ui, &mut self.app);
        });
        ui.painter().rect_filled(Rect::from_min_max(foot.min, pos2(foot.right(), foot.top() + 1.0)), CornerRadius::ZERO, separator());
        let inner = foot.shrink2(vec2(10.0, 10.0));
        let has = self.app.has_image();
        let bw = (inner.width() - 6.0) / 2.0;
        let r1 = Rect::from_min_size(inner.min, vec2(bw, 28.0));
        let r2 = Rect::from_min_size(pos2(inner.right() - bw, inner.top()), vec2(bw, 28.0));
        let reset_id = Id::new("reset-menu");
        let reset_open = egui::Popup::is_id_open(ui.ctx(), reset_id);
        let reset = footer_button(ui, r1, Id::new("reset-btn"), "arrow.counterclockwise", &tr("Reset"), has, reset_open);
        if reset.clicked() {
            ui.data_mut(|d| d.insert_temp(reset_id, crate::app::ResetParts::ALL));
            egui::Popup::toggle_id(ui.ctx(), reset_id);
        }
        let reset = reset.on_hover_text(tr("Choose what to reset"));
        egui::Popup::new(reset_id, ui.ctx().clone(), egui::PopupAnchor::from(&reset), ui.layer_id())
            .open_memory(None)
            .align(egui::RectAlign::TOP_START)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(bw.max(200.0));
                let mut parts: crate::app::ResetParts = ui.data(|d| d.get_temp(reset_id)).unwrap_or(crate::app::ResetParts::ALL);
                ui.add_space(2.0);
                ui.label(egui::RichText::new(spaced_upper(&tr("Reset"))).font(semibold(9.5)).extra_letter_spacing(0.8).color(text_faint()));
                ui.add_space(2.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                for (label, v) in [("Effects", &mut parts.effects), ("Masks", &mut parts.masks), ("Crop", &mut parts.crop), ("Canvas", &mut parts.canvas)] {
                    if let Some(n) = toggle_row(ui, label, *v) {
                        *v = n;
                    }
                }
                ui.add_space(4.0);
                let n = {
                    let mut ids = self.app.strip_selection.clone();
                    ids.extend(self.app.active_id);
                    ids
                };
                let label = if n.len() > 1 { trf("Reset %d images", &[&n.len()]) } else { tr("Apply") };
                ui.add_enabled_ui(parts.any(), |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(ui, &label, true).clicked() {
                            self.app.reset_parts(&n, parts);
                            egui::Popup::close_id(ui.ctx(), reset_id);
                        }
                    });
                });
                ui.data_mut(|d| d.insert_temp(reset_id, parts));
            });
        let export = footer_button(ui, r2, Id::new("export-btn"), "square.and.arrow.up", &tr("Export"), has, self.app.show_export);
        if export.clicked() {
            self.app.perform(Action::Export, &ui.ctx().clone());
        }
        export.on_hover_text(format!("{}  {}", tr("Export Image…"), shortcuts::display(Action::Export)));
    }

    /// Layers on top; when Effects or Presets is open it takes the lower part (split adjustable by
    /// dragging). Effects has priority: it replaces Presets while open, and Presets comes back after.
    fn sidebar(&mut self, ui: &mut Ui) {
        // app name and version, fixed at the bottom (1.0.1)
        let full = ui.available_rect_before_wrap();
        let bar = Rect::from_min_max(pos2(full.left(), full.bottom() - VERSION_BAR_H), full.max);
        let top = Rect::from_min_max(full.min, pos2(full.right(), bar.top()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            ui.set_clip_rect(top);
            self.sidebar_inner(ui);
        });
        version_bar(ui, bar);
    }

    fn sidebar_inner(&mut self, ui: &mut Ui) {
        let docked = (self.app.show_preset_browser || self.app.show_effect_browser) && self.app.has_image();
        let rect = ui.available_rect_before_wrap();
        if !docked {
            self.presets_rect = Rect::NOTHING;
            layers::layers_panel(ui, &mut self.app);
            return;
        }
        let h = rect.height();
        let frac = settings::get().presets_split as f32;
        let presets_h = (h * frac).max(180.0).min((h - 160.0).max(180.0));
        let split_y = rect.bottom() - presets_h;
        let top = Rect::from_min_max(rect.min, pos2(rect.right(), split_y - 0.5));
        let bottom = Rect::from_min_max(pos2(rect.left(), split_y + 0.5), rect.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            ui.set_clip_rect(top);
            layers::layers_panel(ui, &mut self.app);
        });
        // split handle
        let hr = Rect::from_center_size(pos2(rect.center().x, split_y), vec2(rect.width(), 9.0));
        let hresp = ui.interact(hr, Id::new("presets-split"), Sense::click_and_drag());
        let active = hresp.hovered() || hresp.dragged();
        ui.painter().rect_filled(Rect::from_center_size(pos2(rect.center().x, split_y), vec2(rect.width(), 1.0)), CornerRadius::ZERO, if active { with_alpha(ACCENT, 0.6) } else { separator() });
        if active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if hresp.dragged() {
            if let Some(p) = hresp.interact_pointer_pos() {
                let f = ((rect.bottom() - p.y) / h.max(1.0)).clamp(0.2, 0.85) as f64;
                settings::update(|s| s.presets_split = f);
            }
        }
        if hresp.double_clicked() {
            settings::update(|s| s.presets_split = 0.5);
        }
        let hresp = hresp.on_hover_text(tr("Drag to resize · double-click to reset"));
        let _ = hresp;
        self.presets_rect = bottom;
        ui.scope_builder(egui::UiBuilder::new().max_rect(bottom), |ui| {
            ui.set_clip_rect(bottom);
            if self.app.show_effect_browser {
                browsers::effect_browser(ui, &mut self.app);
            } else {
                browsers::presets_panel(ui, &mut self.app);
            }
        });
    }
}

/// Starts the windowed app.
pub fn run(open: Vec<PathBuf>) -> eframe::Result {
    let icon = crate::appicon::icon_rgba(256);
    let viewport = egui::ViewportBuilder::default()
        .with_title("EFFECTOR")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1000.0, 640.0])
        .with_icon(egui::IconData { rgba: icon, width: 256, height: 256 })
        .with_drag_and_drop(true);
    let mut wgpu_options = egui_wgpu::WgpuConfiguration::default();
    if let egui_wgpu::WgpuSetup::CreateNew(ref mut c) = wgpu_options.wgpu_setup {
        c.power_preference = eframe::wgpu::PowerPreference::HighPerformance;
        c.device_descriptor = Arc::new(|adapter: &eframe::wgpu::Adapter| eframe::wgpu::DeviceDescriptor {
            label: Some("effector"),
            required_features: crate::gpu::wanted_features(adapter),
            required_limits: crate::gpu::wanted_limits(adapter),
            ..Default::default()
        });
    }
    // test runs (EFFECTOR_SUPPORT_DIR) keep egui's own window / panel state in their folder too
    let persistence_path = std::env::var("EFFECTOR_SUPPORT_DIR").ok().map(|_| settings::support_dir().join("data").join("app.ron"));
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, wgpu_options, centered: true, persistence_path, ..Default::default() };
    eframe::run_native("EFFECTOR", options, Box::new(move |cc| Ok(Box::new(EffectorUi::new(cc, open)))))
}

pub fn version_line() -> String { format!("EFFECTOR {VERSION}") }


/// Whether Ctrl+V (without Shift / Alt) is physically held right now (Windows only; elsewhere the
/// clipboard events already cover every case).
#[cfg(target_os = "windows")]
fn os_ctrl_v_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let down = |vk: i32| unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 };
    // VK_V, VK_CONTROL, VK_SHIFT, VK_MENU (Alt)
    down(0x56) && down(0x11) && !down(0x10) && !down(0x12)
}

#[cfg(not(target_os = "windows"))]
fn os_ctrl_v_down() -> bool {
    false
}

/// The yellow buttons pinned to the bottom of the right sidebar.
fn footer_button(ui: &mut Ui, r: Rect, id: Id, symbol: &str, label: &str, enabled: bool, on: bool) -> egui::Response {
    let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
    let mut bg = if on { with_alpha(ACCENT, 0.75) } else { ACCENT };
    if resp.is_pointer_button_down_on() {
        bg = with_alpha(bg, 0.75);
    }
    if !enabled {
        bg = with_alpha(bg, 0.4);
    }
    ui.painter().rect_filled(r, CornerRadius::same(7), bg);
    if on {
        ui.painter().rect_stroke(r, CornerRadius::same(7), egui::Stroke::new(1.5, text()), egui::StrokeKind::Inside);
    }
    let g = ui.painter().layout_job(rich_job(&format!("{}  {}", icon_text(symbol), label), semibold(12.0), egui::Color32::BLACK, None));
    ui.painter().galley(r.center() - g.size() / 2.0, g, egui::Color32::BLACK);
    resp
}
