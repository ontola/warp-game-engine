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

Sideways at 1440p: 12.82 to 12.2 ms with one view, 18.5 to 17.6 with four.
Growing Guns: no change, it already ran the split.

One picture fault came with it. The split stores roughness in 8 bits, and
Sideways' trim is authored at 0.55, exactly where `full_light` stops tracing
what a surface mirrors. 0.55 came back as 140/255 (0.549), so the trim behind
a rear window took the other branch, except where dust had raised it: dark
blotches with hard edges. `share_up` in shade.wgsl now rounds up. One kernel
against the split, Sideways with four views: 1532 pixels over 8 of 255 before,
30 after; 0.35% of the pixels still differ by 3 or 4. No test catches this:
additions to `the_split_draws_terrain_and_cars` with such a material passed
with the old shader as well.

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

After: eb0bea2c, all defaults, 4K, seed 35, two runs each (first shown). It
holds the uniform grid, and from PR 201 reflection rays off and the still
sun's kept shadow maps; the three were not timed apart.

| Scene | before, p50 / p95 | after, p50 / p95 / p99 | shade | shadow raster |
| --- | ---: | ---: | ---: | ---: |
| city, one player | 16.63 / 18.98 | 8.47 / 9.35 / 9.82 | 7.90 to 2.33 | 1.36 to 0.24 |
| city, four | 20.30 / 22.98 | 11.90 / 14.04 / 15.90 | 8.28 to 2.29 | 2.14 to 1.02 |
| forest, one | 12.18 / 13.70 | 9.54 / 10.50 / 11.59 | 0.98 to 0.97 | 2.85 to 0.48 |
| forest, four | 17.60 / 20.10 | 14.49 / 16.96 / 20.07 | 1.12 to 1.12 | 4.67 to 1.90 |

With four players the largest rest is shadow raster, far and near together
2.1 ms in the city and 3.9 in the forest: every view draws its own sun maps.

## Ambient occlusion at half resolution

`KERN_HALF_AO`, eb0bea2c, 4K, two alternated runs each, GPU p50 in ms:

| Scene | full | half | terms | ao + terms |
| --- | ---: | ---: | ---: | ---: |
| Hello Warp, one view | 3.76 | 3.25 | 1.30 | 0.21 + 0.57 |
| Hello Warp, four | 4.02 | 3.52 | 1.22 | 0.17 + 0.56 |
| Donut Patrol, one | 10.15 | 9.54 | 1.78 | 0.24 + 0.92 |
| Donut Patrol, four, idle | 14.09 | 13.47 | 1.77 | 0.21 + 0.98 |
| Donut Patrol, four, drive | 9.87 | 9.40 | 1.44 | 0.17 + 0.79 |
| Growing Guns, one | 7.74 | 7.33 | 1.17 | 0.17 + 0.60 |
| Growing Guns, four | 10.71 | 10.17 | 1.25 | |

Donut Patrol at 4K: 1.1% of the pixels change by more than 2 of 255, 0.05% by
more than 8, on average a little lighter; close up there were faint specks
between shoes. The pass took its noise at every other pixel, so four
neighbours did not cover it. It now takes it at its own texels and the
upsample averages nine instead of four. On by default since.

Timed again like that on a0b10dba, Donut Patrol, four players, one run each,
p50: idle 14.27 to 13.71, fight 13.93 to 13.39, mixed 12.59 to 12.11, drive
10.18 to 9.67. Terms 1.65 to 0.92 on average, plus 0.19 for the pass. 1.77% of
the pixels differ by more than 8, almost all of them tree leaves; the shadow
under shoes is there in both, without specks.

## Sideways: the sun map of a moving race

`gpu-run` redraws the sun maps every frame on purpose, so it cannot price
this. Hidden race with the game's own drivers (`--smoke-render` with a
scenario, two ticks a frame), seed 4242, 4K, 600 frames, two alternated runs:

| Views | `KERN_STATIC_SUN_CACHE` | frame p50 / p95 / p99 | shadow raster p50 / max |
| --- | --- | ---: | ---: |
| 1 | off | 14.08 / 15.69 / 17.82 | 3.85 / 4.93 |
| 1 | on, guard 48 m | 11.43 / 13.47 / 15.91 | 0.69 / 1.68 |
| 1 | on, guard 24 m | 11.22 / 12.85 / 13.47 | 0.68 / 1.67 |
| 4 | off | 21.88 / 25.75 / 26.29 | 6.14 / 8.43 |
| 4 | on, guard 48 m | 19.01 / 22.63 / 23.10 | 2.95 / 5.19 |
| 4 | on, guard 24 m | 19.02 / 22.84 / 23.44 | 2.93 / 5.18 |

The still part was drawn again in 8 of 600 frames with 24 m, at 3 ms. It costs
120 MB. But the picture was not the same: on a forest road 11.8% of the pixels
were off by more than 8 of 255 at the same tick (two runs without it: none),
and patches of sun between the crowns had closed. The guarded map was 40%
wider than the guard asks for (texels of 13.3 cm instead of 9.4), and casters
are picked by texel, so trees were drawn coarser too. It now covers in full
what the plain map covers in full, everywhere within the guard, and picks
casters as the plain map does: 10.2 cm with the 16 m Sideways asks for, 12.5
instead of 14.8 with Space Racer's 48. The [October
test](static-sun-cache-r45.md) saw no gain because no tree stood still then.

a0b10dba with 16 m, the same race, two alternated runs:

| Views | cache off, p50 / p95 | on | shadow raster p50 |
| --- | ---: | ---: | ---: |
| 1 | 13.63 / 15.20 | 10.95 / 13.11 | 3.85 to 0.69 |
| 4 | 21.35 / 25.33 | 18.46 / 22.54 | 6.14 to 2.93 |

The still part is drawn again in 15 or 16 of 600 frames, at 3.3 ms. The same
forest-road tick: 2.1% of the pixels differ by more than 8, by more than 32
0.06% with one view and 0.23% with four. Side by side at normal size one view
looks the same; with four, one strip of sun about 30 m ahead closed. Texels are
10.2 cm with one view and 10.9 with four, against 9.4. Not checked: whether a
shadow edge visibly shifts in the frame that draws the map again.

## Sun levels that repeat the shared map

The moving race with four views on a0b10dba, `shadow raster` (the near levels
past 24 m) frame by frame: 3.5, 4.7, 3.5, 0, 3.5, 4.7, 3.5, 5.2 ms. All views
drew the same level in the same frame, and the levels of 96 and 192 m have
texels of 9.4 and 18.8 cm in front of a shared map of 10 to 11 cm. A level now
stops where the shared map is about as fine and reaches as far, and each view
counts from its own frame. Sideways, one view, 720p, software adapter: 1.4% of
the pixels off by more than 8 of 255, 0.09% by more than 32, mean brightness
equal. Donut Patrol: same picture bit for bit (its ladder, for people, ends at
48 m).

Moving race on aed9ac24, RTX 5070 Ti, 4K, two alternated runs, against
a0b10dba (before) and `KERN_SUN_REPEAT_LEVELS=1` (only the turns):

| Views | | frame p50 / p95 / p99 | shadow raster p50 / p95 |
| --- | --- | ---: | ---: |
| 1 | before | 10.84 / 12.59 / 14.30 | 0.68 / 1.61 |
| 1 | turns | 11.01 / 12.99 / 14.75 | 0.67 / 1.62 |
| 1 | turns, levels skipped | 10.40 / 12.44 / 14.10 | 0.22 / 0.80 |
| 4 | before | 18.57 / 22.66 / 23.99 | 2.93 / 4.87 |
| 4 | turns | 18.56 / 21.43 / 24.14 | 3.05 / 4.12 |
| 4 | turns, levels skipped | 16.61 / 19.87 / 23.05 | 1.10 / 1.71 |

Same forest-road tick with and without the outer levels: 0.4% of the pixels
off by more than 8 with one view, 1.1% with four; no difference seen at normal
size. Across a redraw of the still map no shadow on the road visibly jumps
(at most 0.4 percentage points more road pixels change than in the next
ordinary frame; one redraw of each kind, road only).

Tried first and dropped: `sun_camera_lod` casters in an outer level no finer
than its nearest receiver needs. No pixel and no triangle count changed; the
28 million shadow triangles in the profile are the stage-wide far map, which is
not redrawn.

## A coarse map that overruled the fine one

With the still map on, four views, another moment on the forest road: 7.6% of
the pixels off by more than 8 and 2.3% by more than 32, a patch of sun right
behind a car closed. Within a separate near level, shading also asked the
shared map 3 m up the sun ray, for blockers beyond the level's sun box. That
box reaches some 400 m up, so all it added was a coarser copy of the same
trees, and which copy depends on the shared map's extent: the guard moves it
over a detail step. It now asks from the top of the box. The same race tick on
the software adapter, 1280 x 720, freshly started: 0.56% over 8 and 0.08% over
32 between still map on and off, and the patch is lit in both. It also saves
the lookup where the shared map reaches no further than the level. Donut
Patrol: 0.5% of the pixels over 8, on shadow edges some 10 m away.

On the RTX 5070 Ti at 4K (cb9592ad against aed9ac24), still map on against off:
four views 7.9 to 0.5% over 8 at the worst frame and 4.8 to 0.3% at another,
one view 3.0 to 0.1%. With the map off the picture changed as well, 7 to 12% of
the pixels, nearly all brighter: light between the trees that had been closed.
No measurable time: shade passes together 7.2 ms with four views, 5.8 with one,
before and after. Downhill Rush, alpine and forest, 960 x 540 on the software
adapter: at most 0.05% of the pixels over 8.

Space Racer's other worlds, one player, 4fc5882f against b781c43f, one run
each, p50: cell 11.40 to 7.52 ms, desert 6.61 to 6.40, ocean 6.17 to 6.01.
