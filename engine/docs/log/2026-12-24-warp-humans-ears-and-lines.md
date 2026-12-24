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

## Hair by the ears, and the neck

- Hair of a short cut stopped 15 to 25 mm short of the ear and was thin there.
  The hairline now runs along the ear, which itself grows none. Clipped hair
  gets up to 2.5 times the strands, each about half as wide, and the skin
  between them shows the stubs' colour.
- The side of the neck had a smooth patch with a straight edge. The neck lies
  two to three times smaller in the face's texture, so the fine skin drawn in
  the shader came out that much too large there, and relief between texels more
  than 4 mm apart was dropped as if it crossed a seam.
- `scattered`, which picks the hairs a distant head draws, strode by a whole
  number near the golden ratio. At 15,785 strands that number lay next to 34/55
  and the first quarter sat 5 mm to one side. It now sorts by the golden
  ratio's multiples, which is even at any count.
- Growing Guns' test that a drawn head fits its hitbox counted vertices, and
  round ears have many (a grunt fell from 0.96 to 0.88 inside). By area the
  round head and the old one are the same: 0.922 and 0.925 inside for a normal
  body, 0.77 for a grunt. The test now counts area, with 0.75 as its limit in
  place of 0.95 of the vertices.

## Not done

GPU time was not measured. White brows on dark skin are still thick, and hair
shadows on the skin above the ear are blotchy from very close.
