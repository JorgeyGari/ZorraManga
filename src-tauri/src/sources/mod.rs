mod bato;
pub mod eurocomics;
mod html;
mod leercapitulo;
mod madara;
pub mod mangadex;
mod mangakatana;
mod mangaoni;
mod mangapill;
mod mangastream;
mod suwayomi;
mod weebcentral;

use crate::model::{Chapter, Res, Settings, SourceMatch};
use async_trait::async_trait;
use std::cmp::Ordering;
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[async_trait]
pub trait Source: Send + Sync {
    fn id(&self) -> &'static str;
    /// `titles[0]` is the main title; the rest are alternates (Spanish, romaji, synonyms).
    async fn search(&self, titles: &[String], lang: &str) -> Res<Vec<SourceMatch>>;
    /// Chapters in any order; callers sort with `sort_chapters`.
    async fn chapters(&self, source_id: &str, lang: &str) -> Res<Vec<Chapter>>;
    /// Absolute image URLs in reading order.
    async fn pages(&self, chapter_id: &str) -> Res<Vec<String>>;
    /// Site URL sent as `Referer` with every page request; image hosts that answer 403 without it need this.
    fn referer(&self) -> Option<&str> {
        None
    }
    /// Chapters are whole volumes delivered as one archive file (see `fetch_archive`) instead of page URLs.
    fn volume_based(&self) -> bool {
        false
    }
    /// Downloads the archive of a volume to `dest`, resuming a partial file. `Ok(false)` = cancelled.
    async fn fetch_archive(&self, _chapter_id: &str, _dest: &Path, _progress: &(dyn Fn(u64, u64) + Send + Sync), _cancel: &AtomicBool) -> Res<bool> {
        Err("This source does not deliver archives.".into())
    }
}

/// Sources that are configured. Eurocomics, Suwayomi and Bato need a URL in settings (the Bato domains are gone).
pub fn all(c: &reqwest::Client, s: &Settings, euro: &eurocomics::Eurocomics) -> Vec<Box<dyn Source>> {
    let url = |o: &Option<String>| o.as_deref().map(str::trim).filter(|u| !u.is_empty()).map(|u| u.trim_end_matches('/').to_string());
    let mut v: Vec<Box<dyn Source>> = vec![
        Box::new(mangadex::MangaDex::new(c.clone())),
        Box::new(mangapill::Mangapill::new(c.clone())),
        Box::new(weebcentral::WeebCentral::new(c.clone())),
        Box::new(mangakatana::MangaKatana::new(c.clone())),
        Box::new(leercapitulo::LeerCapitulo::new(c.clone())),
        Box::new(mangaoni::MangaOni::new(c.clone())),
        Box::new(euro.clone()),
    ];
    v.extend(madara::SITES.iter().map(|&site| Box::new(madara::Madara::new(c.clone(), site)) as Box<dyn Source>));
    v.extend(mangastream::SITES.iter().map(|&site| Box::new(mangastream::MangaStream::new(c.clone(), site)) as Box<dyn Source>));
    if let Some(u) = url(&s.bato_url) {
        v.push(Box::new(bato::Bato::new(c.clone(), u)));
    }
    if let Some(u) = url(&s.suwayomi_url) {
        v.push(Box::new(suwayomi::Suwayomi::new(c.clone(), u)));
    }
    v
}

pub fn get(c: &reqwest::Client, s: &Settings, euro: &eurocomics::Eurocomics, id: &str) -> Res<Box<dyn Source>> {
    all(c, s, euro).into_iter().find(|x| x.id() == id).ok_or_else(|| match id {
        "suwayomi" => "Suwayomi is not configured: set the server URL in Settings.".into(),
        "bato" => "Bato is not configured: its domains are closed, set a working mirror URL in Settings.".into(),
        _ => format!("Unknown source '{id}'."),
    })
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok()
}

/// Numeric chapters ascending (so 2 < 10 < 10.5), non-numeric ones last in text order.
pub fn sort_chapters(v: &mut [Chapter]) {
    v.sort_by(|a, b| match (num(&a.number), num(&b.number)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.number.cmp(&b.number),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(n: &str) -> Chapter {
        Chapter { id: n.into(), number: n.into(), volume: None, title: None, pages: None }
    }

    #[test]
    fn sorts_numerically() {
        let mut v: Vec<_> = ["10", "2", "10.5", "Extra", "0.1", "1", "Bonus"].iter().map(|n| ch(n)).collect();
        sort_chapters(&mut v);
        let got: Vec<_> = v.iter().map(|c| c.number.as_str()).collect();
        assert_eq!(got, ["0.1", "1", "2", "10", "10.5", "Bonus", "Extra"]);
    }

    /// Network smoke test of the scraped sources: `cargo test live_scraped -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_scraped() {
        let c = crate::http::client();
        let mut v: Vec<Box<dyn Source>> = vec![
            Box::new(mangadex::MangaDex::new(c.clone())),
            Box::new(mangapill::Mangapill::new(c.clone())),
            Box::new(weebcentral::WeebCentral::new(c.clone())),
            Box::new(mangakatana::MangaKatana::new(c.clone())),
            Box::new(leercapitulo::LeerCapitulo::new(c.clone())),
            Box::new(mangaoni::MangaOni::new(c.clone())),
        ];
        v.extend(madara::SITES.iter().map(|&s| Box::new(madara::Madara::new(c.clone(), s)) as Box<dyn Source>));
        v.extend(mangastream::SITES.iter().map(|&s| Box::new(mangastream::MangaStream::new(c.clone(), s)) as Box<dyn Source>));
        for s in v {
            let t = vec![std::env::var("Q").unwrap_or("Berserk".into())];
            let m = match s.search(&t, "en").await {
                Ok(m) => m,
                Err(e) => { println!("{}: SEARCH ERR {e}", s.id()); continue; }
            };
            let Some(first) = m.first() else { println!("{}: no search hits", s.id()); continue };
            let mut ch = match s.chapters(&first.source_id, &first.lang).await {
                Ok(c) => c,
                Err(e) => { println!("{}: CHAPTERS ERR {e}", s.id()); continue; }
            };
            sort_chapters(&mut ch);
            let Some(c0) = ch.last() else { println!("{}: {} hits, {:?}, 0 chapters", s.id(), m.len(), first.title); continue };
            let pages = s.pages(&c0.id).await;
            let img = match pages.as_ref().ok().and_then(|p| p.first()) {
                Some(u) => crate::http::get_bytes(&c, u, s.referer()).await.map(|b| format!("{}B image={}", b.len(), image::guess_format(&b).is_ok())).map_err(|e| format!("{e} {u}")),
                None => Err("no pages".into()),
            };
            println!("{}: {} hits ({:?}, {}), {} chapters (last {:?}), {} pages, first page: {:?}", s.id(), m.len(), first.title, first.lang, ch.len(), c0.number, pages.map(|p| p.len()).unwrap_or(0), img);
        }
    }
}
