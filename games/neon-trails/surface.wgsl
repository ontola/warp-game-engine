// Neon Trails' own surfaces (warp: an entity with `surface = N` uses kind N).
//
// Kind 0, space: one big plane far below the arena with a nebula that swirls
// around a vortex under the arena and runs through the colours, waves of
// light rolling out of it, stars flying past, comets and a ringed planet. Kind 1, the deck: dark glass,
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
// Where the nebula turns around, seen a little above the arena's middle.
const SP_VORTEX: vec2<f32> = vec2<f32>(-12.0, -40.0);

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

// Stars flying towards you: four depths that grow from the vortex outwards,
// each fading in far away and out again when it is close.
fn sp_flight(q: vec2<f32>, fw: f32, t: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        let z = fract(t * 0.045 + k * 0.25);
        let run = floor(t * 0.045 + k * 0.25);
        let zoom = mix(5.0, 0.6, z);
        let show = smoothstep(0.0, 0.25, z) * (1.0 - smoothstep(0.8, 1.0, z));
        c += sp_stars(q * zoom + 61.0 * k + 17.0 * run, 13.0, 0.4, 0.3, fw * zoom, t) * show * 4.5;
    }
    return c;
}

// Every few seconds a comet crosses, at its own angle and place.
fn sp_comet(q: vec2<f32>, t: f32, every: f32, seed: f32) -> vec3<f32> {
    let n = floor(t / every);
    let f = fract(t / every) * every / 2.2;
    if f > 1.0 { return vec3<f32>(0.0); }
    let h = warp_h23(vec2<f32>(n, seed));
    let an = 6.2831 * h.x;
    let dir = vec2<f32>(cos(an), sin(an));
    let mid = (h.yz - 0.5) * vec2<f32>(110.0, 60.0) + SP_VORTEX;
    let o = q - mid - dir * (f - 0.5) * 190.0;
    let along = -dot(o, dir);
    let side = abs(dot(o, vec2<f32>(-dir.y, dir.x)));
    let tail = exp(-max(along, 0.0) / 16.0) * step(0.0, along) * exp(-side * side / (0.10 + 0.012 * max(along, 0.0)));
    let head = exp(-dot(o, o) / 0.5);
    return (tail * vec3<f32>(0.35, 0.75, 1.0) + head * 3.0) * sin(3.14159 * f) * 2.0;
}

// A colour wheel: neon blue, violet, magenta and teal in turn.
fn sp_hue(x: f32) -> vec3<f32> {
    return 0.5 + 0.5 * cos(6.2831 * (vec3<f32>(x) + vec3<f32>(0.0, 0.36, 0.64)));
}

fn sp_space(q: vec2<f32>, fw: f32, t: f32) -> vec3<f32> {
    // Swirl: the closer to the vortex, the further it is wound up; the whole
    // turns, and the noise underneath flows inwards.
    let d = q - SP_VORTEX;
    let r = length(d);
    let an = 5.0 * exp(-r / 38.0) + t * 0.07;
    let sw = mat2x2<f32>(cos(an), sin(an), -sin(an), cos(an)) * d;
    let p = sw / 40.0;
    let w = vec2<f32>(sp_fbm(p + vec2<f32>(t * 0.05, 3.1)), sp_fbm(p + vec2<f32>(8.7, -t * 0.04)));
    let n = sp_fbm(p * 1.2 + 2.6 * w + vec2<f32>(-t * 0.03, t * 0.045));
    let lanes = sp_fbm(p * 2.4 - 1.9 * w + vec2<f32>(19.0, t * 0.05));
    let cloud = smoothstep(0.34, 0.74, n) * (1.0 - 0.8 * smoothstep(0.48, 0.70, lanes));
    var c = vec3<f32>(0.010, 0.010, 0.034);
    // The colours run through the cloud and drift over time.
    let hue = sp_hue(w.x * 1.6 + r / 170.0 - t * 0.045);
    c += cloud * hue * vec3<f32>(0.80, 0.38, 1.0);
    // Glowing threads where the noise folds over.
    let thread = pow(1.0 - abs(2.0 * n - 1.0), 22.0);
    c += thread * (0.25 + cloud) * sp_hue(w.y * 1.6 + 0.4 + t * 0.06) * 0.9;
    // Waves of light rolling outwards through the cloud.
    let wave = pow(0.5 + 0.5 * sin(r * 0.16 + 5.0 * w.y - t * 1.1), 9.0);
    c += wave * cloud * vec3<f32>(0.35, 0.60, 0.95) * 0.8;
    // The vortex's heart breathes.
    c += exp(-r / 7.0) * sp_hue(t * 0.05 + 0.2) * (0.5 + 0.2 * sin(t * 0.9));
    c += sp_stars(q, 2.2, 0.30, 0.07, fw, t) * 1.2;
    c += sp_flight(d, fw, t);
    c += sp_comet(q, t, 5.3, 3.0) + sp_comet(q, t + 2.0, 8.9, 11.0);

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
        let band = warp_noise(vec2<f32>(v * 9.0 + 0.9 * warp_noise(o * 5.0 + t * 0.15), 2.0));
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
    // Warp prepends two lights per explosion, up to four riders at once.
    // Keep the glass and sky on the same beat throughout the blast.
    var music_time = s.time;
    for (var i = 0u; i < min(headlights.count.y, 9u); i++) {
        let clock = headlights.local[i].position_range;
        if clock.w == 0.5 && clock.y == -100.0 {
            music_time += clock.x;
            break;
        }
    }
    if s.kind == 0u {
        let fw = max(length(s.dx), length(s.dy));
        return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, sp_space(s.p.xz, fw, music_time) * s.scale);
    }
    if s.kind == 1u && s.n.y > 0.5 {
        // On through the glass to the space plane.
        let far = (SP_Y - s.p.y) / min(s.dir.y, -0.05);
        let q = s.p + s.dir * far;
        let eye = 32.0 - s.p.y;
        let fw = max(length(s.dx), length(s.dy)) * (32.0 - SP_Y) / eye;
        return SurfaceOut(s.tint, s.n, s.rough, s.metal, sp_space(q.xz, fw, music_time) * s.scale * SP_GLASS);
    }
    return SurfaceOut(s.tint, s.n, s.rough, s.metal, vec3<f32>(0.0));
}
