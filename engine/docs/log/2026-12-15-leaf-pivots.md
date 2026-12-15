# Moving individual blades in moderate wind, 15 December 2026

Mancave, Windows, NVIDIA GeForce RTX 5070 Ti, optimized dev profile.
Compared `f135dabb` against the individual blade change in this commit.
The old card shear moved the entire projected spray, including any twig
drawn into it. Motion at a fixed point on the card grew with tree height.

## Lido Gardens oak

Used Warp Theft Auto, one player, seed 1948, native 1280 × 720 headless
output, one readback per tick at 60 Hz with the game's default temporal
settings. Wind strength 0.35. After 45 ticks use the camera helper from
[vegetation.json](../../../games/warp-theft-auto/scripts/vegetation.json)
at `(-92, 79, 1.79, 0.35)`. Set the clock to 14, day length to 1e20
and clouds off. Allow 65 ticks and 16 stationary renders, capture the
wide view, then set the camera to the player's eye and the usual target
plus 1.65 m vertically, FOV 26°. Allow another 18 ticks and 16 renders.
Read 120 consecutive frames, ticks 129 through 248, at alpha 1.
The comparison preceded the separate 12–36 m distance fade. The GPU
test below covers the final fade. These are image measurements only.

To measure a group shaking as a unit, take the centroid of pixels below
72 in FFmpeg gray8 in each crop against the sky. Subtract a centred
21-frame mean from each coordinate and take the RMS length of that
residual over the interior 100 frames. This includes changing coverage
and filtering. It cannot resolve the trajectory of an individual leaf.

| Crop (x, y, width, height) | Whole spray, pixels RMS | Individual blades, pixels RMS |
| --- | ---: | ---: |
| 458, 186, 86, 96 | 3.625 | 0.189 |
| 258, 194, 92, 112 | 3.240 | 0.172 |
| 670, 194, 140, 126 | 2.291 | 0.150 |

## Motion and content checks

In `card_leaves_flutter_inside_shared_wind_bounds`, 60 intervals in one
second at strength 0.35 gave 9 zero crossings for the long blade and 15
for the short one. The long blade's peak offset was 17.7% of its radius.
The attachment and rigid twig had zero local offset. Both card and bark
followed the same geometry shear. A second seat woke the sleeping tree.
At 50 m the wood still swayed and the local oscillation was zero.

The four shared standard species add 1,409,036 bytes to the two Warp
Theft Auto GLBs together. Geometry budgets and phone assets are unchanged.
`games/bake_woodland.py --check` reproduced the shipped models.
A 512-square companion has one blade record per texel. Overlapping
leaves share the visible surface and thin needles can blend at edges.

Also checked the final shared models in Sideways with one native
1920 × 1080 view, 24 TAA frames and the cards profile.

```sh
sideways shot OUT.png --seed 4242 --km 1 --at 150 --frames 400 --views 1 --size 1920x1080 --taa 24 --weather clear --wind 0.3 --wind-time 4
```
