# Gravel and litter on the Sideways rally bank

29 November 2026. Mancave, Windows. The baseline is `210d53f1` on `codex/sideways-vegetation-performance`.

The grass establishment study showed the bank with a flat brown fill. The full terrain shader already maps photographed gravel, forest litter, grass and rock onto this mesh. Its exposed soil weight depended mainly on slope. Long sections of the same incline consequently had similar material mixes.

The full terrain shade pass now reuses its 2.5 m and 11 m noise fields to expose patches of gravel and reveal darker forest litter between them. The gravel photograph breaks up the patch boundaries. The same weights blend the surface normal maps. The effect fades into the existing roadside join and rock material. The number of texture reads, noise evaluations and submitted triangles stays the same. The bank blend adds arithmetic. The compact material path has separate shading.

![Same bank in identical light. The left uses the original surface and the right the new soil mix. Grass is hidden to expose the material.](../images/sideways-bank-soil.jpg)

## Fixed-camera check

The CPU detail render uses the Open A one-kilometre stage, seed 4242, and the same camera and wind as the [grass establishment comparison](2026-11-29-sideways-grass-establishment.md). Both panels show pixels x = 1460..1900 and y = 0..320 of the 1920 by 1080 frame. They use the captured relief mesh (18,061 triangles), reconstructed vertex normals, five photographed colour and normal map pairs and fixed directional and ambient light. The CPU sampler uses 512-pixel source maps and omits native tree shadows, GI, post-processing and GPU texture filtering.

With the same grass drawn on both versions, 193,245 supersamples in the crop showed unobscured ground. The median change in the largest sRGB channel was 7 out of 255, and the 90th percentile was 14. Mean visible ground luminance in the encoded image changed from 86.1 to 85.9 out of 255. The contrast between the organic and mineral patches is visible without shifting the brightness of the whole bank. Mancave's GPU was occupied during the comparison. This check provides no in-game frame time.
