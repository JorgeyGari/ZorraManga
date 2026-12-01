use super::html::{abs, chapter_label, keep_relevant, parse, sel, text};
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

const BASE: &str = "https://weebcentral.com";
/// Min gap between page-list requests; parallel series downloads otherwise trigger HTTP 429.
const PAGES_SPACING: Duration = Duration::from_millis(600);

pub struct WeebCentral {
    c: reqwest::Client,
    last_pages: Mutex<Option<Instant>>,
}

impl WeebCentral {
    pub fn new(c: reqwest::Client) -> Self {
        Self { c, last_pages: Mutex::new(None) }
    }
}

/// Series id is the ULID in `/series/<ULID>/<slug>`.
fn parse_search(html: &str) -> Vec<SourceMatch> {
    let doc = parse(html);
    let (card, link, name) = (sel("article.bg-base-300"), sel("a[href*='/series/']"), sel("div.text-ellipsis"));
    doc.select(&card)
        .filter_map(|a| {
            let href = a.select(&link).next()?.value().attr("href")?;
            let id = href.split("/series/").nth(1)?.split('/').next()?;
            Some(SourceMatch {
                source: "weebcentral".into(),
                source_id: id.into(),
                title: text(a.select(&name).next()?),
                lang: "en".into(),
                chapter_count: None,
                url: Some(abs(BASE, href)),
            })
        })
        .collect()
}

fn parse_chapters(html: &str) -> Vec<Chapter> {
    let doc = parse(html);
    let label = sel("span.grow > span");
    doc.select(&sel("a[href*='/chapters/']"))
        .filter_map(|a| {
            let id = a.value().attr("href")?.rsplit('/').next()?;
            let (number, title) = chapter_label(&text(a.select(&label).next()?));
            Some(Chapter { id: id.into(), number, volume: None, title, pages: None })
        })
        .collect()
}

fn parse_pages(html: &str) -> Vec<String> {
    parse(html).select(&sel("#chapter-images img[src^='http']")).filter_map(|i| i.value().attr("src").map(String::from)).collect()
}

#[async_trait]
impl Source for WeebCentral {
    fn id(&self) -> &'static str {
        "weebcentral"
    }

    fn referer(&self) -> Option<&str> {
        Some(BASE)
    }

    async fn search(&self, titles: &[String], _lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let q = [("text", title), ("limit", "5"), ("offset", "0"), ("display_mode", "Full Display"), ("sort", "Best Match"), ("order", "Descending"),
            ("official", "Any"), ("anime", "Any"), ("adult", "Any"), ("included_status", "Ongoing"), ("included_status", "Complete"),
            ("included_status", "Hiatus"), ("included_status", "Canceled")];
        let url = reqwest::Url::parse_with_params(&format!("{BASE}/search/data"), q).map_err(|e| e.to_string())?;
        Ok(keep_relevant(titles, parse_search(&http::get_text(&self.c, url.as_str(), "WeebCentral search").await?)))
    }

    async fn chapters(&self, series_id: &str, _lang: &str) -> Res<Vec<Chapter>> {
        Ok(parse_chapters(&http::get_text(&self.c, &format!("{BASE}/series/{series_id}/full-chapter-list"), "WeebCentral chapter list").await?))
    }

    async fn pages(&self, chapter_id: &str) -> Res<Vec<String>> {
        let url = format!("{BASE}/chapters/{chapter_id}/images?is_prev=False&current_page=1&reading_style=long_strip");
        let mut last = self.last_pages.lock().await; // held across the request: serialises callers
        if let Some(t) = *last {
            tokio::time::sleep(PAGES_SPACING.saturating_sub(t.elapsed())).await;
        }
        let html = http::get_text(&self.c, &url, "WeebCentral pages").await;
        *last = Some(Instant::now());
        drop(last);
        let v = parse_pages(&html?);
        if v.is_empty() { Err("WeebCentral pages: no images found (site changed or chapter removed)".into()) } else { Ok(v) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures() {
        let s = parse_search(r#"<article class="bg-base-300 flex"><section><a href="https://weebcentral.com/series/01J76/Berserk"><article class="hidden"></article></a>
            <div class="text-ellipsis truncate">Berserk</div></section></article>"#);
        assert_eq!((s[0].source_id.as_str(), s[0].title.as_str()), ("01J76", "Berserk"));
        let c = parse_chapters(r#"<div><a href="/chapters/01KX"><span class="grow flex"><span class="">Chapter 386</span><span>Last Read</span></span></a></div>"#);
        assert_eq!((c[0].id.as_str(), c[0].number.as_str()), ("01KX", "386"));
        assert_eq!(parse_pages(r#"<section id="chapter-images"><img src="https://s/1.png"><img src="/static/x.svg"></section>"#), ["https://s/1.png"]);
    }
}
