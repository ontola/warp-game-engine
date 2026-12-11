// Hollowhearth's tiles (surface 1). Every chunk mesh vertex carries its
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
// Least light deep underground (a hint of the rock, never pitch black).
const HH_DEEP: f32 = 0.012;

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
        case 1u: { return hh_rgb(0x7a5233u); }
        case 2u: { return hh_rgb(0x7a5233u); }
        case 3u: { return hh_rgb(0x7d7f85u); }
        case 4u: { return hh_rgb(0xd9bf7au); }
        case 5u: { return hh_rgb(0xbf9152u); }
        case 6u: { return hh_rgb(0xeef3f8u); }
        case 7u: { return hh_rgb(0x9fd0eeu); }
        case 8u: { return hh_rgb(0x4a3b4fu); }
        case 9u: { return hh_rgb(0x9a62d6u); }
        case 10u: { return hh_rgb(0x6b4a2bu); }
        case 11u: { return hh_rgb(0x3a3537u); }
        case 12u: { return hh_rgb(0x5a1d10u); }
        case 13u: { return hh_rgb(0x7d7f85u); }
        case 14u: { return hh_rgb(0x7d7f85u); }
        case 15u: { return hh_rgb(0x6e7076u); }
        case 16u: { return hh_rgb(0x3a3537u); }
        case 17u: { return hh_rgb(0xbf9152u); }
        case 18u: { return hh_rgb(0x6e4a2au); }
        case 19u: { return hh_rgb(0x3f7d32u); }
        case 20u: { return hh_rgb(0xa8763eu); }
        case 21u: { return hh_rgb(0x8e6a58u); }
        case 22u: { return hh_rgb(0xa8763eu); }
        case 23u: { return hh_rgb(0xa8763eu); }
        case 24u: { return hh_rgb(0x7a5230u); }
        case 25u: { return hh_rgb(0x6e4a2au); }
        case 26u: { return hh_rgb(0x8fd8ffu); }
        case 27u: { return hh_rgb(0x1f1d22u); }
        case 28u: { return hh_rgb(0x6b5a50u); }
        case 29u: { return hh_rgb(0x9a6b3au); }
        case 30u: { return hh_rgb(0x5d6d7au); }
        case 31u: { return hh_rgb(0xd9cfb8u); }
        case 32u: { return hh_rgb(0x2f5d3au); }
        case 33u: { return hh_rgb(0x2a6fb8u); }
        case 34u: { return hh_rgb(0xc9d3dcu); }
        case 35u: { return hh_rgb(0xffb23au); }
        case 36u: { return hh_rgb(0x3b3a3fu); }
        case 37u: { return hh_rgb(0x8a8580u); }
        case 38u: { return hh_rgb(0x5e4128u); }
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
        default: { c = select(select(hh_rgb(0x2f6a34u), hh_rgb(0x5f9452u), layer == 1u), hh_rgb(0x6f7f8cu), layer == 2u); }
    }
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    // Broad, soft variation only: no detail finer than a few metres.
    let n = warp_fbm(s.p.xy * vec2<f32>(0.05, 0.08) / (1.0 + f32(layer)), fw);
    c *= 0.82 + 0.3 * n;
    // Metres below the silhouette's edge: a lit rim, darker and mistier
    // further down, so each layer has volume and the valleys fill with haze.
    let below = dot(vec3<f32>(s.uv0.y, s.uv1.y, s.uv2.y), s.bary);
    let reach = 5.0 * (1.0 + f32(layer) * 2.5);
    c *= mix(1.2, 0.7, smoothstep(0.0, reach, below));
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
    // The world is cells of 1/8 m: every pattern is sampled once per cell
    // (q), so it reads as grains with a faint shade of their own; no
    // outlines, so a wall reads as one rough surface.
    let q = (floor(uv * 8.0) + 0.5) / 8.0;
    let grain = warp_noise(q * 11.3 + vec2<f32>(17.0, 3.0));

    var c = hh_base(m);
    var rough = 0.9;
    var glow = 0.0;
    var glow_c = vec3<f32>(0.0);
    let n1 = warp_fbm(q * 2.0, fw);
    let n2 = warp_noise(q * 7.0);
    c *= (0.84 + 0.3 * n1) * (0.94 + 0.12 * grain);
    let liquid = m == 12u || m == 33u || m == 34u || m == 35u || m == 36u || m == 39u;

    if m == 2u {
        c = hh_rgb(0x5d9b3au) * (0.8 + 0.4 * grain);
    } else if m == 33u {
        // Water: deep blue, a moving glint.
        let w = warp_noise(q * 3.0 + vec2<f32>(s.time * 0.6, s.time * 0.25));
        c = hh_rgb(0x2a6fb8u) * (0.75 + 0.4 * w);
        glow = smoothstep(0.78, 0.95, w) * 0.12;
        glow_c = hh_rgb(0x9fd8ffu);
    } else if m == 39u {
        // Rock oil: near black with an oily sheen that drifts.
        let w = warp_noise(q * 2.5 + vec2<f32>(s.time * 0.3, 0.0));
        c = mix(hh_rgb(0x1e1812u), hh_rgb(0x6a4a7au), smoothstep(0.7, 0.95, w) * 0.6);
    } else if m == 34u || m == 36u {
        c *= 0.85 + 0.3 * warp_noise(q * 2.0 + vec2<f32>(0.0, -s.time));
    } else if m == 35u {
        let f = warp_noise(q * 4.0 + vec2<f32>(0.0, -s.time * 3.0));
        c = mix(hh_rgb(0xff5a1au), hh_rgb(0xffe08au), f);
        glow = 0.7 + 0.3 * f;
        glow_c = c;
    } else if m == 3u || m == 13u || m == 14u || m == 15u || m == 16u || m == 11u || m == 27u {
        // Rock with cracks; ores as glinting specks.
        c *= 1.0 - 0.35 * warp_cracks(uv, 0.7, 0.05, fw, 0.6);
        let ore = hh_ore(m);
        if dot(ore, ore) > 0.0 {
            let cl = warp_cells(uv * 3.0);
            let speck = smoothstep(0.32, 0.18, cl.x);
            c = mix(c, ore, speck);
            rough = mix(rough, 0.35, speck);
            if m == 15u || m == 16u { glow = speck * 0.5; glow_c = ore; }
        }
    } else if m == 5u || m == 17u {
        // Sandstone in bands; amber in drops.
        c *= 0.9 + 0.12 * sin(s.p.y * 9.0 + n1 * 3.0);
        if m == 17u {
            let cl = warp_cells(uv * 1.6);
            let drop = smoothstep(0.42, 0.25, cl.x);
            c = mix(c, hh_ore(17u), drop);
            glow = drop * 0.25;
            glow_c = hh_ore(17u);
            rough = mix(rough, 0.2, drop);
        }
    } else if m == 7u {
        rough = 0.15;
    } else if m == 9u {
        // Glowcap: purple flesh with teal spots that glow.
        let cl = warp_cells(uv * 1.7);
        let spot = smoothstep(0.3, 0.16, cl.x);
        c = mix(c, hh_rgb(0x59f2d9u), spot);
        glow = 0.15 + spot * 0.85;
        glow_c = hh_rgb(0x59f2d9u);
    } else if m == 12u {
        // Magma: a glowing flow with darker crust drifting on it.
        let f = warp_noise(q * 1.7 + vec2<f32>(s.time * 0.2, s.time * 0.07));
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
        glow = 0.5 + 0.3 * n2;
        glow_c = hh_rgb(0x8fd8ffu);
        rough = 0.2;
    } else if m == 28u {
        // The Hearth: stone round a fire that never goes out.
        let cx = abs(cell.x - 0.5);
        let fire = smoothstep(0.32, 0.18, cx) * smoothstep(0.7, 0.2, cell.y);
        let flick = 0.8 + 0.2 * sin(s.time * 9.0 + n2 * 6.0);
        c = mix(c, hh_rgb(0xffa040u), fire);
        glow = fire * flick;
        glow_c = hh_rgb(0xff8a30u);
    } else if m == 30u {
        let lamp = smoothstep(0.55, 0.75, cell.y);
        glow = lamp * (0.6 + 0.4 * sin(s.time * 2.0));
        glow_c = hh_rgb(0x77ccffu);
    }

    if face == 3u {
        c *= 0.42;
        glow = 0.0;
    }

    let day = hh_daylight(hh_hour(s.time, s.kind));
    let ev = mix(HH_EV_NIGHT, HH_EV_DAY, day);
    let white = HH_WHITE * 1.2 * exp2(ev);
    let open = smoothstep(0.0, 1.0, sky) * mix(HH_NIGHT_SKY, 1.0, day);
    // Faces turned from the light a shade darker, so blocks read as blocks.
    var shade = 1.0;
    if face == 1u { shade = 0.72; }
    if face == 2u { shade = 1.08; }
    let moon = mix(vec3<f32>(0.62, 0.72, 1.0), vec3<f32>(1.0), day);
    let light = HH_DEEP + open * moon * shade + vec3<f32>(1.0, 0.78, 0.52) * emit * emit * 0.95;
    let emission = (c * light + glow_c * glow * 1.2) * white;
    return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, emission);
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
