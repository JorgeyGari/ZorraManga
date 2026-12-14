use serde::{Deserialize, Serialize};

/// Result type used everywhere: errors are plain, user-readable strings.
pub type Res<T> = Result<T, String>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Manga {
    pub id: u64,
    pub title: String,
    pub title_native: Option<String>,
    pub cover_url: String,
    pub banner_url: Option<String>,
    pub year: Option<u32>,
    pub status: String,
    pub chapters: Option<u32>,
    pub volumes: Option<u32>,
    pub description: String,
    pub genres: Vec<String>,
    pub score: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub items: Vec<Manga>,
    pub has_next: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceMatch {
    pub source: String,
    pub source_id: String,
    pub title: String,
    pub lang: String,
    pub chapter_count: Option<u32>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub id: String,
    pub number: String,
    pub volume: Option<String>,
    pub title: Option<String>,
    pub pages: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub output_dir: String,
    /// Device profile id (see `list_devices`); empty or unknown = keep pages untouched.
    pub device: String,
    pub grayscale: bool,
    pub split_spreads: bool,
    pub crop_margins: bool,
    /// Reading direction override: `None` = automatic from the series metadata (Japanese manga = right-to-left).
    #[serde(default)]
    pub rtl: Option<bool>,
    pub lang: String,
    pub suwayomi_url: Option<String>,
    /// Bato mirror base URL; the bato.to domains were shut down, so this must point at a live mirror.
    #[serde(default)]
    pub bato_url: Option<String>,
    /// From my.telegram.org. Written only by `tg_set_credentials`; `set_settings` keeps the stored values.
    #[serde(default)]
    pub telegram_api_id: Option<i32>,
    #[serde(default)]
    pub telegram_api_hash: Option<String>,
    /// Dialog titles of the Eurocomics chats (exact match, case-insensitive). Empty = default list.
    #[serde(default)]
    pub telegram_channels: Vec<String>,
    /// Single-chat setting of older versions: read from old files and migrated by `normalize`, never written.
    #[serde(default, skip_serializing)]
    pub telegram_channel: Option<String>,
    /// Spanish downloads take ListadoManga data before AniList/MyAnimeList.
    #[serde(default = "yes")]
    pub prefer_listado_manga: bool,
    /// Page-based downloads: put all selected chapters into one `.cbz` instead of one file per chapter.
    #[serde(default)]
    pub pack_single: bool,
    /// Also offer same-major (minor/patch) updates; by default only new major versions are offered.
    #[serde(default)]
    pub minor_updates: bool,
    /// Show 18+ manga in search. Off until the user opts in.
    #[serde(default)]
    pub show_adult: bool,
    /// Hide Ecchi-tagged manga in search, even when 18+ is shown.
    #[serde(default)]
    pub hide_ecchi: bool,
    /// Genres picked in first setup; they get the home shelves. Empty = default genres.
    #[serde(default)]
    pub fav_genres: Vec<String>,
    /// Look for the chapter starts of volumes that come without a table of contents (see `chapters.rs`).
    /// `None` = the UI asks before each such download; unanswered counts as no.
    #[serde(default)]
    pub infer_chapters: Option<bool>,
}

fn yes() -> bool {
    true
}

pub fn default_channels() -> Vec<String> {
    vec!["Eurocomicss".into(), "Junior".into()]
}

impl Settings {
    /// Trim and dedupe `telegram_channels`; fill it from the legacy `telegram_channel` or the defaults.
    /// The old default (`Eurocomicsss` alone) migrates to the full default list.
    pub fn normalize(&mut self) {
        let mut seen: Vec<String> = Vec::new();
        for c in std::mem::take(&mut self.telegram_channels) {
            let c = c.split_whitespace().collect::<Vec<_>>().join(" ");
            if !c.is_empty() && !seen.iter().any(|s| s.eq_ignore_ascii_case(&c)) {
                seen.push(c);
            }
        }
        if seen.is_empty() {
            seen = match self.telegram_channel.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                Some(c) if !["Eurocomicsss", "Eurocomicss"].iter().any(|o| c.eq_ignore_ascii_case(o)) => vec![c.to_string()],
                _ => default_channels(),
            };
        }
        self.telegram_channels = seen;
        self.telegram_channel = None;
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub job_id: String,
    pub chapter_id: String,
    pub state: &'static str,
    pub done: u32,
    pub total: u32,
    pub path: Option<String>,
    pub error: Option<String>,
    /// Bytes received / expected while a volume file is downloading. Absent for page-based sources.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    /// What `done`/`total` count: `"pages"` (default) or `"percent"` while a volume file downloads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<&'static str>,
}

impl Progress {
    pub fn new(job_id: &str, chapter_id: &str, state: &'static str) -> Self {
        Self { job_id: job_id.into(), chapter_id: chapter_id.into(), state, done: 0, total: 0, path: None, error: None, bytes: None, total_bytes: None, unit: None }
    }
}
