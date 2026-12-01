---
type: "Reference"
title: "Metadata and discovery"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T13:26:48.024Z
sources:
  - id: openwiki-source-532658680cb5b2f5149357ec
    resource: repo://src-tauri/src/anilist.rs
  - id: openwiki-source-53812f86d3bc949349975f67
    resource: repo://src-tauri/src/metadata/mod.rs
generated: { by: "omp", at: "2026-12-01T13:26:48.024Z" }
---

# Metadata and discovery

Code: `src-tauri/src/anilist.rs`, `home.rs`, `metadata/`.

## Search and home

- `anilist::search` posts a GraphQL query to `https://graphql.anilist.co` (20 results per page, `SEARCH_MATCH` sort). It adds `isAdult:false` unless `settings.show_adult`, and `genre_not_in:["Ecchi"]` when `settings.hide_ecchi`. `Manga.id` is the AniList id and keys everything in the UI and metadata cache.
- `anilist::details` fetches extra fields (synonyms, tags, staff, MAL id, `countryOfOrigin`, `isAdult`, full start date).
- `home::feed` returns `popular` (AniList `TRENDING_DESC`) and `recent` rows of 12. Recent comes from MangaDex `updatedAt` order (safe and suggestive ratings), mapped to AniList ids and covers by title match (`resolve_ids`; unmatched or duplicate entries dropped). If MangaDex fails, it falls back to AniList `UPDATED_AT_DESC` and the label changes. Result cached 10 minutes, total timeout 10 s, never fails (empty rows).

## Merge model

`metadata::Metadata` holds title, original title, alt titles, summary, authors, artists, publisher, genres, tags, demographic, status, year, start date, volumes, chapters, score (0-10), cover, age rating, `rtl`, ids (AniList, MAL, ListadoManga), `providers`, `field_sources`, per-volume info (ISBN, release date, cover), links, `spanish_edition`, `match_confidence`.

`merge(parts)` takes providers in priority order: a non-empty field is never overwritten, `fieldSources` records the winner per field, `altTitles` and `links` are unions.

## Providers

| Provider | File | Notes |
|---|---|---|
| AniList | `mod.rs` (`parse_anilist_details`) | Base data; `rtl` = JP origin; tags need rank >= 50, spoilers dropped, max 15; staff roles containing "Story"/"Art" become authors/artists |
| ListadoManga | `listado.rs` | Scrapes listadomanga.es; title index cached 7 days on disk; fuzzy match (`MATCH_THRESHOLD` 0.75); gives Spanish title, publisher, per-volume data |
| Jikan (MyAnimeList) | `jikan.rs` | Requests spaced 400 ms; 15 s timeout in `get` |
| ISBN | `isbn.rs` | OpenLibrary then Google Books; accepts only results whose title, volume and publisher clearly match; cached 30 days per series; 10 s total timeout |

Priority (`Providers::combine`): AniList first; ListadoManga goes first only when language is `es` and `preferListadoManga` is on, otherwise second; Jikan is added last. For non-Spanish languages ListadoManga contributes only ids, links, `spanish_edition` and confidence. ISBNs are added only when volume info came from ListadoManga.

`Providers::get_cached` keeps an in-memory result per (AniList id, language, prefer flag) for 10 minutes using a `OnceCell`, so concurrent callers share one fetch. AniList details are cached per id. `titles_for_sources` returns deduped candidate titles (min 3 chars) used by source searches.

If everything fails, `from_manga` builds minimal metadata from the AniList search result (score divided by 10).

## Fuzzy matching

`metadata/fuzzy.rs`: `norm` lowercases, folds common Latin accents (not full Unicode normalization) and collapses punctuation to single spaces, keeping CJK. `ratio` is 1 - Levenshtein/max length. `score` ignores trailing `(...)` tags and gives a floor of 0.78 to a candidate that is the query plus at most one extra word. `rank` keeps entries at or above 0.75 and within 0.03 of the best, preferring Castellano/untagged editions on ties.
