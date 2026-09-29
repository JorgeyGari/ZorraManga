"""listadomanga.es scraper. Pure Python + lxml, no Calibre."""
import json
import os
import re
import time
import unicodedata
import urllib.request
from datetime import datetime, timezone
from difflib import SequenceMatcher

from lxml import html as lh

from .model import Meta

BASE = 'https://www.listadomanga.es'
COVER = 'https://static.listadomanga.com/'
INDEX_TTL = 7 * 86400
UA = 'mangatui/0.1 (+personal metadata tool)'
LANGS = {'castellano': 'spa', 'català': 'cat', 'catala': 'cat', 'euskera': 'eus', 'galego': 'glg', 'gallego': 'glg'}
LANG_RE = re.compile(r'\s*\((%s)\)\s*$' % '|'.join(LANGS), re.I)
TRAIL_PARENS = re.compile(r'(\s*\([^)]*\))+\s*$')
VOL_RE = re.compile(r'^(.*?)[\s,:\-]*(?:(?:n[º°o]|vol(?:umen)?\.?|tomo|#)\s*)?(\d+)\s*$', re.I)


def norm(s):
    s = unicodedata.normalize('NFKD', s).encode('ascii', 'ignore').decode().lower()
    return re.sub(r'[^a-z0-9]+', ' ', s).strip()


def split_title(title):
    """'Bleach nº12' -> ('Bleach', 12); 'Bleach' -> ('Bleach', None)"""
    title = title.strip()
    m = VOL_RE.match(title)
    if m and m.group(1).strip():
        return m.group(1).strip(), int(m.group(2))
    return title, None


SUBTITLE_RE = re.compile(r'^(.*?\S)\s+(?:(?:n[º°o]|vol(?:umen)?\.?|tomo|#)\s*)?(\d+)\s+[-–:]\s+\S.*$', re.I)


def guess(stem):
    """Filename stem -> (series, volume). 'Pokémon 04 - Amarillo 2' -> ('Pokémon', 4)."""
    m = SUBTITLE_RE.match(stem.strip())
    if m:  # 'Series NN - Subtitle': NN is the volume, subtitle is an arc/edition name
        return m.group(1), int(m.group(2))
    return split_title(stem)


def parse_index(text):
    """Letter page -> [(collection_id, title)]"""
    out = {}
    for a in lh.fromstring(text).xpath('//a[contains(@href,"coleccion.php?id=")]'):
        m = re.search(r'id=(\d+)', a.get('href'))
        if m:
            out[int(m.group(1))] = a.text_content().strip()
    return list(out.items())


def _fields(td):
    """Label/value pairs from the '<b>Label:</b> value<br/>' block."""
    inner = (td.text or '') + ''.join(lh.tostring(c, encoding='unicode') for c in td)
    fields, last = {}, None
    for chunk in re.split(r'<br\s*/?>', inner):
        if not chunk.strip():
            continue
        frag = lh.fragment_fromstring(chunk, create_parent='div')
        b = frag.find('b')
        if b is None:
            if last:  # continuation line (Nota is multi-line)
                fields[last] += '\n' + frag.text_content().strip()
            continue
        last = b.text_content().strip().rstrip(':')
        val = frag.text_content().strip()[len(b.text_content().strip()):].strip()
        names = [a.text_content().strip() for a in frag.findall('.//a')]
        fields[last] = val
        fields[last + '#links'] = names
    return fields


def parse_collection(text):
    """Collection page -> dict(title, fields, synopsis, volumes[])"""
    doc = lh.fromstring(text)
    h1 = doc.xpath('//h1')[0]
    fields = _fields(h1.getparent())
    synopsis = ''
    for h2 in doc.xpath('//h2[starts-with(normalize-space(.), "Sinopsis")]'):
        synopsis = h2.getparent().text_content().replace(h2.text_content(), '', 1).strip()
    volumes = []
    for img in doc.xpath('//img[@class="portada"]'):
        td = img.xpath('ancestor::td[1]')[0]
        lines = [t.strip() for t in td.itertext() if t.strip()]
        m = re.search(r'n[º°]\s*(\d+)', ' '.join(lines))
        date = re.search(r'mes=(\d+)&ano=(\d+)', ''.join(td.xpath('.//a/@href')))
        volumes.append({
            'name': lines[0] if lines else '',
            'num': int(m.group(1)) if m else None,
            'month': int(date.group(1)) if date else None,
            'year': int(date.group(2)) if date else None,
            'cover': COVER + img.get('data-portada') if img.get('data-portada') else img.get('src'),
        })
    return {'title': h1.text_content().strip(), 'fields': fields, 'synopsis': synopsis, 'volumes': volumes}


def build_metadata(coll_id, page, vol):
    """One Meta per requested volume (vol None = first volume)."""
    title, f = page['title'], page['fields']
    lang = LANG_RE.search(title)
    series = TRAIL_PARENS.sub('', title)
    authors = []
    for k in ('Guion', 'Dibujo', 'Autor'):
        for n in f.get(k + '#links') or ([f[k]] if f.get(k) else []):
            if n not in authors:
                authors.append(n)
    vols = [v for v in page['volumes'] if vol is None or v['num'] == vol]
    if vol is None:
        vols = vols[:1]
    out = []
    for v in vols:
        mi = Meta(title='%s %s' % (series, v['num']) if v['num'] else series, authors=authors or ['Unknown'])
        if v['num']:
            mi.series, mi.series_index = series, float(v['num'])
        mi.publisher = f.get('Editorial española') or ''
        if v['year'] and v['month']:
            mi.pubdate = datetime(v['year'], v['month'], 1, tzinfo=timezone.utc)
        mi.comments = page['synopsis']
        mi.tags = ['Manga'] + ([f['Colección']] if f.get('Colección') else [])
        mi.languages = [LANGS[lang.group(1).lower()] if lang else 'spa']
        mi.identifiers['listadomanga'] = '%s:%s' % (coll_id, v['num'] or '')
        mi.cover_url = v['cover'] or ''
        out.append(mi)
    return out


def match(series, index, n=5):
    """Fuzzy rank index titles against series; Castellano preferred."""
    q = norm(series)
    scored = []
    for cid, t in index:
        name = norm(LANG_RE.sub('', t))
        s = SequenceMatcher(None, q, name).ratio()
        extra_words = len(name.split()) - len(q.split())
        if len(q) >= 4 and q in name and extra_words <= 2 and s < 0.9:
            s = max(s, 0.75)  # ponytail: substring boost, e.g. 'berserk' -> 'berserk edicion maximum'
        if not LANG_RE.search(t) or 'castellano' in t.lower():
            s += 0.05
        scored.append((s, cid))
    scored.sort(key=lambda x: (-x[0], x[1]))  # ties: lowest id first
    scored = [(s, cid) for s, cid in scored if s >= 0.65]
    if scored:
        top = scored[0][0]
        scored = [(s, cid) for s, cid in scored if s >= top - 0.1]
        # ponytail: drop weak stragglers so a real match never ties with a lookalike
    return [cid for s, cid in scored][:n]


def fetch(url, timeout=30):
    req = urllib.request.Request(url, headers={'User-Agent': UA})
    return urllib.request.urlopen(req, timeout=timeout).read()


def fetch_text(url, timeout=30):
    return fetch(url, timeout).decode('utf-8', 'replace')


def _cache_path():
    return os.path.join(os.environ.get('XDG_CACHE_HOME') or os.path.expanduser('~/.cache'), 'mangatui', 'index.json')


def load_index(timeout=30, path=None):
    path = path or _cache_path()
    try:
        with open(path) as fh:
            d = json.load(fh)
        if time.time() - d['ts'] < INDEX_TTL:
            return [tuple(i) for i in d['items']]
    except Exception:
        pass
    letters = sorted(set(re.findall(r'lista\.php\?letra=(\d+)', fetch_text(BASE + '/lista.php', timeout))), key=int)
    items = {}
    for letter in letters:
        items.update(parse_index(fetch_text('%s/lista.php?letra=%s' % (BASE, letter), timeout)))
        time.sleep(0.3)  # ponytail: be polite; ~28 requests once a week
    items = list(items.items())
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as fh:
        json.dump({'ts': time.time(), 'items': items}, fh)
    return items


def load_collection(coll_id, timeout=30):
    return parse_collection(fetch_text('%s/coleccion.php?id=%s' % (BASE, coll_id), timeout))
