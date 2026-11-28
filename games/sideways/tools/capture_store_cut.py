"""Capture one store cut through Sideways' fixed-tick native race renderer."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

TICKS_PER_FRAME = 4  # 120 Hz simulation, 30 fps playback
WARMUP = 8
CROP = {
    "red": "crop=iw/2:ih/2:0:0",
    "blue": "crop=iw/2:ih/2:iw/2:0",
    "yellow": "crop=iw/2:ih/2:0:ih/2",
}


def render_cut(out, width, height, frames, seed, tick, views, camera):
    game = Path(__file__).resolve().parents[1]
    if min(width, height, frames) < 1 or tick < WARMUP * TICKS_PER_FRAME:
        raise ValueError("The cut requires positive dimensions, frames and room to warm up.")
    if camera != "all" and views != 4:
        raise ValueError("A cropped player camera requires the four-player layout.")
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as temp:
        scratch = Path(temp).resolve()
        first = WARMUP + 1
        total = WARMUP + frames
        config = scratch / "scenario.toml"
        config.write_text(
            f'name = "store-cut"\nticks_per_frame = {TICKS_PER_FRAME}\n'
            f'capture_frames = {list(range(first, total + 1))}\n'
            '[capture]\nformat = "png"\nmax_width = 0\n'
            f'[scene]\nseed = {seed}\nkm = 3.0\nviews = {views}\n'
            f'size = "{2 * width}x{2 * height}"\nweather = "clear"\n'
            'upscale = "native"\nhud = true\n[[sections]]\nname = "race"\n'
            f'start_tick = {tick - WARMUP*TICKS_PER_FRAME}\nframes = {total}\n'
            f'warmup = {WARMUP}\nsun = "afternoon"\natmosphere = "clear"\n',
            encoding="utf-8",
        )
        subprocess.run(
            ["cargo", "run", "--locked", "--release", "-q", "-p", "cli", "--bin",
             "sideways", "--", "play", "--autoplay", "--sound", "off", "--scenario",
             str(config), "--scenario-output", str(scratch), "--smoke-render", str(total),
             "--frame-profile", str(scratch / "profile.jsonl")],
            cwd=game, env={**os.environ, "SIDEWAYS_GAME_ROOT": str(game)}, check=True,
        )
        for i in range(frames):
            metadata = json.loads((scratch / f"frame-{first+i:06d}.json").read_text())
            if metadata["race_frame"] != tick + i * TICKS_PER_FRAME:
                raise RuntimeError(f"Race advanced to the wrong tick in frame {i}.")
        filters = [CROP[camera]] if camera in CROP else []
        filters.extend([f"scale={width}:{height}:flags=lanczos", "setsar=1"])
        subprocess.run(
            ["ffmpeg", "-nostdin", "-v", "error", "-framerate", "30", "-start_number",
             str(first), "-i", str(scratch / "frame-%06d.png"), "-vf", ",".join(filters),
             "-frames:v", str(frames), "-start_number", "0", str(out / "%05d.png")],
            check=True,
        )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    for name in ("width", "height", "frames", "seed", "tick"):
        p.add_argument(name, type=int)
    p.add_argument("views", type=int, choices=[2, 4])
    p.add_argument("camera", choices=["all", *CROP])
    render_cut(**vars(p.parse_args()))
