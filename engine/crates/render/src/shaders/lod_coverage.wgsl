// Match tree_impostor::STRIP_SCALE. Strips use atlas UVs and reserve
// the unused material repeat scale, distinct from leaf wind (-1).
fn is_tree_strip(flags: u32, scale: f32) -> bool {
    return (flags & 513u) == 513u && scale <= -2.0;
}

// A linked strip stores the negative material index of the terrain's
// FarForest parameters. Use the same horizontal band in camera and sun
// passes. Stagger the transition by root. A small spread of pixel ranks
// dissolves one crown at a time without putting a grid over the hillside.
fn strip_rank(seed: vec2<u32>) -> f32 {
    var h = (seed.x * 0x9e3779b9u) ^ (seed.y * 0x85ebca6bu);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    return f32((h ^ (h >> 16u)) >> 8u) / 16777216.0;
}
fn strip_discards(pixel: vec2<f32>, root: vec2<f32>, centre: vec2<f32>, start: f32, end: f32, paired: bool) -> bool {
    let share = 1.0 - smoothstep(start, end, distance(root, centre));
    if share >= 1.0 { return false; }
    if share <= 0.0 { return true; }
    // Beside the painted stand of pair_camera_forest: the complement of the
    // rank far_forest gives this camera pixel.
    if paired {
        return fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715)))) < 1.0 - share;
    }
    let seed = bitcast<vec2<u32>>(root);
    let tree = strip_rank(seed);
    let sample = strip_rank(seed ^ vec2<u32>(pixel));
    // Fold rather than clamp the jitter at either end so the expected
    // fraction of visible pixels still equals the terrain's complement.
    let rank = abs(2.0 * fract(tree + 0.08 * sample) - 1.0);
    return rank >= share;
}

// The three planes share leaves. Preserve the frontal mask and lose
// the redundant fringe smoothly as a plane turns edge on. Use geometric
// incidence here, independent of the synthetic lighting normal.
fn tree_strip_cutoff(dx: vec3<f32>, dy: vec3<f32>, ray: vec3<f32>, shadow: bool) -> f32 {
    let n = cross(dx, dy);
    let facing = clamp(abs(dot(n, ray)) * inverseSqrt(max(dot(n, n) * dot(ray, ray), 1e-30)), 0.0, 1.0);
    let edge = 1.0 - facing;
    return mix(select(0.5, 0.69, shadow), 0.99, edge * edge);
}

// Match scene::LOD_PROXY_LAYER_BIAS. A marked, untextured material retains
// its original surface kind. The per-instance hit-flash byte instead holds
// the proxy's coverage, shared by every face of the shell at this pixel.
const LOD_PROXY_LAYER_BIAS: i32 = -1073741824;
fn lod_proxy(layer: i32) -> bool { return layer < LOD_PROXY_LAYER_BIAS; }
fn source_layer(layer: i32) -> i32 {
    return select(layer, layer - LOD_PROXY_LAYER_BIAS, lod_proxy(layer));
}
fn instance_byte(flags: u32) -> u32 { return (flags >> 16u) & 255u; }

// Nested 16x16 ordered coverage. The mask has no frame or triangle seed:
// rays through successive faces remove the same pixels and a parked camera
// does not sparkle. Full coverage retains every pixel, including rank 255.
fn bayer_digit(x: u32, y: u32, bit: u32) -> u32 {
    return ((((x ^ y) >> bit) & 1u) << 1u) | ((y >> bit) & 1u);
}
fn lod_proxy_discards(pixel: vec2<f32>, coverage: u32) -> bool {
    if coverage == 255u { return false; }
    let p = vec2<u32>(pixel);
    let rank = bayer_digit(p.x,p.y,0u)*64u + bayer_digit(p.x,p.y,1u)*16u
        + bayer_digit(p.x,p.y,2u)*4u + bayer_digit(p.x,p.y,3u);
    return rank >= coverage;
}
