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
    r
}

pub const MATCH_THRESHOLD: f32 = 0.75;

/// Best `(score, id)` per index entry across all query titles, keeping entries above the threshold
/// and within 0.03 of the best, best first. Empty when nothing is confident enough.
pub fn rank<'a>(queries: &[String], index: &'a [(u32, String)]) -> Vec<(f32, &'a (u32, String))> {
    let mut v: Vec<_> = index
        .iter()
        .filter_map(|e| {
            let s = queries.iter().map(|q| score(q, &e.1)).fold(0.0f32, f32::max);
            (s >= MATCH_THRESHOLD).then_some((s, e))
        })
        .collect();
    // ties: Castellano/untagged editions first, then lowest id
    let pref = |t: &str| !t.to_lowercase().contains("(catal") && !t.to_lowercase().contains("(euskera") && !t.to_lowercase().contains("(galego");
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then(pref(&b.1 .1).cmp(&pref(&a.1 .1))).then(a.1 .0.cmp(&b.1 .0)));
    if let Some(top) = v.first().map(|x| x.0) {
        v.retain(|x| x.0 >= top - 0.03);
    }
    v
}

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
        let idx: Vec<(u32, String)> = vec![
            (1, "Berserk (Panini)".into()),
            (2, "Berserk: Guía Oficial".into()),
            (3, "Berserker (Otro)".into()),
            (4, "Naruto".into()),
        ];
        let q = vec!["Berserk".to_string()];
        let ids: Vec<u32> = rank(&q, &idx).iter().map(|x| x.1 .0).collect();
        assert_eq!(ids, [1]);
        assert!(rank(&["One Piece".to_string()], &idx).is_empty());
        // any of several titles may match; accents and case ignored
        let q2 = vec!["Nope".to_string(), "NARUTO".to_string()];
        assert_eq!(rank(&q2, &idx)[0].1 .0, 4);
        assert!((score("Berserk", "Berserk (X)") - 1.0).abs() < 1e-6);
    }
}
