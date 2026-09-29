"""EPUB metadata via OPF (dc:* + calibre:series). Unknown elements survive."""
import io
import os
import posixpath
import tempfile
import zipfile
from datetime import datetime, timezone

from lxml import etree

from ..model import Meta

NS = {'c': 'urn:oasis:names:tc:opendocument:xmlns:container', 'o': 'http://www.idpf.org/2007/opf',
      'dc': 'http://purl.org/dc/elements/1.1/'}
DC, OPF = '{%s}' % NS['dc'], '{%s}' % NS['o']
MEDIA = {'.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.png': 'image/png', '.gif': 'image/gif', '.webp': 'image/webp'}
PIL_FMT = {'image/jpeg': 'JPEG', 'image/png': 'PNG', 'image/gif': 'GIF', 'image/webp': 'WEBP'}


def _opf_path(z):
    c = etree.fromstring(z.read('META-INF/container.xml'))
    return c.xpath('//c:rootfile/@full-path', namespaces=NS)[0]


def _cover_item(opf):
    """Manifest <item> of the cover image, or None."""
    for it in opf.xpath('//o:manifest/o:item[contains(concat(" ", @properties, " "), " cover-image ")]', namespaces=NS):
        return it
    ids = opf.xpath('//o:metadata/o:meta[@name="cover"]/@content', namespaces=NS)
    if ids:
        for it in opf.xpath('//o:manifest/o:item[@id=$i]', namespaces=NS, i=ids[0]):
            return it


def _meta(md, name):
    v = md.xpath('o:meta[@name=$n]/@content', namespaces=NS, n=name)
    return v[0] if v else None


def read(path):
    with zipfile.ZipFile(path) as z:
        opf = etree.fromstring(z.read(_opf_path(z)))
    md = opf.find(OPF + 'metadata')
    t = lambda tag: [e.text.strip() for e in md.findall(DC + tag) if e.text and e.text.strip()]
    m = Meta(title=(t('title') or [''])[0], authors=t('creator'), publisher=(t('publisher') or [''])[0],
             comments=(t('description') or [''])[0], tags=t('subject'), languages=t('language'),
             series=_meta(md, 'calibre:series') or '')
    try:
        m.series_index = float(_meta(md, 'calibre:series_index'))
    except (TypeError, ValueError):
        pass
    d = (t('date') or [''])[0][:10]
    try:
        m.pubdate = datetime.strptime(d, '%Y-%m-%d').replace(tzinfo=timezone.utc)
    except ValueError:
        pass
    for e in md.findall(DC + 'identifier'):
        s = e.get(OPF + 'scheme')
        if s and e.text:
            m.identifiers[s.lower()] = e.text.strip()
    return m


def _replace(md, tag, values, first=False):
    """Set dc:`tag` to `values`, keeping position of the first old element."""
    old = md.findall(DC + tag)
    at = md.index(old[0]) if old else len(md)
    for e in old:
        md.remove(e)
    for i, v in enumerate(values[:1] if first else values):
        e = etree.Element(DC + tag)
        e.text = v
        md.insert(at + i, e)


def _set_meta(md, name, val):
    for e in md.xpath('o:meta[@name=$n]', namespaces=NS, n=name):
        md.remove(e)
    etree.SubElement(md, OPF + 'meta', name=name, content=val)


def apply(opf, m, fields):
    md = opf.find(OPF + 'metadata')
    for f in fields:
        v = getattr(m, f)
        if v in (None, '', [], {}):
            continue
        if f == 'title':
            _replace(md, 'title', [v], True)
        elif f == 'authors':
            _replace(md, 'creator', v)
        elif f == 'publisher':
            _replace(md, 'publisher', [v], True)
        elif f == 'pubdate':
            _replace(md, 'date', [v.strftime('%Y-%m-%d')], True)
        elif f == 'comments':
            _replace(md, 'description', [v], True)
        elif f == 'tags':
            _replace(md, 'subject', v)
        elif f == 'languages':
            _replace(md, 'language', v[:1], True)
        elif f == 'series':
            _set_meta(md, 'calibre:series', v)
        elif f == 'series_index':
            _set_meta(md, 'calibre:series_index', str(v))
        elif f == 'identifiers':
            for scheme, val in v.items():
                for e in md.findall(DC + 'identifier'):
                    if (e.get(OPF + 'scheme') or '').lower() == scheme:
                        md.remove(e)
                e = etree.SubElement(md, DC + 'identifier')
                e.set(OPF + 'scheme', scheme)
                e.text = val


def _as_media(data, media):
    """Re-encode cover bytes to `media` when the format differs."""
    from PIL import Image
    im = Image.open(io.BytesIO(data))
    if im.format == PIL_FMT[media]:
        return data
    buf = io.BytesIO()
    im.convert('RGB' if media == 'image/jpeg' else im.mode).save(buf, PIL_FMT[media])
    return buf.getvalue()


def write(path, m, fields, cover=None, cover_ext='.jpg'):
    with zipfile.ZipFile(path) as z:
        opf_name = _opf_path(z)
        opf = etree.fromstring(z.read(opf_name))
        apply(opf, m, fields)
        swaps = {}
        if cover:
            item = _cover_item(opf)
            if item is None:
                md = opf.find(OPF + 'metadata')
                man = opf.find(OPF + 'manifest')
                item = etree.SubElement(man, OPF + 'item', id='cover-image', href='cover' + cover_ext,
                                        **{'media-type': MEDIA[cover_ext], 'properties': 'cover-image'})
                etree.SubElement(md, OPF + 'meta', name='cover', content='cover-image')
            cover_name = posixpath.normpath(posixpath.join(posixpath.dirname(opf_name), item.get('href')))
            swaps[cover_name] = _as_media(cover, item.get('media-type'))
        swaps[opf_name] = etree.tostring(opf, xml_declaration=True, encoding='utf-8')
        fd, tmp = tempfile.mkstemp(suffix='.epub', dir=os.path.dirname(os.path.abspath(path)))
        os.close(fd)
        try:
            with zipfile.ZipFile(tmp, 'w') as out:
                for item in z.infolist():  # order kept: mimetype stays first
                    out.writestr(item, swaps.pop(item.filename, None) or z.read(item.filename))
                for name, data in swaps.items():  # new cover entry
                    out.writestr(name, data, zipfile.ZIP_STORED)
            os.replace(tmp, path)
        except BaseException:
            os.unlink(tmp)
            raise


def images(path):
    """Yield (name, bytes) page images in spine order. Falls back to manifest order."""
    with zipfile.ZipFile(path) as z:
        opf_name = _opf_path(z)
        base = posixpath.dirname(opf_name)
        opf = etree.fromstring(z.read(opf_name))
        href = {i.get('id'): i.get('href') for i in opf.xpath('//o:manifest/o:item', namespaces=NS)}
        seen = []
        for ref in opf.xpath('//o:spine/o:itemref/@idref', namespaces=NS):
            page = posixpath.normpath(posixpath.join(base, href[ref]))
            try:
                doc = etree.HTML(z.read(page))
            except KeyError:
                continue
            src = doc.xpath('//img/@src | //*[local-name()="image"]/@*[local-name()="href"]')
            if src:
                seen.append(posixpath.normpath(posixpath.join(posixpath.dirname(page), src[0])))
        if not seen:
            seen = [posixpath.normpath(posixpath.join(base, i.get('href'))) for i in
                    opf.xpath('//o:manifest/o:item[starts-with(@media-type,"image/")]', namespaces=NS)]
        for name in dict.fromkeys(seen):
            yield name, z.read(name)
