//! Telegram (MTProto user session via grammers) for the Eurocomics channel.
//! The session lives in the app config dir; it is never shared with any other Telegram client.
use crate::model::Res;
use grammers_client::session::storages::SqliteSession;
use grammers_client::session::types::PeerRef;
use grammers_client::{Client, InvocationError, SignInError, SenderPool};
use grammers_client::client::{LoginToken, PasswordToken};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

pub const NOT_CONNECTED: &str = "Connect Telegram in Settings to use Eurocomics";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TgStatus {
    /// `needs-credentials` | `needs-login` | `needs-code` | `needs-password` | `ready` | `error`
    pub state: &'static str,
    pub phone: Option<String>,
    pub channel: Option<String>,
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

struct Inner {
    creds: Option<(i32, String)>,
    channel_name: String,
    conn: Option<Conn>,
    pending: Pending,
    phone: Option<String>,
    channel: Option<(PeerRef, String)>,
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

/// Which dialog is the Eurocomics channel: exact title (case-insensitive) first, then a substring
/// match that skips the films/series group (`+`) and the crowdfunding group.
pub fn pick_channel(titles: &[String], wanted: &str) -> Option<usize> {
    let w = wanted.trim().to_lowercase();
    if let Some(i) = titles.iter().position(|t| t.trim().to_lowercase() == w) {
        return Some(i);
    }
    let needle = if w.is_empty() || w.starts_with("eurocomics") { "eurocomics".to_string() } else { w };
    titles.iter().position(|t| {
        let t = t.to_lowercase();
        t.contains(&needle) && !t.contains('+') && !t.contains("crowfunding") && !t.contains("crowdfunding")
    })
}

impl Telegram {
    pub fn new(dir: PathBuf, creds: Option<(i32, String)>, channel_name: String) -> Self {
        Self {
            dir,
            inner: Mutex::new(Inner { creds, channel_name, conn: None, pending: Pending::None, phone: None, channel: None, error: None }),
        }
    }

    fn session_path(&self) -> PathBuf {
        self.dir.join("telegram.session")
    }

    fn remove_session_files(&self) {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut p = self.session_path().into_os_string();
            p.push(suffix);
            let _ = std::fs::remove_file(p);
        }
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

    async fn resolve_channel(&self, i: &mut Inner) -> Res<()> {
        if i.channel.is_some() {
            return Ok(());
        }
        let client = i.conn.as_ref().ok_or(NOT_CONNECTED)?.client.clone();
        let mut dialogs = client.iter_dialogs();
        let (mut titles, mut refs) = (Vec::new(), Vec::new());
        while let Some(d) = dialogs.next().await.map_err(|e| tg_err(&e))? {
            titles.push(d.peer().name().unwrap_or_default().to_string());
            refs.push(d.peer_ref());
        }
        let idx = pick_channel(&titles, &i.channel_name).ok_or_else(|| {
            format!("Telegram channel '{}' not found in your chats. Join it with this account, or change the channel name in Settings.", i.channel_name)
        })?;
        i.channel = Some((refs[idx], titles[idx].clone()));
        Ok(())
    }

    pub async fn status(&self) -> TgStatus {
        let mut i = self.inner.lock().await;
        let st = |state, i: &Inner, error: Option<String>| TgStatus { state, phone: i.phone.clone(), channel: i.channel.as_ref().map(|c| c.1.clone()), error };
        if i.creds.is_none() {
            return st("needs-credentials", &i, None);
        }
        if let Err(e) = self.connect(&mut i).await {
            return st("error", &i, Some(e));
        }
        if i.conn.as_ref().is_some_and(|c| c.authorized) {
            let err = self.resolve_channel(&mut i).await.err();
            return st("ready", &i, err);
        }
        match i.pending {
            Pending::Code(_) => st("needs-code", &i, i.error.clone()),
            Pending::Password(_) => st("needs-password", &i, i.error.clone()),
            Pending::None => st("needs-login", &i, i.error.clone()),
        }
    }

    /// Client + channel for searching/downloading; the readable "connect Telegram" error when not logged in.
    pub async fn ready(&self) -> Res<(Client, PeerRef)> {
        let mut i = self.inner.lock().await;
        if i.creds.is_none() {
            return Err(NOT_CONNECTED.into());
        }
        self.connect(&mut i).await.map_err(|e| format!("{NOT_CONNECTED} ({e})"))?;
        if !i.conn.as_ref().is_some_and(|c| c.authorized) {
            return Err(NOT_CONNECTED.into());
        }
        self.resolve_channel(&mut i).await?;
        let client = i.conn.as_ref().map(|c| c.client.clone()).ok_or(NOT_CONNECTED)?;
        Ok((client, i.channel.as_ref().map(|c| c.0).ok_or(NOT_CONNECTED)?))
    }

    pub async fn set_credentials(&self, api_id: i32, api_hash: String) -> Res<()> {
        let hash = api_hash.trim().to_lowercase();
        if api_id <= 0 || hash.len() != 32 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("api_id must be a positive number and api_hash 32 hexadecimal characters (see my.telegram.org > API development tools).".into());
        }
        let mut i = self.inner.lock().await;
        if i.creds.as_ref() != Some(&(api_id, hash.clone())) {
            i.conn = None; // drops the runner
            i.channel = None;
            i.pending = Pending::None;
            i.error = None;
            self.remove_session_files();
            i.creds = Some((api_id, hash));
        }
        Ok(())
    }

    pub async fn set_channel_name(&self, name: String) {
        let mut i = self.inner.lock().await;
        if i.channel_name != name {
            i.channel_name = name;
            i.channel = None;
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
        i.channel = None;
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

    #[test]
    fn picks_the_channel_not_its_lookalikes() {
        let all = t(&["Eurocomicss+ 2.01 2026", "$$$$ Eurocomicss crowfunding…", "Eurocomicsss", "Other"]);
        assert_eq!(pick_channel(&all, "Eurocomicsss"), Some(2));
        assert_eq!(pick_channel(&all, "eurocomicsss"), Some(2)); // case-insensitive exact
        // no exact title: substring fallback still skips '+' and crowdfunding
        assert_eq!(pick_channel(&t(&["Eurocomicss+ 2.01", "$$ Eurocomicss crowfunding", "Eurocomics Cómics"]), "Eurocomicsss"), Some(2));
        assert_eq!(pick_channel(&t(&["Eurocomicss+ 2.01", "Eurocomics crowdfunding"]), "Eurocomicsss"), None);
        assert_eq!(pick_channel(&t(&["My Channel"]), "my"), Some(0));
    }

    #[tokio::test]
    async fn state_machine_without_network() {
        let dir = std::env::temp_dir().join(format!("manga-tui-tg-{}", std::process::id()));
        let tg = Telegram::new(dir.clone(), None, "Eurocomicsss".into());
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
    }
}
