//! Sites running the WordPress "Madara" manga theme: same markup and the same chapter endpoint everywhere.
use super::html::{abs, attr, chapter_label, keep_relevant, parse, sel, text};
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;

/// (source id, base URL, language). Only sites that served search, chapters and images to this client are listed (many sit behind Cloudflare).
pub const SITES: &[(&str, &str, &str)] = &[
    ("mangaread", "https://www.mangaread.org", "en"),
];

pub struct Madara {
    c: reqwest::Client,
    id: &'static str,
    base: &'static str,
    lang: &'static str,
}

impl Madara {
    pub fn new(c: reqwest::Client, (id, base, lang): (&'static str, &'static str, &'static str)) -> Self {
        Self { c, id, base, lang }
    }
}

fn parse_search(html: &str, id: &str, base: &str, lang: &str) -> Vec<SourceMatch> {
    let doc = parse(html);
    let link = sel(".c-tabs-item__content .post-title a");
    doc.select(&link)
        .filter_map(|a| {
            let href = a.value().attr("href")?;
            Some(SourceMatch { source: id.into(), source_id: abs(base, href), title: text(a), lang: lang.into(), chapter_count: None, url: Some(abs(base, href)) })
        })
        .collect()
}

fn parse_chapters(html: &str) -> Vec<Chapter> {
    parse(html)
        .select(&sel("li.wp-manga-chapter > a"))
        .filter_map(|a| {
            let (number, title) = chapter_label(&text(a));
            Some(Chapter { id: a.value().attr("href")?.trim().into(), number, volume: None, title, pages: None })
        })
        .collect()
}

fn parse_pages(html: &str) -> Vec<String> {
    let doc = parse(html);
    // Lazy-loaded images keep the URL in `data-src`; `src` then holds a placeholder.
    doc.select(&sel(".reading-content img")).filter_map(|i| attr(i, &["data-src", "data-lazy-src", "src"]).map(String::from)).collect()
}

#[async_trait]
impl Source for Madara {
    fn id(&self) -> &'static str {
        self.id
    }

    fn referer(&self) -> Option<&str> {
        Some(self.base)
    }

    async fn search(&self, titles: &[String], _lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let url = reqwest::Url::parse_with_params(&format!("{}/", self.base), [("s", title), ("post_type", "wp-manga")]).map_err(|e| e.to_string())?;
        let what = format!("{} search", self.id);
        Ok(keep_relevant(titles, parse_search(&http::get_text(&self.c, url.as_str(), &what).await?, self.id, self.base, self.lang)))
    }

    async fn chapters(&self, series_url: &str, _lang: &str) -> Res<Vec<Chapter>> {
        let what = format!("{} chapter list", self.id);
        let req = self.c.post(format!("{}/ajax/chapters/", series_url.trim_end_matches('/'))).header("User-Agent", http::BROWSER_UA).header("X-Requested-With", "XMLHttpRequest");
        let v = match http::send(req, &what).await {
            Ok(r) => parse_chapters(&r.text().await.unwrap_or_default()),
            Err(_) => Vec::new(),
        };
        if !v.is_empty() {
            return Ok(v);
        }
        // Older theme versions list the chapters in the series page itself.
        Ok(parse_chapters(&http::get_text(&self.c, series_url, &what).await?))
    }

    async fn pages(&self, chapter_url: &str) -> Res<Vec<String>> {
        let what = format!("{} pages", self.id);
        let v = parse_pages(&http::get_text(&self.c, chapter_url, &what).await?);
        if v.is_empty() { Err(format!("{what}: no images found (site changed or chapter removed)")) } else { Ok(v) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures() {
        let s = parse_search(r#"<div class="c-tabs-item__content"><div class="post-title"><h3><a href="https://x.org/manga/solo/">Solo</a></h3></div></div>
            <div class="post-title"><a href="/other">menu</a></div>"#, "x", "https://x.org", "en");
        assert_eq!((s.len(), s[0].source_id.as_str(), s[0].title.as_str()), (1, "https://x.org/manga/solo/", "Solo"));
        let c = parse_chapters(r#"<ul><li class="wp-manga-chapter"><a href="https://x.org/manga/solo/chapter-2/"> Chapter 2 </a><span>date</span></li></ul>"#);
        assert_eq!((c[0].id.as_str(), c[0].number.as_str()), ("https://x.org/manga/solo/chapter-2/", "2"));
        let p = parse_pages(r#"<div class="reading-content"><img src="ph.gif" data-src="
            https://c/1.jpg "><img src="https://c/2.jpg"></div>"#);
        assert_eq!(p, ["https://c/1.jpg", "https://c/2.jpg"]);
    }
}
