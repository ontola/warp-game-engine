// Dead Miles' own materials: everything in the land is a box or a ball, so
// the surfaces carry the detail. Each kind (`surface = N`, see
// lib/mat.module.luau) is drawn procedurally in world space around the
// entity's colour, so one look still varies from building to building:
//
//  0 asphalt   cracked, patched, aggregate, puddles that catch the lamps
//  1 pavement  slabs with grout, a few cracked, dirt in the joints
//  2 grass     patchy, dry and dark tufts, bare earth showing through
//  3 dirt      packed earth with pebbles and ruts
//  4 brick     running bond, mortar, burnt bricks, grime from the ground up
//  5 plaster   render over brick: stains, rain streaks, bare patches
//  6 concrete  form lines, pits, cracks, soot
//  7 wood      planks with grain and gaps
//  8 metal     painted sheet, scratched, rust coming through
//  9 rust      a wreck: rust with flakes of the old paint, or burnt black
// 10 roof      tar felt in strips, gravel, standing water
// 11 foliage   leaves in clumps with dark gaps
// 12 cloth     sacking weave, dusty
// 13 rubber    tyres and bags: dull, a little wear
// 14 glass     dark windows: dirty, cracked, shards
// 15 paint     car body: gloss over grime, rust at the sills
// 16 logs      a log wall: round logs, dark chinks
//
// Edit while the game runs: it recompiles on the next frame, and a version
// that does not compile keeps the last good one running. Its own
// functions are prefixed dm_; hashes, noise, cells, cracks and the shared
// materials (asphalt, pavement, brick, plaster, concrete, wood, rust, tiles,
// bark) are the engine's warp_ library (render/src/shaders/surface_lib.wgsl),
// put in front of this file.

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

// ---------------------------------------------------------------------------
// Dead Miles' own materials, each one WarpMat sample: albedo, roughness,
// metalness and a height for bumps.

fn dm_grass(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let big = warp_fbm(uv * 0.18, fw * 0.18);
    let mid = warp_fbm(uv * 0.9 + 3.0, fw * 0.9);
    // Dry straw, dark lush tufts and bare earth.
    let straw = vec3<f32>(warp_luma(tint) * 1.5, warp_luma(tint) * 1.3, warp_luma(tint) * 0.6);
    var c = mix(tint * 0.75, straw, smoothstep(0.45, 0.75, big) * 0.6);
    c = mix(c, tint * 0.55, smoothstep(0.55, 0.75, mid) * 0.7);
    let bare = smoothstep(0.62, 0.7, warp_fbm(uv * 0.35 + 21.0, fw * 0.35));
    let earth = WARP_EARTH * (0.8 + 0.4 * mid);
    c = mix(c, earth, bare);
    // Blades: bright and dark specks at a few centimetres.
    let blade = mix(0.5, warp_noise(uv * vec2<f32>(48.0, 48.0)), warp_fade(0.03, fw));
    let blade2 = mix(0.5, warp_noise(uv * 120.0 + 5.0), warp_fade(0.012, fw));
    c *= 0.7 + 0.45 * blade * (1.0 - bare * 0.6) + 0.15 * (blade2 - 0.5);
    let h = (blade - 0.5) * 0.008 * (1.0 - bare);
    return WarpMat(c, 0.95, 0.0, h);
}

fn dm_dirt(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    var c = tint * (0.75 + 0.5 * warp_fbm(uv * 0.4, fw * 0.4));
    let fine = mix(0.5, warp_noise(uv * 40.0), warp_fade(0.03, fw));
    c *= 0.85 + 0.3 * fine;
    // Pebbles.
    let pc = warp_cells(uv * 14.0);
    let pebble = (1.0 - smoothstep(0.12, 0.28, pc.x + 0.1 * warp_noise(uv * 40.0))) * step(0.7, pc.z) * warp_fade(0.04, fw);
    c = mix(c, mix(tint, vec3<f32>(warp_luma(tint)), 0.6) * (0.8 + 0.7 * fract(pc.z * 7.0)), pebble * 0.7);
    // Ruts along the way (x) and damp in them.
    let rut = smoothstep(0.55, 0.85, warp_noise(vec2<f32>(uv.x * 0.15, uv.y * 1.6)));
    c *= 1.0 - 0.3 * rut;
    let h = (fine - 0.5) * 0.004 + pebble * 0.006 - rut * 0.01;
    return WarpMat(c, 0.95 - 0.25 * rut, 0.0, h);
}

fn dm_logs(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let d = 0.24;
    let row = floor(uv.y / d);
    let f = fract(uv.y / d);
    let id = warp_h21(vec2<f32>(row, 7.0));
    let round = sqrt(max(0.0, 1.0 - (2.0 * f - 1.0) * (2.0 * f - 1.0)));
    var c = tint * (0.7 + 0.4 * id) * (0.55 + 0.45 * round);
    let bark = mix(0.5, warp_noise(vec2<f32>(uv.x * 4.0, uv.y * 60.0)), warp_fade(0.02, fw));
    c *= 0.75 + 0.5 * bark;
    let chink = 1.0 - smoothstep(0.0, 0.12, min(f, 1.0 - f));
    c = mix(c, WARP_EARTH * 0.5, chink * 0.8);
    return WarpMat(c, 0.9, 0.0, round * 0.03 + (bark - 0.5) * 0.004);
}

fn dm_roof(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    var c = tint * (0.8 + 0.4 * warp_fbm(uv * 0.4, fw * 0.4));
    let strip = abs(fract(uv.x / 0.95) - 0.5) * 0.95;
    let seam = (1.0 - smoothstep(0.43, 0.47, strip)) ;
    let lap = smoothstep(0.44, 0.47, strip) * warp_fade(0.02, fw);
    c *= 1.0 + 0.25 * lap;
    let grit = mix(0.5, warp_noise(uv * 80.0), warp_fade(0.015, fw));
    c *= 0.85 + 0.3 * grit;
    let wet = smoothstep(0.62, 0.68, warp_fbm(uv * 0.3 + 3.0, fw * 0.3));
    c *= 1.0 - 0.4 * wet;
    let moss = smoothstep(0.65, 0.8, warp_fbm(uv * 0.8 + 17.0, fw * 0.8));
    c = mix(c, vec3<f32>(0.04, 0.06, 0.025), moss * 0.6);
    return WarpMat(c, mix(0.9, 0.1, wet), 0.0, lap * 0.004 + (grit - 0.5) * 0.002 + seam * 0.0);
}

fn dm_foliage(p: vec3<f32>, uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    // Clumps of leaves (3D, so balls work), each leaf a small cell.
    let a = warp_noise3(p * 2.2) * 0.65 + warp_noise3(p * 5.0 + 3.0) * 0.35;
    let clump = smoothstep(0.35, 0.65, a);
    let leaf = warp_cells(uv * 11.0);
    let k = warp_fade(0.05, fw);
    let lit = mix(0.5, 1.0 - leaf.x, k);
    var c = tint * (0.5 + 0.7 * clump) * (0.7 + 0.6 * lit) * (0.85 + 0.3 * mix(0.5, leaf.z, k));
    // Some leaves turned yellow, dark holes between the clumps.
    let turned = smoothstep(0.7, 0.85, warp_noise3(p * 1.3 + 9.0)) * step(0.6, leaf.z);
    c = mix(c, vec3<f32>(warp_luma(tint) * 1.7, warp_luma(tint) * 1.25, warp_luma(tint) * 0.35), turned * 0.7 * k);
    let gap = 1.0 - smoothstep(0.25, 0.45, a);
    c *= 1.0 - 0.75 * gap;
    let edge = (1.0 - smoothstep(0.0, 0.08, leaf.y)) * k;
    c *= 1.0 - 0.4 * edge;
    return WarpMat(c, 0.8, 0.0, clump * 0.05 + lit * 0.01 * k - gap * 0.03);
}

fn dm_cloth(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    // Coarse sacking: a weave of thick fibres, lumpy fill, dust and seams.
    let k = warp_fade(0.008, fw);
    let wx = abs(fract(uv.x * 60.0) - 0.5);
    let wy = abs(fract(uv.y * 60.0) - 0.5);
    let weave = mix(0.5, 0.5 + 0.8 * (wx - wy), k);
    let fibre = mix(0.5, warp_noise(vec2<f32>(uv.x * 140.0, uv.y * 12.0)), warp_fade(0.01, fw));
    let lump = warp_fbm(uv * 4.0, fw * 4.0);
    var c = tint * (0.75 + 0.35 * weave) * (0.85 + 0.3 * fibre) * (0.65 + 0.6 * lump);
    c = mix(c, WARP_EARTH * 1.5, smoothstep(0.55, 0.8, warp_fbm(uv * 0.9 + 5.0, fw)) * 0.5);
    let seam = (1.0 - smoothstep(0.004, 0.01 + fw, abs(fract(uv.x / 0.5) - 0.5) * 0.5 - 0.235)) * warp_fade(0.01, fw);
    c *= 1.0 - 0.35 * seam;
    return WarpMat(c, 0.97, 0.0, (weave - 0.5) * 0.003 + lump * 0.02);
}

fn dm_glass(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    var c = tint * 0.6;
    let dust = warp_fbm(uv * 1.5, fw * 1.5);
    c += vec3<f32>(0.01, 0.01, 0.009) * dust;
    // Some panes cracked: bright lines, the rest whole but filthy.
    let pane = warp_h21(floor(uv / 1.1));
    let crack = warp_cracks(uv, 0.35, 0.004, fw, 0.6) * step(0.6, pane);
    c = mix(c, vec3<f32>(0.12, 0.12, 0.11), crack);
    return WarpMat(c, mix(0.04, 0.35, dust * dust) + crack * 0.4, 0.0, -crack * 0.002);
}

// Floor tiles indoors: squares with grout, each a shade apart, cracked
// here and there, grimy at the edges of the room.
fn dm_floortile(uv: vec2<f32>, tint: vec3<f32>, fw: f32) -> WarpMat {
    let size = 0.33;
    let q = uv / size;
    let cell = floor(q);
    let f = fract(q);
    let k = warp_fade(0.03, fw);
    let id = warp_h21(cell + 7.0);
    var c = tint * (0.88 + 0.24 * mix(0.5, id, k));
    let e = min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y));
    let grout = (1.0 - smoothstep(0.015, 0.04 + fw / size, e)) * k;
    c = mix(c, tint * 0.45, grout);
    let crack = warp_cracks(uv, 0.5, 0.003, fw, 0.25);
    c = mix(c, tint * 0.3, crack);
    let grime = smoothstep(0.45, 0.8, warp_fbm(uv * 0.8 + 3.0, fw * 0.8));
    c = mix(c, WARP_EARTH, grime * 0.45);
    return WarpMat(c, mix(0.35, 0.8, max(grime, grout)), 0.0, -grout * 0.002 - crack * 0.002);
}

// Kinds from 64 up are the same materials indoors, under a roof that is
// gone: the sky that still gets in is mostly blocked by the walls and the
// ceiling no camera sees (lib/mat). Darker in every light, so a room is dark
// until a torch is in it.
const DM_INDOOR: f32 = 0.28;
// Bit 128: a room floor nobody has looked into yet (fog of war, main.luau).
// A hint, not a black box: a shade darker and greyer.
const DM_UNSEEN: f32 = 0.6;

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    let kind = s.kind & 63u;
    let indoor = (s.kind & 64u) != 0u;
    let unseen = (s.kind & 128u) != 0u;
    let n = s.n;
    let an = abs(n);
    let top = an.y > max(an.x, an.z);
    // Along the face: x along a wall or the ground's x, y up a wall or the
    // ground's z.
    var t1 = vec3<f32>(1.0, 0.0, 0.0);
    var t2 = vec3<f32>(0.0, 0.0, 1.0);
    if !top {
        t2 = vec3<f32>(0.0, 1.0, 0.0);
        if an.x > an.z { t1 = vec3<f32>(0.0, 0.0, 1.0); }
    }
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    let ly = clamp(s.local.y + 0.5, 0.0, 1.0);
    let eps = max(0.006, fw * 0.75);
    var o = WarpMat(s.tint, s.rough, s.metal, 0.0);
    var hx = 0.0;
    var hy = 0.0;
    var bump = 1.0;
    // The material three times: here and a step along each axis of the
    // face, for the bumps. Phones (SURFACE_LOW_DETAIL) take it once, flat.
    let taps = select(3, 1, SURFACE_LOW_DETAIL);
    for (var k = 0; k < taps; k++) {
        let q = s.p + t1 * select(0.0, eps, k == 1) + t2 * select(0.0, eps, k == 2);
        let uv = vec2<f32>(dot(q, t1), dot(q, t2));
        var r = WarpMat(s.tint, s.rough, s.metal, 0.0);
        switch kind {
            case 0u: { r = warp_asphalt(uv, s.tint, fw); }
            case 1u: { r = warp_pavement(uv, s.tint, fw); }
            case 2u: { if top { r = dm_grass(uv, s.tint, fw); } else { r = dm_dirt(uv, WARP_EARTH * 1.6, fw); } }
            case 3u: { r = dm_dirt(uv, s.tint, fw); }
            case 4u: { if top { r = warp_concrete(uv, ly, false, vec3<f32>(warp_luma(s.tint)) * 1.3, fw); } else { r = warp_brick(uv, ly, s.tint, fw); } }
            case 5u: { if top { r = warp_concrete(uv, ly, false, s.tint * 0.8, fw); } else { r = warp_plaster(uv, ly, s.tint, fw); } }
            case 6u: { r = warp_concrete(uv, ly, !top, s.tint, fw); }
            case 7u: { r = warp_wood(uv, s.tint, fw); }
            case 8u: { r = warp_rust(s.tint, uv, 0.12 + 0.3 * (1.0 - ly) * (1.0 - ly), fw); }
            case 9u: {
                // Burnt shells (dark tints) are charred with rust coming through.
                let burnt = 1.0 - smoothstep(0.01, 0.03, warp_luma(s.tint));
                r = warp_rust(s.tint, uv, mix(0.62, 0.5, burnt), fw);
                r.albedo = mix(r.albedo, r.albedo * vec3<f32>(0.35, 0.3, 0.28), burnt);
            }
            case 10u: { if top { r = dm_roof(uv, s.tint, fw); } else { r = warp_concrete(uv, ly, true, s.tint * 1.4, fw); } }
            case 11u: { r = dm_foliage(q, uv, s.tint, fw); }
            case 12u: { r = dm_cloth(uv, s.tint, fw); }
            case 13u: {
                r = WarpMat(s.tint * (0.8 + 0.4 * warp_fbm(uv * 3.0, fw * 3.0)), 0.8, 0.0, 0.0);
            }
            case 14u: { r = dm_glass(uv, s.tint, fw); }
            case 15u: {
                // Car paint: gloss going dull and rusty towards the sills.
                r = warp_rust(s.tint, uv, 0.04 + 0.35 * (1.0 - ly) * (1.0 - ly) * (1.0 - ly), fw);
                if top { r = warp_rust(s.tint, uv, 0.05, fw); }
                let grime = (1.0 - ly) * 0.5 + 0.3 * warp_fbm(uv * 0.8, fw);
                r.albedo = mix(r.albedo, WARP_EARTH, grime * 0.5);
                r.rough = mix(0.3, r.rough, grime);
            }
            case 16u: { if top { r = warp_wood(uv, s.tint, fw); } else { r = dm_logs(uv, s.tint, fw); } }
            case 19u: { r = dm_floortile(uv, s.tint, fw); }
            case 20u: { r = WarpMat(s.tint * (0.9 + 0.2 * warp_fbm(uv * 2.0, fw * 2.0)), s.rough, s.metal, 0.0); }
            case 18u: { if top { r = warp_wood(uv, s.tint, fw); } else { r = warp_bark(uv, s.tint, fw); } }
            case 17u: { if top { r = warp_tiles(select(uv, vec2<f32>(uv.x, -uv.y), n.z < 0.0), s.tint, fw); } else { r = WarpMat(s.tint * 0.7, 0.8, 0.0, 0.0); } }
            default: { bump = 0.0; }
        }
        if k == 0 { o = r; } else if k == 1 { hx = r.h; } else { hy = r.h; }
    }
    if SURFACE_LOW_DETAIL { hx = o.h; hy = o.h; }
    // The height's slope along the face tilts the normal.
    let gx = (hx - o.h) / eps;
    let gy = (hy - o.h) / eps;
    let nn = warp_tilt(n, t1, t2, gx, gy, bump * 0.8);
    if indoor { o.albedo *= DM_INDOOR; }
    if unseen {
        let grey = dot(o.albedo, vec3<f32>(0.3, 0.59, 0.11));
        o.albedo = mix(vec3<f32>(grey), o.albedo, 0.45) * DM_UNSEEN;
    }
    return SurfaceOut(max(o.albedo, vec3<f32>(0.0)), nn, clamp(o.rough, 0.03, 1.0), clamp(o.metal, 0.0, 1.0), vec3<f32>(0.0));
}
