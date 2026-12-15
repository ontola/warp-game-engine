# Arm fullness and muscle definition, 15 December 2026

The change is in the commit containing this note. The reference build
was `3d4b6a58`. Mancave, Windows, GeForce RTX 5070 Ti, Vulkan, optimized
development builds. The portrait viewer ran at 60 Hz with one native
1100 × 1100 view, default TAA and 1× sampling. These were shape and
pose checks. No steady-frame benchmark was made.

## Comparison

Study 03 uses the original seed 25 at 1.62 m and 91 kg. In the first
version the torso changed independently of the arms and sleeves. The
arm bind preserved reach by scaling with height and the contour mask
explicitly excluded the arms. The new radial field works about each
bone, with a continuous soft contribution and separate muscle peaks.
The same field moves skin and sleeve vertices.

The first side view showed a pronounced peak where the torso breadth,
front of the shirt and waist displacement combined. The fitter now
softens this peak. In the first front view the arms overlapped the
shirt. The relaxed pose now takes the build into account. Switching
views briefly started a stride, so subjects are placed afresh on a cut.

Reproduce in [Human Portraits](../../../games/human-portraits/README.md).
The fourth view shows the same profile twice. Only the right profile's
`muscle` control changes, from the seeded value of about 0.35 to 0.95.
Turn the pair together to check the waist, shoulder and arm outlines.

## Checks

The asset test `weight_and_volume_reach_sleeves_and_bare_arms` uses a
separate fixed T-shirt fixture at 1.62 m with muscularity 0.35. Each
number is the mean radius relative to the same fitted mesh before
applying the contour field. Open and gripping hands gave the same ratios.

| Weight | Volume | Sleeve | Upper arm | Forearm |
| --- | --- | --- | --- | --- |
| 61 kg | 0 | 1.011 | 1.011 | 1.005 |
| 91 kg | 0 | 1.263 | 1.259 | 1.135 |
| 91 kg | 6/7 | 1.494 | 1.488 | 1.255 |

A single sample on the forearm could land in the wrist transition.
The profile test therefore compares 16 points around each cross-section.
The resting hand test checks both builds at three points in the idle
cycle. The adjustment adds one angle per shared CPU skeleton. The
four-byte anatomy word, GPU record and joint set are unchanged.
