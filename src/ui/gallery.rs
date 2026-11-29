//! Gallery (1.0): the album's photos as a zoomable grid or one at a time (loupe), with the Library
//! Filter (text, attributes, metadata columns), sorting, folders and collections on the left and
//! the photo's information on the right. Everything drawn here comes from the small cached
//! previews, and only the cells on screen are laid out, so thousands of photos scroll smoothly.

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

use egui::{pos2, vec2, Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui};
use uuid::Uuid;

use super::filmstrip::paint_flag;
use super::theme::*;
use super::widgets::*;
use crate::app::{label_color, AppState, GalleryView, LibraryFilter, MetaColumn, MetaField, Module, SortKey, SourceSel, StarOp, LABELS};
use crate::l10n::{tr, trf};
use crate::settings;
use crate::shortcuts::Action;

// MARK: - Shared attribute filters

/// Flags, stars, color labels and edit state. Returns true when something changed.
pub fn attribute_filters(ui: &mut Ui, f: &mut LibraryFilter) -> bool {
    let before = f.clone();
    ui.spacing_mut().item_spacing.x = 3.0;
    // flags: show-only toggles
    for (which, help) in [(1, "Picked photos (P)"), (0, "Unflagged photos (U)"), (-1, "Rejected photos (X)")] {
        let on = match which {
            1 => f.picked,
            0 => f.unflagged,
            _ => f.rejected,
        };
        let (r, resp) = ui.allocate_exact_size(vec2(24.0, 20.0), Sense::click());
        ui.painter().rect_filled(r, CornerRadius::same(5), if on { with_alpha(ACCENT, 0.9) } else if resp.hovered() { field_strong() } else { field() });
        let c = if on { Color32::BLACK } else { text_dim() };
        let fr = Rect::from_center_size(r.center(), vec2(9.0, 10.0));
        match which {
            1 => paint_flag(ui, fr, c, true),
            0 => paint_flag(ui, fr, c, false),
            _ => {
                paint_flag(ui, fr, c, true);
                ui.painter().line_segment([fr.left_bottom() + vec2(-1.0, 1.0), fr.right_top() + vec2(1.0, -1.0)], Stroke::new(1.6, if on { Color32::BLACK } else { Color32::from_rgb(235, 80, 70) }));
            }
        }
        if resp.on_hover_text(tr(help)).clicked() {
            match which {
                1 => f.picked = !f.picked,
                0 => f.unflagged = !f.unflagged,
                _ => f.rejected = !f.rejected,
            }
        }
    }
    ui.add_space(8.0);
    // star comparison + stars
    let g = ui.painter().layout_no_wrap(f.op.symbol().to_string(), medium(12.0), text());
    let (r, op_resp) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
    ui.painter().rect_filled(r, CornerRadius::same(5), if op_resp.hovered() { field_strong() } else { field() });
    ui.painter().galley(r.center() - g.size() / 2.0, g, text());
    let op_resp = op_resp.on_hover_text(format!("{} · {}", tr(f.op.label()), tr("click to change")));
    if op_resp.clicked() {
        let i = StarOp::ALL.iter().position(|o| *o == f.op).unwrap_or(0);
        f.op = StarOp::ALL[(i + 1) % StarOp::ALL.len()];
    }
    op_resp.context_menu(|ui| {
        for o in StarOp::ALL {
            if ui.selectable_label(f.op == o, format!("{}   {}", o.symbol(), tr(o.label()))).clicked() {
                f.op = o;
                ui.close();
            }
        }
    });
    let cur = f.stars.unwrap_or(0);
    let mut hover_star = 0u8;
    let mut star_rects = vec![];
    for k in 1..=5u8 {
        let (r, resp) = ui.allocate_exact_size(vec2(15.0, 20.0), Sense::click());
        if resp.hovered() {
            hover_star = k;
        }
        let help = if k == 1 { tr("1 star") } else { trf("%d stars", &[&k]) };
        if resp.on_hover_text(help).clicked() {
            f.stars = if f.stars == Some(k) { None } else { Some(k) };
        }
        star_rects.push(r);
    }
    for (i, r) in star_rects.iter().enumerate() {
        let k = i as u8 + 1;
        let lit = if hover_star > 0 { k <= hover_star } else { k <= cur };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, if lit { "\u{2605}" } else { "\u{2606}" }, regular(13.0), if lit { ACCENT } else { text_faint() });
    }
    ui.add_space(8.0);
    // color labels
    for (id, _, _) in LABELS.iter() {
        let on = f.labels.contains(*id);
        let (r, resp) = ui.allocate_exact_size(vec2(16.0, 20.0), Sense::click());
        let c = label_color(id).unwrap_or(text_dim());
        let sq = Rect::from_center_size(r.center(), vec2(11.0, 11.0));
        ui.painter().rect_filled(sq, CornerRadius::same(3), if on || resp.hovered() { c } else { with_alpha(c, 0.55) });
        if on {
            ui.painter().rect_stroke(sq.expand(2.0), CornerRadius::same(4), Stroke::new(1.5, text()), StrokeKind::Outside);
        }
        if resp.on_hover_text(tr(crate::app::label_name(id))).clicked() {
            if on {
                f.labels.remove(*id);
            } else {
                f.labels.insert(id.to_string());
            }
        }
    }
    {
        let on = f.labels.contains("none");
        let (r, resp) = ui.allocate_exact_size(vec2(16.0, 20.0), Sense::click());
        let sq = Rect::from_center_size(r.center(), vec2(11.0, 11.0));
        ui.painter().rect_stroke(sq, CornerRadius::same(3), Stroke::new(1.2, if on { text() } else { text_faint() }), StrokeKind::Inside);
        if resp.on_hover_text(tr("No Label")).clicked() {
            if on {
                f.labels.remove("none");
            } else {
                f.labels.insert("none".into());
            }
        }
    }
    ui.add_space(8.0);
    // edited / virtual copies
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 20.0), Sense::click());
    let on = f.edited.is_some();
    ui.painter().rect_filled(r, CornerRadius::same(5), if on { with_alpha(ACCENT, 0.9) } else if resp.hovered() { field_strong() } else { field() });
    paint_icon(ui, r, "wand.and.stars", 11.0, if on { Color32::BLACK } else { text_dim() });
    if f.edited == Some(false) {
        ui.painter().line_segment([r.left_bottom() + vec2(6.0, -4.0), r.right_top() + vec2(-6.0, 4.0)], Stroke::new(1.5, Color32::BLACK));
    }
    let help = match f.edited {
        None => tr("Edited photos only"),
        Some(true) => tr("Edited photos only · click for unedited only"),
        Some(false) => tr("Unedited photos only · click to show all"),
    };
    if resp.on_hover_text(help).clicked() {
        f.edited = match f.edited {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
    }
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 20.0), Sense::click());
    ui.painter().rect_filled(r, CornerRadius::same(5), if f.copies { with_alpha(ACCENT, 0.9) } else if resp.hovered() { field_strong() } else { field() });
    paint_icon(ui, r, "doc.on.doc", 11.0, if f.copies { Color32::BLACK } else { text_dim() });
    if resp.on_hover_text(tr("Virtual copies only")).clicked() {
        f.copies = !f.copies;
    }
    *f != before
}

// MARK: - Toolbar above the grid

pub fn toolbar(ui: &mut Ui, app: &mut AppState) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::ZERO, panel_bg());
    ui.painter().rect_filled(Rect::from_min_size(pos2(rect.left(), rect.bottom() - 1.0), vec2(rect.width(), 1.0)), CornerRadius::ZERO, separator());
    let ctx = ui.ctx().clone();
    ui.horizontal_centered(|ui| {
        ui.add_space(10.0);
        ui.spacing_mut().item_spacing.x = 4.0;
        // grid / loupe
        let grid = app.gallery_view == GalleryView::Grid;
        if icon_button(ui, "square.grid.2x2", &action_hint("Grid", Action::GridView), grid, 12.0).clicked() {
            app.show_grid();
        }
        if icon_button(ui, "photo", &action_hint("Loupe", Action::LoupeView), !grid, 12.0).clicked() {
            app.show_loupe();
        }
        ui.add_space(10.0);
        // sort
        ui.label(egui::RichText::new(tr("Sort")).font(regular(11.0)).color(text_faint()));
        let sort_label = tr(app.sort.label());
        let resp = ui.add(egui::Button::new(rich_job(&format!("{sort_label}  {}", icon_text("chevron.down")), regular(11.5), text(), None)).frame(true).fill(field()));
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(180.0);
            for k in SortKey::ALL {
                if ui.selectable_label(app.sort == k, tr(k.label())).clicked() {
                    let d = app.sort_desc;
                    app.set_sort(k, d);
                    ui.close();
                }
            }
        });
        let dir = if app.sort_desc { "arrow.down" } else { "arrow.up" };
        if icon_button(ui, dir, if app.sort_desc { "Descending · click for ascending" } else { "Ascending · click for descending" }, false, 11.0).clicked() {
            let k = app.sort;
            let d = !app.sort_desc;
            app.set_sort(k, d);
        }
        ui.add_space(10.0);
        let fb = app.show_filter_bar;
        if icon_button(ui, "slider.horizontal.3", &action_hint("Show / Hide Filter Bar", Action::ToggleFilterBar), fb, 12.0).clicked() {
            app.perform(Action::ToggleFilterBar, &ctx);
        }
        // counts
        let n = app.view().len();
        let total = app.docs.len();
        let sel = app.strip_selection.len();
        let mut s = if n == total { trf("%d photos", &[&n]) } else { trf("%d of %d photos", &[&n, &total]) };
        if sel > 1 {
            s = format!("{s} · {}", trf("%d selected", &[&sel]));
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new(s).font(regular(11.0)).color(text_dim()));
        if let Some((done, all)) = app.import_progress {
            ui.add_space(8.0);
            ui.add(egui::Spinner::new().size(11.0));
            ui.label(egui::RichText::new(trf("Importing %d / %d", &[&done, &all])).font(regular(11.0)).color(accent_text()))
                .on_hover_text(tr("Previews and metadata are read in the background; you can keep working"));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(10.0);
            if grid {
                // thumbnail size
                let mut g = settings::get().grid_size as f32;
                let resp = ui.add_sized(vec2(120.0, 18.0), egui::Slider::new(&mut g, crate::app::GRID_MIN as f32..=crate::app::GRID_MAX as f32).show_value(false));
                if resp.changed() {
                    settings::update(|s| s.grid_size = g as f64);
                }
                resp.on_hover_text(keys_hint(&tr("Thumbnail size · = / - or ⌘ + scroll")));
                let (ir, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                paint_icon(ui, ir, "square.grid.2x2", 11.0, text_faint());
                let info = settings::get().grid_info;
                if icon_button(ui, "info.circle", "Show file names and settings under the photos", info, 11.0).clicked() {
                    settings::update(|s| s.grid_info = !info);
                }
            }
            if app.caps_lock {
                let g = ui.painter().layout_no_wrap(tr("Auto advance"), semibold(10.0), Color32::BLACK);
                let (r, resp) = ui.allocate_exact_size(g.size() + vec2(14.0, 6.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(255), ACCENT);
                ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::BLACK);
                resp.on_hover_text(tr("Caps Lock is on: flags, stars and labels move to the next photo"));
            }
        });
    });
}

// MARK: - Library Filter bar

pub fn filter_bar(ui: &mut Ui, app: &mut AppState) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::ZERO, panel_bg2());
    ui.painter().rect_filled(Rect::from_min_size(pos2(rect.left(), rect.bottom() - 1.0), vec2(rect.width(), 1.0)), CornerRadius::ZERO, separator());
    let mut f = app.filter.clone();
    let row = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(row), |ui| {
        ui.horizontal_centered(|ui| {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(egui::RichText::new(spaced_upper(&tr("Filter"))).font(semibold(9.5)).extra_letter_spacing(0.8).color(text_faint()));
            ui.add_space(6.0);
            // text
            let (tr_, _) = ui.allocate_exact_size(vec2(190.0, 22.0), Sense::hover());
            ui.painter().rect_filled(tr_, CornerRadius::same(6), field());
            paint_icon(ui, Rect::from_center_size(pos2(tr_.left() + 12.0, tr_.center().y), vec2(12.0, 12.0)), "magnifyingglass", 11.0, text_faint());
            let te = Rect::from_min_max(pos2(tr_.left() + 24.0, tr_.top() + 3.0), pos2(tr_.right() - 6.0, tr_.bottom() - 3.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(te), |ui| {
                ui.add(egui::TextEdit::singleline(&mut f.text).id(Id::new("gallery-search")).frame(egui::Frame::NONE).hint_text(tr("Name, camera, lens, folder…")).font(regular(11.5)).desired_width(te.width()));
            });
            ui.add_space(10.0);
            attribute_filters(ui, &mut f);
            ui.add_space(10.0);
            // metadata columns
            let on = f.metadata_on;
            let g = ui.painter().layout_no_wrap(tr("Metadata"), regular(11.0), if on { Color32::BLACK } else { text_dim() });
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 30.0, 20.0), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::same(5), if on { ACCENT } else if resp.hovered() { field_strong() } else { field() });
            paint_icon(ui, Rect::from_center_size(pos2(r.left() + 11.0, r.center().y), vec2(10.0, 10.0)), "list.bullet", 10.0, if on { Color32::BLACK } else { text_dim() });
            ui.painter().galley(pos2(r.left() + 21.0, r.center().y - g.size().y / 2.0), g, if on { Color32::BLACK } else { text_dim() });
            if resp.on_hover_text(tr("Filter by date, camera, lens, orientation…")).clicked() {
                f.metadata_on = !f.metadata_on;
            }
            if f.is_active() {
                ui.add_space(6.0);
                if icon_button(ui, "xmark.circle.fill", "Clear filters", false, 11.0).clicked() {
                    f.clear();
                }
            }
        });
    });
    if f.metadata_on {
        let cols = Rect::from_min_max(pos2(rect.left(), row.bottom()), pos2(rect.right(), rect.bottom() - 1.0));
        metadata_columns(ui, app, &mut f, cols);
    }
    app.set_filter(f);
}

pub fn filter_bar_height(app: &AppState) -> f32 { if app.filter.metadata_on { 34.0 + 168.0 } else { 34.0 } }

fn value_label(field: MetaField, v: &str) -> String {
    if v.is_empty() {
        return tr("Unknown");
    }
    match field {
        MetaField::Date => {
            let parts: Vec<&str> = v.split('-').collect();
            match parts.len() {
                1 => parts[0].to_string(),
                2 => month_name(parts[1].parse().unwrap_or(1)),
                _ => format!("{} {}", parts[2].trim_start_matches('0'), month_name(parts[1].parse().unwrap_or(1))),
            }
        }
        MetaField::Orientation => tr(match v {
            "landscape" => "Horizontal",
            "portrait" => "Vertical",
            "square" => "Square",
            _ => "Unknown",
        }),
        MetaField::Label => tr(crate::app::label_name(v)),
        _ => v.to_string(),
    }
}

fn month_name(m: u32) -> String {
    const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    tr(M[(m.clamp(1, 12) - 1) as usize])
}

/// Four columns (Lightroom's metadata filter): pick a field for each, click values (⌘ / ⇧ adds),
/// each column counts what the columns on its left let through.
fn metadata_columns(ui: &mut Ui, app: &mut AppState, f: &mut LibraryFilter, rect: Rect) {
    let n = f.columns.len().max(1);
    let gap = 8.0;
    let w = (rect.width() - 20.0 - gap * (n as f32 - 1.0)) / n as f32;
    let counts = app.column_counts.clone();
    for ci in 0..n {
        let r = Rect::from_min_size(pos2(rect.left() + 10.0 + ci as f32 * (w + gap), rect.top() + 2.0), vec2(w, rect.height() - 10.0));
        ui.painter().rect_filled(r, CornerRadius::same(7), field());
        let head = Rect::from_min_size(r.min, vec2(w, 24.0));
        let col_field = f.columns[ci].field;
        ui.scope_builder(egui::UiBuilder::new().max_rect(head.shrink2(vec2(6.0, 2.0))), |ui| {
            ui.horizontal_centered(|ui| {
                let resp = ui.add(egui::Button::new(rich_job(&format!("{}  {}", tr(col_field.label()), icon_text("chevron.down")), semibold(11.0), text(), None)).frame(false));
                egui::Popup::menu(&resp).show(|ui| {
                    for m in MetaField::ALL {
                        if ui.selectable_label(col_field == m, tr(m.label())).clicked() {
                            f.columns[ci] = MetaColumn { field: m, selected: BTreeSet::new() };
                            ui.close();
                        }
                    }
                });
                if !f.columns[ci].selected.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(egui::RichText::new(tr("All")).font(regular(10.5)).color(accent_text())).frame(false)).clicked() {
                            f.columns[ci].selected.clear();
                        }
                    });
                }
            });
        });
        ui.painter().rect_filled(Rect::from_min_size(pos2(r.left(), head.bottom()), vec2(w, 1.0)), CornerRadius::ZERO, separator());
        let list = Rect::from_min_max(pos2(r.left() + 2.0, head.bottom() + 2.0), pos2(r.right() - 2.0, r.bottom() - 2.0));
        let values = counts.get(ci).cloned().unwrap_or_default();
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            egui::ScrollArea::vertical().id_salt(("metacol", ci)).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let field = f.columns[ci].field;
                let expanded_key = format!("datecol-{ci}");
                let mut open: BTreeSet<String> = ui.data(|d| d.get_temp(Id::new(&expanded_key))).unwrap_or_default();
                for (v, count) in &values {
                    // dates: years and months fold (a year shows its months, a month its days)
                    let depth = if field == MetaField::Date && !v.is_empty() {
                        match v.len() {
                            4 => 0,
                            7 => 1,
                            _ => 2,
                        }
                    } else {
                        0
                    };
                    if field == MetaField::Date && depth > 0 {
                        let parent = &v[..if depth == 1 { 4 } else { 7 }];
                        if !open.contains(parent) {
                            continue;
                        }
                    }
                    let sel = f.columns[ci].selected.contains(v);
                    let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                    if sel {
                        ui.painter().rect_filled(row, CornerRadius::same(4), row_selected());
                    } else if resp.hovered() {
                        ui.painter().rect_filled(row, CornerRadius::same(4), row_hover());
                    }
                    let mut x = row.left() + 6.0 + depth as f32 * 12.0;
                    if field == MetaField::Date && depth < 2 && !v.is_empty() {
                        let is_open = open.contains(v);
                        let ar = Rect::from_center_size(pos2(x + 5.0, row.center().y), vec2(12.0, 16.0));
                        let aresp = ui.interact(ar, Id::new(("datearrow", ci, v)), Sense::click());
                        paint_icon(ui, ar, if is_open { "chevron.down" } else { "chevron.right" }, 9.0, text_faint());
                        if aresp.clicked() {
                            if is_open {
                                open.remove(v);
                            } else {
                                open.insert(v.clone());
                            }
                        }
                        x += 14.0;
                    }
                    if field == MetaField::Label {
                        if let Some(c) = label_color(v) {
                            ui.painter().rect_filled(Rect::from_center_size(pos2(x + 5.0, row.center().y), vec2(9.0, 9.0)), CornerRadius::same(2), c);
                            x += 14.0;
                        }
                    }
                    let label = value_label(field, v);
                    let cg = ui.painter().layout_no_wrap(format!("{count}"), value_font(), text_faint());
                    let maxw = (row.right() - 8.0 - cg.size().x - 6.0 - x).max(10.0);
                    let job = rich_job(&label, regular(11.0), if sel { text() } else { text_dim() }, Some(maxw));
                    let g = ui.painter().layout_job(job);
                    ui.painter().galley(pos2(x, row.center().y - g.size().y / 2.0), g, text());
                    ui.painter().galley(pos2(row.right() - 8.0 - cg.size().x, row.center().y - cg.size().y / 2.0), cg, text_faint());
                    if resp.clicked() {
                        let m = ui.input(|i| i.modifiers);
                        let s = &mut f.columns[ci].selected;
                        if m.command || m.shift {
                            if sel {
                                s.remove(v);
                            } else {
                                s.insert(v.clone());
                            }
                        } else if sel && s.len() == 1 {
                            s.clear();
                        } else {
                            s.clear();
                            s.insert(v.clone());
                        }
                    }
                    if resp.double_clicked() && field == MetaField::Date && depth < 2 {
                        if open.contains(v) {
                            open.remove(v);
                        } else {
                            open.insert(v.clone());
                        }
                    }
                }
                if values.is_empty() {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(tr("No photos")).font(regular(11.0)).color(text_faint()));
                }
                ui.data_mut(|d| d.insert_temp(Id::new(&expanded_key), open));
            });
        });
    }
}

// MARK: - Grid

const PAD: f32 = 6.0;

pub fn grid(ui: &mut Ui, app: &mut AppState) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::ZERO, canvas_bg());
    if app.view().is_empty() {
        let msg = if app.docs.is_empty() { tr("No photos yet · Import a folder to start") } else { tr("No photos match the filters") };
        ui.painter().text(rect.center() - vec2(0.0, 16.0), Align2::CENTER_CENTER, msg, regular(14.0), text_dim());
        let br = Rect::from_center_size(rect.center() + vec2(0.0, 18.0), vec2(170.0, 30.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(br), |ui| {
            ui.centered_and_justified(|ui| {
                if app.docs.is_empty() {
                    if pill_button(ui, &format!("{}  {}", icon_text("photo.badge.plus"), tr("Import Photos…")), true).clicked() {
                        app.import_panel();
                    }
                } else if pill_button(ui, &tr("Clear filters"), false).clicked() {
                    let mut f = app.filter.clone();
                    f.clear();
                    app.set_filter(f);
                }
            });
        });
        return;
    }
    let cell_w = settings::get().grid_size as f32;
    let info = settings::get().grid_info;
    let avail = rect.width() - 2.0 * PAD;
    let cols = ((avail / cell_w).floor() as usize).max(1);
    let cw = avail / cols as f32;
    let ch = cw * if info { 0.9 } else { 0.78 };
    app.grid_cols = cols;
    let ids: Vec<Uuid> = app.view().to_vec();
    let rows = ids.len().div_ceil(cols);
    let total_h = rows as f32 * ch + 2.0 * PAD;
    // ⌘ + wheel zooms the thumbnails (around the pointer row)
    let zoom = ui.input(|i| if rect.contains(i.pointer.hover_pos().unwrap_or_default()) { i.zoom_delta() } else { 1.0 });
    if (zoom - 1.0).abs() > 1e-4 {
        let g = settings::get().grid_size;
        let n = (g * zoom as f64).clamp(crate::app::GRID_MIN, crate::app::GRID_MAX);
        settings::update(|s| s.grid_size = n);
        app.scroll_to_focus = true;
    }
    let mut sa = egui::ScrollArea::vertical().id_salt("gallery-grid").auto_shrink([false, false]);
    if app.scroll_to_focus {
        app.scroll_to_focus = false;
        if let Some(pos) = app.focus.and_then(|f| ids.iter().position(|x| *x == f)) {
            let row = pos / cols;
            let y = PAD + row as f32 * ch;
            // only when it is off screen (offset of the last frame)
            let off: f32 = ui.data(|d| d.get_temp(Id::new("gallery-grid-off"))).unwrap_or(0.0);
            if y < off || y + ch > off + rect.height() {
                sa = sa.vertical_scroll_offset((y - (rect.height() - ch) / 2.0).max(0.0));
            }
        }
    }
    let mut clicked: Option<(Uuid, egui::Modifiers)> = None;
    let mut double: Option<Uuid> = None;
    let mut visible: Vec<Uuid> = vec![];
    let focus = app.focus;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        let out = sa.show_viewport(ui, |ui, vp| {
            ui.set_height(total_h);
            ui.set_width(rect.width());
            let origin = ui.min_rect().min;
            let first = ((vp.min.y - PAD) / ch).floor().max(0.0) as usize;
            let last = (((vp.max.y - PAD) / ch).ceil() as usize + 1).min(rows);
            // one row of look-ahead so thumbnails are ready before they scroll in
            let ahead_from = last.min(rows);
            let ahead_to = (last + 2).min(rows);
            for r in first..last {
                for c in 0..cols {
                    let i = r * cols + c;
                    let Some(&id) = ids.get(i) else { break };
                    let cell = Rect::from_min_size(origin + vec2(PAD + c as f32 * cw, PAD + r as f32 * ch), vec2(cw, ch));
                    visible.push(id);
                    let resp = ui.interact(cell, Id::new(("cell", id)), Sense::click_and_drag());
                    draw_cell(ui, app, id, cell, i + 1, info, focus == Some(id), &resp);
                    if resp.clicked() {
                        clicked = Some((id, ui.input(|i| i.modifiers)));
                    }
                    if resp.double_clicked() {
                        double = Some(id);
                    }
                    // drag photos onto a collection
                    if resp.drag_started() {
                        let sel: Vec<Uuid> = if app.strip_selection.contains(&id) { ids.iter().filter(|x| app.strip_selection.contains(x)).copied().collect() } else { vec![id] };
                        resp.dnd_set_drag_payload(sel);
                    }
                    if resp.dragged() {
                        let n = egui::DragAndDrop::payload::<Vec<Uuid>>(ui.ctx()).map(|p| p.len()).unwrap_or(1);
                        if let Some(pp) = ui.ctx().pointer_hover_pos() {
                            egui::Area::new(Id::new("drag-photos")).order(egui::Order::Tooltip).fixed_pos(pp + vec2(14.0, 10.0)).show(ui.ctx(), |ui| {
                                egui::Frame::popup(ui.style()).show(ui, |ui| {
                                    ui.label(trf("%d photos · drop on a collection", &[&n]));
                                });
                            });
                        }
                    }
                    cell_menu(ui, app, id, &resp);
                }
            }
            for r in ahead_from..ahead_to {
                for c in 0..cols {
                    if let Some(&id) = ids.get(r * cols + c) {
                        app.want_thumb(id);
                    }
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(Id::new("gallery-grid-off"), out.state.clamped_offset().y));
    });
    app.prioritize_import(&visible);
    if let Some((id, m)) = clicked {
        app.strip_click(id, m);
    }
    if let Some(id) = double {
        app.set_focus(id, true);
        app.show_loupe();
    }
    grid_keys(ui, app, cols);
}

fn grid_keys(ui: &mut Ui, app: &mut AppState, cols: usize) {
    if ui.ctx().egui_wants_keyboard_input() || egui::Popup::is_any_open(ui.ctx()) || app.dialog.is_some() {
        return;
    }
    let (up, down, enter) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter)));
    let shift = ui.input(|i| i.modifiers.shift);
    for (go, d) in [(up, -(cols as i64)), (down, cols as i64)] {
        if go {
            if let Some(id) = app.step_from(app.focus, d) {
                if shift {
                    app.strip_selection.insert(id);
                    app.focus = Some(id);
                    app.scroll_to_focus = true;
                } else {
                    app.set_focus(id, true);
                }
            }
        }
    }
    if enter {
        app.show_loupe();
    }
}

fn draw_cell(ui: &mut Ui, app: &mut AppState, id: Uuid, cell: Rect, index: usize, info: bool, focused: bool, resp: &egui::Response) {
    app.want_thumb(id);
    let Some(d) = app.slot(id) else { return };
    let selected = app.strip_selection.contains(&id);
    let hover = resp.hovered();
    let p = ui.painter();
    let inner = cell.shrink(3.0);
    // cell background (tinted by the color label, like Lightroom)
    let label_c = label_color(&d.state.label);
    let mut bg = if selected { field_strong() } else { panel_bg2() };
    if let Some(c) = label_c {
        bg = blend(bg, c, if selected { 0.32 } else { 0.22 });
    }
    p.rect_filled(inner, CornerRadius::same(6), bg);
    let info_h = if info { (inner.height() * 0.15).clamp(18.0, 30.0) } else { 0.0 };
    let pic_area = Rect::from_min_max(inner.min + vec2(8.0, 8.0), pos2(inner.right() - 8.0, inner.bottom() - 8.0 - info_h));
    let dim = d.state.reject;
    match &d.thumb {
        Some(t) => {
            let ts = t.size_vec2();
            let s = (pic_area.width() / ts.x).min(pic_area.height() / ts.y);
            let ir = Rect::from_center_size(pic_area.center(), ts * s);
            p.image(t.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if dim { with_alpha(Color32::WHITE, 0.35) } else { Color32::WHITE });
            p.rect_stroke(ir, CornerRadius::ZERO, Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Outside);
        }
        None => {
            // placeholder in the photo's shape
            let (w, h) = (d.meta.width.max(3) as f32, d.meta.height.max(2) as f32);
            let s = (pic_area.width() / w).min(pic_area.height() / h);
            let ir = Rect::from_center_size(pic_area.center(), vec2(w, h) * s);
            p.rect_filled(ir, CornerRadius::same(2), field());
            if d.failed {
                p.text(ir.center(), Align2::CENTER_CENTER, tr("Unreadable"), regular(10.0), text_faint());
            }
        }
    }
    // index (top left) like the Lightroom grid
    let ig = p.layout_no_wrap(format!("{index}"), value_font(), with_alpha(text_faint(), 0.8));
    p.galley(inner.min + vec2(6.0, 4.0), ig, text_faint());
    // flag (top right)
    let fr = Rect::from_center_size(pos2(inner.right() - 11.0, inner.top() + 11.0), vec2(9.0, 10.0));
    if d.state.flag {
        paint_flag(ui, fr, Color32::WHITE, true);
    } else if d.state.reject {
        paint_flag(ui, fr, Color32::from_rgb(235, 80, 70), true);
        p.line_segment([fr.left_bottom() + vec2(-1.0, 1.0), fr.right_top() + vec2(1.0, -1.0)], Stroke::new(1.6, Color32::from_rgb(235, 80, 70)));
    }
    // badges (bottom right of the picture area): missing, edited, virtual copy
    let mut bx = inner.right() - 12.0;
    let by = inner.bottom() - info_h - 12.0;
    let badge = |ui: &Ui, x: f32, sym: &str, c: Color32| {
        let br = Rect::from_center_size(pos2(x, by), vec2(18.0, 18.0));
        ui.painter().circle_filled(br.center(), 9.0, Color32::from_black_alpha(150));
        paint_icon(ui, br, sym, 10.0, c);
    };
    if d.missing {
        badge(ui, bx, "questionmark", Color32::from_rgb(255, 120, 90));
        bx -= 20.0;
    }
    if d.state.is_edited() {
        badge(ui, bx, "slider.horizontal.3", ACCENT);
        bx -= 20.0;
    }
    if d.master.is_some() {
        badge(ui, bx, "doc.on.doc", Color32::WHITE);
    }
    // info strip: stars + name / settings
    let p = ui.painter();
    if info {
        let ir = Rect::from_min_max(pos2(inner.left() + 8.0, inner.bottom() - info_h - 4.0), pos2(inner.right() - 8.0, inner.bottom() - 2.0));
        let stars = if d.state.rating > 0 { "\u{2605}".repeat(d.state.rating as usize) } else { String::new() };
        let sg = p.layout_no_wrap(stars, regular(10.5), ACCENT);
        let sw = sg.size().x;
        p.galley(pos2(ir.left(), ir.center().y - sg.size().y / 2.0), sg, ACCENT);
        let text_s = if hover || cell.width() > 200.0 {
            let m = &d.meta;
            let exp = [m.shutter_text(), m.aperture_text(), m.iso_text()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ");
            if hover || exp.is_empty() { d.display_name() } else { format!("{}   {exp}", d.display_name()) }
        } else {
            d.display_name()
        };
        let maxw = (ir.width() - sw - 8.0).max(10.0);
        let mut job = egui::text::LayoutJob::simple_singleline(text_s, regular(10.0), text_dim());
        job.wrap = egui::text::TextWrapping::truncate_at_width(maxw);
        let g = p.layout_job(job);
        p.galley(pos2(ir.right() - g.size().x, ir.center().y - g.size().y / 2.0), g, text_dim());
    } else if d.state.rating > 0 {
        let stars = "\u{2605}".repeat(d.state.rating as usize);
        let g = p.layout_no_wrap(stars, regular(10.0), ACCENT);
        let sr = Rect::from_min_size(pos2(inner.left() + 6.0, inner.bottom() - g.size().y - 6.0), g.size() + vec2(8.0, 2.0));
        p.rect_filled(sr, CornerRadius::same(255), Color32::from_black_alpha(150));
        p.galley(sr.min + vec2(4.0, 1.0), g, ACCENT);
    }
    // outline
    let (c, w) = if focused && selected {
        (ACCENT, 2.0)
    } else if selected {
        (with_alpha(ACCENT, 0.55), 1.5)
    } else if hover {
        (text_faint(), 1.0)
    } else {
        (Color32::TRANSPARENT, 0.0)
    };
    if w > 0.0 {
        p.rect_stroke(inner, CornerRadius::same(6), Stroke::new(w, c), StrokeKind::Inside);
    }
    let name = d.display_name();
    let path = d.file_path.clone();
    if hover && !resp.dragged() {
        let help = match &path {
            Some(p) => format!("{name}\n{}", p.display()),
            None => name,
        };
        resp.clone().on_hover_text_at_pointer(help);
    }
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Right-click on a photo (grid, loupe, filmstrip).
pub fn cell_menu(_ui: &mut Ui, app: &mut AppState, id: Uuid, resp: &egui::Response) {
    resp.context_menu(|ui| {
        if !app.strip_selection.contains(&id) {
            app.strip_selection = [id].into_iter().collect();
            app.focus = Some(id);
        }
        let targets: HashSet<Uuid> = app.strip_selection.clone();
        let n = targets.len();
        ui.set_min_width(230.0);
        let ctx = ui.ctx().clone();
        if ui.button(tr("Open in the Lab")).clicked() {
            app.focus = Some(id);
            app.show_lab();
            ui.close();
        }
        ui.separator();
        ui.menu_button(tr("Flag"), |ui| {
            for (a, l) in [(Action::FlagPick, "Flag Photo"), (Action::FlagReject, "Reject Photo"), (Action::Unflag, "Remove Flag")] {
                if ui.add(egui::Button::new(tr(l)).shortcut_text(crate::shortcuts::display(a))).clicked() {
                    app.perform(a, &ctx);
                    ui.close();
                }
            }
        });
        ui.menu_button(tr("Rating"), |ui| {
            for (a, l) in [(Action::Rate0, "Clear Stars"), (Action::Rate1, "1 Star"), (Action::Rate2, "2 Stars"), (Action::Rate3, "3 Stars"), (Action::Rate4, "4 Stars"), (Action::Rate5, "5 Stars")] {
                if ui.add(egui::Button::new(tr(l)).shortcut_text(crate::shortcuts::display(a))).clicked() {
                    app.perform(a, &ctx);
                    ui.close();
                }
            }
        });
        ui.menu_button(tr("Color Label"), |ui| {
            for (a, l) in [(Action::LabelRed, "red"), (Action::LabelYellow, "yellow"), (Action::LabelGreen, "green"), (Action::LabelBlue, "blue"), (Action::LabelPurple, "purple")] {
                if ui.add(egui::Button::new(tr(crate::app::label_name(l))).shortcut_text(crate::shortcuts::display(a))).clicked() {
                    app.perform(a, &ctx);
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui.add(egui::Button::new(if n > 1 { trf("Create %d Virtual Copies", &[&n]) } else { tr("Create Virtual Copy") }).shortcut_text(crate::shortcuts::display(Action::VirtualCopy))).clicked() {
            app.create_virtual_copies();
            ui.close();
        }
        if let Some(d) = app.slot(id) {
            if d.master.is_some() && ui.button(tr("Rename Virtual Copy…")).clicked() {
                let cur = d.copy_name.clone();
                app.dialog = Some(crate::app::Dialog::Prompt { title: tr("Rename Virtual Copy"), label: tr("Name"), text: cur, kind: crate::app::PromptKind::RenameCopy(id) });
                ui.close();
            }
        }
        // collections
        let colls: Vec<(Uuid, String)> = app.collections.iter().filter(|c| !c.is_set).map(|c| (c.id, c.name.clone())).collect();
        ui.menu_button(tr("Add to Collection"), |ui| {
            if colls.is_empty() {
                ui.label(egui::RichText::new(tr("No collections yet")).color(text_faint()));
            }
            for (cid, name) in &colls {
                if ui.button(name).clicked() {
                    let ids: Vec<Uuid> = app.view().iter().filter(|x| targets.contains(x)).copied().collect();
                    app.add_to_collection(*cid, &ids);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button(tr("New Collection…")).clicked() {
                app.new_collection_prompt(None, false);
                ui.close();
            }
        });
        if let SourceSel::Collection(c) = app.source_sel.clone() {
            if ui.button(trf("Remove %d from This Collection", &[&n])).clicked() {
                app.remove_from_collection(c, &targets);
                ui.close();
            }
        }
        ui.separator();
        if ui.add_enabled(app.has_copied_settings(), egui::Button::new(tr("Paste Settings")).shortcut_text(crate::shortcuts::display(Action::PasteSettings))).clicked() {
            app.paste_settings(&targets);
            ui.close();
        }
        if ui.button(if n > 1 { trf("Reset %d images", &[&n]) } else { tr("Reset Settings") }).clicked() {
            app.reset_settings(&targets);
            ui.close();
        }
        ui.separator();
        if let Some(d) = app.slot(id) {
            let missing = d.missing;
            if let Some(p) = d.file_path.clone() {
                let label = if crate::shortcuts::IS_MAC { tr("Show in Finder") } else { tr("Show in Explorer") };
                if !missing && ui.add(egui::Button::new(label).shortcut_text(crate::shortcuts::display(Action::ShowInExplorer))).clicked() {
                    super::filmstrip::reveal(&p);
                    ui.close();
                }
            }
            if missing && ui.button(tr("Locate Photo…")).clicked() {
                app.locate_photo(id);
                ui.close();
            }
        }
        ui.separator();
        let label = if n > 1 { trf("Remove %d Photos from Album…", &[&n]) } else { tr("Remove from Album…") };
        if ui.button(egui::RichText::new(label).color(Color32::from_rgb(235, 80, 70))).clicked() {
            app.request_close(targets.clone());
            ui.close();
        }
    });
}

// MARK: - Loupe

pub fn loupe(ui: &mut Ui, app: &mut AppState) {
    let rect = ui.available_rect_before_wrap();
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, canvas_bg());
    let Some(id) = app.focus.or(app.view().first().copied()) else {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, tr("No photo"), regular(14.0), text_dim());
        return;
    };
    app.focus = Some(id);
    app.want_big(id);
    app.want_thumb(id);
    // neighbours decode ahead so ← → is instant
    let next: Vec<Uuid> = [1i64, -1, 2].iter().filter_map(|d| app.step_from(Some(id), *d)).collect();
    for n in &next {
        app.want_big(*n);
    }
    let mut order = vec![id];
    order.extend(next.iter().copied());
    app.loupe_prefetch(&order);
    let Some(d) = app.slot(id) else { return };
    let (mw, mh) = (d.meta.width.max(1) as f32, d.meta.height.max(1) as f32);
    let thumb = d.thumb.as_ref().map(|t| (t.id(), t.size_vec2()));
    let edited = d.state.is_edited();
    let missing = d.missing;
    let name = d.display_name();
    let meta = d.meta.clone();
    let st = d.state.clone();
    let full = app.loupe_full.as_ref().filter(|f| f.0 == id).map(|f| (f.1.id(), f.1.size_vec2()));
    let big = app.big_texture(id).map(|t| (t.id(), t.size_vec2()));
    let pic = if app.loupe_zoom { full.or(big).or(thumb) } else { big.or(thumb) };
    let area = rect.shrink(18.0);
    let aspect = pic.map(|p| p.1.x / p.1.y.max(1.0)).unwrap_or(mw / mh);
    let fit = (area.width() / aspect).min(area.height());
    let fit_size = vec2(fit * aspect, fit);
    let ppp = ui.ctx().pixels_per_point();
    // 100 %: one image pixel per screen pixel of the full-size picture
    let full_w = full.map(|f| f.1.x).unwrap_or(mw.max(fit_size.x)) / ppp;
    let zoom_size = vec2(full_w, full_w / aspect);
    if resp.clicked() {
        if app.loupe_zoom {
            app.loupe_zoom = false;
        } else if let Some(pp) = resp.interact_pointer_pos() {
            let ir = Rect::from_center_size(rect.center(), fit_size);
            let a = ((pp - ir.min) / ir.size()).clamp(vec2(0.0, 0.0), vec2(1.0, 1.0));
            app.loupe_anchor = a;
            app.loupe_pan = egui::Vec2::ZERO;
            app.loupe_zoom = true;
        }
    }
    if app.loupe_zoom {
        app.want_full(id);
        if resp.dragged() {
            app.loupe_pan += resp.drag_delta();
        }
    }
    let img_rect = if app.loupe_zoom && zoom_size.x > fit_size.x {
        // keep the clicked point under the pointer, then pan
        let a = app.loupe_anchor;
        let base = rect.center() - vec2(zoom_size.x * a.x, zoom_size.y * a.y) + (vec2(a.x, a.y) - vec2(0.5, 0.5)) * fit_size;
        let mut r = Rect::from_min_size(base + app.loupe_pan, zoom_size);
        // clamp so the picture never leaves the view
        let dx = if r.width() > rect.width() { (rect.left() - r.left()).max(0.0) + (rect.right() - r.right()).min(0.0) } else { rect.center().x - r.center().x };
        let dy = if r.height() > rect.height() { (rect.top() - r.top()).max(0.0) + (rect.bottom() - r.bottom()).min(0.0) } else { rect.center().y - r.center().y };
        r = r.translate(vec2(dx, dy));
        app.loupe_pan += vec2(dx, dy);
        r
    } else {
        Rect::from_center_size(rect.center(), fit_size)
    };
    let p = ui.painter().with_clip_rect(rect);
    match pic {
        Some((tex, _)) => {
            p.image(tex, img_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.rect_filled(img_rect, CornerRadius::ZERO, field());
            ui.put(Rect::from_center_size(img_rect.center(), vec2(20.0, 20.0)), egui::Spinner::new());
        }
    }
    if app.loupe_zoom && full.is_none() && !edited {
        ui.put(Rect::from_center_size(pos2(rect.right() - 24.0, rect.top() + 24.0), vec2(16.0, 16.0)), egui::Spinner::new().size(14.0));
    }
    ui.ctx().set_cursor_icon(if app.loupe_zoom { if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::ZoomOut } } else { egui::CursorIcon::ZoomIn });
    // overlay: name, settings and marks (Lightroom's loupe info)
    let m = &meta;
    let mut lines = vec![name];
    let exp = [m.shutter_text(), m.aperture_text(), m.iso_text(), m.focal_text()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("   ");
    if !exp.is_empty() {
        lines.push(exp);
    }
    let txt = lines.join("\n");
    let g = ui.painter().layout(txt, regular(11.5), Color32::WHITE, 600.0);
    let br = Rect::from_min_size(rect.min + vec2(14.0, 12.0), g.size() + vec2(16.0, 10.0));
    ui.painter().rect_filled(br, CornerRadius::same(7), Color32::from_black_alpha(140));
    ui.painter().galley(br.min + vec2(8.0, 5.0), g, Color32::WHITE);
    let marks = {
        let mut s = String::new();
        if st.flag {
            s += &tr("Flagged");
        } else if st.reject {
            s += &tr("Rejected");
        }
        if st.rating > 0 {
            if !s.is_empty() {
                s += "  ·  ";
            }
            s += &"\u{2605}".repeat(st.rating as usize);
        }
        if !st.label.is_empty() {
            if !s.is_empty() {
                s += "  ·  ";
            }
            s += &tr(crate::app::label_name(&st.label));
        }
        s
    };
    if !marks.is_empty() {
        let g = ui.painter().layout_no_wrap(marks, regular(11.5), ACCENT);
        let mr = Rect::from_min_size(pos2(br.left(), br.bottom() + 6.0), g.size() + vec2(16.0, 10.0));
        ui.painter().rect_filled(mr, CornerRadius::same(7), Color32::from_black_alpha(140));
        ui.painter().galley(mr.min + vec2(8.0, 5.0), g, ACCENT);
    }
    if missing {
        let g = ui.painter().layout_no_wrap(tr("The original file is missing"), semibold(12.0), Color32::WHITE);
        let mr = Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 30.0), g.size() + vec2(20.0, 12.0));
        ui.painter().rect_filled(mr, CornerRadius::same(7), Color32::from_rgb(170, 60, 50));
        ui.painter().galley(mr.center() - g.size() / 2.0, g, Color32::WHITE);
    }
    cell_menu(ui, app, id, &resp);
    // keys: Esc / G back to the grid, Space toggles zoom
    if !ui.ctx().egui_wants_keyboard_input() && app.dialog.is_none() && !egui::Popup::is_any_open(ui.ctx()) {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.loupe_zoom = false;
            app.show_grid();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Space)) {
            app.loupe_zoom = !app.loupe_zoom;
            app.loupe_anchor = vec2(0.5, 0.5);
            app.loupe_pan = egui::Vec2::ZERO;
        }
    }
    if app.focus != Some(id) {
        app.loupe_zoom = false;
    }
}

// MARK: - Left panel: album, folders, collections

pub fn left_panel(ui: &mut Ui, app: &mut AppState) {
    let full = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full, CornerRadius::ZERO, panel_bg());
    // pinned to the bottom: the yellow Import button, then the app name and version
    const IMPORT_H: f32 = 28.0 + 2.0 * 10.0;
    let bar = Rect::from_min_max(pos2(full.left(), full.bottom() - VERSION_BAR_H), full.max);
    let foot = Rect::from_min_max(pos2(full.left(), bar.top() - IMPORT_H), pos2(full.right(), bar.top()));
    let top = Rect::from_min_max(full.min, pos2(full.right(), foot.top()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
        ui.set_clip_rect(top);
        egui::ScrollArea::vertical().id_salt("gallery-left").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            album_card(ui, app);
            ui.add_space(2.0);
            folders(ui, app);
            ui.add_space(2.0);
            collections(ui, app);
            ui.add_space(10.0);
        });
    });
    ui.painter().rect_filled(Rect::from_min_size(foot.min, vec2(foot.width(), 1.0)), CornerRadius::ZERO, separator());
    let br = foot.shrink2(vec2(10.0, 10.0));
    let resp = ui.interact(br, Id::new("gallery-import"), Sense::click());
    let bg = if resp.is_pointer_button_down_on() { with_alpha(ACCENT, 0.75) } else if resp.hovered() { with_alpha(ACCENT, 0.92) } else { ACCENT };
    ui.painter().rect_filled(br, CornerRadius::same(7), bg);
    let g = ui.painter().layout_job(rich_job(&format!("{}  {}", icon_text("photo.badge.plus"), tr("Import Photos")), semibold(12.0), Color32::BLACK, None));
    ui.painter().galley(br.center() - g.size() / 2.0, g, Color32::BLACK);
    if resp.on_hover_text(action_hint("Import a folder (with its subfolders) into the album", Action::Import)).clicked() {
        app.import_panel();
    }
    version_bar(ui, bar);
}

/// The album: name, counts, All Photographs and the missing photos line.
fn album_card(ui: &mut Ui, app: &mut AppState) {
    section_card(ui, |ui| {
        let w = ui.available_width();
        let name = app.album_name().unwrap_or_default();
        let (head, hresp) = ui.allocate_exact_size(vec2(w, 50.0), Sense::click());
        let ir = Rect::from_center_size(pos2(head.left() + 24.0, head.center().y), vec2(30.0, 30.0));
        ui.painter().rect_filled(ir, CornerRadius::same(8), with_alpha(ACCENT, 0.16));
        paint_icon(ui, ir, "photo.stack", 15.0, accent_text());
        let g = ui.painter().layout_job(rich_job(&name, semibold(13.0), text(), Some(w - 60.0)));
        ui.painter().galley(pos2(head.left() + 48.0, head.top() + 9.0), g, text());
        let total = app.docs.iter().filter(|d| d.master.is_none()).count();
        let copies = app.docs.len() - total;
        let photos = if total == 1 { tr("1 photo") } else { trf("%d photos", &[&total]) };
        let sub = match copies {
            0 => photos,
            1 => format!("{photos} · {}", tr("1 virtual copy")),
            n => format!("{photos} · {}", trf("%d virtual copies", &[&n])),
        };
        ui.painter().text(pos2(head.left() + 48.0, head.bottom() - 13.0), Align2::LEFT_CENTER, sub, regular(10.5), text_dim());
        let path = app.album.as_ref().map(|a| a.path.clone());
        let hresp = hresp.on_hover_text(path.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
        hresp.context_menu(|ui| {
            if let Some(p) = &path {
                let label = if crate::shortcuts::IS_MAC { tr("Show in Finder") } else { tr("Show in Explorer") };
                if ui.button(label).clicked() {
                    super::filmstrip::reveal(p);
                    ui.close();
                }
            }
        });
        ui.add_space(2.0);
        let all_sel = app.source_sel == SourceSel::All;
        if source_row(ui, "photo", &tr("All Photographs"), app.docs.len(), all_sel, 0.0, false).clicked() {
            app.set_source(SourceSel::All);
        }
        let missing = app.missing_count();
        if missing > 0 {
            let (r, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
            ui.painter().text(pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, format!("?  {}", missing_text(missing)), regular(10.5), MISSING);
        }
        ui.add_space(6.0);
    });
}

fn missing_text(n: usize) -> String { if n == 1 { tr("1 photo missing") } else { trf("%d photos missing", &[&n]) } }

const MISSING: Color32 = Color32::from_rgb(255, 120, 90);

/// A collapsible card (Gallery panels): header with chevron, title and optional buttons on the
/// right; the open / closed state is remembered in the settings.
fn card(ui: &mut Ui, key: &str, title: &str, extra: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui)) {
    section_card(ui, |ui| {
        let collapsed = settings::get().collapsed.iter().any(|c| c == key);
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
        paint_icon(ui, Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(10.0, 10.0)), if collapsed { "chevron.right" } else { "chevron.down" }, 9.0, text_faint());
        ui.painter().text(pos2(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, spaced_upper(title), section_font(), text_dim());
        let er = Rect::from_min_max(pos2(r.right() - 70.0, r.top()), pos2(r.right() - 6.0, r.bottom()));
        // a child ui that does not move the layout cursor (the body starts under the header)
        let mut eui = ui.new_child(egui::UiBuilder::new().max_rect(er).layout(egui::Layout::right_to_left(egui::Align::Center)));
        extra(&mut eui);
        if resp.clicked() {
            let k = key.to_string();
            settings::update(|s| {
                if collapsed {
                    s.collapsed.retain(|c| *c != k);
                } else {
                    s.collapsed.push(k);
                }
            });
        }
        if !collapsed {
            egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 8 }).show(ui, |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 0.0;
                body(ui);
            });
        }
    });
}

fn source_row(ui: &mut Ui, sym: &str, name: &str, count: usize, sel: bool, indent: f32, warn: bool) -> egui::Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    let row = Rect::from_min_max(pos2(r.left() + 6.0, r.top() + 1.0), pos2(r.right() - 6.0, r.bottom() - 1.0));
    if sel {
        ui.painter().rect_filled(row, CornerRadius::same(6), row_selected());
    } else if resp.hovered() {
        ui.painter().rect_filled(row, CornerRadius::same(6), row_hover());
    }
    let x = row.left() + 8.0 + indent;
    paint_icon(ui, Rect::from_center_size(pos2(x + 7.0, r.center().y), vec2(14.0, 14.0)), sym, 12.0, if warn { MISSING } else if sel { accent_text() } else { text_dim() });
    let cg = ui.painter().layout_no_wrap(format!("{count}"), value_font(), text_faint());
    let maxw = (row.right() - 10.0 - cg.size().x - 8.0 - (x + 22.0)).max(10.0);
    let g = ui.painter().layout_job(rich_job(name, regular(11.5), if sel { text() } else if warn { MISSING } else { text_dim() }, Some(maxw)));
    ui.painter().galley(pos2(x + 22.0, r.center().y - g.size().y / 2.0), g, text());
    ui.painter().galley(pos2(row.right() - 10.0 - cg.size().x, r.center().y - cg.size().y / 2.0), cg, text_faint());
    resp
}

/// Folders (1.0.1): the job folder as a header (its name, and the folder it sits in as a subtitle),
/// the folders with photos under it as a tree with guide lines, counts on the right, and missing
/// folders in red with a "Locate…" button on the same row.
fn folders(ui: &mut Ui, app: &mut AppState) {
    let list = app.folder_counts.clone();
    card(ui, "folders", &tr("Folders"), |_| {}, |ui| {
        if list.is_empty() {
            hint(ui, &tr("Imported folders show here"));
            return;
        }
        // common root of every folder
        let mut root: PathBuf = list[0].0.clone();
        for (p, ..) in &list {
            while !p.starts_with(&root) {
                if !root.pop() {
                    break;
                }
            }
        }
        let total: usize = list.iter().map(|x| x.1).sum();
        let missing_total: usize = list.iter().map(|x| x.2).sum();
        let root_name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| root.display().to_string());
        let parent = root.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| root.parent().map(|p| p.display().to_string()).unwrap_or_default());
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 42.0), Sense::click());
        let row = r.shrink2(vec2(6.0, 1.0));
        let sel = app.source_sel == SourceSel::Folder(root.clone());
        if sel {
            ui.painter().rect_filled(row, CornerRadius::same(7), row_selected());
        } else if resp.hovered() {
            ui.painter().rect_filled(row, CornerRadius::same(7), row_hover());
        }
        let warn_root = list.len() == 1 && missing_total > 0;
        paint_icon(ui, Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), vec2(16.0, 16.0)), if warn_root { "questionmark" } else { "folder.fill" }, 14.0, if warn_root { MISSING } else { accent_text() });
        let cg = ui.painter().layout_no_wrap(format!("{total}"), value_font(), text_faint());
        let tw = row.width() - 44.0 - cg.size().x - 10.0;
        let g = ui.painter().layout_job(rich_job(&root_name, medium(12.0), if warn_root { MISSING } else { text() }, Some(tw)));
        ui.painter().galley(pos2(row.left() + 32.0, row.top() + 5.0), g, text());
        let g = ui.painter().layout_job(rich_job(&parent, regular(10.0), text_faint(), Some(tw)));
        ui.painter().galley(pos2(row.left() + 32.0, row.bottom() - 17.0), g, text_faint());
        ui.painter().galley(pos2(row.right() - 10.0 - cg.size().x, row.top() + 8.0), cg, text_faint());
        let resp = resp.on_hover_text(root.display().to_string());
        if resp.clicked() {
            app.set_source(SourceSel::Folder(root.clone()));
        }
        folder_menu(app, &resp, &root, warn_root);
        if warn_root {
            locate_row(ui, app, &root, list[0].2, 32.0);
        }
        // folders under the root
        let rows: Vec<(PathBuf, usize, usize, String)> = list
            .iter()
            .filter(|(p, ..)| *p != root)
            .map(|(p, n, m)| {
                let rel = p.strip_prefix(&root).map(|r| r.to_path_buf()).unwrap_or_default();
                (p.clone(), *n, *m, rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join(" › "))
            })
            .collect();
        // the root's own photos when it also has subfolders
        let own = list.iter().find(|(p, ..)| *p == root && list.len() > 1).cloned();
        let n = rows.len() + own.is_some() as usize;
        let mut i = 0;
        let start_y = ui.cursor().top();
        let mut last_mid = start_y;
        if let Some((p, count, missing)) = own {
            let resp = tree_row(ui, app, &p, &tr("(photos in this folder)"), count, missing);
            last_mid = resp.rect.center().y;
            i += 1;
        }
        for (p, count, missing, label) in rows {
            let resp = tree_row(ui, app, &p, &label, count, missing);
            last_mid = resp.rect.center().y;
            i += 1;
        }
        // guide line of the tree
        if n > 0 {
            let x = r.left() + 22.0;
            ui.painter().line_segment([pos2(x, start_y - 2.0), pos2(x, last_mid)], Stroke::new(1.0, separator()));
        }
        let _ = i;
    });
}

fn tree_row(ui: &mut Ui, app: &mut AppState, p: &PathBuf, label: &str, count: usize, missing: usize) -> egui::Response {
    let warn = missing > 0;
    let sel = app.source_sel == SourceSel::Folder(p.clone());
    let resp = source_row(ui, if warn { "questionmark" } else { "folder" }, label, count, sel, 22.0, warn);
    let x = resp.rect.left() + 22.0;
    ui.painter().line_segment([pos2(x, resp.rect.center().y), pos2(x + 10.0, resp.rect.center().y)], Stroke::new(1.0, separator()));
    let resp = resp.on_hover_text(if warn { format!("{}\n{}", p.display(), missing_text(missing)) } else { p.display().to_string() });
    if resp.clicked() {
        app.set_source(SourceSel::Folder(p.clone()));
    }
    folder_menu(app, &resp, p, warn);
    if warn {
        locate_row(ui, app, p, missing, 50.0);
    }
    resp
}

fn folder_menu(app: &mut AppState, resp: &egui::Response, p: &PathBuf, warn: bool) {
    resp.context_menu(|ui| {
        if ui.button(tr("Locate Folder…")).clicked() {
            app.locate_folder(p.clone());
            ui.close();
        }
        if !warn {
            let label = if crate::shortcuts::IS_MAC { tr("Show in Finder") } else { tr("Show in Explorer") };
            if ui.button(label).clicked() {
                let _ = open::that(p);
                ui.close();
            }
            if ui.button(tr("Import New Photos from This Folder")).clicked() {
                app.import_paths(vec![p.clone()]);
                ui.close();
            }
        }
    });
}

/// Red line under a missing folder: how many are missing and the Locate button.
fn locate_row(ui: &mut Ui, app: &mut AppState, p: &std::path::Path, missing: usize, indent: f32) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    ui.painter().text(pos2(r.left() + indent, r.center().y), Align2::LEFT_CENTER, missing_text(missing), regular(10.5), MISSING);
    let g = ui.painter().layout_no_wrap(tr("Locate Folder…"), semibold(10.5), Color32::BLACK);
    let br = Rect::from_min_size(pos2(r.right() - 10.0 - g.size().x - 16.0, r.top() + 4.0), vec2(g.size().x + 16.0, 20.0));
    let bresp = ui.interact(br, Id::new(("locate", p)), Sense::click());
    ui.painter().rect_filled(br, CornerRadius::same(6), if bresp.hovered() { ACCENT } else { with_alpha(ACCENT, 0.85) });
    ui.painter().galley(br.center() - g.size() / 2.0, g, Color32::BLACK);
    if bresp.on_hover_text(tr("Where is this folder now?")).clicked() {
        app.locate_folder(p.to_path_buf());
    }
}

/// Grey hint text that wraps inside the card.
fn hint(ui: &mut Ui, s: &str) {
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        ui.add(egui::Label::new(egui::RichText::new(s).font(regular(11.0)).color(text_faint())).wrap());
    });
    ui.add_space(4.0);
}

fn collections(ui: &mut Ui, app: &mut AppState) {
    let mut add: Option<(Option<Uuid>, bool)> = None;
    let mut body = false;
    card(
        ui,
        "collections",
        &tr("Collections"),
        |ui| {
            let r = icon_button(ui, "plus", "New collection or set", false, 11.0);
            egui::Popup::menu(&r).show(|ui| {
                if ui.add(egui::Button::new(tr("New Collection…")).shortcut_text(crate::shortcuts::display(Action::NewCollection))).clicked() {
                    add = Some((None, false));
                    ui.close();
                }
                if ui.button(tr("New Collection Set…")).clicked() {
                    add = Some((None, true));
                    ui.close();
                }
            });
        },
        |ui| {
            body = true;
            if app.collections.is_empty() {
                hint(ui, &tr("Group photos for a job: + to create, drag photos onto one"));
                return;
            }
            collection_level(ui, app, None, 0);
        },
    );
    if let Some((p, s)) = add {
        app.new_collection_prompt(p, s);
    }
    let _ = body;
}

fn collection_level(ui: &mut Ui, app: &mut AppState, parent: Option<Uuid>, depth: usize) {
    let mut items: Vec<crate::catalog::Collection> = app.collections.iter().filter(|c| c.parent == parent).cloned().collect();
    // sets first, then by name
    items.sort_by(|a, b| b.is_set.cmp(&a.is_set).then(crate::app::natural_cmp(&a.name, &b.name)));
    for c in items {
        let key = format!("coll-{}", c.id);
        let collapsed = settings::get().collapsed.contains(&key);
        let count = app.collection_count(c.id);
        let sel = app.source_sel == SourceSel::Collection(c.id);
        let indent = depth as f32 * 14.0;
        let sym = if c.is_set { if collapsed { "folder" } else { "folder.open" } } else { "square.stack.3d.up" };
        let resp = source_row(ui, sym, &c.name, count, sel, indent, false).interact(Sense::click_and_drag());
        if resp.clicked() {
            if c.is_set {
                settings::update(|s| {
                    if collapsed {
                        s.collapsed.retain(|x| *x != key);
                    } else {
                        s.collapsed.push(key.clone());
                    }
                });
            } else {
                app.set_source(SourceSel::Collection(c.id));
            }
        }
        // drop photos on a collection, or a collection on a set
        if !c.is_set {
            if let Some(ids) = resp.dnd_release_payload::<Vec<Uuid>>() {
                app.add_to_collection(c.id, &ids);
            }
            if resp.dnd_hover_payload::<Vec<Uuid>>().is_some() {
                ui.painter().rect_stroke(resp.rect.shrink2(vec2(6.0, 0.0)), CornerRadius::same(6), Stroke::new(1.5, ACCENT), StrokeKind::Inside);
            }
        } else {
            if let Some(cid) = resp.dnd_release_payload::<Uuid>() {
                app.move_collection(*cid, Some(c.id));
            }
            if resp.dnd_hover_payload::<Uuid>().is_some() {
                ui.painter().rect_stroke(resp.rect.shrink2(vec2(6.0, 0.0)), CornerRadius::same(6), Stroke::new(1.5, ACCENT), StrokeKind::Inside);
            }
        }
        if resp.drag_started() {
            resp.dnd_set_drag_payload(c.id);
        }
        resp.context_menu(|ui| {
            if c.is_set {
                if ui.button(tr("New Collection Inside…")).clicked() {
                    app.new_collection_prompt(Some(c.id), false);
                    ui.close();
                }
                if ui.button(tr("New Set Inside…")).clicked() {
                    app.new_collection_prompt(Some(c.id), true);
                    ui.close();
                }
                ui.separator();
            } else {
                let n = app.strip_selection.len();
                if n > 0 && ui.button(trf("Add %d Selected Photos", &[&n])).clicked() {
                    let ids: Vec<Uuid> = app.view().iter().filter(|x| app.strip_selection.contains(x)).copied().collect();
                    app.add_to_collection(c.id, &ids);
                    ui.close();
                }
            }
            if ui.button(tr("Rename…")).clicked() {
                app.dialog = Some(crate::app::Dialog::Prompt { title: tr("Rename"), label: tr("Name"), text: c.name.clone(), kind: crate::app::PromptKind::RenameCollection(c.id) });
                ui.close();
            }
            let sets: Vec<(Uuid, String)> = app.collections.iter().filter(|x| x.is_set && x.id != c.id).map(|x| (x.id, x.name.clone())).collect();
            ui.menu_button(tr("Move to"), |ui| {
                if ui.add_enabled(c.parent.is_some(), egui::Button::new(tr("Top Level"))).clicked() {
                    app.move_collection(c.id, None);
                    ui.close();
                }
                for (sid, name) in &sets {
                    if ui.add_enabled(c.parent != Some(*sid), egui::Button::new(name)).clicked() {
                        app.move_collection(c.id, Some(*sid));
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button(egui::RichText::new(tr("Delete")).color(Color32::from_rgb(235, 80, 70))).on_hover_text(tr("The photos stay in the album")).clicked() {
                app.delete_collection(c.id);
                ui.close();
            }
        });
        if c.is_set && !collapsed {
            collection_level(ui, app, Some(c.id), depth + 1);
        }
    }
}

// MARK: - Right panel: information

pub fn right_panel(ui: &mut Ui, app: &mut AppState) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::ZERO, panel_bg());
    egui::ScrollArea::vertical().id_salt("gallery-right").auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let sel: Vec<Uuid> = app.view().iter().filter(|x| app.strip_selection.contains(x)).copied().collect();
        let Some(id) = app.focus else {
            ui.add_space(6.0);
            hint(ui, &tr("No photo selected"));
            return;
        };
        // the focused photo with its marks
        app.want_thumb(id);
        section_card(ui, |ui| {
            let w = ui.available_width();
            if let Some(d) = app.slot(id) {
                let h = (w * 0.68).max(80.0);
                let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                let area = r.shrink(8.0);
                ui.painter().rect_filled(area, CornerRadius::same(7), field());
                if let Some(t) = &d.thumb {
                    let ts = t.size_vec2();
                    let s = ((area.width() - 10.0) / ts.x).min((area.height() - 10.0) / ts.y);
                    ui.painter().image(t.id(), Rect::from_center_size(area.center(), ts * s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
            }
            if sel.len() > 1 {
                hint(ui, &trf("%d photos selected · marks apply to all", &[&sel.len()]));
            }
            marks_row(ui, app, id);
            ui.add_space(8.0);
        });
        let Some(d) = app.slot(id) else { return };
        let m = d.meta.clone();
        let file_path = d.file_path.clone();
        let missing = d.missing;
        let name = d.display_name();
        let size = d.file_size;
        let ext = d.ext().to_uppercase();
        let edited = d.state.is_edited();
        fn leaves(n: &[crate::model::LayerNode]) -> usize { n.iter().map(|l| if l.is_group { leaves(&l.children) } else { 1 }).sum() }
        let layers = leaves(&d.state.layers);
        let copy_name = d.master.map(|_| d.copy_name.clone());
        let colls: Vec<String> = app.collections.iter().filter(|c| app.members.get(&c.id).map(|m| m.contains(&id)).unwrap_or(false)).map(|c| c.name.clone()).collect();
        let mut locate = false;
        card(ui, "info-file", &tr("File"), |_| {}, |ui| {
            info_line(ui, "File Name", &name);
            if let Some(p) = &file_path {
                info_line(ui, "Folder", &p.parent().map(|x| x.display().to_string()).unwrap_or_default());
            }
            info_line(ui, "File Type", &ext);
            if size > 0 {
                info_line(ui, "File Size", &format!("{:.1} MB", size as f64 / 1_000_000.0));
            }
            if m.width > 0 {
                info_line(ui, "Dimensions", &format!("{} × {}  ·  {:.1} MP", m.width, m.height, (m.width as f64 * m.height as f64) / 1e6));
            }
            if let Some(c) = &copy_name {
                info_line(ui, "Virtual Copy", c);
            }
            if edited {
                info_line(ui, "Edits", &if layers > 0 { trf("%d layers", &[&layers]) } else { tr("Crop / Canvas") });
            }
            if !colls.is_empty() {
                info_line(ui, "Collections", &colls.join(", "));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                if missing {
                    if pill_button(ui, &tr("Locate Photo…"), true).clicked() {
                        locate = true;
                    }
                } else if let Some(p) = &file_path {
                    let label = if crate::shortcuts::IS_MAC { tr("Show in Finder") } else { tr("Show in Explorer") };
                    if pill_button(ui, &label, false).clicked() {
                        super::filmstrip::reveal(p);
                    }
                }
            });
        });
        if locate {
            app.locate_photo(id);
        }
        card(ui, "info-exif", &tr("Camera"), |_| {}, |ui| {
            if m.taken != 0 {
                let (y, mo, dd, h, mi, s) = crate::ingest::civil(m.taken);
                info_line(ui, "Capture Time", &format!("{dd:02}/{mo:02}/{y:04}  {h:02}:{mi:02}:{s:02}"));
            }
            if !m.camera.is_empty() {
                info_line(ui, "Camera", &m.camera);
            }
            if !m.lens.is_empty() {
                info_line(ui, "Lens", &m.lens);
            }
            let exp = [m.shutter_text(), m.aperture_text(), m.iso_text()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("   ");
            if !exp.is_empty() {
                info_line(ui, "Exposure", &exp);
            }
            if m.focal > 0.0 {
                info_line(ui, "Focal Length", &m.focal_text());
            }
            if m.bias.abs() > 0.01 {
                info_line(ui, "Exposure Bias", &format!("{:+.1} EV", m.bias));
            }
            if m.camera.is_empty() && m.taken == 0 {
                hint(ui, &tr("No camera data"));
            }
        });
        let docs = &app.docs;
        let picks = docs.iter().filter(|d| d.state.flag).count();
        let rejects = docs.iter().filter(|d| d.state.reject).count();
        let rated = docs.iter().filter(|d| d.state.rating > 0).count();
        let edited_n = docs.iter().filter(|d| d.state.is_edited()).count();
        card(ui, "info-album", &tr("Album"), |_| {}, |ui| {
            info_line(ui, "Picked photos", &format!("{picks}"));
            info_line(ui, "Rejected photos", &format!("{rejects}"));
            info_line(ui, "Rated photos", &format!("{rated}"));
            info_line(ui, "Edited photos", &format!("{edited_n}"));
        });
        ui.add_space(12.0);
    });
}
fn info_line(ui: &mut Ui, label: &str, value: &str) {
    let w = ui.available_width();
    let lw = (w * 0.36).clamp(70.0, 110.0);
    let job = rich_job(value, regular(11.0), text(), None);
    let mut job = job;
    job.wrap = egui::text::TextWrapping { max_width: w - lw - 26.0, max_rows: 3, break_anywhere: true, overflow_character: Some('…') };
    let g = ui.painter().layout_job(job);
    let h = g.size().y.max(16.0) + 4.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    ui.painter().text(pos2(r.left() + 14.0, r.top() + 2.0), Align2::LEFT_TOP, tr(label), regular(10.5), text_faint());
    ui.painter().galley(pos2(r.left() + 14.0 + lw, r.top() + 2.0), g, text());
    resp.on_hover_text(value);
}

/// Flag, stars and label buttons for the current photo (they apply to the selection).
fn marks_row(ui: &mut Ui, app: &mut AppState, id: Uuid) {
    let Some(d) = app.slot(id) else { return };
    let (flag, reject, rating, label) = (d.state.flag, d.state.reject, d.state.rating, d.state.label.clone());
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.x = 3.0;
        for (on, a, help, which) in [(flag, Action::FlagPick, "Flag Photo", 1), (reject, Action::FlagReject, "Reject Photo", -1)] {
            let (r, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::same(5), if on { with_alpha(ACCENT, 0.9) } else if resp.hovered() { field_strong() } else { field() });
            let c = if on { Color32::BLACK } else { text_dim() };
            let fr = Rect::from_center_size(r.center(), vec2(9.0, 10.0));
            paint_flag(ui, fr, c, which == 1 || on);
            if which == -1 {
                ui.painter().line_segment([fr.left_bottom() + vec2(-1.0, 1.0), fr.right_top() + vec2(1.0, -1.0)], Stroke::new(1.5, if on { Color32::BLACK } else { Color32::from_rgb(235, 80, 70) }));
            }
            if resp.on_hover_text(action_hint(help, a)).clicked() {
                if on {
                    app.perform(Action::Unflag, &ctx);
                } else {
                    app.perform(a, &ctx);
                }
            }
        }
        ui.add_space(8.0);
        for k in 1..=5u8 {
            let (r, resp) = ui.allocate_exact_size(vec2(16.0, 22.0), Sense::click());
            let lit = k <= rating;
            ui.painter().text(r.center(), Align2::CENTER_CENTER, if lit { "\u{2605}" } else { "\u{2606}" }, regular(14.0), if lit { ACCENT } else if resp.hovered() { text() } else { text_faint() });
            if resp.on_hover_text(if k == 1 { tr("1 star") } else { trf("%d stars", &[&k]) }).clicked() {
                app.set_marks(None, Some(if rating == k { 0 } else { k }), None);
            }
        }
        ui.add_space(8.0);
        for (lid, _, _) in LABELS.iter() {
            let (r, resp) = ui.allocate_exact_size(vec2(16.0, 22.0), Sense::click());
            let c = label_color(lid).unwrap_or(text_dim());
            let sq = Rect::from_center_size(r.center(), vec2(11.0, 11.0));
            let on = label == *lid;
            ui.painter().rect_filled(sq, CornerRadius::same(3), if on || resp.hovered() { c } else { with_alpha(c, 0.45) });
            if on {
                ui.painter().rect_stroke(sq.expand(2.0), CornerRadius::same(4), Stroke::new(1.4, text()), StrokeKind::Outside);
            }
            if resp.on_hover_text(tr(crate::app::label_name(lid))).clicked() {
                app.set_marks(None, None, Some(lid));
            }
        }
    });
}

// MARK: - Welcome (no album open)

pub fn welcome(ui: &mut Ui, app: &mut AppState) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::ZERO, canvas_bg());
    let w = 460.0f32.min(rect.width() - 40.0);
    let recents: Vec<String> = settings::get().recent_albums.into_iter().filter(|p| std::path::Path::new(p).exists()).take(8).collect();
    let h = 230.0 + recents.len() as f32 * 40.0 + if recents.is_empty() { 0.0 } else { 30.0 };
    let card = Rect::from_center_size(rect.center(), vec2(w, h));
    ui.painter().rect_filled(card, CornerRadius::same(16), panel_bg());
    ui.painter().rect_stroke(card, CornerRadius::same(16), Stroke::new(1.0, separator()), StrokeKind::Inside);
    ui.scope_builder(egui::UiBuilder::new().max_rect(card.shrink(26.0)), |ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(tr("Welcome to EFFECTOR")).font(semibold(19.0)).color(text()));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(tr("You always work inside an album: one per job. It points to your photos (they stay where they are) and keeps every edit.")).font(regular(12.0)).color(text_dim()));
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if pill_button(ui, &format!("{}  {}", icon_text("plus"), tr("New Album…")), true).clicked() {
                    app.new_album_panel();
                }
                if pill_button(ui, &format!("{}  {}", icon_text("folder"), tr("Open Album…")), false).clicked() {
                    app.open_album_panel();
                }
            });
            if !recents.is_empty() {
                ui.add_space(18.0);
                ui.label(egui::RichText::new(spaced_upper(&tr("Recent"))).font(section_font()).color(text_faint()));
                ui.add_space(4.0);
                for p in recents {
                    let path = PathBuf::from(&p);
                    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let parent = path.parent().map(|x| x.display().to_string()).unwrap_or_default();
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(7), row_hover());
                    }
                    paint_icon(ui, Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), vec2(16.0, 16.0)), "photo.stack", 14.0, accent_text());
                    ui.painter().text(pos2(r.left() + 34.0, r.top() + 10.0), Align2::LEFT_CENTER, name, medium(12.0), text());
                    let g = ui.painter().layout_job(rich_job(&parent, regular(10.0), text_faint(), Some(r.width() - 50.0)));
                    ui.painter().galley(pos2(r.left() + 34.0, r.bottom() - 15.0), g, text_faint());
                    if resp.clicked() {
                        app.open_album(&path);
                    }
                }
            }
        });
    });
    canvas_toast(ui, app, rect);
}

pub fn canvas_toast(ui: &Ui, app: &AppState, rect: Rect) {
    if let Some((msg, _)) = &app.toast {
        let g = ui.painter().layout_no_wrap(msg.clone(), medium(12.5), text());
        let r = Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 40.0), g.size() + vec2(28.0, 14.0));
        ui.painter().rect_filled(r, CornerRadius::same(255), panel_bg());
        ui.painter().rect_stroke(r, CornerRadius::same(255), Stroke::new(1.0, separator()), StrokeKind::Inside);
        ui.painter().galley(r.center() - g.size() / 2.0, g, text());
    }
}

/// Module tabs in the top bar: Gallery | Lab.
pub fn module_tabs(ui: &mut Ui, app: &mut AppState, center: egui::Pos2) {
    let tabs = [(Module::Gallery, tr("Gallery"), Action::GridView), (Module::Lab, tr("Lab"), Action::LabModule)];
    let font = semibold(12.0);
    let widths: Vec<f32> = tabs.iter().map(|t| ui.painter().layout_no_wrap(t.1.clone(), font.clone(), text()).size().x + 34.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let pill = Rect::from_center_size(center, vec2(total, 28.0));
    ui.painter().rect_filled(pill, CornerRadius::same(255), field());
    let mut x = pill.left() + 3.0;
    for (i, (m, label, a)) in tabs.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, pill.top() + 3.0), vec2(widths[i], 22.0));
        x += widths[i];
        let resp = ui.interact(r, Id::new(("module", i)), Sense::click());
        let sel = app.module == *m;
        if sel {
            ui.painter().rect_filled(r, CornerRadius::same(255), ACCENT);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(255), row_hover());
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font.clone(), if sel { Color32::BLACK } else { text_dim() });
        let enabled = app.has_album();
        if resp.on_hover_text(action_hint(if *m == Module::Gallery { "Gallery · organize and pick" } else { "Lab · develop the photos" }, *a)).clicked() && enabled {
            match m {
                Module::Gallery => app.show_grid(),
                Module::Lab => app.show_lab(),
            }
        }
    }
}
