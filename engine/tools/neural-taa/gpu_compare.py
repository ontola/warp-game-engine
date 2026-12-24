import sys, os, pickle, numpy as np, jax, jax.numpy as jnp
from common import *
import model
clip, gdir, wp = sys.argv[1:4]
fr = load_inputs(os.path.join(clip, 'in')); hw = fr[0]['resolved'].shape[:2]
ref = load_reference(os.path.join(clip, 'ref'), hw)
p = jax.tree.map(jnp.asarray, pickle.load(open(wp, 'rb')))
h = None; e = fr[0]['exposure']
gpu_d, jax_d = [], []
for t in range(len(fr)):
    f = {k: v for k, v in fr[t].items() if k != 'resolved'}
    h = model.step(p, f, h, hw)[0]
    g = np.fromfile(os.path.join(gdir, '%03d.bin' % t), np.float16).reshape(hw + (4,)).astype(np.float32)
    a, b = display(np.asarray(h[..., :3]), e), display(g[..., :3], e)
    gpu_d.append(b); jax_d.append(a)
    if t in (0, 1, 5, 20, 39):
        d = np.abs(a - b)
        print(t, 'gpu vs jax display: mean %.5f max %.4f  >2/255 %.3f%%' % (d.mean(), d.max(), 100 * (d.max(-1) > 2 / 255).mean()))
R = [display(x, e) for x in ref]
uvs = [np.asarray(features(fr[t], jnp.zeros(hw + (4,)), hw)['prev_uv']) for t in range(len(fr))]
for name, D in (('jax', jax_d), ('gpu', gpu_d)):
    ps, fl = [], []
    for t in range(8, len(fr)):
        ps.append(psnr(D[t], R[t]))
        dx = D[t] - np.asarray(warp_prev(D[t - 1], uvs[t])); dr = R[t] - np.asarray(warp_prev(R[t - 1], uvs[t]))
        fl.append(np.abs(dx - dr).mean() * 1000)
    print(name, 'psnr %.2f flicker %.2f' % (np.mean(ps), np.mean(fl)))
