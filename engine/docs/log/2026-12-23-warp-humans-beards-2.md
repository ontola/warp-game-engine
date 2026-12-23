# Warp Humans: beards of more and finer hair

23 December 2026. Joep: facial hair is a nice addition but needs a few more
rounds towards photorealism. Compared every kind at 1000 x 1200, before and
after (guide in warp-humans.md, "Hair on the face").

- A beard had far fewer hairs than its limit: the places drawn and then left
  out at its thin edges were counted. The count now goes by how thickly hair
  grows on each triangle, and the limit went from 8,000 to 14,000.
- Hairs are 0.62 as wide as those of the head, vary more in length, hang in
  tufts of a few millimetres, and one in ten goes its own way.
- The bare painted band under the lower lip and beside the mouth had roots, but
  they were taken for hair of the upper lip and cut off above the mouth.
- The paint under a grown beard was one flat colour. It is lighter, thins out
  sooner than the hair and is broken up. The edges of a beard fade over twice
  the distance.
- Hair depth, which shades the beard, is scaled by the thinner hairs.

Checked on seven people, on lavapipe. Not timed on a real GPU; a beard may cost
up to 1.75 times what it did.

Open: a few hairs of long hair come out of the throat; coiled black moustaches
look grey where the sun strikes them.
