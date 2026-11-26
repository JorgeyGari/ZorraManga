//! ComicInfo.xml generation (Anansi schema as read by Kavita, Komga, KOReader, Calibre...).

pub struct Info<'a> {
    pub series: &'a str,
    pub number: &'a str,
    pub volume: Option<&'a str>,
    pub title: Option<&'a str>,
    pub summary: &'a str,
    pub genres: &'a [String],
    pub lang: &'a str,
    pub rtl: bool,
    pub year: Option<u32>,
    pub page_count: u32,
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\t') => {} // illegal in XML 1.0
            c => o.push(c),
        }
    }
    o
}

pub fn xml(i: &Info) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ComicInfo xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\n");
    let mut tag = |name: &str, v: &str| {
        if !v.trim().is_empty() {
            s.push_str(&format!("  <{name}>{}</{name}>\n", esc(v.trim())));
        }
    };
    tag("Series", i.series);
    tag("Number", i.number);
    tag("Volume", i.volume.unwrap_or(""));
    tag("Title", i.title.unwrap_or(""));
    tag("Summary", i.summary);
    if let Some(y) = i.year {
        tag("Year", &y.to_string());
    }
    tag("Genre", &i.genres.join(", "));
    tag("LanguageISO", i.lang);
    tag("PageCount", &i.page_count.to_string());
    tag("Manga", if i.rtl { "YesAndRightToLeft" } else { "Yes" });
    s.push_str("</ComicInfo>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_document() {
        let g = vec!["Action".to_string(), "Dark Fantasy".to_string()];
        let x = xml(&Info { series: "Tom & Jerry <1>", number: "12.5", volume: Some("3"), title: Some("It's \"a\" title"), summary: "Line1\nLine2\u{1}", genres: &g, lang: "es", rtl: true, year: Some(1989), page_count: 20 });
        assert!(x.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
        for want in [
            "<Series>Tom &amp; Jerry &lt;1&gt;</Series>",
            "<Number>12.5</Number>",
            "<Volume>3</Volume>",
            "<Title>It&apos;s &quot;a&quot; title</Title>",
            "<Summary>Line1\nLine2</Summary>",
            "<Year>1989</Year>",
            "<Genre>Action, Dark Fantasy</Genre>",
            "<LanguageISO>es</LanguageISO>",
            "<PageCount>20</PageCount>",
            "<Manga>YesAndRightToLeft</Manga>",
        ] {
            assert!(x.contains(want), "missing {want} in {x}");
        }
    }

    #[test]
    fn omits_empty_and_ltr() {
        let x = xml(&Info { series: "S", number: "1", volume: None, title: None, summary: "", genres: &[], lang: "en", rtl: false, year: None, page_count: 1 });
        assert!(!x.contains("<Volume>") && !x.contains("<Title>") && !x.contains("<Genre>") && !x.contains("<Summary>"));
        assert!(x.contains("<Manga>Yes</Manga>"));
    }
}
