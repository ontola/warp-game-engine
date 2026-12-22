# Warp Humans: round, clear eyes

22 December 2026. After the brows the eye was the weakest part of a close-up,
and Joep asked why the iris is not round (guide in warp-humans.md).

- The iris had corners because the body's eyeball has 40 vertices, with normals
  up to twelve degrees off, and the iris was placed by those normals. Refraction
  and reflections in the shader only made the triangles easier to see. Close
  faces get a generated eyeball now, 308 vertices an eye.
- A true ball came through the bags under old eyes. The body's own surface is
  up to a millimetre off a ball there, so the new one follows its distance,
  smoothed, and only the normals are those of a ball.
- The iris was still an oval in narrow people, 0.83 as wide as high in one: the
  skeleton scales a head's width apart from its height. The eyeball undoes that.
- Once round, an iris of half the eyeball looked like a doll's. The eyeball is
  34 mm (a real one 24), so the iris is 0.37 of it: 12.6 mm.
- The pale blue strip above the eye was the underside of the upper lid, which
  mirrored the sky. It faces the eye, so it hardly mirrors now.
- Lid shade from five depth samples showed five bands. It now looks for the
  edge of the lid between two samples.

Checked on four faces at 1080p with a 12 degree lens and on the twelve people
of the human_portraits example, on lavapipe. Not timed on a real GPU. An eye
pixel costs up to 20 depth reads and a dozen noise lookups.

Open: the fine lines on a closed lid look like worm tracks from a few
centimetres away; edges of lids are jagged without temporal smoothing.
