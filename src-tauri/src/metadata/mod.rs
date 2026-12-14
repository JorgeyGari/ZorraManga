//! Rich metadata: several providers merged per field in priority order.
pub mod fuzzy;
mod isbn;
mod jikan;
mod listado;

use crate::model::{Manga, Res};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Ids {
    pub anilist: Option<u64>,
    pub mal: Option<u64>,
    pub listadomanga: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VolumeInfo {
    pub volume: String,
    pub isbn: Option<String>,
    /// `YYYY-MM-DD`, or `YYYY-MM` / `YYYY` when the provider is less precise.
    pub release_date: Option<String>,
    pub cover_url: Option<String>,
}

/// Merged result of `get_metadata`. A provider returns one of these with only the fields it knows;
/// empty string / list / `None` means "not provided". `score` is on a 0-10 scale.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub title: String,
    pub title_original: String,
    pub alt_titles: Vec<String>,
    pub summary: String,
    pub authors: Vec<String>,
    pub artists: Vec<String>,
    pub publisher: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub demographic: Option<String>,
    pub status: String,
    pub year: Option<u32>,
    /// `YYYY-MM-DD` of the original release when known.
    pub start_date: Option<String>,
    pub volumes: Option<u32>,
    pub chapters: Option<u32>,
    pub score: Option<f32>,
    pub cover_url: String,
    pub age_rating: Option<String>,
    /// Reading direction of the series: `Some(true)` right-to-left (manga), `Some(false)` left-to-right.
    pub rtl: Option<bool>,
    pub ids: Ids,
    pub providers: Vec<String>,
    pub field_sources: BTreeMap<String, String>,
    pub volume_info: Vec<VolumeInfo>,
    /// Web pages of the series on the providers (AniList, MAL, ListadoManga).
    pub links: Vec<String>,
    /// A Spanish edition exists (ListadoManga matched). Hint for the UI to try Eurocomics.
    pub spanish_edition: bool,
    /// Fuzzy-match confidence (0..1) of the ListadoManga match.
    pub match_confidence: Option<f32>,
}

/// What providers get to work with.
pub struct Ctx {
    /// Candidate titles for fuzzy matching: AniList romaji/english/native/synonyms.
    pub titles: Vec<String>,
    pub mal_id: Option<u64>,
}

#[async_trait]
pub trait MetadataProvider: Send + Sync {
    /// `Ok(None)` = no confident match.
    async fn fetch(&self, ctx: &Ctx) -> Res<Option<Metadata>>;
}

trait Blank {
    fn blank(&self) -> bool;
}
impl Blank for String {
    fn blank(&self) -> bool {
        self.trim().is_empty()
    }
}
impl<T> Blank for Vec<T> {
    fn blank(&self) -> bool {
        self.is_empty()
    }
}
impl<T> Blank for Option<T> {
    fn blank(&self) -> bool {
        self.is_none()
    }
}

/// Merge in the given priority order (first = highest). A non-empty field is never overwritten;
/// `fieldSources` records which provider supplied each field. `altTitles` and `links` are unions.
pub fn merge(parts: Vec<(&str, Metadata)>) -> Metadata {
    let mut m = Metadata::default();
    macro_rules! fill {
        ($p:expr, $name:expr, $($f:ident => $key:literal),*) => {$(
            if m.$f.blank() && !$p.$f.blank() {
                m.$f = $p.$f.clone();
                m.field_sources.insert($key.into(), $name.to_string());
            }
        )*};
    }
    for (name, p) in &parts {
        fill!(p, name, title => "title", title_original => "titleOriginal", summary => "summary",
            authors => "authors", artists => "artists", publisher => "publisher", genres => "genres",
            tags => "tags", demographic => "demographic", status => "status", year => "year",
            start_date => "startDate", volumes => "volumes", chapters => "chapters", score => "score",
            cover_url => "coverUrl", age_rating => "ageRating", volume_info => "volumeInfo", rtl => "rtl");
        for t in &p.alt_titles {
            if !m.alt_titles.contains(t) {
                m.alt_titles.push(t.clone());
                m.field_sources.entry("altTitles".into()).or_insert_with(|| name.to_string());
            }
        }
        for l in &p.links {
            if !m.links.contains(l) {
                m.links.push(l.clone());
            }
        }
        if m.ids.anilist.is_none() { m.ids.anilist = p.ids.anilist; }
        if m.ids.mal.is_none() { m.ids.mal = p.ids.mal; }
        if m.ids.listadomanga.is_none() { m.ids.listadomanga = p.ids.listadomanga.clone(); }
        m.spanish_edition |= p.spanish_edition;
        m.match_confidence = m.match_confidence.or(p.match_confidence);
        m.providers.push(name.to_string());
    }
    m.alt_titles.retain(|t| *t != m.title && *t != m.title_original);
    m
}

/// Minimal metadata from the AniList search result, used when every provider fails.
pub fn from_manga(m: &Manga) -> Metadata {
    let mut md = Metadata {
        title: m.title.clone(),
        title_original: m.title_native.clone().unwrap_or_default(),
        summary: m.description.clone(),
        genres: m.genres.clone(),
        status: m.status.clone(),
        year: m.year,
        volumes: m.volumes,
        chapters: m.chapters,
        score: m.score.map(|s| s / 10.0),
        cover_url: m.cover_url.clone(),
        links: vec![format!("https://anilist.co/manga/{}", m.id)],
        ..Default::default()
    };
    md.ids.anilist = Some(m.id);
    md
}

/// AniList detail response -> metadata. Falls back on the search result for what it lacks.
pub fn parse_anilist_details(v: &Value, manga: &Manga) -> Metadata {
    let n = &v["data"]["Media"];
    let mut md = from_manga(manga);
    let t = &n["title"];
    md.title = t["english"].as_str().or(t["romaji"].as_str()).map(String::from).unwrap_or(md.title);
    md.alt_titles = [t["romaji"].as_str()].into_iter().flatten().map(String::from)
        .chain(n["synonyms"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)))
        .collect();
    md.ids.mal = n["idMal"].as_u64();
    md.rtl = n["countryOfOrigin"].as_str().map(|c| c == "JP"); // KR/CN comics (manhwa/manhua) read left-to-right
    if let Some(u) = n["siteUrl"].as_str() {
        md.links = vec![u.to_string()];
    }
    if n["isAdult"].as_bool() == Some(true) {
        md.age_rating = Some("Adults Only 18+".into());
    }
    let d = &n["startDate"];
    if let (Some(y), Some(mo), Some(da)) = (d["year"].as_u64(), d["month"].as_u64(), d["day"].as_u64()) {
        md.start_date = Some(format!("{y}-{mo:02}-{da:02}"));
    }
    const DEMOGRAPHICS: [&str; 4] = ["Shounen", "Seinen", "Shoujo", "Josei"];
    let tags: Vec<&Value> = n["tags"].as_array().into_iter().flatten().filter(|t| t["isMediaSpoiler"].as_bool() != Some(true)).collect();
    md.demographic = tags.iter().filter_map(|t| t["name"].as_str()).find(|t| DEMOGRAPHICS.contains(t)).map(String::from);
    md.tags = tags.iter().filter(|t| t["rank"].as_u64().unwrap_or(0) >= 50).filter_map(|t| t["name"].as_str())
        .filter(|t| !DEMOGRAPHICS.contains(t)).take(15).map(String::from).collect();
    for e in n["staff"]["edges"].as_array().into_iter().flatten() {
        let (Some(role), Some(name)) = (e["role"].as_str(), e["node"]["name"]["full"].as_str()) else { continue };
        let push = |v: &mut Vec<String>| if !v.iter().any(|x| x == name) { v.push(name.into()) };
        if role.contains("Story") { push(&mut md.authors); }
        if role.contains("Art") { push(&mut md.artists); }
    }
    md
}

type MetaCell = std::sync::Arc<tokio::sync::OnceCell<Metadata>>;
type MetaCache = std::sync::Mutex<HashMap<(u64, String, bool), (std::time::Instant, MetaCell)>>;
type DetailsCache = std::sync::Mutex<HashMap<u64, std::sync::Arc<tokio::sync::OnceCell<Res<Value>>>>>;
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(600);

pub struct Providers {
    cache: MetaCache,
    details: DetailsCache,
    listado: listado::ListadoManga,
    jikan: jikan::Jikan,
    http: reqwest::Client,
    cache_dir: PathBuf,
}

impl Providers {
    pub fn new(c: reqwest::Client, cache_dir: PathBuf) -> Self {
        Self {
            cache: Default::default(),
            details: Default::default(),
            listado: listado::ListadoManga::new(c.clone()),
            jikan: jikan::Jikan::new(c.clone()),
            http: c,
            cache_dir,
        }
    }

    /// One AniList detail request per series, shared by source search, details and downloads.
    fn details_cell(&self, id: u64) -> std::sync::Arc<tokio::sync::OnceCell<Res<Value>>> {
        self.details.lock().expect("details cache lock").entry(id).or_default().clone()
    }

    /// Spanish/localised names for Telegram, without waiting for the full merged metadata.
    /// The AniList request is the same shared one that `get_cached` uses.
    pub async fn titles_for_sources(&self, manga: &Manga) -> Vec<String> {
        let d = self.details_cell(manga.id).get_or_init(|| crate::anilist::details(&self.http, manga.id)).await.clone().ok();
        let mut titles = vec![manga.title.clone()];
        titles.extend(manga.title_native.clone());
        if let Some(d) = d {
            let al = parse_anilist_details(&d, manga);
            titles.push(al.title);
            titles.extend(al.alt_titles);
        }
        let mut seen = Vec::new();
        titles.retain(|t| t.chars().count() >= 3 && !t.trim().is_empty() && {
            let k = fuzzy::norm(t);
            !k.is_empty() && !seen.contains(&k) && { seen.push(k); true }
        });
        titles
    }

    /// Like `get`, but concurrent and repeated calls for the same series share one lookup for 10 minutes
    /// (the details panel, source search and downloads all want the same metadata).
    pub async fn get_cached(&self, manga: &Manga, lang: &str, prefer_listado: bool) -> Metadata {
        let cell = {
            let mut c = self.cache.lock().expect("metadata cache lock");
            let key = (manga.id, lang.to_string(), prefer_listado);
            match c.get(&key) {
                Some((t, cell)) if t.elapsed() < CACHE_TTL => cell.clone(),
                _ => {
                    let cell = MetaCell::default();
                    c.insert(key, (std::time::Instant::now(), cell.clone()));
                    cell
                }
            }
        };
        cell.get_or_init(|| self.get(manga, lang, prefer_listado)).await.clone()
    }

    /// Never fails: providers that error or find no confident match are skipped.
    pub async fn get(&self, manga: &Manga, lang: &str, prefer_listado: bool) -> Metadata {
        let mut ctx = Ctx { titles: vec![], mal_id: None };
        let d = self.details_cell(manga.id).get_or_init(|| crate::anilist::details(&self.http, manga.id)).await.clone().ok();
        let al = d.map(|v| parse_anilist_details(&v, manga)).unwrap_or_else(|| from_manga(manga));
        let mut titles: Vec<String> = vec![manga.title.clone()];
        titles.extend(manga.title_native.clone());
        titles.push(al.title.clone());
        titles.extend(al.alt_titles.iter().take(15).cloned());
        titles.retain(|t| t.chars().count() >= 3);
        let mut seen = Vec::new();
        titles.retain(|t| { let k = fuzzy::norm(t); !k.is_empty() && !seen.contains(&k) && { seen.push(k); true } });
        ctx.titles = titles;
        ctx.mal_id = al.ids.mal;
        let (li, ji) = tokio::join!(self.listado.fetch(&ctx), async {
            // Jikan is the optional cross-check: never let it stall the call.
            tokio::time::timeout(std::time::Duration::from_secs(15), self.jikan.fetch(&ctx)).await.unwrap_or(Ok(None))
        });
        let (li, ji) = (li.ok().flatten(), ji.ok().flatten());
        let mut md = Self::combine(lang, prefer_listado, al, li, ji);
        self.add_isbns(&mut md).await;
        md
    }

    /// Best-effort Google Books ISBNs for the Spanish volumes; silent on failure.
    async fn add_isbns(&self, m: &mut Metadata) {
        let (Some(key), Some(publisher)) = (m.ids.listadomanga.clone(), m.publisher.clone()) else { return };
        let wanted: Vec<String> = m.volume_info.iter().filter(|v| v.isbn.is_none()).map(|v| v.volume.clone()).collect();
        if wanted.is_empty() || m.field_sources.get("volumeInfo").map(String::as_str) != Some("listadomanga") {
            return;
        }
        let found = isbn::lookup(&self.http, &self.cache_dir, &key, &m.title, &publisher, &wanted).await;
        let mut any = false;
        for v in &mut m.volume_info {
            if let Some(i) = found.get(&v.volume) {
                v.isbn = Some(i.clone());
                any = true;
            }
        }
        if any {
            m.providers.push("googlebooks".into());
        }
    }

    fn combine(lang: &str, prefer_listado: bool, al: Metadata, li: Option<Metadata>, ji: Option<Metadata>) -> Metadata {
        let spanish = lang.eq_ignore_ascii_case("es");
        let mut parts = vec![("anilist", al)];
        if let Some(mut li) = li {
            if !spanish {
                // Spanish text must not leak into an English download: keep only the edition hint.
                li = Metadata { ids: li.ids, links: li.links, spanish_edition: true, match_confidence: li.match_confidence, ..Default::default() };
            }
            parts.insert(if spanish && prefer_listado { 0 } else { 1 }, ("listadomanga", li));
        }
        if let Some(ji) = ji {
            parts.push(("jikan", ji));
        }
        merge(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manga() -> Manga {
        Manga { id: 30002, title: "Berserk".into(), title_native: Some("ベルセルク".into()), cover_url: "https://a/c.jpg".into(), banner_url: None, year: Some(1989), status: "RELEASING".into(), chapters: None, volumes: None, description: "d".into(), genres: vec!["Action".into()], score: Some(93.0) }
    }

    fn al() -> Metadata {
        let v: Value = serde_json::from_str(include_str!("fixtures/anilist_details.json")).unwrap();
        parse_anilist_details(&v, &manga())
    }

    fn ji() -> Metadata {
        let v: Value = serde_json::from_str(include_str!("fixtures/jikan.json")).unwrap();
        jikan::parse_entry(&v["data"][0])
    }

    fn li() -> Metadata {
        let c = listado::parse_collection(include_str!("fixtures/collection.html")).unwrap();
        let mut m = listado::to_metadata("berserk-maximum-castellano-qcnkj", &c);
        m.match_confidence = Some(1.0);
        m
    }

    #[test]
    fn anilist_details_fixture() {
        let m = al();
        assert_eq!((m.ids.anilist, m.ids.mal, m.demographic.as_deref()), (Some(30002), Some(2), Some("Seinen")));
        assert_eq!(m.start_date.as_deref(), Some("1989-08-25"));
        assert_eq!(m.rtl, Some(true)); // JP
        assert_eq!(m.authors, ["Kentarou Miura", "Kouji Mori"]);
        assert_eq!(m.artists, ["Kentarou Miura", "Studio Gaga"]);
        assert_eq!(m.tags, ["Tragedy", "Demons"]); // spoiler, low-rank and demographic tags dropped
        assert_eq!(m.score, Some(9.3));
        assert!(m.alt_titles.contains(&"Beruseruku".to_string()));
    }

    #[test]
    fn spanish_prefers_listado_and_records_sources() {
        let m = Providers::combine("es", true, al(), Some(li()), Some(ji()));
        assert_eq!(m.providers, ["listadomanga", "anilist", "jikan"]);
        assert_eq!(m.publisher.as_deref(), Some("Panini Manga")); // not Jikan's magazine
        assert!(m.summary.starts_with("Edición de lujo"));
        assert_eq!(m.field_sources["summary"], "listadomanga");
        assert_eq!(m.field_sources["publisher"], "listadomanga");
        assert_eq!(m.field_sources["demographic"], "anilist"); // listado lacks it
        assert_eq!(m.field_sources["tags"], "anilist"); // first non-empty wins, never overwritten
        assert_eq!(m.field_sources["score"], "anilist");
        assert_eq!((m.ids.anilist, m.ids.mal, m.ids.listadomanga.as_deref()), (Some(30002), Some(2), Some("berserk-maximum-castellano-qcnkj")));
        assert!(m.spanish_edition && m.volume_info.len() == 2);
        assert_eq!(m.links.len(), 3);
    }

    #[test]
    fn english_download_ignores_spanish_text() {
        let m = Providers::combine("en", true, al(), Some(li()), Some(ji()));
        assert_eq!(m.providers, ["anilist", "listadomanga", "jikan"]);
        assert!(!m.summary.starts_with("Edición"));
        assert_eq!(m.publisher.as_deref(), Some("Young Animal"));
        assert!(m.spanish_edition && m.volume_info.is_empty());
        assert_eq!(m.ids.listadomanga.as_deref(), Some("berserk-maximum-castellano-qcnkj"));
    }

    #[test]
    fn jikan_fills_gaps_and_failures_degrade() {
        let mut a = al();
        a.summary.clear();
        a.demographic = None;
        let m = Providers::combine("en", true, a, None, Some(ji()));
        assert_eq!(m.field_sources["summary"], "jikan");
        assert_eq!(m.field_sources["demographic"], "jikan");
        assert_eq!(m.field_sources["title"], "anilist");
        let only = Providers::combine("en", true, from_manga(&manga()), None, None);
        assert_eq!((only.title.as_str(), only.providers.as_slice()), ("Berserk", &["anilist".to_string()][..]));
    }

    #[test]
    fn prefer_flag_off_puts_listado_after_anilist() {
        let m = Providers::combine("es", false, al(), Some(li()), None);
        assert_eq!(m.field_sources["summary"], "anilist");
        assert_eq!(m.field_sources["publisher"], "listadomanga");
    }

    #[test]
    fn json_shape_is_camel_case() {
        let v = serde_json::to_value(al()).unwrap();
        for k in ["titleOriginal", "altTitles", "coverUrl", "ageRating", "fieldSources", "volumeInfo", "spanishEdition", "ids", "providers"] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
    }

    // Live: cargo test -- --ignored
    #[tokio::test]
    #[ignore]
    async fn live_listadomanga_and_jikan() {
        let c = crate::http::client();
        let dir = std::env::temp_dir().join("zorramanga-live");
        let p = Providers::new(c, dir);
        let m = p.get(&manga(), "es", true).await;
        eprintln!("{}", serde_json::to_string_pretty(&m).unwrap());
        assert!(m.providers.contains(&"listadomanga".to_string()), "listadomanga: {:?}", m.providers);
        assert!(m.providers.contains(&"jikan".to_string()), "jikan: {:?}", m.providers);
    }
}
