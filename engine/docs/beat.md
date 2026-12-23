# The beat of the music

`engine/crates/beat` tells a game the tempo and the phase of whatever music
plays on the computer, so that things can move and fire on it. Spellstorm is
the first game that uses it.

## Where the beat comes from

From the sound itself:

- The host's jukebox reads the operating system's media session: title,
  artist, playing. Windows has a position there too, but no tempo.
- Spotify's Web API marks its audio analysis (tempo and beats) deprecated and
  restricted, and its [developer policy](https://developer.spotify.com/policy)
  says "Do not create a game". A tempo alone would not say where the beat
  falls either.

`Listener::start()` records on a thread everything Windows plays except this
game's own process (process loopback, Windows 10 2004 and later), so any music
app works and the game's own explosions do not count. Another app that makes
noise, such as a voice call, is heard as well. The sound is analysed in memory
and never stored or sent. On other systems it reports an error once and there
is no beat.

`Tracker` turns samples into a `Beat { bpm, at }`: onsets per frequency band,
their autocorrelation for the tempo (70 to 180 BPM), then a fold of the last
ten seconds at that tempo for the phase. It takes 5 to 7 seconds for most
songs, holds on through fills and breaks of about 12 seconds, and lets go after
0.7 s of silence. Tempo can come out at half or double of what a person would
tap, but does not switch between them within a song.

`Follower` gives a count of beats that only runs forward, easing corrections in.

## Using it in a game

- The app asks the listener each tick and hands the count to the simulation as
  input. A simulation never reads it itself: that would break replays.
- No beat must play exactly as before.
- Online every couch must see the same beat on the same frame, which is not
  built: Spellstorm turns its beat off online.
- Offer an off switch and an offset in milliseconds, for a TV that is late.

`WARP_BEAT=120` is a metronome instead of listening, `WARP_BEAT=off` hears
nothing (both only where the game listens; Spellstorm's `shot` has `--beat`).
`cargo run --release -p beat --example listen` prints what it hears;
with `-` it reads 48 kHz mono f32 samples from stdin.

## In Spellstorm

`app/src/beat.rs` owns the listener and the settings *Move to the music*
(dance and shoot, dance, off) and *Beat later or earlier*. `anim::Dance` bends
knees and sways hips. Monsters bounce and rock, a little while they wind up an
attack; steps, wing flaps and hovering keep to the beat too (`body::on_beat`),
and a walking wizard's staff ticks the ground on it.
`sim/src/tempo.rs` puts staff bolts and sentry shots on the nearest straight
part of a beat (four beats to an eighth of one). The first shot leaves at
once, the next ones fall on the beat. Each shot's damage, ammo and enchantment
use follow the time it waited, so damage a second and damage an element stay
the same (`sim/tests/tempo.rs`). `spellstorm shot --beat 120` renders it.

## In the Game Room

`lobbies/game-room/src/beat.rs` listens while the room is on screen, not while
a game is. `Groove::step` moves the sprites (five moves, eight beats each,
every fourth time the whole room does the same one), `RoomBuild::pose` swings
and pulses the lamps, and `beat::spots` lays the disco ball's spots of light on
the walls and floor as additive quads, so they cost no lights. No beat: no
spots, and the room as it was. `game-room live-shot --beat 120 --at-beat 28`
renders it.
