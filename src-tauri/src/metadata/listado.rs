//! listadomanga.es scraper (ported from the Python app): title index cached 7 days, collection pages.
use super::fuzzy::{self, norm, strip_trailing_parens};
use super::{Ctx, Metadata, MetadataProvider, VolumeInfo};
use crate::http;
use crate::model::Res;
use async_trait::async_trait;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

const BASE: &str = "https://www.listadomanga.es";
const COVER: &str = "https://static.listadomanga.com/";
const INDEX_TTL: u64 = 7 * 86400;

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn text(e: ElementRef) -> String {
    e.text().collect::<String>().trim().to_string()
}

/// Letter index page -> (collection id, title).
pub fn parse_index(html: &str) -> Vec<(u32, String)> {
    let doc = Html::parse_document(html);
    let mut out: Vec<(u32, String)> = Vec::new();
    for a in doc.select(&sel("a[href*=\"coleccion.php?id=\"]")) {
        let id = a.value().attr("href").and_then(|h| h.rsplit("id=").next()).and_then(|d| d.parse::<u32>().ok());
        if let Some(id) = id {
            if !out.iter().any(|(i, _)| *i == id) {
                out.push((id, text(a)));
            }
        }
    }
    out
}

fn parse_letters(html: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let mut v: Vec<String> = doc
        .select(&sel("a[href*=\"lista.php?letra=\"]"))
        .filter_map(|a| a.value().attr("href").and_then(|h| h.rsplit("letra=").next()).map(String::from))
        .collect();
    v.sort_by_key(|l| l.parse::<u32>().unwrap_or(0));
    v.dedup();
    v
}

#[derive(Debug, Default, PartialEq)]
pub struct Vol {
    pub num: Option<u32>,
    pub year: Option<u32>,
    pub month: Option<u32>,
    pub cover: Option<String>,
}

#[derive(Debug, Default)]
pub struct Collection {
    pub title: String,
    /// (normalised label, value, link texts)
    pub fields: Vec<(String, String, Vec<String>)>,
    pub synopsis: String,
    pub volumes: Vec<Vol>,
}

impl Collection {
    fn field(&self, label: &str) -> Option<&(String, String, Vec<String>)> {
        self.fields.iter().find(|f| f.0 == norm(label))
    }
    fn names(&self, label: &str) -> Vec<String> {
        match self.field(label) {
            Some((_, v, l)) if l.is_empty() => if v.is_empty() { vec![] } else { vec![v.clone()] },
            Some((_, _, l)) => l.clone(),
            None => vec![],
        }
    }
}

fn digits_after(s: &str, key: &str) -> Option<u32> {
    let rest = &s[s.find(key)? + key.len()..];
    rest.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()
}

/// The `<b>Label:</b> value<br/>` block under the h1 -> label/value/link triples.
fn parse_fields(block_html: &str) -> Vec<(String, String, Vec<String>)> {
    let mut out = Vec::new();
    let marked = block_html.replace("<br/>", "\u{1}").replace("<br />", "\u{1}").replace("<br>", "\u{1}");
    for chunk in marked.split('\u{1}') {
        let frag = Html::parse_fragment(chunk);
        let Some(b) = frag.select(&sel("b")).next() else { continue };
        let label = text(b).trim_end_matches(':').trim().to_string();
        let all: String = frag.root_element().text().collect();
        let value = all.find(&text(b)).map(|p| all[p + text(b).len()..].trim().to_string()).unwrap_or_default();
        let links = frag.select(&sel("a")).map(text).filter(|t| !t.is_empty()).collect();
        out.push((norm(&label), value, links));
    }
    out
}

pub fn parse_collection(html: &str) -> Res<Collection> {
    let doc = Html::parse_document(html);
    let h1 = doc.select(&sel("h1")).next().ok_or("ListadoManga: collection page has no title (site layout changed?)")?;
    let mut c = Collection { title: text(h1), ..Default::default() };
    if let Some(td) = h1.parent().and_then(ElementRef::wrap) {
        c.fields = parse_fields(&td.inner_html());
    }
    for h2 in doc.select(&sel("h2")) {
        if text(h2).starts_with("Sinopsis") {
            if let Some(p) = h2.parent().and_then(ElementRef::wrap) {
                c.synopsis = text(p).replacen(&text(h2), "", 1).trim().to_string();
            }
        }
    }
    for img in doc.select(&sel("img.portada")) {
        let Some(td) = img.ancestors().filter_map(ElementRef::wrap).find(|e| e.value().name() == "td") else { continue };
        let lines: Vec<String> = td.text().map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect();
        let joined = lines.join(" ");
        let num = joined.rfind(['º', '°']).and_then(|i| digits_after(&joined[i..], if joined[i..].starts_with('º') { "º" } else { "°" }));
        let date_href: String = td.select(&sel("a")).filter_map(|a| a.value().attr("href")).filter(|h| h.contains("mes=")).collect();
        let cover = img.value().attr("data-portada").map(|d| format!("{COVER}{d}")).or_else(|| img.value().attr("src").map(String::from));
        c.volumes.push(Vol { num, year: digits_after(&date_href, "ano="), month: digits_after(&date_href, "mes="), cover });
    }
    Ok(c)
}

/// Collection -> metadata (Spanish edition data).
pub fn to_metadata(id: u32, c: &Collection) -> Metadata {
    let title = strip_trailing_parens(&c.title).to_string();
    let authors = c.names("Guion");
    let artists = c.names("Dibujo");
    let authors = if authors.is_empty() { c.names("Autor") } else { authors };
    let publisher = c.names("Editorial española").into_iter().next();
    let first = c.volumes.iter().find_map(|v| v.cover.clone());
    let mut m = Metadata {
        title,
        title_original: c.field("Título original").map(|f| f.1.clone()).unwrap_or_default(),
        summary: c.synopsis.clone(),
        authors,
        artists,
        publisher,
        volumes: c.field("Números en castellano").and_then(|f| digits_after(&f.1, "")).or((!c.volumes.is_empty()).then_some(c.volumes.len() as u32)),
        // "Oriental" = read like Japanese manga (right-to-left)
        rtl: c.field("Sentido de lectura").map(|f| norm(&f.1).starts_with("oriental")),
        cover_url: first.unwrap_or_default(),
        volume_info: c
            .volumes
            .iter()
            .filter_map(|v| {
                Some(VolumeInfo {
                    volume: v.num?.to_string(),
                    isbn: None, // not published on the collection page
                    release_date: v.year.map(|y| v.month.map_or(format!("{y}"), |mo| format!("{y}-{mo:02}"))),
                    cover_url: v.cover.clone(),
                })
            })
            .collect(),
        links: vec![format!("{BASE}/coleccion.php?id={id}")],
        spanish_edition: true,
        ..Default::default()
    };
    m.ids.listadomanga = Some(id.to_string());
    m
}

#[derive(Serialize, Deserialize)]
struct IndexCache {
    ts: u64,
    items: Vec<(u32, String)>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

type Index = std::sync::Arc<Vec<(u32, String)>>;

pub struct ListadoManga {
    c: reqwest::Client,
    cache_path: PathBuf,
    index: Mutex<Option<Index>>,
}

impl ListadoManga {
    pub fn new(c: reqwest::Client, cache_path: PathBuf) -> Self {
        Self { c, cache_path, index: Mutex::new(None) }
    }

    async fn page(&self, path: &str) -> Res<String> {
        let resp = http::send(self.c.get(format!("{BASE}/{path}")), "ListadoManga").await?;
        resp.text().await.map_err(|e| format!("ListadoManga: {e}"))
    }

    /// Memory, then disk cache (7 days), then ~28 polite requests.
    async fn index(&self) -> Res<Index> {
        let mut guard = self.index.lock().await;
        if let Some(i) = &*guard {
            return Ok(i.clone());
        }
        if let Some(cache) = std::fs::read_to_string(&self.cache_path).ok().and_then(|s| serde_json::from_str::<IndexCache>(&s).ok()) {
            if now().saturating_sub(cache.ts) < INDEX_TTL && !cache.items.is_empty() {
                let a = std::sync::Arc::new(cache.items);
                *guard = Some(a.clone());
                return Ok(a);
            }
        }
        let mut items: Vec<(u32, String)> = Vec::new();
        for letter in parse_letters(&self.page("lista.php").await?) {
            for e in parse_index(&self.page(&format!("lista.php?letra={letter}")).await?) {
                if !items.iter().any(|i| i.0 == e.0) {
                    items.push(e);
                }
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        if items.is_empty() {
            return Err("ListadoManga: title index came back empty (site layout changed?)".into());
        }
        if let Some(dir) = self.cache_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.cache_path, serde_json::to_string(&IndexCache { ts: now(), items: items.clone() }).unwrap_or_default());
        let a = std::sync::Arc::new(items);
        *guard = Some(a.clone());
        Ok(a)
    }
}

#[async_trait]
impl MetadataProvider for ListadoManga {
    async fn fetch(&self, ctx: &Ctx) -> Res<Option<Metadata>> {
        let index = self.index().await?;
        let ranked = fuzzy::rank(&ctx.titles, &index);
        // Several Spanish editions of one series: take the most complete one (most volumes).
        let mut best: Option<(usize, f32, u32, Collection)> = None;
        for (score, (id, _)) in ranked.into_iter().take(3) {
            let Ok(html) = self.page(&format!("coleccion.php?id={id}")).await else { continue };
            let Ok(col) = parse_collection(&html) else { continue };
            if best.as_ref().is_none_or(|b| col.volumes.len() > b.0) {
                best = Some((col.volumes.len(), score, *id, col));
            }
        }
        Ok(best.map(|(_, score, id, col)| {
            let mut m = to_metadata(id, &col);
            m.match_confidence = Some(score.min(1.0));
            m
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = include_str!("fixtures/index.html");
    const COLLECTION: &str = include_str!("fixtures/collection.html");

    #[test]
    fn index_and_match() {
        let idx = parse_index(INDEX);
        assert!(idx.contains(&(2689, "Berserk (Maximum) (Castellano)".to_string())));
        let ranked = fuzzy::rank(&["Berserk".to_string()], &idx);
        let ids: Vec<u32> = ranked.iter().map(|r| r.1 .0).collect();
        assert!(ids.contains(&1505) && ids.contains(&2689));
        assert!(!ids.contains(&3190), "guide book must not match: {ids:?}");
        assert!(fuzzy::rank(&["Totally Unrelated Series".to_string()], &idx).is_empty());
    }

    #[test]
    fn collection_page() {
        let c = parse_collection(COLLECTION).unwrap();
        assert_eq!(c.title, "Berserk (Maximum) (Castellano)");
        assert_eq!(c.volumes.len(), 2);
        assert_eq!((c.volumes[0].num, c.volumes[0].year, c.volumes[0].month), (Some(1), Some(2017), Some(6)));
        let m = to_metadata(2689, &c);
        assert_eq!(m.title, "Berserk");
        assert_eq!(m.publisher.as_deref(), Some("Panini Manga"));
        assert_eq!(m.authors, ["Kentaro Miura"]);
        assert_eq!(m.artists, ["Kentaro Miura", "Studio Gaga"]);
        assert_eq!(m.volumes, Some(22));
        assert!(m.summary.starts_with("Edición de lujo"), "{}", m.summary);
        assert!(!m.summary.contains("Sinopsis de"));
        assert_eq!(m.volume_info[0].release_date.as_deref(), Some("2017-06"));
        assert!(m.volume_info[0].cover_url.as_deref().unwrap().starts_with("https://static.listadomanga.com/"));
        assert_eq!(m.ids.listadomanga.as_deref(), Some("2689"));
        assert!(m.spanish_edition);
        assert_eq!(m.rtl, Some(true));
    }

    #[test]
    fn rejects_non_collection_page() {
        assert!(parse_collection("<html><body>nope</body></html>").is_err());
    }
}
