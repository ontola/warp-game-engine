# Borgo del Sole

Run `warp run games/hill-town`. Walk with WASD or the left stick and look
around with the mouse or the right stick. Hold the right shoulder button to
walk faster. The north button (Y) switches between street level and an
overview. Pass `--players 2` for two independent walks through the same town.

Head uphill through the arch. Pass the fountain on the left, turn right at
the back of the square and climb the second flight. The tall house straight
ahead has an open stair to the bedroom. Turn left at the landing and look
back down into the sitting room. Every front door in the village is open.

## What the example exercises

Each of the five rows in `houses.module.luau` starts with paired street and
rear survey points. Adjacent parcels meet along one common wall. The seed
varies the bends, roof heights, planting and shutter colours. The permanent
shells use the edges from `kit/footprint` and the wall and opening helpers
from `kit/building`. Decorative masonry, roof planes, laundry and greenery
are batched into static meshes at startup.

`rooms.module.luau` loads furnishings within 2.45 metres of a door and
retains them out to 3.5 metres. Looking straight through an open doorway
extends the range to 5.2 metres. Shop fittings, cottage partitions and the gallery
house's staircase and deck use prewarmed shapes. The upper footprint has
a cutout over the salon. The same plan controls the deck and the test for
which level supports the visitor. The overview keeps the visitor's position
and releases the interior unless a second player still needs it.

From the repository root, run the collision and streaming tests and capture
the full walk with normal movement inputs.

```sh
cargo test --locked -p warp --test hill_town
warp script games/hill-town games/hill-town/walk.json --out build/hill-town
```
