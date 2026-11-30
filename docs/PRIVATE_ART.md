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
    "<name>": { "file": "x.png", "frameWidth": 32, "frameHeight": 32, "frames": 6, "fps": 8, "loop": true }
  },
  "states": { "<ui state>": "<animation name>" }
}
```

- `loop` defaults to true; `false` plays once and holds the last frame.
- UI states: `idle`, `run`, `jump`, `melee`, `shoot`, `slide`, `dead`. A state missing from `states` uses the animation named like it, else `idle`'s. `idle` is required. If `states` is omitted, animations named after states map to themselves.
- Frames are scaled to the mascot's display height (frameWidth/frameHeight keeps the aspect ratio).
- An invalid manifest is ignored silently and the default mascot is used.

## Local development

Copy the files into `ui/art/private/` (create it). Nothing there is ever tracked. Run the app as usual.

## Releases

`release.yml` clones the private repo and copies it into `ui/art/private/` before building, when the `ART_REPO_TOKEN` secret exists. Without the secret the release uses Adventure Girl.

One-time setup:

```
gh repo create JorgeyGari/zorramanga-art --private --clone
# add the sheets + mascot.json at the repo root, commit, push
```

Then create a fine-grained personal access token (GitHub, Settings, Developer settings): resource owner `JorgeyGari`, **only** repository `zorramanga-art`, permission *Contents: Read-only*. Store it:

```
gh secret set ART_REPO_TOKEN --repo JorgeyGari/ZorraManga
```
