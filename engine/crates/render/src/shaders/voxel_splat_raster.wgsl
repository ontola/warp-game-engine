// Rasterized foliage voxels: one footprint per listed cell, facing the view
// (or the sun), covering the cell's opacity. Writes the splat id;
// depth testing leaves the nearest kept cell. Records and tree poses come
// from voxel_splats in voxel_forest.wgsl, which documents the layout.
@group(0) @binding(0) var<storage,read> splats: array<vec4<u32>>;
const HEADER: u32 = 12u;
fn tree(index: u32, row: u32) -> vec4<f32> { return bitcast<vec4<f32>>(splats[HEADER + index * 4u + row]); }
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) splat: u32,
    @location(1) @interpolate(flat) alpha: f32,
    @location(2) @interpolate(flat) key: u32,
    // Position on the disc, -1..1 across it.
    @location(3) disc: vec2<f32>,
    @location(4) @interpolate(flat) terrain: f32,
};
fn hash(x: u32) -> u32 {
    var h = x * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return (h >> 22u) ^ h;
}
@vertex fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Out {
    var out: Out;
    let first = HEADER + splats[11].x * 4u;
    // Brick culling's second draw continues after the first (11.z); its
    // queue starts at 11.w (voxel_forest.wgsl VOXEL_BRICK_CULL).
    let splat = instance + splats[11].z;
    let limit = select(arrayLength(&splats), splats[11].w, splats[11].w != 0u);
    if first + splat >= limit { out.position = vec4<f32>(0.0, 0.0, -1.0, 1.0); return out; }
    let record = splats[first + splat];
    let index = record.x & 0xffffffu;
    out.terrain = f32(record.x >> 24u) / 255.0;
    let r0 = tree(index, 0u);
    let r1 = tree(index, 1u);
    let r2 = tree(index, 2u);
    let grid = tree(index, 3u);
    let coord = vec3<f32>(f32(record.z & 1023u), f32((record.z >> 10u) & 1023u), f32(record.z >> 20u));
    let local = vec4<f32>(grid.xyz + (coord + 0.5) * grid.w, 1.0);
    let centre = vec3<f32>(dot(r0, local), dot(r1, local), dot(r2, local));
    // A cube's mean projected area is 1.5 faces: a disc of radius 0.69 cells
    // covers what three faces did (a square of side 1.22 read as blocks at a
    // distance). Its axes are the view's right and up (rows x and y of the
    // view-projection, also for the sun's orthographic map).
    // Opacity becomes size: a faint cell is a smaller solid disc (radius
    // with sqrt(alpha), the same coverage), so crowns end in ragged edges
    // rather than speckled squares; below alpha 0.25 the rest is dithered.
    let scale = length(vec3<f32>(r0.x, r1.x, r2.x));
    // Camera footprints 5..7 use alpha + guide. Other cells, including
    // every sun splat, store alpha/64 for weighted sub-pixel coverage.
    let footprint = (record.w >> 16u) & 7u;
    let fitted = footprint >= 5u;
    let alpha = select(f32(record.w & 0xffffu) / 65535.0 * 64.0, f32(record.w & 1023u) / 1023.0, fitted);
    let spread = f32(max(footprint,4u) - 4u) / 3.0;
    let solid = max(alpha, mix(0.25, 1.0, spread));
    // 1.15x: kept() thins the rim of discs several pixels wide into ragged
    // leaf edges (and every disc evenly when it is tiny), losing ~24 % of
    // the area; the larger disc keeps the cell's coverage.
    let half = 1.15 * 0.688 * grid.w * scale * sqrt(solid);
    // The strip shares the bottom-left to top-right diagonal of the cell quad.
    let corners = array<vec2<f32>, 4>(vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(-1.0, 1.0));
    let corner = corners[vertex];
    let view_proj = mat4x4<f32>(bitcast<vec4<f32>>(splats[0]), bitcast<vec4<f32>>(splats[1]), bitcast<vec4<f32>>(splats[2]), bitcast<vec4<f32>>(splats[3]));
    let right = normalize(vec3<f32>(view_proj[0].x, view_proj[1].x, view_proj[2].x));
    let up = normalize(vec3<f32>(view_proj[0].y, view_proj[1].y, view_proj[2].y));
    // Local cell coordinate is stable when physical asset pages relocate.
    // record.y is a physical cell address and must never seed appearance.
    // Packed appearance seed comes from stable root/branch identity when available.
    out.key = hash(record.w >> 19u) ^ record.z;
    // A stable offset of up to a quarter cell: discs do not line up in rows.
    let jitter = vec2<f32>(f32(hash(out.key) & 0xffffu), f32(hash(out.key ^ 0x9e3779b9u) & 0xffffu)) / 65535.0 - 0.5;
    // The local guide in the source page survives wind, compaction and
    // relocation. A twig stretches along the projected tangent. A sheet
    // stretches perpendicular to the projected normal. The symmetric
    // transform has eigenvalues a and 1/a, so it leaves the integrated
    // coverage unchanged and goes smoothly to identity when seen end-on.
    var offset = corner;
    var scatter = 0.5;
    let guide = (record.w >> 10u) & 63u;
    if fitted && (guide & 15u) != 0u {
        let k = (guide & 15u) + 13u;
        let local_axis = vec3<f32>(vec3<u32>(k % 3u, (k / 3u) % 3u, k / 9u)) - 1.0;
        let axis = vec3<f32>(dot(r0.xyz, local_axis), dot(r1.xyz, local_axis), dot(r2.xyz, local_axis));
        let plane = vec2<f32>(dot(axis, right), dot(axis, up));
        let dir = select(plane, vec2<f32>(-plane.y, plane.x), (guide & 16u) != 0u);
        let side = clamp(dot(dir, dir) / max(dot(axis, axis), 1e-12), 0.0, 1.0);
        let strength = side * spread * select(0.5, 1.0, (guide & 32u) != 0u);
        let a = 1.0 + 0.28 * strength;
        offset = corner / a + dir * (dot(corner, dir) / max(dot(dir, dir), 1e-12) * (a - 1.0 / a));
        // Stay inside the 1.5-cell cull radius even at the long corners.
        scatter -= 0.44 * strength;
    }
    let delta_xy = offset * half + jitter * (scatter * grid.w * scale);
    var p = centre + right * delta_xy.x + up * delta_xy.y;
    let wood = footprint == 2u;
    if wood {
        // Fit a strip along the projected wood axis without cell jitter.
        // Transfer opacity to width, preserving the disc's mean area. A
        // small overlap along the long axis closes cracks at cell edges.
        let tangent = vec3<f32>(r0.y, r1.y, r2.y);
        let dir = vec2<f32>(dot(tangent, right), dot(tangent, up));
        let along = select(vec2<f32>(0.0,1.0),normalize(dir),dot(dir,dir)>1e-10);
        let a = 0.56 * max(length(dir) / scale, sqrt(alpha));
        let b = (1.48711 * alpha) / (4.0 * a);
        let delta = along * (corner.y * a) + vec2<f32>(along.y,-along.x) * (corner.x * b);
        p = centre + (right * delta.x + up * delta.y) * grid.w * scale;
    }
    out.position = view_proj * vec4<f32>(p, 1.0);
    out.splat = splat + 1u;
    // After area thinning, alpha > 1 is the coverage weight of several
    // sub-pixel cells. The enlarged footprint already represents that weight.
    // Dividing its opacity again would make distant crowns progressively thinner.
    // Negative alpha is an opaque wood strip. Thin strips obtain
    // sub-pixel coverage from the same projection jitter as thin meshes.
    out.alpha = select(alpha / solid, -1.0, wood);
    out.disc = corner;
    return out;
}
fn kept(in: Out) -> bool {
    let r2 = dot(in.disc, in.disc);
    // A soft separable kernel joins neighbouring cells without giving
    // each its own opaque circular outline. Integral 1.545^2 ~ 0.76*pi,
    // so widening the filter preserves the tiny-cell coverage.
    let radius_px = 1.0 / max(fwidth(in.disc.x), 1e-4);
    // One screen-space threshold for all layers along this sightline.
    // The terrain uses the complementary mask in far_forest.
    if in.terrain > 0.0 {
        let rank = fract(52.9829189 * fract(dot(floor(in.position.xy), vec2<f32>(0.06711056, 0.00583715))));
        if rank < in.terrain { return false; }
    }
    if in.alpha < 0.0 { return true; }
    let wide = smoothstep(1.0, 3.0, radius_px);
    let w = 1.0 - smoothstep(vec2<f32>(0.545), vec2<f32>(1.0), abs(in.disc));
    let keep = mix(select(0.0, 0.76, r2 <= 1.0), w.x * w.y, wide);
    let p = vec2<u32>(in.position.xy);
    return f32(hash(p.x ^ hash(p.y ^ hash(in.key))) >> 8u) / 16777216.0 < in.alpha * keep;
}
// Sun maps: the coverage pattern is anchored to the splat (an 8x8 grid over
// its disc), not to the map's texels. The sun clipmap scrolls with the
// camera and redraws tiles, and a texel-anchored pattern then moved across
// the ground under every partly covered crown edge (Joep, flying, 12
// November). KERN_SUN_DITHER_TEXEL=1 restores the texel pattern.
override SUN_DITHER_ANCHORED: bool = true;
fn kept_sun(in: Out) -> bool {
    // Stem coverage is already encoded by the width of the strip.
    if in.alpha < 0.0 { return true; }
    if !SUN_DITHER_ANCHORED { return kept(in); }
    let r2 = dot(in.disc, in.disc);
    if r2 > 1.0 { return false; }
    let radius_px = 1.0 / max(fwidth(in.disc.x), 1e-4);
    let wide = smoothstep(1.5, 4.0, radius_px);
    let keep = mix(0.76, 1.0 - 0.75 * smoothstep(0.3, 1.0, r2), wide);
    let q = vec2<u32>(clamp((in.disc + 1.0) * 4.0, vec2<f32>(0.0), vec2<f32>(7.0)));
    return f32(hash(q.x ^ hash(q.y ^ hash(in.key))) >> 8u) / 16777216.0 < in.alpha * keep;
}
@fragment fn fs(in: Out) -> @location(0) u32 {
    if !kept(in) { discard; }
    return in.splat;
}
// Into the scene's own visibility buffer (bit 31 marks a voxel; shade.wgsl)
// and the splat id target the surface pass reads.
struct MainOut { @location(0) visibility: u32, @location(1) splat: u32 };
@fragment fn fs_main(in: Out) -> MainOut {
    if !kept(in) { discard; }
    return MainOut(0x80000000u | in.splat, in.splat);
}
// Sun map: depth only.
@fragment fn fs_depth(in: Out) {
    if !kept_sun(in) { discard; }
}

// Cached sun maps: 64x64 tiles of the map size in header row 11.y.
@group(1) @binding(0) var<uniform> shadow_damage_mask:array<vec4<u32>,32>;
@fragment fn fs_cached_depth(in:Out) {
 let xy=vec2<u32>(in.position.xy)/max(splats[11].y/64u,1u);let tile=xy.y*64u+xy.x;
 let word=shadow_damage_mask[tile>>7u][(tile>>5u)&3u];
 if (word&(1u<<(tile&31u)))==0u {discard;}
 if !kept_sun(in) {discard;}
}
