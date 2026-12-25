# Pocket Aces

Texas Hold'em for two to six people at one table, ported from the Godot game
([joepio/pocket-aces](https://github.com/joepio/pocket-aces)) to a Luau game
on the Warp runtime. The TV shows a rainy night in a Dutch brown café.
Each player's phone holds their two cards and, on their turn, the actions.

```sh
cargo run --release -p warp -- run games/pocket-aces --players 2
```

- `lib/rules.module.luau`: the poker rules, plain data (deck, blinds, side
  pots, showdown, hand names). `lib/rules_test.module.luau` is the port of
  the Godot checks (7,000+ checks, 400 random hands): `cargo test --release
  -p warp --test game pocket_aces`, or the console `lua return debug.selftest()`.
- `lib/room.module.luau` builds the room and updates the lighting.
  `surface.wgsl` draws the rain, passing lights, fire, wood and textiles.
- `lib/acting.module.luau` controls six distinct rhythms for watching
  opponents, reacting to bets and reaching for cards. Eyes settle before
  the head follows. The acting uses public actions and elapsed time only.
  A thinking player may rub their chin, tilt their head, half smile, nod
  twice, shake their head slightly or hold their breath. The table waits
  14–24 seconds before the first such reaction and 26–46 seconds between
  opportunities, with at most one per turn. Peeking or pushing chips
  interrupts the chin rub. Cards rest on the
  felt between peeks. Bots glance at them occasionally. For people the
  phone toggle or controller triggers the gesture, even off turn.
  The fingers rest on the padded rail, curl to peek and release in
  sequence as the player reaches to slide chips.
  The 3D pocket cards have backs on both sides
  throughout play and folds. Only live hands at a contested showdown
  reveal their faces on the table.
- `lib/chips.module.luau` animates blinds, bets, collection and payouts.
  Each seat queues transfers separately, so play can continue during a
  push. A moving stack counts toward its destination only after landing.
  The game currently plays silently.
- `lib/director.module.luau` frames the table, the board and individual
  players. A tight portrait holds near the opponent's eyeline for reactions.
  A brief tracking shot shows the real cards on each new street.
  Nearby opponents can share a reaction shot.
  `lib/hud.module.luau` anchors name plates, stacks and the pot to the
  felt. A turn caption takes over when the active plate is out of frame.
- Splitscreen Club supplies each name, sweater colour and pixel portrait.
  The portrait on the phone and TV uses the same colour ring as the
  sweater. Bots have a spade. The phone receives rendered PNGs keyed by
  session player ID on connection, sync and roster changes.
- `phone/` uses the TV's Barlow Condensed typeface, brass and ivory.
  Raise opens the amount controls. Tapping the cards sends
  `{"action":"peek","hand":1,"open":true}` with the current hand number.
  Hiding the cards sends `open: false`. These messages carry no card values,
  never advance the turn and never reveal faces on the TV.
- Controllers work too: A check/call, B fold, X raise (stick sets the
  amount), hold Y to peek at your cards on the TV. Before the first deal
  everyone taps Ready on the phone or presses A.
- Before the first hand, someone without an open phone or a press of A
  holds up the ready ones for 20 seconds at most.
- A phone that leaves never pauses the table: that player gets 20 seconds
  per turn, then checks or folds, and the TV says "Away".
- Settings from the app: starting chips, big blind, seconds per turn.
- Headless: `KERN_ADAPTER=software cargo run --release -p warp -- script
  games/pocket-aces games/pocket-aces/scripts/shots.json --out /tmp/pa --players 4`.
  Without a host, the console line `phone ID on|off|JSON` plays a phone.
- `tools/make_assets.py` writes the cards, chips, table, lamp, floor,
  wallpaper and paintings in `assets/`.
