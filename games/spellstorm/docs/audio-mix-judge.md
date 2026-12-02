# Spellstorm sound and the listening judge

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
   Each biome has its own bed (`ambience.caves`).
2. **Pool**: candidates from SFXMint (7,335 CC0 sounds, made with Stable Audio
   3; catalog on Hugging Face, files from sfxmint.com, cached in
   `target/sfx-cache`), six per cue, at most two per family so there is a real
   choice.
3. **Pick**: per cue, Gemini hears the candidates (and up to three of Joep's
   chosen sounds as references) and scores each 1-10 for this cue in this game:
   does it read instantly, fit the style, sound clean, have the right attack and
   length, would it still please the hundredth time. It ships 1-3 variants
   scoring 7 or more, with trims, or says nothing fits and searches again with
   its own words. Joep's own pick for a cue always ships first.
4. **Build**: ffmpeg cuts, fades and loudness-matches the picks (each file's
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

Needs `GEMINI_API_KEY` and ffmpeg. The model is the newest Gemini "pro" the
key can use (`--model` to choose). `--fake DIR` answers from `DIR/pick.json`
and `DIR/mix.json`, to test the loop without a key. Renders take the CPU for
a minute or two: never on a machine people are playing on.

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

## Hard bounds in CI

`app/tests/audio_mix.rs` renders every scenario with the shipped mix and fails
when the master leaves -30..-12 LUFS, clips, limits more than 5% of the time,
a bus takes over 70% of the energy or runs out of voices, or a cue starts more
than 15 times a second; it checks that every cue has a mix line, that every
recording decodes, and that two renders of the same run are identical. These
keep the mix sane; whether it sounds good is the listening judge's and Joep's
call.
