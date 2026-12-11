# Downhill Rush ported to Luau, 9 December 2026

Branch `claude/project-thread-r40te6`, cloud container (4 CPU, no GPU;
renders on lavapipe, `KERN_ADAPTER=software`). Source: the Godot game in
`ontola/gamenight-games`, `downhill-rush/src` (about 5,400 lines of GDScript).

## What was ported

The course generator, bike physics, bots, traffic and the race are line for
line the Godot rules, in `games/downhill-rush/lib`. Godot built each mountain
on a worker thread and added chunk nodes as they finished. A Luau game has
one thread and no way to add a mesh during play without a renderer rebuild
(a stall of a second or more), so two things were added to the engine:

- **`world.mesh(parts, { reshape = radius })` and `world.reshape`**: a mesh
  whose vertices are rewritten in place. It is built with
  `ClusterMesh::build_fixed` (source order, one cull sphere, no LOD), and
  `Renderer::update_vertices` uploads the changed range with the next frame.
  Parts can be given as packed buffers.
- **Start-menu options** (`options` export, `game.option(id)`), `hud.circle`
  and rounded `hud.box`.

The mountain is a pool of six 30 m chunks (a 61 x 96 terrain grid, 420 water
triangles and 10,000 prop triangles each) refilled by a work-budget state
machine. Riders are sixteen reshape meshes each (posed by `world.set`), eight
riders pooled; cars, bears, hikers and animals are pooled the same way. The
live generated-geometry budget went from four to eight times the per-mesh
limit to hold them.

## Measurements

| What | Cost |
| --- | --- |
| `Course.new` (800 m) | 9 ms, in one tick |
| Scattering its obstacles | 36 ms, spread over the race (two rows a tick) |
| One mountain chunk in Luau | about 70 ms of work, about 900 budget units; 15 units a tick while racing, 70 behind the title card |
| A whole tick with six riders, traffic and streaming | 2.3 ms average (24,000 ticks in 55 s, `warp check`) |
| Luau steps in the heaviest tick | under 3 million; `steps = 6000000` |

A six-round match between five bots and an idle player ran without errors
(rounds of 41 to 89 s). All five landscapes, the start menu and a round
change were rendered and looked at.

## Sound

Lessons taken from Spellstorm (`games/spellstorm/docs/audio-mix-judge.md`):
recordings first with synth as the fallback, sources levelled to one
loudness before the mix, one mix line per cue by role, a bed that ducks.
The 28 cues and three beds play as synth patches for now. The patches
measured between -4 and -45 dB (loudest 0.4 s), so `PATCH_TRIM` in
`lib/audio.module.luau` brings each to -12 dB. Ten seconds of race:
bed about -28 dB RMS, events peaking -5 to -1 dB before the -3 dB master trim.

The recordings are open: the cloud container cannot reach archive.org
(Sonniss) or Hugging Face (Freesound mirror), both refused by the network
policy, so the pool and the picking page have to be made elsewhere.

## Not done

- Not yet played by a person. The 0.8 s first frame is open.
- Snowfall; animal heads.

## Later the same day: Mancave, tick times, shadows, text

Mancave (RTX 5070 Ti, Ryzen 9 5900X, main b368251, headless, eight riders,
one race and the change to the next mountain, 7000 frames): GPU 1.50 ms a
frame at 1080p and 5.12 ms at 4K (shade 3.34 ms); no frame over 29 ms in
play or between mountains. The Luau tick averaged 3.1 ms but reached 14 to
21 ms in races, and the first frame the game draws took about 0.8 s.

The slow ticks, measured in the cloud container (4 CPUs, 7000 ticks, seven
bots; a clock passed into Luau for the measurement only):

| | before | after |
| --- | --- | --- |
| mean tick | 3.05 ms | 2.2 ms |
| 99th percentile | 10.3 ms | 7.0 ms |
| worst race tick | 25 ms | 13 ms |

- A bot scored its twenty candidate lines in one tick: about 460 ground
  samples of seven Luau calls each, 4 to 8 ms, and several bots often chose
  the same tick. A scan now takes four lines a tick, reads the slope's own
  fall once per scan instead of once per line, and carries a height sample
  over where the next one would read the same spot.
- The bots' rough height rows for the first 70 m are made during the
  countdown, and the next mountain's `Course.new` waits until 1.5 s into
  the race.
- Garbage: the engine built the players' input tables under the memory cap,
  where mlua guards every field it sets with a closure of its own: 85 KB a
  tick for eight players, now 20 KB (`Host::unguarded`, tables sized up
  front). This holds for every Luau game. The riders' sixteen `world.set`
  calls each made a table: one shared table now.
- Not garbage collection itself: with the collector sampled in slow ticks
  it was 4 of 360 samples.

Shadows: a rider's or car's shadow trailed behind it, and in a scripted
capture sat where the last drawn frame left it. The riders are about 37 m
from the camera, in sun shadow levels that redraw every fourth or eighth
frame. `Graphics::shadows_follow_movers` (on for Luau games) redraws a level
on any frame a caster moved in it (`CloseCasterChanges`, the tracker the
12 m close map already used). Checked on lavapipe against
`KERN_SUN_STAGGER=0`: the same picture. Its GPU cost is not measured yet.

Text: `hud.text` takes `outline` and `outline_color`, the renderer's real
stroke; the game's labels drew eight shifted copies before, which left
notches at the corners (Joep).

Recordings: the pool ran on Mancave (308 MB of Sonniss bundles, 248 takes
for the 35 cues); Joep picks by ear from the page it made. The picker threw
away every file named beep or blip even for the countdown (fixed in
1ab48f39), and a query needs each of its words in a file name, so the brief
got one-word queries for the thin cues.

## Later still: tilted stickers

The HUD hung straight; the Godot original's stickers are askew. The Luau HUD
could not turn anything, so the engine got `hud.tilt(x, y, degrees, scale)`:
what is drawn after it is turned and scaled around a point, until `hud.tilt()`.

- Boxes become one antialiased outline (`HudDrawList::smooth_polygon`, a one
  pixel feather). A rounded box is now a single shape as well, instead of two
  rectangles and four discs that blended twice where they overlapped when the
  colour was translucent.
- The glyph renderer only draws upright text. A turned run
  (`HudDrawList::turn`) is rasterised once, letters over their stroke, into a
  picture and drawn as a turned quad (`hud_turned_text.rs`). Angle, scale,
  position and fading reuse the picture; a new wording, size or colour makes
  a new one (at most 384 pictures, 16 MB). The quad sits in the painting
  order where the text was drawn, so a card that slides over another covers
  its words; upright text still lies over every shape of its layer.
- Online: the wire HUD carries the tilt and the box radius (`warp-couch/4`).

Downhill Rush: every card has its own tilt and sways a little; a card jumps
when its rider gains a place, wins a round or goes out, shakes when a life
is lost, and slides in from the side. The mountain's name, the toasts and
the big text in the middle are tilted too, and their bounce now scales the
picture instead of changing the text size. Checked headless on lavapipe
(pictures and a clip of the cards); not timed on a GPU.

## Later still: runs that head other ways, ledges that differ

Every run went to the bottom right of the screen and every cliff band lay
square across the slope. Both are decided in `lib/course.module.luau`.

- **Direction on screen.** The camera's yaw comes from `view_heading(s)`,
  the valley's heading averaged over 220 m. A planned angle is now added to
  it (`screen_side(s)`: radians from straight down the screen, positive to
  the right). Three in four mountains have the old bottom right as home,
  the rest bottom left or straight down. At a `turn` section the camera may
  hold instead of following (more often when that brings the run back
  home): the riders then swing across the screen and ride on in the new
  direction. After 260 m away from home with no turn to bring it back, the
  camera turns back by itself. `state.side` reports the angle in degrees.
- **Ledges.** `band_edge_s` gives each band its own slant (up to about 37
  degrees, turning about the marked chute so the trail still meets the ledge
  at `b.s`), a bow (a bay or a nose), and two waves of its own; the edge
  stays within `BAND_REACH` (16 m) of `b.s`, and the section is that much
  longer. `band_lift` varies the height along the edge: some bands run out
  into the slope on one side, some have high and low stretches, and some
  drop in two steps with a tread between. Gorges slant as well
  (`CHASM_REACH`). Bots judge a band by where it crosses their own line.

Checked: height maps of ten bands, headless pictures of a bottom-left and a
straight-down mountain, four 100 s races with seven bots (rounds finish, no
script errors), the game test. Not played by a person; straight down shows
less of the slope ahead than the diagonal does.

## Later still: eight kinds of new ground, and weather

Joep picked all eight ideas from the list ("build em all"). All Luau, no
engine change.

- **Sections** (`plan_sections` in `lib/course.module.luau`; the bag now
  holds seventeen kinds, `village` once per mountain and `mega` forced once
  between 30 and 60 % of the length). All of it is shape in `height(s, d)`,
  so what is drawn is what is ridden:
  `fork` (a rib down the middle; the quick side has a gap, `fork_line`),
  `ridge` (`ridge_line`: a winding crest, the ground falls away both sides),
  `mega` (its own grades: a steep run-in, one lip 3 m high, a long landing;
  a bypass beside it), `traverse` (the line turns across the slope for about
  110 m and the camera holds, `traverse_tilt` banks the bench), `wood` (a log
  ride, a wall ride and a plank kicker through `wood_lift`; `built_surface`
  gives planks and roofs their own grip and paint), `village` (houses as
  obstacles, two barn roofs as lips), `rockfall` and `herd` (plain ground;
  the traffic module does the rest). `guide_at(s)` tells bots where the way
  is in sections a fan of straight lines reads badly; bold bots take the
  quick side of a fork and the big lip.
- **Moving things** (`lib/traffic.module.luau`): a pool of seven boulders
  that bound across the way in a `rockfall` section (singly, or as a slide:
  a pause, then five close together) and knock a rider off; herds of seven
  animals that set off across the trail when the leader is 50 m away.
- **Props** (`lib/mountain.module.luau`, `set_pieces`): the arch and flags of
  the big ramp, flags on the ridge and the fork, a fence along the traverse,
  legs under the wood, barn fronts, rails on plank bridges.
- **Weather** (`set_weather`, `weather_tick` in `main.luau`; a start menu
  option, random by default: 46 % clear, 18 % each fog, rain and dusk; no
  rain on snow or in the desert). Fog: `morning:mist` and fog density 0.015.
  Rain: every grip except asphalt times 0.82 (`set_slick`), streaks on the
  HUD, drops on the ground, a `rain` synth bed, birds hushed. Dusk:
  `sunset:clear`, the sun at 24 degrees from the side, sun 5000 and sky
  2000 lux so that a 9000 lux lamp on each bike shows on the ground. The
  sky is baked ahead with `sky.warm` when the next course is started.

Checked in the cloud container (lavapipe, no GPU): a headless picture of
every section kind and of each weather; twelve bot races with seven bots
(seeds 1 to 12, 200 to 333 s each, three to five rounds): no script errors,
every kind of section came up, mean tick 1.6 to 1.9 ms and worst tick 23 ms
outside loading (4 CPUs, three races at once, timed with a temporary wall
clock that is not committed); the game test. Not played by a person, not
timed on a GPU, and the rolling boulders reuse the `thud` and `car_hit`
cues.

## 11 December: a ring under riders in the air, softer ground

Joep: you cannot tell where a rider in the air is over the ground, and the
ground looks too angular and its colours too abrupt; show variants first.

- `lib/landing.module.luau`: a ring in the rider's colour on the slope
  straight below any bike more than 0.45 m up, wider the higher it is. One
  mesh, rewritten only on ticks somebody is in the air; props with finish 2
  glow in `surface.wgsl`.
- Ground shape: the terrain mesh now carries the slope's normal per vertex
  and the shader turns each facet's normal towards it (`DR_ROUND` 0.6),
  except where the two differ much, so ledges and cliffs keep their edge.
- Ground colour: `emit_row` blends each vertex with its neighbours across
  the row and with the row above (`SOFTEN` 1), built surfaces excepted; the
  grit is smooth noise instead of 14 cm blocks (`DR_SOFT_GRIT`).

Shown as A (as it was), B (the above) and C (`DR_ROUND` 1, `SOFTEN` 2: five
vertices wide); Joep chose B. Checked with headless pictures on lavapipe and
a 4000 tick bot race; not played, not timed on a GPU.

