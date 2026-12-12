# Spellstorm character and route art

Run from the Warp workspace root. These commands render offscreen with seed 7.
Set `SPELLSTORM_NO_HUD=1` for clean images. The default uses the full surface
shader. Set `SPELLSTORM_LITE=1` to check the reduced shading path too.

```sh
cargo build --locked -p spellstorm-app
target/debug/spellstorm shot --portrait --humans 1 --bots 0 --ticks 42 --out wizard.png
SPELLSTORM_ZOOM=0.72 target/debug/spellstorm shot --biome 2 --at 15 --humans 1 --bots 0 --ticks 15 --out crossing.png
target/debug/spellstorm shot --biome 0 --skip --humans 1 --bots 0 --ticks 30 --out gate.png
```

The portrait camera follows the first wizard's heading and is only enabled by
`shot --portrait`. For movement checks use `--bots 1` and replace `--out`
and its filename with `--out-dir frames --from 90 --every 2 --count 30`.

## Character joints

The wizard in `app/assets/kits` has upper arms and forearms in body space.
The rest sleeves point down and each spans 0.25 m. The hands follow the
existing simulated grips. Knees are children of the thighs. The hood follows
the hat node. Cloth weave IDs select seat colours in `view::wizard_cloth`.
The named transforms also drive the fallen pose in `ragdoll.rs`.

Humanoids with motion clips use `rig.rs`. Bat wings, hound legs and shambler
legs use model-space pivots in `anim.rs`. Check the moving mesh centres when
changing those kits.

## Route geometry and shading

`scenery.rs` builds the arch at `Level::gate_at`, and the island deck from
cross sections perpendicular to the route. Neighbouring boards share a
cross section before applying joint clearance. The post pairs and kerbs come
from `Level::deco`. This geometry is visual only. The simulation owns the
route width, shore, collision and exit position.

Floor chunks in `view.rs` and `surface.wgsl` share an auxiliary buffer layout.
After the level offset and three counts come four floats per path segment,
four per island and three per plaza. Keep the chunk margins at least as wide
as the shader's apron. The masonry flag at stone offset 10 applies only to
built wall blocks. Deck grain uses metre UVs with the first axis along the
board.
