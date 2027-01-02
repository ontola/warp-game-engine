// The browser host page's own scripts (error-report.js, freeze-watch.js,
// web-catalog.js, gamedev.js, voice.js, strangers.js, qrcode.js) in a real
// headless Chromium, without the engine: index.html with its module script
// swapped for a stand-in that hides the loading screen and draws a 2D canvas.
// Fails on any page error, console error or worker error, and drives the
// freeze watch (recurring freezes, Back + Y and loading).
//
// Run before pushing a change to lobbies/game-room/host/web/*.js or
// index.html (a worker heartbeat that threw broke every Play release check,
// 30 November 2026):
//   node --test engine/tools/test_browser_page.cjs
// Needs Playwright with Chromium (as play-smoke.cjs). No wasm build needed.
const assert = require('node:assert/strict');
const { readFileSync, existsSync } = require('node:fs');
const { join, extname } = require('node:path');
const { test } = require('node:test');

const DIR = join(__dirname, '../../lobbies/game-room/host/web');
const ORIGIN = 'http://page.test';
const TYPES = { '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html', '.jpg': 'image/jpeg', '.png': 'image/png', '.json': 'application/json' };

const STAND_IN = `<script>
// Stand-in for the engine: the room is on screen and a game plays.
document.getElementById('warp-progress').hidden = true;
document.getElementById('warp-progress').classList.add('later');
document.documentElement.setAttribute('data-playing', 'test-game');
const c = document.getElementById('warp'), g = c.getContext('2d');
const draw = t => { g.fillStyle = '#123'; g.fillRect(0, 0, c.width, c.height); requestAnimationFrame(draw); };
requestAnimationFrame(draw);
window.freezeFor = ms => { const u = performance.now() + ms; while (performance.now() < u) {} };
</script>`;

function page() {
  const html = readFileSync(join(DIR, 'index.html'), 'utf8');
  const a = html.indexOf('<script type="module">'), b = html.indexOf('</script>', a) + '</script>'.length;
  assert.ok(a > 0, 'index.html has its module script');
  return html.slice(0, a) + STAND_IN + html.slice(b);
}

// The source folder as a site. Everything on this origin from there; other hosts refused.
async function serve(ctx, index, more = {}) {
  await ctx.route('**/*', async r => {
    const url = new URL(r.request().url());
    if (url.origin !== ORIGIN) return r.fulfill({ status: 503, body: '' });
    const path = url.pathname.replace(/^\/+/, '') || 'index.html';
    if (path === 'index.html') return r.fulfill({ status: 200, contentType: 'text/html', body: index });
    if (path in more) return r.fulfill({ status: 200, contentType: TYPES[extname(path)], body: more[path] });
    const file = join(DIR, path);
    if (!file.startsWith(DIR) || !existsSync(file)) return r.fulfill({ status: 404, body: '' });
    return r.fulfill({ status: 200, contentType: TYPES[extname(file)] || 'application/octet-stream', body: readFileSync(file) });
  });
}
// GlitchTip: the envelopes, answered here (nothing leaves the machine).
async function collect(ctx, envelopes) {
  await ctx.route(/monitor\.ontola\.io|\/v1\/telemetry\//, async r => {
    const lines = (r.request().postData() || '').split('\n');
    envelopes.push({ type: JSON.parse(lines[1]).type, item: JSON.parse(lines[2]) });
    await r.fulfill({ status: 200, body: '{}' });
  });
}
// As in a player's browser: an automated one reports nothing.
const asPlayer = ctx => ctx.addInitScript(() => Object.defineProperty(navigator, 'webdriver', { get: () => false }));

test('browser page scripts: no errors, freezes report silently', { timeout: 120000 }, async t => {
  let chromium;
  try { ({ chromium } = require('playwright')); } catch (e) { return t.skip('playwright not installed'); }
  const browser = await chromium.launch();
  const problems = [], envelopes = [];
  try {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 } });
    // Routes registered later are tried first.
    await serve(ctx, page());
    await collect(ctx, envelopes);
    await asPlayer(ctx);
    const p = await ctx.newPage();
    p.on('pageerror', e => problems.push('page error: ' + e.message));
    // A missing asset (fonts, icons, the catalog) is not this test's business.
    p.on('console', m => { if (m.type() === 'error' && !/Failed to load resource|ERR_|status of (404|503)/.test(m.text())) problems.push('console: ' + m.text()); });
    // Workers' uncaught errors reach the page only as console errors (above)
    // or an error event on the Worker: listen to every Worker the page makes.
    await p.addInitScript(() => {
      const W = window.Worker;
      window.Worker = class extends W { constructor(...a) { super(...a); this.addEventListener('error', e => console.error('worker error: ' + (e.message || 'unknown'))); } };
    });
    await p.goto(ORIGIN + '/index.html?freeze=test&cloud=off');
    await p.waitForTimeout(2500); // a few worker heartbeats

    const noPopup = async () => assert.equal(await p.locator('#freeze-sorry, #freeze-what').count(), 0);
    await noPopup();

    // Two separate interruptions in the same duration bucket each report once.
    for (let i = 1; i <= 2; i++) {
      await p.evaluate(() => freezeFor(2500));
      await p.waitForTimeout(500);
      await noPopup();
      assert.equal(envelopes.length, i);
      assert.equal(envelopes[i - 1].item.tags.kind, 'freeze');
      assert.equal(envelopes[i - 1].item.tags.phase, 'game');
    }
    assert.notEqual(envelopes[0].item.event_id, envelopes[1].item.event_id);
    // Back + Y attaches feedback only to the most recent event.
    await p.evaluate(() => window.splitscreenReport('bug-report', 'room'));
    await p.waitForTimeout(500);
    assert.deepEqual(envelopes.map(e => e.type), ['event', 'event', 'event']);
    assert.equal(envelopes[2].item.extra.associated_event_id, envelopes[1].item.event_id);
    assert.equal(envelopes[2].item.tags.soort, 'feedback');
    assert.match(envelopes[2].item.message, /^Feedback \(browser-host\)$/);
    assert.ok(envelopes[2].item.extra.feedback);

    // Loading a game also reports silently.
    await p.evaluate(() => { document.getElementById('warp-progress').hidden = false; });
    await p.waitForTimeout(500);
    envelopes.length = 0;
    await p.evaluate(() => freezeFor(5500));
    await p.waitForTimeout(500);
    await noPopup();
    assert.equal(envelopes.length, 1);
    assert.equal(envelopes[0].item.tags.phase, 'loading');
    // The ongoing loading indicator waits 10 s there.
    assert.equal(await p.evaluate(() => document.getElementById('freeze-hang').getAnimations()[0].effect.getTiming().delay), 10000);
    await p.waitForTimeout(1500);
  } finally {
    await browser.close();
  }
  assert.deepEqual(problems, [], 'the page and its workers raise no errors');
});

test('an automated browser sends no reports', { timeout: 60000 }, async t => {
  let chromium;
  try { ({ chromium } = require('playwright')); } catch (e) { return t.skip('playwright not installed'); }
  const browser = await chromium.launch(), envelopes = [];
  try {
    const ctx = await browser.newContext();
    await serve(ctx, page());
    await collect(ctx, envelopes);
    const p = await ctx.newPage();
    await p.goto(ORIGIN + '/index.html?cloud=off');
    await p.waitForTimeout(1500);
    assert.equal(await p.evaluate(() => window.splitscreenReport('start-failed', 'a test')), null);
    assert.equal(await p.evaluate(() => window.splitscreenReportTemplate().dsn || null), null);
    await p.evaluate(() => freezeFor(2500));
    await p.waitForTimeout(500);
    assert.deepEqual(envelopes, []);
  } finally { await browser.close(); }
});

test('a browser too old for the engine says so', { timeout: 60000 }, async t => {
  let chromium;
  try { ({ chromium } = require('playwright')); } catch (e) { return t.skip('playwright not installed'); }
  const browser = await chromium.launch();
  const index = readFileSync(join(DIR, 'index.html'), 'utf8');
  // The glue's first line, as wasm-bindgen writes it.
  const glue = { 'pkg/terrain_fly.js': "new WebAssembly.Tag({ parameters: ['externref'] }); export default () => {};" };
  const game = [{ id: 'html-game', folder: 'html-game', title: 'HTML game', web_entry: 'html-game/index.html' }];
  try {
    for (const games of [[], game]) {
      const envelopes = [], problems = [];
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 } });
      await serve(ctx, index, { ...glue, 'games/library.json': JSON.stringify(games) });
      await collect(ctx, envelopes);
      await asPlayer(ctx);
      await ctx.addInitScript(() => { delete WebAssembly.Tag; });
      const p = await ctx.newPage();
      p.on('pageerror', e => problems.push(e.message));
      await p.goto(ORIGIN + '/index.html?cloud=off');
      await p.waitForFunction(() => /too old/.test(document.getElementById('warp-step').textContent));
      if (games.length) await p.locator('#web-game-links a', { hasText: 'HTML game' }).waitFor();
      assert.match(await p.locator('#warp-step').textContent(), /too old.*Update it/);
      assert.equal(await p.locator('#warp-track').isVisible(), false);
      if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}-${games.length}.png` });
      assert.deepEqual(problems, []);
      assert.deepEqual(envelopes, []);
      await ctx.close();
    }
  } finally { await browser.close(); }
});
