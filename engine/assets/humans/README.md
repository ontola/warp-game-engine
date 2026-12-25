# Warp Humans close character sources

The reference body, fitting data and textures derive from MakeHuman hm08 and
the MakeHuman system asset pack, released under CC0. The source copyrights
identify Data Collection AB, Joel Palmius and Jonas Hauquier.

- [hm08 mesh, deformation targets and skinning weights](https://github.com/makehumancommunity/makehuman/tree/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data)
- [MakeHuman system pack, asset list and licences](https://static.makehumancommunity.org/assets/assetpacks/makehuman_system_assets.html)

The cooker uses base.obj, default.mhskel, default_weights.mhw and the targets listed in
`engine/tools/cook-humans.py`. Place the weight and target files together.
Extract male_casualsuit01 (pullover), male_casualsuit06 (short sleeves),
male_casualsuit05 (jacket), shoes02, eyebrow001, short01, afro01 and the
three listed skin materials into the system pack's original directory layout.
The cooker fits clothing and groom vertices from the mhclo barycentric bindings
and transfers their skin weights and facial displacements from the same body.

```sh
python engine/tools/cook-humans.py base.obj source-files/ system-pack/ engine/assets/humans/
```

The neutral eyelids use the six paired MakeHuman targets in
`makehuman/data/targets/eyes/{l,r}-eye-height{1,2,3}-decr.target`. Keep
them beside the face targets when cooking.

`person.bin` starts with the magic `WH04` and seven little-endian u32 counts
(vertices, indices, four identity morph counts and a lid closure count). Each 22-byte vertex holds
position and normal (six i16), UV (two u16), four cumulative limb weights
(four u8), the material (u8) and the total weight of the skull and its child joints (u8). The u16 triangle indices follow the vertices.
Each morph then lists only changed vertices as a u16 index and three signed
i8 displacements. The four identity fields use a range of 0.055 body heights. The lid closure uses 0.012 and occupies the spare fourth components of the first three GPU morph attributes. The cooker uses the pinned `targets/expression/units/caucasian/eye-{left,right}-closure.target` pair for the shared lid motion. The four identity fields store deviations from the mean of four eye-aligned adult reference heads from `targets/macrodetails`. Both renderers blend them with nonnegative weights summing to one. The head weight occupies the fourth morph attribute’s spare component on the GPU. The cooker grows tapered hairline triangles and a recessed crown from the fitted groom outline. The coiled style uses that envelope and a tileable procedural curl pattern in the original atlas slot. The facial sheen mask occupies the existing skin tiles’ alpha.

The material also selects wardrobe visibility. Its low five bits select the surface. Bits five through seven select the outfits that expose the triangle, with zero shared by all. The short-sleeved and jacket outfits share their trousers. The cooker stores the three neutral cloth maps in the RGB channels of one existing atlas tile. Its alpha contains digits and six wordmarks. The renderer combines digits into shirt numbers. Rebuilding the prints uses Pillow 10.1 or newer.

`person-reduced.bin` holds two shorter triangle lists over the same vertices for people who are not close: a SHA-256 of what they were made from (a test compares it), two little-endian u32 index counts, then the u16 indices. Write it again after cooking `person.bin`, with `cargo test -p render --lib write_reduced_bodies -- --ignored`.

`strand-guides.bin` contains three 64-column, 16-row fitted surfaces, ordered short, bob and coiled. Columns wrap around the head. The short and coiled fields run from hairline to crown. The bob uses two layers of eight points per column, ordered from scalp root to tip. Each half of the bob occupies 32 columns from forehead to nape. Its roots and their four deformation deltas are barycentric samples on the body triangles. An inset interpolated sheet carries the distant silhouette and the longitudinal density texture in groom tile 4. Each 24-byte sample has a position relative to (0, 0.9, 0), in four signed 16-bit components at a range of 0.25 body heights. Four signed 8-bit vectors then give the identity deltas at the body's 0.055 range. The fourth component of each vector is padding. Strand positions, widths and free-tip motion are evaluated from vertex IDs on the GPU.

`face-shapes.bin` holds MakeHuman's sculpted face targets (`targets/head`,
`forehead`, `eyebrows`, `eyes`, `nose`, `cheek`, `mouth`, `chin`, `neck`,
`ears` and `asym`; CC0, the same authors), for close-up faces only:

```sh
python engine/tools/cook-face-shapes.py base.obj targets/ engine/assets/humans/
```

It starts with the magic `WF01` and a u32 count. Each shape has its name (a
length byte and ASCII) and two ends, at -1 and at 1: the largest displacement
in body heights (f32), a u16 count, and per moved vertex of `person.bin` a u16
index and three signed bytes. Run it again whenever `person.bin` is cooked. The
targets used here came from the `anny` 0.6.2 package on PyPI, which ships them
unchanged with their CC0 licence.
