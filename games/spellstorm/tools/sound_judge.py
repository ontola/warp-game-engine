#!/usr/bin/env python3
"""Spellstorm's sound judge: an AI that listens (docs/audio-mix-judge.md).

Claude cannot hear audio, so the listening is done by Gemini, which takes
audio as input. The loop:

  pool   find candidates for every sound in sounds/brief.json among the CC0
         recordings of Freesound (the LAION 640k set on Hugging Face, searched
         through its dataset server), by the brief's queries, and download
         them (cached in target/sfx-cache).
  pick   per sound, Gemini listens to the candidates (and to the sounds Joep
         chose, as the taste anchor) and ranks them against the brief and the
         game's style; it picks up to three variants with trims, or asks for
         a new search when nothing fits.
  build  cut, fade and loudness-match the picks into
         app/assets/sounds/*.ogg + sounds.json (the game plays them; a sound
         without a recording keeps its synth patch) and CREDITS.md.
  mix    render the bot scenarios in the game (`spellstorm audio`), and
         Gemini listens to the whole mix of each with the measurements: it
         scores it, changes mix.json (bounded) and names sounds to redo, which
         go back to pick with its notes.
  run    pool, pick, build, then mix rounds until it says ship.
  ab     export the judge's top candidates per sound for Joep's A/B page.

  python3 games/spellstorm/tools/sound_judge.py run [--rounds 3] [--only bolt,impact]
  python3 games/spellstorm/tools/sound_judge.py pick --only bolt.fire
  python3 games/spellstorm/tools/sound_judge.py mix

Needs GEMINI_API_KEY (or GOOGLE_API_KEY) and ffmpeg. --model picks the
Gemini model (default: the newest "pro" model the key can use). --fake DIR
answers from DIR/pick.json and DIR/mix.json instead of calling Gemini (tests
the loop without a key). Renders take the CPU for a minute or two: never run
it on a machine where people are playing.
"""
import argparse
import base64
import csv
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[3]
GAME = ROOT / "games" / "spellstorm"
BRIEF = GAME / "sounds" / "brief.json"
MIX = GAME / "sounds" / "mix.json"
PICKS = GAME / "sounds" / "picks.json"  # Joep's own choices: key -> clip id (fs<freesound id>)
ASSETS = GAME / "app" / "assets" / "sounds"
OUT = ROOT / "target" / "sound-judge"
CACHE = ROOT / "target" / "sfx-cache"
API = "https://generativelanguage.googleapis.com/v1beta"
SCENARIOS = ["calm", "fight", "boss"]
BUSES = ["player", "spells", "enemies", "world", "ui", "ambience"]
LABELS = "ABCDEFGHIJ"
NORM_LUFS = -20.0

# Each sound's level once its file is at -20 LUFS: louder for big moments,
# quieter for what repeats. mix.json db starts from these.
ROLE_DB = {
    "bolt": -8, "cast": -4, "cast_plant": -4, "cast_enchant": -4, "cast_nova": -3, "load": -14, "no_mana": -8, "shake": -8,
    "roll": -10, "swing": -8, "deflect": -3, "drink": -8, "soul": -10, "hurt": 2, "wizard_down": 2, "revive": -2,
    "impact": -10, "boom": 4, "nova": 2, "thunder": 4, "zap": -8, "land": 0, "splat": -10, "spikes": -3,
    "enemy_shot": -9, "monster_melee": -3, "slam": 2, "boss_slam": 6, "monster_dash": -5, "lob": -8, "boss_wind": 2,
    "monster_die": -5, "summon": -4, "prop_break": -5, "prop_chip": -12, "banner": 0, "tome": -4, "toast": -12,
    "level_start": 0, "you_died": 3, "victory": 3, "ambience": -14,
}

# --- library -------------------------------------------------------------


def fetch_url(url, dest):
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists():
        return dest
    req = urllib.request.Request(url, headers={"User-Agent": "spellstorm-sound-judge"})
    for attempt in range(8):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                dest.write_bytes(r.read())
            time.sleep(0.5)  # be gentle with the library
            return dest
        except urllib.error.HTTPError as e:
            if e.code not in (429, 503) or attempt == 7:
                raise
            time.sleep(float(e.headers.get("Retry-After") or 0) or min(60, 2 ** attempt * 2))
    return dest


DS = "https://datasets-server.huggingface.co"
DATASET = "benjamin-paine/freesound-laion-640k"
LICENSES = {0: "CC0 1.0"}  # only sounds that need no attribution and allow any use


def ds(endpoint, **q):
    url = f"{DS}/{endpoint}?" + urllib.parse.urlencode({"dataset": DATASET, "config": "default", "split": "train", **q})
    for attempt in range(6):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "spellstorm-sound-judge"}), timeout=120) as r:
                return json.loads(r.read())
        except (urllib.error.URLError, json.JSONDecodeError):
            if attempt == 5:
                raise
            time.sleep(2 ** attempt)


def as_row(r):
    row = r["row"]
    src = row["audio"][0]["src"] if isinstance(row["audio"], list) else row["audio"]["src"]
    return {"id": f"fs{row['freesound_id']}", "title": row["title"], "tags": "|".join(row.get("tags") or []), "description": (row.get("description") or "")[:300],
            "user": row.get("username", ""), "license": row["license"], "src": src, "page_url": f"https://freesound.org/s/{row['freesound_id']}/"}


class Catalog(dict):
    """Freesound clips (the LAION 640k set on Hugging Face) found so far, by
    id; kept in target/sfx-cache/index.json."""

    def __init__(self):
        self.path = CACHE / "index.json"
        self.lock = threading.Lock()
        super().__init__(json.loads(self.path.read_text()) if self.path.exists() else {})

    def save(self):
        with self.lock:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            tmp = self.path.with_suffix(".tmp")
            tmp.write_text(json.dumps(dict(self), indent=0))
            tmp.replace(self.path)

    def put(self, r):
        with self.lock:
            self.setdefault(r["id"], {}).update(r)
            return self[r["id"]]

    def search(self, query, pages=1):
        out = []
        for page in range(pages):
            d = ds("search", query=query, offset=page * 100, length=100)
            rows = [as_row(r) for r in d.get("rows", [])]
            out += [self.put(r) for r in rows if r["license"] in LICENSES]
            if len(rows) < 100:
                break
        self.save()
        return out

    def refresh(self, sid):
        """A fresh download link (they expire)."""
        d = ds("filter", where=f'"freesound_id"={int(sid[2:])}', length=1)
        if d.get("rows"):
            self.put(as_row(d["rows"][0]))
            self.save()
        return self.get(sid)


def catalog():
    return Catalog()


def audio_file(row, cat=None):
    """The clip as FLAC, downloaded once; its length goes into the index."""
    p = CACHE / "fs" / f"{row['id']}.flac"
    if not p.exists():
        try:
            fetch_url(row["src"], p)
        except urllib.error.HTTPError:
            if cat is None:
                raise
            row = cat.refresh(row["id"])
            fetch_url(row["src"], p)
    if "duration_s" not in row:
        r = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(p)], capture_output=True, text=True)
        row["duration_s"] = float(r.stdout.strip() or 0)
        if cat is not None:
            cat.save()
    return p


def words(s):
    return re.findall(r"[a-z]+", s.lower())


def candidates(cat, spec, n=6, extra=(), exclude=()):
    """The best n CC0 clips for a brief entry: the search's own ranking over
    its queries (the judge's new words first), a fitting length, at most two
    per uploader so the judge hears a real choice."""
    lo, hi = spec["len"]
    pool, seen = [], set()
    for q in list(extra) + list(spec["q"]):
        for rank, r in enumerate(cat.search(q)):
            if r["id"] in seen or r["id"] in exclude:
                continue
            seen.add(r["id"])
            pool.append((rank, r))
    pool.sort(key=lambda x: x[0])
    out, users = [], {}
    for _, r in pool:
        if users.get(r["user"], 0) >= 2:
            continue
        try:
            audio_file(r, cat)
        except Exception as e:  # a dead link: the next one
            print(f"  skip {r['id']}: {e}")
            continue
        d = r.get("duration_s", 0)
        if d < lo * 0.5 or (hi < 5 and d > max(hi * 6, 6)) or (hi >= 5 and d < 4):
            continue
        users[r["user"]] = users.get(r["user"], 0) + 1
        out.append(r)
        if len(out) == n:
            break
    return out


# --- audio ---------------------------------------------------------------


def ffmpeg(*args, capture=False):
    r = subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error" if not capture else "info", "-y", *args], capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"ffmpeg {' '.join(args)}: {r.stderr[-800:]}")
    return r.stderr


def listen_clip(path, seconds):
    """What the judge hears: mono MP3, at most `seconds`."""
    out = CACHE / "listen" / f"{path.stem}-{seconds:.1f}.mp3"
    if not out.exists():
        out.parent.mkdir(parents=True, exist_ok=True)
        ffmpeg("-i", str(path), "-t", f"{seconds:.2f}", "-ac", "1", "-b:a", "96k", str(out))
    return out.read_bytes()


def momentary_max(path):
    """The loudest 400 ms (LUFS) of a file, by ffmpeg's ebur128."""
    log = ffmpeg("-nostats", "-i", str(path), "-af", "ebur128", "-f", "null", "-", capture=True)
    ms = [float(m) for m in re.findall(r"M:\s*(-?[\d.]+)", log)]
    return max(ms) if ms else -70.0


# --- Gemini --------------------------------------------------------------


class Judge:
    def __init__(self, model=None, fake=None):
        self.fake = pathlib.Path(fake) if fake else None
        self.key = os.environ.get("GEMINI_API_KEY") or os.environ.get("GOOGLE_API_KEY")
        if not self.fake and not self.key:
            sys.exit("set GEMINI_API_KEY (or use --fake DIR)")
        self.model = model or (None if self.fake else self.newest())

    def call(self, method, path, body=None):
        req = urllib.request.Request(f"{API}/{path}", method=method, data=json.dumps(body).encode() if body else None,
                                     headers={"x-goog-api-key": self.key, "Content-Type": "application/json"})
        with urllib.request.urlopen(req, timeout=600) as r:
            return json.loads(r.read())

    def newest(self):
        """The newest Gemini "pro" model this key can ask (audio in)."""
        models = self.call("GET", "models?pageSize=1000").get("models", [])
        ok = [m["name"].split("/")[-1] for m in models if "generateContent" in m.get("supportedGenerationMethods", [])
              and re.match(r"gemini-[\d.]+-pro", m["name"].split("/")[-1]) and not re.search(r"tts|image|embedding|audio|live", m["name"])]
        if not ok:
            sys.exit("no Gemini pro model available to this key; pass --model")
        ver = lambda n: [float(x) for x in re.findall(r"gemini-([\d.]+)", n)[0].split(".") if x] + [0 if "preview" in n or "exp" in n else 1]
        best = max(ok, key=ver)
        print(f"judge: {best}")
        return best

    def ask(self, kind, parts):
        """parts: text strings and (label, mp3 bytes) pairs. Returns the JSON answer."""
        if self.fake:
            return json.loads((self.fake / f"{kind}.json").read_text())
        content = []
        for p in parts:
            if isinstance(p, str):
                content.append({"text": p})
            else:
                content.append({"text": f"[audio {p[0]}]"})
                content.append({"inline_data": {"mime_type": "audio/mp3", "data": base64.b64encode(p[1]).decode()}})
        body = {"contents": [{"role": "user", "parts": content}],
                "generationConfig": {"responseMimeType": "application/json", "temperature": 0.3}}
        for attempt in range(3):
            try:
                r = self.call("POST", f"models/{self.model}:generateContent", body)
                text = "".join(p.get("text", "") for p in r["candidates"][0]["content"]["parts"])
                return json.loads(text)
            except (KeyError, IndexError, json.JSONDecodeError) as e:
                err = e
        raise RuntimeError(f"no usable answer from {self.model}: {err}")


PICK_RULES = """You are a senior game sound designer with excellent taste, choosing sound
effects for a game by ear. Listen to every candidate in full before judging.
Judge each candidate for THIS cue in THIS game: does it read instantly as what
the brief says, does it fit the game's style, is it clean (no noise floor,
clicks, odd tails, lo-fi artefacts, cheap cartoon or retro character), is the
length and attack right for how often it plays, would it still please after
the hundredth time. Be strict: a 7 means you would ship it, below 6 means
reject. If the reference sounds (chosen by the game's director) are given,
match their quality bar and character; they show his taste.

Answer JSON only:
{"ranking": [{"label": "A", "score": 1-10, "why": "short, concrete: what you hear"}],
 "choose": ["labels of 1-3 variants to ship, best first, only scores >= 7"],
 "trim": {"A": {"start": seconds, "end": seconds}},
 "none_fit": true/false,
 "search": ["if none fit: 2-4 short catalog words or families to look for instead"],
 "note": "one line for the sound designer"}"""

MIX_RULES = """You are the game's re-recording mixer with excellent taste. Listen to each
whole scenario mix (three bots playing; calm: first steps into a chapel;
fight: deep in a level with packs; boss: a boss fight) as a player would on a
living-room TV. Judge: does it sound good and expensive, are the players' own
actions and the enemies' telegraphs clear, does anything grate, machine-gun,
mask, pump or sound cheap, is the bed right, do big moments land. Use the
measurements to back what you hear, not instead of hearing it.

You may change mix.json numbers: master db, threshold, ratio, ceiling,
duck_db, duck_threshold; bus faders (db); per sound db, cooldown, jitter,
reverb (a dB move at most 6 per round). You may also name sounds whose
recording is wrong and must be chosen again ("redo"), saying what you hear
and what it should be instead.

Answer JSON only:
{"scores": {"clarity": 1-10, "taste": 1-10, "balance": 1-10, "density": 1-10, "dynamics": 1-10},
 "verdict": "ship" | "tweak" | "rework",
 "summary": "two lines",
 "problems": [{"scenario": "fight", "issue": "what you hear", "at": "seconds or empty"}],
 "changes": [{"target": "master|bus|sound", "name": "...", "field": "db|cooldown|jitter|reverb|threshold|ratio|ceiling|duck_db|duck_threshold", "value": number, "why": "..."}],
 "redo": [{"key": "bolt.fire", "why": "what is wrong", "search": ["words"]}]}"""


# --- pick ----------------------------------------------------------------


def references(cat, brief, picks, key, limit=3):
    """Sounds Joep chose (other keys first in the same family of use), as anchors."""
    refs = []
    for k, sid in picks.items():
        if k == key or sid not in cat:
            continue
        hi = brief["sounds"].get(k, {"len": [0, 2]})["len"][1]
        refs.append((f"reference (director's choice for '{k}': {brief['sounds'].get(k, {}).get('what', k)})", listen_clip(audio_file(cat[sid], cat), min(hi + 0.5, 10))))
        if len(refs) == limit:
            break
    return refs


def pick_one(judge, cat, brief, key, picks, notes=(), extra=(), exclude=()):
    spec = brief["sounds"][key]
    cands = candidates(cat, spec, 6, extra, exclude)
    if key in picks and picks[key] in cat and picks[key] not in [c["id"] for c in cands]:
        cands = [cat[picks[key]]] + cands[:5]
    parts = [PICK_RULES, f"The game: {brief['style']}",
             f"The cue '{key}': {spec['what']}. Role: {spec['role']}. Useful length {spec['len'][0]}-{spec['len'][1]} s."]
    parts += [f"Earlier feedback on this cue from the mix: {n}" for n in notes]
    parts += references(cat, brief, picks, key)
    for i, r in enumerate(cands):
        parts.append((f"candidate {LABELS[i]}", listen_clip(audio_file(r, cat), min(spec["len"][1] + 1.0, 12))))
    v = judge.ask("pick", parts)
    by_label = {LABELS[i]: r for i, r in enumerate(cands)}
    v["candidates"] = {LABELS[i]: r["id"] for i, r in enumerate(cands)}
    v["chosen"] = [by_label[l]["id"] for l in v.get("choose", []) if l in by_label]
    v["trims"] = {by_label[l]["id"]: t for l, t in (v.get("trim") or {}).items() if l in by_label}
    if key in picks and picks[key] in cat:
        # The director's own choice always ships first.
        v["chosen"] = [picks[key]] + [c for c in v["chosen"] if c != picks[key]][:2]
    return v


def pick(judge, keys, notes=None, rounds_dir=None):
    cat, brief = catalog(), json.loads(BRIEF.read_text())
    picks = json.loads(PICKS.read_text()) if PICKS.exists() else {}
    state = load_state()

    def one(key):
        n = (notes or {}).get(key, {})
        v = pick_one(judge, cat, brief, key, picks, [n["why"]] if n else [], n.get("search", []) if n else [])
        if v.get("none_fit") and not v["chosen"]:
            seen = set(v["candidates"].values())
            v2 = pick_one(judge, cat, brief, key, picks, [v.get("note", "")], v.get("search", []), seen)
            v2["first_try"] = v
            v = v2
        best = max((r.get("score", 0) for r in v.get("ranking", [])), default=0)
        print(f"pick {key}: {v['chosen'] or 'nothing fits'} (best {best}/10) {v.get('note', '')}", flush=True)
        return key, v

    with ThreadPoolExecutor(6) as ex:
        for key, v in ex.map(one, keys):
            state[key] = v
            save_state(state)
    return state


def load_state():
    p = OUT / "picks.json"
    return json.loads(p.read_text()) if p.exists() else {}


def save_state(s):
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "picks.json").write_text(json.dumps(s, indent=1))


# --- build ---------------------------------------------------------------


def build():
    """The judge's picks as the game's recordings (app/assets/sounds)."""
    cat, brief, state = catalog(), json.loads(BRIEF.read_text()), load_state()
    ASSETS.mkdir(parents=True, exist_ok=True)
    for old in ASSETS.glob("*.ogg"):
        old.unlink()
    manifest, credits = {}, []
    for key, v in sorted(state.items()):
        lo, hi = brief["sounds"][key]["len"]
        loop = key.startswith("ambience.")
        for n, sid in enumerate(v.get("chosen", [])[:3]):
            row = cat[sid]
            src = audio_file(row, cat)
            t = v.get("trims", {}).get(sid, {})
            start = float(t.get("start", 0) or 0)
            end = float(t.get("end", 0) or 0) or min(float(row.get("duration_s") or hi), hi * (1.0 if loop else 1.2))
            name = f"{key}-{n + 1}.ogg"
            tmp = CACHE / "cut" / f"{key}-{n + 1}.wav"
            tmp.parent.mkdir(parents=True, exist_ok=True)
            fade = min(0.08, (end - start) * 0.2) if not loop else 0.5
            af = f"afade=t=in:d=0.004,afade=t=out:st={max(0.0, end - start - fade):.3f}:d={fade:.3f}"
            if loop:
                af = f"afade=t=in:d={fade},afade=t=out:st={max(0.0, end - start - fade):.3f}:d={fade:.3f}"
            ffmpeg("-ss", f"{start:.3f}", "-to", f"{end:.3f}", "-i", str(src), "-ac", "1", "-ar", "48000", "-af", af, str(tmp))
            loud = momentary_max(tmp)
            if loud < -50:
                print(f"build: {key} {sid} is near silent after its trim ({loud} LUFS): left out")
                continue
            gain = round(max(-24.0, min(24.0, NORM_LUFS - loud)), 1)
            ffmpeg("-i", str(tmp), "-c:a", "libvorbis", "-q:a", "5", str(ASSETS / name))
            manifest.setdefault(key, []).append({"file": name, "gain_db": gain, "looping": loop, "source": sid})
            credits.append(f"- `{name}`: \"{row['title']}\" by {row['user']} ({row['page_url']}), {LICENSES[row['license']]}")
    (ASSETS / "sounds.json").write_text(json.dumps({"sounds": manifest}, indent=1) + "\n")
    (ASSETS / "CREDITS.md").write_text("# Spellstorm recorded sounds\n\nFrom Freesound (freesound.org), chosen by the sound judge (tools/sound_judge.py). All CC0 1.0: no attribution required, listed for provenance and thanks.\n\n" + "\n".join(credits) + "\n")
    size = sum(p.stat().st_size for p in ASSETS.glob("*.ogg"))
    print(f"build: {sum(len(v) for v in manifest.values())} files for {len(manifest)} sounds, {size // 1024} KB in {ASSETS}")


# --- mix -----------------------------------------------------------------

LIMITS = {"db": (-40.0, 20.0, 6.0), "cooldown": (0.0, 2.0, 0.3), "jitter": (0.0, 0.2, 0.05), "reverb": (0.0, 0.6, 0.2),
          "threshold": (-30.0, -3.0, 6.0), "ratio": (1.0, 6.0, 1.5), "ceiling": (-3.0, -0.3, 1.0), "duck_db": (0.0, 15.0, 4.0),
          "duck_threshold": (-40.0, -10.0, 6.0)}
MASTER_DEFAULTS = {"db": 0, "threshold": -12, "ratio": 2.5, "ceiling": -1, "duck_db": 6, "duck_threshold": -24}


def dump_mix(mix):
    one = lambda v: json.dumps(v, separators=(", ", ": "))
    keys = list(mix["sounds"])
    lines = ["{", f'  "master": {one(mix["master"])},', f'  "buses": {one(mix["buses"])},', '  "sounds": {']
    lines += [f'    {json.dumps(k)}: {one(mix["sounds"][k])}' + ("," if i + 1 < len(keys) else "") for i, k in enumerate(keys)]
    return "\n".join(lines + ["  }", "}", ""])


def apply_changes(mix, changes):
    import copy
    out, notes = copy.deepcopy(mix), []
    for c in changes:
        t, name, field = c.get("target"), c.get("name"), c.get("field")
        try:
            value = float(c.get("value"))
        except (TypeError, ValueError):
            notes.append(f"skipped {c}: no number")
            continue
        if field not in LIMITS:
            notes.append(f"skipped {t} {name}.{field}: unknown field")
            continue
        lo, hi, step = LIMITS[field]
        if t == "master" and field in MASTER_DEFAULTS:
            holder, k, d = out["master"], field, MASTER_DEFAULTS[field]
        elif t == "bus" and field == "db" and name in BUSES:
            holder, k, d = out["buses"], name, 0.0
        elif t == "sound" and field in ("db", "cooldown", "jitter", "reverb") and (name or "").split(".")[0] in out["sounds"]:
            holder, k, d = out["sounds"][name.split(".")[0]], field, 0.0
        else:
            notes.append(f"skipped {t} {name}.{field}: not something the judge may change")
            continue
        old = float(holder.get(k, d))
        new = round(max(lo, min(hi, max(old - step, min(old + step, value)))), 3)
        if new != value:
            notes.append(f"{t} {name}.{field}: asked {value}, set {new} (limit)")
        holder[k] = new
    return out, notes


def render(args, mix_path, out_dir):
    cmd = [args.bin] if args.bin else ["cargo", "run", "-q", "--release", "-p", "spellstorm-app", "--bin", "spellstorm", "--"]
    cmd += ["audio", "--out-dir", str(out_dir), "--mix", str(mix_path), "--seconds", str(args.seconds)]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"render failed:\n{r.stderr[-3000:]}")
    metrics = {s: json.loads((out_dir / s / "metrics.json").read_text()) for s in SCENARIOS}
    bad = [l[len("out of bounds: "):] for l in r.stderr.splitlines() if l.startswith("out of bounds: ")]
    return metrics, bad


def mix_round(judge, args, mix, rd, history):
    rd.mkdir(parents=True, exist_ok=True)
    (rd / "mix.json").write_text(dump_mix(mix))
    metrics, bad = render(args, rd / "mix.json", rd)
    parts = [MIX_RULES, "Current mix.json:\n" + dump_mix(mix)]
    if history:
        parts.append("Earlier rounds (your scores and what was changed after them):\n" + json.dumps(history, indent=1))
    if bad:
        parts.append("HARD BOUNDS BROKEN (must be fixed):\n" + "\n".join(bad))
    for s in SCENARIOS:
        m = metrics[s]
        brief_m = {"master": m["master"], "buses": {b: {k: v[k] for k in ("lufs", "share", "masked", "masked_by", "starts_per_s")} for b, v in m["buses"].items()},
                   "busiest": sorted(((k, v["per_s"]) for k, v in m["sounds"].items()), key=lambda x: -x[1])[:8]}
        parts.append(f"Scenario {s}, measurements: " + json.dumps(brief_m))
        mp3 = rd / s / "master.mp3"
        ffmpeg("-i", str(rd / s / "master.wav"), "-b:a", "160k", str(mp3))
        parts.append((f"scenario {s}: the whole mix, {args.seconds:.0f} s", mp3.read_bytes()))
    v = judge.ask("mix", parts)
    (rd / "verdict.json").write_text(json.dumps(v, indent=1))
    return v, metrics, bad


def run(judge, args, keys):
    brief = json.loads(BRIEF.read_text())
    if not args.skip_pick:
        pick(judge, keys)
        build()
        mix = json.loads(MIX.read_text())
        # A recorded sound plays at -20 LUFS plus its role level.
        for k in {k.split(".")[0] for k in load_state()}:
            if k in mix["sounds"] and k in ROLE_DB and not args.keep_levels:
                mix["sounds"][k]["db"] = ROLE_DB[k]
        MIX.write_text(dump_mix(mix))
    mix = json.loads(MIX.read_text())
    history, report = [], ["# Spellstorm sound judge", ""]
    best = None
    for k in range(args.rounds):
        v, metrics, bad = mix_round(judge, args, mix, OUT / f"round-{k}", history)
        score = sum(v["scores"].values())
        line = ", ".join(f"{s} {metrics[s]['master']['lufs']} LUFS" for s in SCENARIOS)
        print(f"mix round {k}: {v['verdict']} {score}/{10 * len(v['scores'])} {v['scores']} ({line})")
        report += [f"## Round {k}: {v['verdict']} ({score})", "", v.get("summary", ""), ""]
        report += [f"- {p.get('scenario')}: {p.get('issue')} {('at ' + p['at']) if p.get('at') else ''}" for p in v.get("problems", [])]
        if not bad and (best is None or score > best[0]):
            best = (score, json.loads(dump_mix(mix)), k)
        if v["verdict"] == "ship" or k + 1 == args.rounds:
            break
        mix, notes = apply_changes(mix, v.get("changes", []))
        report += ["", "Changes:"] + [f"- {c.get('target')} {c.get('name')}.{c.get('field')} = {c.get('value')}: {c.get('why')}" for c in v.get("changes", [])] + [f"- note: {n}" for n in notes]
        redo = {r["key"]: r for r in v.get("redo", []) if r.get("key") in brief["sounds"]}
        if redo:
            report += ["", "Chosen again: " + ", ".join(redo)]
            pick(judge, list(redo), notes=redo)
            build()
        history.append({"round": k, "scores": v["scores"], "changes": v.get("changes", []), "redo": list(redo)})
    if best:
        MIX.write_text(dump_mix(best[1]))
        report += ["", f"Kept round {best[2]}'s mix in sounds/mix.json."]
    (OUT / "report.md").write_text("\n".join(report) + "\n")
    print(f"report: {OUT / 'report.md'}")


def ab(n=3):
    """For the A/B page: per sound the judge's best candidates (and what it
    said), as MP3s in OUT/ab plus OUT/ab/ab.json."""
    cat, brief, state = catalog(), json.loads(BRIEF.read_text()), load_state()
    d = OUT / "ab"
    d.mkdir(parents=True, exist_ok=True)
    rows = []
    for key, v in state.items():
        ranked = sorted(v.get("ranking", []), key=lambda r: -r.get("score", 0))[:n]
        opts = []
        for r in ranked:
            sid = v["candidates"].get(r["label"])
            if not sid:
                continue
            (d / f"{sid}.mp3").write_bytes(listen_clip(audio_file(cat[sid], cat), min(brief["sounds"][key]["len"][1] + 1.0, 12)))
            opts.append({"id": sid, "file": f"{sid}.mp3", "score": r.get("score"), "why": r.get("why", ""), "chosen": sid in v.get("chosen", [])})
        rows.append({"key": key, "what": brief["sounds"][key]["what"], "options": opts})
    (d / "ab.json").write_text(json.dumps(rows, indent=1))
    print(f"ab: {len(rows)} sounds in {d}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("command", choices=["pool", "pick", "build", "mix", "run", "ab"])
    ap.add_argument("--only", help="comma-separated keys from brief.json")
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--seconds", type=float, default=20.0)
    ap.add_argument("--bin", help="a built spellstorm binary (default: cargo run --release)")
    ap.add_argument("--model")
    ap.add_argument("--fake", help="answer from DIR/pick.json and DIR/mix.json (no API)")
    ap.add_argument("--skip-pick", action="store_true", help="run: only the mix rounds")
    ap.add_argument("--keep-levels", action="store_true", help="run: keep mix.json levels for recorded sounds")
    args = ap.parse_args()
    brief = json.loads(BRIEF.read_text())
    keys = args.only.split(",") if args.only else list(brief["sounds"])
    if args.command == "pool":
        cat = catalog()

        def one(k):
            cs = candidates(cat, brief["sounds"][k])
            print(f"{k:18} " + ", ".join(f"{c['id']} {c['title'][:28]!r}" for c in cs), flush=True)

        with ThreadPoolExecutor(8) as ex:
            list(ex.map(one, keys))
        cat.save()
        return
    if args.command == "build":
        return build()
    if args.command == "ab":
        return ab()
    judge = Judge(args.model, args.fake)
    if args.command == "pick":
        pick(judge, keys)
    elif args.command == "mix":
        v, _, bad = mix_round(judge, args, json.loads(MIX.read_text()), OUT / "mix", [])
        print(json.dumps(v, indent=1))
    else:
        run(judge, args, keys)


if __name__ == "__main__":
    main()
