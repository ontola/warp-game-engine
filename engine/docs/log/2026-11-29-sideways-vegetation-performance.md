# Shared grown trees on a Sideways rally stage

29 November 2026. Experiment on branch `codex/sideways-vegetation-performance`, based on `f92bea83`. Mancave, RTX 5070 Ti, NVIDIA 621.24, Vulkan, Windows release build. The reference is the native game's textured evergreen forest.

## Moving four-player comparison

[The deterministic chase](../../../games/sideways/scenarios/forest-chase.toml) drives four player cars on a two-kilometre clear stage with seed 4242. The cameras follow the cars. The scene contains 32,800 trees in the route chunks and 225,831 in the background before the normal play density settings. All runs use the saved Sideways vegetation settings. The four players finished at identical positions. The run advances one tick per rendered frame starting at tick 3600. Of 180 frames, the first 45 warm up and the final capture is excluded, leaving 134.

The timings below measure the interval between the first and last GPU timestamps. They exclude CPU time and presentation. Native 4K is one 3840 Ã— 2160 output with four 1916 Ã— 1076 views. Temporal Performance draws each view at 958 Ã— 538 and reconstructs it to 1916 Ã— 1076. The gaps between viewports are part of the output.

| Forest | Native GPU p50 / p95 (ms) | Temporal Performance GPU p50 / p95 (ms) |
| --- | ---: | ---: |
| Reference | 17.46 / 20.05 | 10.41 / 12.85 |
| `grown-low`, opaque crown throughout | 15.23 / 16.59 | 8.14 / 9.29 |
| `grown`, open roadside sprays | 18.08 / 19.34 | 9.38 / 10.31 |

With four players at 1920 × 1080 output, each native view is 958 × 538. Temporal Quality draws each at 639 × 359. These runs use the same moving route and 134 measured GPU intervals.

| Forest | 1080p native p50 / p95 (ms) | 1080p Temporal Quality p50 / p95 (ms) | Temporal Quality frames within 8.33 ms |
| --- | ---: | ---: | ---: |
| Reference | 8.95 / 11.30 | 7.37 / 9.81 | 113 / 134 |
| `grown-low` | 7.78 / 9.05 | 6.66 / 7.81 | 129 / 134 |
| `grown` | 8.54 / 9.41 | 7.10 / 8.08 | 129 / 134 |

The opaque version met the 8.33 ms budget on 100 of 134 frames with reconstruction. The reference met it on zero. In the close roadside view the closed foliage clusters produce large flat green faces.

Run from the repository root with a release build. Choose the tree source with `SIDEWAYS_TREE_SPECIES` and give each run a fresh output directory.

```powershell
$env:SIDEWAYS_TREE_SPECIES = "grown"
python engine/tools/run-frame-scenario.py games/sideways/scenarios/forest-chase.toml --exe target/release/sideways.exe --out build/forest-chase-grown --hidden --wind 0.3
```

## Fixed camera and forest extent

The offscreen `gpu-run` stage-frame job uses the same seed on a one-kilometre stage, starting the cars at 300 metres and advancing 399 simulation steps (`frames=400`). Weather is clear, wind is 0.3, wind time is 4.0, native TAA is enabled and shadows are invalidated each frame. These jobs set `SIDEWAYS_RENDER_BASELINE=authored`, `SIDEWAYS_PROCEDURAL_GRASS=field` and `SIDEWAYS_MEADOW_PROFILE=windswept`. Each result sums instrumented passes for 30 frames after 12 warmup frames and excludes synchronous pixel readback. The full moving interval above is a different measurement.

| Forest | Solo 1920 Ã— 1080 p50 / p95 (ms) | Four views 3840 Ã— 2160 p50 / p95 (ms) | Four-view camera / shadow triangles |
| --- | ---: | ---: | ---: |
| Reference | 7.66 / 10.27 | 22.23 / 32.19 | 16.51M / 20.06M |
| `grown-low`, opaque crown throughout | 5.05 / 5.84 | 15.87 / 18.97 | 5.86M / 6.67M |
| `grown`, open roadside sprays | 5.95 / 7.00 | 19.65 / 22.65 | 7.75M / 8.22M |

The reference and grown versions both place 20,658 local and 177,121 background trees with a 1,152 m background radius. In a second series the four-view medians were 22.28 and 15.75 ms respectively. The legacy `mixed` path leaves out the background terrain extension and its trees, so it is unsuitable for a like-for-like benchmark.

To check whether a faster forest has simply disappeared, hide the trees in the colour pass with `KERN_DIAGNOSTIC_HIDE=trees` and retain shadows. For each source, compare its own images from the same fixed camera. Count pixels whose largest absolute 8-bit RGB difference exceeds 12. Across the four views this gave 12.87% for the reference and 16.09% for the fully opaque grown forest and 15.11% for the open version. This measures visible colour contribution, including effects on surfaces behind the trees. It does not measure silhouette fidelity.

## Representation and checks

Each species is grown once at stage creation. The scene uses one cluster hierarchy per species for all placements. The lower two tiers budget 720 and 96 triangles and produce 718 and 89 triangles per specimen on this seed. The `grown` route adds a folded cutout spray tier. The renderer chooses it by projected size per view. The spruce and pine textures come from their needle geometry. Birch and broadleaf produce identical texture bytes from their shared leaf template. The final integration shares their GPU texture layer as well. The 1,536-triangle timing build uploaded the identical broadleaf layer twice. The benchmark makes no claim of a speedup from that last deduplication. Tree selection and geometry reuse the same growth source at every distance. The trees are static and the existing trunk collisions stay attached to their placements.

The retained open version allows 1,536 near triangles and uses 1,534 on each specimen. At the two-pixel geometry setting the handoff to opaque crowns is around 220 projected pixels in height. A trial with a 768-triangle limit overlapped an unrelated game using 42% of the GPU's 3D engine. Its timings are excluded. The branch retains the verified 1,536-triangle setting. The largest change from the opaque option was time spent shading and drawing shadows. Keeping fine sprays near the road also removed a conspicuous flat face and its shadow from the right side of the fixed camera.

Two additional experiments on the opaque option were discarded. Combining nine linear sun-shadow comparisons into four almost identical filtered samples gave a 4K reconstructed p50/p95 of 8.20/9.53 ms. Increasing `KERN_SHADOW_DISTANCE_LOD` from 1 to 2 reduced shadow raster time but raised the full moving interval's p95 to 9.60 ms.

The 25 focused Sideways tests cover mode selection, native and distant placement, source dimensions and material cuts. Four engine tests cover the shared cook, open masks, deterministic geometry, triangle budgets and transitions between hierarchies. Recooking the six retained Warp Theft Auto asset outputs produced byte-identical files. The experiment uses the native renderer; the separate Sideways web scene and physical phone performance were outside this measurement.
