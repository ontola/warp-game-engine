# Recordings

`hit_*.ogg`, `slam_*.ogg`, `down.ogg` and `crash.ogg` are baked by `tools/hit-sounds.py`
from recordings in this repository. All CC0 1.0: no credit required, listed
with thanks. The torn plate and the low thump are made by the script.

- "Metal Door Slam Heavy Reverb 1." and "3." by Sheyvan (freesound.org/s/570004, 570002)
- "door metal big heavy close kinda slam thud echo offmic." by kyles (freesound.org/s/406197)
- "Distorted Impact Short." by Rizzard (freesound.org/s/558238)
- "Huge Explosion Part 2 - Impact." by bevibeldesign (freesound.org/s/366088)
- "Huge Impact #2." by IanStarGem (freesound.org/s/273918)
- "Concrete SMASH." and "Concrete SMASH 2." by magnuswaker (freesound.org/s/522098, 522099)
- "Crate Break 4." by kevinkace (freesound.org/s/66780)
- "Break something (ice/glass/...)." by Aurelon (freesound.org/s/422633)
- "strike 3 sec." by Littlebrojay (freesound.org/s/195439)
- "Metallic Sting." by BennettFilmTeacher (freesound.org/s/594989)
- SpaceRacer's contact and scrape sounds, built on Kenney's Impact Sounds (kenney.nl/assets/impact-sounds)

`scream_*.ogg`, `panic.ogg` (`panic_loop` there), `chant_1` (`chant_4`),
`chant_2` (`cheer_loop`) and `boo` (`chant_3`) are copies from
`games/growing-guns/assets/crowd/`, CC0; its CREDITS.md names the recordings.
`rifle_*.ogg`, heard over the radio, are copies of `rifle_report_*` from
`games/warp-theft-auto/assets/audio/`; its CREDITS.md names the recording.

## Radio

`radio.ogg` contains original dialogue generated with ElevenLabs v4,
flow `M8lRFMR4joFDEBiGdcAI`. `radio.tsv` maps each cue to a selected
generation, its transcript and its start and exclusive end at the engine's
48 kHz sample rate. Several cues can share one take: Command, Shield and the
lines about tags were recorded some eight to a take with `[long pause]` between
them, and cut in the silence (flow `LDF1t8ceDPWMmtvfEZBI`).

| Cue prefix | Role | Voice | ElevenLabs voice ID |
|---|---|---|---|
| p | Pilot | Roger | CwhRBWXzGAHq8TQ4Fs17 |
| g | Gunner | Sarah | EXAVITQu4vr4xnSDxMaL |
| t | Shield | Jacob L. | qQ6yw8h6WDUGtFoZPHRq |
| c | Command | Philip | exurTFaGNF2gnRcPNH8I |
| d | Driver | Chris | iP95p4xoKVk53GoZ742B |

To rebuild, export the selected takes as mono 16 kHz Opus with the cue
names (`p_check.opus`, etc.). Run `python tools/radio.py PATH_TO_TAKES`
from this game directory with NumPy and FFmpeg installed. The script adds
the CC0 crowd and rifle recordings above, generates the radio noise, filters the channels and writes the Ogg Vorbis bank and index.
No whispering: every take is a firm radio voice. `g_tense` and `p_tense`
were recorded again for that (flow `LDF1t8ceDPWMmtvfEZBI`). To replace a
few takes, add `cue=TAKE_ID` for each; the rest of the bank stays. A `lines.tsv`
beside the takes (cue, tab, text) changes the text and adds new cues.
The game needs neither credentials nor the original takes.

Other sounds are synthesised (`*.luau`).
