# Hollowhearth

![A Keeper opens the sandstone dam and water spills through the exposed paper layers](../../engine/docs/images/hollowhearth-paper-cavern.jpg)

A couch co-op sandbox survival game for one to four people, each in their
own split-screen view. A procedural world 2048 m wide and 512 m deep,
made of cells of 12.5 cm that sand, water and magma move through: dig,
gather, build a base out of whole modules round your Hearth, live through
the night and wake the Rootmother under the hills. Eight hand-painted sites
lie along the surface trails and in caverns beneath them. Play takes place in the
XY plane of a paper diorama. Tearing through an ochre bank exposes its pale
cardboard core. The blue-green cave behind it is made of overlapping cutouts.
Each Keeper is a side-facing cardboard wizard with a crooked hat, painted
robe and a fluttering scarf. The sleeve pivots on its brass pin and the
staff follows the mitten. Boot motion tracks the distance walked. An
invisible Warp Human supplies the joints for a fall.

A Luau game on the `warp` runtime. The design is the doc "Hollowhearth:
ontwerp" (project files); this README says what is built.

```sh
warp run games/hollowhearth --players 2
warp script games/hollowhearth games/hollowhearth/scripts/paper-cavern.json --out build/paper-cavern
warp script games/hollowhearth games/hollowhearth/scripts/smoke.json --out /tmp/hh --players 2
```

Open **F2 → Hollowhearth → Enter paper cavern**, close the inspector,
aim at the dam on the right and hold RT. The reservoir drains through the
hole. Choose **Paper cavern with Tide wand** to cast water beside the dam.
The Fire and Bomb wands have their own entries. Each entry restores the dam,
refills the reservoir and equips every Keeper.

Press **Tab** or **Back/Select** during the spill to switch between painted
cardboard and [crinkled plastic](../../engine/docs/images/hollowhearth-cellophane.jpg).
The switch applies to every view and keeps
the current flowing. The same control is in the F2 inspector. From the
console use `lua command("water plastic")` or `lua command("water paper")`.

## Exploring from the Hearth

![The Keeper casts Storm Ribbon as Captain Breakwater closes in](../../engine/docs/images/hollowhearth-squall.jpg)

Walk east or west from the Hearth to find four surface clearings. Each has a
ladder to a different cavern 40 m below. All eight sites belong to the same
diggable world, and their locations vary with the seed. Hold **D-pad Right** (keyboard **→**)
for the field guide. It sketches the routes and records the sites your party
has found and cleared.

The upper left shows health in five paper hearts and mana on a blue ribbon.
The raised ticket in the inventory is the item in hand. A hanging sign shows
the local guardian’s name, remaining health and phase.

Look for the brass bell on the left side of each clearing or cavern.
Approach it to collect and equip that site's wand. Use **LB / RB** to switch
between your tools and the wands you have collected. Press **D-pad Up** (keyboard **↑**) at
the bell when you want to call the guardian. One touring guardian can be
active at a time. Watch the floor marks, dodge the attack and cast during
the recovery. If everyone leaves the site or the whole party falls, you can
return and ring again. A win leaves a star on the bell. Each surviving Keeper
at the site receives **8 Ironbloom** and a full mana bar.

<details>
<summary>Field notes for all eight sites, their terrain and wands</summary>

| Site | What to watch underfoot | Wand |
| --- | --- | --- |
| 1 · Applefall | The footbridge sheds a board half a second after you step on it. Keep moving. | **Orchard Waltz** skips folded apples in low arcs. |
| 2 · Squall Coast | Watch the flying scraps. The next gust pushes airborne Keepers east. | **Storm Ribbon** sends a fast bolt of folded lightning along your aim. |
| 3 · Redrail Canyon | Land on the raised rail to gain speed to the east. | **Ticket Punch** stamps a line at intervals and can hit several targets. |
| 4 · Mooncap Wood | The mushroom caps bounce you toward the upper ledges. | **Mooncap Bloom** plants a spore that bursts a second time after impact. |
| 5 · Root Cellar | Dig up a carrot near its green top to recover 24 health. | **Carrot Chorus** sends a row of roots erupting along your aim. |
| 6 · Whale Grotto | The pool spits up scraps before its spout lifts you. | **Whalesong Bubble** drifts in a wave and bursts over a wider area. |
| 7 · Cinderworks | Sparks warn which of the two forge vents will flare next. | **Dragon Sigh** unfolds three tongues of paper flame in a fan. |
| 8 · Clockwork Vault | The brass steps appear and vanish in alternating time. | **Clockwork Star** can hit on its way out and again as it returns to you. |

</details>

## Controls (controller first)

| | |
| --- | --- |
| Left stick | run; up and down on ladders; down drops through a platform |
| A | jump (hold for higher) |
| Right stick | aim the cursor (snaps to tiles within reach). Let go and the smart cursor picks for you: the block in front (or under you, holding down; over you, holding up) to dig, the gap in front of or under you to fill |
| RT (hold) | dig with the pick, strike with the blade, or cast with a wand (aimed with the right stick, also mid-jump; without the stick it casts where you face) |
| LT | place the block in hand (wood becomes planks), use a poultice |
| LB / RB | previous / next item in the hotbar |
| D-pad Right (hold) | open the field guide |
| D-pad Up (at a site bell) | call its guardian |
| X | build mode: LB / RB choose a module, LT places it where the green frame is |
| Y | make menu (stick or d-pad, A makes, B closes); at a Beacon with a Root idol: wake the Rootmother |
| B | roll (briefly untouchable) |
| Back / Select | switch water between cardboard and plastic |
| Start | menu: Resume, New round, options (day length, monsters, start in the morning or evening) and the controls |

Keyboard play is not declared yet: digging uses the triggers (the mouse
buttons on a whole keyboard).

## The world

- `lib/world.module.luau`: the generator says what each 1 m tile is; the
  engine's `cells` (engine/docs/warp-cli.md "Cells") fills that into 8 x 8
  cells a tile with roughened edges, a chunk of 8 x 8 tiles at a time as
  people come near, and simulates it: sand falls and piles, water and
  magma run, magma and water make basalt and steam, fire burns wood into
  smoke. Tile queries (`get`, `set`) read and write the cells inside a
  tile. Biomes
  (`content/biomes`) are stretches of Mosswold (start, in the middle),
  Amberdunes, Frostfell and Glowmire; under them Rootdeep, Stonehollow and
  Emberdeep (magma, basalt). Winding tunnels and caverns from noise, ores by
  depth: verdigris, ironbloom, sunsteel, embersilver, crystals and amber.
  Trees per biome: oaks, pines, giant glowcaps you can stand on.
- `lib/mesher.module.luau`: a pool of 104 chunk meshes made in `init`
  (`world.mesh` with `reshape`, 1000 quads each) that `cells.mesh` rewrites
  when a chunk changes or comes into view, at most six a tick in play. A
  chunk of only air takes no mesh. Nothing rebuilds the renderer during
  play.
- `lib/body.module.luau`: people and monsters collide with cells
  (`cells.walk`), climb up to half a metre while walking, swim in water and
  get hurt in magma and fire.
- Digging takes a round bite of cells (pick tier against each cell's
  hardness); every 64 cells of a kind make one item. Placing pours a round
  blob into the air.
- `surface.wgsl`: tiles are not lit by the sun; they glow with the light
  they should have (daylight from how open to the sky they are, torches,
  crystals, magma), measured against the exposure that `main.luau` sets
  from the clock. The clock is a pure function of game time, so the shader
  computes the same hour (the day length and start ride on the surface
  kind). A cave is dark by day; a torch lights it at night. People and
  monsters are lit by the sun, the sky and the 32 nearest lamps.
- The surface shader anchors pulp, fibres and torn seams to the sheet. Cut
  banks expose pale plies, wood shows corrugated board, and ore appears as
  coloured inserts. The sky and its clouds are separate sheets of dyed paper.
  At 12 poses per second, `cells.sheets` moves overlapping strips of water
  with the local current. Each carries its own paint, folds and highlights
  through the breach. In plastic mode, the folds bend the view ray into
  the procedural cave wall. This approximates transparency for that
  backdrop only. Objects behind the water do not appear in the refraction.
  Flames overlap in orange and yellow, and smoke rises in layers of grey
  tissue. Digging, collision, fire and fluid flow all use the same
  underlying cells.
- Folded props and puppets carry the grain in their own coordinates as they
  turn. `lighting.wgsl` marks the overlapping planes and `finish.wgsl`
  adds a torn lip and a short contact shadow at the edge of the card.

## Wands

![The Orchard Waltz wand in the jointed Keeper’s mitten](../../engine/docs/images/hollowhearth-keeper.jpg)

![A Keeper unrolls red, orange and saffron tissue from the tip of a fire wand](../../engine/docs/images/hollowhearth-paper-spell.jpg)

Every Keeper starts with a Spark wand and a Burrowing wand. Craft Bomb,
Fire and Tide wands at a workbench or explore for the eight site wands
listed in the field notes. Mana (the blue bar) refills on its own.

| Wand | What it does |
|---|---|
| Spark | fast bolts that chip what they hit |
| Burrowing | eats a short tunnel through anything your pick can dig |
| Bomb | bounces, blows a crater after 1.6 s or on a monster; rubble flies and lands again as gravel and soil |
| Fire | a stream of burning grains: grass, wood and oil catch, water puts it out as steam |
| Tide | a water jet: cools lava into basalt, fills pits |
| Bow | draw and loose arrows; harder drawn flies further and hurts more |
| Flintlock | slow, heavy shot that chips rock |

Besides the staffs there is a Bow (hold RT to draw, let go to loose; it
needs Arrows, and arrows stick where they land) and a Flintlock (one heavy
ball, a kick back). Every held thing is a small model in the Keeper's hand
(lib/weapons) that turns with the aim.

Behind the world stand three parallax layers (lib/backdrop): a forest
edge, hills and mountains per biome, hazed and misty toward the sky.

The Fire wand unfurls three twisting strips of tissue. Each strip has a dyed
front and reverse. Releasing the trigger lets the trailing ends catch up with
the tips. The underlying fire cells still fly, settle and ignite terrain.
The Tide wand throws overlapping pieces of painted board. A bomb throws
broad cuttings with clipped corners, which tumble to show the crease.
Loose fire and rubble in the cell grid keep a thin silhouette after impact.
Darts, scraps and the Rootmother's attack markers reuse geometry allocated
at startup.

## Base modules

`content/modules.module.luau`: Hearth (built at the start, where everyone
wakes), Room, Workshop (workbench), Ladder shaft, Bridge and Beacon. Each
is a blueprint; modules may share an outer wall or door. Doors let people
through and keep monsters out; nothing spawns on a plank back wall
(inside a module).

## Monsters

`content/monsters.module.luau`. By day Burrowmites spawn anywhere out of
view (22 to 40 tiles away); at night, underground and in the Glowmire the
Hollowed (jointed paper figures with blue-grey masks) come too, 13 to 21 tiles away. Never within
14 tiles of the Hearth. Before a leap, a mite shivers and unfolds its
warning tabs. A Hollowed winds up with a coloured paper claw. The
Rootmother marks the ground before her roots emerge and raises her folded
core before a slam. A hit interrupts a wind-up.

The Rootmother: make a Root idol at a Workshop, build a Beacon, press Y
next to it. Her health grows with the number of people.

## Making

`content/recipes.module.luau`: torches, poultices, picks and blades of
stone, verdigris and ironbloom (at a Workshop), the Root idol.

## Tests

The biome scenario visits all eight guardians, casts the local wand at each
site and captures the field guide after all eight discoveries. Each fight
has a normal view and a closer action shot. Use `lua command('hud off')`
for a clean frame and `lua command('hud on')` to restore the overlay.

The single-player `ladder-and-bell.json` replay walks from the Hearth to
the first bell, starts a fight, descends to the Root Cellar and climbs back
to retry. The longer `eight-guardians.json` replay uses debug travel between
encounters and regular controller inputs to verify both phases and rewards.
Use seed 7 for these recorded routes.

```sh
warp script games/hollowhearth games/hollowhearth/scripts/biomes.json --seed 7 --out build/hollowhearth-biomes
warp script games/hollowhearth games/hollowhearth/scripts/ladder-and-bell.json --seed 7 --out build/hollowhearth-ladder
warp script games/hollowhearth games/hollowhearth/scripts/eight-guardians.json --seed 7 --out build/hollowhearth-guardians
```

For a particular site, use `lua command('visit N')` to arrive at its bell or
`lua command('stage N')` to start its guardian encounter. Replace `N` with
the site number from the field notes. The bell sits 7.55 m west of the site
centre.

`scripts/paper-cavern.json` captures the sandstone bank before and after a
Keeper cuts through with a Burrowing wand. It checks that water reaches the
dry side, keeps flowing through a plastic-to-paper style change and leaves
room for the Keeper to walk through the opening. The script writes
`bank.png`, `cast.png`, `breach.png` and `cellophane.png` in the output
directory. It then resets the bank to show the Fire wand in `fire.png`, a timed bomb in
`blast.png` and the Tide wand in `tide.png`. After the Tide cast, the script
checks for liquid on the dry side. Two outdoor captures show the Hearth and
the Rootmother.

`scripts/smoke.json` (two players): the world loads behind its card, digs
down and ahead with the smart cursor, places a Room, starts a new world at
night (spawns), wakes the Rootmother. Run it with `KERN_ADAPTER=software`
on a machine without a GPU. Debug commands for scripts:
`lua command('give ID N')`, `tp X Y`, `cave DEPTH`, `torch DX`, `summon`,
`clear R DX DY` (hollow a chamber), `pour MATERIAL R DX DY` (a blob of water
33, sand 4, magma 12 ...). The script also pours water, sand and magma in a
cave.

## Open

- World saves (Warp `storage`), Smithy, Watchtower, more monsters
  (Duskwing, Cave lurker), the other two Wardens, sound for digging and
  building, keyboard and mouse.
- A New round rebuilds the 104 chunk meshes, so the renderer is rebuilt
  once then (a stall of about a second).
- Underground the people are still lit by the sun (readable, not dark).
