// Run the actual injected page bootstrap without starting WebGPU or audio.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync(__dirname + '/build-web.py', 'utf8')
  .match(/AUDIO_UNLOCK = '''<script>([\s\S]*?)<\/script>/)[1];
function page() {
  const events = {}, raf = [], layers = {};
  class Context {
    state = 'running';
    get destination() { return {maxChannelCount: 2}; }
    createGain() { return {connect() {}, gain: {value: 1, setTargetAtTime(v) { this.value = v; }}}; }
    async suspend() { this.state = 'suspended'; }
    async resume() { this.state = 'running'; }
  }
  const window = {AudioContext: Context};
  vm.runInNewContext(source, {
    window, addEventListener: (k, f) => { events[k] = f; },
    document: {getElementById: k => layers[k]}, getComputedStyle: layer => layer,
    requestAnimationFrame: f => raf.push(f)
  });
  return {w: window, layers, trigger: events.keydown, frame: () => raf.splice(0).forEach(f => f())};
}
test('both old and new contexts stay muted until paint and the end of the fade', () => {
  const {w, trigger, layers, frame} = page();
  const old = new w.AudioContext();
  old.destination;
  w.warpAudioHold();
  w.warpAudioAside = 'play';
  const next = new w.AudioContext();
  next.destination;
  trigger();
  assert.equal(next.state, 'suspended');
  assert.equal(old.warpGate.gain.value, 0);
  assert.equal(next.warpGate.gain.value, 0);
  w.warpDuck(.24);
  layers['warp-progress'] = {visibility: 'visible', opacity: .4};
  w.warpAudioAside = false;
  w.warpAudioShow(true);
  frame(); frame();
  assert.equal(next.state, 'suspended');
  layers['warp-progress'].opacity = 0;
  frame();
  assert.equal(next.state, 'running');
  assert.equal(next.warpGain.gain.value, .24);
  assert.equal(old.warpGate.gain.value, 1);
  assert.equal(next.warpGate.gain.value, 1);
});
test('a later switch invalidates queued releases and returning to the room works', () => {
  const {w, frame} = page();
  const mixer = new w.AudioContext();
  mixer.destination;
  w.warpAudioHold();
  w.warpAudioShow(true);
  frame();
  w.warpAudioHold();
  frame();
  assert.equal(mixer.warpGate.gain.value, 0);
  w.warpAudioAside = 'prepare';
  const prepared = new w.AudioContext();
  prepared.destination;
  w.warpAudioAside = false;
  w.warpAudioShow(false);
  frame(); frame();
  assert.equal(mixer.warpGate.gain.value, 1);
  assert.equal(prepared.state, 'suspended');
  w.warpAudioHold();
  w.warpAudioShow(true);
  frame(); frame();
  assert.equal(prepared.state, 'running');
});
test('Start suspends gameplay independently of menu sounds and user activation', async () => {
  const {w, trigger} = page();
  const movie = new w.AudioContext(), menu = new w.AudioContext();
  await movie.suspend();
  trigger();
  assert.equal(movie.state, 'suspended');
  assert.equal(menu.state, 'running');
  await movie.resume();
  assert.equal(movie.state, 'running');
});
test('a late reveal cannot override Start or wake a closed game', async () => {
  const {w, frame, trigger} = page();
  w.warpAudioHold();
  w.warpAudioAside = 'play';
  const movie = new w.AudioContext(), discarded = new w.AudioContext();
  w.warpAudioAside = false;
  w.warpAudioShow(true);
  frame();
  await movie.suspend();
  discarded.state = 'closed';
  frame();
  trigger();
  assert.equal(movie.state, 'suspended');
  assert.equal(discarded.state, 'closed');
  await movie.resume();
  assert.equal(movie.state, 'running');
});
test('closing Start during the return fade resumes the game when the fade ends', async () => {
  const {w, frame, trigger} = page();
  const movie = new w.AudioContext();
  await movie.suspend();
  w.warpAudioHold();
  w.warpAudioShow(true);
  frame();
  await movie.resume();
  trigger();
  assert.equal(movie.state, 'suspended');
  frame();
  assert.equal(movie.state, 'running');
});
test('a parked game stays silent through another load, then waits for its own paint', async () => {
  const {w, frame, trigger} = page();
  w.warpAudioAside = 'prepare';
  const movie = new w.AudioContext();
  await movie.suspend();
  w.warpAudioAside = false;
  w.warpAudioHold();
  w.warpAudioShow(true);
  frame(); frame();
  trigger();
  assert.equal(movie.state, 'suspended');
  w.warpAudioHold();
  await movie.resume();
  w.warpAudioShow(true);
  frame();
  trigger();
  assert.equal(movie.state, 'suspended');
  frame();
  assert.equal(movie.state, 'running');
});
