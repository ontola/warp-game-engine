# Terrain relief and forest transitions in flight, 23 December 2026

Mancave, Ryzen 5900X, RTX 5070 Ti. Compared 2a0eb8e2 with b6690d40.
Optimized dev build of `terrain_fly`, one 1280 × 720 headless view, native
resolution, one sample, no TAA, no meadow, zero wind, no HUD. Normal
lighting and high vegetation quality. The final executable precedes a
log label, comment and equivalent error handling cleanup in the commit.

## What changed on screen

The Swiss test flight used seed 115, camera [1393.572, 210, -1549.141]
via `--from`, yaw −106°, pitch −18.9076°. The short 420 m tree radius
brings the transition close enough to inspect. Use `--speed 60 --fly 231`
with `--fly-yaws` set to 231 copies of −1.850049 separated by commas.
Both runs swapped their loaded population between frames 158 and 159.
On the old route entire stands changed brightness together. With the
camera controlling coverage the swap was visually much less prominent.

Count pixels with a luminance change greater than 25 levels between
successive 8-bit PNGs, using Pillow L in rows 190 through 424, full
width. This strip covers the transition. Motion itself changes pixels,
so compare the swap against adjacent frames and the same route.

| Version | Frame 158 | Frame 159 | Frame 160 | Median over 120–200 | Maximum |
|---|---:|---:|---:|---:|---:|
| 2a0eb8e2 | 6,163 | 23,662 | 12,612 | 8,695 | 23,662 |
| b6690d40 | 6,957 | 7,129 | 7,080 | 7,129 | 9,538 |

With the same starting camera held still, the narrow hedge mask cut
straight dark lines across the ground. Evaluating growth at the trunk
after rejecting projected misses broke those lines into individual trees
and shadows. On the alpine ridge, forest above the local elevation limit
disappeared. The rock material follows inclined strata on steep faces.
The jungle shot shows a tapered banana leaf and space around trunks.

## GPU cost

Last 120 samples of `covered_ms` from `--fly-times` with a final shot,
excluding startup, readback and the per-frame PNG sequence. These are
GPU times. The flight uses 161 frames except for the jungle's 221.

| Scene and `--at` | Baseline median / p95 ms | Candidate median / p95 ms |
|---|---:|---:|
| Alpine 3, −21,−116,60,0.4,0, no trees, 40 m/s | 1.729 / 2.088 | 1.711 / 2.078 |
| Alpine 3, 3280,−860,400,0,−0.42, stationary, 250 m | 3.671 / 4.090 | 3.435 / 3.683 |
| Swiss 115, 1393.572,−1549.141,120,−1.850049,−0.33, 35 m/s, 2500 m | 4.716 / 5.517 | 5.174 / 6.966 |
| Swiss 115, stationary at the flight start via `--from`, 420 m | 3.694 / 4.165 | 4.197 / 4.703 |
| Jungle 1, 0,0,1.7,4.71,0.05, grown, stationary | 12.991 / 14.839 | 12.602 / 14.352 |

The Swiss moving repeat was 5.192 / 7.096. The jungle measurement
overlapping a workspace build was 14.134 / 17.929, so the table uses
the idle rerun. The projected forest costs more in the Swiss shots.
The short radius is a stress case for the projected area. Species
mixtures, coverage and lighting are still approximations at distance.
The measurements do not establish performance on low-end hardware.

Duplicating capacity for the entire buffered jungle exhausted the
19-bit owner space. Bounding spare slots let the scene start with
198,777 active roots, 264,313 reserved and 65,536 branch slots.
The larger scene rebuild when crossing from bare ground into a valley
was not timed. Very fast movement can still outrun the streaming guard.

Workspace check passed. The focused render suite passed 75 tests with
two ignored. The GPU root fallback test passed separately. All 18
Terrain Fly tests passed.
