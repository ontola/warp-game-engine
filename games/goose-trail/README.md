# Goose Trail

The old goose game (ganzenbord) for the whole family, 1 to 6 people plus
house geese. 64 stepping stones spiral in over a round island in a lake to a
golden pavilion. Throw the two dice from your phone (or press A); your clay
goose, in your lobby colour, hops along. The dice tumble onto the island
next to it and the camera follows every hop.

```sh
cargo run --release -p warp -- run games/goose-trail --players 2
```

## Rules (`lib/rules.module.luau`)

- Throw two dice and walk that many stones. Land exactly on 63 to win; extra
  steps bounce back.
- Goose stones (gold with a white wing: 5, 9, 14, 18, 23, 27, 32, 36, 41, 45,
  50, 54, 59): fly on by the same throw.
- 6 bridge: cross to 12. 19 inn: miss a turn. 31 well and 52 prison: wait
  until another goose lands there and takes your place. 42 maze: back to 39.
  58 skeleton: back to the start.
- A first throw of 6 + 3 goes straight to 26, 5 + 4 to 53.
- `lib/rules_test.module.luau` checks each rule and plays 200 seeded games
  to the end: `cargo test --release -p warp --test game goose_trail`, or the
  console `lua return debug.selftest()`.

## Files

- `lib/trail.module.luau`: the spiral, stones, the scene on every special
  square (bridge, inn, well, hedge maze, cage, grave, pavilion, start gate),
  trees round the shore, the lake.
- `lib/pieces.module.luau`: the geese (body plus two wings that flap on a
  flight) and the dice (`UPRIGHT[n]` turns face n up).
- `lib/show.module.luau`: the dice throw, hops, goose flights, bridge arc,
  maze spin, skeleton fright, inn/well/prison captions, fireworks, the
  camera and the HUD.
- `lib/shapes.module.luau`: clay shape helpers, copied from Hidden Armies.
- `phone/`: one big Throw button on your turn, the last dice, everyone's
  square. A phone that drops out never holds up the table: that goose
  throws by itself after 12 seconds.
- Headless: `scripts/shots.json` (`debug.throw(a, b)` forces a throw,
  `state.autoplay = true` lets every goose throw by itself).
