# Spellstorm combat, magic and boss courts on Mancave

14 December 2026. Starting game tree `731bda15`, measurement tools
`4ee65471`, visual pass `8106e7ed`. Rebasing onto `b55618cf` changed
only SpaceRacer. Both Spellstorm builds used the same Rust release profile.
The measurements and comparisons are in
`C:\dev\perf\2026-12-14-spellstorm` on Mancave. Open `index.html`
for the clips, stills, attack sheets and measurements. See the
[reproduction guide](../../../games/spellstorm/docs/visuals.md).

## Paired footage

Recorded the original gameplay before editing the presentation. Used
the same seeds and bot counts, disabled HUD and cosmetic camera shake
for capture and checked the recorded camera and tick arrays byte for
byte. Twenty pairs cover 1,830 frames each side at 1280 × 720, 30 Hz.
The four isolated impacts use a scripted nova. Boss shots use seed 3
and explicitly place the matching monster inside each final clearing.
In the original approach shot the bots could turn before the boss.

Checked all 29 enemy kits at 62% wind-up and contact, plus the wizard
in motion. An early pass let the knee clip through the hem and the
Crystal Mother's legs separate from the shell. Lifting the robe about
the belt and moving the leg roots with the shell fixed those shots.
Dense overhead smoke hid the melee. Switched lightning to a broken bank
of translucent wisps and removed the warm smoke flash on ice and void.
Natural arenas needed their final clearing packed separately because
they have no authored plaza. Confirmed the salt, mineral and scorch
patterns in new shots of all three.

## Measured scenes

Windows, Ryzen 9 5900X, RTX 5070 Ti, driver 621.47, Vulkan. Four bots,
one native 1920 × 1080 camera, HUD enabled, no reconstruction or display
sync. Low uses forward rendering and lite shading. Ultra uses the full
desktop path. Each repetition ran the same 180 warmup and 600 measured
simulation ticks at one 60 Hz step per frame. Throughput includes final
queue drain. GPU time is the mean covered render interval measured in a
separate replay with timestamps and a wait per frame. Startup, capture
and readback are outside the timed loop.

The chapel uses seed 11. The approach to the pit uses seed 3, after
one tick and `skip_to(-1.)`. It does not measure a full boss encounter.
The corresponding final simulation digests are `47fd7cf4d41c1d9c` and
`133d8fc15c19dffa` across both versions, graphics tiers and timing paths.
All 24 profiles had 600 GPU samples with no drops or errors.

Medians of three runs, baseline → visual pass. 1% low estimates the
inverse mean of the six slowest submission intervals in each run.

| Scene | Tier | Mean frame (ms) | GPU (ms) | 1% low (fps) |
| --- | --- | ---: | ---: | ---: |
| Chapel | Low | 3.947 → 3.061 | 0.875 → 0.844 | 119.9 → 147.4 |
| Pit approach | Low | 2.699 → 2.395 | 0.735 → 0.752 | 159.4 → 179.9 |
| Chapel | Ultra | 9.888 → 9.826 | 5.887 → 5.950 | 47.6 → 70.2 |
| Pit approach | Ultra | 7.558 → 7.393 | 5.487 → 5.555 | 75.3 → 72.0 |

Ultra GPU time increased 1.1% and 1.2% respectively. The chapel's
wall time remains above the 8.33 ms frame budget. On the pit approach
the Ultra 1% estimate declined by 4.4% despite a lower mean frame time.
The slowest measured submission interval after the changes was 26.52 ms.

Low added 600 mesh triangles in the chapel and 480 on the pit approach
at the renderer's 0 m LOD cut (418,581 and 374,644 total). Roadside
pieces share a mesh and use existing stone. Cloth uses six linked
sections and distance culling. Low drops cloth shadows, reduces ambient
cells and particle counts, and uses fewer lights and shorter arcs.
There is no integrated GPU in this machine, so these results cannot
establish an integrated GPU frame rate.

Wall time and the 1% estimate varied more than GPU time on this shared
machine. The baseline chapel Ultra 1% estimate ranged from 20.7 to
74.0 fps. The new chapel Low wall times ranged from 1.77 to 3.42 ms.
Do not attribute the full wall-time changes to the art. The first
Ultra scene build took 39.8 s before and 38.0 s after, outside these
steady-state measurements. Raw submission intervals, profiles and
camera tracks are in the local `before` and `after` folders.

## Validation

- `cargo test --locked --release -p spellstorm` passed 41 simulation tests.
- `cargo test --locked --release -p spellstorm-app --lib --test audio_mix`
  passed 25 library and 4 audio tests. The attack checks covered all
  29 kinds at 60 and 120 Hz.
- Ran headless on Mancave. No browser, integrated GPU or display timing
  was tested.
