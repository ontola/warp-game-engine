// A narrow lip of lighter pulp on the cut, and a short offset shadow on
// the sheet behind it. The material shader supplies the world-space grain.
fn game_finish(pixel: vec2<i32>, center: FinishSample) -> vec3<f32> {
    if center.tag == 1u {
        let around = array(vec2<i32>(-1, 0), vec2<i32>(0, -1), vec2<i32>(1, 0), vec2<i32>(0, 1));
        for (var i = 0u; i < 4u; i++) {
            let tap = scene_sample(pixel + around[i]);
            // Reversed Z. Exclude actors in front of the sheet and seams
            // between chunks or materials sharing the same front plane.
            if tap.tag != 1u && tap.depth < center.depth {
                let pulp = max(center.color.r, max(center.color.g, center.color.b));
                return mix(center.color, pulp * vec3<f32>(1.35, 1.18, 0.94), 0.62);
            }
        }
    } else if center.tag == 2u {
        let near = scene_sample(pixel - vec2<i32>(1, 1));
        let far = scene_sample(pixel - vec2<i32>(3, 3));
        let contact = near.tag == 1u && near.depth > center.depth;
        let penumbra = far.tag == 1u && far.depth > center.depth;
        return center.color * (1.0 - select(0.0, 0.19, contact) - select(0.0, 0.12, penumbra));
    }
    return center.color;
}
