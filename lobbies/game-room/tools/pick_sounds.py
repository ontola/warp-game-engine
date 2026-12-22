#!/usr/bin/env python3
"""The Game Room's recorded sounds: find, choose and build them.

Reuses Spellstorm's sound judge (games/spellstorm/tools/sound_judge.py: a
search over Freesound's CC0 clips, and Gemini listening to the candidates)
with this room's brief (sounds/brief.json).

  pick_sounds.py pick [--only boom,hit]   candidates + ranking into target/room-sounds/picks.json
  pick_sounds.py build                    sounds/choice.json -> sounds/*.ogg, sounds.json, CREDITS.md

choice.json is what ships: key -> up to three clip ids. Nothing is filled in
for a key that is not in it: that action stays silent.
Needs ffmpeg, duckdb (for the index, once) and GEMINI_API_KEY (for pick).
"""
import argparse, json, pathlib, sys

ROOM = pathlib.Path(__file__).resolve().parents[1]
ROOT = ROOM.parents[1]
sys.path.insert(0, str(ROOT / "games" / "spellstorm" / "tools"))
import sound_judge as sj

SOUNDS = ROOM / "sounds"
sj.BRIEF = SOUNDS / "brief.json"
sj.FEEDBACK = SOUNDS / "feedback.json"
sj.PICKS = SOUNDS / "director-picks.json"
sj.OUT = ROOT / "target" / "room-sounds"
CHOICE = SOUNDS / "choice.json"
# A recording that needs more than this to reach -20 LUFS brings its hiss up
# with it (what made Spellstorm's first footsteps bad).
MAX_GAIN = 10.0

_all = sj.candidates


def close_recordings(cat, spec, n=6, extra=(), exclude=()):
    """The judge's candidates, without quiet, far away recordings."""
    out = []
    for r in _all(cat, spec, n * 3, extra, exclude):
        try:
            if sj.norm_gain(sj.prepare(r, spec, False, cat)) <= MAX_GAIN:
                out.append(r)
        except Exception as e:
            print(f"  skip {r['id']}: {e}")
        if len(out) == n:
            break
    return out


sj.candidates = close_recordings


def build():
    cat, brief, choice = sj.catalog(), json.loads(sj.BRIEF.read_text())["sounds"], json.loads(CHOICE.read_text())
    for old in SOUNDS.glob("*.ogg"):
        old.unlink()
    manifest, credits = {}, []
    for key, ids in sorted(choice.items()):
        for n, sid in enumerate(ids[:3]):
            row, name = cat[sid], f"{key}-{n + 1}.ogg"
            tmp = sj.prepare(row, brief[key], False, cat)
            at = brief[key].get("fade_from")
            fade = ["-af", f"afade=t=out:st={at}:d={brief[key]['len'][1] * 1.25 - at:.3f}:curve=qsin"] if at else []
            sj.ffmpeg("-i", str(tmp), *fade, "-c:a", "libvorbis", "-q:a", "5", str(SOUNDS / name))
            manifest.setdefault(key, []).append({"file": name, "gain_db": sj.norm_gain(tmp), "source": sid})
            credits.append(f"- `{name}`: \"{row['title']}\" by {row['user']} ({sj.page_url(row)}), CC0 1.0")
    (SOUNDS / "sounds.json").write_text(json.dumps(manifest, indent=1) + "\n")
    (SOUNDS / "CREDITS.md").write_text("# Game Room sounds\n\nRecordings from Freesound, all CC0 1.0 (no attribution required, listed with thanks). Made by tools/pick_sounds.py.\n\n" + "\n".join(credits) + "\n")
    print(f"{len(credits)} files, {sum(p.stat().st_size for p in SOUNDS.glob('*.ogg')) // 1024} KB")


if __name__ == "__main__":
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("what", choices=["pick", "build"])
    a.add_argument("--only", default="")
    a.add_argument("--model")
    o = a.parse_args()
    if o.what == "build":
        build()
    else:
        keys = [k for k in json.loads(sj.BRIEF.read_text())["sounds"] if not o.only or k in o.only.split(",")]
        sj.pick(sj.Judge(o.model), keys)
