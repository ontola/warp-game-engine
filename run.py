"""Serial headless runs with a GPU state log. python run.py A|B|C [name filter]"""
import subprocess, sys, os, time, threading, json, re, datetime
OUT = os.path.dirname(os.path.abspath(__file__)); WT = r"C:\dev\wt\render-costs"
REL = WT + r"\target\release"; G = "games/"
BUSY = re.compile(r"^(cargo|rustc|link|lld-link|clang|cl|gradle.*|ninja|cmake)(\.exe)?$", re.I)
PLAY = re.compile(r"^(RDR2|vrserver|vrcompositor|VirtualDesktop\.Server|OVRServer_x64|rotorwash|terrain_fly|spellstorm|spaceracer|growing-guns|sideways|warp|game-room|longshot|game_profile|llama-server|cs2|Overwatch|Hearthstone|Wow|HytaleClient)(\.exe)?$", re.I)
def procs():
    r = subprocess.run(["tasklist", "/fo", "csv", "/nh"], capture_output=True, text=True, errors="replace").stdout
    return [(l.split('","')[0].strip('"'), int(l.split('","')[1])) for l in r.splitlines() if '","' in l]
def others(own=None):
    p = procs()
    return [x for x in p if BUSY.match(x[0])], [x for x in p if PLAY.match(x[0]) and x[1] != own]
def runs(group):
    if group == "A":
        exe = REL + r"\examples\game_profile.exe"
        for g in ["warp-theft-auto","downhill-rush","neon-siege","dead-miles","hello-warp","painted-meadow","hexstead"]:
            for p, w, h in [(1,2560,1440),(1,3840,2160),(4,3840,2160)]:
                if g == "painted-meadow" and p == 4: continue
                n = f"A-{g}-{p}p-{h}"
                cmd = [exe, G+g, str(p), str(w), str(h), f"{OUT}\\{n}.json"]
                if g == "warp-theft-auto" and p == 4: cmd.append(G+g+"/profile/four-players.json")
                yield n, cmd
    if group == "B":
        for v in (1, 4):
            yield f"B-growing-guns-{v}v-2160", [REL+r"\growing-guns.exe","bench","--seed","52","--graphics","full","--warp-humans","--frames","300","--size","3840x2160","--views",str(v)]
        for b in ("city","forest"):
            for p in (1, 4):
                n = f"B-spaceracer-{b}-{p}p-2160"
                yield n, [WT+r"\build\spaceracer-native\spaceracer.exe","--demo","--seed","35","--biome",b,"--difficulty","hard","--players",str(p),"--ticks","2400","--bench","360","--warmup","120","--width","3840","--height","2160","--out",f"{OUT}\\{n}.json"]
        for v in (1, 4):
            n = f"B-sideways-{v}v-1440"
            jobs = f"{OUT}\\{n}.toml"
            open(jobs, "w").write(f'[[job]]\nkind = "stage-frame"\nname = "stage"\nseed = 4242\nat = 300\nweather = "clear"\nviews = {v}\nsize = [2560, 1440]\nwarmup = 60\nrepeat = 180\n')
            yield n, [REL+r"\sideways.exe","gpu-run","--jobs",jobs,"--out",f"{OUT}\\{n}"]
        for t in ("trees","no-trees"):
            n = f"B-terrain-fly-{t}-1440"
            yield n, [REL+r"\examples\terrain_fly.exe","--seed","1","--style","swiss","--grass","--at","-400,300,80,2.4,-0.4","--speed","40","--fly","600","--fly-times",f"{OUT}\\{n}.json","--size","2560x1440"] + (["--no-trees"] if t == "no-trees" else [])
    if group == "C":
        for g in ["warp-theft-auto","downhill-rush","neon-siege","hello-warp"]:
            n = f"C-{g}-1440"
            yield n, [REL+r"\warp.exe","costs",G+g,"--size","2560x1440","--samples","100","--json",f"{OUT}\\{n}.json"]
Q = "timestamp,pstate,clocks.gr,clocks.mem,power.draw,utilization.gpu,temperature.gpu,memory.used"
def one(name, cmd, tag):
    busy, play = others()
    waited = 0
    while busy:
        if waited == 0: print("waiting for a build:", busy[:3], flush=True)
        time.sleep(10); waited += 10; busy, play = others()
        if waited > 1500: sys.exit("BLOCKED by build")
    if play: sys.exit(f"STOP, someone else runs {play}")
    env = dict(os.environ, KERN_CPU_SPANS="1")
    log = open(f"{OUT}\\{name}.{tag}.log", "w", encoding="utf-8")
    smi = open(f"{OUT}\\{name}.{tag}.gpu.csv", "w")
    s = subprocess.Popen(["nvidia-smi", "--query-gpu="+Q, "--format=csv,nounits", "-lms", "250"], stdout=smi)
    t = time.time(); p = subprocess.Popen(cmd, cwd=WT, env=env, stdout=log, stderr=subprocess.STDOUT)
    bad = None; builds = False
    while p.poll() is None:
        time.sleep(2); b, pl = others(p.pid)
        builds |= bool(b)
        if pl: bad = pl; p.kill(); break
    p.wait(); s.kill(); log.close(); smi.close()
    print(f"{datetime.datetime.now():%H:%M:%S} {name} {tag} exit {p.returncode} {time.time()-t:.0f}s" + (" BUILD RAN DURING THIS" if builds else ""), flush=True)
    if bad: sys.exit(f"STOPPED: someone else started {bad}")
    return p.returncode == 0 and not builds
if __name__ == "__main__":
    flt = sys.argv[2] if len(sys.argv) > 2 else ""
    for name, cmd in runs(sys.argv[1]):
        if flt not in name: continue
        if not one(name, cmd, "warm"): print("  failed warm:", open(f"{OUT}\\{name}.warm.log", encoding="utf-8", errors="replace").read()[-600:], flush=True)
        for attempt in range(3):
            if one(name, cmd, "run"): break
            print("  retry:", open(f"{OUT}\\{name}.run.log", encoding="utf-8", errors="replace").read()[-400:], flush=True)
