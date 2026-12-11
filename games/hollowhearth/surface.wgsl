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

// Cloudy clumps of pulp and fine fibres embedded in the stock. All samples
// use the sheet's coordinates, including when a neighbouring chunk is cut.
fn hh_paper_grain(p: vec2<f32>, fw: f32) -> f32 {
    let clump = warp_noise(p * 2.7);
    let tooth = warp_noise(p * 16.0) - 0.5;
    var grain = (clump - 0.5) * 0.11 + tooth * 0.25 * warp_fade(0.060, fw);
    if !SURFACE_LOW_DETAIL && fw < 0.080 {
        // A fibre is a short arc of an irregular contour. Masking the contour
        // in clumps leaves bare stock between the pale and dark threads.
        let skew = vec2<f32>(dot(p, vec2<f32>(0.91, 0.42)), dot(p, vec2<f32>(-0.42, 0.91)));
        let strand = warp_noise(skew * vec2<f32>(3.7, 26.0) + vec2<f32>(clump, 2.2 * clump));
        let v = abs(strand - 0.47);
        let filament = 1.0 - smoothstep(0.012, 0.072 + min(0.10, fw * 2.8), v);
        let pinch = smoothstep(0.13, 0.38, abs(tooth));
        let cross = warp_noise(vec2<f32>(p.y * 35.0 + p.x * 17.0, p.x * 7.2));
        grain += ((cross - 0.5) * 0.20 +
            filament * pinch * select(-0.16, 0.44, tooth > 0.0)) * warp_fade(0.020, fw);
    }
    return 1.0 + grain;
}

// A lifted sheet throws a short shadow onto the stock underneath. Only
// the newly exposed inner lip is pale. d is positive inside the top sheet.
fn hh_lap(under: vec3<f32>, top: vec3<f32>, d: f32, lift: f32, fw: f32,
          raw_edge: vec3<f32>, pulp: f32) -> vec3<f32> {
    let aa = clamp(fw * 0.65, 0.003, 0.085);
    let shadow = smoothstep(-lift * 3.1 - aa, -0.003, d);
    let contact = smoothstep(-lift * 0.85 - aa, 0.0, d);
    let base = under * (1.0 - shadow * 0.26 - contact * 0.23);
    let lip = (1.0 - smoothstep(0.0, lift * (0.25 + 0.62 * pulp) + aa, d)) * warp_fade(lift, fw);
    return mix(base, mix(top, raw_edge, lip * (0.30 + 0.53 * pulp)), smoothstep(-aa, aa, d));
}

// Two separately torn pieces overlap the base wrapping. One can end
// partway along the other, making seams that fork and disappear.
fn hh_sheets(p: vec2<f32>, fw: f32, ink: vec3<f32>) -> vec3<f32> {
    let coarse = warp_noise(p * 0.64);
    let snag = warp_noise(p * 3.7);
    let stray = (warp_noise(p * 12.0) - 0.5) * 0.050 * warp_fade(0.072, fw);
    let deckle = (coarse - 0.5) * 0.44 + (snag - 0.5) * 0.15 + stray;
    let a = vec2<f32>(p.x * 0.16 - p.y * 0.10, p.y * 0.47 + p.x * 0.12);
    let b = vec2<f32>(p.x * 0.20 + p.y * 0.09, p.y * 0.31 - p.x * 0.16);
    let lower = (warp_noise(a) - 0.48) * 4.1 + deckle;
    let upper = (warp_noise(b + 18.3) - 0.57) * 4.6 - deckle * 0.90;
    let core = hh_rgb(0xffdfadu);
    let backing = ink * vec3<f32>(0.85, 0.55, 0.40);
    let kraft = hh_lap(backing, ink * vec3<f32>(1.05, 0.88, 0.73), lower,
                       0.10 + 0.06 * coarse, fw, core, snag);
    return hh_lap(kraft, ink * vec3<f32>(1.20, 1.14, 1.01), upper,
                  0.075 + 0.08 * snag, fw, core, 1.0 - snag);
}

// A torn aperture, wider than it is tall. Unequal pleats pinch the roof
// and floor in different places. The join between repeats is always solid.
fn hh_cutout(p: vec2<f32>, offset: f32) -> f32 {
    let band = floor(p.y / 8.0);
    let h = fract(p.y / 8.0) * 8.0;
    let x = p.x + offset;
    let rise = warp_noise(vec2<f32>(x * 0.37, band + offset));
    let roof = warp_noise(vec2<f32>(x * 0.51, band + offset + 13.0));
    let hem = warp_noise(vec2<f32>(x * 1.5, band + offset + 3.4));
    let tip = smoothstep(0.36, 0.88, warp_noise(vec2<f32>(x * 0.96 + rise, band - offset)));
    let fold = smoothstep(0.38, 0.86, warp_noise(vec2<f32>(x * 0.77 - roof, band + offset + 6.1)));
    let floor_y = 0.45 + 2.0 * rise + tip * tip * (0.48 + 1.55 * roof) + 0.23 * hem;
    let roof_y = 7.75 - 1.62 * roof - fold * fold * (0.65 + 1.75 * rise) - 0.20 * hem;
    return max(floor_y - h, h - roof_y);
}

fn hh_cave_wall(p: vec2<f32>, fw: f32) -> vec3<f32> {
    let pulp = warp_noise(p * 6.8);
    let nick = (warp_noise(p * 2.4) - 0.5) * 0.21 + (pulp - 0.5) * 0.076 * warp_fade(0.12, fw);
    let near = hh_cutout(p * vec2<f32>(0.76, 0.92), 31.7) + nick;
    let far = hh_cutout(p * vec2<f32>(0.99, 1.13) + vec2<f32>(2.0, 2.8), 13.1) - nick * 0.67;
    let middle = hh_lap(hh_rgb(0x7d9fa8u), hh_rgb(0x51758bu), far, 0.14, fw, hh_rgb(0x99b0b0u), pulp);
    let c = hh_lap(middle, hh_rgb(0x285858u), near, 0.17, fw, hh_rgb(0x74928bu), 1.0 - pulp);
    return c * mix(1.0, hh_paper_grain(p, fw), 0.55);
}

// A shallow fold in a coloured sheet. The two planes meet at an off-centre
// crease; the mark catches the light along only part of its length.
fn hh_fold(p: vec2<f32>, fw: f32, ink: vec3<f32>) -> vec3<f32> {
    let slant = p.x + 0.43 * p.y;
    let n = warp_noise(p * 0.85);
    let crease = fract(slant * 0.91 + 0.16 * n) - 0.48;
    let reveal = smoothstep(0.18, 0.57, n);
    let aa = clamp(fw, 0.005, 0.07);
    let plane = smoothstep(-aa, aa, crease) * (1.0 - smoothstep(0.0, 0.43, crease));
    let ridge = 1.0 - smoothstep(0.003, 0.015 + aa, abs(crease));
    return ink * (1.0 + reveal * (plane * 0.25 + ridge * 0.31));
}

// A pinched fold has two facets with opposed normals, and a narrow roll
// between them. The third component is the broken glint along that roll.
fn hh_film_fold(d: vec2<f32>, axis: vec2<f32>, bend: f32, power: f32, aa: f32) -> vec3<f32> {
    let along = dot(d, vec2<f32>(axis.y, -axis.x));
    let cut = dot(d, axis) + bend * along * abs(along);
    let extent = 1.0 - smoothstep(0.13, 1.0, abs(along));
    let slope = (2.0*smoothstep(-aa, aa, cut)-1.0) * power * extent;
    let ridge = 1.0 - smoothstep(0.004, aa + 0.012, abs(cut));
    return vec3<f32>(axis * slope, ridge * extent);
}

// Slopes of the two triangular faces that share a crinkle. Distorting the
// coordinates first breaks up the grid while keeping the ridges on the film.
fn hh_crinkle(q: vec2<f32>) -> vec2<f32> {
    let i = floor(q);
    let f = fract(q);
    let a = warp_h21(i);
    let b = warp_h21(i + vec2<f32>(1.0, 0.0));
    let c = warp_h21(i + vec2<f32>(0.0, 1.0));
    let d = warp_h21(i + 1.0);
    return mix(vec2<f32>(b-a,c-a), vec2<f32>(d-c,d-b), smoothstep(0.94,1.06,f.x+f.y));
}

// The cave wall lives on a known plane half a metre behind the grid. Bend
// the view ray at the film and shade that point on the procedural backdrop.
fn hh_cellophane(s: SurfaceIn, uv: vec2<f32>, seed: vec3<f32>, folded: bool,
                 sky: f32, lamp: f32, kind: u32) -> SurfaceOut {
    let fw = max(length(s.dx), length(s.dy));
    var slope = s.n.xy * select(0.30, 0.50, folded);
    var glint = 0.0;
    var stack = 0.0;
    if folded {
        let flat = (uv - vec2<f32>(0.30 + 0.4*seed.x, 0.32 + 0.4*seed.y))*vec2<f32>(2.8, 1.0);
        let rub = warp_noise(flat*vec2<f32>(4.5, 9.0) + 10.0*seed.xy);
        let buckle = warp_noise(flat*3.1 + 16.0*seed.zy);
        let d = flat + vec2<f32>(0.14*buckle, 0.055*rub + 0.08*buckle) - vec2<f32>(0.07);
        let aa = clamp(fw*1.1, 0.008, 0.045);
        let ridge = hh_film_fold(d, normalize(vec2<f32>(0.2+0.38*seed.z, 1.0)), 0.22, 0.29, aa);
        let tuck = hh_film_fold(d, normalize(vec2<f32>(0.78,-0.45-0.3*seed.y)), -0.17, 0.23, aa);
        let pinch = hh_film_fold(d-vec2<f32>(0.24, -0.10), normalize(vec2<f32>(0.11-seed.x, 1.0)), -0.33, 0.14, aa);
        let fold = ridge + tuck + pinch;
        let q = vec2<f32>(d.x*2.7 + d.y*1.4, d.y*4.6 - d.x*1.3) + seed.yz*18.0;
        let kinks = hh_crinkle(q) + 0.47 * hh_crinkle(q.yx*1.76 + d*2.0);
        slope += fold.xy + 0.32*kinks + vec2<f32>(0.16*buckle-0.09, 0.19*sin(2.3*d.x+seed.z));
        glint = (ridge.z*0.84 + tuck.z*0.42 + pinch.z*0.32) * smoothstep(0.25,0.88,rub);
        stack = 0.30 + 0.34*seed.y + 0.28*(1.0-smoothstep(0.0,0.35,uv.y));
        glint += smoothstep(0.955,0.997,uv.y) * (0.10+0.36*seed.x) * (0.26+0.74*rub);
    }

    let ray = normalize(s.dir);
    let normal = normalize(vec3<f32>(slope, 1.0));
    let bent = refract(ray, normal, 1.0/1.49);
    let gap = max(0.0, s.p.z + 0.5);
    let straight = ray.xy / max(0.20,-ray.z);
    let diverted = bent.xy / max(0.20,-bent.z);
    let sample_at = s.p.xy + gap*mix(straight, diverted, 0.65);
    let wall = hh_cave_wall(sample_at, fw);
    let day = hh_daylight(hh_hour(s.time, kind));
    let open = smoothstep(0.0,1.0,sky) * mix(HH_NIGHT_SKY,1.0,day);
    let moon = mix(vec3<f32>(0.62,0.72,1.0), vec3<f32>(1.0),day);
    let ambient = 0.24 + moon*open + vec3<f32>(1.0,0.78,0.52)*lamp*lamp*0.95;
    let transmittance = mix(vec3<f32>(0.49,0.85,0.96),vec3<f32>(0.17,0.56,0.93),stack);
    let scatter = hh_rgb(0x14b0ddu) * (0.24 + 0.42*stack + 0.22*abs(slope.y));
    let key = normalize(vec3<f32>(-0.39,0.67,0.67));
    let shine = pow(max(0.0, dot(normal, normalize(key-ray))), 104.0);
    // A broad reflected skylight with a thin bright rim across the folds.
    let reflected = reflect(ray, normal);
    let stripe = abs(reflected.y + 0.32*reflected.x - 0.58);
    let soft = 1.0 - smoothstep(0.0,0.34,stripe);
    let edge = 1.0 - smoothstep(0.016,0.067,stripe);
    let reflectance = shine*1.40 + glint*1.42 +
                      select(0.0, (0.16*soft + 0.85*edge)*max(0.0, reflected.z), folded);
    let gleam = mix(hh_rgb(0xcdffffu), hh_rgb(0xfff0dcu), 0.45*lamp);
    let exposure = HH_WHITE * 1.2 * exp2(mix(HH_EV_NIGHT,HH_EV_DAY,day));
    let lit = (wall*transmittance + scatter)*ambient +
              gleam*reflectance*(0.52 + 0.72*open + 0.75*lamp);
    return SurfaceOut(vec3<f32>(0.0), normal, 1.0, 0.0, lit*exposure);
}

// Each moving strip owns its sheet coordinates, pigment and light. The
// meshes can bend and slide over one another without the print drifting.
fn hh_water_strip(s: SurfaceIn) -> SurfaceOut {
    let code = floor(s.uv0 * 0.5);
    let uv = clamp((s.uv0-2.0*code)*s.bary.x + (s.uv1-2.0*code)*s.bary.y +
                   (s.uv2-2.0*code)*s.bary.z, vec2<f32>(0.0), vec2<f32>(1.0));
    let seed = warp_h13(code.x + 19.2);
    let fw = max(length(s.dx), length(s.dy));
    let sky = f32(u32(code.y) & 15u) / 15.0;
    let lamp = f32(u32(code.y) >> 4u) / 15.0;
    if s.p.z < 0.13 { return hh_cellophane(s, uv, seed, true, sky, lamp, s.kind - 76u); }
    let paper = uv * vec2<f32>(1.65, 0.34) + 10.0*seed.xy;
    let tooth = warp_noise(paper * 16.0);
    let grain = hh_paper_grain(paper, fw);

    // Dense Prussian blue, ocean blue, cyan and sea-green sheets from
    // the same paint box. A wash pools at the heel of each scissor cut.
    let colors = array(0x246794u, 0x2389bdu, 0x3780aeu, 0x2cabbeu,
                       0x36b9c3u, 0x3e9fa8u, 0x66cfc3u, 0x40b5b1u);
    let dye = hh_rgb(colors[u32(code.x) % 8u]);
    let wash = warp_noise(paper * 2.8);
    let turn = smoothstep(0.10, 0.87, uv.y + 0.17*(wash-0.5));
    var ink = dye * mix(vec3<f32>(0.57, 0.69, 0.86), vec3<f32>(1.13), turn)
                  * (0.88 + 0.22*wash);
    let score = uv.y - (0.19 + 0.23*seed.y + (uv.x-0.5)*(seed.z-0.5)*0.63);
    ink *= 0.96 + 0.10*smoothstep(-0.02, 0.03, score);

    // A cut reveals buff pulp underneath the print and a cooler, almost
    // white edge at the crest. Pale gouache sweeps follow only some crests.
    let feather = (tooth-0.5) * 0.028;
    let aa = clamp(fw * 2.2, 0.009, 0.090);
    let core = 1.0 - smoothstep(0.018, 0.045 + aa, uv.y + feather);
    ink = mix(ink, hh_rgb(0xe4c18eu), core*(0.50 + 0.28*tooth));
    let crest = smoothstep(0.95 - aa, 0.992, uv.y + feather);
    ink = mix(ink, hh_rgb(0xbcf0deu), crest * (0.29 + 0.29*seed.y));
    if seed.x > 0.25 {
        let brush_x = (uv.x - (0.33 + 0.36*seed.y)) / (0.15 + 0.16*seed.z);
        let taper = max(0.0, 1.0-brush_x*brush_x);
        let curve = uv.y -(0.74 + 0.08*seed.z - 0.12*brush_x*brush_x + feather);
        let width = 0.018 + 0.022*seed.y;
        let stroke = taper*(1.0-smoothstep(width*taper, width*taper + aa, abs(curve)));
        ink = mix(ink, hh_rgb(0xe0f3dbu), stroke*(0.74 + 0.20*tooth));
        if seed.z > 0.42 {
            let dash = max(0.0, 1.0-abs(brush_x+0.15)*2.1);
            let echo = dash*(1.0-smoothstep(0.013*dash, 0.013*dash+aa, abs(curve+0.14)));
            ink = mix(ink, hh_rgb(0x9bdfd6u), echo*0.68);
        }
    }

    let day = hh_daylight(hh_hour(s.time, s.kind - 76u));
    let exposure = HH_WHITE * 1.2 * exp2(mix(HH_EV_NIGHT, HH_EV_DAY, day));
    let moon = mix(vec3<f32>(0.62, 0.72, 1.0), vec3<f32>(1.0), day);
    let light = vec3<f32>(HH_DEEP + 0.34) + moon * smoothstep(0.0,1.0,sky) * mix(HH_NIGHT_SKY,1.0,day)
              + vec3<f32>(1.0,0.78,0.52)*lamp*lamp*0.95;
    return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, ink*grain*light*exposure);
}

fn hh_fire(p: vec2<f32>, t: f32, fw: f32) -> vec3<f32> {
    let q = p * vec2<f32>(2.6, 1.15) - vec2<f32>(0.0, t * 0.72);
    let curl = warp_noise(q);
    let fold = abs(2.0 * fract(q.x * 0.83 - q.y * 0.49 + curl * 0.75) - 1.0);
    let tip = curl + fold * 0.40;
    let ember = hh_lap(hh_rgb(0xae361fu), hh_rgb(0xf37532u), (tip - 0.53) * 0.8,
                       0.04, fw, hh_rgb(0xffbb60u), curl);
    return hh_lap(ember, hh_rgb(0xffce70u), (tip - 0.80) * 0.8,
                  0.034, fw, hh_rgb(0xffe6a3u), fold);
}

fn hh_vellum(p: vec2<f32>, t: f32, fw: f32, ink: vec3<f32>) -> vec3<f32> {
    let q = p + vec2<f32>(0.04 * t, -0.22 * t);
    let drift = warp_noise(q * 1.25);
    let ribbon = sin(q.y * 4.2 + sin(q.x * 2.7 + q.y) * 1.4 + 2.4 * drift);
    let strip = (0.58 - abs(ribbon)) * 0.18;
    return hh_lap(ink * 0.72, ink * 1.18, strip, 0.037, fw, ink * 1.6, drift);
}

// A small kite with unequal folded flaps. Ores use the same foil as a
// large crystal, cut into pieces and glued into the kraft face.
fn hh_inlay(p: vec2<f32>, fw: f32, ink: vec3<f32>, ore: vec3<f32>) -> vec3<f32> {
    let row = floor(p.y);
    let q = vec2<f32>(p.x + 0.5 * row, p.y);
    let seed = warp_h22(floor(q));
    let v = fract(q) - mix(vec2<f32>(0.33), vec2<f32>(0.67), seed);
    let fold = v.x + (seed.y - 0.5) * 0.68 * v.y;
    let edge = (0.15 + 0.15 * seed.x - abs(fold) - abs(v.y) * 0.85);
    let foil = ore * select(0.67, 1.20, fold > 0.0) * select(0.90, 1.02, v.y > -fold);
    return hh_lap(ink, foil, edge, 0.042, fw, ore * 1.35, seed.y);
}

fn hh_board(p: vec2<f32>, fw: f32, ink: vec3<f32>) -> vec3<f32> {
    let pulp = warp_noise(p * 3.8);
    let score = warp_noise(p * vec2<f32>(0.7, 2.0));
    let row = p.y * 2.5 + 0.022 * pulp;
    let seam = min(fract(row), 1.0 - fract(row)) * 0.4;
    let aa = min(fw, 0.04);
    let layer = warp_h11(floor(row) + 5.2);
    let raw = 1.0 - smoothstep(0.003, 0.014 + aa, seam);
    let wrap = 1.0 - smoothstep(0.02, 0.11, abs(fract(row) - 0.21));
    let c = ink * (0.88 + layer * 0.23 + wrap * score * 0.11);
    return mix(c, hh_rgb(0xe4c082u), raw * (0.31 + pulp * 0.26) * warp_fade(0.035, fw));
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

// The theatre's last sheet covers the physical sky. Its clouds are torn
// from a second sheet of vellum. The existing sky clock still lights play.
fn hh_paper_sky(s: SurfaceIn, fw: f32) -> SurfaceOut {
    let p = s.p.xy * 0.075;
    let day = hh_daylight(hh_hour(s.time, s.kind));
    let stock = mix(hh_rgb(0x282e4au), hh_rgb(0x92bab9u), day);
    let cloud = mix(hh_rgb(0x42435bu), hh_rgb(0xe4ddc9u), day);
    let cut = warp_noise(p * vec2<f32>(0.12, 0.42)) +
              0.25 * warp_noise(p * vec2<f32>(0.6, 1.4)) + 0.038 * warp_noise(p * 4.0) - 0.76;
    let aa = clamp(fw * 0.014, 0.002, 0.08);
    let shadow = 0.78 + 0.22 * smoothstep(0.0, 0.048, abs(cut + 0.018));
    let shade = mix(stock * shadow, cloud, smoothstep(-aa, aa, cut));
    let ev = mix(HH_EV_NIGHT, HH_EV_DAY, day);
    let lit = shade * hh_paper_grain(p, fw * 0.075) * mix(0.42, 0.88, day) * exp2(ev);
    return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, lit);
}

// A cutting has just two visible inks. Its shape and changing normal give
// it a fold that stays readable while the cutting crosses other materials.
fn hh_flying_paper(s: SurfaceIn) -> SurfaceOut {
    let code = u32(s.uv0.x + 0.5);
    let m = code / 4u;
    var front = hh_base(m);
    var reverse = mix(front, hh_rgb(0xf1cfa0u), 0.48);
    var transmitted = 0.0;
    if m == 35u || m == 12u {
        front = hh_rgb(0xeb502cu);
        reverse = hh_rgb(0xffaf46u);
        transmitted = 0.62;
    } else if m == 33u {
        if s.p.z < 0.13 {
            let shine = select(0.34, 0.67, code % 4u == 2u);
            // The four cut sections have distinct actual mesh normals.
            return hh_cellophane(s, vec2<f32>(0.53, shine), vec3<f32>(shine, 0.45, 0.6),
                                true, fract(s.uv0.y), floor(s.uv0.y)/63.0, s.kind - 6u);
        }
        front = hh_rgb(0x3cbac2u);
        reverse = hh_rgb(0x2c7eafu);
        transmitted = 0.34;
    }
    let ink = select(front, reverse, code % 4u == 2u);
    let fold = 0.84 + 0.16 * dot(s.n, vec3<f32>(-0.42, 0.63, 0.65));
    let day = hh_daylight(hh_hour(s.time, s.kind - 6u));
    let exposure = exp2(mix(HH_EV_NIGHT, HH_EV_DAY, day));
    let sky = fract(s.uv0.y) * mix(HH_NIGHT_SKY, 1.0, day);
    let lamp = floor(s.uv0.y) / 63.0;
    let light = vec3<f32>(0.31 + sky + transmitted) + vec3<f32>(0.68, 0.49, 0.28) * lamp;
    return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, ink * fold * light * HH_WHITE * exposure);
}

// A loaded flat brush changes direction as the wrist turns. More pigment
// accumulates in a broad swipe, then skips over the tooth in groups of bristles.
fn hh_tempera(p: vec2<f32>, fw: f32, dye: vec3<f32>, strength: f32) -> vec3<f32> {
    let slant = warp_noise(p * 0.53) - 0.5;
    let across = dot(p, vec2<f32>(-0.31, 0.95)) + slant * 0.67;
    let along = dot(p, vec2<f32>(0.95, 0.31)) + 0.19*sin(across*2.7);
    let uv = vec2<f32>(along, across);
    let loaded = warp_noise(uv*vec2<f32>(1.36, 5.8));
    let scumble = warp_noise(uv*vec2<f32>(3.6, 21.0) + vec2<f32>(0.43, loaded));
    let pressure = smoothstep(0.25, 0.74, loaded + slant*0.16);
    let wash = mix(vec3<f32>(0.78, 0.84, 0.96), vec3<f32>(1.17, 1.10, 0.96), pressure);
    var paint = dye * wash * (0.90 + loaded*0.20);
    let dry = smoothstep(0.55,0.83,scumble) * (1.0-pressure*0.63) * warp_fade(0.052, fw);
    // Broken pale bristles retain the colour of the paint below.
    let chalk = mix(dye * 1.4, hh_rgb(0xf1dfb8u), 0.25);
    paint = mix(paint, chalk, dry*0.52);
    if !SURFACE_LOW_DETAIL && fw < 0.065 {
        let tooth = warp_noise(uv * vec2<f32>(9.0,45.0) + vec2<f32>(scumble, loaded));
        paint *= 1.0 + (tooth - 0.5)*warp_fade(0.023,fw)*0.20;
    }
    return mix(dye, paint, strength);
}

fn hh_stage_sky(p: vec2<f32>, stage: u32, fw: f32) -> vec3<f32> {
    // At the foot, horizon and zenith the painter laid down separate washes.
    let foot = array(0xf1ce77u,0xda8877u,0xf7a04au,0x59699bu,
                     0x64433eu,0x1e5467u,0xe86935u,0xb47c58u);
    let middle = array(0x9bc7ccu,0x667897u,0xe87b6du,0x51477bu,
                       0x926343u,0x327e89u,0xa34543u,0x765474u);
    let zenith = array(0x4f80b9u,0x293d66u,0xb34d73u,0x262658u,
                       0x684335u,0x629fa0u,0x4f2e47u,0x403057u);
    let i = clamp(stage, 1u, 8u)-1u;
    let field = warp_noise(p*vec2<f32>(0.15,0.27)+vec2<f32>(f32(i)*3.9,1.3));
    let y = p.y + (field-0.5)*2.8 + 0.48*sin(p.x*0.32+f32(i));
    let lower = mix(hh_rgb(foot[i]), hh_rgb(middle[i]), smoothstep(-3.8,4.6,y));
    let hue = mix(lower, hh_rgb(zenith[i]), smoothstep(2.2,10.8,y));
    // Broad overlapping arcs in the backcloth are legible above the actual
    // cutout clouds and rooftops. The paler strokes feather at their ends.
    let sweep = p.y + 0.59*sin(0.57*p.x+field*3.0) + (field-0.5)*1.6;
    let drag = warp_noise(vec2<f32>(p.x*0.34 + 1.8*field,sweep*1.52));
    let curl = smoothstep(0.54,0.78,drag) * (0.45+0.55*field);
    let lit = mix(hue, mix(hue*1.23, hh_rgb(0xe9c9b0u),0.17), curl*0.85);
    return hh_tempera(p*0.68 + vec2<f32>(0.0,3.8*field), fw*0.68, lit,0.49);
}

fn hh_paint_stage(s: SurfaceIn) -> SurfaceOut {
    let sky = s.kind >= 101u && s.kind <= 106u;
    let puppet = s.kind >= 95u && s.kind <= 100u;
    var clock = 3u;
    if s.kind >= 107u { clock = s.kind-106u; }
    else if sky { clock = s.kind-100u; }
    else if puppet { clock = s.kind-94u; }
    else if s.kind < 95u { clock = s.kind-88u; }
    let day = hh_daylight(hh_hour(s.time, clock));
    let white = HH_WHITE * 1.30 * exp2(mix(HH_EV_NIGHT,HH_EV_DAY,day));
    let p = s.local.xy;
    let fw = max(0.0007, max(length(s.dx),length(s.dy)));
    var paint: vec3<f32>;
    if sky {
        paint = hh_stage_sky(p,u32(s.uv0.x + 0.5),fw);
    } else if s.kind >= 107u {
        // A brass split pin has an embossed head, polished on one side.
        let brush = warp_noise((p+vec2<f32>(p.y*0.57,0.0))*vec2<f32>(6.0,26.0));
        let glint = smoothstep(0.56,0.80,brush) * warp_fade(0.05,fw);
        let brass = s.tint * (0.8 + 0.9*s.tint.r);
        paint = brass * (1.0 + 1.05*glint);
    } else {
        // Pieces cut from different painted stock carry independent brush
        // tracks, including eyes, costumes and props moving on their pins.
        let offset = vec2<f32>(s.tint.g*6.2,s.tint.r*4.3);
        paint = hh_tempera(p+offset,fw,s.tint,select(0.67,0.58,puppet));
        let facing = clamp(dot(s.n,normalize(vec3<f32>(-0.52,0.58,0.91))),-1.0,1.0);
        paint *= (0.86 + 0.18*max(0.0,facing)) * select(0.94,1.23,puppet);
        if puppet {
            // Keep the black sockets dark and the painted eyes luminous,
            // even over a set of the same colour as the puppet.
            paint *= 0.75 + 0.77*max(s.tint.r,max(s.tint.g,s.tint.b));
        } else {
            paint = mix(paint, vec3<f32>(0.16,0.18,0.25), 0.11);
        }
    }
    let fill = mix(vec3<f32>(0.76,0.81,0.90),vec3<f32>(1.0),day);
    return SurfaceOut(vec3<f32>(0.0),s.n,1.0,0.0,paint*fill*white);
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    if s.kind >= 89u && s.kind <= 112u { return hh_paint_stage(s); }
    if s.kind >= 77u && s.kind <= 82u { return hh_water_strip(s); }
    if s.kind >= 7u && s.kind <= 12u {
        return hh_flying_paper(s);
    }
    let launch = s.kind >= 83u && s.kind <= 88u;
    if launch && s.p.z < 0.13 {
        let uv = clamp(s.local.xy*vec2<f32>(0.7,1.65)+vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        return hh_cellophane(s, uv, warp_h13(f32(s.instance) + 32.8), true, 0.63, 0.10, s.kind - 82u);
    }
    if s.kind == 75u || s.kind == 76u || launch {
        // The tooth follows the rest coordinates. Moving tissue carries
        // only the broad pulp mottling that survives at spell distance.
        let p = vec2<f32>(s.local.x + 0.61 * s.local.z, s.local.y - 0.37 * s.local.z);
        let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
        var tooth = 1.0;
        if s.kind == 76u {
            tooth += (warp_noise(p * vec2<f32>(4.5, 7.0)) - 0.5) * 0.08;
        } else {
            tooth = hh_paper_grain(p, fw);
        }
        let ink = s.tint * tooth;
        // Warp passes authored emission in nits through scale (ordinary
        // stock has scale 1). Light shines through the dyed sheet; its two
        // folds and pulp remain visible even on a bright attack tell.
        let transmitted = clamp((s.scale - 1.0) * 0.46, 0.0, 420.0);
        let facing = dot(s.n, vec3<f32>(-0.46, 0.65, 0.60));
        let fold = mix(0.65, 1.0, smoothstep(-0.45, 0.75, facing));
        return SurfaceOut(ink, s.n, 1.0, 0.0, ink * transmitted * fold);
    }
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
    if m == 72u {
        return hh_paper_sky(s, fw);
    }
    if m >= 60u {
        return hh_backdrop(s, m - 60u);
    }
    let fluid = m == 12u || (m >= 33u && m <= 36u) || m == 39u;
    let earth = m == 1u || m == 3u || m == 5u || m == 8u || m == 11u ||
                (m >= 13u && m <= 17u) || m == 27u || m == 37u || m == 38u;
    let cave_wall = face == 3u && (m <= 17u || m == 27u);
    var c = hh_base(m);
    let stage_ground = m >= 41u && m <= 56u;
    if stage_ground {
        // Each flooring has a thick stock and a different top coat. Keep
        // brushwork in world space even when a chunk is cut and remeshed.
        let boards = array(0x93623fu,0x97b84cu, 0x434e65u,0xc29561u,
                           0xb34e39u,0xe0a35fu, 0x503b71u,0xcf647bu,
                           0x8f5036u,0xdf8445u, 0x296779u,0x76b8a7u,
                           0x55394fu,0xd48751u, 0x534470u,0xd7a752u);
        c = hh_rgb(boards[m-41u]);
        if face == 0u {
            if (m & 1u) != 0u { c = hh_sheets(uv, fw, c); }
            c = hh_tempera(uv, fw, c, 0.94);
        }
    }
    var glow = 0.0;
    var glow_c = vec3<f32>(0.0);
    if earth && face == 0u {
        c = hh_sheets(uv, fw, c);
    }

    if cave_wall {
        c = hh_cave_wall(uv, fw);
    } else if m == 2u {
        c = hh_fold(uv * 2.3, fw * 2.3, hh_rgb(0x799357u));
    } else if m == 4u || m == 6u || m == 7u {
        c = hh_fold(uv * 1.7, fw, c);
    } else if m == 33u {
        if s.p.z < 0.13 {
            return hh_cellophane(s, vec2<f32>(0.0), vec3<f32>(0.0), false, sky, emit, s.kind);
        }
        // A quiet sheet of deep blue stock under the moving strips.
        c = mix(hh_rgb(0x1d5276u), hh_rgb(0x296785u), warp_noise(uv*1.6));
        if face == 1u || face == 2u {
            c = mix(c, hh_rgb(0x77babau), select(0.16, 0.36, face == 2u));
        }
        glow = 0.20;
        glow_c = c;
    } else if m == 39u {
        c = hh_vellum(uv, s.time * 0.4, fw, hh_rgb(0x57415eu));
    } else if m == 34u || m == 36u {
        c = hh_vellum(uv, s.time, fw, c);
    } else if m == 35u || m == 12u {
        let scale = select(1.0, 1.6, m == 35u);
        c = hh_fire(uv * scale, s.time * scale, fw * scale);
        glow = select(0.72, 0.95, m == 35u);
        glow_c = c;
    } else if m >= 13u && m <= 17u {
        let scale = select(2.6, 1.7, m == 17u);
        let foil = hh_ore(m);
        let stock = c;
        c = hh_inlay(uv * scale, fw * scale, stock, foil);
        if m >= 15u {
            glow = 0.28;
            glow_c = max(vec3<f32>(0.0), c - stock);
        }
    } else if m == 9u {
        let foil = hh_rgb(0x65e5c4u);
        c = hh_inlay(uv * 1.7, fw * 1.7, c, foil);
        glow = 0.46;
        glow_c = c;
    } else if m == 18u || m == 31u || m == 10u || m == 24u {
        c = hh_board(uv.yx, fw, c);
    } else if m == 19u || m == 32u {
        c = hh_fold(uv * 2.3, fw * 2.3, c);
    } else if m == 20u || m == 22u || m == 29u {
        c = hh_board(uv, fw, c);
    } else if m == 21u {
        // Staggered rectangles of dyed board. The cut reveals a buff core.
        let row = floor(uv.y * 2.0);
        let xy = fract(vec2<f32>(uv.x + row * 0.5, uv.y * 2.0));
        let margins = min(xy, 1.0 - xy) * vec2<f32>(1.0, 0.5);
        let joint = min(margins.x, margins.y);
        c = hh_lap(c * 0.50, c, joint - 0.012, 0.065, fw, hh_rgb(0xd5b18du), xy.x);
    } else if m == 23u {
        // Ladder: two rails and rungs on a dark gap.
        let x = fract(s.p.x);
        let rail = step(abs(x - 0.5), 0.36) * step(0.28, abs(x - 0.5));
        let rung = step(fract(s.p.y * 3.0), 0.22);
        c *= max(rail, rung) * 0.9 + 0.1;
    } else if m == 25u {
        // Torch: a stick with a flame on top.
        let flame = smoothstep(0.45, 0.62, cell.y);
        let tip = hh_fire(uv * 2.7, s.time, fw * 2.7);
        c = mix(hh_board(uv.yx, fw, c), tip, flame);
        glow = flame * 0.94;
        glow_c = tip;
    } else if m == 26u {
        c = hh_fold(uv * 1.7, fw * 1.7, hh_rgb(0x68b8aau));
        c = hh_inlay(uv * 1.15, fw * 1.15, c, hh_rgb(0xb9f2d5u));
        glow = 0.55;
        glow_c = c;
    } else if m == 28u {
        // The Hearth: stone round a fire that never goes out.
        let cx = abs(cell.x - 0.5);
        let fire = smoothstep(0.32, 0.18, cx) * smoothstep(0.7, 0.2, cell.y);
        let flick = 0.8 + 0.2 * sin(s.time * 9.0 + warp_noise(uv * 7.0) * 6.0);
        let ember = hh_fire(uv * 2.5, s.time, fw * 2.5);
        c = mix(hh_board(uv, fw, c), ember, fire);
        glow = fire * flick;
        glow_c = ember;
    } else if m == 30u {
        let lamp = smoothstep(0.55, 0.75, cell.y);
        let screen = hh_fold(uv * 2.1, fw * 2.1, hh_rgb(0x9fe0ebu));
        c = mix(hh_board(uv, fw, c), screen, lamp);
        glow = lamp * (0.6 + 0.4 * sin(s.time * 2.0));
        glow_c = screen;
    }

    if !fluid && !cave_wall {
        if face == 1u || face == 2u {
            // The mesher emits these faces against actual openings. A cut
            // exposes the unprinted plies through the thickness of the stock.
            let tear = warp_noise(s.p.xy * 5.8);
            let z = s.p.z + (tear - 0.5) * 0.065;
            let lamina = smoothstep(-0.15, -0.09, z) - smoothstep(0.19, 0.24, z);
            let inner = mix(hh_rgb(0xe0b57bu), hh_rgb(0xf8dfb0u), lamina);
            let dark = 1.0 - smoothstep(0.002, 0.024 + min(fw, 0.038), abs(z + 0.13));
            c = mix(c, inner, select(0.51, 0.81, earth)) * (1.0 - dark * 0.31);
        }
    }
    if !cave_wall {
        let grain = hh_paper_grain(uv, fw);
        c *= grain;
        glow_c *= grain;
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
    let local_light = select(light, vec3<f32>(shade * 0.99), stage_ground);
    let emission = (c * local_light + glow_c * glow * 1.2) * white;
    return SurfaceOut(vec3<f32>(0.0), s.n, 1.0, 0.0, emission);
}

fn game_glow(p: vec3<f32>, instance: u32, material: u32) -> vec4<f32> { return vec4<f32>(0.0); }
