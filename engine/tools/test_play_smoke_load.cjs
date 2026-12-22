'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { measure, overLimit } = require('./play-smoke-load.cjs');

// Lines of two GPU check runs, 11 and 21 December 2026.
const light = ['neon-siege: 4 pipelines compiling in parallel (stand-ins made in 60 ms)', 'neon-siege: ready 1980 ms after Play'];
const full = ['neon-siege: 5 pipelines compiling in parallel (stand-ins made in 62 ms)',
  'dead-miles: 4 pipelines compiling in parallel (stand-ins made in 554 ms)', 'neon-siege: ready 22621 ms after Play'];

test('reads a start from its own lines only', () => {
  assert.deepEqual(measure('neon-siege', full), { ms: 22621, pipelines: 5 });
  assert.deepEqual(measure('neon-siege', ['Neon Siege: graphics tier low (forward_lit)']), { ms: null, pipelines: null });
});

test('the full renderer in the background does not count', () => {
  const lines = [...light, 'neon-siege: full renderer compiling in the background, 58 pipelines (stand-ins made in 60 ms)'];
  assert.deepEqual(measure('neon-siege', lines), { ms: 1980, pipelines: 4 });
});

test('the slow starts of December are over the limit, the ones before are not', () => {
  assert.equal(overLimit('neon-siege', measure('neon-siege', light)), null);
  assert.match(overLimit('neon-siege', measure('neon-siege', full)), /ready after 22621 ms/);
  assert.match(overLimit('room', { ms: 13060, pipelines: 53 }), /ready after 13060 ms.*53 pipelines/);
  assert.equal(overLimit('a-new-game', { ms: 99999, pipelines: 999 }), null);
});
