# Hidden Armies

A hidden-rank battle board game for the big screen, 1 to 6 people. Two
armies of 16 sculpted figures face each other on a stone dais with two
pools, in a court between their castles. Your phone shows your own ranks;
the TV shows only hooded standard bearers, until two pieces meet. Then the
camera drops between them, both figures turn face up and the battle plays
out: steel on steel, dragon fire, a wizard's bolt, a powder trap going off.
Take the enemy Crown, or leave the enemy unable to move, to win.

```sh
cargo run --release -p warp -- run games/hidden-armies --players 2
```

## Rules

| Piece | Rank | Count | Note |
| --- | --- | --- | --- |
| Dragon | 8 | 1 | Beats everyone, but the Spy slays it when the Spy attacks |
| Wizard | 7 | 1 | |
| Captain | 6 | 1 | |
| Knight | 5 | 2 | |
| Soldier | 4 | 2 | |
| Sapper | 3 | 2 | Defuses powder traps |
| Scout | 2 | 3 | Runs any distance in a straight line (and gives itself away) |
| Spy | 1 | 1 | |
| Powder trap | | 2 | Never moves; blows up any attacker but a Sapper |
| Crown | | 1 | Never moves; lose it and you lose |

One step a turn, up, down, left or right, never into a lake. Moving onto an
enemy is a battle: the higher rank wins, equal ranks both fall, and both
pieces stay face up for everyone afterwards. A piece may shuttle between the
same two cells four moves in a row, not five. 120 moves without a battle is
a draw.

## Who plays

- One person plays the house general (`lib/bot`), which only uses what its
  own side may know: what battles revealed and which enemy pieces moved.
- More people split into Sun and Moon teams that share an army and take
  turns moving it. Every member's phone shows the team's ranks.
- Every flag shows its player: each standard bearer carries the profile picture
  of one of the army's members, and the great standards beside the board show
  who moves for the army and blow harder on its turn. The house has a robot.
- A person without a phone plays on a controller against the house; the TV
  then shows their ranks (nobody else is looking): stick or d-pad moves the
  cursor, A picks a piece and then where it goes, B drops it, Y deals a new
  setup, A is ready.
- Someone with no open phone and no controller holds up nobody: after 25
  seconds the house readies their army or makes that one move.

## Files

- `lib/rules.module.luau`: the rules as plain data, `R.view(g, team)` is
  what one side (or the TV, team 0) may know. `lib/rules_test.module.luau`
  checks battles, moves, lakes, scouts, the two-square rule, private views
  and plays seeded bot games to the end: `cargo test --release -p warp
  --test game hidden_armies`, or the console `lua return debug.selftest()`.
- `lib/figures.module.luau`: which model stands for which rank and army.
- `lib/board.module.luau`: places the dais, castles, ruins, firs and peaks,
  the woods on the slopes (`lib/woods_data`, written by `court.py land`), the
  grass and wild flowers beside the court (Downhill Rush's flowers), and burns the fire baskets (`M.fire`).
- `lib/show.module.luau`: moves, battle films (chosen by the winner's kind),
  marks on the slabs and the camera. The rules decide first; the film only
  tells it. It films from the sunny side; the few figures in the way step
  out of the shot.
- `lib/tv.module.luau`: the TV's overlay: army plaques, the battle card,
  rank shields, headlines.
- `surface.wgsl`: slabs of pale limestone and slate, the pools with their
  mosaic floor, carved stone, the ground and the mountains.
- `phone/`: the phone page. Setup: tap two pieces to swap them, New setup,
  Ready. Play: tap a piece, then a highlighted cell; red rings are attacks.
  The phone never shows enemy ranks a battle has not revealed.
- Headless: `KERN_ADAPTER=software cargo run --release -p warp -- script
  games/hidden-armies games/hidden-armies/scripts/battles.json --out /tmp/ha`
  stages four battles (`debug.duel(a, b)`) and captures them;
  `scripts/shots.json` shows setup and a house-against-house game
  (`state.autoplay = true`). Without a host, the console line
  `phone ID on|off|JSON` plays a phone.

## One look

The TV and the phone share one language: plaques of dark stone with cut
corners in a metal frame, crests on shields, Cinzel for names and titles,
Alegreya Sans for the rest (both SIL OFL, `fonts/`). Gold belongs to the Sun
army, silver to the Moon army, bone to nobody. `lib/tv` and
`phone/phone.css` hold the same colours: change them together.

## Making the figures

`tools/sculpt` builds every model in Blender as a Python module
(`uv venv -p 3.13`, `uv pip install bpy pillow scipy`):

- `body.py`: a posed human from MakeHuman's CC0 base mesh and targets
  (from the PyPI package `anny`; `ANNY_DATA` points at its `mpfb2` folder).
- `kit.py`: materials, shapes, simulated cloth, and the bake of the
  sculpted parts (about 280,000 triangles) onto a game mesh with 1024 px
  colour, normal and occlusion/roughness/metal maps. Faces nobody can see
  are dropped first; `share` gives a part, such as a face, more of the map.
- `armour.py`, `dragon.py`, `pieces.py`: plate, cloaks, arms and the eleven
  figures. `python pieces.py knight sun --view` draws one quickly;
  `PY=python sh all.sh` bakes all 22 (about 2 minutes each).
- `after.py low` makes the phone's lighter figures, `after.py art` their
  portraits for the phone page, `after.py slabs` its stone.
- `court.py board castle props land` makes the battlefield.
- `spruce.py` draws the boughs needle by needle and writes the trees for the
  TV and the phone (numpy and pillow only, a few seconds).
