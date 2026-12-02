# Tree detail flickering up close at 4K, 2 December 2026

Joep's F4 capture `terrain-fly-1796225589808` (swiss seed 1, grass, 3840 × 2160,
23 m above ground inside a pine crown). Mancave (RTX 5070 Ti, Vulkan),
headless, standing still: `terrain_fly --seed 1 --style swiss --grass --from
CAPTURE.json --speed 1 --size 3840x2160 --dump 60 DIR --dump-warm 240
--dump-every 1000 --dump-cut DIR/cut.jsonl`, frames 1 to 39 of the cut log.
Baseline main 196a8bfd.

| Still view, 39 frames | camera cut changes | roots appearing | needle scale | needle refusals per frame | trees within 60 m in needles |
| --- | ---: | ---: | ---: | ---: | ---: |
| main | 918 | 56 | 8,791 to 40,376 px, rising 4% a frame | about 400 | 14 to 15 |
| main, `--taa 0` | 307 | 0 | the same | about 410 | 14 to 15 |
| unjittered selection | 306 | 0 | the same | about 420 | 14 to 15 |
| and the whole-tree needle step | 0 | 0 | 395 px, constant | 0 | 27 |

Two causes.

1. The forest selection, its seed depth and the root visibility test used the
   camera projection with the anti-aliasing jitter. Projected error and the
   occlusion test moved with the sub-pixel offset, so the cut followed the
   16-frame jitter sequence. They now use the projection without it; drawing
   and part wind keep the jittered one.
2. The step from voxels into needles is taken per tree, judged at the root
   bound's nearest point. `error_in` returns 1e30 once the bound reaches the
   camera plane, which holds for every tree within a root radius in depth,
   about ten at this spot. No needle scale could turn those down. At 4K they
   asked for more than the 2,097,152 needle clusters of the cap: about 400
   branch families were refused each frame, a different set each time (large
   voxel balls flickering inside the nearest crowns), and the needle scale
   climbed to its 1e5 limit, which took the needles off every tree behind
   them. The whole-tree step is now judged no nearer than the root's own
   radius (`tree_step`); closer than that each branch counts at its own
   distance, so the far side of a surrounding crown gives way first and the
   scale settles (1.93 M clusters booked, under the cap).

Open from the same capture: with grass the camera's voxel scale sits at
116 px (59.8k of 65,536 branch slots used), without grass at the 4 px floor
(18.9k slots). Grass cells take about two thirds of the branch slots at 4K.

Flight (2560 × 1440, the flight of
[forest flight frame times](2026-12-02-forest-flight-frame-times.md), frames
100 to 599), GPU ms median / p95 / p99 / worst: 11.6 / 19.9 / 23.4 / 24.7
before, 11.9 / 20.0 / 23.1 / 24.2 after: no change beyond run to run.

Checks: `cargo test --release -p render --lib foliage` 124 pass;
`-- --ignored --test-threads=1` 46 GPU fixtures pass.
