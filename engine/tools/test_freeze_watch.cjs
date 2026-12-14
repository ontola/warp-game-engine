// node --test engine/tools/test_freeze_watch.cjs
// Run both page scripts and the actual worker source with independent ticks.
// The only fetch available to any of them collects envelopes in memory.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');
const vm = require('node:vm');

function watch({ search = '', file = false, worker = true } = {}) {
  let now = 0, raf, tickWorker, tickStuck, serial = 0;
  const events = [], nodes = new Map(), listeners = {};
  function node(id) {
    const classes = new Set();
    const el = {
      hidden: false, textContent: '', dataset: {}, getAttribute: () => 'game',
      classList: { add: c => classes.add(c), remove: c => classes.delete(c), contains: c => classes.has(c) },
      querySelector: () => node(), addEventListener() {},
      animate(_frames, timing) {
        this.animation = {
          currentTime: 0,
          effect: { getTiming: () => timing, updateTiming: opts => Object.assign(timing, opts) },
        };
        return this.animation;
      },
      set innerHTML(html) { this.content = { firstChild: node(html.match(/id="([^"]+)"/)[1]) }; },
    };
    if (id) nodes.set(id, el);
    return el;
  }
  const document = {
    visibilityState: 'visible', documentElement: node(),
    head: { appendChild() {} }, body: { appendChild: el => el },
    createElement: () => node(), getElementById: id => nodes.get(id), querySelectorAll: () => [],
    addEventListener: (k, fn) => { listeners[k] = fn; },
  };
  node('warp-progress').hidden = true;
  node('warp-step').textContent = 'Starting game';
  node('freeze-stuck-what');
  const shared = {
    Date: class extends Date { static now() { return now; } },
    crypto: { getRandomValues: bytes => bytes.fill(++serial) },
    fetch: async (_url, req) => {
      const item = JSON.parse(req.body.split('\n')[2]);
      events.push({ ...item, credentials: req.credentials });
      return { ok: true };
    },
  };
  class Worker {
    constructor(source) {
      if (!worker) throw Error('worker unavailable');
      const scope = vm.createContext({
        ...shared, setInterval: fn => { tickWorker = fn; },
        postMessage: data => this.onmessage({ data }),
      });
      vm.runInContext(source, scope);
      this.postMessage = data => scope.onmessage({ data });
    }
  }
  const page = vm.createContext({
    ...shared, document, navigator: { userAgent: 'test' }, innerWidth: 640, innerHeight: 360, devicePixelRatio: 1,
    location: new URL((file ? 'file:///index.html' : 'https://page.test/') + search),
    URLSearchParams, Worker, URL: { createObjectURL: blob => blob.source },
    Blob: class { constructor(parts) { this.source = parts.join(''); } },
    performance: { now: () => now }, requestAnimationFrame: fn => { raf = fn; },
    addEventListener() {}, setTimeout() {},
    setInterval: (fn, ms) => { if (ms === 1000) tickStuck = fn; },
  });
  page.window = page;
  for (const script of ['error-report.js', 'freeze-watch.js']) {
    vm.runInContext(readFileSync(join(__dirname, '../../lobbies/game-room/host/web', script), 'utf8'), page);
  }
  const frame = ms => { now += ms; raf?.(now); };
  frame(1100); // First report template to the worker.
  return {
    page, events, nodes, frame,
    visibility: v => { document.visibilityState = v; listeners.visibilitychange(); },
    wait: ms => { now += ms; tickWorker?.(); },
    stuck: () => tickStuck(),
  };
}

test('identical freezes each report once without a popup or consuming the error budget', () => {
  const { page, events, nodes, frame } = watch({ search: '?cloud=off&r=ABCDEF' });
  frame(1999);
  assert.equal(events.length, 0);
  for (let i = 0; i < 7; i++) { frame(2000); frame(16); }
  assert.equal(events.length, 7);
  assert.equal(new Set(events.map(e => e.event_id)).size, 7);
  for (const event of events) {
    assert.equal(event.tags.kind, 'freeze');
    assert.equal(event.extra.freeze_ms, 2000);
    assert.equal(event.request.url, 'https://page.test/');
    assert.equal(event.credentials, 'omit');
    assert.equal(event.sdk.settings.infer_ip, 'never');
  }
  assert.equal(nodes.has('freeze-sorry'), false);
  for (let i = 0; i < 7; i++) page.splitscreenReport('page-error', String(i));
  assert.equal(events.length, 12);
  frame(5500);
  assert.equal(events.length, 13);
});

test('page and worker freezes never include a custom title, query or loading text', () => {
  const { page, events, nodes, wait, frame } = watch({ search: '?game=PRIVATE&cloud=off' });
  page.document.documentElement.getAttribute = () => 'PRIVATE room 1234';
  nodes.set('warp-curtain', { hidden: false });
  nodes.set('warp-curtain-title', { textContent: 'PRIVATE' });
  nodes.set('warp-curtain-step', { textContent: 'Compiling shaders for PRIVATE' });
  frame(6000);
  wait(21000);
  frame(16);
  assert.deepEqual(events.map(e => e.tags.kind), ['freeze', 'hang']);
  assert.ok(events.every(e => e.tags.game === 'other' && e.extra.loading_step === 'graphics'));
  assert.doesNotMatch(JSON.stringify(events), /PRIVATE/);
});

test('only an ongoing long pause can show the indicator, and recovery resets it on the first frame', () => {
  const { nodes, frame, wait, events } = watch();
  const animation = nodes.get('freeze-hang').animation;
  assert.equal(animation.effect.getTiming().delay, 5000);
  wait(6000);
  animation.currentTime = 6000;
  frame(16);
  assert.equal(animation.currentTime, 0);
  assert.equal(events.length, 1);
  const progress = nodes.get('warp-progress');
  progress.hidden = false;
  progress.classList.add('later');
  frame(250);
  assert.equal(animation.effect.getTiming().delay, 10000);
  nodes.set('warp-crash', { hidden: false });
  frame(3000);
  assert.equal(nodes.get('freeze-hang').hidden, true);
  assert.equal(events.length, 1);
});

test('long hangs report while stuck, once each, including after two earlier hangs', () => {
  const { wait, frame, events } = watch();
  for (let i = 1; i <= 3; i++) {
    wait(21000);
    assert.equal(events.length, i);
    assert.equal(events.at(-1).tags.kind, 'hang');
    wait(21000);
    frame(16);
    assert.equal(events.length, i);
  }
  frame(2500);
  assert.equal(events.at(-1).tags.kind, 'freeze');
  assert.equal(events.length, 4);
});

test('watch opt-out, file pages, hidden tabs and unavailable workers', () => {
  for (const options of [{ search: '?freeze=off' }, { file: true }]) {
    const { frame, wait, events } = watch(options);
    wait(25000); frame(2500);
    assert.equal(events.length, 0);
  }
  const { visibility, frame, wait, events } = watch();
  visibility('hidden'); wait(25000); visibility('visible'); frame(16);
  assert.equal(events.length, 0);
  const fallback = watch({ worker: false });
  fallback.frame(2500);
  assert.equal(fallback.events.length, 1);
});

test('initial load and fullscreen holds ignore short gaps, stuck loading still offers recovery', () => {
  const { page, events, nodes, frame, stuck } = watch();
  page.warpHold = true; frame(2500); page.warpHold = false;
  const progress = nodes.get('warp-progress');
  progress.hidden = false;
  frame(2500);
  assert.equal(events.length, 0);
  progress.classList.add('later');
  stuck();
  for (let i = 0; i < 46; i++) frame(1000);
  stuck();
  assert.equal(nodes.get('freeze-stuck').classList.contains('on'), true);
  progress.hidden = true;
  stuck();
  assert.equal(nodes.get('freeze-stuck').classList.contains('on'), false);
});
