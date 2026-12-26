# Volley Trouble

Beach volleyball for two to four on one screen; a person alone plays a bot. Left stick moves, A jumps, X (or RB, RT) smashes, the right stick aims. Every rally brings one of thirteen rules. Court, exploding ball, rotating rules and target are in the start menu.

`sim.module.luau` holds the rules, ported 1:1 from the LÖVE version
(gamenight-games `love-party`, removed on 2026-12-26); `main.luau` draws them.
The game id is the LÖVE one, so this version takes its place.

```sh
warp check games/volley-trouble --ticks 3000
KERN_ADAPTER=software warp script games/volley-trouble games/volley-trouble/scripts/smoke.json --out /tmp/volley-trouble
```
