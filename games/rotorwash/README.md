# Chopper Duo

The folder, crates and executable are still called `rotorwash`, its first name.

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
two handgrips. Every switch has its printed label; a hand that points at one gets
a ring round it and a card with its full name and position, and after 0.7 s how
it works (`TEXT` in `data/cockpit.luau`). The start-up
checklist is a sheet of paper on a clipboard, and each finished step is struck
through in pen, with the scratch of it and a tap in the hand. The machine answers
each step besides the switch's click (`app/src/wake.rs`): lamps light for a lamp
test, the boost pump labours until the fuel pressure is up, brakes hiss and
knock, generators thump and make the lamps dip, the stability system twitches the
stick, fuel lights with a whoomp, and loose parts and the hands shake with the
APU and the blades. Two rising notes and the up-front display (`PWR 1 IDLE`) say
when the machine has caught up and the next lever wants moving. The gunner aims with the head (helmet sight) or
through the TADS, the nose sight: a gyro-steadied camera with four fields of
view in day colour, night vision or thermal. In the headset the gunner looks
all round from under the nose, the cockpit and the airframe gone, in stereo:
the two eyes' cameras stand up to half a metre apart, so that the valley has
depth. The horizon stays level and the right stick turns the view. Zoomed in it
is a stereo picture ahead. The gunner starts with their own eyes in the
cockpit, where the sight display shows the camera live while you look at it, with
the same zoom and steering; X only makes that one camera fill the view.

Both seats see a small green box low in the view: all the sight and the gun
reach from this aircraft, with a frame and a dot where the gunner looks. It
turns amber near a limit. The gunner's figure turns its head the same way.

The computer pilot takes the controls whenever nobody has them, from any
attitude. It looks a kilometre ahead along its way and never flies faster than
it can climb over what stands there. At the objective it hangs low, about 50 m
over the ground, where nothing hides the vehicles, slides from side to side and
keeps its nose on them, so that the gunner always has something in reach
(`crew::find_hold`, `crew::in_the_gunners_arc`). Damage wears off after five seconds out of the
fire.

The sorties are one story in one valley, and each goes on to the next in the air.
**Hold Fire** (`--protest`, the first) starts on a pad 3.5 km from the town: Command
briefs on the ground and on the way there who is who. It is over the town's largest square: the
leader of the opposition, the VIP, speaks to 3,500 people from a stage before
the ministry, a hall of columns under a dome. A team of ours guards them, in helmets with a blue flashing light
and with blue marks, and the regime's soldiers stand across the street. First
there is only looking: soldiers, squads in the side streets, men on roofs and
two pick-ups count as found once somebody has
had a good look at them, a squad at a time. Who shoots now has lost. The
soldiers fire in the air, take aim and, a minute or so after the helicopter
came, shoot into the crowd, which drops its signs and runs. Shield calls in
the shots. The helicopter's triggers are inhibited for the 4.1 seconds it
takes to hear Command clear Duo to engage, even without audio. The ground
team and the guns outside town react immediately. The VIP drops behind
the stage; once no more than
three soldiers have them in sight, or after 40 seconds, the team runs them 260 m
through the streets to the car (`sim/src/exfil.rs`). Every enemy who sees them
costs the VIP health; hitting two of our own loses it too. More than 60 people dead by them or 10 by us
ends it. All of it is in `protest` in `data/mission.luau`.
**Road Home** (`--escort`) goes on with the VIP in that car. Flown by itself, the
car waits in the street before a house beside the market; once the helicopter is with it
they and two guards come out of the front door and get in. Two military cars go
with it, one before and one behind, and shoot back at nobody. They drive five
kilometres to a safe house in the mountains, where they walk inside: through a
village and then down the narrow street between
the tower blocks of a ski resort, where the helicopter has to follow it: blades
that touch a wall cost a lot, flying into one ends it. Pick-ups with a gun on the bed stand at the end of side
paths and drive out of them at it, now and then one with a rocket launcher, and
men with rifles wait along the way, to be taken out before the car gets there.
Between the town and the village pick-ups come after them, and twice two stand across
the road (`block` in `data/mission.luau`): the car waits 120 m before those until they
are gone.
**The Pass** (`--pass`) follows: the army comes up the same road for the VIP,
fourteen vehicles in two groups. A wreck holds up everybody behind it for some 25
seconds, and a group with a wreck before it and one behind it is shut in for good.
Lorries that stand let their men out. Armoured cars shrug off the gun and
one Hellfire destroys them; the computer pilot launches one at each. It is lost when the
first of them reaches the safe house (`column` in `data/mission.luau`).

Three more stand on their own in the start menu: **Open Sky** (`--guns`), the four
anti-aircraft guns round the town, each with a few riflemen, **Ridge Watch** (`--camp`), a camp to clear,
and **Market Day** (`--city`), the market in the same town,
and 10,000 people in its streets (`--people N`, to try 0 to 40,000). Eighteen
armed men and two gun trucks hide among them and on the roofs. Shots and
explosions make the people run and scream; hitting more than 20 ends it. The
computer gunner holds its fire while anybody stands within three metres of what
it aims at, and the computer pilot circles over the roofs.

The driver calls out on the radio what comes from where. Whoever the
driver or Shield calls out is marked for the crew. A bar shows how the car
is doing and how much road is left; it is lost at zero.

**Radio and intercom.** In solo play the two crew talk to each other and
answer Command, Shield (the team with the VIP) and the driver. Two human
players or `--ai off` leave the cockpit conversation to you. The other
stations still call. The open microphone on the square carries the crowd,
warning shots and panic. The cockpit intercom has a wider bandwidth.

The pilot and gunner call out a new sighting by type and clock direction
relative to the nose. The caption includes range. There is one shared
channel, with at most one contact report every 11 seconds and a 32-second
quiet period within 70 m of the last reports. If a target is hidden, dead,
older than 2.8 seconds or the observer has changed seats before the channel
is clear, the report is dropped. An urgent message displaces queued chatter
and waits for the current speaker to finish. A restart clears the channel.

The game plays the recordings locally. `app/src/radio.rs` chooses the lines
from mission events and sightings. `sounds/radio.tsv` indexes the mono
recording, with the original take IDs and caption text. See
[`sounds/CREDITS.md`](sounds/CREDITS.md) to rebuild it. To record a sortie
including the actual sound mix, run from the repository root

```sh
cargo run --release -p rotorwash-app -- --protest --at-objective --do "autocrew; wait 115; state" --wav build/hold-fire.wav
```

Nobody is marked before somebody has seen them (`sim/src/spotting.rs`). Command
knows some positions exactly and others only as an area: a circle with a question
mark to search. A look marks an enemy after about a second in plain sight, longer
the smaller it looks in the picture, one at a time, so that zooming in helps and
sweeping the camera does not. Out of sight the mark stays at the last place for a
minute and then fades. A pilot marks one too, by pointing the head at it (Y in the
headset, right click or pad A while flying): `World::point_out`. The gunner tags with Y too
(Q, pad left): the enemy near the sight or else that spot on the ground, and again to let
go (`World::tag_from_the_sight`). There is one tag. It keeps white corners until
it is down, the AI gunner takes it first, and Hellfires go there; the gunner's lock is for the
gun alone. The crew call out what was tagged, the computer pilot turns to it and launches one
missile for each tag, or says why not (people near it, none left), and the
gunner tells whether it hit (`Net::follow` in `app/src/radio.rs`).

Trees hide, and both ways: a line of sight goes through 2.2 m of crown at most, near either end
(`spotting::leaves`), so who stands in a wood is neither marked nor sees the
aircraft. Enemies shoot at it only after they have had it in sight for about a second (`Intel::eyes`).
The crew itself forgets sooner (`World::fresh`, 6 s). The computer crew plays by the same marks: its
gunner fires only at what is known, in reach and in arc, and its pilot weighs
posts round the car by how well the gunner can shoot from them, and leaves when
it is hit (`crew::Guard`). The gunner is a person: it swings over, hesitates, starts
off target, corrects burst by burst and lingers on what it has hit; hurried
when the aircraft is hit. 
The men are Warp Humans (`app/src/soldiers.rs`, their blood `app/src/blood.rs`): a shell throws them, takes a limb
or tears them apart, and blood and pieces are warm to the thermal sight until they
cool. While he lives each has one skin
(`app/src/posture.rs`): far from the aircraft they talk in pairs, look round and shift their weight; from 650 m they follow
it with their eyes and from 430 m with the rifle, or aim at the car once it is near (`World::aims_at`). He falls from the
posture he had. Skins are shared between sorties (`soldiers::skins`), about 34 for all of them. The man on a pick-up falls like them, and so do the people of the town: up to 12 for one hit
and 24 at a time turn from walkers of the crowd into such bodies in the same clothes, the rest lie down. A vehicle that is shot often burns first and blows up later, or burns out. The computer crew can play either seat of both.

In the headset the hands work the cockpit: a fingertip pushes keys and throws
switches the way it pushes them, a grip of either hand held on a power lever moves it through
its gates both ways (forward is more; also in the air, where OFF needs a firm pull), a grip held on the checklist takes the paper off
its board to read it, and a grip held on a switch flips it. The displays are touched the same way, or pointed at and pressed with the trigger
(`sim/src/glass.rs` has their areas, for drawing and pressing alike): a dot
shows the place, the area under it lights up, and the names along the bottom
change the page. The controller
ticks at a touch and at the click. Out of reach the right hand still points,
and the trigger presses. In the air, with the controls in hand, the consoles'
switches answer the pointer only; the grips elsewhere hold the stick and the power.
The hands (`app/src/fingers.rs`) are a Warp Human's: the forefinger points by itself, the
grip closes the others and the trigger bends the forefinger. `--studio "hands GRIP TRIGGER PATH"` shows them.

Start (the Quest's menu button, Enter) opens the menu: resume, restart, change
seats, skip the start-up from now on, the ring round the next switch, the
controls and six steps to fly. The sortie stands still behind it. All the
explaining lives there; nothing on the screen repeats the keys.

![Pilot on the pad; gunner in flight; the TADS in day colour and thermal](docs/images/first-sortie.jpg)

```
cargo run --release -p rotorwash-app -- [--players 1|2] [--seed N] [--hot] [--at-objective] [--escort] [--pass] [--ai off]
powershell -ExecutionPolicy Bypass -File games\rotorwash\tools\vr.ps1 [-Hot] [-AtObjective] [-Scale 0.73]
```

`vr.ps1` builds, puts Khronos' `openxr_loader.dll` beside the executable the
first time, and starts `rotorwash --vr`. Start the headset's PC link (Virtual
Desktop's OpenXR runtime, or Link) first. `RW_XR_SCALE` (`-Scale`) is the share
of the runtime's recommended eye size that is rendered.

`--hot` starts with engines running; `--at-objective` starts in a hover over the
targets, or behind the car with `--escort` (gunner practice). For a picture of
the car: `--escort --hot --do "seat 0 gunner; autocrew; wait 75; beside 50 14"
--vr-shot PATH`.

![Headset path, both eyes: pilot; gunner with the live thermal picture on the sight display](docs/images/vr-stereo.jpg)

## Controls

| Key / pad | What |
| --- | --- |
| Mouse / right stick | look around (the gunner's head aims the gun) |
| Left click / A | operate the switch under the dot (guards flip up first) |
| X or Backspace / B | flip a switch back, step a lever down |
| F / Y | take or hand over the flight controls (or click the cyclic grip) |
| WASD / right stick | tilt the aircraft; it keeps the tilt you leave it in, all the way round if you hold it |
| Space, Ctrl / left stick up, down | climb, sink; centred it holds its height |
| Q, E / left stick left, right | turn |
| LT held while flying | the right stick looks around |
| Right click / A (gunner) | lock the sight on the vehicle in the crosshair, else on that spot on the ground; again lets go |
| Right click / A (pilot, flying) | mark the enemy you look at |
| Q / D-pad left (gunner) | tag the enemy near the sight, or that spot, for the pilot's Hellfires |
| Hold left click / RT | gunner: fire the gun (airborne; the first shot switches MASTER ARM and GUN on). Pilot with the controls: a Hellfire |
| T / X | gunner: helmet (head) or TADS (camera); pilot: look through the aircraft |
| N / LB | vision: day, night vision, thermal white hot, black hot (LB while someone else flies) |
| W, S / left stick up, down (gunner) | TADS zoom, smoothly in and out while someone else flies |
| G / RB | gunner: TADS zoom one step; pilot, flying: Hellfires or rockets |
| Mouse or right stick in the TADS | slew the sight |
| Tab | swap seat (one player) |
| V | outside view |
| Enter / Start | menu |

A hand held up close before the eyes (within 36 cm, for a quarter second) turns
into its controller, with a label at every button that does something now, for
this seat (`app/src/buttons.rs`; `does` follows `VrGame::input`, change both).
The buttons light up when pressed and do nothing else meanwhile, except the menu's.
`--vr-pose "0 0 0 0 2"` holds both up for a picture.

In the headset: point the right controller at a switch, trigger operates it,
B moves it back, A takes the controls. Left stick: climb, sink and turn; right
stick: tilt. For fine work hold a control in the hand: with the right grip
closed the glove is on the stick and the wrist tilts and twists it, with the
left grip closed the raised or lowered hand works the power; where the hand
closed is the centre, and it never reaches the thumbstick's speed. Left stick
press changes seats. Gunner: the head aims, and the right stick moves the aim
beside it, both at once. The gun fires only while the right grip is held (ARM
in view, a soft tone); then the trigger fires, else it works the switch the hand
is at. The laser pips low on a spot of ground and twice, higher, on a target. A locks on the vehicle at the cross (within a twentieth of the
picture, in plain sight) or else on the ground there, and the sight, laser and gun
stay there; without a lock the aim is where the head looks; X looks
through the helicopter's floor and walls; the
left stick zooms the camera smoothly, forward is in. B in the air (or the NVS MODE and VIDEO switches) changes the
vision. Pilot: A on the right hand changes between Hellfires and Hydra rockets (`sim/src/hydra.rs`),
which fly straight, leave in a ripple while the trigger is held and come down
where the round cross is, so the whole aircraft is the aim. One that bursts within five metres of a
vehicle's outside destroys it; armour takes two on its plates, and next to nothing from the gun.
The one orange mark, a small ring with a dot, is where the gunner aims, the same in every view and on the
displays (`aim_mark`). With the stick in the hand the trigger fires them, or a Hellfire at
the tag, else at a vehicle within 11 degrees of the nose, else straight ahead. It climbs only over a ridge in between.

A window on the PC shows what the left eye sees (`warp_xr`'s mirror); closing
it, or "Quit the game" in the menu, ends the game. With the headset off the
game is silent.

Nothing in view shows the route, only the goal: a small plate over it and a mark on
the heading tape. The route itself is on the map and flown by the AI pilot. `mission::route`
lays it: along the valleys, round the mountains instead of over them, 450 m
apart, 60 m above the highest ground around each point and never steeper than 16 %.

Trees are solid (`sim/src/trees.rs`): twigs in the rotor crackle and cost a
little, a stem in the disc costs a third of the aircraft, and a trunk in the
hull's way at speed is the end. `--do "graze SHARE"` holds the disc beside the
nearest tree. Weapons bring them down (`sim/src/timber.rs`): a trunk stops three
rounds and falls away from them, a rocket or Hellfire fells those round its burst.

Buildings take damage. A small hit leaves a hole with a broken edge and soot
(`app/src/breaches.rs`). A larger one takes pieces out of the building
(`sim/src/ruin.rs`, meshes in `app/src/ruins.rs`): floors and rooms show, rounds
fly through, and what nothing holds up any more comes down. A crowd that is hit leaves one stain in and round the crater
(`Craters::bleed`). `--do "strike gun|rocket|missile RIGHT UP"` hits where the camera looks.

From time to time somebody near shoots a missile (`sim/src/seeker.rs`): INCOMING
with an arrow and a warble that quickens. A hard turn across its way shakes it
off; the computer pilot does that by itself. `--do "missile"` calls one.

What breaks up in the air falls all the way to the ground first. A hard crash
ends the sortie at once: black, silent, and two seconds later a
large TRY AGAIN, which starts the same mission in the air, in the pilot's
ordinary view. The aircraft doesn't bounce.

A new try goes back in time: trees, buildings, traffic and craters are as they
were when that mission began (`Before` in `app/src/game.rs`). Going on to the
next mission keeps the damage. A trigger that was held at the start fires
nothing until it is let go.

Nothing to read is locked to the head: text there sits in the corner of the eye
and cannot be read. Speed, height, heading, the way to go and messages stand in
the windscreen (`xr.rs` `glass`), the menu and the loading screen hang still in
the room. At the widest zoom the camera turns exactly with the head, so its
picture stands still in the world; zoomed in it turns as much less as it is
magnified.

`--do` also takes `lock`, `fire on|off`, `destroy TARGET`, `slew X Y` and `film FRAMES DIR` (24
frames a second as numbered PNGs) for gunnery clips.

## Cold start (mission "Ridge Watch")

An amber ring marks the next switch (the menu turns it off, or skips the whole
start-up). The pilot's CHK page on an MFD lists all
of them. In order: battery, anti-collision light, boost pump, APU (lift the
guard, then the switch, wait for 100 %), MFDs, rotor brake off, engine 1 start
then its power lever to IDLE at NG 12 %+ (too early is a hot start), the same
for engine 2, generators, APU off, both levers to FLY, wait for NR 100 %, SAS
on, parking brake off, take the controls and lift off. Doing things out of
order gives cautions on the screens, never a stuck game.

Then fly the route on the TSD map page (MAP along the bottom of a display, or its PAGE key; +/-
change the map range) to OBJ HAWK, where the gunner
destroys four trucks and two AA guns. The AA guns shoot back.

Once airborne the pilot's engine page makes way for WPN: Hellfire or rockets to
choose by touch, what is left of both, the target and its range. CAM beside it
shows what the gunner's camera sees (thermal, unless the gunner chose otherwise), live in the headset
while the pilot looks that way, with a cross where the gunner aims. On a
desktop the page shows only where the gunner looks. It costs 1.3 ms of GPU time
in flight (RTX 5070 Ti, 2100x2260 an eye, temporal-performance), 256 or 512
pixels wide alike: a view more is fixed work.

## On the Quest itself

`quest/` (package `rotorwash-quest`) runs the game on a Quest 2 without a PC.
It is a trial: it draws headless, but has not been timed on a headset yet.
It compiles the app's own modules, so cockpit, controls, sound, HUD and
simulation are the same, and replaces what the low tier cannot draw:

- `land_mesh.rs`: the valley as 512 m chunks out to 10 km, with roads, water
  and 120,000 simple trees, each with coarser levels for further off;
- `far.rs`: from about 350 m a building or parked car is a plain block, and
  street lamps are gone;
- no crowd, no scattered debris, no second view for the gunner's camera on
  the pilot's display, fewer cars, and trees do not fall.

```
cargo run --release -p rotorwash-quest -- --do "hot; wait 1" --shot build/eyes.png --eye 1832
python3 engine/tools/build-quest-native.py --game rotorwash --install
```

The first draws both eyes on any machine and prints the triangles; the second
builds the app ([requirements](../../engine/docs/quest-native.md#build-and-install)).
The workflow `quest-native.yml` builds the same APK on GitHub.

## Layout

| Path | What |
| --- | --- |
| `quest/`, `android/` | the app for the Quest itself, above |
| `sim/` (package `rotorwash`) | everything that decides: flight model (`flight.rs`), aircraft systems and the start-up (`systems.rs`), cockpit switches and picking (`cockpit.rs`), mission (`mission.rs`), the world tick (`lib.rs`). No renderer; `cargo test -p rotorwash`. |
| `data/cockpit.luau` | where every panel, switch plate, switch and display sits, per seat, and what is printed there. Switches are read at each new sortie (Enter); the modelled parts at the next start. |
| `data/mission.luau` | checklist, objective, targets and what stands round them (`scenery`, shapes in `app/src/camp.rs`; a change there shows after a restart). |
| `app/` (package `rotorwash-app`, bin `rotorwash`) | `terrain_fly` embedded as a module (`game.rs`), posing everything that moves (`rig.rs`), the cockpits (`art.rs`), crew and vehicles (`models.rs`), the camp (`camp.rs`), the worn ground and dirt roads of camp and base (`yard.rs`), remembered ground heights for the simulation (`land.rs`), all generated with the modelling kit (`kit.rs`: rounded boxes, lathes, tubes, lofts) and painted at start-up (`bake.rs`: worn paint, webbing, and the printed panels with their labels), display pages (`displays.rs`), the start menu and its saved settings (`menu.rs`), when each sound plays (`sound.rs`), how the machine answers the start-up (`wake.rs`), what shot vehicles lose (`wrecks.rs`: parts blacken, fall off and lie burnt), the headset (`xr.rs`), quick pictures (`studio.rs`). |
| `sim/src/escort.rs` | Road Home: the car, the pick-ups and the men, all moved in metres along the road. Who comes when stands under `escort` in `data/mission.luau`. The road is found at the start (`mission::valley_road`: the flattest way from the pad through the valley) and laid into the ground as a `Track`. |
| `sim/src/column.rs` | The Pass: the column on the same road, how wrecks stop it and how it gets round them, the men who get off, who shoots. |
| `sim/src/village.rs`, `app/src/village.rs` | The village and the ski resort past it: where the houses stand along the road (each on a level plot, none in the way), tower blocks of 8 to 17 storeys with a street that narrows from 34 to 23 m between them, footbridges 20 m over the road; what of them stops a helicopter from above and from the side (`scrape`), a round or the laser (`Houses` finds them by place: the town has a thousand); and their shapes. `--studio "house 0 a.png"` shows one (4 to 6: the blocks), `--do "village 130 26"` hangs before the village, `village -70 11` in the street between the blocks. |
| `sim/src/city.rs`, `app/src/city.rs` | Market Day: the town's plan: 18 by 12 blocks of 68 by 56 m (about 1,530 by 880 m) in districts (`District`: the old centre with its squares, market and ministry, closed blocks of terraces and flats, glass towers, works, parks, and on the edge here and there homes with gardens). The missions play in the centre (`CORE`), which `blocks()` gives first; houses, armed men and the people, who walk in lines round the blocks and over the squares as `kern::walk::Walk`, run every way from whatever goes off, whoever shot (`Crowd::startle`, `Crowd::tick`), and fall. The GPU moves them; the simulation computes where one is only when something goes off there. The town looks for level land in the sun, clear of camp, base and road, and is levelled into it. `--do "city X Z UP DEG DOWN"` hangs over it, in metres right and back of its middle. |
| `sim/src/crew.rs` | the computer crew: an AI pilot that works the checklist, lifts off and flies the route to a hold short of the objective; an AI gunner that finds and shoots targets. | |
| `sounds/` | synth patches in Luau: `cockpit.luau` (switches, contactor, caution, horn), `engines.luau` (APU, turbines, rotor and wind, each one long voice that follows the simulation), `weapons.luau`. Being hit and shot down are recordings (`*.ogg`, baked by `tools/hit-sounds.py`, credits beside them). Judge a change with `warp-audio render FILE --sound NAME`. The rotor and the engines are held to recordings of real helicopters, by octave and by pulse (noise bursts at 19 Hz, no clean tones); the recordings are on branch `claude/rotorwash-media`, `ref/`. |
| `assets/apache/` | the airframe, copied from Collateral Damage (CC BY 4.0, see its CREDITS.md). |
| `assets/controllers/` | the Quest 2 Touch controllers from `@webxr-input-profiles/assets` 1.0.20 (MIT, Amazon, see its LICENSE.md), unchanged. |

The game reuses `engine/crates/app/examples/terrain_fly.rs` as a module: it sets
`Fly::pads` (levelled bare ground), `Fly::scene_extra` (adds its own meshes to
the scene on the build thread), `Fly::warm` (compiles the explosions there; in a headset it also draws one unseen frame) and
`Fly::views` (cameras for the terrain update), and turns `World::buildings` off.

## Headless checks

`--studio "SHOTS"` draws the aircraft without the terrain in under a minute, for
work on the cockpit: `pilot YAW PITCH PATH [FOV]`, `gunner ...`, `outside YAW
PATH`, `target K PATH [hot]`, `camp K PATH`, and `shoot K ROUNDS`, `wreck K`, `hot`, `cold`, `press SEAT SWITCH` in between,
separated by `;`.

`--do "STEPS"` runs without a window and prints state JSON. Steps: `wait S`,
`frames N`, `shot PATH`, `state`, and the game commands `press SEAT SWITCH`,
`back SEAT SWITCH`, `look VIEW YAW PITCH`, `fly POWER X Y PEDALS
SECONDS`, `outside VIEW`, `seat VIEW SEAT`, `tads AZ EL`, `tads target`,
`menu [down|pick|back]`,
`restart`, `hot`, `autocrew` (the computer takes both seats). With `KERN_CPU_SPANS=1` `--vr-bench`
also says what each system of the game costs the CPU (`game_cpu_ms`). `--vr-shot PATH [--eye N]` after `--do` renders both eyes of
the headset path side by side with the HUD's quad where it hangs (desktop GPU, no
headset). `--wav PATH` records what the player hears during the steps. The picture
above came from a cold start done entirely by `press` steps.

## Status

Done: flight model with ground effect, translational lift, SAS and wheels;
engine/APU/electrics start-up with cautions; 30 clickable cockpit controls over
two seats; four MFDs (engines, map with shaded relief, flight, checklist);
helmet symbology; split-screen co-op; chin gun with ballistic rounds; one
mission with route and targets; crash on hard landings and rotor strikes.

Also: PC VR through OpenXR with controller pointing, played on a Quest 2 through
Virtual Desktop; the gunner's full camera view; a start menu; sound for the
start-up, the flight and the gun; AI crew for the empty seat; TADS with day, night
vision and thermal (white or black hot), a tracker that holds a vehicle in the
crosshair, one tag for the pilot's missiles, a laser range and a gun that works out drop and lead; explosions,
burning wrecks and smoke.

Open:
- VR: 90 frames a second (11.1 ms) in the headset is still to be proven. Headless on an
  RTX 5070 Ti, 1822x1962 an eye, native, GPU p50/p95 ms: on the pad 5.3/5.9, low over the
  forest 5.9/7.7, gunner's zoomed camera at the camp 6.2/6.6, a whole mission flown by
  the computer 6.0/6.8; CPU 2.5/3.4
  ([measurements](../../engine/docs/log/2026-12-25-chopper-duo-second-night-run.md)). The
  headset runs with `KERN_COMPACT_SHADE=1 KERN_FOOTPRINT_LOD=1 KERN_FOREST_CARDS=1
  KERN_COMPACT_MIRROR=1`, native, scale 0.73 and no clouds unless a variable says
  otherwise. `RW_FULL_BLASTS=0` lowers the explosions for measuring. `RW_EDGE` is the angle
  from the middle of the eye past which light is worked out per 2 x 2 pixels (40; 0 is off). Card trees near the
  pad show large flat leaves, and tree shadows are the largest pass there. No Quest
  standalone build: the Quest's minimum renderer cannot draw the procedural terrain.
- Online co-op (each seat on its own machine); now one machine only.
- A damage model of our own aircraft beyond a health bar,
  glass in the canopy.
