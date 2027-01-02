#!/usr/bin/env node
// Browser smoke test of a /play/ bundle (build/web): Chromium with WebGPU
// (SwiftShader, no GPU needed) opens the Game Room, then plays every game on
// its shelf in turn (switch_game, as Play at the TV does) and goes back to
// the room after each, resumes it from the room (Y at the TV) and goes back
// again. It fails on an engine panic, a GPU error, a page or
// console error, the crash or GPU-problem notice, a game whose first frame
// never comes, or a picture that is all one colour.
//
//   node engine/tools/play-smoke.cjs build/web [--browser chromium|firefox|webkit] [--games a,b] [--report out.json] [--shots DIR] [--shaders DIR] [--query a=b&c=d]
//       [--pipelines FILE] [--pipeline-log FILE] [--offline]
//
// --browser firefox runs Playwright's Firefox with WebGPU switched on
// (dom.webgpu.enabled): the wgpu and naga that Firefox and Zen use, here on
// Vulkan (Mesa's lavapipe, also on the CPU). Chrome's Tint and Firefox's naga
// accept different WGSL and the two WebGPU APIs differ in details, so a
// bundle that runs in Chrome can stay grey in Zen. --browser webkit is
// Playwright's WebKit, Safari's engine; it has WebGPU on a Mac (Metal), so it
// runs on a macOS runner (the release workflow's webkit job), not on Linux.
//
// --shaders DIR writes every WGSL module the page and its game workers
// compiled (one .wgsl per distinct source) for engine/tools/hlsl-check.py,
// which runs them through naga's HLSL output and DXC as Firefox on Windows
// does. The 3D view renders 180 lines high (?render=180) on a 640x360 page:
// SwiftShader draws on the CPU.
//
// --pipelines FILE writes every pipeline the page and its workers asked the
// browser for (one JSON line each: the phase of the run, the create call,
// label, and per stage the module, entry point and override constants),
// with, for createXPipelineAsync, the ms until the browser had compiled it
// ("ms"; stand-ins of the prewarm are left out). --pipeline-log FILE turns
// on the engine's own pipeline log on the page (window.warp.pipeline_log,
// render/src/pipeline_log.rs; not in game workers) and writes its lines,
// each with the phase it was taken in. engine/tools/shader-share-report.py
// --browser runs this and reports which pipelines each game shares with the
// room and the games before it.
//
// With --gpu hardware a start slower than its limit fails too, and a game
// that starts on the light renderer is watched until it moves to the full
// one (play-smoke-load.cjs).
//
// Needs Playwright (npm i playwright, its Chromium) and a display: run it
// under `xvfb-run -a` on a server. Headless Chromium loses the SwiftShader
// device after a few frames ("Device was destroyed"); a real (virtual)
// window does not. engine/tools/play-release.py runs this as a release
// check (engine/docs/play-release.md).
'use strict';
const http = require('http'), fs = require('fs'), path = require('path'), zlib = require('zlib');
const { waitForRoom } = require('./play-smoke-room.cjs');
const { SWITCH_PAUSE_MS, measure, overLimit } = require('./play-smoke-load.cjs');
let playwright;
try { playwright = require('playwright'); } catch { console.error('play-smoke: needs playwright (npm i playwright)'); process.exit(2); }

const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i >= 0 ? args.splice(i, 2)[1] : dflt; };
const browserName = opt('--browser', 'chromium');
const report = opt('--report'), shots = opt('--shots'), only = opt('--games'), shaderDir = opt('--shaders'), pipeFile = opt('--pipelines'), query = opt('--query');
const engineLog = opt('--pipeline-log');
// --offline: requests to other hosts (the error reports to GlitchTip, fonts)
// get an empty answer from here instead of going out: for a machine whose
// network refuses them, where each refusal would count as a failure.
const offline = args.includes('--offline') && !!args.splice(args.indexOf('--offline'), 1);
const roomTimeout = +opt('--room-timeout', 240) * 1000, gameTimeout = +opt('--game-timeout', 300) * 1000;
// --gpu hardware: Chromium on the machine's own GPU (the Mancave's GPU checks,
// gpu-checks.yml) instead of SwiftShader.
const hardware = opt('--gpu', 'software') === 'hardware';
// --wait-prepared S: before each Play, wait up to S seconds for the page to
// have prepared the next game ("prepared on the page"), so the run checks
// that a prepared game starts at once (Joep: Play must be instant). With
// --games next, Play starts whichever game the page prepared.
const waitPrepared = +opt('--wait-prepared', 0) * 1000;
const dir = path.resolve(args[0] || 'build/web');
const library = JSON.parse(fs.readFileSync(path.join(dir, 'games/library.json'), 'utf8')).filter(g => !g.web_entry);
const games = only ? only.split(',').map(f => library.find(g => g.folder === f) || { folder: f, title: f }) : library;

// Every WGSL module the engine compiles, page and workers alike, reaches
// the console once as `WARP_WGSL {label, code}`.
const CAPTURE = `(() => { const D = self.GPUDevice && GPUDevice.prototype; if (!D || D.__warpWgsl) return; D.__warpWgsl = true;
  const seen = new Set(), real = D.createShaderModule;
  D.createShaderModule = function (desc) { const m = real.apply(this, arguments); try { const c = desc && desc.code; if (c) { let h = 0; for (let i = 0; i < c.length; i++) h = (h * 31 + c.charCodeAt(i)) | 0; m.__warpId = (desc.label || '') + '#' + (h >>> 0).toString(16); if (!seen.has(c)) { seen.add(c); console.debug('WARP_WGSL ' + JSON.stringify({ label: desc.label || '', code: c })); } } } catch (e) {} return m; };
  // Every pipeline asked for (--pipelines): what the browser compiles. An
  // async one is logged once the browser has it, with the ms it took
  // (from the ask); the prewarm's stand-ins (no compile) are left out.
  const stage = s => s && { m: s.module && s.module.__warpId, e: s.entryPoint || '', c: s.constants || {} };
  for (const name of ['createRenderPipeline', 'createRenderPipelineAsync', 'createComputePipeline', 'createComputePipelineAsync']) {
    const f = D[name];
    D[name] = function (desc) {
      let line = null;
      try {
        const st = desc.compute || desc.vertex;
        if (!(st && st.entryPoint === 'warp_prewarm_stand_in')) line = { k: name, l: desc.label || '', v: stage(desc.vertex), f: stage(desc.fragment), c: stage(desc.compute) };
      } catch (e) {}
      const t = performance.now(), made = f.apply(this, arguments);
      if (line && name.endsWith('Async') && made && made.then) {
        made.then(() => { line.ms = Math.round(performance.now() - t); console.debug('WARP_PIPE ' + JSON.stringify(line)); },
          e => { line.ms = Math.round(performance.now() - t); line.error = String(e && e.message || e).slice(0, 300); console.debug('WARP_PIPE ' + JSON.stringify(line)); });
      } else if (line) console.debug('WARP_PIPE ' + JSON.stringify(line));
      return made;
    };
  }
})();\n`;
const types = { '.html': 'text/html', '.css': 'text/css', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.ogg': 'audio/ogg', '.mp3': 'audio/mpeg', '.woff2': 'font/woff2', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json', '.png': 'image/png', '.jpg': 'image/jpeg', '.ttf': 'font/ttf', '.wgsl': 'text/plain' };
const server = http.createServer((q, r) => {
  let p = decodeURIComponent(q.url.split('?')[0]);
  if (p.endsWith('/')) p += 'index.html';
  const file = path.join(dir, path.normalize(p));
  if (!file.startsWith(dir)) { r.writeHead(403); r.end(); return; }
  fs.readFile(file, (e, data) => {
    if (e) { r.writeHead(404); r.end(); return; }
    r.writeHead(200, { 'Content-Type': types[path.extname(file)] || 'application/octet-stream', 'Cache-Control': 'no-cache' });
    r.end(path.basename(file) === 'game-worker.js' ? Buffer.concat([Buffer.from(CAPTURE), data]) : data);
  });
});

// Engine log lines and console messages that mean the build is broken.
const FATAL = /panicked|First GPU error|GPU error:|frame error|start failed|GPU setup failed|WebGPU could not start|device lost|RuntimeError|unreachable executed|Could not start|failed to load|out of memory/i;
// A warmed game worker that is not used is closed; its GPU device then
// reports this loss. Harmless: the game loads on the page instead.
const BENIGN = /A valid external Instance reference no longer exists/;
// A Warp game's first frame, or an HTML game the page shows (html-game.js).
const READY = /^(.*): (?:first frame completed in|shown by the page) (\d+) ms/;

// Distinct colours on a grid of a PNG screenshot (RGB/RGBA, 8 bit).
function colours(png) {
  const w = png.readUInt32BE(16), h = png.readUInt32BE(20), type = png[25];
  const bpp = type === 6 ? 4 : 3;
  const chunks = [];
  for (let o = 8; o < png.length;) {
    const len = png.readUInt32BE(o), kind = png.toString('ascii', o + 4, o + 8);
    if (kind === 'IDAT') chunks.push(png.subarray(o + 8, o + 8 + len));
    o += 12 + len;
  }
  const raw = zlib.inflateSync(Buffer.concat(chunks)), stride = w * bpp, img = Buffer.alloc(h * stride);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)], src = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? img[y * stride + x - bpp] : 0, b = y ? img[(y - 1) * stride + x] : 0, c = x >= bpp && y ? img[(y - 1) * stride + x - bpp] : 0;
      const pa = Math.abs(b - c), pb = Math.abs(a - c), pc = Math.abs(a + b - 2 * c);
      const pred = [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][f];
      img[y * stride + x] = (src[x] + pred) & 255;
    }
  }
  const seen = new Set();
  for (let y = 0; y < h; y += Math.max(1, h >> 5)) for (let x = 0; x < w; x += Math.max(1, w >> 5)) {
    const i = y * stride + x * bpp;
    seen.add((img[i] >> 3) << 10 | (img[i + 1] >> 3) << 5 | img[i + 2] >> 3);
  }
  return seen.size;
}

(async () => {
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  const url = `http://127.0.0.1:${server.address().port}/?cloud=off&players=2&render=180${query ? '&' + query : ''}`;
  const browser = browserName === 'firefox'
    ? await playwright.firefox.launch({
      headless: false,
      firefoxUserPrefs: { 'dom.webgpu.enabled': true, 'dom.webgpu.workers.enabled': true, 'gfx.webgpu.ignore-blocklist': true,
        'media.autoplay.default': 0, 'media.autoplay.blocking_policy': 0 },
    })
    : browserName === 'webkit'
    ? await playwright.webkit.launch({ headless: false })
    : await playwright.chromium.launch({
      headless: false,
      args: ['--enable-unsafe-webgpu', ...(hardware ? [] : ['--enable-features=Vulkan', '--use-vulkan=swiftshader', '--use-webgpu-adapter=swiftshader',
        '--disable-vulkan-surface']), '--ignore-gpu-blocklist', '--disable-gpu-watchdog', '--disable-gpu-process-crash-limit', '--autoplay-policy=no-user-gesture-required',
        // On someone's own computer the games stay silent (Joep, 30 November 2026).
        ...(hardware ? ['--mute-audio'] : [])],
    });
  console.log(`${browserName} ${browser.version()}`);
  const page = await browser.newPage({ viewport: { width: 640, height: 360 } });
  if (offline) await page.context().route(r => !/^https?:\/\/127\.0\.0\.1[:/]/.test(r.href) && /^https?:/.test(r.href), r => r.fulfill({ status: 204, body: '' }));
  // Not every browser says it is automated: no error reports to GlitchTip (error-report.js).
  await page.addInitScript(() => Object.defineProperty(navigator, 'webdriver', { get: () => true }));
  await page.addInitScript(CAPTURE);
  // --pipeline-log: the engine's pipeline log on as soon as the page's
  // engine asks for its GPU device (before its first shader module).
  if (engineLog) await page.addInitScript(() => {
    const A = self.GPUAdapter && GPUAdapter.prototype;
    if (!A || A.__warpLog) return; A.__warpLog = true;
    const real = A.requestDevice;
    A.requestDevice = function () {
      const p = real.apply(this, arguments);
      p.then(() => { try { if (window.warp && window.warp.pipeline_log) window.warp.pipeline_log(true); } catch (e) {} }, () => {});
      return p;
    };
  });
  // The page's longest pause between animation frames since the last reset:
  // the room must keep moving while a game loads (Joep, 27 November 2026).
  await page.addInitScript(() => {
    window.__warpGap = 0; window.__warpReady = 0; let last = 0;
    // Until the game is ready to switch to ("ready N ms after Play"): after
    // that its own first frame is on screen.
    const log = console.log;
    console.log = (...a) => { if (!window.__warpReady && String(a[0]).includes('ms after Play')) window.__warpReady = performance.now(); return log.apply(console, a); };
    // Behind the curtain (Firefox: index.html #warp-curtain, fully faded
    // in) the room is not on screen: a pause there is no frozen picture.
    let lastCovered = false;
    window.__warpCovered = 0;
    const covered = () => { const c = document.getElementById('warp-curtain'); return !!c && !c.hidden && +getComputedStyle(c).opacity > 0.99; };
    const tick = t => {
      const now = covered();
      if (last && !window.__warpReady && !lastCovered) {
        window.__warpGap = Math.max(window.__warpGap, t - last);
        if (t - last > 100) (window.__warpGaps = window.__warpGaps || []).push(Math.round(t - (window.__warpT0 || 0)) + '+' + Math.round(t - last));
      }
      if (last && lastCovered) window.__warpCovered += t - last;
      // Every pause over a quarter second, room or game, covered or not: [end (Date.now), ms, covered].
      if (last && t - last > 250) (window.__warpAllGaps = window.__warpAllGaps || []).push([Date.now(), Math.round(t - last), lastCovered]);
      last = t; lastCovered = now; requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  const shaders = new Map(), pipes = [], engineLines = [];
  let phase = 'room';
  // A new phase: the engine's pipeline log so far belongs to the one before.
  const takeLog = async () => {
    if (!engineLog) return;
    const text = await within(page.evaluate(() => window.warp && window.warp.pipeline_log_take ? window.warp.pipeline_log_take() : ''), 30000).catch(() => '');
    for (const line of String(text || '').split('\n')) if (line.trim()) engineLines.push(JSON.stringify({ phase, ...JSON.parse(line) }));
  };
  const setPhase = async name => { await takeLog(); phase = name; };
  const t0 = Date.now(), log = [], problems = [];
  const stamp = () => ((Date.now() - t0) / 1000).toFixed(1);
  // Games warmed in a Web Worker (game-worker.js) draw and log there.
  const onConsole = m => {
    const text = m.text();
    if (text.startsWith('WARP_PIPE ')) { pipes.push({ at: phase, ...JSON.parse(text.slice(10)) }); return; }
    if (text.startsWith('WARP_WGSL ')) {
      try { const s = JSON.parse(text.slice(10)); if (!shaders.has(s.code)) shaders.set(s.code, s.label); } catch {}
      return;
    }
    if (/^loading: /.test(text)) return;
    log.push(text);
    console.log(`${stamp()} ${m.type() === 'log' ? '' : m.type() + ' '}${text.slice(0, 400)}`);
    if ((m.type() === 'error' || FATAL.test(text)) && !BENIGN.test(text)) problems.push(text.slice(0, 600));
  };
  page.on('console', onConsole);
  page.on('worker', w => {
    w.on('console', onConsole);
    w.on('error', e => problems.push('worker error: ' + (e.message || e)));
  });
  page.on('pageerror', e => {
    const where = (e.stack || '').split('\n').slice(0, 12).join('\n');
    problems.push('page error: ' + e.message + (where ? '\n' + where : ''));
    console.log(`${stamp()} PAGE ERROR ${e.message}\n${where}`);
  });
  page.on('crash', () => problems.push('the page crashed'));
  page.on('requestfailed', r => problems.push(`request failed: ${r.url()} (${r.failure()?.errorText})`));
  page.on('response', r => { if (r.status() >= 400) problems.push(`HTTP ${r.status()}: ${r.url()}`); });

  const results = [];
  const within = (promise, ms) => Promise.race([promise, new Promise((_, no) => setTimeout(() => no(new Error(`no answer within ${ms / 1000} s`)), ms))]);
  // Wait for a new "first frame completed" line from `from` on, or a problem.
  const ready = async (from, timeout, accept) => {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      if (problems.length) return { error: problems.join('\n') };
      const notice = await within(page.evaluate(() => [document.getElementById('warp-crash'), document.getElementById('warp-gpu-problem')]
        .filter(e => e && !e.hidden).map(e => e.textContent.trim().slice(0, 300)).join(' | ')), 60000).catch(e => /no answer/.test(e.message) ? '' : 'page gone: ' + e.message);
      if (notice) return { error: notice };
      for (let i = from; i < log.length; i++) {
        const m = READY.exec(log[i]);
        if (m && accept(m[1])) return { title: m[1], ms: +m[2] };
      }
      await page.waitForTimeout(500);
    }
    return { error: `no first frame within ${timeout / 1000} s` };
  };
  const look = async (name) => {
    const png = await page.screenshot({ timeout: 90000 });
    if (shots) { fs.mkdirSync(shots, { recursive: true }); fs.writeFileSync(path.join(shots, name + '.png'), png); }
    return colours(png);
  };
  // A game that started on the light renderer moves to the full one once
  // that is compiled: the picture after it, and no freeze on the way.
  const toFull = async (name, from) => {
    const said = text => log.slice(from).some(l => l.startsWith(`${name}: ${text}`));
    if (!said('full renderer compiling in the background')) return {};
    const end = Date.now() + gameTimeout;
    await page.evaluate(() => { window.__warpAllGaps = []; }).catch(() => {});
    while (!said('moving to the full renderer')) {
      if (problems.length) return { error: problems.join('\n') };
      if (Date.now() > end) return { error: `still on the light renderer after ${gameTimeout / 1000} s` };
      await page.waitForTimeout(250);
    }
    await settle(3000);
    const pause = await page.evaluate(() => Math.max(0, ...(window.__warpAllGaps || []).map(g => g[1]))).catch(() => -1);
    await look(name + '-full').catch(() => -1);
    if (problems.length) return { error: problems.join('\n') };
    if (hardware && pause > SWITCH_PAUSE_MS) return { error: `a pause of ${pause} ms on the way to the full renderer, over the limit of ${SWITCH_PAUSE_MS} ms` };
    return { detail: `full renderer in play, longest pause ${pause > 0 ? pause : 'under 250'} ms` };
  };
  const settle = async (ms) => { const end = Date.now() + ms; while (Date.now() < end && !problems.length) await page.waitForTimeout(250); };
  const record = (name, r, started) => {
    const ok = !r.error;
    results.push({ name, ok, detail: ok ? r.detail : r.error, seconds: +((Date.now() - started) / 1000).toFixed(1) });
    console.log(`${ok ? 'ok  ' : 'FAIL'} browser:${name}: ${ok ? r.detail : r.error}`);
    return ok;
  };

  let started = Date.now();
  await page.goto(url);
  let room = await ready(0, roomTimeout, () => true);
  const roomTitle = room.title;
  const backToRoom = async (name, snapshot) => {
    const from = log.length, since = Date.now();
    await within(page.evaluate(() => window.warp.back_to_room()), 120000).catch(e => problems.push('back_to_room: ' + e.message));
    // Keep the screenshot, but never use a screenshot or elapsed time as
    // evidence that the game is ready for Resume or the next Play.
    if (snapshot && shots && !problems.length) {
      await settle(3000);
      await look(name).catch(() => {});
    }
    await waitForRoom({ log, from, roomTitle, problems, timeout: roomTimeout });
    if (problems.length) return record(name, { error: problems.join('\n') }, since);
    return true;
  };
  if (!room.error) {
    await settle(3000);
    const n = await look('room').catch(() => -1);
    if (problems.length) room = { error: problems.join('\n') };
    else if (n < 0) room = { error: 'no picture within 180 s (screenshot timed out)' };
    else if (n < 8) room = { error: `the room's picture is nearly one colour (${n} colours)` };
    else room.detail = `first frame after ${room.ms} ms, ${n} colours`;
    const slow = hardware && !room.error && overLimit('room', { ms: room.ms, pipelines: measure(roomTitle, log).pipelines });
    if (slow) room = { error: slow };
  }
  // A broken game can leave the engine unusable for the next, so after a
  // failure the page loads again and the room comes back before the next
  // game: one failing game no longer hides the ones after it (December
  // 2026: resume-sideways failing left Spellstorm, Space Racer and Growing
  // Guns "not reached" for days).
  const fresh = async () => {
    console.log(`${stamp()} loading the page again so the next games are still checked`);
    problems.length = 0; await takeLog(); phase = 'room-again';
    const from = log.length;
    await within(page.goto(url), 120000).catch(e => problems.push('reload: ' + e.message));
    const again = await ready(from, roomTimeout, () => true);
    if (again.error) { record('room-again', again, Date.now()); return false; }
    await settle(3000);
    problems.length = 0;
    return true;
  };
  if (record('room', room, started)) {
    for (let g of games) {
      started = Date.now();
      if (waitPrepared) {
        // A prepare not yet used by a Play: more "(graphics too)" lines than uses.
        const count = re => log.filter(l => re.test(l)).length;
        const end = Date.now() + waitPrepared;
        await page.evaluate(() => { window.__warpGap = 0; window.__warpReady = 0; }).catch(() => {});
        while (Date.now() < end && !problems.length && count(/prepared on the page in .*\((graphics too|load only)\)/) <= count(/using the game prepared on the page/)) await page.waitForTimeout(500);
        const fresh = count(/prepared on the page in .*\((graphics too|load only)\)/) > count(/using the game prepared on the page/);
        const last = fresh && log.filter(l => /prepared on the page in .*\((graphics too|load only)\)/.test(l)).pop();
        if (g.folder === 'next' && last) g = library.find(x => x.folder === last.split(':')[0]) || { folder: last.split(':')[0], title: last.split(':')[0] };
      }
      if (waitPrepared) {
        // Joep: the room never freezes, also while it prepares the next game.
        const gap = await page.evaluate(() => Math.round(window.__warpGap)).catch(() => -1);
        console.log(`longest pause between the room's frames while the next game was prepared: ${gap} ms`);
      }
      if (g.folder === 'next') { record('next', { error: `no game prepared within ${waitPrepared / 1000} s` }, started); break; }
      const from = log.length;
      await page.evaluate(() => { window.__warpGap = 0; window.__warpReady = 0; window.__warpCovered = 0; window.__warpGaps = []; window.__warpT0 = performance.now(); }).catch(() => {});
      await setPhase(g.folder);
      await within(page.evaluate(name => window.warp.switch_game(name), g.folder), 120000).catch(e => problems.push('switch_game: ' + e.message));
      // The curtain's dots keep moving while the game compiles (the
      // compositor animates them): pictures of them a quarter second apart.
      const motion = [];
      for (let i = 0; i < 40 && motion.length < 6; i++) {
        // Only once it covers the room: a picture taken holds up the page's frames.
        const up = await page.evaluate(() => { const c = document.getElementById('warp-curtain'); return !!c && !c.hidden && +getComputedStyle(c).opacity > 0.99; }).catch(() => false);
        if (!up) { if (motion.length) break; await page.waitForTimeout(100); continue; }
        const t = Date.now();
        const png = await page.screenshot({ timeout: 30000 }).catch(() => null);
        motion.push({ ms: Date.now() - t, png });
        await page.waitForTimeout(250);
      }
      if (motion.length) {
        const changed = motion.slice(1).filter((m, i) => m.png && motion[i].png && !m.png.equals(motion[i].png)).length;
        console.log(`${g.folder}: curtain pictures ${motion.length}, ${changed} of ${motion.length - 1} differ from the one before, each taken in ${motion.map(m => m.ms).join(', ')} ms`);
        if (shots) motion.forEach((m, i) => { if (m.png) { fs.mkdirSync(shots, { recursive: true }); fs.writeFileSync(path.join(shots, `${g.folder}-curtain-${i}.png`), m.png); } });
      }
      let r = await ready(from, gameTimeout, t => t !== roomTitle);
      const [gap, hid, gaps] = await page.evaluate(() => [Math.round(window.__warpGap), Math.round(window.__warpCovered), (window.__warpGaps || []).join(' ')]).catch(() => [-1, -1, '']);
      console.log(`${g.folder}: longest pause between the room's frames while it loaded: ${gap} ms` + (hid > 0 ? ` (behind the curtain ${hid} ms)` : '') + (gaps ? `; pauses over 100 ms (ms after Play + length): ${gaps}` : ''));
      if (!r.error) {
        await settle(5000);
        const n = await look(g.folder).catch(() => -1);
        if (problems.length) r = { error: problems.join('\n') };
        else if (n >= 0 && n < 8) r = { error: `the picture is nearly one colour (${n} colours)` };
        // The GPU confirmed the first frame; SwiftShader can take minutes per
        // frame of a forest game, too slow to capture one more.
        else r.detail = `${r.title}: first frame after ${r.ms} ms, ` + (n < 0 ? 'picture not checked (software GPU too slow)' : `${n} colours`);
      }
      if (!r.error) {
        const slow = hardware && overLimit(g.folder, measure(g.folder, log.slice(from)));
        const full = slow ? { error: slow } : await toFull(g.folder, from);
        if (full.error) r = { error: full.error };
        else if (full.detail) r.detail += `, ${full.detail}`;
      }
      const ok = record(g.folder, r, started);
      if (!ok) { if (await fresh()) continue; break; }
      await setPhase('back-from-' + g.folder);
      if (!await backToRoom('back-from-' + g.folder, true)) { if (await fresh()) continue; break; }
      // Resume from the room (Y at the TV, its card on the shelf): the paused
      // game comes back where it was, at once, without loading again. Joep,
      // 4 December 2026: resume left the Mancave in the room and no test
      // went game -> room -> resume.
      started = Date.now();
      await setPhase('resume-' + g.folder);
      const resumeFrom = log.length;
      await within(page.evaluate(name => window.warp.switch_game(name), g.folder), 30000).catch(e => problems.push('resume: ' + e.message));
      // 20 s, but on the software GPU no shorter than two of the game's first
      // frames (at most 15 minutes): SwiftShader may still be drawing the
      // frame from before the room, and then draws the one that shows the game
      // (Collateral Damage at 45 s a frame on a slow CI machine, December
      // 2026). A real GPU (gpu-checks.yml) keeps 20 s.
      const resumeMs = hardware ? 20000 : Math.max(20000, Math.min(900000, 2 * (r.ms || 0)));
      let back = { error: `${r.title} did not come back within ${Math.round(resumeMs / 1000)} s (title "${roomTitle}" stayed)` };
      for (const end = Date.now() + resumeMs; Date.now() < end && !problems.length;) {
        const [title, playing] = await page.evaluate(() => [[...document.querySelectorAll("canvas[alt]")].map(c => c.getAttribute("alt")).join("|"), document.documentElement.getAttribute("data-playing")]).catch(() => ['', null]);
        if (title.split("|").includes(r.title) && playing) { back = { detail: `${r.title} back after ${Date.now() - started} ms (${playing})` }; break; }
        await page.waitForTimeout(100);
      }
      // A resumed game is the one paused, not a new load. Not the "first
      // frame completed" line: the page logs that after every switch, a
      // resume too (Firefox's run caught it in time and failed Stack
      // Together, 6 December 2026). A load logs "ready N ms after Play".
      if (!back.error && log.slice(resumeFrom).some(l => /ms after Play|scripts loaded and init ran/.test(l))) back = { error: `${r.title} loaded again instead of resuming` };
      if (problems.length) back = { error: problems.join('\n') };
      if (!record(`resume-${g.folder}`, back, started)) { if (await fresh()) continue; break; }
      if (shots) await look(`resume-${g.folder}`).catch(() => {});
      await setPhase('back-again-from-' + g.folder);
      if (!await backToRoom('back-again-from-' + g.folder, false)) { if (await fresh()) continue; break; }
    }
  }
  // A page that stopped answering (a game still drawing on the software
  // GPU) held this for 14 minutes after the last check (December 2026).
  const all = await within(page.evaluate(() => window.__warpAllGaps || []), 30000).catch(() => []);
  if (all.length) console.log('pauses over 250 ms (s since start, ending): ' + all.map(([end, ms, c]) => `${((end - t0) / 1000).toFixed(1)}:${ms}${c ? 'c' : ''}`).join(' '));
  for (const g of games) if (g.folder !== 'next' && !results.some(r => r.name === g.folder)) results.push({ name: g.folder, ok: false, detail: 'not reached' });
  await takeLog();
  if (engineLog) { fs.writeFileSync(engineLog, engineLines.join('\n') + '\n'); console.log(`${engineLines.length} engine pipeline log lines, in ${engineLog}`); }
  if (pipeFile) { fs.writeFileSync(pipeFile, pipes.map(p => JSON.stringify(p)).join('\n') + '\n'); console.log(`${pipes.length} pipelines asked for, in ${pipeFile}`); }
  if (shaderDir) {
    fs.mkdirSync(shaderDir, { recursive: true });
    let i = 0;
    for (const [code, label] of shaders) {
      const name = String(i++).padStart(3, '0') + '-' + (label || 'unnamed').replace(/[^A-Za-z0-9_.-]+/g, '_').slice(0, 60);
      fs.writeFileSync(path.join(shaderDir, name + '.wgsl'), code);
    }
    console.log(`${shaders.size} WGSL modules in ${shaderDir}`);
  }
  if (report) fs.writeFileSync(report, JSON.stringify({ url, results, log: log.slice(-400) }, null, 1));
  await within(browser.close(), 60000).catch(() => {});
  server.close();
  process.exit(results.every(r => r.ok) ? 0 : 1);
})().catch(e => { console.error(e); process.exit(2); });
