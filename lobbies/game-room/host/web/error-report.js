// Errors of the browser host go to Ontola's own GlitchTip, which speaks the
// Sentry protocol: an engine panic (warpCrash), a
// partial GPU failure (warpGpuProblem), a failed start and uncaught page
// errors. No Sentry SDK (the wasm is big enough): one envelope POST per
// error, at most five per page load, each message once. Freezes have
// their own detection in freeze-watch.js and never consume this budget.
//
// What a report holds: the error, the build (data-version), the browser's
// user agent, the GPU and limits lines the engine pinned in #warp-log, the
// canvas and window size and the game on screen. Nothing personal: no
// device id, room code, address query or cookies. GlitchTip keeps at most a
// shortened IP address of a direct send.
//
// Automated tests report nothing: a browser driven by Playwright says so in
// navigator.webdriver (two weeks of CI were 21,000 events, players 21).
(() => {
  // The project's DSN. Empty: nothing is sent.
  const DSN = 'https://c1416ef852324fe58e58573650214654@monitor.ontola.io/13';
  const MAX = 5, seen = new Set();
  // Reports a player asked for have their own budget.
  const ASKED = 3;
  let sent = 0, asked = 0;
  const dsn = !navigator.webdriver && /^https:\/\/([0-9a-f]+)@([^/]+)\/(\d+)$/.exec(DSN);
  const hex = n => Array.from(crypto.getRandomValues(new Uint8Array(n)), b => b.toString(16).padStart(2, '0')).join('');
  // Only an engine game id. Never forward a free-form URL or curtain title.
  const gameId = () => {
    const id = document.documentElement.getAttribute('data-playing');
    return !id ? 'room' : /^[a-z][a-z0-9_-]{0,62}$/.test(id) ? id : 'other';
  };
  // Room codes, device ids and tokens out of free text.
  const scrub = text => String(text)
    .replace(/[0-9a-f]{24,}/gi, '[id]')
    .replace(/(https?:\/\/[^\s?#)]*)[?#][^\s:)]*/g, '$1')
    .replace(/\b(room|code)( code)?:? [A-Z0-9]{4,8}\b/g, '$1 [code]');
  const pinned = () => {
    const lines = (document.getElementById('warp-log')?.textContent || '').split('\n');
    return {
      gpu: lines.find(l => l.startsWith('GPU: ')) || null,
      limits: lines.find(l => / storage buffers, \d+ sampled textures/.test(l)) || null,
      log: scrub(lines.filter(Boolean).slice(-16).join('\n')),
    };
  };
  // `more`: { tags, extra } added to the event; `asked`: a player asked
  // for it (its own budget, never deduplicated). Returns the event id, or
  // null when nothing was sent.
  const report = (kind, message, stack, level = 'error', more = {}) => {
    const text = scrub(message || 'unknown error').slice(0, 4000);
    if (!dsn || location.protocol === 'file:') return null;
    if (more.asked) {
      if (asked >= ASKED) return null;
      asked++;
    } else if (kind !== 'freeze') {
      const key = kind + '\n' + text;
      if (sent >= MAX || seen.has(key)) return null;
      seen.add(key);
      sent++;
    }
    const root = document.documentElement, canvas = document.getElementById('warp');
    const version = root.dataset.version || 'dev';
    const game = gameId();
    const { gpu, limits, log } = pinned();
    const [type, ...rest] = text.split('\n');
    const id = hex(16);
    const event = {
      event_id: id,
      timestamp: Date.now() / 1000,
      platform: 'javascript',
      level,
      logger: 'browser-host',
      release: 'warp-browser@' + version.split('-')[0],
      dist: version,
      environment: /(^|\.)splitscreen\.club$/.test(location.hostname) ? 'production' : 'local',
      // The first line names the issue (a panic's place, a GPU error's kind).
      exception: { values: [{ type: kind, value: type.slice(0, 300) + (rest.length ? '\n' + rest.join('\n') : ''), mechanism: { type: kind, handled: kind !== 'crash' } }] },
      tags: {
        kind, game,
        gpu: gpu ? gpu.replace(/^GPU: /, '').replace(/, \d+x\d+.*$/, '').slice(0, 200) : 'unknown',
        renderer: !limits ? 'unknown' : /portable/.test(limits) ? 'portable' : /no trees/.test(limits) ? 'no-trees' : 'full',
        cloud: new URLSearchParams(location.search).get('cloud') === 'off' ? 'off' : 'on',
        ...(more.tags || {}),
      },
      sdk: { name: 'splitscreen.browser', version: '1', settings: { infer_ip: 'never' } },
      request: { url: location.origin + location.pathname, headers: { 'User-Agent': navigator.userAgent } },
      contexts: {
        screen: {
          type: 'screen',
          canvas: canvas ? canvas.width + 'x' + canvas.height : null,
          window: innerWidth + 'x' + innerHeight,
          device_pixel_ratio: devicePixelRatio,
          fullscreen: !!document.fullscreenElement,
        },
        gpu_limits: { type: 'default', gpu, limits },
      },
      extra: { stack: stack ? scrub(stack).slice(0, 4000) : null, log, uptime_s: Math.round(performance.now() / 100) / 10, gamepads: [...(navigator.getGamepads?.() || [])].filter(Boolean).length, ...(more.extra || {}) },
    };
    envelope(id, 'event', event);
    lastEvent = event;
    return id;
  };
  let lastEvent = null, feedbacks = 0;
  // A player's feedback, about an earlier event if there is one. An ordinary
  // info event: GlitchTip stores Sentry's separate feedback items but shows
  // them nowhere. Its own fingerprint: one issue each. At most three a page.
  window.splitscreenFeedback = (message, eventId, source = 'browser-host') => {
    if (!dsn || location.protocol === 'file:' || feedbacks >= ASKED) return null;
    feedbacks++;
    const fid = hex(16), e = lastEvent || {}, text = scrub(message).slice(0, 2000);
    envelope(fid, 'event', {
      event_id: fid, timestamp: Date.now() / 1000, platform: 'javascript', level: 'info', logger: 'feedback',
      // The title goes out in alert mail: no words of the player in it.
      message: `Feedback (${source})`, fingerprint: [fid],
      release: e.release, dist: e.dist, environment: e.environment || (/(^|\.)splitscreen\.club$/.test(location.hostname) ? 'production' : 'local'),
      tags: { ...(e.tags || {}), soort: 'feedback', source }, sdk: { name: 'splitscreen.browser', version: '1', settings: { infer_ip: 'never' } },
      request: { url: location.origin + location.pathname },
      extra: { feedback: text, ...(eventId ? { associated_event_id: eventId } : {}) },
    });
    return fid;
  };
  // A finished game load (Rust app::load_report: the transaction with a
  // span per step): this page's build, browser and GPU added. At most 30 a page.
  let loads = 0;
  window.splitscreenLoadReport = json => {
    if (!dsn || location.protocol === 'file:' || loads >= 30) return null;
    let event;
    try { event = JSON.parse(json); } catch { return null; }
    loads++;
    const version = document.documentElement.dataset.version || 'dev';
    const { gpu } = pinned();
    const gpuName = gpu ? gpu.replace(/^GPU: /, '').replace(/, \d+x\d+.*$/, '').slice(0, 200) : 'unknown';
    event.platform = 'javascript';
    event.release = 'warp-browser@' + version.split('-')[0];
    event.dist = version;
    event.environment = /(^|\.)splitscreen\.club$/.test(location.hostname) ? 'production' : 'local';
    event.tags = { ...(event.tags || {}), gpu: gpuName, os: navigator.userAgentData?.platform || navigator.platform || 'unknown',
      browser: /Firefox\//.test(navigator.userAgent) ? 'firefox' : /Edg\//.test(navigator.userAgent) ? 'edge' : /Chrome\//.test(navigator.userAgent) ? 'chrome' : /Safari\//.test(navigator.userAgent) ? 'safari' : 'other' };
    if (event.contexts) event.contexts.gpu = { name: gpuName };
    event.request = { url: location.origin + location.pathname, headers: { 'User-Agent': navigator.userAgent } };
    envelope(event.event_id, 'transaction', event);
    return event.event_id;
  };
  function envelope(id, type, item) {
    const body = JSON.stringify({ event_id: id, sent_at: new Date().toISOString() }) + '\n' + JSON.stringify({ type }) + '\n' + JSON.stringify(item);
    // text/plain: no CORS preflight. keepalive: also while the page closes.
    const post = url => fetch(url, { method: 'POST', body, keepalive: body.length < 60000, headers: { 'content-type': 'text/plain;charset=UTF-8' }, credentials: 'omit' });
    const direct = () => post(`https://${dsn[2]}/api/${dsn[3]}/envelope/?sentry_key=${dsn[1]}&sentry_version=7&sentry_client=splitscreen-browser/1`).catch(() => {});
    // Through splitscreen.club first: Zen (Firefox) and blockers drop
    // requests to other telemetry hosts (gamenight-cloud browser_errors.rs).
    if (/(^|\.)splitscreen\.club$/.test(location.hostname)) post('/v1/telemetry/browser-errors').then(r => { if (!r.ok) direct(); }, direct);
    else direct();
  }
  // The freeze watch (freeze-watch.js) builds a hang report in a worker,
  // while this page is stuck: the same event, as a ready envelope body.
  window.splitscreenReportTemplate = () => {
    const root = document.documentElement, version = root.dataset.version || 'dev';
    const { gpu, limits, log } = pinned();
    return {
      dsn: dsn && location.protocol !== 'file:' ? { key: dsn[1], host: dsn[2], project: dsn[3] } : null,
      relay: /(^|\.)splitscreen\.club$/.test(location.hostname) && location.protocol !== 'file:',
      event: {
        platform: 'javascript', logger: 'browser-host', level: 'warning',
        release: 'warp-browser@' + version.split('-')[0], dist: version,
        environment: /(^|\.)splitscreen\.club$/.test(location.hostname) ? 'production' : 'local',
        tags: { kind: 'hang', game: gameId(), gpu: gpu ? gpu.replace(/^GPU: /, '').replace(/, \d+x\d+.*$/, '').slice(0, 200) : 'unknown' },
        sdk: { name: 'splitscreen.browser', version: '1', settings: { infer_ip: 'never' } },
        request: { url: location.origin + location.pathname, headers: { 'User-Agent': navigator.userAgent } },
        contexts: { gpu_limits: { type: 'default', gpu, limits } },
        extra: { log },
      },
    };
  };
  // Uncaught errors of the page itself; not browser extensions' (another
  // origin's script shows as "Script error." without a file).
  // After an engine panic the wasm is dead and every later call fails
  // ("unreachable", "Module terminated"): those follow the panic's report.
  const echo = text => crashed && /unreachable|Module terminated/i.test(String(text));
  let crashed = false;
  const reportAny = report;
  window.splitscreenReport = (kind, ...rest) => {
    if (kind === 'crash') crashed = true;
    // A bug report from the table (Back + Y, F4; cloud.rs report_bug): not
    // an error, but the freeze watch adds a freeze just before it.
    if (kind === 'bug-report') { window.splitscreenBugReported?.(); return null; }
    return reportAny(kind, ...rest);
  };
  addEventListener('error', e => {
    if (!e.message || e.message === 'Script error.' || (e.filename && !e.filename.startsWith(location.origin)) || echo(e.message)) return;
    report('page-error', e.message + (e.filename ? '\nat ' + e.filename.replace(location.origin, '').replace(/\?.*$/, '') + ':' + e.lineno + ':' + e.colno : ''), e.error?.stack);
  });
  addEventListener('unhandledrejection', e => {
    const r = e.reason;
    if (echo(r instanceof Error ? r.message : r)) return;
    report('unhandled-rejection', r instanceof Error ? r.message : String(r), r?.stack);
  });

  // What throws nothing: a start that never finishes (the loading card's
  // step unchanged for 60 s) and the cloud room failing (no QR code, no
  // phones). Warnings, once each. A frozen page: freeze-watch.js.
  let step = '', since = performance.now();
  setInterval(() => {
    const card = document.getElementById('warp-progress'), text = document.getElementById('warp-step')?.textContent || '';
    // No progress bar: the card holds a final message (no WebGPU, too old).
    if (!card || card.hidden || card.classList.contains('direct-games') || document.getElementById('warp-track')?.hidden) { step = ''; since = performance.now(); return; }
    if (text !== step) { step = text; since = performance.now(); return; }
    const waited = (performance.now() - since) / 1000;
    // Waiting for a player is not stuck.
    if (waited > 60 && !/press a|join|could not/i.test(text)) report('stall', 'stuck at: ' + text.slice(0, 120) + '\nfor ' + Math.round(waited) + ' s', null, 'warning');
  }, 5000);
  const watchLog = () => {
    const box = document.getElementById('warp-log');
    if (!box) return setTimeout(watchLog, 500);
    new MutationObserver(() => {
      const line = box.textContent.split('\n').find(l => /^cloud room: .*HTTP [45]\d\d/.test(l));
      if (line) report('cloud', line.replace(/^cloud room: /, ''), null, 'warning');
    }).observe(box, { childList: true, characterData: true, subtree: true });
  };
  watchLog();
})();
