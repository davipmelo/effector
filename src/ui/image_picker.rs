//! Inspector control of an image parameter (Image Overlay): the texture group and a dropdown of its
//! textures (built-in library, downloaded once), Shuffle, and the user's own files (button or drop).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use egui::{pos2, vec2, Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui};
use uuid::Uuid;

use super::theme::*;
use super::widgets::*;
use crate::app::AppState;
use crate::l10n::{tr, trf};
use crate::model::{ImageRef, LayerNode, ParamValue};
use crate::textures::{self, Download};

/// egui textures of thumbnails, by image id.
fn thumbs() -> &'static Mutex<HashMap<String, Option<egui::TextureHandle>>> {
    static T: OnceLock<Mutex<HashMap<String, Option<egui::TextureHandle>>>> = OnceLock::new();
    T.get_or_init(Default::default)
}

/// Thumbnail of an image; loads a few per frame (`budget`) so opening a category never stalls.
fn thumb_tex(ui: &Ui, r: &ImageRef, budget: &mut usize) -> Option<egui::TextureHandle> {
    if let Some(t) = thumbs().lock().unwrap().get(&r.id) {
        return t.clone();
    }
    if *budget == 0 {
        ui.ctx().request_repaint();
        return None;
    }
    *budget -= 1;
    let t = textures::thumbnail(r, 256).map(|d| {
        ui.ctx().load_texture(format!("ovthumb-{}", r.id), egui::ColorImage::from_rgba_unmultiplied([d.w, d.h], &d.rgba), Default::default())
    });
    let mut m = thumbs().lock().unwrap();
    // keep it from growing without bound (user images change ids)
    if m.len() > 600 {
        m.clear();
    }
    m.insert(r.id.clone(), t.clone());
    t
}

fn paint_thumb(ui: &Ui, rect: Rect, tex: Option<&egui::TextureHandle>, highlighted: bool) {
    ui.painter().rect_filled(rect, CornerRadius::same(5), field());
    if let Some(t) = tex {
        // aspect fill
        let ts = t.size_vec2();
        let s = (rect.width() / ts.x).max(rect.height() / ts.y);
        let (uw, uh) = ((rect.width() / (ts.x * s)).min(1.0), (rect.height() / (ts.y * s)).min(1.0));
        let uv = Rect::from_min_max(pos2((1.0 - uw) / 2.0, (1.0 - uh) / 2.0), pos2((1.0 + uw) / 2.0, (1.0 + uh) / 2.0));
        let mut mesh = egui::Mesh::with_texture(t.id());
        mesh.add_rect_with_uv(rect, uv, Color32::WHITE);
        ui.painter().with_clip_rect(rect).add(egui::Shape::mesh(mesh));
    } else {
        paint_icon(ui, rect, "photo", 14.0, text_faint());
    }
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(if highlighted { 1.5 } else { 1.0 }, if highlighted { ACCENT } else { separator() }),
        StrokeKind::Inside,
    );
}

/// Shown name: "Paper 10" (category translated) or the user's file name.
pub fn display_name(r: &ImageRef) -> String {
    if let Some(id) = r.builtin_id() {
        let (cat, n) = id.split_once('/').unwrap_or(("", id));
        let num = n.rsplit('-').next().unwrap_or(n);
        if let Some(c) = textures::library().and_then(|l| l.iter().find(|c| c.id == cat).map(|c| c.name.clone())) {
            return format!("{} {}", tr(&c), num);
        }
        return r.name.clone();
    }
    r.name.clone()
}

fn category_of(r: &ImageRef) -> Option<String> { r.builtin_id().and_then(|id| id.split_once('/')).map(|(c, _)| c.to_string()) }

/// A tiny xorshift seeded by the clock (Shuffle).
fn random(n: usize) -> usize {
    static S: Mutex<u64> = Mutex::new(0);
    let mut s = S.lock().unwrap();
    if *s == 0 {
        *s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1;
    }
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    (*s % n.max(1) as u64) as usize
}

#[derive(Clone, Default)]
struct Mem {
    /// the texture list is open (to notice when it closes)
    open: bool,
    /// the list was just opened: scroll it to the current texture
    scroll_to: bool,
    /// texture when the list opened (hover / key previews go back to it unless one is picked)
    initial: Option<ImageRef>,
    /// texture being previewed (hover / ↑↓ in the open list)
    preview: Option<String>,
    /// the last preview came from the keyboard: the pointer doesn't take over until it moves
    key_mouse: Option<egui::Pos2>,
}

const ROW_H: f32 = 38.0;
const USER_CAT: &str = "__user";

/// Image control (0.9.2): the texture group, then a dropdown of that group's textures (thumbnail +
/// name, live preview on hover and with ↑↓ / W·S), Shuffle, and a separate button for your own
/// file (dropping an image on the control works too).
pub fn image_control(ui: &mut Ui, app: &mut AppState, layer: &LayerNode, key: &str, cur: Option<ImageRef>) {
    let lid = layer.id;
    let mem_id = Id::new(("img-picker", lid, key));
    let popup_id = mem_id.with("list");
    let mut mem: Mem = ui.data(|d| d.get_temp(mem_id).unwrap_or_default());
    let lib = textures::library();
    let dl = textures::download_state();
    let hovering_files = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let mut budget = 6usize;
    let mut pick: Option<ImageRef> = None;
    let mut preview: Option<ImageRef> = None;
    let mut shuffle = false;
    let start = ui.cursor().min;
    let w = ui.available_width();
    ui.spacing_mut().item_spacing.y = 6.0;
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    // the list closed without a pick: back to the texture it started from
    if mem.open && !open {
        if let Some(init) = mem.initial.take() {
            if cur.as_ref().map(|c| c.id != init.id).unwrap_or(true) {
                app.set_param(lid, key, ParamValue::Image(init), false);
            }
        }
        mem.preview = None;
        app.end_browse();
    }
    mem.open = open;

    if let Some(lib) = &lib {
        // 1. the group
        let cat_id = cur.as_ref().and_then(category_of).filter(|c| lib.iter().any(|x| x.id == *c)).unwrap_or_else(|| USER_CAT.to_string());
        let items: Vec<PickerItem> = lib.iter().map(|c| PickerItem::new(&c.id, &format!("{}  ·  {}", tr(&c.name), c.items.len()), None)).collect();
        let title = if cat_id == USER_CAT { Some(tr("Your image")) } else { None };
        let r = picker_field(ui, "texcat", &items, &cat_id, title.as_deref(), &[], true);
        if r.opened {
            app.begin_browse();
        }
        if let Some(c) = r.selected.and_then(|id| lib.iter().find(|x| x.id == id)) {
            if let Some(it) = c.items.first() {
                app.set_param(lid, key, ParamValue::Image(ImageRef::builtin(&it.id, &it.name)), false);
            }
        }
        if r.closed {
            app.end_browse();
        }
        let group: Vec<ImageRef> = lib.iter().find(|c| c.id == cat_id).map(|c| c.items.iter().map(|i| ImageRef::builtin(&i.id, &i.name)).collect()).unwrap_or_default();

        // 2. the texture of that group + shuffle
        let (row, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        let fr = Rect::from_min_max(row.min, pos2(row.right() - 30.0 - 6.0, row.bottom()));
        let dice = Rect::from_min_max(pos2(fr.right() + 6.0, row.top()), row.max);
        let enabled = !group.is_empty();
        let fresp = ui.interact(fr, mem_id.with("field"), if enabled { Sense::click() } else { Sense::hover() });
        ui.painter().rect_filled(fr, CornerRadius::same(6), if open || fresp.hovered() { field_strong() } else { field() });
        if fresp.has_focus() && !open {
            ui.painter().rect_stroke(fr, CornerRadius::same(6), Stroke::new(1.0, with_alpha(ACCENT, 0.7)), StrokeKind::Inside);
        }
        let tr_ = Rect::from_min_size(pos2(fr.left() + 4.0, fr.top() + 4.0), vec2(32.0, fr.height() - 8.0));
        let tex = cur.as_ref().and_then(|c| thumb_tex(ui, c, &mut budget));
        paint_thumb(ui, tr_, tex.as_ref(), false);
        let name = cur.as_ref().map(display_name).unwrap_or_else(|| tr("No image"));
        let mut job = rich_job(&name, label_font(), text(), None);
        job.wrap = egui::text::TextWrapping::truncate_at_width(fr.right() - tr_.right() - 30.0);
        let g = ui.painter().layout_job(job);
        ui.painter().galley(pos2(tr_.right() + 8.0, fr.center().y - g.size().y / 2.0), g, text());
        paint_icon(ui, Rect::from_center_size(pos2(fr.right() - 12.0, fr.center().y), vec2(10.0, 10.0)), "chevron.up.chevron.down", 9.0, text_dim());
        let fresp = fresp.on_hover_text(tr("Click to choose · ↑↓ or W/S to browse"));
        if fresp.clicked() {
            fresp.request_focus();
            if open {
                // closing by the field keeps what is shown
                mem.initial = None;
            } else {
                mem.initial = cur.clone();
                mem.scroll_to = true;
                app.begin_browse();
            }
            egui::Popup::toggle_id(ui.ctx(), popup_id);
        }
        // ↑ / ↓ / W / S: on the focused field they step through the group; in the open list they
        // move the preview (Enter keeps it, Esc goes back)
        let (up, down, enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W),
                i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if fresp.has_focus() || open {
            ui.memory_mut(|m| m.set_focus_lock_filter(fresp.id, egui::EventFilter { vertical_arrows: true, horizontal_arrows: false, tab: false, escape: true }));
        }
        let at = |id: Option<&str>| id.and_then(|id| group.iter().position(|g| g.id == id));
        if (up || down) && !group.is_empty() && (fresp.has_focus() || open) {
            let from = if open { at(mem.preview.as_deref()).or_else(|| at(cur.as_ref().map(|c| c.id.as_str()))) } else { at(cur.as_ref().map(|c| c.id.as_str())) };
            let i = from.map(|i| i as i64).unwrap_or(-1);
            let n = (i + if up { -1 } else { 1 }).clamp(0, group.len() as i64 - 1) as usize;
            if open {
                mem.preview = Some(group[n].id.clone());
                mem.key_mouse = ui.ctx().pointer_hover_pos();
                mem.scroll_to = true;
                preview = Some(group[n].clone());
            } else if Some(n) != from {
                pick = Some(group[n].clone());
            }
        }
        if open && enter {
            mem.initial = None;
            egui::Popup::close_id(ui.ctx(), popup_id);
        }
        if open && esc {
            egui::Popup::close_id(ui.ctx(), popup_id);
        }
        let dresp = ui.interact(dice, mem_id.with("dice"), Sense::click());
        ui.painter().rect_filled(dice, CornerRadius::same(6), if dresp.hovered() { field_strong() } else { field() });
        paint_icon(ui, dice, "dice", 13.0, text());
        if dresp.on_hover_text(tr("Shuffle: another texture of the same kind, flipped or turned")).clicked() {
            shuffle = true;
        }
        // the list: this group's textures
        let mouse = ui.ctx().pointer_hover_pos();
        let mut any_hover = false;
        egui::Popup::new(popup_id, ui.ctx().clone(), egui::PopupAnchor::from(fr), ui.layer_id())
            .open_memory(None)
            .align(egui::RectAlign::BOTTOM_START)
            .width(w)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(w - 12.0);
                egui::ScrollArea::vertical().id_salt(("img-list", lid)).max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for r in &group {
                        let rw = ui.available_width();
                        let (rect, resp) = ui.allocate_exact_size(vec2(rw, ROW_H), Sense::click());
                        let sel = mem.initial.as_ref().or(cur.as_ref()).map(|c| c.id == r.id).unwrap_or(false);
                        let hl = mem.preview.as_deref() == Some(r.id.as_str());
                        if hl {
                            ui.painter().rect_filled(rect, CornerRadius::same(6), row_hover());
                        } else if sel {
                            ui.painter().rect_filled(rect, CornerRadius::same(6), row_selected());
                        }
                        if ui.is_rect_visible(rect) {
                            let t = Rect::from_min_size(pos2(rect.left() + 4.0, rect.top() + 4.0), vec2(48.0, ROW_H - 8.0));
                            let tex = thumb_tex(ui, r, &mut budget);
                            paint_thumb(ui, t, tex.as_ref(), false);
                            ui.painter().text(pos2(t.right() + 10.0, rect.center().y), egui::Align2::LEFT_CENTER, display_name(r), regular(12.0), text());
                            if sel {
                                paint_icon(ui, Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), vec2(12.0, 12.0)), "checkmark", 11.0, text());
                            }
                        }
                        if (hl || (sel && mem.preview.is_none())) && mem.scroll_to {
                            ui.scroll_to_rect(rect, Some(egui::Align::Center));
                            mem.scroll_to = false;
                        }
                        // hover previews live (unless the keyboard just moved and the mouse hasn't)
                        if resp.hovered() && (mem.key_mouse.is_none() || mem.key_mouse != mouse) {
                            mem.key_mouse = None;
                            any_hover = true;
                            if mem.preview.as_deref() != Some(r.id.as_str()) {
                                mem.preview = Some(r.id.clone());
                                preview = Some(r.clone());
                            }
                        }
                        if resp.clicked() {
                            pick = Some(r.clone());
                            mem.initial = None;
                            egui::Popup::close_id(ui.ctx(), popup_id);
                        }
                    }
                    ui.add_space(4.0);
                });
            });
        // the pointer left the rows (list still open): back to the starting texture
        if open && !any_hover && mem.key_mouse.is_none() && mem.preview.is_some() && pick.is_none() && preview.is_none() {
            mem.preview = None;
            if let Some(init) = mem.initial.clone() {
                if cur.as_ref().map(|c| c.id != init.id).unwrap_or(true) {
                    preview = Some(init);
                }
            }
        }
    } else {
        // the built-in textures aren't on this computer yet
        egui::Frame::new().inner_margin(8).fill(field()).corner_radius(CornerRadius::same(7)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            match &dl {
                Download::Running { done, total } => {
                    let mb = |b: u64| b as f64 / 1_000_000.0;
                    let total_mb = if *total > 0 { mb(*total) } else { textures::PACK_APPROX_MB as f64 };
                    ui.add(egui::ProgressBar::new(if *total > 0 { *done as f32 / *total as f32 } else { 0.0 }).desired_height(6.0));
                    ui.label(
                        egui::RichText::new(trf("Downloading the texture library… %@ of %@ MB", &[&format!("{:.0}", mb(*done)), &format!("{total_mb:.0}")]))
                            .font(regular(10.5))
                            .color(text_dim()),
                    );
                }
                Download::Unpacking => {
                    ui.label(egui::RichText::new(tr("Installing the texture library…")).font(regular(10.5)).color(text_dim()));
                }
                Download::Failed(e) => {
                    ui.label(egui::RichText::new(format!("{} ({e})", tr("The texture library could not be downloaded"))).font(regular(10.5)).color(text_dim()));
                    if pill_button(ui, &tr("Try Again"), true).clicked() {
                        textures::ensure_library(true);
                    }
                }
                Download::Idle => {
                    ui.label(
                        egui::RichText::new(trf("The built-in textures are downloaded once (about %d MB).", &[&textures::PACK_APPROX_MB]))
                            .font(regular(10.5))
                            .color(text_dim()),
                    );
                    if pill_button(ui, &tr("Download Textures"), true).clicked() {
                        textures::ensure_library(true);
                    }
                }
            }
        });
    }

    // your own image: its own button so it is never hidden in the list
    let own = pill_icon_button(ui, "folder", &tr("Use Your Own Image…"), false);
    if own.on_hover_text(tr("Any image file; it is saved inside presets and projects. You can also drop one here.")).clicked() {
        if let Some(f) = rfd::FileDialog::new().add_filter(&tr("Images"), &crate::imageio::IMAGE_EXTS).pick_file() {
            match textures::user_image_from_file(&f) {
                Ok(r) => pick = Some(r),
                Err(e) => app.alert(&tr("This image could not be opened."), &e),
            }
        }
    }
    if hovering_files {
        ui.label(egui::RichText::new(tr("Drop to use this image")).font(regular(10.0)).color(accent_text()));
    }

    // files dropped on this control
    let rect = Rect::from_min_max(start, pos2(start.x + w, ui.cursor().min.y));
    let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| {
        let over = i.pointer.hover_pos().map(|p| rect.contains(p)).unwrap_or(false);
        if over { i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect() } else { vec![] }
    });
    if let Some(f) = dropped.first() {
        match textures::user_image_from_file(f) {
            Ok(r) => pick = Some(r),
            Err(e) => app.alert(&tr("This image could not be opened."), &e),
        }
        ui.ctx().input_mut(|i| i.raw.dropped_files.clear());
    }
    if shuffle {
        do_shuffle(app, lid, key, cur.as_ref(), lib.as_deref().map(|v| v.as_slice()));
    }
    if let Some(r) = pick {
        app.set_param(lid, key, ParamValue::Image(r), false);
    } else if let Some(r) = preview {
        app.set_param(lid, key, ParamValue::Image(r), false);
    }
    ui.data_mut(|d| d.insert_temp(mem_id, mem));
}

/// Another texture of the same category (any category for the user's images), randomly flipped
/// and turned 0° / 180°, as one undo step.
fn do_shuffle(app: &mut AppState, lid: Uuid, key: &str, cur: Option<&ImageRef>, lib: Option<&[textures::Category]>) {
    let Some(lib) = lib else {
        textures::ensure_library(true);
        return;
    };
    let cat = cur.and_then(category_of);
    let pool: Vec<&textures::Item> = match lib.iter().find(|c| Some(&c.id) == cat.as_ref()) {
        Some(c) => c.items.iter().collect(),
        None => lib.iter().flat_map(|c| c.items.iter()).collect(),
    };
    let pool: Vec<&textures::Item> = pool.into_iter().filter(|i| cur.map(|c| c.builtin_id() != Some(i.id.as_str())).unwrap_or(true)).collect();
    if pool.is_empty() {
        return;
    }
    let it = pool[random(pool.len())];
    let r = ImageRef::builtin(&it.id, &it.name);
    let (fh, fv, rot) = (random(2) == 1, random(2) == 1, if random(2) == 1 { 180.0 } else { 0.0 });
    let key = key.to_string();
    app.update_layer(lid, None, |n| {
        n.params.set(&key, ParamValue::Image(r.clone()));
        n.params.set("flipH", ParamValue::Bool(fh));
        n.params.set("flipV", ParamValue::Bool(fv));
        n.params.set("rotation", ParamValue::Number(rot));
    });
}
