# Replays saved 4-view 4K GPU times through a copy of games/sideways/app/src/adaptive_quality.rs (main, 25 Dec).
# MODEL, not a measurement: pixel passes scale with resolution squared, meadow with reach^GD * count; the rest is fixed.
import json,sys,math,numpy as np
LADDER=[(1,1,1),(.9,1,1),(.85,.7,1),(.8,.5,.9),(.8,.35,.8),(.8,.25,.65),(.8,.18,.5),(.8,.12,.3),(.75,.1,.1),(.7,.1,0),(.6,.1,0),(.5,.1,0)]
PIX=("shade","tonemap","taa","bloom","sssr","reflection","motion","transparency","occlusion pyramid","visibility")
class Q:
    def __init__(s,fps): s.t=1000/fps; s.l=0; s.a=[]; s.ch=-9e9; s.calm=None; s.up=3000; s.pr=None
    def step(s,by,now):
        n=min(max(s.l+by,0),11)
        if n==s.l: return False
        s.l=n; s.ch=now; s.calm=None; s.a=[]; return True
    def frame(s,dt,now):
        if now-s.ch<600: s.a=[]; return False
        if len(s.a)==24: s.a.pop(0)
        s.a.append(dt)
        if len(s.a)<12: return False
        m=sorted(s.a)[len(s.a)//2]
        if m>s.t*1.12:
            s.calm=None; p=s.pr; s.pr=None
            if p is not None and now-p<s.up: s.up=min(s.up*2,40000)
            return s.step(2 if m>s.t*1.6 else 1,now)
        if s.pr is not None and now-s.pr>=s.up: s.pr=None; s.up=3000
        if m<=s.t*1.04:
            if s.calm is None: s.calm=now
            if s.l>0 and now-s.calm>=s.up: s.pr=now; return s.step(-1,now)
        else: s.calm=None
        return False
F=[q for q in map(json.loads,open("sw/new.r2.jsonl")) if q["kind"]=="frame"]
pix=np.array([sum(t for k,t in q["gpu_pass_ms"] if k.startswith(PIX)) for q in F]); mr=np.array([sum(t for k,t in q["gpu_pass_ms"] if k.startswith("meadow")) for q in F]); tot=np.array([q["instrumented_gpu_ms"] for q in F]); fix=tot-pix-mr
print("mean ms: pixel passes %.1f, meadow %.1f, fixed %.1f"%(pix.mean(),mr.mean(),fix.mean()))
def cost(i,l,fl): s,d,c=LADDER[l]; return fix[i]+pix[i]*s*s+mr[i]*max(d,fl)*max(c,fl)
def sim(fps,hz,vrr,fl,secs=120):
    q=Q(fps); now=0; sw=[]; lv=[]; dts=[]
    while now<secs*1000:
        k=now/1000*60; k=k%1198; i=int(k if k<600 else 1198-k); i=min(max(i,0),599)
        g=cost(i,q.l,fl); p=1000/hz
        dt=max(g,1000/min(hz,fps) if False else p) if vrr else p*math.ceil(g/p-1e-6)
        now+=dt; dts.append(dt); lv.append((q.l,dt))
        if q.frame(dt,now): sw.append((round(now/1000,1),q.l))
    d=np.array(dts); w=np.zeros(12)
    for l,x in lv: w[l]+=x
    return sw,w/w.sum(),d
FL=float(sys.argv[1]) if len(sys.argv)>1 else .5
for l in (0,1,3,8,11): c=np.array([cost(i,l,FL) for i in range(600)]); print("rung",l,LADDER[l],"p50 %.1f p95 %.1f  <8.33: %.0f%%  <16.7: %.0f%%"%(np.median(c),np.percentile(c,95),100*(c<8.33).mean(),100*(c<16.67).mean()))
for name,fps,hz,v in (("144 Hz TV, target 120, vsync",120,144,0),("144 Hz TV, target 120, VRR",120,144,1),("120 Hz, target 120, vsync",120,120,0),("60 Hz, target 60, vsync",60,60,0),("144 Hz, SIDEWAYS_FPS_TARGET=60, VRR",60,144,1)):
    sw,w,d=sim(fps,hz,v,FL); print(f"{name}: {len(sw)} switches in 120 s; time per rung "+" ".join(f"{i}:{100*x:.0f}%" for i,x in enumerate(w) if x>.01)+f" | interval p50 {np.median(d):.1f} p95 {np.percentile(d,95):.1f} | first {sw[:8]}")
