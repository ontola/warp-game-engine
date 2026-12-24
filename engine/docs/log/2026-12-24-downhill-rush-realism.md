# Downhill Rush made realistic, 24 December

Branch `claude/project-thread-edow8k`, cloud container (4 CPUs, lavapipe
software Vulkan, no GPU timing).

## What changed

- Trees: the low-poly cones became the Warp Vegetation card trees
  (spruce, pine, birch, broadleaf), one glTF per form pointing into the
  shared glb, pooled per chunk. Autumn broadleaves use recoloured leaf
  pictures (gold, orange, red).
- Boulders and ferns: Poly Haven scans (CC0, shipped with Sideways)
  decimated to 2,400 triangles with `bpy` from pip. The rock scan is a
  brown sandstone and read ochre in sun; its albedo is greyed at bake time.
- Ground: five materials (grass, soil with pebbles, rock with loose stones
  and cracked faces, snow, forest floor) blended by height from per-vertex
  weights, bump from three samples of the blend. Pebbles first read as
  dents (dark rim inside the stone); a dark rim outside it, in the dirt,
  makes them sit on top.
- Riders: Warp Humans in a new `cycle` pose (`humans/cycle.rs`): pelvis,
  chest, hands and feet targets from the bike every tick. Bug found in the
  first version: each joint is posed on its own, so the foot stayed at
  rest while the calf moved (a long stretched shoe). Wrist joints were
  measured on their targets to within 3 cm.
- Hikers and people watching (start, finish, big jumps) are Warp Humans.
- Light: sun from 58 to 44 degrees, a light vignette; dark clear water;
  snow palette darker (it washed out) with wind ridges; frosted ice.

## Later rounds (24 December)

- Bikes: each wheel has its own height on the ground (`stand` in
  `lib/rider.module.luau`), so the bike tilts with the slope along and
  across; in the air it eases to the physics line.
- Water: streams and lakes are fine strands and rings shaded with the
  engine's `water_waves` (currents, foam) over a refracted pebble bed;
  wheels call `fx.water` for wakes. Phones take a simpler branch.
- Meadow grass (`sward-*`), shrubs (`bush-*`) and washed stones on stream
  banks, all baked by `tools/bake_props.py`; phones load `-low` versions
  with a sixth of the blades and leaves.
- Ground: tyre grooves along the ridden line, tussocks, wandering edges.
  Kickers are planked across. Ice is rough and dark; it glared before.
- Dust and spray are GPU particles (`fx.particles`) in place of cubes. Its
  `additive` option takes a number, although types.d.luau says boolean.
- A phone keeps a quarter of each `humans` pool: riders and hikers have
  `reserved = 8`, or bikes ride without riders.
- Sound: twelve animals sing or call from around the riders, leaves and the
  nearest stream are beds, and each coasting rider has a `freewheel` voice
  whose clicks follow the wheel (24 to a turn), also in the air. All synth,
  levelled with `warp audio render --json`; checked by spectrogram and
  numbers, not by ear. In a patch, `env` times count from the point before.
- Cars, houses and gates are baked models (`tools/bake_built.py`): 9,000
  triangles for a car (2,200 on phones), 2,400 for a chalet.
- The brook and the freewheel are CC0 recordings (`samples.lock`); the patches
  are the fallback. The freewheel is single clicks of a real hub laid at an
  even pace (`tools/bake_hub.py`), played 15 to 36 clicks a second.

- Riders wear the riding kit (`tailoring.riding`, new in the engine). `cycle`
  now takes hand targets where the fist closes on the bar and turns the hand
  to it. Helmet and pack are game meshes placed from `humans.joint`. Bike
  parts without the player's colour are models (`tools/bake_bike.py`): all of
  it as `world.mesh` went over the generated geometry budget.
- `tools/bake_brook.py` takes the steady hiss out of the brook; all beds are
  6 to 12 dB lower than first mixed (Joep: "subtiel en zachtjes").
- Autumn: every broadleaf turns (gold, orange, red, olive), birches go gold.
  Desert: sage brush (`bush-sage-*`), greyer cacti. The riding kit's dark
  sleeves start at the elbow: with whole dark arms the riders got lost from
  the race camera.
- The ground's two bump samples take the broad terms and "no stone here" from
  the first sample (`DrKeep` in surface.wgsl) instead of working them out
  again; the picture differs by 0.2 of 255 on average. Not timed on a GPU yet.

## Measured and open

- Mancave (RTX 5070 Ti), first round after optimising, before the grass,
  water and shrubs: 8.5 to 10.3 ms GPU at 4K, 2.9 to 4.1 ms at 1080p
  (main 5.5 and 1.9). The later rounds are not timed yet.
- Not run on a real phone, only with `WARP_PHONE=1`.
- Animals other than sheep, fences and boulder rolls are still low poly.
