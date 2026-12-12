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

## Passing content to a Luau game

A game can opt in by exporting a `mod_content(packs)` hook. A mod file
under `$WARP_MODS/orchard/items.luau` might return the following data.

```lua
return { content = { fruit = { { id = "pear", points = 3 } } } }
```

Each game script that exports the hook receives its own snapshot. The
host calls it before `init` on load and restart, then after a successful
script change or removal, before any `reload` or new `init` hooks. Only
game scripts receive the callback. Mod scripts can still run their usual
hooks. Each entry has the folder ID, full module name and a private copy
of its `content` table. Entries follow module path order. The array is
empty when there are no contributions. Rebuild the catalogue from it so
switching off a mod removes its entries.

```lua
local fruit = {}
return {
    mod_content = function(packs)
        local nextFruit = {}
        for _, pack in packs do
            -- pack.id == "orchard", pack.source == "+orchard/items.luau"
            for _, item in pack.content.fruit or {} do
                nextFruit[pack.id .. "/" .. item.id] = item.points
            end
        end
        fruit = nextFruit
    end,
}
```

Use plain tables with string or finite number keys. Values can be plain
tables, strings, finite numbers or booleans. Each file can contribute up
to 4,096 entries in total, 64 KiB of string data including keys and 16
levels of tables. Repeated references count each time. The host logs and
skips exports outside these limits, including cycles, functions and
tables with metatables. A script load error keeps the previous exports.
Games define their own fields and validate them before use.

[Hollowhearth's mod guide](../../games/hollowhearth/MODS.md) shows a
complete registration library and playable examples using this hook.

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
