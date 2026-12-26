#!/usr/bin/env python3
"""One cut of a Luau game's store clip: replay one of its check scripts and
capture every other tick from the moment of one of its pictures.

Run from the game folder, as `gamenight-publish.py clip` does:

    python3 ../../engine/tools/capture_store_cut.py CUT DIR WIDTH HEIGHT FRAMES

A cut in preview.json names `script` (in scripts/), `at` (the picture it starts
at), `lead` (how many ticks earlier) and optionally `players`. All cuts of one
script are rendered in one run and kept beside DIR for the other cuts.
"""
import hashlib
import json
import pathlib
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]


def rewind(steps: list[dict], ticks: int) -> None:
    """Take `ticks` off the waiting steps at the end of `steps`."""
    for step in reversed(steps):
        if ticks <= 0:
            return
        if "ticks" in step:
            cut = min(ticks, step["ticks"] - 1)
            step["ticks"] -= cut
            ticks -= cut


def script_for(source: list[dict], cuts: list[dict]) -> list[dict]:
    wanted = {cut["at"]: cut for cut in cuts}
    steps = []
    for step in source:
        step = dict(step)
        cut = wanted.pop(step.pop("capture", None), None)
        step.pop("audio", None)
        step.pop("bench", None)
        if step:
            steps.append(step)
        if cut:
            rewind(steps, cut.get("lead", 0))
            steps += [{"ticks": 2, "capture": f"{cut['name']}-{i:04d}.png"}
                      for i in range(cut.get("skip", 0) + cut["frames"])]
    if wanted:
        raise SystemExit(f"the script has no picture {', '.join(wanted)}")
    return steps


def main() -> None:
    name, out = sys.argv[1], pathlib.Path(sys.argv[2]).resolve()
    size = [int(sys.argv[3]), int(sys.argv[4])]
    game = pathlib.Path.cwd()
    recipe = game / "preview.json"
    cuts = json.loads(recipe.read_text())["cuts"]
    cut = next(c for c in cuts if c["name"] == name)
    same = [c for c in cuts if c["script"] == cut["script"]]
    key = hashlib.sha256(recipe.read_bytes() + str(size).encode()).hexdigest()[:12]
    cache = out.parent.parent / "cache" / f"{pathlib.Path(cut['script']).stem}-{key}"
    if not (cache / "done").exists():
        cache.mkdir(parents=True, exist_ok=True)
        source = json.loads((game / "scripts" / cut["script"]).read_text())["steps"]
        script = cache / "script.json"
        script.write_text(json.dumps({"size": size, "steps": script_for(source, same)}))
        players = ["--players", str(cut["players"])] if "players" in cut else []
        subprocess.run(["cargo", "run", "--release", "--locked", "-q", "-p", "warp", "--", "script",
                        str(game), str(script), "--out", str(cache), *players],
                       cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
        (cache / "done").touch()
    out.mkdir(parents=True, exist_ok=True)
    for frame in cache.glob(f"{name}-*.png"):
        shutil.copyfile(frame, out / frame.name[len(name) + 1:])


if __name__ == "__main__":
    main()
