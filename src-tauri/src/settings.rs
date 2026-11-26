use crate::model::{Res, Settings};
use std::path::Path;

pub fn defaults(download_dir: &Path) -> Settings {
    Settings {
        output_dir: download_dir.join("manga-tui").to_string_lossy().into_owned(),
        device: "clara".into(),
        grayscale: true,
        split_spreads: true,
        crop_margins: false,
        rtl: None,
        lang: "en".into(),
        suwayomi_url: None,
        bato_url: None,
        prefer_listado_manga: true,
        telegram_api_id: None,
        telegram_api_hash: None,
        telegram_channel: crate::model::default_channel(),
    }
}

/// Missing or unreadable file falls back to defaults (first run).
pub fn load(path: &Path, fallback: Settings) -> Settings {
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(fallback)
}

pub fn save(path: &Path, s: &Settings) -> Res<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create config folder {}: {e}", dir.display()))?;
    }
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("Cannot save settings to {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_camel_case() {
        let dir = std::env::temp_dir().join(format!("manga-tui-test-{}", std::process::id()));
        let p = dir.join("settings.json");
        let mut s = defaults(Path::new("/tmp"));
        s.suwayomi_url = Some("http://x".into());
        save(&p, &s).unwrap();
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(raw.contains("\"outputDir\"") && raw.contains("\"suwayomiUrl\""));
        assert_eq!(load(&p, defaults(Path::new("/nope"))), s);
        // settings sent by a frontend that does not know `batoUrl` still parse
        let mut old: serde_json::Value = serde_json::from_str(&raw).unwrap();
        old.as_object_mut().unwrap().remove("batoUrl");
        old.as_object_mut().unwrap().remove("preferListadoManga");
        assert!(serde_json::from_value::<Settings>(old).unwrap().prefer_listado_manga);
        std::fs::remove_dir_all(dir).ok();
    }
}
