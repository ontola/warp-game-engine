# Chopper Duo's headset frame: card forest, cockpit displays, hitches

Machine: Mancave (RTX 5070 Ti), `rotorwash --vr-bench`, headless, 1822x1962 an
eye, native reconstruction, two eyes, commit 5dce5d394. GPU and CPU are p50/p95
ms, warmup left out. 90 frames a second is 11.1 ms.

| Scene | GPU, forest voxels | GPU, cards | CPU p50, voxels to cards |
| --- | --- | --- | --- |
| Low over the forest | 13.0/15.5 | 8.3/9.9 | 5.1 to 2.9 |
| On the pad | 11.9/13.9 | 8.5/9.0 | 4.3 to 2.7 |
| Camp, gunner's medium zoom | 14.2/16.2 | 7.3/7.6 | 5.8 to 4.3 |

`KERN_FOREST_CARDS=1` also takes video memory from about 10 to 6.5 GB.
`KERN_COMPACT_MIRROR=1` costs 0.1 to 0.2 ms. Largest passes with cards (low,
pad, camp): shade 3.1, 2.1, 3.6; shadow raster 1.4, 2.9, 1.1.

A mission flown by the computer (27000 frames, 300 s): GPU 7.3/10.7, at most
13.2, over 11.1 in 2.9 % of the frames; CPU 4.3/6.5, at most 252. Turning the
head or zooming rebuilds no ground (detail factor 1.00 throughout).

## What made frames long

- **The computer pilot, 50 ms.** It weighed 145 places to hold at in one tick,
  some fifty heights each. Now one place a tick (`crew::HoldSearch`).
- **Cockpit displays, 1.2 ms on average, 3.2 at p95.** Seven displays took turns on one
  `HudRenderer` and used the same text ids, so every turn shaped the text again.
  They have their own ids now, `HudRenderer::keep_text` keeps them, and a
  display whose list has not changed (`HudDrawList::fingerprint`) is not drawn.
- **The glyph atlas.** glyphon starts at 256 pixels, throws out letters when
  full and rasterizes them again without a cache; when it does grow, it does
  that for every letter it holds. Replaying the displays of a mission in the
  cloud showed 6 to 11 ms again and again with nothing reshaped, and none of
  it with an atlas that starts at 1024, for every HUD. Very likely also the one
  frame of 247 ms in the display code, but that was not measured again yet.
