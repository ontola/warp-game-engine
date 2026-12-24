# Rotorwash

A two-seat attack helicopter sim on the `terrain_fly` landscape. The pilot sits
in the back and flies; the gunner sits in the front and aims the chin gun with
their head. Every switch in the cockpit is a real control you point at and
click: the mission starts cold and dark on a pad, and you bring the aircraft to
life yourself before you lift off and fly the route to the objective.

VR is how it is meant to be played, but it runs without a headset: on one
screen with split screen for two players (default), or alone (`--players 1`,
Tab swaps seats).

![Cold start, MFDs on, lift-off and transit](docs/images/first-sortie.jpg)

```
cargo run --release -p rotorwash-app -- [--players 1|2] [--seed N] [--hot] [--at-objective]
```

`--hot` starts with engines running; `--at-objective` starts in a hover over the
targets (gunner practice).

## Controls

| Key / pad | What |
| --- | --- |
| Mouse / right stick | look around (the gunner's head aims the gun) |
| Left click / A | operate the switch under the dot (guards flip up first) |
| X or Backspace / B | flip a switch back, step a lever down |
| F / Y | take or hand over the flight controls (or click the cyclic grip) |
| WASD / left stick | cyclic |
| Space, Ctrl / RT, LT | collective up, down (while you fly) |
| Q, E / LB, RB | pedals |
| Hold left click / RT | fire the gun (gunner, master arm on, airborne) |
| Tab | swap seat (one player) |
| V | outside view |
| H | help |
| Enter | new sortie after a crash or the end |

## Cold start (mission "Ridge Watch")

The HUD shows the next checklist step; the pilot's CHK page on an MFD lists all
of them. In order: battery, anti-collision light, boost pump, APU (lift the
guard, then the switch, wait for 100 %), MFDs, rotor brake off, engine 1 start
then its power lever to IDLE at NG 12 %+ (too early is a hot start), the same
for engine 2, generators, APU off, both levers to FLY, wait for NR 100 %, SAS
on, parking brake off, take the controls and lift off. Doing things out of
order gives cautions on the screens, never a stuck game.

Then fly the route on the TSD map page (PAGE key cycles ENG, TSD, FLT, CHK; +/-
change the map range): WP1 RIVER, WP2 SADDLE, then OBJ HAWK, where the gunner
destroys four trucks and two AA guns. The AA guns shoot back.

## Layout

| Path | What |
| --- | --- |
| `sim/` (package `rotorwash`) | everything that decides: flight model (`flight.rs`), aircraft systems and the start-up (`systems.rs`), cockpit switches and picking (`cockpit.rs`), mission (`mission.rs`), the world tick (`lib.rs`). No renderer; `cargo test -p rotorwash`. |
| `data/cockpit.luau` | where every panel, switch and display sits, per seat. Read at each new sortie (Enter). |
| `data/mission.luau` | checklist, route and targets. Read at each new sortie. |
| `app/` (package `rotorwash-app`, bin `rotorwash`) | `terrain_fly` embedded as a module (`game.rs`), the aircraft and cockpit meshes (`rig.rs`), MFD pages drawn to screen textures (`displays.rs`). |
| `assets/apache/` | the airframe, copied from Donut Patrol (CC BY 4.0, see its CREDITS.md). |

The game reuses `engine/crates/app/examples/terrain_fly.rs` as a module: it sets
`Fly::pads` (levelled bare ground), `Fly::scene_extra` (adds its own meshes to
the scene on the build thread) and `Fly::views` (cameras for the terrain
update), and turns `World::buildings` off.

## Headless checks

`--do "STEPS"` runs without a window and prints state JSON. Steps: `wait S`,
`frames N`, `shot PATH`, `state`, and the game commands `press SEAT SWITCH`,
`back SEAT SWITCH`, `look VIEW YAW PITCH`, `fly COLLECTIVE_RATE X Y PEDALS
SECONDS`, `outside VIEW`, `seat VIEW SEAT`, `restart`, `hot`. The picture
above came from a cold start done entirely by `press` steps.

## Status

Done: flight model with ground effect, translational lift, SAS and wheels;
engine/APU/electrics start-up with cautions; 30 clickable cockpit controls over
two seats; four MFDs (engines, map with shaded relief, flight, checklist);
helmet symbology; split-screen co-op; chin gun with ballistic rounds; one
mission with route and targets; crash on hard landings and rotor strikes.

Open:
- VR: a `warp_xr::Game` adapter (head pose to the seat camera, hand rays to
  `Cockpit::pick`, grip on the cyclic). Not built yet.
- Online co-op (each seat on its own machine); now one machine only.
- Sound (rotor, turbines, gun), rocket pods, damage model beyond a health bar,
  a richer cockpit (the tub is boxes; the canopy cut leaves flat side walls).
- Measure frame time on Mancave, Quest 2 and the phone. Only lavapipe so far.
