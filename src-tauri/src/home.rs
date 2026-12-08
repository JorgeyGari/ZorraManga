//! Home page rows: AniList trending plus recent activity in the sources.
use crate::anilist;
use crate::http;
use crate::model::{Manga, Res};
use crate::sources::mangadex;
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ROW: usize = 12;
const MAX_SHELVES: usize = 10;
const CACHE_TTL: Duration = Duration::from_secs(600);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(10);
const MANGADEX_RECENT: &str = "MangaDex recent updates";
const LIBEL: &str = "Recently added/updated in the sources";
const FALLBACK_LABEL: &str = "Recently updated on AniList";

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub popular: Vec<Manga>,
    pub recent: Vec<Manga>,
    /// "Recently added/updated in the sources" or "Recently updated on AniList".
    pub recent_label: String,
    /// Popular shelves per genre, empty ones left out.
    pub genres: Vec<GenreRow>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct GenreRow {
    pub genre: String,
    pub items: Vec<Manga>,
}

/// Shown when the user picked none.
const GENRES: [&str; 6] = ["Action", "Romance", "Fantasy", "Comedy", "Horror", "Slice of Life"];

#[derive(Default)]
pub struct HomeCache(Mutex<Option<(Instant, Vec<String>, Feed)>>);

/// MangaDex is the primary source feed; AniList keeps the row populated if it fails.
pub fn recent_from_sources(v: &Value) -> Vec<Manga> {
    mangadex::parse_recent(v)
}

/// The UI and metadata key everything on the AniList id, so give each MangaDex card the id and cover
/// of its AniList title match (MangaDex hotlinked covers do not load in the webview, AniList's do).
/// Unmatched or duplicate entries are dropped.
async fn resolve_ids(c: &reqwest::Client, items: Vec<Manga>) -> Vec<Manga> {
    let names: Vec<String> = items.iter().map(|m| m.title.clone()).collect();
    let Ok(found) = anilist::match_titles(c, &names).await else { return vec![] };
    let mut seen = std::collections::HashSet::new();
    items.into_iter().zip(found).filter_map(|(mut m, a)| {
        let a = a?;
        m.id = a.id;
        if !a.cover_url.is_empty() { m.cover_url = a.cover_url; }
        seen.insert(m.id).then_some(m)
    }).collect()
}

async fn recent_row(c: &reqwest::Client) -> Res<(Vec<Manga>, &'static str)> {
    let q = [
        ("limit", ROW.to_string()),
        ("order[updatedAt]", "desc".into()),
        ("includes[]", "cover_art".into()),
        ("contentRating[]", "safe".into()),
        ("contentRating[]", "suggestive".into()),
    ];
    if let Ok(v) = http::get_json(c, "https://api.mangadex.org/manga", &q, MANGADEX_RECENT).await {
        let items = resolve_ids(c, recent_from_sources(&v)).await;
        if !items.is_empty() {
            return Ok((items, LIBEL));
        }
    }
    let items = anilist::listing(c, "UPDATED_AT_DESC", ROW as u32).await?;
    if items.is_empty() {
        return Err("No recent updates available".into());
    }
    Ok((items, FALLBACK_LABEL))
}

/// Never fails: a row that cannot be loaded is empty. Cached for 10 minutes.
pub async fn feed(c: &reqwest::Client, cache: &HomeCache, fav: &[String]) -> Feed {
    let genres: Vec<String> = if fav.is_empty() { GENRES.iter().map(|g| g.to_string()).collect() } else { fav.iter().take(MAX_SHELVES).cloned().collect() };
    if let Some((t, k, f)) = &*cache.0.lock().expect("home cache lock") {
        if t.elapsed() < CACHE_TTL && *k == genres {
            return f.clone();
        }
    }
    let both = async {
        tokio::join!(
            async { anilist::listing(c, "TRENDING_DESC", ROW as u32).await.unwrap_or_default() },
            async { recent_row(c).await.unwrap_or_default() },
            async { anilist::genre_listings(c, &genres, ROW as u32).await.unwrap_or_default() },
        )
    };
    let Ok((popular, (recent, label), by_genre)) = tokio::time::timeout(TOTAL_TIMEOUT, both).await else { return Feed::default() };
    let rows = genres.iter().zip(by_genre).filter(|(_, v)| !v.is_empty()).map(|(g, items)| GenreRow { genre: g.clone(), items }).collect();
    let f = Feed { popular, recent, recent_label: label.to_string(), genres: rows };
    if !f.popular.is_empty() || !f.recent.is_empty() {
        *cache.0.lock().expect("home cache lock") = Some((Instant::now(), genres, f.clone()));
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mangadex_recent_fixture() {
        let v: Value = serde_json::from_str(r#"{"data":[{
          "id":"11111111-2222-3333-4444-555555555555","type":"manga",
          "attributes":{"title":{"en":"Akane-banashi"},"description":{"en":"Rakugo."},"status":"ongoing","year":2022,"lastChapter":"10","lastVolume":"2",
            "tags":[{"attributes":{"name":{"en":"Drama"}}},{"attributes":{"name":{"en":"Shonen"}}}]},
          "relationships":[{"type":"cover_art","id":"cover-1","attributes":{"fileName":"abc.jpg"}},{"type":"author","id":"a"}]
        }]}"#).unwrap();
        let items = recent_from_sources(&v);
        assert_eq!(items.len(), 1);
        let m = &items[0];
        assert_eq!(m.title, "Akane-banashi");
        assert_eq!(m.year, Some(2022));
        assert_eq!(m.chapters, Some(10));
        assert_eq!(m.volumes, Some(2));
        assert_eq!(m.genres, ["Drama", "Shonen"]);
        assert_eq!(m.cover_url, "https://uploads.mangadex.org/covers/11111111-2222-3333-4444-555555555555/abc.jpg.512.jpg");
        assert_eq!(m.status, "RELEASING");
        assert_ne!(m.id, 0);
    }

    #[test]
    fn parses_anilist_fallback_fixture() {
        let v: Value = serde_json::from_str(r#"{"data":{"Page":{"media":[
          {"id":30696,"title":{"romaji":"Hayate no Gotoku!","english":"Hayate The Combat Butler"},"coverImage":{"large":"https://x/h.jpg"},
           "startDate":{"year":2007},"status":"FINISHED","chapters":570,"volumes":null,"description":"Butler.","genres":["Comedy"],"averageScore":70}
        ]}}}"#).unwrap();
        let items = anilist::parse(&v).unwrap().items;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, 30696);
        assert_eq!(items[0].title, "Hayate The Combat Butler");
        assert_eq!(items[0].cover_url, "https://x/h.jpg");
    }

    #[test]
    fn cache_expires_after_ten_minutes() {
        let cache = HomeCache::default();
        let feed = Feed { popular: vec![], recent: vec![], recent_label: LIBEL.into(), genres: vec![] };
        *cache.0.lock().unwrap() = Some((Instant::now() - CACHE_TTL - Duration::from_secs(1), vec![], feed.clone()));
        let cached = cache.0.lock().unwrap().as_ref().is_some_and(|(t, _, _)| t.elapsed() < CACHE_TTL);
        assert!(!cached);
    }
}
