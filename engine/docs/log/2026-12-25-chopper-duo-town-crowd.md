# Chopper Duo: a town with up to 40,000 people, 25 December

Commit 9d4784b5, Mancave (RTX 5070 Ti, Windows), headless with the headset
settings: two eyes of 1822 x 1962 at native resolution, compact shade, card
trees. Market Day, 900 frames a scene after warmup, one run each. GPU time
p50/p95/max in ms; the headset leaves 11.1 ms a frame.

| People | Over the town | Market | Between the towers |
| --- | --- | --- | --- |
| 0 | 7.10/8.36/8.91 | 5.25/6.19/6.57 | 6.30/7.45/8.18 |
| 1,000 | 7.78/9.04/9.39 | 5.67/6.96/7.28 | 6.60/8.01/8.41 |
| 5,000 | 7.93/9.21/9.98 | 6.03/7.36/7.70 | 6.80/8.17/8.61 |
| 10,000 | 8.07/9.42/9.77 | 6.50/7.93/8.29 | 7.03/8.48/9.02 |
| 20,000 | 8.46/9.92/10.54 | 7.49/9.14/9.87 | 7.62/9.12/10.37 |
| 40,000 | 9.17/10.70/11.43 | 9.15/11.08/11.67 | 8.32/9.88/10.80 |

CPU p95 was 3.7 to 4.6 ms at any count: the people's walks are worked out on
the GPU. What grows is the pass that draws them (market: 0.81 ms at 10,000,
3.05 at 40,000); their sun shadows cost 0.3 to 0.4 ms from the first 1,000 on.

- The whole sortie with the computer crew, 10,000 people, 90 s, twice:
  7.5/9.4 ms, max 13.6; 13 and 9 of 8,100 frames over 11.1 ms.
- 20 s of 30 mm fire into the market: 6.18/7.56/11.93 ms.
- 20,000 people within 60 m cost nearly 4 ms (bf922fae), so a dense crowd
  close by should stay nearer 10,000.
- Starting a failed sortie again took a frame of 63 ms, whatever the crowd.
  45 ms of that (cloud CPU) was two searches for a way through the mountains
  that always gave the same answer; they are kept now, and a restart takes
  1.4 ms there. Not yet measured again on Mancave.
