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

Open: limbs are straight between the kinks where runs meet.
## The other species

Only the spruce and the Jeffrey pine are grown trees (`plant_growth`).
Birch, broadleaf and the spruce and pine of the biomes are the older recipe
trees (`plant_recipe`), which none of this reaches. The swiss biome does
not use the grown spruce yet; it shows with `--spruce-forest`.

The pine had never been tuned: at 55 years a thin candelabra, limbs as
thick as the trunk they sat on, striped trunk bark on the limbs, a brush
only at each tip. Nine tunings through `--pine-forest TUNING.json`, judged
on a whole tree and a view inside the crown at 11 m:

- Wider crown: `limb_step` 0.22 to 0.32, `shape` 1.75 to 1.35, flatter
  limbs (`angle` [1.15, 1.5]).
- Fuller: `laterals` 1.0 to 1.7, `crowding` 8 to 28, `min_light` 0.3 to
  0.2, a brush every 0.5 m of shoot, 90 needles a brush.
- Two branch orders instead of four. With four the inside of the crown
  was a pile of bare straight twigs.
- Limbs 0.38 of the trunk's wood (`order_wood`), branchlets 0.2.
- Smooth limb bark (`limb_bark` 1.0), as for the spruce.

Rejected: `rise` 0.12 (limbs turned up steeply and the crown went narrow
again); `order_wood` [0.2, ...] (limbs like wire); `limb_wood` 0.55 alone
(limbs as thick as the trunk).

The fuller pine outgrew the placement limit from 80 years: 9,830 stem runs
with 19,667 collars, knuckles and caps at 120 years against 24,576
instances. `assemble` thinned needle brushes at the limit but never wood.
Wood now gets three fifths of the limit; past that the finest axes are
left out whole, thinnest first. A 55-year pine is under it (7,996 runs,
5,262 collars). At 120 years about half the twig runs and two thirds of
the brushes go, so an old pine is thinner than it should be. The forest
uses ages up to 55.

Open: a grown birch and broadleaf need leaves and forking crowns, which
the growth rules do not have. Collars cost more pieces than the stems of an
old tree; one collar piece instead of two would halve that.
## Bark on limbs

Joep: the material on the branches looks too plain or very thinly
stretched. Both were one cause. `posed_bark` (shade.wgsl) turned model
units into metres with the geometric mean of the instance scale. A stem
is a unit cylinder scaled to (radius, length, radius): for a 3 m limb of
3 cm radius the mean is 0.14, so the bark ran 20 times too long along the
limb and 5 times too coarse around it, as dark stripes. `limb_bark` had
switched spruce limbs to plain wood to avoid the stripes.

- `posed_bark` scales each model axis by its own length (the columns of
  the instance matrix) and carries the relief normal through the same
  scale. Uniformly scaled parts are unchanged.
- Wood from 12 mm radius that does not take the trunk's 10 cm plates
  takes the same bark with 3.5 cm plates (a fourth material). Thinner
  twigs stay plain.

Open: the bark pattern still starts again at each piece of a trunk or
limb, which shows as a seam where two pieces meet.
## A grown birch

`Species::silver_birch()` with `Look::silver_birch()`, shown by
`terrain_fly --birch-forest`. The growth rules needed no change: a birch
keeps a leader, so whorls of two or three steep limbs (`angle` [0.7,
1.15]) that arch and hang (`droop` 0.05, `sag` 0.2), three orders, and
one season of foliage on every shoot (`needle_years` 1, a spray every
0.15 m) give the open oval crown. Three tunings.

What was missing:

- Leaves. `Look::leaf` above 0 makes each needle of a brush a flat ovate
  blade (a closed thin lens, a rim of six) that wide as a share of its
  length. Widened needles were spiky triangles.
- Bark colour. The bark shader drew every tree in the pine's colours and
  ignored the material's tint. The plates now take the tint measured
  against the pine's; furrows stay dark. Pine is unchanged, the spruce a
  little greyer, the birch white between black cracks.

Open: birch bark should be smooth with fine horizontal marks high on the
trunk and cracked only at the foot; it is cracked all the way up. Twigs do
not hang as long as on a real silver birch. The 55-year crown is wider
than the photos. A broadleaf with a forking crown (oak, beech) still
needs a growth rule for a leader that gives way.
## A grown oak

`Species::english_oak()` with `Look::english_oak()`, shown by
`terrain_fly --oak-forest`.

- First try (whorls of two or three limbs at 0.75 to 1.2 rad, `rise`
  0.08): a broom, every year's limbs racing up beside the leader.
- Whorls of none to two limbs that leave wide (`angle` [0.95, 1.4]) with
  over half the trunk's wood (`order_wood` 0.55) give the short thick
  trunk, a few heavy limbs and a dome as wide as the tree is tall.
- `Species::crook`: how far a side shoot turns each year, any way. 0 for
  the conifers, 0.15 for the birch, 0.45 for the oak.

Open: up close its limbs still read straighter than an oak's. The leader never gives way, so the
trunk runs to the top; an old oak's trunk ends in a fork. Leaves are
plain ovals, not lobed.
## Bare poles in the oak's crown

Thick bare poles stuck out of the oak's crown and top. Two tries that did
not explain it: dead limb ends kept as stubs (the stub is now only a
limb's first shoot on the trunk, which was the intent), and wood laid on by
age. The cause was in the assembly: a run of shoots is drawn as one piece
that narrows to 0.72 of its start at most, and each run starts at the
width the one before was drawn to. A limb that thins faster than that over
a run's length never caught up and ended thick. `runs` now also ends a
run where the stem has narrowed to 0.72 of the run's start.

`Species::pipe` (oak 2.5, others 0): radius^pipe of a stem is the sum over
the shoots it carries, from `tip_radius` at the tips. The oak's trunk is
about 0.45 m thick at 55 years and every fork narrows by what leaves it.
At 2.0 the trunk was 1.3 m. `crook` now divides by the shoot's order:
twigs at the limb's full turn kinked like bent wire.
## The oak's fork

`Species::fork` (oak 0.3, others 0): once the leader passes that share of
`height` it stops and three limbs leave its end at 0.5 rad with more
vigour and the longest limb life. They carry the crown on, so the trunk
ends about 6.6 m up in a fork and the crown is several stems wide. One
try. Open: the crown is lopsided on some seeds, the leaves are plain ovals.
## What the grown trees cost

Mancave (RTX 5070 Ti), `terrain_fly --seed 1 --style lowland
--SPECIES-forest --no-hud --at -21,-116,6,0.4,0 --size 2560x1440 --fly 300
--stationary --fly-times F --fly-stats S`: median GPU time of the last 150
frames and camera triangles of the settled view. "Biome" is the same view
without a forest flag (recipe trees).

| Forest | GPU ms | Triangles | After this entry: GPU ms | Triangles |
| --- | --- | --- | --- | --- |
| biome | 9.82 | 3.2M | | |
| spruce | 12.25 | 12.1M | 12.12 | 9.9M |
| pine | 13.48 | 18.9M | 13.40 | 18.1M |
| birch | 14.82 | 35.9M | 13.73 | 23.5M |
| oak | 12.99 | 26.2M | 12.91 | 20.5M |

Two cuts, both without a visible change in the close-up:

- A leaf was a lens of 12 triangles. It is now a flat tetrahedron with a
  fold along the midrib: 4 triangles. Birch 35.9M to 28.2M, oak 26.2M to
  22.2M.
- A stem under 8 mm is a three-sided piece of 8 triangles instead of a
  six-sided one of 24 (`Parts::stems` 8 to 11, `max_parts` 18). Birch to
  23.5M, oak to 20.5M, spruce 12.1M to 9.9M.

Full-detail triangles of one 55-year tree (ignored test
`triangle_budget`): spruce 9.7M (5,400 sprays of 1,744), pine 3.6M, birch
2.3M, oak 2.1M. Wood is under a tenth of each.

Open:

- The forest view still draws 10M to 23M triangles on 3.7M pixels, three
  to seven times the recipe trees, for trees 30 to 100 m away. The detail
  selection is the place to look next, not the parts.
- A 55-year birch drops 14,293 of about 24,000 leaf sprays and the oak
  16,774 to stay inside 24,576 placements.
- `--profile low` draws brown ground and trees cut off at the horizon,
  also in the biome view. With `KERN_SIMPLE_LIGHTING=0` the same run is
  right, so the simple lighting path does it. Not checked on main. Low
  profile GPU times were 5.1 to 6.3 ms for all five views.
## Placements for leaves, not twigs

`Look::wood_share` (conifers 0.6 as before, birch and oak 0.25): the share
of the 24,576 placements the wood may take before the finest twigs are
left out. Their sprays stay, on the spray's own stalk.

| 55 years | Sprays placed | Sprays dropped | Twig pieces | Forest view |
| --- | --- | --- | --- | --- |
| birch before | 9,804 | 14,293 | 12,461 | 13.73 ms, 23.5M |
| birch now | 18,412 | 5,685 | 3,859 | 13.70 ms, 23.1M |
| oak before | 9,820 | 16,774 | 4,221 | 12.91 ms, 20.5M |
| oak now | 17,941 | 8,653 | 1,355 | 13.13 ms, 19.7M |

The crowns are visibly fuller and the cost is the same. That also corrects
the entry above: I took the twig pieces for what keeps the view at 20M+
triangles, because they cannot thin with distance. Halving them and
doubling the foliage left the count where it was. The count follows the
detail budget (`error_cut_fill` 0.91 in all grown forests), which the
grown trees fill and the recipe trees do not. So the cost of a grown
forest is set by that budget per profile, and the tree decides how much
picture the budget buys.
## Low profile with full lighting

`--profile low` with `KERN_SIMPLE_LIGHTING=0` (720 render lines, 512
branch slots), same view at 2560x1440 output: biome 6.88 ms and 0.18M
triangles, spruce 6.98 ms / 0.22M, birch 6.96 ms / 0.38M, oak 7.91 ms /
1.5M. Nearly everything is voxels. The spruces hold up; birch and oak
crowns read as clumps of round balls. In `frame.rs` the simple lighting
path turns off the terrain shade classes and the voxel surface, which fits
the brown ground and cut-off trees it draws in this demo.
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
