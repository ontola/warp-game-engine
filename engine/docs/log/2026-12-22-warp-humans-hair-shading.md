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

Open: hair that swings can pass through a shoulder, bangs can open a gap.

## Timing

RTX, human-lab at native resolution, median of 150 frames, GPU ms for the
whole frame (player hair in brackets), before this change and with it, still
without the distance steps below:

| view | 1440p | 2160p |
| --- | --- | --- |
| afro, face | 2.81 to 2.96 (0.44 to 0.27) | 5.72 to 5.74 (0.74 to 0.72) |
| locs, face | 2.88 to 3.12 (0.65 to 0.65) | 5.85 to 5.83 (0.91 to 0.89) |
| bob, face | 2.76 to 2.95 (0.46 to 0.67) | 5.57 to 5.79 (0.37 to 0.84) |
| row of eight | 2.85 to 4.09 (0.61 to 1.77) | 5.56 to 6.89 (0.27 to 1.85) |

The sun shadow is 0.08 to 0.13 ms of it. The small heads of the row cost more
than one that fills the screen: every strand was drawn at any distance. Now a
head draws a share of its strands by its height in pixels, each as much
wider, and fewer points per strand: in that row a tenth of the vertices, with
no difference to see. The row of eight went from 4.03 to 2.75 ms at 1440p
(player hair 1.77 to 0.40) and from 6.43 to 5.54 at 2160p (1.61 to 0.26), as
fast as before the new hair; the bob's face from 2.96 to 2.86.

The strands used to lie in the order of the head's triangles, so a share of
them (the sun shadow's quarter, a far head) covered one side of the head
only. They are now stored scattered.
