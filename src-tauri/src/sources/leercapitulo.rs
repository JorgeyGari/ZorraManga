use super::html::{abs, chapter_label, keep_relevant, parse, sel, text};
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use std::collections::HashSet;

const BASE: &str = "https://www.leercapitulo.co";

/// LeerCapitulo (Spanish).
pub struct LeerCapitulo {
    c: reqwest::Client,
}

impl LeerCapitulo {
    pub fn new(c: reqwest::Client) -> Self {
        Self { c }
    }
}

/// Series links look like `/manga/<id>/<slug>/`; the title link has the `lc-card-name` class (the cover link only holds a type badge).
fn parse_search(html: &str) -> Vec<SourceMatch> {
    let doc = parse(html);
    let mut seen = HashSet::new();
    doc.select(&sel("a.lc-card-name[href^='/manga/']"))
        .filter_map(|a| {
            let href = a.value().attr("href")?;
            let title = text(a);
            let is_series = href.trim_matches('/').split('/').count() == 3;
            (is_series && !title.is_empty() && seen.insert(href)).then(|| SourceMatch {
                source: "leercapitulo".into(),
                source_id: abs(BASE, href),
                title,
                lang: "es".into(),
                chapter_count: None,
                url: Some(abs(BASE, href)),
            })
        })
        .collect()
}

fn parse_chapters(html: &str) -> Vec<Chapter> {
    let doc = parse(html);
    let label = sel("span.n");
    doc.select(&sel("a.lc-chapter-row"))
        .filter_map(|a| {
            let (number, title) = chapter_label(&text(a.select(&label).next()?));
            Some(Chapter { id: abs(BASE, a.value().attr("href")?), number, volume: None, title, pages: None })
        })
        .collect()
}

fn parse_pages(html: &str) -> Vec<String> {
    parse(html).select(&sel("img[data-src^='http']")).filter_map(|i| i.value().attr("data-src").map(String::from)).collect()
}

#[async_trait]
impl Source for LeerCapitulo {
    fn id(&self) -> &'static str {
        "leercapitulo"
    }

    fn referer(&self) -> Option<&str> {
        Some(BASE)
    }

    async fn search(&self, titles: &[String], _lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let url = reqwest::Url::parse_with_params(&format!("{BASE}/manga/"), [("q", title)]).map_err(|e| e.to_string())?;
        Ok(keep_relevant(titles, parse_search(&http::get_text(&self.c, url.as_str(), "LeerCapitulo search").await?)))
    }

    async fn chapters(&self, series_url: &str, _lang: &str) -> Res<Vec<Chapter>> {
        Ok(parse_chapters(&http::get_text(&self.c, series_url, "LeerCapitulo chapter list").await?))
    }

    async fn pages(&self, chapter_url: &str) -> Res<Vec<String>> {
        let v = parse_pages(&http::get_text(&self.c, chapter_url, "LeerCapitulo pages").await?);
        if v.is_empty() { Err("LeerCapitulo pages: no images found (site changed or chapter removed)".into()) } else { Ok(v) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures() {
        let s = parse_search(r#"<a class="lc-card-cover" href="/manga/nci/berserk/"><span>Manga</span></a><a class="lc-card-name" href="/manga/nci/berserk/">Berserk</a><a class="lc-card-name" href="/manga/">Todos</a>"#);
        assert_eq!((s.len(), s[0].title.as_str(), s[0].source_id.as_str()), (1, "Berserk", "https://www.leercapitulo.co/manga/nci/berserk/"));
        let c = parse_chapters(r#"<a class="lc-chapter-row" href="/leer/nci/berserk/386/"><span class="n">Capitulo 386</span><span class="d">2026</span></a>"#);
        assert_eq!((c[0].id.as_str(), c[0].number.as_str()), ("https://www.leercapitulo.co/leer/nci/berserk/386/", "386"));
        assert_eq!(parse_pages(r#"<img src="logo.png"><img data-src="https://h/1.png">"#), ["https://h/1.png"]);
    }
}
