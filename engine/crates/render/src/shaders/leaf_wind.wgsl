// The low 18 bits encode the travelling gust's 120 s phase. The remaining
// six encode its strength. Only card trees and live leaf templates carry a
// negative pulse. Zero is still air and positive words address stand batches.
// Swing and roll about an individual blade's attachment. The short and
// long modes are a quarter turn apart from their own twist. Interpolate
// their rates by blade length, keeping the same energy in mid-sized leaves.
fn blade_angles(pulse: f32, seed: f32, reach: f32) -> vec2<f32> {
    if pulse >= 0.0 { return vec2<f32>(0.0); }
    let bits = u32(-pulse);
    let t = f32(bits & 262143u) * (6.28318530718 / 262144.0);
    let offset = seed * 6.28318530718;
    let phase = vec2<f32>(521.0 * t - offset, 307.0 * t + offset);
    let mix_slow = smoothstep(0.18, 0.90, reach);
    let weights = normalize(vec2<f32>(1.0 - mix_slow, mix_slow));
    // A soft blade catches a breeze well before the trunk bends. Keep the
    // response continuous at rest and cap the live geometry's travel.
    let drive = f32(bits >> 18u) / 63.0;
    let gain = drive * (0.66 - 0.22 * drive);
    let turn = vec2<f32>(dot(weights, sin(phase)), dot(weights, cos(phase)));
    return clamp(gain * turn, vec2<f32>(-0.44), vec2<f32>(0.44));
}

// Rotate the mask about the projected base, keeping the radius invariant.
// Limit the angle for a long lever BEFORE rotating, so the displaced
// lookup stays within the four-texel rim even in a strong gust.
fn leaf_lookup(pulse: f32, tag: u32, blade: vec4<f32>) -> vec4<f32> {
    if pulse >= 0.0 || tag == 0u || blade.b < 0.05 { return vec4<f32>(0.0); }
    let r = (blade.rg - vec2<f32>(128.0 / 255.0)) / 16.0;
    let turns = blade_angles(pulse, blade.a + f32(tag) / 255.0, blade.b);
    let limit = 0.0075 * inverseSqrt(max(dot(r, r), 1e-8));
    let swing = clamp(turns.x, -limit, limit);
    let h = 0.5 * swing;
    let delta = (vec2<f32>(r.y, -r.x) - h * r) * (swing / (1.0 + h*h));
    return vec4<f32>(delta, swing, turns.y);
}

// The companion occupies the otherwise flat normal layer. In particular
// never interpret a blade's RG as a tangent-space normal on a still day.
fn has_leaf_map(flags: u32, layer: i32, scale: f32) -> bool {
    return (flags & 512u) != 0u && layer >= 0 && scale == -1.0;
}
fn leaf_sample(atlas: texture_2d_array<f32>, filter_sampler: sampler, layer: i32, uv: vec2<f32>,
               resident: f32, pulse: f32, tag: u32) -> vec4<f32> {
    if pulse >= 0.0 || tag == 0u || resident > 0.0 { return vec4<f32>(0.0); }
    return leaf_lookup(pulse, tag, textureSampleLevel(atlas, filter_sampler, uv, layer, 0.0));
}

// Live tree sprays have geometry for each blade. A marked blade carries
// its pivot and length in two unused UV mantissas (live_blades.rs).
const LIVE_BLADE_CLUSTER: u32 = 2u;
fn live_leaf_uv(uv: vec2<f32>) -> bool {
    // A negative first coordinate identifies a reshaped broadleaf.
    let packed = vec2<f32>(abs(uv.x), uv.y);
    return all(packed >= vec2<f32>(8.0)) && all(packed < vec2<f32>(16.0));
}
fn live_leaf_pose(uv: vec2<f32>, pulse: f32, origin: vec2<f32>) -> vec4<f32> {
    let code = bitcast<vec2<u32>>(uv) & vec2<u32>(0x7fffffu);
    let z = (code.x & 1023u) | (((code.y >> 7u) & 7u) << 10u);
    let pivot = (vec3<f32>(vec3<u32>(code.x >> 10u, code.y >> 10u, z)) - vec3<f32>(4096.0)) / 2048.0;
    let reach = f32(code.y & 127u) / 127.0;
    let seed = fract(dot(pivot, vec3<f32>(31.7, 17.3, 43.1)) + dot(origin, vec2<f32>(0.31, -0.17)));
    return vec4<f32>(pivot, blade_angles(pulse, seed, reach).x);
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
