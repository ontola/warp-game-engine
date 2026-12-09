# Realistic spruce: full crowns, branchlets with flat fronds, hanging limbs, 9 December

Base commit `2d12b5b0`, Mancave (RTX 5070 Ti), `terrain_fly --seed 1 --style
swiss --spruce-forest`, 1920x1080, 118,334 trees. Compared each round with
photos of Swiss spruce forest (Lauterbrunnen valley, forest edges).

## What was wrong

1. **Crowns lost most of their needles.** Limbs without a wind joint of
   their own ride the root joint, and one joint addresses at most 4,000
   members (`MAX_BRANCH_MEMBERS`). At 50 years the spruce had 18,222 brushes
   and 7,274 were left out, so crowns were see-through.
2. **Limbs were spokes with one clump at the end.** Third-order twigs were
   too short and shaded out, and every brush was a round ball.
3. **Limbs were straight.** Real spruce limbs hang under their weight and
   turn up at the tip, and the skirt reaches the ground.

## What changed

- `plant_growth_assembly::assemble` adds rigid carrier joints up the trunk
  wherever the load between two joints passes half the member limit. A
  carrier passes its parent's stiffness cap on (see Wind for how it bends),
  and nothing is dropped through
  age 55 (6,936 brushes, 7,371 stems at 55).
- `Species::brush_every`: one brush per so many metres of shoot (and one at
  each tip) instead of one per yearly shoot. The spruce uses 0.35 m.
- `Look::flat` with up to 12 twigs per brush: twigs leave in pairs left and
  right and hang a little, and the brush is laid level along its shoot. The
  spruce brush is a 55 cm frond of eight needle balls, 420 needles.
- `Species::sag`: each limb drops by `sag * length * (1.5 t - t^3)` along its
  length, scaled by age up to 40 years, so the middle hangs and the tip
  rises again. Side shoots ride along.
- Spruce defaults: two branch orders with longer branchlets
  (`side_length` 0.7, `crowding` 30, `shade` 0.02, `min_light` 0.15),
  needles kept six years, limbs kept down to the ground (`live_crown` 0.92),
  needles a little lighter and yellower (`[0.07, 0.125, 0.04]`).
- Trunk foot: the root flare was a ball 1.7 trunk radii wide and read as a
  bulb (Joep). It is now two tapered rings that meet flush, start 1.5 radii
  below the surface and end at the trunk's width.
- Trunk thickness: `wood` 0.01625 to 0.0065, about 0.5 m at 55 years instead
  of 1.3 m, as in the photos. `order_wood` is scaled up so limbs, branches
  and twigs keep their sizes.
- `plant_growth_preview` takes `spruce` and a tuning file.

## Where a limb leaves the trunk

Close-ups at 3 m and 8 m showed limbs poking into the bark as six-sided
poles, and a ledge wherever two trunk pieces met.

- The branch collar was a ball at the limb's start, which is the trunk's
  centre line, so it sat hidden inside the trunk. It is now two tapered
  rings that start half a trunk radius inside the parent, are widest at
  the bark and end flush on the limb 3.5 limb radii out. Side shoots from
  8 mm radius get one.
- Ledges: a run was drawn from its own start radius with the nearest of
  four taper classes, while a year's shoot narrows 3 % and the next starts
  wider again. Each run of an axis now starts at the width the one before
  was drawn to and aims at where the next really starts.
- Stems are ten-sided from 15 mm radius (was 30 mm).
- `Look::limb_bark`: the radius from which a limb wears the trunk's
  furrowed bark. Pine 3 cm as before, spruce never: stretched along a long
  limb it showed as dark stripes.
- Limbs 7 cm and branchlets 3 cm at 40 years (were 5 and 2).

Rejected: a collar six radii long with limbs at 8 cm read as a sleeve
pulled over a pole.

Open: the bark texture runs 0 to 1 along every trunk piece whatever its
length, so short pieces show as bands. Limbs are straight between the
kinks where runs meet.
## Wind

Joep asked whether trunk and branches bend at several points and small
branches swing faster than big ones. The joint springs in `part_wind` do
that (a thinner joint bends further and rings faster, 0.8 to 2.2 Hz), but
two things kept it from showing:

- `terrain_fly` never called `Renderer::set_wind`, so the forest stood
  still. It now blows at strength 0.4 (`--wind S`, 0 for still air).
- On a 55-year spruce 3,639 of 5,739 brushes hung on the root or on the
  rigid carrier lengths and never moved; the trunk bent at two joints near
  the top. The carriers now bend, the first sits right above the foot, and
  together they share one joint's bend: 18 trunk joints, 0.34 Hz at the
  foot to 2 Hz at the tip, and no brush is still.

Measured on one 34 m spruce at strength 0.4 (960x1080, 40 captures 0.1 s
apart): the top moves about 0.5 m to each side of rest over 4 s. Walk and
edge views with `--wind 0` and `--wind 0.4`: 33.3 and 33.9 ms, 33.7 and
34.1 ms p50 (the CPU was fully loaded by other work, so only the difference
counts). `spruce_wind_joints` (ignored test) prints the joints.

Not done: 23 of 247 limbs have a joint of their own (64 joints per tree),
so most limbs only ride the trunk's sway.

## Rejected

- Three branch orders with more laterals: 56,000 brushes at 55 years, over
  the source limits.
- `limb_step` 0.26 and 0.22: crown radius over 0.22 of the height, wider than
  a spruce. 0.19 gives 0.2.

## Numbers

Headless flight frame wall time, 195 frames, p50 (not a GPU pass time):

| View | Before | After |
| --- | --- | --- |
| Walk, under the trees | about 22 ms | 23.1 ms |
| Crown height | about 22 ms | 23.1 ms |
| Forest edge from 45 m | about 22 ms | 21.7 ms |
| Slope from 80 m | not measured | 18.5 ms |

With the slim trunk and new foot the walk view read 29.6 ms and the thick
trunk 29.4 ms in back-to-back runs while the CPU was fully loaded by other
work, so the trunk change costs nothing measurable.

`cargo test -p render --lib`: 965 pass, `forward_lit_samples_before_branching`
fails in
`shaders.rs` (a shader source check); this change touches no shader.

## Open

- Trees of 120 years and older exceed the instance limit and thin their
  brushes. The forest plants ages 12 to 55.
- Inner branchlets older than six years are bare wood, which shows as thin
  lines when standing under a tree.
