"""Compare reconstructions of one clip against its reference.
Methods: engine TAAU port (temporal-quality, 2/3 scale), the learned filter
(same inputs), native TAA (full-res render, if captured) and the reference.
Metrics in display space (tonemap + gamma), frames >= --skip only:
  psnr     error vs reference
  flicker  mean |(x_t - warp x_t-1) - (ref_t - warp ref_t-1)| x 1000: change
           over time that the reference does not have (shimmer, crawling)
  flicker_detail: the same over the 20% of pixels with most reference detail
"""
import sys, os, json, argparse, pickle
import numpy as np, jax, jax.numpy as jnp
from PIL import Image
from common import *
import model

ap = argparse.ArgumentParser()
ap.add_argument('clip'); ap.add_argument('--weights', action='append', default=[])
ap.add_argument('--skip', type=int, default=8); ap.add_argument('--out')
ap.add_argument('--tuned', action='store_true')
ap.add_argument('--crop', default=None, help='x,y,w,h in output pixels for the strips')
a = ap.parse_args()
fr = load_inputs(os.path.join(a.clip, 'in'))
ref = load_reference(os.path.join(a.clip, 'ref'), fr[0]['resolved'].shape[:2])
n = min(len(fr), len(ref)); hw = ref[0].shape[:2]
taa = None
if os.path.exists(os.path.join(a.clip, 'taa', 'meta.json')):
    taa = [f['resolved'] for f in load_inputs(os.path.join(a.clip, 'taa'))][:n]
e = fr[0]['exposure']

methods = {}
h = None; outs = []
for t in range(n):
    h = taau_step(fr[t], h, hw); outs.append(np.asarray(h[..., :3]))
methods['taau'] = outs
import common
if a.tuned:
    for name, g, mw in (('taau_g2', 2.0, 25.0), ('taau_w50', 1.5, 50.0), ('taau_g2_w50', 2.0, 50.0), ('taau_g1', 1.0, 25.0)):
        common.CLIP_GAMMA, common.MAXW = g, mw
        h = None; outs = []
        for t in range(n):
            h = common.taau_step(fr[t], h, hw); outs.append(np.asarray(h[..., :3]))
        methods[name] = outs
    common.CLIP_GAMMA, common.MAXW = 1.5, 25.0
for wp in a.weights:
    p = jax.tree.map(jnp.asarray, pickle.load(open(wp, 'rb')))
    stepf = jax.jit(lambda p, f, h: model.step(p, f, h, hw)[0])
    h = None; outs = []
    for t in range(n):
        f = {k: v for k, v in fr[t].items() if k != 'resolved'}
        h = stepf(p, f, h) if h is not None else model.step(p, f, None, hw)[0]
        outs.append(np.asarray(h[..., :3]))
    methods[os.path.basename(wp).replace('.pkl', '')] = outs
if taa is not None: methods['native_taa'] = [x[..., :3] for x in taa]
methods['reference'] = ref[:n]

D = {k: [display(x, e) for x in v] for k, v in methods.items()}
uvs = [np.asarray(features(fr[t], jnp.zeros(hw + (4,)), hw)['prev_uv']) for t in range(n)]
R = D['reference']
detail = []
for t in range(n):
    g = np.abs(np.diff(R[t].mean(-1), axis=0, prepend=0)) + np.abs(np.diff(R[t].mean(-1), axis=1, prepend=0))
    detail.append(g >= np.quantile(g, 0.8))
res = {}
for k, v in D.items():
    ps, fl, fd = [], [], []
    for t in range(max(a.skip, 1), n):
        ps.append(psnr(v[t], R[t]))
        dx = v[t] - np.asarray(warp_prev(v[t - 1], uvs[t])); dr = R[t] - np.asarray(warp_prev(R[t - 1], uvs[t]))
        err = np.abs(dx - dr).mean(-1)
        fl.append(err.mean() * 1000); fd.append(err[detail[t]].mean() * 1000)
    res[k] = dict(psnr=float(np.mean(ps)), flicker=float(np.mean(fl)), flicker_detail=float(np.mean(fd)))
    print('%-14s psnr %6.2f dB   flicker %6.2f   flicker(detail) %6.2f' % (k, res[k]['psnr'], res[k]['flicker'], res[k]['flicker_detail']))
if a.out:
    os.makedirs(a.out, exist_ok=True)
    json.dump(res, open(os.path.join(a.out, 'metrics.json'), 'w'), indent=1)
    names = list(D.keys())
    x0, y0, cw, ch = map(int, a.crop.split(',')) if a.crop else (0, 0, hw[1], hw[0])
    for t in range(n):
        strip = np.concatenate([D[k][t][y0:y0 + ch, x0:x0 + cw] for k in names], 1)
        Image.fromarray((strip * 255 + 0.5).astype(np.uint8)).save(os.path.join(a.out, 'strip_%03d.png' % t))
    json.dump(names, open(os.path.join(a.out, 'order.json'), 'w'))
