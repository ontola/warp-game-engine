# Card trees to 2400 m, and a ragged edge between rock and grass

After [the teeth](2026-12-25-terrain-teeth.md) two things were left on the same
view (`--at 0,0,60,0.4,-0.25`): dark clumps and flat-cut trees on the ridges,
and green wedges at the edge of the rock.

**Ridges.** `KERN_FAR_CROWN_DEBUG=1` shows that the clumps are painted trees. A
painted crown exists only on pixels of the ground, so it ends where the ridge
ends. Drawing the cards further gives the ridges their treetops.

RTX 5070 Ti, exe of e89a3081, seed 1, 2560x1440, no other GPU load, two runs,
whole frame p50 in ms:

| `--tree-radius` | Ground | Above | Flight 80 m/s | Renderer memory, flight |
| --- | --- | --- | --- | --- |
| 1200 | 6.90 / 6.93 | 6.09 / 6.20 | 6.70 / 6.48 | 1620 MB |
| 1800 | 6.79 / 6.80 | 5.83 / 5.85 | 6.47 / 6.48 | 1723 MB |
| 2400 | 6.74 / 6.74 | 5.85 / 5.86 | 6.56 / 6.57 | 1849 MB |
| 3000 | 6.92 / 6.92 | 5.91 / 5.91 | 6.97 / 7.00 | 1937 MB |

The first flight at 1200 m was disturbed by a compiler. What grows is culling
(sun clipmap 0.25 to 0.39 ms in flight from 1200 to 2400 m, occluders 0.13 to
0.20), not triangles; what shrinks is the terrain's shading, which paints fewer
crowns (1.94 to 1.56 ms on the ground). CPU frame p50 in flight 4.0 to 4.8 ms at
every radius, no frame over 50 ms. `RADIUS` is now 2400. Not measured in a
headset or on a phone.

**Wedges.** Rock is known at a cell's corners and blended, so its edge follows
the triangles. Noise of 23 and 9 m now shifts it where a pixel is wider than
about 0.1 m. Seen on lavapipe only: the foot of the domes is irregular, a few
wedges at the very top of the right one are still there.
