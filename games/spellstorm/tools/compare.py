"""Reproduce the native profile and matched Warp shots. Run at workspace root."""
import argparse
import csv
import json
import os
from pathlib import Path
from statistics import median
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
    # The bots can turn around before reaching the arena from --at -1.
    # Place them just inside the last clearing and spawn the local boss.
    arena = [252, 289, 396, 248, 284, 228][i]
    boss = ["gravekeeper", "abbot", "drowned_king", "crystal_mother", "warden", "pit_lord"][i]
    SHOTS[f"boss{i}"] = (70, 114, 1.23, f"--bots 3 --seed 3 --biome {i} --at {arena} --spawn {boss}")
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
        if folder.name == "after" and track != original.read_bytes():
            raise ValueError(f"{name} camera mismatch")
        run("ffmpeg", "-v", "error", "-y", "-framerate", "30", "-i", Path(temp) / "%05d.png",
            "-c:v", "libx264", "-threads", "6", "-preset", "veryfast", "-crf", "12",
            "-pix_fmt", "yuv420p", folder / f"{name}.mp4")


def compare_profiles(root):
    """Keep the repeat values and reject cross-tier or replay mismatches."""
    rows = []
    reference = {}
    for version in ("before", "after"):
        for tier in ("low", "ultra"):
            runs = [json.loads((root / version / f"{tier}{i}.json").read_text()) for i in range(3)]
            for index, name in enumerate(("chapel", "pit")):
                data = [run[index] for run in runs]
                for s in data:
                    if (s["frames"] != s["gpu_samples"] or s["dropped"] or s["errors"]
                            or s["lite"] != (tier == "low") or s["forward"] != s["lite"]):
                        raise ValueError(f"Incomplete or wrong preset in {version} {tier} {name}")
                    scene = [s[key] for key in ("gpu", "backend", "size", "bots", "biome", "seed",
                                                "warmup", "frames", "digest")]
                    if reference.setdefault(name, scene) != scene:
                        raise ValueError(f"Different scene or world digest in {version} {tier} {name}")
                row = [version, tier, name, data[0]["digest"]]
                for metric in ("wall_ms", "gpu_ms", "slowest_percent_fps"):
                    values = [s[metric]["mean"] if metric == "gpu_ms" else s[metric] for s in data]
                    row.extend(round(v, 3) for v in (median(values), *values))
                rows.append(row)
    with (root / "metingen.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(["version", "tier", "scene", "digest"] + [
            f"{metric}_{i}" for metric in ("frame_ms", "gpu_ms", "slowest_percent_fps")
            for i in ("median", 1, 2, 3)])
        writer.writerows(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="output root with before/ and after/")
    parser.add_argument("version", choices=["before", "after"])
    parser.add_argument("shots", nargs="+", help="bench, shot names or all")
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
        if opts.version == "after":
            compare_profiles(folder.parent)


if __name__ == "__main__":
    main()
