//! Falling-sand cells (`cells` in Luau): a side-view world of small square
//! cells that sand, water, lava, gas and fire move through, drawn as 3D
//! chunk meshes. Luau decides (materials, reactions, what a chunk holds, who
//! digs where); this file computes (the simulation, collision queries,
//! light and the chunk meshes). Documented for game authors in
//! starter/types.d.luau and engine/docs/warp-cli.md ("Cells").
//!
//! The world is `width` x `height` cells of `size` metres, cell (0, 0) at
//! the origin, y up, in chunks of 64 x 64 cells. A chunk exists once the
//! game fills it (`cells.fill`, usually from a coarse tile grid that is
//! roughened here so nothing looks square). Only chunks where something
//! moved last tick are simulated, and only the dirty rectangle inside them,
//! so a settled world costs nothing.
//!
//! Deterministic: every random choice hashes (x, y, tick), and chunks run
//! bottom to top in a fixed order.
use render::cluster::Vertex;

mod sheets;

pub const CHUNK: i32 = 64;
const N: usize = (CHUNK * CHUNK) as usize;
const MAX_STREAM_DEPTH: i32 = 12;
/// Light and back walls are kept per block of 8 x 8 cells.
pub const BLOCK: i32 = 8;
const BPC: i32 = CHUNK / BLOCK;

pub const WALK_SOLID: u8 = 1;
pub const WALK_PLATFORM: u8 = 2;
pub const WALK_LADDER: u8 = 4;
pub const WALK_DOOR: u8 = 8;
pub const WALK_LIQUID: u8 = 16;
pub const WALK_HURT: u8 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind { #[default] Air, Solid, Powder, Liquid, Gas, Fire }

#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub kind: Kind,
    pub density: f32,
    /// 0..255: what it takes to dig (`cells.circle` `hard`).
    pub hard: u8,
    /// Liquids: how far sideways a cell may run in one tick.
    pub flow: u8,
    /// 0..1: light it gives off.
    pub emit: f32,
    /// Ticks it lasts (random in min..=max), then it becomes `to`. 0: forever.
    pub life: (u8, u8),
    pub to: u8,
    /// Chance per tick that fire next to it sets it alight (it becomes `fire`).
    pub burns: f32,
    pub fire: u8,
    pub walk: u8,
    /// Front face z (the back is at -0.5 m).
    pub front: f32,
    /// When filled: this material with air within `depth` cells above becomes `mat`.
    pub skin: Option<(u8, u8)>,
    /// Filled from a coarse grid without roughening (built things).
    pub crisp: bool,
    /// Trim convex corners exposed to air in the mesh of a solid material.
    pub bevel: bool,
    /// In paper mode, shape this liquid into continuous sheets with thin rims.
    pub paper_stream: bool,
    /// What a flying grain of it becomes when it lands (0: itself).
    pub debris: u8,
}

impl Default for Material {
    fn default() -> Self {
        Material { kind: Kind::Air, density: 0.0, hard: 0, flow: 0, emit: 0.0, life: (0, 0), to: 0, burns: 0.0, fire: 0,
            walk: 0, front: 0.5, skin: None, crisp: false, bevel: false, paper_stream: false, debris: 0 }
    }
}

impl Material {
    pub fn visible(&self) -> bool { self.kind != Kind::Air }
    /// Hides what is behind it (side faces are drawn against what is not).
    fn opaque(&self) -> bool { matches!(self.kind, Kind::Solid | Kind::Powder) }
    fn moves(&self) -> bool { matches!(self.kind, Kind::Powder | Kind::Liquid | Kind::Gas) }
}

/// A cell in flight: thrown out by a blast or sprayed. It lands as its
/// material (or the material's `debris`) where it hits something.
#[derive(Clone, Copy, Debug)]
pub struct Grain { pub x: f32, pub y: f32, pub vx: f32, pub vy: f32, pub mat: u8, pub age: f32, paper_seed: f32 }

impl Grain {
    /// Thin dense clouds using a permanent draw choice for each grain.
    /// Large stream plates need fewer representatives than narrow strips.
    fn show_paper(&self, material: &Material) -> bool {
        let keep = match material.kind {
            Kind::Liquid if material.paper_stream => 5,
            Kind::Fire => 25, Kind::Gas => 48, Kind::Liquid => 63, _ => 86,
        };
        (self.paper_seed * 16_777_216.0) as u32 & 255 < keep
    }
}

const WATER_SECTIONS: usize = 5;
const WATER_PLATE_QUADS: usize = 2 * (WATER_SECTIONS - 1);

/// Overlapping hand-cut waves. Five cross sections per sheet trace a broad
/// crest falling away into tapered tips. The backing peeks out at the heel.
fn airborne_water_plates(out: &mut Vec<Vertex>, center: [f32; 3], cell: f32, uv: [f32; 2], g: &Grain) {
    use glam::{Quat, Vec3, vec3};
    let bits = (g.paper_seed * 16_777_216.0) as u32;
    let a = ((bits >> 8) & 255) as f32 / 255.0;
    let b = (bits >> 16) as f32 / 255.0;
    let ripple = (a * std::f32::consts::TAU + g.age * (4.0 + b * 3.0)).sin();
    let angle = g.vy.atan2(g.vx) + (a - 0.5) * 0.75 + 0.17 * ripple;
    let turn = Quat::from_rotation_z(angle) * Quat::from_rotation_y(0.23 * ripple);
    let length = cell * (2.65 + 1.15 * b);
    let width = cell * (1.24 + 0.72 * a);
    let depth = 0.13 * cell;
    let point = |x, y, z| Vec3::from_array(center) + turn * vec3(x * length, y * width, z * depth);
    // (along the sheet, upper edge, lower edge). The displaced crest and
    // asymmetric shoulder keep the profile from reading as a pointed oval.
    let cut: [(f32, f32, f32); WATER_SECTIONS] = [
        (-1.12, -0.26, -0.32),
        (-0.70 + 0.11 * a, 0.39 + 0.26 * b, -0.49),
        (-0.10 + 0.20 * b, 0.97, -0.52 - 0.14 * a),
        (0.50 + 0.10 * a, 0.71 - 0.12 * b, -0.06 + 0.15 * b),
        (1.09, -0.13 + 0.12 * a, -0.21 + 0.12 * a),
    ];
    for (back, code) in [(false, 0.0), (true, 2.0)] {
        let sections = cut.map(|(x, top, bottom)| {
            let (x, lift, z) = if back {
                (0.90 * x - 0.22, -0.26 - 0.14 * x, -0.45)
            } else {
                (x, 0.0, 0.29)
            };
            [point(x, bottom + lift, z), point(x, top + lift, z + 0.12 * (1.0 - x * x))]
        });
        for edge in sections.windows(2) {
            let corners = [edge[0][0], edge[1][0], edge[1][1], edge[0][1]];
            let n = (corners[2] - corners[0]).cross(corners[3] - corners[1]).normalize();
            for p in corners {
                out.push(Vertex { pos: p.to_array(), normal: n.to_array(), uv: [uv[0] + code, uv[1]] });
            }
        }
    }
}

/// The two stock faces can run across a creased chip or along a bent
/// ribbon. Every cut and angular velocity is fixed at birth.
fn paper_faces(
    out: &mut Vec<Vertex>, center: [f32; 3], cell: f32, kind: Kind, uv: [f32; 2],
    seed: f32, age: f32, velocity: [f32; 2],
) {
    use glam::{Quat, Vec3, vec3};
    let grain = (seed * 16_777_216.0) as u32;
    let a = ((grain >> 8) & 255) as f32 / 255.0;
    let b = (grain >> 16) as f32 / 255.0;
    let phase = a * std::f32::consts::TAU;
    let flutter = (phase + age * (4.0 + 4.0 * b)).sin();
    let tilt = Quat::from_rotation_y(0.65 * flutter);
    let flowing = matches!(kind, Kind::Liquid | Kind::Fire | Kind::Gas);
    let (faces, roll) = if flowing {
        // Three alternating cross sections make a curl, with a bias-cut
        // end. Water has a heavier leading end, fire peels away to a tip.
        let (width, length, curl, heel, tip) = match kind {
            Kind::Fire => (0.33 + 0.30 * a, 1.65 + 0.72 * b, 0.69, 0.66, 0.045),
            Kind::Gas => (0.48 + 0.39 * a, 1.62 + 1.02 * b, 0.88, 0.45, 0.22),
            _ => (0.45 + 0.30 * a, 1.33 + 1.06 * b, 0.41, 0.08, 0.56),
        };
        let bend = curl * (0.72 + 0.28 * flutter) * if grain & 256 == 0 { -1.0 } else { 1.0 };
        let heel_center = vec3(-0.65 * bend, -0.91 * length, -0.12);
        let waist = vec3(bend, -0.13 * length, 0.27);
        let tip_center = vec3(-0.60 * bend, length, -0.16);
        let heel_edge = vec3(heel * width, -0.16 * heel, -0.19 * heel);
        let middle_edge = vec3(width, 0.16 * (a - 0.5), 0.20);
        let tip_edge = vec3(tip * width, (0.10 + 0.16 * b) * tip, -0.18 * tip);
        let first = [heel_center + heel_edge, waist + middle_edge, waist - middle_edge, heel_center - heel_edge];
        let next = [waist + middle_edge, tip_center + tip_edge, tip_center - tip_edge, waist - middle_edge];
        let heading = velocity[1].atan2(velocity[0]) - std::f32::consts::FRAC_PI_2;
        ([first, next], heading + (a - 0.5) * 0.45 + 0.24 * flutter)
    } else {
        // Alternate a broad deckle-edged tab with a narrow triangular tear.
        // A notch in the top of the shared crease breaks the hexagon outline.
        let width = 1.05 + 0.73 * a;
        let length = 1.10 + 0.92 * b;
        let notched = grain & 512 == 0;
        let toe = vec3((a - 0.5) * 0.34, -length * (0.62 + 0.30 * a), 0.12);
        let seam = vec3((b - 0.5) * 0.46, length * if notched { 0.27 } else { 1.0 }, 0.33);
        let left = [vec3(-width, length * (-0.78 + 0.53 * b), -0.29), toe, seam,
            vec3(-width * (0.69 + 0.24 * a), length * (0.69 + 0.26 * b), -0.18)];
        let right = [toe, vec3(width * (0.50 + 0.30 * b), -length, -0.26),
            vec3(width * (0.72 + 0.28 * a), length * if notched { 0.75 } else { 0.35 }, -0.37), seam];
        ([left, right], phase + age * (2.4 + 2.4 * b) * if notched { 1.0 } else { -1.0 })
    };
    let rotation = Quat::from_rotation_z(roll) * tilt;
    let origin = Vec3::from_array(center);
    for (face, code) in faces.iter().zip([0.0, 2.0]) {
        let normal = rotation * (face[2] - face[0]).cross(face[3] - face[1]).normalize();
        for point in face {
            let pos = origin + rotation * (*point * cell);
            out.push(Vertex { pos: pos.to_array(), normal: normal.to_array(), uv: [uv[0] + code, uv[1]] });
        }
    }
}

pub const MAX_GRAINS: usize = 6000;
const GRAIN_GRAVITY: f32 = 22.0;
const GRAIN_LIFE: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct React { pub other: u8, pub to: u8, pub other_to: u8, pub chance: f32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect { x0: i32, y0: i32, x1: i32, y1: i32 }
impl Rect {
    const EMPTY: Rect = Rect { x0: CHUNK, y0: CHUNK, x1: -1, y1: -1 };
    fn empty(&self) -> bool { self.x0 > self.x1 }
    fn add(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.x0 = self.x0.min(x0.max(0)); self.y0 = self.y0.min(y0.max(0));
        self.x1 = self.x1.max(x1.min(CHUNK - 1)); self.y1 = self.y1.max(y1.min(CHUNK - 1));
    }
}

struct Chunk {
    mat: Box<[u8; N]>,
    life: Box<[u8; N]>,
    clock: Box<[u8; N]>,
    /// Back wall per block (0: none).
    wall: [u8; (BPC * BPC) as usize],
    awake: Rect,
    mesh_dirty: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats { pub chunks: usize, pub active: usize, pub moved: u64, pub meshed: u64, pub quads: usize, pub dropped: u64, pub step_us: u64, pub grains: usize, pub landed: u64 }

pub struct Cells {
    pub w: i32,
    pub h: i32,
    pub size: f32,
    /// Draw loose powder, gas, fire and liquid cells as thin sheets.
    pub paper_scraps: bool,
    cw: i32,
    ch: i32,
    chunks: Vec<Option<Box<Chunk>>>,
    pub mats: Vec<Material>,
    reacts: Vec<Vec<React>>,
    /// Ground height (metres) per block column for chunks not filled yet,
    /// so caves under them are dark before they exist.
    hint: Vec<f32>,
    tick: u32,
    stamp: u8,
    pub grains: Vec<Grain>,
    /// Only materials drawn with cells.sheets need a history of the current.
    sheet_flows: std::collections::BTreeMap<u8, sheets::Flow>,
    pub stats: Stats,
}

fn hash(x: i32, y: i32, t: u32, salt: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ t.wrapping_mul(0xcb1a_b31f) ^ salt.wrapping_mul(0x1656_67b1);
    h ^= h >> 15; h = h.wrapping_mul(0x2c1b_3c6d); h ^= h >> 12; h = h.wrapping_mul(0x297a_2d39); h ^= h >> 15;
    h
}
fn chance(x: i32, y: i32, t: u32, salt: u32) -> f32 { (hash(x, y, t, salt) >> 8) as f32 / (1u32 << 24) as f32 }

/// Smooth value noise, about one bump per `scale` cells.
fn vnoise(x: f32, y: f32, salt: u32) -> f32 {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - ix as f32, y - iy as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let v = |a: i32, b: i32| chance(a, b, 0, salt) * 2.0 - 1.0;
    let (u, w) = (s(fx), s(fy));
    let a = v(ix, iy) + (v(ix + 1, iy) - v(ix, iy)) * u;
    let b = v(ix, iy + 1) + (v(ix + 1, iy + 1) - v(ix, iy + 1)) * u;
    a + (b - a) * w
}

impl Default for Cells {
    fn default() -> Self { Cells::new(0, 0, 0.125) }
}

impl Cells {
    pub fn new(w: i32, h: i32, size: f32) -> Cells {
        let (cw, ch) = ((w + CHUNK - 1) / CHUNK, (h + CHUNK - 1) / CHUNK);
        let mut chunks = Vec::new();
        chunks.resize_with((cw * ch).max(0) as usize, || None);
        let mut mats = vec![Material::default(); 256];
        mats[0] = Material { front: -0.5, ..Default::default() };
        Cells { w, h, size, paper_scraps: false, cw, ch, chunks, mats, reacts: vec![Vec::new(); 256], hint: vec![f32::MIN; ((w + BLOCK - 1) / BLOCK).max(0) as usize],
            tick: 0, stamp: 1, grains: Vec::new(), sheet_flows: Default::default(), stats: Stats::default() }
    }

    pub fn chunk_count(&self) -> (i32, i32) { (self.cw, self.ch) }

    pub fn define(&mut self, id: u8, m: Material) {
        if m.front != self.mats[id as usize].front && self.stats.chunks != 0 {
            // Side faces in adjacent chunks also depend on a material's depth.
            let affected: Vec<_> = self.chunks.iter().enumerate()
                .filter(|(_, c)| c.as_ref().is_some_and(|c| c.mat.contains(&id)))
                .map(|(i, _)| (i as i32 % self.cw, i as i32 / self.cw)).collect();
            for (x, y) in affected {
                for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if let Some(i) = self.index(x+dx, y+dy) && let Some(c) = &mut self.chunks[i] { c.mesh_dirty = true; }
                }
            }
        }
        if m.kind != Kind::Liquid { self.sheet_flows.remove(&id); }
        self.mats[id as usize] = m;
    }
    pub fn react(&mut self, a: u8, r: React) {
        let list = &mut self.reacts[a as usize];
        list.retain(|x| x.other != r.other);
        list.push(r);
    }
    pub fn set_hint(&mut self, heights: &[f32]) {
        for (i, h) in heights.iter().enumerate().take(self.hint.len()) { self.hint[i] = *h; }
    }

    fn index(&self, cx: i32, cy: i32) -> Option<usize> {
        (cx >= 0 && cy >= 0 && cx < self.cw && cy < self.ch).then(|| (cy * self.cw + cx) as usize)
    }
    pub fn filled(&self, cx: i32, cy: i32) -> bool { self.index(cx, cy).is_some_and(|i| self.chunks[i].is_some()) }

    /// The material at cell (x, y); None outside the world or in a chunk not filled yet.
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Option<u8> {
        let i = self.index(x.div_euclid(CHUNK), y.div_euclid(CHUNK))?;
        let c = self.chunks[i].as_ref()?;
        Some(c.mat[(y.rem_euclid(CHUNK) * CHUNK + x.rem_euclid(CHUNK)) as usize])
    }

    /// Wake the cells around (x, y) for the next tick.
    fn wake(&mut self, x: i32, y: i32) {
        for (cx, cy) in [((x - 1).div_euclid(CHUNK), (y - 1).div_euclid(CHUNK)), ((x + 1).div_euclid(CHUNK), (y - 1).div_euclid(CHUNK)),
            ((x - 1).div_euclid(CHUNK), (y + 1).div_euclid(CHUNK)), ((x + 1).div_euclid(CHUNK), (y + 1).div_euclid(CHUNK))] {
            let Some(i) = self.index(cx, cy) else { continue };
            if let Some(c) = self.chunks[i].as_mut() {
                let (ox, oy) = (cx * CHUNK, cy * CHUNK);
                c.awake.add(x - 1 - ox, y - 1 - oy, x + 1 - ox, y + 1 - oy);
            }
        }
    }

    fn mark_mesh(&mut self, x: i32, y: i32) {
        // A change on a chunk edge also changes the neighbour's side faces and light.
        let (cx, cy) = (x.div_euclid(CHUNK), y.div_euclid(CHUNK));
        let (lx, ly) = (x.rem_euclid(CHUNK), y.rem_euclid(CHUNK));
        // A scrap can comprise a pair. An edit up to two cells inside this
        // chunk may turn that pair back into a sheet and cover a neighbour's wall.
        let scraps = self.paper_scraps;
        let margin = if scraps { 2 } else { 0 };
        // A change in the floor or depth of a suspended column can alter
        // its surface in the chunk above or below.
        let mut y_margin = margin;
        if scraps && (ly <= MAX_STREAM_DEPTH+1 || ly >= CHUNK-2-MAX_STREAM_DEPTH)
            && [-1, 0, 1].iter().any(|dy| self.get(x, y+dy).is_some_and(|id| self.mats[id as usize].paper_stream)) {
            y_margin = MAX_STREAM_DEPTH+1;
        }
        let mut mark = |cx: i32, cy: i32| if let Some(i) = self.index(cx, cy) && let Some(c) = self.chunks[i].as_mut() { c.mesh_dirty = true };
        mark(cx, cy);
        let direction = |v, margin| if v <= margin { -1 } else if v >= CHUNK - 1 - margin { 1 } else { 0 };
        let (dx, dy) = (direction(lx, margin), direction(ly, y_margin));
        if dx != 0 { mark(cx + dx, cy); }
        if dy != 0 { mark(cx, cy + dy); }
        if scraps && dx != 0 && dy != 0 { mark(cx + dx, cy + dy); }
    }

    fn life_for(&self, m: u8, x: i32, y: i32) -> u8 {
        let (lo, hi) = self.mats[m as usize].life;
        if hi == 0 { return 0; }
        lo.max(1) + (hash(x, y, self.tick, 7) % (hi.saturating_sub(lo) as u32 + 1)) as u8
    }

    /// Put material `m` at cell (x, y). False outside filled chunks.
    pub fn set(&mut self, x: i32, y: i32, m: u8) -> bool {
        let life = self.life_for(m, x, y);
        let Some(i) = self.index(x.div_euclid(CHUNK), y.div_euclid(CHUNK)) else { return false };
        let Some(c) = self.chunks[i].as_mut() else { return false };
        let at = (y.rem_euclid(CHUNK) * CHUNK + x.rem_euclid(CHUNK)) as usize;
        if c.mat[at] == m { return true; }
        let lit = self.mats[c.mat[at] as usize].emit > 0.0 || self.mats[m as usize].emit > 0.0;
        c.mat[at] = m;
        c.life[at] = life;
        c.clock[at] = self.stamp;
        self.wake(x, y);
        self.mark_mesh(x, y);
        if lit {
            // Light reaches the chunks around.
            let (cx, cy) = (x.div_euclid(CHUNK), y.div_euclid(CHUNK));
            for dy in -1..=1 { for dx in -1..=1 {
                if let Some(j) = self.index(cx + dx, cy + dy) && let Some(n) = self.chunks[j].as_mut() { n.mesh_dirty = true; }
            } }
        }
        true
    }

    fn swap(&mut self, x: i32, y: i32, x2: i32, y2: i32) {
        let (Some(i), Some(j)) = (self.index(x.div_euclid(CHUNK), y.div_euclid(CHUNK)), self.index(x2.div_euclid(CHUNK), y2.div_euclid(CHUNK))) else { return };
        let a = (y.rem_euclid(CHUNK) * CHUNK + x.rem_euclid(CHUNK)) as usize;
        let b = (y2.rem_euclid(CHUNK) * CHUNK + x2.rem_euclid(CHUNK)) as usize;
        let stamp = self.stamp;
        let (am, al) = { let c = self.chunks[i].as_ref().unwrap(); (c.mat[a], c.life[a]) };
        let (bm, bl) = { let c = self.chunks[j].as_ref().unwrap(); (c.mat[b], c.life[b]) };
        if !self.sheet_flows.is_empty() {
            if let Some(flow) = self.sheet_flows.get_mut(&am) { flow.record(x, y, x2, y2); }
            if let Some(flow) = self.sheet_flows.get_mut(&bm) { flow.record(x2, y2, x, y); }
        }
        { let c = self.chunks[i].as_mut().unwrap(); c.mat[a] = bm; c.life[a] = bl; c.clock[a] = stamp; }
        { let c = self.chunks[j].as_mut().unwrap(); c.mat[b] = am; c.life[b] = al; c.clock[b] = stamp; }
        self.wake(x, y); self.wake(x2, y2);
        self.mark_mesh(x, y); self.mark_mesh(x2, y2);
        self.stats.moved += 1;
    }

    /// Can a cell of `m` move into the cell holding `t`?
    #[inline]
    fn enters(&self, m: &Material, t: Option<u8>) -> bool {
        let Some(t) = t else { return false };
        let d = &self.mats[t as usize];
        match d.kind {
            Kind::Air => true,
            Kind::Liquid | Kind::Gas => m.density > d.density && !(m.kind == Kind::Gas && d.kind == Kind::Liquid),
            _ => false,
        }
    }

    /// One tick of the simulation.
    pub fn step(&mut self) {
        let started = web_time::Instant::now();
        self.tick = self.tick.wrapping_add(1);
        self.stamp = (self.tick % 255) as u8 + 1;
        let mut work: Vec<(i32, i32, Rect)> = Vec::new();
        for cy in 0..self.ch {
            for cx in 0..self.cw {
                let i = (cy * self.cw + cx) as usize;
                if let Some(c) = self.chunks[i].as_mut() && !c.awake.empty() {
                    work.push((cx, cy, c.awake));
                    c.awake = Rect::EMPTY;
                }
            }
        }
        self.stats.active = work.len();
        for (cx, cy, r) in work {
            let (ox, oy) = (cx * CHUNK, cy * CHUNK);
            for ly in r.y0..=r.y1 {
                let flip = (ly + self.tick as i32) & 1 == 1;
                for k in 0..=(r.x1 - r.x0) {
                    let lx = if flip { r.x1 - k } else { r.x0 + k };
                    self.update(ox + lx, oy + ly);
                }
            }
        }
        self.step_grains(1.0 / 60.0);
        self.stats.step_us = started.elapsed().as_micros() as u64;
    }

    /// Fly the grains; each lands in the last free cell before what it hits.
    fn step_grains(&mut self, dt: f32) {
        let mut grains = std::mem::take(&mut self.grains);
        let s = self.size;
        grains.retain_mut(|g| {
            g.age += dt;
            if g.age > GRAIN_LIFE { return false; }
            let d = self.mats[g.mat as usize];
            let gas = d.kind == Kind::Gas || d.kind == Kind::Fire;
            g.vy -= if gas { -2.0 } else { GRAIN_GRAVITY } * dt;
            let drag = if gas { 3.0 } else { 0.4 };
            g.vx -= g.vx * drag * dt;
            g.vy -= g.vy * drag * dt;
            let (nx, ny) = (g.x + g.vx * dt, g.y + g.vy * dt);
            let steps = (((nx - g.x).abs().max((ny - g.y).abs())) / (s * 0.5)).ceil().max(1.0) as i32;
            let (mut px, mut py) = self.cell_of(g.x, g.y);
            for k in 1..=steps {
                let t = k as f32 / steps as f32;
                let (cx, cy) = self.cell_of(g.x + (nx - g.x) * t, g.y + (ny - g.y) * t);
                if (cx, cy) == (px, py) { continue; }
                let Some(m) = self.get(cx, cy) else { return false };
                if self.mats[m as usize].kind != Kind::Air {
                    // Land: in the free cell before, or the first free one above.
                    let to = if d.debris != 0 { d.debris } else { g.mat };
                    for up in 0..10 {
                        if self.get(px, py + up) == Some(0) {
                            self.set(px, py + up, to);
                            self.stats.landed += 1;
                            break;
                        }
                    }
                    return false;
                }
                (px, py) = (cx, cy);
            }
            g.x = nx;
            g.y = ny;
            true
        });
        grains.extend(std::mem::take(&mut self.grains));
        if grains.len() > MAX_GRAINS { let n = grains.len() - MAX_GRAINS; grains.drain(..n); }
        self.grains = grains;
        self.stats.grains = self.grains.len();
    }

    /// Throw `n` grains of `m` from (x, y) towards (vx, vy), each turned up
    /// to `spread` radians and at 60 to 100 % of the speed.
    pub fn spray(&mut self, x: f32, y: f32, vx: f32, vy: f32, m: u8, n: u32, spread: f32) {
        let speed = (vx * vx + vy * vy).sqrt();
        let a0 = vy.atan2(vx);
        for i in 0..n.min(2000) {
            let a = a0 + (chance(i as i32, self.grains.len() as i32, self.tick, 31) * 2.0 - 1.0) * spread;
            let v = speed * (0.6 + 0.4 * chance(i as i32, 7, self.tick, 37));
            let paper_seed = chance(i as i32, 3, self.tick, 41);
            let j = (paper_seed - 0.5) * self.size;
            self.grains.push(Grain { x: x + j, y: y + j, vx: a.cos() * v, vy: a.sin() * v, mat: m, age: 0.0, paper_seed });
        }
        if self.grains.len() > MAX_GRAINS { let n = self.grains.len() - MAX_GRAINS; self.grains.drain(..n); }
    }

    /// A blast at (x, y): cells within r at most `hard` are knocked out
    /// (`debris` of them fly off as grains, the rest are gone), and fire
    /// (material `fire`) takes `fire_chance` of the air left inside.
    /// Returns how many of each material went.
    pub fn explode(&mut self, x: f32, y: f32, r: f32, hard: u8, debris: f32, speed: f32, fire: u8, fire_chance: f32) -> Vec<(u8, u32)> {
        let mut counts: Vec<(u8, u32)> = Vec::new();
        let (a, b) = self.cell_of(x - r, y - r);
        let (c, d) = self.cell_of(x + r, y + r);
        let s = self.size;
        let t = self.tick;
        for cy in b..=d {
            for cx in a..=c {
                let (px, py) = ((cx as f32 + 0.5) * s - x, (cy as f32 + 0.5) * s - y);
                let dist = (px * px + py * py).sqrt();
                // A ragged edge.
                if dist > r * (0.85 + 0.3 * chance(cx, cy, t, 51)) { continue; }
                let Some(old) = self.get(cx, cy) else { continue };
                let od = self.mats[old as usize];
                if old != 0 && od.hard <= hard {
                    self.set(cx, cy, 0);
                    match counts.iter_mut().find(|e| e.0 == old) { Some(e) => e.1 += 1, None => counts.push((old, 1)) }
                    if chance(cx, cy, t, 53) < debris && self.grains.len() < MAX_GRAINS {
                        let (dx, dy) = if dist > 1e-3 { (px / dist, py / dist) } else { (0.0, 1.0) };
                        let paper_seed = chance(cx, cy, t, 57);
                        let v = speed * (0.35 + 0.65 * paper_seed) * (1.0 - 0.5 * dist / r);
                        self.grains.push(Grain { x: x + px, y: y + py, vx: dx * v, vy: dy * v + speed * 0.35, mat: old, age: 0.0, paper_seed });
                    }
                }
                if fire != 0 && self.get(cx, cy) == Some(0) && chance(cx, cy, t, 59) < fire_chance { self.set(cx, cy, fire); }
            }
        }
        counts
    }

    /// Keep whole grains within `radius` and `max_quads`. Each uses two
    /// quads, except overlapping water sheets in paper mode. Same vertex
    /// layout as `mesh`, relative to `center`.
    pub fn grains_mesh(&self, center: [f32; 2], radius: f32, max_quads: usize, paper: bool) -> (Vec<Vertex>, usize) {
        let (vertices, quads, _) = self.grains_mesh_for_views(center, radius, max_quads, paper, &[]);
        (vertices, quads)
    }

    /// The same fixed mesh can enclose several distant views. The returned
    /// uniform instance scale restores the grain dimensions and positions.
    pub(crate) fn grains_mesh_for_views(&self, center: [f32; 2], radius: f32, max_quads: usize, paper: bool, views: &[[f32; 2]]) -> (Vec<Vertex>, usize, f32) {
        let views = if views.is_empty() { std::slice::from_ref(&center) } else { views };
        debug_assert!(views.len() <= 4);
        let anchor = glam::Vec2::from_array(center);
        let spread = views.iter().map(|&v| anchor.distance(glam::Vec2::from_array(v))).fold(0.0, f32::max);
        let scale = 1.0 + spread / radius;
        let view_radius2 = (radius - 1.0).powi(2);
        let mut out: Vec<Vertex> = Vec::with_capacity(max_quads * 4);
        let h = self.size * 0.5;
        let mut tops: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
        // Each camera must see at least one nearby grain of each material
        // before dense bursts of that material can be thinned there.
        let mut represented = [0u8; 256];
        for g in &self.grains {
            if out.len() / 4 + 2 > max_quads { break; }
            let (x, y) = (g.x - center[0], g.y - center[1]);
            let mut visible_to = 0u8;
            for (i, view) in views.iter().enumerate() {
                if (g.x - view[0]).powi(2) + (g.y - view[1]).powi(2) <= view_radius2 {
                    visible_to |= 1 << i;
                }
            }
            if visible_to == 0 { continue; }
            let d = &self.mats[g.mat as usize];
            if paper && represented[g.mat as usize] & visible_to == visible_to && !g.show_paper(d) { continue; }
            let water_plates = paper && d.kind == Kind::Liquid && d.paper_stream;
            if water_plates && out.len() / 4 + WATER_PLATE_QUADS > max_quads { continue; }
            let col = (g.x / self.size).floor() as i32;
            let top = *tops.entry(col).or_insert_with(|| self.top(col));
            let sky = if (g.y / self.size) as i32 > top { 0.999 } else { 0.12 };
            let v = (d.emit.clamp(0.0, 1.0) * 63.0 + 0.5).floor() + sky;
            let z = d.front.min(0.45);
            let u = g.mat as f32 * 4.0;
            if paper {
                let start = out.len();
                if water_plates {
                    airborne_water_plates(&mut out, [x, y, z], self.size, [u, v], g);
                } else {
                    paper_faces(&mut out, [x, y, z], self.size, d.kind, [u, v], g.paper_seed, g.age, [g.vx, g.vy]);
                }
                // A long strip at the very edge must still fit the reshape sphere.
                if out[start..].iter().all(|v| glam::Vec3::from_array(v.pos).length_squared() <= (radius * scale).powi(2)) {
                    represented[g.mat as usize] |= visible_to;
                } else {
                    out.truncate(start);
                }
                continue;
            }
            for (n, p) in [([0.0, 0.0, 1.0], [[x - h, y - h, z], [x + h, y - h, z], [x + h, y + h, z], [x - h, y + h, z]]),
                ([0.0, 1.0, 0.0], [[x - h, y + h, z], [x + h, y + h, z], [x + h, y + h, z - 2.0 * h], [x - h, y + h, z - 2.0 * h]])] {
                for q in p { out.push(Vertex { pos: q, normal: n, uv: [u + if n[1] > 0.5 { 2.0 } else { 0.0 }, v] }); }
            }
        }
        if scale != 1.0 {
            for vertex in &mut out {
                vertex.pos = vertex.pos.map(|component| component / scale);
            }
        }
        let quads = out.len() / 4;
        out.resize(max_quads * 4, Vertex { pos: [0.0; 3], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0] });
        (out, quads, scale)
    }

    fn update(&mut self, x: i32, y: i32) {
        let Some(i) = self.index(x.div_euclid(CHUNK), y.div_euclid(CHUNK)) else { return };
        let at = (y.rem_euclid(CHUNK) * CHUNK + x.rem_euclid(CHUNK)) as usize;
        let (m, clock) = { let Some(c) = self.chunks[i].as_ref() else { return }; (c.mat[at], c.clock[at]) };
        if clock == self.stamp { return; }
        let def = self.mats[m as usize];
        if def.kind == Kind::Air || (def.kind == Kind::Solid && self.reacts[m as usize].is_empty()) { return; }
        let t = self.tick;
        // Lifetime.
        if def.life.1 > 0 {
            let c = self.chunks[i].as_mut().unwrap();
            if c.life[at] <= 1 {
                self.set(x, y, def.to);
                return;
            }
            c.life[at] -= 1;
            self.wake(x, y);
        }
        // Reactions with the four neighbours, and fire spreading.
        let mut waiting = false;
        let reacts = &self.reacts[m as usize];
        if !reacts.is_empty() || def.kind == Kind::Fire {
            let reacts = reacts.clone();
            for (k, (dx, dy)) in [(0, 1), (1, 0), (0, -1), (-1, 0)].into_iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                let Some(n) = self.get(nx, ny) else { continue };
                if let Some(r) = reacts.iter().find(|r| r.other == n) {
                    waiting = true;
                    if chance(x, y, t, 11 + k as u32) < r.chance {
                        self.set(x, y, r.to);
                        self.set(nx, ny, r.other_to);
                        return;
                    }
                }
                if def.kind == Kind::Fire {
                    let nd = self.mats[n as usize];
                    if nd.burns > 0.0 {
                        waiting = true;
                        if chance(nx, ny, t, 23 + k as u32) < nd.burns { self.set(nx, ny, nd.fire); }
                    }
                }
            }
            if waiting { self.wake(x, y); }
        }
        let side = if hash(x, y, t, 3) & 1 == 0 { 1 } else { -1 };
        match def.kind {
            Kind::Powder => {
                if self.enters(&def, self.get(x, y - 1)) { self.swap(x, y, x, y - 1); return; }
                for dx in [side, -side] {
                    if self.enters(&def, self.get(x + dx, y - 1)) && self.enters(&def, self.get(x + dx, y)) {
                        self.swap(x, y, x + dx, y - 1); return;
                    }
                }
            }
            Kind::Liquid => {
                if self.enters(&def, self.get(x, y - 1)) { self.swap(x, y, x, y - 1); return; }
                for dx in [side, -side] {
                    if self.enters(&def, self.get(x + dx, y - 1)) && self.enters(&def, self.get(x + dx, y)) {
                        self.swap(x, y, x + dx, y - 1); return;
                    }
                }
                for dx in [side, -side] {
                    let mut to = 0;
                    for k in 1..=def.flow.max(1) as i32 {
                        if !self.enters(&def, self.get(x + dx * k, y)) { break; }
                        to = k;
                        if self.enters(&def, self.get(x + dx * k, y - 1)) { break; }
                    }
                    if to > 0 { self.swap(x, y, x + dx * to, y); return; }
                }
            }
            Kind::Gas => {
                if self.enters(&def, self.get(x, y + 1)) && chance(x, y, t, 5) < 0.8 { self.swap(x, y, x, y + 1); return; }
                for dx in [side, -side] {
                    if self.enters(&def, self.get(x + dx, y + 1)) { self.swap(x, y, x + dx, y + 1); return; }
                }
                if self.enters(&def, self.get(x + side, y)) { self.swap(x, y, x + side, y); return; }
                self.wake(x, y);
            }
            _ => {}
        }
    }

    /// Fill chunk (cx, cy) from a coarse grid: `coarse` holds (k + 2)^2
    /// materials, k = 64 / scale, the chunk's own cells plus one coarse cell
    /// of border all round, row by row from the bottom. Edges are roughened
    /// by `jitter` coarse cells (crisp materials are not). `walls`: k * k
    /// back walls (scale must be 8 for walls).
    pub fn fill(&mut self, cx: i32, cy: i32, coarse: &[u8], scale: i32, jitter: f32, walls: Option<&[u8]>) -> Result<(), String> {
        let Some(i) = self.index(cx, cy) else { return Err(format!("cells.fill: chunk {cx},{cy} is outside the world")) };
        if !(1..=CHUNK).contains(&scale) || CHUNK % scale != 0 { return Err("cells.fill: scale must divide 64".into()); }
        let k = CHUNK / scale;
        let n = (k + 2) as usize;
        if coarse.len() != n * n { return Err(format!("cells.fill: expected {} coarse cells ((64 / scale + 2)^2), got {}", n * n, coarse.len())); }
        let (x0, y0) = (cx * CHUNK, cy * CHUNK);
        let gx0 = cx * k - 1;
        let gy0 = cy * k - 1;
        let s = scale as f32;
        let sample = |x: i32, y: i32| -> u8 {
            let (fx, fy) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let pick = |fx: f32, fy: f32| {
                let ix = (fx.floor() as i32 - gx0).clamp(0, k + 1) as usize;
                let iy = (fy.floor() as i32 - gy0).clamp(0, k + 1) as usize;
                coarse[iy * n + ix]
            };
            let straight = pick(fx, fy);
            if jitter <= 0.0 || self.mats[straight as usize].crisp { return straight; }
            let f = 1.0 / s;
            let jx = vnoise(x as f32 * f * 1.3, y as f32 * f * 1.3, 1) * 0.7 + vnoise(x as f32 * f * 3.1, y as f32 * f * 3.1, 2) * 0.3;
            let jy = vnoise(x as f32 * f * 1.3, y as f32 * f * 1.3, 3) * 0.7 + vnoise(x as f32 * f * 3.1, y as f32 * f * 3.1, 4) * 0.3;
            let m = pick(fx + jx * jitter, fy + jy * jitter);
            if self.mats[m as usize].crisp { straight } else { m }
        };
        let mut c = Box::new(Chunk { mat: Box::new([0; N]), life: Box::new([0; N]), clock: Box::new([0; N]), wall: [0; (BPC * BPC) as usize],
            awake: Rect::EMPTY, mesh_dirty: true });
        for ly in 0..CHUNK {
            for lx in 0..CHUNK {
                let (x, y) = (x0 + lx, y0 + ly);
                let mut m = sample(x, y);
                if let Some((skin, depth)) = self.mats[m as usize].skin {
                    if (1..=depth as i32).any(|d| self.mats[sample(x, y + d) as usize].kind == Kind::Air) { m = skin; }
                }
                let at = (ly * CHUNK + lx) as usize;
                c.mat[at] = m;
                c.life[at] = self.life_for(m, x, y);
                if self.mats[m as usize].moves() || self.mats[m as usize].life.1 > 0 { c.awake.add(lx, ly, lx, ly); }
            }
        }
        if let Some(w) = walls {
            if scale != BLOCK || w.len() != (BPC * BPC) as usize { return Err("cells.fill: walls need scale 8 and 64 entries".into()); }
            c.wall.copy_from_slice(w);
        }
        self.chunks[i] = Some(c);
        for flow in self.sheet_flows.values_mut() { flow.reset_chunk(cx, cy); }
        // Neighbours' edge faces and light change too.
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            if let Some(j) = self.index(cx + dx, cy + dy) && let Some(n) = self.chunks[j].as_mut() {
                n.mesh_dirty = true;
                // Let what rests on the edge fall into the new chunk.
                let (ax, ay, bx, by) = match (dx, dy) { (-1, 0) => (CHUNK - 1, 0, CHUNK - 1, CHUNK - 1), (1, 0) => (0, 0, 0, CHUNK - 1),
                    (0, -1) => (0, CHUNK - 1, CHUNK - 1, CHUNK - 1), _ => (0, 0, CHUNK - 1, 0) };
                n.awake.add(ax, ay, bx, by);
            }
        }
        self.stats.chunks = self.chunks.iter().filter(|c| c.is_some()).count();
        Ok(())
    }

    /// Chunks around the observers (metres) not filled yet, nearest first.
    pub fn wanted(&self, observers: &[[f32; 2]], rx: f32, ry: f32, max: usize) -> Vec<(i32, i32)> {
        let mut out: Vec<(f32, i32, i32)> = Vec::new();
        let cm = CHUNK as f32 * self.size;
        for o in observers {
            for cy in ((o[1] - ry) / cm).floor() as i32..=((o[1] + ry) / cm).floor() as i32 {
                for cx in ((o[0] - rx) / cm).floor() as i32..=((o[0] + rx) / cm).floor() as i32 {
                    if self.index(cx, cy).is_none() || self.filled(cx, cy) { continue; }
                    let d = ((cx as f32 + 0.5) * cm - o[0]).powi(2) + ((cy as f32 + 0.5) * cm - o[1]).powi(2);
                    if let Some(e) = out.iter_mut().find(|e| e.1 == cx && e.2 == cy) { e.0 = e.0.min(d) } else { out.push((d, cx, cy)) }
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)).then(a.1.cmp(&b.1)));
        out.into_iter().take(max).map(|(_, x, y)| (x, y)).collect()
    }

    /// Filled chunks whose mesh is out of date.
    pub fn dirty(&self) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        for (i, c) in self.chunks.iter().enumerate() {
            if let Some(c) = c && c.mesh_dirty { out.push((i as i32 % self.cw, i as i32 / self.cw)); }
        }
        out
    }

    pub fn cell_of(&self, x: f32, y: f32) -> (i32, i32) { ((x / self.size).floor() as i32, (y / self.size).floor() as i32) }

    /// Walk flags of every cell touching the box (metres); a chunk not
    /// filled yet or the world's edge counts as solid.
    pub fn walk(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> u8 {
        let (a, b) = self.cell_of(x0, y0);
        let (c, d) = self.cell_of(x1 - 1e-4, y1 - 1e-4);
        let mut f = 0;
        for y in b..=d {
            for x in a..=c {
                f |= match self.get(x, y) { Some(m) => self.mats[m as usize].walk, None => WALK_SOLID };
            }
        }
        f
    }

    /// Replace cells within `r` metres of (x, y) with `m`. `hard`: only
    /// cells at most that hard; `only`: only cells of that material.
    /// Returns how many of each material were replaced.
    pub fn circle(&mut self, x: f32, y: f32, r: f32, m: u8, hard: u8, only: Option<u8>) -> Vec<(u8, u32)> {
        let mut counts: Vec<(u8, u32)> = Vec::new();
        let (a, b) = self.cell_of(x - r, y - r);
        let (c, d) = self.cell_of(x + r, y + r);
        let s = self.size;
        for cy in b..=d {
            for cx in a..=c {
                let (px, py) = ((cx as f32 + 0.5) * s - x, (cy as f32 + 0.5) * s - y);
                if px * px + py * py > r * r { continue; }
                let Some(old) = self.get(cx, cy) else { continue };
                if old == m || only.is_some_and(|o| o != old) || self.mats[old as usize].hard > hard { continue; }
                if self.set(cx, cy, m) {
                    match counts.iter_mut().find(|e| e.0 == old) { Some(e) => e.1 += 1, None => counts.push((old, 1)) }
                }
            }
        }
        counts
    }

    /// Fill the box (metres) with `m`; with `only`, replace just that material.
    pub fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, m: u8, only: Option<u8>) -> u32 {
        let (a, b) = self.cell_of(x0 + 1e-4, y0 + 1e-4);
        let (c, d) = self.cell_of(x1 - 1e-4, y1 - 1e-4);
        let mut n = 0;
        for y in b..=d {
            for x in a..=c {
                if only.is_some_and(|o| self.get(x, y) != Some(o)) { continue; }
                if self.get(x, y).is_some() && self.set(x, y, m) { n += 1; }
            }
        }
        n
    }

    /// Count cells of `m` in the box (metres); `m` None: every non-air cell.
    pub fn count(&self, x0: f32, y0: f32, x1: f32, y1: f32, m: Option<u8>) -> u32 {
        let (a, b) = self.cell_of(x0 + 1e-4, y0 + 1e-4);
        let (c, d) = self.cell_of(x1 - 1e-4, y1 - 1e-4);
        let mut n = 0;
        for y in b..=d {
            for x in a..=c {
                if let Some(v) = self.get(x, y) && match m { Some(m) => v == m, None => self.mats[v as usize].kind != Kind::Air } { n += 1; }
            }
        }
        n
    }

    /// The most common visible material in the box (metres), how many
    /// cells of it, and how many cells the box holds; None where a chunk is
    /// not filled yet.
    pub fn major(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Option<(u8, u32, u32)> {
        let (a, b) = self.cell_of(x0 + 1e-4, y0 + 1e-4);
        let (c, d) = self.cell_of(x1 - 1e-4, y1 - 1e-4);
        let mut counts = [0u32; 256];
        let mut total = 0;
        for y in b..=d {
            for x in a..=c {
                let m = self.get(x, y)?;
                total += 1;
                if self.mats[m as usize].visible() { counts[m as usize] += 1; }
            }
        }
        let (m, n) = counts.iter().enumerate().max_by_key(|(i, n)| (**n, std::cmp::Reverse(*i))).map(|(i, n)| (i as u8, *n))?;
        Some(if n == 0 { (0, 0, total) } else { (m, n, total) })
    }

    /// First cell along the segment whose walk flags meet `mask` (and any
    /// visible cell when mask is 0): its cell coordinates and material.
    pub fn ray(&self, x0: f32, y0: f32, x1: f32, y1: f32, mask: u8) -> Option<(i32, i32, u8)> {
        let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        let steps = (len / (self.size * 0.5)).ceil().max(1.0) as i32;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let (cx, cy) = self.cell_of(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            let Some(m) = self.get(cx, cy) else { return None };
            let d = &self.mats[m as usize];
            if if mask == 0 { d.visible() } else { d.walk & mask != 0 } { return Some((cx, cy, m)); }
        }
        None
    }

    pub fn wall(&self, x: f32, y: f32) -> Option<u8> {
        let (cx, cy) = self.cell_of(x, y);
        let i = self.index(cx.div_euclid(CHUNK), cy.div_euclid(CHUNK))?;
        let c = self.chunks[i].as_ref()?;
        Some(c.wall[((cy.rem_euclid(CHUNK) / BLOCK) * BPC + cx.rem_euclid(CHUNK) / BLOCK) as usize])
    }

    pub fn set_wall(&mut self, x: f32, y: f32, w: u8) -> bool {
        let (cx, cy) = self.cell_of(x, y);
        let Some(i) = self.index(cx.div_euclid(CHUNK), cy.div_euclid(CHUNK)) else { return false };
        let Some(c) = self.chunks[i].as_mut() else { return false };
        c.wall[((cy.rem_euclid(CHUNK) / BLOCK) * BPC + cx.rem_euclid(CHUNK) / BLOCK) as usize] = w;
        c.mesh_dirty = true;
        true
    }

    /// The highest solid cell in column `x` (cell), as a cell row; chunks
    /// not filled yet stand solid below the hint. -1: none.
    pub fn top(&self, x: i32) -> i32 {
        if x < 0 || x >= self.w { return -1; }
        let hint = self.hint.get((x / BLOCK) as usize).copied().unwrap_or(f32::MIN);
        let hint_row = if hint == f32::MIN { -1 } else { (hint / self.size).floor() as i32 - 1 };
        let cx = x / CHUNK;
        for cy in (0..self.ch).rev() {
            match self.index(cx, cy).and_then(|i| self.chunks[i].as_ref()) {
                None => {
                    let top_row = cy * CHUNK + CHUNK - 1;
                    if hint_row >= cy * CHUNK { return hint_row.min(top_row); }
                }
                Some(c) => {
                    for ly in (0..CHUNK).rev() {
                        if self.mats[c.mat[(ly * CHUNK + x % CHUNK) as usize] as usize].opaque() { return cy * CHUNK + ly; }
                    }
                }
            }
        }
        -1
    }

    /// Light at block (bx, by) from the sky (0..1) for column tops `tops`
    /// (block rows, indexed from `tx0`).
    fn sky_at(tops: &[i32], tx0: i32, bx: i32, by: i32) -> f32 {
        let mut best: f32 = 0.0;
        for dx in -3..=3i32 {
            let Some(&t) = tops.get((bx + dx - tx0) as usize) else { continue };
            let mut l = if by > t { 1.0 } else { 1.0 - (t - by + 1) as f32 * 0.12 };
            l -= dx.abs() as f32 * 0.16;
            best = best.max(l);
        }
        best.clamp(0.0, 0.999)
    }

    /// Light per block around chunk (cx, cy): (sky, emit) on a grid of
    /// (BPC + 2)^2 blocks, the chunk's own plus one all round.
    fn light_grid(&self, cx: i32, cy: i32) -> (Vec<f32>, Vec<f32>) {
        let g = (BPC + 2) as usize;
        let (bx0, by0) = (cx * BPC - 1, cy * BPC - 1);
        let tx0 = bx0 - 3;
        let tops: Vec<i32> = (0..(g as i32 + 6)).map(|i| {
            let bx = tx0 + i;
            // The block row of the column's top, from its middle cell.
            let t = self.top(bx * BLOCK + BLOCK / 2);
            if t < 0 { -1 } else { t / BLOCK }
        }).collect();
        let mut sky = vec![0.0; g * g];
        for gy in 0..g { for gx in 0..g { sky[gy * g + gx] = Self::sky_at(&tops, tx0, bx0 + gx as i32, by0 + gy as i32); } }
        // Emitters within 9 blocks: the brightest cell of each block.
        let mut emit = vec![0.0f32; g * g];
        let reach = 9;
        for by in (by0 - reach)..(by0 + g as i32 + reach) {
            for bx in (bx0 - reach)..(bx0 + g as i32 + reach) {
                let (kx, ky) = (bx.div_euclid(BPC), by.div_euclid(BPC));
                let Some(c) = self.index(kx, ky).and_then(|i| self.chunks[i].as_ref()) else { continue };
                let (lx0, ly0) = (bx.rem_euclid(BPC) * BLOCK, by.rem_euclid(BPC) * BLOCK);
                let mut s: f32 = 0.0;
                let mut lit = 0;
                for ly in ly0..ly0 + BLOCK { for lx in lx0..lx0 + BLOCK {
                    let e = self.mats[c.mat[(ly * CHUNK + lx) as usize] as usize].emit;
                    if e > 0.0 { s = s.max(e); lit += 1; }
                } }
                if lit == 0 { continue; }
                // A lone spark lights less than a pool.
                let strength = s * (0.55 + 0.45 * (lit as f32 / 12.0).min(1.0));
                let r = 3.0 + strength * 6.0;
                for gy in 0..g { for gx in 0..g {
                    let (dx, dy) = ((bx0 + gx as i32 - bx) as f32, (by0 + gy as i32 - by) as f32);
                    let l = strength * (1.0 - (dx * dx + dy * dy).sqrt() / (r + 0.5));
                    let e = &mut emit[gy * g + gx];
                    if l > *e { *e = l; }
                } }
            }
        }
        (sky, emit)
    }

    /// Light (sky, emit) at a point in metres.
    pub fn light(&self, x: f32, y: f32) -> (f32, f32) {
        let (cx, cy) = self.cell_of(x, y);
        let (kx, ky) = (cx.div_euclid(CHUNK), cy.div_euclid(CHUNK));
        let (sky, emit) = self.light_grid(kx, ky);
        let g = (BPC + 2) as usize;
        let gx = (cx.rem_euclid(CHUNK) / BLOCK + 1) as usize;
        let gy = (cy.rem_euclid(CHUNK) / BLOCK + 1) as usize;
        (sky[gy * g + gx], emit[gy * g + gx])
    }

    /// One loose cell, or a detached pair, with at least two sides exposed.
    /// The decision includes the neighbour's neighbours across chunk borders.
    /// A growing puddle or a bank of grains keeps its continuous surface.
    fn loose_paper_cell(&self, x: i32, y: i32, m: u8) -> bool {
        if !matches!(self.mats[m as usize].kind, Kind::Powder | Kind::Liquid | Kind::Gas | Kind::Fire) {
            return false;
        }
        const SIDES: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        let exposed_end = |x, y| {
            let mut air = 0;
            let mut mate = None;
            for (dx, dy) in SIDES {
                let pos = (x + dx, y + dy);
                let id = self.get(pos.0, pos.1)?;
                if id == m {
                    if mate.is_some() { return None; }
                    mate = Some(pos);
                } else if !self.mats[id as usize].visible() {
                    air += 1;
                }
            }
            (air >= 2).then_some(mate)
        };
        match exposed_end(x, y) {
            Some(None) => true,
            Some(Some((px, py))) => exposed_end(px, py) == Some(Some((x, y))),
            None => false,
        }
    }

    /// Mark each suspended column once, including runs crossing the padded
    /// mesh border. A floor, an unknown chunk or a deep water column keeps
    /// the reservoir's ordinary top and side faces.
    fn mark_streams(&self, cx: i32, cy: i32, map: &mut [(u8, bool)]) {
        let index = |x, y| ((y+1)*(CHUNK+2) + x+1) as usize;
        for lx in -1..=CHUNK {
            let x = cx*CHUNK + lx;
            let mut ly = -1;
            while ly <= CHUNK {
                let start = ly;
                let id = map[index(lx, ly)].0;
                ly += 1;
                if !self.mats[id as usize].paper_stream { continue; }
                while ly <= CHUNK && map[index(lx, ly)].0 == id { ly += 1; }
                let mut bottom = cy*CHUNK + start;
                let mut end = cy*CHUNK + ly;
                while end-bottom <= MAX_STREAM_DEPTH && self.get(x, bottom-1) == Some(id) { bottom -= 1; }
                while end-bottom <= MAX_STREAM_DEPTH && self.get(x, end) == Some(id) { end += 1; }
                if end-bottom > MAX_STREAM_DEPTH || self.get(x, end).is_none() ||
                    !self.get(x, bottom-1).is_some_and(|below| !self.mats[below as usize].visible()) { continue; }
                for y in start..ly { map[index(lx, y)].1 = true; }
            }
        }
    }

    /// The vertices of chunk (cx, cy), relative to its centre, at most
    /// `max_quads` quads (the rest are dropped and counted). Every quad is
    /// four vertices; uv.x = material * 4 + face (0 front, 1 side, 2 top,
    /// 3 back wall), uv.y = round(emit * 63) + sky.
    pub fn mesh(&mut self, cx: i32, cy: i32, max_quads: usize) -> (Vec<Vertex>, usize) {
        let mut out: Vec<Vertex> = Vec::with_capacity(max_quads * 4);
        let Some(i) = self.index(cx, cy) else { return (out, 0) };
        if self.chunks[i].is_none() { return (out, 0); }
        let (sky, emit) = self.light_grid(cx, cy);
        let c = self.chunks[i].as_ref().unwrap();
        let s = self.size;
        let half = CHUNK as f32 * s * 0.5;
        let (ox, oy) = (cx as f32 * CHUNK as f32 * s + half, cy as f32 * CHUNK as f32 * s + half);
        let (x0, y0) = (cx * CHUNK, cy * CHUNK);
        let g = (BPC + 2) as usize;
        let bm = BLOCK as f32 * s;
        // Bilinear light between block centres.
        let light = |px: f32, py: f32| -> f32 {
            let fx = ((px - (x0 as f32 * s)) / bm - 0.5 + 1.0).clamp(0.0, g as f32 - 1.001);
            let fy = ((py - (y0 as f32 * s)) / bm - 0.5 + 1.0).clamp(0.0, g as f32 - 1.001);
            let (ix, iy) = (fx.floor() as usize, fy.floor() as usize);
            let (tx, ty) = (fx - ix as f32, fy - iy as f32);
            let at = |v: &Vec<f32>| {
                let a = v[iy * g + ix] + (v[iy * g + ix + 1] - v[iy * g + ix]) * tx;
                let b = v[(iy + 1) * g + ix] + (v[(iy + 1) * g + ix + 1] - v[(iy + 1) * g + ix]) * tx;
                a + (b - a) * ty
            };
            (at(&emit).clamp(0.0, 1.0) * 63.0 + 0.5).floor() + at(&sky).clamp(0.0, 0.999)
        };
        let mut dropped = 0usize;
        let mut quad = |out: &mut Vec<Vertex>, u: f32, n: [f32; 3], p: [[f32; 3]; 4]| {
            if out.len() / 4 >= max_quads { dropped += 1; return; }
            let material = &self.mats[(u as usize)/4];
            for mut v in p {
                if self.paper_scraps && material.paper_stream && n[2] == 0.0 {
                    // A pool has a visible laminate at the shoreline, even on a
                    // tight mesh budget. Its rim needn't reach the cave back wall.
                    v[2] = v[2].max(material.front - 1.25*s);
                }
                out.push(Vertex { pos: [v[0] - ox, v[1] - oy, v[2]], normal: n, uv: [u, light(v[0], v[1])] });
            }
        };
        let source = |lx: i32, ly: i32| -> u8 {
            if (0..CHUNK).contains(&lx) && (0..CHUNK).contains(&ly) { c.mat[(ly * CHUNK + lx) as usize] }
            else { self.get(x0 + lx, y0 + ly).unwrap_or(1) }
        };
        // Feed the ordinary greedy mesher the continuous stock. Its one-cell
        // border also excludes scraps so the faces behind them become visible.
        let mut scraps = Vec::new();
        let mut has_cutout = false;
        let mut has_stream_material = false;
        let stride = CHUNK + 2;
        let material_map = self.paper_scraps.then(|| {
            let mut map = Vec::with_capacity((stride * stride) as usize);
            for ly in -1..=CHUNK {
                for lx in -1..=CHUNK {
                    let m = source(lx, ly);
                    if self.loose_paper_cell(x0 + lx, y0 + ly, m) {
                        // A detached drop or pair is smaller than the stock's
                        // cut edge. It joins the visible sheet as soon as it
                        // connects to a third cell; simulation keeps every drop.
                        if !self.mats[m as usize].paper_stream && (0..CHUNK).contains(&lx) && (0..CHUNK).contains(&ly) {
                            scraps.push((lx, ly, m));
                        }
                        map.push((0, false));
                    } else {
                        has_cutout |= matches!(self.mats[m as usize].kind, Kind::Fire | Kind::Gas);
                        has_stream_material |= self.mats[m as usize].paper_stream;
                        map.push((m, false));
                    }
                }
            }
            if has_stream_material {
                self.mark_streams(cx, cy, &mut map);
                has_cutout = true;
            }
            map
        });
        let index = |x, y| ((y+1)*stride + x+1) as usize;
        let stream = |x, y| material_map.as_ref().is_some_and(|map| map[index(x,y)].1);
        let get = |lx, ly| match &material_map {
            Some(map) => map[index(lx, ly)].0,
            None => source(lx, ly),
        };
        let mats = &self.mats;
        // How far forward a neighbour reaches, for side faces.
        let front_of = |x, y, m: u8| -> f32 {
            let d = &mats[m as usize];
            if !d.visible() || self.paper_scraps && (matches!(d.kind, Kind::Gas | Kind::Fire) || d.paper_stream && stream(x,y)) { -0.5 } else { d.front }
        };
        for by in 0..BPC {
            for bx in 0..BPC {
                let (lx0, ly0) = (bx * BLOCK, by * BLOCK);
                // Fronts: runs per row, merged upward while identical.
                let mut open: Vec<(i32, i32, u8, i32)> = Vec::new(); // (x0, x1, mat, y0)
                let mut all_opaque = true;
                for ly in ly0..=ly0 + BLOCK {
                    let mut runs: Vec<(i32, i32, u8)> = Vec::new();
                    if ly < ly0 + BLOCK {
                        let mut lx = lx0;
                        while lx < lx0 + BLOCK {
                            let m = get(lx, ly);
                            if !mats[m as usize].opaque() { all_opaque = false; }
                            let mut e = lx + 1;
                            while e < lx0 + BLOCK && get(e, ly) == m { e += 1; }
                            if mats[m as usize].visible() { runs.push((lx, e, m)); }
                            lx = e;
                        }
                    }
                    let mut next = Vec::new();
                    for o in open.drain(..) {
                        if let Some(k) = runs.iter().position(|r| r.0 == o.0 && r.1 == o.1 && r.2 == o.2) {
                            runs.remove(k);
                            next.push(o);
                        } else {
                            let (ax, bx_, ay, by_) = ((x0 + o.0) as f32 * s, (x0 + o.1) as f32 * s, (y0 + o.3) as f32 * s, (y0 + ly) as f32 * s);
                            let z = mats[o.2 as usize].front;
                            quad(&mut out, o.2 as f32 * 4.0, [0.0, 0.0, 1.0], [[ax, ay, z], [bx_, ay, z], [bx_, by_, z], [ax, by_, z]]);
                        }
                    }
                    for r in runs { next.push((r.0, r.1, r.2, ly)); }
                    open = next;
                }
                // Back wall behind what is not solid.
                let w = c.wall[(by * BPC + bx) as usize];
                if w != 0 && !all_opaque {
                    let (ax, bx_, ay, by_) = ((x0 + lx0) as f32 * s, (x0 + lx0 + BLOCK) as f32 * s, (y0 + ly0) as f32 * s, (y0 + ly0 + BLOCK) as f32 * s);
                    quad(&mut out, w as f32 * 4.0 + 3.0, [0.0, 0.0, 1.0], [[ax, ay, -0.5], [bx_, ay, -0.5], [bx_, by_, -0.5], [ax, by_, -0.5]]);
                }
                // Side faces where a cell stands in front of its neighbour.
                // Vertical edges (left, right), merged along y.
                for dir in [-1i32, 1] {
                    for lx in lx0..lx0 + BLOCK {
                        let mut run: Option<(i32, u8, f32, f32)> = None; // (y0, mat, zlo, zhi)
                        for ly in ly0..=ly0 + BLOCK {
                            let cur = if ly < ly0 + BLOCK {
                                let m = get(lx, ly);
                                let other = get(lx + dir, ly);
                                let (zf, zn) = (front_of(lx, ly, m), front_of(lx + dir, ly, other));
                                (m != other && mats[m as usize].visible() && zf > zn + 1e-3).then_some((m, zn, zf))
                            } else { None };
                            if let Some((ry, rm, rlo, rhi)) = run && cur.is_none_or(|(m, lo, hi)| m != rm || lo != rlo || hi != rhi) {
                                let x = (x0 + lx + if dir > 0 { 1 } else { 0 }) as f32 * s;
                                let (ay, by_) = ((y0 + ry) as f32 * s, (y0 + ly) as f32 * s);
                                let p = if dir > 0 { [[x, ay, rhi], [x, ay, rlo], [x, by_, rlo], [x, by_, rhi]] } else { [[x, ay, rlo], [x, ay, rhi], [x, by_, rhi], [x, by_, rlo]] };
                                quad(&mut out, rm as f32 * 4.0 + 1.0, [dir as f32, 0.0, 0.0], p);
                                run = None;
                            }
                            if run.is_none() && let Some((m, lo, hi)) = cur { run = Some((ly, m, lo, hi)); }
                        }
                    }
                }
                // Horizontal edges (top, bottom), merged along x.
                for dir in [-1i32, 1] {
                    for ly in ly0..ly0 + BLOCK {
                        let mut run: Option<(i32, u8, f32, f32)> = None;
                        for lx in lx0..=lx0 + BLOCK {
                            let cur = if lx < lx0 + BLOCK {
                                let m = get(lx, ly);
                                let other = get(lx, ly + dir);
                                let (zf, zn) = (front_of(lx, ly, m), front_of(lx, ly + dir, other));
                                (m != other && mats[m as usize].visible() && zf > zn + 1e-3).then_some((m, zn, zf))
                            } else { None };
                            if let Some((rx, rm, rlo, rhi)) = run && cur.is_none_or(|(m, lo, hi)| m != rm || lo != rlo || hi != rhi) {
                                let y = (y0 + ly + if dir > 0 { 1 } else { 0 }) as f32 * s;
                                let (ax, bx_) = ((x0 + rx) as f32 * s, (x0 + lx) as f32 * s);
                                let p = if dir > 0 { [[ax, y, rhi], [bx_, y, rhi], [bx_, y, rlo], [ax, y, rlo]] } else { [[ax, y, rlo], [bx_, y, rlo], [bx_, y, rhi], [ax, y, rhi]] };
                                quad(&mut out, rm as f32 * 4.0 + if dir > 0 { 2.0 } else { 1.0 }, [0.0, dir as f32, 0.0], p);
                                run = None;
                            }
                            if run.is_none() && let Some((m, lo, hi)) = cur { run = Some((lx, m, lo, hi)); }
                        }
                    }
                }
            }
        }
        if has_cutout && dropped == 0 {
            self.cut_sheet_edges(&mut out, max_quads.saturating_sub(scraps.len() * 2), cx, cy, get, light);
        }
        // Give the continuous terrain priority in the existing reshape pool.
        // Each scrap takes exactly two quads, with no side stretching to the
        // cave back wall. A settled cell retains the same fold on every mesh.
        for (lx, ly, m) in scraps {
            if out.len() / 4 + 2 > max_quads { dropped += 2; continue; }
            let mat = self.mats[m as usize];
            let x = (x0 + lx) as f32 * s + 0.5 * s;
            let y = (y0 + ly) as f32 * s + 0.5 * s;
            let seed = chance(x0 + lx, y0 + ly, 0, m as u32 + 73);
            let dir = if mat.kind == Kind::Liquid { -1.0 } else { 1.0 };
            paper_faces(&mut out, [x - ox, y - oy, mat.front], s * 0.20, mat.kind,
                [m as f32 * 4.0, light(x, y)], seed, 0.0, [(seed - 0.5) * 0.6, dir]);
        }
        if dropped == 0 && out.len() / 4 + 2 <= max_quads && mats.iter().any(|m| m.bevel) {
            self.bevel_contours(&mut out, max_quads, cx, cy, |p| light(p[0] + ox, p[1] + oy));
        }
        let quads = out.len() / 4;
        out.resize(max_quads * 4, Vertex { pos: [0.0; 3], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0] });
        let c = self.chunks[i].as_mut().unwrap();
        c.mesh_dirty = false;
        self.stats.meshed += 1;
        self.stats.dropped += dropped as u64;
        self.stats.quads = self.stats.quads.max(quads + dropped);
        (out, quads)
    }

    /// Cut the perimeter of water, flames and wisps in the XY plane. The
    /// four cells sharing a grid point agree on its new position. Interior
    /// rows can still be merged. Keep the complete flat sheet if the extra
    /// cuts do not fit the slot. Free sheets have no metre-deep side walls.
    fn cut_sheet_edges(&self, out: &mut Vec<Vertex>, max_quads: usize, cx: i32, cy: i32,
        get: impl Fn(i32, i32) -> u8, light: impl Fn(f32, f32) -> f32) {
        use glam::{Vec2, vec2};
        let size = self.size;
        let half = CHUNK as f32 * 0.5;
        let world = vec2((cx * CHUNK) as f32, (cy * CHUNK) as f32);
        let mut cut = Vec::with_capacity(out.len());
        for rect in out.chunks_exact(4) {
            let code = rect[0].uv[0] as u32;
            let m = (code / 4) as u8;
            let mat = self.mats[m as usize];
            let face = code % 4;
            if face == 3 || !(mat.paper_stream || face == 0 && matches!(mat.kind, Kind::Fire | Kind::Gas)) {
                cut.extend_from_slice(rect);
                continue;
            }
            let grid = |p: f32| (p / size + half).round() as i32;
            let (x0, x1) = (grid(rect[0].pos[0]), grid(rect[2].pos[0]));
            let (y0, y1) = (grid(rect[0].pos[1]), grid(rect[2].pos[1]));
            if face == 0 {
                let at_edge = (x0-1..=x1).any(|x| get(x, y0-1) != m || get(x, y1) != m)
                    || (y0..y1).any(|y| get(x0-1, y) != m || get(x1, y) != m);
                if !at_edge { cut.extend_from_slice(rect); continue; }
            }
            let corner = |x: i32, y: i32| {
                let p = vec2(x as f32, y as f32);
                // The two independently budgeted adjoining meshes always meet.
                if x == 0 || y == 0 || x == CHUNK || y == CHUNK { return p; }
                // A shoreline touching another material keeps that contact.
                if mat.paper_stream && [(x-1,y-1), (x,y-1), (x,y), (x-1,y)].iter()
                    .any(|&(nx, ny)| { let id = get(nx,ny); id != m && id != 0 }) { return p; }
                let filled = |x, y| i32::from(get(x, y) == m);
                let (sw, se, ne, nw) = (filled(x-1,y-1), filled(x,y-1), filled(x,y), filled(x-1,y));
                let normal = vec2((sw + nw - se - ne) as f32, (sw + se - nw - ne) as f32);
                let wobble = chance(cx*CHUNK+x, cy*CHUNK+y, 0, m as u32 + 103);
                let shift = match sw + se + ne + nw {
                    1 => -0.32 - 0.09 * wobble, // clip a projecting corner
                    2 if mat.paper_stream => vnoise((world.x+p.x)*0.43, (world.y+p.y)*0.34, 293) * 0.24,
                    2 => (wobble - 0.5) * 0.31, // flutter along a straight edge
                    3 => 0.18 + 0.10 * wobble, // bridge a concave stair
                    _ => 0.0,
                };
                p + normal * shift
            };
            let vertex = |p: Vec2| {
                let at = (p + world) * size;
                Vertex { pos: [(p.x-half)*size, (p.y-half)*size, mat.front], normal: [0., 0., 1.],
                    uv: [code as f32, light(at.x, at.y)] }
            };
            if face != 0 {
                // Split a merged water rim at the same lattice points as its
                // front. Preserve front/back depth and the original winding.
                let along_x = x0 != x1;
                let (start, end) = if along_x { (x0, x1) } else { (y0, y1) };
                for i in start..end {
                    for v in rect {
                        let at_end = grid(v.pos[if along_x { 0 } else { 1 }]) == end;
                        let k = i + i32::from(at_end);
                        let xy = if along_x { corner(k, y0) } else { corner(x0, k) };
                        let mut edge = vertex(xy);
                        edge.pos[2] = v.pos[2];
                        edge.normal = v.normal;
                        cut.push(edge);
                    }
                }
                if cut.len() > max_quads*4 { return; }
                continue;
            }
            for y in y0..y1 {
                let mut x = x0;
                while x < x1 {
                    let bottom = corner(x, y);
                    let top = corner(x, y+1);
                    let mut end = x+1;
                    // Collinear interior strips have exactly the original shape.
                    if y > y0 && y+1 < y1 && x > x0 && x+1 < x1 { end = x1-1; }
                    let right = corner(end, y+1);
                    cut.extend([vertex(bottom), vertex(corner(end, y)), vertex(right), vertex(top)]);
                    if !mat.paper_stream && get(x, y+1) == 0 && end == x+1 && y+1 != CHUNK {
                        let seed = chance(cx*CHUNK+x, cy*CHUNK+y, 0, m as u32 + 157);
                        if seed > 0.38 {
                            // A tongue has a broad root, a shoulder and a
                            // leaning tip. Vellum has shorter, rounder folds.
                            let height = if mat.kind == Kind::Fire { 0.44 + seed * 1.05 } else { 0.23 + seed * 0.47 };
                            let heel = top.lerp(right, 0.06);
                            let toe = top.lerp(right, 0.90);
                            let shoulder = top.lerp(right, 0.75) + vec2(0.13, height * 0.49);
                            let tip = top.lerp(right, 0.32) + vec2(0.42 * (seed - 0.15), height);
                            cut.extend([vertex(heel), vertex(toe), vertex(shoulder), vertex(tip)]);
                        }
                    }
                    if cut.len() > max_quads*4 { return; }
                    x = end;
                }
            }
        }
        if cut.len() <= max_quads*4 { *out = cut; }
    }

    /// The chunk's centre in metres.
    pub fn chunk_center(&self, cx: i32, cy: i32) -> [f32; 2] {
        let cm = CHUNK as f32 * self.size;
        [(cx as f32 + 0.5) * cm, (cy as f32 + 0.5) * cm]
    }

    /// Clip the corners of the merged front rectangles. Each accepted cut
    /// belongs to one cell and both its exposed walls, even at a chunk edge.
    /// Spend only the slots left after all ordinary geometry is accounted for.
    fn bevel_contours(&self, out: &mut Vec<Vertex>, max_quads: usize, cx: i32, cy: i32, light: impl Fn([f32; 3]) -> f32) {
        const CORNERS: [(i32, i32); 4] = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
        let inset = 0.45 * self.size;
        let cell_at_corner = |v: Vertex, dx: i32, dy: i32| {
            let grid = |p: f32| (p / self.size + CHUNK as f32 * 0.5).round() as i32;
            (grid(v.pos[0]) - i32::from(dx > 0), grid(v.pos[1]) - i32::from(dy > 0))
        };
        let air = |x, y| self.get(cx * CHUNK + x, cy * CHUNK + y)
            .is_some_and(|id| self.mats[id as usize].kind == Kind::Air);
        let shifted = |mut v: Vertex, axis: usize, distance: f32| {
            v.pos[axis] += distance;
            v.uv[1] = light(v.pos);
            v
        };
        let base_len = out.len();
        let mut cuts = [0u8; N];
        // The regular mesher omitted each back wall that was completely
        // covered. Reveal it once if a bevel opens a window onto it.
        let chunk = self.chunks[self.index(cx, cy).unwrap()].as_ref().unwrap();
        let mut hidden_walls = chunk.wall;
        let block_at = |x: i32, y: i32| (y / BLOCK * BPC + x / BLOCK) as usize;
        for face in out.chunks_exact(4).filter(|q| q[0].uv[0] as u32 % 4 == 3) {
            let (x, y) = cell_at_corner(face[0], -1, -1);
            hidden_walls[block_at(x, y)] = 0;
        }
        for i in (0..base_len).step_by(4) {
            let face: [Vertex; 4] = out[i..i+4].try_into().unwrap();
            let tag = face[0].uv[0] as u32;
            let mat = &self.mats[(tag / 4) as usize];
            if tag % 4 != 0 || !mat.bevel || mat.kind != Kind::Solid || mat.front <= -0.5 + 0.001 { continue; }
            let mut corners = [None; 4];
            let mut count = 0usize;
            for (j, &(dx, dy)) in CORNERS.iter().enumerate() {
                let (x, y) = cell_at_corner(face[j], dx, dy);
                if air(x + dx, y) && air(x, y + dy) {
                    corners[j] = Some((y * CHUNK + x) as usize);
                    count += 1;
                }
            }
            if count == 0 { continue; }
            let (x, y) = cell_at_corner(face[0], -1, -1);
            let block = block_at(x, y);
            let wall = hidden_walls[block];
            // A clipped rectangle has 4 + count vertices. Its fan uses one
            // extra quad per pair of cuts, plus one wall per cut.
            if out.len() / 4 + count + count.div_ceil(2) + usize::from(wall != 0) > max_quads { continue; }
            if wall != 0 {
                let bx = x / BLOCK * BLOCK - CHUNK / 2;
                let by = y / BLOCK * BLOCK - CHUNK / 2;
                for (dx, dy) in [(0, 0), (BLOCK, 0), (BLOCK, BLOCK), (0, BLOCK)] {
                    let pos = [(bx + dx) as f32 * self.size, (by + dy) as f32 * self.size, -0.5];
                    out.push(Vertex { pos, normal: [0.0, 0.0, 1.0], uv: [wall as f32 * 4.0 + 3.0, light(pos)] });
                }
                hidden_walls[block] = 0;
            }
            let mut polygon = [face[0]; 8];
            let mut len = 0;
            for (j, &v) in face.iter().enumerate() {
                if let Some(cell) = corners[j] {
                    cuts[cell] |= 1 << j;
                    let (dx, dy) = CORNERS[j];
                    let x = shifted(v, 0, -(dx as f32) * inset);
                    let y = shifted(v, 1, -(dy as f32) * inset);
                    // Visit the incoming then the outgoing edge counterclockwise.
                    let (a, b) = if j % 2 == 0 { (y, x) } else { (x, y) };
                    polygon[len] = a;
                    polygon[len + 1] = b;
                    len += 2;
                    let wall = |mut v: Vertex, z| {
                        let k = std::f32::consts::FRAC_1_SQRT_2;
                        v.normal = [dx as f32 * k, dy as f32 * k, 0.0];
                        v.uv[0] += if dy > 0 { 2.0 } else { 1.0 };
                        v.pos[2] = z;
                        v
                    };
                    out.extend([wall(a, mat.front), wall(a, -0.5), wall(b, -0.5), wall(b, mat.front)]);
                } else {
                    polygon[len] = v;
                    len += 1;
                }
            }
            for start in (1..len-1).step_by(2) {
                let quad = [polygon[0], polygon[start], polygon[start+1], polygon[(start+2).min(len-1)]];
                if start == 1 { out[i..i+4].copy_from_slice(&quad); } else { out.extend(quad); }
            }
        }
        // Bring both ends of each original side wall to the matching bevel.
        // Interior greedy rectangle boundaries never acquire a cut.
        for face in out[..base_len].chunks_exact_mut(4) {
            let n = face[0].normal;
            if n[2] != 0.0 { continue; }
            let axis = usize::from(n[0] != 0.0);
            let low = face[0].pos[axis];
            for v in face {
                let end = if v.pos[axis] == low { -1 } else { 1 };
                let (dx, dy) = if axis == 1 { (n[0] as i32, end) } else { (end, n[1] as i32) };
                let (x, y) = cell_at_corner(*v, dx, dy);
                let j = match (dx, dy) { (-1, -1) => 0, (1, -1) => 1, (1, 1) => 2, _ => 3 };
                if cuts[(y * CHUNK + x) as usize] & (1 << j) != 0 { *v = shifted(*v, axis, -(end as f32) * inset); }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STONE: u8 = 1;
    const SAND: u8 = 2;
    const WATER: u8 = 3;

    fn world() -> Cells {
        let mut c = Cells::new(128, 128, 0.125);
        c.define(STONE, Material { kind: Kind::Solid, density: 10.0, hard: 10, walk: WALK_SOLID, ..Default::default() });
        c.define(SAND, Material { kind: Kind::Powder, density: 5.0, hard: 1, walk: WALK_SOLID, ..Default::default() });
        c.define(WATER, Material { kind: Kind::Liquid, density: 1.0, flow: 4, walk: WALK_LIQUID, front: 0.3, ..Default::default() });
        for cy in 0..2 { for cx in 0..2 {
            let mut g = vec![0u8; 100];
            for y in 0..10 { for x in 0..10 { if cy * 8 + y as i32 - 1 <= 2 { g[y * 10 + x] = STONE; } } }
            c.fill(cx, cy, &g, 8, 0.0, None).unwrap();
        } }
        c
    }

    #[test]
    fn sand_falls_and_piles() {
        let mut c = world();
        let floor = c.top(40);
        assert_eq!(floor, 23, "three coarse rows of stone");
        for y in 60..70 { c.set(40, y, SAND); }
        for _ in 0..200 { c.step(); }
        assert_eq!(c.get(40, 24), Some(SAND));
        assert_eq!(c.get(40, 69), Some(0));
        let sand: u32 = (0..128).flat_map(|x| (0..128).map(move |y| (x, y))).filter(|&(x, y)| c.get(x, y) == Some(SAND)).count() as u32;
        assert_eq!(sand, 10, "nothing is lost");
        for _ in 0..10 { c.step(); }
        assert_eq!(c.stats.active, 0, "a settled pile sleeps");
    }

    #[test]
    fn water_spreads_flat_and_sand_sinks() {
        let mut c = world();
        for x in 50..54 { for y in 30..40 { c.set(x, y, WATER); } }
        for _ in 0..600 { c.step(); }
        let level = (0..128).filter(|&x| c.get(x, 24) == Some(WATER)).count();
        assert!(level >= 30, "water ran out over the floor: {level}");
        c.set(60, 40, SAND);
        for _ in 0..100 { c.step(); }
        assert_eq!(c.get(60, 24), Some(SAND), "sand sinks through water");
    }

    #[test]
    fn a_blast_throws_grains_that_land_again() {
        let mut c = world();
        let before = c.count(0.0, 0.0, 16.0, 16.0, Some(STONE));
        let went = c.explode(8.0, 3.0, 1.0, 255, 1.0, 8.0, 0, 0.0);
        let n: u32 = went.iter().map(|e| e.1).sum();
        assert!(n > 50, "{n}");
        assert!(!c.grains.is_empty());
        for _ in 0..600 { c.step(); }
        assert!(c.grains.is_empty(), "every grain landed or left");
        let after = c.count(0.0, 0.0, 16.0, 16.0, Some(STONE));
        assert!(after + n / 4 >= before, "most of the stone came down again: {before} -> {after}");
    }

    #[test]
    fn paper_grains_share_a_fold_and_keep_the_same_draw_budget_and_materials() {
        let mut c = world();
        c.spray(4.0, 5.0, 3.0, 2.0, WATER, 2, 0.1);
        c.grains[0].paper_seed = 0.25;
        c.grains[1].paper_seed = 0.50;
        let draw = |c: &Cells, paper| c.grains_mesh([4.0, 5.0], 10.0, 3, paper);
        let (regular, n) = draw(&c, false);
        let (sheets, m) = draw(&c, true);
        assert_eq!((n, m), (2, 2), "the odd spare quad cannot draw a partial grain");
        assert_eq!(regular[0].normal, [0.0, 0.0, 1.0]);
        assert_eq!(regular[4].normal, [0.0, 1.0, 0.0]);
        assert!(regular.iter().zip(&sheets).all(|(a, b)| a.uv == b.uv));
        assert_eq!(sheets[1].pos, sheets[4].pos);
        assert_eq!(sheets[2].pos, sheets[7].pos);
        assert_ne!(sheets[0].normal, sheets[4].normal);
        for face in sheets[..8].chunks_exact(4) {
            let [x, y, z] = face[0].normal;
            assert!((x*x + y*y + z*z - 1.0).abs() < 0.00001);
            assert!(face.iter().all(|v| v.pos.iter().all(|p| p.is_finite())));
        }
        let old_second = c.grains_mesh([4.0, 5.0], 10.0, 4, true).0[8..].to_vec();
        c.grains.remove(0);
        let (first, _) = draw(&c, true);
        assert!(first[..8].iter().zip(&old_second).all(|(a, b)| a.pos == b.pos));
        c.grains[0].age += 0.2;
        assert_ne!(draw(&c, true).0[0].pos, first[0].pos);
    }

    #[test]
    fn dense_paper_bursts_leave_room_between_large_material_specific_cuts() {
        let mut c = world();
        const FIRE: u8 = 4;
        c.define(FIRE, Material { kind: Kind::Fire, emit: 1.0, ..Default::default() });
        for mat in [STONE, FIRE] {
            c.spray(4.0, 6.0, 4.0, 3.0, mat, 128, 0.20);
        }
        let (regular, count) = c.grains_mesh([4.0, 6.0], 10.0, 512, false);
        assert_eq!(count, 512);
        let (paper, cuts) = c.grains_mesh([4.0, 6.0], 10.0, 512, true);
        let batches: Vec<_> = paper[..cuts*4].chunks_exact(8).collect();
        let embers = batches.iter().filter(|q| q[0].uv[0] == f32::from(FIRE)*4.0).count();
        let rubble = batches.len() - embers;
        assert!(embers > 0 && embers < rubble && rubble < 85);
        let point = |v: &Vertex| glam::Vec3::from_array(v.pos);
        let span = |q: &[Vertex]| q.iter().flat_map(|v| q.iter().map(move |w| point(v).distance(point(w)))).fold(0.0, f32::max);
        assert!(batches.iter().all(|q| span(q) > span(&regular[..8])));
        // A large cell close to the sphere's edge may only be represented if
        // its complete ribbon fits, including both tapered ends.
        c.size = 2.0;
        let (bounded, count) = c.grains_mesh([4.0, 6.0], 1.1, 512, true);
        assert!(bounded[..count*4].iter().all(|v| point(v).length_squared() <= 1.1*1.1));
        assert_eq!(c.grains.len(), 256);
    }

    #[test]
    fn only_opted_in_liquid_flies_as_sparse_overlapping_board_plates() {
        let mut c = world();
        c.spray(4.0, 5.0, 16.0, 0.0, WATER, 180, 0.10);
        let draw = |c: &Cells, paper| c.grains_mesh([4.0, 5.0], 10.0, 360, paper);
        let (boxes, _) = draw(&c, false);
        let (strips, strip_count) = draw(&c, true);
        assert_eq!(strips[1].pos, strips[4].pos, "ordinary liquid uses joined narrow strips");
        c.mats[WATER as usize].paper_stream = true;
        let (same_boxes, count) = draw(&c, false);
        assert_eq!(count, 360);
        assert!(boxes.iter().zip(same_boxes).all(|(a, b)| a.pos == b.pos && a.uv == b.uv));
        for &age in &[0.0, 0.17, 0.53, 1.0] {
            for g in &mut c.grains { g.age = age; }
            let (plates, n) = draw(&c, true);
            assert_eq!(n % WATER_PLATE_QUADS, 0);
            let visible = n / WATER_PLATE_QUADS;
            assert!((1..=8).contains(&visible) && visible < strip_count / 2);
            let pair_size = WATER_PLATE_QUADS * 4;
            for pair in plates[..n*4].chunks_exact(pair_size) {
                for (i, layer) in pair.chunks_exact(pair_size / 2).enumerate() {
                    let p = |j: usize| glam::Vec3::from_array(layer[j].pos);
                    let width = p(5).distance(p(6));
                    assert!(width > 5.0 * p(0).distance(p(3)) && width > 5.0 * p(13).distance(p(14)));
                    let mut area = 0.0;
                    for start in (0..layer.len()).step_by(4) {
                        area += (p(start+2) - p(start)).cross(p(start+3) - p(start+1)).z * 0.5;
                        assert_eq!(layer[start].uv[0], f32::from(WATER) * 4.0 + 2.0 * i as f32);
                        if start > 0 {
                            assert_eq!(p(start), p(start-3));
                            assert_eq!(p(start+3), p(start-2));
                        }
                    }
                    assert!(area > 2.0 * c.size.powi(2), "broad front faces even on a stopped frame");
                }
            }
        }
        let budget = WATER_PLATE_QUADS - 1;
        assert_eq!(c.grains_mesh([4.0, 5.0], 10.0, budget, true).1, 0);
        c.spray(4.0, 5.0, 1.0, 0.0, STONE, 1, 0.0);
        assert_eq!(c.grains_mesh([4.0, 5.0], 10.0, budget, true).1, 2, "smaller grains still fit");
        assert_eq!(c.grains_mesh([4.0, 5.0], 10.0, WATER_PLATE_QUADS + 1, true).1, WATER_PLATE_QUADS);
    }

    #[test]
    fn one_grain_mesh_covers_separated_views_and_skips_the_space_between_them() {
        let mut c = world();
        // This offscreen grain comes first and must not consume the four-quad budget.
        let center = [104.0, 5.0];
        let views = [[4.0, 5.0], [204.0, 5.0]];
        for pos in [center, views[0], views[1]] {
            c.spray(pos[0], pos[1], 0.0, 0.0, WATER, 1, 0.0);
        }
        // Neither would be selected in a dense cloud. Each is the first
        // grain for its own camera, so both must also be drawn in paper mode.
        for g in &mut c.grains {
            g.paper_seed = 200.0 / 16_777_216.0;
            assert!(!g.show_paper(&c.mats[WATER as usize]));
        }
        for paper in [false, true] {
            let (all, quads, scale) = c.grains_mesh_for_views(center, 20.0, 4, paper, &views);
            assert_eq!(quads, 4);
            assert!(scale > 1.0);
            for (group, view) in views.iter().enumerate() {
                let (local, count) = c.grains_mesh(*view, 20.0, 2, paper);
                assert_eq!(count, 2);
                for (vertex, reference) in all[group * 8..group * 8 + 8].iter().zip(&local) {
                    let p = glam::Vec3::from_array(vertex.pos);
                    assert!(p.length() <= 20.0);
                    let rendered = p * scale + glam::Vec3::new(center[0], center[1], 0.0);
                    let expected = glam::Vec3::from_array(reference.pos) + glam::Vec3::new(view[0], view[1], 0.0);
                    assert!(rendered.distance(expected) < 0.0001);
                    assert_eq!((vertex.uv, vertex.normal), (reference.uv, reference.normal));
                }
            }
            // Empty, single and coincident views use the original coordinate frame.
            let (legacy, count) = c.grains_mesh(center, 20.0, 4, paper);
            for cameras in [&[][..], &[center][..], &[center, center][..]] {
                let (vertices, n, scale) = c.grains_mesh_for_views(center, 20.0, 4, paper, cameras);
                assert_eq!((n, scale), (count, 1.0));
                for (a, b) in vertices.iter().zip(&legacy) {
                    assert_eq!((a.pos, a.uv, a.normal), (b.pos, b.uv, b.normal));
                }
            }
        }
    }

    #[test]
    fn mesh_fits_and_collision_sees_cells() {
        let mut c = world();
        let (v, quads) = c.mesh(0, 0, 2000);
        assert!(quads > 0 && quads < 400, "{quads} quads");
        assert_eq!(v.len(), 8000);
        assert!(v.iter().all(|v| v.pos.iter().all(|p| p.abs() <= 6.0)));
        assert_eq!(c.walk(1.0, 2.9, 1.5, 3.2) & WALK_SOLID, WALK_SOLID);
        assert_eq!(c.walk(1.0, 3.1, 1.5, 4.0), 0);
        let dug = c.circle(2.0, 2.9, 0.3, 0, 255, None);
        assert!(dug.iter().any(|&(m, n)| m == STONE && n > 10));
    }

    #[test]
    fn loose_powder_water_gas_and_fire_are_folded_in_the_chunk_without_changing_queries() {
        let mut c = world();
        const GAS: u8 = 4;
        const FIRE: u8 = 5;
        c.define(GAS, Material { kind: Kind::Gas, front: 0.1, ..Default::default() });
        c.define(FIRE, Material { kind: Kind::Fire, walk: WALK_HURT, front: 0.3, ..Default::default() });
        c.paper_scraps = true;
        for (i, id) in [SAND, WATER, GAS, FIRE].into_iter().enumerate() {
            c.set(10 + 3 * i as i32, 90, id);
        }
        let (mesh, count) = c.mesh(0, 1, 100);
        assert_eq!(count, 8);
        for (i, id) in [SAND, WATER, GAS, FIRE].into_iter().enumerate() {
            let at = (10 + 3 * i as i32, 90);
            assert_eq!(c.get(at.0, at.1), Some(id));
            let (x, y) = (at.0 as f32 * c.size, at.1 as f32 * c.size);
            assert_eq!(c.walk(x, y, x + 0.5*c.size, y + 0.5*c.size), c.mats[id as usize].walk);
            let faces: Vec<_> = mesh[..count*4].chunks_exact(4).filter(|q| q[0].uv[0] as u8 / 4 == id).collect();
            assert_eq!(faces.len(), 2);
            assert_ne!(faces[0][0].normal, faces[1][0].normal, "two sides of a real fold");
            assert!(faces.iter().flat_map(|q| q.iter()).all(|v| (v.pos[2] - c.mats[id as usize].front).abs() < 0.5*c.size));
        }
        let (again, _) = c.mesh(0, 1, 100);
        assert!(mesh.iter().zip(again).all(|(a, b)| a.pos == b.pos));
        let (_, budgeted) = c.mesh(0, 1, 3);
        assert_eq!(budgeted, 2, "a fold is always drawn whole");
    }

    #[test]
    fn suspended_tide_streams_and_supported_pools_share_curved_fronts() {
        let mut c = world();
        c.paper_scraps = true;
        c.mats[WATER as usize].paper_stream = true;
        // A 9 to 11-cell-deep stepped jet crosses the horizontal chunk seam.
        let mut cells = 0;
        for x in 20..28 {
            for y in 58..67+(x-20)/3 { c.set(x, y, WATER); cells += 1; }
        }
        let (sheet, n) = c.mesh(0, 1, 200);
        let faces = &sheet[..4*n];
        assert!(!faces.is_empty());
        assert!(faces.iter().all(|v| v.uv[0] == 4.0*WATER as f32 && v.pos[2] == 0.3));
        assert!(faces.iter().any(|v| (v.pos[1]/c.size - (v.pos[1]/c.size).round()).abs() > 0.12));
        let highest = (69 - CHUNK - CHUNK/2) as f32 * c.size;
        assert!(faces.iter().all(|v| v.pos[1] < highest + 0.51*c.size), "water has no flame tips");
        assert_eq!(c.count(20.0*c.size, 58.0*c.size, 28.0*c.size, 70.0*c.size, Some(WATER)), cells);
        assert_eq!(c.walk(22.0*c.size, 65.0*c.size, 23.0*c.size, 66.0*c.size), WALK_LIQUID);

        // A floor six cells below the chunk changes the entire column back.
        for x in 20..28 { c.set(x, 57, STONE); }
        assert!(c.dirty().contains(&(0, 1)));
        for deep in [false, true] {
            if deep {
                // Even with air underneath, a deep column retains its pool top.
                for x in 20..28 { for y in 49..58 { c.set(x, y, WATER); } }
            }
            let (pool, count) = c.mesh(0, 1, 400);
            let front = 4.0*WATER as f32;
            let visible = &pool[..count*4];
            let tops: Vec<_> = visible.iter().filter(|v| v.uv[0] == front+2.0).collect();
            assert!(!tops.is_empty(), "a supported or deep pool has a top laminate");
            assert!(tops.iter().all(|v| v.pos[2] >= 0.3-1.25*c.size));
            assert!(tops.iter().any(|v| (v.pos[1]/c.size - (v.pos[1]/c.size).round()).abs() > 0.1));
            for v in tops.iter().filter(|v| v.pos[2] == 0.3) {
                assert!(visible.iter().any(|f| f.uv[0] == front && f.pos == v.pos),
                    "the top and front share their entire edge");
            }
        }
    }

    #[test]
    fn individual_water_cells_join_the_paper_stream_across_chunks() {
        let mut c = world();
        c.paper_scraps = true;
        c.mats[WATER as usize].paper_stream = true;
        for x in 63..=64 { c.set(x, 90, WATER); }
        assert_eq!(c.mesh(0, 1, 100).1, 0);
        assert_eq!(c.mesh(1, 1, 100).1, 0);
        assert_eq!(c.count(63.0*c.size, 90.0*c.size, 65.0*c.size, 91.0*c.size, Some(WATER)), 2);
        c.set(65, 90, WATER);
        assert!(c.dirty().contains(&(0, 1)));
        let mut joins = Vec::new();
        for cx in 0..=1 {
            let (mesh, count) = c.mesh(cx, 1, 100);
            assert!(count > 0);
            let seam = (64 - cx*CHUNK - CHUNK/2) as f32 * c.size;
            let mut ys: Vec<_> = mesh[..count*4].iter().filter(|v| v.pos[0] == seam)
                .map(|v| v.pos[1].to_bits()).collect();
            ys.sort_unstable();
            ys.dedup();
            joins.push(ys);
        }
        assert_eq!(joins[0].len(), 2);
        assert_eq!(joins[0], joins[1]);
        c.set(65, 90, 0);
        assert_eq!(c.mesh(0, 1, 100).1, 0);
    }

    #[test]
    fn attached_fire_and_gas_make_continuous_thin_torn_sheets() {
        for kind in [Kind::Fire, Kind::Gas] {
            let mut c = world();
            const PLUME: u8 = 5;
            c.define(PLUME, Material { kind, front: 0.3, walk: WALK_HURT, ..Default::default() });
            c.paper_scraps = true;
            for x in 20..28 {
                for y in 80..84 { c.set(x, y, PLUME); }
            }
            let (mesh, count) = c.mesh(0, 1, 200);
            let faces = &mesh[..count*4];
            assert!(faces.iter().all(|v| v.uv[0] == 20.0 && v.pos[2] == 0.3));
            let (lo, hi) = ((80-64-32) as f32 * c.size, (84-64-32) as f32 * c.size);
            assert!(faces.iter().any(|v| v.pos[1] > hi + c.size * 0.4), "independent lobes rise from the upper contour");
            assert!(faces.iter().any(|v| (v.pos[1] - lo).abs() < 0.5*c.size && (v.pos[1]-lo).abs() > 0.015*c.size),
                "the lower edge also departs from its grid row");
            assert_eq!(c.count(20.0*c.size, 80.0*c.size, 28.0*c.size, 84.0*c.size, Some(PLUME)), 32);
            assert_eq!(c.walk(22.0*c.size, 82.0*c.size, 23.0*c.size, 83.0*c.size), WALK_HURT);
            // The rect crosses an eight-cell lighting-block boundary. Both
            // complete fronts survive when the spare budget cannot fit detail.
            let (tight, tight_count) = c.mesh(0, 1, 2);
            assert_eq!(tight_count, 2);
            assert!(tight[..8].iter().all(|v| v.pos[2] == 0.3));
        }
    }

    #[test]
    fn loose_pair_joins_the_original_pool_across_a_chunk_boundary() {
        let mut c = world();
        c.paper_scraps = true;
        c.set(63, 90, WATER);
        c.set(64, 90, WATER);
        assert_eq!(c.mesh(0, 1, 100).1, 2);
        assert_eq!(c.mesh(1, 1, 100).1, 2);
        c.set(65, 90, WATER);
        assert!(c.dirty().contains(&(0, 1)), "the extra cell changes the far end of the pair");
        let (joined, n) = c.mesh(0, 1, 100);
        c.paper_scraps = false;
        let (plain, plain_n) = c.mesh(0, 1, 100);
        assert_eq!(n, plain_n);
        assert!(joined.iter().zip(plain).all(|(a, b)| a.pos == b.pos && a.uv == b.uv && a.normal == b.normal));
        c.paper_scraps = true;
        c.set(65, 90, 0);
        assert_eq!(c.mesh(0, 1, 100).1, 2);
    }

    #[test]
    fn exposed_bevel_tracks_edits_at_chunk_edge_and_respects_budget() {
        let mut c = world();
        const PAPER: u8 = 4;
        let plain = c.mats[STONE as usize];
        c.define(PAPER, Material { bevel: true, ..plain });
        c.set(63, 40, PAPER);
        c.set(64, 40, STONE);
        let diagonals = |v: &[Vertex]| v.chunks_exact(4).filter(|q| {
            q[0].uv[0] as u8 / 4 == PAPER && q[0].normal[0] != 0.0 && q[0].normal[1] != 0.0
        }).count();
        let (joined, _) = c.mesh(0, 0, 1000);
        assert_eq!(diagonals(&joined), 2, "the adjacent equal-depth stone keeps the shared edge straight");
        c.set(64, 40, 0);
        assert!(c.dirty().contains(&(0, 0)));
        let (cut, n) = c.mesh(0, 0, 1000);
        assert_eq!(diagonals(&cut), 4, "digging the neighbour exposes both corners");
        let mesh: Vec<_> = cut[..4*n].chunks_exact(4).filter(|q| q[0].uv[0] as u8 / 4 == PAPER).collect();
        let front = |v: &Vertex| v.normal[2] == 1.0;
        let axis_wall = |v: &Vertex| v.normal[0].abs() == 1.0 || v.normal[1].abs() == 1.0;
        for side in mesh.iter().filter(|q| !front(&q[0]) && !axis_wall(&q[0])) {
            let a = side[0].pos;
            let b = side[1].pos;
            let d = side[2].pos;
            let n = side[0].normal;
            assert!((a[2]-b[2]) * ((d[1]-a[1])*n[0] - (d[0]-a[0])*n[1]) > 0.0);
            for v in side.iter().filter(|v| v.pos[2] == plain.front) {
                assert!(mesh.iter().filter(|q| front(&q[0])).any(|q| q.iter().any(|u| u.pos == v.pos)));
                assert!(mesh.iter().filter(|q| axis_wall(&q[0])).any(|q| q.iter().any(|u| u.pos == v.pos)));
            }
        }
        let area: f32 = mesh.iter().filter(|q| front(&q[0])).map(|q| {
            let [ax, ay, _] = q[0].pos;
            [(1, 2), (2, 3)].iter().map(|&(i, j)| {
                let [bx, by, _] = q[i].pos;
                let [cx, cy, _] = q[j].pos;
                ((bx - ax) * (cy - ay) - (by - ay) * (cx - ax)) * 0.5
            }).sum::<f32>()
        }).sum();
        assert!((area / c.size.powi(2) - (1.0 - 2.0 * 0.45f32.powi(2))).abs() < 0.0001);
        c.define(PAPER, plain);
        let (square, budget) = c.mesh(0, 0, 1000);
        assert_eq!(diagonals(&square), 0);
        c.define(PAPER, Material { bevel: true, ..plain });
        let (tight, count) = c.mesh(0, 0, budget);
        assert_eq!(count, budget);
        assert!(tight.iter().zip(square.iter()).all(|(a, b)| a.pos == b.pos && a.normal == b.normal && a.uv == b.uv));
        assert_eq!(c.stats.dropped, 0);
    }

    #[test]
    fn bevel_reveals_stored_back_wall_of_fully_opaque_block() {
        let mut c = Cells::new(64, 64, 0.125);
        c.define(STONE, Material { kind: Kind::Solid, bevel: true, ..Default::default() });
        let mut tiles = [0; 100];
        tiles[33] = STONE;
        let mut walls = [0; 64];
        walls[18] = STONE;
        c.fill(0, 0, &tiles, 8, 0.0, Some(&walls)).unwrap();
        let (mesh, count) = c.mesh(0, 0, 100);
        let tag = f32::from(STONE) * 4.0 + 3.0;
        assert_eq!(mesh[..count*4].chunks_exact(4).filter(|q| q[0].uv[0] == tag).count(), 1);
    }
}
