#!/usr/bin/env python3
"""The recordings in Space Racer's boost: find, rank and build them.

Reuses Spellstorm's sound judge (games/spellstorm/tools/sound_judge.py: a
search over Freesound's CC0 clips, and Gemini listening to the candidates)
with boost-brief.json.

  pick-boost.py pick    candidates + ranking into target/boost-sounds/picks.json
  pick-boost.py build   CHOICE below -> app/sounds/boost-*.wav, seamless loops

Needs ffmpeg, duckdb (for the index, once) and GEMINI_API_KEY (for pick).
"""
import json, pathlib, sys, tempfile

GAME = pathlib.Path(__file__).resolve().parents[1]
ROOT = GAME.parents[1]
sys.path.insert(0, str(ROOT / "games" / "spellstorm" / "tools"))
import sound_judge as sj

sj.BRIEF = GAME / "tools" / "boost-brief.json"
sj.FEEDBACK = sj.PICKS = GAME / "tools" / "none.json"
sj.OUT = ROOT / "target" / "boost-sounds"
sj.is_loop = lambda key: True

# Per stem its layers: clip, start (s), high-pass (Hz), low-pass (Hz), level (dB).
# The afterburner gives the body, cut under 90 Hz: a boost must not boom.
CHOICE = {
    "arc": (5.0, [("fs145506", 1.0, 200, 6500, 0.0), ("fs362975", 1.0, 400, 5500, -9.0)]),
    "roar": (4.0, [("fs413312", 0.5, 90, 7000, 0.0), ("fs619951", 1.0, 160, 6000, -4.0)]),
}


def build():
    cat, credits = sj.catalog(), []
    for key, (seconds, layers) in CHOICE.items():
        with tempfile.TemporaryDirectory() as d:
            inputs, chains = [], []
            for n, (sid, start, lo, hi, db) in enumerate(layers):
                # Every clip to the same loudness first, then its level.
                gain = sj.norm_gain(sj.audio_file(cat[sid], cat)) + db
                inputs += ["-ss", str(start), "-i", str(sj.audio_file(cat[sid], cat))]
                chains.append(f"[{n}]aformat=channel_layouts=mono:sample_rates=48000,highpass=f={lo},highpass=f={lo},lowpass=f={hi},volume={gain}dB[l{n}]")
                credits.append(f"- `boost-{key}.wav`: \"{cat[sid]['title']}\" by {cat[sid]['user']} ({sj.page_url(cat[sid])}), CC0 1.0")
            mix = "".join(f"[l{n}]" for n in range(len(layers)))
            # Tame single spits, so the boost holds one level.
            chains.append(f"{mix}amix=inputs={len(layers)}:normalize=0:duration=shortest,acompressor=threshold=-20dB:ratio=3:attack=2:release=60:makeup=2,alimiter=limit=0.7:level=false")
            whole = pathlib.Path(d) / "whole.wav"
            sj.ffmpeg(*inputs, "-filter_complex", ";".join(chains), str(whole))
            sj.seamless_loop(whole, seconds, GAME / "app" / "sounds" / f"boost-{key}.wav", xfade=0.3)
    (GAME / "app" / "sounds" / "CREDITS.md").write_text(
        "# Space Racer recorded sounds\n\nThe boost is made of recordings from Freesound, all CC0 1.0 (no attribution required, listed with thanks), "
        "by tools/pick-boost.py. The other stems are made by tools/render-jets.py.\n\n" + "\n".join(credits) + "\n")


if __name__ == "__main__":
    keys = list(json.loads(sj.BRIEF.read_text())["sounds"])
    if sys.argv[1:] == ["pick"]:
        state = sj.pick(sj.Judge(), keys)
        for key in keys:
            print(key, json.dumps(state[key], indent=1))
    elif sys.argv[1:] == ["build"]:
        build()
    else:
        sys.exit(__doc__)
