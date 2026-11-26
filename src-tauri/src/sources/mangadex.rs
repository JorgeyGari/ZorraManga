use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use serde_json::Value;
use std::collections::HashSet;

const API: &str = "https://api.mangadex.org";

pub struct MangaDex {
    c: reqwest::Client,
}

impl MangaDex {
    pub fn new(c: reqwest::Client) -> Self {
        Self { c }
    }
}

fn pick_title(attrs: &Value) -> Option<String> {
    let t = attrs["title"].as_object()?;
    t.get("en").or_else(|| t.values().next()).and_then(|v| v.as_str()).map(String::from)
}

pub fn parse_search(v: &Value, lang: &str) -> Vec<SourceMatch> {
    v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| {
            let id = m["id"].as_str()?;
            let at = &m["attributes"];
            Some(SourceMatch {
                source: "mangadex".into(),
                source_id: id.into(),
                title: pick_title(at)?,
                lang: lang.into(),
                chapter_count: at["lastChapter"].as_str().and_then(|s| s.parse::<f64>().ok()).map(|n| n as u32),
                url: Some(format!("https://mangadex.org/title/{id}")),
            })
        }).collect())
        .unwrap_or_default()
}

/// One entry per chapter number: the feed is ordered by chapter then publish date, so first wins.
pub fn parse_feed(v: &Value) -> Vec<Chapter> {
    let mut seen = HashSet::new();
    v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| {
            let at = &c["attributes"];
            if at["externalUrl"].is_string() || at["pages"].as_u64() == Some(0) {
                return None; // hosted elsewhere or empty: nothing to download
            }
            let number = at["chapter"].as_str().unwrap_or("Oneshot").to_string();
            let volume = at["volume"].as_str().map(String::from);
            if !seen.insert((number.clone(), volume.clone())) {
                return None;
            }
            Some(Chapter {
                id: c["id"].as_str()?.into(),
                number,
                volume,
                title: at["title"].as_str().filter(|t| !t.is_empty()).map(String::from),
                pages: at["pages"].as_u64().map(|p| p as u32),
            })
        }).collect())
        .unwrap_or_default()
}

pub fn parse_at_home(v: &Value) -> Res<Vec<String>> {
    let base = v["baseUrl"].as_str().ok_or("MangaDex at-home: missing baseUrl")?;
    let hash = v["chapter"]["hash"].as_str().ok_or("MangaDex at-home: missing hash")?;
    let files = v["chapter"]["data"].as_array().ok_or("MangaDex at-home: missing page list")?;
    Ok(files.iter().filter_map(|f| f.as_str()).map(|f| format!("{base}/data/{hash}/{f}")).collect())
}

#[async_trait]
impl Source for MangaDex {
    fn id(&self) -> &'static str {
        "mangadex"
    }

    async fn search(&self, titles: &[String], lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let q = [
            ("title", title.to_string()),
            ("limit", "5".into()),
            ("availableTranslatedLanguage[]", lang.into()),
            ("order[relevance]", "desc".into()),
        ];
        let v = http::get_json(&self.c, &format!("{API}/manga"), &q, "MangaDex search").await?;
        Ok(parse_search(&v, lang))
    }

    async fn chapters(&self, manga_id: &str, lang: &str) -> Res<Vec<Chapter>> {
        let mut out = Vec::new();
        for page in 0..20u32 {
            let q = [
                ("limit", "500".into()),
                ("offset", (page * 500).to_string()),
                ("translatedLanguage[]", lang.into()),
                ("order[volume]", "asc".into()),
                ("order[chapter]", "asc".into()),
                ("includeExternalUrl", "0".into()),
            ];
            let v = http::get_json(&self.c, &format!("{API}/manga/{manga_id}/feed"), &q, "MangaDex chapter list").await?;
            out.extend(parse_feed(&v));
            let total = v["total"].as_u64().unwrap_or(0) as u32;
            if (page + 1) * 500 >= total {
                break;
            }
        }
        Ok(out)
    }

    async fn pages(&self, chapter_id: &str) -> Res<Vec<String>> {
        let v = http::get_json(&self.c, &format!("{API}/at-home/server/{chapter_id}"), &[], "MangaDex at-home server").await?;
        parse_at_home(&v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_fixture() {
        let v: Value = serde_json::from_str(r#"{"data":[
          {"id":"801513ba","attributes":{"title":{"ja-ro":"Berserk"},"lastChapter":"377"}},
          {"id":"x","attributes":{"title":{}}}]}"#).unwrap();
        let m = parse_search(&v, "en");
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].title.as_str(), m[0].chapter_count), ("Berserk", Some(377)));
        assert_eq!(m[0].url.as_deref(), Some("https://mangadex.org/title/801513ba"));
    }

    #[test]
    fn feed_fixture_dedups_and_skips_external() {
        let v: Value = serde_json::from_str(r#"{"data":[
          {"id":"a","attributes":{"volume":"1","chapter":"0.01","title":"Black","externalUrl":null,"pages":94}},
          {"id":"b","attributes":{"volume":"1","chapter":"0.01","title":"Dup","externalUrl":null,"pages":90}},
          {"id":"c","attributes":{"volume":null,"chapter":"2","title":"","externalUrl":"https://x","pages":3}},
          {"id":"d","attributes":{"volume":null,"chapter":null,"title":"","externalUrl":null,"pages":5}}]}"#).unwrap();
        let c = parse_feed(&v);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].id.as_str(), c[0].volume.as_deref(), c[0].pages), ("a", Some("1"), Some(94)));
        assert_eq!((c[1].number.as_str(), c[1].title.clone()), ("Oneshot", None));
    }

    #[test]
    fn at_home_fixture() {
        let v: Value = serde_json::from_str(r#"{"baseUrl":"https://h.example","chapter":{"hash":"abc","data":["1-x.jpg","2-y.png"]}}"#).unwrap();
        assert_eq!(parse_at_home(&v).unwrap(), ["https://h.example/data/abc/1-x.jpg", "https://h.example/data/abc/2-y.png"]);
        assert!(parse_at_home(&Value::Null).is_err());
    }
}
