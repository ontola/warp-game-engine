# Recorded street audio

The three panic calls are performances by [AuraVoice (Female Scream 1)](https://opengameart.org/content/female-scream-1) and Klangkobold ([Panic-stricken screaming #1](https://freesound.org/people/Klangkobold/sounds/547961/) and [#2](https://freesound.org/people/Klangkobold/sounds/547964/)).

The pistol uses two separate reports from [TheGreenEyedGhost's field recording](https://freesound.org/people/TheGreenEyedGhost/sounds/707777/). Two rifle reports come from [Félix Blume's outdoor recording](https://freesound.org/people/felix.blume/sounds/136399/). The shotgun uses [michorvath's 20 gauge recording](https://freesound.org/people/michorvath/sounds/427595/).

The creators released these recordings under [CC0 1.0 Universal](https://creativecommons.org/publicdomain/zero/1.0/). Warp's edits select individual calls and reports, shorten the tails, level the peaks and encode 32 kHz mono Vorbis for positional playback. The game ships all eight clips for offline play. `scripts/bake_street_audio.py` records the source checksums and edit points. `samples.lock` records the hashes of the shipped clips.

## The Cat's Cut

Warp contributors wrote the dialogue and generated the four speech clips offline with [CMU Flite](https://github.com/festvox/flite/blob/master/COPYING) through FFmpeg. Don Biscotti uses the [rms](https://github.com/festvox/flite/blob/master/lang/cmu_us_rms/cmu_us_rms.c) voice and the visitor uses [slt](https://github.com/festvox/flite/blob/master/lang/cmu_us_slt/cmu_us_slt.c). Flite is copyright Carnegie Mellon University. The game ships the rendered performances and the original synthesized cat chirrup under the [project license](../../../../LICENSE). No speech engine, voice model or original voice database is bundled.

From the game directory, run `python -B scripts/bake_movie_audio.py` with FFmpeg (8.1.2 with the flite filter and libvorbis for this bake). The script reads the dialogue and subtitle cues from `cinematic.module.luau`, places the second sentence at each subtitle cut, levels the voices and writes the five mono Vorbis clips. It measures the decoded audio 25 times a second for `movie_mouth.module.luau`. Use `--check` to verify the shipped audio, lock and jaw curves without synthesizing.

## Donut Patrol arrest

The two lines are original Donut Patrol dialogue. The arresting officer uses
the stock American English voice Roger (`CwhRBWXzGAHq8TQ4Fs17`) in Eleven v4.
Each line was generated in a single take on 15 December 2026 through
[ElevenLabs Text to Speech](https://elevenlabs.io/text-to-speech) using the
[ElevenCreative connector](https://elevenlabs.io/docs/eleven-creative/mcp)
on a paid plan. The rendered recordings are subject to the
[ElevenLabs terms](https://elevenlabs.io/terms-of-use-eu) and
[ElevenAPI terms](https://elevenlabs.io/elevenapi-terms).

The game reads only the local 32 kHz mono Vorbis clips. In
`arrest_shot.module.luau` the officer starts speaking at 1.62 s and the
second subtitle appears at 3.22 s. Each take keeps its own pitch, pace and
breath. The edit removes quiet padding and shortens the pause between
sentences. The decoded clips drive the jaw at 25 samples per second.

The normal movie bake reuses both recordings. The private exports stay
outside the game. The [archive and build guide](../../../../engine/docs/audio.md#required-voices-and-private-originals)
describes the SHA-256 checks and offline packages. The original hashes
and speech onsets live in `scripts/recordings.toml`.

To rebuild missing recordings with Python 3.11+ and FFmpeg
8.1.2, put the original 44.1 kHz MP3 exports in a separate directory as
`arrest_frank.mp3` and `arrest_officer.mp3`. From the game directory run
`python -B scripts/bake_movie_audio.py --arrest-only --arrest-source DIR`.
The script checks both source and output hashes before restoring missing
clips. Add `--check` to compare the export bake with the lock, any local
copies and the jaw curves without changing anything.
With just `--check`, the script verifies the local audio, subtitle cut,
lock and jaw curves without the exports or an ElevenLabs account.

## Additional street voices for Port Meridian

Each clip is an independent human vocal recording from a different source account. Each original is marked [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) on its source page. The authors are credited below. The nine performances use their original pitch and speed.

Edited from the public high-quality previews linked by the creators' Freesound pages. Each edit selects a single reaction, removes low rumble, applies a 3 ms attack and a 36 ms end fade, adjusts loudness, then encodes mono Vorbis at 32 kHz. The cuts, filter settings, source URLs and both SHA-256 checksums are recorded in `sources.json`.

| Sample | Reaction | Creator and original | Source interval |
|---|---|---|---|
| panic_cry.4 | short startled inhale, lower voice | [Man Gasping by ranman22](https://freesound.org/people/ranman22/sounds/677888/) | 0.051–0.572 s |
| panic_cry.5 | rising then breaking yell | [ScreamM.ogg by egomassive](https://freesound.org/people/egomassive/sounds/536786/) (original Male_Scream_3 by Aline Audio, CC0, as credited by egomassive) | 0.079–0.880 s |
| panic_cry.6 | low, short startled grunt | [Injury scream by joseppujol](https://freesound.org/people/joseppujol/sounds/221543/) | 0.240–0.846 s |
| panic_cry.7 | two-note surprised exclamation | [surprised 'oh!'.wav by Reitanna](https://freesound.org/people/Reitanna/sounds/242677/) | 0.018–0.887 s |
| panic_cry.8 | sharp open-throated cry | [Male Screams [1] by marc3122](https://freesound.org/people/marc3122/sounds/556976/) | 9.495–10.103 s |
| panic_cry.9 | breath catching, higher voice | [Frightened Breathing.aiff by nickrave](https://freesound.org/people/nickrave/sounds/112557/) | 2.911–3.456 s |
| panic_cry.10 | high, two-part shriek | [Short Burst Screams (Girl) by ericnorcross81](https://freesound.org/people/ericnorcross81/sounds/575675/) | 0.016–0.732 s |
| panic_cry.11 | quick unvoiced gasp | [frightened inhale breathing by serbanel73](https://freesound.org/people/serbanel73/sounds/835484/) | 3.317–3.741 s |
| panic_cry.12 | short rounded voiced gasp | [surprise_gasps.wav by esperar](https://freesound.org/people/esperar/sounds/171942/) | 1.464–1.948 s |

## Engine sound: Glasspack

The car engines are computed by [Glasspack](https://github.com/bandits-sf/glasspack), used under the MIT licence:

```text
MIT License

Copyright (c) 2026 Nathan Spady

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
