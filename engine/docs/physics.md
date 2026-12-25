# Physics

Warp has two layers of physics, and a game uses whichever it needs:

- `kern::collide`: simple, deterministic collision for characters and
  game rules, with no dependencies beyond glam.
- the `physics` crate: rigid bodies on [Rapier](https://rapier.rs) with
  enhanced determinism, for things that tumble, fly and stack.

## Four-wheel vehicles

Sideways and Collateral Damage use the same `physics::vehicle::Car`. It casts
four tyres, integrates spring and damper loads, and solves combined tyre slip,
clutch, differential and gearing at four substeps per 120 Hz physics tick.
A Rust game supplies a `CarSpec`, `Ground` and `Surfaces` to the solver.
Sideways supplies its editable rally specs and stage surfaces.
`physics::vehicle::fleet::Fleet` provides a shared road world for multiple
drivers. Parked cars remain collidable and resume dynamics when occupied.

A Luau game calls `vehicles.reset("city")` after spawning its level. This
captures the solid boxes with that tag into a Rapier spatial index. Omitting
the tag captures all current solids. Reset starts a fresh fleet. The level
snapshot and vehicles live until reset or `world.clear()`. Each game can spawn
up to its configured world entity capacity in the fleet.

For streamed or editable terrain, pass its initial entity IDs as the optional
second argument to `vehicles.reset(tag, excludedIds)`. Install them via
`vehicles.set_static_region(name, entityIds, boxes)`, where each extra box has
a world-space `pos`, full `size`, and optional `yaw` in radians. The call takes
a snapshot of the solid entities, including heightfields and their grip strips.
Repeating the call replaces that region and keeps the other regions, chassis,
velocity and drivetrain. Two empty lists remove the region. To place an existing
car on the adjusted ground, call `vehicles.relocate(id, feet, yaw?)`. Omitting
yaw preserves the car's rotation.

`vehicles.impulse_at(id, impulse, point)` applies a world-space impulse in
newton-seconds at a world-space contact point in metres. An off-centre hit
also turns the chassis. A nonzero impulse wakes a parked car. The call returns
false for a missing car.

```lua
local car = vehicles.spawn(vector.create(10, 0, 5), 0) -- ground point and yaw
vehicles.drive(car, { throttle = 1, steer = .2 })      -- positive steers right
vehicles.step(dt)                                      -- once for all drivers
local pose = vehicles.get(car)
world.set(chassis, { pos = pose.pos, rot = pose.rot })
```

After `vehicles.reset`, a Luau game can register named handling profiles with `vehicles.profile(name, fields)`. Fields override the stock compact's `CarSpec`, using the same names and units as Sideways' [rally cars](../../games/sideways/data/cars.luau). Array fields such as torque curves and gear ratios replace the whole array. Pass the name as the third argument to `vehicles.spawn(feet, yaw, name)`. A spawn without a profile uses the compact. Replacing a profile affects subsequent spawns. Resetting the fleet clears the registered profiles.

`vehicles.detail(points)` takes the players' positions (at most 64). A car more
than 45 m from all of them finds the ground under each wheel with one ray
instead of sweeping the tyre's cylinder, until it comes back within 35 m: the
same suspension on level ground, a fraction of the cost (the sweeps were most
of Collateral Damage's car physics). Without points every car stays in full detail.

`vehicles.drive` accepts throttle, brake and handbrake in 0–1, plus steer in
−1–1. Passing nil parks the car when it comes to rest. `step` accepts simulation
seconds in 0–1 and accumulates them into 120 Hz steps. `get` returns the
axle-height origin, YXZ Euler rotation in Warp’s usual (pitch, yaw, roll) vector,
signed forward speed, gear, RPM, engine torque in Nm and ignition cut.
`previous_pos` and `previous_rot` are the axle pose at the start of the latest
step. Spawning or relocating a car restarts its swept path at the destination.
The road telemetry includes signed engine torque divided by peak torque
(`load`), summed sliding speed at the contacting wheels in m/s (`slip`),
the fraction of tyres touching ground (`contact`), and the shares of
contacting wheels on loose or soft surfaces (`loose`, `soft`). The share on
mud or water (`wet`) overlaps those categories and excludes weather.
For each front-left, front-right, rear-left and rear-right wheel, its
vector contains local centre height, steering angle and spin angle in radians.

### Tyres, surfaces and calibration

The tyre (`vehicle/tyre.rs`) is built from measured values, not tuned by
feel. Its slip stiffness, peak friction with its load sensitivity, and slip
at the peak come from a published Magic Formula 5.2 property file of a
205/60R15 passenger tyre: at 3000 N it peaks at mu 1.12 at 9.1 degrees slip
angle and at mu 1.21 at slip ratio 0.144. Past the peak the curve falls to
the measured sliding friction of the surface. Each surface in
`vehicle/surfaces.rs` scales the friction by its measured peak relative to
dry asphalt and sets its own sliding level (Wong 1993, Bosch 1996, Cenek
for grass; sand is bounded by the measured shear strength of dry sand,
tan 34 degrees plus cohesion; the sources and the unsourced parts are listed
in the file). A heightfield's `grip` takes any surface name, `"sand"` too.
Combined braking and cornering share the grip by Pacejka's
similarity method. `tyre_grip_scale` and `lateral_peak_scale` in a car spec
are the Magic Formula scale factors (LMU and 1/LKY); leave them at 1.0
unless tyre data says otherwise.

### Wheel debris

`vehicle/wheel_fx.rs` turns each wheel contact into bounded particle births:
stones and dust on gravel, blades and roots on grass, clods on dirt and mud,
grain sprays on sand, tyre smoke on asphalt, spray in water. The amount
follows the slip speed times the load (material the tread scrubs loose),
plus a little flicked by a fast rolling tread. Under wheelspin material
leaves the tread at a share of its speed. Gravel chips release 2–15 degrees
behind contact, skim the road in a short arc driven by slip and disappear as
they land. Dry gravel dust spreads low behind the wheel. Other loose surfaces
can throw material up to 45 degrees behind contact. A locked wheel ploughs
material ahead and a sliding tyre pushes it sideways. `Fleet` runs it after
every fixed step for up to four cars that are off asphalt or sliding, and Warp
uploads the births to the renderer each frame, so every game with `vehicles` gets it. A car with
traction control throws little when launched on grass, because its wheels
hardly spin; sliding or a car without it (the Sideways rally cars) roosts.
The renderer filters subpixel chips toward a 0.55 px radius, dimming them
in proportion to their original area. Each view limits the projected
1/120 s shutter streak to 0.75–2 px. Sideways samples their flight between
the previous and current physics ticks. Flat colliders such as park lawns take their surface
from `vehicles.grip_areas` (see the Warp CLI guide). Check the look with
`cargo run --release -p render --example wheel_spray_probe -- --out DIR`.

`CarSpec::abs` gives a car anti-lock brakes with EBD (the rear wheels never
slip more than the fronts) and `CarSpec::traction_control` takes engine
torque away, in proportion, while a driven axle spins, and brakes only a
driven wheel that spins well past the other wheel on its axle (a lifted
wheel behind an open differential). It never brakes the inner wheel that a
locking differential drags ahead of its ground speed in a tight turn: that
bogged a rear-drive car down at full lock. The stock compact has both and is
front-wheel drive with open differentials, like nearly every road car of its
class. Rally cars
have no ABS. `CarSpec::esc` adds yaw control as in Bosch ESP (van Zanten,
SAE 2000-01-1633): when the yaw rate leaves that of a linear car with the
driver's steering, it brakes the outer front wheel (oversteer, cutting engine
torque) or the inner rear (understeer, with at most 40% of that brake and a
quarter of the matching torque cut, so a car floored at full lock keeps
driving its circle). It fades in between 5 and 10 m/s. Floored from a
standstill, the automatic clutch of a rear-driven car lets the engine climb
toward its torque peak before it closes, rather than bogging at 2000 rpm. The compact has it and passes the
FMVSS 126 sine with dwell. The steering assist lets the front wheels go no
further than the tyre's peak slip angle past the direction the front axle
moves.

Suspension kinematics and compliance (K&C) steer the wheels:
`force_steer` (deg/kN of lateral force), `torque_steer` (deg/100 Nm of
aligning torque, from the tyre file's pneumatic trail) and `roll_steer`
(deg per deg of body roll), front and rear, positive toward understeer as a
K&C rig reports them. The compact uses the middle of the ranges measured on
passenger cars (Lee 2018, "Summary of typical vehicle parameter
measurements", after Bundorf and Leffert, SAE 760713): front 0.19 deg/kN,
1.0 deg/100 Nm, 0.05 deg/deg; rear -0.10, -0.125, 0.035. Rally cars and
Sideways' cars stay rigid (zero) for lack of data. Measured understeer
gradients of road cars at 0.15 g run 0.7 to 8.2 deg/g (front-wheel drive,
average 4.2); the compact measures 1.3. `roll_camber` (deg of camber per deg
of roll, leaning with the body) and `force_camber` (deg/kN, leaning away
from the force) tilt the wheels; the tyre turns camber into thrust with the
property file's camber terms (PHY3, PVY3, PVY4: 1.14 x load per radian at
3000 N, 6% of the cornering stiffness). The compact uses Lee's middle
values, front 0.745 and 0.495, rear 0.43 and 0.51. With a modern radial
tyre this adds only 0.07 deg/g. The handling lab prints the skidpad's
understeer budget (axle slip angles, roll, toe and camber per g).

`cargo run --release -p physics --example handling_lab -- out.json` runs the
standard objective tests headless and prints the results: 30.5 m skidpad
(lateral g, understeer gradient), 100-0 km/h braking, 0-100 km/h,
ISO 7401 step steer (yaw response time, overshoot), sine with dwell
(FMVSS 126) and two keyboard-player manoeuvres. Check a handling change
against it and against real road-test values, not by feel.

## `kern::collide`

Level geometry as boxes rotated about the vertical axis (`YawBox`), which
covers most arena and level pieces, plus rays, spheres and an upright
cylinder character.

- `YawBox::new(center, size, yaw)`, `push_out`, `ray`, `top`.
- `raycast(boxes, origin, dir, max)` and `ray_sphere` for hits.
- `Mover { radius, half_height }.slide(boxes, &mut pos, &mut vel, dt,
  max_step)`: Godot's `move_and_slide` for boxes. Sub-steps of at most
  `max_step` metres, up to four push-out passes each; velocity loses its
  component into walls, floors and ceilings.
  It returns a `Contact` with `on_floor`, `on_ceiling` and the last
  `wall_normal`.
- `slide_with_step(..., step_height, grounded)` opts into climbing low
  obstacles when ordinary movement is blocked. It requires real ground
  support, clear headroom and a supported landing; jumping and airborne
  movement retain ordinary sliding. The height budget applies to the whole
  call. Growing Guns uses 0.35 m. Existing `slide` callers are unchanged.
- The `Boxes` trait is what movers and rays query. A plain slice has no
  broadphase, which is fine for a few hundred boxes. `BoxGrid` is a uniform
  XZ grid for thousands: `remove` and `restore` boxes without a rebuild,
  with stable indices, plus `query` and `in_sphere`. Visits are in
  increasing index order, so results are the same whatever the broadphase
  (a test checks this).

Yaw convention: positive yaw turns +X towards -Z (right-handed, Y up), the
same as `glam::Quat::from_rotation_y`.

Growing Guns runs all of its gameplay collision on this: players, bullets
and a destructible castle of 6,000 to 9,400 chunks in a `BoxGrid`, with
the bots' simulation at about 0.07 ms per tick in release.

## The `physics` crate

```rust
use glam::Vec3;
use physics::{BodyDesc, Physics, Shape};

let mut p = Physics::new(Vec3::new(0.0, -9.81, 0.0), 60.0);   // gravity, tick rate
p.set_statics(&level_boxes);                                  // kern::collide::YawBox
let crate_body = p.add(&BodyDesc { vel: Vec3::X * 3.0, ..BodyDesc::new(Shape::Box(Vec3::splat(0.5)), Vec3::Y * 4.0) });
p.blast(Vec3::ZERO, 6.0, 12.0);                                // radius m, speed m/s at the centre
p.step();                                                      // once per tick
let (pos, rot) = p.pose(crate_body).unwrap();
```

- Static colliders are the same `YawBox`es the character mover uses:
  `add_static`, `remove_static`, `set_statics`.
- Dynamic bodies: `Shape::Box(half_extents)`, `Shape::Sphere(radius)`,
  `Shape::Capsule(half_height, radius)`, with density, friction,
  restitution, damping and CCD in `BodyDesc`.
- `impulse`, `blast` (a radial push that adds velocity whatever the mass,
  falling to zero at the edge, with a little lift), `ball_joint` between
  two bodies, `raycast` (which also tells whether it hit a body).
- `step()` advances one fixed tick, split into `substeps` if set.
  `pose`, `velocity`, `sleeping`, `body_count`, `clear_bodies`.
- The crate's test checks that boxes fall, settle and replay identically.
- `ragdoll::Ragdoll` builds a connected capsule tree from world-space
  `Segment` endpoints and joint anchors. Each rig has a unique collision-group
  bit: its limbs ignore one another but collide with the world and other rigs.
  After each fixed step, call `update`; `delta(part, alpha)` interpolates the
  rigid transform from that part's initial pose. Apply it to the initial world
  skin matrix, then the current instance inverse, to deform an existing skin.
  `remove` releases the bodies and joints. The game owns the skeleton mapping;
  the physics API has no dependency on a particular model or animation format.

Growing Guns uses it on the presentation side (`app/src/view/`): corpses
that tumble, ragdolls and gibs. Its deterministic gameplay stays on
`kern::collide`.

## Breakable props (`physics::knockdown`, Luau `props`)

Cones, barriers, crates, bins and other roadside props that a car knocks
flying. Not rigid bodies: each prop is a box (`Kind`: half extents, mass,
`give`, `lift`, `tall`, `pointed`) standing on its foot until a car's box
reaches it or a blast does. Then it leaves a little faster than the bumper
(momentum exchange with the car's mass), tumbles, bounces off walls and the
ground, and settles on the box face nearest to its tumble (a `pointed` cone
never on its top). `give` is the momentum a bolted prop (hydrant, bollard,
bench) takes out of the car before it lets go. Every `Strike` reports the
impulse on the car; the game decides whether to apply it.

```rust
use physics::knockdown::{Car, Flat, Kind, Knockdown};
let mut k = Knockdown::new();
let cone = k.add_kind(Kind { half: Vec3::new(0.19, 0.35, 0.19), mass: 3.5, lift: 0.45, pointed: true, ..Default::default() });
let id = k.add(cone, foot, yaw);
let strikes = k.strike(&cars);          // after the cars moved this tick
let moved = k.step(dt, &Flat(0.0));     // or your own `Ground` (floor, walls)
let (foot, rotation) = k.pose(id);
```

Register wide, thin objects with `Knockdown::add_box_kind` to test their
oriented box against the car. Sideways uses this for folding boards so
a car can pass close to the face or clip just one end. Compact objects
registered with `add_kind` keep the cheaper radius test.

Luau games get it as `props` (the fleet's cars are read for them):
`props.kind(name, {half, mass, give, lift, tall, pointed})`,
`props.add(entity, kind)` (the entity's position is the foot),
`props.step(dt, {floor=function(x,z), walls=tag})` once a tick after
`vehicles.step`, returning strikes `{id, kind, point, speed, strength, car,
impulse}` for sounds and effects (it applies the impulses to the cars unless
`push=false`), `props.blast(pos, radius)`, `props.restore_away(points,
seconds, radius, max)` to put props back out of sight, `props.count()` and
`props.standing(entity)`. Collateral Damage's street (`breakables.module.luau`)
uses it with 751 props; Sideways' hay bales, folding boards and start cones use the Rust
module directly and leave the race physics alone.

## Not there yet

- A collision layer for simple games beyond boxes: no meshes or
  heightfields in `kern::collide`.
- Measured anatomical profiles, coupled swing/twist envelopes and skin-aware dismemberment for humanoid rigs.


## Ragdoll joint limits and muscle response

`Ragdoll::set_angular_profile` adds three independent angular limits and
force-based damped motors. Supply parent/child local joint frames calibrated
against an authored reference skeleton, not the pose at death. An
`AngularProfile` supplies hard min/max angles, a separate neutral target,
soft-zone width, weak rest stiffness, edge stiffness, damping and a torque cap.
`Physics::step` updates the motors before each substep. It combines the neutral
spring with an edge spring whose stiffness rises quadratically over the soft
zone; the solver still enforces the hard boundary. Motor forces do not wake a
sleeping body on their own. Removing a rig also removes its passive controls.

With `Ragdoll::set_angular_profile_with_brace`, a joint can also pull briefly
towards a second, bind-relative target. A `JointBrace` sets that target, the
spring and damping, and the time to ramp up, hold and relax. The solver applies
both drives through the same torque cap and hard limits. Forces act between
the two connected bodies. Warp Humans uses this for a protective tuck on a fall.

The Growing Guns profile is game tuning, not measured anatomical data. Its
model assets contain bind transforms and animation, **no** joint ROM or muscle
rest metadata. Bind-relative skin rotations calibrate the joint frames so that
dying mid-run does not redefine neutral. Knees/elbows allow mainly flexion;
hips, shoulders, neck and spine have wider three-axis motion. Rest springs are
weak and torque-limited so gravity and contacts can win. The skin is never
snapped to a neutral pose. The primitive fallback retains its old physics.

The reference is a relaxed, slightly flexed posture, informed by the concept of
[NASA neutral body posture](https://www.nasa.gov/image-article/neutral-body-posture-specifications/),
not a literal microgravity posture forced on a body lying on the floor. Neutral
is not necessarily the arithmetic midpoint of a joint's motion range.
[Rapier joints](https://rapier.rs/docs/user_guides/templates/joints/) provide
limits and motors; the progressive response is implemented here.

Limitations: three independent angular coordinates approximate anatomy; they
are not a coupled shoulder swing cone or a musculoskeletal model. Self-collision
within one corpse is still disabled. Hand/foot articulation, active balance,
and injury-dependent muscle tone remain open. Growing Guns uses its passive profile. Hard
limits are numerical solver constraints and may transiently overshoot under
large impulses. Tuning and tests do not establish anatomical accuracy.


Validation (31 October 2026): 13 physics unit tests pass, including progressive
response at both edges, return to neutral after a torque impulse, limit
overshoot tolerance and exact repeatability. The character test loads all three
roster assets, preserves the initial world skin pose, and steps ten seconds
onto a floor; lifecycle cleanup also passes. A 255-tick headless gameplay
fixture captures alive/death/falling/bending/settled at 960x540 with an explicit
open arena (`games/growing-guns/scripts/character-ragdoll.json`). Static captures
verify presentation at those times, not continuous motion quality, worst-case
performance, every death mode, multiplayer or Quest hardware.


`Physics::raycast_bodies` tests a finite segment against explicitly supplied
body handles at current collider poses, including bodies created before the
next physics step. It returns the nearest body, contact and normal; stale
handles and shapes containing the segment origin are skipped. The caller must
clip the segment against scenery first. Growing Guns uses collision-checked
`BulletPath` events for this and calls `impulse(body, impulse, Some(contact))`
to wake and rotate a hit corpse. Bodies remain cosmetic and penetrable.
