# Warp Humans hands on doors and ledges, 24 December 2026

Cloud container, lavapipe software Vulkan (no GPU), release build,
`cargo run --release -p warp --example wta_climb -- DIR games/warp-theft-auto car-close,kiosk-close`.
Seed 1948, one player, 1280 × 720. Before is `10006ee` (main), after is
the branch `claude/project-thread-layu0t`. This checks presentation only,
not frame time.

## What was wrong

- The car door swung open by itself while both arms hung at the sides.
- Hanging from a lip, both hands slid along it together while traversing
  (the half-span only widened and narrowed).
- Warp Theft Auto players used the baked `gripping` hand: a claw for
  every pose, including walking and hanging.

## Door contact

The first try put the hand on the right handle position but the door
still looked untouched: the handle height dropped the panel's own vertical
offset (the hinge rotation kept only x and z) and ignored the 0.33 m body
origin (`detachment.worldPoint`). After that fix the long coupe door
(1.78 m from hinge to trailing edge) swung out of reach within 0.1 s, so
the hand held it for six ticks. The door now opens to 38 % while the hand
holds it (q 0.04 to 0.25), then swings open; the body leans from the waist
up to 0.45 rad when the handle is just beyond the arm, and the grip fades
between 1.0 and 1.25 arm lengths. Closing from the seat uses the inside
pull halfway along the panel.

Picture: project file `humans-animation/autodeur-voor-na.jpg`.

## Ledges

Hand over hand with a 28 cm stride: the +X hand moves in the first half
of each stride, the other in the second, each lifting 7.5 cm off the lip.
A unit test checks that a hand with zero lift does not move in world terms
and that both hands are never off the lip at once.

## Open

- Building entrances are open doorways; there is no door leaf to push yet.
- The hook shape on the door is generic; a flap handle and a pull bar look
  the same.
- Not timed on Mancave; the extra cost is 20 finger joints on five actors.
