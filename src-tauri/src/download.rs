use crate::comicinfo;
use crate::kobo::{self, Opts};
use crate::model::{Chapter, Manga, Progress, Res, Settings};
use crate::sources::Source;
use futures_util::{stream, StreamExt};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const PAGE_CONCURRENCY: usize = 4;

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

/// Write pages + ComicInfo.xml to `path` atomically (`.part` then rename).
pub fn write_cbz(path: &Path, pages: &[Vec<u8>], info: &str) -> Res<()> {
    let tmp = path.with_extension("cbz.part");
    let build = || -> Result<(), Box<dyn std::error::Error>> {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (i, b) in pages.iter().enumerate() {
            z.start_file(format!("{:04}.{}", i + 1, sniff_ext(b)), stored)?;
            z.write_all(b)?;
        }
        z.start_file("ComicInfo.xml", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated))?;
        z.write_all(info.as_bytes())?;
        z.finish()?;
        Ok(())
    };
    let r = build().map_err(|e| format!("Cannot write {}: {e} (check the output folder is writable and has free space)", path.display()));
    match r {
        Ok(()) => std::fs::rename(&tmp, path).map_err(|e| format!("Cannot finalize {}: {e}", path.display())),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

pub struct Job {
    pub id: String,
    pub manga: Manga,
    pub source_id: String,
    pub chapter_ids: Vec<String>,
    pub settings: Settings,
    pub cancel: Arc<AtomicBool>,
}

/// Runs one job to completion. `emit` receives every progress event.
pub async fn run(job: Job, source: Box<dyn Source>, http: reqwest::Client, emit: impl Fn(Progress) + Send + Sync + Clone + 'static) {
    let ev = |chapter: &str, state: &'static str, done: u32, total: u32, path: Option<String>, error: Option<String>| {
        emit(Progress { job_id: job.id.clone(), chapter_id: chapter.to_string(), state, done, total, path, error })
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
    let series_dir = PathBuf::from(&job.settings.output_dir).join(sanitize(&job.manga.title));
    for cid in &job.chapter_ids {
        if job.cancel.load(Ordering::Relaxed) {
            ev(cid, "cancelled", 0, 0, None, None);
            continue;
        }
        let Some(chapter) = all.iter().find(|c| &c.id == cid) else {
            ev(cid, "error", 0, 0, None, Some("Chapter no longer listed by the source; refresh the chapter list.".into()));
            continue;
        };
        match one_chapter(&job, &*source, &http, chapter, &series_dir, &ev).await {
            Ok(Some(p)) => ev(cid, "done", 1, 1, Some(p), None),
            Ok(None) => ev(cid, "cancelled", 0, 0, None, None),
            Err(e) => ev(cid, "error", 0, 0, None, Some(e)),
        }
    }
}

async fn one_chapter(
    job: &Job,
    source: &dyn Source,
    http: &reqwest::Client,
    ch: &Chapter,
    dir: &Path,
    ev: &(impl Fn(&str, &'static str, u32, u32, Option<String>, Option<String>) + Sync),
) -> Res<Option<String>> {
    let s = &job.settings;
    let urls = source.pages(&ch.id).await?;
    if urls.is_empty() {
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
        rtl: s.rtl,
        quality: 85,
    });
    let mut pages: Vec<Vec<u8>> = Vec::with_capacity(urls.len());
    let mut results = stream::iter(urls.into_iter().map(|u| {
        let http = http.clone();
        let opts = opts.clone();
        async move {
            let bytes = crate::http::get_bytes(&http, &u).await?;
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
    ev(&ch.id, "packing", total, total, None, None);
    let m = &job.manga;
    let xml = comicinfo::xml(&comicinfo::Info {
        series: &m.title,
        number: &ch.number,
        volume: ch.volume.as_deref(),
        title: ch.title.as_deref(),
        summary: &m.description,
        genres: &m.genres,
        lang: &s.lang,
        rtl: s.rtl,
        year: m.year,
        page_count: pages.len() as u32,
    });
    let path = dir.join(chapter_file_name(&m.title, ch));
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let p = path.clone();
    tokio::task::spawn_blocking(move || write_cbz(&p, &pages, &xml)).await.map_err(|e| e.to_string())??;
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
    fn cbz_roundtrip() {
        let p = std::env::temp_dir().join(format!("manga-tui-{}.cbz", std::process::id()));
        write_cbz(&p, &[vec![0x89, b'P', b'N', b'G'], vec![1, 2, 3]], "<ComicInfo/>").unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&p).unwrap()).unwrap();
        let names: Vec<_> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert_eq!(names, ["0001.png", "0002.jpg", "ComicInfo.xml"]);
        assert!(!p.with_extension("cbz.part").exists());
        std::fs::remove_file(p).ok();
    }
}
