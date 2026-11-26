//! Eurocomics (Spanish comics) behind a configurable base URL.
//!
//! The base URL is expected to serve a tiny JSON API (the seam for the user's server-side
//! Telegram indexer, same idea as the 'Las Cositas' movie finder):
//!   GET {base}/search?q=<title>&lang=<iso>  -> [{id,title,lang,chapterCount?,url?}]
//!   GET {base}/chapters?id=<id>&lang=<iso>  -> [{id,number,volume?,title?,pages?}]
//!   GET {base}/pages?chapter=<id>           -> ["<image url, absolute or relative to base>", ...]
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use serde::Deserialize;

pub struct Eurocomics {
    c: reqwest::Client,
    base: String,
}

impl Eurocomics {
    pub fn new(c: reqwest::Client, base: String) -> Self {
        Self { c, base }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    id: String,
    title: String,
    lang: Option<String>,
    chapter_count: Option<u32>,
    url: Option<String>,
}

fn absolute(base: &str, u: &str) -> String {
    if u.starts_with("http://") || u.starts_with("https://") {
        u.to_string()
    } else {
        format!("{base}/{}", u.trim_start_matches('/'))
    }
}

#[async_trait]
impl Source for Eurocomics {
    fn id(&self) -> &'static str {
        "eurocomics"
    }

    async fn search(&self, title: &str, lang: &str) -> Res<Vec<SourceMatch>> {
        let q = [("q", title.to_string()), ("lang", lang.to_string())];
        let v = http::get_json(&self.c, &format!("{}/search", self.base), &q, "Eurocomics search").await?;
        let hits: Vec<Hit> = serde_json::from_value(v).map_err(|e| format!("Eurocomics search: unexpected response ({e}). Check the base URL in Settings."))?;
        Ok(hits.into_iter().map(|h| SourceMatch {
            source: "eurocomics".into(),
            source_id: h.id,
            title: h.title,
            lang: h.lang.unwrap_or_else(|| lang.into()),
            chapter_count: h.chapter_count,
            url: h.url,
        }).collect())
    }

    async fn chapters(&self, id: &str, lang: &str) -> Res<Vec<Chapter>> {
        let q = [("id", id.to_string()), ("lang", lang.to_string())];
        let v = http::get_json(&self.c, &format!("{}/chapters", self.base), &q, "Eurocomics chapter list").await?;
        serde_json::from_value(v).map_err(|e| format!("Eurocomics chapter list: unexpected response ({e})"))
    }

    async fn pages(&self, chapter_id: &str) -> Res<Vec<String>> {
        let q = [("chapter", chapter_id.to_string())];
        let v = http::get_json(&self.c, &format!("{}/pages", self.base), &q, "Eurocomics pages").await?;
        let urls: Vec<String> = serde_json::from_value(v).map_err(|e| format!("Eurocomics pages: unexpected response ({e})"))?;
        Ok(urls.iter().map(|u| absolute(&self.base, u)).collect())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn joins_relative_urls() {
        assert_eq!(super::absolute("http://h", "/p/1.jpg"), "http://h/p/1.jpg");
        assert_eq!(super::absolute("http://h", "https://c/1.jpg"), "https://c/1.jpg");
    }
}
