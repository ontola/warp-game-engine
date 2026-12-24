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

const DR_ROUND: f32 = 0.92;

// Ground materials, linear albedo. The vertex colour (the biome's palette)
// tints them: its ratio to the same blend of these colours.
const DR_GRASS: vec3<f32> = vec3<f32>(0.062, 0.098, 0.032);
const DR_SOIL: vec3<f32> = vec3<f32>(0.12, 0.08, 0.05);
const DR_ROCK: vec3<f32> = vec3<f32>(0.2, 0.19, 0.18);
const DR_SNOW: vec3<f32> = vec3<f32>(0.78, 0.8, 0.84);
const DR_LITTER: vec3<f32> = vec3<f32>(0.075, 0.052, 0.033);

fn dr_unpack(u: f32) -> vec3<f32> {
    let i = u32(u + 0.5);
    let c = vec3<f32>(f32(i & 255u), f32((i >> 8u) & 255u), f32((i >> 16u) & 255u)) / 255.0;
    // sRGB to linear.
    return pow(c, vec3<f32>(2.2));
}

// Rock, soil, snow, litter weights and wear (lib/mountain.module.luau, pack_ground).
struct DrGround { m: vec4<f32>, wear: f32 };
fn dr_ground(v: f32) -> DrGround {
    let i = u32(max(v, 0.0) + 0.5);
    let m = vec4<f32>(f32(i & 31u), f32((i >> 5u) & 31u), f32((i >> 10u) & 31u), f32((i >> 15u) & 31u)) / 31.0;
    return DrGround(m, f32((i >> 20u) & 15u) / 15.0);
}

fn dr_hash(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn dr_noise(p: vec3<f32>) -> f32 { return warp_noise3(p); }

// Fractal noise in 3D, octaves faded below the pixel footprint.
fn dr_fbm3(p: vec3<f32>, fw: f32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    var f = fw;
    let octaves = select(4, 2, SURFACE_LOW_DETAIL);
    for (var i = 0; i < octaves; i++) {
        sum += amp * mix(0.5, warp_noise3(q), 1.0 - smoothstep(0.3, 1.0, f));
        q = q * 2.07 + vec3<f32>(11.3, 5.1, 7.7);
        f *= 2.07;
        amp *= 0.5;
    }
    return sum / select(0.9375, 0.75, SURFACE_LOW_DETAIL);
}

// The facet's own normal, towards the eye.
fn dr_facet(s: SurfaceIn) -> vec3<f32> {
    let c = cross(s.dx, s.dy);
    let l = length(c);
    if l < 1e-12 { return s.n; }
    let n = c / l;
    return select(n, -n, dot(n, s.dir) > 0.0);
}

// One ground material at a point: albedo, height (metres) and roughness.
struct DrMat { c: vec3<f32>, h: f32, r: f32 };

fn dr_grass(p: vec3<f32>, fw: f32) -> DrMat {
    let w = p.xz;
    // Drier and lusher patches over tens of metres, clumps over a hand.
    let field = warp_fbm(w * 0.07, fw * 0.07);
    let tuft_patch = warp_fbm(w * 0.45 + 31.0, fw * 0.45);
    let clump = mix(0.5, warp_noise(w * 4.3), warp_fade(0.12, fw));
    let blade = mix(0.5, warp_h21(floor(w * 38.0)), warp_fade(0.03, fw));
    var c = DR_GRASS * (0.72 + 0.6 * field);
    c = mix(c, c * vec3<f32>(1.55, 1.25, 0.7), smoothstep(0.45, 0.8, tuft_patch) * 0.6);
    c *= 0.7 + 0.45 * clump;
    c *= 0.82 + 0.36 * blade;
    // Little flowers in the meadow, yellow and white.
    let bloom = warp_h21(floor(w * 9.0) + 7.0);
    let dot_at = smoothstep(0.985, 0.995, bloom) * smoothstep(0.55, 0.7, tuft_patch) * warp_fade(0.06, fw);
    c = mix(c, select(vec3<f32>(0.75, 0.6, 0.08), vec3<f32>(0.75, 0.75, 0.7), bloom > 0.991), dot_at);
    return DrMat(c, clump * 0.04 + blade * 0.01, 0.92);
}

fn dr_soil(p: vec3<f32>, fw: f32, wear: f32) -> DrMat {
    let w = p.xz;
    let base = warp_fbm(w * 0.5, fw * 0.5);
    var c = DR_SOIL * (0.7 + 0.6 * base);
    // Stones from pebbles to fists, half sunk in the dirt, fewer where the
    // trail is ridden smooth.
    let jit = vec2<f32>(warp_noise(w * 9.0), warp_noise(w.yx * 9.0 + 3.0)) * 0.25;
    let cell = warp_cells(w * 4.0 + jit);
    let size = 0.3 * (0.35 + 0.65 * fract(cell.z * 7.3));
    let stone = (1.0 - smoothstep(size * 0.5, size, cell.x)) * step(0.72 + wear * 0.2, cell.z) * warp_fade(0.05, fw);
    let dome = sqrt(max(0.0, 1.0 - cell.x * cell.x / (size * size)));
    let pebble = mix(DR_SOIL, DR_ROCK, 0.55 + 0.35 * fract(cell.z * 13.1)) * (0.7 + 0.35 * dome);
    c = mix(c, pebble, stone);
    let grit = mix(0.5, warp_noise(w * 31.0), warp_fade(0.02, fw));
    c *= 0.86 + 0.28 * grit;
    // Ridden ground is packed, darker and smoother.
    c *= 1.0 - 0.18 * wear;
    let ruts = mix(0.5, warp_noise(w * vec2<f32>(1.5, 6.0)), warp_fade(0.1, fw));
    return DrMat(c, stone * dome * 0.05 + grit * 0.006 + ruts * 0.02 * wear + base * 0.04, 0.95 - 0.15 * wear);
}

fn dr_rock(p: vec3<f32>, n: vec3<f32>, fw: f32) -> DrMat {
    // Layers a little tilted, broken by cracks, spotted with lichen.
    let q = p * 0.55;
    let warp = dr_fbm3(q * 0.6, fw * 0.33);
    let strata = sin((p.y + p.x * 0.18 + warp * 3.0) * 3.1) * 0.5 + 0.5;
    let grain = dr_fbm3(p * 2.2, fw * 2.2);
    let speck = mix(0.5, warp_noise3(p * 19.0), warp_fade(0.03, fw));
    var c = DR_ROCK * (0.72 + 0.28 * strata) * (0.75 + 0.5 * grain) * (0.88 + 0.24 * speck);
    let a = abs(n);
    var h = grain * 0.12 + strata * 0.04;
    if a.y > 0.72 {
        // Lying rock is broken into loose stones of every size, angular,
        // with grit and dark gaps between them.
        let jit = vec2<f32>(warp_noise(p.xz * 2.3), warp_noise(p.zx * 2.3 + 4.0)) * 0.6;
        let big = warp_cells(p.xz * 1.1 + jit);
        let small = warp_cells(p.xz * 3.7 + jit * 2.0 + 9.0);
        let use_big = big.z > 0.55;
        let cell = select(small, big, use_big);
        let gap = (1.0 - smoothstep(0.03, 0.12 + fw * 2.0, cell.y)) * warp_fade(0.05, fw);
        let fines = step(select(0.3, 0.0, use_big), cell.z);
        let lie = smoothstep(0.72, 0.85, a.y);
        let stone = (0.62 + 0.6 * fract(cell.z * 17.0)) * (1.0 - 0.55 * gap);
        c *= mix(1.0, mix(0.8, stone, fines), lie);
        h += lie * (select(0.04, 0.14, use_big) * (1.0 - cell.x) * fines - 0.05 * gap);
    } else {
        // Faces: cracks on the plane the face looks most along.
        let uv = select(p.xy, p.zy, a.x > a.z);
        let crack = warp_cracks(uv, 1.6, 0.02, fw, 0.55);
        c = mix(c, c * 0.35, crack);
        h -= crack * 0.04;
        // Dark streaks where water runs down the face.
        let streak = smoothstep(0.55, 0.8, warp_noise(vec2<f32>(dot(p.xz, vec2<f32>(0.8, 0.6)) * 2.0, p.y * 0.25)));
        c *= 1.0 - 0.3 * streak;
    }
    let lichen = smoothstep(0.66, 0.74, warp_noise3(p * 2.7 + 13.0)) * warp_fade(0.08, fw);
    c = mix(c, vec3<f32>(0.17, 0.17, 0.09), lichen * 0.5);
    return DrMat(c, h, 0.82);
}

fn dr_snow(p: vec3<f32>, fw: f32) -> DrMat {
    let w = p.xz;
    let drift = warp_fbm(w * 0.18, fw * 0.18);
    let ripple = mix(0.5, warp_noise(w * vec2<f32>(0.8, 3.2) + drift * 2.0), warp_fade(0.08, fw));
    let c = DR_SNOW * (0.93 + 0.07 * drift);
    return DrMat(c, drift * 0.08 + ripple * 0.02, 0.62);
}

fn dr_litter(p: vec3<f32>, fw: f32) -> DrMat {
    let w = p.xz;
    let needles = mix(0.5, warp_h21(floor(w * vec2<f32>(45.0, 12.0)) + floor(w.yx * 20.0)), warp_fade(0.03, fw));
    let tuft_patch = warp_fbm(w * 0.6 + 77.0, fw * 0.6);
    var c = DR_LITTER * (0.65 + 0.7 * needles) * (0.8 + 0.4 * tuft_patch);
    // Moss in the damp hollows.
    let moss = smoothstep(0.58, 0.75, warp_fbm(w * 0.9 + 5.0, fw * 0.9));
    c = mix(c, vec3<f32>(0.045, 0.075, 0.02) * (0.8 + 0.4 * needles), moss);
    return DrMat(c, needles * 0.01 + moss * 0.02 + tuft_patch * 0.03, 0.93);
}

// The ground at p: each material's look, blended by weight and by height so
// rock pokes through grass and snow fills the hollows before it covers all.
fn dr_blend(p: vec3<f32>, n: vec3<f32>, fw: f32, g: DrGround) -> DrMat {
    let grass_w = max(0.0, 1.0 - g.m.x - g.m.y - g.m.z - g.m.w);
    let gr = dr_grass(p, fw);
    let so = dr_soil(p, fw, g.wear);
    let ro = dr_rock(p, n, fw);
    let sn = dr_snow(p, fw);
    let li = dr_litter(p, fw);
    // Edges that wander: noise added to the weights before they are sharpened.
    let edge = (warp_fbm(p.xz * 0.9 + 3.0, fw * 0.9) - 0.5) * 1.5 + (mix(0.5, warp_noise(p.xz * 7.0), warp_fade(0.1, fw)) - 0.5) * 0.5;
    let a = array<f32, 5>(
        grass_w + gr.h * 3.0 + edge * 0.35,
        g.m.y + so.h * 3.0 - edge * 0.25,
        g.m.x + ro.h * 2.0 + edge * 0.3,
        g.m.z + sn.h * 2.0 - edge * 0.2,
        g.m.w + li.h * 3.0 + edge * 0.2);
    let w0 = array<f32, 5>(grass_w, g.m.y, g.m.x, g.m.z, g.m.w);
    var top = -9.0;
    for (var i = 0; i < 5; i++) { if w0[i] > 0.01 { top = max(top, a[i]); } }
    var k = array<f32, 5>(0.0, 0.0, 0.0, 0.0, 0.0);
    var sum = 0.0;
    for (var i = 0; i < 5; i++) {
        k[i] = select(0.0, max(a[i] - top + 0.18, 0.0), w0[i] > 0.01);
        sum += k[i];
    }
    sum = max(sum, 1e-4);
    let c = (gr.c * k[0] + so.c * k[1] + ro.c * k[2] + sn.c * k[3] + li.c * k[4]) / sum;
    let h = (gr.h * k[0] + so.h * k[1] + ro.h * k[2] + sn.h * k[3] + li.h * k[4]) / sum;
    let r = (gr.r * k[0] + so.r * k[1] + ro.r * k[2] + sn.r * k[3] + li.r * k[4]) / sum;
    return DrMat(c, h, r);
}

fn dr_ground_surface(s: SurfaceIn) -> SurfaceOut {
    let facet = dr_facet(s);
    let sn = select(s.n, -s.n, dot(s.n, s.dir) > 0.0);
    let ns = normalize(sn);
    // Rounded off towards the slope's own normal, except across a real
    // edge (a ledge, a cliff top), which stays crisp.
    let crease = smoothstep(0.08, 0.3, 1.0 - dot(facet, ns));
    let n = normalize(mix(facet, ns, DR_ROUND * (1.0 - crease)));
    let col = dr_unpack(s.uv0.x) * s.bary.x + dr_unpack(s.uv1.x) * s.bary.y + dr_unpack(s.uv2.x) * s.bary.z;
    // Built surfaces (asphalt, planks, roofs, ice) keep their colour.
    let big = select(select(2, 1, s.bary.y >= s.bary.z), 0, s.bary.x >= max(s.bary.y, s.bary.z));
    let corner_v = array<f32, 3>(s.uv0.y, s.uv1.y, s.uv2.y);
    let crisp = corner_v[big];
    let fw = max(max(length(s.dx), length(s.dy)), 1e-4);
    if crisp < -0.5 {
        let flat_c = dr_unpack(select(select(s.uv2.x, s.uv1.x, big == 1), s.uv0.x, big == 0));
        let uv = s.p.xz;
        if crisp < -3.5 { return SurfaceOut(flat_c, n, 0.15, 0.0, vec3<f32>(0.0)); }
        if crisp < -1.5 {
            let wd = warp_wood(vec2<f32>(dot(uv, vec2<f32>(0.0, 1.0)), uv.x), flat_c, fw);
            return SurfaceOut(wd.albedo, n, wd.rough, 0.0, vec3<f32>(0.0));
        }
        let asph = warp_asphalt(uv, flat_c, fw);
        return SurfaceOut(asph.albedo, n, asph.rough, 0.0, vec3<f32>(0.0));
    }
    var g = DrGround(vec4<f32>(0.0), 0.0);
    let g0 = dr_ground(s.uv0.y);
    let g1 = dr_ground(s.uv1.y);
    let g2 = dr_ground(s.uv2.y);
    g.m = g0.m * s.bary.x + g1.m * s.bary.y + g2.m * s.bary.z;
    g.wear = g0.wear * s.bary.x + g1.wear * s.bary.y + g2.wear * s.bary.z;
    // The tint: how the palette's colour differs from the plain materials.
    let grass_w = max(0.0, 1.0 - g.m.x - g.m.y - g.m.z - g.m.w);
    let plain = DR_GRASS * grass_w + DR_SOIL * g.m.y + DR_ROCK * g.m.x + DR_SNOW * g.m.z + DR_LITTER * g.m.w;
    let tint = clamp(col / max(plain, vec3<f32>(1e-3)), vec3<f32>(0.25), vec3<f32>(3.0));
    let m = dr_blend(s.p, n, fw, g);
    // Bump: the height's change across the pixel, from two more samples.
    let h1 = dr_blend(s.p + s.dx, n, fw, g).h;
    let h2 = dr_blend(s.p + s.dy, n, fw, g).h;
    let bn = warp_bump(n, s.dx, s.dy, h1 - m.h, h2 - m.h);
    return SurfaceOut(m.c * tint, bn, m.r, 0.0, vec3<f32>(0.0));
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
    if s.kind == 1u { return dr_ground_surface(s); }
    let n = dr_facet(s);
    let col = dr_unpack(s.uv0.x) * s.bary.x + dr_unpack(s.uv1.x) * s.bary.y + dr_unpack(s.uv2.x) * s.bary.z;
    if s.kind == 3u {
        if s.uv0.y > 2.5 {
            // Stone: boulders and rocks.
            let fw = max(max(length(s.dx), length(s.dy)), 1e-4);
            let r = dr_rock(s.p, n, fw);
            let tint = clamp(col / DR_ROCK, vec3<f32>(0.25), vec3<f32>(3.0));
            let h1 = dr_rock(s.p + s.dx, n, fw).h;
            let h2 = dr_rock(s.p + s.dy, n, fw).h;
            return SurfaceOut(r.c * tint, warp_bump(n, s.dx, s.dy, h1 - r.h, h2 - r.h), r.r, 0.0, vec3<f32>(0.0));
        }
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
