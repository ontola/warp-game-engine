#!/usr/bin/env node
// Drive the real Sideways builtin from the Game Room shelf.
// xvfb-run -a node games/sideways/tools/browser_smoke.cjs build/web --report result.json --shots DIR
// --shared-keyboard-only covers both joining in the room and joining a solo race by its direct link.
// The build directory or Game Room URL may include ?grass=windswept and &grassContact=off.
// Windows: add --gpu hardware for a local GPU.
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { chromium } = require('playwright');

const [target, ...args] = process.argv.slice(2);
function option(name, fallback) {
  const at = args.indexOf(name);
  return at < 0 ? fallback : args[at + 1];
}
const report = { target, checks: [] };
const reportPath = option('--report'),
  shots = option('--shots');
const timeout = Number(option('--timeout', 600)) * 1000;
const hardware = option('--gpu', 'software') === 'hardware';
const [width, height] = option('--size', '640x360').split('x').map(Number);
const renderHeight = option('--render-height', '180'); // "auto" uses the player's real graphics settings.
assert.ok(
  Number.isInteger(width) && width > 0 && Number.isInteger(height) && height > 0,
  'Expected --size WIDTHxHEIGHT'
);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function serve(dir) {
  const root = path.resolve(dir);
  const wasm = fs.readFileSync(path.join(root, 'pkg/browser_bg.wasm'));
  report.wasmSha256 = require('node:crypto').createHash('sha256').update(wasm).digest('hex');
  const mime = {
    '.wasm': 'application/wasm',
    '.js': 'text/javascript',
    '.html': 'text/html',
    '.css': 'text/css',
    '.jpg': 'image/jpeg',
    '.png': 'image/png',
    '.webp': 'image/webp',
    '.ogg': 'audio/ogg',
    '.wav': 'audio/wav',
    '.ttf': 'font/ttf',
    '.json': 'application/json',
    '.webm': 'video/webm',
    '.mp4': 'video/mp4'
  };
  const server = http.createServer((req, res) => {
    let url;
    try {
      url = decodeURIComponent(new URL(req.url, 'http://localhost').pathname);
    } catch {
      res.writeHead(400).end();
      return;
    }
    const file = path.resolve(root, '.' + url + (url.endsWith('/') ? 'index.html' : ''));
    if (!file.startsWith(root + path.sep)) {
      res.writeHead(403).end();
      return;
    }
    fs.readFile(file, (err, bytes) => {
      if (err) {
        res.writeHead(404).end();
        return;
      }
      res.writeHead(200, { 'Content-Type': mime[path.extname(file)] || 'application/octet-stream' }).end(bytes);
    });
  });
  await new Promise((ok, fail) => server.once('error', fail).listen(0, '127.0.0.1', ok));
  return { server, url: 'http://127.0.0.1:' + server.address().port + '/' };
}

// These objects pass the browser Gamepad / GamepadButton brand checks in web_sys.
// Only the physical device is simulated: the host must join it and route its input.
function devices(count) {
  const pads = Array.from({ length: count }, (_, index) => {
    const levels = Array(17).fill(0);
    const buttons = levels.map((_, b) =>
      Object.create(GamepadButton.prototype, {
        value: { get: () => levels[b] },
        pressed: { get: () => !!levels[b] },
        touched: { get: () => !!levels[b] }
      })
    );
    const pad = Object.create(Gamepad.prototype, {
      id: { value: 'Sideways QA ' + index },
      index: { value: index },
      mapping: { value: 'standard' },
      connected: { value: true },
      buttons: { value: buttons },
      axes: { value: [0, 0, 0, 0] },
      timestamp: { get: () => performance.now() }
    });
    return { pad, levels };
  });
  window.qaPads = {
    set: (p, b, v) => {
      pads[p].levels[b] = v;
    },
    polls: 0
  };
  Object.defineProperty(navigator, 'getGamepads', {
    value: () => {
      window.qaPads.polls++;
      return pads.map((p) => p.pad);
    }
  });
}

async function snapshot(page) {
  // A warmed game owns its existing WASM module in the game worker. Fetching a
  // snapshot asks the shell for Game::state on its next frame, without simulating.
  const workers = page.workers().filter((w) => /\/game-worker\.js(\?|$)/.test(w.url()));
  const replies = await Promise.all(
    [page, ...workers].map((context) =>
      context
        .evaluate(async () => {
          let module = globalThis.warp;
          if (!module && typeof WorkerGlobalScope !== 'undefined' && typeof globalThis.warpVersion === 'string') {
            const url = new URL('./pkg/browser.js', location.href);
            url.searchParams.set('v', globalThis.warpVersion);
            module = await import(url.href);
          }
          const reply = module?.poll_game_state?.();
          return reply ? JSON.parse(reply) : null;
        })
        .catch(() => null)
    )
  );
  return replies.find((item) => item?.game === 'sideways');
}

async function measurePicture(page, seats, label) {
  const png = await page.screenshot({ timeout: 90000 });
  if (shots) fs.writeFileSync(path.join(shots, label + '.png'), png);
  const regions = await page.evaluate(
    async ({ image, seats }) => {
      const img = new Image();
      img.src = 'data:image/png;base64,' + image;
      await img.decode();
      const canvas = document.createElement('canvas');
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(img, 0, 0);
      return Array.from({ length: seats }, (_, seat) => {
        const viewWidth = canvas.width / seats;
        // The rally uses left/right split. Sample below the horizon, clear of HUD.
        const w = Math.floor(viewWidth * 0.72),
          h = Math.floor(canvas.height * 0.44);
        const rgba = ctx.getImageData(
          Math.floor((seat + 0.14) * viewWidth),
          Math.floor(canvas.height * 0.31),
          w,
          h
        ).data;
        const bins = new Set(),
          luma = [];
        for (let y = 0; y < h; y += 3)
          for (let x = 0; x < w; x += 3) {
            const at = (y * w + x) * 4,
              r = rgba[at],
              g = rgba[at + 1],
              b = rgba[at + 2];
            bins.add(((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4));
            luma.push((3 * r + 6 * g + b) / 10);
          }
        luma.sort((a, b) => a - b);
        return {
          colors: bins.size,
          contrast: luma[Math.floor(luma.length * 0.95)] - luma[Math.floor(luma.length * 0.05)]
        };
      });
    },
    { image: png.toString('base64'), seats }
  );
  for (const r of regions)
    assert.ok(r.colors >= 12 && r.contrast >= 18, 'Blank or flat game viewport: ' + JSON.stringify(r));
  return regions;
}

function checkGrass(url, logs, label, seats) {
  const forest = url.searchParams.get('forest');
  if (forest === 'grown' || forest === 'grown-low') {
    const mode = forest === 'grown' ? 'Grown' : 'GrownLow';
    const line = logs.findLast((entry) => entry.startsWith('Sideways stage:') && entry.includes(' shared meshes)'));
    const count = forest === 'grown' ? 8 : 4;
    assert.ok(line && line.includes('(' + mode + ', ' + count + ' shared meshes)'), 'Unexpected forest source: ' + line);
    report.checks.push({ name: 'forest-' + label, seats, forest });
  }
  if (url.searchParams.get('grass') !== 'windswept') return;
  const contact = url.searchParams.get('grassContact') !== 'off';
  const line = logs.findLast((line) => line.startsWith('Sideways stage: grass='));
  assert.ok(line, 'Missing vegetation settings from the running Sideways renderer');
  const match = line.match(/^Sideways stage: grass=(\S+) radius_m=(\S+) contact_requested=(\S+) contact_strength=(\S+) contact_sun=(\S+)$/);
  assert.ok(match, 'Unexpected vegetation settings: ' + line);
  const [, profile, radius, requested, strength, sun] = match;
  assert.equal(profile, 'windswept');
  assert.ok(Number(radius) > 0, 'Missing GPU meadow field');
  assert.equal(requested, contact ? 'on' : 'off');
  const effectiveStrength = Number(strength);
  if (contact) assert.ok(effectiveStrength > 0 && effectiveStrength <= 1, 'Grass contact inactive: ' + line);
  else assert.equal(effectiveStrength, 0, 'Grass contact still active: ' + line);
  assert.equal(sun, String(contact), 'Unexpected diffuse-sun footprint: ' + line);
  report.checks.push({ name: 'grass-' + label, seats, profile, radiusMetres: Number(radius),
    contactStrength: effectiveStrength, contactSun: contact });
}

async function scenario(browser, root, label) {
  const shared = label === 'room-keyboard' || label === 'direct-keyboard';
  const direct = label === 'direct' || label === 'direct-keyboard';
  const pads = label === 'splitscreen';
  const seats = shared || pads ? 2 : 1;
  const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1 });
  const faults = [],
    logs = [];
  let step = 'room';
  await page.addInitScript(devices, pads ? 2 : 0);
  const fatal =
    /panicked|first (uncaptured )?GPU error|GPU error:|GPU setup failed|could not start|WebGPU could not start|device lost|frame error|wasm trap|out of memory|unreachable executed/i;
  page.on('console', (message) => {
    const line = message.text();
    logs.push(line);
    if (/^(GPU:|Sideways stage:|Sideways: renderer |(?:pad\d+|keyboard(?:-left|-right)?) (?:plays as |takes over ))|first frame completed/.test(line)) {
      console.log(line);
      (report.renderLog ??= []).push({ scenario: label, line });
    }
    if (
      (message.type() === 'error' || fatal.test(line)) &&
      !/A valid external Instance reference no longer exists/.test(line)
    )
      faults.push(line);
  });
  page.on('pageerror', (e) => faults.push(e.message));
  page.on('crash', () => faults.push('Page crashed'));
  page.on('response', (r) => {
    if (r.status() >= 400 && !r.url().endsWith('/favicon.ico')) faults.push(r.status() + ' ' + r.url());
  });
  async function until(label, check) {
    step = label;
    console.log('Checking ' + label);
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      if (faults.length) throw new Error(faults.slice(0, 4).join('\n'));
      const found = await check();
      if (found) return found;
      await sleep(150);
    }
    throw new Error('Timed out waiting for ' + label);
  }
  const stateWhen = (label, match) =>
    until(label, async () => {
      const s = await snapshot(page);
      if (s) report.lastState = s;
      return s && match(s) && s;
    });
  const moved = (a, b) => Math.hypot(a.pos[0] - b.pos[0], a.pos[2] - b.pos[2]);
  async function button(index, code, value) {
    await page.evaluate(([index, code, value]) => window.qaPads.set(index, code, value), [index, code, value]);
  }
  async function pedal(index, control, down) {
    if (pads) return button(index, control === 'throttle' ? 7 : 0, Number(down));
    const keys = control === 'throttle' ? ['KeyW', 'ArrowUp'] : ['Space', 'ShiftRight'];
    if (down) await page.keyboard.down(keys[index]);
    else await page.keyboard.up(keys[index]);
  }

  async function shareKeyboard() {
    await page.keyboard.press('KeyG');
    await until('G splits one physical keyboard', () =>
      page.evaluate(() => document.documentElement.hasAttribute('data-kb-split'))
    );
  }

  try {
    const url = new URL(root);
    if (!args.includes('--cloud')) url.searchParams.set('cloud', 'off');
    if (direct || shared)
      url.searchParams.delete('players'); // Let the host seat the keyboard players through real input.
    else url.searchParams.set('players', String(seats));
    if (renderHeight !== 'auto') url.searchParams.set('render', renderHeight);
    else url.searchParams.delete('render');
    if (direct) url.searchParams.set('game', 'sideways');
    else url.searchParams.delete('game');
    await page.goto(url.href, { waitUntil: 'domcontentloaded', timeout });
    const library = await page.evaluate(async () => {
      const r = await fetch('games/library.json');
      if (!r.ok) throw Error('Missing shelf');
      return r.json();
    });
    const game = library.find((g) => g.folder === 'sideways');
    assert.ok(
      game?.builtin === true && !game.web_entry,
      'The Game Room must include Sideways as a native Warp builtin'
    );
    if (!direct)
      await until('first Game Room GPU frame', () => logs.some((l) => /first frame completed in \d+ ms/.test(l)));
    if (shared) assert.equal(game.shared_keyboard, 2, 'Sideways shelf entry must allow a shared keyboard');
    if (shared && !direct) {
      await page.locator('#warp').focus();
      const polls = await page.evaluate(() => window.qaPads.polls);
      await page.keyboard.down('Enter');
      await until('Game Room samples Enter', () => page.evaluate((p) => window.qaPads.polls >= p + 2, polls));
      await page.keyboard.up('Enter');
      await until('first keyboard driver joins the room', () => logs.some((l) => l.startsWith('keyboard plays as ')));
      await shareKeyboard();
    }
    if (pads) {
      for (const index of [0, 1]) {
        const previousPolls = await page.evaluate(() => window.qaPads.polls);
        await button(index, 0, 1);
        const binding = await until('Game Room samples controller ' + index, async () => {
          const claim = logs.find((line) =>
            [' plays as ', ' takes over '].some((action) => line.startsWith('pad' + index + action))
          );
          if (claim) return claim;
          // An already assigned seat has no new join message. Keep A held across real host polls.
          const polls = await page.evaluate(() => window.qaPads.polls);
          return polls >= previousPolls + 12 && 'A sampled across ' + (polls - previousPolls) + ' polls';
        });
        (report.controllerBindings ??= []).push({ index, binding });
        await button(index, 0, 0);
      }
    }
    report.viewport = { width, height, renderHeight };
    report.adapter = await page.evaluate(async () => {
      const a = await navigator.gpu?.requestAdapter({ powerPreference: 'high-performance' });
      if (!a) throw Error('No WebGPU adapter');
      return { vendor: a.info?.vendor, architecture: a.info?.architecture, fallback: a.info?.isFallbackAdapter };
    });
    report.shelfVersion = game.version;
    if (!report.textures) {
      report.textures = await page.evaluate(async () => {
        const names = ['gravel_ground_01_albedo.jpg', 'gravel_ground_01_normal.jpg'];
        return Object.fromEntries(
          await Promise.all(
            names.map(async (name) => {
              const reply = await fetch('games/sideways/assets/textures/' + name);
              if (!reply.ok) throw Error('Missing rally texture ' + name);
              const bitmap = await createImageBitmap(await reply.blob());
              const size = [bitmap.width, bitmap.height];
              bitmap.close();
              return [name, size];
            })
          )
        );
      });
    }
    const previous = direct ? 0 : logs.length;
    if (!direct) await page.evaluate(() => window.warp.switch_game('sideways'));
    await until('Sideways first GPU frame', async () => {
      if (logs.slice(previous).some((l) => /sideways.*first frame completed in \d+ ms/i.test(l))) return true;
      // Game Room only reveals a worker canvas after that game's GPU acknowledged
      // its first submission. A warmed worker has no page-shell first-frame log.
      const workerShown = await page.locator('canvas.warp-worker:visible').count();
      return workerShown && (await snapshot(page))?.game === 'sideways';
    });
    assert.equal(await page.locator('iframe').count(), 0, 'Sideways launched a separate renderer iframe');
    assert.ok(
      await page.evaluate(() => typeof window.warp.poll_game_state === 'function'),
      'Missing native game-state probe in this WASM build'
    );
    if (shared && direct) {
      if (shots) {
        const first = await stateWhen('solo start grid or race', (s) => s.seats === 1);
        if (first.phase === 'countdown') await page.screenshot({ path: path.join(shots, label + '-grid.png') });
      }
      const solo = await stateWhen('solo race with an AI rival', (s) =>
        s.seats === 1 && s.cars[1]?.rival && s.phase === 'racing');
      await page.locator('#warp').focus();
      // G is the first input on a game link. It claims P1's reserved seat and joins P2.
      await shareKeyboard();
      assert.ok(logs.some((l) => l.startsWith('keyboard plays as ')), 'G must claim the first keyboard driver');
      await stateWhen('second driver takes over the rival in the running race', (s) =>
        s.seats === 2 && s.cars[1].rival === false && s.tick >= solo.tick && s.round === solo.round);
    }
    if (shared) {
      await page.keyboard.press('Enter'); // P2 Start, on the right keyboard half.
      await stateWhen('shared keyboard opens the driving controls menu', (s) => s.paused);
      if (shots) await page.screenshot({ path: path.join(shots, label + '-controls.png') });
      await page.keyboard.press('Enter'); // Select Resume with the same driver's Start.
      await stateWhen('return from controls to the race', (s) => !s.paused);
      if (direct) {
        await pedal(1, 'handbrake', true);
        await stateWhen('second driver stops the former rival', (s) => s.cars[1].speed < 1.5);
        await pedal(1, 'handbrake', false);
      }
    }
    const start = await stateWhen(
      'racing with ' + seats + ' seat(s)',
      (s) => s.seats === seats && s.phase === 'racing'
    );
    if (seats === 1) {
      await page.locator('#warp').focus();
      await page.keyboard.down('KeyW');
      let driven;
      try {
        driven = await stateWhen(
          'keyboard accelerates P1',
          (s) => s.cars[0].speed > 10 && moved(start.cars[0], s.cars[0]) > 3
        );
      } finally {
        await page.keyboard.up('KeyW');
      }
      report.checks.push({
        name: label + '-keyboard',
        speed: driven.cars[0].speed,
        metres: moved(start.cars[0], driven.cars[0])
      });
    } else {
      await pedal(0, 'handbrake', true);
      await pedal(1, 'throttle', true);
      const p2 = await stateWhen(
        'P2 throttle while P1 holds the handbrake',
        (s) => s.cars[1].speed > 10 && moved(start.cars[1], s.cars[1]) > 3
      );
      assert.ok(moved(start.cars[0], p2.cars[0]) < 1.2, 'P2 throttle also moved P1');
      await pedal(1, 'throttle', false);
      await pedal(1, 'handbrake', true);
      await pedal(0, 'handbrake', false);
      await pedal(0, 'throttle', true);
      const p1 = await stateWhen('P1 throttle', (s) => s.cars[0].speed > 10 && moved(p2.cars[0], s.cars[0]) > 3);
      report.checks.push({
        name: shared ? label : 'two-gamepads',
        p2Metres: moved(start.cars[1], p2.cars[1]),
        idleP1Metres: moved(start.cars[0], p2.cars[0]),
        p1Metres: moved(p2.cars[0], p1.cars[0])
      });
      if (shared) {
        await page.keyboard.down('KeyA');
        await page.keyboard.down('ArrowRight');
        const turned = await stateWhen('keyboard halves steer in opposite directions', (s) =>
          s.cars[0].steer === -1 && s.cars[1].steer === 1);
        await page.keyboard.up('KeyA');
        await stateWhen('releasing left steering leaves right steering held', (s) =>
          s.cars[0].steer === 0 && s.cars[1].steer === 1);
        await page.keyboard.up('ArrowRight');
        report.checks.push({ name: label + '-steering', inputs: turned.cars.map((c) => c.steer) });
        await pedal(1, 'handbrake', false);
        await pedal(1, 'throttle', true);
        await stateWhen('both keyboard drivers accelerate together', (s) =>
          s.cars.every((c, i) => c.speed > 10 && moved(c, p1.cars[i]) > 2));
        await pedal(0, 'throttle', false);
        await pedal(1, 'throttle', false);
      }
    }
    checkGrass(url, logs, label, seats);
    report.checks.push({ name: 'picture-' + label, screens: await measurePicture(page, seats, label) });
    const at = logs.length;
    await page.evaluate(() => window.warp.back_to_room());
    await until('return to Game Room', () =>
      logs.slice(at).some((l) => /first frame completed in \d+ ms/i.test(l) && !/sideways/i.test(l))
    );
    assert.deepEqual(faults, []);
    console.log('PASS native Sideways WebGPU ' + label + ' with ' + seats + ' seat(s)');
    delete report.lastState;
  } catch (e) {
    if (shots && !page.isClosed())
      await page.screenshot({ path: path.join(shots, label + '-failed.png'), timeout: 10000 }).catch(() => {});
    report.failedAt = step;
    report.browserErrors = faults;
    report.log = logs.slice(-60);
    throw e;
  } finally {
    await page.close();
  }
}

(async () => {
  assert.ok(target, 'Provide a Game Room build directory or URL');
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const [directory, query] = target.split(/\?(.*)/s, 2);
  const local = /^https?:\/\//.test(target) ? null : await serve(directory);
  let browser;
  try {
    const gpuArgs = hardware
      ? []
      : [
          '--enable-features=Vulkan',
          '--use-vulkan=swiftshader',
          '--use-webgpu-adapter=swiftshader',
          '--disable-vulkan-surface'
        ];
    browser = await chromium.launch({
      headless: process.platform === 'win32' || args.includes('--headless'),
      executablePath: option('--browser-executable'),
      args: [
        '--enable-unsafe-webgpu',
        '--ignore-gpu-blocklist',
        '--disable-gpu-watchdog',
        '--disable-gpu-process-crash-limit',
        '--mute-audio',
        '--autoplay-policy=no-user-gesture-required',
        ...gpuArgs
      ]
    });
    const url = new URL(local?.url || target);
    if (local && query) url.search = query;
    if (args.includes('--shared-keyboard-only')) {
      for (const mode of ['room-keyboard', 'direct-keyboard']) await scenario(browser, url, mode);
    } else if (args.includes('--direct-only')) {
      await scenario(browser, url, 'direct');
    } else {
      const modes = args.includes('--two-only') ? ['splitscreen'] : ['solo', 'splitscreen', 'room-keyboard'];
      for (const mode of modes) await scenario(browser, url, mode);
      if (args.includes('--direct')) await scenario(browser, url, 'direct');
    }
  } finally {
    if (browser) await browser.close();
    if (local) local.server.close();
  }
})()
  .catch((e) => {
    report.error = e.stack || String(e);
    process.exitCode = 1;
  })
  .finally(() => {
    const json = JSON.stringify(report, null, 2);
    console.log(json);
    if (reportPath) {
      fs.mkdirSync(path.dirname(reportPath), { recursive: true });
      fs.writeFileSync(reportPath, json + '\n');
    }
  });
