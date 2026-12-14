"""Reproduce the native profile and matched Warp shots. Run at workspace root."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3]
BIN = ROOT / "target/release"
SHOTS = {
    # tick, frames at 30 Hz, height multiplier, shot options
    "wizard": (65, 138, 1, "--bots 1 --seed 7 --portrait"),
    "fight": (262, 156, .83, "--bots 4 --seed 11 --biome 0"),
    "duel": (38, 108, .65, "--bots 2 --seed 11 --spawn gravekeeper"),
    "storm": (382, 102, .85, "--bots 3 --seed 5 --biome 4 --cast lightning,lightning,lightning,fire --cast-at 440"),
}
for i, m in enumerate([10, 101, 16, 26, 12, 20]):
    SHOTS[f"route{i}"] = (8, 63, .95, f"--bots 2 --seed 7 --biome {i} --at {m}")
    SHOTS[f"boss{i}"] = (214, 96, 1.12, f"--bots 4 --seed 3 --biome {i} --at -1")
for el in ["fire", "frost", "lightning", "void"]:
    SHOTS[el] = (18, 66, .64, "--humans 1 --bots 0 --seed 7 --biome 1 --at 101")


def run(*args, env=None):
    subprocess.run(args, cwd=ROOT, check=True, env=env)


def capture(name, folder, env):
    tick, count, zoom, args = SHOTS[name]
    extra = []
    if name in ("fire", "frost", "lightning", "void"):
        extra = ["--lua-at", "45", "--lua",
                 'local p=g:pos(g:wizards()[1]); g:nova(vector.create(p.x,0,p.z-4),3,"' + name + '")']
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        run(BIN / "spellstorm", "shot", "--steady-camera", "--out-dir", temp,
            "--size", "1280x720", "--from", str(tick), "--count", str(count),
            "--every", "2", *args.split(), *extra,
            env={**env, "SPELLSTORM_NO_HUD": "1", "SPELLSTORM_ZOOM": str(zoom)})
        track = (Path(temp) / "camera.json").read_bytes()
        (folder / f"{name}.json").write_bytes(track)
        original = folder.parent / "before" / f"{name}.json"
        if original.exists() and track != original.read_bytes():
            raise ValueError(f"{name} camera mismatch")
        run("ffmpeg", "-v", "error", "-y", "-framerate", "30", "-i", Path(temp) / "%05d.png",
            "-c:v", "libx264", "-threads", "6", "-preset", "veryfast", "-crf", "12",
            "-pix_fmt", "yuv420p", folder / f"{name}.mp4")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="output root with before/ and after/")
    parser.add_argument("version", choices=["before", "after"])
    parser.add_argument("shots", nargs="*", help="bench, shot names or all")
    opts = parser.parse_args()
    folder = opts.folder.resolve() / opts.version
    folder.mkdir(parents=True, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("SPELLSTORM_", "KERN_", "WARP_"))}
    for name in (["bench", *SHOTS] if "all" in opts.shots else opts.shots):
        print(name, flush=True)
        if name != "bench":
            capture(name, folder, env)
            continue
        for rep in range(3):
            for tier in (["low", "ultra"] if rep % 2 == 0 else ["ultra", "low"]):
                flag = str(int(tier == "low"))
                path = folder / f"{tier}{rep}.json"
                run(BIN / "examples/spellstorm_bench", path, env={**env,
                    "SPELLSTORM_LITE": flag, "SPELLSTORM_FORWARD": flag})
                for scene in json.loads(path.read_text()):
                    if scene["gpu_samples"] != scene["frames"] or scene["errors"] or scene["dropped"]:
                        raise ValueError(f"Incomplete GPU profile in {path}")


if __name__ == "__main__":
    main()
