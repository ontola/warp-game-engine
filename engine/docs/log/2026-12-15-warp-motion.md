# Warp Motion on Mancave, 15 December 2026

Source is the commit containing this note, based on `6bee572c`. Windows,
GeForce RTX 5070 Ti, Vulkan, optimized dev build. Reproduce from the root
with `cargo run --locked -p warp --example motion_lab`. Scene is
[Motion Lab](../../../games/motion-lab) with the same 1,000 GPU walkers in
all five views. One native 1280 × 720 headless view, default TAA, 1× sampling.
One simulation tick at 60 Hz feeds two renders at alpha 0.5 and 1.

Each view excludes 12 warmup ticks and renders, shader compilation, startup
and readback. CPU is the median wall time of 90 whole game ticks, including
Luau, movement, animation and scene updates. GPU is the median union of the
timestamped render intervals. The async profiler returns the completed samples
available within the 180 renders. Timing does not include presentation.

| Subject | CPU tick (ms) | GPU coverage (ms) | GPU samples |
| --- | ---: | ---: | ---: |
| Spider crossing rock shelves | 0.439 | 1.083 | 179 |
| Survey walker on steps | 0.303 | 1.053 | 179 |
| Runner | 0.100 | 1.064 | 179 |
| Swarm at eye level | 0.082 | 1.311 | 179 |
| Swarm from above | 0.076 | 1.102 | 179 |

The median timestamp interval for the swarm compute pass alone was
0.001024 to 0.001120 ms across views. Treat that as a very short, quantized interval.
It covers writing 17,000 transforms. Culling, shadows, geometry and shading
are separate passes included in GPU coverage. These numbers measure the
demo on one desktop GPU. No 4K, four-view or mobile extrapolation.

## Swing height

`python engine/crates/body/tools/fit_clearance.py` fits four coefficients
from 12,000 synthetic profiles. With seed 3051 and 3,000 held-out profiles,
the raw five-sample maximum gives 2.883 cm RMSE and the fitted estimate
gives 2.090 cm against a dense interior scan capped at 45 cm. This metric
only tests the clearance estimate before the rig's minimum lift, IK reach
limits and per-tick terrain checks. Both demo walkers opt in. The rest of
the motion system works without learned coefficients.
