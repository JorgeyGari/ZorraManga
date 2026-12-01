# Private mascot art (maintainers)

The fox mascot sprites by Elthen are under "Elthen's Common Sense License 1.0": commercial use and edits are fine, but the assets (even modified) must **not be redistributed**. So they never go into this public repo. They ship only inside the compiled installers.

Without them the app falls back to the built-in CC0 Adventure Girl.

## Layout

Everything lives in `ui/art/private/` (git-ignored entirely):

- the sprite sheets: one PNG per animation, frames side by side in a single row
- `mascot.json`, the manifest (schema below; example in `docs/mascot.example.json`)

```
{
  "credit": "Mascot foxes by Elthen.",        // shown in Settings (required)
  "creditUrl": "https://...",                 // optional https link behind "Art credits"
  "animations": {
    "<name>": { "file": "x.png", "frameWidth": 32, "frameHeight": 32, "frames": 6, "fps": 8,
               "playback": "loop", "then": "<animation name>" }
  },
  "states": { "<ui state>": "<animation name>" }
}
```

- `playback`: `loop` (default), `once` (plays through and holds the last frame) or `pingpong` (forward then backward, endlessly; the end frames are held a little longer). `loop: false` is still read as `once`.
- `then` (optional, on a `once` animation): the animation to switch to when it finishes, e.g. a jump that returns to `idle`, or a lie-down that continues into a breathing `pingpong`. Without it the last frame is held. UI states last as long as the screen shows them (a loading chip, a wizard step), so prefer `then` or `pingpong` over a `once` that freezes.
- UI states: `idle`, `run`, `jump`, `melee`, `shoot`, `slide`, `dead`. A state missing from `states` uses the animation named like it, else `idle`'s. `idle` is required. If `states` is omitted, animations named after states map to themselves.
- Frames are scaled to the mascot's display height (frameWidth/frameHeight keeps the aspect ratio).
- An invalid manifest is ignored silently and the default mascot is used.

## App icon

The tracked `src-tauri/icons/` (kitsune, see `ui/ART_CREDITS.md`) is the public fallback. If the art repo has an `icon-source.png` (square, at least 1024px, a fox frame upscaled with nearest-neighbour), the release step runs `npx @tauri-apps/cli@2 icon` on it and overwrites the six bundled icon files (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico`, `icon.icns`) in the runner workspace only. Never commit the generated icons: they are derived from the licensed art. To try it locally, generate into a temp dir (`-o /tmp/icons`) and copy nothing into the repo.

## Local development

Copy the files into `ui/art/private/` (create it). Nothing there is ever tracked. Run the app as usual.

## Releases

`release.yml` clones the private repo over SSH and copies it into `ui/art/private/` before building, when the `ART_DEPLOY_KEY` secret exists. Without the secret the release uses Adventure Girl. CI (`ci.yml`) never fetches the art.

One-time setup (already done for `JorgeyGari/zorramanga-art`):

```
gh repo create JorgeyGari/zorramanga-art --private
# add the sheets + mascot.json at the repo root, commit, push

# gh cannot create fine-grained tokens, so use a read-only deploy key on the art repo:
ssh-keygen -t ed25519 -N '' -f /tmp/zm-art-key -C zorramanga-ci
gh repo deploy-key add /tmp/zm-art-key.pub -R JorgeyGari/zorramanga-art -t ci-read   # no --allow-write
gh secret set ART_DEPLOY_KEY -R JorgeyGari/ZorraManga < /tmp/zm-art-key
shred -u /tmp/zm-art-key /tmp/zm-art-key.pub
```

To rotate, delete the deploy key (`gh repo deploy-key list|delete`) and repeat the last four commands.
