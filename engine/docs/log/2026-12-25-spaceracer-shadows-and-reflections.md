# Space Racer: still shadows, one reflection, calmer forest (25 December 2026)

At 4K the city took 16.5 ms of GPU time (RTX 5070 Ti, one player) and the
forest 12.5, twice the November build. This is the game's share of the fix; the
engine's share (the uniform irradiance volume) is a separate pull request.

- **Forest sun map.** About 48,000 triangles cost 2.4 ms every frame: giant
  leaf-card crowns fill the 4096 map in many layers. Only 11,000 of them move.
  `Graphics::still_sun_guard_m` keeps the rest (48 m guard, texels 9 to 15 cm).
  Lavapipe captures differ by less than 0.6 of 255 on average.
- **Reflection rays off in every world.** The city's road and hulls trace
  towers and billboards themselves; the rays drew them a second time, with
  blotches. City at 4K: 16.5 to 13.4 ms (p50), 19.5 to 14.4 (p95).
- **Lake probe.** One cube face per frame instead of six (1.4 ms in one frame
  before); the old capture stays until the new one is whole. Before, the lake
  had no probe at all for one frame at every move.
- **Triangles in far shadows.** `stage_sun_visibility` only used map texels
  inside the receiving triangle, so with 2 to 5 m texels each triangle of a hill
  answered for itself. Taps past its edge now count, on its plane with a texel of
  room for a fold, except on faces steep to the sun. The lake no longer casts
  (its 12 km stretched the map).
- **Trunks.** 8.5 cm bark plates on trees of 80 to 650 m speckled at every
  distance. Plates are 28 times larger there, and bark in the engine fades to
  its mean colour under a pixel.

Tried and dropped: a 12 m land grid instead of 24 m. It only made the shadow
triangles smaller, and it moves the trees.
