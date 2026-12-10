#!/usr/bin/env python3
"""Spellstorm's sound judge: an AI that listens (docs/audio-mix-judge.md).

Claude cannot hear audio, so the listening is done by Gemini, which takes
audio as input. The loop:

  index  read the text of every CC0 clip of Freesound's LAION 640k set on
         Hugging Face (parquet, no audio) into target/sfx-cache, once.
  pool   find candidates for every sound in sounds/brief.json in that index
         (BM25 over title, tags, description) and download them (cached).
  pick   per sound, every candidate is cut as the game would play it, and
         Gemini listens to them (and to the sounds Joep chose, the taste
         anchor) and ranks them against the brief and the game's style; it
         picks up to three variants, or asks for a new search.
  build  loudness-match the picks' cuts into
         app/assets/sounds/*.ogg + sounds.json (the game plays them; a sound
         without a recording keeps its synth patch) and CREDITS.md.
  mix    render the bot scenarios in the game (`spellstorm audio`), and
         Gemini listens to the whole mix of each with the measurements: it
         scores it, changes mix.json (bounded) and names sounds to redo, which
         go back to pick with its notes.
  run    pool, pick, build, then mix rounds until it says ship.
  ab     export the judge's top candidates per sound for Joep's A/B page.
  hearing  does the judge hear? synthetic clips with known answers, scored
         per model (--model a,b,c).

  python3 games/spellstorm/tools/sound_judge.py run [--rounds 3] [--only bolt,impact]
  python3 games/spellstorm/tools/sound_judge.py pick --only bolt.fire
  python3 games/spellstorm/tools/sound_judge.py mix

Needs GEMINI_API_KEY (or GOOGLE_API_KEY), ffmpeg and (for the index) duckdb.
--model picks the Gemini model (default: the first of PREFERRED the key can
use, chosen by the hearing test). --fake DIR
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
FEEDBACK = GAME / "sounds" / "feedback.json"  # Joep's words per key (and "_all"), from the A/B page
PICKS = GAME / "sounds" / "picks.json"  # Joep's own choices: key -> clip id (fs<freesound id>)
ASSETS = GAME / "app" / "assets" / "sounds"
OUT = ROOT / "target" / "sound-judge"
CACHE = ROOT / "target" / "sfx-cache"
API = "https://generativelanguage.googleapis.com/v1beta"
SCENARIOS = ["calm", "fight", "boss"]
BUSES = ["player", "spells", "enemies", "world", "ui", "ambience"]
LABELS = "ABCDEFGHIJ"
# Judges in order of preference: these heard best in `sound_judge.py hearing`
# (2026-12-02, 4 trials of 7 questions: argon 24/28, carbon 22, neon 22,
# gemini-pro-latest 22; misses are mostly counting fast hits and reverb tails).
PREFERRED = ["gemini-4-argon", "gemini-4-carbon", "gemini-4-neon"]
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
PARQUET = "https://huggingface.co/datasets/" + DATASET + "/resolve/refs%2Fconvert%2Fparquet/default/train/{:04d}.parquet"
PARQUET_FILES = 1352
LICENSES = {0: "CC0 1.0"}  # only sounds that need no attribution and allow any use
INDEX = CACHE / "laion-cc0.json"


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


def is_loop(key):
    """Beds and held sounds loop: level beds, cataclysm beds and their
    element layers, beams."""
    return key.startswith(("ambience.", "cataclysm.", "layer.", "beam", "burning", "ground."))


def build_index():
    """The text of every CC0 clip in the set, read from the dataset's parquet
    files without their audio (DuckDB reads only the text columns over HTTP;
    a few minutes, once). The dataset server's own search covers only a small
    indexed part of the set ("partial"), which left the judge choosing among a
    handful of poor matches ("fire" found a man ordering a taco)."""
    try:
        import duckdb
    except ImportError:
        sys.exit("building the clip index needs duckdb: pip install duckdb")
    local = threading.local()

    def one(i):
        if not hasattr(local, "c"):
            local.c = duckdb.connect()
            local.c.execute("INSTALL httpfs; LOAD httpfs;")
        for attempt in range(5):
            try:
                return local.c.execute(f"SELECT title, description, tags, username, freesound_id, license FROM '{PARQUET.format(i)}'").fetchall()
            except Exception as e:
                err = e
                time.sleep(2 ** attempt)
        raise RuntimeError(f"parquet {i}: {err}")

    print(f"index: reading {PARQUET_FILES} parquet files (text columns only)...", flush=True)
    with ThreadPoolExecutor(24) as ex:
        files = list(ex.map(one, range(PARQUET_FILES)))
    out, row = [], 0
    for rows in files:
        for title, desc, tags, user, fid, lic in rows:
            if lic in LICENSES:
                out.append({"row": row, "id": f"fs{fid}", "title": title or "", "description": (desc or "")[:300],
                            "tags": "|".join(tags or []), "user": user or "", "license": lic})
            row += 1
    INDEX.parent.mkdir(parents=True, exist_ok=True)
    INDEX.write_text(json.dumps(out))
    print(f"index: {len(out)} CC0 clips of {row}")


class Catalog(dict):
    """Every CC0 clip of the Freesound LAION set, by id, searchable by title,
    tags and description (BM25). Download links come from the dataset
    server's rows endpoint by row number (they expire, so fetched when
    needed); the audio is cached in target/sfx-cache/fs."""

    def __init__(self):
        if not INDEX.exists():
            build_index()
        self.lock = threading.Lock()
        rows = json.loads(INDEX.read_text())
        super().__init__({r["id"]: r for r in rows})
        self.extra_path = CACHE / "durations.json"
        extra = json.loads(self.extra_path.read_text()) if self.extra_path.exists() else {}
        for k, d in extra.items():
            if k in self:
                self[k]["duration_s"] = d
        self.docs, self.df = {}, {}
        for r in rows:
            tf = {}
            for w in words(r["title"]):
                tf[w] = tf.get(w, 0) + 3.0
            for w in words(r["tags"].replace("|", " ").replace("-", " ")):
                tf[w] = tf.get(w, 0) + 2.0
            for w in words(r["description"]):
                tf[w] = tf.get(w, 0) + 1.0
            self.docs[r["id"]] = (tf, sum(tf.values()))
            for w in tf:
                self.df[w] = self.df.get(w, 0) + 1
        self.avg = sum(n for _, n in self.docs.values()) / max(1, len(self.docs))

    def save(self):
        with self.lock:
            self.extra_path.parent.mkdir(parents=True, exist_ok=True)
            tmp = self.extra_path.with_suffix(f".{threading.get_ident()}.tmp")
            tmp.write_text(json.dumps({k: v["duration_s"] for k, v in list(self.items()) if "duration_s" in v}))
            tmp.replace(self.extra_path)

    def search(self, query, limit=100):
        """BM25 over title (x3), tags (x2) and description. Clips with every
        query word (singular or plural) come first, then those missing one."""
        import math
        qs = [w for w in words(query) if len(w) > 1]
        if not qs:
            return []
        forms = [{w, w + "s", w[:-1] if w.endswith("s") else w} for w in qs]
        n = len(self.docs)
        need = len(forms) if len(forms) < 2 else len(forms) - 1
        scored = []
        for sid, (tf, dl) in self.docs.items():
            total, hits = 0.0, 0
            for fs in forms:
                f = max(tf.get(w, 0) for w in fs)
                if not f:
                    continue
                hits += 1
                df = max(self.df.get(w, 0) for w in fs)
                idf = math.log(1 + (n - df + 0.5) / (df + 0.5))
                total += idf * f * 2.2 / (f + 1.2 * (0.25 + 0.75 * dl / self.avg))
            if hits >= need:
                # every word first; then the ones missing one word
                scored.append((hits == len(forms), total, sid))
        scored.sort(reverse=True)
        return [self[sid] for _, _, sid in scored[:limit]]

    def src(self, sid):
        """A fresh download link for a clip, by its row in the set."""
        d = ds("rows", offset=self[sid]["row"], length=1)
        row = d["rows"][0]["row"]
        if f"fs{row['freesound_id']}" != sid:
            raise RuntimeError(f"{sid}: row {self[sid]['row']} is fs{row['freesound_id']}; delete {INDEX} to rebuild the index")
        a = row["audio"]
        return a[0]["src"] if isinstance(a, list) else a["src"]


def page_url(row):
    return f"https://freesound.org/s/{row['id'][2:]}/"


_CATALOG = None


def catalog():
    global _CATALOG
    if _CATALOG is None:
        _CATALOG = Catalog()
    return _CATALOG


def audio_file(row, cat=None):
    """The clip as FLAC, downloaded once; its length goes into the catalog."""
    p = CACHE / "fs" / f"{row['id']}.flac"
    if not p.exists():
        fetch_url((cat or catalog()).src(row["id"]), p)
    if "duration_s" not in row:
        r = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(p)], capture_output=True, text=True, errors="replace")
        row["duration_s"] = float(r.stdout.strip() or 0)
        (cat or catalog()).save()
    return p


def words(s):
    return re.findall(r"[a-z]+", s.lower())


# Clips whose own words say they are synthesised: Joep found the first
# picks "too plain synthy" (2026-12-02). Spellstorm's sounds are recorded
# material processed into magic; these never make the pool.
SYNTHY = re.compile(r"synth|8.?bit|chiptune|chip.?tune|retro|arcade|electronic|bleep|beep|sci.?fi|laser|lazer|analog|modular|moog|[sb]fxr|"
                    r"digital|generated|futuristic|robot|glitch|blip|oscillat|sine|square.?wave|saw.?tooth|plugin|vst", re.I)


def candidates(cat, spec, n=6, extra=(), exclude=()):
    """The best n CC0 clips for a brief entry: the search's own ranking over
    its queries (the judge's new words first), a fitting length, at most two
    per uploader so the judge hears a real choice."""
    lo, hi = spec["len"]
    loop = spec.get("loop", False)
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
        if users.get(r["user"], 0) >= 2 or SYNTHY.search(f"{r['title']} {r['tags']} {r['description']}"):
            continue
        try:
            audio_file(r, cat)
        except Exception as e:  # a dead link: the next one
            print(f"  skip {r['id']}: {e}")
            continue
        d = r.get("duration_s", 0)
        if (d < lo + 1.0) if loop else (d < lo * 0.5 or d > max(hi * 6, 6)):
            continue
        users[r["user"]] = users.get(r["user"], 0) + 1
        out.append(r)
        if len(out) == n:
            break
    return out


# --- audio ---------------------------------------------------------------


def ffmpeg(*args, capture=False):
    r = subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error" if not capture else "info", "-y", *args], capture_output=True, text=True, errors="replace")
    if r.returncode != 0:
        raise RuntimeError(f"ffmpeg {' '.join(args)}: {r.stderr[-800:]}")
    return r.stderr


def envelope(path, rate=8000, win=0.005):
    """RMS level per 5 ms window, in dB."""
    import array
    import math
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(path), "-ac", "1", "-ar", str(rate), "-f", "s16le", "-"], capture_output=True).stdout
    x = array.array("h", raw[: len(raw) // 2 * 2])
    w = int(rate * win)
    out = []
    for i in range(0, len(x) - w + 1, w):
        e = sum(v * v for v in x[i:i + w]) / w
        out.append(10 * math.log10(e / 32768.0 ** 2) if e > 0 else -120.0)
    return out, win


def prepare(row, spec, loop, cat=None):
    """A candidate cut the way the game would play it, so the judge hears
    exactly what ships: from its attack (first 5 ms within 30 dB of its peak)
    to where it has died away (100 ms at 40 dB under the peak), at most a quarter over
    the brief's length, with short fades. Beds: a seamless loop of `len`
    seconds. The judge's own sense of time is too coarse for this:
    asked for trims it cut 150-200 ms into sounds that start at 50 ms."""
    lo, hi = spec["len"]
    out = CACHE / "cut" / f"{row['id']}-{hi:g}{'-loop' if loop else ''}{'-rapid' if spec.get('rapid') else ''}.wav"
    if out.exists():
        return out
    out.parent.mkdir(parents=True, exist_ok=True)
    src = audio_file(row, cat)
    if loop:
        return seamless_loop(src, min(float(row.get("duration_s") or hi) - 1.0, hi), out)
    env, w = envelope(src)
    peak = max(env) if env else -120
    on = next((i for i, e in enumerate(env) if e >= peak - 30), 0)
    # the end: where it has stayed 40 dB under the peak for 100 ms (so a file
    # with several takes yields only the first)
    rapid = spec.get("rapid", False)
    last, quiet = len(env) - 1, 0
    for i in range(on, len(env)):
        quiet = quiet + 1 if env[i] < peak - (30 if rapid else 40) else 0
        if quiet == (6 if rapid else 20):
            last = i - quiet
            break
    if rapid:
        # one event only: stop where a second hit starts (the level fell
        # 18 dB below the first hit's peak and comes back up 12 dB)
        top, low = on, None
        for i in range(on, last + 1):
            if low is None:
                if env[i] > env[top]:
                    top = i
                elif env[i] < env[top] - 18:
                    low = i
            elif env[i] < env[low]:
                low = i
            elif env[i] > env[low] + 12 and low - on >= 12:
                last = low
                break
    start = max(0.0, on * w - 0.005)
    length = min(max((last + 1) * w + 0.02 - start, lo, 0.08), hi if rapid else hi * 1.25)
    fade = min(0.15, max(0.03, length * 0.25))
    af = f"atrim=start={start:.3f}:duration={length:.3f},asetpts=PTS-STARTPTS,afade=t=in:d=0.003,afade=t=out:st={max(0.0, length - fade):.3f}:d={fade:.3f}"
    ffmpeg("-i", str(src), "-ac", "1", "-ar", "48000", "-af", af, "-c:a", "pcm_s16le", str(out))
    return out


def seamless_loop(src, length, out, xfade=1.0, rate=48000):
    """A bed that loops without a seam: `length` seconds whose first second
    is crossfaded (equal power) with the second after its end, so the last
    sample runs straight on into the first."""
    import array
    import math
    import wave
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(src), "-t", f"{length + xfade:.3f}", "-ac", "1", "-ar", str(rate), "-f", "s16le", "-"], capture_output=True).stdout
    x = array.array("h", raw[: len(raw) // 2 * 2])
    n, xn = int(length * rate), int(xfade * rate)
    n = min(n, len(x) - xn)
    y = array.array("h", x[:n])
    for i in range(xn):
        t = i / xn
        y[i] = max(-32768, min(32767, int(x[i] * math.sqrt(t) + x[n + i] * math.sqrt(1 - t))))
    with wave.open(str(out), "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(rate)
        f.writeframes(y.tobytes())
    return out


def rapid_fire(path, n=6, every=0.2):
    """The clip as a player holding fire hears it: n shots, `every` s apart."""
    out = CACHE / "listen" / f"{path.stem}-x{n}.mp3"
    if not out.exists():
        out.parent.mkdir(parents=True, exist_ok=True)
        gain = norm_gain(path)
        ins = []
        for _ in range(n):
            ins += ["-i", str(path)]
        mix = ";".join(f"[{k}]adelay={int(k * every * 1000)}[d{k}]" for k in range(n)) + ";" + "".join(f"[d{k}]" for k in range(n)) + f"amix=inputs={n}:normalize=0,volume={gain}dB,alimiter=limit=0.95:level=false"
        ffmpeg(*ins, "-filter_complex", mix, "-ac", "1", "-b:a", "128k", str(out))
    return out.read_bytes()


def listen_clip(path, seconds=60.0, level=True):
    """What the judge hears: mono MP3, at most `seconds`, brought to the
    level the game plays it at (loudest 400 ms at -20 LUFS), so a quiet
    recording is judged as it will sound, not as a whisper."""
    out = CACHE / "listen" / f"{path.stem}-{seconds:.1f}{'-n' if level else ''}.mp3"
    if not out.exists():
        out.parent.mkdir(parents=True, exist_ok=True)
        gain = norm_gain(path) if level else 0.0
        # padded to 0.5 s: Gemini refuses very short MP3s as "malformed"
        ffmpeg("-i", str(path), "-t", f"{seconds:.2f}", "-af", f"volume={gain}dB,alimiter=limit=0.95:level=false,apad=whole_dur=0.5", "-ac", "1", "-b:a", "128k", str(out))
    return out.read_bytes()


def norm_gain(path):
    """dB that brings a file's loudest 400 ms to NORM_LUFS (at most +30)."""
    return round(max(-24.0, min(30.0, NORM_LUFS - momentary_max(path))), 1)


def momentary_max(path):
    """The loudest 400 ms (LUFS) of a file, by ffmpeg's ebur128."""
    # padded: ebur128 needs 400 ms of signal to say anything, and most
    # effects are shorter (they all measured -120 and were left out)
    log = ffmpeg("-nostats", "-i", str(path), "-af", "apad=whole_dur=0.5,ebur128", "-f", "null", "-", capture=True)
    ms = [float(m) for m in re.findall(r"M:\s*(-?[\d.]+)", log)]
    return max(ms) if ms else -70.0


# --- Gemini --------------------------------------------------------------


class Judge:
    def __init__(self, model=None, fake=None):
        self.fake = pathlib.Path(fake) if fake else None
        self.key = os.environ.get("GEMINI_API_KEY") or os.environ.get("GOOGLE_API_KEY")
        if not self.fake and not self.key:
            sys.exit("set GEMINI_API_KEY (or use --fake DIR)")
        self.lock, self.audio_tokens, self.calls = threading.Lock(), 0, 0
        self.model = model or (None if self.fake else self.newest())

    def call(self, method, path, body=None):
        req = urllib.request.Request(f"{API}/{path}", method=method, data=json.dumps(body).encode() if body else None,
                                     headers={"x-goog-api-key": self.key, "Content-Type": "application/json"})
        for attempt in range(6):
            try:
                with urllib.request.urlopen(req, timeout=600) as r:
                    return json.loads(r.read())
            except urllib.error.HTTPError as e:
                if e.code not in (429, 500, 502, 503, 504) or attempt == 5:
                    raise RuntimeError(f"Gemini {e.code}: {e.read()[:500].decode(errors='replace')}")
                time.sleep(min(60, 5 * 2 ** attempt))
            except (urllib.error.URLError, TimeoutError):
                if attempt == 5:
                    raise
                time.sleep(10)

    def newest(self):
        """The model that heard best in `sound_judge.py hearing` (PREFERRED),
        else the newest Gemini "pro" model this key can ask."""
        models = self.call("GET", "models?pageSize=1000").get("models", [])
        names = {m["name"].split("/")[-1] for m in models if "generateContent" in m.get("supportedGenerationMethods", [])}
        for m in PREFERRED:
            if m in names:
                print(f"judge: {m}")
                return m
        ok = [n for n in names if re.match(r"gemini-[\d.]+-pro", n) and not re.search(r"tts|image|embedding|audio|live|customtools", n)]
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
                text = "".join(p.get("text", "") for p in r["candidates"][0]["content"]["parts"] if not p.get("thought"))
                v = json.loads(text)
                # Proof that it got sound, not just words: the audio tokens it was given.
                heard = sum(d.get("tokenCount", 0) for d in r.get("usageMetadata", {}).get("promptTokensDetails", []) if d.get("modality") == "AUDIO")
                if isinstance(v, dict):
                    v["_audio_tokens"] = heard
                with self.lock:
                    self.audio_tokens += heard
                    self.calls += 1
                return v
            except (KeyError, IndexError, json.JSONDecodeError) as e:
                err = e
        raise RuntimeError(f"no usable answer from {self.model}: {err}")


PICK_RULES = """You are a senior game sound designer with excellent taste, choosing sound
effects for a game by ear. Listen to every candidate in full before judging.
Judge each candidate for THIS cue in THIS game: does it read instantly as what
the brief says, does it fit the game's style, is it clean (no noise floor,
clicks, odd tails, lo-fi artefacts, cheap cartoon or retro character), is the
length and attack right for how often it plays (each candidate is already
cut as the game would play it: from its attack, fades on), would it still please after
the hundredth time. Be strict: a 7 means you would ship it, below 6 means
reject. If the reference sounds (chosen by the game's director) are given,
match their quality bar and character; they show his taste.

SYNTHETIC IS A FAIL. The game's director rejected the first picks as "too
plain synthy". Mark every candidate whose sound is made by a synthesizer or
oscillator (pure or buzzy tones, sweeps, zaps, beeps, chirps, lasers, plain
filtered noise, anything that sounds electronic, sci-fi or like a video game
from the 90s) as "synthetic": true and score it 4 at most, however clean it
is. Good magic here is recorded physical material (air, fire, water, stone,
glass, metal, wood, cloth, creatures, real instruments like bells and bowls)
with character and texture, processed but still organic.

Answer JSON only:
{"ranking": [{"label": "A", "score": 1-10, "synthetic": true/false, "why": "short, concrete: what you hear"}],
 "choose": ["labels of 1-3 variants to ship, best first, only scores >= 7"],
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


def director_notes():
    """Joep's written feedback from the A/B page: {key: text, "_all": text}."""
    return json.loads(FEEDBACK.read_text()) if FEEDBACK.exists() else {}


def references(cat, brief, picks, key, limit=3):
    """Sounds Joep chose (other keys first in the same family of use), as anchors."""
    refs = []
    for k, sid in picks.items():
        if k == key or sid not in cat:
            continue
        spec = brief["sounds"].get(k, {"len": [0.1, 2]})
        refs.append((f"reference (director's choice for '{k}': {spec.get('what', k)})", listen_clip(prepare(cat[sid], spec, is_loop(k), cat), 10)))
        if len(refs) == limit:
            break
    return refs


def pick_one(judge, cat, brief, key, picks, notes=(), extra=(), exclude=()):
    spec = brief["sounds"][key]
    spec = dict(spec, loop=is_loop(key))
    cands = candidates(cat, spec, 8, extra, exclude)
    if key in picks and picks[key] in cat and picks[key] not in [c["id"] for c in cands]:
        cands = [cat[picks[key]]] + cands[:7]
    parts = [PICK_RULES, f"The game: {brief['style']}",
             f"The cue '{key}': {spec['what']}. Role: {spec['role']}. Useful length {spec['len'][0]}-{spec['len'][1]} s."]
    if spec.get("rapid"):
        parts.append("RAPID FIRE: this plays several times a second while a player holds the button. It must be ONE short, "
                     "single event (one drop, one puff, one crack, one small magic ball), with a fast attack and no build-up, "
                     "no second hit, no splash cascade, no long whoosh or tail. You hear each candidate alone and then fired 6 "
                     "times at 5 per second: if the repeats smear, stutter, machine-gun or tire the ear, score it 4 at most.")
    fb = director_notes()
    if fb.get(key):
        parts.append(f"THE DIRECTOR'S OWN WORDS on '{key}' (they outrank everything else): {fb[key]}")
    if fb.get("_all"):
        parts.append(f"The director on all sounds: {fb['_all']}")
    parts += [f"Earlier feedback on this cue from the mix: {n}" for n in notes]
    parts += references(cat, brief, picks, key)
    for i, r in enumerate(cands):
        cut = prepare(r, spec, is_loop(key), cat)
        parts.append((f"candidate {LABELS[i]}", listen_clip(cut)))
        if spec.get("rapid"):
            parts.append((f"candidate {LABELS[i]}, fired 6 times at 5 per second as in play", rapid_fire(cut)))
    v = judge.ask("pick", parts)
    by_label = {LABELS[i]: r for i, r in enumerate(cands)}
    v["candidates"] = {LABELS[i]: r["id"] for i, r in enumerate(cands)}
    synth = {r.get("label") for r in v.get("ranking", []) if r.get("synthetic")}
    v["chosen"] = [by_label[l]["id"] for l in v.get("choose", []) if l in by_label and l not in synth]
    if key in picks and picks[key] in cat:
        # The director's own choice always ships first.
        v["chosen"] = [picks[key]] + [c for c in v["chosen"] if c != picks[key]][:2]
    # A cue may ask for fewer variants than three ("variants" in the brief):
    # Joep wanted one deflect ting, varied by pitch, not different sounds.
    v["chosen"] = v["chosen"][: spec.get("variants", 3)]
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
        if not v["chosen"]:
            # Still nothing at 7: the best recording at 6 beats the synth
            # patch it would fall back to (the judge rates those 3-4). Marked
            # as a stopgap for the A/B page.
            tries = [v] + ([v["first_try"]] if "first_try" in v else [])
            best6 = max(((r.get("score", 0), t["candidates"].get(r["label"])) for t in tries for r in t.get("ranking", []) if not r.get("synthetic")), default=(0, None))
            if best6[0] >= 6 and best6[1]:
                v["chosen"], v["stopgap"] = [best6[1]], True
        best = max((r.get("score", 0) for r in v.get("ranking", [])), default=0)
        print(f"pick {key}: {v['chosen'] or 'nothing fits'}{' (stopgap)' if v.get('stopgap') else ''} (best {best}/10) {v.get('note', '')}", flush=True)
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
        loop = is_loop(key)
        for n, sid in enumerate(v.get("chosen", [])[:3]):
            row = cat[sid]
            name = f"{key}-{n + 1}.ogg"
            tmp = prepare(row, brief["sounds"][key], loop, cat)
            loud = momentary_max(tmp)
            if loud < -60:
                print(f"build: {key} {sid} is near silent ({loud} LUFS): left out")
                continue
            gain = norm_gain(tmp)
            ffmpeg("-i", str(tmp), "-c:a", "libvorbis", "-q:a", "5", str(ASSETS / name))
            manifest.setdefault(key, []).append({"file": name, "gain_db": gain, "looping": loop, "source": sid})
            credits.append(f"- `{name}`: \"{row['title']}\" by {row['user']} ({page_url(row)}), {LICENSES[row['license']]}")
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
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, errors="replace")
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
    fb = director_notes()
    if fb:
        parts.append("The director's own feedback (outranks your taste; name sounds to redo when he rejects them):\n" + json.dumps(fb, indent=1))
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
            (d / f"{sid}.mp3").write_bytes(listen_clip(prepare(cat[sid], brief["sounds"][key], is_loop(key), cat)))
            opts.append({"id": sid, "file": f"{sid}.mp3", "score": r.get("score"), "why": r.get("why", ""), "chosen": sid in v.get("chosen", [])})
        rows.append({"key": key, "what": brief["sounds"][key]["what"], "options": opts})
    (d / "ab.json").write_text(json.dumps(rows, indent=1))
    print(f"ab: {len(rows)} sounds in {d}")


# --- hearing test --------------------------------------------------------


def hearing(models, trials=3, seed=1):
    """Does the judge really hear? Synthetic clips with known answers, the
    things a sound designer listens for: how many hits, rising or falling,
    which is higher, which is distorted, which has hiss, which has the sharp
    attack, which has the reverb tail. Scored per model; the labels and
    clip order are random, so text alone cannot answer."""
    import random
    rnd = random.Random(seed)
    d = OUT / "hearing"
    d.mkdir(parents=True, exist_ok=True)

    def synth(name, src, af=None):
        f = d / f"{name}.mp3"
        ffmpeg("-f", "lavfi", "-i", src, *(["-af", af] if af else []), "-ac", "1", "-ar", "44100", "-b:a", "128k", str(f))
        return f.read_bytes()

    def tone(hz, dur=0.6):
        return f"aevalsrc='0.5*sin(2*PI*{hz}*t)+0.25*sin(2*PI*{hz * 2}*t)+0.12*sin(2*PI*{hz * 3}*t)':d={dur}"

    def trial(t):
        qs, parts, answers = [], [], {}
        n = rnd.randint(3, 7)
        parts.append(("count", synth(f"{t}-count", f"aevalsrc='if(lt(mod(t,0.33),0.08),sin(2*PI*600*t)*exp(-30*mod(t,0.33)),0)':d={n * 0.33 - 0.2:.2f}")))
        qs.append("count: how many separate hits do you hear? (a number)")
        answers["count"] = n
        up = rnd.random() < 0.5
        parts.append(("swell", synth(f"{t}-swell", "anoisesrc=d=2:c=pink:a=0.5", "afade=t=in:d=1.9" if up else "afade=t=out:st=0.05:d=1.9")))
        qs.append("swell: does its loudness rise or fall over time? (rise/fall)")
        answers["swell"] = "rise" if up else "fall"
        for q, a_src, b_src, text in [
            ("higher", (tone(330), None), (tone(330 * 2 ** (rnd.choice([4, 5, 7]) / 12)), None), "which of the two is higher in pitch?"),
            ("distorted", (tone(220), "volume=0.9"), (tone(220), "volume=8,asoftclip=type=hard:threshold=0.25,volume=2.5"), "which of the two is distorted (clipped, crunchy)?"),
            ("hiss", (tone(440), None), ("aevalsrc='0.5*sin(2*PI*440*t)+0.06*(random(0)*2-1)':d=0.6", None), "which of the two has a hiss / noise floor under it?"),
            ("attack", (tone(300, 0.8), "afade=t=in:d=0.35,afade=t=out:st=0.5:d=0.3"), (tone(300, 0.8), "afade=t=out:st=0.05:d=0.75"), "which of the two starts with a sharp attack (the other fades in softly)?"),
            ("tail", (tone(500, 1.5), "afade=t=out:st=0.02:d=0.12"), (tone(500, 1.5), "afade=t=out:st=0.02:d=0.12,aecho=0.8:0.85:47|89|131|173:0.6|0.5|0.4|0.3"), "which of the two has a reverb / echo tail after the hit?"),
        ]:
            flip = rnd.random() < 0.5
            first, second = (b_src, a_src) if flip else (a_src, b_src)
            # the "b" source is always the true answer
            parts.append((f"{q} 1", synth(f"{t}-{q}-1", first[0], first[1])))
            parts.append((f"{q} 2", synth(f"{t}-{q}-2", second[0], second[1])))
            qs.append(f"{q}: {text} (1 or 2)")
            answers[q] = 1 if flip else 2
        return qs, parts, answers

    trials_data = [trial(t) for t in range(trials)]
    scores = {}
    for m in models:
        judge = Judge(m)
        got = total = 0
        for qs, parts, answers in trials_data:
            prompt = ("Listen carefully to each labelled audio clip and answer these questions from what you hear:\n"
                      + "\n".join(qs) + "\nAnswer JSON only, one key per question: {" + ", ".join(f'\"{k}\": ...' for k in answers) + "}")
            try:
                v = judge.ask("hearing", [prompt] + parts)
            except Exception as e:
                print(f"{m}: {e}")
                break
            for k, a in answers.items():
                total += 1
                x = str(v.get(k, "")).strip().lower()
                ok = x == str(a) or (isinstance(a, int) and re.match(rf"^{a}\b", x) is not None)
                got += ok
                if not ok:
                    print(f"  {m} trial miss {k}: said {x!r}, was {a}")
        scores[m] = (got, total, judge.audio_tokens)
        print(f"hearing {m}: {got}/{total} right ({judge.audio_tokens} audio tokens heard)", flush=True)
    (d / "scores.json").write_text(json.dumps(scores, indent=1))
    return scores


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("command", choices=["pool", "pick", "build", "mix", "run", "ab", "hearing", "index"])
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
    if args.command == "index":
        return build_index()
    if args.command == "hearing":
        return hearing((args.model or ",".join(PREFERRED + ["gemini-3.1-pro-preview", "gemini-pro-latest"])).split(","), args.rounds)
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
