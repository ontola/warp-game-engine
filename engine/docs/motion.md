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

For `grab`, `climb` and `vault`, `grip.y` is the lip height relative to the
feet and `grip.z` the signed distance to the lip along the actor's forward
axis, in metres. Update both as the root moves. `grip.x` changes the hand
half-span from 24.5 cm by up to 10 cm to alternate reach while traversing.
A target out of reach is clamped. Supply `t` in the range 0 to 1.

| Pose | Start | End |
| --- | --- | --- |
| `grab` | Beginning the reach | Hanging from the edge |
| `climb` | Hanging, including a stationary hold at 0 | Standing on top |
| `vault` | Launch from the approach | Feet on the far side |
| `board` | Standing at the door | Seated |

Use `pitch = -1` for the driver's door and `1` for the passenger's door in
the boarding pose. For an exit, reverse progress. The examples in
[parkour](../../games/warp-theft-auto/parkour.module.luau) and
[boarding](../../games/warp-theft-auto/boarding.module.luau) place the root
along the approach and handle transitions back to the normal controller.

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
