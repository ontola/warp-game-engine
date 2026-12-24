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
