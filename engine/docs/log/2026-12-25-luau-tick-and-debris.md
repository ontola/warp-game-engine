# Where a Luau tick goes, and debris bursts, 25 December

`warp profile` was written for this: which Luau functions and lines take a
game's tick time. All numbers are CPU time in the cloud container (4 virtual
cores, no GPU), builds alternated on a quiet machine.

## Every query looked at every entity

Donut Patrol, four players standing in the street, 300 ticks after 120 of
warm-up, three runs each:

| | median | p95 | longest |
|---|---|---|---|
| before (794599a4) | 3.84 to 4.19 ms | 5.83 to 6.65 | 8.43 to 9.23 |
| after | 3.00 to 3.29 ms | 5.18 to 5.62 | 7.04 to 8.39 |

`world.raycast`, `world.move`, `world.overlap`, `world.separate` and a blast's
dust each walked the tree of all entities (about 2,900 there), and one ray cost
some 50 microseconds. `world/near.rs` keeps a packed bounding sphere per
entity, so a query finds the few it can touch first and tests those exactly, in
id order: answers are the same, which a test checks against a full scan after
1,500 random changes. Parented entities have a sphere too now; only terrain
and crushed panels are still tested by every query.

In the game's own scripts: following cars test the distance on one axis before
the full lane test (traffic 0.52 to 0.21 ms), and a door asks only its own
residents and those fleeing instead of all.

What is left is spread thin. The largest single piece is the vehicle physics
itself (`vehicles.step`, about 0.8 ms).

## Growing Guns: rubble was the hitch

Callgrind over `growing-guns bench --sim --seed 2` put 47% of the scene update
in `Debris::spawn`: each shard searched all shards waiting for upload for one
in its own slot, and with a full pool each also searched the whole pool twice.
A slot now remembers where its shard waits, and one sorted look at the pool
serves a whole tick. Filling the collision grid (`Occupancy::fill_box`) writes
runs of whole words instead of testing every voxel; that was 0.8% and made no
difference that could be measured. The bench now reports laying out the next
arena (12 to 14 ms, between rounds) apart from the ticks.

Scene update in ms, two runs each, both with the faster grid fill, so this is
the debris change alone:

| | mean | p95 | longest |
|---|---|---|---|
| seed 2, before | 0.23, 0.24 | 1.16, 1.28 | 7.6, 7.6 |
| seed 2, after | 0.13, 0.14 | 0.54, 0.56 | 5.9, 5.8 |
| seed 52, before | 0.20, 0.20 | 0.78, 0.78 | 5.4, 5.4 |
| seed 52, after | 0.15, 0.21 | 0.48, 0.64 | 5.1, 6.9 |

The bench never uploads, so its waiting list grows longer than in the game and
the gain is an upper bound.

## Blasts in sunlight

A blast half a metre across (Bombing Bugs) never showed fire: its puffs
dissolved over 1.6 m where they came near the ground, more than their own
size. The softness now follows the puff's size below 2.7 m. The other half of
"the fireball is missing" was light: in full sun a row of blasts burned out to
white. `heat = 0.5` keeps them orange.
