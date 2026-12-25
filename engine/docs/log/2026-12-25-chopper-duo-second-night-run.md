# Chopper Duo's headset frame, second run of the night

Machine: Mancave (RTX 5070 Ti), `rotorwash --vr-bench`, headless, 1822x1962 an
eye, native, two eyes, commit 8ac4494c5 (main with PR 207, so with the wins of
PR 196 and 210). p50/p95 ms, warmup left out.

| Scene | GPU, commit 5dce5d394 | GPU now |
| --- | --- | --- |
| On the pad | 8.5/9.0 | 5.6/6.5 |
| Low over the forest | 8.3/9.9 | 5.9/9.3 |
| Camp, gunner's medium zoom | 7.3/7.6 | 6.1/6.5 |
| Mission by the computer, 300 s | 7.3/10.7, max 13.2 | 6.0/6.9, max 8.0 |

CPU over the mission 2.5/3.4. The computer pilot's 50 ms is gone (at most 2.1).

## After PR 216, commit e21f051c2

Pad 5.28/5.88, low 5.89/7.72, camp 6.18/6.61. Two missions of 27000 frames: GPU
6.0/6.8, one frame above 11.1; CPU 2.5/3.4, three or four above 11.1.

`Settings::shore_error` (`RW_SHORE`) 0, 0.25 and 0.4: camp 6.07, 6.18 and 6.25 ms
with 8573, 10232 and 13163 patches; pad 5.20, 5.20 and 5.21 ms.

## Long frames that are left

- **About 250 ms, once in a mission: not the game.** The first guesses (letters
  shaped again, a glyph atlas that grows) were wrong. `Screen::cost` shows 0.05 ms
  of preparing and 239 to 255 ms in the queue submit, on a different display and
  at a different moment each run, but 297 s apart by the clock (05:49:27,
  05:54:24, 05:59:21) and after one of about 50 ms a second earlier. It is the
  TV: after five minutes without input Windows turns the screen off, the TV drops
  off its cable (Kernel-PnP event 1010, one to four seconds before each of the five
  hitches with a known time), Windows lights it and sets the display up again. That
  this is what blocks the submit follows from the times, it was not traced in the
  driver. Headless runs and the headset now ask Windows to keep the screen on
  (`app::awake`). That ends it: event 1010 had come every 297 s up to 06:48:43, and
  not once during the two missions of 300 s from 06:49:45 to 06:59:37 (8235cbdf).
- **24 to 33 ms at 180.2 s**, in every run, in the Engage phase, over two frames.
  Not the gunner's camera feed, as it first seemed: with an earlier build the same
  pair came 15 frames after the feed. No game system is above 5 ms in them and the
  card is busy for 5 ms only. Not the first shot either: drawing every effect once
  under the ground while the scene loads changed nothing, and there is no event in
  or just before the frame (the first enemy shot comes 10 s later). 32 of its 35 ms
  are in the queue submit, the next 16 ms two frames later, and the place in the
  mission decides when. Probably the driver meets something there for the first
  time; not found yet.
- After the landing the displays' alphabets were rasterized in play, 2 to 4 ms
  each, because `HudRenderer` only warmed a size that two draws in a row shared
  and the displays take turns. Sizes now count over the draws `keep_text` spans.
