# Recorded street audio

The three panic calls are performances by [AuraVoice (Female Scream 1)](https://opengameart.org/content/female-scream-1) and Klangkobold ([Panic-stricken screaming #1](https://freesound.org/people/Klangkobold/sounds/547961/) and [#2](https://freesound.org/people/Klangkobold/sounds/547964/)).

The pistol uses two separate reports from [TheGreenEyedGhost's field recording](https://freesound.org/people/TheGreenEyedGhost/sounds/707777/). Two rifle reports come from [Félix Blume's outdoor recording](https://freesound.org/people/felix.blume/sounds/136399/). The shotgun uses [michorvath's 20 gauge recording](https://freesound.org/people/michorvath/sounds/427595/).

The creators released these recordings under [CC0 1.0 Universal](https://creativecommons.org/publicdomain/zero/1.0/). Warp's edits select individual calls and reports, shorten the tails, level the peaks and encode 32 kHz mono Vorbis for positional playback. The game ships all eight clips for offline play. `scripts/bake_street_audio.py` records the source checksums and edit points. `samples.lock` records the hashes of the shipped clips.
