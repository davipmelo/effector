//! Camera RAW decoding (CR2/CR3, NEF, ARW, DNG, RAF, ORF, RW2…) with the open-source rawler
//! decoder. Output: 16-bit sRGB.
//!
//! rawler gives us the sensor data (black level removed, demosaiced, cropped); the rendering is
//! ours (0.9.2), the same on macOS and Windows:
//! 1. white balance "as shot", with every channel clipped at the sensor's white so blown
//!    highlights go neutral instead of pink / cyan;
//! 2. camera RGB → linear sRGB with the camera's D65 colour matrix;
//! 3. a camera-like tone curve (fitted to an in-camera JPEG: deeper shadows, brighter mid-tones,
//!    highlights rolled off smoothly into white) applied the DNG way — to the largest and smallest
//!    channel with the middle one interpolated — so hues don't shift;
//! 4. sRGB encoding.

use std::sync::Arc;

use image::DynamicImage;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::imgop::xyz::Illuminant;
use rayon::prelude::*;

use crate::imageio::{Pixels, SourceImage};

pub fn decode(data: &Arc<Vec<u8>>, file_name: &str) -> Result<SourceImage, String> {
    let src = rawler::rawsource::RawSource::new_from_shared_vec(data.clone());
    let params = rawler::decoders::RawDecodeParams::default();
    let decoder = rawler::get_decoder(&src).map_err(|e| e.to_string())?;
    let raw = decoder.raw_image(&src, &params, false).map_err(|e| e.to_string())?;
    let orientation = decoder.raw_metadata(&src, &params).ok().and_then(|m| m.exif.orientation).unwrap_or(1);
    let dev = RawDevelop::new_with(&[
        ProcessingStep::Rescale,
        ProcessingStep::Demosaic,
        ProcessingStep::FujiRotate,
        ProcessingStep::CropActiveArea,
        ProcessingStep::CropDefault,
    ]);
    let inter = dev.develop_intermediate(&raw).map_err(|e| e.to_string())?;
    let wb = white_balance(&raw.wb_coeffs);
    let xyz2cam = camera_matrix(&raw);
    let tone = ToneLut::new();
    let (w, h, rgb16): (usize, usize, Vec<u16>) = match inter {
        Intermediate::Monochrome(px) => {
            let out = px.data.par_iter().flat_map_iter(|v| {
                let g = tone.encode(tone.apply(v.clamp(0.0, 1.0)));
                [g, g, g, u16::MAX]
            });
            (px.width, px.height, out.collect())
        }
        Intermediate::ThreeColor(px) => {
            let m = cam_to_srgb::<3>(&xyz2cam);
            let out = px.data.par_iter().flat_map_iter(|p| render(&tone, &m, &[p[0], p[1], p[2]], &wb));
            (px.width, px.height, out.collect())
        }
        Intermediate::FourColor(px) => {
            let m = cam_to_srgb::<4>(&xyz2cam);
            let out = px.data.par_iter().flat_map_iter(|p| render(&tone, &m, p, &wb));
            (px.width, px.height, out.collect())
        }
    };
    let buf = image::ImageBuffer::<image::Rgba<u16>, Vec<u16>>::from_raw(w as u32, h as u32, rgb16).ok_or("develop failed")?;
    let mut img = DynamicImage::ImageRgba16(buf);
    if let Some(o) = image::metadata::Orientation::from_exif(orientation as u8) {
        img.apply_orientation(o);
    }
    let (w, h) = (img.width() as usize, img.height() as usize);
    Ok(SourceImage {
        pixels: Pixels::Rgba16(img.into_rgba16().into_raw()),
        width: w,
        height: h,
        data: data.clone(),
        file_name: file_name.into(),
        id: uuid::Uuid::new_v4(),
        has_alpha: false,
        kind: "RAW".into(),
    })
}

/// As-shot white balance, green = 1 (1, 1, 1, 1 when the file has none).
fn white_balance(c: &[f32; 4]) -> [f32; 4] {
    if c[0].is_nan() || c[1] <= 0.0 || c[1].is_nan() {
        return [1.0; 4];
    }
    let g = c[1];
    [c[0] / g, 1.0, c[2] / g, if c[3].is_nan() { 1.0 } else { c[3] / g }]
}

/// XYZ → camera matrix for D65 (another illuminant adapted to D65), up to 4 rows.
fn camera_matrix(raw: &rawler::RawImage) -> [[f32; 3]; 4] {
    let mut out = [[0.0f32; 3]; 4];
    let found = raw.color_matrix_find_first([
        Illuminant::D65,
        Illuminant::D55,
        Illuminant::D50,
        Illuminant::D75,
        Illuminant::Daylight,
        Illuminant::Flash,
        Illuminant::A,
        Illuminant::B,
        Illuminant::C,
    ]);
    let Some((illu, m)) = found else {
        // no matrix: treat the camera as sRGB
        let id = srgb_to_xyz_inv();
        out[..3].copy_from_slice(&id);
        return out;
    };
    if illu != Illuminant::D65 && m.len() == 9 {
        if let Some(m3) = rawler::imgop::matrix::transform_1d::<3, 3>(&m) {
            let a = rawler::imgop::chromatic_adaption::adapt_bradford(&illu, &Illuminant::D65, &m3);
            out[..3].copy_from_slice(&a);
            return out;
        }
    }
    for (i, row) in m.chunks_exact(3).take(4).enumerate() {
        out[i] = [row[0], row[1], row[2]];
    }
    out
}

fn srgb_to_xyz_inv() -> [[f32; 3]; 3] {
    rawler::imgop::matrix::pseudo_inverse(rawler::imgop::xyz::SRGB_TO_XYZ_D65)
}

/// Camera RGB (white balanced) → linear sRGB; white (1, 1, 1…) maps to white.
fn cam_to_srgb<const N: usize>(xyz2cam: &[[f32; 3]; 4]) -> [[f32; N]; 3] {
    let mut x = [[0.0f32; 3]; N];
    x.copy_from_slice(&xyz2cam[..N]);
    let rgb2cam = rawler::imgop::matrix::normalize(rawler::imgop::matrix::multiply(&x, &rawler::imgop::xyz::SRGB_TO_XYZ_D65));
    rawler::imgop::matrix::pseudo_inverse(rgb2cam)
}

#[inline]
fn render<const N: usize>(tone: &ToneLut, m: &[[f32; N]; 3], p: &[f32; N], wb: &[f32; 4]) -> [u16; 4] {
    // white balance; every channel stops at the sensor's white so clipped areas stay neutral
    let mut c = [0.0f32; N];
    for i in 0..N {
        c[i] = (p[i] * wb[i]).clamp(0.0, 1.0);
    }
    let mut rgb = [0.0f32; 3];
    for (o, row) in rgb.iter_mut().zip(m.iter()) {
        *o = row.iter().zip(c.iter()).map(|(a, b)| a * b).sum::<f32>().clamp(0.0, 1.0);
    }
    let t = tone.rgb(rgb);
    [tone.encode(t[0]), tone.encode(t[1]), tone.encode(t[2]), u16::MAX]
}

/// The camera-like tone curve, sampled over linear 0…1, plus sRGB encoding.
struct ToneLut {
    curve: Vec<f32>,
    srgb: Vec<u16>,
}

/// Tone curve knots: log2(linear luminance) → sRGB-encoded output. Fitted to a Canon EOS R6 II
/// in-camera JPEG (Standard picture style) of the same frame; the toe is linear below −9.5 EV.
const KNOTS: [(f32, f32); 23] = [
    (-11.0, 0.0048),
    (-10.5, 0.0068),
    (-10.0, 0.0096),
    (-9.5, 0.0135),
    (-9.0, 0.0173),
    (-8.5, 0.0251),
    (-8.0, 0.0362),
    (-7.5, 0.0457),
    (-7.0, 0.0583),
    (-6.5, 0.0779),
    (-6.0, 0.1081),
    (-5.5, 0.1487),
    (-5.0, 0.2028),
    (-4.5, 0.2754),
    (-4.0, 0.3593),
    (-3.5, 0.4446),
    (-3.0, 0.5397),
    (-2.5, 0.6411),
    (-2.0, 0.7355),
    (-1.5, 0.8209),
    (-1.0, 0.8899),
    (-0.5, 0.9450),
    (0.0, 1.0),
];

const LUT_N: usize = 1 << 16;

impl ToneLut {
    fn new() -> ToneLut {
        let curve = (0..LUT_N)
            .map(|i| {
                let v = i as f32 / (LUT_N - 1) as f32;
                srgb_decode(tone_encoded(v))
            })
            .collect();
        let srgb = (0..LUT_N).map(|i| (srgb_encode(i as f32 / (LUT_N - 1) as f32) * 65535.0 + 0.5) as u16).collect();
        ToneLut { curve, srgb }
    }

    #[inline]
    fn apply(&self, v: f32) -> f32 { self.curve[(v.clamp(0.0, 1.0) * (LUT_N - 1) as f32 + 0.5) as usize] }

    #[inline]
    fn encode(&self, v: f32) -> u16 { self.srgb[(v.clamp(0.0, 1.0) * (LUT_N - 1) as f32 + 0.5) as usize] }

    /// Hue-preserving tone (DNG "RGBTone"): the curve on the largest and smallest channel, the
    /// middle one keeps its relative position between them.
    #[inline]
    fn rgb(&self, c: [f32; 3]) -> [f32; 3] {
        let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let (tmx, tmn) = (self.apply(mx), self.apply(mn));
        if mx - mn < 1e-7 {
            return [tmx; 3];
        }
        let k = (tmx - tmn) / (mx - mn);
        c.map(|v| tmn + (v - mn) * k)
    }
}

/// Encoded output of the tone curve for a linear input.
fn tone_encoded(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let x = v.log2();
    let (x0, y0) = KNOTS[0];
    if x <= x0 {
        // linear toe down to black
        return y0 * v / x0.exp2();
    }
    for w in KNOTS.windows(2) {
        let ((a, ya), (b, yb)) = (w[0], w[1]);
        if x <= b {
            let t = (x - a) / (b - a);
            return ya + (yb - ya) * t;
        }
    }
    1.0
}

fn srgb_encode(v: f32) -> f32 { if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } }

fn srgb_decode(v: f32) -> f32 { if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_curve_is_monotone_and_spans_black_to_white() {
        let t = ToneLut::new();
        let mut last = -1.0;
        for i in 0..LUT_N {
            let v = t.curve[i];
            assert!(v >= last, "not monotone at {i}");
            last = v;
        }
        assert_eq!(t.apply(0.0), 0.0);
        assert!((t.apply(1.0) - 1.0).abs() < 1e-4);
        // mid-grey (18 %) comes out brighter than plain sRGB, like a camera JPEG
        assert!(srgb_encode(t.apply(0.18)) > srgb_encode(0.18));
    }

    #[test]
    fn clipped_highlights_stay_neutral() {
        let t = ToneLut::new();
        let m = cam_to_srgb::<3>(&[[0.9539, -0.2795, -0.1224], [-0.4175, 1.1998, 0.2458], [-0.0465, 0.1755, 0.6048], [0.0; 3]]);
        let wb = [1.865, 1.0, 1.526, 1.0];
        // a fully blown sensor pixel
        let px = render(&t, &m, &[1.0, 1.0, 1.0], &wb);
        assert!(px[0].abs_diff(px[1]) < 200 && px[1].abs_diff(px[2]) < 200, "{px:?}");
        assert!(px[1] > 65000);
    }
}
