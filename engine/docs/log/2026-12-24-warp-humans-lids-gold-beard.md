# Warp Humans: shut eyelids, gold teeth and shade on a beard, 24 December 2026

After the 57 shape controls (2026-12-24-warp-humans-face-shapes.md). Software
renderer in the cloud, `games/human-lab` heads from 0.72 to 1.5 m.

**Shut eyelids** showed a dark seam and a rectangle with streaks. Over an open
eye most of a lid lies folded away, and everything about it was baked there:

- its normals pointed into the head (now blended to those of the shut lid);
- it saw no sky (now also looked at with the lids shut);
- it was painted as the wet inside of the lid (now only what still faces
  inward when shut);
- the painted line of the lashes ran by how far a point travels, which covered
  half the lid. It now runs by the distance to the lashes, over the skin: the
  larger of that with the eye open and shut.
- at the outer corner the line of the lashes had picked a point above the rim,
  which gave eyeliner a black dot on a shut eye.

**Gold teeth** (`teeth = "#c9a04a"`) were orange paint. As a smooth metal they
turned nearly black: a tooth's flat front mirrors the ground before the person.
Tried metal 0.35 to 1 with roughness 0.3 to 0.6; kept 0.8 and 0.5, in a colour
as pale as gold is.

**A blond moustache glowed under the nose**, and hair in a hollow cheek was too
dark. The hairs read the head from the 4 mm grid that shades hair by hair, with
the skin's outer 6 mm left out: a nose is then two cells wide, and a cheek under
a strong cheekbone is solid. A beard now takes only its hair from the grid and
the face from depth pictures of the skin, nine directions in a cone round each
of the six axes. The sun is still read between those axes, so the shade of the
nose has no edge on a moustache, as it does on the skin.

Compared with the sun high in front, from the side, low and behind. The vertex
and strand counts and the shaders are the same; not timed on a GPU.
