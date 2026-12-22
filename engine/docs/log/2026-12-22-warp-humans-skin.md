# Warp Humans: skin that is less smooth

22 December 2026. Joep found the skin too smooth on everyone. Pores and
furrows were in the maps, but too faint to see, the colour was nearly even
and the sheen was the same everywhere (guide in warp-humans.md).

- Texture streaming was not the cause: switched off, the picture was the same.
- Doubling the relief alone showed on dark skin and in shade, and hardly on
  fair skin in the sun. There the light barely changes with the slope. What
  made it visible is colour: pores now take up to 38% of the light and
  furrows 10%, a little less of the red.
- Relief is 2.7 times what it was; the slower unevenness 1.4 to 2 times.
- New in the colour: patches of blood, redder wings of the nose and chin,
  darker skin under the eyes, finer mottling, some spots and pale scars.
- New: oil per texel, in the upper half of the normal map's alpha. The nose
  and forehead shine more than the cheeks, and pores break the highlight.
- A first colour setting gave fair skin a green forehead and purple under the
  eyes; both are weaker now.

Checked in human-lab at 1440p (one fair, one dark face) and on the twelve
people of the human_portraits example, on lavapipe. Not timed on a real GPU:
the shader gained a few operations per skin pixel and no texture reads. The
baked maps keep their size.
