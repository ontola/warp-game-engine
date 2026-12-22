# Warp Theft Auto with four players, 20 December

Four people played Warp Theft Auto on the ManCave (RTX 5070 Ti, 4K 120 Hz)
at 10 to 50 fps, and the first start took 76 s. Target: 120 fps with four
views and a start of a few seconds. Container numbers below are relative CPU
times on a cloud machine without a GPU (llvmpipe); only ManCave numbers say
anything about frame rate.

## Loading (c45a987)

- The processed texture cache held 1.5 GiB. WTA's 72 albedo and 99 normal
  layers, kept as mips plus BC7 blocks, were larger, so every start evicted
  and rebuilt all layers: 21 s of albedo on the ManCave. BC7 layers now keep
  only their blocks (looked up before any mips), the budget is 6 GiB and
  albedo uses six workers with a work queue.
- Warp Human faces (generated layers) baked serially at every headless
  start: 71 s in the container. They are now cached under a key of name,
  preview, settings and executable, and baked on several workers.
- ManCave after the change: 95 to 71.6 s for the first start (41 s of it
  pipeline compilation after the shader change), then 1.62 s and 1.60 s.

## Tick (3662461)

- Wheel cylinder casts (parry GJK) were about 35% of a four-player tick.
  Cars more than 45 m from every player now touch the ground with one ray
  per wheel until they come back within 35 m (`vehicles.detail`).
- `World::raycast` and `move_body` skip entities by a bounding sphere; the
  game state stayed identical.
- Container 5.9 to 2.75 ms per tick (players at spawn). ManCave 8.4 to
  5.4 ms median, p95 about 28 ms.

## Tick spikes

Every 24 ticks (0.4 s) the population refresh costs about 9 ms more than
an ordinary tick in the container (median 2.2 ms, refresh ticks 10 to 12 ms).
Timed with a temporary clock in Luau, per refresh with 696 street residents:

| Part | Before | After |
| --- | --- | --- |
| Pedestrian spacing (`spacing.refresh`, 678 rows twice) | 5.5 ms | 3.1 to 3.5 ms |
| of which the two solves | 2 x 1.7 to 2.2 ms | 2 x 0.9 to 1.1 ms |
| Sampling residents | 0.8 to 1.1 ms | same |
| Fitted slot selection | 0.9 ms | same |
| Distant residents | 0.9 to 1.4 ms | same |
| Whole `population.tick` on a refresh | about 9 ms | 6 to 7 ms |

The solve (pair steering, pushes, wall rays) moved to Rust as
`world.separate`. Of its remaining ~0.9 ms, the spacing itself is
0.4 to 0.5 ms; the rest is reading the rows from Luau. Wall rays use a
grid of the filtered entities built per call around the walkers. Rejected:
a persistent spatial index of all entities (query_index) did not lower
the spike, because moving entities kept invalidating it. Reusing the row
tables between refreshes saved little (0.6 ms per build either way).
Refresh ticks in the container: 7.6 to 11.3 ms, mostly 8 to 10.

Still open: the refresh does all 696 residents in one tick. Spreading it
over several ticks needs a per-resident sample time in the distant humans.

## Rendering, ManCave per pass (2560x1440, KERN_CPU_SPANS=1, p50)

| | 1 view | 4 views |
| --- | --- | --- |
| CPU render encode | 2.94 ms | 9.45 ms |
| of which queue submit (finish + submit) | 2.21 ms | 6.90 ms |
| GPU covered interval | 7.7 ms | 13.3 ms |
| Shadow raster | 1.29 ms | 4.12 ms |
| Shade | 3.79 ms | 1.72 ms |
| Tick p50 / p95 | 3.0 / 25.4 ms | 4.1 / 27.9 ms |

Reports: project files `wta-perf-prof1.json`, `wta-perf-prof4.json`,
`wta-perf-prof4b.json` (`warp` example `game_profile`).

## The 15-tick spike (ManCave only)

At ba9bb8d the ManCave still showed tick p95 about 28 ms with one view as
well as four. Per frame, the long ticks fall every 15 ticks (25 to 46 ms)
and every 24 (the population refresh, 11 to 20 ms). In the container the
15-tick spike does not appear, with or without Warp Humans attached. Every
15 ticks the tick ran the hot-reload check: it lists the whole game folder
(332 entries for WTA, assets included) and stats every script, 0.6 to
1.0 ms on Linux. Suspected cost on Windows with Defender: the rest of the
spike. The check now runs on a thread (`warp/src/watch.rs`); the tick only
reloads after the thread saw a change. Container: median tick 2.22 to
2.07 ms, p95 3.2 to 2.6 ms. Needs a ManCave run to confirm.

## Command encoding at four views (22 December)

ManCave at 3793d40, GPU free, standing still: tick p50/p95 4.4/5.8 ms with
four players (15-tick spike gone), CPU per frame p50 18.0 ms, p95 22.5 ms;
queue submit 8.0 ms against 2.2 ms with one player, render encode 10.7 ms,
GPU covered interval 10.9 ms, shadow raster 3.1 ms. A second four-player run
had CPU p50 34 ms with the same GPU time: something else used the CPU (CI
runners suspected), so CPU numbers are upper bounds.

wgpu 30 does its real encoding work in `CommandEncoder::finish`, and the
whole frame was one encoder. Each view now records into its own encoder and
the parts finish on parallel threads (`segments.rs`). WTA and hello-warp
with four players render byte-identical captures before and after
(container, llvmpipe). Speed needs a ManCave run.

## Results of 22 December

ManCave, four players, 3793d40 -> f204c8f (alternating runs): submit
8.2/6.5 -> 3.8/3.6 ms p50, render encode 10.9/8.9 -> 6.4/6.1 ms, CPU per
frame with tick 18.1/15.6 -> 13.3/12.8 ms, GPU unchanged at ~10.8 ms. With
one player the split was slightly slower (submit 2.3 -> 2.7 ms), so one
view now keeps one encoder (b9a9a7f).

Luau step budget: the interrupt went through mlua's protected callback on
every loop iteration and call, more than half of WTA's time in the VM. A
plain counting interrupt (`Lua::set_step_budget`, vendored mlua) takes the
empty loop iteration from 35 to 7 ns. `humans.distant` made its field-name
strings per row: 1.1 -> 0.3 ms. Population refresh in the container
5.8 -> 4.9 ms; refresh ticks 7 ms against a 2.1 ms median (11 ms at the
start of this work). Rejected: Luau native code generation (mlua
`luau-jit`) gave no measurable tick gain; rebuilding the spacing rows
without the second walker scan gave identical state and no gain.

## Played tour and the pedestrian refresh (22 December)

`profile/four-players.json` plays four phases with all seats at once (idle,
fight, mixed, drive); see [native-profiling](../native-profiling.md).

The refresh of about 700 residents every 24 ticks took about 5 ms on one tick
in a cloud container, 3 ms of it spacing. The look-ahead half now runs on the
two ticks before: one samples routes, one spaces them. A calm distant walker
then starts from the endpoint it already reached. Refreshes forced by an event
(a death, a room streaming in) still do everything at once.

Same container, same tour, tick ms before and after (relative numbers only):

| phase | p99 | max |
| --- | --- | --- |
| idle | 7.1 → 4.6 | 7.3 → 4.8 |
| fight | 9.3 → 7.1 | 10.8 → 9.0 |
| mixed | 10.1 → 6.5 | 11.0 → 8.6 |
| drive | 9.9 → 6.3 | 10.3 → 7.1 |

The median is unchanged; p95 while idle or driving rises by about 1 ms, since
three ticks now share the work. Endpoint jumps and overlaps of distant walkers
stayed the same over 88 refreshes. Jumps of up to 1 m exist in both versions
once events force refreshes.

## First 4K tour on the ManCave (22 December)

f5007b1, before the pedestrian change: 3840x2160 native, four players, RTX
5070 Ti, one run, p50 / p99 ms. CI used up to 4.7 cores in the first seconds
of idle, and a cargo build may overlap the end.

| phase | GPU | CPU frame | tick | render encode | game draw |
| --- | --- | --- | --- | --- | --- |
| idle | 15.4 / 17.1 | 13.2 / 24.0 | 4.0 / 14.4 | 6.4 / 9.6 | 2.3 / 3.4 |
| fight | 15.6 / 16.6 | 15.4 / 26.5 | 6.1 / 17.1 | 6.7 / 9.4 | 2.3 / 2.7 |
| mixed | 13.4 / 14.7 | 16.3 / 26.3 | 6.2 / 16.0 | 7.0 / 11.6 | 2.6 / 3.1 |
| drive | 12.3 / 12.7 | 15.9 / 26.1 | 5.8 / 17.7 | 6.9 / 9.3 | 2.7 / 3.2 |

A window on a 4K screen starts from 1440p, so there the GPU has less to do and
the CPU is the first limit. Nearly every tick above 9 ms is one pedestrian
refresh, 24 ticks apart. The tick and the encoding do not need each other, so
the tick now runs beside it (`Game::beside`); not yet measured on the ManCave.

## Sun levels that take turns (22 December)

124de52c on the ManCave (4K, four players, one run each; median / p99 ms):

| Phase | CPU per frame, tick first | CPU per frame, tick beside | GPU |
| --- | --- | --- | --- |
| idle | 9.1 / 17.3 | 9.0 / 12.0 | 15.5 / 16.1 |
| fight | 13.9 / 21.3 | 8.9 / 15.1 | 15.5 / 16.4 |
| mixed | 14.8 / 20.1 | 9.3 / 13.5 | 13.4 / 14.5 |
| drive | 10.4 / 15.0 | 8.8 / 11.8 | 12.2 / 12.6 |

(The idle and drive scenes of the tick-first run differed somewhat.) The GPU
is the limit. `shadows_follow_movers` redrew all twelve outer sun maps on
every frame: something always moves in a street.

Rejected: redraw a level only once the shadow of a mover that the view can see
had drifted a pixel. In a short idle run in the container every level of every
view still redrew on every frame, also after leaving out movers that the finer
level covers. Traffic crosses a pixel in one frame.

Kept: with three or more views, each view draws one of its 24 m and 48 m
levels per frame. A shadow there is one frame late at most. ManCave at
7d0d69b1, GPU median ms, `KERN_SUN_MOVERS_EVERY=1` then the default: idle 16.5
to 15.4, fight 15.6 to 14.5, mixed 13.4 to 12.7, drive 12.2 to 11.6. In 4K
stills the shadow edges differed by thin lines a few pixels wide.

## Shading without lamps (22 December)

Idle's `shade` took 2.9 ms in some runs and 6.9 in others, and drive always
the latter. Not the scene: without local lights the renderer swapped the
split shade for one unsplit kernel, as soon as that had compiled. The split
passes together cost about 1.2 ms a frame less. Now the split stays
(`KERN_SPLIT_UNLIT`, [plan](../shade-split-plan.md)). To be measured.
