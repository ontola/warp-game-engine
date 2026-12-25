import json,csv,numpy as np
D="C:/dev/perf/2026-12-25-sun-turns/v4/"
def sw(n):
    F=[q for q in map(json.loads,open(D+n+".gpu.jsonl")) if q["kind"]=="frame"]; P={}
    for i,q in enumerate(F):
        for k,t in q["gpu_pass_ms"]: P.setdefault(k,np.zeros(len(F)))[i]+=t
    return np.array([q["instrumented_gpu_ms"] for q in F]),P
N=["sw-old.r1","sw-new.r1","sw-new.r2","sw-old.r2"]; A=[sw(n) for n in N]
for n,(g,P) in zip(N,A):
    r=[l.split(",") for l in open(D+n+".smi.txt")]; r=[x for x in r if len(x)==6 and int(x[5].split()[0])>50]
    f=lambda i:np.median([float(x[i].split()[0]) for x in r])
    print(f"{n} p50 {np.median(g):.2f} p95 {np.percentile(g,95):.2f} p99 {np.percentile(g,99):.2f} max {g.max():.2f} mean {g.mean():.2f} | busy: {len(r)} samples, core {f(1):.0f} MHz mem {f(2):.0f} temp {f(3):.0f} C {f(4):.0f} W")
R=[]
for k in {k for _,P in A for k in P}:
    m=[P.get(k,np.zeros(1)).mean() for _,P in A]; R.append(((m[1]+m[2]-m[0]-m[3])/2,k,m))
for d,k,m in sorted(R,key=lambda x:-abs(x[0]))[:14]: print(f"  {k:26s} "+" ".join(f"{x:6.3f}" for x in m)+f"  new-old {d:+.3f}")
print("sum diff",round(sum(r[0] for r in R),3))
def gg(n):
    F=list(csv.DictReader(open(D+n+".frames.csv"))); fr=[int(r["frame"]) for r in F]; ix={f:i for i,f in enumerate(fr)}
    g=np.array([float(r["gpu_union_ms"]) for r in F]); c=np.array([float(r["cpu_ms"]) for r in F]); s=np.array([int(r["sequence"]) for r in F])
    T=np.zeros((len(fr),4)); O={}
    for l in open(D+n+".intervals.csv"):
        f,name,v,a,b=l.rstrip().rsplit(",",4) if l.count(",")==4 else (l.split(",")[0],",".join(l.split(",")[1:-3]),*l.rstrip().split(",")[-3:])
        O.setdefault(int(f),[]).append((float(a),float(b),name,int(v[5:-1]) if v.startswith("Some") else -1))
    for f in O:
        O[f].sort()
        for a,b,name,v in O[f]:
            if name=="transparency" and f in ix: T[ix[f],max(v,0)]+=b-a
    return np.array(fr),s,g,c,T,O
if __name__=="__main__":
    for n in("gg-default.r1","gg-default.r2","gg-nostagger","gg-repeat","gg-levels1","gg-1view"):
        fr,s,g,c,T,O=gg(n); t=T.sum(1); p=lambda a:f"{np.median(a):.2f}/{np.percentile(a,95):.2f}/{a.max():.2f}"
        print(f"\n{n} {len(fr)} frames, seq-frame {s[0]-fr[0]} | total {p(g)} | transparency {p(t)} | cpu {p(c)}")
        e=(fr<200); print("  frames 30-199: transp per seq%8",[round(t[e&(s%8==i)].mean(),2) for i in range(8)]," frames>1ms over p50:",(t[e]>np.median(t[e])+1).sum())
        w=(fr>=238)&(fr<270); print("  238-269 transp per seq%8",[round(t[w&(s%8==i)].mean(),2) for i in range(8)]); print("          total",[round(g[w&(s%8==i)].mean(),2) for i in range(8)],"cpu",[round(c[w&(s%8==i)].mean(),2) for i in range(8)])
        for v in range(T.shape[1]):
            if T[:,v].any(): print(f"    view {v}",[round(T[w&(s%8==i),v].mean(),2) for i in range(8)])
