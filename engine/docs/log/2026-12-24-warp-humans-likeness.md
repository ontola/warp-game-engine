# Real faces from photographs, and 23 more controls

Follows `2026-12-23-warp-humans-features.md`. Joep: "give more creative
controls. Challenge yourself by recreating some reference photos from real
faces."

## The test

Four portraits from the Smithsonian National Portrait Gallery (Open Access,
CC0): Abraham Lincoln 1860 (NPG-S_NPG_67_33), Ulysses S. Grant (NPG_81_M105),
Booker T. Washington (NPG_79_208) and Chief Joseph (NPG_78_68). Each got one
humans pool, a camera and one light like the photograph's, and a render toned
the same way beside it. The photographs are not in the repository.

With the fifteen shape controls alone nobody was recognisable, and most of
what was wrong could not be asked for: hair, brows, lines, ears, lids, the
width of the head.

## What was added

- `look`: `wrinkles`, `sag`, `brows`, `grey`, `curl`, `hair_length`,
  `hairline`, `thinning`, `beard_length`, `spots`.
- `features`: `face_width`, `forehead`, `eye_size`, `eyelids`, `nose_height`,
  `nostrils`, `upper_lip`, `lower_lip`, `mouth_corners`, `chin_width`, `ears`,
  `ears_out`, `neck`. The seed now draws these too, at 0.6 of the reach.
- Everybody: eyes open further (they were about 6 mm high, real ones are 9 to
  11), brows differ in thickness by seed, and the cheek of a lined face hangs
  over the fold beside the mouth in the mesh. In the texture alone the fold
  was half a millimetre deep and vanished in soft light.

## What it showed

- The seed matters most. Twelve seeds under one set of traits gave twelve
  different people; choosing among them did more than all later tuning.
- A narrow head cut into the eyeballs at the outer corners. The width now
  leaves the corners of the eyes where they are.
- Where a photograph in black and white is taken matters: its plates saw blue
  and green, so skin is darker and more spotted than a plain grey of the render.

Checked: every new control at both ends and the middle (seed 21), seven people
of the beard scene before and after, and closed eyes, which still close.

## Still off

There is a family resemblance, not a likeness anyone would name without the
photograph beside it. In order: the eyes stare at the camera and cannot look
away; the hairline is too ruled; the skin of an old face has folds but too few
fine lines; ears are coarse; the mouth has no middle dip in the upper lip.
