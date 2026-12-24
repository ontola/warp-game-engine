# Render cost measurements, 24 December 2026

Data only: this branch has no code of the engine and is not meant to be merged.

- Machine: Mancave, Windows 11, RTX 5070 Ti (driver 621.47), Vulkan. Headless, native resolution, one process at a time.
- Code: d9fa31c5 (`claude/project-thread-7rh4rd`, PR 194), release, `--locked`. Only the Donut Patrol four-player tour ran with `profile-timing-fix.patch` on top (see below).
- Every scenario ran twice; the first run warmed caches and is not kept here.

| File | What |
| --- | --- |
| `A.md` | Seven Luau games through `game_profile` |
| `B.md` | SpaceRacer and terrain_fly. Growing Guns and Sideways: their own logs and results in `raw/` |
| `C.md` | `warp costs`, per pass and per shading step |
| `raw/*.json.gz` | Reports with every frame |
| `raw/*.gpu.csv` | nvidia-smi four times a second: clock, power, load |
| `run.py`, `summary.py`, `terrain.py` | How it was run and summarised. Decompress the reports beside the scripts first |

## Read this first

- "GPU covered" is the union of all timed passes in a frame. "Timed passes" counts those passes; untimed ones are missing. HUD and presenting are not timed.
- The "submit span" is mostly wgpu command encoding, not the queue call, and is part of "encode". In Luau games the tick runs beside the encoding.
- Hexstead: 25 to 29 ms CPU a frame goes to preparing the HUD. The card then clocks down (about 1.2 GHz at 1440p, 2.3 to 2.4 GHz at 4K, normally 2.85 GHz), so its GPU times are too high.
- Only Donut Patrol, Hello Warp, SpaceRacer, Growing Guns and Sideways split the screen here. In the other Luau games four players share one view.
- Sideways is a held pose that redraws its shadows every frame (`gpu-run`), so shadow raster is far above normal play. Its GPU total is a sum of passes and its wall time includes pixel readback.
- terrain_fly: frames 120 to 599 of the flight; its wall time includes pixel readback.
- Growing Guns prints the mean of its 14 dearest passes and no pass count. Its tick time comes from a separate CPU run, `B-growing-guns-sim.log`.
- `profile-timing-fix.patch`: `bench_driven` switched GPU timing on only at frame 0, and the tour's fight phase then had no GPU samples. With timing enabled every frame all phases are complete.
