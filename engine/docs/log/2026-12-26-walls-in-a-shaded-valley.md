# Walls in a shaded valley were too bright

26 December 2026, after commit 706190cd. Software renderer in the cloud
container, Chopper Duo's Road Home, gunner's camera over the village road, two
eyes of 900 x 900. Seen by a player in a screenshot: towers in the mountain's
shadow shone while the grass round them was dark.

With only sunlight shown (`KERN_SHADE_PROBE=9`) the towers were black, so no
sun came through the mountain. The extra light was skylight. The baked sky
knows no land: its lower half is ground of 25% grey in full sun, and its
horizon is open. Level ground hardly sees either, a wall sees little else.

`land_shade` in `shade.wgsl` takes both away where the land is in the way. It
looks at the baked height and sun of the terrain at the surface's foot and at
80, 300 and 1,000 m, 45 degrees left and right of where the surface faces.
Slopes that hide the sky give back what falls on them.

- A white tower in the shade went from 64, 70, 79 to 44, 55, 70 of 255 on the
  screen.
- The sunlit city on its plain keeps its mean brightness (98.78 both).
- Only for things standing on terrain with a baked sun, and not for the land
  or for plants: a lee slope looks across to the far side of its valley, which
  these points miss, and would turn nearly black again.
- People, grass and glass have their own lighting and don't use it yet.

On the RTX (Mancave, two eyes of 1822 x 1962, two runs of 1,800 frames) shade
rises 0.10 ms on the road to the village and 0.11 above the city. Reading one
texel instead of four for the six far points saves at most 0.03, so they stay
smooth.
