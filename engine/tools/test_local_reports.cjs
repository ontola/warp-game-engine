// node --test engine/tools/test_local_reports.cjs
// Exercise the browser side of cloud.rs's F4 handoff, without wasm or a server.
const assert = require('node:assert/strict');
const { join } = require('node:path');
const { test } = require('node:test');

const DIR = join(__dirname, '../../lobbies/game-room/host/web');
const LOCAL = 'http://localhost', ONLINE = 'https://page.test';

test('local F4 reports survive navigation, exclude room images and stay on this origin', { timeout: 30000 }, async t => {
  let chromium;
  try { ({ chromium } = require('playwright')); } catch { return t.skip('playwright not installed'); }
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const ctx = await browser.newContext({ serviceWorkers: 'block' });
  const problems = [];
  await ctx.route('**/*', route => {
    const req = route.request(), { origin, pathname } = new URL(req.url());
    if (req.method() === 'GET' && [LOCAL, ONLINE].includes(origin)) {
      if (pathname === '/plain' || pathname === '/marked') {
        const marker = pathname === '/marked' ? 'data-local-playtest' : '';
        return route.fulfill({ contentType: 'text/html', body:
          `<!doctype html><html ${marker} data-version="fixture"><script src="/local-reports.js"></script>` });
      }
      if (/^\/(local-reports\.js|reports\.(html|js|css))$/.test(pathname))
        return route.fulfill({ path: join(DIR, pathname.slice(1)) });
      if (pathname.startsWith('/fonts/') || ['/favicon.ico', '/splitscreen-club-icon.png'].includes(pathname))
        return route.fulfill({ status: 404, body: '' });
    }
    problems.push(req.method() + ' ' + origin + pathname);
    return route.abort();
  });
  const page = await ctx.newPage();
  page.on('pageerror', e => problems.push(e.message));
  for (const url of [ONLINE + '/marked', LOCAL + '/plain']) {
    await page.goto(url);
    assert.equal(await page.evaluate(() => typeof window.warpSaveLocalReport), 'undefined');
    assert.equal(page.url(), url);
  }
  await page.goto(LOCAL + '/marked?game=spellstorm');
  assert.equal(page.url(), LOCAL + '/marked?game=spellstorm&cloud=off');
  await page.goto(LOCAL + '/marked?cloud=on');
  assert.equal(page.url(), LOCAL + '/marked?cloud=on');
  await page.goto(LOCAL + '/marked?cloud=off&room=PRIVATE');
  await page.evaluate(async () => {
    const save = window.warpSaveLocalReport;
    for (let i = 0; i < 19; i++) await save({ game: 'earlier' });
    const screenshot = document.createElement('canvas').toDataURL('image/jpeg');
    await save({ game: 'room', title: 'PRIVATE', screenshot });
    await save({ game: 'spellstorm', title: 'Spellstorm', players: 2, profile: 'medium', screenshot,
      url: location.href, token: 'PRIVATE', names: ['PRIVATE'], diagnostics: { log: 'PRIVATE', quality_slider: 'auto:85' } });
  });

  await page.goto(LOCAL + '/reports.html');
  assert.equal(page.url(), LOCAL + '/reports.html');
  await page.locator('#reports article').first().waitFor({ timeout: 5000 });
  const rows = await page.evaluate(async () => {
    const reports = await window.warpReadLocalReports();
    return reports.map(r => ({ ...r, screenshot: r.screenshot?.type ?? null }));
  });
  assert.equal(rows.length, 20);
  assert.equal(rows.at(-1).id, 2);
  assert.doesNotMatch(JSON.stringify(rows), /PRIVATE/);
  assert.equal(rows[0].screenshot, 'image/jpeg');
  assert.equal(rows[0].diagnostics.quality_slider, 'auto:85');
  assert.equal(rows[1].game, 'room');
  assert.equal(rows[1].screenshot, null);
  await page.selectOption('#game', 'spellstorm');
  assert.deepEqual(await page.locator('#reports h2').allTextContents(), ['Spellstorm']);
  await page.locator('#reports img').evaluate(img => img.decode());
  assert.deepEqual(problems, []);
});
