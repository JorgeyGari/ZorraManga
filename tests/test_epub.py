import io
import zipfile
from datetime import datetime, timezone

from PIL import Image

from mangatui.files import epub
from mangatui.model import FIELDS, Meta

CONTAINER = ('<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles>'
             '<rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
OPF = ('<package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">'
       '<dc:title>Old</dc:title><dc:creator>Old A</dc:creator><dc:publisher>Old P</dc:publisher><dc:rights>keep</dc:rights>'
       '<meta name="cover" content="cv"/></metadata><manifest><item id="cv" href="img/c.png" media-type="image/png"/>'
       '</manifest></package>')


def png():
    b = io.BytesIO()
    Image.new('RGB', (4, 4)).save(b, 'PNG')
    return b.getvalue()


def make(tmp_path):
    p = tmp_path / 'a.epub'
    with zipfile.ZipFile(p, 'w') as z:
        z.writestr('mimetype', 'application/epub+zip', zipfile.ZIP_STORED)
        z.writestr('META-INF/container.xml', CONTAINER)
        z.writestr('OEBPS/content.opf', OPF)
        z.writestr('OEBPS/img/c.png', png())
    return p


def jpeg():
    b = io.BytesIO()
    Image.new('RGB', (8, 8), 'red').save(b, 'JPEG')
    return b.getvalue()


def test_write_read_and_cover(tmp_path):
    p = make(tmp_path)
    m = Meta(title='Bleach 1', authors=['Tite Kubo', 'X'], series='Bleach', series_index=1.0, publisher='Glénat',
             pubdate=datetime(2006, 6, 1, tzinfo=timezone.utc), tags=['Manga'], languages=['spa'],
             comments='Sinopsis', identifiers={'listadomanga': '2:1'})
    epub.write(p, m, [f for f in FIELDS if f != 'publisher'], cover=jpeg())
    r = epub.read(p)
    assert (r.title, r.authors, r.series, r.series_index) == ('Bleach 1', ['Tite Kubo', 'X'], 'Bleach', 1.0)
    assert r.publisher == 'Old P' and r.pubdate.year == 2006 and r.identifiers['listadomanga'] == '2:1'
    with zipfile.ZipFile(p) as z:
        assert z.namelist()[0] == 'mimetype'
        assert b'<dc:rights>keep</dc:rights>' in z.read('OEBPS/content.opf')
        assert Image.open(io.BytesIO(z.read('OEBPS/img/c.png'))).format == 'PNG'  # converted to manifest type
        assert len(z.namelist()) == 4


def test_images_spine_order(tmp_path):
    p = tmp_path / 'b.epub'
    opf = ('<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata/><manifest>'
           '<item id="p1" href="p1.xhtml" media-type="application/xhtml+xml"/>'
           '<item id="p2" href="p2.xhtml" media-type="application/xhtml+xml"/></manifest>'
           '<spine><itemref idref="p2"/><itemref idref="p1"/></spine></package>')
    with zipfile.ZipFile(p, 'w') as z:
        z.writestr('META-INF/container.xml', CONTAINER)
        z.writestr('OEBPS/content.opf', opf)
        z.writestr('OEBPS/p1.xhtml', '<html><body><img src="a.png"/></body></html>')
        z.writestr('OEBPS/p2.xhtml', '<html><body><img src="b.png"/></body></html>')
        z.writestr('OEBPS/a.png', b'A')
        z.writestr('OEBPS/b.png', b'B')
    assert [n for n, _ in epub.images(p)] == ['OEBPS/b.png', 'OEBPS/a.png']
