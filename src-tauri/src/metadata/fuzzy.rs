//! Title normalisation and fuzzy matching.

/// Lowercase + strip common Latin accents. shortcut: no full Unicode NFKD, covers Spanish/Portuguese/French/German.
fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

/// "Pokémon: Amarillo!" -> "pokemon amarillo". Non-Latin letters (CJK...) are kept.
pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut gap = true;
    for c in s.chars().flat_map(|c| c.to_lowercase()).map(fold) {
        if c.is_alphanumeric() {
            out.push(c);
            gap = false;
        } else if !gap {
            out.push(' ');
            gap = true;
        }
    }
    out.trim_end().to_string()
}

/// "Berserk (Maximum) (Castellano)" -> "Berserk".
pub fn strip_trailing_parens(s: &str) -> &str {
    let mut s = s.trim();
    while s.ends_with(')') {
        match s.rfind('(') {
            Some(i) if i > 0 => s = s[..i].trim_end(),
            _ => break,
        }
    }
    s
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + (ca != cb) as usize).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

pub fn ratio(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let m = a.len().max(b.len());
    if m == 0 {
        return 0.0;
    }
    1.0 - levenshtein(&a, &b) as f32 / m as f32
}

/// Similarity 0..1 between a query title and a candidate title (trailing "(...)" tags ignored).
/// A candidate that is the query plus at most one extra word ("Berserk" -> "Berserk Deluxe") gets a floor.
pub fn score(query: &str, candidate: &str) -> f32 {
    let (q, n) = (norm(query), norm(strip_trailing_parens(candidate)));
    if q.is_empty() || n.is_empty() {
        return 0.0;
    }
    let r = ratio(&q, &n);
    let extra = n.split(' ').count() as i32 - q.split(' ').count() as i32;
    if q.chars().count() >= 4 && r < 0.9 && extra <= 1 && (n == q || n.starts_with(&format!("{q} ")) || n.ends_with(&format!(" {q}"))) {
        return r.max(0.78);
    }
    // Localised titles ("Buenas Noches, Punpun" vs "Oyasumi Punpun"): a long closing name shared with the query.
    // shortcut: last token only, upgrade if a series puts its name first.
    if n.rsplit(' ').next().is_some_and(|last| last.chars().count() >= 6 && q.split(' ').any(|t| t == last)) {
        return r.max(0.78);
    }
    r
}

pub const MATCH_THRESHOLD: f32 = 0.75;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises() {
        assert_eq!(norm("Pokémon: Amarillo!  Ñandú"), "pokemon amarillo nandu");
        assert_eq!(strip_trailing_parens("Berserk (Maximum) (Castellano)"), "Berserk");
        assert_eq!(strip_trailing_parens("(Solo)"), "(Solo)");
    }

    #[test]
    fn threshold_rejects_lookalikes() {
        for bad in ["Berserk: Guía Oficial", "Naruto"] {
            assert!(score("Berserk", bad) < MATCH_THRESHOLD, "{bad}");
        }
        assert!(score("Berserk", "Berserker (Otro)") < score("Berserk", "Berserk (Panini)"));
        assert!(score("Berserk", "Berserk (Panini)") >= MATCH_THRESHOLD);
        assert!(score("NARUTO", "Naruto") >= MATCH_THRESHOLD); // accents and case ignored
        assert!((score("Berserk", "Berserk (X)") - 1.0).abs() < 1e-6);
    }

    #[test]
    fn localised_titles_share_closing_name() {
        assert!(score("Oyasumi Punpun", "Buenas Noches, Punpun") >= MATCH_THRESHOLD);
        assert!(score("Ijiranaide, Nagatoro-san", "No me rayes, Nagatoro") >= MATCH_THRESHOLD);
        assert!(score("Berserk", "Berserk: Guía Oficial") < MATCH_THRESHOLD);
    }
}
