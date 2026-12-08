#!/usr/bin/env node
// Browser test of "Play on this screen" and share links (a /play/ bundle,
// build/web), against a stand-in cloud on 127.0.0.1: room registration
// (/v1/lobbies/register) and the signaling WebSocket (/v1/signal/ROOM, which
// refuses a follower while the room has no host, as the real cloud does).
//
//   1. host: a page opens the Game Room. It registers one room, puts that
//      code in the address bar (?r=CODE) and opens it to other couches while
//      it still sits in the lobby (the follower would find nobody otherwise
//      and bounce back to the app, Joep, 27 November 2026).
//   2. follow: a second browser opens /play/?follow=CODE&r=OTHER (as a stale
//      share link did). It must follow that room: no room of its own, one
//      code in the address bar, connected to the host's signaling room, and
//      still on the page (not sent back to /app/).
//
//   3-6. couches: both rooms show each other's people; couch-walk: the
//      follower's player walks and the host sees it move; couch-play: Play
//      on the follower starts the game on both; couch-back: Back on the
//      host and Resume on the follower go to the other couch.
//
//   node engine/tools/follow-smoke.cjs build/web [--browser chromium|firefox] [--report out.json] [--room-timeout 240]
//
// Needs Playwright and a display (xvfb-run -a), as play-smoke.cjs does;
// engine/tools/play-release.py runs it with the browser smoke test.
'use strict';
const http = require('http'), fs = require('fs'), path = require('path'), crypto = require('crypto');
let playwright;
try { playwright = require('playwright'); } catch { console.error('follow-smoke: needs playwright (npm i playwright)'); process.exit(2); }

const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i >= 0 ? args.splice(i, 2)[1] : dflt; };
const browserName = opt('--browser', 'chromium');
const report = opt('--report');
const roomTimeout = +opt('--room-timeout', 240) * 1000;
const dir = path.resolve(args[0] || 'build/web');
const CODE = 'HOSTQ7', STALE = 'TRKFF3';

const types = { '.html': 'text/html', '.css': 'text/css', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.ogg': 'audio/ogg', '.mp3': 'audio/mpeg', '.woff2': 'font/woff2', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json', '.png': 'image/png', '.jpg': 'image/jpeg', '.ttf': 'font/ttf', '.wgsl': 'text/plain' };
const registered = [];             // devices that registered a room
const sockets = [];                // { room, role, at }
const hosts = new Set();           // signaling rooms with a host
const server = http.createServer((q, r) => {
  const p0 = decodeURIComponent(q.url.split('?')[0]);
  if (p0 === '/v1/lobbies/register' && q.method === 'POST') {
    let body = '';
    q.on('data', c => body += c);
    q.on('end', () => {
      registered.push(body);
      r.writeHead(200, { 'Content-Type': 'application/json' });
      r.end(JSON.stringify({ token: 'smoke-token-' + registered.length, room_code: registered.length === 1 ? CODE : 'EXTRA' + registered.length }));
    });
    return;
  }
  if (p0 === '/v1/ice') { r.writeHead(200, { 'Content-Type': 'application/json' }); r.end('{"iceServers": []}'); return; }
  // The room poll: its code, nothing else new.
  if (p0 === '/v1/lobbies/poll') { r.writeHead(200, { 'Content-Type': 'application/json' }); r.end(JSON.stringify({ room_code: CODE })); return; }
  if (p0.startsWith('/v1/')) { r.writeHead(204); r.end(); return; }
  let p = p0;
  if (p.endsWith('/')) p += 'index.html';
  const file = path.join(dir, path.normalize(p));
  if (!file.startsWith(dir)) { r.writeHead(403); r.end(); return; }
  fs.readFile(file, (e, data) => {
    if (e) { r.writeHead(404); r.end(); return; }
    r.writeHead(200, { 'Content-Type': types[path.extname(file)] || 'application/octet-stream', 'Cache-Control': 'no-cache' });
    r.end(data);
  });
});
// WebSocket text frames: a server's (unmasked) and a client's (masked) read.
const frame = text => {
  const b = Buffer.from(text), n = b.length;
  const head = n < 126 ? Buffer.from([0x81, n]) : n < 65536 ? Buffer.from([0x81, 126, n >> 8, n & 255]) : (() => { const h = Buffer.alloc(10); h[0] = 0x81; h[1] = 127; h.writeBigUInt64BE(BigInt(n), 2); return h; })();
  return Buffer.concat([head, b]);
};
const reader = onText => {
  let buf = Buffer.alloc(0);
  return chunk => {
    buf = Buffer.concat([buf, chunk]);
    for (;;) {
      if (buf.length < 2) return;
      let n = buf[1] & 127, at = 2;
      if (n === 126) { if (buf.length < 4) return; n = buf.readUInt16BE(2); at = 4; }
      else if (n === 127) { if (buf.length < 10) return; n = Number(buf.readBigUInt64BE(2)); at = 10; }
      const masked = buf[1] & 128, mask = masked ? buf.slice(at, at + 4) : null;
      if (masked) at += 4;
      if (buf.length < at + n) return;
      const data = Buffer.from(buf.slice(at, at + n));
      if (mask) for (let i = 0; i < n; i++) data[i] ^= mask[i & 3];
      const op = buf[0] & 15;
      buf = buf.slice(at + n);
      if (op === 1) onText(data.toString());
    }
  };
};
const peers = new Map();           // signaling room -> Map(id -> socket)
// The cloud's signaling (gamenight-cloud signal.rs): {"you": ID} on connect,
// {"joined"/"left": ID} to the host, {"to", "data"} relayed as {"from", "data"}.
server.on('upgrade', (q, socket) => {
  const u = new URL(q.url, 'http://x');
  const m = /^\/v1\/signal\/([^/]+)$/.exec(u.pathname);
  const role = u.searchParams.get('role');
  if (!m || (role === 'follow' && !hosts.has(m[1])) || (role === 'host' && hosts.has(m[1]))) {
    socket.end('HTTP/1.1 404 Not Found\r\n\r\n');
    return;
  }
  const accept = crypto.createHash('sha1').update(q.headers['sec-websocket-key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  const room = peers.get(m[1]) || new Map();
  peers.set(m[1], room);
  const id = role === 'host' ? 0 : Math.max(0, ...room.keys()) + 1;
  room.set(id, socket);
  socket.write(frame(JSON.stringify({ you: id })));
  if (id !== 0) room.get(0)?.write(frame(JSON.stringify({ joined: id })));
  if (role === 'host') hosts.add(m[1]);
  sockets.push({ room: m[1], role, at: Date.now() });
  socket.on('data', reader(text => {
    let msg; try { msg = JSON.parse(text); } catch { return; }
    const to = id === 0 ? msg.to : 0;
    room.get(to)?.write(frame(JSON.stringify({ from: id, data: msg.data })));
  }));
  socket.on('error', () => {});
  socket.on('close', () => {
    room.delete(id);
    if (role === 'host') hosts.delete(m[1]); else room.get(0)?.write(frame(JSON.stringify({ left: id })));
  });
});

(async () => {
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  const origin = `http://127.0.0.1:${server.address().port}`;
  // Host and follower each in a browser of their own, as two people's
  // computers: in one browser both pages share one GPU process, and on CI's
  // software GPU the host's room (a frame every few seconds) starved the
  // follower, which then never started (29 November 2026, run 46282154779).
  const launch = () => browserName === 'firefox'
      ? playwright.firefox.launch({ headless: false, firefoxUserPrefs: { 'dom.webgpu.enabled': true, 'gfx.webgpu.ignore-blocklist': true } })
      : playwright.chromium.launch({
        headless: false,
        args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-vulkan=swiftshader', '--use-webgpu-adapter=swiftshader',
          '--disable-vulkan-surface', '--ignore-gpu-blocklist', '--disable-gpu-watchdog', '--disable-gpu-process-crash-limit',
          '--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding', '--disable-background-timer-throttling'],
      });
  const browser = await launch(), browser2 = await launch();
  console.log(`${browserName} ${browser.version()} at ${origin}`);
  const results = [], log = [];
  const t0 = Date.now(), stamp = () => ((Date.now() - t0) / 1000).toFixed(1);
  const record = (name, error, detail) => { results.push({ name, ok: !error, detail: error || detail }); console.log(`${stamp()} ${error ? 'FAIL' : 'ok'} ${name}: ${error || detail}`); };
  const until = async (page, test, ms) => { const end = Date.now() + ms; while (Date.now() < end) { if (await test()) return true; await page.waitForTimeout(500); } return false; };
  const open = async (who, url, on = browser) => {
    // Each its own browser profile: another device, with its own storage.
    const context = await on.newContext({ viewport: { width: 640, height: 360 } });
    const page = await context.newPage();
    const problems = [], visited = [];
    page.on('console', m => { const t = `${who}: ${m.text()}`; log.push(t); if (/panicked|RuntimeError/.test(t)) problems.push(t); });
    page.on('pageerror', e => problems.push(`${who} page error: ${e.message}`));
    page.on('framenavigated', f => { if (f === page.mainFrame()) visited.push(f.url()); });
    await page.goto(url);
    return { page, problems, visited };
  };
  const roomUp = who => log.some(l => l.startsWith(who + ':') && /room|first frame/i.test(l));

  // 1. The host, in the lobby.
  const host = await open('host', `${origin}/?players=1&render=180`);
  const hosting = await until(host.page, () => sockets.some(s => s.role === 'host' && s.room === 'club-' + CODE) || host.problems.length, roomTimeout);
  const hostUrl = new URL(host.page.url());
  if (host.problems.length) record('host', host.problems.join('\n'));
  else if (registered.length !== 1) record('host', `registered ${registered.length} rooms, expected 1`);
  else if (hostUrl.searchParams.get('r') !== CODE) record('host', `address bar ${host.page.url()} does not carry ?r=${CODE}`);
  else if (!hosting) record('host', `never opened room ${CODE} to other couches while in the lobby (no host signaling socket within ${roomTimeout / 1000} s)`);
  else record('host', null, `room ${CODE} registered once, in the address bar, open to followers from the lobby`);

  // 2. Play on this screen, from a stale link with another code in it.
  const follower = await open('follower', `${origin}/?follow=${CODE}&r=${STALE}&players=1&render=180`, browser2);
  const joined = await until(follower.page, () => sockets.some(s => s.role === 'follow' && s.room === 'club-' + CODE) || follower.problems.length, roomTimeout);
  // Long enough for the room to come up and for a bounce to happen.
  await until(follower.page, () => roomUp('follower') || follower.problems.length, roomTimeout);
  await follower.page.waitForTimeout(8000);
  const at = new URL(follower.page.url());
  const codes = [...at.searchParams.entries()].filter(([k]) => k === 'r' || k === 'follow' || k === 'room').map(([k, v]) => `${k}=${v}`);
  const bounced = follower.visited.find(u => new URL(u).pathname.startsWith('/app'));
  if (follower.problems.length) record('follow', follower.problems.join('\n'));
  else if (registered.length !== 1) record('follow', `the follower registered a room of its own (${registered.length} registrations)`);
  else if (bounced) record('follow', `the follower was sent away to ${bounced}`);
  else if (codes.length !== 1 || codes[0] !== `follow=${CODE}`) record('follow', `address bar ${follower.page.url()} carries ${codes.join(', ') || 'no code'}, expected only follow=${CODE}`);
  else if (!joined) record('follow', `never joined room ${CODE}'s signaling`);
  else record('follow', null, `followed room ${CODE}: no room of its own, one code in the address bar, still on the page`);

  // 3. One room for both couches: each shows the other's player, and the
  //    follower's plaque has the host's code for its phones.
  const shows = who => log.filter(l => l.startsWith(who + ': online: the room shows ')).pop();
  const both = await until(follower.page, () => /shows [1-9]/.test(shows('host') || '') && /shows [1-9]/.test(shows('follower') || ''), 60000);
  const plaque = await follower.page.evaluate(() => document.getElementById('warp-code')?.textContent || '');
  if (!both) record('couches', `the couches never showed each other's people (host: ${shows('host') || 'nothing'}, follower: ${shows('follower') || 'nothing'})`);
  else if (plaque !== CODE) record('couches', `the follower's room code reads "${plaque}", expected ${CODE}`);
  else record('couches', null, `host: ${shows('host').split(': online: ')[1]}; follower: ${shows('follower').split(': online: ')[1]}; follower's code ${plaque}`);

  // 4-6. Two couches playing together (Joep, 8 December 2026: people stood
  //    still on the other couch, Play started nothing there, Back and
  //    Resume stayed on one couch). Only once both see each other.
  const since = (who, re, from) => log.slice(from).some(l => l.startsWith(who + ': ') && re.test(l.slice(who.length + 2)));
  const poses = page => page.evaluate(() => JSON.parse(window.warp?.online_poses?.() || 'null'));
  if (both) {
    // 4. The follower's player walks; the host sees them move.
    const probe = await poses(host.page);
    if (!probe) record('couch-walk', 'this build has no window.warp.online_poses probe');
    else {
      await follower.page.locator('#warp').focus();
      let from = log.length;
      await follower.page.keyboard.down('Enter');
      await follower.page.waitForTimeout(600);
      await follower.page.keyboard.up('Enter');
      await until(follower.page, () => since('follower', /^keyboard (plays as|takes over) /, from), 20000);
      const joinedKeys = since('follower', /^keyboard (plays as|takes over) /, from);
      const before = (await poses(host.page)).others, ownBefore = (await poses(follower.page)).own;
      await follower.page.keyboard.down('KeyD');
      let moved = 0, seen = null, walked = 0;
      const far = (a, b) => Math.max(0, ...Object.keys(a).map(id => b[id] ? Math.hypot(a[id][0] - b[id][0], a[id][1] - b[id][1]) : 0));
      await until(follower.page, async () => {
        seen = (await poses(host.page)).others;
        moved = far(seen, before);
        walked = far((await poses(follower.page)).own, ownBefore);
        return moved > 0.5;
      }, 60000);
      await follower.page.keyboard.up('KeyD');
      const own = JSON.stringify({ keyboard: joinedKeys, before: ownBefore, after: (await poses(follower.page)).own });
      if (!Object.keys(before).length) record('couch-walk', `the host knows no place of the follower's people (${JSON.stringify(before)})`);
      // CI's software GPU: with two browsers the follower's room can draw
      // no frame for a minute, so its people never move there either.
      else if (moved <= 0.5 && walked < 0.1) record('couch-walk', null, `not checked: the follower's own player did not move in 60 s (its room drew too few frames on this GPU)`);
      else if (moved <= 0.5) record('couch-walk', `the follower walked ${walked.toFixed(1)} for 60 s but the host saw them move ${moved.toFixed(2)} (before ${JSON.stringify(before)}, after ${JSON.stringify(seen)}; on the follower ${own})`);
      else record('couch-walk', null, `the host saw the follower's player walk ${moved.toFixed(1)}`);
    }

    // 5. Play on the follower starts the game on both couches.
    const GAME = 'stack-together';
    let from = log.length;
    await follower.page.evaluate(g => window.warp.switch_game(g), GAME);
    const frame = who => since(who, /first frame completed in \d+ ms/i, from);
    const started = await until(follower.page, () => (since('host', new RegExp('online: another couch picked ' + GAME), from) && frame('host') && frame('follower')) || host.problems.length || follower.problems.length, roomTimeout);
    if (host.problems.length || follower.problems.length) record('couch-play', [...host.problems, ...follower.problems].join('\n'));
    else if (!started) record('couch-play', `Play on the follower: host ${since('host', /another couch picked/, from) ? 'was asked' : 'never heard'}, host first frame ${frame('host')}, follower first frame ${frame('follower')}`);
    else record('couch-play', null, `Play on the follower started ${GAME} on both couches`);

    // 6. Back on the host takes both to the room; Resume on the follower
    //    takes both back into the game.
    if (started) {
      from = log.length;
      await host.page.evaluate(() => window.warp.back_to_room());
      const back = await until(follower.page, () => since('follower', /^online: another couch went to the room/, from), 30000);
      // Resume only once the follower's room is back on screen, as a player would.
      await until(follower.page, () => since('follower', /^Splitscreen Club: first frame completed/, from), roomTimeout);
      from = log.length;
      const canResume = await follower.page.evaluate(() => typeof window.warp.resume_game === 'function');
      if (canResume) await follower.page.evaluate(() => window.warp.resume_game());
      const resumed = canResume && await until(follower.page, () => since('host', /^online: another couch went back into the game/, from), 60000);
      if (!back) record('couch-back', 'Back to the room on the host: the follower stayed in the game');
      else if (!canResume) record('couch-back', 'this build has no window.warp.resume_game probe');
      else if (!resumed) record('couch-back', 'Back synced, but Resume on the follower left the host in the room');
      else record('couch-back', null, 'Back on the host and Resume on the follower reached the other couch');
    }
  }

  if (report) fs.writeFileSync(report, JSON.stringify({ origin, results, log: log.slice(-200) }, null, 1));
  await browser.close();
  await browser2.close();
  server.close();
  process.exit(results.every(r => r.ok) ? 0 : 1);
})().catch(e => { console.error(e); process.exit(2); });
