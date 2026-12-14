mod anilist;
mod archive;
mod chapters;
mod comicinfo;
mod download;
mod home;
mod http;
mod kobo;
mod metadata;
mod model;
mod settings;
mod sources;
mod telegram;
mod timing;
mod update;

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
    home: home::HomeCache,
    tg: Arc<telegram::Telegram>,
    eurocomics: sources::eurocomics::Eurocomics,
    settings: RwLock<Settings>,
    settings_path: PathBuf,
    jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
    seq: AtomicU64,
    update: update::Pending,
}

impl AppState {
    fn settings(&self) -> Settings {
        self.settings.read().expect("settings lock").clone()
    }
}

#[tauri::command]
fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Update to offer (respecting `minorUpdates`), or null. Never fails.
#[tauri::command]
async fn check_update(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<Option<update::Available>, String> {
    Ok(update::check(&app, &state.update, state.settings().minor_updates).await)
}

/// Installs the update found by `check_update` (progress on `update-progress`) and relaunches.
#[tauri::command]
async fn install_update(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<()> {
    update::install(&app, &state.update).await
}

#[tauri::command]
async fn search_manga(state: State<'_, AppState>, query: String, page: u32) -> Res<SearchPage> {
    if query.trim().is_empty() {
        return Ok(SearchPage { items: vec![], has_next: false });
    }
    anilist::search(&state.http, query.trim(), page, state.settings().show_adult, state.settings().hide_ecchi).await
}

/// Home page rows: trending manga and recent updates in the sources. Never fails (empty rows instead).
#[tauri::command]
async fn home_feed(state: State<'_, AppState>) -> Result<home::Feed, String> {
    Ok(home::feed(&state.http, &state.home, &state.settings().fav_genres).await)
}

/// Distinct candidate titles: merged (Spanish when matched) title first, then AniList titles and synonyms.
fn candidate_titles(manga: &Manga, meta: Option<&metadata::Metadata>) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut push = |t: &str| {
        let k = metadata::fuzzy::norm(t);
        if !k.is_empty() && !v.iter().any(|x| metadata::fuzzy::norm(x) == k) {
            v.push(t.trim().to_string());
        }
    };
    if let Some(m) = meta {
        push(&m.title);
    }
    push(&manga.title);
    if let Some(m) = meta {
        push(&m.title_original);
        // Latin-script synonyms only: file names are Latin
        m.alt_titles.iter().filter(|t| t.chars().all(|c| (c as u32) < 0x250)).take(6).for_each(|t| push(t));
    }
    v
}

/// Keep Latin-script titles only (file names are Latin) and cap the list.
fn candidate_titles_from(titles: Vec<String>) -> Vec<String> {
    titles.into_iter().filter(|t| t.chars().all(|c| (c as u32) < 0x250)).take(8).collect()
}

/// Per-source time budget: a slow source must not delay the others. Suwayomi searches several of its
/// sources internally (4 s each, 5 s in total) and returns whatever finished.
fn source_timeout(id: &str) -> std::time::Duration {
    std::time::Duration::from_secs(match id {
        "eurocomics" | "suwayomi" => 6,
        _ => 4,
    })
}

async fn find_sources_inner(st: &AppState, manga: Manga) -> Res<Vec<SourceMatch>> {
    let s = st.settings();
    let srcs = sources::all(&st.http, &s, &st.eurocomics);
    let basic = candidate_titles(&manga, None);
    let results = join_all(srcs.iter().map(|x| {
        let (basic, manga, s, st) = (&basic, &manga, &s, st);
        async move {
            let run = async {
                // Telegram files and Suwayomi sources use local/romaji names: AniList synonyms come from the one shared details request.
                let titles = if matches!(x.id(), "eurocomics" | "suwayomi") { candidate_titles_from(st.metadata.titles_for_sources(manga).await) } else { basic.clone() };
                x.search(&titles, &s.lang).await
            };
            tokio::time::timeout(source_timeout(x.id()), run).await.unwrap_or_else(|_| Err(format!("{} took too long and was skipped", x.id())))
        }
    }))
    .await;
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
async fn find_sources(state: State<'_, AppState>, manga: Manga) -> Res<Vec<SourceMatch>> {
    find_sources_inner(state.inner(), manga).await
}

#[tauri::command]
async fn list_chapters(state: State<'_, AppState>, source: String, source_id: String, lang: Option<String>) -> Res<Vec<Chapter>> {
    let s = state.settings();
    let src = sources::get(&state.http, &s, &state.eurocomics, &source)?;
    let mut v = src.chapters(&source_id, lang.as_deref().unwrap_or(&s.lang)).await?;
    sources::sort_chapters(&mut v);
    Ok(v)
}

#[tauri::command]
async fn get_metadata(state: State<'_, AppState>, manga: Manga, lang: Option<String>) -> Res<metadata::Metadata> {
    let s = state.settings();
    Ok(state.metadata.get_cached(&manga, lang.as_deref().unwrap_or(&s.lang), s.prefer_listado_manga).await)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri command args mirror the JS invoke payload
async fn start_download(app: tauri::AppHandle, state: State<'_, AppState>, manga: Manga, source: String, source_id: String, chapter_ids: Vec<String>, lang: Option<String>, pack: Option<bool>, infer: Option<bool>) -> Res<String> {
    let mut settings = state.settings();
    // The language picked in the download panel: chapters are listed, tagged and matched to metadata in it.
    if let Some(l) = lang.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        settings.lang = l.to_string();
    }
    // The panel's "pack into one book" choice for this download wins over the saved default.
    if let Some(p) = pack {
        settings.pack_single = p;
    }
    // The answer given for this download (or the saved one) decides whether volumes get chapter bookmarks.
    if infer.is_some() {
        settings.infer_chapters = infer;
    }
    if settings.output_dir.trim().is_empty() {
        return Err("Set an output folder in Settings before downloading.".into());
    }
    let src = sources::get(&state.http, &settings, &state.eurocomics, &source)?;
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
        emit(model::Progress::new(&id, c, "queued"));
    }
    let refs = chapters::Refs::new(sources::all(&state.http, &settings, &state.eurocomics));
    let http = state.http.clone();
    let done_id = id.clone();
    let job_id = id.clone();
    tauri::async_runtime::spawn(async move {
        // Once per job; slow or failing providers degrade to the AniList search data.
        let st = app.state::<AppState>();
        let meta = tokio::time::timeout(std::time::Duration::from_secs(90), st.metadata.get_cached(&manga, settings.lang.split('-').next().unwrap_or("en"), settings.prefer_listado_manga))
            .await
            .unwrap_or_else(|_| metadata::from_manga(&manga));
        let job = download::Job { id: job_id, meta, source_id, chapter_ids, settings, cancel, refs };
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

#[tauri::command]
async fn tg_status(state: State<'_, AppState>) -> Result<telegram::TgStatus, String> {
    Ok(state.tg.status().await)
}

#[tauri::command]
async fn tg_set_credentials(state: State<'_, AppState>, api_id: i32, api_hash: String) -> Res<()> {
    state.tg.set_credentials(api_id, api_hash.clone()).await?;
    let mut s = state.settings();
    s.telegram_api_id = Some(api_id);
    s.telegram_api_hash = Some(api_hash.trim().to_lowercase());
    settings::save(&state.settings_path, &s)?;
    *state.settings.write().expect("settings lock") = s;
    Ok(())
}

#[tauri::command]
async fn tg_send_code(state: State<'_, AppState>, phone: String) -> Res<()> {
    state.tg.send_code(phone).await
}

#[tauri::command]
async fn tg_submit_code(state: State<'_, AppState>, code: String) -> Res<()> {
    state.tg.submit_code(code).await
}

#[tauri::command]
async fn tg_submit_password(state: State<'_, AppState>, password: String) -> Res<()> {
    state.tg.submit_password(password).await
}

#[tauri::command]
async fn tg_logout(state: State<'_, AppState>) -> Res<()> {
    state.tg.logout().await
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
async fn set_settings(state: State<'_, AppState>, mut settings: Settings) -> Res<()> {
    let old = state.settings();
    // Telegram credentials are only changed through `tg_set_credentials`; a settings form must not wipe them.
    settings.telegram_api_id = old.telegram_api_id;
    settings.telegram_api_hash = old.telegram_api_hash;
    // An older form that only knows the single `telegramChannel` keeps the stored list.
    if settings.telegram_channels.iter().all(|c| c.trim().is_empty()) {
        settings.telegram_channels = old.telegram_channels;
    }
    settings.normalize();
    state.tg.set_channels(settings.telegram_channels.clone()).await;
    settings::save(&state.settings_path, &settings)?;
    *state.settings.write().expect("settings lock") = settings;
    Ok(())
}

// WebKitWebProcess segfaulted in libnvidia-eglcore (compositor thread), leaving a dead blank window.
// The DMABUF renderer is the usual trigger on NVIDIA. User can override by exporting the var.
#[cfg(target_os = "linux")]
fn work_around_webkit_gpu_crash() {
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

/// Copies files from the pre-rename config dir when the new one has no settings yet.
fn migrate_old_config(new_dir: &std::path::Path) -> std::io::Result<()> {
    if new_dir.join("settings.json").exists() {
        return Ok(());
    }
    let Some(old_dir) = new_dir.parent().map(|p| p.join("dev.zen.manga-tui")) else { return Ok(()) };
    if !old_dir.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(new_dir)?;
    for e in std::fs::read_dir(&old_dir)? {
        let e = e?;
        if e.file_type()?.is_file() {
            std::fs::copy(e.path(), new_dir.join(e.file_name()))?;
        }
    }
    Ok(())
}

pub fn run() {
    #[cfg(target_os = "linux")]
    work_around_webkit_gpu_crash();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let dl = app.path().download_dir().unwrap_or_else(|_| PathBuf::from("."));
            let config_dir = app.path().app_config_dir()?;
            // The identifier changed (dev.zen.manga-tui -> dev.zen.zorramanga): carry settings and the Telegram session over once.
            if let Err(e) = migrate_old_config(&config_dir) {
                eprintln!("Could not copy the old manga-tui settings: {e}");
            }
            let path = config_dir.join("settings.json");
            let s = settings::load(&path, settings::defaults(&dl));
            let client = http::client();
            let creds = s.telegram_api_id.zip(s.telegram_api_hash.clone());
            let tg = Arc::new(telegram::Telegram::new(config_dir, creds, s.telegram_channels.clone()));
            if s.telegram_api_id.is_some() {
                // Connect and resolve the chats now so the first search is not a cold start.
                let warm = tg.clone();
                tauri::async_runtime::spawn(async move { warm.warm_up().await });
            }
            app.manage(AppState {
                metadata: metadata::Providers::new(client.clone(), app.path().app_cache_dir()?),
                home: Default::default(),
                http: client,
                eurocomics: sources::eurocomics::Eurocomics::new(tg.clone()),
                tg,
                settings: RwLock::new(s),
                settings_path: path,
                jobs: Mutex::new(HashMap::new()),
                seq: AtomicU64::new(0),
                update: Default::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search_manga,
            home_feed,
            find_sources,
            list_chapters,
            get_metadata,
            start_download,
            cancel_download,
            list_devices,
            pick_folder,
            tg_status,
            tg_set_credentials,
            tg_send_code,
            tg_submit_code,
            tg_submit_password,
            tg_logout,
            get_settings,
            set_settings,
            check_update,
            install_update,
            app_version
        ])
        .run(tauri::generate_context!())
        .expect("error while running ZorraManga");
}

#[cfg(test)]
mod live {
    //! Network smoke tests: `cargo test -- --ignored`.
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn anilist_and_mangadex_search() {
        let c = http::client();
        let p = anilist::search(&c, "berserk", 1, false, true).await.unwrap();
        assert!(p.items.iter().any(|m| m.title.to_lowercase().contains("berserk")));
        let md = sources::all(&c, &settings::defaults(std::path::Path::new("/tmp")), &sources::eurocomics::Eurocomics::new(Arc::new(telegram::Telegram::new(std::env::temp_dir(), None, vec![]))));
        let md = md.iter().find(|s| s.id() == "mangadex").unwrap();
        let hits = md.search(&["Berserk".to_string()], "en").await.unwrap();
        assert!(!hits.is_empty());
        let mut ch = md.chapters(&hits[0].source_id, "en").await.unwrap();
        sources::sort_chapters(&mut ch);
        assert!(!ch.is_empty());
        assert!(!md.pages(&ch[0].id).await.unwrap().is_empty());
    }
}
