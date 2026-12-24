"""Neural TAA experiment: data loading, a JAX port of temporal_upscale.wgsl,
image helpers and metrics. Data comes from terrain_fly --temporal-capture."""
import json, os
import numpy as np
import jax, jax.numpy as jnp

TAA_BLEND = 0.04      # terrain_fly light.taa_blend
CLIP_GAMMA = 1.5      # Lighting::default taa_gamma
MAXW = 1.0 / TAA_BLEND


def load_inputs(d):
    meta = json.load(open(os.path.join(d, 'meta.json')))
    frames = []
    for f in meta['frames']:
        fd = os.path.join(d, '%03d' % f['frame'])
        ims = {}
        for im in f['images']:
            raw = open(os.path.join(fd, im['name'] + '.bin'), 'rb').read()
            w, h = im['width'], im['height']
            fmt = im['format']
            if fmt == 'Rgba16Float':
                a = np.frombuffer(raw, np.float16).reshape(h, w, 4).astype(np.float32)
            elif fmt == 'Rg16Float':
                a = np.frombuffer(raw, np.float16).reshape(h, w, 2).astype(np.float32)
            elif fmt == 'R32Float':
                a = np.frombuffer(raw, np.float32).reshape(h, w, 1)
            else:
                raise ValueError(fmt)
            ims[im['name']] = a
        ims['jitter'] = np.array([f['jitter'][0], -f['jitter'][1]], np.float32)  # shader convention
        ims['exposure'] = np.float32(f['exposure'])
        frames.append(ims)
    return frames


def load_reference(d, hw=None):
    out = []
    if os.path.exists(os.path.join(d, 'meta.json')):
        meta = json.load(open(os.path.join(d, 'meta.json')))
        hw = (meta['frames'][0]['height'], meta['frames'][0]['width'])
    i = 0
    while os.path.exists(os.path.join(d, '%03d' % i, 'reference.bin')):
        raw = open(os.path.join(d, '%03d' % i, 'reference.bin'), 'rb').read()
        if len(raw) != hw[0] * hw[1] * 12: break
        out.append(np.frombuffer(raw, np.float32).reshape(hw[0], hw[1], 3))
        i += 1
    return out


def luma(c):
    return c[..., 0] * 0.2126 + c[..., 1] * 0.7152 + c[..., 2] * 0.0722


def compress(c, exposure):
    x = jnp.maximum(c, 0.0) * exposure
    return x / (1.0 + luma(x))[..., None]


def expand(x, exposure):
    return x / jnp.maximum(1.0 - luma(x), 1e-4)[..., None] / exposure


def ycocg(c):
    r, g, b = c[..., 0], c[..., 1], c[..., 2]
    return jnp.stack([0.25 * r + 0.5 * g + 0.25 * b, 0.5 * r - 0.5 * b, -0.25 * r + 0.5 * g - 0.25 * b], -1)


def rgb(y):
    Y, co, cg = y[..., 0], y[..., 1], y[..., 2]
    return jnp.stack([Y + co - cg, Y + cg, Y - co - cg], -1)


def bilinear(img, uv):
    """Sample img (H,W,C) at uv (...,2) in [0,1], clamp to edge, texel centres at +0.5."""
    H, W = img.shape[:2]
    p = uv * jnp.array([W, H], jnp.float32) - 0.5
    p0 = jnp.floor(p)
    f = p - p0
    x0 = jnp.clip(p0[..., 0].astype(jnp.int32), 0, W - 1)
    y0 = jnp.clip(p0[..., 1].astype(jnp.int32), 0, H - 1)
    x1 = jnp.clip(p0[..., 0].astype(jnp.int32) + 1, 0, W - 1)
    y1 = jnp.clip(p0[..., 1].astype(jnp.int32) + 1, 0, H - 1)
    fx, fy = f[..., 0:1], f[..., 1:2]
    a = img[y0, x0]; b = img[y0, x1]; c = img[y1, x0]; d = img[y1, x1]
    return (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy


def catmull(hist, uv):
    """history() of the shader: Catmull-Rom through 5 bilinear taps (rgb)."""
    H, W = hist.shape[:2]
    size = jnp.array([W, H], jnp.float32)
    inv = 1.0 / size
    pos = uv * size
    c = jnp.floor(pos - 0.5) + 0.5
    f = pos - c
    w0 = f * (-0.5 + f * (1.0 - 0.5 * f))
    w1 = 1.0 + f * f * (-2.5 + 1.5 * f)
    w2 = f * (0.5 + f * (2.0 - 1.5 * f))
    w3 = f * f * (-0.5 + 0.5 * f)
    w12 = w1 + w2
    t0 = (c - 1.0) * inv
    t3 = (c + 2.0) * inv
    t12 = (c + w2 / w12) * inv
    h = hist[..., :3]
    S = lambda x, y: bilinear(h, jnp.stack([x, y], -1))
    s = S(t12[..., 0], t0[..., 1]) * (w12[..., 0] * w0[..., 1])[..., None]
    s += S(t0[..., 0], t12[..., 1]) * (w0[..., 0] * w12[..., 1])[..., None]
    s += S(t12[..., 0], t12[..., 1]) * (w12[..., 0] * w12[..., 1])[..., None]
    s += S(t3[..., 0], t12[..., 1]) * (w3[..., 0] * w12[..., 1])[..., None]
    s += S(t12[..., 0], t3[..., 1]) * (w12[..., 0] * w3[..., 1])[..., None]
    ws = w12[..., 0] * w0[..., 1] + w0[..., 0] * w12[..., 1] + w12[..., 0] * w12[..., 1] + w3[..., 0] * w12[..., 1] + w12[..., 0] * w3[..., 1]
    return jnp.maximum(s / ws[..., None], 0.0)


def clip_box(h, lo, hi):
    centre = 0.5 * (hi + lo)
    extent = 0.5 * (hi - lo) + 1e-5
    v = h - centre
    m = jnp.max(jnp.abs(v / extent), -1, keepdims=True)
    return jnp.where(m > 1.0, centre + v / jnp.maximum(m, 1e-9), h)


def features(fr, hist, out_hw):
    """Everything the shader computes per output pixel before blending."""
    color, depth, motion, bias = fr['color'][..., :3], fr['depth'][..., 0], fr['motion'], fr['bias'][..., 0]
    e = fr['exposure']
    jit = fr['jitter']
    rh, rw = color.shape[:2]
    oh, ow = out_hw
    scale = jnp.array([ow / rw, oh / rh], jnp.float32)
    oy, ox = jnp.meshgrid(jnp.arange(oh), jnp.arange(ow), indexing='ij')
    po = jnp.stack([ox, oy], -1).astype(jnp.float32) + 0.5
    pr = po * jnp.array([rw / ow, rh / oh], jnp.float32)
    centre = jnp.floor(pr - jit).astype(jnp.int32)
    cc = compress(jnp.asarray(color), e)
    s_sum = 0.0; w_sum = 0.0; f_sum = 0.0; fw_sum = 0.0; m1 = 0.0; m2 = 0.0
    best_d = jnp.full((oh, ow), -1.0); best = jnp.clip(centre, 0, jnp.array([rw - 1, rh - 1]))
    for y in (-1, 0, 1):
        for x in (-1, 0, 1):
            q = jnp.clip(centre + jnp.array([x, y]), 0, jnp.array([rw - 1, rh - 1]))
            c = cc[q[..., 1], q[..., 0]]
            d = q.astype(jnp.float32) + 0.5 + jit - pr
            w = jnp.exp(-2.29 * jnp.sum(d * d, -1))[..., None]
            s_sum = s_sum + c * w; w_sum = w_sum + w
            ee = d * scale
            wf = jnp.exp(-2.29 * jnp.sum(ee * ee, -1))[..., None]
            f_sum = f_sum + c * wf; fw_sum = fw_sum + wf
            s = ycocg(c); m1 = m1 + s; m2 = m2 + s * s
            z = jnp.asarray(depth)[q[..., 1], q[..., 0]]
            better = z > best_d
            best_d = jnp.where(better, z, best_d)
            best = jnp.where(better[..., None], q, best)
    current = s_sum / jnp.maximum(w_sum, 1e-6)
    mean = m1 / 9.0
    sigma = jnp.sqrt(jnp.maximum(m2 / 9.0 - mean * mean, 0.0))
    vector = jnp.asarray(motion)[best[..., 1], best[..., 0]] * scale
    prev_uv = (po + vector) / jnp.array([ow, oh], jnp.float32)
    inside = jnp.all((prev_uv >= 0) & (prev_uv <= 1), -1)
    trusted = jnp.asarray(bias)[best[..., 1], best[..., 0]] < 0.5
    valid = inside & trusted & (hist is not None)
    if hist is None:
        hist = jnp.zeros((oh, ow, 4))
    hn = jnp.minimum(bilinear(hist[..., 3:4], prev_uv)[..., 0], MAXW)
    vlen = jnp.linalg.norm(vector, axis=-1)
    t = jnp.clip((vlen - 0.05) / 0.45, 0, 1)
    gamma = CLIP_GAMMA + (1.0 - CLIP_GAMMA) * t * t * (3 - 2 * t)
    hraw = ycocg(compress(catmull(hist, prev_uv), e))
    clipped = clip_box(hraw, mean - gamma[..., None] * sigma, mean + gamma[..., None] * sigma)
    pulled = jnp.sqrt(jnp.sum((clipped - hraw) ** 2, -1) + 1e-12) / (jnp.sqrt(jnp.sum(sigma ** 2, -1) + 1e-12) + 1e-3)
    return dict(current=current, fine=f_sum, fine_w=fw_sum, mean=mean, sigma=sigma, hn=hn, hraw=hraw,
                clipped=clipped, pulled=pulled, valid=valid, vlen=vlen, vector=vector, prev_uv=prev_uv,
                depth=jnp.asarray(depth)[best[..., 1], best[..., 0]], exposure=e)


def taau_step(fr, hist, out_hw):
    """Exact port of temporal_upscale.wgsl main(); returns new history (H,W,4), linear rgb + count."""
    F = features(fr, hist, out_hw)
    hn = jnp.where(F['pulled'] > 1.0, jnp.minimum(F['hn'], 2.0), F['hn'])[..., None]
    wide = 0.05
    blended = (rgb(F['clipped']) * hn + F['fine'] + F['current'] * wide) / (hn + F['fine_w'] + wide)
    v = F['valid'][..., None]
    result = jnp.where(v, blended, F['current'])
    n = jnp.where(v, jnp.minimum(hn + F['fine_w'], MAXW), jnp.minimum(F['fine_w'], 1.0))
    return jnp.concatenate([expand(result, F['exposure']), n], -1)


# ---- display and metrics -------------------------------------------------
def display(lin, exposure):
    """Tonemapped sRGB-ish [0,1] as a viewer sees it (Reinhard on luma, gamma 2.2)."""
    c = np.asarray(compress(jnp.asarray(lin[..., :3]), exposure))
    return np.clip(c, 0, 1) ** (1 / 2.2)


def warp_prev(img_prev, prev_uv):
    return bilinear(jnp.asarray(img_prev), prev_uv)


def psnr(a, b):
    mse = float(np.mean((a - b) ** 2))
    return 10 * np.log10(1.0 / max(mse, 1e-12))
