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
// `sand`: the soil is desert sand.
struct DrGround { m: vec4<f32>, wear: f32, sand: f32 };
fn dr_ground(v: f32) -> DrGround {
    // Whole numbers up to 2^25, exact in a float as long as nothing is added.
    // Sand is bit 24, which costs the rock its lowest bit: 30 of 31 is all.
    let i = u32(max(v, 0.0));
    let sand = (i >> 24u) & 1u;
    let rock = i & 31u;
    let m = vec4<f32>(f32(rock + select(0u, sand, rock > 15u)), f32((i >> 5u) & 31u), f32((i >> 10u) & 31u), f32((i >> 15u) & 31u)) / 31.0;
    return DrGround(m, f32((i >> 20u) & 15u) / 15.0, f32(sand));
}

// One corner's uv, unpacked (engine: surface_corner blends the three).
// a: colour, and 1 on ice (ground). Ground: b rock, soil, snow, litter;
// c wear, sand, wood; d the colour of a built corner times 1, w 1 if built.
// Water: a depth and flow.
fn game_corner(kind: u32, uv: vec2<f32>) -> SurfaceCorner {
    let o = vec4<f32>(0.0);
    if kind == 2u { return SurfaceCorner(vec4<f32>(dr_wet(uv.x), 0.0), o, o, o); }
    let col = dr_unpack(uv.x);
    if kind != 1u { return SurfaceCorner(vec4<f32>(col, 0.0), o, o, o); }
    if uv.y < -0.5 {
        let wood = uv.y < -1.5 && uv.y > -3.5;
        return SurfaceCorner(vec4<f32>(col, select(0.0, 1.0, uv.y < -3.5)), o, vec4<f32>(0.0, 0.0, select(0.0, 1.0, wood), 0.0), vec4<f32>(col, 1.0));
    }
    let g = dr_ground(uv.y);
    return SurfaceCorner(vec4<f32>(col, 0.0), g.m, vec4<f32>(g.wear, g.sand, 0.0, 0.0), o);
}

fn dr_hash(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn dr_noise(p: vec3<f32>) -> f32 { return warp_noise3(p); }

// Heights come in threes: at the point, a pixel along s.dx and a pixel along
// s.dy, which is what warp_bump needs. Noise and cells give all three from
// one look-up (the noise's own slope, the cells' own centres), so the bump
// costs a few sums and not the whole ground twice more.
struct DrAt { w: vec2<f32>, jx: vec2<f32>, jy: vec2<f32> };
fn dr_times(at: DrAt, s: vec2<f32>, o: vec2<f32>) -> DrAt { return DrAt(at.w * s + o, at.jx * s, at.jy * s); }
fn dr_swap(at: DrAt) -> DrAt { return DrAt(at.w.yx, at.jx.yx, at.jy.yx); }

// warp_noise at the three points.
fn dr_n(at: DrAt) -> vec3<f32> {
    let i = floor(at.w);
    let f = fract(at.w);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = warp_h21(i);
    let b = warp_h21(i + vec2<f32>(1.0, 0.0)) - a;
    let c = warp_h21(i + vec2<f32>(0.0, 1.0)) - a;
    let d = warp_h21(i + vec2<f32>(1.0, 1.0)) - a - b - c;
    let v = a + b * u.x + c * u.y + d * u.x * u.y;
    let g = vec2<f32>(b + d * u.y, c + d * u.x) * du;
    return vec3<f32>(v, v + dot(g, at.jx), v + dot(g, at.jy));
}
// The same, faded to its average, and not worked out where nothing is left.
fn dr_nf(at: DrAt, fade: f32) -> vec3<f32> {
    if fade <= 0.0 { return vec3<f32>(0.5); }
    return mix(vec3<f32>(0.5), dr_n(at), fade);
}
fn dr_fbm(at: DrAt, fw: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    var amp = 0.5;
    var q = at;
    var f = fw;
    let octaves = select(4, 2, SURFACE_LOW_DETAIL);
    for (var i = 0; i < octaves; i++) {
        sum += amp * dr_nf(q, 1.0 - smoothstep(0.3, 1.0, f));
        q = dr_times(q, vec2<f32>(2.03), vec2<f32>(17.1, 9.4));
        f *= 2.03;
        amp *= 0.5;
    }
    return sum / select(0.9375, 0.75, SURFACE_LOW_DETAIL);
}

// warp_noise3 with its slope in yzw.
fn dr_n3(p: vec3<f32>) -> vec4<f32> {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a0 = warp_h31(i);
    let a1 = warp_h31(i + vec3<f32>(1.0, 0.0, 0.0));
    let b0 = warp_h31(i + vec3<f32>(0.0, 1.0, 0.0));
    let b1 = warp_h31(i + vec3<f32>(1.0, 1.0, 0.0));
    let c0 = warp_h31(i + vec3<f32>(0.0, 0.0, 1.0));
    let c1 = warp_h31(i + vec3<f32>(1.0, 0.0, 1.0));
    let d0 = warp_h31(i + vec3<f32>(0.0, 1.0, 1.0));
    let d1 = warp_h31(i + vec3<f32>(1.0, 1.0, 1.0));
    let x = mix(vec4<f32>(a0, b0, c0, d0), vec4<f32>(a1, b1, c1, d1), u.x);
    let gx = vec4<f32>(a1 - a0, b1 - b0, c1 - c0, d1 - d0);
    let y = mix(x.xz, x.yw, u.y);
    let gy = x.yw - x.xz;
    let gxy = mix(gx.xz, gx.yw, u.y);
    return vec4<f32>(mix(y.x, y.y, u.z), vec3<f32>(mix(gxy.x, gxy.y, u.z), mix(gy.x, gy.y, u.z), y.y - y.x) * du);
}

// Fractal noise in 3D at the three points, octaves faded below the pixel
// footprint.
fn dr_fbm3(p: vec3<f32>, jx: vec3<f32>, jy: vec3<f32>, fw: f32, octaves: i32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    var amp = 0.5;
    var q = p;
    var scale = 1.0;
    let count = select(octaves, min(octaves, 2), SURFACE_LOW_DETAIL);
    for (var i = 0; i < count; i++) {
        // Finer than a pixel from here on: only the average is left.
        let f = fw * scale;
        var v = vec3<f32>(0.5);
        if f < 1.0 {
            let n = dr_n3(q);
            let at = vec3<f32>(n.x, n.x + dot(n.yzw, jx) * scale, n.x + dot(n.yzw, jy) * scale);
            v = mix(at, vec3<f32>(0.5), smoothstep(0.3, 1.0, f));
        }
        sum += amp * v;
        total += amp;
        q = q * 2.07 + vec3<f32>(11.3, 5.1, 7.7);
        scale *= 2.07;
        amp *= 0.5;
    }
    return sum / total;
}

// Cells (warp_cells): the way from the nearest centre and from the second
// nearest, and a number per cell.
struct DrCell { a: vec2<f32>, b: vec2<f32>, z: f32 };
fn dr_cells(p: vec2<f32>) -> DrCell {
    let i = floor(p);
    let f = fract(p);
    var d1 = 81.0;
    var d2 = 81.0;
    var a = vec2<f32>(9.0);
    var b = vec2<f32>(9.0);
    var id = vec2<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = vec2<f32>(f32(x), f32(y));
            let v = f - o - warp_h22(i + o);
            let d = dot(v, v);
            if d < d1 { d2 = d1; b = a; d1 = d; a = v; id = i + o; } else if d < d2 { d2 = d; b = v; }
        }
    }
    return DrCell(a, b, warp_h21(id + 3.7));
}
// How far the three points are from a centre.
fn dr_away(v: vec2<f32>, jx: vec2<f32>, jy: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(length(v), length(v + jx), length(v + jy));
}
fn dr_step(lo: f32, hi: f32, v: vec3<f32>) -> vec3<f32> {
    let t = clamp((v - lo) / (hi - lo), vec3<f32>(0.0), vec3<f32>(1.0));
    return t * t * (3.0 - 2.0 * t);
}

// warp_cracks at the three points.
fn dr_cracks(at: DrAt, size: f32, width: f32, fw: f32, amount: f32) -> vec3<f32> {
    let fade = warp_fade(width * 2.0, fw);
    if fade <= 0.0 { return vec3<f32>(0.0); }
    let q = at.w / size;
    let keep = smoothstep(1.0 - amount, 1.0 - amount + 0.2, warp_noise(q * 1.7 + 4.0));
    if keep <= 0.0 { return vec3<f32>(0.0); }
    let wq = q + (vec2<f32>(warp_noise(q * 2.3 + 1.7), warp_noise(q * 2.3 + 9.1)) - 0.5) * 0.55
        + (vec2<f32>(warp_noise(q * 9.0 + 3.3), warp_noise(q * 9.0 + 6.6)) - 0.5) * 0.12 * warp_fade(size / 9.0, fw);
    let c = dr_cells(wq);
    let gap = dr_away(c.b, at.jx / size, at.jy / size) - dr_away(c.a, at.jx / size, at.jy / size);
    let w = width / size;
    return (1.0 - dr_step(w * 0.4, w + fw / size, gap)) * keep * fade;
}

// The facet's own normal, towards the eye.
fn dr_facet(s: SurfaceIn) -> vec3<f32> {
    let c = cross(s.dx, s.dy);
    let l = length(c);
    if l < 1e-12 { return s.n; }
    let n = c / l;
    return select(n, -n, dot(n, s.dir) > 0.0);
}

// One ground material at a point: albedo, height (metres, at the three
// points) and roughness.
struct DrMat { c: vec3<f32>, h: vec3<f32>, r: f32 };

fn dr_grass(at: DrAt, fw: f32) -> DrMat {
    let w = at.w;
    // Drier and lusher patches over tens of metres, clumps over a hand.
    let field = warp_fbm(w * 0.07, fw * 0.07);
    let tuft_patch = warp_fbm(w * 0.45 + 31.0, fw * 0.45);
    let clump = dr_nf(dr_times(at, vec2<f32>(4.3), vec2<f32>(0.0)), warp_fade(0.12, fw));
    let blade = dr_nf(dr_times(at, vec2<f32>(41.0, 33.0), vec2<f32>(0.0)), warp_fade(0.03, fw));
    var c = DR_GRASS * (0.72 + 0.6 * field);
    c = mix(c, c * vec3<f32>(1.55, 1.25, 0.7), smoothstep(0.45, 0.8, tuft_patch) * 0.6);
    c *= 0.7 + 0.45 * clump.x;
    // Tussocks a stride across: lit tops, dark and mossy between.
    let tussock = mix(0.5, warp_noise(w * 1.5 + tuft_patch * 2.0), warp_fade(0.3, fw));
    c = mix(c * vec3<f32>(0.5, 0.6, 0.55), c * vec3<f32>(1.3, 1.2, 1.05), smoothstep(0.2, 0.75, tussock));
    // Tufts as they look from the race camera: ragged, hard-edged mottles a
    // hand or two across, each clump of them its own tone.
    var tuft = vec3<f32>(0.5);
    var tone = 0.5;
    let near = warp_fade(0.1, fw);
    if !SURFACE_LOW_DETAIL && near > 0.0 {
        let n = dr_n(dr_times(at, vec2<f32>(4.6), vec2<f32>(0.0))) * 0.6 + dr_n(dr_times(dr_swap(at), vec2<f32>(11.0), vec2<f32>(3.0))) * 0.4;
        tuft = mix(tuft, dr_step(0.4, 0.58, n), near);
        tone = mix(0.5, warp_noise(w * 2.1 + 50.0), near);
    }
    c *= (0.8 + 0.4 * tone) * (0.66 + 0.6 * tuft.x);
    // Straw showing through here and there.
    c = mix(c, c * vec3<f32>(1.7, 1.35, 0.8), smoothstep(0.62, 0.72, tone) * tuft.x * 0.5);
    c *= 0.82 + 0.36 * blade.x;
    // Little flowers in the meadow, yellow and white.
    let bloom = warp_h21(floor(w * 9.0) + 7.0);
    let dot_at = smoothstep(0.985, 0.995, bloom) * smoothstep(0.55, 0.7, tuft_patch) * warp_fade(0.06, fw);
    c = mix(c, select(vec3<f32>(0.75, 0.6, 0.08), vec3<f32>(0.75, 0.75, 0.7), bloom > 0.991), dot_at);
    return DrMat(c, clump * 0.04 + blade * 0.01 + tuft * 0.03, 0.92);
}

// Tyre grooves worn into the ridden line: long, narrow, weaving down the
// trail (z runs down the course), 0 between them and 1 in the bottom. They
// come and go, so they read as passes and not as a pattern.
fn dr_groove(at: DrAt, fw: f32) -> vec3<f32> {
    let w = at.w.yx;
    let here = smoothstep(0.4, 0.65, warp_noise(w * vec2<f32>(0.17, 0.8) + 5.0)) * warp_fade(0.2, fw);
    if here <= 0.0 { return vec3<f32>(0.0); }
    let weave = warp_noise(w * vec2<f32>(0.11, 0.06) + 47.0) * 5.0;
    let n = dr_n(dr_times(dr_swap(at), vec2<f32>(0.07, 0.9), vec2<f32>(0.0, weave)));
    return (1.0 - dr_step(0.0, 0.1, abs(n - 0.5))) * here;
}

// What the race camera, thirty metres up, still sees of bare ground: a pixel
// there covers two or three centimetres, so everything here is a hand to a
// stride across and has a hard edge. Noise alone reads as blur from there.

// Angular stones, one to a cell at most, `scale` cells to a metre and up to
// `size` of a cell. `few` is the share of cells left empty.
struct DrStones {
    on: f32,         // how much is stone
    top: f32,        // its height, 0..1
    z: f32,          // its number
    rim: f32,        // the dirt's dark rim round it
    lift: vec3<f32>, // on times top at the three points
};
fn dr_stones(at: DrAt, scale: f32, size: f32, few: f32, fw: f32) -> DrStones {
    let q = at.w * scale;
    let c = dr_cells(q + (vec2<f32>(warp_noise(q * 2.7), warp_noise(q.yx * 2.7 + 5.0)) - 0.5) * 0.3);
    if c.z < few { return DrStones(0.0, 0.0, 0.0, 0.0, vec3<f32>(0.0)); }
    let reach = size * (0.45 + 0.55 * fract(c.z * 7.3));
    // Inside the round reach and clear of the next cell: flat-sided stones.
    let near = dr_away(c.a, at.jx * scale, at.jy * scale);
    let gap = dr_away(c.b, at.jx * scale, at.jy * scale) - near;
    let inside = min(reach - near, gap * 0.6 - 0.03);
    let soft = max(fw * scale * 0.7, 0.02);
    let on = dr_step(-soft * 0.5, soft * 0.5, inside);
    let top = clamp(inside / reach * 2.2, vec3<f32>(0.0), vec3<f32>(1.0));
    return DrStones(on.x, top.x, fract(c.z * 13.1), 1.0 - smoothstep(0.0, 0.16, -inside.x), on * top);
}

// Wind ripples in sand: long gentle backs and short steep fronts.
fn dr_ripple(at: DrAt, bend: f32) -> vec3<f32> {
    let along = vec2<f32>(0.7, 2.6);
    let t = fract(dot(at.w, along) + bend + vec3<f32>(0.0, dot(at.jx, along), dot(at.jy, along)));
    return select((1.0 - t) / 0.28, t / 0.72, t < vec3<f32>(0.72));
}

fn dr_soil(at: DrAt, fw: f32, wear: f32, sand: f32) -> DrMat {
    let w = at.w;
    let base = warp_fbm(w * 0.5, fw * 0.5);
    var c = DR_SOIL * (0.7 + 0.6 * base);
    let grit = dr_nf(dr_times(at, vec2<f32>(31.0), vec2<f32>(0.0)), warp_fade(0.02, fw));
    c *= 0.86 + 0.28 * grit.x;
    let clod = dr_nf(dr_times(at, vec2<f32>(3.4), vec2<f32>(base * 2.0)), warp_fade(0.15, fw));
    c *= 0.74 + 0.52 * clod.x;
    var h = grit * 0.006 + clod * 0.03 + base * 0.04;
    // Damp hollows and drier crowns, a stride or two across.
    c *= 0.72 + 0.5 * smoothstep(0.25, 0.7, warp_fbm(w * 0.23 + 60.0, fw * 0.23));
    // Hard flecks of dark grit and pale chips.
    let small = warp_fade(0.05, fw);
    if small > 0.0 {
        let fleck = warp_noise(w * 13.0 + 70.0);
        c *= 1.0 + (smoothstep(0.72, 0.8, fleck) + smoothstep(0.2, 0.28, fleck) - 1.0) * 0.3 * small;
    }
    // Stones gather in drifts, thinned out by riding, with bare earth between.
    let gather = smoothstep(0.45, 0.7, warp_noise(w * 0.42 + 21.0));
    let drift = smoothstep(0.42, 0.66, warp_noise(w * 0.31 + 90.0) * 0.65 + gather * 0.35);
    // Dried mud: plates with dark gaps, off the ridden line.
    var crusty = 0.0;
    if !SURFACE_LOW_DETAIL && drift < 1.0 && wear < 1.0 {
        crusty = smoothstep(0.5, 0.62, warp_noise(w * 0.19 + 140.0)) * (1.0 - wear) * (1.0 - drift);
        if crusty > 0.0 {
            let plates = dr_cracks(at, 0.55, 0.035, fw, 0.75) * crusty;
            c *= 1.0 - 0.5 * plates.x;
            h -= plates * 0.02;
        }
    }
    if sand > 0.0 {
        let rippled = sand * smoothstep(0.5, 0.68, warp_noise(w * 0.14 + 200.0)) * (1.0 - wear) * (1.0 - crusty) * warp_fade(0.12, fw);
        if rippled > 0.0 {
            let wave = dr_ripple(at, warp_noise(w * 0.5 + 8.0) * 2.2 + warp_noise(w * 1.7) * 0.5) - 0.5;
            c *= 1.0 + wave.x * 0.22 * rippled;
            h += wave * 0.018 * rippled;
        }
    }
    // Pale weathered stone with a damp dark rim in the dirt round it:
    // pebbles and gravel, and some fists of rock.
    let bare = mix(DR_SOIL * 1.7, DR_ROCK, 0.45 * (1.0 - sand));
    let far = warp_fade(0.09, fw);
    if far > 0.0 {
        let g = dr_stones(DrAt(w + 40.0, at.jx, at.jy), 5.0, 0.42, 0.9 - 0.58 * max(drift, gather * 0.35) * (1.0 - 0.6 * wear), fw);
        c *= 1.0 - 0.45 * g.rim * (1.0 - g.on) * far;
        c = mix(c, bare * (0.5 + 0.65 * g.z) * (0.75 + 0.3 * g.top), g.on * far);
        h += g.lift * 0.022 * far;
    }
    let wide = warp_fade(0.2, fw);
    if wide > 0.0 {
        let g = dr_stones(at, 1.7, 0.3, 0.9 - 0.25 * drift + 0.1 * wear, fw);
        c *= 1.0 - 0.45 * g.rim * (1.0 - g.on) * wide;
        c = mix(c, bare * (0.55 + 0.5 * g.z) * (0.75 + 0.3 * g.top), g.on * wide);
        h += g.lift * 0.07 * wide;
    }
    // Ridden ground is packed, darker and smoother.
    c *= 1.0 - 0.18 * wear;
    if wear > 0.15 {
        let groove = dr_groove(at, fw) * smoothstep(0.15, 0.7, wear);
        c *= 1.0 - 0.34 * groove.x;
        h -= groove * 0.05;
    }
    if wear > 0.0 { h += dr_nf(dr_times(at, vec2<f32>(6.0, 1.5), vec2<f32>(0.0)), warp_fade(0.1, fw)) * 0.02 * wear; }
    return DrMat(c, h, 0.95 - 0.15 * wear);
}

fn dr_rock(p: vec3<f32>, jx: vec3<f32>, jy: vec3<f32>, n: vec3<f32>, fw: f32, loose: f32) -> DrMat {
    // Layers a little tilted, broken by cracks, spotted with lichen.
    let warp = dr_fbm3(p * 0.33, vec3<f32>(0.0), vec3<f32>(0.0), fw * 0.33, 2).x;
    let tilt = vec3<f32>(0.18, 1.0, 0.0) * 3.1;
    let strata = sin(dot(p, tilt) + warp * 9.3 + vec3<f32>(0.0, dot(jx, tilt), dot(jy, tilt))) * 0.5 + 0.5;
    let grain = dr_fbm3(p * 2.2, jx * 2.2, jy * 2.2, fw * 2.2, 4);
    let fine = warp_fade(0.03, fw);
    var speck = 0.5;
    if fine > 0.0 { speck = mix(0.5, warp_noise3(p * 19.0), fine); }
    var c = DR_ROCK * (0.72 + 0.28 * strata.x) * (0.75 + 0.5 * grain.x) * (0.88 + 0.24 * speck);
    let a = abs(n);
    var h = grain * 0.12 + strata * 0.04;
    if a.y > 0.72 && loose > 0.5 {
        // Lying rock is broken into loose stones of every size, raised, each
        // its own tone, with fine grit filling the ground between them.
        let jit = vec2<f32>(warp_noise(p.xz * 2.3), warp_noise(p.zx * 2.3 + 4.0)) * 0.6;
        var cell = dr_cells(p.xz * 1.1 + jit);
        let use_big = cell.z > 0.6;
        if !use_big { cell = dr_cells(p.xz * 3.7 + jit * 2.0 + 9.0); }
        let scale = select(3.7, 1.1, use_big);
        let lie = smoothstep(0.72, 0.85, a.y);
        let size = select(0.42, 0.5, use_big) * (0.6 + 0.4 * fract(cell.z * 5.7));
        let on = select(step(0.35, cell.z), 1.0, use_big);
        let away = dr_away(cell.a, jx.xz * scale, jy.xz * scale);
        let stone = (1.0 - dr_step(size * 0.75, size, away)) * on * warp_fade(0.06, fw);
        let dome = sqrt(max(vec3<f32>(0.0), 1.0 - away * away / (size * size)));
        let rim = (1.0 - smoothstep(size, size * 1.5, away.x)) * (1.0 - stone.x) * on;
        let fines = (0.55 + 0.25 * mix(0.5, warp_noise(p.xz * 23.0), warp_fade(0.02, fw))) * (1.0 - 0.35 * rim);
        let tone = (0.7 + 0.55 * fract(cell.z * 17.0)) * (0.85 + 0.2 * dome.x);
        c *= mix(1.0, mix(fines, tone, stone.x), lie);
        h += lie * select(0.03, 0.08, use_big) * dome * stone;
    } else {
        // Faces: cracks on the plane the face looks most along.
        var at = DrAt(p.xy, jx.xy, jy.xy);
        if a.x > a.z { at = DrAt(p.zy, jx.zy, jy.zy); }
        let crack = dr_cracks(at, 1.6, 0.02, fw, 0.55);
        c = mix(c, c * 0.35, crack.x);
        h -= crack * 0.04;
        // Dark streaks where water runs down the face.
        let streak = smoothstep(0.55, 0.8, warp_noise(vec2<f32>(dot(p.xz, vec2<f32>(0.8, 0.6)) * 2.0, p.y * 0.25)));
        c *= 1.0 - 0.3 * streak;
    }
    let lichen = smoothstep(0.66, 0.74, warp_noise3(p * 2.7 + 13.0)) * warp_fade(0.08, fw);
    c = mix(c, vec3<f32>(0.17, 0.17, 0.09), lichen * 0.5);
    return DrMat(c, h, 0.82);
}

fn dr_snow(at: DrAt, fw: f32) -> DrMat {
    let drift = dr_fbm(dr_times(at, vec2<f32>(0.18), vec2<f32>(0.0)), fw * 0.18);
    let ripple = dr_nf(dr_times(at, vec2<f32>(0.8, 3.2), vec2<f32>(drift.x * 2.0)), warp_fade(0.08, fw));
    // Wind crust: faint ridges, and sparkle where a crystal faces the sun.
    let crust = dr_nf(dr_times(at, vec2<f32>(14.0), vec2<f32>(drift.x * 3.0)), warp_fade(0.03, fw));
    // Broken by the wind: ragged low scales across it.
    var cut = vec3<f32>(0.5);
    let torn = smoothstep(0.35, 0.6, drift.x) * warp_fade(0.1, fw);
    if torn > 0.0 {
        let n = dr_n(dr_times(at, vec2<f32>(1.3, 4.2), vec2<f32>(drift.x * 3.0))) * 0.65 + dr_n(dr_times(at, vec2<f32>(4.0, 9.0), vec2<f32>(5.0))) * 0.35;
        cut = mix(cut, dr_step(0.42, 0.56, n), torn);
    }
    let c = DR_SNOW * (0.9 + 0.1 * drift.x) * (0.96 + 0.06 * crust.x) * (0.96 + 0.08 * cut.x);
    return DrMat(c, drift * 0.14 + ripple * 0.035 + crust * 0.006 + cut * 0.02, 0.55);
}

fn dr_litter(at: DrAt, fw: f32) -> DrMat {
    let tuft_patch = dr_fbm(dr_times(at, vec2<f32>(0.6), vec2<f32>(77.0)), fw * 0.6);
    // Fallen leaves, twigs and cones: ragged flecks in two sizes, light
    // ones and dark ones.
    let near = warp_fade(0.07, fw);
    var pale = vec3<f32>(0.0);
    var dark = vec3<f32>(0.0);
    if near > 0.0 {
        let n = dr_n(dr_times(at, vec2<f32>(9.0, 6.0), vec2<f32>(12.0))) * 0.6 + dr_n(dr_times(dr_swap(at), vec2<f32>(23.0, 15.0), vec2<f32>(0.0))) * 0.4;
        pale = dr_step(0.56, 0.64, n) * near;
        dark = (1.0 - dr_step(0.34, 0.42, n)) * near;
    }
    var c = DR_LITTER * (0.8 + 0.4 * tuft_patch.x) * (1.0 + 0.7 * pale.x - 0.45 * dark.x);
    // Moss in the damp hollows, leaves lying on it.
    let damp = dr_fbm(dr_times(at, vec2<f32>(0.9), vec2<f32>(5.0)), fw * 0.9)
        + (dr_nf(dr_times(at, vec2<f32>(6.5), vec2<f32>(31.0)), warp_fade(0.1, fw)) - 0.5) * 0.3;
    let moss = dr_step(0.6, 0.68, damp) * (1.0 - pale * 0.7);
    c = mix(c, vec3<f32>(0.045, 0.07, 0.022) * (0.8 + 0.4 * tuft_patch.x) * (1.0 - 0.35 * dark.x), moss.x);
    return DrMat(c, (pale - dark) * 0.012 + moss * 0.02 + tuft_patch * 0.03, 0.93);
}

// Where loose ground is looked up: from above, or on a steep face from the
// side it faces, or the pattern would be drawn out down the wall.
fn dr_lay(p: vec3<f32>, jx: vec3<f32>, jy: vec3<f32>, n: vec3<f32>) -> DrAt {
    let a = abs(n);
    if a.y > 0.55 { return DrAt(p.xz, jx.xz, jy.xz); }
    if a.x > a.z { return DrAt(p.zy, jx.zy, jy.zy); }
    return DrAt(p.xy, jx.xy, jy.xy);
}

// The ground at p: each material's look, blended by weight and by height so
// rock pokes through grass and snow fills the hollows before it covers all.
// Only the materials present here are worked out.
fn dr_blend(p: vec3<f32>, jx: vec3<f32>, jy: vec3<f32>, n: vec3<f32>, fw: f32, g: DrGround) -> DrMat {
    let grass_w = max(0.0, 1.0 - g.m.x - g.m.y - g.m.z - g.m.w);
    let w0 = array<f32, 5>(grass_w, g.m.y, g.m.x, g.m.z, g.m.w);
    let none = DrMat(vec3<f32>(0.0), vec3<f32>(0.0), 0.0);
    var mats = array<DrMat, 5>(none, none, none, none, none);
    let l = dr_lay(p, jx, jy, n);
    if w0[0] > 0.01 { mats[0] = dr_grass(l, fw); }
    if w0[1] > 0.01 { mats[1] = dr_soil(l, fw, g.wear, g.sand * smoothstep(0.78, 0.92, n.y)); }
    if w0[2] > 0.01 { mats[2] = dr_rock(p, jx, jy, n, fw, 1.0); }
    if w0[3] > 0.01 { mats[3] = dr_snow(l, fw); }
    if w0[4] > 0.01 { mats[4] = dr_litter(l, fw); }
    // Edges that wander in bays a few strides long: noise added to the weights before they are sharpened.
    // One material alone has no edge.
    var kinds = 0;
    for (var i = 0; i < 5; i++) { if w0[i] > 0.01 { kinds += 1; } }
    var edge = 0.0;
    if kinds > 1 {
        edge = (warp_fbm(p.xz * 0.9 + 3.0, fw * 0.9) - 0.5) * 1.5 + (mix(0.5, warp_noise(p.xz * 7.0), warp_fade(0.1, fw)) - 0.5) * 0.8
            + (warp_noise(p.xz * 0.38 + 17.0) - 0.5) * 1.6;
    }
    let a = array<f32, 5>(
        w0[0] + mats[0].h.x * 3.0 + edge * 0.35,
        w0[1] + mats[1].h.x * 3.0 - edge * 0.25,
        w0[2] + mats[2].h.x * 2.0 + edge * 0.3,
        w0[3] + mats[3].h.x * 2.0 - edge * 0.2,
        w0[4] + mats[4].h.x * 3.0 + edge * 0.2);
    var top = -9.0;
    for (var i = 0; i < 5; i++) { if w0[i] > 0.01 { top = max(top, a[i]); } }
    var sum = 0.0;
    var m = none;
    for (var i = 0; i < 5; i++) {
        let k = select(0.0, max(a[i] - top + 0.18, 0.0), w0[i] > 0.01);
        sum += k;
        m.c += mats[i].c * k;
        m.h += mats[i].h * k;
        m.r += mats[i].r * k;
    }
    sum = max(sum, 1e-4);
    return DrMat(m.c / sum, m.h / sum, m.r / sum);
}

// The whole ground for phones (SURFACE_LOW_DETAIL). The paths above cost dozens
// of noise look-ups and two searches through nine cells per pixel, most of a
// phone's frame. Here every material draws on the same three look-ups, and
// bare ground gets one layer of stones from the four nearest cells.
fn dr_stones_low(at: DrAt, scale: f32, few: f32, fw: f32) -> DrStones {
    // Centres stay 0.15 of a cell off its walls, so with the reach below only
    // the four round the point can cover it.
    let q = at.w * scale - 0.5;
    let i = floor(q);
    let f = q - i;
    var d1 = 9.0;
    var a = vec2<f32>(9.0);
    var h = vec2<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2<f32>(f32(k & 1), f32(k >> 1u));
        let r = warp_h22(i + o);
        let v = f - o - (r - 0.5) * 0.7;
        // Not quite round, each its own way.
        let d = dot(v, v) * (1.0 + 0.7 * (r.x - 0.5) * sign(v.x * v.y) + 0.8 * (r.y - 0.5) * sign(v.x - v.y));
        if d < d1 { d1 = d; a = v; h = r; }
    }
    let z = fract(h.x * 7.3 + h.y * 3.1);
    if z < few { return DrStones(0.0, 0.0, 0.0, 0.0, vec3<f32>(0.0)); }
    let reach = 0.13 + 0.25 * h.y;
    let inside = reach - dr_away(a, at.jx * scale, at.jy * scale);
    let soft = max(fw * scale * 0.7, 0.02);
    let on = dr_step(-soft * 0.5, soft * 0.5, inside);
    let top = clamp(inside / reach * 2.2, vec3<f32>(0.0), vec3<f32>(1.0));
    return DrStones(on.x, top.x, fract(z * 13.1), 1.0 - smoothstep(0.0, 0.16, -inside.x), on * top);
}

fn dr_blend_low(p: vec3<f32>, jx: vec3<f32>, jy: vec3<f32>, n: vec3<f32>, fw: f32, g: DrGround) -> DrMat {
    let l = dr_lay(p, jx, jy, n);
    // Tens of metres, a hand or two, and a finger or two across.
    let wide = warp_noise(l.w * 0.37 + 31.0);
    let mid = dr_nf(dr_times(l, vec2<f32>(4.3), vec2<f32>(0.0)), warp_fade(0.12, fw));
    let fine = dr_nf(dr_times(dr_swap(l), vec2<f32>(12.0), vec2<f32>(3.0)), warp_fade(0.05, fw));
    let near = warp_fade(0.1, fw);
    // Hard-edged mottles: smooth noise reads as blur from the race camera.
    let mottle = mix(vec3<f32>(0.5), dr_step(0.4, 0.58, mid * 0.6 + fine * 0.4), near);

    let edge = wide - 0.5 + (mid.x - 0.5) * 0.6;
    let grass_w = max(0.0, 1.0 - g.m.x - g.m.y - g.m.z - g.m.w);
    // Weights in the order grass, soil, rock, snow, then litter.
    var w = vec4<f32>(grass_w, g.m.y, g.m.x, g.m.z);
    var lw = g.m.w;
    let has = step(vec4<f32>(0.01), w);
    let a = w + (mottle.x - 0.5) * vec4<f32>(0.1, -0.05, 0.12, 0.05) + edge * vec4<f32>(0.4, -0.3, 0.35, -0.25);
    let la = select(-9.0, lw + edge * 0.25, lw > 0.01);
    let shown = mix(vec4<f32>(-9.0), a, has);
    let top = max(max(max(shown.x, shown.y), max(shown.z, shown.w)), la);
    w = max(shown - top + 0.18, vec4<f32>(0.0));
    lw = max(la - top + 0.18, 0.0);
    let sum = max(w.x + w.y + w.z + w.w + lw, 1e-4);
    w /= sum;
    lw /= sum;

    let tone = 0.75 + 0.5 * wide;
    var c = DR_GRASS * mix(vec3<f32>(1.0), vec3<f32>(1.45, 1.2, 0.75), smoothstep(0.45, 0.8, wide) * 0.6) * (tone * (0.58 + 0.5 * mottle.x) * (0.8 + 0.4 * fine.x)) * w.x;
    var h = (mid * 0.04 + mottle * 0.02) * w.x;
    var r = 0.92 * w.x + 0.93 * lw;
    if w.w > 0.0 {
        c += DR_SNOW * ((0.88 + 0.1 * wide) * (0.95 + 0.08 * mottle.x)) * w.w;
        h += (mid * 0.02 + mottle * 0.004) * w.w;
        r += 0.55 * w.w;
    }
    if lw > 0.0 {
        let leaf = (dr_step(0.54, 0.64, fine) - (1.0 - dr_step(0.34, 0.44, fine))) * near;
        let moss = smoothstep(0.58, 0.68, wide * 0.6 + mid.x * 0.4);
        c += mix(DR_LITTER * (1.0 + 0.6 * leaf.x), vec3<f32>(0.045, 0.07, 0.022), moss * 0.8) * tone * lw;
        h += (leaf * 0.008 + mid * 0.02) * lw;
    }
    let bare = w.y + w.z;
    if bare > 0.0 {
        let strata = sin(dot(p, vec3<f32>(0.56, 3.1, 0.0)) + wide * 9.3) * 0.5 + 0.5;
        var b = DR_SOIL * (tone * (0.62 + 0.4 * mid.x + 0.3 * fine.x)) * w.y
            + DR_ROCK * ((0.72 + 0.28 * strata) * (0.62 + 0.34 * mottle.x + 0.38 * fine.x)) * w.z;
        var bh = (mid * 0.03 + fine * 0.006) * w.y + (mottle * 0.012 + mid * 0.06) * w.z;
        // Stones gather in drifts and are ridden out of the line.
        if near > 0.0 && n.y > 0.55 {
            let sandy = g.sand * w.y / bare;
            let st = dr_stones_low(l, 3.3, 0.88 - 0.5 * smoothstep(0.4, 0.75, wide) * (1.0 - 0.6 * g.wear) - 0.3 * w.z / bare, fw);
            b *= 1.0 - 0.45 * st.rim * (1.0 - st.on) * near;
            b = mix(b, mix(DR_SOIL * 1.7, DR_ROCK, 0.45 + 0.4 * w.z / bare - 0.4 * sandy) * ((0.5 + 0.6 * st.z) * (0.75 + 0.3 * st.top)) * bare, st.on * near);
            bh += st.lift * (0.022 * near * bare);
        }
        // The ridden line: packed, with tyre grooves.
        if g.wear > 0.0 {
            b *= 1.0 - 0.18 * g.wear;
            if g.wear > 0.15 && wide > 0.42 {
                let groove = dr_n(dr_times(dr_swap(l), vec2<f32>(0.07, 0.9), vec2<f32>(0.0, 47.0)));
                let deep = (1.0 - dr_step(0.0, 0.1, abs(groove - 0.5))) * (smoothstep(0.15, 0.7, g.wear) * smoothstep(0.42, 0.62, wide) * warp_fade(0.2, fw));
                b *= 1.0 - 0.3 * deep.x;
                bh -= deep * 0.05 * bare;
            }
        }
        c += b;
        h += bh;
        r += (0.95 - 0.15 * g.wear) * w.y + 0.82 * w.z;
    }
    return DrMat(c, h, r);
}

// Boulders and faces for phones: layers and two sizes of grain on the plane
// the stone looks most along.
fn dr_rock_low(p: vec3<f32>, jx: vec3<f32>, jy: vec3<f32>, n: vec3<f32>, fw: f32) -> DrMat {
    let l = dr_lay(p, jx, jy, n);
    let mid = dr_nf(dr_times(l, vec2<f32>(2.2), vec2<f32>(0.0)), warp_fade(0.25, fw));
    let fine = dr_nf(dr_times(dr_swap(l), vec2<f32>(7.0), vec2<f32>(3.0)), warp_fade(0.08, fw));
    let strata = sin(dot(p, vec3<f32>(0.56, 3.1, 0.0)) + mid.x * 3.0) * 0.5 + 0.5;
    let lichen = smoothstep(0.62, 0.7, mid.x) * smoothstep(0.35, 0.5, fine.x) * warp_fade(0.08, fw);
    let c = DR_ROCK * ((0.72 + 0.28 * strata) * (0.62 + 0.5 * mid.x + 0.26 * fine.x));
    return DrMat(mix(c, vec3<f32>(0.17, 0.17, 0.09), lichen * 0.4), mid * 0.1 + fine * 0.03, 0.82);
}

// Ice: dark clear water frozen, frosted in drifts, with a dusting of snow
// and white cracks.
fn dr_ice(uv: vec2<f32>, tint: vec3<f32>, n: vec3<f32>, fw: f32) -> SurfaceOut {
    let frost = smoothstep(0.4, 0.85, warp_fbm(uv * 0.35, fw * 0.35));
    let dust = smoothstep(0.58, 0.76, warp_fbm(uv * 1.7 + 9.0, fw * 1.7)) * 0.55;
    let crack = max(warp_cracks(uv, 0.7, 0.012, fw, 0.6), warp_cracks(uv + 40.0, 0.16, 0.02, fw, 0.5));
    // Deep blue-green where it is clear, milky where it is frosted. The
    // sheen is broad: a mirror here only throws the sun in the eyes.
    var ic = mix(vec3<f32>(0.035, 0.1, 0.13), tint * vec3<f32>(0.3, 0.38, 0.42), frost);
    ic = mix(ic, DR_SNOW * 0.7, max(dust, crack * 0.75));
    return SurfaceOut(ic, n, mix(0.62, 0.8, max(frost, dust)), 0.0, vec3<f32>(0.0));
}

fn dr_ground_surface(s: SurfaceIn) -> SurfaceOut {
    let facet = dr_facet(s);
    let sn = select(s.n, -s.n, dot(s.n, s.dir) > 0.0);
    let ns = normalize(sn);
    // Rounded off towards the slope's own normal, except across a real
    // edge (a ledge, a cliff top), which stays crisp.
    let crease = smoothstep(0.08, 0.3, 1.0 - dot(facet, ns));
    let n = normalize(mix(facet, ns, DR_ROUND * (1.0 - crease)));
    let k = surface_corner(s);
    let col = k.a.rgb;
    let fw = max(max(length(s.dx), length(s.dy)), 1e-4);
    // Built surfaces (asphalt, planks, roofs, ice) keep their colour. A
    // kicker's planks run right down to the ground: a triangle that touches
    // wood is all wood, so its sides don't end in grass teeth.
    let wood = k.c.z > 0.002;
    if wood || k.d.w > 0.5 {
        let flat_c = k.d.rgb / max(k.d.w, 1e-3);
        let uv = s.p.xz;
        if wood {
            // Boards nailed across the run on top; on the sides they stand up.
            let side = abs(facet.y) < 0.55;
            let across = select(uv, vec2<f32>(s.p.y, uv.x + uv.y), side);
            let wd = warp_wood(across, flat_c * select(1.0, 0.62, side), fw);
            return SurfaceOut(wd.albedo, n, wd.rough, 0.0, vec3<f32>(0.0));
        }
        if k.a.w > 0.5 * k.d.w { return dr_ice(uv, flat_c, n, fw); }
        let asph = warp_asphalt(uv, flat_c, fw);
        return SurfaceOut(asph.albedo, n, asph.rough, 0.0, vec3<f32>(0.0));
    }
    let g = DrGround(k.b, k.c.x, k.c.y);
    // The tint: how the palette's colour differs from the plain materials.
    let grass_w = max(0.0, 1.0 - g.m.x - g.m.y - g.m.z - g.m.w);
    let plain = DR_GRASS * grass_w + DR_SOIL * g.m.y + DR_ROCK * g.m.x + DR_SNOW * g.m.z + DR_LITTER * g.m.w;
    let tint = clamp(col / max(plain, vec3<f32>(1e-3)), vec3<f32>(0.25), vec3<f32>(3.0));
    var m: DrMat;
    if SURFACE_LOW_DETAIL { m = dr_blend_low(s.p, s.dx, s.dy, n, fw, g); } else { m = dr_blend(s.p, s.dx, s.dy, n, fw, g); }
    let bn = warp_bump(n, s.dx, s.dy, m.h.y - m.h.x, m.h.z - m.h.x);
    return SurfaceOut(m.c * tint, bn, m.r, 0.0, vec3<f32>(0.0));
}

// Streams and tarns, moved by the engine's own water (water_motion.wgsl and
// water_waves: currents, contacts from fx.water, foam). The sheet is opaque
// to the renderer, so what shows through it is worked out here: the eye's ray
// bends at the surface and meets a pebble bed, dimmed by the water it crosses.
fn dr_wet(u: f32) -> vec3<f32> {
    let i = u32(u + 0.5);
    let c = vec3<f32>(f32(i & 255u), f32((i >> 8u) & 255u), f32((i >> 16u) & 255u)) / 255.0;
    return vec3<f32>(c.x * 2.5, (c.yz - 0.5) * 12.0);
}

fn dr_water(s: SurfaceIn) -> SurfaceOut {
    let w = surface_corner(s).a;
    let depth = w.x;
    var flow = w.yz;
    if dot(flow, flow) < 0.01 { flow = vec2<f32>(0.0); } // 8-bit zero.
    let fw = max(max(length(s.dx.xz), length(s.dy.xz)), 1e-4);
    let p = s.p.xz;
    let speed = length(flow);
    let rapids = smoothstep(1.2, 4.0, speed);
    if SURFACE_LOW_DETAIL {
        // Phones: one set of waves over a plain bed.
        let wave = water_waves(p, s.time, flow, rapids, depth, max(fw, 0.02), 0.0);
        let bed = DR_SOIL * 1.1 * (0.7 + 0.6 * warp_noise(p * 3.0));
        let low = mix(vec3<f32>(0.012, 0.034, 0.03), bed, exp(-depth * 1.6));
        return SurfaceOut(mix(low, vec3<f32>(0.68, 0.74, 0.75), clamp(wave.z, 0.0, 1.0)), normalize(vec3<f32>(-wave.x, 1.0, -wave.y)), mix(0.12, 0.6, clamp(wave.z, 0.0, 1.0)), 0.0, vec3<f32>(0.0));
    }
    var still: WaterMotion;
    let m = water_response(s.p, flow, depth, s.time, 0.0, still);
    // Broken water where it runs thin over the bank and the stones.
    let thin = (1.0 - smoothstep(0.03, 0.16, depth)) * smoothstep(0.5, 2.0, speed);
    let micro = water_waves(p, s.time, flow + m.turn * speed, rapids, depth, fw, m.foam + thin * 0.35);
    let slope = m.slope * (1.0 - smoothstep(0.1, 0.6, fw)) + micro.xy;
    let n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    // Down to the bed.
    let ray = refract(s.dir, n, 1.0 / 1.333);
    let down = max(-ray.y, 0.35);
    let path = depth / down;
    let bed_at = s.p + ray * path;
    let bed = dr_rock(vec3<f32>(bed_at.x, 0.0, bed_at.z), vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0, 1.0, 0.0), fw, 1.0).c * vec3<f32>(0.62, 0.6, 0.5);
    // Sunlight gathered by the ripples plays over a shallow bed.
    let c1 = warp_noise3(vec3<f32>(bed_at.xz * 2.6, s.time * 0.9));
    let c2 = warp_noise3(vec3<f32>(bed_at.zx * 3.1 + 7.0, s.time * 1.1));
    let web = pow(1.0 - abs(c1 + c2 - 1.0), 9.0) * smoothstep(0.02, 0.2, depth) * exp(-depth * 1.4) * warp_fade(0.12, fw);
    let through = exp(-vec3<f32>(0.95, 0.4, 0.42) * (path + depth));
    let body = vec3<f32>(0.012, 0.034, 0.03);
    var c = bed * (1.0 + 1.1 * web) * through + body * (1.0 - through);
    let foam = clamp(micro.z, 0.0, 1.0);
    c = mix(c, vec3<f32>(0.68, 0.74, 0.75), foam);
    return SurfaceOut(c, n, mix(0.07 + 0.08 * rapids, 0.6, foam), 0.0, vec3<f32>(0.0));
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    if s.kind == 2u {
        return dr_water(s);
    }
    if s.kind == 1u { return dr_ground_surface(s); }
    let n = dr_facet(s);
    let col = surface_corner(s).a.rgb;
    if s.kind == 3u {
        if s.uv0.y > 4.5 {
            // Bikes and helmets: smooth normals. 5 cloth and plastic, 6 paint,
            // 7 bare metal, 8 rubber.
            let f = u32(s.uv0.y + 0.5);
            let rough = select(select(select(0.72, 0.24, f == 6u), 0.3, f == 7u), 0.88, f == 8u);
            return SurfaceOut(col, s.n, rough, select(0.0, 1.0, f == 7u), vec3<f32>(0.0));
        }
        if s.uv0.y > 3.5 {
            let fw = max(max(length(s.dx), length(s.dy)), 1e-4);
            return dr_ice(s.p.xz, col, n, fw);
        }
        if s.uv0.y > 2.5 {
            // Stone: boulders and rocks.
            let fw = max(max(length(s.dx), length(s.dy)), 1e-4);
            var r: DrMat;
            if SURFACE_LOW_DETAIL { r = dr_rock_low(s.p, s.dx, s.dy, n, fw); } else { r = dr_rock(s.p, s.dx, s.dy, n, fw, 0.0); }
            let tint = clamp(col / DR_ROCK, vec3<f32>(0.25), vec3<f32>(3.0));
            return SurfaceOut(r.c * tint, warp_bump(n, s.dx, s.dy, r.h.y - r.h.x, r.h.z - r.h.x), r.r, 0.0, vec3<f32>(0.0));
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
