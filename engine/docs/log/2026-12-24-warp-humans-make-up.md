# Make-up, teeth and two eye colours

Follows `2026-12-24-warp-humans-ears-and-lines.md`. Three people (28, 35 and 55
years old, light to dark) were drawn plain and with two sets of make-up from
1.3 and 1.6 m, in the cloud on a software GPU. Not timed on a real one: nothing
changed per frame except which of two patches an eye reads.

## What changed

- `look` takes `lipstick`, `eyeshadow`, `blush`, `makeup`, `eyeliner`, `teeth`
  and `left_eye`.
- Each eye has its own patch in the face texture (the unwrap leaves two corners
  free), so the two also differ in fibres and vessels.
- The lips have a drawn outline. They were found by their red in one of the
  painted faces, which fades halfway down the sculpted lower lip: every lower
  lip was only half coloured, and lipstick on it came out in patches.

## What went wrong on the way

- The face texture is multiplied by a tint that brings the painted cheek to the
  person's skin. A pigment painted straight into it turned pastel on one person
  and murky on another. It is divided by that tint now, and the tint is raised
  where a pigment is lighter than the skin (`Paint::lift`).
- Eyeliner placed by how far the skin travels in a blink did not show: at the
  lashes that is 0.35 to 0.9 of the greatest travel, depending on the person
  and the place along the lid. It follows the line the lashes stand on.

## Open

On a hooded lid the shadow's colour shows below the lashes, on the edge of the
lid. Gold teeth look like orange paint: they have the gloss of enamel, not of metal.
