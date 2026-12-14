# Spellstorm character and route art

## Repeatable GPU and motion review

Run on the same machine before and after a visual change. Use a fresh,
absolute capture directory outside the checkout for each comparison.

```sh
cargo build --locked --release -p spellstorm-app --bin spellstorm --example spellstorm_bench
python games/spellstorm/tools/compare.py CAPTURE_DIR before all
# Rebuild with the visual change, then run
python games/spellstorm/tools/compare.py CAPTURE_DIR after all
```

Replace `all` with `bench` or shot names such as `wizard fight frost boss3`
for a subset. Shots require FFmpeg. Each sequence uses `--steady-camera`
to omit cosmetic shake and save the camera track. The script compares ticks,
positions, targets and fields of view against the original before encoding.
The four single-element scenes use the simulation's scripted nova. Other
scenes use bots, including a forced encounter and a scripted storm.

The profile runs four bots, HUD on, at native 1920 × 1080 in a single view.
Low sets both `SPELLSTORM_FORWARD` and `SPELLSTORM_LITE`, Ultra clears both.
For each of three repetitions use 180 warmup ticks and 600 timed frames.
Mean wall time covers tick, draw and submission including a final queue
drain. The 1% low is 1000 divided by the mean of the six slowest submission
intervals in milliseconds. This estimates headless pacing without display
sync. GPU timestamps come from a separate run of the same scene using
`app::profile::bench`, excluding HUD and presentation. Compare world digests
and check sample counts before comparing medians. The second profile run
checks the device, settings and simulation digests across repeats and
presets, then saves the individual measurements and medians to
`CAPTURE_DIR/metingen.csv`. The pit profile measures the approach. For
footage of the actual bosses use `boss0` through `boss5`.

Run from the Warp workspace root. These commands render offscreen with seed 7.
Set `SPELLSTORM_NO_HUD=1` for clean images. The default uses the full surface
shader. Set `SPELLSTORM_LITE=1` to check the reduced shading path too.

```sh
cargo build --locked -p spellstorm-app
target/debug/spellstorm shot --portrait --humans 1 --bots 0 --ticks 42 --out wizard.png
SPELLSTORM_ZOOM=0.72 target/debug/spellstorm shot --biome 2 --at 15 --humans 1 --bots 0 --ticks 15 --out crossing.png
target/debug/spellstorm shot --biome 0 --skip --humans 1 --bots 0 --ticks 30 --out gate.png
```

The portrait camera follows the first wizard's heading and is only enabled by
`shot --portrait`. For movement checks use `--bots 1` and replace `--out`
and its filename with `--out-dir frames --from 90 --every 2 --count 30`.

## Character joints

The wizard in `app/assets/kits` has upper arms and forearms in body space.
The rest sleeves point down and each spans 0.25 m. The hands follow the
existing simulated grips. Knees are children of the thighs. The hood follows
the hat node. Cloth weave IDs select seat colours in `view::wizard_cloth`.
The named transforms also drive the fallen pose in `ragdoll.rs`.

The named chest, collar, head, hip and hem groups pivot separately in
`anim.rs`. The shoulder positions feed the arm solver. Keep the cap and face
together when editing the wizard hierarchy.

The wizard filters momentum in world space before projecting braking and
turns into the current pose. The mantle and hem follow the hips and shoulders
on their own clock. Each character uses the actor's damage direction in
local space. The mass adjustment is already in `hurt_k`. The upper body of
a rigged monster takes most of the deflection, with the feet left in stance.
Held items follow the arm solver and the cast origin stays in the simulation.

Each enemy key has an attack in `attacks.rs`. Humanoids layer spine and
shoulder rotations on the motion clips from `rig.rs`. Rigid creatures use
model-space pivots and node groups. Check node ordering when editing these
kits. The shambler bends at the base of its stem, then at the gills. Its
spore burst is cosmetic. Wind progress comes from `Enemy::wind_k` and the
animation releases into a short recovery when the simulation strikes.
The commit point and recovery duration in `Beat::step` vary with the body.
Bosses have a longer return, a gathering light at chest height and a burst
of grit on release. A stun cancels the visual wind-up.

For a reproducible view of an attack, run this from the workspace root.

```sh
SPELLSTORM_NO_HUD=1 SPELLSTORM_ZOOM=0.59 target/debug/spellstorm shot --size 768x432 --humans 1 --bots 0 --spawn shambler --out-dir frames --from 88 --every 2 --count 45
```

Play the frames at 30 fps. The attack tests load all built-in kits and
compare the transforms of visible pieces at rest, wind-up and contact.

## Route geometry and shading

`scenery.rs` builds the arch at `Level::gate_at`, and the island deck from
cross sections perpendicular to the route. Neighbouring boards share a
cross section before applying joint clearance. The post pairs and kerbs come
from `Level::deco`. This geometry is visual only. The simulation owns the
route width, shore, collision and exit position.

Floor chunks in `view.rs` and `surface.wgsl` share an auxiliary buffer layout.
After the level offset and three counts come four floats per path segment,
four per island and three per plaza. Keep the chunk margins at least as wide
as the shader's apron. The masonry flag at stone offset 10 applies only to
built wall blocks. Deck grain uses metre UVs with the first axis along the
board.

## Checking enemy silhouettes

Run the headless Warp app from the repository root with the base mod.

```sh
SPELLSTORM_NO_HUD=1 target/debug/spellstorm shot --bestiary --ticks 1 --frames 2 --size 1800x1500 --out bestiary.png
```

The six columns follow enemy kind order, including training variants. The
last cell shows a posed wizard for reference. Each enemy uses its kit rest
pose and fits its own cell under the same light. Check relative sizes,
motion and contrast in a regular gameplay shot as well.

Add `--bestiary-phase 0.62` to see the loaded poses or
`--bestiary-phase 1.0` for contact. Each cell samples the attack clip and
its pose accents or the articulated creature pivots. It fits the current
pose to the frame, so use gameplay footage to assess stride and scale.

When changing the kit meshes, keep the named attachment points for the
waistcloth, seaweed and hood. The rig binds these pieces explicitly because
their hems can shift the mesh centre closer to another joint.

## Ground detail on the low tier

The road shoulders, remnants of paving, plaza inlays and damp stone
footings are part of the existing surface shader. They add no geometry,
textures, shadow casters or light sources. The inlay uses the nearest
plaza's centre and radius in world space so it spans floor chunks. Bits
4–6 of the floor flags select the compass, tomb cross, salt deposits,
mineral seams, frosted battlements or burnt fissures. Levels without
paved plazas send the final clearing to the shader for ground markings
that blend back into the soil. Keep the dirt
verge inside the path segment margin in `view.rs`.

On lite, the ground shares fine noise for grit, grass and roadside stones,
and stone uses its broad noise for lichen. Dry floors skip puddle noise.
For comparable low-tier shots use seed 7 with the same camera and tick.
Use `--biome 1 --at 101` for the catacomb plaza.

```sh
SPELLSTORM_FORWARD=1 SPELLSTORM_LITE=1 SPELLSTORM_NO_HUD=1 \
  target/debug/spellstorm shot --humans 1 --bots 0 --seed 7 --biome 0 \
  --at 10 --ticks 5 --size 960x540 --frames 12 --out chapel.png
```

## Landmarks and ground wear

`landmarks.rs` builds one shared mesh per base biome. The local positive Z
axis faces into the level. Tall features follow the wall distance gradient
and skip the near cutaway. On the islands the moorings use shoreline and
path clearance instead. Window panes and mineral tips are emissive surfaces
and do not allocate local lights. Placement leaves the simulation RNG alone.

The floor record stores the RGB haze tint immediately after the SDF pointer.
The chunk lists end with a wear flag followed, when set, by a 25 × 25 grid
of bytes. Each row occupies seven little-endian words. The floor's UVs span
the tile from 0 to 1. Adjacent tiles share their final sample so the stain
crosses seams. Wear stays on the ground when an object breaks. This layout
changes both Rust and WGSL, so rebuild the app before previewing it.

For matched previews use the low-tier command above with biome indices
0 through 5 and respective route distances 10, 101, 16, 26, 12 and 20.

The last clearing carries a second set of instanced architectural pieces
in `landmarks/dressing.rs`. From chapel to pit these are lancets, burial
niches, ship ribs, crystal spires, frozen parapets and split furnaces.
The approach, gate and front of the court remain clear. Standards have a
static support and six linked cloth sections in the moving instance pool.
Their shadows stop at 22 m and the cloth is culled beyond 32 m. Low omits
cloth shadows and uses fewer blades in each roadside clump.

Mist and suspended dust use stable world cells, fading at the view boundary.
The keep has falling snow and the pit has rising embers among the ash.
Torch detail falls with distance. Candle intensity, the ground haze and
banner motion use the visual clock, which stops with pause.
