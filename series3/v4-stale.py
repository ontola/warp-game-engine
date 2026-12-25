import importlib,csv,io,contextlib,numpy as np
with contextlib.redirect_stdout(io.StringIO()): m=importlib.import_module("v4-sum")
D=m.D
def union(L):
    t=0;e=-1e18
    for a,b in sorted(L):
        if b>e: t+=b-max(a,e); e=b
    return t
q=lambda a:f"{np.median(a):.2f}/{np.percentile(a,95):.2f}/{a.max():.2f}"
for n in("gg-default.r1","gg-default.r2","gg-nostagger","gg-repeat","gg-levels1","gg-1view"):
    fr,s,g,c,T,O=m.gg(n); W=np.array([float(r["wall_ms"]) for r in csv.DictReader(open(D+n+".frames.csv"))])
    stale=np.zeros(len(fr)); real=np.zeros(len(fr)); fixed=np.zeros(len(fr)); match=tot=0; names={}; other={}
    for i,f in enumerate(fr):
        L=O[f]; base=min(a for a,b,k,v in L if k!="transparency" and k!="fx" and v==-1) if any(v==-1 for *_,v in L) else 0
        start=min(a for a,b,k,v in L if k in("warp humans","shadow raster","occluder raster"))
        sh={v:a for a,b,k,v in L if k=='shade'}
        keep=[]
        for a,b,k,v in L:
            # stale: ends before the frame's first main pass minus 5 ms
            if (k=='transparency' and a<sh.get(v,1e18)) or b<start-5:
                other[k]=other.get(k,0)+1
                if k=="transparency":
                    stale[i]+=b-a; tot+=1
                    if b-a>1:
                        hit=[(h,kk,vv) for h in range(f-25,f) if h in O for aa,bb,kk,vv in O[h] if abs((bb-aa)-(b-a))<2e-3 and kk!="transparency"]
                        names["match" if hit else "none"]=names.get("match" if hit else "none",0)+1
                        for h in {(kk,vv,v) for _,kk,vv in hit}: names[h]=names.get(h,0)+1
            else:
                keep.append((a,b)); 
                if k=="transparency": real[i]+=b-a
        fixed[i]=union(keep)
    ph=lambda x:[round(float(x[(fr>=238)&(fr<270)&(s%8==i)].mean()),2) for i in range(8)]
    print(f"\n{n}: stale transparency intervals {tot} in {(stale>0).sum()} of {len(fr)} frames, all stale by pass {other}\n  >1 ms ones {names}\n  total as reported {q(g)} | without stale {q(fixed)} | real transparency {q(real)}, frames with it {(real>.002).sum()}\n  238-269 per seq%8: reported {ph(g)}\n     without stale {ph(fixed)}\n     wall (cpu+wait) {ph(W)}")
