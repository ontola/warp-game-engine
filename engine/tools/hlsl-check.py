#!/usr/bin/env python3
"""Compile WGSL modules the way Firefox does on Windows: naga's HLSL output,
then DXC, one entry point at a time. A shader that passes Chrome (Tint) can
still fail here, as the terrain shade pass did on 26 November (an
array<mat2x2<f32>> that DXC has no mul() for: Zen drew no room).

    python3 engine/tools/hlsl-check.py SHADER_DIR [SHADER_DIR ...] [--naga naga] [--dxc dxc] [--report out.json] [--jobs N]

Each SHADER_DIR holds .wgsl files (a module in more than one directory,
byte for byte, is compiled once), as engine/tools/play-smoke.cjs --shaders
writes them: every module the browser host compiled in the room and each
game. naga is naga-cli at the naga version in Cargo.lock (cargo install
naga-cli --version X --locked); dxc is Microsoft's DirectXShaderCompiler
(Linux release). Exits 1 when any module fails.
"""
import argparse
import json
import os
import time
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ENTRY = re.compile(r'@(compute|vertex|fragment)\b[^{;]*?\bfn\s+([A-Za-z_][A-Za-z0-9_]*)', re.S)
PROFILE = {'compute': 'cs', 'vertex': 'vs', 'fragment': 'ps'}


def check(wgsl, tmp, args):
    """One module: naga to HLSL, then DXC per entry point. Returns the result and the DXC timings."""
    sm = args.shader_model.replace('_', '')
    source = wgsl.read_text()
    entries = ENTRY.findall(source)
    work = Path(tempfile.mkdtemp(dir=tmp))
    hlsl = work / (wgsl.stem + '.hlsl')
    run = subprocess.run([args.naga, str(wgsl), str(hlsl), '--shader-model', sm], capture_output=True, text=True)
    if run.returncode != 0 or not hlsl.exists():
        return {'name': wgsl.name, 'ok': False, 'stage': 'naga', 'detail': (run.stderr or run.stdout).strip()[-1500:]}, []
    failures, timings = [], []
    text = hlsl.read_text()
    for stage, name in entries:
        # naga's namer renames some entry points (a trailing digit gets
        # a '_': rsm_filter1 is rsm_filter1_); wgpu passes DXC the new name.
        # Match the definition (a return type, then the name at the
        # start of a line), not a call: 'noise' is an HLSL intrinsic,
        # so naga defines noise_ while noise( appears elsewhere. A
        # name a local variable already took gets a number: canopy_fill's
        # entry point large becomes large_1 (its main has a bool large).
        found = re.search(r'^[A-Za-z_][\w<>]*\s+(' + re.escape(name) + r'(?:_+\d*)?)\s*\(', text, re.M)
        name = found.group(1) if found else name
        # The arguments wgpu-hal's DX12 backend gives DXC (dx12/shader_compilation.rs): HLSL 2018, strict.
        started = time.monotonic()
        out = subprocess.run([args.dxc, '-T', f'{PROFILE[stage]}_{args.shader_model}', '-E', name, '-HV', '2018', '-no-warnings', '-Ges',
                              str(hlsl), '-Fo', str(work / 'out.dxil')],
                             capture_output=True, text=True)
        timings.append((round((time.monotonic() - started) * 1000), f'{wgsl.stem} {name}'))
        if out.returncode != 0:
            failures.append(f'{stage} {name}: ' + (out.stderr or out.stdout).strip()[-1200:])
    return {'name': wgsl.name, 'ok': not failures, 'stage': 'dxc', 'entries': len(entries), 'detail': '\n'.join(failures)}, timings


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('dirs', type=Path, nargs='+')
    parser.add_argument('--naga', default='naga')
    parser.add_argument('--dxc', default='dxc')
    parser.add_argument('--shader-model', default='6_0', help='HLSL shader model (default 6_0)')
    parser.add_argument('--report', type=Path)
    parser.add_argument('--jobs', type=int, default=os.cpu_count() or 1, help='modules compiled at once (default: every core)')
    args = parser.parse_args()
    files, seen = [], set()
    for d in args.dirs:
        for wgsl in sorted(d.glob('*.wgsl')):
            code = wgsl.read_bytes()
            if code not in seen:
                seen.add(code)
                files.append(wgsl)
    if not files:
        sys.exit(f'{" ".join(map(str, args.dirs))}: no .wgsl files')
    # How long DXC takes per entry point: Firefox on Windows compiles one
    # pipeline at a time with it, so the slowest ones hold the room back.
    # With --jobs above 1 the modules share the cores, so these times run
    # a little high; compare them between runs with the same --jobs.
    with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(max(1, args.jobs)) as pool:
        done = list(pool.map(lambda wgsl: check(wgsl, tmp, args), files))
    results = [r for r, _ in done]
    timings = [t for _, ts in done for t in ts]
    for r in results:
        if not r['ok']:
            print(f"FAIL {r['name']} ({r['stage']}):\n{r['detail']}\n")
    timings.sort(reverse=True)
    print('slowest DXC compiles (ms): ' + ', '.join(f'{name} {ms}' for ms, name in timings[:12]))
    bad = [r for r in results if not r['ok']]
    print(f'{len(results) - len(bad)} of {len(results)} WGSL modules compile through naga HLSL and DXC (SM {args.shader_model})')
    if args.report:
        args.report.write_text(json.dumps({'modules': results, 'dxc_ms': [{'entry': n, 'ms': ms} for ms, n in timings]}, indent=1))
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
