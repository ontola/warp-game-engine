"""Train the tiny temporal filter on captured clips (truncated BPTT)."""
import sys, time, pickle, argparse
import numpy as np, jax, jax.numpy as jnp, optax
from common import load_inputs, load_reference, compress, bilinear
import model

ap = argparse.ArgumentParser()
ap.add_argument('--clip', action='append', required=True, help='INPUT_DIR:REF_DIR')
ap.add_argument('--steps', type=int, default=300)
ap.add_argument('--chunk', type=int, default=4)
ap.add_argument('--lam', type=float, default=1.0)
ap.add_argument('--lr', type=float, default=3e-3)
ap.add_argument('--hidden', type=int, default=model.HIDDEN)
ap.add_argument('--out', default='weights.pkl')
ap.add_argument('--kpn', action='store_true')
ap.add_argument('--v3', action='store_true')
ap.add_argument('--k1', type=int, default=3)
a = ap.parse_args()

clips = []
for c in a.clip:
    i, r = c.split(':')
    fr = load_inputs(i); ref = load_reference(r, fr[0]['resolved'].shape[:2])
    n = min(len(fr), len(ref))
    keep = ('color', 'depth', 'motion', 'bias')
    fr = [{k: (v[..., :3] if k == 'color' else v) for k, v in f.items() if k in keep or k in ('jitter', 'exposure')} for f in fr[:n]]
    refc = [np.asarray(compress(jnp.asarray(x), f['exposure'])) for x, f in zip(ref[:n], fr)]
    clips.append((fr, refc))
    print('clip', i, n, 'frames')
out_hw = clips[0][1][0].shape[:2]

def chunk_loss(p, frames, refs, hist, prev_res, prev_ref):
    loss = 0.0
    for fr, R in zip(frames, refs):
        hist, res, prev_uv = model.step(p, fr, hist, out_hw)
        l1 = jnp.mean(jnp.abs(res - R))
        if prev_res is not None:
            d_out = res - bilinear(prev_res, prev_uv)
            d_ref = R - bilinear(prev_ref, prev_uv)
            l1 = l1 + a.lam * jnp.mean(jnp.abs(d_out - d_ref))
        loss = loss + l1
        prev_res, prev_ref = res, R
    return loss / len(frames), (jax.lax.stop_gradient(hist), jax.lax.stop_gradient(prev_res))

grad_first = jax.jit(jax.value_and_grad(lambda p, f, r: chunk_loss(p, f, r, None, None, None), has_aux=True))
grad_next = jax.jit(jax.value_and_grad(chunk_loss, has_aux=True))

p = model.init(jax.random.PRNGKey(0), a.hidden, a.kpn, a.v3, a.k1)
print('params', model.nparams(p))
opt = optax.adam(optax.cosine_decay_schedule(a.lr, a.steps, 0.05))
st = opt.init(p)
step = 0; t0 = time.time()
while step < a.steps:
    for fr, refc in clips:
        hist = prev_res = None
        for s0 in range(0, len(fr) - a.chunk + 1, a.chunk):
            f = fr[s0:s0 + a.chunk]; r = refc[s0:s0 + a.chunk]
            if hist is None:
                (l, (hist, prev_res)), g = grad_first(p, f, r)
            else:
                (l, (hist, prev_res)), g = grad_next(p, f, r, hist, prev_res, refc[s0 - 1])
            up, st = opt.update(g, st, p); p = optax.apply_updates(p, up)
            step += 1
            if step % 10 == 0:
                print('step %d loss %.5f  %.1fs' % (step, float(l), time.time() - t0), flush=True)
            if step >= a.steps: break
        if step >= a.steps: break
    pickle.dump(jax.tree.map(np.asarray, p), open(a.out, 'wb'))
pickle.dump(jax.tree.map(np.asarray, p), open(a.out, 'wb'))
print('saved', a.out)
