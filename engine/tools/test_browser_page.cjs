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

test('browser page scripts: no errors, freezes report silently', { timeout: 120000 }, async t => {
  let chromium;
  try { ({ chromium } = require('playwright')); } catch (e) { return t.skip('playwright not installed'); }
  const browser = await chromium.launch();
  const problems = [], envelopes = [];
  try {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 } });
    // Routes registered later are tried first. Everything on this origin from the source folder; other hosts refused.
    await ctx.route('**/*', async r => {
      const url = new URL(r.request().url());
      if (url.origin !== ORIGIN) return r.fulfill({ status: 503, body: '' });
      const path = url.pathname.replace(/^\/+/, '') || 'index.html';
      if (path === 'index.html') return r.fulfill({ status: 200, contentType: 'text/html', body: page() });
      const file = join(DIR, path);
      if (!file.startsWith(DIR) || !existsSync(file)) return r.fulfill({ status: 404, body: '' });
      return r.fulfill({ status: 200, contentType: TYPES[extname(file)] || 'application/octet-stream', body: readFileSync(file) });
    });
    // Sentry: the envelopes, answered here (nothing leaves the machine).
    await ctx.route(/sentry\.io|\/v1\/telemetry\//, async r => {
      const lines = (r.request().postData() || '').split('\n');
      envelopes.push({ type: JSON.parse(lines[1]).type, item: JSON.parse(lines[2]) });
      await r.fulfill({ status: 200, body: '{}' });
    });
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
    assert.deepEqual(envelopes.map(e => e.type), ['event', 'event', 'feedback']);
    assert.equal(envelopes[2].item.contexts.feedback.associated_event_id, envelopes[1].item.event_id);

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
