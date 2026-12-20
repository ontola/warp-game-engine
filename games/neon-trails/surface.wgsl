// Neon Trails' own surfaces (warp: an entity with `surface = N` uses kind N).
//
// Kind 0, space: one big plane far below the arena with a slow nebula,
// three depths of stars and a ringed planet. Kind 1, the deck: dark glass,
// the same space seen through it, dimmed so the trails stay easy to read.
//
// Edit this file while the game runs: it recompiles on the next frame, and
// a version that does not compile keeps the last good one running.

struct SurfaceIn {
    // Which of the game's surfaces, from Material::layer.
    kind: u32,
    // The instance (index into the scene's instances).
    instance: u32,
    // World position, and object-space (rest pose) position.
    p: vec3<f32>,
    local: vec3<f32>,
    // Shading normal (world), and the direction from the eye to the point.
    n: vec3<f32>,
    dir: vec3<f32>,
    // Barycentrics and each corner's raw uv, so a game can pack per-vertex
    // data (such as vertex colours) into uvs and blend it itself.
    bary: vec3<f32>,
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    uv2: vec2<f32>,
    // World-space footprint of one pixel (ray differentials).
    dx: vec3<f32>,
    dy: vec3<f32>,
    // Material tint, roughness, metalness and scale.
    tint: vec3<f32>,
    rough: f32,
    metal: f32,
    scale: f32,
    // Seconds (Lighting::time).
    time: f32,
};

struct SurfaceOut {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    rough: f32,
    metal: f32,
    // Radiance in nits for white, scaled like EMISSIVE.
    emission: vec3<f32>,
};

// The space plane's height (main.luau's SPACE_Y) and how much the deck lets through.
const SP_Y: f32 = -60.0;
const SP_GLASS: f32 = 0.45;
const SP_PLANET: vec2<f32> = vec2<f32>(46.0, -62.0);
const SP_PLANET_R: f32 = 15.0;

// Gradient noise, 0..1: the library's value noise shows its square cells
// once it is bent by itself.
fn sp_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = dot(warp_h22(i) * 2.0 - 1.0, f);
    let b = dot(warp_h22(i + vec2<f32>(1.0, 0.0)) * 2.0 - 1.0, f - vec2<f32>(1.0, 0.0));
    let c = dot(warp_h22(i + vec2<f32>(0.0, 1.0)) * 2.0 - 1.0, f - vec2<f32>(0.0, 1.0));
    let d = dot(warp_h22(i + vec2<f32>(1.0, 1.0)) * 2.0 - 1.0, f - vec2<f32>(1.0, 1.0));
    return 0.5 + 0.75 * mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Five octaves, each turned a little (two on phones).
fn sp_fbm(p0: vec2<f32>) -> f32 {
    var p = p0 + 37.0;
    var a = 0.5;
    var v = 0.0;
    let octaves = select(5, 2, SURFACE_LOW_DETAIL);
    for (var i = 0; i < octaves; i++) {
        v += a * sp_noise(p);
        p = mat2x2<f32>(1.6, 1.2, -1.2, 1.6) * p + 11.3;
        a *= 0.5;
    }
    return v / select(0.96875, 0.75, SURFACE_LOW_DETAIL);
}

// One layer of stars: a few cells hold one, each with its own size, tint
// and twinkle. Never smaller than a pixel, so they do not flicker.
fn sp_stars(p: vec2<f32>, cell: f32, share: f32, size: f32, fw: f32, t: f32) -> vec3<f32> {
    let q = p / cell;
    let c = floor(q);
    let h = warp_h23(c);
    if h.x > share { return vec3<f32>(0.0); }
    let k = warp_h23(c + 31.7);
    let d = length((fract(q) - 0.2 - 0.6 * k.xy) * cell);
    let want = size * (0.4 + h.y * h.y);
    let r = max(want, fw * 0.8);
    let core = exp(-d * d / (r * r)) * min(1.0, want * want / (r * r) * 2.0);
    let tint = mix(vec3<f32>(1.0, 0.72, 0.5), vec3<f32>(0.6, 0.78, 1.0), h.z);
    return tint * core * (0.75 + 0.25 * sin(t * (0.5 + 2.0 * k.z) + 40.0 * k.x));
}

fn sp_space(q: vec2<f32>, fw: f32, t: f32) -> vec3<f32> {
    // The nebula: noise bent by noise, two colours and dark lanes.
    let p = q / 46.0 + vec2<f32>(t * 0.0025, t * 0.0012);
    let w = vec2<f32>(sp_fbm(p + 3.1), sp_fbm(p + vec2<f32>(8.7, 2.4)));
    let n = sp_fbm(p * 1.3 + 2.4 * w + vec2<f32>(0.0, t * 0.003));
    let lanes = sp_fbm(p * 2.6 + 1.7 * w + 19.0);
    let cloud = smoothstep(0.36, 0.78, n) * (1.0 - 0.75 * smoothstep(0.48, 0.72, lanes));
    var c = vec3<f32>(0.010, 0.012, 0.035);
    c += cloud * mix(vec3<f32>(0.10, 0.16, 0.75), vec3<f32>(0.85, 0.10, 0.60), smoothstep(0.35, 0.65, w.x));
    c += pow(cloud, 3.0) * vec3<f32>(0.30, 0.55, 0.70);
    c += sp_stars(q, 2.2, 0.35, 0.07, fw, t) * 1.2;
    c += sp_stars(q + 17.0, 6.0, 0.35, 0.16, fw, t) * 2.5;
    c += sp_stars(q + 53.0, 19.0, 0.30, 0.34, fw, t) * 5.0;

    // The planet, lit from the upper left, with bands and a tilted ring.
    let o = (q - SP_PLANET) / SP_PLANET_R;
    let r2 = dot(o, o);
    let tilt = mat2x2<f32>(0.90, 0.43, -0.43, 0.90);
    let e = (tilt * o) * vec2<f32>(1.0, 3.6);
    let er = length(e);
    let aa = fw / SP_PLANET_R;
    let ring = smoothstep(1.35, 1.35 + 2.0 * aa, er) * (1.0 - smoothstep(2.15 - 2.0 * aa, 2.15, er))
        * (0.35 + 0.65 * warp_noise(vec2<f32>(er * 16.0, 4.0)));
    if r2 < 1.0 {
        let nrm = vec3<f32>(o, sqrt(1.0 - r2));
        let sun = max(dot(nrm, normalize(vec3<f32>(-0.65, -0.45, 0.45))), 0.0);
        let v = (tilt * o).y;
        let band = warp_noise(vec2<f32>(v * 9.0 + 0.5 * warp_noise(o * 5.0 + t * 0.01), 2.0));
        let body = mix(vec3<f32>(0.16, 0.30, 0.85), vec3<f32>(0.70, 0.35, 0.95), band);
        let rim = pow(1.0 - nrm.z, 3.0) * vec3<f32>(0.25, 0.65, 1.0) * (0.15 + sun);
        let edge = smoothstep(0.0, 4.0 * aa, 1.0 - sqrt(r2));
        c = mix(c, body * (0.03 + sun) + rim, edge);
    } else {
        c += exp(-(sqrt(r2) - 1.0) * 5.0) * vec3<f32>(0.05, 0.14, 0.35);
    }
    // The ring's near half passes in front of the planet.
    if r2 >= 1.0 || e.y > 0.0 { c = mix(c, vec3<f32>(0.55, 0.60, 0.95), ring * 0.8); }
    return c;
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    if s.kind == 0u {
        let fw = max(length(s.dx), length(s.dy));
        return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, sp_space(s.p.xz, fw, s.time) * s.scale);
    }
    if s.kind == 1u && s.n.y > 0.5 {
        // On through the glass to the space plane.
        let far = (SP_Y - s.p.y) / min(s.dir.y, -0.05);
        let q = s.p + s.dir * far;
        let eye = 32.0 - s.p.y;
        let fw = max(length(s.dx), length(s.dy)) * (32.0 - SP_Y) / eye;
        return SurfaceOut(s.tint, s.n, s.rough, s.metal, sp_space(q.xz, fw, s.time) * s.scale * SP_GLASS);
    }
    return SurfaceOut(s.tint, s.n, s.rough, s.metal, vec3<f32>(0.0));
}
