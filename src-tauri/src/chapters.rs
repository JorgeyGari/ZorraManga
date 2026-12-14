//! Chapter starts of a volume that came without a table of contents (Eurocomics books).
use crate::download::same_volume;
use crate::metadata::Metadata;
use crate::model::{Res, SourceMatch};
use crate::sources::{mangadex::MangaDex, sort_chapters, Source};
use futures_util::{future::join_all, stream, StreamExt};
use image::{imageops, GrayImage};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// A chapter opens at `page` (0-based index in the extracted pages).
#[derive(Debug, PartialEq)]
pub struct Start {
    pub page: usize,
    pub number: String,
}

/// Max differing bits (of 64) for two pages to count as the same art. Unrelated pages differ by ~32.
const MAX_DIST: u32 = 14;
/// Reference pages per chapter: the first one may be a credit page that the book does not have.
const REF_PAGES: usize = 2;

fn trim_margins(img: &GrayImage) -> GrayImage {
    let (w, h) = img.dimensions();
    let px = |x, y| img.get_pixel(x, y)[0] as i32;
    let bg = (px(0, 0) + px(w - 1, 0) + px(0, h - 1) + px(w - 1, h - 1)) / 4;
    let ink = |x, y| (px(x, y) - bg).abs() > 40;
    let rows: Vec<u32> = (0..h).filter(|&y| (0..w).filter(|&x| ink(x, y)).count() as u32 * 50 > w).collect();
    let cols: Vec<u32> = (0..w).filter(|&x| (0..h).filter(|&y| ink(x, y)).count() as u32 * 50 > h).collect();
    match (rows.first(), rows.last(), cols.first(), cols.last()) {
        (Some(&y0), Some(&y1), Some(&x0), Some(&x1)) => imageops::crop_imm(img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image(),
        _ => img.clone(),
    }
}

/// 64-bit difference hash of the page content; scans and books differ in margins, so those are cut first.
pub fn dhash(bytes: &[u8]) -> Option<u64> {
    let img = image::load_from_memory(bytes).ok()?.thumbnail(256, 256).to_luma8();
    let small = imageops::resize(&trim_margins(&img), 9, 8, imageops::FilterType::Triangle);
    let mut h = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            h = h << 1 | (small.get_pixel(x, y)[0] > small.get_pixel(x + 1, y)[0]) as u64;
        }
    }
    Some(h)
}

fn dist(a: Option<u64>, b: u64) -> u32 {
    a.map_or(64, |a| (a ^ b).count_ones())
}

/// First page of every chapter, given the hashes of its first reference pages. `None` unless every chapter
/// is found and the starts rise strictly (a wrong series or a different cut of the book shows up here).
pub fn locate(pages: &[Option<u64>], chapters: &[Vec<u64>]) -> Option<Vec<usize>> {
    let mut out: Vec<usize> = Vec::new();
    for hs in chapters {
        let best = hs.iter().filter_map(|&h| pages.iter().enumerate().map(|(j, &p)| (dist(p, h), j)).min()).find(|&(d, _)| d <= MAX_DIST)?;
        if out.last().is_some_and(|&l| best.1 <= l) {
            return None;
        }
        out.push(best.1);
    }
    (!out.is_empty()).then_some(out)
}

/// Chapters of `volume` on MangaDex (any language, English first) with their first pages as image bytes.
/// A chapter whose pages cannot be fetched keeps its number and gets no images.
async fn reference(http: &reqwest::Client, meta: &Metadata, volume: &str) -> Res<Vec<(String, Vec<Vec<u8>>)>> {
    let md = MangaDex::new(http.clone());
    let mut titles: Vec<&String> = Vec::new();
    for t in [&meta.title, &meta.title_original].into_iter().chain(&meta.alt_titles) {
        if !t.is_empty() && t.chars().all(|c| (c as u32) < 0x250) && !titles.contains(&t) {
            titles.push(t);
        }
    }
    for t in titles.into_iter().take(3) {
        let hits = md.search(std::slice::from_ref(t), "en").await?;
        let Some(sid) = hits.first().map(|m| m.source_id.clone()) else { continue };
        let mut langs: Vec<&SourceMatch> = hits.iter().filter(|m| m.source_id == sid).collect();
        langs.sort_by_key(|m| (m.lang != "en", std::cmp::Reverse(m.chapter_count)));
        for m in langs.into_iter().take(3) {
            let mut chs = md.chapters(&sid, &m.lang).await?;
            chs.retain(|c| c.volume.as_deref().is_some_and(|v| same_volume(v, volume)));
            if chs.is_empty() {
                continue;
            }
            sort_chapters(&mut chs);
            return Ok(join_all(chs.iter().map(|c| async {
                let mut imgs = Vec::new();
                for url in md.pages(&c.id).await.unwrap_or_default().iter().take(REF_PAGES) {
                    match crate::http::get_bytes(http, url, None).await {
                        Ok(b) => imgs.push(b),
                        Err(_) => break,
                    }
                }
                (c.number.clone(), imgs)
            })).await);
        }
    }
    Err("No chapters of this volume found on MangaDex.".into())
}

/// `f` on every page file, on up to one blocking task per core, results in page order.
/// `None` = cancelled. `progress` gets the number of pages done.
async fn map_pages<T: Send + 'static>(pages: &[PathBuf], cancel: &AtomicBool, progress: &(dyn Fn(usize) + Sync), f: impl Fn(&Path) -> T + Send + Clone + 'static) -> Option<Vec<T>> {
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let mut s = stream::iter(pages.iter().cloned().map(move |p| {
        let f = f.clone();
        tokio::task::spawn_blocking(move || f(&p))
    }))
    .buffered(workers);
    let mut out = Vec::with_capacity(pages.len());
    while let Some(r) = s.next().await {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        out.push(r.ok()?);
        progress(out.len());
    }
    Some(out)
}

/// Chapter starts of the volume whose pages are `pages`. Empty when MangaDex has no reference or the pictures do
/// not match; never an error: a book without a table of contents is still a good book.
/// `progress` gets (pages hashed, pages total).
pub async fn infer(http: &reqwest::Client, meta: &Metadata, volume: &str, pages: &[PathBuf], cancel: &AtomicBool, progress: &(dyn Fn(usize, usize) + Sync)) -> Vec<Start> {
    let Some(r) = tokio::time::timeout(Duration::from_secs(90), reference(http, meta, volume)).await.ok().and_then(Result::ok) else { return Vec::new() };
    let refs: Vec<Vec<u64>> = r.iter().map(|(_, imgs)| imgs.iter().filter_map(|b| dhash(b)).collect()).collect();
    let total = pages.len();
    let Some(hashes) = map_pages(pages, cancel, &|n| progress(n, total), |p| std::fs::read(p).ok().and_then(|b| dhash(&b))).await else { return Vec::new() };
    locate(&hashes, &refs).map_or_else(Vec::new, |starts| starts.into_iter().zip(r).map(|(page, (number, _))| Start { page, number }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageFormat, Luma};

    /// Deterministic "art": blocks of varying grey on a white page, `seed` picks the layout.
    fn art(seed: u32, margin: u32, scale: u32) -> Vec<u8> {
        let (w, h) = (200, 300);
        let mut img = GrayImage::from_pixel(w + 2 * margin, h + 2 * margin, Luma([255]));
        let mut s = seed.wrapping_mul(2654435761).max(1);
        for _ in 0..14 {
            let mut r = || {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                s
            };
            let (x, y, bw, bh, g) = (r() % 160, r() % 260, 20 + r() % 60, 20 + r() % 60, (r() % 200) as u8);
            for yy in y..(y + bh).min(h) {
                for xx in x..(x + bw).min(w) {
                    img.put_pixel(xx + margin, yy + margin, Luma([g]));
                }
            }
        }
        let img = imageops::resize(&img, img.width() * scale / 100, img.height() * scale / 100, imageops::FilterType::Triangle);
        let mut out = Vec::new();
        DynamicImage::ImageLuma8(img).write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn same_art_survives_margins_and_scale_other_art_does_not() {
        let book = dhash(&art(7, 30, 100)).unwrap();
        let scan = dhash(&art(7, 0, 60)).unwrap();
        assert!((book ^ scan).count_ones() <= MAX_DIST, "{}", (book ^ scan).count_ones());
        for other in [1, 2, 3, 4, 5] {
            assert!((book ^ dhash(&art(other, 0, 60)).unwrap()).count_ones() > MAX_DIST, "seed {other}");
        }
    }

    #[test]
    fn locates_each_chapter_and_rejects_wrong_order() {
        let pages: Vec<Option<u64>> = (1..=6).map(|s| dhash(&art(s, 10, 100))).collect();
        let chap = |s: u32| vec![dhash(&art(s, 0, 70)).unwrap()];
        assert_eq!(locate(&pages, &[chap(1), chap(4)]), Some(vec![0, 3]));
        assert_eq!(locate(&pages, &[chap(4), chap(1)]), None);
        assert_eq!(locate(&pages, &[chap(1), chap(40)]), None); // chapter not in the book
        // a credit page that the book lacks: the second reference page still finds the start
        assert_eq!(locate(&pages, &[vec![dhash(&art(99, 0, 70)).unwrap(), chap(3)[0]]]), Some(vec![2]));
    }
}
