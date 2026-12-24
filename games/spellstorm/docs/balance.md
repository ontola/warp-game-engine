# Balance

How Spellstorm keeps attacks from running away with the game. Ported from
the Godot game's docs/balance.md: the rules are the same, the names now
point at the Warp port. The numbers live in `sim/src/balance.rs` (the
`Balance.X` and `Grammar.X` names below are its constants), the spell rules
in `mods/base/spells.luau`, the tomes in `mods/base/tomes.luau`.
`sim/tests/spells.rs` (`balance_band`, `every_reachable_spell`) checks every
reachable spell against them, and CI fails when one leaves the band.

## The exchange rate

**1 mana buys 9 damage** (`Balance.DMG_PER_MANA`).

Every spell is held to that rate. Bolts and the staff are not, because they
are the free attacks; they have their own budget (see below).

## What a spell costs

The price is what the player really pays:

- **loading:** 5 mana per element put in the queue (`MANA_PER_LOAD`);
- **casting:** 13 mana per element still in the queue (`MANA_PER_ELEMENT`).

The queue holds three elements (`SpellQueue.SIZE`). It used to hold five; each
element now weighs 5/3 of what it did (`Grammar.STEP`), in cost, in ammo and in
how big a spell it makes, so a full queue is what a full queue was. One
element is 18 mana and must be worth about 160 damage. Three elements are 54
mana and must be worth about 490 damage, plus the combo bonus. A full queue
cast ahead is a cataclysm, planted a sentry.

## The combo bonus

A longer or more mixed queue takes more work to build, so it may hit a
little harder:

- **+10% for each element past the first** (`BONUS_PER_SLOT`);
- **+6% for each different element past the first** (`BONUS_PER_KIND`).

| Queue | Target |
|---|---|
| Fire | 1.00 |
| Fire Fire | 1.10 |
| Earth Void | 1.16 |
| three slots, three kinds | 1.32 |

## What a spell is worth

`Balance.worth()` adds up everything a spell does over its whole life, to
everything it is likely to hit:

- **Direct damage:** `El.EFFECT` dmg × the count of each element × how much
  of the spell lands. A spray lands every second of its duration, a
  thunderbolt or a nova once.
- **Burn:** a pile of damage like poison, but a fast one: each unit of
  scale adds 28, and it loses 1/2.5 of itself a second (at least 4), so more
  fire burns harder and is soon over. At most 120 on one monster. Water
  puts all of it out. On a wizard fire doesn't pile up: 7 a second, at most
  6 seconds.
- **Freeze:** worth 12 damage, since it holds a monster still.
- **Utility, in damage per unit:** push 0.5, wet 1, slow 3, shock 2. Wet and
  shock are combo enablers (shock does double on wet), so they count, but
  not as much as damage.
- **Every element has to hurt.** At least 60% of what a pure spell is worth is
  damage (`every_element_hurts`, tests/spells.rs). Water was 29% and air 20%
  until 23 Dec 2026: push counted as 1 and they hit for 1, so the budget went
  to shoving (Joep: water did next to nothing).
- **Poison:** a dose of damage that seeps out: each unit of scale adds 25,
  and the dose drains a fifth of itself a second, so it fades instead of
  stopping (the last bit at 2 a second). Doses stack up to 150 on one
  monster. Nothing washes it off. No spell heals: health comes from blood
  that monsters spill and jars hold, and a tome taken heals fully.
  With more wizards more blood spills (`blood_share`, knobs.luau): a boss,
  an elite or a jar spills about one solo share per wizard, a plain kill
  makes up what the bigger waves (2 + 1.6 a player) don't, so each player
  gets about the solo amount (four: plain kills x1.7, bosses x4).

The fire and poison numbers are knobs (`burn_dose`, `burn_time`, `burn_cap`,
`poison_dose`, `poison_time`, `poison_cap` in mods/base/knobs.luau). The
prices keep the shipped values, in balance.rs; a test holds the two equal.
How much a body carries shows on it: from a few flames or bubbles to
covered in them.

### Damage that comes later counts less

A monster burning for six seconds may die of something else first, walk
out of reach or be doused. So damage over time is credited by when it lands:
damage t seconds after the hit counts `exp(-t / PATIENCE)`, PATIENCE 4 s;
a pile that seeps out over T seconds counts PATIENCE / (PATIENCE + T).
While a lasting spell keeps it topped up it counts in full, like any hit;
only what runs on after counts less.

- Fire comes out on average 2.5 s late and is credited 4/6.5 of itself: a
  dose of 28 is credited 17.
- A poison dose comes out on average 5 s late and is credited 4/9 of itself:
  a dose of 100 is credited 44.

The budget pays for credited damage, so the longer an effect lasts, the more
it really deals per mana. Poison lasts longest and is the strongest element
(see "What spells do in play"; `balance_band` holds it on top per credited
damage).

### How many monsters a shape hits

The expected number of monsters follows from the area a spell covers: one,
plus **0.04 monsters per square metre** of it (`DENSITY`), at most 6. A
bigger nova or a wider cone counts on more.

| Shape | Area | Expected |
|---|---|---|
| nova | the circle | 2.2 to 5.0 |
| trap | the blast circle | 1.8 to 2.6 |
| spray | the cone (angle × range² / 2) | 1.2 to 1.7 |
| projectile | 1, plus 0.6 of the splash circle | 1.0 to 2.1 |
| strike (thunderbolt) | 1, plus 0.6 of the splash circle | 1.1 to 1.4 |
| beam | stops at the first | 1 |
| sentry | picks one, in range 60% of the time | 1 |

### A crowd counts for half

Nothing is scaled while you play: every monster in the flames takes the
same damage, however many there are. But in the sum that sets a spell's
strength, **the first monster counts fully and every one after it for half**
(`CROWD`). A flamethrower expected to hit 2 counts as 1.5. So on one monster
alone an area spell is never stronger than a single-target spell of the same
mana, and on a crowd it is worth more.

### How hard a hit lands

Every hit shows what it did (`actor::impact`: 0.5 at 10 damage, 1 at 40, 2
from 160). That one number sets how far the body jerks and how white it
flashes, how far a monster is thrown back (knob `hit_knockback`, divided by
its mass: a light one flies about a metre at 48 damage, a boss a few
centimetres), and from 20 damage sparks, from 40 the element's impact sound.
Streams, burning and poison do a little every tick and never throw. A blow
tops the push up to its own strength instead of adding to it, so a volley
pushes no harder than its hardest hit. In bot runs (three wizards, 16 seeds,
2 minutes) it cost 9% of the kills and 5% of the health lost: a little more
room, no free damage, so it is not priced.

A sword cut lands harder than its damage says (`World::sword_blow`): its
own shove (knob `sword_knockback`, divided by mass to the power 1.4, so a
skeleton goes back about 1.2 m, a brute about 0.2 m and a boss a few
centimetres; a light one's legs also stop for up to 0.25 s, `stagger`, so
it doesn't walk the shove off, though it still attacks), the jerk and flash of at least a 0.75 blow, a small camera
shake and the steel's spark (`Ev::SwordHit`). It tops up like any blow, so a
flurry of swings can't pin or launch. It changes no damage.

### Time you cannot shoot is a cost

Bolts are free, so a spell has to beat what you would have done instead.
Every RT spell winds up first (`WINDUP`), and while you hold a flamethrower
or beam you cannot shoot at all. A spell's gain is its worth
**less 12 damage a second (`BOLT_DPS`) for every second the staff is busy**.
A flamethrower does a lot a second, but you also stop shooting for its whole
length, and the sum knows it.

### A spray holds, it doesn't fling

A spray pushes a monster to at most 4.5 m/s (`STREAM_PUSH`), about what a
ghoul walks: it stands in the stream and takes all of it. Without that limit
the water jet pushed monsters out of its own reach and landed under half of
its damage. A sentry's bolts have the same limit (`Bolt::holds`): a wind
sentry would otherwise clear its own range and shoot at nothing. Bursts, the
wizard's own bolts and the wave still throw.

### Hard spells earn a little more

`EASE` multiplies a shape's target: an aimed boulder that is slow to land
gets 15% more, a sentry that aims itself 15% less, a spray 5% less.

### Short reach earns a little more

Using a short-range attack means walking into danger. Sprays, beams and
thunderbolts, and every element's bolts, are even at 14 m of reach
(`RANGE_EVEN`) and get 20% (`RANGE_WEIGHT`) more for every 10 m less, or
that much less for every 10 m more (at most 10% less). Poison globs that go
10 m hit 8% harder for it, frost needles that go 22 m 10% softer. Slow bolts
already count as harder to land (`skill`).

## How it stays balanced: fitting

`Grammar` builds every spell's size, range and duration as before. Then
`Balance.fit()` scales the spell's `rate`, which is the strength of each hit,
so its gain / (price × `DMG_PER_MANA`) lands exactly on its target.

Shapes and elements keep their character: a flamethrower still burns, a
boulder still shoves and a frost nova still freezes. They just cannot be
worth more than the mana you put in. The factor is worked out from the spell
without relics, so a relic still makes you stronger.

Tuning:

- Want all spells stronger or weaker? Change `DMG_PER_MANA`.
- Want one shape to do more? Change its `TARGETS` or `UPTIME`. That says the
  shape is worth less than it looked, so fitting gives it more.
- Want combos to pay more? Raise `BONUS_PER_SLOT` / `BONUS_PER_KIND`.

`cargo test -p spellstorm --test spells balance_band -- --nocapture` prints every spell with its worth split
into hit, burn, poison, freeze, utility.

### Not fitted

- **Cataclysms** (any full queue cast ahead: Meteor, Tempest, Black Hole and the rest) are
  hand-made showpieces in `overload_step` at a fixed 40 mana plus loading.
  The rule since 23 Dec 2026: on a pack a cataclysm does more than two of its
  element cast ahead, on one monster at least half of that and mostly about
  as much (`a_cataclysm_beats_two_of_its_element`, tests/run.rs). Before,
  most did a fraction: a Meteor 120 on one monster, a Blizzard 5. Each has
  its own damage in spells.rs (`METEOR_BLOW`, `BLIZZARD_BITE`, ...), the same
  whatever rides in it; the riders bring their statuses. In 150 s of three
  bots (64 seeds) it made no measurable difference to the kills (37.5
  against 36.2, both +-1.6; the cannon was still a little stronger then).

### What spells do in play

`cargo run --release -p spellstorm --example spell_damage` casts every pure
spell at one monster and at a pack of five that walk at you, and counts what
really lands. 24 December 2026, one monster / the pack:

| | cast (18 mana) | cast x2 (36) | burst x2 (36) | trap (18) | sentry (65) | cataclysm (55) |
|---|---|---|---|---|---|---|
| Poison | 328 / 391 | 556 / 980 | 245 / 1150 | 264 / 973 | 1186 / 1851 | 437 / 1716 |
| Fire | 290 / 704 | 474 / 1636 | 207 / 964 | 218 / 790 | 1172 / 1645 | 424 / 2092 |
| Void | 211 / 166 | 412 / 368 | 167 / 739 | 128 / 580 | 973 / 932 | 354 / 1495 |
| Earth | 183 / 183 | 393 / 393 | 158 / 697 | 126 / 515 | 916 / 875 | 280 / 1368 |
| Frost | 171 / 360 | 318 / 676 | 154 / 687 | 125 / 493 | 467 / 910 | 312 / 1314 |
| Lightning | 147 / 283 | 294 / 606 | 143 / 627 | 114 / 461 | 723 / 798 | 319 / 928 |
| Water | 121 / 277 | 232 / 599 | 118 / 522 | 94 / 410 | 687 / 642 | 211 / 1022 |
| Air | 110 / 224 | 217 / 520 | 112 / 505 | 89 / 389 | 649 / 604 | 277 / 848 |

A sentry is worth about 600 on paper. Most do more, because their burn and
poison keep piling up on one monster; the frost one does less on one.

## Enchantments: a store you shoot up

An enchantment (RS) is priced like a spell: loading plus 13 mana an element.
It turns that into a **store of damage** of price × 9 × its target
(`enchant_store`). Every enchanted bolt and every enchanted swing spends what
it is worth from the store (`enchant_shot`, `enchant_swing`), counted the
same way as everything else, tricks included: the flames a fire sword leaves
(`SWORD_FLAMES`) and the jump of a lightning one (`SWORD_JUMP`, to each
monster near once a swing). The plain part of a cut is free, like an
unenchanted one's. When the store is spent the sword is steel
again; it also ends after 20 seconds. So it is a short, strong buff: an
enchanted bolt hits 2.5 times as hard as a loaded one (`ENCHANT_BOLT`), and
the harder you shoot, the faster it is gone. An enchanted cut is a loaded
cut (see "The sword") at that same 2.5. Tomes come on top of what the store
pays for: Keen Gem on the bolts, Whetstone and Quicksilver Grip on the cuts,
and Runed Staff doubles the store as well as the time. As it runs low, the element
draws back to the sword's edges.

`sim/tests/spells.rs` `enchantments` works out how long a few enchantments
last while you only shoot, and how many swings they are, and fails when one
lasts under 2 seconds, past the time limit, or under 1.5 swings.
`an_enchanted_sword_beats_a_loaded_one` and `sword_and_enchantment_tomes_work`
(tests/run.rs) hold the rest. `cargo run --release -p spellstorm --example
free_attacks` plays them all: one fire enchantment (store 162) does about 220
with bolts and 320 with the sword on one monster, a frost one about 100 with
either; on three monsters a sword does about three times that.

**Sentries** (planting a full queue of three) are fitted like the rest, but
cost a fixed 50 mana plus loading (`SENTRY_COST`), so they are the big plant.

## Bolts: the free attack

A bolt costs nothing to fire. Every element's bolt stream is worth about
**12 damage a second** (`BOLT_DPS`), counting status and utility the same
way as spells, a little more when its bolts are harder to land (`skill`:
slow bolts, few a second, thrown in an arc, or short of reach). Each element flies its own
way (`FLIGHT`):

| Element | Shots/s | Speed | Range | Arc | Feel |
|---|---|---|---|---|---|
| Fire | 6 | 22 | 16 | | the steady stream |
| Frost | 4 | 36 | 22 | | fast, far needles |
| Water | 9 | 16 | 9 | yes | a short hose |
| Lightning | 5 | instant | 11 | | a spark from the staff, no projectile |
| Earth | 1.5 | 15 | 13 | yes | a heavy thrown rock |
| Air | 7 | 30 | 18 | | quick gusts |
| Poison | 3 | 11 | 10 | yes | slow lobbed globs |
| Void | 2 | 9 | 15 | | slow, heavy orbs |

A fusion flies like the average of its two parts. The strength of one bolt
follows from that (`bolt_scale`), so a rock hits about five times as hard as
a fire spark. Loading an element (5 mana) gives 2.25 seconds of its bolts
(`AMMO_TIME`): 14 fire bolts, 3 rocks. In a mixed queue the front element sets
how the bolt flies; every element in it keeps its own worth a second.

A plain bolt (empty queue) does 0.12 of an earth hit, 11.5 damage a second:
meant to be weak, so that loading is worth it. In damage alone it is not
always: a loaded frost, air or steam bolt stream does 6 to 7 a second in play
and the plain one 10, because the rest of their 12 is freezing, slowing and
shoving. It has no element, and neither have
the bare sword swing and the stomp (`hit_plain`): no monster is weak to them
or resists them, so they never show a critical (Joep, 23 Dec: they did on
skeletons, who are weak to earth). They do still break a frozen monster's ice
for double damage.

## Where mana comes from

**Souls.** Every monster that dies drops blue mana shards worth
**0.15 mana per point of its health** (`SOUL_MANA_PER_HP`). A 40 HP ghoul
gives 6 mana, a 240 HP brute 36. A big one drops at most 10 shards, each
worth more. Walk over
them to take them; close by, they drift to you. A wizard with full mana
leaves them for the others. They fade after 14 seconds.

Besides souls:

- regen of 3 mana a second, so an empty wizard is never stuck for long
  (`MANA_REGEN`);
- 3 mana for a sword swing that cuts anything, however many
  (`MANA_PER_SWING`), and 3 for a deflected bullet;
- full mana while no monster is within 25 m of any wizard
  (`mods/base/calm_mana.luau`), so a fight starts with a full bar: 50 at
  first, 100 once a wizard knows everything (`STAGE_MANA`).

Bolts no longer give mana. Going in for the souls is the risk that pays for
your spells.

### The loop in numbers

A pack of about 600 HP of monsters drops about 90 mana. Spending it all on
spells at 9 damage per mana kills about 800 HP on paper; in play a cast does
6 to 18 a mana on one monster and more on a pack (the table above). Bolts and
the sword do the rest.

## The sword

RB swings the sword in an arc of ±75° and 1.7 m (`SWING_ARC`, knob
`swing_reach`). It knocks enemy bullets back at twice their power. You
cannot shoot or cast during the swing (0.34 s, `SWING_COOLDOWN`). After it,
the sword needs 0.7 s to recover (knob `swing_recover`): the gem goes dark
and flashes when it is ready again. A swing every 1.04 s at most.

A cut lands on every monster in the arc, once each: a plain hit
(`SWORD_PLAIN`, 0.4 of an earth hit, 6.4 damage) plus `SWORD_STREAM` (1)
second of the loaded bolt stream (`sword_scales`): what the staff would have
shot in the second a swing takes. In seconds rather than shots, so every
element's sword is worth about the same. What `free_attacks` measures, damage
a second on one monster in reach:

| Loaded | bolts | sword | both held |
|---|---|---|---|
| nothing | 10 | 17 | 24 |
| Fire | 14 | 21 | 30 |
| Earth | 15 | 20 | 34 |
| Frost | 6 | 14 | 19 |
| Poison | 23 | 29 | 40 |

A swing blocks the staff for only a third of its cycle, so the sword comes
mostly on top of the bolts; three monsters in the arc take three times as
much. That is the pay for standing in reach. The mana comes once a swing, so
a pack in reach is no mana spring. A cut's element shoves to at most 9 m/s
(`SWORD_PUSH`, divided by mass). Whetstone and Quicksilver Grip multiply the
cut; Keen Gem is for bolts only.

In bot runs (three wizards, 600 seeds, 2 minutes) the strength of the sword
makes no measurable difference: bots hardly use it. So its numbers come from
the sums above and from play, not from bots.

## Tomes

A shrine offers one tome per wizard plus one. A tome changes numbers in a
way you can say in one sentence; it never changes what a spell is. The list
is in `mods/base/tomes.luau` (hot-reloads) and, as the built-in copy that
`sim/tests/luau.rs` keeps equal to it, in `sim/src/relics.rs`.

Taking a tome also heals its taker to full health (Joep, 20 Dec), so a
shrine is a breather between fights.

### Only tomes you can use

A shrine offers only tomes that someone standing there can use
(`relics::usable`, `Mod::need`):

- an element tome needs one of its elements learned (a fused element both
  its parts), so a new wizard with fire and lightning sees no Poison tome;
- Echo Stone needs the nova, Mason's Chisel the plant, Runed Staff the
  enchant;
- everything else (health, mana, speed, damage taken) always helps.

Bots know everything, so they only count when no person is playing. When
fewer usable tomes are left than altars, the rest are filled from the others.
`sim/tests/spells.rs` `shrines_offer_only_tomes_you_can_use` checks it.

### The budget

Spells are fitted without tomes, so a tome is pure profit. Joep (30 Oct):
not everything has to be even, a very strong tome now and then is fine,
but no tome may be one you would never take because it costs too much.

The yardstick is one fight of about 40 s for one wizard:

- **mana in:** a full bar at the start = 100, regen 3/s = 120, souls about 90, so
  about 310 mana;
- **damage out:** spells at 9 damage per mana = about 2790, bolts 12/s at
  60% uptime = about 290. Spells are about 91% of what you deal, bolts about
  9%;
- **staying alive:** 100 health.

Soul Jar, Deep Well, Lodestone and Keen Gem fall short of the aim below.

Every tome aims at **+15% to +25% of what a wizard deals, or +20% to +30%
of how much they can take**, for the wizard who plays to it:

| Tome | What it buys in the yardstick | About |
|---|---|---|
| Moon Font, regen x1.5 | +60 mana a fight | +18% damage |
| Soul Jar, souls x1.5 | +45 mana a fight | +13% |
| Lodestone, souls x1.2, far pull | +18 mana, souls you would miss | +5%, comfort |
| Miser's Ledger, cost x0.8 | +25% spells for the same mana | +23% |
| Deep Well, +40 max mana | a bigger opener every fight | +12% |
| Keen Gem, bolts x1.8 | bolts are 9% of your damage; enchanted bolts too | +8%, more if you enchant |
| Element family tomes, x1.4 | half your spells, usually | +15% to +20% |
| One element and its fusion, x1.5 | a third of your spells | +15%, more if you build on it |
| Tomb Dust, poison x1.6 | poison is the strongest element | +15% to +25% |
| Hunter's Mark, x1.2 on afflicted | nearly every spell afflicts | +15% |
| Glass Staff, +30% damage, -20 health | | +30% for -20% health |
| Blood Pact, +40% damage, take 20% more | | +40% for -17% health |
| Thick Hide +30, Iron Skin x0.8 | | +30% / +25% health |
| Wayfarer's Charm, +20 health, speed x1.15 | | +20% health, easier dodging |
| Ram's Horn, push x2, take 10% less | monsters kept off you | +11% health, control |
| Whetstone, sword x2; Quicksilver Grip | the sword, enchanted or not | for sword players |
| Red Chalice, blood heals x2 | | more healing, no healing spells |

A downside buys a bigger number than the same tome without one (Glass
Staff, Blood Pact), never a smaller one.

The 30 Oct pass: Moon Font was x2 (+45% damage, far too strong), Glass
Staff +15% for -30 health and Blood Pact +25% for +25% taken cost more than
they gave, Keen Gem x1.4, Whetstone x1.6, Red Chalice x1.6, Wayfarer's
Charm and the family tomes (+30 to 35%) were too small to ever pick.

`cargo run --release -p spellstorm --example tome_power [seconds] [seeds]`
lets three bots play level 1 with each tome against none and prints damage
dealt, taken and progress. Bots fight every pack to the end, so damage
dealt is capped by the monsters there are: use it to catch a tome that
breaks the game (one that makes bots die far more or far less), not to
rank them.

### Tomes that do something new

Stacking, each with a cap (`Mods::of`): Vampire Fang (heal 3% of damage dealt, up to
25%), Bramble Mail (melee strikers take half back), Phoenix Feather (survive a
killing blow once a level, up to 3), Forked Rod (chain lightning jumps once
more, up to 5), Wide Sigil (bursts 30% wider, up to double), Shepherd's Crook
(raising twice as fast, up to 5 times). Not on the yardstick yet: tune by play.

### Ideas not built yet

Kept here so the list can grow without losing the thread:

- **Cataclysm** tomes: a full-queue cast ahead costs 25% less, or its area is
  larger (needs `Mods` hooks in the overload code).
- **Sentry** tomes: sentries last longer, shoot faster, or carry 2 elements
  of the queue's power (needs hooks in the sentry code).
- **Pack tomes** that help everyone at the shrine a little (+10% each),
  for co-op choices.
