"""Write optimized pages as a new CBZ or fixed-layout KEPUB next to the source."""
import os
import uuid
import zipfile
import xml.etree.ElementTree as ET
from datetime import datetime, timezone

from lxml import etree

from .. import files
from ..files import cbz, epub
from ..model import FIELDS
from .convert import Opts, optimized_pages
from .profiles import PROFILES

CONTAINER = ('<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
             '<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>'
             '</rootfiles></container>')
PAGE = ('<?xml version="1.0" encoding="utf-8"?><!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml">'
        '<head><meta charset="utf-8"/><title>{n}</title><meta name="viewport" content="width={w}, height={h}"/>'
        '<style>html,body{{margin:0;padding:0;background:#fff}}img{{display:block;width:{w}px;height:{h}px}}</style>'
        '</head><body><img src="../images/{n}.jpg" alt=""/></body></html>')
NAV = ('<?xml version="1.0" encoding="utf-8"?><!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml" '
       'xmlns:epub="http://www.idpf.org/2007/ops"><head><meta charset="utf-8"/><title>nav</title></head><body>'
       '<nav epub:type="toc"><ol><li><a href="text/0001.xhtml">Start</a></li></ol></nav></body></html>')
OPF = ('<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">'
       '<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:uuid:{uid}</dc:identifier>'
       '<meta property="dcterms:modified">{now}</meta><meta property="rendition:layout">pre-paginated</meta>'
       '<meta property="rendition:orientation">portrait</meta><meta property="rendition:spread">none</meta>'
       '<meta name="fixed-layout" content="true"/><meta name="original-resolution" content="{w}x{h}"/>'
       '</metadata><manifest/><spine/></package>')


def merged(src, meta, fields):
    """Existing metadata of `src` overlaid with chosen `fields` of `meta`."""
    m = files.read(src)
    for f in fields:
        v = getattr(meta, f)
        if v not in (None, '', [], {}):
            setattr(m, f, v)
    return m


def _atomic(dst, build):
    tmp = dst + '.part'
    try:
        with zipfile.ZipFile(tmp, 'w') as z:
            build(z)
        os.replace(tmp, dst)
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise


def _cbz(dst, jpegs, m, o):
    def build(z):
        n = 0
        for n, b in enumerate(jpegs, 1):
            z.writestr('%04d.jpg' % n, b, zipfile.ZIP_STORED)
        r = ET.Element('ComicInfo')
        cbz.apply(r, m, FIELDS, o.rtl)
        z.comment = cbz.comic_book_info(cbz.from_root(r))
        ET.SubElement(r, 'PageCount').text = str(n)
        ET.indent(r)
        z.writestr(cbz.INFO, ET.tostring(r, encoding='utf-8', xml_declaration=True), zipfile.ZIP_DEFLATED)
    _atomic(dst, build)


def _kepub(dst, jpegs, m, o):
    w, h = PROFILES[o.profile]

    def build(z):
        z.writestr('mimetype', 'application/epub+zip', zipfile.ZIP_STORED)
        z.writestr('META-INF/container.xml', CONTAINER)
        opf = etree.fromstring(OPF.format(uid=uuid.uuid4(), w=w, h=h,
                                          now=datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')).encode())
        ns = '{http://www.idpf.org/2007/opf}'
        man, spine = opf.find(ns + 'manifest'), opf.find(ns + 'spine')
        etree.SubElement(man, ns + 'item', id='nav', href='nav.xhtml', properties='nav',
                         **{'media-type': 'application/xhtml+xml'})
        if o.rtl:
            spine.set('page-progression-direction', 'rtl')
        for n, b in enumerate(jpegs, 1):
            name = '%04d' % n
            z.writestr('OEBPS/images/%s.jpg' % name, b, zipfile.ZIP_STORED)
            z.writestr('OEBPS/text/%s.xhtml' % name, PAGE.format(n=name, w=w, h=h))
            img = etree.SubElement(man, ns + 'item', id='i' + name, href='images/%s.jpg' % name,
                                   **{'media-type': 'image/jpeg'})
            if n == 1:
                img.set('properties', 'cover-image')
            etree.SubElement(man, ns + 'item', id='p' + name, href='text/%s.xhtml' % name,
                             **{'media-type': 'application/xhtml+xml'})
            etree.SubElement(spine, ns + 'itemref', idref='p' + name)
        epub.apply(opf, m, FIELDS)
        z.writestr('OEBPS/nav.xhtml', NAV)
        z.writestr('OEBPS/content.opf', etree.tostring(opf, xml_declaration=True, encoding='utf-8'))
    _atomic(dst, build)


def optimize(src, meta, fields, o, cover=None, progress=None):
    """Convert `src` to a new Kobo-ready file. Returns its path. Source stays untouched."""
    m = merged(src, meta, fields) if meta else files.read(src)
    stem = os.path.splitext(src)[0]
    if stem.lower().endswith('.kepub'):
        stem = stem[:-6]
    dst = stem + ('.kepub.epub' if o.output == 'kepub' else '.kobo.cbz')
    jpegs = optimized_pages(files.images(src), o, cover, progress)
    (_kepub if o.output == 'kepub' else _cbz)(dst, jpegs, m, o)
    return dst
