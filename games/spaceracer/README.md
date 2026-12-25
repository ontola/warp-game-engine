# SpaceRacer on Warp

Playable **native development port**, using Rust/Warp and hot-reloaded Luau.
This is not yet a content-equivalent replacement for the original game or a
valid equal-content performance comparison. Source provenance remains pinned
in `port-status.json`; original assets and their attribution are retained.
There is no Godot runtime or Godot build/export step.

## Ships and race modes

In the race menu, use left and right on **Edit pilot** to select P1 through P4.
Choose **Ship** for that seat, repeat for the other pilots, then start a new race.
The host can also set each seat in Splitscreen Club. All six profiles use the
existing ship art. Interceptor is the balanced default.

| Ship | Cruise and boost speed | Thrust | Steering | Grip | Strafe | Wall penalty |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Interceptor | 100% | 100% | 100% | 100% | 100% | 100% |
| Phantom | 107% | 82% | 92% | 78% | 95% | 120% |
| Arrow | 96% | 124% | 112% | 110% | 105% | 118% |
| Titan | 100% | 86% | 82% | 105% | 78% | 60% |
| Viper | 100% | 96% | 105% | 135% | 92% | 110% |
| Comet | 98% | 110% | 108% | 68% | 125% | 100% |

**Party** keeps the configurable combat, energy and respawn rules.

**Grand Prix** is a single competitive race. Boost unlocks on lap two and
costs 22 energy for 1.25 seconds. Repair strips are the only energy source.
There are no weapon pickups, free boosts or respawns. Wall penalties and bounce
start at full strength before ship modifiers. A missed checkpoint allows a
reset for 15 energy. Crashing or running out of energy retires the pilot.
The last human finish or retirement ends the race, subject to the time limit.
Bots still racing at that point are listed as ON TRACK. Finishers rank by
time, then active pilots by progress, then retired pilots by progress.

## Road finishes and scenery

The deck keeps one finish throughout the race. City uses rain-wet asphalt
that mirrors the screens, Forest dry asphalt (stone aggregate, rough, a few
damp patches), Desert sandstone slabs (each its own tone, some cracked) with
dust drifted towards the shoulders, Cell a living membrane whose cell walls
glow in a pulse along the track, and Ocean brushed metal. Ship thrust has
scoured two darker racing lines into every finish. The grandstands take each
world's own material: graphite in the city, timber in the forest, terracotta
in the desert, sea-green alloy in the ocean and pale membrane in the cell,
each under its own roof: timber rafters, sail panels, a swell of wave
plates, membrane domes and the flat neon roof in the city. In the ocean the
waves overhead throw a drifting net of light (`sr_caustics`) on the road
and, wider and softer, on the seabed, and the water scatters blue-green
(`fog_scattering_albedo`). The forest lake is the engine's open water
(`warp_water`) over a map of the lake's depth, so the shallows show the bed,
the shore gets a line of foam and the sun's path glitters. Its waterfalls
are strands that race down, white where they break (kind 30). It reflects
the shore from a live reflection probe per view, captured just above the
water and moved in 120 m steps; the forest runs without screen-space
reflections so no seam shows where those would end. Each world has its own
rail light colour. These finishes are visual only. Boost arrows sit on dark
inlays and repair strips stay green. The markings follow the same lane
bounds as the simulation.

Recessed LEDs brighten near passing ships. Amber chevrons on the outside
rail mark sharp turns. The renderer batches the inserts with each road
chunk in `app/src/circuit_lights.rs`. World-specific scenery lives in `rules/stages.luau`,
including billboard lights, desert balloon groups and drifting jellyfish.

For a reproducible preview, run the native demo on seed 35, Normal, with
`--biome city`, `--biome desert` or `--biome ocean`.

## Choosing a racing line

Watch the left and right labels above the road. Cyan chevrons give speed on
a narrow line near the edge. Green bars restore energy on the opposite side.
Choose before the divider on a split. The first recharge strip stays wide,
as do all ordinary recharge strips on Easy. On Normal and Hard, later strips
can offer both lines if there is enough separation from the next fork.

Ships only leave the road on Hard. On Easy and Normal the road closes the gaps
and ships stay down over crests.

On Hard, JUMP marks a fast branch with a short gap. Follow the chevrons at
speed and enter straight. The launch pad carries your existing sideways
velocity, so a late turn can send you into a rail. The repair branch stays
continuous. The builder checks the landing against the road mesh at four
speeds and keeps both branches continuous if any check fails. Try City,
Hard, seed 31 for a left jump and right repair lane.

## Carrying speed

Hold the throttle and use small steering corrections after a boost or pad.
The ship keeps more of its excess speed until you brake, turn hard or slide.
To exit a drift, release the brake and line up with the road. As sideways
motion settles, steering costs less speed while grip returns.

The chase camera keeps part of the wider boost view above 350 speed units.
This fades with speed independently of boost shake.

## Playtest fixes, 5 December 2026 (round 3)

- The road is a slab, not paper: edge walls 4.5 m deep, a keel under the
  centreline (3.5 m deeper, flat under forks), a light line along the lower
  edge (`DECK`, `KEEL` in visuals.rs). `road-view D` + `scenarios/road-depth.json`
  look at it from beside and below.
- Spectators wear white space helmets with blue visors. About 15% hold
  GO!, heart or checkered signs. Four shared meshes reuse the GPU crowd's
  helmet slot. Review from the track with `spot-close 0`.
- Viewing spots are bigger (loges 34-46 m, five tiers; terraces 42-58 m,
  eight tiers; towers 13-17 m) with open sides: a railing follows the tiers
  down each end (posts, top rail, low glass), slim columns carry the loge
  roof, stairs climb a centre aisle.
- One lock style for every weapon: the railgun's LOCK arrow is gone; railgun,
  missile and sentry targets all get the same brackets (grey when scenery
  blocks the railgun). The railgun circle and every bracket follow the drawn
  (interpolated) ship pose, like the mesh.

## Playtest fixes, 5 December 2026 (afternoon)

See the [Warp prop workflow](../../engine/docs/prop-iteration.md) and [Ocean station LOD measurements](../../engine/docs/log/2026-12-14-observatory-lod.md).

- High graphics adds team flags, inflatable astronauts and hovering cameras
  above the grandstands. Away from the start, the stage reserves space for
  airships, waterfalls, fossil beds, camps and underwater observatories
  before filling the landscape. City trains use existing traffic corridors.
  Each airship uses one animated instance with a tapered hull, swept fins,
  a panoramic cabin and a wraparound racing livery. Both colors share five
  finishes and one generated 256 x 256 panel texture. The hull, fins and
  engine pods reuse it through their UVs. Lights and numbers stay untextured.
  Ocean observatories reuse the panel generator on a rounded pressure hull.
  Their recessed observation deck shares one mesh across all stations.
  Forest cabins sit on tree trunks, and Cell pulses move beside the walkers.
  Ocean fish circle in schools. These details leave the road materials alone.
  Static props share meshes. Moving parts use the existing CPU transform
  update and instanced renderer, with no extra local lights.
- The start venue's grandstands now stand in every world (the cell and the
  ocean had none, so a cell race had no crowd). Each stage logs
  `stage BIOME: venue on|off (graphics ..., phone ..., minimum ...), N spectators`.
- Viewing spots are bigger and closed: loges (24-32 m, four tiers) and
  terraces (30-42 m, six tiers) have full side walls with glass panes and a
  glass balustrade in front; towers (11-14 m balcony) have railings round the
  outer ring and the raised inner dais. `spot-view K` (script command, see
  `scenarios/viewing-spots.json`) looks at spot K from across the road.
- The red "missile on you" brackets frame the whole ship, projected from its
  drawn (interpolated) pose: steady, thicker, no blinking.
- No freeze after A on the results: the next race's renderer (buffers,
  pipelines, explosion volume, crowd upload) is built on the same worker that
  builds the race (`RaceSpec::gpu`), and its first frame only swaps it in.
- Desert cliffs: terraces span more than one 24 m cell, and every terrain
  cell is split along the diagonal whose ends differ least in height
  (`Landscape::split_ad`, the same in the sim and the mesh), so cliff edges
  follow their contour instead of casting sawtooth wedge shadows.

## Elite viewing spots and pre-fire lock marks (5 December 2026)

Every stage (all five biomes) gets 6 to 18 small seeded viewing spots at
seemingly random places beside the road (`elite_spots` in
`rules/stages.luau`): closed loges with a lit roof edge, open terraces under a
sail roof, and slim towers with a round balcony, full of Warp Humans facing
the track. They stand on columns, or hover with a glowing underside where the
ground is far below and in the cell. Placement draws from the track seed
(`seed+7717`), so a seed always gets the same spots; a spot is only placed
where no other stretch of track passes, outside the start venue and away from
jumps and flight sections, and scenery keeps out of it (`venue`). Same
graphics level as the start venue (`venue_on`): phones, Android, the minimum
renderer and medium/low graphics race without them.

The HUD marks the cruise missile's target (the leader it goes for,
`Race::missile_target`) and the sentry gun's (`Race::sentry_pick`, then the
live `sentry_target`) before the shot, with the railgun's green lock brackets
and arrow.

## Grandstands, finish portal and clouds (4 December 2026)

The city, forest and desert stages build a start/finish venue first
(`start_venue` in `rules/stages.luau`): grandstands along both sides of the
straight from 450 m before the line until the track takes off, with up to
24,000 seeded Warp Humans (the engine's `render::crowd`, as in Growing Guns'
stadium) who cheer harder once someone finishes. The stands hang beside the
raised forest road on columns, under cantilevered white roofs with neon edges;
light masts stand behind them, a portal ring with a chequered banner spans the
line, and thin light rings follow over the straight. Scenery keeps out of the
venue (`venue` volumes). The people take the stage's authored ambient
(`Crowd::set_ambient_lux`), so the night city crowd is lit like its stands.
The venue is high graphics only, like Growing Guns' stadium (`venue_on`):
`WARP_GRAPHICS=medium|low`, the minimum renderer, phones, Android and the
browser (unless `?graphics=high`) race without stands and crowd.

Forest and desert use Warp's volumetric clouds and aerial perspective
(`Lighting::sky_volume`). The [shared woodland baker](../../engine/docs/vegetation-architecture.md#baking-species-for-a-fixed-forest)
grows spruce, silver birch, pine and English oak with procedural bark and
alpha-tested leaf and needle cards. Space Racer scales each tree from its
root to 80-650 m. Height and proximity to the forest edge select one of
six forms per species. The clearance probe uses that exact crown.
Trees and their attached platforms stay fixed. `python games/spaceracer/tools/bake_trees.py` builds
just this game's bundle.
`SPACERACER_GROWN_TREES=1` grows them on the GPU forest instead; its budgets
are tuned for 10-15 m trees and fall back to coarse voxel balls at this
scale. The canopy fills such giant crowns row by row (`canopy_fill.wgsl` `large`).

## VR on Quest (5 November 2026, not yet tried on a headset)

`src/xr.rs` runs the same race in VR from the cockpit: the play space rides a
seat on the player's ship (`SEAT`, or `SPACERACER_SEAT=x,y,z` to try another),
the triggers are throttle and brake, the menus show on the head-locked HUD quad
and use the stick and A. Pressing the right thumbstick switches to a level chase view behind the ship (`SPACERACER_VIEW=chase` starts there; `xr-shot --chase`). Motion blur and screen curvature are off. Build with
`python3 engine/tools/build-quest-native.py --game spaceracer --install`.
`cargo run --release -p spaceracer-app -- xr-shot --out stereo.png` renders a
stereo frame from the cockpit on the desktop renderer (not a headset test).
Open: frame rate on Quest (the full renderer, not the minimum one), a level
horizon setting in the menu, a comfort vignette, race HUD on the dashboard.

## Exhaust volume and speed presentation (2 November 2026)

Jet volumes now bend, ripple and vary in length rapidly, independently for each
engine, with their roots fixed to the nozzles. Railgun carries its original
twin-rail model, blue-white beam, expanding rings and endpoint flashes. Its
always-visible aim circle turns green for a clear target; tapping X fires one
50-damage shot. Selection follows the closest target to the circle centre and
the straight shot stops at vehicle hulls, road geometry and scenery. Guide size,
range and the AI aim cone are Luau combat parameters.

Boost light, plume and newly emitted trail strength ease out over 0.55 seconds
(`boost_release` in `rules/jets.luau`). Each trail point retains its emission
strength, so the line tapers continuously after boost. EMP arcs choose fresh
continuous positions across nose, cockpit, wings, nacelles and fins per flash,
instead of using fixed anchors; their existing end-of-effect fade is retained.

Forward exhaust is a bounded 3D gas cone, with a compact white-blue motor core
and a dimmer tapered tail. Countdown shows only the engine lamps; thrust starts
the plume. Boost increases it without covering the vehicle. Sonic vapor uses
soft overlapping billows instead of the angular lattice-noise pattern.
The speed display is calibrated 25% lower; condensation now occurs around
1235 displayed km/h, later into boost, and lasts 0.72 seconds. Actual driving
physics are unchanged. A lower, closer chase camera and stronger acceleration
FOV response are tunable in `rules/effects.luau`.

`scenarios/boost-onset.json` captures countdown, thrust, ignition, crossing and
dissipation. `--profile-no-plumes` omits just the volume plumes for matched GPU
measurements, retaining lamps, lights and other effects.

## Startup, collisions and parity audit (2 November 2026)

EMP vehicles remain solid. Vehicle collisions now use oriented hulls and resolve
packs/rear impacts; boost lightning is a short, aggressive ignition burst.
Crossing the sound barrier briefly produces a hollow, fluctuating vapor cone without
changing boost or covering the centre of the view.
Windows opens without a terminal, shows an icon in the taskbar while loading,
and defaults to fullscreen (`--windowed` opts out). See the dated
[parity audit](docs/history/parity-review.md#source-audit-and-follow-up---2-november-2026)
for remaining startup-animation, signage, menu and environment gaps and tests.

## Growing Guns smoke (1 November 2026)

Crashes and weapon explosions are the engine's shared blast
(`render::blast`, as in Growing Guns and Collateral Damage): animated volume
smoke whose core burns for its first 0.6 s, a flash that falls off
inverse-square to 2.4 blast radii, and dust on the scenery under a blast
near the ground. The blast budget follows the lighting profile.
`baked_explosion_smoke` in `rules/effects.luau` selects it for a new race.
See [the shared smoke implementation](../../engine/docs/baked-explosion-smoke.md)
and the parity review for checks and limits.

## Native 4K performance (1 November 2026)

City reflections now use a surface-area hierarchy with stackless traversal,
retaining every facade and billboard proxy. Two repeated matched comparisons
reduced the measured GPU interval from about 8.6 to 6.2 ms; the reference 4K
image is pixel-identical. Packaging defaults to release. Native measurements
cover all five biomes with one/two views and two city seeds with four views.
This is not a claim of locked 4K/120 FPS: see
[measurements and remaining costs](../../engine/docs/log/spaceracer-native4k-2026-11-01.md).

## Boost presentation (1 November 2026)

Uneven, changing lightning arches now strike the road with soft contact light.
Boost exhaust has a short white-blue core and a dimmer blue tail; distant
engines retain a small luminous halo. Tunable in `rules/jets.luau`; consecutive city/daylight captures and effect
checks are described in the parity review.

## Racing personalities and finish laps (1 November 2026)

AI drivers use six seeded styles with different lines, braking margins, pickup
choices and independent boost timing. Finished cars keep racing and boosting,
with corner braking, animated fins and the existing cinematic cameras. Settings
live in `rules/game.luau`; results remain locked. See the parity review for checks.

## Source restoration follow-up (31 October 2026)

See [the parity review](docs/history/parity-review.md) for restored HUD/visor, cruise guidance
and model, four-angle victory replay, checks and the explicit remaining gaps.
The port remains incomplete. `missile` and `victory` in `rules/game.luau` now
control cruise timing and finish choreography without a native rebuild.

Warp, rotary sentry and powered glide now use the source behaviour and mounted
hardware. `combat` and `warp` in `rules/game.luau` control acquisition/motor values
and the warp speed envelope. See the follow-up in the parity review for limits,
including the approximate unguided bomb preview and native HDR refraction.

Energy-linked paint chips, scratches and scorch now use the retained wear mask.
Critical energy emits soft smoke. Respawn has a smooth camera flight and a bright
bottom-up construction scan (1 November 2026); see the parity review for checks.

Split decks now follow exact smooth gap boundaries with visible inner guards,
matching collision. F12 seed 89502 is covered by a focused capture scenario.

## Flight collision and combat effects (1 November 2026)

Flight now sweeps the finite road ribbons, split guards and tunnel shell instead
of treating nearest-track projections as impacts. Rotated scenery uses oriented
bounds. Scenery and the aircraft hull remain collision proxies, not per-triangle
vehicle contacts. F12 now records flight position, velocity and orientation.

EMP reaches 100 metres in 3D, leaves its owner immune, and disables only nearby
cruise missiles. Hit ships short-circuit with fading blue-white arcs. Firing it
sends a translucent shockwave curtain along the road (scanlines, flickering
filaments, glitch bands, a hot seam on the asphalt and a fainter echo) that
sweeps out to the 100 m range in half a second. The carried EMP is a pulse
generator: a base, a spine wrapped by three stacked glowing field coils and an
emitter cap.
Pickups come one per row, cycling left, centre and right lanes, and rows are
spaced 1750 metres apart (about a quarter of the old three per 1300 m); each
pickup is emissive and carries a pulsing violet halo. Catch-up weighting is
unchanged. On-screen button glyphs are a dark disc with a smooth anti-aliased
ring (`HudDrawList::ring`) and a centred letter.
Sentry tracers consume at most one new shot per owner/presentation and leave
brief surface sparks. Boost lightning decays from a long onset to smaller arcs
with road-contact glows. Warp refraction is stronger, with per-view isolation.
The EMP radius/pickup spacing are Luau gameplay values; arc/warp tuning lives in
`rules/jets.luau`. `scenarios/flight-combat-effects.json` captures these effects.

## Sharp electrical effects (1 November 2026)

World motion blur now runs before SpaceRacer's sprites. Lightning, tracers and
engine emission retain bloom without inheriting the road's motion vector (which
previously made many faded copies of each bolt). Temporal AA was already before
these effects. `scenarios/boost-lightning-sharp.json` captures thirteen successive
120 Hz boost ticks at native 1080p with blur enabled.

## Level shadow cache (1 November 2026)

Every generated level now opts into Warp's shared 4096-square static sun map.
Roads, buildings and trees retain distant shadows as the camera moves. Dynamic
slot pools (ships, weapons, traffic, creatures and debris) stay outside the
bake and keep near shadows. Camera quality changes do not invalidate the map.
The depth texture costs 64 MiB once per level, shared by split-screen views;
source buffers and initial baking have additional cost. A new seed/biome
rebuilds it. This is direct directional light, not baked GI or local-jet light.
Nearby detail still uses live maps and distant foliage is in its rest pose.
`KERN_FAR_SUN_SHADOW=0` provides the previous path for comparison.

## Play and capture

From the workspace root:

```sh
cargo run --locked -p spaceracer-app --bin spaceracer -- --players 2 --fullscreen
cargo run --locked -p spaceracer-app --bin spaceracer -- --demo --seed 31 --players 2 --ticks 750 --shot build/spaceracer.png
cargo run --locked -p spaceracer-app --bin spaceracer -- --script games/spaceracer/scenarios/native-race.json --out build/spaceracer-flow
```

Desktop propulsion audio runs on Warp's audio callback (`app/src/propulsion.rs`).
Every ship has a turbine, throttle-driven exhaust and speed-dependent air rush.
The players' own ships play on the front speakers, with only the air of their
exhaust behind. Every other racer plays from where it flies around the nearest
cockpit, with distance and Doppler: on 5.1 and 7.1 a ship behind you comes from
the rear speakers. Stereo folds that onto left and right.

A boost adds a steady roar and electricity for exactly as long as it shows
(`propulsion::boosting` drives both the lightning and the sound), without a hit
at the start. Pausing fades the engines out. Headless scripts can capture the
stereo mix with an `audio` step: `scenarios/propulsion.json` records idle,
throttle, boost, coast and pause separately. For 12 s with a boost and a rival
overtaking, without a renderer (6 channels for 5.1):

```sh
SPACERACER_AUDIO_PREVIEW=/tmp/jets.wav SPACERACER_AUDIO_CHANNELS=6 cargo test --locked -p spaceracer-app --lib flyby_preview
```

The fan and compressor turn at different speeds. The compressor keeps spinning
after throttle release. Rebuild the four turbine stems in `app/sounds` with
`python games/spaceracer/tools/render-jets.py` (NumPy), and the two boost loops,
made of CC0 recordings (`app/sounds/CREDITS.md`), with
`python games/spaceracer/tools/pick-boost.py build`. The executable embeds the WAVs.

The desktop race mix shares the countdown and finish across all views.
World effects use the closest local cockpit for distance and placement, all
around on a surround output.
Run `scenarios/race-audio.json` with `--script` to capture the start sequence,
six pickups in action, finish and pause. Regenerate the 19 effects
in `app/sounds/cues` with `python games/spaceracer/tools/render-cues.py`
(Windows, NumPy, Windows PowerShell and Microsoft Zira Desktop for the
processed English countdown). Speech is baked into the game at build time.
The combined audio output is limited to -2 dBFS.

Windows packaging (builds only, does not launch or stop another game):

```powershell
./games/spaceracer/tools/build-native.ps1
./build/spaceracer-native/spaceracer.exe --players 2 --fullscreen
```

Packaging defaults to the optimized `release` profile. Use `-Profile dev` for
quick compilation, but use release for performance checks. The headless native
4K profiling matrix and per-frame cost viewer are documented in
[native profiling](../../engine/docs/native-profiling.md).

The packaged executable resolves its adjacent `spaceracer/rules` and
`spaceracer/assets`. Development runs fall back to the source directory;
`--game-dir PATH` overrides both. Seeds are 1–99999. Worlds: `city`, `forest`,
`cell`, `desert`, `ocean`; difficulty: `easy`, `normal`, `hard`.
The existing Splitscreen Club catalog/release is deliberately not switched to this
incomplete port.

Controller: RT throttle, LT brake/slide, left X steer/yaw, right X strafe/roll,
either stick Y grip/nose pitch, B boost, X fire, Y reset, LB/RB side bump.
Start pauses. Menu: up/down select, left/right adjust, Start plays/resumes.
A selects an action. Local launches default World, Difficulty and Track seed to
Random. Left/right selects Random or a fixed value. Start new race resolves only
Random fields and uses every fixed selection; Resume keeps the current race.
Player count is never randomized. Explicit CLI parameters remain fixed, and
headless fixtures retain deterministic defaults (`--random-settings` opts in).
The six seed-selected types remain Grand Circuit (mixed), Underpass (tunnels),
Switchback (tight turns/chicanes), Sky Circus (loops/jumps), Velocity (boost
lanes), and Pipeline (half-pipes/tubes). The menu previews the selected seed's
type immediately. Settings regenerate the world only when starting a race.
Controllers take the local seats; keyboard takes seat one when no pad is present.
Keyboard: W/S throttle/brake, A/D steer, arrows up/down trim, Space boost,
R fire, F reset, Q/E bump, Enter start/pause. F10/F11/F12 are engine debug,
fullscreen and feedback capture. Touch input is not ported.
Two players can share one keyboard in the browser host (G joins the second):
the first drives with the arrows (right Shift boost), the second with WASD
(Space boost).

## Luau / native boundary

Edit [`rules/game.luau`](rules/game.luau). No rebuild for:

- `track`: six recipe families, road width, base radius/stretch, elevation and
  corner ranges, loop radii/positions, tunnels, jumps, sections, boost strips,
  exposed edges. Spans are normalized positions around the lap (0–1); physical
  dimensions are metres. `road_width` is base **half-width**, wave amplitude,
  and additional easy-mode half-width.
- `ai` and `plan`: steering/braking/boost decisions, racing line and pace changes;
  deterministic random samples and geometric observations come from Rust.
- `pickup` and `activate`: rank-weighted items and weapon activation policies,
  including glide bombs that lock on in the air and lob well ahead (`bomb_lob_distance`) on the ground,
  and no warp pickup for the leader.
- `balance`: cooldowns, regeneration, weapon damage/duration, pickup density.
- `menu`: navigation and settings changes.
- `environment`: fallback collision ground and lighting/exposure.
- [`rules/jets.luau`](rules/jets.luau): engine anchors, weapon socket, plume length,
  throttle response, light intensity, heat and trail lifetime. Read on the next race.
- [`rules/stages.luau`](rules/stages.luau): source-based stage composition, building
  families/roofs/posters, traffic lanes, tree age/scale, cell structures, reef
  plants and creature placement. Read when generating the next race.

Rust keeps 120 Hz handling/flight, track tessellation and projection, swept
collision queries, targeting geometry, projectile integration, rendering and
controller/host transport. Race bookkeeping still lives in `sim/src/race.rs`;
it is not claimed to be an all-Luau game. Geometry-specific component formulas
remain native. New gameplay and composition rules default to Luau. Native code
is for renderer/physics integration and bulk numerical kernels, not merely
because a feature is easier to write in Rust. Keep tuning/policy in Luau and
measure before moving scripted logic for performance. For reef planting,
`reefPlantClearance` in `rules/stages.luau` sets slope, root burial and spacing;
Rust tests cached samples of the actual mesh against terrain and road bounds. Luau has a 16 MiB memory limit and execution budget; design
parameters are validated before allocation/generation.

The stage builder uses a separate 96 MiB / 8 million-instruction host; geometry
queries and shared mesh construction remain native. Its source is read on each
new race; it does not regenerate a running track on edit.

Rules poll twice a second. AI, item and menu edits apply live; validated balance
values refresh on reload. Existing timers retain their elapsed state. Track,
scenery and pickup placement edits apply to the **next race**. A syntax error
keeps the previous valid module and logs the failure. A runtime/schema error
pauses simulation with a diagnostic until a valid edit is loaded. A script
edit intentionally changes replay behavior: save the exact rules alongside
any replay/seed used for comparisons.

## Implemented and remaining

The native build connects seeded roads, grounded handling, smooth flight and
landing, physical checkpoints, boost/recharge, side bumps, six racers, automated
recovery, ranks/laps, AI finishing, basic weapon gameplay, mounted items, target
indicators, menus, 1–4 viewports and controller input. Ship control surfaces
animate for humans and AI. City facades/posters and original forest meshes are
retained; exhaust lights illuminate road and ships, with shared Warp explosion
and additive effects. Scenery collision uses swept bounds and ground heights.

This is a **development visual integration**, not full visual parity. Source-based
city blocks, mounted screens, traffic, tall forest trees, shorelines, cell
structures/walkers/membrane, sandstone canyons and underwater reef plants are
now present, including giant animated octopuses, fish schools, jellyfish, mantas
and rising bubble vents. Five retained ship variants are displayed. Sandworm encounters,
full foliage/water animation, remaining visor/weapon optical differences and
original audio still need work. Forest collision uses trunk proxies;
cell/rock proxies are approximate. Vehicle contact is simplified rather than
the original complete rotated hull solver. Weapon tuning and AI behavior need
controller playtesting. No Android or Steam Deck build/hardware claim is made.

Splitscreen Club uses the shared native client: prepare/ready/start/pause/resume/dispose,
exact seat tokens, names, host overlay, finished notification and the optional
SDK6 new-race action. Ready follows scene upload/draw. Faces (including hats),
skin and paint colours update live, including while paused. One cached atlas is
projected onto the nacelle paint; there are no floating face meshes. Names and
profiles are matched by player ID. Fixed race rosters decline instant joining;
changing seats/players in the overlay takes effect through the host's next Prepare.

Host settings are declared and validated by `rules/party.luau`. Laps,
difficulty, world, seed, mode, ships and pickup placement wait for the next race. In Party, boost cost,
energy regeneration and crash recovery apply live; duration affects the next
boost. Graphics presets change LOD error, motion blur and nearby shadows, not
resolution. The app's New race action races the settings again: seed 0 and the
Random world pick anew, a fixed seed or world stays. World defaults to Random
under the host too. Start opens the race menu in the game; only Back goes to
the lobby.

When a race ends the next one (Random fields rolled) builds on a worker thread
behind the results. After two seconds, once it is built, the results show
"A Next race" and A starts it at once; changing settings drops the preloaded
race. The shooter sees "HIT name" for a weapon hit (rocket, glide bomb,
railgun; 15+ energy at once) and "DESTROYED name" for a kill. A hit jet burns
with flame and smoke for `hit_fire_seconds` (`rules/jets.luau`). On a recharge
strip a wave climbs the energy bar and the craft glows green from below.
`scenarios/hit-and-charge.json` captures the hit fire and charging.

Register the packaged native build locally on Windows:

```powershell
./games/spaceracer/tools/build-native.ps1
./games/spaceracer/tools/register-local.ps1
```

Registration backs up `local-games.json` and `shelf.json`, updates only SpaceRacer,
and keeps a stable path for subsequent builds. **Restart Splitscreen Club once** to reload
its library; the script does not interrupt existing sessions. Published catalog
artifacts are unchanged.

The installed-daemon test uses real authenticated process launch, a headless GPU
and synthetic profiles. It checks two/four viewports, live profile changes,
settings and Undo, overlay pause/resume, seat re-preparation and the SDK6 action:

```powershell
python games/spaceracer/tools/test-splitscreen-club.py --daemon PATH/TO/gamenight-daemon.exe --game build/spaceracer-native/spaceracer.exe --out build/NEW-test-directory
```

The daemon must advertise SDK6 for the action check. The output directory must
not exist; the script creates an isolated host store and only stops its own
processes. `--integration-probe DIR` is an explicit headless test mode, never part
of the normal local launch. Tests passed with the installed Windows Preview host;
physical controllers, vibration and desktop foreground transitions remain manual
checks. This does not certify the older downloadable catalog package.

## Native visual revision

The renderer now uses game-owned WGSL surfaces for opaque hull livery, road
panels/markings and roughness, metre-scaled office windows, water normals,
stone and organic materials. Posters use the correct 3-by-2 atlas and face
outwards without mirrored text. Facades have solid ribs/parapets; elevated
roads have edge thickness and visible local-light fixtures. Original leaf
materials use Warp's thin-foliage lighting. Day worlds use the physical sky;
city lighting remains an artistic night setup configured from Luau. Separate
directional ambient probes keep ships/roads legible without brightening the
night sky; they are authored ambient light, not baked scene GI.

The city billboard/window reflection query uses a balanced hierarchy of actual
screen planes and facade boxes, avoiding receiver-grid cuts. It remains a bounded
analytic approximation, not full scene ray tracing. HUD/menu sizes follow output
resolution and use outlined text; 4K presentation and consecutive boost frames
are captured by `scenarios/city-playtest.json`.

Hull paint and canopy now have separate clearcoat/glass finishes with bounded
city reflections. Road roughness is less patchy, and forest lighting uses a
directional afternoon sun with mossy rocks and fern clusters along the route.
Ocean shelves and lighter haze keep its animals visible from the racing line.
Four giant octopus landmarks use bounded GPU skinning (eight continuous arms,
suckers and breathing mantle); placement stays in Luau. Mantles have coarse
collision proxies; animated arms are scenery. Bubbles are small opaque rim-lit
instances, not physically refractive volumes.

Exhaust uses per-view axis-facing plasma, hot nozzle cores, depth-occluded
anamorphic flares, soft fast wisps and short electrical boost discharges.
Throttle lights the nozzle before the countdown finishes; acceleration and
boost lengthen the plume. Braking opens the source airbrake pivots and fires
orange reverse jets. Heat refracts the actual background; bounded 0.38-second
phosphor trails follow the driven path and clear on crash/recovery/teleport.
Effects freeze with race time and shut down immediately during EMP.

Crashes disintegrate the actual hull into bounded spinning fragments, retaining
paint under procedural soot and scorches. Parts use gravity, damped bounces,
small flame/smoke plumes and independent expiry after respawn. Collision is
cosmetic (nearby scenery bounds, terrain and local road plane), not a full
connected rigid-body destruction solver. Explosion light energy is calibrated
for the night scene, with continuous dark smoke and smoother billow geometry.

Optional per-view motion-vector blur uses a fixed shutter with speed/boost
strength, before bloom and HUD. It excludes stationary pixels and rejects
foreground bleed, invalid history, pause and recovery. Split views own separate
targets. Artistic tuning/fragment launches live in `rules/effects.luau`; native
code handles GPU work and bounded collision. Reload on the next race.
`--no-motion-blur` or live `blur off`/`blur on` permits A/B review;
`crash INDEX` triggers a deterministic visual test.
Their bounded local lights follow the same interpolated engine state and create
real specular highlights on roads and nearby ships. Roads now also trace bounded analytic rays against nearby facade boxes and
actual billboard planes, sampling the retained office/poster artwork. This is
not hardware ray tracing or full-scene SSR: thin ribs, traffic and arbitrary
geometry are not included. Full foliage, HUD and effect fidelity remain outstanding.

Reproducible headless measurement (no window):

```sh
cargo run --release --locked -p spaceracer-app --bin spaceracer -- --demo --seed 31 --players 4 --ticks 750 --warmup 120 --bench 360 --width 3840 --height 2160 --out build/spaceracer-bench.json
```

The report includes adapter, geometry counts, scenario/build settings, raw CPU
and GPU frame samples and p50/p95/p99 costs. Warmup and pixel readback are excluded.
These are separate CPU/GPU timings, not interactive FPS or an equal-content
comparison with another engine. See [native profiling](../../engine/docs/native-profiling.md).

## Verification

```sh
cargo test --locked -p spaceracer --lib
cargo test --locked -p spaceracer-app --bin spaceracer
cargo test --locked -p app --lib
cargo check --locked --workspace --all-targets
```

Retained fixtures check 4,800 ground ticks, 1,800 flight ticks, 700 drafting
and 1,680 bump ticks, 18 full ribbons, 90 centreline cases, 1,800 camera ticks
and five landing cases. These run directly against committed data; the retired
Godot extraction tools are not part of the workflow. All original asset bytes
remain unchanged (`assets/manifest.json`).

New tests also check all five stage component sets, scenery/terrain clearance,
triangle-consistent ground heights and swept flight across a terrain ridge.
New tests cover deterministic full-race replay, three AI race completions,
EMP/recovery, swept obstacle contact, script reload/validation, changing road
width without rebuilding, analog bindings and a real loopback Splitscreen Club
WebSocket with sparse seat IDs and pause/resume/dispose. The committed headless
scenario checks two independent controllers, partial throttle, right stick,
paused time, EMP owner exemption and screenshots. This does not prove real
controller feel or production-host compatibility. Captures were reviewed at
1280×720 (one/two views) and 1920×1080 (four views), native rendering. All five
biomes render from the portable package. No steady-frame FPS/4K performance
result is claimed.
