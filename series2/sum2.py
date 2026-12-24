"""One line per run: python sum2.py PREFIX [phase]"""
import sys, glob, os, json, csv
sys.path.insert(0, r"C:\dev\perf\2026-12-24-render-refactor")
from summary import pc, union
from collections import defaultdict
O = os.path.dirname(os.path.abspath(__file__)); K = sys.argv[2:] or ["shade","shade surface","shade terms","shade terrain","shadow raster","near shadow raster","sssr resolve"]
def line(tag, d, stem):
    s = d["summary"]; g = lambda k, q="p50": (s.get(k) or {}).get(q, float("nan"))
    fr = d["gpu_frames"]; per = defaultdict(float); un = []
    for f in fr:
        un.append(union([(i["start_ms"], i["end_ms"]) for i in f["intervals"]]))
        for i in f["intervals"]: per[i["name"]] += i["end_ms"]-i["start_ms"]
    N = max(len(fr), 1)
    try:
        r = [x for x in csv.reader(open(f"{O}/{stem}.gpu.csv")) if len(x) == 8][1:]; c = pc([float(x[2]) for x in r if float(x[5]) >= 30], .5)
    except Exception: c = float("nan")
    print(f"{tag:42} n{len(fr):4} GPU {pc(un,.5):6.2f}/{pc(un,.95):6.2f} | cpu {g('cpu.submit_total_ms'):5.2f}/{g('cpu.submit_total_ms','p95'):5.2f} enc {g('cpu.render_encode_ms'):4.2f} hud {g('cpu.hud_ms'):5.3f}/{g('cpu.hud_ms','p95'):5.3f} tick {g('cpu.tick_ms'):4.2f} | {c:4.0f}MHz | " + ", ".join(f"{k} {per[k]/N:.2f}" for k in K if per.get(k)))
for p in sorted(glob.glob(f"{O}/{sys.argv[1]}*.json")):
    if ".warm." in p: continue
    d = json.load(open(p)); b = os.path.basename(p)[:-5]
    if "phases" in d:
        for ph in d["phases"]: line(b+" ["+ph["name"]+"]", ph["report"], b)
    elif "profile" in d: line(b, d["profile"], b)
    elif "gpu_frames" in d: line(b, d, b)
