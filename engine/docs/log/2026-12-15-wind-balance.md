# Branch and leaf movement in Lido Gardens, 15 December 2026

Mancave, Windows, NVIDIA GeForce RTX 5070 Ti. The reference is the
[previous wind capture](2026-12-15-individual-leaves.md) from `490050e7`.
The adjusted renderer is based on `11d8cff2`. Both runs used the same
baked oak and the same camera script, one player, seed 1948, 14:00,
clouds off and wind strength 0.35. The game now starts in the station.
The script places the player at (−92, 79) in Lido Gardens.

## Camera check

Native 1280 × 720, default temporal settings, optimized dev build,
one readback per tick at 60 Hz. Each view has 120 frames. The sequence
is the crown at 26°, play distance at 58° and detail at 12°. The crown
starts at tick 129. Allow 14 ticks and 12 stationary draws after each
subsequent change of lens.

Track the same diagonal strip of bark by normalized correlation with
the first reference frame. Measure the greatest separation of its
positions after taking medians in groups of ten frames. For the leaves,
estimate displacement of high-contrast shapes against sky using 14 × 14
grayscale Lucas–Kanade patches on a 16-pixel grid. Sample every fourth
frame. Subtract the median displacement of at least three neighbours
within 64 pixels. This measures local movement even when the branch
carries all the nearby leaves across the image.

| View | Bark span, px | Median local residual over 50 ms, px | Dominant silhouette rate, Hz |
| --- | ---: | ---: | ---: |
| Crown | 3.37 → 4.94 | 0.822 → 0.402 | 4.5 → 2.5 |
| Play distance | 0.93 → 2.95 | 0.406 → 0.188 | 4.5 → 2.5 |
| Detail | 2.53 → 15.96 | 1.626 → 1.116 | 4.5 → 2.5 |

Values run from the reference to the adjusted wind. The reference is
H.264 and the new capture is lossless. The spectrum uses bark-aligned
brightness changes at leaf edges in 0.5 Hz bins. Lighting, visibility
and compression affect these estimates. The two seconds sample only
part of the slowest sway cycle. The measurements describe movement in
the image, not physical tip travel or frame time.

## Wind checks

Bark template correlation stayed above 0.73 in the new frames.
Direction matters. In the crown view, travel perpendicular to the
diagonal branch fell from 2.62 to 1.15 pixels, even though its total
span increased. At play distance that perpendicular span rose from
0.39 to 1.23 pixels and in detail from 1.94 to 6.89 pixels. In the
encoded comparison, the new panel showed movement between all 119
successive frame pairs in each of the two normal-speed shots. The
last six seconds replay the detail at one-third speed.

The CPU fixture integrates the absolute lateral excursion of two live
joints over a 120-second loop sampled at 120 Hz. At strengths 0.30,
0.35 and 0.40, their excursions fall between 1.44 and 1.54 times the
linear response at the same rates. At full strength the joint limits
and the baked trees' storm response are unchanged.
