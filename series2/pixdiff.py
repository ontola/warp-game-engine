"""python pixdiff.py A.png B.png: RGB difference in 0..255 steps"""
import sys, numpy as np; from PIL import Image
a, b = (np.asarray(Image.open(p).convert("RGB")).astype(int) for p in sys.argv[1:3]); d = np.abs(a-b); m = d.max(2)
print(f"max {d.max()} mean {d.mean():.4f} p99.9 {np.percentile(m,99.9):.0f} pixels >2: {(m>2).mean()*100:.3f}% >8: {(m>8).mean()*100:.3f}% >32: {(m>32).mean()*100:.3f}%")
if len(sys.argv) > 3: Image.fromarray(np.clip(m*8,0,255).astype("uint8")).save(sys.argv[3])
