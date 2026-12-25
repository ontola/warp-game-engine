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

## Long frames that are left

- **One of 254 ms at 202 s and one of 47 ms at 201 s**, inside the drawing of a
  cockpit display. An atlas of 1024 pixels was therefore not the whole answer.
  Replaying the displays of two missions of 300 s in the cloud gave nothing
  above 3.7 ms once the machine was otherwise idle; what did repeat there were
  alphabets rasterized after the landing, because `HudRenderer` only warmed a
  size that two draws in a row shared and the displays take turns. Sizes now
  count over the draws `keep_text` spans. The cause of the 254 ms is not
  proven: `Screen::cost` tells what each part of a draw cost, and with
  `KERN_CPU_SPANS=1` the game prints every display above 5 ms.
- **26 ms at 180 s**, the first frame with the gunner's camera on the pilot's
  display. The third view's buffers are made then. The game now draws that
  view in the first three frames, behind the loading screen.
