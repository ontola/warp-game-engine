// Downhill Rush's own surfaces. The mountain is flat-shaded low poly: every
// vertex carries its colour in uv.x (8-bit r, g, b packed into one number,
// see lib/lowpoly.module.luau), and the facet normal comes from the pixel's
// footprint on the triangle, so meshes need no normals of their own.
//
//  1 ground  vertex colours blended across each facet, a little grit
//  2 water   streams and tarns: ripples that drift and catch the sky
//  3 props   trees, rocks, roads, gates: one colour per facet; uv.y is the
//            finish (0 matte, 1 glossy ice, 2 glowing marker)
//
// Functions are prefixed dr_ (the file is compiled with the engine's shading
// code).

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

const DR_ROUND: f32 = 0.6;
const DR_SOFT_GRIT: f32 = 1.0;

fn dr_unpack(u: f32) -> vec3<f32> {
    let i = u32(u + 0.5);
    let c = vec3<f32>(f32(i & 255u), f32((i >> 8u) & 255u), f32((i >> 16u) & 255u)) / 255.0;
    // sRGB to linear.
    return pow(c, vec3<f32>(2.2));
}

fn dr_hash(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn dr_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(dr_hash(i), dr_hash(i + vec3<f32>(1.0, 0.0, 0.0)), u.x),
            mix(dr_hash(i + vec3<f32>(0.0, 1.0, 0.0)), dr_hash(i + vec3<f32>(1.0, 1.0, 0.0)), u.x), u.y),
        mix(mix(dr_hash(i + vec3<f32>(0.0, 0.0, 1.0)), dr_hash(i + vec3<f32>(1.0, 0.0, 1.0)), u.x),
            mix(dr_hash(i + vec3<f32>(0.0, 1.0, 1.0)), dr_hash(i + vec3<f32>(1.0, 1.0, 1.0)), u.x), u.y), u.z);
}

// The facet's own normal, towards the eye.
fn dr_facet(s: SurfaceIn) -> vec3<f32> {
    let c = cross(s.dx, s.dy);
    let l = length(c);
    if l < 1e-12 { return s.n; }
    let n = c / l;
    return select(n, -n, dot(n, s.dir) > 0.0);
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    if s.kind == 2u {
        // Water: two sets of ripples sliding over each other.
        let w = s.p.xz;
        let t = s.time;
        let a = dr_noise(vec3<f32>(w * 1.7 + vec2<f32>(t * 0.35, t * 0.22), t * 0.3));
        let b = dr_noise(vec3<f32>(w * 4.1 - vec2<f32>(t * 0.5, t * 0.15), 7.0 + t * 0.45));
        let ripple = a * 0.65 + b * 0.35;
        let deep = vec3<f32>(0.012, 0.11, 0.26);
        let shallow = vec3<f32>(0.06, 0.3, 0.42);
        let glint = smoothstep(0.72, 0.86, ripple);
        let albedo = mix(deep, shallow, ripple) + vec3<f32>(0.5, 0.55, 0.55) * glint;
        let n = normalize(vec3<f32>((a - 0.5) * 0.35, 1.0, (b - 0.5) * 0.35));
        return SurfaceOut(albedo, n, 0.12, 0.0, vec3<f32>(0.0));
    }
    let n = dr_facet(s);
    if s.kind == 1u {
        // Ground. The facets are rounded off towards the slope's own normal.
        let sn = select(s.n, -s.n, dot(s.n, s.dir) > 0.0);
        let ns = normalize(sn);
        // Only where neighbouring facets nearly agree: a ledge or a cliff
        // keeps its edge.
        let crease = smoothstep(0.04, 0.22, 1.0 - dot(n, ns));
        let gn = normalize(mix(n, ns, DR_ROUND * (1.0 - crease)));
        let col = dr_unpack(s.uv0.x) * s.bary.x + dr_unpack(s.uv1.x) * s.bary.y + dr_unpack(s.uv2.x) * s.bary.z;
        // Grit, so speed reads and nothing looks like plastic.
        let fine = mix(dr_hash(floor(s.p * 7.0)), dr_noise(s.p * 9.0) * 0.6 + dr_noise(s.p * 23.0) * 0.4, DR_SOFT_GRIT);
        let coarse = dr_noise(s.p * 1.3);
        let grit = 0.9 + 0.14 * fine + 0.1 * (coarse - 0.5);
        return SurfaceOut(col * grit, gn, 0.95, 0.0, vec3<f32>(0.0));
    }
    let col = dr_unpack(s.uv0.x) * s.bary.x + dr_unpack(s.uv1.x) * s.bary.y + dr_unpack(s.uv2.x) * s.bary.z;
    if s.kind == 3u {
        if s.uv0.y > 1.5 {
            // Markers that must read in any light: they glow in their colour.
            return SurfaceOut(col, n, 0.9, 0.0, col * 0.45);
        }
        let glossy = s.uv0.y > 0.5;
        let grit = 0.94 + 0.1 * dr_hash(floor(s.p * 5.0));
        return SurfaceOut(col * select(grit, 1.0, glossy), n, select(0.9, 0.22, glossy), 0.0, vec3<f32>(0.0));
    }
    return SurfaceOut(s.tint, s.n, s.rough, s.metal, vec3<f32>(0.0));
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
