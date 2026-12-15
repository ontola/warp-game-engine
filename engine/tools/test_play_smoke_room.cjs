'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { waitForRoom } = require('./play-smoke-room.cjs');

const parked = 'Game Room: paused game available before the first draw';
const frame = 'Club: first frame completed in 500 ms';

// Reproduce a slow Back without rendering a level or waiting real minutes.
async function back(delay, message) {
  let time = 0;
  const log = [parked, frame], problems = [];
  await waitForRoom({
    log, from: log.length, roomTitle: 'Club', problems, timeout: 240000,
    now: () => time, sleep: async ms => {
      time += ms;
      if (time === 93000) log.push('Sideways: first frame completed in 90000 ms');
      if (time === delay) log.push(message);
    },
  });
  return { time, problems };
}

test('only the current Back can release Resume, even after the screenshot times out', async () => {
  for (const delay of [116000, 139000]) {
    assert.deepEqual(await back(delay, parked), { time: delay, problems: [] });
  }
});

test('an older bundle can report a fresh room frame', async () => {
  assert.deepEqual(await back(500, frame), { time: 500, problems: [] });
});

test('missing or inconsistent parking fails the transition', async () => {
  const failed = await back(500, 'Game Room: paused game still marked as loading');
  assert.match(failed.problems[0], /still marked as loading/);
  const timeout = await back(250000, parked);
  assert.match(timeout.problems[0], /no return to Club/);
});
