# Neural TAA experiment

Training and evaluation for the experiment in
`engine/docs/log/2026-12-24-neural-taa.md`. Needs `jax[cpu] optax numpy pillow`.

```sh
python validate.py CLIP/in                      # JAX port vs engine output
python train.py --clip A/in:A/ref --clip B/in:B/ref --kpn --lam 3 --out w.pkl
python evaluate.py CLIP --weights w.pkl --tuned --out OUT   # metrics + strips
python clips.py OUT X,Y,W,H NAME                # 2x2 comparison video
```

Clips come from `engine/tools/neural-taa-capture.ps1` (folders in, taa, ref).
`weights-kpn3.pkl` is the best model so far.
