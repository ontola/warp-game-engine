# Rally ford and Port Meridian water, 24 December 2026

Tested `abc51523` on Mancave (Windows, RTX 5070 Ti, optimized dev builds).
These are headless correctness checks. They do not measure steady frame time.

## Sideways

Drove seed 1 from the start of the 1 km stage through the ford around 480 m.
The packaged executable rendered three views at native 1600 × 900.

| Requested frames | Simulation tick | Camera yaw | TAA samples | Wake segments |
| --- | --- | --- | --- | --- |
| 3165 | 3164 | 118° | 12 | 2 |
| 3169 | 3168 | 61° | 12 | 2 |
| 3171 | 3170 | 89° | Off, one frame | 4 |

The foam trailed the wheels through the shallow crossing. Rocks upstream
broke the flow outside the driving line. The front wheel clipped the arch
under compression in the last two views. The 12 landmark and wheel tests
passed, including the four-car race digest and recovery check.

## Donut Patrol

The Collateral Damage campaign was in a separate checkout at `daa4d60a`.
The main runtime could not render all its character poses. A script could
report success while a failed hook appeared in the HUD. For the playable
test, applied the water changes to the campaign and its matching runtime,
leaving that branch untouched.

Ran two players on seed 1948, 1920 × 832 native split horizontally into
two 960 × 832 views, one render per capture. Advanced from the signed
second case to the third, verified the case index and aimed the cameras
at the East Docks rocks and the ferry. A scripted `fx.water` contact at
(194, −3.5, 85) after tick 92 made a ring at tick 101. By tick 161
the ring was gone and the breakers remained. All three frames showed
the campaign HUD without a hook error.

On main, 18 flight, Apache combat and mission tests passed, including
moving the ferry. The water clock test, five render checks and the cached
procedural water GPU test also passed.
