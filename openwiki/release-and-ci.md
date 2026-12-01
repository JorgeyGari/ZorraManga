---
type: "Reference"
title: "Release, updates and CI"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T13:26:48.024Z
sources:
  - id: openwiki-source-ca67060e890937010b96de80
    resource: repo://src-tauri/Cargo.toml
  - id: openwiki-source-bab2e053a92fbd20f310fe9e
    resource: repo://src-tauri/src/update.rs
  - id: openwiki-source-0abfee918aaf0d7e3ea712fc
    resource: repo://src-tauri/tauri.conf.json
generated: { by: "omp", at: "2026-12-01T13:26:48.024Z" }
---

# Release, updates and CI

## Versioning

Version lives in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` (currently 1.1.0); they must equal the tag without `v`. App identifier `dev.zen.zorramanga`.

## CI (`.github/workflows/ci.yml`)

On push and pull request: `cargo test --profile ci`, `cargo clippy --profile ci --all-targets -- -D warnings`, and a frontend syntax check (`node --check` on `ui/theme.js`; `--input-type=module --check` on `api.js`, `app.js`, `i18n.js`, `mock.js`). Ubuntu 22.04 always; Windows added for pushes to `main` and PRs targeting it. Only `main` writes the Rust cache. The `ci` profile is dev without dependency optimization.

## Release (`.github/workflows/release.yml`)

Triggered by tags `v*`.

1. **verify**: needs the signing key secret; tag must equal Cargo and Tauri versions; a successful CI run must exist for the commit; a major bump (or no previous tag) requires `docs/releases/<tag>.md`.
2. **create-release**: one draft release (body from that file for major, short text otherwise) so parallel matrix jobs share it.
3. **release**: matrix Ubuntu (`appimage,deb`) and Windows (`nsis,msi`) via `tauri-action`, signed with `TAURI_SIGNING_PRIVATE_KEY`, producing `latest.json`. Optionally clones the private mascot art repo with a deploy key and generates a fox icon; without the secret it builds with the default mascot.
4. Verifies `latest.json`, then publishes the draft.

## In-app updates (`update.rs`)

Uses `tauri-plugin-updater` with endpoint `https://github.com/JorgeyGari/ZorraManga/releases/latest/download/latest.json`. `decide(current, new, minor_updates)`: never offers pre-releases or non-newer versions; major bumps always offered; same-major updates only when `minorUpdates` is on. Check errors are swallowed. `Available.manual` is true on Linux installs that are not AppImage: the UI links to the release page instead. `install_update` reports progress on `update-progress` and relaunches.

## Settings migration

`lib.rs` copies files from the old `dev.zen.manga-tui` config folder once (`migrate_old_config`); `Settings::normalize` migrates the legacy single Telegram channel setting.
