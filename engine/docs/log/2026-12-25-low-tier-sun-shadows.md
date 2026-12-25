# Sun shadows and haze on phones, cheaper noise everywhere, 25 December

Branch `claude/downhill-4k-1798155555` from main e4bf0feb. Pictures on lavapipe
(Downhill Rush, seed 7, tick 1000, five landscapes). **Nothing here has been
timed on a real GPU yet**; the numbers go in this file once they exist.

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
the air, it is close: desert, snow and the rest within about 10 of 255 at the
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
