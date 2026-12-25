# Sideways

A mixed-surface rally game for Splitscreen Club, running on [Warp](../../engine/README.md).
Up to four players share a 4K output. The 120 FPS target is not yet reached:
in play the render resolution and grass follow the frame rate, towards 120 fps
for one or two players and a steady 60 for three or four (`SIDEWAYS_FPS_TARGET`
overrides, 0 keeps full quality).

`app/` contains the native application, HUD, visuals and Splitscreen Club adapter.
`sim/` contains stages, physics, AI and race state. `determinism/` retains
stable RNG/noise/math behavior without a Godot runtime. Existing Cargo package
names are retained for script compatibility.

## Reading the stage

Each new game draws a route seed and a season. New stages use the next
route in the stream and choose one of the other three seasons. Every driver
sees the same landscape. Recovering a car leaves it intact. Replays record
the chosen season. Seasonal changes affect visibility and scenery, while
the surface and weather still control tyre grip.

For repeatable play pass `play --seed 73 --season autumn`. The season can
be `spring`, `summer`, `autumn`, `winter` or `random`. A fixed season lasts
through stage changes. Shots, scenarios and smoke runs default to summer.
Press **N** in standalone play or choose **New stage** to get a new map.

The one-kilometre sprint links a fast series of bends and a tighter hillside
section across a valley. Their order, direction and shape vary by seed.
Amber chevrons face the approach to sharp turns. The road widens at tight
apexes and rises just before the chequered finish. Keep the car straight
over the crest for the landing. Red start towers and chequered finish
towers frame the road. Where space permits, a timing crew's canopy sits
on short grass beside the line. Look for timber gates and rail fences
beyond the shoulder in the pastures. Canopies and fences are scenery.

* Launch on rutted gravel. The loose shoulders offer less grip.
* Look for white edge lines, reflectors and open fields on the wider asphalt lane.
  The tarmac is smoother and grips best in the dry. Wet weather cuts that
  advantage. Red barns and hay bales stand on level ground in the clearings.
  Look for cross-braced doors, planked siding, rolls of straw bound with
  twine and patches of wildflowers along the verge.
* The narrower dirt tracks run through woodland past stacks of cut timber.
  Rolling resistance is higher here. Steel rails mark bridges. Red and
  white poles mark fords, where the earth turns to mud before the tyres hit the water.
  Both approaches rise above the waterline. The wheels and road mesh share
  the same shallow crossing profile. Water accelerates down steeper reaches,
  piles up against boulders and carries foam and tyre wakes downstream.
  The boulders stay clear of the driving shoulder. Fractured stones,
  damp gravel and clumps of rushes follow the waterline. The grass grows shorter and
  sparser near the banks and road shoulders.
* The outside of a mountain cut has exposed rock layers. Broken slabs
  rise above the crest and loose stone collects at the foot of the cut.
  These details stay outside the driving shoulder and use the terrain
  material on both desktop and web. The collision surface stays the same.
  Behind the forested hills, three distant ridges follow the stage seed.
  Their faces catch the sun and high gullies hold snow. They share the HDR
  panorama or the procedural sky across views and reflections.

Cars can knock down reflector posts, ford poles, chevron signs and flagpoles.
Each marker tips in the direction of the impact, bounces against the bank
and stays down for everyone on that stage. Straw bales on the inside of
tight hairpins, orange cones and folding boards in front of spectator groups fly loose when struck,
tumble and land on the bank, with Warp's shared breakable props
([`physics::knockdown`](../../engine/docs/physics.md#breakable-props-physicsknockdown-luau-props),
the same as Collateral Damage's street). These lightweight markers leave the
car's handling unchanged.

The tyre model, AI speed plan and road shader read the same two-metre
surface rows. Gravel scatters over worn lane markings at a change of surface.
The textures blend over roughly four metres while the tyre model uses the
surface at each contact. The simulation also places the farm and forestry obstacles,
so both versions share their clearings and collision boxes. Groups of
[Warp Humans](../../engine/docs/roadside-crowds.md) watch from the verges
and cheer as the cars pass. A car reaching a spectator knocks them off
balance. The articulated body can hit the moving car and nearby scenery.
The impact and the fallen markers appear in every player's view.

## Play in a browser

Select Sideways on the Splitscreen Club Game Room shelf, or open the Game Room
with `?game=sideways`. The room assigns the seats. Each local driver gets a chase
camera in the shared Warp WebGPU canvas. The browser uses the Rust rally
simulation, tyre effects, engine sounds, rally HUD and original car models.
The browser preset uses one-kilometre stages, textured trees and a bounded
number of grass tufts. A solo driver shares the stage with an AI rival.

To race on one keyboard, press Enter to join the Game Room and G to add the
second driver. On a solo game link, pressing G lets the second driver take
over the AI car on the current stage. Each half drives its own chase view.

| Action | Left view | Right view |
| --- | --- | --- |
| Accelerate / brake | W / S | Up / Down |
| Steer | A / D | Left / Right |
| Handbrake | Space | Right Shift |
| Recover to the road | Q | Period |
| Change camera | E | Apostrophe |
| Start menu | 1 | Enter |

The controls appear on the starting grid and in the Start menu. Solo keyboard
drivers use WASD or arrows, Space for the handbrake and R for recovery.
On a controller use the left stick, RT/LT, A and X. Escape also opens the
rally menu in the main browser canvas.

For a local browser playtest run `python3 engine/tools/build-web.py --sideways --serve`
from the repository root and open <http://localhost:8790/?game=sideways>.
The focused Game Room build is written to `build/sideways-web/`. The standard
`--warp` build includes Sideways on the full shelf. [Browser build guide](../../engine/docs/browser.md#sideways).

## Native playtest

Run from the repository root:

```powershell
cargo run --release -p cli -- play --views 1 --size 3840x2160
cargo run --release -p cli -- play --shared-keyboard
games/sideways/tools/play-dev-windows.ps1 -Views 4 -Size 3840x2160 -Restart
games/sideways/tools/play-dev-windows.ps1 -Restart
games/sideways/tools/play-dev-windows.ps1 -BuildOnly
cargo run --release -p cli -- sim --ticks 45000 --seed 1 --km 2
```

For standalone play, `--shared-keyboard` starts with two views. In a race
already opened with two or more views, press G to share the keyboard.

The launcher builds while an owned playtest runs, then restarts it after a
successful build. Logs and executable manifests live in this game's
`build/dev-runs/`. F4 or F12 opens Warp’s point overlay on a frozen frame and captures its source geometry and driving inputs. Click or tap the problem, or press Esc to resume without a point. Use `warp inspect` for pixel picking and `warp compare` to repeat a drive after a physics or rendering change. [Sideways feedback guide](../../engine/docs/warp-cli.md#sideways-feedback).
Old `engine/build/` runs remain historical evidence.

Grass is Warp's GPU meadow (`render::meadow`, the same grass Warp Theft
Auto's `grass.set` draws) by default since 5 December 2026.
`SIDEWAYS_PROCEDURAL_GRASS=legacy` builds the old photographed ground cover
for comparison; `field` names the default explicitly.

Every car, including AI rivals, presses the GPU meadow down under its
chassis and parts the blades at the sides. The grass springs back over
1.25 seconds of simulation time. A stopped car keeps its footprint and
pausing freezes recovery. All split-screen views share the same trails.
In the browser, nearby grass tufts bend and recover on the same schedule.
Woodland ferns and roadside flowers respond to those same footprints.
Spring adds pale pink and yellow blooms and blue spikes. Autumn brings
dry seed heads, copper oaks and golden birches among the conifers.
In winter, short grass and frost-tipped stems break through patches of
snow on the ground. The mountain snow line drops and the road stays clear.

The GPU meadow defaults to `SIDEWAYS_MEADOW_PROFILE=windswept`: curved blades,
yellow-green tips and travelling noise wind. Six segments smoothly morph into
one triangle over growth-scaled 3â€“6 m; the cooked three-segment cut is unused.
Current r63e code defaults to source geometry through 250 m, fading over
200â€“250 m. `SIDEWAYS_MEADOW_WINDSWEPT_RADIUS` accepts 60â€“256 m and ignores
classic source-band/radius flags. This is an interim source comparison; a
source-derived, terrain-following far layer is proposed but not implemented.
Windswept forces the aggregate off and rejects group cache. Use
`SIDEWAYS_MEADOW_PROFILE=classic` for the previous recipe, the aggregate
experiments below and r62 rounded shading.
See [r63 source equations, runtime choices and measurements](../../engine/docs/log/meadow-windswept-r63.md).

### Tree species

Native Sideways reads `SIDEWAYS_TREE_SPECIES` when it builds the stage. In
play, F10 > Vegetation > Trees > Tree source switches between the forests; the
choice loads a new stage with that forest and holds for later stages.

- `cards` (Warp Vegetation card tier) is the default. The [shared woodland baker](../../engine/docs/vegetation-architecture.md#baking-species-for-a-fixed-forest) writes spruce, pine, silver birch and English oak into `assets/trees/cards`. Each species has six forms that share one foliage atlas per detail level. The same grove density field that shapes the clearings favours open-grown trees at the edges and shade-grown forms in dense patches. A root keeps its form when changing the tree count in F10. The native and browser builds use this selection and the same default wind strength of 0.3. Warp Vegetation attaches foliage to moving branches and lets side branches pivot relative to their supports. On standard trees, individual needles and leaves also flutter about their own bases at 2.6 to 4.3 Hz. See [wind on baked trees](../../engine/docs/vegetation-architecture.md#wind-on-baked-trees). Each tree's needles or leaves appear on crossed alpha-tested cards, standard near and the phone tier far. Both source tiers keep the same trunk origin and procedural bark. Low and medium graphics add Warp Vegetation's [fitted strips](../../engine/docs/vegetation-architecture.md#distant-tree-strips) beyond the phone tier. The stage tints only foliage. Crowns and their shadows stay open at every distance; closed crown tiers (the former `grown` and `grown-low`) were removed on 5 December 2026 and must not return. Distant shadow casters keep full detail (`shadow_distance_lod` 0, as in Collateral Damage).
- `reference` instances the three textured evergreen assets along the road and across the distant terrain (the forest before 5 December 2026).
- `mixed` uses the recipe forest. It draws full branch assemblies near the cameras, foliage cards in the next band and voxel proxies farther out. This path plants the stage chunks and omits the distant forest extension.

From the repository root in PowerShell:

```powershell
$env:SIDEWAYS_TREE_SPECIES = "reference"
cargo run --release --locked -p cli --bin sideways -- play --views 2
```

The optional `SIDEWAYS_VOXEL_TREE_PATCH` experiment requires `SIDEWAYS_TREE_SPECIES=reference` because its volumes use those three source meshes. The browser build has its own forest scene. The switch above selects the native renderer's tree source. `tree_species_compare` and `plant_spray_gallery` inspect the detailed source assemblies. `SIDEWAYS_MEADOW_SPECIES=mixed` selects three windswept grass forms in coherent world patches. See the [vegetation guide](../../engine/docs/vegetation-architecture.md) and [four-player GPU measurements](../../engine/docs/log/2026-11-29-sideways-vegetation-performance.md).

The current [r64 grass experiment](../../engine/docs/log/meadow-edge-grain-r64.md)
adds two opt-in flags: `KERN_MEADOW_SPATIAL_FILTER=1` filters distant rendered
RGB while preserving grass alpha exactly; `KERN_MEADOW_EDGE_SHADOW=1` adds
source-accepted basal contact on terrain/road. Filtering runs only on native
source grass without TAA/DLSS. Wind and current lighting remain live; far
geometry cost and silhouette aliasing remain. A static far crop shows less
contrast and a brightness shift. Combined native 4K captures and selected wind
poses completed; user acceptance is pending.

For the matched r64 preview, pass
`-DebugUiScript games/sideways/scenarios/windswept-grass-edge-settings.json`
to `play-dev-windows.ps1` with one native 3840Ã—2160 view. The launcher copies
and hashes this script. It sets session grass size 1.6/density 1.0 through the
debug UI and closes the panel; the saved size 2.0/density 0.55 baseline stays
unchanged. Verify the resolved values in capture metadata after launch.

```powershell
games/sideways/tools/register-splitscreen-club-windows.ps1 -PackageDirectory C:/path/to/package -ReferencePlaytestManifest C:/path/to/dev-run/iteration.json -DebugUi
games/sideways/tools/test-register-splitscreen-club.ps1
```

The package must include its verified executable, game assets and DLSS runtime.
The helper copies the complete preview graphics profile, remaps packaged asset
paths, preserves other games and backs up registration changes. `-ValidateOnly`
reviews without writing. It does not launch or stop Splitscreen Club. Its default is
4K output with DLSS Performance; Splitscreen Club supplies the actual player count.
These flags remain scoped to the registered preview, not engine defaults.
After launch verify the log identifies `GPU meadow`, `full terrain field` and
`no photographed grass or CPU tuft pool`; process startup alone is insufficient.

Four-player developer launches now select **DLSS Performance** unless `-Upscale`
is explicitly supplied. One 4K output contains four panels: the measured input
is 958x538 per panel, reconstructed to 1916x1076 after divider margins. The HUD
uses output resolution. Actual dimensions are reported by DLSS capture metadata.
Use `-Upscale native`, `dlss-quality` or `dlss-balanced` to override; one to three
views keep their previous native fallback. This launcher validates the optional
NVIDIA SDK/runtime and builds with `render/dlss`; missing support is an error,
not a silent native fallback. Generic packaged builds still require explicit
DLSS support before requesting it. The launch manifest records mode and source.

This follows the user's 27 October request to use DLSS for four players. It does
not accept other graphics experiments or reduce the output resolution. The
[r55 sweep](../../engine/docs/log/resolution-sweep-r55.md) and
[r56 grass trial](../../engine/docs/log/meadow-band-r56.md) already used DLSS;
their 27-33 ms Performance results are not native-1080p-per-player measurements.

An experimental earlier-grass tier is available for controlled comparisons:
`KERN_MEADOW_AGGREGATE=1`, `SIDEWAYS_MEADOW_SOURCE_BAND=25,35`, and
`KERN_MEADOW_AGGREGATE_HALF_RES=1`. The last flag reduces only the aggregate
depth/material/lighting targets to half their internal width and height. Source
grass and the final merge stay at full internal resolution; world placement,
density, color, wind and the 160-180 m outer fade remain unchanged. The merge
uses full-resolution opaque depth and reconstructed motion. This is an optical
approximation and stays off by default. The [r57 measured comparison](../../engine/docs/log/meadow-half-resolution-r57.md)
saves 1.89/3.87 ms total GPU interval, but visibly smears distant grass/ground.
It is not visually equivalent or accepted for default use; temporal acceptance
also remains open. Moving the existing aggregate closer alone did not save time.
It cannot be combined with `KERN_MEADOW_GROUP_CACHE`. Captures record the actual
aggregate target dimensions, ratios and allocated target bytes for every view.

`KERN_MEADOW_AGGREGATE_SAMPLE_PRUNE=1` is a separate full-resolution experiment:
skip zero-weight directional reads and fetch the selected surface payload once.
It reduces aggregate time 15â€“21% in the [r58 comparison](../../engine/docs/log/meadow-sampling-r58.md),
with exact captured depth/motion and coverage masks and no newly observed blur.
It stays off by default and is incompatible with the experimental group cache.
`KERN_MEADOW_CAPTURE_RAW=1` saves pre-DLSS layers alongside scenario captures;
it performs synchronous readback and is for explicit diagnostics only.

`KERN_MEADOW_CONTACT_AO=1` separately enables soft grass-root contact footprints
in terrain diffuse skylight. It follows canonical root placement, live size and
density, and adds no shadow pass. Direct sun and headlights remain unchanged.
The [r59 OFF/ON comparison](../../engine/docs/log/meadow-contact-ao-r59.md) found no
large cost increase above run variation; the daylight effect is subtle.
It remains off by default, without claiming directional grass shadows.

`SIDEWAYS_MEADOW_BLADE_SHADING=rounded` is an opt-in grass appearance experiment:
smooth blade normals along the curve and round them across the width, including
every source LOD and the rebuilt distant atlas. It requires the GPU meadow
(`SIDEWAYS_PROCEDURAL_GRASS=field`). Unset or `flat` retains existing shading.
Placement, geometry, colour and wind stay the same. The launcher and captures
record the mode; replays reject a mismatch. See [r62 details and validation](../../engine/docs/log/meadow-rounded-shading-r62.md).

The latest measured developer optimization paths are an explicit opt-in:

```powershell
games/sideways/tools/play-dev-windows.ps1 -Restart -WorkReduction -Upscale dlss-quality
```

`-WorkReduction` enables one grass geometry submission, skipping opaque terrain
lighting hidden by fully opaque grass, and spatial headlight-caster selection.
The launcher records their effective settings and restores the parent process
environment afterward. These preserve the existing source appearance rather
than adding new visuals; exact full-image acceptance is still incomplete.
See [r47 measurements](../../engine/docs/log/meadow-work-r47.md) and
[r48 measurements](../../engine/docs/log/render-traversal-r48.md). Gains vary by
scene and must not be added together or presented as an 8.33 ms result.
The experimental world-volume trees remain disabled; see
[r50 rejection and next steps](../../engine/docs/log/world-foliage-r50.md).

Developer playtests default to fuller tree crowns (`-TreeFullness 1.25`, range
1..1.35) and tree occlusion culling. Use `-TreeFullness 1 -TreeOcclusion:$false`
for the reference settings. Explicit parameters take precedence over inherited
`SIDEWAYS_TREE_FULLNESS` / `KERN_TREE_OCCLUSION` (`0` or `1`), then launcher
defaults. The manifest records the resolved values and their source; the helper
restores the caller's environment after building or starting the game. Actual
constructed settings are in capture metadata; culling requires cluster buckets.

Sideways loads its saved vegetation baseline from
[`data/render-baseline.toml`](data/render-baseline.toml): trees at 150% size,
45% population and crown RGB 100/115/90%; grass at 200% size, 55% patch count,
RGB 130/90/130%, 4 px source LOD error and 100% draw range. These are the last
applied settings from the 26 October playtest, not Warp engine defaults.
The earlier 15% grass count is retained in the file as a named reference only.

The preset applies at startup before graphics resources are created. Applied
tree edits carry to subsequent stages, including matching native trunk
collisions, canopy and shadow resources. Reset restores the saved preset;
pending tree edits require Apply and do not become the next stage's settings.
Interactive edits are session-local and do not overwrite the file. To change
the persistent preset, edit the game's data file; bundles use the copy beside
the executable through the normal `SIDEWAYS_GAME_ROOT` locator. Weather,
time of day and lighting are not part of this vegetation preset. Historical
benchmarks used their recorded settings; do not compare them as identical
configurations to this new baseline.

For an authored-source fixture, explicitly set `SIDEWAYS_RENDER_BASELINE=authored`
(`saved` or unset selects the saved preset). Captures record the mode and all
resolved values. Authored mode keeps neutral grass/tree settings and leaves
packed voxel/branch/world experiments untouched; tree editing is unavailable
there. A non-neutral saved tree preset fails explicitly for such scenes, rather
than changing their source while retaining stale packed assets.

Controls: left stick steers, RT accelerates, LT brakes/reverses, A handbrake,
X reset, Y camera, right stick look around, Start menu.

The [r60 handling trial](docs/history/handling-grip-r60.md) selects
`tyre_grip_scale = 1.12` and `lateral_peak_scale = 0.80` in the `base` car
of [`data/cars.luau`](data/cars.luau), for more grip and earlier lateral bite.
Both accept finite values from 0.5 to 1.5; `1.0/1.0` restores the original
tuning. Edit the game's data copy: the next stage (N, or the end of this one)
and Splitscreen Club Prepare read it again; a file with an error keeps the cars
from before and says why on screen.
Flat-gravel tests show about 10% less sideways travel, with subjective driving
acceptance still pending. Physics remains 120 Hz with four substeps.

The engine debug Lighting submenu includes **Highlight bloom** and a draggable
**Bloom strength** control (4% default, 0-20%). Bloom softens bright lamp cores
after reconstruction and before AgX; it does not increase how strongly the
lamps illuminate the road. Rear/brake/reverse lights and exhaust flashes now
provide short-range environmental light without additional shadow maps.
See [r51 evidence and limits](../../engine/docs/log/local-lights-and-vegetation-r51.md).

For the explicit classic profile, developer playtests also enable distant grass
(`-MeadowAggregate`). Detailed
grass blends into a source-derived surface cache over60â€“80m; it fades into
matching terrain colour over160â€“180m. This is a directional surface atlas,
not voxel rendering. Use `-MeadowAggregate:$false` for the source-only reference.
An explicit switch overrides inherited `KERN_MEADOW_AGGREGATE`, then the launcher
default applies. `SIDEWAYS_MEADOW_SOURCE_RADIUS=100` retains the previous source
range for comparisons; valid values are60..100m. Captures report actual settings.
For an opt-in earlier handoff, `SIDEWAYS_MEADOW_SOURCE_BAND=40,50` sets independent
start/end metres and takes precedence over an inherited source-radius override.
It requires the aggregate, accepts finite `0 <= start < end` with `10 <= end <= 100`,
and leaves the 160â€“180 m outer fade unchanged. Unset it to restore the existing
radius-override/default behavior (normally 60â€“80 m). Captures record the authored pair and its origin; the live grass
distance control still scales both the source band and outer fade together.
This comparison setting has no visual or performance acceptance yet.
The current iteration improves coverage but retains a faint grid pattern on
some distant slopes; it is not a complete pop-in or120FPS solution. See the
[r39 results and limits](../../engine/docs/log/meadow-distance-r39.md).

Distributions place `assets/` and `data/` beside the executable.
`SIDEWAYS_GAME_ROOT` explicitly selects another game root; the source checkout
is a development fallback. Keep [CREDITS.md](CREDITS.md), asset licenses and
the font notice with distributions.

```powershell
python engine/tools/run-frame-scenario.py games/sideways/scenarios/fourplayer-route.toml --exe C:/path/sideways.exe --out C:/temp/new-run
games/sideways/tools/test-play-dev.ps1
```

See the [diagnostics guide](../../engine/tools/frame-budget.md) for measurement
contracts. Splitscreen Club acceptance tools are in `tools/`. The Godot implementation,
oracle comparison and export pipeline are removed.

## Reuse a street car in Sideways

A rally model can use Collateral Damage's cooked, detachable body panels. The body model uses axle-centred metres and points towards negative Z. Assemble a single rally body with the four wheels of a donor that matches its axle spacing, track and tyre radius. This example mounts the Comet body and its silver wheels at the Toyama's axle positions. Omit the last two inputs to use the rally donor's own wheels. Run from the repository root with Blender on the path.

```sh
blender -b --python-exit-code 1 -P games/sideways/tools/assemble_rally_car.py -- games/warp-theft-auto/assets/cars/sport-pearl.gltf games/sideways/assets/cars/toyama_xr.glb games/sideways/assets/cars/rally-comet.glb games/warp-theft-auto/assets/cars/silver-wheel-left.gltf games/warp-theft-auto/assets/cars/silver-wheel-right.gltf
```

Set the rally car's `model` field in [cars.luau](data/cars.luau) to `res://assets/cars/rally-comet.glb` to drive that shell. Sideways animates the four wheels from its own suspension and shades the paint with its existing car material. Rally handling comes from the chosen `CarSpec`; exhaust and engine timbre come from [sounds.luau](data/sounds.luau). Retain the credits for any donor meshes when distributing the export.
