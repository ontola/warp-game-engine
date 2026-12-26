#!/usr/bin/env python3
"""One cut of the store clip (../preview.json): replay a check script up to one of
its pictures, then capture every other tick from there.

    python3 capture_store_cut.py CUT DIR WIDTH HEIGHT FRAMES
"""
import json
import pathlib
import subprocess
import sys

from PIL import Image

HERE = pathlib.Path(__file__).resolve().parent
GAME = HERE.parent
# cut: script, the picture it starts near, ticks before that picture, inputs, crop as
# (left, top, size) in parts of the frame. The crop takes a cinematic's black bars,
# title card and skip hint off.
BARS = (0.13, 0.13, 0.74)
CUTS = {
    "getaway": ("mission-shots.json", "bank-3-launch.png", 40, {}, BARS),
    "chase": ("harbor-run.json", "drive.png", 70, {"mv": [0, 1]}, None),
    "flight": ("harbor-run.json", "flight.png", 0, {"mv": [0, 1]}, None),
    "takedown": ("mission-shots.json", "takedown-2-out.png", 50, {}, BARS),
    "air": ("mission-shots.json", "air-1-crane.png", 30, {}, (0.34, 0.13, 0.62)),
}


def steps_for(cut: str, frames: int) -> list[dict]:
    script, marker, lead, inputs, _ = CUTS[cut]
    steps = []
    for step in json.loads((HERE / script).read_text())["steps"]:
        step = dict(step)
        found = step.pop("capture", None) == marker
        step.pop("audio", None)
        step.pop("bench", None)
        if found:
            step["ticks"] = max(1, step["ticks"] - lead)
        if step:
            steps.append(step)
        if found:
            return steps + [{**inputs, "ticks": 2, "capture": f"{i:04d}.png"} for i in range(frames)]
    raise SystemExit(f"{script} has no picture {marker}")


def main() -> None:
    cut, out = sys.argv[1], pathlib.Path(sys.argv[2]).resolve()
    width, height, frames = (int(a) for a in sys.argv[3:6])
    out.mkdir(parents=True, exist_ok=True)
    script = out.parent / f"{cut}.json"
    script.write_text(json.dumps({"size": [width, height], "steps": steps_for(cut, frames)}))
    subprocess.run(["cargo", "run", "--release", "--locked", "-q", "-p", "warp", "--", "script",
                    str(GAME), str(script), "--out", str(out)], cwd=GAME.parent.parent, check=True,
                   stdout=subprocess.DEVNULL)
    if CUTS[cut][4]:
        left, top, size = CUTS[cut][4]
        box = [round(v) for v in (width * left, height * top, width * (left + size), height * (top + size))]
        for path in sorted(out.glob("*.png")):
            Image.open(path).convert("RGB").crop(box).resize((width, height), Image.LANCZOS).save(path)


if __name__ == "__main__":
    main()
