# mlua 0.12.2, patched for the browser

A copy of the [mlua](https://crates.io/crates/mlua) crate 0.12.2 (MIT), used
through `[patch.crates-io]` in the workspace Cargo.toml so that `warp` (Luau
games) builds for wasm32-unknown-unknown. Only `src`, `Cargo.toml`, the
licence and README are kept; the `[[test]]`, `[[bench]]` and `[[example]]`
targets and dev-dependencies are dropped from `Cargo.toml`.

Changes, which only matter on wasm32:

- `src/luau/heap_dump.rs`: `HeapDump::new` returns `None` on wasm32 (it used
  `libc::tmpfile` and stdio, which the libc crate does not have there).
- `src/lib.rs`: unused-code warnings are allowed on wasm32 (the heap dump's
  helpers).

Luau's C++ itself is compiled by `engine/tools/build-web.py` (see
`engine/docs/browser.md`, "Luau").

Warp's own addition (all targets):

- `Lua::set_step_budget(budget, message)` (`src/state.rs`, field
  `step_budget` in `src/state/extra.rs`): an interrupt that only counts an
  `AtomicU32` down and raises a runtime error with `message` at zero. It
  replaces a `set_interrupt` callback that did the same through
  `callback_error_ext` on every interrupt, which cost more than half of the
  time Luau games spent running scripts.
- `Lua::set_slice_due(fn() -> bool)` (same files): asked by the same
  interrupt; true yields the running Lua thread, so a host can spread one long
  call over several frames (`script::Host::run_slowly`). Never yields where
  Luau cannot (inside a native call or a metamethod).
