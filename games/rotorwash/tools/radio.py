"""Bake the offline voice bank. Run with the directory of dry ID.opus takes.
Requires numpy and ffmpeg. radio.tsv keeps the selected ElevenLabs take IDs
and scripts. The first two columns after the cue are 48 kHz sample bounds.
With cue=TAKE_ID after the directory only those cues are baked again; the
others are kept as they are in the bank. A lines.tsv in the directory (cue, tab,
script) gives them another script, and adds cues that are new.
"""
from pathlib import Path
import subprocess
import sys
import numpy as np

SOUNDS = Path(__file__).resolve().parents[1] / "sounds"
RATE = 16000
RNG = np.random.default_rng(814)


def read(path):
    raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", path, "-ac", "1",
                                   "-ar", str(RATE), "-f", "f32le", "-"])
    return np.frombuffer(raw, "<f4").astype(float)


def band(x, lo, hi):
    # Second order slopes at both ends, presence lift for speech under rotors.
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    h = (1 + (lo / (f + 1))**4)**-.5 * (1 + (f / hi)**6)**-.5
    h *= 1 + .35 * np.exp(-((f - 2150) / 800)**2)
    return np.fft.irfft(np.fft.rfft(x) * h, len(x))


def level(x, rms):
    return x * (rms / max(.0001, np.mean(x*x)**.5))


def microphone(x):
    """One handheld microphone for the voice, the crowd and the rifles. A shot
    beside it flattens against the end of its travel, and the radio's automatic
    level, a blink too late for the shot itself, drops everything after it."""
    x = np.tanh(x * 1.1 + .12) - np.tanh(.12)
    fall, rise = np.exp(-1 / (.035 * RATE)), np.exp(-1 / (.12 * RATE))
    loud, heard = np.empty(len(x)), 0.
    for i, v in enumerate(np.abs(x)):
        k = fall if v > heard else rise
        heard = k * heard + (1 - k) * v
        loud[i] = heard
    return x / np.maximum(1, loud / .28)**2


def street(name, t, voice):
    # Open handheld mic. A different part of the actual march for each call.
    # Returns the people and the rifles apart: words stay on top of the people.
    x, shots = np.zeros(len(t)), np.zeros(len(t))

    def crowd(clip, vol, start=0, offset=None):
        s = read(SOUNDS / (clip + ".ogg"))
        n = int(RATE * start)
        cut = RNG.integers(len(s)) if offset is None else int(offset * RATE)
        y = np.resize(np.roll(s, -cut), len(x) - n)
        x[n:] += level(y, vol)

    def reports(*times, vol=2.4):
        # Real rifles, each a little different, and what the houses send back.
        # Every one falls where the voice pauses, near the time asked for.
        for i, at in enumerate(times):
            if at + .25 > t[-1]:
                continue
            near = np.arange(max(0, int((at - .2) * RATE)), min(len(t), int((at + .2) * RATE)), 80)
            if voice[near].max() > .25 * voice.max():
                at = near[np.argmin(voice[near])] / RATE
            s = read(SOUNDS / f"rifle_{i % 2 + 1}.ogg")
            pitch = RNG.uniform(.90, 1.08)
            s = np.interp(np.arange(0, len(s) - 1, pitch), np.arange(len(s)), s)
            s *= vol * RNG.uniform(.7, 1) / np.max(np.abs(s))
            for delay, gain in [(0, 1), (.09, .22), (.17, .16), (.31, .09)]:
                k = int(RATE * (at + delay))
                n = max(0, min(len(s), len(x) - k))
                shots[k:k+n] += gain * s[:n]

    if name in ("t_here", "t_stage", "t_line"):
        crowd("chant_2" if name == "t_stage" else "chant_1", .072, offset=.35 if name == "t_here" else None)
        if name == "t_line":
            crowd("boo", .060)
        # A breath of open mic lets the crowd come through before the call.
        x *= 1 + np.clip((.7 - t) * 5, 0, 1)
    elif name == "t_warn":
        # The square hears it: first the shots, then everybody.
        reports(.03, .17, .29, 2.9, 3.6)
        crowd("panic", .085, .30, offset=1.05)
        crowd("scream_1", .115, .55, offset=.05)
        crowd("scream_3", .10, 1.9, offset=.05)
    elif name == "t_aim":
        crowd("boo", .082)
    elif name == "t_shots":
        reports(.02, .13, .24, 1.4, 1.95)
        crowd("panic", .115, .14, offset=1.05)
        crowd("scream_2", .125, .21, offset=.12)
        crowd("scream_4", .10, 1.1, offset=.05)
    elif name in ("t_cover", "t_move", "t_hurt", "t_dying"):
        crowd("panic", .062)
        crowd({"t_cover": "scream_3", "t_move": "scream_1", "t_hurt": "scream_4", "t_dying": "scream_2"}[name], .05, .2)
        reports(.02, .13, 1.5, vol=1.6)
    return x, shots


def bake(name, x):
    # Retain soft consonants but remove long gaps between the two halves of
    # a contact call. Clock bearings always follow a noun in the same voice.
    on = np.flatnonzero(np.abs(x) > np.max(np.abs(x)) * .012)
    x = x[max(0, on[0]-450):on[-1]+800]
    x[-200:] *= np.linspace(1, 0, 200)
    local = name[0] in "pg" and name not in {
        "p_air", "p_brief", "p_here", "g_stage", "p_line", "p_wait",
        "g_copy", "p_cover", "g_move", "p_half", "p_roll", "g_column", "p_ready", "g_army"}
    start = {"t_warn": .52, "t_shots": .32, "t_stage": .76, "t_here": 1.24,
             "t_line": .71}.get(name, .13 if name.startswith("t_") else .045)
    # The microphone stays open a moment on the shots and the screams.
    x = np.pad(x, (int(start * RATE), {"t_warn": 14000, "t_shots": 2600}.get(name, 800 if local else 1500)))
    voice = np.convolve(np.abs(x), np.ones(1600) / 1600, "same")
    t = np.arange(len(x)) / RATE
    # Headsets have more bandwidth than the shared ground / command net.
    lo, hi = (145, 4900) if local else (315, 3150)
    x = level(band(x, 100 if name.startswith("t_") else lo, hi), .24)
    if name.startswith("t_"):
        people, shots = street(name, t, voice)
        x += people * (.95 - .65 * np.clip(voice / (.25 * voice.max()), 0, 1))
        x = microphone(x + shots)
    hiss = RNG.normal(size=len(x))
    if not local:
        # PTT squelch only while the channel is keyed.
        x += hiss * (.009 + .105*np.exp(-t*110) + .065*np.exp(-abs(t-t[-1]+.042)*90))
    x = band(np.tanh(x*1.9), lo, hi)
    x = .86 * np.tanh(level(x, .25) / .86)
    x *= np.minimum(1, np.minimum(t, t[-1]-t) * 220)
    return x


def main(raw, only):
    manifest = SOUNDS / "radio.tsv"
    rows = manifest.read_text(encoding="utf-8").splitlines()
    out, audio, n = [rows[0]], [], 0
    bank = read(SOUNDS / "radio.ogg") if only else None
    lines = raw / "lines.tsv"
    scripts = dict(l.split("\t") for l in lines.read_text(encoding="utf-8").splitlines()) if lines.exists() else {}
    known = {row.split("\t")[0] for row in rows}
    rows += [f"{cue}\t0\t0\t\t" for cue in only if cue not in known]
    for row in rows[1:]:
        cue, a, b, take, script = row.split("\t")
        script = scripts.get(cue, script)
        if only and cue not in only:
            x = bank[int(a)//3:int(b)//3]
        else:
            take = only.get(cue, take)
            x = bake(cue, read(next(raw.glob(cue + ".*"))))
        end = n + 3*len(x)
        out.append(f"{cue}\t{n}\t{end}\t{take}\t{script}")
        audio.extend([x, np.zeros(480)])
        n = end + 1440
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE),
                    "-ac", "1", "-i", "-", "-c:a", "libvorbis", "-q:a", "6",
                    SOUNDS / "radio.ogg"], input=np.concatenate(audio).astype("<f4").tobytes(), check=True)
    manifest.write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main(Path(sys.argv[1]), dict(a.split("=") for a in sys.argv[2:]))
