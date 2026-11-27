use super::html::{abs, attr, chapter_label, keep_relevant, parse, sel, text};
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use std::collections::HashSet;

const BASE: &str = "https://mangapill.com";

pub struct Mangapill {
    c: reqwest::Client,
}

impl Mangapill {
    pub fn new(c: reqwest::Client) -> Self {
        Self { c }
    }
}

fn parse_search(html: &str) -> Vec<SourceMatch> {
    let doc = parse(html);
    let (a, name) = (sel("a[href^='/manga/']"), sel("div.font-black"));
    let mut seen = HashSet::new();
    doc.select(&a)
        .filter_map(|l| {
            let href = l.value().attr("href")?;
            let title = text(l.select(&name).next()?);
            (!title.is_empty() && seen.insert(href)).then(|| SourceMatch {
                source: "mangapill".into(),
                source_id: href.into(),
                title,
                lang: "en".into(),
                chapter_count: None,
                url: Some(abs(BASE, href)),
            })
        })
        .collect()
}

/// The list holds a few chapters twice (one per scan group); the first one wins.
fn parse_chapters(html: &str) -> Vec<Chapter> {
    let doc = parse(html);
    let mut seen = HashSet::new();
    doc.select(&sel("#chapters a[href^='/chapters/']"))
        .filter_map(|l| {
            let (number, title) = chapter_label(&text(l));
            seen.insert(number.clone()).then(|| Chapter { id: l.value().attr("href").unwrap_or_default().into(), number, volume: None, title, pages: None })
        })
        .collect()
}

fn parse_pages(html: &str) -> Vec<String> {
    parse(html).select(&sel("img.js-page")).filter_map(|i| attr(i, &["data-src", "src"]).map(String::from)).collect()
}

#[async_trait]
impl Source for Mangapill {
    fn id(&self) -> &'static str {
        "mangapill"
    }

    fn referer(&self) -> Option<&str> {
        Some(BASE)
    }

    async fn search(&self, titles: &[String], _lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let url = reqwest::Url::parse_with_params(&format!("{BASE}/search"), [("q", title)]).map_err(|e| e.to_string())?;
        Ok(keep_relevant(titles, parse_search(&http::get_text(&self.c, url.as_str(), "Mangapill search").await?)))
    }

    async fn chapters(&self, source_id: &str, _lang: &str) -> Res<Vec<Chapter>> {
        Ok(parse_chapters(&http::get_text(&self.c, &abs(BASE, source_id), "Mangapill chapter list").await?))
    }

    async fn pages(&self, chapter_id: &str) -> Res<Vec<String>> {
        let v = parse_pages(&http::get_text(&self.c, &abs(BASE, chapter_id), "Mangapill pages").await?);
        if v.is_empty() { Err("Mangapill pages: no images found (site changed or chapter removed)".into()) } else { Ok(v) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_and_chapters() {
        let s = parse_search(r#"<div><a href="/manga/1/berserk"><figure><img data-src="x"></figure></a>
            <a href="/manga/1/berserk"><div class="font-black">Berserk</div></a></div>"#);
        assert_eq!((s.len(), s[0].title.as_str(), s[0].source_id.as_str()), (1, "Berserk", "/manga/1/berserk"));
        let c = parse_chapters(r#"<div id="chapters"><a href="/chapters/1-2/b-chapter-2">Group 2 Chapter 2</a>
            <a href="/chapters/1-1/b-chapter-1">Chapter 1</a><a href="/chapters/1-1x/b-chapter-1">Group 2 Chapter 1</a></div>"#);
        assert_eq!(c.iter().map(|c| c.number.as_str()).collect::<Vec<_>>(), ["2", "1"]);
        assert_eq!(parse_pages(r#"<img class="js-page" data-src="https://c/1.jpg"><img class="logo" src="l.png">"#), ["https://c/1.jpg"]);
    }
}
