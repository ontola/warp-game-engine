// Light that sunlit spots return to what stands around them (`Lighting::
// sun_bounce`, engine/docs/dynamic-gi.md). A surface in shade beside
// a sun fleck otherwise gets nothing from it: `surface_bounce` only knows
// whether the surface itself is in the sun.
//
// The sun's depth map holds the point where every beam lands. Each frame
// `sun_bounce_inject` adds 512x512 of those points to a grid of 1 m cells
// around the camera (and one of 2 m cells), `sun_bounce_gather` spreads them
// over the next few metres, and shade reads the result. Nothing is kept from
// the last frame, so light does not trail behind a moving sun or leaf.

const SUN_BOUNCE_GRID: vec3<u32> = vec3<u32>(64u, 24u, 64u);
const SUN_BOUNCE_CELLS: u32 = 98304u;  // 64 * 24 * 64
const SUN_BOUNCE_SAMPLES: f32 = 512.0; // across the depth map
const SUN_BOUNCE_REACH: f32 = 4.5;     // metres light is followed
const SUN_BOUNCE_UNIT: f32 = 4096.0;   // fixed point per square metre of beam
// What a sunlit spot returns: litter and soil, or leaves (both sides).
const SUN_BOUNCE_GROUND: vec3<f32> = vec3<f32>(0.115, 0.095, 0.072);
const SUN_BOUNCE_LEAF: vec3<f32> = vec3<f32>(0.08, 0.17, 0.03);

// Two words a cell (square metres of beam on ground, on leaves): the 1 m
// cells, then the 2 m cells.
@group(3) @binding(35) var<storage, read_write> sun_bounce_cells: array<atomic<u32>>;
@group(3) @binding(36) var sun_bounce_out: texture_storage_3d<rgba16float, write>;

fn sun_bounce_on() -> bool { return gi.vol_anchors[0].w > 0.0; }
// The grid follows the camera in whole 2 m steps, so cells stay put.
fn sun_bounce_origin() -> vec3<f32> { return floor(view.cam.xyz * 0.5) * 2.0 - vec3<f32>(32.0, 8.0, 32.0); }
fn sun_bounce_index(c: vec3<i32>, coarse: bool) -> u32 {
    let g = SUN_BOUNCE_GRID / select(1u, 2u, coarse);
    let q = vec3<u32>(c);
    return (select(0u, SUN_BOUNCE_CELLS, coarse) + q.x + g.x * (q.y + g.y * q.z)) * 2u;
}

@compute @workgroup_size(8, 8)
fn sun_bounce_inject(@builtin(global_invocation_id) id: vec3<u32>) {
    // The finest sun level that covers the grid.
    let levels = select(0, i32(light.near_levels.x), light.near_shadow.z > 0.5);
    var k = -1;
    for (var i = 0; i < levels; i++) { if near_level_extent(i) >= 40.0 { k = i; break; } }
    if k < 0 { return; }
    let s = (vec2<f32>(id.xy) + 0.5) / SUN_BOUNCE_SAMPLES;
    let texel = vec2<i32>(s * vec2<f32>(textureDimensions(near_shadow_tex)));
    let depth = textureLoad(near_shadow_tex, texel, k, 0);
    if depth <= 0.0 || depth >= 1.0 { return; }
    // Back to the world: an orthographic projection's rows are orthogonal.
    let m = transpose(near_level_projection(k));
    let c = vec3<f32>(s.x * 2.0 - 1.0, 1.0 - s.y * 2.0, depth) - vec3<f32>(m[0].w, m[1].w, m[2].w);
    let p = m[0].xyz * (c.x / dot(m[0].xyz, m[0].xyz)) + m[1].xyz * (c.y / dot(m[1].xyz, m[1].xyz))
        + m[2].xyz * (c.z / dot(m[2].xyz, m[2].xyz));
    let cell = vec3<i32>(floor(p - sun_bounce_origin()));
    if any(cell < vec3<i32>(0)) || any(cell >= vec3<i32>(SUN_BOUNCE_GRID)) { return; }
    let side = 2.0 * near_level_extent(k) / SUN_BOUNCE_SAMPLES;
    let beam = side * side * SUN_BOUNCE_UNIT;
    let leaf = smoothstep(0.02, 0.15, foliage(p));
    for (var level = 0; level < 2; level++) {
        let at = sun_bounce_index(cell >> vec3<u32>(u32(level)), level == 1);
        atomicAdd(&sun_bounce_cells[at], u32(beam * (1.0 - leaf) + 0.5));
        atomicAdd(&sun_bounce_cells[at + 1u], u32(beam * leaf + 0.5));
    }
}

@compute @workgroup_size(4, 4, 4)
fn sun_bounce_gather(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= SUN_BOUNCE_GRID) { return; }
    let own = vec3<i32>(id);
    let p = vec3<f32>(id) + 0.5;
    let world = sun_bounce_origin() + p;
    let absorb = 0.9 * foliage(world);
    var sum = vec2<f32>(0.0);
    for (var level = 0; level < 2; level++) {
        let size = f32(1 << u32(level));
        let g = vec3<i32>(SUN_BOUNCE_GRID) >> vec3<u32>(u32(level));
        let base = own >> vec3<u32>(u32(level));
        for (var i = 0; i < 125; i++) {
            let c = base + vec3<i32>(i % 5, (i / 5) % 5, i / 25) - 2;
            if any(c < vec3<i32>(0)) || any(c >= g) { continue; }
            let d = distance((vec3<f32>(c) + 0.5) * size, p);
            // The 1 m cells near, the 2 m cells from there on.
            let near = 1.0 - smoothstep(1.2, 2.4, d);
            let weight = select(1.0 - near, near, level == 0) * (1.0 - smoothstep(0.7 * SUN_BOUNCE_REACH, SUN_BOUNCE_REACH, d));
            if weight <= 0.0 { continue; }
            let at = sun_bounce_index(c, level == 1);
            let flux = vec2<f32>(f32(atomicLoad(&sun_bounce_cells[at])), f32(atomicLoad(&sun_bounce_cells[at + 1u])));
            // Sent out over a half sphere; not nearer than the cell resolves.
            sum += flux * (weight * exp(-absorb * d) / (2.0 * PI * (d * d + 0.5)));
        }
    }
    // Share of the sun's illuminance that arrives from ground (r) and from
    // leaves (g): a receiver takes them apart by where it faces.
    var lit = sum / SUN_BOUNCE_UNIT;
    if FEATURE_WORLD_TERRAIN && any(lit > vec2<f32>(0.0)) { lit *= world_terrain_sun_visibility(world, vec3<f32>(0.0, 1.0, 0.0), 0.0); }
    textureStore(sun_bounce_out, id, vec4<f32>(lit, 0.0, 1.0));
}

// Light from sunlit ground (x) and leaves (y) that passes p, from all
// directions, as a share of the sun's before what they absorb.
fn sun_bounce_at(p: vec3<f32>) -> vec2<f32> {
    if !sun_bounce_on() { return vec2<f32>(0.0); }
    let g = vec3<f32>(SUN_BOUNCE_GRID);
    let q = p - sun_bounce_origin();
    let edge = min(q, g - q);
    let weight = clamp(min(edge.x, min(edge.y, edge.z)) * 0.25, 0.0, 1.0);
    if weight <= 0.0 { return vec2<f32>(0.0); }
    let at = clamp(q, vec3<f32>(0.5), g - 0.5);
    let d = vec3<f32>(gi.vol_dims.xyz);
    let uv = vec3<f32>(at.x / d.x, (at.y + 6.0 * d.y) / f32(textureDimensions(canopy_tex).y), at.z / d.z);
    return textureSampleLevel(canopy_tex, canopy_sampler, uv, 0.0).rg * (weight * gi.vol_anchors[0].w);
}

fn sun_bounce_light(share: vec2<f32>) -> vec3<f32> {
    return (share.x * SUN_BOUNCE_GROUND + share.y * SUN_BOUNCE_LEAF) * light.sun_color.rgb * light.sun_dir.w;
}
fn sun_bounce_fluence(p: vec3<f32>) -> vec3<f32> { return sun_bounce_light(sun_bounce_at(p)); }

// The part that reaches a surface facing n (lux): read a step in front of it,
// where spots behind it are farther away. Sunlit ground sends its light up, so
// other ground gets none of it and the underside of a leaf the most.
fn sun_bounce(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    return 0.65 * sun_bounce_light(sun_bounce_at(p + n * 0.7) * vec2<f32>(1.0 - n.y, 1.0));
}
