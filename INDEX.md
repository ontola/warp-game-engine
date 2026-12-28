# Warp index: what exists, per game, and what you can reuse

Read this before you make a model, a sound, a generator or a piece of game
logic: it may already exist in another game or in the engine. Each entry says
where it lives and whether another game can take it.

- **[reusable]** means generic enough for another game as it is (copy it, or
  better, lift it into the kit or engine first and use it from both).
- **[shared]** means it already lives in the kit or engine, so use it from there.
- Licences: keep a game's CREDITS file with anything you copy out of it.

**Keep this file current.** When you add, move or share an asset set, a
generator or a module that another game could use, update its line here in
the same commit. When you lift something into the kit or engine, move its line
to "Shared layer" and mark the old copies. `engine/tools/test_index.py` fails
when a game folder, kit library or template is missing from this file.

Contents: [Shared layer](#shared-layer) ·
[Rust games](#rust-games) · [Luau games](#luau-games) ·
[Labs and demos](#labs-and-demos) · [Lobby](#lobby) ·
[Asset pipelines](#asset-pipelines) ·
[Duplicates and lift candidates](#duplicates-and-lift-candidates) ·
[Find by need](#find-by-need)

## Shared layer

### Kit (`require("kit/NAME")`, `engine/crates/warp/kit/`, guide `engine/docs/kit.md`)

Use these before writing your own. A game's own `kit/NAME.module.luau` overrides one.

| Library | Gives |
| --- | --- |
| `controller` | movement for a body: platformer, walker, third person, kart |
| `camera` | one rig per view: chase, side, top down, first person |
| `ui` | HUD pieces (score, bars) that scale per split-screen view |
| `round` | couch match flow: countdown, play to score or time, results, next game |
| `bot` | bot inputs shaped like a player's (`walk_to`, ...) |
| `timer` | timers, cooldowns, tweens, easing on game time |
| `weapon` | hitscan guns (rate, spread, ammo, reload), health, tracers |
| `face` | the players' profile pictures on 3D things: discs, medals, waving banners, any cloth |
| `util` | `forward(yaw)`, `right(yaw)`, constants |
| `footprint` | floor plans as convex cells and edges in metres |
| `building` | walls, stairs, levels from footprints (`engine/docs/building.md`) |
| `masonry` | batched static detail: leaves, slats, arch stones, roof tiles |
| `crowd` | bounded set of Warp Humans for any population, stable for streaming |
| `daycycle` | shared clock driving `sky.set_time`, `lampLevel` for street lights |
| `car_damage` | four-zone crush profile for cars |

Templates (`warp new NAME --template X`, `engine/crates/warp/templates/`):
`fps` (Frag Yard, split-screen deathmatch with bots), `platformer` (Coin
Climb, tower of coins). No template: `engine/crates/warp/starter/` (same as
`games/hello-warp`, with `types.d.luau` for the whole Luau API).

### Luau built-ins (`engine/crates/warp/src/api.rs`, reference `engine/docs/warp-cli.md`)

- `world`: spawn cube, pane, sphere, capsule, outline, wire, glTF path; parenting, raycast, `move` (character mover), `separate`, `mesh`/`reshape` (generated meshes), `heightfield`, `.lods.json` LODs.
- `fx`: `explosion` (the one shared explosion, `render::blast`), `flame`, `exhaust_smoke`, `burst`, `ring`, `water`, `spray`, `dent`, `gib_mist`.
- `vehicles`: the shared four-wheel car solver (`vehicles.rs`, `engine/docs/physics.md`). `props`: breakable street props on `physics::knockdown`.
- `humans`: Warp Humans pools from `[humans.*]` in game.toml, poses, traversal (grab, climb, vault, board), hands, ragdolls, distant crowds (that can walk, run, flee and lie down along a line on the GPU: `kern::walk`, `Crowd::set_walk`, `render/examples/walkers.rs`), suits and a cyclist's kit (`tailoring`) (`engine/docs/warp-humans.md`; every profile field in `games/human-portraits/game.toml`). `motion.walker`: foot placement (`engine/docs/motion.md`).
- `plants.grow` (grown GPU trees), `grass.set` (GPU meadow), `sky` presets, `set_time`, `clouds`, `light`/`post`/`lights`, `camera` (cuts, dynamic split, depth of field).
- `sound`: the game's `sounds/*.luau` synth patches, 3D (`engine/docs/audio.md`). `hud`: text, shapes, prompts, Splitscreen Club faces.
- `cells`: falling sand, water, lava with chunk meshes. `storage`: JSON saves. `phone`: phone companion. Stories (`apply_story`), mods (`engine/docs/mods.md`), online (`engine/docs/online.md`), live MCP (`engine/docs/live-control.md`).
- Shader hooks: `surface.wgsl`, `lighting.wgsl`, `finish.wgsl` per game (`engine/docs/materials.md`).

### Engine features for Rust games

| Feature | Where | Guide |
| --- | --- | --- |
| Shared explosion, smoke, flash | `render::blast`, `render::fx` | `engine/docs/baked-explosion-smoke.md` |
| GPU sparks, shards, slot particles | `render::gpu_particles`, `debris`, `particles` | `engine/docs/gpu-particles.md` |
| Stadium/roadside crowds, reactions, gibs | `render::crowd*` | `engine/docs/roadside-crowds.md` |
| Warp Humans | `render::humans` | `engine/docs/warp-humans.md` |
| Car exhaust, headlights, rear lamps | `render::exhaust`, `headlights` | `engine/docs/exhaust-effects.md`, `car-headlights.md` |
| Wheel dust and gravel, tyre marks | `render::wheel_particles`, `tracks`, `physics::vehicle::wheel_fx` | `engine/docs/wheel-particles.md`, `persistent-tyre-marks.md` |
| Car physics (tyre file, surfaces, ESC) | `physics::vehicle` | `engine/docs/physics.md` |
| Trees that can be cut down, and stand again without a rebuild | `Fly::fell`, `Fly::raise` in `engine/crates/app/examples/terrain_fly.rs`, `terrain_fly/felling.rs` | `engine/docs/vegetation-architecture.md` |
| Breakable props, ragdolls | `physics::knockdown`, `physics::ragdoll` | `engine/docs/physics.md` |
| Procedural terrain, regions, zones, rivers that run downhill, overrides | `render::procedural_terrain`, `terrain_field`, `regions`, `zones`, `rivers`, `overrides` | `engine/docs/terrain.md` |
| Forests, grown plants, grass, far forest | `render::recipe_forest`, `plant_growth`, `meadow`, `far_trees` | `engine/docs/vegetation-architecture.md` |
| Stone walls and surfaces, rock dents | `render::masonry`, `quarried_block`, `stone_surface`, `dents` | `engine/docs/stadium-masonry.md`, `stone-surfaces.md` |
| Water | `render::water` | `engine/docs/water.md` |
| Sky, daylight, clouds | `render::sky`, `daylight`, `atmosphere` | `engine/docs/atmosphere.md` |
| GPU spider swarm, sprites, rigid-part animation | `render::swarm`, `sprites`, `baked_animation` | `engine/docs/motion.md` |
| Body motion, CC0 mocap clips | `body` crate | `engine/docs/animation.md` |
| Synth, engine voice (29 engines, four to twelve cylinders), tyre sound, samples | `audio` crate | `engine/docs/audio.md` |
| Music beat | `beat` crate | `engine/docs/beat.md` |
| Buildings from glTF/IFC, room light | `architecture` crate | `engine/docs/architecture.md` |
| Round results, roster changes, menus | `app::round_flow`, `session::RoundRoster`, `app::ui` | `engine/docs/game-api.md` |
| Background builds, never-freeze | `render::precook`, `Frame::set_renderer` | `AGENTS.md` (Never freeze) |

### Engine assets (`engine/assets/`)

- `fonts/`: Barlow, Barlow Condensed (OFL). [shared]
- `fx/`: baked explosion smoke (MIT, `engine/tools/bake-explosion-smoke.py`). [shared]
- `humans/`: Warp Humans mesh, appearance, strand guides (MakeHuman, CC0); `humans/rig/` player skeleton and animation. [shared]
- `sound/ir/`: exhaust impulse responses (engine-sim, MIT). [shared]
- `*.kmesh`: fir trees a/b/c near/mid, fern, mossy rocks, stump (Poly Haven, CC0). [shared]

## Rust games

### Sideways (`games/sideways`): rally, 1-4 players

Packages `sideways` (sim), `cli` (bin `sideways`), `gdcompat`, `sideways-web`. Credits `games/sideways/CREDITS.md`.

- **Assets**
  - Cars `assets/cars/{asti_stradale,mv6,toyama_xr}.glb` (CC BY 4.0, attribution), paints in `data/car_materials.luau`, specs in `data/cars.luau`. Collateral Damage already reuses them. [reusable]
  - Trees: 8 card trees `assets/trees/cards/*.glb` (made by `games/bake_woodland.py`; planted as a streaming forest by `engine/crates/app/examples/terrain_fly/card_forest.rs`), fir `.kmesh`, bark/twig/impostor textures. [reusable]
  - Props `assets/props/` fern, mossy rocks, stump (Poly Haven CC0). Ground PBR `assets/textures/*.jpg` (23, CC0). Grass clump atlas `assets/grass/` (CC0). HDR sky `assets/sky/sky_2k.hdr` (CC0). [reusable]
- **Logic**
  - Handling re-exports `physics::vehicle` [shared]; handling bench `sim/src/bench.rs`; pure-pursuit racing bot `sim/src/ai.rs` [reusable].
  - Stage generation `sim/src/stage.rs`, `stage/route.rs`, `countryside.rs`, `builder.rs` (road ribbon, barriers); race flow `sim/src/race.rs`.
  - Outdoor scenery generators in `app/src/`: `farm`, `pastures`, `outcrops`, `procedural_rocks`, `riverbanks`, `skyline`, `wildflowers`, `undergrowth`, ground cover, `distant_forest`. [reusable for outdoor games]
  - Roadside: `rally_furniture`, spectators `roadside_crowds`, `roadside_hits`, `roadside_posts` (knockdown). [reusable]
  - Cars: `car_model`, `car_look`, `car_headlights`, `car_lamps`, `exhaust_fx`, `wheel_effects`, `car_audio` (engine and tyre presets) [reusable].
  - `adaptive_quality.rs` (holds frame rate) [reusable], `stage_loading.rs` (next stage off the window thread), `drive_capture.rs` (input record and replay), `splitscreen_club.rs`.
  - `determinism/` (`gdcompat`: PCG32, hashing, Godot f32 math, noise) is used by Sideways, SpaceRacer and Spellstorm. [reusable, belongs in engine]

### SpaceRacer (`games/spaceracer`): anti-gravity combat racer, VR

Packages `spaceracer`, `spaceracer-app`. Provenance `port-status.json`, licences `licenses/`.

- **Assets**
  - Ships `assets/ships.json.gz` (MIT). Trees `assets/trees/*.glb`: byte-identical copy of the Sideways card trees.
  - Textures `assets/source/assets/*.png`: city billboards, corporate posters, neon signs, office facade, paint wear. [reusable for city/sci-fi]
  - Sounds `assets/source/assets/audio/racer/*.wav` (76: boost, contact, emp, explosion; Freesound CC0, Kenney CC0). [reusable]
  - Rules as Luau data: `rules/game.luau`, `stages.luau`, `effects.luau`, `jets.luau`.
- **Logic**
  - Flight and handling `sim/src/{handling,flight,motion,ship}.rs`; swept ribbon collision `track_collision.rs`.
  - Track ribbons from Luau recipes `sim/src/generation.rs`, `track.rs`; Curve3D bake and sample `curve.rs` [reusable].
  - Race rules (checkpoints, slipstream) `race_rules.rs`; weapons `combat.rs`, `missile.rs`, `railgun.rs`.
  - Cameras: `sim/src/chase.rs`, respawn flight `app/src/respawn.rs`, finish replay `replay.rs`.
  - VFX `jets.rs`, `crash_fx.rs` (debris, blast, crowd gibs); visor HUD `race_hud.rs`; audio `race_audio.rs`; XR `xr.rs`.

### Growing Guns (`games/growing-guns`): arena FPS where the loser's gun grows

Packages `growing-guns`, `growing-guns-app`, `growing-guns-quest`. Port status tables in its README.

- **Assets**
  - Crowd audio `assets/crowd/*.ogg` (20 chants, cheers, screams; CC0). [reusable for stadiums]
  - Blood splats `assets/blood-splats.png` (`tools/cook-blood.py`); Collateral Damage reuses them. [reusable]
  - 31 synth patches `sounds/*.luau` (shots, reload, explosion, card flip, hitmarker). [reusable]
  - Cards and guns as Luau mods `mods/base/` (49 cards; API `mods/API.md`).
- **Logic**
  - Sim: movement and status effects `player.rs`, rifle `combat.rs`, specials (grenade, airstrike, ion), data-driven cards `cards.rs`, rounds `flow.rs`, co-op waves `coop.rs`, procedural arena `arena.rs`, colosseum `stadium.rs`, bot `bot.rs`, own PCG32 `rng.rs`.
  - Procedural gun mesh from stats `app/src/gun.rs` (Collateral Damage mirrors it). [reusable]
  - Characters on Warp Humans, ragdoll mapping `view/character_ragdoll.rs`, first-person arms `view/pov_arms.rs`.
  - VFX: gore, blood, ion, airstrike, lava, dust. Stadium broadcast cuts, spectators, `crowd_sound.rs` [reusable], procedural soundtrack `music.rs` [reusable].
  - LAN play `net.rs`; F4 state replay `replay.rs`; live knobs and explosion editor.

### Spellstorm (`games/spellstorm`): co-op wizard roguelite, rollback online

Packages `spellstorm`, `spellstorm-app`. No README; docs in `games/spellstorm/docs/` (balance in `balance.md`).

- **Assets** (in `app/assets/`)
  - Kits `kits/` (monsters, wizard, biome props from the Godot game). Skinned skeleton monsters `characters/` (KayKit, CC0, with idle/walk/attack/hit/die). [reusable]
  - 142 fantasy and magic sounds `sounds/*.ogg` (Sonniss GDC, royalty free) with `sounds.json`. [reusable]
  - Synth patches `games/spellstorm/sounds/*.luau`; spells, monsters, biomes, tomes as Luau `mods/base/`.
- **Logic**
  - Spell grammar (element queue plus cast form) `sim/src/grammar.rs`, elements and fusions `el.rs`, element ground fields `ground.rs`.
  - Level gen `level.rs`, `biome.rs`, `run.rs`; 2D circle/OBB collision `collide.rs`; bot `bot.rs`; rollback `net.rs`, `snapshot.rs`; beat-timed attacks `tempo.rs`.
  - Spell looks `app/src/fx.rs`; ruin silhouettes `landmarks/dressing.rs` [reusable]; 60-to-120 Hz interpolation `interp.rs` [reusable]; ragdoll `ragdoll.rs`.
  - `tools/sound_picker.py` and `tools/sound_judge.py` (Freesound search plus model ranking) are used by other games too. [reusable]

## Luau games

### Collateral Damage (`games/warp-theft-auto`): co-op police sandbox, 1-4 seats

Package id stays `warp-theft-auto`. The biggest asset library in the repo. Credits per asset folder.

- **Assets** (`assets/`)
  - `cars/`: six bodies (Toyama sedan, Asti, MV6, Comet, Harbor Wagon, Porter van) in four paints plus wreck shells and wheels, detachable panels, crush grid. Sources Sideways (CC BY), Innerscene (CC0), procedural. [reusable]
  - `apache/`: attack helicopter (CC BY 4.0). [reusable]
  - `street/`: 20+ city props with LOD1/LOD2 and `.lods.json`: barrier, bench, bin, bollard, cafe set, cone, crates, hydrant, jersey barriers, meter, newsbox, shelter, signal, stop sign, wheelie bin, lamp. Blender recipes in `scripts/source/street/blender/`. [reusable]
  - `ruins/` (debris field, roof edge, wall piece), `plants/` (street and slope trees, shrubs, copses), `lounge/` (sofas, desks, chairs, cat Gnocchi), `effects/` (blood, muzzle flash). [reusable]
  - `assets/audio/`: 12 panic cries and gun reports (CC0) [reusable]; cutscene speech (Flite) and arrest lines (ElevenLabs, not CC) are game-specific.
  - 12 synth patches `sounds/*.luau`: motor, rotor, alarm, explosion, radio click, stinger. [reusable]
  - Baked terrain `west-cape.glb`, `cape.glb`, `grain-yard.glb` (game-specific).
- **Logic** (`NAME.module.luau`)
  - Vehicles: `vehicles` (spawn, crush, glazing on `kit/car_damage`), `vehicle_catalog`, `detachment` (panels and tyres come off), `charred`, `car_stains`, `boarding` (walk to seat, door), `mobility`, `impacts`, `road_contact`, `apache_hud`. [reusable]
  - Combat: `combat`, `sidearm`, `launcher`, `weapon_wheel` [reusable], `explosions`, `combat_fx` [reusable], `corpses` (ragdoll handoff) [reusable]. `growing_guns_data` is generated from Growing Guns mods by `scripts/sync_growing_guns.py`.
  - Police and crowd AI: `traffic`, `traffic_drivers`, `population`, `footpath`, `spacing`, `stride`, `panic`, `refuge`, `reactions` (on `kit/crowd`) [reusable]; `duty`, `dispatch`, `pursuit`, `suspects`, `misconduct`, `internal_affairs`.
  - Story: `missions`, `story_schema` (author data decoder) [reusable], `story_cast`, `story_board`, `waypoint` [reusable], `objective_success` [reusable]; stories as data (`story_*`, `heist`, `opening`, ...), listed in `stories.json`.
  - City: `world`, `architecture`, `room` (furnished floors on demand), `building_shell`, `facade` (climb holds as data), `interiors`, `doors` (swinging glass doors), `lift`, `street_furniture`, `breakables` (shared with Sideways via `props`), `harbor`, `old_town*` (masonry town). [doors, lift, room, facade, street_furniture reusable]
  - `parkour` (contextual jumps on facade holds) [reusable]; `instruments` (minimap), `interaction_hint` (device glyph prompt) [reusable].
  - Cinematics: `director` (letterbox, title card, depth of field, per-viewer skip) [reusable], `mission_shots`, `arrest_shot`, `movie_sound` and `movie_mouth` (lip sync from baked jaw curves) [reusable pattern].
  - `map_edit`: F2 live layout editor.
- **Scripts** (`scripts/`): `mesh_glb.py` (texture-free glTF writer) [reusable], car bakers (`split_sedan.py`, `bake_fleet.py`, `bake_sideways_car.py`, `bake_van.py`, `bake_stock_wheel.py`), world bakers (`bake_street.py`, `bake_building_shell.py`, `bake_lounge.py`, `bake_plants.py`, `bake_forest.py`, `bake_cape.py`), audio (`bake_street_audio.py`, `bake_movie_audio.py`). Most take `--check`.

### Chopper Duo (`games/rotorwash`): two-seat helicopter sim, pilot and gunner

Packages `rotorwash` (sim), `rotorwash-app` (bin `rotorwash`). Credits `assets/apache/CREDITS.md`.

- **Assets**
  - `assets/apache/`: copy of Collateral Damage's helicopter (CC BY 4.0).
  - `assets/controllers/`: Quest 2 Touch controllers as glTF, in the frame of the OpenXR grip (MIT); labels at their buttons, `app/src/buttons.rs` [reusable].
  - Cockpit layout and mission as Luau data: `data/cockpit.luau`, `data/mission.luau`.
  - Five voices on one radio net, with positional calls and a crowd behind the ground team: `sounds/radio.ogg`, `sounds/radio.tsv`, `tools/radio.py`, `app/src/radio.rs`. The mixer reports when a tracked voice finishes (`audio::synth::SoundSender::play_tracked`).
  - Army camp generated in code, `app/src/camp.rs`: ridge tent, crates under a camouflage net, sandbag ring, fuel drums, lattice mast [reusable, with `kit.rs`]; army lorry and twin gun in `models.rs`.
- **Logic**
  - Trees that weapons bring down: hits per trunk and blasts, `sim/src/timber.rs`; a guided missile to dodge, `sim/src/seeker.rs`; town traffic, `sim/src/traffic.rs`; a crowd that scatters from violence, `sim/src/city.rs` `Crowd`, on `kern::walk` [reusable].
  - Vehicles that come apart: parts blacken, are shot off, fly, bounce and lie burnt, `app/src/wrecks.rs`, with the parts of a truck and an anti-aircraft gun in `app/src/models.rs` [reusable].
  - A first flight that teaches: steps that each wait until they have worked, lines as data, no weapon before its turn, and a machine that saves itself from the ground, `sim/src/lesson.rs`; the hint in the player's own controls and the button that lights up, `app/src/lesson.rs`.
  - An escort: a car, pick-ups and men moved in metres along a road, `sim/src/escort.rs`; a road found through a valley, `sim/src/mission.rs` `valley_road` [reusable]. A column that stops behind its own wrecks, `sim/src/column.rs`. Pick-up with gun, estate car, eight-wheeled armoured car and rifleman in `app/src/models.rs`.
  - Alpine village houses generated in code (chalet with balcony, plastered house, barn, chapel; 5,000 to 8,000 triangles) `app/src/village.rs`, and 1970s ski resort tower blocks with balconies (8, 12, 17 storeys) and glazed footbridges, placed along a road and solid to aircraft and rounds, from the side too, `sim/src/village.rs` [reusable].
  - A town with up to 40,000 walking, fleeing Warp Humans, one instanced crowd: 216 blocks in districts (centre, terraces with shops, glass towers, works with halls, homes, parks), a ministry with a dome, market stalls, fountain, café tables, parked cars, `sim/src/city.rs` (plan and people) and `app/src/city.rs` (shapes, search for a level sunny site) [reusable]. A march in it: `Crowd::marching`, an audience that cheers and jumps in waves for a speaker with a microphone (`kern::walk::Part`, `applause`), printed signs and banners (`city::sign`), a crowd that flees off its square.
  - A team on foot that waits for cover and brings somebody through the streets of a town, `games/rotorwash/sim/src/exfil.rs`; a speaker's stage and low-cost gear worn over a crowd's people, `app/src/city.rs` (`stage`, `gear`).
  - Soldiers of Warp Human in camouflage with helmet, plate carrier and rifle, one skin each (`games/rotorwash/app/src/posture.rs`), who talk in pairs, look round, aim at the aircraft or the car, on foot or on a pick-up's bed, and that a shell throws as ragdolls, maims or tears apart, warm and cooling in a thermal sight, `app/src/soldiers.rs` [reusable]; the cutting is `assets::skinned::cut` (`Character::cut`), shared with Growing Guns. Their spilt blood is made in code, in five thicknesses that also show in the thermal sight, `app/src/blood.rs` [reusable].
  - Buildings that come apart: cut into pieces when the scene loads, what nothing holds up falls, `sim/src/ruin.rs`, `app/src/ruins.rs` [reusable].
  - Spotting: enemies known exactly, by area or not at all, marked by a steady look, `sim/src/spotting.rs` [reusable].
  - Hits on your own machine and being shot down, recordings layered and overdriven (CC0), `sounds/{hit,slam,down}*.ogg`, `tools/hit-sounds.py` [reusable].
  - Trees that hit back: crowns touched by a rotor or hull `sim/src/trees.rs`, asked of the terrain in tiles `app/src/land.rs` [reusable].
  - A flying route along valleys (Dijkstra over the ground's height, rings in the air) `sim/src/mission.rs` `route` [reusable].
  - Helicopter flight model (thrust along the mast, ground effect, ETL, SAS, wheels, rotor strikes) `sim/src/flight.rs` [reusable].
  - Aircraft systems: battery, APU, two turbine starts, generators, rotor governor, cautions `sim/src/systems.rs` [reusable for any vehicle start-up]; what each step sounds, looks and feels like `app/src/wake.rs`.
  - Clickable cockpit: switches as data, ray picking per seat, guards and levers `sim/src/cockpit.rs` [reusable]. Displays touched with a finger or a pointer, their areas told once for drawing and pressing, `sim/src/glass.rs` [reusable].
  - MFD pages drawn into screen textures (moving map with shaded relief) `app/src/displays.rs` [reusable].
  - Embeds `terrain_fly` as a module (pads, scene_extra hook) `app/src/game.rs`.
  - AI crew for an empty seat: checklist-driven start-up, route autopilot with hover hold, target picking with ballistic lead `sim/src/crew.rs` [reusable for vehicle bots].
  - Hard-surface modelling kit: rounded boxes, lathes, tubes, lofts, rivets, UVs in metres `app/src/kit.rs` [reusable].
  - Surfaces baked on the CPU with normal and roughness maps: worn paint, webbing, tread plate, and printed panels (labels, fasteners, hazard stripes) packed into sheets `app/src/bake.rs` [reusable].
  - Two attack helicopter cockpits `app/src/art.rs`; seated crew, pointing glove, army lorry, twin AA gun (also as thermal picture) `app/src/models.rs` [reusable].
  - PC VR with the full renderer (OpenXR via `warp_xr::run_desktop`), a camera's picture as all a player sees, steered with the head, and flight data standing in the windscreen instead of on the head `app/src/xr.rs` [reusable pattern].
  - Start menu for headset pointer, pad and keyboard with saved settings `app/src/menu.rs` [reusable pattern].
- **Sounds** (synth patches in Luau, `sounds/`): APU, turbine, helicopter rotor with blade slap, wind, avionics hum; toggles, keys, levers, contactor, caution, horn; boost pump, generator, servos, brake releases, light-off, pen on paper, ready cue; chain gun, shell burst, explosion, flak, hits [reusable].

### Hollowhearth (`games/hollowhearth`): paper-diorama co-op survival sandbox

No image or model files; all art is procedural cut paper. Mod guide `MODS.md`; example mod `examples/hollowhearth-mods`.

- **Assets**: 37 synth patches `sounds/*.luau`; content data `content/` (tiles, biomes, monsters, recipes, modules, errands).
- **Logic** (`lib/`)
  - World on engine `cells`: `world` (2048 x 512 m generator), `mesher` (pooled chunk meshes) [reusable], `body` (box bodies with swept collision in cells) [reusable], `stage-ground`, `build`, `backdrop`.
  - Paper rendering [reusable]: `cut-paper` (triangulates hand-cut silhouettes), `paper-fx`, `paper-limbs` (paper tubes on Warp Human joints), `puppets`, `mantle`, `scenery`, `paper-hud`, `item-art`, `*-stamps`, `*-cutouts`.
  - `couch` (camera groups that split and merge) [reusable idea]; `keepers`, `hearth`, `raids`, `mobs`, `guardians` (8 bosses), `spells`, `weapons`, `travel`, `outfits`, `errands`, `neighbours`, `hud`, `make-book` (crafting UI).
  - Mod system [reusable]: `mod` (authoring API), `mod-schema`, `mod-content`, `mod-errands`.
- **Shaders**: `surface.wgsl` (paper tiles), `lighting.wgsl`, `finish.wgsl` (pulp edges).

### Relay Keepers (`games/relay-keepers`): two-player shared-screen platformer

All art is Warp primitives; 9 synth patches `sounds/*.luau`.

- **Logic**: `jump` (tap/medium/held heights, buffered jumps, authored launches) [reusable]; `rooms` (campaign and room schema), district data modules (`almanac`, `aurora`, ... `windinghouse`), `echoes` (5 s time-rewind echo) [reusable idea], `carriage` (ferries), `portals`, `shells`, `tidepool(s)` (buoyancy), `doors`, `atlasmap` (wordless map), `hudprompts` (controller illustrations) [reusable idea], `coast`, `view`.
- **Scripts**: `campaign.py` (plays the whole campaign with virtual pads), per-district route solvers, live playtest desk `playtest*.py` with a feedback queue [reusable tooling].

### Dead Miles (`games/dead-miles`): co-op zombie walk, 1-4

- **Assets**: no models (boxes and Warp Humans pools: shambler, runner, survivor, stranger, child). 31 synth patches; `samples.lock` fetches 41 CC0 Freesound recordings by sha256 [reusable pattern]. Content as data: `content/encounters`, `camp`, `talk`.
- **Logic** (`lib/`): `land` (chunked procedural land, biomes, buildings with rooms, doors, containers) [reusable], `interior` (furnishes rooms by type: kitchen, shop, pharmacy) [reusable], `props` (street-event props as data) [reusable], `mat` (colour to surface kind), `body` (Warp Human when one is free, else box figure, swapped by distance) [reusable], `figure` (box people) [reusable], `dog`, `people` (names and backstories), `icons` (8x8 pixel icons) [reusable].
- **Shader**: procedural world-space materials (asphalt, brick, plaster, wood) on boxes.

### Downhill Rush (`games/downhill-rush`): one-screen downhill BMX, 1-4 plus bots

- **Assets**: baked props in `assets/props/` with `-low` versions for phones: chalets, adobe houses, race gates, cars (`tools/bake_built.py`), mountain bike in parts with turning wheels and cranks (`tools/bake_bike.py`), grass, shrubs, sage, sheep, cactus (`tools/bake_props.py`), trees in autumn colours (`tools/tree_forms.py`), scanned rocks and ferns (`tools/scan_props.py`) [reusable]. Synth patches `sounds/world|bike|ui.luau`, and `sounds/nature.luau` with birds, insects, wind and brook per landscape [reusable]; `sounds/brief.json` for the sound picker.
- **Logic** (`lib/`): `course` (analytic mountain with sections: fork, ridge, ramp, village) [reusable], `mountain` (30 m chunk streaming from a fixed mesh pool) [reusable], `bike` (rider physics, 15-point stick ragdoll) [reusable], `rider` (Warp Human in the engine's `cycle` pose and riding kit, helmet and pack placed from `humans.joint`) [reusable], `bot` (scores a fan of lines), `traffic` (cars, hikers, wildlife), `hud` (sticker style), `audio` (per-cue level, pitch variance, cooldown) [reusable], `lowpoly` (flat-shaded mesh builder, colour in uv) [reusable], `marks`, `landing`, `rng` [reusable].
- Realistic revamp uses engine vegetation, scanned rocks and Warp Human riders (see the game README).

### Bombing Bugs (`games/bombing-bugs`): bomberman with clay insects, 1-4

- **Assets**: no models; synth patches `sounds/boom_*.luau`, `cues.luau` (one jingle per power-up). Store clip renderer `assets/gamenight/preview/`.
- **Logic** (`lib/`): `match` (pure rules), `garden` (pit, rocks, mounds, 20 layouts, pooled), `bug` (clay insects and animations), `rig` (tiny scene graph over entities) [reusable], `clay` (smooth mesh vocabulary: balls, rods, stones) [reusable], `icons` (vector icons from data) [reusable], `rng` [reusable].
- **Shader**: matte clay with world-space grain.

### Pocket Aces (`games/pocket-aces`): Texas Hold'em, 2-6 with phones

- **Assets**: 52 cards plus back, 5 chip colours, table, lamp, floor, wallpaper, paintings (`assets/*.glb`, all made by `tools/make_assets.py`) [reusable for card games]. Phone companion `phone/` (html, js, css) [reusable template]. Warp Humans pools player and dealer.
- **Logic** (`lib/`): `rules` (complete Hold'em: blinds, side pots, showdown, hand names, public/private views) [reusable], `rules_test` (7,000+ checks), `director` (event-driven cinematic table camera) [reusable pattern], `acting` (Human body language at a table) [reusable], `chips`, `hud`, `room` (brown cafe).
- **Shader**: painted timber, rug, rainy window with bokeh.

### Hexstead (`games/hexstead`): hex-island settling board game, 1-6 with phones

- **Assets**: Warp Vegetation card trees in six forms per species (`assets/trees`, made by `tools/tree_forms.py`) [reusable]. Phone companion `phone/` with trading and a fanned hand of painted cards. Goods cards as glb and WebP plus SVG emblems, made by `tools/make_cards.js` and `tools/cards_glb.py` from renders of the game itself [reusable pattern]. Alegreya HUD fonts `fonts/` (game.toml `fonts`, the first game with its own HUD font). Synth patches `sounds/cues.luau` (dice clatter, thunder, fireworks, fanfare) [reusable].
- **Logic** (`lib/`): `rules` (hex board, setup snake, dice, storm, trades between players, harbours, Long Road, phone views) [reusable for hex board games], `rules_test`, `bot`, `terrain` (hex field heights with beaches), `island` (chunked packed ground, sea and lake meshes, built in steps), `decor` (field dressing), `pieces` (villages and roads that rise, build hints), `die` (a die as real geometry with hollow pips, any size) [reusable], `life` (villagers and ox carts on a road graph, a ship per player with their colours on the sail, a gull flock in one reshape mesh, leaping dolphins) [reusable], `flags` (cloth banners and sails with folds, border and a round medallion that turn to the camera) [reusable], `pool` (generated meshes made in init and rewritten later, so a new level never rebuilds the renderer) [reusable], `show` (giant dice with chosen faces, 3D cards that rise and fly, storm cloud with lightning, fireworks) [reusable], `tv` (event camera and board-game overlay) [reusable pattern], `mk` (mesh builder, four vertices a face, colour and finish in uv) [reusable], `house` (timber-framed house with shutters, eaves and chimney at any size) [reusable].
- **Shader**: blended field materials with verges, rock with its own relief (`hx_ridge`, noise and its slope in one look-up) [reusable], depth-coloured water with surf, plaster/wood/tile/stone/cobble props, a thunderhead, dice pips.

### Hidden Armies (`games/hidden-armies`): hidden-rank battle board game, 1-6 with phones

Two armies of 16 sculpted figures on an 8 x 8 stone dais between two castles; each phone shows its own side's ranks, the TV shows hooded standard bearers until a battle turns both pieces face up and plays a short film. People split into two teams that share an army.

- **Assets**: made by this game's own Blender scripts `tools/sculpt` [reusable: posed humans from MakeHuman's CC0 body, plate armour, simulated cloaks, hoods, shields, a dragon, one-call bake to colour/normal/ORM]. `assets/pieces` (eleven figures x two armies: dragon, wizard, captain, knight, soldier, sapper, scout, spy, standard bearer, powder trap, crown; about 12k triangles, 1024 px maps, `_low` versions for phones) [reusable], `assets/court` (dais with pools, two castles, ruined colonnade, fire basket, flagstone ground, ring of snow peaks) [reusable], `assets/trees` (four spruces of needle-drawn bough cards, `tools/sculpt/spruce.py`, 1,540 leaf triangles or 636 for phones; hold up close to the camera, no wind) [reusable]. Walls use Sideways' CC0 `stone_wall_04` and `rock_face_03`. Fonts Cinzel and Alegreya Sans (SIL OFL). Synth patches `sounds/*.luau` copied from Growing Guns (melee, card flip, explosion, ion burst, sizzle, pling) and Hollowhearth (roar, step, tumble, hit). Phone page `phone/` (board grid with figure portraits, setup swaps, legal-move taps, stone-and-metal plaques) [reusable template for phone board games].
- **Logic** (`lib/`): `rules` (pure hidden-rank rules: battles, scouts, lakes, two-square rule, private views per side) [reusable], `rules_test`, `bot` (plays from its own side's view only) [reusable pattern], `figures` (model per rank and army, the players' heads on every flag, turned poles) [`standard` reusable], `board` (the court; `fire`: soft GPU-particle fire) [fire reusable], `show` (moves, battle films per winner kind: dragon fire, wizard bolt, powder trap, sapper, spy, steel; picks the sunny camera side and clears the shot; light flashes, camera shake) [reusable pattern for board-game battles], `tv` (cut-corner plaques, heater shields, crests, battle card with `hud.polygon`) [reusable]. `rng` is a copy of Bombing Bugs'.
- **Shader**: marble and slate slabs, pool water over a mosaic floor, carved stone, flagstones and grass, rock and snow, gold and silver.

### Goose Trail (`games/goose-trail`): the goose game (ganzenbord), 1-6 with phones

64 stones spiral over an island in a mountain lake to a golden pavilion; the TV plays every throw as a film (bridge, inn, maze, well, cage, skeleton).

- **Assets**: made by Blender scripts `tools/sculpt` on Hidden Armies' kit [reusable: feathers laid row by row, stone walls and arches, timber frames, tiled roofs, hedges with folded box leaves (`isle.py` `leaves`), lettering inlaid in stone]. `assets/goose` (white goose standing and flying, spread wing; 1024 px bakes) [reusable], `assets/isle` (64 numbered stones, village: gate, jetty, boat, inn, prison tower, well, graves, pavilion; bridge, hedge maze, rocks, skeleton, bone die, iron cage, lake and snow peaks) [die, cage, skeleton, inn, well reusable]. Spruces from Hidden Armies, birch and broadleaf from Hexstead. Fonts Cinzel and Alegreya Sans (SIL OFL). Synth patches copied from Growing Guns, Hollowhearth and Bombing Bugs, plus its own `sounds/honk.luau` [reusable]. Phone page `phone/` (Throw button, dice, a map photographed from the game with every player on it, a goose whose scarf is dyed by a CSS mask) [reusable for race and dice games].
- **Logic** (`lib/`): `rules` (complete traditional goose game, pure data) [reusable], `rules_test`, `trail` (spiral path, scenery, and `SHOT`: a camera side per square that keeps clear of what stands there and turns smoothly along the path) [reusable pattern], `pieces` (goose with two poses, flapping wings and a scarf mesh per player colour; a medal with the player's portrait, dice with `UPRIGHT` face rotations) [reusable], `show` (throws as films, camera; `shown` keeps the boards from giving away the end), `tv` (oak and brass boards, name tags, headlines) [reusable]. `rng` is a copy of Bombing Bugs'.
- **Shader**: limestone and slate slabs with cracks, walls, tiles, plaster, timber, hedge, gravel path in grass, lake with `warp_water`, forested snow peaks.

### Neon Siege (`games/neon-siege`): co-op twin-stick shooter, 24 waves

Everything in `main.luau` (enemies, waves, 5 bosses, black hole, power-ups, revive, bot). 22 synth patches. Shader: drifting Voronoi tissue backdrop. Shares the neon arena look with Neon Trails but no code.

### Neon Trails (`games/neon-trails`): light cycles on a grid, 2-4

`main.luau` (rules, bot) plus `grid.module.luau`. Trails as glowing wires. Shader: nebula backdrop and glass deck.

### Stack Together (`games/stack-together`): co-op falling blocks, 2

`main.luau`: tetrominoes, 7-bag, rotation kicks, shared hold slot, planner bot that tries every column and rotation [reusable for falling-block games].

### Volley Trouble (`games/volley-trouble`): couch volleyball, 2-4

`sim.module.luau` (rules with thirteen round variants, platforms, teammates that stand on each other, a bot that forecasts the ball [reusable for ball games]) and `main.luau` (a 2D court drawn in 3D). Ported from the LÖVE party pack.

### Bubble Buddies (`games/bubble-buddies`): co-op bubble popping, 2-4

`sim.module.luau` (waves, ropes, power-ups, bot) and `main.luau`, whose `draw` lays HUD icons exactly over a flat 3D scene seen head on [reusable]. Ported from the LÖVE party pack.

### Hello Warp (`games/hello-warp`): the minimal game

Capsules collect orbs, split screen, bot chases nearest orb. Same files as the `warp new` starter.

## Labs and demos

- `games/hill-town` (Borgo del Sole): walkable hill village with enterable houses. `houses`, `streets` (stepped streets and masonry), `rooms` (interiors that stream in near doors) [reusable]. Main reference user of `kit/building`, `kit/footprint`, `kit/masonry`.
- `games/painted-meadow`: painted-look hillside. `meadow.glb`, `traveller.glb`, `grass.glb` from `scenery.mjs`; `lighting.wgsl` (painted light bands) and `finish.wgsl` (ink outlines) work on their own [reusable].
- `games/human-lab`: eight seeded Warp Humans under portrait cameras; `scripts/*.json` for before/after shots of humans.
- `games/human-portraits`: twelve portraits; its `game.toml` documents every `[humans.*]` profile field.
- `games/motion-lab`: spider, walker on stairs, runner, GPU swarm of 1000 (`engine/docs/motion.md`).
- `games/pine-lab`: Jeffrey pine growth tuning panel; values go into `Species::jeffrey_pine()` in `render/src/plant_growth.rs`.
- `games/bake_woodland.py`: bakes the shared trees once into Sideways, SpaceRacer and Collateral Damage, and juniper, shrub, dwarf birch and desert shrub into `engine/assets/shrubs` (`--check`).
- `examples/hollowhearth-mods`: reference mod for the Hollowhearth mod API.

## Lobby

### Game Room (`lobbies/game-room`): Splitscreen Club lobby

- `DESIGN.md` is the UI guide for all club chrome and the "Rules for games" every game UI should follow; `tokens.json` holds the colours and fonts (checked by `tests/tokens.rs`). [shared]
- Assets: fonts Bungee and Outfit (OFL), 16 CC0 lobby sounds with `sounds.json` (gain per variant), `hardware-fit.json` (measured GPU cost per game and GPU).
- `sim/` (`game-room-sim`): deterministic 60 Hz platformer with carry and throw [reusable].
- `host/`: the browser and Android host (Rust in `host/src`, page in `host/web`, built by `engine/tools/build-web.py --warp`).
- `tools/pick_sounds.py` reuses Spellstorm's sound judge.

## Asset pipelines

| Need | Tool |
| --- | --- |
| Realistic street props with LODs | Blender recipes `games/warp-theft-auto/scripts/source/street/blender/` (`propkit.py`), guide `engine/docs/prop-iteration.md` |
| Car bodies ready for damage | `engine/tools/vehicle_body.py`, Collateral Damage `scripts/bake_fleet.py`, `split_sedan.py` |
| Trees as meshes | `engine/tools/woodland.py`, `games/bake_woodland.py`, `engine/tools/plant_glb.py` |
| Simple glTF from code | `games/warp-theft-auto/scripts/mesh_glb.py`, `games/pocket-aces/tools/make_assets.py` |
| Find and rank sounds | `games/spellstorm/tools/sound_picker.py`, `sound_judge.py` |
| Take the hiss out of a recorded loop | `games/downhill-rush/tools/bake_brook.py` |
| CC0 recordings by hash | `samples.lock` pattern (`games/dead-miles`) |
| Warp Humans mesh | `engine/tools/cook-humans.py` |
| Explosion smoke | `engine/tools/bake-explosion-smoke.py` |
| Skinned characters from glTF | `games/spellstorm/tools/import-skins.sh` (engine `gltf_character` example) |
| A whole game from a prompt | `engine/tools/vibe-studio`, scored by `engine/tools/vibe-eval` |
| Store clips and covers | `assets/gamenight/preview/` in Bombing Bugs and Dead Miles, `games/spellstorm/store/screenshots.py` |

## Duplicates and lift candidates

Known copies and look-alikes. When you touch one, consider lifting it into the
kit or engine and update this list.

- Seeded RNG: `games/bombing-bugs/lib/rng.module.luau`, `games/downhill-rush/lib/rng.module.luau` `games/hidden-armies/lib/rng.module.luau` and `games/goose-trail/lib/rng.module.luau` are the same xorshift32; Pocket Aces has its own. Candidate `kit/rng`.
- Packed-colour mesh builders: `bombing-bugs/lib/clay` (smooth) and `downhill-rush/lib/lowpoly` (flat) write the same `world.reshape` layout, each with its own WGSL unpack. Candidate `kit/mesh` plus a shared WGSL snippet.
- Round flow (countdown, play, results, first to N) is rewritten in Bombing Bugs, Downhill Rush, Neon Trails, Stack Together and Hello Warp instead of `kit/round`.
- Box people and Human/box LOD: `dead-miles/lib/figure` and `lib/body`; compare `kit/crowd`.
- Card trees: `games/sideways/assets/trees/cards/*.glb` and `games/spaceracer/assets/trees/*.glb` are byte-identical. Candidate engine asset folder.
- `gdcompat` lives in `games/sideways/determinism` but Sideways, SpaceRacer and Spellstorm use it. Growing Guns has a second PCG32. Candidate `engine/crates`.
- Splitscreen Club adapters: one per Rust game (`sideways/app/src/splitscreen_club.rs`, `*/app/src/party.rs`).
- Luau sound-patch hosts: `growing-guns/app/src/sounds.rs` and `spellstorm/app/src/sound.rs`. Candidate `audio` crate.
- Racing pieces: chase cameras and race HUDs in Sideways and SpaceRacer.
- Replay and capture formats differ per game (`drive_capture.rs`, `growing-guns/app/src/replay.rs`, scenario folders).
- Ragdoll mappings: `growing-guns/app/src/view/character_ragdoll.rs`, `spellstorm/app/src/ragdoll.rs`. XR adapters: SpaceRacer and Growing Guns `xr.rs`.
- Growing Guns data in Collateral Damage: `growing_guns_data` and `growing_gun_prop` mirror Growing Guns (generated, keep the generator in sync).

## Find by need

- **A car to drive or crash**: engine `vehicles` + Collateral Damage `assets/cars/` + `vehicles`/`detachment` modules; Rust: `physics::vehicle`, Sideways car visuals.
- **A player's picture in the world**: `kit/face` with `players.show_face`; flags in Hidden Armies `figures`, medals in Goose Trail `pieces`.
- **People**: Warp Humans (`humans`, `kit/crowd`); crowds in stands `render::crowd`; panic and traffic in Collateral Damage; body language at a table in Pocket Aces `acting`.
- **A city or village**: `kit/building`/`footprint`/`masonry`, `games/hill-town`, Collateral Damage `world`, `room`, `facade`, `doors`, street props; Dead Miles `land`/`interior` for quick box towns.
- **Outdoor nature**: engine terrain and vegetation, Sideways scenery generators, Downhill Rush `course`/`mountain` for one analytic slope.
- **Explosions and gore**: `fx.explosion`/`render::blast`, Growing Guns blood and gore, Collateral Damage `combat_fx`, `destruction_fx`.
- **Cutscenes and cameras**: Collateral Damage `director`, Pocket Aces `director`, `camera` built-in with depth of field.
- **Sound**: `sounds/*.luau` patches in Growing Guns, Hollowhearth, Collateral Damage, Dead Miles; recorded CC0 sets in Spellstorm (fantasy), SpaceRacer (sci-fi), Growing Guns (crowd), Collateral Damage (panic, guns), Game Room (UI).
- **Platforming**: `kit/controller` platformer, Relay Keepers `jump`, Game Room `sim`.
- **Card and table games**: Pocket Aces `rules`, cards and chips generator, phone companion.
- **Board games with phones**: Hidden Armies `rules` (hidden information per side), `phone/` board grid, `show` battle films; Goose Trail dice (`pieces.die`), spiral track, Throw-button phone page. Hexstead: hex board with phone picker and trading, glossy dice with hollow pips (`die`), painted goods cards (`tools/make_cards.js`), villagers, ships and gulls (`life`), player banners (`flags`), timber-framed houses from one call (`house`), a storm cloud mesh (`show`).
- **Modding**: Hollowhearth `lib/mod*`, Growing Guns `mods/`, Spellstorm `mods/`, `engine/docs/mods.md`.
- **UI**: `lobbies/game-room/DESIGN.md` first, then `kit/ui`.
