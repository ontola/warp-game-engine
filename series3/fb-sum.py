import json,numpy as np
D="fb/"
for n in ("4v-A.r1","4v-B.r1","4v-B.r2","4v-A.r2","1v-A.r1","1v-B.r1"):
    F=[q for q in map(json.loads,open(D+n+".gpu.jsonl")) if q["kind"]=="frame"]; g=np.array([q["instrumented_gpu_ms"] for q in F]); P={}
    for i,q in enumerate(F):
        for k,t in q["gpu_pass_ms"]: P.setdefault(k,np.zeros(len(F)))[i]+=t
    r=P["meadow render"]; p=P["meadow placement"]; s=slice(480,600)
    print(f"{n}: p50 {np.median(g):5.2f} p95 {np.percentile(g,95):5.2f} p99 {np.percentile(g,99):5.2f} max {g.max():5.2f} | >16.7 {100*(g>16.67).mean():4.1f}% >13.9 {100*(g>13.89).mean():4.1f}% >8.33 {100*(g>8.33).mean():4.1f}% | render race {r.mean():.2f} heavy {r[s].mean():.2f} | placement race {p.mean():.2f} heavy {p[s].mean():.2f} | total race {g.mean():.2f} heavy {g[s].mean():.2f}")
