# Warp Humans: a mouth with teeth

22 December 2026. A talking face pulled its upper lip down with the jaw and
showed a skin-coloured sheet behind the lips. Now it has teeth, a tongue and a
dark inside, and only the lower half moves (guide in warp-humans.md).

- The sheet was the hm08 body's own mouth pocket: 734 triangles tagged as body
  skin, which hid the first teeth completely. They are out; the new
  parts are about 1,400 triangles on a close face.
- The lips' jaw weight was a ramp over height. The lips meet at a different
  height on every face, so the ramp always took part of the upper lip along.
  Distance over the skin to either rim decides it now.
- Closed, the lower rim dips in the middle under the peak of the upper lip.
  Dropped evenly, that dip read as a V. The dip now drops less, so the open
  lip is an arc.
- Walls and tongue at a wet roughness reflected the sky and came out blue;
  they are rough and dark instead.
- Upper teeth have to reach about 3.5 mm below the line of the lips to show
  in speech seen from slightly above.

The scalp's grey tint began right at the hairline and lay open as blotches
where longer hair leans away from it; the first centimetre is plain skin now.

Checked on eight faces, talking and closed, in human-lab at 1080p and 1440p on
lavapipe.

GPU time on Mancave (RTX), 53910c44 (beards, mouth, skin shadow filter, all
eight people with a full beard) against 8d1fa670, headless human-lab, median of
150 frames, two runs each, ms:

| view | frame | hair | shade |
| --- | --- | --- | --- |
| 1440p row of eight | 2.46 → 2.54 | 0.19 → 0.25 | 0.290 → 0.294 |
| 1440p face 1 | 2.56 → 2.66 | 0.30 → 0.36 | 0.320 → 0.331 |
| 1440p face 6 | 2.53 → 2.65 | 0.19 → 0.28 | 0.343 → 0.358 |
| 2160p row of eight | 4.68 → 4.80 | 0.26 → 0.35 | 0.632 → 0.639 |
| 2160p face 1 | 4.85 → 4.95 | 0.43 → 0.48 | 0.712 → 0.736 |
| 2160p face 6 | 4.80 → 4.95 | 0.21 → 0.32 | 0.762 → 0.793 |

Open: a thin gap in the hair at the crown of a short fringe, and lips that
part slightly at rest on some old faces.
