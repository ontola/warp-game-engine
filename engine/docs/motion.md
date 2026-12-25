# Warp Motion

Run [the motion lab](../../games/motion-lab) for a working Luau example.
The game supplies the path and collision response. The visual pose follows it.

## Feet on a height field

Keep a separate walker for each actor. Create it in init, keep it in a
module local, and call it once per simulation tick. The walker stores the
stance anchors, the current swing and the filtered orientation.

```lua
local walk
local function init()
    walk = motion.walker("spider", true)
end

local function ground(x,z)
    return 0.1 * math.sin(x + z)
end

local function tick(dt)
    state.z = (state.z or 0) + dt
    local pose = walk(vector.create(0, ground(0,state.z), state.z), 0, ground)
    -- Use pose.center and pose.rot for the torso. Each pose.legs[i] gives
    -- world-space hip, knee and foot positions plus a planted flag.
end
return { init = init, tick = tick }
```

The body faces +Z at yaw zero. Y is up and distances are metres. The optional
function returns the floor Y at world X,Z. Omit it for a flat floor at pos.y.
The torso basis is available as right, up and forward. [Rigid part example](../../games/motion-lab/models.module.luau).

The first argument can be `"robot"`, `"spider"` or a table with height,
stride, lift, swing_time in seconds and a legs array. Use 2 to 32 entries.
Each entry contains a hip offset relative to the torso, a stance offset
from the body on the ground (X,Z), a knee pole direction, upper and lower
lengths, and a zero-based group below the number of legs. Offsets and poles
are vectors in the local frame. Give the legs at least two distinct groups.
Members of one group step together. The foot furthest from home triggers
the next group. Turning in place also triggers steps.

A planted foot stays fixed in world space. A two-segment limb stops at its
reach limit and reports planted=false if its target is unreachable. Use a
static, single-valued floor. Moving supports, walls and dynamic balance need
other constraints. A large teleport resets the gait. In Rust, use
[`body::motion::Walker`](../crates/body/src/motion.rs) directly.

### Swing clearance

The optional second argument enables a four-weight linear regression.
At liftoff it uses five terrain samples to estimate how high the swing arc
needs to be. It can increase the normal lift, up to 45 cm of predicted
clearance. The foot is also checked against the actual ground each tick.
The default is off. Refit and evaluate the coefficients with
`python engine/crates/body/tools/fit_clearance.py`. The reference data is
synthetic, including slopes, steps and raised stones. No external weights,
runtime or online training are required.

## Humans

```lua
humans.set(id, {pos = feet, yaw = yaw, motion = true, grounded = onFloor})
```

Pass actual post-collision foot position and a ground flag each tick.
The optional layer operates on walk and idle. It uses velocity changes for
lean, pauses stride in the air, blends in the built-in jump capture and
compresses the hips on landing. The leg solver preserves the sampled shoe
positions during compression. Use `humans.hit(id, direction)` for a separate
impact impulse. The game decides when the impact occurs and whether to
switch to ragdoll. The layer defaults off and is local to the actor's host.
Its parameters are outside the network snapshot.

### Ledges and vehicle seats

The game owns movement and collision. Supply the feet position, yaw and
pose progress each tick. The renderer solves both limbs on each side
independently using the fitted lengths and interpolated targets. The
existing human snapshot carries the pose, progress, grip and pitch.

```lua
-- Hang facing +Z with the ledge 36 cm ahead of the feet.
humans.set(id, {pos = edge - vector.create(0, 1.80, 0.36),
    yaw = 0, pose = "climb", t = 0, grip = vector.create(0, 1.80, 0.36)})
```

For `grab`, `climb`, `climb_up` and `vault`, `grip.y` is the lip height
relative to the feet and `grip.z` the signed distance to the lip along the
actor's forward axis, in metres. Update both as the root moves. `grip.x` is
the distance travelled along the lip since the hang began, towards the
actor's +X (its left). The hands move over each other from it: one wrist
stays planted while the other lifts off and moves, a 28 cm stride at a
time, so stopping leaves both hands on the lip. Reset it when the climber
takes a new hold. `support.x` is how far the lip sticks out of the wall;
under about 12 cm the fingers hook over the edge instead of lying flat,
and 0 means a deep top. A target out of reach is clamped. Supply `t` in
the range 0 to 1.

| Pose | Start | End |
| --- | --- | --- |
| `grab` | Beginning the reach | Hanging from the edge |
| `climb` | Hanging, including a stationary hold at 0 | Standing on top |
| `climb_up` | Hanging from a lip `support.y` metres below `grip` | Hanging from the lip at `grip` |
| `vault` | Launch from the approach | Feet on the far side |
| `board` | Standing at the door | Seated |

In `climb_up` the right hand reaches first and the left lets go of the old
lip once the right one holds the new one.

Use `pitch = -1` for the driver's door and `1` for the passenger's door in
the boarding pose. For an exit, reverse progress. The outside hand (the
left one on the driver's side) holds the door: pass the handle's position
in the actor frame as `grip` and how firmly to hold it, 0 to 1, as
`support.x`, and move the handle with the door. The hand pulls the handle
from the street and the inside pull from the seat. When the handle is just
beyond the arm, the body leans from the waist; once a long door swings
further than that, the hand lets go, and takes hold again when the door
comes back within reach. The examples in
[parkour](../../games/warp-theft-auto/parkour.module.luau) and
[boarding](../../games/warp-theft-auto/boarding.module.luau) place the root
along the approach, swing the door slowly while it is held and handle
transitions back to the normal controller.

### Pushing a door

`pose = "push"` keeps the walk and puts one palm flat on a surface at
`grip` (actor frame, metres from the feet), fingers up, with `t` from 0 to
1 as the weight. A positive `grip.x` uses the left hand. Collateral Damage's
[doors](../../games/warp-theft-auto/doors.module.luau) turn each glass leaf
just far enough to keep its push bar at the walker's palm, so the hand
opens the door as the walker arrives and lets go once through.

### Balancing

`pose = "balance"` is the walk with the knees giving and the arms going
out to the sides, elbows bent, the chest a little over the feet; `t` from
0 to 1 says how hard the footing works. Collateral Damage's
[car_deck](../../games/warp-theft-auto/car_deck.module.luau) uses it for a
player standing on a car. The rider stands on the car's baked coachwork
sections (bonnet, windscreen, roof, boot), not its box, and is carried by
the spot under the soles. The legs follow the car's acceleration up to
what friction allows (0.62 g on level metal, less on a slope), against the
wind of the car's speed; beyond that the rider slides. Off the roof's edge
the skin drops far steeper than the soles hold, so a slide ends over the
side, the bonnet or the boot. Leaving faster than 4.5 m/s over the road
makes the rider tumble (ragdoll).

### Fingers

A full-detail pool with `fingers = true` poses two joints per digit for
what the hands are doing: loose at rest, wrapped round a grip for `hold`
and a driver's wheel, a fist for `punch` and `jab`, open for `pat`,
`shove` and `wave`, flat on a lip or hooked over a narrow sill while
climbing, hooked round the door handle while boarding, and open on a
door being pushed. The shapes
blend with the same weights that move the wrists. Collateral Damage's
players and the patrol officer use it.

## Decorative GPU swarm

```toml
[motion_swarm]
origin = [0, 0, 0]
count = 1000
scale = 1.0
```

One optional swarm per scene. Count ranges from 1 to 1000 and scale from
0.01 to 100. Place a flat floor at origin.y. At scale 1, allow 42 metres
around the origin for the full swarm. Eight compute invocations per walker
pose a shared torso and sixteen leg segments from the interpolated clock
before rendering. Alternating circular lanes and midstance targets give
repeatable motion. All views share the same instance buffer. These walkers
have no individual gameplay entities, collisions or terrain probes.
Enabling the swarm selects the full visibility renderer even at low quality.
