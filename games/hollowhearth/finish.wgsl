// Stock seen edge-on takes the colour of the unprinted pulp. All values
// are linear HDR so a torn edge responds to the same light as its sheet.
fn bare_pulp(ink: vec3<f32>) -> vec3<f32> {
    let light = max(ink.r, max(ink.g, ink.b));
    return vec3<f32>(1.60, 1.37, 1.04) * light;
}

fn game_finish(pixel: vec2<i32>, center: FinishSample) -> vec3<f32> {
    let step = i32(clamp(round(f32(textureDimensions(scene_color).y) / 720.0), 1.0, 3.0));
    if center.tag == 8u || center.tag == 9u {
        // Compare both sides of the receiving sheet. A continuous slope
        // has the same depth step twice, while a lifted lip breaks that slope.
        let offset = step * vec2<i32>(1, 2);
        let caster = scene_sample(pixel - offset);
        let below = scene_sample(pixel + offset);
        let slope = select(0.0, center.depth - below.depth, below.tag == center.tag);
        let bias = center.depth * 0.00055;
        let raised = max(0.0, caster.depth - center.depth - max(0.0, slope));
        let shade = select(0.0, smoothstep(bias, 3.0*bias, raised), caster.tag == center.tag);
        return center.color * (1.0 - select(0.31, 0.10, center.tag == 9u)*shade);
    }
    if center.tag >= 10u {
        // A top-left work light casts short, stepped shadows behind the
        // independently hinged leaves, the strings and the painted scenery.
        let near = scene_sample(pixel - step * vec2<i32>(2, 3));
        let far = scene_sample(pixel - step * vec2<i32>(5, 8));
        let bias = center.depth * 0.00072;
        let contact = smoothstep(bias, 3.2*bias, near.depth-center.depth);
        let penumbra = smoothstep(4.0*bias, 9.0*bias, far.depth-center.depth);
        var color = center.color * (1.0 - 0.26*contact - 0.14*penumbra);
        // Dark ink around the profile only. Small internal depth steps
        // between a paper eyelid, its backing and a rivet stay crisp.
        if center.tag == 12u {
            let outer = scene_sample(pixel + step * vec2<i32>(2, 1));
            if outer.tag != 12u && outer.depth < center.depth { color *= 0.44; }
        }
        if center.tag != 10u {
            let rim = scene_sample(pixel - step * vec2<i32>(1, 1));
            if rim.depth < center.depth - 3.0*bias && rim.tag != center.tag {
                color = mix(color, bare_pulp(color), 0.38);
            }
        }
        return color;
    }
    if center.tag >= 4u {
        // Slightly different widths around the silhouette break up a
        // straight computer outline. The tags travel with the terrain.
        let reach = step * (1 + i32(center.tag >= 6u));
        let around = array(vec2<i32>(-1, 0), vec2<i32>(0, -1), vec2<i32>(1, 0), vec2<i32>(0, 1));
        for (var i = 0u; i < 4u; i++) {
            let tap = scene_sample(pixel + reach * around[i]);
            if (tap.tag < 4u || tap.tag >= 8u) && tap.depth < center.depth {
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
        let near_ink = select(0.25, 0.08, near.tag == 9u);
        let far_ink = select(0.13, 0.04, far.tag == 9u);
        return center.color * (1.0 - select(0.0, near_ink, contact) - select(0.0, far_ink, penumbra));
    } else if center.tag == 3u {
        // Rim of the small folded puppets and cutout effects.
        let rim = scene_sample(pixel - vec2<i32>(step, step));
        if rim.tag != 3u && rim.depth < center.depth {
            return mix(center.color, bare_pulp(center.color), 0.38);
        }
    }
    return center.color;
}
