---
type: "Reference"
title: "ZorraManga quickstart"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T07:53:58.115Z
sources:
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
generated: { by: "omp", at: "2026-12-01T07:53:58.115Z" }
---

# ZorraManga quickstart

ZorraManga is a Tauri 2 desktop app (Rust backend, plain JS frontend) that downloads manga. It searches a series on AniList, finds it on MangaDex, Suwayomi and other sources, and saves chapters as `.cbz` files with `ComicInfo.xml`. Files can be optimized for Kobo e-readers (grayscale, split spreads, crop margins, resize to screen, JPEG).

Output layout: `<outputDir>/<Series>/<Series> - Ch 012.cbz`. Volume sources write `<Series> - Vol 03.cbz`.

## Repo layout

| Path | Contents |
|---|---|
| `src-tauri/src/` | Rust backend (workspace member `src-tauri`, crate `zorramanga`) |
| `src-tauri/tauri.conf.json` | Tauri config: product name, version, CSP, updater endpoint |
| `ui/` | Frontend, no build step |
| `docs/` | `TELEGRAM.md`, `PRIVATE_ART.md`, `mascot.example.json`, `releases/` notes |
| `.github/workflows/` | `ci.yml`, `release.yml` |

## Commands

```
cargo tauri dev            # run (needs cargo install tauri-cli --version "^2")
cargo tauri build          # bundle
cargo test                 # unit tests, no network
cargo test -- --ignored    # live smoke tests (AniList, MangaDex, ListadoManga, Jikan, ISBN)
cargo clippy --all-targets -- -D warnings
```

Linux needs `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev build-essential pkg-config` (Debian/Ubuntu names). CBR/RAR/7z volumes need `7zz`/`7z`/`unrar` on PATH; PDF volumes need poppler.

The profile in the root `Cargo.toml` optimizes dependencies even in dev (image and crypto code is slow unoptimized).

## Pages

- [Architecture](architecture.md): modules, state, commands, flow.
- [Manga sources](sources.md): `Source` trait and site implementations.
- [Download pipeline](download-pipeline.md): jobs, CBZ, ComicInfo, Kobo processing.
- [Metadata and discovery](metadata.md): AniList, Jikan, ListadoManga, ISBN.
- [Telegram and Eurocomics](telegram-eurocomics.md): optional volume source.
- [Frontend UI](frontend.md): `ui/`, i18n, mascot, mock backend.
- [Release, updates and CI](release-and-ci.md).
