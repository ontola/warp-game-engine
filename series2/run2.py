"""Series 2: alternating variants. python run2.py 1|2|3|4|5 [filter]. Output NAME.VARIANT.rN.json"""
import os, sys
sys.path.insert(0, r"C:\dev\perf\2026-12-24-render-refactor")
import run as R
R.OUT = O = os.path.dirname(os.path.abspath(__file__)); WT, REL, G = R.WT, R.REL, "games/"
GP = REL + r"\examples\game_profile.exe"; SR = WT + r"\build\spaceracer-native\spaceracer.exe"
def sr(b, p, extra=()):
    return lambda o: [SR,"--demo","--seed","35","--biome",b,"--difficulty","hard","--players",str(p),"--ticks","2400","--bench","360","--warmup","120","--width","3840","--height","2160","--out",o+".json",*extra]
def gp(g, p, w, h, tour=None):
    return lambda o: [GP, G+g, str(p), str(w), str(h), o+".json"] + ([tour] if tour else [])
def gg(v): return lambda o: [REL+r"\growing-guns.exe","bench","--seed","52","--graphics","full","--warp-humans","--frames","300","--size","3840x2160","--views",str(v)]
D = {}
T0 = {"KERN_LIGHT_TILES":"0"}
S = {
 "1": [("hexstead-1p-1440", {"default":(gp("hexstead",1,2560,1440),D)}, 2), ("hexstead-1p-2160", {"default":(gp("hexstead",1,3840,2160),D)}, 2)],
 "2": [("donut-4p-2160", {"tiles0":(gp("warp-theft-auto",4,3840,2160,G+"warp-theft-auto/profile/four-players.json"),T0),
        "default":(gp("warp-theft-auto",4,3840,2160,G+"warp-theft-auto/profile/four-players.json"),D),
        "split":(gp("warp-theft-auto",4,3840,2160,G+"warp-theft-auto/profile/four-players.json"),{"KERN_SPLIT_CLASSES":"1"})}, 2),
       ("donut-costs-1440", {k:(lambda o: [REL+r"\warp.exe","costs",G+"warp-theft-auto","--size","2560x1440","--samples","100","--json",o+".json"],e) for k,e in (("tiles0",T0),("default",D),("split",{"KERN_SPLIT_CLASSES":"1"}))}, 1)],
 "3": [(f"gg-{v}v-2160", {"tiles0":(gg(v),T0),"default":(gg(v),D)}, 3) for v in (1,4)],
 "4": [("sr-city-1p", {"default":(sr("city",1),D),"norefl":(sr("city",1,["--profile-no-reflections"]),D),"sssr0":(sr("city",1),{"KERN_SSSR":"0"}),
        "traced0":(sr("city",1),{"KERN_TRACED_REFLECTIONS":"0"}),"split0":(sr("city",1),{"KERN_SPLIT_FULL_SHADE":"0"}),"tiles0":(sr("city",1),T0),"sunlevels4":(sr("city",1),{"KERN_SUN_LEVELS":"4"}),"venue0":(sr("city",1),{"SPACERACER_VENUE":"0"}),"sssr0traced0":(sr("city",1),{"KERN_SSSR":"0","KERN_TRACED_REFLECTIONS":"0"})}, 2)],
 "5": [(f"sr-forest-{p}p", {"default":(sr("forest",p),D),"clipmap0":(sr("forest",p),{"KERN_SUN_CLIPMAP":"0"}),"stagger0":(sr("forest",p),{"KERN_SUN_STAGGER":"0"}),
        "distlod2":(sr("forest",p),{"KERN_SHADOW_DISTANCE_LOD":"2"}),"reach90":(sr("forest",p),{"KERN_SHADOW_REACH":"90"})}, 2) for p in (1,4)],
}
def scr(b, p, extra=()):
    return lambda o: [SR,"--demo","--seed","35","--biome",b,"--difficulty","hard","--players",str(p),"--script",O+r"\sr-moment.json","--out",o,*extra]
S["4b"] = [("sr-city-1p-moment", {"default":(scr("city",1),D),"norefl":(scr("city",1,["--profile-no-reflections"]),D)}, 1),
           ("sr-forest-1p-moment", {"default":(scr("forest",1),D)}, 1)]
B = r"C:\dev\warp-gg\build"
X = O + r"\exp"
def exe(path, b, p=1): return lambda o: [path] + sr(b,p)(o)[1:]
S["4d"] = [(f"sr-{b}-{p}p-ambient", {"default":(sr(b,p),D),"amb0":(exe(X+r"\amb0b\spaceracer.exe",b,p),D)}, 2) for b in ("city","forest") for p in (1,4)] + [
  ("sr-city-1p-moment-amb0", {"amb0":(lambda o: [X+r"\amb0b\spaceracer.exe"]+scr("city",1)(o)[1:],D)}, 1)]
S["4e"] = [(f"sr-{b}-{p}p-nov1", {"nov1":(exe(X+r"\nov1\spaceracer.exe",b,p),D)}, 2) for b,p in (("city",1),("city",4),("forest",1))]
OLD = {"nov16":B+r"\spaceracer-native\spaceracer.prev-1118.exe","dec11":B+r"\spaceracer-native\spaceracer.exe","dec12a":B+r"\spaceracer-thrust\pre-jet.exe",
       "dec12b":B+r"\spaceracer-thrust\spaceracer.exe","dec19":r"C:\dev\wt\sr-build\build\spaceracer-native\spaceracer.exe","dec20":B+r"\spaceracer-1220\spaceracer.exe","now":SR}
def oldrun(exe, b): return lambda o: [exe] + sr(b,1)(o)[1:]
S["4c"] = [(f"sr-{b}-1p-old", {k:(oldrun(e,b),D) for k,e in OLD.items()}, 2) for b in ("city","forest")]
AO0, AO1 = {"KERN_HALF_AO":"0"}, {"KERN_HALF_AO":"1"}; SP = {"KERN_SPLIT_CLASSES":"1"}
TOUR = G+"warp-theft-auto/profile/four-players.json"
def dm(o): return [REL+r"\warp.exe","script",G+"warp-theft-auto",O+r"\donut-moment.json","--out",o]
S["ao"] = [(f"ao-hello-{p}p-2160", {"ao0":(gp("hello-warp",p,3840,2160),AO0),"ao1":(gp("hello-warp",p,3840,2160),AO1)}, 2) for p in (1,4)] + [
  (f"ao-donut-{p}p-2160", {"split-ao0":(gp("warp-theft-auto",p,3840,2160,TOUR if p==4 else None),{**SP,**AO0}),"split-ao1":(gp("warp-theft-auto",p,3840,2160,TOUR if p==4 else None),{**SP,**AO1})}, 2) for p in (1,4)] + [
  (f"ao-gg-{v}v-2160", {"split-ao0":(gg(v),{**SP,**AO0}),"split-ao1":(gg(v),{**SP,**AO1})}, 2) for v in (1,4)] + [
  ("ao-donut-moment", {"plain":(dm,D),"split-ao0":(dm,{**SP,**AO0}),"split-ao1":(dm,{**SP,**AO1})}, 1)]
def dmp(p): return lambda o: [REL+r"\warp.exe","script",G+"warp-theft-auto",O+r"\donut-moment.json","--out",o,"--players",str(p),"--seed","1948"]
def side(v): return lambda o: [REL+r"\sideways.exe","gpu-run","--jobs",rf"C:\dev\perf\2026-12-24-render-refactor\B-sideways-{v}v-1440.toml","--out",o]
def terr(o): return [REL+r"\examples\terrain_fly.exe","--seed","1","--style","swiss","--grass","--at","-400,300,80,2.4,-0.4","--speed","40","--fly","600","--fly-times",o+".json","--fly-shot",o+".png","--size","2560x1440"]
C0, C1 = {"KERN_SPLIT_CLASSES":"0"}, {"KERN_SPLIT_CLASSES":"1"}
def pair(c): return {"cls0":(c,C0),"cls1":(c,C1)}
S["split"] = [(f"sp-donut-{p}p-moment", pair(dmp(p)), 2) for p in (1,4)] + [("sp-gg-4v-2160", pair(gg(4)), 2)] + [(f"sp-sideways-{v}v-1440", pair(side(v)), 2) for v in (1,4)] + [("sp-terrain-1440", pair(terr), 2)]
CS = {"KERN_STATIC_SUN_CACHE":"1","KERN_SUN_CACHE_GUARD_METRES":"48"}
S["4f"] = [("sr-city-1p-light", {"default":(sr("city",1),D),"traceoff":(sr("city",1),{"SPACERACER_LIGHT":"traced_reflections=0"})}, 2)]
S["5"] = [(f"sr-forest-{p}p", {"default":(sr("forest",p),D),"suncache48":(sr("forest",p),CS),"distlod2":(sr("forest",p),{"KERN_SHADOW_DISTANCE_LOD":"2"}),"venue0":(sr("forest",p),{"SPACERACER_VENUE":"0"})}, 2) for p in (1,4)]
NEW = O + r"\exp\sr-eb0b\spaceracer.exe"
S["6"] = [(f"sr2-{b}-{p}p", {"default":(exe(NEW,b,p),D)}, 2) for b in ("city","forest") for p in (1,4)]
GPM = lambda ref: REL + rf"\examples\game_profile-{ref}.exe"
def hx(n,w,h): return lambda o: [GP, X+rf"\{n}\games\hexstead","1",str(w),str(h),o+".json"]
SPAN = {"KERN_CPU_SPANS":"1"}
S["7"] = [(f"hex-1p-{h}", {"main":(hx("hex-main",w,h),SPAN),"night":(hx("hex-hexstead-night-look",w,h),SPAN)}, 2) for w,h in ((2560,1440),(3840,2160))]
def mv(v):
    def c(o):
        for e in (".gpu.jsonl",):
            if os.path.exists(o+e): os.remove(o+e)
        return [REL+r"\sideways.exe","play","--smoke-render","900","--scenario",O+rf"\side-move-{v}v.toml","--gpu-warmup","300","--gpu-profile",o+".gpu.jsonl","--state-out",o+".state.json"]
    return c
C24 = {"KERN_STATIC_SUN_CACHE":"1","KERN_SUN_CACHE_GUARD_METRES":"24"}
S["8"] = [(f"mv-sideways-{v}v-2160", {"default":(mv(v),D),"cache48":(mv(v),CS),"cache24":(mv(v),C24)}, 2) for v in (1,4)]
S["9"] = [(f"sr3-{b}-1p", {"4fc5":(exe(X+r"\sr-4fc5\spaceracer.exe",b,1),D),"main":(exe(X+r"\sr-main\spaceracer.exe",b,1),D)}, 1) for b in ("cell","desert","ocean")]
NOC = {"KERN_STATIC_SUN_CACHE":"0"}
S["10"] = [(f"mv2-sideways-{v}v-2160", {"nocache":(mv(v),NOC),"default":(mv(v),D)}, 2) for v in (1,4)]
S["11"] = [("ao2-donut-4p-2160", {"ao0":(gp("warp-theft-auto",4,3840,2160,TOUR),AO0),"ao1":(gp("warp-theft-auto",4,3840,2160,TOUR),AO1)}, 1), ("ao2-donut-4p-moment", {"ao0":(dmp(4),AO0),"ao1":(dmp(4),AO1)}, 1)]
def mvx(v, x): # moving race with a given exe: OLD = a0b10dba, NEWS = the new head
    def c(o):
        if os.path.exists(o+".gpu.jsonl"): os.remove(o+".gpu.jsonl")
        return [x,"play","--smoke-render","900","--scenario",O+rf"\side-move-{v}v.toml","--gpu-warmup","300","--gpu-profile",o+".gpu.jsonl","--state-out",o+".state.json"]
    return c
RL1 = {"KERN_SUN_REPEAT_LEVELS":"1"}
OLD, NEWS = REL+r"\sideways-a0b10dba.exe", REL+r"\sideways.exe"
S["12"] = [(f"mv3-sideways-{v}v-2160", {"old":(mvx(v,OLD),D),"repeat1":(mvx(v,NEWS),RL1),"default":(mvx(v,NEWS),D)}, 2) for v in (1,4)]
AED = REL+r"\sideways-aed9ac24.exe"
S["13"] = [(f"mv4-sideways-{v}v-2160", {"aed9":(mvx(v,AED),D),"new":(mvx(v,NEWS),D)}, 2) for v in (4,1)]
def go(name, variants, reps):
    def run(v, tag):
        cmd, env = variants[v]; o = f"{O}\\{name}.{v}.{tag}"
        old = {k: os.environ.get(k) for k in env}; os.environ.update(env)
        try: ok = R.one(f"{name}.{v}", cmd(o), tag)
        finally:
            for k, x in old.items():
                if x is None: os.environ.pop(k, None)
                else: os.environ[k] = x
        if not ok: print("  FAILED/dirty:", open(f"{O}\\{name}.{v}.{tag}.log", encoding="utf-8", errors="replace").read()[-500:], flush=True)
        return ok
    for v in variants: run(v, "warm")
    for r in range(1, reps+1):
        for v in variants: run(v, f"r{r}") or run(v, f"r{r}")
if __name__ == "__main__":
    f = sys.argv[2] if len(sys.argv) > 2 else ""
    for s in S[sys.argv[1]]:
        if f in s[0]: go(*s)
