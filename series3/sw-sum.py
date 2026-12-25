import json,sys,os,numpy as np
D="C:/dev/perf/2026-12-25-sun-turns/sw/"
def load(n):
    F=[q for q in map(json.loads,open(D+n+".gpu.jsonl")) if q["kind"]=="frame"]; g=np.array([q["instrumented_gpu_ms"] for q in F]); P={}
    for i,q in enumerate(F):
        for k,t in q["gpu_pass_ms"]: P.setdefault(k,np.zeros(len(F)))[i]+=t
    return F,g,P
def line(n):
    F,g,P=load(n); s=slice(480,600); mr=P.get("meadow render",np.zeros(len(g))); mp=P.get("meadow placement",np.zeros(len(g)))
    print(f"{n:28s} p50 {np.median(g):5.2f} p95 {np.percentile(g,95):5.2f} p99 {np.percentile(g,99):5.2f} | >16.7 {100*(g>16.67).mean():3.0f}% >8.33 {100*(g>8.33).mean():3.0f}% | heavy 480-599: total {g[s].mean():5.2f} meadow render {mr[s].mean():5.2f} placement {mp[s].mean():4.2f} | input {F[0]['upscale']['views'][0]['input_size']} {F[0]['upscale']['mode']}")
    return P
if __name__=="__main__":
    for n in sys.argv[1:]: line(n)
