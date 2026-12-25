"""find V KIND | crops V [prefix] | jump V KIND | selftest"""
import json, sys, math, os, glob
import numpy as np
from PIL import Image
START, FIRST = 5800, 305
def frames(v, src=None):
    f = src or f"s5-scout-{v}v.gpu.jsonl"
    return [r for r in map(json.loads, open(f)) if r["kind"] == "frame"]
def nr(r, start=START): return (r["race_frame"]-start)//2+1
def find(v, kind, src=None, start=START):
    for r in frames(v, src):
        s = r["static_sun"]
        if s["redrawn"] and nr(r, start) >= FIRST and bool(s["guard_recentered"]) == (kind == "recentred"): return nr(r, start)
    raise SystemExit(f"no {kind} redraw in the {v}v scout")
def project(view, p, fov=math.radians(64)):
    c, t = np.array(view["position"]), np.array(view["target"]); x, y, w, h = view["rect"]
    f = (t-c)/np.linalg.norm(t-c); r = np.cross(f, [0, 1, 0]); r /= np.linalg.norm(r); u = np.cross(r, f); d = np.array(p)-c; z = d@f
    if z <= 0: return None
    k = h/2/math.tan(fov/2); return x+w/2+k*(d@r)/z, y+h/2-k*(d@u)/z
def road(v, n, dists, src=None, start=START, car=0):
    """Pixels of the points the car itself reaches after so many metres: true road points."""
    R = {nr(r, start): r for r in frames(v, src)}; r0 = R[n]; p = np.array(r0["car_positions"][car]); out = {}; run = 0.; last = p
    for m in range(n, max(R)+1):
        q = np.array(R[m]["car_positions"][car]); run += np.linalg.norm(q-last); last = q
        for d in dists:
            if d not in out and run >= d: out[d] = project(r0["views"][0], q)
    return out, r0["views"][0]["rect"]
img = lambda v, name, f: Image.open(f"s5-{v}v-{name}/frame-{f:06}.png").convert("RGB")
arr = lambda i: np.asarray(i).astype(int)
def stats(tag, A, B):
    m = np.abs(B-A).max(2); d = (B-A).mean(2); k = m > 8
    print(f"{tag:26} max {m.max():3} >2 {100*(m>2).mean():.3f}% >8 {100*k.mean():.3f}% >32 {100*(m>32).mean():.3f}% darker {100*(k&(d<0)).mean():.2f} brighter {100*(k&(d>0)).mean():.2f}"); return m
def sheet(out, cols, boxes, z=3):
    w, h = boxes[0][2]-boxes[0][0], boxes[0][3]-boxes[0][1]; o = Image.new("RGB", (len(cols)*(w*z+12)-12, len(boxes)*(h*z+12)-12), (255, 0, 255))
    for r, b in enumerate(boxes):
        for c, i in enumerate(cols): o.paste(i.crop(b).resize((w*z, h*z), 0), (c*(w*z+12), r*(h*z+12)))
    o.save(out); print(out, o.size)
def box(x, y, rect, w=360, h=180):
    X, Y, W, H = rect; x0 = int(min(max(x-w/2, X), X+W-w)); y0 = int(min(max(y-h/2, Y), Y+H-h)); return x0, y0, x0+w, y0+h
def crops(v):
    a, b, a2 = (img(v, n, 320) for n in ("A", "B", "A2")); stats(f"{v}v repeat1 again", arr(a), arr(a2)); m = stats(f"{v}v repeat1 to default", arr(a), arr(b))
    pts, rect = road(v, 320, (10, 30, 50, 100)); print("road pixels", {k: p and tuple(map(round, p)) for k, p in pts.items()})
    sheet(f"s5-levels-{v}v-3x.png", (a, b), [box(*pts[d], rect) for d in (10, 30, 50, 100) if pts.get(d)])
    o = Image.new("RGB", (1932, 1092), (255, 0, 255)); o.paste(a.resize((960, 540), 1), (0, 0)); o.paste(b.resize((960, 540), 1), (972, 0))
    o.paste(Image.fromarray(np.clip(m*4, 0, 255).astype("uint8")).resize((960, 540)).convert("RGB"), (486, 552)); o.save(f"s5-levels-{v}v-normal.png")
def jump(v, kind):
    n = int(open(f"s5-redraw-{v}-{kind}.txt").read()); F = (n-1, n, n+1); on = [arr(img(v, kind+"-on", f)) for f in F]; off = [arr(img(v, kind+"-off", f)) for f in F]
    E = [a-b for a, b in zip(on, off)]
    for f, a, b in zip(F, on, off): stats(f"{v}v {kind} on/off f{f}", b, a)
    # Change of the cache's own error. n-1 to n holds the redraw, n to n+1 is ordinary driving: a jump is the first being larger.
    J = [stats(f"{v}v {kind} step to f{F[i+1]}", E[i], E[i+1]) for i in (0, 1)]
    g = 60; H, W = J[0].shape; blk = [np.clip(j, 0, 255)[:H//g*g, :W//g*g].reshape(H//g, g, W//g, g).mean((1, 3)) for j in J]; d = blk[0]-blk[1]; bs = []
    for i in np.argsort(-d.ravel()):
        y, x = divmod(int(i), W//g); q = box(x*g+g/2, y*g+g/2, (0, 0, W, H))
        if all(abs(q[0]-p[0]) > 360 or abs(q[1]-p[1]) > 180 for p in bs): bs.append(q); print("  largest", q[:2], f"{blk[0][y, x]:.1f} against {blk[1][y, x]:.1f}")
        if len(bs) == 3: break
    I = [Image.fromarray(x.astype("uint8")) for x in on+off]; sheet(f"s5-jump-{v}v-{kind}-2x.png", I, bs, 2)
if __name__ == "__main__":
    c, a = sys.argv[1], sys.argv[2:]
    if c == "find": print(find(int(a[0]), a[1]))
    elif c == "crops": crops(int(a[0]))
    elif c == "jump": jump(int(a[0]), a[1])
    else:
        for v in (1, 4):
            s = f"mv2-sideways-{v}v-2160.default.r1.gpu.jsonl"; print(v, [find(v, k, s, 1200) for k in ("recentred", "repinned")], road(v, 320, (0.1, 10, 30, 50, 100), s, 1200))
