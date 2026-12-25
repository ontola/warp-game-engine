# Series 3: Sideways with 4 views at 4K, and the sun map schedule (25 December 2026)

RTX 5070 Ti, Vulkan, hidden runs, 300 warmup frames and 600 recorded. GPU ms are same-frame pass timestamps, not gameplay FPS.
Local times. Warm runs and full-size captures are not stored; the .jpg files are the comparison sheets.

| Folder | What | Code | Read with |
|---|---|---|---|
| `st/` | still sun map in 4 strips against `KERN_STILL_SUN_STRIPS=1`, 2 runs each | fe5cc5ce | `st-sum.py`, `st-look.py` |
| `sw/up-*` | native against temporal-quality, 2 runs each | main ccc36218 | `sw-sum.py` |
| `sw/gr-*` | grass settings, one factor at a time, 1 run each | main ccc36218 | `sw-sum.py`, `gr-look.py` |
| `sw/new.*`, `sw/aed9.*` | earlier 4 view runs, used by `quality-replay.py` | see series 2 | `quality-replay.py` |
| `fb/` | A = `KERN_MEADOW_FAR_BLADES=0`, B = default; 4 views A B B A, 1 view A B | f4d96df6 | `fb-sum.py`, `fb-look.py` |
| `s7/` | Growing Guns before and after the sun map schedule change (PR 230) | 282001c2, and 282001c2 with the engine changes of a7d239fe; both with `s7-bench.patch` | `s7-sum.py` |

## Results (p50 / p95, run 1 and run 2)

| | p50 | p95 | meadow render, frames 480-599 |
|---|---|---|---|
| strips, default | 15.90, 15.90 | 18.69, 18.70 | |
| strips off | 15.83, 15.97 | 18.67, 18.80 | |
| native | 15.93, 15.99 | 18.67, 18.80 | 4.83, 4.86 |
| temporal-quality | 10.68, 10.82 | 13.04, 13.29 | 4.38, 4.45 |
| every blade (A) | 17.03, 17.11 | 20.70, 20.53 | 5.16, 5.15 |
| fewer far blades (B) | 16.61, 16.79 | 18.76, 18.90 | 3.07, 3.04 |

- Strips: frames more than 2 ms above their 11-frame median go from 16 to 1.
- `fb/` was run an hour later on other code than `st/` and `sw/`; its variant A is about 1 ms slower. Compare A with B only.
- `fb/4v-B.r2` has one frame of 27.71 ms (recorded frame 585): 10.7 ms extra in 'shade terrain surface' in that frame only. Cause unknown.

## Not measured

- DLSS: not compiled into this build. `gr-lod_pixels-8.0`: refused, 4.0 is the maximum.
- Blade and triangle counts per grass setting; shimmer at high speed.
- `s7-diag.sh` (Growing Guns) and `s8-run.sh` (Chopper Duo) were prepared but not run.
