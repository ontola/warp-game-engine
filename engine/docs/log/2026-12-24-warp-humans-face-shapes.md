# Warp Humans: sculpted face shapes, 24 December 2026

Joep asked for many parameters for the shape of a face. There were 28, most of
them round lumps that push the skin near a landmark. MakeHuman, whose body we
use, has a library of face targets sculpted by hand on the same mesh, CC0.
`engine/tools/cook-face-shapes.py` turns 53 pairs of them into controls, and 19
one-sided ones into `asymmetry`. Together 316 KB. `features` has 85 keys now.

- The targets come from the `anny` package on PyPI, which holds them unchanged.
  Every vertex of `person.bin` lies within 0.06 mm of the hm08 vertex it is
  paired with; the cooker stops if one does not.
- Four targets double a control that was there already (hump, tip height, wing
  width, cheek volume) and stay out.
- At full strength some go too far for a face: a brow 17 mm forward is an ape's,
  ears travel 21 mm. `REACH` in the cooker holds what is left of those.
- Head targets turn round the eyes, so gaze and camera stay on them.
- The targets for the opening of the lids and for the fold over them stay out
  too: they move the lower lid and the skin above, and a shut eye then tore or
  left a gap. `eye_open_*` opens the lid along its own way down instead, as
  `eye_size` does, and `eyelids` already hoods it.
- A first version drew every shape on its own from the seed. Eyes stood too far
  open and heavy jaws sat under fine brows. Now the drawing starts from what goes
  with the person's androgen, and the lids rest lower.
- `ear_pointed` above 0 is never seeded.

Checked on one face with every control at both ends, and on the twelve portraits
of `human_portraits` before and after. Existing people with the same seed look a
little different. The crowd's shared faces do not use these.

Open: with every `eye_open_*` at 1, and more so with `eye_size` at 1 as well, a
shut lid shows a dark seam where it slid out of its fold. No seed opens an eye
that far.
