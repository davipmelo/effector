//! Import of one photo into an album (1.0): metadata (EXIF) and light previews, without
//! developing the file. RAW files give their embedded JPEG (the camera's own rendering, read in a
//! few milliseconds from the mmapped file); JPEGs are decoded at a reduced DCT scale; everything
//! else goes through the normal decoder. The previews are what the Gallery and the Lab show while
//! the real image loads, so a 5000-photo album never touches the originals just to browse.

use std::path::Path;
use std::sync::Arc;

use image::{DynamicImage, RgbaImage};
use serde::{Deserialize, Serialize};

/// Long side of the big preview (loupe, Lab placeholder, edited previews).
pub const PREVIEW_SIDE: u32 = 2048;
/// Long side of the grid thumbnail.
pub const THUMB_SIDE: u32 = 440;

/// What the Gallery knows about a photo (kept in the album, so sorting / filtering never reads files).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PhotoMeta {
    /// Full image size, already rotated by the EXIF orientation (0 = unknown yet).
    pub width: u32,
    pub height: u32,
    /// Capture time as naive local seconds (see `naive_secs`), 0 = unknown.
    pub taken: i64,
    pub camera: String,
    pub lens: String,
    pub iso: u32,
    /// f-number (2.8 = f/2.8), 0 = unknown.
    pub aperture: f32,
    /// Exposure time in seconds, 0 = unknown.
    pub shutter: f32,
    /// Focal length in mm, 0 = unknown.
    pub focal: f32,
    /// Exposure compensation (EV).
    pub bias: f32,
}

impl PhotoMeta {
    pub fn orientation(&self) -> Orientation {
        if self.width == 0 || self.height == 0 {
            Orientation::Unknown
        } else if self.width > self.height {
            Orientation::Landscape
        } else if self.height > self.width {
            Orientation::Portrait
        } else {
            Orientation::Square
        }
    }
    pub fn shutter_text(&self) -> String {
        let s = self.shutter;
        if s <= 0.0 {
            String::new()
        } else if s >= 0.5 {
            let r = (s * 10.0).round() / 10.0;
            if (r - r.round()).abs() < 0.05 { format!("{}\"", r.round() as i64) } else { format!("{r:.1}\"") }
        } else {
            format!("1/{}", (1.0 / s).round() as i64)
        }
    }
    pub fn aperture_text(&self) -> String {
        if self.aperture <= 0.0 {
            String::new()
        } else if (self.aperture - self.aperture.round()).abs() < 0.05 {
            format!("f/{}", self.aperture.round() as i64)
        } else {
            format!("f/{:.1}", self.aperture)
        }
    }
    pub fn focal_text(&self) -> String { if self.focal <= 0.0 { String::new() } else { format!("{} mm", self.focal.round() as i64) } }
    pub fn iso_text(&self) -> String { if self.iso == 0 { String::new() } else { format!("ISO {}", self.iso) } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Orientation {
    Landscape,
    Portrait,
    Square,
    Unknown,
}

pub struct Ingested {
    pub meta: PhotoMeta,
    pub preview: RgbaImage,
    pub thumb: RgbaImage,
}

/// Files that are never photos even with a photo extension: macOS AppleDouble (`._x.CR3`),
/// Finder / Explorer metadata.
pub fn is_junk(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("._") || n == ".ds_store" || n == "thumbs.db" || n == "desktop.ini" || n.starts_with('~')
}

pub fn is_photo_path(p: &Path) -> bool {
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if is_junk(&name) {
        return false;
    }
    p.extension().map(|e| crate::imageio::is_image_ext(&e.to_string_lossy())).unwrap_or(false)
}

/// Every photo under the given files / folders (folders are walked recursively), sorted by path.
pub fn collect_photos(paths: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name.ends_with(".lrdata") || name.ends_with(" Previews") || name.ends_with(" Backups") {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => walk(&p, out),
                Ok(_) if is_photo_path(&p) => out.push(p),
                _ => {}
            }
        }
    }
    for p in paths {
        if p.is_dir() {
            walk(p, &mut out);
        } else if is_photo_path(p) {
            out.push(p.clone());
        }
    }
    out
}

pub fn ingest(path: &Path) -> Result<Ingested, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if crate::imageio::is_raw_ext(&ext) {
        if let Ok(r) = ingest_raw(path) {
            return Ok(r);
        }
    }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut meta = exif_meta(&data);
    let img = if ext == "jpg" || ext == "jpeg" {
        match decode_jpeg_scaled(&data, PREVIEW_SIDE) {
            Some(i) => i,
            None => decode_any(data, path)?,
        }
    } else {
        decode_any(data, path)?
    };
    if meta.width == 0 {
        meta.width = img.width();
        meta.height = img.height();
    }
    Ok(finish(meta, img))
}

/// The biggest picture available without developing: the embedded full-size JPEG of a RAW, or the
/// decoded file (loupe at 100 %).
pub fn full_picture(path: &Path) -> Option<RgbaImage> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if crate::imageio::is_raw_ext(&ext) {
        let src = rawler::rawsource::RawSource::new(path).ok()?;
        let params = rawler::decoders::RawDecodeParams::default();
        let decoder = rawler::get_decoder(&src).ok()?;
        let orientation = decoder.raw_metadata(&src, &params).ok().and_then(|m| m.exif.orientation).unwrap_or(1);
        let mut img = decoder.full_image(&src, &params).ok().flatten().or_else(|| decoder.preview_image(&src, &params).ok().flatten())?;
        if let Some(o) = image::metadata::Orientation::from_exif(orientation as u8) {
            img.apply_orientation(o);
        }
        return Some(img.to_rgba8());
    }
    let data = std::fs::read(path).ok()?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let s = crate::imageio::SourceImage::load_data(Arc::new(data), &name).ok()?;
    let (px, w, h) = s.rgba8_thumbnail(16384);
    RgbaImage::from_raw(w as u32, h as u32, px)
}

fn finish(meta: PhotoMeta, img: RgbaImage) -> Ingested {
    let preview = downscale(&img, PREVIEW_SIDE);
    let thumb = downscale(&preview, THUMB_SIDE);
    Ingested { meta, preview, thumb }
}

fn decode_any(data: Vec<u8>, path: &Path) -> Result<RgbaImage, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let s = crate::imageio::SourceImage::load_data(Arc::new(data), &name)?;
    let (px, w, h) = s.rgba8_thumbnail(PREVIEW_SIDE as usize * 2);
    RgbaImage::from_raw(w as u32, h as u32, px).ok_or_else(|| "decode failed".to_string())
}

/// The RAW's embedded JPEG (largest one) + the metadata rawler reads.
fn ingest_raw(path: &Path) -> Result<Ingested, String> {
    let src = rawler::rawsource::RawSource::new(path).map_err(|e| e.to_string())?;
    let params = rawler::decoders::RawDecodeParams::default();
    let decoder = rawler::get_decoder(&src).map_err(|e| e.to_string())?;
    let md = decoder.raw_metadata(&src, &params).ok();
    let mut meta = md.as_ref().map(raw_meta).unwrap_or_default();
    let orientation = md.as_ref().and_then(|m| m.exif.orientation).unwrap_or(1);
    // CR3: the full-size JPEG sits at the start of the media data; decoding it at a reduced DCT
    // scale is several times faster than decoding all 24 MP
    if path.extension().map(|e| e.eq_ignore_ascii_case("cr3")).unwrap_or(false) {
        if let Some(jpeg) = cr3_full_jpeg(path) {
            if let Some(mut img) = decode_jpeg_scaled_raw(&jpeg, PREVIEW_SIDE) {
                if meta.width == 0 {
                    meta.width = img.1;
                    meta.height = img.2;
                }
                if matches!(orientation, 5..=8) {
                    std::mem::swap(&mut meta.width, &mut meta.height);
                }
                let mut d = DynamicImage::ImageRgba8(std::mem::take(&mut img.0));
                if let Some(o) = image::metadata::Orientation::from_exif(orientation as u8) {
                    d.apply_orientation(o);
                }
                return Ok(finish(meta, d.to_rgba8()));
            }
        }
    }
    let img = decoder
        .preview_image(&src, &params)
        .ok()
        .flatten()
        .or_else(|| decoder.full_image(&src, &params).ok().flatten())
        .or_else(|| decoder.thumbnail_image(&src, &params).ok().flatten());
    let mut img: DynamicImage = match img {
        Some(i) => i,
        None => {
            // no usable embedded preview: develop the file (slow, but only once)
            drop(decoder);
            drop(src);
            let data = Arc::new(std::fs::read(path).map_err(|e| e.to_string())?);
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let s = crate::raw::decode(&data, &name)?;
            let (px, w, h) = s.rgba8_thumbnail(PREVIEW_SIDE as usize * 2);
            if meta.width == 0 {
                meta.width = s.width as u32;
                meta.height = s.height as u32;
            }
            let img = RgbaImage::from_raw(w as u32, h as u32, px).ok_or("decode failed")?;
            return Ok(finish(meta, img));
        }
    };
    if let Some(o) = image::metadata::Orientation::from_exif(orientation as u8) {
        img.apply_orientation(o);
    }
    if meta.width == 0 {
        meta.width = img.width();
        meta.height = img.height();
    }
    let rgba = match img {
        DynamicImage::ImageRgba8(i) => i,
        other => other.to_rgba8(),
    };
    Ok(finish(meta, rgba))
}

fn rat(r: &rawler::formats::tiff::Rational) -> f32 { if r.d == 0 { 0.0 } else { r.n as f32 / r.d as f32 } }
fn srat(r: &rawler::formats::tiff::SRational) -> f32 { if r.d == 0 { 0.0 } else { r.n as f32 / r.d as f32 } }

fn raw_meta(m: &rawler::decoders::RawMetadata) -> PhotoMeta {
    let e = &m.exif;
    let camera = clean_camera(&m.make, &m.model);
    let lens = e.lens_model.clone().or_else(|| m.lens.as_ref().map(|l| format!("{} {}", l.lens_make, l.lens_model).trim().to_string())).unwrap_or_default();
    let taken = e.date_time_original.as_deref().or(e.create_date.as_deref()).and_then(parse_exif_date).unwrap_or(0);
    PhotoMeta {
        width: 0,
        height: 0,
        taken,
        camera,
        lens: lens.trim().to_string(),
        iso: e.iso_speed_ratings.map(|v| v as u32).or(e.iso_speed).or(e.recommended_exposure_index).unwrap_or(0),
        aperture: e.fnumber.as_ref().map(rat).unwrap_or(0.0),
        shutter: e.exposure_time.as_ref().map(rat).unwrap_or(0.0),
        focal: e.focal_length.as_ref().map(rat).unwrap_or(0.0),
        bias: e.exposure_bias.as_ref().map(srat).unwrap_or(0.0),
    }
}

/// "Canon" + "Canon EOS R6m2" → "Canon EOS R6m2" (no doubled maker).
pub fn clean_camera(make: &str, model: &str) -> String {
    let make = make.trim().trim_end_matches('\0');
    let model = model.trim().trim_end_matches('\0');
    let short = make.split_whitespace().next().unwrap_or("");
    if model.is_empty() {
        return make.to_string();
    }
    if !short.is_empty() && model.to_lowercase().starts_with(&short.to_lowercase()) {
        model.to_string()
    } else if short.is_empty() {
        model.to_string()
    } else {
        format!("{short} {model}")
    }
}

/// "YYYY:MM:DD HH:MM:SS" → naive seconds.
pub fn parse_exif_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let n = |a: usize, b: usize| s.get(a..b).and_then(|x| x.trim().parse::<i64>().ok());
    let (y, mo, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    if y < 1900 || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    Some(naive_secs(y, mo, d, n(11, 13).unwrap_or(0), n(14, 16).unwrap_or(0), n(17, 19).unwrap_or(0)))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn naive_secs(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 { days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + s }

/// Naive seconds → (year, month, day, hour, minute, second).
pub fn civil(secs: i64) -> (i32, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32;
    (y, m, d, (rem / 3600) as u32, ((rem % 3600) / 60) as u32, (rem % 60) as u32)
}

/// Current local time as naive seconds (import time, backup names).
pub fn now_secs() -> i64 {
    let t = crate::export::local_now();
    naive_secs(t.year as i64, t.month as i64, t.day as i64, t.hour as i64, t.minute as i64, t.second as i64)
}

// MARK: - JPEG

/// Decodes a JPEG at the smallest DCT scale that still gives `side` px on the long side, with
/// EXIF orientation and ICC → sRGB.
fn decode_jpeg_scaled(data: &[u8], side: u32) -> Option<RgbaImage> {
    let mut dec = jpeg_decoder::Decoder::new(std::io::Cursor::new(data));
    dec.read_info().ok()?;
    let info = dec.info()?;
    let (w0, h0) = (info.width as u32, info.height as u32);
    let long = w0.max(h0).max(1);
    let target = side.min(long);
    let (tw, th) = ((w0 as u64 * target as u64 / long as u64) as u16, (h0 as u64 * target as u64 / long as u64) as u16);
    dec.scale(tw.max(1), th.max(1)).ok()?;
    let px = dec.decode().ok()?;
    let info = dec.info()?;
    let (w, h) = (info.width as u32, info.height as u32);
    let rgba: Vec<u8> = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        jpeg_decoder::PixelFormat::L16 => px.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], 255]).collect(),
        jpeg_decoder::PixelFormat::CMYK32 => px
            .chunks_exact(4)
            .flat_map(|p| {
                let k = 255 - p[3] as u32;
                let f = |c: u8| ((255 - c as u32) * k / 255) as u8;
                [f(p[0]), f(p[1]), f(p[2]), 255]
            })
            .collect(),
    };
    let mut img = RgbaImage::from_raw(w, h, rgba)?;
    if let Some(icc) = dec.icc_profile() {
        if let Some(src) = qcms::Profile::new_from_slice(&icc, false) {
            let mut dst = qcms::Profile::new_sRGB();
            dst.precache_output_transform();
            if let Some(xf) = qcms::Transform::new(&src, &dst, qcms::DataType::RGBA8, qcms::Intent::Perceptual) {
                xf.apply(&mut img);
            }
        }
    }
    let o = exif_orientation(data);
    let mut d = DynamicImage::ImageRgba8(img);
    if let Some(o) = image::metadata::Orientation::from_exif(o) {
        d.apply_orientation(o);
    }
    Some(d.to_rgba8())
}

/// Like `decode_jpeg_scaled` without EXIF / ICC (embedded RAW previews are sRGB); also returns the
/// full size of the JPEG.
fn decode_jpeg_scaled_raw(data: &[u8], side: u32) -> Option<(RgbaImage, u32, u32)> {
    let mut dec = jpeg_decoder::Decoder::new(std::io::Cursor::new(data));
    dec.read_info().ok()?;
    let info = dec.info()?;
    let (w0, h0) = (info.width as u32, info.height as u32);
    let long = w0.max(h0).max(1);
    let target = side.min(long);
    dec.scale((w0 as u64 * target as u64 / long as u64).max(1) as u16, (h0 as u64 * target as u64 / long as u64).max(1) as u16).ok()?;
    let px = dec.decode().ok()?;
    let info = dec.info()?;
    let rgba: Vec<u8> = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        _ => return None,
    };
    Some((RgbaImage::from_raw(info.width as u32, info.height as u32, rgba)?, w0, h0))
}

/// Bytes of the full-size JPEG of a CR3: first sample of the first track (ISO BMFF: moov → trak →
/// mdia → minf → stbl → stsz / co64). Reads only the box headers and the JPEG itself.
pub fn cr3_full_jpeg(path: &Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    // top level: find moov
    let mut pos = 0u64;
    let mut moov: Option<(u64, u64)> = None;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8]).ok()?;
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let mut hdr = 8;
        if size == 1 {
            f.read_exact(&mut h[8..16]).ok()?;
            size = u64::from_be_bytes(h[8..16].try_into().ok()?);
            hdr = 16;
        }
        if size < hdr {
            return None;
        }
        if &h[4..8] == b"moov" {
            moov = Some((pos + hdr, size - hdr));
            break;
        }
        pos += size;
    }
    let (mstart, msize) = moov?;
    if msize > 8 << 20 {
        return None;
    }
    let mut m = vec![0u8; msize as usize];
    f.seek(SeekFrom::Start(mstart)).ok()?;
    f.read_exact(&mut m).ok()?;
    fn child<'a>(b: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
        let mut i = 0usize;
        while i + 8 <= b.len() {
            let size = u32::from_be_bytes(b[i..i + 4].try_into().ok()?) as usize;
            if size < 8 || i + size > b.len() {
                return None;
            }
            if &b[i + 4..i + 8] == name {
                return Some(&b[i + 8..i + size]);
            }
            i += size;
        }
        None
    }
    let trak = child(&m, b"trak")?;
    let stbl = child(child(child(trak, b"mdia")?, b"minf")?, b"stbl")?;
    let stsz = child(stbl, b"stsz")?;
    let fixed = u32::from_be_bytes(stsz.get(4..8)?.try_into().ok()?) as u64;
    let size = if fixed != 0 { fixed } else { u32::from_be_bytes(stsz.get(12..16)?.try_into().ok()?) as u64 };
    let offset = if let Some(co) = child(stbl, b"co64") {
        u64::from_be_bytes(co.get(8..16)?.try_into().ok()?)
    } else {
        u32::from_be_bytes(child(stbl, b"stco")?.get(8..12)?.try_into().ok()?) as u64
    };
    if size == 0 || size > 64 << 20 || offset + size > len {
        return None;
    }
    let mut jpeg = vec![0u8; size as usize];
    f.seek(SeekFrom::Start(offset)).ok()?;
    f.read_exact(&mut jpeg).ok()?;
    (jpeg.len() > 4 && jpeg[0] == 0xFF && jpeg[1] == 0xD8).then_some(jpeg)
}

// MARK: - Resizing

/// Fast high-quality shrink (SIMD Lanczos, `fast_image_resize`); falls back to a box + triangle
/// filter if the buffer cannot be used directly.
pub fn downscale(img: &RgbaImage, side: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let long = w.max(h);
    if long <= side {
        return img.clone();
    }
    let s = side as f64 / long as f64;
    let (tw, th) = (((w as f64 * s).round() as u32).max(1), ((h as f64 * s).round() as u32).max(1));
    use fast_image_resize as fr;
    if let Ok(src) = fr::images::ImageRef::new(w, h, img.as_raw(), fr::PixelType::U8x4) {
        let mut dst = fr::images::Image::new(tw, th, fr::PixelType::U8x4);
        let opts = fr::ResizeOptions::new().resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3)).use_alpha(false);
        if fr::Resizer::new().resize(&src, &mut dst, &opts).is_ok() {
            if let Some(out) = RgbaImage::from_raw(tw, th, dst.into_vec()) {
                return out;
            }
        }
    }
    let k = (long / side).max(1);
    let base = if k >= 2 { box_reduce(img, k) } else { img.clone() };
    if base.dimensions() == (tw, th) {
        return base;
    }
    image::imageops::resize(&base, tw, th, image::imageops::FilterType::Triangle)
}

fn box_reduce(img: &RgbaImage, k: u32) -> RgbaImage {
    use rayon::prelude::*;
    let (w, h) = img.dimensions();
    let (nw, nh) = ((w / k).max(1), (h / k).max(1));
    let src = img.as_raw();
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    out.par_chunks_mut((nw * 4) as usize).enumerate().for_each(|(y, row)| {
        let y0 = y as u32 * k;
        for x in 0..nw {
            let x0 = x * k;
            let mut acc = [0u32; 4];
            for yy in y0..(y0 + k).min(h) {
                let line = (yy * w * 4) as usize;
                for xx in x0..(x0 + k).min(w) {
                    let i = line + (xx * 4) as usize;
                    acc[0] += src[i] as u32;
                    acc[1] += src[i + 1] as u32;
                    acc[2] += src[i + 2] as u32;
                    acc[3] += src[i + 3] as u32;
                }
            }
            let n = k * k;
            let o = (x * 4) as usize;
            for c in 0..4 {
                row[o + c] = (acc[c] / n) as u8;
            }
        }
    });
    RgbaImage::from_raw(nw, nh, out).unwrap()
}

pub fn encode_jpeg(img: &RgbaImage, quality: u8) -> Vec<u8> {
    let rgb: Vec<u8> = img.as_raw().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = vec![];
    let enc = jpeg_encoder::Encoder::new(&mut out, quality);
    let _ = enc.encode(&rgb, img.width() as u16, img.height() as u16, jpeg_encoder::ColorType::Rgb);
    out
}

/// Decodes a cached preview / thumbnail JPEG.
pub fn decode_cached(path: &Path) -> Option<RgbaImage> {
    let data = std::fs::read(path).ok()?;
    let mut dec = jpeg_decoder::Decoder::new(std::io::Cursor::new(&data));
    let px = dec.decode().ok()?;
    let info = dec.info()?;
    let rgba: Vec<u8> = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        _ => return image::load_from_memory(&data).ok().map(|i| i.to_rgba8()),
    };
    RgbaImage::from_raw(info.width as u32, info.height as u32, rgba)
}

// MARK: - EXIF (JPEG / TIFF / HEIC / PNG / WebP)

fn find(h: &[u8], n: &[u8]) -> Option<usize> { h.windows(n.len()).position(|w| w == n) }

/// The TIFF block holding the EXIF of a file.
fn tiff_block(data: &[u8]) -> Option<&[u8]> {
    if data.len() > 8 && (&data[..4] == b"II*\0" || &data[..4] == b"MM\0*") {
        return Some(data);
    }
    let hay = &data[..data.len().min(1 << 20)];
    if let Some(p) = find(hay, b"Exif\0\0") {
        return data.get(p + 6..);
    }
    if let Some(p) = find(hay, b"eXIf") {
        return data.get(p + 4..);
    }
    None
}

fn exif_orientation(data: &[u8]) -> u8 {
    let Some(t) = tiff_block(data) else { return 1 };
    let tags = read_tags(t);
    tags.orientation.unwrap_or(1) as u8
}

pub fn exif_meta(data: &[u8]) -> PhotoMeta {
    let Some(t) = tiff_block(data) else { return PhotoMeta::default() };
    let tags = read_tags(t);
    let (mut w, mut h) = (tags.width, tags.height);
    if matches!(tags.orientation, Some(5..=8)) {
        std::mem::swap(&mut w, &mut h);
    }
    PhotoMeta {
        width: w,
        height: h,
        taken: tags.taken.as_deref().and_then(parse_exif_date).unwrap_or(0),
        camera: clean_camera(&tags.make, &tags.model),
        lens: tags.lens.trim().to_string(),
        iso: tags.iso,
        aperture: tags.fnumber,
        shutter: tags.exposure,
        focal: tags.focal,
        bias: tags.bias,
    }
}

#[derive(Default)]
struct Tags {
    make: String,
    model: String,
    lens: String,
    taken: Option<String>,
    orientation: Option<u16>,
    iso: u32,
    fnumber: f32,
    exposure: f32,
    focal: f32,
    bias: f32,
    width: u32,
    height: u32,
}

fn read_tags(t: &[u8]) -> Tags {
    let mut out = Tags::default();
    if t.len() < 8 {
        return out;
    }
    let le = match &t[..2] {
        b"II" => true,
        b"MM" => false,
        _ => return out,
    };
    let u16_at = |o: usize| -> Option<u16> {
        let b = t.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let u32_at = |o: usize| -> Option<u32> {
        let b = t.get(o..o + 4)?;
        Some(if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) })
    };
    let read_ifd = |off: usize| -> Vec<(u16, u16, u32, usize)> {
        let Some(n) = u16_at(off) else { return vec![] };
        let n = n as usize;
        if n > 1000 {
            return vec![];
        }
        (0..n)
            .filter_map(|k| {
                let e = off + 2 + k * 12;
                Some((u16_at(e)?, u16_at(e + 2)?, u32_at(e + 4)?, e + 8))
            })
            .collect()
    };
    let ascii = |count: u32, field: usize| -> String {
        let len = count as usize;
        let off = if len <= 4 { field } else { u32_at(field).unwrap_or(0) as usize };
        t.get(off..off + len.min(128)).map(|b| String::from_utf8_lossy(b).trim_end_matches('\0').trim().to_string()).unwrap_or_default()
    };
    let rational = |typ: u16, field: usize| -> f32 {
        let Some(off) = u32_at(field) else { return 0.0 };
        let off = off as usize;
        match (u32_at(off), u32_at(off + 4)) {
            (Some(n), Some(d)) if d != 0 => {
                if typ == 10 { (n as i32) as f32 / (d as i32) as f32 } else { n as f32 / d as f32 }
            }
            _ => 0.0,
        }
    };
    let int = |typ: u16, field: usize| -> u32 {
        match typ {
            3 => u16_at(field).unwrap_or(0) as u32,
            4 => u32_at(field).unwrap_or(0),
            _ => 0,
        }
    };
    let Some(first) = u32_at(4) else { return out };
    let ifd0 = read_ifd(first as usize);
    let mut exif_ifd = None;
    for &(tag, typ, count, field) in &ifd0 {
        match tag {
            0x010F => out.make = ascii(count, field),
            0x0110 => out.model = ascii(count, field),
            0x0112 => out.orientation = u16_at(field),
            0x0132 if out.taken.is_none() => out.taken = Some(ascii(count, field)),
            0x0100 => out.width = int(typ, field),
            0x0101 => out.height = int(typ, field),
            0x8769 => exif_ifd = u32_at(field),
            _ => {}
        }
    }
    if let Some(off) = exif_ifd {
        for (tag, typ, count, field) in read_ifd(off as usize) {
            match tag {
                0x9003 => out.taken = Some(ascii(count, field)),
                0x829A => out.exposure = rational(typ, field),
                0x829D => out.fnumber = rational(typ, field),
                0x8827 => out.iso = int(typ, field),
                0x920A => out.focal = rational(typ, field),
                0x9204 => out.bias = rational(typ, field),
                0xA434 => out.lens = ascii(count, field),
                0xA002 => out.width = int(typ, field).max(out.width),
                0xA003 => out.height = int(typ, field).max(out.height),
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        let s = parse_exif_date("2026:08:21 09:41:07").unwrap();
        assert_eq!(civil(s), (2026, 8, 21, 9, 41, 7));
        assert!(parse_exif_date("0000:00:00 00:00:00").is_none());
    }

    #[test]
    fn junk_files_are_skipped() {
        assert!(is_junk("._R62_0001.CR3"));
        assert!(is_junk(".DS_Store"));
        assert!(!is_photo_path(Path::new("x/._R62_0001.CR3")));
        assert!(is_photo_path(Path::new("x/R62_0001.CR3")));
    }

    #[test]
    fn camera_names() {
        assert_eq!(clean_camera("Canon", "Canon EOS R6m2"), "Canon EOS R6m2");
        assert_eq!(clean_camera("NIKON CORPORATION", "Z 6_2"), "NIKON Z 6_2");
        assert_eq!(clean_camera("FUJIFILM", "X-T4"), "FUJIFILM X-T4");
    }
}
