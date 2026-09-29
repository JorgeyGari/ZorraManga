"""Page pipeline for Kobo: crop -> split spreads -> grayscale -> fit to screen."""
import io
from dataclasses import dataclass

from PIL import Image, ImageChops, ImageOps

from .profiles import DEFAULT, PROFILES


@dataclass
class Opts:
    profile: str = DEFAULT
    grayscale: bool = True
    split: bool = True
    crop: bool = False
    rtl: bool = True
    output: str = 'cbz'  # 'cbz' | 'kepub'
    quality: int = 85


def crop_margins(im, tol=25):
    g = im.convert('L')
    bg = g.getpixel((0, 0))  # ponytail: corner pixel = margin colour; fails on full-bleed pages (bbox guard below)
    diff = ImageChops.difference(g, Image.new('L', g.size, bg)).point(lambda p: 255 if p > tol else 0)
    box = diff.getbbox()
    if not box or (box[2] - box[0]) * (box[3] - box[1]) < 0.5 * im.width * im.height:
        return im
    return im.crop(box)


def _fit(im, size, o):
    im = im.convert('L' if o.grayscale else 'RGB')
    return ImageOps.pad(im, size, Image.LANCZOS, color=255 if o.grayscale else (255, 255, 255))


def _jpeg(im, o):
    b = io.BytesIO()
    im.save(b, 'JPEG', quality=o.quality, optimize=True)
    return b.getvalue()


def process_page(data, o, allow_split=True):
    """Source image bytes -> list of JPEG bytes (2 when a spread is split)."""
    size = PROFILES[o.profile]
    im = Image.open(io.BytesIO(data))
    im = ImageOps.exif_transpose(im)
    if o.crop:
        im = crop_margins(im)
    if o.split and allow_split and im.width > im.height:
        w = im.width // 2
        halves = [im.crop((0, 0, w, im.height)), im.crop((w, 0, im.width, im.height))]
        if o.rtl:
            halves.reverse()
        return [_jpeg(_fit(h, size, o), o) for h in halves]
    return [_jpeg(_fit(im, size, o), o)]


def optimized_pages(pages, o, cover=None, progress=None):
    """pages: iterable of (name, bytes). Yields JPEG bytes. Cover (if any) goes first, never split."""
    if cover:
        yield from process_page(cover, o, allow_split=False)
    for i, (_, data) in enumerate(pages):
        yield from process_page(data, o)
        if progress:
            progress(i + 1)
