//! MyAnimeList through the Jikan v4 REST API. ~3 req/s: calls are spaced 400ms, 429 handled by `http::send`.
use super::fuzzy;
use super::{Ctx, Metadata, MetadataProvider};
use crate::http;
use crate::model::Res;
use async_trait::async_trait;
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const API: &str = "https://api.jikan.moe/v4";
const SPACING: Duration = Duration::from_millis(400);

pub struct Jikan {
    c: reqwest::Client,
    last: Mutex<Option<Instant>>,
}

impl Jikan {
    pub fn new(c: reqwest::Client) -> Self {
        Self { c, last: Mutex::new(None) }
    }

    async fn get(&self, url: &str, q: &[(&str, String)]) -> Res<Value> {
        let mut last = self.last.lock().await; // held across the request: serialises callers
        if let Some(t) = *last {
            tokio::time::sleep(SPACING.saturating_sub(t.elapsed())).await;
        }
        let r = http::get_json(&self.c, url, q, "Jikan (MyAnimeList)").await;
        *last = Some(Instant::now());
        r
    }
}

fn names(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str().map(String::from)).collect()).unwrap_or_default()
}

/// MAL lists people as "Miura, Kentarou".
fn flip(n: &str) -> String {
    match n.split_once(", ") {
        Some((l, f)) => format!("{f} {l}"),
        None => n.to_string(),
    }
}

fn status(s: &str) -> String {
    match s {
        "Publishing" => "RELEASING",
        "Finished" => "FINISHED",
        "On Hiatus" => "HIATUS",
        "Discontinued" => "CANCELLED",
        "Not yet published" => "NOT_YET_RELEASED",
        o => o,
    }
    .into()
}

pub fn parse_entry(d: &Value) -> Metadata {
    let explicit = names(&d["explicit_genres"]);
    let mut m = Metadata {
        title: d["title_english"].as_str().or(d["title"].as_str()).unwrap_or_default().into(),
        title_original: d["title_japanese"].as_str().unwrap_or_default().into(),
        alt_titles: d["titles"].as_array().map(|a| a.iter().filter_map(|t| t["title"].as_str().map(String::from)).collect()).unwrap_or_default(),
        summary: d["synopsis"].as_str().unwrap_or_default().replace("[Written by MAL Rewrite]", "").trim().into(),
        authors: d["authors"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str().map(flip)).collect()).unwrap_or_default(),
        // original magazine is the closest thing MAL has to a publisher
        publisher: names(&d["serializations"]).into_iter().next(),
        genres: [names(&d["genres"]), explicit.clone()].concat(),
        tags: names(&d["themes"]),
        demographic: names(&d["demographics"]).into_iter().next(),
        status: d["status"].as_str().map(status).unwrap_or_default(),
        year: d["published"]["prop"]["from"]["year"].as_u64().map(|y| y as u32),
        start_date: d["published"]["from"].as_str().and_then(|s| s.get(..10)).map(String::from),
        volumes: d["volumes"].as_u64().map(|n| n as u32),
        chapters: d["chapters"].as_u64().map(|n| n as u32),
        score: d["score"].as_f64().map(|s| s as f32),
        cover_url: d["images"]["jpg"]["large_image_url"].as_str().or(d["images"]["jpg"]["image_url"].as_str()).unwrap_or_default().into(),
        rtl: d["type"].as_str().map(|t| !matches!(t, "Manhwa" | "Manhua" | "OEL")),
        age_rating: explicit.iter().any(|g| g == "Hentai" || g == "Erotica").then(|| "Adults Only 18+".to_string()),
        links: d["url"].as_str().map(|u| vec![u.to_string()]).unwrap_or_default(),
        ..Default::default()
    };
    m.ids.mal = d["mal_id"].as_u64();
    m
}

#[async_trait]
impl MetadataProvider for Jikan {
    async fn fetch(&self, ctx: &Ctx) -> Res<Option<Metadata>> {
        if let Some(id) = ctx.mal_id {
            let v = self.get(&format!("{API}/manga/{id}"), &[]).await?;
            return Ok(v["data"].is_object().then(|| parse_entry(&v["data"])));
        }
        let Some(q) = ctx.titles.first() else { return Ok(None) };
        let v = self.get(&format!("{API}/manga"), &[("q", q.clone()), ("limit", "5".into()), ("sfw", "false".into())]).await?;
        let best = v["data"].as_array().into_iter().flatten().filter_map(|d| {
            let titles = [d["title"].as_str(), d["title_english"].as_str(), d["title_japanese"].as_str()];
            let s = ctx.titles.iter().flat_map(|q| titles.iter().flatten().map(move |t| fuzzy::score(q, t))).fold(0.0f32, f32::max);
            (s >= fuzzy::MATCH_THRESHOLD).then_some((s, d))
        }).max_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        Ok(best.map(|(_, d)| parse_entry(d)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let v: Value = serde_json::from_str(include_str!("fixtures/jikan.json")).unwrap();
        let m = parse_entry(&v["data"][0]);
        assert_eq!((m.ids.mal, m.title.as_str(), m.title_original.as_str()), (Some(2), "Berserk", "ベルセルク"));
        assert_eq!(m.authors, ["Kentarou Miura", "Studio Gaga"]);
        assert_eq!((m.genres.as_slice(), m.tags.as_slice()), (&["Action".to_string(), "Drama".to_string()][..], &["Gore".to_string(), "Mythology".to_string()][..]));
        assert_eq!((m.demographic.as_deref(), m.publisher.as_deref(), m.status.as_str()), (Some("Seinen"), Some("Young Animal"), "RELEASING"));
        assert_eq!((m.year, m.start_date.as_deref(), m.score), (Some(1989), Some("1989-08-25"), Some(9.47)));
        assert!(m.summary.ends_with("revenge.") && m.age_rating.is_none());
        assert!(m.cover_url.ends_with("157897l.jpg"));
    }
}
