"""Tiny learned temporal filter. It keeps the shader's structure (gather,
reprojection, clip box) and only learns, per output pixel, how much of the
clipped history, the unclipped history and the fresh samples to blend, plus
one feedback channel kept in the history's alpha. It reweights real samples,
it never paints colour of its own."""
import jax, jax.numpy as jnp
import numpy as np
from common import features, rgb, expand, MAXW, bilinear

HIDDEN = 12
NIN = 25


def init(key, hidden=HIDDEN, kpn=False, v3=False, k1=3):
    k = jax.random.split(key, 3)
    he = lambda k, shape, fan: jax.random.normal(k, shape) * np.sqrt(2.0 / fan)
    p = {
        'w1': he(k[0], (k1, k1, NIN, hidden), k1 * k1 * NIN), 'b1': jnp.zeros(hidden),
        'w2': he(k[1], (3, 3, hidden, hidden), 9 * hidden) * 0.5, 'b2': jnp.zeros(hidden),
        'w3': jax.random.normal(k[2], (hidden, (13 if kpn else 4) + (1 if v3 else 0))) * 0.01, 'b3': jnp.zeros((13 if kpn else 4) + (1 if v3 else 0)),
    }
    return p


def conv(x, w, b, dil=1):
    y = jax.lax.conv_general_dilated(x[None], w, (1, 1), 'SAME', rhs_dilation=(dil, dil),
                                     dimension_numbers=('NHWC', 'HWIO', 'NHWC'))[0]
    return y + b


def inputs(F, fb_prev):
    s = lambda x: x * 4.0  # compressed colours are in [0,1); spread them a bit
    hn = F['hn'][..., None] / MAXW
    valid = F['valid'][..., None].astype(jnp.float32)
    x = jnp.concatenate([
        s(F['current']), s(F['fine'] / jnp.maximum(F['fine_w'], 1e-3)), s(F['mean']), s(F['sigma']) * 4,
        s(F['hraw'] - F['mean']) * valid, s(F['clipped'] - F['mean']) * valid,
        hn * valid, F['fine_w'], jnp.log1p(F['pulled'])[..., None] * valid, jnp.log1p(F['vlen'])[..., None],
        valid, fb_prev * valid, (1.0 - valid)], -1)
    return x


def step(p, fr, hist, out_hw):
    """hist: (H,W,5) linear rgb, sample count, feedback channel, or None. Returns new hist."""
    F = features(fr, hist, out_hw)
    fb_prev = bilinear(hist[..., 4:5], F['prev_uv']) if hist is not None else jnp.zeros(out_hw + (1,))
    x = inputs(F, fb_prev)
    h = jax.nn.relu(conv(x, p['w1'], p['b1']))
    h = jax.nn.relu(conv(h, p['w2'], p['b2'], 2))
    o = h @ p['w3'] + p['b3']
    valid = F['valid'][..., None]
    # Start near the shader: clipped history weighted by its count.
    v3 = o.shape[-1] in (5, 14)
    cap = 3.0 * MAXW if v3 else MAXW
    wc = cap * jax.nn.sigmoid(o[..., 0:1] + (0.6 if v3 else 2.0)) * valid
    wu = MAXW * jax.nn.sigmoid(o[..., 1:2] - 4.0) * valid
    wcur = 0.05 + jax.nn.softplus(o[..., 2:3] - 3.0)
    sf = jax.nn.sigmoid(o[..., -1:] + 3.0) * 0.95 + 0.05 if v3 else 1.0
    num = rgb(F['clipped']) * wc + rgb(F['hraw']) * wu + F['fine'] * sf + F['current'] * wcur
    res = num / (wc + wu + F['fine_w'] * sf + wcur)
    if o.shape[-1] in (13, 14):
        # Kernel prediction: a 3x3 filter over the blended result, centre-biased
        # at the start. Only mixes neighbouring reconstructed pixels.
        logits = o[..., 4:13] + jnp.array([0, 0, 0, 0, 4.0, 0, 0, 0, 0])
        k = jax.nn.softmax(logits, -1)
        H, W = res.shape[:2]
        pad = jnp.pad(res, ((1, 1), (1, 1), (0, 0)), mode='edge')
        taps = [pad[dy:dy + H, dx:dx + W] for dy in range(3) for dx in range(3)]
        res = sum(k[..., i:i + 1] * taps[i] for i in range(9))
    fb = jnp.tanh(o[..., 3:4])
    n = jnp.minimum(wc + wu + F['fine_w'], cap)
    return jnp.concatenate([expand(res, F['exposure']), n, fb], -1), res, F['prev_uv']


def nparams(p):
    return sum(int(np.prod(v.shape)) for v in p.values())
