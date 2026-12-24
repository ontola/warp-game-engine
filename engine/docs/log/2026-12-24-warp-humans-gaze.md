# People who look at something, and a softer hairline

Follows `2026-12-24-warp-humans-likeness.md`, which named the stare into the
camera and the ruled hairline as what gave the recreated portraits away most.
(It says the eyes cannot look away. They wander about ten degrees by
themselves; what was missing is a way to aim them.)

## Gaze

`humans.set(id, {look_at = point})` (guide: "Looking at something"). In the
tick the target, how much of the gaze is on it and the head's turn are eased
(time constants 30, 70 and 160 ms), so they replay. The neck and head joints
take half of the head's turn each. The eyes are aimed when drawn, from where the
posed head really is, so they stay on the target while the head still moves or
breathes. They reach 25 degrees to the side.

Both eyes turn alike: they do not converge on something closer than about half
a metre. Rendered with eight targets (at the camera, left, right, up, down,
behind) and 3, 8 and 28 ticks into a turn.

## Hairline

Every strand was as thick as any other, so the first ones stood on the
forehead as single black sticks. Within 22 mm of the hairline strands are now
down to 0.22 as wide, up to 2.8 times as many grow over the forehead, and the
line wanders more. The strand budget of a head is the same, so the rest of the
head has a little fewer. Shade on the scalp starts 9 mm in instead of 3, or it
showed as a dark smudge between the finer hairs.

Seven people of the beard scene and the four portraits, before and after: the
same or better, none bald in new places. Not timed on a GPU; the number of
strands and draws is unchanged.
