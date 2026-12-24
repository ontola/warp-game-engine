# What rendering costs

From the whole frame down to one step inside a shader. All of it runs
without a window.

```sh
cargo run --release -p warp -- costs games/NAME --size 2560x1440
cargo run --release -p warp -- costs games/NAME --ticks 600 --cmd "lua ..." --samples 50 --json costs.json
```

It plays the game idle to a moment (`--ticks`, after `--cmd`), then measures
that standing scene and prints two tables: milliseconds per pass, and for
every shading pass what each step in it adds. An example of the second, with
made-up numbers:

```
inside shade                             ms    up to   share
  visibility and depth reads           0.10     0.10      5%
  triangle and normal                  0.20     0.30     10%
  material and textures                0.60     0.90     30%
  sun shadow                           0.40     1.30     20%
  ...
  fog                                  0.10     2.00      5%
```

Use a real GPU: on lavapipe (`KERN_ADAPTER=software`) it runs, and its times
mean nothing.

## The ways in

| You have | Use |
| --- | --- |
| A Luau game | `warp costs`, above |
| A scene that takes steps to reach | A `{"costs": 50}` step in a [script](building-and-running.md#scripted-playtests) (`warp script`, `growing-guns script`, `spaceracer --script`): JSON on the step's line, the tables on stderr |
| A Rust game with its own runner | `app::costs::measure(&mut headless, &mut game, 50)` |
| A host that draws its own frames (a headset) | `Renderer::set_shade_stages(2)`, then every drained sample into an `app::costs::Collector` |
| A running game, as an AI | The MCP tool `render_costs` ([live control](live-control.md#tools)): the same tables as text, measured while the game goes on. For a comparison before and after a change use `warp costs`, whose scene stands still |
| A loop of your own that keeps playing | `app::costs::Run`, one `step` per drawn frame |
| A running game, as a player | F3, then Shift+F3 to depth 4 ([stats overlay](stats-overlay.md)) |

## How a step is timed

A shading kernel can stop after a step (`SHADE_PROBE` in `shade.wgsl`; the
steps of each kernel are listed in `render/src/shade_stages.rs`). In a
measured frame one such cut-off kernel runs right before the pass it was cut
from, on the same pixels and bindings, with its own pair of timestamps. The
real pass then writes every pixel the short one wrote, so the picture is the
same bit for bit. The steps take turns; a step's cost is its median less the
median of the step before it.

- The full pass, its terrain class (`shade terrain`), the kernels of the full
  split and the compact pass each have their own steps. The low tier, the
  portable renderer, `KERN_SPLIT_SHADE` and a browser have none.
- The extra run is in none of the frame's totals. It does cost its frame up
  to one shading pass. `costs` measures in every other frame and takes the
  passes' own times from the frames between.
- The kernels compile on threads, about ten per shading pass, while frames
  go on. The first time on a machine that can take minutes.

## Reading it

- A step also pays for what it does to the whole kernel: more registers
  means fewer pixels at once, so removing a step can save more or less than
  its row says. Measure the change itself before you count on it.
- A compiler drops what a cut-off kernel does not use. Work prepared early
  and used late is counted where it is used.
- Below zero is noise, and is shown as it is. Take more `--samples`.
- The scene stands still: cached sun maps and other work that only follows
  change shows its resting cost.
- "Material and textures" is one step. To see the albedo texture apart, use
  the compact pass (`KERN_COMPACT_SHADE=1`), which has it as a step.

## Adding a step

Add `if SHADE_PROBE == N { textureStore(...); return; }` to `shade.wgsl` with
a new N, its row to the kernel's list in `shade_stages.rs`, and its number to
the comment above `SHADE_PROBE`.
