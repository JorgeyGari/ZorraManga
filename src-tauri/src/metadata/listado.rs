//! listadomanga.es scraper: site search (it also matches the original title) + collection pages.
use super::fuzzy::{self, norm, strip_trailing_parens};
use super::{Ctx, Metadata, MetadataProvider, VolumeInfo};
use crate::http;
use crate::model::Res;
use async_trait::async_trait;
use scraper::{ElementRef, Html, Selector};
use std::time::Duration;

const BASE: &str = "https://www.listadomanga.es";
const COLLECTION: &str = "/coleccion/";
/// Search queries per lookup / collection pages fetched to check the original title.
const MAX_QUERIES: usize = 3;
const MAX_PAGES: usize = 4;

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn text(e: ElementRef) -> String {
    e.text().collect::<String>().trim().to_string()
}

/// Search results page -> (collection slug, title).
pub fn parse_search(html: &str) -> Vec<(String, String)> {
    let doc = Html::parse_document(html);
    let mut out: Vec<(String, String)> = Vec::new();
    for a in doc.select(&sel("li.tarjeta-coleccion p a")) {
        let Some(slug) = a.value().attr("href").and_then(|h| h.strip_prefix(COLLECTION)) else { continue };
        if !out.iter().any(|(s, _)| s == slug) {
            out.push((slug.to_string(), text(a)));
        }
    }
    out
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

pub fn parse_collection(html: &str) -> Res<Collection> {
    let doc = Html::parse_document(html);
    let h1 = doc.select(&sel("h1")).next().ok_or("ListadoManga: collection page has no title (site layout changed?)")?;
    let mut c = Collection { title: text(h1), ..Default::default() };
    for row in doc.select(&sel("dl.datos-bibliograficos > div")) {
        let (Some(dt), Some(dd)) = (row.select(&sel("dt")).next(), row.select(&sel("dd")).next()) else { continue };
        // dd text without the social-link list next to a publisher
        let value: String = dd.children().filter(|n| n.value().as_element().is_none_or(|e| e.name() != "ul")).filter_map(ElementRef::wrap).map(text).chain(dd.children().filter_map(|n| n.value().as_text().map(|t| t.trim().to_string()))).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        let links = dd.select(&sel("a.enlace-entidad")).map(text).filter(|t| !t.is_empty()).collect();
        c.fields.push((norm(&text(dt)), value, links));
    }
    if let Some(s) = doc.select(&sel("section.sinopsis .texto-heredado")).next() {
        c.synopsis = text(s);
    }
    for li in doc.select(&sel("li.tarjeta-numero")) {
        let period = li.select(&sel("a.fecha-periodo")).next().map(|a| a.value());
        c.volumes.push(Vol {
            num: li.select(&sel(".insignia-numero")).next().and_then(|n| text(n).parse().ok()),
            year: period.and_then(|p| p.attr("data-anio")).and_then(|y| y.parse().ok()),
            month: period.and_then(|p| p.attr("data-mes")).and_then(|m| m.parse().ok()),
            cover: li.select(&sel("img.portada")).next().and_then(|i| i.value().attr("src")).map(String::from),
        });
    }
    Ok(c)
}

/// Collection -> metadata (Spanish edition data). `id` is the collection slug.
pub fn to_metadata(id: &str, c: &Collection) -> Metadata {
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
        links: vec![format!("{BASE}{COLLECTION}{id}")],
        spanish_edition: true,
        ..Default::default()
    };
    m.ids.listadomanga = Some(id.to_string());
    m
}

/// How well a collection matches any query title: its Spanish title or its original title
/// ("Oyasumi Punpun (おやすみプンプン)" -> "Oyasumi Punpun").
fn collection_score(titles: &[String], c: &Collection) -> f32 {
    let original = c.field("Título original").map(|f| f.1.as_str()).unwrap_or("");
    titles.iter().flat_map(|q| [&c.title, original].into_iter().map(move |t| fuzzy::score(q, t))).fold(0.0, f32::max)
}

pub struct ListadoManga {
    c: reqwest::Client,
}

impl ListadoManga {
    pub fn new(c: reqwest::Client) -> Self {
        Self { c }
    }

    async fn get(&self, req: reqwest::RequestBuilder) -> Res<String> {
        http::send(req, "ListadoManga").await?.text().await.map_err(|e| format!("ListadoManga: {e}"))
    }
}

#[async_trait]
impl MetadataProvider for ListadoManga {
    async fn fetch(&self, ctx: &Ctx) -> Res<Option<Metadata>> {
        let mut cands: Vec<(String, String)> = Vec::new();
        for q in ctx.titles.iter().take(MAX_QUERIES) {
            for hit in parse_search(&self.get(self.c.get(format!("{BASE}/buscar")).query(&[("q", q.as_str())])).await?) {
                if !cands.iter().any(|c| c.0 == hit.0) {
                    cands.push(hit);
                }
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        // Castellano/untagged editions first
        let pref = |t: &str| !["(catal", "(euskera", "(galego"].iter().any(|k| t.to_lowercase().contains(k));
        cands.sort_by_key(|c| !pref(&c.1));
        // Several Spanish editions of one series: take the most complete one (most volumes).
        let mut best: Option<(usize, f32, String, Collection)> = None;
        for (slug, _) in cands.into_iter().take(MAX_PAGES) {
            let Ok(html) = self.get(self.c.get(format!("{BASE}{COLLECTION}{slug}"))).await else { continue };
            let Ok(col) = parse_collection(&html) else { continue };
            let score = collection_score(&ctx.titles, &col);
            if score >= fuzzy::MATCH_THRESHOLD && best.as_ref().is_none_or(|b| col.volumes.len() > b.0) {
                best = Some((col.volumes.len(), score, slug, col));
            }
        }
        Ok(best.map(|(_, score, slug, col)| {
            let mut m = to_metadata(&slug, &col);
            m.match_confidence = Some(score.min(1.0));
            m
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = include_str!("fixtures/search.html");
    const COLLECTION_PAGE: &str = include_str!("fixtures/collection.html");

    #[test]
    fn search_results() {
        let hits = parse_search(SEARCH);
        assert_eq!(hits[0], ("buenas-noches-punpun-mnaxd".to_string(), "Buenas Noches, Punpun".to_string()));
        assert_eq!(hits.len(), 2);
    }

    #[test]
    fn collection_page() {
        let c = parse_collection(COLLECTION_PAGE).unwrap();
        assert_eq!(c.title, "Berserk (Maximum) (Castellano)");
        assert_eq!(c.volumes.len(), 2);
        assert_eq!((c.volumes[0].num, c.volumes[0].year, c.volumes[0].month), (Some(1), Some(2017), Some(6)));
        let m = to_metadata("berserk-maximum-castellano-qcnkj", &c);
        assert_eq!(m.title, "Berserk");
        assert_eq!(m.publisher.as_deref(), Some("Panini Manga"));
        assert_eq!(m.authors, ["Kentaro Miura"]);
        assert_eq!(m.artists, ["Kentaro Miura", "Studio Gaga"]);
        assert_eq!(m.volumes, Some(22));
        assert!(m.summary.starts_with("Edición de lujo"), "{}", m.summary);
        assert!(!m.summary.contains("Sinopsis de"));
        assert_eq!(m.volume_info[0].release_date.as_deref(), Some("2017-06"));
        assert!(m.volume_info[0].cover_url.as_deref().unwrap().starts_with("https://cdn.listadomanga.es/"));
        assert_eq!(m.ids.listadomanga.as_deref(), Some("berserk-maximum-castellano-qcnkj"));
        assert!(m.spanish_edition);
        assert_eq!(m.rtl, Some(true));
    }

    /// The Spanish title shares nothing with the romaji; the "Título original" field does.
    #[test]
    fn matches_by_original_title() {
        let c = parse_collection(include_str!("fixtures/punpun.html")).unwrap();
        assert_eq!(c.title, "Buenas Noches, Punpun");
        assert!(collection_score(&["Oyasumi Punpun".to_string()], &c) >= fuzzy::MATCH_THRESHOLD);
        assert!(collection_score(&["Berserk".to_string()], &c) < fuzzy::MATCH_THRESHOLD);
    }

    #[test]
    fn rejects_non_collection_page() {
        assert!(parse_collection("<html><body>nope</body></html>").is_err());
    }
}
