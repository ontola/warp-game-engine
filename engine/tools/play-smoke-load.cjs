'use strict';

// How long a first start may take on the GPU checks' machine (an RTX
// 5070 Ti, Chromium with an empty cache), and how many pipelines a game may
// compile before it is ready. On 14 December 2026 the room and the simple
// games moved to the full renderer; Neon Siege went from 2 s to 23-36 s and
// every check stayed green, because none looked at the time.
//
// Time: two to three times the slowest normal run, as other work shares
// that machine. Pipelines: what a game compiles when it is the first one
// played, plus a few. Raise a limit only together with the reason.
const LIMITS = {
  room: { ms: 10000, pipelines: 40 },
  'neon-siege': { ms: 8000, pipelines: 10 },
  'neon-trails': { ms: 8000, pipelines: 10 },
  'stack-together': { ms: 6000, pipelines: 10 },
  'relay-keepers': { ms: 8000, pipelines: 10 },
  'dead-miles': { ms: 30000, pipelines: 12 },
  // These start on the full renderer: a guard against much worse only.
  'warp-theft-auto': { ms: 120000, pipelines: 80 },
  sideways: { ms: 120000, pipelines: 80 },
  spellstorm: { ms: 90000, pipelines: 80 },
  spaceracer: { ms: 60000, pipelines: 80 },
  'growing-guns': { ms: 80000, pipelines: 80 },
};
// The longest pause between frames while a game moves to the full renderer.
const SWITCH_PAUSE_MS = 2000;

/// What the log says about a game's start: ms from Play until it was ready
/// and the pipelines compiled for that. Null for what it does not say.
function measure(name, lines) {
  let ms = null, pipelines = null;
  for (const line of lines) {
    if (!line.startsWith(name + ': ')) continue;
    const n = /: (\d+) pipelines compiling in parallel/.exec(line);
    if (n && ms === null) pipelines = (pipelines || 0) + +n[1];
    const r = /: ready (\d+) ms after Play/.exec(line);
    if (r) ms = +r[1];
  }
  return { ms, pipelines };
}

/// Why this start is over its limit, or null.
function overLimit(name, { ms, pipelines }) {
  const limit = LIMITS[name];
  if (!limit) return null;
  const over = [];
  if (ms !== null && ms > limit.ms) over.push(`ready after ${ms} ms, over its limit of ${limit.ms} ms`);
  if (pipelines !== null && pipelines > limit.pipelines) over.push(`${pipelines} pipelines compiled first, over its limit of ${limit.pipelines}`);
  return over.length ? `${name}: ${over.join('; ')} (engine/tools/play-smoke-load.cjs)` : null;
}

module.exports = { LIMITS, SWITCH_PAUSE_MS, measure, overLimit };
