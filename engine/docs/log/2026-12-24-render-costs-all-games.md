# What every large game costs, and what came out of it (24 December 2026)

Question: does the renderer need a refactor to get faster? Every large game
was timed on Mancave (Windows 11, Ryzen 9 5900X, RTX 5070 Ti, Vulkan),
headless, native resolution, no reconstruction, warmup and readback left
out. First series at d9fa31c5, second at 7ddee00d. Raw reports, exact
commands and clock logs: branch `claude/render-refactor-data`.

## Where the time goes

GPU covered time a frame, p50 in ms.

| Game | 1440p | 4K | 4K, four views |
| --- | ---: | ---: | ---: |
| Donut Patrol | 6.84 | 12.91 | 16.34 (idle) |
| Downhill Rush | 4.53 | 8.99 | one shared view |
| Dead Miles | 4.03 | 8.10 | one shared view |
| Hexstead | 3.57 | 7.84 | one shared view |
| Growing Guns | | 7.61 | 10.52 |
| Painted Meadow | 2.02 | 4.06 | |
| Hello Warp | 1.77 | 3.84 | 4.08 |
| Neon Siege | 1.63 | 3.54 | one shared view |
| Space Racer, city | | 17.07 | 21.49 |
| Space Racer, forest | | 12.47 | 17.6 |

- At 4K the frame is bound by pixels: shading takes 50 to 65% in most
  games. CPU time stays below GPU time everywhere except Hexstead.
- Space Racer costs more than twice what it did on
  [1 November](spaceracer-native4k-2026-11-01.md) with the same command
  (city 7.74, forest 5.72). The view at that tick is not the same any more.

## Hexstead: 28 ms of CPU on number tokens

The tokens' font size follows the camera, so every frame brought new sizes,
and each new size rasterized the whole warm alphabet (`hud.rs`
`prepare_text`). An alphabet is now warmed only for a size that was there
the frame before, at most one size a frame.

| Hexstead, one player | before | after |
| --- | ---: | ---: |
| HUD, 4K | 25.7 ms | 1.1 ms |
| CPU frame, 4K, p50 / p95 | 28.80 / 31.48 | 3.32 / 3.89 |
| CPU frame, 1440p, p50 / p95 | 31.69 / 33.03 | 3.21 / 3.49 |

## The split shade in scenes with cars and terrain

`KERN_SPLIT_CLASSES` was off natively, because Sideways gained nothing at
1440p. Donut Patrol, four players at 4K, two alternated runs each, does:

| Phase | one kernel | split |
| --- | ---: | ---: |
| idle | 16.28 | 14.40 |
| fight | 16.23 | 14.04 |
| mixed | 14.82 | 12.69 |
| drive | 11.95 | 9.91 |

`warp costs` at 1440p puts the gain in the sun shadow (0.67 to 0.26 ms) and
ambient occlusion with contact (0.94 to 0.44): the same code, in a smaller
kernel. CPU time did not change measurably. The split is now the default
natively too.

## Lamps by tile in the full shade

Same picture bit for bit. Growing Guns 4K: 7.75 to 7.61 ms with one view,
10.61 to 10.52 with four, three runs each. Donut Patrol: no difference; its
"skin, coat, local lights" step (1.08 of 3.60 ms) is not the lamp loop.

## Space Racer's city: 5.8 ms for one constant ambient cube

City, one player, 4K, seed 35, build 7ddee00d, two alternated runs each:

| Variant | GPU p50 / p95 | shade |
| --- | ---: | ---: |
| default | 16.48 / 19.5 | 7.90 |
| no ambient volume (cost test, darker picture) | 10.85 / 13.8 | 2.68 |
| `KERN_TRACED_REFLECTIONS=0` | 13.39 / 14.4 | 6.26 |
| `KERN_SSSR=0` | 14.78 / 16.3 | 7.31 |
| `--profile-no-reflections` | 15.91 / 18.1 | 7.90 |
| `SPACERACER_VENUE=0` | 16.15 / 18.3 | 7.86 |
| `KERN_SUN_LEVELS=4` | 16.57 / 19.9 | |
| `KERN_SPLIT_FULL_SHADE=0` | 19.64 / 23.0 | 13.63 |

- The game expresses its authored ambient cube as an irradiance volume of 64
  equal probes. The filtered lookup (four taps since 2 December, eight probes
  each) read the same probe 32 times a pixel. `irradiance_volume::pack` now
  marks such a grid (`UNIFORM`) and the shade reads one probe; the picture is
  the same within 1 of 255.
- The 1 November commit (5791104f) on today's driver: city 6.92 / 7.7,
  forest 5.31 / 5.7. The driver is not the cause, code and content are.
- The forest has no volume. There shadow raster grew from 0.35 to 2.86 ms
  (4.67 with four players).
