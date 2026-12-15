# Reading individual leaves in a breeze, 15 December 2026

Mancave, Windows, NVIDIA GeForce RTX 5070 Ti, optimized dev build
based on `cf53ab49`. Warp Theft Auto, seed 1948, one player, native
1280 × 720, default temporal settings, one readback per tick at 60 Hz.
The comparison uses the [same oak and camera in Lido Gardens](2026-12-15-leaf-pivots.md)
at wind strength 0.35. The previous comparison measured how little
a group moved as a unit. That could also reward a frozen crown.

## Individual motion

The projected standard oak had a median encoded blade length around
4.4 cm after fitting to street height. Compensating for the fit gives
9.9 cm in the oak map and 7.2 cm in the birch map, counting active
texels including the padded boundary. The oak and birch crowns look
a little fuller. The standard tiers keep their triangle counts. The
pine and spruce keep the same geometry and albedo, with more room for
motion at the edges of the mask. All 17 phone assets are byte-identical.
The shipped models reproduced with `games/bake_woodland.py --check`.

The GPU probe samples two equal-length blades with different phases
on one card. Over 60 intervals in one second the tip's peak offset was
48.3% of its radius. The RMS difference in the two tip offsets was
0.466 radii. The blade base and twig had zero local translation.
The whole card and the wood retain the same slow shear.

## Camera check

Use ticks 129–248 at FOV 26°, followed by 120 samples each at 58° and
12° after 14 settling ticks and 12 stationary draws at each stop.
The first view matches the right panel of the earlier clip. Crop
672 × 324 at (336, 156) and resample to 1008 × 486 with Lanczos.
Use the first 120 frames of the old H.264 panel at this same scale.

Estimate local motion on high-contrast shapes against sky with symmetric
Lucas–Kanade flow on 14 × 14 grayscale patches every 16 pixels. Subtract
the median displacement of at least three neighbouring patches within
48 pixels. Use 117 frame pairs per interval. Reject poorly conditioned
fits, large errors and jumps over five pixels.

| Local residual in comparison pixels | Previous | Individual swing and roll |
| --- | ---: | ---: |
| Median over 16.7 ms | 0.1374 | 0.5633 |
| Median over 50 ms | 0.2810 | 0.9182 |
| 90th percentile over 50 ms | 0.7358 | 2.6180 |

The one-frame fit retained 31,931 patches in the reference and 14,260
in the new view. The longer interval retained 30,446 and 1,954 respectively.
Larger changes often failed the correspondence test, especially at 50 ms.
These are image measurements of relative edge motion. Lighting, filtering,
compression on the reference and changes in blade size can all affect
the fitted displacement. The mask still represents only the frontmost
blade where leaves overlap.
