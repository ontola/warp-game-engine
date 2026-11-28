# Port Meridian street fleet

On 2026-11-28, the fleet change was tested on Mancave (Windows, NVIDIA RTX 5070 Ti), on top of `cb2b4796`. The scene used the regular Warp Theft Auto city, seed 1948.

The handling fixture starts the actual parked cars on three parallel lanes on level tarmac. It holds full throttle for six seconds, then applies 0.27 steering and 0.30 throttle for 0.75 seconds. Two cold city starts produced the same speed, yaw and final position to the six decimal places recorded by the fixture. These are acceleration measurements in the game.

| Starter | Drive | Speed after 6 s | Yaw after steering |
| --- | --- | ---: | ---: |
| Toyama Sedan | Front | 96.8 km/h | -0.2284 rad |
| Comet Sport | Rear | 122.8 km/h | -0.2217 rad |
| Harbor Wagon | All, 65% front | 83.3 km/h | -0.2553 rad |

Reproduce the run with `cargo test --locked -p warp --test theft_auto street_fleet_models_have_distinct_repeatable_handling -- --nocapture`. The audio fixture `street_engines_keep_distinct_tones_at_the_same_rpm_and_load` renders the three exhaust graphs under the same inputs and compares their harmonic spectra.

The first body prototypes had near-identical flat fascias and thin window surrounds. The shipped coupe and estate use Innerscene's CC0 sources, with separate material groups, interior fittings and detachable panels. The original GLBs stay in the offline cook. [Source models and licences](../../../games/warp-theft-auto/assets/cars/CREDITS.md)

The three starter cars were captured at 1280 by 720 in one viewport on the same street. Only the first parked Toyama keeps its gold alloy. The other sedans and the Comet use the silver multi-spoke finish. The Harbor uses a separate five-spoke wheel with a taller sidewall. Four mounted wheels, loose wheels and scorched wheels share its 35,976-byte geometry buffer.

![The three starter cars and their wheels in Warp Theft Auto](../images/wta-street-fleet.jpg)

The Comet body has 12,854 triangles and a 360,868-byte shared buffer. The Harbor body has 13,647 triangles and a 399,036-byte shared buffer. Each set of paint and wreck descriptors references its corresponding body buffer. The Sideways headless shot used the same coupe body and silver rims, in one 960 by 540 view. These captures verify presentation. Frame times on phones were not measured.
