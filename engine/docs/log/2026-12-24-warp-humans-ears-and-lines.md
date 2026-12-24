# Round ears, and lines on old skin

Follows `2026-12-24-warp-humans-gaze.md`. Four people (30, 55, 66 and 75 years
old, light and dark) were drawn from 1.5 m with a 4 to 8 degree lens, in the
cloud on a software GPU.

## What was wrong

- The ear's rim was a polygon and its lobe ended in a square corner.
- Foreheads and cheeks of 66 and 75 were nearly as smooth as at 30.
- Hair vanished altogether through a very long lens: strands were dropped at a
  fixed distance outside the picture, less than a strand's length there.

## What changed

- `warp_round.rs` puts a point on every skin edge that lies more than 0.12 mm
  off the curve its normals describe, twice over. A close head goes from about
  30,600 to 41,900 triangles. Lids, lips and edges shared with other parts stay
  as they are, so no crack opens. Which edges get a point is decided once, on a
  plain head: choosing them per person gave every shaped head its own
  triangles, and heads must share theirs (two tests caught it).
- The lobe's corner is drawn in (`own_shape`).
- Forehead lines differ in depth, bend their own way, and break off. A first
  version let them all follow one wave: that looked like ripples in sand. Old
  cheeks crease in arcs round the mouth, with finer creases across.
- Old brows grey less than the head.
- Strands are kept up to their length outside the picture, in the lens's scale.

## Not done

GPU time was not measured. Strands above the ears of a short cut are still
patchy, and white brows on dark skin are still thick.
