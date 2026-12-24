// Hidden Armies: the stone, ground, water and mountains of the battlefield.
// The figures and castle walls carry their own baked or photographed maps;
// these surfaces are too large for that and stay sharp at any distance.
// Kinds are named in the models (tools/sculpt/court.py, extras.warpSurface).
//
//  1 slab      a board square: pale limestone or dark slate by its cell
//  2 entity    spheres and cubes of the effects: the entity's own colour
//  3 water     the two pools
//  4 carved    dais, kerbs, plinth stone
//  5 ground    court paving that gives way to meadow
//  6 mountain  rock, scree and snow by slope and height
//  7 gold, 8 silver   the inlay of each army's half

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

// The point on a face's own plane: slabs read along their main axis.
fn ha_uv(p: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let a = abs(n);
    if a.y > 0.6 { return p.xz; }
    if a.x > a.z { return p.zy; }
    return p.xy;
}

// Height of dressed stone, metres: chisel grain, pits and worn hollows.
fn ha_stone_h(uv: vec2<f32>, fw: f32) -> f32 {
    let pits = smoothstep(0.62, 0.80, warp_noise(uv * 46.0)) * warp_fade(0.022, fw);
    return warp_fbm(uv * 9.0, fw * 9.0) * 0.010 - pits * 0.0035 + warp_noise(uv * 2.3) * 0.006;
}

fn ha_bump_n(n: vec3<f32>, uv: vec2<f32>, fw: f32, k: f32) -> vec3<f32> {
    let e = max(fw, 0.0025);
    let h = ha_stone_h(uv, fw);
    let gx = (ha_stone_h(uv + vec2<f32>(e, 0.0), fw) - h) / e;
    let gy = (ha_stone_h(uv + vec2<f32>(0.0, e), fw) - h) / e;
    let a = abs(n);
    var t1 = vec3<f32>(1.0, 0.0, 0.0);
    var t2 = vec3<f32>(0.0, 0.0, 1.0);
    if a.y <= 0.6 {
        t2 = vec3<f32>(0.0, 1.0, 0.0);
        if a.x > a.z { t1 = vec3<f32>(0.0, 0.0, 1.0); }
    }
    return warp_tilt(n, t1, t2, gx, gy, k);
}

fn ha_slab(s: SurfaceIn, fw: f32) -> SurfaceOut {
    let c = floor(s.p.xz + vec2<f32>(4.0));
    let id = warp_h22(c + 3.7);
    let f = s.p.xz + vec2<f32>(4.0) - c - vec2<f32>(0.5);
    let dark = (i32(c.x) + i32(c.y)) % 2 != 0;
    let uv = ha_uv(s.p, s.n) + id * 7.0;
    let big = warp_fbm(uv * 1.7, fw * 1.7);
    let fine = warp_fbm(uv * 11.0, fw * 11.0);
    var pale = mix(vec3<f32>(0.235, 0.205, 0.160), vec3<f32>(0.365, 0.325, 0.262), big);
    var slate = mix(vec3<f32>(0.062, 0.066, 0.072), vec3<f32>(0.128, 0.130, 0.132), big);
    // Veins run through both stones, each slab turned its own way.
    let turn = id.x * 6.28;
    let q = vec2<f32>(uv.x * cos(turn) - uv.y * sin(turn), uv.x * sin(turn) + uv.y * cos(turn));
    let vein = 1.0 - smoothstep(0.0, 0.045, abs(warp_fbm(q * vec2<f32>(1.1, 3.0), fw * 3.0) - 0.5));
    pale = mix(pale, vec3<f32>(0.17, 0.125, 0.08), vein * 0.45);
    slate = mix(slate, vec3<f32>(0.26, 0.26, 0.25), vein * 0.40);
    var col = select(pale, slate, dark) * (0.82 + 0.36 * id.y) * (0.80 + 0.40 * fine);
    // Feet polish the middle; dirt and moss gather along the joints.
    let edge = max(abs(f.x), abs(f.y));
    let worn = 1.0 - smoothstep(0.20, 0.46, edge + (big - 0.5) * 0.16);
    let joint = smoothstep(0.445, 0.487, edge + (fine - 0.5) * 0.05);
    col = mix(col, vec3<f32>(0.030, 0.026, 0.018), joint * 0.75);
    let moss = joint * smoothstep(0.52, 0.66, warp_noise(s.p.xz * 1.6 + 5.0));
    col = mix(col, vec3<f32>(0.050, 0.070, 0.016), moss * 0.8);
    let crack = warp_cracks(uv, 0.85, 0.006, fw, 0.35);
    col *= 1.0 - 0.75 * crack;
    // Each army's home rows are washed with its colour.
    let home = select(select(vec3<f32>(1.0), vec3<f32>(0.80, 0.93, 1.20), s.p.z < -2.0), vec3<f32>(1.17, 0.97, 0.80), s.p.z > 2.0);
    col *= home;
    let rough = clamp(0.62 - worn * 0.20 + fine * 0.18 + joint * 0.25 - select(0.0, 0.10, dark), 0.22, 0.95);
    return SurfaceOut(col, ha_bump_n(normalize(s.n), uv, fw, 0.75), rough, 0.0, vec3<f32>(0.0));
}

fn ha_carved(s: SurfaceIn, fw: f32) -> SurfaceOut {
    let n = normalize(s.n);
    let uv = ha_uv(s.p, s.n);
    let block = warp_h11(floor(s.p.x * 0.93 + 0.5) * 7.0 + floor(s.p.z * 0.93 + 0.5) * 31.0);
    let big = warp_fbm(uv * 1.3 + block * 9.0, fw * 1.3);
    let fine = warp_fbm(uv * 13.0, fw * 13.0);
    var col = mix(vec3<f32>(0.105, 0.094, 0.078), vec3<f32>(0.235, 0.212, 0.178), big) * (0.78 + 0.44 * fine) * (0.86 + 0.28 * block);
    let low = 1.0 - smoothstep(-0.02, 0.22, s.p.y);
    let streak = warp_noise(vec2<f32>((uv.x) * 7.0, uv.y * 0.8)) * (1.0 - abs(n.y));
    col *= 1.0 - 0.38 * low * big - 0.25 * streak;
    let moss = smoothstep(0.53, 0.70, warp_noise(s.p.xz * 0.9 + s.p.y) + low * 0.12) * clamp(n.y + 0.35, 0.0, 1.0);
    col = mix(col, vec3<f32>(0.052, 0.068, 0.020) * (0.7 + fine * 0.6), moss * 0.62);
    col *= 1.0 - 0.7 * warp_cracks(uv + 3.0, 1.1, 0.006, fw, 0.30);
    return SurfaceOut(col, ha_bump_n(n, uv, fw, 1.0), 0.72 + fine * 0.2, 0.0, vec3<f32>(0.0));
}

fn ha_water_h(q: vec2<f32>, t: f32) -> f32 {
    return warp_noise3(vec3<f32>(q * 6.0 + vec2<f32>(t * 0.25, t * 0.1), t * 0.5)) * 0.65 + warp_noise3(vec3<f32>(q * 15.0 - vec2<f32>(t * 0.3, 0.0), t * 0.8)) * 0.35;
}

fn ha_water(s: SurfaceIn, fw: f32) -> SurfaceOut {
    let q = s.p.xz;
    let e = max(0.012, fw);
    let h = ha_water_h(q, s.time);
    let gx = (ha_water_h(q + vec2<f32>(e, 0.0), s.time) - h) / e;
    let gz = (ha_water_h(q + vec2<f32>(0.0, e), s.time) - h) / e;
    let n = normalize(vec3<f32>(-gx * 0.018, 1.0, -gz * 0.018));
    // Look through to a mosaic floor: refract the view a short way down.
    let d = normalize(s.dir);
    let deep = 0.16;
    let fl = q + d.xz / max(abs(d.y), 0.25) * deep * 0.72 - vec2<f32>(gx, gz) * 0.006;
    let tile = warp_h21(floor(fl * 11.0));
    let g = abs(fract(fl * 11.0) - 0.5);
    let grout = smoothstep(0.40, 0.48, max(g.x, g.y)) * warp_fade(0.09, fw);
    var floor_ = mix(vec3<f32>(0.018, 0.115, 0.130), vec3<f32>(0.055, 0.25, 0.25), tile) * (1.0 - grout * 0.6);
    let lx = abs(abs(q.x) - 1.5);
    let edge = max(lx / 0.41, abs(q.y) / 0.90);
    floor_ *= 1.0 - 0.70 * smoothstep(0.70, 1.0, edge);
    let caustic = pow(1.0 - abs(warp_noise3(vec3<f32>(fl * 7.5, s.time * 0.45)) * 2.0 - 1.0), 7.0);
    let col = floor_ * (0.85 + caustic * 1.1);
    return SurfaceOut(col, n, 0.045, 0.0, vec3<f32>(0.0));
}

fn ha_ground(s: SurfaceIn, fw: f32) -> SurfaceOut {
    let q = s.p.xz;
    let big = warp_fbm(q * 0.23, fw * 0.23);
    let mid = warp_fbm(q * 1.9, fw * 1.9);
    let fine = warp_fbm(q * 12.0, fw * 12.0);
    // Setts of the court: cells for stones, broken up toward the edge.
    let d = max(abs(q.x) / 8.8, abs(q.y) / 12.6) + (big - 0.5) * 0.55 + (mid - 0.5) * 0.22;
    let court = 1.0 - smoothstep(0.86, 1.02, d);
    let c = warp_cells(q * 1.75);
    let gap = 1.0 - smoothstep(0.03, 0.13, c.y);
    var stone = mix(vec3<f32>(0.115, 0.102, 0.084), vec3<f32>(0.225, 0.203, 0.170), c.z) * (0.72 + fine * 0.55);
    stone = mix(stone, vec3<f32>(0.036, 0.034, 0.016) + vec3<f32>(0.015, 0.024, 0.0) * mid * 2.0, gap);
    let dirt = mix(vec3<f32>(0.100, 0.072, 0.044), vec3<f32>(0.165, 0.128, 0.084), fine);
    var grass = mix(vec3<f32>(0.036, 0.055, 0.012), vec3<f32>(0.098, 0.115, 0.030), mid) * (0.62 + fine * 0.75);
    grass = mix(grass, vec3<f32>(0.16, 0.13, 0.052), smoothstep(0.55, 0.75, big) * 0.55);
    let bare = smoothstep(0.58, 0.72, warp_fbm(q * 0.6 + 9.0, fw * 0.6));
    var land = mix(grass, dirt, max(bare * 0.8, smoothstep(0.75, 0.98, court) * 0.4));
    let col = mix(land, stone, court);
    let e = max(fw, 0.012);
    let hx = warp_fbm((q + vec2<f32>(e, 0.0)) * 5.0, fw * 5.0);
    let hz = warp_fbm((q + vec2<f32>(0.0, e)) * 5.0, fw * 5.0);
    let h0 = warp_fbm(q * 5.0, fw * 5.0);
    let n = warp_tilt(normalize(s.n), vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), (hx - h0) / e, (hz - h0) / e, 0.055);
    return SurfaceOut(col, n, mix(0.95, 0.78, court * (1.0 - gap)), 0.0, vec3<f32>(0.0));
}

fn ha_crag(a: vec2<f32>, y: f32, fw: f32) -> f32 {
    let p = vec2<f32>(a.x, a.y + y * 0.8) * 0.19;
    let r = 1.0 - abs(warp_fbm(p, fw * 0.19) * 2.0 - 1.0);
    let f = 1.0 - abs(mix(0.5, warp_noise(vec2<f32>(p.x - p.y, p.x * 0.7 + p.y) * 4.3 + y * 0.2), warp_fade(1.2, fw)) * 2.0 - 1.0);
    return r * 0.7 + f * 0.3;
}

fn ha_mountain(s: SurfaceIn, fw: f32) -> SurfaceOut {
    // Crags and gullies the mesh is too coarse for, down to a few metres.
    let q = s.p;
    let a = vec2<f32>(q.x + q.z * 0.35, q.z - q.x * 0.35);
    let e = max(fw, 0.35);
    let h0 = ha_crag(a, q.y, fw);
    let gx = (ha_crag(a + vec2<f32>(e, -0.35 * e), q.y, fw) - h0) / e;
    let gz = (ha_crag(a + vec2<f32>(0.35 * e, e), q.y, fw) - h0) / e;
    let gy = (ha_crag(a, q.y + e, fw) - h0) / e;
    // The mesh is coarse: along a crest its smooth normal, and the crags on
    // it, may point away from the eye, which would draw a black rim.
    let d = normalize(s.dir);
    let flat_ = normalize(normalize(s.n) - d * max(dot(normalize(s.n), d) + 0.08, 0.0));
    let g = vec3<f32>(gx, gy, gz);
    let t = normalize(flat_ - (g - flat_ * dot(g, flat_)) * 1.9);
    let n = normalize(t - d * max(dot(t, d) + 0.05, 0.0));
    let rough = warp_fbm(vec2<f32>(q.x + q.z, q.y * 2.2) * 0.22, fw * 0.3);
    // Beds of rock, slightly tilted, one paler than the next.
    let bed = q.y * 0.55 + (q.x + q.z) * 0.045 + rough * 2.2;
    let strata = mix(0.5, warp_noise(vec2<f32>(bed, (q.x - q.z) * 0.03)), warp_fade(2.0, fw));
    var col = mix(vec3<f32>(0.070, 0.066, 0.068), vec3<f32>(0.225, 0.205, 0.182), rough * 0.55 + h0 * 0.55) * (0.62 + 0.76 * strata);
    // Below the tree line stands forest: crowns as cells, thinning upward.
    let line = q.y + (rough - 0.5) * 9.0;
    let crown = warp_cells(vec2<f32>(q.x + q.y * 0.4, q.z + q.y * 0.4) * 0.95);
    let stand = (1.0 - smoothstep(6.0, 17.0, line)) * smoothstep(0.30, 0.55, flat_.y);
    let tree = smoothstep(0.02, 0.12, stand - 0.75 * crown.z);
    let turf = (1.0 - smoothstep(9.0, 20.0, line)) * smoothstep(0.45, 0.75, n.y);
    col = mix(col, vec3<f32>(0.066, 0.078, 0.028) * (0.7 + 0.6 * rough), turf * 0.8);
    col = mix(col, vec3<f32>(0.014, 0.026, 0.013) * (0.5 + 1.3 * mix(0.5, smoothstep(0.0, 0.5, crown.y), warp_fade(1.05, fw))), tree);
    // Snow keeps to the ledges and gullies; steep rock stays bare.
    let snow = smoothstep(17.0, 25.0, q.y + (rough - 0.5) * 12.0) * smoothstep(0.44, 0.66, mix(n.y, flat_.y, 0.45) + (h0 - 0.5) * 0.22);
    col = mix(col, vec3<f32>(0.68, 0.73, 0.80), snow);
    return SurfaceOut(col, normalize(mix(n, flat_, snow * 0.55)), mix(0.95, 0.80, snow), 0.0, vec3<f32>(0.0));
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    switch s.kind {
        case 1u: { return ha_slab(s, fw); }
        case 3u: { return ha_water(s, fw); }
        case 4u: { return ha_carved(s, fw); }
        case 5u: { return ha_ground(s, fw); }
        case 6u: { return ha_mountain(s, fw); }
        case 7u, 8u: {
            let uv = ha_uv(s.p, s.n);
            let g = warp_fbm(uv * 16.0, fw * 16.0);
            let c = select(vec3<f32>(0.78, 0.82, 0.88), vec3<f32>(0.90, 0.56, 0.20), s.kind == 7u);
            return SurfaceOut(mix(c * 0.45, c, smoothstep(0.32, 0.62, g)), normalize(s.n), mix(0.52, 0.27, g), 1.0, vec3<f32>(0.0));
        }
        default: { return SurfaceOut(s.tint, normalize(s.n), s.rough, s.metal, vec3<f32>(0.0)); }
    }
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
