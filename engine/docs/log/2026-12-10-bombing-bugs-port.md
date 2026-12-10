# Bombing Bugs ported to Luau, 10 December 2026

Cloud container (4 CPU, no GPU; renders on lavapipe, `KERN_ADAPTER=software`).
Source: the Godot 4.6 game in `ontola/gamenight-games`, `bombing-bugs/src`.
No engine changes.

## What was ported

`match.gd` (rules, gardens, power-ups, curses, bots) line for line into
`lib/match.module.luau`; `bug.gd` (four bugs, walk, eleven gloats, burning
and falling apart) into `lib/bug.module.luau`; `garden.gd` and `clay.gd`
into `lib/garden.module.luau` and `lib/clay.module.luau`.

## Things that did not carry over directly

- **No coroutines.** The Luau sandbox has no `coroutine` library, so the
  background garden build is a queue of closures, run a few per tick.
- **No scale in parenting.** Bugs and bombs are trees of scaled spheres and
  capsules; `lib/rig` computes world transforms and `world.set`s each leaf.
- **Geometry budget.** Everything is made in `init` (the renderer rebuilds
  on any new mesh or look later). Two scenery sets, 146 rock and mound
  meshes, 24 pickups, bombs, scorch marks and a snail come close to the live
  budget of 8 x 65,536 vertices; rocks and mounds are sized exactly to their
  shape for that reason.
- **Blasts.** One `fx.explosion` per burning cell merged into one huge
  grey cloud: the engine clusters blasts within 3 m in the same instant.
  A first try drew emissive clay puffs instead; Joep asked for Warp
  explosions, so `fx.explosion` got `{ merge = false }` (render::blast
  `Blast::cluster`, `Effects::explosion_clustered`) and every burning cell
  is its own blast (radius 1.1 m, 1.4 at the bomb), spreading out 35 ms a
  cell. A 0.55 m blast was over in a fifth of a second.
- **Close-up.** The winner's close-up looks from low in front, so grass
  and rocks in the front rows hid it. Godot clipped everything nearer than
  2.2 m; `camera.set` now takes `near` for the same.
- **Exposure.** The afternoon sky's EV 13 washed the clay colours out
  against the Godot look (linear tonemap, ambient 0.26, sun 0.74). The game
  fixes EV 13.8, with saturation 1.15, contrast 1.05 and bloom over 3.0.
- **Orthographic camera.** Emulated with a narrow lens from 60 m.

## Checks

`warp check games/bombing-bugs --ticks 9000`: rounds of bots, no errors, no
pickup or ground triangles dropped. `scripts/smoke.json` on lavapipe:
countdown, blasts and play captures, passes in about 15 s.

Playtest on Mancave (RTX 5070 Ti, 4K window rendering 2560x1440): the
first launch showed no frame for about 50 s ("scene built in 46070 ms"),
all of it compiling the shade kernel with the game's surface. Lavapipe
spends about 10 s there too, the same as Downhill Rush with the driver's
shader cache off, so it is the cold compile any game with a surface pays
once. Scene fps swung between 26 and 85 in the first 20 s.

Open: GPU timing on Mancave and Quest, play by a person, sound recordings,
the cold shade compile freezing the first launch.

## Playtest round 2 (Joep, 2026-12-10 evening)

"Te veel rook, de stenen zien er gek uit, gras moet tot de rand."

- **Smoke.** Each cell of a bomb's cross was a full explosion with a full
  plume: a 3.4 m baked smoke cloud per cell that hung for 4.6 s and hid
  rows of rocks and bugs. `fx.explosion` takes `smoke` (0 to 1) now,
  plumbed through `render::blast::Blast::smoke` into the effects: fewer
  billows, or a smaller baked plume that clears sooner. The centre of the
  cross gets 0.3, the arms none.
- **Rocks.** Not lighting: `Clay.rings` summed the two triangles of each
  quad with opposite windings, so the smooth normals were partly cancelled
  garbage and the flip-outwards test turned some inwards. That drew dark
  dents on rocks and folded facets on the mounds (an overhead sun showed
  the same patches). Both triangles now wind the same way; rocks and
  mounds shade smooth like the Godot ones. The same fix applies to every
  ring shape (bank, balls, rods).
- **Grass.** Blades start right at the bank's crest instead of 0.4 m past
  it, clump density is per screen instead of per metre (about 6,000 blades
  for every garden size), the garden is planted for the camera of its own
  size (it used the camera of the round before) and out to a 21:9 screen,
  so a window that goes fullscreen on a wider screen still has grass at
  its sides.
