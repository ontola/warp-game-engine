# Collateral Damage

Officer Frank Glaze, badge 404, is three breakfasts into the early shift when
the bank alarm goes off. His partner takes the second seat. Together they
share a cork board at the station, a ticket book and a growing stack of complaints.
Frank keeps his partner seat free: someone who starts alone gets one short card
saying the game is best in co-op ([partner_tip.module.luau](partner_tip.module.luau)).
It leaves after nine seconds, or as soon as a second player joins.
The package keeps the original `warp-theft-auto` ID so existing links still work.
It was called Warp Theft Auto and then Donut Patrol before.

At East Docks, look for waves breaking around the harbour rocks and against
the piers. The moored ferry stirs the surface along its hull. Flying low
over the bay or shooting into the sea also disturbs the water. These
effects leave the driving and flight boundaries intact.

For the planned duo and co-op story, see [Characters and story concept](CHARACTERS.md).
See also [three mission pitches](#mission-pitches) for future cases.

## First shift

Start in the police station on the ground floor of Meridian Tower. Press
**F / Y** by the cork board to read the pinned notes. Use the arrows or
D-pad to pick one and **Space / A** to take the case for the crew. You can
also walk out the south entrance and go on patrol. On the street, **R / X**
marks the route back to the blue **P** on your own map.

1. **Bank Run** starts at the station. Take the cruiser outside with F or Y. Keep the red
   wagon in sight within 22 m for five seconds until the driver pulls over.
   Both local crews can contribute to the same pursuit.
2. **Air Support** sends you to the marked Apache. Follow the accomplices
   from the air within 42 m horizontally and 3 to 95 m above the road.
3. **Walking the Beat** requires two reported suspects and one parking fine.
   Follow the pink dots. Arresting an innocent adds a complaint. Frank can
   even fine his own cruiser.

Each case opens with a short film. In Bank Run the alarm bell
rings while a robber sprints out of the bank on Exchange with a bag, jumps into
the wagon and tears away past the lens. Then the radio finds Frank. Air Support circles the waiting
Apache and finds the accomplices through a long lens at the docks. Walking
the Beat orbits the officer on the pavement. When the getaway wagon gives up,
the camera drops to its front wheel, watches the crew climb out, and holds on
their raised hands while **GETAWAY CREW BOOKED** comes up. During the chase the
view widens and rattles with speed. A wreck gets a slow long-lens push instead. Stories open
and close the same way, and the first street call of each kind cuts to the
security camera that saw it, for officers on foot or standing still. The shots use letterbox
bars, title cards and a real lens with depth of field. Your controls rest
while a shot plays (a driver brakes, a pilot hovers). Press **F / Y** to skip
back to play; each seat skips on its own. The shots live in
[mission_shots.module.luau](mission_shots.module.luau) and play through
[director.module.luau](director.module.luau); the robber and the surrender are
staged by [heist.module.luau](heist.module.luau). Logic tests set `state.cutscenes=false` to keep straight play. Render them headless with
`warp script games/warp-theft-auto games/warp-theft-auto/scripts/mission-shots.json --out OUT`.

Dispatch sends the first street call about 22 seconds into patrol, then
another every 4½ to 5½ minutes while on duty. Intervene in a shop robbery,
street robbery, fight, drug deal, graffiti incident or an illegal movie
download. Ticket an illegally parked car, or follow a speeding, weaving or
stolen car for four seconds. The pinboard's **Next street call** starts
the next incident immediately for a quick demo.

The map stays visible during play, including inside the station and lift.
A floating button appears over the case notes or lift panel when you can use it.

Stopping a marked suspect by force also clears the incident and pays the
crew a $250 bonus. This includes the getaway driver in either pursuit.
A suspect's death counts toward the case, never against the officer.

If a pedestrian or motorist witnesses a civilian casualty, the radio
shows a call in progress. The call takes three seconds. Once dispatch
receives the report, a marked unit leaves six seconds later. Each
officer has a separate record. An injury earns two stars and a fatality
starts at three. Wrongful arrests come with a direct complaint worth one
star. Further offences raise the response up to five stars. During pursuit
the map zooms in and marks the pursuing officer in flashing red and blue.

Internal Affairs pursues one officer at a time. When you stop or go on
foot the driver parks, gets out and tries to take you into custody. You
can break contact before the arrest. If the pursuing officer goes down
after leaving the car, dispatch sends another unit six seconds later.
Once caught, you see the same
square-jawed officer put a hand on your shoulder as the camera moves in.
He addresses Frank by name and calls the others “officer”. Each
[recording](assets/audio/CREDITS.md#donut-patrol-arrest) drives his jaw
and has two subtitle cues in the arrested player's view.
Your partners keep their own cameras and can carry on playing. After
the fade to black, the camera pulls back from Gnocchi to Commissioner
Biscotti. He asks why you're there and counts reported fatalities.
Two days later, you're eating a donut at a table in Port Donuts, across
the atrium from the station. After the second bite, play resumes in the shop.

Port Meridian is a 36-block coastal city you can explore on foot, by car or by helicopter. One to four people share the streets, traffic, time of day and case notes. Each local player has a camera and a north-up map. A Splitscreen Club party can change seats during play.

## Play

Local players and residents use [correlated adult profiles](../../engine/docs/warp-humans.md#correlated-adult-profiles).
To try a particular look, copy the seed and appearance settings from
[Human Portraits](../human-portraits/game.toml) into `[humans.local]` in a
local package. Keep the player count, reserved slots, variety and grip.
The `wta_climb` example accepts that game directory after the output directory.

[Play on Splitscreen Club](https://splitscreen.club/play/?game=warp-theft-auto&players=1)

[Play with low material detail](https://splitscreen.club/play/?game=warp-theft-auto&players=1&detail=low) for simpler stone, glass and window interiors. On desktop set `WARP_SURFACE_DETAIL=low` before starting Warp. The regular profile shades brick bevels, recessed mortar and inset window frames in the moving sunlight. Street-level windows show people before the fully furnished room loads.

The browser playtest supports one keyboard player and additional seats on controllers. On the solo game link, click the city for mouse look and sound, then use WASD or F. A controller can take the first seat with A. In the Game Room, Enter joins the keyboard and A joins a controller. The host requires WebGPU. On first launch, the **Preparing graphics** screen stays up while the GPU compiles the cityâ€™s shaders. Browser interiors sample bounced window and fixture light as you approach. Devices with at least 17 sampled textures per shader stage can also draw the glass. To build the same single-game shelf locally, run `python3 engine/tools/build-web.py --warp --games warp-theft-auto --luau-only --serve`, then open `http://localhost:8790/?game=warp-theft-auto&players=1`.

From the Warp repository root, run the game with Cargo. Use the second command for four local players. The keyboard controls the first seat and controllers drive the other seats.

```sh
cargo run --locked --release -p warp -- run games/warp-theft-auto
cargo run --locked --release -p warp -- run games/warp-theft-auto --players 4
```

At dusk each car's headlights share one beam just ahead of the bumper. It follows the chassis through pitch, roll and reversing between simulation ticks. Older Club hosts use the tick pose with extra clearance while reversing. Traffic and buildings can still cast shadows in the beam.

Follow Exchange Avenue west through Lido Gardens to reach the 1.68 km paved loop. Both branches lead to the red-roofed shelter at Cape Lookout. The ochre line on the minimap marks a 907 m gravel trail connecting the two branches through Mariner Wood. Expect hairpins and a loose surface on the climb. Select Mariner Ridge Rally at the station board for a timed run.

Shoot the red crate with the yellow hazard stripe across the junction from the starting cars on Exchange Avenue. There are two more crates at the eastern docks. A shot ignites the crate, damaging exposed people and cars within 14 metres. The crate returns after 15 seconds once the site is clear. For a scripted blast, add a story step such as `{op="explosion",pos=vector.create(10.7,.625,-10.8),radius=5,text="Signal from the docks"}`. It plays once when the story reaches that step.

Fresh rounds use a new city seed and the same officers. Explicit seeds and headless replays start **Harbor Transfer** for compatibility. Choose **Bank Run** on the station pinboard to go on duty. The clock starts at 16:00 and a full day takes forty minutes.

| Action | Keyboard and mouse | Controller |
| --- | --- | --- |
| Walk and look | WASD, mouse | Left and right sticks |
| Sprint | Shift | RB |
| Jump, vault or catch a ledge | Space | A |
| Pull up from a hang, or climb to the ledge above on a wall | Space again | A again |
| Traverse a ledge or let go | Move along the wall or away from it | Push the left stick along or away from the wall |
| Stand on a car and move about on it | Jump onto it, then WASD | Jump onto it, then the left stick |
| Use the panel in the lift or skip the film on 13 | F or I | Y |
| Move the fingertip | WASD | Left stick |
| Confirm a different floor | Space, F or I | A or Y |
| Leave the panel without travelling | Backspace | B |
| Optional shortcuts for floors, lobby and roof | Arrow keys | D-pad |
| Locate HQ away from the board | R | X |
| Read a note and take the case at the board | F, arrows and Space | Y, D-pad and A |
| Board or confiscate a nearby civilian car | F | Y |
| Arrest a nearby pedestrian | Backspace | B |
| Issue an $85 parking ticket | Down arrow | D-pad down |
| Eat a donut to recover up to 15 HP | Left arrow | D-pad left |
| Edit a Luau story or West Cape in the browser | F2 | |
| Weapon wheel on foot | Hold Q, point with the mouse or use the left/right arrows, release Q to equip | Hold LB, point with the right stick or use the D-pad, release LB |
| Aim and fire the equipped weapon on foot | Hold right mouse to aim, left-click to fire | LT and RT |
| Take a vehicle or get out | F | Y / North |
| Accelerate or brake and reverse | W / S | RT / LT or left stick |
| Steer and handbrake | A / D, Space | Left stick, A |
| Traction and stability control on or off (the rally car starts with them off) | Up arrow | D-pad up |
| Pilot: climb, descend and turn | W / S, A / D | Left stick vertically and horizontally |
| Pilot: pitch and bank | Arrow keys | Right stick |
| Start a Gnocchi Wave in free flight | Hold Tab | Hold Back / Select |
| Pilot: fire rockets | Left mouse | RT |
| Gunner: aim, zoom and fire | Mouse, hold right mouse, left mouse | Right stick, hold LT, RT |

Jump toward a bench to vault it. A jump toward a reachable higher edge catches it automatically. Release the stick to keep hanging, move along the wall to traverse it, or steer away from the wall to drop. Jump again to pull up. The top must have space to stand. Try the kiosk at (17, −10.6) in Civic Center and the single containers at the eastern docks. Static city collision boxes and street benches support traversal.

On a street car, the driver and passenger approach their own front doors and step into the seats. Occupancy changes immediately. Driving away speeds up the transition. Walking away on exit ends it early.

The front seats follow the chassis as it leans. The officers bend their knees to fit the cushion height and leave clearance for their caps under the Comet's lower roof.

To reproduce the bench, ledge and car tour with the same seed and camera angles, run `cargo run --locked -p warp --example wta_climb -- build/wta-climb`. It saves a 30 fps sequence of PNG images.

Walk through the entrance under the lit strip to enter any office, hotel or dock warehouse. Its glass double doors swing away from you as your hand pushes the bar, and close behind you. The ground floors have reception desks, conference areas, hotel suites or freight racks. You can walk back out through the same doors.

Each of the twelve traffic cars has a seated Warp Human driver. You can see and hit the driver through the windows. A metal door or pillar can stop the shot. Taking a slow car makes its driver step out and run. Trapped drivers also try to get out when their escape stalls or the car catches fire.

Traffic drivers flee when a shot strikes their car or passes close to its body. They accelerate, take intersections without waiting, and leave less braking room. A driver facing the shooter may turn around into the opposite lane. After several quiet seconds the driver returns to normal speed and yields again.

The eastern heliport and the roof of Meridian Tower each have a two-seat helicopter. Look for teal markers on the map. Board a landed helicopter with **F / Y**. The first player flies. The second has a separate view and takes over if the pilot leaves. Land before getting out.

Take a parked car or wait alongside a traffic car at a stop. Slow down to get out. A helicopter must land first. On the map, white marks your position and heading, coral marks other players, teal marks available helicopters, and gold marks the current job.

Every player starts with the pistol equipped. The wheel also contains a grenade launcher, the stock Growing Guns rifle, and its Shotgun, Uzi and Sniper upgrades. Hold the trigger to repeat Growing Guns shots. Their magazines refill after the last round. Aiming the sniper narrows the field of view. Each player can change weapons independently while the city keeps moving. The launcher fires a visible projectile that arcs through the scene. The fireball has a 5.5 m effect radius. Damage reaches 17 m, falls off quadratically, and stops at cover. Close hits on people produce Growing Gunsâ€™ red mist and fragments from their current pose. Nearby fallen people keep their last physical pose. A second shot can move a limb, and a close explosion can fragment the body. Wheels can hit a fallen pedestrian on a later pass. These follow-up hits give no additional defeat credit.

A crash can dent the body or tear off a panel or wheel. Missing wheels affect steering and acceleration. When a damaged engine catches fire, slow down and get out with **F / Y**. A wreck cannot be driven. Anyone still inside loses all health, and nearby players can lose HP too. At zero HP, your view shows a countdown. You return on foot with full health after 2.5 seconds while the rest of the crew keeps playing.

Panel damage reduces acceleration and steering gradually. The opposite pedal keeps its full braking input and can still request a change between forward and reverse when the car stops.

Click the city to capture the mouse. Left-click or press RT to fire. Hold the right mouse button or LT for the shoulder view. The free-roam pistol reaches 75 metres, far enough to shoot across a city block. The crosshair turns coral over a person in range. A short flash at the muzzle marks each shot. A small streak can briefly catch the light along the shot path. A cross at the impact point confirms a hit. You can shoot passing pedestrians, people inside buildings, and story characters. Shooting someone needed by a delivery story can fail that mission. Nearby civilians run when any player fires, even if the shot misses. Gunfire carries 54 metres outdoors and within the same building, or 18 metres across a building boundary. Sidewalk crowds sprint around their block. Park neighbours and indoor workers seek shelter, then walk back to their activities once the shooting stops.

Each resident has an individual sprint pace based on the proportions of their Warp Human and a stable variation in effort. Walkers anticipate crossings and leave shoulder room when running, stopping and returning to their routines. In Old Town they can take a clear connecting street onto another circuit. The [route clock](footpath.module.luau) accounts for uneven street lengths. [Local avoidance](spacing.module.luau) updates detailed walkers every tick and uses the existing 0.4-second samples for the distant crowd.

When a moving car knocks someone over, the contact pushes back on the car at the point of impact. A hard bumper strike can dent the panel and leave a small blood mark that travels with the car. A glancing strike slows the car less. Nearby witnesses can flee a collision they see within 35 metres. A wall or an intervening car blocks their view. A second wheel contact during the same fall can alert a new witness. Nearby voices come from the people reacting. The local mix shuffles twelve calls and staggers replies from the same crowd. [Sound credits](assets/audio/CREDITS.md)

Rook and Vex patrol across the starting intersection under red chevrons. They are separate from the three Ravioli Club rivals on the ship.

Gold diamonds follow the current person or car in the world. At a destination, a gold ring shows where to stop or land. Race checkpoints add four tall posts around the crossing area. Every seat sees the same objective, including when a custom Luau story moves its target.

## Meridian Tower

Choose **Undercover at the Tower** for **The Cat's Cut**, the optional story in the high tower northwest of the central junction. Follow the gold marker to the south entrance under the MERIDIAN sign and brass canopy. Walk straight through reception to the brass doors. They open automatically. If the car is elsewhere, step up to call it and wait until the car arrives.

Walk fully into the lift and press **Y** or **F** to lean toward the numbered panel. Move the finger with the left stick or WASD and release to hold it still. Aim for **13**. The button lights up turquoise. Press **A** or **Space** to travel, or **B** or **Backspace** to step back. The whole keyboard also accepts **I** as an alternative to **F**. For a shortcut, the D-pad or arrow keys can select floors directly. Left selects the lobby (G) and right selects the roof (R).

Stand clear of the doorway until the doors open. Turn around or walk backwards out of the cabin. Only people standing in the car travel together. You can visit all twenty floors, the lobby and the roof at any point in free roam.

On **13**, step out into the lounge to meet Don Biscotti and his cat, Gnocchi. The first visitor appears in the voiced scene with subtitles. Press **F / Y** to skip it. The other players keep control. Return to the lift, select **R** and follow the path to the rooftop helicopter. Press **F / Y** to board.

**Container ship.** Follow the **SHIP** label to the vessel moored by the Ferry Terminal. Fly above the containers until the guide turns mint. The Gnocchi Wave starts automatically. Stay close as the three red markers disappear one at a time. All pilots share one counter.

**Clubhouse.** Follow **CLUBHOUSE** back to the city. Keep above the falling roofline for four automatic pulses. If everyone flies away, progress pauses until a pilot returns. The crew finishes in free flight. Press **F / Y** by the station board and select **Harbor dispatch** to start the ferry run.

If the crew is back on foot during the flight objectives, follow the pickup marker to an available helicopter. An empty aircraft stranded over water or on an isolated rooftop can return to its home pad once the crew moves away and the pad is clear.

**Free flight.** When the Gnocchi Wave prompt appears over an ordinary office, hotel or warehouse, the pilot can hold **Tab** or **Back / Select**. Each pulse changes the roof and landing height. The lobby stays open through stage three. At stage four the occupants evacuate and the room gives way to rubble with open routes through the middle. Everyone sees the same ruins for the rest of the round. Meridian Tower is protected, and the story reserves the clubhouse.

**Harbor Transfer** takes a car to the Ferry Terminal, a helicopter to West Field, and a player on foot to Lido Gardens. Any crew member can handle the next leg. Stop at a driving destination and set the skids down at a landing point. A handoff pays the crew $750. Later contracts mark a specific car for recovery wherever the last driver left it. Free roam stays available throughout.

## Street cars

The first three cars at the starting curb are always the Toyama Sedan, Comet Sport and Harbor Wagon, in that order. A Warp Human waits behind the wheel of the gold Toyama. Walk alongside and press **F / Y** to take over. The driver steps out and the player occupies the seat. A second player can ride along and takes the wheel if the driver leaves. A normal exit from the last occupied seat switches the engine off. If a moving car suddenly loses its driver, the revs settle back to idle. The city seed distributes these models across the other parking spaces and moving traffic. Stories can request a specific body and paint independently, for example `model="sport", paint="pearl"`.

![The starter Toyama before boarding, with the player driving, and after leaving](../../engine/docs/images/wta-toyama-cabin.jpg)

| Car | What to try |
| --- | --- |
| Toyama Sedan | Front-wheel drive and a flat-four with the boxer burble. Use it as the reference on the paved loop. |
| Comet Sport | Sports coupé with rear-wheel drive, a smooth turbo straight six and faster shifts. Try powering out of a gravel bend. |
| Harbor Wagon | Long-roof estate, front-biased all-wheel drive and a low-revving five-cylinder with its half-order warble. Its extra mass and longer shifts are easiest to feel when changing direction or accelerating uphill. |
| Asti Stradale | Sideways' boxy rally hatchback: all-wheel drive and a hard-edged 2.0 turbo four. It turns up in traffic and along the curbs. |
| MV6 | Sideways' short, wide Group B special: a shrieking rally V6 behind the seats, rear-biased all-wheel drive and its own shorter wheelbase. Rare in traffic, and the quickest thing in town to rotate. |
| Porter Van | A tall minibus with a sliding door, rear drive and a lazy four-cylinder. It has no source mesh: [a loft of rounded sections](scripts/bake_van.py) cut into panels, glass, lamps and trim. Heavy, soft and slow to turn. |

To author another model, choose its wheel set, motor patch and handling in [the vehicle catalog](vehicle_catalog.module.luau). Set `body="wagon"` to reuse the Harbor's panels for another trim. Include the model ID in the street list to spawn it in ordinary traffic. For a new silhouette, register the source in [the body cook](scripts/bake_fleet.py) and run `python games/warp-theft-auto/scripts/bake_fleet.py`. The cook writes panel geometry, glazing apertures and contact sections together. Paints and the burnt finish reference the same binary for that shape, and the game loads that geometry once: each paint only adds its materials. Paint, chrome and tyres are Warp's procedural car surfaces (`warpCar` in the glTF material, the clear coat, metallic flakes and road dust Sideways' cars wear; see the [engine's glTF notes](../../engine/docs/warp-cli.md)). Sideways' textured bodies go through [the same cook](scripts/bake_sideways_car.py) with measured shut lines. The game shares wheel meshes across the fleet. The first parked Toyama has gold alloys. Other Toyamas and the Comet use silver alloys. The Harbor has a separate five-spoke factory wheel. Attached wheels and loose wheels keep their design as they scorch. Verify the exported geometry with `python games/warp-theft-auto/scripts/bake_fleet.py --check` and `python games/warp-theft-auto/scripts/bake_stock_wheel.py --check`.

## Edit West Cape in Luau

Press **F2**, select **West Cape layout**, then choose **Apply layout**. The template is the [authored map](west_cape_layout.module.luau). Positions are metres in the X/Z plane, with north towards negative Z. For a first edit, change the rally bend `{-738,-52,4}` to `{-746,-52,4}`. The last number attaches a checkpoint to the bend. Apply the edit and drive through the new turn. **Restore template**, then **Apply layout**, reinstates the published map. **Save .luau** exports a draft.

The definition includes coast slices, the connection to Exchange Avenue, asphalt and gravel bends and widths, hills, forest stands and named places. Moving `places.ferryTerminal` moves the moored container ship and redirects the passenger and dispatch missions. The game rebuilds the affected terrain, road surfaces, collision, tyre grip, minimap and rally positions in the running session. All local seats share the edit. Coast slices meet Port Meridian at its western edge. The grain-field pattern and woodland ground tint are painted in the terrain shader. The city's 36-block street grid is authored separately in [the city generator](world.module.luau).

On desktop, edit the same file while the game is running, or use the live Luau console:

```luau
local map = get_layout()
map.rally.bends[6][1] -= 8
return apply_layout(map)
```

Shipping builds can use a prebuilt mesh. Run `python games/warp-theft-auto/scripts/bake_west_cape.py` after settling on a design, then `--check` to verify it. The exporter runs the Luau definition and compiler and records the geometry signature alongside the mesh. Edits with a different geometry signature use the live mesh builder.

## Write and play a story

At the police station, read a case note with **F** or controller **Y** to choose a shared mission. **Last Ferry** has Mara walk to the curb, ride in your car and walk to the ferry after you drop her off. **Exchange Street Sprint** seats you in a designated pearl Comet Sport and times five checkpoint crossings. **Mariner Ridge Rally** marks a red Kestrel at the eastern gravel trailhead and times eleven gates through the wooded hills. The approach from the city is untimed. Choose **Harbor dispatch** to return to the original delivery jobs.

In the browser, click **Luau stories** or press **F2**. Pick a template, edit its Luau source and choose **Run story**. The city and the other players keep their positions. A successful edit begins the new story at its first step. Each template stores its draft in this browser. **Save .luau** downloads a script you can share, and **Open file** loads one from your device. **Restore template** brings back the shipped source.

To try weapon editing immediately, open **F2**, select **Custom loadout**, change a value and choose **Run story**. A story can equip its owner with a Growing Guns preset and change its parameters while the city is running. This action gives the player a four-projectile shotgun.

```lua
{op="equip", weapon="shotgun", params={pellets=4, magazine=8, spread=0.05}, text="Collect the dockside special."},
```

The Growing Guns preset IDs are `rifle`, `shotgun`, `uzi` and `sniper`. Each accepts `pellets`, `spread` (radians), `interval` and `reload` (seconds), `magazine`, `damage` (in base-rifle hits), `range`, `automatic`, `headshot` (multiplier), `aimFov` (degrees) and the synthâ€™s `velocity` setting. The fitted model reads the same parameters as the firing and sound code. The weapon wheel remembers a playerâ€™s custom build. An equip step without `params` restores the preset. Use `pistol` or `launcher` to equip the city weapons. The data and synth patches come from Growing Guns. Run `python games/warp-theft-auto/scripts/sync_growing_guns.py --check` to verify them against the original game.

A story is a Luau program that returns a table. Give the story an ID and title, define a cast of named people and cars, then return its ordered steps. You can generate coordinates and dialogue using locals, loops and functions. For example, these steps make a courier follow a route you generate:

```lua
local route = {}
for i = 1, 4 do
    table.insert(route, vector.create(8, 0, 18 + i * 3))
end
return {
    id = "quayside", title = "Quayside Courier",
    cast = {
        {kind="person", key="courier", name="Kit", look=23, pos=vector.create(8,0,18)},
    },
    steps = {
        {op="walk", person="courier", points=route, speed=1.5, text="Walk with Kit to the curb."},
        {op="pickup", person="courier", radius=8, text="Stop beside Kit."},
        {op="dropoff", person="courier", pos=vector.create(109,0,60), radius=7, text="Drop Kit off at the harbor."},
    },
}
```

Start with the [passenger script](story_passenger.module.luau), [checkpoint race](story_race.module.luau) or [contract](story_contract.module.luau) for more actions. Positions are in metres. `look` selects a persistent Warp Human appearance. Cars have their own key, name, position, heading and paint. A story supports eight named people and four named cars. The action list supports walking and driving routes, boarding or leaving a named car, a player entering a car, passenger pickups and drop-offs, ordered race gates and an arcade contract target. To ship another story template, add its module to `stories.json`. Native builds can evaluate a single-line program with the `story` console command or call `apply_story(definition)` through Warp's live Luau console.

## Mission pitches

These are design notes. None of the three cases is playable yet. The titles,
routes and co-op beats are suggestions for [Frank and his partner](CHARACTERS.md).

Each case starts with a slip of paper on the station cork board. Bring that
same slip back when the officers file their report, with the original
complaint still legible after everything they’ve done.

### 1. Up in Smoke

*“Smell of weed coming over the fence.”* — Foot chase and climbing

A young couple are smoking weed in their back garden. Frank goes in to
arrest them. The boyfriend picks up his bong. Give the player a clear
view of it just before Frank yells **“HE’S GOT A GUN!”** and shoots him
dead. His girlfriend runs, sobbing. Frank goes after her.

She knows the shortcuts through the gardens. She pulls a wheelie bin
across a gate, tips a patio table into the gap between two houses and
knocks over a row of bikes as she runs out into the street. Every time
she looks back, you have a second to spot what she’s about to grab.

Vault the obstacle or commit to a different route. The bin blocking the
gate can give you a step up onto the shed roof. From there you can jump
for the next wall, catch the edge and pull yourself up while she cuts
across the street below.

**Co-op.** One officer stays close enough to see which way she turns.
The other runs along the parallel street, looking for the right garden
exit. On your own, the rooftops give you the same chance to get ahead.

### 2. Hands Free

*“Driver using a mobile phone at a red light.”* — City pursuit race

Frank sees a driver glance at a phone. The light turns green. Frank
pulls alongside to get the driver’s attention, boxes them in against
a bus and hits the siren. The driver panics and takes the only gap
left, straight into a busy pedestrian shopping street.

Race to get ahead of the car and force a stop. The driver threads
through a street market, crosses a packed tram stop and cuts onto the
waterfront promenade. A gap through the crowd might already have
closed by the time the cruiser reaches it. The road around the block
is longer, but you can take it at speed and beat the driver to the
next crossing.

**Co-op.** One officer keeps sight of the car while the other takes
a second vehicle around the block. The two can trade places whenever
the driver doubles back. A solo player can risk losing sight of the car
to take a shortcut. At the end, the phone ticket still needs a signature.

### 3. Night Shift

*“Complaints about fentanyl use outside the bus depot.”* — Zombie shoot ’em up

People stand doubled over on the pavement, barely moving. Frank walks
between them, trying to get a response. A bus pulls in and its doors
hiss open. Everyone straightens up at exactly the same instant.
Then they charge.

That’s the turn into supernatural horror. The first wave of zombies
comes down the pavement. The second pours out of the bus behind you.
Fight through the depot to the exit, using the gaps between parked buses
to funnel the horde. Every hiss of opening doors gives you a moment
to turn, reload or get out of the aisle.

**Co-op.** One officer clears the route forward while the other watches
the bus doors. When a new wave cuts off the route, the rear guard
suddenly has the lead. In solo play the sound of the doors is your
warning to check behind you.

## How the city works

- **Old Town.** Walk south from Exchange Clock. Pass the market fountain and the stone gate, then take the left fork to the bell tower. You can walk through its arches in either direction. The four former blocks share a level pavement from the clock to the waterfront. Follow the winding lanes on the map past the grocers, cafés and harbour inns. The eight inns and twenty smaller houses and shops each have a walkable ground floor. Upper windows and roof terraces are exterior details.
- **Streets and entrances.** The [district plan](old_town_plan.module.luau) supplies plots, pedestrian circuits, paving and map strokes. Ambient traffic and getaway routes use the surrounding roads. The seed varies the building angles, dimensions, plaster and roof heights. Every property keeps a stable address. The twenty lane rooms follow the tower IDs. A property crossing a former street registers its contacts and door approach in both grid cells. Ground floors and upper walls share a single solid box while vacant. Within 2.6 m of a shutter, the box shrinks to the upper storeys and the occupied room supplies its own walls. Furnishings disappear after the last visitor leaves the room and moves more than 4 m from the door. All interiors share the four-room pool. Each inn and its row share one damage state. The market, gate and bell tower stand independently.

- **Architecture.** In Lido Gardens, look for a short green canopy and two wings around an open court. Walk past the dining table and the sofa to the bathroom. One wing has three steps up to the kitchen. The other has a sleeping loft over a study. The wings swap sides with the lot seed. The Civic Center has meeting rooms and open offices, including a wedge-shaped tower. The Old Meridian hotel facing the park has rounded corners and a rooftop setback. In East Docks the stacks mark a factory with presses and conveyors. Other sheds hold storage racks.
- **Generating a lot.** `architecture.module.luau` selects a use from the district, frontage and seed. The game builds shells and roof contacts in `init` using [Warp's building kit](../../engine/docs/building.md). Empty courts remain open to pedestrians, traffic and flight queries. The street entrance loads both wings together. Multiple visitors share that room. Flying past a building requests no furnishings. A common library of shapes, materials and furniture meshes stays warm to avoid graphics rebuilds. Furniture placement, partitions, resident activities, contact shadows and lighting belong to the visit. The lift serves the upper floors in Meridian Tower. Other towers have enterable ground floors and exterior upper storeys.

The seed controls lot dimensions, building heights, facade palettes, rooflines and dock stacks. A small grid indexes solid footprints for landing and exit queries. Shared shaders paint lanes, crossings, shopfronts and apartment windows. All views share the city, traffic simulation and daylight clock. The city seed sets the cover and wind for a layer of maritime cumulus 1.4 to 2.4 km above the harbour. Watch the shadows move across the parks or take a helicopter up for a clear view of the cloud banks. [Warp atmosphere](../../engine/docs/atmosphere.md)

- **Interiors.** Each of the 52 street-facing ground floors shows a GPU-rendered view through its doors and windows. The storefront glass has a light smoke tint. In daylight it reflects the sky, paving and a coarse view of the surrounding blocks. Reflections strengthen at grazing angles. The open entrance shows the room directly, and lit interiors remain visible through glass after dusk. Look sideways to see past the reception desk or warehouse racks. The preview follows the building footprint and its seeded furniture orientation and finishes. Walking within 4.5 m loads the furnished room, its occupants, collision and lighting. The real room gradually takes over by 1.25 m, behind two-sided glass at the windows. Backing away reverses the transition. The detailed room unloads once the last visitor is more than 7 m from an opening. Each split-screen player sees the transition from their own position. [Room lighting](../../engine/docs/interior-light.md#streamed-ground-floors-in-luau)
- **Vehicles.** The city places a mix of sedans, fastbacks and estates along its curbs and on its 12 traffic routes. Slow vehicles separate walkers from the chassis. On a faster impact the pedestrian keeps their walking velocity. The moving bumper and bonnet then catch individual limbs, allowing someone to tip over the front of a sedan. Warp Humans briefly draws the arms and knees inward during a fall. People can get back up once the road clears. Sideways and this game use the same four-wheel Rapier solver at 120 Hz, including suspension, tyre slip, automatic gears and drivetrain substeps. The Toyama body and multi-spoke wheels derive from Sideways. Its city mesh keeps the seats and steering wheel and leaves space for actual occupants. The Comet and Harbor use two CC0 bodies from Innerscene the Asti Stradale and MV6 Sideways' CC BY rally cars, and the Porter Van is generated by a script. Each shares its geometry across paint and damage variants. The painted body panels preserve their surface normals as the mesh simplifies in the distance, so reflections run across the doors and wheel arches. [Vehicle physics](../../engine/docs/physics.md) · [Model credits](assets/cars/CREDITS.md)
- **Sidewalks.** All 36 city blocks have [raised sidewalks](sidewalk.module.luau) with a 12 cm stone kerb. Walk onto the pavement anywhere or follow the lower ramps at zebra crossings. The pavement stays level to the entrance. Walkers and tyres share the ramps at crossings, docks and heliports.
- **Street furniture.** Cast-iron grates sit in the gutters, and round access covers are set into the asphalt between lane markings. The road shader draws their rims, slots and tread at walking distance and filters them as the camera pulls away. Along the kerb, curved streetlamps light the pavement after dusk and slatted litter bins sit by busy frontages and transit stops. The 84 street segments share 120 poles. Each 56 m segment has two on the central streets and one on the outer streets. The game shades warm pools on the road and pavement below the bulbs. Phones use those pools alone. Other devices add up to two short-range lights per nearby outdoor player, shared between seats and clipped to the nearest building footprint. On Exchange Avenue the four awnings light their own forecourts. Before removing either shop, call `require("world").set_shop_lights(state.city, buildingId, false)` while its building record still exists. Passing `true` restores its surviving lights. The live game console also exposes `set_shop_lights(buildingId, enabled)`. Hydrants stand near the corners, bollards guard the downtown crossings, stop signs face side-street traffic on the outer rings, and pairs of parking meters, benches and newspaper boxes line the central kerbs. The three signal posts and the bus shelter on Exchange Avenue have hooded lights and a glass back wall. Every one of them is a Blender recipe modelled against reference photos ([scripts/source/street/blender](scripts/source/street/blender)): the hydrant, bench, Amsterdam-style bollards, double-head parking meters, slatted litter bins, green free-paper boxes, stop signs on punched U-channel posts, two-way signals with tunnel visors and the glass shelter. Their painted metal, weathered wood and printed graphics (the stop legend, mastheads, the stop name on the shelter) are baked into textures, and each switches between three detail levels by its size on screen.
- **Smashing through the street.** Every hydrant, bollard, meter, bench, news box, litter bin and stop sign, and about 750 loose props in all, flies when a car hits it. About one kerb lane in six on the outer streets has roadworks: a row of red and white water barriers behind cones, a striped sawhorse at each end. Shop fronts get café terraces (marble tables, bistro chairs), fruit crates stacked under the window, cardboard deliveries or green wheelie bins. A struck prop leaves with the bumper's speed and a kick up and to the side, tumbles, bounces off walls and the pavement and settles on a face. Light things (cones, boxes, chairs) barely slow the car; a bench, bollard or meter costs real speed and dents the bodywork, and a hydrant shears off with a thump, a dent and a 14 s water column. Crates burst into splinters and rolling fruit, boxes into cardboard, water barriers splash. Blasts throw every prop in reach. Each material has its own synth voice (`sounds/props.luau`) and the driver's pad rumbles with the weight of what was hit. A knocked prop returns to its spot after 70 s once no player is within 45 m. The hit test and tumbling are Warp's shared breakable props (Luau `props`, [physics::knockdown](../../engine/docs/physics.md#breakable-props-physicsknockdown-luau-props), also behind Sideways' bales and cones); the game side is [breakables.module.luau](breakables.module.luau); the new props are Blender recipes beside the others (`cone.py`, `barrier.py`, `jersey.py`, `box.py`, `crate.py`, `wheelie.py`, `cafe.py`). Check it headless with `warp script games/warp-theft-auto games/warp-theft-auto/scripts/breakables.json --out OUT`, which drives the starter car through the first roadworks.
- **West Cape.** The city and cape cover 0.60 km². The forest rises to 29 m between the two coastal roads. A shared grid of 220 height samples aligns the visible hills with walking, vehicle suspension, landing and mission checkpoints. Gravel, asphalt and grass have different tyre grip. Ground colours mark hay meadows, woodland, heath and rocky ledges. The [shared Warp Vegetation baker](../../engine/docs/vegetation-architecture.md#baking-species-for-a-fixed-forest) grows the same pine, spruce, silver birch and English oak as Sideways and Space Racer. Trunks and branches use the procedural bark from `terrain_fly`. Ferns and rosettes grow above moss and leaf litter in the standard woodland. The baker grows six forms per species at two triangle budgets. It estimates shade from neighbouring trees, turning each crown toward gaps in the canopy. Two arrangements of 15 trees share the same roots in the woods. The four trees along the trail have their own exposure. On full graphics each group sways with the meadow wind. Each visible leaf and needle turns around its own base, even in a moderate breeze. Short leaves flutter faster than long ones. Nearby players share trunk colliders at the original roots. Phones and tablets use the lighter cook for the woods, rally shoulder, hillsides and city streets. Rebuild both profiles with `python games/warp-theft-auto/scripts/bake_forest.py` from the workspace root. Add `--cards DIR` to keep the growth configurations, atlases and geometry. The browser selects a quality preset automatically, and `?quality=mobile` and `?quality=full` select either view for comparison. Use `WARP_PHONE=1` for the phone view in a native desktop test. The cape mesh, including both paved branches and the rally trail, fits in 76 KiB compressed.
- **Sound.** Every driven car has its own [gas engine](../../engine/docs/audio.md#gas-engines): flat four, straight six, five, cam-switch four, V6 and a plain four in the van. Distant traffic runs a cheaper model. Engine and tyre sounds follow RPM, load, shifts, grip and wheel slip. Cars and rotors move through the shared mix. The lounge plays one dialogue track across the local seats. The packaged voices and Gnocchi's chirrup also drive the mouth animation. The [sound credits](assets/audio/CREDITS.md) cover the voice sources and offline dialogue bake. [Engine audio](../../engine/docs/audio.md)
- **Tower floors.** A tower owns the level-to-room mapping, its shared car, roof and optional private suite. The room seed includes the lot coordinates and floor number. Studios, boardrooms, archives and lounges fit work, meeting and circulation areas to the footprint. A closed floor uses one solid shell. The car hides these shells only for its riders and preloads its destination during the last 0.55 seconds of the ride. Visitors on the same floor share the furniture and residents. The last departure releases the room. Evacuating residents keep their route and can ride the same car to the lobby. Rebuild the furniture and cat meshes with `python -B games/warp-theft-auto/scripts/bake_lounge.py`. Check the packaged voices and speech curves with `python -B games/warp-theft-auto/scripts/bake_movie_audio.py --check`.
- **Cast profiles.** Don and his two attendants use the regular Warp Human profiles `host`, `valet` and `steward` in [game.toml](game.toml). Set build, age, hair and garment fit on the profile. Under `tailoring`, choose `suit`, `shirt` and `tie` colours, `belly` from 0 to 1, a frame colour in `shades` and an optional `moustache`. The fitted glasses and facial hair follow the character's own head.
- **Climbable walls.** Every building can be climbed. Hotels, offices, warehouses, the wedge tower, the rounded deco hotel, the Old Town houses, inns and the bell tower wear real relief that a climber can hold: a string course over the ground floor on the side and back walls, a cornice, window sills and hoods that line up with the painted windows, steel sun fins on the office towers and the roof parapet. Jump at the string course, then press **Space / A** with the stick towards the wall to reach the next ledge above; shimmy sideways to a window column first where there is none. At the parapet, the same button pulls you onto the roof. Wherever a gap between ledges is beyond reach, a plain belt course fills it. In the Old Town the holds follow the painted bays: the floor band, window hoods and sills, balcony rails, and the eaves of pitched roofs or the parapet of a roof terrace; the bell tower has bands on its piers, ledges up the shaft and a parapet at the top. On the wedge and deco towers the fins and courses run along every slanted and curved wall. Roofs carry condensers, water tanks on legs, hatches, skylights, vent stacks and aerials; the condensers, tanks and hatches are solid, so you can stand and land on them. [facade.module.luau](facade.module.luau) draws each building's relief and roof clutter as one mesh and keeps the ledges as data, not entities: a lip from `a` to `b` along its top front edge, the outward wall normal `out`, its `depth` and `kind`. [parkour.module.luau](parkour.module.luau) reads them. A ruined building loses its ledges with its relief.
- **Climb onto anything solid.** Vault onto or over benches, bins, wheelie bins, newspaper boxes, café tables and chairs, rooftop condensers and parked cars. On a car you stand on its real bonnet, windscreen, roof or boot, not on a box around it ([car_deck.module.luau](car_deck.module.luau)). When someone drives off, you ride along. Your soles hold as long as the car's acceleration, braking or turning plus the wind stays under their grip: a gentle driver takes you to 60 km/h, a hard stop slides you over the bonnet, and off a fast car you tumble onto the road. The harder your footing works, the lower you crouch with your arms out.
- **Ruins.** The 51 ordinary buildings share damage stages across views. Roof and vehicle contacts change with each stage. The last stage leaves three solid wall sections and one decorative debris field. Rebuild the shared meshes and their distance variants with `python -B games/warp-theft-auto/scripts/bake_building_shell.py`.
- **Lighting.** The same panel dimensions and colours drive the visible diffusers and room light sources. Full lighting supports shadowed fixtures. Compact profiles use static fixture lighting. Soft ground contacts follow the local players and fitted residents in both paths.
- **People and trees.** The city clock advances 696 pedestrians and neighbours along sidewalks and around parks. Companions walk abreast and fewer commuters are out after dark. Desks, chairs, sofas and loading aisles determine where workers and guests spend their time. You can see them from the street as you approach a window. Office staffing follows the desk clusters and meeting spaces generated for that floor. All views share up to 40 fitted residents and four reserved player avatars. Further down the street, the same residents walk as instanced, low-detail Warp Humans. The 72 resident appearances combine seeded builds, skin and hair with nine outfit and groom combinations, 24 shirt and jacket colors, eight trouser colors and six shoe colors. A personâ€™s seed links height, frame, shoulder breadth, waist and hips across the mesh and animation rig. Broadleaf trees and low flowering shrub beds line the park paths. Seeded planting extends along Exchange Avenue and behind the residential blocks. The 52 street trees use three oak forms. Hillside oaks use three more from the same atlas without the stone planter. The 27 planting beds share flowering shrubs baked by `python games/warp-theft-auto/scripts/bake_plants.py`. Luau places and rotates them locally from the city seed. Lido Gardens and Market Green use Warpâ€™s GPU meadow grass. Each camera sees individual blades up close and mown stripes in the distance. The park paths and tree grates cut through the turf. [Game kit](../../engine/docs/kit.md)

## Reproduce the playtests

To check the architecture, walk all 52 street entrances and twenty lane doors, climb
the apartment steps, and test a fast flight over the blocks, run the tests
below. The visual tour also captures a fixed aerial view after warmup and
lets the camera adapt to indoor lighting.

```sh
cargo test --locked -p warp --test footprint --test building --test theft_auto_architecture --test theft_auto_old_town --test theft_auto_ruins --test hill_town
warp script games/warp-theft-auto games/warp-theft-auto/scripts/old-town-streets.json --seed 1948 --out build/old-town-streets
warp script games/warp-theft-auto games/warp-theft-auto/scripts/old-town.json --seed 1948 --out build/old-town
warp script games/warp-theft-auto games/warp-theft-auto/scripts/architecture.json --seed 1948 --out build/architecture
```

Run these checks from the workspace root. The mission test boards the lift, checks the three reserved profiles on floor 13 and completes the flight objectives. The ruins test tracks the shop, its pavement and the surviving neighbour through the four damage stages.

```sh
python -B engine/tools/recordings.py games/warp-theft-auto
cargo test --locked -p warp --test theft_auto_objectives --test theft_auto_panel --test theft_auto_ruins --test theft_auto_street --test theft_auto_audio --test theft_auto_patrol
python -B games/warp-theft-auto/scripts/bake_movie_audio.py --check
```

In the lounge, `room.module.luau` assigns each profile and pose to a seat. `population.module.luau` spawns the reserved Warp Humans before `seated.module.luau` applies the sitting pose, head turn and speech curve. The panel arm comes from the current player's fitted sleeve and hand. The two shops use pavement materials 42–54 and lights 55–57. The Ravioli sign uses 58. Streaming a room out leaves its street fixtures intact.

The harbor scenario exercises boarding, braking, flying, acceleration audio and the switch to night. It stages the walker at the heliport between the ground and air checks. The relay scenario stages two players near successive stops, then uses normal controls to complete and credit the job. The four-seat scenario benchmarks a warmed, fixed scene with two walkers, a driver and a pilot. The interior tour walks through the three building types and photographs a warehouse at night. Each scenario runs headlessly.

```sh
cargo test --locked -p warp --test theft_auto --test theft_auto_interiors --test theft_auto_population --test theft_auto_panel --test theft_auto_objectives --test theft_auto_patrol --test theft_auto_ruins --test theft_auto_combat
warp script games/warp-theft-auto games/warp-theft-auto/scripts/harbor-run.json --out build/theft-harbor
warp script games/warp-theft-auto games/warp-theft-auto/scripts/crew-relay.json --players 2 --out build/theft-relay
warp script games/warp-theft-auto games/warp-theft-auto/scripts/four-seats.json --players 4 --out build/theft-four
warp script games/warp-theft-auto games/warp-theft-auto/scripts/interior-tour.json --out build/theft-interiors
warp script games/warp-theft-auto games/warp-theft-auto/scripts/four-interiors.json --players 4 --seed 1948 --out build/theft-four-rooms
warp script games/warp-theft-auto games/warp-theft-auto/scripts/window-views.json --players 2 --seed 1948 --out build/theft-windows
warp script games/warp-theft-auto games/warp-theft-auto/scripts/vegetation.json --players 1 --seed 1948 --out build/theft-vegetation
warp script games/warp-theft-auto games/warp-theft-auto/scripts/park-grass.json --players 4 --seed 1948 --out build/theft-grass
```
