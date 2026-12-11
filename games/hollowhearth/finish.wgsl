// Stock seen edge-on takes the colour of the unprinted pulp. All values
// are linear HDR so a torn edge responds to the same light as its sheet.
fn bare_pulp(ink: vec3<f32>) -> vec3<f32> {
    let light = max(ink.r, max(ink.g, ink.b));
    return vec3<f32>(1.60, 1.37, 1.04) * light;
}

fn game_finish(pixel: vec2<i32>, center: FinishSample) -> vec3<f32> {
    let step = i32(clamp(round(f32(textureDimensions(scene_color).y) / 720.0), 1.0, 3.0));
    if center.tag >= 4u {
        // Slightly different widths around the silhouette break up a
        // straight computer outline. The tags travel with the terrain.
        let reach = step * (1 + i32(center.tag >= 6u));
        let around = array(vec2<i32>(-1, 0), vec2<i32>(0, -1), vec2<i32>(1, 0), vec2<i32>(0, 1));
        for (var i = 0u; i < 4u; i++) {
            let tap = scene_sample(pixel + reach * around[i]);
            if tap.tag < 4u && tap.depth < center.depth {
                return mix(center.color, bare_pulp(center.color), 0.57 + 0.10 * f32(center.tag - 4u));
            }
        }
    } else if center.tag == 2u {
        // Fibres from the near side occasionally cross one pixel of the
        // opening. The wider, offset shadow separates the two sheets.
        let fringe = scene_sample(pixel - vec2<i32>(step, 0));
        if fringe.tag == 7u && fringe.depth > center.depth {
            return mix(center.color, bare_pulp(fringe.color), 0.63);
        }
        let near = scene_sample(pixel - step * vec2<i32>(1, 2));
        let far = scene_sample(pixel - step * vec2<i32>(3, 5));
        let contact = near.tag >= 3u && near.depth > center.depth;
        let penumbra = far.tag >= 3u && far.depth > center.depth;
        return center.color * (1.0 - select(0.0, 0.25, contact) - select(0.0, 0.13, penumbra));
    } else if center.tag == 3u {
        // Rim of the small folded puppets and cutout effects.
        let rim = scene_sample(pixel - vec2<i32>(step, step));
        if rim.tag != 3u && rim.depth < center.depth {
            return mix(center.color, bare_pulp(center.color), 0.38);
        }
    }
    return center.color;
}
