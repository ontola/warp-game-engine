// The low 18 bits encode the travelling gust's 120 s phase. The remaining
// six encode its strength. Only card trees and live leaf templates carry a
// negative pulse. Zero is still air and positive words address stand batches.
fn leaf_angle(pulse: f32, seed: f32, reach: f32) -> f32 {
    if pulse >= 0.0 { return 0.0; }
    let bits = u32(-pulse);
    let t = f32(bits & 262143u) * (6.28318530718 / 262144.0);
    let offset = seed * 6.28318530718;
    // Two modes at 4.36 and 7.79 Hz. Longer blades favour the slower one.
    // Mixing whole harmonics keeps even interpolated lengths continuous at wrap.
    let slow = sin(t * 523.0 + offset);
    let quick = sin(t * 935.0 - offset);
    return f32(bits >> 18u) * (0.36 / 63.0) * mix(quick, slow, smoothstep(0.18, 0.90, reach));
}

// The baker stores each visible blade's radius from its own attachment in
// atlas coordinates, physical length and phase. A twig has zero length.
// Inverse-rotate the lookup, so the blade's root cannot slide. Return the
// angle too for the change in reflected light. This never bends a whole quad.
fn leaf_lookup(pulse: f32, tag: u32, blade: vec4<f32>) -> vec3<f32> {
    if pulse >= 0.0 || tag == 0u || blade.b < 0.05 { return vec3<f32>(0.0); }
    let r = (blade.rg - vec2<f32>(128.0 / 255.0)) / 16.0;
    let a = leaf_angle(pulse, blade.a + f32(tag) / 255.0, blade.b);
    // Second order rotation at small angles. Limit the excursion to the
    // dilated edge of this blade rather than fetching from a neighbouring tile.
    let delta = a * (vec2<f32>(r.y, -r.x) - 0.5 * a * r);
    return vec3<f32>(clamp(delta, vec2<f32>(-0.0038), vec2<f32>(0.0038)), a);
}

// The companion occupies the otherwise flat normal layer. In particular
// never interpret a blade's RG as a tangent-space normal on a still day.
fn has_leaf_map(flags: u32, layer: i32, scale: f32) -> bool {
    return (flags & 512u) != 0u && layer >= 0 && scale == -1.0;
}
fn leaf_sample(atlas: texture_2d_array<f32>, filter_sampler: sampler, layer: i32, uv: vec2<f32>,
               resident: f32, pulse: f32, tag: u32) -> vec3<f32> {
    if pulse >= 0.0 || tag == 0u || resident > 0.0 { return vec3<f32>(0.0); }
    return leaf_lookup(pulse, tag, textureSampleLevel(atlas, filter_sampler, uv, layer, 0.0));
}

// Live tree sprays have geometry for each blade. A marked blade carries
// its pivot and length in two unused UV mantissas (live_blades.rs).
const LIVE_BLADE_CLUSTER: u32 = 2u;
fn live_leaf_uv(uv: vec2<f32>) -> bool {
    return all(uv >= vec2<f32>(8.0)) && all(uv < vec2<f32>(16.0));
}
fn live_leaf_pose(uv: vec2<f32>, pulse: f32, origin: vec2<f32>) -> vec4<f32> {
    let code = bitcast<vec2<u32>>(uv) & vec2<u32>(0x7fffffu);
    let z = (code.x & 1023u) | (((code.y >> 7u) & 7u) << 10u);
    let pivot = (vec3<f32>(vec3<u32>(code.x >> 10u, code.y >> 10u, z)) - vec3<f32>(4096.0)) / 2048.0;
    let reach = f32(code.y & 127u) / 127.0;
    let seed = fract(dot(pivot, vec3<f32>(31.7, 17.3, 43.1)) + dot(origin, vec2<f32>(0.31, -0.17)));
    return vec4<f32>(pivot, leaf_angle(pulse, seed, reach));
}
// Rotate in the spray frame. The half-angle form preserves length and
// reversing the sign gives the inverse used by motion reprojection.
fn live_leaf_turn(p: vec3<f32>, angle: f32) -> vec3<f32> {
    let t = 0.5 * angle;
    let xy = ((1.0 - t*t) * p.xy + angle * vec2<f32>(-p.y, p.x)) / (1.0 + t*t);
    return vec3<f32>(xy, p.z);
}
fn live_leaf_point(p: vec3<f32>, pose: vec4<f32>) -> vec3<f32> {
    if pose.w == 0.0 { return p; }
    return pose.xyz + live_leaf_turn(p - pose.xyz, pose.w);
}
