// Tags cross into finish.wgsl in the HDR alpha channel. The foreground
// carries a two-bit pulp pattern, fixed to the cut in world space.
fn game_lighting(s: LightingSample) -> StyledLight {
    if s.kind >= 89 && s.kind <= 112 {
        let sky = s.kind >= 101 && s.kind <= 106;
        let layer = select(11u, 12u, s.kind >= 95);
        return StyledLight(s.radiance, select(layer, 10u, sky));
    }
    if s.kind >= 77 && s.kind <= 82 {
        return StyledLight(s.radiance, select(8u, 9u, s.position.z < 0.13));
    }
    if s.kind >= 83 && s.kind <= 88 && s.position.z < 0.13 {
        return StyledLight(s.radiance, 9u);
    }
    if s.kind >= 7 && s.kind <= 12 {
        // A ribbon's two dyed faces already describe its edge at screen size.
        return StyledLight(s.radiance, 1u);
    }
    if s.kind >= 1 && s.kind <= 6 {
        if abs(s.position.z - 0.5) < 0.002 && s.normal.z > 0.9 {
            let at = vec2<u32>(vec2<i32>(floor(s.position.xy * vec2<f32>(17.0, 27.0))));
            var h = (at.x * 1597334677u) ^ (at.y * 3812015801u);
            h ^= h >> 16u;
            return StyledLight(s.radiance, 4u + (h & 3u));
        }
        return StyledLight(s.radiance, 2u);
    }

    // Ordinary skinned faces, hands and feet share the diffuse ink response
    // of the folded meshes. Use the incident light from the scene (including
    // lamps and moonlight), with the hue of pigmented stock at every angle.
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let ink = mix(s.albedo, vec3<f32>(0.74, 0.60, 0.43), 0.022);
    let incident = dot(s.radiance, luma) / max(0.035, dot(ink, luma));
    // Front fill on unlit folded actors and tools. Keep their dyed paper
    // readable outside the lamp radius at night (EV 5). Daylight dominates
    // this small minimum, and bright warning marks retain their own signal.
    let fill = select(0.0, 17.0, s.kind == 75 || s.kind == 76);
    let diffuse = clamp(incident, fill, 1.15 * max(s.sun_lux, 25.0) + 60.0);
    let key = dot(s.normal, normalize(vec3<f32>(-0.65, 0.75, 0.85)));
    let fold = smoothstep(-0.15, 0.6, key);
    let bounce = mix(vec3<f32>(0.82, 0.79, 0.82), vec3<f32>(1.10, 1.04, 0.94), fold);
    // On a thin effect the puppet's one-pixel pulp rim can occupy most
    // of the silhouette. The geometry supplies the lighter reverse.
    return StyledLight(ink * diffuse * bounce, select(3u, 1u, s.kind == 76));
}
