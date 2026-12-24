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

// Fractal noise in 3D, octaves faded below the pixel footprint.
fn dr_fbm3(p: vec3<f32>, fw: f32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    var f = fw;
    let octaves = select(4, 2, SURFACE_LOW_DETAIL);
    for (var i = 0; i < octaves; i++) {
        // Finer than a pixel from here on: only the average is left.
        if f >= 1.0 {
            sum += amp * 0.5;
        } else {
            sum += amp * mix(0.5, warp_noise3(q), 1.0 - smoothstep(0.3, 1.0, f));
        }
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

// What the bump samples, a pixel away, take over from the first one: terms
// too broad to change over a pixel, and whether there is a stone at all.
struct DrKeep {
    base: f32,   // soil: the broad patches
    pebble: f32, // soil: how present the stone at this point is, 0 for none
    weave: f32,  // soil: the tyre grooves' weave
    here: f32,   // soil: and where they are
    warp: f32,   // rock: the bend in the layers
    big: bool,   // rock: a big stone or a small one
    loose: f32,  // rock: how present it is
    litter: vec2<f32>, // soil: how present the big stone and the gravel are
    crust: f32,  // soil: how cracked it is
    ripple: f32, // soil: how rippled the sand is
    bend: f32,   // soil: and the bend in the ripples
};
const DR_FRESH: DrKeep = DrKeep(0.0, 0.0, 0.0, 0.0, 0.0, false, 0.0, vec2<f32>(0.0), 0.0, 0.0, 0.0);

// Tufts as they look from the race camera: ragged, hard-edged mottles a hand
// or two across. x the tufts, y the tone of the clump they are in.
fn dr_clumps(w: vec2<f32>, fw: f32) -> vec2<f32> {
    let n = warp_noise(w * 4.6) * 0.6 + warp_noise(w.yx * 11.0 + 3.0) * 0.4;
    return mix(vec2<f32>(0.5), vec2<f32>(smoothstep(0.4, 0.58, n), warp_noise(w * 2.1 + 50.0)), warp_fade(0.1, fw));
}

fn dr_grass(p: vec3<f32>, fw: f32) -> DrMat {
    let w = p.xz;
    // Drier and lusher patches over tens of metres, clumps over a hand.
    let field = warp_fbm(w * 0.07, fw * 0.07);
    let tuft_patch = warp_fbm(w * 0.45 + 31.0, fw * 0.45);
    let clump = mix(0.5, warp_noise(w * 4.3), warp_fade(0.12, fw));
    let blade = mix(0.5, warp_noise(w * vec2<f32>(41.0, 33.0)), warp_fade(0.03, fw));
    var c = DR_GRASS * (0.72 + 0.6 * field);
    c = mix(c, c * vec3<f32>(1.55, 1.25, 0.7), smoothstep(0.45, 0.8, tuft_patch) * 0.6);
    c *= 0.7 + 0.45 * clump;
    // Tussocks a stride across: lit tops, dark and mossy between.
    let tussock = mix(0.5, warp_noise(w * 1.5 + tuft_patch * 2.0), warp_fade(0.3, fw));
    c = mix(c * vec3<f32>(0.5, 0.6, 0.55), c * vec3<f32>(1.3, 1.2, 1.05), smoothstep(0.2, 0.75, tussock));
    var tuft = vec2<f32>(0.5);
    if !SURFACE_LOW_DETAIL { tuft = dr_clumps(w, fw); }
    c *= (0.8 + 0.4 * tuft.y) * (0.66 + 0.6 * tuft.x);
    // Straw showing through here and there.
    c = mix(c, c * vec3<f32>(1.7, 1.35, 0.8), smoothstep(0.62, 0.72, tuft.y) * tuft.x * 0.5);
    c *= 0.82 + 0.36 * blade;
    // Little flowers in the meadow, yellow and white.
    let bloom = warp_h21(floor(w * 9.0) + 7.0);
    let dot_at = smoothstep(0.985, 0.995, bloom) * smoothstep(0.55, 0.7, tuft_patch) * warp_fade(0.06, fw);
    c = mix(c, select(vec3<f32>(0.75, 0.6, 0.08), vec3<f32>(0.75, 0.75, 0.7), bloom > 0.991), dot_at);
    return DrMat(c, clump * 0.04 + blade * 0.01 + tuft.x * 0.03, 0.92);
}

// Tyre grooves worn into the ridden line: long, narrow, weaving down the
// trail (z runs down the course), 0 between them and 1 in the bottom. They
// come and go, so they read as passes and not as a pattern.
fn dr_groove(w: vec2<f32>, fw: f32, weave: f32, here: f32) -> f32 {
    if here <= 0.0 { return 0.0; }
    let n = warp_noise(vec2<f32>(w.y * 0.07, w.x * 0.9 + weave));
    return (1.0 - smoothstep(0.0, 0.1, abs(n - 0.5))) * here * warp_fade(0.2, fw);
}

// What the race camera, thirty metres up, still sees of bare ground: a pixel
// there covers two or three centimetres, so everything here is a hand to a
// stride across and has a hard edge. Noise alone reads as blur from there.

// Angular stones, one to a cell at most, `scale` cells to a metre and up to
// `size` of a cell: x how much is stone, y its height 0..1, z its number,
// w the dirt's dark rim round it. `few` is the share of cells left empty.
fn dr_stones(w: vec2<f32>, scale: f32, size: f32, few: f32, fw: f32) -> vec4<f32> {
    let q = w * scale;
    let c = warp_cells(q + (vec2<f32>(warp_noise(q * 2.7), warp_noise(q.yx * 2.7 + 5.0)) - 0.5) * 0.3);
    if c.z < few { return vec4<f32>(0.0); }
    let reach = size * (0.45 + 0.55 * fract(c.z * 7.3));
    // Inside the round reach and clear of the next cell: flat-sided stones.
    let inside = min(reach - c.x, c.y * 0.6 - 0.03);
    let soft = max(fw * scale * 0.7, 0.02);
    return vec4<f32>(smoothstep(-soft * 0.5, soft * 0.5, inside), clamp(inside / reach * 2.2, 0.0, 1.0),
        fract(c.z * 13.1), 1.0 - smoothstep(0.0, 0.16, -inside));
}
const DR_BIG: f32 = 1.7;
const DR_GRAVEL: f32 = 5.5;

// Wind ripples in sand: long gentle backs and short steep fronts.
fn dr_ripple(w: vec2<f32>, bend: f32) -> f32 {
    let t = fract(w.y * 2.6 + w.x * 0.7 + bend);
    return select((1.0 - t) / 0.28, t / 0.72, t < 0.72);
}

fn dr_soil(p: vec3<f32>, fw: f32, wear: f32, sand: f32, keep: ptr<function, DrKeep>) -> DrMat {
    let w = p.xz;
    let base = warp_fbm(w * 0.5, fw * 0.5);
    var c = DR_SOIL * (0.7 + 0.6 * base);
    // Stones from pebbles to fists, half sunk in the dirt, fewer where the
    // trail is ridden smooth.
    let jit = vec2<f32>(warp_noise(w * 9.0), warp_noise(w.yx * 9.0 + 3.0)) * 0.25;
    let cell = warp_cells(w * 4.0 + jit);
    let size = 0.3 * (0.35 + 0.65 * fract(cell.z * 7.3));
    // They gather in drifts, with bare earth between.
    let gather = smoothstep(0.45, 0.7, warp_noise(w * 0.42 + 21.0));
    let on = step(0.96 - 0.3 * gather + wear * 0.05, cell.z) * warp_fade(0.05, fw);
    let stone = (1.0 - smoothstep(size * 0.8, size, cell.x)) * on;
    let dome = sqrt(max(0.0, 1.0 - cell.x * cell.x / (size * size)));
    // Pale weathered stone, lit a little more on top, and a damp dark rim
    // in the dirt around it where it is bedded in.
    let tone = 0.55 + 0.6 * fract(cell.z * 13.1);
    let pebble = mix(DR_SOIL * 1.6, DR_ROCK, 0.5) * tone * (0.82 + 0.25 * dome);
    let rim = (1.0 - smoothstep(size, size * 1.6, cell.x)) * (1.0 - stone) * on;
    c *= 1.0 - 0.3 * rim;
    c = mix(c, pebble, stone);
    let grit = mix(0.5, warp_noise(w * 31.0), warp_fade(0.02, fw));
    c *= 0.86 + 0.28 * grit;
    let clod = mix(0.5, warp_noise(w * 3.4 + base * 2.0), warp_fade(0.15, fw));
    c *= 0.74 + 0.52 * clod;
    // Damp hollows and drier crowns, a stride or two across.
    c *= 0.72 + 0.5 * smoothstep(0.25, 0.7, warp_fbm(w * 0.23 + 60.0, fw * 0.23));
    // Drifts of gravel with some fists of rock, thinned out by riding.
    let drift = smoothstep(0.42, 0.66, warp_noise(w * 0.31 + 90.0) * 0.65 + gather * 0.35);
    let far = warp_fade(0.09, fw);
    let rock_at = dr_stones(w, DR_BIG, 0.3, 0.9 - 0.25 * drift + 0.1 * wear, fw) * warp_fade(0.2, fw);
    var gravel = vec4<f32>(0.0);
    if !SURFACE_LOW_DETAIL { gravel = dr_stones(w + 40.0, DR_GRAVEL, 0.42, 0.93 - 0.6 * drift * (1.0 - 0.6 * wear), fw) * far; }
    // Dried mud: plates with dark gaps, off the ridden line.
    let crusty = smoothstep(0.5, 0.62, warp_noise(w * 0.19 + 140.0)) * (1.0 - wear) * (1.0 - drift);
    var plates = 0.0;
    if crusty > 0.0 && !SURFACE_LOW_DETAIL { plates = warp_cracks(w, 0.55, 0.035, fw, 0.75) * crusty; }
    let rippled = sand * smoothstep(0.5, 0.68, warp_noise(w * 0.14 + 200.0)) * (1.0 - wear) * (1.0 - crusty) * warp_fade(0.12, fw);
    let bend = warp_noise(w * 0.5 + 8.0) * 2.2 + warp_noise(w * 1.7) * 0.5;
    var wave = 0.5;
    if rippled > 0.0 { wave = dr_ripple(w, bend); }
    c *= 1.0 + (wave - 0.5) * 0.22 * rippled;
    c *= 1.0 - 0.5 * plates;
    c *= 1.0 - 0.45 * max(rock_at.w * (1.0 - rock_at.x), gravel.w * (1.0 - gravel.x));
    // Hard flecks of dark grit and pale chips.
    let fleck = warp_noise(w * 13.0 + 70.0);
    c *= 1.0 + (smoothstep(0.72, 0.8, fleck) * 0.3 - smoothstep(0.28, 0.2, fleck) * 0.3) * warp_fade(0.05, fw);
    let bare = mix(DR_SOIL * 1.7, DR_ROCK, 0.45 * (1.0 - sand));
    c = mix(c, bare * (0.5 + 0.65 * gravel.z) * (0.75 + 0.3 * gravel.y), gravel.x);
    c = mix(c, bare * (0.55 + 0.5 * rock_at.z) * (0.75 + 0.3 * rock_at.y), rock_at.x);
    // Within a pixel or so of a stone the bump samples look for it too.
    (*keep).litter = vec2<f32>(select(0.0, 1.0, rock_at.w > 0.0), select(0.0, far, gravel.w > 0.0));
    (*keep).crust = select(0.0, crusty, plates > 0.0);
    (*keep).ripple = rippled;
    (*keep).bend = bend;
    // Ridden ground is packed, darker and smoother.
    c *= 1.0 - 0.18 * wear;
    (*keep).base = base;
    // Bare earth well clear of a stone has none a pixel away either.
    (*keep).pebble = select(0.0, on, cell.x < size + fw * 8.0);
    (*keep).here = 0.0;
    if wear > 0.15 {
        (*keep).weave = warp_noise(w.yx * vec2<f32>(0.11, 0.06) + 47.0) * 5.0;
        (*keep).here = smoothstep(0.4, 0.65, warp_noise(w.yx * vec2<f32>(0.17, 0.8) + 5.0));
    }
    let groove = dr_groove(w, fw, (*keep).weave, (*keep).here) * smoothstep(0.15, 0.7, wear);
    c *= 1.0 - 0.34 * groove;
    let ruts = mix(0.5, warp_noise(w * vec2<f32>(6.0, 1.5)), warp_fade(0.1, fw));
    return DrMat(c, stone * dome * 0.012 + grit * 0.006 + ruts * 0.02 * wear + base * 0.04 + clod * 0.03 - groove * 0.05
        + rock_at.x * rock_at.y * 0.07 + gravel.x * gravel.y * 0.022 - plates * 0.02 + (wave - 0.5) * 0.018 * rippled, 0.95 - 0.15 * wear);
}

fn dr_rock(p: vec3<f32>, n: vec3<f32>, fw: f32, loose: f32, keep: ptr<function, DrKeep>) -> DrMat {
    // Layers a little tilted, broken by cracks, spotted with lichen.
    let q = p * 0.55;
    let warp = dr_fbm3(q * 0.6, fw * 0.33);
    let strata = sin((p.y + p.x * 0.18 + warp * 3.0) * 3.1) * 0.5 + 0.5;
    let grain = dr_fbm3(p * 2.2, fw * 2.2);
    (*keep).warp = warp;
    let speck = mix(0.5, warp_noise3(p * 19.0), warp_fade(0.03, fw));
    var c = DR_ROCK * (0.72 + 0.28 * strata) * (0.75 + 0.5 * grain) * (0.88 + 0.24 * speck);
    let a = abs(n);
    var h = grain * 0.12 + strata * 0.04;
    if a.y > 0.72 && loose > 0.5 {
        // Lying rock is broken into loose stones of every size, raised, each
        // its own tone, with fine grit filling the ground between them.
        let jit = vec2<f32>(warp_noise(p.xz * 2.3), warp_noise(p.zx * 2.3 + 4.0)) * 0.6;
        let big = warp_cells(p.xz * 1.1 + jit);
        let small = warp_cells(p.xz * 3.7 + jit * 2.0 + 9.0);
        let use_big = big.z > 0.6;
        let cell = select(small, big, use_big);
        let lie = smoothstep(0.72, 0.85, a.y);
        let size = select(0.42, 0.5, use_big) * (0.6 + 0.4 * fract(cell.z * 5.7));
        let on = select(step(0.35, cell.z), 1.0, use_big);
        let stone = (1.0 - smoothstep(size * 0.75, size, cell.x)) * on * warp_fade(0.06, fw);
        let dome = sqrt(max(0.0, 1.0 - cell.x * cell.x / (size * size)));
        (*keep).big = use_big;
        (*keep).loose = select(0.0, on, cell.x < size + fw * 8.0);
        let rim = (1.0 - smoothstep(size, size * 1.5, cell.x)) * (1.0 - stone) * on;
        let fines = (0.55 + 0.25 * mix(0.5, warp_noise(p.xz * 23.0), warp_fade(0.02, fw))) * (1.0 - 0.35 * rim);
        let tone = (0.7 + 0.55 * fract(cell.z * 17.0)) * (0.85 + 0.2 * dome);
        c *= mix(1.0, mix(fines, tone, stone), lie);
        h += lie * (select(0.03, 0.08, use_big) * dome * stone);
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

// Snow crust broken by the wind: ragged low scales across the wind. 0..1.
fn dr_windcut(w: vec2<f32>, drift: f32, fw: f32) -> f32 {
    let n = warp_noise(w * vec2<f32>(1.3, 4.2) + drift * 3.0) * 0.65 + warp_noise(w * vec2<f32>(4.0, 9.0) + 5.0) * 0.35;
    return mix(0.5, smoothstep(0.42, 0.56, n), smoothstep(0.35, 0.6, drift) * warp_fade(0.1, fw));
}

fn dr_snow(p: vec3<f32>, fw: f32) -> DrMat {
    let w = p.xz;
    let drift = warp_fbm(w * 0.18, fw * 0.18);
    let ripple = mix(0.5, warp_noise(w * vec2<f32>(0.8, 3.2) + drift * 2.0), warp_fade(0.08, fw));
    // Wind crust: faint ridges, and sparkle where a crystal faces the sun.
    let crust = mix(0.5, warp_noise(w * 14.0 + drift * 3.0), warp_fade(0.03, fw));
    let cut = dr_windcut(w, drift, fw);
    let c = DR_SNOW * (0.9 + 0.1 * drift) * (0.96 + 0.06 * crust) * (0.96 + 0.08 * cut);
    return DrMat(c, drift * 0.14 + ripple * 0.035 + crust * 0.006 + cut * 0.02, 0.55);
}

// Fallen leaves, twigs and cones: ragged flecks in two sizes. x light ones,
// y dark ones.
fn dr_flecks(w: vec2<f32>, fw: f32) -> vec2<f32> {
    let a = warp_noise(w * vec2<f32>(9.0, 6.0) + 12.0) * 0.6 + warp_noise(w.yx * vec2<f32>(23.0, 15.0)) * 0.4;
    return vec2<f32>(smoothstep(0.56, 0.64, a), smoothstep(0.42, 0.34, a)) * warp_fade(0.07, fw);
}
fn dr_moss(w: vec2<f32>, fw: f32) -> f32 {
    let n = warp_fbm(w * 0.9 + 5.0, fw * 0.9) + (warp_noise(w * 6.5 + 31.0) - 0.5) * 0.3 * warp_fade(0.1, fw);
    return smoothstep(0.6, 0.68, n);
}

fn dr_litter(p: vec3<f32>, fw: f32) -> DrMat {
    let w = p.xz;
    let tuft_patch = warp_fbm(w * 0.6 + 77.0, fw * 0.6);
    let fleck = dr_flecks(w, fw);
    var c = DR_LITTER * (0.8 + 0.4 * tuft_patch) * (1.0 + 0.7 * fleck.x - 0.45 * fleck.y);
    // Moss in the damp hollows, leaves lying on it.
    let moss = dr_moss(w, fw) * (1.0 - fleck.x * 0.7);
    c = mix(c, vec3<f32>(0.045, 0.07, 0.022) * (0.8 + 0.4 * tuft_patch) * (1.0 - 0.35 * fleck.y), moss);
    return DrMat(c, (fleck.x - fleck.y) * 0.012 + moss * 0.02 + tuft_patch * 0.03, 0.93);
}

// Heights alone, for the bump samples: the same terms as the materials
// above, without the colour work.
fn dr_grass_h(p: vec3<f32>, fw: f32) -> f32 {
    let w = p.xz;
    let clump = mix(0.5, warp_noise(w * 4.3), warp_fade(0.12, fw));
    let blade = mix(0.5, warp_noise(w * vec2<f32>(41.0, 33.0)), warp_fade(0.03, fw));
    var tuft = 0.5;
    if !SURFACE_LOW_DETAIL { tuft = dr_clumps(w, fw).x; }
    return clump * 0.04 + blade * 0.01 + tuft * 0.03;
}

fn dr_soil_h(p: vec3<f32>, fw: f32, wear: f32, keep: DrKeep) -> f32 {
    let w = p.xz;
    var h = keep.base * 0.04;
    if keep.pebble > 0.0 {
        let jit = vec2<f32>(warp_noise(w * 9.0), warp_noise(w.yx * 9.0 + 3.0)) * 0.25;
        let cell = warp_cells(w * 4.0 + jit);
        let size = 0.3 * (0.35 + 0.65 * fract(cell.z * 7.3));
        let stone = (1.0 - smoothstep(size * 0.8, size, cell.x)) * keep.pebble;
        h += stone * sqrt(max(0.0, 1.0 - cell.x * cell.x / (size * size))) * 0.012;
    }
    let grit = mix(0.5, warp_noise(w * 31.0), warp_fade(0.02, fw));
    let ruts = mix(0.5, warp_noise(w * vec2<f32>(6.0, 1.5)), warp_fade(0.1, fw));
    let clod = mix(0.5, warp_noise(w * 3.4 + keep.base * 2.0), warp_fade(0.15, fw));
    let groove = dr_groove(w, fw, keep.weave, keep.here) * smoothstep(0.15, 0.7, wear);
    if keep.litter.x > 0.0 {
        let s = dr_stones(w, DR_BIG, 0.3, 0.0, fw) * warp_fade(0.2, fw);
        h += s.x * s.y * 0.07;
    }
    if keep.litter.y > 0.0 {
        let s = dr_stones(w + 40.0, DR_GRAVEL, 0.42, 0.0, fw) * keep.litter.y;
        h += s.x * s.y * 0.022;
    }
    if keep.crust > 0.0 { h -= warp_cracks(w, 0.55, 0.035, fw, 0.75) * keep.crust * 0.02; }
    if keep.ripple > 0.0 { h += (dr_ripple(w, keep.bend) - 0.5) * 0.018 * keep.ripple; }
    return h + grit * 0.006 + ruts * 0.02 * wear + clod * 0.03 - groove * 0.05;
}

fn dr_rock_h(p: vec3<f32>, n: vec3<f32>, fw: f32, loose: f32, keep: DrKeep) -> f32 {
    let strata = sin((p.y + p.x * 0.18 + keep.warp * 3.0) * 3.1) * 0.5 + 0.5;
    let grain = dr_fbm3(p * 2.2, fw * 2.2);
    var h = grain * 0.12 + strata * 0.04;
    let a = abs(n);
    if a.y > 0.72 && loose > 0.5 {
        if keep.loose > 0.0 {
            let jit = vec2<f32>(warp_noise(p.xz * 2.3), warp_noise(p.zx * 2.3 + 4.0)) * 0.6;
            let at = select(p.xz * 3.7 + jit * 2.0 + 9.0, p.xz * 1.1 + jit, keep.big);
            let cell = warp_cells(at);
            let size = select(0.42, 0.5, keep.big) * (0.6 + 0.4 * fract(cell.z * 5.7));
            let stone = (1.0 - smoothstep(size * 0.75, size, cell.x)) * keep.loose * warp_fade(0.06, fw);
            let dome = sqrt(max(0.0, 1.0 - cell.x * cell.x / (size * size)));
            h += smoothstep(0.72, 0.85, a.y) * (select(0.03, 0.08, keep.big) * dome * stone);
        }
    } else {
        let uv = select(p.xy, p.zy, a.x > a.z);
        h -= warp_cracks(uv, 1.6, 0.02, fw, 0.55) * 0.04;
    }
    return h;
}

fn dr_snow_h(p: vec3<f32>, fw: f32) -> f32 {
    let w = p.xz;
    let drift = warp_fbm(w * 0.18, fw * 0.18);
    let ripple = mix(0.5, warp_noise(w * vec2<f32>(0.8, 3.2) + drift * 2.0), warp_fade(0.08, fw));
    let crust = mix(0.5, warp_noise(w * 14.0 + drift * 3.0), warp_fade(0.03, fw));
    return drift * 0.14 + ripple * 0.035 + crust * 0.006 + dr_windcut(w, drift, fw) * 0.02;
}

fn dr_litter_h(p: vec3<f32>, fw: f32) -> f32 {
    let w = p.xz;
    let fleck = dr_flecks(w, fw);
    return (fleck.x - fleck.y) * 0.012 + dr_moss(w, fw) * (1.0 - fleck.x * 0.7) * 0.02 + warp_fbm(w * 0.6 + 77.0, fw * 0.6) * 0.03;
}

// Where loose ground is looked up: from above, or on a steep face from the
// side it faces, or the pattern would be drawn out down the wall.
fn dr_lay(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let a = abs(n);
    if a.y > 0.55 { return p; }
    return select(vec3<f32>(p.x, 0.0, p.y), vec3<f32>(p.z, 0.0, p.y), a.x > a.z);
}

// The ground at p: each material's look, blended by weight and by height so
// rock pokes through grass and snow fills the hollows before it covers all.
// Only the materials present here are worked out; `k` keeps the blend so the
// bump samples can reuse it.
struct DrBlend { m: DrMat, k: array<f32, 5>, keep: DrKeep };
fn dr_blend(p: vec3<f32>, n: vec3<f32>, fw: f32, g: DrGround) -> DrBlend {
    let grass_w = max(0.0, 1.0 - g.m.x - g.m.y - g.m.z - g.m.w);
    let w0 = array<f32, 5>(grass_w, g.m.y, g.m.x, g.m.z, g.m.w);
    var mats = array<DrMat, 5>(
        DrMat(vec3<f32>(0.0), 0.0, 0.0), DrMat(vec3<f32>(0.0), 0.0, 0.0), DrMat(vec3<f32>(0.0), 0.0, 0.0),
        DrMat(vec3<f32>(0.0), 0.0, 0.0), DrMat(vec3<f32>(0.0), 0.0, 0.0));
    var keep = DR_FRESH;
    let l = dr_lay(p, n);
    if w0[0] > 0.01 { mats[0] = dr_grass(l, fw); }
    if w0[1] > 0.01 { mats[1] = dr_soil(l, fw, g.wear, g.sand * smoothstep(0.78, 0.92, n.y), &keep); }
    if w0[2] > 0.01 { mats[2] = dr_rock(p, n, fw, 1.0, &keep); }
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
        w0[0] + mats[0].h * 3.0 + edge * 0.35,
        w0[1] + mats[1].h * 3.0 - edge * 0.25,
        w0[2] + mats[2].h * 2.0 + edge * 0.3,
        w0[3] + mats[3].h * 2.0 - edge * 0.2,
        w0[4] + mats[4].h * 3.0 + edge * 0.2);
    var top = -9.0;
    for (var i = 0; i < 5; i++) { if w0[i] > 0.01 { top = max(top, a[i]); } }
    var k = array<f32, 5>(0.0, 0.0, 0.0, 0.0, 0.0);
    var sum = 0.0;
    for (var i = 0; i < 5; i++) {
        k[i] = select(0.0, max(a[i] - top + 0.18, 0.0), w0[i] > 0.01);
        sum += k[i];
    }
    sum = max(sum, 1e-4);
    var c = vec3<f32>(0.0);
    var h = 0.0;
    var r = 0.0;
    for (var i = 0; i < 5; i++) {
        k[i] /= sum;
        c += mats[i].c * k[i];
        h += mats[i].h * k[i];
        r += mats[i].r * k[i];
    }
    return DrBlend(DrMat(c, h, r), k, keep);
}

// The blended height at p with the blend already known.
fn dr_blend_h(p: vec3<f32>, n: vec3<f32>, fw: f32, wear: f32, k: array<f32, 5>, keep: DrKeep) -> f32 {
    var h = 0.0;
    let l = dr_lay(p, n);
    if k[0] > 0.0 { h += k[0] * dr_grass_h(l, fw); }
    if k[1] > 0.0 { h += k[1] * dr_soil_h(l, fw, wear, keep); }
    if k[2] > 0.0 { h += k[2] * dr_rock_h(p, n, fw, 1.0, keep); }
    if k[3] > 0.0 { h += k[3] * dr_snow_h(l, fw); }
    if k[4] > 0.0 { h += k[4] * dr_litter_h(l, fw); }
    return h;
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
    let b = dr_blend(s.p, n, fw, g);
    let m = b.m;
    // Bump: the height's change across the pixel, from two more samples of
    // the materials' heights under the same blend.
    let h1 = dr_blend_h(s.p + s.dx, n, fw, g.wear, b.k, b.keep);
    let h2 = dr_blend_h(s.p + s.dy, n, fw, g.wear, b.k, b.keep);
    let bn = warp_bump(n, s.dx, s.dy, h1 - m.h, h2 - m.h);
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
    var keep = DR_FRESH;
    let bed = dr_rock(vec3<f32>(bed_at.x, 0.0, bed_at.z), vec3<f32>(0.0, 1.0, 0.0), fw, 1.0, &keep).c * vec3<f32>(0.62, 0.6, 0.5);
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
            var keep = DR_FRESH;
            let r = dr_rock(s.p, n, fw, 0.0, &keep);
            let tint = clamp(col / DR_ROCK, vec3<f32>(0.25), vec3<f32>(3.0));
            let h1 = dr_rock_h(s.p + s.dx, n, fw, 0.0, keep);
            let h2 = dr_rock_h(s.p + s.dy, n, fw, 0.0, keep);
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
