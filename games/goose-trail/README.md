# Goose Trail

The old goose game (ganzenbord) for the whole family, 1 to 6 people plus
house geese. 64 stepping stones spiral in over a round island in a mountain
lake, from the lych-gate at the jetty to a pavilion with a golden dome.
Swipe the two bone dice off your phone (or press A); your goose, in a
knitted scarf of your lobby colour with your profile picture on its medal, hops along, and what happens to it on the
special stones is played out in full.

```sh
cargo run --release -p warp -- run games/goose-trail --players 2
```

## Rules (`lib/rules.module.luau`)

- Throw two dice and walk that many stones. Land exactly on 63 to win; extra
  steps bounce back.
- Goose stones (blue slate with brass geese: 5, 9, 14, 18, 23, 27, 32, 36, 41,
  45, 50, 54, 59): fly on by the same throw, unless you bounced back onto one.
- 6 bridge: cross to 12. 19 inn: miss a turn. 31 well and 52 prison: wait
  until another goose lands there and takes your place. 42 maze: back to 39.
  58 skeleton: back to the start.
- A first throw of 6 + 3 goes straight to 26, 5 + 4 to 53.
- `lib/rules_test.module.luau` checks each rule and plays 200 seeded games
  to the end: `cargo test --release -p warp --test game goose_trail`, or the
  console `lua return debug.selftest()`.

## Files

- `lib/trail.module.luau`: the spiral, the island's models, the woods, the
  meadow's grass and drifts of wild flowers (Downhill Rush's), and `SHOT`: the side from which the camera looks at each
  square, chosen so that nothing big stands in the way.
- `lib/pieces.module.luau`: the goose (a standing and a flying body, two
  wings, a scarf) and the dice (`UPRIGHT[n]` turns face n up).
- `lib/show.module.luau`: a throw as a film: dice, hops, flights, the trot
  over the bridge, lost in the maze, down the well, the cage that falls, the
  skeleton that rises, the lap of honour; and the camera. `M.shown` is what
  the boards may tell while a throw still plays.
- `lib/tv.module.luau`: the TV's overlay. `phone/phone.css` speaks the same
  language: dark oak in brass with cut corners, Cinzel and Alegreya Sans
  (SIL Open Font License, `fonts/`).
- `phone/`: on your turn two dice over the whole screen to flick up (a tap or
  the keyboard throws too). The page sends `{action = "throw", power, aim}`:
  how hard and how much to the side. That decides how far the dice roll on the
  TV (`landing` in `lib/show`), never what they show. Then the last dice and a map of the
  island with every goose. A phone that drops out never holds up the table:
  without a controller that goose throws by itself after 20 seconds.
- `surface.wgsl`: stone, slate, tiles, plaster, timber, hedge, lake and
  mountains. A model's material picks its kind by `extras.warpSurface`.
- Headless: `scripts/shots.json` shows every special square
  (`state.look = {pos, target, fov}` fixes the camera, `debug.throw(a, b, from, power, aim)` forces a throw, `state.autoplay = true` lets every
  goose throw by itself, `debug.look` places the camera).

## The models

`tools/sculpt` builds them in Blender as a Python module
(`pip install bpy pillow numpy scipy`), with Hidden Armies' sculpting kit:

```sh
python games/goose-trail/tools/sculpt/goose.py          # stand fly wing scarf
python games/goose-trail/tools/sculpt/neck.py           # splits stand.glb into body, head and leg, after goose.py
python games/goose-trail/tools/sculpt/isle.py           # land stones scenes hedge parts
python games/goose-trail/tools/sculpt/phone.py goose    # or oak, map CAPTURE.png
```

The scarf is numbers in `lib/scarf_data.module.luau`, because a mesh the game
builds itself can take each player's colour and a model file cannot. Change
the spiral in `lib/trail` and `isle.py` together, and take the phone's map
again with `scripts/map.json`. The spruces are Hidden Armies', the birches and
broadleaves Hexstead's.
