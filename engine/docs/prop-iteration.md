# Improving props from screenshots

Start with the view a player gets. Use one controlled comparison to decide
whether a change earns its cost. The [Ocean observatory](log/2026-12-14-observatory-lod.md)
is a worked example.

## Capture and diagnose

1. Save a frame at racing speed, a closer view and a distant view. Record
   the commit, seed, world, player count, resolution, quality, tick, camera
   position, target and vertical field of view. Match exposure and motion
   blur. Let temporal history settle after a camera cut. Keep the script.
2. Check the silhouette at thumbnail size. At full size look for intersecting
   parts, unsupported structures, repeated shapes and surfaces with no
   scale cues. Pick one issue that is visible from the playing camera.
3. For an AI paintover, give the image model the actual screenshot. Ask for
   one change while preserving the viewpoint, HUD, track, lighting and
   surrounding scene. Describe the real-time constraints. Keep the concept
   separate from evidence captured in Warp.

Example prompt for the Ocean station

> Keep this exact framing, terrain, water and HUD. Redesign only the station
> as a rounded research habitat with a recessed observation deck, warm
> consoles, enamel panels and one orange safety band. Use simple shapes
> that remain readable from the road. Return one game-style frame.

## Translate the concept into reusable parts

- Fix the outline first. Adjacent bands on a curved hull can share profile
  rings. This avoids intersections between a sphere and polygonal collars.
  Give the base contact with the terrain and reserve the full motion envelope.
- Use geometry for silhouette, recesses and parallax. Use a neutral repeating
  tile for seams, wear and fasteners. Map UVs around the surface and vary
  scale by part. Check poles, grazing angles, seams and mip shimmer.
- Cache shared finishes once per scene and meshes once per variant. Change
  paint with tint. Leave numbers and luminous strips independent of panel
  shading. The [airship](../../games/spaceracer/app/src/stage_mesh/airship.rs)
  and [station](../../games/spaceracer/app/src/stage_mesh/observatory.rs)
  reuse the same [tile generator](../../games/spaceracer/app/src/stage_mesh.rs)
  in different worlds. Generating a texture still uses upload time and GPU memory.
- Use emissive details where a visible highlight is enough. Add a local light
  only where illumination of nearby surfaces matters. Group rigid parts that
  share motion. Count material parts, clusters, instances and CPU updates
  separately. A shared mesh can still have multiple material parts.

## Check distance and cost

[ClusterMesh](../crates/render/src/cluster.rs) builds a hierarchy for the
standard clustered path. The [GPU selector](../crates/render/src/shaders/cull.wgsl)
compares projected errors with the view threshold. Different regions can
use different depths in one frame. Check the actual renderer path, especially
on mobile or when using a minimum renderer.

For a procedural prop, inspect the mesh just before upload. This diagnostic
uses the default geometry policy. Use the actual build policy if it differs.

```rust
let parts: Vec<_> = parts.iter().map(Primitive::part).collect();
let mesh = ClusterMesh::build(&parts);
eprintln!("leaf {} root {} levels {} clusters {}",
    mesh.leaf_triangles(), mesh.root_triangles(), mesh.levels, mesh.clusters.len());
```

- Inspect intermediate sizes as well as both endpoints. Count extra supports,
  antennas, lights and shadow casters separately. Recheck the outline,
  windows and glowing features in motion, including split screen.
- If small parts survive too long, try a simpler silhouette with fewer radial
  segments and baked window strips. For a generated replacement use
  `with_coarse` or `with_coarse_hierarchy`. The latter retains subsequent
  simplification of the replacement. Calibrate the mesh-space error against
  matched images before shipping. Keep the original bounds and pivot.
- For authored GLB levels, run the [pixel gate](../crates/assets/examples/lod_gate.rs)
  from the repository root. It compares four views over a size ladder.
  Procedural Rust geometry needs its own matched captures or an export first.

```sh
cargo run --release -p assets --example lod_gate -- LOD0.glb LOD1.glb --out build/lod-review
```

Finally compare steady CPU and GPU times with the prop enabled and disabled
on the target device. Hold resolution and adaptive quality fixed. Exclude
loading and screenshot readback. Record the machine, build, scene, repetitions,
visible copies, shadow cost and any unmeasured items in the [log](log/README.md).
Keep a before/after pair at the same camera and a short fly-by for review.
