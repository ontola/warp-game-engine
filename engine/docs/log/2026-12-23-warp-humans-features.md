# Shape controls for a face, and what the face work costs

Follows `2026-12-23-warp-humans-look.md`. Joep pointed at the controls of
MetaHuman; its biggest lead over ours was shaping a face by hand.

## Shape controls

`features = { ... }` on a humans pool: fifteen traits from -1 to 1 (guide:
"Shape of a face"). They drive what the seed already drew, `portrait::sculpt`
for the large forms and `warp_skin::own_shape` for the profile, so nothing is
drawn or stored extra. Only the width of the mouth is new.

Checked on one person (seed 21) at -1, 0 and 1 for every trait, from the front
or the side; as four mixes of six to ten traits, front and side; and two of
those at 72 with a full beard. First amounts (the seed's own reach) hardly
showed in cheekbones, eye tilt and mouth; 1.8 times that gave a duck's nose,
a jaw like a box and a chin like a spoon. What is in is 1.15 to 1.6 times.

## Black beard in a hollow

Under the lower lip and in a hollow cheek a grey beard turned black. The grid
that says how much stands between a hair and the light filled the head from a
radial map around the middle of the skull; seen from there a jaw is all
grazing, so hollows were filled with solid head and the hairs in them stood
inside it. The head in the grid is now also cut to what the skin reaches to
the front and to both sides (`warp_hair::Shade`). The eight people of
human-lab look the same or slightly better.

Still open: a strongly hollowed cheek keeps some dark hairs under the
cheekbone, because the depth is read along the head's three axes and the one
going up runs through the bone.

## GPU time

Mancave, RTX 5070 Ti, whole frame in ms, median of 150 frames and of three
interleaved rounds (rounds differ by at most 0.04 after the first):

| View | `0f5679ce` | `18e9190b` | `485186c8` | `54fe46f3` |
| --- | --- | --- | --- | --- |
| Face, 1440p | 2.64 | 2.62 | 2.75 | 2.73 |
| Older face, 1440p | 2.63 | 2.63 | 2.78 | 2.75 |
| Row of eight, 1440p | 2.50 | 2.49 | 2.59 | 2.57 |
| Face, 2160p | 4.87 | 4.80 | 4.94 | 4.93 |
| Older face, 2160p | 4.90 | 4.87 | 5.05 | 4.99 |
| Row of eight, 2160p | 4.68 | 4.67 | 4.83 | 4.81 |

`18e9190b` is folds and lips (free), `485186c8` eyes, skin and denser beards
(hair pass +0.1, its sun shadow +0.03), `54fe46f3` light and colour controls
(free). Everyone in the scene has a full beard. A dark face was measured once
only: 2.68 before, 2.80 after. Another session began building during the third
round; it agrees with the second within 0.01 ms.

Baking eight detailed faces side by side on eight workers takes 8.5 s on a
first start, against 7.1 s for `ad88a1f8` (one cold start each); later starts
read the cache in 20 ms. The shape controls and the beard grid came after this
and are not in it. Neither adds a draw or a pass.
