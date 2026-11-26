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
];

const MANGA = RAW.map(([title, titleNative, year, status, chapters, volumes, description, genres, score], i) => ({
  id: 1000 + i, title, titleNative, coverUrl: art(title, i), bannerUrl: null, year, status, chapters, volumes, description, genres, score,
}));

let settings = {
  outputDir: '/home/you/Manga', device: 'clara-hd', grayscale: true, splitSpreads: true,
  cropMargins: true, rtl: true, preferListadoManga: true, lang: 'en', eurocomicsUrl: 'https://eurocomics.example', suwayomiUrl: 'http://localhost:4567',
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
    volumeInfo: [], links: [], spanishEdition: false, matchConfidence: 1,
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
    volumeInfo: vols, matchConfidence: 0.94,
    fieldSources: { ...mid.fieldSources, publisher: 'listadomanga', volumeInfo: 'listadomanga', summary: 'listadomanga', title: 'listadomanga' },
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

function sourcesFor(m) {
  const n = m.chapters;
  const out = [{ source: 'mangadex', sourceId: `md-${m.id}`, title: m.title, lang: 'en', chapterCount: n, url: `https://mangadex.org/title/${m.id}` }];
  if (m.id % 3 !== 0) out.push({ source: 'bato', sourceId: `bt-${m.id}`, title: m.title, lang: 'en', chapterCount: Math.max(1, n - 3), url: `https://bato.to/series/${m.id}` });
  if (m.id % 2 === 0) out.push({ source: 'eurocomics', sourceId: `ec-${m.id}`, title: m.title, lang: 'es', chapterCount: Math.max(1, n - 9), url: `https://eurocomics.example/${m.id}` });
  if (m.id % 4 === 1) out.push({ source: 'suwayomi', sourceId: `sw-${m.id}`, title: m.title, lang: 'en', chapterCount: Math.max(1, n - 1), url: `http://localhost:4567/manga/${m.id}` });
  out.forEach((s) => sourceCount.set(s.sourceId, s.chapterCount));
  return out;
}

let jobSeq = 0;
const jobs = new Map();

async function run(job) {
  for (const id of job.ids) {
    if (job.cancelled) break;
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

export async function invoke(cmd, args = {}) {
  switch (cmd) {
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
      const n = sourceCount.get(args.sourceId) || 30;
      return Array.from({ length: n }, (_, i) => ({
        id: `${args.sourceId}-c${i + 1}`, number: String(i + 1), volume: String(Math.ceil((i + 1) / 9)),
        title: TITLES[i % TITLES.length], pages: 14 + ((i * 7) % 22),
      }));
    }
    case 'start_download': {
      await wait(200);
      const job = { id: `job-${++jobSeq}`, ids: args.chapterIds, source: args.source, title: args.manga.title.replace(/[^\w ]/g, ''), cancelled: false, failed: new Set(), finished: new Set() };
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
    case 'list_devices': return DEVICES;
    case 'get_settings': return { ...settings };
    case 'set_settings': {
      if (!args.settings.outputDir) throw 'Output folder is empty';
      settings = { ...args.settings };
      return null;
    }
    default: throw `Unknown command ${cmd}`;
  }
}
