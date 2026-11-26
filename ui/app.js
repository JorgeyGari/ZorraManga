import { invoke, listen, mocked, openExternal } from './api.js';

const $ = (s, r = document) => r.querySelector(s);
const h = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v == null || v === false) continue;
    if (k === 'class') e.className = v;
    else if (k === 'text') e.textContent = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...kids.flat().filter((x) => x != null && x !== false));
  return e;
};
const plural = (n, w) => `${n} ${w}${n === 1 ? '' : 's'}`;
// replaceChildren would print "false"/"null"; drop them.
const put = (el, ...kids) => el.replaceChildren(...kids.flat().filter((k) => k != null && k !== false));
const nice = (s) => (s ? s[0].toUpperCase() + s.slice(1).toLowerCase().replaceAll('_', ' ') : '');
const plain = (html) => new DOMParser().parseFromString(String(html || '').replace(/<br\s*\/?>/gi, ' '), 'text/html').body.textContent.trim();
const langName = (c) => { try { return new Intl.DisplayNames(['en'], { type: 'language' }).of(c); } catch { return c; } };
const SRC = { mangadex: 'MangaDex', bato: 'Bato', eurocomics: 'Eurocomics', suwayomi: 'Suwayomi' };
const narrow = matchMedia('(max-width: 899px)');

const S = {
  settings: null, devices: [], manga: null, results: [], query: '', page: 1, hasNext: false, seq: 0,
  sources: null, src: -1, chapters: null, sel: new Set(), last: -1, panelOpen: false,
  jobs: new Map(), early: new Map(),
};

/* ---------- toasts (achievement style) ---------- */
const ICONS = {
  gold: '<path d="M7 4h10v5a5 5 0 0 1-10 0zM7 6H4v2a3 3 0 0 0 3 3M17 6h3v2a3 3 0 0 1-3 3M12 14v3M8.5 20h7"/>',
  aqua: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  error: '<path d="M12 6v8M12 18v.5"/>',
};
function toast(title, text = '', kind = 'gold') {
  const box = $('#toasts');
  const medal = h('span', { class: 'medal', 'aria-hidden': 'true' });
  medal.innerHTML = `<svg viewBox="0 0 24 24">${ICONS[kind]}</svg>`; // static strings only
  const t = h('div', { class: `toast ${kind}`, role: kind === 'error' ? 'alert' : 'status' }, medal,
    h('div', {}, h('strong', { text: title }), text && h('p', { text })));
  const close = () => { t.classList.add('out'); setTimeout(() => t.remove(), 260); };
  t.addEventListener('click', close);
  box.prepend(t);
  while (box.children.length > 4) box.lastChild.remove();
  setTimeout(close, kind === 'error' ? 10000 : 5000);
}
const fail = (what, err, hint) => toast(what, `${err}. ${hint}`, 'error');
const errBox = (what, err, hint, retry) => h('div', { class: 'error', role: 'alert' },
  h('h3', { text: what }), h('p', { text: `${err}. ${hint}` }),
  retry && h('button', { type: 'button', class: 'pill small', onclick: retry, text: 'Try again' }));

/* ---------- covers ---------- */
function cover(m) {
  const hue = [...m.title].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7) % 360;
  const c = h('div', { class: 'cover' }, h('span', { text: [...m.title][0] || '?', 'aria-hidden': 'true' }));
  c.style.setProperty('--hue', hue);
  if (m.coverUrl) {
    const i = h('img', { src: m.coverUrl, alt: '', loading: 'lazy' });
    i.onerror = () => i.remove();
    c.append(i);
  }
  return c;
}

/* ---------- views, dock ---------- */
function setView(v) {
  $('#v-search').hidden = v !== 'search';
  $('#v-queue').hidden = v !== 'queue';
  document.querySelectorAll('.dbtn[data-go]').forEach((b) => {
    if (b.dataset.go === v) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
  });
  $('#main').scrollTop = 0;
}
function syncPanel() {
  const open = !narrow.matches || S.panelOpen;
  document.body.classList.toggle('panel-open', S.panelOpen);
  $('#panel').toggleAttribute('inert', !open);
}
function openPanel() { S.panelOpen = true; syncPanel(); }
function closePanel() { S.panelOpen = false; syncPanel(); }
narrow.addEventListener('change', syncPanel);

document.querySelectorAll('.dbtn[data-go]').forEach((b) => b.addEventListener('click', () => {
  const go = b.dataset.go;
  if (go === 'settings') return openSheet();
  if (go === 'sources') {
    if (!S.manga) return toast('No manga selected', 'Search and pick a manga to see where it is available.', 'aqua');
    openPanel();
    return ($('#sources .src') || $('.p-back'))?.focus();
  }
  closePanel();
  setView(go);
  if (go === 'search') $('#q').focus();
}));

/* ---------- search + cover grid ---------- */
async function search(page = 1) {
  const q = $('#q').value.trim();
  if (!q) return $('#q').focus();
  S.query = q; S.page = page;
  const seq = ++S.seq;
  const box = $('#results');
  if (page === 1) box.replaceChildren(h('p', { class: 'hint', text: 'Searching' }));
  try {
    const r = await invoke('search_manga', { query: q, page });
    if (seq !== S.seq) return;
    S.results = page === 1 ? r.items : [...S.results, ...r.items];
    S.hasNext = r.hasNext;
    renderResults();
  } catch (e) {
    if (seq !== S.seq) return;
    box.replaceChildren(errBox('Search failed', String(e), 'Check your connection and try again', () => search(page)));
  }
}

function renderEmpty() {
  $('#results').replaceChildren(
    h('div', { class: 'empty' }, h('h2', { text: 'Search for a manga to start' }),
      h('p', { text: 'Type a title above. Covers appear here; pick one to see its sources and chapters.' })),
    h('div', { class: 'grid', 'aria-hidden': 'true' }, Array.from({ length: 8 }, () => h('div', { class: 'ghost-tile' }))));
}

function renderResults() {
  const box = $('#results');
  if (!S.results.length) {
    return box.replaceChildren(h('div', { class: 'empty' }, h('h2', { text: `No manga found for "${S.query}"` }),
      h('p', { text: 'Check the spelling or try the original title.' })));
  }
  put(box,
    h('div', { class: 'grid' }, S.results.map((m) => h('button', {
      type: 'button', class: 'tile' + (S.manga?.id === m.id ? ' sel' : ''), 'data-id': m.id,
      'aria-pressed': String(S.manga?.id === m.id), 'aria-label': m.title, onclick: () => selectManga(m),
    }, h('span', { class: 'art' }, cover(m)), h('span', { class: 'name', text: m.title })))),
    S.hasNext && h('button', { type: 'button', class: 'pill more', text: 'Show more results', onclick: () => search(S.page + 1) }));
}

/* ---------- detail panel ---------- */
function selectManga(m) {
  S.manga = m; S.sources = null; S.src = -1; S.chapters = null; S.sel = new Set(); S.last = -1; S.meta = null;
  document.querySelectorAll('.tile').forEach((t) => {
    const on = t.dataset.id == m.id;
    t.classList.toggle('sel', on);
    t.setAttribute('aria-pressed', String(on));
  });
  renderPanel();
  openPanel();
  if (narrow.matches) $('.p-back').focus();
  loadSources();
  loadMeta();
}

function renderPanel() {
  const p = $('#panel');
  const m = S.manga;
  if (!m) {
    return p.replaceChildren(h('div', { class: 'p-empty' }, h('h2', { text: 'Nothing selected yet' }),
      h('p', { text: 'Pick a cover to see its synopsis, sources and chapters here.' })));
  }
  p.replaceChildren(
    h('button', { type: 'button', class: 'pill ghost small p-back', text: 'Back to results', onclick: () => { closePanel(); $('#results .sel')?.focus(); } }),
    h('div', { class: 'p-scroll swap' },
      h('div', { class: 'hero' },
        h('div', { class: 'cover-wrap' }, cover(m)),
        h('div', {}, h('h2', { id: 'h-title', text: m.title }), h('p', { class: 'native', id: 'h-native', lang: 'ja', text: m.titleNative || '' }),
          h('div', { class: 'chips', id: 'h-chips' })),
        h('div', { class: 'syn', id: 'syn' })),
      h('section', { class: 'sec', 'aria-labelledby': 'h-det' }, h('h3', { id: 'h-det', text: 'Details' }), h('div', { id: 'details' })),
      h('section', { class: 'sec', id: 'vols', 'aria-labelledby': 'h-vol', hidden: true }, h('h3', { id: 'h-vol', text: 'Volumes' }), h('div', { id: 'volbox' })),
      h('section', { class: 'sec', 'aria-labelledby': 'h-src' }, h('h3', { id: 'h-src', text: 'Sources' }), h('div', { id: 'sources' })),
      h('section', { class: 'sec', 'aria-labelledby': 'h-ch' }, h('h3', { id: 'h-ch', text: 'Chapters' }), h('div', { id: 'chapters' }))),
    h('div', { class: 'p-foot' }, h('button', { type: 'button', id: 'dl', class: 'pill primary', onclick: download })));
  paintHero(m.title, m.titleNative, m.status, m.year, plain(m.description));
  renderDetails(); renderVolumes(); renderSources(); renderChapters();
}

function paintHero(title, native, status, year, summary) {
  $('#h-title').textContent = title;
  $('#h-native').textContent = native || '';
  $('#h-chips').replaceChildren(...[nice(status), year].filter(Boolean).map((t) => h('span', { class: 'chip', text: String(t) })));
  const syn = summary || 'No synopsis available.';
  const long = syn.length > 220;
  const el = h('p', { class: 'synopsis' + (long ? ' clamp' : ''), text: syn });
  put($('#syn'), el, long && h('button', {
    type: 'button', class: 'link', text: 'Read more', 'aria-expanded': 'false',
    onclick: (e) => { const open = el.classList.toggle('clamp') === false; e.target.textContent = open ? 'Show less' : 'Read more'; e.target.setAttribute('aria-expanded', String(open)); },
  }));
}

/* ---------- merged metadata ---------- */
const PROV = { anilist: 'AniList', mal: 'MyAnimeList', myanimelist: 'MyAnimeList', listadomanga: 'ListadoManga', mangadex: 'MangaDex' };
const prov = (p) => PROV[String(p).toLowerCase()] || nice(String(p));
const FIELDS = { title: 'Title', titleOriginal: 'Original title', summary: 'Synopsis', authors: 'Authors', artists: 'Artists', publisher: 'Publisher', status: 'Status', year: 'Year', startDate: 'Start date', volumes: 'Volumes', chapters: 'Chapters', score: 'Score', genres: 'Genres', tags: 'Tags', demographic: 'Demographic', ageRating: 'Age rating', coverUrl: 'Cover', volumeInfo: 'Volume details', altTitles: 'Alternative titles' };
const fmtDate = (s) => { const d = new Date(s); return Number.isNaN(+d) ? String(s) : d.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }); };
const host = (u) => { try { return new URL(u).hostname.replace(/^www\./, ''); } catch { return u; } };

async function loadMeta() {
  const m = S.manga;
  renderDetails(); renderVolumes();
  try {
    const d = await invoke('get_metadata', { manga: m, lang: S.settings?.lang });
    if (m !== S.manga) return; // stale response
    S.meta = d;
    paintHero(d.title || m.title, d.titleOriginal || m.titleNative, d.status || m.status, d.year || m.year, plain(d.summary) || plain(m.description));
    preferSpanish();
  } catch (e) {
    if (m !== S.manga) return;
    S.meta = String(e);
  }
  renderDetails(); renderVolumes();
}

// Spanish edition + Spanish UI language: show the Eurocomics tab first (only until the user picks one).
function preferSpanish() {
  const s = S.sources;
  if (!Array.isArray(s) || S.src >= 0 || !S.meta?.spanishEdition || !/^es/i.test(S.settings?.lang || '')) return;
  s.sort((a, b) => (b.source === 'eurocomics') - (a.source === 'eurocomics'));
  renderSources();
}

function linkList(d) {
  const ids = d.ids || {}, out = [];
  if (ids.anilist) out.push(['AniList', `https://anilist.co/manga/${encodeURIComponent(ids.anilist)}`]);
  if (ids.mal) out.push(['MyAnimeList', `https://myanimelist.net/manga/${encodeURIComponent(ids.mal)}`]);
  if (ids.listadomanga) out.push(['ListadoManga', `https://www.listadomanga.es/coleccion.php?id=${encodeURIComponent(ids.listadomanga)}`]);
  for (const l of (d.links || []).slice(0, 8)) {
    const url = typeof l === 'string' ? l : l?.url;
    if (!/^https?:\/\//.test(url || '') || out.some((o) => o[1] === url)) continue;
    out.push([(typeof l === 'object' && (l.name || l.label || l.site)) || host(url), url]);
  }
  return out;
}

function renderDetails() {
  const box = $('#details');
  if (!box) return;
  const d = S.meta;
  if (d == null) {
    return box.replaceChildren(h('div', { class: 'skel', role: 'status' }, h('p', { class: 'hint', text: 'Loading details' }),
      [92, 70, 84, 56].map((w) => h('i', { class: 'line', style: `width:${w}%` }))));
  }
  if (typeof d === 'string') return box.replaceChildren(errBox('Could not load details', d, 'The basic info above is still shown', loadMeta));
  const fs = d.fieldSources || {};
  const rows = [
    ['Authors', 'authors', d.authors], ['Artists', 'artists', d.artists], ['Publisher', 'publisher', d.publisher],
    ['Status', 'status', nice(d.status)], ['Year', d.startDate ? 'startDate' : 'year', d.startDate ? fmtDate(d.startDate) : d.year],
    ['Volumes', 'volumes', d.volumes], ['Chapters', 'chapters', d.chapters], ['Score', 'score', d.score != null ? `${Number(d.score).toFixed(1)} out of 10` : null],
    ['Demographic', 'demographic', nice(d.demographic)], ['Age rating', 'ageRating', d.ageRating],
  ].filter(([, , v]) => v != null && v !== '' && !(Array.isArray(v) && !v.length)).flatMap(([label, f, v]) => [
    h('dt', { text: label }),
    h('dd', { text: Array.isArray(v) ? v.join(', ') : String(v), title: fs[f] ? `From ${prov(fs[f])}` : null, class: fs[f] ? 'tip' : null }),
  ]);
  const provs = [...new Set((d.providers || []).map(prov))];
  const links = linkList(d);
  put(box,
    d.spanishEdition && h('p', { class: 'note', text: d.publisher ? `Published in Spanish by ${d.publisher}` : 'Published in Spanish' }),
    rows.length ? h('dl', { class: 'facts' }, rows) : null,
    (d.genres?.length || d.tags?.length) ? h('div', { class: 'chips' },
      (d.genres || []).map((g) => h('span', { class: 'chip genre', text: g })),
      (d.tags || []).slice(0, 16).map((t) => h('span', { class: 'chip', text: t }))) : null,
    d.altTitles?.length ? h('details', { class: 'fold' }, h('summary', { text: `Alternative titles (${d.altTitles.length})` }),
      h('ul', {}, d.altTitles.map((t) => h('li', { text: t })))) : null,
    links.length ? h('div', { class: 'links' }, links.map(([name, url]) => h('a', {
      class: 'pill small ghost', href: url, target: '_blank', rel: 'noopener noreferrer', 'aria-label': `${name}, opens in your browser`, text: name,
      onclick: (e) => { e.preventDefault(); openExternal(url); },
    }))) : null,
    provs.length ? h('p', { class: 'prov', text: `From ${provs.length > 1 ? provs.slice(0, -1).join(', ') + ' and ' + provs.at(-1) : provs[0]}` }) : null,
    Object.keys(fs).length ? h('details', { class: 'fold' }, h('summary', { text: 'Where each detail comes from' }),
      h('ul', {}, Object.entries(fs).map(([f, p]) => h('li', { text: `${FIELDS[f] || nice(f)}: ${prov(p)}` })))) : null);
}

function renderVolumes() {
  const sec = $('#vols');
  if (!sec) return;
  const v = Array.isArray(S.meta?.volumeInfo) ? S.meta.volumeInfo : [];
  sec.hidden = !v.length;
  if (!v.length) return;
  $('#volbox').replaceChildren(h('ul', { class: 'vols', tabindex: '0', 'aria-label': 'Volumes, scroll sideways' }, v.map((x) => h('li', { title: x.isbn ? `ISBN ${x.isbn}` : null },
    h('div', { class: 'vcover' }, cover({ title: `Volume ${x.volume}`, coverUrl: x.coverUrl })),
    h('b', { text: `Volume ${x.volume}` }),
    x.releaseDate && h('span', { text: fmtDate(x.releaseDate) })))));
}

async function loadSources() {
  const m = S.manga;
  renderSources();
  try {
    const r = await invoke('find_sources', { manga: m });
    if (m !== S.manga) return;
    S.sources = r;
    preferSpanish();
    renderSources();
    if (r.length === 1) setSource(0);
  } catch (e) {
    if (m !== S.manga) return;
    S.sources = e;
    renderSources();
  }
}

function renderSources() {
  const box = $('#sources');
  if (!box) return;
  const s = S.sources;
  if (s == null) return box.replaceChildren(h('p', { class: 'hint', text: 'Looking for sources' }));
  if (!Array.isArray(s)) return box.replaceChildren(errBox('Could not find sources', String(s), 'Check the Eurocomics and Suwayomi URLs in settings', loadSources));
  if (!s.length) return box.replaceChildren(h('p', { class: 'hint', text: 'No source has this manga. Check the source URLs in settings or search another title.' }));
  box.replaceChildren(h('div', { class: 'srcs' }, s.map((x, i) => h('button', {
    type: 'button', class: 'src', 'aria-pressed': String(i === S.src), title: x.title, onclick: () => setSource(i),
  }, h('b', { text: SRC[x.source] || x.source }), h('small', { text: `${langName(x.lang)}, ${plural(x.chapterCount, 'chapter')}` })))));
}

async function setSource(i) {
  S.src = i; S.sel = new Set(); S.last = -1; S.chapters = null;
  renderSources(); renderChapters();
  const x = S.sources[i];
  try {
    const r = await invoke('list_chapters', { source: x.source, sourceId: x.sourceId, lang: x.lang || S.settings?.lang });
    if (S.src !== i) return;
    S.chapters = r;
  } catch (e) {
    if (S.src !== i) return;
    S.chapters = e;
  }
  renderChapters();
}

function renderChapters() {
  const box = $('#chapters');
  if (!box) return;
  const c = S.chapters;
  if (S.src < 0) box.replaceChildren(h('p', { class: 'hint', text: 'Pick a source to list its chapters.' }));
  else if (c == null) box.replaceChildren(h('div', { class: 'skel' }, [1, 2, 3].map(() => h('i'))));
  else if (!Array.isArray(c)) box.replaceChildren(errBox('Could not load chapters', String(c), 'Pick another source or try again', () => setSource(S.src)));
  else if (!c.length) box.replaceChildren(h('p', { class: 'hint', text: 'This source has no chapters in this language. Change the language in settings or pick another source.' }));
  else {
    const count = h('p', { class: 'count', id: 'count' });
    box.replaceChildren(
      h('div', { class: 'tools' }, count,
        h('button', { type: 'button', class: 'pill small', text: 'Select all', onclick: () => { c.forEach((x) => S.sel.add(x.id)); syncChapters(); } }),
        h('button', { type: 'button', class: 'pill small ghost', text: 'Clear', onclick: () => { S.sel.clear(); syncChapters(); } })),
      h('ul', { class: 'chaps' }, c.map((x, i) => {
        const cb = h('input', { type: 'checkbox', 'aria-label': `Chapter ${x.number}${x.title ? ', ' + x.title : ''}` });
        cb.checked = S.sel.has(x.id);
        cb.addEventListener('click', (e) => {
          const [a, b] = e.shiftKey && S.last >= 0 ? [Math.min(S.last, i), Math.max(S.last, i)] : [i, i];
          for (let k = a; k <= b; k++) cb.checked ? S.sel.add(c[k].id) : S.sel.delete(c[k].id);
          S.last = i; syncChapters();
        });
        return h('li', { class: 'chap', 'data-id': x.id, onclick: (e) => { if (e.target !== cb) cb.click(); } }, cb, h('span', { class: 'box' }),
          h('span', { class: 't' }, h('b', { text: `Chapter ${x.number}` }), x.title && h('span', { text: x.title })),
          h('span', { class: 'p', text: plural(x.pages, 'page') }));
      })));
  }
  syncChapters();
}

function syncChapters() {
  const c = Array.isArray(S.chapters) ? S.chapters : [];
  document.querySelectorAll('.chap').forEach((li) => {
    const on = S.sel.has(li.dataset.id);
    li.classList.toggle('on', on);
    li.firstChild.checked = on;
  });
  const n = S.sel.size;
  const cnt = $('#count');
  if (cnt) cnt.textContent = `${n} of ${plural(c.length, 'chapter')} selected`;
  const b = $('#dl');
  if (b) { b.disabled = !n; b.textContent = n ? `Download ${plural(n, 'chapter')}` : 'Download chapters'; }
}

function rangeText(chs) {
  if (chs.length === 1) return `Chapter ${chs[0].number}`;
  return `Chapters ${chs[0].number} to ${chs.at(-1).number}`;
}

async function download() {
  const x = S.sources?.[S.src];
  const chs = S.chapters.filter((c) => S.sel.has(c.id));
  if (!x || !chs.length) return;
  const b = $('#dl');
  b.disabled = true;
  try {
    const jobId = await invoke('start_download', { manga: S.manga, source: x.source, sourceId: x.sourceId, chapterIds: chs.map((c) => c.id) });
    addJob(jobId, S.manga, chs);
    S.sel.clear(); syncChapters();
    closePanel(); setView('queue');
  } catch (e) {
    fail('Download did not start', String(e), 'Check the output folder in settings and try again');
    syncChapters();
  }
}

/* ---------- download queue ---------- */
const STATE_TXT = { queued: 'Waiting', packing: 'Packing CBZ', done: 'Saved', cancelled: 'Cancelled' };

function addJob(id, manga, chs) {
  const job = { id, manga, chs, rows: new Map(), st: new Map(), notified: false };
  const sub = h('p');
  const cancel = h('button', { type: 'button', class: 'pill small accent', text: 'Cancel', onclick: async () => {
    try { await invoke('cancel_download', { jobId: id }); } catch (e) { fail('Could not cancel', String(e), 'Wait for the chapter to finish or close the app'); }
  } });
  const list = h('ul', { class: 'rows', 'aria-label': `Chapters of ${manga.title}` });
  for (const c of chs) {
    const row = h('li', { class: 'row queued' },
      h('b', { text: `Chapter ${c.number}` }), h('span', { class: 'st', text: STATE_TXT.queued }),
      h('div', { class: 'bar', role: 'progressbar', 'aria-label': `Chapter ${c.number}`, 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': '0' },
        h('span', { class: 'fill' }), h('span', { class: 'blob' })));
    job.rows.set(c.id, row);
    list.append(row);
  }
  job.sub = sub; job.cancel = cancel;
  job.el = h('section', { class: 'job swap' }, h('div', { class: 'job-h' }, h('div', {}, h('h3', { text: manga.title }), sub), cancel), list);
  S.jobs.set(id, job);
  $('#queue').prepend(job.el);
  $('#queue-empty')?.remove();
  (S.early.get(id) || []).forEach(onProgress);
  S.early.delete(id);
  refreshJob(job);
}

function onProgress(p) {
  const job = S.jobs.get(p.jobId);
  if (!job) return S.early.set(p.jobId, [...(S.early.get(p.jobId) || []), p]);
  const row = job.rows.get(p.chapterId);
  if (!row) return;
  job.st.set(p.chapterId, p);
  const pct = p.state === 'done' || p.state === 'packing' ? 100 : p.total ? Math.round((p.done / p.total) * 100) : 0;
  row.className = `row ${p.state}`;
  row.firstChild.nextSibling.textContent = p.state === 'downloading' ? `Page ${p.done} of ${p.total}`
    : p.state === 'error' ? (p.error || 'Failed') : STATE_TXT[p.state];
  row.firstChild.nextSibling.title = p.state === 'done' ? p.path || '' : '';
  const bar = row.lastChild;
  bar.style.setProperty('--p', pct + '%');
  bar.firstChild.style.setProperty('--p', pct + '%');
  bar.lastChild.style.setProperty('--p', pct + '%');
  bar.setAttribute('aria-valuenow', String(pct));
  refreshJob(job);
}

function refreshJob(job) {
  const n = { done: 0, error: 0, cancelled: 0 };
  job.st.forEach((p) => { if (p.state in n) n[p.state]++; });
  const fin = n.done + n.error + n.cancelled;
  job.sub.textContent = `${n.done} of ${plural(job.chs.length, 'chapter')} done` + (n.error ? `, ${n.error} failed` : '');
  job.cancel.hidden = fin === job.chs.length;
  const active = [...S.jobs.values()].filter((j) => !j.notified).length;
  const badge = $('#badge');
  badge.hidden = !active;
  badge.textContent = active;
  if (fin < job.chs.length || job.notified) return;
  job.notified = true;
  badge.textContent = [...S.jobs.values()].filter((j) => !j.notified).length;
  badge.hidden = badge.textContent === '0';
  const doneChs = job.chs.filter((c) => job.st.get(c.id)?.state === 'done');
  if (doneChs.length) toast('Downloaded', `${rangeText(doneChs)} of ${job.manga.title}`, 'gold');
  if (n.error) {
    const first = [...job.st.values()].find((p) => p.state === 'error');
    fail(`${plural(n.error, 'chapter')} failed`, first.error || 'Unknown error', 'Check your connection and the output folder in settings, then download them again');
  }
  if (!doneChs.length && !n.error) toast('Download cancelled', job.manga.title, 'aqua');
}

/* ---------- settings sheet ---------- */
const LANGS = ['en', 'es', 'es-la', 'pt-br', 'fr', 'de', 'it', 'ru', 'id', 'vi', 'pl', 'tr'];
let sheetOpener = null;
function openSheet() {
  const f = $('#settingsForm'), s = S.settings;
  sheetOpener = document.activeElement;
  f.outputDir.value = s.outputDir || '';
  f.device.replaceChildren(...S.devices.map((d) => h('option', { value: d.id, text: `${d.name} (${d.width} by ${d.height})` })));
  f.device.value = s.device;
  f.lang.replaceChildren(...(LANGS.includes(s.lang) ? LANGS : [s.lang, ...LANGS]).map((l) => h('option', { value: l, text: langName(l) })));
  f.lang.value = s.lang;
  for (const k of ['grayscale', 'splitSpreads', 'cropMargins', 'rtl', 'preferListadoManga']) f[k].checked = !!s[k];
  f.eurocomicsUrl.value = s.eurocomicsUrl || ''; f.suwayomiUrl.value = s.suwayomiUrl || ''; f.batoUrl.value = s.batoUrl || '';
  $('#settingsBtn').setAttribute('aria-expanded', 'true');
  $('#backdrop').hidden = false;
  $('#sheet').inert = false;
  $('#sheet').classList.add('open');
  $('#pickFolder').focus();
}
$('#pickFolder').addEventListener('click', async () => {
  try {
    const dir = await invoke('pick_folder');
    if (dir) $('#outputDir').value = dir; // null means the dialog was cancelled
  } catch (e) {
    fail('Could not open the folder dialog', String(e), 'Try again, or restart the app');
  }
});
function closeSheet() {
  $('#sheet').classList.remove('open');
  $('#sheet').inert = true;
  $('#backdrop').hidden = true;
  $('#settingsBtn').setAttribute('aria-expanded', 'false');
  sheetOpener?.focus();
}
$('#closeSheet').addEventListener('click', closeSheet);
$('#backdrop').addEventListener('click', closeSheet);
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if ($('#sheet').classList.contains('open')) closeSheet();
  else if (narrow.matches && S.panelOpen) closePanel();
});
$('#settingsForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const f = e.target;
  const next = {
    outputDir: f.outputDir.value.trim(), device: f.device.value, lang: f.lang.value,
    grayscale: f.grayscale.checked, splitSpreads: f.splitSpreads.checked, cropMargins: f.cropMargins.checked, rtl: f.rtl.checked, preferListadoManga: f.preferListadoManga.checked,
    eurocomicsUrl: f.eurocomicsUrl.value.trim(), suwayomiUrl: f.suwayomiUrl.value.trim(), batoUrl: f.batoUrl.value.trim(),
  };
  try {
    await invoke('set_settings', { settings: next });
    S.settings = next;
    closeSheet();
    toast('Settings saved', 'New downloads use these options.', 'aqua');
  } catch (err) {
    fail('Settings not saved', String(err), 'Check that the output folder exists and can be written to');
  }
});

/* ---------- theme slider ---------- */
const themeBtn = $('#theme');
function paintTheme() { themeBtn.setAttribute('aria-checked', String(document.documentElement.dataset.theme === 'dark')); }
themeBtn.addEventListener('click', () => {
  const t = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
  document.documentElement.dataset.theme = t;
  localStorage.setItem('theme', t);
  paintTheme();
});
paintTheme();

/* ---------- boot ---------- */
$('#searchForm').addEventListener('submit', (e) => { e.preventDefault(); search(1); });
$('#demo').hidden = !mocked;
renderEmpty(); renderPanel(); setView('search'); syncPanel();
$('#queue').append(h('div', { class: 'empty', id: 'queue-empty' }, h('h2', { text: 'Nothing downloading yet' }),
  h('p', { text: 'Pick a manga, choose its chapters, then press Download.' })));
listen('download-progress', onProgress);
S.settings = { outputDir: '', device: '', grayscale: true, splitSpreads: true, cropMargins: true, rtl: true, preferListadoManga: true, lang: 'en', eurocomicsUrl: '', suwayomiUrl: '' };
try {
  [S.settings, S.devices] = await Promise.all([invoke('get_settings'), invoke('list_devices')]);
} catch (e) {
  fail('Could not load settings', String(e), 'Restart the app; default options are used until then');
}
