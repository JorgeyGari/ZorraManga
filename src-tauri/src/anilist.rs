use crate::http;
use crate::model::{Manga, Res, SearchPage};
use serde_json::{json, Value};

const URL: &str = "https://graphql.anilist.co";
const QUERY: &str = "query($s:String,$p:Int){Page(page:$p,perPage:20){pageInfo{hasNextPage} \
media(search:$s,type:MANGA,sort:SEARCH_MATCH){id title{romaji english native} \
coverImage{extraLarge large} bannerImage startDate{year} status chapters volumes \
description(asHtml:false) genres averageScore}}}";

pub async fn search(c: &reqwest::Client, query: &str, page: u32) -> Res<SearchPage> {
    let body = json!({"query": QUERY, "variables": {"s": query, "p": page.max(1)}});
    let v = http::post_json(c, URL, &body, "AniList search").await?;
    parse(&v)
}

const DETAILS: &str = "query($id:Int){Media(id:$id,type:MANGA){id idMal siteUrl title{romaji english native} \
synonyms isAdult countryOfOrigin startDate{year month day} tags{name rank isMediaSpoiler} \
staff(perPage:10){edges{role node{name{full}}}}}}";

/// Extra fields for metadata (synonyms, staff, tags, MAL id); see `metadata::parse_anilist_details`.
pub async fn details(c: &reqwest::Client, id: u64) -> Res<Value> {
    let v = http::post_json(c, URL, &json!({"query": DETAILS, "variables": {"id": id}}), "AniList details").await?;
    match v["errors"][0]["message"].as_str() {
        Some(m) => Err(format!("AniList error: {m}")),
        None => Ok(v),
    }
}

pub fn parse(v: &Value) -> Res<SearchPage> {
    if let Some(msg) = v["errors"][0]["message"].as_str() {
        return Err(format!("AniList error: {msg}"));
    }
    let page = &v["data"]["Page"];
    let media = page["media"].as_array().ok_or("AniList: unexpected response shape")?;
    let items = media
        .iter()
        .filter_map(|m| {
            let t = &m["title"];
            let title = t["english"].as_str().or(t["romaji"].as_str()).or(t["native"].as_str())?;
            Some(Manga {
                id: m["id"].as_u64()?,
                title: title.to_string(),
                title_native: t["native"].as_str().map(String::from),
                cover_url: m["coverImage"]["extraLarge"]
                    .as_str()
                    .or(m["coverImage"]["large"].as_str())
                    .unwrap_or_default()
                    .to_string(),
                banner_url: m["bannerImage"].as_str().map(String::from),
                year: m["startDate"]["year"].as_u64().map(|y| y as u32),
                status: m["status"].as_str().unwrap_or("UNKNOWN").to_string(),
                chapters: m["chapters"].as_u64().map(|n| n as u32),
                volumes: m["volumes"].as_u64().map(|n| n as u32),
                description: strip_html(m["description"].as_str().unwrap_or_default()),
                genres: m["genres"]
                    .as_array()
                    .map(|g| g.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                    .unwrap_or_default(),
                score: m["averageScore"].as_f64().map(|s| s as f32),
            })
        })
        .collect();
    Ok(SearchPage { items, has_next: page["pageInfo"]["hasNextPage"].as_bool().unwrap_or(false) })
}

/// AniList descriptions carry `<br>`, `<i>` etc. even with asHtml:false.
fn strip_html(s: &str) -> String {
    let (mut out, mut in_tag) = (String::new(), false);
    let mut tag = String::new();
    for ch in s.chars() {
        match (ch, in_tag) {
            ('<', _) => {
                in_tag = true;
                tag.clear();
            }
            ('>', true) => {
                in_tag = false;
                if tag.trim_start_matches('/').to_ascii_lowercase().starts_with("br") {
                    out.push('\n');
                }
            }
            (c, true) => tag.push(c),
            (c, false) => out.push(c),
        }
    }
    out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#039;", "'").replace("&lt;", "<").replace("&gt;", ">").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture() {
        let v: Value = serde_json::from_str(r#"{"data":{"Page":{"pageInfo":{"hasNextPage":true},"media":[
          {"id":30002,"title":{"romaji":"Berserk","english":null,"native":"ベルセルク"},
           "coverImage":{"extraLarge":"https://x/c.jpg","large":"https://x/s.jpg"},"bannerImage":null,
           "startDate":{"year":1989},"status":"RELEASING","chapters":null,"volumes":41,
           "description":"Guts.<br><br>A <i>feared</i> warrior &amp; more.","genres":["Action"],"averageScore":93},
          {"id":null,"title":{}}]}}}"#).unwrap();
        let p = parse(&v).unwrap();
        assert!(p.has_next);
        assert_eq!(p.items.len(), 1);
        let m = &p.items[0];
        assert_eq!((m.id, m.title.as_str(), m.year, m.volumes, m.chapters), (30002, "Berserk", Some(1989), Some(41), None));
        assert_eq!(m.description, "Guts.\n\nA feared warrior & more.");
        assert_eq!(m.score, Some(93.0));
    }

    #[test]
    fn surfaces_api_error() {
        let v: Value = serde_json::from_str(r#"{"errors":[{"message":"Too Many Requests."}]}"#).unwrap();
        assert!(parse(&v).unwrap_err().contains("Too Many Requests"));
    }
}
