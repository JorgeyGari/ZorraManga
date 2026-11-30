//! Self-update via tauri-plugin-updater. Only new major versions are offered unless `minorUpdates` is on.
use crate::model::Res;
use semver::Version;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

/// `Some(is_major)` when `new` should be offered over `current`; `None` = stay quiet.
/// Pre-releases are never offered (stable channel).
pub fn decide(current: &Version, new: &Version, minor_updates: bool) -> Option<bool> {
    if new <= current || !new.pre.is_empty() {
        return None;
    }
    let major = new.major > current.major;
    (major || minor_updates).then_some(major)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub version: String,
    pub notes: Option<String>,
    pub major: bool,
    /// Cannot self-update (Linux install that is not an AppImage): the UI opens the release page instead.
    pub manual: bool,
}

#[derive(Default)]
pub struct Pending(pub tokio::sync::Mutex<Option<Update>>);

/// Errors (offline, no release yet) are swallowed: the check is best effort.
pub async fn check(app: &AppHandle, pending: &Pending, minor_updates: bool) -> Option<Available> {
    let update = app.updater().ok()?.check().await.ok()??;
    let current = Version::parse(env!("CARGO_PKG_VERSION")).ok()?;
    let major = decide(&current, &Version::parse(&update.version).ok()?, minor_updates)?;
    let out = Available {
        version: update.version.clone(),
        notes: update.body.clone(),
        major,
        manual: cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_none(),
    };
    *pending.0.lock().await = Some(update);
    Some(out)
}

#[derive(Clone, Serialize)]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
}

/// Downloads and installs the update found by `check`, emitting `update-progress`, then relaunches.
pub async fn install(app: &AppHandle, pending: &Pending) -> Res<()> {
    let update = pending.0.lock().await.take().ok_or("No update available. Check again")?;
    let mut downloaded = 0u64;
    update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk as u64;
                app.emit("update-progress", UpdateProgress { downloaded, total }).ok();
            },
            || {},
        )
        .await
        .map_err(|e| format!("Update failed: {e}"))?;
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn major_always_minor_only_when_opted_in() {
        let v = |s: &str| Version::parse(s).unwrap();
        let cur = v("1.4.0");
        assert_eq!(decide(&cur, &v("2.0.0"), false), Some(true));
        assert_eq!(decide(&cur, &v("1.5.0"), false), None);
        assert_eq!(decide(&cur, &v("1.4.1"), true), Some(false));
        assert_eq!(decide(&cur, &v("1.5.0"), true), Some(false));
        assert_eq!(decide(&cur, &v("1.4.0"), true), None);
        assert_eq!(decide(&cur, &v("1.3.9"), true), None);
        assert_eq!(decide(&cur, &v("2.0.0-beta.1"), true), None);
        assert_eq!(decide(&v("1.4.0-rc.1"), &v("1.4.0"), true), Some(false));
    }
}
