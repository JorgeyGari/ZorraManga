//! Best-effort per-volume ISBNs from OpenLibrary, then Google Books (no keys), cached on disk per series for 30 days.
//! Only results whose title, volume number and publisher clearly match are accepted; everything else stays `null`.
//! Google Books without a key often answers 429 (quota 0), hence OpenLibrary first.
use super::fuzzy::norm;
use crate::http;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const GOOGLE: &str = "https://www.googleapis.com/books/v1/volumes";
const OPEN_LIBRARY: &str = "https://openlibrary.org/search.json";
const TTL: u64 = 30 * 86400;
const PAGE: usize = 40;
const MAX_PAGES: usize = 3;
const TOTAL_TIMEOUT: Duration = Duration::from_secs(10);

/// Words that mark a different product (guide, art book...) when found between the series title and the number.
const NOISE: [&str; 8] = ["guia", "oficial", "artbook", "novela", "fanbook", "anime", "pack", "cofre"];
const VOL_MARKERS: [&str; 8] = ["n", "no", "num", "numero", "vol", "volumen", "tomo", "v"];

fn valid_isbn13(s: &str) -> bool {
    let d: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    d.len() == 13 && s.len() == 13 && d.iter().enumerate().map(|(i, v)| v * if i % 2 == 0 { 1 } else { 3 }).sum::<u32>() % 10 == 0
}

/// Volume number of a catalogue title for the series: "Berserk Maximum nº 1" and "MAXIMUM BERSERK 1" -> Some(1).
fn volume_of(title: &str, series: &str) -> Option<u32> {
    let (t, s) = (norm(title), norm(series));
    let (toks, stoks): (Vec<&str>, Vec<&str>) = (t.split_whitespace().collect(), s.split_whitespace().collect());
    let p = toks.windows(stoks.len().max(1)).position(|w| w == stoks.as_slice())?;
    let tail = &toks[p + stoks.len()..];
    let (num, between) = tail.split_last()?;
    let n: u32 = num.parse().ok()?;
    let extras: Vec<&&str> = toks[..p].iter().chain(between).filter(|w| !VOL_MARKERS.contains(*w)).collect();
    (extras.len() <= 2 && !extras.iter().any(|w| NOISE.contains(*w))).then_some(n)
}

/// A catalogue entry from any provider.
struct Cand<'a> {
    title: &'a str,
    publishers: Vec<&'a str>,
    isbns: Vec<&'a str>,
}

fn match_cands(cands: Vec<Cand>, series: &str, publisher: &str, wanted: &[String], out: &mut BTreeMap<String, String>) {
    let Some(first) = norm(publisher).split_whitespace().next().filter(|w| w.len() >= 3).map(String::from) else { return };
    for c in cands {
        if !c.publishers.iter().any(|p| norm(p).contains(&first)) {
            continue;
        }
        let Some(n) = volume_of(c.title, series) else { continue };
        let key = wanted.iter().find(|w| w.trim().trim_start_matches('0').parse::<u32>().ok() == Some(n));
        // Spanish registrant group only: catalogues also list foreign editions under the same title.
        let isbn = c.isbns.iter().find(|i| i.starts_with("97884") && valid_isbn13(i));
        if let (Some(k), Some(isbn)) = (key, isbn) {
            out.entry(k.clone()).or_insert_with(|| isbn.to_string()); // first (most relevant) hit wins
        }
    }
}

/// Google Books `items` response.
pub fn match_google(v: &Value, series: &str, publisher: &str, wanted: &[String], out: &mut BTreeMap<String, String>) {
    let cands = v["items"].as_array().into_iter().flatten().filter_map(|it| {
        let vi = &it["volumeInfo"];
        Some(Cand {
            title: vi["title"].as_str()?,
            publishers: vi["publisher"].as_str().into_iter().collect(),
            isbns: vi["industryIdentifiers"].as_array()?.iter().filter(|i| i["type"] == "ISBN_13").filter_map(|i| i["identifier"].as_str()).collect(),
        })
    });
    match_cands(cands.collect(), series, publisher, wanted, out);
}

fn strs(x: &Value) -> Vec<&str> {
    x.as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect()
}

/// OpenLibrary `search.json` response.
pub fn match_openlibrary(v: &Value, series: &str, publisher: &str, wanted: &[String], out: &mut BTreeMap<String, String>) {
    let cands = v["docs"].as_array().into_iter().flatten().filter_map(|d| {
        Some(Cand { title: d["title"].as_str()?, publishers: strs(&d["publisher"]), isbns: strs(&d["isbn"]) })
    });
    match_cands(cands.collect(), series, publisher, wanted, out);
}

#[derive(Serialize, Deserialize)]
struct Cache {
    ts: u64,
    isbns: BTreeMap<String, String>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Fill what Google Books knows. Never errors: any failure or timeout yields what was found so far.
pub async fn lookup(c: &reqwest::Client, cache_dir: &PathBuf, series_key: &str, series: &str, publisher: &str, wanted: &[String]) -> BTreeMap<String, String> {
    let path = cache_dir.join(format!("isbn-{}.json", series_key.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>()));
    if let Some(cache) = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<Cache>(&s).ok()) {
        if now().saturating_sub(cache.ts) < TTL {
            return cache.isbns;
        }
    }
    let mut found = BTreeMap::new();
    let first = norm(publisher).split_whitespace().next().unwrap_or("").to_string();
    let done = tokio::time::timeout(TOTAL_TIMEOUT, async {
        // OpenLibrary: one keyless call, good Spanish coverage.
        let q = [
            ("title", series.to_string()),
            ("publisher", first),
            ("language", "spa".into()),
            ("limit", "100".into()),
            ("fields", "title,publisher,isbn".into()),
        ];
        let Ok(v) = http::get_json(c, OPEN_LIBRARY, &q, "OpenLibrary").await else { return false };
        match_openlibrary(&v, series, publisher, wanted, &mut found);
        // Google Books for what is still missing. Single attempts: keyless quota is often exhausted (429).
        for page in 0..MAX_PAGES {
            if wanted.iter().all(|w| found.contains_key(w)) {
                break;
            }
            let q = [
                ("q", format!("intitle:\"{series}\" inpublisher:\"{publisher}\"")),
                ("langRestrict", "es".into()),
                ("printType", "books".into()),
                ("maxResults", PAGE.to_string()),
                ("startIndex", (page * PAGE).to_string()),
                ("fields", "items(volumeInfo(title,publisher,industryIdentifiers))".into()),
            ];
            let Ok(resp) = c.get(GOOGLE).query(&q).send().await else { break };
            let Ok(v) = resp.json::<Value>().await else { break };
            match_google(&v, series, publisher, wanted, &mut found);
            if v["items"].as_array().map_or(0, Vec::len) < PAGE {
                break;
            }
        }
        true
    })
    .await;
    // Cache complete lookups only, so a network blip is retried next time.
    if done == Ok(true) {
        let _ = std::fs::create_dir_all(cache_dir);
        let _ = std::fs::write(&path, serde_json::to_string(&Cache { ts: now(), isbns: found.clone() }).unwrap_or_default());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(file: &str, series: &str, publisher: &str, wanted: &[&str]) -> BTreeMap<String, String> {
        let v: Value = serde_json::from_str(file).unwrap();
        let mut out = BTreeMap::new();
        let w: Vec<String> = wanted.iter().map(|s| s.to_string()).collect();
        if v.get("docs").is_some() { match_openlibrary(&v, series, publisher, &w, &mut out) } else { match_google(&v, series, publisher, &w, &mut out) }
        out
    }

    const G: &str = include_str!("fixtures/googlebooks.json");
    const O: &str = include_str!("fixtures/openlibrary.json");

    #[test]
    fn google_accepts_only_clear_matches() {
        let m = run(G, "Berserk", "Panini Manga", &["1", "02", "3", "4", "5", "9"]);
        assert_eq!(m.get("1").map(String::as_str), Some("9788491670001")); // first duplicate wins
        assert_eq!(m.get("02").map(String::as_str), Some("9788491670018"));
        for k in ["3", "4", "5", "9"] {
            assert!(!m.contains_key(k), "{k}: guide book / other publisher / bad checksum / no ISBN-13 / absent");
        }
        assert!(run(G, "Berserk", "", &["1"]).is_empty());
        assert_eq!(run(G, "Berserk", "Norma Editorial", &["3"]).get("3").map(String::as_str), Some("9788491670032"));
    }

    #[test]
    fn openlibrary_prefers_spanish_isbn_and_publisher() {
        let m = run(O, "Berserk", "Panini Manga", &["1", "6", "7"]);
        // vol 1: English Dark Horse entry has no 97884 ISBN -> skipped; the "MAXIMUM BERSERK 1" entry wins
        assert_eq!(m.get("1").map(String::as_str), Some("9788491670155"));
        assert_eq!(m.get("6").map(String::as_str), Some("9788491673828"));
        assert!(!m.contains_key("7"), "Norma volume must not be used for Panini");
    }

    #[test]
    fn volume_parsing() {
        assert_eq!(volume_of("Berserk Maximum nº 1", "Berserk"), Some(1));
        assert_eq!(volume_of("MAXIMUM BERSERK 1", "Berserk"), Some(1));
        assert_eq!(volume_of("Berserk, Vol. 12", "Berserk"), Some(12));
        assert_eq!(volume_of("Berserk Guía Oficial 3", "Berserk"), None);
        assert_eq!(volume_of("Berserker 3", "Berserk"), None);
        assert_eq!(volume_of("Naruto 3", "Berserk"), None);
        assert_eq!(volume_of("Berserk", "Berserk"), None);
        assert_eq!(volume_of("Berserk Deluxe Edition Big Box 1", "Berserk"), None); // too many extra words
    }

    #[test]
    fn checksum() {
        assert!(valid_isbn13("9788491670001") && !valid_isbn13("9788491670002") && !valid_isbn13("978849167000"));
    }

    // Live: cargo test -- --ignored
    #[tokio::test]
    #[ignore]
    async fn live_isbn_lookup() {
        let dir = std::env::temp_dir().join("zorramanga-live-isbn");
        let _ = std::fs::remove_dir_all(&dir);
        let wanted: Vec<String> = (1..=6).map(|n| n.to_string()).collect();
        let m = lookup(&crate::http::client(), &dir, "live", "Berserk", "Panini Manga", &wanted).await;
        eprintln!("{m:?}");
        assert!(!m.is_empty());
    }
}
