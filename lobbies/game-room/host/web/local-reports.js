// An opt-in local build only. cloud.rs calls this for offline F4 / Back + Y.
// A report never leaves this browser and origin. Keep the payload explicit:
// in particular, never persist the URL, room, player names or console output.
(() => {
  'use strict';
  const root = document.documentElement;
  if (!root.hasAttribute('data-local-playtest') ||
      !['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) return;

  // This script runs before the Game Room module. A static local build has
  // no room backend. Keep an explicitly selected cloud and all other options.
  if (!root.hasAttribute('data-report-list')) {
    const url = new URL(location.href);
    if (!url.searchParams.has('cloud')) {
      url.searchParams.set('cloud', 'off');
      history.replaceState(history.state, '', url);
    }
  }

  const limit = 20;
  const text = (value, pattern) => typeof value === 'string' && pattern.test(value) ? value : null;
  const number = (value, min, max) => Number.isInteger(value) && value >= min && value <= max ? value : null;

  // Sample only the host's visible indicators at save time. Never read a
  // message, game log or stack trace, or infer an error from a slow load.
  function indicators() {
    const byId = id => document.getElementById(id);
    const shown = id => byId(id)?.hidden === false;
    const progress = shown('warp-progress') && !byId('warp-progress').classList.contains('direct-games');
    const curtain = shown('warp-curtain');
    // The host hides its track for both startup errors and GPU fallbacks.
    const issue = (progress && byId('warp-track')?.hidden) ||
      (curtain && byId('warp-curtain-bar')?.parentElement?.hidden);
    const stuck = byId('freeze-stuck')?.classList.contains('on');
    // The hang notice normally stays mounted with opacity zero.
    const frame = shown('freeze-hang') && Number(getComputedStyle(byId('freeze-hang')).opacity) > 0;
    return {
      load_state: issue ? 'warning' : !(progress || curtain) ? 'idle' : stuck ? 'stalled' : 'loading',
      warning: shown('warp-crash') ? 'stopped' : shown('warp-gpu-problem') ? 'gpu' : frame ? 'frame' : 'none'
    };
  }

  // Rust's jpeg_data_uri caps its output at 2.5 MB. Store the bytes as a
  // Blob so the overview can load only the visible pictures.
  function screenshot(uri) {
    const prefix = 'data:image/jpeg;base64,';
    if (typeof uri !== 'string' || uri.length > prefix.length + 3333336 || !uri.startsWith(prefix + '/9j/')) return null;
    try {
      const data = atob(uri.slice(prefix.length));
      if (data.length > 2500000 || !data.endsWith('\xff\xd9')) return null;
      const bytes = new Uint8Array(data.length);
      for (let i = 0; i < data.length; i++) bytes[i] = data.charCodeAt(i);
      return new Blob([bytes], {type: 'image/jpeg'});
    } catch { return null; }
  }

  function report(payload) {
    const game = text(payload?.game, /^[a-z0-9][a-z0-9_-]{0,63}$/);
    if (!game) throw new Error('Missing local game identifier');
    const d = payload.diagnostics || {};
    return {
      game,
      title: game === 'room' ? 'Game Room' : text(payload.title, /^[\p{L}\p{N} .,'’!+&:()_-]{1,80}$/u) || game,
      savedAt: Date.now(),
      build: text(root.dataset.version, /^[a-zA-Z0-9._-]{1,80}$/),
      players: number(payload.players, 0, 8),
      profile: text(payload.profile, /^(low|medium|high)$/),
      diagnostics: {
        ...indicators(),
        graphics_mode: text(d.graphics_mode, /^(auto|low|medium|high)$/),
        quality_slider: text(d.quality_slider, /^(auto|(auto:)?([1-9]\d?|100))$/),
        room_headroom: typeof d.room_headroom === 'boolean' ? d.room_headroom : null,
        frame_width: number(d.frame_width, 1, 32768),
        frame_height: number(d.frame_height, 1, 32768)
      },
      // The room can display player names and pairing codes.
      screenshot: game === 'room' ? null : screenshot(payload.screenshot)
    };
  }

  async function transaction(mode, run) {
    const db = await new Promise((resolve, reject) => {
      const open = indexedDB.open('warp-local-reports', 1);
      open.onupgradeneeded = () => open.result.createObjectStore('reports', {keyPath: 'id', autoIncrement: true});
      open.onerror = () => reject(open.error);
      open.onsuccess = () => resolve(open.result);
    });
    try {
      return await new Promise((resolve, reject) => {
        const tx = db.transaction('reports', mode);
        const request = run(tx.objectStore('reports'));
        // An add can succeed and the transaction still abort (e.g. quota).
        tx.oncomplete = () => resolve(request.result);
        tx.onabort = () => reject(tx.error || new Error('Local report storage failed'));
      });
    } finally { db.close(); }
  }

  if (root.hasAttribute('data-report-list')) {
    window.warpReadLocalReports = async () => (await transaction('readonly', store => store.getAll())).reverse();
    return;
  }

  window.warpSaveLocalReport = async payload => {
    const entry = report(payload);
    const id = await transaction('readwrite', store => {
      const added = store.add(entry);
      // Trim in the same transaction. If the save fails, keep the old set.
      const keys = store.getAllKeys();
      keys.onsuccess = () => {
        for (const key of keys.result.slice(0, -limit)) store.delete(key);
      };
      return added;
    });
    return String(id);
  };
})();
