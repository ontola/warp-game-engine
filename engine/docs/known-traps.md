# Known traps

Things that cost earlier sessions time, by symptom. Search this page for the
error or for what you see. Add a row when you lose time on something the next
session will hit too; remove it when the cause is fixed.

## Red CI

| Symptom | Cause and fix |
| --- | --- |
| `the_repo_copy_of_hello_warp_is_the_starter` | `types.d.luau` (and the rest of the starter) lives in `engine/crates/warp/starter` and in `games/hello-warp`, and must be equal. `python3 engine/tools/preflight.py --fix` copies it. |
| `test_override_registry_matches_renderer...` | A shader was added to or removed from `BUILT_IN` in `render/src/shaders.rs`, but not from `SHADER_OVERRIDE_NAMES` in `engine/tools/run-frame-scenario.py`. `preflight.py --fix` does it. |
| `could not compile render (example ...)`, `missing field`, `cannot find type` | A public struct or import changed and an example was not updated. `cargo check --locked -p render --all-targets`. Also check `sideways-web`, which includes Sideways' app sources by path. |
| Passes on your branch, fails in CI | CI tests the merge with `main`. Merge `origin/main` and run it again. |
| A Collateral Damage test is red once and green on a re-run | Tests with `fresh: true` draw their seed from the clock, so every run plays another city. It is not a flake: some cities show a real bug. Make `fresh_seed` in `warp/src/game.rs` return a number from an environment variable for a moment and run seeds 1 to 60. |
| The same test is red on `main` | Not yours, but it blocks everyone: fix main first. |
| `theft_auto_architecture`, `theft_auto_ruins`, `theft_auto_interiors` fail on a count | Collateral Damage's entity budget. The tests need about 300 free entities with four interiors open. Raise `max_entities` in its `game.toml` (with the reason) and the test's peak. |
| `no_mixed_operators_in_any_shader` | WGSL such as `a * b ^ c * d` needs parentheses. naga accepts it, no browser does. |
| Exhaustive `match` error in `tests/theft_auto_flight.rs` | A new `HudItem` variant needs an arm there. |
| `frame::split_unlit_tests` fail together, pass alone | They share process-wide state: run with `--ignored --test-threads=1`. |
| Tests that count vertices fail after a finer human mesh | Measure area, not count. After changing the human mesh also run `cargo test -p growing-guns-app --lib shape::`. |

## Luau games

| Symptom | Cause and fix |
| --- | --- |
| `warp check` or a state dump eats all memory | A table in `state` refers back to itself. `state` is written out as a tree: store ids, not table references. |
| `state` is nil inside a module | Each module has its own environment. Pass what it needs as an argument. |
| "destructed callback", or `require` fails at runtime | Call `require` while the module loads, not in a hook. Call `game.phone()` from `init` on, not at load. |
| No `coroutine`, clock, files or `math.random` | The sandbox leaves them out. Spread work over ticks with a queue of closures, use `random`. |
| A step budget error | `steps` in `game.toml` is per hook call. Spread the work, or [move the loop to Rust](luau-or-rust.md). |
| A stall in play when something new appears | A shape and look seen for the first time rebuilds the renderer. `world.warm` it in `init`, and do not call `world.mesh` for things that spawn during play. |
| "degenerate mesh triangle", "geometry budget exceeded" | `world.mesh` refuses zero-area triangles and more than 65,536 vertices per mesh. Drop such triangles, split the mesh. |
| Colours or weights packed in mesh `uv` come out scrambled | Simplified levels merge vertices. Make the mesh with `reshape`, which keeps every vertex, and keep packed values small: about 16 bits survive. |
| A `reshape` mesh gives an error or is culled | Every vertex must stay within the `reshape` radius. |
| A generated mesh is invisible or shaded inside out | Triangles must wind counter-clockwise seen from outside. |
| A child entity ignores its parent's `size` | Parenting carries position and rotation, not size. |
| `sound.play` rejects `volume` | The option is `db`. |
| HUD text shows through a panel drawn later | Within a layer, text is drawn over all boxes. Skip the text under the panel. Tilted text does keep its order. |
| The picture turns very dark after `light.set` | `exposure_min`, `exposure_max`, `exposure_bias` and `adapt_speed` turn automatic exposure on. For a fixed look set only `exposure`. |
| Many explosions become one grey cloud | Close ones merge. Use one per event, or `{merge = false, smoke = 0.3}` as fourth argument. |
| `humans.set` rejects a key | Options tables refuse unknown keys. The list is in `types.d.luau`. |
| A human looks frozen in a pose in tests | `humans.tick` does not run in `LuaGame` tests. Check poses in a render with `humans.joint`. |
| Distant instanced people go nearly black when they face away from the sun | A far body part has too few vertices for its own normals. `humans.wgsl` gives the far bin a rounded normal towards the camera; keep that in any new far shape. |
| Thin painted stripes on a road vanish in patches at a distance | Raised boxes a few millimetres high are dropped or z-fight. One sheet over a whole town hides what lies 2 cm above it at some zooms too: depth across a triangle of a kilometre is not that exact. Draw paint as flat quads in their own mesh, 2 cm over tiles no longer than a street, or better in the place of the asphalt (`streets` and `markings` in `games/rotorwash/app/src/city.rs`). |
| `plants.grow` for hundreds of trees is too heavy | Place card trees (`games/sideways/assets/trees/cards`) as entities; Downhill Rush and `tools/tree_forms.py` show how. |
| A phone never sees an error it was sent | A `phone_message` that sends an error must return before it publishes the normal page. |

## Rendering

| Symptom | Cause and fix |
| --- | --- |
| A headless picture is blurred or shadows look stale | Only capture steps draw. Put `{"bench": 10}` before `capture`. |
| Buffer binding error on lavapipe, a phone or in a browser | One storage binding is at most 128 MB there. Share geometry between paint variants (`World::shared_geometry`) and make models smaller. |
| Segmentation fault in lavapipe's shader code when Chopper Duo's town is drawn for a second frame (`--do "… frames 2"`) | Only with voxel trees. Draw it with the headset's settings: `KERN_FOREST_CARDS=1 KERN_COMPACT_SHADE=1 KERN_FOOTPRINT_LOD=1`. |
| Rock and slopes look smeared along one direction in a lavapipe picture | Software anisotropic filtering, not the material: the same view on a real GPU is sharp. Judge texture detail on a GPU. |
| Fine in one view, wrong or a panic with several | Set one lighting focus per view (`set_lighting_focus`). |
| A baked model smears or turns black at a distance | Cluster LOD collapsed its UV seams. Set the glTF material extra `warpPreserveShading`, and write `NAME.lods.json` for authored levels. |
| A model built from hundreds of loose shapes stays dear from any distance ("remaining raster" high in views with many of them) | Every part keeps at least one cluster at every detail level. Join the shapes per material (`render::primitives::joined`); where flat shapes must not vanish (windows in a wall), give it an authored far version with `ClusterMesh::build_near_and_far`. |
| Raised letters or trim vanish at a distance | Details of about 2 pixels are within the LOD error. Put them in a texture. |
| Terrain differs between CPU and GPU | `render/src/terrain_field.rs` and `shaders/terrain_field.wgsl` must stay line for line identical, and so must `forest_field.rs` and `.wgsl` ([terrain](terrain.md)). Check one shot at a time; the full suite reports false mismatches. |
| Forest edges differ per device | `x / 0` in the terrain fade is not portable WGSL. Sample the terrain at a cut above 0. |
| GI or transmittance goes black over terrain | Keep heightfield heights at the -1e9 sentinel for procedural terrain. |
| A switch changes nothing in a comparison | The scene fell back to another kernel or tier. `KERN_PIPELINE_LOG=FILE` lists what was compiled. |
| A surface works on a PC, not on the low tier | The low tier compiles only surfaces that avoid the shared noise and wave functions. Test with `WARP_GRAPHICS=minimum`. |
| The ground is coloured stripes on a phone, Quest or with `KERN_FORWARD=1` | The surface unpacks numbers from an interpolated uv. Unpack them in `game_corner` ([materials.md](materials.md#numbers-packed-into-uvs)). |
| The Android host's log says `encode` takes 16 ms or more | That figure includes waiting for the GPU. Read `cpu_ms` and `gpu_ms` in the `BENCH` line (`bench=1`) before blaming the CPU. |
| A game surface is fast on a PC and halves a phone's frame rate | `SURFACE_LOW_DETAIL` inside `warp_fbm` only cuts octaves. Give the low tier its own path that shares a few look-ups between materials (Downhill Rush, `dr_blend_low`). |
| Conifers look like ivy or maple up close or half a screen away | Loose needles in an alpha-tested card close into solid patches in the smaller mips. Draw boughs as twigs with gaps several needles wide: `games/hidden-armies/tools/sculpt/spruce.py`. |
| Giant trees turn into round blobs | The GPU forest is tuned for trees of 10 to 15 m. Use card trees for much larger ones. |
| A face looks wrong in one picture | Test six light directions, from 1.5 m with a narrow lens. Skin colours are albedo: fair is about `#cb9579`. |

## Browser

| Symptom | Cause and fix |
| --- | --- |
| "divide by zero" when Luau runs in a worker | Call `script::web::init()` first in that worker. |
| The room freezes while a game loads | A long CPU build on the page's only thread. See [heavy builds beside the room](browser.md#heavy-builds-beside-the-room). It reproduces natively, so profile there. |
| `DXGI_ERROR_DEVICE_HUNG` in `browser:sideways` or "Sideways driving" of the GPU checks on Mancave | Not your commit as far as we know: the same bundle hangs by day and passes at night. Look at `card-games.csv` and `card-sideways.csv` in the job's artifact, and read [the search so far](log/2026-12-26-sideways-gpu-hang.md) before you compare versions. |
| "memory access out of bounds" (Firefox: "index out of bounds") while a game loads, often inside naga | The stack is full: `build-web.py` gives the page 4 MB (`stack-size`), and a value moved through an `async fn` costs its size in every caller. `Error.stackTraceLimit = 300` shows the whole chain; look for the functions that hold a `Renderer` or a game by value and box it there. |
| Minutes per frame in Chromium in the container | SwiftShader is that slow for Sideways. Check that game on a real GPU. |

## Tools and downloads

| Symptom | Cause and fix |
| --- | --- |
| One frame of about 250 ms every five minutes on Mancave, one of 50 ms a second before it, in any game | The TV. Without input Windows turns the screen off after 300 s, the TV drops off its cable, and setting it up again blocks the queue. `app::awake::keep_screen_on` holds it on; `run_headless` and Chopper Duo's headset runs call it, a benchmark with its own loop should too. |
| Single frames of 0.1 to 8 s on Mancave, in the middle of play or a benchmark, mostly inside `queue.submit` | Another session compiles: `rustc` takes all 24 threads and the game's thread does not get its turn. `app::awake::go_first` puts the game before ordinary programs (Chopper Duo's headset runs call it). Do not trust numbers measured during a build, and do not compile while somebody plays. |
| A loading screen stutters (30 to 260 ms) while another thread builds the scene or renderer | wgpu keeps uploads until the next submit, whichever thread makes it: the loading screen's frame carries hundreds of MB. Upload in pieces with `Gpu::write_pieces` or call `Gpu::settle` every `Gpu::PIECE`. And the builders take every processor: `app::awake::go_first` on the frame thread. |
| A red test looks green | A pipe hid the exit code. `set -o pipefail`. |
| Wikimedia answers 429 | Wait about 30 s between searches, and use the standard thumbnail widths. |
| Innerscene models arrive as a dummy file | It blocks bulk downloads after about 14. Ask a person to download more; do not work around it. |
| A mountain or hill model has a black rim along its crests | Its material is two-sided, so the engine turns the smooth normal over where it points away from the eye. Export land single-sided (`use_backface_culling`), and in `surface.wgsl` keep the normal facing the eye (`ha_mountain`). |
| A Blender bake leaves holes or black faces | Update normals before triangulating (`bm.normal_update()`), and keep source surfaces slightly proud of the low-poly face. |
| A whole crowd of Warp Humans turns darker or lighter in one frame while the camera zooms in | Everybody changed to a finer body at the same size on screen, and the coarse one was lit differently. Light every body as an upright one, and give each person a threshold of their own (`own` in `humans.wgsl`). |
