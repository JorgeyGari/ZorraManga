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
cargo test -- --ignored   # live smoke tests: AniList, MangaDex, ListadoManga, Jikan, ISBN lookup
cargo clippy --all-targets
```

## Layout

- `ui/` frontend, served as-is (`withGlobalTauri`).
- `src-tauri/src/`: `anilist.rs` metadata, `sources/` (one `Source` trait; `mangadex`, `bato`, `eurocomics`, `suwayomi`),
  `kobo.rs` device table + image pipeline, `comicinfo.rs`, `download.rs` job runner, `settings.rs`.
- Settings: `settings.json` in the OS app config dir (Settings screen edits it).

## Settings

Edited in the app (gear icon), stored as `settings.json` in the app config dir.

| Field | Meaning |
|---|---|
| `outputDir` | Root folder; files go to `<outputDir>/<Series>/` (folder picker in the UI) |
| `device` | Kobo profile id (`nia`, `clara`, `libra`, `elipsa`, `sage`); empty = pages untouched |
| `grayscale`, `splitSpreads`, `cropMargins` | Kobo image options |
| `rtl` | Right-to-left: `Manga=YesAndRightToLeft`, spreads split right page first |
| `lang` | Chapter / metadata language (`en`, `es`, ...) |
| `preferListadoManga` | Spanish downloads use ListadoManga data first (default true) |
| `eurocomicsUrl`, `suwayomiUrl`, `batoUrl` | Optional source endpoints; empty = source disabled (MangaDex always on, Bato needs a live mirror) |

## Sources

- **MangaDex**: official REST API, `Retry-After` honoured on 429.
- **Bato**: GraphQL at `<batoUrl>/ap2/`. The bato.to domains are currently shut down; set a live mirror in `batoUrl`. Unverified.
- **Eurocomics**: set `eurocomicsUrl` to your own service (e.g. the Telegram 'Las Cositas' indexer) exposing three JSON routes (`sources/eurocomics.rs`):
  - `GET {base}/search?q=<title>&lang=<iso>` -> `[{"id","title","lang","chapterCount"?,"url"?}]`
  - `GET {base}/chapters?id=<id>&lang=<iso>` -> `[{"id","number","volume"?,"title"?,"pages"?}]`
  - `GET {base}/pages?chapter=<id>` -> `["image url (absolute, or relative to base)", ...]`
- **Suwayomi**: set `suwayomiUrl` (e.g. `http://localhost:4567`) to reuse Tachiyomi extensions through Suwayomi-Server. Unverified.

## Notes

- Kobo screen sizes come from KCC's device table; verify on new models. Device id not in the table = pages kept untouched.
- Output is one CBZ per chapter (no volume bundling yet).

## Metadata

`get_metadata` merges providers per field: ListadoManga (Spanish editions; used first when the download language is `es` and `preferListadoManga` is on) > AniList > MyAnimeList (Jikan).
Each field records its provider in `fieldSources`. The ListadoManga title index is cached 7 days in the app cache dir.
ISBNs per volume come best-effort from OpenLibrary, then Google Books (30-day cache). Downloads write a full `ComicInfo.xml` per chapter and `cover.jpg` in the series folder.
