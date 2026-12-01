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

function css(m) {
  const anims = m.animations;
  const out = ['html.mascot-custom .girl { background-repeat: no-repeat; image-rendering: pixelated; }'];
  const seen = new Set();
  for (const st of STATES) {
    const name = m.states?.[st] ?? (anims[st] ? st : m.states?.idle ?? 'idle');
    const a = anims[name] ?? anims[m.states?.idle ?? 'idle'];
    const w = `(var(--cell, 150px) * ${a.frameWidth / a.frameHeight})`;
    const id = `${st}-${name}`;
    if (!seen.has(id)) {
      seen.add(id);
      out.push(`@keyframes mascot-${id} { to { background-position-x: calc(${w} * ${-a.frames}); } }`);
    }
    const once = a.loop === false;
    out.push(`html.mascot-custom .girl-${st} { width: calc${w}; height: var(--cell, 150px); background-image: url('${DIR + a.file}'); background-position: 0 0; background-size: calc(${w} * ${a.frames}) 100%; animation: mascot-${id} calc(${(a.frames / a.fps).toFixed(3)}s * var(--speed, 1)) steps(${a.frames}) ${once ? '1 forwards' : 'infinite'}; }`);
  }
  return out.join('\n');
}

function valid(m) {
  const anims = m?.animations;
  if (!anims || typeof anims !== 'object' || typeof m.credit !== 'string') return false;
  const ok = Object.values(anims).every((a) => a && safeFile(a.file) && num(a.frameWidth) && num(a.frameHeight) && Number.isInteger(a.frames) && a.frames > 0 && num(a.fps));
  const names = Object.values(m.states ?? {});
  return ok && Object.keys(anims).length > 0 && names.every((n) => anims[n]) && !!anims[m.states?.idle ?? 'idle'];
}

try {
  const res = await fetch(`${DIR}mascot.json`, { cache: 'no-cache' });
  const m = res.ok ? await res.json() : null; // the webview may answer a missing file with index.html: json() throws, caught below
  if (valid(m)) {
    document.head.append(Object.assign(document.createElement('style'), { textContent: css(m) }));
    document.documentElement.classList.add('mascot-custom');
    mascot.credit = m.credit;
    mascot.creditUrl = typeof m.creditUrl === 'string' && m.creditUrl.startsWith('https://') ? m.creditUrl : '';
  }
} catch { /* no private art: keep the default mascot */ }
