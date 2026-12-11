// Hollowhearth's cut-paper world. Every chunk mesh vertex carries its
// tile in uv.x (material * 4 + face: 0 front, 1 side, 2 top, 3 back wall)
// and its light in uv.y: the whole part is light from torches, crystals
// and magma (0..63), the fraction how open to the sky it is (0..1).
// Sky openness darkens the albedo (caves are dark by day too); emitted
// light glows on its own, so torches light a cave at night.
// Material ids are content/tiles.module.luau's. Functions are hh_.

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

// Tiles are not lit by the sun: they glow with the light they should
// have, measured against the exposure (main.luau sets the same exposure
// from the same clock). So a cave is dark by day, a torch lights it at
// night, and the people (lit by sun, sky and lamps) stand out.
//
// The clock is a pure function of game time (Lighting::time = ticks /
// tick rate), the day length and start from the surface kind:
// kind = 1 + day_length * 2 + start (day_length 0 short, 1 normal,
// 2 long; start 0 morning, 1 evening). Keep in step with main.luau.
const HH_DAWN: f32 = 5.5;
const HH_DUSK: f32 = 19.5;
const HH_EV_DAY: f32 = 13.0;
const HH_EV_NIGHT: f32 = 5.0;
const HH_NIGHT_SKY: f32 = 0.16; // moonlight against full day
// Screen brightness of a white tile in full light (1 = the tone curve's white).
const HH_WHITE: f32 = 0.62;
// Reflected light in an unlit cave keeps cut edges legible. Local lamps
// still supply most of the light in a room.
const HH_DEEP: f32 = 0.14;

fn hh_hour(t: f32, kind: u32) -> f32 {
    let dl = (kind - 1u) / 2u;
    let st = (kind - 1u) % 2u;
    var day_s = 480.0;
    var night_s = 240.0;
    if dl == 0u { day_s = 300.0; night_s = 150.0; }
    if dl == 2u { day_s = 840.0; night_s = 360.0; }
    let start = select(8.0, 20.0, st == 1u);
    // Seconds since a dawn at the start.
    var t0 = (start - HH_DAWN) / (HH_DUSK - HH_DAWN) * day_s;
    if start >= HH_DUSK { t0 = day_s + (start - HH_DUSK) / (24.0 - HH_DUSK + HH_DAWN) * night_s; }
    let w = (t + t0) % (day_s + night_s);
    if w < day_s { return HH_DAWN + w / day_s * (HH_DUSK - HH_DAWN); }
    return (HH_DUSK + (w - day_s) / night_s * (24.0 - HH_DUSK + HH_DAWN)) % 24.0;
}

// 1 by day, 0 by night, with a dawn and a dusk.
fn hh_daylight(h: f32) -> f32 {
    return smoothstep(HH_DAWN, HH_DAWN + 1.5, h) * (1.0 - smoothstep(HH_DUSK - 1.5, HH_DUSK, h));
}

fn hh_rgb(hex: u32) -> vec3<f32> {
    let c = vec3<f32>(f32((hex >> 16u) & 255u), f32((hex >> 8u) & 255u), f32(hex & 255u)) / 255.0;
    return warp_srgb_to_linear(c);
}

fn hh_base(m: u32) -> vec3<f32> {
    switch m {
        case 1u: { return hh_rgb(0xc08041u); }
        case 2u: { return hh_rgb(0xc08041u); }
        case 3u: { return hh_rgb(0xbf9159u); }
        case 4u: { return hh_rgb(0xebc77eu); }
        case 5u: { return hh_rgb(0xd69d4cu); }
        case 6u: { return hh_rgb(0xeef3f8u); }
        case 7u: { return hh_rgb(0x9fd0eeu); }
        case 8u: { return hh_rgb(0x785663u); }
        case 9u: { return hh_rgb(0x9a62d6u); }
        case 10u: { return hh_rgb(0x6b4a2bu); }
        case 11u: { return hh_rgb(0x685966u); }
        case 12u: { return hh_rgb(0x5a1d10u); }
        case 13u: { return hh_rgb(0xbf9159u); }
        case 14u: { return hh_rgb(0xbf9159u); }
        case 15u: { return hh_rgb(0x9c805eu); }
        case 16u: { return hh_rgb(0x685966u); }
        case 17u: { return hh_rgb(0xd69d4cu); }
        case 18u: { return hh_rgb(0x6e4a2au); }
        case 19u: { return hh_rgb(0x3f7d32u); }
        case 20u: { return hh_rgb(0xa8763eu); }
        case 21u: { return hh_rgb(0x8e6a58u); }
        case 22u: { return hh_rgb(0xa8763eu); }
        case 23u: { return hh_rgb(0xa8763eu); }
        case 24u: { return hh_rgb(0x7a5230u); }
        case 25u: { return hh_rgb(0x6e4a2au); }
        case 26u: { return hh_rgb(0x86dec6u); }
        case 27u: { return hh_rgb(0x524854u); }
        case 28u: { return hh_rgb(0x6b5a50u); }
        case 29u: { return hh_rgb(0x9a6b3au); }
        case 30u: { return hh_rgb(0x5d6d7au); }
        case 31u: { return hh_rgb(0xd9cfb8u); }
        case 32u: { return hh_rgb(0x2f5d3au); }
        case 33u: { return hh_rgb(0x409eaau); }
        case 34u: { return hh_rgb(0xc9d3dcu); }
        case 35u: { return hh_rgb(0xffb23au); }
        case 36u: { return hh_rgb(0x3b3a3fu); }
        case 37u: { return hh_rgb(0xa68b70u); }
        case 38u: { return hh_rgb(0xa26f46u); }
        case 39u: { return hh_rgb(0x2a2218u); }
        default: { return vec3<f32>(1.0, 0.0, 1.0); }
    }
}

// Ore speckle colour, or zero.
fn hh_ore(m: u32) -> vec3<f32> {
    switch m {
        case 13u: { return hh_rgb(0x3fd69au); }
        case 14u: { return hh_rgb(0xd9825au); }
        case 15u: { return hh_rgb(0xffd75au); }
        case 16u: { return hh_rgb(0xffa0b4u); }
        case 17u: { return hh_rgb(0xffb020u); }
        default: { return vec3<f32>(0.0); }
    }
}

// Two fibre scales share the same world coordinates on every chunk. Even
// after a blast, the grain on the surviving sheet stays where it was.
fn hh_paper_grain(p: vec2<f32>, fw: f32) -> f32 {
    let pulp = warp_noise(p * 9.0);
    var grain = (pulp - 0.5) * 0.12 * warp_fade(0.10, fw);
    if !SURFACE_LOW_DETAIL && fw < 0.08 {
        let along = vec2<f32>(p.x + 0.43 * p.y, p.y - 0.28 * p.x);
        let fibre = warp_noise(along * vec2<f32>(10.0, 42.0));
        grain += (fibre - 0.5) * 0.17 * warp_fade(0.024, fw);
        // A scattering of individual, differently oriented paper fibres.
        // The entire stroke fits its lattice square, including the AA edge.
        let lattice = p * 7.0;
        let seed = warp_h22(floor(lattice));
        let offset = fract(lattice) - (0.36 + 0.28 * seed);
        let axis = normalize(vec2<f32>(1.0, 2.8 * (seed.y - 0.5)));
        let stroke = offset - axis * clamp(dot(offset, axis), -0.21, 0.21);
        let aa = clamp(fw * 3.5, 0.007, 0.12);
        let hair = 1.0 - smoothstep(0.0, 0.021 + aa, length(stroke));
        grain += (seed.x - 0.35) * hair * 0.76 * warp_fade(0.019, fw);
    }
    return 1.0 + grain;
}

// Broad sheets overlap at torn seams. The dark lip is on the underlying
// sheet, the pale pulp on the edge facing it. Distances are in metres.
fn hh_sheets(p: vec2<f32>, fw: f32, ink: vec3<f32>) -> vec3<f32> {
    let fold = warp_noise(p * vec2<f32>(0.18, 0.12));
    let tear = warp_noise(p * vec2<f32>(1.35, 0.62));
    let nick = (warp_noise(p * 7.5) - 0.5) * 0.11 * warp_fade(0.13, fw);
    let height = p.y * 0.92 + p.x * 0.09 + fold * 2.4 + (tear - 0.5) * 0.50 + nick;
    let course = height / 2.15;
    let edge = fract(course) * 2.15;
    let tint = warp_h11(floor(course) + 71.0);
    var c = ink * mix(vec3<f32>(0.76, 0.63, 0.56), vec3<f32>(1.10, 1.10, 1.02), tint);
    let aa = clamp(fw * 0.7, 0.008, 0.16);
    let shadow = 1.0 - smoothstep(0.035, 0.19 + aa, edge);
    let pulp = 1.0 - smoothstep(0.018, 0.055 + aa, 2.15 - edge);
    c *= 1.0 - shadow * 0.42;
    return mix(c, hh_rgb(0xf6d8a6u), pulp * (0.50 + 0.25 * tear) * warp_fade(0.055, fw));
}

// One cut sheet in the cave backdrop. Each strip has a roof and a floor
// with pointed folds. Both ends of the vertical repeat are inside rock.
fn hh_cutout(p: vec2<f32>, offset: f32) -> f32 {
    let band = floor(p.y / 8.0);
    let h = fract(p.y / 8.0) * 8.0;
    let x = p.x + offset;
    let ridge = warp_noise(vec2<f32>(x * 0.43, band + offset));
    let roof = warp_noise(vec2<f32>(x * 0.67, band + offset + 13.0));
    let tooth = abs(2.0 * fract(x * 0.46 + ridge * 0.88) - 1.0);
    let floor_y = 0.55 + 2.15 * ridge + (0.25 + 1.8 * roof) * max(0.0, 2.6 * tooth - 1.6);
    let roof_y = 7.65 - roof - (0.55 + 2.0 * ridge) * max(0.0, 1.0 - 3.2 * tooth);
    return max(floor_y - h, h - roof_y);
}

fn hh_cave_wall(p: vec2<f32>, fw: f32) -> vec3<f32> {
    let nick = (warp_noise(p * 4.0) - 0.5) * 0.11;
    let near = hh_cutout(p * vec2<f32>(0.76, 0.92), 31.7) + nick;
    let far = hh_cutout(p * vec2<f32>(0.99, 1.13) + vec2<f32>(2.0, 2.8), 13.1) + nick * 0.5;
    let aa = clamp(fw, 0.004, 0.09);
    var c = mix(hh_rgb(0x79a6a7u), hh_rgb(0x477f83u), smoothstep(-aa, aa, far));
    c *= 0.75 + 0.25 * smoothstep(0.0, 0.16, abs(near));
    c = mix(c, hh_rgb(0x28585bu), smoothstep(-aa, aa, near));
    c *= 1.0 + 0.28 * (1.0 - smoothstep(aa, aa + 0.025, abs(near)));
    return c * hh_paper_grain(p, fw);
}

// Parallax layers behind the world (lib/backdrop): layer 0 a treeline,
// 1 hills, 2 mountains; four biome tints each. Soft, low in detail and
// hazed toward the sky colour by depth, so they read as out of focus.
fn hh_backdrop(s: SurfaceIn, code: u32) -> SurfaceOut {
    let layer = code / 4u;
    let biome = code % 4u;
    var c = vec3<f32>(0.0);
    switch biome {
        case 1u: { c = select(select(hh_rgb(0xc9a36au), hh_rgb(0xb98d58u), layer == 1u), hh_rgb(0xa88a6au), layer == 2u); }
        case 2u: { c = select(select(hh_rgb(0x2f4a52u), hh_rgb(0x8fa6b8u), layer == 1u), hh_rgb(0xdde8f2u), layer == 2u); }
        case 3u: { c = select(select(hh_rgb(0x2a2f4au), hh_rgb(0x3d3a5eu), layer == 1u), hh_rgb(0x56527au), layer == 2u); }
        default: { c = select(select(hh_rgb(0x34615bu), hh_rgb(0x59827fu), layer == 1u), hh_rgb(0x799aabu), layer == 2u); }
    }
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    // Broad, soft variation only: no detail finer than a few metres.
    let n = warp_fbm(s.p.xy * vec2<f32>(0.05, 0.08) / (1.0 + f32(layer)), fw);
    c *= 0.82 + 0.3 * n;
    // Metres below the silhouette's edge: a lit rim, darker and mistier
    // further down, so each layer has volume and the valleys fill with haze.
    let below = dot(vec3<f32>(s.uv0.y, s.uv1.y, s.uv2.y), s.bary);
    let reach = 5.0 * (1.0 + f32(layer) * 2.5);
    let sheet_rim = 1.0 - smoothstep(0.0, 0.14 + fw, below);
    c *= (1.0 + sheet_rim * 0.32) * mix(1.12, 0.78, smoothstep(0.0, reach, below));
    c *= hh_paper_grain(s.p.xy, fw);
    let day = hh_daylight(hh_hour(s.time, s.kind));
    let ev = mix(HH_EV_NIGHT, HH_EV_DAY, day);
    let white = HH_WHITE * 1.2 * exp2(ev);
    let sky_day = hh_rgb(0xa9c8e8u);
    let sky_night = hh_rgb(0x1c2436u);
    let dusk = smoothstep(0.0, 0.5, day) * (1.0 - smoothstep(0.5, 1.0, day));
    let sky = mix(sky_night, sky_day, day) + hh_rgb(0xff9a5au) * dusk * 0.35;
    let moon = mix(vec3<f32>(0.5, 0.6, 0.9) * HH_NIGHT_SKY, vec3<f32>(1.0), day);
    // Haze grows with depth and toward each silhouette's foot.
    var haze = 0.0;
    if layer == 1u { haze = 0.15; }
    if layer == 2u { haze = 0.4; }
    haze = min(1.0, haze + 0.35 * smoothstep(reach * 0.4, reach * 2.5, below));
    let lit = c * (HH_DEEP + moon * 1.1);
    let col = mix(lit, sky * mix(0.25, 1.0, day), haze);
    return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, col * white);
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    if s.kind < 1u || s.kind > 6u {
        return SurfaceOut(s.tint, s.n, s.rough, s.metal, vec3<f32>(0.0));
    }
    let code = u32(s.uv0.x + 0.5);
    let m = code / 4u;
    let face = code % 4u;
    // Light per corner, blended across the triangle.
    let e = vec3<f32>(floor(s.uv0.y), floor(s.uv1.y), floor(s.uv2.y)) / 63.0;
    let k = vec3<f32>(fract(s.uv0.y), fract(s.uv1.y), fract(s.uv2.y));
    let emit = dot(e, s.bary);
    let sky = dot(k, s.bary);
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);

    // The surface's own 2D coordinates and where in the tile it is.
    var uv = s.p.xy;
    if face == 1u {
        uv = select(vec2<f32>(s.p.x + s.p.z, s.p.y), vec2<f32>(s.p.z + s.p.y, s.p.x), abs(s.n.y) > 0.5);
    } else if face == 2u {
        uv = vec2<f32>(s.p.x, s.p.z);
    }
    let cell = fract(s.p.xy);
    if m >= 60u {
        return hh_backdrop(s, m - 60u);
    }
    let fluid = m == 12u || (m >= 33u && m <= 36u) || m == 39u;
    let earth = m == 1u || m == 3u || m == 5u || m == 8u || m == 11u ||
                (m >= 13u && m <= 17u) || m == 27u || m == 37u || m == 38u;
    let cave_wall = face == 3u && (m <= 17u || m == 27u);
    var c = hh_base(m);
    var glow = 0.0;
    var glow_c = vec3<f32>(0.0);
    if earth && face == 0u {
        c = hh_sheets(uv, fw, c);
    }

    if cave_wall {
        c = hh_cave_wall(uv, fw);
    } else if m == 2u {
        c = hh_rgb(0x799357u);
    } else if m == 33u {
        // Translucent blue paper, with short, narrow ripples across the fold.
        let water_p = vec2<f32>(uv.x - s.time * 0.22, uv.y);
        let drift = warp_noise(water_p * vec2<f32>(0.95, 1.3));
        let row = water_p.y * 3.4 + (drift - 0.5) * 0.42;
        let fleck = warp_noise(vec2<f32>(water_p.x * 2.3, floor(row) * 1.7));
        let thin = 1.0 - smoothstep(0.018, 0.055 + min(fw * 2.0, 0.1), abs(fract(row) - 0.5));
        let glint = thin * smoothstep(0.48, 0.80, fleck) * warp_fade(0.065, fw);
        c = mix(hh_rgb(0x267d91u), hh_rgb(0x48a7b0u), drift);
        c = mix(c, hh_rgb(0xc0ebe1u), glint);
        if face == 2u { c = mix(c, hh_rgb(0xace2d5u), 0.55); }
        glow = 0.09 + glint * 0.18;
        glow_c = hh_rgb(0x78cecfu);
    } else if m == 39u {
        // Rock oil: near black with an oily sheen that drifts.
        let w = warp_noise(uv * 2.5 + vec2<f32>(s.time * 0.3, 0.0));
        c = mix(hh_rgb(0x1e1812u), hh_rgb(0x6a4a7au), smoothstep(0.7, 0.95, w) * 0.6);
    } else if m == 34u || m == 36u {
        c *= 0.85 + 0.3 * warp_noise(uv * 2.0 + vec2<f32>(0.0, -s.time));
    } else if m == 35u {
        let f = warp_noise(uv * 4.0 + vec2<f32>(0.0, -s.time * 3.0));
        c = mix(hh_rgb(0xff5a1au), hh_rgb(0xffe08au), f);
        glow = 0.7 + 0.3 * f;
        glow_c = c;
    } else if m >= 13u && m <= 17u {
        // Coloured inclusions stay distinct from the stock they run through.
        let cl = warp_cells(uv * select(3.0, 1.6, m == 17u));
        let speck = 1.0 - smoothstep(0.17, 0.32, cl.x);
        let ore = hh_ore(m);
        c = mix(c, ore, speck);
        if m >= 15u { glow = speck * select(0.5, 0.25, m == 17u); glow_c = ore; }
    } else if m == 9u {
        // Glowcap: purple flesh with teal spots that glow.
        let cl = warp_cells(uv * 1.7);
        let spot = smoothstep(0.3, 0.16, cl.x);
        c = mix(c, hh_rgb(0x59f2d9u), spot);
        glow = 0.15 + spot * 0.85;
        glow_c = hh_rgb(0x59f2d9u);
    } else if m == 12u {
        // Magma: a glowing flow with darker crust drifting on it.
        let f = warp_noise(uv * 1.7 + vec2<f32>(s.time * 0.2, s.time * 0.07));
        let pulse = 0.8 + 0.2 * sin(s.time * 1.7 + s.p.x * 0.6);
        glow = mix(0.35, 1.0, smoothstep(0.25, 0.75, f)) * pulse;
        glow_c = mix(hh_rgb(0xff4010u), hh_rgb(0xffb040u), f);
    } else if m == 18u || m == 31u || m == 10u {
        c *= 0.8 + 0.3 * warp_noise(vec2<f32>(uv.x * 9.0, uv.y * 1.2));
    } else if m == 19u || m == 32u {
        let leaf = warp_noise(uv * 5.0);
        c *= 0.6 + 0.6 * leaf;
    } else if m == 20u || m == 22u || m == 24u || m == 29u {
        // Boards.
        let board = fract(s.p.y * 3.0);
        c *= 0.82 + 0.25 * warp_noise(vec2<f32>(uv.x * 2.0, floor(s.p.y * 3.0) * 7.1));
        c *= 1.0 - 0.45 * smoothstep(0.08, 0.0, min(board, 1.0 - board));
    } else if m == 21u {
        let b = warp_brick(uv * vec2<f32>(1.0, 1.0), cell.y, c, fw);
        c = b.albedo;
    } else if m == 23u {
        // Ladder: two rails and rungs on a dark gap.
        let x = fract(s.p.x);
        let rail = step(abs(x - 0.5), 0.36) * step(0.28, abs(x - 0.5));
        let rung = step(fract(s.p.y * 3.0), 0.22);
        c *= max(rail, rung) * 0.9 + 0.1;
    } else if m == 25u {
        // Torch: a stick with a flame on top.
        let flame = smoothstep(0.45, 0.62, cell.y);
        c = mix(c, hh_rgb(0xffcf7au), flame);
        glow = flame * (0.85 + 0.15 * sin(s.time * 13.0 + s.p.x * 5.0));
        glow_c = hh_rgb(0xffb347u);
    } else if m == 26u {
        glow = 0.5 + 0.3 * warp_noise(uv * 7.0);
        glow_c = hh_rgb(0x86dec6u);
    } else if m == 28u {
        // The Hearth: stone round a fire that never goes out.
        let cx = abs(cell.x - 0.5);
        let fire = smoothstep(0.32, 0.18, cx) * smoothstep(0.7, 0.2, cell.y);
        let flick = 0.8 + 0.2 * sin(s.time * 9.0 + warp_noise(uv * 7.0) * 6.0);
        c = mix(c, hh_rgb(0xffa040u), fire);
        glow = fire * flick;
        glow_c = hh_rgb(0xff8a30u);
    } else if m == 30u {
        let lamp = smoothstep(0.55, 0.75, cell.y);
        glow = lamp * (0.6 + 0.4 * sin(s.time * 2.0));
        glow_c = hh_rgb(0x77ccffu);
    }

    if !fluid && !cave_wall {
        if face == 1u || face == 2u {
            // The mesher emits these faces against actual openings. A cut
            // exposes the unprinted plies through the thickness of the stock.
            let seam = abs(fract(s.p.z * 4.0 + 0.09 * warp_noise(uv * 5.0)) - 0.5);
            let ply = (1.0 - smoothstep(0.025, 0.14, seam)) * warp_fade(0.06, fw);
            c = mix(c, hh_rgb(0xf4dab3u), select(0.32, 0.69, earth));
            c *= 1.0 - 0.28 * ply;
        }
        c *= hh_paper_grain(uv, fw);
    }
    if face == 3u && !cave_wall {
        c *= 0.50;
        glow = 0.0;
    }

    let day = hh_daylight(hh_hour(s.time, s.kind));
    let ev = mix(HH_EV_NIGHT, HH_EV_DAY, day);
    let white = HH_WHITE * 1.2 * exp2(ev);
    let open = smoothstep(0.0, 1.0, sky) * mix(HH_NIGHT_SKY, 1.0, day);
    // Surfaces recede from the cut lip to the sheet behind the action.
    var shade = 1.0;
    if face == 1u { shade = 0.72; }
    if face == 2u { shade = 1.08; }
    let moon = mix(vec3<f32>(0.62, 0.72, 1.0), vec3<f32>(1.0), day);
    let ambient = select(HH_DEEP, 0.24, cave_wall);
    let light = ambient + open * moon * shade + vec3<f32>(1.0, 0.78, 0.52) * emit * emit * 0.95;
    let emission = (c * light + glow_c * glow * 1.2) * white;
    return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, emission);
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
