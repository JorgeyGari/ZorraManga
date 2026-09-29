import zipfile
from datetime import datetime, timezone

from mangatui.files import cbz
from mangatui.model import Meta

FIELDS = ('title', 'publisher', 'series', 'series_index', 'authors', 'pubdate', 'languages', 'identifiers')


def make(tmp_path, info=None):
    p = tmp_path / 'a.cbz'
    with zipfile.ZipFile(p, 'w') as z:
        z.writestr('001.jpg', b'p1')
        z.writestr('002.jpg', b'p2')
        if info:
            z.writestr('ComicInfo.xml', info)
    return p


def test_roundtrip_and_selective(tmp_path):
    p = make(tmp_path, '<ComicInfo><Publisher>Old</Publisher><Custom>keep</Custom></ComicInfo>')
    m = Meta(title='Bleach 1', authors=['Tite Kubo'], series='Bleach', series_index=1.0, publisher='Glénat',
             pubdate=datetime(2006, 6, 1, tzinfo=timezone.utc), languages=['spa'],
             identifiers={'listadomanga': '2:1'})
    cbz.write(p, m, [f for f in FIELDS if f != 'publisher'], cover=b'cov', rtl=True)
    r = cbz.read(p)
    assert (r.title, r.series, r.series_index, r.authors) == ('Bleach 1', 'Bleach', 1.0, ['Tite Kubo'])
    assert r.publisher == 'Old'  # unchecked field untouched
    assert r.pubdate.year == 2006 and r.languages == ['spa'] and r.identifiers['listadomanga'] == '2'
    with zipfile.ZipFile(p) as z:
        assert b'<Custom>keep</Custom>' in z.read('ComicInfo.xml')
        assert b'YesAndRightToLeft' in z.read('ComicInfo.xml')
    assert cbz.pages(p) == ['0000-cover.jpg', '001.jpg', '002.jpg']


def test_cover_replaced_not_duplicated(tmp_path):
    p = make(tmp_path)
    for _ in range(2):
        cbz.write(p, Meta(), [], cover=b'c')
    assert cbz.pages(p) == ['0000-cover.jpg', '001.jpg', '002.jpg']


def test_zip_comment_for_calibre(tmp_path):
    import json
    p = make(tmp_path)
    m = Meta(title='Bleach 1', authors=['Tite Kubo'], series='Bleach', series_index=1.0, publisher='Glénat',
             pubdate=datetime(2006, 6, 1, tzinfo=timezone.utc), languages=['spa'])
    cbz.write(p, m, FIELDS)
    with zipfile.ZipFile(p) as z:
        d = json.loads(z.comment)['ComicBookInfo/1.0']
    assert (d['series'], d['issue'], d['publicationYear'], d['language']) == ('Bleach', 1, 2006, 'es')
    assert d['credits'] == [{'person': 'Tite Kubo', 'role': 'Writer'}]
