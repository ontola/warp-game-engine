# Bombing Bugs

Play a ladybug, ant, bee or beetle in a clay garden. Scuttle between mossy
rocks, plant bombs, blow open the sand mounds, grab what they hide and be the
last bug (or team) standing. Bombs burn in crosses; a chain of them takes out
whole rows.

A port of the Godot game (`ontola/gamenight-games`, `bombing-bugs`) to Warp,
in Luau only. One to four people, bots fill the other corners.

```sh
cargo run --release -p warp -- run games/bombing-bugs
```

## Playing

| | Controller | Keyboard |
| --- | --- | --- |
| Scuttle | Left stick or D-pad | WASD or arrows |
| Plant a bomb | A | Space |
| Set off remote bombs | B | Backspace |

You can walk off a bomb you just planted but not back onto it. Results last a
few seconds, or press A for the next round; the winner gets a close-up and a
gloat.

Power-ups hide in the sand: more bombs, more range, speed, kick, ghost (walk
through mounds), mega bomb, remote, pierce (bores through mounds), square
blast, a line of bombs at once, and the skull, which curses you and spreads to
whoever you bump into.

The start menu (`options` in `main.luau`) picks teams, the garden, its size,
friendly fire, fuse time, speed, how much sand and whether power-ups drop.

The gardens:

- Classic, with pillars and loose stones: clover garden, seed crossroads,
  pebble islands, scattered stones and boulder field.
- With a shape, from walls, ponds and islands: pond island, winding stream,
  twin ponds, stone fort, four gardens, diamond, whirlwind, heart pond and
  smiley garden. Heart pond and smiley garden are pictures of nine by seven
  cells: they fill a small garden and sit in the middle of a larger one, with
  loose stones round them.
- A surprise: a shaped garden three times out of four, else a classic one.

Nothing walks over water, and bombs don't roll over it either, but a blast
passes right across it. Shaped gardens get less loose sand, so the shape
stays readable.

## How it is built

| File | What |
| --- | --- |
| `main.luau` | Roster, rounds, camera, sound cues, fire on fallen bugs, HUD |
| `lib/match.module.luau` | The rules, line for line from `match.gd`: grid, bombs, blasts, power-ups, curses, bots; the gardens' layouts and shapes |
| `lib/garden.module.luau` | The garden: sand pit, bank, meadow, grass, flowers, snail, rocks, mounds, bombs, pickups, blasts, scorch marks |
| `lib/bug.module.luau` | The four bugs (from `bug.gd`): walk, lay, eleven gloats, burn and fall apart |
| `lib/rig.module.luau` | A small scene graph over sphere and capsule entities (the engine's parenting carries no scale) |
| `lib/clay.module.luau` | Builds clay shapes into reshapeable meshes: balls, rods, rings, stones |
| `lib/icons.module.luau` | The power-up icons as discs and strokes, for the pickups and the name cards |
| `surface.wgsl` | Matte clay with a fine world-space grain, like the Godot `earth_material` |
| `sounds/` | Synth patches: the shared boom, and pickup, lay, curse, kick and out jingles |

All meshes are made in `init`: two scenery sets (one on screen, the next
garden built a few rows per tick in the background), and pools of rocks,
mounds, pickups and bombs that a round only places. Nothing new is created
during play, so the renderer never rebuilds mid-round.

Every burning cell is its own engine explosion (`fx.explosion` with
`merge = false`, so neighbours don't merge into one big cloud), spreading out
from the bomb a cell at a time. The winner's close-up clips everything nearer
than 2.2 m (`camera.set` `near`), so grass and rocks in front never hide it.

## Checks

```sh
warp check games/bombing-bugs --ticks 6000          # rounds of bots, no errors
warp script games/bombing-bugs games/bombing-bugs/scripts/smoke.json --out OUT
```

The smoke script captures the countdown, a moment with bombs going off and
play after seven seconds. `scripts/closeups.json` films every bug in every
gloat (`lua closeup(who, style)` holds the countdown and cuts to it).
