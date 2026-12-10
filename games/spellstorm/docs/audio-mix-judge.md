# Spellstorm sound and the listening judge

> **2026-12-02, later:** Joep found Gemini's taste and the Freesound pool too poor.
> The sounds now come from the Sonniss GDC bundles (studio SFX, royalty-free in
> games) and Joep picks them by ear: `tools/sound_picker.py pool` finds and cuts
> takes (a text model only reads file names to drop obvious misses), the picking
> page stores his picks and spoken or typed notes, `sound_picker.py apply` puts
> them in the game. The Gemini judge below stays for the mix meter only.

Spellstorm's sound effects are chosen and mixed by an AI that listens. The
first version (25de53a1) built every sound from scratch as a synth patch and
let a judge read meters and spectrograms. It sounded horrible (Joep's playtest,
2026-12-02), for two reasons this design fixes:

- **Synthesis from nothing sounds cheap.** Good game sound starts from
  recordings. Spellstorm now plays recordings from a CC0 library and keeps the
  synth patches only as a fallback.
- **A judge that cannot hear has no taste.** Claude cannot take audio in, so
  it could only read numbers and move faders: an ugly sound stayed ugly, just
  at the right level. The judge is now Gemini, which listens to the actual
  audio: every candidate for a sound, and the whole mix in the game. Joep's
  own choices are its taste anchor.

## The loop (`tools/sound_judge.py`)

```
brief.json ──> pool ──> pick (Gemini listens) ──> build ──> mix (Gemini listens to the game)
                ^            ^                                   │ redo: "this bolt sounds like a cartoon"
                │            └───────────────────────────────────┘ mix.json changes
       Joep's A/B picks (sounds/picks.json) = the taste anchor
```

1. **Brief** (`sounds/brief.json`): for every cue what it is, its role (how
   often, how critical), its useful length, and where to look in the library;
   plus the game's style. Element versions are their own keys (`bolt.fire`,
   `impact.frost`); fusions use their base element (steam water, magma fire).
   Each biome has its own bed (`ambience.caves`). A cue ships up to three
   variants; `"variants": 1` keeps one (the deflect: one ting, varied by
   its pitch jitter in mix.json).
2. **Pool**: candidates from Freesound's CC0 recordings (the LAION 640k set
   on Hugging Face: 228k CC0 clips of 455k). `sound_judge.py index` reads the
   set's text (title, tags, description) once from its parquet files without
   the audio (DuckDB over HTTP, a few minutes) into
   `target/sfx-cache/laion-cc0.json`; the pool searches that with BM25. The
   dataset server's own search covers only a small indexed part of the set,
   which gave the judge a handful of poor matches ("fire" found a man
   ordering a taco). Audio comes per clip from the dataset server's rows
   endpoint, cached in `target/sfx-cache/fs`. Eight per cue, at most two per
   uploader, so there is a real choice.
3. **Pick**: every candidate is first cut the way the game would play it
   (from its attack to where it dies away, at most a quarter over the brief's
   length, short fades; beds as seamless loops), so the judge hears exactly
   what would ship. Per cue, Gemini hears the candidates (and up to three of
   Joep's chosen sounds as references) and scores each 1-10 for this cue in
   this game: does it read instantly, fit the style, sound clean, have the
   right attack and length, would it still please the hundredth time. It
   ships 1-3 variants scoring 7 or more, or says nothing fits and searches
   again with its own words; if that fails too, its best recording at 6
   ships as a stopgap (marked in the A/B data), since the synth patch it
   would fall back to rates 3-4. Below 6 the cue keeps its synth patch.
   Candidates are played to the judge at the level the game plays them. Joep's own
   pick for a cue always ships first. The judge does not trim: asked for
   trims it cut 150-200 ms into sounds whose attack is at 50 ms; its sense of
   time is too coarse.
4. **Build**: the cuts the judge heard, loudness-matched (each file's
   loudest 400 ms to -20 LUFS) into `app/assets/sounds/*.ogg`, `sounds.json`
   and `CREDITS.md`. The game plays a random variant (never the same twice in a
   row); a biome bed loops. mix.json's level per cue starts from its role.
5. **Mix**: `spellstorm audio` plays the calm, fight and boss scenarios with
   bots (no screen, deterministic) and renders them with the recordings;
   Gemini listens to each whole mix, with the measurements beside it (LUFS,
   masking, density), scores clarity, taste, balance, density and dynamics,
   changes mix.json numbers (bounded, at most 6 dB a round) and names cues to
   redo with what is wrong. Those go back to pick with its note. Rounds go on
   until it says ship; the best round that kept the hard bounds stays.
6. **Joep decides**: `sound_judge.py ab` exports the judge's top three per cue
   with its reasons for the A/B listening page. Joep's choices go into
   `sounds/picks.json`, which wins over the judge and teaches it his taste.

```
python3 games/spellstorm/tools/sound_judge.py run [--rounds 3] [--only bolt,impact]
python3 games/spellstorm/tools/sound_judge.py pick --only bolt.fire     # one cue again
python3 games/spellstorm/tools/sound_judge.py mix                       # one mix verdict
python3 games/spellstorm/tools/sound_judge.py ab                        # data for the A/B page
```

Needs `GEMINI_API_KEY`, ffmpeg and (once, for the index) `pip install duckdb`.
`--bin target/release/spellstorm` renders with a built binary instead of
`cargo run`. `--fake DIR` answers from `DIR/pick.json` and `DIR/mix.json`, to
test the loop without a key. Renders take the CPU for a minute or two: never
on a machine people are playing on.

## Does the judge hear?

`sound_judge.py hearing --model a,b,c [--rounds 4]` plays each model
synthetic clips with known answers, in random order: how many hits, does it
rise or fall, which of two is higher, distorted, hissy, has the sharp attack,
has the reverb tail. Text alone cannot answer it. On 2026-12-02 (4 trials, 28
questions): gemini-4-argon 24, gemini-4-carbon 22, gemini-4-neon 22,
gemini-pro-latest 22 (earlier: gemini-3.1-pro-preview 14/21, gemini-3.8-flash
11/21). All got distortion, hiss, pitch and swells right; the misses are
counting fast hits and hearing short reverb tails. The judge is the first
model of `PREFERRED` the key can use (`--model` overrides). Every answer
records the audio tokens Gemini was given (`_audio_tokens`), so a run shows
it heard sound, not just file names; candidates are only labels A-H, never
their titles.

What it cannot do: Gemini takes audio in at a low resolution (mono,
16 kHz-ish), so it does not hear air and sparkle above ~8 kHz, and its timing
is coarse (tens of ms). It judges character, cleanliness, fit and balance
well; fine detail stays with Joep's ears.

## The game side

- **Events.** The sim emits events for what you see (`Impact`, `Boom`,
  `MonsterDied`, ...) and `Ev::Sound { at, key, el }` for actions with no other
  event (a bolt fired, a cast, a roll, a swing, a deflect, an enemy shot, a
  slam, a boss winding up). `app/src/sound.rs` maps each to a cue. Sounds never
  touch the sim's random numbers, so rollback stays exact.
- **Lookup**: `bolt.fire` recording, else `bolt` recording, else the `bolt`
  synth patch (`sounds/*.luau`).
- **Placement**: panned by distance from the party's middle, quieter beyond
  12 m, silent past 50 m. The same cue in one tick plays once, a little louder.
- **Desk**: one mixer per bus (player, spells, enemies, world, ui, ambience),
  bus faders, the ambience ducked under the rest, compressor, limiter.
- **mix.json**: master, bus faders, per cue `bus`, `db`, `jitter`, `cooldown`,
  `reverb`. `SPELLSTORM_MIX=path` and `SPELLSTORM_SAMPLES=dir` override
  natively. While the sounds are redone, sound is off unless
  `SPELLSTORM_SOUND=1`.

## First real run (2026-12-02)

`run --rounds 3` with gemini-4-argon: 53 of 63 cues got recordings (6 as
stopgaps), the mix went from 26/50 ("rework") to 38/50 ("tweak") over
three rounds; its notes are in `sounds/judge-report.md`. Still on synth or
weak: victory, soul, wizard_down, slam, boom, two cave beds; plain Freesound
recordings often need layering for those, which the loop cannot do yet.

## Hard bounds in CI

`app/tests/audio_mix.rs` renders every scenario with the shipped mix and fails
when the master leaves -30..-12 LUFS, clips, limits more than 5% of the time,
a bus takes over 70% of the energy or runs out of voices, or a cue starts more
than 15 times a second; it checks that every cue has a mix line, that every
recording decodes, and that two renders of the same run are identical. These
keep the mix sane; whether it sounds good is the listening judge's and Joep's
call.
