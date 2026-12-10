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
- **Blasts.** One `fx.explosion` per burning cell merges into one huge
  grey cloud: the engine clusters blasts that go off close together. The
  Godot game drew lumpy fire billows per cell; here each cell gets a few
  emissive clay puffs (a pool of 320 spheres, five warmed fire looks), and
  only the bomb itself gets the shared explosion.
- **Exposure.** The afternoon sky's EV 13 washed the clay colours out
  against the Godot look (linear tonemap, ambient 0.26, sun 0.74). The game
  fixes EV 13.8, with saturation 1.15, contrast 1.05 and bloom over 3.0.
- **Orthographic camera.** Emulated with a narrow lens from 60 m.

## Checks

`warp check games/bombing-bugs --ticks 9000`: rounds of bots, no errors, no
pickup or ground triangles dropped. `scripts/smoke.json` on lavapipe:
countdown, blasts and play captures, passes in about 15 s.

Open: GPU timing on Mancave and Quest, play by a person, sound recordings,
puffs are smooth spheres where Godot's billows were lumpy.
