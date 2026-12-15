// Match wind.rs. Use the fixed planting and joint, never a moving pivot.
// Nearby copies of a mesh still feel the same gust but resonate differently.
fn branch_seed(planting: vec2<f32>, phase: f32) -> u32 {
    let cell = bitcast<vec2<u32>>(vec2<i32>(floor(planting * 4.0 + 0.5)));
    let key = bitcast<u32>(phase) ^ (cell.x * 0x9e3779b9u) ^ (cell.y * 0x85ebca6bu);
    let h = (key ^ (key >> 16u)) * 0x7feb352du;
    return h ^ (h >> 15u);
}

fn branch_angle(reach: f32, max_angle: f32, phase: f32, local: f32, strength: f32, planting: vec2<f32>) -> f32 {
    // Two rates per joint. Leave room for variation at both ends of the
    // length range. Integer cycles keep the 120 second loop seamless.
    let flex = clamp(max_angle / 0.6, 0.0, 1.0);
    let band = u32(clamp(floor((18.0 + 48.0 * flex) / sqrt(max(reach, 0.10)) + 0.5), 12.0, 60.0));
    let seed = branch_seed(planting, phase);
    let fast = (band * (17u + (seed & 15u)) + 10u) / 20u;
    let slow = 7u + (fast - 8u) * (4u + ((seed >> 4u) & 7u)) / 16u;
    let offset = vec2<f32>(vec2<u32>(seed >> 8u, seed >> 20u) & vec2<u32>(4095u)) * (6.28318530718 / 4096.0);
    let response = 0.62 * sin(f32(fast) * local + offset.x) + 0.38 * sin(f32(slow) * local + offset.y);
    // A moderate breeze gains about 50% more travel. This curve increases
    // monotonically from zero to one, keeping the cooked full-wind bounds.
    let drive = strength * (1.0 + 0.75 * (1.0 - strength));
    return max_angle * drive * response;
}
