---
type: "Reference"
title: "Architecture"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T13:26:48.024Z
sources:
  - id: openwiki-source-8fb4609cef6e3bffc73c48ee
    resource: repo://src-tauri/src/lib.rs
  - id: openwiki-source-652603277079d6956e63bb75
    resource: repo://src-tauri/src/settings.rs
generated: { by: "omp", at: "2026-12-01T13:26:48.024Z" }
---

# Architecture

ZorraManga is a Tauri 2 desktop app. The backend is Rust (`src-tauri/src`, crate `zorramanga`, lib `zorramanga_lib`). The frontend is plain HTML/CSS/JS in `ui/` with no build step (`frontendDist` is `../ui`).

## Backend modules

Declared in `src-tauri/src/lib.rs`:

| Module | Role |
|---|---|
| `anilist`, `home` | Search and home feed. See [metadata](metadata.md). |
| `metadata/` | Merged per-field metadata from several providers. See [metadata](metadata.md). |
| `sources/` | `Source` trait and per-site implementations. See [sources](sources.md). |
| `download`, `archive`, `comicinfo`, `kobo`, `timing` | Job runner and file output. See [download pipeline](download-pipeline.md). |
| `telegram` | MTProto session for Eurocomics. See [telegram](telegram-eurocomics.md). |
| `settings`, `model` | Settings persistence and shared types. |
| `http` | Shared `reqwest` client and request helpers. |
| `update` | Self-update. See [release and CI](release-and-ci.md). |

Errors are plain user-readable strings: `model::Res<T> = Result<T, String>`.

## AppState

`AppState` (lib.rs) is created in the Tauri `setup` hook and holds: the HTTP client, `metadata::Providers`, the `HomeCache`, the `Telegram` handle, the `Eurocomics` source, `RwLock<Settings>` plus its file path, a `jobs` map of job id to cancel flag (`Arc<AtomicBool>`), an atomic job counter, and pending update state.

Settings load from `settings.json` in the app config dir. A missing or unreadable file falls back to defaults (`settings::defaults`: output `<Downloads>/ZorraManga`, device `clara`, grayscale and split spreads on, language `en`, `showAdult` and `hideEcchi` off). On first run after the identifier change (`dev.zen.manga-tui` to `dev.zen.zorramanga`) old config files are copied once (`migrate_old_config`). `Settings::normalize` trims and dedupes Telegram chat names and migrates the legacy single `telegram_channel`.

## Command surface

Registered with `generate_handler!` in `run()`:

- Discovery: `search_manga`, `home_feed`, `get_metadata`
- Sources: `find_sources`, `list_chapters`
- Downloads: `start_download`, `cancel_download`
- Device and files: `list_devices`, `pick_folder`
- Telegram: `tg_status`, `tg_set_credentials`, `tg_send_code`, `tg_submit_code`, `tg_submit_password`, `tg_logout`
- Settings: `get_settings`, `set_settings`
- Updates: `check_update`, `install_update`, `app_version`

Serde types use camelCase (`Manga`, `Chapter`, `SourceMatch`, `Settings`, `Progress`).

## Frontend IPC

`ui/api.js` exposes `invoke`, `listen`, `openExternal`. If `window.__TAURI__` exists it calls the Tauri core; otherwise it dynamically imports `ui/mock.js`, a fake backend with the same command contract and generated SVG covers, so the UI runs in a plain browser. Download progress arrives on the `download-progress` event (`model::Progress`: `jobId`, `chapterId`, `state`, `done`, `total`, optional bytes/unit for volume downloads).

## Main flow

```mermaid
flowchart LR
  A[search_manga: AniList] --> B[find_sources]
  B --> C[list_chapters]
  C --> D[start_download]
  D --> E[download::run]
  E --> F[.cbz + ComicInfo.xml]
```

1. `search_manga` queries AniList (empty query returns an empty page).
2. `find_sources` builds the configured source list (`sources::all`) and searches all of them concurrently with `join_all`. Each source gets its own timeout (6 s for `eurocomics` and `suwayomi`, 4 s others); a timeout becomes an error string for that source only. Errors surface only when no source returned any match. Candidate titles: Spanish/merged title first, then AniList titles and Latin-script synonyms. Eurocomics and Suwayomi use up to 8 Latin titles from the shared AniList details request.
3. `list_chapters` fetches chapters from the chosen source and sorts them numerically (`sources::sort_chapters`).
4. `start_download` validates a non-empty output dir, applies per-download language and "pack into one book" overrides, registers a cancel flag, emits `queued` for each chapter, then spawns the job. Metadata is fetched once per job with a 90 s timeout, falling back to AniList search data (`metadata::from_manga`).
