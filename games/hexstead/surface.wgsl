// Hexstead's own surfaces.
//
//  1 ground  the island. Every vertex carries how much of each field it is
//            in uv.x (pasture, forest floor, clay: 5 bits each) and uv.y
//            (wheat, rock, and 1 on the board's fields). Vertex uvs keep
//            only about 16 bits, so no more than 15 go into one. Sand and
//            snow follow the height.
//  2 water   the sea and the lake. uv.x is the depth under the vertex in
//            metres; the engine's own waves move it.
//  3 props   houses, roofs, fences, boats, sheep: a colour per vertex, red
//            and green in uv.x (r + 256 g), blue and the finish in uv.y
//            (b + 256 finish: 0 matte, 1 glossy, 2 glowing marker, 3 lit
//            window, 4 roof tiles, 5 plaster, 6 wood, 7 cloth, 8 stone,
//            9 cobbles, 10 village green, 11 fleece and leaves, 12 cloud).
//  4 dice    ivory with sunk pips: +y shows 1, -y 6, +x 2, -x 5, +z 3, -z 4.
//
// Functions are prefixed hx_ (the file is compiled with the engine's
// shading code).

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

// Sea level is y = 0; the island's fields lie at about 3 m.
const HX_SAND_TOP: f32 = 1.35;
const HX_SNOW: f32 = 21.0;
// The board's hexes, as lib/terrain lays them out: corner radius in metres.
const HX_HEX: f32 = 24.0;

// Distance from p to the nearest border of the board's hex lattice.
fn hx_border(p: vec2<f32>) -> f32 {
    let q = (0.57735027 * p.x - p.y / 3.0) / HX_HEX;
    let r = (2.0 / 3.0 * p.y) / HX_HEX;
    let s = -q - r;
    var rq = round(q);
    var rr = round(r);
    let rs = round(s);
    let dq = abs(rq - q);
    let dr = abs(rr - r);
    let ds = abs(rs - s);
    if dq > dr && dq > ds { rq = -rr - rs; } else if dr > ds { rr = -rq - rs; }
    let c = vec2<f32>(HX_HEX * 1.7320508 * (rq + rr / 2.0), HX_HEX * 1.5 * rr);
    let d = abs(p - c);
    let inner = HX_HEX * 0.8660254;
    return inner - max(d.x, d.x * 0.5 + d.y * 0.8660254);
}

fn hx_bytes(u: f32) -> vec3<f32> {
    let i = u32(u + 0.5);
    return vec3<f32>(f32(i & 255u), f32((i >> 8u) & 255u), f32((i >> 16u) & 255u)) / 255.0;
}

fn hx_fives(u: f32) -> vec3<f32> {
    let i = u32(u + 0.5);
    return vec3<f32>(f32(i & 31u), f32((i >> 5u) & 31u), f32((i >> 10u) & 31u)) / 31.0;
}

fn hx_rgb(uv: vec2<f32>) -> vec3<f32> {
    let i = u32(uv.x + 0.5);
    let j = u32(uv.y + 0.5);
    return warp_srgb_to_linear(vec3<f32>(f32(i & 255u), f32((i >> 8u) & 255u), f32(j & 255u)) / 255.0);
}

// One corner's packed uv (engine: surface_corner blends the three): the
// ground's six weights in a and b, a prop's colour in a.
fn game_corner(kind: u32, uv: vec2<f32>) -> SurfaceCorner {
    let o = vec4<f32>(0.0);
    if kind == 1u { return SurfaceCorner(vec4<f32>(hx_fives(uv.x), 0.0), vec4<f32>(hx_fives(uv.y), 0.0), o, o); }
    if kind == 3u { return SurfaceCorner(vec4<f32>(hx_rgb(uv), 0.0), o, o, o); }
    return SurfaceCorner(o, o, o, o);
}

fn hx_lin(c: vec3<f32>) -> vec3<f32> { return warp_srgb_to_linear(c); }

// The facet's own normal, towards the eye.
fn hx_facet(s: SurfaceIn) -> vec3<f32> {
    let c = cross(s.dx, s.dy);
    let l = length(c);
    if l < 1e-12 { return s.n; }
    let n = c / l;
    return select(n, -n, dot(n, s.dir) > 0.0);
}

fn hx_up(s: SurfaceIn) -> vec3<f32> {
    let n = normalize(s.n);
    return select(n, -n, dot(n, s.dir) > 0.0);
}

// Value noise with its slope: x the value, yz the derivative. One look-up
// gives a relief and the normal that goes with it.
fn hx_relief(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = warp_h21(i);
    let b = warp_h21(i + vec2<f32>(1.0, 0.0));
    let c = warp_h21(i + vec2<f32>(0.0, 1.0));
    let d = warp_h21(i + vec2<f32>(1.0, 1.0));
    let k = a - b - c + d;
    return vec3<f32>(a + (b - a) * u.x + (c - a) * u.y + k * u.x * u.y, du * (vec2<f32>(b - a, c - a) + k * u.yx));
}

// The same in space, folded into ridges: x is 1 on the crest and 0 in the
// hollows, yzw its slope. For rock, whose faces look every way.
fn hx_ridge(p: vec3<f32>) -> vec4<f32> {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = warp_h31(i);
    let b = warp_h31(i + vec3<f32>(1.0, 0.0, 0.0));
    let c = warp_h31(i + vec3<f32>(0.0, 1.0, 0.0));
    let d = warp_h31(i + vec3<f32>(1.0, 1.0, 0.0));
    let e = warp_h31(i + vec3<f32>(0.0, 0.0, 1.0));
    let g = warp_h31(i + vec3<f32>(1.0, 0.0, 1.0));
    let h = warp_h31(i + vec3<f32>(0.0, 1.0, 1.0));
    let l = warp_h31(i + vec3<f32>(1.0, 1.0, 1.0));
    let near = mix(vec2<f32>(a, c), vec2<f32>(b, d), u.x);
    let far = mix(vec2<f32>(e, h), vec2<f32>(g, l), u.x);
    let rows = mix(near, far, u.z);
    let n = mix(rows.x, rows.y, u.y);
    let gx = mix(mix(b - a, d - c, u.y), mix(g - e, l - h, u.y), u.z);
    let gz = mix(far.x - near.x, far.y - near.y, u.y);
    let s = n * 2.0 - 1.0;
    return vec4<f32>(1.0 - abs(s), -2.0 * sign(s) * du * vec3<f32>(gx, rows.y - rows.x, gz));
}

// A normal bent by a relief that rises by `g` per metre.
fn hx_bend(n: vec3<f32>, g: vec3<f32>) -> vec3<f32> { return normalize(n - (g - n * dot(g, n))); }

struct HxGround { c: vec3<f32>, rough: f32, h: f32 };

// Lush pasture: two greens in drifts, clover, buttercups and daisies.
fn hx_pasture(p: vec2<f32>, fw: f32) -> HxGround {
    let drift = warp_fbm(p * 0.045, fw * 0.045);
    let patchy = warp_noise(p * 0.31);
    var c = mix(hx_lin(vec3<f32>(0.33, 0.52, 0.16)), hx_lin(vec3<f32>(0.47, 0.62, 0.2)), smoothstep(0.3, 0.75, drift));
    c *= 0.86 + 0.24 * patchy;
    let blades = warp_noise(p * vec2<f32>(5.0, 2.3)) * warp_fade(0.2, fw);
    c *= 0.92 + 0.16 * blades;
    let cell = floor(p * 1.7);
    let fl = warp_h21(cell);
    let dot_at = fract(p * 1.7) - 0.5 - (warp_h22(cell) - 0.5) * 0.6;
    let flower = (1.0 - smoothstep(0.05, 0.11, length(dot_at))) * step(0.86, fl) * warp_fade(0.6, fw) * smoothstep(0.35, 0.7, warp_noise(p * 0.07));
    let hue = select(hx_lin(vec3<f32>(0.95, 0.93, 0.85)), hx_lin(vec3<f32>(0.98, 0.78, 0.12)), fl > 0.93);
    c = mix(c, hue, flower);
    return HxGround(c, 0.92, blades * 0.3);
}

// Forest floor: needles, moss and shade.
fn hx_forest(p: vec2<f32>, fw: f32) -> HxGround {
    let moss = warp_fbm(p * 0.09, fw * 0.09);
    var c = mix(hx_lin(vec3<f32>(0.18, 0.2, 0.09)), hx_lin(vec3<f32>(0.26, 0.36, 0.12)), smoothstep(0.35, 0.7, moss));
    let litter = warp_noise(p * 3.1) * warp_fade(0.25, fw);
    c = mix(c, hx_lin(vec3<f32>(0.33, 0.24, 0.13)), smoothstep(0.62, 0.8, litter) * 0.7);
    return HxGround(c, 0.95, litter * 0.4);
}

// Clay pit: orange-red earth worked in terraces, darker where it is wet.
fn hx_clay(p: vec2<f32>, y: f32, fw: f32) -> HxGround {
    let band = fract(y * 0.9 + warp_noise(p * 0.2) * 0.4);
    let lay = smoothstep(0.0, 0.08, band) * (1.0 - smoothstep(0.82, 0.95, band));
    var c = mix(hx_lin(vec3<f32>(0.55, 0.25, 0.12)), hx_lin(vec3<f32>(0.75, 0.42, 0.22)), warp_fbm(p * 0.15, fw * 0.15));
    c *= 0.82 + 0.22 * lay;
    let crack = warp_cracks(p, 1.3, 0.04, fw, 0.6);
    c *= 1.0 - 0.3 * crack;
    let wet = smoothstep(0.55, 0.8, warp_noise(p * 0.11));
    c = mix(c, c * vec3<f32>(0.62, 0.55, 0.52), wet);
    return HxGround(c, mix(0.9, 0.45, wet), lay * 0.6 - crack * 0.4);
}

// Wheat in strips that change direction field by field, with tractor rows.
fn hx_wheat(p: vec2<f32>, fw: f32, time: f32) -> HxGround {
    let plot = floor(p / 23.0 + vec2<f32>(0.37, 0.71));
    let a = warp_h21(plot) * 3.14159;
    let dir = vec2<f32>(cos(a), sin(a));
    let along = dot(p, dir);
    let across = dot(p, vec2<f32>(-dir.y, dir.x));
    // Drilled rows 90 cm apart with dark earth between them, and single ears.
    let rows = smoothstep(0.12, 0.34, abs(fract(across * 1.11) - 0.5) * -1.0 + 0.5);
    let ears = warp_noise(vec2<f32>(across * 7.0, along * 3.4));
    let ripe = warp_h21(plot + 17.0);
    var c = mix(hx_lin(vec3<f32>(0.82, 0.62, 0.22)), hx_lin(vec3<f32>(0.9, 0.76, 0.34)), ripe);
    c = mix(c, hx_lin(vec3<f32>(0.56, 0.6, 0.2)), step(0.82, ripe) * 0.7);
    c *= mix(0.86, mix(0.5, 1.02, rows) * (0.66 + 0.58 * smoothstep(0.25, 0.7, ears)), warp_fade(0.3, fw));
    // Swaths: long streaks along the rows, dense here and thin there.
    let swath = warp_noise(vec2<f32>(across * 1.1, along * 0.16));
    c *= 0.74 + 0.5 * swath;
    let gust = warp_noise(vec2<f32>(along * 0.05, across * 0.05) + vec2<f32>(0.0, 0.0));
    c *= 0.9 + 0.18 * gust;
    // Wind runs over the ears in bright waves.
    let wind = warp_noise(p * vec2<f32>(0.16, 0.1) - time * vec2<f32>(0.75, 0.3));
    c *= 0.88 + 0.34 * smoothstep(0.35, 0.85, wind);
    let edge = fract(p / 23.0 + vec2<f32>(0.37, 0.71));
    let hedge = 1.0 - smoothstep(0.0, 0.025 + fw * 0.05, min(min(edge.x, 1.0 - edge.x), min(edge.y, 1.0 - edge.y)));
    c = mix(c, hx_lin(vec3<f32>(0.22, 0.32, 0.1)), hedge * 0.85);
    return HxGround(c, 0.85, rows * 0.4 + hedge);
}

// Mountain rock: broken grey stone in tilted beds, darker in its clefts,
// lichen on the ledges, snow where the heights lie flat enough to hold it.
// `slope` is the rock's own relief for the normal.
struct HxRock { c: vec3<f32>, rough: f32, slope: vec3<f32> };
fn hx_rock(p: vec3<f32>, n: vec3<f32>, fw: f32) -> HxRock {
    // Taller than wide: rock breaks into buttresses. The beds tilt.
    let q = vec3<f32>(p.x, p.y * 0.55 + p.x * 0.18, p.z);
    let big = hx_ridge(q * 0.26);
    let mid = hx_ridge(q * 0.7 + 7.3);
    let kf = warp_fade(0.45, fw);
    var small = vec4<f32>(0.5, 0.0, 0.0, 0.0);
    if kf > 0.0 { small = mix(small, hx_ridge(q * 2.1 + 3.1), kf); }
    var slope = big.yzw * (0.26 * 1.5) + mid.yzw * (0.7 * 0.5) + small.yzw * (2.1 * 0.13);
    let bed = warp_noise(vec2<f32>(dot(p, vec3<f32>(0.32, 1.0, 0.18)) * 0.8, (p.x + p.z) * 0.05));
    let cleft = big.x * 0.45 + mid.x * 0.35 + small.x * 0.2;
    var c = mix(hx_lin(vec3<f32>(0.36, 0.35, 0.35)), hx_lin(vec3<f32>(0.56, 0.52, 0.47)), bed);
    c *= 0.5 + 0.8 * cleft;
    let lie = smoothstep(0.5, 0.85, n.y);
    let lichen = smoothstep(0.55, 0.8, warp_noise(p.xz * 0.45 + 3.0)) * lie;
    c = mix(c, hx_lin(vec3<f32>(0.42, 0.45, 0.25)), lichen * 0.55);
    // Snow fills the clefts first and leaves the crests bare.
    let deep = smoothstep(HX_SNOW - 5.0, HX_SNOW + 5.0, p.y + (0.5 - cleft) * 7.0 + (n.y - 0.7) * 12.0);
    let snow = smoothstep(0.35, 0.6, deep);
    c = mix(c, hx_lin(vec3<f32>(0.9, 0.93, 0.98)), snow);
    slope *= 1.0 - 0.8 * snow;
    return HxRock(c, mix(0.86, 0.6, snow), slope);
}

// A beaten track of the island's own earth.
fn hx_track(p: vec2<f32>, fw: f32) -> HxGround {
    var c = hx_lin(vec3<f32>(0.5, 0.42, 0.3)) * (0.85 + 0.25 * warp_noise(p * 1.3));
    let stones = warp_cells(p * 2.2);
    c *= 0.9 + 0.2 * smoothstep(0.1, 0.4, stones.x) * warp_fade(0.3, fw);
    return HxGround(c, 0.9, stones.x * 0.3);
}

// The shadows of small clouds that drift over the island and the sea.
fn hx_clouds(p: vec2<f32>, time: f32) -> f32 {
    let q = p * 0.0085 - time * vec2<f32>(0.016, 0.006);
    let n = warp_noise(q) * 0.65 + warp_noise(q * 2.3 + 5.0) * 0.35;
    return 1.0 - 0.38 * smoothstep(0.56, 0.72, n);
}

fn hx_ground(s: SurfaceIn) -> SurfaceOut {
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    let corner = surface_corner(s);
    let a = corner.a.xyz;
    let b = corner.b.xyz;
    let field = b.z;
    let up = hx_up(s);
    let p = s.p.xz;
    let shore = HX_SAND_TOP + 0.5 * warp_noise(p * 0.08);
    // Sand near the sea, only off the board's fields.
    let sand = (1.0 - smoothstep(shore - 0.35, shore + 0.25, s.p.y)) * (1.0 - field);
    var c = vec3<f32>(0.0);
    var rough = 0.9;
    var n = up;
    if sand < 0.995 {
        // Height-blended mix: each material's own relief decides the border,
        // so fields meet in ragged lines rather than smooth fades. Only the
        // materials that are here are worked out.
        let top = max(max(max(a.x, a.y), max(a.z, b.x)), b.y);
        let jitter = warp_noise(p * 0.9) * 0.1;
        var total = 0.0;
        rough = 0.0;
        let low = max(top - 0.45, 0.01);
        if a.x > low * 0.5 {
            let m = hx_pasture(p, fw);
            let w = smoothstep(top - 0.45, top + 0.05, a.x + (m.h - 0.25) * 0.45 + jitter);
            c += m.c * w; rough += m.rough * w; total += w;
        }
        if a.y > low * 0.5 {
            let m = hx_forest(p, fw);
            let w = smoothstep(top - 0.45, top + 0.05, a.y + (m.h - 0.25) * 0.45 + jitter);
            c += m.c * w; rough += m.rough * w; total += w;
        }
        if a.z > low * 0.5 {
            let m = hx_clay(p, s.p.y, fw);
            let w = smoothstep(top - 0.45, top + 0.05, a.z + (m.h - 0.25) * 0.45 + jitter);
            c += m.c * w; rough += m.rough * w; total += w;
        }
        if b.x > low * 0.5 {
            let m = hx_wheat(p, fw, s.time);
            let w = smoothstep(top - 0.45, top + 0.05, b.x + (m.h - 0.25) * 0.45 + jitter);
            c += m.c * w; rough += m.rough * w; total += w;
        }
        c /= max(total, 1e-3);
        rough /= max(total, 1e-3);
        // Tufts and clods: a gentle roll of the turf that the low sun shows.
        let tuft = hx_relief(p * 0.8);
        n = hx_bend(up, vec3<f32>(tuft.y, 0.0, tuft.z) * (0.8 * 0.22));
        c *= 0.88 + 0.24 * tuft.x;
        // Rock on the massifs, and wherever the ground is steep.
        let steep = (1.0 - smoothstep(0.5, 0.74, up.y)) * 0.9;
        let edge = hx_border(p);
        let verge = (1.0 - smoothstep(0.9 + fw, 1.6 + fw * 2.0, edge)) * smoothstep(0.5, 0.95, field);
        let bare = max(b.y, steep) * (1.0 - verge);
        if bare > 0.02 {
            let r = hx_rock(s.p, up, fw);
            let w = smoothstep(0.3, 0.62, bare + (tuft.x - 0.5) * 0.35);
            c = mix(c, r.c, w);
            rough = mix(rough, r.rough, w);
            n = normalize(mix(n, hx_bend(up, r.slope), w));
        }
        // Every border of the board is a grassy verge with a cart track, so
        // the fields read as hexes and roads have somewhere to run.
        if verge > 0.0 {
            let rut = (1.0 - smoothstep(0.25, 0.55 + fw, abs(edge - 0.55))) * verge;
            c = mix(c, hx_lin(vec3<f32>(0.3, 0.42, 0.15)) * (0.85 + 0.3 * warp_noise(p * 3.0)), verge * 0.8);
            c = mix(c, hx_track(p, fw).c, rut * 0.75);
        }
        // The lake's margin: wet earth and pebbles at the waterline.
        let mud = (1.0 - smoothstep(2.0, 2.5, s.p.y + tuft.x * 0.3)) * smoothstep(0.7, 0.95, a.x) * field;
        c = mix(c, hx_lin(vec3<f32>(0.33, 0.29, 0.2)) * (0.75 + 0.5 * tuft.x), mud);
        rough = mix(rough, 0.6, mud);
    }
    if sand > 0.005 {
        let wet = 1.0 - smoothstep(-0.05, 0.35, s.p.y);
        // Ripples the wind and the tide leave, across the shore.
        let ripple = hx_relief(vec2<f32>(p.x * 0.35 + p.y * 0.2, p.y * 1.5 - p.x * 0.6));
        var sc = hx_lin(vec3<f32>(0.84, 0.75, 0.56)) * (0.86 + 0.16 * ripple.x + 0.1 * warp_noise(p * 2.7));
        sc = mix(sc, sc * vec3<f32>(0.55, 0.5, 0.42), wet);
        // Under water the sand fades into deep blue-green.
        sc = mix(sc, hx_lin(vec3<f32>(0.25, 0.34, 0.3)), smoothstep(-0.2, -4.0, s.p.y));
        c = mix(c, sc, sand);
        rough = mix(rough, mix(0.9, 0.5, wet), sand);
        let k = 0.1 * warp_fade(0.4, fw);
        n = normalize(mix(n, hx_bend(up, vec3<f32>(ripple.y * 0.35 - ripple.z * 0.6, 0.0, ripple.y * 0.2 + ripple.z * 1.5) * k), sand));
    }
    return SurfaceOut(c * hx_clouds(p, s.time), n, rough, 0.0, vec3<f32>(0.0));
}

// The sea and the lake: turquoise over sand, dark blue in the deep, with the
// engine's waves and a line of foam where they break.
fn hx_water(s: SurfaceIn) -> SurfaceOut {
    let depth = max(s.uv0.x * s.bary.x + s.uv1.x * s.bary.y + s.uv2.x * s.bary.z, 0.0);
    let fw = max(max(length(s.dx.xz), length(s.dy.xz)), 1e-4);
    let p = s.p.xz;
    let wave = water_waves(p * 0.6, s.time, vec2<f32>(0.0), 0.0, depth, fw * 0.6, 0.0);
    let slope = wave.xy * (0.7 + 0.6 * smoothstep(1.0, 10.0, depth));
    let n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    let shallow = hx_lin(vec3<f32>(0.25, 0.75, 0.72));
    let mid = hx_lin(vec3<f32>(0.04, 0.42, 0.55));
    let deep = hx_lin(vec3<f32>(0.01, 0.1, 0.24));
    var c = mix(shallow, mid, smoothstep(0.3, 3.5, depth));
    c = mix(c, deep, smoothstep(3.0, 16.0, depth));
    // Sunlight caught by the ripples over the sand (gone 6 m down).
    if depth < 6.0 {
        let c1 = warp_noise3(vec3<f32>(p * 0.9, s.time * 0.7));
        let c2 = warp_noise3(vec3<f32>(p.yx * 1.1 + 7.0, s.time * 0.8));
        let web = pow(1.0 - abs(c1 + c2 - 1.0), 8.0) * exp(-depth * 0.6) * warp_fade(0.5, fw);
        c *= 1.0 + 0.8 * web;
    }
    // Surf: bands of foam that run up the beach.
    let surf_line = 1.0 - smoothstep(0.0, 0.9, depth);
    var foam = clamp(wave.z * 0.5, 0.0, 1.0);
    if surf_line > 0.0 {
        let bands = 0.5 + 0.5 * sin(depth * 9.0 - s.time * 1.6 + warp_noise(p * 0.3) * 5.0);
        foam = clamp(foam + surf_line * smoothstep(0.45, 0.9, bands + warp_noise(p * 1.7) * 0.4), 0.0, 1.0);
    }
    c = mix(c, hx_lin(vec3<f32>(0.92, 0.95, 0.95)), foam * 0.85);
    return SurfaceOut(c * hx_clouds(p, s.time), n, mix(0.06, 0.7, foam), 0.0, vec3<f32>(0.0));
}

// Whitewashed walls: brushed lime, a little uneven, no wear.
fn hx_limewash(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let brush = warp_noise(uv * vec2<f32>(1.6, 7.0)) * warp_fade(0.1, fw);
    let c = tint * (0.9 + 0.08 * warp_noise(uv * 0.9) + 0.08 * brush);
    return WarpMat(c, 0.9, 0.0, 0.0);
}

// Roof tiles in courses: every tile its own shade, a shadow under each lip.
struct HxProp { c: vec3<f32>, rough: f32, g: vec2<f32> };
fn hx_roof(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> HxProp {
    let k = warp_fade(0.16, fw);
    let row = floor(uv.y / 0.34);
    let fy = fract(uv.y / 0.34);
    let x = uv.x / 0.3 + 0.5 * (row - 2.0 * floor(row * 0.5));
    let id = warp_h21(vec2<f32>(floor(x), row));
    let fx = fract(x);
    let old = warp_noise(uv * 0.55 + 3.0);
    var c = tint * (0.78 + 0.34 * mix(0.5, id, k) + 0.2 * (old - 0.5));
    let lip = (1.0 - smoothstep(0.0, 0.22, fy)) * k;
    let gap = (1.0 - smoothstep(0.0, 0.1, min(fx, 1.0 - fx))) * k;
    c *= 1.0 - 0.5 * lip - 0.3 * gap;
    return HxProp(c, 0.74, vec2<f32>(cos(fx * 3.14159) * 0.35, 0.22) * k);
}

// Stone in courses with pale joints, each block its own tone.
fn hx_stone(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> HxProp {
    let k = warp_fade(0.3, fw);
    let row = floor(uv.y / 0.42);
    let fy = fract(uv.y / 0.42);
    let w = 0.6 + 0.35 * warp_h11(row + 0.5);
    let x = uv.x / w + warp_h11(row * 1.7 + 4.0);
    let id = warp_h21(vec2<f32>(floor(x), row));
    let fx = fract(x);
    let e = vec2<f32>(min(fx, 1.0 - fx) * w, min(fy, 1.0 - fy) * 0.42);
    let joint = (1.0 - smoothstep(0.015, 0.055, min(e.x, e.y))) * k;
    var c = tint * (0.8 + 0.34 * mix(0.5, id, k)) * (0.88 + 0.24 * warp_noise(uv * 2.3));
    c = mix(c, tint * 0.5, joint * 0.75);
    return HxProp(c, 0.86, vec2<f32>(0.0));
}

// Round cobbles set in earth.
fn hx_cobble(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> HxProp {
    let k = warp_fade(0.3, fw);
    let cell = warp_cells(uv * 2.1);
    let dome = 1.0 - smoothstep(0.12, 0.62, cell.x);
    let c = tint * mix(0.95, 0.5 + 0.62 * dome, k) * (0.86 + 0.28 * mix(0.5, cell.z, k));
    return HxProp(c, 0.8, vec2<f32>(0.0));
}

fn hx_props(s: SurfaceIn) -> SurfaceOut {
    let n = hx_facet(s);
    let col = surface_corner(s).a.rgb;
    let finish = u32(s.uv0.y + 0.5) >> 8u;
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    let dark = vec3<f32>(0.0);
    // The face's own frame: along its courses and up the slope.
    let flat_ = abs(n.y) > 0.97;
    let t = select(normalize(vec3<f32>(n.z, 0.0, -n.x) + vec3<f32>(1e-5, 0.0, 0.0)), vec3<f32>(1.0, 0.0, 0.0), flat_);
    let up = cross(n, t);
    let uv = vec2<f32>(dot(s.p, t), dot(s.p, up));
    switch finish {
        case 2u: {
            // Markers that must read in any light: they glow in their colour.
            return SurfaceOut(col, n, 0.9, 0.0, col * 1.2);
        }
        case 3u: {
            // A window: warm lamp light behind small panes.
            let g = fract(uv * 3.1);
            let bar = step(0.13, min(g.x, g.y));
            return SurfaceOut(col * 0.2, n, 0.5, 0.0, col * mix(0.8, bar, warp_fade(0.3, fw)) * s.tint.x * 3.0);
        }
        case 4u: {
            let m = hx_roof(uv, col, fw);
            return SurfaceOut(m.c, normalize(n + t * m.g.x + up * m.g.y), m.rough, 0.0, dark);
        }
        case 5u: {
            let m = hx_limewash(uv, col, fw);
            return SurfaceOut(m.albedo, n, m.rough, 0.0, dark);
        }
        case 6u: {
            // Boards run along the thing itself, so a ship's planks sail
            // with it.
            let own = select(vec2<f32>(s.local.x + s.local.z, s.local.y), s.local.xz, abs(n.y) > 0.7);
            let m = warp_wood(own * 0.7, col, fw * 0.7);
            return SurfaceOut(m.albedo, n, max(m.rough, 0.6), 0.0, dark);
        }
        case 7u: {
            // Cloth: a plain weave, shaded over its folds, with some daylight
            // coming through from behind.
            let w = s.local.xy * 26.0;
            let weave = 0.5 + 0.25 * (sin(w.x) + sin(w.y));
            let c = col * mix(1.0, 0.86 + 0.22 * weave, warp_fade(0.2, fw));
            return SurfaceOut(c, hx_up(s), 0.92, 0.0, c * 0.06);
        }
        case 8u: {
            let m = hx_stone(uv, col, fw);
            return SurfaceOut(m.c, n, m.rough, 0.0, dark);
        }
        case 9u: {
            let m = hx_cobble(s.p.xz, col, fw);
            return SurfaceOut(m.c, n, m.rough, 0.0, dark);
        }
        case 10u: {
            let m = hx_pasture(s.p.xz, fw);
            let tuft = hx_relief(s.p.xz * 0.8);
            return SurfaceOut(m.c * (0.88 + 0.24 * tuft.x), hx_bend(n, vec3<f32>(tuft.y, 0.0, tuft.z) * 0.18), m.rough, 0.0, dark);
        }
        case 11u: {
            // A fleece, leaves, straw: soft lumps, lit round.
            let q = s.local * 5.5;
            let lump = warp_noise3(q);
            let c = col * (0.7 + 0.5 * lump);
            let e = vec3<f32>(lump, warp_noise3(q.yzx + 5.0), warp_noise3(q.zxy + 9.0)) - 0.5;
            return SurfaceOut(c, normalize(hx_up(s) + e * 0.7 * warp_fade(0.25, fw)), 0.95, 0.0, dark);
        }
        case 12u: {
            // The thunderhead: pale billows over a slate base. Light that
            // got lost inside comes out again, so its shade is never black.
            let up2 = hx_up(s);
            let q = s.local * 0.55;
            let e = vec3<f32>(warp_noise3(q), warp_noise3(q.yzx + 5.0), warp_noise3(q.zxy + 9.0)) - 0.5;
            let f = vec3<f32>(warp_noise3(q * 2.7), warp_noise3(q.yzx * 2.7 + 5.0), warp_noise3(q.zxy * 2.7 + 9.0)) - 0.5;
            let high = smoothstep(-1.5, 7.0, s.local.y + e.x * 3.0);
            let c = col * mix(vec3<f32>(0.16, 0.18, 0.22), vec3<f32>(0.95, 0.96, 1.0), high);
            return SurfaceOut(c, normalize(up2 + e * 0.9 + f * 0.6), 1.0, 0.0, c * 0.1);
        }
        default: {}
    }
    let glossy = finish == 1u;
    let grit = 0.94 + 0.1 * warp_h31(floor(s.local * 5.0));
    return SurfaceOut(col * select(grit, 1.0, glossy), n, select(0.88, 0.25, glossy), 0.0, dark);
}

// One die (lib/die): polished ivory with glossy lacquer in the bowls that
// are cut out for the pips. The uvs hold the distance from the pip's middle
// over its radius and the depth in its bowl (+2 on the red one).
fn hx_dice(s: SurfaceIn) -> SurfaceOut {
    let uv = s.uv0 * s.bary.x + s.uv1 * s.bary.y + s.uv2 * s.bary.z;
    let red = uv.y > 1.5;
    let depth = clamp(uv.y - select(0.0, 2.0, red), 0.0, 1.0);
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005) / max(s.scale, 1e-3) / 0.088;
    let paint = 1.0 - smoothstep(0.97 - fw * 0.5, 0.97 + fw * 0.5, uv.x);
    // Ivory with faint, wide growth bands.
    let q = s.local * 5.0;
    let bands = warp_noise(vec2<f32>(q.x + q.z * 0.6, q.y * 0.35 + q.z)) * 0.6 + warp_noise(vec2<f32>(q.y * 3.0 + q.x, q.z * 3.0)) * 0.4;
    let ivory = mix(hx_lin(vec3<f32>(0.93, 0.86, 0.72)), hx_lin(vec3<f32>(0.97, 0.93, 0.84)), bands);
    let ink = select(hx_lin(vec3<f32>(0.10, 0.09, 0.10)), hx_lin(vec3<f32>(0.74, 0.07, 0.05)), red);
    // Less sky reaches the bottom of a bowl.
    let c = mix(ivory, ink * (1.0 - 0.45 * depth), paint);
    return SurfaceOut(c, s.n, mix(0.13, 0.16, paint), 0.0, vec3<f32>(0.0));
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    if s.kind == 1u { return hx_ground(s); }
    if s.kind == 2u { return hx_water(s); }
    if s.kind == 3u { return hx_props(s); }
    if s.kind == 4u { return hx_dice(s); }
    return SurfaceOut(s.tint, s.n, s.rough, s.metal, vec3<f32>(0.0));
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
