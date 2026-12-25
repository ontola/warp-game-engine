import numpy as np
from PIL import Image,ImageDraw
L=[("base","up-native"),("distance 0.5","gr-distance_scale-0.5"),("distance 0.25","gr-distance_scale-0.25"),("density half","gr-density-0.275"),("size 1.0","gr-size_scale-1.0"),("radius 100 m","gr-radius100"),("360 blades","gr-budget360")]
I={n:Image.open(f"sw/cap/{d}/frame-000850.png").convert("RGB") for n,d in L}
b=np.asarray(I["base"]).astype(int)
for n,_ in L[1:]:
    d=abs(np.asarray(I[n]).astype(int)-b).max(2); q=[(0,0),(0,1),(1,0),(1,1)]
    print(f"{n:14s} >8 {100*(d>8).mean():5.2f}% >32 {100*(d>32).mean():5.2f}% per view >8", [round(100*(d[y*1080:y*1080+1080,x*1920:x*1920+1920]>8).mean(),1) for y,x in q])
W=Image.new("RGB",(1916*2+12,1076*3+24),(255,0,255)); D=ImageDraw.Draw(W)
for i,n in enumerate(["base","distance 0.5","radius 100 m","distance 0.25","density half","size 1.0"]):
    W.paste(I[n].crop((0,0,1916,1076)),(i%2*1928,i//2*1088)); D.text((i%2*1928+30,i//2*1088+20),n,fill=(255,255,0),font_size=60)
W.save("sw/gr-view1.png")
C=[(820,320,1300,590),(1420,420,1900,690)]
W=Image.new("RGB",(960*4+36,540*2+12),(255,0,255)); D=ImageDraw.Draw(W)
for r,c in enumerate(C):
    for i,n in enumerate(["base","distance 0.5","radius 100 m","density half"]):
        W.paste(I[n].crop(c).resize((960,540),Image.NEAREST),(i*972,r*552)); D.text((i*972+15,r*552+10),n,fill=(255,255,0),font_size=40)
W.save("sw/gr-crops-2x.png")
