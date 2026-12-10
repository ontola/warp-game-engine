# One explosion for Warp Theft Auto and Growing Guns, 9 December

Joep: Warp Theft Auto's explosions looked worse than Growing Guns', though
both should share the logic. Base: main 0bf5961. Machine: cloud container,
lavapipe (software Vulkan), so images show shape and timing, not real-GPU
cost or exact exposure.

## What differed

Both already called `render::fx::Effects` for fireball, smoke, tongues,
embers and heat shell. Around that:

- Flash: WTA passed a 13 m light range; the bounded branch multiplied power
  by 0.22 with inverse-square falloff, about 25 times dimmer than Growing
  Guns' flash at 5 m. Growing Guns' unbounded flash (Godot falloff d^-1 and
  d^-0.42, 45 to 190 m reach) lit a whole wall and drew a hard disc where
  its range sphere met a surface.
- Ground dust and GPU particles (sparks, embers, burning chunks, grit) were
  Growing Guns code (`view/dust.rs`, `EffectsView::blast_particles`).
- Budget: the Luau runtime always used the low budget, also on desktop.
- The baked smoke plume is full size and grey from the first frame and hid
  the fire billows in both games.

## Change

- `render::blast::explode` is the blast both games call: effects, dust
  (`Site` trait for the ground: Growing Guns' occupancy grid, the Luau
  world's solid boxes and terrain near the blast), GPU particles when a pool
  is on. Dust share comes from the budget (full 1, low 0.25, minimum 0).
- The Luau world takes the budget, baked smoke and GPU particle switch from
  the renderer profile (`Renderer::explosion_budget`).
- Bounded flash: inverse-square to its reach (default 2.4 radii), power
  matched to the unbounded flash at the fireball's radius
  (`energy * r^(2 - falloff)`). Growing Guns now uses it too.
- Baked smoke burns for its first 0.6 s: fire emission (the billows' heat
  ramp) by density and distance from the plume base.

Probe: `cargo run --release -p render --example explosion_paths -- OUT
[--dusk] --paths wta,gg,ggp,shared,sharedp`. Before/after sheets (5.5 m
blast, day and dusk): project files `explosions/voor-na-dag.jpg`,
`explosions/voor-na-schemer.jpg`.

Open: real-GPU look and cost on Mancave; the dust puffs read as flat grey
discs on a plain floor; one GPU particle floor per Luau world (the ground
under the latest blast).
