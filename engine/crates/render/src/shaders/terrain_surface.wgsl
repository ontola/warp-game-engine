// Shading for procedural terrain (procedural_terrain.rs): materials with
// both TERRAIN and SURFACE set. Vertices pack attributes into 24 bits per
// uv channel (procedural_terrain.wgsl): uv.x = rock, scree, wet; uv.y = up,
// water depth (square root of /2.55 m), moor, snow. Texture layers from Material::layer on:
// grass, moor (moss and heather), soil, rock, gravel, mossy rock.

struct FieldAttr {
    rock: f32,
    scree: f32,
    wet: f32,
    up: f32,
    water: f32,
    moor: f32,
    snow: f32,
};

// Depth (metres) at which water covers the ground; procedural_terrain.wgsl
// writes thin water as this times its share of the cell.
const WATER_FILM: f32 = 0.04;

fn field_unpack(uv: vec2<f32>) -> array<f32, 7> {
    // Exact integers below 2^24; adding 0.5 would round odd values up and
    // carry a full byte into the next one.
    var raw = vec2<u32>(max(uv, vec2<f32>(0.0)));
    if uv.x < 0.0 { raw = bitcast<vec2<u32>>(uv) & vec2<u32>(0xffffffu); }
    let a = raw.x;
    let b = raw.y;
    let w = f32((b >> 8u) & 63u) / 63.0;
    let wet = select(f32((a >> 16u) & 255u) / 255.0, f32(a >> 18u) / 63.0, uv.x < 0.0);
    return array<f32, 7>(f32(a & 255u) / 255.0, f32((a >> 8u) & 255u) / 255.0, wet,
        f32(b & 255u) / 255.0, w * w * 2.55, f32((b >> 14u) & 31u) / 31.0, f32((b >> 19u) & 31u) / 31.0);
}

// Heights of the triangle's corners, set by the caller before field_surface.
var<private> field_corner_y: vec3<f32>;

// Water depth per corner, below zero on dry ground beside open water: how far
// that corner stands above it. A dry corner knows only that it is dry, and
// blending its 0 painted water right up to it, so the shore ran along the
// mesh in teeth. The surface at a wet corner is the water's own level.
fn field_shore(depth: vec3<f32>) -> vec3<f32> {
    // Packing rounds a full film to 0.041 m, the next step is 0.052.
    let open = step(vec3<f32>(1.15 * WATER_FILM), depth);
    let n = open.x + open.y + open.z;
    if n == 0.0 || n == 3.0 { return depth; }
    let level = dot(field_corner_y, open) / n;
    return select(min(depth, vec3<f32>(level) - field_corner_y), depth, open > vec3<f32>(0.5));
}

fn field_attr(s: SurfaceIn) -> FieldAttr {
    let a = field_unpack(s.uv0);
    let b = field_unpack(s.uv1);
    let c = field_unpack(s.uv2);
    var v: array<f32, 7>;
    for (var k = 0; k < 7; k++) { v[k] = a[k] * s.bary.x + b[k] * s.bary.y + c[k] * s.bary.z; }
    let water = max(dot(field_shore(vec3<f32>(a[4], b[4], c[4])), s.bary), 0.0);
    return FieldAttr(v[0], v[1], v[2], v[3], water, v[5], v[6]);
}

// Integer-hash value noise: the shared sin hash breaks up into flat
// patches kilometres from the origin.
fn field_hash(i: vec2<f32>) -> f32 {
    let h0 = (bitcast<u32>(i32(i.x)) * 0x8da6b343u) ^ (bitcast<u32>(i32(i.y)) * 0xd8163841u);
    let s = h0 * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return f32(((w >> 22u) ^ w) >> 8u) / 16777215.0;
}

// Hex tiling (Mikkelsen 2022): three samples per point from the corners of a
// triangle grid, each with its own random turn and offset, blended so no
// tile repeat lines up. `uv` is in texture tiles.
// Each tap's turn is kept as (cos, sin), not a mat2x2: naga's HLSL wraps a
// matrix inside a struct in a layout type DXC has no mul() for (Firefox on
// Windows failed the whole shade pass on it).
struct HexTap { uv: array<vec2<f32>, 3>, rot: array<vec2<f32>, 3>, w: vec3<f32> }

fn hex_r(cs: vec2<f32>) -> mat2x2<f32> { return mat2x2<f32>(vec2<f32>(cs.x, cs.y), vec2<f32>(-cs.y, cs.x)); }

fn hex_taps(uv: vec2<f32>) -> HexTap {
    let g = uv * 2.0;
    let sk = vec2<f32>(g.x, -0.57735027 * g.x + 1.15470054 * g.y);
    let base = floor(sk);
    let fr = sk - base;
    let fz = 1.0 - fr.x - fr.y;
    let s = select(0.0, 1.0, fz < 0.0);
    let s2 = 2.0 * s - 1.0;
    var w = vec3<f32>(-fz * s2, s - fr.y * s2, s - fr.x * s2);
    let v = array<vec2<f32>, 3>(base + vec2<f32>(s, s), base + vec2<f32>(s, 1.0 - s), base + vec2<f32>(1.0 - s, s));
    var t: HexTap;
    // Most of a cell shows one or two of its three turns: the rest isn't
    // sampled. Taking the share off all of them leaves no edge.
    w = w * w * w;
    w = max(w / (w.x + w.y + w.z) - 0.03, vec3<f32>(0.0));
    t.w = w / (w.x + w.y + w.z);
    for (var i = 0; i < 3; i++) {
        if t.w[i] <= 0.0 { continue; }
        let a = field_hash(v[i] + 91.0) * 6.2831853;
        let c = cos(a);
        let sn = sin(a);
        t.rot[i] = vec2<f32>(c, sn);
        t.uv[i] = hex_r(t.rot[i]) * uv + vec2<f32>(field_hash(v[i] + 13.0), field_hash(v[i] + 57.0)) * 7.0;
    }
    return t;
}

fn hex_tex(l: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let t = hex_taps(uv);
    var c = vec3<f32>(0.0);
    for (var i = 0; i < 3; i++) { if t.w[i] <= 0.0 { continue; } let r = hex_r(t.rot[i]); c += tex_w(l, t.uv[i], r * dx, r * dy).rgb * t.w[i]; }
    return c;
}

// As in triplanar_n, OpenGL green points towards -v. This flip
// makes the inverse UV rotation act as r on the sampled normal.
fn hex_nrm(l: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec2<f32> {
    let t = hex_taps(uv);
    var g = vec2<f32>(0.0);
    for (var i = 0; i < 3; i++) { if t.w[i] <= 0.0 { continue; } let r = hex_r(t.rot[i]); g += r * nrm(l, t.uv[i], r * dx, r * dy) * t.w[i]; }
    return g;
}

// Triplanar weights that add up to one. A plane with little weight gets none
// and isn't sampled; the share comes off all three, so no edge shows.
fn few_planes(tw: vec3<f32>) -> vec3<f32> {
    let w = max(tw / (tw.x + tw.y + tw.z) - 0.02, vec3<f32>(0.0));
    return w / (w.x + w.y + w.z);
}

// Triplanar with hex tiling on each plane.
fn hex_triplanar(l: i32, p: vec3<f32>, tw: vec3<f32>, scale: f32) -> vec3<f32> {
    let k = 1.0 / scale;
    var c = vec3<f32>(0.0);
    if tw.x > 0.0 { c += hex_tex(l, p.zy * k, fp.dx.zy * k, fp.dy.zy * k) * tw.x; }
    if tw.y > 0.0 { c += hex_tex(l, p.xz * k, fp.dx.xz * k, fp.dy.xz * k) * tw.y; }
    if tw.z > 0.0 { c += hex_tex(l, p.xy * k, fp.dx.xy * k, fp.dy.xy * k) * tw.z; }
    return c;
}

fn hex_triplanar_n(l: i32, p: vec3<f32>, n: vec3<f32>, tw: vec3<f32>, scale: f32) -> vec3<f32> {
    let k = 1.0 / scale;
    var acc = vec3<f32>(0.0);
    if tw.x > 0.0 { acc += perturb(n, hex_nrm(l, p.zy * k, fp.dx.zy * k, fp.dy.zy * k), vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, -1.0, 0.0)) * tw.x; }
    if tw.y > 0.0 { acc += perturb(n, hex_nrm(l, p.xz * k, fp.dx.xz * k, fp.dy.xz * k), vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, -1.0)) * tw.y; }
    if tw.z > 0.0 { acc += perturb(n, hex_nrm(l, p.xy * k, fp.dx.xy * k, fp.dy.xy * k), vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, -1.0, 0.0)) * tw.z; }
    return safe_normalize(acc);
}

fn field_vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(field_hash(i), field_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(field_hash(i + vec2<f32>(0.0, 1.0)), field_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

// Three octaves, each faded to its mean once it is smaller than a pixel.
fn field_fbm(p: vec2<f32>, footprint: f32) -> f32 {
    var v = 0.0;
    var a = 0.55;
    var q = p;
    var fw = footprint;
    for (var k = 0; k < 3; k++) {
        let w = clamp(1.5 - 2.0 * fw, 0.0, 1.0);
        v += a * mix(0.5, field_vnoise(q), w);
        q = q * 2.1 + vec2<f32>(17.3, 5.9);
        fw *= 2.1;
        a = select(0.15, 0.3, k == 0);
    }
    return v;
}

// The terrain function's gradient noise, as terrain_field.wgsl (same hash,
// so detail lines up with the geometry it stands in for).
fn fs_hash(ix: i32, iz: i32, seed: u32) -> u32 {
    let h = (bitcast<u32>(ix) * 0x8da6b343u) ^ (bitcast<u32>(iz) * 0xd8163841u) ^ (seed * 0xcb1ab31fu);
    let s = h * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn fs_grad(ix: i32, iz: i32, seed: u32) -> vec2<f32> {
    let h = fs_hash(ix, iz, seed);
    return vec2<f32>(f32(h & 0xffffu) / 32767.5 - 1.0, f32(h >> 16u) / 32767.5 - 1.0);
}

fn fs_noised(p: vec2<f32>, seed: u32) -> vec3<f32> {
    let fl = floor(p);
    let ix = i32(fl.x);
    let iz = i32(fl.y);
    let f = p - fl;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let ga = fs_grad(ix, iz, seed);
    let gb = fs_grad(ix + 1, iz, seed);
    let gc = fs_grad(ix, iz + 1, seed);
    let gd = fs_grad(ix + 1, iz + 1, seed);
    let va = ga.x * f.x + ga.y * f.y;
    let vb = gb.x * (f.x - 1.0) + gb.y * f.y;
    let vc = gc.x * f.x + gc.y * (f.y - 1.0);
    let vd = gd.x * (f.x - 1.0) + gd.y * (f.y - 1.0);
    let k = va - vb - vc + vd;
    let v = va + u.x * (vb - va) + u.y * (vc - va) + u.x * u.y * k;
    let dx = ga.x + u.x * (gb.x - ga.x) + u.y * (gc.x - ga.x) + u.x * u.y * (ga.x - gb.x - gc.x + gd.x) + du.x * (u.y * k + vb - va);
    let dz = ga.y + u.x * (gb.y - ga.y) + u.y * (gc.y - ga.y) + u.x * u.y * (ga.y - gb.y - gc.y + gd.y) + du.y * (u.x * k + vc - va);
    return vec3<f32>(v, dx, dz);
}

// Recover slopes (xy) and relative elevation (z) of the folds the mesh
// has filtered out but a pixel can still see.
// Reuse terrain_field's warped coordinates, rotation and per-octave seed.
fn field_detail_relief(pos: vec3<f32>, seed: u32, fw: f32, f: FieldAttr, road: f32, high: f32) -> vec3<f32> {
    if fw >= 32.0 { return vec3<f32>(0.0); }
    // Estimate a typical cell between splits at the 24 px limit, with
    // the same 1440p ceiling as procedural_terrain. A grazing footprint
    // can span many cells and would add folds the mesh already carries.
    let pixel = distance(pos, view.cam.xyz) * max(1.0, view.size.y / 1440.0) / max(view.cam.w, 1.0);
    // Match the near shelf cutoff in terrain_field. The fine bands
    // stay in the normal even when the mesh has very small cells.
    let shelf = smoothstep(0.80, 0.96, f.up) * smoothstep(0.0, 0.35, f.rock);
    let cut = max(max(0.001, 17.0 * pixel), 0.5 * shelf);
    // No band lies between what the mesh carries and what a pixel resolves.
    if cut <= fw { return vec3<f32>(0.0); }
    let p = pos.xz / 2048.0;
    let warp = vec2<f32>(fs_noised(p * 1.5 + vec2<f32>(5.2, 1.3), seed + 3u).x, fs_noised(p * 1.5 + vec2<f32>(1.7, 9.2), seed + 3u).x);
    var q = p + warp * 0.12;
    let r = mat2x2<f32>(vec2<f32>(1.6, 1.2), vec2<f32>(-1.2, 1.6));
    var j = mat2x2<f32>(vec2<f32>(1.0 / 2048.0, 0.0), vec2<f32>(0.0, 1.0 / 2048.0));
    for (var i = 0; i < 4; i++) { q = r * q; j = r * j; }
    let steep = smoothstep(0.98, 0.76, f.up);
    let fold = mix(0.08, 0.23, steep) * (1.0 - road);
    let ridge = mix(1.7, 2.5, steep);
    var da = 0.8 * mix(0.6 + 0.8 * smoothstep(0.97, 0.8, f.up) + 0.3 * f.moor, ridge, f.rock);
    var wl = 128.0;
    var g = vec2<f32>(0.0);
    var height = 0.0;
    for (var i = 4u; i < 17u; i++) {
        let w_pix = clamp(wl / (4.0 * fw) - 1.0, 0.0, 1.0);
        if w_pix <= 0.0 { break; }
        let w = w_pix * (1.0 - clamp(wl / (2.0 * cut) - 1.0, 0.0, 1.0));
        if w > 0.0 {
            let n = fs_noised(q, seed + 10u + i);
            var k = f.rock;
            // Replace the fine creases left off the shelf mesh with
            // stronger normal detail at the same world coordinates.
            var amplitude = da * (0.6 + select(0.0, 0.55 * shelf, wl <= 1.0));
            if i < 7u {
                // Continue the folded alpine profile as the mesh drops
                // these bands. Snow and bare stone share the same relief.
                k = mix(select(0.0, 0.8 * steep, i == 4u), 1.0, high);
                height += w * mix(n.x, 0.17 - abs(n.x), k);
                amplitude = wl * mix(fold, select(0.50, 0.30, i == 6u) * (1.0 - road), high);
            }
            // Match the rounded crest derivative in terrain_eval as
            // the folded bands transfer from vertices to pixels.
            let crease = mix(sign(n.x), clamp(n.x / 0.06, -1.0, 1.0), select(0.0, high, i < 7u));
            let dq = mix(n.yz, -crease * n.yz, k);
            g += transpose(j) * dq * (amplitude * w);
        }
        if i >= 7u { da *= 0.6597539; }
        wl *= 0.5;
        q = r * q;
        j = r * j;
    }
    let tone = height * (1.0 - road) * mix(0.35, 0.65, steep);
    return vec3<f32>(g, clamp(tone, -0.40, 0.40));
}

// The forest where single trees end, as forest_field.wgsl places them:
// its canopy (crowns from above, their mean once subpixel) in the game's
// ForestStyle. This reads the ground from the vertex attributes, so it needs
// no terrain evaluation. procedural_terrain's style block holds the style in
// data materials the terrain material's scale points at: -(first + 1); a
// scale >= 0 means no forest (and the default ground, field_ground).
// start..end: the handover band from drawn trees to the layer, measured
// from `centre` (where the trees were placed) when `centred`, else the camera.
// slopes, cover: terrain_field Style::forest_slopes and forest_cover
// (forest_field ff_site).
struct FarForest { style: ForestStyle, start: f32, density: f32, end: f32, centre: vec2<f32>, grown: bool, paired: bool, sites: u32, slopes: f32, cover: f32, recipes: u32, grids: u32 };
fn far_forest_params(at: u32) -> FarForest {
    let a = material(at); let b = material(at + 1u); let c = material(at + 2u);
    let fs = ForestStyle(vec4<f32>(a.tint, bitcast<f32>(a.layer)), vec4<f32>(a.roughness, bitcast<f32>(a.flags), a.scale, a.metal),
        vec4<f32>(b.tint, bitcast<f32>(b.layer)), vec4<f32>(b.roughness, bitcast<f32>(b.flags), b.scale, b.metal));
    let site = select(unpack2x16snorm(bitcast<u32>(c.layer)), vec2<f32>(0.0), c.layer == -1);
    let centre = select(view.cam.xz, vec2<f32>(c.tint.z, c.roughness), (c.flags & 1u) != 0u);
    let grown = (c.flags & 3u) == 2u && c.tint.z > 0.0;
    let recipes = u32(select(0.0, c.roughness, c.flags == 2u && !grown));
    // The compact bit mask has zero flags. A nonzero word points at
    // the auxiliary elevation table, using one-based offsets.
    let sites = c.flags >> 2u;
    let heights = sites != 0u && material(sites).flags != 0u;
    return FarForest(fs, c.tint.x, c.tint.y, c.scale, centre, grown, (c.flags & 2u) != 0u,
        select(sites, 0u, heights), site.x, site.y, recipes, select(0u, sites, heights));
}
// Whether this ground lies past the drawn trees where the painted ones
// stand: those are shaded per pixel (forest_over) on the ground of the 2x2
// coarse material (shade.wgsl), which smeared each tree over 3-6 pixels.
fn far_forest_full_res(p: vec3<f32>, scale: f32) -> bool {
    if scale >= 0.0 { return false; }
    let params = far_forest_params(u32(-scale - 0.5));
    if params.density <= 0.0 { return false; }
    return distance(p.xz, params.centre) > params.start;
}
// ff_site at the triangle's corners, blended. Between pasture and a cliff the
// blended slope passes through that of a wooded valley side: a site from it
// drew a dark strip of forest a cell wide, stepped as the mesh, along the foot
// and the crest of every cliff. A corner too steep for trees adds none.
fn forest_site(s: SurfaceIn, params: FarForest) -> f32 {
    let a = field_unpack(s.uv0);
    let b = field_unpack(s.uv1);
    let c = field_unpack(s.uv2);
    return dot(s.bary, vec3<f32>(corner_site(a[3], a[2], params), corner_site(b[3], b[2], params), corner_site(c[3], c[2], params)));
}
fn corner_site(up: f32, wet: f32, params: FarForest) -> f32 {
    let site = ff_site(up, wet, params.slopes, params.cover);
    return select(site, min(site, ff_site(1.0, wet, params.slopes, params.cover)), up < 0.82);
}
// Stand field and ground response. Sparse stands and ground where no
// tree can take root should not acquire a hard band of dark forest litter.
fn forest_ground(s: SurfaceIn, f: FieldAttr, footprint: f32, snow_line: f32) -> vec2<f32> {
    if s.scale >= 0.0 { return vec2<f32>(-2.0, 0.0); }
    let params = far_forest_params(u32(-s.scale - 0.5));
    if params.density <= 0.0 { return vec2<f32>(-2.0, 0.0); }
    let stand = ff_stand(s.p.x, s.p.z, u32(s.metal + 0.5), forest_site(s, params), footprint);
    return vec2<f32>(stand, min(params.density * 1.25, 1.0) * ff_grows_soft(f, footprint, s.p.y, snow_line));
}
// How far the ground's lushness follows the stands (1: only them).
const FOREST_GROUND_LUSH: f32 = 0.7;
// How dark the ground inside a stand is (0: pasture, 1: litter).
override FOREST_FLOOR_DARK: f32 = 0.85;

// forest_field ff_grows from the vertex attributes, with a pixel of slack so
// stand edges stay crisp without aliasing: no trees on rock, scree, water,
// snow or steep ground. Taper over half to one planting cell below the
// same altitude limit as ff_grows, even when no snow is visible.
fn ff_grows_soft(f: FieldAttr, footprint: f32, altitude: f32, snow_line: f32) -> f32 {
    let e = clamp(footprint * 0.02, 0.005, 0.05);
    let below = smoothstep(0.0, clamp(footprint, 0.5 * FF_CELL, FF_CELL), snow_line - 250.0 - altitude);
    return (1.0 - smoothstep(0.3 - e, 0.3 + e, f.rock)) * (1.0 - smoothstep(0.3 - e, 0.3 + e, f.scree))
        * (1.0 - smoothstep(0.01 - e * 0.2, 0.01 + e * 0.2, f.water)) * (1.0 - smoothstep(0.05 - e * 0.5, 0.05 + e * 0.5, f.snow))
        * smoothstep(0.82 - e, 0.82 + e, f.up) * below;
}
// A field edge only occupies a fraction of a stand. Its trees are
// projected individually below. Never stamp the narrow hedge mask on
// every pixel of the projected shadow or the gaps between crowns.
fn stand_density(stand: f32) -> f32 {
    return clamp((stand + 0.05) * 5.0, 0.05, 1.0);
}

// Analytical shadow where the mesh still draws beyond sharp sun maps.
// Beyond the handover band the painted canopy shades its own gaps.
fn far_tree_cast(s: SurfaceIn) -> f32 {
    if s.scale >= 0.0 { return -1.0; }
    let params = far_forest_params(u32(-s.scale - 0.5));
    if params.density <= 0.0 { return -1.0; }
    // Past the drawn trees the painted ones shade their own ground.
    let drawn = 1.0 - smoothstep(params.start, params.end, distance(s.p.xz, params.centre));
    // Beyond the paired stand only the terrain supplies tree shadows.
    if drawn <= 0.0 { return select(-1.0, 0.0, params.paired); }
    let sun = light.sun_dir.xyz;
    if sun.y <= 0.0 { return 0.0; }
    let f = field_attr(s);
    let seed = u32(s.metal + 0.5);
    let site = forest_site(s, params);
    let footprint = sqrt(length(s.dx) * length(s.dy));
    // Only where trees can stand: the drawn trees follow forest_field's
    // site rules, so bare rock and steep slopes get no statistical shadows.
    let grows = ff_grows_soft(f, footprint, s.p.y, field_ground(s).reserved.z);
    let roots = params.recipes != 0u || params.grids != 0u;
    if grows <= 0.0 && !roots { return 0.0; }
    let crowd = stand_density(ff_stand(s.p.x, s.p.z, seed, site, footprint)) * params.density;
    let sun_strip = far_strip(s, sun, crowd, site, seed, params, FAR_CROWN_SIZE * FAR_SHADOW_SIZE, FAR_SHADOW_OPACITY, -1.0, 0.0, grows);
    return sun_strip.cover * select(grows, 1.0, roots) * drawn;
}
struct ForestSurface { albedo: vec3<f32>, normal: vec3<f32>, cover: f32 }

// A projected pixel may hit water behind a tree rooted on the bank.
// Look up the planted cell in the streamed disc. Return to the stand
// estimate before the margin where placement can change on a swap.
fn site_weight(params: FarForest, p: vec2<f32>) -> f32 {
    if params.sites == 0u { return 0.0; }
    let reach = material(params.sites).scale;
    return 1.0 - smoothstep(reach * 0.85, reach, distance(p, params.centre));
}
fn planted_cell(at: u32, cell: vec2<i32>) -> bool {
    let grid = vec3<i32>(material(at).tint);
    let rel = cell - grid.xy;
    if any(rel < vec2<i32>(0)) || any(rel >= vec2<i32>(grid.z)) { return false; }
    let bit = u32(rel.y * grid.z + rel.x);
    let word = u32(material(at + 1u + bit / 72u).tint[(bit / 24u) % 3u]);
    return (word & (1u << (bit % 24u))) != 0u;
}

// The sun the painted trees take, from the same crowns projected along the
// light. x: their mean cover on the way to the sun, y: the ground's sun they
// take at this distance (each tree fades in at its own), z: what they take
// once all of them are painted.
fn far_forest_sun(s: SurfaceIn, f: FieldAttr, footprint: f32, snow_line: f32, stand: f32) -> vec3<f32> {
    if s.scale >= 0.0 { return vec3<f32>(0.0); }
    let params = far_forest_params(u32(-s.scale - 0.5));
    if params.density <= 0.0 { return vec3<f32>(0.0); }
    let fade = smoothstep(params.start, params.end, distance(s.p.xz, params.centre));
    if fade <= 0.0 { return vec3<f32>(0.0); }
    let grows = ff_grows_soft(f, footprint, s.p.y, snow_line);
    let exact = site_weight(params, s.p.xz);
    let roots = params.recipes != 0u || params.grids != 0u;
    if grows <= 0.0 && exact <= 0.0 && !roots { return vec3<f32>(0.0); }
    let sun = light.sun_dir.xyz;
    let strip = far_strip(s, sun, stand_density(stand) * params.density, forest_site(s, params),
        u32(s.metal + 0.5), params, FAR_CROWN_SIZE * FAR_SHADOW_SIZE, FAR_SHADOW_OPACITY, -1.0, exact, grows);
    // From behind the sun the crowns hide their own shadows. Account
    // for that overlap as the resolved shadows blend towards their mean.
    let hidden = clamp(dot(normalize(view.cam.xyz - s.p), sun), 0.0, 1.0);
    let visibility = (1.0 - strip.averaged * hidden) * select(mix(grows, 1.0, exact), 1.0, roots);
    // The sun map removes coverage at the root. A long shadow can cross
    // the whole fade band, so its receiver's distance is only useful for
    // the unresolved mean, where the individual roots have disappeared.
    let painted = strip.painted + strip.mean * strip.averaged * fade;
    return vec3<f32>(strip.mean, visibility * select(strip.cover * fade, painted, params.paired), visibility * strip.cover);
}

// `shade`: far_forest_sun at this point.
fn far_forest(ground: vec3<f32>, nn: vec3<f32>, n: vec3<f32>, s: SurfaceIn, f: FieldAttr, footprint: f32, snow_line: f32, stand: f32, shade: vec3<f32>) -> ForestSurface {
    if s.scale >= 0.0 { return ForestSurface(ground, nn, 0.0); }
    let params = far_forest_params(u32(-s.scale - 0.5));
    if params.density <= 0.0 { return ForestSurface(ground, nn, 0.0); }
    // Horizontal: the trees stand in a disc around where they were placed
    // (or the camera) at any height. In the band the layer takes exactly the
    // share of trees no longer drawn (forest_field::handover).
    let fade = smoothstep(params.start, params.end, distance(s.p.xz, params.centre));
    if fade <= 0.0 { return ForestSurface(ground, nn, 0.0); }
    // forest_field ff_grows from the vertex attributes, with a pixel of
    // slack so stand edges stay crisp without aliasing.
    let grows = ff_grows_soft(f, footprint, s.p.y, snow_line);
    let exact = site_weight(params, s.p.xz);
    // A cliff can be behind a crown or receive a shadow. Only the
    // unresolved mean and forest floor use the receiver's growing site.
    let roots = params.recipes != 0u || params.grids != 0u;
    if grows <= 0.0 && exact <= 0.0 && !roots { return ForestSurface(ground, nn, 0.0); }
    let seed = u32(s.metal + 0.5);
    let site = forest_site(s, params);
    let sun = light.sun_dir.xyz;
    // Project the same crowns along the sightline and the light.
    let eye = normalize(view.cam.xyz - s.p);
    // Ground between crowns: the forest floor's shade where the stand is
    // dense, as forest_canopy's gaps. (One stand lookup for the crowns too.)
    let crowd = stand_density(stand) * params.density;
    // Match voxel_splat_raster::kept at each projected root. The
    // terrain hit can be many metres behind a crown on a grazing ray.
    var rank = -1.0;
    if params.paired {
        let clip = view.view_proj * vec4<f32>(s.p, 1.0);
        let px = floor((clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5) * view.size.xy);
        rank = fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
    }
    let receiver = select(mix(grows, 1.0, exact), 1.0, roots);
    let crowns = far_strip(s, eye, crowd, site, seed, params, FAR_CROWN_SIZE, FAR_CROWN_OPACITY, rank, exact, grows);
    let cover = crowns.cover * receiver * select(fade, 1.0, params.paired);
    let needles = mix(params.style.needles.rgb, params.style.far.rgb, ff_patch(s.p.x, s.p.z, seed, params.style.crown.w));
    var colour = needles * (0.9 + 0.1 * max(sun.y, 0.0)) * crowns.tint;
    if FAR_CROWN_DEBUG == 1.0 {
        colour = vec3<f32>(crowns.averaged, 1.0 - crowns.averaged, 0.0);
    }
    if FAR_CROWN_DEBUG == 2.0 {
        let h = fract(sin(dot(floor(s.p.xz / 2.0), vec2<f32>(12.9898, 78.233))) * 43758.5453);
        return ForestSurface(mix(ground, vec3<f32>(step(0.5, h)), grows * fade), nn, 0.0);
    }
    let closure = min(crowd * 1.25, 1.0) * grows * fade;
    let floor = mix(ground, params.style.floor.rgb, 0.25 * closure);
    let gap = floor * (1.0 - FAR_GAP_SHADE * closure);
    // The projected sun silhouettes shade the gaps. A crown front also
    // receives less sky and sun in a dense stand than in a clearing.
    // Eye overlap hides ground, but does not extinguish incident light.
    // Approximate the sky by the overhead cover and use the sun projection
    // for direct light. The visible crown is halfway through the stand's
    // optical depth; only the gaps below it see the entire column.
    let sky_depth = crowd * params.style.crown.y * FAR_CROWN_SIZE * FAR_CROWN_SIZE;
    let sky_open = exp(-0.5 * sky_depth);
    let sun_open = sqrt(max(1.0 - shade.x, 0.0));
    // Like receiver_sky, include the half chord from a point inside a
    // crown to the stand outside it. The brush term is local to the leaf.
    let chord = select(1.0, sqrt(FAR_CROWN_OWN), params.paired);
    // Baked card trees carry the shade inside their crowns in their picture
    // and don't cast it on themselves near by either (canopy_forest_sites).
    var cards = false;
    if params.recipes != 0u { cards = material(params.recipes).metal > 0.5; }
    let sky_own = select((0.25 + 0.75 * sqrt(FAR_CROWN_OWN)) * chord, 1.0, cards) * mix(1.0, sky_open, FAR_CROWN_SKY_LOSS);
    // Terrain normals face up. Random two-sided leaves present about
    // half that projected area to overhead sun, even on a bright slope.
    // Card trees take the sun on whole crown faces: 0.72 gives the painted
    // trees the brightness of the cards on the same slope, at noon and low sun.
    let projected = select(1.0, select(0.5, 0.72, cards), params.paired);
    // The projected volume shows the sunlit outer half of the brush.
    // Counting a full chord here darkens the visible face at handover.
    let own_sun = select(select(FAR_CROWN_OWN, sqrt(FAR_CROWN_OWN), params.recipes != 0u), 1.0, cards);
    let sun_own = own_sun * projected * mix(1.0, sun_open, FAR_CROWN_SUN_LOSS);
    let c = mix(gap, colour * sky_own, cover);
    let lum = vec3<f32>(0.3, 0.59, 0.11);
    let lit_c = dot(colour, lum) * sky_own * cover;
    let lit_g = dot(gap, lum) * (1.0 - cover);
    let transmitted = lit_c * sun_own / sky_own + lit_g * (1.0 - shade.y);
    field_sun = transmitted / max(lit_c + lit_g, 1e-4);
    // Outside the sharp map the remaining part of this same shadow
    // replaces the coarse map. Subtract the missing light only from the
    // gaps. Multiplying two partly faded shadows brightens the overlap.
    if params.paired {
        let rest = max(0.0, shade.z - shade.y);
        far_tree_shadow = lit_g * rest / max(transmitted, 1e-4);
    }
    let up = normalize(n + vec3<f32>(-crowns.slope.x, 1.0, -crowns.slope.y));
    return ForestSurface(c, normalize(mix(nn, up, cover)), cover);
}

// Cap projected coverage relative to looking straight down.
override FAR_VIEW_AREA_MAX: f32 = 4.0;
// A crown's shaded base relative to its mean (its lit top is 2 - this).
override FAR_CROWN_BASE: f32 = 0.25;
// A pine crown is open: the share of what is behind it one crown hides.
// Stacked crowns still leave gaps, so closed stands keep their grain
// (the reference's) instead of a solid cover.
override FAR_CROWN_OPACITY: f32 = 1.0;
// The share of a pixel a crown's edge is filtered over.
override FAR_CROWN_FILTER: f32 = 0.3;
// Ambient shade of the ground between crowns in a closed stand.
override FAR_GAP_SHADE: f32 = 0.15;
// Crown half-width relative to the style's (its top-down cover radius,
// which counts the open branch tips).
override FAR_CROWN_SIZE: f32 = 1.0;
// A pine's shadow on the ground: sun through its open crown, and narrower
// than its silhouette's full width (Mancave from 1200 m: full-strength,
// full-width shadows read as dark dashes 2-3x the crowns).
override FAR_SHADOW_OPACITY: f32 = 0.8;
override FAR_SHADOW_SIZE: f32 = 0.92;
// Steepest glancing view a silhouette stretches for (cot of elevation).
const FAR_TREE_COT_MAX: f32 = 4.0;
// KERN_FAR_CROWN_DEBUG: red the averaged share, green single-crown cover
// (1); 2 m white noise (2); the ground's stand field and lushness (3).
override FAR_CROWN_DEBUG: f32 = 0.0;
// The sun a drawn needle crown keeps (shade.wgsl NEEDLE_BRUSH_OWN).
const FAR_CROWN_OWN: f32 = 0.42;
// How much of that the neighbours in a closed stand take from a crown's
// sun and sky.
override FAR_CROWN_SUN_LOSS: f32 = 0.95;
override FAR_CROWN_SKY_LOSS: f32 = 0.7;

// Shared with procedural_terrain::pack_field_albedo.
fn field_albedo(layer: i32) -> vec3<f32> {
    let bits = bitcast<u32>(layer);
    return vec3<f32>(vec3<u32>(bits, bits >> 10u, bits >> 20u) & vec3<u32>(1023u)) / 4096.0;
}

// The canopy seen from a particular direction. Its opacity and mean colour
// converge to the same projected area as individual crowns become subpixel.
struct FarCover {
    cover: f32,
    tint: vec3<f32>,
    mean: f32,
    averaged: f32,
    painted: f32,
    slope: vec2<f32>,
};

// Match the high half of placement::instance_id(TREE, i, j) times
// the stand's 64-bit site multiplier, using 16-bit partial products.
// The 24 slots encode four species, three ages and two seedlings.
fn far_form(i: i32, j: i32) -> u32 {
    let lo = (u32(i) << 24u) | (u32(j) & 0xffffffu);
    let hi = 0x10000u | ((u32(i) >> 8u) & 65535u);
    let a = lo & 65535u;
    let b = lo >> 16u;
    let t = b * 0x7c15u + ((a * 0x7c15u) >> 16u);
    let carry = ((t & 65535u) + a * 0x7f4au) >> 16u;
    let h = hi * 0x7f4a7c15u + lo * 0x9e3779b9u + b * 0x7f4au + (t >> 16u) + carry;
    return (h & 3u) * 6u + ((h >> 2u) % 3u) * 2u + ((h >> 4u) & 1u);
}

// Side and overhead views are already present in the strip atlas. Filter
// within a single tile, even when a grazing ground pixel spans several trees.
fn far_mask(layer: i32, tile: vec3<f32>, uv: vec2<f32>, footprint: vec2<f32>, continuous: bool) -> f32 {
    if any(abs(uv - 0.5) >= vec2<f32>(0.5)) { return 0.0; }
    let fw = min(footprint, vec2<f32>(0.10)) * tile.z;
    let sample = tex_w(layer, tile.xy + uv * tile.z, vec2<f32>(fw.x, 0.0), vec2<f32>(0.0, fw.y));
    // Keep an antialiased edge through the mip chain. A smoothstep on
    // the filtered volume would sharpen it again as the camera moves.
    // The recipe bake already integrates all the branches along the ray.
    return select(smoothstep(0.06, 0.76, sample.a), sample.a, continuous);
}

// Beyond the planted grid, project a few tapered crown profiles into
// the grouped canopy. The same centres face the eye and cast shadows.
// Return the departure from average coverage and a tip-to-base tint.
fn far_profiles(p: vec2<f32>, dir: vec2<f32>, shear: f32, radius: f32, span: f32,
                taper: f32, across: f32, along: f32, seed: u32) -> vec2<f32> {
    let pitch = 16.0;
    let width = clamp(1.3 * radius, 2.8, 4.2);
    let height = clamp(span, width, 9.0);
    let visibility = 1.0 - smoothstep(0.38, 1.55, max(across / width, along / height));
    if visibility <= 0.0 { return vec2<f32>(0.0); }
    let side = vec2<f32>(-dir.y, dir.x);
    let axis = dir + side * clamp(shear, -0.6, 0.6);
    let cell = vec2<i32>(floor(p / pitch));
    let f = fract(p / pitch);
    var shape = vec2<f32>(0.0);
    // At a cell boundary the omitted centres are at least 12.8 m away.
    // Width, height and shear bound the entire profile inside that disc.
    for (var i = 0; i < 4; i++) {
        let step = vec2<i32>(i & 1, i >> 1u);
        let c = cell + step;
        let h = ff_mix((u32(c.x) * 0x9e3779b9u) ^ (u32(c.y) * 0x85ebca6bu) ^ seed);
        let jitter = vec2<f32>(f32(h & 65535u), f32(h >> 16u)) / 65535.0 - 0.5;
        let delta = (vec2<f32>(step) - f + 0.4 * jitter) * pitch;
        let t = clamp(dot(delta, axis) / height, -1.0, 1.0);
        let x = dot(delta, side) / (width * (1.0 - taper * t));
        let profile = max(0.0, 1.0 - x * x - t * t);
        shape += vec2<f32>(1.0, t) * (profile * profile);
    }
    // Integral of (1 - r²)² on the disc. Taper is odd and integrates out.
    let average = 3.14159265 * width * height / (3.0 * pitch * pitch);
    return (shape - vec2<f32>(average, 0.0)) * visibility;
}

// A vertical crown projected onto the local ground plane. On a hillside
// the relevant grazing angle is relative to that plane, even when the
// camera is below the tree. The smooth terrain normal keeps the crown
// continuous across the edges of coarse triangles.
fn far_strip(s: SurfaceIn, ray: vec3<f32>, crowd: f32, site: f32, seed: u32, params: FarForest, size: f32, opacity: f32, rank: f32, exact: f32, grows: f32) -> FarCover {
    let fs = params.style;
    let recipe = params.recipes != 0u;
    let roots = recipe || params.grids != 0u;
    let grove_sun = params.paired && rank < 0.0 && params.grids != 0u;
    let horizontal = length(ray.xz);
    let dir = select(vec2<f32>(1.0, 0.0), ray.xz / max(horizontal, 1e-5), horizontal > 1e-5);
    let side = vec2<f32>(-dir.y, dir.x);
    let normal = select(-s.n, s.n, s.n.y >= 0.0);
    let incidence = dot(ray, normal);
    let denom = max(incidence, max(1e-3, horizontal * normal.y / FAR_TREE_COT_MAX));
    let cot = horizontal * normal.y / denom;
    let height = fs.far.w * cot;
    // A lateral offset on a hillside also changes the height of the
    // root. Project that height along the ray, including in the filter.
    let shear = horizontal * dot(side, normal.xz) / denom;
    let axis_dir = dir + side * shear;
    let stretch = abs(ray.y) * normal.y / denom;
    // An ellipsoid spanning 30..100% of the tree height estimates the
    // footprint for filtering and supplies the fallback without an atlas.
    let r = fs.crown.x * size;
    if r <= 0.0 || (!roots && (incidence <= 0.0 || (crowd <= 0.0 && exact <= 0.0))) {
        return FarCover(0.0, vec3<f32>(1.0), 0.0, 1.0, 0.0, vec2<f32>(0.0));
    }
    let centre = 0.65 * height;
    let span = length(vec2<f32>(r * stretch, 0.35 * height));
    // A round top view becomes a tapered profile on a grazing ray. The
    // odd term in t redistributes width without changing the mean area.
    let taper = smoothstep(0.35, 1.65, 0.35 * height / r)
        * mix(0.24, 0.68, smoothstep(4.0, 8.0, fs.far.w / fs.crown.x));
    // Scale permeability by the measured top-down cover. Limit how much
    // extra foliage a long line of sight can accumulate in an open crown.
    let area = 3.14159265 * r * span / (FF_CELL * FF_CELL);
    // Narrow, tall crowns expose more foliage from the side. Apply the
    // shadow's permeability after clamping so an overfull silhouette
    // cannot turn the shadow of an open spruce completely opaque.
    let max_area = FAR_VIEW_AREA_MAX * (1.0 + smoothstep(5.0, 9.0, fs.far.w / fs.crown.x));
    let optical = fs.crown.y * size * size * min(span / r, max_area);
    let alpha = min(1.0, opacity * min(1.0, optical / area));
    // Keep the unresolved mean continuous, also for the sun projection.
    var mean = 1.0 - exp(-crowd * area * alpha);
    if rank >= 0.0 {
        mean *= smoothstep(params.start, params.end, distance(s.p.xz, params.centre));
    }
    // Filter in both axes of the projected crown. A grazing pixel can
    // span several trees along the sightline while still being narrow.
    let across = length(vec2<f32>(dot(s.dx.xz, side), dot(s.dy.xz, side)));
    let along = length(vec2<f32>(dot(s.dx.xz, axis_dir), dot(s.dy.xz, axis_dir)));
    let pixel = max(across / r, along / span);
    var far = smoothstep(0.45, 1.35, pixel);
    if roots {
        mean *= grows;
        // The 4096 m half-grid moves after 512 m. Filter into stand
        // coverage before the viewer or light ray can reach its edge.
        far = max(far, smoothstep(2800.0, 3350.0, distance(s.p.xz, params.centre)));
    }
    // A light ray almost parallel to the slope can stay inside the
    // same shadow for the entire search. Filter it before the reach cap.
    if grove_sun {
        far = max(far, 1.0 - smoothstep(0.03, 0.22, incidence / max(normal.y, 0.1)));
    }
    // Sample the same crown layer along the view and light rays. Project
    // to the middle of the foliage above this slope so crowns shift over
    // the ground as the eye moves and the shadow stays with the stand.
    // Only the unresolved fraction uses this layer. Keep the planting
    // masks and their per-root handover intact while they are visible.
    var group_tint = vec3<f32>(1.0);
    var group_slope = vec2<f32>(0.0);
    if params.grids != 0u && far > 0.0 && mean > 0.0 {
        let dx = length(s.dx);
        let dy = length(s.dy);
        let footprint = max(sqrt(dx * dy), 0.4 * max(dx, dy));
        let mid = s.p.xz + dir * centre;
        let relief = ff_canopy_relief(mid, dir * cot, footprint, seed);
        let profiles = far_profiles(mid, dir, shear, r, span, taper, across, along, seed);
        // The sun term also reads the mean directly for crown lighting.
        // Introduce local gaps continuously even on that path.
        let group = ff_group_cover(mean, relief.x);
        let local = group + group * (1.0 - group) * 2.8 * profiles.x;
        mean = mix(mean, clamp(local, 0.0, 1.0), far);
        group_tint = vec3<f32>(1.0 + clamp(0.18 * relief.x + profiles.y, -0.5, 0.5));
        group_slope = relief.yz * 2.0;
    }
    if far >= 1.0 { return FarCover(mean, group_tint, mean, 1.0, 0.0, group_slope); }
    let blur = clamp(0.25 + 2.0 * FAR_CROWN_FILTER * pixel, 0.2, 0.7);
    // Break up smooth crown rims with the same clumps in the view and
    // shadow projections. The perturbation is centred on zero and fades
    // before the projected clumps fall below a pixel.
    let clumps = (field_vnoise(s.p.xz / (0.50 * fs.crown.x)) - 0.5) * (1.0 - smoothstep(0.15, 0.65, pixel));
    // Walk the cells intersecting the projection including filter support,
    // height variation and crown width variation. Overhead, include roots
    // on both sides of the sample.
    let q = s.p.xz;
    let atlas = material(u32(-s.scale - 0.5) + 7u).flags;
    var reach = select(centre * 1.15 + span * 1.5, centre * 1.7 + span * 1.8, atlas != 0u);
    var hw = r * select(1.75, 2.4, atlas != 0u);
    var start = centre * 0.85 - span * 1.5;
    var cuts = vec3<f32>(1.0);
    var mean_colour = fs.needles.rgb;
    var natural = 0u;
    var grove = 0u;
    var grove_cell = FF_CELL;
    var grids = 1u;
    if roots {
        let header = material(select(params.grids, params.recipes, recipe));
        // The proxy includes the trunk all the way to its root. The
        // uniform root scale in terrain_fly is at most 1.25 * 1.15.
        // The cell walk below already includes a radius on both ends.
        hw = 1.44 * header.roughness;
        // A single spreading deciduous form has twigs up to 19 m
        // from the trunk. Keep its central crown and soften the tips
        // instead of scanning a 38 m strip for every species.
        if !recipe { hw = min(hw, FF_CELL); }
        // The terrain normal only estimates the set of cells to visit.
        // A steep rock behind a tree must not collapse its silhouette.
        reach = 1.44 * header.scale * max(cot, horizontal);
        start = 0.0;
        if recipe {
            cuts = header.tint;
            natural = header.flags;
            mean_colour = field_albedo(header.layer);
        } else {
            natural = header.flags - 1u;
            // The planted grove and the natural stand overlap in the
            // valley. Their cells differ in pitch, so visit both grids.
            if length(q) <= header.tint.x + reach + hw {
                grids = 2u;
                grove = u32(~header.layer);
                grove_cell = header.metal;
            }
        }
    }
    let limit = select(40, 88, atlas != 0u || params.recipes != 0u);
    let q1 = q + dir * reach;
    let qs = q + dir * start;
    let major_x = abs(dir.x) >= abs(dir.y);
    let a0 = select(qs.y, qs.x, major_x);
    let a1 = select(q1.y, q1.x, major_x);
    let b0 = select(qs.x, qs.y, major_x);
    let major = select(dir.y, dir.x, major_x);
    let slope = select(dir.x, dir.y, major_x) / major;
    let half = hw / abs(major);
    var open = 1.0;
    var painted_open = 1.0;
    let inv_mean = 1.0 / max(mean_colour, vec3<f32>(1e-6));
    var tint = vec3<f32>(0.0);
    var weight = 0.0;
    // From the far end (the viewer's or the sun's side) back towards q:
    // the front trees come first, and once they cover q the ones behind
    // can't show, so the walk stops (dense stands visit a few cells).
    let backwards = a1 >= a0;
    for (var grid = 0u; grid < grids; grid++) {
        let cell = select(FF_CELL, grove_cell, grid == 1u);
        let c_lo = i32(floor((min(a0, a1) - hw) / cell));
        let c_hi = i32(floor((max(a0, a1) + hw) / cell));
        let base = select(natural, grove, grid == 1u);
        let cache = base + 3u;
        var origin = vec2<i32>(0);
        var stride = 0u;
        if roots {
            origin = vec2<i32>(i32(aux_word(base)), i32(aux_word(base + 1u)));
            stride = aux_word(base + 2u);
        }
        var visits = 0;
        for (var k = 0; k <= c_hi - c_lo; k++) {
            if open < 0.02 || visits > limit { break; }
            let c = select(c_lo + k, c_hi - k, backwards);
            // The strip's other coordinate over this column (clipped to it).
            let x_lo = max(f32(c) * cell, min(a0, a1) - hw);
            let x_hi = min(f32(c + 1) * cell, max(a0, a1) + hw);
            let y_a = b0 + (clamp(x_lo, min(a0, a1), max(a0, a1)) - a0) * slope;
            let y_b = b0 + (clamp(x_hi, min(a0, a1), max(a0, a1)) - a0) * slope;
            let r_lo = i32(floor((min(y_a, y_b) - half) / cell));
            let r_hi = i32(floor((max(y_a, y_b) + half) / cell));
            for (var rr = r_lo; rr <= r_hi; rr++) {
                var root_y = 0.0;
                if roots {
                    // Skip empty cells in one lookup. The two bit planes
                    // after the heights run down columns and along rows.
                    let col = u32(c - select(origin.y, origin.x, major_x));
                    let row = u32(rr - select(origin.x, origin.y, major_x));
                    if col >= stride || row >= stride { continue; }
                    let plane = col + select(stride, 0u, major_x);
                    let mask = aux_word(cache + stride * stride + plane * (stride >> 5u) + (row >> 5u)) >> (row & 31u);
                    let skip = min(firstTrailingBit(mask), 31u - (row & 31u));
                    rr += i32(skip);
                    if rr > r_hi { break; }
                    if mask == 0u { continue; }
                    let at = select(col * stride + row + skip, col + (row + skip) * stride, major_x);
                    let packed = aux_word(cache + at);
                    if !recipe && (packed & 127u) >= u32(round(params.density * 100.0)) { continue; }
                    root_y = bitcast<f32>(select(packed & ~127u, packed, recipe));
                }
                visits++;
                if visits > limit { break; }
                let ci = select(rr, c, major_x);
                let cj = select(c, rr, major_x);
                var presence = 1.0;
                let chance = select(params.density, 1.0, exact > 0.0 || roots);
                let sp = ff_spot(ci, cj, seed, chance, fs.needles.w) * vec4<f32>(vec2<f32>(cell / FF_CELL), 1.0, 1.0);
                if sp.w < 0.0 { continue; }
                if rank >= 0.0 {
                    let share = smoothstep(params.start, params.end, distance(sp.xy, params.centre));
                    if rank >= round(255.0 * share) / 255.0 { continue; }
                }
                let offset = sp.xy - q;
                let depth = dot(offset, axis_dir);
                let lateral = dot(offset, side);
                if abs(lateral) > hw { continue; }
                var a: f32;
                var lit: vec3<f32>;
                if atlas != 0u || params.recipes != 0u {
                    var at: u32;
                    if params.recipes != 0u {
                        let roll = ff_hash(ci, cj, 7u, seed);
                        let variant = dot(select(vec3<u32>(0u), vec3<u32>(1u), vec3<f32>(roll) >= cuts), vec3<u32>(1u));
                        at = params.recipes + 1u + 2u * variant;
                    } else {
                        at = atlas + 2u * far_form(ci, cj);
                    }
                    // Narrowing the sun footprint must leave the centre of
                    // the projected tree and the height of its trunk in place.
                    let k = sp.z * (0.9 + 0.25 * ff_hash(ci, cj, 5u, seed));
                    let dims = material(at);
                    let width = dims.roughness * k * size;
                    let top = material(at + 1u);
                    let x = lateral - k * top.roughness;
                    let top_span = dims.metal * k;
                    let rise = dims.scale * k * select(cot, horizontal, roots);
                    if abs(x) > 0.5 * width && rise >= 1.65 * top_span { continue; }
                    let projected = length(vec2<f32>(top_span * select(stretch, abs(ray.y), roots), rise));
                    var mid = top.scale * k * cot;
                    var dy = mid - depth;
                    var row = along;
                    if roots {
                        // Project world height onto the image vertical. The same
                        // expression applies to a shadow ray. The stored Y already
                        // includes the foot embedded in the soil.
                        let lift = root_y + top.scale * k - s.p.y;
                        dy = horizontal * lift - ray.y * dot(offset, dir);
                        mid = horizontal * lift / select(max(ray.y, 1e-4), ray.y, ray.y < 0.0);
                        let up = vec3<f32>(-ray.y * dir.x, horizontal, -ray.y * dir.y);
                        row = length(vec2<f32>(dot(s.dx, up), dot(s.dy, up)));
                    }
                    let uv = vec2<f32>(x / width, dy / projected) + 0.5;
                    // Match the soft caster footprint through the grove
                    // handover. Filter in metres before converting to
                    // tile UVs, without blurring the visible silhouette.
                    var footprint = vec2<f32>(across, row);
                    if grove_sun { footprint = sqrt(footprint * footprint + 1.0); }
                    let fw = footprint / vec2<f32>(width, projected);
                    let vertical = smoothstep(0.35, 1.65, rise / top_span);
                    if vertical >= 1.0 && abs(dy) >= 0.5 * projected { continue; }
                    var mask = 0.0;
                    if vertical > 0.0 {
                        mask = far_mask(dims.layer, dims.tint, uv, fw, recipe || grove_sun);
                    }
                    if vertical < 1.0 {
                        // Anchor the overhead mask in the tree's local XZ plane.
                        let yaw = 6.2831855 * ff_hash(ci, cj, 6u, seed);
                        let axis = vec2<f32>(cos(yaw), -sin(yaw));
                        let q_local = dir * mid - offset;
                        let local = vec2<f32>(dot(q_local, axis), dot(q_local, vec2<f32>(-axis.y, axis.x))) / k;
                        let top_uv = (local.yx - vec2<f32>(top.metal, top.roughness)) / vec2<f32>(dims.metal, -dims.roughness) + 0.5;
                        mask = mix(far_mask(dims.layer, top.tint, top_uv, fw.yx, recipe || grove_sun), mask, vertical);
                    }
                    // Alpha already contains the gaps between branches.
                    if params.grids != 0u { mask *= 1.0 - smoothstep(0.85 * FF_CELL, FF_CELL, abs(lateral)); }
                    a = clamp(mask * opacity, 0.0, 1.0);
                    let t = clamp(1.0 - 2.0 * uv.y, -1.0, 1.0) * vertical;
                    // A resolved tree carries its own colour variation. The
                    // relative tint tends to one as masks merge into the stand.
                    var pigment = vec3<f32>(sp.w);
                    if top.layer != -1 { pigment = field_albedo(top.layer) * inv_mean; }
                    if recipe { pigment *= sp.w * (1.0 + 0.65 * clumps); }
                    lit = pigment * (1.0 + (1.0 - FAR_CROWN_BASE) * t) * (0.78 + 0.30 * mask);
                } else {
                    // Use the placement's scale, independent of leaf tint.
                    let scale = select(sp.z * (0.9 + 0.25 * ff_hash(ci, cj, 5u, seed)), 1.0 + 0.48 * (sp.z - 1.0), params.grown);
                    let t = (depth - centre * scale) / (span * scale);
                    if t * t >= 1.0 + blur { continue; }
                    let x = lateral / (r * scale * (1.0 - taper * t));
                    let rim = x * x + t * t - 0.85 * clumps;
                    let gaps = 1.0 - 0.33 * max(0.0, 0.5 * rim - clumps);
                    a = alpha * gaps * (1.0 - smoothstep(1.0 - blur, 1.0 + blur, rim));
                    lit = vec3<f32>((1.0 + (1.0 - FAR_CROWN_BASE) * clamp(t, -1.0, 1.0)) * sp.w * (1.0 + 0.65 * clumps));
                }
                if a <= 0.0 { continue; }
                // A grazing ray may meet the trunk several field widths from
                // the ground pixel. Evaluate the placement roll at that trunk
                // only after it passes the projected silhouette test.
                if !roots && exact < 1.0 && ff_hash(ci, cj, 3u, seed) >= params.density * 0.04 {
                    let share = ff_share(sp.x, sp.y, seed, site, 0.0);
                    presence = select(0.0, 1.0, ff_hash(ci, cj, 3u, seed) < params.density * share);
                }
                if exact > 0.0 {
                    let planted = planted_cell(params.sites, vec2<i32>(ci, cj));
                    presence = mix(presence, select(0.0, 1.0, planted), exact);
                }
                if presence <= 0.0 { continue; }
                a *= presence;
                open *= 1.0 - a;
                if params.paired && rank < 0.0 {
                    let share = smoothstep(params.start, params.end, distance(sp.xy, params.centre));
                    painted_open *= 1.0 - a * share;
                }
                let front = a * exp(clamp(4.0 * (dot(offset, dir) - centre) / span, -12.0, 12.0));
                tint += front * lit;
                weight += front;
            }
        }
    }
    let cover = mix(1.0 - open, mean, far);
    let tone = tint / max(weight, 1e-8);
    let resolved = (1.0 - open) * (1.0 - far) / max(cover, 1e-5);
    return FarCover(cover, mix(group_tint, tone, resolved), mean, far,
        (1.0 - painted_open) * (1.0 - far), group_slope * (1.0 - resolved));
}

// The ground's palette (vegetation_style.rs GroundStyle): tint rgb, and per
// layer w: grass_dry.w moor's grass share, moor.w its grass darkening,
// soil.w damp darkening, gravel.w and rock.w the saturation kept.
struct FieldGround {
    grass_dry: vec4<f32>,
    grass_lush: vec4<f32>,
    moor: vec4<f32>,
    soil: vec4<f32>,
    gravel: vec4<f32>,
    rock: vec4<f32>,
    snow: vec4<f32>,
    reserved: vec4<f32>,
};
// Direct sun the painted forest keeps (shade.wgsl's sun term). Past the
// sun maps a drawn forest shades its ground through the GI canopy volume
// (distant_sun_visibility); the volume does not hold the painted forest, so
// it stood ~20 % brighter than the drawn one where it took over. Its stands
// keep the share of ground no crown shades from the sun (forest_field's
// overlap model, crowns seen from the sun) that the view can see. 1 off the
// forest.
var<private> field_sun: f32 = 1.0;
var<private> field_grass: f32 = 0.0;
var<private> field_crown: f32 = 0.0;
const FIELD_GROUND_DEFAULT = FieldGround(vec4<f32>(0.43, 0.55, 0.23, 0.3), vec4<f32>(0.32, 0.69, 0.28, 0.0),
    vec4<f32>(0.6, 0.72, 0.7, 0.8), vec4<f32>(0.85, 0.8, 0.75, 0.35), vec4<f32>(0.95, 0.97, 1.0, 0.5),
    vec4<f32>(1.0, 1.04, 1.1, 0.35), vec4<f32>(0.84, 0.87, 0.92, 0.0), vec4<f32>(0.0, 0.0, 1500.0, 0.0));
fn field_material_pair(m: Material) -> array<vec4<f32>, 2> {
    return array<vec4<f32>, 2>(vec4<f32>(m.tint, bitcast<f32>(m.layer)), vec4<f32>(m.roughness, bitcast<f32>(m.flags), m.scale, m.metal));
}
fn field_ground_at(at: u32) -> FieldGround {
    let a = field_material_pair(material(at));
    let b = field_material_pair(material(at + 1u));
    let c = field_material_pair(material(at + 2u));
    let d = field_material_pair(material(at + 3u));
    return FieldGround(a[0], a[1], b[0], b[1], c[0], c[1], d[0], d[1]);
}

fn field_ground_add(acc: FieldGround, g: FieldGround, w: f32) -> FieldGround {
    return FieldGround(acc.grass_dry + g.grass_dry * w, acc.grass_lush + g.grass_lush * w, acc.moor + g.moor * w, acc.soil + g.soil * w,
        acc.gravel + g.gravel * w, acc.rock + g.rock * w, acc.snow + g.snow * w, acc.reserved + g.reserved * w);
}

// Ground colours per region (procedural_terrain.rs region_ground,
// regions.rs surface_words): material `base` holds the grid (origin, cell,
// nodes across, kinds), then each kind's GroundStyle (4 materials), then
// the nodes two to a material, each four slots of id * 256 + weight. The
// pixel mixes the kinds of its four surrounding nodes, as the terrain's
// shape does (regions.rs style_at), each kind read once.
fn region_ground(p: vec2<f32>, base: u32) -> FieldGround {
    let h = field_material_pair(material(base));
    let sx = u32(h[0].w);
    let sz = u32(h[1].x);
    let kinds = u32(h[1].y);
    let fx = clamp((p.x - h[0].x) / h[0].z, 0.0, f32(sx - 1u));
    let fz = clamp((p.y - h[0].y) / h[0].z, 0.0, f32(sz - 1u));
    let i0 = min(u32(floor(fx)), max(sx, 2u) - 2u);
    let j0 = min(u32(floor(fz)), max(sz, 2u) - 2u);
    let i1 = min(i0 + 1u, sx - 1u);
    let j1 = min(j0 + 1u, sz - 1u);
    let tx = fx - f32(i0);
    let tz = fz - f32(j0);
    let nodes = base + 1u + kinds * 4u;
    var at = array<u32, 4>(j0 * sx + i0, j0 * sx + i1, j1 * sx + i0, j1 * sx + i1);
    var f = array<f32, 4>((1.0 - tx) * (1.0 - tz), tx * (1.0 - tz), (1.0 - tx) * tz, tx * tz);
    var ids: array<u32, 16>;
    var ws: array<f32, 16>;
    var count = 0u;
    var sum = 0.0;
    for (var c = 0u; c < 4u; c++) {
        var pair = field_material_pair(material(nodes + at[c] / 2u));
        let slots = pair[at[c] % 2u];
        for (var k = 0u; k < 4u; k++) {
            let word = u32(slots[k]);
            let w = f32(word & 255u) / 255.0 * f[c];
            if w <= 0.0 { continue; }
            let id = word >> 8u;
            var found = false;
            for (var e = 0u; e < count; e++) {
                if ids[e] == id { ws[e] += w; found = true; }
            }
            if !found { ids[count] = id; ws[count] = w; count++; }
            sum += w;
        }
    }
    var g = FieldGround(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    for (var e = 0u; e < count; e++) {
        g = field_ground_add(g, field_ground_at(base + 1u + min(ids[e], kinds - 1u) * 4u), ws[e] / sum);
    }
    return g;
}

// The style block's GroundStyle, after its ForestStyle and far forest
// params; per region when its reserved.x points at region colours.
fn field_ground(s: SurfaceIn) -> FieldGround {
    if s.scale >= 0.0 { return FIELD_GROUND_DEFAULT; }
    let g = field_ground_at(u32(-s.scale - 0.5) + 3u);
    if FEATURE_FIELD_REGIONS && g.reserved.x >= 0.5 { return region_ground(s.p.xz, u32(g.reserved.x - 0.5)); }
    return g;
}

// Grass proxy (style block material 7, procedural_terrain.rs grass_proxy):
// tint.y the drawn grass radius round the camera (0: off), roughness,
// scale, metal the colour the blades multiply the ground by. Fades in over
// the outer 30 % of the disc, where the cells thin out, on ground where
// grass_cells would plant them (rock, scree, water, snow excluded).
fn grass_proxy_hash(q: vec2<i32>) -> f32 {
    var h = (u32(q.x) * 0x8da6b343u) ^ (u32(q.y) * 0xd8163841u);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return f32((h ^ (h >> 15u)) & 0xffffu) / 65535.0;
}
struct FieldGrass { albedo: vec3<f32>, normal: vec3<f32>, cover: f32 };

// A streamed meadow uses tint.z for its patch threshold control, roughness
// for fade start and scale/metal for the live blade density/size. Continue
// the same material beyond the grid, where no ground samples are resident.
fn field_meadow(ground: FieldGrass, s: SurfaceIn, f: FieldAttr, m: Material, d: f32, footprint: f32) -> FieldGrass {
    let suitable = smoothstep(0.72, 0.8, f.up) * (1.0 - smoothstep(0.3, 0.42, f.rock))
        * (1.0 - smoothstep(0.35, 0.5, f.scree)) * (1.0 - smoothstep(0.0, 0.01, f.water))
        * (1.0 - smoothstep(0.15, 0.3, f.snow));
    if suitable <= 0.0 { return ground; }

    let xz = s.p.xz;
    let seed = u32(s.metal + 0.5);
    // procedural_terrain::meadow_threshold, softened over the metre grid's
    // support. Average the field at distance instead of aliasing its edges.
    let swath = fs_noised(xz / 8.0, seed + 31u).x * (1.0 - smoothstep(2.0, 8.0, footprint));
    let clump = fs_noised(xz / 2.5, seed + 52u).x * (1.0 - smoothstep(0.6, 2.5, footprint));
    let threshold = clamp(0.42 + 0.52 * swath + 0.26 * clump, 0.0, 0.99);
    let width = mix(0.12, 0.32, smoothstep(0.5, 6.0, footprint));
    let habitat = smoothstep(threshold - width, threshold + width, m.tint.z);
    // Distance includes height, as in meadow_source_vertex. Even through
    // gaps in the blades the local turf keeps the same pigment.
    let fade = smoothstep(m.roughness, m.tint.y, d);
    // Thin patches still have short turf between tall clumps. Without
    // this base their smooth soil catches isolated bright sun reflections.
    let turf = mix(0.72 * m.tint.z, 1.0, habitat);
    let cover = suitable * turf * min(1.0, m.scale * m.metal);
    if cover <= 0.0 { return ground; }

    // Clumps and smaller tufts, with the same noise gradient supplying
    // relief. Filter each scale separately, including the normal response.
    // A grazing pixel still resolves detail across its short axis. Limit
    // anisotropy so a long footprint at the horizon cannot strobe.
    let fw = max(0.45 * footprint, sqrt(length(s.dx) * length(s.dy)));
    var relief = vec3<f32>(0.0);
    if fw < 0.45 {
        relief = fs_noised(xz / 0.48, seed + 81u) * (0.72 * (1.0 - smoothstep(0.10, 0.45, fw)));
        if fw < 0.12 {
            relief += fs_noised(xz / 0.12, seed + 83u) * (1.0 - smoothstep(0.025, 0.12, fw));
        }
    }
    // Use the blade pigment itself. Multiplying the soil texture by it
    // gave dry tufts a second green tint just outside the blade radius.
    // At ground level the upright strokes take over from this horizontal
    // clump texture. Otherwise both layers form a crosshatch.
    relief *= 1.0 - 0.65 * fade * (1.0 - smoothstep(0.08, 0.33, abs(dot(s.n, s.dir))));
    let blade = field_albedo(m.layer);
    // A pixel starts to average different tints as individual blades
    // disappear. Preserve the larger swaths until those too are subpixel.
    var colour = vec3<f32>(1.23, 1.02, 1.21);
    if fw < 2.5 {
        let local = meadow_patch_tint(xz, seed, 0.5);
        let detail = 1.0 - 0.48 * smoothstep(0.0, 0.12, fw);
        colour = mix(colour, local, detail * (1.0 - smoothstep(0.7, 2.5, fw)));
    }
    let contrast = clamp(1.0 + relief.x * 0.85, 0.4, 1.7);
    let basal = 1.0 - 0.22 * habitat * (1.0 - fade);
    let albedo = blade * colour * contrast * basal;
    // At grazing angles more of the visible blade sides face the viewer.
    // Break up the coherent sky/sun reflection of the level substrate.
    let slope = clamp(relief.yz, vec2<f32>(-1.6), vec2<f32>(1.6));
    let normal = normalize(ground.normal - vec3<f32>(slope.x, 0.0, slope.y) * 0.13 - s.dir * 0.07);
    return FieldGrass(mix(ground.albedo, albedo, cover), normalize(mix(ground.normal, normal, cover)), cover);
}

// Looking along the ground, upright blade groups remain narrow across
// the view even when the terrain texture is strongly foreshortened.
// Each tuft carries a short row of random light/dark blade groups.
// Project across its own centre so neighbouring groups have different
// spacing and lean without a pattern following the camera.
fn meadow_fibres(s: SurfaceIn, seed: u32, across: vec2<f32>, streamed: bool) -> f32 {
    let dir = s.dir.xz;
    // Keep a tuft shorter than its row of 32 blade groups, even at
    // 25 groups per metre. Longer rows repeat as parallel stripes
    // across hillsides. Keep the centres fixed as the camera moves.
    let span = select(0.48, 0.62, streamed);
    let lean = select(0.18, 0.26 * clamp(abs(dot(s.n, s.dir)), 0.025, 0.30), streamed);
    let p = s.p.xz / span;
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    var value = 0.0;
    var power = 0.0;
    for (var i = 0; i < 4; i++) {
        let corner = vec2<i32>(i & 1, i >> 1);
        let q = f - vec2<f32>(corner);
        let h = fs_grad(cell.x + corner.x, cell.y + corner.y, seed);
        let axis = (across + lean * h.x * dir) * (select(18.0, 20.0, streamed) + 5.0 * h.y);
        let rate = max(abs(dot(axis, s.dx.xz)), abs(dot(axis, s.dy.xz)));
        let window = max(1.0 - dot(q, q), 0.0);
        // One bit per group. Interpolate the nearest two, filtering
        // out the whole row once a pixel spans one group.
        let row = fs_hash(cell.x + corner.x, cell.y + corner.y, seed + 1u);
        let index = 15.0 + dot(axis, q * span) + h.x;
        let bit = u32(i32(floor(index))) & 31u;
        // Wrap at the word boundary. Emphasise changes between
        // adjacent groups so long runs of equal bits do not form bars.
        let bits = (row >> bit) | (row << ((32u - bit) & 31u));
        let a = f32(bits & 1u);
        let b = f32((bits >> 1u) & 1u);
        let c = f32((bits >> 2u) & 1u);
        let brightness = mix(a, b, fract(index));
        let edge = brightness - mix(b, c, fract(index));
        let stroke = brightness - 0.5 + select(0.0, 0.30 * edge, streamed);
        let weight = window * window;
        value += weight * stroke * (1.0 - smoothstep(0.38, 1.0, rate));
        power += weight * weight;
    }
    // Four independent rows blend at cell centres. Equalise their RMS
    // contrast across the grid before the footprint filter fades them.
    return value * select(1.0, 0.7 * inverseSqrt(max(power, 0.01)), streamed);
}

// Full-resolution shading after reconstructing the coarse terrain. The
// height variation of neighbouring tufts hides the direct sun in the gaps.
// Keep the field in metres and let each band fall back to its mean as the
// pixel footprint grows, including on shallow views along the slope.
fn meadow_relief(s: SurfaceIn, cover: f32, fw: f32) -> vec2<f32> {
    let seed = u32(s.metal + 0.5);
    let p = s.p.xz;
    let m = material(u32(-s.scale - 0.5) + 7u);
    let fade = smoothstep(m.roughness, m.tint.y, distance(s.p, view.cam.xyz));
    let sun = light.sun_dir.xyz;
    let clump = fs_noised(p / 1.35, seed + 96u);
    let band = 1.0 - smoothstep(0.28, 1.25, fw);
    var height = clump.x * (0.54 * band);
    var slope = clump.yz * (0.16 * band);
    var shade = 0.0;
    if fw < 0.48 {
        // Use the same height field as the material normal. Compare the
        // rise 20 cm along a light ray with its clearance above this slope.
        let tuft = fs_noised(p / 0.48, seed + 81u);
        let next = fs_noised((p + 0.20 * sun.xz) / 0.48, seed + 81u);
        let fine = 1.0 - smoothstep(0.09, 0.48, fw);
        let clearance = 0.20 * max(dot(s.n, sun), 0.0) / max(s.n.y, 0.5);
        let rise = 0.36 * (next.x - tuft.x);
        shade = 0.72 * smoothstep(-0.035, 0.085, rise - clearance) * fine;
        height += tuft.x * (0.38 * fine);
        slope += tuft.yz * (0.25 * fine);
    }
    var grain = 0.0;
    if fw < 0.25 {
        let tips = fs_noised(p / 0.17, seed + 97u);
        let fine = 1.0 - smoothstep(0.05, 0.25, fw);
        grain = tips.x * 0.82 * fine;
        height += tips.x * (0.34 * fine);
        slope += tips.yz * (0.16 * fine);
    }
    let side = 1.0 - smoothstep(0.18, 0.72, abs(dot(s.n, s.dir)));
    let streamed = m.tint.z > 0.0;
    let across = vec2<f32>(s.dir.z, -s.dir.x) / max(length(s.dir.xz), 0.01);
    let cross_width = max(abs(dot(across, s.dx.xz)), abs(dot(across, s.dy.xz)));
    let resolved = (1.0 - smoothstep(0.028, 0.075, cross_width)) * (1.0 - smoothstep(0.40, 0.90, fw));
    let fibres = side * fade * select(1.0 - smoothstep(0.10, 0.32, fw), resolved, streamed);
    if fibres > 0.0 {
        let upright = select(0.0, fibres, streamed);
        grain *= 1.0 - 0.45 * upright;
        slope *= 1.0 - 0.45 * upright;
        grain += select(0.58, 0.60, streamed) * fibres * meadow_fibres(s, seed + 98u, across, streamed);
    }
    // The stand's pigment already includes average occlusion. Preserve
    // bright sides as well as dark gaps, leaving diffuse sky independent
    // of the direction of sunlight.
    let response = clamp(1.0 - dot(slope, sun.xz), 0.38, 1.58);
    let direct = response * (1.0 - shade * light.sun_color.w);
    // Recipe grass has no opaque voxel caster. Keep soft tuft occlusion
    // between the actual blades too, attenuating only direct sunlight.
    let strength = select(fade, mix(0.65, 1.0, fade), m.tint.z < 0.0) * mix(0.68, 1.0, side);
    return vec2<f32>(1.0 + cover * clamp(grain + strength * height, -0.65, 0.80),
        mix(1.0, direct, cover * strength));
}

// Recipe blades have one pigment per season. Keep the same turf throughout
// the camera fade, including between blades and across the stream boundary.
fn field_grass_cells(ground: FieldGrass, s: SurfaceIn, f: FieldAttr, m: Material, footprint: f32) -> FieldGrass {
    let seed = u32(s.metal + 0.5);
    // GrassCells::roots samples this field at 1.5 m intervals. Soften its
    // boundary over a cell, widening the filter as the footprint grows.
    let swath = fs_noised(s.p.xz / 40.0, seed + 31u).x;
    let threshold = 0.5 + 0.8 * swath * (1.0 - smoothstep(10.0, 40.0, footprint));
    let width = clamp(0.04 * footprint, 0.06, 0.28);
    let cover = smoothstep(threshold - width, threshold + width, -m.tint.z)
        * (1.0 - smoothstep(0.2, 0.6, f.rock)) * (1.0 - smoothstep(0.65, 0.8, f.scree))
        * (1.0 - smoothstep(0.0, 0.02, f.water)) * (1.0 - smoothstep(0.15, 0.45, f.snow));
    if cover <= 0.0 { return ground; }
    // Retain some variation from the soil and reduce the exposed light
    // at blade roots. The upper canopy replaces their mean as they fade.
    let fade = smoothstep(m.roughness, m.tint.y, distance(s.p, view.cam.xyz));
    let blade = field_albedo(m.layer);
    // Low angles show the darker sides of upright blades.
    let side = 1.0 - smoothstep(0.08, 0.62, abs(dot(s.n, s.dir)));
    // At low angles toward the sun the visible light passes through
    // blades, just as in thin_foliage_lighting. Use the same second
    // pigment absorption on the unresolved canopy, including dry grass.
    let through = side * smoothstep(0.15, 0.88, dot(s.dir, light.sun_dir.xyz));
    let transmitted = blade * blade / max(max(blade.r, blade.g), max(blade.b, 1e-4));
    let pigment = mix(mix(blade, ground.albedo, mix(0.22, 0.11, side)), transmitted, through);
    let turf = pigment * (0.48 + 0.21 * fade - swath * 0.22) * (1.0 - 0.18 * side);
    return FieldGrass(mix(ground.albedo, turf, cover), ground.normal, cover);
}

fn grass_proxy(canopy: MeadowCanopy, s: SurfaceIn, f: FieldAttr, meadow_w: f32, footprint: f32) -> FieldGrass {
    let ground = FieldGrass(canopy.albedo, canopy.normal, 0.0);
    if s.scale >= 0.0 { return ground; }
    let m = material(u32(-s.scale - 0.5) + 7u);
    let radius = m.tint.y;
    if radius <= 0.0 { return ground; }
    if m.tint.z < 0.0 { return field_grass_cells(ground, s, f, m, footprint); }
    if m.tint.z > 0.0 { return field_meadow(ground, s, f, m, distance(s.p, view.cam.xyz), footprint); }
    let d = distance(s.p.xz, view.cam.xz);
    let c = canopy.albedo;
    // Only past the blades: the tint darkens (it is the blades' mean, lit
    // darker than bare ground), and inside the disc it made the ground
    // between them near black (Joep playtest 5).
    let w = smoothstep(0.7 * radius, radius, d) * meadow_w
        * (1.0 - smoothstep(0.3, 0.8, f.rock)) * (1.0 - smoothstep(0.6, 0.8, f.scree))
        * (1.0 - smoothstep(0.0, 0.02, f.water)) * (1.0 - smoothstep(0.15, 0.45, f.snow));
    // The blades read speckled down to a pixel, a flat tint smooth: tufts
    // of light and dark 0.3 m across, fading out as a pixel covers several
    // (Mancave: the edge is now a texture jump more than a colour one).
    let tuft = grass_proxy_hash(vec2<i32>(floor(s.p.xz / 0.3)));
    let speckle = 1.0 + 0.5 * (tuft - 0.5) * clamp(1.0 - footprint / 0.6, 0.0, 1.0);
    return FieldGrass(mix(c, c * vec3<f32>(m.roughness, m.scale, m.metal) * speckle, w), canopy.normal, 0.0);
}

// Ditches drawn into the pixels: the terrain's ditch amount (style block
// material 7, procedural_terrain.rs reserve) on flat ground, and the
// distance (metres) to the nearest ditch line on terrain_field's grid.
fn field_ditch(xz: vec2<f32>, s: SurfaceIn, up: f32) -> vec2<f32> {
    if s.scale >= 0.0 { return vec2<f32>(0.0, 1000.0); }
    let amount = material(u32(-s.scale - 0.5) + 7u).tint.x * smoothstep(0.97, 0.995, up);
    if amount <= 0.0 { return vec2<f32>(0.0, 1000.0); }
    let a = f32(u32(s.metal + 0.5) % 97u) * 0.0647;
    let u = xz.x * cos(a) + xz.y * sin(a);
    let v = xz.y * cos(a) - xz.x * sin(a);
    let across = abs((u / 60.0 + 0.5) - floor(u / 60.0 + 0.5) - 0.5) * 60.0;
    let along = abs((v / 400.0 + 0.5) - floor(v / 400.0 + 0.5) - 0.5) * 400.0;
    return vec2<f32>(amount, min(across, along));
}

// Share of a pixel `fw` metres wide at distance `d` from a line that a
// strip |d| < w covers.
fn field_strip(d: f32, w: f32, fw: f32) -> f32 {
    let h = 0.5 * max(fw, 1e-3);
    return (clamp(d + h, -w, w) - clamp(d - h, -w, w)) / (2.0 * h);
}

// Roads drawn into the pixels (procedural_terrain.rs road_surface,
// world_constraints.rs surface_words): data materials holding f32 words; the
// style block's far forest params' metal points at them (first + 1).
fn road_word(base: u32, i: u32) -> f32 {
    let m = material(base + i / 8u);
    switch i % 8u {
        case 0u: { return m.tint.x; }
        case 1u: { return m.tint.y; }
        case 2u: { return m.tint.z; }
        case 3u: { return bitcast<f32>(m.layer); }
        case 4u: { return m.roughness; }
        case 5u: { return bitcast<f32>(m.flags); }
        case 6u: { return m.scale; }
        default: { return m.metal; }
    }
}

// The nearest road to a pixel: edge = metres past its edge (negative on
// it), u = across it, -1..1 edge to edge (right of travel positive).
struct RoadPixel { found: bool, edge: f32, u: f32, half: f32, along: f32 };
fn road_at(xz: vec2<f32>, scale: f32) -> RoadPixel {
    var r = RoadPixel(false, 1e9, 0.0, 1.0, 0.0);
    if !FEATURE_FIELD_ROADS || scale >= 0.0 { return r; }
    let ptr = material(u32(-scale - 0.5) + 2u).metal;
    if ptr < 0.5 { return r; }
    let base = u32(ptr - 0.5);
    let cell = road_word(base, 2u);
    let fi = floor((xz.x - road_word(base, 0u)) / cell);
    let fj = floor((xz.y - road_word(base, 1u)) / cell);
    let sx = road_word(base, 3u);
    if fi < 0.0 || fj < 0.0 || fi >= sx || fj >= road_word(base, 4u) { return r; }
    let c = u32(fj * sx + fi);
    let cells = u32(road_word(base, 5u));
    let items = u32(road_word(base, 6u));
    let first = u32(road_word(base, cells + c));
    let end = u32(road_word(base, cells + c + 1u));
    var best = 1e9;
    for (var k = first; k < end; k++) {
        let g = 8u + u32(road_word(base, items + k)) * 8u;
        let a = vec2<f32>(road_word(base, g), road_word(base, g + 1u));
        let ab = vec2<f32>(road_word(base, g + 2u), road_word(base, g + 3u)) - a;
        let t = clamp(dot(xz - a, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
        let d = distance(a + ab * t, xz);
        let half = mix(road_word(base, g + 4u), road_word(base, g + 5u), t);
        if d - half < best {
            best = d - half;
            let cross = ab.x * (xz.y - a.y) - ab.y * (xz.x - a.x);
            r = RoadPixel(true, d - half, select(d, -d, cross > 0.0) / half, half, mix(road_word(base, g + 6u), road_word(base, g + 7u), t));
        }
    }
    return r;
}

// How much of a bump map that repeats every `scale` metres a pixel of `fw`
// metres still resolves. Its mip levels average to flat ground there anyway:
// from a quarter of the repeat on the map isn't sampled.
fn bump_share(fw: f32, scale: f32) -> f32 {
    return 1.0 - smoothstep(0.12, 0.25, fw / scale);
}
fn ground_bump(l: i32, uv: vec2<f32>, scale: f32, mapping: TerrainMapping, fw: f32) -> vec2<f32> {
    let share = bump_share(fw, scale);
    if share <= 0.0 { return vec2<f32>(0.0); }
    return terrain_layer_normal(l, uv, scale, mapping) * share;
}

// A ground layer mapped from above smears down a steep face, such as the cut
// round a levelled plot: there it blends to triplanar. Gentle ground pays nothing.
fn steep_layer(l: i32, p: vec3<f32>, n: vec3<f32>, scale: f32, mapping: TerrainMapping) -> vec3<f32> {
    let steep = smoothstep(0.7, 0.45, n.y);
    var flat_map = vec3<f32>(0.0);
    if steep < 1.0 { flat_map = terrain_layer(l, p.xz, scale, mapping); }
    if steep <= 0.0 { return flat_map; }
    var tw = abs(n);
    tw = tw * tw * tw * tw;
    tw = few_planes(tw);
    let rot = mat2x2<f32>(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0));
    return mix(flat_map, triplanar(l, p, tw, scale, rot, 0.0), steep);
}

// A broken bedding plane in world space. Project its gradient into
// the rock face to light both lips of a dark seam.
fn stone_bedding(p: vec3<f32>, n: vec3<f32>, seed: u32, footprint: f32) -> vec4<f32> {
    let along = vec3<f32>(0.43, 0.0, 0.27);
    let across = vec3<f32>(-0.31, 1.65, 0.48);
    let q = vec2<f32>(dot(p, along), dot(p, across));
    let seam = fs_noised(q, seed + 110u);
    let gradient = along * seam.y + across * seam.z;
    let tangent = gradient - n * dot(gradient, n);
    let width = max(length(tangent), 0.18);
    let dist = abs(seam.x) / width;
    let fine = 1.0 - smoothstep(0.02, 0.16, footprint);
    let gap = (1.0 - smoothstep(0.002, 0.026 + 0.5 * footprint, dist)) * fine;
    let bevel = (1.0 - smoothstep(0.0, 0.065, dist)) * fine * sign(seam.x);
    return vec4<f32>(tangent * (0.32 * bevel / width), gap);
}

// A dipping bed cut by a second set of joints. Both projections use
// elevation so even a vertical wall has relief. Fade the two scales with
// the pixel footprint before a crack becomes narrower than a pixel.
fn cliff_relief(p: vec3<f32>, n: vec3<f32>, seed: u32, fw: f32) -> vec4<f32> {
    let u = vec3<f32>(0.62, 0.0, 0.78);
    let v = vec3<f32>(-0.78, 0.0, 0.62);
    let dip = vec3<f32>(0.14, 1.0, -0.19);
    // Bend the bedding across the wall. Oblique fractures interrupt
    // long horizontal runs even on faces parallel to one of the axes.
    let a = u + vec3<f32>(0.0, 0.41, 0.0);
    let b = v - vec3<f32>(0.0, 0.23, 0.0);
    let bend = fs_noised(vec2<f32>(dot(p, a), dot(p, b)) / 28.0, seed + 113u);
    let level = dot(p, dip) + 10.0 * bend.x;
    let grad = dip + (10.0 / 28.0) * (a * bend.y + b * bend.z);
    let bed = fs_noised(vec2<f32>(dot(p, u) / 58.0, level / 17.0), seed + 111u);
    let joint = fs_noised(vec2<f32>(dot(p, b) / 17.0, level / 32.0), seed + 112u);
    let slope = (0.29 * bed.y * u + bed.z * grad) * clamp(6.0 * bed.x, -1.0, 1.0)
        + (joint.y * b + 0.53 * joint.z * grad) * clamp(6.0 * joint.x, -1.0, 1.0);
    let gap = 1.0 - smoothstep(0.0, 0.16, min(abs(bed.x), abs(joint.x)));
    let strength = 1.0 - smoothstep(1.0, 6.0, fw);
    return vec4<f32>(0.31 * (slope - n * dot(n, slope)), 0.95 * gap - 0.32) * strength;
}

// The site slope precedes the final valley cut and ridge folds.
// Use the interpolated mesh normal to expose the resulting walls,
// including the ones below the snow line.
fn field_site(s: SurfaceIn) -> FieldAttr {
    var f = field_attr(s);
    let up = abs(s.n.y);
    let face = 1.0 - smoothstep(0.32, 0.70, up);
    f.up = mix(f.up, min(f.up, up), face);
    f.rock = max(f.rock, face);
    return f;
}

// Set: field_surface leaves the painted forest to forest_over.
var<private> field_bare: bool = false;
// The painted forest per pixel over bare ground from the 2x2 coarse material.
// `shade` is forest_shade, from there too. Reads and writes field_sun,
// field_grass and field_crown as field_surface.
fn forest_over(s: SurfaceIn, ground: SurfaceOut, shade: vec3<f32>) -> SurfaceOut {
    let f = field_site(s);
    let snow_line = field_ground(s).reserved.z;
    let stand = forest_ground(s, f, max(length(s.dx), length(s.dy)), snow_line).x;
    let ground_sun = field_sun;
    field_sun = 1.0;
    let tint = max(s.tint, vec3<f32>(1e-3));
    let forest = far_forest(ground.albedo / tint, ground.normal, s.n, s, f, sqrt(length(s.dx) * length(s.dy)), snow_line, stand, shade);
    field_sun *= mix(ground_sun, 1.0, forest.cover);
    field_grass *= 1.0 - forest.cover;
    field_crown = forest.cover;
    return SurfaceOut(forest.albedo * tint, forest.normal, mix(ground.rough, 0.95, forest.cover), ground.metal, ground.emission);
}

// far_forest_sun for the 2x2 coarse material.
fn forest_shade(s: SurfaceIn) -> vec3<f32> {
    let f = field_site(s);
    let snow_line = field_ground(s).reserved.z;
    let stand = forest_ground(s, f, max(length(s.dx), length(s.dy)), snow_line).x;
    return far_forest_sun(s, f, sqrt(length(s.dx) * length(s.dy)), snow_line, stand);
}

fn field_surface(s: SurfaceIn, layer: i32) -> SurfaceOut {
    var f = field_site(s);
    let g = field_ground(s);
    let p = s.p;
    let n = s.n;
    let up = abs(n.y);
    let face = 1.0 - smoothstep(0.32, 0.70, up);
    let wuv = p.xz;
    let mapping = terrain_mapping(p);
    // Breakup noise, metres: large patches and small mottling.
    let footprint = max(length(s.dx), length(s.dy));
    let broad = field_fbm(wuv / 37.0 + 4.0, footprint / 37.0);
    let mottle = field_fbm(wuv / 4.3 + 11.0, footprint / 4.3);

    let fw = max(0.35 * footprint, sqrt(length(s.dx) * length(s.dy)));
    // Keep the planting site for the crowns.
    let site = f;
    let relief_line = max(g.reserved.z, 1000.0);
    let high = smoothstep(relief_line - 630.0, relief_line - 225.0, p.y);

    // A cell knows its rock only at its corners, so in the distance the edge
    // of a cliff follows the triangles in wedges. Between a bare corner and a
    // green one the noise decides instead.
    let between = 4.0 * f.rock * (1.0 - f.rock) * smoothstep(0.08, 0.40, fw);
    if between > 0.0 {
        let q = p.xz + p.y * vec2<f32>(0.71, -0.53);
        let ragged = fs_noised(q / 23.0, u32(s.metal + 0.5) + 116u).x * (1.0 - smoothstep(6.0, 12.0, fw))
            + 0.6 * fs_noised(q / 9.0, u32(s.metal + 0.5) + 117u).x * (1.0 - smoothstep(2.2, 4.5, fw));
        f.rock = clamp(f.rock + 1.1 * between * ragged, 0.0, 1.0);
    }

    // Ground cover on gentle soil: grass, with moss and heather on moor.
    // The grass texture is dry; tint it to wet upland pasture, lusher in
    // hollows and near water, paler on dry patches.
    var lush = clamp(0.5 + (broad - 0.5) * 1.2 + 0.4 * f.wet, 0.0, 1.0);
    // Where a forest grows the ground is green, and it dries out away from
    // the stands: the trees and the ground's colour read one field.
    let woods = forest_ground(s, f, footprint, g.reserved.z);
    let stands = woods.x;
    lush = mix(lush, smoothstep(-0.45, 0.15, stands), FOREST_GROUND_LUSH * woods.y);
    // Layers a pixel holds none of are not sampled (moor, soil, gravel):
    // their weights come first.
    // Inside a stand the moor layer is the forest's fallen leaves
    // (GroundStyle::reserved.y), thinner in patches where moss shows.
    let fallen = g.reserved.y * smoothstep(-0.10, 0.15, stands) * woods.y * smoothstep(0.15, 0.45, 0.6 * broad + 0.4 * mottle);
    let m_moor = max(smoothstep(0.25, 0.8, clamp(f.moor + (broad - 0.5) * 0.7 + (mottle - 0.5) * 0.3, 0.0, 1.0)), fallen);
    // Worn soil only on steep banks and the odd bare patch.
    let m_soil = clamp(smoothstep(0.9, 0.75, f.up) * 0.35 + smoothstep(0.7, 0.85, mottle) * 0.25, 0.0, 1.0);
    let road = road_at(p.xz, s.scale);
    let on_road = road.found && road.edge < 4.0;
    // Loose stone fills the gap where the grass roots end at 0.3
    // exposure. Use the same chips to break up the edge of the face.
    let pasture = smoothstep(0.76, 0.97, f.up) * (1.0 - f.snow);
    let rim = pasture * smoothstep(0.12, 0.32, f.rock) * (1.0 - smoothstep(0.36, 0.60, f.rock));
    let m_scree = max(0.78 * rim, smoothstep(0.2, 0.7, f.scree + (mottle - 0.5) * 0.4));
    // Under solid rock or a full layer of loose stone no grass, moor or soil
    // shows. The chips move the rock's edge by at most 0.15 of the rim.
    let solid = smoothstep(0.25, 0.75 - 0.23 * pasture, f.rock - 0.15 * rim + (mottle - 0.5) * 0.35) >= 1.0;
    var c = vec3<f32>(0.0);
    var nn = n;
    var grass_cover = 0.0;
    var soil = vec3<f32>(0.0);
    if on_road || (m_soil > 0.0 && !solid && m_scree < 1.0) { soil = steep_layer(layer + 2, p, n, 3.0, mapping) * g.soil.rgb; }
    if !solid && m_scree < 1.0 {
        // Darker than a lawn: seen from afar a meadow is mostly blade shadow,
        // so the ground matches the grass where the blades fade out.
        var grass = steep_layer(layer, p, n, 2.6, mapping) * mix(g.grass_dry.rgb, g.grass_lush.rgb, lush);
        let litter = smoothstep(-0.10, 0.15, stands) * FOREST_FLOOR_DARK * woods.y;
        grass = mix(grass, grass * vec3<f32>(0.32, 0.27, 0.3), litter);
        // Moor: dark olive heather and bracken with grass between.
        var moor = grass;
        var nt = vec2<f32>(0.0);
        if m_moor < 1.0 { nt = ground_bump(layer, wuv, 2.6, mapping, fw); }
        if m_moor > 0.0 {
            moor = mix(terrain_layer(layer + 1, wuv, 3.2, mapping) * g.moor.rgb, grass * g.moor.w, g.grass_dry.w);
            nt = mix(nt, ground_bump(layer + 1, wuv, 3.2, mapping, fw), m_moor);
        }
        c = mix(grass, moor, m_moor);
        c = mix(c, soil, m_soil);
        if m_soil > 0.0 { nt = mix(nt, ground_bump(layer + 2, wuv, 3.0, mapping, fw), m_soil); }
        // The bump map is mapped from above too: it streaks a steep face the same way.
        nn = perturb_xz(n, nt * smoothstep(0.45, 0.7, n.y));
        c *= 0.82 + 0.3 * broad;

        // Past the meadow's blades the ground reads as a grass canopy.
        let meadow_w = (1.0 - m_soil) * (1.0 - 0.5 * m_moor) * smoothstep(0.75, 0.9, f.up);
        let canopy = meadow_canopy(c, nn, n, s.dir, wuv, footprint, s.time, u32(s.metal + 0.5), meadow_w);
        let proxy = grass_proxy(canopy, s, f, meadow_w, footprint);
        // Keep broad patches of darker and lighter pasture once the blade
        // colours average out. Both noise fields filter to a mean of 0.5.
        let patches = 0.60 * (broad - 0.5) + 0.36 * (mottle - 0.5);
        c = proxy.albedo * (1.0 + proxy.cover * smoothstep(0.25, 1.5, fw) * patches);
        nn = proxy.normal;
        grass_cover = proxy.cover;
    }
    var chips = 0.0;
    // Mountain stone is grey limestone and gneiss: the textures are warm, so
    // most of their colour goes.
    if m_scree > 0.0 && !solid {
        let gravel0 = steep_layer(layer + 4, p, n, 1.8, mapping);
        let gravel = mix(vec3<f32>(dot(gravel0, vec3<f32>(0.3, 0.59, 0.11))), gravel0, g.gravel.w) * g.gravel.rgb;
        chips = rim * clamp(1.6 * (gravel0.g - 0.16), -0.15, 0.15);
        c = mix(c, gravel * (1.0 - 0.40 * rim), m_scree);
        nn = normalize(mix(nn, perturb_xz(n, ground_bump(layer + 4, wuv, 1.8, mapping, fw)), m_scree));
    }

    // Bedrock: triplanar, mossy where it faces up.
    let m_rock = smoothstep(0.25, 0.75 - 0.23 * pasture, f.rock + chips + (mottle - 0.5) * 0.35);
    if m_rock > 0.0 {
        var tw = abs(n);
        tw = tw * tw * tw * tw;
        tw = few_planes(tw);
        let rot = mat2x2<f32>(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0));
        // Hex tiling: every few metres a new random turn, so no repeat shows.
        let bare0 = hex_triplanar(layer + 3, p, tw, 7.0);
        let stone_luma = dot(bare0, vec3<f32>(0.3, 0.59, 0.11));
        let bare = mix(vec3<f32>(stone_luma), bare0, g.rock.w) * g.rock.rgb * (0.85 + 0.3 * broad);
        // Broad blocks still catch the sun after the narrow seams and
        // normal map have filtered away. The same tilted fracture splits
        // the colour and the normal, with less light in its recesses.
        let blocks = pasture * (1.0 - smoothstep(0.52, 2.25, fw));
        var relief = vec3<f32>(0.0);
        var cleft = 0.0;
        if blocks > 0.0 {
            let slab = fs_noised((p.xz + p.y * vec2<f32>(0.34, -0.21)) / 4.8, u32(s.metal + 0.5) + 108u);
            let grad = vec3<f32>(slab.y, 0.34 * slab.y - 0.21 * slab.z, slab.z);
            let bank = clamp(slab.x * 9.0, -1.0, 1.0);
            relief = (grad - n * dot(grad, n)) * (0.50 * bank * blocks);
            cleft = (1.0 - smoothstep(0.0, 0.18, abs(slab.x))) * blocks;
        }
        let cliff = 1.0 - smoothstep(0.58, 0.90, f.up);
        if cliff > 0.0 && fw < 6.0 {
            let ledges = cliff_relief(p, n, u32(s.metal + 0.5), fw) * cliff;
            relief += ledges.xyz;
            cleft += ledges.w;
        }
        // On tall walls the horizontal height field stretches vertically.
        // Keep broad dipping beds in world space above the small ledges.
        let wall = max(high, face) * cliff * smoothstep(0.8, 4.0, fw);
        if wall > 0.0 && fw < 30.0 {
            let beds = cliff_relief(p * 0.2, n, u32(s.metal + 0.5) + 2u, fw * 0.2) * wall;
            relief += beds.xyz;
            cleft += beds.w;
        }
        // Pasture outcrops collect soil and lichen near the buried edge.
        let foot = pasture * (1.0 - smoothstep(0.42, 0.94, f.rock));
        // Use the mineral pattern already present in the scanned stone.
        let mineral = clamp(0.5 + 2.8 * (0.16 - stone_luma), 0.0, 1.0);
        let patina = smoothstep(0.40, 0.75, mineral + 0.35 * (mottle - 0.5) + 0.20 * (foot + cleft));
        let moss = smoothstep(0.55, 0.9, n.y) * (0.5 + 0.5 * f.moor) * smoothstep(0.3, 0.7, broad);
        let m_moss = mix(moss, 0.15 * moss + 0.70 * patina, pasture);
        var seam = vec4<f32>(0.0);
        if footprint < 0.16 { seam = stone_bedding(p, n, u32(s.metal + 0.5), footprint); }
        let stain = mix(vec3<f32>(1.0), vec3<f32>(0.74, 0.78, 0.63), patina * pasture);
        var stone = bare;
        if m_moss > 0.0 { stone = mix(bare, triplanar(layer + 5, p, tw, 3.5, rot, 0.37), m_moss); }
        let rc = stone * stain * (1.0 - 0.24 * pasture - 0.30 * foot)
            * (1.0 - 0.42 * (mineral - 0.5) - 0.32 * seam.w) * (1.0 - 0.36 * cleft);
        // The scan's grain is centimetres wide: gone from a pixel of 20 cm.
        let grain = 1.0 - smoothstep(0.10, 0.20, fw);
        var bare_n = n;
        if grain > 0.0 { bare_n = normalize(mix(n, hex_triplanar_n(layer + 3, p, n, tw, 7.0), grain)); }
        let moss_bump = bump_share(fw, 3.5);
        var moss_n = n;
        if m_moss > 0.0 && moss_bump > 0.0 { moss_n = mix(n, triplanar_n(layer + 5, p, n, tw, 3.5, rot, 0.37), moss_bump); }
        let rn = normalize(mix(bare_n, moss_n, m_moss) - seam.xyz - relief);
        c = mix(c, rc, m_rock);
        nn = normalize(mix(nn, rn, m_rock));
    }

    // A road: compacted gravel with two darker, smoother wheel lines and
    // loose stone between and beside them, a ragged edge, then a shoulder
    // where loose stone thins out into the grass. Exact per pixel, so the
    // edge stays sharp on any mesh detail.
    var road_rough = 0.0;
    var road_cover = 0.0;
    if on_road {
        let fine = field_fbm(wuv * 2.3 + 17.0, footprint * 2.3);
        // The edge wanders half a metre to a metre over 5-15 m, with small
        // raggedness on top.
        // fbm stays near 0.5, so its swing is scaled up to about a metre.
        let wander = clamp((field_fbm(wuv / 9.0 + 41.0, footprint / 9.0) - 0.5) * 5.0, -1.2, 1.2);
        let ragged = wander + (fine - 0.5) * 1.2 + (mottle - 0.5) * 0.5;
        let soft = 0.12 + footprint;
        let m_road = 1.0 - smoothstep(-soft, soft, road.edge + ragged);
        let m_shoulder = (1.0 - smoothstep(0.0, 2.5, road.edge + ragged)) * smoothstep(0.35, 0.6, fine + 0.25 * (1.0 - smoothstep(0.0, 1.0, road.edge + ragged)));
        // Gravel at two scales, so it has grain from a metre to a hand.
        let big = terrain_layer(layer + 4, wuv, 1.3, mapping);
        let small = terrain_layer(layer + 4, wuv + vec2<f32>(0.37, 0.71), 0.45, mapping);
        let stone0 = mix(big, small, 0.5 * (1.0 - smoothstep(0.02, 0.08, footprint)));
        let lum = dot(stone0, vec3<f32>(0.3, 0.59, 0.11));
        // The road takes its colour from the land's soil: brown gravel in
        // the forest, sand-coloured in the desert.
        let land = 0.5 * (g.soil.rgb + g.grass_dry.rgb);
        let soil_tint = land / max(dot(land, vec3<f32>(0.3, 0.59, 0.11)), 1e-3);
        let stone = mix(vec3<f32>(lum), stone0, 0.4) * mix(vec3<f32>(0.5, 0.45, 0.37), 0.5 * soil_tint, 0.8);
        // Two packed wheel lines 1.8 m apart, 0.4 m wide, wandering a
        // little; loose gravel heaped between and outside them.
        let side_m = road.u * road.half + 0.08 * (fine - 0.5) * 2.0;
        let rut_w = 0.45 + footprint;
        let rut = (1.0 - smoothstep(0.1, rut_w, abs(abs(side_m) - 0.9))) * (1.0 - smoothstep(-0.8, 0.0, road.edge));
        let pebble = field_fbm(wuv * 9.0 + 3.0, footprint * 9.0);
        let grit = field_fbm(wuv * 31.0 + 9.0, footprint * 31.0);
        let loose = (1.0 - rut) * (0.6 + 0.4 * smoothstep(0.4, 0.75, pebble));
        var rc = stone * (0.88 + 0.45 * (grit - 0.5) * loose + 0.25 * (pebble - 0.5)) * mix(1.08, 0.82, rut);
        // Single stones a few centimetres across, where a pixel can hold
        // them: lighter and darker pebbles over the loose gravel.
        if footprint < 0.05 {
            let q = wuv / 0.1;
            let cell = floor(q);
            var stones = 0.0;
            var shade = 0.0;
            for (var dy = -1; dy <= 1; dy++) {
                for (var dx = -1; dx <= 1; dx++) {
                    let k = cell + vec2<f32>(f32(dx), f32(dy));
                    let h = field_hash(k + 913.0);
                    if h < 0.45 { continue; }
                    let centre = k + vec2<f32>(field_hash(k + 17.0), field_hash(k + 53.0));
                    let r = 0.25 + 0.35 * field_hash(k + 101.0);
                    let d = length(q - centre) / r;
                    let m = 1.0 - smoothstep(0.7, 1.0, d);
                    if m > stones { stones = m; shade = field_hash(k + 211.0); }
                }
            }
            let near = 1.0 - smoothstep(0.025, 0.05, footprint);
            rc = mix(rc, stone * (0.45 + 1.1 * shade), stones * loose * near * 0.9);
        }
        // Worn soil where the edge meets the grass.
        let worn = (1.0 - smoothstep(0.0, 0.9, abs(road.edge + 0.1 + ragged))) * 0.5;
        c = mix(c, soil * 0.8, worn * (1.0 - m_road));
        c = mix(c, stone * (0.95 + 0.3 * (pebble - 0.5)), m_shoulder * (1.0 - m_road) * 0.8);
        // A little of the land's own colour: dust from the verges.
        rc = mix(rc, c * 0.85, 0.2);
        c = mix(c, rc, m_road);
        let rn = perturb_xz(n, mix(terrain_layer_normal(layer + 4, wuv, 1.3, mapping), terrain_layer_normal(layer + 4, wuv + vec2<f32>(0.37, 0.71), 0.45, mapping), 0.5) * (1.0 - 0.75 * rut));
        nn = normalize(mix(nn, rn, max(m_road, m_shoulder * 0.6)));
        road_rough = mix(0.95, 0.7, rut);
        road_cover = m_road;
    }

    // Roughness finer than the mesh, from the terrain function itself (the
    // material's metal carries the seed: terrain is never metal).
    let detail = field_detail_relief(p, u32(s.metal + 0.5), fw, f, road_cover, high);
    // Suppress streaking from a top-down height field on vertical faces.
    let planar = smoothstep(0.12, 0.68, f.up) * (1.0 - face);
    nn = normalize(nn + vec3<f32>(-detail.x, 0.0, -detail.y) * planar);
    // Sheltered hollows stay darker even on the side away from the sun.
    c *= 1.0 + detail.z * planar;

    // Damp ground darkens near water.
    c *= 1.0 - g.soil.w * f.wet * (1.0 - m_rock * 0.5);
    var rough = mix(0.95, 0.55, f.wet * 0.6);
    if water_optics_on() {
        // Water-darkened stone and deposits break up pale gravel bars.
        let damp = smoothstep(0.55, 1.0, f.wet) * max(m_rock, f.scree);
        c *= 1.0 - damp * (0.50 - 0.36 * (mottle - 0.5));
        rough = mix(rough, 0.46, damp);
    }
    // Unresolved blade orientations broaden the specular lobe even on wet soil.
    let grass_share = grass_cover * (1.0 - m_rock) * (1.0 - m_scree);
    rough = mix(rough, 0.99, grass_share);
    rough = mix(rough, road_rough, road_cover);

    // Snow over everything but water: bright, fairly smooth, thinning into
    // patches at its edge.
    var m_snow = smoothstep(0.3, 0.7, f.snow + (mottle - 0.5) * 0.5 + (broad - 0.5) * 0.3);
    // Seasonal snow (biome.rs Environment, GroundStyle snow.w) on open
    // ground: thinning on slopes and in patches as the cover falls.
    if g.snow.w > 0.0 {
        let cover = g.snow.w * smoothstep(0.6, 0.85, f.up) * (1.0 - f.water * 4.0);
        m_snow = max(m_snow, smoothstep(0.3, 0.7, cover + (mottle - 0.5) * 0.4 + (broad - 0.5) * 0.3));
    }
    m_snow *= smoothstep(0.12, 0.46, up);
    if m_snow > 0.0 {
        let snow_tone = 0.93 + 0.1 * mottle + high * detail.z * planar * 0.7;
        c = mix(c, g.snow.rgb * snow_tone, m_snow);
        nn = normalize(mix(nn, n, m_snow * (0.8 - 0.45 * high)));
        rough = mix(rough, 0.6, m_snow);
    }

    // Water: a dark, smooth, level surface, clearer where shallow. Water
    // thinner than the mesh comes as a film of WATER_FILM metres times its
    // share of the ground (terrain_field.rs Sample::film): the cover is
    // linear in depth up to there, so a far ditch keeps its share of water
    // as its strip widens to the cell.
    // Near a ditch the vertices' water (its film widened to the mesh cell,
    // or the carved bed's edge along triangle edges) gives way to the
    // ditch's own line, sharp and antialiased at any distance. The band is
    // as wide as the film can spread on the coarsest cell for this pixel
    // size (procedural_terrain::Settings::cell_pixels).
    // Its colour must not depend on the mesh either: a film is water spread
    // thin over the cell, not shallow water, so it takes the depth of the
    // bed it stands for (half the darkening, as a stream's or a ditch's
    // average). Carved beds darken further with their real depth.
    var w = min(f.water / WATER_FILM, 1.0);
    var depth = max(clamp(f.water / 0.8, 0.0, 1.0), 0.5 * w);
    let ditch = field_ditch(p.xz, s, f.up);
    if ditch.x > 0.0 {
        let cell = 24.0 * footprint;
        let band = max(1.2, cell) + 0.5 * cell + 0.5;
        let near = ditch.x * (1.0 - smoothstep(band, band + 1.0, ditch.y));
        w = mix(w, ditch.x * field_strip(ditch.y, 1.2, footprint), near);
        // The ditch's full-detail depth (terrain_field's profile, 0.8 m in
        // the middle), its mean across the strip once a pixel spans it.
        let full = max(1.3 * (1.0 - smoothstep(0.6, 1.8, ditch.y)) - 0.5, 0.0) / 0.8;
        depth = mix(depth, mix(full, 0.6, clamp(footprint / 2.4, 0.0, 1.0)), near);
    }
    if w > 0.0 {
        var wn = vec3<f32>(0.0, 1.0, 0.0);
        var water_rough = 0.04;
        if water_optics_on() {
            let velocity = field_current(s.uv0) * s.bary.x + field_current(s.uv1) * s.bary.y + field_current(s.uv2) * s.bary.z;
            let speed = length(velocity);
            let rapids = smoothstep(0.9, 4.6, speed);
            let detail = 1.0 - smoothstep(0.06, 0.30, fw);
            var motion: WaterMotion;
            if detail > 0.0 {
                let rock_bed = dot(s.bary, vec3<f32>(field_rapids(s.uv0), field_rapids(s.uv1), field_rapids(s.uv2)));
                motion = water_motion(p, velocity, f.water, s.time, rock_bed);
            }
            let flow = velocity + motion.turn * (speed * detail);
            let waves = water_waves(wuv, s.time, flow, rapids, f.water, fw, motion.foam * detail);
            // Tilt the surface with the channel, but keep the bank normals
            // out of the flat lake. The z component of waves is froth.
            let plane = mix(vec3<f32>(0.0, 1.0, 0.0), n, smoothstep(0.4, 1.7, speed));
            let tilt = waves.xy + motion.slope * detail;
            wn = normalize(plane - vec3<f32>(tilt.x, 0.0, tilt.y));
            let film = smoothstep(0.08, 0.6, footprint);
            let metres = mix(f.water, max(f.water, depth * 0.8), max(film, ditch.x));
            let body = water_body(c, metres, s.dir, wn, wuv, s.time, fw, rapids);
            c = mix(c, mix(body, vec3<f32>(0.66, 0.76, 0.75), waves.z), w);
            water_rough = mix(0.083 + 0.14 * rapids + 0.05 * film, 0.66, waves.z);
        } else {
            let ripple = vec2<f32>(field_fbm(wuv * 1.7 + vec2<f32>(s.time * 0.31, 0.0), footprint * 1.7), field_fbm(wuv * 1.7 + vec2<f32>(5.0, s.time * 0.27), footprint * 1.7)) - 0.5;
            wn = normalize(vec3<f32>(ripple.x * 0.12, 1.0, ripple.y * 0.12));
            c = mix(c, mix(c * 0.45, vec3<f32>(0.018, 0.03, 0.028), depth), w);
        }
        nn = normalize(mix(nn, wn, w));
        rough = mix(rough, water_rough, w);
    }
    // Apply the projected canopy last. Water behind a tree must not
    // replace its colour or reflect the sky through the silhouette.
    var forest = ForestSurface(c, nn, 0.0);
    if !field_bare {
        let across = sqrt(length(s.dx) * length(s.dy));
        forest = far_forest(c, nn, n, s, site, across, g.reserved.z, stands, far_forest_sun(s, site, across, g.reserved.z, stands));
    }
    c = forest.albedo;
    nn = forest.normal;
    rough = mix(rough, 0.95, forest.cover);
    // Looking into the sun exposes the blade shadows between tufts. The
    // open soil would reflect a single broad highlight over the whole field.
    field_grass = grass_share * (1.0 - road_cover) * (1.0 - m_snow) * (1.0 - w) * (1.0 - forest.cover);
    // Keep tuft relief off the trees without restoring the ground's
    // specular reflection inside each projected silhouette.
    field_crown = forest.cover;
    let forward = clamp(dot(s.dir, light.sun_dir.xyz), 0.0, 1.0);
    let opposed = forward * forward;
    field_sun *= 1.0 - 0.40 * field_grass * opposed * opposed;
    // KERN_FAR_CROWN_DEBUG=3: red where the stand field reaches this ground,
    // green its lushness, blue the stand value (0 at -1, 1 at +1).
    if FAR_CROWN_DEBUG > 2.5 {
        let has = select(0.0, 0.6, stands > -1.0);
        return SurfaceOut(vec3<f32>(has, lush, clamp(0.5 + 0.5 * stands, 0.0, 1.0) * 0.6), n, 1.0, 0.0, vec3<f32>(0.0));
    }
    return SurfaceOut(c * s.tint, nn, rough, 0.0, vec3<f32>(0.0));
}

// Advect two short, overlapping stretches of the wave field. Neither
// texture is visible when it wraps, and bends in the current never shear
// a pattern by more than half a cycle. Keep coordinates in world space.
fn water_drift(p: vec2<f32>, travel: vec2<f32>, phase: f32, seed: u32) -> vec3<f32> {
    let a = fract(phase);
    let b = fract(phase + 0.5);
    let k = smoothstep(0.0, 0.5, abs(a - 0.5));
    let u = fs_noised(p - travel * (a - 0.5), seed);
    let v = fs_noised(p - travel * (b - 0.5), seed + 1u);
    return mix(u, v, k) * inverseSqrt(k * k + (1.0 - k) * (1.0 - k));
}

// Surface gradient in x,z and coverage of aerated crests. Filter out
// short waves first so distant water doesn't glitter without TAA.
fn water_waves(p: vec2<f32>, time: f32, velocity: vec2<f32>, rapids: f32, depth: f32, fw: f32, churn: f32) -> vec3<f32> {
    let broad = 1.0 - smoothstep(0.12, 0.65, fw);
    let mid = 1.0 - smoothstep(0.035, 0.16, fw);
    let fine = 1.0 - smoothstep(0.009, 0.044, fw);
    let wind = vec2<f32>(0.8, 0.6);
    let side = vec2<f32>(-0.6, 0.8);
    let q = vec2<f32>(dot(p, wind), dot(p, side));
    let gust = fs_noised(q * 0.074 - time * vec2<f32>(0.14, 0.018), 73u).x;
    let swell = fs_noised(q * vec2<f32>(0.55, 0.25) - time * vec2<f32>(0.81, 0.05), 79u);
    let chop = fs_noised(q * vec2<f32>(2.9, 0.95) + swell.x * 0.63 - time * vec2<f32>(2.1, -0.14), 83u);
    let small = fs_noised(q * vec2<f32>(8.8, 4.4) + chop.x * 0.8 - time * vec2<f32>(3.4, 0.51), 89u);
    let dw = (swell.yz * (0.036 * broad) + chop.yz * (0.046 * mid) + small.yz * (0.031 * fine)) * (0.87 + gust);
    var slope = wind * dw.x + side * (0.46 * dw.y);
    var foam = 0.0;
    let moving = smoothstep(0.0, 0.55, length(velocity));
    if moving * broad > 0.0 {
        let run = water_drift(p * 0.87, velocity * (0.87 * 1.4), time / 1.4 + gust, 107u);
        let eddy = water_drift(p * 2.7 + run.x * 0.44, velocity * (2.7 * 0.82), time / 0.82 - gust, 113u);
        // Stretch the foam along the local current. Offset in metres
        // instead of rotating world coordinates as the channel bends.
        let axis = velocity / max(length(velocity), 0.01);
        let bubble_uv = p * 6.4 + eddy.x * 0.55;
        let travel = velocity * (6.4 * 0.68);
        let phase = time / 0.68 + gust;
        let bubbles = water_drift(bubble_uv, travel, phase, 127u);
        let dg = run.yz * broad + eddy.yz * (0.74 * mid) + bubbles.yz * (0.38 * fine);
        slope += dg * (moving * (0.065 + 0.18 * rapids));
        // Standing breaks form over submerged stones. The foam coming
        // off each crest travels on with the current and dissolves.
        let shoal = smoothstep(0.04, 0.20, depth) * (1.0 - smoothstep(0.20, 0.58, depth));
        var streak = 0.0;
        if fine > 0.0 && rapids + shoal > 0.0 {
            let a = water_drift(bubble_uv - axis * 0.53, travel, phase, 127u);
            let b = water_drift(bubble_uv + axis * 0.53, travel, phase, 127u);
            streak = (a.x + 1.4 * bubbles.x + b.x) * (0.46 * fine);
        }
        let crest = run.x + eddy.x * (0.52 * mid) + 0.68 * streak;
        let froth = smoothstep(0.19, 0.55, crest + 0.12 * shoal);
        let broken = smoothstep(0.02, 0.36, run.x + 0.45 * shoal + streak);
        let edge = 1.0 - smoothstep(0.0, 0.14, abs(eddy.x + 0.69 * streak - 0.1));
        foam = broad * (rapids * froth * 0.34 + (0.15 * rapids + 0.19 * shoal) * edge * broken * mid);
        if churn > 0.0 {
            // The foam at the shoulders tears into fine strands and
            // holes. Let those merge into the mean coverage in the distance.
            let spray = water_drift(p * 15.0 + bubbles.x * 0.62, velocity * 4.65, time / 0.31 + gust, 149u);
            let grain = (0.66 * bubbles.x + 0.50 * streak + 0.66 * spray.x) * fine;
            let white = min(churn, 1.03) + 0.76 * eddy.x * mid + 0.32 * run.x + grain;
            let lace = smoothstep(0.21, 0.96, white);
            let web = 1.0 - smoothstep(0.025, 0.14, abs(white - 0.25));
            let filaments = lace * (0.85 + 0.28 * spray.x * fine) + 0.36 * web * mid;
            foam = max(foam, min(filaments, 0.96) * min(churn * 2.2, 1.0));
            slope += (eddy.yz * mid + 0.46 * bubbles.yz * fine) * (0.14 * churn);
        }
    }
    // Impacts also disturb standing water.
    foam = max(foam, (1.0 - moving) * smoothstep(0.18, 1.1, churn + small.x * fine * 0.18));
    return vec3<f32>(slope, foam);
}

// Water optics (Lighting::water): what the eye sees
// through the surface, as the albedo the lighting then treats like ground.
// The surface is the terrain at water level, so the bed is not drawn: it is
// the ground colour `bed` lying `depth` metres down. The view ray refracts
// at the rippled surface (Snell, n = 1.333) and travels to the bed, the sun
// refracts down to it; along both paths the water absorbs, red first, and
// scatters blue-green light back (Beer-Lambert, single scattering). What
// the surface reflects (Fresnel) it does not let through: the reflection
// itself is shade.wgsl's specular (sky, or the screen-space reflection).
// Sunlight focused by the ripples draws moving caustics on shallow beds,
// where the refracted ray lands, so they shift with the view like the bed.
fn water_body(bed: vec3<f32>, depth: f32, dir: vec3<f32>, wn: vec3<f32>, wuv: vec2<f32>, time: f32, footprint: f32, rapids: f32) -> vec3<f32> {
    let eta = 1.0 / 1.333;
    let cos_i = clamp(dot(wn, -dir), 0.02, 1.0);
    let t = refract(dir, wn, eta);
    let cos_t = max(-t.y, 0.05);
    let l = light.sun_dir.xyz;
    let cos_l = sqrt(max(1.0 - eta * eta * (1.0 - clamp(l.y, 0.0, 1.0) * clamp(l.y, 0.0, 1.0)), 0.0));
    // Path down along the view, and the light's path down to the bed.
    let path = depth * (1.0 / cos_t + 1.0 / max(cos_l, 0.2));
    // Extinction per metre. Leave some light from the bed in the
    // shallows, grading to the blue-green of suspended rock flour.
    let sigma = vec3<f32>(0.98, 0.56, 0.52);
    let tr = exp(-sigma * path);
    let deep = vec3<f32>(0.014, 0.068, 0.070);
    // Caustics at the refracted landing point, fading with depth and once
    // a pixel covers several ripple cells (they would only alias).
    let land = wuv + t.xz / cos_t * depth;
    let near = (1.0 - smoothstep(0.015, 0.06, footprint)) * (1.0 - smoothstep(0.3, 1.5, depth)) * smoothstep(0.0, 0.08, l.y);
    var caustic = 1.0;
    if near > 0.0 {
        let a = field_fbm(land * 2.3 + vec2<f32>(time * 0.41, time * 0.23), footprint * 2.3);
        let b = field_fbm(land * 2.9 - vec2<f32>(time * 0.19, time * 0.37) + 13.0, footprint * 2.9);
        // Bright lines where the two moving fields cross (a - b = 0).
        let ridge = 1.0 - smoothstep(0.0, 0.07, abs(a - b));
        caustic = 1.0 + near * (0.74 - 0.53 * rapids) * (ridge - 0.3);
    }
    // Grass does not grow under standing water: silt settles on the bed.
    let gravel = vec3<f32>(0.18, 0.166, 0.134) * (0.65 + 0.7 * field_fbm(land * 4.0, footprint * 4.0));
    let settled = mix(bed, gravel, smoothstep(0.0, 0.28, depth) * 0.8);
    let fresnel = 0.02 + 0.98 * pow(1.0 - cos_i, 5.0);
    return (settled * caustic * tr + deep * (1.0 - tr)) * (1.0 - fresnel);
}
