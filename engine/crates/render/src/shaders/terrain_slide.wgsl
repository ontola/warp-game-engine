// Terrain patches slide from the ground that was on screen into their own
// shape (terrain_slide.rs). At a swap `capture` reads the old ground from the
// vertices, before the builds overwrite it, and `keep` stores what was built.
// `slide` then writes the blend, every frame.
//
// All patches slide on one clock. A point on the edge between two patches is
// the same point of the old ground and of the new one for both, so it is the
// same in between: no crack opens, whatever the levels on either side.

struct Params {
    first_vertex: u32,
    first_cluster: u32,
    count: u32,
    pad: u32,
    // How far the slide was when last drawn, and is now.
    before: f32,
    now: f32,
    pad1: vec2<f32>,
};
struct Slide {
    slot: u32,
    // Its place in `old` and `own`.
    keep: u32,
    // As Job.mask.
    mask: u32,
    // 0 starts now, from `sources`; 1 goes on from where it is; 2 is done.
    state: u32,
    // sources[first + x + (y << grid)] holds the old ground of square (x, y)
    // of the (1 << grid) x (1 << grid) the patch is divided in; with grid 8
    // sources[first + t] that of point t.
    first: u32,
    grid: u32,
    pad: vec2<u32>,
};
// Grid point g of the new patch is point g * scale + offset of the old one.
struct Source { slot: u32, scale: f32, offset: vec2<f32> };
struct Point {
    p: vec3<f32>,
    n: u32,
    // rock, scree, wet, up, root of the water, moor, snow
    a: array<u32, 4>,
};
struct Ground { p: vec3<f32>, n: vec3<f32>, a: vec4<f32>, b: vec4<f32> };
struct WaterRest { spacing: f32, mask: u32, y: array<f32, 81> };

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> slides: array<Slide>;
@group(0) @binding(2) var<storage, read> sources: array<Source>;
@group(0) @binding(3) var<storage, read_write> vertices: array<f32>;
@group(0) @binding(4) var<storage, read_write> clusters: array<u32>;
@group(0) @binding(5) var<storage, read_write> rest: array<WaterRest>;
@group(0) @binding(6) var<storage, read_write> old: array<Point>;
@group(0) @binding(7) var<storage, read_write> own: array<Point>;

fn oct(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    let fold = (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    return select(p, fold, n.z < 0.0);
}
fn unoct(e: vec2<f32>) -> vec3<f32> {
    let z = 1.0 - abs(e.x) - abs(e.y);
    let t = max(-z, 0.0);
    return normalize(vec3<f32>(e + select(vec2<f32>(t), vec2<f32>(-t), e >= vec2<f32>(0.0)), z));
}
fn pack(g: Ground) -> Point {
    return Point(g.p, pack2x16snorm(oct(g.n)),
        array<u32, 4>(pack2x16unorm(g.a.xy), pack2x16unorm(g.a.zw), pack2x16unorm(g.b.xy), pack2x16unorm(g.b.zw)));
}
fn unpack(q: Point) -> Ground {
    return Ground(q.p, unoct(unpack2x16snorm(q.n)), vec4<f32>(unpack2x16unorm(q.a[0]), unpack2x16unorm(q.a[1])),
        vec4<f32>(unpack2x16unorm(q.a[2]), unpack2x16unorm(q.a[3])));
}
fn blend(a: Ground, b: Ground, k: f32) -> Ground {
    return Ground(mix(a.p, b.p, k), normalize(mix(a.n, b.n, k)), mix(a.a, b.a, k), mix(a.b, b.b, k));
}

// The two channels as procedural_terrain.wgsl packs them.
fn channels(slot: u32, t: u32) -> vec2<u32> {
    let v = (params.first_vertex + slot * 81u + t) * 8u;
    let u = vec2<f32>(vertices[v + 6u], vertices[v + 7u]);
    return select(vec2<u32>(max(u, vec2<f32>(0.0))), bitcast<vec2<u32>>(u), u.x < 0.0);
}
fn drawn(slot: u32, t: u32) -> Ground {
    let v = (params.first_vertex + slot * 81u + t) * 8u;
    var p = vec3<f32>(vertices[v], vertices[v + 1u], vertices[v + 2u]);
    // Without its waves: `displace` puts them back.
    if rest[slot].spacing > 0.0 { p.y = rest[slot].y[t]; }
    let c = channels(slot, t);
    let wet = select(f32((c.x >> 16u) & 255u) / 255.0, f32((c.x >> 18u) & 63u) / 63.0, vertices[v + 6u] < 0.0);
    return Ground(p, vec3<f32>(vertices[v + 3u], vertices[v + 4u], vertices[v + 5u]),
        vec4<f32>(f32(c.x & 255u) / 255.0, f32((c.x >> 8u) & 255u) / 255.0, wet, f32(c.y & 255u) / 255.0),
        vec4<f32>(f32((c.y >> 8u) & 63u) / 63.0, f32((c.y >> 14u) & 31u) / 31.0, f32((c.y >> 19u) & 31u) / 31.0, 0.0));
}

// The old patch's triangle under point `at` of its grid.
fn surface(slot: u32, at: vec2<f32>) -> Ground {
    let c = min(floor(at), vec2<f32>(7.0));
    let f = at - c;
    let i = u32(c.x) + 9u * u32(c.y);
    // Cells split along alternating diagonals (procedural_terrain.rs reserve).
    if ((u32(c.x) + u32(c.y)) & 1u) == 0u {
        if f.x + f.y <= 1.0 { return tri(slot, i, i + 1u, i + 9u, f); }
        return tri(slot, i + 10u, i + 9u, i + 1u, 1.0 - f);
    }
    if f.x >= f.y { return tri(slot, i + 1u, i, i + 10u, vec2<f32>(1.0 - f.x, f.y)); }
    return tri(slot, i + 9u, i + 10u, i, vec2<f32>(f.x, 1.0 - f.y));
}
fn tri(slot: u32, a: u32, b: u32, c: u32, w: vec2<f32>) -> Ground {
    var g = drawn(slot, a);
    if w.x == 0.0 && w.y == 0.0 { return g; }
    let q = drawn(slot, b);
    let r = drawn(slot, c);
    let k = 1.0 - w.x - w.y;
    g.p = g.p * k + q.p * w.x + r.p * w.y;
    g.n = normalize(g.n * k + q.n * w.x + r.n * w.y);
    g.a = g.a * k + q.a * w.x + r.a * w.y;
    g.b = g.b * k + q.b * w.x + r.b * w.y;
    return g;
}

@compute @workgroup_size(81)
fn capture(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    if wid.x >= params.count { return; }
    let s = slides[wid.x];
    let at = s.keep * 81u + t;
    if s.state == 1u {
        old[at] = pack(blend(unpack(old[at]), unpack(own[at]), params.before));
    } else if s.state == 0u {
        let g = vec2<u32>(t % 9u, t / 9u);
        let square = min((g << vec2<u32>(s.grid)) / 8u, vec2<u32>((1u << s.grid) - 1u));
        let src = sources[s.first + select(square.x + (square.y << s.grid), t, s.grid == 8u)];
        old[at] = pack(surface(src.slot, clamp(vec2<f32>(g) * src.scale + src.offset, vec2<f32>(0.0), vec2<f32>(8.0))));
    }
}

@compute @workgroup_size(81)
fn keep(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    if wid.x >= params.count { return; }
    let s = slides[wid.x];
    if s.state == 0u { own[s.keep * 81u + t] = pack(drawn(s.slot, t)); }
}

var<workgroup> here: array<Ground, 81>;

@compute @workgroup_size(81)
fn slide(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    if wid.x >= params.count { return; }
    let s = slides[wid.x];
    let at = s.keep * 81u + t;
    here[t] = blend(unpack(old[at]), unpack(own[at]), select(params.now, 1.0, s.state == 2u));
    workgroupBarrier();
    var g = here[t];
    // The odd points of an edge against a coarser patch sit on its line.
    let i = t % 9u;
    let j = t / 9u;
    if (j & 1u) != 0u && ((i == 0u && (s.mask & 1u) != 0u) || (i == 8u && (s.mask & 2u) != 0u)) {
        g = blend(here[t - 9u], here[t + 9u], 0.5);
    } else if (i & 1u) != 0u && ((j == 0u && (s.mask & 4u) != 0u) || (j == 8u && (s.mask & 8u) != 0u)) {
        g = blend(here[t - 1u], here[t + 1u], 0.5);
    }
    let v = (params.first_vertex + s.slot * 81u + t) * 8u;
    vertices[v] = g.p.x;
    vertices[v + 1u] = g.p.y;
    vertices[v + 2u] = g.p.z;
    vertices[v + 3u] = g.n.x;
    vertices[v + 4u] = g.n.y;
    vertices[v + 5u] = g.n.z;
    if rest[s.slot].spacing > 0.0 { rest[s.slot].y[t] = g.p.y; }
    // The current and the rock bed under it are the new patch's at once: they
    // share the word with the channels that slide.
    let c = channels(s.slot, t);
    let a = vec4<u32>(round(g.a * 255.0));
    let b = vec3<u32>(round(g.b.xyz * vec3<f32>(63.0, 31.0, 31.0)));
    var x = a.x | (a.y << 8u);
    let y = a.w | (b.x << 8u) | (b.y << 14u) | (b.z << 19u);
    if vertices[v + 6u] < 0.0 {
        x |= (c.x & 0xff030000u) | (u32(round(g.a.z * 63.0)) << 18u);
        vertices[v + 6u] = bitcast<f32>(x);
        vertices[v + 7u] = bitcast<f32>((c.y & 0xff000000u) | y);
    } else {
        vertices[v + 6u] = f32(x | (a.z << 16u));
        vertices[v + 7u] = f32(y);
    }
    if t == 0u {
        var lo = here[0].p;
        var hi = lo;
        for (var k = 1u; k < 81u; k++) { lo = min(lo, here[k].p); hi = max(hi, here[k].p); }
        let centre = 0.5 * (lo + hi);
        let radius = length(hi - lo) * 0.5 * 1.0001 + 1e-3 + select(0.0, 0.32, rest[s.slot].spacing > 0.0);
        let w = (params.first_cluster + s.slot) * 20u;
        for (var k = 0u; k < 3u; k++) {
            clusters[w + k * 4u] = bitcast<u32>(centre.x);
            clusters[w + k * 4u + 1u] = bitcast<u32>(centre.y);
            clusters[w + k * 4u + 2u] = bitcast<u32>(centre.z);
            clusters[w + k * 4u + 3u] = bitcast<u32>(radius);
        }
    }
}
