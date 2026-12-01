---
type: "Reference"
title: "Download pipeline"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T13:26:48.024Z
sources:
  - id: openwiki-source-c50c927e0f24a30061a919fd
    resource: repo://src-tauri/src/download.rs
generated: { by: "omp", at: "2026-12-01T13:26:48.024Z" }
---

# Download pipeline

Code: `src-tauri/src/download.rs`, `archive.rs`, `comicinfo.rs`, `kobo.rs`, `timing.rs`.

## Job

`start_download` (lib.rs) builds a `download::Job { id, meta, source_id, chapter_ids, settings, cancel }` and spawns `download::run`. Progress events (`model::Progress`) go out on `download-progress` with states `queued`, `downloading`, `packing`, `done`, `error`, `cancelled`. `cancel_download` sets the job's `AtomicBool`.

Reading direction: `Job::rtl()` = explicit `settings.rtl`, else series metadata `rtl` (AniList `countryOfOrigin == JP`), else right-to-left.

`run` lists chapters again, resolves the series dir `<outputDir>/<sanitized title>`, saves `cover.jpg` there (re-encoded JPEG, kept if present), then takes one of three paths:

1. **Packed** (`pack_single` and page-based source and more than one chapter): all selected chapters stream into one `.cbz`, chapters sorted numerically, named with a chapter range. A failed chapter is reported and left out; the rest ship. ComicInfo gets `<Pages>` bookmarks per chapter (`comicinfo::with_bookmarks`).
2. **Per chapter** (`one_chapter`): up to `CHAPTER_CONCURRENCY = 3` chapters run at once (volume archives stay one at a time), so `done`/`error` events can arrive out of list order. Within a chapter pages are fetched with `PAGE_CONCURRENCY = 6`, kept in order, optionally processed, then written to `<Series> - Ch 012.cbz` (`chapter_file_name` zero-pads integer part to 3 digits, adds ` Vol N` if known; `sanitize` replaces invalid filename characters, caps 120 chars).
3. **Volume** (`one_volume`, for `volume_based()` sources): download archive into `<outputDir>/.zorramanga-tmp/<job>-<chapter>/` (stale scratch folders older than 1 day are swept), extract, rebuild a CBZ, remove scratch on drop.

## CbzWriter

Writes to `<name>.cbz.part`, stores pages uncompressed (`Stored`, names `0001.jpg` ... with extension sniffed from magic bytes), adds deflated `ComicInfo.xml` last, then renames to the final path. Dropping an unfinished writer deletes the `.part` file. Cancelled packed jobs therefore leave no file.

## Volume archives

`archive::extract_pages` detects the container by magic bytes, not extension: zip (built-in `zip` crate), rar and 7z (external `7zz`, `7z`, or `unrar` for rar; Windows also checks `C:\Program Files\7-Zip\7z.exe`), pdf (external poppler: `pdfimages` / `pdftoppm`). Only images (`jpg jpeg png webp gif`) are kept; `__MACOSX/`, dotfiles, `Thumbs.db` and XML are dropped. Pages are sorted with a natural comparison. Missing tools return an error naming the package to install.

Volume page processing runs on up to 8 blocking workers (min 2, from `available_parallelism`), results kept in page order. Page 1 is treated as the cover and never split.

## Kobo processing (`kobo.rs`)

`DEVICES` table: `nia`, `clara`, `libra`, `elipsa`, `sage` with screen sizes. When `settings.device` matches, each page goes through `process_page`: optional crop of margins in the corner-pixel color (skipped if less than half the area would remain), landscape spread split into two pages (order depends on `rtl`), optional grayscale, fit to screen centered on white, JPEG at quality 85. Unknown or empty device keeps pages untouched.

## ComicInfo

`build_info` maps merged `Metadata` to `comicinfo::Info`: series, localized/alternate series, number, volume, title, summary, writers, pencillers, publisher, genres, tags, language, date, web links, manga direction, age rating, Count, community rating (score/2 on a 0-5 scale), ISBN (GTIN, from `volume_info`), page count. Volume files use `<Series>, vol. N` as title and the volume count as Count; chapter files keep the chapter title and chapter count. For Spanish downloads the volume's release date wins over the series start date.

## Timing

`ZORRAMANGA_TIMING=1` prints a phase table to stderr (`timing.rs`); costs one atomic load per call when off.
