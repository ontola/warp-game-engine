import csv,glob,os,sys,numpy as np
D="C:/dev/perf/2026-12-25-sun-turns/s7/"
SP=set(range(275,293))
def load(n):
    F={int(r["frame"]):r for r in csv.DictReader(open(D+n+".frames.csv"))}; P={}
    for r in csv.DictReader(open(D+n+".passes.csv")): P.setdefault(r["pass"],{}).setdefault(int(r["frame"]),0); P[r["pass"]][int(r["frame"])]+=float(r["gpu_ms"])
    return F,P
def show(n,verbose=True):
    F,P=load(n); fr=sorted(F); g=np.array([float(F[f]["gpu_union_ms"]) for f in fr])
    pc=lambda a:"/".join(f"{x:.2f}" for x in (*np.percentile(a,[50,95,99]),a.max()))
    k=np.array([f not in SP for f in fr]); m=np.array(fr)%8
    ph=[g[k&(m==i)].mean() for i in range(8)]
    print(f"\n{n}: {len(fr)} frames, seq-frame {int(F[fr[0]]['sequence'])-fr[0]} | all {pc(g)} | without 275-292 {pc(g[k])}")
    print("  phase mean "+" ".join(f"{x:.2f}" for x in ph)+f" | spread {max(ph)-min(ph):.2f}")
    if verbose:
        R=[]
        for p,d in P.items():
            a=np.array([d.get(f,0) for f in fr]); q=np.array([a[k&(m==i)].mean() for i in range(8)]); R.append((q.max()-q.min(),p,q))
        R.sort(key=lambda x:-x[0]); names=[r[1] for r in R]
        for i,(s,p,q) in enumerate(R):
            if i<9 or p=="transparency" or (("shadow" in p or "sun" in p) and q.max()>.05): print(f"  {p:32s} "+" ".join(f"{x:5.2f}" for x in q)+f" | {s:.2f}")
    return np.array(ph)
if __name__=="__main__":
    for n in sys.argv[1:] or sorted(os.path.basename(f)[:-11] for f in glob.glob(D+"*.frames.csv")): show(n, "r1" in n or "after-" in n and "-r" not in n)
