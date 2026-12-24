# Downhill Rush made realistic, 24 December

Branch `claude/project-thread-edow8k`, cloud container (4 CPUs, lavapipe
software Vulkan, no GPU timing).

## What changed

- Trees: the low-poly cones became the Warp Vegetation card trees
  (spruce, pine, birch, broadleaf), one glTF per form pointing into the
  shared glb, pooled per chunk. Autumn broadleaves use recoloured leaf
  pictures (gold, orange, red).
- Boulders and ferns: Poly Haven scans (CC0, shipped with Sideways)
  decimated to 2,400 triangles with `bpy` from pip. The rock scan is a
  brown sandstone and read ochre in sun; its albedo is greyed at bake time.
- Ground: five materials (grass, soil with pebbles, rock with loose stones
  and cracked faces, snow, forest floor) blended by height from per-vertex
  weights, bump from three samples of the blend. Pebbles first read as
  dents (dark rim inside the stone); a dark rim outside it, in the dirt,
  makes them sit on top.
- Riders: Warp Humans in a new `cycle` pose (`humans/cycle.rs`): pelvis,
  chest, hands and feet targets from the bike every tick. Bug found in the
  first version: each joint is posed on its own, so the foot stayed at
  rest while the calf moved (a long stretched shoe). Wrist joints were
  measured on their targets to within 3 cm.
- Hikers and people watching (start, finish, big jumps) are Warp Humans.
- Light: sun from 58 to 44 degrees, a light vignette; dark clear water;
  snow palette darker (it washed out) with wind ridges; frosted ice.

## Not done / measured

- Switching landscape rebuilds the renderer synchronously, also on main
  (3.9 s there, 7 s with the new models, both on lavapipe). It happens
  behind the title card but is a freeze under the never-freeze rule.
- No Mancave GPU timing yet. Each rider is now a Warp Human (8 riders,
  8 hikers, 18 people watching at most).
- Sheep, flowers, grass tufts and the wooden kickers are still low poly.
