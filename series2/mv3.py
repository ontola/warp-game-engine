import json,glob,sys,numpy as np
q=lambda a,*p:"/".join(f"{np.percentile(a,x):.2f}" for x in p)
for f in sorted(glob.glob(sys.argv[1]+"*.r?.gpu.jsonl")):
  R=[r for r in map(json.loads,open(f)) if r["kind"]=="frame"]
  P={}
  for i,r in enumerate(R):
    for k,t in r["gpu_pass_ms"]: P.setdefault(k,np.zeros(len(R)))[i]+=t
  Z=np.zeros(len(R)); a=P.get("shadow raster",Z); b=P.get("near shadow raster",Z); c=P.get("static sun raster",Z)
  print(f[:-10],len(R),"frame",q([r["instrumented_gpu_ms"] for r in R],50,95,99,100),"| shadow",q(a,50,95,99),"| near",q(b,50,95,99),"| all sun",q(a+b+c,50,95,99),"redrawn",sum(r["static_sun"]["redrawn"] for r in R))
  if ".r1" in f: print("    ",[(k,round(float(np.median(v)),2)) for k,v in sorted(P.items(),key=lambda x:-np.median(x[1]))[:9]])
