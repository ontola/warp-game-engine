# Pocket Aces

Texas Hold'em for two to six people at one table, ported from the Godot game
([joepio/pocket-aces](https://github.com/joepio/pocket-aces)) to a Luau game
on the warp runtime. The TV shows the lounge and its players (Warp Humans in
their lobby colours) in slow close-ups; each player's phone holds their two
cards and, on their turn, the actions.

```sh
cargo run --release -p warp -- run games/pocket-aces --players 2
```

- `lib/rules.module.luau`: the poker rules, plain data (deck, blinds, side
  pots, showdown, hand names). `lib/rules_test.module.luau` is the port of
  the Godot checks (7,000+ checks, 400 random hands): `cargo test --release
  -p warp --test game pocket_aces`, or the console `lua return debug.selftest()`.
- `lib/room.module.luau`: the room (panelled walls, fireplace, bar, lamp,
  paintings) and its lights. `lib/director.module.luau`: the camera shots
  (wide, slow push-in on whoever acts, reactions, board, winner).
  `lib/hud.module.luau`: name plates, board, pot and the turn caption.
- `phone/`: the phone page (same messages as the Godot game). Off turn it
  is dark and calm; on turn it lights up and buzzes.
- Controllers work too: A check/call, B fold, X raise (stick sets the
  amount), hold Y to peek at your cards on the TV. Before the first deal
  everyone taps Ready on the phone or presses A.
- A phone that leaves never pauses the table: that player gets 20 seconds
  per turn, then checks or folds, and the TV says "phone away".
- Settings from the app: starting chips, big blind, seconds per turn.
- Headless: `KERN_ADAPTER=software cargo run --release -p warp -- script
  games/pocket-aces games/pocket-aces/scripts/shots.json --out /tmp/pa --players 4`.
  Without a host, the console line `phone ID on|off|JSON` plays a phone.
- `tools/make_assets.py` writes the cards, chips, table, lamp, floor,
  wallpaper and paintings in `assets/`.
