"""The freewheel bed: single pawl clicks of a real hub, set at an even pace.

The recording is of a wheel that runs down, so its clicks thin out from a
buzz to separate taps and can't loop as they are. This cuts the clear taps
out and lays them ON_BEAT to the second; the game plays the loop faster and
slower with the wheel (lib/audio.module.luau, `hub`).

    python3 tools/bake_hub.py RUN_DOWN.ogg

RUN_DOWN is freewheel_2.ogg of commit 567e369c: "Bike chain" by payattention,
freesound.org/s/80996, CC0, seconds 10 to 14.2, below 6.5 kHz.
Needs numpy and ffmpeg. Prints the sha256 for samples.lock.
"""
import hashlib
import subprocess
import sys

import numpy as np

SR = 48000
ON_BEAT = 26  # clicks a second at rate 1
CLICKS = 104
FOLD = SR // 2  # samples.lock folds the last half second into the start
OUT = "assets/audio/freewheel.ogg"

raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", sys.argv[1], "-ac", "1", "-ar", str(SR), "-f", "f32le", "-"], capture_output=True, check=True).stdout
x = np.frombuffer(raw, np.float32).astype(np.float64)
level = np.convolve(np.abs(x), np.hanning(96) / 48, "same")

# Clear taps: the loudest moment for 19 ms around, and quiet just before.
taps = []
for i in range(int(1.45 * SR), int(3.24 * SR)):
    if level[i] < 0.05 or level[i] != level[i - 900:i + 900].max() or level[i - 288] > 0.13 * level[i]:
        continue
    tap = x[i - 220:i + 1250].copy()
    tap[:120] *= np.linspace(0, 1, 120) ** 2
    tap[-500:] *= np.linspace(1, 0, 500) ** 2
    taps.append(tap * (0.08 / level[i]) ** 0.7)
print(len(taps), "taps")

rng = np.random.default_rng(4)
n = CLICKS * SR // ON_BEAT
loop = np.zeros(n)
last = -1
for c in range(CLICKS):
    pick = int(rng.integers(len(taps)))
    if pick == last:
        pick = (pick + 1) % len(taps)
    last = pick
    at = int((c + rng.normal(0, 0.012)) * SR / ON_BEAT) + 240
    np.add.at(loop, np.arange(at, at + len(taps[pick])) % n, taps[pick] * rng.uniform(0.85, 1.0))

# A gentle roof at 4.5 kHz: soft taps, no snap.
spectrum = np.fft.rfft(loop)
hz = np.fft.rfftfreq(n, 1 / SR)
loop = np.fft.irfft(spectrum / np.sqrt(1 + (hz / 4500) ** 6), n)
loop *= 0.7 / np.abs(loop).max()

# The fold adds the start to its own copy: undo that sum beforehand.
w = np.arange(FOLD) / FOLD * np.pi / 2
whole = np.concatenate([loop, loop[:FOLD]])
whole[:FOLD] /= np.sin(w) + np.cos(w)
whole[n:] /= np.sin(w) + np.cos(w)
print("rms", round(20 * np.log10(np.sqrt(np.mean(loop ** 2))), 1), "dB, peak 0.7")
subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-", "-c:a", "libvorbis", "-q:a", "5", "-bitexact", OUT], input=whole.astype(np.float32).tobytes(), check=True)
print(OUT, hashlib.sha256(open(OUT, "rb").read()).hexdigest())
