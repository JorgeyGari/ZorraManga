use super::Source;
use crate::http;
use crate::model::{Chapter, Manga, Res, SourceMatch};
use async_trait::async_trait;
use futures_util::future::join_all;
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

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

/// One match per language the title is translated into (same series id): the UI shows them as a language
/// switch in one tab. `lang` (the settings language) comes first. Without a language list: `lang` alone.
pub fn parse_search(v: &Value, lang: &str) -> Vec<SourceMatch> {
    v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| {
            let id = m["id"].as_str()?;
            let at = &m["attributes"];
            let title = pick_title(at)?;
            let mut langs: Vec<&str> = at["availableTranslatedLanguages"].as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            if langs.is_empty() {
                langs.push(lang);
            }
            langs.sort_by_key(|l| (!l.eq_ignore_ascii_case(lang), *l));
            Some(langs.into_iter().map(move |l| SourceMatch {
                source: "mangadex".into(),
                source_id: id.into(),
                title: title.clone(),
                lang: l.into(),
                chapter_count: at["lastChapter"].as_str().and_then(|s| s.parse::<f64>().ok()).map(|n| n as u32),
                url: Some(format!("https://mangadex.org/title/{id}")),
            }).collect::<Vec<_>>())
        }).flatten().collect())
        .unwrap_or_default()
}

/// MangaDex `/manga?order[updatedAt]=desc&includes[]=cover_art` -> home-feed cards.
/// MangaDex ids are UUIDs, so `Manga.id` holds a stable hash of the UUID.
pub fn parse_recent(v: &Value) -> Vec<Manga> {
    v["data"].as_array().map(|a| a.iter().filter_map(|m| {
        let id = m["id"].as_str()?;
        let at = &m["attributes"];
        let cover = m["relationships"].as_array().and_then(|rs| {
            rs.iter().find(|r| r["type"].as_str() == Some("cover_art"))
                .and_then(|r| r["attributes"]["fileName"].as_str())
                .map(|f| format!("https://uploads.mangadex.org/covers/{id}/{f}.512.jpg"))
        }).unwrap_or_default();
        let genres = at["tags"].as_array().map(|ts| ts.iter().filter_map(|t| t["attributes"]["name"]["en"].as_str().map(String::from)).collect()).unwrap_or_default();
        let status = match at["status"].as_str().unwrap_or("") {
            "ongoing" => "RELEASING",
            "completed" => "FINISHED",
            "hiatus" => "HIATUS",
            "cancelled" => "CANCELLED",
            s => s,
        };
        let mut h = DefaultHasher::new();
        id.hash(&mut h);
        Some(Manga {
            id: h.finish(),
            title: pick_title(at)?,
            title_native: None,
            cover_url: cover,
            banner_url: None,
            year: at["year"].as_u64().map(|y| y as u32),
            status: status.to_string(),
            chapters: at["lastChapter"].as_str().and_then(|s| s.parse::<f64>().ok()).map(|n| n as u32),
            volumes: at["lastVolume"].as_str().and_then(|s| s.parse::<f64>().ok()).map(|n| n as u32).or_else(|| at["volumes"].as_u64().map(|n| n as u32)),
            description: at["description"]["en"].as_str().unwrap_or_default().to_string(),
            genres,
            score: None,
        })
    }).collect()).unwrap_or_default()
}

fn feed_entries(v: &Value) -> Vec<(String, Chapter)> {
    v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| {
            let at = &c["attributes"];
            if at["externalUrl"].is_string() || at["pages"].as_u64() == Some(0) {
                return None; // hosted elsewhere or empty: nothing to download
            }
            let number = at["chapter"].as_str().unwrap_or("Oneshot").to_string();
            let volume = at["volume"].as_str().map(String::from);
            Some((at["translatedLanguage"].as_str()?.to_string(), Chapter {
                id: c["id"].as_str()?.into(),
                number,
                volume,
                title: at["title"].as_str().filter(|t| !t.is_empty()).map(String::from),
                pages: at["pages"].as_u64().map(|p| p as u32),
            }))
        }).collect())
        .unwrap_or_default()
}

pub fn parse_feed(v: &Value) -> Vec<Chapter> {
    let mut seen = HashSet::new();
    feed_entries(v).into_iter().filter_map(|(_, c)| {
        seen.insert((c.number.clone(), c.volume.clone())).then_some(c)
    }).collect()
}

/// Counts downloadable chapters per language; `availableTranslatedLanguages` can be stale.
fn count_feed(v: &Value, counts: &mut HashMap<String, u32>, seen: &mut HashSet<(String, String, Option<String>)>) {
    for (lang, c) in feed_entries(v) {
        if seen.insert((lang.clone(), c.number, c.volume)) {
            *counts.entry(lang).or_insert(0) += 1;
        }
    }
}

fn with_counts(mut matches: Vec<SourceMatch>, counts: &HashMap<(String, String), u32>) -> Vec<SourceMatch> {
    matches.retain(|m| counts.contains_key(&(m.source_id.clone(), m.lang.clone())));
    for m in &mut matches {
        m.chapter_count = counts.get(&(m.source_id.clone(), m.lang.clone())).copied();
    }
    matches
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
            ("order[relevance]", "desc".into()),
        ];
        let v = http::get_json(&self.c, &format!("{API}/manga"), &q, "MangaDex search").await?;
        let matches = parse_search(&v, lang);
        let ids: HashSet<String> = matches.iter().map(|m| m.source_id.clone()).collect();
        let feeds = join_all(ids.into_iter().map(|id| async move {
            let (mut counts, mut seen) = (HashMap::new(), HashSet::new());
            for page in 0..20u32 {
                let q = [
                    ("limit", "500".into()),
                    ("offset", (page * 500).to_string()),
                    ("includeExternalUrl", "0".into()),
                ];
                let feed = http::get_json(&self.c, &format!("{API}/manga/{id}/feed"), &q, "MangaDex chapter counts").await?;
                count_feed(&feed, &mut counts, &mut seen);
                let total = feed["total"].as_u64().unwrap_or(0) as u32;
                if (page + 1) * 500 >= total {
                    break;
                }
            }
            Ok::<_, String>((id, counts))
        })).await;
        let counts: HashMap<(String, String), u32> = feeds.into_iter()
            .filter_map(Result::ok)
            .flat_map(|(id, by_lang)| by_lang.into_iter().map(move |(lang, n)| ((id.clone(), lang), n)))
            .collect();
        Ok(with_counts(matches, &counts))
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
    fn search_lists_every_language_wanted_first() {
        let v: Value = serde_json::from_str(r#"{"data":[{"id":"a","attributes":{"title":{"en":"A"},"availableTranslatedLanguages":["pt-br","en","es"]}}]}"#).unwrap();
        let langs: Vec<_> = parse_search(&v, "es").into_iter().map(|m| m.lang).collect();
        assert_eq!(langs, ["es", "en", "pt-br"]);
    }

    #[test]
    fn reborn_stale_language_has_no_source() {
        let search = serde_json::json!({"data":[{"id":"reborn","attributes":{
          "title":{"en":"Katekyo Hitman Reborn!"},"lastChapter":"409","availableTranslatedLanguages":["en","vi"]}}]});
        let feed = serde_json::json!({"total":3,"data":[
          {"id":"en-ext","attributes":{"chapter":"1","pages":20,"externalUrl":"https://x","translatedLanguage":"en"}},
          {"id":"vi-1","attributes":{"chapter":"1","pages":20,"externalUrl":null,"translatedLanguage":"vi"}},
          {"id":"vi-1-dup","attributes":{"chapter":"1","pages":18,"externalUrl":null,"translatedLanguage":"vi"}}]});
        let (mut counts, mut seen) = (HashMap::new(), HashSet::new());
        count_feed(&feed, &mut counts, &mut seen);
        assert_eq!(counts.get("en"), None);
        assert_eq!(counts.get("vi"), Some(&1));
        let keyed: HashMap<(String, String), u32> = counts.into_iter().map(|(l, n)| (("reborn".into(), l), n)).collect();
        let hits = with_counts(parse_search(&search, "en"), &keyed);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].lang.as_str(), hits[0].chapter_count), ("vi", Some(1)));
    }

    #[tokio::test]
    #[ignore]
    async fn reborn_live_source_has_matching_chapter_count() {
        let md = MangaDex::new(http::client());
        let hits = md.search(&["Reborn!".into()], "en").await.unwrap();
        let hit = hits.iter().find(|m| m.title == "Katekyo Hitman Reborn!").expect("Reborn source");
        assert_ne!(hit.lang, "en", "stale English language must not be advertised");
        let ch = md.chapters(&hit.source_id, &hit.lang).await.unwrap();
        assert!(!ch.is_empty());
        assert_eq!(hit.chapter_count, Some(ch.len() as u32));
    }

    #[test]
    fn feed_fixture_dedups_and_skips_external() {
        let v: Value = serde_json::from_str(r#"{"data":[
          {"id":"a","attributes":{"volume":"1","chapter":"0.01","title":"Black","externalUrl":null,"translatedLanguage":"en","pages":94}},
          {"id":"b","attributes":{"volume":"1","chapter":"0.01","title":"Dup","externalUrl":null,"translatedLanguage":"en","pages":90}},
          {"id":"c","attributes":{"volume":null,"chapter":"2","title":"","externalUrl":"https://x","translatedLanguage":"en","pages":3}},
          {"id":"d","attributes":{"volume":null,"chapter":null,"title":"","externalUrl":null,"translatedLanguage":"en","pages":5}}]}"#).unwrap();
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

    #[test]
    fn recent_fixture_maps_cover_and_status() {
        let v: Value = serde_json::from_str(r#"{"data":[{
          "id":"11111111-2222-3333-4444-555555555555","attributes":{"title":{"en":"Akane-banashi"},"status":"ongoing","year":2022,"lastChapter":"10","lastVolume":"2",
            "tags":[{"attributes":{"name":{"en":"Drama"}}}]},
          "relationships":[{"type":"cover_art","id":"c","attributes":{"fileName":"abc.jpg"}}]}]}"#).unwrap();
        let m = parse_recent(&v).remove(0);
        assert_eq!(m.title, "Akane-banashi");
        assert_eq!(m.status, "RELEASING");
        assert_eq!(m.chapters, Some(10));
        assert_eq!(m.genres, ["Drama"]);
        assert_eq!(m.cover_url, "https://uploads.mangadex.org/covers/11111111-2222-3333-4444-555555555555/abc.jpg.512.jpg");
        assert!(parse_recent(&Value::Null).is_empty());
    }
}
