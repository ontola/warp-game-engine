# The beat of the music

A game can move to the music people play on the host: dance, pulse, shoot on
the beat. [Which games do](#in-the-other-games).

## Where the beat comes from

From Splitscreen Club. The host listens once to what the computer plays, without the lobby and
the games it started, finds tempo and phase, and tells
every game and lobby (`music_beat` in the
[protocol](https://splitscreen.club/docs/protocol#the-beat-of-the-music)). The
listening itself lives in the host's repository, in `crates/gamenight-beat`.
Windows hosts only; elsewhere, on older hosts and without a host there is no
beat. No music service gives it: Spotify's audio analysis is deprecated and
restricted, and its [developer policy](https://developer.spotify.com/policy)
says "Do not create a game".

[Move to the music](https://splitscreen.club/docs/music) has the advice that
holds for every engine: ease in and out, land on the beat, expect half or
double tempo, offer an off switch and an offset for a slow TV.

`WARP_BEAT=120` is a metronome instead, also without a host, and
`WARP_BEAT=off` moves to nothing. `GAMENIGHT_BEAT` does the same for the host
and so for every game at once.

## In Luau

```lua
local function draw()
    local b = music.beat()
    local hop = if b then math.abs(math.sin(b.phase * math.pi)) else 0 -- on the ground on the beat
end
```

`music.beat()` is nil without a beat, else `{ bpm, beats, phase, period }`:
`beats` is a count that is whole right on a beat, `phase` its fraction and
`period` the seconds between beats. In `tick` it is the beat of that tick, in
`draw` of that frame. The metronome runs on the game's own time, so
`WARP_BEAT=120 warp script ...` gives the same run every time.

For a dance, use `music.groove()`. It is never nil: `amount` eases from 0 to 1
when a beat is found and back to 0 when it goes, and its `beats` never jumps.
Multiply every movement by `amount` and the game is as it was without music:

```lua
local g = music.groove()
local dip = g.amount * (1 - g.phase) ^ 2 -- into the knees on the beat
local side = g.amount * math.cos(g.beats * math.pi) -- left, right
```

An online guest does not need it: the couch that runs the game reads its own
host's music.

## In Rust

- `client.state.music_beat()` (a game) or `lobby.music_beat()` (a lobby) of
  `splitscreen-club` is the beat now as a [`beat::Beat`](../crates/beat/src/lib.rs),
  and `beat::Source::from_env()` puts `WARP_BEAT` in front of it.
- `beat::Follower` turns that into a count that only runs forward, easing
  corrections in.
- The app asks each tick and hands the count to the simulation as input. A
  simulation never reads it itself: that would break replays.
- No beat must play exactly as before.
- With rollback every couch must see the same beat on the same frame, which is
  not built: Spellstorm turns its beat off online.

## In Spellstorm

`app/src/beat.rs` follows the host's beat and owns the settings *Move to the music*
(dance and shoot, dance, off) and *Beat later or earlier*. `anim::Dance` bends
knees and sways hips. Monsters bounce and rock, a little while they wind up an
attack; steps, wing flaps and hovering keep to the beat too (`body::on_beat`),
and a walking wizard's staff ticks the ground on it.
`sim/src/tempo.rs` puts staff bolts and sentry shots on the nearest straight
part of a beat (four beats to an eighth of one). The first shot leaves at
once, the next ones fall on the beat. Each shot's damage, ammo and enchantment
use follow the time it waited, so damage a second and damage an element stay
the same (`sim/tests/tempo.rs`). `spellstorm shot --beat 120` renders it.

## In the other games

Looks only: rules, controls and balance never see the beat, and without music
nothing differs.

| Game | What moves |
| --- | --- |
| Bombing Bugs | a bug that stands still bobs, walking legs fall in time, the winner may dance (`lib/bug`) |
| Goose Trail | waiting geese sway and nod, the one on the move does not (`lib/show`) |
| Pocket Aces | players nod very lightly; whoever thinks, looks or bets sits still, so it tells nothing about cards (`lib/acting`) |
| Hidden Armies | the armies sway in turns, each as a whole; still during a battle (`lib/show`) |
| Hollowhearth | Keepers dance by the fire, by day with no raid, when they do nothing else (`lib/keepers`) |
| Neon Siege, Neon Trails | the tissue behind the arena, and the arena's rim and beacons, light up |
| Growing Guns, Sideways | the crowd jumps and lands on the beat |

A glow that pulses in Luau must go in steps warmed in `init` (`world.warm`):
looks are told apart to 0.001, and a new one rebuilds the renderer. For a dim
surface, whose steps would be smaller than that, pass the beat to the game's
`surface.wgsl` as the entity's colour (Neon Siege's `backdrop.luau`).

A crowd (`render::crowd`) dances with `Crowd::dance(Dance { beats, period,
amount })` before each flush: everybody jumps every other beat and lands on
it, half of them on the beats between. Only Warp Human crowds do this, not the
blocky figures. `humans/standing.rs` mirrors the shader for a player who
stands in the crowd.

## In the Game Room

`lobbies/game-room/src/beat.rs` follows the beat while the room is on screen. `Groove::step` moves the sprites (five moves, eight beats each,
every fourth time the whole room does the same one), `RoomBuild::pose` swings
and pulses the lamps, and `beat::spots` lays the disco ball's spots of light on
the walls and floor as additive quads, so they cost no lights. No beat: no
spots, and the room as it was. Players dance only after five seconds of standing still, and the spots are faint on purpose. `game-room live-shot --beat 120 --at-beat 28`
renders it.
