// Shared open water for game surfaces: lakes, ponds, a calm sea seen from
// the shore. Pure functions on every tier, like surface_lib.wgsl (put in
// front of the game's source by shaders.rs with_glow; names warp_water_*).
// The look follows terrain water (terrain_surface.wgsl water_waves and
// water_body): wind waves of three lengths, light refracted down to the
// bed and absorbed red first (Beer-Lambert), caustics in the shallows and
// foam where the water thins out at the shore. The reflection itself is
// the renderer's specular: keep `rough` low so it traces the scene.
//
// Phones (SURFACE_LOW_DETAIL): two swells and two ripple trains, no
// caustics, a straight path to the bed. About a tenth of the work.
//
// `p` world metres, `dir` the view ray (camera to point), `fw` the pixel
// footprint in metres, `depth` metres of water over the bed (<= 0 dry),
// `bed` the bed colour, `deep` the colour of deep water.

struct WarpWater {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    rough: f32,
    foam: f32,
};

// Gradient noise with its derivatives (value, d/dx, d/dz), as fs_noised.
fn warp_water_noised(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let ga = warp_water_grad(i);
    let gb = warp_water_grad(i + vec2<f32>(1.0, 0.0));
    let gc = warp_water_grad(i + vec2<f32>(0.0, 1.0));
    let gd = warp_water_grad(i + vec2<f32>(1.0, 1.0));
    let va = dot(ga, f);
    let vb = dot(gb, f - vec2<f32>(1.0, 0.0));
    let vc = dot(gc, f - vec2<f32>(0.0, 1.0));
    let vd = dot(gd, f - vec2<f32>(1.0, 1.0));
    let k = va - vb - vc + vd;
    let v = va + u.x * (vb - va) + u.y * (vc - va) + u.x * u.y * k;
    let g = ga + u.x * (gb - ga) + u.y * (gc - ga) + u.x * u.y * (ga - gb - gc + gd)
        + du * vec2<f32>(u.y * k + vb - va, u.x * k + vc - va);
    return vec3<f32>(v, g);
}

fn warp_water_grad(i: vec2<f32>) -> vec2<f32> {
    var q = fract(vec3<f32>(i.x, i.y, i.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    let h = fract((q.xx + q.yz) * q.zy);
    return h * 2.0 - 1.0;
}

// Surface slope (xy) of wind waves, short waves faded by the footprint.
fn warp_water_slope(p: vec2<f32>, time: f32, fw: f32) -> vec2<f32> {
    let wind = vec2<f32>(0.8, 0.6);
    let side = vec2<f32>(-0.6, 0.8);
    let q = vec2<f32>(dot(p, wind), dot(p, side));
    let broad = 1.0 - smoothstep(0.12, 0.65, fw);
    let mid = 1.0 - smoothstep(0.035, 0.16, fw);
    // Long swell rolls across the whole lake, even from afar.
    let cross = vec2<f32>(0.53, -0.85);
    let a = q.x * 0.21 - time * 0.9;
    let b = dot(p, cross) * 0.13 - time * 0.62;
    var slope = 0.022 * cos(a) * wind + 0.014 * cos(b) * cross;
    if SURFACE_LOW_DETAIL {
        // Two crossing ripple trains: enough for the sun to glint.
        let r1 = cos(dot(p, vec2<f32>(0.9, 1.3)) - time * 1.9) * broad;
        let r2 = cos(dot(p, vec2<f32>(-1.6, 0.7)) - time * 2.3) * mid;
        return slope + vec2<f32>(0.9, 1.3) * (0.018 * r1) + vec2<f32>(-1.6, 0.7) * (0.009 * r2);
    }
    let gust = warp_water_noised(q * 0.074 - time * vec2<f32>(0.14, 0.018)).x;
    let swell = warp_water_noised(q * vec2<f32>(0.55, 0.25) - time * vec2<f32>(0.81, 0.05));
    let chop = warp_water_noised(q * vec2<f32>(2.9, 0.95) + swell.x * 0.63 - time * vec2<f32>(2.1, -0.14));
    let fine = 1.0 - smoothstep(0.009, 0.044, fw);
    var dw = swell.yz * (0.036 * broad) + chop.yz * (0.046 * mid);
    if fine > 0.0 {
        let small = warp_water_noised(q * vec2<f32>(8.8, 4.4) + chop.x * 0.8 - time * vec2<f32>(3.4, 0.51));
        dw += small.yz * (0.031 * fine);
    }
    dw *= 0.87 + gust;
    slope += wind * dw.x + side * (0.46 * dw.y);
    return slope;
}

fn warp_water(p: vec3<f32>, dir: vec3<f32>, sun: vec3<f32>, time: f32, fw: f32, depth: f32, bed: vec3<f32>, deep: vec3<f32>) -> WarpWater {
    // Waves calm where the water is only centimetres deep.
    let calm = smoothstep(0.0, 0.6, depth);
    var tilt = warp_water_slope(p.xz, time, fw) * (0.25 + 0.75 * calm);
    // The slope of waves too fine for the pixel (faded out above).
    let lost = vec3<f32>(smoothstep(0.12, 0.65, fw), smoothstep(0.035, 0.16, fw), smoothstep(0.009, 0.044, fw))
        * vec3<f32>(0.036, 0.046, 0.031) * 1.6;
    {
        // Glitter (one hash, on phones too): give each patch about a pixel across one facet of those
        // unresolved waves, re-dealt several times a second. Facets that face
        // the sun flash in the renderer's own (shadowed) sun highlight, so
        // the sun's path sparkles instead of glowing as one smooth blob.
        // Only where the sun's mirror image lies: elsewhere the facets would
        // only scatter the sky and the scene into noise.
        let calm_n = normalize(vec3<f32>(-tilt.x, 1.0, -tilt.y));
        let toward = smoothstep(0.82, 0.97, dot(reflect(dir, calm_n), sun));
        let grain = max(fw * 2.0, 0.04);
        let cell = floor(p.xz / grain);
        let beat = floor(time * 7.0 + 7.0 * fract(cell.x * 0.37 + cell.y * 0.61));
        let facet = warp_water_grad(cell + vec2<f32>(beat * 7.13, beat * 3.71));
        tilt += facet * (0.55 * length(lost)) * calm * toward;
    }
    let n = normalize(vec3<f32>(-tilt.x, 1.0, -tilt.y));
    let eta = 1.0 / 1.333;
    let cos_i = clamp(dot(n, -dir), 0.02, 1.0);
    let t = refract(dir, n, eta);
    let cos_t = max(-t.y, 0.05);
    let cos_l = sqrt(max(1.0 - eta * eta * (1.0 - clamp(sun.y, 0.0, 1.0) * clamp(sun.y, 0.0, 1.0)), 0.0));
    let d = max(depth, 0.0);
    // Down along the view and the sunlight's way down to the bed.
    let path = d * (1.0 / cos_t + 1.0 / max(cos_l, 0.2));
    let tr = exp(-vec3<f32>(0.98, 0.56, 0.52) * path);
    var lit_bed = bed;
    if !SURFACE_LOW_DETAIL {
        // Caustics where the refracted ray lands, only in clear shallows
        // and while a pixel covers less than a ripple.
        let land = p.xz + t.xz / cos_t * d;
        let near = (1.0 - smoothstep(0.02, 0.08, fw)) * (1.0 - smoothstep(0.4, 2.0, d)) * smoothstep(0.0, 0.08, sun.y);
        if near > 0.0 {
            let a = warp_water_noised(land * 2.3 + vec2<f32>(time * 0.41, time * 0.23)).x;
            let b = warp_water_noised(land * 2.9 - vec2<f32>(time * 0.19, time * 0.37) + 13.0).x;
            lit_bed *= 1.0 + near * 0.8 * (1.0 - smoothstep(0.0, 0.07, abs(a - b)) - 0.3);
        }
    }
    let fresnel = 0.02 + 0.98 * pow(1.0 - cos_i, 5.0);
    var albedo = (lit_bed * tr + deep * (1.0 - tr)) * (1.0 - fresnel);
    // A thin line of foam where the lake laps the shore.
    let lap = 0.5 + 0.5 * sin(time * 1.3 + dot(p.xz, vec2<f32>(0.37, 0.29)));
    // From afar the line widens to what a pixel covers, so it stays seen.
    let reach = 0.22 + 0.1 * lap + 0.08 * min(fw, 2.0);
    let foam = (smoothstep(0.0, 0.05, d) * (1.0 - smoothstep(0.05, reach, d))) * 0.7;
    albedo = mix(albedo, vec3<f32>(0.62, 0.68, 0.66), foam);
    // The low tier reflects only the blurred sky (no scene): a mirror there
    // turns the whole lake into milky sky. A satin finish keeps the water's
    // own colour and a broad sun glint.
    // The facets above carry most of that slope; the rest widens the glint.
    let smooth_rough = select(sqrt(0.0009 + 0.25 * dot(lost, lost)), 0.2, SURFACE_LOW_DETAIL);
    return WarpWater(albedo, n, mix(smooth_rough, 0.6, foam), foam);
}
