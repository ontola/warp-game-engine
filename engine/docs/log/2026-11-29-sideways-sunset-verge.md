# Grass and trunk lighting in the Sideways sunset capture

The native Mancave F4 capture `sideways-1795986949867` used stage seed 4242, clear road conditions, a hazy sunset at 2 degrees elevation and 270 degrees azimuth, and EV100 11. The solo RTX 5070 Ti Vulkan frame was presented at 3840 x 2160 and rendered internally at 2304 x 1296. The comparison starts from commit `8240c15e` on `codex/sideways-vegetation-performance`.

## Grass

The windswept meadow was enabled at 55% patch count with an authored reach of 80 m. Adaptive quality targeted the display's 144 Hz. Its recorded level 10 multiplied patch count by zero. The F4 has an empty meadow view list. The quality ladder now keeps at least 30% reach and 35% of the player's chosen patch count. On this camera the patch fade runs from 19.2 to 24 m. With the captured settings, the seed and habitat check retained 52 candidate patches on the left verge and 83 on the right within 7.5 to 24 m. This count precedes per-blade habitat and occlusion. The F4 replay reads the recorded multipliers so it can still reproduce older empty berms.

## Wood

On the four-sided structural limb a radius sized for a circular section retained only about 64% of the allocated area. Correcting the area at the junction and tapering the correction to the shoot produced these median diameters for the first roadside specimen of each species.

| Species | Original | Revised |
| --- | ---: | ---: |
| Norway spruce | 2.45 cm | 3.08 cm |
| Jeffrey pine | 6.40 cm | 8.02 cm |
| Birch | 5.11 cm | 6.40 cm |
| Broadleaf | 9.41 cm | 11.80 cm |

The four specimens retained 408 wood triangles near the camera and 190 at middle distance. The terminal radius stayed the same.

## Terrain shadows

At four bright bark pixels, the native visibility attachments identified the actual receiving triangles. Rays from those points to the sun hit the stage terrain after 0.34 to 1.95 m. The terrain also exceeded the ray by 4.75 to 6.25 m at a distance of 32 m. This exceeds the stage's 1.10 m visual terrain error allowance. A bounded heightfield check now removes direct sunlight on demonstrably blocked bark when the full terrain visibility check is off.

## Native image check

The static replay used the recorded camera, sunset and internal image dimensions on the same GPU. With grass held at its original zero density, red-channel values at four trunk contacts fell from 118, 172, 176 and 157 to 18, 27, 25 and 23. All four neighbouring bark controls retained identical RGB values. Opaque shading took a median 0.949 ms before and 0.951 ms after across six warmed GPU samples per case.

![Four nearby tree bases before and after the terrain visibility correction](../images/sideways-sunset-trunk-contact.jpg)

In the same camera, switching from the captured zero count to a 24 m reach and 19.25% effective patch count cost 0.249 ms for the meadow passes (median, six samples). These are static GPU pass timings. The captured grass size was 2x. Under this low sun the nearest tufts look tall and dark, with visible gaps between them.

![The roadside with zero grass and with the revised minimum coverage at the captured 2x plant size](../images/sideways-adaptive-grass-verge.jpg)
