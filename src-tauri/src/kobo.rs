//! Kobo page pipeline (ported from the Python app): crop -> split spreads -> grayscale -> fit to screen -> JPEG.
use crate::model::Res;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageReader, Luma, Rgb, RgbImage, GrayImage};
use serde::Serialize;
use std::io::Cursor;

pub struct Device {
    pub id: &'static str,
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
}

/// Kobo screen sizes in px, from KCC's device table (carried over from the Python app); verify on new models.
pub const DEVICES: &[Device] = &[
    Device { id: "nia", name: "Nia", width: 758, height: 1024 },
    Device { id: "clara", name: "Clara HD / 2E / BW / Colour", width: 1072, height: 1448 },
    Device { id: "libra", name: "Libra H2O / 2 / Colour", width: 1264, height: 1680 },
    Device { id: "elipsa", name: "Elipsa / Elipsa 2E / Aura ONE", width: 1404, height: 1872 },
    Device { id: "sage", name: "Sage / Forma", width: 1440, height: 1920 },
];

#[derive(Serialize)]
pub struct DeviceInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
}

pub fn device_infos() -> Vec<DeviceInfo> {
    DEVICES.iter().map(|d| DeviceInfo { id: d.id, name: d.name, width: d.width, height: d.height }).collect()
}

pub fn find_device(id: &str) -> Option<&'static Device> {
    DEVICES.iter().find(|d| d.id == id)
}

#[derive(Clone, Debug)]
pub struct Opts {
    pub width: u32,
    pub height: u32,
    pub grayscale: bool,
    pub split: bool,
    pub crop: bool,
    pub rtl: bool,
    pub quality: u8,
}

const CROP_TOLERANCE: i16 = 25;

/// Trim margins painted in the corner pixel's colour. Full-bleed pages (kept area < 50%) are left alone.
pub fn crop_margins(im: &DynamicImage) -> DynamicImage {
    let g = im.to_luma8();
    let (w, h) = g.dimensions();
    if w == 0 || h == 0 {
        return im.clone();
    }
    let bg = g.get_pixel(0, 0)[0] as i16;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, p) in g.enumerate_pixels() {
        if (p[0] as i16 - bg).abs() > CROP_TOLERANCE {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    if x1 <= x0 || y1 <= y0 || (x1 - x0) as u64 * (y1 - y0) as u64 * 2 < w as u64 * h as u64 {
        return im.clone();
    }
    im.crop_imm(x0, y0, x1 - x0, y1 - y0)
}

/// Scale to fit inside the screen, centred on white (PIL `ImageOps.pad`).
fn fit(im: &DynamicImage, o: &Opts) -> DynamicImage {
    let (iw, ih) = im.dimensions();
    let s = (o.width as f64 / iw as f64).min(o.height as f64 / ih as f64);
    let nw = ((iw as f64 * s).round() as u32).clamp(1, o.width);
    let nh = ((ih as f64 * s).round() as u32).clamp(1, o.height);
    let (x, y) = (((o.width - nw) / 2) as i64, ((o.height - nh) / 2) as i64);
    if o.grayscale {
        let small = imageops::resize(&im.to_luma8(), nw, nh, FilterType::Triangle);
        let mut canvas = GrayImage::from_pixel(o.width, o.height, Luma([255]));
        imageops::overlay(&mut canvas, &small, x, y);
        DynamicImage::ImageLuma8(canvas)
    } else {
        let small = imageops::resize(&im.to_rgb8(), nw, nh, FilterType::Triangle);
        let mut canvas = RgbImage::from_pixel(o.width, o.height, Rgb([255, 255, 255]));
        imageops::overlay(&mut canvas, &small, x, y);
        DynamicImage::ImageRgb8(canvas)
    }
}

fn jpeg(im: &DynamicImage, quality: u8) -> Res<Vec<u8>> {
    crate::timing::time("page jpeg encode", || {
        let mut buf = Vec::new();
        JpegEncoder::new_with_quality(&mut buf, quality).encode_image(im).map_err(|e| format!("JPEG encode failed: {e}"))?;
        Ok(buf)
    })
}

/// Re-encode any supported image as JPEG (used for the series cover).
pub fn to_jpeg(data: &[u8]) -> Res<Vec<u8>> {
    let im = image::load_from_memory(data).map_err(|e| format!("Could not decode cover image: {e}"))?;
    jpeg(&DynamicImage::ImageRgb8(im.to_rgb8()), 90)
}

/// Source image bytes -> JPEG pages (two when a landscape spread is split).
pub fn process_page(data: &[u8], o: &Opts, allow_split: bool) -> Res<Vec<Vec<u8>>> {
    let bad = |e: image::ImageError| format!("Could not decode a page image ({e}); the source may have served a broken or unsupported file.");
    let t = std::time::Instant::now();
    let mut dec = ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|e| e.to_string())?.into_decoder().map_err(bad)?;
    let orientation = dec.orientation().ok();
    let mut im = DynamicImage::from_decoder(dec).map_err(bad)?;
    if let Some(or) = orientation {
        im.apply_orientation(or);
    }
    crate::timing::add("page decode", t.elapsed(), data.len() as u64);
    if o.crop {
        im = crate::timing::time("page crop", || crop_margins(&im));
    }
    let (w, h) = im.dimensions();
    if o.split && allow_split && w > h {
        let half = w / 2;
        let mut parts = [im.crop_imm(0, 0, half, h), im.crop_imm(half, 0, w - half, h)];
        if o.rtl {
            parts.reverse();
        }
        return parts.iter().map(|p| jpeg(&crate::timing::time("page resize+gray", || fit(p, o)), o.quality)).collect();
    }
    Ok(vec![jpeg(&crate::timing::time("page resize+gray", || fit(&im, o)), o.quality)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> Opts {
        Opts { width: 100, height: 160, grayscale: true, split: true, crop: false, rtl: true, quality: 80 }
    }

    fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let im = RgbImage::from_fn(w, h, |x, y| Rgb(f(x, y)));
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(im).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn dims(jpg: &[u8]) -> (u32, u32) {
        image::load_from_memory(jpg).unwrap().dimensions()
    }

    #[test]
    fn portrait_fits_screen_in_gray() {
        let out = process_page(&png(50, 50, |_, _| [200, 10, 10]), &opts(), true).unwrap();
        assert_eq!(out.len(), 1);
        let im = image::load_from_memory(&out[0]).unwrap();
        assert_eq!(im.dimensions(), (100, 160));
        let p = im.to_rgb8().get_pixel(50, 80).0;
        assert!(p[0].abs_diff(p[1]) < 3 && p[1].abs_diff(p[2]) < 3, "not gray: {p:?}");
    }

    #[test]
    fn spread_splits_right_to_left() {
        // left half black, right half white
        let data = png(200, 100, |x, _| if x < 100 { [0; 3] } else { [255; 3] });
        let out = process_page(&data, &opts(), true).unwrap();
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|p| dims(p) == (100, 160)));
        // RTL: first page is the right (white) half
        let first = image::load_from_memory(&out[0]).unwrap().to_luma8();
        assert!(first.get_pixel(50, 80)[0] > 200);
        let second = image::load_from_memory(&out[1]).unwrap().to_luma8();
        assert!(second.get_pixel(50, 80)[0] < 50);
        // cover / split disabled keeps it whole
        assert_eq!(process_page(&data, &opts(), false).unwrap().len(), 1);
    }

    #[test]
    fn crops_uniform_margin_but_not_full_bleed() {
        let framed = image::load_from_memory(&png(100, 100, |x, y| if (10..90).contains(&x) && (10..90).contains(&y) { [0; 3] } else { [255; 3] })).unwrap();
        assert_eq!(crop_margins(&framed).dimensions(), (80, 80));
        let tiny = image::load_from_memory(&png(100, 100, |x, y| if x < 10 && y < 10 { [0; 3] } else { [255; 3] })).unwrap();
        assert_eq!(crop_margins(&tiny).dimensions(), (100, 100)); // kept area < 50%
    }

    #[test]
    fn rejects_garbage() {
        assert!(process_page(b"not an image", &opts(), true).is_err());
    }

    #[test]
    fn device_table_has_clara() {
        assert_eq!(find_device("clara").map(|d| (d.width, d.height)), Some((1072, 1448)));
        assert!(find_device("nope").is_none());
    }
}
