# Players' mods

A player's mod is a small Luau layer on top of a game: a few files that
change numbers, lists or hooks. Players switch mods on and off while they
play; the Splitscreen Club host decides which ones are on. Design (Dutch):
https://claude.ai/artifact/3JsWpJxd2aiEKSvsYxQGe3

## The contract

- The host sets `WARP_MODS` to a folder with one subfolder per mod that is
  switched on: `$WARP_MODS/<mod-id>/*.luau` (ids: lower-case letters,
  digits and `-`). Files directly in `$WARP_MODS` are ignored.
- Switching on = the host writes the mod's folder. Switching off = it
  removes the folder. The game picks both up on its next poll, while it
  runs: no restart.
- A game's script host opts in with `host.mods(dir)` or
  `host.mods_from_env()` (engine/crates/script). The `warp` runtime (Luau
  games) always does.
- A mod's modules are named `+<mod-id>/<path>` and always run after the
  game's own modules, whatever the names: a mod's data overrides the base,
  and its hooks run last. `Module::is_mod` and `Module::mod_id` tell them
  apart (for errors shown next to a switch).
- When a mod is switched off, each of its modules' `unload()` runs first
  (same sandbox and step budget), then the modules drop. Use it to undo
  what the mod placed in the world. Data a game re-reads from all modules
  (Spellstorm's effects, tomes, monster values) falls back to the base by
  itself.
- A broken mod keeps its previous version, or stays off; the game runs on.
  The same sandbox rules as every module (no os/io, `math.random`, clock;
  step budget; memory cap).

## In a browser (and the Android host)

There is no environment there. The page (lobbies/game-room/host
`mods.rs`) fetches the mods that are on from the cloud's poll reply, keeps
them in the vfs under `warp-mods/<game>/<id>/`, and calls
`script::set_mods_dir` before a game loads, so `mods_from_env` finds them.
A game in a Web Worker gets the same files sent over (`gameMods` in
worker-host.js, `worker_mods`). `script::sync_mods` writes only what
changed (the vfs keeps a file's stamp when its bytes stay the same).

## What a game says about how fast a change lands

Each game's mods README lists what applies at once and what waits for the
next round or level (see luau-or-rust.md, "Live reload"). A mod follows the
same rules as an edit of the base files.
