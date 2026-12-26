#!/usr/bin/env python3
"""Bakes the sounds of being hit and shot down out of CC0 recordings that are
already in this repository (Spellstorm's and SpaceRacer's), layered, pitched
and overdriven with ffmpeg. Output: ../sounds/*.ogg, credits in
../sounds/CREDITS.md. What the airframe itself does is synthesised (`plate`):
the recordings of metal here all ring, and a few notes in turn are a tune.

    python3 games/rotorwash/tools/hit-sounds.py
"""
import pathlib
import subprocess
import tempfile
import wave

import numpy as np

HERE = pathlib.Path(__file__).resolve().parent
GAMES = HERE.parent.parent
OUT = HERE.parent / "sounds"
SPELL = GAMES / "spellstorm/app/assets/sounds"
RACER = GAMES / "spaceracer/assets/source/assets/audio/racer"


def rec(name, db, pitch=1.0, at=0.0, extra=""):
    """One recording: gain, pitch (and speed), when it starts, more filters."""
    path = (SPELL if name.endswith(".ogg") else RACER) / name
    f = f"aresample=48000,aformat=channel_layouts=mono,asetrate={48000 * pitch:.0f},aresample=48000"
    if extra:
        f += "," + extra
    return ["-i", str(path)], f + f",volume={db}dB,adelay={at * 1000:.0f}"


def tone(expr, seconds, db, at=0.0):
    return ["-f", "lavfi", "-t", str(seconds), "-i", f"aevalsrc='{expr}':s=48000"], f"volume={db}dB,adelay={at * 1000:.0f}"


# A chest-deep thump, falling in pitch.
def thump(hz, decay, db, at=0.0):
    return tone(f"sin(2*PI*({hz}*t-{hz * 0.9}*t*t*0.8))*exp(-t*{decay})", 0.55, db, at)


def bake(name, seconds, drive, layers, fade):
    args, chains = [], []
    for i, (inputs, chain) in enumerate(layers):
        args += inputs
        chains.append(f"[{i}]{chain}[l{i}]")
    mix = "".join(f"[l{i}]" for i in range(len(layers)))
    # Together through one overdriven stage: that glues them and makes it hurt.
    chains.append(
        f"{mix}amix=inputs={len(layers)}:duration=longest:normalize=0,highpass=f=28,volume={drive}dB,"
        f"asoftclip=type=atan:oversample=4,acompressor=threshold=-14dB:ratio=3:attack=2:release=90:makeup=2,"
        f"atrim=0:{seconds},afade=t=out:st={seconds - fade}:d={fade},alimiter=limit=0.93:level=0[out]"
    )
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", *args, "-filter_complex", ";".join(chains), "-map", "[out]", "-ac", "1", "-ar", "48000",
         "-c:a", "libvorbis", "-q:a", "5", str(OUT / f"{name}.ogg")],
        check=True,
    )


RATE = 48000
TMP = pathlib.Path(tempfile.mkdtemp())


def band(noise, low, high):
    """Noise between two frequencies, with soft edges."""
    f = np.fft.rfftfreq(len(noise), 1 / RATE)
    keep = 1 / (1 + (low / np.maximum(f, 1)) ** 6) / (1 + (f / high) ** 6)
    return np.fft.irfft(np.fft.rfft(noise) * keep, len(noise))


def plate(luck, seconds, hard=1.0):
    """Something hard through sheet metal: a crack, the plate, which has so many
    modes and stops so soon that it has no pitch, a dull knock on the frame
    behind it, and bits that come loose and rattle."""
    t = np.arange(int(seconds * RATE)) / RATE
    noise = lambda: luck.standard_normal(len(t))
    out = band(noise(), 1800, 14000) * np.exp(-t / 0.005) * 0.9 * hard
    for low, high, tau, much in [(500, 1700, 0.045, 1.0), (1700, 3600, 0.050, 1.0), (3600, 8000, 0.026, 0.6)]:
        # Torn, not smooth: the noise of it comes in tatters.
        tatters = 0.35 + 0.65 * np.abs(band(noise(), 20, 160)) * 6
        out += band(noise(), low, high) * np.exp(-t / (tau * luck.uniform(0.8, 1.3))) * tatters * much
    for _ in range(60):
        f = np.exp(luck.uniform(np.log(900), np.log(7500)))
        out += np.sin(2 * np.pi * f * t + luck.uniform(0, 7)) * np.exp(-t / (luck.uniform(8, 26) / 1000)) * luck.uniform(0, 0.055)
    out += band(noise(), 70, 420) * np.exp(-t / 0.032) * 3.0
    for _ in range(luck.integers(3, 7)):
        at = int(luck.uniform(0.05, 0.26) * RATE)
        bit = band(noise(), luck.uniform(1500, 3000), 9000) * np.exp(-t / luck.uniform(0.003, 0.010)) * luck.uniform(0.08, 0.30)
        out[at:] += bit[:len(t) - at]
    return out / np.abs(out).max()


def made(samples, db, at=0.0):
    """A sound made here as a layer."""
    path = TMP / f"{len(list(TMP.iterdir()))}.wav"
    with wave.open(str(path), "wb") as f:
        f.setnchannels(1); f.setsampwidth(2); f.setframerate(RATE)
        f.writeframes((np.clip(samples, -1, 1) * 32000).astype("<i2").tobytes())
    return ["-i", str(path)], f"volume={db}dB,adelay={at * 1000:.0f}"


# The body dies away behind the blow, or it is a wall of noise without a punch.
def dying(seconds):
    return f"afade=t=out:st=0.12:d={seconds}:curve=exp"


CRUNCH = "acrusher=bits=7:samples=4:mix=0.5"

# Bullets and shells in the airframe: hard, dry, and none the same.
for n in range(1, 9):
    luck = np.random.default_rng(40 + n)
    bake(f"hit_{n}", 0.42, 21, [
        made(plate(luck, 0.42), 0),
        rec(f"prop_break-{2 + n % 2}.ogg", -17, 1.1 + 0.06 * n, 0.03, "highpass=f=1800"),
    ], 0.12)

# A rocket beside or in the hull: everything at once, then ringing ears.
for n, (boom, pitch) in enumerate([("boss_slam-1.ogg", 0.9), ("boss_slam-2.ogg", 0.8)], 1):
    bake(f"slam_{n}", 3.4, 6, [
        rec("impact-3.ogg", 2, 0.7, extra=CRUNCH),
        rec(boom, 0, pitch, extra=dying(3.6)),
        rec("boulder_break-2.ogg", -4, 0.7, 0.02, CRUNCH),
        rec("boulder-2.ogg", -3, 0.62, 0.03, dying(2.2)),
        rec("prop_break-3.ogg", -10, 0.8, 0.16),
        made(plate(np.random.default_rng(60 + n), 0.6, 1.4), 2),
        made(plate(np.random.default_rng(70 + n), 0.6), -7, 0.19),
        thump(70, 6, 2),
    ], 1.2)

# Shot down: the blow, the structure letting go, a long groan as it drops.
bake("down", 5.2, 6, [
    rec("boss_slam-2.ogg", 2, 0.7, extra=dying(3.0)),
    rec("impact-3.ogg", 3, 0.6, extra=CRUNCH),
    rec("boulder_break-1.ogg", -3, 0.6, 0.05, CRUNCH),
    rec("boulder-3.ogg", 0, 0.55, 0.28),
    made(plate(np.random.default_rng(81), 0.6, 1.4), 1, 0.02),
    made(plate(np.random.default_rng(82), 0.6), -4, 0.55),
    rec("boulder-1.ogg", -2, 0.45, 0.8, CRUNCH),
    rec("thunder-2.ogg", -9, 0.6, 0.15, dying(4.0)),
    rec("scrape.wav", -9, 0.5, 0.4, "atrim=0:4,afade=t=out:st=2.4:d=1.6," + CRUNCH),
    rec("you_died-1.ogg", -9, 0.5, 0.35),
    thump(62, 4, 3),
], 1.8)

# The crash nobody walks away from: as loud as it goes from the first sample,
# so far overdriven that it breaks up. The game cuts it off (`BANG`).
bake("crash", 0.9, 34, [
    rec("impact-3.ogg", 4, 0.6, extra=CRUNCH),
    rec("boss_slam-2.ogg", 4, 0.8),
    rec("boulder_break-1.ogg", 2, 0.7, 0.0, CRUNCH),
    rec("contact_2.wav", 0, 0.5, 0.02),
    rec("boulder-2.ogg", 0, 0.5, 0.05),
    thump(58, 2.5, 4),
], 0.05)
