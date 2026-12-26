#!/usr/bin/env python3
"""Which GPU pipelines games share with the Splitscreen Club room.

Runs the Game Room and each game headless with KERN_PIPELINE_LOG on (one JSON
line per shader module and pipeline, render/src/pipeline_log.rs), then prints,
per game: how many distinct pipelines it makes, how many the room already made
(same module text hash, entry point and override constants), how many are its
own and what those cost to create. Then every pipeline label a game makes that
the room never matches, and why: the module text differs, only the constants
differ, or the room never makes that pipeline. With --profile forward also
the graphics tier each renderer chose (the low tier, or why not), every
pipeline create call of the run, and a game's own pipelines split into the
low tier's own, the shade module's and the rest (--compare too).

  python3 engine/tools/shader-share-report.py [--out DIR] [--games a,b] [--ticks N] [--frames N]
      [--profile browser|browser-split|compact|native|forward] [--shade-profiles on|off] [--rust] [--json FILE]
  python3 engine/tools/shader-share-report.py --logs DIR   # report on logs already written
  python3 engine/tools/shader-share-report.py --compare BEFORE_DIR AFTER_DIR   # two runs side by side
      (with each game's own shade-module kernels after the room and earlier games)
  python3 engine/tools/shader-share-report.py --browser build/web [--query split_shade=2] [--games a,b] [--out DIR]
  python3 engine/tools/shader-share-report.py --browser-logs DIR   # report on a browser run already made

--browser takes the report in a real browser instead, in one page session:
engine/tools/play-smoke.cjs opens the Game Room of a built bundle
(build-web.py --warp) in Playwright's Chromium, plays each game and goes
back, and logs every pipeline the page asked the browser for (with the ms
each createXPipelineAsync took to compile) and the engine's own pipeline log
(window.warp.pipeline_log). The report has a row per phase of the run (the
room, each game, the room again after it): what the browser compiled, how
many of those the room or an earlier phase had already asked for (same
module text, entry points and constants: a cache hit), and the compile ms
of the ones that were new. Smoke failures are reported, not fatal.

"Shared with earlier" counts a pipeline as shared when the room or any game
before it in the list made the same key: the browser's shader cache persists,
so the second game a player opens matters too. --shade-profiles sets
KERN_SHADE_PROFILES (feature profiles for the shade constants,
shared-shade-plan.md step 4); left out, each binary's default holds.

Build first: cargo build --release -p warp -p game-room (and -p cli,
-p growing-guns-app, -p spellstorm-app, -p spaceracer-app for --rust).
Without a GPU use lavapipe (VK_ICD_FILENAMES=.../lvp_icd.json). The ms column
is the CPU time of the create calls on this machine's driver: on lavapipe a
software compile, not a GPU's or a browser's. The sharing counts (hash
equality) are exact.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
LUAU_GAMES = ["hello-warp", "volley-trouble", "bubble-buddies", "neon-siege", "neon-trails", "stack-together", "downhill-rush",
              "dead-miles", "warp-theft-auto", "relay-keepers", "bombing-bugs", "pocket-aces",
              "hollowhearth", "hill-town", "painted-meadow"]
# Rust games with a headless shot: (name, binary, arguments; {out} is the image path).
RUST_GAMES = [
    ("sideways", "sideways", ["shot", "{out}", "--size", "640x360", "--frames", "{ticks}"]),
    ("growing-guns", "growing-guns", ["shot", "--out", "{out}", "--views", "2", "--seconds", "2"]),
    ("spellstorm", "spellstorm", ["shot", "--out", "{out}", "--size", "640x360"]),
    ("spaceracer", "spaceracer", ["--shot", "{out}"]),
]
ROOM = "room"
# The renderer's tier line (frame.rs) and why the low tier's shader failed.
TIER_PREFIX = "graphics tier: "
LOW_TIER_OFF = "low tier off: "
# Each profile's renderer switches (renderer-switches.md). forward is the
# low tier (graphics-tiers.md) the way the Android host (Quest, phones)
# runs it: its phone defaults (app/src/android.rs) with KERN_FORWARD=1, so
# a scene the low tier cannot draw falls back to the medium tier those
# defaults make; plus the browser's limits like the other profiles.
PROFILES = {
    # Chrome: the full shade split (a browser's default since 10 December
    # 2026) and KERN_SPLIT_UNLIT (a browser's default).
    "browser": {"KERN_WEBGPU_LIMITS": "browser", "KERN_SPLIT_FULL_SHADE": "2", "KERN_SPLIT_UNLIT": "1"},
    # Chrome with the full shade as one kernel (?split_shade=0).
    "browser-one": {"KERN_WEBGPU_LIMITS": "browser", "KERN_SPLIT_FULL_SHADE": "0"},
    # The browser with feature profiles on the full shade as well.
    "browser-split": {"KERN_WEBGPU_LIMITS": "browser", "KERN_SPLIT_FULL_SHADE": "2", "KERN_SHADE_PROFILES": "1", "KERN_SPLIT_UNLIT": "1",
                      "KERN_SPLIT_GAME_SURFACE": "1", "KERN_SPLIT_CLASSES": "1"},
    "compact": {"KERN_WEBGPU_LIMITS": "browser", "KERN_SPLIT_FULL_SHADE": "0", "KERN_COMPACT_SHADE": "1"},
    "native": {},
    "forward": {"KERN_WEBGPU_LIMITS": "browser", "KERN_SPLIT_FULL_SHADE": "0", "KERN_COMPACT_SHADE": "1",
                "KERN_SPLIT_SHADE": "1", "KERN_RSM": "0", "KERN_PHONE_GI": "1", "KERN_FORWARD": "1"},
}
# Modules made from the same text under another label (frame.rs shade_unlit_cell).
MODULE_FAMILY = {"shade without local lights": "shade", "shade game-free without local lights": "shade game-free"}
# Groups of a game's own pipelines (by module label) the forward profile
# reports apart: the low tier's own modules (forward.rs) and the visibility
# buffer's shade module, which a low-tier renderer should not make at all.
GROUPS = {
    "low tier": {"forward lit", "forward lit game-free", "minimal forward", "forward bloom"},
    "shade module": {"shade", "shade game-free", "shade without local lights", "shade game-free without local lights"},
}
# Pipelines the app shell makes around any renderer (window/HUD/text), not
# the renderer: left out of "renderer made".
SHELL = {"live presentation", "HUD geometry", "glyphon shader"}


def group(p):
    """GROUPS name of a pipeline's module, or "other"."""
    label = p.get("module_label")
    return next((g for g, labels in GROUPS.items() if label in labels), "other")


# The shade module's two texts: the game's own and the game-free one.
SHADE_MODULES = ("shade", "shade game-free")


def shade_kernel(p):
    """A pipeline's entry point if it is made from the shade module (either
    text), marked /unlit when made without local lights; else None."""
    label = p.get("module_label")
    if MODULE_FAMILY.get(label, label) not in SHADE_MODULES:
        return None
    return p.get("entry", "?") + ("/unlit" if label in MODULE_FAMILY else "")


def read_log(path):
    """The lines of one pipeline log (blank and broken lines skipped)."""
    out = []
    for line in Path(path).read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            out.append(json.loads(line))
        except json.JSONDecodeError:
            pass
    return out


def tiers(output):
    """The graphics tiers a run's renderers chose, in order, without repeats; the
    low tier's compile error (first line) appended when there was one."""
    out = []
    for line in output.splitlines():
        line = line.strip()
        at = line.find(TIER_PREFIX)
        if at >= 0:
            tier = line[at + len(TIER_PREFIX):]
        elif line.startswith(LOW_TIER_OFF):
            tier = "low tier off: " + line[len(LOW_TIER_OFF):].split(":")[0]
        else:
            continue
        if tier not in out:
            out.append(tier)
    return " / ".join(out)


def key(p):
    """What a shader cache can reuse: module text, entry and constants per stage."""
    k = (p["kind"], p.get("module"), p.get("entry"), p.get("constants_hash"))
    if p.get("fragment_module") is not None:
        k += (p.get("fragment_module"), p.get("fragment_entry"), p.get("fragment_constants_hash"))
    return k


def pipelines(lines):
    """Distinct pipelines by key, first creation kept, with how often each was made."""
    seen = {}
    for p in lines:
        if p.get("kind") not in ("compute", "render"):
            continue
        k = key(p)
        if k in seen:
            seen[k]["made"] += 1
        else:
            seen[k] = dict(p, made=1)
    return seen


def constants_diff(room, game):
    """The override constants that differ between two pipelines: NAME=room>game."""
    def parse(p):
        both = {}
        for prefix in ("", "fragment_"):
            for kv in (p.get(prefix + "constants") or "").split(","):
                if "=" in kv:
                    k, v = kv.split("=", 1)
                    both[k] = v
        return both
    a, b = parse(room), parse(game)
    return [f"{k}={a.get(k, '-')}>{b.get(k, '-')}" for k in sorted(set(a) | set(b)) if a.get(k) != b.get(k)]


def why(p, room_by_label, room_by_entry):
    """Why a game's pipeline is not in the room: (reason, constants that differ from the room's)."""
    entry = (p["kind"], p.get("module_label"), p.get("entry"), p.get("fragment_entry"))
    family = lambda x: MODULE_FAMILY.get(x.get("module_label"), x.get("module_label"))
    # Same label and module family, and the same entry points: one label can
    # name pipelines of other entries (the broadcast raster is "raster" with
    # fs_broadcast), which the room may never make.
    candidates = [r for r in room_by_label.get(p.get("label"), [])
                  if (family(r) == family(p) or r.get("module") == p.get("module"))
                  and (r.get("entry"), r.get("fragment_entry")) == (p.get("entry"), p.get("fragment_entry"))] or room_by_entry.get(entry)
    if not candidates:
        return "room never makes it", []
    best = min(candidates, key=lambda r: len(constants_diff(r, p)))
    same_module = [r for r in candidates if r.get("module") == p.get("module") and r.get("fragment_module") == p.get("fragment_module")]
    if same_module:
        return "constants differ", constants_diff(min(same_module, key=lambda r: len(constants_diff(r, p))), p)
    diff = constants_diff(best, p)
    return ("module text differs" if not diff else "module text and constants differ"), diff


def analyse(logs):
    """logs: {name: [lines]} with ROOM among them. Returns the report as a dict."""
    room = pipelines(logs.get(ROOM, []))
    room_by_label, room_by_entry = {}, {}
    for r in room.values():
        room_by_label.setdefault(r.get("label"), []).append(r)
        room_by_entry.setdefault((r["kind"], r.get("module_label"), r.get("entry"), r.get("fragment_entry")), []).append(r)
    rows, labels = [], {}
    earlier = set(room)
    for name, lines in logs.items():
        mine = pipelines(lines)
        shared = [p for k, p in mine.items() if k in room]
        own = [p for k, p in mine.items() if k not in room]
        own_earlier = [p for k, p in mine.items() if k not in earlier]
        own_shade = [p for p in own_earlier if shade_kernel(p)]
        earlier |= set(mine)
        groups = {g: [p for p in own if group(p) == g] for g in list(GROUPS) + ["other"]}
        rows.append({
            "game": name,
            "pipelines": len(mine),
            "made": sum(p["made"] for p in mine.values()),
            "renderer_made": sum(p["made"] for p in mine.values() if p.get("module_label") not in SHELL),
            "groups": {g: [len(ps), round(sum(p.get("ms", 0.0) for p in ps), 1)] for g, ps in groups.items()},
            "shared": len(shared),
            "own": len(own),
            "own_ms": round(sum(p.get("ms", 0.0) for p in own), 1),
            "shared_earlier": len(mine) - len(own_earlier),
            "own_earlier": len(own_earlier),
            "own_earlier_ms": round(sum(p.get("ms", 0.0) for p in own_earlier), 1),
            "all_ms": round(sum(p.get("ms", 0.0) for p in mine.values()), 1),
            # Its own shade-module kernels after the room and earlier games.
            "own_shade": sorted(shade_kernel(p) for p in own_shade),
            "own_shade_ms": round(sum(p.get("ms", 0.0) for p in own_shade), 1),
            "modules": len({l.get("module") for l in lines if l.get("kind") == "module"}),
        })
        if name == ROOM:
            continue
        for p in own:
            entry = labels.setdefault(p.get("label") or "(no label)", {"games": {}, "constants": {}, "ms": 0.0, "module_label": p.get("module_label"), "entry": p.get("entry")})
            reason, diff = why(p, room_by_label, room_by_entry)
            entry["games"][name] = reason
            entry["constants"][name] = diff
            entry["ms"] += p.get("ms", 0.0)
    shared_labels = set()
    for name, lines in logs.items():
        if name == ROOM:
            continue
        shared_labels |= {p.get("label") for k, p in pipelines(lines).items() if k in room}
    never = {l: v for l, v in labels.items() if l not in shared_labels}
    return {"rows": rows, "unshared": labels, "never_shared": sorted(never)}


def groups_table(report):
    """The forward profile's table: what a game creates, what it shares with the
    room, and its own pipelines split into the low tier's, the shade module's
    and the rest (count / create ms)."""
    tier = report.get("tiers") or {}
    out = ["| Game | Created (renderer) | Pipelines | Shared with room | Own / ms | Low tier own / ms | Shade module own / ms | Other own / ms | Tier |",
           "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |"]
    cell = lambda c: f"{c[0]} / {c[1]:,.0f}" if c[0] else "0"
    for r in report["rows"]:
        g = r["groups"]
        out.append(f"| {r['game']} | {r['made']} ({r['renderer_made']}) | {r['pipelines']} | {r['shared']} | {cell([r['own'], r['own_ms']])} | "
                   f"{cell(g['low tier'])} | {cell(g['shade module'])} | {cell(g['other'])} | {tier.get(r['game']) or '-'} |")
    return "\n".join(out)


def markdown(report):
    tier = report.get("tiers")
    out = ["| Game | Pipelines | Shared with room | Own | Own create ms | Shared with earlier | Own after earlier | Its ms | All create ms | Modules |" + (" Tier |" if tier else ""),
           "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |" + (" --- |" if tier else "")]
    for r in report["rows"]:
        out.append(f"| {r['game']} | {r['pipelines']} | {r['shared']} | {r['own']} | {r['own_ms']:.0f} | {r['shared_earlier']} | "
                   f"{r['own_earlier']} | {r['own_earlier_ms']:.0f} | {r['all_ms']:.0f} | {r['modules']} |"
                   + (f" {tier.get(r['game']) or '-'} |" if tier else ""))
    if report.get("groups"):
        out += ["", "Created: every pipeline create call of the run (in brackets without the app shell's window, HUD and text "
                "pipelines); pipelines, shared and own count distinct pipelines.", "", groups_table(report)]
    out += ["", "Pipelines a game makes that the room does not (label: module, entry; reason per game):", ""]
    for label, v in sorted(report["unshared"].items(), key=lambda kv: -kv[1]["ms"]):
        reasons = {}
        for game, reason in v["games"].items():
            reasons.setdefault(reason, []).append(game)
        text = "; ".join(f"{reason}: {', '.join(sorted(g))}" for reason, g in sorted(reasons.items()))
        never = " (never shared)" if label in report["never_shared"] else ""
        out.append(f"- `{label}` ({v['module_label']}, {v['entry']}){never}, {v['ms']:.0f} ms summed: {text}")
        diffs = {}
        for game, diff in v["constants"].items():
            if diff:
                diffs.setdefault(" ".join(diff), []).append(game)
        for diff, games in sorted(diffs.items()):
            out.append(f"  - constants (room>game) {diff}: {', '.join(sorted(games))}")
    return "\n".join(out)


def compare(before, after, groups=False):
    """Two reports side by side per game: before -> after. With groups (the
    forward profile) also the create calls and the own pipelines per group."""
    rows_b = {r["game"]: r for r in before["rows"]}
    if groups:
        out = ["| Game | Created (renderer) | Pipelines | Shared with room | Own / ms | Low tier own / ms | Shade module own / ms | Other own / ms |",
               "| --- | --- | --- | --- | --- | --- | --- | --- |"]
    else:
        out = ["| Game | Shared with room | Own | Own create ms | Shared with earlier | Own after earlier | Its ms | Own shade kernels | Their ms |",
               "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    for r in after["rows"]:
        b = rows_b.get(r["game"])
        if b is None:
            continue
        cell = lambda k, f="{}": f"{f.format(b[k])} > {f.format(r[k])}"
        if groups:
            pair = lambda c: f"{c[0]} / {c[1]:,.0f}" if c[0] else "0"
            g = lambda name: f"{pair(b['groups'][name])} > {pair(r['groups'][name])}"
            out.append(f"| {r['game']} | {b['made']} ({b['renderer_made']}) > {r['made']} ({r['renderer_made']}) | {cell('pipelines')} | {cell('shared')} | "
                       f"{pair([b['own'], b['own_ms']])} > {pair([r['own'], r['own_ms']])} | {g('low tier')} | {g('shade module')} | {g('other')} |")
            continue
        out.append(f"| {r['game']} | {cell('shared')} of {b['pipelines']} > {r['pipelines']} | {cell('own')} | {cell('own_ms', '{:.0f}')} | "
                   f"{cell('shared_earlier')} | {cell('own_earlier')} | {cell('own_earlier_ms', '{:.0f}')} | "
                   f"{kernels(b)} > {kernels(r)} | {cell('own_shade_ms', '{:.0f}')} |")
    return "\n".join(out)


def kernels(row):
    """A row's own shade-module kernels after earlier, for a table cell."""
    return ", ".join(row.get("own_shade", [])) or "none"


def script_steps(ticks, frames):
    """The Luau games' headless script: TICKS ticks, FRAMES frames drawn, then the frame."""
    steps = [{"ticks": ticks}] + ([{"bench": frames}] if frames > 0 else []) + [{"capture": "frame.png"}]
    return {"size": [640, 360], "steps": steps}


def ordered_logs(folder):
    """The NAME.jsonl logs in a folder, the room first, then the games in report order."""
    logs = {p.stem: read_log(p) for p in sorted(Path(folder).glob("*.jsonl"))}
    order = [ROOM] + LUAU_GAMES + [g for g, _, _ in RUST_GAMES]
    return {n: logs[n] for n in order if n in logs} | {n: v for n, v in logs.items() if n not in order}


def run(name, command, log, env, cwd):
    """Run one game with the pipeline log on: True when it wrote a log. Its
    output goes to LOG with .out for the suffix (the tier lines)."""
    log.unlink(missing_ok=True)
    started = time.time()
    try:
        result = subprocess.run(command, cwd=cwd, env=dict(env, KERN_PIPELINE_LOG=str(log)),
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    except FileNotFoundError:
        print(f"{name}: no {command[0]} (build it first), skipped", file=sys.stderr)
        return False
    seconds = time.time() - started
    log.with_suffix(".out").write_text(result.stdout, encoding="utf-8")
    ok = result.returncode == 0 and log.exists()
    print(f"{name}: {'ok' if ok else 'FAILED (exit %d)' % result.returncode} in {seconds:.0f} s", file=sys.stderr)
    if not ok:
        print("\n".join(result.stdout.splitlines()[-15:]), file=sys.stderr)
    return log.exists()


def browser_key(p):
    """A browser-side pipeline (play-smoke --pipelines): module text hash,
    entry point and constants per stage; the module label is left out."""
    def stage(st):
        if not st:
            return None
        return ((st.get("m") or "").rsplit("#", 1)[-1], st.get("e"), json.dumps(st.get("c") or {}, sort_keys=True))
    return (p["k"].replace("Async", ""), stage(p.get("c")), stage(p.get("v")), stage(p.get("f")))


def browser_label(p):
    st = p.get("c") or p.get("f") or p.get("v") or {}
    return f"{p.get('l') or '(no label)'} ({st.get('e', '')})"


def phases_in_order(*lists):
    order = []
    for lines in lists:
        for p in lines:
            if p.get("phase", p.get("at")) not in order:
                order.append(p.get("phase", p.get("at")))
    return order


def page_lines(text):
    """From play-smoke's output: per game folder (the room as ROOM) the
    engine's own lines "N pipelines compiled in X ms" (the parallel compile
    of a game made ahead, wall clock) and "ready X ms after Play"."""
    import re
    out = {}
    for line in text.splitlines():
        m = re.match(r"^[0-9.]+ (.+?): (\d+) pipelines compiled in (\d+) ms", line)
        if m:
            name = ROOM if m.group(1) == "Splitscreen Club" else m.group(1)
            out.setdefault(name, {}).setdefault("compiled", f"{m.group(2)} in {int(m.group(3)):,}")
        m = re.match(r"^[0-9.]+ (.+?): ready (\d+) ms after Play", line)
        if m:
            out.setdefault(m.group(1), {}).setdefault("ready", int(m.group(2)))
    return out


def browser_analyse(pipes, engine, smoke, page=None):
    """Rows per phase from the browser's pipelines (pipes), the engine's log
    (engine) and the smoke report (first frames)."""
    # The engine's log is taken at every phase change; async pipelines come later.
    order = phases_in_order(engine, pipes)
    if ROOM in order:
        order.remove(ROOM)
        order.insert(0, ROOM)
    first = {}
    for r in (smoke or {}).get("results", []):
        detail = r.get("detail") or ""
        at = detail.find("first frame after ")
        first[r["name"]] = detail[at + 18:].split(" ")[0] if at >= 0 else ("FAIL" if not r.get("ok") else "")
    by_phase = {ph: [p for p in pipes if p.get("at") == ph and not p.get("error")] for ph in order}
    engine_by_phase = {ph: [l for l in engine if l.get("phase") == ph] for ph in order}
    room_keys = {browser_key(p) for p in by_phase.get(ROOM, [])}
    room_engine = set(pipelines(engine_by_phase.get(ROOM, [])))
    seen, seen_engine, rows = set(), set(), []
    for ph in order:
        mine = {}
        for p in by_phase[ph]:
            k = browser_key(p)
            if k in mine:
                mine[k]["asked"] += 1
                mine[k]["ms"] = max(mine[k].get("ms") or 0, p.get("ms") or 0)
            else:
                mine[k] = dict(p, asked=1)
        own = {k: p for k, p in mine.items() if k not in seen}
        eng = pipelines(engine_by_phase[ph])
        rows.append({
            "phase": ph,
            "asked": sum(p["asked"] for p in mine.values()),
            "pipelines": len(mine),
            "shared_room": sum(1 for k in mine if k in room_keys) if ph != ROOM else len(mine),
            "shared_earlier": len(mine) - len(own),
            "own": len(own),
            "own_ms": sum(p.get("ms") or 0 for p in own.values()),
            "own_max": max([p.get("ms") or 0 for p in own.values()] or [0]),
            "shared_ms": sum(p.get("ms") or 0 for k, p in mine.items() if k not in own),
            "own_list": sorted(((browser_label(p), p.get("ms")) for p in own.values()), key=lambda x: -(x[1] or 0)),
            "engine": len(eng),
            "engine_shared_room": sum(1 for k in eng if k in room_engine) if ph != ROOM else len(eng),
            "engine_own": sum(1 for k in eng if k not in seen_engine),
            "engine_own_list": sorted(f"{p.get('label')} ({p.get('entry') or p.get('fragment_entry')})" for k, p in eng.items() if k not in seen_engine),
            "first_frame_ms": first.get(ph, ""),
            "compiled": (page or {}).get(ph, {}).get("compiled", ""),
            "ready_ms": (page or {}).get(ph, {}).get("ready", ""),
            "errors": [f"{browser_label(p)}: {p['error']}" for p in pipes if p.get("at") == ph and p.get("error")],
        })
        seen |= set(mine)
        seen_engine |= set(eng)
    return rows


def browser_markdown(rows, details=True):
    out = ["| Phase | Engine: pipelines | of them the room's | new to the session | Browser asked (distinct) | already compiled | new | New ones' compile ms (sum / longest) | Compiled ahead (n in ms) | Ready after Play ms | First frame ms |",
           "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for r in rows:
        if not r["pipelines"] and not r["engine"] and r["phase"].startswith(("back", "resume")):
            continue
        out.append(f"| {r['phase']} | {r['engine']} | {r['engine_shared_room']} | {r['engine_own']} | {r['asked']} ({r['pipelines']}) | {r['shared_earlier']} | {r['own']} | "
                   f"{r['own_ms']:,} / {r['own_max']:,} | {r.get('compiled') or '-'} | {r.get('ready_ms') or '-'} | {r['first_frame_ms']} |")
    if details:
        out += ["", "Engine: distinct (module text, entry, constants) keys in the engine's pipeline log; the room's: the room's first phase made the",
                "same key; new: no earlier phase did. Browser: what reached createXPipeline(Async) (Warp's memo answers an equal",
                "pipeline on the same device without asking); already compiled: an earlier phase asked the same key.",
                "", "New pipelines per phase, as the browser got them (label (entry) compile ms; no ms: a plain create, compiled at first use):", ""]
        for r in rows:
            if r["phase"] == ROOM or not r["own_list"]:
                continue
            out.append(f"- {r['phase']}: " + ", ".join(f"{l} {ms if ms is not None else '-'}" for l, ms in r["own_list"]))
        errors = [e for r in rows for e in r["errors"]]
        if errors:
            out += ["", "Pipelines the browser rejected:", ""] + [f"- {e}" for e in errors]
    return "\n".join(out)


def browser_run(web, folder, query, games, timeout, offline=False):
    """play-smoke.cjs over WEB with both pipeline logs into FOLDER."""
    folder.mkdir(parents=True, exist_ok=True)
    command = ["node", str(ROOT / "engine/tools/play-smoke.cjs"), str(web), "--pipelines", str(folder / "pipes.jsonl"),
               "--pipeline-log", str(folder / "engine.jsonl"), "--report", str(folder / "smoke.json"), "--shots", str(folder / "shots"),
               "--shaders", str(folder / "wgsl")] + (["--offline"] if offline else [])
    if query:
        command += ["--query", query]
    if games:
        command += ["--games", games]
    if timeout:
        command += ["--game-timeout", str(timeout)]
    if not os.environ.get("DISPLAY") and sys.platform.startswith("linux"):
        command = ["xvfb-run", "-a", "-s", "-screen 0 1280x800x24"] + command
    print("running " + " ".join(command), file=sys.stderr)
    with open(folder / "smoke.out", "w", encoding="utf-8") as out:
        code = subprocess.run(command, cwd=ROOT, stdout=out, stderr=subprocess.STDOUT).returncode
    print(f"play-smoke.cjs exit {code} (output in {folder / 'smoke.out'})", file=sys.stderr)


def browser_report(folder):
    folder = Path(folder)
    pipes = read_log(folder / "pipes.jsonl") if (folder / "pipes.jsonl").exists() else []
    engine = read_log(folder / "engine.jsonl") if (folder / "engine.jsonl").exists() else []
    smoke = json.loads((folder / "smoke.json").read_text()) if (folder / "smoke.json").exists() else None
    page = page_lines((folder / "smoke.out").read_text(errors="replace")) if (folder / "smoke.out").exists() else {}
    rows = browser_analyse(pipes, engine, smoke, page)
    text = browser_markdown(rows)
    if smoke:
        text += "\n\nSmoke test: " + ", ".join(f"{r['name']} {'ok' if r['ok'] else 'FAIL'}" for r in smoke["results"])
        text += "".join(f"\n- FAIL {r['name']}: {r['detail'][:400]}" for r in smoke["results"] if not r["ok"])
    return rows, text


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--out", default=str(ROOT / "build" / "shader-share"), help="folder for the logs and frames")
    ap.add_argument("--logs", help="only report on the NAME.jsonl logs in this folder (room.jsonl is the room)")
    ap.add_argument("--games", help="comma-separated Luau (and with --rust, Rust) games; default all")
    ap.add_argument("--ticks", type=int, default=120, help="ticks before the frame is taken")
    ap.add_argument("--frames", type=int, default=0,
                    help="frames drawn (a script bench) before the Luau games' frame is taken, so pipelines a renderer "
                         "makes on a thread after its first frame (the shade without local lights) are in the log; "
                         "a browser makes those in place (Renderer::warm_later_pipelines)")
    ap.add_argument("--profile", choices=sorted(PROFILES), default="browser",
                    help="browser (default): KERN_WEBGPU_LIMITS=browser, KERN_SPLIT_FULL_SHADE=2 and KERN_SPLIT_UNLIT=1, as Chrome "
                         "makes its renderers once the room's full lighting is in; browser-one: the full shade as one kernel "
                         "(?split_shade=0 there); browser-split: browser plus feature profiles (KERN_SHADE_PROFILES=1); "
                         "compact: browser plus "
                         "KERN_COMPACT_SHADE=1 (Firefox, and the room's first renderer); native: the native defaults; "
                         "forward: the low tier (KERN_FORWARD=1) with the Android host's phone defaults "
                         "(compact and split shade, no RSM, phone GI) for scenes it cannot draw")
    ap.add_argument("--rust", action="store_true", help="also the Rust games that have a headless shot")
    ap.add_argument("--target", default=str(ROOT / "target" / "release"), help="where the binaries are")
    ap.add_argument("--json", help="also write the report as JSON here")
    ap.add_argument("--shade-profiles", choices=["on", "off"], help="KERN_SHADE_PROFILES=1 or 0 (default: the binary's own default)")
    ap.add_argument("--compare", nargs=2, metavar=("BEFORE", "AFTER"), help="compare the logs of two runs (folders)")
    ap.add_argument("--browser", metavar="WEB", help="take the report in Chromium over this bundle (build/web) with play-smoke.cjs")
    ap.add_argument("--browser-logs", metavar="DIR", help="report on a --browser run already made (its --out folder)")
    ap.add_argument("--query", help="with --browser: extra page query, such as split_shade=2")
    ap.add_argument("--offline", action="store_true", help="with --browser: answer requests to other hosts (Sentry) locally (play-smoke --offline)")
    ap.add_argument("--game-timeout", type=int, help="with --browser: seconds for each game's first frame (play-smoke default 300)")
    args = ap.parse_args()

    if args.browser or args.browser_logs:
        folder = Path(args.browser_logs or (args.out if args.out != str(ROOT / "build" / "shader-share") else ROOT / "build" / "shader-share-browser"))
        if args.browser:
            browser_run(Path(args.browser), folder, args.query, args.games, args.game_timeout, args.offline)
        rows, text = browser_report(folder)
        print(text)
        if args.json:
            Path(args.json).write_text(json.dumps(rows, indent=1))
        return
    if args.compare:
        before, after = (ordered_logs(d) for d in args.compare)
        if ROOM not in before or ROOM not in after:
            sys.exit("no room log in one of the folders")
        print(compare(analyse(before), analyse(after), groups=args.profile == "forward"))
        return
    if args.logs:
        logs = ordered_logs(args.logs)
    else:
        out = Path(args.out)
        out.mkdir(parents=True, exist_ok=True)
        env = dict(os.environ)
        env.setdefault("KERN_ADAPTER", "software")
        # Cold compiles: no Warp pipeline cache, no Mesa shader cache (lavapipe).
        env.update(KERN_PIPELINE_CACHE="0", MESA_SHADER_CACHE_DISABLE="true")
        for switches in PROFILES.values():
            for name in switches:
                env.pop(name, None)
        env.pop("KERN_SHADE_PROFILES", None)
        env.update(PROFILES[args.profile])
        if args.shade_profiles:
            env["KERN_SHADE_PROFILES"] = "1" if args.shade_profiles == "on" else "0"
        target = Path(args.target)
        exe = ".exe" if os.name == "nt" else ""
        wanted = set(args.games.split(",")) if args.games else None
        logs = {}
        if run(ROOM, [str(target / f"game-room{exe}"), "live-shot", "--out", str(out / "room.png"), "--ticks", str(args.ticks)],
               out / "room.jsonl", env, ROOT):
            logs[ROOM] = read_log(out / "room.jsonl")
        script = out / "script.json"
        script.write_text(json.dumps(script_steps(args.ticks, args.frames)))
        for game in LUAU_GAMES:
            if wanted and game not in wanted:
                continue
            if run(game, [str(target / f"warp{exe}"), "script", str(ROOT / "games" / game), str(script), "--out", str(out / game)],
                   out / f"{game}.jsonl", env, ROOT):
                logs[game] = read_log(out / f"{game}.jsonl")
        if args.rust:
            for game, binary, arguments in RUST_GAMES:
                if wanted and game not in wanted:
                    continue
                path = target / f"{binary}{exe}"
                if not path.exists():
                    print(f"{game}: no {path}, skipped", file=sys.stderr)
                    continue
                command = [str(path)] + [a.format(out=out / f"{game}.png", ticks=args.ticks) for a in arguments]
                if run(game, command, out / f"{game}.jsonl", env, ROOT):
                    logs[game] = read_log(out / f"{game}.jsonl")
    if ROOM not in logs:
        sys.exit("no room log: every game would count as unshared")
    ordered = {ROOM: logs.pop(ROOM), **logs}
    report = analyse(ordered)
    report["groups"] = args.profile == "forward"
    folder = Path(args.logs) if args.logs else Path(args.out)
    chosen = {name: tiers((folder / f"{name}.out").read_text(encoding="utf-8", errors="replace"))
              for name in ordered if (folder / f"{name}.out").exists()}
    if any(chosen.values()):
        report["tiers"] = chosen
    print(markdown(report))
    if args.json:
        Path(args.json).write_text(json.dumps(report, indent=1))


if __name__ == "__main__":
    main()
