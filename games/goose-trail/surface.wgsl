// Goose Trail: knitted wool, dressed stone, old timber, tiles, plaster,
// hedges, the gravel path through the meadow, the lake and the mountains.
// Kinds are named in the models (tools/sculpt/isle.py, extras.warpSurface).
//
//  1 knit (the player's colour)  2 entity's own colour   3 lake (uv.x depth)
//  4 carved stone   5 ground (uv.x distance to the path)  6 mountain
//  7 gold   8 bronze   9 timber   10 roof tile (uv: one per tile)
// 11 plaster   12 hedge twigs   13 pale slab   14 goose slab   15 lit window
// 16 iron   17 bone   18 marble   19 hedge leaf (uv: id, along)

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

fn gt_uv(p: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let a = abs(n);
    if a.y > 0.6 { return p.xz; }
    if a.x > a.z { return p.zy; }
    return p.xy;
}
// Slope of dressed stone: chisel grain, pits and worn hollows.
fn gt_stone_slope(uv: vec2<f32>, fw: f32) -> vec2<f32> {
    var g = warp_fbmd(uv * 9.0, fw * 9.0).yz * 0.090 + warp_noised(uv * 2.3).yz * 0.0138;
    let near = warp_fade(0.022, fw);
    if near > 0.0 {
        let pit = warp_noised(uv * 46.0);
        let t = clamp((pit.x - 0.62) / 0.18, 0.0, 1.0);
        g -= pit.yz * (6.0 * t * (1.0 - t) / 0.18 * 46.0 * 0.0035 * near);
    }
    return g;
}
fn gt_bump_n(n: vec3<f32>, uv: vec2<f32>, fw: f32, k: f32) -> vec3<f32> {
    let g = gt_stone_slope(uv, fw);
    let a = abs(n);
    var t1 = vec3<f32>(1.0, 0.0, 0.0);
    var t2 = vec3<f32>(0.0, 0.0, 1.0);
    if a.y <= 0.6 {
        t2 = vec3<f32>(0.0, 1.0, 0.0);
        if a.x > a.z { t1 = vec3<f32>(0.0, 0.0, 1.0); }
    }
    return warp_tilt(n, t1, t2, g.x, g.y, k);
}

fn gt_knit(s: SurfaceIn, fw: f32) -> SurfaceOut {
    // Ribs of knitted stitches in the model's own metres.
    let q = vec2<f32>(atan2(s.local.x, s.local.z - 0.19) * 0.09, s.local.y) * 95.0;
    let k = warp_fade(0.012, fw);
    let rib = abs(fract(q.x) - 0.5);
    let v = fract(q.y * 0.8 + rib * 1.1);
    let stitch = mix(0.6, smoothstep(0.0, 0.35, v) * (1.0 - smoothstep(0.75, 1.0, v)) * (0.45 + 1.1 * rib), k);
    let fuzz = mix(0.5, warp_noise3(s.local * 260.0), warp_fade(0.006, fw));
    let wear = warp_noise3(s.local * 11.0);
    let col = s.tint * (0.42 + 0.72 * stitch) * (0.86 + 0.28 * fuzz) * (0.88 + 0.24 * wear);
    return SurfaceOut(col, normalize(s.n), 0.95, 0.0, vec3<f32>(0.0));
}

fn gt_carved(s: SurfaceIn, fw: f32) -> SurfaceOut {
    let n = normalize(s.n);
    let uv = gt_uv(s.p, s.n);
    let block = warp_h31(floor(s.p * vec3<f32>(2.6, 4.0, 2.6)));
    let big = warp_fbm(uv * 1.5, fw * 1.5);
    let fine = warp_fbm(uv * 13.0, fw * 13.0);
    var col = mix(vec3<f32>(0.135, 0.122, 0.100), vec3<f32>(0.300, 0.270, 0.222), big) * (0.74 + 0.5 * fine) * (0.90 + 0.2 * block);
    let low = 1.0 - smoothstep(0.0, 0.35, s.p.y);
    col *= 1.0 - 0.35 * low * big;
    let moss = smoothstep(0.52, 0.68, warp_noise(s.p.xz * 1.7 + s.p.y * 1.3) + low * 0.12) * clamp(n.y + 0.4, 0.0, 1.0);
    col = mix(col, vec3<f32>(0.058, 0.082, 0.020) * (0.7 + fine * 0.6), moss * 0.6);
    return SurfaceOut(col, gt_bump_n(n, uv, fw, 1.0), 0.76 + fine * 0.18, 0.0, vec3<f32>(0.0));
}

fn gt_slab(s: SurfaceIn, fw: f32, goose: bool) -> SurfaceOut {
    let n = normalize(s.n);
    let uv = gt_uv(s.p, s.n);
    let big = warp_fbm(uv * 1.9, fw * 1.9);
    let fine = warp_fbm(uv * 12.0, fw * 12.0);
    let cell = warp_noise(s.p.xz * 0.55);
    var col = mix(vec3<f32>(0.255, 0.225, 0.178), vec3<f32>(0.430, 0.388, 0.318), big);
    if goose { col = mix(vec3<f32>(0.048, 0.072, 0.078), vec3<f32>(0.115, 0.150, 0.150), big); }
    let vein = 1.0 - smoothstep(0.0, 0.05, abs(warp_fbm(uv * vec2<f32>(1.3, 3.1) + 4.0, fw * 3.0) - 0.5));
    col = mix(col, select(vec3<f32>(0.20, 0.15, 0.095), vec3<f32>(0.55, 0.38, 0.14), goose), vein * 0.4);
    col *= (0.78 + 0.44 * fine) * (0.86 + 0.28 * cell);
    let side = 1.0 - smoothstep(0.55, 0.9, n.y);
    col = mix(col, vec3<f32>(0.055, 0.060, 0.026), side * 0.6 * smoothstep(0.35, 0.6, warp_noise(s.p.xz * 3.0)));
    col *= 1.0 - 0.7 * warp_cracks(uv, 0.7, 0.005, fw, 0.25);
    return SurfaceOut(col, gt_bump_n(n, uv, fw, 0.8), select(0.72, 0.60, goose) + fine * 0.14, 0.0, vec3<f32>(0.0));
}

fn gt_ground(s: SurfaceIn, fw: f32, d: f32) -> SurfaceOut {
    let q = s.p.xz;
    let big = warp_fbm(q * 0.23, fw * 0.23);
    let mid = warp_fbm(q * 1.7, fw * 1.7);
    let fine = warp_fbm(q * 13.0, fw * 13.0);
    var grass = mix(vec3<f32>(0.036, 0.066, 0.012), vec3<f32>(0.090, 0.128, 0.027), mid) * (0.58 + fine * 0.8);
    grass = mix(grass, vec3<f32>(0.150, 0.135, 0.045), smoothstep(0.55, 0.78, big) * 0.45);
    let edge = d + (mid - 0.5) * 0.55 + (fine - 0.5) * 0.18;
    let path = 1.0 - smoothstep(0.44, 0.62, edge);
    let trod = 1.0 - smoothstep(0.55, 1.05, edge);
    let h = s.p.y + (mid - 0.5) * 0.10;
    let beach = 1.0 - smoothstep(-0.13, -0.03, h);
    // Gravel: rounded stones in sand, thinning out into the grass.
    var gravel = vec3<f32>(0.0);
    if path + beach > 0.0 {
        let c = warp_cells(q * 15.0);
        let near = warp_fade(0.07, fw);
        let peb = mix(0.55, smoothstep(0.02, 0.22, c.y), near);
        let tone = mix(0.5, c.z, near);
        gravel = mix(vec3<f32>(0.150, 0.125, 0.090), mix(vec3<f32>(0.185, 0.165, 0.135), vec3<f32>(0.385, 0.345, 0.285), tone), peb) * (0.80 + 0.4 * mid);
    }
    var col = mix(grass, vec3<f32>(0.120, 0.092, 0.055) * (0.7 + 0.6 * fine), trod * 0.55);
    col = mix(col, gravel, path);
    // Sand and shingle at the water, dark where it is wet.
    let sand = mix(vec3<f32>(0.225, 0.185, 0.125), gravel, smoothstep(0.42, 0.62, mid)) * (0.85 + 0.3 * fine);
    col = mix(col, sand, beach);
    let wet = 1.0 - smoothstep(-0.27, -0.20, h);
    col *= 1.0 - 0.5 * wet;
    // The far shore is forest floor.
    let far = smoothstep(46.0, 52.0, length(q));
    col = mix(col, vec3<f32>(0.075, 0.092, 0.030) * (0.6 + mid), far);
    let g = warp_fbmd(q * 6.0, fw * 6.0).yz * 6.0;
    let n = warp_tilt(normalize(s.n), vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), g.x, g.y, 0.045);
    return SurfaceOut(col, n, mix(0.92, 0.70, wet), 0.0, vec3<f32>(0.0));
}

fn gt_lake(s: SurfaceIn, fw: f32, depth: f32) -> SurfaceOut {
    // The bed as the ground shader paints it, seen through the water.
    let mid = warp_fbm(s.p.xz * 1.7, fw * 1.7);
    let stones = warp_cells(s.p.xz * 5.0);
    let bed = mix(vec3<f32>(0.110, 0.092, 0.058), vec3<f32>(0.150, 0.135, 0.100), mid) * (0.75 + 0.5 * mix(0.5, stones.z, warp_fade(0.2, fw)));
    let w = warp_water(s.p, normalize(s.dir), light.sun_dir.xyz, s.time, fw, depth, bed, vec3<f32>(0.010, 0.050, 0.058));
    // A lake this calm laps: a pale line of foam, and at the edge the
    // film of water is too thin and broken to mirror the sun.
    return SurfaceOut(w.albedo * (1.0 - 0.86 * w.foam), w.normal, mix(0.92, w.rough, smoothstep(0.02, 0.10, depth)), 0.0, vec3<f32>(0.0));
}

// Crags: x the height, yzw its slope along a.x, a.y and up.
fn gt_crag(a: vec2<f32>, y: f32, fw: f32) -> vec4<f32> {
    let p = vec2<f32>(a.x, a.y + y * 0.8) * 0.19;
    let r = warp_fbmd(p, fw * 0.19);
    let ridge = -2.0 * sign(r.x - 0.5) * r.yz * 0.19;
    var out = vec4<f32>(1.0 - abs(r.x * 2.0 - 1.0), ridge, ridge.y * 0.8) * 0.7;
    let near = warp_fade(1.2, fw);
    if near > 0.0 {
        let f = warp_noised(vec2<f32>(p.x - p.y, p.x * 0.7 + p.y) * 4.3 + y * 0.2);
        let v = mix(0.5, f.x, near);
        let s = -2.0 * sign(v - 0.5) * near;
        let g = vec2<f32>(f.y + 0.7 * f.z, f.z - f.y) * (4.3 * 0.19 * s);
        out += vec4<f32>(1.0 - abs(v * 2.0 - 1.0), g, g.y * 0.8 + (f.y + f.z) * 0.2 * s) * 0.3;
    } else {
        out.x += 0.3;
    }
    return out;
}

fn gt_mountain(s: SurfaceIn, fw: f32) -> SurfaceOut {
    // Crags and gullies the mesh is too coarse for, down to a few metres.
    let q = s.p;
    let a = vec2<f32>(q.x + q.z * 0.35, q.z - q.x * 0.35);
    let crag = gt_crag(a, q.y, fw);
    let h0 = crag.x;
    let g = vec3<f32>(crag.y - 0.35 * crag.z, crag.w, crag.z + 0.35 * crag.y);
    // The mesh is coarse: along a crest its smooth normal, and the crags on
    // it, may point away from the eye, which would draw a black rim.
    let d = normalize(s.dir);
    let flat_ = normalize(normalize(s.n) - d * max(dot(normalize(s.n), d) + 0.08, 0.0));
    let t = normalize(flat_ - (g - flat_ * dot(g, flat_)) * 1.9);
    let n = normalize(t - d * max(dot(t, d) + 0.05, 0.0));
    let rough = warp_fbm(vec2<f32>(q.x + q.z, q.y * 2.2) * 0.22, fw * 0.3);
    // Beds of rock, slightly tilted, one paler than the next.
    let bed = q.y * 0.55 + (q.x + q.z) * 0.045 + rough * 2.2;
    let strata = mix(0.5, warp_noise(vec2<f32>(bed, (q.x - q.z) * 0.03)), warp_fade(2.0, fw));
    var col = mix(vec3<f32>(0.070, 0.066, 0.068), vec3<f32>(0.225, 0.205, 0.182), rough * 0.55 + h0 * 0.55) * (0.62 + 0.76 * strata);
    // Below the tree line lies forest floor, dark under the trees that the
    // game plants there.
    let line = q.y + (rough - 0.5) * 9.0;
    let tree = (1.0 - smoothstep(9.0, 19.0, line)) * smoothstep(0.30, 0.55, flat_.y);
    let turf = (1.0 - smoothstep(9.0, 20.0, line)) * smoothstep(0.45, 0.75, n.y);
    col = mix(col, vec3<f32>(0.066, 0.078, 0.028) * (0.7 + 0.6 * rough), turf * 0.8);
    col = mix(col, vec3<f32>(0.026, 0.036, 0.016) * (0.5 + h0), tree * 0.85);
    // Snow keeps to the ledges and gullies; steep rock stays bare.
    let snow = smoothstep(17.0, 25.0, q.y + (rough - 0.5) * 12.0) * smoothstep(0.44, 0.66, mix(n.y, flat_.y, 0.45) + (h0 - 0.5) * 0.22 + 0.30 * smoothstep(24.0, 38.0, q.y));
    col = mix(col, vec3<f32>(0.68, 0.73, 0.80), snow);
    return SurfaceOut(col, normalize(mix(n, flat_, snow * 0.55)), mix(0.95, 0.80, snow), 0.0, vec3<f32>(0.0));
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    let uv = s.uv0 * s.bary.x + s.uv1 * s.bary.y + s.uv2 * s.bary.z;
    let n = normalize(s.n);
    let none = vec3<f32>(0.0);
    switch s.kind {
        case 1u: { return gt_knit(s, fw); }
        case 3u: { return gt_lake(s, fw, uv.x); }
        case 4u: { return gt_carved(s, fw); }
        case 5u: { return gt_ground(s, fw, uv.x); }
        case 6u: { return gt_mountain(s, fw); }
        case 7u, 8u: {
            // Beaten and rubbed: noise turned between octaves, so no grid shows.
            let q = s.local;
            let r = vec3<f32>(q.x * 0.8 + q.z * 0.6, q.y + 0.35 * q.x, q.z * 0.8 - q.x * 0.6);
            let g = warp_noise3(q * 5.3) * 0.40 + warp_noise3(r * 13.0) * 0.32 + mix(0.5, warp_noise3(q.zxy * 37.0 + r * 9.0), warp_fade(0.03, fw)) * 0.28;
            let c = select(vec3<f32>(0.42, 0.25, 0.11), vec3<f32>(0.93, 0.60, 0.21), s.kind == 7u);
            return SurfaceOut(mix(c * 0.50, c, smoothstep(0.25, 0.60, g)), n, mix(0.50, 0.24, g), 1.0, none);
        }
        case 9u: {
            let m = warp_wood(uv, vec3<f32>(0.150, 0.092, 0.050), fw);
            let old = warp_fbm(uv * vec2<f32>(0.8, 6.0), fw * 6.0);
            return SurfaceOut(mix(m.albedo, vec3<f32>(0.155, 0.142, 0.122), old * 0.35), n, 0.84, 0.0, none);
        }
        case 10u: {
            // One colour per tile, weather over the whole roof.
            let id = warp_h22(floor(uv * 7.0));
            let g = warp_fbm(s.local.xz * 9.0 + s.local.y * 5.0, fw * 9.0);
            var c = mix(vec3<f32>(0.175, 0.062, 0.036), vec3<f32>(0.330, 0.135, 0.070), id.x) * (0.72 + 0.5 * g);
            c = mix(c, vec3<f32>(0.110, 0.092, 0.078), step(0.80, id.y) * 0.7);
            let moss = smoothstep(0.56, 0.74, warp_noise3(s.local * 1.9 + 3.0) + 0.10 * id.y) * clamp(n.y, 0.0, 1.0);
            c = mix(c, vec3<f32>(0.062, 0.080, 0.022), moss * 0.75);
            return SurfaceOut(c, n, 0.82, 0.0, none);
        }
        case 11u: {
            let q = gt_uv(s.p, s.n);
            let big = warp_fbm(q * 1.1, fw * 1.1);
            let fine = warp_fbm(q * 16.0, fw * 16.0);
            var c = mix(vec3<f32>(0.440, 0.375, 0.270), vec3<f32>(0.640, 0.575, 0.450), big) * (0.86 + 0.28 * fine);
            let streak = warp_noise(vec2<f32>(q.x * 9.0, q.y * 0.9)) * smoothstep(0.45, 0.70, big);
            c *= 1.0 - 0.30 * streak - 0.6 * warp_cracks(q, 0.8, 0.004, fw, 0.3);
            return SurfaceOut(c, gt_bump_n(n, q, fw, 0.5), 0.94, 0.0, none);
        }
        case 12u: {
            // The hollow behind the leaves of kind 19: little light comes back
            // from between them. Part metal, which tames the pale sheen that
            // a rough surface has against a low sun.
            return SurfaceOut(vec3<f32>(0.046, 0.084, 0.021), n, 1.0, 0.35, none);
        }
        case 19u: {
            // Box leaves (uv: a number per leaf, the way along it): the
            // young ones paler, darker down where the light does not come.
            let young = smoothstep(0.72, 1.0, uv.x) * smoothstep(0.25, 0.7, s.p.y);
            var col = mix(vec3<f32>(0.070, 0.150, 0.026), vec3<f32>(0.135, 0.245, 0.046), fract(uv.x * 7.0));
            col = mix(col, vec3<f32>(0.270, 0.390, 0.085), young * 0.8);
            col *= (0.72 + 0.45 * uv.y) * (0.45 + 0.55 * smoothstep(0.0, 0.5, s.p.y)) * (0.8 + 0.4 * warp_noise3(s.p * 2.6));
            return SurfaceOut(col, n, 0.78, 0.0, none);
        }
        case 13u: { return gt_slab(s, fw, false); }
        case 14u: { return gt_slab(s, fw, true); }
        case 15u: {
            let wob = warp_noise(gt_uv(s.p, s.n) * 6.0);
            return SurfaceOut(vec3<f32>(0.20, 0.13, 0.05), n, 0.15, 0.0, vec3<f32>(1.0, 0.50, 0.15) * (2600.0 + 2400.0 * wob));
        }
        case 16u: {
            let g = warp_noise3(s.local * 26.0) * 0.6 + warp_noise3(s.local * 90.0) * 0.4;
            let rust = smoothstep(0.50, 0.68, warp_noise3(s.local * 7.0 + 2.0) * 0.6 + g * 0.4);
            return SurfaceOut(mix(vec3<f32>(0.085, 0.085, 0.088) * (0.6 + g), vec3<f32>(0.135, 0.056, 0.024) * (0.6 + 0.8 * g), rust), n, mix(0.42, 0.88, rust), 1.0 - rust, none);
        }
        case 17u: {
            let g = warp_noise3(s.local * 5.0) * 0.6 + warp_noise3(s.local * 31.0) * 0.4;
            return SurfaceOut(mix(vec3<f32>(0.46, 0.36, 0.225), vec3<f32>(0.76, 0.69, 0.55), smoothstep(0.22, 0.62, g)), n, 0.36 + 0.2 * g, 0.0, none);
        }
        case 18u: {
            let q = gt_uv(s.p, s.n);
            let big = warp_fbm(q * 1.4 + s.p.y, fw * 1.4);
            let vein = 1.0 - smoothstep(0.0, 0.04, abs(warp_fbm(q * vec2<f32>(1.7, 2.9) + s.p.y * 1.3, fw * 3.0) - 0.5));
            let c = mix(vec3<f32>(0.58, 0.55, 0.49), vec3<f32>(0.78, 0.75, 0.69), big) * (1.0 - 0.28 * vein);
            return SurfaceOut(c, n, 0.30 + 0.15 * big, 0.0, none);
        }
        default: { return SurfaceOut(s.tint, n, s.rough, s.metal, none); }
    }
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
