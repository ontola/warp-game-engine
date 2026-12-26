fn material_kind(m: Material) -> i32 {
    return select(-1, -2 - source_layer(m.layer), (m.flags & 32768u) != 0u && (m.flags & 2u) == 0u);
}
fn styled_light(kind: i32, flags: u32, p: vec3<f32>, n: vec3<f32>, base: vec3<f32>, rad: vec3<f32>, shadow: f32) -> StyledLight {
    return game_lighting(LightingSample(kind, flags, p, n, base, rad, light.sun_dir.xyz, light.sun_dir.w, shadow, light.anim.x));
}
// Untagged sky and ordinary passes already write alpha 1. Half floats
// represent integers through 2048 exactly. The finish restores reflection coverage.
fn style_alpha(tag: u32) -> f32 {
    return select(1.0, 1.0 + f32(min(tag, 2047u)), WRITE_STYLE_TAGS);
}
// Deferred shading from the visibility buffer: per pixel, find the
// triangle, intersect the view ray with it for exact barycentrics, and
// light the surface in physical units (lux, cd/m2). Output is linear HDR.

struct Cluster {
    cull: vec4<f32>,
    parent: vec4<f32>,
    own: vec4<f32>,
    parent_error: f32,
    own_error: f32,
    first_tri: u32,
    tri_count: u32,
    first_vert: u32,
    material: u32,
    depth: u32,
    pad: u32,
};

struct Instance {
    r0: vec4<f32>,
    r1: vec4<f32>,
    r2: vec4<f32>,
    sphere: vec4<f32>,
    first_cluster: u32,
    cluster_count: u32,
    scale: f32,
    flags: u32,
};

struct Material {
    tint: vec3<f32>,
    layer: i32,
    roughness: f32,
    flags: u32,
    scale: f32,
    metal: f32,
};

// Cluster geometry in one buffer (topology.rs): vertices from word 0, then
// cluster vertex indices and triangles from scene table vec4 1.z and 1.w.
@group(0) @binding(0) var<storage, read> topology: array<u32>;
fn vertex_f32(i: u32) -> f32 { return bitcast<f32>(topology[i]); }
fn cluster_vert(i: u32) -> u32 { return topology[scene_tables[1].z + i]; }
fn tri_word(i: u32) -> u32 { return topology[scene_tables[1].w + i]; }
@group(0) @binding(3) var<storage, read> clusters: array<Cluster>;
@group(0) @binding(4) var<storage, read> instances: array<Instance>;

// Address/deformation composition is shared in virtual_member.wgsl.
fn instance_at(id: u32) -> Instance {
    if (id & VIRTUAL_MEMBER) == 0u { return instances[id]; }
    let owner = instances[member_owner(id)];
    return compose_member(owner, instances[member_template(owner,id)]);
}
// Read-only scene tables in one buffer (scene_tables.rs): vec4 0 holds where
// the materials, car materials and solid occluders start (in vec4s), vec4 1.x
// where the aux words start.
@group(0) @binding(5) var<storage, read> scene_tables: array<vec4<u32>>;
fn material(i: u32) -> Material {
    let at = scene_tables[0].x + 2u * i;
    let a = scene_tables[at];
    let b = scene_tables[at + 1u];
    return Material(bitcast<vec3<f32>>(a.xyz), bitcast<i32>(a.w), bitcast<f32>(b.x), b.y, bitcast<f32>(b.z), bitcast<f32>(b.w));
}
@group(0) @binding(6) var albedo: texture_2d_array<f32>;
@group(0) @binding(7) var samp: sampler;
// Scene aux words (Scene::aux) live after the tables; vec4 1.x is their start,
// 1.y their count.
fn aux_word(i: u32) -> u32 {
    let v = scene_tables[scene_tables[1].x + (i >> 2u)];
    return v[i & 3u];
}
fn aux_len() -> u32 { return scene_tables[1].y; }
@group(0) @binding(9) var normal_tex: texture_2d_array<f32>;

// Material extension in the scene tables from vec4 2.w (material_maps.rs):
// a header (layer maps at, material layers at, their counts), per texture
// layer x: 1 + its material map layer in normal_tex (0: none), y/z: least
// resident albedo/normal LOD while textures stream; per material x: wet,
// snow, moss and porosity as bytes.
fn layer_map(layer: i32) -> vec4<u32> {
    let h = scene_tables[scene_tables[2].w];
    if layer < 0 || u32(layer) >= h.z { return vec4<u32>(0u); }
    return scene_tables[h.x + u32(layer)];
}
fn albedo_lod_floor(layer: i32) -> f32 { return bitcast<f32>(layer_map(layer).y); }
fn normal_lod_floor(layer: i32) -> f32 { return bitcast<f32>(layer_map(layer).z); }
// Scale for texture gradients so a sample never reads below LOD `floor`
// (mips that have not streamed in): measured on the shorter gradient,
// which bounds the LOD anisotropic filtering picks from below.
fn lod_floor_scale(gx: vec2<f32>, gy: vec2<f32>, size: f32, floor: f32) -> f32 {
    if floor <= 0.0 { return 1.0; }
    let minor = max(min(length(gx), length(gy)) * size, 1e-8);
    return exp2(max(floor - log2(minor), 0.0));
}
fn albedo_grad(layer: i32, gx: vec2<f32>, gy: vec2<f32>) -> f32 {
    return lod_floor_scale(gx, gy, f32(textureDimensions(albedo).x), albedo_lod_floor(layer));
}
fn material_weather(i: u32) -> vec4<f32> {
    let h = scene_tables[scene_tables[2].w];
    if i >= h.w { return vec4<f32>(1.0, 1.0, 0.0, 0.5); }
    return unpack4x8unorm(scene_tables[h.y + i].x);
}
// The same for a normal_tex layer of texture layer `layer` (its normal map
// or its material map).
fn normal_grad(layer: i32, gx: vec2<f32>, gy: vec2<f32>) -> f32 {
    return lod_floor_scale(gx, gy, f32(textureDimensions(normal_tex).x), normal_lod_floor(layer));
}
@group(0) @binding(10) var plant_samp: sampler;
// Sparse persistent tyre material data: no geometry, emission or extra lights.
@group(0) @binding(20) var track_atlas: texture_2d<f32>;
@group(0) @binding(21) var track_lookup: texture_2d<i32>;
// One source-geometry sun map shared by every view. Unlike a density field,
// this preserves the open sky immediately above an exposed tree crown.
struct FarSun {
    view_proj: mat4x4<f32>,
    params: vec4<f32>, // world texel, edge blend start, enabled, reserved
};
@group(0) @binding(22) var<uniform> far_sun: FarSun;
@group(0) @binding(23) var far_sun_tex: texture_depth_2d_array;
// Only a material approximation beneath/beyond the actual directional grass
// aggregate, plus opt-in analytic ground-contact AO. Neither is a cast shadow.
struct MeadowSubstrate {
    control: vec4<u32>, // albedo enabled, seed, f32 top-coverage, f32 AO strength
    leaf_base: vec4<f32>, // source linear RGB (height tint included), roughness
    field_bounds: vec4<f32>, // minXZ/maxXZ
    contact: vec4<f32>, // live density, basal radius, fixed anchor, blade reach
};
@group(0) @binding(27) var<uniform> meadow_substrate: MeadowSubstrate;
// Scene::noise, a tiling scalar field for procedural materials (1x1 0.5 without one).
@group(0) @binding(28) var noise_tex: texture_2d<f32>;
// Four small camera-local caches of source-accepted basal occupancy. This is
// a bounded contact model, not a per-blade or long-range shadow map.
@group(0) @binding(29) var<storage,read> meadow_edge_field:array<vec4<f32>>;

@group(1) @binding(0) var<uniform> view: View;
@group(1) @binding(1) var<storage, read> visible: array<vec2<u32>>;
@group(1) @binding(2) var<uniform> light: Light;
@group(1) @binding(3) var vis_tex: texture_2d<u32>;
@group(1) @binding(4) var depth_tex: texture_depth_2d;
@group(1) @binding(5) var shadow_tex: texture_depth_2d;
@group(1) @binding(6) var shadow_samp: sampler_comparison;
@group(1) @binding(7) var sky_tex: texture_2d<f32>;
@group(1) @binding(8) var out_hdr: texture_storage_2d<rgba16float, write>;
@group(1) @binding(10) var heightfield: texture_2d<f32>;
@group(1) @binding(11) var<uniform> gi: Gi;
struct SolidOccluder {
    center: vec4<f32>,
    half_extent: vec4<f32>,
    identity: vec4<u32>,
};
fn solid_occluder(i: u32) -> SolidOccluder {
    let at = scene_tables[0].z + 3u * i;
    return SolidOccluder(bitcast<vec4<f32>>(scene_tables[at]), bitcast<vec4<f32>>(scene_tables[at + 1u]), scene_tables[at + 2u]);
}
// The world terrain hierarchy (terrain_trace.wgsl) and the foliage sun page
// table (foliage_sun_pages.wgsl) are copied into the scene tables; vec4 2.x
// and 2.y are where (scene_tables.rs).
fn terrain_world() -> TerrainWorld {
    let b = scene_tables[2].x;
    return TerrainWorld(bitcast<vec4<f32>>(scene_tables[b]), scene_tables[b + 1u]);
}
fn terrain_level(i: u32) -> vec4<u32> { return scene_tables[scene_tables[2].x + 2u + i]; }
fn terrain_info() -> vec4<u32> { return scene_tables[scene_tables[2].x + 18u]; }
fn terrain_bounds(i: u32) -> vec2<f32> {
    let v = scene_tables[scene_tables[2].x + 19u + (i >> 1u)];
    return bitcast<vec2<f32>>(select(v.xy, v.zw, (i & 1u) == 1u));
}
fn sun_pages_world_to_light() -> mat4x4<f32> {
    let b = scene_tables[2].y;
    return mat4x4<f32>(bitcast<vec4<f32>>(scene_tables[b]), bitcast<vec4<f32>>(scene_tables[b + 1u]),
        bitcast<vec4<f32>>(scene_tables[b + 2u]), bitcast<vec4<f32>>(scene_tables[b + 3u]));
}
fn sun_pages_geometry() -> vec4<f32> { return bitcast<vec4<f32>>(scene_tables[scene_tables[2].y + 4u]); }
fn sun_pages_counts() -> vec4<u32> { return scene_tables[scene_tables[2].y + 5u]; }
fn sun_page_entry(i: u32) -> vec4<i32> { return bitcast<vec4<i32>>(scene_tables[scene_tables[2].y + 6u + i]); }
@group(1) @binding(13) var canopy_tex: texture_3d<f32>;
@group(1) @binding(14) var canopy_sampler: sampler;
@group(1) @binding(15) var near_shadow_tex: texture_depth_2d_array;
// The shade pass's one read-write buffer (shade_scratch.rs). The texture
// binding budget is already full, so certified meadow source IDs are copied
// into `words` (two words per pixel, rows of row_pairs) and the opaque
// lighting pass reads one owner word per pixel. Sky tiles: `classify` lists
// the 8x8 tiles that need shading from words[tiles_at]; tiles_x/y/z are the
// indirect dispatch.
struct ShadeScratch {
    skipped:atomic<u32>, width:u32, height:u32, row_pairs:u32,
    tiles_x:atomic<u32>, tiles_y:u32, tiles_z:u32, tiles_at:u32,
    padding:array<u32,56>, words:array<u32>,
};
@group(1) @binding(16) var<storage,read_write> shade_scratch:ShadeScratch;
// Scene features, specialised per pipeline. All default to true: every
// shader that includes this file behaves as before. The main shade pipeline
// sets a feature false when its scene cannot use it (Renderer::new), so a
// game without cars, grass, tracks or forests does not compile their code.
override FEATURE_CARS: bool = true;
// Available to game_surface on desktop and compact WebGPU renderers.
override SURFACE_LOW_DETAIL: bool = false;
// Procedural rock and lava surfaces (procedural_surface.wgsl).
override FEATURE_PROCEDURAL: bool = true;
override FEATURE_GRASS: bool = true;
override FEATURE_GRASS_SHADE: bool = true;
override FEATURE_TRACKS: bool = true;
override FEATURE_WORLD_TERRAIN: bool = true;
override FEATURE_FOLIAGE_PAGES: bool = true;
override FEATURE_MEADOW: bool = true;
override FEATURE_TERRAIN: bool = true;
override FEATURE_FOLIAGE: bool = true;
// Sun that reaches a source needle through its own brush, on average. The sun
// maps resolve a voxel crown cell, not the needles of one brush, so source
// brushes went unshaded and read ~1.55x brighter than the same crown as
// voxels, which carry (1-exp(-tau))/tau per cell (Joep, 8 November: near
// crowns pale, darker as trees switch to voxels).
override NEEDLE_BRUSH_OWN: f32 = 0.42;
// Spot and local lights (Renderer::set_headlights, set_local_lights). A frame
// with none uses a pipeline without their loop: fewer registers per pixel.
override FEATURE_LOCAL_LIGHTS: bool = true;
// The indoor irradiance volume. Without one gi.params.w is 0 and the lookup
// returns at once, but its code still costs registers (0.37 ms of land
// shading at the hill view on an M5 Pro).
override FEATURE_IRRADIANCE: bool = true;
// Procedural terrain with region ground colours, and with roads drawn into
// its pixels (shade_features.rs). Without them both lookups return at once,
// but cost registers: about 0.3-0.5 and 0.2 ms of land shading on an M5 Pro.
override FEATURE_FIELD_REGIONS: bool = true;
override FEATURE_FIELD_ROADS: bool = true;
// SKIN and HAIR materials (scene.rs, skin_hair below). Off unless a scene
// has one, so other scenes compile none of it.
override FEATURE_SKIN_HAIR: bool = true;
// Roads, procedural bark and textures projected along the world axes. Each
// costs every pixel of a scene without them registers while it is compiled in.
override FEATURE_ROAD: bool = true;
override FEATURE_BARK: bool = true;
override FEATURE_TRIPLANAR: bool = true;
override SKIP_HIDDEN_MEADOW:bool=false;
var<workgroup> hidden_meadow_count:atomic<u32>;
// Sky tiles: `classify` writes the sky of 8x8 tiles without geometry and
// lists the others; `shade` then runs (indirectly) over listed tiles only,
// so pure sky never occupies the heavy shading kernel.
override SKY_TILES: bool = false;
// Rasterized voxel trees (voxel_forest.rs Stage::Splats): their depth,
// reversed Z, 0 where there is none. A pixel they cover in front of the
// opaque surface is theirs; its composite replaces whatever shade wrote.
override VOXEL_OCCLUSION: bool = false;
@group(1) @binding(18) var voxel_depth: texture_depth_2d;
// Rasterized voxel trees in the scene's own visibility buffer (bit 31 of the
// id, voxel_forest Stage::Splats): their surface, packed by
// voxel_splat_gbuffer, lit here like the leaves they stand for.
override VOXEL_SURFACE: bool = false;
// Voxel pixels in their own small pass (shade_voxels) instead of inside
// the big shade kernel, whose register footprint they would share.
override VOXEL_PASS: bool = false;
// Which pixels this shade pipeline lights (frame.rs): 0 all, 1 only terrain
// (TERRAIN materials, procedural or not: a lean specialisation without cars,
// foliage, grass lighting or procedural rock), 2 everything else (both
// terrain paths compiled out).
// Like the voxel pass: the kernel's size, not its work, set the pace.
override SHADE_CLASS: u32 = 0u;
override SHADE_DIAGNOSTICS: bool = true;
// Stops a shade kernel after a step and stores what it has, to time each step
// (shade_stages.rs names the steps of every kernel and measures them beside
// the running picture; KERN_SHADE_PROBE=N puts one in the picture's place).
// Every step includes the ones before it, 0 is the whole kernel.
// The full pass, in the order it runs: 1 visibility and depth reads, 2
// triangle and normal, 3 material (textures, weathering, wounds, car paint,
// game surfaces), 4 sun shadow, 6 sky visibility, 7 screen-space AO and
// contact rays, 8 sun bounce and reflected visibility, 9 ambient and
// irradiance volume (all of a leaf's or grass blade's light), 10 reflections
// and sun, 5 skin, coat and local lights, 13 emission, styling, flash and
// glow, 0 fog. In the full split each kernel has the steps it holds.
// Not steps: 11 the whole pass with SSAO, contact rays and the irradiance
// volume replaced by constants (what a pass that reads them from a prepass
// would cost), 12 the whole pass without the material's work.
// The simple/compact pass: 1 the visibility and depth reads, 2 triangle and
// normal, 8 material and game surface, 3 sun shadow, 9 albedo texture, 4
// ambient/GI and sun, 5 local lights, 6 the game's light styling, 0 flash,
// glow and fog. Not a step: 7 the whole pass without the albedo texture.
override SHADE_PROBE: u32 = 0u;
// KERN_PHONE_GI=1 (the Android phone host's default): the irradiance volume
// blends its eight probes by distance and facing only, without the DDGI
// reach masks, probe visibility and gradients. 7.6 of the compact pass's
// 20.6 ns a pixel on an Adreno 740 were texture plus this lookup. Light can
// leak through a thin wall where a probe sits behind it.
override GI_PHONE: bool = false;
// Voxel leaves light like the needle brushes they stand for (KERN_VOXEL_LEAF_PARITY,
// 1 default, 0 = before): the brushes' own sub-cell shade (NEEDLE_BRUSH_OWN) on sun
// and sky, and sky visibility read at the surface as for a mesh needle.
override VOXEL_LEAF_PARITY: f32 = 1.0;
const VOXEL_SKY_LIFT_OLD: f32 = 1.0;
@group(1) @binding(20) var voxel_surface: texture_2d<u32>;

// A voxel pixel: the same sun, sky, contact and fog terms as a procedural
// leaf in `shade`, from the voxel's albedo, picked normal lobe and leaf
// fraction instead of a triangle's.
// How deep a point lies inside the canopy along the sun, from the first
// caster a sun map holds above it: metres between that depth and the
// point's own (the map is orthographic, so depth is linear along the sun).
// Branch voxel volumes carry no crown of their own (only whole-plant
// proxies march one), so at 25-200 m crowns lit as if every leaf faced the
// sun: ~2x the same tree as a mesh (Mancave tree series, 6 November).
// Off: wherever this estimate applied, a sun map (clipmap or shared) holds
// the crown's own voxels too and already shades it from inside, so the two
// counted its depth twice: a dark band of trees between the clipmap and the
// shared map's edge (Joep playtest 5; Mancave band spot 0.62 of far trees at
// 0.35). Mesh and voxel crowns now take one lighting source, the maps.
const CROWN_EXTINCTION_PER_M: f32 = 0.0;
fn crown_depth_in(map: texture_depth_2d, projection: mat4x4<f32>, p: vec3<f32>) -> f32 {
    let c = projection * vec4<f32>(p, 1.0);
    let uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    if any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0)) || c.z < 0.0 || c.z > 1.0 { return -1.0; }
    let rate = abs(dot(vec3<f32>(projection[0].z, projection[1].z, projection[2].z), light.sun_dir.xyz));
    if rate <= 1e-9 { return -1.0; }
    let size = vec2<f32>(textureDimensions(map));
    // A 3x3 grid of taps 0.6 m apart, bilinear in between: the casters are
    // voxel cells half a metre wide, and one texel per point printed them
    // as squares across the crown that flickered as the camera moved
    // (Joep, playtest 3).
    let texel_m = 2.0 / max(length(vec3<f32>(projection[0].x, projection[1].x, projection[2].x)) * size.x, 1e-9);
    let step = 0.6 / texel_m;
    let f = uv * size - 0.5;
    let base = floor(f);
    let frac = f - base;
    var sum = 0.0;
    var weight = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = (2.0 - abs(f32(x))) * (2.0 - abs(f32(y)));
            let o = vec2<f32>(f32(x), f32(y)) * step;
            let t = clamp(base + o, vec2<f32>(0.0), size - 2.0);
            let i = vec2<i32>(t);
            let d00 = textureLoad(map, i, 0);
            let d10 = textureLoad(map, i + vec2<i32>(1, 0), 0);
            let d01 = textureLoad(map, i + vec2<i32>(0, 1), 0);
            let d11 = textureLoad(map, i + vec2<i32>(1, 1), 0);
            let d = mix(mix(d00, d10, frac.x), mix(d01, d11, frac.x), frac.y);
            sum += w * abs(c.z - d) / rate;
            weight += w;
        }
    }
    return sum / weight;
}
// Metres below the first caster along the sun (0 where no map covers p).
// The shared map only: switching to the near map at a radius round the
// camera made a crown's darkness jump as you walked.
fn crown_depth(p: vec3<f32>) -> f32 {
    let depth = crown_depth_in(shadow_tex, light.shadow_view_proj, p);
    return max(depth - 0.25, 0.0);
}

fn shade_voxel(px: vec2<i32>, size: vec2<u32>, dir: vec3<f32>, depth: f32) {
    let ndc = vec2<f32>((f32(px.x) + 0.5) / view.size.x * 2.0 - 1.0, 1.0 - (f32(px.y) + 0.5) / view.size.y * 2.0);
    let hit = view.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    let p = hit.xyz / hit.w;
    let dist = distance(p, view.cam.xyz);
    // voxel_splat_gbuffer: albedo, roughness and half the leaf fraction (unorm8), the
    // octahedral normal, projected front/back sun cosines, local sun
    // transmittance and ground-cover flag (unorm8 each).
    let g = textureLoad(voxel_surface, px, 0);
    let base = vec3<f32>(unpack2x16float(g.x), unpack2x16float(g.y & 0xffffu).x);
    let n = oct_decode(unpack2x16snorm(g.z));
    let rough = clamp(f32((g.y >> 16u) & 255u) / 255.0, 0.04, 1.0);
    // 0 wood, 1 needles, 2 broad leaves (thin_foliage_lighting).
    let leaf_kind = f32(g.y >> 24u) / 127.5;
    let leaf = min(leaf_kind, 1.0);
    let broad = max(leaf_kind - 1.0, 0.0);
    let optical = unpack4x8unorm(g.w);
    let marched = optical.z;
    let ground = optical.w > 0.5;
    let canopy = select(crown_depth(p), 0.0, ground);
    // Inside the sun clipmap the maps hold every caster (mesh leaves and
    // voxel cells) at a fine texel, so the crown shades itself through
    // shadow_at_surface exactly as a mesh tree does: one lighting source at
    // every distance. The canopy estimate only covers the gap beyond it.
    let estimate = 1.0 - sun_clipmap_cover(p);
    let own = min(marched, exp(-CROWN_EXTINCTION_PER_M * canopy * estimate));
    let l = light.sun_dir.xyz;
    let v = -dir;
    // Other casters from the sun maps past this tree, its own crown from
    // its cells: the maps hold it too, at their texel, and lit its shadow
    // side through their bias.
    // A whole plant's maps hold it at a coarse level with a texel of bias:
    // they shade it too little on their own, its cells too little alone.
    // Past the shared sun map a crown's light is its own cells' business:
    // the coarse canopy march that would stand in for its neighbours cost a
    // quarter of the frame at forest views (4 ms of 37 at the playtest's
    // camera 4). Hills still shade it.
    var others = 1.0;
    // A camera-anchored far map (far_sun.rs, streamed forests) holds the
    // neighbours past the shared map too: crowns keep the maps' pairing.
    let anchored = far_sun.params.z > 0.5 && far_sun.params.w < 0.5;
    if shared_sun_fade(p) < 1.0 || anchored {
        // Lift the receiver toward the sun by most of a sun-map voxel cell:
        // the pixel lies on its own cell's splat, which the map holds at
        // the same depth, so every crown half-shadowed itself. With cells
        // growing per clipmap level that darkened mid-distance trees most
        // (Joep, playtest 5).
        others = shadow_at_caster(p, n * sign(dot(n, l) + 1e-4), vec3<f32>(0.0), 0.0, true);
    } else if FEATURE_WORLD_TERRAIN && sun_visibility_required() {
        others = world_terrain_sun_visibility(p, n, 0.0);
    } else if far_sun.params.z > 0.5 && far_sun.params.w < 0.5 && sun_coverage_fade(far_sun.view_proj, p, far_sun.params.y) < 1.0 {
        // Past the shared map the ground reads the far map; the crowns on it
        // did not, and caught full sun on a mountain's shadow side, ~3x the
        // ground beneath them (Mancave sky test, Joep playtest 5). One
        // compare tap, lifted a few metres up the ray past the crown's own
        // coarse copy; no march.
        let c = far_sun.view_proj * vec4<f32>(p + l * 3.0, 1.0);
        others = textureSampleCompareLevel(far_sun_tex, shadow_samp, c.xy * vec2<f32>(0.5, -0.5) + 0.5, 0, c.z);
    }
    // Out there its neighbours' shade is folded into its own: the plant's
    // full transmittance instead of the square root the maps pair with.
    var outside = shared_sun_fade(p);
    if anchored {outside *= sun_coverage_fade(far_sun.view_proj, p, far_sun.params.y);}
    // Inside the maps the crown's own transmittance counts in full: with
    // sqrt(own) (the maps were meant to supply the rest, but at 1 m cells and
    // a texel of bias they barely shade a crown) voxel crowns caught ~1.4x
    // the sun of the same tree as a mesh (Mancave tree series, 6 November).
    // Where the sun clipmap covers the cell it already holds this tree's own
    // cells and leaves: its own march on top shaded it twice, and a voxel
    // trunk read 1.64x darker than the same trunk as a mesh (Joep, 9
    // November). VOXEL_OWN_IN_CLIPMAP keeps that share of the march (1 = old).
    let own_sun = mix(own, 1.0, sun_clipmap_cover(p) * (1.0 - VOXEL_OWN_IN_CLIPMAP));
    var shadow = mix(1.0, others * mix(own_sun, own_sun * own_sun, outside), light.sun_color.w);
    // A cell's leaves are needle brushes: their own needles shade each other below
    // the cell size, as NEEDLE_BRUSH_OWN does for the mesh (outside the shadow
    // strength, like the mesh). Bark (leaf 0) keeps full sun.
    let brush_own = mix(1.0, NEEDLE_BRUSH_OWN, leaf * VOXEL_LEAF_PARITY * (1.0 - broad));
    shadow *= brush_own;
    shadow *= cloud_sun_transmittance(p, l, light.clouds, light.cloud_motion);
    let sun_e = light.sun_color.rgb * light.sun_dir.w * shadow;
    // Use the receiver's sky in every representation. Looking up the
    // top of the selected volume changes the light on a branch when
    // the same leaves are grouped into a larger volume.
    let sky_lift = VOXEL_SKY_LIFT_OLD * (1.0 - VOXEL_LEAF_PARITY);
    let foliage = select(leaf * VOXEL_LEAF_PARITY, 0.0, ground);
    let raw = vec2<f32>(receiver_sky(p + n * sky_lift, n, foliage), receiver_sky(p - n * sky_lift, -n, foliage));
    let local_own = min(marched, exp(-CROWN_EXTINCTION_PER_M * min(canopy, 1.5) * estimate));
    let brush_sky = 0.25 + 0.75 * sqrt(mix(min(local_own, brush_own), brush_own, foliage));
    let access = mix(raw, leaf_sky(raw.x, raw.y, n.y), foliage) * brush_sky;
    let sky_vis = access.x;
    let back_sky_vis = access.y;
    let refl = reflect(dir, n);
    // No screen-space AO: a voxel's blocky depth darkened its own crown to
    // 60 % of the leaves' sky light (forest_ladder, sun_lux=0).
    let contact = contact_visibility(p + n * 0.025, n, refl, 0xffffffffu);
    let incoming_sky = mix(sky_vis, raw.x, foliage);
    let bounce = surface_bounce(select(mix(raw.x, 0.5 * (raw.x + raw.y), foliage), sky_vis, ground), shadow);
    let front = (sky_irradiance(n) * sky_vis + bounce * canopy_bounce(n.y, broad, access) * (1.0 - sky_vis) + sun_bounce(p, n)) * contact.x;
    let back = (sky_irradiance(-n) * back_sky_vis + bounce * canopy_bounce(-n.y, broad, access) * (1.0 - back_sky_vis) + sun_bounce(p, -n)) * mix(contact.x, 1.0, broad);
    let spec_contact = mix(contact.y, contact.x, smoothstep(0.08, 0.6, rough));
    var mirrored_sky = incoming_sky;
    if broad > 0.0 && rough < 0.55 { mirrored_sky = leaf_mirror_sky(p, refl, incoming_sky); }
    let env = mix(bounce / PI, environment(refl, rough, bounce), mirrored_sky) * spec_contact;
    let ndl = dot(n, l);
    let incident = mix(max(vec2<f32>(ndl, -ndl), vec2<f32>(0.0)), optical.xy, foliage);
    let response = thin_foliage_lighting(base, n, v, rough, leaf_kind, leaf, sun_e, front, back, env, incident);
    var rad = response.direct + response.indirect + response.specular;
    let style = styled_light(-1, 512u, p, n, base, rad, shadow);
    rad = apply_distance_fog(style.radiance, dist, dir);
    // The same air as in front of every other surface (`shade`).
    if fog_on() && gi.fog.w <= 2.5 {
        let fw = froxel_fog(px, size, view.params.y / max(depth, 1e-9));
        rad = rad * fw.a + fw.rgb;
    }
    if light.sky.z > 1.5 && light.sky.z < 2.5 { rad = base * 6000.0; }
    textureStore(out_hdr, px, vec4<f32>(min(rad, vec3<f32>(65504.0)), style_alpha(style.tag)));
}
// Coarse terrain material (TERRAIN_COARSE): field_surface once per 2x2
// pixels, at each quad's centre, packed by terrain_coarse below. Where a
// pixel spans more than COARSE_FOOTPRINT_M of ground, shade interpolates it
// instead of evaluating the material itself; lighting stays per pixel.
// 8 cm: from about 100 m at 1440p, also straight down from 280 m (a 0.3 m
// threshold never triggered there). A/B at the playtest cameras: PSNR 44-46
// dB, under 0.01 % of pixels off by more than 3 %.
override TERRAIN_COARSE: bool = false;
// KERN_COARSE_FOOTPRINT_M trades ground detail for frame time (A/B only).
override COARSE_FOOTPRINT_M: f32 = 0.08;
@group(1) @binding(19) var terrain_coarse_tex: texture_2d<u32>;
// Group 3, beside the bakes' outputs: shade.wgsl is shared, and group 2
// belongs to the passes that include it.
@group(3) @binding(32) var terrain_coarse_out: texture_storage_2d<rgba32uint, write>;
var<workgroup> tile_has_geometry: atomic<u32>;

struct Gi {
    vol_origins: array<vec4<f32>, 3>,
    vol_anchors: array<vec4<f32>, 3>,
    vol_dims: vec4<u32>,
    hf: vec4<f32>,
    hf_dims: vec4<u32>,
    bounce: vec4<f32>,
    params: vec4<f32>, // contact on, reflection on, sun-free sky cap, irradiance volume aux offset (0: none)
    // Traced reflections (dynamic-gi.md): last frame's unjittered camera,
    // and x: on (a valid history this frame), y: roughness cut, z: reach (m).
    prev_view_proj: mat4x4<f32>,
    trace: vec4<f32>,
    // Reflective shadow maps (rsm.wgsl): x the surface voxels' aux offset (0:
    // none), y 0 off, 1 on, 2 on with last frame's gather, z the frame, w
    // texels per light and pixel; and last frame's view-projection.
    rsm: vec4<f32>,
    rsm_prev: mat4x4<f32>,
    // Reflection probes (reflection_probes.rs): x 1 inside a probe's
    // capture, y the box count, z 1 when they reflect; per box capture (w 1
    // once complete), min, max.
    probes: vec4<f32>,
    probe_boxes: array<vec4<f32>, 24>,
    // Froxel fog (froxel_fog.wgsl): density, anisotropy, far, 0 off / 1 on /
    // 2 with last frame's cells; albedo and the frame; last frame's camera.
    fog: vec4<f32>,
    fog_albedo: vec4<f32>,
    fog_prev: mat4x4<f32>,
    // Where the medium is: min (w 1 a box, 2 the probes' room boxes, 3 under
    // the forest), max (w the share of ambient light it takes).
    fog_bounds: array<vec4<f32>, 2>,
};
// Last frame's resolved radiance (the TAA history), for traced reflections.
@group(1) @binding(21) var reflection_history: texture_2d<f32>;

fn meadow_edge_covers(p:vec3<f32>,normal:vec3<f32>,sun_query:vec2<f32>,
    block:u32,origin:vec2<i32>,dimension:u32,radius:f32)->vec2<f32> {
    // Both visibility terms share25 records. Radius is bounded on the host
    // using the anchor extent, jitter and half the maximum sun displacement,
    // so no omitted root can influence either side of this midpoint.
    let midpoint=(p.xz+sun_query)*0.5;
    let first=vec2<i32>(floor(midpoint/MEADOW_ROOT_CELL))-vec2<i32>(2);
    var gap=vec2<f32>(1.0);
    for(var z=0i;z<5i;z++){for(var x=0i;x<5i;x++) {
        let cell=first+vec2<i32>(x,z)-origin;
        if any(cell<vec2<i32>(0)) || any(cell>=vec2<i32>(i32(dimension))) {continue;}
        let sample=meadow_edge_field[block+4u+u32(cell.y)*dimension+u32(cell.x)];
        if sample.w<=0.0 {continue;}
        let sky_delta=p.xz-sample.xz;let sun_delta=sun_query-sample.xz;
        let distances=vec2<f32>(dot(sky_delta,sky_delta),dot(sun_delta,sun_delta));
        let footprint=vec2<f32>(1.0)-smoothstep(vec2<f32>(0.0625*radius*radius),
            vec2<f32>(radius*radius),distances);
        // Same-plane adjacent terrain and road can receive contact. Raised
        // road decks or a different-height surface cannot borrow the roots.
        let separation=abs(dot(p-sample.xyz,normal));
        let height_gate=1.0-smoothstep(0.04,0.18,separation);
        gap*=vec2<f32>(1.0)-clamp(sample.w,0.0,1.0)*footprint*height_gate;
    }}
    return vec2<f32>(1.0)-gap;
}

fn meadow_edge_visibility(p:vec3<f32>,normal:vec3<f32>,sun:vec3<f32>)->vec2<f32> {
    if view.grass.w<0.5 || view.grass.z<1.0 || view.grass.z>4.0 || normal.y<=0.45 {
        return vec2<f32>(1.0);
    }
    // Dimensions are fixed by the producer; a tiny empty scene binding is
    // safe even for shaders that do not prepare this optional contact field.
    // Camera IDs are one-based, shared with the instance-hide mask in cull.
    let stride=4u+151u*151u;let block=(u32(view.grass.z)-1u)*stride;
    if block+stride>arrayLength(&meadow_edge_field) {return vec2<f32>(1.0);}
    let header=meadow_edge_field[block];let params=meadow_edge_field[block+1u];
    let fades=meadow_edge_field[block+2u];let camera=meadow_edge_field[block+3u];
    if header.w<0.5 || header.z!=151.0 || params.x<=0.0 || distance(camera.xyz,view.cam.xyz)>0.001 {
        return vec2<f32>(1.0);
    }
    let distance_to_view=distance(p.xz,view.cam.xz);
    let fade=(1.0-smoothstep(fades.x,fades.y,distance_to_view))
        *(1.0-smoothstep(fades.z,fades.w,distance_to_view));
    if fade<=0.0 {return vec2<f32>(1.0);}
    let origin=bitcast<vec2<i32>>(header.xy);let dimension=u32(header.z);
    let sun_active=light.sun_dir.w>0.0 && sun.y>0.0;
    var offset=vec2<f32>(0.0);
    if sun_active {
        // Only a short basal sun footprint. Clip at35cm even at low sun;
        // full-height blade silhouettes and their wind motion are not traced.
        offset=sun.xz*(0.20/max(sun.y,0.15));
        offset*=min(1.0,params.w/max(length(offset),0.0001));
    }
    let covers=meadow_edge_covers(p,normal,p.xz+offset,block,origin,dimension,params.x);
    let sun_cover=select(0.0,covers.y,sun_active);
    return vec2<f32>(1.0-params.y*covers.x*fade,
        1.0-params.z*sun_cover*fade*light.sun_color.w);
}

// Extinction density on three absolute world grids. Blend the densities
// before tracing, so overlapping levels never count the same forest twice.
// The continuous anchors control the handoff; snapped storage windows do
// not. An origin shift therefore cannot move a blend boundary in one frame.
fn bounded_canopy_density(q:vec3<f32>,level:u32,d:vec3<f32>)->f32 {
    // Texture samples represent cell centres. Source-bounded Y tents retain
    // the same [-1,+1] neighbour support, so exactly eight loads suffice.
    let grid=q-0.5;let base=vec3<i32>(floor(grid));
    var result=0.0;
    for(var z=0i;z<2i;z++) {for(var y=0i;y<2i;y++) {for(var x=0i;x<2i;x++) {
        let cell=base+vec3<i32>(x,y,z);
        if any(cell<vec3<i32>(0)) || any(cell>=vec3<i32>(d)) {continue;}
        let delta=grid-vec3<f32>(cell);
        let data=textureLoad(canopy_tex,cell+vec3<i32>(0,i32(f32(level)*d.y),0),0);
        if data.r<=0.0 || data.a<=0.0 || delta.y<=data.g || delta.y>=data.b {continue;}
        let tent=max(vec3<f32>(1.0)-abs(delta),vec3<f32>(0.0));
        let lower=select(1.0,smoothstep(data.g,data.g+data.a,delta.y),data.g>-1.0);
        let upper=select(1.0,1.0-smoothstep(data.b-data.a,data.b,delta.y),data.b<1.0);
        let window=lower*upper;
        result+=data.r*tent.x*tent.y*tent.z*window;
    }}}
    return result;
}

fn foliage(p: vec3<f32>) -> f32 {
    let d = vec3<f32>(gi.vol_dims.xyz);
    var remaining = 1.0;
    var sigma = 0.0;
    for (var level = 0u; level < 3u; level++) {
        let origin = gi.vol_origins[level];
        let delta = abs((p - gi.vol_anchors[level].xyz) / origin.w);
        let weights = 1.0 - smoothstep(d * 0.5 - 13.0, d * 0.5 - 5.0, delta);
        let weight = min(weights.x, min(weights.y, weights.z));
        if weight <= 0.0 { continue; }
        let q = (p - origin.xyz) / origin.w;
        var value=0.0;
        if (gi.vol_dims.w&2u)!=0u {
            value=bounded_canopy_density(q,level,d);
        } else {
            // Each level occupies one Y slab. Clamp inside its own texel
            // centres so filtering cannot sample a different level's slab.
            let local = clamp(q, vec3<f32>(0.5), d - 0.5);
            let uv = vec3<f32>(local.x / d.x,
                (local.y + f32(level) * d.y) / f32(textureDimensions(canopy_tex).y), local.z / d.z);
            value=textureSampleLevel(canopy_tex, canopy_sampler, uv, 0.0).r;
        }
        sigma += remaining * weight * value;
        remaining *= 1.0 - weight;
        if remaining <= 0.0001 { break; }
    }
    return sigma;
}

// Fast distance lookup in the packed 3D unsigned Euclidean distance field
// (`dfao.rs`) stored in `aux` at offset `u32(gi.hf.w)`.
fn dfao_byte(idx: u32, o: u32) -> f32 {
    return f32((aux_word(o + 8u + (idx >> 2u)) >> ((idx & 3u) * 8u)) & 0xffu);
}

fn dfao_sample(q: vec3<f32>, o: u32, origin: vec3<f32>, inv_voxel: f32, dims: vec3<u32>, scale: f32) -> f32 {
    let f = (q - origin) * inv_voxel - 0.5;
    let last = vec3<f32>(dims - vec3<u32>(1u));
    if any(f < vec3<f32>(-0.5)) || any(f > last + vec3<f32>(0.5)) { return 255.0 * scale; }
    let fc = clamp(f, vec3<f32>(0.0), last);
    let i0 = vec3<u32>(min(floor(fc), max(last - vec3<f32>(1.0), vec3<f32>(0.0))));
    let t = fc - vec3<f32>(i0);
    let sy = dims.x;
    let sz = dims.x * dims.y;
    let b00 = i0.x + i0.y * sy + i0.z * sz;
    let b10 = b00 + sy;
    let b01 = b00 + sz;
    let b11 = b10 + sz;
    let x00 = mix(dfao_byte(b00, o), dfao_byte(b00 + 1u, o), t.x);
    let x10 = mix(dfao_byte(b10, o), dfao_byte(b10 + 1u, o), t.x);
    let x01 = mix(dfao_byte(b01, o), dfao_byte(b01 + 1u, o), t.x);
    let x11 = mix(dfao_byte(b11, o), dfao_byte(b11 + 1u, o), t.x);
    let y0 = mix(x00, x10, t.y);
    let y1 = mix(x01, x11, t.y);
    return mix(y0, y1, t.z) * scale;
}

fn dfao_visibility(p: vec3<f32>, n: vec3<f32>, refl: vec3<f32>) -> vec2<f32> {
    let o = u32(gi.hf.w);
    if o == 0u { return vec2<f32>(1.0); }
    let origin = vec3<f32>(aux_f32(o), aux_f32(o + 1u), aux_f32(o + 2u));
    let voxel = aux_f32(o + 3u);
    let dims = vec3<u32>(aux_word(o + 4u), aux_word(o + 5u), aux_word(o + 6u));
    let extent = origin + vec3<f32>(dims) * voxel;
    if any(p < origin) || any(p > extent) { return vec2<f32>(1.0); }
    let max_dist = aux_f32(o + 7u);
    let inv_voxel = 1.0 / max(voxel, 0.01);
    let scale = max_dist / 255.0;
    let d1 = dfao_sample(p + n * (voxel * 0.85), o, origin, inv_voxel, dims, scale);
    let d2 = dfao_sample(p + n * (voxel * 2.15), o, origin, inv_voxel, dims, scale);
    let v1 = clamp(d1 / (voxel * 0.95), 0.22, 1.0);
    let v2 = clamp(d2 / (voxel * 2.25), 0.30, 1.0);
    let diffuse = min(v1, v2) * 0.65 + (v1 * v2) * 0.35;
    let dr = dfao_sample(p + refl * (voxel * 1.4), o, origin, inv_voxel, dims, scale);
    let specular = clamp(dr / (voxel * 1.45), 0.20, 1.0);
    return vec2<f32>(diffuse, specular);
}

// Horizon-based ambient occlusion (GTAO) takes four depth samples each
// way along two screen directions within 0.6 m of p. The steepest sample
// above the surface plane sets each side's horizon and its occlusion.
// Samples further away than the radius fade out, so a silhouette
// in front (a wall edge, the gun) does not darken what is behind it, and
// flat surfaces never occlude themselves. Room corners, the floor under a
// couch and creases darken; a three-way ceiling corner stays continuous.
// `grain`: the pixel the noise is taken at, the half-resolution pass's own
// texel, so that neighbours there cover the noise as neighbours here do.
fn screen_space_ao(px: vec2<i32>, size: vec2<u32>, p: vec3<f32>, n: vec3<f32>, dist: f32, grain: vec2<i32>) -> f32 {
    if gi.params.x < 0.5 || dist >= 48.0 { return 1.0; }
    let d0 = textureLoad(depth_tex, px, 0);
    if d0 <= 0.0001 { return 1.0; }
    let fade = 1.0 - smoothstep(30.0, 48.0, dist);
    let radius = 0.6;
    let radius_px = min(radius * view.cam.w / max(dist, 0.3), 64.0);
    if radius_px < 1.5 { return 1.0; }
    let max_px = vec2<i32>(size) - vec2<i32>(1);
    // At native resolution without TAA, keep the sampling pattern fixed
    // between frames while evaluating the current depth and normals.
    let temporal = light.fog_sampling.y != 0.0;
    let xi = trace_hash(grain, select(7.0, light.fog_sampling.x * 16.0 + 7.0, temporal));
    var occlusion = 0.0;
    for (var dir_i = 0u; dir_i < 2u; dir_i++) {
        let angle = (xi.x + f32(dir_i) * 0.5) * PI;
        let dir = vec2<f32>(cos(angle), sin(angle));
        for (var side = 0u; side < 2u; side++) {
            let sign = select(-1.0, 1.0, side == 0u);
            // Stagger the four native rays within each radial interval so
            // they cannot all skip the contact end or the outer edge at once.
            let phase = select(fract(xi.y + 0.5 * f32(dir_i) + 0.25 * f32(side)), xi.y, temporal);
            var horizon = 0.0;
            for (var k = 0u; k < 4u; k++) {
                // Steps jittered along the ray, denser near the pixel.
                let t = (f32(k) + phase) / 4.0;
                let offset = dir * sign * max(t * t * radius_px, 1.0);
                let q_px = clamp(px + vec2<i32>(round(offset)), vec2<i32>(0), max_px);
                let depth = textureLoad(depth_tex, q_px, 0);
                if depth <= 0.0001 { continue; }
                let ndc = (vec2<f32>(q_px) + 0.5) / vec2<f32>(size) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
                let h = view.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
                let w = h.xyz / h.w - p;
                let len = length(w);
                if len < 1e-4 { continue; }
                // sin of the sample's elevation above the surface plane, less
                // a small bias against depth precision on flat ground.
                let elevation = dot(n, w) / len - 0.1;
                let falloff = clamp(1.0 - (len * len) / (radius * radius), 0.0, 1.0);
                horizon = max(horizon, elevation * falloff);
            }
            occlusion += horizon;
        }
    }
    // Four sides; sin^2 of the horizon is the share of the cosine-weighted
    // hemisphere it hides, sin alone looks closer to the bake's softness.
    let ao = 1.0 - clamp(occlusion * 0.25 * 1.1, 0.0, 1.0);
    return mix(1.0, max(ao, 0.45), fade);
}

// Short directional contact shadow supplements the finite spotlight map.
// Four depth taps, only nearby receivers; no ambient darkening of lit faces.
fn local_contact_shadow(p:vec3<f32>, normal:vec3<f32>, towards:vec3<f32>, size:vec2<u32>, dist:f32)->f32 {
    if gi.params.x<0.5 || dist>=32.0 {return 1.0;}
    let origin=p+normal*0.018;
    var occlusion=0.0;
    for(var i=0u;i<4u;i++) {
        let travel=0.045*exp2(f32(i));
        let q=origin+towards*travel;
        let clip=view.view_proj*vec4<f32>(q,1.0);
        if clip.w<=0.0 {continue;}
        let uv=clip.xy/clip.w*vec2<f32>(0.5,-0.5)+vec2<f32>(0.5);
        if any(uv<=vec2<f32>(0.0)) || any(uv>=vec2<f32>(1.0)) {continue;}
        let pixel=vec2<i32>(uv*vec2<f32>(size));
        let depth=textureLoad(depth_tex,pixel,0);
        if depth<=0.0 {continue;}
        let ndc=(vec2<f32>(pixel)+0.5)/vec2<f32>(size)*vec2<f32>(2.0,-2.0)+vec2<f32>(-1.0,1.0);
        let hit=view.inv_view_proj*vec4<f32>(ndc,depth,1.0);
        let gap=distance(q,view.cam.xyz)-distance(hit.xyz/hit.w,view.cam.xyz);
        // Reject distant foreground silhouettes rather than stretching shadows.
        let blocked=smoothstep(0.012,0.035,gap)*(1.0-smoothstep(0.07,0.13,gap));
        occlusion=max(occlusion,blocked);
    }
    return 1.0-occlusion*(1.0-smoothstep(22.0,32.0,dist));
}

// Bit i: local light i may reach this pixel (local_light_tile).
var<private> tile_lamps: u32 = 0xffffffffu;
fn contact_headlight_radiance(p:vec3<f32>,n:vec3<f32>,surface_n:vec3<f32>,v:vec3<f32>,diffuse:vec3<f32>,rough:f32,f0:vec3<f32>,size:vec2<u32>,dist:f32)->vec3<f32> {
    var result=vec3<f32>(0.0);
    let spots=min(headlights.count.x,8u);
    let count=incident_light_count(p);
    var index=0u;
    // The lamps that reach this pixel's tile, lowest first.
    var lamps=tile_lamps;
    loop {
        if index>=spots {
            if lamps==0u {break;}
            index=spots+firstTrailingBit(lamps);
            lamps&=lamps-1u;
        }
        if index>=count {break;}
        let at=index;
        index++;
        if dot(n,incident_light_position(at)-p)<=0.0 {continue;}
        let sample=incident_light_sample(at,p,surface_n);
        if all(sample.irradiance==vec3<f32>(0.0)) {continue;}
        var contact=1.0;
        if at<spots {contact=local_contact_shadow(p,surface_n,sample.direction,size,dist);}
        result+=sample.irradiance*contact*(diffuse*max(dot(n,sample.direction),0.0)+ggx(n,v,sample.direction,rough,f0));
    }
    return result;
}

// Smooth projected-area approximation for diffuse contact, and opaque ray
// intersection for glossy visibility. Proxies follow the live car transform.
// These small local bounds never share the coarse, translucent foliage grid.
fn contact_visibility(p: vec3<f32>, n: vec3<f32>, refl: vec3<f32>, owner: u32) -> vec2<f32> {
    if gi.vol_dims.w == 0u || gi.params.x < 0.5 { return vec2<f32>(1.0); }
    let dfao = dfao_visibility(p, n, refl);
    var diffuse = dfao.x;
    var specular = dfao.y;
    for (var i = 0u; i < gi.hf_dims.z; i++) {
        let bounds = solid_occluder(i);
        // A coarse interior proxy must never shade its own visible body:
        // segment boundaries otherwise appear as planes across the paint.
        if bounds.identity.x == owner {
            i += max(bounds.identity.y, 1u) - 1u;
            continue;
        }
        let obj = instances[bounds.identity.x];
        let world_delta = p - obj.sphere.xyz;
        let reach_radius = obj.sphere.w + 8.0;
        if dot(world_delta, world_delta) > reach_radius * reach_radius {
            // All remaining boxes of this body share its broad-phase sphere.
            i += max(bounds.identity.y, 1u) - 1u;
            continue;
        }
        let ax = vec3<f32>(obj.r0.x, obj.r1.x, obj.r2.x);
        let ay = vec3<f32>(obj.r0.y, obj.r1.y, obj.r2.y);
        let az = vec3<f32>(obj.r0.z, obj.r1.z, obj.r2.z);
        let scale2 = max(vec3<f32>(dot(ax, ax), dot(ay, ay), dot(az, az)), vec3<f32>(1e-8));
        let offset = p - vec3<f32>(obj.r0.w, obj.r1.w, obj.r2.w);
        let local = vec3<f32>(dot(ax, offset), dot(ay, offset), dot(az, offset)) / scale2 - bounds.center.xyz;
        let extent3 = bounds.half_extent.xyz;
        let delta = max(abs(local) - extent3, vec3<f32>(0.0));
        let distance2 = dot(delta * delta, scale2);
        if distance2 > 64.0 { continue; }
        let scale = sqrt(scale2);
        let toward = -local * scale;
        let d2 = max(dot(toward, toward), 1e-6);
        let v = toward / sqrt(d2);
        let nn = vec3<f32>(dot(ax, n), dot(ay, n), dot(az, n)) / scale;
        let h = extent3 * scale;
        let area = 4.0 * dot(vec3<f32>(h.y * h.z, h.x * h.z, h.x * h.y), abs(v));
        let coverage = area / (area + 3.14159265 * d2);
        let reach = 1.0 - smoothstep(16.0, 64.0, distance2);
        diffuse *= 1.0 - coverage * max(dot(nn, v), 0.0) * reach;
        let rd = vec3<f32>(dot(ax, refl), dot(ay, refl), dot(az, refl)) / scale2;
        let safe_rd = select(vec3<f32>(-1e-6), vec3<f32>(1e-6), rd >= vec3<f32>(0.0));
        let inv = 1.0 / select(rd, safe_rd, abs(rd) < vec3<f32>(1e-6));
        let a = (-extent3 - local) * inv;
        let b = (extent3 - local) * inv;
        let lo = min(a, b);
        let hi = max(a, b);
        let enter = max(max(lo.x, lo.y), lo.z);
        let leave = min(min(hi.x, hi.y), hi.z);
        if leave > max(enter, 0.025) && enter < 8.0 { specular = 0.0; }
    }
    return vec2<f32>(clamp(diffuse, 0.0, 1.0), specular);
}

// Terrain height at (x, z), on the same diagonal as the terrain mesh.
// A bilinear patch can rise above its two rendered triangles and make the
// ground falsely occlude its own indirect light. -1e9 outside the field.
fn ground_at(xz: vec2<f32>) -> f32 {
    let g = (xz - gi.hf.xy) / gi.hf.z;
    let d = vec2<i32>(gi.hf_dims.xy);
    let i = vec2<i32>(floor(g));
    if any(i < vec2<i32>(0)) || any(i >= d - 1) {
        return -1e9;
    }
    let f = g - vec2<f32>(i);
    let a = textureLoad(heightfield, i, 0).r;
    let b = textureLoad(heightfield, i + vec2<i32>(1, 0), 0).r;
    let c = textureLoad(heightfield, i + vec2<i32>(0, 1), 0).r;
    let e = textureLoad(heightfield, i + vec2<i32>(1, 1), 0).r;
    if f.x + f.y <= 1.0 {
        return a + (b - a) * f.x + (c - a) * f.y;
    }
    return e + (c - e) * (1.0 - f.x) + (b - e) * (1.0 - f.y);
}

// How much light gets from direction `dir` to p, through the canopy and
// past the terrain: steps grow with distance, like a cone widening.
fn transmittance(p: vec3<f32>, dir: vec3<f32>, max_t: f32) -> f32 {
    var t = 0.5;
    var tr = 1.0;
    for (var k = 0; k < 12; k++) {
        if t >= max_t { break; }
        let q = p + dir * t;
        if q.y < ground_at(q.xz) - 0.3 {
            return 0.0;
        }
        // Left-endpoint samples retain their existing positions, but the last
        // interval ends at max_t. A full final step over-attenuated short rays.
        let step = min(max(t * 0.45, 0.6), max_t - t);
        tr *= exp(-foliage(q) * 0.9 * step);
        t += step;
        // Low enough that each leaf layer over the ground still counts: at
        // 0.02 a closed forest was equally dark from its floor to its crowns.
        if t >= max_t || tr < 0.0005 {
            break;
        }
    }
    // Bounded 12-sample estimate only. Unmarched space after this budget is
    // unknown, not certified empty; this does not solve canopy shape/coverage.
    return tr;
}

// The canopy texture's Y slabs: three extinction levels, then (canopy.rs)
// the cached directional sky transmittance of each level.

// Diffuse light that gets through a canopy of straight-line transmittance t.
// Leaves stand in clumps with gaps between them (clumping index about 0.6) and
// pass light on to each other (root of the absorbed share, about 0.87), so deep
// shade is about the square root of what evenly spread leaves would leave.
// Everything under the canopy reads this one curve.
fn canopy_light(t: f32) -> f32 {
    return mix(sqrt(t), t, t);
}

// Cached sky transmittance at p (gi.vol_dims.w bit 3): per canopy level,
// L1 coefficients of the transmittance towards each direction w,
// T(w) = a0 + dot(b, w), baked by `bake_sky_visibility` whenever a level's
// extinction is rebuilt, and blended across levels as `foliage` blends.
fn cached_transmittance(p: vec3<f32>, crown: f32) -> vec4<f32> {
    let d = vec3<f32>(gi.vol_dims.xyz);
    var remaining = 1.0;
    var sum = vec4<f32>(0.0);
    for (var level = 0u; level < 3u; level++) {
        let origin = gi.vol_origins[level];
        let delta = abs((p - gi.vol_anchors[level].xyz) / origin.w);
        let weights = 1.0 - smoothstep(d * 0.5 - 13.0, d * 0.5 - 5.0, delta);
        var weight = min(weights.x, min(weights.y, weights.z));
        // A 6 m or coarser cell stores the stand's gap fraction. A leaf
        // is known to be inside a crown. Include the missing half chord
        // until the 1.5 m cells resolve its own occlusion. Blend across
        // the fine volume, including flights above its shallow Y slab.
        var own = 1.0;
        if level == 0u {
            let edge = delta / (d * 0.5 - 5.0);
            let detail = 1.0 - smoothstep(0.35, 1.0, max(edge.x, max(edge.y, edge.z)));
            weight = mix(weight, min(weight, detail), crown);
        } else {
            own = mix(1.0, sqrt(NEEDLE_BRUSH_OWN), crown);
        }
        if weight <= 0.0 { continue; }
        let local = clamp((p - origin.xyz) / origin.w, vec3<f32>(0.5), d - 0.5);
        let uv = vec3<f32>(local.x / d.x, (local.y + (3.0 + f32(level)) * d.y) / f32(textureDimensions(canopy_tex).y), local.z / d.z);
        sum += remaining * weight * own * textureSampleLevel(canopy_tex, canopy_sampler, uv, 0.0);
        remaining *= 1.0 - weight;
        if remaining <= 0.0001 { break; }
    }
    // Outside every level nothing was traced: open sky, as the march returns.
    return sum + vec4<f32>(remaining, 0.0, 0.0, 0.0);
}

// Fraction of the sky a surface sees: five cones around its normal.
fn sky_visibility(p: vec3<f32>, n: vec3<f32>) -> f32 {
    return receiver_sky(p, n, 0.0);
}
fn receiver_sky(p: vec3<f32>, n: vec3<f32>, crown: f32) -> f32 {
    if gi.vol_dims.w == 0u || (gi.vol_dims.w & 4u) != 0u {
        return 1.0;
    }
    if (gi.vol_dims.w & 8u) != 0u {
        // Cosine-weighted hemisphere integral of the L1 transmittance.
        let c = cached_transmittance(p + n * 0.15, crown);
        return clamp(c.x + dot(c.yzw, n) * (2.0 / 3.0), 0.0, 1.0);
    }
    let t1 = normalize(select(cross(n, vec3<f32>(0.0, 0.0, 1.0)), cross(n, vec3<f32>(1.0, 0.0, 0.0)), abs(n.x) < 0.9));
    let t2 = cross(n, t1);
    let o = p + n * 0.15;
    var v = transmittance(o, n, 60.0) * 2.0;
    v += transmittance(o, normalize(n + t1 * 1.2), 40.0);
    v += transmittance(o, normalize(n - t1 * 1.2), 40.0);
    v += transmittance(o, normalize(n + t2 * 1.2), 40.0);
    v += transmittance(o, normalize(n - t2 * 1.2), 40.0);
    return canopy_light(v / 6.0);
}

// 0..1 sky left along r past mountains far away. Procedural terrain keeps
// its coarse heights 131072 m down (procedural_terrain.rs FAR_LAND), out of
// reach of the ground tests; -1e9 stays unknown.
fn land_opens(p: vec3<f32>, r: vec3<f32>) -> f32 {
    if ground_at(p.xz) < -2.0e5 || ground_at(p.xz) > -6.0e4 { return 1.0; }
    var open = 1.0;
    var t = 60.0;
    for (var k = 0; k < 12; k++) {
        let q = p + r * t;
        // Soft over a few degrees: the grid is coarse, and its steps must
        // not show in the water.
        open = min(open, smoothstep(-0.05, 0.05, (q.y - ground_at(q.xz) - 131072.0) / t));
        t *= 1.42;
        if open <= 0.0 { break; }
    }
    return open;
}

// Only glossy surfaces need this longer direction-aware query. A diffuse
// hemisphere visibility cannot tell whether a mountain hides a reflection.
fn reflected_visibility(p: vec3<f32>, n: vec3<f32>, r: vec3<f32>) -> f32 {
    if gi.vol_dims.w == 0u || gi.params.y < 0.5 || (gi.vol_dims.w & 4u) != 0u { return 1.0; }
    let o = p + n * 0.06;
    if (gi.vol_dims.w & 8u) != 0u {
        // The canopy from the cache along r; the terrain still marched (cheap:
        // a few heightfield loads, none outside the field).
        let c = cached_transmittance(o, 0.0);
        var t = 0.25;
        for (var k = 0; k < 20; k++) {
            let q = o + r * t;
            if q.y < ground_at(q.xz) - 0.12 { return 0.0; }
            t += max(0.6, t * 0.40);
            if t > 250.0 { break; }
        }
        return clamp(c.x + dot(c.yzw, r), 0.0, 1.0);
    }
    var t = 0.25;
    var tr = 1.0;
    for (var k = 0; k < 20; k++) {
        let q = o + r * t;
        if q.y < ground_at(q.xz) - 0.12 { return 0.0; }
        let step = max(0.6, t * 0.40);
        tr *= exp(-foliage(q) * 0.9 * step);
        t += step;
        if t > 250.0 || tr < 0.02 { break; }
    }
    return tr;
}

// The sky a waxy leaf mirrors along r. The cache holds a mean and a gradient,
// which gives a level ray the mean although a forest closes it off. A slanted
// ray crosses 1 / r.y times the canopy a vertical one does (Beer-Lambert).
// Taken at the middle and both edges of the lobe, some 25 degrees to a side:
// its upper edge finds most of the light under a closed crown. The level
// part of the gradient is zero in even forest, and points at a clearing.
fn leaf_mirror_sky(p: vec3<f32>, r: vec3<f32>, fallback: f32) -> f32 {
    if gi.vol_dims.w == 0u || (gi.vol_dims.w & 4u) != 0u || (gi.vol_dims.w & 8u) == 0u { return fallback; }
    let c = cached_transmittance(p, 0.0);
    let up = clamp(c.x + c.z, 0.0, 1.0);
    let height = clamp(r.y + vec3<f32>(-0.4, 0.0, 0.4), vec3<f32>(0.02), vec3<f32>(1.0));
    let through = pow(vec3<f32>(up), 1.0 / height);
    return clamp(dot(through, vec3<f32>(0.25, 0.5, 0.25)) + max(dot(c.yw, r.xz), 0.0), 0.0, 1.0);
}

const PI: f32 = 3.14159265;

// GGX microfacet specular for a light from l (Karis 2013): D * Vis * F * n.l.
fn ggx_lobe(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rough: f32, f0: vec3<f32>, f90: vec3<f32>) -> vec3<f32> {
    let h = normalize(v + l);
    let ndl = max(dot(n, l), 0.0);
    let ndv = max(dot(n, v), 1e-4);
    let ndh = max(dot(n, h), 0.0);
    let a = max(rough * rough, 2e-3);
    let a2 = a * a;
    let d = a2 / (PI * pow(ndh * ndh * (a2 - 1.0) + 1.0, 2.0));
    let vis = 0.5 / (ndl * sqrt(ndv * ndv * (1.0 - a2) + a2) + ndv * sqrt(ndl * ndl * (1.0 - a2) + a2) + 1e-5);
    let f = f0 + (f90 - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    return d * vis * f * ndl;
}

fn ggx(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rough: f32, f0: vec3<f32>) -> vec3<f32> {
    return ggx_lobe(n, v, l, rough, f0, vec3<f32>(1.0));
}

// Split-sum environment BRDF, analytic fit (Karis, mobile).
fn env_brdf(f0: vec3<f32>, rough: f32, ndv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = rough * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * ndv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

// Radiance arriving along r: the sky above the horizon (blurred into its
// irradiance as the surface gets rougher), lit ground below it.
// How much wider the horizon is in what a surface mirrors: an eye shows
// people, walls and trees there, which the sky does not hold.
var<private> horizon_blur: f32;

fn environment(r: vec3<f32>, rough: f32, bounce: vec3<f32>) -> vec3<f32> {
    // The sun is already evaluated by GGX and its shadow map. Match the SH
    // sun exclusion here so the HDRI does not add a second, unshadowed sun.
    let ground = bounce / PI;
    let sky_weight = smoothstep(-0.08 - horizon_blur, 0.04 + horizon_blur, r.y);
    // Exact smoothstep endpoints: do not sample a contribution weighted zero.
    if sky_weight <= 0.0 { return ground; }
    var sky: vec3<f32>;
    if rough >= 0.55 {
        sky = sky_irradiance(r) / PI;
    } else if rough <= 0.05 {
        sky = min(sky_radiance(r), vec3<f32>(gi.params.z));
    } else {
        sky = mix(min(sky_radiance(r), vec3<f32>(gi.params.z)), sky_irradiance(r) / PI, max(smoothstep(0.05, 0.55, rough), 1.6 * horizon_blur));
    }
    return mix(ground, sky, sky_weight);
}

// Traced reflections, stage 1 of dynamic GI (dynamic-gi.md). The reflected
// ray marches this frame's depth buffer with steps that grow with distance;
// where it passes behind a surface by less than the step it hit it, and the
// hit's radiance is read from last frame's resolved image at the hit's
// reprojected position: whatever the frame shows, lit by everything, trees
// and cars included. A ray that leaves the screen (it cannot come back: the
// frustum is convex) returns confidence 0 and keeps the environment and its
// heightfield occlusion. The ray is the mirror ray; rough surfaces blur the
// hit's radiance over the lobe's footprint (rotated taps, TAA-averaged) and
// the reflection fades out by roughness. rgb: radiance, a: confidence.
fn trace_hash(px: vec2<i32>, salt: f32) -> vec2<f32> {
    // Interleaved gradient noise, shifted by the frame sequence.
    let q = vec2<f32>(px) + salt * vec2<f32>(5.588238, 5.588238);
    let a = fract(52.9829189 * fract(dot(q, vec2<f32>(0.06711056, 0.00583715))));
    let b = fract(52.9829189 * fract(dot(q + vec2<f32>(47.0, 17.0), vec2<f32>(0.00583715, 0.06711056))));
    return vec2<f32>(a, b);
}

fn trace_jitter(r: vec3<f32>, rough: f32, xi: vec2<f32>) -> vec3<f32> {
    // A GGX lobe around the mirror direction (an approximation that treats
    // the reflection as the lobe axis; exact enough under the TAA average).
    let a = rough * rough;
    let cos_t = sqrt((1.0 - xi.x) / (1.0 + (a * a - 1.0) * xi.x));
    let sin_t = sqrt(max(1.0 - cos_t * cos_t, 0.0));
    let phi = 2.0 * PI * xi.y;
    let t1 = normalize(select(cross(r, vec3<f32>(0.0, 0.0, 1.0)), cross(r, vec3<f32>(1.0, 0.0, 0.0)), abs(r.x) < 0.9));
    let t2 = cross(r, t1);
    // The half-vector spread doubles in the reflected direction.
    let s = sin_t * 2.0 * cos_t;
    let c = cos_t * cos_t * 2.0 - 1.0;
    return normalize(r * c + (t1 * cos(phi) + t2 * sin(phi)) * s);
}

// Water optics (Lighting::water, terrain_surface.wgsl water_body).
fn water_optics_on() -> bool { return light.fog_sampling.w > 0.5; }

// The depth a reflection ray is tested against: the opaque depth and, in
// front of it, the rasterized voxel trees when they keep their own depth
// (VOXEL_OCCLUSION), so far forests show in water and glossy paint.
fn trace_depth(c: vec2<i32>) -> f32 {
    var d = textureLoad(depth_tex, c, 0);
    if VOXEL_OCCLUSION { d = max(d, textureLoad(voxel_depth, c, 0)); }
    return d;
}

// One level of the reflection mips at uv: one bilinear tap at level 0, a
// tent of four bilinear taps half a texel apart above it, so a coarse
// level's texels do not show as squares.
// The mips hold colour times the share of each texel that is not a light's
// face (reflection_mips.rs); dividing it out reads a face as what is around it.
fn reflection_level(uv: vec2<f32>, lod: f32) -> vec3<f32> {
    var s: vec4<f32>;
    if lod < 0.5 { s = textureSampleLevel(reflection_history, canopy_sampler, uv, 0.0); }
    else {
        let o = 0.5 / vec2<f32>(textureDimensions(reflection_history, i32(lod)));
        s = 0.25 * (textureSampleLevel(reflection_history, canopy_sampler, uv + vec2<f32>(-o.x, -o.y), lod)
            + textureSampleLevel(reflection_history, canopy_sampler, uv + vec2<f32>(o.x, -o.y), lod)
            + textureSampleLevel(reflection_history, canopy_sampler, uv + vec2<f32>(-o.x, o.y), lod)
            + textureSampleLevel(reflection_history, canopy_sampler, uv + vec2<f32>(o.x, o.y), lod));
    }
    return select(vec3<f32>(0.0), s.rgb / s.a, s.a > 1e-4);
}

// The result of marching one reflected ray through this frame's depth
// buffer: the point it reached (or, for a ray that left through an opening,
// a point in front of what it escaped into), the distance along the ray and
// a confidence (0: no hit; fades at the screen edge and the reach).
struct MarchHit { hit: vec3<f32>, t: f32, conf: f32 }

// Whether the pixel shows a light's face: an EMISSIVE material with a
// negative scale (scene.rs), whose emission an analytic light stands for.
fn light_face_at(px: vec2<i32>) -> bool {
    let id = textureLoad(vis_tex, px, 0).r;
    if (id & 0x80000000u) != 0u { return false; }
    let m = material(clusters[visible[id >> 7u].y].material);
    return (m.flags & 1024u) != 0u && m.scale < 0.0;
}

// The depth buffer's surface at pixel c: its world position and view depth
// (1e9 for the sky).
fn trace_world(c: vec2<i32>, size: vec2<u32>) -> vec4<f32> {
    let q = clamp(c, vec2<i32>(0), vec2<i32>(size) - 1);
    let d = trace_depth(q);
    if d <= 0.0 { return vec4<f32>(0.0, 0.0, 0.0, 1e9); }
    let pc = (vec2<f32>(q) + 0.5) / vec2<f32>(size);
    let h = view.inv_view_proj * vec4<f32>(pc.x * 2.0 - 1.0, 1.0 - pc.y * 2.0, d, 1.0);
    let w = h.xyz / h.w;
    return vec4<f32>(w, (view.view_proj * vec4<f32>(w, 1.0)).w);
}

fn trace_view_depth(c: vec2<i32>, size: vec2<u32>) -> f32 { return trace_world(c, size).w; }

fn trace_screen(q: vec3<f32>, fsize: vec2<f32>) -> vec4<f32> {
    let c = view.view_proj * vec4<f32>(q, 1.0);
    let ndc = c.xyz / c.w;
    return vec4<f32>(vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * fsize, ndc.z, c.w);
}

fn march_hit(p: vec3<f32>, n: vec3<f32>, r: vec3<f32>, px: vec2<i32>, size: vec2<u32>, dist: f32) -> MarchHit {
    var none: MarchHit;
    if dot(r, n) <= 0.0 { return none; }
    let fsize = vec2<f32>(size);
    // Leave the surface by its depth precision and pixel footprint.
    let o = p + n * (0.02 + dist * 0.002);
    let reach = gi.trace.z;
    let jitter = trace_hash(px.yx, light.fog_sampling.x * 16.0 + 3.0).x;
    var lo = 0.0;
    var t = max(0.06, dist * 0.003) * (0.75 + 0.5 * jitter);
    var found = false;
    var escape = 0.0;
    var hi = t;
    var hit = vec3<f32>(0.0);
    for (var k = 0; k < 40; k++) {
        let c = view.view_proj * vec4<f32>(o + r * t, 1.0);
        if c.w <= 1e-4 { break; }
        let ndc = c.xyz / c.w;
        if abs(ndc.x) >= 1.0 || abs(ndc.y) >= 1.0 { break; }
        let sp = vec2<i32>(vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * fsize);
        let d = trace_depth(sp);
        // The scene here is far beyond the ray (sky, or the field through a
        // doorway): remember it. A ray that leaves through an opening then
        // projects onto the wall around it and never hits; it reads what it
        // escaped into instead.
        if d < ndc.z * 0.66 { escape = t; }
        // Reversed infinite Z: the scene is in front of the ray point when
        // d > ndc.z. A candidate: the ray went behind it during this step.
        if d > ndc.z {
            let behind = c.w * (1.0 - ndc.z / d);
            if behind < max(0.1, (t - lo) * 1.2 + c.w * 0.005) {
                // Bisect to the crossing.
                var a = lo;
                var b = t;
                for (var j = 0; j < 6; j++) {
                    let mid = 0.5 * (a + b);
                    let sm = trace_screen(o + r * mid, fsize);
                    if trace_depth(vec2<i32>(sm.xy)) > sm.z { b = mid; } else { a = mid; }
                }
                // A hit only where the ray meets the depth buffer's surface:
                // at a and b it lies within what the ray's own depth change,
                // the surface's depth change across the pixels between them
                // and the depth precision allow. Passing behind a nearer
                // object (its silhouette in front of the ray) leaves a gap of
                // the object's thickness and is no hit.
                let sa = trace_screen(o + r * a, fsize);
                let sb = trace_screen(o + r * b, fsize);
                let cb = clamp(vec2<i32>(sb.xy), vec2<i32>(0), vec2<i32>(size) - 1);
                let surf = trace_world(cb, size);
                let w_surf = surf.w;
                var slope = 0.0;
                for (var e = 0; e < 4; e++) {
                    let off = select(vec2<i32>(select(-1, 1, e == 1), 0), vec2<i32>(0, select(-1, 1, e == 3)), e >= 2);
                    let wn = trace_view_depth(cb + off, size);
                    if wn < 1e8 { slope = max(slope, abs(wn - w_surf)); }
                }
                let moved = length(sb.xy - sa.xy) + 1.0;
                let allowed = abs(sb.w - sa.w) + slope * moved + w_surf * 2e-3;
                let back = sb.w - w_surf;
                let front = trace_view_depth(vec2<i32>(sa.xy), size) - sa.w;
                // The surface must also face the ray (not be seen from behind).
                var facing = true;
                if w_surf < 1e8 {
                    let ns = rsm_normal(cb, size, surf.xyz);
                    facing = all(ns == vec3<f32>(0.0)) || dot(ns, r) < 0.0;
                }
                if back <= allowed && front <= allowed && w_surf < 1e8 && facing {
                    found = true;
                    hi = b;
                    hit = surf.xyz;
                    break;
                }
            }
        }
        lo = t;
        // 20 % per step: 40 steps reach past 250 m.
        t += max(0.06, t * 0.2);
        if t > reach { break; }
    }
    if found {
        // A light's face (EMISSIVE with negative scale): its light reaches
        // this surface as that light's analytic specular, on screen or off,
        // so the ray counts as a miss instead of adding it a second time.
        let sh = trace_screen(o + r * hi, fsize);
        if light_face_at(clamp(vec2<i32>(sh.xy), vec2<i32>(0), vec2<i32>(size) - 1)) { return none; }
    } else if escape <= 0.0 {
        return none;
    } else {
        hi = escape;
        hit = o + r * escape;
    }
    let c = view.view_proj * vec4<f32>(o + r * hi, 1.0);
    let ndc = c.xyz / c.w;
    // Fade at the screen's edges and near the reach.
    var out: MarchHit;
    out.hit = hit;
    out.t = hi;
    out.conf = (1.0 - smoothstep(0.82, 1.0, max(abs(ndc.x), abs(ndc.y)))) * (1.0 - smoothstep(reach * 0.7, reach, hi));
    return out;
}

fn traced_reflection(p: vec3<f32>, n: vec3<f32>, mirror: vec3<f32>, rough: f32, px: vec2<i32>, size: vec2<u32>, dist: f32) -> vec4<f32> {
    if gi.trace.x < 0.5 || rough >= gi.trace.y { return vec4<f32>(0.0); }
    // One mirror ray; the roughness blur is applied at the hit instead, as a
    // cone-traced reflection does. The stochastic path (sssr.wgsl) replaces
    // this for the main surface when it is on; a clear coat keeps it.
    let m = march_hit(p, n, mirror, px, size, dist);
    if m.conf <= 0.0 { return vec4<f32>(0.0); }
    let fsize = vec2<f32>(size);
    let c = view.view_proj * vec4<f32>(m.hit, 1.0);
    let prev = gi.prev_view_proj * vec4<f32>(m.hit, 1.0);
    if prev.w <= 1e-4 { return vec4<f32>(0.0); }
    let prev_ndc = prev.xy / prev.w;
    let edge = max(abs(prev_ndc.x), abs(prev_ndc.y));
    if edge >= 1.0 { return vec4<f32>(0.0); }
    let uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
    let footprint = 2.5 * rough * rough * m.t / max(c.w, 0.1) * 0.7 * fsize.y;
    let levels = f32(textureNumLevels(reflection_history));
    let lod = clamp(log2(max(footprint, 1.0)), 0.0, levels - 1.0);
    let lo_lod = floor(lod);
    var radiance = reflection_level(uv, lo_lod);
    if lod > lo_lod { radiance = mix(radiance, reflection_level(uv, lo_lod + 1.0), lod - lo_lod); }
    if any(radiance != radiance) { return vec4<f32>(0.0); }
    var confidence = m.conf * (1.0 - smoothstep(0.82, 1.0, edge));
    confidence *= 1.0 - smoothstep(gi.trace.y * 0.75, gi.trace.y, rough);
    return vec4<f32>(min(radiance, vec3<f32>(65504.0)), confidence);
}

// ---- Stochastic screen-space reflections (sssr.wgsl resolves them) ----
// One ray per pixel and frame, sampled from the GGX distribution of visible
// normals (Heitz 2018). The pixel's surface, specular weight, environment
// fallback and the hit's screen position go to `sssr_out`; the resolve
// pass reuses each ray for its neighbours, weighted by their BRDF over this
// ray's pdf (Stachowiak 2015).
@group(1) @binding(22) var sssr_out: texture_storage_2d<rgba32uint, write>;

fn sssr_on() -> bool { return gi.trace.x > 1.5; }

// PCG hash (Jarzynski and Olano, "Hash Functions for GPU Rendering", 2020).
fn pcg_hash(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

// A GGX visible normal for view direction `v` (towards the eye) about `n`.
fn sample_vndf(v: vec3<f32>, n: vec3<f32>, alpha: f32, xi: vec2<f32>) -> vec3<f32> {
    let t1 = normalize(select(cross(n, vec3<f32>(0.0, 1.0, 0.0)), cross(n, vec3<f32>(1.0, 0.0, 0.0)), abs(n.y) > 0.9));
    let t2 = cross(n, t1);
    let vl = vec3<f32>(dot(v, t1), dot(v, t2), dot(v, n));
    let vh = normalize(vec3<f32>(alpha * vl.x, alpha * vl.y, vl.z));
    let lensq = vh.x * vh.x + vh.y * vh.y;
    let b1 = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(-vh.y, vh.x, 0.0) / sqrt(max(lensq, 1e-12)), lensq > 0.0);
    let b2 = cross(vh, b1);
    let r = sqrt(xi.x);
    let phi = 2.0 * PI * xi.y;
    let s = 0.5 * (1.0 + vh.z);
    let tx = r * cos(phi);
    let ty = mix(sqrt(max(1.0 - tx * tx, 0.0)), r * sin(phi), s);
    let nh = tx * b1 + ty * b2 + sqrt(max(0.0, 1.0 - tx * tx - ty * ty)) * vh;
    let hl = normalize(vec3<f32>(alpha * nh.x, alpha * nh.y, max(0.0, nh.z)));
    return normalize(t1 * hl.x + t2 * hl.y + n * hl.z);
}

// Shared-exponent RGB, as irradiance_volume's emission: 9-bit mantissas.
fn pack_rgb9e5(c: vec3<f32>) -> u32 {
    let m = max(max(c.x, c.y), max(c.z, 1e-9));
    var e = clamp(i32(floor(log2(m))) + 16, 0, 31);
    var scale = exp2(f32(e) - 24.0);
    if round(m / scale) >= 512.0 && e < 31 { e += 1; scale *= 2.0; }
    let q = vec3<u32>(clamp(round(c / scale), vec3<f32>(0.0), vec3<f32>(511.0)));
    return q.x | (q.y << 9u) | (q.z << 18u) | (u32(e) << 27u);
}
fn unpack_rgb9e5(w: u32) -> vec3<f32> {
    return vec3<f32>(vec3<u32>(w, w >> 9u, w >> 18u) & vec3<u32>(511u)) * exp2(f32(w >> 27u) - 24.0);
}

// The ray for this pixel: march a VNDF sample and store the surface
// (normal, roughness), its specular weight and environment fallback, and
// the hit (its screen position this frame and the march's confidence).
fn sssr_write(px: vec2<i32>, size: vec2<u32>, p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, rough: f32, weight: vec3<f32>, env: vec3<f32>, dist: f32) {
    let alpha = max(rough * rough, 1e-3);
    // White noise per pixel and frame (PCG): interleaved gradient noise is
    // correlated along diagonals, which the neighbour reuse turned into
    // streaks; uncorrelated samples average out in the resolve and over time.
    let seed = pcg_hash(u32(px.x) ^ pcg_hash(u32(px.y) ^ pcg_hash(u32(light.fog_sampling.x * 16.0) + 0x9e3779b9u)));
    let xi = vec2<f32>(f32(seed >> 8u), f32(pcg_hash(seed) >> 8u)) / 16777216.0;
    let h = sample_vndf(v, n, alpha, xi);
    let l = reflect(-v, h);
    let m = march_hit(p, n, l, px, size, dist);
    var hit_uv = vec2<f32>(0.0);
    var conf = 0.0;
    if m.conf > 0.0 {
        let c = view.view_proj * vec4<f32>(m.hit, 1.0);
        hit_uv = clamp(vec2<f32>(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        conf = m.conf;
    }
    let e = oct_encode(n) * 0.5 + 0.5;
    let packed_n = u32(round(e.x * 4095.0)) | (u32(round(e.y * 4095.0)) << 12u) | (u32(round(clamp(rough, 0.0, 1.0) * 255.0)) << 24u);
    // Fade out at the roughness cut, as the single-ray path does.
    let fade = 1.0 - smoothstep(gi.trace.y * 0.75, gi.trace.y, rough);
    textureStore(sssr_out, px, vec4<u32>(packed_n, pack_rgb9e5(max(env, vec3<f32>(0.0))),
        pack4x8unorm(vec4<f32>(clamp(weight, vec3<f32>(0.0), vec3<f32>(1.0)), conf * fade)), pack2x16unorm(hit_uv)));
}

fn vtx(i: u32) -> u32 {
    return i * 8u;
}

fn pos_of(v: u32) -> vec3<f32> {
    return vec3<f32>(vertex_f32(v), vertex_f32(v + 1u), vertex_f32(v + 2u));
}

// Roll changes the light on each blade even when the authored crown
// normal is parallel to the card normal and in-plane swing has no effect.
fn leaf_normal(n: vec3<f32>, face: vec3<f32>, turns: vec2<f32>) -> vec3<f32> {
    if all(turns == vec2<f32>(0.0)) { return n; }
    let tangent = safe_normalize(cross(face, select(vec3<f32>(0.,1.,0.), vec3<f32>(1.,0.,0.), abs(face.y) > 0.9)));
    let axis = 0.58 * turns.x * face + 0.88 * turns.y * tangent;
    return safe_normalize(n + cross(axis, n));
}

// Every vertex of an identified blade carries the same local pivot.
fn source_blade_pose(id: u32, inst: Instance, flags: u32, vertex: u32) -> vec4<f32> {
    if (id & VIRTUAL_MEMBER) != 0u && (flags & LIVE_BLADE_CLUSTER) != 0u {
        let uv = vec2<f32>(vertex_f32(vertex + 6u), vertex_f32(vertex + 7u));
        if live_leaf_uv(uv) {
            let template_id = member_template(instances[member_owner(id)], id);
            return live_leaf_pose(uv, wind_coefficients[template_id].w, vec2<f32>(inst.r0.w, inst.r2.w));
        }
    }
    return vec4<f32>(0.0);
}

fn xform(inst: Instance, p: vec3<f32>) -> vec3<f32> {
    let q = vec4<f32>(p, 1.0);
    return vec3<f32>(dot(inst.r0, q), dot(inst.r1, q), dot(inst.r2, q));
}

fn xform_dir(inst: Instance, d: vec3<f32>, cluster_flags: u32) -> vec3<f32> {
    if (inst.flags & 32u) != 0u || (cluster_flags >> 2u) != 0u {
        // A scaled assembly root followed by rigid child rotations can have
        // non-orthogonal columns. Match the volume's full affine inverse.
        let ax = vec3<f32>(inst.r0.x, inst.r1.x, inst.r2.x);
        let ay = vec3<f32>(inst.r0.y, inst.r1.y, inst.r2.y);
        let az = vec3<f32>(inst.r0.z, inst.r1.z, inst.r2.z);
        let cx = cross(ay, az);
        let cy = cross(az, ax);
        let cz = cross(ax, ay);
        return (cx * d.x + cy * d.y + cz * d.z) / dot(ax, cx);
    }
    // Instance transforms have orthogonal scaled axes. Normals need the
    // inverse transpose, including non-uniformly scaled trees and rocks.
    let ax = vec3<f32>(inst.r0.x, inst.r1.x, inst.r2.x);
    let ay = vec3<f32>(inst.r0.y, inst.r1.y, inst.r2.y);
    let az = vec3<f32>(inst.r0.z, inst.r1.z, inst.r2.z);
    return ax * d.x / max(dot(ax, ax), 1e-8)
        + ay * d.y / max(dot(ay, ay), 1e-8)
        + az * d.z / max(dot(az, az), 1e-8);
}

// A fixed world-direction catalogue, generated from cubemap cells. Neither
// camera translation nor frame/time enters its seed. Sparse points have an
// angular Gaussian footprint, widened by the pixel footprint while preserving
// integrated energy; tiny stars do not randomly blink between single samples.
fn star_hash(value: u32) -> u32 {
    var h = value;
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    return h ^ (h >> 16u);
}
fn star_unit(value: u32) -> f32 { return f32(star_hash(value) >> 8u) / 16777216.0; }

fn night_star_radiance(direction: vec3<f32>) -> vec3<f32> {
    if light.night_stars.x <= 0.0 || direction.y <= 0.015 { return vec3<f32>(0.0); }
    let a = abs(direction);
    var face = 0u;
    var plane: vec2<f32>;
    if a.x >= max(a.y, a.z) {
        face = select(0u, 1u, direction.x < 0.0);
        plane = direction.yz / a.x;
    } else if a.y >= a.z {
        face = select(2u, 3u, direction.y < 0.0);
        plane = direction.xz / a.y;
    } else {
        face = select(4u, 5u, direction.z < 0.0);
        plane = direction.xy / a.z;
    }
    let cell = min(vec2<u32>((plane * 0.5 + 0.5) * 64.0), vec2<u32>(63u));
    let id = (face * 4096u + cell.y * 64u + cell.x) ^ u32(light.night_stars.w);
    // Cubemap solid angle correction avoids denser star clusters at corners.
    let cell_plane = ((vec2<f32>(cell) + 0.5) / 64.0) * 2.0 - 1.0;
    let solid_angle = pow(1.0 + dot(cell_plane, cell_plane), -1.5);
    if star_unit(id) > 0.085 * solid_angle { return vec3<f32>(0.0); }
    let jitter = vec2<f32>(star_unit(id ^ 0x68bc21ebu), star_unit(id ^ 0x02e5be93u));
    // Leave an empty margin at cell edges. The tiny Gaussian support lies
    // inside its cell at normal render sizes, including split-screen input.
    let q = ((vec2<f32>(cell) + 0.25 + 0.5 * jitter) / 64.0) * 2.0 - 1.0;
    let sign = select(1.0, -1.0, (face & 1u) != 0u);
    var centre = vec3<f32>(sign, q.x, q.y);
    if face >= 4u { centre = vec3<f32>(q.x, q.y, sign); }
    else if face >= 2u { centre = vec3<f32>(q.x, sign, q.y); }
    let delta = direction - normalize(centre);
    let angular_sigma = 0.00032;
    let pixel_angle = 1.0 / max(view.cam.w, 1.0);
    let variance = angular_sigma * angular_sigma + pixel_angle * pixel_angle / 12.0;
    let footprint = exp(-0.5 * dot(delta, delta) / variance)
        * angular_sigma * angular_sigma / variance;
    let magnitude = 0.06 + 0.94 * pow(star_unit(id ^ 0x967a889bu), 6.0);
    let colour = mix(vec3<f32>(0.72, 0.84, 1.0), vec3<f32>(1.0, 0.86, 0.72), star_unit(id ^ 0x368cc8b7u));
    let transmission = exp(-light.night_stars.y / max(direction.y, 0.05))
        * smoothstep(0.015, 0.12, direction.y);
    return colour * light.night_stars.x * magnitude * footprint * transmission;
}

// Background only: opaque geometry naturally hides the solar disc. The
// environment bake remains disc-free, avoiding double-counted illumination.
fn solar_disc(direction: vec3<f32>) -> vec3<f32> {
    if light.anim.w == 0.0 || light.sun_dir.w <= 0.0 || light.sun_dir.y <= 0.0 { return vec3<f32>(0.0); }
    let radius = max(light.anim.w, 0.0001);
    let pixel = 1.0 / max(view.cam.w, 1.0);
    let angle = length(direction - light.sun_dir.xyz);
    let disc = 1.0 - smoothstep(max(radius - pixel * 0.7, 0.0), radius + pixel * 0.7, angle);
    // Preserve a finite fp16 HDR buffer, including at extreme solar luminance.
    let radiance = min(light.sun_color.rgb * light.sun_dir.w / (PI * radius * radius), vec3<f32>(60000.0));
    return radiance * disc * clamp(view.fog_cull.z, 0.0, 1.0);
}

fn visible_background_radiance(direction: vec3<f32>) -> vec3<f32> {
    // The solar disc and stars are added after the panorama. Backdrop alpha
    // is the fraction of unoccluded sky at this direction.
    if light.sh[1].w > 0.0 && direction.y >= 0.0 {
        let sky = sky_rgba(direction);
        let visible = clamp(sky.a, 0.0, 1.0);
        let radiance = sky.rgb * light.sky.x + night_star_radiance(direction) * visible + solar_disc(direction) * visible;
        return attenuate_background(direction, min(radiance, vec3<f32>(65504.0)));
    }
    return attenuate_background(direction, min(background_sky(direction) + night_star_radiance(direction) + solar_disc(direction), vec3<f32>(65504.0)));
}

// Irradiance (lux) from the sky for a surface facing n.
// Indoor irradiance probes (irradiance_volume.rs): an ambient cube per grid
// point in `aux`. Returns irradiance and a weight, 1 inside the grid, fading
// to 0 over the outer half cell, 0 without a volume.
fn aux_f32(i: u32) -> f32 { return bitcast<f32>(aux_word(i)); }

// Bullet dents (dents.rs): the aux offset of their grid, 0 for none.
fn view_hf_dents() -> u32 { return gi.hf_dims.w; }

// The craters around p on a ROCK face with geometric normal `face`: a
// ragged paraboloid bowl per dent bends `normal` towards its centre and
// darkens the inside (occlusion), with a paler rim of fresh stone.
// Returns (normal, albedo multiplier).
fn rock_dents(p: vec3<f32>, face: vec3<f32>, normal: vec3<f32>) -> vec4<f32> {
    let o = view_hf_dents();
    let buckets = aux_word(o);
    let index_cap = aux_word(o + 2u);
    let cell_m = aux_f32(o + 3u);
    let c = vec3<i32>(floor(p / cell_m));
    let h = (u32(c.x) * 73856093u) ^ (u32(c.y) * 19349663u) ^ (u32(c.z) * 83492791u);
    let entry = aux_word(o + 4u + (h & (buckets - 1u)));
    let count = min(entry & 255u, 15u);
    if count == 0u { return vec4<f32>(normal, 1.0); }
    var nn = normal;
    var dim = 1.0;
    let list = o + 4u + buckets + (entry >> 8u);
    let dent_base = o + 4u + buckets + index_cap;
    for (var k = 0u; k < count; k++) {
        let i = aux_word(list + k);
        let q = dent_base + i * 4u;
        let centre = vec3<f32>(aux_f32(q), aux_f32(q + 1u), aux_f32(q + 2u));
        let r = aux_f32(q + 3u);
        let v = p - centre;
        let along = dot(v, face);
        if abs(along) > r * 0.6 { continue; }
        let t = v - face * along;
        let d = length(t);
        if d >= r * 1.25 { continue; }
        // Ragged outline: the edge wobbles with the angle around the centre.
        let tx = safe_normalize(cross(face, select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(face.y) > 0.9)));
        let ty = cross(face, tx);
        let a = atan2(dot(t, ty), dot(t, tx));
        let seed = f32(i % 97u) * 1.7;
        let edge = r * (0.82 + 0.13 * sin(a * 3.0 + seed) + 0.08 * sin(a * 7.0 + seed * 2.3) + 0.05 * sin(a * 13.0 + seed * 0.7));
        let x = d / edge;
        if x < 1.0 {
            // Bowl depth 45% of the radius; its slope tips the normal inwards.
            let depth = 0.45;
            let slope = 2.0 * depth * x;
            let inward = select(vec3<f32>(0.0), -t / d, d > 1e-5);
            nn = safe_normalize(nn + inward * slope * 1.6);
            // Pits inside the bowl: chipped facets.
            let grain = sin(a * 5.0 + x * 9.0 + seed) * 0.5 + 0.5;
            dim *= mix(0.42, 1.0, x * x) * mix(0.9, 1.05, grain);
        } else if x < 1.25 {
            // The rim of freshly broken stone, paler than the weathered face.
            let rim = 1.0 - abs(x - 1.08) / 0.17;
            dim *= 1.0 + 0.22 * clamp(rim, 0.0, 1.0);
        }
    }
    return vec4<f32>(nn, dim);
}
// Visibility stores the same scalar in RGB; avoid fetching its duplicate channels.
fn probe_axis(base: u32, visibility: bool) -> vec3<f32> {
    if visibility { return vec3<f32>(aux_f32(base)); }
    return vec3<f32>(aux_f32(base),aux_f32(base+1u),aux_f32(base+2u));
}
fn unpack_sky_transport(word:u32)->vec3<f32> {
    // 9-bit mantissas, shared 4-bit exponent (irradiance_volume::pack_transport).
    return vec3<f32>(f32(word&511u),f32((word>>9u)&511u),f32((word>>18u)&511u))*exp2(f32((word>>27u)&15u)-23.0);
}
struct IrradianceSample { value: vec4<f32>, emission: vec3<f32> }
// The last visibility-tested lookup's coverage: the share of its trilinear
// weight (over probes outside geometry) whose probes see the surface.
var<private> irradiance_coverage: f32;
fn unpack_emission(word: u32) -> vec3<f32> {
    return vec3<f32>(f32(word&511u),f32((word>>9u)&511u),f32((word>>18u)&511u))*exp2(f32(word>>27u)-24.0);
}
// Mode 8 contains a directory of separately streamed world-space mode-7
// grids. The sample, its wall planes and its probes all use the same space.
// A moving skinned mesh can straddle an open doorway. The room's authored
// wall plane is a streaming boundary, while the diffuse field changes over
// the extent of a body. Keep fixed room surfaces on their exact side.
var<private> irradiance_receiver_radius: f32;
var<private> irradiance_boundary_weight: f32;
// How a grid's probes are stored (its header's last word): 0 plain ambient
// cubes, 1 to 7 sky transport of growing detail. IRRADIANCE_UNIFORM is a plain
// grid whose probes are all the same (irradiance_volume::pack).
const IRRADIANCE_UNIFORM: u32 = 9u;
fn irradiance_mode(o: u32) -> u32 {
    let mode = aux_word(o + 7u);
    return select(mode, 0u, mode == IRRADIANCE_UNIFORM);
}
fn irradiance_grid_at(p: vec3<f32>) -> u32 {
    irradiance_boundary_weight = 1.0;
    let root=u32(gi.params.w);
    if !FEATURE_IRRADIANCE || root==0u { return 0u; }
    if aux_word(root+7u)!=8u { return root; }
    let rooms=aux_word(root);
    var best=0.0;
    var found=0u;
    for (var i=0u; i<rooms; i++) {
        let at=root+8u+8u*i;
        let grid=aux_word(at+3u);
        if grid==0u { continue; }
        let low=vec3<f32>(aux_f32(at),aux_f32(at+1u),aux_f32(at+2u));
        let high=vec3<f32>(aux_f32(at+4u),aux_f32(at+5u),aux_f32(at+6u));
        if irradiance_receiver_radius <= 0.0 {
            if all(p>=low) && all(p<=high) { return grid; }
        } else if p.y >= low.y && p.y <= high.y {
            let sides=min(p.xz-low.xz,high.xz-p.xz);
            let w=smoothstep(-irradiance_receiver_radius,irradiance_receiver_radius,min(sides.x,sides.y));
            if w>best { best=w; found=grid; }
        }
    }
    irradiance_boundary_weight=best;
    return found;
}

fn irradiance_sample(p: vec3<f32>, n: vec3<f32>) -> IrradianceSample {
    return irradiance_sample_at(irradiance_grid_at(p),p,p,n);
}
// How far open space joins the probe at grid point `at` to `x` within its
// neighbourhood (room_bake::bake_reach: one bit per voxel of the cells
// around the grid point, four voxels per cell, stored after the offsets),
// interpolated trilinearly between voxel centres so the weight changes
// over a voxel instead of switching at its face.
fn probe_reaches(index: u32, at: vec3<f32>, x: vec3<f32>, dims: vec3<u32>, cell: f32) -> f32 {
    let f = (x - at + cell) / (cell * 0.25) - 0.5;
    let base = vec3<i32>(floor(f));
    let t = f - floor(f);
    let words = u32(gi.trace.w) + dims.x * dims.y * dims.z * 65u + index * 16u;
    var sum = 0.0;
    // A row of eight voxels along x is one byte of a word (bit x + 8 (y % 4),
    // word y / 4 + 2 z): the two x neighbours come from one load.
    for (var c = 0u; c < 4u; c++) {
        let y = base.y + i32(c & 1u);
        let z = base.z + i32(c >> 1u);
        if y < 0 || y >= 8 || z < 0 || z >= 8 { continue; }
        let row = (aux_word(words + u32(y / 4 + 2 * z)) >> (8u * u32(y % 4))) & 255u;
        var r = 0.0;
        if base.x >= 0 && base.x < 8 { r += f32((row >> u32(base.x)) & 1u) * (1.0 - t.x); }
        if base.x + 1 >= 0 && base.x + 1 < 8 { r += f32((row >> u32(base.x + 1)) & 1u) * t.x; }
        sum += r * select(1.0 - t.y, t.y, (c & 1u) != 0u) * select(1.0 - t.z, t.z, (c >> 1u) != 0u);
    }
    return sum;
}
// How probe `index`'s three values (q0 0: the sky transport, 3: the
// emission) change over `dp` from its grid point, for the three axes the
// normal picks (`axis`, three words per axis) weighted by n2: its gradients
// (irradiance_volume::pack_gradients, half floats, 54 words per probe).
fn probe_slope(gradients: u32, index: u32, axis: vec3<u32>, q0: u32, n2: vec3<f32>, dp: vec3<f32>) -> vec3<f32> {
    let base = gradients + 1u + index * 54u;
    var out = vec3<f32>(0.0);
    for (var k = 0u; k < 3u; k++) {
        // An axis the normal does not face adds nothing (a wall faces one).
        if n2[k] <= 0.0 { continue; }
        let a = axis[k] / 3u;
        var r = vec3<f32>(0.0);
        for (var j = 0u; j < 9u; j++) {
            let h = (a * 6u + q0) * 3u + j;
            let pair = unpack2x16float(aux_word(base + h / 2u));
            r[j / 3u] += select(pair.x, pair.y, (h & 1u) == 1u) * dp[j % 3u];
        }
        out += r * n2[k];
    }
    return out;
}
// A probe's offset from its grid point (room_bake::pack_offsets), stored
// after the visibility maps: three 10-bit signed fractions of half a cell.
fn probe_offset(index: u32, dims: vec3<u32>, cell: f32) -> vec3<f32> {
    let w = aux_word(u32(gi.trace.w) + dims.x * dims.y * dims.z * 64u + index);
    let q = vec3<f32>(f32(w & 1023u), f32((w >> 10u) & 1023u), f32((w >> 20u) & 1023u));
    return (q - 512.0) / 511.0 * (0.5 * cell);
}

// DDGI-style probe visibility (room_bake::bake_visibility): per probe an
// 8x8 octahedral map of the mean and mean squared distance to the nearest
// surface, in aux at gi.trace.w (0: none). How much probe `index` at `probe`
// sees the point `x`: 1 in front of the nearest surface along that
// direction, falling off by Chebyshev's bound behind it (cubed, as DDGI).
fn probe_sees(index: u32, probe: vec3<f32>, x: vec3<f32>) -> f32 {
    let d = x - probe;
    let dist = length(d);
    if dist < 1e-4 { return 1.0; }
    let dir = d / dist;
    var e = dir.xy / (abs(dir.x) + abs(dir.y) + abs(dir.z));
    if dir.z < 0.0 {
        e = (1.0 - abs(e.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), e >= vec2<f32>(0.0));
    }
    // Bilinear over the 8x8 map (texel centres; clamped at its border): a
    // nearest texel showed its facets as a sawtooth edge on the walls.
    let st = clamp(e * 4.0 + 3.5, vec2<f32>(0.0), vec2<f32>(7.0));
    let t0 = vec2<u32>(min(floor(st), vec2<f32>(6.0)));
    let fr = st - vec2<f32>(t0);
    let at = u32(gi.trace.w) + index * 64u + t0.y * 8u + t0.x;
    let m = mix(mix(unpack2x16float(aux_word(at)), unpack2x16float(aux_word(at + 1u)), fr.x),
        mix(unpack2x16float(aux_word(at + 8u)), unpack2x16float(aux_word(at + 9u)), fr.x), fr.y);
    if m.x <= 0.0 { return 0.0; }
    if dist <= m.x { return 1.0; }
    let variance = abs(m.y - m.x * m.x) + 1e-4;
    let behind = dist - m.x;
    let p = variance / (variance + behind * behind);
    return p * p * p;
}


// `irradiance_sample` with the trilinear weights taken at `p` and the wall
// tests (backface, separation planes) at `surface`: a lookup point moved
// along the surface (jitter) must not validate probes behind a wall the
// move crossed.
fn irradiance_sample_at(o: u32, p: vec3<f32>, surface: vec3<f32>, n: vec3<f32>) -> IrradianceSample {
    // Plane tests blend over 15 cm, but only 2 cm for a moved lookup: its
    // weights reach probes the blend would let through at a corner.
    let soft=select(0.15,0.02,any(p!=surface));
    let ddgi=gi.trace.w>0.5;
    if !FEATURE_IRRADIANCE || o == 0u { return IrradianceSample(vec4<f32>(0.0),vec3<f32>(0.0)); }
    let transport = irradiance_mode(o) >= 2u;
    let sun_transport = irradiance_mode(o) == 3u;
    let visibility = irradiance_mode(o) >= 1u;
    let origin = vec3<f32>(aux_f32(o), aux_f32(o + 1u), aux_f32(o + 2u));
    let cell = aux_f32(o + 3u);
    let dims = vec3<u32>(aux_word(o + 4u), aux_word(o + 5u), aux_word(o + 6u));
    let f = (p - origin) / cell;
    let last = vec3<f32>(dims - vec3<u32>(1u));
    let outside = max(max(-f, f - last), vec3<f32>(0.0));
    let weight = irradiance_boundary_weight * clamp(1.0 - max(outside.x, max(outside.y, outside.z)) * 2.0, 0.0, 1.0);
    if weight <= 0.0 { return IrradianceSample(vec4<f32>(0.0),vec3<f32>(0.0)); }
    let fc = clamp(f, vec3<f32>(0.0), last);
    let cell0 = min(floor(fc), last - 1.0);
    let t = fc - cell0;
    let n2 = n * n;
    let axis = vec3<u32>(select(1u, 0u, n.x >= 0.0), select(3u, 2u, n.y >= 0.0), select(5u, 4u, n.z >= 0.0)) * 3u;
    if aux_word(o + 7u) == IRRADIANCE_UNIFORM {
        let e = probe_axis(o + 8u + axis.x, false) * n2.x + probe_axis(o + 8u + axis.y, false) * n2.y + probe_axis(o + 8u + axis.z, false) * n2.z;
        return IrradianceSample(vec4<f32>(e / max(n2.x + n2.y + n2.z, 1e-12), weight), vec3<f32>(0.0));
    }
    if visibility {
        // Trilinear over the cell's eight probes. A probe counts only if it
        // is on the shaded side: in front of the surface (backface weight,
        // as DDGI does) and, with separation planes, on the same side of its
        // nearest wall. Without that a point in a room's corner blends in
        // the probes outside the walls and glows with outdoor light.
        var value=vec3<f32>(0.0);
        var emission=vec3<f32>(0.0);
        var valid_weight=0.0;
        // Without the separation planes, as a fallback: a gap behind
        // furniture can have every probe across some plane.
        var loose=vec3<f32>(0.0);
        var loose_emission=vec3<f32>(0.0);
        var loose_weight=0.0;
        let mode=aux_word(o+7u);
        // Probe gradients (irradiance_volume::pack_gradients), after the
        // reach masks: header 1 when uploaded.
        let gradients=u32(gi.trace.w)+dims.x*dims.y*dims.z*81u;
        let smooth_weights=ddgi&&!GI_PHONE&&aux_word(gradients)==1u;
        let ts=t*t*(3.0-2.0*t);
        for(var c=0u;c<8u;c++) {
            let corner=vec3<u32>(c&1u,(c>>1u)&1u,(c>>2u)&1u);
            // With gradients C1 weights (each probe's value is continued
            // along its gradient, below), else trilinear.
            let w3=select(1.0-select(t,ts,smooth_weights),select(t,ts,smooth_weights),corner==vec3<u32>(1u));
            let g=vec3<u32>(cell0)+corner;
            // The probe where it was baked: its grid point, moved out of
            // geometry (room_bake::probe_positions) when visibility is on.
            let probe=origin+vec3<f32>(g)*cell+select(vec3<f32>(0.0),probe_offset(g.x+g.y*dims.x+g.z*dims.x*dims.y,dims,cell),ddgi);
            let to_probe=probe-surface;
            let facing=dot(to_probe,n)/max(length(to_probe),1e-4);
            // Probes just behind the surface still count a little (a wall's
            // own probes sit in it); far behind it they do not.
            let backface=clamp(facing*2.0+1.0,0.0,1.0);
            var blend_weight=w3.x*w3.y*w3.z*(backface*backface+1e-4);
            let base=o+8u+(g.x+g.y*dims.x+g.z*dims.x*dims.y)*18u;
            let index=g.x+g.y*dims.x+g.z*dims.x*dims.y;
            if ddgi {
                // DDGI: a smooth backface weight and the probe's own view of
                // the (normal-biased) point instead of per-cell wall tests.
                let wrap=(facing+1.0)*0.5;
                blend_weight=w3.x*w3.y*w3.z*(wrap*wrap+0.2);
            }
            if mode>=4u {
                var valid=select(1.0,0.0,(aux_word(base)&0x80000000u)!=0u);
                // With visibility, the fallback below uses only probes that reach
                // the point through open space (a probe outdoors behind the wall
                // must not light a room whatever else fails).
                if ddgi && !GI_PHONE { valid*=probe_reaches(index,origin+vec3<f32>(g)*cell,surface+n*(0.3*cell),dims,cell); }
                let inside=valid;
                if ddgi {
                    if !GI_PHONE { valid*=probe_sees(index,probe,surface+n*(0.3*cell)); }
                } else if mode==5u {
                    let plane=vec4<f32>(aux_f32(base+1u),aux_f32(base+2u),aux_f32(base+4u),aux_f32(base+5u));
                    // Zero plane passes through. Blend over 15 cm to avoid a hard edge.
                    valid*=smoothstep(-soft,0.0,dot(plane.xyz,surface)+plane.w);
                }
                if mode==7u {
                    let plane=vec4<f32>(aux_f32(base+2u),aux_f32(base+5u),aux_f32(base+8u),aux_f32(base+11u));
                    if !ddgi { valid*=smoothstep(-soft,0.0,dot(plane.xyz,surface)+plane.w); }
                    var e=unpack_emission(aux_word(base+axis.x+1u))*n2.x
                        +unpack_emission(aux_word(base+axis.y+1u))*n2.y
                        +unpack_emission(aux_word(base+axis.z+1u))*n2.z;
                    if smooth_weights && blend_weight*inside > 0.0 { e+=probe_slope(gradients,index,axis,3u,n2,p-(origin+vec3<f32>(g)*cell)); }
                    emission+=e*blend_weight*valid;
                    loose_emission+=e*blend_weight*inside;
                }
                var v=unpack_sky_transport(aux_word(base+axis.x))*n2.x
                    +unpack_sky_transport(aux_word(base+axis.y))*n2.y
                    +unpack_sky_transport(aux_word(base+axis.z))*n2.z;
                // Only for a probe that counts (those behind a wall do not).
                if smooth_weights && blend_weight*inside > 0.0 { v+=probe_slope(gradients,index,axis,0u,n2,p-(origin+vec3<f32>(g)*cell)); }
                value+=v*blend_weight*valid;
                valid_weight+=blend_weight*valid;
                loose+=v*blend_weight*inside;
                loose_weight+=blend_weight*inside;
                continue;
            }
            let v=vec3<f32>(aux_f32(base+axis.x),aux_f32(base+axis.y),aux_f32(base+axis.z));
            var valid=1.0; var bounce_value=0.0; var sun_value=0.0;
            if transport {
                valid=aux_f32(base+2u);
                if sun_transport {
                    valid=select(0.0,1.0,valid<1.5);
                    sun_value=dot(vec3<f32>(aux_f32(base+axis.x+2u),aux_f32(base+axis.y+2u),aux_f32(base+axis.z+2u)),n2);
                }
                let b=vec3<f32>(aux_f32(base+axis.x+1u),aux_f32(base+axis.y+1u),aux_f32(base+axis.z+1u));
                bounce_value=dot(b,n2);
            }
            value+=vec3<f32>(dot(v,n2),bounce_value,sun_value)*blend_weight*valid;
            valid_weight+=blend_weight*valid;
        }
        irradiance_coverage=select(0.0,valid_weight/loose_weight,loose_weight>0.0);
        if valid_weight<1e-3*max(loose_weight,1e-5) {
            // Every probe is across a wall: use those merely outside
            // geometry, and if none is, call the point unlit (inside a
            // probe volume dark is the safe guess, open sky the worst).
            // A moved (jittered) lookup says so instead (weight -1): the
            // caller looks up the unmoved point, where the walls hold.
            if any(p!=surface) { return IrradianceSample(vec4<f32>(0.0,0.0,0.0,-1.0),vec3<f32>(0.0)); }
            if loose_weight<1e-5 { return IrradianceSample(vec4<f32>(0.0,0.0,0.0,weight),vec3<f32>(0.0)); }
            value=loose; emission=loose_emission; valid_weight=loose_weight;
        }
        value/=max(dot(n2,vec3<f32>(1.0)),1e-12)*valid_weight;
        return IrradianceSample(vec4<f32>(value,weight),emission/(max(dot(n2,vec3<f32>(1.0)),1e-12)*valid_weight));
    }
    var e = vec3<f32>(0.0);
    for (var c = 0u; c < 8u; c++) {
        let corner = vec3<u32>(c & 1u, (c >> 1u) & 1u, (c >> 2u) & 1u);
        let w3 = select(1.0 - t, t, corner == vec3<u32>(1u));
        let g = vec3<u32>(cell0) + corner;
        let base = o + 8u + (g.x + g.y * dims.x + g.z * dims.x * dims.y) * 18u;
        let ex = probe_axis(base + axis.x, visibility);
        let ey = probe_axis(base + axis.y, visibility);
        let ez = probe_axis(base + axis.z, visibility);
        e += (ex * n2.x + ey * n2.y + ez * n2.z) * (w3.x * w3.y * w3.z);
    }
    return IrradianceSample(vec4<f32>(e / max(n2.x + n2.y + n2.z, 1e-12), weight),vec3<f32>(0.0));
}

fn irradiance_volume(p: vec3<f32>,n: vec3<f32>) -> vec4<f32> { return irradiance_sample(p,n).value; }

// The probe lookup filtered in the surface's plane: four lookups at fixed
// offsets of 0.35 of a cell around the point, averaged. Trilinear
// interpolation over 0.5 m probes shows the cells as steps and creases
// where neighbouring probes differ; the filter widens it into a smooth one.
// It used to be one lookup moved per pixel and frame that only TAA averaged
// into this (without TAA the steps showed, with it the noise widened TAA's
// clip box and so its ghosting). The offsets stay in the plane and well
// under the wall thickness the probe layout asks for.
// Each moved lookup: trilinear weights at the moved point, the wall tests
// at the surface point. Near a corner the offset can cross into the
// neighbouring wall; tested there, probes on that wall's far side (outdoors,
// the next room) would pass and the edge showed as a bright dotted line.
fn jittered_irradiance(p: vec3<f32>, px: vec2<i32>, visibility_n: vec3<f32>, n: vec3<f32>) -> IrradianceSample {
    let o = irradiance_grid_at(p);
    if o == 0u { return IrradianceSample(vec4<f32>(0.0),vec3<f32>(0.0)); }
    let t1 = normalize(select(cross(visibility_n, vec3<f32>(0.0, 1.0, 0.0)), cross(visibility_n, vec3<f32>(1.0, 0.0, 0.0)), abs(visibility_n.y) > 0.9));
    let t2 = cross(visibility_n, t1);
    let radius = irradiance_filter_radius(o);
    if radius <= 0.0 || aux_word(o + 7u) == IRRADIANCE_UNIFORM {
        irradiance_coverage = 1.0;
        return irradiance_sample_at(o, p, p, n);
    }
    // The unmoved lookup, made once when a tap needs it.
    var plain = IrradianceSample(vec4<f32>(0.0), vec3<f32>(0.0));
    var have_plain = false;
    var sum = IrradianceSample(vec4<f32>(0.0), vec3<f32>(0.0));
    for (var k = 0u; k < 4u; k++) {
        // A rotated grid: the four taps cover both axes at four positions.
        let xi = array<vec2<f32>, 4>(vec2(-0.25, -0.75), vec2(0.75, -0.25), vec2(0.25, 0.75), vec2(-0.75, 0.25))[k];
        let tap = irradiance_tap(o, p, p + (t1 * xi.x + t2 * xi.y) * radius, n);
        var s = tap.sample;
        if tap.coverage < 1.0 {
            if !have_plain { irradiance_coverage = 1.0; plain = irradiance_sample_at(o, p, p, n); have_plain = true; }
            // A moved lookup that fails (weight -1) is the unmoved one; with
            // DDGI it speaks for p only with the share of its weight whose
            // probes see p, the unmoved lookup the rest (on an open wall the
            // share is 1 and the blur stays symmetric).
            s = IrradianceSample(mix(plain.value, s.value, tap.coverage), mix(plain.emission, s.emission, tap.coverage));
        }
        sum = IrradianceSample(sum.value + s.value * 0.25, sum.emission + s.emission * 0.25);
    }
    return sum;
}

struct IrradianceTap { sample: IrradianceSample, coverage: f32 }

// One moved lookup of `jittered_irradiance`: its sample and how much of it
// counts (0: use the unmoved lookup instead).
fn irradiance_tap(o: u32, p: vec3<f32>, moved_to: vec3<f32>, n: vec3<f32>) -> IrradianceTap {
    var q = moved_to;
    // A move into another probe cell is kept only if none of that cell's
    // probes is inside geometry; otherwise it stays in the plain point's
    // cell (the same eight probes, only their weights move). At a corner the
    // next cell holds the adjoining wall's probes and those beyond it, which
    // showed as a bright dotted line along every edge of a room; in open
    // space the move still blurs the cell steps.
    if FEATURE_IRRADIANCE && irradiance_mode(o) >= 4u && gi.trace.w <= 0.5 {
        let origin = vec3<f32>(aux_f32(o), aux_f32(o + 1u), aux_f32(o + 2u));
        let cell = aux_f32(o + 3u);
        let dims = vec3<u32>(aux_word(o + 4u), aux_word(o + 5u), aux_word(o + 6u));
        let last = vec3<f32>(dims - vec3<u32>(1u));
        let c = min(floor(clamp((p - origin) / cell, vec3<f32>(0.0), last)), last - 1.0);
        let cq = min(floor(clamp((q - origin) / cell, vec3<f32>(0.0), last)), last - 1.0);
        if any(cq != c) {
            var buried = false;
            for (var k = 0u; k < 8u; k++) {
                let g = vec3<u32>(cq) + vec3<u32>(k & 1u, (k >> 1u) & 1u, (k >> 2u) & 1u);
                if (aux_word(o + 8u + (g.x + g.y * dims.x + g.z * dims.x * dims.y) * 18u) & 0x80000000u) != 0u { buried = true; }
            }
            if buried { q = origin + clamp((q - origin) / cell, c + 0.001, c + 0.999) * cell; }
        }
    }
    irradiance_coverage = 1.0;
    let moved = irradiance_sample_at(o, q, p, n);
    if moved.value.w < 0.0 { return IrradianceTap(moved, 0.0); }
    if gi.trace.w > 0.5 && any(q != p) { return IrradianceTap(moved, clamp(irradiance_coverage, 0.0, 1.0)); }
    return IrradianceTap(moved, 1.0);
}

// How far the probe filter reaches: 0.35 of a cell. Streamed rooms can use
// metre-scale cells and a single coarse preview: there it stays near the
// receiving surface instead of reaching across a doorway or an entire
// ceiling panel.
fn irradiance_filter_radius(o: u32) -> f32 {
    if !FEATURE_IRRADIANCE || o == 0u { return 0.0; }
    // Gradient probes already reconstruct a smooth field. One centred
    // evaluation preserves the wall tests and the local gradient, without
    // spreading a lit patch over four more points. Keep the planar filter
    // for trilinear grids, including streamed rooms.
    if light.fog_sampling.y == 0.0 && !GI_PHONE && gi.trace.w > 0.5 {
        let count = aux_word(o + 4u) * aux_word(o + 5u) * aux_word(o + 6u);
        if aux_word(u32(gi.trace.w) + count * 81u) == 1u { return 0.0; }
    }
    var radius = 0.35 * aux_f32(o + 3u);
    if aux_word(u32(gi.params.w) + 7u) == 8u { radius = min(radius, 0.18); }
    return radius;
}

// Light returned by the surroundings, as strong as the sky light that gets
// here (canopy_light). Leaves, bark and ground share it: with full sky for
// leaves at any depth, low plants in deep shade were the brightest green in
// the picture (Joep, 22 December). A leaf passes the mean of its two sides.
fn surface_bounce(sky_vis: f32, shadow: f32) -> vec3<f32> {
    let sky = gi.bounce.w * sky_vis;
    return gi.bounce.rgb * (sky + light.sun_dir.w * max(light.sun_dir.y, 0.0) * shadow);
}

// The sky model's lower hemisphere assumes sunlit ground. An open view
// down a shaded trunk cannot add more sky than reaches it from above.
fn leaf_sky(front: f32, back: f32, ny: f32) -> vec2<f32> {
    let access = vec2<f32>(front, back);
    let down = max(vec2<f32>(-ny, ny), vec2<f32>(0.0));
    return access - down * max(access - access.yx, vec2<f32>(0.0));
}

/// Light scattered down through a closed canopy comes mostly from above: a
/// share for a broad leaf's side facing `n`, its mean over all sides 1.
fn canopy_bounce(ny: f32, broad: f32, sky: vec2<f32>) -> f32 {
    return 1.0 + 0.6 * ny * broad * (1.0 - clamp(max(sky.x, sky.y), 0.0, 1.0));
}

/// The part of `sky_irradiance(n)` that does not reach a thing standing on
/// baked terrain at `p`. The baked sky knows no land: its lower half is
/// ground in full sun and its horizon is open. In a valley in the shade of a
/// mountain both are wrong, and walls, which see little else, shone. Looks
/// at the terrain left and right of where the surface faces: near by for the
/// ground it sees, farther out for the slopes that hide the sky, with the sun
/// that is baked on them. The land itself and its plants keep the open sky.
fn land_shade(p: vec3<f32>, n: vec3<f32>, flags: u32) -> vec3<f32> {
    let albedo = vec3<f32>(light.sh[2].w, light.sh[3].w, light.sh[4].w);
    let side = length(n.xz);
    if world_visibility.params.w <= 0.5 || (flags & (1u | 2u | 4u | 8u | 64u | 512u)) != 0u || side < 0.05 || albedo.g <= 0.0 { return vec3<f32>(0.0); }
    let sun = light.sun_color.rgb * light.sun_dir.w * max(light.sun_dir.y, 0.0);
    let up = sky_irradiance(vec3<f32>(0.0, 1.0, 0.0));
    let f = n.xz / side;
    var ground_lit = world_terrain_baked_height_sun(p.xz).y;
    var hidden = 0.0;
    var slope_lit = 0.0;
    for (var k = -1.0; k < 2.0; k += 2.0) {
        let d = (f + k * vec2<f32>(-f.y, f.x)) * 0.7071;
        let near = world_terrain_baked_height_sun(p.xz + d * 80.0);
        let mid = world_terrain_baked_height_sun(p.xz + d * 300.0);
        let far = world_terrain_baked_height_sun(p.xz + d * 1000.0);
        ground_lit += near.y;
        let t = max(max((mid.x - p.y) / 300.0, (far.x - p.y) / 1000.0), 0.0);
        // Share of an even sky's light on a wall that comes from below the
        // slope's edge.
        let share = (atan(t) + t / (1.0 + t * t)) * 0.63662 * 0.5;
        hidden += share;
        slope_lit += share * 0.5 * (mid.y + far.y);
    }
    let below = (0.5 - 0.5 * n.y) * (1.0 - ground_lit / 3.0);
    // The slope gives back what falls on it, like the ground.
    let behind = max(up * hidden - albedo * (up * hidden + sun * slope_lit), vec3<f32>(0.0)) * 0.5 * side;
    return albedo * sun * below + behind;
}

fn sky_irradiance(n: vec3<f32>) -> vec3<f32> {
    let c1 = 0.429043;
    let c2 = 0.511664;
    let c3 = 0.743125;
    let c4 = 0.886227;
    let c5 = 0.247708;
    let s = light.sh;
    let e = c1 * s[8].rgb * (n.x * n.x - n.y * n.y) + c3 * s[6].rgb * n.z * n.z + c4 * s[0].rgb - c5 * s[6].rgb
        + 2.0 * c1 * (s[4].rgb * n.x * n.y + s[7].rgb * n.x * n.z + s[5].rgb * n.y * n.z)
        + 2.0 * c2 * (s[3].rgb * n.x + s[1].rgb * n.y + s[2].rgb * n.z);
    return max(e, vec3<f32>(0.0));
}

// Explicit 4x4 footprint equals the old 3x3 bilinear comparison kernel.
// Each comparison uses the actual receiving triangle's depth at THAT texel,
// instead of pushing every possible caster away by its unbounded slope.
var<private> sun_receiver_tri: array<vec3<f32>,3>;
var<private> sun_receiver_tri_set: bool;
var<private> sun_receiver_error: f32;
// The shaded point of skin, lifted from its flat triangle onto the rounded
// surface the vertex normals describe: what the sun has to reach.
var<private> skin_round: vec3<f32>;
// How sharply the skin bends there, in radians to the metre.
var<private> skin_bend: f32;
fn shadow_cross2(a:vec2<f32>,b:vec2<f32>)->f32 { return a.x*b.y-a.y*b.x; }
fn shadow_triangle_contains(q:vec2<f32>,a:vec2<f32>,b:vec2<f32>,c:vec2<f32>,orientation:f32)->bool {
    return shadow_cross2(b-a,q-a)*orientation>=0.0
        && shadow_cross2(c-b,q-b)*orientation>=0.0
        && shadow_cross2(a-c,q-c)*orientation>=0.0;
}
fn shadow_filter_plane(map: texture_depth_2d, projection: mat4x4<f32>, world_texel: f32, p: vec3<f32>, plane_n: vec3<f32>) -> f32 {
    let c = projection * vec4<f32>(p, 1.0);
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if !all(abs(c) < vec4<f32>(1e20)) || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || c.z < 0.0 || c.z > 1.0 { return 1.0; }
    let size = vec2<i32>(textureDimensions(map));
    let q = uv * vec2<f32>(size) - 0.5;
    let base = vec2<i32>(floor(q));
    let f = fract(q);
    let wx = vec4<f32>(1.0-f.x, 1.0, 1.0, f.x) / 3.0;
    let wy = vec4<f32>(1.0-f.y, 1.0, 1.0, f.y) / 3.0;
    let row_x = vec3<f32>(projection[0].x, projection[1].x, projection[2].x);
    let row_y = vec3<f32>(projection[0].y, projection[1].y, projection[2].y);
    let row_z = vec3<f32>(projection[0].z, projection[1].z, projection[2].z);
    let denominator = dot(plane_n, -normalize(row_z));
    var gradient = vec2<f32>(0.0);
    // Zero means no actual triangle plane was supplied (volume/transparency).
    // A nearly sun-parallel plane has no stable depth function; use a centred
    // comparison, never an arbitrary metre-scale bias or unsafe division.
    if all(abs(plane_n) < vec3<f32>(1e10)) && dot(plane_n,plane_n) > 1e-12
        && abs(denominator) > 1e-4 && dot(row_x,row_x) > 1e-20 && dot(row_y,row_y) > 1e-20 {
        gradient = vec2<f32>(dot(plane_n,normalize(row_x)), -dot(plane_n,normalize(row_y)))
            * (world_texel * length(row_z) / denominator);
    }
    // f32 projection roundoff, in normalized depth. Unlike slope bias this
    // grows only with arithmetic precision, not the receiving/casting slope.
    let epsilon = 4.7683716e-7 * (dot(abs(row_z),abs(p)) + abs(projection[3].z) + 1.0);
    let clipped = sun_receiver_tri_set && dot(plane_n,plane_n)>1e-12;
    var triangle:array<vec2<f32>,3>;
    var orientation=0.0;
    if clipped {
        for(var i=0;i<3;i++) {
            let vertex=projection*vec4<f32>(sun_receiver_tri[i],1.0);
            triangle[i]=(vertex.xy*vec2<f32>(0.5,-0.5)+0.5)*vec2<f32>(size)-0.5;
        }
        orientation=sign(shadow_cross2(triangle[1]-triangle[0],triangle[2]-triangle[0]));
    }
    var lit = 0.0;
    var total = 0.0;
    for (var y=0; y<4; y++) { for (var x=0; x<4; x++) {
        let pixel = clamp(base + vec2<i32>(x-1,y-1), vec2<i32>(0), size-1);
        // A plane is valid only inside its actual triangle. Extrapolating it
        // into a neighbouring concave face creates false triangle-wire shadow
        // even with identical source geometry and infinite numeric precision.
        if clipped && (orientation==0.0 || !shadow_triangle_contains(vec2<f32>(pixel),triangle[0],triangle[1],triangle[2],orientation)) { continue; }
        let delta = vec2<f32>(pixel) - q;
        let reference = c.z + dot(gradient,delta) - epsilon;
        let depth = textureLoad(map,pixel,0);
        let weight=wx[x]*wy[y];
        lit += weight * select(0.0,1.0,reference <= depth);
        total += weight;
    }}
    if total>1e-8 {return lit/total;}
    // Subtexel / edge-on triangles may contain no shadow-map sample centre.
    // Fall back to ONE nearest depth sample at the actual receiver depth.
    // This has <=half-texel quantization per axis and may alias; it cannot
    // invent an arbitrarily extrapolated plane or force an unoccluded result.
    let nearest=clamp(vec2<i32>(floor(q+0.5)),vec2<i32>(0),size-1);
    return select(0.0,1.0,c.z-epsilon<=textureLoad(map,nearest,0));
}

fn shadow_filter(map: texture_depth_2d, projection: mat4x4<f32>, world_texel: f32, p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>) -> f32 {
    if light.near_shadow.w > 0.5 { return shadow_filter_plane(map,projection,world_texel,p,plane_n); }
    let biased = p + n * world_texel * 1.5 + light.sun_dir.xyz * world_texel;
    let c = projection * vec4<f32>(biased, 1.0);
    let uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || c.z < 0.0 || c.z > 1.0 {
        return 1.0;
    }
    // A tent four texels wide (Castano, "Shadow Mapping Summary"): as sharp as
    // nine taps in a square, which drew leaf shadows in blocks.
    let size = vec2<f32>(textureDimensions(map));
    let at = uv * size + 0.5;
    let s = fract(at);
    let base = floor(at) - 0.5;
    let w0 = 3.0 - 2.0 * s;
    let w1 = 1.0 + 2.0 * s;
    let t0 = (base + (2.0 - s) / w0 - 1.0) / size;
    let t1 = (base + s / w1 + 1.0) / size;
    return (w0.x * w0.y * textureSampleCompareLevel(map, shadow_samp, t0, c.z)
        + w1.x * w0.y * textureSampleCompareLevel(map, shadow_samp, vec2<f32>(t1.x, t0.y), c.z)
        + w0.x * w1.y * textureSampleCompareLevel(map, shadow_samp, vec2<f32>(t0.x, t1.y), c.z)
        + w1.x * w1.y * textureSampleCompareLevel(map, shadow_samp, t1, c.z)) / 16.0;
}

// The same on a sun clipmap level (near_shadow_tex layer `layer`).
fn shadow_filter_plane_layer(map: texture_depth_2d_array, layer: i32, projection: mat4x4<f32>, world_texel: f32, p: vec3<f32>, plane_n: vec3<f32>) -> f32 {
    let c = projection * vec4<f32>(p, 1.0);
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if !all(abs(c) < vec4<f32>(1e20)) || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || c.z < 0.0 || c.z > 1.0 { return 1.0; }
    let size = vec2<i32>(textureDimensions(map));
    let q = uv * vec2<f32>(size) - 0.5;
    let base = vec2<i32>(floor(q));
    let f = fract(q);
    let wx = vec4<f32>(1.0-f.x, 1.0, 1.0, f.x) / 3.0;
    let wy = vec4<f32>(1.0-f.y, 1.0, 1.0, f.y) / 3.0;
    let row_x = vec3<f32>(projection[0].x, projection[1].x, projection[2].x);
    let row_y = vec3<f32>(projection[0].y, projection[1].y, projection[2].y);
    let row_z = vec3<f32>(projection[0].z, projection[1].z, projection[2].z);
    let denominator = dot(plane_n, -normalize(row_z));
    var gradient = vec2<f32>(0.0);
    // Zero means no actual triangle plane was supplied (volume/transparency).
    // A nearly sun-parallel plane has no stable depth function; use a centred
    // comparison, never an arbitrary metre-scale bias or unsafe division.
    if all(abs(plane_n) < vec3<f32>(1e10)) && dot(plane_n,plane_n) > 1e-12
        && abs(denominator) > 1e-4 && dot(row_x,row_x) > 1e-20 && dot(row_y,row_y) > 1e-20 {
        gradient = vec2<f32>(dot(plane_n,normalize(row_x)), -dot(plane_n,normalize(row_y)))
            * (world_texel * length(row_z) / denominator);
    }
    // f32 projection roundoff, in normalized depth. Unlike slope bias this
    // grows only with arithmetic precision, not the receiving/casting slope.
    let epsilon = 4.7683716e-7 * (dot(abs(row_z),abs(p)) + abs(projection[3].z) + 1.0);
    let clipped = sun_receiver_tri_set && dot(plane_n,plane_n)>1e-12;
    var triangle:array<vec2<f32>,3>;
    var orientation=0.0;
    if clipped {
        for(var i=0;i<3;i++) {
            let vertex=projection*vec4<f32>(sun_receiver_tri[i],1.0);
            triangle[i]=(vertex.xy*vec2<f32>(0.5,-0.5)+0.5)*vec2<f32>(size)-0.5;
        }
        orientation=sign(shadow_cross2(triangle[1]-triangle[0],triangle[2]-triangle[0]));
    }
    var lit = 0.0;
    var total = 0.0;
    for (var y=0; y<4; y++) { for (var x=0; x<4; x++) {
        let pixel = clamp(base + vec2<i32>(x-1,y-1), vec2<i32>(0), size-1);
        // A plane is valid only inside its actual triangle. Extrapolating it
        // into a neighbouring concave face creates false triangle-wire shadow
        // even with identical source geometry and infinite numeric precision.
        if clipped && (orientation==0.0 || !shadow_triangle_contains(vec2<f32>(pixel),triangle[0],triangle[1],triangle[2],orientation)) { continue; }
        let delta = vec2<f32>(pixel) - q;
        let reference = c.z + dot(gradient,delta) - epsilon;
        let depth = textureLoad(map,pixel,layer,0);
        let weight=wx[x]*wy[y];
        lit += weight * select(0.0,1.0,reference <= depth);
        total += weight;
    }}
    if total>1e-8 {return lit/total;}
    // Subtexel / edge-on triangles may contain no shadow-map sample centre.
    // Fall back to ONE nearest depth sample at the actual receiver depth.
    // This has <=half-texel quantization per axis and may alias; it cannot
    // invent an arbitrarily extrapolated plane or force an unoccluded result.
    let nearest=clamp(vec2<i32>(floor(q+0.5)),vec2<i32>(0),size-1);
    return select(0.0,1.0,c.z-epsilon<=textureLoad(map,nearest,layer,0));
}

fn shadow_filter_layer(map: texture_depth_2d_array, layer: i32, projection: mat4x4<f32>, world_texel: f32, p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>) -> f32 {
    if light.near_shadow.w > 0.5 { return shadow_filter_plane_layer(map,layer,projection,world_texel,p,plane_n); }
    let biased = p + n * world_texel * 1.5 + light.sun_dir.xyz * world_texel;
    let c = projection * vec4<f32>(biased, 1.0);
    let uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || c.z < 0.0 || c.z > 1.0 {
        return 1.0;
    }
    // The tent of shadow_filter.
    let size = vec2<f32>(textureDimensions(map));
    let at = uv * size + 0.5;
    let s = fract(at);
    let base = floor(at) - 0.5;
    let w0 = 3.0 - 2.0 * s;
    let w1 = 1.0 + 2.0 * s;
    let t0 = (base + (2.0 - s) / w0 - 1.0) / size;
    let t1 = (base + s / w1 + 1.0) / size;
    return (w0.x * w0.y * textureSampleCompareLevel(map, shadow_samp, t0, layer, c.z)
        + w1.x * w0.y * textureSampleCompareLevel(map, shadow_samp, vec2<f32>(t1.x, t0.y), layer, c.z)
        + w0.x * w1.y * textureSampleCompareLevel(map, shadow_samp, vec2<f32>(t0.x, t1.y), layer, c.z)
        + w1.x * w1.y * textureSampleCompareLevel(map, shadow_samp, t1, layer, c.z)) / 16.0;
}

fn sun_coverage_fade(projection: mat4x4<f32>, p: vec3<f32>, blend_start: f32) -> f32 {
    let c = projection * vec4<f32>(p, 1.0);
    let edge = max(abs(c.x), abs(c.y));
    let depth_edge = max(1.0 - c.z / 0.05, 1.0 - (1.0 - c.z) / 0.05);
    return max(smoothstep(blend_start, 1.0, edge), smoothstep(0.0, 1.0, depth_edge));
}

// How far p has left the shared sun map (1: all the way). frame.rs sets where
// that starts: SHARED_SUN_FADE, or SUN_AREA_FADE for a fixed area.
fn shared_sun_fade(p: vec3<f32>) -> f32 {
    return sun_coverage_fade(light.shadow_view_proj, p, light.near_levels.w);
}

// Stage-wide texels can span metres. Evaluate receiver depth at each tap,
// instead of comparing sloped ground to a single centre depth (striped acne).
fn stage_sun_visibility(p:vec3<f32>,plane_n:vec3<f32>)->f32 {
    let projection=far_sun.view_proj;
    let c=projection*vec4<f32>(p,1.);
    let size=vec2<i32>(textureDimensions(far_sun_tex));
    let q=(c.xy*vec2<f32>(.5,-.5)+.5)*vec2<f32>(size)-.5;
    let base=vec2<i32>(floor(q));let f=fract(q);
    let row_x=vec3<f32>(projection[0].x,projection[1].x,projection[2].x);
    let row_y=vec3<f32>(projection[0].y,projection[1].y,projection[2].y);
    let row_z=vec3<f32>(projection[0].z,projection[1].z,projection[2].z);
    let denominator=dot(plane_n,-normalize(row_z));var gradient=vec2<f32>(0.);
    if dot(plane_n,plane_n)>1e-12 && abs(denominator)>1e-4 {
        gradient=vec2<f32>(dot(plane_n,normalize(row_x)),-dot(plane_n,normalize(row_y)))
            *(far_sun.params.x*length(row_z)/denominator);
    }
    // Include projection XY roundoff propagated through the receiver slope.
    // At grazing sunlight a sub-millipixel XY error is larger than depth ULPs.
    let xy_error=4.7683716e-7*vec2<f32>(size)*(vec2<f32>(dot(abs(row_x),abs(p)),dot(abs(row_y),abs(p)))+abs(projection[3].xy)+1.);
    // Visible and cached meshes can use different cuts of the LOD tree.
    // Their measured error bounds prevent their own hills from becoming dark
    // triangle patches. This disappears with source geometry on both sides.
    let geometry_error=sun_receiver_error+max(0.,far_sun.params.w-1.)*far_sun.params.x;
    let epsilon=4.7683716e-7*(dot(abs(row_z),abs(p))+abs(projection[3].z)+1.)+dot(abs(gradient),xy_error)+length(row_z)*geometry_error;
    let clipped=sun_receiver_tri_set && dot(plane_n,plane_n)>1e-12;
    var triangle:array<vec2<f32>,3>;var orientation=0.;
    if clipped {
        for(var i=0;i<3;i++) {
            let vertex=projection*vec4<f32>(sun_receiver_tri[i],1.);
            triangle[i]=(vertex.xy*vec2<f32>(.5,-.5)+.5)*vec2<f32>(size)-.5;
        }
        orientation=sign(shadow_cross2(triangle[1]-triangle[0],triangle[2]-triangle[0]));
    }
    // A 4x4 tent (two texels each way) instead of a 2x2 bilinear footprint:
    // with metre-wide texels the bilinear edge stair-stepped into sharp,
    // jagged teeth on far canyon walls (Joep, 10 December 2026).
    // Taps past the receiver's own triangle count too, on its plane with room
    // for a fold of the ground there (a texel's worth of depth). Leaving them
    // out gave every triangle of a hill its own answer, and a tree's shadow
    // edge fell apart into lit and dark triangles. Not on faces steep to the
    // sun, whose plane runs away within a texel.
    let fold=far_sun.params.x*length(row_z);
    let gentle=dot(gradient,gradient)<4.*fold*fold;
    var lit=0.;var total=0.;
    for(var y=-1;y<3;y++){for(var x=-1;x<3;x++){
        let pixel=clamp(base+vec2<i32>(x,y),vec2<i32>(0),size-1);
        let outside=clipped && (orientation==0. || !shadow_triangle_contains(vec2<f32>(pixel),triangle[0],triangle[1],triangle[2],orientation));
        if outside && !gentle {continue;}
        let away=abs(vec2<f32>(base+vec2<i32>(x,y))-q);
        let weight=max(0.,2.-away.x)*max(0.,2.-away.y);
        let reference=c.z+dot(gradient,vec2<f32>(pixel)-q)-epsilon-select(0.,fold,outside);
        lit+=weight*select(0.,1.,reference<=textureLoad(far_sun_tex,pixel,0,0));total+=weight;
    }}
    if total>1e-8 {return lit/total;}
    // Receiver triangle smaller than a texel: no tap centre inside it. The
    // nearest texel still sits up to half a texel off, so carry the receiver
    // plane there too; without it steep walls went dark one whole triangle
    // at a time (Joep's "triangle shadows", 10 December 2026).
    let nearest=clamp(vec2<i32>(floor(q+.5)),vec2<i32>(0),size-1);
    let reference=c.z+dot(gradient,vec2<f32>(nearest)-q)-epsilon;
    return select(0.,1.,reference<=textureLoad(far_sun_tex,nearest,0,0));
}

// Distant ground: the sun march of `distant_sun_visibility`, interpolated
// from terrain_coarse's quads (in the terrain shader only).
var<private> coarse_sun_transmittance: f32 = 1.0;
// The pixel shows terrain (terrain_flags), set by `pixel_point`.
var<private> terrain_pixel: bool = false;
fn distant_sun_visibility(p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>) -> f32 {
    if FEATURE_FOLIAGE_PAGES {
        let page=foliage_page_visibility(p,n,plane_n);
        if page.y>0.5 {return page.x;}
    }
    var fade = 1.0;
    var mapped = 1.0;
    if far_sun.params.z > 0.5 {
        fade = sun_coverage_fade(far_sun.view_proj, p, far_sun.params.y);
        if fade < 1.0 {
            // The old per-texel offset becomes metres on a stage-wide map and
            // pushes receivers through their own crowns. Keep numerical bias
            // in world units and use one bilinear comparison footprint: the
            // map already integrates a much larger area than the close maps.
            // Compact architectural caches need half a texel of geometric
            // normal bias on grazing roofs; keep the forest policy unchanged.
            let architecture = far_sun.params.w > 0.5;
            // The compact woodland map resolves individual leaf cards.
            // Offset by most of a texel to avoid striping on those cards.
            let bias = select(min(0.06, far_sun.params.x * select(0.1, 0.5, architecture)),
                              min(0.35, far_sun.params.x * 0.8), far_sun.params.w < 0.0);
            let receiver_n = select(n, plane_n, architecture);
            let c = far_sun.view_proj * vec4<f32>(p + (receiver_n + light.sun_dir.xyz) * bias, 1.0);
            let uv = c.xy * vec2<f32>(0.5,-0.5) + 0.5;
            if far_sun.params.w>0.5 {mapped=stage_sun_visibility(p,plane_n);}
            else {mapped = textureSampleCompareLevel(far_sun_tex, shadow_samp, uv, 0, c.z);}
        }
        // The woodland cache contains trees only. Keep the existing
        // distant terrain and canopy blockers in scenes that have them.
        if fade <= 0.0 && far_sun.params.w >= 0.0 { return mapped; }
    }
    var fallback = 1.0;
    // vol_dims.w bit 4: no foliage and no heightfield, the march returns 1.
    if TERRAIN_COARSE && SHADE_CLASS != 2u && terrain_pixel {
        // Terrain pixels take the march from terrain_coarse's quads
        // (SHADE_CLASS 1: compiled out of that shader).
        fallback = coarse_sun_transmittance;
    } else if gi.vol_dims.w != 0u && (gi.vol_dims.w & 4u) == 0u {
        fallback = transmittance(p + n * 0.2, light.sun_dir.xyz, 50.0);
    }
    if far_sun.params.w < 0.0 { mapped = min(mapped, fallback); }
    return mix(mapped, fallback, fade);
}

// Detail follows each camera but its texels remain fixed in world space.
// Blend the shared maps before adding the near detail, so a camera
// near the shared-map edge cannot overwrite a valid car shadow with foliage.
fn near_level_projection(k: i32) -> mat4x4<f32> {
    if k == 0 { return light.near_shadow_view_proj; }
    return light.near_levels_view_proj[k - 1];
}
// How much sun clipmap level k covers p: round, wide fade (light-space
// radius, 0.45 to 0.95 of the half extent): a square edge 20 % wide showed
// the map's outline on the ground where sharp voxel shadows met the soft
// shared map.
fn near_level_weight(k: i32, p: vec3<f32>) -> f32 {
    let c = near_level_projection(k) * vec4<f32>(p, 1.0);
    if c.z < 0.0 || c.z > 1.0 { return 0.0; }
    var weight = 1.0 - smoothstep(light.near_shadow.y, 0.95, length(c.xy));
    // A close level of the clipmap is for what is close. Its box runs through
    // the whole scene along the sun, so without this the ground 400 m under an
    // aircraft reads the 3 m level, which then has to follow every leaf there.
    if light.near_levels.y > 0.5 {
        let extent = near_level_extent(k);
        if extent <= SUN_CLOSE_LEVEL_M {
            let along = abs(dot(p - view.cam.xyz, light.sun_dir.xyz)) / extent;
            weight *= 1.0 - smoothstep(SUN_CLOSE_DEPTH * 0.7, SUN_CLOSE_DEPTH, along);
        }
    }
    return weight;
}
// As frame.rs: NEAR_SHADOW_EXTENT (with room for rounding) and SwayingCasters::DEPTH.
const SUN_CLOSE_LEVEL_M: f32 = 24.5;
const SUN_CLOSE_DEPTH: f32 = 3.0;
// Half extent of sun clipmap level k in metres, from its projection: the
// levels need not double (frame.rs CLOSE_LADDER).
fn near_level_extent(k: i32) -> f32 {
    let m = near_level_projection(k);
    return 1.0 / max(length(vec3<f32>(m[0].x, m[1].x, m[2].x)), 1e-12);
}
// World size of one of its texels.
fn near_level_texel(k: i32) -> f32 {
    return 2.0 * near_level_extent(k) / f32(textureDimensions(near_shadow_tex).x);
}
// Match frame.rs near_level_voxel_m and SHARED_SUN_VOXEL_M. Offset
// each shadow lookup toward its own cell plane before blending levels.
// Virtual leaves and their voxel replacements share the same casters.
const NEAR_SUN_VOXEL_M: f32 = 0.25;
const SUN_VOXEL_BIAS: f32 = 0.75;
// A leaf card's own tree shades it. The usual bias grows with the texel, and
// on a level with half-metre texels it lifts the leaf clear out of its crown.
const LEAF_SUN_BIAS_M: f32 = 0.15;
var<private> sun_leaf_receiver: bool;
fn near_level_visibility(k: i32, p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>, voxel_receiver: bool) -> f32 {
    let texel = near_level_texel(k);
    var receiver = p;
    if voxel_receiver {
        let level = max(round(log2(near_level_extent(k) / 24.0)), 0.0);
        let cell = NEAR_SUN_VOXEL_M * pow(1.41421356, level) * select(1.0, 1.42, level >= 3.0);
        // This is the bias for the splat plane. The mesh normal bias
        // would move the receiver past other leaves on coarse levels.
        receiver += light.sun_dir.xyz * (SUN_VOXEL_BIAS * min(cell, 0.5));
    }
    let lift = select(texel, min(texel, LEAF_SUN_BIAS_M), sun_leaf_receiver);
    let bias = select(lift, 0.0, voxel_receiver && light.near_shadow.w <= 0.5);
    return shadow_filter_layer(near_shadow_tex, k, near_level_projection(k), bias, receiver, n, plane_n);
}
// How fully the sun clipmap's levels cover p (0 when near maps are off).
fn sun_clipmap_cover(p: vec3<f32>) -> f32 {
    let levels = select(0, i32(light.near_levels.x), light.near_shadow.z > 0.5);
    var cover = 0.0;
    for (var k = 0; k < levels; k++) { cover = max(cover, near_level_weight(k, p)); }
    return cover;
}
// How fully the sharp sun maps cover p: the near clipmap levels when on,
// else the near part of the shared map (inside its coverage fade).
fn near_sharp_cover(p: vec3<f32>) -> f32 {
    // Within FAR_TREE_SHADOW_MIN_M the sun maps keep the trees' shadows:
    // the per-tree cones up close read as stepped triangles on the grass
    // (Joep, 9 November, 150-500 m from the camera).
    let near = 1.0 - smoothstep(FAR_TREE_SHADOW_MIN_M, FAR_TREE_SHADOW_MIN_M * 1.3, distance(p.xz, view.cam.xz));
    if near >= 1.0 { return 1.0; }
    return max(near, near_sharp_cover_maps(p));
}
fn near_sharp_cover_maps(p: vec3<f32>) -> f32 {
    let levels = select(0, i32(light.near_levels.x), light.near_shadow.z > 0.5);
    var w = 0.0;
    for (var k = 0; k < levels; k++) { w = max(w, near_level_weight(k, p)); }
    if levels > 0 && light.near_levels.y > 0.5 { return w; }
    return max(w, 1.0 - smoothstep(FAR_TREE_SHADOW_FROM, 1.0, max(abs((light.shadow_view_proj * vec4<f32>(p, 1.0)).x), abs((light.shadow_view_proj * vec4<f32>(p, 1.0)).y))));
}
// KERN_FAR_TREE_SHADOWS=0: the coarse maps shade the far forest ground.
override FAR_TREE_SHADOWS: bool = true;
// Off where the sun maps reach every drawn tree (frame.rs sun_maps_reach_the_trees).
override FAR_TREE_CAST: bool = true;
// Where in the shared map (its clip-space radius) per-tree ground shadows
// start to take over.
override FAR_TREE_SHADOW_FROM: f32 = 0.35;
// Metres from the camera within which per-tree ground shadows never draw.
override FAR_TREE_SHADOW_MIN_M: f32 = 800.0;
// Share of a voxel cell's own sun march kept where the sun clipmap covers it
// (shade_voxel; KERN_VOXEL_OWN_IN_CLIPMAP).
override VOXEL_OWN_IN_CLIPMAP: f32 = 0.0;
// far_tree_cast for this pixel's terrain (-1: none, or not evaluated).
var<private> far_tree_shadow: f32 = -1.0;

// Metres from p up the sun ray to the top of the separate levels' sun box
// (at least 3, for a receiver outside it).
fn near_box_top(p: vec3<f32>) -> f32 {
    let m = light.near_shadow_view_proj;
    let depth = vec3<f32>(m[0].z, m[1].z, m[2].z);
    return max(3.0, (dot(depth, p) + m[3].z) / max(length(depth), 1e-12));
}

fn shadow_detail_receiver(p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>, voxel_receiver: bool) -> f32 {
    // The finest clipmap level that covers p in full; coarser ones only
    // matter outside it.
    let levels = select(0, i32(light.near_levels.x), light.near_shadow.z > 0.5);
    var full = levels;
    var weights = array<f32, 8>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (var k = 0; k < levels; k++) {
        weights[k] = near_level_weight(k, p);
        if weights[k] >= 1.0 { full = k; break; }
    }
    // A separate level holds every caster up to the top of its sun box, some
    // 400 m up the ray. The shared map only adds what stands past that top:
    // asked any closer it would overrule the level with its own coarser copy
    // of the same trees and close the light between them (Sideways, four
    // views). For both full and partial levels, so the sample contributes on
    // both sides of each full-coverage boundary. The unified clipmap already
    // covers the scene's entire sun depth.
    var blocker = 1.0;
    if light.near_levels.y < 0.5 && levels > 0 && (full < levels || weights[levels - 1] > 0.0) {
        let past = p + light.sun_dir.xyz * near_box_top(p);
        if (light.shadow_view_proj * vec4<f32>(past, 1.0)).z > 0.0 {
            blocker = shadow_filter(shadow_tex, light.shadow_view_proj, light.sky.w, past, n, plane_n);
        }
    }
    var vis = 1.0;
    if full < levels {
        vis = min(blocker, near_level_visibility(full, p, n, plane_n, voxel_receiver));
    } else {
        let receiver = select(p, p + light.sun_dir.xyz * (0.5 * SUN_VOXEL_BIAS), voxel_receiver);
        vis = shadow_filter(shadow_tex, light.shadow_view_proj, light.sky.w, receiver, n, plane_n);
        // The outer map uses actual alpha-tested tree geometry, not the coarse
        // density field that wrongly buried sunlit crowns in their own shadow.
        // Over the outer part of the map (55 % of it round the views): sharp tree shadows thin out into the
        // coarse distant field instead of meeting it at a line.
        let coverage_fade = shared_sun_fade(p);
        if coverage_fade > 0.0 && (far_sun.params.z > 0.5 || sun_pages_counts().z != 0u || gi.vol_dims.w != 0u) {
            vis = mix(vis, distant_sun_visibility(p,n,plane_n), coverage_fade);
        }
    }
    // Finer levels that cover p in part, coarsest first.
    for (var k = min(full, levels) - 1; k >= 0; k--) {
        if weights[k] > 0.0 {
            let detail = min(blocker, near_level_visibility(k, p, n, plane_n, voxel_receiver));
            vis = mix(vis, detail, weights[k]);
        }
    }
    return vis;
}

// The renderer reserves night_stars.z for this execution policy. Diagnostics
// retain their shadow queries at zero lux; ambient/contact/reflection paths do
// not use this guard. Keep the predicate aligned with frame.rs.
fn sun_visibility_required() -> bool {
    // The finite lower bound also keeps -infinity on the conservative path;
    // NaN fails the conjunction, exactly as the host's is_finite predicate.
    return light.night_stars.z < 0.5
        || !(light.sun_dir.w <= 0.0 && light.sun_dir.w >= -3.4028234663852886e38)
        || light.sky.z != 0.0;
}

// Coverage of the camera's detailed map never removes a world terrain blocker.
fn shadow_at_surface(p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>, representation_error:f32) -> f32 {
    return shadow_at_caster(p,n,plane_n,representation_error,false);
}
fn shadow_at_caster(p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>, representation_error:f32, voxel_receiver: bool) -> f32 {
    if !sun_visibility_required() { return 1.0; }
    let detail=shadow_detail_receiver(p,n,plane_n,voxel_receiver);
    if detail<=0.0 {return 0.0;}
    // Disabled world terrain visibility answers 1 (fully visible).
    if !FEATURE_WORLD_TERRAIN { return detail; }
    return min(detail,world_terrain_sun_visibility(p,n,representation_error));
}

fn shadow_at_receiver(p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>) -> f32 {
    return shadow_at_surface(p,n,plane_n,0.0);
}

fn shadow_at(p: vec3<f32>, n: vec3<f32>) -> f32 {
    return shadow_at_receiver(p,n,vec3<f32>(0.0));
}
fn shadow_at_plane(p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>) -> f32 {
    return shadow_at_receiver(p,n,plane_n);
}

fn tex(layer: i32, uv: vec2<f32>, lod: f32) -> vec4<f32> {
    return textureSampleLevel(albedo, samp, uv, layer, max(lod, albedo_lod_floor(layer)));
}

// The surface's footprint across one pixel, from ray differentials: the
// rays through the next pixel right and down, hit on the triangle's plane.
struct Footprint {
    dx: vec3<f32>,
    dy: vec3<f32>,
};

var<private> fp: Footprint;

fn set_pixel_footprint(ndc:vec2<f32>, p:vec3<f32>, geo_n:vec3<f32>, dist:f32) {
    // Ray differentials: where the neighbouring pixels' rays meet this
    // triangle's plane. Gives exact, anisotropic texture footprints.
    let px_x = view.inv_view_proj * vec4<f32>(ndc + vec2<f32>(2.0 * view.size.z * block_step, 0.0), 1e-4, 1.0);
    let px_y = view.inv_view_proj * vec4<f32>(ndc - vec2<f32>(0.0, 2.0 * view.size.w * block_step), 1e-4, 1.0);
    let dir_x = normalize(px_x.xyz / px_x.w - view.cam.xyz);
    let dir_y = normalize(px_y.xyz / px_y.w - view.cam.xyz);
    let plane_d = dot(p - view.cam.xyz, geo_n);
    let hit_x = view.cam.xyz + dir_x * (plane_d / select(dot(dir_x, geo_n), 1e-6, abs(dot(dir_x, geo_n)) < 1e-6));
    let hit_y = view.cam.xyz + dir_y * (plane_d / select(dot(dir_y, geo_n), 1e-6, abs(dot(dir_y, geo_n)) < 1e-6));
    let reach = dist * 0.05 + 0.05; // grazing hits run off towards infinity
    fp.dx = clamp(hit_x - p, vec3<f32>(-reach), vec3<f32>(reach));
    fp.dy = clamp(hit_y - p, vec3<f32>(-reach), vec3<f32>(reach));
}

fn track_tile(key:vec2<i32>)->vec4<i32> {
    var h=(bitcast<u32>(key.x)*0x9e3779b9u) ^ (bitcast<u32>(key.y)*0x85ebca6bu);
    h^=h>>16u;h*=0x7feb352du;h^=h>>15u;
    for(var probe=0u;probe<8u;probe++) {
        let index=(h+probe)&0xffffu;
        let entry=textureLoad(track_lookup,vec2<i32>(i32(index&255u),i32(index>>8u)),0);
        if entry.z==0 {return vec4<i32>(0);}
        if entry.z>0 && all(entry.xy==key) {return entry;}
        // z=-1 is an evicted tombstone: a later colliding identity remains
        // reachable, but stale page contents can never match a world tile.
    }
    return vec4<i32>(0);
}
fn track_material(p:vec3<f32>)->vec2<f32> {
    let footprint=max(length(fp.dx.xz),length(fp.dy.xz));
    let filtered=1.0-smoothstep(0.12,0.60,footprint);
    if filtered<=0.0 {return vec2<f32>(0);}
    let q=p.xz/0.08-0.5;let base=vec2<i32>(floor(q));let f=fract(q);
    let key=vec2<i32>(floor(vec2<f32>(base)/128.0));
    let initial=track_tile(key);
    if initial.z==0 && all(base-key*128<vec2<i32>(127)) {return vec2<f32>(0);}
    var result=vec2<f32>(0);
    for(var y=0;y<2;y++) {for(var x=0;x<2;x++) {
        let pixel=base+vec2<i32>(x,y);let tile=vec2<i32>(floor(vec2<f32>(pixel)/128.0));
        var entry=initial;if any(tile!=key) {entry=track_tile(tile);}
        if entry.z<=0 {continue;}
        let slot=u32(entry.z-1);let local=pixel-tile*128;
        let address=vec2<i32>(i32(slot%32u)*128,i32(slot/32u)*128)+local;
        let data=textureLoad(track_atlas,address,0);
        if max(data.r,data.g)<=0.0 {continue;}
        let height=bitcast<f32>(entry.w)+((data.b*255.0+data.a*65280.0)/65535.0*2.0-1.0)*64.0;
        let clip=clamp(1.0-(abs(p.y-height)-0.08)/0.08,0.0,1.0);
        let weight=select(1.0-f.x,f.x,x==1)*select(1.0-f.y,f.y,y==1);
        result+=data.rg*(clip*weight);
    }}
    return result*filtered;
}

// Sample with the true texture-space gradients (anisotropic filtering):
// uv = (world position projected on `ax`, `ay`) / scale.
fn tex_w(layer: i32, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec4<f32> {
    let k = albedo_grad(layer, gx, gy);
    return textureSampleGrad(albedo, samp, uv, layer, gx * k, gy * k);
}

fn tex_xz(layer: i32, uv: vec2<f32>, scale: f32) -> vec4<f32> {
    return tex_w(layer, uv, fp.dx.xz / scale, fp.dy.xz / scale);
}

// Tangent-space normal (xy in -1..1) of layer l, sampled like the albedo.
fn nrm(l: i32, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec2<f32> {
    let k = normal_grad(l, gx, gy);
    return textureSampleGrad(normal_tex, samp, uv, l, gx * k, gy * k).xy * 2.0 - 1.0;
}

// The same with the map's alpha in z and its blue in w.
fn nrm_a(l: i32, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec4<f32> {
    let k = normal_grad(l, gx, gy);
    let t = textureSampleGrad(normal_tex, samp, uv, l, gx * k, gy * k);
    return vec4<f32>(t.xy * 2.0 - 1.0, t.a, t.b);
}

// Occlusion, roughness and metalness factors of layer l's material map
// (glTF packing), sampled like the albedo; white when it has none.
fn orm_w(l: i32, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec3<f32> {
    let at = layer_map(l).x;
    if at == 0u { return vec3<f32>(1.0); }
    let k = normal_grad(l, gx, gy);
    return textureSampleGrad(normal_tex, samp, uv, i32(at - 1u), gx * k, gy * k).rgb;
}

// The material map in a triplanar mapping (`triplanar` below, unrotated).
fn triplanar_orm(l: i32, p: vec3<f32>, tw: vec3<f32>, scale: f32) -> vec3<f32> {
    if layer_map(l).x == 0u { return vec3<f32>(1.0); }
    let k = 1.0 / scale;
    return orm_w(l, p.zy * k, fp.dx.zy * k, fp.dy.zy * k) * tw.x + orm_w(l, p.xz * k, fp.dx.xz * k, fp.dy.xz * k) * tw.y
        + orm_w(l, p.xy * k, fp.dx.xy * k, fp.dy.xy * k) * tw.z;
}

fn nrm_xz(l: i32, uv: vec2<f32>, scale: f32) -> vec2<f32> {
    return nrm(l, uv, fp.dx.xz / scale, fp.dy.xz / scale);
}

fn safe_normalize(v: vec3<f32>) -> vec3<f32> {
    return v / max(length(v), 1e-6);
}

// Bend n by a tangent-space normal xy. t = dP/du and b = -dP/dv: OpenGL
// normal maps (Godot's) point green towards the image's top row.
fn perturb(n: vec3<f32>, xy: vec2<f32>, t: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    let tt = safe_normalize(t - n * dot(n, t));
    let bb = safe_normalize(b - n * dot(n, b));
    let z = sqrt(max(1.0 - dot(xy, xy), 0.0));
    return safe_normalize(tt * xy.x + bb * xy.y + n * z);
}

// The normal map in the planar xz mapping: u along +x, v along +z.
fn perturb_xz(n: vec3<f32>, xy: vec2<f32>) -> vec3<f32> {
    return perturb(n, xy, vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, -1.0));
}

// Triplanar normal map, matching `triplanar` below. A sample taken at
// rot * uv turns back with rot (the v flip makes the inverse rot again).
fn triplanar_n(l: i32, p: vec3<f32>, n: vec3<f32>, tw: vec3<f32>, scale: f32, rot: mat2x2<f32>, shift: f32) -> vec3<f32> {
    let k = 1.0 / scale;
    let x = rot * nrm(l, rot * p.zy * k + shift, rot * fp.dx.zy * k, rot * fp.dy.zy * k);
    let y = rot * nrm(l, rot * p.xz * k + shift, rot * fp.dx.xz * k, rot * fp.dy.xz * k);
    let z = rot * nrm(l, rot * p.xy * k + shift, rot * fp.dx.xy * k, rot * fp.dy.xy * k);
    let nx = perturb(n, x, vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, -1.0, 0.0));
    let ny = perturb(n, y, vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, -1.0));
    let nz = perturb(n, z, vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, -1.0, 0.0));
    return safe_normalize(nx * tw.x + ny * tw.y + nz * tw.z);
}

// World directions of the mesh uv on a triangle: (dP/du, -dP/dv).
fn uv_frame(e1: vec3<f32>, e2: vec3<f32>, vi: array<u32, 3>) -> array<vec3<f32>, 2> {
    let uv0 = vec2<f32>(vertex_f32(vi[0] + 6u), vertex_f32(vi[0] + 7u));
    let d1 = vec2<f32>(vertex_f32(vi[1] + 6u), vertex_f32(vi[1] + 7u)) - uv0;
    let d2 = vec2<f32>(vertex_f32(vi[2] + 6u), vertex_f32(vi[2] + 7u)) - uv0;
    let det = d1.x * d2.y - d2.x * d1.y;
    let r = select(1.0 / det, 0.0, abs(det) < 1e-12);
    let dpdu = (e1 * d2.y - e2 * d1.y) * r;
    let dpdv = (e2 * d1.x - e1 * d2.x) * r;
    return array<vec3<f32>, 2>(dpdu, -dpdv);
}

// Triplanar: three planar projections of `scale` metres, blended by tw.
fn triplanar(l: i32, p: vec3<f32>, tw: vec3<f32>, scale: f32, rot: mat2x2<f32>, shift: f32) -> vec3<f32> {
    let k = 1.0 / scale;
    let x = tex_w(l, rot * p.zy * k + shift, rot * fp.dx.zy * k, rot * fp.dy.zy * k).rgb;
    let y = tex_w(l, rot * p.xz * k + shift, rot * fp.dx.xz * k, rot * fp.dy.xz * k).rgb;
    let z = tex_w(l, rot * p.xy * k + shift, rot * fp.dx.xy * k, rot * fp.dy.xy * k).rgb;
    return x * tw.x + y * tw.y + z * tw.z;
}

// The change in the mesh uv for a step d on the triangle (p0, e1, e2).
fn uv_at(d: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, vi: array<u32, 3>) -> vec2<f32> {
    let d00 = dot(e1, e1);
    let d01 = dot(e1, e2);
    let d11 = dot(e2, e2);
    let d20 = dot(d, e1);
    let d21 = dot(d, e2);
    let den = d00 * d11 - d01 * d01;
    let inv = select(1.0 / den, 0.0, abs(den) < 1e-20);
    let b1 = (d11 * d20 - d01 * d21) * inv;
    let b2 = (d00 * d21 - d01 * d20) * inv;
    let uv0 = vec2<f32>(vertex_f32(vi[0] + 6u), vertex_f32(vi[0] + 7u));
    let uv1 = vec2<f32>(vertex_f32(vi[1] + 6u), vertex_f32(vi[1] + 7u));
    let uv2 = vec2<f32>(vertex_f32(vi[2] + 6u), vertex_f32(vi[2] + 7u));
    return (uv1 - uv0) * b1 + (uv2 - uv0) * b2;
}

const TURN: mat2x2<f32> = mat2x2<f32>(vec2<f32>(0.8, 0.6), vec2<f32>(-0.6, 0.8));

fn fbm(p: vec2<f32>) -> f32 {
    return vnoise(p) * 0.55 + vnoise(p * 2.1) * 0.3 + vnoise(p * 4.3) * 0.15;
}

// Two world-anchored texture variants, shared by color and normal maps.
// The previous second sample enlarged every texture 4.3x as the camera moved
// away. Mountains exposed that repeat, and camera distance changed the soil.
// Adjacent hashed variants use the SAME physical texel scale. A smooth scalar
// noise field chooses their blend, so no square tile boundary is introduced.
// There are still two texture reads per layer, and filtering uses each rotated
// footprint rather than differentiating the discontinuous variant index.
struct TerrainMapping {
    a: mat2x2<f32>,
    b: mat2x2<f32>,
    offset_a: vec2<f32>,
    offset_b: vec2<f32>,
    blend: f32,
};

fn terrain_turn(index: f32) -> mat2x2<f32> {
    let angle = hash2(vec2<f32>(index, 37.0)) * 6.2831853;
    let cs = cos(angle);
    let sn = sin(angle);
    return mat2x2<f32>(cs, sn, -sn, cs);
}

fn terrain_mapping(p: vec3<f32>) -> TerrainMapping {
    let selector = fbm((p.xz + p.yy * vec2<f32>(0.31, -0.23)) / 19.0 + 13.0) * 16.0;
    let index = floor(selector);
    var mapping: TerrainMapping;
    mapping.a = terrain_turn(index);
    mapping.b = terrain_turn(index + 1.0);
    mapping.offset_a = vec2<f32>(hash2(vec2<f32>(index, 11.0)), hash2(vec2<f32>(index, 23.0)));
    mapping.offset_b = vec2<f32>(hash2(vec2<f32>(index + 1.0, 11.0)), hash2(vec2<f32>(index + 1.0, 23.0)));
    mapping.blend = smoothstep(0.15, 0.85, fract(selector));
    return mapping;
}

// Away from a seam between two turns only one of them is sampled.
fn terrain_layer_normal(l: i32, uv: vec2<f32>, scale: f32, mapping: TerrainMapping) -> vec2<f32> {
    var a = vec2<f32>(0.0);
    var b = vec2<f32>(0.0);
    if mapping.blend < 1.0 { a = mapping.a * nrm(l, mapping.a * uv / scale + mapping.offset_a, mapping.a * fp.dx.xz / scale, mapping.a * fp.dy.xz / scale); }
    if mapping.blend > 0.0 { b = mapping.b * nrm(l, mapping.b * uv / scale + mapping.offset_b, mapping.b * fp.dx.xz / scale, mapping.b * fp.dy.xz / scale); }
    return mix(a, b, mapping.blend);
}

fn terrain_layer(l: i32, uv: vec2<f32>, scale: f32, mapping: TerrainMapping) -> vec3<f32> {
    var a = vec3<f32>(0.0);
    var b = vec3<f32>(0.0);
    if mapping.blend < 1.0 { a = tex_w(l, mapping.a * uv / scale + mapping.offset_a, mapping.a * fp.dx.xz / scale, mapping.a * fp.dy.xz / scale).rgb; }
    if mapping.blend > 0.0 { b = tex_w(l, mapping.b * uv / scale + mapping.offset_b, mapping.b * fp.dx.xz / scale, mapping.b * fp.dy.xz / scale).rgb; }
    return mix(a, b, mapping.blend);
}

// The road and terrain use the same source soil texture, metre scale,
// rotation, colour and weather response where their geometry joins. Matching
// positions alone left a bright, ruler-straight gravel/soil material cut.
fn shoulder_soil(l: i32, p: vec3<f32>, mapping: TerrainMapping) -> vec3<f32> {
    return terrain_layer(l, p.xz, 3.0, mapping) * vec3<f32>(0.85, 0.8, 0.75)
        * (0.78 + 0.34 * fbm(p.xz / 31.0));
}

struct RockSurface { color: vec3<f32>, normal: vec3<f32> };
// Explicit diagnostic opt-in. Keep the original material unchanged while
// comparing the independent shadow fix; the shade pipeline specializes this.
override ROCK_VARIATION: bool = false;

// World-cell hash: integer arithmetic keeps negative coordinates and distant
// mountains stable, without the precision loss of sin(large_coordinate).
fn rock_hash(cell: vec2<i32>, seed: u32) -> f32 {
    var h = (bitcast<u32>(cell.x) * 0x9e3779b9u) ^ (bitcast<u32>(cell.y) * 0x85ebca6bu) ^ seed;
    h ^= h >> 16u; h *= 0x7feb352du; h ^= h >> 15u;
    h *= 0x846ca68bu; h ^= h >> 16u;
    return f32(h >> 8u) / 16777216.0;
}

// Signed value and analytic XY gradient. Quintic interpolation gives a C2
// coordinate field, including every cell boundary; its Jacobian is C1.
fn rock_noise_gradient(p: vec2<f32>, seed: u32) -> vec3<f32> {
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f - 1.0) * (f - 1.0);
    let a = rock_hash(cell, seed);
    let b = rock_hash(cell + vec2<i32>(1, 0), seed);
    let c = rock_hash(cell + vec2<i32>(0, 1), seed);
    let d = rock_hash(cell + vec2<i32>(1, 1), seed);
    return vec3<f32>(mix(mix(a, b, u.x), mix(c, d, u.x), u.y) * 2.0 - 1.0,
        mix(b - a, d - c, u.y) * du.x * 2.0,
        mix(c - a, d - b, u.x) * du.y * 2.0);
}

fn rock_warp_gradient(p: vec2<f32>, seed: u32) -> vec3<f32> {
    let fine = rock_noise_gradient(p / 13.0, seed);
    let broad = rock_noise_gradient(p / 47.0, seed ^ 0x68bc21ebu);
    return vec3<f32>(fine.x * 0.8 + broad.x * 2.6,
        fine.yz * (0.8 / 13.0) + broad.yz * (2.6 / 47.0));
}

struct RockVariant { turn: mat2x2<f32>, offset: vec2<f32> };
struct RockMapping { a: RockVariant, b: RockVariant, blend: f32 };

fn rock_variant(index: i32) -> RockVariant {
    let angle = rock_hash(vec2<i32>(index, 37), 0xc28491d3u) * 6.2831853;
    let cs = cos(angle); let sn = sin(angle);
    var result: RockVariant;
    result.turn = mat2x2<f32>(cs, sn, -sn, cs);
    result.offset = vec2<f32>(rock_hash(vec2<i32>(index, 11), 0x6a09e667u),
        rock_hash(vec2<i32>(index, 23), 0xbb67ae85u));
    return result;
}

fn rock_mapping(p: vec3<f32>) -> RockMapping {
    let field = rock_noise_gradient((p.xz + p.yy * vec2<f32>(0.37, -0.23)) / 17.0, 0x3c6ef372u);
    let selector = (field.x * 0.5 + 0.5) * 12.0;
    let index = i32(floor(selector));
    var result: RockMapping;
    result.a = rock_variant(index);
    result.b = rock_variant(index + 1);
    result.blend = smoothstep(0.15, 0.85, fract(selector));
    return result;
}

// gu/gv are the world gradients of the unscaled, rotated texture coordinates.
// Pull the sampled normal's slope through the SAME Jacobian as its albedo.
// OpenGL normal-map green points against image V. Do not rotate just the UV:
// that leaves relief facing the old direction and produces false lighting.
fn rock_mapped_normal(n: vec3<f32>, xy: vec2<f32>, gu: vec3<f32>, gv: vec3<f32>) -> vec3<f32> {
    let gradient = gu * xy.x - gv * xy.y;
    return safe_normalize(n * sqrt(max(1.0 - dot(xy, xy), 0.0))
        + gradient - n * dot(n, gradient));
}

fn rock_axis_variant(l: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>,
    n: vec3<f32>, gu: vec3<f32>, gv: vec3<f32>, variant: RockVariant) -> RockSurface {
    let q = variant.turn * uv + variant.offset;
    let qx = variant.turn * dx; let qy = variant.turn * dy;
    let ru = gu * variant.turn[0].x + gv * variant.turn[1].x;
    let rv = gu * variant.turn[0].y + gv * variant.turn[1].y;
    var result: RockSurface;
    result.color = tex_w(l, q, qx, qy).rgb;
    result.normal = rock_mapped_normal(n, nrm(l, q, qx, qy), ru, rv);
    return result;
}

fn rock_axis(l: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>,
    n: vec3<f32>, gu: vec3<f32>, gv: vec3<f32>, mapping: RockMapping) -> RockSurface {
    // Endpoints need only one variant. A transition never exceeds two color
    // and two normal reads, and both variants retain the same 3.7 m scale.
    if mapping.blend <= 0.0 { return rock_axis_variant(l, uv, dx, dy, n, gu, gv, mapping.a); }
    if mapping.blend >= 1.0 { return rock_axis_variant(l, uv, dx, dy, n, gu, gv, mapping.b); }
    let a = rock_axis_variant(l, uv, dx, dy, n, gu, gv, mapping.a);
    let b = rock_axis_variant(l, uv, dx, dy, n, gu, gv, mapping.b);
    var result: RockSurface;
    result.color = mix(a.color, b.color, mapping.blend);
    result.normal = safe_normalize(mix(a.normal, b.normal, mapping.blend));
    return result;
}

// World-fixed continuous variants break the remaining recognizable repeat
// of one warped rock asset. At an integer selector boundary the preceding B
// is exactly the following A; there is no tile edge, camera fade or LOD swap.
// Keep the existing non-folding warp: each off-diagonal Jacobian row sums to
// at most 7.5 * (0.8/13 + 2.6/47) < 0.877. Color, normal direction and each
// anisotropic footprint consume the identical warp and variant rotation.
fn rock_surface(l: i32, p: vec3<f32>, n: vec3<f32>, tw: vec3<f32>) -> RockSurface {
    let wx = rock_warp_gradient(p.yz, 0x7314a5d3u);
    let wy = rock_warp_gradient(p.xz, 0x2c6e8b91u);
    let wz = rock_warp_gradient(p.xy, 0x9a35d7f1u);
    let q = p + vec3<f32>(wx.x, wy.x, wz.x);
    let gx = vec3<f32>(1.0, wx.y, wx.z);
    let gy = vec3<f32>(wy.y, 1.0, wy.z);
    let gz = vec3<f32>(wz.y, wz.z, 1.0);
    let dx = vec3<f32>(dot(gx, fp.dx), dot(gy, fp.dx), dot(gz, fp.dx)) / 3.7;
    let dy = vec3<f32>(dot(gx, fp.dy), dot(gy, fp.dy), dot(gz, fp.dy)) / 3.7;
    let uv = q / 3.7;
    if !ROCK_VARIATION {
        var original: RockSurface;
        original.color = tex_w(l, uv.zy, dx.zy, dy.zy).rgb * tw.x
            + tex_w(l, uv.xz, dx.xz, dy.xz).rgb * tw.y
            + tex_w(l, uv.xy, dx.xy, dy.xy).rgb * tw.z;
        let nx = perturb(n, nrm(l, uv.zy, dx.zy, dy.zy), gz, -gy);
        let ny = perturb(n, nrm(l, uv.xz, dx.xz, dy.xz), gx, -gz);
        let nz = perturb(n, nrm(l, uv.xy, dx.xy, dy.xy), gx, -gy);
        original.normal = safe_normalize(nx * tw.x + ny * tw.y + nz * tw.z);
        return original;
    }
    let mapping = rock_mapping(p);
    var result: RockSurface;
    result.color = vec3<f32>(0.0); result.normal = vec3<f32>(0.0);
    // At most 0.01% material weight is discarded per skipped axis. Avoid
    // sampling a ground-facing projection on an almost vertical cliff.
    if tw.x > 0.0001 {
        let x = rock_axis(l, uv.zy, dx.zy, dy.zy, n, gz, gy, mapping);
        result.color += x.color * tw.x; result.normal += x.normal * tw.x;
    }
    if tw.y > 0.0001 {
        let y = rock_axis(l, uv.xz, dx.xz, dy.xz, n, gx, gz, mapping);
        result.color += y.color * tw.y; result.normal += y.normal * tw.y;
    }
    if tw.z > 0.0001 {
        let z = rock_axis(l, uv.xy, dx.xy, dy.xy, n, gx, gy, mapping);
        result.color += z.color * tw.z; result.normal += z.normal * tw.z;
    }
    result.normal = safe_normalize(result.normal);
    return result;
}

struct Bark { albedo: vec3<f32>, normal: vec3<f32>, rough: f32, ao: f32 }

fn bark_hash(p: vec3<i32>) -> f32 {
    var x = (bitcast<u32>(p.x) * 0x8da6b343u) ^ (bitcast<u32>(p.y) * 0xd8163841u) ^ (bitcast<u32>(p.z) * 0xcb1ab31fu);
    x = (x ^ (x >> 16u)) * 0x7feb352du;
    x = (x ^ (x >> 15u)) * 0x846ca68bu;
    return f32(x >> 8u) / 16777216.0;
}

fn bark_noise(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(bark_hash(i), bark_hash(i + vec3<i32>(1, 0, 0)), u.x), mix(bark_hash(i + vec3<i32>(0, 1, 0)), bark_hash(i + vec3<i32>(1, 1, 0)), u.x), u.y);
    let b = mix(mix(bark_hash(i + vec3<i32>(0, 0, 1)), bark_hash(i + vec3<i32>(1, 0, 1)), u.x), mix(bark_hash(i + vec3<i32>(0, 1, 1)), bark_hash(i + vec3<i32>(1, 1, 1)), u.x), u.y);
    return mix(a, b, u.z);
}

/// Distance to the nearest cell edge of a 3D Voronoi pattern (x) and a
/// per-cell random (y).
fn bark_cells(q: vec3<f32>) -> vec2<f32> {
    let c = vec3<i32>(floor(q));
    var f1 = 1e9;
    var f2 = 1e9;
    var id = 0.0;
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let k = c + vec3<i32>(x, y, z);
                let o = vec3<f32>(bark_hash(k), bark_hash(k + vec3<i32>(71, 13, 5)), bark_hash(k + vec3<i32>(9, 57, 33)));
                let d = length(vec3<f32>(k) + 0.15 + 0.7 * o - q);
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                    id = o.x;
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
    }
    return vec2<f32>(f2 - f1, id);
}

/// Jeffrey pine bark in plate units: long vertical ridges (Voronoi cells
/// six times taller than wide) split by deep furrows, each ridge broken
/// into jigsaw subplates by finer cracks. x: height (1 on a plate, 0 deep in
/// a furrow); y: per-ridge random; z: the furrow (1 deep in it); w: the
/// rim of a peeling flake (1 on it).
fn bark_height(q: vec3<f32>) -> vec4<f32> {
    let warp = vec3<f32>(bark_noise(q * 1.7), bark_noise(q * 1.7 + 7.3), bark_noise(q * 1.7 + 3.1)) - 0.5;
    let ridge = bark_cells(q * vec3<f32>(1.0, 0.16, 1.0) + warp * vec3<f32>(0.35, 0.1, 0.35));
    // Wide, ragged furrows: the edge distance wobbles with fine noise.
    let ragged = ridge.x + (bark_noise(q * vec3<f32>(11.0, 4.0, 11.0)) - 0.5) * 0.06;
    let furrow = 1.0 - smoothstep(0.03, 0.12, ragged);
    // Subplates: ridged noise makes wandering cracks across each ridge.
    let s = q * vec3<f32>(2.6, 1.6, 2.6) + warp * 0.8;
    let crack = 1.0 - smoothstep(0.0, 0.07, abs(2.0 * bark_noise(s) - 1.0));
    // Layered flakes: contour terraces of a warped field give rounded,
    // puzzle-like lobes, each a thin step above the one below.
    let lobes = bark_noise(q * vec3<f32>(3.2, 2.2, 3.2) + warp * 1.4) * 4.0;
    let layer = fract(lobes);
    let rim = 1.0 - smoothstep(0.0, 0.1, layer);
    let plate = (1.0 - furrow) * (0.72 + 0.1 * layer + 0.06 * bark_noise(q * vec3<f32>(9.0, 5.0, 9.0)) - 0.15 * crack);
    return vec4<f32>(plate, ridge.y, furrow, rim * (1.0 - furrow));
}

/// Smooth rainforest bark in plate units: even wood with broad pale lichen
/// and dark damp patches, streaked down the stem. `rings` 1 adds the scars
/// that fallen fronds leave round a palm's stem, about one a plate.
fn smooth_bark(q: vec3<f32>, n: vec3<f32>, tint: vec3<f32>, rings: f32) -> Bark {
    let lichen = smoothstep(0.58, 0.72, bark_noise(q * vec3<f32>(0.9, 0.5, 0.9)) + 0.25 * (bark_noise(q * 5.0) - 0.5));
    let damp = smoothstep(0.45, 0.8, bark_noise(q * vec3<f32>(1.6, 0.12, 1.6) + 11.0));
    let grain = bark_noise(q * vec3<f32>(9.0, 3.0, 9.0));
    var albedo = tint * (0.8 + 0.4 * grain) * (1.0 - 0.35 * damp);
    albedo = mix(albedo, albedo * 1.15 + vec3<f32>(0.035, 0.045, 0.035), lichen * 0.7);
    // A saw-tooth down the stem: each scar is a thin ledge, dark below it.
    let turn = fract(q.y * 0.9 + 0.35 * bark_noise(q * vec3<f32>(0.8, 0.3, 0.8)));
    let scar = rings * (smoothstep(0.0, 0.04, turn) - smoothstep(0.08, 0.24, turn));
    albedo *= 1.0 - 0.55 * scar;
    let slope = (grain - 0.5) * 0.12 + 0.35 * scar;
    return Bark(albedo, normalize(n + vec3<f32>(0.0, slope, 0.0)), 0.88, 1.0 - 0.3 * scar);
}

/// Cinnamon to salmon plates, grey-pink where weathered, between near-black
/// furrows full of orange-brown fibres; relief from the height field.
/// `kind` (Look::bark, the material's metal word): 0 is this furrowed bark,
/// 1 smooth_bark, 2 its ringed form; between 0 and 1 the furrows get
/// shallower and paler.
fn bark_surface(p: vec3<f32>, n: vec3<f32>, plate: f32, tint: vec3<f32>, kind: f32) -> Bark {
    let q = p / max(plate, 0.01);
    if kind >= 1.0 { return smooth_bark(q, n, tint, kind - 1.0); }
    let depth = 1.0 - kind;
    // Once a pixel covers a good part of a plate, single samples of plate or
    // furrow speckle the trunk: fade to the bark's mean colour (the averages
    // below, over 300,000 points of this pattern). Far trunks skip the
    // cell search altogether.
    let blur = smoothstep(0.2, 0.8, max(length(fp.dx), length(fp.dy)) / max(plate, 0.01));
    let mean_plate = min(vec3<f32>(0.130, 0.086, 0.068) * tint / vec3<f32>(0.11, 0.065, 0.045), vec3<f32>(0.85));
    let far = Bark(mix(mean_plate, vec3<f32>(0.057, 0.032, 0.019), 0.255 * depth), n, 0.89, 1.0 - 0.16 * depth);
    if blur >= 1.0 { return far; }
    let h = bark_height(q);
    let t1 = normalize(cross(n, vec3<f32>(0.0, 1.0, 0.0)) + vec3<f32>(1e-4, 0.0, 0.0));
    let t2 = cross(n, t1);
    let e = 0.04;
    let d1 = (bark_height(q + t1 * e).x - h.x) / e;
    let d2 = (bark_height(q + t2 * e).x - h.x) / e;
    // Reddish-brown to orange plates, some lobes weathered grey-pink, pale
    // peeling rims; furrows of black and orange-brown fibres.
    // Mostly weathered grey-mauve, with salmon where outer flakes have shed.
    // Darker and even: plates vary a little per ridge and with a few fresh
    // cinnamon patches, so a trunk reads as one bark, not a patchwork.
    let fresh = smoothstep(0.55, 0.75, bark_noise(q * vec3<f32>(2.4, 1.5, 2.4) + vec3<f32>(3.0, 1.0, 7.0))) * 0.6;
    let cinnamon = mix(vec3<f32>(0.16, 0.07, 0.04), vec3<f32>(0.20, 0.09, 0.05), h.y);
    var plates = mix(vec3<f32>(0.12, 0.085, 0.07), cinnamon, fresh) * (0.92 + 0.16 * bark_noise(q * 4.0));
    plates = mix(plates, vec3<f32>(0.20, 0.16, 0.14), h.w * 0.5);
    // The plates take the material's colour, measured against the pine's
    // (the colours above); furrows stay dark. A birch is white plates
    // between black cracks.
    plates = min(plates * tint / vec3<f32>(0.11, 0.065, 0.045), vec3<f32>(0.85));
    let fibre = smoothstep(0.35, 0.8, bark_noise(q * vec3<f32>(14.0, 2.0, 14.0)));
    let furrow = mix(vec3<f32>(0.02, 0.015, 0.012), vec3<f32>(0.12, 0.06, 0.03), fibre);
    let albedo = mix(plates, furrow, smoothstep(0.2, 0.7, h.z) * depth);
    let normal = normalize(n - (t1 * d1 + t2 * d2) * 0.07 * depth);
    return Bark(mix(albedo, far.albedo, blur), normalize(mix(normal, n, blur)),
                mix(mix(0.86, 0.98, h.z), far.rough, blur), mix(mix(1.0, 0.35, h.z * depth), far.ao, blur));
}
// Rest vertices are shared by the static mesh and all posed branches. Both
// visibility paths interpolate them on the actual deformed triangle.
fn posed_bark(local: vec3<f32>, authored: vec3<f32>, inst: Instance, gust: vec3<f32>,
              facing: vec3<f32>, plate: f32, tint: vec3<f32>, kind: f32) -> Bark {
    // Each model axis has its own length in metres (the columns of the
    // instance matrix): a limb is a unit cylinder stretched a hundred times
    // longer than wide, and one mean scale drew its bark as long stripes.
    // Rotations and translations leave the lengths unchanged, also on
    // articulated parts.
    let c0 = cross(inst.r1.xyz, inst.r2.xyz);
    let c1 = cross(inst.r2.xyz, inst.r0.xyz);
    let c2 = cross(inst.r0.xyz, inst.r1.xyz);
    let metres = max(vec3<f32>(
        length(vec3<f32>(inst.r0.x, inst.r1.x, inst.r2.x)),
        length(vec3<f32>(inst.r0.y, inst.r1.y, inst.r2.y)),
        length(vec3<f32>(inst.r0.z, inst.r1.z, inst.r2.z))), vec3<f32>(1e-6));
    var bark = bark_surface(local * metres, safe_normalize(authored / metres), plate, tint, kind);
    // Relief is a normal in that metre frame; times the axis lengths it is
    // one in the rest frame. The cofactor rows give the full inverse
    // transpose (up to magnitude), including CPU branch shear.
    bark.normal = bark.normal * metres;
    let relief = vec3<f32>(dot(c0, bark.normal), dot(c1, bark.normal), dot(c2, bark.normal));
    let outward = vec3<f32>(dot(c0, authored), dot(c1, authored), dot(c2, authored));
    let world = safe_normalize(triangle_wind_normal(gust, relief));
    bark.normal = select(-world, world, dot(triangle_wind_normal(gust, outward), facing) >= 0.0);
    return bark;
}

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2<f32>(1.0, 0.0)), u.x), mix(hash2(i + vec2<f32>(0.0, 1.0)), hash2(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

/// How much a thin-foliage material is broad leaves (its metal word,
/// scene.rs THIN_FOLIAGE): 0 needles, 1 a flat blade.
fn broad_leaf(m: Material) -> f32 {
    return select(0.0, clamp(m.metal, 0.0, 1.0), FEATURE_FOLIAGE && (m.flags & 512u) != 0u && m.layer == -1);
}

/// Veins of a broad leaf, as a factor on its colour with mean about 1: a vein is
/// thicker and passes less light. uv from plant_growth_assembly::tuft: u in
/// 0..1 a leaf with a midrib and side veins, 2..3 a strip of a banana's blade
/// with veins side by side. Each fades out before it is finer than a pixel.
fn leaf_veins(uv: vec2<f32>, duv_x: vec2<f32>, duv_y: vec2<f32>) -> f32 {
    let strip = uv.x > 1.5;
    let off = abs(uv.x - 0.5);
    // Side veins leave the midrib forward, so they run back towards it.
    let x = select((uv.y - 0.7 * off) * 9.0, (uv.x - 2.0) * 16.0, strip);
    let across = vec2<f32>(length(vec2<f32>(duv_x.x, duv_y.x)), length(vec2<f32>(duv_x.y, duv_y.y)));
    let w = select((across.y + 0.7 * across.x) * 9.0, across.x * 16.0, strip);
    let near = 1.0 - smoothstep(0.3, 0.8, w);
    // A raised cosine to the fourth: a narrow line, 3/8 on average.
    let c = 0.5 + 0.5 * cos(6.2831853 * x);
    // No two veins alike: each has its own strength (its number, hashed).
    let own = 0.45 + 1.1 * hash2(vec2<f32>(floor(x + 0.5), select(3.0, 7.0, strip)));
    var k = 1.0 + 0.26 * near * own * (0.375 - c * c);
    // Broader folds stay visible further off.
    let folds = 1.0 - smoothstep(0.3, 0.8, w * 0.1875);
    if strip { k *= 1.0 + 0.07 * folds * cos(6.2831853 * x * 0.1875); }
    else { k *= 1.0 - 0.3 * (1.0 - smoothstep(0.02, 0.04 + across.x, off)) * (1.0 - smoothstep(0.1, 0.3, across.x)); }
    return k;
}

struct ThinFoliageResponse {direct:vec3<f32>,indirect:vec3<f32>,specular:vec3<f32>};
// Shared by actual procedural blades and their normal-distribution voxels.
// A modest diffuse-transmission fraction is a material approximation, not
// measured plant optics. Reflection/transmission SHARE the coloured diffuse
// budget. There is no fixed green backlight, world-up normal or night glow.
fn thin_foliage_response(base:vec3<f32>,n:vec3<f32>,v:vec3<f32>,rough:f32,leaf_fraction:f32,unresolved_leaf:f32,
    sun_e:vec3<f32>,front_irradiance:vec3<f32>,back_irradiance:vec3<f32>,env:vec3<f32>)->ThinFoliageResponse {
    let ndl=dot(n,light.sun_dir.xyz);
    return thin_foliage_lighting(base,n,v,rough,leaf_fraction,unresolved_leaf,sun_e,front_irradiance,back_irradiance,env,max(vec2<f32>(ndl,-ndl),vec2<f32>(0.0)));
}
fn thin_foliage_lighting(base:vec3<f32>,n:vec3<f32>,v:vec3<f32>,rough:f32,leaf_fraction:f32,unresolved_leaf:f32,
    sun_e:vec3<f32>,front_irradiance:vec3<f32>,back_irradiance:vec3<f32>,env:vec3<f32>,incident:vec2<f32>)->ThinFoliageResponse {
    let f0=vec3<f32>(0.04);
    let specular_weight=clamp(env_brdf(f0,rough,max(dot(n,v),1e-4)),vec3<f32>(0.0),vec3<f32>(1.0));
    let budget=clamp(base,vec3<f32>(0.0),vec3<f32>(1.0))*(1.0-specular_weight)/PI;
    // leaf_fraction: 0 wood, 1 needles, above 1 broad leaves, up to 2. A flat
    // blade passes nearly as much green light as it reflects (Joep, 22
    // December, against photographs: the undersides were too dark); a needle
    // is thick.
    let broad=clamp(leaf_fraction-1.0,0.0,1.0);
    let transmission=mix(0.25*clamp(leaf_fraction,0.0,1.0),0.45,broad);
    let reflection=1.0-transmission;
    var result:ThinFoliageResponse;
    // Light through a leaf comes out deeper and more saturated than light
    // off it (it crossed the chlorophyll once more), and most of it keeps
    // going forward: looking toward the sun through a crown it glows
    // (Unreal's two-sided foliage, as Joep asked). A few ALU ops, no pass;
    // the sun's shadow at the leaf already gates it.
    // Photographs of backlit banana leaves (22 December): red over green 0.27
    // to 0.89 and next to no blue. A broad leaf's light turns yellower.
    let deep=mix(budget*clamp(base/max(max(base.r,max(base.g,base.b)),1e-4),vec3<f32>(0.0),vec3<f32>(1.0)),
        budget*vec3<f32>(1.4,1.0,0.25),broad);
    let forward=1.0+3.0*pow(max(dot(-v,light.sun_dir.xyz),0.0),6.0);
    // A projected spray represents many leaf orientations. At grazing angles
    // only a fraction of its visible area can reflect the sun coherently.
    let f90 = mix(vec3<f32>(1.0), max(f0, vec3<f32>(1.0 - rough)), unresolved_leaf);
    let highlight_area = mix(1.0, clamp(dot(n, v), 0.0, 1.0), unresolved_leaf);
    let sun_gloss = ggx_lobe(n, v, light.sun_dir.xyz, rough, f0, f90) * highlight_area;
    result.direct=sun_e*(budget*reflection*incident.x+deep*transmission*forward*incident.y)
        +sun_e*sun_gloss;
    result.indirect=budget*reflection*front_irradiance+mix(budget,deep,broad)*transmission*back_irradiance;
    result.specular=env*specular_weight;
    return result;
}

// Skin and hair (material flags SKIN 1<<30 and HAIR 1<<31, scene.rs).
// Physically motivated approximations sized for a deferred compute pass:
// no extra textures, buffers or passes. docs/skin-and-hair.md.
const SKIN_ROUGHNESS: f32 = 0.7;
const HAIR_ROUGHNESS: f32 = 0.6;
// How far the diffuse term wraps past the terminator per channel: red light
// travels furthest under skin (pre-integrated skin, approximated).
// How far light travels sideways in skin, metres.
const SKIN_REACH: vec3<f32> = vec3<f32>(0.0037, 0.0014, 0.0007);
// How far light diffuses through skin per channel, metres (Jensen et al.
// 2001, skin1: 3.67, 1.37, 0.68 mm), for light passing through thin parts:
// an ear glows, a cheek two centimetres behind the nose's shadow does not.
// (Four times this, to make up for the coarse sun map's texel of margin, lit
// whole cheeks orange once the map was fine enough to measure them.)
const SKIN_PATH: vec3<f32> = vec3<f32>(0.00367, 0.00137, 0.00068);
// Skin in the sun's way within this, metres, is the mesh's facets and not
// the person, and how far along the sun a point's own plane is trusted. The
// same for every triangle: measured for each, they drew its outline.
const SKIN_FACET: f32 = 0.0006;
const SKIN_PLANE: f32 = 0.0025;

// x: skin share, y: hair share. SKIN alone: all skin; HAIR alone: all hair.
// SKIN|HAIR: the albedo alpha says per texel, 0 hair, 0.5 skin, 1 neither
// (the plain material), linear between (scene.rs SKIN).
fn skin_hair_shares(flags: u32, alpha: f32) -> vec2<f32> {
    let is_skin = (flags & 0x40000000u) != 0u;
    let is_hair = (flags & 0x80000000u) != 0u;
    if is_skin && is_hair {
        let a = clamp(alpha, 0.0, 1.0);
        return vec2<f32>(1.0 - abs(2.0 * a - 1.0), max(1.0 - 2.0 * a, 0.0));
    }
    return vec2<f32>(select(0.0, 1.0, is_skin), select(0.0, 1.0, is_hair));
}

// How much sunlight reaches p through the skin in front of it, per channel:
// the metres of material between p and the sun come from the sun shadow map
// (orthographic: depth is linear along the light), and the four texels
// round p are blended, so the result follows the surface and not the map's
// grid (one nearest texel printed its squares on a cheek turned from the
// sun). Shadow-map depth is only accurate to about a texel, which is added
// by `margin` texels so that silhouette texels never glow; none where the map
// does not cover p. w: the map's texel in metres at p.
// The maps are read directly (not passed as arguments): shaders that
// include this file declare them differently.
fn sun_through_skin(p: vec3<f32>, plane_n: vec3<f32>, reach: f32, margin: f32, slack: f32) -> vec4<f32> {
    var projection = light.shadow_view_proj;
    var world_texel = light.sky.w;
    // The finest sun clipmap level that covers p, else the shared map.
    var level = -1;
    let levels = select(0, i32(light.near_levels.x), light.near_shadow.z > 0.5);
    for (var k = 0; k < levels; k++) {
        if near_level_weight(k, p) > 0.5 {
            level = k;
            projection = near_level_projection(k);
            world_texel = near_level_texel(k);
            break;
        }
    }
    let c = projection * vec4<f32>(p, 1.0);
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || c.z < 0.0 || c.z > 1.0 { return vec4<f32>(0.0, 0.0, 0.0, 1e9); }
    var size = vec2<i32>(textureDimensions(shadow_tex));
    if level >= 0 { size = vec2<i32>(textureDimensions(near_shadow_tex)); }
    let q = uv * vec2<f32>(size) - 0.5;
    let base = vec2<i32>(floor(q));
    let f = fract(q);
    let row_z = vec3<f32>(projection[0].z, projection[1].z, projection[2].z);
    let metres = 1.0 / max(length(row_z), 1e-12);
    // Ten taps over a disc of 1.8 texels: skin spreads light sideways over
    // millimetres, and a shadow's edge drawn from fewer taps shows the map's
    // grid as teeth where the surface runs along the sun. A tap is what gets
    // through at the four texels round it, blended: blending their depths
    // instead makes each tap's edge a hard step, and up close a shadow is a
    // stack of outlines. Each texel compares with the receiver's own plane
    // there, so a lit slope is not in its own way. The plane is the
    // surface only as far as the triangle reaches along the sun (`reach`,
    // metres): where the taps would leave that, they close up along the
    // slope and stay spread across it.
    var slope = vec2<f32>(0.0);
    let facing = dot(plane_n, row_z);
    if dot(plane_n, light.sun_dir.xyz) > 0.0 && abs(facing) > 1e-12 {
        let row_x = vec3<f32>(projection[0].x, projection[1].x, projection[2].x);
        let row_y = vec3<f32>(projection[0].y, projection[1].y, projection[2].y);
        let per_clip = -vec2<f32>(dot(plane_n, row_x) / dot(row_x, row_x), dot(plane_n, row_y) / dot(row_y, row_y)) * dot(row_z, row_z) / facing;
        slope = per_clip * vec2<f32>(2.0, -2.0) / vec2<f32>(size) * metres;
    }
    let steep = length(slope);
    let downhill = slope / max(steep, 1e-12);
    let squeeze = 1.0 - min(1.0, reach / max(steep * 1.8, 1e-12));
    var through = vec3<f32>(0.0);
    for (var i = 0; i < 10; i++) {
        // A golden-angle spiral: closed up along any slope, its taps still
        // lie at ten different places across it (a square lattice
        // leaves four, and the edge shows as four bands).
        let turn = f32(i) * 2.39996323;
        var offset = 1.8 * sqrt((f32(i) + 0.5) / 10.0) * vec2<f32>(cos(turn), sin(turn));
        offset -= downhill * dot(downhill, offset) * squeeze;
        let at = q + offset;
        let cell = vec2<i32>(floor(at));
        let t = at - vec2<f32>(cell);
        for (var k = 0; k < 4; k++) {
            let corner = vec2<i32>(k & 1, k >> 1);
            let texel = clamp(cell + corner, vec2<i32>(0), size - 1);
            var occluder = 0.0;
            if level >= 0 {
                occluder = textureLoad(near_shadow_tex, texel, level, 0);
            } else {
                occluder = textureLoad(shadow_tex, texel, 0);
            }
            var plane = vec2<f32>(cell + corner) - q;
            plane -= downhill * dot(downhill, plane - offset) * squeeze;
            let thickness = max((c.z - occluder) * metres + dot(slope, plane) + world_texel * margin - slack, 0.0);
            let share = mix(vec2<f32>(1.0) - t, t, vec2<f32>(corner));
            through += exp(-vec3<f32>(thickness) / SKIN_PATH) * (share.x * share.y / 10.0);
        }
    }
    return vec4<f32>(through, world_texel);
}

// Millimetres of face across a Warp Human's skin texture, about: its texels
// are a third of one, and those of its relief two thirds.
const SKIN_MM: f32 = 680.0;
// The neck lies small in a corner of it (assets warp_skin `neck_uv`).
const NECK_MM: vec2<f32> = vec2<f32>(1700.0, 2000.0);
const NECK_UV: vec2<f32> = vec2<f32>(0.28, 0.122);

fn skin_hash(c: vec2<f32>) -> vec3<f32> {
    var q = vec3<u32>(vec2<u32>(vec2<i32>(c)), 0x9e3779b9u) * vec3<u32>(1597334673u, 3812015801u, 2798796415u);
    let h = (q.x ^ q.y ^ q.z) * vec3<u32>(1597334673u, 3812015801u, 2798796415u);
    return vec3<f32>(h >> vec3<u32>(8u)) / 16777216.0;
}

// What the skin texture is too coarse for, at `at` millimetres over the
// face: the fine lines that divide skin into small fields, and pores. The
// slope to add to the normal map's, and how much light the hollow keeps.
// `porous`: how deep the pores are, most where the skin is oily.
fn skin_detail(at: vec2<f32>, porous: f32) -> vec3<f32> {
    // Skin folds along three directions, and where those lines cross they
    // leave the small triangles and diamonds one sees on the back of a hand.
    // Lines round fields of every shape read as cracked paint.
    var grad = vec2<f32>(0.0);
    var shut = 0.0;
    let drift = vec2<f32>(vnoise(at * 0.8 + 11.0), vnoise(at * 0.8 + 47.0)) + 0.35 * vec2<f32>(vnoise(at * 2.3 + 5.0), vnoise(at * 2.3 + 83.0));
    for (var k = 0; k < 3; k++) {
        let a = f32(k) * 1.05 + 0.3;
        let across = vec2<f32>(cos(a), sin(a));
        let along = vec2<f32>(-across.y, across.x);
        let t = dot(at, across) / (0.52 + 0.09 * f32(k)) + 1.1 * drift[k & 1] + 7.3 * f32(k);
        let from_line = (fract(t) - 0.5) / 0.17;
        // A line comes and goes along its way.
        let h = vnoise(vec2<f32>(floor(t) * 5.7 + f32(k) * 31.0, dot(at, along) * 0.75));
        let line = exp(-from_line * from_line) * smoothstep(0.15, 0.85, h);
        grad += across * line * from_line * 0.17;
        shut = max(shut, 0.09 * line);
    }
    // Pores, each its own size.
    let q = at / 1.6;
    let home = floor(q);
    for (var i = 0; i < 9; i++) {
        let c = home + vec2<f32>(f32(i % 3) - 1.0, f32(i / 3) - 1.0);
        let h = skin_hash(c + 517.0);
        let r = q - (c + 0.1 + 0.8 * h.xy);
        let size = 0.07 + 0.10 * h.z * h.z;
        let t = length(r) / size;
        if t < 2.5 {
            let hole = exp(-t * t) * porous;
            grad += r / size * hole * 0.55;
            shut = max(shut, hole * (0.18 + 0.24 * h.z));
        }
    }
    // The map's x runs against the slope along u, its y with that along v.
    return vec3<f32>(-grad.x, grad.y, shut);
}

// Where a face texture holds its eyes, and how much of that an eyeball's
// radius takes (assets warp_skin EYE_PATCH, EYE_SPAN).
fn eye_centre(uv: vec2<f32>) -> vec2<f32> { return select(vec2<f32>(0.914, 0.086), vec2<f32>(0.925, 0.925), uv.y > 0.5); }
const EYE_HALF: f32 = 0.066;
const EYE_RADIUS: f32 = 0.066 * 0.94;
// The iris, in radii of the eyeball.
const IRIS: f32 = 0.30;
// Where the texture notes the pupil's radius and the vessels (warp_skin `eye`).
const EYE_NOTE: f32 = -0.066 * 0.93;

struct EyeSurface { base: vec3<f32>, n: vec3<f32>, rough: f32, open: f32, mirror: f32 };

// The eyeball, metres.
const EYE_BALL: f32 = 0.0127;

// x: how much of what surrounds it a point of the eye sees past the lids:
// they stand a millimetre or two in front of it, at the depth the picture
// has. y: metres up from the edge of the lower lid.
fn eye_open(p: vec3<f32>, centre: vec3<f32>, up: vec3<f32>, size: vec2<u32>) -> vec2<f32> {
    let above = lid_edge(p, centre, up, size);
    let below = lid_edge(p, centre, -up, size);
    // The upper lid and its lashes shade more, most of it right below them.
    let near = max(1.0 - above / LID_REACH, 0.0);
    let shut = max(0.60 * near + 0.35 * near * near * near, 0.40 * max(1.0 - below / LID_REACH, 0.0));
    return vec2<f32>(1.0 - shut, below);
}

const LID_REACH: f32 = 0.0054;

// Metres from a point of the eye to where a lid stands over it that way, at
// most LID_REACH.
fn lid_edge(p: vec3<f32>, centre: vec3<f32>, towards: vec3<f32>, size: vec2<u32>) -> f32 {
    // To the first of six steps a lid stands over, then halves to its edge.
    var clear = 0.0;
    var under = LID_REACH;
    for (var i = 1; i <= 6; i++) {
        let step = LID_REACH / 6.0 * f32(i);
        if lid_over(p + towards * step, centre, size) { under = step; break; }
        clear = step;
    }
    for (var i = 0; i < 4; i++) {
        let mid = 0.5 * (clear + under);
        if lid_over(p + towards * mid, centre, size) { under = mid; } else { clear = mid; }
    }
    return under;
}

// Whether the picture has something there that stands off the eyeball: the
// ball itself comes nearer too on the way up or down.
fn lid_over(q: vec3<f32>, centre: vec3<f32>, size: vec2<u32>) -> bool {
    let clip = view.view_proj * vec4<f32>(q, 1.0);
    let px = vec2<i32>((clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5) * vec2<f32>(size));
    if any(px < vec2<i32>(0)) || any(px >= vec2<i32>(size)) { return false; }
    let ndc = (vec2<f32>(px) + 0.5) / vec2<f32>(size) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let hit = view.inv_view_proj * vec4<f32>(ndc, textureLoad(depth_tex, px, 0), 1.0);
    let off = distance(hit.xyz / hit.w, centre) - EYE_BALL;
    return off > 0.0004 && off < 0.016;
}

fn eye_corner(v: u32) -> vec3<f32> {
    let uv = vec2<f32>(vertex_f32(v + 6u), vertex_f32(v + 7u));
    let d = (uv - eye_centre(uv)) / EYE_RADIUS * vec2<f32>(1.0, -1.0);
    return vec3<f32>(d, sqrt(max(1.0 - dot(d, d), 0.0)));
}

// The eye's own axes in the world: its side, up and where it looks. The
// texture says where on the unit eye a triangle's corners lie, so its edges
// are known in both.
fn eye_axes(e1: vec3<f32>, e2: vec3<f32>, vi: array<u32, 3>) -> mat3x3<f32> {
    let c0 = eye_corner(vi[0]);
    let own1 = safe_normalize(eye_corner(vi[1]) - c0);
    let own3 = safe_normalize(cross(own1, eye_corner(vi[2]) - c0));
    let own2 = cross(own3, own1);
    let to1 = safe_normalize(e1);
    let to3 = safe_normalize(cross(e1, e2));
    let to2 = cross(to3, to1);
    return mat3x3<f32>(to1, to2, to3) * transpose(mat3x3<f32>(own1, own2, own3));
}

// A Warp Human's eye up close: the iris is a disc behind the clear dome of
// the cornea, seen refracted through it, with fibres and a pupil as sharp as
// the picture; the white has vessels, and the lids shade it. `base`: what
// the texture has there, which is all of it from further away.
fn eye_surface(layer: i32, uv: vec2<f32>, duv_x: vec2<f32>, duv_y: vec2<f32>, axes: mat3x3<f32>, n: vec3<f32>, p: vec3<f32>,
    base: vec3<f32>, size: vec2<u32>) -> EyeSurface {
    // The point of the unit eye, x to its side, y up, z where it looks.
    let d = (uv - eye_centre(uv)) / EYE_RADIUS * vec2<f32>(1.0, -1.0);
    // Outside its outline lies the wet flesh of the inner corner.
    if dot(d, d) > 1.5 { return EyeSurface(base * 0.6, n, 0.36, 0.55, 0.6); }
    let z = sqrt(max(1.0 - dot(d, d), 0.04));
    let r = length(d) / IRIS;
    let pixel = max(length(duv_x), length(duv_y)) / (EYE_RADIUS * IRIS);
    let close = 1.0 - smoothstep(0.06, 0.16, pixel);
    let cornea = 1.0 - smoothstep(0.86, 1.06, r);
    let x = axes[0]; let y = axes[1]; let look = axes[2];
    // The cornea is rounder than the eye: its normals lean out further.
    let lean = d * (1.0 + 0.8 * cornea);
    let local_n = vec3<f32>(lean, sqrt(max(1.0 - dot(lean, lean), 0.04)));
    let out_n = safe_normalize(n + axes * (local_n - vec3<f32>(d, z)));
    var color = base;
    if close > 0.0 {
        let v = safe_normalize(view.cam.xyz - p);
        let into = refract(-vec3<f32>(dot(v, x), dot(v, y), dot(v, look)), normalize(local_n), 1.0 / 1.336);
        let hit = d + into.xy * max(z - 0.905, 0.0) / max(-into.z, 0.3);
        let seen = mix(d, hit, 1.0 - smoothstep(0.92, 1.0, r));
        let q = length(seen) / IRIS;
        // A preview too small to hold the note has some colour of the eye there.
        let noted = textureSampleLevel(albedo, samp, eye_centre(uv) + EYE_NOTE, layer, albedo_lod_floor(layer)).rgb;
        let note = select(vec2<f32>(0.30, 0.3), noted.rg, noted.b < 0.004);
        let pupil = note.x;
        let at = eye_centre(uv) + seen * vec2<f32>(1.0, -1.0) * EYE_RADIUS;
        var fine = tex_w(layer, at, duv_x, duv_y).rgb;
        let ray = seen / max(length(seen), 1e-4);
        // Fibres: ridges from the pupil outward that split and wander.
        let wander = 0.5 * vnoise(seen * 14.0 + 7.0);
        let strands = 0.6 * abs(2.0 * vnoise(ray * (9.0 + wander) + q * 0.9 + 31.0) - 1.0) + 0.4 * abs(2.0 * vnoise(ray * 21.0 + q * 2.2 + wander + 57.0) - 1.0);
        let iris = 1.0 - smoothstep(0.90, 1.06, q + 0.05 * (vnoise(ray * 6.0 + 71.0) - 0.5));
        fine *= mix(1.0, 0.62 + 1.05 * strands, iris * smoothstep(pupil - 0.01, pupil + 0.11, q));
        let soft = max(0.02, pixel);
        fine = mix(fine, vec3<f32>(0.004), 1.0 - smoothstep(pupil + 0.01 - soft, pupil + 0.01 + soft, q));
        // Vessels in the white, finer and more towards the corners.
        // They come out of the corners, wind, and thin out before the iris.
        let wind = vec2<f32>(vnoise(d * 7.0 + 3.0), vnoise(d * 7.0 + 19.0)) + 0.4 * vec2<f32>(vnoise(d * 23.0 + 5.0), vnoise(d * 23.0 + 29.0));
        let vessel = 1.0 - smoothstep(0.0, 0.05 + pixel, abs(vnoise(d * vec2<f32>(3.5, 13.0) + wind * 1.3 + 11.0) - 0.5));
        let thin = 1.0 - smoothstep(0.0, 0.06 + pixel, abs(vnoise(d * vec2<f32>(9.0, 27.0) + wind * 1.7 + 41.0) - 0.5));
        let out = smoothstep(1.1, 2.6 - 0.9 * note.y, r);
        let red = (1.0 - iris) * clamp((0.5 * vessel + 0.35 * thin) * (0.35 + 1.6 * note.y) + 0.32 * note.y, 0.0, 0.85) * out;
        fine *= mix(vec3<f32>(1.0), vec3<f32>(0.86, 0.42, 0.36), red);
        color = mix(base, fine, close);
    }
    let lids = eye_open(p, p - axes * vec3<f32>(d, z) * EYE_BALL, y, size);
    // Towards its corners the eye turns in under the lids.
    // From further off the upper lid's shade is where it mostly lies.
    let open = mix(0.36 + 0.5 * smoothstep(0.42, 0.05, d.y), pow(lids.x, 1.35), close) * (1.0 - 0.5 * smoothstep(0.36, 0.74, abs(d.x)));
    // Tears stand along the lower lid and curve up to it: a thin line there
    // mirrors the sky.
    let tear = close * (1.0 - smoothstep(0.00025, 0.00045, lids.y));
    let wet_n = safe_normalize(out_n + y * 0.9 * tear);
    // The brow, the lids and their lashes stand in front of most of the sky,
    // the nose and the cheek before what lies lower: what the eye mirrors is
    // the band between them.
    let gleam = reflect(safe_normalize(p - view.cam.xyz), wet_n);
    let rise = dot(gleam, y) + 0.05 * (vnoise(d * vec2<f32>(26.0, 3.0) + 5.0) - 0.5);
    let face = smoothstep(0.75, 0.30, rise) * smoothstep(-0.75, -0.35, rise) * smoothstep(-0.1, 0.35, dot(gleam, look));
    // Water mirrors 2.5% where the plain material has 4%.
    // Right under the upper lid neither sky nor sun gets to it.
    let lidded = mix(1.0, smoothstep(0.20, 0.75, lids.x), close * (1.0 - tear));
    let mirror = 0.62 * lidded * mix(0.12, 1.0, max(face, 0.8 * tear));
    // The white is no whiter than teeth.
    let white = smoothstep(1.0, 1.15, r);
    return EyeSurface(color * mix(1.0, 0.80, white) * mix(open, 1.0, 0.15), wet_n, mix(0.17, 0.09, cornea), open, mirror);
}

// Kajiya-Kay strand highlight around tangent t, normalised so that its
// peak follows the exponent like a microfacet lobe.
fn strand_lobe(t: vec3<f32>, h: vec3<f32>, exponent: f32) -> f32 {
    let th = dot(t, h);
    let sin_th = sqrt(max(1.0 - th * th, 0.0));
    return pow(sin_th, exponent) * smoothstep(-1.0, 0.0, th) * (exponent + 2.0) / (2.0 * PI);
}

// Sun radiance off skin and hair, already weighted by their shares; the
// caller keeps (1 - skin - hair) of the plain response. `shadow` is the
// sun's visibility, `sun_open` the sun's illuminance without it.
fn skin_hair_direct(albedo: vec3<f32>, n: vec3<f32>, surface_n: vec3<f32>, geo_n: vec3<f32>, v: vec3<f32>, l: vec3<f32>,
    p: vec3<f32>, uv: vec2<f32>, up: vec3<f32>, ahead: vec3<f32>, shadow: f32, far_shadow: f32, sun_open: vec3<f32>,
    skin: f32, hair: f32, gloss: f32, skin_rough: f32) -> vec3<f32> {
    let ndl = dot(n, l);
    var out = vec3<f32>(0.0);
    if skin > 0.0 {
        // Diffuse: a cosine per channel, and a penumbra that lets red through
        // first (the shadow's own edge scatters under the skin too).
        // Light spreads a few millimetres under the skin, red furthest. Over
        // a cheek that is a few degrees, over the wing of a nose twenty: the
        // cosine is averaged over what the skin bends in that distance. Red
        // also sees less of the relief than blue.
        let width = SKIN_REACH * skin_bend + 0.02;
        let facing = mix(vec3<f32>(ndl), vec3<f32>(dot(surface_n, l)), vec3<f32>(0.7, 0.35, 0.15));
        let edge = clamp(facing + width, vec3<f32>(0.0), 2.0 * width);
        let lambert = select(edge * edge / (4.0 * width), facing, facing > width);
        var soft = pow(vec3<f32>(clamp(shadow, 0.0, 1.0)), vec3<f32>(0.5, 0.85, 1.0));
        // Where the sun map is fine enough to measure skin, the sun's
        // visibility is how much skin lies in its way: none on the lit
        // side, a sliver just past the terminator (which lets the wrap
        // through, red furthest), centimetres in a cast shadow. A lit or
        // dark test of the flat triangles cut the wrapped light off in
        // steps along a cheek. `far_shadow`: what lies beyond the fine map.
        let front = sun_through_skin(skin_round, surface_n, SKIN_PLANE, -0.25, SKIN_FACET);
        let fine = 1.0 - smoothstep(0.004, 0.010, front.w);
        // Skin that faces the sun has no thin skin before it: millimetres
        // there are a collar or hair, which let no red through. Only the
        // shadow's edge stays a little warm.
        let covered = pow(vec3<f32>(clamp(front.b, 0.0, 1.0)), vec3<f32>(0.7, 0.92, 1.0));
        let through = mix(front.rgb, covered, smoothstep(-0.08, 0.10, dot(surface_n, l)));
        soft = mix(soft, through * far_shadow, fine);
        let lit = dot(soft, vec3<f32>(0.2126, 0.7152, 0.0722));
        var rad = albedo / PI * sun_open * soft * lambert;
        // Transmission: light entering the sunlit side of thin parts (ears,
        // nostrils, fingers) leaves through the far side, reddened by the
        // path through the skin. Thickness from the sun shadow map.
        // Only where the skin turns well away from the sun: before that its
        // own neighbours, and a collar, are the millimetres in the way. (How
        // sharply it bends would tell an ear from a neck too, but is known a
        // triangle at a time, and drew those.)
        let away = -dot(surface_n, l);
        let back = max(away, 0.0) * smoothstep(0.35, 0.8, away);
        if back > 0.0 {
            rad += albedo / PI * sun_open * sun_through_skin(p, vec3<f32>(0.0), 0.0, 1.5, 0.0).rgb * back * 0.6;
        }
        // Two specular lobes: a thin oily sheen over the broader skin.
        let f0 = vec3<f32>(0.028);
        let spec = mix(ggx(n, v, l, min(skin_rough * 1.3, 1.0), f0), ggx(n, v, l, skin_rough * 0.6, f0), 0.3);
        rad += sun_open * lit * spec * gloss;
        out += rad * skin;
    }
    if hair > 0.0 {
        // Strands lie over the surface along the body's up axis.
        var t = up - n * dot(up, n);
        if dot(t, t) < 1e-4 { t = ahead - n * dot(ahead, n); }
        t = normalize(t);
        // Per-strand variation: hash across the strands (uv texel scale).
        let cell = floor(uv * 1024.0);
        let jitter = fract(sin(dot(cell, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
        let h = normalize(l + v);
        // R: the white cuticle reflection, shifted towards the tip. TRT:
        // light that entered the strand, tinted by it, shifted to the root.
        let r = strand_lobe(normalize(t + n * (-0.08 + jitter * 0.12)), h, 90.0);
        let trt = strand_lobe(normalize(t + n * (0.12 + jitter * 0.2)), h, 24.0)
            * (0.75 + jitter);
        let lit = sun_open * shadow;
        let facing = clamp(ndl + 0.25, 0.0, 1.25) / 1.25;
        var rad = lit * facing * (0.0025 * r + 0.02 * albedo * trt) * gloss;
        // Diffuse: hair scatters light around the strands; wrap generously.
        let diffuse_wrap = clamp((ndl + 0.35) / 1.35, 0.0, 1.0);
        rad += albedo / PI * lit * diffuse_wrap;
        out += rad * hair;
    }
    return out;
}

// Octahedral unit vectors, for the coarse normal.
fn oct_encode(n: vec3<f32>) -> vec2<f32> {
    let m = n / (abs(n.x) + abs(n.y) + abs(n.z));
    let wrapped = (1.0 - abs(m.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), m.xy >= vec2<f32>(0.0));
    return select(wrapped, m.xy, m.z >= 0.0);
}

fn oct_decode(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

// The low two bits of normal X hold the quad sample index. Low bits
// of Y store crown coverage, leaving 11 bits for the direction.
// `forest`: forest_shade, three times UNORM8 beside the ground's own sun.
fn coarse_pack(so: SurfaceOut, sun: f32, sun_transmittance: f32, rep: u32, forest: vec3<f32>) -> vec4<u32> {
    // The upper half of y holds UNORM10 roughness and UNORM5 grass
    // coverage. Bit 31 stays reserved for an invalid terrain sample.
    let rough = u32(clamp(so.rough, 0.0, 1.0) * 1023.0 + 0.5);
    let grass = u32(clamp(field_grass, 0.0, 1.0) * 31.0 + 0.5);
    let crown = u32(clamp(field_crown, 0.0, 1.0) * 31.0 + 0.5);
    let shares = pack4x8unorm(vec4<f32>(sun, forest));
    return vec4<u32>(pack_rgb9e5(so.albedo), (shares >> 16u) | (rough << 16u) | (grass << 26u),
        (pack2x16snorm(oct_encode(so.normal)) & ~0x001f0003u) | (crown << 16u) | rep, (shares & 0xffffu) | (pack2x16float(vec2<f32>(0.0, sun_transmittance)) & 0xffff0000u));
}

fn coarse_rep(c: vec2<i32>, t: vec4<u32>) -> vec2<i32> {
    return min(c * 2 + vec2<i32>(i32(t.z & 1u), i32((t.z >> 1u) & 1u)), vec2<i32>(view.size.xy) - 1);
}

// The coarse sun march at full-resolution pixel `px`: bilinear over the
// quads that sampled the same surface (depth within 2 %), lit if none did.
fn coarse_sun_at(px: vec2<i32>, depth: f32) -> f32 {
    let dims = vec2<i32>(textureDimensions(terrain_coarse_tex));
    let q = (vec2<f32>(px) + 0.5) * 0.5 - 0.5;
    let base = vec2<i32>(floor(q));
    let f = q - floor(q);
    var sum = 0.0;
    var total = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2<i32>(k & 1, k >> 1);
        let c = clamp(base + o, vec2<i32>(0), dims - 1);
        let t = textureLoad(terrain_coarse_tex, c, 0);
        let value = unpack2x16float(t.w).y;
        if value < 0.0 { continue; }
        let d = textureLoad(depth_tex, coarse_rep(c, t), 0);
        if abs(d - depth) > 0.02 * depth { continue; }
        let wgt = max(select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1), 1e-4);
        sum += value * wgt;
        total += wgt;
    }
    return select(1.0, sum / total, total > 0.0);
}

@compute @workgroup_size(8, 8)
fn terrain_coarse(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = vec2<u32>(view.size.xy);
    let half = (size + 1u) / 2u;
    if gid.x >= half.x || gid.y >= half.y { return; }
    let cx = vec2<i32>(gid.xy);
    let invalid = vec4<u32>(0u, 0x80000000u, 0u, pack2x16float(vec2<f32>(0.0, -1.0)));
    // The quad's first terrain pixel (`rep`, kept in the normal's low bits)
    // stands for it, so ground between tree trunks still has a sample.
    var px = vec2<i32>(-1);
    var id = 0u;
    var rep = 0u;
    for (var k = 0u; k < 4u; k++) {
        let c = min(cx * 2 + vec2<i32>(i32(k & 1u), i32(k >> 1u)), vec2<i32>(size) - 1);
        if textureLoad(depth_tex, c, 0) <= 0.0 { continue; }
        let candidate = textureLoad(vis_tex, c, 0).r;
        if (candidate & 0x80000000u) != 0u { continue; }
        let flags = material(clusters[visible[candidate >> 7u].y].material).flags;
        if (flags & 2u) != 0u && ((flags >> 16u) & 0x3fffu) == 0u { px = c; id = candidate; rep = k; break; }
    }
    if px.x < 0 { textureStore(terrain_coarse_out, cx, invalid); return; }
    let vis = visible[id >> 7u];
    let cl = clusters[vis.y];
    let m = material(cl.material);
    let inst = instance_at(vis.x);
    let packed = tri_word(cl.first_tri + (id & 127u));
    let gust = triangle_wind(member_slot(vis.x), inst.r1.w, packed);
    var vi: array<u32, 3>;
    for (var k = 0u; k < 3u; k++) { vi[k] = vtx(cluster_vert(cl.first_vert + ((packed >> (8u * k)) & 0xffu))); }
    // The ray through the quad's centre, on the triangle of its terrain pixel.
    let centre = vec2<f32>(cx * 2) + 1.0;
    let ndc = vec2<f32>(centre.x / view.size.x * 2.0 - 1.0, 1.0 - centre.y / view.size.y * 2.0);
    let far = view.inv_view_proj * vec4<f32>(ndc, 1e-4, 1.0);
    let dir = normalize(far.xyz / far.w - view.cam.xyz);
    let p0 = triangle_wind_position(gust, xform(inst, pos_of(vi[0])));
    let p1 = triangle_wind_position(gust, xform(inst, pos_of(vi[1])));
    let p2 = triangle_wind_position(gust, xform(inst, pos_of(vi[2])));
    let e1 = p1 - p0;
    let e2 = p2 - p0;
    let pv = cross(dir, e2);
    let det = dot(e1, pv);
    let tv = view.cam.xyz - p0;
    let inv = select(1.0 / det, 0.0, abs(det) < 1e-12);
    let b1 = clamp(dot(tv, pv) * inv, 0.0, 1.0);
    let b2 = clamp(dot(dir, cross(tv, e1)) * inv, 0.0, 1.0 - b1);
    let b0 = 1.0 - b1 - b2;
    let p = p0 * b0 + p1 * b1 + p2 * b2;
    var n = vec3<f32>(0.0);
    let w = array<f32, 3>(b0, b1, b2);
    for (var k = 0u; k < 3u; k++) {
        let v = vi[k];
        n += vec3<f32>(vertex_f32(v + 3u), vertex_f32(v + 4u), vertex_f32(v + 5u)) * w[k];
    }
    n = normalize(triangle_wind_normal(gust, xform_dir(inst, n, cl.pad)));
    let geo_n = normalize(cross(e1, e2));
    // One full-resolution pixel's footprint, as `shade` filters there.
    let px_x = view.inv_view_proj * vec4<f32>(ndc + vec2<f32>(2.0 * view.size.z, 0.0), 1e-4, 1.0);
    let px_y = view.inv_view_proj * vec4<f32>(ndc - vec2<f32>(0.0, 2.0 * view.size.w), 1e-4, 1.0);
    let dir_x = normalize(px_x.xyz / px_x.w - view.cam.xyz);
    let dir_y = normalize(px_y.xyz / px_y.w - view.cam.xyz);
    let plane_d = dot(p - view.cam.xyz, geo_n);
    let hit_x = view.cam.xyz + dir_x * (plane_d / select(dot(dir_x, geo_n), 1e-6, abs(dot(dir_x, geo_n)) < 1e-6));
    let hit_y = view.cam.xyz + dir_y * (plane_d / select(dot(dir_y, geo_n), 1e-6, abs(dot(dir_y, geo_n)) < 1e-6));
    let reach = distance(p, view.cam.xyz) * 0.05 + 0.05;
    fp.dx = clamp(hit_x - p, vec3<f32>(-reach), vec3<f32>(reach));
    fp.dy = clamp(hit_y - p, vec3<f32>(-reach), vec3<f32>(reach));
    let mip_scale = select(1.0, view.extra.z, view.extra.z > 0.0);
    fp.dx *= mip_scale;
    fp.dy *= mip_scale;
    // The sun march past the shared map (`distant_sun_visibility`), once per
    // quad for every terrain material: it is smooth at the canopy's cell
    // size, and per pixel in shade it cost a tenth of the frame.
    var sun_transmittance = 1.0;
    let l = light.sun_dir.xyz;
    if gi.vol_dims.w != 0u && (gi.vol_dims.w & 4u) == 0u && shared_sun_fade(p) > 0.0 {
        sun_transmittance = transmittance(p + n * sign(dot(n, l) + 1e-4) * 0.2, l, 50.0);
    }
    if (m.flags & 32768u) == 0u {
        var out = invalid;
        out.z = rep;
        out.w = pack2x16float(vec2<f32>(1.0, sun_transmittance));
        textureStore(terrain_coarse_out, cx, out);
        return;
    }
    var local = vec3<f32>(0.0);
    for (var k = 0u; k < 3u; k++) { local += pos_of(vi[k]) * w[k]; }
    let corner = array<vec2<f32>, 3>(vec2<f32>(vertex_f32(vi[0] + 6u), vertex_f32(vi[0] + 7u)),
        vec2<f32>(vertex_f32(vi[1] + 6u), vertex_f32(vi[1] + 7u)), vec2<f32>(vertex_f32(vi[2] + 6u), vertex_f32(vi[2] + 7u)));
    let si = SurfaceIn(u32(max(-2 - source_layer(m.layer), 0)), vis.x, p, local, n, dir, vec3<f32>(b0, b1, b2),
        corner[0], corner[1], corner[2], fp.dx, fp.dy, m.tint, m.roughness, m.metal, m.scale, light.anim.x);
    field_sun = 1.0;
    field_grass = 0.0;
    field_crown = 0.0;
    field_corner_y = vec3<f32>(pos_of(vi[0]).y, pos_of(vi[1]).y, pos_of(vi[2]).y);
    // The projected forest is evaluated at full resolution (forest_over).
    field_bare = far_forest_full_res(p, m.scale);
    let so = field_surface(si, m.layer);
    let ground_sun = field_sun;
    var forest = vec3<f32>(0.0);
    if field_bare { forest = forest_shade(si); }
    textureStore(terrain_coarse_out, cx, coarse_pack(so, ground_sun, sun_transmittance, rep, forest));
}

struct CoarseSurface { ok: bool, so: SurfaceOut, sun: f32, grass: f32, crown: f32, forest: vec3<f32> };
// The coarse material at full-resolution pixel `px` (depth `depth`): the
// four nearest quad centres, bilinear, if all are terrain on the same
// surface (depth within 2 %); else not ok and the pixel evaluates its own.
fn coarse_surface(px: vec2<i32>, depth: f32) -> CoarseSurface {
    var out: CoarseSurface;
    let dims = vec2<i32>(textureDimensions(terrain_coarse_tex));
    let q = (vec2<f32>(px) + 0.5) * 0.5 - 0.5;
    let base = vec2<i32>(floor(q));
    let f = q - floor(q);
    var albedo = vec3<f32>(0.0);
    var normal = vec3<f32>(0.0);
    var rough = 0.0;
    var sun = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2<i32>(k & 1, k >> 1);
        let c = clamp(base + o, vec2<i32>(0), dims - 1);
        let t = textureLoad(terrain_coarse_tex, c, 0);
        if (t.y & 0x80000000u) != 0u { return out; }
        let d = textureLoad(depth_tex, coarse_rep(c, t), 0);
        if abs(d - depth) > 0.02 * depth { return out; }
        let wgt = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        let shares = unpack4x8unorm((t.w & 0xffffu) | (t.y << 16u));
        albedo += unpack_rgb9e5(t.x) * wgt;
        rough += f32((t.y >> 16u) & 1023u) * (wgt / 1023.0);
        out.grass += f32(t.y >> 26u) * (wgt / 31.0);
        out.crown += f32((t.z >> 16u) & 31u) * (wgt / 31.0);
        normal += oct_decode(unpack2x16snorm((t.z & ~0x001f0000u) | 0x00100000u)) * wgt;
        sun += shares.x * wgt;
        out.forest += shares.yzw * wgt;
    }
    out.ok = true;
    out.so = SurfaceOut(albedo, normalize(normal), rough, 0.0, vec3<f32>(0.0));
    out.sun = sun;
    return out;
}

@compute @workgroup_size(8, 8)
fn shade_voxels(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = vec2<u32>(view.size.xy);
    if gid.x >= size.x || gid.y >= size.y { return; }
    let px = vec2<i32>(gid.xy);
    let depth = textureLoad(depth_tex, px, 0);
    if depth <= 0.0 { return; }
    if (textureLoad(vis_tex, px, 0).r & 0x80000000u) == 0u { return; }
    let ndc = vec2<f32>((f32(gid.x) + 0.5) / view.size.x * 2.0 - 1.0, 1.0 - (f32(gid.y) + 0.5) / view.size.y * 2.0);
    let far = view.inv_view_proj * vec4<f32>(ndc, 1e-4, 1.0);
    shade_voxel(px, size, normalize(far.xyz / far.w - view.cam.xyz), depth);
}

// Sky for tiles without geometry; tiles with any are listed for `shade`.
// Same sky as `shade` writes for its own background pixels.
@compute @workgroup_size(8, 8)
fn classify(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_index) local: u32, @builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let size = vec2<u32>(view.size.xy);
    if local == 0u { atomicStore(&tile_has_geometry, 0u); }
    workgroupBarrier();
    let inside = all(gid.xy < size);
    var depth = 0.0;
    if inside { depth = textureLoad(depth_tex, vec2<i32>(gid.xy), 0); }
    if depth > 0.0 { atomicOr(&tile_has_geometry, 1u); }
    workgroupBarrier();
    let any_geometry = atomicLoad(&tile_has_geometry);
    if any_geometry != 0u {
        if local == 0u { shade_scratch.words[shade_scratch.tiles_at + atomicAdd(&shade_scratch.tiles_x, 1u)] = wid.y * groups.x + wid.x; }
        return;
    }
    if !inside { return; }
    let ndc = vec2<f32>((f32(gid.x) + 0.5) / view.size.x * 2.0 - 1.0, 1.0 - (f32(gid.y) + 0.5) / view.size.y * 2.0);
    let far = view.inv_view_proj * vec4<f32>(ndc, 1e-4, 1.0);
    let dir = normalize(far.xyz / far.w - view.cam.xyz);
    textureStore(out_hdr, vec2<i32>(gid.xy), vec4<f32>(visible_background_radiance(dir), 1.0));
}

// KERN_SPLIT_FULL_SHADE (shade-split-plan.md): the full pass in stages,
// one function each, so a kernel calls only the stages it runs.
// `full_pixel` finds the triangle and point under a pixel, `full_material`
// turns it into a surface (`object_material`, `terrain_material`: one
// surface kernel each; the first is the only stage that reaches
// game_surface), `sun_shadows` and `contact_terms` work out what the sun and
// sky reach (`shade_full_terms`) and `full_light` lights the surface with
// them (`shade_full_light_terms`). `shade` runs them all, `shade_full_light`
// everything after the surface. So the light and terms kernels can be made
// from the game-free module (shaders::GameFree). One kernel spilled 3 KiB of
// registers a thread on an M5 Pro (27 November 2026).
// KERN_SPLIT_GAME_SURFACE: `shade_full_surface` comes from the game-free
// module and is the same pipeline for every game; `shade_full_game_surface`
// then writes the pixels of the game's own materials (SURFACE) over it, and
// calls nothing it does not need (`surface_pixel`, `game_material`).
// GAME_PIXELS: that kernel, in the code both share.
override GAME_PIXELS: bool = false;
// The surface kernel's result: the surface in surface_out (rgba32uint, see
// `shade_full_surface`), its emission as a buffer, not a fifth storage
// texture (WebGPU allows 4).
@group(3) @binding(37) var<storage, read_write> split_emit_out: array<vec2<u32>>;
@group(3) @binding(38) var<storage, read> split_emit_in: array<vec2<u32>>;
// KERN_SPLIT_FULL_SHADE=2: `shade_full_terms` works out the
// sun shadow and contact/SSAO terms between the two passes; the light pass
// reads them (sun and far shadow, contact x/y as halves).
@group(3) @binding(39) var<storage, read_write> split_terms_out: array<vec2<u32>>;
@group(3) @binding(40) var<storage, read> split_terms_in: array<vec2<u32>>;

// The point under a pixel of the full pass: what `full_pixel` finds for
// the material and light stages. `ok` is false when the pixel is done
// (outside the view, background, voxel, another class, probe 2).
struct FullPixel {
    // A voxel, for `shade` to light (without VOXEL_PASS); `ok` is false.
    voxel: bool,
    ok: bool,
    px: vec2<i32>,
    size: vec2<u32>,
    dir: vec3<f32>,
    depth: f32,
    vis: vec2<u32>,
    cl_material: u32,
    inst: Instance,
    m: Material,
    gust: vec3<f32>,
    vi: array<u32, 3>,
    bary: vec3<f32>,
    e1: vec3<f32>,
    e2: vec3<f32>,
    p: vec3<f32>,
    uv: vec2<f32>,
    authored_normal: vec3<f32>,
    // The smooth normal (two-sided cards turned to the viewer), before relief.
    n: vec3<f32>,
    geo_n: vec3<f32>,
    dist: f32,
    duv_x: vec2<f32>,
    duv_y: vec2<f32>,
};

// The material stage's result: what the light stage reads. The split
// stores base, tex_alpha, n, rough, metal, occlusion * bark_ao, gloss and
// emit; the rest takes its default there (scenes with cars or terrain do
// not split).
struct FullSurface {
    base: vec3<f32>,
    tex_alpha: f32,
    n: vec3<f32>,
    rough: f32,
    metal: f32,
    occlusion: f32,
    bark_ao: f32,
    gloss: f32,
    emit: vec3<f32>,
    coat: f32,
    coat_rough: f32,
    coat_n: vec3<f32>,
    glint: vec3<f32>,
    car_debug: vec3<f32>,
    meadow_ground_sky: f32,
};

@compute @workgroup_size(8, 8)
fn shade(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>, @builtin(local_invocation_index) local:u32) {
    find_tile_lamps(wid, lid, local);
    let g = full_pixel(wid, lid, local);
    if VOXEL_SURFACE && g.voxel { shade_voxel(g.px, g.size, g.dir, g.depth); }
    if !g.ok { return; }
    let s = full_material(g);
    if SHADE_PROBE == 3u { textureStore(out_hdr,g.px,vec4<f32>(min(s.base,vec3<f32>(65504.0)),1.0)); return; }
    let q = light_point(g, s);
    let sky = sky_seen(g, q);
    full_light(g, s, q, sun_shadows(g, s, q), contact_terms(g, s, q, sky.x, pixel_ao(g)), sky);
    if SHADE_DIAGNOSTICS { shade_diagnostics(g, s, q); }
}

// Everything but terrain.
@compute @workgroup_size(8, 8)
fn shade_full_surface(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let g = surface_pixel(wid, lid, OBJECT_PIXELS);
    if g.ok { store_full_surface(g, object_material(g)); }
}

// The terrain, in scenes that have it.
@compute @workgroup_size(8, 8)
fn shade_full_terrain_surface(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let g = surface_pixel(wid, lid, TERRAIN_PIXELS);
    if g.ok { store_full_surface(g, terrain_material(g)); }
}

// The game's own materials over what `shade_full_surface` stored
// (GAME_PIXELS, made from the game's module).
@compute @workgroup_size(8, 8)
fn shade_full_game_surface(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let g = surface_pixel(wid, lid, GAME_SURFACE_PIXELS);
    if g.ok { store_full_surface(g, game_material(g)); }
}

// Four words in `surface_out` (base and albedo alpha, normal, roughness,
// metalness, occlusion, gloss) and two in the emission buffer (emission,
// coat). Car parts and terrain have more to say and leave some of that
// unused, so they put it there: a car part no albedo alpha (its coat) and no
// emission (the coat's normal, the glint), terrain no albedo alpha (grass and
// meadow cover) and no coat (sun and tree shadow of its own field).
// A share in 8 bits, rounded up. The light kernel compares roughness with
// thresholds (0.55, `gi.trace.y`) and a coat with 0: a material authored at
// exactly 0.55 must not come back as 140/255 and take the other branch.
fn share_up(v: f32) -> f32 { return ceil(clamp(v, 0.0, 1.0) * 255.0 - 0.01) / 255.0; }

fn store_full_surface(g: FullPixel, s: FullSurface) {
    if SHADE_PROBE == 3u { textureStore(out_hdr,g.px,vec4<f32>(min(s.base,vec3<f32>(65504.0)),1.0)); return; }
    var blue = pack2x16float(vec2<f32>(s.base.b, s.tex_alpha));
    let e = min(s.emit, vec3<f32>(65504.0));
    var more = vec2<u32>(pack2x16float(e.rg), pack2x16float(vec2<f32>(e.b, s.coat)));
    if FEATURE_CARS && (g.m.flags & 0x3fff0000u) != 0u {
        blue = (blue & 0xffffu) | (pack4x8unorm(vec4<f32>(0.0, 0.0, share_up(s.coat), s.coat_rough)) & 0xffff0000u);
        more = vec2<u32>(pack2x16snorm(oct_encode(s.coat_n)), pack_rgb9e5(s.glint));
    } else if FEATURE_TERRAIN && (g.m.flags & 2u) != 0u {
        // Only SURFACE terrain has crowns, only the other kind has the meadow sky term.
        let cover = select(s.meadow_ground_sky, field_crown, (g.m.flags & 32768u) != 0u);
        blue = (blue & 0xffffu) | (pack4x8unorm(vec4<f32>(0.0, 0.0, field_grass, cover)) & 0xffff0000u);
        more = vec2<u32>(pack_rgb9e5(e), pack2x16float(vec2<f32>(field_sun, far_tree_shadow)));
    }
    textureStore(surface_out, g.px, vec4<u32>(pack2x16float(s.base.rg), blue,
        pack2x16snorm(oct_encode(s.n)), pack4x8unorm(vec4<f32>(share_up(s.rough), s.metal, s.occlusion * s.bark_ao, s.gloss))));
    split_emit_out[u32(g.px.y) * u32(g.size.x) + u32(g.px.x)] = more;
}

// The surface `store_full_surface` stored for this pixel.
fn load_full_surface(g: FullPixel) -> FullSurface {
    let words = textureLoad(surface_in, g.px, 0);
    let more = split_emit_in[u32(g.px.y) * u32(g.size.x) + u32(g.px.x)];
    let blue = unpack2x16float(words.y);
    let n = oct_decode(unpack2x16snorm(words.z));
    let r = unpack4x8unorm(words.w);
    let e = unpack2x16float(more.y);
    var s = FullSurface(vec3<f32>(unpack2x16float(words.x), blue.x), blue.y, n, r.x, r.y, r.z, 1.0, r.w, vec3<f32>(unpack2x16float(more.x), e.x),
        e.y, 0.04, n, vec3<f32>(0.0), vec3<f32>(0.0), 1.0);
    let extra = unpack4x8unorm(words.y).zw;
    if FEATURE_CARS && (g.m.flags & 0x3fff0000u) != 0u {
        s.tex_alpha = 1.0;
        s.coat = extra.x; s.coat_rough = extra.y;
        s.coat_n = oct_decode(unpack2x16snorm(more.x));
        s.glint = unpack_rgb9e5(more.y);
        s.emit = vec3<f32>(0.0);
    } else if FEATURE_TERRAIN && (g.m.flags & 2u) != 0u {
        s.tex_alpha = 1.0;
        s.coat = select(0.0, 1.0, (g.m.flags & 32u) != 0u);
        s.emit = unpack_rgb9e5(more.x);
        field_grass = extra.x;
        if (g.m.flags & 32768u) != 0u { field_crown = extra.y; } else { s.meadow_ground_sky = extra.y; }
        field_sun = e.x; far_tree_shadow = e.y;
    }
    return s;
}

// Three shares (0 to 1) in a word, 11, 10 and 11 bits, as their square root:
// 0 and 1 stay exact and a dark corner keeps its steps small.
fn pack_shares(v: vec3<f32>) -> u32 {
    let q = vec3<u32>(sqrt(clamp(v, vec3<f32>(0.0), vec3<f32>(1.0))) * vec3<f32>(2047.0, 1023.0, 2047.0) + 0.5);
    return q.x | (q.y << 11u) | (q.z << 21u);
}
fn unpack_shares(w: u32) -> vec3<f32> {
    let v = vec3<f32>(vec3<u32>(w & 2047u, (w >> 11u) & 1023u, w >> 21u)) / vec3<f32>(2047.0, 1023.0, 2047.0);
    return v * v;
}

fn pixel_ao(g: FullPixel) -> f32 {
    if SHADE_PROBE == 11u || SHADE_PROBE == 4u || SHADE_PROBE == 6u { return 1.0; }
    return screen_space_ao(g.px, g.size, g.p, g.n, g.dist, g.px);
}

@compute @workgroup_size(8, 8)
fn shade_full_terms(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let g = surface_pixel(wid, lid, ALL_PIXELS);
    if !g.ok || SHADE_PROBE == 3u { return; }
    store_full_terms(g, pixel_ao(g));
}

fn store_full_terms(g: FullPixel, screen_ao: f32) {
    let s = load_full_surface(g);
    let q = light_point(g, s);
    var sky = vec2<f32>(1.0);
    if SHADE_PROBE != 4u { sky = sky_seen(g, q); }
    let sun_vis = sun_shadows(g, s, q);
    let contact = contact_terms(g, s, q, sky.x, screen_ao);
    split_terms_out[u32(g.px.y) * u32(g.size.x) + u32(g.px.x)] =
        vec2<u32>(pack_shares(vec3<f32>(sun_vis, sky.x)), pack_shares(vec3<f32>(contact, sky.y)));
}

// KERN_HALF_AO: screen_space_ao once per 2x2 pixels, before the terms, from
// the depth alone. A texel holds the occluded share and the distance of its
// block's first pixel as halves; zero is open sky.
@group(3) @binding(41) var half_ao_out: texture_storage_2d<r32uint, write>;
@group(3) @binding(42) var half_ao_in: texture_2d<u32>;

fn depth_point(px: vec2<i32>, size: vec2<u32>, depth: f32) -> vec3<f32> {
    let ndc = (vec2<f32>(px) + 0.5) / vec2<f32>(size) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let h = view.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    return h.xyz / h.w;
}

// The step along one screen axis on the surface under px: to the neighbour
// nearer in depth, so an edge does not bend it.
fn depth_step(px: vec2<i32>, axis: vec2<i32>, size: vec2<u32>, depth: f32, p: vec3<f32>) -> vec3<f32> {
    let last = vec2<i32>(size) - 1;
    let ahead = min(px + axis, last);
    let behind = max(px - axis, vec2<i32>(0));
    let da = textureLoad(depth_tex, ahead, 0);
    let db = textureLoad(depth_tex, behind, 0);
    if all(behind == px) || (any(ahead != px) && abs(da - depth) < abs(db - depth)) {
        return depth_point(ahead, size, max(da, 1e-6)) - p;
    }
    return p - depth_point(behind, size, max(db, 1e-6));
}

@compute @workgroup_size(8, 8)
fn shade_half_ao(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = vec2<u32>(view.size.xy);
    if any(gid.xy * 2u >= size) { return; }
    let px = vec2<i32>(gid.xy * 2u);
    let depth = textureLoad(depth_tex, px, 0);
    var texel = vec2<f32>(0.0);
    if depth > 0.0001 {
        let p = depth_point(px, size, depth);
        let to_eye = view.cam.xyz - p;
        let dist = length(to_eye);
        var n = normalize(cross(depth_step(px, vec2<i32>(1, 0), size, depth, p), depth_step(px, vec2<i32>(0, 1), size, depth, p)));
        if dot(n, to_eye) < 0.0 { n = -n; }
        texel = vec2<f32>(1.0 - screen_space_ao(px, size, p, n, dist, vec2<i32>(gid.xy)), min(dist, 60000.0));
    }
    textureStore(half_ao_out, vec2<i32>(gid.xy), vec4<u32>(pack2x16float(texel), 0u, 0u, 0u));
}

// The nine half-resolution texels around a pixel, those at its own distance
// first: enough of them to average the noise of four rays each.
fn half_ao(g: FullPixel) -> f32 {
    let at = vec2<f32>(g.px) * 0.5;
    let base = vec2<i32>(round(at));
    let last = vec2<i32>((g.size + 1u) / 2u) - 1;
    var sum = vec2<f32>(0.0, 0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = base + vec2<i32>(x, y);
            let texel = unpack2x16float(textureLoad(half_ao_in, clamp(q, vec2<i32>(0), last), 0).r);
            let tent = max(1.5 - abs(vec2<f32>(q) - at), vec2<f32>(0.0));
            let off = abs(texel.y - g.dist) / (0.02 * g.dist + 0.01);
            // Never quite zero: a pixel thinner than the blocks takes what is there.
            let w = (tent.x * tent.y + 1e-3) * max(exp2(-off * off), 1e-4);
            sum += vec2<f32>(texel.x, 1.0) * w;
        }
    }
    return 1.0 - sum.x / sum.y;
}

@compute @workgroup_size(8, 8)
fn shade_full_terms_ao(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let g = surface_pixel(wid, lid, ALL_PIXELS);
    if !g.ok || SHADE_PROBE == 3u { return; }
    store_full_terms(g, half_ao(g));
}

@compute @workgroup_size(8, 8)
fn shade_full_light_terms(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>, @builtin(local_invocation_index) local:u32) {
    find_tile_lamps(wid, lid, local);
    let g = full_pixel(wid, lid, local);
    if !g.ok { return; }
    if SHADE_PROBE == 3u { textureStore(out_hdr,g.px,vec4<f32>(min(g.m.tint,vec3<f32>(65504.0)),1.0)); return; }
    let terms = split_terms_in[u32(g.px.y) * u32(g.size.x) + u32(g.px.x)];
    let s = load_full_surface(g);
    let a = unpack_shares(terms.x);
    let b = unpack_shares(terms.y);
    full_light(g, s, light_point(g, s), a.xy, b.xy, vec2<f32>(a.z, b.z));
}

@compute @workgroup_size(8, 8)
fn shade_full_light(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>, @builtin(local_invocation_index) local:u32) {
    find_tile_lamps(wid, lid, local);
    let g = full_pixel(wid, lid, local);
    if !g.ok { return; }
    if SHADE_PROBE == 3u { textureStore(out_hdr,g.px,vec4<f32>(min(g.m.tint,vec3<f32>(65504.0)),1.0)); return; }
    let s = load_full_surface(g);
    let q = light_point(g, s);
    let sky = sky_seen(g, q);
    full_light(g, s, q, sun_shadows(g, s, q), contact_terms(g, s, q, sky.x, pixel_ao(g)), sky);
}

// The six local vertices of live_blades::ovate_leaves have a fixed
// order. Reconstruct the blade coordinates without displacing its wind
// pivot. Fade the midrib and finer veins before they become subpixel.
fn blade_tint(packed: u32, bary: vec3<f32>, pixels: f32) -> vec3<f32> {
    let rim = array<vec2<f32>, 6>(vec2f(0,0), vec2f(0.81,0.21), vec2f(-0.81,0.25),
                                  vec2f(0.65,0.64), vec2f(-0.65,0.60), vec2f(0,1));
    let ids = (vec3u(packed, packed >> 8u, packed >> 16u) & vec3u(255u)) % vec3u(6u);
    let st = rim[ids.x] * bary.x + rim[ids.y] * bary.y + rim[ids.z] * bary.z;
    let x = abs(st.x);
    let rib = 1.0 - smoothstep(0.0, 0.065 - 0.045 * st.y, x);
    let veins = abs(fract(6.0 * (st.y - 0.21 * x - 0.07 * x * x)) - 0.5);
    let detail = (1.0 - smoothstep(0.0, 0.12, veins)) * smoothstep(48.0, 120.0, pixels);
    let vein = rib * (1.0 - 0.5 * st.y) + 0.24 * detail * (1.0 - x);
    let tint = vec3f(0.91 + 0.17 * st.y) + vein * vec3f(0.75, 0.51, 0.22);
    return mix(vec3f(1.0), tint, smoothstep(15.0, 60.0, pixels));
}

// SKIP_HIDDEN_MEADOW: grass drawn later covers this pixel whole.
fn hidden_by_meadow(at: vec2<u32>, size: vec2<u32>) -> bool {
    if light.sky.z!=0.0 || any(at>=size) || shade_scratch.width!=size.x || shade_scratch.height!=size.y { return false; }
    return (shade_scratch.words[2u*(at.y*shade_scratch.row_pairs+at.x)]&0x80000000u)!=0u && textureLoad(depth_tex,vec2<i32>(at),0)>0.0;
}

// The triangle and point under the pixel of workgroup `wid`, thread `lid`.
// The 8x8 tile a workgroup lights. With sky tiles the dispatch walks the
// list of tiles with geometry.
fn shade_tile(wid: vec3<u32>) -> vec2<u32> {
    if !SKY_TILES { return wid.xy; }
    let t = shade_scratch.words[shade_scratch.tiles_at + wid.x];
    let across = (u32(view.size.x) + 7u) / 8u;
    return vec2<u32>(t % across, t / across);
}
// Which lamps `full_light` walks for this tile. First in an entry point,
// before any return (barriers).
fn find_tile_lamps(wid: vec3<u32>, lid: vec3<u32>, lane: u32) {
    if FEATURE_LOCAL_LIGHTS && LIGHT_TILES && headlights.count.y > 0u {
        tile_lamps = local_light_tile(vec3<u32>(shade_tile(wid) * 8u + lid.xy, 0u), lane);
    }
}
fn full_pixel(wid: vec3<u32>, lid: vec3<u32>, local: u32) -> FullPixel {
    var out: FullPixel;
    let size = vec2<u32>(view.size.xy);
    let gid = vec3<u32>(shade_tile(wid) * 8u + lid.xy, 0u);
    var hidden=false;
    if SKIP_HIDDEN_MEADOW {
        // All invocations participate in barriers, including edge workgroups.
        // Count the actual early returns, with only one global atomic per tile.
        if local==0u {atomicStore(&hidden_meadow_count,0u);}
        workgroupBarrier();
        hidden=hidden_by_meadow(gid.xy,size);
        if hidden {atomicAdd(&hidden_meadow_count,1u);}
        workgroupBarrier();
        if local==0u {let count=atomicLoad(&hidden_meadow_count);if count!=0u {atomicAdd(&shade_scratch.skipped,count);}}
    }
    if gid.x >= size.x || gid.y >= size.y {
        return out;
    }
    let px = vec2<i32>(gid.xy);
    if hidden {
        // Later source alpha is exactly1. Keep a finite initialized background
        // for intervening premultiplied layers; no partial coverage is skipped.
        textureStore(out_hdr,px,vec4<f32>(0.0,0.0,0.0,1.0));return out;
    }
    let ndc = vec2<f32>((f32(gid.x) + 0.5) / view.size.x * 2.0 - 1.0, 1.0 - (f32(gid.y) + 0.5) / view.size.y * 2.0);
    let far = view.inv_view_proj * vec4<f32>(ndc, 1e-4, 1.0);
    let dir = normalize(far.xyz / far.w - view.cam.xyz);
    let depth = textureLoad(depth_tex, px, 0);
    if depth <= 0.0 {
        if SHADE_CLASS != 1u { textureStore(out_hdr, px, vec4<f32>(visible_background_radiance(dir), 1.0)); }
        return out;
    }
    if VOXEL_OCCLUSION && textureLoad(voxel_depth, px, 0) > depth { return out; }
    let id = textureLoad(vis_tex, px, 0).r;
    if VOXEL_SURFACE && (id & 0x80000000u) != 0u {
        out.voxel = !VOXEL_PASS;
        out.px = px; out.size = size; out.dir = dir; out.depth = depth;
        return out;
    }
    return pixel_point(px, size, ndc, dir, depth, id);
}

// The fog of a reflection probe's capture, over the lit face (a copy of it in
// `probe_radiance`): marched along the capture ray, to the grid's reach. A
// kernel of its own, made for the first capture with fog: in the light
// kernel every game waited for it, a third of that kernel's compile time in
// Chromium (engine/docs/shade-split-plan.md).
@group(3) @binding(41) var probe_radiance: texture_2d<f32>;
@compute @workgroup_size(8, 8)
fn shade_probe_fog(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = vec2<u32>(view.size.xy);
    if any(gid.xy >= size) { return; }
    let px = vec2<i32>(gid.xy);
    // Only what `full_light` lit: no sky, no voxel trees.
    let depth = textureLoad(depth_tex, px, 0);
    if depth <= 0.0 { return; }
    if SKIP_HIDDEN_MEADOW && hidden_by_meadow(gid.xy, size) { return; }
    if VOXEL_OCCLUSION && textureLoad(voxel_depth, px, 0) > depth { return; }
    if VOXEL_SURFACE && (textureLoad(vis_tex, px, 0).r & 0x80000000u) != 0u { return; }
    let ndc = vec2<f32>((f32(gid.x) + 0.5) / view.size.x * 2.0 - 1.0, 1.0 - (f32(gid.y) + 0.5) / view.size.y * 2.0);
    let far = view.inv_view_proj * vec4<f32>(ndc, 1e-4, 1.0);
    let dir = normalize(far.xyz / far.w - view.cam.xyz);
    let ahead = view.inv_view_proj * vec4<f32>(0.0, 0.0, 1e-4, 1.0);
    let dist = view.params.y / (depth * max(dot(dir, normalize(ahead.xyz / ahead.w - view.cam.xyz)), 1e-3));
    let fw = fog_capture(view.cam.xyz, view.cam.xyz + dir * min(dist, gi.fog.z), px);
    let lit = textureLoad(probe_radiance, px, 0);
    textureStore(out_hdr, px, vec4<f32>(min(lit.rgb * fw.a + fw.rgb, vec3<f32>(65504.0)), lit.a));
}

// Which pixels a kernel of the split takes (`surface_pixel`).
const OBJECT_PIXELS: u32 = 0u;
const TERRAIN_PIXELS: u32 = 1u;
const GAME_SURFACE_PIXELS: u32 = 2u;
const ALL_PIXELS: u32 = 3u;

// `full_pixel` for the split's kernels before the light: only the pixels
// that kernel makes, no sky and no voxel lighting, so none of their code is in those
// kernels. A browser's compiler goes through all a kernel can call, run or not.
fn surface_pixel(wid: vec3<u32>, lid: vec3<u32>, which: u32) -> FullPixel {
    var none: FullPixel;
    let gid = wid.xy * 8u + lid.xy;
    let size = vec2<u32>(view.size.xy);
    if any(gid >= size) { return none; }
    let px = vec2<i32>(gid);
    let depth = textureLoad(depth_tex, px, 0);
    if depth <= 0.0 { return none; }
    if SKIP_HIDDEN_MEADOW && hidden_by_meadow(gid, size) { return none; }
    if VOXEL_OCCLUSION && textureLoad(voxel_depth, px, 0) > depth { return none; }
    let id = textureLoad(vis_tex, px, 0).r;
    if VOXEL_SURFACE && (id & 0x80000000u) != 0u { return none; }
    let flags = material(clusters[visible[id >> 7u].y].material).flags;
    // TERRAIN + SURFACE is the engine's terrain, not the game's surface.
    if which == GAME_SURFACE_PIXELS {
        if (flags & (32768u | 2u)) != 32768u { return none; }
    } else if which != ALL_PIXELS && terrain_flags(flags) != (which == TERRAIN_PIXELS) { return none; }
    let ndc = vec2<f32>((f32(gid.x) + 0.5) / view.size.x * 2.0 - 1.0, 1.0 - (f32(gid.y) + 0.5) / view.size.y * 2.0);
    let far = view.inv_view_proj * vec4<f32>(ndc, 1e-4, 1.0);
    return pixel_point(px, size, ndc, normalize(far.xyz / far.w - view.cam.xyz), depth, id);
}

// Terrain: a TERRAIN material that is not a car part (car materials keep
// their index in bits 16.. and may carry low flag bits of their own).
fn terrain_flags(flags: u32) -> bool { return (flags & 2u) != 0u && (flags & 0x3fff0000u) == 0u; }

// The point under the pixel `px` on the triangle `id` (vis_tex).
fn pixel_point(px: vec2<i32>, size: vec2<u32>, ndc: vec2<f32>, dir: vec3<f32>, depth: f32, id: u32) -> FullPixel {
    var out: FullPixel;
    let vis = visible[id >> 7u];
    let tri = id & 127u;
    let cl = clusters[vis.y];
    terrain_pixel = terrain_flags(material(cl.material).flags);
    if SHADE_CLASS != 0u && terrain_pixel != (SHADE_CLASS == 1u) { return out; }
    if SHADE_PROBE == 1u { textureStore(out_hdr,px,vec4<f32>(vec3<f32>(f32(id&255u)/255.0),1.0)); return out; }
    let owner = instance_at(vis.x);
    let inst = baked_branch(owner, cl.pad, tri, wind_coefficients[member_slot(vis.x)].w);
    irradiance_receiver_radius = select(0.0, 0.5, (inst.flags & 64u) != 0u);
    let packed = tri_word(cl.first_tri + tri);
    let gust = triangle_wind(member_slot(vis.x), owner.r1.w, packed);
    var vi: array<u32, 3>;
    for (var k = 0u; k < 3u; k++) {
        vi[k] = vtx(cluster_vert(cl.first_vert + ((packed >> (8u * k)) & 0xffu)));
    }
    // Match the actual deformed raster triangle before ray intersection and
    // texture derivatives. Rest-pose reconstruction would slide UVs and light.
    let blade_pose = source_blade_pose(vis.x, inst, cl.pad, vi[0]);
    let p0 = triangle_wind_position(gust, xform(inst, live_leaf_point(pos_of(vi[0]), blade_pose)));
    let p1 = triangle_wind_position(gust, xform(inst, live_leaf_point(pos_of(vi[1]), blade_pose)));
    let p2 = triangle_wind_position(gust, xform(inst, live_leaf_point(pos_of(vi[2]), blade_pose)));
    // Ray-triangle intersection for perspective-correct barycentrics.
    let e1 = p1 - p0;
    let e2 = p2 - p0;
    let pv = cross(dir, e2);
    let det = dot(e1, pv);
    let tv = view.cam.xyz - p0;
    let inv = select(1.0 / det, 0.0, abs(det) < 1e-12);
    let b1 = clamp(dot(tv, pv) * inv, 0.0, 1.0);
    let qv = cross(tv, e1);
    let b2 = clamp(dot(dir, qv) * inv, 0.0, 1.0 - b1);
    let b0 = 1.0 - b1 - b2;
    let p = p0 * b0 + p1 * b1 + p2 * b2;
    var n = vec3<f32>(0.0);
    var uv = vec2<f32>(0.0);
    let w = array<f32, 3>(b0, b1, b2);
    for (var k = 0u; k < 3u; k++) {
        let v = vi[k];
        n += vec3<f32>(vertex_f32(v + 3u), vertex_f32(v + 4u), vertex_f32(v + 5u)) * w[k];
        uv += vec2<f32>(vertex_f32(v + 6u), vertex_f32(v + 7u)) * w[k];
    }
    if blade_pose.w != 0.0 { n = live_leaf_turn(n, blade_pose.w); }
    let authored_normal = n;
    n = normalize(triangle_wind_normal(gust, xform_dir(inst, n, cl.pad)));
    let geo_n = normalize(cross(e1, e2));
    sun_receiver_tri[0]=p0;sun_receiver_tri[1]=p1;sun_receiver_tri[2]=p2;
    sun_receiver_tri_set=true;
    sun_receiver_error=cl.own_error*inst.scale;
    var m = material(cl.material);
    // Probe 12: no material work (textures, procedural, surfaces, weather), as a
    // light pass reading the surface from a prepass would run.
    if SHADE_PROBE == 12u { m.layer = -1; m.flags = (m.flags & 0xc0000009u) | 1024u; }
    skin_round = p;
    skin_bend = 0.0;
    if FEATURE_SKIN_HAIR && !GAME_PIXELS && (m.flags & 0x40000000u) != 0u {
        var bend = vec3<f32>(0.0);
        var corner: array<vec3<f32>, 3>;
        for (var k = 0u; k < 3u; k++) {
            let v = vi[k];
            let nk = normalize(xform_dir(inst, vec3<f32>(vertex_f32(v + 3u), vertex_f32(v + 4u), vertex_f32(v + 5u)), cl.pad));
            corner[k] = nk;
        }
        bend = vec3<f32>(distance(corner[0], corner[1]) / max(length(p1 - p0), 1e-6), distance(corner[1], corner[2]) / max(length(p2 - p1), 1e-6),
            distance(corner[2], corner[0]) / max(length(p0 - p2), 1e-6));
        skin_bend = min((bend.x + bend.y + bend.z) / 3.0, 150.0);
        // Where the point lies on the rounded surface: on the plane of each
        // corner, where that lies outside the triangle, weighted as the point is.
        skin_round = p + b0 * max(dot(p0 - p, corner[0]), 0.0) * corner[0] + b1 * max(dot(p1 - p, corner[1]), 0.0) * corner[1]
            + b2 * max(dot(p2 - p, corner[2]), 0.0) * corner[2];
    }
    // Two-sided cards and backfaces face the viewer. A broad leaf takes the
    // side its triangle shows: its normals bend over the blade, and by the
    // normal alone a leaf seen from just above was lit as its underside.
    let away = select(dot(n, dir), dot(n, geo_n) * dot(geo_n, dir), broad_leaf(m) > 0.0);
    if away > 0.0 && (m.flags & 8u) != 0u && (m.flags & 64u) == 0u {
        n = -n;
    }
    // Keep the smooth authored normal before texture relief. Visibility
    // traced around a flat triangle normal changes abruptly at every edge.
    let surface_n = n;
    let dist = distance(p, view.cam.xyz);
    if FEATURE_FOLIAGE && (vis.x & VIRTUAL_MEMBER) != 0u && (cl.pad & LIVE_BLADE_CLUSTER) != 0u && uv.x < -7.0 {
        let reach = f32(bitcast<u32>(vertex_f32(vi[0] + 7u)) & 127u) * (0.16 / 127.0);
        let pixels = reach * inst.scale * view.cam.w / max(dist, 0.01);
        if pixels > 15.0 { m.tint *= blade_tint(packed, vec3f(b0,b1,b2), pixels); }
    }
    set_pixel_footprint(ndc, p, geo_n, dist);
    // Reconstruct output-resolution detail rather than selecting coarse
    // input-resolution mip levels. Zero retains native and shadow behavior.
    let mip_scale = select(1.0, view.extra.z, view.extra.z > 0.0);
    fp.dx *= mip_scale;
    fp.dy *= mip_scale;
    let duv_x = uv_at(fp.dx, e1, e2, vi) ;
    let duv_y = uv_at(fp.dy, e1, e2, vi);
    if has_leaf_map(m.flags, m.layer, m.scale) {
        let shift_uv = leaf_sample(normal_tex, samp, m.layer, uv, normal_lod_floor(m.layer),
                               wind_coefficients[member_slot(vis.x)].w, packed >> 24u);
        uv += shift_uv.xy;
        n = leaf_normal(n, geo_n, shift_uv.zw);
    }
    if SHADE_PROBE == 2u { textureStore(out_hdr,px,vec4<f32>(n*0.5+0.5,1.0)); return out; }
    field_sun = 1.0;
    field_grass = 0.0;
    field_crown = 0.0;
    far_tree_shadow = -1.0;
    out.ok = true;
    out.px = px; out.size = size; out.dir = dir; out.depth = depth;
    out.vis = vis; out.cl_material = cl.material; out.inst = inst; out.m = m; out.gust = gust;
    out.vi = vi; out.bary = vec3<f32>(b0, b1, b2); out.e1 = e1; out.e2 = e2;
    out.p = p; out.uv = uv; out.authored_normal = authored_normal; out.n = n; out.geo_n = geo_n;
    out.dist = dist; out.duv_x = duv_x; out.duv_y = duv_y;
    return out;
}

// The material: the surface at the point `g`.
fn full_material(g: FullPixel) -> FullSurface {
    if SHADE_CLASS != 2u && terrain_pixel { return terrain_material(g); }
    return object_material(g);
}

// Tyre tracks on terrain and roads (`base`, roughness).
fn driven_ground(p: vec3<f32>, ground: vec3<f32>, ground_rough: f32) -> vec4<f32> {
    var base = ground;
    var rough_m = ground_rough;
    let tracks=track_material(p);
    // Compacted mineral soil retains its texture and real illumination;
    // rubber appears only under actual asphalt slip. No final-color or
    // ambient darkening, and original normal-map relief is untouched.
    base*=vec3<f32>(1.0)-vec3<f32>(0.28,0.25,0.22)*tracks.x;
    base=mix(base,base*0.42,tracks.y*0.8);
    rough_m=mix(rough_m,max(rough_m-0.13,0.55),tracks.x);
    rough_m=mix(rough_m,0.72,tracks.y*0.65);
    return vec4<f32>(base, rough_m);
}

// Road rows describe two-metre intervals. Integrate the three nearest
// intervals with a quadratic B-spline, so the two materials have equal
// weight at the grip change and narrow patches stay continuous too.
fn road_layers(i: u32) -> vec3<f32> {
    let id = vec3<u32>(aux_word(i));
    // Earth, asphalt, mud. Gravel fills the remainder.
    return select(vec3<f32>(0.0), vec3<f32>(1.0), id == vec3<u32>(3u, 5u, 6u));
}

fn road_blend(along: f32) -> vec3<f32> {
    let last = max(aux_len(), 1u) - 1u;
    let row = max(along * 0.5, 0.0);
    let i = u32(row);
    let t = fract(row);
    let prev = 0.5 * (1.0 - t) * (1.0 - t);
    let next = 0.5 * t * t;
    return road_layers(min(max(i, 1u) - 1u, last)) * prev + road_layers(min(i, last)) * (1.0 - prev - next)
        + road_layers(min(i + 1u, last)) * next;
}

// Everything but terrain: textures, roads, procedural surfaces,
// game_surface, cars, wounds, weathering.
fn object_material(g: FullPixel) -> FullSurface {
    let px = g.px; let depth = g.depth; let dir = g.dir; let vis = g.vis; let cl_material = g.cl_material;
    let inst = g.inst; let m = g.m; let gust = g.gust; let vi = g.vi; let e1 = g.e1; let e2 = g.e2;
    let b0 = g.bary.x; let b1 = g.bary.y; let b2 = g.bary.z;
    let w = array<f32, 3>(b0, b1, b2);
    let p = g.p; let uv = g.uv; let authored_normal = g.authored_normal; let geo_n = g.geo_n;
    let dist = g.dist; let duv_x = g.duv_x; let duv_y = g.duv_y;
    var n = g.n;
    let surface_n = n;
    var base = m.tint;
    // Albedo alpha of an opaque textured material: SKIN|HAIR reads it as
    // the texel's skin and hair shares (skin_hair_shares).
    let mat_flags = m.flags;
    let mat_layer = m.layer;
    var tex_alpha = 1.0;
    var nn = n; // the normal after normal maps
    var orm = vec3<f32>(1.0); // material map: occlusion, roughness, metalness
    // How much of its sheen a SKIN surface shows: its normal map's alpha
    // (0 where hair stands over it, the scalp of a head of grown hair).
    var gloss = 1.0;
    if FEATURE_ROAD && (mat_flags & 4u) != 0u {
        // Road UVs are signed lane fraction across and metres along. All
        // aggregate stays at fixed world scales, even at eroded boundaries.
        let wuv = p.xz;
        let a = abs(uv.x);
        let bank = vnoise(wuv / 2.0) - 0.5;
        let mottle = vnoise(wuv / 1.1) - 0.5;
        let drift = vnoise(wuv / 7.0) - 0.5;
        let far_d = smoothstep(10.0, 45.0, dist);
        let smear = vnoise(vec2<f32>(uv.x * 70.0, uv.y * 0.6)) * 0.6 + vnoise(vec2<f32>(uv.x * 140.0, uv.y * 1.3)) * 0.4;
        let streak = (smear - 0.5) * (1.0 - far_d);
        let edge = smoothstep(0.62, 0.95, a + bank * 0.25);
        let shoulder = smoothstep(1.0, 1.2, a);
        let aggregate = tex_xz(mat_layer, wuv / 2.6, 2.6).rgb;
        let g2 = tex_xz(mat_layer, wuv / 11.0, 11.0).rgb;
        let fines = tex(mat_layer, wuv / 2.6, 9.0).rgb;
        let gr = mix(mix(aggregate, g2, 0.3), fines, far_d * 0.7);
        let lo = tex_xz(mat_layer + 1, wuv / 2.2, 2.2).rgb;
        // Wheel trails pull loose stones across the join. Keep the same
        // broken edge in colour, paint, wetness and normal-map relief.
        let chips = clamp((aggregate.g - fines.g) * 3.2, -0.5, 0.5);
        let layers = road_blend(uv.y + bank * 2.8 + mottle * 1.5 + streak * 1.7 + chips * 0.85);
        let firm = 1.0 - smoothstep(0.83, 1.03, a + bank * 0.12 + mottle * 0.08 + chips * 0.08);
        let earth = layers.x * firm;
        let muddy = layers.z * firm;
        let asphalt = layers.y * firm;
        let road_wet = mix(light.fog.w, max(light.fog.w, 0.55), muddy);
        let wheel = abs(uv.x + drift * 0.055);
        let wheel_dx = (wheel - 0.25) / (0.085 + streak * 0.038);
        let rut = exp(-wheel_dx * wheel_dx);
        let bank_dx = (a - 0.8) / 0.08;
        let ridge = exp(-min(wheel * wheel / 0.0049, bank_dx * bank_dx));
        let worn = rut * (0.8 + 0.4 * streak);
        var c = gr * vec3<f32>(0.66, 0.62, 0.56);
        c = mix(c, c * 0.72, rut * 0.75);
        c = mix(c, mix(gr * vec3<f32>(0.7, 0.66, 0.6), lo * 0.8, 0.5), edge);
        c = mix(c, lo * 0.7, shoulder);
        c = mix(c, mix(gr, lo, 0.3) * vec3<f32>(0.78, 0.74, 0.68), ridge * 0.6);
        c *= 1.0 + 0.2 * drift;
        // Vegetation is real ground cover. Painting green into the road's
        // centre produced flat green streaks with neither blades nor shadows.
        c *= 0.85 + 0.3 * smoothstep(0.3, 0.7, vnoise(wuv / 23.0 + 4.0));
        var mud = mix(fines * vec3<f32>(0.66, 0.6, 0.52), lo * vec3<f32>(0.5, 0.44, 0.36), 0.35) * (0.97 + 0.3 * streak);
        mud *= mix(1.0, 0.7, road_wet);
        c = mix(c, mud, worn * 0.85);
        c *= mix(1.0, 0.62, road_wet);
        var earth_col = mix(g2 * vec3<f32>(0.55, 0.40, 0.26), lo * vec3<f32>(0.65, 0.50, 0.35), 0.4);
        // Compacted tyres expose darker earth. At wet crossings the ruts
        // hold water even in clear weather.
        earth_col *= (1.0 + 0.36 * streak) * mix(1.0, 0.65, road_wet);
        earth_col *= (1.0 - 0.32 * worn) * (1.0 - muddy * (0.34 + 0.24 * worn));
        let soil = earth + muddy * 0.9;
        c = c * (1.0 - soil - asphalt) + earth_col * soil;
        if asphalt > 0.0 {
            let grit = tex_xz(mat_layer, wuv / 0.65, 0.65).g - fines.g;
            let wear = smoothstep(0.34, 0.76, 0.5 + mottle * 0.52 + streak + grit * 1.8);
            var sealed = vec3<f32>(0.055, 0.058, 0.060) * (1.0 + grit * 1.3 + chips * 0.16 + drift * 0.24);
            sealed *= (1.0 - 0.21 * worn) * (1.0 - light.fog.w * 0.3);
            // Loose, warm dust works inward over the edge of the seal.
            sealed = mix(sealed, gr * vec3<f32>(0.55, 0.49, 0.40), edge * (0.08 + 0.47 * wear));
            // Integrate chipped paint across a pixel for split views.
            let px = max(abs(duv_x.x) + abs(duv_y.x), 0.003);
            let dx = a - 0.77;
            let width = 0.016 - 0.006 * wear;
            let line = clamp((min(dx + px * 0.5, width) - max(dx - px * 0.5, -width)) / px, 0.0, 1.0);
            let paint = vec3<f32>(0.36, 0.35, 0.31) * (1.0 - light.fog.w * 0.35);
            sealed = mix(sealed, paint, line * (1.0 - 0.88 * wear) * smoothstep(0.52, 0.95, asphalt));
            c += sealed * asphalt;
        }
        base = c * m.tint;
        let pool = muddy * smoothstep(0.22, 0.78, worn + mottle * 0.62 + streak * 0.3);
        orm.y = (1.0 - asphalt * 0.20 - worn * 0.095) * (1.0 - 0.38 * road_wet * firm) * (1.0 - 0.58 * pool);
        // Gravel relief, fading with distance; mud and asphalt are smoother.
        var rn = mix(nrm_xz(mat_layer, wuv / 2.6, 2.6), nrm_xz(mat_layer, wuv / 11.0, 11.0), 0.3);
        rn = mix(rn, nrm_xz(mat_layer + 1, wuv / 2.2, 2.2), max(edge, shoulder));
        rn *= (1.0 - far_d * 0.6) * (1.0 - worn * 0.7) * (1.0 - asphalt * 0.6) * (1.0 - soil * 0.4) * (1.0 - pool * 0.7);
        nn = perturb_xz(n, rn);
        // Loose stones a few centimetres across, thrown out of the wheel
        // lines to the middle and the sides: rounded, with a dark seat where
        // they meet the ground. Gone before a pixel is too big to hold one.
        let stone_fw = max(abs(duv_x.y), abs(duv_y.y));
        let strewn = (0.24 + 0.46 * max(ridge, edge)) * (1.0 - 0.85 * worn) * (1.0 - asphalt) * (1.0 - 0.7 * muddy)
            * (1.0 - smoothstep(1.0, 1.25, a)) * (1.0 - smoothstep(0.03, 0.08, stone_fw));
        if strewn > 0.02 {
            let q = wuv / 0.13;
            let cell = floor(q);
            var top = 0.0;
            var seat = 0.0;
            var tone = 0.0;
            var lean = vec2<f32>(0.0);
            for (var y = -1; y <= 1; y++) {
                for (var x = -1; x <= 1; x++) {
                    let k = cell + vec2<f32>(f32(x), f32(y));
                    if field_hash(k + 913.0) > strewn { continue; }
                    let r = 0.14 + 0.30 * field_hash(k + 101.0) * field_hash(k + 29.0);
                    let off = q - k - vec2<f32>(field_hash(k + 17.0), field_hash(k + 53.0));
                    // Longer one way than the other, each turned its own way.
                    let turn = 6.283 * field_hash(k + 71.0);
                    let axis = vec2<f32>(cos(turn), sin(turn));
                    let d = length(vec2<f32>(dot(off, axis), 1.35 * dot(off, vec2<f32>(-axis.y, axis.x)))) / r;
                    seat = max(seat, 1.0 - smoothstep(0.85, 1.5, d));
                    let cover = 1.0 - smoothstep(0.82, 1.0, d);
                    if cover > top { top = cover; tone = field_hash(k + 211.0); lean = off / r * d; }
                }
            }
            base *= 1.0 - 0.45 * seat * (1.0 - top);
            // Stone of the road's own grey, dusted with the soil it lies in.
            let stone = mix(vec3<f32>(dot(gr, vec3<f32>(0.3, 0.59, 0.11))), gr, 0.5) * (0.34 + 0.46 * tone) * (1.0 - 0.38 * road_wet) * m.tint;
            base = mix(base, mix(stone, base, 0.3), top);
            nn = safe_normalize(mix(nn, normalize(n + vec3<f32>(lean.x, 0.0, lean.y) * 0.9), top));
        }
        let join_noise = mottle * 0.08 * (1.0 - smoothstep(1.0, 1.2, a));
        let join = smoothstep(0.82, 1.22, a + join_noise);
        if join > 0.0 {
            let mapping = terrain_mapping(p);
            // m.tint boosts the driving lane, but must not boost only one
            // side of an otherwise identical terrain/shoulder junction.
            base = mix(base, shoulder_soil(mat_layer + 1, p, mapping) * mix(1.0, 0.7, light.fog.w), join);
            nn = safe_normalize(mix(nn, perturb_xz(n, terrain_layer_normal(mat_layer + 1, wuv, 3.0, mapping)), join));
        }
    } else if FEATURE_GRASS && (mat_flags & 64u) != 0u {
        // grass_cards.gdshader: the photograph supplies blade colour, the
        // authored upward normal stays the same on both card sides.
        let height = clamp((p.y - inst.r1.w) / max(inst.scale * 0.5, 1e-4), 0.0, 1.0);
        let k = albedo_grad(mat_layer, duv_x, duv_y);
        base = textureSampleGrad(albedo, plant_samp, uv, mat_layer, duv_x * k, duv_y * k).rgb * m.tint;
        base *= mix(0.8, 1.0, height) * 1.25 * (1.0 - light.fog.w * 0.25);
        nn = vec3<f32>(0.0, 1.0, 0.0);
    } else if FEATURE_TRIPLANAR && (mat_flags & 16u) != 0u && mat_layer >= 0 {
        var tw = pow(abs(n), vec3<f32>(4.0));
        tw /= tw.x + tw.y + tw.z;
        base = triplanar(mat_layer, p, tw, m.scale, mat2x2<f32>(1.0, 0.0, 0.0, 1.0), 0.0) * m.tint;
        nn = triplanar_n(mat_layer, p, n, tw, m.scale, mat2x2<f32>(1.0, 0.0, 0.0, 1.0), 0.0);
        orm = triplanar_orm(mat_layer, p, tw, m.scale);
    } else if mat_layer >= 0 && (mat_flags & 16384u) != 0u {
        // LIVE_SCREEN writes mip 2 (512 square) and below. Never sample the
        // uninitialized higher-resolution levels or the unrelated normal map.
        let footprint = max(length(duv_x), length(duv_y)) * f32(textureDimensions(albedo).x);
        base = textureSampleLevel(albedo, samp, uv, mat_layer, max(2.0, log2(max(footprint, 1.0)))).rgb * m.tint;
    } else if mat_layer >= 0 && (mat_flags & 2048u) == 0u {
        // PIXEL_ART samples the top mip: hard source pixels, no blur.
        let sharp = select(1.0, 0.0, (mat_flags & 8192u) != 0u);
        let texel = tex_w(mat_layer, uv, duv_x * sharp, duv_y * sharp);
        base = texel.rgb * m.tint;
        tex_alpha = texel.a;
        orm = orm_w(mat_layer, uv, duv_x * sharp, duv_y * sharp);
        if !has_leaf_map(mat_flags, mat_layer, m.scale) {
            var frame = uv_frame(e1, e2, vi);
            if dot(geo_n, n) < 0.0 {
                // The far side of a two-sided card: its relief is the mirror image.
                frame[0] = -frame[0];
                frame[1] = -frame[1];
            }
            let relief = nrm_a(mat_layer, uv, duv_x, duv_y);
            var slope = relief.xy;
            if FEATURE_SKIN_HAIR && (mat_flags & 0x40000000u) != 0u {
                gloss = relief.z;
                // A face's own map also says how much of the sky it sees.
                if gloss < 0.998 { orm.x *= relief.w; }
                // Open skin of a face with its own map; its lips have creases instead.
                let bare = smoothstep(0.35, 0.5, gloss) * (1.0 - smoothstep(0.970, 0.985, gloss));
                let neck = all(uv < NECK_UV);
                let mm = select(vec2<f32>(SKIN_MM), NECK_MM, neck);
                let close = bare * (1.0 - smoothstep(0.16, 0.42, max(length(duv_x * mm), length(duv_y * mm))));
                if close > 0.0 {
                    let fine = skin_detail(uv * mm, mix(0.25, 0.9, smoothstep(0.69, 0.84, gloss)));
                    slope += fine.xy * close;
                    // Its texels are a millimetre and more: too coarse for the
                    // skin's fields, which the face's map holds.
                    if neck { slope += 1.8 * skin_detail(uv * mm / 2.3 + 31.0, 0.5).xy * close; }
                    base *= 1.0 - fine.z * close * vec3<f32>(0.8, 1.05, 1.1);
                    gloss = mix(gloss, max(gloss - 0.35 * fine.z, 0.5), close);
                }
            }
            nn = perturb(n, slope, frame[0], frame[1]);
            if FEATURE_SKIN_HAIR && (mat_flags & 0xc0000000u) == 0xc0000000u && all(abs(uv - eye_centre(uv)) < vec2<f32>(EYE_HALF)) {
                let eye = eye_surface(mat_layer, uv, duv_x, duv_y, eye_axes(e1, e2, vi), n, p, base, g.size);
                base = eye.base;
                nn = eye.n;
                orm = vec3<f32>(orm.x * eye.open, eye.rough / max(m.roughness, 1e-3), orm.z);
                gloss = eye.mirror;
            }
        }
    }
    n = nn;
    // Car parts get a procedural surface (car_material.wgsl): flags bits
    // 16.. hold 1 + their index in car_materials. Others keep the material.
    let car = (mat_flags >> 16u) & 0x3fffu;
    var rough_m = m.roughness * orm.y;
    // Procedural bark (scene.rs BARK_LAYER): scale is the plate size in metres.
    // Not a game surface: their layer -2 - kind is -3 for kind 1.
    var bark_ao = 1.0;
    if FEATURE_BARK && mat_layer == -3 && (mat_flags & (4608u | 32768u)) == 0u {
        let rest = pos_of(vi[0]) * b0 + pos_of(vi[1]) * b1 + pos_of(vi[2]) * b2;
        let b = posed_bark(rest, authored_normal, inst, gust, n, m.scale, m.tint, m.metal);
        base = b.albedo;
        rough_m = b.rough;
        n = b.normal;
        bark_ao = b.ao;
    }
    if FEATURE_TRACKS && (mat_flags & 4u) != 0u {
        let driven = driven_ground(p, base, rough_m);
        base = driven.xyz; rough_m = driven.w;
    }
    if FEATURE_PROCEDURAL && (mat_flags & 2048u) != 0u {
        var rs: ProcRock;
        if mat_layer >= 0 {
            rs = textured_rock(inst, vis.x, p, n, m.tint, m.scale, m.roughness, mat_layer, fp.dx, fp.dy);
        } else {
            rs = proc_rock(inst, p, n, m.tint, m.scale, max(length(fp.dx), length(fp.dy)));
        }
        base = rs.base;
        rough_m = rs.rough;
        let face = n;
        n = rs.normal;
        if view_hf_dents() != 0u && max(length(fp.dx), length(fp.dy)) < 0.10 {
            let dent = rock_dents(p, face, n);
            base *= dent.w;
            n = dent.xyz;
        }
    }
    if FEATURE_FOLIAGE && broad_leaf(m) > 0.0 { base *= leaf_veins(uv, duv_x, duv_y); }
    // Bark's metal word is its kind (scene.rs BARK_LAYER), a leaf's its
    // breadth (THIN_FOLIAGE).
    var metal = select(m.metal * orm.z, 0.0, (mat_layer == -3 && (mat_flags & (4608u | 32768u)) == 0u) || (mat_flags & 512u) != 0u);
    var coat = select(0.0, 1.0, (mat_flags & 32u) != 0u);
    var coat_rough = 0.04;
    var coat_n = n;
    var glint = vec3<f32>(0.0);
    var car_debug = vec3<f32>(0.0);
    var surface_emit = vec3<f32>(0.0);
    if (mat_flags & 32768u) != 0u {
        let si = surface_in_at(g, n, rough_m, metal);
        let so = game_surface(si);
        base = so.albedo;
        n = so.normal;
        coat_n = n;
        rough_m = so.rough;
        metal = so.metal;
        surface_emit = so.emission;
    }
    if FEATURE_CARS && car != 0u {
        let cs = car_surface(car_material(car - 1u), inst, p, n, dir, uv, base, m.roughness, m.metal);
        base = cs.base;
        n = cs.n;
        rough_m = cs.rough;
        metal = cs.metal;
        coat = cs.coat;
        coat_rough = cs.coat_rough;
        coat_n = cs.coat_n;
        glint = cs.glint;
        car_debug = cs.debug;
    }
    return finish_material(g, FullSurface(base, tex_alpha, n, rough_m, metal, orm.x, bark_ao, gloss, surface_emit, coat, coat_rough, coat_n, glint, car_debug, 1.0), car != 0u);
}

// The terrain: the road-side layers, or the procedural terrain
// (TERRAIN + SURFACE, terrain_surface.wgsl), then tracks and weathering.
fn terrain_material(g: FullPixel) -> FullSurface {
    let px = g.px; let depth = g.depth; let dir = g.dir; let p = g.p; let uv = g.uv;
    let mat_flags = g.m.flags;
    let mat_layer = g.m.layer;
    var n = g.n;
    var nn = n;
    var base = g.m.tint;
    var rough_m = g.m.roughness;
    var metal = g.m.metal;
    var gloss = 1.0;
    var meadow_ground_sky = 1.0;
    var surface_emit = vec3<f32>(0.0);
    if FEATURE_TERRAIN && (mat_flags & 32768u) == 0u {
        // Terrain (src/shaders/terrain.gdshader): moss, needles, a grassy
        // verge, bare ground beside the road and rock where it is steep.
        // uv.x is metres from the road edge. Layers mat_layer .. mat_layer+4.
        let wuv = p.xz;
        let mapping = terrain_mapping(p);
        // uv.y=1+macro-up separates broad geology from micro-relief normals.
        // On lowland soil the optional 2..3 extension marks wet sediment.
        // The zero legacy encoding falls back to the old authored normal.
        let up = select(n.y, clamp(uv.y - 1.0, 0.0, 1.0), uv.y >= 1.0);
        let footprint = max(length(fp.dx), length(fp.dy));
        let fine_soil = 1. - smoothstep(0.026, 0.18, footprint);
        let bank = clamp(uv.y - 2., 0., 1.);
        let erosion = rock_noise_gradient(wuv * 0.67, 3729u);
        let m_rock = 1. - smoothstep(0.51, 0.76, up + erosion.x * 0.067);
        var c = vec3<f32>(0.0);
        // A fully exposed rock face has no soil contribution. Reusing the
        // terrain material must not also sample four invisible soil layers.
        if m_rock < 1.0 {
            let moss = terrain_layer(mat_layer, wuv, 3.2, mapping) * vec3<f32>(0.78, 0.86, 0.7);
            let needles = terrain_layer(mat_layer + 1, wuv, 2.8, mapping) * vec3<f32>(0.72, 0.66, 0.6);
            let verge = terrain_layer(mat_layer + 2, wuv, 2.6, mapping) * vec3<f32>(0.68, 0.94, 0.70);
            let ground = terrain_layer(mat_layer + 3, wuv, 3.0, mapping) * vec3<f32>(0.85, 0.8, 0.75);
            let road_d = clamp(uv.x / 14.0, 0.0, 1.0);
            let cover_patch = fbm(wuv / 11.0 + 7.0);
            let m_needles = smoothstep(0.48, 0.62, cover_patch);
            // Grass on the verge, thinning into the wood, patchy in clearings.
            let m_verge = clamp((1.0 - smoothstep(6.0, 24.0, uv.x)) * 0.85 + smoothstep(0.55, 0.8, fbm(wuv / 23.0 + 3.0)) * 0.5, 0.0, 1.0);
            var m_bare = 1.0 - smoothstep(0.03, 0.12, road_d + (fbm(wuv / 2.5) - 0.5) * 0.12);
            // Patches of exposed sandy soil on the drier shoulders dissolve
            // into scattered needles and moss in sheltered hollows.
            let fall = (1. - smoothstep(0.65, 0.96, up)) * 0.78;
            let scuff = smoothstep(0.38, 0.93, erosion.x + (cover_patch - 0.5) * 0.93);
            m_bare = max(m_bare, max(fall, scuff * (0.25 + 0.34 * m_verge)));
            c = mix(moss, needles, m_needles);
            c = mix(c, verge, m_verge);
            c = mix(c, ground, m_bare);
            var nt = mix(terrain_layer_normal(mat_layer, wuv, 3.2, mapping), terrain_layer_normal(mat_layer + 1, wuv, 2.8, mapping), m_needles);
            nt = mix(nt, terrain_layer_normal(mat_layer + 2, wuv, 2.6, mapping), m_verge);
            nt = mix(nt, terrain_layer_normal(mat_layer + 3, wuv, 3.0, mapping), m_bare);
            nn = perturb_xz(n, nt);
            c *= 0.78 + 0.34 * fbm(wuv / 31.0);
            let contact_strength=bitcast<f32>(meadow_substrate.control.w);
            if FEATURE_MEADOW && contact_strength>0.0 && meadow_substrate.contact.x>0.0 {
                let params=meadow_substrate.contact;
                // Use the same unanimated retained/jittered root identities as
                // source and far grass. No camera, distance, LOD or sun term.
                // Stay inside the field and away from road/support boundaries;
                // this conservative setback deliberately omits edge AO.
                let setback=0.9+params.z+params.w+1.415*params.y;
                let inside=all(wuv>=meadow_substrate.field_bounds.xy+vec2<f32>(setback))
                    && all(wuv<=meadow_substrate.field_bounds.zw-vec2<f32>(setback));
                let habitat=meadow_habitat_coverage(wuv,uv.x,up,meadow_substrate.control.y)
                    *smoothstep(setback,setback+0.5,uv.x)*(1.0-m_rock);
                if inside && habitat>0.0 {
                    // Substrate count scales its average palette coverage;
                    // contact instead selects those actual retained root IDs.
                    let source_cover=clamp(bitcast<f32>(meadow_substrate.control.z)/params.x,0.0,1.0);
                    let cover=meadow_contact_cover(wuv,meadow_substrate.control.y,params.x,params.y,source_cover);
                    meadow_ground_sky=1.0-clamp(contact_strength,0.0,0.7)*habitat*cover;
                }
            }
            if FEATURE_MEADOW && meadow_substrate.control.x != 0u {
                // Use the same habitat beyond the old roadside verge too.
                // Source top-coverage leaves actual soil/needles in the gaps;
                // it approximates rest coverage, not animated blade normals.
                let habitat = meadow_habitat_coverage(wuv, uv.x, up, meadow_substrate.control.y);
                let coverage = habitat * clamp(bitcast<f32>(meadow_substrate.control.z), 0.0, 1.0)
                    * smoothstep(1.5, 2.5, uv.x);
                let cell = vec2<i32>(floor(wuv / 0.45));
                let pigment = meadow_material_tint(wuv, cell, meadow_substrate.control.y);
                // Restrained existing soil texture detail, without importing
                // its unrelated green palette into the shared source albedo.
                let detail = clamp(0.94 + 0.3 * dot(verge, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.94, 1.06);
                c = mix(c, meadow_substrate.leaf_base.rgb * pigment * detail, coverage);
            }
            // Past the meadow's blades the grass reads as a canopy: where the
            // field grows, or on the grassy verge without a field.
            var grassy = m_verge * (1.0 - m_bare);
            if FEATURE_MEADOW && meadow_substrate.control.x != 0u {
                grassy = meadow_habitat_coverage(wuv, uv.x, up, meadow_substrate.control.y) * smoothstep(1.5, 2.5, uv.x);
            }
            let canopy = meadow_canopy(c, nn, n, dir, wuv, max(length(fp.dx), length(fp.dy)), light.anim.x,
                meadow_substrate.control.y, grassy * (1.0 - m_rock));
            c = canopy.albedo;
            nn = canopy.normal;
            let heath = clamp(cover_patch + erosion.x * 0.22, 0., 1.);
            c *= mix(vec3f(0.60, 0.75, 0.63), vec3f(1.23, 1.07, 0.85), heath);
            // Fine, irregular grit in the scree. Analytic derivatives give
            // the aggregate relief without a second texture or any parallax.
            if fine_soil > 0. {
                let grain = rock_noise_gradient(wuv * 8.3 + erosion.yz * 0.22, 994u);
                let grit = fine_soil * (0.25 + 0.42 * m_bare + 0.33 * bank);
                c *= 1. + grit * (grain.x * 0.28 + 0.23 * smoothstep(0.52, 0.88, grain.x));
                nn = perturb_xz(nn, -grain.yz * (grit * 0.085));
            }
            if bank > 0. {
                let wet = smoothstep(0., 0.68, bank * (1. + erosion.x * 0.37));
                let gravel = mix(ground * vec3f(0.78, 0.68, 0.55), ground * vec3f(0.38, 0.38, 0.36), wet);
                c = mix(c, gravel, smoothstep(0., 0.39, bank + bank * erosion.x * 0.65));
                rough_m = mix(rough_m, 0.46, wet);
            }
        }
        if m_rock > 0.0 {
            var tw = pow(abs(n), vec3<f32>(4.0));
            tw /= tw.x + tw.y + tw.z;
            let rp = p.xz + p.yy * 0.7;
            let rl = mat_layer + 4;
            let sampled = rock_surface(rl, p, n, tw);
            var rock = sampled.color * vec3<f32>(0.62, 0.63, 0.62);
            // Tilted beds cross the entire rock face, even when individual
            // facets turn a corner. Darken weathered seams at their own scale.
            let fold = rock_noise_gradient(rp * 0.23, 188u).x;
            let height = p.y + dot(p.xz, vec2f(0.091, -0.126)) + fold * 0.36;
            let layers = rock_noise_gradient(vec2f(dot(p.xz, vec2f(0.14, 0.19)), height * 0.83), 611u).x;
            let seam = (1. - smoothstep(0.03, 0.18, abs(layers))) * (1. - smoothstep(0.07, 0.34, footprint));
            let stain = smoothstep(-0.74, 0.78, layers + fold * 0.46);
            rock *= mix(vec3f(0.57, 0.66, 0.74), vec3f(1.15, 1.02, 0.85), stain)
                * (0.98 + 0.13 * erosion.x - seam * 0.33);
            c = mix(c, rock, m_rock);
            nn = safe_normalize(mix(nn, sampled.normal, m_rock));
        }
        let join = 1.0 - smoothstep(1.0, 2.2, uv.x + (vnoise(wuv / 1.1) - 0.5) * 0.18);
        if join > 0.0 {
            c = mix(c, shoulder_soil(mat_layer + 3, p, mapping), join);
            nn = safe_normalize(mix(nn, perturb_xz(n, terrain_layer_normal(mat_layer + 3, wuv, 3.0, mapping)), join));
        }
        base = c * mix(1.0, 0.7, light.fog.w) * g.m.tint;
    }
    n = nn;
    if FEATURE_TRACKS {
        let driven = driven_ground(p, base, rough_m);
        base = driven.xyz; rough_m = driven.w;
    }
    if (mat_flags & 32768u) != 0u {
        let si = surface_in_at(g, n, rough_m, metal);
        field_corner_y = vec3<f32>(pos_of(g.vi[0]).y, pos_of(g.vi[1]).y, pos_of(g.vi[2]).y);
        var so: SurfaceOut;
        var coarse: CoarseSurface;
        if TERRAIN_COARSE && max(length(fp.dx), length(fp.dy)) > COARSE_FOOTPRINT_M { coarse = coarse_surface(px, depth); }
        if coarse.ok {
            so = coarse.so;
            field_sun = coarse.sun;
            field_grass = coarse.grass;
            field_crown = coarse.crown;
            if far_forest_full_res(p, g.m.scale) { so = forest_over(si, so, coarse.forest); }
        } else { so = field_surface(si, mat_layer); }
        if field_grass > 0.0 {
            // A tuft has many blade orientations. Suppress the continuous
            // sky reflection and retain fine, world-locked grain across
            // coarse quad boundaries while individual tufts resolve.
            // Recipe ribbons transmit light at grazing angles. Keep
            // coherent reflection low on both the sky and sun paths.
            let side = 1.0 - clamp(abs(dot(si.dir, si.n)), 0.0, 1.0);
            let recipe = material(u32(-si.scale - 0.5) + 7u).tint.z < 0.0;
            gloss = 1.0 - select(0.82 - 0.32 * side * side, 0.86 + 0.09 * side * side, recipe) * field_grass;
            let fw = max(0.35 * max(length(fp.dx), length(fp.dy)), sqrt(length(fp.dx) * length(fp.dy)));
            if fw < 1.25 {
                let relief = meadow_relief(si, field_grass, fw);
                so.albedo *= relief.x;
                field_sun *= relief.y;
            }
        }
        gloss = max(0.0, gloss - 0.96 * field_crown);
        if FAR_TREE_SHADOWS && FAR_TREE_CAST && far_tree_shadow < 0.0 && near_sharp_cover(p) < 1.0 { far_tree_shadow = far_tree_cast(si); }
        base = so.albedo;
        n = so.normal;
        rough_m = so.rough;
        metal = so.metal;
        surface_emit = so.emission;
    }
    let coat = select(0.0, 1.0, (mat_flags & 32u) != 0u);
    return finish_material(g, FullSurface(base, 1.0, n, rough_m, metal, 1.0, 1.0, gloss, surface_emit, coat, 0.04, n, vec3<f32>(0.0), vec3<f32>(0.0), meadow_ground_sky), false);
}

// What the game's `game_surface` reads at the point `g`.
fn surface_in_at(g: FullPixel, n: vec3<f32>, rough: f32, metal: f32) -> SurfaceIn {
    let vi = g.vi;
    let w = g.bary;
    let local = pos_of(vi[0]) * w.x + pos_of(vi[1]) * w.y + pos_of(vi[2]) * w.z;
    let corner = array<vec2<f32>, 3>(vec2<f32>(vertex_f32(vi[0] + 6u), vertex_f32(vi[0] + 7u)),
        vec2<f32>(vertex_f32(vi[1] + 6u), vertex_f32(vi[1] + 7u)), vec2<f32>(vertex_f32(vi[2] + 6u), vertex_f32(vi[2] + 7u)));
    return SurfaceIn(u32(max(-2 - source_layer(g.m.layer), 0)), g.vis.x, g.p, local, n, g.dir, w,
        corner[0], corner[1], corner[2], fp.dx, fp.dy, g.m.tint, rough, metal, g.m.scale, light.anim.x);
}

// `full_material` for a pixel of the game's own surface: the game's surface, then the
// same wounds and weather.
fn game_material(g: FullPixel) -> FullSurface {
    let so = game_surface(surface_in_at(g, g.n, g.m.roughness, g.m.metal));
    let coat = select(0.0, 1.0, (g.m.flags & 32u) != 0u);
    return finish_material(g, FullSurface(so.albedo, 1.0, so.normal, so.rough, so.metal, 1.0, 1.0, 1.0, so.emission,
        coat, 0.04, so.normal, vec3<f32>(0.0), vec3<f32>(0.0), 1.0), ((g.m.flags >> 16u) & 0x3fffu) != 0u);
}

// The last of every material: wounds, then moss, wet and snow.
fn finish_material(g: FullPixel, made: FullSurface, car: bool) -> FullSurface {
    let inst = g.inst; let vi = g.vi; let p = g.p; let surface_n = g.n; let mat_flags = g.m.flags;
    let b0 = g.bary.x; let b1 = g.bary.y; let b2 = g.bary.z;
    var base = made.base; var n = made.n; var rough_m = made.rough; var metal = made.metal; var coat = made.coat;
    // Wounds (instance bits 27..31): wet blood stains in the body's own
    // space, spreading from a few blotches to most of it.
    let wounds = f32(inst.flags >> 27u) / 31.0;
    if wounds > 0.0 {
        let o = (pos_of(vi[0]) * b0 + pos_of(vi[1]) * b1 + pos_of(vi[2]) * b2) * inst.scale;
        let blot = 0.5 * vnoise(o.xy * 3.1 + o.z * 1.7) + 0.5 * vnoise(o.zy * 3.3 - o.x * 1.9 + 7.0);
        let fleck = vnoise(o.xz * 17.0 + o.y * 11.0);
        let cut = 1.0 - wounds * 0.55;
        let stain = max(smoothstep(cut, cut + 0.05, blot), smoothstep(0.98 - wounds * 0.25, 1.0 - wounds * 0.25, fleck));
        // Dried dark at the heart of a stain, fresher red at its edge.
        let blood = mix(vec3<f32>(0.075, 0.003, 0.003), vec3<f32>(0.03, 0.001, 0.001), smoothstep(cut + 0.05, cut + 0.2, blot));
        base = mix(base, blood, stain * 0.95);
        rough_m = mix(rough_m, 0.3, stain);
        metal = mix(metal, 0.0, stain);
    }
    // Weathering layers (material_maps.rs): moss always, wet and snow by
    // Lighting::wetness and Lighting::snow. Roads and verges keep their own wet look;
    // cars, skin, hair, lava and emissive surfaces take none.
    if (mat_flags & (4u | 1024u | 4096u | 0xc0000000u)) == 0u && !car {
        let wx = material_weather(g.cl_material);
        // The road-side terrain (TERRAIN without SURFACE) has its own wet look.
        let wet = select(light.fog.w * wx.x, 0.0, (mat_flags & 32770u) == 2u);
        let snow = light.sh[0].w * wx.y;
        if wx.z > 0.0 || wet > 0.0 || snow > 0.0 {
            let up = surface_n.y;
            let grain = vnoise(p.xz * 2.3 + vec2<f32>(p.y * 1.7, 0.0)) * 0.65 + vnoise(p.xz * 9.1 - vec2<f32>(0.0, p.y * 5.3)) * 0.35;
            // Moss: upward and sheltered faces, broken up by the grain.
            let moss = wx.z * smoothstep(0.1, 0.6, up + (grain - 0.5) * 0.9) * smoothstep(0.0, 0.35, made.occlusion);
            if moss > 0.0 {
                let moss_col = mix(vec3<f32>(0.035, 0.06, 0.012), vec3<f32>(0.10, 0.13, 0.03), grain);
                base = mix(base, moss_col, moss);
                rough_m = mix(rough_m, 0.9, moss);
                metal *= 1.0 - moss;
                n = safe_normalize(mix(n, surface_n, moss * 0.4));
            }
            // Wet: porous surfaces soak up water and darken; every surface
            // gets a glossy film, and flat ground pools to a mirror.
            if wet > 0.0 {
                base *= mix(1.0, mix(0.82, 0.45, wx.w), wet);
                let pool = smoothstep(0.4, 1.0, wet) * smoothstep(0.85, 0.98, up) * smoothstep(0.58, 0.72, 1.0 - grain);
                rough_m = mix(rough_m, mix(0.28, 0.05, pool), wet * mix(0.55, 1.0, max(up, 0.0)));
                n = safe_normalize(mix(n, surface_n, pool));
            }
            // Snow settles on upward faces first, more of them as it grows.
            if snow > 0.0 {
                let reach = 0.95 - 0.75 * snow;
                var cover = smoothstep(reach, reach + 0.18, up + (grain - 0.5) * 0.3) * smoothstep(0.0, 0.3, snow);
                var snow_color = vec3<f32>(0.82, 0.85, 0.9);
                if FEATURE_TERRAIN && (mat_flags & 32770u) == 2u {
                    // Disturbed shoulders and wet gravel collect less snow.
                    // Use the terrain's signed distance to the road in metres,
                    // breaking up the line at drift and clod scales.
                    let drift = vnoise(p.xz * 0.62);
                    let edge = g.uv.x + (drift - 0.5) * 1.65 + (grain - 0.5) * 0.86;
                    let bank = clamp(g.uv.y - 2.0, 0.0, 1.0);
                    cover *= smoothstep(0.82, 1.83, edge) * (1.0 - 0.92 * bank);
                    snow_color *= 0.83 + 0.15 * drift + 0.12 * grain;
                }
                base = mix(base, snow_color, cover);
                rough_m = mix(rough_m, 0.62, cover);
                metal *= 1.0 - cover;
                coat *= 1.0 - cover;
                n = safe_normalize(mix(n, surface_n, cover * 0.85));
            }
        }
    }
    var out = made;
    out.base = base; out.n = n; out.rough = rough_m; out.metal = metal; out.coat = coat;
    return out;
}

// What the shadows, the contact terms and the light share about a point.
struct LightPoint {
    // Skin and hair shares (SKIN 1<<30, HAIR 1<<31).
    skin: f32,
    hair: f32,
    open_skin: f32,
    skin_rough: f32,
    gloss: f32,
    rough: f32,
    metal: f32,
    grass: bool,
    procedural_leaf: bool,
    needles: bool,
    // A leaf the sun's near voxels hold as well.
    voxel_leaf: bool,
    // Where the sun's visibility is asked, and the terrain's LOD error there.
    shadow_p: vec3<f32>,
    terrain_error: f32,
    brush_sun: f32,
};
fn light_point(g: FullPixel, s: FullSurface) -> LightPoint {
    let vis = g.vis; let inst = g.inst; let m = g.m; let p = g.p;
    let tex_alpha = s.tex_alpha; var rough_m = s.rough; var metal = s.metal; var gloss = s.gloss;
    var skin = 0.0;
    var hair = 0.0;
    // A SKIN surface's gloss says two things (assets warp_skin): from 0 to a
    // half how far the skin lies open, above that how oily it is. 1 is skin
    // without such a map.
    var open_skin = 1.0;
    var skin_rough = SKIN_ROUGHNESS;
    // An eye has the alpha of a plain material; its gloss is what it mirrors.
    let eye = (m.flags & 0xc0000000u) == 0xc0000000u && tex_alpha > 0.75;
    // (Here, since the light may be a pass of its own.)
    if eye { horizon_blur = 0.45; }
    if FEATURE_SKIN_HAIR && (m.flags & 0x40000000u) != 0u && gloss < 0.998 && !eye {
        open_skin = min(gloss * 2.0, 1.0);
        let oil = max(gloss * 2.0 - 1.0, 0.0);
        skin_rough = mix(SKIN_ROUGHNESS + 0.12, SKIN_ROUGHNESS - 0.18, oil);
        gloss = open_skin * mix(0.35, 1.45, oil);
    }
    if FEATURE_SKIN_HAIR && (m.flags & 0xc0000000u) != 0u {
        let shares = skin_hair_shares(m.flags, tex_alpha);
        skin = shares.x;
        hair = shares.y;
        // Skin is a moist dielectric (IOR 1.4); hair a rough cuticle.
        rough_m = mix(rough_m, skin_rough, skin);
        rough_m = mix(rough_m, HAIR_ROUGHNESS, hair);
        metal *= 1.0 - skin - hair;
    }
    let l = light.sun_dir.xyz;
    let grass = (m.flags & 64u) != 0u;
    let procedural_leaf = FEATURE_FOLIAGE && (m.flags & 512u) != 0u;
    let needles = procedural_leaf || (FEATURE_FOLIAGE && (m.flags & 9u) == 9u && (inst.flags & 1u) != 0u && !grass);
    let terrain_error=select(0.0,world_visibility.params.z,(m.flags&6u)!=0u);
    // Virtual stems are still voxel casters when the camera draws the
    // mesh. Reject the stem's own splat along the sun ray. Limit the
    // correction to the finest cell so nearby branch shadows stay put
    // as the clipmap moves. Baked trees cast their actual triangles.
    let voxel_bark = FEATURE_FOLIAGE && (vis.x & VIRTUAL_MEMBER) != 0u && m.layer == -3 && (m.flags & (4608u | 32768u)) == 0u;
    let shadow_p = select(p, p + l * (SUN_VOXEL_BIAS * NEAR_SUN_VOXEL_M), voxel_bark);
    let voxel_leaf = procedural_leaf && (vis.x & VIRTUAL_MEMBER) != 0u;
    // A projected spray already includes the overlap of its source needles.
    // Keep the sub-cell brush extinction for individual needle geometry.
    // A broad leaf is drawn whole: no needles inside it shade each other.
    let brush_sun = select(mix(NEEDLE_BRUSH_OWN, 1.0, broad_leaf(m)), 1.0, (m.flags & 1u) != 0u);
    return LightPoint(skin, hair, open_skin, skin_rough, gloss, rough_m, metal, grass, procedural_leaf, needles, voxel_leaf, shadow_p, terrain_error, brush_sun);
}

// Sun visibility at the point: x with every map and the cloud shadows, y
// past the fine sun maps round it (skin_hair_direct).
fn sun_shadows(g: FullPixel, s: FullSurface, q: LightPoint) -> vec2<f32> {
    let px = g.px; let depth = g.depth; let m = g.m; let p = g.p; let geo_n = g.geo_n;
    let surface_n = g.n;
    let coat = s.coat; let rough_m = q.rough; let skin = q.skin; let hair = q.hair;
    let shadow_p = q.shadow_p; let terrain_error = q.terrain_error; let voxel_leaf = q.voxel_leaf; let needles = q.needles;
    let l = light.sun_dir.xyz;
    let sun = max(dot(s.n, l), 0.0);
    // A woodland-only map still needs terrain blockers throughout its footprint.
    if TERRAIN_COARSE && SHADE_CLASS != 2u && terrain_pixel && shared_sun_fade(p) > 0.0
        && (far_sun.params.z <= 0.5 || far_sun.params.w < 0.0 || sun_coverage_fade(far_sun.view_proj, p, far_sun.params.y) > 0.0) {
        coarse_sun_transmittance = coarse_sun_at(px, depth);
    }
    var shadow = 1.0;
    var far_shadow = 1.0;
    if FEATURE_SKIN_HAIR && skin > 0.0 && sun_visibility_required() {
        if light.near_levels.y < 0.5 {
            far_shadow = shadow_filter(shadow_tex, light.shadow_view_proj, light.sky.w, p + light.sun_dir.xyz * 3.0, surface_n, geo_n);
        }
        if FEATURE_WORLD_TERRAIN { far_shadow = min(far_shadow, world_terrain_sun_visibility(p, surface_n, terrain_error)); }
        far_shadow = mix(1.0, far_shadow, light.sun_color.w);
    }
    if sun > 0.0 || needles || (gi.vol_dims.w != 0u && (gi.vol_dims.w & 4u) == 0u) || coat > 0.0 || rough_m < 0.55 || skin + hair > 0.0 {
        sun_leaf_receiver = needles && light.near_shadow.w <= 0.5;
        var s_map = shadow_at_caster(shadow_p, surface_n * sign(dot(surface_n, l) + 1e-4), geo_n, terrain_error, voxel_leaf);
        // Forest ground past the sharp sun maps: each drawn tree's own
        // shadow (far_tree_cast) instead of the coarse maps' stand blobs.
        if FAR_TREE_SHADOWS && far_tree_shadow >= 0.0 {
            let sharp = near_sharp_cover(p);
            if sharp < 1.0 {
                var trees = 1.0 - far_tree_shadow;
                if FEATURE_WORLD_TERRAIN { trees = min(trees, world_terrain_sun_visibility(p, surface_n, terrain_error)); }
                s_map = mix(trees, s_map, sharp);
            }
        }
        shadow = mix(1.0, s_map, light.sun_color.w);
    }
    if FEATURE_GRASS_SHADE && shadow > 0.0 && (m.flags & 70u) != 0u {shadow*=mix(1.0,grass_sun_transmittance_receiver(p,l,(m.flags & 2u)!=0u),light.sun_color.w);}
    // Cloud shadows (sky_volume): the same weather field the clouds are drawn from.
    let cloud_shadow = cloud_sun_transmittance(p, l, light.clouds, light.cloud_motion);
    shadow *= cloud_shadow;
    far_shadow *= cloud_shadow;
    return vec2<f32>(shadow, far_shadow);
}

// Contact and screen-space occlusion of the diffuse light (x) and of the
// reflection (y). `sky_vis`: read for a procedural leaf only.
// `screen_ao`: screen_space_ao here, or its half-resolution pass.
fn contact_terms(g: FullPixel, s: FullSurface, q: LightPoint, sky_vis: f32, screen_ao: f32) -> vec2<f32> {
    if SHADE_PROBE == 11u || SHADE_PROBE == 4u || SHADE_PROBE == 6u { return vec2<f32>(0.8, 0.9); }
    let p = g.p; let visibility_n = g.n;
    let refl = reflect(g.dir, s.n);
    // Restore local contrast in gaps. A dense spray already absorbs
    // the sky, so only its open fraction needs screen-space occlusion.
    var ssao = screen_ao;
    // A broad leaf is a surface like any other: nothing in it absorbs yet.
    if q.procedural_leaf { ssao = mix(1.0, ssao, max(sky_vis, broad_leaf(g.m))); }
    return contact_visibility(p + visibility_n * 0.025, visibility_n, refl, g.vis.x) * vec2<f32>(ssao, mix(1.0, ssao, 0.65));
}
// The share of the sky the surface sees, and what a leaf's back sees (else
// the same).
fn sky_seen(g: FullPixel, q: LightPoint) -> vec2<f32> {
    let crown = select(0.0, 1.0, q.voxel_leaf);
    let front = receiver_sky(g.p, g.n, crown);
    if !q.procedural_leaf { return vec2<f32>(front); }
    return vec2<f32>(front, receiver_sky(g.p, -g.n, crown));
}

// The parts of the light `full_light` made last, for `shade_diagnostics`.
struct LitParts { sky_vis: f32, reflection_vis: f32, shadow: f32, contact: f32, direct: vec3<f32>, indirect: vec3<f32>, specular: vec3<f32>, base: vec3<f32>, alpha: f32 };
var<private> lit_parts: LitParts;

// Light the surface `s` at the point `g`, with its `sun_shadows`,
// `contact_terms` and `sky_seen`, and write the pixel. Those come from outside, so the
// light kernel after a terms pass holds none of their code.
fn full_light(g: FullPixel, s: FullSurface, q: LightPoint, sun_vis: vec2<f32>, contact: vec2<f32>, sky: vec2<f32>) {
    let px = g.px; let size = g.size; let dir = g.dir; let vis = g.vis;
    let inst = g.inst; let m = g.m; let p = g.p; let uv = g.uv; let geo_n = g.geo_n;
    let dist = g.dist; let duv_x = g.duv_x; let duv_y = g.duv_y;
    let surface_n = g.n;
    var base = s.base; let n = s.n; let rough_m = q.rough; let metal = q.metal;
    let occlusion = s.occlusion; let bark_ao = s.bark_ao; let gloss = q.gloss; let surface_emit = s.emit;
    let coat = s.coat; let coat_rough = s.coat_rough; let coat_n = s.coat_n; let glint = s.glint;
    let meadow_ground_sky = s.meadow_ground_sky;
    let skin = q.skin; let hair = q.hair; let open_skin = q.open_skin; let skin_rough = q.skin_rough;
    let grass = q.grass; let procedural_leaf = q.procedural_leaf; let needles = q.needles;
    let voxel_leaf = q.voxel_leaf; let terrain_error = q.terrain_error; let brush_sun = q.brush_sun;
    var shadow = sun_vis.x;
    let far_shadow = sun_vis.y;
    let l = light.sun_dir.xyz;
    let ndl = dot(n, l);
    var sun = max(ndl, 0.0);
    var back = vec3<f32>(0.0);
    var ao = bark_ao * occlusion;
    if needles && !procedural_leaf {
        // foliage.gdshader: a little colour per tree, sunlight shining
        // through the needles from behind (BACKLIGHT), AO 0.85.
        // Procedural leaves carry stable authored colour. Hashing the moving
        // branch pivot would change their colour whenever the wind moves it.
        if !procedural_leaf {base *= 0.82 + 0.3 * hash2(vec2<f32>(inst.r0.w, inst.r2.w));}
        back = vec3<f32>(0.175, 0.21, 0.1) * max(-ndl, 0.0);
        ao = 0.85;
    } else if grass {
        let height = clamp((p.y - inst.r1.w) / max(inst.scale * 0.5, 1e-4), 0.0, 1.0);
        ao = mix(0.45, 1.0, height);
        back = vec3<f32>(0.12, 0.16, 0.05) * max(-ndl, 0.0);
    }
    if SHADE_PROBE == 4u { textureStore(out_hdr,px,vec4<f32>(min(base*(0.2+sun*shadow),vec3<f32>(65504.0)),1.0)); return; }
    // Base layer: Lambert plus GGX, metals tint their reflection.
    let v = -dir;
    let ndv = max(dot(n, v), 1e-4);
    let rough = clamp(rough_m, 0.04, 1.0);
    var f0 = mix(vec3<f32>(0.04), base, metal);
    if needles {
        f0 = vec3<f32>(0.01); // foliage.gdshader: SPECULAR 0.125
    } else if grass {
        f0 = vec3<f32>(0.016); // grass_cards.gdshader: SPECULAR 0.2
    }
    f0 = mix(f0, vec3<f32>(0.028), skin);
    f0 = mix(f0, vec3<f32>(0.046), hair);
    let diffuse = base * (1.0 - metal) / PI;
    // Use the continuous surface hemisphere, unaffected by texture grain.
    // The triangle normal is only for intersection and texture derivatives.
    let visibility_n = surface_n;
    let sky_vis = sky.x;
    if SHADE_PROBE == 6u { textureStore(out_hdr,px,vec4<f32>(min(base*(0.2+sun*shadow)*sky_vis,vec3<f32>(65504.0)),1.0)); return; }
    var meadow_edge=vec2<f32>(1.0);
    if FEATURE_MEADOW && (m.flags&6u)!=0u {meadow_edge=meadow_edge_visibility(p,surface_n,l);}
    let broad = broad_leaf(m);
    if procedural_leaf {shadow*=brush_sun;}
    let sun_e = light.sun_color.rgb * light.sun_dir.w * shadow * meadow_edge.y * field_sun;
    let refl = reflect(dir, n);
    if SHADE_PROBE == 7u { textureStore(out_hdr,px,vec4<f32>(min(base*(0.2+sun*shadow)*sky_vis*contact.x,vec3<f32>(65504.0)),1.0)); return; }
    let leaf_back_sky = sky.y;
    var bounce = surface_bounce(0.5 * (sky_vis + leaf_back_sky), shadow);
    // Sunlit spots nearby. A leaf takes them on each side by itself.
    let spots = sun_bounce(p, visibility_n);
    if !procedural_leaf { bounce += spots; }
    var reflection_vis = sky_vis;
    if coat > 0.0 || rough < 0.55 {
        if procedural_leaf { reflection_vis = leaf_mirror_sky(p + visibility_n * 0.06, refl, sky_vis); }
        else { reflection_vis = reflected_visibility(p, visibility_n, refl) * land_opens(p, refl); }
    }
    if SHADE_PROBE == 8u { textureStore(out_hdr,px,vec4<f32>(min(base*(0.2+sun*shadow)*sky_vis*contact.x*reflection_vis,vec3<f32>(65504.0)),1.0)); return; }
    var direct:vec3<f32>;
    var indirect:vec3<f32>;
    var specular:vec3<f32>;
    if procedural_leaf {
        // Sky through the brush too, as voxels' crown_sky.
        let brush_sky=0.25+0.75*sqrt(brush_sun);
        let access=leaf_sky(sky_vis,leaf_back_sky,visibility_n.y)*brush_sky;
        let sky_vis=access.x;
        let back_sky_vis=access.y;
        let front_ambient=(sky_irradiance(n)*sky_vis+bounce*canopy_bounce(n.y,broad,access)*(1.0-sky_vis)+spots)*contact.x;
        let back_ambient=(sky_irradiance(-n)*back_sky_vis+bounce*canopy_bounce(-n.y,broad,access)*(1.0-back_sky_vis)+sun_bounce(p,-visibility_n))*mix(contact.x,1.0,broad);
        let shine=bounce+spots;
        let spec_contact=mix(contact.y,contact.x,smoothstep(0.08,0.6,rough));
        let env=mix(shine/PI,environment(refl,rough,shine),reflection_vis)*spec_contact;
        let unresolved_leaf = select(0.0, 1.0, (m.flags & 1u) != 0u);
        let response=thin_foliage_response(base,n,v,rough,1.0+broad,unresolved_leaf,sun_e,front_ambient,back_ambient,env);
        direct=response.direct;indirect=response.indirect*occlusion;specular=response.specular;
    } else if FEATURE_GRASS && grass {
        let height=clamp((p.y-inst.r1.w)/max(inst.scale*0.5,1e-4),0.0,1.0);
        let response=grass_leaf_response(base,height,v,sun_e,shadow,sky_vis,contact,rough);
        direct=response.direct;indirect=response.indirect;specular=response.specular;
    } else {
        // Both local contact models attenuate diffuse skylight. The accepted
        // edge field separately affects incident sun; headlights, bounce,
        // environment reflection, emission and fog are unchanged.
        let open_sky=max(sky_irradiance(n)-land_shade(p,n,m.flags),vec3<f32>(0.0));
        var ambient=(open_sky*sky_vis*meadow_ground_sky*meadow_edge.x+bounce*(1.0-sky_vis))*ao*contact.x;
        // The sun on the lids, the nose and the cheek lights the eye between
        // them, and the white passes some on from its lit side.
        if horizon_blur > 0.0 {
            let around = vec3<f32>(0.08, 0.050, 0.038) + 0.12 * smoothstep(-0.9, 0.3, dot(n, l));
            ambient += light.sun_color.rgb * light.sun_dir.w * far_shadow * around * occlusion;
        }
        let spec_contact=mix(contact.y,contact.x,smoothstep(0.08,0.6,rough));
        var env=mix(bounce/PI,environment(refl,rough,bounce),reflection_vis)*spec_contact;
        // Inside an indoor irradiance volume its probes replace sky and bounce.
        var cached=IrradianceSample(vec4<f32>(0.5,0.5,0.0,0.0),vec3<f32>(0.0));
        if SHADE_PROBE != 11u { cached=jittered_irradiance(p+visibility_n*0.05,px,visibility_n,n); }
        let room=cached.value;
        if FEATURE_IRRADIANCE && room.w>0.0 {
          if irradiance_mode(u32(gi.params.w)) >= 1u {
            let access=clamp(room.x,0.0,1.0);
            // Attenuate only sky. Preserve the existing bounce term and add
            // the cached diffuse return from static surfaces under unit sky.
            let returned=sky_irradiance(vec3<f32>(0.0,1.0,0.0))*room.y
                +light.sun_color.rgb*light.sun_dir.w*max(room.z,0.0);
            let corrected=(open_sky*sky_vis*meadow_ground_sky*meadow_edge.x*access
                +bounce*(1.0-sky_vis)+returned+cached.emission*light.anim.y)*ao*contact.x;
            // Reflections of the sky are as occluded as the diffuse sky:
            // scale the environment by how much of the open-air ambient
            // reaches this point (Call of Duty normalises its reflection
            // probes by the baked lightmap the same way). A room then no
            // longer mirrors daylight; traced hits below still show the room.
            let open_air=dot(ambient,vec3<f32>(0.2126,0.7152,0.0722));
            let reached=dot(corrected,vec3<f32>(0.2126,0.7152,0.0722));
            env*=mix(1.0,clamp(reached/max(open_air,1e-4),0.0,1.0),room.w);
            ambient=mix(ambient,corrected,room.w);
          } else {
            ambient=mix(ambient,room.rgb*ao*contact.x,room.w);
            env=mix(env,irradiance_volume(p+visibility_n*0.05,refl).rgb/PI*spec_contact,room.w);
          }
        }
        if SHADE_PROBE == 9u { textureStore(out_hdr,px,vec4<f32>(min(diffuse*ambient+env,vec3<f32>(65504.0)),1.0)); return; }
        // Traced reflections replace the environment where they hit. Under
        // a clear coat only the coat traces (below): it shows the reflection.
        // (Not in an eye: what the picture holds round it is its own face,
        // which `eye_surface` already leaves out of what it mirrors.)
        let traces = horizon_blur == 0.0;
        let stochastic = traces && sssr_on() && coat <= 0.0 && rough < gi.trace.y;
        // Reflection probes where a box holds the point: the room's live
        // capture, box-projected, at the roughness's mip, with the specular
        // occlusion; screen-space reflections replace it where they hit.
        let probe = probe_reflection(p, refl, rough);
        if probe.a > 0.0 {
            // At high roughness the reflected lobe approaches the hemisphere.
            // The room-centre capture can see a sunlit opening behind this
            // receiver. Anchor its broadest lobe to the local diffuse field.
            let broad = smoothstep(0.55, 1.0, rough) * max(room.w, 0.0);
            let local = mix(probe.rgb * spec_contact, ambient / PI, broad);
            env = mix(env, local, probe.a);
        }
        if traces && coat <= 0.0 && rough < gi.trace.y && !stochastic {
            let traced = traced_reflection(p, visibility_n, refl, rough, px, size, dist);
            env = mix(env, traced.rgb, traced.a);
        }
        let sheen = min(select(1.0, gloss, field_grass > 0.0), max(0.0, 1.0 - 0.82 * field_grass - 0.98 * field_crown));
        direct=diffuse*sun_e*sun+sun_e*back/PI+sun_e*ggx(n,v,l,rough,f0)*sheen;
        if SHADE_PROBE == 10u { textureStore(out_hdr,px,vec4<f32>(min(diffuse*ambient+env+direct,vec3<f32>(65504.0)),1.0)); return; }
        if FEATURE_SKIN_HAIR && skin + hair > 0.0 {
            // Unshadowed sun: skin bleeds red into the shadow's edge and
            // light passes through ears; the shadow is applied inside.
            let sun_open=light.sun_color.rgb*light.sun_dir.w*meadow_edge.y*field_sun;
            let up=normalize(vec3<f32>(inst.r0.y,inst.r1.y,inst.r2.y));
            let ahead=normalize(vec3<f32>(inst.r0.z,inst.r1.z,inst.r2.z));
            let sh=skin_hair_direct(base*(1.0-metal),n,surface_n,geo_n,v,l,p,uv,up,ahead,shadow,far_shadow,sun_open,skin,hair,gloss,skin_rough);
            direct=direct*(1.0-skin-hair)+sh;
        }
        // Skin without its sheen is scalp under a head of hair (assets
        // warp_skin): the strands over it, finer than any sun map, let
        // about a third of the sun through.
        if FEATURE_SKIN_HAIR && (m.flags & 0x40000000u) != 0u { direct*=mix(0.3,1.0,open_skin); }
        // Authored diffuse room return; retain crevice and contact occlusion.
        // z is irradiance in lux, independent of exposure and direct shadow bias.
        ambient += vec3<f32>(1.0,0.97,0.92)*light.fog_sampling.z*ao*contact.x;
        // The live first bounce of clustered lights (rsm.wgsl), irradiance.
        if FEATURE_CLUSTERED_LIGHTS { ambient += rsm_irradiance(px, p) * ao; }
        indirect=diffuse*ambient;
        // What a hollow of the skin does not get from the sky it gets in part
        // from its own walls, reddened by them (Jimenez et al. 2016).
        if FEATURE_SKIN_HAIR && skin > 0.0 {
            let rho=clamp(base,vec3<f32>(0.0),vec3<f32>(0.95));
            let lit=((ao*(2.0404*rho-0.3324)-(4.7951*rho-0.6417))*ao+2.7552*rho+0.6903);
            indirect*=mix(vec3<f32>(1.0),max(vec3<f32>(1.0),lit),skin);
        }
        specular=env*env_brdf(f0,rough,ndv)*ao*gloss;
        // Stochastic reflections: the resolve adds weight * reflection (the
        // environment where rays miss), so shade leaves the term out.
        if stochastic { sssr_write(px,size,p,visibility_n,v,rough,env_brdf(f0,rough,ndv)*ao*gloss,env,dist); specular=vec3<f32>(0.0); }
    }
    // A leaf and a grass blade, whose light is one response, stop here for both.
    if SHADE_PROBE == 9u || SHADE_PROBE == 10u { textureStore(out_hdr,px,vec4<f32>(min(direct+indirect+specular,vec3<f32>(65504.0)),1.0)); return; }
    // Flake and swirl-mark glints sit under (or in) the coat. Non-car
    // materials retain a zero glint and their existing material coat.
    direct += sun_e * glint;
    if coat > 0.0 {
        // Clear coat: a thin glossy dielectric on top, with its own normal
        // and roughness (car paint); what it reflects the base does not get.
        let coat_v = max(dot(coat_n, v), 1e-4);
        let fc = (0.04 + 0.96 * pow(1.0 - coat_v, 5.0)) * coat;
        let coat_refl = reflect(dir, coat_n);
        let coat_contact = mix(contact.y, contact.x, smoothstep(0.08, 0.6, coat_rough));
        // The sun is a 0.5 degree disc, not a point: a mirror shows it no
        // smaller than roughness 0.05 does.
        direct = direct * (1.0 - fc) + sun_e * ggx(coat_n, v, l, max(coat_rough, 0.05), vec3<f32>(0.04)) * coat;
        indirect *= 1.0 - fc;
        var coat_env = mix(bounce / PI, environment(coat_refl, coat_rough, bounce), reflection_vis) * coat_contact;
        let traced = traced_reflection(p, visibility_n, coat_refl, coat_rough, px, size, dist);
        coat_env = mix(coat_env, traced.rgb, traced.a);
        specular = specular * (1.0 - fc) + coat_env * fc;
    }
    if FEATURE_LOCAL_LIGHTS && FEATURE_GRASS && grass {
        direct += headlight_grass_radiance(p,v,base,rough);
    } else if FEATURE_LOCAL_LIGHTS {
        direct += contact_headlight_radiance(p,n,visibility_n,v,diffuse,rough,f0,size,dist);
    }
    if FEATURE_CLUSTERED_LIGHTS && FEATURE_GRASS && grass {
        direct += clustered_grass_radiance(p,v,base,rough);
    } else if FEATURE_CLUSTERED_LIGHTS {
        direct += clustered_radiance(p,n,v,diffuse,rough,f0);
    }
    var rad = direct + indirect + specular;
    if SHADE_PROBE == 5u { textureStore(out_hdr,px,vec4<f32>(min(rad,vec3<f32>(65504.0)),1.0)); return; }
    // Emission is scaled by Lighting::emissive_scale (exposure compensation).
    let emit = light.anim.y;
    if FEATURE_CARS { rad += car_lamp_emission(m.flags, base, inst, p) * emit; }
    // EMISSIVE: a glowing surface, `scale` is its radiance in nits for white;
    // with a texture layer the picture glows (screens), else the tint.
    // A light's face (negative scale) stays dark in a reflection probe's
    // capture: its light reaches glossy surfaces as its analytic specular.
    if (m.flags & 1024u) != 0u && !(gi.probes.x > 0.5 && m.scale < 0.0) { rad += select(m.tint, base, m.layer >= 0) * abs(m.scale) * emit; }
    rad += surface_emit * emit;
    // LAVA: molten emission plus sunlight reflected by the cooler surface.
    // MOLTEN_DEBRIS shares bit 7 with part_wind's history epoch, which wind
    // driven tree parts (PART_WIND, 32) toggle: only without that flag.
    // PROCEDURAL terrain patches share it too, and the split's light kernel
    // lights terrain.
    if FEATURE_PROCEDURAL && !terrain_pixel && (inst.flags & (128u | 32u)) == 128u {
        rad = proc_lava(p * 1200.0, light.anim.x * 6.0, max(length(fp.dx),length(fp.dy)) * 1200.0)
            * vec3<f32>(1.0,0.20,0.02) * 5000.0 * emit;
    }
    if FEATURE_PROCEDURAL && (m.flags & 4096u) != 0u {
        var lava_p = p; var lava_time = light.anim.x;
        var lava_footprint = max(length(fp.dx), length(fp.dy));
        if m.layer == -2 {
            // Small molten chambers: anchor the flowing field to the mesh UVs.
            lava_p = vec3<f32>(uv.x, 0.0, uv.y) * 3000.0;
            lava_footprint = max(length(duv_x), length(duv_y)) * 3000.0;
            lava_time *= 6.0;
        }
        let lava_color = proc_lava(lava_p, lava_time, lava_footprint);
        rad = lava_color * m.tint * m.scale * emit;
        if m.layer != -2 {
            // World pools retain their own glow in shade/night. The cooler
            // crust reflects more daylight than the bright molten veins;
            // reuse the stadium/dynamic sun visibility already sampled above.
            let hot = smoothstep(0.05, 0.7, lava_color.r);
            let lava_albedo = mix(vec3<f32>(0.20, 0.12, 0.06), vec3<f32>(0.08, 0.045, 0.02), hot);
            rad += lava_albedo * sun_e * sun / PI;
        }
    }
    let style = styled_light(material_kind(m), m.flags, p, n, base, rad, shadow);
    rad = style.radiance;
    // Hit flash (instance bits 16..23): the body itself lights up white,
    // nearly evenly; a slight facing term keeps its form readable.
    let flash = select(f32(instance_byte(inst.flags)) / 255.0, 0.0, lod_proxy(m.layer));
    if flash > 0.0 {
        let facing = clamp(dot(n, -dir), 0.0, 1.0);
        let white = vec3<f32>(1.0, 0.97, 0.92) * light.anim.z * (0.8 + 0.2 * facing);
        rad = mix(rad, white, clamp(flash * 0.9, 0.0, 1.0));
    }
    // A game's own glow on any surface (set_game_surface's game_glow).
    let glow = game_glow(p, vis.x, g.cl_material);
    rad = rad * (1.0 - glow.a) + glow.rgb;
    if SHADE_PROBE == 13u { textureStore(out_hdr,px,vec4<f32>(min(rad,vec3<f32>(65504.0)),1.0)); return; }
    rad = apply_distance_fog(rad, dist, dir);
    // Froxel fog: the surface seen through the medium, plus what it scatters.
    // A probe's capture (fog.w 3) has no grid: `shade_probe_fog` after this.
    if fog_on() && gi.fog.w <= 2.5 {
        // View depth from the depth buffer (reversed infinite Z: near / depth).
        let fw = froxel_fog(px, size, view.params.y / max(textureLoad(depth_tex, px, 0), 1e-9));
        rad = rad * fw.a + fw.rgb;
    }
    // fp16 target: a blast light next to a wall must saturate, not become inf.
    // Reflections exclude light faces (alpha 0). In the temporary finish
    // input the sign preserves that mask alongside the integer part tag.
    let face = (m.flags & 1024u) != 0u && m.scale < 0.0;
    let alpha = style_alpha(style.tag);
    let face_alpha = select(0.0, -alpha, WRITE_STYLE_TAGS);
    let out_alpha = select(alpha, face_alpha, face);
    if SHADE_DIAGNOSTICS { lit_parts = LitParts(sky_vis, reflection_vis, shadow, contact.x, direct, indirect, specular, base, out_alpha); }
    textureStore(out_hdr, px, vec4<f32>(min(rad, vec3<f32>(65504.0)), out_alpha));
}

// Lighting::debug: one part of the light in place of the picture
// (SHADE_DIAGNOSTICS, `shade` only), after `full_light`.
fn shade_diagnostics(g: FullPixel, s: FullSurface, q: LightPoint) {
    let px = g.px; let size = g.size; let m = g.m; let p = g.p; let geo_n = g.geo_n; let dist = g.dist; let surface_n = g.n;
    let n = s.n; let visibility_n = surface_n;
    let l = light.sun_dir.xyz;
    let refl = reflect(g.dir, n);
    let rough = clamp(q.rough, 0.04, 1.0);
    var rad = vec3<f32>(0.0);
    // Component diagnostics retain the exact material, pose and lighting.
    if light.sky.z > 0.5 && light.sky.z < 1.5 {
        rad = vec3<f32>(lit_parts.sky_vis) * 6000.0;
    } else if light.sky.z > 1.5 && light.sky.z < 2.5 {
        rad = lit_parts.base * 6000.0;
    } else if light.sky.z > 2.5 && light.sky.z < 3.5 {
        rad = lit_parts.direct;
    } else if light.sky.z > 3.5 && light.sky.z < 4.5 {
        rad = lit_parts.indirect;
    } else if light.sky.z > 4.5 && light.sky.z < 5.5 {
        rad = lit_parts.specular;
    } else if light.sky.z > 5.5 && light.sky.z < 6.5 {
        rad = vec3<f32>(lit_parts.contact) * 6000.0;
    } else if light.sky.z > 6.5 && light.sky.z < 7.5 {
        rad = vec3<f32>(lit_parts.reflection_vis) * 6000.0;
    } else if light.sky.z > 7.5 && light.sky.z < 8.5 {
        rad = vec3<f32>(lit_parts.shadow) * 6000.0;
    } else if light.sky.z > 8.5 && light.sky.z < 9.5 {
        rad = vec3<f32>(shadow_at_caster(q.shadow_p, surface_n * sign(dot(surface_n, l) + 1e-4), geo_n, q.terrain_error, q.voxel_leaf)) * 6000.0;
    } else if light.sky.z > 9.5 && light.sky.z < 10.5 {
        rad = vec3<f32>(grass_sun_transmittance_receiver(p,l,(m.flags & 2u)!=0u)) * 6000.0;
    } else if light.sky.z > 10.5 && light.sky.z < 11.5 {
        rad = (n * 0.5 + 0.5) * 6000.0;
    } else if light.sky.z > 11.5 && light.sky.z < 12.5 {
        rad = (surface_n * 0.5 + 0.5) * 6000.0;
    } else if light.sky.z > 12.5 && light.sky.z < 13.5 {
        rad = vec3<f32>(max(dot(n,l),0.0)) * 6000.0;
    } else if light.sky.z > 13.5 && light.sky.z < 14.5 {
        rad = vec3<f32>(max(dot(surface_n,l),0.0)) * 6000.0;
    } else if light.sky.z > 14.5 && light.sky.z < 15.5 {
        rad = vec3<f32>(shadow_filter_layer(near_shadow_tex,0,light.near_shadow_view_proj,light.near_shadow.x,p,surface_n*sign(dot(surface_n,l)+1e-4),geo_n)) * 6000.0;
    } else if light.sky.z > 15.5 && light.sky.z < 16.5 {
        rad = vec3<f32>(shadow_filter(shadow_tex,light.shadow_view_proj,light.sky.w,p,surface_n*sign(dot(surface_n,l)+1e-4),geo_n)) * 6000.0;
    } else if light.sky.z > 16.5 && light.sky.z < 17.5 {
        let clip=light.near_shadow_view_proj*vec4<f32>(p,1.0);
        let valid=light.near_shadow.z>0.5 && clip.z>=0.0 && clip.z<=1.0;
        rad=vec3<f32>(select(0.0,1.0-smoothstep(light.near_shadow.y,0.95,length(clip.xy)),valid))*6000.0;
    } else if light.sky.z > 19.5 && light.sky.z < 22.5 {
        rad = s.car_debug * 6000.0;
    } else if light.sky.z > 22.5 && light.sky.z < 24.5 {
        rad = world_terrain_debug(p,surface_n*sign(dot(surface_n,l)+1e-4),light.sky.z>23.5,q.terrain_error)*6000.0;
    } else if light.sky.z > 24.5 && light.sky.z < 25.5 {
        let page=foliage_page_visibility(p,surface_n*sign(dot(surface_n,l)+1e-4),geo_n);
        rad=select(vec3<f32>(1.0,0.0,1.0),vec3<f32>(page.x),page.y>0.5)*6000.0;
    } else if light.sky.z > 25.5 && light.sky.z < 26.5 {
        // The reflection ray's hit: red, green its screen position, blue the
        // march's confidence (black: no hit).
        let mh = march_hit(p, visibility_n, refl, px, size, dist);
        let ch = view.view_proj * vec4<f32>(mh.hit, 1.0);
        rad = select(vec3<f32>(0.0), vec3<f32>(ch.x / ch.w * 0.5 + 0.5, 0.5 - ch.y / ch.w * 0.5, mh.conf), mh.conf > 0.0) * 6000.0;
    } else if light.sky.z > 26.5 && light.sky.z < 28.5 {
        // 27: the reflection probes' reflection here (magenta: no box); 28:
        // the same as a mirror.
        let pr = probe_reflection(p, refl, select(rough, 0.0, light.sky.z > 27.5));
        rad = select(vec3<f32>(1.0, 0.0, 1.0), pr.rgb, pr.a > 0.0);
    } else { return; }
    textureStore(out_hdr, px, vec4<f32>(min(rad, vec3<f32>(65504.0)), lit_parts.alpha));
}

// Sky transmittance cache (canopy.rs): for one canopy level, the
// transmittance along the six axes through the same march sky_visibility
// would do (`transmittance`, 50 m), stored as L1 coefficients: a0 the mean,
// b half the opposing differences (T(w) = a0 + dot(b, w)). It runs only when
// the level's extinction was rebuilt, instead of five to ten marches per
// pixel. Sky visibility is smooth: one sample per 2x2x2 cells, written to
// all eight, keeps a moving level's rebake inside a frame.
@group(3) @binding(30) var sky_vis_out: texture_storage_3d<rgba16float, write>;
@group(3) @binding(31) var<uniform> sky_vis_level: vec4<u32>;

@compute @workgroup_size(4, 4, 4)
fn bake_sky_visibility(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cell = gid * 2u;
    if any(cell >= gi.vol_dims.xyz) { return; }
    let origin = gi.vol_origins[sky_vis_level.x];
    let p = origin.xyz + (vec3<f32>(cell) + 1.0) * origin.w;
    // Sky light from a side comes from above the horizon. A level ray stayed
    // between the trunks for its 50 m and then counted as open sky, so low
    // plants in deep shade saw more sky than the crowns over them. 30 degrees
    // up is the mean elevation of a side's upper half.
    let px = canopy_light(transmittance(p, vec3<f32>(0.866, 0.5, 0.0), 50.0));
    let nx = canopy_light(transmittance(p, vec3<f32>(-0.866, 0.5, 0.0), 50.0));
    let py = canopy_light(transmittance(p, vec3<f32>(0.0, 1.0, 0.0), 50.0));
    // Below is ground, and it returns only what reaches it from above. A
    // streamed world has no heightfield to stop this ray: under a closed
    // canopy it saw open sky below, which lit leaves on edge and left level
    // ones no sky at all.
    let ny = canopy_light(transmittance(p, vec3<f32>(0.0, -1.0, 0.0), 50.0)) * py;
    let pz = canopy_light(transmittance(p, vec3<f32>(0.0, 0.5, 0.866), 50.0));
    let nz = canopy_light(transmittance(p, vec3<f32>(0.0, 0.5, -0.866), 50.0));
    let value = vec4<f32>((px + nx + py + ny + pz + nz) / 6.0, (px - nx) * 0.5, (py - ny) * 0.5, (pz - nz) * 0.5);
    for (var k = 0u; k < 8u; k++) {
        let c = cell + vec3<u32>(k & 1u, (k >> 1u) & 1u, k >> 2u);
        if all(c < gi.vol_dims.xyz) { textureStore(sky_vis_out, vec3<i32>(c), value); }
    }
}

// Low-cost material lighting for the shared low graphics profile.
// Local lights by 8x8 tile in the compact and full passes (KERN_LIGHT_TILES=0 off):
// the workgroup bounds its pixels' depth-reconstructed positions, each of
// the first 32 lanes tests one light's sphere against those bounds, and a
// pixel then walks only the lights that reach its tile. Without it every
// pixel in a lit room looped all 32 (5 of 20.6 ns a pixel on an Adreno 740).
override LIGHT_TILES: bool = true;
// The simple/compact pass samples albedo with the pixel's real footprint
// (ray differentials through the triangle's UVs) instead of a LOD from
// distance alone, which read mip 0 of the 2048 px layers for everything
// nearer than 33 m (shimmer, uncached reads). KERN_FOOTPRINT_LOD=1 opts in:
// on an Adreno 740 it made the pass 3.4x slower (2026-11-25, cause open).
override FOOTPRINT_LOD: bool = false;
// KERN_COMPACT_MIRROR=1: water, metal and paint in the compact pass mirror
// the sky and catch the sun (`simple_mirror`). Opt-in: more registers than
// a phone's shade pass can spare.
override COMPACT_MIRROR: bool = false;
// KERN_SPLIT_SHADE=1 (the Android phone host's default): the compact pass
// as two smaller kernels, the surface (triangle, material, albedo, sun) into
// `surface_out` and then the light (GI, lamps, styling, fog) from it. One
// kernel needed so many registers that an Adreno 740 ran few pixels at a time:
// any one part cost little alone, the whole 20 ns a pixel (2026-11-25).
@group(3) @binding(33) var surface_out: texture_storage_2d<rgba32uint, write>;
@group(3) @binding(34) var surface_in: texture_2d<u32>;
// Emission as RGBE (8-bit mantissas, shared exponent).
fn pack_rgbe(c: vec3<f32>) -> u32 {
    let mx = max(c.x, max(c.y, c.z));
    if mx < 1e-6 { return 0u; }
    let e = clamp(ceil(log2(mx)), -120.0, 120.0);
    return pack4x8unorm(vec4<f32>(c / exp2(e), (e + 128.0) / 255.0));
}
fn unpack_rgbe(w: u32) -> vec3<f32> {
    if w == 0u { return vec3<f32>(0.0); }
    let v = unpack4x8unorm(w);
    return v.rgb * exp2(round(v.a * 255.0) - 128.0);
}
fn pack_surface(base: vec3<f32>, sun_vis: f32, n: vec3<f32>, emit: vec3<f32>) -> vec4<u32> {
    return vec4<u32>(pack2x16float(base.rg), pack2x16float(vec2<f32>(base.b, sun_vis)), pack2x16snorm(oct_encode(n)), pack_rgbe(emit));
}
// KERN_ALBEDO_LOD_BIAS=<mips>: added to the distance LOD of the simple and
// compact passes (an experiment: does the 2048 px mip 0 cost bandwidth?).
override ALBEDO_LOD_BIAS: f32 = 0.0;
// The UV offset of a world offset `v` in a triangle's plane (edges e1, e2
// carrying UV steps du1, du2).
fn triangle_uv_delta(v: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, du1: vec2<f32>, du2: vec2<f32>) -> vec2<f32> {
    let d11 = dot(e1, e1); let d12 = dot(e1, e2); let d22 = dot(e2, e2);
    let det = d11 * d22 - d12 * d12;
    if abs(det) < 1e-12 { return vec2<f32>(0.0); }
    let r1 = dot(v, e1); let r2 = dot(v, e2);
    return (du1 * (d22 * r1 - d12 * r2) + du2 * (d11 * r2 - d12 * r1)) / det;
}
var<workgroup> light_tile_lo: array<atomic<u32>, 3>;
var<workgroup> light_tile_hi: array<atomic<u32>, 3>;
var<workgroup> light_tile_mask: atomic<u32>;
// f32 to u32 with the same order (atomicMin/Max on positions).
fn ordered_bits(f: f32) -> u32 { let b = bitcast<u32>(f); return select(b ^ 0x80000000u, ~b, (b & 0x80000000u) != 0u); }
fn unordered_bits(u: u32) -> f32 { return bitcast<f32>(select(~u, u ^ 0x80000000u, (u & 0x80000000u) != 0u)); }
// Bit i: local light i can reach a pixel of this workgroup. Called by every
// lane before any return (barriers).
fn local_light_tile(gid: vec3<u32>, lane: u32) -> u32 { return local_light_block(gid.xy, lane, 1u); }
// The same with `step` x `step` pixels a lane, from `first`.
fn local_light_block(first: vec2<u32>, lane: u32, step: u32) -> u32 {
    if !LIGHT_TILES { return 0xffffffffu; }
    if lane == 0u {
        for (var k = 0u; k < 3u; k++) { atomicStore(&light_tile_lo[k], 0xffffffffu); atomicStore(&light_tile_hi[k], 0u); }
        atomicStore(&light_tile_mask, 0u);
    }
    workgroupBarrier();
    let size = vec2<u32>(view.size.xy);
    for (var i = 0u; i < step * step; i++) {
        let at = first + vec2<u32>(i % step, i / step);
        let px = vec2<i32>(min(at, max(size, vec2<u32>(1u)) - 1u));
        let depth = textureLoad(depth_tex, px, 0);
        if all(at < size) && depth > 0.0 && textureLoad(vis_tex, px, 0).r != 0xffffffffu {
            let ndc = (vec2<f32>(at) + 0.5) / view.size.xy * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
            let h = view.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
            let p = h.xyz / h.w;
            for (var k = 0u; k < 3u; k++) { atomicMin(&light_tile_lo[k], ordered_bits(p[k])); atomicMax(&light_tile_hi[k], ordered_bits(p[k])); }
        }
    }
    workgroupBarrier();
    let count = min(headlights.count.y, 32u);
    let lo_x = atomicLoad(&light_tile_lo[0]);
    if lane < count && lo_x <= atomicLoad(&light_tile_hi[0]) {
        // 10 cm slack: the shade pass intersects the exact (wind-moved)
        // triangle, the bounds come from the depth buffer.
        let lo = vec3<f32>(unordered_bits(lo_x), unordered_bits(atomicLoad(&light_tile_lo[1])), unordered_bits(atomicLoad(&light_tile_lo[2]))) - 0.1;
        let hi = vec3<f32>(unordered_bits(atomicLoad(&light_tile_hi[0])), unordered_bits(atomicLoad(&light_tile_hi[1])), unordered_bits(atomicLoad(&light_tile_hi[2]))) + 0.1;
        let lamp = headlights.local[lane].position_range;
        let gap = lamp.xyz - clamp(lamp.xyz, lo, hi);
        if dot(gap, gap) < lamp.w * lamp.w { atomicOr(&light_tile_mask, 1u << lane); }
    }
    workgroupBarrier();
    return atomicLoad(&light_tile_mask);
}

// What a glossy surface of the compact pass mirrors: the full pass's
// environment and sun glint, without its traced reflections. It travels as
// emission, so the caller divides by light.anim.y, which the light half
// multiplies by.
fn simple_mirror(p: vec3<f32>, n: vec3<f32>, plane_n: vec3<f32>, dir: vec3<f32>, rough: f32, f0: vec3<f32>, sun_vis: f32) -> vec3<f32> {
    let refl = reflect(dir, n);
    let bounce = surface_bounce(1.0, sun_vis);
    // The march over the terrain only for a reflection sharp enough to show it.
    var open = 1.0;
    if rough < 0.55 { open = reflected_visibility(p, plane_n, refl) * land_opens(p, refl); }
    let env = mix(bounce / PI, environment(refl, rough, bounce), open);
    return env * env_brdf(f0, rough, max(dot(n, -dir), 1e-4))
        + light.sun_color.rgb * light.sun_dir.w * sun_vis * ggx(n, -dir, light.sun_dir.xyz, rough, f0);
}

// Coarse shading at the edge of a headset's view (Renderer::set_edge_shading).
// There one lane shades a block of 2 x 2 pixels: `put_hdr` also writes the
// pixels of the block that show the same thing.
var<private> block_step: f32 = 1.0;
var<private> block_px: vec2<i32>;
var<private> block_copies: u32 = 0u;
fn put_hdr(px: vec2<i32>, v: vec4<f32>) {
    textureStore(out_hdr, px, v);
    for (var bits = block_copies; bits != 0u; bits &= bits - 1u) {
        let k = i32(firstTrailingBit(bits));
        textureStore(out_hdr, block_px + vec2<i32>(k & 1, k >> 1u), v);
    }
}
// Whether the tile of 16 x 16 pixels is past the angle from the lens' axis at
// which coarse shading starts. sh[5..8].w: the axis on the screen, and the
// screen's scale over that angle's tangent; zero, so never, without it.
fn edge_tile(tile: vec2<u32>) -> bool {
    let ndc = (vec2<f32>(tile) * 16.0 + 8.0) * view.size.zw * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let t = (ndc - vec2<f32>(light.sh[5].w, light.sh[6].w)) * vec2<f32>(light.sh[7].w, light.sh[8].w);
    return dot(t, t) > 1.0;
}

struct SimpleSurface { ok: bool, words: vec4<u32> };
// The simple/compact pass for one pixel; with `split` it returns the
// surface instead of lighting it (KERN_SPLIT_SHADE, the surface half).
fn shade_simple_material(gid:vec3<u32>, terrain_lighting:bool, tile_lights:u32, split:bool) -> SimpleSurface {
    if any(gid.xy>=vec2<u32>(view.size.xy)) {return SimpleSurface();}
    let px=vec2<i32>(gid.xy);
    let ndc=(vec2<f32>(gid.xy)+0.5)/view.size.xy*vec2<f32>(2.0,-2.0)+vec2<f32>(-1.0,1.0);
    let far=view.inv_view_proj*vec4<f32>(ndc,1e-4,1.0);
    let dir=normalize(far.xyz/far.w-view.cam.xyz);
    let id=textureLoad(vis_tex,px,0).r;
    let depth=textureLoad(depth_tex,px,0);
    // No object right at the eye: a headset's lens hides this pixel (lens_mask.rs).
    if id==0xffffffffu && depth>=1.0 { put_hdr(px,vec4<f32>(0.0,0.0,0.0,1.0)); return SimpleSurface(); }
    if depth<=0.0 || id==0xffffffffu {
        put_hdr(px,vec4<f32>(visible_background_radiance(dir),1.0));return SimpleSurface();
    }
    if SHADE_PROBE == 1u { put_hdr(px,vec4<f32>(vec3<f32>(f32(id&255u)/255.0),1.0)); return SimpleSurface(); }
    let vis=visible[id>>7u];let cl=clusters[vis.y];let owner=instance_at(vis.x);
    let inst = baked_branch(owner, cl.pad, id & 127u, wind_coefficients[member_slot(vis.x)].w);
    irradiance_receiver_radius = select(0.0, 0.5, (inst.flags & 64u) != 0u);
    let packed=tri_word(cl.first_tri+(id&127u));
    let gust = triangle_wind(member_slot(vis.x), owner.r1.w, packed);
    var points:array<vec3<f32>,3>;var normals:array<vec3<f32>,3>;var uvs:array<vec2<f32>,3>;
    var local_points:array<vec3<f32>,3>;
    let blade_pose = source_blade_pose(vis.x, inst, cl.pad, cluster_vert(cl.first_vert+(packed&255u))*8u);
    for(var k=0u;k<3u;k++) {
        let v=cluster_vert(cl.first_vert+((packed>>(8u*k))&255u))*8u;
        let pos=vec4<f32>(live_leaf_point(pos_of(v), blade_pose),1.0);
        local_points[k]=pos.xyz;
        points[k]=triangle_wind_position(gust,vec3<f32>(dot(inst.r0,pos),dot(inst.r1,pos),dot(inst.r2,pos)));
        normals[k]=vec3<f32>(vertex_f32(v+3u),vertex_f32(v+4u),vertex_f32(v+5u));
        uvs[k]=vec2<f32>(vertex_f32(v+6u),vertex_f32(v+7u));
    }
    let e1=points[1]-points[0];let e2=points[2]-points[0];let pv=cross(dir,e2);
    let det=dot(e1,pv);let inv=select(1.0/det,0.0,abs(det)<1e-12);let tv=view.cam.xyz-points[0];
    let b1=clamp(dot(tv,pv)*inv,0.0,1.0);let b2=clamp(dot(dir,cross(tv,e1))*inv,0.0,1.0-b1);let b0=1.0-b1-b2;
    let p=points[0]*b0+points[1]*b1+points[2]*b2;
    var authored=normals[0]*b0+normals[1]*b1+normals[2]*b2;
    if blade_pose.w != 0.0 { authored = live_leaf_turn(authored, blade_pose.w); }
    var n=normalize(triangle_wind_normal(gust,xform_dir(inst,authored,cl.pad)));
    let m=material(cl.material);
    // Keep the authored crown normal on masked thin foliage without TWO_SIDED,
    // matching the full and forward lighting passes.
    let crown = (m.flags & (1u | 512u | 8u)) == (1u | 512u);
    if !crown && dot(n,dir)>0.0 {n=-n;}
    if SHADE_PROBE == 2u { put_hdr(px,vec4<f32>(n*0.5+0.5,1.0)); return SimpleSurface(); }
    var base=m.tint;
    var surface_emit = vec3<f32>(0.0);
    var sun_vis = 1.0;
    // Below 0.5: open water, which mirrors the sky (terrain only).
    var gloss_rough = 1.0;
    if terrain_lighting {
        let geometric_n = safe_normalize(cross(e1, e2));
        let plane_n = faceForward(geometric_n, dir, geometric_n);
        if (m.flags & 32768u) != 0u {
            set_pixel_footprint(ndc, p, plane_n, distance(p, view.cam.xyz));
            let local = local_points[0]*b0 + local_points[1]*b1 + local_points[2]*b2;
            let si = SurfaceIn(u32(max(-2 - source_layer(m.layer), 0)), vis.x, p, local, n, dir, vec3<f32>(b0,b1,b2), uvs[0],uvs[1],uvs[2],
                               fp.dx, fp.dy, m.tint, m.roughness, m.metal, m.scale, light.anim.x);
            var surface: SurfaceOut;
            field_corner_y = vec3<f32>(local_points[0].y, local_points[1].y, local_points[2].y);
            if (m.flags & 2u) != 0u { surface = field_surface(si, m.layer); gloss_rough = surface.rough; }
            else { surface = game_surface(si); }
            base = surface.albedo;
            n = surface.normal;
            surface_emit = surface.emission;
        } else if m.layer == -3 && (m.flags & (4608u | 32768u)) == 0u {
            let rest = local_points[0]*b0 + local_points[1]*b1 + local_points[2]*b2;
            let bark = posed_bark(rest, authored, inst, gust, n, m.scale, m.tint, m.metal);
            base = bark.albedo;
            n = bark.normal;
        }
        if SHADE_PROBE == 8u { put_hdr(px,vec4<f32>(base*(0.6+0.4*n.y)+surface_emit,1.0)); return SimpleSurface(); }
        if sun_visibility_required() {
            // No map lookup where a hill or the slope itself is in the way.
            if world_visibility.params.w > 0.5 { sun_vis = world_terrain_baked_sun(p); }
            if (m.flags & 2u) != 0u && gloss_rough >= 0.5 && dot(n, light.sun_dir.xyz) <= 0.0 { sun_vis = 0.0; }
            // As in the full pass (`sun_shadows`): a leaf stays inside its own crown.
            sun_leaf_receiver = (m.flags & 512u) != 0u && light.near_shadow.w <= 0.5;
            if sun_vis > 0.0 { sun_vis = min(sun_vis, shadow_detail_receiver(p, n, plane_n, false)); }
        }
        sun_vis *= cloud_sun_transmittance(p, light.sun_dir.xyz, light.clouds, light.cloud_motion);
        if COMPACT_MIRROR && gloss_rough < 0.5 && light.anim.y > 0.0 {
            // Water without its sky is a dark hole in the landscape.
            let mirror = simple_mirror(p, n, plane_n, dir, max(gloss_rough, 0.04), vec3<f32>(0.02), sun_vis);
            // Banks and wet stone keep their own colour; only open water mirrors.
            surface_emit += mirror * (1.0 - smoothstep(0.3, 0.5, gloss_rough)) / light.anim.y;
        }
    }
    if SHADE_PROBE == 3u { put_hdr(px,vec4<f32>(base*(0.2+sun_vis)+surface_emit,1.0)); return SimpleSurface(); }
    if m.layer>=0 && !(terrain_lighting && (m.flags&32770u)==32770u) {
        // A LIVE_SCREEN holds nothing above mip 2.
        let lod_floor = max(albedo_lod_floor(m.layer), select(0.0, 2.0, (m.flags & 16384u) != 0u));
        var uv=uvs[0]*b0+uvs[1]*b1+uvs[2]*b2;
        if has_leaf_map(m.flags, m.layer, m.scale) {
            let shift_uv = leaf_sample(normal_tex, samp, m.layer, uv, normal_lod_floor(m.layer),
                                   wind_coefficients[member_slot(vis.x)].w, packed >> 24u);
            uv += shift_uv.xy;
            n = leaf_normal(n, safe_normalize(cross(e1, e2)), shift_uv.zw);
        }
        if FOOTPRINT_LOD {
            set_pixel_footprint(ndc, p, safe_normalize(cross(e1, e2)), distance(p, view.cam.xyz));
            let du1 = uvs[1] - uvs[0]; let du2 = uvs[2] - uvs[0];
            let gx = triangle_uv_delta(fp.dx, e1, e2, du1, du2); let gy = triangle_uv_delta(fp.dy, e1, e2, du1, du2);
            // An explicit LOD from the longer axis, not textureSampleGrad:
            // with the anisotropic sampler that cost an Adreno 740 3.4x the
            // whole pass (2026-11-25). Isotropic: the geometric mean of the
            // two axes keeps slanted floors' planks (the longer axis blurred
            // them away) and aliases a little along them.
            let texels = sqrt(length(gx) * length(gy)) * f32(textureDimensions(albedo).x);
            base*=textureSampleLevel(albedo,samp,uv,m.layer,max(log2(max(texels,1.0)),lod_floor)).rgb;
        } else {
            if SHADE_PROBE != 7u { base*=textureSampleLevel(albedo,samp,uv,m.layer,max(log2(max(distance(p,view.cam.xyz)*0.03,1.0))+ALBEDO_LOD_BIAS,lod_floor)).rgb; }
        }}
    // Paint, plastic and metal: a sheen of sky and the sun's highlight. Bare
    // metal has no diffuse colour; lit as paint it came out white. The metal
    // word means something else on terrain, foliage, bark and game surfaces.
    // Not on what glows: a sheen over a display washes it out.
    if COMPACT_MIRROR && terrain_lighting && m.layer != -3 && (m.flags & (2u | 512u | 1024u | 4096u | 32768u)) == 0u && light.anim.y > 0.0 {
        let metal = clamp(m.metal, 0.0, 1.0);
        let geometric_n = safe_normalize(cross(e1, e2));
        surface_emit += simple_mirror(p, n, faceForward(geometric_n, dir, geometric_n), dir, clamp(m.roughness, 0.04, 1.0),
            mix(vec3<f32>(0.04), base, metal), sun_vis) / light.anim.y;
        base *= 1.0 - metal;
    }
    if terrain_lighting && (m.flags & 513u) == 512u {
        // Needles shade each other inside a brush, as in the full pass
        // (`light_point`, `full_light`): the sky a little, the sun more.
        let brush_sun = mix(NEEDLE_BRUSH_OWN, 1.0, select(0.0, clamp(m.metal, 0.0, 1.0), m.layer == -1));
        let brush_sky = 0.25 + 0.75 * sqrt(brush_sun);
        base *= brush_sky;
        sun_vis *= brush_sun / brush_sky;
    }
    if terrain_lighting && (m.flags & 512u) != 0u && light.anim.y > 0.0 {
        // Light passes through a leaf (`thin_foliage_lighting`, without its
        // highlight). Unlit from behind, a third of a near crown was black
        // and the tree went dark where it took over from its strips.
        let broad = select(0.0, clamp(m.metal, 0.0, 1.0), m.layer == -1);
        let transmission = mix(0.25, 0.45, broad);
        let deep = base * mix(base / max(max(base.r, max(base.g, base.b)), 1e-4), vec3<f32>(1.4, 1.0, 0.25), broad);
        let forward = 1.0 + 3.0 * pow(max(dot(dir, light.sun_dir.xyz), 0.0), 6.0);
        let through = light.sun_color.rgb * light.sun_dir.w * sun_vis * max(-dot(n, light.sun_dir.xyz), 0.0) * forward;
        surface_emit += transmission / PI * (deep * through + mix(base, deep, broad) * sky_irradiance(-n)) / light.anim.y;
        base *= 1.0 - transmission;
    }
    if SHADE_PROBE == 9u { put_hdr(px,vec4<f32>(base*(0.2+sun_vis)+surface_emit,1.0)); return SimpleSurface(); }
    if split { return SimpleSurface(true, pack_surface(base, sun_vis, n, surface_emit)); }
    light_simple_surface(px, p, n, dir, base, sun_vis, surface_emit, m, inst.flags, vis.x, cl.material, tile_lights);
    return SimpleSurface();
}

// The lit half of the simple/compact pass: everything after the surface
// (albedo, normal, sun visibility, emission) is known.
fn light_simple_surface(px:vec2<i32>, p:vec3<f32>, n:vec3<f32>, dir:vec3<f32>, base:vec3<f32>, sun_vis:f32, surface_emit:vec3<f32>,
        m:Material, inst_flags:u32, instance:u32, material_index:u32, tile_lights:u32) {
    light_simple_rest(px, p, n, dir, base, surface_emit, m, inst_flags, instance, material_index, tile_lights, simple_ambient_radiance(p, n, base, sun_vis, m.flags));
}

// Sky, GI and sun on the surface (the ambient half of KERN_SPLIT_SHADE=2).
fn simple_ambient_radiance(p:vec3<f32>, n:vec3<f32>, base:vec3<f32>, sun_vis:f32, flags:u32) -> vec3<f32> {
    var ambient=max(sky_irradiance(n)-land_shade(p,n,flags),vec3<f32>(0.0));
    if FEATURE_IRRADIANCE && gi.params.w > 0.0 {
        let cached=irradiance_sample(p+n*0.05,n);
        let room=cached.value;
        if room.w>0.0 {
            var corrected=room.rgb;
            if irradiance_mode(u32(gi.params.w))>=1u {
                corrected=ambient*clamp(room.x,0.0,1.0) + sky_irradiance(vec3<f32>(0.0,1.0,0.0))*room.y
                    + light.sun_color.rgb*light.sun_dir.w*max(room.z,0.0) + cached.emission*light.anim.y;
            }
            ambient=mix(ambient,corrected,room.w);
        }
    }
    return base*(ambient+light.sun_color.rgb*light.sun_dir.w*sun_vis*max(dot(n,light.sun_dir.xyz),0.0))/3.14159265;
}

// Lamps, emission, styling, flash, glow and fog on top of `ambient_rad`.
fn light_simple_rest(px:vec2<i32>, p:vec3<f32>, n:vec3<f32>, dir:vec3<f32>, base:vec3<f32>, surface_emit:vec3<f32>,
        m:Material, inst_flags:u32, instance:u32, material_index:u32, tile_lights:u32, ambient_rad:vec3<f32>) {
    var rad=ambient_rad;
    if SHADE_PROBE == 4u { put_hdr(px,vec4<f32>(min(rad,vec3<f32>(65504.0)),1.0)); return; }
    // Shadowed lights first, then the local lights that reach this tile.
    let shadowed=min(headlights.count.x,8u);
    let lights=incident_light_count(p);
    var local_bits=select(0u,tile_lights,lights>shadowed);
    for(var index=0u;index<lights;index++) {
        if index>=shadowed {
            if local_bits==0u {break;}
            index=shadowed+firstTrailingBit(local_bits);local_bits&=local_bits-1u;
            if index>=lights {break;}
        }
        if dot(n,incident_light_position(index)-p)<=0.0 {continue;}
        let sample=incident_light_sample(index,p,n);
        rad+=base*sample.irradiance*max(dot(n,sample.direction),0.0)/PI;
    }
    if SHADE_PROBE == 5u { put_hdr(px,vec4<f32>(min(rad,vec3<f32>(65504.0)),1.0)); return; }
    rad += surface_emit * light.anim.y;
    if (m.flags&1024u)!=0u {rad+=base*abs(m.scale)*light.anim.y;}
    if (m.flags&4096u)!=0u {rad=base*m.scale*light.anim.y;}
    let style = styled_light(material_kind(m), m.flags, p, n, base, rad, 1.0);
    rad = style.radiance;
    if SHADE_PROBE == 6u { put_hdr(px,vec4<f32>(min(rad,vec3<f32>(65504.0)),1.0)); return; }
    let flash=select(f32(instance_byte(inst_flags)) / 255.0, 0.0, lod_proxy(m.layer));
    rad=mix(rad,vec3<f32>(1.0,0.97,0.92)*light.anim.z*(0.8+0.2*max(dot(n,-dir),0.0)),flash*0.9);
    let glow=game_glow(p,instance,material_index);rad=rad*(1.0-glow.a)+glow.rgb;
    rad=apply_distance_fog(rad,distance(p,view.cam.xyz),dir);
    if light.sky.z==2.0 {rad=base*6000.0;}
    if light.sky.z==11.0 {rad=(n*0.5+0.5)*6000.0;}
    put_hdr(px,vec4<f32>(min(rad,vec3<f32>(65504.0)),style_alpha(style.tag)));
}

@compute @workgroup_size(8, 8)
fn shade_simple(@builtin(global_invocation_id) gid:vec3<u32>) { _ = shade_simple_material(gid, false, 0xffffffffu, false); }

@compute @workgroup_size(8, 8)
fn shade_compact(@builtin(global_invocation_id) gid:vec3<u32>, @builtin(local_invocation_index) lane:u32, @builtin(workgroup_id) group:vec3<u32>) {
    if edge_tile(group.xy / 2u) { return; }
    _ = shade_simple_material(gid, true, local_light_tile(gid, lane), false);
}

// The tiles `shade_compact` leaves at the edge of a headset's view: one lane
// for 2 x 2 pixels. Pixels of a block that show different things are still
// shaded one by one, so outlines stay sharp.
@compute @workgroup_size(8, 8)
fn shade_compact_edge(@builtin(global_invocation_id) gid:vec3<u32>, @builtin(local_invocation_index) lane:u32, @builtin(workgroup_id) group:vec3<u32>) {
    if !edge_tile(group.xy) { return; }
    let first = gid.xy * 2u;
    let lights = local_light_block(first, lane, 2u);
    let size = vec2<u32>(view.size.xy);
    var kinds: array<vec2<u32>, 4>;
    var depths: array<f32, 4>;
    var left = 0u;
    for (var k = 0u; k < 4u; k++) {
        let at = first + vec2<u32>(k & 1u, k >> 1u);
        if any(at >= size) { continue; }
        left |= 1u << k;
        let id = textureLoad(vis_tex, vec2<i32>(at), 0).r;
        depths[k] = textureLoad(depth_tex, vec2<i32>(at), 0);
        if depths[k] <= 0.0 || id == 0xffffffffu { kinds[k] = vec2<u32>(0xffffffffu); depths[k] = 0.0; continue; }
        let seen = visible[id >> 7u];
        let mat = clusters[seen.y].material;
        // Terrain is one thing over all its patches.
        kinds[k] = vec2<u32>(mat, select(seen.x, 0u, (material(mat).flags & 2u) != 0u));
    }
    block_step = 2.0;
    block_px = vec2<i32>(first);
    for (var turn = 0u; turn < 4u && left != 0u; turn++) {
        let k = firstTrailingBit(left);
        block_copies = 0u;
        for (var j = k + 1u; j < 4u; j++) {
            if (left & (1u << j)) != 0u && all(kinds[j] == kinds[k]) && abs(depths[j] - depths[k]) <= 0.03 * max(depths[j], depths[k]) { block_copies |= 1u << j; }
        }
        left &= ~(block_copies | (1u << k));
        _ = shade_simple_material(vec3<u32>(first + vec2<u32>(k & 1u, k >> 1u), 0u), true, lights, false);
    }
}

// The surface half of the split compact pass (KERN_SPLIT_SHADE).
@compute @workgroup_size(8, 8)
fn shade_compact_surface(@builtin(global_invocation_id) gid:vec3<u32>) {
    let surface = shade_simple_material(gid, true, 0u, true);
    if surface.ok { textureStore(surface_out, vec2<i32>(gid.xy), surface.words); }
}

// The light half of the split compact pass (KERN_SPLIT_SHADE): the surface
// pass wrote the background itself and `surface_in` for the rest.
// One pixel of the split compact pass after the surface half: false for
// the background (the surface half wrote it) and outside the view.
struct SplitPixel { ok: bool, px: vec2<i32>, p: vec3<f32>, n: vec3<f32>, dir: vec3<f32>, base: vec3<f32>, sun_vis: f32, emit: vec3<f32>,
    material_index: u32, inst_flags: u32, instance: u32 };
fn split_pixel(gid: vec3<u32>) -> SplitPixel {
    var out: SplitPixel;
    if any(gid.xy>=vec2<u32>(view.size.xy)) {return out;}
    let px=vec2<i32>(gid.xy);
    let id=textureLoad(vis_tex,px,0).r;
    let depth=textureLoad(depth_tex,px,0);
    if depth<=0.0 || id==0xffffffffu {return out;}
    let ndc=(vec2<f32>(gid.xy)+0.5)/view.size.xy*vec2<f32>(2.0,-2.0)+vec2<f32>(-1.0,1.0);
    let far=view.inv_view_proj*vec4<f32>(ndc,1e-4,1.0);
    let h=view.inv_view_proj*vec4<f32>(ndc,depth,1.0);
    let vis=visible[id>>7u];let cl=clusters[vis.y];let inst=instance_at(vis.x);
    irradiance_receiver_radius = select(0.0, 0.5, (inst.flags & 64u) != 0u);
    let w=textureLoad(surface_in,px,0);
    let rg=unpack2x16float(w.x);let bs=unpack2x16float(w.y);
    return SplitPixel(true, px, h.xyz/h.w, oct_decode(unpack2x16snorm(w.z)), normalize(far.xyz/far.w-view.cam.xyz), vec3<f32>(rg, bs.x), bs.y,
        unpack_rgbe(w.w), cl.material, inst.flags, vis.x);
}

// The light half of the split compact pass (KERN_SPLIT_SHADE=1): the surface
// pass wrote the background itself and `surface_in` for the rest.
@compute @workgroup_size(8, 8)
fn shade_compact_light(@builtin(global_invocation_id) gid:vec3<u32>, @builtin(local_invocation_index) lane:u32) {
    let tile_lights = local_light_tile(gid, lane);
    let s = split_pixel(gid);
    if !s.ok {return;}
    light_simple_surface(s.px, s.p, s.n, s.dir, s.base, s.sun_vis, s.emit, material(s.material_index), s.inst_flags, s.instance, s.material_index, tile_lights);
}

// KERN_SPLIT_SHADE=2: the light half as two kernels, sky/GI/sun into
// `ambient_out`, then the lamps and the rest on top of it.
@group(3) @binding(35) var ambient_in: texture_2d<f32>;
@group(3) @binding(36) var ambient_out: texture_storage_2d<rgba16float, write>;
@compute @workgroup_size(8, 8)
fn shade_compact_ambient(@builtin(global_invocation_id) gid:vec3<u32>) {
    let s = split_pixel(gid);
    if !s.ok {return;}
    textureStore(ambient_out, s.px, vec4<f32>(min(simple_ambient_radiance(s.p, s.n, s.base, s.sun_vis, material(s.material_index).flags), vec3<f32>(65504.0)), 1.0));
}
@compute @workgroup_size(8, 8)
fn shade_compact_lamps(@builtin(global_invocation_id) gid:vec3<u32>, @builtin(local_invocation_index) lane:u32) {
    let tile_lights = local_light_tile(gid, lane);
    let s = split_pixel(gid);
    if !s.ok {return;}
    light_simple_rest(s.px, s.p, s.n, s.dir, s.base, s.emit, material(s.material_index), s.inst_flags, s.instance, s.material_index, tile_lights,
        textureLoad(ambient_in, s.px, 0).rgb);
}
