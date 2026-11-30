//! Eurocomics: Telegram chats of Spanish comic/manga volumes (one .cbz/.cbr per volume).
//! Every configured chat is searched concurrently with server-side `messages.search`;
//! files are streamed with resume and retries.
mod names;

use super::Source;
use crate::metadata::fuzzy::norm;
use crate::model::{Chapter, Res, SourceMatch};
use crate::telegram::{flood_secs, is_stale_chat, tg_err, ChatRef, Telegram};
use async_trait::async_trait;
use futures_util::future::join_all;
use futures_util::{stream, StreamExt};
use grammers_client::media::Media;
use grammers_client::session::types::PeerRef;
use grammers_client::{Client, InvocationError};
use names::{is_comic_file, next_step, parse, parse_caption, plan_queries, series_match, Parsed, Step, LIMIT_FIRST, MATCH_MIN};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

// grammers-client 0.12 caps a part at 512 KB (asserted in `chunk_size`).
const CHUNK: i32 = 512 * 1024;
const DOWNLOAD_WORKERS: usize = 8;
const CAPTION_FETCH_BUDGET: usize = 3;
const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const SEARCH_CACHE_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_ATTEMPTS: u32 = 3;
const RETRY_WAIT: u64 = 30;
const MAX_FLOOD_WAIT: u64 = 300;

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// Dialog id of the chat the file lives in, and its title (shown in the volume label).
    pub chat: i64,
    pub chat_title: String,
    pub msg_id: i32,
    pub name: String,
    pub size: u64,
    pub volume: Option<u32>,
    pub publisher: Option<&'static str>,
    pub reduced: bool,
    pub series: String,
    pub key: String,
    pub confidence: f32,
}

/// One entry per (volume, publisher), across chats: non-"Reducido" first, then the larger file.
pub fn dedupe(hits: &[Hit]) -> Vec<Hit> {
    let mut best: BTreeMap<(Option<u32>, Option<&str>), &Hit> = BTreeMap::new();
    for h in hits {
        let k = (h.volume, h.publisher);
        let better = best.get(&k).is_none_or(|b| (!h.reduced, h.size) > (!b.reduced, b.size));
        if better {
            best.insert(k, h);
        }
    }
    best.into_values().cloned().collect()
}

fn mb(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1_000_000))
}

/// Chapter id of a volume: `<chat id>:<message id>` (message ids are only unique per chat).
fn chapter_id(h: &Hit) -> String {
    format!("{}:{}", h.chat, h.msg_id)
}

fn parse_chapter_id(id: &str) -> Option<(Option<i64>, i32)> {
    match id.split_once(':') {
        Some((c, m)) => Some((Some(c.parse().ok()?), m.parse().ok()?)),
        None => Some((None, id.parse().ok()?)),
    }
}

/// One chapter per volume. Title = file name + publisher/size/chat so duplicates stay distinguishable;
/// `show_chat` adds the chat title (e.g. "Junior") when several chats are configured.
pub fn to_chapters(hits: &[Hit], show_chat: bool) -> Vec<Chapter> {
    dedupe(hits)
        .into_iter()
        .map(|h| {
            let vol = h.volume.unwrap_or(1).to_string();
            let tag = [h.publisher.map(String::from), Some(mb(h.size)), h.reduced.then(|| "reduced".to_string()), show_chat.then(|| h.chat_title.clone())];
            let tag: Vec<String> = tag.into_iter().flatten().collect();
            Chapter { id: chapter_id(&h), number: vol.clone(), volume: Some(vol), title: Some(format!("{} ({})", h.name, tag.join(", "))), pages: None }
        })
        .collect()
}

/// `HAYATE` -> `Hayate` (files often shout); mixed case is left alone.
fn prettify(s: &str) -> String {
    if s.chars().any(char::is_lowercase) {
        return s.to_string();
    }
    s.split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub struct Group {
    pub key: String,
    pub title: String,
    pub volumes: u32,
    pub confidence: f32,
    /// Chats holding this series, in first-seen order.
    pub chats: Vec<i64>,
}

/// Hits grouped by normalised series across all chats, best match first.
pub fn group(hits: &[Hit]) -> Vec<(Group, Vec<Hit>)> {
    let mut map: BTreeMap<&str, Vec<Hit>> = BTreeMap::new();
    for h in hits {
        map.entry(&h.key).or_default().push(h.clone());
    }
    let mut out: Vec<(Group, Vec<Hit>)> = map
        .into_iter()
        .map(|(key, hs)| {
            let volumes = dedupe(&hs).iter().filter_map(|h| h.volume).collect::<std::collections::BTreeSet<_>>().len().max(1) as u32;
            let mut chats: Vec<i64> = Vec::new();
            for h in &hs {
                if !chats.contains(&h.chat) {
                    chats.push(h.chat);
                }
            }
            let g = Group { key: key.to_string(), title: prettify(&hs[0].series), volumes, confidence: hs.iter().map(|h| h.confidence).fold(0.0, f32::max), chats };
            (g, hs)
        })
        .collect();
    out.sort_by(|a, b| b.0.confidence.total_cmp(&a.0.confidence).then(b.0.volumes.cmp(&a.0.volumes)));
    out
}

/// `<chat ids joined by ,>|<series key>`: routes `list_chapters` to every chat that holds the series.
fn source_id(chats: &[i64], key: &str) -> String {
    format!("{}|{}", chats.iter().map(i64::to_string).collect::<Vec<_>>().join(","), key)
}

fn parse_source_id(id: &str) -> (Vec<i64>, &str) {
    match id.split_once('|') {
        Some((c, k)) => (c.split(',').filter_map(|x| x.parse().ok()).collect(), k),
        None => (vec![], id),
    }
}

/// `<Series> - Vol 03.cbz`: Kobo shows the file name as the title, so the volume must be in it.
pub fn volume_file_name(series: &str, volume: &str) -> String {
    let v = volume.trim();
    let vol = v.parse::<u32>().map(|n| format!("{n:02}")).unwrap_or_else(|_| v.to_string());
    crate::download::sanitize(&format!("{series} - Vol {vol}")) + ".cbz"
}

fn best_conf(titles: &[String], key: &str) -> f32 {
    titles.iter().map(|t| series_match(t, key)).fold(0.0, f32::max)
}

#[derive(Clone)]
struct Doc {
    id: i32,
    name: String,
    size: u64,
    caption: Option<Parsed>,
}

fn as_doc(m: &grammers_client::message::Message) -> Option<Doc> {
    let Some(Media::Document(d)) = m.media() else { return None };
    let name = d.name().unwrap_or_default().to_string();
    is_comic_file(&name, d.mime_type()).then(|| Doc { id: m.id(), name, size: d.size().unwrap_or(0) as u64, caption: parse_caption(m.text()) })
}

/// Doc + its caption post -> Hit, keeping the file name unless it matches worse than the caption.
fn make_hit(doc: &Doc, caption: Option<&Parsed>, titles: &[String], chat: &ChatRef) -> Option<Hit> {
    let f = parse(&doc.name);
    let own = doc.caption.as_ref().or(caption);
    let (series, key, conf) = match own {
        Some(c) if best_conf(titles, &f.key) < MATCH_MIN && best_conf(titles, &c.key) >= MATCH_MIN => (c.series.clone(), c.key.clone(), best_conf(titles, &c.key)),
        _ => (f.series.clone(), f.key.clone(), best_conf(titles, &f.key)),
    };
    (conf >= MATCH_MIN && !key.is_empty()).then(|| Hit {
        chat: chat.id(),
        chat_title: chat.title.clone(),
        msg_id: doc.id,
        name: doc.name.clone(),
        size: doc.size,
        volume: f.volume.or(own.and_then(|c| c.volume)),
        publisher: f.publisher.or(own.and_then(|c| c.publisher)),
        reduced: f.reduced,
        series,
        key,
        confidence: conf,
    })
}

/// A document and the caption post that announced it.
type Found = (Doc, Option<Parsed>);

/// A cached query result: when, the limit it was fetched with, whether it was cut off, the documents.
type CachedSearch = (Instant, usize, bool, Vec<Found>);

#[derive(Default)]
struct Shared {
    groups: Mutex<HashMap<String, (Instant, Vec<Hit>)>>,
    searches: Mutex<HashMap<String, CachedSearch>>,
    /// More than one chat is configured: volume labels carry the chat name.
    multi: AtomicBool,
}

#[derive(Clone)]
pub struct Eurocomics {
    tg: Arc<Telegram>,
    shared: Arc<Shared>,
}

impl Eurocomics {
    pub fn new(tg: Arc<Telegram>) -> Self {
        Self { tg, shared: Arc::default() }
    }

    /// Server-side search of one chat for one short query; identical queries are reused for 10 minutes.
    /// Returns the documents and whether Telegram had more results than `limit`.
    async fn search_query(&self, client: &Client, chat: &ChatRef, q: &str, limit: usize) -> Res<(Vec<Found>, bool)> {
        let key = format!("{}|{}", chat.id(), norm(q));
        if let Some((t, l, truncated, docs)) = self.shared.searches.lock().expect("search cache lock").get(&key) {
            if t.elapsed() < SEARCH_CACHE_TTL && (*l >= limit || !*truncated) {
                return Ok((docs.clone(), *truncated));
            }
        }
        let peer: PeerRef = chat.peer;
        let mut docs: BTreeMap<i32, Doc> = BTreeMap::new();
        let mut captions: BTreeMap<i32, Parsed> = BTreeMap::new();
        let mut it = client.search_messages(peer).query(q).offset_id(0).limit(limit);
        let (mut raw, mut floods) = (0usize, 0);
        loop {
            match it.next().await {
                Ok(Some(m)) => {
                    raw += 1;
                    if let Some(d) = as_doc(&m) {
                        docs.insert(d.id, d);
                    } else if m.media().is_none() {
                        if let Some(c) = parse_caption(m.text()).filter(|_| m.text().contains('#')) {
                            captions.insert(m.id(), c);
                        }
                    }
                }
                Ok(None) => break,
                Err(e) => match flood_secs(&e) {
                    Some(s) if floods < MAX_ATTEMPTS => {
                        floods += 1;
                        tokio::time::sleep(Duration::from_secs(s.min(MAX_FLOOD_WAIT))).await;
                    }
                    _ => {
                        if is_stale_chat(&e) {
                            self.tg.forget_chats().await; // rescan the dialogs next time
                        }
                        return Err(tg_err(&e));
                    }
                },
            }
        }
        let truncated = raw >= limit;
        // The file usually follows its caption post without a caption of its own.
        let mut paired: HashMap<i32, Parsed> = HashMap::new();
        let mut budget = CAPTION_FETCH_BUDGET;
        for (cid, cap) in &captions {
            let next: Vec<i32> = (cid + 1..=cid + 3).collect();
            if let Some(id) = next.iter().find(|i| docs.contains_key(i)) {
                paired.insert(*id, cap.clone());
            } else if budget > 0 {
                budget -= 1;
                let Ok(found) = client.get_messages_by_id(peer, &next).await else { continue };
                if let Some(d) = found.iter().flatten().find_map(as_doc) {
                    paired.insert(d.id, cap.clone());
                    docs.insert(d.id, d);
                }
            }
        }
        let out: Vec<Found> = docs.into_values().map(|d| {
            let caption = paired.remove(&d.id);
            (d, caption)
        }).collect();
        self.shared.searches.lock().expect("search cache lock").insert(key, (Instant::now(), limit, truncated, out.clone()));
        Ok((out, truncated))
    }

    /// Series-matching volumes in one chat. Tries the planned queries in order and moves on when a query
    /// yields no matching document (not only when it yields nothing at all); widens truncated results.
    async fn search_hits(&self, client: &Client, chat: &ChatRef, titles: &[String], full: bool) -> Res<Vec<Hit>> {
        let mut last_err = None;
        for q in plan_queries(titles) {
            let mut limit = LIMIT_FIRST;
            loop {
                let (found, truncated) = match self.search_query(client, chat, &q, limit).await {
                    Ok(r) => r,
                    Err(e) => {
                        last_err = Some(e);
                        break;
                    }
                };
                let hits: Vec<Hit> = found.iter().filter_map(|(d, c)| make_hit(d, c.as_ref(), titles, chat)).collect();
                match next_step(limit, truncated, !hits.is_empty(), full) {
                    Step::Done => return Ok(hits),
                    Step::Widen(l) => limit = l,
                    Step::Next => break,
                }
            }
        }
        match last_err {
            Some(e) => Err(e),
            None => Ok(vec![]),
        }
    }

    /// All chats concurrently; a failing chat does not hide the others.
    async fn search_all(&self, client: &Client, chats: &[ChatRef], titles: &[String], full: bool) -> Res<Vec<Hit>> {
        let results = join_all(chats.iter().map(|c| self.search_hits(client, c, titles, full))).await;
        let (mut hits, mut errs) = (Vec::new(), Vec::new());
        for r in results {
            match r {
                Ok(h) => hits.extend(h),
                Err(e) => errs.push(e),
            }
        }
        if hits.is_empty() && !errs.is_empty() {
            return Err(errs.join("; "));
        }
        Ok(hits)
    }

    fn remember(&self, source_id: &str, hits: Vec<Hit>) {
        self.shared.groups.lock().expect("cache lock").insert(source_id.to_string(), (Instant::now(), hits));
    }
}

enum Failure {
    Net(InvocationError),
    Fatal(String),
}

async fn sleep_unless_cancelled(secs: u64, cancel: &AtomicBool) {
    for _ in 0..secs {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// One download attempt, resuming at the last full chunk already on disk. Ok(false) = cancelled.
async fn attempt(client: &Client, peer: PeerRef, msg_id: i32, dest: &Path, progress: &(dyn Fn(u64, u64) + Send + Sync), cancel: &AtomicBool) -> Result<bool, Failure> {
    let fatal = |m: &str| Failure::Fatal(m.to_string());
    let msg = client.get_messages_by_id(peer, &[msg_id]).await.map_err(Failure::Net)?.into_iter().next().flatten().ok_or_else(|| fatal("The Telegram message no longer exists (the channel may have removed the file)."))?;
    let Some(Media::Document(doc)) = msg.media() else { return Err(fatal("The Telegram message has no file attached.")) };
    let total = doc.size().unwrap_or(0) as u64;
    let have = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    let chunks = have / CHUNK as u64;
    let io = |e: std::io::Error| Failure::Fatal(format!("Cannot write {}: {e} (check free disk space)", dest.display()));
    let mut file = tokio::fs::OpenOptions::new().create(true).write(true).truncate(false).open(dest).await.map_err(io)?;
    file.set_len(chunks * CHUNK as u64).await.map_err(io)?;
    file.seek(std::io::SeekFrom::Start(chunks * CHUNK as u64)).await.map_err(io)?;
    let mut done = chunks * CHUNK as u64;
    if total == 0 {
        let mut it = client.iter_download(&doc).chunk_size(CHUNK).skip_chunks(chunks as i32);
        while let Some(chunk) = it.next().await.map_err(Failure::Net)? {
            if cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            file.write_all(&chunk).await.map_err(io)?;
            done += chunk.len() as u64;
            progress(done, done);
        }
    } else {
        // `buffered` runs DOWNLOAD_WORKERS part requests at once but yields them in order: the file stays
        // contiguous (resumable) and memory is bounded. FILE_MIGRATE is handled inside `iter_download`.
        let parts = total.div_ceil(CHUNK as u64) as i32;
        let mut stream = stream::iter(chunks as i32..parts)
            .map(|i| {
                let (client, doc) = (client.clone(), doc.clone());
                async move { client.iter_download(&doc).chunk_size(CHUNK).skip_chunks(i).next().await }
            })
            .buffered(DOWNLOAD_WORKERS);
        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            let chunk = chunk.map_err(Failure::Net)?.ok_or_else(|| fatal("Telegram ended the file early."))?;
            file.write_all(&chunk).await.map_err(io)?;
            done += chunk.len() as u64;
            progress(done, total.max(done));
        }
    }
    file.flush().await.map_err(io)?;
    Ok(true)
}

#[async_trait]
impl Source for Eurocomics {
    fn id(&self) -> &'static str {
        "eurocomics"
    }

    fn volume_based(&self) -> bool {
        true
    }

    async fn search(&self, titles: &[String], _lang: &str) -> Res<Vec<SourceMatch>> {
        let (client, chats) = self.tg.ready().await?;
        self.shared.multi.store(chats.len() > 1, Ordering::Relaxed);
        let hits = self.search_all(&client, &chats, titles, false).await?;
        let mut out = Vec::new();
        for (g, hs) in group(&hits) {
            let sid = source_id(&g.chats, &g.key);
            self.remember(&sid, hs);
            out.push(SourceMatch { source: "eurocomics".into(), source_id: sid, title: g.title, lang: "es".into(), chapter_count: Some(g.volumes), url: None });
        }
        out.truncate(8);
        Ok(out)
    }

    async fn chapters(&self, source_id: &str, _lang: &str) -> Res<Vec<Chapter>> {
        let cached = self.shared.groups.lock().expect("cache lock").get(source_id).filter(|(t, _)| t.elapsed() < CACHE_TTL).map(|(_, h)| h.clone());
        let hits = match cached {
            Some(h) => h,
            None => {
                let (client, chats) = self.tg.ready().await?;
                self.shared.multi.store(chats.len() > 1, Ordering::Relaxed);
                let (ids, key) = parse_source_id(source_id);
                let wanted: Vec<ChatRef> = chats.iter().filter(|c| ids.is_empty() || ids.contains(&c.id())).cloned().collect();
                let found: Vec<Hit> = self.search_all(&client, &wanted, &[key.to_string()], true).await?.into_iter().filter(|h| h.key == key).collect();
                self.remember(source_id, found.clone());
                found
            }
        };
        if hits.is_empty() {
            return Err("No volumes found in the Eurocomics chats for this series any more; search again.".into());
        }
        Ok(to_chapters(&hits, self.shared.multi.load(Ordering::Relaxed)))
    }

    async fn pages(&self, _chapter_id: &str) -> Res<Vec<String>> {
        Err("Eurocomics volumes are archives, not page lists.".into())
    }

    async fn fetch_archive(&self, chapter_id: &str, dest: &Path, progress: &(dyn Fn(u64, u64) + Send + Sync), cancel: &AtomicBool) -> Res<bool> {
        let (chat_id, msg) = parse_chapter_id(chapter_id).ok_or("Invalid Eurocomics volume id.")?;
        let (client, chats) = self.tg.ready().await?;
        let chat = chats.iter().find(|c| chat_id.is_none_or(|id| c.id() == id)).ok_or("The Telegram chat of this volume is no longer configured: check the channel names in Settings.")?;
        let mut tries = 0;
        loop {
            match attempt(&client, chat.peer, msg, dest, progress, cancel).await {
                Ok(done) => return Ok(done),
                Err(Failure::Fatal(m)) => return Err(m),
                Err(Failure::Net(e)) => {
                    tries += 1;
                    if tries >= MAX_ATTEMPTS {
                        return Err(format!("Download from Telegram failed after {MAX_ATTEMPTS} attempts: {}", tg_err(&e)));
                    }
                    sleep_unless_cancelled(flood_secs(&e).map_or(RETRY_WAIT, |s| s.min(MAX_FLOOD_WAIT)), cancel).await;
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(false);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grammers_client::session::types::{PeerAuth, PeerId};

    const MAIN: i64 = -1002425069162;
    const JUNIOR: i64 = -1001482888610;

    fn chat(id: i64, title: &str) -> ChatRef {
        ChatRef { peer: PeerRef { id: PeerId::from_bot_api_dialog_id(id).unwrap(), auth: PeerAuth::from_hash(1) }, title: title.into() }
    }

    fn hit_in(chat_id: i64, title: &str, id: i32, vol: u32, publisher: Option<&'static str>, reduced: bool, size: u64) -> Hit {
        Hit { chat: chat_id, chat_title: title.into(), msg_id: id, name: format!("v{vol}-{id}.cbz"), size, volume: Some(vol), publisher, reduced, series: "HAYATE".into(), key: "hayate".into(), confidence: 0.8 }
    }

    fn hit(id: i32, vol: u32, publisher: Option<&'static str>, reduced: bool, size: u64) -> Hit {
        hit_in(MAIN, "Eurocomicsss", id, vol, publisher, reduced, size)
    }

    #[test]
    fn dedupes_by_volume_preferring_quality() {
        let hits = [
            hit(1, 1, Some("Norma"), true, 900),   // reduced but bigger
            hit(2, 1, Some("Norma"), false, 300),  // full quality wins
            hit(3, 1, Some("Panini"), false, 200), // other edition stays, distinguishable by publisher
            hit(4, 2, None, false, 100),
            hit(5, 2, None, false, 400), // same volume, larger wins
        ];
        let d = dedupe(&hits);
        let ids: Vec<i32> = d.iter().map(|h| h.msg_id).collect();
        assert_eq!(ids, [2, 3, 5]);
        let ch = to_chapters(&hits, false);
        assert_eq!(ch.len(), 3);
        assert_eq!((ch[0].id.as_str(), ch[0].number.as_str(), ch[0].volume.as_deref()), ("-1002425069162:2", "1", Some("1")));
        assert!(ch[0].title.as_deref().unwrap().contains("Norma") && ch[1].title.as_deref().unwrap().contains("Panini"));
        assert!(!ch[0].title.as_deref().unwrap().contains("Eurocomicsss"));
    }

    #[test]
    fn merges_series_across_chats_and_labels_volumes() {
        let hits = [
            hit_in(MAIN, "Eurocomicsss", 10, 1, None, false, 100),
            hit_in(MAIN, "Eurocomicsss", 11, 2, None, false, 100),
            hit_in(JUNIOR, "Junior", 20, 2, None, false, 500), // same volume in both chats: the better (larger) file wins
            hit_in(JUNIOR, "Junior", 21, 3, None, false, 100),
        ];
        let g = group(&hits);
        assert_eq!(g.len(), 1);
        assert_eq!((g[0].0.volumes, g[0].0.chats.clone()), (3, vec![MAIN, JUNIOR]));
        let sid = source_id(&g[0].0.chats, &g[0].0.key);
        assert_eq!(sid, "-1002425069162,-1001482888610|hayate");
        assert_eq!(parse_source_id(&sid), (vec![MAIN, JUNIOR], "hayate"));
        assert_eq!(parse_source_id("hayate"), (vec![], "hayate"));
        let ch = to_chapters(&hits, true);
        assert_eq!(ch.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["-1002425069162:10", "-1001482888610:20", "-1001482888610:21"]);
        assert!(ch[0].title.as_deref().unwrap().ends_with("Eurocomicsss)") && ch[1].title.as_deref().unwrap().ends_with("Junior)"));
        // chapter ids route back to the right chat; plain message ids from older versions still parse
        assert_eq!(parse_chapter_id("-1001482888610:21"), Some((Some(JUNIOR), 21)));
        assert_eq!(parse_chapter_id("78673"), Some((None, 78673)));
        assert_eq!(parse_chapter_id("x:y"), None);
    }

    #[test]
    fn groups_and_pretty_titles() {
        let mut other = hit(9, 1, None, false, 1);
        other.series = "One Piece".into();
        other.key = "one piece".into();
        other.confidence = 1.0;
        let g = group(&[hit(1, 1, None, false, 1), hit(2, 2, None, false, 1), other]);
        assert_eq!(g.len(), 2);
        assert_eq!((g[0].0.title.as_str(), g[0].0.volumes), ("One Piece", 1)); // best confidence first
        assert_eq!((g[1].0.title.as_str(), g[1].0.volumes), ("Hayate", 2));
    }

    #[test]
    fn volume_file_names() {
        assert_eq!(volume_file_name("Hayate", "3"), "Hayate - Vol 03.cbz");
        assert_eq!(volume_file_name("One Piece", "111"), "One Piece - Vol 111.cbz");
        assert_eq!(volume_file_name("Re:Zero/Alt?", "07"), "Re_Zero_Alt_ - Vol 07.cbz");
        assert_eq!(volume_file_name("X", "Extra"), "X - Vol Extra.cbz");
    }

    #[test]
    fn hit_uses_caption_when_file_name_is_poor() {
        let titles = vec!["Hayate, mayordomo de combate".to_string()];
        let c = chat(MAIN, "Eurocomicsss");
        let doc = Doc { id: 7, name: "scan_0042.cbz".into(), size: 10, caption: None };
        let cap = parse_caption("#Hayate mayordomo de combate 1 #Primicia #KenjiroHata").unwrap();
        let h = make_hit(&doc, Some(&cap), &titles, &c).unwrap();
        assert_eq!((h.key.as_str(), h.volume, h.chat), ("hayate mayordomo de combate", Some(1), MAIN));
        assert!(make_hit(&doc, None, &titles, &c).is_none());
        let good = Doc { id: 8, name: "HAYATE 02.cbz".into(), size: 10, caption: None };
        assert_eq!(make_hit(&good, Some(&cap), &titles, &c).map(|h| (h.key, h.volume)), Some(("hayate".to_string(), Some(2))));
    }

    /// The real file names of Akane Banashi in the channel, found for the hyphenated AniList title.
    #[test]
    fn akane_banashi_files_match_hyphenated_title() {
        let titles = vec!["Akane-banashi".to_string()];
        let c = chat(MAIN, "Eurocomicsss");
        let doc = |id, name: &str| Doc { id, name: name.into(), size: 1, caption: None };
        let mk = |d: Doc| make_hit(&d, None, &titles, &c);
        let h = mk(doc(109140, "Akane Banashi 010 (Milky Way) [Taiga,CRG].cbr")).unwrap();
        assert_eq!((h.key.as_str(), h.volume, h.publisher), ("akane banashi", Some(10), Some("Milky Way")));
        assert!(mk(doc(98216, "Akane Banashi 006 (Milky Way) [Eurocomicss] Reducido.cbr")).unwrap().reduced);
        // same search query also returns unrelated "akane" series: they must not become matches
        assert!(mk(doc(85755, "Cells at work - akane Shimizu [Eurocomicss].cbr")).is_none());
        assert!(mk(doc(78750, "Inspectora Akane Tsunemori- Psycho pass #06 (Hikaru_Miyoshi).cbr")).is_none());
    }

    /// Live: needs TG_API_ID and TG_API_HASH plus a session created by the app (log in from Settings first;
    /// TG_SESSION_DIR overrides ~/.config/dev.zen.zorramanga). Close the app first: one session, one client.
    /// Run: `TG_API_ID=.. TG_API_HASH=.. cargo test live_hayate -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_hayate() {
        let id: i32 = std::env::var("TG_API_ID").expect("TG_API_ID").parse().expect("numeric TG_API_ID");
        let hash = std::env::var("TG_API_HASH").expect("TG_API_HASH");
        let dir = std::env::var("TG_SESSION_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| {
            std::path::PathBuf::from(std::env::var("HOME").expect("HOME")).join(".config/dev.zen.zorramanga")
        });
        let tg = Arc::new(Telegram::new(dir, Some((id, hash)), crate::model::default_channels()));
        let st = tg.status().await;
        assert_eq!(st.state, "ready", "{st:?}");
        eprintln!("channels: {:?}", st.channels);
        let euro = Eurocomics::new(tg);
        let found = euro.search(&["Hayate, mayordomo de combate".to_string(), "Hayate no Gotoku!".to_string()], "es").await.unwrap();
        for m in &found {
            eprintln!("{} | {} | {:?} volumes", m.source_id, m.title, m.chapter_count);
        }
        assert!(!found.is_empty(), "no Hayate in the chats?");
        for c in euro.chapters(&found[0].source_id, "es").await.unwrap() {
            eprintln!("vol {} id {} {:?}", c.number, c.id, c.title);
        }
    }
}
