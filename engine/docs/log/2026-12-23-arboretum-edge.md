# Arboretum handover in F4 captures

23 December 2026, `9dd2b10c` against `f8d589cb`. Mancave, Windows,
Ryzen 9 5900X and RTX 5070 Ti, Vulkan. Both optimized dev builds used
the same cooked woodland set. The playtest shortcut pointed to the
22 December executable with native TAA enabled. The baseline here is
the more recent checkout with spatial crown filtering already included.

The Swiss 115 captures use the automatic desktop cut, 62% trees at
1100 m, 68% grass, 70% shrubs and wind 40. Reproduce the stationary
shots with `terrain_fly --arboretum --from CAPTURE.json --no-hud
--upscale native --taa 0 --size 2738x1440 --fly 70 --stationary
--fly-shot IMAGE.png --fly-times TIMES.json`. This is one visibility
sample and four coverage samples on windswept grass. TAA uses the
single-sample meadow. All images are headless.

## Grass and turning

In 1798034894321 measure Pillow L over columns 1120–1375 in successive
eight-row strips starting at 680 through 792. The brightest mean in
the handover region fell from 135 to 115 with TAA and from 117 to
112 without. A wider fade and
mean pigment keep a row of bright tips from outlining the draw radius.

Replay 1798034932792 at 1920 × 1010 with `--dump 36 DIR --dump-warm 70
--pan 12 --dump-every 3 --dump-cut CUT.jsonl` in place of the fly flags.
At frame 0, tree 10636 at 9.3 m had 64 source groups. Upon re-entry,
frames 25–28 initially had two coarse volumes and no source groups.
There were no missing pages. The branch pool was full. Giving very
close streamed crowns early access alongside retained branches kept
the same hard budget. Frames 25–28 had 63, 63, 63 and 64 source
groups on the new build and no coarse volumes for this tree.

## Terrain

1798034995071 shows the edge of the supplementary grove. The fixed
5.5 m grid and natural 8 m grid both feed the projected crowns and
their shadows. The projection in 1798035060855 is outside the grove.
The atlas keeps the lower direct-light term for these strip masks.
The separate recipe volume path retains half-chord lighting. Each
strip still needs terrain behind it. The two grids use 5,191,960 bytes
including occupancy and headers.

At 1798035131393 the extra high folds survive on the central crest.
The initial alpine summits dump flagged 439 of 360,199 vertices when
it inferred sample spacing from horizontally displaced cliff vertices.
Reading the build grid from each active slot gave zero mismatches at
the same tolerances with `--style alpine --seed 115 --only summits
--dump` (7351 patches, no overflow).

## GPU cost

Median covered GPU milliseconds over the last 35 timestamp samples of
each 70-frame run. Startup, readback and CPU time are excluded.

| Capture | Baseline | New |
| --- | ---: | ---: |
| 1798034894321 meadow | 21.01 | 22.42 |
| 1798034894321 meadow, TAA | 20.50 | 21.84 |
| 1798034995071 grove slope | 20.67 | 24.64 |
| 1798035060855 valley | 20.17 | 20.24 |
| 1798035131393 high ridge | 16.80 | 16.62 |

Scanning to the most distant twig of the broadest oak for all species
took 31.69 ms on the grove slope. Tapering the outermost tips at one
natural planting cell to either side of the ray reduced this to 24.64 ms.
The extra grid near the grove still costs time. These stationary shots
do not establish interactive frame rates or rule out other transition
artifacts during flight.
