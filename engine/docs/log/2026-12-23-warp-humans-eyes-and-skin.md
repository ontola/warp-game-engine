# Warp Humans: eyes and skin material

23 December 2026. Joep: the eyes are not realistic yet, he could not say why,
and do we have the right materials for skin? Looked at eyes at 23 pixels to the
millimetre (720 mm away, 5.5 degree lens) and took parts of the light away one
at a time (guide in warp-humans.md).

Eyes:

- The upper half of every iris mirrored open sky down to a ruled horizon. In a
  face the brow, lashes, nose and cheek cover most of that. The plain material
  also mirrored 4%, where tears do 2.5%.
- The eye ended at its white. The body has a hollow there, up to 5 mm deep, up
  to the corner of the lids. It now holds a caruncle, so the opening reads 28
  instead of 24 mm wide, as real ones are.
- The white was one flat colour. It is a little darker, pinker and shaded
  towards the corners. A line of tears lies along the lower lid.
- The iris went from 12.6 to 12 mm, blue is less saturated, lashes are half
  as thick at the tip and differ more in length.

Skin:

- The fine lines followed the borders of random cells, bent by a wave: cracked
  paint. Skin folds along a few directions; three sets of lines look right.
  Turning those directions slowly over the face gave fingerprint whorls.
- Triangles showed in the shade beside the nose. How much skin may lie in the
  sun's way, how far a point's plane is trusted and whether light passes
  through were all measured for each triangle. The first two are now the same
  everywhere, for a point lifted onto the rounded surface; the third depends on
  how far the skin turns from the sun.
- Orange specks under the tail of the brow were the groove of the upper lid's
  crease, which stopped dead there in low sun. It runs out now.
- The most oily skin had too narrow and strong a highlight.

Checked on seven people, on lavapipe, near and at portrait distance. Not timed
on a real GPU. `skin_detail` does about 17 noise lookups more and nine cells
fewer; the eye gets three.
