"""Does the shadow on the ROAD jump at a redraw? Warp frame a onto b over the road plane (known cameras, plane fitted on the cache-off pair),
keep road pixels whose cache-off pair agrees after the warp, and count how many change with the cache on. Redraw step against the next step."""
import json, math, sys, numpy as np
from PIL import Image
from s5num import minimize, map_coordinates, gaussian_filter
T = math.tan(math.radians(32))
def basis(v):
    c, t = np.array(v["position"]), np.array(v["target"]); f = (t-c)/np.linalg.norm(t-c); r = np.cross(f, [0, 1, 0]); r /= np.linalg.norm(r); return c, np.stack([r, np.cross(r, f), f])
def src(vb, va, p0, nrm, X, Y):
    """Pixels of b (rect-local) -> pixels of a through the plane"""
    _, _, w, h = vb["rect"]; k = h/2/T; cb, B = basis(vb); ca, A = basis(va)
    d = np.stack([(X-w/2)/k, -(Y-h/2)/k, np.ones_like(X)], -1)@B; s = ((p0-cb)@nrm)/(d@nrm); P = cb+d*s[..., None]; q = (P-ca)@A.T
    return w/2+k*q[..., 0]/q[..., 2], h/2-k*q[..., 1]/q[..., 2], s, P
def load(v, k, on, f, rect):
    x, y, w, h = rect; i = Image.open(f"s5-{v}v-{k}-{on}/frame-{f:06}.png").convert("RGB").crop((x, y, x+w, y+h)); return np.asarray(i).astype(np.float32).mean(2)
for v, k in [(int(a), b) for b in ("recentred", "repinned") for a in (1, 4)]:
    n = int(open(f"s5-redraw-{v}-{k}.txt").read()); R = {r["rendered_frame"]: r for r in map(json.loads, open(f"s5-scout-{v}v.gpu.jsonl")) if r["kind"] == "frame"}
    for vi in range(v):
        out = []; rect = R[n]["views"][vi]["rect"]; _, _, w, h = rect; st = 3 if v == 1 else 2
        Y, X = np.mgrid[int(h*.42):h-4:st, 8:w-8:st].astype(np.float64)
        for a, b in ((n-1, n), (n, n+1)):
            va, vb = R[a]["views"][vi], R[b]["views"][vi]; car = np.array(R[b]["car_positions"][vi]); oa, ob = (load(v, k, "off", f, rect) for f in (a, b)); B = ob[Y.astype(int), X.astype(int)]
            ga, gB = gaussian_filter(oa, 3), gaussian_filter(ob, 3)[Y.astype(int), X.astype(int)]; sub = (slice(None, None, 6), slice(None, None, 6))
            def pl(q): m = np.array([q[1], 1., q[2]]); return car+np.array([0, q[0], 0]), m/np.linalg.norm(m)
            def cost(q):
                sx, sy, s, _ = src(vb, va, *pl(q), X[sub], Y[sub]); g = (s > 0) & (s < 30); return np.minimum(np.abs(map_coordinates(ga, [sy, sx], order=1, cval=-99)-gB[sub]), 15)[g].mean() if g.mean() > .3 else 99
            best = min((minimize(cost, (h0, sl, sm), method="Nelder-Mead", options=dict(maxiter=250, initial_simplex=[(h0, sl, sm), (h0+.15, sl, sm), (h0, sl+.04, sm), (h0, sl, sm+.04)])) for h0 in (-.6, -.3, 0) for sl in (-.05, .05) for sm in (-.05, .05)), key=lambda r: r.fun)
            sx, sy, s, P = src(vb, va, *pl(best.x), X, Y); wa = lambda i: map_coordinates(i, [sy, sx], order=1, cval=-99)
            ok = (np.abs(wa(oa)-B) < 5) & (s > 0) & (s < 40) & (sx > 1) & (sx < w-2) & (sy > 1) & (sy < h-2)
            na, nb = (load(v, k, "on", f, rect) for f in (a, b)); d = np.abs(wa(na)-nb[Y.astype(int), X.astype(int)]); x = np.abs(wa(na)-B); out.append((best.fun, ok.mean(), 100*(d[ok] > 8).mean(), 100*(d[ok] > 16).mean(), 100*(x[ok] > 8).mean(), 100*(x[ok] > 16).mean()))
            if (a, vi) == (n-1, 0) or (d[ok] > 16).mean() > .02:
                m = np.where(ok, np.clip(d*6, 0, 255), 40).astype("uint8"); Image.fromarray(m).save(f"s5-align-{v}v-{k}-view{vi}-to{b}.png")
        r, c = out; print(f"{v}v view{vi} {k:9} aligned {100*r[1]:.0f}%/{100*c[1]:.0f}% fit {r[0]:.1f}/{c[0]:.1f} | changed >8: redraw {r[2]:.2f}% next {c[2]:.2f}% | >16: redraw {r[3]:.2f}% next {c[3]:.2f}% | control on-to-off >8 {r[4]:.2f}% >16 {r[5]:.2f}%", flush=True)
