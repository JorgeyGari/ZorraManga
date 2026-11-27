//! Sites running the WordPress "MangaStream" theme (chapters in `#chapterlist`, pages in a `ts_reader.run({...})` script).
use super::html::{abs, chapter_label, keep_relevant, parse, sel, text};
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use serde_json::Value;

/// (source id, base URL, language).
pub const SITES: &[(&str, &str, &str)] = &[("sushiscan", "https://sushiscan.net", "fr")];

pub struct MangaStream {
    c: reqwest::Client,
    id: &'static str,
    base: &'static str,
    lang: &'static str,
}

impl MangaStream {
    pub fn new(c: reqwest::Client, (id, base, lang): (&'static str, &'static str, &'static str)) -> Self {
        Self { c, id, base, lang }
    }
}

fn parse_search(html: &str, id: &str, base: &str, lang: &str) -> Vec<SourceMatch> {
    let doc = parse(html);
    doc.select(&sel(".bsx > a"))
        .filter_map(|a| {
            let href = a.value().attr("href")?;
            let title = a.value().attr("title").map(str::to_string).unwrap_or_else(|| text(a));
            Some(SourceMatch { source: id.into(), source_id: abs(base, href), title, lang: lang.into(), chapter_count: None, url: Some(abs(base, href)) })
        })
        .collect()
}

fn parse_chapters(html: &str) -> Vec<Chapter> {
    let doc = parse(html);
    let num = sel("span.chapternum");
    doc.select(&sel("#chapterlist li a"))
        .filter_map(|a| {
            let (number, title) = chapter_label(&text(a.select(&num).next()?));
            Some(Chapter { id: a.value().attr("href")?.trim().into(), number, volume: None, title, pages: None })
        })
        .collect()
}

fn parse_pages(html: &str) -> Vec<String> {
    let Some((_, json)) = html.split_once("ts_reader.run(") else { return Vec::new() };
    let Some(Ok(v)) = serde_json::Deserializer::from_str(json).into_iter::<Value>().next() else { return Vec::new() };
    v["sources"][0]["images"].as_array().map(|a| a.iter().filter_map(|u| u.as_str().map(String::from)).collect()).unwrap_or_default()
}

#[async_trait]
impl Source for MangaStream {
    fn id(&self) -> &'static str {
        self.id
    }

    fn referer(&self) -> Option<&str> {
        Some(self.base)
    }

    async fn search(&self, titles: &[String], _lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let url = reqwest::Url::parse_with_params(&format!("{}/", self.base), [("s", title)]).map_err(|e| e.to_string())?;
        let what = format!("{} search", self.id);
        Ok(keep_relevant(titles, parse_search(&http::get_text(&self.c, url.as_str(), &what).await?, self.id, self.base, self.lang)))
    }

    async fn chapters(&self, series_url: &str, _lang: &str) -> Res<Vec<Chapter>> {
        Ok(parse_chapters(&http::get_text(&self.c, series_url, &format!("{} chapter list", self.id)).await?))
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
        let s = parse_search(r#"<div class="bsx"><a href="https://x.net/catalogue/berserk/" title="Berserk"><div class="tt">Berserk</div></a></div>"#, "x", "https://x.net", "fr");
        assert_eq!((s[0].source_id.as_str(), s[0].title.as_str(), s[0].lang.as_str()), ("https://x.net/catalogue/berserk/", "Berserk", "fr"));
        let c = parse_chapters(r#"<div id="chapterlist"><ul><li data-num="Chapitre 383"><a href="https://x.net/berserk-chapitre-383/"><span class="chapternum"> Chapitre 383</span><span>date</span></a></li></ul></div>"#);
        assert_eq!((c[0].id.as_str(), c[0].number.as_str()), ("https://x.net/berserk-chapitre-383/", "383"));
        let p = parse_pages(r#"<script>ts_reader.run({"post_id":1,"sources":[{"source":"S","images":["https:\/\/c\/1.webp","https:\/\/c\/2.webp"]}]});</script>"#);
        assert_eq!(p, ["https://c/1.webp", "https://c/2.webp"]);
    }
}
