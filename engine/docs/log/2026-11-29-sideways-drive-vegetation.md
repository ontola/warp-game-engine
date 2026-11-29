# Sideways vegetation during a moving drive

On 29 November 2026 the Sideways worktree based on `d2967451481bc5d1e1a3fe76cb13967bedcd71ef` measured two experimental vegetation settings on Mancave (Windows, GeForce RTX 5070 Ti, Chrome WebGPU, 144 Hz display). A solo car held the throttle from a rolling start on stage seed 4242. The stage had 20,658 trees, 173 terrain chunks and two cars. Both settings used the windswept 40-blade grass and daylight soil contact at strength 0.60.

| Render size | Setting | Frame intervals | Median | p95 | Mean fps |
| --- | --- | ---: | ---: | ---: | ---: |
| 960×540 on 1280×720 | Reference trees, 80 m grass | 373 | 6.9 ms | 9.7 ms | 143.9 |
| 2560×1440 native | Reference trees, 80 m grass | 466 | 11.0 ms | 14.4 ms | 90.8 |
| 2560×1440 native | Four shared grown-low tree meshes, 48 m grass | 318 | 7.8 ms | 12.1 ms | 125.2 |

The harness counted time between WebGPU canvas texture acquisitions from 20 to 75 m past the starting position, using the first telemetry sample past each boundary. Initialization and cold shader compilation finished before throttle. The 540p reference reached the display refresh rate. Only the reference was measured at 540p.

At 1440p the entry positions were within one metre of each other. The cars then reached opposite verges. The reference finished 79.2 m along the stage at world x = +13.2 m and 15.9 km/h. The candidate finished at 80.0 m, x = −20.8 m and 98.1 km/h. The shorter frame intervals describe these two drives. The changing view and the simultaneous grass and tree changes preclude a separate cost estimate for either feature. Reference build `dev-20261129152432` and candidate `dev-20261129154743` used `?game=sideways&grass=windswept&render=1440&cloud=off&prewarm=off`, adding `&forest=grown-low` for the candidate. The driver script and raw interval reports are under `C:/dev/perf/2026-11-29-sideways-grass-web/`.

## Contact with the car

The native GPU test `meadow::wind_tests::windswept_gpu_vehicle_contact_keeps_roots_lays_tips_and_recovers` passed in 2.31 s. Eight compute cases exercised the production deformation shader with a 1.15 m contact radius. A unit-height blade bent 1.38 radians at full pressure and 0.69 at half pressure. The root stayed fixed, reverse travel reversed the bend, release restored the tip, and blades above or beside the sweep stayed upright. Current and previous positions agreed with the analytic positions to within 0.1 mm in every case. Normals stayed unit length and the culling flags matched expectations. Run serially on an idle adapter with `cargo test -p render --lib windswept_gpu_vehicle_contact_keeps_roots_lays_tips_and_recovers -- --ignored --test-threads=1`.

The moving-drive numbers cover game frame intervals. A separate fixed-camera Vulkan test isolated the cost of shading the ground under the grass. Its median terrain-pass deltas were +0.036 ms at solo 1080p and +0.212 ms with four views sharing 4K. [GPU timestamp fixture and per-run deltas](2026-11-29-sideways-grass-contact-timing.md)
