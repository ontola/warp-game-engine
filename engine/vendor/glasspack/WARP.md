# Glasspack's engine core

Copied from [bandits-sf/glasspack](https://github.com/bandits-sf/glasspack) at
`e17fe30c8f001ec2862873de57b76ff4459a16db` (26 December 2026), MIT licence, by
Nathan Spady ([LICENSE](LICENSE)).

- `core/` and `cars/` are upstream's files, unchanged. Left out: the car around
  the engine (`car.*`, `precise.h`), because Warp's physics moves the car, and
  the web, demo and check folders.
- `src/`, `build.rs` and `Cargo.toml` are Warp's: a safe Rust interface and a
  shim for Microsoft's compiler (`src/core.cpp`).

To update: copy `core/` and `cars/` again, compare `ENGINE_VERSION` with
`SPEC_VERSION` in `src/lib.rs`, and run `cargo test -p glasspack`, which
compares every engine's measured loudness with the stored one.

Games use it through the `audio` crate: [audio.md](../../docs/audio.md#engine-sound).
