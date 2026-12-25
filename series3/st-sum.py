import json,sys,numpy as np
D="C:/dev/perf/2026-12-25-sun-turns/st/"
for v in ("strips","whole"):
    for r in ("r1","r2"):
        F=[q for q in map(json.loads,open(D+f"{v}.{r}.gpu.jsonl")) if q["kind"]=="frame"]; g=np.array([q["instrumented_gpu_ms"] for q in F]); P={}
        for i,q in enumerate(F):
            for k,t in q["gpu_pass_ms"]:
                if k.startswith("static sun"): P.setdefault(k,np.zeros(len(F)))[i]+=t
        n=len(g); med=np.array([np.median(g[max(0,i-5):i+6]) for i in range(n)]); s=g>med+1
        print(f"{v} {r}: p50 {np.median(g):.2f} p95 {np.percentile(g,95):.2f} p99 {np.percentile(g,99):.2f} max {g.max():.2f} top3 {np.sort(g)[-3:].round(1)} | >16.7 {100*(g>16.67).mean():.1f}% | spikes >1 ms over 11-median {s.sum()} ({100*s.mean():.1f}%), >2 ms {(g>med+2).sum()}")
        for k,a in P.items(): u=a[a>.02]; print(f"    {k:24s} frames {len(u):3d}  each p50 {np.median(u) if len(u) else 0:.2f} max {a.max():.2f}  mean over all {a.mean():.3f}")
        rd=[i for i,q in enumerate(F) if q["static_sun"].get("redrawn")]; print("    redrawn frames",len(rd),rd[:20]); 
        if r=="r1": print("    keys",[k for k in F[0]["static_sun"] if k not in("scope",)]); print("    start frames (static sun cull)",[int(i) for i in np.where(P.get("static sun cull",np.zeros(n))>.02)[0]][:60]); print("    recentred",[i for i,q in enumerate(F) if q["static_sun"].get("guard_recentered")][:20],"repinned",[i for i,q in enumerate(F) if q["static_sun"].get("wind_freeze_repinned")][:20])
