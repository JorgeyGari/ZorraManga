//! Optional Suwayomi-Server bridge (GraphQL at `{url}/api/graphql`). Tachiyomi extensions run
//! inside Suwayomi, not here. UNVERIFIED against a live server (none available during development).
//! Basic-auth servers: put credentials in the URL (`http://user:pass@host:4567`).
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use futures_util::future::join_all;
use serde_json::{json, Value};

const MAX_SOURCES: usize = 8;

pub struct Suwayomi {
    c: reqwest::Client,
    base: String,
}

impl Suwayomi {
    pub fn new(c: reqwest::Client, base: String) -> Self {
        Self { c, base }
    }

    async fn gql(&self, query: &str, vars: Value, what: &str) -> Res<Value> {
        let url = format!("{}/api/graphql", self.base);
        let v = http::post_json(&self.c, &url, &json!({"query": query, "variables": vars}), what)
            .await
            .map_err(|e| format!("{e}. Is the Suwayomi URL in Settings correct and the server running?"))?;
        match v["errors"][0]["message"].as_str() {
            Some(m) => Err(format!("{what}: {m}")),
            None => Ok(v["data"].clone()),
        }
    }
}

#[async_trait]
impl Source for Suwayomi {
    fn id(&self) -> &'static str {
        "suwayomi"
    }

    async fn search(&self, titles: &[String], lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let d = self.gql("{sources{nodes{id name lang}}}", json!({}), "Suwayomi source list").await?;
        let srcs: Vec<(String, String, String)> = d["sources"]["nodes"].as_array().into_iter().flatten()
            .filter(|s| s["lang"].as_str() == Some(lang) && s["id"].as_str() != Some("0"))
            .take(MAX_SOURCES)
            .filter_map(|s| Some((s["id"].as_str()?.into(), s["name"].as_str()?.into(), lang.into())))
            .collect();
        if srcs.is_empty() {
            return Err(format!("Suwayomi has no installed sources for language '{lang}': install an extension in Suwayomi first."));
        }
        let q = "mutation($s:LongString!,$q:String){fetchSourceManga(input:{source:$s,type:SEARCH,page:1,query:$q}){mangas{id title}}}";
        let res = join_all(srcs.iter().map(|(id, _, _)| self.gql(q, json!({"s": id, "q": title}), "Suwayomi search"))).await;
        let mut out = Vec::new();
        for ((_, name, l), r) in srcs.iter().zip(res) {
            let Ok(d) = r else { continue }; // one broken extension must not hide the others
            for m in d["fetchSourceManga"]["mangas"].as_array().into_iter().flatten().take(3) {
                if let (Some(id), Some(t)) = (m["id"].as_i64(), m["title"].as_str()) {
                    out.push(SourceMatch { source: "suwayomi".into(), source_id: id.to_string(), title: format!("{t} ({name})"), lang: l.clone(), chapter_count: None, url: None });
                }
            }
        }
        Ok(out)
    }

    async fn chapters(&self, manga_id: &str, _lang: &str) -> Res<Vec<Chapter>> {
        let id: i64 = manga_id.parse().map_err(|_| "Suwayomi: invalid manga id")?;
        let q = "mutation($id:Int!){fetchChapters(input:{mangaId:$id}){chapters{id name chapterNumber pageCount}}}";
        let d = self.gql(q, json!({"id": id}), "Suwayomi chapter list").await?;
        Ok(d["fetchChapters"]["chapters"].as_array().into_iter().flatten().filter_map(|c| Some(Chapter {
            id: c["id"].as_i64()?.to_string(),
            number: c["chapterNumber"].as_f64().filter(|n| *n >= 0.0).map(|n| n.to_string()).or_else(|| c["name"].as_str().map(String::from))?,
            volume: None,
            title: c["name"].as_str().map(String::from),
            pages: c["pageCount"].as_u64().filter(|p| *p > 0).map(|p| p as u32),
        })).collect())
    }

    async fn pages(&self, chapter_id: &str) -> Res<Vec<String>> {
        let id: i64 = chapter_id.parse().map_err(|_| "Suwayomi: invalid chapter id")?;
        let q = "mutation($id:Int!){fetchChapterPages(input:{chapterId:$id}){pages}}";
        let d = self.gql(q, json!({"id": id}), "Suwayomi pages").await?;
        Ok(d["fetchChapterPages"]["pages"].as_array().into_iter().flatten().filter_map(|p| p.as_str())
            .map(|p| if p.starts_with("http") { p.to_string() } else { format!("{}{p}", self.base) })
            .collect())
    }
}
