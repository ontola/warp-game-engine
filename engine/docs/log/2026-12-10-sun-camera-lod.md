# Sun shadow casters follow the camera's LOD (10 December 2026)

Joep, Sideways on the Mancave (F4 shots `distant-shadows-lighter` and
`triangle-shadows`, build e9302f49):

1. Tree shadows from about 10 m out let more light through than close ones
   and darken as you drive up to them: pop-in.
2. A steep embankment 5 to 15 m away is shaded in regular triangles.

## Cause

The near sun map (24 m half extent, 2.3 cm texels) and its outer levels
(48, 96, 192 m) select cluster LOD by their own texel size:
`lod_pixels` texels. Each level's texel is twice the previous one, so a
caster's allowed error doubles at every hand-over while the camera's own
error grows only with distance. Past the first level's full-weight core
(~11 m) the sun copy of a card tree is about 2x coarser than what the camera
draws, and coarser spray cards cover less (frame.rs already notes that crown
shadows thin out visibly at 2x). That is the lighter far shadow, and the
darkening as each tree crosses into a finer level.

Terrain has the same mismatch the other way round: at 10 m the camera draws
the slope at ~1.2 cm error (4K view, 2 px), the near map at 4.7 cm. Where
the coarse sun copy lies above the visible surface it shades it, one coarse
triangle at a time. The doc in `sun-shadow-diagnostics.md` names this
"CLOD mismatch".

## Change

`Lighting::sun_camera_lod` (F, 0 = off; `KERN_SUN_CAMERA_LOD=F`): every near
level gets its view's camera in `lod_cams` and `lod.y = -F`. In `cull.wgsl`
`projected_for` then

- for any caster: `max(texel error, F x camera pixel error there)`, so a
  caster is never coarser in the sun map than on screen;
- for TERRAIN and ROAD clusters: exactly the camera's projection, so the
  sun map holds the same surface cut the camera shades.

`coarse_stop` takes the finest scale any of the member's clusters can reach,
so the early stop stays conservative. Only the near levels use it; the shared
map is unchanged (its receivers sample 3 m up the sun ray). Sideways sets 1
(F2 Lighting: "Shadow detail follows camera"), other games keep 0.

Cost: more caster triangles in the near levels only, where the camera pixel
is finer than the level's texel. In the triangle-shadow F4 the near levels
together took ~0.12 ms of 2.9 ms sun raster (the shared map dominates), so
the budget impact should be small; measure on the Mancave at 2 views.

Not verified on a GPU from the cloud; Joep A/Bs it live with the F2 switch.
