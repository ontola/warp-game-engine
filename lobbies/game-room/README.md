# Game Room in Warp

The Splitscreen Club Game Room lobby (gamenight `lobbies/game-room`), rebuilt on
Warp: the same room, props, doors, shelf and lobby logic, talking to the
Splitscreen Club host over the lobby protocol.

UI colours, type, panels, glyphs, layout zones and motion: [DESIGN.md](DESIGN.md).

```
cargo build --release -p game-room
game-room play                 # demo party with bots, in a window
game-room lobby [--windowed]   # the real lobby: joins the host at GAMENIGHT_ADDR
game-room live-shot --host --out room.png   # headless, against a running host
```

Started by the host with `GAMENIGHT_LOBBY_API=1` and no arguments, it runs
as the lobby, so it registers like any replacement lobby. Add it to
`local-games.json` in the Splitscreen Club data folder (next to `shelf.json`) with
absolute paths:

```json
[{"id":"warp-game-room","title":"Game Room (Warp)","launch":{
  "command":"C:\\dev\\warp-playtest\\target\\release\\game-room.exe",
  "env":{"GAMENIGHT_LOBBY_API":"1"}
}}]
```

Then pick it under **Switch lobby** in the Start menu, with
`gamenight-launcher --choose-lobby`, or at `http://127.0.0.1:7913/host/lobby`.

## When nobody is there

- **Behind a game** the room draws nothing. The host saying a game has the
  screen is enough; on Windows another program's window over all of the room
  counts too.
- **After ten minutes without input** a game the host started asks for the
  lobby, as Back does, so the match waits there paused. The room then shows
  for two minutes (ten when someone pressed something), goes black and stops
  drawing. Any button, key, mouse movement or phone lights it; that press does
  nothing else.
- Input is a controller that changes (not a drifting stick), a phone page, a
  key, the mouse, a player or game added to the party, or live control.
  A window that moves or resizes under a still mouse is not input: a TV whose
  HDMI drops out for a moment does that.
- `SPLITSCREEN_IDLE_MINUTES=N` changes the ten minutes, `0` turns it off; in a
  browser `?idle=N`. An HTML game in the browser page is never sent back: the
  page does not see its keyboard and mouse.

The clock is `splitscreen_club::idle`, the room's side `src/rest.rs`, and the
shell's side `app::Game::rests`. See it with `live-shot --resting`.

In a browser, with the Luau games on its shelf and a small host in the
page (`host/src/lib.rs`): `python3 engine/tools/build-web.py --warp
--serve`, see engine/docs/browser.md. `game-room bake-light --out FILE`
writes the room's light bake that build ships, so the page need not bake.
