// Optional private mascot: ui/art/private/mascot.json (not in the repo, see docs/PRIVATE_ART.md).
// Missing or invalid manifest leaves the built-in Adventure Girl untouched.
const DIR = 'art/private/';
const STATES = ['idle', 'run', 'jump', 'melee', 'shoot', 'slide', 'dead'];
export const mascot = {
  credit: 'Mascot Adventure Girl by pzuh, CC0.',
  creditUrl: 'https://opengameart.org/content/adventurer-girl-free-sprite',
};

const num = (v) => Number.isFinite(v) && v > 0;
const safeFile = (f) => typeof f === 'string' && /^[\w.-]+$/.test(f) && !f.startsWith('.');

// playback: loop (default), once (holds the last frame), pingpong (forward, then back). `loop: false` is an old spelling of once.
const mode = (a) => a.playback ?? (a.loop === false ? 'once' : 'loop');

function decl(a, name) {
  const w = `(var(--cell, 150px) * ${a.frameWidth / a.frameHeight})`;
  const m = a.frames < 2 ? 'loop' : mode(a);
  // jump-none shows every frame once from first to last and holds the ends, so a one-shot rests on its last frame
  const timing = m === 'loop' ? `steps(${a.frames}) infinite` : `steps(${a.frames}, jump-none) ${m === 'once' ? '1 forwards' : 'infinite alternate'}`;
  return `width: calc${w}; height: var(--cell, 150px); background-image: url('${DIR + a.file}'); background-position: 0 0; background-size: calc(${w} * ${a.frames}) 100%; animation: mascot-${name} calc(${(a.frames / a.fps).toFixed(3)}s * var(--speed, 1)) ${timing};`;
}

function css(m) {
  const anims = m.animations;
  const out = ['html.mascot-custom .girl { background-repeat: no-repeat; image-rendering: pixelated; }'];
  for (const [name, a] of Object.entries(anims)) {
    const w = `(var(--cell, 150px) * ${a.frameWidth / a.frameHeight})`;
    out.push(`@keyframes mascot-${name} { to { background-position-x: calc(${w} * ${-(a.frames < 2 || mode(a) === 'loop' ? a.frames : a.frames - 1)}); } }`);
    out.push(`html.mascot-custom .girl.mx-${name} { ${decl(a, name)} }`); // set by a one-shot's then
  }
  for (const st of STATES) {
    const name = m.states?.[st] ?? (anims[st] ? st : m.states?.idle ?? 'idle');
    out.push(`html.mascot-custom .girl-${st} { ${decl(anims[name] ?? anims.idle, anims[name] ? name : 'idle')} }`);
  }
  return out.join('\n');
}

// After a one-shot with `then`, swap to that animation (animationend bubbles; loops never end).
function chain(m) {
  const anims = m.animations;
  document.addEventListener('animationend', (e) => {
    const el = e.target;
    if (!el.classList?.contains('girl')) return;
    const cur = [...el.classList].find((c) => c.startsWith('mx-'))?.slice(3);
    const st = [...el.classList].find((c) => c.startsWith('girl-'))?.slice(5);
    const name = cur ?? m.states?.[st] ?? (anims[st] ? st : 'idle');
    const next = anims[name]?.then;
    if (next && anims[next] && e.animationName === `mascot-${name}`) {
      if (cur) el.classList.remove(`mx-${cur}`);
      el.classList.add(`mx-${next}`);
    }
  });
}

function valid(m) {
  const anims = m?.animations;
  if (!anims || typeof anims !== 'object' || typeof m.credit !== 'string') return false;
  const ok = Object.keys(anims).every((k) => /^[a-z][\w-]*$/i.test(k)) && Object.values(anims).every((a) => a && safeFile(a.file) && num(a.frameWidth) && num(a.frameHeight) && Number.isInteger(a.frames) && a.frames > 0 && num(a.fps));
  const names = Object.values(m.states ?? {});
  return ok && Object.keys(anims).length > 0 && names.every((n) => anims[n]) && Object.values(anims).every((a) => !a.then || anims[a.then]) && Object.values(anims).every((a) => a.playback === undefined || ['loop', 'once', 'pingpong'].includes(a.playback)) && !!anims[m.states?.idle ?? 'idle'];
}

try {
  const res = await fetch(`${DIR}mascot.json`, { cache: 'no-cache' });
  const m = res.ok ? await res.json() : null; // the webview may answer a missing file with index.html: json() throws, caught below
  if (valid(m)) {
    document.head.append(Object.assign(document.createElement('style'), { textContent: css(m) }));
    chain(m);
    document.documentElement.classList.add('mascot-custom');
    mascot.credit = m.credit;
    mascot.creditUrl = typeof m.creditUrl === 'string' && m.creditUrl.startsWith('https://') ? m.creditUrl : '';
  }
} catch { /* no private art: keep the default mascot */ }
