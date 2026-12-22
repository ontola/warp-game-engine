# Warp Humans: brows, lashes and sharp skin

22 December 2026. Joep on a close-up: the eyebrow does not look like hairs, and
the face feels low-res, "a bit half-life 2 level" (guide in warp-humans.md).

- Brows and lashes were painted. At three texels to the millimetre a brow hair
  is less than a texel wide. They are strands now, about 3,000 more a person.
- The first version drew them like the hair on the head, solid pixels first,
  and looked like ink. Soft only, more and thinner hairs do look like hair.
- The relief map turned out to be 1024 wide (`NORMAL_SIZE`), half the colour's:
  1.5 texels to the millimetre. Larger maps would cost four times the memory for
  every layer of the array, so the shader computes the fine relief instead.
- Lines of equal depth between all fields looked like cracked leather. Each
  border now has its own depth, many next to none.
- Pores of one strength everywhere gave eyelids an orange peel. They follow the
  oil map now.

Checked on eight faces at 1080p with a 12 degree lens, and on the twelve people
of the human_portraits example, on lavapipe. Not timed on a real GPU. The skin
shader hashes 18 cells for a skin pixel that covers less than 0.42 mm.

Open: the eye white is flat and the upper lid's edge is thick.
