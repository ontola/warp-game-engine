# Downhill Rush ported to Luau, 9 December 2026

Branch `claude/project-thread-r40te6`, cloud container (4 CPU, no GPU;
renders on lavapipe, `KERN_ADAPTER=software`). Source: the Godot game in
`ontola/gamenight-games`, `downhill-rush/src` (about 5,400 lines of GDScript).

## What was ported

The course generator, bike physics, bots, traffic and the race are line for
line the Godot rules, in `games/downhill-rush/lib`. Godot built each mountain
on a worker thread and added chunk nodes as they finished. A Luau game has
one thread and no way to add a mesh during play without a renderer rebuild
(a stall of a second or more), so two things were added to the engine:

- **`world.mesh(parts, { reshape = radius })` and `world.reshape`**: a mesh
  whose vertices are rewritten in place. It is built with
  `ClusterMesh::build_fixed` (source order, one cull sphere, no LOD), and
  `Renderer::update_vertices` uploads the changed range with the next frame.
  Parts can be given as packed buffers.
- **Start-menu options** (`options` export, `game.option(id)`), `hud.circle`
  and rounded `hud.box`.

The mountain is a pool of six 30 m chunks (a 61 x 96 terrain grid, 420 water
triangles and 10,000 prop triangles each) refilled by a work-budget state
machine. Riders are sixteen reshape meshes each (posed by `world.set`), eight
riders pooled; cars, bears, hikers and animals are pooled the same way. The
live generated-geometry budget went from four to eight times the per-mesh
limit to hold them.

## Measurements

| What | Cost |
| --- | --- |
| `Course.new` (800 m) | 9 ms, in one tick |
| Scattering its obstacles | 36 ms, spread over the race (two rows a tick) |
| One mountain chunk in Luau | about 70 ms of work, about 900 budget units; 15 units a tick while racing, 70 behind the title card |
| A whole tick with six riders, traffic and streaming | 2.3 ms average (24,000 ticks in 55 s, `warp check`) |
| Luau steps in the heaviest tick | under 3 million; `steps = 6000000` |

A six-round match between five bots and an idle player ran without errors
(rounds of 41 to 89 s). All five landscapes, the start menu and a round
change were rendered and looked at.

## Sound

Lessons taken from Spellstorm (`games/spellstorm/docs/audio-mix-judge.md`):
recordings first with synth as the fallback, sources levelled to one
loudness before the mix, one mix line per cue by role, a bed that ducks.
The 28 cues and three beds play as synth patches for now. The patches
measured between -4 and -45 dB (loudest 0.4 s), so `PATCH_TRIM` in
`lib/audio.module.luau` brings each to -12 dB. Ten seconds of race:
bed about -28 dB RMS, events peaking -5 to -1 dB before the -3 dB master trim.

The recordings are open: the cloud container cannot reach archive.org
(Sonniss) or Hugging Face (Freesound mirror), both refused by the network
policy, so the pool and the picking page have to be made elsewhere.

## Not done

- Not yet seen on a real GPU or played by a person.
- Snowfall; animal heads; the Godot HUD's tilted stickers.
