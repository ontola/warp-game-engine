# Hexstead

A hex-island settling board game for one to six people, ported from the
Godot game ([joepio/hexstead](https://github.com/joepio/hexstead)) to a Luau
game on the Warp runtime. The TV shows the island big, in 3D; each player's
phone holds their cards and, on their turn, what they can do. Bots fill the
table up to three, and a player without a phone is played by a bot after
15 seconds (A on a controller lets the bot play at once).

```sh
cargo run --release -p warp -- run games/hexstead
```

## How it plays

- A new island every game: 18 fields with numbers (6s and 8s never touch,
  equal numbers never touch) and a lake, where the storm starts. Nine
  harbours on the coast: five take one good at 2 for 1, four take any good
  at 3 for 1.
- Everyone founds a hamlet and lays a road, then again in reverse order;
  the second hamlet pays one card per field it touches.
- On your turn you roll; every field with that number pays each hamlet on
  it one card (a town two). A 7 brings the storm: whoever holds more than 9
  cards loses half, and you move the storm onto a field (never the lake),
  which then pays nothing; the neighbour there with the most cards gives you
  one.
- Build roads, hamlets (1 point), towns (2 points) and festivals (1 point,
  at most two). The longest unbroken road of at least 5 sides is the Long
  Road (2 points). Trade with the bank (4 for 1, better at your harbours and
  with the market's good of the round at 2 for 1) or offer the table a trade
  from your phone; the first to accept trades. First to 10 points wins, and
  a new island rises.

## What is where

| Path | What it is |
| --- | --- |
| `lib/rules` | The rules as plain data (a port of `rules.gd`, plus player trades, harbours, the Long Road and the storm's victim). `R.view` is what a phone sees. |
| `lib/rules_test` | The Godot checks ported plus new ones, and 25 bot games (250,000+ checks): `cargo test --release -p warp --test game hexstead`, or `lua return debug.selftest()`. |
| `lib/bot` | Bot moves and answers to offers. |
| `lib/terrain` | One height function per field kind (hills, flat farms, terraced clay pits, mountains, lake bowl) with beaches and sea floor. |
| `lib/island` | Ground chunks, sea and lake as packed `world.mesh` parts, built in steps so the next island grows while the last one celebrates. |
| `lib/decor` | What stands on each field: Warp Vegetation card trees (`assets/trees`, `tools/tree_forms.py`), sheep, windmills with lattice sails, farmsteads with a barn, stooks and a paddock, bottle kilns, mines with rails and an ore cart, reeds, harbours with piers and boats. |
| `lib/house` | One builder for every building: stone footing, plaster and timber frame, tiled roof with eaves and bargeboards, shuttered windows, door, chimney (about 150 triangles). `House.paint` turns a player's colour into one that holds up in full sun. |
| `lib/pieces` | Hamlets (three houses round a well), walled towns with a hall and a spired tower, and cobbled roads between kerbs in the owner's colour, rising out of the ground when built; the glowing hints of where a phone player may build. |
| `lib/flags` | What carries a player's colour: a banner at each village, the sail of their ship, and the standard on the beach that rises for whoever is on turn and stands over the winner. The round medallion shows the player's Splitscreen Club picture (`kit/face`, slot = seat, slot 7 for the standard; a robot for a bot), with an emblem per seat below it. Preview with portraits: `WARP_FACES=lobbies/game-room/assets/demo-faces.json`. |
| `lib/pool` | Every generated mesh comes from here. A new mesh rebuilds the renderer and stops the picture, so init makes all a game and the next island can need, and later ones rewrite a spare. `debug.census().late` counts slips; the test wants 0. |
| `lib/die` | A die as real geometry: round edges, a hollow bowl with a soft lip for every pip. |
| `lib/life` | What moves between turns: villagers and ox carts on the players' roads, chimney smoke, a ship for every player, gulls and dolphins. For show only. |
| `lib/show` | Giant dice tumbling onto a spit of sand, a 3D card rising from each field that produces and flying to the village that earns it, the storm cloud (one billowing mesh) with rain and lightning, fireworks. |
| `lib/tv` | The camera director (sweep, close-ups, dice, aim, winner orbit) and a light overlay in the Godot game's paper look: number tokens, harbour tags, scores, market day, turn banner, offers. |
| `lib/mk` | Small mesh builder: faces of four vertices, flat or lit round, with colour and finish packed in the vertex uv. A game holds about 472,000 of the 524,288 generated vertices Warp allows (`debug.census().vertices`), so a bigger village or flock has to be paid for elsewhere. |
| `surface.wgsl` | Ground (5 materials blended by height weights, field verges and cart tracks), rock with its own relief, water, props (plaster, wood, roof tiles, stone, cobbles, cloth, fleece, windows, the thunderhead), drifting cloud shadows, wind over the wheat, and the dice's ivory and lacquer. |
| `tools/make_cards.js`, `tools/cards_glb.py` | The cards: paintings made from renders of the island (`scripts/card-*.json`), emblems, faces for the phone (`phone/art`) and the 3D cards (`assets/cards`). |
| `phone/` | The phone page (from the Godot game, plus trading with the table). Picking a spot is a full-screen map that zooms; the cards are a slim bar that opens on a tap. |
| `sounds/cues.luau` | Synthesised dice, pops, hammer knocks, thunder, fireworks, fanfare. |

Pictures: `warp script games/hexstead scripts/look.json --out DIR` (and
`scripts/roll.json` for a throw); the console `lua debug.fast(200)` plays 200
bot moves at once, `lua debug.look(x, y, z, tx, ty, tz)` holds the camera.

## Credits

Trees: Warp Vegetation cards from `games/sideways/assets/trees/cards`.
Fonts on the TV (`fonts/`, game.toml `fonts`) and the phone: Alegreya and
Alegreya SC (SIL Open Font License, `fonts/OFL.txt`); the TV's Alegreya is
the variable font fixed at weight 600. The phone's card pictures come from
the Godot game (MIT).
