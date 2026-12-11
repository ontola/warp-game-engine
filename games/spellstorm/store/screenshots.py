#!/usr/bin/env python3
"""Spellstorm's store screenshots, rendered from the game itself (Joep, 11
December 2026: the store had one outdated shot). Each shot is a bot run at
a seed, level and tick, some with a spell cast for the picture. Render on a
GPU (never a cloud software renderer), then publish:

    python3 store/screenshots.py            # writes store/media/screenshots/*.png
    GAMENIGHT_API_TOKEN=gn_pub_... python3 gamenight-publish.py store --media store/media

Run from games/spellstorm. The PNGs are not kept in git; this recipe is.
"""
import os, pathlib, subprocess, sys

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE / "media" / "screenshots"

# name, extra env, shot arguments
SHOTS = [
    ("1-chapel", {}, ["--biome", "0", "--bots", "3", "--seed", "11", "--ticks", "420"]),
    ("2-isles-wave", {}, ["--biome", "2", "--bots", "3", "--seed", "11", "--ticks", "640", "--cast", "water,water,water,lightning", "--cast-at", "600"]),
    ("3-gravekeeper", {"SPELLSTORM_ZOOM": "0.6"}, ["--biome", "0", "--bots", "2", "--seed", "11", "--ticks", "150", "--spawn", "gravekeeper"]),
    ("4-caves-fire", {}, ["--biome", "3", "--bots", "4", "--seed", "7", "--ticks", "520", "--cast", "fire,fire", "--cast-at", "490"]),
    ("5-keep-storm", {}, ["--biome", "4", "--bots", "3", "--seed", "5", "--ticks", "480", "--cast", "lightning,lightning,lightning,fire", "--cast-at", "440"]),
    ("6-pit-bolts", {}, ["--biome", "5", "--bots", "2", "--seed", "3", "--ticks", "480", "--bolts", "poison,fire"]),
]


def main():
    only = set(sys.argv[1:])
    OUT.mkdir(parents=True, exist_ok=True)
    for name, env, args in SHOTS:
        if only and name not in only:
            continue
        out = OUT / f"{name}.png"
        cmd = ["cargo", "run", "--release", "--locked", "-q", "-p", "spellstorm-app", "--", "shot", "--out", str(out), "--size", "1920x1080", *args]
        print(name, " ".join(cmd[7:]), flush=True)
        subprocess.run(cmd, cwd=HERE.parent, env={**os.environ, "SPELLSTORM_NO_HUD": "1", **env}, check=True)
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
