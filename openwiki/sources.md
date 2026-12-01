---
type: "Reference"
title: "Manga sources"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T13:26:48.024Z
sources:
  - id: openwiki-source-0f57af01c23ec990a774aedf
    resource: repo://src-tauri/src/http.rs
  - id: openwiki-source-3df062643b5ccaeb5c5a08e6
    resource: repo://src-tauri/src/sources/mod.rs
  - id: openwiki-source-d26e968c296b624e8e6f8232
    resource: repo://src-tauri/src/sources/weebcentral.rs
generated: { by: "omp", at: "2026-12-01T13:26:48.024Z" }
---

# Manga sources

All sources implement the `Source` trait in `src-tauri/src/sources/mod.rs`.

| Method | Meaning |
|---|---|
| `id()` | Stable source id used by the UI and `get()` |
| `search(titles, lang)` | `titles[0]` is the main title, the rest alternates; returns `SourceMatch` list |
| `chapters(source_id, lang)` | Chapters in any order; callers use `sort_chapters` |
| `pages(chapter_id)` | Absolute image URLs in reading order |
| `referer()` | Site URL sent as `Referer` on page requests (default `None`) |
| `volume_based()` | Chapters are whole volumes delivered as one archive (default `false`) |
| `fetch_archive(...)` | Download a volume archive with resume; `Ok(false)` = cancelled |

## Active source list

`sources::all(client, settings, eurocomics)` builds the list on each call:

- Always: `mangadex`, `mangapill`, `weebcentral`, `mangakatana`, `leercapitulo`, `mangaoni`, and `eurocomics`.
- Madara-theme sites from `madara::SITES` (currently `mangaread`, en).
- MangaStream-theme sites from `mangastream::SITES` (currently `sushiscan`, fr).
- `bato` only if `batoUrl` is set. Its public domains are closed, so the code is unverified against a live mirror (see header of `sources/bato.rs`).
- `suwayomi` only if `suwayomiUrl` is set.

`sources::get` looks a source up by id; unknown ids error, with specific messages for unconfigured `suwayomi` and `bato`.

## Families

- **MangaDex** (`mangadex.rs`): JSON API at `https://api.mangadex.org`. Search lists every language, wanted language first; chapter counts come from the feed; pages use the at-home server response. `parse_recent` also feeds the home page.
- **Scraped HTML** (`mangapill`, `weebcentral`, `mangakatana`, `leercapitulo`, `mangaoni`): use `scraper` selectors with shared helpers in `html.rs`. `mangaoni` decodes a base64 page list.
- `weebcentral` spaces page-list requests at least 600 ms apart (`PAGES_SPACING`) because parallel downloads triggered HTTP 429.
- **Madara** (`madara.rs`) and **MangaStream** (`mangastream.rs`): one implementation for every site on that WordPress theme; add a site by adding a `(id, base, lang)` tuple to `SITES`. MangaStream pages come from a `ts_reader.run({...})` script.
- **Suwayomi** (`suwayomi.rs`): GraphQL bridge at `{url}/api/graphql`; one match per (extension, language) source that has the series. Basic-auth credentials go in the URL.
- **Eurocomics** (`eurocomics/`): Telegram volume files. See [Telegram and Eurocomics](telegram-eurocomics.md).

## HTTP behavior

`http.rs`: client UA `zorramanga/0.1`, 40 s timeout. `send` tries up to 5 times, retrying 429 (honoring `Retry-After`, capped at 30 s), 5xx and network errors. `get_text` and `get_bytes` with a referer use a browser User-Agent because scraped sites reject the default one. The referer is always sent with a trailing slash.

## Search orchestration

`find_sources` in `lib.rs` searches every configured source concurrently with per-source timeouts (see [architecture](architecture.md)). A failing source does not hide the others.

## Adding a source

Implement `Source`, register it in `sources::all`, add fixture-based parser tests (tests live beside parsers and use fixtures), and extend `live_scraped` (an `#[ignore]` network test; run with `Q=<title> cargo test live_scraped -- --ignored --nocapture`).
