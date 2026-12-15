"""Bake The Cat's Cut with Flite and import Donut Patrol's recorded dialogue.
Run python -B scripts/bake_movie_audio.py with Python 3.11+ from the game directory.
The packaged arrest takes are reused by default. See assets/audio/CREDITS.md.
Use --check to verify packaged audio and mouth curves offline without writing.
Use --arrest-only --arrest-source DIR to restore missing locked takes from private MP3s.
"""
from array import array
import argparse
import hashlib
import math
from pathlib import Path
import random
import re
import tomllib

from bake_street_audio import GAME, ffmpeg, MOVIE_MARKER

RATE = 32000
RAW = ["-f", "f32le", "-ac", "1", "-ar", str(RATE)]
CAST = {"Don Biscotti": "rms", "You": "slt", "Gnocchi": None}
KEYS = ("biscotti_parking", "guest_tower", "biscotti_tins", "gnocchi_mrrp", "biscotti_exchange")
ARREST_MARKER = "# Recorded arrest dialogue. See assets/audio/CREDITS.md."
# Full takes, identified by original MP3 hash and the onset of "I've".
ARREST = tomllib.loads(Path(__file__).with_name("recordings.toml").read_text(encoding="utf-8"))["take"]


def lines():
    # Use the same words, slots and subtitle cuts as the camera sequence.
    script = (GAME / "cinematic.module.luau").read_text(encoding="utf-8")
    cues = re.findall(r'\{"([^"]+)", "([^"]+)", ([\d.]+)(?:, ([\d.]+))?\}', script)
    for key, (speaker, text, slot, cut) in zip(KEYS, cues, strict=True):
        yield key, float(slot), CAST[speaker], text, float(cut) if cut else None

    script = (GAME / "arrest_shot.module.luau").read_text(encoding="utf-8")
    slot = float(re.search(r'local voiceDuration=([\d.]+)', script)[1])
    cut = float(re.search(r'local pause=([\d.]+)', script)[1])
    reason = re.search(r'local explanation="([^"]+)"', script)[1]
    greetings = dict(re.findall(r'(arrest_\w+)="([^"]+)"', script))
    if greetings.keys() != ARREST.keys():
        raise ValueError("Arrest subtitles and recorded takes must have the same keys")
    for key in ARREST:
        yield key, slot, "Roger", f"{greetings[key]} {reason}", cut


def arrest_take(source_dir, key, cut):
    path = (source_dir / f"{key}.mp3").resolve()
    if path.is_relative_to(GAME):
        raise ValueError("Keep the private MP3s outside the game directory")
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != ARREST[key]["source_sha256"]:
        raise ValueError(f"{key}: unexpected source recording")
    pcm = array("f", ffmpeg(["-i", "pipe:0", *RAW, "pipe:1"], data))
    # Trim the quiet lead and tail. Shorten only the silence between
    # sentences, retaining the release of the greeting and all of "I've".
    start = round(.14 * RATE)
    split = start + round((cut - .04) * RATE)
    resume = round((ARREST[key]["onset"] - .04) * RATE)
    if not start < split <= resume or max(map(abs, pcm[split:resume]), default=0) > .01:
        raise ValueError(f"{key}: cannot fit the greeting without cutting into speech")
    return pcm[start:split] + pcm[resume:-round(.16 * RATE)]


def locked_arrest(recordings, key, voice, text, cut, source_dir, path):
    # Keep the existing hash even when re-encoding the original.
    entry = recordings["file"][key]
    credits = {
        "path": f"assets/audio/{key}.ogg",
        "title": f"Donut Patrol - {text}",
        "author": f"Donut Patrol, ElevenLabs {voice} (Eleven v4)",
        "license": "ElevenLabs Terms of Service (paid plan)",
        "link": "https://elevenlabs.io/terms-of-use-eu",
    }
    samples = [s for s in recordings["sample"] if s["name"] == key]
    if (any(entry.get(k) != v for k, v in credits.items())
            or samples != [{"name": key, "file": key}]):
        raise ValueError(f"{key}: check dialogue, credits and sample binding in samples.lock")
    clip = path.read_bytes() if path.exists() else None
    if clip is not None and hashlib.sha256(clip).hexdigest() != entry["sha256"]:
        raise ValueError(f"{key}: local recording differs from samples.lock")
    if source_dir:
        clip = encode(arrest_take(source_dir, key, cut), .12)
        if hashlib.sha256(clip).hexdigest() != entry["sha256"]:
            raise ValueError(f"{key}: bake differs from samples.lock, check FFmpeg and libvorbis versions")
    if clip is None:
        raise FileNotFoundError(f"{key}: stage the locked Ogg or use --arrest-source DIR")
    return clip


def check_arrest_cut(key, decoded, cut):
    # Check the shipped audio even when the source MP3s are unavailable.
    at = round(cut * RATE)
    quiet = decoded[at-round(.12*RATE):at-round(.03*RATE)]
    attack = decoded[at:at+round(.10*RATE)]
    if not quiet or not attack or max(map(abs, quiet)) > .02 or max(map(abs, attack)) < .08:
        raise ValueError(f"{key}: second sentence does not match subtitle cut")


def speech(voice, text):
    # A pronunciation hint for the name. The cinematic text is unchanged.
    # Escape apostrophes through both the filter graph and Flite's options.
    words = text.replace("Gnocchi", "Nyoh key").replace("'", r"'\\\''")
    source = f"flite=voice={voice}:text='{words}'"
    filters = "highpass=f=67,acompressor=threshold=0.16:ratio=2"
    pcm = array("f", ffmpeg(["-f", "lavfi", "-i", source, "-af", filters,
                             *RAW, "pipe:1"], b""))
    start = next(i for i, x in enumerate(pcm) if abs(x) > .010)
    tail = next(i for i, x in enumerate(reversed(pcm)) if abs(x) > .010)
    return pcm[max(0,start-800):len(pcm)-max(0,tail-1700)]


def dialogue(voice, text, duration, cut):
    if not cut:
        return speech(voice, text)
    first, second = text.split(". ", 1)
    lead = speech(voice, first + ".")
    start = round(cut * RATE)
    if len(lead) > start:
        raise ValueError(f"{first} overlaps the next sentence")
    reply = speech(voice, second)
    speed = len(reply) / ((duration - cut - .16) * RATE)
    if speed > 1.15:
        raise ValueError(f"{second} needs a longer shot")
    if speed > 1:
        reply = array("f", ffmpeg([*RAW, "-i", "pipe:0", "-af", f"atempo={speed:.5f}",
                                    *RAW, "pipe:1"], reply.tobytes()))
    return lead + array("f", [0.]) * (start - len(lead)) + reply


def trill():
    # A quiet nasal onset opens into a rising, then abruptly falling chirrup.
    pcm, noise, phase = array("f"), random.Random(13), 0.
    for i in range(round(.81 * RATE)):
        t = i / RATE
        peak = math.exp(-((t-.495)/.165)**2)
        hz = 348 + 267*peak + 13*math.sin(48*t) - 330*max(0., t-.61)
        phase += math.tau*hz/RATE
        vowel = sum(math.sin(n*phase)*w for n,w in enumerate((0,1,.48,.27,.12,.08,.04)))
        breath = noise.uniform(-.026,.026)
        envelope = min(1.,t/.075,(.81-t)/.11) * (.28+.72*peak)
        pcm.append((vowel+breath) * envelope * (1+.20*math.sin(147*t)))
    return pcm


def encode(pcm, target):
    gain = target/math.sqrt(sum(x*x for x in pcm)/len(pcm))
    for i, x in enumerate(pcm):
        x *= gain
        if abs(x) > .60:
            x = math.copysign(.60 + .22*math.tanh((abs(x)-.60)/.22), x)
        pcm[i] = x*min(1., i/120, (len(pcm)-1-i)/480)
    return ffmpeg([*RAW, "-i", "pipe:0", "-map_metadata", "-1", "-fflags", "+bitexact",
                   "-flags:a", "+bitexact", "-c:a", "libvorbis", "-q:a", "4", "-f", "ogg", "pipe:1"], pcm.tobytes())


def envelope(samples):
    # One hex digit per 40 ms, centered on its cue time. Preserve quiet
    # consonants but let the jaw close completely in between sentences.
    step = RATE // 25
    values = []
    for i in range(0, len(samples), step):
        block = samples[max(0, i-step//2):i+step//2]
        rms = math.sqrt(sum(x*x for x in block)/len(block))
        value = min(1., max(0., (rms-.013)/.18))**.69
        values.append(format(round(15*value), "x"))
    return "".join(values) + "0"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--arrest-only", action="store_true", help="reuse the existing tower dialogue")
    parser.add_argument("--arrest-source", type=Path, help="private MP3 directory outside the game")
    args = parser.parse_args(argv)
    check = args.check
    lock = GAME / "samples.lock"
    original = lock.read_text(encoding="utf-8")
    street, marker, movie = original.partition(MOVIE_MARKER)
    _, recorded_marker, recorded = movie.partition(ARREST_MARKER)
    if not marker or not recorded_marker:
        raise ValueError("Missing movie or recorded dialogue section in samples.lock")
    recordings = tomllib.loads(recorded)
    entries = [street.rstrip(), "", MOVIE_MARKER, ""]
    mouths = ["-- Generated by scripts/bake_movie_audio.py. 25 jaw samples per second.", "return {"]
    writes = {}
    for key, duration, voice, text, cut in lines():
        path = GAME / "assets/audio" / f"{key}.ogg"
        if key in ARREST:
            clip = locked_arrest(recordings, key, voice, text, cut, args.arrest_source, path)
            if not path.exists():
                writes[path] = clip
        elif not (check or args.arrest_only):
            pcm = dialogue(voice, text, duration, cut) if voice else trill()
            clip = encode(pcm, .12 if voice else .092)
            writes[path] = clip
        else:
            clip = path.read_bytes()
        decoded = array("f", ffmpeg(["-i", "pipe:0", *RAW, "pipe:1"], clip))
        seconds = len(decoded)/RATE
        rms = math.sqrt(sum(x*x for x in decoded)/len(decoded))
        peak = max(abs(x) for x in decoded)
        print(f"{key}  {seconds:.3f}s / {duration:.2f}s  peak {peak:.3f}  RMS {rms:.3f}")
        if not (.45 < seconds < duration-.10 and .02 < rms < .4 and peak < 1):
            raise ValueError(f"{key} does not fit its cue or level range")
        mouths.append(f'\t{key}="{envelope(decoded)}",')
        if key in ARREST:
            check_arrest_cut(key, decoded, cut)
            continue
        title = f"The Cat's Cut - {key}"
        author = f"Warp Theft Auto, synthesized with CMU Flite ({voice})" if voice else "Warp Theft Auto, synthesized trill"
        entries.extend((f"[file.{key}]", f'path = "assets/audio/{key}.ogg"',
                        f'sha256 = "{hashlib.sha256(clip).hexdigest()}"', f'title = "{title}"',
                        f'author = "{author}"', 'license = "MIT"', "",
                        "[[sample]]", f'name = "{key}"', f'file = "{key}"', ""))
    track = GAME / "movie_mouth.module.luau"
    curves = "\n".join([*mouths, "}", ""])
    # The recorded section is maintained separately, including storage metadata.
    manifest = "\n".join([*entries, recorded_marker + recorded])
    if check or args.arrest_only:
        if track.read_text(encoding="utf-8") != curves or original != manifest:
            raise ValueError("The packaged clips do not match samples.lock and movie_mouth.module.luau")
    if check:
        return
    for path, clip in writes.items():
        with path.open("xb" if path.stem in ARREST else "wb") as target:
            target.write(clip)
    if not args.arrest_only:
        lock.write_bytes(manifest.encode())
        track.write_bytes(curves.encode())


if __name__ == "__main__":
    main()
