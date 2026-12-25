# Hidden Armies and Goose Trail at 4K, 25 December

RTX 5070 Ti (Mancave), headless, 3840 x 2160 native, `game_profile` with each
game's `profile/films.json`, two runs each. GPU is `gpu.covered_interval_ms`
(no HUD, no presentation), CPU is `cpu.submit_total_ms`, both the median.
Before: main at 12aa0756. Middle: the new woods, grass and hedge (204228ac).
After: main at fa0efc51, with the fixes below and that night's engine work.

| Scene | GPU before | middle | after | CPU before | after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Hidden Armies, setup | 7.30 ms | 7.79 ms | 6.95 ms | 3.78 ms | 1.84 ms |
| Hidden Armies, board | 7.69 ms | 7.96 ms | 7.07 ms | 3.88 ms | 2.26 ms |
| Hidden Armies, wizard's battle | 9.31 ms | 10.02 ms | 7.92 ms | 3.83 ms | 1.91 ms |
| Hidden Armies, dragon's battle | 9.36 ms | 9.98 ms | 7.95 ms | 3.79 ms | 2.11 ms |
| Goose Trail, start | 9.10 ms | 8.84 ms | 7.88 ms | 2.11 ms | 1.89 ms |
| Goose Trail, a throw | 9.00 ms | 8.81 ms | 7.89 ms | 2.28 ms | 2.17 ms |
| Goose Trail, maze | 8.55 ms | 8.42 ms | 7.37 ms | 2.06 ms | 2.02 ms |
| Goose Trail, win | 10.03 ms | 9.91 ms | 9.06 ms | 2.50 ms | 2.40 ms |

The dragon's numbers before and in the middle come from a tour of its own. The
battles after are the film's frames only (60 to 359); the CPU is over the
whole phase. The win stays over the 8.33 ms target: the dome close by, with
0.6 ms more in `shade` than elsewhere.

- **Two stalls of 2.5 s in every battle**, on main too: a ring and the tiles
  that mark the last move were colours nobody had warmed, and each rebuilt the
  renderer. After: no frame over 8.1 ms CPU. The profiler's log names such a
  look ("renderer rebuilt mid-game").
- **Waving banners were 85% of Hidden Armies' tick**: `kit/face` worked out
  every point of the cloth for each side through closures. Once per point,
  written twice into the same buffers: the tick went from 3.3 to 1.3 ms.
- **Depth of field took 2.1 ms** with 64 taps whatever the blur. 20 taps plus
  one per nine pixels of the disk: about 1.2 ms, no difference seen at 900p.
- **The blur never stopped**: a lens closed with `f_stop = 0` never reached
  the renderer, so the pass ran on after the film. Found in the second round,
  fixed after it; the overview after a battle was still timed with it, at
  8.30 ms.
- **Bumps with one look-up** (`warp_noised`, `warp_fbmd`) took 0.2 ms off
  `shade surface` in the board and Goose Trail scenes. The rest of the gain
  between middle and after is ambient occlusion at half resolution.
- **The woods doubled `shadow raster`** in battles (0.30 to 0.60 ms); half the
  trees on the slopes brought it back to 0.25 ms, along with that night's
  shadow work.
- Unexplained: in one of two runs 14 frames in a row took 12.1 to 12.6 ms,
  all of it in `shade surface`. Not seen in the other run.
