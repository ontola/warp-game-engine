# Hollowhearth

![Four Keepers defending the Hearth from a wave of ember moths](../../engine/docs/images/hollowhearth-night-shift.jpg)

A couch co-op survival sandbox for one to four people. Explore in daylight,
bring supplies home and protect the common fire until dawn. Everyone nearby
shares a camera. Walk apart to explore independently or split into teams,
then meet up to bring the views back together. The world is 2048 m wide and
512 m deep. Water, sand and magma flow through its 12.5 cm cells.

Eight hand-painted sites
lie along the surface trails and in caverns beneath them. Play takes place in the
XY plane of a paper diorama. Tearing through an ochre bank exposes its pale
cardboard core. The blue-green cave behind it is made of overlapping cutouts.
Each Keeper is a side-facing cutout with a warm kraft-paper face, painted
robe and a fluttering scarf. Their crooked hat can be swapped for any
of twelve [costume pieces](#personal-gear). The sleeve pivots on its brass pin and the
staff follows the mitten. Footsteps track the boots and change pitch on
timber and stone. On landing the legs bend and two paper puffs kick out.
A longer fall gives a deeper thump. An invisible Warp Human supplies the
joints for a fall.

A Luau game on the `warp` runtime. The design is the doc "Hollowhearth:
ontwerp" (project files); this README says what is built.

```sh
warp run games/hollowhearth --players 2
warp script games/hollowhearth games/hollowhearth/scripts/paper-cavern.json --out build/paper-cavern
warp script games/hollowhearth games/hollowhearth/scripts/smoke.json --out /tmp/hh --players 2
```

## Luau mods

[Brass Trail](../../examples/hollowhearth-mods/brass-trail/main.luau) adds
Fenn the fox, three jobs, a craftable charm, Frostpetal Vale and a second
bell for the Button-Eyed Owl in Applefall. Run it from the repository root
with a build of Warp that supports `mod_content`.

```sh
WARP_MODS="$PWD/examples/hollowhearth-mods" warp run games/hollowhearth --players 2
```

Walk east to the fence by the Hearth and press **D-pad Up** beside Fenn.
From the map, hold **D-pad Right** and tap **LB** for the mod pages.
Read the [authoring guide](MODS.md) to add your own content and learn
which changes apply during play.

## A first day together

![One Keeper returns with materials and a second builds the east wing](../../engine/docs/images/hollowhearth-room.jpg)

- **Go out.** Start with two controllers or a keyboard and a controller.
  Everyone has a personal pack and a numbered marker in their coat colour.
  The fire, material store, discoveries and defeated guardians belong to the
  whole party. The store starts with eight wood each round.
- **Gather.** From the starting bow, press LB twice to reach the pick.
  Walk east to the first tree, aim at the bottom of its trunk and hold RT.
  Dig into the exposed stone beside it. The field guide opens in a separate
  view so companions can keep playing. Take timber from the dock and
  rail sleepers, glowcaps from Mooncap Wood or verdigris from the copper
  ledges at Cinderworks. You can mine a site without starting its fight.
- **Return.** Press D-pad Up within 9.5 m of the fire to unload resources.
  If you see Bram's name, walk a few steps towards the fire first.
  Tools, wands, ammunition and consumables stay in your pack. Building and
  making within 13 m automatically spend shared supplies first. Outside
  that radius you use your own pack. Placing individual blocks always
  draws from your pack.
- **Expand.** Face a side of the house, press X, choose with LB/RB, then
  press LT. A Room costs 12 wood and 8 stone. Rest inside it while the fire
  burns to recover 5 health per second once invulnerability wears off.
  A Workshop costs 16 wood and 10 stone and provides a bench for advanced
  recipes. A Ward post costs 6 wood and slows moths within 5 m. You can keep
  12 posts. Dig up a post to free its slot.

## Neighbours and errands

![Lumi gives the Keeper a Moth Lantern in Mooncap Wood](../../engine/docs/images/hollowhearth-lumi.jpg)

Look for **!** over a neighbour. Press **D-pad Up** beside them to talk,
**A** to accept or hand in a job and **B** to leave. A **?** means you
can hand something in. An envelope marks the recipient of Pip's letter.
Delivering a letter takes priority over the recipient's own job. Press
**A** again to hear what else they need.

The other Keepers can keep playing while you talk. Any of them can finish
a job you started. Hold **D-pad Right** and tap **LB** or **RB** to switch
between the map and the journal. The journal tracks your next destination,
the group's progress and the effect of the next upgrade.

Each neighbour gives everyone an item on the first job and improves it on
the second. The party wears it automatically, including anyone who joins
later. Once it reaches rank II, everyone contributes towards rank III.
Starting a new round resets the jobs and items.

| Neighbour | Rank I | Rank II | Earn rank III together |
| --- | --- | --- | --- |
| **Bram** by the Hearth door | Give him 3 stone from the store or your pack for the **Digger Mitt**. | Add a Room or Workshop at home. An existing one counts. | Finish 12 cuts with the pick for 45% faster digging and wider cuts in stone. |
| **Pip** in Applefall, east of home | Deliver a recipe to Bram for the **Post Boots**. | Return to Pip and deliver a dance invitation to Lumi. | Run 140 m on the ground for 30% more speed and higher jumps. |
| **Lumi** in Mooncap Wood, west of home | Bounce on the mushroom caps to touch all three fireflies. Return to Lumi for the **Moth Lantern**. | Take the lamp down to Clockwork Vault and report back. | Spend 180 mana casting spells for a wider pool of light and 6 extra mana per second. |

![The party journal tracks all three jobs and the next upgrades](../../engine/docs/images/hollowhearth-journal.jpg)

## The night watch

The supper bell rings at 17:30. Follow the direction and distance home or
hold D-pad Left for two seconds to return from the field. Releasing early or
casting cancels the trip. Each person travels independently. At 19:30 moths
start approaching the house from alternating sides. Other monsters roam
independently. The hanging card shows the fire, the wave and its direction.
Catch the moths before they steal embers. A hit interrupts the warning
flash. A wall delays the flight and a ward slows the approach.

Press D-pad Down near home to spend 2 wood on 25 fire health. D-pad Up
beside a downed teammate gets them back up with 50 health. This takes
priority over a deposit or bell. A lone fallen Keeper wakes back at the
Hearth after five seconds.

At 05:30 the raiders leave. A fire that never went out earns 4 Ironbloom
for the shared store. If the fire goes out, the party keeps its buildings
and supplies and can rekindle it during the night. Dawn restores the fire
to at least half strength. A new round creates a fresh world.

## Paper cavern demonstration

![A Keeper opens the sandstone dam and water spills through the exposed paper layers](../../engine/docs/images/hollowhearth-paper-cavern.jpg)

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

Five paper hearts and a blue ribbon show health and mana. On a shared
screen each player has a strip along the bottom. In a private view these
appear at the upper left.
The raised ticket in the inventory is the item in hand. A hanging sign shows
the local guardian’s name, remaining health and phase.

Look for the brass bell on the left side of each clearing or cavern.
Approach it to collect that site's wand. It goes straight to your hand
unless you're using a blade with a Lion hat or a bow with a Swift cap.
Use **LB / RB** to switch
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
| Left stick | run, climb ladders, drop through a platform with down, swing, reel or steer in flight |
| A | jump, push off a hook or press again and hold in midair to fly |
| Right stick | aim the cursor (snaps to tiles within reach). Let go and the smart cursor picks for you: the block in front (or under you, holding down; over you, holding up) to dig, the gap in front of or under you to fill |
| RT (hold) | dig with the pick, strike with the blade, or cast with a wand (aimed with the right stick, also mid-jump; without the stick it casts where you face) |
| LT | place a block, use a poultice or hold with a tool to cast the Spool hook |
| LB / RB | previous / next item in the hotbar, or switch between Make and [Gear](#personal-gear) in the book |
| D-pad Right (hold) | open the field guide, tap LB or RB for the map, journal and any mod pages |
| D-pad Up | help up a fallen teammate, talk to a neighbour (A to confirm, B to leave), unload at the Hearth or ring a site bell |
| D-pad Down | repair the fire at home |
| D-pad Left (hold) | return home from dusk until dawn |
| X | build mode: LB / RB choose a module, LT places it where the green frame is |
| Y | open the [Make book](#making-and-travelling) or wake the Rootmother at a Beacon with a Root idol |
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
  hardness). Every 64 ordinary cells of a kind make one item. Stone
  yields to a wider cut. A trunk cut fells the connected stem and bundles
  the wood at triple yield. Recycled masonry and joinery return a quarter
  of their cell count as scraps. Placing pours a round blob into the air.
- `lib/handwork.module.luau` times each swing from the tile hardness and
  pick tier. Each contact bends the puppet forward, taps the controller
  and opens a paper crack. Only that puppet holds the contact pose.
  Soil, timber, rock and ore have distinct strikes and breaks. A gold glint
  flies to the coat and two notes play when the cut yields a whole item.
  The inventory updates on the break. Each seat has its own cutouts in
  `lib/strike-cards.module.luau`. Successful placement, room construction
  and crafting each have their own motion and sound.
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
wakes), Room, Workshop (workbench), Ladder shaft, Bridge, Beacon and Ward
post. The smart cursor snaps rooms to an open side door, with the right
stick for manual placement. Doors let people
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

## Making and travelling

![Two Keepers comparing a Spool hook and Kite wings in their Make books](../../engine/docs/images/hollowhearth-make-book.jpg)

Open **Y** to browse the 17 recipes in `content/recipes.module.luau`. Use the
left stick or D-pad to move the taped selection. The large cutout shows the
result, with each ingredient and its available and required amounts below.
A green dot marks recipes you can make now. A tick marks gear you already
have. Each player gets a private book. The game keeps running while you
browse, so watch the hearts along the top.

**A** makes the selected recipe. Near home you spend Hearth supplies first,
then anything in your pack. Everyone can use those supplies. Each Keeper
equips their own gear automatically. **B** or **Y** closes the book.

The book and the hotbar share the same 45 cutouts. Select a material, a
torch, a poultice or the idol to see its paper layers in the Keeper’s hand.

![A Keeper flies over the painted mushrooms in Mooncap Wood](../../engine/docs/images/hollowhearth-kite.jpg)

- **Spool hook** costs 5 wood and 2 stone anywhere. With a tool selected,
  aim the right stick and hold **LT** to cast up to 12 m. Leave the stick
  centred to search overhead. Swing left and right with the left stick,
  reel in with up or let out line with down. Release **LT** to coast or
  press **A** to jump off. Digging away the anchor drops the line.
- **Kite wings** require a Spool hook, a nearby Workshop, 8 wood and
  4 Ironbloom. One night defending the fire earns enough Ironbloom for
  one pair. In the air, press **A** again and hold it. Steer with the
  left stick and pull down to descend. The four divisions under the hearts
  show how much flight is left. A full winding gives just over two seconds
  of lift. Rest on the ground for a little over a second to recharge.

## Personal gear

![Four different hats in the paper cavern](../../engine/docs/images/hollowhearth-four-hats.jpg)

Press **Y**, then **LB** or **RB** for Gear. Choose with the D-pad or left
stick and press **A** to make and wear the highlighted piece. Press **A**
again to take it off. A Keeper can wear one hat and one pin. Switching
between pieces you own is free. The first hat per seat is free and the
other starter hats cost two wood each. Supplies come from the same
stock as Make. Each seat keeps its patterns until the next round.

![Two players inspecting their own gear](../../engine/docs/images/hollowhearth-gear.jpg)

Each column is a style. Make the previous hat in that column and discover
its site to unlock rank II for three wood and three stone. Defeating the
site's guardian opens rank III for four Ironbloom. Discoveries and guardian
victories count for the whole party. The hats themselves are personal.

| Style and site | First hat | Second hat | Third hat |
| --- | --- | --- | --- |
| Lion · Redrail Canyon | **Lion Cub** roars for 16 on the third blade swing. Keep swings within 1.3 seconds. | **Red Mane** can prime a roar with a roll. The roar deals 26 and heals you for 5 on contact. | **Sun King** widens the roar, deals 42 and heals you and nearby friends for 8 on contact. |
| Swift · Squall Coast | **Kite Cap** slows your fall as you draw the bow. Release at full draw for lightning. | **Gale Plume** forks the lightning into two ribbons. | **Sky Dancer** sends three ribbons, keeps the arrow and lifts you in the air. |
| Prism · Mooncap Wood | **Star Glass** weaves a returning star for each 24 mana spent. | **Moon Prism** adds a spore that blooms on impact and restores 6 mana to you. | **Aurora** casts two stars and a spore, restoring 10 mana to you and nearby friends. |
| Hive · Applefall | **Bee Bonnet** brings a friend that dives for 10 damage while you work. | **Honeycomb** dives for 18 and heals the weakest nearby Keeper for 3 per hit. | **Queen Bee** dives for 28, keeps the heal and splashes for 36 on every third hit. |

Lion and Swift select the matching tool. Prism keeps a magic wand in hand
or selects Spark. Hive leaves your hands free. Two lit rivets on Lion or
Queen Bee mean the next swing or hit triggers the burst. Swift and Prism
have ribbons for draw and mana spent.

Pins fit any hat. **Spring Step** adds a midair jump before Kite wings.
**Tumbleweed** gives the roll a damaging gust and a half-second cooldown.
Explore the four caverns for the others.

| Cavern | Pin | Effect |
| --- | --- | --- |
| Root Cellar | Heartleaf | Stand still for a second to heal everyone within six tiles for 4 HP. Repeats while you stay put. |
| Whale Grotto | Pearl Guard | Block one hit every eight seconds. Run 15% slower. |
| Cinderworks | Firefall | Hard landings send a shockwave for up to 60 damage. |
| Clockwork Vault | Quick Tick | Gain 5 mana per tile run. Passive recovery is halved. |

## Tests

The gear replays exercise independent purchases and swapping, all four
styles on a shared screen, a guardian-gated upgrade and pin effects.

```sh
warp script games/hollowhearth games/hollowhearth/scripts/outfits.json --players 2 --seed 7 --out build/outfits
warp script games/hollowhearth games/hollowhearth/scripts/four-hats.json --players 4 --seed 7 --out build/four-hats
warp script games/hollowhearth games/hollowhearth/scripts/queen-bee.json --players 1 --seed 7 --out build/queen-bee
warp script games/hollowhearth games/hollowhearth/scripts/pins.json --players 1 --seed 7 --out build/pins
```

In the Bram replay one Keeper gathers supplies and builds a Room while
the other handles both conversations and earns the final mitt upgrade.
The deliveries replay skips the walks between sites with `visit` and `tp`.
It plays both postal routes, collects the three lights in one chain of
jumps, takes the lamp underground and trains both items to rank III.

```sh
warp script games/hollowhearth games/hollowhearth/scripts/bram.json --players 2 --seed 7 --out build/bram
warp script games/hollowhearth games/hollowhearth/scripts/deliveries.json --players 1 --seed 7 --out build/deliveries
```

The Make book replay navigates two separate books, spends shared supplies
and checks that a second player cannot use the first player’s upgrade.
The travel replay grants ingredients, builds the Workshop, crafts both
upgrades and moves to a ledge in Mooncap Wood. It verifies the catch,
reeling, release, powered flight, landing and recharge.

```sh
warp script games/hollowhearth games/hollowhearth/scripts/make-book.json --players 2 --seed 7 --out build/make-book
warp script games/hollowhearth games/hollowhearth/scripts/travel.json --players 1 --seed 7 --out build/travel
```

The mining replay checks the wind-up, contact and reward sounds, cuts
through a trunk and stone, jumps the gap and digs turf. It writes five
stills and a stereo `mining.wav`. Each Keeper’s `taps` counts pick contacts
including the final stroke, while `mined` counts completed cuts.

```sh
warp script games/hollowhearth games/hollowhearth/scripts/mining.json --players 1 --seed 7 --out build/mining
```

Run the couch replays with seed 7. The two-player homecoming uses controller
inputs to harvest a tree, quarry stone, unload, build from the other seat
and open and close a private menu. The night watch places a ward and meets
the first wave. The four-player night shift splits the party into three
defenders and a scout, then rejoins them through a recall. The dawn replay
covers an entire short night, a repair, departure of the raiders and the
shared reward.

```sh
warp script games/hollowhearth games/hollowhearth/scripts/homecoming.json --players 2 --seed 7 --out build/homecoming
warp script games/hollowhearth games/hollowhearth/scripts/hearth-watch.json --players 2 --seed 7 --out build/hearth-watch
warp script games/hollowhearth games/hollowhearth/scripts/night-shift.json --players 4 --seed 7 --out build/night-shift
warp script games/hollowhearth games/hollowhearth/scripts/dawn.json --players 1 --seed 7 --out build/dawn
```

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
  (Duskwing, Cave lurker), the other two Wardens, keyboard and mouse.
- A New round rebuilds the 104 chunk meshes, so the renderer is rebuilt
  once then (a stall of about a second).
- Underground the people are still lit by the sun (readable, not dark).
