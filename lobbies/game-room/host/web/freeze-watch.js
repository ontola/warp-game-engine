// Freezes in the browser host: say something instead of a page that just
// hangs (Joep, 30 November 2026: "iets tonen, een error state, een report
// button, een sorry").
//
// The engine draws on the page's own thread, so while it is stuck the page
// can run no script and change nothing. Three things still work:
//
// 1. During the freeze, a "Hang on" card in the top-centre hint zone. It is
//    an opacity animation with a 2 s delay that every frame starts over;
//    the browser's compositor plays it on its own once the frames stop
//    (Chrome, Edge, Safari, and Firefox where its compositor is free).
//    After 15 s its line says how to reload instead.
// 2. A worker that keeps time on its own thread: no frame for 20 s while
//    the page is shown, and it sends a `hang` report to Sentry while the
//    page is still stuck (a page that never comes back has no other way).
// 3. After the freeze, a "Sorry" card: how long it was, that it was us, and
//    Report (a click, or Back + Y / F4 at the table, which the room already
//    takes as a bug report). Freezes of 5 s or more are reported by
//    themselves; Report adds the player's word to it as user feedback.
//
// And a load that stops moving (the bottom loading card's step unchanged
// for 45 s) gets a panel with Reload (A) and Keep waiting (B).
//
// ?freeze=off turns all of it off; ?freeze=test adds F9 (2.5 s freeze)
// and Shift+F9 (25 s freeze) to try it.
(() => {
  const q = new URLSearchParams(location.search);
  if (q.get('freeze') === 'off') return;
  const HANG_MS = 2000, STILL_MS = 15000, SORRY_MS = 2000, AUTO_MS = 5000, WORKER_MS = 20000, STUCK_MS = 45000;
  // With the small loading card on screen (a game loading, Spellstorm
  // between levels) the wait is already shown: the Hang on card only after
  // 10 s and the Sorry card only after 15 s. Reports go as always (Joep,
  // 2 December 2026: a loading screen instead of "it hangs").
  const LOADING_HANG_MS = 10000, LOADING_SORRY_MS = 15000;
  const root = document.documentElement;
  const mac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
  const reloadKeys = mac ? '<kbd>⌘</kbd><kbd>R</kbd>' : '<kbd>F5</kbd>';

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
.freeze-card kbd{font-size:.8em}
#freeze-hang{opacity:0;pointer-events:none;will-change:opacity}
#freeze-hang[hidden]{display:none}
#freeze-hang .swap{display:grid}
#freeze-hang .swap>span{grid-area:1/1;will-change:opacity}
#freeze-hang .still{opacity:0;color:var(--text)}
#freeze-sorry{opacity:0;visibility:hidden;transform:translate(-50%,-12px);transition:opacity .25s ease-in,visibility .25s}
#freeze-sorry.on{opacity:1;visibility:visible;transform:translate(-50%,0);transition:opacity .35s ease-out,transform .35s ease-out,visibility .35s}
#freeze-sorry.thanks small{color:var(--green)}
.freeze-actions{display:flex;align-items:center;gap:10px;flex-wrap:wrap;margin-top:10px}
.freeze-actions button{font:800 15px Outfit,system-ui;padding:8px 16px;border-radius:12px;border:0;cursor:pointer;background:rgba(255,255,255,.1);color:var(--text)}
.freeze-actions button.primary{background:var(--violet-deep);color:#fff}
.freeze-actions button:hover{filter:brightness(1.15)}
.freeze-actions .chord{color:var(--muted);font-size:.9em;margin-left:4px}
.freeze-actions .chord b{color:var(--text);font-weight:800}
#freeze-sorry.thanks .freeze-actions{display:none}
.pad-y,.pad-b,.freeze-actions .pad-a{display:inline-grid;place-items:center;width:1.4em;height:1.4em;border-radius:50%;color:#0d1020;font:800 .85em/1 Outfit,system-ui;vertical-align:middle;position:relative;top:-.06em;margin:0 .15em}
.pad-y{background:#f2c14e}.pad-b{background:#e2574c}
#freeze-stuck{position:fixed;inset:0;z-index:5;display:flex;align-items:center;justify-content:center;padding:24px;background:rgba(10,12,24,.72);
  opacity:0;visibility:hidden;transition:opacity .25s ease-in,visibility .25s}
#freeze-stuck.on{opacity:1;visibility:visible;transition:opacity .35s ease-out,visibility .35s}
#freeze-stuck .freeze-card{position:static;transform:none;padding:22px 28px}
#freeze-stuck .freeze-actions{margin-top:14px}`;
  document.head.appendChild(style);

  const el = html => { const t = document.createElement('template'); t.innerHTML = html.trim(); return document.body.appendChild(t.content.firstChild); };
  const hang = el(`<div id="freeze-hang" class="freeze-card" role="status" aria-live="off">
    <small>One moment</small><strong>Hang on, catching up</strong><div class="swap"><span class="busy">The browser is busy. This usually takes a few seconds.</span>
    <span class="still">Still stuck? Press ${reloadKeys} to reload.</span></div></div>`);
  const sorry = el(`<div id="freeze-sorry" class="freeze-card" role="status">
    <small>Sorry</small><strong>Sorry about that freeze</strong><span id="freeze-what"></span>
    <div class="freeze-actions"><button type="button" class="primary" data-report>Report it</button><button type="button" data-hide>Hide</button>
    <span class="chord with-pad">or <kbd class="pill">Back</kbd>+<i class="pad-y">Y</i></span><span class="chord no-pad">or <kbd>F4</kbd></span></div></div>`);
  const stuck = el(`<div id="freeze-stuck" role="alertdialog" aria-labelledby="freeze-stuck-title">
    <div class="freeze-card"><small>Sorry</small><strong id="freeze-stuck-title">This is taking too long</strong><span id="freeze-stuck-what"></span>
    <div class="freeze-actions"><button type="button" class="primary" data-reload><i class="pad-a">A</i> Reload</button><button type="button" data-wait><i class="pad-b">B</i> Keep waiting</button></div></div></div>`);

  // 1. The card the compositor shows by itself: both animations start over
  // on every frame, so they only get to their end when frames stop.
  const anims = [
    hang.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 350, delay: HANG_MS, fill: 'forwards', easing: 'ease-out' }),
    // After 15 s the muted line gives its place to how to reload.
    hang.querySelector('.busy').animate([{ opacity: 1 }, { opacity: 0 }], { duration: 250, delay: STILL_MS, fill: 'forwards', easing: 'ease-in' }),
    hang.querySelector('.still').animate([{ opacity: 0 }, { opacity: 1 }], { duration: 350, delay: STILL_MS + 250, fill: 'forwards', easing: 'ease-out' }),
  ];
  // The room's own notices in the same top-centre zone (the controller
  // hint, Back hint, join hint...): faded out by the compositor as the
  // Hang on card comes in, the same way, so the two never overlap (Joep,
  // 3 December 2026). One keyframe: from whatever the notice shows now.
  const NOTICES = '#back-hint,#join-hint,#pad-hint';
  const hidden = new Map();
  const hideNotices = () => {
    for (const el of document.querySelectorAll(NOTICES)) {
      if (!hidden.has(el)) hidden.set(el, el.animate([{ opacity: 0 }], { duration: 200, delay: HANG_MS, fill: 'forwards' }));
    }
    for (const [el, a] of hidden) {
      if (!el.isConnected) { a.cancel(); hidden.delete(el); continue; }
      a.effect.updateTiming({ delay: anims[0].effect.getTiming().delay });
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
    const p = progress(), game = root.getAttribute('data-playing');
    if (curtain()) return { phase: 'loading', game: document.getElementById('warp-curtain-title')?.textContent || game || 'room', step: document.getElementById('warp-curtain-step')?.textContent || '' };
    if (p && !p.hidden) return { phase: p.classList.contains('later') ? 'loading' : 'first-load', game: game || 'room', step: document.getElementById('warp-step')?.textContent || '' };
    return { phase: game ? 'game' : 'room', game: game || 'room', step: '' };
  };

  // 2. The worker: its own clock while the page is stuck.
  let worker = null;
  try {
    const src = `let last = Date.now(), visible = true, tpl = null, sent = 0, origin = '';
onmessage = e => { const d = e.data; last = Date.now(); if (!d || typeof d !== 'object') return; if (d.tpl) tpl = d.tpl; if (d.origin) origin = d.origin; if ('visible' in d) visible = d.visible; if (d.recovered) armed = true; };
let armed = true;
const hex = n => Array.from(crypto.getRandomValues(new Uint8Array(n)), b => b.toString(16).padStart(2, '0')).join('');
setInterval(() => {
  const gap = Date.now() - last;
  if (!tpl || !tpl.dsn || !visible || !armed || sent >= 2 || gap < ${WORKER_MS}) return;
  armed = false; sent++;
  const id = hex(16), t = tpl, d = t.dsn;
  const event = Object.assign({}, t.event, { event_id: id, timestamp: Date.now() / 1000,
    exception: { values: [{ type: 'hang', value: 'page frozen in ' + t.where.phase + ', not back after 20 s', mechanism: { type: 'hang', handled: true } }] },
    tags: Object.assign({}, t.event.tags, { phase: t.where.phase, game: t.where.game }),
    extra: Object.assign({}, t.event.extra, { frozen_s: Math.round(gap / 1000), loading_step: t.where.step, uptime_s: t.uptime_s }) });
  const body = JSON.stringify({ event_id: id, sent_at: new Date().toISOString() }) + '\\n' + JSON.stringify({ type: 'event' }) + '\\n' + JSON.stringify(event);
  const post = url => fetch(url, { method: 'POST', body, headers: { 'content-type': 'text/plain;charset=UTF-8' }, credentials: 'omit' });
  const direct = () => post('https://' + d.host + '/api/' + d.project + '/envelope/?sentry_key=' + d.key + '&sentry_version=7&sentry_client=splitscreen-browser/1').catch(() => {});
  if (t.relay) post(origin + '/v1/telemetry/browser-errors').then(r => { if (!r.ok) direct(); }, direct); else direct();
}, 1000);`;
    worker = new Worker(URL.createObjectURL(new Blob([src], { type: 'text/javascript' })));
    worker.postMessage({ origin: location.origin });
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

  // 3. After a freeze: the sorry card.
  let hangLoading = false, last = performance.now(), resetAt = 0, posted = 0, hideTimer = 0;
  let freeze = null; // { ms, at, where, eventId, reported }
  const seconds = ms => ms < 10000 ? (ms / 1000).toFixed(1).replace(/\.0$/, '') : String(Math.round(ms / 1000));
  const bucket = ms => ms < 10000 ? '5-10 s' : ms < 30000 ? '10-30 s' : '30 s or more';
  const hideSorry = () => { sorry.classList.remove('on'); clearTimeout(hideTimer); };
  const showSorry = f => {
    sorry.classList.remove('thanks');
    sorry.querySelector('small').textContent = 'Sorry';
    sorry.querySelector('strong').textContent = 'Sorry about that freeze';
    const what = f.where.phase === 'game' ? 'The game' : f.where.phase === 'loading' ? 'Loading' : 'The room';
    document.getElementById('freeze-what').textContent = `${what} stopped for ${seconds(f.ms)} s. That was us, not you.`;
    sorry.classList.add('on');
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => { if (!sorry.matches(':hover')) hideSorry(); else sorry.addEventListener('mouseleave', hideSorry, { once: true }); }, 12000);
  };
  const thank = () => {
    sorry.classList.add('thanks', 'on');
    sorry.querySelector('small').textContent = 'Reported';
    sorry.querySelector('strong').textContent = 'Thanks, we got it';
    document.getElementById('freeze-what').textContent = 'It helps us find what made it stop.';
    clearTimeout(hideTimer);
    hideTimer = setTimeout(hideSorry, 3500);
  };
  const reportFreeze = (f, how) => {
    if (!f || f.reported) return;
    f.reported = true;
    let id = f.eventId;
    if (!id) id = window.splitscreenReport?.('freeze', `page froze in ${f.where.phase}`, null, 'warning', { asked: true, tags: { phase: f.where.phase, reported: 'player' }, extra: { freeze_ms: Math.round(f.ms), loading_step: f.where.step } });
    window.splitscreenFeedback?.(`${how}: froze ${seconds(f.ms)} s in ${f.where.phase} (${f.where.game})`, id, 'freeze-card');
  };
  sorry.querySelector('[data-report]').addEventListener('click', e => { e.stopPropagation(); reportFreeze(freeze, 'Report on the freeze card'); thank(); });
  sorry.querySelector('[data-hide]').addEventListener('click', e => { e.stopPropagation(); hideSorry(); });
  // Back + Y or F4 (cloud.rs report_bug -> error-report.js): the room's bug
  // report; a freeze in the two minutes before it goes along to Sentry.
  window.splitscreenBugReported = () => {
    if (freeze && !freeze.reported && performance.now() - freeze.at < 120000) {
      reportFreeze(freeze, 'Bug report at the table (Back + Y / F4)');
    }
    // The room's own hint ("Bug reported in ...") says it went, in the
    // same top-centre zone: one card at a time.
    hideSorry();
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
    if (gap >= SORRY_MS && shown && !crashed()) {
      const w = where();
      // A window going fullscreen holds the engine on purpose (window.warpHold).
      if (w.phase !== 'first-load' && !window.warpHold) {
        freeze = { ms: gap, at: now, where: w, eventId: null, reported: false };
        if (gap >= AUTO_MS) freeze.eventId = window.splitscreenReport?.('freeze', `page froze ${bucket(gap)} in ${w.phase}`, null, 'warning', { tags: { phase: w.phase }, extra: { freeze_ms: Math.round(gap), loading_step: w.step } }) || null;
        // Back + Y can still report it within two minutes.
        if (w.phase !== 'loading' || gap >= LOADING_SORRY_MS) showSorry(freeze);
      } else if (gap >= 10000) {
        window.splitscreenReport?.('freeze', `page froze ${bucket(gap)} in ${w.phase}`, null, 'warning', { tags: { phase: w.phase }, extra: { freeze_ms: Math.round(gap), loading_step: w.step } });
      }
      worker?.postMessage({ recovered: true });
    }
    // Start the hang card's clock over (a few times a second is enough).
    if (now - resetAt > 200) {
      resetAt = now;
      const off = firstLoad() || crashed();
      if (hang.hidden !== off) hang.hidden = off;
      const p = progress(), loading = (!!p && !p.hidden && p.classList.contains('later')) || curtain();
      if (loading !== hangLoading) {
        hangLoading = loading;
        const extra = loading ? LOADING_HANG_MS - HANG_MS : 0;
        anims.forEach((a, i) => a.effect.updateTiming({ delay: [HANG_MS, STILL_MS, STILL_MS + 250][i] + extra }));
      }
      for (const a of anims) a.currentTime = 0;
      // No Hang on card (the first loading screen): the notices stay.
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
