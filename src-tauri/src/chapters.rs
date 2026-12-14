//! Chapter starts of a volume that came without a table of contents (Eurocomics books).
use crate::download::same_volume;
use crate::metadata::Metadata;
use crate::model::{Chapter, SourceMatch};
use crate::sources::{sort_chapters, Source};
use futures_util::{future::join_all, stream, StreamExt};
use image::{imageops, GrayImage};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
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
/// Chapters fetched at most while looking for any chapter of the volume (4 at a time), per source.
const MAX_PROBES: usize = 60;
/// Distance at which a match found for a missing chapter is trusted without asking the remaining lists.
const SURE_DIST: u32 = 8;
/// Chapters in a row that may fail to match inside a volume before the search on that side ends.
const MAX_SKIPS: usize = 1;
/// Sources with the series tried per volume.
const MAX_SOURCES: usize = 3;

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
    a.filter(|&a| !flat(a)).map_or(64, |a| (a ^ b).count_ones())
}

/// A page too plain (blank, mostly white) says nothing: any two of them look alike. Real pages have 25-40 set
/// bits; a blank last page of a book matched a reference page with 15 at distance 11.
fn flat(h: u64) -> bool {
    !(16..=48).contains(&h.count_ones())
}

/// Page that the chapter opens on. Every reference page `k` is looked up; the closest match wins (earlier `k`
/// on ties) and the chapter starts `k` pages before it, as in the source. Only starts inside `allowed` and
/// matches of at most `max` differing bits count. Returns (distance, start page).
fn find_page_in(pages: &[Option<u64>], hs: &[u64], allowed: &std::ops::Range<usize>, max: u32) -> Option<(u32, usize)> {
    hs.iter()
        .enumerate()
        .filter(|(_, &h)| !flat(h))
        .filter_map(|(k, &h)| pages.iter().enumerate().filter(|(j, _)| allowed.contains(&j.saturating_sub(k))).map(|(j, &p)| (dist(p, h), k, j)).min())
        .filter(|&(d, ..)| d <= max)
        .min()
        .map(|(d, k, j)| (d, j.saturating_sub(k)))
}

fn find_page(pages: &[Option<u64>], hs: &[u64]) -> Option<usize> {
    find_page_in(pages, hs, &(0..pages.len()), MAX_DIST).map(|(_, j)| j)
}

/// First page of every chapter, given the hashes of its first reference pages. `None` unless every chapter
/// is found and the starts rise strictly (a wrong series or a different cut of the book shows up here).
fn locate(pages: &[Option<u64>], chapters: &[Vec<u64>]) -> Option<Vec<usize>> {
    let mut out: Vec<usize> = Vec::new();
    for hs in chapters {
        let j = find_page(pages, hs)?;
        if out.last().is_some_and(|&l| j <= l) {
            return None;
        }
        out.push(j);
    }
    (!out.is_empty()).then_some(out)
}

/// Distinct Latin-script titles of the series: file names and most chapter sites use those.
fn titles(meta: &Metadata) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for t in [&meta.title, &meta.title_original].into_iter().chain(&meta.alt_titles) {
        if !t.is_empty() && t.chars().all(|c| (c as u32) < 0x250) && !v.contains(t) {
            v.push(t.clone());
        }
    }
    v
}

/// Chapter indices to probe, nearest to `est` first, every second one: a volume holds at least two chapters
/// in practice, so one probe lands in it.
fn probe_order(n: usize, est: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).filter(|i| i.abs_diff(est) % 2 == 0).collect();
    v.sort_by_key(|i| i.abs_diff(est));
    v
}

/// From a chapter known to start on page `ja`, walks to both sides while the neighbours start at rising pages.
/// One chapter in a row may be skipped (no match, or a start in the wrong place); two end the walk on that side.
async fn grow<F, Fut>(a: usize, ja: usize, n: usize, mut at: F) -> Vec<(usize, usize)>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = Option<usize>>,
{
    let mut out = vec![(a, ja)];
    let (mut lo, mut misses) = (ja, 0);
    for i in (0..a).rev() {
        match at(i).await {
            Some(j) if j < lo => {
                out.push((i, j));
                (lo, misses) = (j, 0);
            }
            _ if misses < MAX_SKIPS => misses += 1,
            _ => break,
        };
    }
    let (mut hi, mut misses) = (ja, 0);
    for i in a + 1..n {
        match at(i).await {
            Some(j) if j > hi => {
                out.push((i, j));
                (hi, misses) = (j, 0);
            }
            _ if misses < MAX_SKIPS => misses += 1,
            _ => break,
        };
    }
    out.sort_unstable();
    out
}

#[derive(Clone)]
struct Series {
    sid: String,
    /// Languages of the series, English first, then the most chapters.
    langs: Vec<String>,
}

/// Chapter lists by (source index, series id and language).
type Lists = HashMap<(usize, String), Arc<Vec<Chapter>>>;

/// The other sources of a download job: where the chapters of a series start, per volume.
/// Caches series, chapter lists and page hashes, so later volumes of the job cost little.
pub struct Refs {
    sources: Vec<Box<dyn Source>>,
    series: Mutex<HashMap<usize, Option<Series>>>,
    lists: Mutex<Lists>,
    hashes: Mutex<HashMap<String, Vec<u64>>>,
}

impl Refs {
    /// Volume archives cannot tell where chapters start, so they are left out; MangaDex goes first.
    pub fn new(mut sources: Vec<Box<dyn Source>>) -> Self {
        sources.retain(|s| !s.volume_based());
        sources.sort_by_key(|s| s.id() != "mangadex");
        Self { sources, series: Default::default(), lists: Default::default(), hashes: Default::default() }
    }

    async fn series(&self, i: usize, meta: &Metadata) -> Option<Series> {
        if let Some(s) = self.series.lock().expect("refs lock").get(&i) {
            return s.clone();
        }
        let mut found = None;
        for t in titles(meta).into_iter().take(2) {
            let Ok(Ok(hits)) = tokio::time::timeout(Duration::from_secs(8), self.sources[i].search(std::slice::from_ref(&t), "en")).await else { continue };
            let Some(sid) = hits.first().map(|m| m.source_id.clone()) else { continue };
            let mut same: Vec<&SourceMatch> = hits.iter().filter(|m| m.source_id == sid).collect();
            same.sort_by_key(|m| (m.lang != "en", std::cmp::Reverse(m.chapter_count)));
            found = Some(Series { sid, langs: same.iter().map(|m| m.lang.clone()).collect() });
            break;
        }
        self.series.lock().expect("refs lock").insert(i, found.clone());
        found
    }

    async fn list(&self, i: usize, s: &Series, lang: &str) -> Option<Arc<Vec<Chapter>>> {
        let key = (i, format!("{}/{lang}", s.sid));
        if let Some(l) = self.lists.lock().expect("refs lock").get(&key) {
            return Some(l.clone());
        }
        let mut v = tokio::time::timeout(Duration::from_secs(30), self.sources[i].chapters(&s.sid, lang)).await.ok()?.ok()?;
        sort_chapters(&mut v);
        let l = Arc::new(v);
        self.lists.lock().expect("refs lock").insert(key, l.clone());
        Some(l)
    }

    /// Hashes of the first pages of a chapter. Not cached when nothing could be fetched.
    async fn firsts(&self, http: &reqwest::Client, i: usize, c: &Chapter) -> Vec<u64> {
        let key = format!("{i}:{}", c.id);
        if let Some(h) = self.hashes.lock().expect("refs lock").get(&key) {
            return h.clone();
        }
        let src = &self.sources[i];
        let mut imgs = Vec::new();
        if let Ok(Ok(urls)) = tokio::time::timeout(Duration::from_secs(30), src.pages(&c.id)).await {
            for u in urls.iter().take(REF_PAGES) {
                match crate::http::get_bytes(http, u, src.referer()).await {
                    Ok(b) => imgs.push(b),
                    Err(_) => break,
                }
            }
        }
        let hs: Vec<u64> = tokio::task::spawn_blocking(move || imgs.iter().filter_map(|b| dhash(b)).collect()).await.unwrap_or_default();
        if !hs.is_empty() {
            self.hashes.lock().expect("refs lock").insert(key, hs.clone());
        }
        hs
    }

    /// 1. the chapters this source files under the volume (fails when regions cut volumes differently);
    /// 2. no volume info or no match: find the volume among all chapters by its pictures.
    async fn starts_from(&self, http: &reqwest::Client, i: usize, meta: &Metadata, volume: &str, hashes: &[Option<u64>], cancel: &AtomicBool) -> Option<Vec<Start>> {
        let s = self.series(i, meta).await?;
        for lang in s.langs.iter().take(3) {
            let Some(list) = self.list(i, &s, lang).await else { continue };
            let sel: Vec<&Chapter> = list.iter().filter(|c| c.volume.as_deref().is_some_and(|v| same_volume(v, volume))).collect();
            if sel.is_empty() {
                continue;
            }
            let hs = join_all(sel.iter().map(|c| self.firsts(http, i, c))).await;
            if let Some(p) = locate(hashes, &hs).filter(|p| p.len() >= 2) {
                return Some(p.into_iter().zip(sel).map(|(page, c)| Start { page, number: c.number.clone() }).collect());
            }
            break;
        }
        // a tagged volume of one chapter is as doubtful as one hit alone: search by pictures instead
        let list = self.list(i, &s, s.langs.first()?).await?;
        let n = list.len();
        let est = match (volume.trim().parse::<f64>(), meta.volumes) {
            (Ok(v), Some(t)) if t > 0 && v >= 1.0 => ((v - 1.0) / t as f64 * n as f64) as usize,
            _ => 0,
        };
        let list = &list;
        let at = move |k: usize| async move { find_page(hashes, &self.firsts(http, i, &list[k]).await) };
        let mut anchor = None;
        for batch in probe_order(n, est.min(n.saturating_sub(1))).chunks(4).take(MAX_PROBES / 4) {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let found = join_all(batch.iter().map(|&k| at(k))).await;
            if let Some(a) = batch.iter().zip(found).find_map(|(&k, j)| Some((k, j?))) {
                anchor = Some(a);
                break;
            }
        }
        let (a, ja) = anchor?;
        let got = grow(a, ja, n, at).await;
        // one hit alone could be a look-alike page
        if got.len() < 2 {
            return None;
        }
        let mut starts: Vec<Start> = got.into_iter().map(|(k, page)| Start { page, number: list[k].number.clone() }).collect();
        self.extend(http, meta, hashes, &mut starts).await;
        Some(starts)
    }

    /// Start page of chapter `number` among the book pages whose start falls in `allowed`, from the first pages
    /// of that chapter in every list of every source (all languages): a list may lack the chapter or letter it
    /// too differently, and in one source it may be the only list that works. Stops at the first confident match
    /// (`SURE_DIST`), else takes the closest of all.
    async fn edge_search(&self, http: &reqwest::Client, meta: &Metadata, hashes: &[Option<u64>], number: f64, allowed: &std::ops::Range<usize>) -> Option<usize> {
        let mut best: Option<(u32, usize)> = None;
        for i in 0..self.sources.len() {
            let Some(s) = self.series(i, meta).await else { continue };
            for lang in &s.langs {
                let Some(list) = self.list(i, &s, lang).await else { continue };
                let Some(c) = list.iter().find(|c| c.number.trim().parse::<f64>().ok() == Some(number)) else { continue };
                let hs = self.firsts(http, i, c).await;
                if let Some(m) = find_page_in(hashes, &hs, allowed, MAX_DIST) {
                    if m.0 <= SURE_DIST {
                        return Some(m.1);
                    }
                    best = best.min(Some(m)).or(Some(m));
                }
            }
        }
        best.map(|(_, start)| start)
    }

    /// Chapters right before and after the found window: the list that gave the window may lack them
    /// (Punpun 1 is missing from MangaDex English) or fail to match them, other lists often have them.
    async fn extend(&self, http: &reqwest::Client, meta: &Metadata, hashes: &[Option<u64>], starts: &mut Vec<Start>) {
        let whole = |s: &Start| s.number.trim().parse::<f64>().ok().filter(|n| n.fract() == 0.0);
        while let Some((n, page)) = starts.first().and_then(|s| Some((whole(s)?, s.page))).filter(|(n, _)| *n >= 2.0) {
            let Some(start) = self.edge_search(http, meta, hashes, n - 1.0, &(0..page)).await else { break };
            starts.insert(0, Start { page: start, number: (n - 1.0).to_string() });
        }
        while let Some((n, page)) = starts.last().and_then(|s| Some((whole(s)?, s.page))) {
            let Some(start) = self.edge_search(http, meta, hashes, n + 1.0, &(page + 1..hashes.len())).await else { break };
            starts.push(Start { page: start, number: (n + 1.0).to_string() });
        }
    }

    /// Chapter starts of the volume whose pages are `pages`. Empty when no source has the chapters or the
    /// pictures do not match; never an error: a book without a table of contents is still a good book.
    /// `progress` gets (pages hashed, pages total).
    pub async fn infer(&self, http: &reqwest::Client, meta: &Metadata, volume: &str, pages: &[PathBuf], cancel: &AtomicBool, progress: &(dyn Fn(usize, usize) + Sync)) -> Vec<Start> {
        let total = pages.len();
        let Some(hashes) = map_pages(pages, cancel, &|n| progress(n, total), |p| std::fs::read(p).ok().and_then(|b| dhash(&b))).await else { return Vec::new() };
        let mut with_series = 0;
        for i in 0..self.sources.len() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Some(s) = tokio::time::timeout(Duration::from_secs(180), self.starts_from(http, i, meta, volume, &hashes, cancel)).await.ok().flatten() {
                return s;
            }
            with_series += self.series(i, meta).await.is_some() as usize;
            if with_series >= MAX_SOURCES {
                break;
            }
        }
        Vec::new()
    }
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
    fn probes_every_second_chapter_from_the_estimate_outwards() {
        assert_eq!(probe_order(10, 4), [4, 2, 6, 0, 8]);
        assert_eq!(probe_order(3, 0), [0, 2]);
    }

    #[tokio::test]
    async fn grows_while_starts_rise() {
        // chapters 3..=5 start on pages 10, 20, 30; chapter 2 is in the previous volume, 6 looks like page 5
        let at = |k: usize| async move { [None, None, None, Some(10), Some(20), Some(30), Some(5)][k] };
        assert_eq!(grow(4, 20, 7, at).await, [(3, 10), (4, 20), (5, 30)]);
        let wrong = |k: usize| async move { [Some(50), Some(20)][k] }; // chapter 0 starts after chapter 1: skipped
        assert_eq!(grow(1, 20, 2, wrong).await, [(1, 20)]);
    }

    #[tokio::test]
    async fn skips_one_miss_but_not_two() {
        let one = |k: usize| async move { [Some(10), None, Some(30), Some(40), Some(5), Some(60)][k] };
        // 1 has no match (skipped), 0 starts before 2: kept; 4 starts before 3 (skipped), 5 after it: kept
        assert_eq!(grow(2, 30, 6, one).await, [(0, 10), (2, 30), (3, 40), (5, 60)]);
        let two = |k: usize| async move { [Some(10), None, None, Some(30), None, None, Some(70)][k] };
        assert_eq!(grow(3, 30, 7, two).await, [(3, 30)]);
        let order = |k: usize| async move { [Some(50), Some(5), Some(20)][k] }; // 0 would start after 1's successor 2: dropped
        assert_eq!(grow(0, 50, 3, order).await, [(0, 50)]);
    }

    #[test]
    fn only_starts_in_the_allowed_range_count() {
        let pages: Vec<Option<u64>> = (1..=6).map(|s| dhash(&art(s, 10, 100))).collect();
        let h = vec![dhash(&art(3, 0, 70)).unwrap()];
        assert_eq!(find_page_in(&pages, &h, &(0..4), MAX_DIST).map(|m| m.1), Some(2));
        assert_eq!(find_page_in(&pages, &h, &(0..2), MAX_DIST), None);
    }

    #[test]
    fn blank_pages_never_match() {
        // 15 set bits against a 6-bit page: distance 9, but both are too plain to prove anything
        assert_eq!(find_page(&[Some(0b111111), Some(u64::MAX)], &[0x7fff, u64::MAX]), None);
    }

    #[test]
    fn locates_each_chapter_and_rejects_wrong_order() {
        let pages: Vec<Option<u64>> = (1..=6).map(|s| dhash(&art(s, 10, 100))).collect();
        let chap = |s: u32| vec![dhash(&art(s, 0, 70)).unwrap()];
        assert_eq!(locate(&pages, &[chap(1), chap(4)]), Some(vec![0, 3]));
        assert_eq!(locate(&pages, &[chap(4), chap(1)]), None);
        assert_eq!(locate(&pages, &[chap(1), chap(40)]), None); // chapter not in the book
        // the first reference page is lettered too differently: the second one finds the start a page earlier
        assert_eq!(locate(&pages, &[vec![dhash(&art(99, 0, 70)).unwrap(), chap(4)[0]]]), Some(vec![2]));
    }

    /// Live: `PUNPUN_CBZ=<volume 1 file> cargo test live_punpun -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_punpun() {
        let cbz = std::env::var("PUNPUN_CBZ").expect("PUNPUN_CBZ");
        let work = std::env::temp_dir().join("punpun-live");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        let pages = crate::archive::extract_pages(std::path::Path::new(&cbz), &work).unwrap();
        let http = crate::http::client();
        let tg = std::sync::Arc::new(crate::telegram::Telegram::new(work.clone(), None, vec![]));
        let euro = crate::sources::eurocomics::Eurocomics::new(tg);
        let refs = Refs::new(crate::sources::all(&http, &crate::settings::defaults(&work), &euro));
        let meta = Metadata { title: "Buenas noches, Punpun".into(), title_original: "Oyasumi Punpun".into(), alt_titles: vec!["Goodnight Punpun".into(), "Good Night Punpun".into()], volumes: Some(13), ..Default::default() };
        let t = std::time::Instant::now();
        let got = refs.infer(&http, &meta, "1", &pages, &AtomicBool::new(false), &|n, t| if n % 50 == 0 || n == t { eprintln!("hashed {n}/{t}") }).await;
        eprintln!("{} pages, {:?}", pages.len(), t.elapsed());
        for s in &got {
            eprintln!("chapter {} starts on page {} ({})", s.number, s.page, pages[s.page].file_name().unwrap().to_string_lossy());
        }
    }
}
