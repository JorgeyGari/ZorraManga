use super::html::{abs, attr, chapter_label, keep_relevant, parse, sel, text};
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;
use base64::Engine;
use serde_json::Value;

const BASE: &str = "https://manga-oni.com";

/// MangaOni (Spanish): manga, manhwa and manhua (novels are skipped).
pub struct MangaOni {
    c: reqwest::Client,
}

impl MangaOni {
    pub fn new(c: reqwest::Client) -> Self {
        Self { c }
    }
}

fn parse_search(html: &str) -> Vec<SourceMatch> {
    let doc = parse(html);
    let img = sel("img");
    doc.select(&sel("a[itemprop='url']"))
        .filter_map(|a| {
            let href = a.value().attr("href")?;
            let kind = ["/manga/", "/manhwa/", "/manhua/"].iter().any(|k| href.contains(k));
            let title = a.select(&img).next().and_then(|i| attr(i, &["alt"]))?;
            kind.then(|| SourceMatch { source: "mangaoni".into(), source_id: abs(BASE, href), title: title.into(), lang: "es".into(), chapter_count: None, url: Some(abs(BASE, href)) })
        })
        .collect()
}

fn parse_chapters(html: &str) -> Vec<Chapter> {
    let doc = parse(html);
    let (num, name) = (sel("span[data-num]"), sel("h3"));
    doc.select(&sel("a[href*='/lector/']"))
        .filter_map(|a| {
            let (label_number, title) = chapter_label(&text(a.select(&name).next()?));
            let number = a.select(&num).next().and_then(|s| attr(s, &["data-num"])).map_or(label_number, String::from);
            Some(Chapter { id: abs(BASE, a.value().attr("href")?), number, volume: None, title, pages: None })
        })
        .collect()
}

/// The reader page holds `unicap = '<base64>'`: `<image base URL>||["A1.webp?up=...", ...]||`.
fn parse_pages(html: &str) -> Vec<String> {
    let Some(b64) = html.split("unicap = '").nth(1).and_then(|s| s.split('\'').next()) else { return Vec::new() };
    let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(b64) else { return Vec::new() };
    let raw = String::from_utf8_lossy(&raw);
    let mut parts = raw.split("||");
    let (Some(base), Some(files)) = (parts.next(), parts.next()) else { return Vec::new() };
    let Ok(Value::Array(files)) = serde_json::from_str::<Value>(files) else { return Vec::new() };
    files.iter().filter_map(|f| f.as_str().map(|f| format!("{base}{f}"))).collect()
}

#[async_trait]
impl Source for MangaOni {
    fn id(&self) -> &'static str {
        "mangaoni"
    }

    fn referer(&self) -> Option<&str> {
        Some(BASE)
    }

    async fn search(&self, titles: &[String], _lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let url = reqwest::Url::parse_with_params(&format!("{BASE}/buscar"), [("q", title)]).map_err(|e| e.to_string())?;
        Ok(keep_relevant(titles, parse_search(&http::get_text(&self.c, url.as_str(), "MangaOni search").await?)))
    }

    async fn chapters(&self, series_url: &str, _lang: &str) -> Res<Vec<Chapter>> {
        Ok(parse_chapters(&http::get_text(&self.c, series_url, "MangaOni chapter list").await?))
    }

    async fn pages(&self, chapter_url: &str) -> Res<Vec<String>> {
        let v = parse_pages(&http::get_text(&self.c, chapter_url, "MangaOni pages").await?);
        if v.is_empty() { Err("MangaOni pages: no images found (site changed or chapter removed)".into()) } else { Ok(v) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures() {
        let s = parse_search(r#"<a href="https://manga-oni.com/manga/berserk/" itemprop="url"><img src="c" alt="Berserk"></a>
            <a href="https://manga-oni.com/novela/x/" itemprop="url"><img alt="Novel"></a>"#);
        assert_eq!((s.len(), s[0].title.as_str()), (1, "Berserk"));
        let c = parse_chapters(r#"<a href="https://manga-oni.com/lector/berserk/783443/"><div><span data-num="381.1"></span><h3>Capítulo 381.1  — Una luna</h3></div></a>"#);
        assert_eq!((c[0].number.as_str(), c[0].title.as_deref()), ("381.1", Some("Una luna")));
                let b64 = base64::engine::general_purpose::STANDARD.encode(r#"https://h/p/||["A1.webp","A2.webp"]||"#);
        assert_eq!(parse_pages(&format!("var unicap = '{b64}';")), ["https://h/p/A1.webp", "https://h/p/A2.webp"]);
    }
}
