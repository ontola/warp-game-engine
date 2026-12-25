import json,glob,numpy as np
q=lambda a,p: float(np.percentile(a,p))
for f in sorted(glob.glob("mv-sideways-*.r?.gpu.jsonl")):
  R=[json.loads(x) for x in open(f) if x.endswith("\n")]; R=[r for r in R if r["kind"]=="frame"]
  tk=next((k for k in ("instrumented_gpu_ms",) if k in R[0]),None)
  P={}
  for i,r in enumerate(R):
    d={}
    for k,t in r["gpu_pass_ms"]: d[k]=d.get(k,0)+t
    for k,t in d.items(): P.setdefault(k,np.zeros(len(R)))[i]=t
  T=np.array([r[tk] for r in R]) if tk else sum(P.values())
  print(f[:-10],len(R),tk or "sum",f"{q(T,50):.2f}/{q(T,95):.2f}/{q(T,99):.2f}"," | ".join(f"{k} {q(P[k],50):.2f}/{q(P[k],95):.2f}/{P[k].max():.2f} z{(P[k]<0.05).mean():.0%}" for k in P if k in("shadow raster","near shadow raster") or "still" in k or "static" in k))
  S=[r["static_sun"] for r in R]; print("    static enabled",sum(x["enabled"] for x in S),"redrawn",sum(x["redrawn"] for x in S),"reused",sum(x["reused"] for x in S),"recentred",sum(x["guard_recentered"] for x in S),"extent",S[-1]["extent_m"],"texel",S[-1]["texel_m"],"MB",S[-1]["gpu_bytes"]/1e6,"tick",R[0]["race_frame"],R[-1]["race_frame"])
  if ".r1" in f: print("   ",sorted(((k,round(q(v,50),2)) for k,v in P.items()),key=lambda x:-x[1])[:9])
