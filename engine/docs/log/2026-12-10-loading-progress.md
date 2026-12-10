# Loading bar stalled near 93%, 10 December

Joep, Mancave (Windows desktop host 0.2.648, warp ~7a90ba9f, RTX 5070 Ti):
"Preparing game" went slow around 93% in Warp Theft Auto and Space Racer.

From daemon.log that day:

| Game | Load | What the log says |
| --- | --- | --- |
| Space Racer | cold | `renderer: scene built in 49155 ms`; the bar sat at 75-93% all that time |
| Warp Theft Auto | cold | `match set up in 3 ms`, then `renderer: scene built in 26345 ms` as one step |
| both | warm | scene built in 1.0-1.7 s (pipeline cache hit) |
| WTA on the Tab S9+ | made ahead | 22.8 s before the albedo_array fix, 3.45 s after |

Causes: the renderer build (pipeline compiles + scene upload) was one silent
step, games reported fixed percentages (Space Racer 75, Luau games 93), and
the room crept halfway from the last report to 95% on its own, so 75 became
~85-93 and stayed there.

Change: measured loading clock, renderer sections as steps, room creep capped
at 3 points, load reports to Sentry ([loading progress](../loading-progress.md)).
Not measured on the Mancave yet: the first cold and warm loads after this
build are the baseline (Sentry `load <game>` transactions).
