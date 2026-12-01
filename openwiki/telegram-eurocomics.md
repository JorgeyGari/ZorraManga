---
type: "Reference"
title: "Telegram and Eurocomics"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T07:53:58.115Z
sources:
  - id: openwiki-source-51a6b89ca424de8ec0fb9935
    resource: repo://src-tauri/src/sources/eurocomics/mod.rs
generated: { by: "omp", at: "2026-12-01T07:53:58.115Z" }
---

# Telegram and Eurocomics

Optional source. Without Telegram keys the app works fully; the Eurocomics source stays off. User setup: `docs/TELEGRAM.md`.

## Telegram session (`telegram.rs`)

Uses `grammers` (MTProto) as a user session, not a bot. Files in the app config dir (`~/.config/dev.zen.zorramanga/` on Linux): `settings.json`, `telegram.session` (SQLite session), `telegram-chats.json` (resolved chats).

`TgStatus.state`: `needs-credentials`, `needs-login`, `needs-code`, `needs-password`, `ready`, `error`. Commands: `tg_status`, `tg_set_credentials` (api_id and api_hash from my.telegram.org), `tg_send_code`, `tg_submit_code`, `tg_submit_password`, `tg_logout`. When credentials exist, `setup` spawns `warm_up` so the first search is not a cold start. After a scan that did not find every configured chat, dialogs are not rescanned for 10 minutes (`RESCAN_AFTER`). When not connected the source returns `NOT_CONNECTED` ("Connect Telegram in Settings to use Eurocomics").

`set_settings` keeps stored Telegram credentials (only `tg_set_credentials` writes them). Chats are matched by normalized dialog title (`pick_channels`): an exact match wins; a wanted name starting with `eurocomics` also falls back to the first unused dialog whose title contains `eurocomics` (excluding titles containing `+` or crowd-funding spellings). Defaults: `Eurocomicsss` and `Junior`. The account must already be a member.

## Eurocomics source (`sources/eurocomics/`)

- `volume_based()` is true: each chapter is one volume file (cbz/cbr/zip/rar/7z/pdf/cb7/cbt).
- Search runs server-side `messages.search` in every chat concurrently, using at most 5 queries (`MAX_QUERIES`) per title set, cheapest first: lead word, full spaced title, hashtag form. Result limit starts at 50 and widens to 200, then 300, only when `next_step` finds the results insufficient.
- `names.rs` parses free-form file names and caption posts (`#Title 1 #Primicia`) into series, volume and publisher; strips `[..]`/`(..)` groups and scanner tags; recognizes `Tomo`, `Vol.`, `nº`, `#`. `series_match` gives confidence 0..1 (minimum 0.75), accepting short titles contained in long Spanish ones.
- Hits are deduped per (volume, publisher) across chats: non-"Reducido" first, then larger file.
- Chapter id is `<chat id>:<message id>` since message ids are unique only per chat.
- `fetch_archive` streams with resume; up to 3 attempts (`MAX_ATTEMPTS`); retry wait is 30 s, or the Telegram flood-wait capped at 300 s.
- Output name: `<Series> - Vol 03.cbz` (`volume_file_name`). Extraction and Kobo processing follow [the download pipeline](download-pipeline.md).

Search timeout for this source is 6 s (see [architecture](architecture.md)).
