# The full shade split in Chrome (10 December 2026)

Mancave (RTX 5070 Ti, Windows), Chromium on the GPU (`play-smoke.cjs --gpu
hardware --game-timeout 300`), release candidate bundles from GitHub
Actions. Other sessions were building Rust on the same machine during
every run, and a GPU flight ran beside some of them, so single runs are
noisy (the same bundle gave 53 s and 76 s for Warp Theft Auto).

## Warp Theft Auto, ready after Play

| Bundle | Full shade | Runs (ms) | Pipelines compiled |
|---|---|---|---|
| 98920fa4 (before PR 106) | one kernel | 61336, 55594, 60106 | 28 in 46-52 s |
| 25a13d76 (after PR 106) | one kernel | 76275, 52703, 59937, 58078 | 57 in 43-67 s |
| 25a13d76 | split (`?split_shade=2`) | 42814, 34906, 29435 | 60 in 25-33 s |

The slowest pipeline with one kernel is `shade` (31-54 s); split, it is
`shade surface` (10-13 s). PR 106 did not slow Warp Theft Auto down: the
first after-runs were noise.

## Every shelf game with the split

One full `play-smoke` run on 25a13d76 with `?split_shade=2`: picture
check and resume passed for the room and all 11 games, no console errors.
Room first frame 2.8 s; neon-siege ready 1.6 s, stack-together 0.4 s,
neon-trails 0.3 s, relay-keepers 0.2 s, dead-miles 13.9 s, warp-theft-auto
29.4 s, spellstorm 17.0 s, spaceracer 3.1 s, growing-guns 5.9 s.

So a browser now splits the full shade by default (frame.rs
`split_full_shade_mode`); `?split_shade=0` gives one kernel.

## Sideways

Sideways is not helped: scenes with cars, terrain, grass, tracks or meadow
never split. Its first frame takes 117-120 s before PR 106 and 149-151 s
after (3 and 2 clean runs), with the GPU at 0-5 % and one Chromium process
on one core: Sideways creates its 47 compute and 11 render pipelines with
the synchronous calls, so the browser compiles them one by one at the
first submit. After PR 106 it makes two shade modules (the game-free one
too), "113 reused" instead of 109.

The room prepares a built-in Rust game while it is on screen
(worker_game.rs `prepare_builtin`), but the smoke runs started Sideways
before that had run, and then nothing compiled ahead. A built-in game
started cold now takes the same route first (`load_builtin_warm`: a copy
drawn once with stand-in pipelines, compiled in parallel behind the
loading card, then the game loaded fresh). Still to measure on the
Mancave; the extra 30 s since PR 106 is not explained yet.
