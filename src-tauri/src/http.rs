use crate::model::Res;
use std::time::Duration;

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("zorramanga/0.1")
        .timeout(Duration::from_secs(40))
        .build()
        .expect("reqwest client")
}

/// Send with up to 5 tries; honours `Retry-After` on 429 and retries 5xx and network errors.
pub async fn send(req: reqwest::RequestBuilder, what: &str) -> Res<reqwest::Response> {
    let mut last = String::new();
    for attempt in 0..5u64 {
        let r = req.try_clone().ok_or("request not cloneable")?;
        match r.send().await {
            Ok(resp) if resp.status().is_success() => return Ok(resp),
            Ok(resp) => {
                let st = resp.status();
                last = format!("{what}: HTTP {st}");
                if !(st.as_u16() == 429 || st.is_server_error()) {
                    break;
                }
                let wait = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(1 + attempt * 2)
                    .min(30);
                tokio::time::sleep(Duration::from_secs(wait)).await;
            }
            Err(e) => {
                last = format!("{what}: {e} (check the URL and your internet connection)");
                tokio::time::sleep(Duration::from_millis(500 * (attempt + 1))).await;
            }
        }
    }
    Err(last)
}

pub async fn get_json(c: &reqwest::Client, url: &str, query: &[(&str, String)], what: &str) -> Res<serde_json::Value> {
    let resp = send(c.get(url).query(query), what).await?;
    resp.json().await.map_err(|e| format!("{what}: invalid JSON ({e})"))
}

pub async fn post_json(c: &reqwest::Client, url: &str, body: &serde_json::Value, what: &str) -> Res<serde_json::Value> {
    let resp = send(c.post(url).json(body), what).await?;
    resp.json().await.map_err(|e| format!("{what}: invalid JSON ({e})"))
}

/// Scraped sites reject the default `zorramanga` agent more often than a browser one.
pub const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

pub async fn get_text(c: &reqwest::Client, url: &str, what: &str) -> Res<String> {
    let resp = send(c.get(url).header("User-Agent", BROWSER_UA), what).await?;
    resp.text().await.map_err(|e| format!("{what}: {e}"))
}

/// `referer`: image hosts of some sources answer 403 without the site as referer, and some of those
/// compare it exactly, so it is always sent with a trailing slash.
pub async fn get_bytes(c: &reqwest::Client, url: &str, referer: Option<&str>) -> Res<Vec<u8>> {
    let mut req = c.get(url);
    if let Some(r) = referer {
        req = req.header("User-Agent", BROWSER_UA).header("Referer", format!("{}/", r.trim_end_matches('/')));
    }
    let resp = send(req, "page download").await?;
    resp.bytes().await.map(|b| b.to_vec()).map_err(|e| format!("page download: {e}"))
}
