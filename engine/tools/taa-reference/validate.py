import sys, numpy as np, jax.numpy as jnp
from common import *
fr = load_inputs(sys.argv[1])
for t in range(1, min(len(fr), 6)):
    prev = jnp.asarray(fr[t-1]['resolved']); out_hw = fr[t]['resolved'].shape[:2]
    mine = np.asarray(taau_step(fr[t], prev, out_hw))
    eng = fr[t]['resolved']
    d = np.abs(mine[..., :3] - eng[..., :3]); rel = d / (np.abs(eng[..., :3]) + 1e-3)
    e = fr[t]['exposure']
    dd = np.abs(display(mine, e) - display(eng, e))
    print(t, 'display max %.4f mean %.6f  >1/255: %.4f%%  count diff %.4f' % (dd.max(), dd.mean(), 100*(dd.max(-1) > 1/255).mean(), np.abs(mine[...,3]-eng[...,3]).mean()))
