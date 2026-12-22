# Warp Humans: hair on the face

22 December 2026. A close-up moustache was a flat mesh, and nobody had a beard
or a trace of one. Now the seed, the age and `androgen` decide
(`warp_beard.rs`, guide in warp-humans.md), and `tailoring = { beard = ... }`
overrides it.

What it took to look like a beard, on eight faces from three sides in
human-lab on lavapipe:

- 45 hairs to the square centimetre read as sticks on skin; 80, over paint of
  the same colour, read as a beard.
- The paint has to grey with the hairs: brown skin paint under grey hairs was
  the first thing to stand out.
- The depth grid of the head is too coarse for the hollow before the ear, so
  hairs there were black. A beard reads it 5 mm off the skin.
- The cheek line has to start at the sideburn, or a bare gap shows.
- Faces differ too much for one reference head: on a tailored face the
  moustache lay round the lower lip. The regions now follow the measured
  corners of the mouth.

A fringe parted over the middle of the forehead, because hair that follows
the slope down runs to both sides of it. Hair worn forward now keeps its
heading there.

Also open on these faces: pale patches on the neck behind the jaw (a seam in
the neck's texture, older than this), and bare scalp along the hairline of an
afro on a receding hairline. No GPU timing of a bearded head yet; it adds at
most half as many strands as the head has.
