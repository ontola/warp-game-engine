# Small plants in the meadow, 22 December 2026

Mancave, optimized dev profile, `terrain_fly` arboretum. Compare the
distance function at `50e29c92` with the instance transforms in this
commit. The measurement is on the CPU. It does not include rendering,
occlusion by the grass or terrain, or time spent in the placement worker.

## Meadow approach

Use the [rock approach](2026-12-22-rock-motion.md), Swiss seed 115,
summer, mixed planting at 70%. Start at x 1393.572, z −1549.1415.
Advance 180 ticks at 60 Hz with yaw −106°, pitch −6.8° and 14 m/s.
At every tick, evaluate the old 17 to 30 m taper on the same accepted
sites, including its 0.035 cutoff. Divide each rendered vertical
scale by the site's summer scale. Count fractions at least 0.99999
inside the horizontal angle of a 1600 × 842 view at 60° vertical FOV.

| Mean per tick within the horizontal angle | Reference | Revised |
| --- | ---: | ---: |
| Full-size shrubs | 7.55 | 49.10 |
| Full-size flower patches | 5.47 | 30.56 |

Across all tracked sites, the largest one-tick scale change as a
fraction of full size fell from 9.35% to 2.17%. The first attempt
only widened and staggered the bands. The 0.035 cutoff still removed
shrubs at nearly 8% of their full size, making the largest change 8.54%.
With the cutoff at 0.005 the change is limited by the taper itself on
this route. Regression tests cover the last step, both plant types
past 30 m and the same plants across a patch swap.

## Placement

A synchronous trial with a 10 m margin took a median 6.21 ms for
15 placements 11 m apart along +X from the same start. The final
implementation starts sampling in the background after 8 m with
a 16 m margin. During the approach, with 16 ms sleeps between calls,
five disc swaps completed. Across the 179 calls after initial placement
`Understory::bind` took 45 µs median, 118 µs p95 and 282 µs maximum
on the calling thread. Initial placement and jumps outside the
margin still pay for synchronous sampling. All 16 example tests passed.
