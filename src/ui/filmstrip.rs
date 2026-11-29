//! Lightroom-style strip of the album's photos (sorted and filtered like the Gallery) under the
//! Lab's canvas, with the Sync panel.

use std::collections::HashSet;

use egui::{pos2, vec2, Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui};
use uuid::Uuid;

use super::theme::*;
use super::widgets::*;
use crate::app::{AppState, StarOp, SyncOptions};
use crate::l10n::{tr, trf};

pub fn filmstrip(ui: &mut Ui, app: &mut AppState) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::ZERO, panel_bg());
    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(rect.width(), 1.0)), CornerRadius::ZERO, separator());
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(14.0);
            if icon_button(ui, "plus", &action_hint("Import Photos…", crate::shortcuts::Action::Import), false, 13.0).clicked() {
                app.import_panel();
            }
            let others: HashSet<Uuid> = app.strip_selection.iter().copied().filter(|i| Some(*i) != app.active_id).collect();
            let sync = ui.add_enabled_ui(!others.is_empty(), |ui| icon_button(ui, "arrow.triangle.2.circlepath", &action_hint("Sync settings from the active image to the selected ones", crate::shortcuts::Action::SyncSettings), false, 13.0)).inner;
            if sync.clicked() {
                app.show_sync = true;
            }
            if app.show_sync {
                sync_panel(ui, app, sync.rect);
            }
        });
        ui.add_space(6.0);
        let (sep, _) = ui.allocate_exact_size(vec2(1.0, rect.height()), Sense::hover());
        ui.painter().rect_filled(sep, CornerRadius::ZERO, separator());
        // a plain (vertical) mouse wheel scrolls the strip sideways, no Shift needed
        ui.style_mut().always_scroll_the_only_direction = true;
        let ids: Vec<Uuid> = app.view().to_vec();
        if ids.is_empty() {
            ui.add_space(12.0);
            ui.label(egui::RichText::new(tr("No photos match the filters")).font(regular(11.5)).color(text_faint()));
            return;
        }
        // only the cells on screen are laid out (thousands of photos)
        const CW: f32 = 104.0;
        const GAP: f32 = 6.0;
        let total_w = ids.len() as f32 * (CW + GAP) + 16.0;
        let avail = ui.available_rect_before_wrap();
        let mut sa = egui::ScrollArea::horizontal().id_salt("filmstrip").auto_shrink([false, false]);
        // follows the active photo like Lightroom: every change glides the strip so the photo is
        // centred (clamped at both ends); a far jump goes there at once
        let follow = Id::new("filmstrip-follow");
        let (mut last, mut anim): (Option<Uuid>, Option<(f32, f32, f64)>) = ui.data(|d| d.get_temp(follow)).unwrap_or((None, None));
        let cur_off: f32 = ui.data(|d| d.get_temp(follow.with("off"))).unwrap_or(0.0);
        let now = ui.input(|i| i.time);
        if last != app.active_id {
            last = app.active_id;
            if let Some(pos) = app.active_id.and_then(|a| ids.iter().position(|x| *x == a)) {
                let x = 8.0 + pos as f32 * (CW + GAP);
                let max = (total_w - avail.width()).max(0.0);
                let target = (x - (avail.width() - CW) / 2.0).clamp(0.0, max);
                anim = if (target - cur_off).abs() > avail.width() * 3.0 { Some((target, target, now - 1.0)) } else { Some((cur_off, target, now)) };
            }
        }
        if let Some((from, to, t0)) = anim {
            let t = ((now - t0) / 0.18).clamp(0.0, 1.0) as f32;
            let e = 1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t);
            sa = sa.horizontal_scroll_offset(from + (to - from) * e);
            if t >= 1.0 {
                anim = None;
            } else {
                ui.ctx().request_repaint();
            }
        }
        ui.data_mut(|d| d.insert_temp(follow, (last, anim)));
        let mut visible = vec![];
        let out = sa.show_viewport(ui, |ui, vp| {
            ui.set_width(total_w);
            ui.set_height(avail.height());
            let origin = ui.min_rect().min;
            let first = ((vp.min.x - 8.0) / (CW + GAP)).floor().max(0.0) as usize;
            let last = (((vp.max.x - 8.0) / (CW + GAP)).ceil() as usize + 2).min(ids.len());
            for i in first..last {
                let r = Rect::from_min_size(origin + vec2(8.0 + i as f32 * (CW + GAP), (avail.height() - 70.0) / 2.0), vec2(CW, 70.0));
                visible.push(ids[i]);
                cell(ui, app, ids[i], i + 1, r);
            }
        });
        ui.data_mut(|d| d.insert_temp(follow.with("off"), out.state.clamped_offset().x));
        app.prioritize_import(&visible);
    });
}

fn cell(ui: &mut Ui, app: &mut AppState, id: Uuid, index: usize, r: Rect) {
    let resp = ui.interact(r, Id::new(("strip", id)), Sense::click());
    app.want_thumb(id);
    let active = app.active_id == Some(id);
    let selected = app.strip_selection.contains(&id);
    let hover = resp.hovered();
    let Some(doc) = app.slot(id) else { return };
    let opacity = if doc.state.reject { 0.4 } else if active || selected || hover { 1.0 } else { 0.82 };
    let bg = match crate::app::label_color(&doc.state.label) {
        Some(c) => with_alpha(c, 0.35),
        None => field(),
    };
    ui.painter().rect_filled(r, CornerRadius::same(5), bg);
    match &doc.thumb {
        Some(t) => {
            let ts = t.size_vec2();
            let s = ((r.width() - 4.0) / ts.x).min((r.height() - 4.0) / ts.y);
            let ir = Rect::from_center_size(r.center(), ts * s);
            ui.painter().image(t.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), with_alpha(Color32::WHITE, opacity));
        }
        None => {
            if doc.previews == 0 && !doc.failed {
                ui.put(Rect::from_center_size(r.center(), vec2(16.0, 16.0)), egui::Spinner::new().size(14.0));
            }
        }
    }
    let n = format!("{index}");
    let g = ui.painter().layout_no_wrap(n, bold(9.0), Color32::WHITE);
    let br = Rect::from_min_size(r.min + vec2(3.0, 3.0), g.size() + vec2(8.0, 2.0));
    ui.painter().rect_filled(br, CornerRadius::same(255), Color32::from_black_alpha(140));
    ui.painter().galley(br.min + vec2(4.0, 1.0), g, Color32::WHITE);
    // flag (top right) and stars (bottom left)
    if doc.state.flag || doc.state.reject {
        let c = pos2(r.right() - 10.0, r.top() + 10.0);
        ui.painter().circle_filled(c, 8.0, Color32::from_black_alpha(140));
        let fr = Rect::from_center_size(c, vec2(9.0, 10.0));
        if doc.state.flag {
            paint_flag(ui, fr, Color32::WHITE, true);
        } else {
            paint_flag(ui, fr, Color32::from_rgb(235, 80, 70), true);
        }
    }
    if doc.state.rating > 0 {
        let s = "\u{2605}".repeat(doc.state.rating as usize);
        let g = ui.painter().layout_no_wrap(s, regular(8.5), ACCENT);
        let sr = Rect::from_min_size(pos2(r.left() + 3.0, r.bottom() - 3.0 - g.size().y - 2.0), g.size() + vec2(8.0, 2.0));
        ui.painter().rect_filled(sr, CornerRadius::same(255), Color32::from_black_alpha(150));
        ui.painter().galley(sr.min + vec2(4.0, 1.0), g, ACCENT);
    }
    let mut bx = r.right() - 10.0;
    if doc.missing {
        let c = pos2(bx, r.bottom() - 10.0);
        ui.painter().circle_filled(c, 8.0, Color32::from_black_alpha(140));
        paint_icon(ui, Rect::from_center_size(c, vec2(10.0, 10.0)), "questionmark", 9.0, Color32::from_rgb(255, 120, 90));
        bx -= 18.0;
    }
    if doc.state.is_edited() {
        let c = pos2(bx, r.bottom() - 10.0);
        ui.painter().circle_filled(c, 8.0, Color32::from_black_alpha(140));
        paint_icon(ui, Rect::from_center_size(c, vec2(10.0, 10.0)), "slider.horizontal.3", 9.0, ACCENT);
        bx -= 18.0;
    }
    if doc.master.is_some() {
        let c = pos2(bx, r.bottom() - 10.0);
        ui.painter().circle_filled(c, 8.0, Color32::from_black_alpha(140));
        paint_icon(ui, Rect::from_center_size(c, vec2(10.0, 10.0)), "doc.on.doc", 9.0, Color32::WHITE);
    }
    let (stroke_c, sw) = if active {
        (ACCENT, 2.0)
    } else if selected {
        (with_alpha(ACCENT, 0.55), 1.5)
    } else if hover {
        (text_faint(), 1.0)
    } else {
        (separator(), 1.0)
    };
    ui.painter().rect_stroke(r, CornerRadius::same(5), Stroke::new(sw, stroke_c), StrokeKind::Inside);
    let name = doc.display_name();
    if resp.clicked() {
        let m = ui.input(|i| i.modifiers);
        app.strip_click(id, m);
    }
    let resp = resp.on_hover_text(format!("{name} · {}", keys_hint(&tr("click to open · ⌘/⇧-click to select several"))));
    super::gallery::cell_menu(ui, app, id, &resp);
}

// Opens the file manager with the file selected.
pub fn reveal(p: &std::path::Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", p.display())).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(p).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(d) = p.parent() {
            let _ = open::that(d);
        }
    }
}

#[derive(Clone, Copy)]
struct SyncMem {
    layers: bool,
    add_on_top: bool,
    crop: bool,
    canvas: bool,
}

/// Choose what to copy from the active image to the selected ones.
pub fn sync_panel(ui: &mut Ui, app: &mut AppState, anchor: Rect) {
    let id = Id::new("sync-panel");
    let mut m: SyncMem = ui.data(|d| d.get_temp(id)).unwrap_or(SyncMem { layers: true, add_on_top: false, crop: false, canvas: true });
    let targets: HashSet<Uuid> = app.strip_selection.iter().copied().filter(|i| Some(*i) != app.active_id).collect();
    let mut close = false;
    let area = egui::Area::new(id.with("area")).order(egui::Order::Foreground).fixed_pos(pos2(anchor.left(), anchor.top() - 290.0)).constrain(true);
    let inner = area.show(ui.ctx(), |ui| {
        egui::Frame::new()
            .fill(panel_bg())
            .stroke(Stroke::new(1.0, separator()))
            .corner_radius(CornerRadius::same(10))
            .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(300.0);
                ui.spacing_mut().item_spacing.y = 12.0;
                ui.label(egui::RichText::new(tr("Sync Settings")).font(semibold(13.0)).color(text()));
                ui.label(egui::RichText::new(trf("Copy from the active image to %d selected images.", &[&targets.len()])).font(regular(11.0)).color(text_dim()));
                if let Some(v) = toggle_row(ui, "Layers & Effects", m.layers) {
                    m.layers = v;
                }
                if m.layers {
                    let o = [("replace".to_string(), "Replace Their Layers".to_string()), ("add".to_string(), "Add on Top".to_string())];
                    if let Some(v) = segmented_row(ui, "", &o, if m.add_on_top { "add" } else { "replace" }) {
                        m.add_on_top = v == "add";
                    }
                }
                if let Some(v) = toggle_row(ui, "Crop", m.crop) {
                    m.crop = v;
                }
                if let Some(v) = toggle_row(ui, "Canvas & Borders", m.canvas) {
                    m.canvas = v;
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ok = !targets.is_empty() && (m.layers || m.crop || m.canvas);
                        if ui.add_enabled_ui(ok, |ui| pill_button(ui, &trf("Sync to %d Images", &[&targets.len()]), true)).inner.clicked() {
                            app.sync_settings(&targets, SyncOptions { layers: m.layers, add_on_top: m.add_on_top, crop: m.crop, canvas: m.canvas });
                            close = true;
                        }
                        if pill_button(ui, &tr("Cancel"), false).clicked() {
                            close = true;
                        }
                    });
                });
            });
    });
    let r = inner.response.rect;
    if ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().map(|p| !r.contains(p) && !anchor.contains(p)).unwrap_or(false)) {
        close = true;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if close {
        app.show_sync = false;
    }
    ui.data_mut(|d| d.insert_temp(id, m));
    let _ = Align2::CENTER_CENTER;
}

/// A small flag (pole + pennant); `filled` = flagged, otherwise only its outline.
pub fn paint_flag(ui: &Ui, r: Rect, c: Color32, filled: bool) {
    let p = ui.painter();
    let x0 = r.left() + r.width() * 0.18;
    p.line_segment([pos2(x0, r.top()), pos2(x0, r.bottom())], Stroke::new(1.4, c));
    let pts = vec![pos2(x0, r.top() + 0.5), pos2(r.right(), r.top() + r.height() * 0.3), pos2(x0, r.top() + r.height() * 0.6)];
    if filled {
        p.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
    } else {
        p.add(egui::Shape::closed_line(pts, Stroke::new(1.1, c)));
    }
}

/// Thin bar above the filmstrip: the same attribute filters as the Gallery (flags, stars, labels,
/// edits), how many photos are showing, and clear.
pub fn filter_bar(ui: &mut Ui, app: &mut AppState) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::ZERO, panel_bg());
    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(rect.width(), 1.0)), CornerRadius::ZERO, separator());
    let mut f = app.filter.clone();
    ui.horizontal_centered(|ui| {
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(egui::RichText::new(spaced_upper(&tr("Filter"))).font(semibold(9.5)).extra_letter_spacing(0.8).color(text_faint()));
        ui.add_space(8.0);
        super::gallery::attribute_filters(ui, &mut f);
        if f.is_active() {
            let total = app.docs.len();
            let shown = app.view().len();
            ui.add_space(10.0);
            ui.label(egui::RichText::new(trf("%d of %d photos", &[&shown, &total])).font(regular(10.5)).color(text_dim()));
            if icon_button(ui, "xmark.circle.fill", &tr("Clear filters"), false, 11.0).clicked() {
                f.clear();
            }
        }
        if app.caps_lock {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(tr("Auto advance")).font(semibold(10.0)).color(accent_text()))
                .on_hover_text(tr("Caps Lock is on: flags, stars and labels move to the next photo"));
        }
    });
    app.set_filter(f);
    let _ = StarOp::Gte;
}
