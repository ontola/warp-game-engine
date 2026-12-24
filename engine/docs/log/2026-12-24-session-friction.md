# What slows sessions down, 24 December 2026

Why AGENTS.md was cut to a routing page and `preflight.py`, `known-traps.md` and
`dev-machines.md` were added. Main at de24be0.

## Red CI

All 108 failed runs of the native workflow from 20 to 24 December, read from
the job logs. A run can have several causes; many repeat because main itself
was red.

| Cause | Runs | Of the 48 pull request runs |
| --- | --- | --- |
| hello-warp's copy of the starter not updated | 30 | |
| Shader override list not updated | 18 | |
| Either of the two copies | 43 | 16 |
| A target that does not compile (30 of them `render` examples) | 38 | |
| Copies or compile errors together | 76 | 31 |

The compile errors were a new struct field, a removed import or a moved type
that `cargo test -p render --lib` never sees: `receiver_shadow_demand_gpu` (12),
`geometry_categories` (6), `shader_reload_probe` (4), `tracks_gpu` (4),
`bake_woodland_tree` (3), `instance_broadphase` (1), and `sideways-web`'s test
build (7), which includes Sideways' app sources by path.

## Lookups

Parts of the transcripts of 14 sessions of 22 to 24 December (the last few
hundred events of each, not whole sessions), five session summaries and the
project notes.

- The traps sessions wrote down for themselves were in private notes, not in
  the repository. They are now rows in [known traps](../known-traps.md).
- Several sessions noted separately how to get a picture without a GPU. The
  `bench` script step, needed for a sharp one, was only in a source comment.
- `types.d.luau` (39 KB) holds the whole Luau API; sessions read parts of
  `warp-cli.md` (79 KB) and `api.rs` instead.
- Seven guides were missing from the guide index, six log links led nowhere,
  and there was no `CLAUDE.md`: this session started without AGENTS.md in its
  context.
