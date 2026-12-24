// Physical exposure, then AgX (Troy Sobotka's view transform, polynomial
// fit), then sRGB encoding into an 8-bit image. For an HDR screen the same
// picture is also written linear with its highlights stretched (`hdr_out`).

struct Tone {
    exposure: f32,  // 1 / (1.2 * 2^EV100)
    contrast: f32,
    saturation: f32,
    sharpen: f32,   // after TAA, which softens: 0 off
    offset: vec2<u32>, // where this view goes in the output image
    bloom_strength: f32,
    screen: u32,    // 1: bloom is Godot's glow, screen-blended after tonemapping
    vignette: f32,  // darkening towards the corners, 0 off
    grain: f32,     // film grain, 0 off
    aberration: f32, // red and blue apart towards the corners, pixels at the corner
    time: f32,      // seconds, moves the grain
    sun: vec4<f32>, // UV, radius in vertical UV, exposed optical strength
    sun_tint: vec4<f32>,
    hdr: vec4<f32>, // display headroom over SDR white (1 or less: no HDR copy), knee, per-neighbour forest weight, unused
    tint: vec4<f32>, // this view's colour factor (night vision green), extra contrast factor in w
};

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var ldr: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<uniform> tone: Tone;
@group(0) @binding(3) var bloom: texture_2d<f32>;
@group(0) @binding(4) var bloom_sampler: sampler;
@group(0) @binding(5) var scene_depth: texture_depth_2d;
// Linear, 1.0 = SDR white: the same picture for an HDR screen.
@group(0) @binding(6) var hdr_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var visibility: texture_2d<u32>;
@group(0) @binding(8) var<storage, read> visible: array<vec2<u32>>;
var<workgroup> sun_visibility: f32;

// One sixteen-tap solar-disc test per tile, on the GPU. The depth image and
// UVs belong to this camera: a wall in one split never occludes another split.
fn solar_visibility() -> f32 {
    if tone.sun.w <= 0.0 { return 0.0; }
    let size = vec2<f32>(textureDimensions(scene_depth));
    let aspect = size.x / size.y;
    let radius = max(tone.sun.z, 0.5 / size.y);
    if any(tone.sun.xy < vec2<f32>(-radius)) || any(tone.sun.xy > vec2<f32>(1.0 + radius)) { return 0.0; }
    var visible = 0.0;
    for (var i = 0u; i < 16u; i++) {
        let a = f32(i) * 2.3999632;
        let r = sqrt((f32(i) + 0.5) / 16.0) * radius;
        let uv = tone.sun.xy + vec2<f32>(cos(a) / aspect, sin(a)) * r;
        if all(uv >= vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)) {
            // Reverse depth: zero is the distant sky, positive is geometry.
            visible += select(0.0, 1.0, textureLoad(scene_depth, vec2<i32>(uv * size), 0) <= 0.0000001);
        }
    }
    return visible / 16.0;
}

fn solar_flare(uv: vec2<f32>, aspect: f32) -> vec3<f32> {
    if sun_visibility <= 0.0 { return vec3<f32>(0.0); }
    let axis = vec2<f32>(aspect, 1.0);
    let d = (uv - tone.sun.xy) * axis;
    let radius = length(d);
    let tint = tone.sun_tint.rgb / max(max(tone.sun_tint.r, tone.sun_tint.g), max(tone.sun_tint.b, 0.001));
    // Soft glare plus a narrow optical streak. Ghosts move along the optical
    // axis, away from the source, rather than being fixed screen decorations.
    var flare = tint * (0.16 * exp(-radius * 12.0) + 0.32 * exp(-radius * 70.0));
    flare += tint * 0.045 * exp(-abs(d.y) * 450.0 - abs(d.x) * 8.0);
    let centre = vec2<f32>(0.5);
    let line = centre - tone.sun.xy;
    for (var i = 0u; i < 3u; i++) {
        let t = f32(i);
        let at = centre + line * (0.35 + t * 0.65);
        let q = length((uv - at) * axis) / (0.025 + t * 0.018);
        let ghost = exp(-q*q*2.5) * 0.025;
        flare += mix(vec3<f32>(1.0, 0.46, 0.16), vec3<f32>(0.2, 0.55, 0.7), t*0.5) * ghost;
    }
    return flare * sun_visibility * tone.sun.w;
}

fn agx_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

fn agx(c: vec3<f32>) -> vec3<f32> {
    let m = mat3x3<f32>(
        vec3<f32>(0.842479062253094, 0.0423282422610123, 0.0423756549057051),
        vec3<f32>(0.0784335999999992, 0.878468636469772, 0.0784336),
        vec3<f32>(0.0792237451477643, 0.0791661274605434, 0.879142973793104),
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var v = m * c;
    v = clamp(log2(max(v, vec3<f32>(1e-10))), vec3<f32>(min_ev), vec3<f32>(max_ev));
    v = (v - min_ev) / (max_ev - min_ev);
    return agx_contrast(v);
}

fn agx_eotf(v: vec3<f32>) -> vec3<f32> {
    let m = mat3x3<f32>(
        vec3<f32>(1.19687900512017, -0.0528968517574562, -0.0529716355144438),
        vec3<f32>(-0.0980208811401368, 1.15190312990417, -0.0980434501171241),
        vec3<f32>(-0.0990297440797205, -0.0989611768448433, 1.15107367264116),
    );
    return pow(max(m * v, vec3<f32>(0.0)), vec3<f32>(2.2));
}

fn srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn display(px: vec2<i32>) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(hdr));
    let p=clamp(px,vec2<i32>(0),size-1);
    // Additive overlap can exceed fp16 even when individual effects are
    // finite. Contain it before AgX mixes channels and sharpening samples
    // neighbours. This cannot recover radiance already lost to overflow.
    var raw = textureLoad(hdr, p, 0).rgb;
    // From the view's centre: -1..1 on each axis.
    let centred = (vec2<f32>(p) + 0.5) / vec2<f32>(size) * 2.0 - 1.0;
    if tone.aberration > 0.0 {
        // Red outwards, blue inwards, growing towards the corners.
        let shift = vec2<i32>(round(centred * centred * sign(centred) * tone.aberration));
        raw.r = textureLoad(hdr, clamp(p + shift, vec2<i32>(0), size - 1), 0).r;
        raw.b = textureLoad(hdr, clamp(p - shift, vec2<i32>(0), size - 1), 0).b;
    }
    let finite = select(vec3<f32>(0.0), clamp(raw, vec3<f32>(0.0), vec3<f32>(65504.0)), raw == raw);
    var c = finite * tone.exposure;
    c += solar_flare((vec2<f32>(p) + 0.5) / vec2<f32>(size), f32(size.x) / f32(size.y));
    var glow = vec3<f32>(0.0);
    if tone.bloom_strength>0.0 {
        // Bloom already uses this frame's exposure. Never expose it twice.
        // Separate per-view images and clamp sampling prohibit split bleed.
        let uv=(vec2<f32>(p)+0.5)/vec2<f32>(size);
        glow=textureSampleLevel(bloom,bloom_sampler,uv,0.0).rgb*tone.bloom_strength;
        if tone.screen==0u { c+=glow; glow=vec3<f32>(0.0); }
    }
    var v = agx(c);
    // Look: a touch of contrast and saturation around mid grey.
    let luma = dot(v, vec3<f32>(0.2126, 0.7152, 0.0722));
    v = mix(vec3<f32>(luma), v, tone.saturation);
    v = clamp((v - 0.5) * tone.contrast * tone.tint.w + 0.5, vec3<f32>(0.0), vec3<f32>(1.0));
    var out = clamp(agx_eotf(v) * tone.tint.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if tone.screen!=0u {
        // Godot: tonemap the glow on its own, screen it over the image in sRGB.
        let g = srgb(clamp(agx_eotf(agx(glow)), vec3<f32>(0.0), vec3<f32>(1.0)));
        let o = srgb(out);
        out = srgb_to_linear(o + g - o * g);
    }
    return finish(out, p, centred);
}

// Vignette and film grain, on the display-referred image.
fn finish(c: vec3<f32>, p: vec2<i32>, centred: vec2<f32>) -> vec3<f32> {
    var out = c;
    if tone.vignette > 0.0 {
        let d = dot(centred, centred) * 0.5; // 0 centre, 1 corner
        out *= 1.0 - tone.vignette * smoothstep(0.15, 1.0, d);
    }
    if tone.grain > 0.0 {
        let frame = floor(tone.time * 24.0);
        let h = fract(sin(dot(vec2<f32>(p) + frame * vec2<f32>(17.0, 59.0), vec2<f32>(12.9898, 78.233))) * 43758.5453);
        // Even in sRGB terms, so the darks get as much as the lights.
        let s = srgb(out) + (h - 0.5) * tone.grain * 0.08;
        out = srgb_to_linear(clamp(s, vec3<f32>(0.0), vec3<f32>(1.0)));
    }
    return out;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// Quantize in display space with one code-value of stable, zero-mean
// dither. This smooths near-black steps without lifting the black level.
fn encode_ldr(linear: vec3<f32>, pixel: vec2<i32>) -> vec3<f32> {
    let noise = fract(52.9829189 * fract(dot(vec2<f32>(pixel), vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    return clamp(srgb(linear) + noise / 255.0, vec3<f32>(0.0), vec3<f32>(1.0));
}

// HDR: the SDR picture up to the knee, then the AgX shoulder stretched to
// the display's headroom. Brightest channel decides; hue stays AgX's:
// f(m) = m + (headroom - 1) * ((m - knee) / (1 - knee))^2 above the knee.
fn expand_hdr(linear: vec3<f32>) -> vec3<f32> {
    let headroom = tone.hdr.x;
    let knee = clamp(tone.hdr.y, 0.0, 0.95);
    let m = max(linear.r, max(linear.g, linear.b));
    if m <= knee { return linear; }
    let t = (min(m, 1.0) - knee) / (1.0 - knee);
    return linear * ((m + (headroom - 1.0) * t * t) / m);
}

fn store(pixel: vec2<i32>, linear: vec3<f32>) {
    textureStore(ldr, pixel, vec4<f32>(encode_ldr(linear, pixel), 1.0));
    if tone.hdr.x > 1.0 { textureStore(hdr_out, pixel, vec4<f32>(expand_hdr(linear), 1.0)); }
}

// The fourth lane fits in the existing vec3 padding. Cache the forest
// flag with the display colour so each tile entry looks up its owner once.
var<workgroup> tile: array<vec4<f32>, 144>;

fn tile_pixel(l: vec2<i32>) -> vec4<f32> { return tile[u32(l.y * 12 + l.x)]; }
fn tile_at(l: vec2<i32>) -> vec3<f32> { return tile_pixel(l).rgb; }

fn forest_at(p: vec2<i32>) -> bool {
    let q = clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(visibility)) - 1);
    let id = textureLoad(visibility, q, 0).r;
    // Cleared sky, voxel splat, then a cluster slot with a 7-bit triangle
    // index. The top bit of the instance is VIRTUAL_MEMBER for live plants.
    if id == 0xffffffffu { return false; }
    if (id & 0x80000000u) != 0u { return true; }
    return (visible[id >> 7u].x & 0x80000000u) != 0u;
}

// Light through moving leaves can switch between sky and leaf inside
// one pixel. Average in square-root space. Exchange colour only across
// pairs touching vegetation, including the sky side of each gap.
fn resolve_forest(p: vec2<i32>, l: vec2<i32>, c: vec3<f32>, tiled: bool) -> vec3<f32> {
    var hit: bool;
    if tiled { hit = tile_pixel(l).w > 0.0; } else { hit = forest_at(p); }
    let center = sqrt(c);
    var narrow = center;
    var broad = center;
    var moments = vec2<f32>(0.0);
    var slope = vec2<f32>(0.0);
    var across = vec4<f32>(0.0);
    var active_pair = false;
    for (var i = 0u; i < 25u; i++) {
        let d = vec2<i32>(i32(i % 5u) - 2, i32(i / 5u) - 2);
        var value: vec4<f32>;
        if tiled { value = tile_pixel(l + d); }
        else { value = vec4<f32>(display(p + d), select(0.0, 1.0, forest_at(p + d))); }
        let a = abs(d);
        let delta = sqrt(value.rgb) - center;
        // Separable [1 2 2 2 1] / 8. Record the local gradient, plus
        // squared differences along four possible twig directions.
        let w = f32((2 - a.x / 2) * (2 - a.y / 2)) / 64.0;
        let y = dot(delta, vec3<f32>(0.25, 0.625, 0.125));
        moments += w * vec2<f32>(y, y*y);
        slope += w * y * vec2<f32>(d);
        let axis = vec4<bool>(d.x == 0, d.y == 0, d.x == d.y, d.x == -d.y);
        across += select(vec4<f32>(0.0), vec4<f32>(y*y), axis);
        if hit || value.w > 0.0 {
            // Separable [1 2 1] / 4 across silhouettes and thin lines.
            let tight = f32((2 - a.x) * (2 - a.y)) * (0.5 * tone.hdr.z);
            narrow += tight * delta;
            broad += w * delta;
            active_pair = true;
        }
    }
    // Fraction of local variance explained by a slope. Each coordinate
    // has a weighted second moment of 1.5 under the broad kernel.
    let variance = max(0.00001, moments.y - moments.x * moments.x);
    let edge = dot(slope, slope) / (1.5 * variance);
    // A one-pixel twig has almost no gradient at its centre. Protect it
    // only when the centre differs from its surroundings and the four
    // pixels along one line closely match it. A lone glint fails this.
    let nearest = 0.25 * min(min(across.x, across.y), min(across.z, across.w));
    let power = max(0.00001, moments.y);
    let line = smoothstep(0.48, 0.73, moments.x * moments.x / power)
             * (1.0 - smoothstep(0.04, 0.25, nearest / power));
    let detail = max(smoothstep(0.10, 0.45, edge), line);
    let result = mix(broad, narrow, detail);
    return select(c, result * result, active_pair);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_index) li: u32, @builtin(workgroup_id) wg: vec3<u32>) {
    if li == 0u { sun_visibility = solar_visibility(); }
    workgroupBarrier();
    let size = textureDimensions(hdr);
    let inside = gid.x < size.x && gid.y < size.y;
    let p = vec2<i32>(gid.xy);
    if tone.sharpen <= 0.0 && tone.hdr.z == 0.0 {
        if inside { store(p + vec2<i32>(tone.offset), display(p)); }
        return;
    }
    // An 8x8 group shares a one-pixel rim for sharpening or two for
    // vegetation. Both paths use the same stride into workgroup memory.
    let rim = select(1, 2, tone.hdr.z > 0.0);
    let side = u32(8 + 2 * rim);
    let origin = vec2<i32>(wg.xy) * 8 - rim;
    for (var k = li; k < side*side; k += 64u) {
        let q = origin + vec2<i32>(i32(k % side), i32(k / side));
        var forest = 0.0;
        if tone.hdr.z > 0.0 { forest = select(0.0, 1.0, forest_at(q)); }
        tile[(k / side) * 12u + k % side] = vec4<f32>(display(q), forest);
    }
    workgroupBarrier();
    if !inside { return; }
    let l = vec2<i32>(gid.xy) - origin;
    var out = tile_at(l);
    if tone.hdr.z > 0.0 {
        store(p + vec2<i32>(tone.offset), resolve_forest(p, l, out, true));
        return;
    }
    // Contrast-adaptive sharpening (after AMD's CAS): sharpen less
    // where the neighbourhood already has contrast; never overshoot it.
    let n = tile_at(l + vec2<i32>(0, -1));
    let s = tile_at(l + vec2<i32>(0, 1));
    let w = tile_at(l + vec2<i32>(-1, 0));
    let e = tile_at(l + vec2<i32>(1, 0));
    let lo = min(out, min(min(n, s), min(w, e)));
    let hi = max(out, max(max(n, s), max(w, e)));
    let room = min(lo, 1.0 - hi) / max(hi, vec3<f32>(1e-4));
    let amp = sqrt(clamp(room, vec3<f32>(0.0), vec3<f32>(1.0))) * tone.sharpen;
    out = clamp(out + (out * 4.0 - (n + s + w + e)) * amp * 0.25, lo, hi);
    store(p + vec2<i32>(tone.offset), out);
}

// The same pass evaluating every neighbour itself (KERN_TILED_POST=0),
// for comparison.
@compute @workgroup_size(8, 8)
fn main_direct(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    if li == 0u { sun_visibility = solar_visibility(); }
    workgroupBarrier();
    let size = textureDimensions(hdr);
    if gid.x >= size.x || gid.y >= size.y {
        return;
    }
    let p = vec2<i32>(gid.xy);
    var out = display(p);
    if tone.hdr.z > 0.0 { out = resolve_forest(p, vec2<i32>(0), out, false); }
    if tone.sharpen > 0.0 {
        // Contrast-adaptive sharpening (after AMD's CAS): sharpen less
        // where the neighbourhood already has contrast; never overshoot it.
        let n = display(p + vec2<i32>(0, -1));
        let s = display(p + vec2<i32>(0, 1));
        let w = display(p + vec2<i32>(-1, 0));
        let e = display(p + vec2<i32>(1, 0));
        let lo = min(out, min(min(n, s), min(w, e)));
        let hi = max(out, max(max(n, s), max(w, e)));
        let room = min(lo, 1.0 - hi) / max(hi, vec3<f32>(1e-4));
        let amp = sqrt(clamp(room, vec3<f32>(0.0), vec3<f32>(1.0))) * tone.sharpen;
        out = clamp(out + (out * 4.0 - (n + s + w + e)) * amp * 0.25, lo, hi);
    }
    store(p + vec2<i32>(tone.offset), out);
}
