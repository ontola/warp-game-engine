# What the night's game changes cost at 4K, 25 December 2026

Mancave, RTX 5070 Ti, driver 621.47, Vulkan, main at 12aa0756, 3840x2160,
headless, order A B B A. Median GPU ms of a standing scene (`costs` steps,
`growing-guns bench`, `sideways gpu-run`). The old game sources are those of
5a417a77, the commit before #208, run by the new executable.

| Change | Where | Before | After | Difference |
|---|---|---|---|---|
| Donut Patrol road wear (#208), looking along the road | shade surface | 0.726 | 0.949 | +0.22 |
| Donut Patrol pavement (#208) | shade surface | 0.802 | 0.933 | +0.13 |
| Sideways loose stones (#212) | shade surface | 1.184 | 1.300 | +0.12 |
| Growing Guns fog round (#213) against a clear one | shade | 1.445 | 2.760 | +1.32 |
| | warp humans | 0.495 | 1.094 | +0.60 |
| Bombing Bugs without traced reflections | whole frame | 4.23 | 3.88 to 3.90 | -0.34 |

Whole Growing Guns, seed 52, full graphics, two runs each: 1 view 7.68 median
and 11.3 p95, 4 views 10.55 to 10.60 median and 18.7 p95.

- Go by the pass times. The frame total of the Donut Patrol runs jumped by
  0.2 ms because "shade terms" took one of two values (1.22 or 1.45 ms) in
  the same scene; why was not found. In the fog runs transparency and shadow
  raster varied between runs of the same variant. In the Sideways runs the
  median frame total even moved the other way (-0.25 ms).
- Bombing Bugs has only matte surfaces. On the software renderer four
  pictures were bit for bit equal without reflections; the same test on Donut
  Patrol changed 2% of the pixels of two of its three pictures, so it keeps
  them. `light.set{reflections = false}` is now in its `main.luau`.
- Fog by day most likely costs what it does because every pixel samples the
  sun shadow eight times along its ray (`apply_distance_fog`). That was read
  from the code, not measured apart. The people in the stands pay it too,
  while the fog nearly hides them. Not changed yet.
- Spellstorm's water has no time: `spellstorm shot` prints no GPU times.
