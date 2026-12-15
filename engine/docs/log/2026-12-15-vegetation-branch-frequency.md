# Branch frequencies in Lido Gardens, 15 December 2026

Mancave, Windows, NVIDIA GeForce RTX 5070 Ti, optimized dev build.
Compare the renderer at `adf03c71`, with the [branch rig](2026-12-15-vegetation-branch-rig.md)
from `05e87e0f`, to the same rig with two frequencies per joint.
Use the same street oak, seed 1948, planted scale, orientation and
wind strength 0.35. Neither root shear nor blade response changed.

## Joint motion

Start at tick 129. Use `WindState::sample_tree_branch` with no camera fade.
For each joint, remove its parent's rotation, project the resulting rotation
vector onto the joint axis and round to 0.00001 radian. Record the twelve
joint angles and projected root shear 20 times a second for 120 seconds.
Find each joint's strongest frequency by Fourier projection over the loop.
All twelve peaked at 9 cycles per loop before the change. The new peaks
cover ten rates from 11 to 21 cycles (0.092 to 0.175 Hz). The two root
shear traces match at all 2,400 samples.

| Measure over the complete loop | Shared dominant rate | Per-joint rates |
| --- | ---: | ---: |
| Median absolute correlation over 66 pairs | 0.756 | 0.002 |
| Largest absolute correlation | 0.959 | 0.671 |
| RMS joint angle | 0.852° | 0.842° |
| RMS angular speed from successive samples | 0.470°/s | 0.690°/s |

The speed includes the quantized gust amplitude. Branches reverse more
often while keeping a similar angular excursion.

For the first eight seconds, also sample ring centres at 60 Hz. Subtract
the base, undo the parent's rotation and measure signed tip travel in
each branch's own bending plane. Of 66 pairs, 42 had absolute Pearson
correlation at least 0.8 before the change and eight afterwards. For
the seven main limbs alone this fell from 13 of 21 pairs to one. Brief
coincidences remain possible as branches pass through the same phase.

## Checks

The equal-limb regression uses 12 phases at each of two plantings over
a full loop, across four reach and stiffness combinations. The shared
GPU forest pose test covers the cached and serial paths. The card wind
fixture checks a second-level branch against the CPU sampler.

For the in-game check repeat the linked one-player Lido Gardens script
at 14:00, clouds off, native 1280 × 720, default temporal reconstruction,
120 frames at 60 Hz per view. Compare the prior H.264 recording and
the new PNG sequence. The bark-aligned silhouette peak remained 2.5 Hz
at 26°, 58° and 12°. In the 12° view the earlier tracking strip missed
the wood. Centre it from (686, 505) to (836, 449) with a 10 px half-width
in both sequences. Median normalized correlation was 0.81 and 0.86.
The median local leaf residual over 50 ms was 1.134 and 1.130 px.
