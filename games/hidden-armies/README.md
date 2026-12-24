# Hidden Armies

A hidden-rank battle board game for the big screen, 1 to 6 people. Two
armies of 16 clay figurines face each other on a table-top field with two
lakes. Your phone shows your own ranks; the TV shows only banners, until two
pieces meet. Then the camera drops to the table, both figures turn face up
and the battle plays out: steel on steel, dragon fire, a wizard's bolt, a
powder trap going off. Take the enemy Crown, or leave the enemy unable to
move, to win.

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
- A person without a phone plays on a controller against the house; the TV
  then shows their ranks (nobody else is looking): stick or d-pad moves the
  cursor, A picks a piece and then where it goes, B drops it, Y deals a new
  setup, A is ready.

## Files

- `lib/rules.module.luau`: the rules as plain data, `R.view(g, team)` is
  what one side (or the TV, team 0) may know. `lib/rules_test.module.luau`
  checks battles, moves, lakes, scouts, the two-square rule, private views
  and plays seeded bot games to the end: `cargo test --release -p warp
  --test game hidden_armies`, or the console `lua return debug.selftest()`.
- `lib/figures.module.luau`: the ten piece figures and the secret banner
  bearer, each a clay mesh on a plinth in its army's colour.
- `lib/board.module.luau`: the table, lakes, castles and the valley.
- `lib/show.module.luau`: moves, battle films (chosen by the winner's kind),
  the camera and the HUD. The rules decide first; the film only tells it.
- `phone/`: the phone page. Setup: tap two pieces to swap them, New setup,
  Ready. Play: tap a piece, then a highlighted cell; red rings are attacks.
  The phone never shows enemy ranks a battle has not revealed.
- Headless: `KERN_ADAPTER=software cargo run --release -p warp -- script
  games/hidden-armies games/hidden-armies/scripts/battles.json --out /tmp/ha`
  stages four battles (`debug.duel(a, b)`) and captures them;
  `scripts/shots.json` shows setup and a house-against-house game
  (`state.autoplay = true`). Without a host, the console line
  `phone ID on|off|JSON` plays a phone.
