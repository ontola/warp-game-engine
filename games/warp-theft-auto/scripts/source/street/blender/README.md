# Street props from Blender recipes

The hydrant and the bench are Python recipes for Blender 5.3 used as a
module (`pip install bpy`, Python 3.13). Blender is an offline tool here:
only its output is used. One recipe builds every detail level from a
`detail` knob (0 finest), and procedural shader materials (painted iron with
chips, rust streaks and grime; weathered wood) are baked onto each level's
own UVs as base colour, ORM and tangent normal maps (`propkit.py`).

```sh
python3 hydrant.py OUT      # OUT/hydrant_lod0.glb .. lod2, about 40 s on a CPU
python3 bench.py OUT
cargo run --release -p assets --example lod_gate -- OUT/bench_lod0.glb OUT/bench_lod1.glb OUT/bench_lod2.glb --out GATE
```

`lod_gate` compares neighbouring levels in pixels and writes `GATE/lods.json`:
copy level 0 to `assets/street/NAME.glb`, the usable levels beside it, and
the manifest as `NAME.lods.json`. The `warp` runtime then draws the level
each prop's size on screen calls for. The hydrant's level 1 does not pass
the gate yet (its edges shade differently), so the game ships its level 0
only and leaves the rest to cluster LOD.

The exporter marks every material `warpPreserveShading`: without it cluster
LOD collapses UV seams and the baked textures smear at a distance.
