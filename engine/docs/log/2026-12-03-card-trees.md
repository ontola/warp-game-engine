# Card tier for baked trees, 3 to 4 December

Question from Joep: should vegetation have a cheap option that bakes to
simple shapes and paper-thin textures, for low-end hardware and very high
frame rates, and can it stay close to the grown trees? The closed-surface
tiers of `bake_woodland_tree` read as cartoon blobs.

Machine: Mancave (Windows, RTX), CPU only: every picture and number below
comes from the software rasterizer in `examples/woodland/cards.rs`, not from
the engine. Commits da77f37d to adfb4d41, on main through the squash merge
ba932408.

## What was built

Foliage grouped along the limbs, two crossed quads per group, each textured
with the group's own needles drawn square on. Guide:
[vegetation architecture](../vegetation-architecture.md#baking-species-for-a-fixed-forest).

## Measurements

Jeffrey pine, seed 18, age 14, 10 m. The grown tree has 205,432 triangles.
"Cover" is the share of the picture the tree covers, as a fraction of the
grown tree's, from a camera 15.5 m away (far), 6.2 m (mid) and 2.2 m from a
low bough (close).

| Variant | Triangles | Texel | Far | Mid | Close |
| --- | --- | --- | --- | --- | --- |
| Cards, every group its own texture, 2048 atlas | 850 | 13.0 mm | 92% | 95% | 96% |
| Cards, 16 shared pairs, 2048 atlas | 850 | 4.2 mm | 96% | 99% | 93% |
| Cards, 8 shared pairs, 1024 atlas | 113 | 11.3 mm | 97% | 102% | 93% |
| Closed sprays (standard tier) | 850 | none | 140% | 132% | 127% |
| Closed crown surfaces (phone tier) | 113 | none | 141% | 136% | 113% |

Other species at their game budgets, far view, cards and closed tier against
the grown tree: spruce 92% and 109%, birch 92% and 113%, broadleaf 94% and
113%, willow 92% and 111%, juniper 93% and 127%, shrub 90% and 126%, dwarf
birch 92% and 130%, desert shrub 87% and 214%.

## What was tried and changed

- Card bounds from the first vertex of each triangle clipped the needles;
  bounds use every vertex.
- Shared textures with frames from the principal axes alone planted twigs
  at wrong angles in the groups that wore them. Leaving twigs out lost the
  thin side limbs from far. Now the first axis follows the group's twigs and
  only twigs within about 25 degrees of it are baked.
- Normals are stored in the card's frame and mirrored when a card is seen
  from behind (preview only).

## In Warp Theft Auto, 4 December

`bake_forest.py --cards` replaced the forest stand, trail copse and street
tree models. A headless `warp script` capture in Mariner Wood shows the
trees textured and casting shadows. The first start after the bake rebuilt
the texture cache (scene build 94 s, then 13 s). Joep played it from the
worktree build.

## Open

- GPU cost in the engine against the closed tiers and against the voxel
  forest: not measured, a game was running on the machine each time.
- With the camera inside a crown the dithered coverage is blobby and dark.
- No wind.
- Up close a shared twig can lie beside the real limb; broadleaf has a gap
  next to the trunk, spruce one floating tuft.
- The preview frames shrubs too tightly (distance scales with height).
