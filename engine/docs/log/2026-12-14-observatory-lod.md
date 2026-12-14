# SpaceRacer Ocean observatory LOD

14 December 2026, Mancave, Windows, Rust 1.96.1. Station introduced in
`b55618cf`. Measured at `eb90310b` with unchanged station geometry, cluster
builder and vendored meshoptimizer. See the [prop workflow](../prop-iteration.md).

## Visual decision

In Ocean, normal difficulty, seed 31, the old polygonal rims cut through
the curved windows. A screenshot paintover suggested a continuous shell,
a single orange stripe and a warm observation deck. A shared lathed mesh
replaced the overlapping parts. The first render lost the consoles against
the blue background. Reusing the Forest honey finish and bringing the
light strip into view improved readability. The deck simulates depth with
recessed geometry. The concept's transparent glazing was not implemented.

Replay a representative view from the repo root. Save this as
`build/ocean-review.json` and run the command below.

```json
{"size":[960,540],"steps":[{"cmd":"blur off","ticks":365},
{"cmd":"camera 1033.8585 77.2932 175.4475 929.6289 60.0195 122.7880 55","ticks":3,"capture":"cut.png"},
{"ticks":4,"capture":"station.png"}]}
```

```sh
cargo run --locked -p spaceracer-app --bin spaceracer -- --demo --seed 31 --difficulty normal --biome ocean --script build/ocean-review.json --out build/ocean-review
cargo test --locked -p spaceracer-app --lib stage -- --test-threads=1
```

## Geometry measurement

An isolated CPU probe ran the station's geometry construction, primitive
helpers and Warp's vendored cluster builder. It replaced scene material
allocation with seven distinct IDs and omitted image generation. The default
Geometry policy was used. To reproduce inside the game, apply the diagnostic
in the guide to the output of `observatory::build_parts` before `upload_parts`.

One station body produced **4,032 leaf triangles, 313 root triangles,
five hierarchy levels and 140 stored clusters**. The coarsest cut removes
92.2% of the triangles. The support, footing, dish, aerial and beacons are
separate geometry outside this count.

| Part | Leaf triangles | Root triangles |
| --- | ---: | ---: |
| Enamel | 576 | 34 |
| Orange band | 192 | 24 |
| Frame | 1,392 | 86 |
| Panes | 192 | 48 |
| Cyan lights | 288 | 36 |
| Cabin | 624 | 38 |
| Steel | 768 | 47 |

For a rough size sweep, assume uniform depth, a 62 m diameter and a
one-pixel threshold. Sum `tri_count` where `own_error <= 62 / pixels`
and `62 / pixels < parent_error`. These are CPU estimates before visibility
culling. The GPU uses projected group bounds and view-dependent thresholds.

| Approximate width in pixels | 600 | 300 | 150 | 75 | 40 | 20 | 10 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Triangles | 4,032 | 3,576 | 2,675 | 1,537 | 1,015 | 495 | 313 |

The middle distances warrant attention if many copies are visible. A
candidate proxy could merge the lit consoles into a band and simplify the
frame. No proxy was added. This measurement excludes shading, shadow views,
CPU submission and frame time. It cannot establish a frame-rate gain.
