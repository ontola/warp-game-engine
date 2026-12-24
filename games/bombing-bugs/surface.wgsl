// Bombing Bugs' clay. Everything is soft matte clay with a fine world-space
// grain (the Godot game's earth_material), so flat procedural surfaces never
// look like plastic.
//
//  1 baked   garden meshes from lib/clay: every vertex carries its colour in
//            uv.x (8-bit r, g, b packed into one number) and its grain in uv.y;
//            corners are blended by the barycentrics.
//  2 entity  bugs, bombs and pickups made of spheres and capsules: the
//            entity's own colour with the same grain.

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

// One corner's packed colour and grain (engine: surface_corner blends them).
fn game_corner(kind: u32, uv: vec2<f32>) -> SurfaceCorner {
    let o = vec4<f32>(0.0);
    return SurfaceCorner(vec4<f32>(bb_unpack(uv.x), uv.y), o, o, o);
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
        let k = surface_corner(s).a;
        let col = k.rgb;
        let grain = k.w;
        let g = bb_grain(s.p, fw);
        return SurfaceOut(col * (1.0 + (g - 0.5) * grain * 3.0), n, 0.94, 0.0, vec3<f32>(0.0));
    }
    if s.kind == 2u {
        let g = bb_grain(s.p, fw);
        return SurfaceOut(s.tint * (1.0 + (g - 0.5) * 0.3), n, s.rough, s.metal, vec3<f32>(0.0));
    }
    return SurfaceOut(s.tint, n, s.rough, s.metal, vec3<f32>(0.0));
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
