# Warp Humans: folds, lips and the pale upper lip, 23 December 2026

- **Ruled wrinkles.** Folds were straight segments of one depth, the same on
  both sides. They are curves now that run out at both ends, vary in depth and
  differ left and right; the fine creasing on old cheeks no longer runs level.
- **Pale sheen on the upper lip of dark faces.** First guess, wrong: stubble
  shading the skin as hair. Switching off the skin's highlight in the shader
  left a highlight on the nose, lips and upper lip: the shared painting's alpha
  marks those as no skin, so they got the plain material's gloss. The face is
  all skin now. Stubble also dulls the skin between its hairs. A weak sheen
  remains where the lip faces the sun.
- **Lips.** They were told by their red, which the dark painting does not have,
  so dark faces had no lip creases or sheen, and one light painting had a
  painted line of teeth. All use one shape and a red that goes with the skin.

`human-lab` and `human_portraits` on a software GPU. `assets --lib` 65 passed,
`warp --lib` 111 passed. No shader or geometry change, so no GPU cost expected.
