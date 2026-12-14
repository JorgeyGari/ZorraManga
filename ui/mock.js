// Fake backend used when window.__TAURI__ is missing. Same contract as the Rust commands.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');

const PAL = [
  ['#BFE9EC', '#3FC1C9'], ['#FFD6E2', '#FF8FB1'], ['#FFF0C2', '#FFD772'],
  ['#D9D4FF', '#9C8CFF'], ['#CDEFD3', '#6FCF8A'], ['#FFE0CC', '#FF9F6E'],
];

// Cover placeholder: flat pastel, two shapes, title set in the lower third.
function art(title, i) {
  const [bg, fg] = PAL[i % PAL.length];
  const lines = [];
  let cur = '';
  for (const w of title.split(' ')) {
    if ((cur + ' ' + w).trim().length > 11 && cur) { lines.push(cur); cur = w; } else cur = (cur + ' ' + w).trim();
  }
  lines.push(cur);
  const text = lines.slice(0, 3).map((l, n) => `<text x="20" y="${186 + n * 25}" font-family="sans-serif" font-weight="700" font-size="21" fill="#26343F">${esc(l)}</text>`).join('');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 300"><rect width="200" height="300" fill="${bg}"/><circle cx="${i % 2 ? 62 : 138}" cy="104" r="44" fill="${fg}"/><path d="M0 154Q50 126 100 154T200 154V300H0Z" fill="${fg}" opacity=".55"/>${text}</svg>`;
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
}

const RAW = [
  ['Frieren: Beyond Journey\'s End', '葬送のフリーレン', 2020, 'RELEASING', 140, 14, 'After the hero party defeats the Demon King, the elf mage Frieren outlives her friends. Decades later she sets out to understand them, one memory at a time.', ['Adventure', 'Drama', 'Fantasy'], 91],
  ['Dungeon Meshi', 'ダンジョン飯', 2014, 'FINISHED', 97, 14, 'To rescue his sister from a dragon, Laios and his party decide to eat the monsters of the dungeon. Cooking has never been this dangerous.<br>A fantasy comedy with a very serious love of food.', ['Adventure', 'Comedy', 'Fantasy'], 89],
  ['Chainsaw Man', 'チェンソーマン', 2018, 'RELEASING', 190, 20, 'Denji is a broke devil hunter who merges with his pet devil Pochita. Now he fights in exchange for a normal life: bread with jam, and a girlfriend.', ['Action', 'Horror', 'Supernatural'], 85],
  ['Blue Period', 'ブルーピリオド', 2017, 'RELEASING', 82, 15, 'A top student who does everything right finds a painting that changes him. He decides to chase entry to the best art university in Japan.', ['Drama', 'Slice of Life'], 85],
  ['Vinland Saga', 'ヴィンランド・サガ', 2005, 'FINISHED', 219, 27, 'Thorfinn grew up on tales of adventure, then on revenge. A long story about what a warrior does once the fight is over.', ['Action', 'Adventure', 'Historical'], 90],
  ['Yotsuba&!', 'よつばと!', 2003, 'RELEASING', 112, 15, 'Yotsuba is a curious, loud five year old who finds wonder in air conditioners, bicycles and rain. Her neighbors try to keep up.', ['Comedy', 'Slice of Life'], 88],
  ['Spy x Family', 'スパイファミリー', 2019, 'RELEASING', 100, 13, 'A spy builds a fake family for a mission. His daughter reads minds and his wife is an assassin; none of them know about the others.', ['Action', 'Comedy'], 86],
  ['Witch Hat Atelier', 'とんがり帽子のアトリエ', 2016, 'RELEASING', 90, 12, 'Coco dreamed of being a witch but thought magic was only for people born with it. One night she learns the truth, and a secret about spells.', ['Fantasy', 'Mystery'], 88],
  ['Kaiju No. 8', '怪獣8号', 2020, 'RELEASING', 120, 14, 'Kafka cleans up after monsters until he swallows a small creature and gains a monster body. Now he wants to join the force that fights them.', ['Action', 'Sci-Fi'], 80],
  ['Look Back', 'ルックバック', 2021, 'FINISHED', 1, 1, 'Two girls who draw manga become friends and rivals over years of practice. A one shot about what art costs and what it gives back.', ['Drama'], 87],
  ['Monster', 'MONSTER', 1994, 'FINISHED', 162, 18, 'Dr. Tenma saves a boy and years later learns the boy grew into a killer. He chases the man he saved across Europe.', ['Mystery', 'Psychological', 'Thriller'], 90],
  ['Hayate the Combat Butler', 'ハヤテのごとく!', 2004, 'FINISHED', 347, 52, 'Hayate is sold by his parents to pay their debts and ends up as the butler of a rich, headstrong girl. Comedy, parodies and a lot of running.', ['Comedy', 'Romance', 'Shounen'], 79],
];

const MANGA = RAW.map(([title, titleNative, year, status, chapters, volumes, description, genres, score], i) => ({
  id: 1000 + i, title, titleNative, coverUrl: art(title, i), bannerUrl: null, year, status, chapters, volumes, description, genres, score,
}));

let settings = {
  outputDir: '/home/you/Manga', device: 'clara-hd', grayscale: true, splitSpreads: true, cropMargins: true, rtl: null,
  preferListadoManga: true, lang: 'en', telegramApiId: null, telegramApiHash: null, telegramChannels: ['Eurocomicss', 'Junior'],
  suwayomiUrl: 'http://localhost:4567', batoUrl: '', inferChapters: null,
};

const CREDITS = [
  [['Kanehito Yamada'], ['Tsukasa Abe']], [['Ryoko Kui'], ['Ryoko Kui']], [['Tatsuki Fujimoto'], ['Tatsuki Fujimoto']],
  [['Tsubasa Yamaguchi'], ['Tsubasa Yamaguchi']], [['Makoto Yukimura'], ['Makoto Yukimura']], [['Kiyohiko Azuma'], ['Kiyohiko Azuma']],
  [['Tatsuya Endo'], ['Tatsuya Endo']], [['Kamome Shirahama'], ['Kamome Shirahama']], [['Naoya Matsumoto'], ['Naoya Matsumoto']],
  [['Tatsuki Fujimoto'], ['Tatsuki Fujimoto']], [['Naoki Urasawa'], ['Naoki Urasawa']],
];
const ago = (n) => new Date(Date.UTC(2023, 0, 20) + n * 86400000 * 120).toISOString().slice(0, 10);

// Three shapes of answer, by seed: Spanish edition (all providers), non-Spanish (AniList + MAL), AniList only.
// The last manga answers slowly (6s) to exercise the loading state.
async function metadata(m, lang) {
  const i = MANGA.findIndex((x) => x.id === m.id);
  await wait(i === MANGA.length - 1 ? 6000 : 1300);
  const [authors, artists] = CREDITS[i % CREDITS.length];
  const base = {
    title: m.title, titleOriginal: m.titleNative, altTitles: [], summary: m.description, authors: [], artists: [], publisher: null,
    genres: m.genres, tags: [], demographic: null, status: m.status, year: m.year, startDate: null, volumes: null, chapters: m.chapters,
    score: m.score / 10, coverUrl: m.coverUrl, ageRating: null, ids: { anilist: m.id, mal: null, listadomanga: null }, providers: ['anilist'],
    fieldSources: { title: 'anilist', summary: 'anilist', status: 'anilist', score: 'anilist', genres: 'anilist', chapters: 'anilist' },
    volumeInfo: [], links: [], spanishEdition: false, matchConfidence: 1, rtl: null,
  };
  if (i % 3 === 2) return base;
  const vols = Array.from({ length: Math.min(m.volumes, 8) }, (_, k) => ({
    volume: String(k + 1), isbn: `978-84-679-${1000 + i * 10 + k}-${k}`, releaseDate: ago(k), coverUrl: art(`${m.title} ${k + 1}`, i + k + 1),
  }));
  const mid = {
    ...base, authors, artists, volumes: m.volumes, startDate: `${m.year}-03-14`, demographic: 'seinen', ageRating: 'Mature 16+',
    altTitles: [m.titleNative, `${m.title} (official)`, `${m.title.split(' ')[0]} no mono`], tags: ['Female protagonist', 'Magic', 'Travel', 'Ensemble cast', 'Coming of age'],
    ids: { anilist: m.id, mal: 80000 + i, listadomanga: null }, providers: ['anilist', 'mal'], volumeInfo: vols.map((v) => ({ ...v, isbn: null, coverUrl: null })),
    links: [{ name: 'Official site', url: 'https://example.com/' + m.id }],
    fieldSources: { ...base.fieldSources, authors: 'mal', artists: 'mal', volumes: 'mal', startDate: 'mal', demographic: 'mal', ageRating: 'mal', tags: 'anilist', volumeInfo: 'mal' },
  };
  if (i % 3 === 1) return { ...mid, publisher: 'Kodansha' };
  const es = /^es/.test(lang || '') ? { title: m.title + ' (edición española)', summary: 'Edición en español: ' + m.description } : {};
  return {
    ...mid, ...es, publisher: 'Norma Editorial', spanishEdition: true, ids: { ...mid.ids, listadomanga: 4000 + i }, providers: ['anilist', 'mal', 'listadomanga'],
    volumeInfo: vols, matchConfidence: 0.94, rtl: true,
    fieldSources: { ...mid.fieldSources, publisher: 'listadomanga', volumeInfo: 'listadomanga', summary: 'listadomanga', title: 'listadomanga', rtl: 'listadomanga' },
  };
}
const DEVICES = [
  { id: 'nia', name: 'Kobo Nia', width: 758, height: 1024 },
  { id: 'clara-hd', name: 'Kobo Clara HD', width: 1072, height: 1448 },
  { id: 'libra-2', name: 'Kobo Libra 2', width: 1264, height: 1680 },
  { id: 'sage', name: 'Kobo Sage', width: 1440, height: 1920 },
  { id: 'elipsa', name: 'Kobo Elipsa', width: 1404, height: 1872 },
];

const listeners = new Set();
const emit = (p) => listeners.forEach((cb) => cb(p));
export const listen = async (name, cb) => {
  if (name !== 'download-progress') return () => {};
  listeners.add(cb);
  return () => listeners.delete(cb);
};

const TITLES = ['The journey begins', 'A quiet morning', 'Old friends', 'The village festival', 'Rain on the road', 'First lesson', 'What we left behind', 'The long way home', 'Night market', 'A promise', 'Small victories', 'The locked door'];
const sourceCount = new Map();

// Fake Telegram login: api hash = 32 hex chars, login code 12345, two-step password "secret",
// phone +34600000000 hits a flood wait. Open the page with ?tg=needs-code (etc.) to start in another state.
let tg = { state: 'needs-credentials', phone: null, error: null };
{
  const start = new URLSearchParams(globalThis.location?.search).get('tg'); // needs-code, ready, error, or warn (ready with a chat not found)
  if (start) tg = { state: start === 'warn' ? 'ready' : start, phone: start === 'needs-credentials' || start === 'needs-login' ? null : '+34600123456', error: start === 'error' ? 'Could not reach Telegram. Check your internet connection and try again.' : null };
}
// tg_status: ready connects to the configured chats it can find; a missing one is a soft warning, never a state change
function tgOut() {
  if (tg.state !== 'ready') return { ...tg, channel: null, channels: [] };
  const known = new URLSearchParams(globalThis.location?.search).get('tg') === 'warn' ? ['eurocomicsss'] : ['eurocomicsss', 'junior'];
  const want = settings.telegramChannels || [];
  const ok = want.filter((c) => known.includes(c.toLowerCase())), miss = want.filter((c) => !known.includes(c.toLowerCase()));
  return { state: 'ready', phone: tg.phone, channels: ok, channel: ok.join(', ') || null, error: miss.length ? `${miss.map((c) => `"${c}"`).join(', ')} not found in your chats. Join ${miss.length > 1 ? 'them' : 'it'} in Telegram or fix the name.` : null };
}
const tgReady = () => tg.state === 'ready';
const TG_NEEDED = 'Connect Telegram in Settings to use Eurocomics';
const volMeta = new Map(); // volume id -> { mb, nn }

// chapter ids are "<chatId>:<messageId>" and opaque to the UI
function volumes(sourceId, count, series) {
  const chat = sourceId.startsWith('ec2') ? -1002002 : -1002001;
  const out = [];
  for (let v = 1; v <= count; v++) {
    const nn = String(v).padStart(2, '0');
    const mb = 120 + ((v * 53) % 280);
    const name = v === 5 ? `${series} - Tomo ${nn} - Edicion coleccionista con sobrecubierta y postales exclusivas (Planeta DeAgostini Comics, ${mb} MB)` : `${series} - Tomo ${nn} (Planeta Comic, ${mb} MB)`;
    const id = `${chat}:${1000 + v * 2}`;
    volMeta.set(id, { mb, nn });
    out.push({ id, number: String(v), volume: String(v), title: name, pages: null });
    if (v === 3) { // same volume from a second publisher stays a separate entry
      const id2 = `${chat}:${1001 + v * 2}`;
      volMeta.set(id2, { mb: 96, nn });
      out.push({ id: id2, number: String(v), volume: String(v), title: `${series} - Tomo ${nn} (Panini Manga, 96 MB, reduced)`, pages: null });
    }
    if (v === 2 || v === 3) { // the same volume in the Junior chat: different chat id, same number
      const id3 = `-1003003:${2000 + v}`;
      volMeta.set(id3, { mb: 150 + v, nn });
      out.push({ id: id3, number: String(v), volume: String(v), title: `${series} - Tomo ${nn} - Edicion integral con extras de la serie original (Planeta Comic, ${150 + v} MB) (Junior)`, pages: null });
    }
  }
  return out;
}

function sourcesFor(m) {
  const n = m.chapters;
  // MangaDex often does not know the count: every fifth manga answers with chapterCount null
  const out = [{ source: 'mangadex', sourceId: `md-${m.id}`, title: m.title, lang: 'en', chapterCount: m.id % 5 === 0 ? null : n, url: `https://mangadex.org/title/${m.id}` }];
  if (m.id % 3 !== 0) out.push({ source: 'bato', sourceId: `bt-${m.id}`, title: m.title, lang: 'en', chapterCount: Math.max(1, n - 3), url: `https://bato.to/series/${m.id}` });
  if (tgReady() && (m.id % 2 === 0 || m.title.startsWith('Hayate'))) {
    const hayate = m.title.startsWith('Hayate');
    out.push({ source: 'eurocomics', sourceId: `ec-${m.id}`, title: hayate ? 'Hayate, el mayordomo de combate' : m.title, lang: 'es', chapterCount: Math.min(m.volumes, 12), url: null });
    if (hayate) out.push({ source: 'eurocomics', sourceId: `ec2-${m.id}`, title: 'Hayate (edicion Panini)', lang: 'es', chapterCount: 4, url: null });
  }
  if (m.id % 4 === 1) { // Suwayomi: one match per extension and language, regional codes included
    const sw = (ext, tag, lang, count) => out.push({ source: 'suwayomi', sourceId: `sw-${m.id}-${tag}-${lang}`, title: `${ext} via Suwayomi`, lang, chapterCount: count, url: `http://localhost:4567/manga/${m.id}` });
    sw('MangaDex', 'mdx', 'en', Math.max(1, n - 1)); sw('MangaDex', 'mdx', 'es', Math.max(1, n - 12)); sw('MangaDex', 'mdx', 'es-419', Math.max(1, n - 20));
    sw('MangaDex', 'mdx', 'pt-BR', null); sw('MangaDex', 'mdx', 'all', Math.max(1, n + 4));
    sw('Comick', 'cmk', 'en', Math.max(1, n - 3)); sw('Comick', 'cmk', 'es', Math.max(1, n - 15));
  }
  out.forEach((s) => sourceCount.set(s.sourceId, s.chapterCount));
  return out;
}

let jobSeq = 0;
const jobs = new Map();
const ev = (job, id, o) => emit({ jobId: job.id, chapterId: id, done: 0, total: 0, path: null, error: null, ...o });

// Telegram volume: slow percent download with bytes (one stall to prove the UI stays alive), then page preparation, then done.
async function runVolume(job, id) {
  const { mb = 200, nn = '00' } = volMeta.get(id) || {};
  const totalBytes = mb * 1e6;
  for (let pct = 0; pct <= 100; pct++) {
    if (pct === 60) await wait(1500);
    await wait(45);
    if (job.cancelled) return;
    ev(job, id, { state: 'downloading', unit: 'percent', done: pct, total: 100, bytes: Math.round((totalBytes * pct) / 100), totalBytes });
  }
  ev(job, id, { state: 'packing', unit: 'pages', done: 0, total: 0 }); // archive is being opened
  await wait(800);
  const pages = 120 + (mb % 70);
  for (let d = 0; d <= pages; d += 10) {
    if (job.cancelled) return;
    ev(job, id, { state: 'packing', unit: 'pages', done: Math.min(d, pages), total: pages });
    await wait(60);
  }
  if (job.cancelled) return;
  ev(job, id, { state: 'done', unit: 'pages', done: pages, total: pages, path: `${settings.outputDir}/${job.title}/${job.title} - Vol ${nn}.cbz` });
}

async function run(job) {
  for (const id of job.ids) {
    if (job.cancelled) break;
    if (job.vol) { await runVolume(job, id); continue; }
    const total = 14 + ((id.length * 7) % 18);
    emit({ jobId: job.id, chapterId: id, state: 'downloading', done: 0, total, path: null, error: null });
    const bad = job.source === 'bato' && id.endsWith('-c13');
    for (let d = 1; d <= total; d++) {
      await wait(45);
      if (job.cancelled) break;
      if (bad && d === 6) {
        emit({ jobId: job.id, chapterId: id, state: 'error', done: 5, total, path: null, error: 'Page 6 returned HTTP 403 from bato.to' });
        job.failed.add(id);
        break;
      }
      emit({ jobId: job.id, chapterId: id, state: 'downloading', done: d, total, path: null, error: null });
    }
    if (job.cancelled || job.failed.has(id)) continue;
    emit({ jobId: job.id, chapterId: id, state: 'packing', done: total, total, path: null, error: null });
    await wait(350);
    const n = id.split('-c')[1];
    emit({ jobId: job.id, chapterId: id, state: 'done', done: total, total, path: `${settings.outputDir}/${job.title}/${job.title} - ${n}.cbz`, error: null });
  }
  if (job.cancelled) {
    for (const id of job.ids) if (!job.finished.has(id)) emit({ jobId: job.id, chapterId: id, state: 'cancelled', done: 0, total: 0, path: null, error: null });
  }
}

const feedFlag = new URLSearchParams(globalThis.location?.search).get('feed');
export async function invoke(cmd, args = {}) {
  switch (cmd) {
    case 'home_feed': {
      await wait(900);
      if (feedFlag === 'error') throw 'Could not load suggestions from AniList';
      if (feedFlag === 'empty') return { popular: [], recent: [] };
      return {
        recentLabel: feedFlag === 'fallback' ? 'Recently updated on AniList' : 'Recently added/updated in the sources',
        recent: [MANGA[0], MANGA[1], MANGA[5], MANGA[7], MANGA[9], MANGA[10]], popular: [MANGA[2], MANGA[4], MANGA[3], MANGA[6], MANGA[8], MANGA[11]],
        genres: (settings.favGenres?.length ? settings.favGenres : ['Action', 'Romance', 'Fantasy']).map((genre) => ({ genre, items: MANGA.filter((m) => m.genres.includes(genre)) })).filter((g) => g.items.length),
      };
    }
    case 'search_manga': {
      await wait(450);
      const q = (args.query || '').toLowerCase();
      if (q === 'fail') throw 'AniList did not answer (HTTP 503)';
      const hits = MANGA.filter((m) => m.title.toLowerCase().includes(q) || m.titleNative.toLowerCase().includes(q) || m.genres.some((g) => g.toLowerCase().includes(q)));
      const per = 6, p = args.page || 1;
      return { items: hits.slice((p - 1) * per, p * per), hasNext: hits.length > p * per };
    }
    case 'find_sources': await wait(700); return sourcesFor(args.manga);
    case 'list_chapters': {
      await wait(500);
      if (args.source === 'eurocomics') {
        if (!tgReady()) throw TG_NEEDED;
        return volumes(args.sourceId, sourceCount.get(args.sourceId) || 12, args.sourceId.startsWith('ec2') ? 'Hayate (edicion Panini)' : 'Hayate, el mayordomo de combate');
      }
      const n = sourceCount.get(args.sourceId) || 30;
      return Array.from({ length: n }, (_, i) => ({
        id: `${args.sourceId}-c${i + 1}`, number: String(i + 1), volume: String(Math.ceil((i + 1) / 9)),
        title: TITLES[i % TITLES.length], pages: 14 + ((i * 7) % 22),
      }));
    }
    case 'start_download': {
      await wait(200);
      if (args.source === 'eurocomics' && !tgReady()) throw `${TG_NEEDED} (session expired)`;
      const job = { id: `job-${++jobSeq}`, ids: args.chapterIds, source: args.source, vol: args.source === 'eurocomics', title: args.manga.title.replace(/[^\w ]/g, ''), cancelled: false, failed: new Set(), finished: new Set() };
      jobs.set(job.id, job);
      const keep = (p) => { if (['done', 'error', 'cancelled'].includes(p.state)) job.finished.add(p.chapterId); };
      listeners.add(keep);
      args.chapterIds.forEach((id) => emit({ jobId: job.id, chapterId: id, state: 'queued', done: 0, total: 0, path: null, error: null }));
      run(job).finally(() => listeners.delete(keep));
      return job.id;
    }
    case 'cancel_download': { const j = jobs.get(args.jobId); if (j) j.cancelled = true; return null; }
    case 'get_metadata': return metadata(args.manga, args.lang);
    case 'pick_folder': await wait(250); return '~/Manga';
    case 'tg_status': await wait(250); return tgOut();
    case 'tg_set_credentials':
      await wait(300);
      if (!Number.isInteger(args.apiId) || args.apiId <= 0) throw 'The API ID must be a whole number.';
      if (!/^[0-9a-f]{32}$/i.test(args.apiHash || '')) throw 'The API hash must be 32 letters and digits (0 to 9, a to f). Copy it again from my.telegram.org.';
      settings.telegramApiId = args.apiId;
      tg = { ...tg, state: 'needs-login', error: null };
      return null;
    case 'tg_send_code':
      await wait(500);
      if (args.phone === '+34600000000') throw 'Telegram asked you to wait 30 seconds before asking for another code. Try again in a minute.';
      if (!/^\+\d{7,15}$/.test(args.phone || '')) throw 'The phone number needs the country code and no spaces, like +34600123456.';
      tg = { ...tg, state: 'needs-code', phone: args.phone };
      return null;
    case 'tg_submit_code':
      await wait(500);
      if (args.code !== '12345') throw 'That code is not right. Check the latest message from Telegram and try again.';
      tg = { ...tg, state: 'needs-password' };
      return null;
    case 'tg_submit_password':
      await wait(500);
      if (args.password !== 'secret') throw 'That password is not right. Use the two-step password you set in Telegram.';
      tg = { ...tg, state: 'ready', error: null };
      return null;
    case 'tg_logout': await wait(300); tg = { state: 'needs-login', phone: null, channel: null, error: null }; return null;
    case 'app_version': return '1.0.0';
    case 'check_update': return null;
    case 'list_devices': return DEVICES;
    case 'get_settings': return { ...settings };
    case 'set_settings': {
      if (!args.settings.outputDir) throw 'Output folder is empty';
      // the UI must never send Telegram keys or the removed Eurocomics URL here
      for (const k of ['telegramApiId', 'telegramApiHash', 'eurocomicsUrl', 'telegramChannel']) if (k in args.settings) throw `set_settings must not include ${k}`;
      settings = { ...settings, ...args.settings };
      return null;
    }
    default: throw `Unknown command ${cmd}`;
  }
}
