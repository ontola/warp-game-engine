"""New head: cache on against off, beside the same numbers of aed9ac24; crops in the places that were wrong then"""
import importlib.util as u, numpy as np, sys
from PIL import Image
s = u.spec_from_file_location("L", "s5-look.py"); L = u.module_from_spec(s); s.loader.exec_module(L)
OLD = {343: "repinned", 344: "repinned", 345: "repinned", 372: "recentred", 373: "recentred", 374: "recentred", 347: "recentred"}
def worst(m, n=3, g=60):
    H, W = m.shape; b = np.clip(m, 0, 255)[:H//g*g, :W//g*g].reshape(H//g, g, W//g, g).mean((1, 3)); out = []
    for i in np.argsort(-b.ravel()):
        y, x = divmod(int(i), W//g); q = L.box(x*g+g/2, y*g+g/2, (0, 0, W, H))
        if all(abs(q[0]-p[0]) > 360 or abs(q[1]-p[1]) > 180 for p in out): out.append(q)
        if len(out) == n: return out
new = "s6" if len(sys.argv) < 2 else sys.argv[1]
for v, f in [(4, x) for x in (343, 344, 345, 372, 373, 374)]+[(1, 347)]:
    k = OLD[f]; oo, on = L.img(v, k+"-off", f), L.img(v, k+"-on", f); no, nn = (oo, on) if new == "test" else (L.img(v, "s6-off", f), L.img(v, "s6-on", f))
    A = L.arr; m = L.stats(f"{v}v f{f} aed9 off-on", A(oo), A(on)); m2 = L.stats(f"{v}v f{f} new  off-on", A(no), A(nn)); L.stats(f"{v}v f{f} off, aed9-new", A(oo), A(no))
    if f in (343, 373, 347):
        L.sheet(f"s6-{v}v-f{f}-3x.png", (oo, on, no, nn), worst(m), 2)
        o = Image.new("RGB", (1932, 1092), (255, 0, 255))
        for i, p in enumerate((no, nn)): o.paste(p.resize((960, 540), 1), (i*972, 0))
        for i, d in enumerate((m, m2)): o.paste(Image.fromarray(np.clip(d*4, 0, 255).astype("uint8")).resize((960, 540)).convert("RGB"), (i*972, 552))
        o.save(f"s6-{v}v-f{f}-normal.png")
