use crate::http;
use crate::model::{Manga, Res, SearchPage};
use serde_json::{json, Value};

const URL: &str = "https://graphql.anilist.co";
const QUERY: &str = "query($s:String,$p:Int){Page(page:$p,perPage:20){pageInfo{hasNextPage} \
media(search:$s,type:MANGA,sort:SEARCH_MATCH ADULT){id title{romaji english native} \
coverImage{extraLarge large} bannerImage startDate{year} status chapters volumes \
description(asHtml:false) genres averageScore}}}";

/// `adult` false hides 18+ titles; `hide_ecchi` hides titles with the Ecchi genre.
pub async fn search(c: &reqwest::Client, query: &str, page: u32, adult: bool, hide_ecchi: bool) -> Res<SearchPage> {
    let filters = format!("{}{}", if adult { "" } else { ",isAdult:false" }, if hide_ecchi { ",genre_not_in:[\"Ecchi\"]" } else { "" });
    let q = QUERY.replace(" ADULT", &filters);
    let body = json!({"query": q, "variables": {"s": query, "p": page.max(1)}});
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

/// One AniList `Media` object -> `Manga` (the shape every list command returns).
fn media_to_manga(m: &Value) -> Option<Manga> {
    let t = &m["title"];
    let title = t["english"].as_str().or(t["romaji"].as_str()).or(t["native"].as_str())?;
    Some(Manga {
        id: m["id"].as_u64()?,
        title: title.to_string(),
        title_native: t["native"].as_str().map(String::from),
        cover_url: m["coverImage"]["extraLarge"].as_str().or(m["coverImage"]["large"].as_str()).unwrap_or_default().to_string(),
        banner_url: m["bannerImage"].as_str().map(String::from),
        year: m["startDate"]["year"].as_u64().map(|y| y as u32),
        status: m["status"].as_str().unwrap_or("UNKNOWN").to_string(),
        chapters: m["chapters"].as_u64().map(|n| n as u32),
        volumes: m["volumes"].as_u64().map(|n| n as u32),
        description: strip_html(m["description"].as_str().unwrap_or_default()),
        genres: m["genres"].as_array().map(|g| g.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
        score: m["averageScore"].as_f64().map(|s| s as f32),
    })
}

fn check_errors(v: &Value) -> Res<()> {
    match v["errors"][0]["message"].as_str() {
        Some(msg) => Err(format!("AniList error: {msg}")),
        None => Ok(()),
    }
}

pub fn parse(v: &Value) -> Res<SearchPage> {
    check_errors(v)?;
    let page = &v["data"]["Page"];
    let media = page["media"].as_array().ok_or("AniList: unexpected response shape")?;
    let items = media.iter().filter_map(media_to_manga).collect();
    Ok(SearchPage { items, has_next: page["pageInfo"]["hasNextPage"].as_bool().unwrap_or(false) })
}

const FIELDS: &str = "id title{romaji english native} coverImage{extraLarge large} bannerImage startDate{year} status chapters volumes description(asHtml:false) genres averageScore";

/// Top `n` manga for a `MediaSort` value (`TRENDING_DESC`, `UPDATED_AT_DESC`...): one request.
pub async fn listing(c: &reqwest::Client, sort: &str, n: u32) -> Res<Vec<Manga>> {
    let q = format!("query($n:Int){{Page(page:1,perPage:$n){{media(type:MANGA,sort:{sort},isAdult:false){{{FIELDS}}}}}}}");
    let v = http::post_json(c, URL, &json!({"query": q, "variables": {"n": n}}), "AniList listing").await?;
    Ok(parse(&v)?.items)
}

/// Top-trending manga for each genre, one aliased GraphQL request.
pub async fn genre_listings(c: &reqwest::Client, genres: &[String], n: u32) -> Res<Vec<Vec<Manga>>> {
    let body: String = (0..genres.len()).map(|i| format!("g{i}:Page(page:1,perPage:$n){{media(type:MANGA,sort:POPULARITY_DESC,genre:{},isAdult:false){{{FIELDS}}}}} ", json!(genres[i]))).collect();
    let q = format!("query($n:Int){{{body}}}");
    let v = http::post_json(c, URL, &json!({"query": q, "variables": {"n": n}}), "AniList genres").await?;
    check_errors(&v)?;
    Ok((0..genres.len()).map(|i| v["data"][format!("g{i}")]["media"].as_array().map(|a| a.iter().filter_map(media_to_manga).collect()).unwrap_or_default()).collect())
}

/// Best AniList match for each name, all in one aliased GraphQL request (`None` when nothing was found).
pub async fn match_titles(c: &reqwest::Client, names: &[String]) -> Res<Vec<Option<Manga>>> {
    let decl: String = (0..names.len()).map(|i| format!("$s{i}:String,")).collect();
    let body: String = (0..names.len()).map(|i| format!("m{i}:Page(perPage:1){{media(search:$s{i},type:MANGA,sort:SEARCH_MATCH){{{FIELDS}}}}} ")).collect();
    let vars: serde_json::Map<String, Value> = names.iter().enumerate().map(|(i, n)| (format!("s{i}"), json!(n))).collect();
    let q = format!("query({}){{{}}}", decl.trim_end_matches(','), body);
    let v = http::post_json(c, URL, &json!({"query": q, "variables": vars}), "AniList title match").await?;
    parse_matches(&v, names.len())
}

pub fn parse_matches(v: &Value, n: usize) -> Res<Vec<Option<Manga>>> {
    check_errors(v)?;
    Ok((0..n).map(|i| media_to_manga(&v["data"][format!("m{i}")]["media"][0])).collect())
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

    #[test]
    fn parses_trending_fixture() {
        let v: Value = serde_json::from_str(r#"{"data":{"Page":{"media":[
          {"id":1,"title":{"romaji":"One Piece","english":null,"native":"ONE PIECE"},"coverImage":{"large":"https://x/1.jpg"},
           "startDate":{"year":1997},"status":"RELEASING","chapters":null,"volumes":null,"description":null,"genres":["Adventure"],"averageScore":88},
          {"id":2,"title":{"romaji":"Berserk","english":"Berserk","native":null},"coverImage":{"extraLarge":"https://x/2.jpg"},
           "startDate":{"year":null},"status":"RELEASING","genres":[],"averageScore":null}]}}}"#).unwrap();
        let items = parse(&v).unwrap().items;
        assert_eq!(items.iter().map(|m| m.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!((items[0].cover_url.as_str(), items[0].year, items[0].description.as_str()), ("https://x/1.jpg", Some(1997), ""));
        assert_eq!((items[1].title.as_str(), items[1].year, items[1].score), ("Berserk", None, None));
    }

    #[test]
    fn parses_aliased_title_matches() {
        let v: Value = serde_json::from_str(r#"{"data":{"m0":{"media":[{"id":30696,"title":{"romaji":"Hayate no Gotoku!","english":"Hayate The Combat Butler","native":null}}]},"m1":{"media":[]}}}"#).unwrap();
        let r = parse_matches(&v, 2).unwrap();
        assert_eq!(r[0].as_ref().map(|m| m.id), Some(30696));
        assert!(r[1].is_none());
        assert!(parse_matches(&serde_json::json!({"errors":[{"message":"x"}]}), 1).is_err());
    }
}
