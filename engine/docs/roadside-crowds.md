# Sideways roadside spectators

Native Sideways and the browser race both use [Warp Humans](warp-humans.md).
Fans gather on both sides of the start and finish gates, with smaller groups
along the course and larger turnouts by bends. They face the approach and
wave and hop more energetically as cars come past. Their reactions draw
no random numbers from the race.

## Vehicle contact

Sideways sweeps each car between consecutive 120 Hz poses. The same sweep
tests a spectator and a roadside marker. Recovery, ghost cars and a change
of stage break the sweep. Each spectator can leave the cheering animation
once per stage.

The first hit starts a secondary Rapier world. The person keeps their
appearance as the animation gives way to eleven jointed body segments.
The joint limits and brace settings come from the human rig used by Warp
Theft Auto. Subsequent contacts use moving copies of the cars and nearby
static collision shapes from the level. This keeps the race simulation and
its input replay independent of the number of people drawn.

Up to 24 people can be falling at once. All views share their poses.
Once a person settles on the ground the renderer retains their final pose
and releases their physics bodies. Native F12 captures record
`state.crowds.struck` and `state.struck_markers`.

## Placement

The road furniture and spectators share a terrain and obstacle index.
The browser's separate lists of trunks and rocks feed the same checks as
the native chunks. Each candidate stands 4 to 7.5 metres beyond the road
edge, clear of nearby trees, stumps, rocks and buildings. The check uses
the nearest road section even when two turns come close together. The
toes and heels of both feet need dry support on the collision triangles,
with at most 5.5 cm of height difference. A group can move to another
spot, shrink or disappear where verges are steep, low or crowded.

The stage seeds set stature, clothing, appearance and gesture timing.
Some fans keep their generated shirt and others wear bright team colours.
For a crowd with team shirts, call `Crowd::set_human_shirt` with an sRGB
colour after `set_humans` and before the first `flush`.

## Rendering

One pool of up to 256 people serves all cameras. `Audience::prepare` loads
their identities when a renderer is built. Native startup, tree edits and
new stages use the graphics worker. Each frame, `Audience::animate` sets
the shared crowd excitement from the nearest car-to-spectator distance,
rising from 35% at 48 metres to 100% within 16 metres. The GPU computes
individual poses on the presentation clock, then chooses visible people
and geometry detail for each view. The crowd's pose slots precede the
car range so updating the cars leaves them intact.

The roadside profile calls `Renderer::preload_crowd_detail(gpu, 56)`
after uploading the crowd. The face and clothing mesh is ready on the
first frame. Height is measured in each view's internal pixels. At 50%
render scale a person more than 112 output pixels tall gets that mesh.
Other crowds retain the 170-pixel default and can stream detail on demand.

Opaque people draw before the grass layers take their copy of scene
depth. Foreground blades cover legs while grass behind people stays
hidden. Water tests against the vegetation depth after compositing.
The early meadow visibility optimization defers to the regular visibility
pass in scenes with a crowd.

For a matched native capture without spectators, set `SIDEWAYS_CROWDS=0`
before launching Sideways. Play captures and shot metadata record the
active count under `crowds`.

## Headless checks

Run from the repository root with a fresh output directory per capture.

```sh
cargo test --locked -p cli --bin sideways roadside_crowds
cargo test --locked -p sideways-web --lib roadside_crowds
cargo run --release --locked -p cli --example crowds_gpu -- build/crowd-placement --cpu-only
cargo run --release --locked -p cli --example crowds_gpu -- build/crowd-native --native-only --four-views
cargo run --release --locked -p cli --example crowds_gpu --features render/dlss -- build/crowd-dlss --four-views
```

The CPU example checks that seed 1 has supported groups to film. The
GPU example records 16 frames each of spectator motion and camera motion
at 1920×1080 with selected PNGs. The optional four-view frame is 3840×2160.
The default comparison also requests DLSS Quality. Use `--native-only` on
machines without DLSS. Run GPU checks serially on an idle GPU.

Inspect the images alongside `report.json`. Warp Humans draw in a separate
pass from ordinary mesh picking. The native motion check counts changing
pixels around the projected spectators with wind off. Other overlapping
geometry can also affect this count. The reported GPU times cover the whole
scene and cannot establish the cost of the crowd in isolation.
