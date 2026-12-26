"""Capture one cut of the store clip (or a still) from a real race of bots.

    python tools/capture_store_cut.py DIR WIDTH HEIGHT FRAMES --landscape autumn --tick 700
        [--weather clear] [--seed 7] [--look RIDER,YAW,DISTANCE,HEIGHT] [--hud]

Writes DIR/f0000.png onward, one frame per two ticks (30 fps). Without
--look the game's own race camera films; with it a camera follows one rider.
Set WARP to a built warp executable to skip cargo. preview.json lists the cuts.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

GAME = Path(__file__).resolve().parents[1]
ROOT = GAME.parents[1]
TICKS_PER_FRAME = 2  # 60 Hz simulation, 30 fps playback
WARMUP = 12  # Frames drawn before the first kept one: temporal filters settle.


def steps(args):
    tick = args.tick - WARMUP * TICKS_PER_FRAME
    if tick < 0 or args.frames < 1: raise ValueError('Leave room for the warm-up and capture at least one frame')
    out = [{'cmd': f'menu weather {args.weather}'}, {'cmd': f'menu landscape {args.landscape}'}, {'cmd': 'menu new round'}]
    if not args.hud: out.append({'cmd': 'lua state.no_hud = true'})
    if args.look:
        rider, yaw, distance, height = args.look.split(',')
        out.append({'cmd': f'lua state.look_cam = {{{int(rider)}, {float(yaw)}, {float(distance)}, {float(height)}}}'})
    out.append({'ticks': tick})
    for _ in range(WARMUP): out += [{'ticks': TICKS_PER_FRAME}, {'bench': 1}]
    for i in range(args.frames): out += [{'ticks': TICKS_PER_FRAME}, {'capture': f'f{i:04d}.png'}]
    return out + [{'expect': '/errors', 'equals': []}]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('dir', type=Path)
    for name in ('width', 'height', 'frames'): p.add_argument(name, type=int)
    p.add_argument('--landscape', required=True)
    p.add_argument('--tick', type=int, required=True)
    p.add_argument('--weather', default='clear')
    p.add_argument('--seed', type=int, default=7)
    p.add_argument('--look')
    p.add_argument('--hud', action='store_true')
    args = p.parse_args()
    args.dir.mkdir(parents=True, exist_ok=True)
    warp = [os.environ['WARP']] if os.environ.get('WARP') else ['cargo', 'run', '--release', '--locked', '-q', '-p', 'warp', '--']
    with tempfile.TemporaryDirectory() as temp:
        script = Path(temp) / 'cut.json'
        script.write_text(json.dumps({'size': [args.width, args.height], 'steps': steps(args)}), encoding='utf-8')
        return subprocess.run([*warp, 'script', str(GAME), str(script), '--out', str(args.dir.resolve()),
                               '--players', '1', '--bots', '3', '--seed', str(args.seed)], cwd=ROOT).returncode


if __name__ == '__main__': sys.exit(main())
