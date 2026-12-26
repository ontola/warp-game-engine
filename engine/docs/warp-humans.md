# Warp Humans stadium review

For acceleration, jumping, landing and braking, see the optional
[Warp Motion layer](motion.md#humans) and its [playable course](../../games/motion-lab).
The [ledge and car poses](motion.md#ledges-and-vehicle-seats) are used in
[Collateral Damage](../../games/warp-theft-auto).

## Falls in Luau games

Calling `humans.ragdoll` transfers the fitted person’s current pose to eleven connected rigid bodies. Their shoulders, elbows, spine, neck, hips and knees have joint limits. During the first 0.19 seconds the knees and hips flex, the forearms draw in and the chin tucks. This extra muscle tension holds for 0.28 seconds and fades over the next 0.78 seconds. Ground and vehicle contact can interrupt the motion throughout the fall. The same response works with procedural body proportions and needs no fall animation asset. For a fall caused by a moving object, pass the person’s current world velocity and angular velocity. See the [Luau human API](warp-cli.md) and [joint controls](physics.md#ragdoll-joint-limits-and-muscle-response).

Set `gripping = true` in a `[humans.NAME]` pool to fit its fingers curled around a held prop. The hand shape is built once with each body and applies to all poses in that pool. For close-up characters, `fingers = true` instead moves the fingers with each pose (see [fingers](motion.md#fingers)).

For a localized impact on a standing character, call `humans.ragdoll_impact(id, point, kick)` after updating the character position for the tick. The rig inherits world velocity from that movement, then the closest limb receives the additional world-space velocity change at the contact point. Pass a fourth vector in metres per second when promoting a moving distant character whose fitted rig is new. Further hits on the same ragdoll preserve its pose and momentum.

A settled ragdoll keeps its pose after its rigid bodies leave the solver. `humans.ragdoll_raycast(id, origin, direction, range)` returns the distance to the first posed capsule. `humans.ragdoll_closest(id, point)` returns the closest point inside or on those capsules. Both return `nil` for a standing or removed person. `humans.ragdoll_hit(id, point, velocity)` applies a velocity change to the nearest limb and wakes a settled rig in place. A game transferring a distant pedestrian to a retained body can call `humans.hide_distant(pool, sourceId)` to hide its current crowd sample immediately.


## Holding a prop in Luau

Use `humans.set(id, {pose="hold", grip=grip, support=support, pitch=pitch, t=look})` to animate a two-handed prop over the current walk or run. In the facing body's frame, +Z points forward and +X toward the left shoulder. Supply the right shoulder-to-wrist offset and the right-to-left wrist spacing in metres at zero pitch. Positive pitch raises the prop. Set `t` between zero and one to blend the head into the look direction. Read `humans.joint(id,"hand_r")` after setting the pose to mount the prop at its fitted wrist. Each arm uses the same two-point contact solver as Growing Guns.

## Speaking during a shot

Call `humans.voice(id, level)` each simulation tick with an amplitude
from zero to one. The fitted face responds independently of its body
pose. When the samples stop the actor returns to the resting expression.
This also lets an interrupted line release the face on a camera change.

## Looking at something

`humans.set(id, {look_at = point})` makes someone watch a point in the world
until `look_at = false`. Set it again when the point moves, every tick if need
be. The eyes jump to it, the head follows in about a third of a second and
takes most of a large turn, and the lids go along when they look down. What is
behind them they ignore: turn them with `yaw` first. Without it the eyes and
head wander a little by themselves. Seated and traversing people keep the head
of their pose and move only their eyes; at a table `eyes` of `humans.at_table`
decides.

```lua
humans.set(guard, {look_at = humans.head(player)})
```

## Standing on something that moves

`humans.set(id, {floor = velocity})` gives the world velocity (m/s) of what
the feet stand on, such as a car roof. The legs then step only for the
person's own movement over it, and the reactive lean and landing (`motion`)
feel only that too. Set it back to `vector.zero` once off. Collateral Damage's
riders on cars use it with the `balance` pose ([motion](motion.md#balancing)).

## Seated activities in Luau

After setting a fitted actor's pose to `"sit"`, call
`humans.seated(id, mode, seconds, gaze, speaking, height)` each tick.
Use a continuous clock with a stable offset per resident, so activity
resumes at the correct time when a room loads again. Supply the seat
surface height above the actor's floor in metres (0.25 to 0.85).

Use `"chat"` for conversation, passing the partner's direction relative
to the actor in radians and a speaking weight from 0 to 1. Alternate
that weight between speakers. For `"rest"`, `"phone"`, `"type"` and
`"cat"`, pass zero for both gaze and speaking. These poses animate the
body and hands. Use `"hold"` to keep the actor seated while the game
guides the hands with the `grip` and `support` fields of `humans.set`,
as in Collateral Damage's café. For a low vehicle seat, `"ride"` uses the
same hand targets and extends the lower legs forward into the footwell.
The game places props such as the phone using
`humans.joint(id, "hand_r")` after the call. Changing the pose away
from `"sit"` clears the activity. The function returns false if the actor
is missing or no longer seated.

For a seated actor at a table, call `humans.at_table(id, seconds, height, pose)`
each tick. It uses the same seat height, clock and release behaviour as
`humans.seated`. Each field in the pose table defaults to zero.

- Set `head` to a vector of yaw, downward pitch and roll in radians. Set
  `eyes` to extra yaw and downward pitch relative to the head, with zero
  in the third component. Blinks continue while the actor looks down.
- Use `smile` from 0 to 1 and `brow` from -1 to 1. Its sign selects the
  eyebrow to raise. Use `smirk` from -1 to 1 to lift one mouth corner.
  Increase `tension` from 0 to 1 to tighten the expression and `lids`
  from 0 to 1 to narrow or close the eyes. Natural blinks still apply.
- Increase `chin` from 0 to 1 to bring the right hand to the chin.
  The index finger follows the posed head. Vary `stroke` from -1 to 1
  to move the fingertip up the jaw. Return `chin` to 0 to rest the arm.
- Set `lean` in radians. Increase `lift` from 0 to 1 to raise the right
  hand toward the face. Increase `reach` from 0 to 1 to extend the left
  hand across the table. Use `push` from 0 to 1 to lower the right palm
  and slide an object away, independently of the left hand.
  Read `humans.joint(id, "hand_r")` afterwards
  to place a prop.
- For a full-detail pool, `fingers = true` adds two joints per digit in
  place of the fixed prop grip. Set `curve` to 0 for a straight rail or 1
  for its rounded ends. Animate `reach` first and increase `pinch` from
  0 to 1 as the left fingers pick up the edge of a card. The right
  fingers follow `push` independently.

The [Pocket Aces example](../../games/pocket-aces/lib/acting.module.luau)
turns the eyes first and eases the head toward the same target.

## Stadium playtest

Play a full desktop Growing Guns match with one local player, three bots and the procedural spectators:

```sh
cargo run --release -p growing-guns-app --bin growing-guns -- play --skip-menu --seed 52
```

In this mode each player slot and bot gets a Warp Human from the arena seed. The game fixes standing height at 1.80 m and assigns the slot's shirt colour. Faces, hair, skin, shoulder breadth, waist and hips vary. The wardrobe selects a pullover, a short-sleeved T-shirt or a jacket, then colours trousers and shoes independently. A chest can be plain, have a two-digit number or carry a wordmark. The match binds the fitted body and clothing to the player skeleton at load time, so ordinary movement, hand sockets and ragdolls use the same model across respawns.

### Adult DNA

`render::humans::Dna::seeded(seed, [low, high])` samples an adult. Pass it to
`Instance::from_dna(seed, position, yaw, dna, shirt)` after editing any fields.
The same seed selects skeletal variation, face, pigmentation, outfit and timing.
The Luau pool accepts ranges. Equal endpoints fix a trait.

| Pool key | Rust field | Meaning |
| --- | --- | --- |
| height | height_m | Standing metres, bell-shaped within the range |
| weight | weight_kg | Kilograms, 25–250. Defaults to a seeded mass relative to stature |
| muscle | muscle | 0–1. At fixed weight a muscular build carries more volume in the chest, upper arms and thighs and less around the waist |
| shape | shape | −1 for wider hips, 0 for balanced, +1 for wider shoulders |
| frame | frame | 0–1, narrow to broad build at fixed weight |
| fat_distribution | fat_distribution | 0–1, more volume at the hips to more at the abdomen |
| androgen | androgen | 0–1, linked shaping of chin, jaw, brow, neck, shoulders and hips. A visual control with no clinical units |
| angularity | angularity | 0–1, soft cheeks to more pronounced cheekbones |
| age | age_years | 18–100 years. Defaults to 18–78, weighted toward younger adults |

### Measuring a roster appearance

`humans.measure(pool, look)` returns a Luau table without allocating an
actor. Use the zero-based `look` passed to `humans.spawn` or assigned by
`kit/crowd` to a candidate. The fourth result of `humans.room(pool)` is
the number of valid looks. The measurements work before a scene loads
and when the pool is full.

`height` gives standing metres. `breadth` is the horizontal model scale
divided by the vertical scale, typically about 0.94. Both include the
street appearance's scale, shared by its fitted and distant versions.
`age` and `muscle` give the rendered body's whole years and relative
muscularity from 0 to 1. The separate `anatomy.breadth` control below
describes the face.

### Correlated adult profiles

Use `anatomy = {}` to sample a fitted pool, or pin any of the eight
factors. For example, these people have similar jaw and chin structure
with individual features, physiques, skin, hair and clothing.

```toml
[humans.cast]
count = 8
variety = 8
seed = 977
anatomy = { structure = 0.3, asymmetry = -0.14 }
```

| Factor | Positive direction |
| --- | --- |
| `structure` | Wider jaw, longer chin, broader nose |
| `breadth` | Wider cheek, nose, jaw and eye spacing, shorter chin |
| `relief` | More pronounced cheekbones and brow arch |
| `fullness` | Both lips together, with softer lower cheeks |
| `eyes` | Raised outer corners and brow arch, wider eye spacing |
| `taper` | Narrower waist relative to chest, hips and thighs |
| `volume` | More fullness in the cheeks, under the chin and around the waist, hips, chest, arms, thighs and calves |
| `asymmetry` | Slight opposing tilt of the mouth corners and brows |

Each factor accepts −1 to 1. Negative values reverse the effect. Explicit
zero pins a neutral factor. The unpinned factors use distinct streams of
six uniform draws each, summed, centred and scaled to give a bounded
bell-shaped distribution. Frame, build and facial DNA shift their centres.
These are artistic correlations. The model was not calibrated against a
population or hormone measurements. The age and colour distributions
remain separate. Supplied body ranges other than age concentrate near
their midpoints. The two otherwise uniform angularity and androgen
controls also get bell-shaped draws.

The fitted body combines `volume` with breadth from weight, height
and frame. The same soft tissue weight rounds the cheeks, covers the
jawline and fills the transition from chin to upper neck. It tapers off
before the eyes, nose and lips. The `fullness` control still shapes both
lips and the small adjacent cheek pads. Soft tissue rounds both arms
continuously and tapers toward the wrists. Sleeves follow the same
field as the skin. At a fixed weight, raising `muscle` concentrates volume at the shoulders, upper arms, upper
forearms, chest, thighs and calves and draws in the waist. The two
effects can coexist. These are visual controls, with no measured body
fat percentage. See the fourth view in [Human Portraits](../../games/human-portraits/README.md)
for a comparison with the same seed and weight.

Fuller builds let the arms rest slightly further from the hips. The
angle is computed once per shared skeleton, fades into the walking
pose and leaves traversal targets and grip geometry alone.

With this option the pool seed and zero-based body index specify a
repeatable draw across pool names. Copy the seed and settings from
[the portrait study](../../games/human-portraits/game.toml) to reproduce
a particular actor. Each of the eight factors has 15 signed steps, with
code zero reserved for sampling. `render::humans::Anatomy` packs them into
one 32-bit word. `resolve` fills unpinned slots. `bits` and `from_bits`
round-trip the word separately from the seed, base DNA and wardrobe.

The fitter blends the four registered heads closer to their mean, then
moves the skin, eye surfaces, eyelid targets and eyebrows together.
It adjusts the silhouette on the common clothed body before skinning.
The existing animation rig and per-actor pose messages are unchanged.
The street reductions are baked from those same bodies. The GPU crowd
record stays at 64 bytes. The separate stadium crowd shader retains
its original shape model. A fitted body still costs its usual geometry
and skinning memory. Limit `variety` for large crowds.

On close actors, `tailoring = { haircut = "waves", makeup = true }`
selects loose waves and tinted lips and lids. Each setting works on
its own. Close heads draw strands over a
shaded scalp. The scalp uses the selected cut to shade the roots and
reduce skin reflections under hair. The face texture key includes the
hairstyle and the resulting facial soft tissue weight, so
same-seed variants can coexist. Only street heads draw the simplified
hair shell.

### Riding kit

`tailoring = { riding = {} }` dresses a fitted person as a cyclist: gloves to
the wrist, sleeves and knee pads in their own colours, cut cleanly into the
usual shirt and trousers. The body of the jersey keeps the shirt colour, so a
`dye` pool still shows who is who. `gloves`, `sleeves`, `trousers`, `pads` and
`shoes` take sRGB hex; all are dark by default. There is no chest print, and
`suit` wins if both are set. Downhill Rush's riders wear it.

### Fitted formalwear

The optional `tailoring` table in a `[humans.NAME]` profile adds formalwear
to the fitted character. The actor keeps its normal face, skeleton, joint
queries, clothing animation, speaking and seated poses.

```toml
[humans.reception]
count = 1
variety = 1
height = [1.73, 1.73]
garment = { top = "jacket", fit = "regular" }
tailoring = { suit = "#313944", shirt = "#faf0db", tie = "#357569", belly = 0.3, haircut = "side_part" }
```

`suit` selects the jacket and matching trousers. Optional `shirt` and
`tie` set the contrasting colours. Set `shades` to a frame colour to fit
dark lenses to the head. `beard` says what a close-up face wears: `"none"`,
`"stubble"`, `"moustache"`, `"goatee"` or `"full"`; without it the seed decides
(not for a face with `makeup` or `caricature`, which stays shaven).
`moustache = true` is a moustache on every face, also a street actor's. All colours are sRGB hex. The `belly` control ranges
from 0 to 1 and adds abdominal fullness to the existing body shape. On
close-up profiles, `haircut` selects a grown style such as `"swept_back"`,
`"side_part"`, `"crop"` or `"buzz"` with the person's own hairline and greying.
`helmet = true` grows no hair on the scalp, for people who wear a helmet or a
closed hat the game puts on them: only brows, lashes and beard are left, which
draw from a head of 40 pixels. The hair passes run only in a view with a head
large enough to show strands.
Omitting the table preserves the seeded appearance.

For a comic portrait, set `tailoring = { caricature = 1.0 }`. The control
ranges from 0 (the original face) to 1 (a long, square, projecting chin,
a crooked smile and an arched brow). It works with or without a suit.
The fitter reads one byte per shared profile at load time. The character
keeps its existing mesh topology, expression weights and animation rig.

### Colours, skin, hair and age of a face

`look` pins what the seed otherwise decides about a close-up face. Amounts run
from 0 to 1, colours are sRGB hex, and whatever is left out stays seeded.

```toml
[humans.reception]
count = 1
skin = "#cb9579"
look = { eyes = "#6b7f8c", ring = 0.7, pupil = 0.4, veins = 0.1, redness = 0.4, freckles = 0.6, shine = 0.3, hair = "#8a4a24" }
```

| Key | What it sets |
| --- | --- |
| `eyes` | the iris |
| `left_eye` | the person's left iris, where the two differ |
| `ring` | the dark ring round the iris, from none to broad and black |
| `pupil` | from a pinhole to wide open |
| `veins` | blood vessels in the white of the eye |
| `redness` | blood on cheeks, nose and ears |
| `freckles` | how many and how dark |
| `shine` | from dry and matt to oily skin |
| `hair` | hair, brows and beard, before they grey |
| `grey` | the share of hairs that are grey |
| `brows` | thin and sparse to bushy |
| `curl` | straight, through waves, to tight coils (from 0.7) |
| `hair_length` | the haircut from a third of its length to nearly three times; 0.5 leaves it |
| `hairline` | full to gone far back at the temples |
| `thinning` | a full crown to a bald one |
| `beard_length` | a beard or moustache of 3 mm to one of 5 cm |
| `wrinkles` | smooth to deeply lined, with folds beside the mouth |
| `sag` | firm to hanging |
| `spots` | even skin to sun spots |
| `teeth` | the colour of the teeth, which else yellow with age; one as yellow as gold (`#c9a04a`) is a rubbed metal |
| `lipstick`, `eyeshadow`, `blush` | a colour on the lips, the upper lids or the cheeks; nothing when left out |
| `makeup` | how much of the skin those three cover, from sheer to opaque (0.6) |
| `eyeliner` | a line along the upper lashes, from none to thick and black |

`skin` and `hair` are the colour of the material, not of a photograph: fair
skin is about `#cb9579`, and much lighter than `#d8a58c` turns to chalk in the
sun. Shape, age, haircut and beard have their own keys (`features`, `age`,
`tailoring`). `wrinkles`, `sag`, `grey`, `hairline`, `thinning` and `spots`
replace what `age` would do, each on its own. Make-up shows in the colour asked
for on any skin, also when it is lighter than the skin; it is painted into the
face texture and costs nothing per frame. `tailoring.makeup` stays the short way
to a plain set of tinted lips and lids. Every person of the pool gets the look, so give someone in
particular a pool of their own. The crowd's shared faces ignore it.

### Shape of a face

`features` pins the shape of a close-up face, one trait at a time. Every value
runs from -1 to 1 with 0 the middle, and whatever is left out stays seeded.

```toml
[humans.reception]
count = 1
features = { nose_length = 0.5, nose_width = -0.6, jaw_width = -0.7, cheekbones = 0.8, lips = -0.5 }
```

| Key | From -1 to 1 |
| --- | --- |
| `face_width` | the whole head narrow to broad |
| `forehead` | sloping back to upright and round |
| `nose_width` | narrow to broad |
| `nose_length` | short to standing far out |
| `nose_tip` | hanging to turned up |
| `nose_bridge` | dipped to humped |
| `nose_height` | its tip high on the face to low |
| `nostrils` | pinched to flared |
| `jaw_width` | narrow to square |
| `chin_width` | pointed to broad |
| `chin_length` | short to long |
| `chin_out` | receding to jutting |
| `cheekbones` | flat to pronounced |
| `cheeks` | hollow to full |
| `lips` | thin to full |
| `upper_lip`, `lower_lip` | one of them, on top of `lips` |
| `mouth_width` | small to wide |
| `mouth_corners` | turned down to up |
| `eye_size` | narrowed to wide open |
| `eyelids` | a deep crease to a hooded lid |
| `eye_spacing` | close together to far apart |
| `eye_tilt` | outer corners down to up |
| `brow_height` | low to high |
| `brow_ridge` | smooth to heavy |
| `ears` | small to large |
| `ears_out` | flat against the head to standing out |
| `neck` | slender to thick |
| `eye_open_inner`, `eye_open_middle`, `eye_open_outer` | how far the lids part there, on top of `eye_size` |
| `asymmetry` | the same left and right to crooked; 0 is as uneven as most people |

The rest are sculpted shapes from MakeHuman (`face-shapes.bin`), which
move every point they touch the way a modeller did it:

| Part | Keys, from -1 to 1 |
| --- | --- |
| Head | `head_length` short to tall, `head_depth` shallow to deep, `head_back` flat to standing out |
| Outline | `face_fat` lean to fleshy, `face_round` square to round, `face_taper` broad below to broad above, `face_diamond` straight sides to widest at the cheekbones, `face_oval` away from an oval to an oval |
| Forehead | `forehead_height` low to high, `forehead_bulge` flat to bulging, `temples` hollow to full |
| Brows | `brow_angle` outer ends down to up, `brow_depth` set back to forward |
| Eye corners | `eye_inner`, `eye_outer` down to up, `epicanthus` free to covered by a fold |
| Under the eye | `eye_bags` flat to baggy, `eye_bag_height` low to high |
| Nose, side view | `nose_root` deep to straight on from the forehead, `nose_curve` hollow to arched, `nose_flat` drawn out to pressed flat, `nose_base` low to high, `nose_septum` strip between the nostrils up to down |
| Nose, front view | `nose_root_width`, `nose_middle_width`, `nose_tip_width` narrow to wide, `nose_volume` slight to bulky, `nostril_angle` wings low to raised |
| Cheeks | `cheek_height` fullest part low to high, `cheek_inner` beside the nose flat to full, `laugh_lines` soft to deep, `dimples` |
| Mouth | `mouth_height` low to high, `mouth_depth` back to forward, `philtrum` flat to deep, `cupids_bow` straight to a sharp bow, `cupids_bow_width` |
| Lips | `upper_lip_height`, `lower_lip_height`, `upper_lip_width`, `lower_lip_width` |
| Jaw and chin | `jaw_angle` soft to sharp, `jaw_drop` high to low, `underbite` lower jaw back to forward, `chin_point` blunt to pointed, `chin_cleft`, `double_chin` |
| Ears | `ear_height` low to high on the head, `ear_length`, `ear_tilt` forward to back, `ear_lobes` small to large, `ear_flap` rim flat to folded out, `ear_pointed` round to pointed |

A seed draws up to half of each of these as well, and sets one side of the face
a little against the other. Some go with `androgen`: a low one gives a softer
jaw, a pointed chin, a rounder forehead, fuller lips and a slighter nose, a high
one the reverse.

To follow a photograph, first try a dozen seeds with the same `features`:
what the seed keeps (the blend of heads under it) decides more of a likeness
than any one trait. Then set the camera and the light of the photograph, and
only then the traits.

The ends go a little past what a seed draws. Several ends at once add up: a
square jaw (0.9) with full cheeks looks swollen, so stay near 0.5 when many
are set. The crowd's shared faces ignore these.

A close head has about 11,000 more triangles than the shared body
(`warp_round.rs`), so ears and jaws are round. Every close head has the same
ones, whatever its shape.

### Body proportions

Weight is a visual control. Extreme weight-to-height ratios saturate to keep
the mesh within the rig's range. The 64-byte GPU record stores three regional
offsets in the timing channels, plus 10 bits for pigment, 7 for muscle and
7 for whole years above 18 in one identity channel. Another channel packs 12 bits of head
blend and 6 bits each for androgen and angularity. The vertex shader shapes
shared crowd geometry before posing it. Fitted actors apply the same profile
at load. Standing Luau actors scale arm reach with height around the fitted shoulder. Street palette swaps retain the body's age and muscle. The detailed
skin model reaches its oldest appearance at 78.

Run `cargo run -p render --example human_dna` for four fixed adults in a
neutral stance at 1440 × 900 in `build/human-dna.png`. The example waits for
the shared detail page and checks that all four instances use it.
Append `-- --faces` to see the same 32-year-old face with androgen set to
0, ⅓, ⅔ and 1 in `build/human-faces.png`.

Append `-- --expressions` to capture a 4.8 second close-up at 20 fps.
The 96 PNG frames in `build/human-expressions/` keep the heads still so
you can compare the eye, brow and cheek motion. Use `--time 1.5` to
start at a different point in the performance.

Append `-- --wardrobe` for `build/human-wardrobe.png`. One person wears
a slim cotton T-shirt, an oversized cotton T-shirt, a regular knit pullover
and a loose denim jacket. The shirt dye, pose and DNA stay fixed.

Append `-- --reactions` to watch the same four spectators at rest,
cheering, startled and settling down again. The wider view includes the
waistband and all three tops. The example writes 96 frames
at 20 fps to `build/human-reactions/`.

Append `-- --hair` for the four close crowd grooms in `build/human-hair.png`.
The camera, dye seeds, head heights and angles stay fixed across captures.
Use `-- --styles --time 0.6` for `build/human-styles.png`. The first three
portraits share a head and compare an afro, locs and straight hair. The
last shows a second straight cut in profile. Time is in seconds.

A fitted pool can pin the silhouette with `hair = "afro"`, `hair = "locs"`
(also `"dreads"`) or `hair = "straight"`. Omit it for deterministic variation.
Every cut is available with every skin tone. The low two bits of the third
identity channel select the override. Face weights ignore these bits.
Street pools with `distant > 0` retain their three shared mesh cuts.

For example, this pool varies bone structure and facial contours while
holding mass and height constant. Unspecified fields still vary by seed.

```toml
[humans.person]
count = 8
variety = 8
height = [1.75, 1.75]
weight = [74, 74]
androgen = [0, 1]
frame = [0.2, 0.7]
angularity = [0, 1]
fat_distribution = [0.3, 0.6]
```

When Splitscreen Club prepares a match, the seated players wear the sRGB shirt colour and skin tone from their profiles. The face texture keeps its features and uses the same base skin tone as the arms and hands. Each missing colour uses its own fallback. The effective skin colour weights the seeded natural hair palette for players and spectators. Darker skin makes black and dark brown more frequent, while the full range through honey and pale blond remains possible. A separate seed draw gives 6 in 256 people a muted dye and keeps their brows in the natural palette. These are art-direction weights. Colour edits from the lobby refresh the visuals for the active match. The roster seed stays fixed across graphics changes.

The third-person reload uses the weapon's reload progress. The primary hand lifts the rifle while the support hand reaches its current magazine, withdraws it, reseats it and returns to its usual grip. The same contacts work for a growing magazine or drum. The leg pose continues underneath the action.

Before a Growing Guns round launches, each player samples the spectator nearest their starting place. `Instance::standing_pose` takes that seat, the stadium clock and the live crowd mood. It returns the hop in metres and the body and wrist pose for a unit-height Human. The player scales that pose to their rig. The first-person hands and the body seen by other players follow the same gesture until takeoff.

Warp Human players use Quaternius' walk, jog, sprint, jump start and landing clips from the engine's [body animation library](../crates/body/src/lib.rs). At roster load the game measures the supporting toe's backward travel on the actual player skeleton and aligns the three ground cycles at midstance. Each tick advances the blended cycle by the horizontal metres the capsule moved after collision. The legs follow the direction of travel and reverse their cycle when backing up. The close player keeps the relaxed hm08 shoulder, elbow and wrist positions. Both hands meet the current weapon contacts using their anatomical segment lengths. The gaze follows vertical aim through the neck and head. At rest the ankles settle about 0.30 m apart and the knees absorb the change while the soles stay planted. Render frames interpolate between tick phases.

Rising velocity drives the change from toe-off to tucked knees. As the player descends the feet extend toward contact. Ground contact starts the landing bend. A moving player blends back into the supporting stride immediately, while a stationary landing absorbs the impact with both legs.

Add `--start-in-stands` to begin the match on a tread facing a neighbour at eye level. A standard player is 1.80 m tall with the camera at 1.60 m. Seeded spectators range from 1.55 to 1.95 m. The game grounds them on the same stepped geometry used for walking.

Warp Humans matches default to packed seating with eight radial aisles. The generator spreads up to 15,000 seats over the whole bowl. Use `--crowd-density standard` for the earlier spacing. The stadium viewer and headless review accept both explicit settings and use the same packed default.

The match supplies the seat identities, live positions, crowd reactions and per-player camera. At rest the outer shoulders settle slightly and the fitted forearms unfold until the hands hang alongside the thighs. The stance narrows from hip to ankle while the soles stay level. Each arm releases that adjustment as it rises to cheer or react to a blast. A seeded jump cycle bends both knees before takeoff, swings the arms, tucks the feet in flight and lowers the hips after contact. Flight time follows the jump height. The crowd pose and hit tests use the same arc, and lateral escapes fade the jump into the stepping pose.

Shots use the simulated bullet path up to its first gameplay obstruction. The GPU tests a body-sized cylinder at the spectator's animated position. One bullet id can remove one living spectator across its segments. Nearby survivors have individual escape and return trajectories. Repeat gunfire extends an active escape or starts from the person's current displacement during the return. An explosion removes everyone in its lethal radius and scatters the surrounding survivors. Their hips, shoulders and head turn briefly away from the blast position, with a smaller turn near the edge of the scare radius. They then face the arena again. Another explosion redirects the turn from the current angle. Death persists across cameras and detail levels until the crowd is reset.

Confirmed contacts return asynchronously for directional blood spray, GPU debris and mist. A shared atlas supplies 16 blood footprints. A rough surface finish keeps the red visible when a stadium lamp reflects toward the camera. The fan at the hit and the falling droplets sample actual steps and walls. Selected rigid gibs stamp their first static contact. All decals reuse the stadium and arena mark pools. The game's ordinary frame loop never waits for these notifications. The CPU's reported number alive can lag the visible deaths. Run the in-stands scenario with `script games/growing-guns/scripts/crowd-reactions.json --out build/crowd-reactions --start-in-stands --warp-humans --seed 52 --graphics full --sky noon --players 1`.
A single spectator hit emits twelve tumbling pieces from the GPU debris pool. Their combined mesh volume scales with the victim's body dimensions, using 75 litres for a reference adult. Large blasts split a budget of 192 pieces among their victims. Three irregular shapes share a dark, fibrous cut-surface texture. Half the pieces have one outer skin face selected from eight tones using the spectator's pigmentation.

The people render into the arena's HDR colour and depth buffers before transparency and post-processing.
Each visible spectator receives the scene's sun shadow, floodlights and local lights at torso height during GPU detail selection. All detail levels share that sample; surface normals shape the response on faces, hair and clothing. Each visible surface samples the stadium's distance fog using its animated world position and the current camera. Shirts, faces and distant impostors take on the same atmospheric colour as adjacent masonry, including shadowed mist. A seated crowd does not cast individual shadows.
People who walk (`Crowd::set_walk`) each get a soft shadow painted on the ground, at every size: one too small for the pixels is drawn larger and as much fainter, so a crowd is as dark from afar as zoomed in. These shadows are drawn over ground up to two pixels too high (`GROUND_PX` in `humans.wgsl`), because a far street is a coarser mesh that lies just above them.
A scene lit by an irradiance volume rather than the sky can give its spectators the matching ambient with `Crowd::set_ambient_lux` (SpaceRacer's grandstands); otherwise they take `Lighting::sky_lux`.
Desktop matches use Warp Humans for spectators, players and bots by default. Splitscreen Club profile colours apply to the player roster. Use `--no-warp-humans` for the older spectator renderer. The minimum graphics profile omits the stadium.

Launch the interactive desktop stadium viewer with:

```sh
cargo run --release -p growing-guns-app --bin growing-guns -- human-play --seed 52
```

Scroll to zoom, drag with the left mouse button to orbit, and use Left/Right
to select a neighbour. Home frames the stadium, End frames the face, Space
pauses the motion and Esc closes the playtest.

Run the repeatable headless review from the workspace root on a GPU with compute and indirect drawing.

```sh
cargo run --release -p growing-guns-app --bin growing-guns -- human-review --seed 52 --far cells --size 960x540 --frames 121 --out build/humans/cells
```

Repeat with `--far mesh` and `--far impostor` and separate output directories.
Each output frame contains the travelling camera on the left and the stationary
stadium camera on the right. Both sample the same presentation time and immutable
person table. Four frames and a JSON report are saved. Add `--sequence` to save
every frame for video. Use separate runs for video and timings.

Growing Guns supplies its bowl and occupied seats. A person's seed selects
proportions, pigmentation, clothing and movement phase. Engine callers can fix
height and shirt colour with `render::humans::Constraints`. Seats use the game's
height. The close character uses a fitted top and trousers, shoes, alpha-cutout hair and brows on the MakeHuman hm08 body. Four adult heads share the template and are registered at the midpoint of the eyes. A seed blends their complete proportions with nonnegative weights summing to one. Shoulder breadth fades out over the neck. The original skull and facial-joint weights keep the cheeks, nose and jaw together when the head turns. Short, bobbed and tightly curled grooms supply the base silhouette. A close camera also draws individual tapered hair strands. The GPU grows each curve from the seed and a shared 64 by 16 fitted guide field, transports it with the head and varies the free tips over presentation time. Player heads fade in up to 6,144 strands between projected head sizes of 24 and 142 pixels. The bob adds up to 10,240 finer strands between 130 and 280 pixels. Its part, wavy undercoat and face-framing locks follow the same scalp-fitted guide volume. Spectators above 70 head pixels use 1,536 strands. Each strand uses a triangle strip with ten pairs of vertices and two repeated endpoints. This keeps the nine segments separate from neighbouring hairs and costs 22 vertex invocations per strand. The indirect draws use vertex IDs and allocate no vertex or index buffer per strand. Hip, knee, shoulder and elbow motion uses the body's transferred skin weights. Each visible spectator gets a seeded sequence of quiet shifts, glances and cheering bouts. Either arm can lead. The collarbone follows a raised arm, the spine leans and twists around the waist, and the head turns and nods about the neck. When someone moves along a row, each foot alternates between a fixed landing point and a swinging phase driven by signed distance from the seat. A two-segment leg solve bends the hip and knee and rolls the hip toward the target. The ankle counter-rotates to keep the shoe level. Fear lowers the pelvis while limb lengths stay fixed. A nearby escape or a rise in stadium panic makes spectators throw up one or both hands. Short reaches vary in strength and timing per arm and per spectator. Their phase follows the presentation clock through repeated scares and detail changes. The same upper-body angles and lower-body pose drive all detail levels. Live match excitement and fear come from the crowd's existing pose uniform. Attribution and the
binary layout are in `engine/assets/humans/README.md`.

### Garments

Choose a top independently of DNA with `Instance::with_garment` or set it
for a fitted pool in `game.toml`.

```toml
[humans.residents]
garment = { top = "jacket", fit = "loose", fabric = "denim" }
```

The supported tops are `tshirt`, `pullover` and `jacket`. Fit accepts `slim`,
`regular`, `loose` and `oversized`. Fabrics are `cotton`, `knit` and `denim`.
An explicit garment defaults to regular cotton when fit or fabric is omitted.
Without an override, the seed picks a top and fit. The standard T-shirt
uses cotton, the pullover uses knit and the jacket uses denim. Street pools
cycle the authored tops for variety unless the pool specifies a garment.

Fit adjusts torso and sleeve clearance and the drop of free hems. Fabric
changes thickness on both rendering paths. On close spectators it also
changes weave contrast and the strength and spacing of folds under tension.
The shoe word contains RGB in bits 0–23, fit in 24–25, fabric in 26–27 and
a fixed high nibble of 3 to keep the float finite and normal.

All spectators use one set of garment geometry. A vertex mask selects the outfit and the exposed skin. Shoe, trouser and shirt dyes fit in the existing 64-byte identity. At long range the GPU uses the large colour blocks. On the close model it combines fabric detail with glyphs from the shared atlas. Close players have smooth lighting across the deformed face, a shaped trouser cuff, a darker sole and a separate exposure for each textured groom. The player renderer uses the same outfit selection and glyphs, fits the chosen geometry at load time and shares the donor animation data across the roster.

The shared close mesh measures distance along each top from its free edges
when loaded. Matching positions across UV cuts count as a single point for
this measurement. The fit adds different amounts of room for the pullover,
T-shirt and jacket, raised trim and folds near the waist. Both fitted actors
and spectators inherit this shape. The edge distance occupies the spare
fourth component of the packed pivot. The loader stores clearance and hem
drop masks in the fourth components of position and normal. The GPU vertex
stays at 44 bytes.

Close spectators also pull the fabric up towards the lifted shoulder and
form diagonal folds across the ribs. The shader blends both arm angles
across the chest, shades trim by edge distance and attaches grain to UVs.
This is a pose-driven approximation. It has no inertia or collision solver.
Fitted actors use their normal skeleton animation after fitting. Distant
tiers retain their original meshes and colour blocks.

In the stands, feet have a seeded fore-aft stagger. A lateral weight shift at the pelvis feeds into the two leg solves so the ankles stay on the tread. A side step also drives opposing shoulder movement and torso rotation.

The compute pass culls and classifies by projected height separately per
view. Below 32 pixels the test draws articulated boxes, low-sided meshes, or
camera-facing impostors. Each distant trouser leg uses a four-triangle
ribbon with a shared knee row. The rounded mesh up to 170 pixels uses a
continuous tube with a knee ring. Both use the same leg angles as the close
body. The distant stadium model costs 34 triangles per person. The medium band starts background decoding of the anatomical mesh and appearance atlas. Beyond 170 pixels the GPU receives the shared detail page; medium
geometry covers any frames spent waiting for that page. The upload happens after both
views have rendered. Both cameras can then use the same resident mesh.
The embedded CPU reference stays available for the lifetime of the executable.
This experiment has one detail page and no eviction.

Everybody keeps their build at every size: the far figure is as wide in the
shoulders, waist and arms as the bodies after it, a reduced body of 2,939
triangles takes over between 26 and 48 pixels and the near ones between 170 and
255 (a size of each person's own, so a crowd does not change at once).
`human_lod --shape` prints the widths of all bodies and draws them in
`build/human-shape.png`.

Beyond 170 pixels three more bodies share that page: 9,300 triangles up to 340
projected pixels, 21,900 up to 1,000, and the full 58,918 above that. The two
smaller ones are triangle lists over the vertices of the full body
(`engine/assets/humans/person-reduced.bin`), at most 0.3% and 0.1% of the body
height off, so about a pixel at the largest size they are drawn at. Eyes, brows
and the skin under them stay whole. After cooking `person.bin`, write them
again: `cargo test -p render --lib write_reduced_bodies -- --ignored`; a test
fails when they are stale. People outside the view are dropped by a sphere of
one body height, and the largest are drawn first, so they hide the ones behind.

The report includes the selected instance counts, per-view GPU selection and
raster time when timestamp queries are supported, allocated geometry and work
buffer bytes, and request-to-first-detailed-frame latency. Atlas bytes and colour and depth
texture bytes are listed separately. Driver allocations are outside these totals.
Readback serializes views for reproducibility. PNG encoding and readback can
increase cold wall time. The fixture uses simple directional lighting and the
stadium geometry; gameplay, shadowing and the normal frame compositor are
outside its timing scope.

For the plant analogue, see [vegetation selection and paging](vegetation-architecture.md).
The body, morphs, clothing, skin maps and hair are attributed in [the asset notes](../assets/humans/README.md).
For comparison with production crowd animation and perceived repetition, see
[NVIDIA's animated crowd rendering chapter](https://developer.nvidia.com/gpugems/gpugems3/part-i-geometry/chapter-2-animated-crowd-rendering)
and [McDonnell et al., Clone Attack!](https://www.scss.tcd.ie/Rachel.McDonnell/papers/oldSiggraph08.pdf).

Visual references for the updated figures include the [NPHM head scans](https://simongiebenhain.github.io/NPHM/)
and [Muybridge's locomotion sequence](https://commons.wikimedia.org/wiki/File:Muybridge_human_male_walking_animated.gif).
Compare the brow ridge, nose projection and distance from the lips to the chin
at equal camera angle. The close crowd shader shifts the iris, shades the upper part of the eye and
moves the actual lid vertices with a shared sparse closure target. Players use
two eye pivots and six lid translation axes in their GPU skin palettes. The
same seeded timing drives both rigs. The existing skin atlas carries a sheen
mask for forehead, nose and lips. Sun and stadium lamps determine eye highlights.
Fitted people (players and Luau humans) open their eyes about a third of a closure wider than the cooked neutral, which reads half-asleep up close; the crowd keeps the cooked opening. Their lids are built as they stand at rest (`warp_lid::form`): the upper edge rests on the top of the iris, 4 to 5 mm over the pupil, lies on the ball, shows a few millimetres of lid and turns in at a crease under a fold. `eye_size` and `eye_open_middle` move that edge, `eyelids` and age decide how much lid shows. The lids shut where they always did: what a point moves at rest, its travel makes good. The lashes stand on that same edge.
The rest of the face holds a neutral expression.

A fitted person (a player or a Luau human) keeps a 64 × 64 face preview and the recipe for their detailed skin. The eyes, face and neck share one texture layer across all actors with that appearance. The neck occupies the free upper left corner. It uses the same surface relief, skin tint and sheen as the jaw, down to the collar. The scalp tint and strand roots follow the same head proportions so the sideburn tapers in front of the ear across different builds. Rigid body parts sample the preview for their average colour.

At upload, the CPU bakes the detailed albedo and normal maps in 64-row strips, with one neighbouring row on each side for the normal calculation. Their source resolution is 2048 × 2048 on desktop, 1024 × 1024 in the browser and 512 × 512 on Android. The renderer encodes the mips and submits each pair to the GPU before baking the next face. After upload the scene and character retain just the previews and recipe, so rebuilding the renderer can regenerate the detail. Native interactive sessions show the preview while one background worker bakes the full pairs. Headless captures and browser sessions upload them during scene setup. The browser uses its single page thread.

The painted face tile they share supplies the fall of colour over the head, the lips and the lids. Over it the seed adds the skin's relief as a normal map (millimetre polygons bounded by fine furrows, pores where they meet, lip creases, forehead lines and crow's feet with age) and its colour (dark pores and furrows, redness on cheeks, nose, chin and ears and in patches, darker skin under the eyes, mottled pigment, freckles, moles, a few spots and pale scars). Pores have to be dark in the colour too: on skin that faces the sun a slope hardly changes the light, so relief alone looks smooth there. A third map says how oily the skin is: most on the nose and forehead, little in pores and furrows; oily skin has a narrower and stronger highlight. The relief is a function of the point on the head, so it crosses UV seams and keeps its size where the unwrap stretches. The same texture holds the person's two eyes in two free corners: an iris with fibres, a collarette and a dark rim in a colour drawn from the seed (lighter colours only with fair skin), and a white that warms towards the corners. The crowd keeps the shared tiles.

Of the painted tile only a third of the shading remains; the rest is the person's own skin colour. Everyone's lips have one outline on the unwrap, along the ridges of the sculpted lips (`warp_skin::lip`), and a red that goes with their skin, and the whole face is lit as skin (the tile's alpha calls the nose and lips a plain material). Age folds bend through three points, run out at their ends and differ left and right. `warp_light::openness` measures for every vertex of the head how much of the sky it sees (160 directions), and the bake adds the depth of folds to that and stores it in the blue of the normal map, so eye sockets, nostrils and the line of the mouth lie in soft shade. (A browser bakes too small a map for it.)

The seed also shapes the head. Unless a game asks for a face, it draws the traits of `portrait::sculpt` (jaw, cheeks, nose, lips and so on), and `warp_skin::own_shape` moves the nose, brow, cheeks and chin a few millimetres and makes left and right differ. Lips that part at rest because of it are brought together (`Mouth::close`).

Up close a fitted person's eyeballs are round (`round_eyes`): the body's own have some thirty vertices in view and uneven normals, which gave the iris corners. They lie as far out as the body's own surface, so the lids still fit, and undo the width the skeleton gives the head, which would make the iris an oval. The iris is 11.7 mm wide, as a real one. In the hollow the body leaves between eyeball and inner corner lies a piece of pink flesh (`caruncle`), which stays with the head when the eye turns and takes its colour from a corner of the eye patch. `eye_surface` in `shade.wgsl` draws what the texture is too coarse for: the iris lies as a disc behind the dome of the cornea and shifts with the view, with fibres and a pupil as sharp as the picture; the eye mirrors 2.5% of what the brow, lashes, nose and cheek leave in view, so the open sky is a band and not half the iris; tears along the lower lid mirror it in a thin line; an eye never mirrors the picture round it, which is mostly its own face; the white has fine vessels and darkens towards its corners, and the lids shade the eye by their distance in the depth picture (from further off by where the upper lid mostly lies). Sun on the skin around lights the eye between, and the white passes some on, so its outer corner does not go black. The lid edges against the eye are pink, the lower one wet; the underside of the upper lid mirrors little, since it faces the eye.

The maps are too coarse for a close-up: the colour has about three texels to the millimetre and the relief half that, and a pore is a third of a millimetre. Where a pixel covers less than 0.42 mm of skin, `skin_detail` in shade.wgsl adds fine lines in three directions, which cross into small triangles and diamonds, and pores, computed from the texture coordinate: slope, shade and less oil in the hollows. Pores are deepest where the skin is oily; lips and the scalp under hair have none.

Sunlight passing through thin skin reads the sun shadow map for the thickness in its way and blends the four texels round the point; one nearest texel printed the map's grid on a cheek turned from the sun.

### Resting expression and facial motion

The face seed controls the resting lid opening, smile and left/right
asymmetry. Blinks reach the same closed target from different openings.
Short gaze shifts alternate with longer fixations. Brows lift and the
cheeks move with the mouth corners. These idle movements continue under
reactions. On fitted characters, `humans.voice` drives a jaw joint with
the recorded line's amplitude. Close faces also draw the lip corners in
under the current smile. Street faces lift the brows for emphasis.

Stadium spectators respond to crowd excitement and alarm. Each seat has
seeded thresholds, a preferred arm and a different reach. Alarm suppresses
cheering. The GPU computes the response during visibility selection and
stores two four-bit weights in the high byte of the seat index, leaving
24 bits for the actor and keeping the record at 48 bytes. Body poses use
the continuous weights. Close faces use the packed weights for gaze,
eyelids, brows and smile.

Luau humans with fitted faces use `Character::pose_face_mood`. A wave
brings up a smile and tilts the head. Fatigue, impacts and the down,
dead and rise poses affect the eyes and mouth. The simulation smooths
these weights in seconds and the renderer interpolates between ticks.
Returning to idle or walk lets the waving arm settle with the smile.

Close spectators evaluate the masks in the common bind pose in
`humans.wgsl`. Fitted players use the same timing in `Character::pose_face`,
with two eye pivots, six signed lid translations and four joints for the
left and right smile and brow. Simplified street meshes omit the face rig.

### Hair shading and movement

Run `cargo run -p render --example human_lod` to check the body and
hair thresholds on the GPU. The front and profile comparisons in
`build/human-body-lod.png` show the same person enlarged from 30, 34, 150
and 186 pixels. The hair comparison writes `build/human-lod.png`. Each row shows
one style at 19, 25, 41, 48, 65, 115 and 117 projected head pixels. Below
the strand threshold the crowd uses an expanded curl shell or a longer
bob to preserve the outline, blending the shell back as fibres fill in.
Append `-- --bench` for timestamp medians and p90 in four isolated crowd
scenes at 960 × 540. The probe excludes warmup and readback. Body detail
changes above 32 and 170 projected pixels. Ribbon draws require the
detailed body and the loaded detail page.

Each nine-segment ribbon is a triangle strip with ten pairs of edge
vertices. Repeated endpoints join successive strips with degenerate
triangles, for 22 vertex invocations per ribbon. The regular and close
crowd draws allocate from opposite ends of one head list. A head can
enter only one draw. `ViewSample::hair_heads` reports both counts.

The crowd renderer draws the cutout first. Above 70 projected head pixels
it adds camera-facing ribbons with filtered edges, fading in through 106
pixels. They test against the opaque depth buffer without writing to it.
The cutout and strands share the seeded crown lift, bob sway and receding
hairline. The transition at the forehead uses head coordinates to stay
attached when the person turns. Greying varies across locks and temples.

Both renderers shade along the hair tangent. A narrow surface highlight
and a wider tinted reflection move separately, with a rim in backlight.
The fitted renderer darkens roots and moves longer hanging ends with
coherent procedural gusts. This motion uses presentation time and distance
from the root.

The three additional GPU cuts use a shell plus up to 6,144 ribbons per
head in close views. Crowd coverage fades in from 42 to 64 projected head
pixels and the extra detail from 116 to 210. The afro uses clustered coils
and short curls on the outer surface. Locs group fibres around 48 shared
centrelines. Straight strands flow over the part and separate at the
shoulders. An exposure factor estimated from layer depth attenuates
diffuse and reflected light inside the hair. It approximates occlusion
without tracing individual strand shadows.

For a fitted person one damped spring per head follows a point in front of
it and swings hanging hair after the head (`step_hair`, 64 bytes a head, once a
timestamp); hair shorter than 3 cm stays put.
The crowd approximates lag analytically from its neck animation, without
collisions with clothing. At distance the shell remains.

A person fitted for close views draws none of these formulas: the same choice
(afro, locs or straight) grows from their own scalp, as every other cut does,
with their hairline and their years.

What makes grown hair read as hair:

- **It shades itself.** Every point of a strand carries how much hair and head
  lie between it and the light towards the six sides of the head, as an
  optical depth (`warp_hair::Shade`: the strands counted into 4 mm cells and
  summed along each axis, once, when the person is made; 6 bytes a point).
  The shader reads the depth towards the sun out of it and dims the sky side
  by side, so roots, partings and the underside of a mass are dark at any
  light for the price of a lookup. Fair hair passes light on in its own tint,
  dark hair swallows it. The sun map, too coarse to shade a head by, is read
  past the head's own shadow.
- **Near hair hides far hair.** The front of the mass is drawn solid first,
  with depth; a strand thinner than a pixel is in it as often as it covers
  its pixels. The strands within 1.8 mm of that front are blended over it
  with soft edges.
- **It hangs in locks.** The hairs of about a square centimetre of scalp draw
  together towards their ends, every hair strays a little, one in twenty a
  lot, and hairs end at their own length, so no cut ends in a line.
- **The hairline is soft.** Distance to it is measured over the skin
  (`behind`), the same at the forehead as at the temples where it stands
  upright. Hair thickens over the first centimetre, the first hairs are
  short, and the line itself wanders by a few millimetres.
- **Hairs differ.** Each holds a little more or less pigment and tilts its own
  way, which breaks the highlight into strands. Black hair in the shade is
  mostly the sky's reflection.
- **Locs are cords.** The hairs of a 15 mm patch follow one line and lie
  7 to 10 mm across round it; each cord is shaded as a solid cylinder.
- **Long hair rests on the shoulders** and what is worn over them (a height
  map of the body under the head) and ends there instead of going through.

Grown hair casts into the sun levels up to 12 m wide: a quarter of its
strands, drawn a texel wide. The scalp under it gets about a third of the
sun (its normal map's alpha is 0 there). The lighter a hair,
the fewer of them cast: fair and grey hair pass on most of the light they meet,
by the same rule that shades the hair itself.

Hair on the face (`assets::skinned::warp_beard`) follows from `androgen`, the
age and the seed: from about the middle of the androgen range up it grows, and
of those faces 40% are shaven, the others wear stubble, a full beard, a goatee
or a moustache. It grows in one set of regions over the reference head (upper
lip, chin, cheeks under a line from the sideburn to the mouth, down to under
the jaw), minus what the painted face shows as lips. A shaven jaw keeps a faint
shade of it, painted into the face texture. Stubble and a grown beard are up to
14,000 strands of the hair renderer over that paint (stubble of 1 to 2 mm),
combed out from the middle on the lip and down the face elsewhere, wiry, and
grey before the head is. Each strand carries how far its root goes with the
jaw (`jaw_weight`, 8 bits) and its own width (8 bits), so a beard moves with
speech. What stands between a hair of a beard and the light on each of the six
sides is its own hair, from the grid the hair shades itself by, and the face,
looked up in depth pictures of the skin (`warp_light::behind_skin`): a
moustache lies in the shade of the nose.

An eyelid is baked as it shows: the skin that lies folded away over an open eye
is lit, shaded and painted by where it is with the eye shut
(`warp_skin::shut_normals`, `warp_light::openness`).

A close face has a mouth behind its lips (`warp_human/mouth.rs`). It is built
from the open rim of the lips, found again on every head: dark red walls that
start at the rim, a dark throat, two arches of single rounded teeth and a
tongue, all darker than in life because no light in the renderer knows it is
indoors. The pocket the hm08 head has there is taken out. In speech
(`Mouth::jaw`) the middle of the upper lip and the upper teeth stay, the lower
lip, lower teeth, tongue and whole chin drop, and the corners go almost half
the way, so that the mouth opens round; near the slit a point belongs to the
lip it is nearest to over the skin, well below it all goes with the jaw. Teeth yellow with age.
Street faces have no mouth: their jaw weight is a plain ramp down the face.

A fitted person grows their own hair from the seed (`assets::skinned::warp_hair`). Up to 16,384 strands of ten points root on the scalp of their own head, inside a hairline that thins out toward the forehead, drops at the temples to a sideburn, runs close over the ear and down behind it to the nape. The seed picks a cut (`warp_hair::Style`): buzz, tousled crop, side part, swept back, fringe, afro, curtains, bob, shoulder length and long, and on request waves or locs. Short cuts are by far the most common; one person in nine has hair to the ears or longer and one in fifty has long hair. Most people with dark skin have tightly coiled hair: it grows in tufts a few millimetres across whose hairs wind together as one spiral, stands straight off the round of the head, kinks its own way as it grows and does not hang, and is worn as a buzz, a short cut with tapered sides or an afro. Ten points hold two or three turns of such a spiral, so of coiled hair longer than 2 cm each strand is drawn over one 2 cm stretch at its own depth: together they fill an afro with coils from the scalp to its surface. Within 2 cm of the hairline every strand is drawn from the skin instead, so the edge of the hair is coils growing out of the forehead and not a bare strip under the mass. Grown long the coils are up to 1.6 times larger and looser and the stretch as much longer, and coiled strands are drawn 1.8 times as wide (`Cut::width`, the groom's `weights.y`): the same strands have a far larger volume to fill, and at the width of straight hair the head showed through. Where coiled hair meets an ear or the neck it ends. It is darker than straight hair of the same seed. Short cuts are tapered: a few millimetres at the hairline over the ears and at the nape, growing to the length on top toward the crown, and longer hair that lies over shorter hair is cut to blend with it, so nothing hangs over the ears or the neck. Long cuts are cut to a hem, with or without bangs across the forehead; the ends are thinned over a few centimetres, locks end in points and fall in towards the neck (a bob is cut straighter). Curtains are layered instead: hair of one length, so it ends higher the nearer the parting it grows. Within a cut the seed sets the lengths, the parting, how far the front is swept back, lift, how tousled the locks lie, and wave. Each strand is combed away from the parting (next to it, back along it) or, in a cut worn forward, out of a whorl at the back of the crown. On top of the head it lies where the comb left it and settles onto the head after a few centimetres; where the head falls away it hangs under its weight. Long hair that leaves the head on top is pressed back onto it. It is cut where it would come down over the face; beside the face it hangs free. A strand is laid in steps of a few millimetres and stored as ten points, closer together where it bends over the head than where it hangs straight. It rests on the person's own head: how far the skin reaches from the head's middle is measured in 64 by 32 directions, ears included, so hair hangs over the ears and does not sink into the scalp; near its root a strand rises over an ear on a slope, so short hair beside the ear does not stand out. Neighbouring strands share length and bend, so hair lies in locks. The strands are stored once per person in `Scene::hair_strands` and drawn by the strand renderer as style 3: ribbons along a smooth curve through the ten points (two segments to a span), read from the buffer instead of grown from the shared guide field, fading in between 4 and 16 head pixels. A head under 330 pixels high draws a share of its strands (down to an eighth), each as much wider, so a strand stays about half a pixel wide and the hair as dense; under 200 pixels also without the curve between the points. The strands are stored in an order in which every first so many lie all over the head. Fitted people draw no groom shell; the scalp under the hair is tinted toward the hair colour (darker under dark hair, which lets little light through), lit as hair, and shows no sheen: its normal map's alpha is 0 where hair longer than a buzz stands over it, so it reflects neither sun nor sky. All of this builds up with depth behind the hairline (`Cut::under`, over the first 3 cm): at the line itself the skin is in plain view and is plain skin. The crowd keeps the cooked grooms. A fitted person's eyebrows and lashes are strands too (`warp_brow`): up to 3,600 hairs a brow, half as thick as those of the head, inside the span of the brow card (which is not drawn for them), up at the nose, outward along the arch and down at the tail, and 100 lashes on each upper and 40 on each lower lid, rooted on the rim measured from the mesh. A brow rides the brow bones and a lash the lid bones, its tip further than its root, so it turns down in a blink. They are drawn soft only, without the solid pass of the hair on the head: single dark hairs on bright skin showed its hard pixels. The texture holds the shade under them. A person has an age in years: the seed draws one (18 to 78, the young the most) unless the caller gives it (`warp_human_person`'s `age`, `age = [low, high]` in a Luau game's `[humans.NAME]` pool). A face is lined by fifty: forehead lines, crow's feet, the folds (from the nose round the mouth, down from its corners, under the eyes, between the brows) and fine slack creasing on the cheeks come in between the mid twenties and fifty, and from the mid fifties they deepen to more than twice that at eighty, with a lower edge to the bag under the eye and fine lines down into the upper lip. Age also moves the face (`warp_skin::settle`), a little by fifty and most of it after: the cheeks come down and hollow, the lower cheek hangs over the jaw beside the chin, the skin under the chin sinks and loose skin hangs forward on the throat, the brow and the upper lid come down, bags stand out under the eyes, the corners of the mouth turn down, the temples hollow and the tip of the nose drops, up to 15 mm at eighty, placed by the head's own width and length. Age spots and paler lips come with old age. From the mid thirties the hair greys, first at the temples. A strand stands for many hairs, so grey mixes into every strand's colour in eight steps (stored in its shade as 2 per step) and varies in streaks a few centimetres across, never as single white strands among dark ones; the brows follow later. Everyone's hair gets sparser from the mid forties (a quarter to more than half of the strands are gone at eighty-five); in six of ten people the hairline goes back, furthest above the temples, and in half the crown thins towards bald; thin hair is mostly worn as a buzz, and the tousled and fringed cuts become rare past fifty. The body below the neck and its posture do not age, and there are no children. `games/human-lab/scripts/hair.json` captures face, crown, back and profile of all eight people.
