# Street props from Blender recipes

The hydrant, bench, bollard, parking meter and litter bin are Python recipes
for Blender 5.3 used as a module (`pip install bpy`, Python 3.13). Blender is
an offline tool here: only its output is used. They are the proof of concept
for an AI-driven prop pipeline: a model writes and revises the recipes, and
three checks tell it, without a person, whether the result is right.

## The loop

1. **Reference.** Each recipe names a freely licensed photo on Wikimedia
   Commons (see the table). Dimensions are read off the photo and scaled to a
   known real size.
2. **Recipe.** One script builds every detail level from a `detail` knob
   (0 finest). `propkit.py` has the shared parts: lathes along any axis, swept
   round bars (`tube`), scrolls, rounded boxes, plain and procedural
   materials. Materials are shader-node recipes (painted metal with edge wear
   measured in world units by a Bevel node, rust in chips, grime near the
   ground; weathered wood) baked from level 0 onto each level's own UVs as
   base colour, ORM and tangent normal maps. Small relief (the bollard's
   crosses, the bin's bars on level 2) is geometry on level 0 only and
   reaches the coarser levels through those maps.
3. **Compare with the photo.** `view_model MODEL.glb --yaw Y --pitch P --fov
   20 --width 900 --height 900` renders the model in Warp at the photo's
   angle; put it beside the photo crop and fix what differs (proportions,
   missing parts, colour). Two or three rounds per prop.
4. **Gate the levels.** `lod_gate lod0.glb lod1.glb lod2.glb --out GATE`
   compares neighbouring levels in pixels and writes `GATE/lods.json`. Copy
   level 0 to `assets/street/NAME.glb`, the usable levels beside it, and the
   manifest as `NAME.lods.json`; the `warp` runtime then draws the level each
   prop's size on screen calls for.

```sh
python3 hydrant.py OUT      # OUT/hydrant_lod0.glb .. lod2, 20-50 s on a CPU
cargo run --release -p assets --example lod_gate -- OUT/hydrant_lod0.glb OUT/hydrant_lod1.glb OUT/hydrant_lod2.glb --out GATE
```

The exporter marks every material `warpPreserveShading`: without it cluster
LOD collapses UV seams and the baked textures smear at a distance.

## References (Wikimedia Commons)

| Prop | Photo | Licence |
| --- | --- | --- |
| hydrant | Downtown Charlottesville fire hydrant 1.jpg | CC BY-SA 2.5 |
| bench | Bratislava Relaxing Park Bench 01.jpg | CC BY-SA 4.0 |
| bollard | Amsterdammertje.jpg | CC BY-SA 3.0 |
| meter | Parking meter 3.jpg | CC0 |
| bin | Trash can, Oak & Dante Streets, New Orleans March 2026.jpg | CC BY-SA 4.0 |

The photos are only looked at while modelling; none of their pixels are in
the models or this repository.
