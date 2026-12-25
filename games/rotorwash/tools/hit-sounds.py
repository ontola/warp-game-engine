#!/usr/bin/env python3
"""Bakes the sounds of being hit and shot down out of CC0 recordings that are
already in this repository (Spellstorm's and SpaceRacer's), layered, pitched
and overdriven with ffmpeg. Output: ../sounds/*.ogg, credits in
../sounds/CREDITS.md.

    python3 games/rotorwash/tools/hit-sounds.py
"""
import pathlib
import subprocess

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


# Ears ringing after a blast.
def ringing(seconds, db, at):
    return tone(f"(sin(2*PI*3150*t)+0.6*sin(2*PI*3187*t)+0.3*sin(2*PI*5210*t))*min(t*8,1)*exp(-t*{3.2 / seconds})", seconds, db, at)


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


# The body dies away behind the blow, or it is a wall of noise without a punch.
def dying(seconds):
    return f"afade=t=out:st=0.12:d={seconds}:curve=exp"


CRUNCH = "acrusher=bits=7:samples=4:mix=0.5"

# Bullets and shells in the airframe: a crack, the sheet metal, a thump, bits
# rattling round the cabin. Four of them, none the same.
for n, (door, pitch, metal, dirt) in enumerate([
    ("boulder-1.ogg", 1.30, "contact_1.wav", "prop_break-2.ogg"),
    ("boulder-2.ogg", 1.15, "contact_3.wav", "prop_break-3.ogg"),
    ("boulder-3.ogg", 1.45, "contact_4.wav", "prop_break-2.ogg"),
    ("boulder-1.ogg", 1.00, "contact_5.wav", "prop_break-3.ogg"),
], 1):
    bake(f"hit_{n}", 1.1, 6, [
        rec("impact-3.ogg", 0, 0.9 + 0.08 * n, extra=CRUNCH),
        rec(metal, 3, 0.75 + 0.07 * n, 0.008),
        rec(door, -2, pitch, 0.01),
        rec(dirt, -13, 1.2 + 0.1 * n, 0.07, "highpass=f=1200"),
        thump(95 - 6 * n, 11, -1),
    ], 0.45)

# A rocket beside or in the hull: everything at once, then ringing ears.
for n, (boom, pitch) in enumerate([("boss_slam-1.ogg", 0.9), ("boss_slam-2.ogg", 0.8)], 1):
    bake(f"slam_{n}", 3.4, 6, [
        rec("impact-3.ogg", 2, 0.7, extra=CRUNCH),
        rec(boom, 0, pitch, extra=dying(3.6)),
        rec("boulder_break-2.ogg", -4, 0.7, 0.02, CRUNCH),
        rec("boulder-2.ogg", -3, 0.62, 0.03, dying(2.2)),
        rec("prop_break-3.ogg", -10, 0.8, 0.16),
        thump(70, 6, 2),
        ringing(3.0, -27, 0.25),
    ], 1.2)

# Shot down: the blow, the structure letting go, a long groan as it drops.
bake("down", 5.2, 6, [
    rec("boss_slam-2.ogg", 2, 0.7, extra=dying(3.0)),
    rec("impact-3.ogg", 3, 0.6, extra=CRUNCH),
    rec("boulder_break-1.ogg", -3, 0.6, 0.05, CRUNCH),
    rec("boulder-3.ogg", 0, 0.55, 0.28),
    rec("contact_2.wav", 2, 0.5, 0.55),
    rec("boulder-1.ogg", -2, 0.45, 0.8, CRUNCH),
    rec("thunder-2.ogg", -9, 0.6, 0.15, dying(4.0)),
    rec("scrape.wav", -9, 0.5, 0.4, "atrim=0:4,afade=t=out:st=2.4:d=1.6," + CRUNCH),
    rec("you_died-1.ogg", -9, 0.5, 0.35),
    thump(62, 4, 3),
    ringing(3.6, -30, 0.4),
], 1.8)
