#!/usr/bin/env python3
"""Spellstorm's sounds from a professional library, chosen by Joep's ears.

The listening judge (sound_judge.py) chose among amateur Freesound
recordings with Gemini's taste; Joep found both too poor (2026-12-02). This
tool flips it: the source is the Sonniss GDC Game Audio Bundles (studio sound
effects, free, royalty-free for use in games; the yearly bundles are mirrored
file by file on archive.org), the machine does the legwork and Joep decides.

  index   list every sound file of the bundles on archive.org (names only)
          into target/sonniss/index.json, once.
  pool    per cue in sounds/brief.json: search the file names (BM25 over
          the words of pack and file name, with QUERIES below), download the
          start of each hit (archive.org's MP3, by HTTP range), split it into
          its separate takes, keep takes that fit the cue (rapid cues: one
          short hit), level each to how the game plays it (loudest 400 ms at
          -20 LUFS) and write target/sound-picker/pool.json + MP3s for the
          picking page. Beds: a seamless 20 s loop.
  apply   Joep's picks (sounds/picks.json: key -> [take ids], or "none")
          become app/assets/sounds/*.ogg + sounds.json + CREDITS.md, cut from
          the lossless file.

  python3 games/spellstorm/tools/sound_picker.py pool [--only bolt,impact] [--per 8]
  python3 games/spellstorm/tools/sound_picker.py apply

Other games use it with `--game games/NAME` (Downhill Rush does): the game
needs a sounds/brief.json like Spellstorm's, with the words to search for
under each cue's "q", "loop": true on its beds, and optionally its own
"never" (a regular expression of file names to leave out; the default
keeps people, cars and city life out, which suits a wizard game only).
For a Luau game (one with a main.luau) `apply` writes the cuts to
assets/audio/*.ogg and the game's samples.lock, so `sound.play("cue")`
plays them (engine/docs/audio.md, "Recorded samples").

  python3 games/spellstorm/tools/sound_picker.py --game games/downhill-rush pool

License: Sonniss allows the sounds in games and other productions, with no
attribution; it does not allow passing the library itself around. So the
picked cuts ship inside the game; keep large numbers of raw files out of
public repositories.
"""
import argparse
import array
import json
import math
import pathlib
import re
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import sound_judge as sj  # noqa: E402  (shared audio helpers)

ROOT = sj.ROOT
GAME = sj.GAME
BRIEF = sj.BRIEF
PICKS = sj.PICKS
ASSETS = sj.ASSETS
DIR = ROOT / "target" / "sonniss"
OUT = ROOT / "target" / "sound-picker"


def use_game(path):
    """Work on another game's brief, picks and assets."""
    global GAME, BRIEF, PICKS, ASSETS, OUT
    GAME = (ROOT / path).resolve() if not pathlib.Path(path).is_absolute() else pathlib.Path(path)
    BRIEF = GAME / "sounds" / "brief.json"
    PICKS = GAME / "sounds" / "picks.json"
    luau = (GAME / "main.luau").exists()
    ASSETS = GAME / "assets" / "audio" if luau else GAME / "app" / "assets" / "sounds"
    OUT = ROOT / "target" / f"sound-picker-{GAME.name}"


def is_loop(key, spec=None):
    return key.startswith("ambience.") or bool((spec or {}).get("loop"))
INDEX = DIR / "index.json"
ITEMS = [f"sonniss-gdc-{y}-game-audio-bundle-normalized" for y in (2015, 2016, 2017, 2018, 2019, 2020, 2023, 2024, 2026)] + [
    "game-audio-monthly", "game-audio-gdcpart-6", "game-audio-gdcpart-3"]
RATE = 48000
TEXT_MODEL = "gemini-3.8-flash"  # reads file names only

# Words to look for per cue, in the libraries' own naming (UCS-style file
# names: "WHSH_Whoosh Short 06", "Magic_Spells_CastShort_..."). The brief's
# own queries are added after these.
QUERIES = {
    "bolt": ["magic whoosh short", "whoosh short", "spell cast short", "magic shot", "swish"],
    "bolt.fire": ["fire whoosh", "fire burst", "flame whoosh", "fire ignite", "torch whoosh"],
    "bolt.frost": ["ice shard", "ice crack", "glass shard", "ice impact", "frost"],
    "bolt.water": ["water drop", "single drip", "droplet", "drip", "water plop"],
    "bolt.lightning": ["electricity zap", "spark", "electric arc", "crackle"],
    "bolt.earth": ["rock throw", "stone impact", "rock hit", "pebble"],
    "bolt.air": ["whoosh short", "air whoosh", "swish", "wind whoosh"],
    "bolt.poison": ["acid sizzle", "slime", "bubble", "squelch"],
    "bolt.void": ["dark magic", "reverse whoosh", "magic dark", "void"],
    "cast": ["magic cast", "spell cast", "magic whoosh", "cloth whoosh"],
    "cast_plant": ["magic rune", "stone grind", "earth magic", "rock slide"],
    "cast_enchant": ["sword unsheathe", "metal ring", "magic shimmer", "blade"],
    "cast_nova": ["magic charge", "charge up", "riser", "reverse whoosh"],
    "load": ["glass clink", "crystal", "small bell", "magic sparkle"],
    "no_mana": ["fizzle", "extinguish", "steam hiss", "spell fail"],
    "shake": ["sparks", "crackle", "rattle", "fire crackle"],
    "roll": ["cloth whoosh", "body roll", "dodge", "foley cloth"],
    "swing": ["sword swing", "staff swing", "whoosh swing", "swish"],
    "deflect": ["parry", "sword clash", "metal ring", "ricochet"],
    "drink": ["gulp", "potion", "drink", "bottle"],
    "soul": ["magic sparkle", "chime", "singing bowl", "ethereal"],
    "hurt": ["body hit", "punch impact", "flesh hit", "hit grunt"],
    "wizard_down": ["body fall", "death", "body drop", "collapse"],
    "revive": ["magic heal", "singing bowl", "choir", "magic sparkle"],
    "impact": ["magic impact", "impact short", "punch impact", "hit"],
    "impact.fire": ["fire impact", "fire burst", "fireball impact", "flame burst"],
    "impact.frost": ["ice break", "ice impact", "glass break", "ice crack"],
    "impact.water": ["water splash", "splash", "water impact", "splat"],
    "impact.lightning": ["electric impact", "electricity zap", "spark", "shock"],
    "impact.earth": ["rock impact", "stone impact", "rock break", "debris"],
    "impact.air": ["air impact", "wind gust", "air burst", "whoosh impact"],
    "impact.poison": ["acid", "squelch", "slime", "sizzle"],
    "impact.void": ["dark impact", "magic impact dark", "implode", "reverse"],
    "boom": ["explosion", "explosion fire", "blast", "explosion medium"],
    "nova": ["magic explosion", "shockwave", "magic blast", "explosion"],
    "thunder": ["thunder", "thunder crack", "lightning strike", "thunderclap"],
    "zap": ["electricity zap", "electric arc", "spark", "zap"],
    "land": ["heavy impact", "rock fall", "boulder", "thud"],
    "splat": ["splat", "squelch", "gore", "wet impact"],
    "spikes": ["ice crack", "rock crack", "ground crack", "spike"],
    "enemy_shot": ["spit", "creature spit", "arrow whoosh", "projectile"],
    "monster_melee": ["creature attack", "monster attack", "claw", "bite"],
    "slam": ["ground slam", "heavy impact", "stomp", "slam"],
    "boss_slam": ["huge impact", "giant stomp", "massive impact", "earthquake"],
    "monster_dash": ["creature growl", "monster growl", "roar", "creature attack"],
    "lob": ["throw whoosh", "spit", "throw", "slime throw"],
    "boss_wind": ["monster roar", "creature roar", "riser", "growl deep"],
    "monster_die": ["monster death", "creature death", "death", "creature pain"],
    "summon": ["magic summon", "portal", "dark magic", "stone grind"],
    "prop_break": ["wood break", "crate break", "barrel break", "stone break"],
    "prop_chip": ["wood hit", "wood knock", "stone hit", "knock"],
    "banner": ["gong", "taiko", "drum hit", "cinematic hit"],
    "tome": ["book page", "page turn", "book close", "paper"],
    "toast": ["click wood", "click", "tap", "ui click"],
    "level_start": ["gong", "bell", "horn", "drum hit"],
    "you_died": ["gong", "bell toll", "church bell", "low drum"],
    "victory": ["bell", "bells", "gong", "choir"],
    "ambience.chapel": ["church interior", "cathedral", "castle interior", "hall interior", "room tone", "dungeon", "dark ambience"],
    "ambience.catacombs": ["dungeon", "crypt", "cave drip", "tomb", "dark ambience", "cave"],
    "ambience.isles": ["ocean waves", "sea", "waves", "coast"],
    "ambience.caves": ["cave", "cave drip", "cave water", "underground"],
    "ambience.keep": ["blizzard", "wind cold", "wind howl", "winter wind"],
    "ambience.pit": ["lava", "fire crackle", "volcano", "fire"],
}


def words(s):
    s = re.sub(r"([a-z])([A-Z])", r"\1 \2", s)
    return re.findall(r"[a-z]+", s.lower())


# Never: people (the game has no voices), comedy, city life; and, outside
# the beds, recordings of whole places.
NEVER = re.compile(r"\b(male|female|man|woman|child|kid|walla|voice|voices|vocal|vox|speech|talk|laugh|funky|cartoon|comedy|"
                   r"toon|traffic|city|car|vehicle|crowd|\d+.?bit|chiptune|ui|interface|notification|phone)\b", re.I)
AMBIENT = re.compile(r"\b(amb|ambience|ambiences|ambient|atmo|atmos|atmosphere|soundscape|roomtone|room tone|loop|bed)", re.I)
EXCLUDE = {"ambience.chapel": re.compile(r"bell|street|town|village|birds|service", re.I)}
MONSTER = {"monster_die", "monster_melee", "monster_dash", "boss_wind", "hurt"}


# --- index ---------------------------------------------------------------


def build_index():
    out, seen = [], set()
    for item in ITEMS:
        d = json.loads(urllib.request.urlopen(f"https://archive.org/metadata/{item}", timeout=120).read())
        names = {f["name"] for f in d.get("files", [])}
        n = 0
        for f in d.get("files", []):
            nm = f["name"]
            if not nm.lower().endswith(".wav"):
                continue
            base = nm.rsplit("/", 1)[-1].lower()
            if base in seen:
                continue
            seen.add(base)
            stem = nm.rsplit(".", 1)[0]
            out.append({"item": item, "name": nm, "size": int(f.get("size", 0)),
                        "flac": stem + ".flac" if stem + ".flac" in names else None,
                        "mp3": stem + ".mp3" if stem + ".mp3" in names else None})
            n += 1
        print(f"index: {item}: {n} files", flush=True)
    DIR.mkdir(parents=True, exist_ok=True)
    INDEX.write_text(json.dumps(out))
    print(f"index: {len(out)} files")


class Library:
    def __init__(self):
        if not INDEX.exists():
            build_index()
        self.rows = [r for r in json.loads(INDEX.read_text()) if r.get("mp3")]
        self.docs, self.df = [], {}
        for r in self.rows:
            tf = {}
            for w in words(r["name"]):
                tf[w] = tf.get(w, 0) + 1
            self.docs.append(tf)
            for w in tf:
                self.df[w] = self.df.get(w, 0) + 1

    def search(self, query, limit=30):
        qs = [w for w in words(query) if len(w) > 1]
        forms = [{w, w + "s", w + "es", w[:-1] if w.endswith("s") else w} for w in qs]
        n = len(self.docs)
        need = len(forms) if len(forms) < 3 else len(forms) - 1
        hits = []
        for i, tf in enumerate(self.docs):
            got, score = 0, 0.0
            for fs in forms:
                if any(w in tf for w in fs):
                    got += 1
                    score += math.log(n / (1 + max(self.df.get(w, 0) for w in fs)))
            if got >= need and got:
                if sj.SYNTHY.search(self.rows[i]["name"]):
                    continue
                hits.append((got == len(forms), score, i))
        hits.sort(reverse=True)
        return [self.rows[i] for _, _, i in hits[:limit]]


# --- audio ---------------------------------------------------------------


def fetch(row, kind="mp3", max_bytes=4_000_000):
    """The start of a file (MP3: first ~3 minutes; enough for the takes)."""
    name = row[kind]
    dest = DIR / "files" / row["item"] / (name if kind == "mp3" else name)
    if dest.exists():
        return dest
    dest.parent.mkdir(parents=True, exist_ok=True)
    url = f"https://archive.org/download/{row['item']}/" + urllib.parse.quote(name)
    headers = {"User-Agent": "spellstorm-sound-picker"}
    if kind == "mp3" and max_bytes:
        headers["Range"] = f"bytes=0-{max_bytes - 1}"
    for attempt in range(5):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=300) as r:
                data = r.read()
            tmp = dest.with_suffix(dest.suffix + ".part")
            tmp.write_bytes(data)
            tmp.replace(dest)
            return dest
        except (urllib.error.URLError, TimeoutError):
            if attempt == 4:
                raise
            time.sleep(5 * (attempt + 1))
    return dest


def pcm(path, seconds=None):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(path), *(["-t", str(seconds)] if seconds else []),
                          "-ac", "1", "-ar", str(RATE), "-f", "s16le", "-"], capture_output=True).stdout
    return array.array("h", raw[: len(raw) // 2 * 2])


def env_db(x, win):
    out = []
    for i in range(0, len(x) - win + 1, win):
        e = sum(v * v for v in x[i:i + win]) / win
        out.append(10 * math.log10(e / 32768.0 ** 2) if e > 0 else -120.0)
    return out


def takes(path, spec):
    """The separate takes in a file: (start s, length s) of each event that
    fits the cue. Events are split where the level stays 35 dB under the
    loudest moment for 120 ms; a take ends where it has died 40 dB under its
    own peak (rapid cues: 30 dB, and only its first hit)."""
    lo, hi = spec["len"]
    rapid = spec.get("rapid", False)
    x = pcm(path, 200)
    w = int(RATE * 0.005)
    env = env_db(x, w)
    if not env:
        return []
    top = max(env)
    floor = sorted(env)[len(env) // 10]
    thr = max(top - 35, floor + 10)
    events, i, n = [], 0, len(env)
    while i < n:
        if env[i] < thr:
            i += 1
            continue
        s, quiet, j = i, 0, i
        while j < n and quiet < 24:
            quiet = quiet + 1 if env[j] < thr else 0
            j += 1
        events.append((s, j - quiet))
        i = j
    out = []
    for s, e in events:
        pk = max(env[s:e + 1])
        if pk < top - 20:
            continue  # a faint take: a breath, a handling noise
        end, q = e, 0
        for k in range(s, min(n, e + int(1.5 / 0.005))):
            q = q + 1 if env[k] < pk - (30 if rapid else 40) else 0
            if q == (6 if rapid else 20):
                end = k - q
                break
        if rapid:
            # one hit: stop at a second attack
            t, low = s, None
            for k in range(s, end + 1):
                if low is None:
                    if env[k] > env[t]:
                        t = k
                    elif env[k] < env[t] - 18:
                        low = k
                elif env[k] < env[low]:
                    low = k
                elif env[k] > env[low] + 12 and low - s >= 12:
                    end = low
                    break
        start = max(0.0, s * 0.005 - 0.005)
        length = (end + 1) * 0.005 + 0.02 - start
        if length < max(lo * 0.6, 0.08):
            continue  # longer ones are cut to length, with a fade
        out.append((round(start, 3), round(min(length, hi if rapid else hi * 1.25), 3)))
    return out


def cut(src, start, length, out, loop=False):
    if loop:
        return sj.seamless_loop(src, length, out)
    fade = min(0.15, max(0.02, length * 0.25))
    af = (f"atrim=start={start:.3f}:duration={length:.3f},asetpts=PTS-STARTPTS,"
          f"afade=t=in:d=0.002,afade=t=out:st={max(0.0, length - fade):.3f}:d={fade:.3f}")
    sj.ffmpeg("-i", str(src), "-ac", "1", "-ar", str(RATE), "-af", af, "-c:a", "pcm_s16le", str(out))
    return out


def level_mp3(wav, mp3):
    gain = sj.norm_gain(wav)
    sj.ffmpeg("-i", str(wav), "-af", f"volume={gain}dB,alimiter=limit=0.95:level=false", "-ac", "1", "-b:a", "128k", str(mp3))


def pack_of(row):
    parts = [x.strip() for x in row["name"].split("/")]
    return parts[1] if len(parts) > 2 and parts[0].lower().startswith("sonniss.com") else parts[0]


# --- shortlist ------------------------------------------------------------

_JUDGE = None


def shortlist(key, spec, rows):
    """Word search finds a helicopter for "bell" and a subway chime for
    "chime". A text model reads the file names (not the sound: taste stays
    with Joep) and keeps the ones that plausibly are this cue, best first."""
    global _JUDGE
    if not rows or not (sj.os.environ.get("GEMINI_API_KEY") or sj.os.environ.get("GOOGLE_API_KEY")):
        return rows
    if _JUDGE is None:
        _JUDGE = sj.Judge(TEXT_MODEL)
    brief = json.loads(BRIEF.read_text())
    listing = "\n".join(f"{i}: {r['name']}" for i, r in enumerate(rows))
    ask = (f"A game sound designer needs a sound for this cue in a game: '{key}': {spec['what']} "
           f"({spec['role']}; {spec['len'][0]}-{spec['len'][1]} s). Game style: {brief['style']}\n"
           "Below are file names from professional sound libraries (pack/file). Using the names only, pick the files "
           "that could plausibly BE this sound or be its core layer (a real recording of the right thing, or a designed "
           "effect of it). Drop anything that is clearly something else (vehicles, machines, voices of people, music, "
           "UI, unrelated foley). Best first, at most 14.\n" + listing + '\nAnswer JSON: {"keep": [indexes]}')
    try:
        v = _JUDGE.ask("shortlist", [ask])
        keep = [rows[i] for i in v.get("keep", []) if isinstance(i, int) and 0 <= i < len(rows)]
        return keep or rows[:14]
    except Exception as e:
        print(f"  {key}: shortlist failed ({e}); using the search order")
        return rows


# --- pool ----------------------------------------------------------------


def pool_one(lib, key, spec, per):
    loop = is_loop(key, spec)
    spellstorm = GAME.name == "spellstorm"
    never = re.compile(_BRIEF["never"], re.I) if _BRIEF.get("never") else NEVER
    rows, seen = [], set()
    for q in (QUERIES.get(key, []) if spellstorm else []) + spec.get("q", []):
        for r in lib.search(q, 20):
            nm = r["name"].replace("_", " ")
            title = nm.rsplit("/", 1)[-1].lower()
            if (never.search(nm) and not (spellstorm and key in MONSTER and not re.search(r"male|female|man|woman|child|walla|funky|cartoon", nm, re.I)))\
                    or (not loop and AMBIENT.search(nm)) or (spellstorm and key in EXCLUDE and EXCLUDE[key].search(nm)) or title in seen:
                continue
            if r["name"] not in seen and (loop or r["size"] < 400_000_000):
                seen.add(title)
                seen.add(r["name"])
                rows.append(r)
    rows = shortlist(key, spec, rows[:60])
    opts, per_pack, per_file = [], {}, {}
    d = OUT / "clips"
    d.mkdir(parents=True, exist_ok=True)
    for r in rows:
        if len(opts) >= per:
            break
        pk = pack_of(r)
        if per_pack.get(pk, 0) >= 3:
            continue
        try:
            src = fetch(r)
        except Exception as e:
            print(f"  {key}: skip {r['name'][:60]}: {e}")
            continue
        if loop:
            spans = [(0.0, 20.0)]
        else:
            try:
                spans = takes(src, spec)
            except Exception as e:
                print(f"  {key}: no takes in {r['name'][:60]}: {e}")
                continue
            # spread over the file: first, middle and last takes
            if len(spans) > 2:
                spans = [spans[0], spans[len(spans) // 2]]
        for start, length in spans:
            if len(opts) >= per or per_file.get(r["name"], 0) >= 2:
                break
            tid = f"{key}-{len(opts) + 1}"
            wav = d / f"{tid}.wav"
            try:
                if loop:
                    full = DIR / "tmp" / f"{tid}.wav"
                    full.parent.mkdir(parents=True, exist_ok=True)
                    sj.ffmpeg("-ss", "5", "-i", str(src), "-t", "22", "-ac", "1", "-ar", str(RATE), str(full))
                    dur = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(full)], capture_output=True, text=True).stdout.strip()
                    if not re.match(r"^[\d.]+$", dur) or float(dur) < 21:
                        continue
                    cut(full, 0, 20.0, wav, loop=True)
                    start = 5.0
                else:
                    cut(src, start, length, wav)
                if sj.momentary_max(wav) < -60:
                    continue
                level_mp3(wav, d / f"{tid}.mp3")
            except Exception as e:
                print(f"  {key}: cut failed {r['name'][:60]}: {e}")
                continue
            per_file[r["name"]] = per_file.get(r["name"], 0) + 1
            per_pack[pk] = per_pack.get(pk, 0) + 1
            opts.append({"id": tid, "file": f"clips/{tid}.mp3", "item": r["item"], "name": r["name"], "flac": r.get("flac"),
                         "mp3": r["mp3"], "pack": pk, "title": r["name"].rsplit("/", 1)[-1].rsplit(".", 1)[0],
                         "start": start, "length": length if not loop else 20.0})
    print(f"pool {key}: {len(opts)} takes from {len(per_file)} files", flush=True)
    return key, opts


_BRIEF = {}


def pool(keys, per):
    global _BRIEF
    lib, brief = Library(), json.loads(BRIEF.read_text())
    _BRIEF = brief
    OUT.mkdir(parents=True, exist_ok=True)
    p = OUT / "pool.json"
    state = json.loads(p.read_text()) if p.exists() else {}
    lock = threading.Lock()

    def one(k):
        key, opts = pool_one(lib, k, brief["sounds"][k], per)
        with lock:
            state[key] = {"what": brief["sounds"][k]["what"], "rapid": bool(brief["sounds"][k].get("rapid")), "loop": is_loop(k, brief["sounds"][k]), "options": opts}
            p.write_text(json.dumps(state, indent=1))

    with ThreadPoolExecutor(3) as ex:  # archive.org resets busier clients
        list(ex.map(one, keys))
    print(f"pool: {sum(len(v['options']) for v in state.values())} takes for {len(state)} sounds in {OUT}")


# --- apply ---------------------------------------------------------------


def apply():
    """sounds/picks.json (key -> list of take ids, or "none") into the game."""
    picks = json.loads(PICKS.read_text())
    state = json.loads((OUT / "pool.json").read_text())
    ASSETS.mkdir(parents=True, exist_ok=True)
    for old in ASSETS.glob("*.ogg"):
        old.unlink()
    manifest, credits = {}, []
    for key in sorted(picks):
        ids = picks[key] if isinstance(picks[key], list) else [picks[key]]
        opts = {o["id"]: o for o in state.get(key, {}).get("options", [])}
        loop = is_loop(key, state.get(key))
        for n, tid in enumerate(i for i in ids if i in opts):
            o = opts[tid]
            row = {"item": o["item"], "flac": o.get("flac"), "mp3": o["mp3"]}
            src = fetch(row, "flac", None) if o.get("flac") else fetch(row)
            name = f"{key}-{n + 1}.ogg"
            wav = OUT / "cut" / f"{key}-{n + 1}.wav"
            wav.parent.mkdir(parents=True, exist_ok=True)
            if loop:
                full = OUT / "cut" / f"{key}-{n + 1}-src.wav"
                sj.ffmpeg("-ss", str(o["start"]), "-i", str(src), "-t", "22", "-ac", "1", "-ar", str(RATE), str(full))
                cut(full, 0, o["length"], wav, loop=True)
            else:
                cut(src, o["start"], o["length"], wav)
            sj.ffmpeg("-i", str(wav), "-c:a", "libvorbis", "-q:a", "6", str(ASSETS / name))
            manifest.setdefault(key, []).append({"file": name, "gain_db": sj.norm_gain(wav), "looping": loop, "source": f"sonniss:{o['name']}"})
            credits.append(f"- `{name}`: \"{o['title']}\" from {o['pack']} (Sonniss GDC Game Audio Bundle)")
    if (GAME / "main.luau").exists():
        write_lock(manifest, credits)
        return
    (ASSETS / "sounds.json").write_text(json.dumps({"sounds": manifest}, indent=1) + "\n")
    (ASSETS / "CREDITS.md").write_text("# Spellstorm recorded sounds\n\nFrom the Sonniss GDC Game Audio Bundles (royalty-free, no attribution required; listed for provenance and thanks), chosen by ear on the picking page (tools/sound_picker.py).\n\n" + "\n".join(credits) + "\n")
    print(f"apply: {sum(len(v) for v in manifest.values())} files for {len(manifest)} sounds")


def write_lock(manifest, credits):
    """A Luau game's samples.lock: every cut as a file in assets/audio with
    its hash, and one sample per cut ("crash.1", "crash.2": variants of
    `crash`), levelled to one loudness."""
    import hashlib
    out = ["# Recorded sounds, generated by games/spellstorm/tools/sound_picker.py from",
           "# sounds/picks.json (chosen by ear). Sonniss GDC Game Audio Bundles: royalty-free",
           "# in games, no attribution required; the titles are for provenance.", ""]
    for key in sorted(manifest):
        for n, m in enumerate(manifest[key]):
            ident = re.sub(r"[^a-z0-9]+", "_", f"{key}_{n + 1}".lower())
            sha = hashlib.sha256((ASSETS / m["file"]).read_bytes()).hexdigest()
            title = m["source"].split(":", 1)[1].rsplit("/", 1)[-1].rsplit(".", 1)[0].replace('"', "'")
            out += [f"[file.{ident}]", f'path = "assets/audio/{m["file"]}"', f'sha256 = "{sha}"', f'title = "{title}"',
                    'author = "Sonniss GDC Game Audio Bundle"', 'license = "Sonniss-GDC"', "",
                    "[[sample]]", f'name = "{key}.{n + 1}"', f'file = "{ident}"', f'db = {m["gain_db"]}']
            if m["looping"]:
                out.append("loop = true")
            out.append("")
    (GAME / "samples.lock").write_text("\n".join(out))
    (ASSETS / "CREDITS.md").write_text(f"# {GAME.name} recorded sounds\n\nFrom the Sonniss GDC Game Audio Bundles (royalty-free, no attribution required; listed for provenance and thanks), chosen by ear on the picking page (games/spellstorm/tools/sound_picker.py).\n\n" + "\n".join(credits) + "\n")
    print(f"apply: {sum(len(v) for v in manifest.values())} files for {len(manifest)} sounds in {GAME / 'samples.lock'}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("command", choices=["index", "pool", "apply"])
    ap.add_argument("--game", help="another game's folder (default: Spellstorm)")
    ap.add_argument("--only")
    ap.add_argument("--per", type=int, default=8)
    a = ap.parse_args()
    if a.game:
        use_game(a.game)
    brief = json.loads(BRIEF.read_text())
    keys = a.only.split(",") if a.only else list(brief["sounds"])
    if a.command == "index":
        build_index()
    elif a.command == "pool":
        pool(keys, a.per)
    else:
        apply()


if __name__ == "__main__":
    main()
