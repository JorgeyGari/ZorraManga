//! Home page suggestions: AniList trending, plus series already in the output folder (or recently updated).
use crate::anilist;
use crate::metadata::fuzzy::{norm, score};
use crate::model::{Manga, Res};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const ROW: usize = 12;
const CACHE_TTL: Duration = Duration::from_secs(600);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub popular: Vec<Manga>,
    pub recent: Vec<Manga>,
}

#[derive(Default)]
pub struct HomeCache(Mutex<Option<(Instant, String, Feed)>>);

/// Series folders in `dir` that contain at least one `.cbz`, newest file first: `(folder name, mtime)`.
pub fn scan_series(dir: &Path) -> Vec<(String, SystemTime)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<(String, SystemTime)> = rd
        .flatten()
        .filter(|e| e.path().is_dir() && !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| {
            let newest = std::fs::read_dir(e.path())
                .ok()?
                .flatten()
                .filter(|f| f.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("cbz")))
                .filter_map(|f| f.metadata().ok()?.modified().ok())
                .max()?;
            Some((e.file_name().to_string_lossy().into_owned(), newest))
        })
        .collect();
    out.sort_by_key(|f| std::cmp::Reverse(f.1));
    out
}

/// Does the AniList result plausibly belong to this folder name? Folders may use the Spanish title,
/// which AniList finds through synonyms, so besides fuzzy similarity the first long word must appear in a title.
pub fn is_same_series(folder: &str, m: &Manga) -> bool {
    let titles = [Some(m.title.as_str()), m.title_native.as_deref()];
    if titles.iter().flatten().any(|t| score(folder, t) >= 0.75) {
        return true;
    }
    let first = norm(folder).split_whitespace().find(|w| w.chars().count() >= 4).map(String::from);
    first.is_some_and(|w| titles.iter().flatten().any(|t| norm(t).split_whitespace().any(|x| x == w)))
}

async fn recent_row(c: &reqwest::Client, output_dir: &str) -> Res<Vec<Manga>> {
    let folders: Vec<String> = scan_series(Path::new(output_dir)).into_iter().take(ROW).map(|f| f.0).collect();
    if !folders.is_empty() {
        let found = anilist::match_titles(c, &folders).await?;
        let mut out: Vec<Manga> = Vec::new();
        for (folder, m) in folders.iter().zip(found) {
            if let Some(m) = m.filter(|m| is_same_series(folder, m)) {
                if !out.iter().any(|o| o.id == m.id) {
                    out.push(m);
                }
            }
        }
        if !out.is_empty() {
            return Ok(out);
        }
    }
    anilist::listing(c, "UPDATED_AT_DESC", ROW as u32).await
}

/// Never fails: a row that cannot be loaded is empty. Cached for 10 minutes per output folder.
pub async fn feed(c: &reqwest::Client, cache: &HomeCache, output_dir: &str) -> Feed {
    if let Some((t, dir, f)) = &*cache.0.lock().expect("home cache lock") {
        if dir == output_dir && t.elapsed() < CACHE_TTL {
            return f.clone();
        }
    }
    let both = async {
        tokio::join!(
            async { anilist::listing(c, "TRENDING_DESC", ROW as u32).await.unwrap_or_default() },
            async { recent_row(c, output_dir).await.unwrap_or_default() },
        )
    };
    let Ok((popular, recent)) = tokio::time::timeout(TOTAL_TIMEOUT, both).await else { return Feed::default() };
    let f = Feed { popular, recent };
    if !f.popular.is_empty() || !f.recent.is_empty() {
        *cache.0.lock().expect("home cache lock") = Some((Instant::now(), output_dir.to_string(), f.clone()));
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manga(title: &str, native: Option<&str>) -> Manga {
        Manga { id: 1, title: title.into(), title_native: native.map(String::from), cover_url: String::new(), banner_url: None, year: None, status: String::new(), chapters: None, volumes: None, description: String::new(), genres: vec![], score: None }
    }

    #[test]
    fn scans_series_folders_by_newest_cbz() {
        let root = std::env::temp_dir().join(format!("manga-tui-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (dir, files) in [("Old Series", &["a.cbz"][..]), ("New Series", &["b.cbz", "cover.jpg"]), ("Only Cover", &["cover.jpg"]), (".manga-tui-tmp", &["x.cbz"])] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            for f in files {
                std::fs::write(root.join(dir).join(f), b"x").unwrap();
            }
        }
        std::fs::write(root.join("loose.cbz"), b"x").unwrap();
        let old = root.join("Old Series/a.cbz");
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(86400)).unwrap();
        let got: Vec<String> = scan_series(&root).into_iter().map(|s| s.0).collect();
        assert_eq!(got, ["New Series", "Old Series"]); // no cbz, hidden and loose files skipped; newest first
        assert!(scan_series(&root.join("missing")).is_empty());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn folder_matching() {
        let hayate = manga("Hayate The Combat Butler", Some("ハヤテのごとく"));
        assert!(is_same_series("Hayate, Mayordomo de Combate", &hayate));
        assert!(is_same_series("Hayate The Combat Butler", &hayate));
        assert!(!is_same_series("Berserk", &hayate));
        assert!(!is_same_series("One Piece", &manga("Naruto", None)));
    }
}
