# Warp Humans: hair that shades itself

2026-12-22, cloud container (lavapipe). human-lab (eight people, four sides,
1280 x 720 and 2560 x 1440) and the twelve human-portraits.

Playtester: make the hair realistic. What gave it away, up close:

- Close afros and locs were the crowd's formulas round an average head: wires
  to twice the head's width, flat tubes beside a bare scalp.
- No strand shaded another, so every cut was one flat, pale tone.
- Strands were blended in buffer order: far hair showed through near hair.
- The hairline's fade was measured as height, which is no distance at all at
  the temples: hair stood there as a wall.
- Dark patches at the ears and the nape came from hair lying inside the
  smoothed head that stood in for the skull.

What was done is in [the guide](../warp-humans.md#hair-shading-and-movement).

Found on the way: the texture step took the face's alpha for a cutout's
coverage. It is the share of skin (0 is hair), so it saw a hole in the scalp
and filled it with the nearest skin. That put skin tones under dark hair,
with a sharp edge down the middle of the head. SKIN with HAIR layers are no
longer cutouts (`frame.rs`), in every game.

Rejected or corrected while looking:

- A depth-only front pass let the sky through: the front must be solid colour.
- A sky split into six sides that add up to one is too dark for a hair at the
  surface, which has one side open and four half open; 0.3 a side fits.
- Depth capped at 16 let a low sun through the back of the head; 64 does not.
- Locs: jittering the patch middle per hair gave every hair its own line.

Open: hair that swings can pass through a shoulder, bangs can open a gap, no
real-GPU timing yet.
