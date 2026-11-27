//! Helpers shared by the scraped (HTML) sources.
use crate::metadata::fuzzy::{score, MATCH_THRESHOLD};
use crate::model::SourceMatch;
use scraper::{ElementRef, Html, Selector};

pub fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("static selector")
}

pub fn text(e: ElementRef) -> String {
    e.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Absolute URL from a `href`/`src` of a page at `base` (scheme + host, no trailing slash).
pub fn abs(base: &str, href: &str) -> String {
    let h = href.trim();
    if h.starts_with("http") {
        h.to_string()
    } else if let Some(rest) = h.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        format!("{base}/{}", h.trim_start_matches('/'))
    }
}

/// First non-empty attribute of the element, in the given order (lazy-loaded images keep the URL in `data-*`).
pub fn attr<'a>(e: ElementRef<'a>, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|n| e.value().attr(n).map(str::trim).filter(|v| !v.is_empty()))
}

/// Chapter number and title from a list label such as `Chapter 12.5: The Dawn` or `Group 2 Chapter 386`.
/// Without any digit the whole label is the number, so `sort_chapters` puts it last.
pub fn chapter_label(label: &str) -> (String, Option<String>) {
    let label = label.trim();
    let low = label.to_ascii_lowercase();
    let from = ["chapter", "chapitre", "capitulo", "capítulo", "capitol"].iter().filter_map(|w| low.rfind(w).map(|i| i + w.len())).max().unwrap_or(0);
    let rest = &label[from..];
    let Some(start) = rest.find(|c: char| c.is_ascii_digit()) else {
        return (label.to_string(), None);
    };
    let b = rest.as_bytes();
    let mut end = start;
    while end < b.len() && b[end].is_ascii_digit() {
        end += 1;
    }
    if end + 1 < b.len() && b[end] == b'.' && b[end + 1].is_ascii_digit() {
        end += 1;
        while end < b.len() && b[end].is_ascii_digit() {
            end += 1;
        }
    }
    let title = rest[end..].trim_matches(|c: char| c.is_whitespace() || "-:–—".contains(c));
    (rest[start..end].to_string(), (!title.is_empty()).then(|| title.to_string()))
}

/// Search pages also list loosely related series ("Magic Emperor" for "Berserk"): keep the confident
/// matches against any of the candidate titles, at most five.
pub fn keep_relevant(titles: &[String], mut v: Vec<SourceMatch>) -> Vec<SourceMatch> {
    v.retain(|m| titles.iter().any(|t| score(t, &m.title) >= MATCH_THRESHOLD));
    v.truncate(5);
    v
}

/// Parse once, query many times.
pub fn parse(html: &str) -> Html {
    Html::parse_document(html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(chapter_label("Chapter 12.5: The Dawn"), ("12.5".into(), Some("The Dawn".into())));
        assert_eq!(chapter_label(" Group 2 Chapter 386"), ("386".into(), None));
        assert_eq!(chapter_label("Chapter 7 - Tom's 2nd trip"), ("7".into(), Some("Tom's 2nd trip".into())));
        assert_eq!(chapter_label("Chapitre 383"), ("383".into(), None));
        assert_eq!(chapter_label("Oneshot"), ("Oneshot".into(), None));
    }

    #[test]
    fn urls() {
        assert_eq!(abs("https://a.b", "/x/y"), "https://a.b/x/y");
        assert_eq!(abs("https://a.b", "//c.d/i.jpg"), "https://c.d/i.jpg");
        assert_eq!(abs("https://a.b", "https://c.d/i"), "https://c.d/i");
    }
}
