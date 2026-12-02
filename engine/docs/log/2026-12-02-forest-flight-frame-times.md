# Forest flight frame times, 2 December 2026

Baseline main 61d51e50. Mancave (RTX 5070 Ti, Vulkan), headless, 2560 × 1440
native. Flight: `terrain_fly --seed 1 --style swiss --grass --at
-400,300,80,2.4,-0.4 --speed 40 --fly 600 --fly-times F`, frames 100 to 599.
Walk: `--spruce-forest --at -21,-116,1.7,0.4,0 --speed 4`, same frames.
Times are `covered_ms`, the interval the timed GPU passes cover.

| GPU ms | median | p95 | p99 | worst | frames over 16.7 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Flight before | 13.4 | 24.4 | 29.4 | 57.4 | 184 of 500 |
| Flight after | 11.5 | 19.8 | 22.2 | 23.7 | 73 of 500 |
| Walk before | 15.1 | 18.0 | 20.3 | 22.2 | 95 of 500 |
| Walk after | 14.3 | 15.6 | 16.4 | 20.0 | 5 of 500 |

The baseline flight ran twice (medians 13.39 and 13.55, the same five frames
between 48 and 57 ms both times). A later back-to-back repeat of both builds,
twice: flight p99 27.6 and 28.7 ms before, 23.2 and 21.3 after; worst 58.1
and 57.5 before, 26.0 and 23.9 after; median 13.9 before, 11.9 and 11.2
after. Walk p99 19.2 and 18.4 before, 19.1 and 16.4 after; frames over
16.7 ms 153 and 104 before, 50 and 2 after (the GPU fixtures ran beside the
first pair). Two render lib tests fail on the baseline too
(`fog_tests::opaque_transparent_and_volume_fog_share_visible_background`,
`grass_selection_entrypoint_and_layout_fit_portable_storage_budget`). Every difference was in one pass, the sun
clipmap's voxel splat raster: median 1.7 ms, 29 to 36 ms on the five worst
frames and about 10 ms on most odd frames.

![GPU time per frame of the flight, before and after](../images/forest-flight-gpu-ms.jpg)

## Three causes

1. **Every level redrew at once (five frames of 49 to 57 ms).** On frames
   138, 276 and 397 the clipmap's first level changed with the camera's
   height; on 192 and 238 the depth range shared by the sun maps moved. Both
   changed every level's projection, and a changed projection that is not a
   whole-texel translation redrew all 4,096 tiles of all eight levels.
   - Orthographic depth is linear, so a new depth range along the same light
     axis is `new z = scale * old z + offset`. The scroll pass now applies it
     to the retained depth (`shadow_damage.rs` `reuse`); a deferred level
     stays deferred.
   - When the first level changes, each level whose extent is still in the
     ladder keeps its depth layer and pending damage under its new index
     (`Damage::renumber_slots`). One level is new and redraws.
   - Pending damage follows a scroll by whole texels that is not a whole
     number of tiles (a level taking over another's depth sits on a different
     snapping grid): a new tile is damaged when any old tile under it was.

   Worst frame 57.4 to 30.0 and 28.5 ms (two runs), p99 29.4 to 26.2 and 25.1 ms, median unchanged.

2. **The shadow cut's error scale swung about every eighth frame.**
   `fast_reserve` adds a request to the shared counters and then tests it.
   With the camera using the slot pool the shadow slot allowance is zero, and
   about 31,000 shadow tasks per round are refused by it. Each held about 450
   shadow splats until it returned them: together up to the 16.8 M shadow
   splat cap, in frames that ended at 86 % of it. Tasks that met the cap in
   that moment (25 to 3,400 a frame) counted as refused by the cap, so
   `fast_adapt` coarsened every shadow by 6 % and then relaxed it in 2 %
   steps: about 6,700 trees changed their shadow mip per swing. Over 300
   frames 145,867 shadow mip changes and 74 scale steps. The allowance is now
   tested first and a task it refuses books nothing: 30,240 changes, one
   scale step, no refusals. On its own this did not make the odd frames
   cheaper (p99 25.4 ms, worst 27.3 ms); it removes a shadow shimmer.

3. **Branch slots that cast nothing marked shadow tiles.** The caster history
   marked the old and new bounds of every changed slot in every level. The
   camera holds nearly all 57,000 slots and reassigns about 400 a frame in
   flight. Such a slot is hidden from the sun passes (bit 11 of its shadow
   choice) and a free slot has choice 0, yet its voxel bounds counted as a
   caster. Levels 2 to 4 collected 300 to 650 dirty tiles between their turns.
   `shadow_damage.wgsl` now reads the shadow choice the way the sun passes do:
   a slot's voxels cast only as a sun caster (choice 1, sun mode 2), its
   source only while not hidden from shadows. Dirty tiles between stream
   updates fell to 0 to 40 per level. Neither freezing the wind
   (`KERN_WIND_FREEZE=1,2`) nor leaving out the grass changed the tile counts
   before this fix, which ruled both out.

With step 3: p99 22.2 ms, worst 23.7 ms, median 13.4 to 11.5 ms.

## Checked against a full redraw

`KERN_REUSE_SUN_TEXTURE=0` redraws every level every frame. 300 flight frames
and 200 walk frames at 1280 × 720, luma, against that run:

| | mean abs difference (0 to 255) | pixels over 8 levels, worst sampled frame |
| --- | ---: | ---: |
| Flight, before | 0.034 | 91 |
| Flight, after | 0.026 | 38 |
| Walk, before | 0.015 | 7 |
| Walk, after | 0.014 | 6 |

## Open

- A forest stream update (every 8 to 20 frames at 40 m/s) changes the first
  transform row of about 10,000 casters in one frame and dirties 1,200 to
  1,500 tiles in levels 0 and 3. Those are the remaining 20 to 24 ms frames.
  The streamed cells are at the rim, so most of that damage is probably trees
  that only changed their index.
- About 31,000 shadow tasks per round still evaluate their children (and
  request their pages) only to be refused by the zero slot allowance.
- A lit, round-edged patch stands inside the mountain's shadow on the meadow
  at flight frame 150 (also with every level redrawn, and on the baseline).
