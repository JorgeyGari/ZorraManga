//! ComicInfo.xml generation (Anansi schema as read by Kavita, Komga, KOReader, Calibre...).

pub struct Info<'a> {
    pub series: &'a str,
    pub localized_series: Option<&'a str>,
    pub alternate_series: Option<&'a str>,
    pub number: &'a str,
    pub volume: Option<&'a str>,
    pub title: Option<&'a str>,
    pub summary: &'a str,
    pub writers: &'a [String],
    pub pencillers: &'a [String],
    pub publisher: Option<&'a str>,
    pub genres: &'a [String],
    pub tags: &'a [String],
    pub lang: &'a str,
    /// `YYYY-MM-DD` (month/day optional parts may be missing); `year` is the fallback.
    pub date: Option<&'a str>,
    pub year: Option<u32>,
    pub web: &'a [String],
    pub rtl: bool,
    pub age_rating: Option<&'a str>,
    pub count: Option<u32>,
    /// 0-5 per the ComicInfo schema.
    pub community_rating: Option<f32>,
    pub gtin: Option<&'a str>,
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
    let mut ymd = i.date.unwrap_or("").split('-').map(|p| p.parse::<u32>().ok());
    let (y, mo, d) = (ymd.next().flatten().or(i.year), ymd.next().flatten(), ymd.next().flatten());
    tag("Series", i.series);
    tag("LocalizedSeries", i.localized_series.unwrap_or(""));
    tag("AlternateSeries", i.alternate_series.unwrap_or(""));
    tag("Number", i.number);
    tag("Volume", i.volume.unwrap_or(""));
    tag("Title", i.title.unwrap_or(""));
    tag("Summary", i.summary);
    tag("Writer", &i.writers.join(", "));
    tag("Penciller", &i.pencillers.join(", "));
    tag("Publisher", i.publisher.unwrap_or(""));
    tag("Genre", &i.genres.join(", "));
    tag("Tags", &i.tags.join(", "));
    tag("LanguageISO", i.lang);
    tag("Year", &y.map(|v| v.to_string()).unwrap_or_default());
    tag("Month", &mo.filter(|m| (1..=12).contains(m)).map(|v| v.to_string()).unwrap_or_default());
    tag("Day", &d.filter(|d| (1..=31).contains(d)).map(|v| v.to_string()).unwrap_or_default());
    tag("Web", &i.web.join(" "));
    tag("AgeRating", i.age_rating.unwrap_or(""));
    tag("Count", &i.count.map(|v| v.to_string()).unwrap_or_default());
    tag("CommunityRating", &i.community_rating.map(|r| format!("{:.2}", r.clamp(0.0, 5.0))).unwrap_or_default());
    tag("GTIN", i.gtin.unwrap_or(""));
    tag("PageCount", &i.page_count.to_string());
    tag("Manga", if i.rtl { "YesAndRightToLeft" } else { "Yes" });
    s.push_str("</ComicInfo>\n");
    s
}

/// Insert `<Pages>` bookmarks (0-based first page, label) before the closing tag; readers show them as a ToC.
pub fn with_bookmarks(mut xml: String, marks: &[(u32, String)]) -> String {
    if let (false, Some(at)) = (marks.is_empty(), xml.rfind("</ComicInfo>")) {
        let pages: String = marks.iter().map(|(i, t)| format!("    <Page Image=\"{i}\" Bookmark=\"{}\" />\n", esc(t))).collect();
        xml.insert_str(at, &format!("  <Pages>\n{pages}  </Pages>\n"));
    }
    xml
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_before_closing_tag() {
        let x = with_bookmarks("<ComicInfo>\n</ComicInfo>\n".into(), &[(0, "Ch 1".into()), (12, "A & B".into())]);
        assert!(x.contains("<Page Image=\"0\" Bookmark=\"Ch 1\" />") && x.contains("Image=\"12\" Bookmark=\"A &amp; B\""));
        assert!(x.trim_end().ends_with("</Pages>\n</ComicInfo>"));
    }

    fn base<'a>() -> Info<'a> {
        Info { series: "S", localized_series: None, alternate_series: None, number: "1", volume: None, title: None, summary: "", writers: &[], pencillers: &[], publisher: None, genres: &[], tags: &[], lang: "en", date: None, year: None, web: &[], rtl: false, age_rating: None, count: None, community_rating: None, gtin: None, page_count: 1 }
    }

    #[test]
    fn full_document() {
        let g = vec!["Action".to_string(), "Dark Fantasy".to_string()];
        let w = vec!["Kentaro Miura".to_string()];
        let p = vec!["Kentaro Miura".to_string(), "Studio Gaga".to_string()];
        let t = vec!["Gore".to_string()];
        let web = vec!["https://anilist.co/manga/30002".to_string(), "https://myanimelist.net/manga/2".to_string()];
        let x = xml(&Info {
            series: "Tom & Jerry <1>", localized_series: Some("Tom y Jerry"), alternate_series: Some("ベルセルク"),
            number: "12.5", volume: Some("3"), title: Some("It's \"a\" title"), summary: "Line1\nLine2\u{1}",
            writers: &w, pencillers: &p, publisher: Some("Panini Manga"), genres: &g, tags: &t, lang: "es",
            date: Some("1989-08-25"), year: Some(2000), web: &web, rtl: true, age_rating: Some("Mature 17+"),
            count: Some(377), community_rating: Some(4.65), gtin: Some("9788491670001"), page_count: 20,
        });
        assert!(x.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
        for want in [
            "<Series>Tom &amp; Jerry &lt;1&gt;</Series>",
            "<LocalizedSeries>Tom y Jerry</LocalizedSeries>",
            "<AlternateSeries>ベルセルク</AlternateSeries>",
            "<Number>12.5</Number>",
            "<Volume>3</Volume>",
            "<Title>It&apos;s &quot;a&quot; title</Title>",
            "<Summary>Line1\nLine2</Summary>",
            "<Writer>Kentaro Miura</Writer>",
            "<Penciller>Kentaro Miura, Studio Gaga</Penciller>",
            "<Publisher>Panini Manga</Publisher>",
            "<Genre>Action, Dark Fantasy</Genre>",
            "<Tags>Gore</Tags>",
            "<LanguageISO>es</LanguageISO>",
            "<Year>1989</Year>",
            "<Month>8</Month>",
            "<Day>25</Day>",
            "<Web>https://anilist.co/manga/30002 https://myanimelist.net/manga/2</Web>",
            "<AgeRating>Mature 17+</AgeRating>",
            "<Count>377</Count>",
            "<CommunityRating>4.65</CommunityRating>",
            "<GTIN>9788491670001</GTIN>",
            "<PageCount>20</PageCount>",
            "<Manga>YesAndRightToLeft</Manga>",
        ] {
            assert!(x.contains(want), "missing {want} in {x}");
        }
    }

    #[test]
    fn omits_empty_and_falls_back_to_year() {
        let x = xml(&Info { year: Some(2001), date: Some("garbage"), ..base() });
        for no in ["<Volume>", "<Title>", "<Genre>", "<Summary>", "<Writer>", "<Month>", "<GTIN>", "<Web>", "<LocalizedSeries>"] {
            assert!(!x.contains(no), "{no} present");
        }
        assert!(x.contains("<Year>2001</Year>") && x.contains("<Manga>Yes</Manga>"));
    }
}
