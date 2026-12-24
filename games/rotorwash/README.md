# Rotorwash

A two-seat attack helicopter sim on the `terrain_fly` landscape. The pilot sits
in the back and flies; the gunner sits in the front and aims the chin gun with
their head. Every switch in the cockpit is a real control you point at and
click: the mission starts cold and dark on a pad, and you bring the aircraft to
life yourself before you lift off and fly the route to the objective.

VR is how it is meant to be played: `--vr` runs it in the PC's headset
(OpenXR: Virtual Desktop, Quest Link, SteamVR). It also runs on a screen, alone
(default) or split screen for two (`--players 2`). Alone, the computer crew
flies or shoots from the seat you are not in (`--ai off` leaves it empty), and
Tab (in the headset: left stick press) swaps seats.

The cockpit is modelled after photographs of the AH-64's, simplified to what
you can use: the pilot behind two big displays with an up-front caution display
and standby gauges, the gunner in front behind the sight display between its
two handgrips. Every switch has its printed label. The start-up
checklist is a sheet of paper on a clipboard, and each finished step is struck
through in pen. The gunner aims with the head (helmet sight) or
through the TADS, the nose sight: a gyro-steadied camera with four fields of
view in day colour, night vision or thermal. In the headset the sight display
always shows its live picture.

![Pilot on the pad; gunner in flight; the TADS in day colour and thermal](docs/images/first-sortie.jpg)

```
cargo run --release -p rotorwash-app -- [--players 1|2] [--seed N] [--hot] [--at-objective] [--ai off]
powershell -ExecutionPolicy Bypass -File games\rotorwash\tools\vr.ps1 [-Hot] [-AtObjective] [-Scale 0.8]
```

`vr.ps1` builds, puts Khronos' `openxr_loader.dll` beside the executable the
first time, and starts `rotorwash --vr`. Start the headset's PC link (Virtual
Desktop's OpenXR runtime, or Link) first. `RW_XR_SCALE` (`-Scale`) is the share
of the runtime's recommended eye size that is rendered.

`--hot` starts with engines running; `--at-objective` starts in a hover over the
targets (gunner practice).

![Headset path, both eyes: pilot; gunner with the live thermal picture on the sight display](docs/images/vr-stereo.jpg)

## Controls

| Key / pad | What |
| --- | --- |
| Mouse / right stick | look around (the gunner's head aims the gun) |
| Left click / A | operate the switch under the dot (guards flip up first) |
| X or Backspace / B | flip a switch back, step a lever down |
| F / Y | take or hand over the flight controls (or click the cyclic grip) |
| WASD / right stick | cyclic: tilt forward, back and sideways |
| Space, Ctrl / left stick up, down | collective: power |
| Q, E / left stick left, right | pedals: turn on the spot |
| LT held while flying | the right stick looks around |
| Right click / LT in the TADS | lock the sight on the nearest vehicle, or let go |
| Hold left click / RT | fire the gun (gunner, master arm on, airborne) |
| T / X | sight: helmet (head) or TADS (camera) |
| N / LB | vision: day, night vision, thermal white hot, black hot (LB while someone else flies) |
| G / RB | TADS zoom (RB while someone else flies) |
| Mouse or right stick in the TADS | slew the sight |
| Tab | swap seat (one player) |
| V | outside view |
| H | help |
| Enter | new sortie after a crash or the end |

In the headset: point the right controller at a switch, trigger operates it,
B moves it back, A takes the controls. Flying is as in
Battlefield: left stick power (up/down) and turning (left/right), right stick
tilts the aircraft. Gunner: X sight, left trigger lock, left grip vision, right
grip zoom, right stick slews the TADS, trigger (pointing at no switch)
fires. Left stick press swaps seat, right stick press help, menu button a new
sortie after a crash or the end.

`--do` also takes `lock`, `fire on|off`, `slew X Y` and `film FRAMES DIR` (24
frames a second as numbered PNGs) for gunnery clips.

## Cold start (mission "Ridge Watch")

Stuck? H (right stick press in VR) adds the next step in words and a ring
round its switch; both are off by default. The pilot's CHK page on an MFD lists all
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
| `data/cockpit.luau` | where every panel, switch plate, switch and display sits, per seat, and what is printed there. Switches are read at each new sortie (Enter); the modelled parts at the next start. |
| `data/mission.luau` | checklist, route and targets. Read at each new sortie. |
| `app/` (package `rotorwash-app`, bin `rotorwash`) | `terrain_fly` embedded as a module (`game.rs`), posing everything that moves (`rig.rs`), the cockpits (`art.rs`), crew, glove and vehicles (`models.rs`), all generated with the modelling kit (`kit.rs`: rounded boxes, lathes, tubes, lofts) and painted at start-up (`bake.rs`: worn paint, webbing, and the printed panels with their labels), display pages (`displays.rs`), the headset (`xr.rs`), quick pictures (`studio.rs`). |
| `sim/src/crew.rs` | the computer crew: an AI pilot that works the checklist, lifts off and flies the route to a hold short of the objective; an AI gunner that finds and shoots targets. | |
| `assets/apache/` | the airframe, copied from Donut Patrol (CC BY 4.0, see its CREDITS.md). |

The game reuses `engine/crates/app/examples/terrain_fly.rs` as a module: it sets
`Fly::pads` (levelled bare ground), `Fly::scene_extra` (adds its own meshes to
the scene on the build thread) and `Fly::views` (cameras for the terrain
update), and turns `World::buildings` off.

## Headless checks

`--studio "SHOTS"` draws the aircraft without the terrain in under a minute, for
work on the cockpit: `pilot YAW PITCH PATH [FOV]`, `gunner ...`, `outside YAW
PATH`, `target K PATH [hot]`, and `hot`, `cold`, `press SEAT SWITCH` in between,
separated by `;`.

`--do "STEPS"` runs without a window and prints state JSON. Steps: `wait S`,
`frames N`, `shot PATH`, `state`, and the game commands `press SEAT SWITCH`,
`back SEAT SWITCH`, `look VIEW YAW PITCH`, `fly COLLECTIVE_RATE X Y PEDALS
SECONDS`, `outside VIEW`, `seat VIEW SEAT`, `tads AZ EL`, `tads target`,
`restart`, `hot`. `--vr-shot PATH [--eye N]` after `--do` renders both eyes of
the headset path side by side (desktop GPU, no headset). The picture
above came from a cold start done entirely by `press` steps.

## Status

Done: flight model with ground effect, translational lift, SAS and wheels;
engine/APU/electrics start-up with cautions; 30 clickable cockpit controls over
two seats; four MFDs (engines, map with shaded relief, flight, checklist);
helmet symbology; split-screen co-op; chin gun with ballistic rounds; one
mission with route and targets; crash on hard landings and rotor strikes.

Also: PC VR through OpenXR with controller pointing, the TADS picture as a
window ahead in the headset; AI crew for the empty seat; TADS with day, night
vision and thermal (white or black hot), a tracker that holds a vehicle in the
crosshair, a laser range and a gun that works out drop and lead; explosions,
burning wrecks and smoke.

Open:
- VR: not yet tried on a headset (built and checked headless only); no Quest standalone build (the
  Quest's minimum renderer cannot draw the procedural terrain).
- Online co-op (each seat on its own machine); now one machine only.
- Sound (rotor, turbines, gun), rocket pods, damage model beyond a health bar,
  glass in the canopy.
- Measure frame time on Mancave, Quest 2 and the phone. Only lavapipe so far.
