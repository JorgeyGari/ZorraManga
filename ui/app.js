import { invoke, listen, mocked, openExternal } from './api.js';
import { startI18n, setUiLang, uiLang, t } from './i18n.js';
import { mascot } from './mascot.js';
import { NOTES } from './whatsnew.js';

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
// "12 chapters"; empty string when the count is unknown (null, undefined, not a number), so nothing ever prints "null".
const plural = (n, w) => (n == null || n === '' || Number.isNaN(Number(n)) ? '' : `${n} ${w}${Number(n) === 1 ? '' : 's'}`);
const lbl = (One, c) => (c?.number == null || c.number === '' ? One : `${One} ${c.number}`);
// replaceChildren would print "false"/"null"; drop them.
const put = (el, ...kids) => el.replaceChildren(...kids.flat().filter((k) => k != null && k !== false));
const nice = (s) => (s ? s[0].toUpperCase() + s.slice(1).toLowerCase().replaceAll('_', ' ') : '');
const plain = (html) => new DOMParser().parseFromString(String(html || '').replace(/<br\s*\/?>/gi, ' '), 'text/html').body.textContent.trim();
// "es-419" becomes "Spanish (Latin America)", "pt-BR" "Portuguese (Brazil)"; the raw code stays as the fallback
const DNS = {};
const dn = () => (DNS[uiLang()] ??= (() => { try { return new Intl.DisplayNames([uiLang()], { type: 'language', languageDisplay: 'standard' }); } catch { return null; } })());
const langName = (c) => {
  if (String(c).toLowerCase() === 'all') return 'All languages';
  try { return dn()?.of(String(c).toLowerCase() === 'es-la' ? 'es-419' : c) || c; } catch { return c; } // MangaDex 'es-la' = Latin America
};
const SRC = { mangadex: 'MangaDex', bato: 'Bato', eurocomics: 'Eurocomics', suwayomi: 'Suwayomi', mangapill: 'MangaPill', weebcentral: 'WeebCentral', mangakatana: 'MangaKatana', mangaread: 'MangaRead', sushiscan: 'Sushi-Scan', leercapitulo: 'LeerCapitulo', mangaoni: 'MangaOni' };
const narrow = matchMedia('(max-width: 899px)');

const S = {
  settings: null, devices: [], manga: null, results: [], query: '', page: 1, hasNext: false, seq: 0, panelOpen: false,
  jobs: new Map(), early: new Map(), tg: null, tgBusy: false, tgMsg: '', feed: null,
};
const isVol = () => S.sources?.[S.src]?.source === 'eurocomics'; // Eurocomics lists whole volumes, not chapters
const words = (vol) => (vol ? ['Volume', 'volume'] : ['Chapter', 'chapter']);
const isTg = (e) => /^Connect Telegram/i.test(String(e));
const FETCH_MSGS = {
  search: ['Looking through the shelves…', 'Opening the catalogue…', 'Finding your manga…'],
  sources: ['Asking the sources…', 'Checking Eurocomics…', 'Reading the catalogues…'],
  chapters: ['Finding your chapters…', 'Counting the pages…', 'Opening the list…'],
  metadata: ['Gathering details…', 'Reading the credits…', 'Checking the editions…'],
  feed: ['Filling the shelves…', 'Picking a few favourites…', 'Opening the catalogue…'],
};
const rnd = (a, b) => a + Math.random() * (b - a);
const pick = (a) => a[Math.floor(Math.random() * a.length)];
const shuffle = (a) => { a = [...a]; for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; } return a; };

// Chips that left the DOM release their timers right away (a MutationObserver sees the removal).
const liveChips = new Set();
window.__fetchLive = liveChips; // exposed for the leak check in tests
function stopChip(c) { clearInterval(c._rot); clearTimeout(c._fl); liveChips.delete(c); }
new MutationObserver(() => { for (const c of liveChips) if (!c.isConnected) stopChip(c); }).observe(document.body, { childList: true, subtree: true });

function fetchChip(kind, label) {
  const msgs = FETCH_MSGS[kind];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  // messages come from a shuffled bag, so none repeats twice in a row
  let bag = [], last = null;
  const nextMsg = () => {
    if (!bag.length) { bag = shuffle(msgs); if (bag[0] === last && bag.length > 1) bag.push(bag.shift()); }
    return (last = bag.shift());
  };
  const text = h('span', { class: 'fetch-text', 'aria-hidden': 'true', text: reduced ? msgs[0] : nextMsg() });
  const el = h('span', { class: 'fetch-chip', role: 'status', 'aria-live': 'polite' },
    h('span', { class: 'fetch-track', 'aria-hidden': 'true' }, h('span', { class: 'fetch-sway' }, h('span', { class: 'girl' }))), text,
    h('span', { class: 'sr-only', text: label }));
  if (reduced) return el; // still frame, no timers

  // each chip runs one of the girl's cycles, at its own speed and facing
  const cyc = pick(['idle', 'run', 'jump', 'melee', 'shoot', 'slide']), flip = Math.random() < 0.5, bob = pick(['sine', 'hop', 'still']);
  const cycle = +rnd(0.8, 1.3).toFixed(2); // speed multiplier over the cycle's base
  el.querySelector('.girl').classList.add(`girl-${cyc}`);
  el.classList.add(`bob-${bob}`);
  if (flip) el.classList.add('flip');
  el.style.setProperty('--speed', String(cycle));
  el.style.setProperty('--bobdur', `${rnd(1.2, 2.2).toFixed(1)}s`);
  Object.assign(el.dataset, { cycle, cyc, flip, bob });

  el._rot = setInterval(() => { text.textContent = nextMsg(); }, 1700);
  const schedule = () => {
    el._fl = setTimeout(() => {
      const fl = pick(['fl-fast', 'fl-sway']); // a quick faster cycle or a 3px sway
      el.classList.add(fl);
      el._fl = setTimeout(() => { el.classList.remove(fl); schedule(); }, rnd(1000, 2000));
    }, rnd(3000, 7000));
  };
  schedule();
  liveChips.add(el);
  return el;
}

/* ---------- toasts (achievement style) ---------- */
const ICONS = {
  gold: '<path d="M7 4h10v5a5 5 0 0 1-10 0zM7 6H4v2a3 3 0 0 0 3 3M17 6h3v2a3 3 0 0 1-3 3M12 14v3M8.5 20h7"/>',
  aqua: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  error: '<path d="M12 6v8M12 18v.5"/>',
};
function toast(title, text = '', kind = 'gold', action = null) {
  const box = $('#toasts');
  const medal = h('span', { class: 'medal', 'aria-hidden': 'true' });
  medal.innerHTML = `<svg viewBox="0 0 24 24">${ICONS[kind]}</svg>`; // static strings only
  const t = h('div', { class: `toast ${kind}`, role: kind === 'error' ? 'alert' : 'status' }, medal,
    h('div', {}, h('strong', { text: title }), text && h('p', { text }),
      action && h('button', { type: 'button', class: 'pill small primary', text: action.label, onclick: (e) => { e.stopPropagation(); action.run(); close(); } })));
  const close = () => { t.classList.add('out'); setTimeout(() => t.remove(), 260); };
  t.addEventListener('click', close);
  box.prepend(t);
  while (box.children.length > 4) box.lastChild.remove();
  setTimeout(close, kind === 'error' ? (action ? 15000 : 10000) : 5000);
}
const openTgSettings = () => openSheet('tg');
const fail = (what, err, hint) => (isTg(err)
  ? toast(what, String(err), 'error', { label: 'Open settings', run: openTgSettings })
  : toast(what, `${err}. ${hint}`, 'error'));
const errBox = (what, err, hint, retry) => h('div', { class: 'error', role: 'alert' },
  h('h3', { text: what }), h('p', { text: isTg(err) ? String(err) : `${err}. ${hint}` }),
  isTg(err) && h('button', { type: 'button', class: 'pill small primary', onclick: openTgSettings, text: 'Open settings' }),
  retry && h('button', { type: 'button', class: 'pill small', onclick: retry, text: 'Try again' }));

/* ---------- covers ---------- */
function cover(m) {
  const c = h('div', { class: 'cover' });
  if (m.coverUrl) {
    const i = h('img', { src: m.coverUrl, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer' });
    i.onerror = () => i.remove(); // leaves the plain neutral skeleton
    c.append(i);
  }
  return c;
}

/* ---------- views, dock ---------- */
function setView(v) {
  $('#v-search').hidden = v !== 'search';
  $('#v-book').hidden = v !== 'book';
  $('#v-queue').hidden = v !== 'queue';
  const dock = v === 'book' ? 'search' : v; // the open book belongs to browsing
  document.querySelectorAll('.dbtn[data-go]').forEach((b) => {
    if (b.dataset.go === dock) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
  });
  $('#main').scrollTop = 0; scrollTo(0, 0);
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
  if (go === 'setup') return openWizard();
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
  if (page === 1) box.replaceChildren(fetchChip('search', 'Searching manga'));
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

// Search results and discovery rows share this one tile markup.
function tile(m) {
  const c = cover(m);
  c.append(h('span', { class: 'name', text: m.title }));
  return h('button', {
    type: 'button', class: 'tile' + (S.manga?.id === m.id ? ' sel' : ''), 'data-id': m.id,
    'aria-pressed': String(S.manga?.id === m.id), 'aria-label': m.title, onclick: () => selectManga(m),
  }, h('span', { class: 'book' }, h('span', { class: 'art' }, c)));
}

function shelf(key, title, items) {
  const list = h('ul', { class: 'feed-scroll', tabindex: '0', 'aria-label': title }, items.map((m) => h('li', {}, tile(m))));
  const arrow = (dir, label) => h('button', { type: 'button', class: `shelf-arrow ${dir}`, 'aria-label': `${label} ${title}`, text: dir === 'prev' ? '‹' : '›',
    onclick: () => list.scrollBy({ left: (dir === 'prev' ? -1 : 1) * list.clientWidth * 0.85, behavior: 'smooth' }) });
  const prev = arrow('prev', 'Scroll left,'), next = arrow('next', 'Scroll right,');
  const sync = () => { prev.hidden = list.scrollLeft < 4; next.hidden = list.scrollLeft + list.clientWidth >= list.scrollWidth - 4; };
  list.addEventListener('scroll', sync, { passive: true });
  new ResizeObserver(sync).observe(list);
  return h('section', { class: 'feed-row', 'aria-labelledby': `feed-${key}` }, h('h2', { id: `feed-${key}`, text: title }), h('div', { class: 'shelf' }, prev, list, next));
}

function renderEmpty() {
  const f = S.feed;
  let rows;
  if (f == null) {
    rows = h('div', { class: 'feed' }, fetchChip('feed', 'Loading suggestions'), h('div', { class: 'feed-skel' }, [0, 1, 2, 3, 4, 5].map(() => h('div', { class: 'tile', 'aria-hidden': 'true' }, h('span', { class: 'art ghost-tile' })))));
  } else if (typeof f === 'string') {
    rows = h('p', { class: 'inline-err' }, 'Could not load suggestions. ', h('button', { type: 'button', class: 'link', text: 'Try again', onclick: loadFeed }));
  } else {
    const shelves = [
      ['recent', f.recentLabel || 'Recently added/updated', f.recent],
      ['popular', 'Popular', f.popular],
      ...(Array.isArray(f.genres) ? f.genres.map((g) => [`g-${g.genre.replace(/\W+/g, '-')}`, `Popular in ${g.genre}`, g.items]) : []),
    ];
    rows = shelves.map(([key, title, items]) => Array.isArray(items) && items.length ? shelf(key, title, items) : null);
  }
  put($('#results'), h('p', { class: 'hint home-prompt', text: 'Search for a manga to start' }), rows);
}

async function loadFeed() {
  try {
    const f = await invoke('home_feed');
    S.feed = f && typeof f === 'object' ? f : 'No suggestions came back';
  } catch (e) {
    S.feed = String(e); // inside the app a failed feed is an error row, never sample data
  }
  if (!$('#q').value.trim()) renderEmpty();
}

function renderResults() {
  const box = $('#results');
  if (!S.results.length) {
    return put(box, h('div', { class: 'empty' }, h('h2', { text: `No manga found for "${S.query}"` }),
      h('p', { text: 'Check the spelling or try the original title.' })));
  }
  put(box, h('div', { class: 'grid' }, S.results.map(tile)),
    S.hasNext && h('button', { type: 'button', class: 'pill more', text: 'Show more results', onclick: () => search(S.page + 1) }));
}

/* ---------- open book (details) + panel (sources, chapters, download) ---------- */
function selectManga(m) {
  if (S.manga?.id === m.id) return openBook();
  S.manga = m; S.sources = null; S.src = -1; S.chapters = null; S.sel = new Set(); S.last = -1; S.meta = null;
  document.querySelectorAll('.tile').forEach((t) => {
    const on = t.dataset.id == m.id;
    t.classList.toggle('sel', on);
    t.setAttribute('aria-pressed', String(on));
  });
  renderBook();
  renderPanel();
  openBook();
  loadSources();
  loadMeta();
}

// The shelf hides while a book is open; closing restores the shelf where the user left it.
function openBook() {
  if ($('#v-book').hidden && !$('#v-search').hidden) S.shelfY = scrollY || $('#main').scrollTop;
  setView('book');
  closePanel();
  $('#h-title').focus();
}
function closeBook() {
  setView('search');
  scrollTo(0, S.shelfY || 0); $('#main').scrollTop = S.shelfY || 0;
  $('#results .sel')?.focus({ preventScroll: true });
}

function renderBook() {
  const m = S.manga;
  put($('#v-book'),
    h('div', { class: 'book-bar' },
      h('button', { type: 'button', class: 'pill ghost small', text: 'Back to shelf', onclick: closeBook }),
      h('button', { type: 'button', class: 'pill primary small choose', text: 'Choose chapters', onclick: () => { openPanel(); ($('#sources .src') || $('.p-back'))?.focus(); } })),
    h('div', { class: 'spread swap' },
      h('div', { class: 'leaf leaf-l' },
        h('div', { class: 'plate' }, cover(m)),
        h('section', { class: 'sec', id: 'vols', 'aria-labelledby': 'h-vol', hidden: true }, h('h3', { id: 'h-vol', text: 'Volumes' }), h('div', { id: 'volbox' }))),
      h('div', { class: 'leaf leaf-r' },
        h('h2', { id: 'h-title', tabindex: '-1', text: m.title }), h('p', { class: 'native', id: 'h-native', lang: 'ja', text: m.titleNative || '' }),
        h('div', { class: 'chips', id: 'h-chips' }),
        h('div', { class: 'syn', id: 'syn' }),
        h('section', { class: 'sec', 'aria-labelledby': 'h-det' }, h('h3', { id: 'h-det', text: 'Details' }), h('div', { id: 'details' }))),
      // the shut cover that turns open on the spine; replays whenever the view is shown again
      h('div', { class: 'flap', 'aria-hidden': 'true' }, cover(m))));
  paintHero(m.title, m.titleNative, m.status, m.year, plain(m.description));
  renderDetails(); renderVolumes();
}

function renderPanel() {
  const p = $('#panel');
  const m = S.manga;
  if (!m) {
    return p.replaceChildren(h('div', { class: 'p-empty' }, h('h2', { text: 'Nothing selected yet' }),
      h('p', { text: 'Pick a book to see its sources and chapters here.' })));
  }
  p.replaceChildren(
    h('button', { type: 'button', class: 'pill ghost small p-back', text: 'Back', onclick: () => { closePanel(); ($('#v-book:not([hidden]) .choose') || $('#results .sel'))?.focus(); } }),
    h('div', { class: 'p-scroll swap' },
      h('div', { class: 'p-head' }, cover(m),
        h('div', {}, h('h2', { id: 'p-title', text: m.title }), h('button', { type: 'button', class: 'link', text: 'Show details', onclick: openBook }))),
      h('section', { class: 'sec', 'aria-labelledby': 'h-src' }, h('h3', { id: 'h-src', text: 'Sources' }), h('div', { id: 'sources' })),
      h('section', { class: 'sec', 'aria-labelledby': 'h-ch' }, h('h3', { id: 'h-ch', text: 'Chapters' }), h('div', { id: 'chapters' }))),
    h('div', { class: 'p-foot' },
      h('label', { class: 'check', id: 'packRow', hidden: true }, h('input', { type: 'checkbox', id: 'pack', checked: !!S.settings?.packSingle, onchange: syncChapters }), h('span', { class: 'mini' }), 'Pack into one book'),
      h('label', { class: 'split', id: 'splitRow', hidden: true }, 'Large selection: split into ', h('select', { id: 'parts' })),
      h('button', { type: 'button', id: 'dl', class: 'pill primary', onclick: download })));
  renderSources(); renderChapters();
}

function paintHero(title, native, status, year, summary) {
  $('#h-title').textContent = title;
  $('#p-title') && ($('#p-title').textContent = title);
  $('#h-native').textContent = native || '';
  $('#h-chips').replaceChildren(...[nice(status), year].filter(Boolean).map((t) => h('span', { class: 'chip', text: String(t) })));
  put($('#syn'), h('p', { class: 'synopsis', text: summary || 'No synopsis available.' }));
}

/* ---------- merged metadata ---------- */
const PROV = { anilist: 'AniList', mal: 'MyAnimeList', myanimelist: 'MyAnimeList', listadomanga: 'ListadoManga', mangadex: 'MangaDex' };
const prov = (p) => PROV[String(p).toLowerCase()] || nice(String(p));
const FIELDS = { title: 'Title', titleOriginal: 'Original title', summary: 'Synopsis', authors: 'Authors', artists: 'Artists', publisher: 'Publisher', status: 'Status', year: 'Year', startDate: 'Start date', volumes: 'Volumes', chapters: 'Chapters', score: 'Score', genres: 'Genres', tags: 'Tags', demographic: 'Demographic', ageRating: 'Age rating', rtl: 'Reading direction', coverUrl: 'Cover', volumeInfo: 'Volume details', altTitles: 'Alternative titles' };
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
    return box.replaceChildren(fetchChip('metadata', 'Gathering manga details'), h('div', { class: 'skel' },
      [92, 70, 84, 56].map((w) => h('i', { class: 'line', style: `width:${w}%` }))));
  }
  if (typeof d === 'string') return box.replaceChildren(errBox('Could not load details', d, 'The basic info above is still shown', loadMeta));
  const fs = d.fieldSources || {};
  const rows = [
    ['Authors', 'authors', d.authors], ['Artists', 'artists', d.artists], ['Publisher', 'publisher', d.publisher],
    ['Status', 'status', nice(d.status)], ['Year', d.startDate ? 'startDate' : 'year', d.startDate ? fmtDate(d.startDate) : d.year],
    ['Volumes', 'volumes', d.volumes || null], ['Chapters', 'chapters', d.chapters || null], ['Score', 'score', d.score != null ? `${Number(d.score).toFixed(1)} out of 10` : null],
    ['Demographic', 'demographic', nice(d.demographic)], ['Age rating', 'ageRating', d.ageRating],
    ['Reading direction', 'rtl', d.rtl == null ? null : d.rtl ? 'Right to left' : 'Left to right'],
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

async function loadSources(keep = false) {
  const m = S.manga;
  const prev = keep ? S.sources?.[S.src]?.sourceId : null; // a silent refresh keeps the chosen source
  if (!keep) renderSources();
  try {
    const r = await invoke('find_sources', { manga: m });
    if (m !== S.manga) return;
    S.sources = r;
    if (prev) S.src = r.findIndex((x) => x.sourceId === prev);
    preferSpanish();
    renderSources();
    if (r.length === 1 && S.src < 0) setSource(0);
  } catch (e) {
    if (m !== S.manga || keep) return;
    S.sources = e;
    renderSources();
  }
}

function tgCta() {
  if (!S.tg || S.tg.state === 'ready') return null;
  return h('div', { class: 'src dim', role: 'group', 'aria-label': 'Eurocomics, not connected' },
    h('b', { text: 'Eurocomics' }), h('small', { text: 'Connect Telegram to search Eurocomics' }),
    h('button', { type: 'button', class: 'pill small', text: 'Open settings', onclick: openTgSettings }));
}

function renderSources() {
  const box = $('#sources');
  if (!box) return;
  const s = S.sources, cta = tgCta();
  if (s == null) return put(box, fetchChip('sources', 'Asking the sources'), cta && h('div', { class: 'srcs' }, cta));
  if (!Array.isArray(s)) return put(box, errBox('Could not find sources', String(s), 'Check the Suwayomi and Bato mirror URLs in settings', loadSources), cta && h('div', { class: 'srcs' }, cta));
  if (!s.length && !cta) return put(box, h('p', { class: 'hint', text: 'No source has this manga. Check the source settings or search another title.' }));
  const per = {}; // single-language tabs of one source (several Eurocomics series) are told apart by title
  const tabs = sourceTabs(s);
  tabs.forEach((t) => { per[t.src] = (per[t.src] || 0) + 1; });
  // Sources without the settings language wait in a dropdown; unknown / multi-language ones count as a match.
  const want = baseLang(S.settings?.lang);
  const has = (t) => t.idxs.some((i) => { const l = baseLang(s[i].lang); return !l || l === 'all' || l === want; });
  const draw = (t) => (t.multi ? multiTab(t, per[t.src] > 1) : singleTab(t, per[t.src] > 1));
  const main = tabs.filter(has), other = tabs.filter((t) => !has(t));
  put(box, !s.length && h('p', { class: 'hint', text: 'No other source has this manga.' }),
    h('div', { class: 'srcs' }, main.map(draw), cta),
    other.length > 0 && !main.length && h('p', { class: 'hint', text: `No source has this manga in ${langName(S.settings?.lang)}.` }),
    other.length > 0 && h('details', { class: 'fold other-srcs', open: other.some((t) => t.idxs.includes(S.src)) },
      h('summary', { text: `Other languages (${other.length})` }), h('div', { class: 'srcs' }, other.map(draw))));
}

// One tab per source and source title; matches that differ only in language share a tab with a language chooser
// (Suwayomi returns one match per extension and language, e.g. "MangaDex via Suwayomi").
function sourceTabs(s) {
  const groups = new Map();
  s.forEach((x, i) => { const k = `${x.source}\u0000${x.title}`; if (!groups.has(k)) groups.set(k, { src: x.source, idxs: [] }); groups.get(k).idxs.push(i); });
  const tabs = [];
  for (const g of groups.values()) {
    if (new Set(g.idxs.map((i) => s[i].lang || '')).size > 1) tabs.push({ ...g, multi: true });
    else g.idxs.forEach((i) => tabs.push({ src: g.src, idxs: [i], multi: false }));
  }
  return tabs;
}
const unitOf = (x) => (x.source === 'eurocomics' ? 'volume' : 'chapter');
// language first, then the count only when the source knows it
const srcInfo = (x, title) => [title && x.title, x.lang ? langName(x.lang) : null, plural(x.chapterCount, unitOf(x))].filter(Boolean).join(', ') || 'Chapters unknown';
const baseLang = (l) => String(l || '').toLowerCase().split('-')[0];

// remembered choice, then the settings language, then English, then the first one
function defaultLangIndex(src, idxs) {
  const s = S.sources, want = baseLang(S.settings?.lang);
  const saved = localStorage.getItem(`srcLang:${src}`);
  const find = (f) => idxs.find((i) => f(s[i].lang || ''));
  return find((l) => l === saved) ?? find((l) => baseLang(l) === want) ?? find((l) => baseLang(l) === 'en') ?? idxs[0];
}

function singleTab(t, withTitle) {
  const i = t.idxs[0], x = S.sources[i];
  return h('button', { type: 'button', class: 'src', 'aria-pressed': String(i === S.src), title: x.title, onclick: () => setSource(i) },
    h('b', { text: SRC[x.source] || x.source }), h('small', { text: srcInfo(x, withTitle) }));
}

// Many languages (MangaDex lists dozens): a dropdown instead of a wall of buttons.
function langSelect(t, label, shown, pick) {
  const sel = h('select', { class: 'lang-select', 'aria-label': label, onchange: () => pick(Number(sel.value)) },
    t.idxs.map((i) => h('option', { value: String(i), text: S.sources[i].lang ? langName(S.sources[i].lang) : 'Unknown language' })));
  sel.value = String(shown);
  return sel;
}

function multiTab(t, withTitle) {
  const s = S.sources, name = SRC[t.src] || t.src, on = t.idxs.includes(S.src);
  const shown = on ? S.src : defaultLangIndex(t.src, t.idxs);
  const pick = (i) => { localStorage.setItem(`srcLang:${t.src}`, s[i].lang || ''); setSource(i); };
  return h('div', { class: 'src multi' + (on ? ' on' : '') },
    h('button', { type: 'button', class: 'tabmain', 'aria-pressed': String(on), title: s[shown].title, onclick: () => pick(shown) },
      h('b', { text: name }), h('small', { text: srcInfo(s[shown], withTitle) })),
    t.idxs.length > 6 ? langSelect(t, `${withTitle ? s[shown].title : name} language`, shown, pick) : h('div', { class: 'langs', role: 'group', 'aria-label': `${withTitle ? s[shown].title : name} language` }, t.idxs.map((i) => h('button', {
      type: 'button', class: 'lang', 'aria-pressed': String(i === S.src), title: s[i].title, onclick: () => pick(i),
    }, s[i].lang ? langName(s[i].lang) : 'Unknown language'))));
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
  const c = S.chapters, vol = isVol(), [One, one] = words(vol);
  const curLang = S.sources?.[S.src]?.lang;
  $('#h-ch').textContent = vol ? 'Volumes' : curLang ? `Chapters in ${langName(curLang)}` : 'Chapters';
  if (S.src < 0) put(box, h('p', { class: 'hint', text: 'Pick a source to list its chapters.' }));
  else if (c == null) put(box, fetchChip('chapters', 'Finding your chapters'), h('div', { class: 'skel' }, [1, 2, 3].map(() => h('i'))));
  else if (!Array.isArray(c)) put(box, errBox(`Could not load ${one}s`, String(c), 'Pick another source or try again', () => setSource(S.src)));
  else if (!c.length) put(box, h('p', { class: 'hint', text: `This source has no ${one}s in this language. Change the language in settings or pick another source.` }));
  else {
    const count = h('p', { class: 'count', id: 'count' });
    put(box,
      h('div', { class: 'tools' }, count,
        h('button', { type: 'button', class: 'pill small', text: 'Select all', onclick: () => { c.forEach((x) => S.sel.add(x.id)); syncChapters(); } }),
        h('button', { type: 'button', class: 'pill small ghost', text: 'Clear', onclick: () => { S.sel.clear(); syncChapters(); } }),
        h('form', { class: 'range', onsubmit: (e) => { e.preventDefault(); selectRange(c, vol); } },
          h('input', { id: 'range', type: 'text', autocomplete: 'off', spellcheck: 'false', placeholder: `${vol ? 'Volumes' : 'Chapters'}: 1-20, 25, 30-40`, 'aria-label': `Pick ${one}s by number or interval`, 'aria-describedby': 'rangeMsg' }),
          h('button', { type: 'submit', class: 'pill small', text: 'Select' })),
        h('p', { class: 'hint small', id: 'rangeMsg', role: 'status' })),
      h('ul', { class: 'chaps' }, c.map((x, i) => {
        const cb = h('input', { type: 'checkbox', 'aria-label': `${lbl(One, x)}${x.title ? ', ' + x.title : ''}` });
        cb.checked = S.sel.has(x.id);
        cb.addEventListener('click', (e) => {
          const [a, b] = e.shiftKey && S.last >= 0 ? [Math.min(S.last, i), Math.max(S.last, i)] : [i, i];
          for (let k = a; k <= b; k++) cb.checked ? S.sel.add(c[k].id) : S.sel.delete(c[k].id);
          S.last = i; syncChapters();
        });
        return h('li', { class: 'chap', 'data-id': x.id, onclick: (e) => { if (e.target !== cb) cb.click(); } }, cb, h('span', { class: 'box' }),
          h('span', { class: 't' }, h('b', { text: lbl(One, x) }), x.title && h('span', { text: x.title, title: x.title })),
          x.pages != null && h('span', { class: 'p', text: plural(x.pages, 'page') }));
      })));
  }
  syncChapters();
}

function syncChapters() {
  const c = Array.isArray(S.chapters) ? S.chapters : [];
  const [, one] = words(isVol());
  document.querySelectorAll('.chap').forEach((li) => {
    const on = S.sel.has(li.dataset.id);
    li.classList.toggle('on', on);
    li.firstChild.checked = on;
  });
  const n = S.sel.size;
  const cnt = $('#count');
  if (cnt) cnt.textContent = `${n} of ${plural(c.length, one)} selected`;
  const b = $('#dl');
  if (b) { b.disabled = !n; b.textContent = n ? `Download ${plural(n, one)}` : `Download ${one}s`; }
  const pr = $('#packRow');
  if (pr) pr.hidden = n < 2 || isVol(); // volumes are already one book each
  const sr = $('#splitRow');
  if (sr) {
    sr.hidden = pr.hidden || !$('#pack').checked || n <= BOOK_MAX;
    if (!sr.hidden) {
      const sel = $('#parts'), top = Math.min(10, Math.floor(n / 2)), def = Math.min(top, Math.ceil(n / BOOK_MAX));
      sel.replaceChildren(...Array.from({ length: top }, (_, i) => h('option', { value: String(i + 1), text: i ? `${i + 1} books (about ${Math.ceil(n / (i + 1))} ${one}s each)` : '1 book', selected: i + 1 === def })));
    }
  }
}

const BOOK_MAX = 30; // above this many chapters in one packed book, offer to split

// "1-20, 25, 30-40" -> select chapters by number; unnumbered chapters are never matched.
function selectRange(c, vol) {
  const msg = $('#rangeMsg'), [, one] = words(vol);
  const parts = $('#range').value.split(/[,;]/).map((t) => t.trim()).filter(Boolean);
  const bad = parts.filter((t) => !/^\d+(\.\d+)?(\s*-\s*\d+(\.\d+)?)?$/.test(t));
  if (!parts.length || bad.length) { msg.textContent = `Type numbers like 1-20, 25 (not "${bad[0] ?? ''}").`; return; }
  let hit = 0;
  for (const t of parts) {
    const [a, b = a] = t.split('-').map(parseFloat), lo = Math.min(a, b), hi = Math.max(a, b);
    for (const x of c) { const v = parseFloat(x.number); if (v >= lo && v <= hi) { S.sel.add(x.id); hit++; } }
  }
  msg.textContent = hit ? '' : `No ${one} matches that.`;
  syncChapters();
}

function rangeText(chs, vol) {
  const [One] = words(vol);
  if (chs.length === 1) return lbl(One, chs[0]);
  return `${One}s ${chs[0].number ?? '?'} to ${chs.at(-1).number ?? '?'}`;
}

// Volumes come without a table of contents. Resolves { answer, remember }; Escape counts as "no, this time".
function askInfer() {
  const modal = $('#inferModal'), back = $('#inferBackdrop'), opener = document.activeElement;
  $('#inferRemember').checked = false;
  return new Promise((resolve) => {
    const done = (answer, remember) => {
      modal.inert = true; modal.classList.remove('open'); back.hidden = true;
      modal.removeEventListener('keydown', key);
      opener?.focus?.();
      resolve({ answer, remember });
    };
    const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); done(false, false); } };
    modal.addEventListener('keydown', key);
    $('#inferYes').onclick = () => done(true, $('#inferRemember').checked);
    $('#inferNo').onclick = () => done(false, $('#inferRemember').checked);
    modal.inert = false; modal.classList.add('open'); back.hidden = false;
    $('#inferNo').focus();
  });
}

async function saveInfer(v) {
  const next = { ...S.settings, inferChapters: v };
  // Telegram keys change only through tg_set_credentials; the backend keeps the stored ones.
  delete next.telegramApiId; delete next.telegramApiHash; delete next.eurocomicsUrl; delete next.telegramChannel;
  await invoke('set_settings', { settings: next });
  S.settings = { ...S.settings, ...next };
}

async function download() {
  const x = S.sources?.[S.src];
  const chs = S.chapters.filter((c) => S.sel.has(c.id));
  if (!x || !chs.length) return;
  const b = $('#dl');
  b.disabled = true;
  try {
    let infer = null; // only volumes lack a table of contents
    if (isVol()) {
      infer = S.settings?.inferChapters ?? null;
      if (infer === null) {
        const r = await askInfer();
        infer = r.answer;
        if (r.remember) {
          try { await saveInfer(infer); } catch (e) { fail('Settings not saved', String(e), 'Check that the output folder exists and can be written to'); }
        }
      }
    }
    const pack = chs.length > 1 && !isVol() && $('#pack')?.checked;
    const parts = pack && !$('#splitRow').hidden ? Number($('#parts').value) || 1 : 1;
    // balanced contiguous slices, one packed book (job) each
    for (let k = 0, from = 0; k < parts; k++) {
      const part = chs.slice(from, from += Math.ceil((chs.length - from) / (parts - k)));
      const jobId = await invoke('start_download', { manga: S.manga, source: x.source, sourceId: x.sourceId, chapterIds: part.map((c) => c.id), lang: x.lang || null, pack: !!pack, infer });
      addJob(jobId, S.manga, part, isVol());
    }
    S.sel.clear(); syncChapters();
    closePanel(); setView('queue');
  } catch (e) {
    fail('Download did not start', String(e), 'Check the output folder in settings and try again');
    syncChapters();
  }
}

/* ---------- download queue ---------- */
const STATE_TXT = { queued: 'Waiting', waiting: 'Waiting', done: 'Saved', cancelled: 'Cancelled' };
const fmtBytes = (n) => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.round(n / 1e6)} MB`);

function addJob(id, manga, chs, vol) {
  const [One, one] = words(vol);
  const job = { id, manga, chs, vol, rows: new Map(), st: new Map(), notified: false };
  const sub = h('p');
  const cancel = h('button', { type: 'button', class: 'pill small accent', text: 'Cancel', onclick: async () => {
    try { await invoke('cancel_download', { jobId: id }); } catch (e) { fail('Could not cancel', String(e), 'Wait for the current file to finish or close the app'); }
  } });
  const list = h('ul', { class: 'rows', 'aria-label': `${One}s of ${manga.title}` });
  for (const c of chs) {
    const label = `${lbl(One, c)}${vol && c.title ? ', ' + c.title : ''}`;
    const row = h('li', { class: 'row queued' },
      h('div', { class: 'nm' }, h('b', { text: lbl(One, c) }), vol && c.title && h('span', { text: c.title, title: c.title })),
      h('span', { class: 'st', text: STATE_TXT.queued }),
      h('div', { class: 'bar', role: 'progressbar', 'aria-label': label, 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': '0' },
        h('span', { class: 'fill' }), h('span', { class: 'blob' })));
    job.rows.set(c.id, row);
    list.append(row);
  }
  job.sub = sub; job.cancel = cancel; job.one = one;
  job.el = h('section', { class: 'job swap' }, h('div', { class: 'job-h' }, h('div', {}, h('h3', { text: manga.title }), sub), cancel), list);
  S.jobs.set(id, job);
  $('#queue').prepend(job.el);
  $('#queue-empty')?.remove();
  (S.early.get(id) || []).forEach(onProgress);
  S.early.delete(id);
  refreshJob(job);
}

// [status text, percent (undefined = keep), indeterminate]
function describe(p) {
  const unit = p.unit || 'pages';
  switch (p.state) {
    case 'downloading': {
      if (unit === 'percent') {
        const pct = Math.round(p.total ? (p.done / p.total) * 100 : p.done);
        return [p.bytes != null && p.totalBytes ? `${fmtBytes(p.bytes)} of ${fmtBytes(p.totalBytes)}` : `${pct}%`, pct];
      }
      return [`Page ${p.done} of ${p.total}`, p.total ? Math.round((p.done / p.total) * 100) : 0];
    }
    case 'packing':
      if (unit !== 'pages') return ['Packing CBZ', 100];
      return p.total ? [`Preparing pages ${p.done} of ${p.total}`, Math.round((p.done / p.total) * 100)] : ['Opening the archive', 100, true];
    case 'done': return ['Saved', 100];
    case 'error': return [p.error || 'Failed'];
    default: return [STATE_TXT[p.state] || nice(p.state), p.state === 'queued' || p.state === 'waiting' ? 0 : undefined];
  }
}

function onProgress(p) {
  const job = S.jobs.get(p.jobId);
  if (!job) return S.early.set(p.jobId, [...(S.early.get(p.jobId) || []), p]);
  const row = job.rows.get(p.chapterId);
  if (!row) return;
  job.st.set(p.chapterId, p);
  const bar = row.lastChild, st = row.children[1];
  const [txt, pct0, indet] = describe(p);
  const pct = pct0 ?? (Number(bar.dataset.pct) || 0); // errors and cancels keep the bar where it stopped
  bar.dataset.pct = pct;
  row.className = `row ${p.state}${indet ? ' indet' : ''}`;
  st.textContent = txt;
  st.title = p.state === 'done' ? p.path || '' : txt;
  bar.style.setProperty('--p', pct + '%');
  bar.firstChild.style.setProperty('--p', pct + '%');
  bar.lastChild.style.setProperty('--p', pct + '%');
  bar.setAttribute('aria-valuenow', String(pct));
  bar.setAttribute('aria-valuetext', txt);
  refreshJob(job);
}

function refreshJob(job) {
  const n = { done: 0, error: 0, cancelled: 0 };
  job.st.forEach((p) => { if (p.state in n) n[p.state]++; });
  const fin = n.done + n.error + n.cancelled;
  job.sub.textContent = `${n.done} of ${plural(job.chs.length, job.one)} done` + (n.error ? `, ${n.error} failed` : '');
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
  if (doneChs.length) toast('Downloaded', `${rangeText(doneChs, job.vol)} of ${job.manga.title}`, 'gold');
  if (n.error) {
    const first = [...job.st.values()].find((p) => p.state === 'error');
    fail(`${plural(n.error, job.one)} failed`, first.error || 'Unknown error', 'Check your connection and the output folder in settings, then download them again');
  }
  if (!doneChs.length && !n.error) toast('Download cancelled', job.manga.title, 'aqua');
}

/* ---------- Telegram (Eurocomics login) ---------- */
const tgStatus = async () => {
  try { return await invoke('tg_status'); } catch (e) { return { state: 'error', phone: null, channel: null, error: String(e) }; }
};
// Eurocomics results only exist once Telegram is connected, so look again when that changes.
function setTg(st) {
  const was = S.tg?.state;
  S.tg = st;
  renderTgWarn();
  if (!S.manga) return;
  if (was && was !== 'ready' && st.state === 'ready') loadSources(true);
  if (was === 'ready' && st.state !== 'ready' && Array.isArray(S.sources)) { // logged out: drop Eurocomics, the CTA takes its place
    const cur = S.sources[S.src];
    S.sources = S.sources.filter((x) => x.source !== 'eurocomics');
    S.src = cur ? S.sources.indexOf(cur) : -1;
    if (S.src < 0) { S.chapters = null; S.sel = new Set(); renderChapters(); }
  }
}
async function refreshTg() { setTg(await tgStatus()); renderTg(); renderSources(); }

// fn reads the inputs synchronously, so call it before the busy re-render wipes them.
async function tgRun(fn) {
  let pending;
  try { pending = Promise.resolve(fn()); } catch (e) { pending = Promise.reject(e); }
  S.tgBusy = true; S.tgMsg = ''; renderTg();
  try { await pending; } catch (e) { S.tgMsg = String(e); }
  setTg(await tgStatus()); S.tgBusy = false;
  renderTg(); renderSources();
  focusTg();
}
const focusTg = () => $('#tgBox input:not([disabled]), #tgBox button:not([disabled])')?.focus();

// one chat name per line: trimmed, empty lines dropped, case-insensitive duplicates dropped
const parseChannels = (text) => {
  const seen = new Set();
  return text.split('\n').map((x) => x.trim()).filter((x) => x && !seen.has(x.toLowerCase()) && seen.add(x.toLowerCase()));
};
// a chat that was not found is a soft warning under the field, the connection stays ready
function renderTgWarn() {
  const box = $('#tgWarn');
  if (box) put(box, S.tg?.state === 'ready' && S.tg.error && h('p', { class: 'tg-warn', text: S.tg.error }));
}
function renderTg() {
  const box = $('#tgBox');
  if (!box) return;
  const st = S.tg, busy = S.tgBusy;
  if (!st) return put(box, h('p', { class: 'hint', text: 'Checking Telegram' }));
  const fld = (id, label, a = {}) => h('label', { class: 'field' }, label,
    h('input', { id, type: 'text', autocomplete: 'off', spellcheck: 'false', disabled: busy, ...a }));
  const btn = (label, fn, cls = 'primary') => h('button', { type: 'button', class: `pill ${cls}`, disabled: busy, 'aria-busy': busy ? 'true' : null, text: label, onclick: () => tgRun(fn) });
  const link = h('a', { href: 'https://my.telegram.org/apps', target: '_blank', rel: 'noopener noreferrer', text: 'my.telegram.org',
    onclick: (e) => { e.preventDefault(); openExternal('https://my.telegram.org/apps'); } });
  const val = (id) => $(id).value.trim();
  let body;
  switch (st.state) {
    case 'needs-credentials':
      body = [h('p', { class: 'hint' }, 'You need an API ID and an API hash from Telegram. Create them at ', link, ' under API development tools'),
        fld('tgApiId', 'API ID', { inputmode: 'numeric', value: S.settings?.telegramApiId ?? '' }),
        fld('tgApiHash', 'API hash', { type: 'password' }),
        btn('Save keys', () => {
          const id = Number(val('#tgApiId'));
          if (!Number.isInteger(id) || id <= 0) throw 'The API ID is a number, like 1234567. Copy it from my.telegram.org.';
          return invoke('tg_set_credentials', { apiId: id, apiHash: val('#tgApiHash') });
        })];
      break;
    case 'needs-login':
      body = [fld('tgPhone', 'Phone number (with country code)', { type: 'tel', inputmode: 'tel', placeholder: '+34600123456', value: st.phone || '' }),
        btn('Send code', () => invoke('tg_send_code', { phone: val('#tgPhone') }))];
      break;
    case 'needs-code':
      body = [h('p', { class: 'hint', text: `Telegram sent a code${st.phone ? ' to ' + st.phone : ''}. Look for it in your Telegram app.` }),
        fld('tgCode', 'Login code', { inputmode: 'numeric' }),
        btn('Confirm', () => invoke('tg_submit_code', { code: val('#tgCode') }))];
      break;
    case 'needs-password':
      body = [h('p', { class: 'hint', text: 'This account uses two-step verification.' }),
        fld('tgPass', 'Two-step password', { type: 'password' }),
        btn('Confirm', () => invoke('tg_submit_password', { password: $('#tgPass').value }))];
      break;
    case 'ready': {
      const names = st.channels?.length ? st.channels.join(', ') : st.channel;
      body = [h('p', { class: 'tg-ok', text: names ? `Connected to ${names}` : 'Connected to Telegram' }),
        btn('Disconnect', () => invoke('tg_logout'), 'ghost')];
      break;
    }
    default:
      body = [h('p', { class: 'inline-err', role: 'alert', text: st.error || 'Could not reach Telegram.' }), btn('Try again', () => null)];
  }
  put(box, h('div', { class: 'tg-step' }, body, S.tgMsg && h('p', { class: 'inline-err', role: 'alert', text: S.tgMsg })));
}
$('#tgBox').addEventListener('keydown', (e) => {
  if (e.key !== 'Enter' || e.target.tagName !== 'INPUT') return;
  e.preventDefault(); // Enter confirms this step instead of saving the whole form
  $('#tgBox .pill.primary')?.click();
});

/* ---------- settings sheet ---------- */
const LANGS = ['en', 'es', 'es-la', 'pt-br', 'fr', 'de', 'it', 'ru', 'id', 'vi', 'pl', 'tr'];
let sheetOpener = null, sheetGenres = new Set();
function openSheet(section) {
  const f = $('#settingsForm'), s = S.settings;
  sheetOpener = document.activeElement;
  f.outputDir.value = s.outputDir || '';
  f.device.replaceChildren(...S.devices.map((d) => h('option', { value: d.id, text: `${d.name} (${d.width} by ${d.height})` })));
  f.device.value = s.device;
  f.lang.replaceChildren(...(LANGS.includes(s.lang) ? LANGS : [s.lang, ...LANGS]).map((l) => h('option', { value: l, text: langName(l) })));
  f.lang.value = s.lang;
  f.rtl.value = s.rtl == null ? 'auto' : s.rtl ? 'rtl' : 'ltr';
  f.inferChapters.value = s.inferChapters == null ? 'ask' : s.inferChapters ? 'yes' : 'no';
  f.uiLang.value = uiLang();
  for (const k of ['grayscale', 'splitSpreads', 'cropMargins', 'preferListadoManga', 'packSingle', 'minorUpdates', 'showAdult', 'hideEcchi']) f[k].checked = !!s[k];
  sheetGenres = new Set(s.favGenres || []);
  put($('#genrePick'), genrePicker(sheetGenres, 'Favourite genres'));
  f.telegramChannels.value = (s.telegramChannels || []).join('\n');
  f.suwayomiUrl.value = s.suwayomiUrl || ''; f.batoUrl.value = s.batoUrl || '';
  $('#settingsBtn').setAttribute('aria-expanded', 'true');
  $('#backdrop').hidden = false;
  $('#sheet').inert = false;
  $('#sheet').classList.add('open');
  renderTg();
  refreshTg().then(() => { if (section === 'tg') { $('#tg').scrollIntoView({ block: 'start' }); focusTg(); } });
  if (section === 'tg') { $('#tg').scrollIntoView({ block: 'start' }); focusTg(); } else $('#pickFolder').focus();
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
  refreshTg();
}
$('#closeSheet').addEventListener('click', closeSheet);
$('#backdrop').addEventListener('click', closeSheet);
$('#mascotCredit').textContent = mascot.credit;
$('#artCredit').hidden = !mascot.creditUrl;
$('#artCredit').addEventListener('click', (e) => { e.preventDefault(); if (mascot.creditUrl) openExternal(mascot.creditUrl); });
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if ($('#sheet').classList.contains('open')) closeSheet();
  else if (narrow.matches && S.panelOpen) closePanel();
  else if (!$('#v-book').hidden) closeBook();
});
$('#settingsForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const f = e.target;
  const next = {
    ...S.settings, // keeps fields this form does not edit
    outputDir: f.outputDir.value.trim(), device: f.device.value, lang: f.lang.value,
    rtl: f.rtl.value === 'auto' ? null : f.rtl.value === 'rtl',
    inferChapters: f.inferChapters.value === 'ask' ? null : f.inferChapters.value === 'yes',
    grayscale: f.grayscale.checked, splitSpreads: f.splitSpreads.checked, cropMargins: f.cropMargins.checked, preferListadoManga: f.preferListadoManga.checked, packSingle: f.packSingle.checked, minorUpdates: f.minorUpdates.checked, showAdult: f.showAdult.checked, hideEcchi: f.hideEcchi.checked, favGenres: [...sheetGenres],
    telegramChannels: parseChannels(f.telegramChannels.value), suwayomiUrl: f.suwayomiUrl.value.trim(), batoUrl: f.batoUrl.value.trim(),
  };
  // Telegram keys change only through tg_set_credentials; the backend keeps the stored ones.
  delete next.telegramApiId; delete next.telegramApiHash; delete next.eurocomicsUrl; delete next.telegramChannel;
  try {
    await invoke('set_settings', { settings: next });
    S.settings = { ...S.settings, ...next };
    setUiLang(f.uiLang.value);
    closeSheet();
    loadFeed(); // genre shelves may have changed
    toast('Settings saved', 'New downloads use these options.', 'aqua');
  } catch (err) {
    fail('Settings not saved', String(err), 'Check that the output folder exists and can be written to');
  }
});

/* ---------- first-run setup ---------- */
const SETUP_KEY = 'setupDone';
// AniList's genres minus the adult ones. The home page gives the first MAX_GENRES picked their own shelf (MAX_SHELVES in home.rs).
const GENRES = ['Action', 'Adventure', 'Comedy', 'Drama', 'Fantasy', 'Horror', 'Mahou Shoujo', 'Mecha', 'Music', 'Mystery', 'Psychological', 'Romance', 'Sci-Fi', 'Slice of Life', 'Sports', 'Supernatural', 'Thriller'];
const MAX_GENRES = 10;
// Toggle buttons over `set`; repaints itself on every click.
function genrePicker(set, label) {
  const box = h('div', { class: 'wz-genres', role: 'group', 'aria-label': label });
  const paint = () => put(box, GENRES.map((g) => h('button', {
    type: 'button', class: 'pill small ' + (set.has(g) ? 'primary' : 'ghost'), text: g, 'aria-pressed': String(set.has(g)),
    disabled: !set.has(g) && set.size >= MAX_GENRES,
    onclick: () => { set.has(g) ? set.delete(g) : set.add(g); paint(); },
  })));
  paint();
  return box;
}
const girl = (cycle, cls = '') => h('span', { class: `wz-girl ${cls}`, 'aria-hidden': 'true' }, h('span', { class: `girl girl-${cycle}` }));
function openWizard() {
  if ($('#wizard')) return;
  const opener = document.activeElement;
  const s = S.settings;
  const w = { i: 0, outputDir: s.outputDir || '', device: s.device || '', lang: s.lang || 'en', rtl: s.rtl ?? null, pack: !!s.packSingle, adult: !!s.showAdult, genres: new Set(s.favGenres || []) };
  const sel = (key, opts) => {
    const el = h('select', { 'aria-labelledby': 'wzTitle', onchange: () => { w[key] = el.value; } }, opts.map(([v, t]) => h('option', { value: v, text: t })));
    el.value = w[key];
    return el;
  };
  const folderIn = h('input', { type: 'text', readonly: true, placeholder: 'No folder chosen', 'aria-labelledby': 'wzTitle' });
  const RTL = [[null, 'Let the app decide', 'Japanese manga reads right to left, comics left to right. Best choice if unsure.'], [true, 'Right to left', 'Like Japanese manga: start at the back cover side.'], [false, 'Left to right', 'Like Western comics and books.']];
  const langs = (LANGS.includes(w.lang) ? LANGS : [w.lang, ...LANGS]).map((l) => [l, langName(l)]);
  const devs = [['', 'A phone, tablet or computer (no changes)'], ...S.devices.map((d) => [d.id, `${d.name} (${d.width} by ${d.height})`])];
  const steps = [
    { title: 'Welcome!', cycle: 'idle', say: 'Hi! I will help you set things up. It takes about a minute.',
      body: () => [h('p', { text: 'ZorraManga finds a manga, lets you pick chapters, and saves them as files for your e-reader or any comic app. I will ask a few quick questions. You can change every answer later in Settings.' }),
        h('div', { class: 'wz-langs', role: 'group', 'aria-label': 'Language' }, [['en', 'English'], ['es', 'Español']].map(([l, name]) => h('button', {
          type: 'button', class: 'pill small ' + (uiLang() === l ? 'primary' : 'ghost'), lang: l, text: name, 'aria-pressed': String(uiLang() === l),
          onclick: () => { setUiLang(l); w.lang = l; render(); },
        })))] },
    { title: 'Where should downloads go?', cycle: 'run', say: 'Pick a folder you can find again, like Documents.', ok: () => !!w.outputDir,
      body: () => { folderIn.value = w.outputDir; return h('div', { class: 'pathrow' }, folderIn, h('button', { type: 'button', class: 'pill primary', text: 'Choose folder', onclick: async () => {
        try { const dir = await invoke('pick_folder'); if (dir) { w.outputDir = dir; folderIn.value = dir; render(); } } catch (e) { fail('Could not open the folder dialog', String(e), 'Try again, or restart the app'); }
      } })); } },
    { title: 'What do you read on?', cycle: 'jump', say: 'Kobo readers get pages sized to fit their screen.',
      body: () => [sel('device', devs), h('p', { class: 'hint', text: 'Not sure? Keep the first choice. Pages stay as they are.' })] },
    { title: 'Which language do you read in?', cycle: 'melee', say: 'I will look for chapters in this language first.',
      body: () => [sel('lang', langs), h('p', { class: 'hint', text: 'Some manga are missing in some languages. You can switch per series later.' })] },
    { title: 'How do you like to read?', cycle: 'shoot', say: 'This decides which way the pages turn.',
      body: () => h('div', { class: 'wz-opts', role: 'radiogroup', 'aria-labelledby': 'wzTitle' }, RTL.map(([v, t, d]) => h('label', { class: 'wz-opt' },
        h('input', { type: 'radio', name: 'wzrtl', checked: w.rtl === v, onchange: () => { w.rtl = v; } }), h('span', {}, h('strong', { text: t }), h('small', { text: d }))))) },
    { title: 'One book or many files?', cycle: 'slide', say: 'Do you want your chapters together in one book?',
      body: () => [h('p', { text: 'When you download several chapters at once, I can save them in a single book.' }), h('div', { class: 'wz-opts', role: 'radiogroup', 'aria-labelledby': 'wzTitle' },
        [[false, 'One file per chapter', 'Easy to read one by one, and to delete or share a single chapter.'], [true, 'One single book', 'All the chapters you pick go into one file, in reading order.']].map(([v, t, d]) => h('label', { class: 'wz-opt' },
          h('input', { type: 'radio', name: 'wzpack', checked: w.pack === v, onchange: () => { w.pack = v; } }), h('span', {}, h('strong', { text: t }), h('small', { text: d })))))] },
    { title: 'Show 18+ manga?', cycle: 'melee', say: 'Only if you are an adult.',
      body: () => [h('p', { text: 'Search can hide manga rated 18+. The default is to hide them.' }), h('div', { class: 'wz-opts', role: 'radiogroup', 'aria-labelledby': 'wzTitle' },
        [[false, 'No, hide 18+', 'Search shows only all-ages manga.'], [true, 'Yes, I am 18 or older', 'Search also shows adult manga.']].map(([v, t, d]) => h('label', { class: 'wz-opt' },
          h('input', { type: 'radio', name: 'wzadult', checked: w.adult === v, onchange: () => { w.adult = v; } }), h('span', {}, h('strong', { text: t }), h('small', { text: d })))))] },
    { title: 'What do you like to read?', cycle: 'shoot', say: 'Pick a few. They get their own shelves on the home page.',
      body: () => [h('p', { text: `Choose up to ${MAX_GENRES}, or none.` }), genrePicker(w.genres, 'Genres')] },
    { title: 'All set!', cycle: 'jump', say: 'Yay! Go find something good to read.', party: true,
      body: () => h('ul', { class: 'wz-sum' }, [
        ['Save to', w.outputDir || 'Not chosen'], ['Device', devs.find(([v]) => v === w.device)?.[1] || w.device],
        ['Language', langName(w.lang)], ['Reading', RTL.find(([v]) => v === w.rtl)[1]], ['Chapters saved as', w.pack ? 'One single book' : 'One file per chapter'], ['18+ manga', w.adult ? 'Shown' : 'Hidden'], ['Genres', w.genres.size ? [...w.genres].map(t).join(', ') : 'Default shelves'],
      ].map(([k, v]) => h('li', {}, h('span', { class: 'hint', text: k }), h('strong', { text: v })))) },
  ];
  const say = h('p', { class: 'wz-say', 'aria-live': 'polite' });
  const walker = girl('idle', 'wz-walker');
  const confetti = Array.from({ length: 14 }, (_, n) => h('i', { style: `--x:${(n * 7.3) % 100}%;--d:${(n % 5) * .25}s;--c:${['#FF8FB1', '#FFD772', '#3FC1C9', '#8261FF'][n % 4]}` }));
  const stage = h('div', { class: 'wz-stage' }, h('div', { class: 'wz-trail' }, girl('run', 'wz-extra a'), girl('melee', 'wz-extra b'), walker), h('div', { class: 'wz-confetti', 'aria-hidden': 'true' }, confetti), say);
  const title = h('h2', { id: 'wzTitle', tabindex: '-1' });
  const body = h('div', { class: 'wz-body' });
  const dots = h('div', { class: 'wz-dots', 'aria-hidden': 'true' }, steps.map(() => h('i')));
  const back = h('button', { type: 'button', class: 'pill ghost', text: 'Back', onclick: () => { w.i--; render(true); } });
  const next = h('button', { type: 'button', class: 'pill primary', onclick: () => (w.i === steps.length - 1 ? finish() : (w.i++, render(true))) });
  const skip = h('button', { type: 'button', class: 'pill ghost', text: 'Skip for now', onclick: () => close() });
  const card = h('div', { class: 'wz-card', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'wzTitle' }, stage, dots, title, body, h('div', { class: 'actions' }, back, skip, next));
  const root = h('div', { id: 'wizard', class: 'wz-backdrop' }, card);
  function render(focus) {
    const st = steps[w.i];
    walker.style.setProperty('--p', w.i / (steps.length - 1));
    walker.firstChild.className = `girl girl-${st.cycle}`; // a different cycle on every step
    card.classList.toggle('wz-party', !!st.party);
    say.textContent = st.say;
    title.textContent = st.title;
    put(body, st.body());
    body.classList.remove('swap'); void body.offsetWidth; body.classList.add('swap');
    [...dots.children].forEach((d, n) => d.classList.toggle('on', n <= w.i));
    back.hidden = w.i === 0; skip.hidden = w.i === steps.length - 1;
    next.textContent = w.i === steps.length - 1 ? 'Start reading' : w.i === 0 ? "Let's go" : 'Next';
    next.disabled = st.ok ? !st.ok() : false;
    if (focus) title.focus();
  }
  function close() {
    localStorage.setItem(SETUP_KEY, '1');
    root.remove();
    opener?.focus?.();
  }
  async function finish() {
    const out = { ...S.settings, outputDir: w.outputDir, device: w.device, lang: w.lang, rtl: w.rtl, packSingle: w.pack, showAdult: w.adult, favGenres: [...w.genres] };
    delete out.telegramApiId; delete out.telegramApiHash; delete out.eurocomicsUrl; delete out.telegramChannel;
    try {
      await invoke('set_settings', { settings: out });
      S.settings = { ...S.settings, ...out };
      loadFeed(); // re-renders only on the empty home view
      close();
      toast('Setup done', 'You can change these any time in Settings.', 'aqua');
    } catch (e) {
      fail('Settings not saved', String(e), 'Check that the output folder exists and can be written to');
    }
  }
  root.addEventListener('keydown', (e) => { if (e.key === 'Escape') close(); });
  document.body.append(root);
  render(true);
}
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

/* ---------- updates ---------- */
const RELEASES = 'https://github.com/JorgeyGari/ZorraManga/releases/latest';
function showUpdate(open) {
  $('#updModal').inert = !open;
  $('#updModal').classList.toggle('open', open);
  $('#updBackdrop').hidden = !open;
}
// Best effort and silent: the backend returns null when offline or when nothing should be offered.
async function checkUpdate() {
  let u;
  try { u = await invoke('check_update'); } catch { return; }
  if (!u) return;
  $('#updText').textContent = `ZorraManga ${u.version} is available. Download and install now?`;
  $('#updBar').hidden = true;
  $('#updGo').disabled = false;
  $('#updGo').onclick = async () => {
    if (u.manual) { openExternal(RELEASES); showUpdate(false); return; }
    $('#updGo').disabled = $('#updLater').disabled = true;
    const bar = $('#updBar');
    bar.hidden = false; bar.removeAttribute('value');
    const off = await listen('update-progress', (p) => { if (p.total) { bar.max = p.total; bar.value = p.downloaded; } });
    try { await invoke('install_update'); } catch (e) {
      off();
      showUpdate(false); $('#updLater').disabled = false;
      fail('Could not update', String(e), 'Download the new version from the releases page');
    }
  };
  $('#updLater').onclick = () => showUpdate(false);
  showUpdate(true);
  $('#updGo').focus();
}

/* ---------- what's new ---------- */
const SEEN_KEY = 'seenVersion';
// Shown once per new version to people who already use the app; first installs get the setup wizard instead.
// Resolves when the dialog is closed (at once when there is nothing to show).
function showWhatsNew(version, firstRun) {
  const seen = localStorage.getItem(SEEN_KEY);
  if (!version || seen === version) return Promise.resolve();
  localStorage.setItem(SEEN_KEY, version);
  const lines = NOTES[version];
  if (firstRun || !lines) return Promise.resolve();
  const modal = $('#newModal'), back = $('#newBackdrop'), ok = $('#newOk');
  $('#newTitle').textContent = `What's new in ${version}`;
  put($('#newList'), lines.map((l) => h('li', { text: l })));
  const opener = document.activeElement;
  return new Promise((done) => {
    const close = () => {
      modal.inert = true; modal.classList.remove('open'); back.hidden = true;
      modal.removeEventListener('keydown', key);
      opener?.focus?.();
      done();
    };
    // one button: Escape and Enter close, Tab stays inside
    const key = (e) => { if (e.key === 'Escape') close(); else if (e.key === 'Tab') { e.preventDefault(); ok.focus(); } };
    modal.addEventListener('keydown', key);
    ok.onclick = close;
    modal.inert = false; modal.classList.add('open'); back.hidden = false;
    ok.focus();
  });
}

/* ---------- boot ---------- */
$('#searchForm').addEventListener('submit', (e) => { e.preventDefault(); search(1); });
$('#q').addEventListener('input', () => { if (!$('#q').value.trim() && S.results.length) { S.results = []; S.hasNext = false; renderEmpty(); } });
$('#demo').hidden = !mocked;
startI18n();
renderEmpty(); loadFeed(); renderPanel(); setView('search'); syncPanel();
$('#queue').append(h('div', { class: 'empty', id: 'queue-empty' }, h('h2', { text: 'Nothing downloading yet' }),
  h('p', { text: 'Pick a manga, choose its chapters, then press Download.' })));
listen('download-progress', onProgress);
S.settings = { outputDir: '', device: '', grayscale: true, splitSpreads: true, cropMargins: true, rtl: null, preferListadoManga: true, showAdult: false, hideEcchi: false, lang: 'en', telegramChannels: ['Eurocomicss', 'Junior'], suwayomiUrl: '', batoUrl: '', inferChapters: null };
try {
  [S.settings, S.devices] = await Promise.all([invoke('get_settings'), invoke('list_devices')]);
} catch (e) {
  fail('Could not load settings', String(e), 'Restart the app; default options are used until then');
}
refreshTg();
const firstRun = !localStorage.getItem(SETUP_KEY);
if (firstRun) openWizard();
const version = await invoke('app_version').catch(() => '');
if (version) $('#appVersion').textContent = `Version ${version}`;
await showWhatsNew(version, firstRun); // before the update offer
checkUpdate();
