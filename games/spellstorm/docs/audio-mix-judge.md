# Spellstorm sound and the AI mix judge

Spellstorm's sound is procedural: Luau synth patches in `games/spellstorm/sounds/*.luau`,
started from the sim's events by `app/src/sound.rs`. Every level lives in one file,
`sounds/mix.json`. An AI judge tunes that file by listening through numbers and
pictures: it never edits code or patches, only the mix.

## How the sound is built

- **Events, not code paths.** The sim already emits events for what you see
  (`Impact`, `Boom`, `Nova`, `MonsterDied`, ...). For what had no event, it emits
  `Ev::Sound { at, key, el }` at the action: a bolt fired, a cast, a roll, a
  swing, a deflect, an element loaded, an enemy shot, a slam, a boss winding up.
  The app maps each event to a patch. Sounds never touch the sim's random
  numbers, so rollback and replays stay exact.
- **Element timbre.** One set of patches serves every element: each element
  passes `tone`, `bright`, `grit`, `wet` and `airy` (`sound::timbre`), so a frost
  bolt rings high and clean and a magma bolt crackles low.
- **Placement.** Sounds pan across the shared screen by their distance from the
  party's middle and get quieter beyond 12 m (silent past 50 m).
- **Buses and desk.** One synth mixer per bus: `player`, `spells`, `enemies`,
  `world`, `ui`, `ambience`. The desk sums them with bus faders, ducks the
  ambience under the rest, then a compressor and a limiter. The same desk runs
  live (speakers, native and browser) and offline (stems recorded).
- **Too many at once.** The same sound in one tick plays once, a little louder
  (a ring of twelve bullets is one sound). Each sound has a `cooldown`.

## mix.json

```json
"master": {"db": -2, "threshold": -12, "ratio": 2.5, "attack": 0.005, "release": 0.25,
           "ceiling": -1, "duck_db": 6, "duck_threshold": -24, "room": [1.6, 0.5, 0.5]},
"buses":  {"player": 0, "spells": 0, ...},
"sounds": {"bolt": {"bus": "player", "db": -12, "jitter": 0.06, "cooldown": 0.06, "reverb": 0.08}, ...}
```

`SPELLSTORM_MIX=path` plays another mix natively; `SPELLSTORM_SOUNDS=dir` loads
patches from a folder instead of the built-in copies.

## The workflow

```
 render (deterministic) ──> measure ──> judge (Claude) ──> apply (bounded) ──┐
     ^                                                                       │
     └───────────────────────────── next round ──────────────────────────────┘
 CI: the shipped mix.json must keep the hard bounds (tests/audio_mix.rs)
```

1. **Render.** `spellstorm audio` plays fixed scenarios with three bots and no
   screen (no GPU), and renders their sound offline at 48 kHz:
   - `calm`: the first steps into the chapel,
   - `fight`: deep in the Sunken Isles with packs of monsters,
   - `boss`: the Gravekeeper in front of the party.

   Same seed and same mix give the same samples, bit for bit, so a change in
   the numbers is the mix's change and nothing else. Per scenario it writes
   `master.wav`, a WAV per bus (stems), spectrogram PNGs on one colour scale and
   `metrics.json`.

   ```
   cargo run --release -p spellstorm-app --bin spellstorm -- audio --out-dir target/spellstorm-mix [--mix FILE] [--seconds 20] [--check]
   cargo run --release -p spellstorm-app --bin spellstorm -- audio --sounds   # each sound alone at fader 0
   ```

2. **Measure** (`app/src/mixlab.rs`), for the master and every stem:
   - loudness after BS.1770: integrated LUFS, loudest short-term (3 s), loudness
     range (LRA);
   - peak, the peak before the limiter, how long the limiter worked, clipped
     samples, the most gain the compressor and the ambience duck took;
   - each bus's share of the energy and where it sits (band centre);
   - masking: the share of a bus's energy in time/band cells (24 log bands,
     60 Hz to 16 kHz) where the other buses are louder, and by whom;
   - density: starts per second per sound and per bus, events dropped by
     cooldowns, the most voices at once per bus.

3. **Judge.** `tools/mix_judge.py` sends Claude (`claude-opus-5-5`, adaptive
   thinking, structured JSON output) the rubric, the current mix.json, the
   metrics, the spectrograms of master and stems, the broken hard bounds and the
   earlier rounds. The rubric scores six things 1 to 10: loudness (about
   -18 LUFS in a fight), clarity (the players' own actions and the enemies'
   telegraphs cut through), balance (no bus dominates, ambience a bed),
   masking, density (nothing machine-guns) and dynamics (big moments stand
   out). The answer is scores, a verdict (`ship`, `tweak`, `rework`), the
   problems with their evidence, and changes.

4. **Apply.** Only numbers in mix.json can change: master db, threshold,
   ratio, ceiling, duck; bus faders; per sound db, cooldown, jitter and reverb.
   Each change is clamped to a range and to a step per round (6 dB at most),
   unknown names are skipped and noted. Then the loop renders and judges again.

5. **Stop.** On `ship`, when the judge has nothing to change, when the rounds
   run out, or when the score stops rising two rounds in a row. The best round
   that kept every hard bound goes to `target/mix-judge/mix.best.json` (and to
   `sounds/mix.json` with `--apply`), with `report.md` and each round's prompt
   material, verdict and mix beside it.

   ```
   python3 games/spellstorm/tools/mix_judge.py --rounds 3 [--apply]
   python3 games/spellstorm/tools/mix_judge.py --dry-run          # render + prompt only, no API
   python3 games/spellstorm/tools/mix_judge.py --fake verdict.json # the loop without the API
   ```

   It needs `pip install anthropic` and a Claude API key in the environment.

6. **Hold the line in CI.** `tests/audio_mix.rs` (run by the workspace tests in
   CI) renders every scenario with the shipped mix and fails when a hard bound
   breaks: master outside -30..-12 LUFS, any clipped sample, the limiter
   working more than 5% of the time, a bus above 70% of the energy, a bus out
   of voices, a sound starting more than 15 times a second. It also checks that
   every patch has a mix line (and the reverse, and every key the sim plays),
   and that two renders of the same run are identical.

## Rules of thumb

- The judge proposes, people decide: a round's mix is a commit like any other,
  and a playtest on real speakers outranks a score. The judge hears numbers
  and pictures, not the room.
- New sound: write the patch, add a mix.json line, check its level alone with
  `audio --sounds`, then let a judge round place it.
- Never measure or tune on a machine people are playing on: renders take the
  CPU for a minute or two.
