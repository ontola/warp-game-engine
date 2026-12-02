// The browser host page's own scripts (error-report.js, freeze-watch.js,
// web-catalog.js, gamedev.js, voice.js, strangers.js, qrcode.js) in a real
// headless Chromium, without the engine: index.html with its module script
// swapped for a stand-in that hides the loading screen and draws a 2D canvas.
// Fails on any page error, console error or worker error, and drives the
// freeze watch (a short freeze, a long one, Report, Back + Y).
//
// Run before pushing a change to lobbies/game-room/examples/browser/*.js or
// index.html (a worker heartbeat that threw broke every Play release check,
// 30 November 2026):
//   node --test engine/tools/test_browser_page.cjs
// Needs Playwright with Chromium (as play-smoke.cjs). No wasm build needed.
const assert = require('node:assert/strict');
const { readFileSync, existsSync } = require('node:fs');
const { join, extname } = require('node:path');
const { test } = require('node:test');

const DIR = join(__dirname, '../../lobbies/game-room/examples/browser');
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

test('browser page scripts: no errors, freeze cards and reports work', { timeout: 120000 }, async t => {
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

    const on = () => p.evaluate(() => document.getElementById('freeze-sorry').classList.contains('on'));
    assert.equal(await on(), false, 'no sorry card without a freeze');

    // A short freeze: the card, nothing reported.
    await p.evaluate(() => freezeFor(2500));
    await p.waitForTimeout(500);
    assert.equal(await on(), true, 'sorry card after a 2.5 s freeze');
    assert.equal(envelopes.length, 0, 'a 2.5 s freeze is not reported by itself');
    // Back + Y (cloud.rs report_bug) reports it, with the player's word.
    await p.evaluate(() => window.splitscreenReport('bug-report', 'room'));
    await p.waitForTimeout(500);
    assert.deepEqual(envelopes.map(e => e.type), ['event', 'feedback']);
    assert.match(envelopes[1].item.contexts.feedback.message, /Back \+ Y/);

    // A long freeze: reported by itself; Report adds feedback on that event.
    envelopes.length = 0;
    await p.evaluate(() => freezeFor(5500));
    await p.waitForTimeout(500);
    assert.equal(await on(), true);
    assert.equal(envelopes.length, 1, 'a 5.5 s freeze is reported by itself');
    assert.equal(envelopes[0].item.tags.kind, 'freeze');
    assert.equal(envelopes[0].item.tags.phase, 'game');
    await p.click('#freeze-sorry [data-report]');
    await p.waitForTimeout(500);
    assert.equal(envelopes[1]?.type, 'feedback');
    assert.equal(envelopes[1].item.contexts.feedback.associated_event_id, envelopes[0].item.event_id);

    // A freeze under the small loading card (a game loading, Spellstorm
    // between levels): reported, but no Sorry card under 15 s.
    await p.evaluate(() => { document.getElementById('freeze-sorry').classList.remove('on'); const box = document.getElementById('warp-progress'); box.hidden = false; });
    await p.waitForTimeout(500);
    envelopes.length = 0;
    await p.evaluate(() => freezeFor(5500));
    await p.waitForTimeout(500);
    assert.equal(await on(), false, 'no sorry card for a loading freeze under 15 s');
    assert.equal(envelopes.length, 1, 'a 5.5 s loading freeze is still reported');
    assert.equal(envelopes[0].item.tags.phase, 'loading');
    // Its Hang on card waits 10 s there.
    assert.equal(await p.evaluate(() => document.getElementById('freeze-hang').getAnimations()[0].effect.getTiming().delay), 10000);
    await p.waitForTimeout(1500);
  } finally {
    await browser.close();
  }
  assert.deepEqual(problems, [], 'the page and its workers raise no errors');
});
