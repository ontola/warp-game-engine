# Splitting the full shade pass

Status: built in steps since 27 November 2026; the dated status sections below
say what is on by default and what is left, the newest last.

## Why

Growing Guns at 2560x1440 on an M5 Pro (FULL, sky occlusion off): shade
10.9 ms of a 17.3 ms GPU frame. On 3 November it was 5.3 ms. An xctrace of
the bench shows the `shade` compute pipeline spilling 3168 bytes of
registers per thread. The spill grows over the whole kernel, not in one
feature (KERN_SHADE_PROBE stages on the full pass, M5 Pro):

| Stage | Shade ms | Spill |
| --- | --- | --- |
| 2 triangle and normal | 0.52 | 0 |
| 3 material | 1.07 | 1184 B |
| 4 sun shadow | 2.25 | 1776 B |
| 7 + SSAO, contact rays | 3.86 | 1856 B |
| 9 + ambient, irradiance | 6.49 | 2800 B |
| 10 + reflections, sun GGX | 6.77 | 2880 B |
| whole pass | 10.87 | 3168 B |

Compiling out one feature path (KERN_SHADE_FEATURES=-skin_hair,
-procedural, -foliage) saves at most 1.4 ms and 224 B. Removing SSAO,
contact rays and the irradiance volume (probe 11) saves 1.9 ms and 96 B.
The compact pass (KERN_COMPACT_SHADE=1) costs 5.9 ms but loses procedural
stone, wall decals and metal gloss.

## Plan

Two kernels from the same source, chosen by an override constant, the way
`shade_compact_surface` and `shade_compact_light` split the compact pass:

1. `shade` with SHADE_SPLIT=1 (surface): stages 1 to 3 (visibility,
   triangle, material, skin and hair shares) and nothing after. It writes
   two Rgba32Uint targets:
   - base rgb (f16 x3), metal, rough, ao, gloss (f16)
   - n and surface_n and geo_n (octahedral 16-bit each), tex_alpha, uv
   - surface emission (rgb9e5), flags: needles, face
2. `shade` with SHADE_SPLIT=2 (light): reads those instead of running
   stages 2 and 3, rebuilds p, dir and dist from depth, and runs the light
   stage and everything after it. Instance and material come from the
   visibility buffer, as now.

Scenes with car paint (coat, coat_n, glint, car_debug), terrain, grass or
voxel surfaces keep the single pass at first: their extra surface values
would not fit, and Growing Guns, the lobby and Spellstorm have none.

Switch: KERN_SPLIT_FULL_SHADE=1 while measuring; on by default only after
a Mac A/B shows it faster and the images match (`shot` frames compared).

## Status 27 November 2026

`KERN_SPLIT_FULL_SHADE=1` runs the full pass as `shade surface`
(material, `SHADE_SPLIT=1`) and `shade` (light, `SHADE_SPLIT=2`). The
surface result goes in `split_target` (rgba32uint: base, alpha, octahedral
normal, roughness/metal/ao/gloss) and the emission in a storage buffer
(binding 37/38), because a fifth storage texture breaks WebGPU's limit of
4 per stage. Headless llvmpipe at 640x360: max difference 1/255 against
the single kernel. Off by default until the Mac A/B (shade ms, GPU ms,
spill bytes, screenshots) shows it is faster.

M5 Pro A/B at 1e8f068f (2560x1440, FULL, 300 frames): `=1` gives shade
9.14 + surface 1.09 ms against 9.98 ms in one pass; spill 1888 + 1296 B
against 3168 B. No win: both halves still spill. `KERN_SPLIT_FULL_SHADE=2`
moves the sun shadow and contact/SSAO out of the light half into
`shade terms` (SHADE_SPLIT 3, a vec2<u32> buffer at 39/40), to measure next.

M5 Pro A/B at 0ce3c3c4 (same setup): `=2` shade 5.89 + surface 1.09 +
terms 2.46 ms, GPU median/p95 18.10/24.75 against 20.18/32.41 for one
kernel; spill 1728 + 1296 + 208 B. Screenshot RMSE 0.039 %. `2` is now the
native default; the browser stays on one kernel until measured there.

## Status 9 December 2026

The kernels no longer share one body behind `SHADE_SPLIT`: `shade.wgsl`
has three stage functions, `full_pixel` (visibility, triangle, point),
`full_material` (everything up to what the surface kernel stores) and
`full_light` (everything after, including the terms kernel's early
return). `shade` runs all three, `shade_full_surface` the first two and
stores, the light and terms kernels load the stored surface
(`load_full_surface`) and run `full_light`. The stores and loads are the
ones before (`split_target`, bindings 37/38 and 39/40); the light and
terms kernels no longer run a trimmed material. Purpose: the light and
terms kernels cannot reach `game_surface`, so they are made from the
game-free module (`shared-shade-plan.md` step 3). Headless lavapipe
frames unchanged on every path (split 0, 1, 2 and compact). The function
boundaries can change register allocation: the M5 Pro A/B above (shade,
surface and terms ms, spill bytes) has to be repeated on this commit.

## Status 10 December 2026

`KERN_SPLIT_UNLIT` (frame.rs `UnlitShade::Split`): where the full split
runs, frames without spot or local lights run it too. Their terms and
light kernels (`shade_full_terms`, and `shade_full_light_terms` or
`shade_full_light` with `=1`) are made with `FEATURE_LOCAL_LIGHTS` and
`FEATURE_CLUSTERED_LIGHTS` off, from the game-free module where the game
qualifies, at the same moment the old "shade without local lights" was
made (natively on a thread at the first frame without lights, frames keep
the lit kernels until they are in; in a browser by
`warm_later_pipelines` for a game prepared ahead). `shade_full_surface`
reads neither constant and serves both (test
`split_kernels_read_no_light_feature_beyond_the_table`, over every game's
surface). The unsplit `shade` is then not made with the renderer: frames
never run it (`Lighting::debug` has its own diagnostic pipeline,
reflection probe captures run the split through a face-sized surface
target); `Renderer::shade_pipeline` makes it on first use. With the switch
off everything is made and run as before. Default on, natively since
22 December 2026 (below).
`reload_shaders` rebuilds the split kernels (either way).

Pictures, lavapipe, 640x360, hello-warp, neon-siege, dead-miles,
downhill-rush, a hello-warp that gains a light at tick 90 and one that
loses it, the Game Room: identical to the base commit (max difference 0)
on the native default, the switch on with split 2 and 1, split 0 and the
compact shade. Frames that run the kernels without local lights (after
100 frames drawn) are identical to the lit split's (max 0). They differ
from the unsplit kernel without local lights, which they replace, by at
most 1/255: the known split against one kernel difference (27 November).
Details: `log/2026-12-10-split-shade-sharing.md`.

Native default since 22 December 2026. Warp Theft Auto on an RTX 5070 Ti,
four views of 1920x1080, ms per view, the same idle scene in different runs
(the pipelines without local lights come in on a thread, so some runs never
got them):

| Kernels | surface | terms | light | sum |
| --- | --- | --- | --- | --- |
| Split, with the light loop | 0.23 to 0.27 | 0.43 to 0.44 | 0.65 to 0.82 | 1.32 to 1.52 |
| One kernel, without it | | | 1.63 to 1.82 | 1.63 to 1.82 |

So dropping the light loop cost about 1.2 ms a frame, because it also
dropped the split. The split without the light loop is not measured there
yet, and neither is an M5 Pro. To compare: `KERN_SPLIT_UNLIT=0` against the
default in a scene without lamps, twice in alternating order, without the
first 100 frames (`KERN_PIPELINE_LOG` shows when the pipelines are in).

## Status 22 December 2026: terrain and cars

`KERN_SPLIT_CLASSES` (on in a browser, off natively: no clear gain) splits
scenes with cars, terrain, grass, tracks, a meadow or voxel trees (those in
their own pass). Kernels: `shade_full_surface` (everything but terrain),
`shade_full_terrain_surface`, `shade_full_terms`, `shade_full_light_terms`.
There is no `SHADE_SPLIT` any more: each entry point calls only its own
stage. `full_light` gets the sun shadow and contact terms from outside
(`sun_shadows`, `contact_terms`), and `Lighting::debug` is a function of its
own (`shade_diagnostics`).

Expressions each kernel can reach (naga, what a browser has to compile):

| Kernel | Before | Now |
| --- | --- | --- |
| `shade` (one kernel) | | 34211 |
| surface | 21769 | 9025 |
| terrain surface | | 11274 |
| terms | | 8347 |
| light after terms | | 16916 |

No more memory: a car part has no albedo alpha and no emission of its own,
terrain no albedo alpha and no coat, so their extra values go in those words
(`store_full_surface`). A car part with the game's own surface would need
both; a scene with one keeps the one-kernel shade.

Pictures, lavapipe: neon-siege, dead-miles, hill-town, spellstorm and
growing-guns identical; painted-meadow, warp-theft-auto and spaceracer differ
as much as two runs of the same build.
Sideways (960x540, 16 frames) split against one kernel: mean difference
0.05 of 255, 120 of 518400 pixels more than 2 off, 12 more than 8 off (glints on
car edges), from the rounding of the stored surface.

The Swiss flight (terrain_fly, seed 115, 640x360): at most 2 of 255 off. Its
ground glowed like lava at first: terrain patches set instance bit 128
(PROCEDURAL), which is MOLTEN_DEBRIS on anything else, and the light kernel now
serves both. A pixel that reaches a shared kernel needs `terrain_pixel` where
a flag means something else on terrain.

Loading, RTX 5070 Ti, Chromium, cold, main 7d14dfa2 against b5402fcd (before
the merge with the tree crowns), 3 runs each, median [range] in seconds from
Play to ready:

| Game | Main | Split |
| --- | --- | --- |
| Sideways | 21.4 [21.0-32.4] | 9.9 [9.8-15.3] |
| Growing Guns | 27.5 [15.0-28.6] | 15.2 [14.0-23.9] |
| Spellstorm | 21.1 [15.8-26.9] | 15.9 [14.9-27.1] |
| Space Racer | 5.0 [3.7-5.6] | 3.8 [3.5-4.9] |
| Warp Theft Auto | 27.6 [24.0-36.5] | 27.0 [25.0-44.5] |
| Neon Siege | 1.2 [1.1-1.3] | 1.5 [1.3-1.8] |

Only Sideways is outside the noise. No GPU or console errors. The first run of
each game was slower on both. Longest kernel left: `shade_full_light_terms`.

Sideways' GPU time, native, 2560x1440, b5402fcd, 3 alternating runs of 300
frames each, median [range] in ms:

| | One kernel per class | Split |
| --- | --- | --- |
| Whole frame | 13.90 [13.73-13.94] | 13.63 [13.54-14.24] |
| Shade passes together | 3.50 | 3.28 |

The whole frame is the same within the spread, so the native default stays
off. The same frame looks the same: mean difference 0.03 of 255.

## Status 23 December 2026: a smaller light kernel

`shade_full_light_terms` was the longest kernel left (about 11 s in Chromium on
an RTX 5070 Ti). `engine/tools/kernel-compile-time.cjs` times a kernel in a
browser with parts of it emptied. What it found, and what changed:

- `fog_capture`, the fog march of a reflection probe's capture, was in the
  light kernel of every game though no normal frame runs it. It is a kernel of
  its own now (`shade_probe_fog`, over the lit face), made for the first
  capture with fog.
- `receiver_sky` was in the terms kernel too (for leaves). The terms kernel
  makes it for all pixels (`sky_seen`). No more memory: the terms' two words
  hold six shares of 10 or 11 bits, stored as square roots (`pack_shares`).

Compile time, Chromium with SwiftShader, each kernel alone:

| Kernel | Before | Now |
| --- | --- | --- |
| light after terms | 7.8 to 8.1 s | 4.1 to 4.3 s |
| terms | 2.5 to 3.0 s | 3.6 s |

Pictures, lavapipe: a foggy room with a mirror at most 1 of 255 off
(`probe_fog_is_a_pass_of_its_own`), the Swiss flight and terrain with a car at
most 2 of 255 off against one kernel.

RTX 5070 Ti, medians of 3 cold runs, before (8ffec6e9 with the WGSL fix of
PR 134) and after (8d94f6f6):

| Chromium | Before | After |
| --- | --- | --- |
| light kernel alone | 4.6 s | 2.8 s |
| terms kernel alone | 1.6 s | 1.8 s |
| Game Room, full lighting compiled | 10.8 s | 6.1 s |
| Neon Siege, full renderer compiled | 6.7 s | 3.0 s |
| Growing Guns, Play to ready | 14.9 s | 10.6 s |
| Sideways, Play to ready | 11.0 s | 10.3 s |

One "before" run of each overlapped a Rust build on the same machine; it is
the slowest of its three, so the median hides it.

Native Sideways at 2560x1440 with the split on: 9.97 ms GPU per frame before,
9.90 ms after (light 0.47 to 0.41 ms, terms 0.78 to 0.82 ms). The same frame
differs by at most 14 of 255, in 32 pixels by more than 8.

Left: `shade_full_terrain_surface` is the slowest kernel alone (4.2 s). In the
light kernel `apply_distance_fog` and the irradiance lookup cost about 0.7 s
each, reflections about 0.4 s. Growing Guns still pauses the room for about
3.7 s while it loads, before and after.
