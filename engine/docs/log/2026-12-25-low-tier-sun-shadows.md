# Sun shadows and haze on phones, cheaper noise everywhere, 25 December

Branch `claude/downhill-4k-1798155555` from main e4bf0feb. Pictures on lavapipe
(Downhill Rush, seed 7, tick 1000, five landscapes). The full tier is timed on
the RTX 5070 Ti, [below](#timing). **The low tier's shadows and haze have not
been timed on a real phone yet.**

## Low tier

Without shadows Downhill Rush looked flat on a phone, and its ground left
about 10 ms of GPU time unused at 1080 lines
([log](2026-12-24-downhill-rush-phone.md)). `Lighting::low_tier_shadow_m`
(Luau `low_shadows`) now draws one 2048 depth map round the first so many
metres of the view, moved in whole texels. A game that does not ask pays for
two small pipelines and nothing per frame.

With shadows the dark parts came out far too dark: the 5th percentile of
brightness was 5 to 22 of 255 against 36 to 53 on the full tier. That was not
missing bounce light but missing haze: the low tier ignored the distance fog.
With the height haze in, as on the other tiers but without shadows through
the air, it is close: desert, snow and the rest within 14 of 255 at the
5th, 30th and 80th percentile. Every low tier game gets its fog now. A first
version used the plain start and end distances for every sky and turned
Hexstead's sea grey; the Luau skies use the height haze only.

Bombing Bugs was washed out on this tier: the glow started at half brightness
on screen whatever threshold the game set, at four times the HDR strength. It
now starts where the game's HDR threshold ends up after the tone curve
(`forward.rs` `glow_threshold`). The Game Room's low tier picture came closer
to its full tier one. Bombing Bugs also asks for shadows now.

## Every tier

- `warp_noise`, `warp_noise3` and `warp_cells` work out the hashes of
  neighbouring lattice points together (`warp_corners`, `warp_cube`,
  `warp_near`). Checked on a million lattice points: 0.0003 away from the
  single hashes on average, by rounding, at most 0.008.
- wgpu puts a counter in every shader loop. Modules with only counted `for`
  loops go without (`gpu.rs` `shader_module`, `KERN_LOOP_BOUNDS=1` brings
  them back).
- The two strand hair passes load and store the whole image, 0.25 to 0.41 ms
  at 4K, also with no head large enough to show a strand. Now the CPU skips
  them. `tailoring = { helmet = true }` grows no hair under a helmet.
- Downhill Rush's ground blended its materials in arrays walked by loops; now
  written out. The pictures differ by 1 to 4 levels of 255 on average,
  and side by side I see no change.

## Timing

Mancave (RTX 5070 Ti, Windows 11, Vulkan), Downhill Rush, 3840x2160 native,
one shared view, 600 frames after 240 of warmup, readback left out. Main
cd222a6d against this branch at 4b2499bf, order main, branch, branch, main.
GPU ms a frame, first pass start to last pass end, mean of the two runs:

| Landscape | main | branch | difference |
| --- | ---: | ---: | ---: |
| desert | 8.75 | 8.53 | -0.23 |
| autumn | 11.33 | 11.15 | -0.18 |
| alpine | 10.42 | 10.19 | -0.22 |
| snow | 9.95 | 9.72 | -0.24 |
| forest (main: one run) | 11.32 | 11.13 | -0.19 |

- The gain is the strand hair under the helmets: 0.29 to 0.36 ms became 0.13
  to 0.18.
- **The cheaper noise and the ground without arrays gained nothing here.**
  The surface pass went from 2.86 to 2.90 ms in autumn, 2.32 to 2.34 in the
  desert, 2.60 to 2.60 in the snow. NVIDIA's compiler probably did this by
  itself already.
- `KERN_LOOP_BOUNDS=1`: 0.07 ms slower in autumn, the only landscape whose
  run was not disturbed.
- `KERN_SHADOW_DISTANCE_LOD=2`: shadow raster unchanged (1.36 ms autumn,
  1.31 ms forest).
- The second main run in the forest and most of the two switch runs were
  disturbed: the shade passes slowed down in bursts and later ran 15% faster,
  with no other program on the card. Left out above.

The rays for traced reflections (reflection mips 0.26 and resolve 0.16 ms in
autumn, plus their part of the shade) show nothing in this game: without them
pictures of the alpine, desert, snow and rain scenes differ by less than 0.01
of 255 on average. `light.set{reflections = false}` turns them off for a
Luau game, and Downhill Rush does. Not in the table above.
