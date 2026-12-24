"""Markdown per scenario from the raw reports. python summary.py A|B|C"""
import json, sys, glob, os, math, csv
from collections import defaultdict
OUT = os.path.dirname(os.path.abspath(__file__))
def pc(v, q): v = sorted(v); return v[min(len(v)-1, max(0, math.ceil(q*len(v))-1))] if v else float("nan")
def clocks(name):
    try: rows = [r for r in csv.reader(open(f"{OUT}/{name}.run.gpu.csv")) if len(r) == 8][1:]
    except OSError: return "no gpu log"
    load = []
    for r in rows:
        try:
            if float(r[5]) >= 30: load.append((float(r[2]), float(r[4]), r[1].strip(), float(r[5])))
        except ValueError: pass
    if not load: return "no sample above 30% load"
    return f"under load {pc([l[0] for l in load],.5):.0f} MHz (min {min(l[0] for l in load):.0f}), {pc([l[1] for l in load],.5):.0f} W, {'/'.join(sorted({l[2] for l in load}))}, GPU {pc([l[3] for l in load],.5):.0f}%, {len(load)} samples"
def union(iv):
    t = 0; end = -1e9
    for s, e in sorted(iv):
        if e > end: t += e - max(s, end); end = e
    return t
def report(name, d):
    s = d["summary"]; g = lambda k, q="p50": (s.get(k) or {}).get(q, float("nan"))
    fr = d["gpu_frames"]; un = []; cnt = []; roots = []; per = defaultdict(list); pn = defaultdict(list)
    for f in fr:
        iv = f["intervals"]; un.append(union([(i["start_ms"], i["end_ms"]) for i in iv])); cnt.append(len(iv)); roots.append(sum(i["parent"] is None for i in iv))
        a = defaultdict(float); n = defaultdict(int)
        for i in iv: a[i["name"]] += i["end_ms"]-i["start_ms"]; n[i["name"]] += 1
        for k in a: per[k].append(a[k]); pn[k].append(n[k])
    N = len(fr)
    if not N:
        print(f"\n### {name}\nNO GPU SAMPLES (renderer replaced after frame 0). CPU frame {g('cpu.submit_total_ms'):.2f} / {g('cpu.submit_total_ms','p95'):.2f} | encode {g('cpu.render_encode_ms'):.2f} | submit span {g('renderer_cpu.submit_ms'):.2f} | tick {g('cpu.tick_ms'):.2f} / {g('cpu.tick_ms','p95'):.2f}"); return
    views = fr[0]["views"] if fr else "?"
    print(f"\n### {name}\n{d['size'][0]}x{d['size'][1]}, {views} view(s), {N} GPU samples of {d['frames']} frames, dropped {d['dropped']}, errors {d['errors']}, tick beside: {d['tick_beside']}; {clocks(name.split(' ')[0])}")
    print(f"GPU covered p50 {pc(un,.5):.2f} / p95 {pc(un,.95):.2f} (first to last {g('gpu.covered_interval_ms'):.2f}) | CPU frame {g('cpu.submit_total_ms'):.2f} / {g('cpu.submit_total_ms','p95'):.2f} | encode {g('cpu.render_encode_ms'):.2f} / {g('cpu.render_encode_ms','p95'):.2f} | submit span {g('renderer_cpu.submit_ms'):.2f} / {g('renderer_cpu.submit_ms','p95'):.2f} | tick {g('cpu.tick_ms'):.2f} / {g('cpu.tick_ms','p95'):.2f} | game draw {g('cpu.game_draw_ms'):.2f} | timed passes a frame {pc(cnt,.5)} (max {max(cnt)})")
    rows = sorted(((sum(v)/N, k) for k, v in per.items()), reverse=True)[:12]
    print("top: " + "; ".join(f"{k} {m:.2f} (x{sum(pn[k])/N:.3g})" for m, k in rows))
def group(letter):
    for p in sorted(glob.glob(f"{OUT}/{letter}-*.json"), key=os.path.getmtime):
        name = os.path.basename(p)[:-5]
        try: d = json.load(open(p))
        except Exception as e: print(name, e); continue
        if isinstance(d, dict) and "phases" in d:
            for ph in d["phases"]: report(f"{name} [{ph['name']}]", ph["report"])
        elif isinstance(d, dict) and "profile" in d: report(name, d["profile"])
        elif isinstance(d, dict) and "gpu_frames" in d: report(name, d)
if __name__ == "__main__": group(sys.argv[1])
