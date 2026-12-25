// Shared surface library: pure functions a game's surface.wgsl can call on
// every tier (no bindings, no textures). All names start with warp_. It is
// put in front of the game's source (shaders.rs, with_glow), so a surface
// never includes it. The one engine name it reads is SURFACE_LOW_DETAIL (the
// phone switch, a constant on every tier). See engine/docs/materials.md.
//
// Conventions: `uv` and `p` are world metres; `fw` is the footprint of one
// pixel in metres (max(length(s.dx), length(s.dy))), so detail fades out
// instead of shimmering. Materials return a WarpMat: tint it by the entity
// colour passed in, and tilt the normal from `h` with warp_tilt.

// ---- Hashes: warp_hIO, I numbers in, O numbers out, each in 0..1 ----
fn warp_h11(x: f32) -> f32 {
    var p = fract(x * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return fract(p);
}
fn warp_h21(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn warp_h31(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}
fn warp_h12(x: f32) -> vec2<f32> {
    var q = fract(vec3<f32>(x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}
fn warp_h22(p: vec2<f32>) -> vec2<f32> {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}
fn warp_h32(p: vec3<f32>) -> vec2<f32> {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}
fn warp_h13(x: f32) -> vec3<f32> {
    var q = fract(vec3<f32>(x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xxy + q.yzz) * q.zyx);
}
fn warp_h23(p: vec2<f32>) -> vec3<f32> {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yzz) * q.zyx);
}
fn warp_h33(p: vec3<f32>) -> vec3<f32> {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}

// ---- Noise, cells, cracks ----

// warp_h21 at a lattice cell's four corners: i, one along x, one along y and
// both. They share most of the sums, so this costs little over half of four
// calls. Noise is what a ground is made of: a few dozen look-ups per pixel.
fn warp_corners(i: vec2<f32>) -> vec4<f32> {
    let a = fract(vec2<f32>(i.x, i.x + 1.0) * 0.1031).xyxy;
    let b = fract(vec2<f32>(i.y, i.y + 1.0) * 0.1031).xxyy;
    let k = a * (2.0 * b + a + 66.66) + 33.33 * b;
    return fract((a + b + 2.0 * k) * (a + k));
}
// warp_h31 at the same four corners of a cube, near face and far face (z + 1).
struct WarpCube { near: vec4<f32>, far: vec4<f32> };
fn warp_cube(i: vec3<f32>) -> WarpCube {
    let a = fract(vec2<f32>(i.x, i.x + 1.0) * 0.1031).xyxy;
    let b = fract(vec2<f32>(i.y, i.y + 1.0) * 0.1031).xxyy;
    let c = fract(vec2<f32>(i.z, i.z + 1.0) * 0.1031);
    let ab = a + b;
    let flat_k = b * b + 31.32 * ab;
    let rise = 2.0 * a + 31.32;
    let k0 = flat_k + c.x * rise;
    let k1 = flat_k + c.y * rise;
    return WarpCube(fract((ab + 2.0 * k0) * (c.x + k0)), fract((ab + 2.0 * k1) * (c.y + k1)));
}

fn warp_noise(p: vec2<f32>) -> f32 {
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let h = warp_corners(floor(p));
    let x = mix(h.xz, h.yw, u.x);
    return mix(x.x, x.y, u.y);
}

// warp_noise with its slope: x the value, yz its change per unit of p. A bump
// from this costs one look-up where height differences cost three.
fn warp_noised(p: vec2<f32>) -> vec3<f32> {
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let h = warp_corners(floor(p));
    let x = mix(h.xz, h.yw, u.x);
    return vec3<f32>(mix(x.x, x.y, u.y), du.x * mix(h.y - h.x, h.w - h.z, u.y), du.y * (x.y - x.x));
}

fn warp_noise3(p: vec3<f32>) -> f32 {
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let h = warp_cube(floor(p));
    let z = mix(h.near, h.far, u.z);
    let x = mix(z.xz, z.yw, u.x);
    return mix(x.x, x.y, u.y);
}

// Detail that fades to its average once a pixel covers `size` metres or
// more of it (fw: the pixel's footprint in metres): no shimmer from afar.
fn warp_fade(size: f32, fw: f32) -> f32 {
    return 1.0 - smoothstep(0.6, 2.5, fw / size);
}

// Fractal noise, octaves dropped (faded) as they get finer than a pixel.
fn warp_fbm(p: vec2<f32>, fw: f32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    var f = fw;
    // Phones (SURFACE_LOW_DETAIL): the two coarse octaves only.
    let octaves = select(4, 2, SURFACE_LOW_DETAIL);
    for (var i = 0; i < octaves; i++) {
        let k = 1.0 - smoothstep(0.3, 1.0, f);
        // Far off most octaves are gone: do not work them out.
        var v = 0.5;
        if k > 0.0 { v = mix(0.5, warp_noise(q), k); }
        sum += amp * v;
        q = q * 2.03 + vec2<f32>(17.1, 9.4);
        f *= 2.03;
        amp *= 0.5;
    }
    return sum / select(0.9375, 0.75, SURFACE_LOW_DETAIL);
}

// warp_fbm with its slope: x the value, yz its change per unit of p.
fn warp_fbmd(p: vec2<f32>, fw: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    var amp = 0.5;
    var scale = 1.0;
    var q = p;
    let octaves = select(4, 2, SURFACE_LOW_DETAIL);
    for (var i = 0; i < octaves; i++) {
        let k = 1.0 - smoothstep(0.3, 1.0, fw * scale);
        if k > 0.0 {
            let n = warp_noised(q);
            sum += amp * vec3<f32>(mix(0.5, n.x, k), n.yz * k * scale);
        } else {
            sum.x += amp * 0.5;
        }
        q = q * 2.03 + vec2<f32>(17.1, 9.4);
        scale *= 2.03;
        amp *= 0.5;
    }
    return sum / select(0.9375, 0.75, SURFACE_LOW_DETAIL);
}

// The cell centres round p: the way to p from the nearest one and from the
// second nearest, their squared lengths, and the nearest one's cell.
struct WarpNear { a: vec2<f32>, b: vec2<f32>, d: vec2<f32>, id: vec2<f32> };
fn warp_nearer(n: WarpNear, v: vec2<f32>, d: f32, id: vec2<f32>) -> WarpNear {
    if d < n.d.x { return WarpNear(v, n.a, vec2<f32>(d, n.d.x), id); }
    if d < n.d.y { return WarpNear(n.a, v, vec2<f32>(n.d.x, d), n.id); }
    return n;
}
// One row of three cells, their warp_h22 worked out together.
fn warp_near_row(n: WarpNear, i: vec2<f32>, f: vec2<f32>, y: f32, a: vec3<f32>, c: vec3<f32>, k: vec3<f32>) -> WarpNear {
    let b = fract((i.y + y) * 0.1030);
    let ac = a + c;
    let h = k + b * (ac + 33.33);
    let vx = f.x - vec3<f32>(-1.0, 0.0, 1.0) - fract((a + b + 2.0 * h) * (c + h));
    let vy = f.y - y - fract((ac + 2.0 * h) * (b + h));
    let d = vx * vx + vy * vy;
    let one = warp_nearer(n, vec2<f32>(vx.x, vy.x), d.x, i + vec2<f32>(-1.0, y));
    let two = warp_nearer(one, vec2<f32>(vx.y, vy.y), d.y, i + vec2<f32>(0.0, y));
    return warp_nearer(two, vec2<f32>(vx.z, vy.z), d.z, i + vec2<f32>(1.0, y));
}
fn warp_near(p: vec2<f32>) -> WarpNear {
    let i = floor(p);
    let f = fract(p);
    let x = i.x + vec3<f32>(-1.0, 0.0, 1.0);
    let a = fract(x * 0.1031);
    let c = fract(x * 0.0973);
    let k = a * c + 33.33 * (a + c);
    var n = WarpNear(vec2<f32>(9.0), vec2<f32>(9.0), vec2<f32>(81.0), vec2<f32>(0.0));
    n = warp_near_row(n, i, f, -1.0, a, c, k);
    n = warp_near_row(n, i, f, 0.0, a, c, k);
    return warp_near_row(n, i, f, 1.0, a, c, k);
}

// Cells: x the distance to the nearest centre, y the gap to the second
// nearest (0 on an edge between two cells), z a number per cell.
fn warp_cells(p: vec2<f32>) -> vec3<f32> {
    let n = warp_near(p);
    let d = sqrt(n.d);
    return vec3<f32>(d.x, d.y - d.x, warp_h21(n.id + 3.7));
}

// Thin, broken crack lines over cells of `size` metres.
fn warp_cracks(uv: vec2<f32>, size: f32, width: f32, fw: f32, amount: f32) -> f32 {
    // Warped twice, so the edges wander and kink instead of running
    // straight from corner to corner like tiles.
    let q0 = uv / size;
    let wq = q0 + (vec2<f32>(warp_noise(q0 * 2.3 + 1.7), warp_noise(q0 * 2.3 + 9.1)) - 0.5) * 0.55
        + (vec2<f32>(warp_noise(q0 * 9.0 + 3.3), warp_noise(q0 * 9.0 + 6.6)) - 0.5) * 0.12 * warp_fade(size / 9.0, fw);
    let c = warp_cells(wq);
    let w = width / size;
    let line = 1.0 - smoothstep(w * 0.4, w + fw / size, c.y);
    let keep = smoothstep(1.0 - amount, 1.0 - amount + 0.2, warp_noise(uv / size * 1.7 + 4.0));
    return line * keep * warp_fade(width * 2.0, fw);
}

// ---- Colour and bumps ----
fn warp_srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}
fn warp_linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let k = max(c, vec3<f32>(0.0));
    return select(1.055 * pow(k, vec3<f32>(1.0 / 2.4)) - 0.055, k * 12.92, k <= vec3<f32>(0.0031308));
}

fn warp_luma(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }

// Shift a colour's brightness by k (1 keeps it) and pull it towards grey.
fn warp_shade(c: vec3<f32>, k: f32, desat: f32) -> vec3<f32> {
    let g = vec3<f32>(warp_luma(c));
    return mix(c, g, desat) * k;
}

// The normal `n` tilted by a height field's slope (gx, gy: change of height
// per metre along the unit tangents t1, t2), `strength` 1 for a plain bump.
fn warp_tilt(n: vec3<f32>, t1: vec3<f32>, t2: vec3<f32>, gx: f32, gy: f32, strength: f32) -> vec3<f32> {
    return normalize(n - (t1 * gx + t2 * gy) * strength);
}

// Bump from screen-space derivatives (Godot's): the height's change across
// the pixel (dhx, dhy) along the surface footprint (s.dx, s.dy).
fn warp_bump(n: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, dhx: f32, dhy: f32) -> vec3<f32> {
    let r1 = cross(dy, n);
    let r2 = cross(n, dx);
    let det = dot(dx, r1);
    let grad = sign(det) * (dhx * r1 + dhy * r2);
    let out = abs(det) * n - grad;
    return select(n, normalize(out), dot(out, out) > 1e-20);
}

// ---- Materials: one sample at world uv (metres), footprint fw ----
// albedo is `tint` varied, h a height in metres for warp_tilt.
struct WarpMat {
    albedo: vec3<f32>,
    rough: f32,
    metal: f32,
    h: f32,
};


const WARP_MORTAR: vec3<f32> = vec3<f32>(0.20, 0.19, 0.17);
const WARP_SOOT: vec3<f32> = vec3<f32>(0.018, 0.016, 0.015);
const WARP_EARTH: vec3<f32> = vec3<f32>(0.085, 0.062, 0.042);
const WARP_RUST: vec3<f32> = vec3<f32>(0.13, 0.05, 0.022);
const WARP_RUST_DARK: vec3<f32> = vec3<f32>(0.045, 0.022, 0.012);
const WARP_BRICK: vec3<f32> = vec3<f32>(0.24, 0.085, 0.05);

fn warp_asphalt(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    var c = tint;
    // Worn lanes and blotches over metres, grit at the scale of millimetres.
    let blot = warp_fbm(uv * 0.3, fw * 0.3);
    c *= 0.75 + 0.5 * blot;
    let grit = mix(0.5, warp_noise(uv * 55.0), warp_fade(0.02, fw));
    c *= 0.86 + 0.28 * grit;
    let stones = mix(0.0, smoothstep(0.78, 0.9, warp_noise(uv * 23.0 + 5.0)), warp_fade(0.05, fw));
    c = mix(c, tint * 1.5 + 0.005, stones * 0.35);
    // Repair patches: rectangles of newer, darker tar.
    let cell = floor(uv / vec2<f32>(3.1, 2.3));
    let ph = warp_h21(cell);
    var h = (grit - 0.5) * 0.002 + stones * 0.0015;
    if ph > 0.8 {
        let f = fract(uv / vec2<f32>(3.1, 2.3));
        let lo = vec2<f32>(0.15 + 0.2 * warp_h21(cell + 1.0), 0.1 + 0.3 * warp_h21(cell + 2.0));
        let hi = lo + vec2<f32>(0.3 + 0.3 * warp_h21(cell + 3.0), 0.3 + 0.4 * warp_h21(cell + 4.0));
        let inside = step(lo.x, f.x) * step(f.x, hi.x) * step(lo.y, f.y) * step(f.y, hi.y);
        c = mix(c, c * 0.8, inside);
        h += inside * 0.003;
    }
    // Oil stains.
    let oil = smoothstep(0.72, 0.8, warp_noise(uv * 0.9 + 31.0));
    c *= 1.0 - 0.45 * oil;
    // Cracks, wider and more of them where it is worn.
    let crack = warp_cracks(uv, 2.2, 0.01, fw, 0.25 + 0.35 * (1.0 - blot));
    c = mix(c, tint * 0.25, crack);
    h -= crack * 0.01;
    // Standing water in the dips: dark and glossy, it mirrors the lamps.
    let wet = smoothstep(0.6, 0.7, warp_fbm(uv * 0.22 + 7.0, fw * 0.22));
    c *= 1.0 - 0.4 * wet;
    let rough = mix(0.88 - 0.1 * oil, 0.18, wet);
    return WarpMat(c, rough, 0.0, h * (1.0 - wet));
}

fn warp_pavement(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let size = 0.6;
    let q = uv / size;
    let cell = floor(q);
    let f = fract(q);
    let id = warp_h21(cell);
    var c = tint * (0.86 + 0.24 * id);
    c *= 0.9 + 0.2 * warp_fbm(uv * 1.3, fw * 1.3);
    let grain = mix(0.5, warp_noise(uv * 70.0), warp_fade(0.015, fw));
    c *= 0.92 + 0.16 * grain;
    // Grout: the joints sit low and gather dirt.
    let e = min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y)) * size;
    let joint = 1.0 - smoothstep(0.004, 0.01 + fw * 0.6, e);
    let dirt = 1.0 - smoothstep(0.0, 0.06, e);
    c = mix(c, WARP_EARTH * 1.4, dirt * 0.35);
    c = mix(c, WARP_EARTH * 0.6, joint);
    var h = -joint * 0.006 + (grain - 0.5) * 0.001;
    // A few slabs cracked across, a few sunk and stained.
    if id > 0.86 {
        let a = 6.2831 * warp_h21(cell + 9.0);
        let d = abs(dot(f - 0.5, vec2<f32>(cos(a), sin(a))) + 0.1 * (warp_noise(q * 6.0) - 0.5)) * size;
        let crack = (1.0 - smoothstep(0.002, 0.006 + fw * 0.5, d)) * warp_fade(0.01, fw);
        c = mix(c, WARP_EARTH * 0.5, crack);
        h -= crack * 0.005;
    } else if id < 0.08 {
        c *= 0.7;
        h -= 0.004;
    }
    let stain = smoothstep(0.62, 0.75, warp_fbm(uv * 0.5 + 13.0, fw * 0.5));
    c *= 1.0 - 0.35 * stain;
    return WarpMat(c, 0.9 - 0.2 * stain, 0.0, h);
}

// Running bond: x along the wall, y up. `local_y` is 0 at the foot of the
// wall piece and 1 at its top.
fn warp_brick_bare(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let bw = 0.225;
    let bh = 0.075;
    let row = floor(uv.y / bh);
    let off = select(0.0, 0.5, (i32(row) & 1) == 1);
    let col = floor(uv.x / bw + off);
    let f = vec2<f32>(fract(uv.x / bw + off), fract(uv.y / bh));
    let id = warp_h21(vec2<f32>(col, row));
    var c = tint * (0.78 + 0.4 * id);
    if id > 0.9 { c = tint * 0.45; } // over-fired, dark
    c = mix(c, warp_shade(tint, 1.1, 0.4), step(id, 0.07)); // a pale one
    let pit = mix(0.5, warp_noise(uv * 90.0), warp_fade(0.012, fw));
    c *= 0.88 + 0.24 * pit;
    let e = min(min(f.x, 1.0 - f.x) * bw, min(f.y, 1.0 - f.y) * bh);
    let mortar = 1.0 - smoothstep(0.004, 0.009 + fw * 0.5, e);
    let m = mortar * warp_fade(0.01, fw);
    c = mix(c, WARP_MORTAR * (0.8 + 0.4 * pit), m);
    // With distance the joints average into the colour.
    c = mix(c, mix(tint, WARP_MORTAR, 0.15), 1.0 - warp_fade(0.02, fw));
    return WarpMat(c, 0.92, 0.0, -m * 0.006 + (pit - 0.5) * 0.0015);
}

// Grime on a wall: rising damp at the foot, rain streaks down from the
// (broken) top, soot in patches.
fn warp_weather(c: vec3<f32>, uv: vec2<f32>, ly: f32, fw: f32) -> vec3<f32> {
    let damp = 1.0 - smoothstep(0.0, 0.55 + 0.3 * warp_noise(vec2<f32>(uv.x * 0.8, 3.0)), uv.y);
    var o = c * (1.0 - 0.45 * damp);
    let streak = warp_noise(vec2<f32>(uv.x * 7.0, uv.y * 0.35)) * smoothstep(0.35, 1.0, ly);
    o *= 1.0 - 0.35 * smoothstep(0.55, 0.85, streak);
    let soot = smoothstep(0.6, 0.78, warp_fbm(uv * vec2<f32>(0.6, 0.3) + 41.0, fw * 0.6));
    o = mix(o, WARP_SOOT, soot * 0.7);
    return o;
}

fn warp_brick(uv: vec2<f32>, ly: f32, tint: vec3<f32>, fw: f32) -> WarpMat {
    var s = warp_brick_bare(uv, tint, fw);
    s.albedo = warp_weather(s.albedo, uv, ly, fw);
    return s;
}

fn warp_plaster(uv: vec2<f32>, ly: f32, tint: vec3<f32>, fw: f32) -> WarpMat {
    var c = tint * (0.85 + 0.3 * warp_fbm(uv * 0.7, fw * 0.7));
    let stucco = mix(0.5, warp_noise(uv * 45.0), warp_fade(0.03, fw));
    c *= 0.9 + 0.2 * stucco;
    // Hairline cracks, and patches where the render fell off the bricks.
    let crack = warp_cracks(uv, 1.3, 0.005, fw, 0.3);
    c = mix(c, tint * 0.35, crack);
    let n = warp_fbm(uv * 0.55 + 9.0, fw * 0.55);
    let bare = smoothstep(0.66, 0.68, n);
    let edge = smoothstep(0.62, 0.66, n) - bare;
    var h = (stucco - 0.5) * 0.003 - crack * 0.004;
    if bare > 0.0 {
        let b = warp_brick_bare(uv, WARP_BRICK, fw);
        c = mix(c, b.albedo, bare);
        h = mix(h, b.h - 0.01, bare);
    }
    c *= 1.0 - 0.3 * edge;
    c = warp_weather(c, uv, ly, fw);
    return WarpMat(c, 0.93, 0.0, h);
}

fn warp_concrete(uv: vec2<f32>, ly: f32, side: bool, tint: vec3<f32>, fw: f32) -> WarpMat {
    var c = tint * (0.8 + 0.4 * warp_fbm(uv * 0.5, fw * 0.5));
    let fine = mix(0.5, warp_noise(uv * 60.0), warp_fade(0.02, fw));
    c *= 0.9 + 0.2 * fine;
    // Air pits.
    let pc = warp_cells(uv * 30.0);
    let pit = (1.0 - smoothstep(0.08, 0.14, pc.x)) * step(0.75, pc.z) * warp_fade(0.02, fw);
    c *= 1.0 - 0.5 * pit;
    var h = (fine - 0.5) * 0.002 - pit * 0.003;
    if side {
        // Form-work joints every 60 cm.
        let lift = abs(fract(uv.y / 0.6 + 0.5) - 0.5) * 0.6;
        let line = (1.0 - smoothstep(0.003, 0.008 + fw, lift)) * warp_fade(0.01, fw);
        c *= 1.0 - 0.3 * line;
        h -= line * 0.003;
        c = warp_weather(c, uv, ly, fw);
    }
    let crack = warp_cracks(uv, 1.4, 0.008, fw, 0.35);
    c = mix(c, tint * 0.3, crack);
    h -= crack * 0.006;
    return WarpMat(c, 0.9, 0.0, h);
}

// Planks along x (uv.x), `w` wide.
fn warp_wood(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let w = 0.14;
    let row = floor(uv.y / w);
    let id = warp_h21(vec2<f32>(row, 1.0));
    // Boards end at staggered joints.
    let len = 1.6 + 1.4 * id;
    let along = uv.x / len + id * 3.0;
    let board = floor(along);
    let bid = warp_h21(vec2<f32>(row, board));
    var c = tint * (0.75 + 0.45 * bid);
    let grain = warp_noise(vec2<f32>(uv.x * 2.5, uv.y * 90.0 + bid * 40.0));
    let fine = mix(0.5, grain, warp_fade(0.02, fw));
    c *= 0.78 + 0.4 * fine;
    let knot = warp_cells(vec2<f32>(uv.x * 1.3, uv.y * 7.0));
    let k = (1.0 - smoothstep(0.05, 0.12, knot.x)) * step(0.85, knot.z) * warp_fade(0.03, fw);
    c *= 1.0 - 0.6 * k;
    let fy = fract(uv.y / w);
    let gap = 1.0 - smoothstep(0.004, 0.01 + fw * 0.6, min(fy, 1.0 - fy) * w);
    let fx = fract(along);
    let end = 1.0 - smoothstep(0.003, 0.008 + fw * 0.6, min(fx, 1.0 - fx) * len);
    let joint = max(gap, end) * warp_fade(0.01, fw);
    c = mix(c, c * 0.15, joint);
    // Weathered grey on old wood.
    c = mix(c, vec3<f32>(warp_luma(c)) * 1.1, 0.25 * warp_fbm(uv * 0.8, fw));
    return WarpMat(c, 0.85, 0.0, -joint * 0.006 + (fine - 0.5) * 0.002);
}

fn warp_rust(c0: vec3<f32>, uv: vec2<f32>, amount: f32, fw: f32) -> WarpMat {
    // Rust eats in from blotches; their rims are flaking paint.
    let n = warp_fbm(uv * 1.4, fw * 1.4) * 0.75 + warp_fbm(uv * 5.0 + 3.0, fw * 5.0) * 0.25;
    let r = smoothstep(1.0 - amount - 0.03, 1.0 - amount + 0.03, n);
    let rim = smoothstep(1.0 - amount - 0.07, 1.0 - amount - 0.02, n) - r;
    let fine = mix(0.5, warp_noise(uv * 50.0), warp_fade(0.02, fw));
    // Rust in fine streaks and pits, not in big dark and light blobs.
    let tone = warp_fbm(vec2<f32>(uv.x * 7.0, uv.y * 2.5) + 11.0, fw * 7.0);
    let pits = mix(0.5, warp_noise(uv * 18.0 + 2.0), warp_fade(0.04, fw));
    let rust = mix(mix(WARP_RUST_DARK, WARP_RUST, 0.4), WARP_RUST, smoothstep(0.2, 0.85, tone)) * (0.7 + 0.35 * fine + 0.25 * pits);
    var c = c0 * (0.85 + 0.3 * warp_fbm(uv * 0.7, fw * 0.7));
    c = mix(c, rust, r);
    c = mix(c, c0 * 0.4 + WARP_RUST_DARK, rim * 0.7);
    // A few scratches in the paint.
    let sc = warp_noise(vec2<f32>(uv.x * 22.0 + uv.y * 3.0, uv.y * 1.2));
    let scratch = smoothstep(0.965, 0.99, sc) * (1.0 - r) * warp_fade(0.01, fw);
    c = mix(c, vec3<f32>(0.18), scratch * 0.4);
    let metal = (1.0 - r) * 0.5;
    return WarpMat(c, mix(0.5, 0.95, r), metal, r * 0.002 + rim * 0.001 + (fine - 0.5) * 0.002 * r);
}

// Roof tiles in courses across the slope (uv.y runs down it), each course
// lapping the one below; tiles a shade apart, some slipped or gone, moss
// in the laps and soot near the ridge.
fn warp_tiles(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let course = 0.3;
    let tw = 0.24;
    let row = floor(uv.y / course);
    let fy = fract(uv.y / course);
    let qx = uv.x / tw + 0.5 * (row % 2.0);
    let col = floor(qx);
    let fx = fract(qx);
    let id = warp_h21(vec2<f32>(col, row));
    let k = warp_fade(0.05, fw);
    var c = tint * (0.8 + 0.4 * mix(0.5, id, k)) * (0.85 + 0.3 * warp_fbm(uv * 0.5, fw * 0.5));
    // Each tile rises from its top (under the course above) to its lip.
    let lip = smoothstep(0.82, 0.97, fy);
    let ramp = fy * 0.012 - lip * 0.012;
    // The gap between tiles of a course; the shadow under each lip.
    let gap = (1.0 - smoothstep(0.0, 0.06, min(fx, 1.0 - fx))) * k;
    let shadow = (1.0 - smoothstep(0.0, 0.15, fy)) * k;
    c *= 1.0 - 0.45 * gap - 0.5 * shadow;
    // Rounded profile across each tile (pantiles).
    let roll = sin(fx * 3.14159) * 0.006 * k;
    // Missing tiles: a dark hole onto the battens.
    let gone = step(0.993, warp_h21(vec2<f32>(col * 1.7 + 3.0, row * 2.3)));
    c = mix(c, vec3<f32>(0.02, 0.016, 0.012), gone);
    let moss = smoothstep(0.55, 0.8, warp_fbm(uv * 0.7 + 11.0, fw * 0.7)) * (0.5 + 0.5 * shadow);
    c = mix(c, vec3<f32>(0.05, 0.07, 0.025), moss * 0.55);
    let lichen = step(0.93, warp_noise(uv * 9.0 + 4.0)) * k;
    c = mix(c, vec3<f32>(0.25, 0.24, 0.16), lichen * 0.4);
    return WarpMat(c, 0.75 - 0.2 * id * k, 0.0, (ramp + roll) * (1.0 - gone) - gone * 0.01);
}

// Bark: ridges running up the trunk, furrows between, lichen in patches.
// uv.x runs round (along the face), uv.y up.
fn warp_bark(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let k = warp_fade(0.03, fw);
    let q = vec2<f32>(uv.x * 9.0 + warp_noise(uv * vec2<f32>(3.0, 0.6)) * 2.5, uv.y * 1.3);
    let ridge = warp_noise(q * vec2<f32>(1.0, 1.0)) * 0.7 + warp_noise(q * vec2<f32>(2.1, 3.0) + 5.0) * 0.3;
    let furrow = smoothstep(0.35, 0.6, ridge);
    var c = tint * mix(0.45, 1.15, mix(0.6, furrow, k));
    c *= 0.85 + 0.3 * warp_fbm(uv * 1.5, fw * 1.5);
    let lichen = smoothstep(0.62, 0.75, warp_fbm(uv * 1.2 + 21.0, fw * 1.2));
    c = mix(c, vec3<f32>(0.2, 0.24, 0.13), lichen * 0.5);
    return WarpMat(c, 0.92, 0.0, furrow * 0.012 * k);
}
