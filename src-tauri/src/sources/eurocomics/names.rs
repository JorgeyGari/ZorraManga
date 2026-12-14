//! Parsing of free-form Eurocomics file names and caption posts into (series, volume, publisher).
use crate::metadata::fuzzy::{norm, score};

const COMIC_EXTS: [&str; 8] = ["cbz", "cbr", "zip", "rar", "7z", "pdf", "cb7", "cbt"];
/// Words that tag who scanned/uploaded the file, never part of the title.
const SCANNERS: [&str; 6] = ["eurocomicss", "eurocomiccs", "eurocomics", "eurocomicsss", "taiga", "crg"];
const VOLUME_MARKERS: [&str; 7] = ["tomo", "vol", "volumen", "numero", "num", "n", "nº"];
/// Spanish/English/romaji particles ignored when matching titles by token overlap.
const STOP: [&str; 20] = ["de", "la", "el", "los", "las", "del", "y", "the", "of", "a", "no", "wa", "to", "ga", "ni", "en", "san", "kun", "chan", "sama"];

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    /// Series as written (underscores replaced).
    pub series: String,
    /// Normalised series, used to group files of the same series.
    pub key: String,
    pub volume: Option<u32>,
    pub publisher: Option<&'static str>,
    pub reduced: bool,
}

pub fn is_comic_file(name: &str, mime: Option<&str>) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    COMIC_EXTS.contains(&ext.as_str())
        || mime.is_some_and(|m| ["zip", "rar", "x-7z", "pdf", "cbz", "cbr"].iter().any(|k| m.contains(k)))
}

fn publisher_of(tok: &str) -> Option<&'static str> {
    Some(match tok {
        "panini" => "Panini",
        "norma" => "Norma",
        "ivrea" => "Ivrea",
        "glenat" => "Glénat",
        "milky" => "Milky Way",
        "planeta" => "Planeta",
        "distrito" => "Distrito",
        "hidra" => "Hidra",
        "babylon" => "Babylon",
        "serendipia" => "Serendipia",
        "satori" => "Satori",
        _ => return None,
    })
}

/// Removes `[..]` / `(..)` groups, returning the remaining text and the group contents.
fn split_groups(s: &str) -> (String, Vec<String>) {
    let (mut out, mut groups, mut cur, mut depth) = (String::new(), Vec::new(), String::new(), 0usize);
    for c in s.chars() {
        match c {
            '[' | '(' => {
                depth += 1;
                if depth == 1 {
                    out.push(' ');
                    continue;
                }
            }
            ']' | ')' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    groups.push(std::mem::take(&mut cur));
                    continue;
                }
            }
            _ => {}
        }
        if depth > 0 {
            cur.push(c);
        } else {
            out.push(c);
        }
    }
    (out, groups)
}

/// `Tomo`, `Vol.`, `nº`, `#` immediately followed by digits ("Vol.3", "#12", "Tomo04").
fn glued_number(tok: &str) -> Option<u32> {
    let t = tok.to_lowercase();
    std::iter::once("#").chain(VOLUME_MARKERS).find_map(|m| {
        let rest = t.strip_prefix(m)?.trim_start_matches('.');
        (!rest.is_empty() && rest.len() <= 4 && rest.chars().all(|c| c.is_ascii_digit())).then(|| rest.parse().ok()).flatten()
    })
}

fn plain_number(tok: &str) -> Option<u32> {
    // 4-digit numbers are years ("Norma 2021"), not volumes
    (tok.len() <= 3 && !tok.is_empty() && tok.chars().all(|c| c.is_ascii_digit())).then(|| tok.parse().ok()).flatten()
}

fn is_dash(t: &str) -> bool {
    matches!(t, "-" | "–" | "—")
}

/// Parses a file name (with or without extension) or a caption title like `Hayate mayordomo de combate 1`.
pub fn parse(name: &str) -> Parsed {
    let stem = match name.rsplit_once('.') {
        Some((s, e)) if COMIC_EXTS.contains(&e.to_lowercase().as_str()) => s,
        _ => name,
    };
    // "Buenas.Noches,.Punpun.01": dot-separated names have no spaces at all
    let stem = if stem.contains(char::is_whitespace) { stem.to_string() } else { stem.replace('.', " ") };
    let (text, groups) = split_groups(&stem.replace('_', " "));
    let reduced = groups.iter().any(|g| norm(g).contains("reducido")) || norm(&text).contains("reducido");
    let toks: Vec<&str> = text.split_whitespace().collect();

    // volume: explicit marker first ("Tomo 13", "Vol.3"), else the first small number after a word
    let mut vol: Option<(usize, usize, u32)> = None; // (series ends at, volume token index, value)
    for (i, t) in toks.iter().enumerate() {
        if i + 1 < toks.len() && VOLUME_MARKERS.contains(&norm(t).as_str()) {
            if let Some(n) = plain_number(toks[i + 1]) {
                vol = Some((i, i + 1, n));
                break;
            }
        }
        if i > 0 {
            if let Some(n) = glued_number(t) {
                vol = Some((i, i, n));
                break;
            }
        }
    }
    if vol.is_none() {
        vol = toks.iter().enumerate().skip(1).find_map(|(i, t)| plain_number(t).map(|n| (i, i, n)));
    }

    let (series_toks, after): (&[&str], &[&str]) = match vol {
        Some((end, vi, _)) => (&toks[..end], &toks[vi + 1..]),
        None => (&toks[..], &[]),
    };
    // publisher: tags first, then words after the volume, then inside the title
    let publisher = groups.iter().flat_map(|g| g.split_whitespace().map(String::from).collect::<Vec<_>>())
        .chain(after.iter().map(|s| s.to_string()))
        .chain(series_toks.iter().map(|s| s.to_string()))
        .find_map(|w| publisher_of(&norm(&w)));
    let kept: Vec<&str> = series_toks
        .iter()
        .copied()
        .filter(|t| !is_dash(t) && !SCANNERS.contains(&norm(t).as_str()) && publisher_of(&norm(t)).is_none() && norm(t) != "way")
        .collect();
    let series = kept.join(" ").trim_matches(|c: char| c == '-' || c == ',' || c.is_whitespace()).to_string();
    Parsed { key: norm(&series), series, volume: vol.map(|v| v.2), publisher, reduced }
}

/// `#Hayate mayordomo de combate 1 #Primicia #KenjiroHata` -> parse("Hayate mayordomo de combate 1").
pub fn parse_caption(text: &str) -> Option<Parsed> {
    let first = text.split('#').map(str::trim).find(|s| !s.is_empty())?;
    let p = parse(first);
    (!p.key.is_empty()).then_some(p)
}

fn tokens(s: &str) -> Vec<String> {
    norm(s).split_whitespace().filter(|t| !STOP.contains(t)).map(String::from).collect()
}

/// Confidence 0..1 that file series `key` is the series a user searched for as `query`.
/// Besides fuzzy similarity this accepts a short file title contained in the long Spanish title
/// ("HAYATE" for "Hayate, mayordomo de combate") and vice versa ("Akira" in an author-prefixed title).
pub fn series_match(query: &str, key: &str) -> f32 {
    let (q, s) = (tokens(query), tokens(key));
    if q.is_empty() || s.is_empty() {
        return 0.0;
    }
    let sub = if s.iter().all(|t| q.contains(t)) && (s.len() >= 2 || s[0].chars().count() >= 4) {
        0.8
    } else if q.iter().all(|t| s.contains(t)) && s.len() - q.len() <= 5 {
        0.76
    } else {
        0.0
    };
    score(query, key).max(sub)
}

pub const MATCH_MIN: f32 = 0.75;

/// Result-set sizes for one Telegram query: cheap first, wider only when needed.
pub const LIMIT_FIRST: usize = 50;
pub const LIMIT_WIDE: usize = 200;
pub const LIMIT_FULL: usize = 300;
const MAX_QUERIES: usize = 5;

/// Ordered Telegram search queries from the candidate titles, cheapest and broadest first:
/// 1. a short lead word per title ("akane"), 2. the full spaced title ("akane banashi"),
/// 3. the hashtag form used in caption posts ("#AkaneBanashi").
///
/// Hyphens and punctuation become spaces, so "Akane-banashi" and "Akane Banashi" are one title.
pub fn plan_queries(titles: &[String]) -> Vec<String> {
    let leads: Vec<Vec<String>> = titles
        .iter()
        .map(|t| {
            let lead = t.split([',', ':', '(', '!', '?']).next().unwrap_or("");
            let lead = lead.split(" - ").next().unwrap_or(lead).split(" – ").next().unwrap_or(lead);
            tokens(lead)
        })
        .filter(|s| !s.is_empty())
        .collect();
    let first = |s: &Vec<String>| if s.len() == 1 || s[0].chars().count() >= 4 { s[0].clone() } else { s.iter().take(2).cloned().collect::<Vec<_>>().join(" ") };
    let hashtag = |s: &Vec<String>| format!("#{}", s.iter().map(|w| w.chars().next().map(|c| c.to_uppercase().collect::<String>() + &w[c.len_utf8()..]).unwrap_or_default()).collect::<String>());
    // "Oyasumi Punpun" is filed as "Buenas noches Punpun": the lead word finds nothing, the closing name does.
    // Placed right after the best lead so the query cap never cuts it.
    let tails: Vec<String> = titles.iter().map(|t| tokens(t)).filter(|s| s.len() > 1).filter_map(|mut s| s.pop()).filter(|w| w.chars().count() >= 6).collect();
    let rounds = [
        leads.iter().take(1).map(first).collect::<Vec<_>>(),
        tails,
        leads.iter().map(first).collect(),
        leads.iter().filter(|s| s.len() > 1).map(|s| s.join(" ")).collect(),
        leads.iter().filter(|s| s.len() > 1).map(hashtag).collect(),
    ];
    let mut out: Vec<String> = Vec::new();
    for q in rounds.into_iter().flatten() {
        if !out.iter().any(|o| norm(o) == norm(&q)) {
            out.push(q);
        }
    }
    out.truncate(MAX_QUERIES);
    out
}

/// What to do after one query returned `has_match` series-matching hits out of a possibly truncated result.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Keep these hits.
    Done,
    /// Run the same query again with this larger limit.
    Widen(usize),
    /// Nothing usable: try the next query.
    Next,
}

/// Not "zero raw results" but "no series-matching document" decides to move on, and a truncated
/// result without a match is widened once before giving up. `full` (listing every volume) also widens
/// a truncated result that already matched.
pub fn next_step(limit: usize, truncated: bool, has_match: bool, full: bool) -> Step {
    match (has_match, truncated) {
        (true, true) if full && limit < LIMIT_FULL => Step::Widen(LIMIT_FULL),
        (true, _) => Step::Done,
        (false, true) if limit < LIMIT_WIDE => Step::Widen(LIMIT_WIDE),
        (false, _) => Step::Next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_file_names() {
        // (file name, key, volume, publisher)
        let table = [
            ("Shigurui - Tomo 13 (Eurocomiccs).cbz", "shigurui", Some(13), None),
            ("Subaru - Tomo 04 (Glenat) (Eurocomicss).cbz", "subaru", Some(4), Some("Glénat")),
            ("One Piece - Tomo 111.cbz", "one piece", Some(111), None),
            ("Salaryman Z 05 Panini Manga [Taiga & Eurocomicss].cbr", "salaryman z", Some(5), Some("Panini")),
            ("Vagabond 37 - Takehiko Inoue (Ivrea)(CRG).cbr", "vagabond", Some(37), Some("Ivrea")),
            ("Katsuhiro_Otomo_Akira_Edición_Original_05_Norma_2021_Eurocomicss.cbr", "katsuhiro otomo akira edicion original", Some(5), Some("Norma")),
            ("HAYATE 01.cbz", "hayate", Some(1), None),
            ("Hayate Vol.12 [Reducido].cbz", "hayate", Some(12), None),
        ];
        for (name, key, vol, publisher) in table {
            let p = parse(name);
            assert_eq!((p.key.as_str(), p.volume, p.publisher), (key, vol, publisher), "{name}");
        }
        assert!(parse("Hayate Vol.12 [Reducido].cbz").reduced && !parse("HAYATE 01.cbz").reduced);
    }

    #[test]
    fn parses_caption_hashtags() {
        let p = parse_caption("#Hayate mayordomo de combate 1 #Primicia #KenjiroHata").unwrap();
        assert_eq!((p.key.as_str(), p.volume), ("hayate mayordomo de combate", Some(1)));
        assert!(parse_caption("   ").is_none());
    }

    #[test]
    fn fuzzy_series_match() {
        assert!(series_match("Hayate, mayordomo de combate", "hayate") >= MATCH_MIN);
        assert!(series_match("Hayate no Gotoku!", "hayate") >= MATCH_MIN);
        assert!(series_match("Akira", "katsuhiro otomo akira edicion original") >= MATCH_MIN);
        assert!(series_match("One Piece", "one piece") > 0.99);
        assert!(series_match("Berserk", "vagabond") < MATCH_MIN);
        assert!(series_match("One Piece", "one") < MATCH_MIN); // single short token must not match
        assert!(series_match("Naruto", "boruto naruto next generations") < series_match("Naruto", "naruto"));
    }

    #[test]
    fn short_queries() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Spanish title, romaji and English title of Hayate all start with the same broad query
        assert_eq!(plan_queries(&t(&["Hayate, mayordomo de combate", "Hayate no Gotoku!", "Hayate the Combat Butler"]))[0], "hayate");
        // hyphen == space: lead word, spaced title, hashtag form
        assert_eq!(plan_queries(&t(&["Akane-banashi"])), ["akane", "banashi", "akane banashi", "#AkaneBanashi"]);
        assert_eq!(plan_queries(&t(&["Akane Banashi"])), plan_queries(&t(&["Akane-banashi"])));
        assert_eq!(plan_queries(&t(&["One Piece", "Berserk"])), ["one piece", "berserk", "#OnePiece"]);
        assert!(plan_queries(&t(&["あかね噺", "!!"])).is_empty() || plan_queries(&t(&["!!"])).is_empty());
        assert!(plan_queries(&t(&["a b c d e f g h i j", "k l m n o p q"])).len() <= 5);
    }

    #[test]
    fn hyphenated_title_matches_spaced_file_series() {
        assert!(series_match("Akane-banashi", "akane banashi") > 0.99);
        assert!(series_match("Akane-banashi", "akanebanashi") >= MATCH_MIN); // joined spelling
        assert!(series_match("Akane-banashi", "inspectora akane tsunemori psycho pass") < MATCH_MIN);
        assert!(series_match("Akane-banashi", "cells at work akane shimizu") < MATCH_MIN);
    }

    #[test]
    fn adaptive_fallback_steps() {
        // match found in a complete result: done
        assert_eq!(next_step(LIMIT_FIRST, false, true, false), Step::Done);
        // raw results but none matches the series (e.g. only "Psycho-Pass Akane"): move on, not stop
        assert_eq!(next_step(LIMIT_FIRST, false, false, false), Step::Next);
        // truncated without a match: widen once, then move on
        assert_eq!(next_step(LIMIT_FIRST, true, false, false), Step::Widen(LIMIT_WIDE));
        assert_eq!(next_step(LIMIT_WIDE, true, false, false), Step::Next);
        // listing all volumes widens a truncated matching result; plain search keeps it fast
        assert_eq!(next_step(LIMIT_FIRST, true, true, true), Step::Widen(LIMIT_FULL));
        assert_eq!(next_step(LIMIT_FIRST, true, true, false), Step::Done);
        assert_eq!(next_step(LIMIT_FULL, true, true, true), Step::Done);
    }

    #[test]
    fn comic_file_detection() {
        assert!(is_comic_file("x.CBR", None) && is_comic_file("x.bin", Some("application/x-rar-compressed")));
        assert!(!is_comic_file("cover.jpg", Some("image/jpeg")));
    }

    #[test]
    fn localised_titles_find_closing_name() {
        let q = plan_queries(&["Good Night Punpun".to_string(), "Oyasumi Punpun".to_string(), "Goodnight Punpun".to_string(), "Ijiranaide, Nagatoro-san".to_string(), "Don't Toy with Me, Miss Nagatoro".to_string()]);
        assert!(q.contains(&"punpun".to_string()) && q.contains(&"nagatoro".to_string()), "{q:?}");
        assert!(series_match("Oyasumi Punpun", "buenas noches punpun") >= MATCH_MIN);
        assert!(series_match("Ijiranaide, Nagatoro-san", "no me rayes nagatoro") >= MATCH_MIN);
    }

    #[test]
    fn dotted_names_share_one_series() {
        for n in ["Buenas.Noches,.Punpun.01", "Buenas.Noches,.Punpun.10.cbz"] {
            let p = parse(n);
            assert_eq!(p.key, "buenas noches punpun", "{n}");
        }
        assert_eq!((parse("Buenas.Noches,.Punpun.01").volume, parse("Buenas.Noches,.Punpun.10.cbz").volume), (Some(1), Some(10)));
    }
}
