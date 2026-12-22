# Leaf light under a closed canopy, 22 December

Joep, on the closed jungle: the underside of a leaf looks too dark, is it
ambient occlusion? And: the brightest green in the picture is a low plant in
deep shade, that is not realistic. Compared with photographs from Wikimedia
Commons (banana leaves in Bali, Agua Azul and an Abyssinian banana against the
light) on Mancave, RTX 5070 Ti, 2560x1440, `terrain_fly --style jungle
--grown`, seed 1.

In the photographs an underside is as bright as the top or brighter, because
light comes through. Median linear colour of light through the leaf: red over
green 0.27 to 0.89, blue over green 0.00 to 0.16.

## Causes

The sky light under the canopy was wrong in three ways:

1. The downward ray of the sky cache met no ground (a streamed world has no
   heightfield), so it saw open sky below. That lit leaves on edge and left
   level leaves zero sky, so nothing came through them either.
2. The sideways rays were level. They stayed between the trunks for their 50 m
   and then counted as open sky, so low plants saw more sky than the crowns
   over them. They now go 30 degrees up.
3. Leaves took the square root of the sky, and light returned by other leaves
   at full strength at any depth; ground and bark took the plain value. At 2 %
   sky a leaf got seven times the sky light of the ground beside it. The
   curve is now in the cache (`canopy_light`) and everything reads it.

The leaf itself:

4. It passed 25 % of its light, the value chosen for needles. Broad leaves now
   pass 45 %, with red x1.4 and blue x0.25.
5. The contact shadow and ambient occlusion of the visible side also dimmed the
   light through the leaf from the other side.
6. A blade seen from just above could be lit as its underside, because its
   bent normal picked the side. Broad leaves now use the triangle's side.

Broad leaves had no veins, and the photographs show them clearly. They now
have them from the blade's uv (`leaf_veins`), without triangles or textures.

Ruled out: needle self-shadow (`KERN_NEEDLE_BRUSH_OWN=1` changed almost
nothing here). Needles keep their values.

## Result

Median linear green of the leaves, low plants (45 to 75 % down the picture)
over crowns (top 30 %), two directions: 2.3 and 2.2 before, 1.2 and 0.8 now.
Mean image change at one view each: swiss at most 0.9 %, temperate forest at
most 1.5 % per channel.

Speed, before and after in turns, two runs each of 240 frames in four
directions (GPU ms, median). Other work ran on the PC during some of them:

| quality | before | after |
| --- | --- | --- |
| high | 21.3, 21.3 | 21.3, 22.0 |
| medium | 21.7, 21.2 | 19.3, 18.8 |
| low | 19.4, 18.0 | 18.7, 17.4 |

The two passes that changed (`shade`, `shade terrain`) took 1.2 to 1.4 ms each
in every run, before and after. The rest of the spread is in passes this work
does not touch. CPU frame times (median 31 to 53 ms) were too noisy to
compare.

## Open

- Two values are chosen, not measured: the exponent of `canopy_light` (from
  textbook clumping and leaf absorption) and the 0.6 of `canopy_bounce`, the
  share by which light under a canopy comes from above.
- The test view has the sun at 28 degrees, where it crosses twice as much
  canopy and no sun reaches the floor. Judge sun flecks with `--hour 12`: they
  are there, on the ground and on leaves.
- The headless Warp tests default to `KERN_ADAPTER=software`. On Windows that
  is Microsoft's rasteriser: drawing one 160x90 picture ran for ten minutes and
  grew to 57 GB before it was stopped. Not yet known whether main does the same.
  With `KERN_ADAPTER=5070` (part of the name of the real card) the four tests
  pass in 42 s with 1.2 GB.
