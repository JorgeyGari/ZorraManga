# Art credit

Magic Girl sprites by CatOnKeyboard, OpenGameArt.org, licensed OGA-BY 3.0. https://opengameart.org/content/15-pixel-art-magic-girl-idle-walk

License: https://opengameart.org/content/faq#oga-by

Files used (unmodified, in `ui/art/`):

- `Magic_Girl_Walk_Right_animation.png`, 174x44, 6 frames of 29x44. https://opengameart.org/sites/default/files/Magic_Girl_Walk_Right_animation.png
- `Magic_Girl_Walk_animation.png`, 228x44, 6 frames of 38x44 (left-facing, kept for reference, not shown). https://opengameart.org/sites/default/files/Magic_Girl_Walk_animation.png

The loading chip shows the right-facing walk cycle at 2x scale (58x88 pixel frames) with `image-rendering: pixelated`; CSS `steps(6)` advances the frames and a short translate makes her walk along the chip. A light rounded backing is drawn behind her so she stays visible in dark mode. No pixels or colours of the sprite were changed.
