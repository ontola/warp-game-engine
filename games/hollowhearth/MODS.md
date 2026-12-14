# Writing Hollowhearth mods

Each mod is a folder of Luau scripts. The [Brass Trail example](../../examples/hollowhearth-mods/brass-trail/main.luau)
fits in one file. It registers a fox, three jobs, three charms, an icy
forest and a second guardian at Applefall. It uses the same controls,
art, materials and shared inventory as the base game.

![Fenn offers the first job and a Trail Compass](../../engine/docs/images/hollowhearth-brass-trail.jpg)

## Play the example

Use the repository root and a build of Warp with the
[`mod_content` hook](../../engine/docs/mods.md#passing-content-to-a-luau-game).
The folder named by `WARP_MODS` contains one subfolder per active mod.
The game itself stays outside that folder.

```sh
cargo build --locked -p warp --bin warp
WARP_MODS="$PWD/examples/hollowhearth-mods" target/debug/warp run games/hollowhearth --players 2
```

Look for Fenn at the fence just east of the Hearth. **Up** opens the
conversation. Use **A** to accept, hand in or turn the page and **B** to
leave. Hold **D-pad Right** and tap **LB** from the map to see mods.
**LB** and **RB** cycle through all the pages. The bulletin board shows
each visitor's current job, optional fights, recipes and directions to
extra regions. A region attached to a job gets its directions on that job.

![The mod page shows a job, a challenge and a recipe](../../engine/docs/images/hollowhearth-mods.jpg)

## Write a first mod

Save this as `build/my-mods/reed-bank/main.luau`. Use a lower-case folder
name made of letters, digits and hyphens. The game assigns each entry
a key made from the folder and local ID, such as `reed-bank:reed`.

```lua
local mod = require("lib/mod")
local reed = mod.items.register {
    id="reed", name="Reed Whistle", icon="moon", color="#3fbc95",
    stat="mana", ranks={2,4},
}
local moss = mod.npcs.register {
    id="moss", name="Moss", face="frog", site=0,
}
mod.quests.register {
    id="listen", npc=moss, title="Echo Test",
    offer="Can you make three echoes with your pick?",
    goal={kind="mine", count=3},
    thanks="Perfect! The reed sings again.", reward=reed,
}
mod.quests.register {
    id="tide", npc=moss, title="Sea Shanty",
    offer="Will you teach it the song of the tide?",
    goal={kind="visit", site=2},
    thanks="I can hear the sea from here!", reward=reed,
}
return mod.export()
```

```sh
WARP_MODS="$PWD/build/my-mods" target/debug/warp run games/hollowhearth
```

Moss waits west of the Hearth. Each call to `register` returns the entry's
local ID. You can also use literal IDs as in Brass Trail. Keep related
entries in the same file. Each file has its own registry and Warp loads
files in path order. `mod.export()` checks the definitions and returns the
module table. To include ordinary Warp hooks, use `mod.export({tick=myTick})`.
Registration happens at file load time. The game reads a private data copy.

## Reference

Every entry needs an `id` of up to 40 lower-case letters, digits or hyphens,
starting with a letter or digit. IDs must be unique within a category and
mod folder. Items, NPCs, biomes and bosses also need a display `name`.
Text is single-line UTF-8. Names fit 32 bytes, NPC names 16, quest titles
36 and speech lines 96. Unknown fields and unresolved references are errors.

### items.register

![Compass, feather, acorn, heart, bell and moon in ascending rank from top to bottom](../../engine/docs/images/hollowhearth-charms.png)

Charms equip automatically for everyone, including players who join later.
Each reward or successful craft advances one rank. The best charm for a
given stat applies alongside the original neighbours' equipment.

| Field | Values |
| --- | --- |
| `icon` | `compass`, `feather`, `acorn`, `heart`, `bell`, `moon` |
| `color` | Optional `"#rrggbb"` paint. The default is turquoise. |
| `stat` | `speed` or `dig` in percent, `mana` in mana/second, `jump` in extra metres/second at takeoff |
| `ranks` | One to three increasing numbers. Minimum 0.1. Maximum 40 for speed, 60 for dig, 12 for mana or 3 for jump. Each value is the total bonus at that rank. |
| `cost` | Optional recipe, e.g. `{wood=2,stone=1}`. One or two materials, 1–999 of each per rank. |
| `workbench` | Optional boolean. Set to `true` for Workshop-only crafting. |

Give each item a recipe, a quest reward or a boss drop so players can earn
it. Leave enough opportunities for every rank. Recipes appear after the
base recipes in the Make book. Press **Y**, then **Left** to wrap to the
last recipe. Materials are `wood`, `stone`, `dirt`, `sand`, `sandstone`,
`snow`, `ice`, `mud`, `glowcap`, `basalt`, `amber`, `verdigris`, `ironbloom`,
`sunsteel`, `embersilver` and `crystal`.

### npcs.register and quests.register

Choose a `face` of `fox`, `frog` or `rabbit`. These are animated cutouts
with matching portraits. Each puppet can appear once across all enabled
mods. Optional `site` defaults to 0 at the Hearth. Each numbered site
can host one visitor. Optional `greeting` is the line after all jobs.

Each job specifies `npc`, `title`, `offer`, `thanks`, `goal` and `reward`
in addition to its ID. Jobs at the same NPC run in registration order.
Anyone can accept or finish a shared job. Return to the same visitor to
collect the reward.

| Goal | How it counts |
| --- | --- |
| `{kind="bring", material="wood", count=2}` | Takes the materials on hand-in. At home the store is spent first. |
| `{kind="mine", count=3}` | Counts completed cuts by any Keeper after acceptance. Counts for both bring and mine must be integers from 1 to 999. |
| `{kind="visit", site=2}` | Enter a numbered site while the job is active. |
| `{kind="explore", biome="vale"}` | Reach the registered biome while the job is active. |
| `{kind="defeat", boss="owl"}` | Beat the registered challenger. An earlier win this round counts. |

Site numbers follow the [field guide](README.md#exploring-from-the-hearth).
1 is Applefall, 2 Squall Coast, 3 Redrail Canyon, 4 Mooncap Wood, 5 Root
Cellar, 6 Whale Grotto, 7 Cinderworks and 8 Clockwork Vault.

### biomes.register

A biome adds a strip of diggable surface terrain. Strips alternate east
and west and avoid the eight existing stages. Choose `top` and `under`
from `grass`, `dirt`, `stone`, `sand`, `sandstone`, `snow`, `ice`, `mud` or
`basalt`. Other fields are optional.

| Field | Range | Default |
| --- | --- | --- |
| `depth` | 2–16 layers | 6 |
| `tree` | `oak`, `pine`, `glowcap` or `none` | `none` |
| `trees` | Chance per eligible column, 0–0.35 | 0.18 with trees |
| `sky` | `"#rrggbb"` selects the closest painted backdrop palette | `"#9ccbe6"` |
| `offset` | −12 to 18 metres | 0 |
| `amp` | 0–20 metres | 6 |
| `freq` | 0.01–0.05 | 0.024 |
| `rough` | 0–5 | 1.5 |
| `night` | Allow night spawns during the day | `false` |

### bosses.register

Choose a `site` from 1 to 8. The turquoise bell on the right summons
a challenger. The ordinary bell, its guardian and its completion mark
stay independent. Multiple challengers at one site fight in order.
An optional `puppet` from 1 to 8 picks the look and two-phase pattern of
that site's guardian. It defaults to the chosen site. Set `hp` to an
integer from 20 to 1,000 (default 160) and `tempo` to a multiplier from
0.6 to 1.6 (default 1). Health increases by 65% per extra Keeper present.
An optional `reward` names a charm to grant once per victory.

## Editing and testing

- Changes to items, visitors, quests and bells apply during play on the next
  script poll and tick. Existing IDs keep ranks, completed jobs and wins.
  An ongoing fight keeps its original stats until the next attempt.
- New terrain takes effect on **New round** so already dug or built areas
  remain intact. A new round resets the party's gear and jobs.
- Moving a mod outside the watched directory removes its active bonuses
  and jobs. Switching it back on starts its progress over.
- Warp retains the previous exports on script errors, including validation
  failures in `mod.export()`. A conflict between files skips the later file
  as a whole. Check the log and `/state/mods/errors`. The current limits
  across all files are 18 charms, three visitors, five jobs per visitor,
  six biomes and 12 challenges.

The included controller replay uses travel shortcuts between locations.
It verifies the recipe cost, all three compass ranks, the optional owl
fight and the untouched original guardian. Run it with the example alone.

```sh
WARP_MODS="$PWD/examples/hollowhearth-mods" target/debug/warp script games/hollowhearth \
  games/hollowhearth/scripts/brass-trail.json --players 1 --seed 7 --out build/brass-trail
```

See `/state/mods` for the loaded files, bonus values, ranks, visitor
positions and biome centres. `/state/challenges` lists individual wins.
The [schema](lib/mod-schema.module.luau) defines the accepted fields.
