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
(phones leave out gravel, cracks and tufts). Not timed on a GPU.
