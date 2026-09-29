"""CBZ metadata via ComicInfo.xml. Unknown tags survive."""
import json
import os
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from datetime import datetime, timezone

from ..model import ISO1TO3, ISO3TO1, LISTADO_URL, Meta

INFO = 'ComicInfo.xml'
COVER_PREFIX = '0000-cover'
IMG_EXT = ('.jpg', '.jpeg', '.png', '.webp', '.gif')


def _split(s):
    return [x.strip() for x in (s or '').split(',') if x.strip()]


def _root(z):
    try:
        return ET.fromstring(z.read(INFO))
    except KeyError:
        return ET.Element('ComicInfo')


def pages(path):
    """Image entry names in reading order."""
    with zipfile.ZipFile(path) as z:
        return sorted(n for n in z.namelist() if n.lower().endswith(IMG_EXT) and not n.startswith('__MACOSX'))


def read(path):
    with zipfile.ZipFile(path) as z:
        return from_root(_root(z))


def from_root(r):
    g = lambda t: (r.findtext(t) or '').strip()
    m = Meta(title=g('Title'), series=g('Series'), publisher=g('Publisher'), comments=g('Summary'),
             authors=_split(g('Writer')), tags=_split(g('Genre')))
    try:
        m.series_index = float(g('Number'))
    except ValueError:
        pass
    if g('Year'):
        m.pubdate = datetime(int(g('Year')), int(g('Month') or 1), int(g('Day') or 1), tzinfo=timezone.utc)
    if g('LanguageISO'):
        m.languages = [ISO1TO3.get(g('LanguageISO'), g('LanguageISO'))]
    web = g('Web')
    if 'coleccion.php?id=' in web:
        m.identifiers['listadomanga'] = web.rsplit('=', 1)[1]
    return m


def comic_book_info(m):
    """ComicBookInfo/1.0 JSON for the zip comment. Calibre reads this, not ComicInfo.xml."""
    d = {'series': m.series, 'title': m.title, 'publisher': m.publisher, 'comments': m.comments, 'tags': m.tags,
         'credits': [{'person': a, 'role': 'Writer'} for a in m.authors],
         'language': ISO3TO1.get(m.languages[0], m.languages[0]) if m.languages else ''}
    if m.series_index is not None:
        d['issue'] = d['volume'] = int(m.series_index)
    if m.pubdate:
        d['publicationYear'], d['publicationMonth'] = m.pubdate.year, m.pubdate.month
    d = {k: v for k, v in d.items() if v not in ('', [], None)}
    return json.dumps({'appID': 'mangatui', 'ComicBookInfo/1.0': d}, ensure_ascii=False).encode()


def _set(r, tag, val):
    e = r.find(tag)
    if e is None:
        e = ET.SubElement(r, tag)
    e.text = val


def apply(r, m, fields, rtl=None):
    """Write only `fields` of Meta `m` into ComicInfo root `r`. Empty values skipped."""
    for f in fields:
        v = getattr(m, f)
        if v in (None, '', [], {}):
            continue
        if f == 'title':
            _set(r, 'Title', v)
        elif f == 'authors':
            _set(r, 'Writer', ', '.join(v))
        elif f == 'series':
            _set(r, 'Series', v)
        elif f == 'series_index':
            _set(r, 'Number', str(int(v)) if v == int(v) else str(v))
        elif f == 'publisher':
            _set(r, 'Publisher', v)
        elif f == 'pubdate':
            _set(r, 'Year', str(v.year)), _set(r, 'Month', str(v.month)), _set(r, 'Day', str(v.day))
        elif f == 'comments':
            _set(r, 'Summary', v)
        elif f == 'tags':
            _set(r, 'Genre', ', '.join(v))
        elif f == 'languages':
            _set(r, 'LanguageISO', ISO3TO1.get(v[0], v[0]))
        elif f == 'identifiers' and v.get('listadomanga'):
            _set(r, 'Web', LISTADO_URL % v['listadomanga'].split(':')[0])
    if rtl is not None:
        _set(r, 'Manga', 'YesAndRightToLeft' if rtl else 'Yes')


def write(path, m, fields, cover=None, cover_ext='.jpg', rtl=None):
    """Rewrite `path` with updated ComicInfo. `cover` bytes become first page."""
    with zipfile.ZipFile(path) as z:
        r = _root(z)
        apply(r, m, fields, rtl)
        ET.indent(r)
        xml = ET.tostring(r, encoding='utf-8', xml_declaration=True)
        fd, tmp = tempfile.mkstemp(suffix='.cbz', dir=os.path.dirname(os.path.abspath(path)))
        os.close(fd)
        try:
            with zipfile.ZipFile(tmp, 'w') as out:
                out.comment = comic_book_info(from_root(r))
                for item in z.infolist():
                    if item.filename == INFO or (cover and item.filename.startswith(COVER_PREFIX)):
                        continue
                    out.writestr(item, z.read(item.filename))
                out.writestr(INFO, xml, zipfile.ZIP_DEFLATED)
                if cover:
                    out.writestr(COVER_PREFIX + cover_ext, cover, zipfile.ZIP_STORED)
            os.replace(tmp, path)
        except BaseException:
            os.unlink(tmp)
            raise
