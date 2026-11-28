//! Bitmap mouse cursors (0.9.2): a magnifier (+ / −) and an open / closed hand for the canvas.
//! Windows has no system zoom or grab-hand cursor (winit shows an arrow / four-way arrows), so the
//! app draws its own and hands them to the OS through `PlatformOutput::cursor_image`, the same on
//! every platform.

use std::sync::{Arc, OnceLock};

use egui::CustomCursorImage;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cursor {
    ZoomIn,
    ZoomOut,
    Hand,
    HandClosed,
}

const S: u32 = 32;

/// Shows `c` as the mouse cursor this frame (call after anything else that sets the cursor).
pub fn set(ctx: &egui::Context, c: Cursor) {
    let img = image(c);
    let fallback = match c {
        Cursor::ZoomIn => egui::CursorIcon::ZoomIn,
        Cursor::ZoomOut => egui::CursorIcon::ZoomOut,
        Cursor::Hand => egui::CursorIcon::Grab,
        Cursor::HandClosed => egui::CursorIcon::Grabbing,
    };
    ctx.output_mut(|o| {
        o.cursor_icon = fallback;
        o.cursor_image = Some(img);
    });
}

/// Back to the normal cursors (the bitmap is sticky between frames, so this runs every frame).
pub fn clear(ctx: &egui::Context) { ctx.output_mut(|o| o.cursor_image = None); }

fn image(c: Cursor) -> CustomCursorImage {
    static CACHE: OnceLock<[CustomCursorImage; 4]> = OnceLock::new();
    let all = CACHE.get_or_init(|| [draw(Cursor::ZoomIn), draw(Cursor::ZoomOut), draw(Cursor::Hand), draw(Cursor::HandClosed)]);
    all[c as usize].clone()
}

fn draw(c: Cursor) -> CustomCursorImage {
    let mut pm = Pixmap::new(S, S).expect("pixmap");
    let mut black = Paint::default();
    black.set_color_rgba8(20, 20, 20, 255);
    black.anti_alias = true;
    let mut white = Paint::default();
    white.set_color_rgba8(255, 255, 255, 255);
    white.anti_alias = true;
    let id = Transform::identity();
    let hotspot;
    match c {
        Cursor::ZoomIn | Cursor::ZoomOut => {
            let (cx, cy, r) = (12.0, 12.0, 8.0);
            // handle
            let mut h = PathBuilder::new();
            h.move_to(18.0, 18.0);
            h.line_to(27.5, 27.5);
            let h = h.finish().unwrap();
            pm.stroke_path(&h, &white, &Stroke { width: 6.0, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, id, None);
            pm.stroke_path(&h, &black, &Stroke { width: 3.5, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, id, None);
            // lens: white halo, dark ring, light glass
            let ring = PathBuilder::from_circle(cx, cy, r).unwrap();
            pm.stroke_path(&ring, &white, &Stroke { width: 5.0, ..Default::default() }, id, None);
            let mut glass = Paint::default();
            glass.set_color_rgba8(255, 255, 255, 215);
            glass.anti_alias = true;
            pm.fill_path(&ring, &glass, FillRule::Winding, id, None);
            pm.stroke_path(&ring, &black, &Stroke { width: 2.2, ..Default::default() }, id, None);
            // + / −
            let mut sign = PathBuilder::new();
            sign.move_to(cx - 4.0, cy);
            sign.line_to(cx + 4.0, cy);
            if c == Cursor::ZoomIn {
                sign.move_to(cx, cy - 4.0);
                sign.line_to(cx, cy + 4.0);
            }
            let sign = sign.finish().unwrap();
            pm.stroke_path(&sign, &black, &Stroke { width: 2.0, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, id, None);
            hotspot = [cx as u16, cy as u16];
        }
        Cursor::Hand | Cursor::HandClosed => {
            let closed = c == Cursor::HandClosed;
            // capsules (x, y top, y bottom, width): four fingers, the palm and the thumb
            let fingers: [(f32, f32); 4] = if closed { [(10.0, 12.0), (14.0, 11.0), (18.0, 11.0), (22.0, 12.0)] } else { [(10.0, 7.0), (14.0, 4.0), (18.0, 4.5), (22.0, 7.5)] };
            let mut shapes = PathBuilder::new();
            for (x, top) in fingers {
                capsule(&mut shapes, x, top, 19.0, 3.6);
            }
            // palm
            capsule(&mut shapes, 16.0, 15.0, 25.0, 13.6);
            // thumb (slanted out on the left when open)
            if closed {
                capsule(&mut shapes, 8.0, 15.0, 20.0, 3.6);
            } else {
                let mut t = PathBuilder::new();
                t.move_to(5.5, 13.0);
                t.line_to(10.5, 20.5);
                let t = t.finish().unwrap();
                pm.stroke_path(&t, &black, &Stroke { width: 6.6, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, id, None);
                pm.stroke_path(&t, &white, &Stroke { width: 3.6, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, id, None);
            }
            let p = shapes.finish().unwrap();
            pm.stroke_path(&p, &black, &Stroke { width: 3.0, ..Default::default() }, id, None);
            pm.fill_path(&p, &white, FillRule::Winding, id, None);
            // gaps between the fingers
            let mut gaps = PathBuilder::new();
            for k in 0..3 {
                let (x0, t0) = fingers[k];
                let (x1, t1) = fingers[k + 1];
                let x = (x0 + x1) / 2.0;
                gaps.move_to(x, t0.max(t1) + 2.5);
                gaps.line_to(x, if closed { 16.0 } else { 15.5 });
            }
            if let Some(g) = gaps.finish() {
                pm.stroke_path(&g, &black, &Stroke { width: 1.1, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, id, None);
            }
            hotspot = [16, 14];
        }
    }
    // straight (non-premultiplied) RGBA for the OS
    let rgba: Vec<u8> = pm.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }).collect();
    CustomCursorImage { rgba: Arc::from(rgba.into_boxed_slice()), size: [S as u16, S as u16], hotspot }
}

/// A vertical capsule (rounded bar) of width `w` centred on `x`, from `top` to `bottom`.
fn capsule(pb: &mut PathBuilder, x: f32, top: f32, bottom: f32, w: f32) {
    let r = w / 2.0;
    if let Some(rect) = tiny_skia::Rect::from_xywh(x - r, top + r, w, (bottom - top - w).max(0.01)) {
        pb.push_rect(rect);
    }
    pb.push_circle(x, top + r, r);
    pb.push_circle(x, bottom - r, r);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors_are_32px_rgba_with_visible_pixels() {
        for c in [Cursor::ZoomIn, Cursor::ZoomOut, Cursor::Hand, Cursor::HandClosed] {
            let i = draw(c);
            assert_eq!(i.rgba.len(), (S * S * 4) as usize);
            assert!(i.rgba.chunks(4).filter(|p| p[3] > 200).count() > 60, "{c:?} is almost empty");
            // `EFFECTOR_CURSOR_DUMP=<dir>` writes them out to look at
            if let Ok(dir) = std::env::var("EFFECTOR_CURSOR_DUMP") {
                let img = image::RgbaImage::from_raw(S, S, i.rgba.to_vec()).unwrap();
                let _ = img.save(format!("{dir}/cursor_{c:?}.png"));
            }
        }
    }
}
