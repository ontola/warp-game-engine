# Blade density on the Sideways rally bank

29 November 2026. Native Sideways, branch `codex/sideways-vegetation-performance`. Baseline `7fc13f2c` used a continuous habitat field to shorten every blade as a patch approached exposed ground. This comparison uses the [same bank and camera](2026-11-29-sideways-grass-habitat.md) to evaluate using the field for establishment instead.

![Same bank and source geometry, with shorter blades on the left and fewer blades on the right](../images/sideways-grass-establishment.jpg)

## What changed

The field gives each grass patch a probability between zero and one. Individual blade anchors have deterministic ranks across the seed, world-space patch and rest pose. Blades below the rejection threshold are skipped before wind deformation. The scale of an established blade comes from the original source recipe, season and local variation. Good sites keep every blade and avoid the extra hash. A partially fertile patch retains its normal representation, so culled blades can reduce raster work even though the patch still submits its normal source vertex count.

## Fixed-camera comparison

Mancave, Windows. CPU detail raster of the seed 4242 one-kilometre stage. The original 1920 by 1080 frame is cropped to x = 1460..1900 and y = 0..320. The two panels share the original camera, mesh, stable placement and wind at four seconds, plus the detailed rock geometry for occlusion. This is isolated grass and terrain with simplified lighting. The baseline panel matched the earlier blade comparison pixel for pixel.

The measurement includes 591 patch centres in the crop, at least three metres from the road and within 12 cm of the front native surface in camera depth. The count precedes occlusion by rock or other blades. There are 40 candidate blades per patch. Of 23,640 candidates, 8,939 established (37.81%). The mean establishment probability was 37.36%. In the 335 patches with probabilities from 20% to 40%, the target was 31.69% and the realized density was 32.10%.

For the same 8,939 surviving blade identities, median ribbon base width went from 2.14 cm to 5.10 cm and median blade length from 29.97 cm to 74.10 cm. These are source geometry dimensions with local variation on this bank. The GPU was occupied by a player, so this comparison supplies no measured GPU frame time.
