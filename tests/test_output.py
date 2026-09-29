import io
import zipfile

from PIL import Image

from mangatui.files import cbz, epub
from mangatui.kobo import output
from mangatui.kobo.convert import Opts
from mangatui.model import Meta


def png(w, h):
    b = io.BytesIO()
    Image.new('RGB', (w, h), 'gray').save(b, 'PNG')
    return b.getvalue()


def source(tmp_path):
    p = str(tmp_path / 'Bleach nº1.cbz')
    with zipfile.ZipFile(p, 'w') as z:
        z.writestr('1.png', png(300, 400))
        z.writestr('2.png', png(800, 400))  # spread -> 2 pages
    return p


M = Meta(title='Bleach 1', series='Bleach', series_index=1.0, publisher='Glénat', authors=['Tite Kubo'])


def test_cbz_output(tmp_path):
    src = source(tmp_path)
    dst = output.optimize(src, M, ['title', 'series', 'series_index'], Opts(profile='Nia'))
    assert dst.endswith('.kobo.cbz') and len(cbz.pages(dst)) == 3
    r = cbz.read(dst)
    assert r.title == 'Bleach 1' and r.series_index == 1.0 and r.publisher == ''  # publisher unchecked
    assert len(cbz.pages(src)) == 2  # source untouched
    assert b'ComicBookInfo' in zipfile.ZipFile(dst).comment


def test_kepub_output(tmp_path):
    src = source(tmp_path)
    dst = output.optimize(src, M, ['title', 'authors', 'publisher'], Opts(profile='Nia', output='kepub'),
                          cover=png(300, 400))
    assert dst.endswith('.kepub.epub')
    with zipfile.ZipFile(dst) as z:
        assert z.namelist()[0] == 'mimetype'
        opf = z.read('OEBPS/content.opf').decode()
        assert 'pre-paginated' in opf and 'page-progression-direction="rtl"' in opf
    r = epub.read(dst)
    assert (r.title, r.authors, r.publisher) == ('Bleach 1', ['Tite Kubo'], 'Glénat')
    assert len(list(epub.images(dst))) == 4  # cover + page + 2 halves
