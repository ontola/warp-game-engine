'use strict';

// Back schedules a swap. The host parks the outgoing game on a later frame.
// On SwiftShader that can take longer than the screenshot timeout. An early
// switch_game would start a fresh copy while the game is still being parked.
async function waitForRoom({ log, from, roomTitle, problems, timeout, now = Date.now,
                             sleep = ms => new Promise(resolve => setTimeout(resolve, ms)) }) {
  const end = now() + timeout;
  while (!problems.length) {
    while (from < log.length) {
      const line = log[from++];
      if (line === 'Game Room: paused game available before the first draw') return;
      if (line === 'Game Room: paused game still marked as loading') {
        problems.push(line);
        return;
      }
      // Older bundles tested by hand did not log the parking callback.
      if (line.startsWith(roomTitle + ': first frame completed in ')) return;
    }
    if (now() >= end) {
      problems.push(`no return to ${roomTitle} within ${timeout / 1000} s`);
      return;
    }
    await sleep(100);
  }
}

module.exports = { waitForRoom };
