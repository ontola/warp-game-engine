# GPU cost of grass contact in Sideways

On 29 November 2026, the daylight grass contact shader added **0.036 ms** to median terrain shading in 1080p solo and **0.212 ms** with four players sharing one 4K output. The two independent pair deltas were +0.036/+0.036 ms in solo and +0.200/+0.223 ms in four-player. The test used Sideways commit `49183a806698e82fd1766dcf5cb94a11b52329f7` on Mancave, Windows, with an NVIDIA GeForce RTX 5070 Ti, Vulkan and NVIDIA driver 621.24. [Daylight contact shader](2026-11-29-sideways-grass-contact.md)

## GPU timestamps

Each cell gives the mean of the two run medians or the two run p95s for that setting, in milliseconds. The paired delta is scene minus off. Opaque shading includes the terrain pass.

| Output | Timed work | Median off | Median scene | Paired delta | p95 off | p95 scene |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Solo 1920×1080 | Terrain shading | 0.771 | 0.807 | +0.036 | 0.971 | 0.921 |
| | All opaque shading | 1.582 | 1.539 | −0.043 | 1.751 | 1.755 |
| | Sum of instrumented passes | 8.057 | 7.840 | −0.216 | 10.296 | 10.015 |
| Four views, 3840×2160 | Terrain shading | 3.309 | 3.521 | +0.212 | 3.616 | 3.684 |
| | All opaque shading | 6.788 | 7.040 | +0.252 | 7.204 | 7.356 |
| | Sum of instrumented passes | 22.651 | 23.043 | +0.392 | 32.235 | 33.371 |

The two four-player total deltas were +0.446 and +0.337 ms. Solo totals instead fell by 0.065 and 0.368 ms while the terrain pass grew in both pairs. The variation in the other passes exceeds the solo contact cost. The held pose measures GPU work with shadow caches invalidated every frame. A moving rally stage can have different terrain coverage, visibility and shadow-cache behaviour.

## Reproduction

Build the release `sideways` executable at the measured commit. Start each headless run with `SIDEWAYS_PROCEDURAL_GRASS=field` and `SIDEWAYS_MEADOW_PROFILE=windswept`. Run `sideways gpu-run --jobs jobs.toml --out <run-directory>` four times with `KERN_MEADOW_CONTACT_AO` set to `0`, `scene`, `scene`, `0` in that order. The scene enabled strength 0.60 and the diffuse-sun footprint. Each run used the same executable, terrain, 40-blade tufts, camera poses and geometry counts.

The two `stage-frame` jobs used seed 4242, a 1 km stage, `at=300`, `frames=400`, clear weather and wind strength 0.3 held at 4 s. Use native reconstruction and TAA, one 1920×1080 camera for solo or four 1916×1076 views tiled in 3840×2160. Retain TAA history across 12 warmup and 30 measured frames per layout per run. Take per-frame timestamps from `results.json`, using the `measured` phase and nearest-rank p95. Initialization, simulation, pixel readback and presentation fall outside the reported GPU times. The fixture, controller, raw samples, image pairs and analysis are in `C:/dev/perf/2026-11-29-sideways-contact-timing/` on Mancave.

## Image check

The solo bank at (1460, 0), 440×320 pixels, repeated exactly within each setting. Across settings, 45,871 of its 140,800 pixels changed by at least four encoded RGB values in one channel. The median pixel darkened by 0.43 out of 255 in encoded luma. The 90th percentile darkened by 9.14, consistent with a localized effect under the grass. Across the complete outputs, 86,415 solo pixels and 349,138 four-player pixels exceeded the same four-value channel threshold and repeated exactly. Both configurations recorded the full `shade terrain` pass.
