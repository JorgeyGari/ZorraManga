# manga-tui

Tauri 2 desktop app: search manga on AniList, find it on MangaDex / Bato / Eurocomics / Suwayomi,
download chapters as `.cbz` with `ComicInfo.xml`, optionally optimized for Kobo e-readers
(grayscale, split spreads, crop margins, resize to screen, JPEG).

Files land in `<outputDir>/<Series>/<Series> - Ch 012.cbz`.

## Run

Linux system packages (Debian/Ubuntu names; Arch: `webkit2gtk-4.1 gtk3 librsvg`):

```
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev build-essential pkg-config
cargo install tauri-cli --version "^2"
```

```
cargo tauri dev      # run (frontend is plain HTML/CSS/JS in ui/, no build step)
cargo tauri build    # bundle
cargo test           # unit tests, no network
cargo test -- --ignored   # live AniList + MangaDex smoke test
```

## Layout

- `ui/` frontend, served as-is (`withGlobalTauri`).
- `src-tauri/src/`: `anilist.rs` metadata, `sources/` (one `Source` trait; `mangadex`, `bato`, `eurocomics`, `suwayomi`),
  `kobo.rs` device table + image pipeline, `comicinfo.rs`, `download.rs` job runner, `settings.rs`.
- Settings: `settings.json` in the OS app config dir (Settings screen edits it).

## Sources

- **MangaDex**: official REST API, `Retry-After` honoured on 429.
- **Bato**: GraphQL at `<batoUrl>/ap2/`. The bato.to domains are currently shut down; set a live mirror in `batoUrl`. Unverified.
- **Eurocomics**: set `eurocomicsUrl` to a service that speaks the small JSON API documented in `sources/eurocomics.rs`.
- **Suwayomi**: set `suwayomiUrl` (e.g. `http://localhost:4567`) to reuse Tachiyomi extensions through Suwayomi-Server. Unverified.

## Notes

- Kobo screen sizes come from KCC's device table; verify on new models. Device id not in the table = pages kept untouched.
- Output is one CBZ per chapter (no volume bundling yet).

## Metadata

`get_metadata` merges providers per field: ListadoManga (Spanish editions; used first when the download language is `es` and `preferListadoManga` is on) > AniList > MyAnimeList (Jikan).
Each field records its provider in `fieldSources`. The ListadoManga title index is cached 7 days in the app cache dir.
Downloads write a full `ComicInfo.xml` per chapter and `cover.jpg` in the series folder.
