mod bato;
mod eurocomics;
mod mangadex;
mod suwayomi;

use crate::model::{Chapter, Res, Settings, SourceMatch};
use async_trait::async_trait;
use std::cmp::Ordering;

#[async_trait]
pub trait Source: Send + Sync {
    fn id(&self) -> &'static str;
    async fn search(&self, title: &str, lang: &str) -> Res<Vec<SourceMatch>>;
    /// Chapters in any order; callers sort with `sort_chapters`.
    async fn chapters(&self, source_id: &str, lang: &str) -> Res<Vec<Chapter>>;
    /// Absolute image URLs in reading order.
    async fn pages(&self, chapter_id: &str) -> Res<Vec<String>>;
}

/// Sources that are configured. Eurocomics and Suwayomi need a URL in settings.
pub fn all(c: &reqwest::Client, s: &Settings) -> Vec<Box<dyn Source>> {
    let url = |o: &Option<String>| o.as_deref().map(str::trim).filter(|u| !u.is_empty()).map(|u| u.trim_end_matches('/').to_string());
    let mut v: Vec<Box<dyn Source>> = vec![
        Box::new(mangadex::MangaDex::new(c.clone())),
        Box::new(bato::Bato::new(c.clone(), url(&s.bato_url))),
    ];
    if let Some(u) = url(&s.eurocomics_url) {
        v.push(Box::new(eurocomics::Eurocomics::new(c.clone(), u)));
    }
    if let Some(u) = url(&s.suwayomi_url) {
        v.push(Box::new(suwayomi::Suwayomi::new(c.clone(), u)));
    }
    v
}

pub fn get(c: &reqwest::Client, s: &Settings, id: &str) -> Res<Box<dyn Source>> {
    all(c, s).into_iter().find(|x| x.id() == id).ok_or_else(|| match id {
        "eurocomics" => "Eurocomics is not configured: set its base URL in Settings.".into(),
        "suwayomi" => "Suwayomi is not configured: set the server URL in Settings.".into(),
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
}
