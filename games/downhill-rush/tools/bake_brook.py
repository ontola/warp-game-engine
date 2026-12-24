"""The brook bed: the bubbles of a real brook without its hiss.

A recorded brook is mostly steady broadband noise, which in the game reads as
hiss. This takes the steady part of every frequency out, keeps the gurgles
that rise above it, and rolls the top off.

    python3 tools/bake_brook.py BROOK.ogg

BROOK is brook.ogg of commit b33a1050: "0112 032412 bubbling brook 1min 96k"
by cinningbao, freesound.org/s/365621, CC0, seconds 6 to 31.
Needs numpy and ffmpeg. Prints the sha256 for samples.lock.
"""
import hashlib
import subprocess
import sys

import numpy as np

SR = 48000
N, HOP = 2048, 512
FLOOR = 0.10  # what stays of the steady noise
ROOF = 2200.0  # Hz, where the top starts to fall
OUT = sys.argv[2] if len(sys.argv) > 2 else "assets/audio/brook.ogg"

raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", sys.argv[1], "-ac", "1", "-ar", str(SR), "-f", "f32le", "-"], capture_output=True, check=True).stdout
x = np.frombuffer(raw, np.float32).astype(np.float64)
window = np.sqrt(np.hanning(N + 1)[:N])
padded = np.pad(x, N)
starts = range(0, len(padded) - N, HOP)
frames = np.array([np.fft.rfft(padded[s:s + N] * window) for s in starts])
size = np.abs(frames)

# The steady level of each frequency, and how far each moment stands above it.
steady = np.maximum(np.median(size, axis=0), 1e-9)
steady = np.convolve(steady, np.ones(5) / 5, "same")
over = size / (1.9 * steady)
gain = np.clip(over ** 2 - 0.35, 0, 1)
# Smooth over neighbours in time and pitch, or single bins chirp.
for axis, width in ((1, 7), (0, 5)):
    kernel = np.hanning(width + 2)[1:-1]
    gain = np.apply_along_axis(np.convolve, axis, gain, kernel / kernel.sum(), "same")
gain = FLOOR + (1 - FLOOR) * gain
hz = np.fft.rfftfreq(N, 1 / SR)
frames *= gain / np.sqrt(1 + (hz / ROOF) ** 4)

out = np.zeros(len(padded))
for s, frame in zip(starts, frames):
    out[s:s + N] += np.fft.irfft(frame, N) * window
out = out[N:-N] * HOP * 2 / N
out *= 10 ** (-23 / 20) / out.std()
# Round off the few loudest plops, so none jumps out.
out = np.tanh(out / 0.35) * 0.35
subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-", "-c:a", "libvorbis", "-q:a", "5", "-fflags", "+bitexact", "-flags:a", "+bitexact", "-map_metadata", "-1", OUT], input=out.astype(np.float32).tobytes(), check=True)
print("peak", np.abs(out).max(), "rms dB", 20 * np.log10(out.std()))
print("sha256", hashlib.sha256(open(OUT, "rb").read()).hexdigest())
