# Downhill Rush: ground that is sharp from the race camera, 24 December

Joep, on a picture of the desert: "grond ziet er blurry uit". The race camera
hangs about thirty metres up, where a pixel covers some 3 cm at 1600x900. The
ground's fine detail (pebbles of 3 to 7 cm, grit, needles) faded out there as
it should, and what was left was smooth noise, which reads as blur.

`surface.wgsl` now has detail between a hand and a stride across, with hard
edges: angular stones and drifts of gravel, cracked mud, sand ripples (desert
only, bit 24 of the packed ground), ragged grass tufts, fallen leaves and
broken moss, wind crust on snow. Loose ground on steep faces is looked up from
the side, so it is no longer drawn out down the wall.

Tried and dropped: grass clumps as cells with dark gaps (looked like paving)
and stepped contour lines in the snow (looked like worms). Ripples steeper
than about 38 degrees or taller than 2 cm took over the picture.

Checked with `warp script` on lavapipe, commit of this entry, seed 7, tick
1000, 1600x900, all five landscapes, and the desert with `WARP_PHONE=1`
(phones leave out gravel, cracks and tufts).

## The low tier drew stripes

`KERN_FORWARD=1`, which the Android host picks by itself for this game, drew
the ground in coloured stripes, before this change too: the fragment there has
only the interpolated uv, and the ground packs its colour and weights into it.
Bombing Bugs had the same stripes, Hexstead a slightly wrong ground. The
surfaces now unpack per corner in `game_corner`, which the low tier runs in
its vertex stage. The desert on the high tier stayed the same (mean difference
0.0003 of 255). Without shadows the low tier still looks flatter.
