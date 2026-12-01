---
type: "Reference"
title: "Frontend UI"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T07:53:58.115Z
sources:
  - id: openwiki-source-7c594a826e3b50cecf52583e
    resource: repo://ui/api.js
generated: { by: "omp", at: "2026-12-01T07:53:58.115Z" }
---

# Frontend UI

Plain HTML, CSS and ES modules in `ui/`. No bundler. Tauri serves the folder (`frontendDist: ../ui`, `withGlobalTauri: true`).

| File | Role |
|---|---|
| `index.html`, `styles.css`, `fonts/` | Markup, styling, bundled M PLUS fonts (400/500/700) |
| `app.js` | All views and logic; small `h()` DOM builder, `$` selector helper |
| `api.js` | `invoke`, `listen`, `openExternal`; Tauri or mock |
| `mock.js` | Fake backend with sample manga, same command contract; used when `window.__TAURI__` is missing |
| `i18n.js` | English and Spanish UI strings |
| `mascot.js` | Mascot sprite animation, optional private art manifest |
| `theme.js` | Theme bootstrap |
| `art/adventure-girl.png` | Default CC0 mascot sheet |

## CSP

`tauri.conf.json` restricts to `default-src 'self'`, scripts from self only, images from `self`, `https:` and `data:`, `connect-src 'self' ipc: http://ipc.localhost`. All backend access goes through Tauri IPC.

## i18n

English strings in code are the keys. `i18n.js` holds an `ES` map and a `MutationObserver` that swaps text and some attributes, so dynamically rendered text is translated without caller changes. `setUiLang`/`uiLang` select the language; language names use `Intl.DisplayNames`.

## Mascot

`mascot.js` loads `ui/art/private/mascot.json` if present; a missing or invalid manifest leaves the built-in Adventure Girl (pzuh, CC0). Manifest: `credit`, optional `creditUrl`, `animations.<name>` with `file`, `frameWidth`, `frameHeight`, `frames`, `fps`, `playback` (`loop`, `once`, `pingpong`), `then`. State names: idle, run, jump, melee, shoot, slide, dead. Sprites scale by whole numbers so pixels stay square. `ui/art/private/` is git-ignored: the private fox sprites (Elthen's license forbids redistribution) ship only inside release installers. See `docs/PRIVATE_ART.md`, `docs/mascot.example.json`, `ui/ART_CREDITS.md`.

## Running without Tauri

Open `ui/index.html` through any static server: `api.js` imports `mock.js`, and the UI shows a "Demo data" notice.
