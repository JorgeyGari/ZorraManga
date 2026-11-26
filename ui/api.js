// Tauri bridge. Without window.__TAURI__ (plain browser) the mock backend is used.
const T = window.__TAURI__;
const mock = T ? null : await import('./mock.js');

export const mocked = !T;
// The home feed was added after the original contract; use seeded data if the command is absent.
export const fallbackFeed = async () => (await import('./mock.js')).invoke('home_feed');
export const invoke = (cmd, args) => (T ? T.core.invoke(cmd, args) : mock.invoke(cmd, args));
// cb receives the event payload; resolves to an unlisten function.
export const listen = (name, cb) => (T ? T.event.listen(name, (e) => cb(e.payload)) : mock.listen(name, cb));

// Opens a URL in the system browser (Tauri opener/shell plugin if present, else a new tab).
export const openExternal = async (url) => {
  try {
    if (T?.opener?.openUrl) return await T.opener.openUrl(url);
    if (T?.shell?.open) return await T.shell.open(url);
  } catch { /* fall through to window.open */ }
  window.open(url, '_blank', 'noopener');
};
