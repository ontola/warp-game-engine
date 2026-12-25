// Builds terrain patches from terrain_field.wgsl into a reserved slice of
// the scene's vertex and cluster buffers. One workgroup per new patch: an
// 8x8-cell grid (81 vertices, one 128-triangle cluster) plus a one-cell
// border for normals. Edges next to a coarser patch sample that patch's
// detail and put odd vertices on its straight edge, so there are no cracks.

struct Params {
    first_vertex: u32,
    first_cluster: u32,
    count: u32,
    seed: u32,
    style: TerrainStyle,
};

struct Job {
    origin: vec2<f32>,
    spacing: f32,
    // Bits 0..3: west, east, north, south edge borders a coarser patch.
    // Bits 4..7: corners (x0z0, x1z0, x0z1, x1z1) touch a coarser patch.
    mask: u32,
    slot: u32,
    // Geomorph (procedural_terrain.rs Morph): bits 0..1 where the patch
    // comes from (1 a coarser patch, 2 finer ones, 0 nothing to slide
    // from), bits 2..5 the edges (west, east, north, south) that slide too.
    morph: u32,
    // How far the slide is, 0 (the old shape) to 1 (this patch's own).
    morph_t: f32,
    pad2: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> jobs: array<Job>;
@group(0) @binding(2) var<storage, read_write> vertices: array<f32>;
@group(0) @binding(3) var<storage, read_write> clusters: array<u32>;

// Cached patches are built once. Retain the still waterline so the
// animation can run on every frame without resampling terrain or drift.
struct WaterRest {
    spacing: f32,
    mask: u32,
    y: array<f32, 81>,
};
@group(0) @binding(7) var<storage, read_write> rest: array<WaterRest>;
@group(0) @binding(8) var<storage, read> scene_tables: array<vec4<u32>>;

const N: i32 = 8;
const B: i32 = 11; // with border

var<workgroup> pos: array<vec3<f32>, 121>;
// (rock, scree, wet, up) and (water, moor, snow, rocky channel) per point.
var<workgroup> attr: array<vec4<f32>, 121>;
var<workgroup> attr2: array<vec4<f32>, 121>;
var<workgroup> flow: array<vec2<f32>, 121>;
// The old shape at each point while a patch slides into its own.
var<workgroup> start: array<vec3<f32>, 121>;
// Its surface (attr, attr2) there: snow, rock and water slide with the
// shape, or a far slope's snow line jumps when its detail changes.
var<workgroup> start_attr: array<vec4<f32>, 121>;
var<workgroup> start_attr2: array<vec4<f32>, 121>;
var<workgroup> start_flow: array<vec2<f32>, 121>;

fn cell(i: i32, j: i32) -> i32 { return (j + 1) * B + (i + 1); }

// Cut (sampling spacing) for grid point (i, j) of this patch.
fn cut_at(i: i32, j: i32, s: f32, mask: u32) -> f32 {
    var coarse = false;
    if (i == 0 || i == N) && (j == 0 || j == N) {
        let bit = 4u + select(0u, 1u, i == N) + select(0u, 2u, j == N);
        coarse = (mask & (1u << bit)) != 0u;
    } else {
        coarse = (i == 0 && j > 0 && j < N && (mask & 1u) != 0u)
            || (i == N && j > 0 && j < N && (mask & 2u) != 0u)
            || (j == 0 && i > 0 && i < N && (mask & 4u) != 0u)
            || (j == N && i > 0 && i < N && (mask & 8u) != 0u);
    }
    return select(s, 2.0 * s, coarse);
}

// Whether grid point (i, j) of this patch slides (Job.morph): points inside
// it, and points on the edges flagged to slide with their neighbour, never
// corners or the border ring outside the patch.
fn slides(i: i32, j: i32, morph: u32) -> bool {
    if i < 0 || i > N || j < 0 || j > N { return false; }
    let on_i = i == 0 || i == N;
    let on_j = j == 0 || j == N;
    if on_i && on_j { return false; }
    if i == 0 { return (morph & 4u) != 0u; }
    if i == N { return (morph & 8u) != 0u; }
    if j == 0 { return (morph & 16u) != 0u; }
    if j == N { return (morph & 32u) != 0u; }
    return true;
}

// Metres of water at a point: its film over the share of the cell it covers,
// or real water, which is never as thin as a film (0.04 at most).
fn field_water(e: TerrainSample) -> f32 {
    return max(select(e.water, max(e.water, 0.053), e.water > 0.02), 0.04 * e.film);
}

@compute @workgroup_size(128)
fn build(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let job_index = wid.x + wid.y * 65535u;
    if job_index >= params.count { return; }
    let job = jobs[job_index];
    let s = job.spacing;
    if t < 121u {
        let i = i32(t % 11u) - 1;
        let j = i32(t / 11u) - 1;
        // Exact in f32: power-of-two spacing, origin a multiple of the patch.
        let x = job.origin.x + f32(i) * s;
        let z = job.origin.y + f32(j) * s;
        let e = terrain_eval_world(x, z, cut_at(i, j, s, job.mask), params.seed, params.style);
        pos[t] = e.pos;
        attr[t] = vec4<f32>(e.rock, e.scree, e.wet, e.up);
        // Water too narrow for this patch's cells to carve stays as a thin
        // film over its share of them (terrain_surface.wgsl WATER_FILM).
        attr2[t] = vec4<f32>(field_water(e), e.moor, e.snow, e.rapids);
        flow[t] = e.current;
        start[t] = e.pos;
        start_attr[t] = attr[t];
        start_attr2[t] = attr2[t];
        start_flow[t] = flow[t];
        // Geomorph: a patch that replaces a coarser one starts in that
        // patch's shape (its points at its cut, ours between them on its
        // triangles), one that replaces finer ones at their cut, and slides
        // into its own over a few frames instead of swapping at once.
        // Corners, and edges whose neighbour is not sliding the same way,
        // keep their own shape so no crack opens.
        let dir = job.morph & 3u;
        if dir != 0u && job.morph_t < 1.0 && slides(i, j, job.morph) {
            let even = (i & 1) == 0 && (j & 1) == 0;
            if dir == 2u || even {
                let f = select(2.0, 0.5, dir == 2u);
                let o = terrain_eval_world(x, z, f * cut_at(i, j, s, job.mask), params.seed, params.style);
                start[t] = o.pos;
                start_attr[t] = vec4<f32>(o.rock, o.scree, o.wet, o.up);
                start_attr2[t] = vec4<f32>(field_water(o), o.moor, o.snow, o.rapids);
                start_flow[t] = o.current;
            }
        }
    }
    workgroupBarrier();
    // Coarser parent: points between its points sit on its triangles.
    let sliding = (job.morph & 3u) != 0u && job.morph_t < 1.0;
    var p = vec3<f32>(0.0);
    var pa = vec4<f32>(0.0);
    var pb = vec4<f32>(0.0);
    var pf = vec2<f32>(0.0);
    if t < 121u {
        let i = i32(t % 11u) - 1;
        let j = i32(t / 11u) - 1;
        let odd_i = (i & 1) == 1;
        let odd_j = (j & 1) == 1;
        p = start[t];
        pa = start_attr[t];
        pb = start_attr2[t];
        pf = start_flow[t];
        if sliding && (job.morph & 3u) == 1u && slides(i, j, job.morph) && (odd_i || odd_j) {
            // The two parent points this one lies between.
            var a = cell(i, j - 1);
            var b = cell(i, j + 1);
            if odd_i && odd_j {
                // The parent cell's diagonal (procedural_terrain.rs reserve):
                // b-c on even cells, a-d on odd ones.
                if (((i - 1) / 2 + (j - 1) / 2) & 1) == 0 {
                    a = cell(i + 1, j - 1); b = cell(i - 1, j + 1);
                } else {
                    a = cell(i - 1, j - 1); b = cell(i + 1, j + 1);
                }
            } else if odd_i {
                a = cell(i - 1, j); b = cell(i + 1, j);
            }
            p = 0.5 * (start[a] + start[b]);
            pa = 0.5 * (start_attr[a] + start_attr[b]);
            pb = 0.5 * (start_attr2[a] + start_attr2[b]);
            pf = 0.5 * (start_flow[a] + start_flow[b]);
        }
    }
    workgroupBarrier();
    if t < 121u && sliding {
        let k = clamp(job.morph_t, 0.0, 1.0);
        pos[t] = mix(p, pos[t], k);
        attr[t] = mix(pa, attr[t], k);
        attr2[t] = mix(pb, attr2[t], k);
        flow[t] = mix(pf, flow[t], k);
    }
    workgroupBarrier();
    // Odd vertices on a coarser edge sit on that edge's straight segment.
    if t < 81u {
        let i = i32(t % 9u);
        let j = i32(t / 9u);
        let odd_w = i == 0 && (j & 1) == 1 && (job.mask & 1u) != 0u;
        let odd_e = i == N && (j & 1) == 1 && (job.mask & 2u) != 0u;
        let odd_n = j == 0 && (i & 1) == 1 && (job.mask & 4u) != 0u;
        let odd_s = j == N && (i & 1) == 1 && (job.mask & 8u) != 0u;
        if odd_w || odd_e {
            let a = cell(i, j - 1);
            let b = cell(i, j + 1);
            pos[cell(i, j)] = 0.5 * (pos[a] + pos[b]);
            attr[cell(i, j)] = 0.5 * (attr[a] + attr[b]);
            attr2[cell(i, j)] = 0.5 * (attr2[a] + attr2[b]);
            flow[cell(i, j)] = 0.5 * (flow[a] + flow[b]);
        } else if odd_n || odd_s {
            let a = cell(i - 1, j);
            let b = cell(i + 1, j);
            pos[cell(i, j)] = 0.5 * (pos[a] + pos[b]);
            attr[cell(i, j)] = 0.5 * (attr[a] + attr[b]);
            attr2[cell(i, j)] = 0.5 * (attr2[a] + attr2[b]);
            flow[cell(i, j)] = 0.5 * (flow[a] + flow[b]);
        }
    }
    workgroupBarrier();
    let slot = job.slot;
    if t < 81u {
        let i = i32(t % 9u);
        let j = i32(t / 9u);
        let c = cell(i, j);
        let n = normalize(cross(pos[cell(i, j + 1)] - pos[cell(i, j - 1)], pos[cell(i + 1, j)] - pos[cell(i - 1, j)]));
        let v = (params.first_vertex + slot * 81u + t) * 8u;
        let p = pos[c];
        vertices[v] = p.x;
        vertices[v + 1u] = p.y;
        vertices[v + 2u] = p.z;
        vertices[v + 3u] = n.x;
        vertices[v + 4u] = n.y;
        vertices[v + 5u] = n.z;
        // 24 bits per uv channel, exact integers in f32: rock, scree, wet
        // at 8 bits; up at 8, water at 6 (square root of depth / 2.55 m,
        // fine steps for thin films), moor and snow at 5. The surface
        // shader unpacks them per corner before blending.
        let a = clamp(attr[c], vec4<f32>(0.0), vec4<f32>(1.0));
        let w = vec3<f32>(clamp(attr2[c].x / 2.55, 0.0, 1.0), clamp(attr2[c].y, 0.0, 1.0), clamp(attr2[c].z, 0.0, 1.0));
        var u = round(a.x * 255.0) + round(a.y * 255.0) * 256.0 + round(a.z * 255.0) * 65536.0;
        var v2 = round(a.w * 255.0) + round(sqrt(w.x) * 63.0) * 256.0 + round(w.y * 31.0) * 16384.0 + round(w.z * 31.0) * 524288.0;
        // Moving water only. Keep the 24 material bits in the low bits of
        // a negative, finite normal float. The next six bits hold one
        // signed sqrt velocity component (more precision in slow pools).
        // Decode raw corners before interpolation in both surface shaders.
        if w.x > 0.0 && dot(flow[c], flow[c]) > 0.0 {
            // The field's large-scale grade misses some bends. Project the
            // resolved water slope onto the channel, away from sloping banks.
            let grade = n.xz / max(n.y, 0.1);
            let resolved = tf_current(flow[c], grade);
            let k = smoothstep(0.10, 0.45, attr2[c].x) * (1.0 - smoothstep(0.5, 3.0, s));
            let velocity = mix(flow[c], resolved, k);
            let q = vec2<u32>(round(31.0 + sign(velocity) * 31.0 * sqrt(min(abs(velocity) / 6.0, vec2<f32>(1.0)))));
            // Moving corners spend two of wetness's eight bits on the
            // rock bed mask. A nearby creek must not inherit its wakes.
            let material = (u32(u) & 0xffffu) | (u32(round(a.z * 63.0)) << 18u)
                | (u32(round(clamp(attr2[c].w, 0.0, 1.0) * 3.0)) << 16u);
            u = bitcast<f32>(0xa0000000u + (q.x << 24u) + material);
            v2 = bitcast<f32>(0xa0000000u + (q.y << 24u) + u32(v2));
        }
        vertices[v + 6u] = u;
        vertices[v + 7u] = v2;
        if s < 0.5 { rest[slot].y[t] = p.y; }
    }
    if t == 0u {
        var lo = pos[cell(0, 0)];
        var hi = lo;
        var wet = false;
        for (var k = 0; k < 81; k++) {
            let c = cell(k % 9, k / 9);
            let p = pos[c];
            wet = wet || attr2[c].x > 0.015;
            lo = min(lo, p);
            hi = max(hi, p);
        }
        let centre = 0.5 * (lo + hi);
        let moving = wet && s < 0.5;
        rest[slot].spacing = select(0.0, s, moving);
        rest[slot].mask = job.mask;
        let radius = length(hi - lo) * 0.5 * 1.0001 + 1e-3 + select(0.0, 0.32, moving);
        let w = (params.first_cluster + slot) * 20u;
        for (var k = 0u; k < 3u; k++) {
            clusters[w + k * 4u] = bitcast<u32>(centre.x);
            clusters[w + k * 4u + 1u] = bitcast<u32>(centre.y);
            clusters[w + k * 4u + 2u] = bitcast<u32>(centre.z);
            clusters[w + k * 4u + 3u] = bitcast<u32>(radius);
        }
    }
}

var<workgroup> wave_y: array<f32, 81>;

@compute @workgroup_size(96)
fn displace(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let slot = wid.x + wid.y * 65535u;
    if slot >= arrayLength(&rest) { return; }
    // Broadcast the activity flag so every lane takes the same barrier.
    if t == 0u { wave_y[0] = rest[slot].spacing; }
    let s = workgroupUniformLoad(&wave_y[0]);
    if s == 0.0 { return; }
    let mask = rest[slot].mask;
    let i = i32(t % 9u);
    let j = i32(t / 9u);
    let v = (params.first_vertex + slot * 81u + t) * 8u;
    if t < 81u {
        let y = rest[slot].y[t];
        let uv = vec2<f32>(vertices[v + 6u], vertices[v + 7u]);
        let bits = select(u32(max(0.0, uv.y)), bitcast<u32>(uv.y), uv.x < 0.0);
        let q = f32((bits >> 8u) & 63u) / 63.0;
        let depth = q * q * 2.55;
        let clock = water_clock();
        var rise = 0.0;
        if depth > 0.025 && clock.y > 0.0 {
            let p = vec3<f32>(vertices[v], y, vertices[v + 2u]);
            let weight = 1.0 - smoothstep(0.125, 0.5, cut_at(i, j, s, mask));
            rise = weight * water_motion(p, field_current(uv), depth, clock.x, field_rapids(uv)).rise;
        }
        wave_y[t] = y + rise;
    }
    workgroupBarrier();
    if t < 81u {
        var height = wave_y[t];
        // Re-stitch after displacement, including partially wet edges.
        if (j & 1) != 0 && ((i == 0 && (mask & 1u) != 0u) || (i == N && (mask & 2u) != 0u)) {
            height = 0.5 * (wave_y[t - 9u] + wave_y[t + 9u]);
        } else if (i & 1) != 0 && ((j == 0 && (mask & 4u) != 0u) || (j == N && (mask & 8u) != 0u)) {
            height = 0.5 * (wave_y[t - 1u] + wave_y[t + 1u]);
        }
        vertices[v + 1u] = height;
    }
}
