//! Telegram (MTProto user session via grammers) for the Eurocomics chats.
//! The session lives in the app config dir; it is never shared with any other Telegram client.
use crate::model::Res;
use grammers_client::client::{LoginToken, PasswordToken};
use grammers_client::session::storages::SqliteSession;
use grammers_client::session::types::{PeerAuth, PeerId, PeerRef};
use grammers_client::{Client, InvocationError, SenderPool, SignInError};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

pub const NOT_CONNECTED: &str = "Connect Telegram in Settings to use Eurocomics";
/// After a scan that did not find every configured chat, do not rescan all dialogs for this long.
const RESCAN_AFTER: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TgStatus {
    /// `needs-credentials` | `needs-login` | `needs-code` | `needs-password` | `ready` | `error`
    pub state: &'static str,
    pub phone: Option<String>,
    /// Connected chat titles joined with ", " (kept for older UIs); see `channels`.
    pub channel: Option<String>,
    pub channels: Vec<String>,
    pub error: Option<String>,
}

enum Pending {
    None,
    Code(LoginToken),
    Password(PasswordToken),
}

struct Conn {
    client: Client,
    runner: JoinHandle<()>,
    authorized: bool,
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.runner.abort();
    }
}

/// A resolved Eurocomics chat: where to search and download.
#[derive(Debug, Clone)]
pub struct ChatRef {
    pub peer: PeerRef,
    pub title: String,
}

impl ChatRef {
    pub fn id(&self) -> i64 {
        self.peer.id.bot_api_dialog_id().unwrap_or(0)
    }
}

struct Inner {
    creds: Option<(i32, String)>,
    channel_names: Vec<String>,
    conn: Option<Conn>,
    pending: Pending,
    phone: Option<String>,
    chats: Vec<ChatRef>,
    /// Configured names that no dialog matched.
    missing: Vec<String>,
    scanned_incomplete_at: Option<Instant>,
    error: Option<String>,
}

pub struct Telegram {
    dir: PathBuf,
    inner: Mutex<Inner>,
}

/// Seconds to wait when Telegram answers FLOOD_WAIT_n.
pub fn flood_secs(e: &InvocationError) -> Option<u64> {
    match e {
        InvocationError::Rpc(r) if r.name.starts_with("FLOOD_WAIT") || r.name == "SLOWMODE_WAIT" => Some(r.value.unwrap_or(30) as u64),
        _ => None,
    }
}

/// The chat reference we cached is no longer accepted by Telegram (left the chat, hash changed...).
pub fn is_stale_chat(e: &InvocationError) -> bool {
    matches!(e, InvocationError::Rpc(r) if ["CHANNEL_INVALID", "CHANNEL_PRIVATE", "PEER_ID_INVALID", "CHAT_INVALID"].contains(&r.name.as_str()))
}

/// Readable message for a Telegram error.
pub fn tg_err(e: &InvocationError) -> String {
    if let Some(s) = flood_secs(e) {
        return format!("Telegram asked to slow down: wait {s} s and try again.");
    }
    if let InvocationError::Rpc(r) = e {
        return match r.name.as_str() {
            "PHONE_NUMBER_INVALID" => "Invalid phone number: use the international format, e.g. +34600123456.".into(),
            "PHONE_CODE_EXPIRED" => "The code expired: request a new one.".into(),
            "PHONE_CODE_INVALID" => "Wrong code: check it and try again.".into(),
            "API_ID_INVALID" | "API_ID_PUBLISHED_FLOOD" => "Telegram rejected the api_id/api_hash: copy them again from my.telegram.org.".into(),
            "PHONE_NUMBER_BANNED" => "Telegram says this phone number is banned.".into(),
            _ => format!("Telegram error: {}", r.name),
        };
    }
    format!("Cannot reach Telegram ({e}). Check your internet connection and try again.")
}

/// Lowercase with whitespace collapsed: "  Eurocomicss   Junior " == "eurocomicss junior".
fn norm_title(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Dialog indices for the configured chat names, in configured order, without duplicates.
/// A name matches a dialog title exactly (case-insensitive, whitespace collapsed). The only alias:
/// a configured name starting with "eurocomics" (any number of trailing s) may match a title that
/// contains "eurocomics", never the films chat (`+`) or the crowdfunding group.
pub fn pick_channels(titles: &[String], wanted: &[String]) -> Vec<usize> {
    let norms: Vec<String> = titles.iter().map(|t| norm_title(t)).collect();
    let mut out: Vec<usize> = Vec::new();
    for w in wanted {
        let w = norm_title(w);
        if w.is_empty() {
            continue;
        }
        let exact = norms.iter().position(|t| *t == w);
        let alias = || {
            w.starts_with("eurocomics").then(|| {
                norms.iter().enumerate().position(|(i, t)| !out.contains(&i) && t.contains("eurocomics") && !t.contains('+') && !t.contains("crowfunding") && !t.contains("crowdfunding"))
            }).flatten()
        };
        if let Some(i) = exact.or_else(alias) {
            if !out.contains(&i) {
                out.push(i);
            }
        }
    }
    out
}

/// True when every wanted name already has an exact dialog (lets the dialog scan stop early).
fn all_exact(titles: &[String], wanted: &[String]) -> bool {
    let norms: Vec<String> = titles.iter().map(|t| norm_title(t)).collect();
    wanted.iter().map(|w| norm_title(w)).filter(|w| !w.is_empty()).all(|w| norms.contains(&w))
}

#[derive(Serialize, Deserialize)]
struct CachedChat {
    title: String,
    id: i64,
    hash: i64,
}

#[derive(Serialize, Deserialize)]
struct ChatCache {
    names: Vec<String>,
    chats: Vec<CachedChat>,
}

impl Telegram {
    pub fn new(dir: PathBuf, creds: Option<(i32, String)>, channel_names: Vec<String>) -> Self {
        Self {
            dir,
            inner: Mutex::new(Inner { creds, channel_names, conn: None, pending: Pending::None, phone: None, chats: vec![], missing: vec![], scanned_incomplete_at: None, error: None }),
        }
    }

    fn session_path(&self) -> PathBuf {
        self.dir.join("telegram.session")
    }

    fn cache_path(&self) -> PathBuf {
        self.dir.join("telegram-chats.json")
    }

    fn remove_session_files(&self) {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut p = self.session_path().into_os_string();
            p.push(suffix);
            let _ = std::fs::remove_file(p);
        }
        let _ = std::fs::remove_file(self.cache_path());
    }

    /// Chats resolved by an earlier scan for exactly these names: avoids listing ~1000 dialogs on every start.
    fn load_cache(&self, names: &[String]) -> Option<Vec<ChatRef>> {
        let c: ChatCache = serde_json::from_str(&std::fs::read_to_string(self.cache_path()).ok()?).ok()?;
        let want: Vec<String> = names.iter().map(|n| norm_title(n)).collect();
        if c.names != want || c.chats.is_empty() {
            return None;
        }
        c.chats.into_iter().map(|x| Some(ChatRef { peer: PeerRef { id: PeerId::from_bot_api_dialog_id(x.id)?, auth: PeerAuth::from_hash(x.hash) }, title: x.title })).collect()
    }

    fn save_cache(&self, names: &[String], chats: &[ChatRef]) {
        let c = ChatCache {
            names: names.iter().map(|n| norm_title(n)).collect(),
            chats: chats.iter().map(|x| CachedChat { title: x.title.clone(), id: x.id(), hash: x.peer.auth.hash() }).collect(),
        };
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(self.cache_path(), serde_json::to_string(&c).unwrap_or_default());
    }

    async fn connect(&self, i: &mut Inner) -> Res<()> {
        if i.conn.is_some() {
            return Ok(());
        }
        let (api_id, _) = i.creds.clone().ok_or("Enter your Telegram api_id and api_hash in Settings first.")?;
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("Cannot create {}: {e}", self.dir.display()))?;
        let session = Arc::new(SqliteSession::open(self.session_path()).await.map_err(|e| format!("Cannot open the Telegram session file: {e}"))?);
        let SenderPool { runner, handle, .. } = SenderPool::new(session, api_id);
        let client = Client::new(handle);
        let runner = tokio::spawn(runner.run());
        let mut conn = Conn { client, runner, authorized: false };
        conn.authorized = conn.client.is_authorized().await.map_err(|e| tg_err(&e))?;
        i.conn = Some(conn);
        Ok(())
    }

    fn missing_error(i: &Inner) -> String {
        format!("Telegram chat(s) not found in your account: {}. Join them with this account, or fix the names in Settings.", i.missing.join(", "))
    }

    async fn resolve_channels(&self, i: &mut Inner) -> Res<()> {
        if !i.chats.is_empty() {
            return Ok(());
        }
        if let Some(chats) = self.load_cache(&i.channel_names) {
            i.chats = chats;
            i.missing.clear();
            return Ok(());
        }
        if i.scanned_incomplete_at.is_some_and(|t| t.elapsed() < RESCAN_AFTER) {
            return Err(Self::missing_error(i));
        }
        let client = i.conn.as_ref().ok_or(NOT_CONNECTED)?.client.clone();
        let mut dialogs = client.iter_dialogs();
        let (mut titles, mut refs) = (Vec::new(), Vec::new());
        while let Some(d) = dialogs.next().await.map_err(|e| tg_err(&e))? {
            titles.push(d.peer().name().unwrap_or_default().to_string());
            refs.push(d.peer_ref());
            if all_exact(&titles, &i.channel_names) {
                break; // no need to list the remaining dialogs
            }
        }
        let picks = pick_channels(&titles, &i.channel_names);
        i.chats = picks.iter().map(|&k| ChatRef { peer: refs[k], title: titles[k].clone() }).collect();
        let found: Vec<String> = picks.iter().map(|&k| norm_title(&titles[k])).collect();
        i.missing = i.channel_names.iter().filter(|n| !found.contains(&norm_title(n)) && !titles.iter().any(|t| norm_title(t) == norm_title(n))).cloned().collect();
        if i.chats.is_empty() {
            i.scanned_incomplete_at = Some(Instant::now());
            i.missing = i.channel_names.clone();
            return Err(Self::missing_error(i));
        }
        if i.missing.is_empty() {
            self.save_cache(&i.channel_names, &i.chats);
        } else {
            i.scanned_incomplete_at = Some(Instant::now());
        }
        Ok(())
    }

    pub async fn status(&self) -> TgStatus {
        let mut i = self.inner.lock().await;
        let st = |state, i: &Inner, error: Option<String>| TgStatus {
            state,
            phone: i.phone.clone(),
            channel: (!i.chats.is_empty()).then(|| i.chats.iter().map(|c| c.title.clone()).collect::<Vec<_>>().join(", ")),
            channels: i.chats.iter().map(|c| c.title.clone()).collect(),
            error,
        };
        if i.creds.is_none() {
            return st("needs-credentials", &i, None);
        }
        if let Err(e) = self.connect(&mut i).await {
            return st("error", &i, Some(e));
        }
        if i.conn.as_ref().is_some_and(|c| c.authorized) {
            let err = self.resolve_channels(&mut i).await.err().or_else(|| (!i.missing.is_empty()).then(|| Self::missing_error(&i)));
            return st("ready", &i, err);
        }
        match i.pending {
            Pending::Code(_) => st("needs-code", &i, i.error.clone()),
            Pending::Password(_) => st("needs-password", &i, i.error.clone()),
            Pending::None => st("needs-login", &i, i.error.clone()),
        }
    }

    /// Connect and resolve the chats in the background right after start, so the first search is not cold.
    pub async fn warm_up(&self) {
        let _ = self.status().await;
    }

    /// Client + resolved chats for searching/downloading; the readable "connect Telegram" error when not logged in.
    pub async fn ready(&self) -> Res<(Client, Vec<ChatRef>)> {
        let mut i = self.inner.lock().await;
        if i.creds.is_none() {
            return Err(NOT_CONNECTED.into());
        }
        self.connect(&mut i).await.map_err(|e| format!("{NOT_CONNECTED} ({e})"))?;
        if !i.conn.as_ref().is_some_and(|c| c.authorized) {
            return Err(NOT_CONNECTED.into());
        }
        self.resolve_channels(&mut i).await?;
        let client = i.conn.as_ref().map(|c| c.client.clone()).ok_or(NOT_CONNECTED)?;
        Ok((client, i.chats.clone()))
    }

    /// Drop the cached chat references (Telegram rejected one): the next call rescans the dialogs.
    pub async fn forget_chats(&self) {
        let mut i = self.inner.lock().await;
        i.chats.clear();
        i.scanned_incomplete_at = None;
        let _ = std::fs::remove_file(self.cache_path());
    }

    pub async fn set_credentials(&self, api_id: i32, api_hash: String) -> Res<()> {
        let hash = api_hash.trim().to_lowercase();
        if api_id <= 0 || hash.len() != 32 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("api_id must be a positive number and api_hash 32 hexadecimal characters (see my.telegram.org > API development tools).".into());
        }
        let mut i = self.inner.lock().await;
        if i.creds.as_ref() != Some(&(api_id, hash.clone())) {
            i.conn = None; // drops the runner
            i.chats.clear();
            i.pending = Pending::None;
            i.error = None;
            self.remove_session_files();
            i.creds = Some((api_id, hash));
        }
        Ok(())
    }

    pub async fn set_channels(&self, names: Vec<String>) {
        let mut i = self.inner.lock().await;
        if i.channel_names.iter().map(|n| norm_title(n)).ne(names.iter().map(|n| norm_title(n))) {
            i.channel_names = names;
            i.chats.clear();
            i.missing.clear();
            i.scanned_incomplete_at = None;
            let _ = std::fs::remove_file(self.cache_path());
        }
    }

    pub async fn send_code(&self, phone: String) -> Res<()> {
        let mut i = self.inner.lock().await;
        let hash = i.creds.clone().ok_or("Enter your Telegram api_id and api_hash first.")?.1;
        self.connect(&mut i).await?;
        let conn = i.conn.as_ref().ok_or(NOT_CONNECTED)?;
        if conn.authorized {
            return Err("Telegram is already connected.".into());
        }
        let phone = phone.trim().to_string();
        let token = conn.client.request_login_code(&phone, &hash).await.map_err(|e| tg_err(&e))?;
        i.pending = Pending::Code(token);
        i.phone = Some(phone);
        i.error = None;
        Ok(())
    }

    pub async fn submit_code(&self, code: String) -> Res<()> {
        let mut i = self.inner.lock().await;
        let Pending::Code(token) = std::mem::replace(&mut i.pending, Pending::None) else {
            return Err("Request a login code first.".into());
        };
        let conn = i.conn.as_mut().ok_or(NOT_CONNECTED)?;
        match conn.client.sign_in(&token, code.trim()).await {
            Ok(_) => {
                conn.authorized = true;
                Ok(())
            }
            Err(SignInError::PasswordRequired(t)) => {
                i.pending = Pending::Password(t);
                Ok(())
            }
            Err(SignInError::InvalidCode) => {
                i.pending = Pending::Code(token);
                Err("Wrong code: check it and try again.".into())
            }
            Err(SignInError::SignUpRequired) => Err("This phone number has no Telegram account: create one in the official app first.".into()),
            Err(SignInError::Other(e)) => {
                i.pending = Pending::Code(token);
                Err(tg_err(&e))
            }
            Err(e) => Err(format!("Telegram login failed: {e}")),
        }
    }

    pub async fn submit_password(&self, password: String) -> Res<()> {
        let mut i = self.inner.lock().await;
        let Pending::Password(token) = std::mem::replace(&mut i.pending, Pending::None) else {
            return Err("Telegram did not ask for a password.".into());
        };
        let conn = i.conn.as_mut().ok_or(NOT_CONNECTED)?;
        match conn.client.check_password(token, password.as_bytes()).await {
            Ok(_) => {
                conn.authorized = true;
                Ok(())
            }
            Err(SignInError::InvalidPassword(t)) => {
                i.pending = Pending::Password(t);
                Err("Wrong two-step verification password.".into())
            }
            Err(SignInError::Other(e)) => Err(tg_err(&e)),
            Err(e) => Err(format!("Telegram login failed: {e}")),
        }
    }

    pub async fn logout(&self) -> Res<()> {
        let mut i = self.inner.lock().await;
        if let Some(c) = i.conn.take() {
            if c.authorized {
                let _ = c.client.sign_out().await; // best effort: the local session is deleted anyway
            }
        }
        self.remove_session_files();
        i.pending = Pending::None;
        i.chats.clear();
        i.phone = None;
        i.error = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// The dialogs found on the real account (titles as listed by Telegram).
    fn real() -> Vec<String> {
        t(&["Eurocomicsss", "$$$$ Eurocomicss crowfunding powered by Etsaibat & Carmen", "Eurocomicss+ 2.01 2026", "Junior", "Other"])
    }

    #[test]
    fn picks_both_chats_and_not_lookalikes() {
        let all = real();
        assert_eq!(pick_channels(&all, &t(&["Eurocomicsss", "Junior"])), [0, 3]);
        assert_eq!(pick_channels(&all, &t(&["  junior ", "EUROCOMICSSS"])), [3, 0]); // case/whitespace, configured order
        assert_eq!(pick_channels(&all, &t(&["Eurocomicsss", "Eurocomicsss"])), [0]); // no duplicates
        assert_eq!(pick_channels(&all, &t(&["Nope"])), Vec::<usize>::new());
    }

    #[test]
    fn alias_only_for_eurocomics_names_and_skips_excluded_chats() {
        // no exact "Eurocomicsss": alias finds the plain chat, never '+' or crowdfunding
        assert_eq!(pick_channels(&t(&["Eurocomicss+ 2.01", "$$ Eurocomicss crowfunding", "Eurocomics Cómics"]), &t(&["Eurocomicsss"])), [2]);
        assert!(pick_channels(&t(&["Eurocomicss+ 2.01", "Eurocomics crowdfunding"]), &t(&["Eurocomicsss"])).is_empty());
        // a non-eurocomics name never aliases
        assert!(pick_channels(&t(&["My Channel"]), &t(&["my"])).is_empty());
        // the crowdfunding group can still be configured explicitly by its exact title
        let crowd = "$$$$ Eurocomicss crowfunding powered by Etsaibat & Carmen";
        assert_eq!(pick_channels(&real(), &t(&[crowd])), [1]);
    }

    #[test]
    fn scan_stops_when_all_exact() {
        assert!(all_exact(&t(&["a", "Junior", "Eurocomicsss"]), &t(&["eurocomicsss", "Junior"])));
        assert!(!all_exact(&t(&["Eurocomicsss"]), &t(&["Eurocomicsss", "Junior"])));
    }

    #[test]
    fn chat_cache_roundtrip_and_invalidation() {
        let dir = std::env::temp_dir().join(format!("zorramanga-tgcache-{}", std::process::id()));
        let tg = Telegram::new(dir.clone(), None, vec![]);
        let peer = PeerRef { id: PeerId::from_bot_api_dialog_id(-1002425069162).unwrap(), auth: PeerAuth::from_hash(42) };
        let names = t(&["Eurocomicsss", "Junior"]);
        tg.save_cache(&names, &[ChatRef { peer, title: "Eurocomicsss".into() }]);
        let back = tg.load_cache(&t(&["  eurocomicsss", "JUNIOR"])).unwrap();
        assert_eq!((back[0].id(), back[0].peer.auth.hash(), back[0].title.as_str()), (-1002425069162, 42, "Eurocomicsss"));
        assert!(tg.load_cache(&t(&["Eurocomicsss"])).is_none()); // different configured names: rescan
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn state_machine_without_network() {
        let dir = std::env::temp_dir().join(format!("zorramanga-tg-{}", std::process::id()));
        let tg = Telegram::new(dir.clone(), None, t(&["Eurocomicsss"]));
        assert_eq!(tg.status().await.state, "needs-credentials");
        assert!(tg.set_credentials(0, "x".into()).await.is_err());
        assert!(tg.set_credentials(12345, "zz".repeat(16)).await.is_err());
        assert!(tg.ready().await.err().is_some_and(|e| e.contains("Connect Telegram")));
        assert!(tg.submit_code("1".into()).await.is_err());
        assert!(tg.set_credentials(12345, "0123456789abcdef0123456789ABCDEF".into()).await.is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn readable_flood_error() {
        let e = InvocationError::Rpc(grammers_client::sender::RpcError { code: 420, name: "FLOOD_WAIT".into(), value: Some(31), caused_by: None });
        assert!(tg_err(&e).contains("31 s") && flood_secs(&e) == Some(31));
        let stale = InvocationError::Rpc(grammers_client::sender::RpcError { code: 400, name: "CHANNEL_INVALID".into(), value: None, caused_by: None });
        assert!(is_stale_chat(&stale) && !is_stale_chat(&e));
    }
}
