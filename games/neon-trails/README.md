# Neon Trails

Point the left stick in any direction to steer at constant speed. Let go
to keep the current heading. The D-pad and arrow keys also support diagonals.
Flick straight back to make a tight U-turn. The bike takes two sharp right-angle
turns, choosing the side with more room. A blocked exit can still cause a crash.

Tap A for a 0.65-second boost at 1.8 times normal speed. Start each round
with one charge. If another rider hits your trail, you get a spent
charge back. You can hold one charge at a time. The
indicator below your score shows when the boost is available. After a match,
A starts the next match.

Each round draws fresh starting positions in separate quadrants, with
two riders in opposite corners for a duel. The lobby portraits ride on
the bikes. The space shader speeds up on the host's beat and slows down
between beats. With no music its clock runs at normal speed.

The arena is 48 by 26 units. Riders crash into the rim, any trail or
each other. Each crash triggers a Warp explosion and clears a 2.25-unit radius in all existing trails.
The outer rim stays solid and riders can draw new trails through the gap.
The last rider standing scores one point. First to 15 wins.
The game uses a single shared camera and supports up to four riders.
After taking a break, you rejoin at the start of the next round.

Adapted from the LÖVE party pack (`ontola/gamenight-games`,
`love-party/games/trails.lua`) for the Warp runtime.

```sh
warp run . --bots 3
warp check . --bots 3 --ticks 3000
warp script . scripts/smoke.json --out /tmp/trails --bots 3
warp script . scripts/riding.json --players 3 --bots 0 --out /tmp/trails-riding
```

Speed and round pause are constants in main.luau.
