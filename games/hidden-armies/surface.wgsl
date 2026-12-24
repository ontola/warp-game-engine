// Hidden Armies: painted clay figurines and a clay table-top, the same clay
// as Bombing Bugs (copied from games/bombing-bugs/surface.wgsl), plus water
// for the two lakes.
//
//  1 baked   garden meshes from lib/clay: every vertex carries its colour in
//            uv.x (8-bit r, g, b packed into one number) and its grain in uv.y;
//            corners are blended by the barycentrics.
//  2 entity  spheres and capsules (effects, markers): the entity's own
//            colour with the same grain.
//  3 water   the lakes: deep blue-green, small moving ripples, glossy.

struct SurfaceIn {
    kind: u32,
    instance: u32,
    p: vec3<f32>,
    local: vec3<f32>,
    n: vec3<f32>,
    dir: vec3<f32>,
    bary: vec3<f32>,
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    uv2: vec2<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    tint: vec3<f32>,
    rough: f32,
    metal: f32,
    scale: f32,
    time: f32,
};

struct SurfaceOut {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    rough: f32,
    metal: f32,
    emission: vec3<f32>,
};

fn bb_unpack(u: f32) -> vec3<f32> {
    let i = u32(max(u, 0.0) + 0.5);
    let c = vec3<f32>(f32(i & 255u), f32((i >> 8u) & 255u), f32((i >> 16u) & 255u)) / 255.0;
    return pow(c, vec3<f32>(2.2));
}

// Fine grain over three scales, faded out where a pixel covers several grains.
fn bb_grain(p: vec3<f32>, fw: f32) -> f32 {
    let kf = warp_fade(1.0 / 65.0, fw);
    let km = warp_fade(1.0 / 17.0, fw);
    let fine = mix(0.5, warp_noise3(p * 65.0), kf);
    let mid = mix(0.5, warp_noise3(p * 17.0), km);
    let coarse = warp_noise3(p * 3.0);
    return mid * 0.45 + fine * 0.35 + coarse * 0.2;
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    let n = normalize(s.n);
    if s.kind == 1u {
        let col = bb_unpack(s.uv0.x) * s.bary.x + bb_unpack(s.uv1.x) * s.bary.y + bb_unpack(s.uv2.x) * s.bary.z;
        let grain = s.uv0.y * s.bary.x + s.uv1.y * s.bary.y + s.uv2.y * s.bary.z;
        let g = bb_grain(s.p, fw);
        return SurfaceOut(col * (1.0 + (g - 0.5) * grain * 3.0), n, 0.94, 0.0, vec3<f32>(0.0));
    }
    if s.kind == 2u {
        let g = bb_grain(s.p, fw);
        return SurfaceOut(s.tint * (1.0 + (g - 0.5) * 0.3), n, s.rough, s.metal, vec3<f32>(0.0));
    }
    if s.kind == 3u {
        let t = s.time;
        let q = s.p.xz * 7.0;
        let e = 0.02;
        let h0 = warp_noise3(vec3<f32>(q, t * 0.6));
        let hx = warp_noise3(vec3<f32>(q + vec2<f32>(e * 7.0, 0.0), t * 0.6));
        let hz = warp_noise3(vec3<f32>(q + vec2<f32>(0.0, e * 7.0), t * 0.6));
        let rn = normalize(vec3<f32>((h0 - hx) * 1.2, 1.0, (h0 - hz) * 1.2));
        let deep = vec3<f32>(0.035, 0.16, 0.20);
        let shallow = vec3<f32>(0.10, 0.36, 0.38);
        let col = mix(deep, shallow, warp_noise3(vec3<f32>(s.p.xz * 1.5, t * 0.1)) * 0.6);
        return SurfaceOut(col, rn, 0.06, 0.0, vec3<f32>(0.0));
    }
    return SurfaceOut(s.tint, n, s.rough, s.metal, vec3<f32>(0.0));
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
