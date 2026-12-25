import numpy as np
from PIL import Image,ImageDraw
rd=lambda v,f:Image.open(f"fb/cap-{v}/frame-{f:06d}.png").convert("RGB")
I={v:[rd(v,f) for f in range(850,858)] for v in "AB"}
N={v:np.stack([np.asarray(i).astype(np.int16) for i in I[v]]) for v in "AB"}
print("size",I["A"][0].size)
for t in range(8):
    d=abs(N["A"][t]-N["B"][t]).max(2); print(850+t,"A vs B >8 %.2f%% >32 %.2f%%"%(100*(d>8).mean(),100*(d>32).mean()))
R={"whole":(0,0,1916,1076),"far hillside":(820,320,1300,480),"grass behind rail":(1420,500,1900,640),"verge near":(0,480,800,960),"road (control)":(860,820,1100,1000)}
lum=lambda a:a@np.array([.2126,.7152,.0722])
L={v:lum(N[v]) for v in "AB"}
for vi,(ox,oy) in enumerate([(0,0),(1920,0),(0,1080),(1920,1080)]):
  for n,(x0,y0,x1,y1) in R.items():
    o=[]
    for v in "AB":
        a=L[v][:,oy+y0:oy+y1,ox+x0:ox+x1]; d1=abs(np.diff(a,axis=0)); d2=abs(a[2:]-2*a[1:-1]+a[:-2])
        o.append((d1.mean(),100*(d1>16).mean(),d2.mean()))
    a,b=o; print(f"view {vi+1} {n:18s} step mean A {a[0]:5.2f} B {b[0]:5.2f} | step>16 A {a[1]:5.2f}% B {b[1]:5.2f}% | flicker (2nd diff) A {a[2]:5.2f} B {b[2]:5.2f} ({100*(b[2]/a[2]-1):+.0f}%)")
C=[(820,320,1300,590),(1420,420,1900,690),(0,560,480,830)]
W=Image.new("RGB",(960*2+12,552*3),(255,0,255)); D=ImageDraw.Draw(W)
for r,c in enumerate(C):
    for i,v in enumerate("AB"): W.paste(I[v][0].crop(c).resize((960,540),Image.NEAREST),(i*972,r*552)); D.text((i*972+15,r*552+10),{"A":"every blade","B":"fewer far blades"}[v],fill=(255,255,0),font_size=36)
W.save("fb/crops-2x.png")
W=Image.new("RGB",(1928*2,1076),(255,0,255))
for i,v in enumerate("AB"): W.paste(I[v][0].crop((0,0,1916,1076)),(i*1928,0))
W.save("fb/view1.png")
