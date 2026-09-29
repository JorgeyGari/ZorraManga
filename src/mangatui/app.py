"""Textual TUI. Flow: pick files -> options -> per file (match, volume, fields) -> run."""
import os
import re
import sys
from dataclasses import dataclass

from textual import work
from textual.app import App, ComposeResult
from textual.binding import Binding
from textual.content import Content
from textual.screen import Screen
from textual.widgets import (Button, Checkbox, Footer, Header, Input, Label, OptionList, ProgressBar, RichLog,
                             Select, SelectionList)
from textual.widgets.option_list import Option

from . import files, source
from .files import cbr
from .kobo import output
from .kobo.convert import Opts
from .kobo.profiles import DEFAULT, PROFILES
from .model import FIELDS, Meta

EXTS = ('.cbz', '.cbr', '.epub')
OUTPUTS = ('.kobo.cbz', '.kepub.epub')
IMG_EXTS = ('.jpg', '.jpeg', '.png', '.webp', '.gif')
LABELS = {'title': 'Title', 'authors': 'Authors', 'series': 'Series', 'series_index': 'Volume',
          'publisher': 'Publisher', 'pubdate': 'Date', 'comments': 'Synopsis', 'tags': 'Tags',
          'languages': 'Language', 'identifiers': 'Source ID'}


def natkey(s):
    return [int(t) if t.isdigit() else t.lower() for t in re.split(r'(\d+)', s)]


def scan(path):
    path = os.path.expanduser(path.strip())
    if os.path.isfile(path):
        return [path] if path.lower().endswith(EXTS) else []
    found = [os.path.join(d, f) for d, _, fs in os.walk(path) for f in fs
             if f.lower().endswith(EXTS) and not f.lower().endswith(OUTPUTS)]
    return sorted(found, key=natkey)


def fmt(f, v):
    if v in (None, '', [], {}):
        return '-'
    if f == 'series_index':
        return str(int(v)) if v == int(v) else str(v)
    if f == 'pubdate':
        return v.strftime('%Y-%m')
    if isinstance(v, (list, tuple)):
        return ', '.join(v)
    if isinstance(v, dict):
        return ', '.join('%s=%s' % kv for kv in v.items())
    return ' '.join(str(v).split())[:50]


@dataclass
class Job:
    path: str
    current: Meta
    series: str
    vol: int | None
    coll: int | None = None
    meta: Meta | None = None
    fields: list | None = None
    vol_ok: bool = False
    skip: bool = False


TAGS = re.compile(r'\s*(\[[^\]]*\]|\([^)]*\))\s*$')


def clean_name(stem):
    """Drop trailing [group] / (REDUCIDO) tags: 'Foo 2 [X] (Y)' -> 'Foo 2'."""
    while TAGS.search(stem) and TAGS.sub('', stem).strip():
        stem = TAGS.sub('', stem)
    return stem


def make_job(path):
    if path.lower().endswith('.cbr'):
        path = cbr.to_cbz(path)  # ponytail: blocks UI for a few seconds
    cur = files.read(path)
    series, vol = source.split_title(clean_name(os.path.splitext(os.path.basename(path))[0]))
    if cur.series:
        series = cur.series
    if vol is None and cur.series_index:
        vol = int(cur.series_index)  # ponytail: ignores fractional volumes like 1.5
    return Job(path, cur, series, vol)


class Step(Screen):
    """Base: every step can be skipped with ctrl+s."""
    BINDINGS = [Binding('ctrl+s', 'skip', 'Skip file')]

    def action_skip(self):
        self.app.jobs[self.app.i].skip = True
        self.app.i += 1
        self.app.pop_screen()
        self.app.step()

    def header(self, text):
        j = self.app.jobs[self.app.i]
        return Label('[%d/%d] %s\n%s' % (self.app.i + 1, len(self.app.jobs), os.path.basename(j.path), text),
                     markup=False)


class PickScreen(Screen):
    BINDINGS = [Binding('ctrl+n', 'next', 'Next'), Binding('a', 'all', 'All'), Binding('n', 'none', 'None')]

    def __init__(self, paths):
        super().__init__()
        self.paths = paths

    def compose(self):
        yield Header()
        yield Label('Folder or file (Enter to rescan):')
        yield Input(self.paths[0], id='path')
        yield SelectionList(id='files')
        yield Button('Next', id='next')
        yield Footer()

    def on_mount(self):
        self.rescan(self.paths)

    def rescan(self, paths):
        sl = self.query_one('#files', SelectionList)
        sl.clear_options()
        found = dict.fromkeys(p for x in paths for p in scan(x))
        sl.add_options([(Content(os.path.relpath(p)), p, True) for p in found])

    def on_input_submitted(self, e):
        self.rescan([e.value])

    def action_all(self):
        self.query_one('#files', SelectionList).select_all()

    def action_none(self):
        self.query_one('#files', SelectionList).deselect_all()

    def on_button_pressed(self, e):
        self.action_next()

    def action_next(self):
        sel = self.query_one('#files', SelectionList).selected
        if not sel:
            return self.notify('No files selected', severity='warning')
        try:
            self.app.jobs = [make_job(p) for p in sel]
        except Exception as ex:
            return self.notify('Cannot read file: %s' % ex, severity='error')
        self.app.push_screen(OptionsScreen())


class OptionsScreen(Screen):
    BINDINGS = [Binding('ctrl+n', 'next', 'Start'), Binding('escape', 'back', 'Back')]

    def compose(self):
        yield Header()
        yield Checkbox('Download cover (added as first page / cover image)', id='cover')
        yield Checkbox('Optimize for Kobo (writes a new file, original kept)', id='kobo')
        yield Select([(k, k) for k in PROFILES], value=DEFAULT, allow_blank=False, id='profile')
        yield Select([('CBZ (.kobo.cbz)', 'cbz'), ('Fixed-layout KEPUB (.kepub.epub)', 'kepub')], value='cbz',
                     allow_blank=False, id='output')
        yield Checkbox('Grayscale', True, id='gray')
        yield Checkbox('Split double-page spreads', True, id='split')
        yield Checkbox('Crop margins', False, id='crop')
        yield Checkbox('Right-to-left (manga)', True, id='rtl')
        yield Button('Start', id='next')
        yield Footer()

    def on_button_pressed(self, e):
        self.action_next()

    def action_back(self):
        self.app.pop_screen()

    def action_next(self):
        g = lambda i: self.query_one('#' + i).value
        self.app.cover = g('cover')
        self.app.kobo = Opts(profile=g('profile'), grayscale=g('gray'), split=g('split'), crop=g('crop'),
                             rtl=g('rtl'), output=g('output')) if g('kobo') else None
        self.app.i = 0
        self.app.step()


class MatchScreen(Step):
    BINDINGS = [Binding('escape', 'skip', 'Skip file')]

    def __init__(self, job):
        super().__init__()
        self.job = job

    def compose(self):
        yield Header()
        yield self.header('Pick the collection on listadomanga.es. Edit the search and press Enter to retry.')
        yield Input(self.job.series, id='q')
        yield OptionList(id='cands')
        yield Footer()

    def on_mount(self):
        self.timer = self.set_interval(0.3, self.poll)
        self.poll()

    def poll(self):
        if self.app.index is None:
            self.query_one('#cands', OptionList).border_title = 'Loading index (first run is slow)…'
            return
        self.timer.stop()
        self.query_one('#cands', OptionList).border_title = ''
        self.fill(self.job.series)

    def fill(self, series):
        titles = dict(self.app.index)
        ol = self.query_one('#cands', OptionList)
        ol.clear_options()
        ol.add_options([Option(Content('%s  (id %s)' % (titles[c], c)), id=str(c))
                        for c in source.match(series, self.app.index, 10)])
        if ol.option_count:
            ol.highlighted = 0

    def on_input_submitted(self, e):
        if self.app.index is not None:
            self.fill(e.value)
            self.query_one('#cands').focus()

    def on_option_list_option_selected(self, e):
        self.job.coll = int(e.option.id)
        self.app.picked[source.norm(self.job.series)] = self.job.coll
        self.app.pop_screen()
        self.app.step()


class VolumeScreen(Step):
    BINDINGS = [Binding('escape', 'back', 'Other collection'), Binding('ctrl+s', 'skip', 'Skip file')]

    def __init__(self, job):
        super().__init__()
        self.job = job

    def compose(self):
        page = self.app.colls[self.job.coll]
        yield Header()
        yield self.header('%s — %d volumes listed.\nConfirm volume number (empty = first). Enter to confirm.'
                          % (page['title'], len(page['volumes'])))
        yield Input('' if self.job.vol is None else str(self.job.vol), id='vol', type='text')
        yield Footer()

    def action_back(self):
        self.app.picked.pop(source.norm(self.job.series), None)
        self.job.coll = None
        self.app.pop_screen()
        self.app.step()

    def on_input_submitted(self, e):
        txt = e.value.strip()
        if txt and not txt.isdigit():
            return self.notify('Volume must be a number', severity='error')
        vol = int(txt) if txt else None
        metas = source.build_metadata(self.job.coll, self.app.colls[self.job.coll], vol)
        if not metas:
            return self.notify('Volume %s not in this collection' % vol, severity='error')
        self.job.vol, self.job.meta, self.job.vol_ok = vol, metas[0], True
        self.app.pop_screen()
        self.app.step()


class FieldsScreen(Step):
    BINDINGS = [Binding('ctrl+n', 'next', 'Apply'), Binding('a', 'all', 'All'), Binding('n', 'none', 'None'),
                Binding('escape', 'back', 'Back to volume'), Binding('ctrl+s', 'skip', 'Skip file')]

    def __init__(self, job):
        super().__init__()
        self.job = job

    def compose(self):
        j = self.job
        rows = []
        for f in FIELDS:
            new = getattr(j.meta, f)
            if new in (None, '', [], {}):
                continue
            cur = getattr(j.current, f)
            rows.append((Content('%-10s %-30s → %s' % (LABELS[f], fmt(f, cur)[:30], fmt(f, new))), f, cur != new))
        yield Header()
        yield self.header('Choose fields to copy (space toggles, a all, n none, ctrl+n apply).')
        yield SelectionList(*rows, id='fields')
        yield Checkbox('Use this selection for all remaining files', id='rest')
        yield Button('Apply', id='next')
        yield Footer()

    def on_button_pressed(self, e):
        self.action_next()

    def action_all(self):
        self.query_one('#fields', SelectionList).select_all()

    def action_none(self):
        self.query_one('#fields', SelectionList).deselect_all()

    def action_back(self):
        self.job.vol_ok = False
        self.app.pop_screen()
        self.app.step()

    def action_next(self):
        self.job.fields = list(self.query_one('#fields', SelectionList).selected)
        if self.query_one('#rest', Checkbox).value:
            self.app.auto_fields = self.job.fields
        self.app.pop_screen()
        self.app.step()


class RunScreen(Screen):
    BINDINGS = [Binding('q', 'app.quit', 'Quit')]

    def compose(self):
        yield Header()
        yield ProgressBar(total=len([j for j in self.app.jobs if not j.skip]), id='bar')
        yield RichLog(id='log', markup=False)
        yield Footer()

    def on_mount(self):
        self.run_jobs()

    def log_line(self, text):
        self.query_one('#log', RichLog).write(text)

    @work(thread=True)
    def run_jobs(self):
        ui, app = self.app.call_from_thread, self.app
        for j in app.jobs:
            if j.skip:
                continue
            name = os.path.basename(j.path)
            try:
                cover, ext = None, '.jpg'
                if app.cover and j.meta.cover_url:
                    ui(self.log_line, '%s: downloading cover' % name)
                    cover = source.fetch(j.meta.cover_url)
                    ext = os.path.splitext(j.meta.cover_url)[1].lower()
                    ext = ext if ext in IMG_EXTS else '.jpg'
                if app.kobo:
                    ui(self.log_line, '%s: optimizing for Kobo' % name)
                    dst = output.optimize(j.path, j.meta, j.fields, app.kobo, cover)
                    ui(self.log_line, 'OK  %s' % dst)
                else:
                    files.write(j.path, j.meta, j.fields, cover=cover, cover_ext=ext)
                    ui(self.log_line, 'OK  %s' % j.path)
            except Exception as ex:
                ui(self.log_line, 'ERR %s: %s' % (name, ex))
            ui(self.query_one('#bar', ProgressBar).advance, 1)
        ui(self.log_line, 'Done. Press q to quit.')


class MangaApp(App):
    TITLE = 'mangatui'
    BINDINGS = [Binding('ctrl+q', 'quit', 'Quit')]

    def __init__(self, paths=('.',)):
        super().__init__()
        self.paths = list(paths)
        self.index = None  # [(cid, title)] once loaded
        self.colls, self.picked = {}, {}  # cid -> page; norm(series) -> cid
        self.jobs, self.i = [], 0
        self.cover, self.kobo, self.auto_fields = False, None, None

    def on_mount(self):
        self.load_index()
        self.push_screen(PickScreen(self.paths))

    @work(thread=True)
    def load_index(self):
        try:
            self.index = source.load_index()
        except Exception as ex:
            self.index = []
            self.call_from_thread(self.notify, 'Index download failed: %s' % ex, severity='error')

    @work(thread=True)
    def load_coll(self, cid):
        try:
            page = source.load_collection(cid)
        except Exception as ex:
            self.call_from_thread(self.coll_failed, ex)
            return
        self.colls[cid] = page
        self.call_from_thread(self.step)

    def coll_failed(self, ex):
        self.notify('Fetch failed: %s' % ex, severity='error')
        self.jobs[self.i].coll = None
        self.step()

    def step(self):
        """Push the next screen the current job needs."""
        if self.i >= len(self.jobs):
            return self.push_screen(RunScreen()) if any(not j.skip for j in self.jobs) else self.exit()
        j = self.jobs[self.i]
        if j.coll is None:
            j.coll = self.picked.get(source.norm(j.series))
        if j.coll is None:
            return self.push_screen(MatchScreen(j))
        if j.coll not in self.colls:
            self.notify('Loading collection %s…' % j.coll)
            return self.load_coll(j.coll)
        if not j.vol_ok:
            return self.push_screen(VolumeScreen(j))
        if j.fields is None and self.auto_fields is not None:
            j.fields = list(self.auto_fields)
        if j.fields is None:
            return self.push_screen(FieldsScreen(j))
        self.i += 1
        self.step()


def main():
    MangaApp(sys.argv[1:] or ['.']).run()


if __name__ == '__main__':
    main()
