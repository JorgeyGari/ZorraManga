# ZorraManga

ZorraManga is a desktop app for downloading manga. It searches a series on AniList, finds it on MangaDex, Suwayomi and other sources, and saves chapters as `.cbz` files with `ComicInfo.xml`. The files can be optimized for Kobo e-readers (grayscale, split spreads, crop margins, resize to screen, JPEG).

## Download

Get the installer for your system from the Releases page of this repository on GitHub:

- **Windows**: the `.exe` or `.msi` installer.
- **Linux**: the `.AppImage` or the `.deb` package. The AppImage needs `webkit2gtk-4.1` installed on your system.

## Updates

Major versions prompt you to update; minor/patch updates are opt-in in Settings.

## Optional: Telegram source

The Eurocomics source needs your own Telegram account. It is off until you add your keys. See [docs/TELEGRAM.md](docs/TELEGRAM.md). The app works fully without it.

## Development

Files land in `<outputDir>/<Series>/<Series> - Ch 012.cbz`.

### Run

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
cargo clippy --all-targets -- -D warnings
```

### Commands (Tauri)

`search_manga`, `home_feed`, `find_sources`, `list_chapters`, `get_metadata`, `start_download`, `cancel_download`, `list_devices`, `pick_folder`, `get_settings`, `set_settings`, `tg_status`, `tg_set_credentials`, `tg_send_code`, `tg_submit_code`, `tg_submit_password`, `tg_logout`; event `download-progress`.

`home_feed() -> { popular: [Manga], recent: [Manga], recentLabel: String }`: `popular` is AniList trending; `recent` is MangaDex's `order[updatedAt]=desc` feed (cover art included), falling back to AniList `UPDATED_AT_DESC`. `recentLabel` says which row is shown: "Recently added/updated in the sources" or "Recently updated on AniList". It does not scan `outputDir`. Telegram is not used for this row (server-side newest-post lookup would need a full channel scan). One request per row, 10 s cap, cached 10 minutes, never fails (empty rows).

### Layout

- `ui/` frontend, served as-is (`withGlobalTauri`).
- `src-tauri/src/`: `anilist.rs` metadata, `sources/` (one `Source` trait; `mangadex`, `bato`, `eurocomics`, `suwayomi`, scraped `mangapill`, `weebcentral`, `mangakatana`, `leercapitulo`, `mangaoni`, `madara`, `mangastream`),
  `kobo.rs` device table + image pipeline, `comicinfo.rs`, `download.rs` job runner, `settings.rs`.
- Settings: `settings.json` in the OS app config dir (Settings screen edits it). The Telegram API hash is stored there in plain text.

### Settings

Edited in the app (gear icon), stored as `settings.json` in the app config dir.

| Field | Meaning |
|---|---|
| `outputDir` | Root folder; files go to `<outputDir>/<Series>/` (folder picker in the UI) |
| `device` | Kobo profile id (`nia`, `clara`, `libra`, `elipsa`, `sage`); empty = pages untouched |
| `grayscale`, `splitSpreads`, `cropMargins` | Kobo image options |
| `rtl` | Reading direction override: `true`/`false`, or `null` (default) = automatic per series (Japanese / ListadoManga "Oriental" = right-to-left, KR/CN = left-to-right, unknown = right-to-left). Drives `Manga=YesAndRightToLeft` and which half of a split spread comes first |
| `lang` | Chapter / metadata language (`en`, `es`, ...) |
| `preferListadoManga` | Spanish downloads use ListadoManga data first (default true) |
| `suwayomiUrl`, `batoUrl` | Optional source endpoints; empty = source disabled (MangaDex and the scraped sources are always on; Bato only runs with a live mirror) |
| `telegramApiId`, `telegramApiHash` | Your Telegram API credentials (see [docs/TELEGRAM.md](docs/TELEGRAM.md)). Written by the *Telegram* section, kept when other settings are saved |
| `telegramChannels` | Exact titles of the Telegram chats to search (default `["Eurocomicsss", "Junior"]`; case-insensitive, whitespace collapsed). Alias: a name starting with `eurocomics` that matches no chat exactly may match one containing `eurocomics`, never the `+` films chat or the crowdfunding group (add that group by its exact title if you want it). The older single `telegramChannel` is still read from old files and migrated |

### Sources

- **MangaDex**: official REST API, `Retry-After` honoured on 429. `find_sources` returns one match per language the series is translated into (same `sourceId`); the UI shows them as a language switch in the download panel (a dropdown above 6 languages), and `start_download(..., lang)` downloads, tags and matches metadata in the chosen language.
- **Scraped sites** (HTML, no API key; checked live against a search, a chapter list, a chapter and a page image): MangaPill, WeebCentral, MangaKatana, MangaRead (`madara.rs`, any Madara-theme site can be added to `SITES`), Sushi-Scan (French, `mangastream.rs`), and two Spanish ones: LeerCapitulo and MangaOni (its page list is base64 in the reader page). The source panel shows the sources that have the settings language first; the rest sit under an "Other languages" dropdown. Search results are filtered by title similarity. `Source::referer` sends the site as `Referer` (with trailing slash) for image hosts that reject hotlinking. Sites behind Cloudflare (toonily, manhwatop, ...) answer 403 to this client and are not included. A site redesign breaks its parser: `cargo test live_scraped -- --ignored --nocapture` runs the network smoke test (set `Q=<title>`).
- **Bato**: GraphQL at `<batoUrl>/ap2/`. Every known bato domain now serves a takedown page, so the source is only active when a live mirror is set in `batoUrl`. Unverified.
- **Eurocomics**: Spanish manga/comic *volumes* from the Telegram channel `Eurocomicsss` through your own Telegram account (see below).
- **Suwayomi**: set `suwayomiUrl` (e.g. `http://localhost:4567`) to reuse Tachiyomi extensions through Suwayomi-Server (checked against a live server). Suwayomi lists one source per extension *and language*, so `find_sources` returns one match per source with chapters in your language, its regional variants (`es-419`), English and multi-language (`all`) sources: `{ title: "MangaDex via Suwayomi", lang: "es", chapterCount: 12 }`. At most 8 sources, 4 at a time, 4 s each (5 s in total). A source that knows the series but has no chapters in its language is skipped. `list_chapters` uses the match's language and drops chapters clearly tagged with another language (`[EN]`, `(Spanish)` in the title or scanlator).

### Eurocomics internals

Setup and the user steps for Eurocomics are in [docs/TELEGRAM.md](docs/TELEGRAM.md).

How it works: every configured chat is searched concurrently (`messages.search`) with one short query first (hyphens count as spaces: `Akane-banashi` -> `akane`), then `akane banashi` and the hashtag form `#AkaneBanashi` only if no file of the series matched; a truncated result is widened (50, then 200 messages) before giving up; results are merged across chats and each volume is labelled with its chat, e.g. `(Junior)`; file names such as `Shigurui - Tomo 13 (Eurocomiccs).cbz` or `Salaryman Z 05 Panini Manga [Taiga & Eurocomicss].cbr` are parsed into series/volume/publisher and matched to your manga by title tokens; the caption post (`#Hayate mayordomo de combate 1 #Primicia`) is used when the file name is poor. Downloads use 512 KB parts, resume and retry 3 times, and wait on Telegram flood limits.

Archives are detected by magic bytes, not extension. Only images are kept (no `__MACOSX`, dotfiles, `Thumbs.db` or existing `ComicInfo.xml`), pages are naturally sorted, optimized for the chosen Kobo device and rewritten as a clean CBZ with full `ComicInfo.xml`.


#### Kobo naming

Stock Kobo firmware shows the *file name* as the title and ignores `ComicInfo.xml`; Calibre, Komga, Kavita and KOReader read it. So volumes are named `<Series> - Vol 03.cbz`, page 1 is the real cover, `ComicInfo.xml` carries both `<Number>` and `<Volume>`, and `cover.jpg` sits beside the volumes. Other sources keep chapter names (`<Series> Vol 3 - Ch 003.cbz`).

### Notes

- Kobo screen sizes come from KCC's device table; verify on new models. Device id not in the table = pages kept untouched.
- Output is one CBZ per chapter (no volume bundling yet).

### Metadata

`get_metadata` merges providers per field: ListadoManga (Spanish editions; used first when the download language is `es` and `preferListadoManga` is on) > AniList > MyAnimeList (Jikan).
Each field records its provider in `fieldSources`. The ListadoManga title index is cached 7 days in the app cache dir.
ISBNs per volume come best-effort from OpenLibrary, then Google Books (30-day cache). Downloads write a full `ComicInfo.xml` per chapter and `cover.jpg` in the series folder.

## Releasing

Maintainer notes.

1. Bump `version` in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` (same value; follow semver, a major bump prompts every user to update).
2. Commit, then tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`. The `Release` workflow builds the AppImage, deb, NSIS and MSI bundles and publishes them with `latest.json` to a GitHub Release.

Release gates (the `verify` job fails the release before anything is built):

- The tag must equal `version` in both `Cargo.toml` and `tauri.conf.json`.
- A major bump (X greater than the previous `v*` tag's major) needs `docs/releases/vX.Y.Z.md`; its text becomes the release body.
- `cargo test`, clippy (`-D warnings`) and the `TAURI_SIGNING_PRIVATE_KEY` secret must pass/exist.
- The release is built as a draft. `check-release` verifies `latest.json` (version, signed `linux-x86_64` and `windows-x86_64`) and only then publishes it, so users never see a half-built release.

The updater artifacts are signed. Set the repo secret once (the key has no password, so `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` is left unset; GitHub rejects empty secrets, and the workflow then passes an empty password):

```sh
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/zorramanga.key
```

If you ever regenerate the key with a password, also run `gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

The private key lives at `~/.tauri/zorramanga.key` (never in the repo); only the public key is in `tauri.conf.json`. Back it up somewhere safe: if it is lost, no installed client can verify a new update and users must reinstall by hand.
