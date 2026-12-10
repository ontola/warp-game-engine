# The split shade without local lights: what games share, 10 December

Step 3 of the [shared shade plan](../shared-shade-plan.md), continued:
with the full shade split (`KERN_SPLIT_FULL_SHADE=2`, `?split_shade=2` in
a browser), frames without spot or local lights still ran a second unsplit
shade ("shade without local lights", per game), and every renderer made
the unsplit `shade` with it. `KERN_SPLIT_UNLIT` (default on in a browser,
off natively) runs the split on those frames too, with terms and light
kernels made without the local light constants, and makes the unsplit
`shade` only on demand ([shade-split-plan.md](../shade-split-plan.md),
status 10 December).

Base f63d0660, after 9f8e84cf and later commits on
`shared-shade/lazy-shade` (renderer code unchanged since 9f8e84cf). Linux
container, lavapipe (`VK_ICD_FILENAMES=.../lvp_icd.json`), 4 cores shared
with other builds: the ms columns are CPU compile time of the create calls
under load, so only their size matters; the sharing counts are exact.

## What is made when

| Pipeline | Switch off (as before) | Switch on, split running |
| --- | --- | --- |
| `shade surface`, `shade terms`, `shade` (split, lit) | with the renderer | with the renderer |
| unsplit `shade` | with the renderer | on first use only; no frame path asks |
| frames without local lights | unsplit `shade` without them, on a thread at the first such frame (browser: `warm_later_pipelines`, else in place) | `shade terms` and `shade` without them, same moment and place; frames keep the lit split until they are in |
| `Lighting::debug` | its own diagnostic pipeline on demand | the same |
| reflection probe capture | unsplit `shade` | the split, face-sized surface target |
| `reload_shaders` | unsplit `shade` (split kept, stale) | split kernels; `shade` only if made; the rest on next use |

Where the split does not run (cars, terrain, grass, tracks, meadow, sky
tiles, compact shade) the switch changes nothing.

## Sharing, profile "browser with the split on"

`python3 engine/tools/shader-share-report.py --profile browser-split
--frames 80 --target BIN --out DIR` (browser limits, split 2, feature
profiles, `KERN_SPLIT_UNLIT=1`; 80 frames drawn before the capture so the
kernels made on a thread are in the log), before with the base binaries
(no such switch), then `--compare`. Games in shelf order, each counted
against the room and the games before it. Cells: before > after.

| Game | Shared with room | Own after earlier | Its ms | Own shade-module kernels after earlier | Their ms |
| --- | --- | --- | --- | --- | --- |
| room | 48 of 48 > 47 of 47 | 0 > 0 | 0 > 0 | none > none | 0 > 0 |
| hello-warp | 43 of 45 > 42 of 45 | 2 > 3 | 37091 > 19639 | shade/unlit > shade_full_terms/unlit, shade_full_light_terms/unlit | 37040 > 19611 |
| neon-siege | 41 of 45 > 41 of 45 | 3 > 1 | 32911 > 921 | shade, shade/unlit, shade_full_surface > shade_full_surface | 32911 > 921 |
| neon-trails | 43 of 44 > 42 of 43 | 0 > 0 | 0 > 0 | none > none | 0 > 0 |
| stack-together | 43 of 44 > 42 of 43 | 0 > 0 | 0 > 0 | none > none | 0 > 0 |
| downhill-rush | 41 of 45 > 41 of 45 | 3 > 1 | 32718 > 1536 | shade, shade/unlit, shade_full_surface > shade_full_surface | 32718 > 1536 |
| dead-miles | 41 of 47 > 41 of 46 | 5 > 4 | 9891 > 2864 | shade, shade_full_surface > shade_full_surface | 9849 > 2825 |
| warp-theft-auto | 38 of 77 > 38 of 77 | 36 > 34 | 67646 > 14799 | fog_inject, rsm_*, shade, shade/unlit, shade_full_* > fog_inject, rsm_*, shade_full_* | 62008 > 8355 |
| relay-keepers | 43 of 45 > 42 of 45 | 0 > 0 | 0 > 0 | none > none | 0 > 0 |

(`/unlit`: made without local lights. All create ms of the room 17836 >
7990: it no longer makes the unsplit `shade`.)

- A Luau game with its own surface and no lights (Neon Siege, Downhill
  Rush) owns `shade_full_surface` and nothing else from the shade module:
  0.9 and 1.5 s here instead of 33 s.
- A game without its own surface (Neon Trails, Stack Together, Relay
  Keepers) owns nothing from it after the room or an earlier game.
- The first game without lights (hello-warp here) still compiles the two
  kernels without local lights (game-free text, the same key in every
  `base`-profile game): the room has lights and never makes them. Having
  the room warm them would make that 0 too (open).
- Dead Miles and Warp Theft Auto have lights: they lose the unsplit
  `shade` and its twin; WTA keeps its own lit split kernels (clustered
  lights and its profile) and the RSM and fog pipelines.

## Pictures

`warp script games/NAME script.json --out DIR`, 640x360, captures at ticks
60 and 120, plus `game-room shot --out X.png --size 640x360`; games
hello-warp, neon-siege, dead-miles, downhill-rush and two copies of
hello-warp whose light comes on at tick 90 or goes off then. Against the
base binaries: native default (switch off), the switch on with split 2
and with split 1, split 0, compact shade: max difference 0 everywhere.

In that script the kernels without local lights are never in yet (they
compile on a thread after the first frame, and the script draws two). So
also, with 100 frames drawn at tick 60 before the capture (the kernels
without local lights in for most of them), hello-warp, neon-siege,
downhill-rush:

| Compared | Max difference |
| --- | --- |
| switch on, split 2: kernels without local lights against the lit split (`KERN_SHADE_UNLIT=0`) | 0 |
| the same, split 1 | 0 |
| base: unsplit without local lights against unsplit lit (split 0) | 0 |
| switch on (split without local lights) against base (unsplit without them) | 1 (10184 px hello-warp), the split against one kernel |
| base lit split against base unsplit without local lights | 1 (the same pixels) |
| switch off against base, repeated | 1 (237 px): which frame the thread's kernels arrive in |

With 30 and 10 frames drawn before each capture the timing decides which
frames run which kernel; with the switch on the light-at-tick-90 game
equals its lit-split reference (max 0, repeated), while the switch-off
runs differ from each other by up to 21/255 in 114 pixels there (the
unsplit kernels without lights arriving mid-run, then the light).

## Tests

- `shaders::game_free::split_kernels_read_no_light_feature_beyond_the_table`:
  the surface kernel reads neither light constant, in every game's text.
- `frame::split_unlit_tests` (exclusive, `--ignored --test-threads=1`):
  the kernels without local lights have the same constants in two
  different plain scenes (split 2 and 1); the unsplit `shade` is not made
  with the renderer, by frames without lights or by a probe capture; the
  frame without lights equals the lit kernels'; the switch off makes
  everything as before; `reload_shaders` remakes the split (an edited
  `surface_fog.wgsl` reaches the frame, which then equals a fresh
  renderer's).
