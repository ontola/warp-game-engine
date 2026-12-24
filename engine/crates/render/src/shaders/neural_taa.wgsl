// Neural TAA experiment (engine/docs/log/2026-12-24-neural-taa.md): the
// portable temporal upscaler's gather, reprojection and clip box, with a tiny
// trained network (engine/tools/neural-taa/model.py, 4.2k weights) choosing
// per pixel how much clipped history, unclipped history and fresh samples to
// blend, then a 3x3 filter over the result. Four passes, textures and
// uniforms only (WebGPU minimum limits):
//   features_conv1: features of an 8x8 tile plus a 1-pixel halo in workgroup
//                   memory, first 3x3 convolution (25 -> 12) into 3 textures;
//   conv2:          dilated 3x3 convolution (12 -> 12) into 3 textures;
//   blend:          this pixel's features again, 1x1 layer (12 -> 13), the
//                   blend, kernel weights and the feedback channel;
//   kernel:         the 3x3 filter, new history.

struct Upscale {
    render: vec4<f32>,  // render w, h, 1/w, 1/h
    output: vec4<f32>,  // output w, h, 1/w, 1/h
    jitter: vec4<f32>,  // sample offset in render pixels (x, y down), output/render scale x, y
    params: vec4<f32>,  // exposure, maximum history weight, 1: reset, clip gamma
};

@group(0) @binding(0) var color: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var motion_vec: texture_2d<f32>;
@group(0) @binding(3) var motion_bias: texture_2d<f32>;
// History: linear rgb + sample count, and the feedback channel.
@group(0) @binding(4) var hist: texture_2d<f32>;
@group(0) @binding(5) var hist_fb: texture_2d<f32>;
@group(0) @binding(6) var<uniform> up: Upscale;
@group(0) @binding(7) var lin: sampler;

// Per pass: weights, then sampled inputs and storage outputs in group 1.
@group(1) @binding(0) var<uniform> wts: array<vec4<f32>, 1024>;
@group(1) @binding(1) var in0: texture_2d<f32>;
@group(1) @binding(2) var in1: texture_2d<f32>;
@group(1) @binding(3) var in2: texture_2d<f32>;
@group(1) @binding(4) var out0: texture_storage_2d<rgba16float, write>;
@group(1) @binding(5) var out1: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6) var out2: texture_storage_2d<rgba16float, write>;
@group(1) @binding(7) var out3: texture_storage_2d<rgba16float, write>;
@group(1) @binding(8) var out_fb: texture_storage_2d<rgba16float, write>;
@group(1) @binding(9) var in3: texture_2d<f32>;

fn w(i: u32) -> f32 { return wts[i >> 2u][i & 3u]; }

fn luma(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn compress(c: vec3<f32>) -> vec3<f32> {
    let x = max(c, vec3<f32>(0.0)) * up.params.x;
    return x / (1.0 + luma(x));
}
fn expand(x: vec3<f32>) -> vec3<f32> { return x / max(1.0 - luma(x), 1e-4) / up.params.x; }
fn ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b);
}
fn rgb(y: vec3<f32>) -> vec3<f32> { return vec3<f32>(y.x + y.y - y.z, y.x + y.z, y.x - y.y - y.z); }

fn history(uv: vec2<f32>) -> vec3<f32> {
    let pos = uv * up.output.xy;
    let c = floor(pos - 0.5) + 0.5;
    let f = pos - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let t0 = (c - 1.0) * up.output.zw;
    let t3 = (c + 2.0) * up.output.zw;
    let t12 = (c + w2 / w12) * up.output.zw;
    var s = textureSampleLevel(hist, lin, vec2<f32>(t12.x, t0.y), 0.0).rgb * (w12.x * w0.y);
    s += textureSampleLevel(hist, lin, vec2<f32>(t0.x, t12.y), 0.0).rgb * (w0.x * w12.y);
    s += textureSampleLevel(hist, lin, t12, 0.0).rgb * (w12.x * w12.y);
    s += textureSampleLevel(hist, lin, vec2<f32>(t3.x, t12.y), 0.0).rgb * (w3.x * w12.y);
    s += textureSampleLevel(hist, lin, vec2<f32>(t12.x, t3.y), 0.0).rgb * (w12.x * w3.y);
    let wsum = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(s / wsum, vec3<f32>(0.0));
}

fn clip_box(h: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>) -> vec3<f32> {
    let centre = 0.5 * (hi + lo);
    let extent = 0.5 * (hi - lo) + 1e-5;
    let v = h - centre;
    let a = abs(v / extent);
    let m = max(a.x, max(a.y, a.z));
    return select(h, centre + v / m, m > 1.0);
}

struct Features {
    current: vec3<f32>,
    fine: vec3<f32>,
    fine_w: f32,
    mean: vec3<f32>,
    sigma: vec3<f32>,
    hn: f32,
    hraw: vec3<f32>,
    clipped: vec3<f32>,
    pulled: f32,
    vlen: f32,
    valid: f32,
    fb_prev: f32,
};

// What temporal_upscale.wgsl computes before blending, for output pixel o.
fn features(o: vec2<i32>) -> Features {
    var F: Features;
    let rsize = vec2<i32>(up.render.xy);
    let po = vec2<f32>(o) + 0.5;
    let pr = po * up.render.xy * up.output.zw;
    let centre = vec2<i32>(floor(pr - up.jitter.xy));
    var sum = vec3<f32>(0.0);
    var wsum = 0.0;
    var fine = vec3<f32>(0.0);
    var fine_w = 0.0;
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    var best = clamp(centre, vec2<i32>(0), rsize - 1);
    var best_d = -1.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(centre + vec2<i32>(x, y), vec2<i32>(0), rsize - 1);
            let c = compress(textureLoad(color, q, 0).rgb);
            let d = vec2<f32>(q) + 0.5 + up.jitter.xy - pr;
            let wt = exp(-2.29 * dot(d, d));
            sum += c * wt;
            wsum += wt;
            let e = d * up.jitter.zw;
            let wf = exp(-2.29 * dot(e, e));
            fine += c * wf;
            fine_w += wf;
            let s = ycocg(c);
            m1 += s;
            m2 += s * s;
            let z = textureLoad(depth_tex, q, 0).r;
            if z > best_d { best_d = z; best = q; }
        }
    }
    F.current = sum / max(wsum, 1e-6);
    F.fine = fine;
    F.fine_w = fine_w;
    F.mean = m1 / 9.0;
    F.sigma = sqrt(max(m2 / 9.0 - F.mean * F.mean, vec3<f32>(0.0)));
    let vector = textureLoad(motion_vec, best, 0).xy * up.jitter.zw;
    let prev_uv = (po + vector) * up.output.zw;
    let inside = all(prev_uv >= vec2<f32>(0.0)) && all(prev_uv <= vec2<f32>(1.0));
    let trusted = textureLoad(motion_bias, best, 0).r < 0.5;
    let valid = inside && trusted && up.params.z < 0.5;
    F.valid = select(0.0, 1.0, valid);
    F.vlen = length(vector);
    F.hn = 0.0; F.hraw = vec3<f32>(0.0); F.clipped = vec3<f32>(0.0); F.pulled = 0.0; F.fb_prev = 0.0;
    if valid {
        F.hn = min(textureSampleLevel(hist, lin, prev_uv, 0.0).a, up.params.y);
        let gamma = mix(up.params.w, 1.0, smoothstep(0.05, 0.5, F.vlen));
        F.hraw = ycocg(compress(history(prev_uv)));
        F.clipped = clip_box(F.hraw, F.mean - gamma * F.sigma, F.mean + gamma * F.sigma);
        F.pulled = length(F.clipped - F.hraw) / (length(F.sigma) + 1e-3);
        F.fb_prev = textureSampleLevel(hist_fb, lin, prev_uv, 0.0).r;
    }
    return F;
}

const NIN: u32 = 25u;
const HID: u32 = 12u;

// model.inputs(): the network's 25 inputs.
fn net_inputs(F: Features) -> array<f32, 25> {
    var x: array<f32, 25>;
    let v = F.valid;
    let fn_ = F.fine / max(F.fine_w, 1e-3);
    let hr = (F.hraw - F.mean) * 4.0 * v;
    let cl = (F.clipped - F.mean) * 4.0 * v;
    for (var c = 0u; c < 3u; c++) {
        x[c] = F.current[c] * 4.0;
        x[3u + c] = fn_[c] * 4.0;
        x[6u + c] = F.mean[c] * 4.0;
        x[9u + c] = F.sigma[c] * 16.0;
        x[12u + c] = hr[c];
        x[15u + c] = cl[c];
    }
    x[18] = F.hn / up.params.y * v;
    x[19] = F.fine_w;
    x[20] = log(1.0 + F.pulled) * v;
    x[21] = log(1.0 + F.vlen);
    x[22] = v;
    x[23] = F.fb_prev * v;
    x[24] = 1.0 - v;
    return x;
}

// ---- pass 1: features + first convolution --------------------------------
var<workgroup> tile: array<f32, 2500>; // 10 x 10 pixels x 25 inputs

@compute @workgroup_size(8, 8)
fn features_conv1(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let out_size = vec2<i32>(up.output.xy);
    let base = vec2<i32>(wg.xy) * 8 - 1;
    for (var k = li; k < 100u; k += 64u) {
        let p = base + vec2<i32>(i32(k % 10u), i32(k / 10u));
        // Zero outside the image, as the trained convolution's 'SAME' padding.
        if p.x < 0 || p.y < 0 || p.x >= out_size.x || p.y >= out_size.y {
            for (var c = 0u; c < NIN; c++) { tile[k * NIN + c] = 0.0; }
        } else {
            let x = net_inputs(features(p));
            for (var c = 0u; c < NIN; c++) { tile[k * NIN + c] = x[c]; }
        }
    }
    workgroupBarrier();
    let lx = li % 8u;
    let ly = li / 8u;
    let o = vec2<i32>(wg.xy) * 8 + vec2<i32>(i32(lx), i32(ly));
    if o.x >= out_size.x || o.y >= out_size.y { return; }
    // w1 is HWIO (3, 3, 25, 12) at 0, b1 (12) after it: 12 outputs are
    // three vec4 per (tap, input), so each step is three vector FMAs.
    let b = 3u * 3u * NIN * HID / 4u;
    var a0 = wts[b];
    var a1 = wts[b + 1u];
    var a2 = wts[b + 2u];
    for (var ky = 0u; ky < 3u; ky++) {
        for (var kx = 0u; kx < 3u; kx++) {
            let t = ((ly + ky) * 10u + lx + kx) * NIN;
            let wb = (ky * 3u + kx) * NIN * 3u;
            for (var ci = 0u; ci < NIN; ci++) {
                let xv = tile[t + ci];
                let q = wb + ci * 3u;
                a0 += xv * wts[q];
                a1 += xv * wts[q + 1u];
                a2 += xv * wts[q + 2u];
            }
        }
    }
    textureStore(out0, o, max(a0, vec4<f32>(0.0)));
    textureStore(out1, o, max(a1, vec4<f32>(0.0)));
    textureStore(out2, o, max(a2, vec4<f32>(0.0)));
}

fn hidden_at(p: vec2<i32>) -> array<f32, 12> {
    var h: array<f32, 12>;
    let s = vec2<i32>(up.output.xy);
    if p.x < 0 || p.y < 0 || p.x >= s.x || p.y >= s.y { return h; }
    let a = textureLoad(in0, p, 0);
    let b = textureLoad(in1, p, 0);
    let c = textureLoad(in2, p, 0);
    h[0] = a.x; h[1] = a.y; h[2] = a.z; h[3] = a.w;
    h[4] = b.x; h[5] = b.y; h[6] = b.z; h[7] = b.w;
    h[8] = c.x; h[9] = c.y; h[10] = c.z; h[11] = c.w;
    return h;
}

// ---- pass 2: dilated convolution ------------------------------------------
fn hidden4(t: texture_2d<f32>, p: vec2<i32>) -> vec4<f32> {
    let s = vec2<i32>(up.output.xy);
    if p.x < 0 || p.y < 0 || p.x >= s.x || p.y >= s.y { return vec4<f32>(0.0); }
    return textureLoad(t, p, 0);
}

@compute @workgroup_size(8, 8)
fn conv2(@builtin(global_invocation_id) gid: vec3<u32>) {
    let o = vec2<i32>(gid.xy);
    if o.x >= i32(up.output.x) || o.y >= i32(up.output.y) { return; }
    // w2 HWIO (3, 3, 12, 12) at 0, b2 after it; outputs as three vec4.
    let b = 9u * HID * HID / 4u;
    var a0 = wts[b];
    var a1 = wts[b + 1u];
    var a2 = wts[b + 2u];
    for (var ky = 0; ky < 3; ky++) {
        for (var kx = 0; kx < 3; kx++) {
            let p = o + 2 * vec2<i32>(kx - 1, ky - 1);
            let x = array<vec4<f32>, 3>(hidden4(in0, p), hidden4(in1, p), hidden4(in2, p));
            let wb = u32(ky * 3 + kx) * HID * 3u;
            for (var ci = 0u; ci < HID; ci++) {
                let xv = x[ci / 4u][ci % 4u];
                let q = wb + ci * 3u;
                a0 += xv * wts[q];
                a1 += xv * wts[q + 1u];
                a2 += xv * wts[q + 2u];
            }
        }
    }
    textureStore(out0, o, max(a0, vec4<f32>(0.0)));
    textureStore(out1, o, max(a1, vec4<f32>(0.0)));
    textureStore(out2, o, max(a2, vec4<f32>(0.0)));
}

fn sigmoid(x: f32) -> f32 { return 1.0 / (1.0 + exp(-x)); }
fn softplus(x: f32) -> f32 { return max(x, 0.0) + log(1.0 + exp(-abs(x))); }

// ---- pass 3: last layer and blend ------------------------------------------
@compute @workgroup_size(8, 8)
fn blend(@builtin(global_invocation_id) gid: vec3<u32>) {
    let o = vec2<i32>(gid.xy);
    if o.x >= i32(up.output.x) || o.y >= i32(up.output.y) { return; }
    let F = features(o);
    let h = hidden_at(o);
    // w3 (12, 13) at 0, b3 (13) after it.
    var y: array<f32, 13>;
    for (var co = 0u; co < 13u; co++) {
        var acc = w(HID * 13u + co);
        for (var ci = 0u; ci < HID; ci++) { acc += h[ci] * w(ci * 13u + co); }
        y[co] = acc;
    }
    let maxw = up.params.y;
    let wc = maxw * sigmoid(y[0] + 2.0) * F.valid;
    let wu = maxw * sigmoid(y[1] - 4.0) * F.valid;
    let wcur = 0.05 + softplus(y[2] - 3.0);
    let num = rgb(F.clipped) * wc + rgb(F.hraw) * wu + F.fine + F.current * wcur;
    let res = num / (wc + wu + F.fine_w + wcur);
    let fb = tanh(y[3]);
    let n = min(wc + wu + F.fine_w, maxw);
    // Kernel weights: softmax of y[4..13], centre-biased.
    var m = -1e30;
    for (var i = 0u; i < 9u; i++) { m = max(m, y[4u + i] + select(0.0, 4.0, i == 4u)); }
    var k: array<f32, 9>;
    var ks = 0.0;
    for (var i = 0u; i < 9u; i++) { k[i] = exp(y[4u + i] + select(0.0, 4.0, i == 4u) - m); ks += k[i]; }
    for (var i = 0u; i < 9u; i++) { k[i] /= ks; }
    textureStore(out0, o, vec4<f32>(res, fb));
    textureStore(out1, o, vec4<f32>(k[0], k[1], k[2], k[3]));
    textureStore(out2, o, vec4<f32>(k[4], k[5], k[6], k[7]));
    textureStore(out3, o, vec4<f32>(k[8], n, 0.0, 0.0));
}

// ---- pass 4: 3x3 filter, new history ---------------------------------------
@compute @workgroup_size(8, 8)
fn kernel(@builtin(global_invocation_id) gid: vec3<u32>) {
    let o = vec2<i32>(gid.xy);
    let s = vec2<i32>(up.output.xy);
    if o.x >= s.x || o.y >= s.y { return; }
    let k0 = textureLoad(in1, o, 0);
    let k1 = textureLoad(in2, o, 0);
    let k2 = textureLoad(in3, o, 0);
    let k = array<f32, 9>(k0.x, k0.y, k0.z, k0.w, k1.x, k1.y, k1.z, k1.w, k2.x);
    var r = vec3<f32>(0.0);
    for (var dy = 0; dy < 3; dy++) {
        for (var dx = 0; dx < 3; dx++) {
            let q = clamp(o + vec2<i32>(dx - 1, dy - 1), vec2<i32>(0), s - 1);
            r += textureLoad(in0, q, 0).rgb * k[dy * 3 + dx];
        }
    }
    textureStore(out0, o, vec4<f32>(expand(r), k2.y));
    textureStore(out_fb, o, vec4<f32>(textureLoad(in0, o, 0).a, 0.0, 0.0, 0.0));
}
