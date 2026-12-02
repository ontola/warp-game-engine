#!/usr/bin/env python3
"""Spellstorm's AI mix judge (docs/audio-mix-judge.md).

Renders fixed bot-played scenarios offline (`spellstorm audio`), shows Claude
the measurements, the spectrograms and the current mix.json against a
rubric, applies the gain/cooldown/reverb/master changes it asks for (bounded
per round), renders again and asks again, until it says "ship", the rounds
run out or the score stops rising. The best mix that kept every hard bound
is written to OUT/mix.best.json (and to sounds/mix.json with --apply).

  python3 games/spellstorm/tools/mix_judge.py [--rounds 3] [--seconds 20]
      [--out target/mix-judge] [--mix games/spellstorm/sounds/mix.json]
      [--bin target/release/spellstorm] [--apply] [--dry-run] [--fake FILE]

Needs the anthropic package and a Claude API credential in the environment
(ANTHROPIC_API_KEY) unless --dry-run (render and write the prompt only) or
--fake FILE (use that JSON as every verdict: tests the loop offline).
Never run it on a machine where people are playing: it only renders files,
but the release build and renders take the CPU for a minute or two.
"""
import argparse
import base64
import copy
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[3]
GAME = ROOT / "games" / "spellstorm"
MODEL = "claude-opus-5-5"
SCENARIOS = ["calm", "fight", "boss"]
BUSES = ["player", "spells", "enemies", "world", "ui", "ambience"]

# What a sound may be set to, and how far one round may move it.
LIMITS = {
    "db": (-40.0, 20.0, 6.0),
    "cooldown": (0.0, 2.0, 0.3),
    "jitter": (0.0, 0.2, 0.05),
    "reverb": (0.0, 0.6, 0.2),
    "threshold": (-30.0, -3.0, 6.0),
    "ratio": (1.0, 6.0, 1.5),
    "ceiling": (-3.0, -0.3, 1.0),
    "duck_db": (0.0, 15.0, 4.0),
    "duck_threshold": (-40.0, -10.0, 6.0),
}
MASTER_FIELDS = ["db", "threshold", "ratio", "ceiling", "duck_db", "duck_threshold"]
SOUND_FIELDS = ["db", "cooldown", "jitter", "reverb"]

RUBRIC = """You are the mix engineer and judge for Spellstorm, a 1-4 player couch co-op
wizard roguelite seen from above on one shared TV screen. Players shoot element
bolts (fire, frost, water, lightning, earth, air, poison, void and fusions),
cast spells (novas, thrown boulders, thunderbolts), dodge-roll, deflect enemy
bullets with a staff swing, and fight packs of monsters and bosses. All sound
is procedural (Luau synth patches). It is heard on TV speakers in a living
room, often with people talking, so clarity beats subtlety.

You get, per scenario (calm: first steps in a chapel; fight: deep in a level
with packs; boss: the Gravekeeper boss fight), measurements of the master and
of each bus stem, every sound's start rate, and spectrograms (log frequency
60 Hz-16 kHz bottom to top, time left to right, the same colour scale for the
master and the stems of one scenario, 60 dB range: dark is quiet, yellow loud).

Judge the mix by this rubric (score each 1-10):
- loudness: master integrated about -18 LUFS in fight and boss (-20..-15 is
  fine), calm a few LU quieter; short-term max not above -10 LUFS; the limiter
  rarely working; no clipping.
- clarity: the players' own actions (bolts, casts, hurt, wizard down) and
  enemy telegraphs (boss_wind, slam, monster_melee) must cut through. The
  player bus masked share should stay under about 0.5 in a fight; hurt and
  wizard_down must never be buried.
- balance: no bus dominates; spells and enemies are the body of a fight, the
  player bus the focus, world and ui accents, ambience a bed (about 2-10% of
  the energy in calm, under 5% in a fight).
- masking: buses should not pile into the same bands; use masked/masked_by
  and the stems' centre_hz and spectrograms.
- density: nothing machine-guns. A sound starting more than ~8 times a second
  is fatiguing: raise its cooldown or lower its level. Many drops by cooldown
  with few starts can be right (rings of bullets).
- dynamics: big moments (boom, thunder, boss_slam, nova, you_died) should
  stand above the bed of bolts and impacts; LRA about 5-12 LU in a fight.

You may only change numbers in mix.json: master fields (db, threshold, ratio,
ceiling, duck_db, duck_threshold), bus faders (db), and per-sound db,
cooldown, jitter and reverb. One round moves a dB value by at most 6 dB, and
you see the result next round, so prefer a few targeted changes over many.
Do not change what already scores well. Look at the history so you do not
undo an earlier round's change without new evidence. Say "ship" when every
score is 7 or more and nothing important is wrong."""

SCHEMA = {
    "type": "object",
    "properties": {
        "scores": {
            "type": "object",
            "properties": {k: {"type": "integer"} for k in ["loudness", "clarity", "balance", "masking", "density", "dynamics"]},
            "required": ["loudness", "clarity", "balance", "masking", "density", "dynamics"],
            "additionalProperties": False,
        },
        "verdict": {"type": "string", "enum": ["ship", "tweak", "rework"]},
        "summary": {"type": "string"},
        "problems": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {"scenario": {"type": "string"}, "issue": {"type": "string"}, "evidence": {"type": "string"}},
                "required": ["scenario", "issue", "evidence"],
                "additionalProperties": False,
            },
        },
        "changes": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "target": {"type": "string", "enum": ["master", "bus", "sound"]},
                    "name": {"type": "string"},
                    "field": {"type": "string", "enum": sorted(LIMITS)},
                    "value": {"type": "number"},
                    "why": {"type": "string"},
                },
                "required": ["target", "name", "field", "value", "why"],
                "additionalProperties": False,
            },
        },
    },
    "required": ["scores", "verdict", "summary", "problems", "changes"],
    "additionalProperties": False,
}


def dump_mix(mix):
    """mix.json as the repository keeps it: one line per sound."""
    one = lambda v: json.dumps(v, separators=(", ", ": "))
    lines = ["{", f'  "master": {one(mix["master"])},', f'  "buses": {one(mix["buses"])},', '  "sounds": {']
    keys = list(mix["sounds"])
    for i, k in enumerate(keys):
        lines.append(f'    {json.dumps(k)}: {one(mix["sounds"][k])}' + ("," if i + 1 < len(keys) else ""))
    lines += ["  }", "}", ""]
    return "\n".join(lines)


def apply_changes(mix, changes):
    """A copy of mix with the changes, each clamped; returns (mix, notes)."""
    out = copy.deepcopy(mix)
    notes = []
    for c in changes:
        t, name, field, value = c["target"], c["name"], c["field"], float(c["value"])
        lo, hi, step = LIMITS[field]
        if t == "master" and field in MASTER_FIELDS:
            holder, key = out["master"], field
            default = {"db": 0, "threshold": -12, "ratio": 2.5, "ceiling": -1, "duck_db": 6, "duck_threshold": -24}[field]
        elif t == "bus" and field == "db" and name in BUSES:
            holder, key, default = out["buses"], name, 0.0
        elif t == "sound" and field in SOUND_FIELDS and name in out["sounds"]:
            holder, key = out["sounds"][name], field
            default = {"db": 0.0, "cooldown": 0.0, "jitter": 0.0, "reverb": 0.0}[field]
        else:
            notes.append(f"skipped {t} {name}.{field}: not something the judge may change")
            continue
        old = float(holder.get(key, default))
        new = max(lo, min(hi, max(old - step, min(old + step, value))))
        new = round(new, 3)
        if new != value:
            notes.append(f"{t} {name}.{field}: asked {value}, moved to {new} (limit)")
        holder[key] = new
    return out, notes


def render(args, mix_path, out_dir):
    cmd = [args.bin] if args.bin else ["cargo", "run", "-q", "--release", "-p", "spellstorm-app", "--bin", "spellstorm", "--"]
    cmd += ["audio", "--out-dir", str(out_dir), "--mix", str(mix_path), "--seconds", str(args.seconds)]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"render failed:\n{r.stderr[-3000:]}")
    metrics = {s: json.loads((out_dir / s / "metrics.json").read_text()) for s in SCENARIOS}
    bad = [line[len("out of bounds: "):] for line in r.stderr.splitlines() if line.startswith("out of bounds: ")]
    return metrics, bad


def prompt(mix, metrics, bad, history, out_dir):
    content = [{"type": "text", "text": RUBRIC}]
    content.append({"type": "text", "text": "Current mix.json:\n" + dump_mix(mix)})
    if history:
        content.append({"type": "text", "text": "Earlier rounds (scores, then the changes made after them):\n" + json.dumps(history, indent=1)})
    if bad:
        content.append({"type": "text", "text": "HARD BOUNDS BROKEN (fix these first):\n" + "\n".join(bad)})
    for s in SCENARIOS:
        content.append({"type": "text", "text": f"Scenario {s}: metrics\n" + json.dumps(metrics[s], indent=1)})
        for name in ["master"] + BUSES:
            png = out_dir / s / f"{name}.png"
            if png.exists():
                content.append({"type": "text", "text": f"{s} spectrogram: {name}"})
                content.append({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": base64.standard_b64encode(png.read_bytes()).decode()}})
    content.append({"type": "text", "text": "Score the mix, list the problems with their evidence, and give the changes for the next round."})
    return content


def judge(args, content):
    if args.fake:
        return json.loads(pathlib.Path(args.fake).read_text())
    import anthropic  # pip install anthropic

    client = anthropic.Anthropic()
    with client.messages.stream(
        model=MODEL,
        max_tokens=16000,
        thinking={"type": "adaptive"},
        output_config={"effort": "high", "format": {"type": "json_schema", "schema": SCHEMA}},
        messages=[{"role": "user", "content": content}],
    ) as stream:
        msg = stream.get_final_message()
    if msg.stop_reason == "refusal":
        sys.exit("the judge declined this request")
    if msg.stop_reason == "max_tokens":
        sys.exit("the judge ran out of tokens before answering")
    return json.loads(next(b.text for b in msg.content if b.type == "text"))


def total(scores):
    return sum(scores.values())


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--seconds", type=float, default=20.0)
    ap.add_argument("--out", default=str(ROOT / "target" / "mix-judge"))
    ap.add_argument("--mix", default=str(GAME / "sounds" / "mix.json"))
    ap.add_argument("--bin", help="a built spellstorm binary (default: cargo run --release)")
    ap.add_argument("--apply", action="store_true", help="write the best mix to sounds/mix.json")
    ap.add_argument("--dry-run", action="store_true", help="render and write the prompt, no API call")
    ap.add_argument("--fake", help="a JSON verdict to use instead of calling the API")
    args = ap.parse_args()

    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    mix = json.loads(pathlib.Path(args.mix).read_text())
    history, best, report = [], None, ["# Spellstorm mix judge", ""]
    for k in range(args.rounds + 1):
        rd = out / f"round-{k}"
        rd.mkdir(parents=True, exist_ok=True)
        (rd / "mix.json").write_text(dump_mix(mix))
        metrics, bad = render(args, rd / "mix.json", rd)
        content = prompt(mix, metrics, bad, history, rd)
        if args.dry_run:
            (rd / "prompt.json").write_text(json.dumps([c if c["type"] == "text" else {"type": "image", "bytes": len(c["source"]["data"])} for c in content], indent=1))
            print(f"dry run: rendered and wrote {rd / 'prompt.json'} ({sum(c['type'] == 'image' for c in content)} images)")
            return
        v = judge(args, content)
        (rd / "verdict.json").write_text(json.dumps(v, indent=1))
        score = total(v["scores"])
        line = ", ".join(f"{s} {metrics[s]['master']['lufs']} LUFS" for s in SCENARIOS)
        print(f"round {k}: {v['verdict']} {score}/60 {v['scores']} ({line}){' BOUNDS: ' + '; '.join(bad) if bad else ''}")
        report += [f"## Round {k}: {v['verdict']}, {score}/60", "", v["summary"], "", f"Master: {line}.", ""]
        report += [f"- {p['scenario']}: {p['issue']} ({p['evidence']})" for p in v["problems"]]
        if not bad and (best is None or score > best[0]):
            best = (score, copy.deepcopy(mix), k)
        if v["verdict"] == "ship" or not v["changes"] or k == args.rounds:
            break
        if len(history) >= 2 and score <= history[-1]["total"] <= history[-2]["total"]:
            report += ["", "Stopped: the score stopped rising."]
            break
        mix, notes = apply_changes(mix, v["changes"])
        report += ["", "Changes:"] + [f"- {c['target']} {c['name']}.{c['field']} = {c['value']}: {c['why']}" for c in v["changes"]] + [f"- note: {n}" for n in notes] + [""]
        history.append({"round": k, "scores": v["scores"], "total": score, "changes": v["changes"]})
    if best:
        (out / "mix.best.json").write_text(dump_mix(best[1]))
        report += ["", f"Best: round {best[2]} ({best[0]}/60), in mix.best.json."]
        if args.apply:
            pathlib.Path(args.mix).write_text(dump_mix(best[1]))
            report.append(f"Written to {args.mix}.")
    else:
        report += ["", "No round kept every hard bound: nothing to apply."]
    (out / "report.md").write_text("\n".join(report) + "\n")
    print(f"report: {out / 'report.md'}")


if __name__ == "__main__":
    main()
