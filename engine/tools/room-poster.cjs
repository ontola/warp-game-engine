#!/usr/bin/env node
// The Game Room's poster: a picture of the empty room, shown behind the
// browser host's loading card from the page's first paint until the live
// room draws (Joep, 28 November 2026: the room's first paint comes first).
// Renders a /play/ bundle (build/web) in Chromium on SwiftShader, waits for
// the room's first frame and its texture layers, hides the page's cards and
// saves the canvas as a JPEG.
//
//   xvfb-run -a node engine/tools/room-poster.cjs build/web lobbies/game-room/examples/browser/room-poster.jpg
//
// SwiftShader is a conformant renderer, so the picture is the room as a GPU
// draws it (not a measure of speed or of quality settings). Run it again
// when the room's look changes; build-web.py copies the JPEG into the bundle.
'use strict';
const http = require('http'), fs = require('fs'), path = require('path');
const playwright = require('playwright');

const [dirArg, outArg] = process.argv.slice(2);
const dir = path.resolve(dirArg || 'build/web');
const out = path.resolve(outArg || 'lobbies/game-room/examples/browser/room-poster.jpg');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json', '.png': 'image/png', '.jpg': 'image/jpeg', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.woff2': 'font/woff2', '.ttf': 'font/ttf', '.css': 'text/css' };
const server = http.createServer((q, r) => {
  let p = decodeURIComponent(q.url.split('?')[0]);
  if (p.endsWith('/')) p += 'index.html';
  const file = path.join(dir, path.normalize(p));
  if (!file.startsWith(dir)) { r.writeHead(403); r.end(); return; }
  fs.readFile(file, (e, data) => {
    if (e) { r.writeHead(404); r.end(); return; }
    r.writeHead(200, { 'Content-Type': types[path.extname(file)] || 'application/octet-stream' });
    r.end(data);
  });
});

(async () => {
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  const [w, h] = [1600, 900];
  // No poster on the page that makes the poster; the 3D view at the page's height.
  const url = `http://127.0.0.1:${server.address().port}/?cloud=off&poster=off&render=${h}&warm=off`;
  const browser = await playwright.chromium.launch({
    headless: false,
    args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=swiftshader', '--use-webgpu-adapter=swiftshader',
      '--disable-vulkan-surface', '--ignore-gpu-blocklist', '--disable-gpu-watchdog', '--disable-gpu-process-crash-limit'],
  });
  const page = await browser.newPage({ viewport: { width: w, height: h }, deviceScaleFactor: 1 });
  const t0 = Date.now();
  let shown = false, layersLeft = null, lastLayer = Date.now();
  page.on('console', m => {
    const text = m.text();
    if (/first frame completed/.test(text) && !shown) { shown = true; console.log(`${((Date.now() - t0) / 1000).toFixed(1)} s: ${text}`); }
    const left = /\((\d+) left\)/.exec(text);
    if (left) { layersLeft = +left[1]; lastLayer = Date.now(); }
    if (/panicked|GPU error|device lost/i.test(text)) console.log('page: ' + text.slice(0, 300));
  });
  await page.goto(url);
  const end = Date.now() + 15 * 60 * 1000;
  // The room on screen, its textures streamed in (or quiet for 20 s), then a few more frames.
  while (Date.now() < end && !(shown && (layersLeft === 0 || Date.now() - lastLayer > 20000))) await page.waitForTimeout(1000);
  if (!shown) { console.error('room-poster: the room never drew'); process.exit(1); }
  await page.waitForTimeout(8000);
  await page.addStyleTag({ content: 'body > *:not(canvas){display:none !important}' });
  await page.waitForTimeout(1500);
  await page.screenshot({ path: out, type: 'jpeg', quality: 78, timeout: 600000 });
  console.log(`room-poster: ${out} (${(fs.statSync(out).size / 1024).toFixed(0)} KB) after ${((Date.now() - t0) / 1000).toFixed(0)} s`);
  await browser.close();
  server.close();
})().catch(e => { console.error(e); process.exit(1); });
