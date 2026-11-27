use super::html::{abs, chapter_label, keep_relevant, parse, sel, text};
use super::Source;
use crate::http;
use crate::model::{Chapter, Res, SourceMatch};
use async_trait::async_trait;

const BASE: &str = "https://mangakatana.com";

pub struct MangaKatana {
    c: reqwest::Client,
}

impl MangaKatana {
    pub fn new(c: reqwest::Client) -> Self {
        Self { c }
    }
}

fn parse_search(html: &str) -> Vec<SourceMatch> {
    let doc = parse(html);
    let mk = |href: &str, title: String| SourceMatch { source: "mangakatana".into(), source_id: abs(BASE, href), title, lang: "en".into(), chapter_count: None, url: Some(abs(BASE, href)) };
    let v: Vec<_> = doc
        .select(&sel("#book_list h3.title a"))
        .filter_map(|a| Some(mk(a.value().attr("href")?, text(a))))
        .collect();
    if !v.is_empty() {
        return v;
    }
    // A single hit redirects straight to the series page.
    let url = doc.select(&sel("meta[property='og:url']")).next().and_then(|m| m.value().attr("content"));
    let title = doc.select(&sel("h1.heading")).next().map(text);
    url.zip(title).filter(|(u, _)| u.contains("/manga/")).map(|(u, t)| mk(u, t)).into_iter().collect()
}

fn parse_chapters(html: &str) -> Vec<Chapter> {
    parse(html)
        .select(&sel("tbody div.chapter a"))
        .filter_map(|a| {
            let (number, title) = chapter_label(&text(a));
            Some(Chapter { id: a.value().attr("href")?.into(), number, volume: None, title, pages: None })
        })
        .collect()
}

/// Pages sit in JS arrays (`var thzq=['https://...',...]`, name changes); the longest array is the full list.
fn parse_pages(html: &str) -> Vec<String> {
    html.split("=[")
        .skip(1)
        .filter_map(|seg| seg.split(']').next())
        .map(|arr| arr.split('\'').filter(|s| s.starts_with("http")).map(String::from).collect::<Vec<_>>())
        .max_by_key(Vec::len)
        .unwrap_or_default()
}

#[async_trait]
impl Source for MangaKatana {
    fn id(&self) -> &'static str {
        "mangakatana"
    }

    async fn search(&self, titles: &[String], _lang: &str) -> Res<Vec<SourceMatch>> {
        let title = titles.first().map(String::as_str).unwrap_or_default();
        let url = reqwest::Url::parse_with_params(&format!("{BASE}/"), [("search", title), ("search_by", "book_name")]).map_err(|e| e.to_string())?;
        Ok(keep_relevant(titles, parse_search(&http::get_text(&self.c, url.as_str(), "MangaKatana search").await?)))
    }

    async fn chapters(&self, series_url: &str, _lang: &str) -> Res<Vec<Chapter>> {
        Ok(parse_chapters(&http::get_text(&self.c, series_url, "MangaKatana chapter list").await?))
    }

    async fn pages(&self, chapter_url: &str) -> Res<Vec<String>> {
        let v = parse_pages(&http::get_text(&self.c, chapter_url, "MangaKatana pages").await?);
        if v.is_empty() { Err("MangaKatana pages: no images found (site changed or chapter removed)".into()) } else { Ok(v) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures() {
        let s = parse_search(r#"<div id="book_list"><div class="item"><h3 class="title"><a href="https://mangakatana.com/manga/berserk.1087">Berserk</a><span> - Update chapter 386</span></h3></div></div>"#);
        assert_eq!((s[0].source_id.as_str(), s[0].title.as_str()), ("https://mangakatana.com/manga/berserk.1087", "Berserk"));
        let one = parse_search(r#"<meta property="og:url" content="https://mangakatana.com/manga/x.1"><h1 class="heading">X</h1>"#);
        assert_eq!(one[0].title, "X");
        let c = parse_chapters(r#"<div class="chapter">head</div><table><tbody><tr><td><div class="chapter"><a href="https://m/c2">Chapter 2: Two</a></div></td></tr></tbody></table>"#);
        assert_eq!((c[0].number.as_str(), c[0].title.as_deref()), ("2", Some("Two")));
        assert_eq!(parse_pages("var a=['https://i/0.jpg',]\nvar b=['https://i/0.jpg','https://i/1.jpg','x',]"), ["https://i/0.jpg", "https://i/1.jpg"]);
    }
}
