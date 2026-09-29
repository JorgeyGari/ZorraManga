import asyncio
import io
import os
import zipfile

from PIL import Image

from mangatui import app as A
from mangatui import source
from mangatui.files import cbz

here = os.path.dirname(os.path.abspath(__file__))


def read(name):
    with open(os.path.join(here, 'fixtures', name), encoding='utf-8') as fh:
        return fh.read()


def png(w, h):
    b = io.BytesIO()
    Image.new('RGB', (w, h), 'gray').save(b, 'PNG')
    return b.getvalue()


async def until(pred, t=5.0):
    for _ in range(int(t / 0.05)):
        if pred():
            return
        await asyncio.sleep(0.05)
    raise AssertionError('timeout')


def setup(tmp_path, monkeypatch, names):
    page = source.parse_collection(read('coleccion_2.html'))
    monkeypatch.setattr(source, 'load_index', lambda: [(2, page['title'])])
    monkeypatch.setattr(source, 'load_collection', lambda cid: page)
    monkeypatch.setattr(source, 'fetch', lambda url, timeout=30: png(300, 400))
    paths = []
    for n in names:
        p = str(tmp_path / n)
        with zipfile.ZipFile(p, 'w') as z:
            z.writestr('1.png', png(300, 400))
        paths.append(p)
    return paths


def test_full_flow_two_files(tmp_path, monkeypatch):
    a, b = setup(tmp_path, monkeypatch, ['Bleach nº2.cbz', 'Bleach nº3.cbz'])

    async def go():
        app = A.MangaApp([str(tmp_path)])
        async with app.run_test() as pilot:
            await pilot.pause()
            await pilot.press('ctrl+n')  # pick -> options (2 files preselected)
            await pilot.pause()
            await pilot.click('#cover')  # download cover on
            await pilot.press('ctrl+n')  # start
            await until(lambda: isinstance(app.screen, A.MatchScreen))
            await until(lambda: app.screen.query_one('#cands').option_count > 0)
            await pilot.press('tab', 'enter')  # pick Bleach
            await until(lambda: isinstance(app.screen, A.VolumeScreen))
            assert app.screen.query_one('#vol').value == '2'  # auto-detected
            await pilot.press('enter')  # confirm
            await until(lambda: isinstance(app.screen, A.FieldsScreen))
            await pilot.click('#rest')  # reuse selection for the rest
            await pilot.press('ctrl+n')
            await until(lambda: isinstance(app.screen, A.VolumeScreen))  # file 2: no match screen again
            assert app.screen.query_one('#vol').value == '3'
            await pilot.press('enter')  # fields auto-applied
            await until(lambda: isinstance(app.screen, A.RunScreen))
            await until(lambda: app.screen.query_one('#bar').progress == 2)

    asyncio.run(go())
    for p, n in ((a, 2), (b, 3)):
        r = cbz.read(p)
        assert r.series == 'Bleach' and r.series_index == n
        assert cbz.pages(p)[0].startswith('0000-cover')


def test_skip_all_exits(tmp_path, monkeypatch):
    setup(tmp_path, monkeypatch, ['Bleach nº2.cbz'])

    async def go():
        app = A.MangaApp([str(tmp_path)])
        async with app.run_test() as pilot:
            await pilot.pause()
            await pilot.press('ctrl+n')
            await pilot.pause()
            await pilot.press('ctrl+n')
            await until(lambda: isinstance(app.screen, A.MatchScreen))
            await pilot.press('escape')  # skip
            await pilot.pause()
            assert app.jobs[0].skip

    asyncio.run(go())


def test_kobo_option_writes_new_file(tmp_path, monkeypatch):
    (src,) = setup(tmp_path, monkeypatch, ['Bleach nº2.cbz'])

    async def go():
        app = A.MangaApp([str(tmp_path)])
        async with app.run_test() as pilot:
            await pilot.pause()
            await pilot.press('ctrl+n')
            await pilot.pause()
            await pilot.click('#kobo')
            await pilot.press('ctrl+n')
            await until(lambda: isinstance(app.screen, A.MatchScreen))
            await until(lambda: app.screen.query_one('#cands').option_count > 0)
            await pilot.press('tab', 'enter')
            await until(lambda: isinstance(app.screen, A.VolumeScreen))
            await pilot.press('enter')
            await until(lambda: isinstance(app.screen, A.FieldsScreen))
            await pilot.press('ctrl+n')
            await until(lambda: isinstance(app.screen, A.RunScreen))
            await until(lambda: app.screen.query_one('#bar').progress == 1)

    asyncio.run(go())
    dst = src[:-4] + '.kobo.cbz'
    assert cbz.read(dst).series_index == 2.0 and cbz.read(src).series == ''


def test_clean_name():
    assert A.clean_name('ESPERO QUE SEAS FELIZ ZORRA 005 (REDUCIDO)') == 'ESPERO QUE SEAS FELIZ ZORRA 005'
    assert A.clean_name('Pokémon 04 - Amarillo 2 [Eurocomicss Junior]') == 'Pokémon 04 - Amarillo 2'
    assert A.clean_name('(Solo)') == '(Solo)'
