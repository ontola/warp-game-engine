//! The procedural terrain function, line for line the same as
//! `shaders/terrain_field.wgsl`. The GPU builds the visible mesh from the
//! WGSL copy; this copy answers physics, LOD bounds and tests. Only basic
//! IEEE operations (no sin, exp or pow), so results are bit-exact on every
//! CPU. The GPU copy agrees to within float rounding.

use glam::{Vec2, Vec3};

pub const WGSL: &str = concat!(include_str!("shaders/river_obstacle.wgsl"), "\n", include_str!("shaders/terrain_field.wgsl"));

pub const BASE: f32 = 2048.0;
/// Largest height the function can reach above or below zero (metres),
/// with margin. Used for conservative bounds before the GPU measures.
pub const MAX_ABS_HEIGHT: f32 = 4500.0;
/// Most the strata can move a point sideways (metres).
pub const MAX_PUSH: f32 = 1.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub pos: Vec3,
    /// Up component of the large-scale surface normal.
    pub up: f32,
    /// 0..1 exposed bedrock and boulders.
    pub rock: f32,
    /// 0..1 loose stone: scree under cliffs, gravel in stream beds.
    pub scree: f32,
    /// 0..1 damp ground near water.
    pub wet: f32,
    /// Metres of water above the bed (0 on dry land).
    pub water: f32,
    /// 0..1 share of the ground round here under water at full detail,
    /// for drawing: a ditch or stream too narrow for this cut to carve
    /// still covers its share of the cell, so it fades with distance
    /// instead of popping in where the mesh gets fine enough.
    pub film: f32,
    /// 0..1 vegetation kind: 0 short grass, 1 heather and moss.
    pub moor: f32,
    /// 0..1 lying snow.
    pub snow: f32,
    /// Height scale of the large shapes here (metres).
    pub amp: f32,
    /// Height of the tors this ground can raise (metres), wherever the
    /// sample itself falls: the LOD refines tor ground before they blur.
    pub tors: f32,
    /// Horizontal current (x, z) in m/s. Zero on dry land and still water.
    pub current: Vec2,
    /// Roughly how far the nearest edge of a lake or river is (metres), for
    /// the detail along it; the GPU's sampler has no such field.
    pub shore: f32,
    /// Signed metres from the middle of the river's channel, `f32::MAX`
    /// where none flows, and the level its water has here: what
    /// `crate::rivers` traces. The GPU's sampler has neither.
    pub channel: f32,
    pub river_level: f32,
    /// Blend of the river's rock bed. Streams and glacial pools have none.
    pub rapids: f32,
}

impl Sample {
    /// Rough bound on how far a surface sampled at grid spacing `cell`
    /// strays from the full-detail one (metres): the dropped octaves near
    /// two to four cells dominate, and their amplitude grows with length.
    pub fn error(&self, cell: f32) -> f32 {
        let rough = 0.15 + 0.85 * self.rock.max(((cell - 2.0) / 6.0).clamp(0.0, 1.0));
        // The strata ledges (eval's `push`) only stand out of steep faces
        // (up below 0.8). Counting all rock made every rock surface within
        // about 100 m of an alpine camera ask for the finest cells: half of
        // a 1440p view's patches were 6 cm (Mancave, 21 December). The band
        // starts at 0.9 so a patch whose centre is just flatter still counts.
        let ledges = if cell * 4.0 > 5.5 { 0.0 } else { 1.2 * smooth(0.9, 0.6, self.up) };
        let fine = 0.03 * (1.4 + 1.1 * self.rock) * cell.powf(0.6);
        let error = 0.5 * cell * self.amp / BASE * rough + fine + ledges * (cell / 1.4).min(1.0) + 0.15 * self.tors * (cell / 12.0).min(1.0);
        // Resolve shallow shelf rims and gaps before the camera reaches
        // them. A 14 cm error brings them in at ~68 m at 842p, 60°.
        // Leave the finest splits and steep faces to the regular bound.
        if (0.25..=1.0).contains(&cell) && self.tors > 0.0 && self.up > 0.96 && self.rock > 0.05 {
            error.max(0.14)
        } else {
            error
        }
    }
}

/// A game designer's choices for one world. The 0..1 amounts read 0 as
/// none, 0.5 as the reference look and 1 as the most; the multipliers
/// default to 1. Physics and the GPU must use the same style.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Style {
    /// How much of the land is mountains rather than lowland.
    pub mountains: f32,
    /// How much rises into high massifs, kilometres above the valleys.
    pub peaks: f32,
    /// Height (metres) above which snow lies.
    pub snow_line: f32,
    /// Relief of the lowland hills (multiplier).
    pub hills: f32,
    /// How many of the rivers flow.
    pub rivers: f32,
    /// How many streams run down the hills.
    pub streams: f32,
    /// Tors and crag bands.
    pub rocks: f32,
    /// Boulders (multiplier).
    pub boulders: f32,
    /// Heather and moss rather than short grass.
    pub moor: f32,
    /// Grass cover for the meadow; the terrain itself ignores it.
    pub grass: f32,
    /// Sand dunes on low ground: crests ~200 m apart, up to 18 m high (desert).
    pub dunes: f32,
    /// Straight drainage ditches round long flat parcels (polder).
    pub ditches: f32,
    /// Shallow ponds in flat hollows (tundra).
    pub ponds: f32,
    /// Where forest grows on slopes: 0 keeps it off them (stands on the
    /// gentle ground), 1 puts it on the steep valley sides and leaves the
    /// gentle ground to pasture (swiss). forest_field::site reads it.
    pub forest_slopes: f32,
    /// How far the forest closes over the clearings: 0 leaves stands and
    /// open ground, 1 a closed canopy nearly everywhere a tree can grow
    /// (rainforest). forest_field::site reads it.
    pub forest_cover: f32,
    /// Glacial lakes, winding river channels and their stony banks.
    pub glacial: f32,
}

impl Default for Style {
    fn default() -> Self {
        Style { mountains: 0.5, peaks: 0.5, snow_line: 1500.0, hills: 1.0, rivers: 0.5, streams: 0.5, rocks: 0.5, boulders: 1.0, moor: 0.5, grass: 1.0,
            dunes: 0.0, ditches: 0.0, ponds: 0.0, forest_slopes: 0.0, forest_cover: 0.0, glacial: 0.0 }
    }
}

impl Style {
    /// Rolling farmland: low hills, rivers, no high ground.
    pub fn lowland() -> Self { Style { mountains: 0.0, peaks: 0.0, hills: 1.2, rivers: 0.8, rocks: 0.2, moor: 0.3, ..Style::default() } }
    /// High snowy massifs over green valleys.
    pub fn alpine() -> Self { Style { mountains: 0.8, peaks: 1.0, snow_line: 1500.0, rocks: 0.8, moor: 0.2, ..Style::default() } }
    /// Swiss valleys: rolling green pasture low down, rugged rock and snow
    /// high up, with the peaks reaching into the clouds.
    pub fn swiss() -> Self {
        Style { mountains: 0.6, peaks: 1.0, snow_line: 1750.0, hills: 1.3, rivers: 0.5, streams: 0.8, rocks: 0.9, moor: 0.05, forest_slopes: 1.0, glacial: 1.0, ..Style::default() }
    }
    /// A style by name: default, lowland, alpine or swiss.
    pub fn named(name: &str) -> Option<Self> {
        match name { "default" => Some(Style::default()), "lowland" => Some(Style::lowland()), "alpine" => Some(Style::alpine()), "swiss" => Some(Style::swiss()), _ => None }
    }
}

fn hash(ix: i32, iz: i32, seed: u32) -> u32 {
    let h = (ix as u32).wrapping_mul(0x8da6b343) ^ (iz as u32).wrapping_mul(0xd8163841) ^ seed.wrapping_mul(0xcb1ab31f);
    let s = h.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
    (w >> 22) ^ w
}

fn grad(ix: i32, iz: i32, seed: u32) -> Vec2 {
    let h = hash(ix, iz, seed);
    Vec2::new((h & 0xffff) as f32 / 32767.5 - 1.0, (h >> 16) as f32 / 32767.5 - 1.0)
}

/// Gradient noise and its derivative: (value, d/dx, d/dz).
pub fn noised(p: Vec2, seed: u32) -> Vec3 {
    let fl = Vec2::new(p.x.floor(), p.y.floor());
    let (ix, iz) = (fl.x as i32, fl.y as i32);
    let f = p - fl;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let ga = grad(ix, iz, seed);
    let gb = grad(ix + 1, iz, seed);
    let gc = grad(ix, iz + 1, seed);
    let gd = grad(ix + 1, iz + 1, seed);
    let va = ga.x * f.x + ga.y * f.y;
    let vb = gb.x * (f.x - 1.0) + gb.y * f.y;
    let vc = gc.x * f.x + gc.y * (f.y - 1.0);
    let vd = gd.x * (f.x - 1.0) + gd.y * (f.y - 1.0);
    let k = va - vb - vc + vd;
    let v = va + u.x * (vb - va) + u.y * (vc - va) + u.x * u.y * k;
    let dx = ga.x + u.x * (gb.x - ga.x) + u.y * (gc.x - ga.x) + u.x * u.y * (ga.x - gb.x - gc.x + gd.x) + du.x * (u.y * k + vb - va);
    let dz = ga.y + u.x * (gb.y - ga.y) + u.y * (gc.y - ga.y) + u.x * u.y * (ga.y - gb.y - gc.y + gd.y) + du.y * (u.x * k + vc - va);
    Vec3::new(v, dx, dz)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// Cut 0 is full detail; x / 0 is not portable WGSL (Metal gave other ground).
fn fade(size: f32, cut: f32) -> f32 {
    if cut <= 0.0 { return 1.0; }
    (size / (2.0 * cut) - 1.0).clamp(0.0, 1.0)
}

/// Share of ground at distance `d` from a line that a strip |d| < w covers,
/// seen at grid spacing `cut`: thinner than the cell, the strip widens to
/// it and thins in proportion (the cell keeps its share of water), so
/// vertices that straddle the line still see it.
fn seen(d: f32, w: f32, cut: f32) -> f32 {
    let hw = w.max(cut);
    let e = 0.5 * cut + 0.01;
    w / hw * smooth(hw + e, hw - e, d)
}

fn line(n: Vec3, freq: f32) -> f32 {
    let g = (n.y * n.y + n.z * n.z).sqrt() * (freq / BASE) + 1e-6;
    (n.x.abs() / g).min(1000.0)
}

// Project the fall onto the channel. The square-root law keeps gentle
// reaches flowing while the fastest rapids approach a terminal speed.
fn current(axis: Vec2, downhill: Vec2) -> Vec2 {
    let tangent = axis / axis.length().max(1e-6);
    let grade = tangent.dot(downhill);
    let speed = (0.35 + 7.0 * grade.abs().sqrt()).min(5.8);
    tangent * (speed * sign(grade >= 0.0))
}

fn rotate(q: Vec2) -> Vec2 { Vec2::new(1.6 * q.x - 1.2 * q.y, 1.2 * q.x + 1.6 * q.y) }

fn mix(a: f32, b: f32, t: f32) -> f32 { a * (1.0 - t) + b * t }

fn mix2(a: Vec2, b: Vec2, t: f32) -> Vec2 { a * (1.0 - t) + b * t }

// Shared with shaders/river_obstacle.wgsl. Position is a world-space
// property so the water can recover it from any point in the wake.
const RIVER_OBSTACLE_CELL: f32 = 6.0;

fn river_obstacle(ix: i32, iz: i32) -> (Vec2, f32, f32) {
    let bits = hash(ix, iz, 30436);
    let centre = Vec2::new(ix as f32, iz as f32) * RIVER_OBSTACLE_CELL + Vec2::splat(0.6)
        + Vec2::new((bits & 1023) as f32, ((bits >> 10) & 1023) as f32) * (4.8 / 1023.0);
    let radius = 0.65 + ((bits >> 20) & 63) as f32 * (1.0 / 63.0);
    let strength = if bits >> 26 < 10 { 0.0 } else { 0.30 + (bits >> 26) as f32 * (0.70 / 63.0) };
    (centre, radius, strength)
}

// Height above the local waterline. The cap meets a few steeper
// fracture planes, sometimes with a smaller broken piece beside it.
fn river_stone(p: Vec2, cut: f32) -> f32 {
    // The full footprint fits within 1.6 radii, at most four cells.
    let lo = ((p - Vec2::splat(2.65)) / RIVER_OBSTACLE_CELL).floor().as_ivec2();
    let hi = ((p + Vec2::splat(2.65)) / RIVER_OBSTACLE_CELL).floor().as_ivec2();
    let mut top = -2.0f32;
    for iz in lo.y..=hi.y {
        for ix in lo.x..=hi.x {
            let (centre, radius, strength) = river_obstacle(ix, iz);
            let q = (p - centre) / radius;
            let d2 = q.dot(q);
            if strength == 0.0 || d2 >= 2.56 { continue; }
            let fracture = grad(ix, iz, 30437);
            let axis = fracture / fracture.length().max(0.001);
            let u = q.dot(axis);
            let v = q.y * axis.x - q.x * axis.y;
            let h = 0.10 + 0.86 * strength;
            let edge = 1.7 * (0.74 - 0.84 * u * u - 1.28 * v * v);
            let face = (1.22 - 1.56 * u + 0.38 * v).min(1.02 + 1.41 * u + 0.52 * v);
            let crest = h * (1.0 - 0.46 * (v + 0.22 * u).abs() - 0.36 * (u + 0.17).abs());
            let mut cap = crest.min(face).min(edge);
            if fracture.y > -0.3 {
                let chip = Vec2::new(u - 0.82, v + 0.52);
                cap = cap.max(0.52 * h - 2.55 * chip.dot(chip));
            }
            let grain = noised(p * 1.25, 30438).x * 0.22 + noised(p * 3.8, 30439).x * (0.10 * fade(0.8, cut));
            top = top.max((cap + grain).min(2.4 * (1.6 - d2)));
        }
    }
    top
}

fn boulders(x: f32, z: f32, density: f32, cut: f32, seed: u32) -> (f32, f32) {
    let cell = 7.0f32;
    let cx = (x / cell).floor() as i32;
    let cz = (z / cell).floor() as i32;
    let mut best = 0.0f32;
    let mut cover = 0.0f32;
    for j in -1..=1 {
        for i in -1..=1 {
            let h = hash(cx + i, cz + j, seed.wrapping_add(77));
            let keep = (h & 1023) as f32 / 1023.0;
            if keep >= density { continue; }
            let h2 = hash(cx + i, cz + j, seed.wrapping_add(78));
            let ox = ((cx + i) as f32 + 0.15 + 0.7 * ((h >> 10) & 255) as f32 / 255.0) * cell;
            let oz = ((cz + j) as f32 + 0.15 + 0.7 * ((h >> 18) & 255) as f32 / 255.0) * cell;
            let k = ((h >> 26) & 63) as f32 / 63.0;
            let r = 0.4 + 1.5 * k * k;
            // Keep a vertex on the cap as cells grow, but conserve its
            // exposed area. A wider height sample carries less stone.
            let w = ((4.0 * r - cut) / (2.0 * r)).clamp(0.0, 1.0);
            if w <= 0.0 { continue; }
            let height = r * (0.22 + 0.2 * ((h2 >> 16) & 255) as f32 / 255.0);
            let rr = r.max((1.5 * cut).min(2.5 * r));
            let dx = (x - ox) * (0.75 + 0.5 * (h2 & 255) as f32 / 255.0);
            let dz = (z - oz) * (0.75 + 0.5 * ((h2 >> 8) & 255) as f32 / 255.0);
            let d2 = (dx * dx + dz * dz) / (rr * rr);
            if d2 < 1.0 {
                // A tilted crown and two broken faces in the stone's own frame.
                let axis = grad(cx + i, cz + j, seed.wrapping_add(79));
                let span = rr * (axis.x * axis.x + axis.y * axis.y).max(0.01).sqrt();
                let u = (dx * axis.x + dz * axis.y) / span;
                let v = (dz * axis.x - dx * axis.y) / span;
                let face = (2.4 * (0.78 - u)).min(1.8 * (0.90 + v - 0.25 * u));
                let crown = (0.94 - 0.22 * u + 0.13 * v).min(1.0);
                let cap = crown.min(face).min(1.4 * (1.0 - d2)).max(0.0);
                let share = r / rr;
                best = best.max(height * cap * w);
                cover = cover.max(smooth(0.0, 0.32, cap) * w * share * share);
            }
        }
    }
    (best, cover)
}

fn sign(c: bool) -> f32 { if c { 1.0 } else { -1.0 } }

/// The surface point for ground coordinates (x, z), keeping only features
/// longer than about two `cut`-sized cells.
pub fn eval(x: f32, z: f32, cut: f32, seed: u32, st: &Style) -> Sample {
    let sd = |k: u32| seed.wrapping_add(k);
    let p = Vec2::new(x, z) / BASE;
    let region_a = noised(p * 0.25 + Vec2::new(3.1, 7.7), sd(1));
    let region_b = noised(p * 0.5 + Vec2::new(1.3, 2.9), sd(1));
    let region = region_a.x + 0.5 * region_b.x;
    let massif = noised(p * 0.15 + Vec2::new(8.3, 1.9), sd(18));
    let alpine_mask = massif.x + 0.3 * region + 0.8 * (st.peaks - 0.5);
    let alpine = smooth(0.0, 0.45, alpine_mask) * smooth(0.0, 0.1, st.peaks);
    let mountains = smooth(-0.1, 0.45, region + 1.2 * (st.mountains - 0.5)).max(alpine);
    let bedrock = smooth(-0.1, 0.3, noised(p * 0.6 + Vec2::new(5.5, 0.4), sd(2)).x);
    let moor = smooth(-0.2, 0.25, noised(p * 0.9 + Vec2::new(2.2, 8.1), sd(6)).x + 1.2 * (st.moor - 0.5));
    let warp_x = noised(p * 1.5 + Vec2::new(5.2, 1.3), sd(3));
    let warp_z = noised(p * 1.5 + Vec2::new(1.7, 9.2), sd(3));
    let warp = Vec2::new(warp_x.x, warp_z.x);
    let mut q = p + warp * 0.12;

    let river_n = noised(p * 0.7 + warp * 0.3 + Vec2::new(9.1, 4.4), sd(4));
    let river_on = smooth(-0.15, 0.15, 2.2 * st.rivers - 1.1 + noised(p * 0.35 + Vec2::new(2.7, 5.1), sd(20)).x)
        .max(smooth(0.3, 0.7, alpine));
    let rl = line(river_n, 0.7);
    let river = mix(1000.0, rl, river_on);
    let rn = Vec2::new(river_n.y, river_n.z) / ((river_n.y * river_n.y + river_n.z * river_n.z).sqrt() + 1e-6) * sign(river_n.x >= 0.0);
    // Distance from the trough with a rounded centre: a crease there would
    // kink the slope, and stream masks read the slope.
    let ra = (rl * rl + 2500.0).sqrt();
    let rs = (mix(1000.0, ra, river_on) / 1400.0).clamp(0.0, 1.0);
    let drs = rn * (river_on * rl / ra / 1400.0);
    // High peaks stand back from the troughs: the relief grows away from them.
    let pt = ((rs - 0.3) / 0.7).clamp(0.0, 1.0);
    let amp = 100.0 * st.hills + 640.0 * mountains - 340.0 * alpine + 1100.0 * alpine * pt * pt * (3.0 - 2.0 * pt);
    let damp = drs * (alpine * 1100.0 * 6.0 * pt * (1.0 - pt) / 0.7);
    let mut h = 0.0f32;
    let mut crest = 0.0f32;
    let mut crest_slope = Vec2::ZERO;
    let mut low = 0.0f32;
    let mut low1 = 0.0f32;
    let mut low_slope = Vec2::ZERO;
    let mut low_slope1 = Vec2::ZERO;
    let mut b = 1.0f32;
    let mut d = Vec2::ZERO;
    let mut slope = Vec2::ZERO;
    let mut m = [1.0f32, 0.0, 0.0, 1.0];
    let mut wl = BASE;
    for i in 0..7u32 {
        let w = fade(wl, cut);
        let n = noised(q, sd(10 + i));
        d += Vec2::new(n.y, n.z);
        let e = 1.0 / (1.0 + d.x * d.x + d.y * d.y);
        let gradient = Vec2::new(m[0] * n.y + m[2] * n.z, m[1] * n.y + m[3] * n.z);
        slope += gradient * (b * e * w);
        let k = if (1..=4).contains(&i) { 0.8 * mountains } else { 0.0 };
        h += b * (n.x + k * (0.4 - n.x.abs() - n.x)) * e * w;
        // Broad spurs carry the skyline. Smaller folds break their
        // flanks. Keep the crease in the height but ease its derivative
        // through zero so the ledges below do not jump across the ridge.
        if i >= 2 {
            let weight = b * w * if i == 2 { 0.32 } else if i == 6 { 0.6 } else { 1.0 };
            crest += weight * (0.17 - n.x.abs());
            crest_slope -= gradient * (weight * (n.x / 0.06).clamp(-1.0, 1.0));
        }
        if i <= 2 { low += b * n.x * e * w; }
        if i <= 1 { low1 += b * n.x * e * w; }
        if i == 1 {
            low_slope1 = slope;
        }
        if i == 2 {
            low_slope = slope;
        }
        b *= 0.5;
        m = [1.6 * m[0] - 1.2 * m[2], 1.6 * m[1] - 1.2 * m[3], 1.2 * m[0] + 1.6 * m[2], 1.2 * m[1] + 1.6 * m[3]];
        wl *= 0.5;
        q = rotate(q);
    }
    // Massifs rise between the trough valleys, with long ridges a few
    // kilometres apart on top. Folds and rises are eased, so the slope has
    // no kink anywhere.
    let big = noised(p * 0.5 + Vec2::new(4.4, 7.3), sd(21));
    let fold = (big.x * big.x + 0.01).sqrt();
    let fu = ((0.55 - fold) / 0.45).clamp(0.0, 1.0);
    let rise = 300.0 + 700.0 * rs * rs * (3.0 - 2.0 * rs) + 800.0 * fu * fu * (3.0 - 2.0 * fu);
    let uplift = alpine * rise;
    let duplift = Vec2::new(big.y, big.z) * (-alpine * 800.0 * 6.0 * fu * (1.0 - fu) / 0.45 * big.x / fold * (0.5 / BASE))
        + drs * (alpine * 700.0 * 6.0 * rs * (1.0 - rs));
    let mut y = h * amp + uplift;
    let mut g = slope * (amp / BASE) + damp * h + duplift;
    let g0 = g;
    let up0 = 1.0 / (1.0 + g.x * g.x + g.y * g.y).sqrt();

    // Crag bands come and go along the slope, wander in height and sink
    // under the snow, so they never read as stairs.
    let crag = (2.0 * st.rocks).min(1.0) * bedrock * smooth(0.2, 0.7, mountains) * smooth(0.97, 0.85, up0) * fade(24.0, cut)
        * smooth(-0.15, 0.35, noised(p * 3.0 + warp, sd(22)).x) * (1.0 - 0.8 * smooth(st.snow_line - 300.0, st.snow_line, y));
    if crag > 0.0 {
        let s = y / 24.0 + 1.4 * noised(p * 2.5 + warp, sd(12)).x + 0.4 * noised(p * 9.0, sd(23)).x;
        let fl = s.floor();
        let t = s - fl;
        let tb = ((t - 0.6) / 0.4).clamp(0.0, 1.0);
        let k = 0.35 + 0.65 * 6.0 * tb * (1.0 - tb) / 0.4;
        y += crag * 24.0 * (fl + 0.35 * t + 0.65 * tb * tb * (3.0 - 2.0 * tb) - s);
        g *= 1.0 + crag * (k - 1.0);
    }

    // High troughs keep only the broadest shapes, so their floors run level.
    let gl = mix2(low_slope, low_slope1, alpine) * (amp / BASE);
    let mut floor_y = (mix(low, low1, alpine) - 0.1) * amp + uplift
        // rn flips sign on the centre line, so extrapolate by the true
        // distance there: a faded river must not step the floor.
        - river_on * rl.min(600.0) * (gl.x * rn.x + gl.y * rn.y);
    let relief = (y - floor_y).max(0.0);
    // Glaciers carved the high valleys into troughs: a broad flat floor,
    // walls that rise steeply and ease into shoulders (Lauterbrunnen).
    let floor_w = mix(20.0 + 0.12 * relief, 80.0 + 0.3 * relief, alpine);
    let wall = mix(50.0 + 2.0 * relief, 200.0 + 1.4 * relief, alpine);
    let rt = ((river - floor_w) / wall).clamp(0.0, 1.0);
    let ru = 1.0 - rt;
    let mut rv = mix(rt * rt * (3.0 - 2.0 * rt), 1.0 - ru * ru * ru, alpine);
    // The floor is flat: no slope where rt is clamped at 0.
    let drv = if rt > 0.0 { mix(6.0 * rt * ru, 3.0 * ru * ru, alpine) / wall } else { 0.0 };
    let bend = noised(p * 9.0 + warp, sd(13));
    let meander = bend.x * 0.7 * floor_w;
    // Across the river by the true signed distance, so the channel has no
    // seam where the sign flips on a faded river.
    let offset = rl.min(600.0) * sign(river_n.x >= 0.0) - meander;
    let inactive = 1000.0 * (1.0 - river_on);
    let trough = offset.abs() + inactive;
    // Glacial basins widen the gentler reaches of an existing valley.
    // Both the inlet and the outlet ease onto the same horizontal bench.
    // The shallow lip can wander inside it without changing water level.
    let mut bench = 0.0;
    let mut basin = 0.0;
    if st.glacial > 0.0 && trough < 180.0 {
        let stage = ((floor_y - 112.3) / 340.0 + 0.5).floor() * 340.0 + 112.3;
        let rise = (floor_y - stage) / 9.0;
        let side = trough / 92.0;
        let grade = (gl + duplift).length();
        let rim = st.glacial - side * side - rise * rise - 2.5 * smooth(0.16, 0.35, grade);
        bench = smooth(-1.6, -0.15, rim) * smooth(0.0, 0.3, st.glacial);
        floor_y = mix(floor_y, stage, bench);
        rv *= 1.0 - bench;
        if rim > -0.15 && st.glacial >= 0.3 {
            let shore = noised(p * 17.0 + warp, sd(28)).x;
            basin = (rim + 0.32 * shore + 0.15 * bend.x).max(0.0) * smooth(-0.15, 0.1, rim) * smooth(0.3, 0.6, st.glacial);
        }
    }
    y = floor_y + (y - floor_y) * rv;
    g = g * rv + rn * (relief * drv * (1.0 - bench));
    // Alternate gravel bars and wider pools independently of the large
    // valley bend. Their short turns must also steer the current.
    // Filter the variation at distance but keep the mean channel width.
    let mut turn = Vec3::ZERO;
    let mut width = 1.0 + 0.5 * st.glacial;
    if st.glacial > 0.0 && trough < 180.0 {
        let detail = st.glacial * fade(24.0, cut) * smooth(180.0, 90.0, trough);
        turn = noised(p * 86.0 + warp, sd(29)) * (5.2 * detail);
        let bar = noised(p * 92.0 + warp, sd(30)).x;
        width += detail * (1.15 * bar);
    }
    let ch_w = (3.5 + 0.02 * relief) * width;
    let ch = (offset - turn.x).abs() + inactive;
    let rb = smooth(0.0, ch_w, ch);
    let channel = fade(1.6, cut);
    y = mix(y, y.min(floor_y - 1.3 * (1.0 - rb * rb)), channel * (1.0 - rb));
    let river_level = floor_y - 0.3;

    let stream_n = noised(p * 2.1 + warp * 0.6 + Vec2::new(3.3, 6.6), sd(7));
    let sn = Vec2::new(stream_n.y, stream_n.z) / ((stream_n.y * stream_n.y + stream_n.z * stream_n.z).sqrt() + 1e-6);
    let stream_line = line(stream_n, 2.1);
    let depth = (0.05 * relief + 0.8).clamp(0.8, 4.0);
    let sw = 3.0 + 5.0 * depth;
    let across = (g0.x * sn.x + g0.y * sn.y).abs();
    let streams_here = smooth(0.4 - 1.5 * st.streams, 0.65 - 1.5 * st.streams, noised(p * 0.8 + Vec2::new(7.4, 2.5), sd(8)).x)
        * smooth(0.85, 0.93, up0) * smooth(0.6 * depth / sw, 0.3 * depth / sw, across) * smooth(floor_w * 0.5, floor_w, ch);
    let stream = mix(1000.0, stream_line, streams_here);
    let notch = fade(sw, cut) * streams_here;
    let sv = smooth(1.0, sw, stream_line);
    let yc = y.min(y - stream_line.min(50.0) * (g0.x * sn.x + g0.y * sn.y) * sign(stream_n.x >= 0.0));
    let stream_level = yc - depth * notch;
    y = mix(y, y.min(yc - depth), notch * (1.0 - sv));
    let sb = smooth(0.0, 1.2, stream_line);
    y = mix(y, y.min(stream_level - 0.35 * (1.0 - sb * sb)), channel * notch * (1.0 - sb));
    let open = rv * (1.0 - notch * (1.0 - sv));
    // Banks too narrow for this cell would leave single wet vertices.
    let near_water = (ch - ch_w).max(0.0).min(stream);
    let rf = fade(2.0 * ch_w, cut);
    let near_wet = ((ch - ch_w).max(0.0) + 1000.0 * (1.0 - rf)).min(stream + 1000.0 * (1.0 - notch));

    let tor_n = noised(p * 55.0 + warp * 2.0, sd(9));
    let tor_zone = smooth(0.65 - st.rocks, 0.9 - st.rocks, noised(p * 4.0 + Vec2::new(6.3, 2.2), sd(17)).x) * smooth(5.0, 40.0, relief);
    // A tor too small for this cell blurs into a lower, broader mound (its
    // edge widens with the cell) rather than vanishing and popping back.
    let tor_fade = fade(12.0, cut);
    let tor_amp = (5.0 + 9.0 * mountains) * bedrock * tor_zone * smooth(30.0, 80.0, near_water);
    let tor_h = tor_amp * fade(48.0, cut);
    // Keep the outline fixed through the near mesh levels.
    let tor_w = 0.3 + 0.054 * (cut - 1.0).max(0.0);
    let tt = ((tor_n.x - 0.15) / tor_w).clamp(0.0, 1.0);
    let tor = tt * tt * (3.0 - 2.0 * tt);
    let mut th = tor_h * (tor + 0.5 * (tor_n.x - 0.3).max(0.0) * tor_fade);
    let mut exposure = tor * tor_h;
    if th > 0.0 {
        let s = th / 2.5;
        let fl = s.floor();
        let tb = ((s - fl - 0.5) / 0.5).clamp(0.0, 1.0);
        th = 2.5 * (fl + 0.5 * (s - fl) + 0.5 * tb * tb * (3.0 - 2.0 * tb)) * fade(5.0, cut) + th * (1.0 - fade(5.0, cut));
        let joint = line(noised(p * 110.0, sd(14)), 110.0).min(line(noised(p * 70.0 + Vec2::new(4.1, 0.7), sd(15)), 70.0));
        let split = (1.0 - smooth(0.3, 1.6, joint)) * fade(4.0, cut);
        th *= 1.0 - 0.6 * split;
        exposure *= 1.0 - 0.75 * split;
    }
    y += th;
    g += Vec2::new(tor_n.y, tor_n.z) * (tor_h * 6.0 * tt * (1.0 - tt) / tor_w * (55.0 / BASE));
    // Dunes: crests across the wind, a long gentle windward slope and a
    // steep lee, wandering with noise; whole fields of them on low ground.
    if st.dunes > 0.0 {
        let wind = Vec2::new(0.8, 0.6);
        let field = (0.45 + 0.55 * smooth(-0.4, 0.3, noised(p * 0.8 + Vec2::new(1.7, 4.2), sd(25)).x)) * (1.0 - mountains);
        let dh = st.dunes * 18.0 * field * fade(40.0, cut);
        if dh > 0.0 {
            let u = (x * wind.x + z * wind.y) / 200.0 + 0.6 * noised(p * 6.0 + Vec2::new(8.8, 3.1), sd(26)).x;
            let s = u - u.floor();
            let (f, df) = if s < 0.8 { (smooth(0.0, 0.8, s), 6.0 * (s / 0.8) * (1.0 - s / 0.8) / 0.8) }
                else { let t = (1.0 - s) / 0.2; (t * t * (3.0 - 2.0 * t), -6.0 * t * (1.0 - t) / 0.2) };
            y += dh * f;
            g += wind * (dh * df / 200.0);
        }
    }
    // Keep carved floors level and let the exposed faces control where
    // stone, trees and snow can settle. The base erosion is unchanged.
    // A low tundra snow line must not bring mountain folds to sea level.
    let relief_line = st.snow_line.max(1000.0);
    let relief_scale = 1740.0 * mountains * smooth(relief_line - 630.0, relief_line - 225.0, y) * open;
    y += crest * relief_scale;
    g += crest_slope * (relief_scale / BASE);
    let steep = (g.x * g.x + g.y * g.y).sqrt();
    let up = 1.0 / (1.0 + steep * steep).sqrt();

    // Use the unstepped rise for exposure. Terraces fade
    // at a different cut and would change the stone footprint twice.
    let mut rock = (smooth(0.8, 0.6, up) + 0.7 * bedrock * smooth(0.95, 0.85, up) + 0.5 * mountains * smooth(0.85, 0.7, up)
        + smooth(st.snow_line - 500.0, st.snow_line, y) * smooth(0.93, 0.8, up) + smooth(0.035, 0.30, exposure)).clamp(0.0, 1.0);
    let scree = smooth(0.85, 0.72, up) * (1.0 - smooth(0.65, 0.55, up)) * (0.4 + 0.6 * bedrock) * mountains
        + 0.9 * smooth(2.0, 0.6, stream) * notch + 0.8 * rf * smooth(ch_w + 2.5, ch_w, ch) * smooth(-0.1, 0.2, noised(p * 40.0, sd(16)).x);

    let tor_foot = smooth(0.05, 0.15, tor_n.x) * (1.0 - tor) * bedrock;
    let boulder_density = (0.02 + 0.45 * tor_foot + 0.2 * crag + 0.3 * smooth(5.0, 1.0, stream) + 0.25 * smooth(ch_w + 3.0, ch_w, ch)).clamp(0.0, 0.6);
    let (bh, bc) = boulders(x, z, (boulder_density * st.boulders).min(0.8), cut, seed);
    y += bh;
    // Deposits break up a cut bank. Keep the centre open, with the
    // occasional higher stone emerging through shallow water.
    let bank = ch / ch_w;
    let gravel = (1.0 - bench) * smooth(0.12, 0.50, bank) * smooth(1.5, 0.8, bank);
    let beach = smooth(0.0, 0.15, basin) * smooth(0.60, 0.34, basin);
    let shore = st.glacial * gravel.max(beach) * fade(8.0, cut);
    if shore > 0.0 {
        let bar = noised(p * 240.0 + warp, sd(31)).x;
        let shingle = noised(p * 530.0, sd(32)).x * fade(4.0, cut);
        let outcrop = smooth(0.05, 0.42, bar + 0.28 * shingle);
        let (stone, cap) = boulders(2.1 * x, 2.1 * z, (0.76 * st.boulders).min(0.9), 2.1 * cut, sd(53));
        y += shore * (0.50 * outcrop + 0.24 * shingle + (1.15 * stone - bh).max(0.0) - 0.055);
        rock = rock.max(shore * (0.75 * outcrop).max(cap));
    }

    let rough = 0.15 + 0.85 * rock;
    // The smooth ground, before its fine relief: still water stands level on it.
    let y_base = y;
    let mut db = b * amp;
    // Ground keeps getting rougher the closer you look, whatever the relief:
    // metres of roughness per octave fall off as wavelength^0.6, from
    // 0.8 m at 16 m: hummocks a hand high on pasture. Rock breaks into
    // sharp creases, only where the mesh has the vertices to hold them
    // (a crease between vertices shows as a dotted grid).
    // Folding the noise adds positive height at each finer cut. On
    // exposed shelves keep the same crest, including its mean rise,
    // and leave sub-metre relief to the material. Steep cliffs keep
    // their geometric creases. Loose boulders enter rock below.
    let shelf = smooth(0.80, 0.96, up) * smooth(0.0, 0.35, rock);
    let detail_cut = cut.max(0.5 * shelf);
    y += 0.20 * rock * shelf * (0.35 + 0.65 * open);
    let ridge = mix(1.7, 2.5, smooth(0.98, 0.76, up));
    let mut da = 0.8 * mix(0.6 + 0.8 * smooth(0.97, 0.8, up0) + 0.3 * moor, ridge, rock);
    for i in 7..17u32 {
        let w = fade(wl, detail_cut);
        if w <= 0.0 { break; }
        let n = noised(q, sd(10 + i));
        d += Vec2::new(n.y, n.z);
        let e = 1.0 / (1.0 + 0.25 * (d.x * d.x + d.y * d.y));
        y += (db * n.x * rough + da * mix(n.x, 0.45 - n.x.abs(), rock * fade(0.5 * wl, detail_cut))) * e * w * (0.35 + 0.65 * open);
        db *= 0.5;
        da *= 0.659_753_9;
        wl *= 0.5;
        q = rotate(q);
    }

    // Loose stones sit on the same relief as the surrounding soil.
    // Exposing one must not turn its entire footprint into a cliff.
    rock = rock.max(bc);

    // Ditches round long parcels on flat land, on a grid turned by the seed.
    let flat = smooth(0.97, 0.995, up0);
    let mut ditch = 1000.0f32;
    let mut water_d = 0.0f32;
    let mut wet_d = 0.0f32;
    if st.ditches > 0.0 && flat > 0.0 {
        let a = (seed % 97) as f32 * 0.0647;
        let (u, v) = (x * a.cos() + z * a.sin(), z * a.cos() - x * a.sin());
        let across = ((u / 60.0 + 0.5) - (u / 60.0 + 0.5).floor() - 0.5).abs() * 60.0;
        let along = ((v / 400.0 + 0.5) - (v / 400.0 + 0.5).floor() - 0.5).abs() * 400.0;
        ditch = across.min(along);
        let on = st.ditches * flat * fade(3.0, cut);
        y -= on * 1.3 * (1.0 - smooth(0.6, 1.8, ditch));
        if ditch < 1.6 { water_d = ((y_base - 0.5) - y).max(0.0) * on; }
        wet_d = st.ditches * flat * mix(seen(ditch, 3.25, cut), smooth(5.0, 1.5, ditch), fade(13.0, cut));
    }
    // Ponds in flat hollows, their water level with the ground round them.
    let mut water_p = 0.0f32;
    if st.ponds > 0.0 && flat > 0.0 {
        let pond = st.ponds * flat * smooth(0.12, 0.2, noised(p * 14.0 + Vec2::new(2.6, 9.4), sd(27)).x) * fade(30.0, cut);
        y -= pond * 1.6;
        water_p = ((y_base - 0.35) - y).max(0.0) * pond.min(1.0);
    }
    y -= 8.0 * basin * basin;
    // Waves wash away soil that only just breaks a lake's surface: what stands
    // out of the water is rock, or a real hill. Without this the bed's bumps
    // came up as flat scraps of grass all over the shallows.
    let proud = y - (river_level - 0.35);
    if basin > 0.0 && proud > 0.0 { y -= proud * smooth(0.02, 0.14, basin) * (1.0 - smooth(0.2, 0.6, rock)) * smooth(3.0, 1.5, proud); }
    // Anchor the stones in the bed before filling it. Keep the centre
    // and shallow margins in the same field, tapering out on dry land.
    let rapids = st.glacial * st.boulders.min(1.0) * (1.0 - bench) * channel * smooth(0.96, 0.52, bank);
    let mut cap = 0.0;
    if rapids > 0.0 {
        let height = river_stone(Vec2::new(x, z), cut);
        y += rapids * (river_level + height - y).max(0.0);
        cap = rapids * smooth(-0.15, 0.04, height);
        rock = rock.max(cap);
    }
    // A lake's bank climbs about one in four.
    let shore = (ch - ch_w).abs().min(if basin > 0.0 { 4.0 * (river_level - y).abs() } else { f32::MAX });
    let lake = if basin > 0.0 { (river_level - y).max(0.0) } else { 0.0 };
    let water_r = if ch < ch_w { (river_level - y).max(0.0) } else { 0.0 };
    let water_s = if stream_line < 1.2 && notch > 0.0 { (stream_level - y).max(0.0) * notch } else { 0.0 };
    let water = (water_r.max(water_s) * channel).max(water_d).max(water_p).max(lake);
    // The water a fine mesh would hold, as a share of each cell: ditches,
    // stream beds and the river's channel (half-widths where the carved
    // beds hold water). Wet banks narrower than the cell blend the same way.
    // At full detail the stones themselves break the surface. A residual
    // layer of the distant film would paint water over their dry caps.
    let river_film = seen(ch, 0.5 * ch_w, cut) * (1.0 - st.glacial * fade(1.0, cut));
    let film = (st.ditches * flat * seen(ditch, 1.2, cut)).max(streams_here * seen(stream_line, 1.0, cut)).max(river_film) * (1.0 - cap);
    let wet_far = ((1.0 - rf) * seen(ch, ch_w + 4.5, cut)).max(streams_here * (1.0 - fade(sw, cut)) * seen(stream_line, 4.5, cut));

    let mut pos = Vec3::new(x, y + water, z);
    if rock > 0.0 && steep > 0.0 {
        let layer = y / 5.5 + 2.0 * noised(p * 5.0, sd(5)).x + 0.8 * noised(p * 24.0, sd(5)).x;
        let t = layer - layer.floor();
        let ledge = smooth(0.0, 0.18, t) * (1.0 - smooth(0.45, 1.0, t)) - 0.35;
        let push = 1.8 * smooth(0.8, 0.6, up) * ledge * fade(5.5, cut) * smooth(-0.3, 0.3, noised(p * 8.0, sd(24)).x) * (1.0 - bc);
        pos.x -= g.x / steep * push;
        pos.z -= g.y / steep * push;
    }
    // Snow follows the broad slope, so ledges and steps do not stripe it;
    // only sheer walls stay bare.
    let snow = smooth(st.snow_line - 150.0, st.snow_line + 150.0, y + 120.0 * noised(p * 12.0, sd(19)).x)
        * smooth(0.5, 0.7, up0) * smooth(0.35, 0.55, up);
    let wet = smooth(8.0, 1.0, near_wet).max(wet_d).max(smooth(0.0, 0.3, water_p)).max(wet_far).max(smooth(0.0, 0.2, basin));
    let mut flow = Vec2::ZERO;
    if water > 0.0 && lake == 0.0 && bench < 1.0 && water > water_d.max(water_p) {
        // The broad slope estimate holds the alpine mask constant for
        // erosion. Its derivative matters for water running off a massif.
        let t = (alpine_mask / 0.45).clamp(0.0, 1.0);
        let region_grad = Vec2::new(region_a.y + region_b.y, region_a.z + region_b.z) * 0.25;
        let mask_grad = Vec2::new(massif.y, massif.z) * 0.15 + region_grad * 0.3;
        let runoff = mask_grad * (6.0 * t * (1.0 - t) * smooth(0.0, 0.1, st.peaks) * rise / (0.45 * BASE));
        // Differentiate the bent centre lines through the domain warp.
        // The channel is tangent to a contour of signed bank distance.
        let wx = Vec2::new(warp_x.y, warp_x.z);
        let wz = Vec2::new(warp_z.y, warp_z.z);
        let mut bank_normal = sn * 2.1 + (wx * sn.x + wz * sn.y) * 0.9;
        let mut fall = -(g0 + runoff);
        if water_r >= water_s {
            let r = Vec2::new(river_n.y, river_n.z);
            let valley = (r * 0.7 + (wx * r.x + wz * r.y) * 0.45) / (r.length() * 0.7 + BASE * 1e-6);
            let curve = Vec2::new(bend.y, bend.z) * 9.0 + (wx * bend.y + wz * bend.z) * 1.5;
            let turn_grad = Vec2::new(turn.y, turn.z) * 86.0 + (wx * turn.y + wz * turn.z) * 1.5;
            bank_normal = valley - curve * (0.7 * floor_w / BASE) - turn_grad / BASE;
            fall = -(gl + duplift + runoff);
        }
        flow = current(Vec2::new(-bank_normal.y, bank_normal.x), fall) * mix(0.55, 1.0, smooth(0.0, 0.42, water));
    }
    let rapids = if water_r >= water_s && lake == 0.0 { rapids } else { 0.0 };
    Sample { pos, up, rock, scree: scree.clamp(0.0, 1.0), wet, water, film, moor, snow, amp, tors: tor_amp, current: flow, shore, channel: if inactive < 2.0 { offset - turn.x } else { f32::MAX }, river_level, rapids }
}

/// Ground height under world (x, z) at full detail, for physics. The strata
/// move points sideways, so the surface point above (x, z) is found by a
/// few fixed-point steps on the ground coordinates.
pub fn height(x: f32, z: f32, seed: u32, style: &Style) -> f32 {
    let (mut u, mut v) = (x, z);
    let mut s = eval(u, v, 0.0, seed, style);
    for _ in 0..4 {
        u += x - s.pos.x;
        v += z - s.pos.z;
        s = eval(u, v, 0.0, seed, style);
    }
    s.pos.y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_finite() {
        for i in 0..2000 {
            let x = (i as f32 * 37.3) % 20000.0 - 10000.0;
            let z = (i as f32 * 91.7) % 20000.0 - 10000.0;
            let a = eval(x, z, 0.0, 7, &Style::default());
            assert_eq!(a, eval(x, z, 0.0, 7, &Style::default()));
            assert!(a.pos.is_finite() && a.pos.y.abs() < MAX_ABS_HEIGHT, "{a:?}");
            assert!(a.current.is_finite() && a.current.length() <= 6.0);
            if a.water == 0.0 { assert_eq!(a.current, Vec2::ZERO); }
            assert!((a.pos.x - x).abs() <= MAX_PUSH && (a.pos.z - z).abs() <= MAX_PUSH);
        }
    }

    #[test]
    fn swiss_lake_stays_level_and_still_at_distance() {
        let st = Style::swiss();
        // A 210 m by 110 m crossing of the basin, including the old river bed.
        for cut in [0.0, 0.5, 2.0, 8.0, 32.0] {
            for z in (60..=170).step_by(10) {
                for x in (-880..=-670).step_by(10) {
                    let s = eval(x as f32, z as f32, cut, 115, &st);
                    assert!(s.water > 2.0 && (s.pos.y - 112.0).abs() < 0.001, "cut {cut}, {s:?}");
                    assert_eq!(s.current, Vec2::ZERO);
                }
            }
        }
        assert_eq!(eval(1136.0, -113.0, 0.0, 115, &st).water, 0.0);
    }

    #[test]
    fn stones_in_rapids_break_the_surface_and_leave_a_flowing_channel() {
        let st = Style::swiss();
        let clear = Style { boulders: 0.0, ..st };
        // A deep run and a shallow bar in each of two valleys. Use the
        // wake centres to guard against drift between water and geometry.
        for (ix, iz) in [(77, 294), (76, 296), (391, 415), (392, 413)] {
            let (p, radius, strength) = river_obstacle(ix, iz);
            assert!(strength > 0.0);
            for cut in [0.0625, 0.25] {
                let water = eval(p.x, p.y, cut, 115, &clear);
                let stone = eval(p.x, p.y, cut, 115, &st);
                assert!(water.water > 0.2 && water.current.length() > 0.5);
                assert!((0.3..1.1).contains(&(stone.pos.y - water.pos.y)), "{stone:?}");
                assert!(stone.rock > 0.9 && stone.water == 0.0 && stone.film == 0.0);
                assert_eq!(stone.current, Vec2::ZERO);
                let side = water.current.normalize().perp() * (1.5 * radius);
                assert!([p + side, p - side].iter().any(|q| {
                    let s = eval(q.x, q.y, cut, 115, &st);
                    s.water > 0.1 && s.current.dot(water.current) > 0.0
                }), "blocked at {p:?}");
            }
        }
    }

    #[test]
    fn swiss_current_follows_the_channel_and_accelerates_down_steeper_reaches() {
        let at = |p: Vec2| eval(p.x, p.y, 0.25, 115, &Style::swiss());
        // A tributary followed by three reaches of increasing grade.
        let mut last = (0.0, 0.0);
        for (x, z) in [(688.0, -500.0), (908.0, 875.0), (472.0, 1760.0), (-1550.0, -500.0)] {
            let p = Vec2::new(x, z);
            let v = at(p).current;
            let d = 2.0 * v.normalize();
            let (a, b) = (at(p - d), at(p + d));
            let grade = (a.pos.y - b.pos.y) / 4.0;
            assert!(a.water > 0.2 && b.water > 0.2);
            assert!(a.current.dot(v) > 0.0 && b.current.dot(v) > 0.0);
            assert!(grade > last.0 && v.length() > last.1, "({x}, {z}) grade {grade}, flow {v:?}");
            last = (grade, v.length());
        }
    }

    #[test]
    fn swiss_ridge_keeps_relief_and_exposed_faces_at_distance() {
        // North-south across the crest in the Swiss 115 mountain view.
        // Measure departures from a 60 m chord, ignoring the overall tilt.
        for cut in [16.0, 32.0, 64.0] {
            let profile: [Sample; 100] = std::array::from_fn(|i| {
                eval(7794.0, 1090.0 + 6.0 * i as f32, cut, 115, &Style::swiss())
            });
            let relief = profile.windows(11).map(|w| {
                (w[5].pos.y - 0.5 * (w[0].pos.y + w[10].pos.y)).abs()
            }).sum::<f32>() / 90.0;
            let faces = profile.iter().filter(|s| s.up < 0.7 && s.rock > 0.3).count();
            assert!(relief > 5.0 && relief < 16.0, "cut {cut}, relief {relief}");
            assert!(faces >= 8 && faces < 60, "cut {cut}, exposed faces {faces}");
        }
    }

    #[test]
    fn shelf_vertices_stay_put_through_near_splits() {
        // Swiss meadow approach. Compare shared world points, as a
        // change in mean colour can miss a rising or receding face.
        let st = Style::swiss();
        let mut points = 0;
        for i in 0..48 {
            for j in 0..32 {
                let x = 1432.0 + 0.5 * i as f32;
                let z = -1543.0 + 0.5 * j as f32;
                let fine = eval(x, z, 0.0625, 115, &st);
                if fine.rock < 0.5 { continue; }
                points += 1;
                for cut in [0.125, 0.25, 0.5] {
                    let s = eval(x, z, cut, 115, &st);
                    assert!(s.pos.distance(fine.pos) < 0.001, "shelf moved at {x},{z}, cut {cut}");
                    assert!((s.rock - fine.rock).abs() < 0.001, "exposure at {x},{z}, cut {cut}");
                }
            }
        }
        assert!(points > 500, "only {points} shelf points");
    }

    #[test]
    fn boulder_coverage_does_not_grow_with_the_mesh() {
        // Integrate over the same ground for each cut, independent of
        // the patch grid. A missed vertex should not decide this test.
        let area = |cut| {
            let mut sum = 0.0;
            for x in -128..128 {
                for z in -128..128 {
                    let (_, cover) = boulders(x as f32 * 0.5, z as f32 * 0.5, 0.25, cut, 115);
                    sum += cover;
                }
            }
            sum * 0.25
        };
        let full = area(0.05);
        assert!(full > 0.0);
        for cut in [0.5, 1.0, 2.0, 4.0] {
            let coarse = area(cut);
            assert!(coarse <= 1.05 * full, "cut {cut}: {coarse} vs {full}");
            if cut <= 1.0 { assert!(coarse > 0.85 * full, "cut {cut}: {coarse} vs {full}"); }
        }
        assert_eq!(area(8.0), 0.0);
    }

    #[test]
    fn boulder_height_is_additive_on_dry_ground() {
        let st = Style { mountains: 0.0, hills: 0.1, rivers: 0.0, streams: 0.0, boulders: 8.0, ..Style::default() };
        let soil = Style { boulders: 0.0, ..st };
        let mut raised = 0;
        for i in 0..4096 {
            let x = (i % 64) as f32 * 1.75;
            let z = (i / 64) as f32 * 1.75;
            let a = eval(x, z, 0.05, 115, &st);
            let b = eval(x, z, 0.05, 115, &soil);
            // The tallest cap has a radius of 1.9 m and a height of 0.42 radii.
            let delta = a.pos.y - b.pos.y;
            assert!((-0.001..=0.80).contains(&delta), "height change {delta} at {x},{z}");
            if delta > 0.01 { raised += 1; }
        }
        assert!(raised > 0);
    }

    /// The biome terms (dunes, ditches, ponds, glacial valleys) on CPU and GPU:
    /// heights, water and flow agree at nearly every point (last bits may flip a
    /// threshold), at full detail and at a coarse cut.
    #[test]
    fn biome_shapes_match_on_gpu() {
        use wgpu::util::DeviceExt;
        let Ok(gpu) = crate::Gpu::new() else { return };
        let shader = format!("{}\n{}", WGSL, r#"
struct Params { seed: u32, cut: f32, pad0: u32, pad1: u32, style: TerrainStyle };
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> points: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x >= arrayLength(&points) { return; }
    let s = terrain_eval(points[gid.x].x, points[gid.x].y, params.cut, params.seed, params.style);
    out[2u * gid.x] = vec4<f32>(s.pos.y, s.water, s.wet, s.film);
    out[2u * gid.x + 1u] = vec4<f32>(s.current, s.rock, s.rapids);
}"#);
        let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(shader.into()) });
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module,
            entry_point: Some("main"), compilation_options: Default::default(), cache: None });
        let points: Vec<[f32; 2]> = (0..4096).map(|i| [(i % 64) as f32 * 13.7 - 400.0, (i / 64) as f32 * 11.3 - 300.0]).collect();
        // The F7 rapids and the F8 lake, including both shorelines.
        let swiss: Vec<[f32; 2]> = (0..4096).map(|i| {
            let x = (i % 64) as f32;
            let z = ((i / 64) % 32) as f32;
            if i < 2048 { [456.0 + x * 0.5, 1744.0 + z] }
            else { [-1024.0 + x * 10.0, -40.0 + z * 12.0] }
        }).collect();
        let styles = [Style { dunes: 1.0, rivers: 0.0, streams: 0.0, mountains: 0.3, ..Style::default() },
            Style { ditches: 1.0, mountains: 0.0, peaks: 0.0, hills: 0.04, ..Style::default() },
            Style { ditches: 1.0, rivers: 1.0, streams: 0.9, mountains: 0.0, peaks: 0.0, hills: 0.04, ..Style::default() },
            Style { ponds: 1.0, mountains: 0.1, peaks: 0.0, hills: 0.5, ..Style::default() },
            Style::swiss()];
        for (k, style) in styles.iter().enumerate() {
            let (seed, points) = if style.glacial > 0.0 { (115u32, &swiss) } else { (7u32, &points) };
            for cut in [0.5f32, 8.0] {
                let mut params = bytemuck::bytes_of(&[seed, cut.to_bits(), 0, 0]).to_vec();
                params.extend_from_slice(bytemuck::bytes_of(style));
                let params = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM });
                let input = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(points), usage: wgpu::BufferUsages::STORAGE });
                let size = (points.len() * 32) as u64;
                let output = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
                let read = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
                let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: input.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: output.as_entire_binding() }] });
                let mut enc = gpu.device.create_command_encoder(&Default::default());
                {
                    let mut pass = enc.begin_compute_pass(&Default::default());
                    pass.set_pipeline(&pipeline);
                    pass.set_bind_group(0, &bind, &[]);
                    pass.dispatch_workgroups((points.len() as u32).div_ceil(64), 1, 1);
                }
                enc.copy_buffer_to_buffer(&output, 0, &read, 0, size);
                gpu.submit([enc.finish()]);
                read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
                let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
                let got: Vec<[f32; 8]> = bytemuck::cast_slice(&read.slice(..).get_mapped_range().unwrap()).to_vec();
                let (mut agree, mut wet, mut flowing) = (0, 0, 0);
                for (p, g) in points.iter().zip(&got) {
                    let c = eval(p[0], p[1], cut, seed, style);
                    let velocity = Vec2::new(g[4], g[5]);
                    if (g[0] - c.pos.y).abs() < 0.05 && (g[1] - c.water).abs() < 0.05 && (g[2] - c.wet).abs() < 0.02
                        && (g[3] - c.film).abs() < 0.02 && velocity.distance(c.current) < 0.05
                        && (g[6] - c.rock).abs() < 0.05 && (g[7] - c.rapids).abs() < 0.02 { agree += 1; }
                    if c.water > 0.01 { wet += 1; }
                    if velocity.length() > 0.1 { flowing += 1; }
                }
                assert!(agree * 100 >= points.len() * 99, "style {k} cut {cut}: {agree} of {} agree", points.len());
                // The shapes are there: dunes raise the ground, ditches and ponds hold water.
                if k > 0 && cut < 1.0 { assert!(wet > 20, "style {k}: {wet} wet points"); }
                if style.glacial > 0.0 && cut < 1.0 { assert!(flowing > 100, "only {flowing} points in the rapids"); }
            }
        }
    }

    /// Ditches, streams and rivers keep their share of water at every cut:
    /// a coarse patch draws them as a fainter, wider film rather than
    /// dropping them, so they do not pop in where the mesh gets fine.
    #[test]
    fn water_keeps_its_share_at_every_cut() {
        let st = Style { mountains: 0.0, peaks: 0.0, hills: 0.04, rivers: 1.0, streams: 0.9, rocks: 0.0, boulders: 0.0,
            moor: 0.05, ditches: 1.0, ..Style::default() };
        let share = |cut: f32| {
            let mut sum = 0.0f64;
            for j in 0..300 { for i in 0..300 {
                let s = eval(i as f32 * 3.3 + 0.3, j as f32 * 3.1 + 0.7, cut, 7, &st);
                sum += (s.water.max(0.04 * s.film) / 0.04).min(1.0) as f64;
            }}
            sum / 90000.0
        };
        let near = share(0.25);
        assert!(near > 0.02, "polder has water: {near}");
        for cut in [0.5f32, 1.0, 2.0, 4.0, 8.0, 16.0] {
            let s = share(cut);
            assert!(s > 0.75 * near && s < 1.4 * near, "cut {cut}: water share {s} against {near} near");
        }
    }

    #[test]
    fn coarse_cut_drops_detail_smoothly() {
        let fine = eval(123.4, -567.8, 0.0, 3, &Style::default());
        let coarse = eval(123.4, -567.8, 64.0, 3, &Style::default()).pos.y;
        assert!((fine.pos.y - coarse).abs() < 0.1 * fine.amp);
    }
}
