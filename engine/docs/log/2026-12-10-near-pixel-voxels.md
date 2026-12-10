# Near-pixel voxels for grown trees, 10 December

Joep, 10 December: "The voxels are not near pixel again. Should be small! Now
I see balls." Mancave (RTX 5070 Ti), `terrain_fly --seed 1 --style lowland
--at -21,-116,6,0.4,0 --size 2560x1440 --fly 300 --stationary`, grown forests
(`--oak-forest` and the others), high profile and `--profile low` with
`KERN_SIMPLE_LIGHTING=0`. Branch `claude/veg-realistic-trees`.

## What was measured

The camera error-cut scale (4 is about 1.5 px cells) stood at 34.5 in the oak
forest on the high profile, 11.7 for spruce, and at 160 to 860 on the low
profile (512 branch slots). The low profile drew every tree with 1.2 m cells.

## Causes

1. A group's voxel level held at most 128 bricks, sized for a recipe branch.
   A grown tree's groups are 5 to 20 m long: their finest level had 30 to
   120 cm cells, the whole tree's 1.2 m.
2. One camera scale served the branch slots and the camera splats. When the
   slots ran out it also picked coarser levels for every tree, which frees no
   slot.
3. Every level's error included the wind bound of its group (12 m for a grown
   tree). A finer level does not reduce that, so every tree in view asked for
   its finest level and for a split into limbs, far ones included.

## Changes

- `recipe_forest::grown_aggregate_config`: grown plants cook limbs down to
  15 cm and the whole plant down to 30 cm, six levels each. A voxel is 64
  bytes in the page cache; 7.5 cm for every group of eight oak ages did not
  fit 256 MiB and near trees fell back to their coarsest level.
- `vegetation_selection`: a level above the finest of its chain carries its
  cell error alone; the finest keeps cell plus wind bound. A group between
  the whole plant and its branches gets a chain only if its cells are finer
  than the chain above it.
- `foliage_refine.wgsl`: the camera has a level scale (state word 96) that
  follows the camera splats, and its cut scale follows the slots alone. A
  step to a finer level of the same group uses the level scale. A task past
  its seed jumps straight to the level its scale asks for.

## Numbers (median GPU ms, before / after)

| forest | high | low, full lighting |
| --- | --- | --- |
| oak | 13.13 / 21.07 | 7.91 / 12.59 |
| birch | 13.70 / 18.66 | 6.96 / 11.77 |
| spruce | 12.12 / 17.52 | 6.98 / 10.28 |
| biome (recipe trees) | 9.82 / 10.42 | 6.88 / 6.35 |

Oak, high: camera cut 34.5 to 4.0 (floor), level scale 21, stored splats
2.8M to 6.0M, branch slots 58,945 to 4,722, triangles 19.7M to 18.2M, trees
in triangles about 4 to 16. Low: slots 466 both, stored splats 0.11M to 6.2M.

The picture: no balls in either profile; mid and far trees are fine voxels.

## Open

- Cost. The picture now fills the splat budget where the slot limit kept it
  at a third. With wind off the oak forest costs 16.4 ms: with slots free,
  shadows split 750 to 1,100 trees into limbs that sway and redraw sun tiles
  every frame (shadow tile damage 0.2 to 2.5 ms, more in the clipmap).
- The low profile of `terrain_fly` keeps the 8.4M splat buffer of the high
  one; its tier says 4M.
- Oak at 15 cm limbs needs 384 MiB of voxel pages for no misses
  (`--voxel-cache-mib 768` measured 0 misses, same frame time); at 256 MiB
  about 450 page requests a frame are refused and those limbs stay coarser.
- `forward_lit_samples_before_branching` still fails, unrelated.

## How many splats reach a pixel

`terrain_fly --voxel-raster-profile` now also reports `nearest_on_a_pixel`
(splats that are the nearest splat on at least one pixel of their disc) and
`pixels_with_a_splat`. Computed on the CPU from the stored records: splats
only, no triangles or terrain in front, and alpha is ignored, so a porous
cell counts as covering. Same view, high profile, 2560x1440 (3.69M pixels):

| forest | stored splats | nearest on a pixel | pixels with a splat |
| --- | --- | --- | --- |
| oak | 6.15M | 201k (3.3%) | 455k |
| birch | 6.47M | 173k (2.7%) | 323k |
| spruce | 4.05M | 186k (4.6%) | 374k |
| biome | 2.22M | 174k (7.8%) | 330k |

Nearly every stored splat is 1 to 2 px wide. 12 to 20 splats are stored per
voxel pixel. With `KERN_SPLAT_BRICK_HZB=0` the oak forest stores the same
6.0M splats at level scale 28 instead of 21.
