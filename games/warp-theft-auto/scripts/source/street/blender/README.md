# Street props from Blender recipes

Every street prop (hydrant, bench, bollard, parking meter, litter bin,
newspaper box, stop sign, traffic signal, bus shelter) is a Python recipe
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
   Printed graphics (the stop sign's legend, the news box's masthead and
   front page, the shelter's stop name, the push-button plate) are drawn
   with PIL in `labels.py` and put on label quads that exist in the bake
   source only, 1 mm proud of the surface, so every level carries them in
   its texture and none relies on geometry that cluster LOD would drop.
   `uv_hero` gives such a face most of the texture by projecting it into a
   strip of its own. Glass (the news box window, the shelter panes) is a
   separate see-through glTF material that is never baked. Labels use the
   DejaVu and Liberation fonts (Debian `fonts-dejavu-core`,
   `fonts-liberation`).
3. **Compare with the photo.** `view_model MODEL.glb --yaw Y --pitch P --fov
   20 --width 900 --height 900` renders the model in Warp at the photo's
   angle (`compare.py` in this folder crops both and puts them side by side,
   optionally zoomed into part of the model); put it beside the photo crop and fix what differs (proportions,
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
| newsbox | Newspaper Vending Boxes in New York City.jpg | CC BY-SA 3.0 |
| newsbox | The Hill vending box DC.jpg | CC0 |
| stop | All Way Stop sign in Perry Florida.jpg | CC BY-SA 4.0 |
| stop | StopSignArabellaBarnMay2007.jpg | CC BY-SA 3.0 |
| signal | Yellow traffic signal (9722336142).jpg | CC BY-SA 2.0 |
| shelter | Shattered glass pane at Reisterstown Metro station bus shelter, Baltimore MD.jpg | CC0 |
| shelter | Bus Shelter-1120114, Wainuiomata, Wellington, New Zealand.jpg | CC0 |

The breakable props (`cone`, `barrier`, `jersey` red and white, `box`,
`crate` empty and with oranges or apples, `wheelie`, `cafe` table and
chair) were built from standard sizes in one round, without a photo
comparison yet. Their detail manifests use 96 px and 40 px until
`lod_gate` has measured them. `propkit.bake_levels` is their shared main.

The photos are only looked at while modelling; none of their pixels are in
the models or this repository.
