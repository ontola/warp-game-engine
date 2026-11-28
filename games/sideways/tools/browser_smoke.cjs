#!/usr/bin/env node
// Headless Sideways acceptance, with the actual Game Room iframe bridge.
// node games/sideways/tools/browser_smoke.cjs build/sideways-web [--report result.json] [--shots DIR]
// The first argument also accepts an HTTPS URL. Install playwright and its Chromium,
// or use --browser-executable PATH to run an existing Chrome or Edge installation.
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const { chromium } = require('playwright');

const [target, ...args] = process.argv.slice(2);
const report = { target, checks: [] };
function option(name) {
  const i = args.indexOf(name);
  return i < 0 ? undefined : args[i + 1];
}
const reportFile = option('--report');
const shots = option('--shots');
const timeout = 120_000;
const bridge = fs.readFileSync(path.resolve(__dirname, '../../../lobbies/game-room/examples/browser/html-game.js'));

async function serve(directory) {
  const root = path.resolve(directory);
  assert.ok(fs.statSync(path.join(root, 'index.html')).isFile(), 'Sideways package must contain index.html');
  const mime = { '.wasm': 'application/wasm', '.js': 'text/javascript', '.html': 'text/html', '.css': 'text/css',
    '.jpg': 'image/jpeg', '.png': 'image/png', '.webp': 'image/webp', '.ogg': 'audio/ogg', '.wav': 'audio/wav', '.json': 'application/json' };
  const server = http.createServer((request, response) => {
    let resource;
    try { resource = decodeURIComponent(new URL(request.url, 'http://localhost').pathname); }
    catch { response.writeHead(400).end(); return; }
    const file = path.resolve(root, '.' + resource + (resource.endsWith('/') ? 'index.html' : ''));
    if (!file.startsWith(root + path.sep)) { response.writeHead(403).end(); return; }
    fs.readFile(file, (err, bytes) => {
      if (err) { response.writeHead(404).end(); return; }
      response.writeHead(200, { 'Content-Type': mime[path.extname(file)] || 'application/octet-stream' }).end(bytes);
    });
  });
  await new Promise((resolve, reject) => server.once('error', reject).listen(0, '127.0.0.1', resolve));
  return { server, url: 'http://127.0.0.1:' + server.address().port + '/' };
}

const state = frame => frame.evaluate(() => window.sideways.state());
const distance = (a, b) => Math.hypot(a.pos[0] - b.pos[0], a.pos[2] - b.pos[2]);
function racing(frame) {
  return frame.waitForFunction(() => window.sideways?.state()?.phase === 'racing', null, { timeout });
}
async function picture(frame, label) {
  const png = await frame.locator('#course').screenshot({ timeout });
  if (shots) fs.writeFileSync(path.join(shots, label + '.png'), png);
  // Decode the real composited screenshot, then examine the middle of each driver's
  // own viewport. Exclude HUD corners, sky gradients, overlay text and browser chrome.
  const results = await frame.evaluate(async base64 => {
    const image = new Image();
    image.src = 'data:image/png;base64,' + base64;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = image.width; canvas.height = image.height;
    const ctx = canvas.getContext('2d'); ctx.drawImage(image, 0, 0);
    const screen = document.querySelector('#course').getBoundingClientRect();
    return [...document.querySelectorAll('#instruments .driver')].map(driver => {
      const r = driver.getBoundingClientRect();
      const x = Math.round((r.left - screen.left + r.width * 0.15) * canvas.width / screen.width);
      const y = Math.round((r.top - screen.top + r.height * 0.32) * canvas.height / screen.height);
      const w = Math.round(r.width * 0.7 * canvas.width / screen.width);
      const h = Math.round(r.height * 0.43 * canvas.height / screen.height);
      const rgba = ctx.getImageData(x, y, w, h).data;
      const bins = new Set(), luminance = [];
      for (let row = 0; row < h; row += 4) for (let col = 0; col < w; col += 4) {
        const i = 4 * (row * w + col), [red, green, blue] = rgba.subarray(i, i + 3);
        bins.add((red >> 4) << 8 | (green >> 4) << 4 | blue >> 4);
        luminance.push((red * 3 + green * 6 + blue) / 10);
      }
      luminance.sort((a, b) => a - b);
      const span = luminance[Math.floor(0.95 * luminance.length)] - luminance[Math.floor(0.05 * luminance.length)];
      return { colors: bins.size, luminanceSpan: span, width: w, height: h };
    });
  }, png.toString('base64'));
  for (const region of results) {
    assert.ok(region.width > 40 && region.height > 30 && region.colors >= 12 && region.luminanceSpan >= 18,
      label + ' has an empty or nearly flat viewport: ' + JSON.stringify(region));
  }
  return results;
}

async function run() {
  assert.ok(target, 'Provide a built Sideways folder or public URL');
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const local = /^https?:\/\//.test(target) ? undefined : await serve(target);
  let browser, page, step = 'launch';
  const errors = [];
  try {
    const entry = new URL(local?.url || target);
    browser = await chromium.launch({ headless: true, executablePath: option('--browser-executable'),
      args: ['--mute-audio', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
    const context = await browser.newContext({ viewport: { width: 768, height: 432 }, deviceScaleFactor: 1 });
    page = await context.newPage();
    page.on('console', message => {
      if (message.type() === 'error' && message.text().startsWith('Sideways')) errors.push(message.text());
    });
    page.on('pageerror', error => errors.push(error.message));
    page.on('response', r => {
      if (r.status() >= 400 && new URL(r.url()).pathname !== '/favicon.ico') errors.push(r.status() + ' ' + r.url());
    });
    page.on('crash', () => errors.push('browser page crashed'));
    const soloURL = new URL(entry);
    soloURL.searchParams.set('players', '1');
    soloURL.searchParams.delete('autostart');
    step = 'standalone start and countdown';
    await page.goto(soloURL.href, { waitUntil: 'domcontentloaded', timeout });
    await page.locator('#start').click({ timeout });
    await racing(page);
    step = 'standalone keyboard and picture';
    const parked = (await state(page)).cars[0];
    await page.keyboard.down('KeyW');
    try {
      await page.waitForFunction(() => window.sideways.state().cars[0].speed > 9, null, { timeout });
      await page.waitForFunction(pos => { const p = window.sideways.state().cars[0].pos;
        return Math.hypot(p[0] - pos[0], p[2] - pos[2]) > 3; }, parked.pos, { timeout });
    } finally { await page.keyboard.up('KeyW'); }
    const solo = await state(page);
    const soloPicture = await picture(page, 'solo');
    assert.equal(soloPicture.length, 1);
    report.checks.push({ name: 'solo-keyboard', tick: solo.tick, travelled: distance(parked, solo.cars[0]), picture: soloPicture });

    step = 'Game Room handshake and countdown';
    const harness = new URL('/__sideways_smoke__/room.html', entry).href;
    const moduleURL = new URL('/__sideways_smoke__/html-game.js', entry).href;
    await page.route(harness, r => r.fulfill({ contentType: 'text/html', body: '<!doctype html><canvas id="warp" tabindex="0"></canvas>' }));
    await page.route(moduleURL, r => r.fulfill({ contentType: 'text/javascript', body: bridge }));
    await page.goto(harness, { timeout });
    const session = 'sideways-smoke', tokens = ['smoke:west', 'smoke:east'];
    await page.evaluate(async ({ moduleURL, entry, session, tokens }) => {
      window.bridge = await import(moduleURL);
      window.warp = { back_to_room: () => window.bridge.pause() };
      window.received = [];
      window.addEventListener('message', event => {
        if (event.origin === location.origin && event.source === document.querySelector('iframe')?.contentWindow
          && event.data?.channel === 'splitscreen-club-webgame-v1') window.received.push(event.data.payload);
      });
      const seats = tokens.map((controller, seat) => ({ seat, player: 'test-' + seat, controller }));
      const party = { players: seats.map(s => ({ id: s.player })), seats, active_session: { id: session, game: 'sideways' } };
      window.bridge.mount(entry, 'Sideways', JSON.stringify({ party, prepare: {
        type: 'prepare', game: 'sideways', session, players: party.players, seats } }));
    }, { moduleURL, entry: entry.href, session, tokens });
    await page.waitForFunction(id => window.bridge.active(id), session, { timeout });
    const frame = await (await page.locator('iframe').elementHandle()).contentFrame();
    await racing(frame);
    const events = await page.evaluate(() => window.received);
    assert.ok(events.some(m => m.type === 'hello' && m.game === 'sideways' && m.role === 'game'));
    assert.ok(events.some(m => m.type === 'ready' && m.session === session));
    const before = await state(frame);
    assert.equal(before.cars.length, 2);
    for (const seat of [1, 0]) {
      step = 'Game Room control for seat ' + (seat + 1);
      const start = seat === 1 ? before : await state(frame);
      const controls = tokens.map((controller, index) => ({ controller, buttons: index === seat ? 0 : 1,
        axes: [0, 0, 0, 0, 0, index === seat ? 32767 : 0] })).reverse();
      await page.evaluate(({ session, controls }) => window.bridge.input(session, JSON.stringify(controls)), { session, controls });
      await frame.waitForFunction(({ seat, pos }) => { const car = window.sideways.state().cars[seat];
        return car.speed > 9 && Math.hypot(car.pos[0] - pos[0], car.pos[2] - pos[2]) > 3; },
      { seat, pos: start.cars[seat].pos }, { timeout });
      const driven = await state(frame);
      const idleTravel = distance(start.cars[0], driven.cars[0]);
      if (seat === 1) assert.ok(idleTravel < 1.2, 'Giving P2 gas moved stationary P1 by ' + idleTravel + ' m');
      report.checks.push({ name: 'room-controller-' + (seat + 1), tick: driven.tick,
        travelled: distance(start.cars[seat], driven.cars[seat]), ...(seat === 1 ? { otherSeatTravel: idleTravel } : {}) });
    }
    step = 'Game Room picture and pause/resume';
    const splitscreen = await picture(frame, 'splitscreen');
    assert.equal(splitscreen.length, 2);
    await page.evaluate(() => window.bridge.pause());
    await frame.waitForTimeout(150);
    const frozen = (await state(frame)).tick;
    await frame.waitForTimeout(250);
    assert.equal((await state(frame)).tick, frozen, 'race advanced while the room overlay was open');
    await page.evaluate(id => window.bridge.resume(id), session);
    await frame.waitForFunction(tick => window.sideways.state().tick > tick + 4, frozen, { timeout });
    await page.evaluate(id => window.bridge.dispose(id), session);
    assert.equal(await page.locator('iframe').count(), 0);
    report.checks.push({ name: 'room-splitscreen-pause-resume-dispose', frozen, picture: splitscreen });
    assert.deepEqual(errors, [], 'browser errors: ' + errors.join('; '));
  } catch (error) {
    report.failedAt = step;
    report.browserErrors = errors;
    if (page && !page.isClosed()) {
      report.frames = await Promise.all(page.frames().map(f => f.evaluate(() => ({
        url: location.href, status: document.getElementById('status')?.textContent,
        tick: window.sideways?.state()?.tick, phase: window.sideways?.state()?.phase,
        speeds: window.sideways?.state()?.cars.map(car => car.speed)
      })).catch(() => ({ url: f.url() }))));
    }
    throw error;
  } finally { if (browser) await browser.close(); if (local) local.server.close(); }
}
run().catch(error => { report.error = error.stack || String(error); process.exitCode = 1; }).finally(() => {
  const json = JSON.stringify(report, null, 2);
  console.log(json);
  if (reportFile) { fs.mkdirSync(path.dirname(reportFile), { recursive: true }); fs.writeFileSync(reportFile, json + '\n'); }
});
