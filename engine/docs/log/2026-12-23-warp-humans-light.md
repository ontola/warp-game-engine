# Warp Humans: what looked fake was partly the light

23 December 2026. Joep, on faces: better, iterate further, "maybe it's like
lighting or something". Three people (fair with stubble, old with a grey beard,
dark with stubble) under six lights in `human-lab`: the afternoon preset, no
sun, sun from the side, from behind, from the front and low. Lavapipe,
800 x 960. Judged by eye; no photographs were compared.

What the light showed, and what was wrong:

- The fair test skins returned 47 to 49% of the light, taken from how skin
  looks in a picture. Fair skin returns about 35 to 40%. In the sun they
  turned to chalk. The palest seeded tone is lower now; a tone a game gives is
  used as given, so pick it as an albedo (`#c18666` is a fair face).
- The camera stood at 0.72 m with a 30 degree lens. From there a real face has
  a swollen nose and no ears either. The lab takes faces from 1.5 m now, in
  the same frame.
- With the sun behind the head, beards glowed. The grid that shades hair held
  the head solid only above 6 cm under the eyes, so light came through the jaw.
- Folds and fine creases of old skin shut out far too much sky: black grooves
  beside the nose, and cheeks like cobbles in the shade.
- Black and dark brown hair and brows turned beige in the sun: the light that
  has been through a hair was tinted by the square root of its pigment, which
  hardly darkens it.
- Irises were too saturated and bright, the white of the eye too white, and
  the eye mirrored a ruler-straight horizon.

Not done: the beard does not take the shadow of the nose, and the fair face in
full sun is still bright under the presets' exposure. Not timed on a real GPU;
nothing here adds work per pixel worth measuring.
