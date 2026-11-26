mod anilist;
mod comicinfo;
mod download;
mod http;
mod kobo;
mod metadata;
mod model;
mod settings;
mod sources;

use futures_util::future::join_all;
use model::{Chapter, Manga, Res, SearchPage, Settings, SourceMatch};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

struct AppState {
    http: reqwest::Client,
    metadata: metadata::Providers,
    settings: RwLock<Settings>,
    settings_path: PathBuf,
    jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
    seq: AtomicU64,
}

impl AppState {
    fn settings(&self) -> Settings {
        self.settings.read().expect("settings lock").clone()
    }
}

#[tauri::command]
async fn search_manga(state: State<'_, AppState>, query: String, page: u32) -> Res<SearchPage> {
    if query.trim().is_empty() {
        return Ok(SearchPage { items: vec![], has_next: false });
    }
    anilist::search(&state.http, query.trim(), page).await
}

#[tauri::command]
async fn find_sources(state: State<'_, AppState>, manga: Manga) -> Res<Vec<SourceMatch>> {
    let s = state.settings();
    let srcs = sources::all(&state.http, &s);
    let results = join_all(srcs.iter().map(|x| x.search(&manga.title, &s.lang))).await;
    let (mut out, mut errs) = (Vec::new(), Vec::new());
    for r in results {
        match r {
            Ok(v) => out.extend(v),
            Err(e) => errs.push(e),
        }
    }
    if out.is_empty() && !errs.is_empty() {
        return Err(errs.join("\n"));
    }
    Ok(out)
}

#[tauri::command]
async fn list_chapters(state: State<'_, AppState>, source: String, source_id: String, lang: Option<String>) -> Res<Vec<Chapter>> {
    let s = state.settings();
    let src = sources::get(&state.http, &s, &source)?;
    let mut v = src.chapters(&source_id, lang.as_deref().unwrap_or(&s.lang)).await?;
    sources::sort_chapters(&mut v);
    Ok(v)
}

#[tauri::command]
async fn get_metadata(state: State<'_, AppState>, manga: Manga, lang: Option<String>) -> Res<metadata::Metadata> {
    let s = state.settings();
    Ok(state.metadata.get(&manga, lang.as_deref().unwrap_or(&s.lang), s.prefer_listado_manga).await)
}

#[tauri::command]
async fn start_download(app: tauri::AppHandle, state: State<'_, AppState>, manga: Manga, source: String, source_id: String, chapter_ids: Vec<String>) -> Res<String> {
    let settings = state.settings();
    if settings.output_dir.trim().is_empty() {
        return Err("Set an output folder in Settings before downloading.".into());
    }
    let src = sources::get(&state.http, &settings, &source)?;
    let id = format!("job-{}", state.seq.fetch_add(1, Ordering::Relaxed) + 1);
    let cancel = Arc::new(AtomicBool::new(false));
    state.jobs.lock().expect("jobs lock").insert(id.clone(), cancel.clone());
    let emit = {
        let app = app.clone();
        move |p: model::Progress| {
            let _ = app.emit("download-progress", p);
        }
    };
    for c in &chapter_ids {
        emit(model::Progress { job_id: id.clone(), chapter_id: c.clone(), state: "queued", done: 0, total: 0, path: None, error: None });
    }
    let http = state.http.clone();
    let done_id = id.clone();
    let job_id = id.clone();
    tauri::async_runtime::spawn(async move {
        // Once per job; slow or failing providers degrade to the AniList search data.
        let st = app.state::<AppState>();
        let meta = tokio::time::timeout(std::time::Duration::from_secs(90), st.metadata.get(&manga, &settings.lang, settings.prefer_listado_manga))
            .await
            .unwrap_or_else(|_| metadata::from_manga(&manga));
        let job = download::Job { id: job_id, meta, source_id, chapter_ids, settings, cancel };
        download::run(job, src, http, emit).await;
        app.state::<AppState>().jobs.lock().expect("jobs lock").remove(&done_id);
    });
    Ok(id)
}

#[tauri::command]
fn cancel_download(state: State<'_, AppState>, job_id: String) {
    if let Some(f) = state.jobs.lock().expect("jobs lock").get(&job_id) {
        f.store(true, Ordering::Relaxed);
    }
}

/// Native folder picker for the output directory; `None` when cancelled.
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> Option<String> {
    let dir = app.dialog().file().blocking_pick_folder()?;
    dir.into_path().ok().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn list_devices() -> Vec<kobo::DeviceInfo> {
    kobo::device_infos()
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings()
}

#[tauri::command]
fn set_settings(state: State<'_, AppState>, settings: Settings) -> Res<()> {
    settings::save(&state.settings_path, &settings)?;
    *state.settings.write().expect("settings lock") = settings;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dl = app.path().download_dir().unwrap_or_else(|_| PathBuf::from("."));
            let path = app.path().app_config_dir()?.join("settings.json");
            let s = settings::load(&path, settings::defaults(&dl));
            let client = http::client();
            app.manage(AppState {
                metadata: metadata::Providers::new(client.clone(), app.path().app_cache_dir()?),
                http: client,
                settings: RwLock::new(s),
                settings_path: path,
                jobs: Mutex::new(HashMap::new()),
                seq: AtomicU64::new(0),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search_manga,
            find_sources,
            list_chapters,
            get_metadata,
            start_download,
            cancel_download,
            list_devices,
            pick_folder,
            get_settings,
            set_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running manga-tui");
}

#[cfg(test)]
mod live {
    //! Network smoke tests: `cargo test -- --ignored`.
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn anilist_and_mangadex_search() {
        let c = http::client();
        let p = anilist::search(&c, "berserk", 1).await.unwrap();
        assert!(p.items.iter().any(|m| m.title.to_lowercase().contains("berserk")));
        let md = sources::all(&c, &settings::defaults(std::path::Path::new("/tmp")));
        let md = md.iter().find(|s| s.id() == "mangadex").unwrap();
        let hits = md.search("Berserk", "en").await.unwrap();
        assert!(!hits.is_empty());
        let mut ch = md.chapters(&hits[0].source_id, "en").await.unwrap();
        sources::sort_chapters(&mut ch);
        assert!(!ch.is_empty());
        assert!(!md.pages(&ch[0].id).await.unwrap().is_empty());
    }
}
