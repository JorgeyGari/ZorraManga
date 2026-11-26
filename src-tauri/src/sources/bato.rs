//! Bato via its site GraphQL endpoint (`{base}/ap2/`).
//!
//! UNVERIFIED: the bato.to / bato.si / bato.ing domains currently redirect to a "website closed"
//! page, so these queries are written from the public v3x schema and could not be exercised.
//! Point `batoUrl` in Settings at a live mirror; a closed or changed site yields a readable error.
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use serde_json::{json, Value};

const DEFAULT_BASE: &str = "https://bato.to";

pub struct Bato {
    c: reqwest::Client,
    base: String,
}

impl Bato {
    pub fn new(c: reqwest::Client, base: Option<String>) -> Self {
        Self { c, base: base.unwrap_or_else(|| DEFAULT_BASE.into()) }
    }

    async fn gql(&self, query: &str, vars: Value, what: &str) -> Res<Value> {
        let url = format!("{}/ap2/", self.base);
        let v = http::post_json(&self.c, &url, &json!({"query": query, "variables": vars}), what)
            .await
            .map_err(|e| format!("{e}. Bato is unreliable: its main domains were shut down; set a working mirror as the Bato URL in Settings."))?;
        match v["errors"][0]["message"].as_str() {
            Some(m) => Err(format!("{what}: {m}")),
            None => Ok(v["data"].clone()),
        }
    }
}

#[async_trait]
impl Source for Bato {
    fn id(&self) -> &'static str {
        "bato"
    }

    async fn search(&self, titles: &[String], lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let q = "query($select: Search_Comic_Select){get_search_comic(select:$select){items{id data{name tranLang urlPath chaps_normal}}}}";
        let d = self.gql(q, json!({"select": {"word": title, "page": 1, "size": 5, "incTLangs": [lang]}}), "Bato search").await?;
        Ok(d["get_search_comic"]["items"].as_array().map(|a| a.iter().filter_map(|i| {
            let id = i["id"].as_str()?;
            let dt = &i["data"];
            Some(SourceMatch {
                source: "bato".into(),
                source_id: id.into(),
                title: dt["name"].as_str()?.into(),
                lang: lang.into(),
                chapter_count: dt["chaps_normal"].as_u64().map(|n| n as u32),
                url: dt["urlPath"].as_str().map(|p| format!("{}{p}", self.base)),
            })
        }).collect()).unwrap_or_default())
    }

    async fn chapters(&self, comic_id: &str, _lang: &str) -> Res<Vec<Chapter>> {
        let q = "query($id:ID!){get_content_comicChapterRangeList(select:{comicId:$id}){items{chapterNodes{id data{dispName serial title}}}}}";
        let d = self.gql(q, json!({"id": comic_id}), "Bato chapter list").await?;
        let mut out = Vec::new();
        for range in d["get_content_comicChapterRangeList"]["items"].as_array().into_iter().flatten() {
            for n in range["chapterNodes"].as_array().into_iter().flatten() {
                let Some(id) = n["id"].as_str() else { continue };
                let dt = &n["data"];
                let number = dt["serial"].as_f64().map(|s| s.to_string()).or_else(|| dt["dispName"].as_str().map(String::from)).unwrap_or_else(|| "?".into());
                out.push(Chapter { id: id.into(), number, volume: None, title: dt["title"].as_str().filter(|t| !t.is_empty()).map(String::from), pages: None });
            }
        }
        Ok(out)
    }

    async fn pages(&self, chapter_id: &str) -> Res<Vec<String>> {
        let q = "query($id:ID!){get_content_chapterNode(id:$id){data{imageFile{urlList}}}}";
        let d = self.gql(q, json!({"id": chapter_id}), "Bato pages").await?;
        d["get_content_chapterNode"]["data"]["imageFile"]["urlList"]
            .as_array()
            .map(|a| a.iter().filter_map(|u| u.as_str().map(String::from)).collect())
            .ok_or_else(|| "Bato pages: response had no image list (site changed or chapter removed)".into())
    }
}
