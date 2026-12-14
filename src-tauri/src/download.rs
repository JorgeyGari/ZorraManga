use crate::comicinfo;
use crate::kobo::{self, Opts};
use crate::metadata::Metadata;
use crate::model::{Chapter, Progress, Res, Settings};
use crate::sources::Source;
use futures_util::{stream, StreamExt};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const PAGE_CONCURRENCY: usize = 6;
/// Chapters downloaded at once (so up to 3 x PAGE_CONCURRENCY requests in flight); volume archives stay one at a time.
const CHAPTER_CONCURRENCY: usize = 3;

/// Replace characters that are invalid in file names on Windows/Linux/macOS.
pub fn sanitize(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let t = t.trim().trim_matches('.').trim();
    let t: String = t.chars().take(120).collect();
    if t.is_empty() { "Untitled".into() } else { t }
}

/// `7` -> `007`, `10.5` -> `010.5`: zero-padded so file managers sort naturally.
pub fn chapter_file_name(series: &str, c: &Chapter) -> String {
    let n = c.number.trim();
    let padded = match n.split_once('.') {
        Some((i, f)) if i.chars().all(|d| d.is_ascii_digit()) && !i.is_empty() => format!("{i:0>3}.{f}"),
        None if !n.is_empty() && n.chars().all(|d| d.is_ascii_digit()) => format!("{n:0>3}"),
        _ => n.to_string(),
    };
    let vol = c.volume.as_deref().map(|v| format!(" Vol {v}")).unwrap_or_default();
    sanitize(&format!("{series}{vol} - Ch {padded}")) + ".cbz"
}

fn sniff_ext(b: &[u8]) -> &'static str {
    match b {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'G', b'I', b'F', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => "jpg",
    }
}

/// Streams pages into a `.cbz` (`.part` file renamed on success, removed if dropped unfinished).
pub struct CbzWriter {
    z: Option<zip::ZipWriter<std::fs::File>>,
    tmp: PathBuf,
    dest: PathBuf,
    n: u32,
}

impl CbzWriter {
    pub fn create(dest: &Path) -> Res<Self> {
        let tmp = dest.with_extension("cbz.part");
        let f = std::fs::File::create(&tmp).map_err(|e| Self::io_err(dest, e))?;
        Ok(Self { z: Some(zip::ZipWriter::new(f)), tmp, dest: dest.to_path_buf(), n: 0 })
    }

    fn io_err(dest: &Path, e: impl std::fmt::Display) -> String {
        format!("Cannot write {}: {e} (check the output folder is writable and has free space)", dest.display())
    }

    pub fn pages(&self) -> u32 {
        self.n
    }

    pub fn add_page(&mut self, bytes: &[u8]) -> Res<()> {
        self.n += 1;
        let name = format!("{:04}.{}", self.n, sniff_ext(bytes));
        let z = self.z.as_mut().expect("writer open");
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        z.start_file(name, stored).map_err(|e| Self::io_err(&self.dest, e))?;
        z.write_all(bytes).map_err(|e| Self::io_err(&self.dest, e))
    }

    pub fn finish(mut self, info: &str) -> Res<()> {
        let mut z = self.z.take().expect("writer open");
        let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file("ComicInfo.xml", deflated).map_err(|e| Self::io_err(&self.dest, e))?;
        z.write_all(info.as_bytes()).map_err(|e| Self::io_err(&self.dest, e))?;
        z.finish().map_err(|e| Self::io_err(&self.dest, e))?;
        std::fs::rename(&self.tmp, &self.dest).map_err(|e| format!("Cannot finalize {}: {e}", self.dest.display()))
    }
}

impl Drop for CbzWriter {
    fn drop(&mut self) {
        if self.z.is_some() {
            self.z = None;
            let _ = std::fs::remove_file(&self.tmp);
        }
    }
}

/// Write pages + ComicInfo.xml to `path` atomically.
pub fn write_cbz(path: &Path, pages: &[Vec<u8>], info: &str) -> Res<()> {
    let mut w = CbzWriter::create(path)?;
    for p in pages {
        w.add_page(p)?;
    }
    w.finish(info)
}

/// Scratch folder for one volume (downloaded archive + extracted pages), removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn create(root: &Path, name: &str) -> Res<Self> {
        let base = root.join(".zorramanga-tmp");
        // A killed or crashed run never runs Drop: sweep scratch folders untouched for a day.
        for e in std::fs::read_dir(&base).into_iter().flatten().flatten() {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > std::time::Duration::from_secs(86400));
            if old {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        let p = base.join(name);
        let _ = std::fs::remove_dir_all(&p); // same-name leftovers
        std::fs::create_dir_all(&p).map_err(|e| format!("Cannot create {}: {e}", p.display()))?;
        Ok(Self(p))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        if let Some(parent) = self.0.parent() {
            let _ = std::fs::remove_dir(parent); // only succeeds when empty
        }
    }
}

pub struct Job {
    pub id: String,
    pub meta: Metadata,
    pub source_id: String,
    pub chapter_ids: Vec<String>,
    pub settings: Settings,
    pub cancel: Arc<AtomicBool>,
    /// Other sources, asked where the chapters of a volume start.
    pub refs: crate::chapters::Refs,
}

impl Job {
    /// Reading direction: the explicit setting wins, else the series metadata (JP/oriental = RTL), else RTL.
    pub fn rtl(&self) -> bool {
        self.settings.rtl.or(self.meta.rtl).unwrap_or(true)
    }
}

pub(crate) fn same_volume(a: &str, b: &str) -> bool {
    let t = |s: &str| s.trim().trim_start_matches('0').to_string();
    t(a) == t(b)
}

/// ComicInfo.xml for one chapter (or, with `volume_source`, one whole volume) from the merged series metadata.
/// Volume files get `<Series>, vol. N` as title (the source's file name is only a UI label) and the
/// number of volumes as Count; chapter files keep the chapter title and the chapter count.
pub fn build_info(m: &Metadata, ch: &Chapter, s: &Settings, rtl: bool, volume_source: bool, page_count: u32) -> String {
    let vol = ch.volume.as_deref().and_then(|v| m.volume_info.iter().find(|i| same_volume(&i.volume, v)));
    let vol_title = format!("{}, vol. {}", m.title, ch.number.trim());
    let (title, count) = if volume_source {
        (Some(vol_title.as_str()), m.volumes.or((!m.volume_info.is_empty()).then_some(m.volume_info.len() as u32)))
    } else {
        (ch.title.as_deref(), m.chapters.or(m.volumes))
    };
    let date = vol.and_then(|v| v.release_date.as_deref()).filter(|_| s.lang.split('-').next().is_some_and(|l| l.eq_ignore_ascii_case("es"))).or(m.start_date.as_deref());
    let localized = (!m.title_original.is_empty() && m.title_original != m.title).then_some(m.title_original.as_str());
    let alt = m.alt_titles.iter().find(|t| t.is_ascii() && **t != m.title).map(String::as_str);
    comicinfo::xml(&comicinfo::Info {
        series: &m.title,
        localized_series: localized,
        alternate_series: alt,
        number: &ch.number,
        volume: ch.volume.as_deref(),
        title,
        summary: &m.summary,
        writers: &m.authors,
        pencillers: &m.artists,
        publisher: m.publisher.as_deref(),
        genres: &m.genres,
        tags: &m.tags,
        lang: &s.lang,
        date,
        year: m.year,
        web: &m.links,
        rtl,
        age_rating: m.age_rating.as_deref(),
        count,
        community_rating: m.score.map(|v| v / 2.0),
        gtin: vol.and_then(|v| v.isbn.as_deref()),
        page_count,
    })
}

/// Save `cover.jpg` next to the chapters (kept if already there) and return its bytes.
async fn series_cover(http: &reqwest::Client, url: &str, dir: &Path) -> Option<Vec<u8>> {
    let path = dir.join("cover.jpg");
    if let Ok(b) = std::fs::read(&path) {
        return Some(b);
    }
    if url.is_empty() {
        return None;
    }
    let bytes = crate::http::get_bytes(http, url, None).await.ok()?;
    let jpg = tokio::task::spawn_blocking(move || kobo::to_jpeg(&bytes)).await.ok()?.ok()?;
    std::fs::create_dir_all(dir).ok()?;
    std::fs::write(&path, &jpg).ok()?;
    Some(jpg)
}

/// Runs one job to completion. `emit` receives every progress event.
pub async fn run(job: Job, source: Box<dyn Source>, http: reqwest::Client, emit: impl Fn(Progress) + Send + Sync + Clone + 'static) {
    let ev = |chapter: &str, state: &'static str, done: u32, total: u32, path: Option<String>, error: Option<String>| {
        let mut p = Progress::new(&job.id, chapter, state);
        (p.done, p.total, p.path, p.error) = (done, total, path, error);
        emit(p)
    };
    let all = match source.chapters(&job.source_id, &job.settings.lang).await {
        Ok(v) => v,
        Err(e) => {
            for id in &job.chapter_ids {
                ev(id, "error", 0, 0, None, Some(e.clone()));
            }
            return;
        }
    };
    let series_dir = PathBuf::from(&job.settings.output_dir).join(sanitize(&job.meta.title));
    let cover = series_cover(&http, &job.meta.cover_url, &series_dir).await;
    if job.settings.pack_single && !source.volume_based() && job.chapter_ids.len() > 1 {
        packed(&job, &*source, &http, &all, &series_dir, &ev).await;
        return;
    }
    let width = if source.volume_based() { 1 } else { CHAPTER_CONCURRENCY };
    let (source, http, all, series_dir, cover, ev, emit, job) = (&*source, &http, &all, &series_dir, cover.as_deref(), &ev, &emit, &job);
    // Chapters overlap, so "done"/"error" events can arrive out of list order; each carries its chapter id.
    stream::iter(&job.chapter_ids)
        .for_each_concurrent(width, |cid| async move {
            if job.cancel.load(Ordering::Relaxed) {
                return ev(cid, "cancelled", 0, 0, None, None);
            }
            let Some(chapter) = all.iter().find(|c| &c.id == cid) else {
                return ev(cid, "error", 0, 0, None, Some("Chapter no longer listed by the source; refresh the chapter list.".into()));
            };
            let r = if source.volume_based() {
                one_volume(job, source, http, chapter, series_dir, emit).await
            } else {
                one_chapter(job, source, http, chapter, series_dir, cover, ev).await
            };
            match r {
                Ok(Some(p)) => ev(cid, "done", 1, 1, Some(p), None),
                Ok(None) => ev(cid, "cancelled", 0, 0, None, None),
                Err(e) => ev(cid, "error", 0, 0, None, Some(e)),
            }
        })
        .await;
}

/// Downloads and converts the pages of one chapter. `None` = cancelled.
async fn fetch_pages(job: &Job, source: &dyn Source, http: &reqwest::Client, ch: &Chapter, cover: Option<&[u8]>, ev: &(impl Fn(&str, &'static str, u32, u32, Option<String>, Option<String>) + Sync)) -> Res<Option<Vec<Vec<u8>>>> {
    let s = &job.settings;
    let urls = source.pages(&ch.id).await?;
    if urls.is_empty() && cover.is_none() {
        return Err("The source returned no pages for this chapter.".into());
    }
    let total = urls.len() as u32;
    ev(&ch.id, "downloading", 0, total, None, None);
    let opts = kobo::find_device(&s.device).map(|d| Opts {
        width: d.width,
        height: d.height,
        grayscale: s.grayscale,
        split: s.split_spreads,
        crop: s.crop_margins,
        rtl: job.rtl(),
        quality: 85,
    });
    let referer = source.referer();
    let mut pages: Vec<Vec<u8>> = Vec::with_capacity(urls.len());
    let mut results = stream::iter(urls.into_iter().map(|u| {
        let http = http.clone();
        let opts = opts.clone();
        async move {
            let bytes = crate::http::get_bytes(&http, &u, referer).await?;
            match opts {
                Some(o) => tokio::task::spawn_blocking(move || kobo::process_page(&bytes, &o, true))
                    .await
                    .map_err(|e| e.to_string())?,
                None => Ok(vec![bytes]),
            }
        }
    }))
    .buffered(PAGE_CONCURRENCY);
    while let Some(r) = results.next().await {
        if job.cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        pages.extend(r?);
        ev(&ch.id, "downloading", (pages.len() as u32).min(total), total, None, None);
    }
    // Only a chapter without any pages falls back to the cover as its single page.
    if pages.is_empty() {
        pages.extend(cover.map(<[u8]>::to_vec));
    }
    Ok(Some(pages))
}

async fn one_chapter(job: &Job, source: &dyn Source, http: &reqwest::Client, ch: &Chapter, dir: &Path, cover: Option<&[u8]>, ev: &(impl Fn(&str, &'static str, u32, u32, Option<String>, Option<String>) + Sync)) -> Res<Option<String>> {
    let Some(pages) = fetch_pages(job, source, http, ch, cover, ev).await? else { return Ok(None) };
    let n = pages.len() as u32;
    ev(&ch.id, "packing", n, n, None, None);
    let xml = build_info(&job.meta, ch, &job.settings, job.rtl(), false, n);
    let path = dir.join(chapter_file_name(&job.meta.title, ch));
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let p = path.clone();
    tokio::task::spawn_blocking(move || write_cbz(&p, &pages, &xml)).await.map_err(|e| e.to_string())??;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// All selected chapters, in reading order, into one `.cbz`. Pages stream into the file chapter by chapter,
/// so memory stays at one chapter. A chapter that fails is reported and left out; the rest still ship.
async fn packed(job: &Job, source: &dyn Source, http: &reqwest::Client, all: &[Chapter], dir: &Path, ev: &(impl Fn(&str, &'static str, u32, u32, Option<String>, Option<String>) + Sync)) {
    let mut chs: Vec<&Chapter> = Vec::new();
    for id in &job.chapter_ids {
        match all.iter().find(|c| &c.id == id) {
            Some(c) => chs.push(c),
            None => ev(id, "error", 0, 0, None, Some("Chapter no longer listed by the source; refresh the chapter list.".into())),
        }
    }
    let num = |c: &Chapter| c.number.trim().parse::<f64>().unwrap_or(f64::MAX);
    chs.sort_by(|a, b| num(a).total_cmp(&num(b)));
    let (Some(first), Some(last)) = (chs.first(), chs.last()) else { return };
    let range = if first.number.trim() == last.number.trim() { first.number.trim().to_string() } else { format!("{}-{}", first.number.trim(), last.number.trim()) };
    let book = Chapter { id: first.id.clone(), number: range, volume: None, title: None, pages: None };
    let path = dir.join(chapter_file_name(&job.meta.title, &book));
    let fail_all = |chs: &[&Chapter], e: String| chs.iter().for_each(|c| ev(&c.id, "error", 0, 0, None, Some(e.clone())));
    if let Err(e) = std::fs::create_dir_all(dir) {
        return fail_all(&chs, format!("Cannot create {}: {e}", dir.display()));
    }
    let mut w = match CbzWriter::create(&path) {
        Ok(w) => w,
        Err(e) => return fail_all(&chs, e),
    };
    let mut done: Vec<&Chapter> = Vec::new();
    let mut marks: Vec<(u32, String)> = Vec::new();
    for ch in chs {
        if job.cancel.load(Ordering::Relaxed) {
            ev(&ch.id, "cancelled", 0, 0, None, None);
            continue;
        }
        match fetch_pages(job, source, http, ch, None, ev).await {
            Ok(Some(pages)) => match (w.pages(), pages.iter().try_for_each(|p| w.add_page(p))) {
                (start, Ok(())) => {
                    let label = format!("Chapter {}", ch.number.trim());
                    marks.push((start, ch.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).map_or(label.clone(), |t| format!("{label} - {t}"))));
                    ev(&ch.id, "packing", pages.len() as u32, pages.len() as u32, None, None);
                    done.push(ch);
                }
                (_, Err(e)) => return fail_all(&done.iter().copied().chain([ch]).collect::<Vec<_>>(), e),
            },
            Ok(None) => ev(&ch.id, "cancelled", 0, 0, None, None),
            Err(e) => ev(&ch.id, "error", 0, 0, None, Some(e)),
        }
    }
    if job.cancel.load(Ordering::Relaxed) {
        return done.iter().for_each(|c| ev(&c.id, "cancelled", 0, 0, None, None)); // writer drops and removes the .part
    }
    if done.is_empty() {
        return;
    }
    let xml = comicinfo::with_bookmarks(build_info(&job.meta, &book, &job.settings, job.rtl(), false, w.pages()), &marks);
    match w.finish(&xml) {
        Ok(()) => done.iter().for_each(|c| ev(&c.id, "done", 1, 1, Some(path.to_string_lossy().into_owned()), None)),
        Err(e) => fail_all(&done, e),
    }
}

fn kobo_opts(job: &Job) -> Option<Opts> {
    let s = &job.settings;
    kobo::find_device(&s.device).map(|d| Opts { width: d.width, height: d.height, grayscale: s.grayscale, split: s.split_spreads, crop: s.crop_margins, rtl: job.rtl(), quality: 85 })
}

/// Processes extracted pages on up to one blocking task per core; results come back in page order
/// (`buffered`), and at most that many decoded pages live in memory.
fn page_stream(pages: Vec<PathBuf>, opts: Option<Opts>) -> impl futures_util::Stream<Item = Result<Res<Vec<Vec<u8>>>, tokio::task::JoinError>> {
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    stream::iter(pages.into_iter().enumerate().map(move |(i, p)| {
        let opts = opts.clone();
        tokio::task::spawn_blocking(move || -> Res<Vec<Vec<u8>>> {
            let bytes = crate::timing::time("page read", || std::fs::read(&p)).map_err(|e| format!("Cannot read an extracted page: {e}"))?;
            match opts {
                Some(o) => kobo::process_page(&bytes, &o, i > 0), // page 1 is the cover: never split
                None => Ok(vec![bytes]),
            }
        })
    }))
    .buffered(workers)
}

/// Volume sources: download one archive, normalise it (any container, images only) and rebuild a Kobo CBZ.
async fn one_volume(job: &Job, source: &dyn Source, http: &reqwest::Client, ch: &Chapter, dir: &Path, emit: &(impl Fn(Progress) + Sync)) -> Res<Option<String>> {
    let wall = std::time::Instant::now();
    let tmp = TempDir::create(Path::new(&job.settings.output_dir), &format!("{}-{}", job.id, ch.id))?;
    let archive = tmp.0.join("download.bin");
    let send = |state: &'static str, done: u32, total: u32, unit: &'static str, bytes: Option<(u64, u64)>| {
        let mut p = Progress::new(&job.id, &ch.id, state);
        (p.done, p.total, p.unit) = (done, total, Some(unit));
        (p.bytes, p.total_bytes) = (bytes.map(|b| b.0), bytes.map(|b| b.1));
        emit(p)
    };
    send("downloading", 0, 100, "percent", None);
    let last = std::sync::Mutex::new((std::time::Instant::now(), 0u32));
    let progress = |got: u64, total: u64| {
        let pct = (got * 100 / total.max(1)) as u32;
        let mut l = last.lock().expect("progress lock");
        if pct != l.1 && l.0.elapsed() >= std::time::Duration::from_millis(400) || pct == 100 && l.1 != 100 {
            *l = (std::time::Instant::now(), pct);
            send("downloading", pct, 100, "percent", Some((got, total)));
        }
    };
    let t = std::time::Instant::now();
    if !source.fetch_archive(&ch.id, &archive, &progress, &job.cancel).await? {
        return Ok(None);
    }
    crate::timing::add("telegram download", t.elapsed(), std::fs::metadata(&archive).map(|m| m.len()).unwrap_or(0));
    send("packing", 0, 0, "pages", None);
    let (a, w) = (archive.clone(), tmp.0.clone());
    let t = std::time::Instant::now();
    let pages = tokio::task::spawn_blocking(move || crate::archive::extract_pages(&a, &w)).await.map_err(|e| e.to_string())??;
    crate::timing::add("extract", t.elapsed(), std::fs::metadata(&archive).map(|m| m.len()).unwrap_or(0));
    let total = pages.len() as u32;
    // The books have no table of contents: find the chapter starts (pictures of the same chapters in other sources).
    let starts = if job.settings.infer_chapters == Some(true) {
        job.refs.infer(http, &job.meta, ch.volume.as_deref().unwrap_or(&ch.number), &pages, &job.cancel, &|n, t| send("packing", n as u32, t as u32, "pages", None)).await
    } else {
        Vec::new()
    };
    if job.cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let path = dir.join(crate::sources::eurocomics::volume_file_name(&job.meta.title, &ch.number));
    let mut cbz = CbzWriter::create(&path)?;
    let opts = kobo_opts(job);
    let mut results = page_stream(pages, opts);
    let mut n = 0;
    let mut first_out: Vec<u32> = Vec::new(); // output page index of each input page: spreads split in two
    while let Some(r) = results.next().await {
        if job.cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        first_out.push(cbz.pages());
        for page in r.map_err(|e| e.to_string())?? {
            crate::timing::time("cbz write", || cbz.add_page(&page))?;
        }
        n += 1;
        send("packing", n, total, "pages", None);
    }
    let marks: Vec<(u32, String)> = starts.iter().filter_map(|s| Some((*first_out.get(s.page)?, format!("Chapter {}", s.number)))).collect();
    let xml = comicinfo::with_bookmarks(build_info(&job.meta, ch, &job.settings, job.rtl(), true, cbz.pages()), &marks);
    cbz.finish(&xml)?;
    crate::timing::report(&format!("volume {} ({} pages)", ch.number, total), wall.elapsed());
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(n: &str, v: Option<&str>) -> Chapter {
        Chapter { id: "i".into(), number: n.into(), volume: v.map(String::from), title: None, pages: None }
    }

    #[test]
    fn file_names() {
        assert_eq!(chapter_file_name("Berserk", &ch("7", None)), "Berserk - Ch 007.cbz");
        assert_eq!(chapter_file_name("Berserk", &ch("10.5", Some("2"))), "Berserk Vol 2 - Ch 010.5.cbz");
        assert_eq!(chapter_file_name("A/B: C?", &ch("Oneshot", None)), "A_B_ C_ - Ch Oneshot.cbz");
        assert_eq!(sanitize("  ..  "), "Untitled");
    }

    #[test]
    fn packed_book_is_named_by_its_chapter_range() {
        // the book reuses the first chapter's number field for the range, so the file name shows it
        // zero padding applies to single numbers only; a range keeps the numbers as the source lists them
        assert_eq!(chapter_file_name("Berserk", &ch("1-3", None)), "Berserk - Ch 1-3.cbz");
        assert_eq!(chapter_file_name("Berserk", &ch("10.5-10.6", None)), "Berserk - Ch 010.5-10.6.cbz");
        assert_eq!(chapter_file_name("Berserk", &ch("7", None)), "Berserk - Ch 007.cbz");
    }

    #[test]
    fn chapter_info_uses_merged_metadata() {
        use crate::metadata::{Metadata, VolumeInfo};
        let mut m = Metadata { title: "Berserk".into(), title_original: "ベルセルク".into(), publisher: Some("Panini Manga".into()), authors: vec!["Kentaro Miura".into()], chapters: Some(377), score: Some(9.0), start_date: Some("1989-08-25".into()), links: vec!["https://anilist.co/manga/30002".into()], ..Default::default() };
        m.volume_info = vec![VolumeInfo { volume: "1".into(), isbn: Some("9788491670001".into()), release_date: Some("2017-06".into()), cover_url: None }];
        let s = crate::settings::defaults(Path::new("/tmp"));
        let x = build_info(&m, &ch("5", Some("01")), &Settings { lang: "es".into(), ..s.clone() }, true, false, 10);
        for want in ["<Series>Berserk</Series>", "<LocalizedSeries>ベルセルク</LocalizedSeries>", "<Publisher>Panini Manga</Publisher>", "<Year>2017</Year>", "<Month>6</Month>", "<GTIN>9788491670001</GTIN>", "<Count>377</Count>", "<CommunityRating>4.50</CommunityRating>", "<PageCount>10</PageCount>", "<Volume>01</Volume>"] {
            assert!(x.contains(want), "missing {want}\n{x}");
        }
        let en = build_info(&m, &ch("5", Some("1")), &s, false, false, 1);
        assert!(en.contains("<Year>1989</Year>") && en.contains("<Day>25</Day>"));
    }

    #[test]
    fn volume_info_title_and_count() {
        use crate::metadata::{Metadata, VolumeInfo};
        let vi = |n: &str| VolumeInfo { volume: n.into(), ..Default::default() };
        let mut m = Metadata { title: "Hayate".into(), chapters: Some(570), ..Default::default() };
        let mut c = ch("1", Some("1"));
        c.title = Some("HAYATE 01.cbz (88 MB)".into());
        let s = crate::settings::defaults(Path::new("/tmp"));
        // unknown volume count: Count omitted, never the chapter count
        let x = build_info(&m, &c, &s, true, true, 10);
        assert!(x.contains("<Title>Hayate, vol. 1</Title>") && !x.contains("<Count>") && !x.contains("88 MB") && !x.contains(".cbz"), "{x}");
        assert!(x.contains("<Number>1</Number>") && x.contains("<Volume>1</Volume>"));
        // volumeInfo length, then explicit volumes
        m.volume_info = vec![vi("1"), vi("2"), vi("3")];
        assert!(build_info(&m, &c, &s, true, true, 1).contains("<Count>3</Count>"));
        m.volumes = Some(22);
        assert!(build_info(&m, &c, &s, true, true, 1).contains("<Count>22</Count>"));
        // chapter sources unchanged
        let x = build_info(&m, &c, &s, true, false, 1);
        assert!(x.contains("<Count>570</Count>") && x.contains("<Title>HAYATE 01.cbz (88 MB)</Title>"));
    }

    #[test]
    fn cbz_roundtrip() {
        let p = std::env::temp_dir().join(format!("zorramanga-{}.cbz", std::process::id()));
        write_cbz(&p, &[vec![0x89, b'P', b'N', b'G'], vec![1, 2, 3]], "<ComicInfo/>").unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&p).unwrap()).unwrap();
        let names: Vec<_> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert_eq!(names, ["0001.png", "0002.jpg", "ComicInfo.xml"]);
        assert!(!p.with_extension("cbz.part").exists());
        std::fs::remove_file(p).ok();
    }

    #[tokio::test]
    async fn parallel_pages_match_sequential_in_order() {
        let dir = std::env::temp_dir().join(format!("zorramanga-pages-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<PathBuf> = (0..12u32).map(|i| {
            let (w, h) = if i == 5 { (300, 200) } else { (200 + i * 7, 300) }; // page 5 is a spread: splits in two
            let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 3 + i) as u8, (y + i * 20) as u8, (i * 17) as u8]));
            let p = dir.join(format!("{i:02}.png"));
            image::DynamicImage::ImageRgb8(img).save(&p).unwrap();
            p
        }).collect();
        let o = Opts { width: 100, height: 150, grayscale: true, split: true, crop: false, rtl: false, quality: 85 };
        let seq: Vec<Vec<Vec<u8>>> = files.iter().enumerate().map(|(i, p)| kobo::process_page(&std::fs::read(p).unwrap(), &o, i > 0).unwrap()).collect();
        let par: Vec<Vec<Vec<u8>>> = page_stream(files, Some(o)).map(|r| r.unwrap().unwrap()).collect().await;
        assert_eq!(seq.iter().map(Vec::len).sum::<usize>(), 13);
        assert_eq!(seq, par);
        std::fs::remove_dir_all(&dir).ok();
    }
}
