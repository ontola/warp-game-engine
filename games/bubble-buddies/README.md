# Bubble Buddies

Co-op for two to four: shoot ropes straight up, big bubbles split, clear twenty waves on shared hearts. Left stick moves, A shoots. Hearts, waves, seconds per wave and power-ups are in the start menu.

`sim.module.luau` holds the rules, ported 1:1 from the LÖVE version
(gamenight-games `love-party`, removed on 2026-12-26); `main.luau` draws them.
The game id is the LÖVE one, so this version takes its place.

```sh
warp check games/bubble-buddies --ticks 3000
KERN_ADAPTER=software warp script games/bubble-buddies games/bubble-buddies/scripts/smoke.json --out /tmp/bubble-buddies
```
