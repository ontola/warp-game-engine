// Watch the browser host for freezes. Only an ongoing stall needs a card.
//
// The engine draws on the page's own thread, so while it is stuck the page
// can run no script and change nothing. Three things still work:
//
// 1. The compositor fades in a neutral loading indicator if frames stop
//    for 5 s. The first frame back resets it immediately.
// 2. A worker that keeps time on its own thread: no frame for 20 s while
//    the page is shown, and it sends a `hang` report to GlitchTip while the
//    page is still stuck (a page that never comes back has no other way).
// 3. When frames resume, report the gap silently unless the worker already
//    reported that same stall. Each subsequent freeze is a new incident.
//
// And a load that stops moving (the bottom loading card's step unchanged
// for 45 s) gets a panel with Reload (A) and Keep waiting (B).
//
// ?freeze=off turns all of it off; ?freeze=test adds F9 (2.5 s freeze)
// and Shift+F9 (25 s freeze) to try it.
(() => {
  const q = new URLSearchParams(location.search);
  if (q.get('freeze') === 'off') return;
  const FREEZE_MS = 2000, HANG_MS = 5000, WORKER_MS = 20000, STUCK_MS = 45000;
  // A loading card already explains the wait. Delay the indicator there.
  const LOADING_HANG_MS = 10000;
  const root = document.documentElement;

  const style = document.createElement('style');
  // Tokens and components: lobbies/game-room/DESIGN.md (panel, hint zone,
  // glyphs, buttons). The .pad-card look, without its controller icon.
  style.textContent = `
.freeze-card{position:fixed;top:28px;left:50%;transform:translateX(-50%);z-index:4;display:flex;flex-direction:column;gap:2px;padding:16px 24px;border-radius:18px;
  background:rgba(13,16,32,.92);border:1px solid rgba(255,255,255,.1);box-shadow:0 12px 36px rgba(0,0,0,.45);backdrop-filter:blur(8px);
  width:max-content;max-width:min(560px,calc(100vw - 32px));box-sizing:border-box;text-align:left;color:var(--text);font-size:clamp(14px,1.5vw,16px)}
.freeze-card small{display:block;color:var(--amber);font-weight:800;font-size:clamp(11px,1.15vw,13px);letter-spacing:.04em;text-transform:uppercase}
.freeze-card strong{display:block;font-weight:800;font-size:clamp(18px,2vw,22px);margin:1px 0 1px}
.freeze-card span{display:block;color:var(--muted)}
#freeze-hang{opacity:0;pointer-events:none;will-change:opacity}
#freeze-hang[hidden]{display:none}
.freeze-actions{display:flex;align-items:center;gap:10px;flex-wrap:wrap;margin-top:10px}
.freeze-actions button{font:800 15px Outfit,system-ui;padding:8px 16px;border-radius:12px;border:0;cursor:pointer;background:rgba(255,255,255,.1);color:var(--text)}
.freeze-actions button.primary{background:var(--violet-deep);color:#fff}
.freeze-actions button:hover{filter:brightness(1.15)}
.pad-b,.freeze-actions .pad-a{display:inline-grid;place-items:center;width:1.4em;height:1.4em;border-radius:50%;color:#0d1020;font:800 .85em/1 Outfit,system-ui;vertical-align:middle;position:relative;top:-.06em;margin:0 .15em}
.pad-b{background:#e2574c}
#freeze-stuck{position:fixed;inset:0;z-index:5;display:flex;align-items:center;justify-content:center;padding:24px;background:rgba(10,12,24,.72);
  opacity:0;visibility:hidden;transition:opacity .25s ease-in,visibility .25s}
#freeze-stuck.on{opacity:1;visibility:visible;transition:opacity .35s ease-out,visibility .35s}
#freeze-stuck .freeze-card{position:static;transform:none;padding:22px 28px}
#freeze-stuck .freeze-actions{margin-top:14px}`;
  document.head.appendChild(style);

  const el = html => { const t = document.createElement('template'); t.innerHTML = html.trim(); return document.body.appendChild(t.content.firstChild); };
  const hang = el('<div id="freeze-hang" class="freeze-card" role="status" aria-live="off"><strong>Loading…</strong></div>');
  const stuck = el(`<div id="freeze-stuck" role="alertdialog" aria-labelledby="freeze-stuck-title">
    <div class="freeze-card"><small>Sorry</small><strong id="freeze-stuck-title">This is taking too long</strong><span id="freeze-stuck-what"></span>
    <div class="freeze-actions"><button type="button" class="primary" data-reload><i class="pad-a">A</i> Reload</button><button type="button" data-wait><i class="pad-b">B</i> Keep waiting</button></div></div></div>`);

  const indicator = hang.animate([{ opacity: 0 }, { opacity: 1 }],
    { duration: 350, delay: HANG_MS, fill: 'forwards', easing: 'ease-out' });
  // The room's own notices in the same top-centre zone (the controller
  // hint, Back hint, join hint...): faded out by the compositor as the
  // indicator comes in, so the two never overlap.
  const NOTICES = '#back-hint,#join-hint,#pad-hint';
  const hidden = new Map();
  const hideNotices = () => {
    for (const el of document.querySelectorAll(NOTICES)) {
      if (!hidden.has(el)) hidden.set(el, el.animate([{ opacity: 0 }], { duration: 200, delay: HANG_MS, fill: 'forwards' }));
    }
    for (const [el, a] of hidden) {
      if (!el.isConnected) { a.cancel(); hidden.delete(el); continue; }
      a.effect.updateTiming({ delay: indicator.effect.getTiming().delay });
      a.currentTime = 0;
    }
  };
  const progress = () => document.getElementById('warp-progress');
  // The first loading screen has its own bar and logo: no card over it.
  const firstLoad = () => { const p = progress(); return !!p && !p.hidden && !p.classList.contains('later'); };
  const crashed = () => document.getElementById('warp-crash')?.hidden === false;
  // A game loading for Play behind the page's curtain (Firefox: index.html #warp-curtain).
  const curtain = () => document.getElementById('warp-curtain')?.hidden === false;
  const where = () => {
    const p = progress(), covered = curtain();
    if (covered || (p && !p.hidden)) {
      // The display strings can include a private room or user-created title.
      const text = document.getElementById(covered ? 'warp-curtain-step' : 'warp-step')?.textContent || '';
      const step = /pipeline|shader|graphics/i.test(text) ? 'graphics'
        : /file|download|asset/i.test(text) ? 'assets'
        : /start|init/i.test(text) ? 'starting' : 'loading';
      return { phase: covered || p.classList.contains('later') ? 'loading' : 'first-load', step };
    }
    return { phase: root.getAttribute('data-playing') ? 'game' : 'room', step: '' };
  };

  // 2. The worker: its own clock while the page is stuck.
  let worker = null;
  try {
    // The timer and the recovery message run on the same worker queue. It
    // can tell us for certain whether it reported before the page resumed.
    const src = `let last = Date.now(), visible = false, tpl = null, hangId = null, origin = '';
onmessage = e => {
  const d = e.data;
  if (d.recovery) postMessage({ ...d.recovery, hangId });
  last = Date.now();
  hangId = null;
  if (d.tpl) tpl = d.tpl;
  if (d.origin) origin = d.origin;
  if (typeof d.visible === 'boolean') visible = d.visible;
};
const hex = n => Array.from(crypto.getRandomValues(new Uint8Array(n)), b => b.toString(16).padStart(2, '0')).join('');
setInterval(() => {
  const gap = Date.now() - last;
  if (!tpl || !tpl.dsn || !visible || hangId || gap < ${WORKER_MS}) return;
  const id = hex(16), t = tpl, d = t.dsn;
  hangId = id;
  const event = Object.assign({}, t.event, { event_id: id, timestamp: Date.now() / 1000,
    exception: { values: [{ type: 'hang', value: 'page frozen in ' + t.where.phase + ', not back after 20 s', mechanism: { type: 'hang', handled: true } }] },
    tags: Object.assign({}, t.event.tags, { phase: t.where.phase }),
    extra: Object.assign({}, t.event.extra, { frozen_s: Math.round(gap / 1000), loading_step: t.where.step, uptime_s: t.uptime_s }) });
  const body = JSON.stringify({ event_id: id, sent_at: new Date().toISOString() }) + '\\n' + JSON.stringify({ type: 'event' }) + '\\n' + JSON.stringify(event);
  const post = url => fetch(url, { method: 'POST', body, headers: { 'content-type': 'text/plain;charset=UTF-8' }, credentials: 'omit' });
  const direct = () => post('https://' + d.host + '/api/' + d.project + '/envelope/?sentry_key=' + d.key + '&sentry_version=7&sentry_client=splitscreen-browser/1').catch(() => {});
  if (t.relay) post(origin + '/v1/telemetry/browser-errors').then(r => { if (!r.ok) direct(); }, direct); else direct();
}, 1000);`;
    worker = new Worker(URL.createObjectURL(new Blob([src], { type: 'text/javascript' })));
    worker.onmessage = e => reportFreeze(e.data);
    worker.onerror = () => { worker = null; };
    worker.postMessage({ origin: location.origin, visible: document.visibilityState === 'visible' });
  } catch (e) { worker = null; }
  let tplAt = -1e9;
  const tell = now => {
    if (!worker) return;
    // The report's context (game, GPU, log) every 5 s; a bare beat otherwise.
    if (now - tplAt > 5000 && window.splitscreenReportTemplate) {
      tplAt = now;
      const tpl = window.splitscreenReportTemplate();
      tpl.where = where(); tpl.uptime_s = Math.round(now / 1000);
      worker.postMessage({ tpl });
    } else worker.postMessage(0);
  };

  // 3. One report per gap, regardless of earlier gaps of the same length.
  let hangLoading = false, last = performance.now(), resetAt = 0, posted = 0;
  let recent = null;
  const bucket = ms => ms < 5000 ? '2-5 s' : ms < 10000 ? '5-10 s' : ms < 30000 ? '10-30 s' : '30 s or more';
  const reportFreeze = ({ ms, at, where: w, hangId }) => {
    const id = hangId || window.splitscreenReport?.('freeze', `page froze ${bucket(ms)} in ${w.phase}`, null, 'warning',
      { tags: { phase: w.phase }, extra: { freeze_ms: Math.round(ms), loading_step: w.step } });
    recent = id ? { id, at, ms, phase: w.phase } : null;
  };
  // Back + Y or F4 can still associate feedback with a recent freeze.
  // Never send a second freeze event or show another notice.
  window.splitscreenBugReported = () => {
    if (recent && performance.now() - recent.at < 120000) {
      window.splitscreenFeedback?.(`Bug report at the table (Back + Y / F4): froze ${Math.round(recent.ms)} ms in ${recent.phase}`, recent.id, 'browser-host');
    }
    recent = null;
  };
  let hiddenAt = -1e9;
  document.addEventListener('visibilitychange', () => {
    hiddenAt = performance.now();
    last = performance.now();
    worker?.postMessage({ visible: document.visibilityState === 'visible' });
  });
  const beat = now => {
    const gap = now - last;
    last = now;
    const shown = document.visibilityState === 'visible' && now - hiddenAt > gap;
    if (gap >= FREEZE_MS && shown && !crashed()) {
      const w = where();
      // The first loading screen and the fullscreen transition can hold
      // frames deliberately. Only long pauses count during those phases.
      if ((w.phase !== 'first-load' && !window.warpHold) || gap >= 10000) {
        const recovery = { ms: gap, at: now, where: w };
        if (worker) worker.postMessage({ recovery });
        else reportFreeze(recovery);
      }
    }
    // Start the hang card's clock over (a few times a second is enough).
    if (now - resetAt > 200) {
      resetAt = now;
      const off = firstLoad() || crashed();
      if (hang.hidden !== off) hang.hidden = off;
      const p = progress(), loading = (!!p && !p.hidden && p.classList.contains('later')) || curtain();
      if (loading !== hangLoading) {
        hangLoading = loading;
        indicator.effect.updateTiming({ delay: loading ? LOADING_HANG_MS : HANG_MS });
      }
      indicator.currentTime = 0;
      // The first loading screen and real errors keep their own notices.
      if (off) { for (const a of hidden.values()) a.cancel(); hidden.clear(); } else hideNotices();
    }
    if (now - posted > 1000) { posted = now; tell(now); }
    requestAnimationFrame(beat);
  };
  requestAnimationFrame(beat);

  // A load that stops moving: Reload or Keep waiting.
  let step = '', since = performance.now(), waitedOut = '';
  const loadingNow = () => {
    const p = progress();
    return !!p && !p.hidden && p.classList.contains('later') && !p.classList.contains('direct-games');
  };
  // The panel is checked once a second: a load that just finished must not
  // leave it catching the next key or button (Enter would reload the game
  // that just appeared, as the Mancave GPU check did on Sideways).
  const stuckOn = () => {
    if (stuck.classList.contains('on') && !loadingNow()) stuck.classList.remove('on');
    return stuck.classList.contains('on');
  };
  const closeStuck = () => { stuck.classList.remove('on'); waitedOut = step; };
  stuck.querySelector('[data-reload]').addEventListener('click', () => location.reload());
  stuck.querySelector('[data-wait]').addEventListener('click', closeStuck);
  let pads = new Set();
  setInterval(() => {
    const text = document.getElementById('warp-step')?.textContent || '';
    const loading = loadingNow();
    if (!loading || text !== step) {
      step = loading ? text : ''; since = performance.now();
      if (stuckOn()) stuck.classList.remove('on');
      return;
    }
    // Waiting for a player is not stuck.
    if (!stuckOn() && waitedOut !== step && performance.now() - since > STUCK_MS && !/press a|join|could not/i.test(text) && !crashed()) {
      const game = document.getElementById('warp-game-title')?.textContent || '';
      document.getElementById('freeze-stuck-what').textContent = `Loading${game ? ' ' + game : ''} has not moved for ${Math.round((performance.now() - since) / 1000)} s. Reloading usually fixes it.`;
      stuck.classList.add('on');
      pads = new Set([...(navigator.getGamepads?.() || [])].filter(Boolean).flatMap(g => g.buttons.map((b, i) => b.pressed ? g.index + ':' + i : null)).filter(Boolean));
    }
  }, 1000);
  // A and B on any controller while the panel shows (a press, not a held button).
  const padLoop = () => {
    if (stuckOn()) {
      const now = new Set();
      for (const g of navigator.getGamepads?.() || []) if (g) g.buttons.forEach((b, i) => { if (b.pressed) now.add(g.index + ':' + i); });
      for (const k of now) if (!pads.has(k)) { const i = +k.split(':')[1]; if (i === 0) location.reload(); else if (i === 1) closeStuck(); }
      pads = now;
    }
    setTimeout(padLoop, 50);
  };
  padLoop();
  addEventListener('keydown', e => {
    if (!stuckOn()) return;
    if (e.code === 'Enter' || e.code === 'NumpadEnter') { e.preventDefault(); location.reload(); }
    else if (e.code === 'Escape' || e.code === 'Backspace') { e.preventDefault(); e.stopPropagation(); closeStuck(); }
  }, true);

  // ?freeze=test: F9 freezes the page 2.5 s, Shift+F9 25 s.
  if (q.get('freeze') === 'test') addEventListener('keydown', e => {
    if (e.code !== 'F9') return;
    e.preventDefault();
    const until = performance.now() + (e.shiftKey ? 25000 : 2500);
    while (performance.now() < until) { /* stuck on purpose */ }
  }, true);
})();
