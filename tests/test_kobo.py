import io

from PIL import Image

from mangatui.kobo import convert
from mangatui.kobo.profiles import PROFILES

O = convert.Opts(profile='Nia')


def img(w, h, left='black', right='white'):
    im = Image.new('RGB', (w, h), right)
    im.paste(Image.new('RGB', (w // 2, h), left), (0, 0))
    b = io.BytesIO()
    im.save(b, 'PNG')
    return b.getvalue()


def open_(b):
    return Image.open(io.BytesIO(b))


def test_fit_and_grayscale():
    (out,) = convert.process_page(img(300, 400), O)
    im = open_(out)
    assert im.size == PROFILES['Nia'] and im.mode == 'L'


def test_spread_split_order():
    rtl = convert.process_page(img(800, 400), O)  # left half black, right half white
    assert len(rtl) == 2
    assert open_(rtl[0]).getpixel((379, 512)) > 200  # rtl: right (white) half first
    ltr = convert.process_page(img(800, 400), convert.Opts(profile='Nia', rtl=False))
    assert open_(ltr[0]).getpixel((379, 512)) < 60


def test_cover_never_split_and_first():
    out = list(convert.optimized_pages([('a', img(300, 400))], O, cover=img(800, 400)))
    assert len(out) == 2 and open_(out[0]).size == PROFILES['Nia']


def test_crop_margins():
    im = Image.new('RGB', (200, 200), 'white')
    im.paste(Image.new('RGB', (150, 150), 'black'), (25, 25))
    assert convert.crop_margins(im).size == (150, 150)
    assert convert.crop_margins(Image.new('RGB', (50, 50), 'white')).size == (50, 50)
