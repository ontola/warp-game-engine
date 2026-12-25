import json,numpy as np
from PIL import Image,ImageDraw
D="st/"
F=[q for q in map(json.loads,open(D+"strips.r1.gpu.jsonl")) if q["kind"]=="frame"]; e=[q["static_sun"]["extent_m"] for q in F]; print("extent changes",[(i,e[i-1],e[i]) for i in range(1,600) if e[i]!=e[i-1]])
for v,L in(("strips",[41,88,125,162,203,252,314,382,451,514,561,595]),("whole",[34,47,101,143,147,195,251,257,322,400,433,477,521,544,578,591])):
  for c in("c1","c2"):
    m={}
    for q in map(json.loads,open(D+f"{v}.{c}.cpu.jsonl")):
      if q["kind"]=="cpu_frame" and q["frame_id"]: m[q["frame_id"]]=q["cpu_frame_ms"]-q["sections_ms"].get("diagnostic_wait",0)
    a=np.array([m[i] for i in range(301,901)]); x=[m[i+301]-np.median([m[j] for j in range(i+296,i+307) if j in m and j!=i+301]) for i in L if i+301 in m]
    big=[(i,round(m[i],1)) for i in range(301,901) if m[i]>20]
    print(v,c,"CPU without GPU wait p50/95/99/max",np.percentile(a,[50,95,99,100]).round(2),"start frame extra p50 %.1f max %.1f"%(np.median(x),max(x)),"over 20 ms",big)
I={(v,f):np.asarray(Image.open(D+f"cap-{v}/frame-{f:06d}.png").convert("RGB")).astype(int) for v in("strips","whole") for f in(556,557,558)}
def sh(a,b): d=abs(a-b).max(2); return f">8 {100*(d>8).mean():.2f}% >32 {100*(d>32).mean():.3f}% max {d.max()}",d
for f in(556,557,558): print("strips vs whole",f,sh(I["strips",f],I["whole",f])[0])
for v in("strips","whole"):
  for a in(556,557): print(v,a,"->",a+1,sh(I[v,a],I[v,a+1])[0])
# excess change across a frame pair: where one variant changes and the other does not
def jump(a): 
    d1=abs(I["strips",a+1]-I["strips",a]).max(2); d2=abs(I["whole",a+1]-I["whole",a]).max(2); return d1-d2
for a in(556,557): j=jump(a); print("extra change strips over whole",a,f"{100*(j>16).mean():.3f}%","whole over strips",f"{100*(j<-16).mean():.3f}%")
def crops(name,score,frs):
    k=40; h,w=score.shape; s=score[:h//k*k,:w//k*k].reshape(h//k,k,w//k,k).mean((1,3)); out=[]
    for _ in range(3):
        y,x=np.unravel_index(s.argmax(),s.shape); s[max(0,y-6):y+7,max(0,x-8):x+9]=0; cy,cx=min(max(y*k-120,0),h-280),min(max(x*k-180,0),w-420); row=[I[t][cy:cy+280,cx:cx+420] for t in frs]; out.append(np.hstack(row))
    Image.fromarray(np.vstack(out).astype("uint8")).save(name)
d=sh(I["strips",557],I["whole",557])[1]
crops("st/crops-strips-vs-whole.png",np.clip(d,0,60),[("strips",556),("strips",557),("strips",558),("whole",556),("whole",557),("whole",558)])
