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
//            window, 4 roof tiles, 5 plaster, 6 wood).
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
    let rows = 0.5 + 0.5 * sin(across * 4.1);
    let ripe = warp_h21(plot + 17.0);
    var c = mix(hx_lin(vec3<f32>(0.82, 0.62, 0.22)), hx_lin(vec3<f32>(0.9, 0.76, 0.34)), ripe);
    c = mix(c, hx_lin(vec3<f32>(0.56, 0.6, 0.2)), step(0.82, ripe) * 0.7);
    c *= 0.84 + 0.2 * mix(0.5, rows, warp_fade(0.22, fw));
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

// Mountain rock: grey stone in ledges, lichen, snow on the heights.
fn hx_rock(p: vec3<f32>, n: vec3<f32>, fw: f32) -> HxGround {
    let ledge = fract(p.y * 0.35 + warp_noise(p.xz * 0.12) * 1.2);
    let strata = smoothstep(0.0, 0.12, ledge);
    var c = mix(hx_lin(vec3<f32>(0.27, 0.27, 0.27)), hx_lin(vec3<f32>(0.46, 0.44, 0.41)), warp_fbm(p.xz * 0.11 + p.y * 0.07, fw * 0.11));
    c *= 0.78 + 0.25 * strata;
    let lichen = smoothstep(0.6, 0.75, warp_noise(p.xz * 0.5 + p.y * 0.3)) * smoothstep(0.5, 0.9, n.y);
    c = mix(c, hx_lin(vec3<f32>(0.5, 0.52, 0.32)), lichen * 0.5);
    let flat_ = smoothstep(0.55, 0.85, n.y);
    let snowline = HX_SNOW + 6.0 * warp_noise(p.xz * 0.05);
    let snow = smoothstep(snowline - 2.0, snowline + 2.0, p.y) * mix(0.35, 1.0, flat_);
    c = mix(c, hx_lin(vec3<f32>(0.93, 0.95, 0.99)), snow);
    return HxGround(c, mix(0.8, 0.55, snow), strata * 0.5);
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
    let k = surface_corner(s);
    let a = k.a.xyz;
    let b = k.b.xyz;
    let up = hx_up(s);
    let p = s.p.xz;
    // Height-blended mix: each material's own relief decides the border,
    // so fields meet in ragged lines rather than smooth fades.
    var w = array<f32, 6>(a.x, a.y, a.z, b.x, b.y, b.z);
    var mats: array<HxGround, 6>;
    var total = 0.0;
    var c = vec3<f32>(0.0);
    var rough = 0.0;
    var h = 0.0;
    let jitter = warp_noise(p * 0.9) * 0.35;
    var top = 0.0;
    for (var k = 0; k < 5; k++) { top = max(top, w[k]); }
    for (var k = 0; k < 5; k++) {
        if w[k] < 0.01 { continue; }
        var m: HxGround;
        if k == 0 { m = hx_pasture(p, fw); }
        else if k == 1 { m = hx_forest(p, fw); }
        else if k == 2 { m = hx_clay(p, s.p.y, fw); }
        else if k == 3 { m = hx_wheat(p, fw, s.time); }
        else if k == 4 { m = hx_rock(s.p, up, fw); }
        else { m = hx_track(p, fw); }
        let wk = smoothstep(top - 0.45, top + 0.05, w[k] + (m.h - 0.25) * 0.45 + jitter * 0.3);
        c += m.c * wk;
        rough += m.rough * wk;
        h += m.h * wk;
        total += wk;
    }
    c /= max(total, 1e-3);
    rough /= max(total, 1e-3);
    // The beach: sand near the sea, wet and dark at the waterline; only
    // off the board's fields (the lake has a meadow shore).
    let field = b.z;
    let shore = HX_SAND_TOP + 0.5 * warp_noise(p * 0.08);
    let sand_c = hx_lin(vec3<f32>(0.86, 0.78, 0.6)) * (0.9 + 0.15 * warp_noise(p * 2.7));
    let sand = (1.0 - smoothstep(shore - 0.35, shore + 0.25, s.p.y)) * (1.0 - field);
    let wet = 1.0 - smoothstep(-0.05, 0.35, s.p.y);
    var sc = mix(sand_c, sand_c * vec3<f32>(0.55, 0.5, 0.42), wet);
    // Under water the sand fades into deep blue-green.
    sc = mix(sc, hx_lin(vec3<f32>(0.25, 0.34, 0.3)), smoothstep(-0.2, -4.0, s.p.y));
    c = mix(c, sc, sand);
    rough = mix(rough, mix(0.9, 0.35, wet), sand);
    // Every border of the board is a grassy verge with a cart track, so
    // the fields read as hexes and roads have somewhere to run.
    let edge = hx_border(p);
    let verge = (1.0 - smoothstep(0.9 + fw, 1.6 + fw * 2.0, edge)) * smoothstep(0.5, 0.95, field);
    let rut = (1.0 - smoothstep(0.25, 0.55 + fw, abs(edge - 0.55))) * verge;
    let track = hx_track(p, fw);
    c = mix(c, hx_lin(vec3<f32>(0.3, 0.42, 0.15)) * (0.85 + 0.3 * warp_noise(p * 3.0)), verge * 0.8);
    c = mix(c, track.c, rut * 0.75);
    // Steep slopes show bare rock and earth whatever the field.
    let steep = 1.0 - smoothstep(0.62, 0.8, up.y);
    let bare = hx_rock(s.p, up, fw);
    c = mix(c, bare.c * vec3<f32>(0.95, 0.9, 0.85), steep * (1.0 - sand) * (1.0 - b.y) * (1.0 - verge));
    let fine = warp_noise(p * 6.0) * warp_fade(0.15, fw);
    let n = warp_tilt(up, normalize(s.dx), normalize(s.dy), (fine - 0.5) * 0.18, (warp_noise(p * 6.0 + 9.1) - 0.5) * 0.18, 1.0 - sand * 0.6);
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
    // Sunlight caught by the ripples over the sand.
    let c1 = warp_noise3(vec3<f32>(p * 0.9, s.time * 0.7));
    let c2 = warp_noise3(vec3<f32>(p.yx * 1.1 + 7.0, s.time * 0.8));
    let web = pow(1.0 - abs(c1 + c2 - 1.0), 8.0) * exp(-depth * 0.6) * warp_fade(0.5, fw);
    c *= 1.0 + 0.8 * web;
    // Surf: bands of foam that run up the beach.
    let surf_line = 1.0 - smoothstep(0.0, 0.9, depth);
    let bands = 0.5 + 0.5 * sin(depth * 9.0 - s.time * 1.6 + warp_noise(p * 0.3) * 5.0);
    let foam = clamp(surf_line * smoothstep(0.45, 0.9, bands + warp_noise(p * 1.7) * 0.4) + wave.z * 0.5, 0.0, 1.0);
    c = mix(c, hx_lin(vec3<f32>(0.92, 0.95, 0.95)), foam * 0.85);
    return SurfaceOut(c * hx_clouds(p, s.time), n, mix(0.06, 0.7, foam), 0.0, vec3<f32>(0.0));
}

// Whitewashed walls: brushed lime, a little uneven, no wear.
fn hx_limewash(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let brush = warp_noise(uv * vec2<f32>(1.6, 7.0)) * warp_fade(0.1, fw);
    let c = tint * (0.9 + 0.08 * warp_noise(uv * 0.9) + 0.08 * brush);
    return WarpMat(c, 0.9, 0.0, 0.0);
}

fn hx_props(s: SurfaceIn) -> SurfaceOut {
    let n = hx_facet(s);
    let col = surface_corner(s).a.rgb;
    let finish = f32(u32(s.uv0.y + 0.5) >> 8u);
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    if finish > 1.5 && finish < 2.5 {
        // Markers that must read in any light: they glow in their colour.
        return SurfaceOut(col, n, 0.9, 0.0, col * 1.2);
    }
    if finish > 2.5 && finish < 3.5 {
        // A window: warm lamp light behind small panes.
        let g = fract(s.local.xy * 7.0 + s.local.zy * 7.0);
        let bar = step(0.12, min(g.x, g.y));
        return SurfaceOut(col * 0.2, n, 0.2, 0.0, col * bar * s.tint.x * 3.0);
    }
    let side = abs(n.y) < 0.7;
    let uv = select(s.p.xz, vec2<f32>(s.p.x + s.p.z, s.p.y), side);
    if finish > 3.5 && finish < 4.5 {
        let m = warp_tiles(uv * 1.6, col, fw * 1.6);
        return SurfaceOut(m.albedo, n, m.rough, 0.0, vec3<f32>(0.0));
    }
    if finish > 4.5 && finish < 5.5 {
        let m = hx_limewash(uv, col, fw);
        return SurfaceOut(m.albedo, n, m.rough, 0.0, vec3<f32>(0.0));
    }
    if finish > 5.5 && finish < 6.5 {
        let m = warp_wood(uv * 0.7, col, fw * 0.7);
        return SurfaceOut(m.albedo, n, m.rough, 0.0, vec3<f32>(0.0));
    }
    if finish > 6.5 {
        // Cloth: a plain weave, shaded over its folds, with some daylight
        // coming through from behind.
        let w = s.local.xy * 26.0;
        let weave = 0.5 + 0.25 * (sin(w.x) + sin(w.y));
        let c = col * mix(1.0, 0.86 + 0.22 * weave, warp_fade(0.2, fw));
        return SurfaceOut(c, hx_up(s), 0.92, 0.0, c * 0.06);
    }
    let glossy = finish > 0.5 && finish < 1.5;
    let grit = 0.94 + 0.1 * warp_h31(floor(s.p * 5.0));
    return SurfaceOut(col * select(grit, 1.0, glossy), n, select(0.88, 0.25, glossy), 0.0, vec3<f32>(0.0));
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
