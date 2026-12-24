# Neural TAA against tree shimmer, 24 December

Question (Joep): can a small learned temporal filter keep trees steadier than
the current TAA and the portable temporal upscaler? Experiment, ready to be
thrown away. Branch `claude/project-thread-puf4f9`, PR 163.

## Setup

- Capture: `terrain_fly --neural-capture` (engine hooks in
  `render/src/temporal_capture.rs`, `Renderer::set_debug_jitter`). Per tick the
  temporal-quality inputs (colour at 2/3 scale, motion depth, vectors, bias),
  native TAA output, and a reference: the mean of 64 renders on an 8x8 jitter
  grid with TAA off, same tick, forest cut frozen after 30 warm-up frames.
  Script `engine/tools/neural-taa-capture.ps1`, run on Mancave (RTX 5070 Ti,
  commit 6f3551a): 4 clips of 40 frames at 640x360 output, 386 s in all.
  Alpine world, seed 1. Clips: `forest_pan`, `near_pan` (training),
  `forest_walk` (2 m/s into the forest edge), `hill_pan` (40 m up over forest)
  (held out, never trained on).
- `engine/tools/neural-taa/common.py` ports `temporal_upscale.wgsl` to JAX.
  Fed the engine's previous output it reproduces the engine's next output to
  f16 rounding (mean display difference 0.00004, 0.0009% of pixels over
  1/255).
- Metrics, display space (tonemap and gamma), frames 8 to 39:
  PSNR against the reference, and flicker = mean |(x_t - warp x_t-1) -
  (ref_t - warp ref_t-1)| x 1000 (change over time that the reference does not
  have), also over the 20% of pixels with most reference detail.
- Model (`model.py`): the shader's gather, reprojection and clip box are kept;
  a 3-layer network (25 inputs, 12 channels, 3x3 then dilated 3x3 then 1x1,
  4.2k weights) sets per pixel the weights of clipped history, unclipped
  history and fresh samples, a 3x3 filter over the result, and one feedback
  channel kept in history. It only reweights real samples. Trained 400 steps
  of truncated backprop (4 frames) on CPU, 6 minutes, loss L1 + 3 x flicker.

## Results (held-out clips)

| Clip | Method | PSNR dB | flicker | flicker, detail |
| --- | --- | --- | --- | --- |
| forest_walk | TAAU today | 34.73 | 2.06 | 7.47 |
| | TAAU, best hand setting (clip gamma 2) | 34.74 | 2.05 | 7.40 |
| | learned (kpn3) | 34.94 | 1.95 | 7.00 |
| | native TAA, full res | 36.42 | 1.92 | 6.92 |
| hill_pan | TAAU today | 37.11 | 2.31 | 7.53 |
| | TAAU, any hand setting tried | 37.11 | 2.31 | 7.53 |
| | learned (kpn3) | 38.27 | 1.98 | 6.26 |
| | native TAA, full res | 39.00 | 2.16 | 6.92 |

Hand settings tried: clip gamma 1, 1.5, 2 and history cap 25, 50. They do not
move the numbers, so the learned gain is not a tuning gap.
Other variants: blend weights only (v1) 1.96/7.05 and 2.09/6.66; with the
3x3 filter at flicker weight 1, sharper (38.48 dB on hill) but no calmer;
a learned fresh-sample weight and a 3x history cap (v3) no better than kpn3.

All temporal methods stay far blurrier than the reference (35 to 39 dB):
most of the remaining error is resolution and alpha coverage, not flicker.

Not measured yet: GPU cost of the network (no WGSL port yet), larger
resolutions, LOD swaps (the cut was frozen), more scenes.

## Smaller networks

Same training (400 steps, flicker weight 3, 3x3 filter output), held out:

| Network | forest_walk dB / flicker / detail | hill_pan dB / flicker / detail |
| --- | --- | --- |
| 12 channels (kpn3) | 34.94 / 1.95 / 7.00 | 38.27 / 1.98 / 6.26 |
| 8 channels | 35.08 / 1.97 / 7.06 | 38.21 / 1.99 / 6.29 |
| 4 channels | 35.24 / 2.01 / 7.16 | 38.31 / 1.99 / 6.30 |
| 4 channels, per-pixel first layer | 35.17 / 2.00 / 7.16 | 38.11 / 2.03 / 6.45 |

The gain does not need width: it comes from simple per-pixel decisions.

## GPU cost

`neural_taa_probe --bench` on Mancave (RTX 5070 Ti, commit f805454), render
scale 2/3, median of 240 frames, synthetic inputs. WGSL output matches the
JAX model to 0.001 in display space (lavapipe, hill_pan).

| Network, output | features+conv1 | conv2 | blend | kernel | total | today's TAAU |
| --- | --- | --- | --- | --- | --- | --- |
| 12 ch, 1440p | 2.70 | 10.77 | 0.31 | 0.17 | 13.96 ms | 0.14 ms |
| 8 ch, 1440p | 2.24 | 0.48 | 0.25 | 0.15 | 3.11 ms | 0.14 ms |
| 4 ch, 1080p | 1.00 | 0.12 | 0.12 | 0.08 | 1.32 ms | 0.08 ms |
| 4 ch, 1440p | 1.80 | 0.21 | 0.22 | 0.16 | 2.38 ms | 0.14 ms |
| 4 ch, 4K | 4.09 | 0.48 | 0.51 | 0.36 | 5.43 ms | 0.34 ms |

12 channels' conv2 (10.8 ms) is register spilling of the 3-vec4 arrays.
Most of the 4-channel cost is the first pass: features for an 8x8 tile plus
halo in workgroup memory (1.56x the pixels) and the 3x3 convolution over 25
inputs. A per-pixel first layer needs no tile; estimated 0.5 to 0.7 ms at
1440p (not built).

## Verdict

A real but small gain (5 to 14% less flicker than today's upscaler on
unseen clips, never worse, slightly sharper) for 16 times its cost as
built, perhaps 4 times with a per-pixel first layer. On the phone that is
several milliseconds. Not worth shipping in this form. What stays useful is
the measurement: 64-sample references and the flicker metric show any TAA
change against ground truth, and they show that most of the remaining error
of every temporal method here is blur and alpha coverage, not flicker.

## Outcome

Joep chose to keep the measurement and drop the network. PR 163 merged only
the capture (`terrain_fly --temporal-capture`, renamed from
`--neural-capture`) and `engine/tools/taa-reference` (JAX TAAU port,
metrics, clips). The network, its WGSL port, `neural_taa_probe`, training
code and weights were removed before merge; they are in this branch's
history at commit 7797759 (`engine/tools/neural-taa`,
`render/src/neural_taa.rs`, `shaders/neural_taa.wgsl`).
