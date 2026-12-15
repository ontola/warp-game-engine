# Warp Humans portrait and population study, 15 December 2026

Source is the commit containing this note, based on `6bea9702`.
Mancave, Windows, GeForce RTX 5070 Ti, Vulkan, optimized dev build.
The portrait example uses one 768 × 960 view and one 1600 × 900 lineup.
The Warp Theft Auto tour uses one 1280 × 720 view. Both run at 60 Hz
with native resolution, default TAA and 1× sampling. These are shape,
storage and presentation checks. No steady-frame timing was measured.

## Distribution

The `seeded_population_is_central_correlated_and_replayable` test used
16,384 consecutive seeds. The normalized jaw factor had mean −0.0036.
11,031 draws had absolute value below 0.35 and 203 exceeded 0.85.
The cosine similarity between the jaw and chin vectors was 0.545.
This tests the intended tendency for related landmarks to vary together.
The bounded discrete distribution is an artistic prior.

## Representation and movement

- A resolved `Anatomy` is 4 bytes in addition to the base identity.
  Random draws replay from the existing seed. The GPU crowd instance
  is still 64 bytes. These are descriptor sizes, excluding shared assets,
  fitted geometry, skin maps, animation palettes and the scene.
- With waves and the same base look, enabling the additional shape
  factors kept 15,570 fitted vertices, the same indices and 34 joints.
  The GPU waves used zero CPU-generated strands. A native high resolution
  face is regenerated from the compact recipe when needed.
- The portable profile test reduced a street body to 894 triangles under
  the existing 900 target and checked 49 cached poses for finite values.
  It compared the hand anchor with the fitted counterpart after applying
  the resident's scale.
- Four directed looks exercise different ages, statures and builds. The
  remaining eight portraits are consecutive draws from seed 977. The first
  frame series showed a light strip from a straight hair shell underneath
  the waves. The new style uses scalp pigmentation instead. The studio
  advances the cast 32 ticks before taking the first portrait to allow
  initial blinks to finish.

Reproduce with `cargo run --locked -p warp --example human_portraits -- build/portraits`.
To test the same first actor in motion, use the local profile substitution
described in the [Warp Theft Auto guide](../../../games/warp-theft-auto/README.md)
and pass the local game folder as the second argument to `wta_climb`.
The camera sequence covers the bench vault, ledge grab, release, pull-up,
driver's door and seat.
