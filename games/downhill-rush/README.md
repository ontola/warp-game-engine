# Downhill Rush

Everyone rides the same mountain on one screen. The camera follows the
leader and sets a pace that keeps picking up. Crash, or fall off the back of
the picture, and you lose a life and rejoin the pack; lose them all and you
are out. The last rider on screen or the first over the line wins the
mountain, and a new one is already waiting. First to three mountains wins.

A port of the Godot game (`ontola/gamenight-games`, `downhill-rush`) to Warp,
in Luau only. One to four people, plus up to three computer riders.

```sh
cargo run --release -p warp -- run games/downhill-rush
```

## Playing

| | Controller | Keyboard |
| --- | --- | --- |
| Steer | Point the left stick where you want to go on screen | A / D turn the bars |
| Pedal | RT, X or RB | W |
| Brake | LT, B or LB | S |
| Hop | A | Space |

In the air the brake lifts the nose. Hop small rocks; go around everything
else. Cars on the roads, hikers on the trail, sheep, deer and hares beside it
and the odd bear all get in the way.

A mountain is a string of sections, a different order each time: gullies,
slaloms, cliff bands, gorges, lakes, kickers, and

- a **fork**: a rocky rib splits the way; one side is broad and longer, the
  other narrow and quick with a gap to clear;
- a **ridge**: a narrow winding crest with a drop on both sides;
- one **huge ramp** per mountain (under the arch), with a way around it;
- a **traverse**: the trail cuts across the slope on a bench, so the pack
  rides across the picture;
- **wood**: a log ride, a banked wall to ride high on, a plank kicker, and
  plank bridges over some gorges;
- a **village**: a street between houses, with two barn roofs to ride up and
  jump off;
- **falling rock**: boulders bound across the way, one by one or as a slide;
- a **herd** that crosses the trail when the leader comes near.

Each mountain also has its weather: mostly a clear afternoon, sometimes fog
(you see less far ahead), rain (every surface has less grip) or dusk (low
sun, a lamp on every bike).

The start menu (Start) has the game's settings: difficulty, landscape
(alpine, forest, autumn, desert, snow or random), weather (clear, fog,
rain, dusk or random), mountain length, rounds to
win, lives per rider and computer players. They apply from the next mountain;
New round starts one straight away.

## How it is built

| File | What it holds |
| --- | --- |
| `main.luau` | The race: phases, lives, rounds, the referee, the camera, controls, and the card behind which the next mountain is put together. `-- @knobs` at the top are live-editable. |
| `lib/course.module.luau` | A mountain from a seed: height, surface, grip, trail, sections (gullies, slaloms, cliff bands, chasms, forks, ridges, the big ramp, traverses, wood, villages), roads, streams and obstacles, all as functions of `s` (metres down the fall line) and `d` (metres across). |
| `lib/bike.module.luau` | Bike physics at 120 Hz: steering through the front wheel, grip, hops, landings, crashes with a ragdoll and a tumbling bike, rider-to-rider bumps. |
| `lib/bot.module.luau` | Computer riders: they score a fan of lines down the slope and ride the cheapest. |
| `lib/mountain.module.luau` | The mountain you see: a pool of six 30 m chunk meshes made in `init` and refilled with `world.reshape`, a few rows a tick, as the riders descend. |
| `lib/rider.module.luau` | A rider: a Warp Human (`[humans.riders]`) in the engine's `cycle` pose, hips, hands and feet put on the saddle, grips and pedals every tick, on a hardtail built of small meshes (knobbly tyres, spokes, fork, cassette) with a helmet; the ragdoll poses the same person after a crash. `LOOK` is how big the rider is drawn, apart from the physics' `SCALE`. |
| `lib/traffic.module.luau` | Cars, hikers (Warp Humans), people watching at the start, the finish and the big jumps (Warp Humans who wave as riders pass), wildlife, bears, herds that cross and rolling boulders. |
| `lib/marks.module.luau` | Tyre marks and splats. |
| `lib/nature.module.luau` | Which animals live in each landscape and when one calls: a songbird repeats its song from one perch, then another takes over. The songs are in `sounds/nature.luau`. |
| `lib/landing.module.luau` | The ring on the ground under a rider in the air. |
| `lib/hud.module.luau` | The HUD. |
| `lib/audio.module.luau` | The sound desk: one mix line per cue. |
| `lib/lowpoly.module.luau` | Flat-shaded triangle soup written into buffers, colour per vertex. |
| `surface.wgsl` | The game's shader: the ground as five materials (grass, soil with pebbles, rock with loose stones and cracked faces, snow, forest floor) blended by height from weights in each vertex, bump from three samples, water. |
| `assets/trees` | Warp Vegetation trees (spruce, pine, birch, broadleaf, and the broadleaf in three autumn shades), one glTF per form, written by `tools/tree_forms.py`. |
| `assets/props` | Scanned boulders and ferns (Poly Haven `rock_moss_set_01`, `fern_02`, `tree_stump_01`, CC0, shipped with Sideways), baked to a few thousand triangles and greyed by `tools/scan_props.py` (`pip install bpy`). Meadow grass, shrubs, flowers, cacti and sheep come from `tools/bake_props.py`; `-low` ones are for phones. Cars (Collateral Damage's CC0 wagon and coupe), chalets, adobe houses and the race gates come from `tools/bake_built.py`. |
| `sounds/*.luau` | Synth patches, the fallback for every cue. |

Everything is in mountain space (`s`, `d`) until it is drawn. Nothing is ever
built in one go during play: the next mountain's course is made one tick
after a race starts (about 9 ms), its obstacles are scattered two rows a tick
during the race, and only its first chunks are built behind the title card
between rounds (about a second).

### Differences from the Godot game

- Riders' name tags, cards and the progress strip use the engine's HUD
  (boxes, discs and one font): no tilted stickers, no arrows at the edge (a
  pulsing disc with "!" instead).
- Animals are one mesh each; their heads do not turn on their own. They
  and the undergrowth (flowers, grass tufts) are still low poly.
- Riders, hikers and people watching are Warp Humans; trees, ferns and
  boulders are real models instead of low-poly shapes.
- No snowfall in the snow landscape yet (the fog and the snow are there).
- The game's settings are in the engine's start menu (its `options` export).
- Bots think 60 times a second instead of 120.

## Sound

`lib/audio.module.luau` plays 28 cues and three beds (tyres, the nearest car,
the landscape's ambience) through one table, `MIX`: a level per cue for its
role, pitch variation and a cooldown. Sources are levelled before the mix:
recordings by the picker, synth patches by `PATCH_TRIM` (measured with
`warp audio render --json`), so a mix line means the same whichever plays.
The camera hangs high above the riders, so sounds are placed around a
listener at the middle of the picture rather than at the camera.

Every cue has a synth patch in `sounds/`. A recording replaces a patch of the
same name through `samples.lock` (see `engine/docs/audio.md`); the plan,
following Spellstorm (`games/spellstorm/docs/audio-mix-judge.md`), is studio
recordings picked by ear, with the patches as the fallback.

`sounds/brief.json` says what each cue must be and which words to search
for. On a machine that can reach the recordings (archive.org):

```sh
python games/spellstorm/tools/sound_picker.py --game games/downhill-rush pool    # candidates + a listening page
python games/spellstorm/tools/sound_picker.py --game games/downhill-rush apply   # after picking: assets/audio + samples.lock
```

Beds are the groups `roll`, `car` and `ambience.<landscape>`.

## Tests

```sh
warp check games/downhill-rush --ticks 3000 --bots 5        # no GPU
KERN_ADAPTER=software warp script games/downhill-rush games/downhill-rush/scripts/smoke.json --out /tmp/dr
```

`scripts/smoke.json` races ten seconds and writes a frame and the sound,
`scripts/drive.json` steers with the stick and plays on into the second
mountain, `scripts/landscapes.json` renders all five landscapes and the
start menu. `cargo test -p warp` loads the game without a GPU
(`downhill_rush_builds_its_mountain_and_races`).
