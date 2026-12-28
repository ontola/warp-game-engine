# Credits

- Textures `gravel_ground_01`, `forest_ground_04`, `forest_leaves_04`, `mossy_rock` and
  the sky `kloofendal_38d_partly_cloudy_puresky`: [Poly Haven](https://polyhaven.com), CC0.
- Tree `fir_tree_01` (thinned into three variants, level-of-detail meshes and impostors baked from it): [Poly Haven](https://polyhaven.com), CC0.
- Ground textures `forest_leaves_02`, `forrest_ground_03`, `grass_ground` and the models `fern_02`, `rock_moss_set_01`, `tree_stump_01`: [Poly Haven](https://polyhaven.com), CC0.
- Textures `rock_face_03`, `stone_wall_04` and the `gravel_ground_01` height map: [Poly Haven](https://polyhaven.com), CC0.
- Fonts Barlow and Barlow Condensed: The Barlow Project Authors, SIL Open Font License (assets/licenses/OFL-BarlowCondensed.txt, same licence for both).
- Cars, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), wheels split into separate parts, merged per material and textures converted to WebP in Blender:
  - "Asti Stradale '89" by [Daniel Zhabotinsky](https://sketchfab.com/DanielZhabotinsky): https://sketchfab.com/3d-models/97b15b067111443ebe05840137b49c65
  - "Placeholder MV6 '83" by [Daniel Zhabotinsky](https://sketchfab.com/DanielZhabotinsky): https://sketchfab.com/3d-models/placeholder-mv6-83-low-poly-model-d78bdfc34e024ac7926853f9ae863190
  - "Generic Toyama XR Sedan" by [mk2design](https://sketchfab.com/mk2design): https://sketchfab.com/3d-models/generic-toyama-xr-sedan-a161542c38ac44fca3b1c283f6d986bb

- Pine crown geometry and foliage textures: **Pine Tree** by
  [evolveduk](https://sketchfab.com/evolveduk),
  [source model](https://sketchfab.com/3d-models/pine-tree-d45218a3fab349e5b1de040f29e7b6f9),
  licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
  Obtained from GamesNotDeveloped/godot-forest-demo at commit
  `623212ffeb4efbf4c95323a4a6a57e726be4f6e9`. Changes: local textures capped at
  1024 pixels; node transforms baked; foliage isolated; three fixed crown
  rotations/radial fits to Sideways tree dimensions; normals transformed and
  UV-aligned tangents generated. No endorsement by the author is implied.
  Retained trunks/dead branches remain **Poly Haven fir_tree_01 (CC0)** and keep
  the existing Poly Haven credit. Exact inputs and reproduction instructions:
  `tools/pine_crown_data/manifest.json` and `README.md`.

- Photographed grass clump diffuse/alpha atlas: [Grass Medium 01](https://polyhaven.com/a/grass_medium_01),
  Poly Haven, CC0. Rico Cilliers (modeling), Rob Tuytel (photography). Original
  2K textures sampled on authored crossing cards; see `assets/licenses/grass-medium-01-cc0.txt`.

## Engine sound: Glasspack

The car engines are computed by [Glasspack](https://github.com/bandits-sf/glasspack), used under the MIT licence:

```text
MIT License

Copyright (c) 2026 Nathan Spady

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
