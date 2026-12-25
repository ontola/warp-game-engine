# Hexstead: more detail for less GPU time, 25 December

Branch `claude/hexstead-night-look` at 58bb549d against main, the same engine
build for both, on an RTX 5070 Ti (Mancave). Headless, native resolution, one
player, two runs each, the island right after the start with nobody playing.
Storm, lightning and a full board are not covered.

| GPU, p50 | main | branch |
| --- | ---: | ---: |
| 1440p, whole frame | 3.50 ms | 3.40 ms |
| 4K, whole frame | 7.73 ms | 7.50 ms |
| 4K, shade surface | 1.24 ms | 1.02 ms |
| 4K, shade / shade terms / sssr resolve | 2.18 / 0.81 / 1.51 ms | the same |

p99 at 4K is 7.54 to 7.69 ms. CPU tick 0.51 ms, was 0.56.

- **What helped**: the ground shader used to work out rock and cart track for
  every pixel; now only the materials a pixel shows. That paid for the new
  houses, rock relief, stone and tiles, with 0.2 ms left over.
- **What did not**: an early return in the resolve of `sssr.wgsl` where none
  of a pixel's eight rays hit (open water under the sky). The picture was the
  same bit for bit on lavapipe, but no gain in the resolve was measured, so it
  was left out. Reflections on the sea stay 20% of the frame at 4K, the next
  thing to look at.
- **A stall found on the way**: spare meshes were shared by size. A sheep with
  as many faces as a road took a road's spare, and a later road made a new
  mesh mid-game. Meshes reserved by number now have a pool of their own.
