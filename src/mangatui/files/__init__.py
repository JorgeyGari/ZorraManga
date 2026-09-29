import zipfile

from . import cbz, epub


def _mod(path):
    return epub if path.lower().endswith('.epub') else cbz


def read(path):
    return _mod(path).read(path)


def write(path, m, fields, cover=None, cover_ext='.jpg'):
    return _mod(path).write(path, m, fields, cover=cover, cover_ext=cover_ext)


def images(path):
    """Yield (name, bytes) page images in reading order."""
    if _mod(path) is epub:
        yield from epub.images(path)
    else:
        with zipfile.ZipFile(path) as z:
            for n in cbz.pages(path):
                yield n, z.read(n)
