# Card forest: timing in motion, and shade between needles

25 December 2026, after [voxels or cards](2026-12-24-forest-voxels-or-cards.md).

## Timing

Commit 3e9c5b62, RTX 5070 Ti, `terrain_fly` seed 1, default Swiss style,
2560x1440 native, one view, headless, no game running. Whole-frame GPU time in
ms, p50 / p95, two rounds. Warmup left out (120 frames still, 200 in flight).

| Scene | No trees | Voxel forest | Card forest |
|---|---|---|---|
| On the ground | 5.38 / 5.57, 5.29 / 5.46 | 19.56 / 21.39, 19.57 / 21.28 | 9.55 / 10.02, 9.44 / 9.93 |
| From above | 4.35 / 4.52, 4.26 / 4.43 | 13.88 / 15.94, 13.93 / 15.77 | 8.61 / 8.99, 8.49 / 9.34 |
| Flying at 80 m/s | 6.49 / 9.09, 6.37 / 8.89 | 16.18 / 22.09, 16.03 / 21.91 | 8.59 / 10.06, 8.53 / 9.88 |

Cards stand to 1200 m, voxel trees to 2500 m. Voxels cut to 1200 m took
14.95 / 19.66 in flight (one run), so reach explains about 1.2 of the 7.5 ms.
Cards draw no shrubs. CPU time per frame in flight with cards: p99 6.4 and
6.2 ms, at most 8.3. No frame of 900 took over 25 ms including readback.

The largest card forest passes (ground / above / flight): shading terrain
4.13 / 3.96 / 4.06 (without trees 2.59 / 2.02 / 3.71), shading the rest
1.18 / 1.11 / 0.59, sun shadow raster 1.13 / 0.87 / 0.78, occluder raster
0.50 / 0.38 / 0.21.

## Flat leaves near the camera

At 1440p the nearest conifers still wore smooth sheets instead of needles. Not
the mips: the atlas itself was one even green wherever needles overlap,
because the bake kept their colour and dropped their depth. The bake now
darkens what lies behind other needles, at 2, 6 and 16 cm. At 2 and 7 cm alone
it hardly showed: ten metres away a pixel covers about a centimetre, which
averages needles and leaves only shoots. Triangles, coverage and shaders are
unchanged.

The shipped trees were also older than the plant library's present greens.
Rebaked, birch and oak no longer glow in shade. In Donut Patrol the darker
oaks looked worse against the light, so it and Space Racer keep their files.
Leaf files grow about 18 % with the best PNG compression. Pictures on lavapipe,
not timed.

## Dark trees far away

Trees went dark where strips take over. Without strips the same picture was
evenly lit. Mean linear green of the light model against its strips: spruce
0.083 / 0.028, pine 0.117 / 0.048, broadleaf 0.113 / 0.052. The card forest now
scales the strip material to the model's mean, and the slope reads as one
forest. Sideways, SpaceRacer and Donut Patrol keep the darker strips.

## Cached sun levels for the card forest

The card forest redrew its sun maps whole every frame, because the cached
levels existed only beside a GPU forest. `Scene::sun_clipmap` gives them to a
scene of plain instances. Lavapipe, 1280x720, seed 1, about eight frames each,
milliseconds of both sun rasters together; not a real GPU, so only the ratio
means anything:

| View | Separate maps | Cached levels |
|---|---|---|
| Ground, still, wind | 5970 to 7440 | 3190 to 3840 |
| 60 m up, still, wind | 6400 to 8250 | 0 to 1 |
| 60 m up, 80 m/s | 5320 to 6740 | 47 to 208 |

On the ground the 24 m level follows the sway and redraws each frame. Drawing
it with the ordinary clearing pass instead of the tile-masked one gave the same
picture and no gain, so that was dropped. Trees on a ridge now shade the valley.
Middle-distance trees lost some of their own shade to coarser texels; letting
each level cover 0.75 of its half extent in full, not 0.45, brought much back.

Mancave (RTX 5070 Ti, 96554955, 2560x1440, order A B B A, GPU p50 whole frame,
separate maps then cached levels): ground 9.37 / 9.23, 60 m up 8.85 / 7.26,
flying 8.49 / 7.84 ms. Sun shadow passes together: 1.77 / 1.83, 1.57 / 0.28,
1.33 / 0.88. 158 to 174 MiB more video memory. Without trees 5.34 / 4.45 / 6.33.

On the ground level 0 alone took 1.51 ms, against 0.26 for the separate near
map with the same casters. It holds about 7,500 full clusters, nearly all
ground, at the camera's own detail. The masked pipeline runs a fragment shader
on all of them; the ordinary one draws opaque casters without any. Level 0
redraws whole anyway, so it now takes the ordinary path (not yet timed there;
lavapipe can't tell the two apart reliably). Tried and dropped: coarser casters
(`KERN_SUN_CAMERA_LOD`), and a level 0 that only holds 64 m of the sun ray
either way. Neither changed the cost, because the load is the ground nearby.

## Ground under the painted forest

Past 1200 m the whole ground material ran per pixel, because the 2x2 coarse
material smeared the painted trees. That, not the search for trees, was the
cost: with crowns of size 0 the terrain pass kept 2045 of 2230 ms. The coarse
pass now makes the bare ground there too and only the trees are painted per
pixel. Lavapipe, 1280x720, seed 1, coarse and terrain pass together: 60 m up
2620 to 2650 before, 1280 to 1810 after; ground 2120 to 2870 before, 1300 to
1620 after. Not yet timed on a real GPU. Trees look the same; distant rock is
slightly softer, as it already was closer by. Pixels off by more than 20 of
255: 0.02 % from above, 0.15 % on the ground (two runs apart, so with sway).
Skipping the per-tree walk where the sun strip already covers the ground gave
the same picture and no gain, and was dropped.

## Dark band at 1200 m

The painted crowns were darker and bluer than the card trees in front of them:
they took the landscape's palette, and shade that voxel crowns cast on
themselves. Measured by painting the same slope from 600 m instead of 1200 m,
mean linear green of the cards over the painted trees: 1.35 at noon and 1.52
with a low sun. With the trees' own colours, no self-shade and 0.72 instead of
half of the sun it is 1.06 and 1.09. Voxel forests are unchanged.

## Blocky shadows close by

Under a tree seen from 3 m the light spots in its shadow were squares of about
10 cm. The casters were already the finest model: `KERN_NEAR_SHADOW_LOD` 0.25
and 0.05 changed nothing, nor did full-size leaf masks change the squares. They
came from averaging nine samples in a square on 2.3 cm texels. Four samples with
the weights of a tent (Castano, "Shadow Mapping Summary") are as sharp and
round. Lavapipe shows no difference in time.

## Mancave after these changes

RTX 5070 Ti, 2560x1440, order P B C D D C B P, GPU p50 whole frame, runs within
0.03 ms. P 93b1e75b before, B 6cc8303e the near level through the ordinary
pipeline and the leaf bias, C e21f051c the bare ground from the coarse pass,
D 3f22a222 the round filter:

| View | P | B | C | D |
|---|---|---|---|---|
| Ground | 8.46 | 7.42 | 7.40 | 7.40 |
| 60 m up | 6.67 | 6.67 | 6.64 | 6.64 |
| 80 m/s | 6.96 | 6.86 | 6.90 | 6.90 |

Level 0 went from 1.50 to 0.48 ms on the ground. The bare ground from the
coarse pass saved nothing here, against 35 to 50 % on lavapipe: coarse 0.29 to
0.42, terrain 2.93 to 2.77 ms.

Frames of 50 to 270 ms come at a fixed 297 s: Windows turns the screen off, the
TV drops off HDMI and blocks the queue. They are not the renderer's.

What the terrain surface pass spends, by leaving parts out (56e2d3d3, ground /
60 m up, of 2.77 / 2.89 ms): painted trees 1.33 / 1.45, the full material where
the coarse one does not fit 1.37 / 1.15, `far_tree_cast` 0.69 / 0.75, meadow
relief and the road terrain 0. The parts overlap, because each also makes the
kernel larger. `far_tree_cast` changed no pixel by more than 1 of 255: the
cached sun levels already reach every drawn tree. It is now compiled out there,
and the painted trees' shadows moved to the coarse pass (largest difference on
lavapipe 26 of 255, mean 0.07; both terrain passes 1700 to 1110 ms).

## Planks in the near pines

Sprays seen along their plane stood in the crowns as flat planks. They now
dissolve between 27 and 9 degrees from their plane, by cells of 4 texels that
stay on the card. Tried first at 18 to 7 degrees: fewer planks, but the widest
ones stayed. Judged on stills at 2560x1440, terrain_fly seed 1, `--at
0,0,3,0.4,0 --hour 13`, lavapipe.

## Mancave after PR 226 and PR 231

RTX 5070 Ti, 2560x1440, order D E F F E D, GPU p50 whole frame, runs within
0.05 ms. D 56e2d3d3, E eead83e3 the cheaper painted shadows (PR 226), F
a41b79a1 the dissolving sprays (PR 231):

| View | D | E | F |
|---|---|---|---|
| Ground | 7.40 | 6.76 | 6.88 |
| 60 m up | 6.65 | 5.96 | 6.01 |
| 80 m/s | 6.92 | 6.46 | 6.53 |

"shade terrain surface" went from 2.77 to 1.88 ms on the ground, "terrain
coarse" from 0.42 to 0.69. No frame over 20 ms.
