//! Optional Suwayomi-Server bridge (GraphQL at `{url}/api/graphql`). Tachiyomi extensions run
//! inside Suwayomi, not here. Checked against a live server (schema: `sources{nodes{id name lang}}`,
//! `fetchSourceManga`, `fetchChapters`). Basic-auth servers: put credentials in the URL
//! (`http://user:pass@host:4567`).
//!
//! Suwayomi lists one *source* per (extension, language) — "MangaDex" appears once per language —
//! so `find_sources` returns one match per source that has the series, in the wanted languages.
use super::Source;
use crate::http;
use crate::metadata::fuzzy::score;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use futures_util::future::join_all;
use serde_json::{json, Value};
use std::time::Duration;

/// Sources searched per call: the wanted languages are few, the extension list can be long.
const MAX_SOURCES: usize = 8;
const CONCURRENCY: usize = 4;
const PER_SOURCE: Duration = Duration::from_secs(4);
/// Whole search budget: slow sources are dropped, finished ones are returned.
const TOTAL: Duration = Duration::from_secs(5);
const MATCH_MIN: f32 = 0.75;

#[derive(Debug, Clone, PartialEq)]
pub struct SourceNode {
    pub id: String,
    pub name: String,
    pub lang: String,
}

/// `sources{nodes{id name lang}}` -> usable sources (the built-in local source is skipped).
pub fn parse_sources(d: &Value) -> Vec<SourceNode> {
    d["sources"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["id"].as_str() != Some("0") && s["lang"].as_str() != Some("localsourcelang"))
        .filter_map(|s| Some(SourceNode { id: s["id"].as_str()?.into(), name: s["name"].as_str()?.into(), lang: s["lang"].as_str()?.into() }))
        .collect()
}

/// "es-419" and "pt-BR" share their base language with "es" and "pt".
fn base_lang(l: &str) -> String {
    l.to_lowercase().split(['-', '_']).next().unwrap_or("").to_string()
}

/// The sources worth searching, best first: the wanted language (exact, then regional variants such as
/// `es-419`), then English, then multi-language sources (`all`). Capped so that a long extension list
/// does not slow `find_sources` down.
pub fn relevant_sources(nodes: &[SourceNode], lang: &str) -> Vec<SourceNode> {
    let want = lang.to_lowercase();
    let rank = |s: &SourceNode| -> Option<u8> {
        let l = s.lang.to_lowercase();
        if l == want {
            Some(0)
        } else if base_lang(&l) == base_lang(&want) {
            Some(1)
        } else if l == "en" {
            Some(2)
        } else if l == "all" || l == "multi" {
            Some(3)
        } else {
            None
        }
    };
    let mut v: Vec<(u8, &SourceNode)> = nodes.iter().filter_map(|s| rank(s).map(|r| (r, s))).collect();
    v.sort_by_key(|(r, _)| *r); // stable: Suwayomi's own order within a rank
    v.into_iter().take(MAX_SOURCES).map(|(_, s)| s.clone()).collect()
}

#[derive(Debug, PartialEq)]
pub struct Hit {
    pub manga_id: i64,
    pub title: String,
}

/// The best result of a source search for any of the candidate titles; `None` when nothing is a confident match.
pub fn best_hit(d: &Value, titles: &[String]) -> Option<Hit> {
    d["fetchSourceManga"]["mangas"]
        .as_array()?
        .iter()
        .filter_map(|m| {
            let (id, title) = (m["id"].as_i64()?, m["title"].as_str()?);
            let s = titles.iter().map(|t| score(t, title)).fold(0.0f32, f32::max);
            (s >= MATCH_MIN).then(|| (s, Hit { manga_id: id, title: title.into() }))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, h)| h)
}

/// `fetchChapters` response -> chapters in the wanted language (empty `wanted` keeps everything).
/// `pageCount` is -1 until pages were fetched: unknown, not zero.
pub fn parse_chapters(d: &Value, wanted: &str) -> Vec<Chapter> {
    d["fetchChapters"]["chapters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            if !wanted.is_empty() && !chapter_in_lang(wanted, c["name"].as_str().unwrap_or(""), c["scanlator"].as_str().unwrap_or("")) {
                return None;
            }
            Some(Chapter {
                id: c["id"].as_i64()?.to_string(),
                number: c["chapterNumber"].as_f64().filter(|n| *n >= 0.0).map(|n| n.to_string()).or_else(|| c["name"].as_str().map(String::from))?,
                volume: None,
                title: c["name"].as_str().map(String::from),
                pages: c["pageCount"].as_u64().filter(|p| *p > 0).map(|p| p as u32),
            })
        })
        .collect()
}

/// `<source id>:<manga id>:<lang>`: the language travels with the match so `chapters` can filter by it.
fn make_source_id(source: &str, manga: i64, lang: &str) -> String {
    format!("{source}:{manga}:{lang}")
}

/// (manga id, source language). A bare manga id (older versions) has no language.
fn parse_source_id(id: &str) -> Option<(i64, Option<String>)> {
    let parts: Vec<&str> = id.splitn(3, ':').collect();
    match parts.as_slice() {
        [m] => Some((m.parse().ok()?, None)),
        [_, m, l] => Some((m.parse().ok()?, Some((*l).to_string()))),
        _ => None,
    }
}

const LANG_WORDS: [(&str, &[&str]); 12] = [
    ("en", &["english", "inglés", "ingles"]),
    ("es", &["spanish", "español", "espanol", "castellano"]),
    ("pt", &["portuguese", "português", "portugues"]),
    ("fr", &["french", "français", "francais"]),
    ("de", &["german", "deutsch"]),
    ("it", &["italian", "italiano"]),
    ("ru", &["russian"]),
    ("id", &["indonesian"]),
    ("vi", &["vietnamese"]),
    ("tr", &["turkish"]),
    ("pl", &["polish"]),
    ("ja", &["japanese"]),
];

/// A clear language tag in a chapter title or scanlator: `[ES]`, `(pt-br)`, `Spanish`. Untagged = unknown.
fn chapter_lang(text: &str) -> Option<&'static str> {
    let t = text.to_lowercase();
    let words: Vec<String> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
    LANG_WORDS.iter().find_map(|(code, names)| {
        let tagged = [format!("[{code}]"), format!("({code})")].iter().any(|b| t.contains(b.as_str())) || t.contains(&format!("[{code}-")) || t.contains(&format!("({code}-"));
        let named = words.iter().any(|w| names.contains(&w.as_str()));
        (tagged || named).then_some(*code)
    })
}

/// Keep a chapter unless it is clearly tagged with another language than the wanted one.
/// Multi-language sources (`all`) mix languages and are the main reason for this filter.
pub fn chapter_in_lang(wanted: &str, name: &str, scanlator: &str) -> bool {
    [name, scanlator].iter().filter_map(|t| chapter_lang(t)).all(|l| l == base_lang(wanted))
}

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

    /// Chapters of a series from the source, limited to the wanted language.
    async fn fetch_chapters(&self, manga_id: i64, wanted: &str) -> Res<Vec<Chapter>> {
        let q = "mutation($id:Int!){fetchChapters(input:{mangaId:$id}){chapters{id name chapterNumber pageCount scanlator}}}";
        let d = self.gql(q, json!({"id": manga_id}), "Suwayomi chapter list").await?;
        Ok(parse_chapters(&d, wanted))
    }

    /// Search one source for the first candidate titles; the first confident hit wins. A language source
    /// often knows the series but has no chapters in that language (Suwayomi then answers "No chapters
    /// found"): such a hit is skipped, and the chapter list that proves it also gives `chapterCount`.
    async fn search_source(&self, s: &SourceNode, titles: &[String]) -> Option<SourceMatch> {
        let q = "mutation($s:LongString!,$q:String){fetchSourceManga(input:{source:$s,type:SEARCH,page:1,query:$q}){mangas{id title}}}";
        for t in titles.iter().take(2) {
            let Ok(d) = self.gql(q, json!({"s": s.id, "q": t}), "Suwayomi search").await else { return None };
            if let Some(h) = best_hit(&d, titles) {
                let chapters = self.fetch_chapters(h.manga_id, &s.lang).await.ok().filter(|c| !c.is_empty())?;
                return Some(SourceMatch {
                    source: "suwayomi".into(),
                    source_id: make_source_id(&s.id, h.manga_id, &s.lang),
                    title: format!("{} via Suwayomi", s.name),
                    lang: s.lang.clone(),
                    chapter_count: Some(chapters.len() as u32),
                    url: None,
                });
            }
        }
        None
    }
}

#[async_trait]
impl Source for Suwayomi {
    fn id(&self) -> &'static str {
        "suwayomi"
    }

    async fn search(&self, titles: &[String], lang: &str) -> Res<Vec<SourceMatch>> {
        let d = self.gql("{sources{nodes{id name lang}}}", json!({}), "Suwayomi source list").await?;
        let nodes = parse_sources(&d);
        let srcs = relevant_sources(&nodes, lang);
        if srcs.is_empty() {
            return Err(format!("Suwayomi has no installed sources for language '{lang}' or English: install an extension in Suwayomi first."));
        }
        // CONCURRENCY at a time, each bounded by PER_SOURCE, all bounded by TOTAL: the best-ranked
        // languages come first, and whatever finished in time is returned.
        let mut found: Vec<SourceMatch> = Vec::new();
        let deadline = tokio::time::Instant::now() + TOTAL;
        for chunk in srcs.chunks(CONCURRENCY) {
            let batch = join_all(chunk.iter().map(|s| tokio::time::timeout(PER_SOURCE, self.search_source(s, titles))));
            let Ok(done) = tokio::time::timeout_at(deadline, batch).await else { break };
            found.extend(done.into_iter().flatten().flatten());
        }
        Ok(found)
    }

    async fn chapters(&self, source_id: &str, lang: &str) -> Res<Vec<Chapter>> {
        let (id, src_lang) = parse_source_id(source_id).ok_or("Suwayomi: invalid series id")?;
        let wanted = if lang.is_empty() { src_lang.unwrap_or_default() } else { lang.to_string() };
        self.fetch_chapters(id, &wanted).await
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Shape of the real server: one MangaDex source per language, plus the built-in local source.
    fn sources_fixture() -> Value {
        serde_json::from_str(r#"{"sources":{"nodes":[
          {"id":"0","name":"Local source","lang":"localsourcelang"},
          {"id":"72800122520214493","name":"MangaDex","lang":"ur"},
          {"id":"2499283573021220255","name":"MangaDex","lang":"en"},
          {"id":"4938773340256184018","name":"MangaDex","lang":"es-419"},
          {"id":"6400665728063187402","name":"MangaDex","lang":"es"},
          {"id":"111","name":"MangaDex","lang":"pt-BR"},
          {"id":"222","name":"MangaReader.site","lang":"en"},
          {"id":"333","name":"Multi Reader","lang":"all"}]}}"#).unwrap()
    }

    #[test]
    fn picks_sources_by_language_in_priority_order() {
        let nodes = parse_sources(&sources_fixture());
        assert_eq!(nodes.len(), 7); // local source dropped
        let ids = |l: &str| relevant_sources(&nodes, l).iter().map(|s| format!("{}:{}", s.name, s.lang)).collect::<Vec<_>>();
        // wanted language, its regional variant, then English, then multi-language; no Urdu/Portuguese
        assert_eq!(ids("es"), ["MangaDex:es", "MangaDex:es-419", "MangaDex:en", "MangaReader.site:en", "Multi Reader:all"]);
        assert_eq!(ids("pt")[..2], ["MangaDex:pt-BR", "MangaDex:en"]);
        assert_eq!(ids("en")[0], "MangaDex:en");
        assert!(relevant_sources(&nodes, "es").len() <= MAX_SOURCES);
    }

    #[test]
    fn best_hit_needs_a_confident_title() {
        let d: Value = serde_json::from_str(r#"{"fetchSourceManga":{"mangas":[
          {"id":459,"title":"Hayate x Blade"},{"id":458,"title":"Akane-banashi"},{"id":460,"title":"Kimi Hayate"}]}}"#).unwrap();
        let h = best_hit(&d, &["Akane Banashi".to_string()]).unwrap();
        assert_eq!((h.manga_id, h.title.as_str()), (458, "Akane-banashi"));
        // no confident match: the source is skipped
        assert!(best_hit(&d, &["One Piece".to_string()]).is_none());
        assert!(best_hit(&serde_json::json!({"fetchSourceManga":{"mangas":[]}}), &["x".to_string()]).is_none());
    }

    #[test]
    fn parses_and_filters_chapter_list() {
        // real shape: pageCount -1 = unknown; a multi-language source mixes languages
        let d: Value = serde_json::from_str(r#"{"fetchChapters":{"chapters":[
          {"id":949,"name":"Ch.208 - La flor más temprana","chapterNumber":208.0,"scanlator":"MangaPlus","pageCount":-1},
          {"id":950,"name":"Ch.209 [EN]","chapterNumber":209.0,"scanlator":"","pageCount":18},
          {"id":951,"name":"Extra","chapterNumber":-1.0,"scanlator":"Team (Spanish)","pageCount":-1}]}}"#).unwrap();
        let es = parse_chapters(&d, "es");
        assert_eq!(es.iter().map(|c| (c.id.as_str(), c.number.as_str(), c.pages)).collect::<Vec<_>>(), [("949", "208", None), ("951", "Extra", None)]);
        let en = parse_chapters(&d, "en");
        assert_eq!(en.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["949", "950"]); // untagged chapters stay
        assert_eq!(parse_chapters(&d, "").len(), 3);
        assert_eq!(parse_chapters(&d, "en")[1].pages, Some(18));
        assert!(parse_chapters(&serde_json::json!({"fetchChapters":{"chapters":[]}}), "es").is_empty());
    }

    #[test]
    fn source_id_carries_the_language() {
        let id = make_source_id("6400665728063187402", 458, "es-419");
        assert_eq!(id, "6400665728063187402:458:es-419");
        assert_eq!(parse_source_id(&id), Some((458, Some("es-419".into()))));
        assert_eq!(parse_source_id("458"), Some((458, None)));
        assert_eq!(parse_source_id("a:b"), None);
    }

    #[test]
    fn filters_mixed_language_chapters() {
        // tagged for another language: dropped; same language or untagged: kept
        assert!(!chapter_in_lang("es", "Ch.1 [EN]", ""));
        assert!(!chapter_in_lang("es", "Ch.2", "Team (English)"));
        assert!(chapter_in_lang("es", "Ch.3 [ES]", ""));
        assert!(chapter_in_lang("es-419", "Ch.3 (es)", "MangaPlus"));
        assert!(chapter_in_lang("es", "Ch.208 - La flor más temprana", "MangaPlus"));
        assert!(!chapter_in_lang("en", "Capítulo 4 (Spanish)", ""));
        assert!(chapter_in_lang("pt-BR", "Cap. 5 [pt-br]", ""));
        // a chapter title that merely contains letters of a code is not a tag
        assert!(chapter_in_lang("es", "Ch.7 - Resistance", ""));
    }
}
