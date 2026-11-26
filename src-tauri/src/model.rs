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
    pub rtl: bool,
    pub lang: String,
    pub eurocomics_url: Option<String>,
    pub suwayomi_url: Option<String>,
    /// Bato mirror base URL; the bato.to domains were shut down, so this must point at a live mirror.
    #[serde(default)]
    pub bato_url: Option<String>,
    /// Spanish downloads take ListadoManga data before AniList/MyAnimeList.
    #[serde(default = "yes")]
    pub prefer_listado_manga: bool,
}

fn yes() -> bool {
    true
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
}
