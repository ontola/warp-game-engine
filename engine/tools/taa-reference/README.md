# Temporal reconstruction against a reference

Measures how close a temporal reconstruction (TAAU, native TAA, or a changed
shader) gets to ground truth, and how much it shimmers over time. Started in
the neural TAA experiment, `engine/docs/log/2026-12-24-neural-taa.md`.
Needs `jax[cpu] numpy pillow` (CPU is enough) and ffmpeg for `clips.py`.

1. Capture on a GPU machine with `capture.ps1` (repository root, release
   build of terrain_fly). Per clip it writes three folders:
   `in` (temporal-quality inputs and output per tick), `taa` (native TAA)
   and `ref` (mean of 64 renders on an 8x8 jitter grid with TAA off, same
   tick, forest cut frozen).
2. Measure:

```sh
python validate.py CLIP/in              # JAX TAAU port vs the engine's output
python evaluate.py CLIP --tuned --out OUT   # metrics + per-frame strips
python evaluate.py CLIP --run mine=OTHER/in  # add another engine run
python clips.py OUT X,Y,W,H NAME        # side-by-side video of a crop
```

Metrics, in display space, from frame 8 on: PSNR against the reference,
flicker (change over time the reference does not have, x1000) and the same
flicker over the 20% of pixels with most reference detail. Lower flicker is
calmer; native TAA on the hill clip scores 39.0 dB / 2.16 / 6.92.
