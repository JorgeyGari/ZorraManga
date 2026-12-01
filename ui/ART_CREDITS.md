# Art credit

Adventure Girl by pzuh, OpenGameArt.org, CC0 (public domain; credit not required, given anyway). https://opengameart.org/content/adventurer-girl-free-sprite

Source: `Adventure Girl.zip` (https://opengameart.org/sites/default/files/Adventure%20Girl.zip), 605x604 PNG frames in `png/`.

`ui/art/adventure-girl.png` (1500x1050) is assembled from those frames with ImageMagick: each frame cropped to the shared content box (597x533+8+21), scaled to fit 140x140, aligned to the bottom of a 150x150 cell, 10 columns per row. Rows, top to bottom: idle (10 frames), run (8), jump (10), melee (7), shoot (3), slide (5), dead (10).

CSS `steps(n)` walks one row; each frame count has its own `@keyframes girl-n`. `.girl-dead` is unused by the UI but kept in the sheet for error states.

## App icon

Kitsune - Character Sprite by Rudy Azuma, itch.io. Terms of use: "Can be used for both commercial and non-commercial purposes. Please credit me, Rudy Azuma." https://rudy-azuma.itch.io/kitsune-character-sprite

Used only as the public fallback app icon (`src-tauri/icons/`; release builds with the private art replace it with a fox icon, see `docs/PRIVATE_ART.md`): the front-facing 64x64 frame from `Tileset.png` (the pack's `Read.txt` carries the same terms), scaled 16x with nearest-neighbour and converted by `cargo tauri icon`. Not repainted. The file is not shipped in `ui/`.
