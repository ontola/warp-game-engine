//! A village along the valley road, and the ski resort at its far end whose
//! tower blocks leave little more than the road between them: where the houses
//! stand, and what of them is in the way of an aircraft, a round or a laser.
//! The shapes are drawn by `app/src/village.rs`.
use crate::escort::{Foe, From, Road};
use crate::flight::{Airframe, Body};
use crate::mission::TargetKind;
use glam::{Vec2, Vec3};
use serde::Serialize;
use std::collections::HashMap;
use crate::ruin::{Loose, Ruin, Ruins};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, Hash)]
pub enum HouseKind {
    Chalet, Stone, Barn, Chapel,
    /// The resort's blocks, flat on top: 8, 12 and 17 storeys.
    Hotel, Flats, Tower,
    /// In the city: a row of old houses, six storeys, and a glass tower of 23.
    Terrace, Office,
    /// A factory hall under a low roof.
    Hall,
    /// Where the regime sits: columns along the front, a dome over the middle.
    Ministry,
}

/// A house with its front towards the road; the village's have a gable there.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct House {
    pub kind: HouseKind,
    /// The middle of its floor.
    pub at: Vec3,
    pub heading: f32,
    /// Which of its paints, 0..3.
    pub paint: u8,
}

/// The chapel's tower: half its width, how far in front of the middle it
/// stands and how high it is, spire left out.
pub const TOWER: (f32, f32, f32) = (1.8, 6.2, 11.0);

/// The ministry's dome: how far from its middle it reaches, and its top.
pub const DOME: (f32, f32) = (7.6, 31.0);

impl HouseKind {
    /// Half the width and half the depth, and the height of eaves and ridge.
    pub fn size(self) -> (Vec2, f32, f32) {
        match self {
            HouseKind::Chalet => (Vec2::new(5.0, 6.2), 5.2, 8.0),
            HouseKind::Stone => (Vec2::new(4.2, 5.0), 4.9, 7.7),
            HouseKind::Barn => (Vec2::new(5.4, 7.6), 4.0, 8.0),
            HouseKind::Chapel => (Vec2::new(3.8, 7.0), 5.4, 9.4),
            HouseKind::Ministry => (Vec2::new(26.0, 11.0), 16.0, 16.0),
            HouseKind::Hall => (Vec2::new(13.0, 10.0), 7.0, 9.4),
            HouseKind::Hotel | HouseKind::Flats | HouseKind::Tower | HouseKind::Terrace | HouseKind::Office => {
                let top = GROUND_FLOOR + STOREY * self.storeys() as f32 + PARAPET;
                (match self { HouseKind::Hotel => Vec2::new(13.0, 6.5), HouseKind::Flats => Vec2::new(9.0, 7.5), HouseKind::Terrace => Vec2::new(14.5, 6.5), HouseKind::Office => Vec2::new(13.0, 13.0), _ => Vec2::new(7.5, 7.5) }, top, top)
            }
        }
    }
    /// How many floors over the ground floor a block has, 0 for a house.
    pub fn storeys(self) -> usize {
        match self { HouseKind::Hotel => 7, HouseKind::Flats => 11, HouseKind::Tower => 16, HouseKind::Terrace => 5, HouseKind::Office => 22, _ => 0 }
    }
    pub fn tall(self) -> bool { self.storeys() > 0 }
    /// Nothing of it is further from its middle, seen from above.
    fn reach(self) -> f32 { self.size().0.length() }
}

impl House {
    /// A point in the house's own directions: x to its right, y towards its back.
    fn inside(&self, x: f32, z: f32) -> Vec2 {
        let d = Vec2::new(x - self.at.x, z - self.at.z);
        let front = Vec2::new(self.heading.sin(), -self.heading.cos());
        Vec2::new(d.dot(Vec2::new(-front.y, front.x)), -d.dot(front))
    }
    /// The other way round: a point of the house in the world.
    pub fn outside(&self, q: Vec2) -> Vec2 {
        let front = Vec2::new(self.heading.sin(), -self.heading.cos());
        Vec2::new(self.at.x, self.at.z) + Vec2::new(-front.y, front.x) * q.x - front * q.y
    }
    /// Metres from its walls to `p`, none inside.
    pub fn off(&self, p: Vec2) -> f32 {
        (self.inside(p.x, p.y).abs() - self.kind.size().0).max(Vec2::ZERO).length()
    }
    pub(crate) fn corners(&self) -> [Vec2; 4] {
        let front = Vec2::new(self.heading.sin(), -self.heading.cos());
        let (half, right) = (self.kind.size().0, Vec2::new(-front.y, front.x));
        [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)].map(|(x, y)| Vec2::new(self.at.x, self.at.z) + right * half.x * x + front * half.y * y)
    }
    /// Metres between the walls of two houses that stand clear of each other.
    pub(crate) fn gap(&self, other: &House) -> f32 {
        self.corners().map(|p| other.off(p)).into_iter().chain(other.corners().map(|p| self.off(p))).fold(f32::MAX, f32::min)
    }
    /// The roof's height over (x, z), if that is under it.
    pub fn roof(&self, x: f32, z: f32) -> Option<f32> {
        let (half, eaves, ridge) = self.kind.size();
        let q = self.inside(x, z);
        if self.kind == HouseKind::Chapel && q.x.abs() < TOWER.0 && (q.y + TOWER.1).abs() < TOWER.0 { return Some(self.at.y + TOWER.2); }
        if self.kind == HouseKind::Ministry && q.length() < DOME.0 { return Some(self.at.y + DOME.1); }
        (q.x.abs() < half.x && q.y.abs() < half.y).then(|| self.at.y + ridge + (eaves - ridge) * q.x.abs() / half.x)
    }
}

/// A block's ground floor, the floors over it and the edge of its roof, metres.
pub const GROUND_FLOOR: f32 = 4.0;
pub const STOREY: f32 = 3.0;
pub const PARAPET: f32 = 1.0;

/// A glazed footbridge over the road between two blocks.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Bridge {
    /// The middle of its underside.
    pub at: Vec3,
    /// Along the road.
    pub heading: f32,
    /// Half its length, wall to wall.
    pub half: f32,
}
/// Half a bridge's width, its height, and how high over the road it hangs:
/// room for an aircraft under it.
pub const BRIDGE: (f32, f32, f32) = (1.7, 3.4, 20.0);

/// An upright box that an aircraft can run into from the side.
#[derive(Clone, Copy, Debug)]
pub struct Block { middle: Vec2, right: Vec2, half: Vec2, low: f32, high: f32 }

impl Block {
    fn new(at: Vec3, heading: f32, half: Vec2, low: f32, high: f32) -> Self { Self { middle: Vec2::new(at.x, at.z), right: Vec2::new(heading.cos(), heading.sin()), half, low, high } }
    fn inside(&self, p: Vec2) -> Vec2 { let d = p - self.middle; Vec2::new(d.dot(self.right), d.dot(self.right.perp())) }
    /// Its point nearest to `p`, seen from above.
    fn nearest(&self, p: Vec2) -> Vec2 { let q = self.inside(p).clamp(-self.half, self.half); self.middle + self.right * q.x + self.right.perp() * q.y }
    /// Where on the way from `a` to `b` a round enters it, 0 to 1.
    pub fn enter(&self, a: Vec3, b: Vec3) -> Option<f32> {
        let (p, q) = (self.inside(Vec2::new(a.x, a.z)), self.inside(Vec2::new(b.x, b.z)));
        let (mut from, mut to) = (0.0f32, 1.0f32);
        for (p, q, low, high) in [(p.x, q.x, -self.half.x, self.half.x), (p.y, q.y, -self.half.y, self.half.y), (a.y, b.y, self.low, self.high)] {
            if (q - p).abs() < 1e-6 { if p < low || p > high { return None; } continue; }
            let (s, t) = ((low - p) / (q - p), (high - p) / (q - p));
            (from, to) = (from.max(s.min(t)), to.min(s.max(t)));
        }
        (from <= to).then_some(from)
    }
}

/// The outside of a house near some point: the point on it, which way it
/// faces, how far off the nearest edge of that wall or roof is, and how high
/// the house's ground floor lies.
#[derive(Clone, Copy, Debug)]
pub struct Face { pub at: Vec3, pub out: Vec3, pub room: f32, pub foot: f32 }

impl House {
    /// Its wall or roof within a metre and a half of `p`.
    pub fn face(&self, p: Vec3) -> Option<Face> {
        const NEAR: f32 = 1.5;
        let (half, eaves, ridge) = self.kind.size();
        let (q, y) = (self.inside(p.x, p.z), p.y - self.at.y);
        let past = q.abs() - half;
        if past.max_element() > NEAR || y < -0.5 { return None; }
        let right = Vec3::new(self.heading.cos(), 0.0, self.heading.sin());
        let back = Vec3::new(-self.heading.sin(), 0.0, self.heading.cos());
        let place = |q: Vec2, y: f32| Vec3::new(self.at.x, self.at.y + y, self.at.z) + right * q.x + back * q.y;
        let top = ridge + (eaves - ridge) * (q.x.abs() / half.x).min(1.0);
        // The roof, unless the point is nearer to a wall.
        let depth = -past.max_element();
        if y > eaves - 0.2 && (y - top).abs() < NEAR.max(depth) && depth > 0.3 {
            let q = q.clamp(-half, half);
            let out = (Vec3::Y * half.x + right * q.x.signum() * (ridge - eaves)).normalize();
            return Some(Face { at: place(q, top), out, room: depth, foot: self.at.y });
        }
        if y > eaves || depth > NEAR { return None; }
        let x = past.x > past.y;
        let side = if x { q.x.signum() } else { q.y.signum() };
        let on = if x { Vec2::new(half.x * side, q.y.clamp(-half.y, half.y)) } else { Vec2::new(q.x.clamp(-half.x, half.x), half.y * side) };
        let along = if x { half.y - on.y.abs() } else { half.x - on.x.abs() };
        Some(Face { at: place(on, y.max(0.0)), out: if x { right } else { back } * side, room: along.min(eaves - y).max(0.0), foot: self.at.y })
    }
}

/// All houses of the land, found by place: a town has a thousand, and the
/// ground, every round and every line of sight ask for those near them.
#[derive(Clone, Debug, Default)]
pub struct Houses(Arc<Index>, Arc<Ruins>);
#[derive(Debug, Default)]
struct Index {
    all: Vec<House>,
    /// By their middle.
    cells: HashMap<(i32, i32), Vec<u32>>,
    /// In every cell a house reaches.
    over: HashMap<(i32, i32), Vec<u32>>,
}

/// The side of a cell of the index, metres.
const CELL: f32 = 48.0;
/// No house reaches further than this from its middle.
const WIDEST: f32 = 29.0;

impl std::convert::From<Vec<House>> for Houses {
    fn from(all: Vec<House>) -> Self {
        let mut cells: HashMap<_, Vec<u32>> = HashMap::new();
        for (k, h) in all.iter().enumerate() { cells.entry(((h.at.x / CELL).floor() as i32, (h.at.z / CELL).floor() as i32)).or_default().push(k as u32); }
        let mut over: HashMap<_, Vec<u32>> = HashMap::new();
        let cell = |v: f32| (v / CELL).floor() as i32;
        for (k, h) in all.iter().enumerate() {
            let r = h.kind.reach();
            for j in cell(h.at.z - r)..=cell(h.at.z + r) { for i in cell(h.at.x - r)..=cell(h.at.x + r) { over.entry((i, j)).or_default().push(k as u32); } }
        }
        Self(Arc::new(Index { all, cells, over }), Default::default())
    }
}
impl std::ops::Deref for Houses { type Target = [House]; fn deref(&self) -> &[House] { &self.0.all } }
impl Serialize for Houses { fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.0.all.serialize(s) } }

impl Houses {
    /// Those that stand within `reach` metres of the line, seen from above.
    pub fn near(&self, from: Vec3, to: Vec3, reach: f32) -> impl Iterator<Item = &House> { self.numbers(from, to, reach).map(|k| &self.0.all[k as usize]) }
    fn numbers(&self, from: Vec3, to: Vec3, reach: f32) -> impl Iterator<Item = u32> {
        let (a, d) = (Vec2::new(from.x, from.z), Vec2::new(to.x - from.x, to.z - from.z));
        let off = move |p: Vec2| p.distance(a + d * ((p - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0));
        let wide = reach + WIDEST;
        let cell = |v: f32| (v / CELL).floor() as i32;
        let (lo, hi) = (a.min(a + d) - wide, a.max(a + d) + wide);
        let (xs, zs) = (cell(lo.x)..=cell(hi.x), cell(lo.y)..=cell(hi.y));
        zs.flat_map(move |z| xs.clone().map(move |x| (x, z)))
            .filter(move |c| off((Vec2::new(c.0 as f32, c.1 as f32) + 0.5) * CELL) < wide + CELL * 0.71)
            .filter_map(|c| self.0.cells.get(&c)).flatten().copied()
            .filter(move |k| { let h = &self.0.all[*k as usize]; off(Vec2::new(h.at.x, h.at.z)) < reach + h.kind.reach() })
    }

    /// The walls that stand within `reach` metres of the line.
    pub fn walls<'a>(&'a self, bridges: &'a [Bridge], from: Vec3, to: Vec3, reach: f32) -> impl Iterator<Item = Block> + 'a {
        let (middle, half) = ((from + to) * 0.5, from.distance(to) * 0.5 + reach);
        self.numbers(from, to, reach).flat_map(|k| {
            let h = &self.0.all[k as usize];
            // What still stands of a broken one, column by column.
            let open = self.1.open(k);
            let broken = open.into_iter().flat_map(|r| r.columns()).map(|(middle, half, low, high)| Block { middle: h.outside(middle), right: Vec2::new(h.heading.cos(), h.heading.sin()), half, low: h.at.y + low, high: h.at.y + high });
            let (half, eaves, _) = h.kind.size();
            let dome = (h.kind == HouseKind::Ministry).then(|| Block::new(h.at, h.heading, Vec2::splat(DOME.0 * 0.85), h.at.y, h.at.y + DOME.1));
            let whole = open.is_none().then_some([Some(Block::new(h.at, h.heading, half, h.at.y - 4.0, h.at.y + eaves)), dome]);
            whole.into_iter().flatten().flatten().chain(broken)
        }).chain(bridges.iter().filter(move |b| Vec2::new(b.at.x - middle.x, b.at.z - middle.z).length() < half + b.half)
            .map(|b| Block::new(b.at, b.heading, Vec2::new(b.half, BRIDGE.0), b.at.y, b.at.y + BRIDGE.1)))
    }

    /// Something of `power` goes off at `p` and reaches so many metres into what
    /// stands there: the pieces of buildings that come loose.
    pub fn hit(&mut self, p: Vec3, power: f32, reach: f32) -> Vec<Loose> {
        let near: Vec<u32> = self.numbers(p, p, reach).collect();
        let mut out = Vec::new();
        for k in near {
            let h = self.0.all[k as usize];
            let q = h.inside(p.x, p.z);
            let at = Vec3::new(q.x, p.y - h.at.y, q.y);
            if !crate::ruin::reached(h.kind, at, reach) { continue; }
            Arc::make_mut(&mut self.1).hit(k, h.kind, at, power, reach, &mut out);
        }
        out
    }
    /// What is left of house `k`, once a piece of it is gone.
    pub fn ruin(&self, k: usize) -> Option<&Ruin> { self.1.open(k as u32) }
    /// Those with a piece gone, in the order they broke.
    pub fn broken(&self) -> &[u32] { self.1.opened() }

    /// Whether something still stands at `p`.
    pub fn solid(&self, p: Vec3) -> bool {
        let q = Vec2::new(p.x, p.z);
        self.walls(&[], p, p, 0.0).any(|b| p.y > b.low && p.y < b.high && b.nearest(q).distance(q) < 0.05)
    }

    /// The wall or roof something hit at `p`, the nearest.
    pub fn face(&self, p: Vec3) -> Option<Face> {
        self.near(p, p, 1.5).filter_map(|h| h.face(p)).min_by(|a, b| a.at.distance(p).total_cmp(&b.at.distance(p)))
    }
    /// The highest roof over (x, z).
    pub fn roof(&self, x: f32, z: f32) -> Option<f32> {
        let here = self.0.over.get(&((x / CELL).floor() as i32, (z / CELL).floor() as i32))?;
        here.iter().filter_map(|k| {
            let house = &self.0.all[*k as usize];
            match self.1.open(*k) { Some(r) => r.top(house, house.inside(x, z)), None => house.roof(x, z) }
        }).reduce(f32::max)
    }
}

/// An aircraft against a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrape {
    /// Where the blades or the hull touch it.
    pub at: Vec3,
    /// The way to the wall, flat.
    pub way: Vec2,
    /// The hull, not only the blades.
    pub hull: bool,
}

/// The hull along the body, nose to tail, and half its width, metres.
const HULL: [f32; 2] = [-5.5, 8.0];
const HALF_WIDTH: f32 = 1.2;

/// What of the aircraft is in a wall.
pub fn scrape(frame: &Airframe, body: &Body, blocks: impl Iterator<Item = Block>) -> Option<Scrape> {
    let (hub, up, r) = (body.point(frame.hub), body.up(), frame.rotor_radius);
    let flat = |v: Vec3| Vec2::new(v.x, v.z);
    let mut out = None;
    for b in blocks {
        for k in 0..=9 {
            let p = body.point(Vec3::Z * (HULL[0] + (HULL[1] - HULL[0]) * k as f32 / 9.0));
            let near = b.nearest(flat(p));
            if near.distance(flat(p)) < HALF_WIDTH && p.y > b.low - 1.0 && p.y < b.high + 0.5 {
                // From inside, back the way it came.
                let way = (near - flat(p)).try_normalize().unwrap_or(flat(body.vel).normalize_or(Vec2::NEG_Y));
                return Some(Scrape { at: Vec3::new(near.x, p.y, near.y), way, hull: true });
            }
        }
        let near = b.nearest(flat(hub)) - flat(hub);
        let y = hub.y - (up.x * near.x + up.z * near.y) / up.y.max(0.2);
        if near.length() < r && y > b.low && y < b.high { out = Some(Scrape { at: Vec3::new(hub.x + near.x, y, hub.z + near.y), way: near.normalize_or(Vec2::NEG_Y), hull: false }); }
    }
    out
}

/// The highest roof over (x, z).
pub fn roofs(houses: &[House], x: f32, z: f32) -> Option<f32> {
    houses.iter().filter(|h| (h.at.x - x).abs() < 29.0 && (h.at.z - z).abs() < 29.0).filter_map(|h| h.roof(x, z)).reduce(f32::max)
}

/// Metres of level ground round a house, and how steep a bank between two
/// level places may be.
pub const PLOT: f32 = 1.5;
const BANK: f32 = 0.45;

/// Half the length of the village, along the road.
const HALF: f32 = 170.0;
/// Where the resort stands, metres past the village's middle, and how far
/// from the middle of the road its fronts are at either end: a rotor is
/// 14.6 m across.
pub const RESORT: [f32; 2] = [50.0, 300.0];
const FRONTS: [f32; 2] = [17.0, 11.5];
/// How far from its middle the whole place reaches along the road.
pub const REACH: [f32; 2] = [-200.0, 330.0];

/// The place between two shares of the road where the most houses fit, and
/// those houses.
pub fn find(road: &Road, within: [f32; 2], foes: &[Foe], land: impl Fn(Vec2) -> Option<f32>) -> (f32, Vec<House>) {
    let steps = ((within[1] - within[0]) * road.length() / 90.0).ceil().max(1.0) as usize;
    let mut best = (within[0], Vec::new());
    for k in 0..=steps {
        let share = within[0] + (within[1] - within[0]) * k as f32 / steps as f32;
        let foes: Vec<Foe> = foes.iter().map(|f| Foe { at: if f.village { f.at + share } else { f.at }, ..f.clone() }).collect();
        let houses = along(road, share, &foes, &land);
        // The tall ones make the place.
        let worth = |h: &[House]| h.iter().map(|h| if h.kind.tall() { 4 } else { 1 }).sum::<usize>();
        if worth(&houses) > worth(&best.1) { best = (share, houses); }
    }
    best
}

/// Houses on both sides of `road` round its `share`, where the `land` (its
/// height, or none where nothing can stand) is not too steep and nobody of
/// `foes` waits. Always the same for the same road.
pub fn along(road: &Road, share: f32, foes: &[Foe], land: impl Fn(Vec2) -> Option<f32>) -> Vec<House> {
    let middle = road.length() * share;
    let mut dice = 0x51ed_270bu32;
    let mut roll = move || { dice ^= dice << 13; dice ^= dice >> 17; dice ^= dice << 5; (dice >> 8) as f32 / (1u32 << 24) as f32 };
    let mut out: Vec<House> = Vec::new();
    // The resort first: it needs the most room.
    for row in 0..2 {
        for side in [-1.0f32, 1.0] {
            let mut s = middle + RESORT[0] + if row == 1 { 20.0 } else if side > 0.0 { 9.0 } else { 0.0 };
            while s < middle + RESORT[1] {
                let (kind, paint, back, gap) = (roll(), (roll() * 3.0) as u8, roll(), roll());
                let t = (s - middle - RESORT[0]) / (RESORT[1] - RESORT[0]);
                let kind = if row == 0 && kind > 0.35 + 0.3 * t { HouseKind::Hotel } else if kind < 0.3 { HouseKind::Tower } else { HouseKind::Flats };
                let (half, ..) = kind.size();
                let front = FRONTS[0] + (FRONTS[1] - FRONTS[0]) * t + if row == 0 { back * 2.0 } else { 30.0 + back * 8.0 };
                s += half.x;
                let house = plot(road, s, side * (front + half.y), kind, paint, 0.0, 15.0, &out, &land);
                s += half.x + 6.0 + gap * if row == 0 { 8.0 } else { 40.0 };
                out.extend(house);
            }
        }
    }
    for row in 0..2 {
        for side in [-1.0f32, 1.0] {
            let mut s = middle - HALF * if row == 0 { 1.0 } else { 0.7 };
            while s < middle + HALF * if row == 0 { 1.0 } else { 0.7 } {
                let (kind, paint, back, gap, turn) = (roll(), (roll() * 3.0) as u8, roll(), roll(), (roll() - 0.5) * 0.4);
                let chapel = !out.iter().any(|h| h.kind == HouseKind::Chapel) && row == 0 && s > middle - 30.0;
                let kind = if chapel { HouseKind::Chapel } else if kind < 0.5 { HouseKind::Chalet } else if kind < 0.8 || row == 0 { HouseKind::Stone } else { HouseKind::Barn };
                let (half, ..) = kind.size();
                let lane = side * (8.5 + half.y + back * 7.0 + row as f32 * 26.0);
                let from = s;
                s += half.x * 2.0 + 5.0 + gap * 9.0;
                // The men of the escort stand here.
                let waits = |f: &Foe| f.kind == TargetKind::Man && (f.from == From::Left) == (side < 0.0)
                    && from > f.at * road.length() - 9.0 && from < f.at * road.length() + f.count as f32 * 5.0 + 9.0;
                if row == 0 && foes.iter().any(waits) { continue; }
                out.extend(plot(road, from, lane, kind, paint, turn, 9.0, &out, &land));
            }
        }
    }
    out
}

/// A house `s` metres along the road and `lane` to its right, if the land there
/// is no steeper than `steep` metres from end to end and it is clear of `out`.
#[allow(clippy::too_many_arguments)]
fn plot(road: &Road, s: f32, lane: f32, kind: HouseKind, paint: u8, turn: f32, steep: f32, out: &[House], land: &impl Fn(Vec2) -> Option<f32>) -> Option<House> {
    let (p, way) = road.at(s);
    let across = Vec2::new(-way.y, way.x);
    let c = Vec2::new(p.x, p.z) + across * lane;
    let front = -across * lane.signum();
    let mut house = House { kind, at: Vec3::new(c.x, 0.0, c.y), heading: front.x.atan2(-front.y) + turn, paint };
    let [a, b, d, e] = house.corners();
    let heights = [c, a, b, d, e].map(land).into_iter().collect::<Option<Vec<f32>>>()?;
    let (low, high) = heights.iter().fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(*y), h.max(*y)));
    if high - low > steep || (heights[0] - p.y).abs() > steep + 4.0 { return None; }
    // A bend in the road brings houses together, or onto the road.
    let by_road: Vec<(f32, f32)> = (-120..120).map(|k| road.at(s + k as f32 * 2.0).0).map(|q| (q.y, house.off(Vec2::new(q.x, q.z)))).collect();
    if by_road.iter().any(|(_, off)| *off < 5.0) { return None; }
    if out.iter().any(|o| house.gap(o) < 4.0) { return None; }
    // Into the slope rather than on stilts. And no higher or lower than the
    // banks to the road and to the houses round it can take up, or they would
    // bend each other.
    let level = heights[0] * 0.7 + (low * 0.5 + p.y * 0.5) * 0.3;
    let (low, high) = by_road.into_iter().map(|(y, off)| (y, off - PLOT - 4.0)).chain(out.iter().map(|o| (o.at.y, house.gap(o) - 2.0 * PLOT)))
        .map(|(y, wide)| (y, BANK * wide.max(0.0)))
        .fold((f32::MIN, f32::MAX), |(low, high), (y, bank)| (low.max(y - bank), high.min(y + bank)));
    house.at.y = level.clamp(low, high.max(low));
    (low <= high).then_some(house)
}

/// The footbridges over the road, where blocks face each other.
pub fn bridges(road: &Road, share: f32, houses: &[House]) -> Vec<Bridge> {
    let middle = road.length() * share;
    let mut out: Vec<Bridge> = Vec::new();
    let mut s = middle + RESORT[0] + 30.0;
    while s < middle + RESORT[1] {
        let (p, way) = road.at(s);
        let (c, across) = (Vec2::new(p.x, p.z), Vec2::new(-way.y, way.x));
        let y = p.y + BRIDGE.2;
        // The wall on either side, the same across the bridge's width.
        let wall = |side: f32| {
            let hit = |along: f32| (20..60).map(|k| k as f32 * 0.5).find(|d| houses.iter().any(|h| h.kind.tall() && h.at.y + h.kind.size().1 > y + BRIDGE.1 + 2.0 && h.off(c + way * along + across * side * *d) == 0.0));
            let (a, b) = (hit(-3.0)?, hit(3.0)?);
            ((a - b).abs() < 1.5).then_some(a.max(b))
        };
        if let (Some(left), Some(right)) = (wall(-1.0), wall(1.0)) {
            let c = c + across * (right - left) * 0.5;
            out.push(Bridge { at: Vec3::new(c.x, y, c.y), heading: across.y.atan2(across.x), half: (left + right) * 0.5 });
            s += 75.0;
        }
        s += 3.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn houses_line_the_road_and_block_the_way() {
        let road = Road::new((0..100).map(|k| { let x = k as f32 * 40.0; Vec3::new(x, 0.0, 200.0 * (x / 600.0).sin()) }).collect());
        let men = Foe { kind: TargetKind::Man, at: 0.62, from: From::Right, village: false, block: false, count: 4, intel: Default::default(), parks: Vec::new() };
        let houses = along(&road, 0.62, &[men], |p| Some(1.0 + (p.x * 0.05).sin() + (p.y * 0.07).sin()));
        assert!((30..90).contains(&houses.len()), "{} houses", houses.len());
        assert!(houses.iter().filter(|h| h.kind.tall()).count() > 12);
        let over = bridges(&road, 0.62, &houses);
        assert!(!over.is_empty());
        for b in &over { assert!((road.at(road.length() * 0.62).0.y + BRIDGE.2 - b.at.y).abs() < 1.0 && (10.0..20.0).contains(&b.half)); }
        assert_eq!(houses.iter().filter(|h| h.kind == HouseKind::Chapel).count(), 1);
        for (k, h) in houses.iter().enumerate() {
            // The banks between them take up what they differ in height.
            for o in &houses[..k] { assert!((h.at.y - o.at.y).abs() <= BANK * (h.gap(o) - 2.0 * PLOT).max(0.0) + 1e-3); }
            // Its front looks at the road: nearer to it than its back.
            let front = Vec2::new(h.heading.sin(), -h.heading.cos());
            let to_road = |p: Vec2| (0..1000).map(|k| { let q = road.at(k as f32 * 4.0).0; Vec2::new(q.x, q.z).distance(p) }).fold(f32::MAX, f32::min);
            let c = Vec2::new(h.at.x, h.at.z);
            assert!(to_road(c + front * 6.0) < to_road(c - front * 6.0));
            let (half, _, ridge) = h.kind.size();
            assert!(to_road(c) > half.y + 3.4);
            assert!((roofs(&houses, h.at.x, h.at.z).unwrap() - h.at.y - ridge).abs() < 1e-3);
        }
        for k in 0..900 { let p = road.at(k as f32 * 4.0).0; assert_eq!(roofs(&houses, p.x, p.z), None); }
    }

    #[test]
    fn a_wall_stops_a_rotor_from_the_side() {
        let frame = Airframe::default();
        let house = Houses::from(vec![House { kind: HouseKind::Tower, at: Vec3::ZERO, heading: 0.6, paint: 0 }]);
        let bridge = [Bridge { at: Vec3::new(100.0, 20.0, 0.0), heading: 0.0, half: 14.0 }];
        let at = |x: f32, y: f32, z: f32| { let b = Body::parked(Vec3::new(x, y, z), 0.0); scrape(&frame, &b, house.walls(&bridge, b.pos, b.pos, 14.0)) };
        assert!(at(20.0, 30.0, 0.0).is_none(), "beside it");
        assert!(at(0.0, 60.0, 0.0).is_none(), "over it");
        let touch = at(14.5, 30.0, 0.0).unwrap();
        assert!(!touch.hull && touch.way.x < -0.7, "{touch:?}");
        assert!(at(8.0, 30.0, 0.0).unwrap().hull);
        assert!(at(100.0, 8.0, 0.0).is_none(), "under the bridge");
        assert!(at(100.0, 20.0, 0.0).is_some() && at(100.0, 26.5, 0.0).is_none());
        // A round goes off at the wall, not behind it.
        let t = house.walls(&[], Vec3::new(20.0, 10.0, 0.0), Vec3::new(-20.0, 10.0, 0.0), 0.0).find_map(|b| b.enter(Vec3::new(20.0, 10.0, 0.0), Vec3::new(-20.0, 10.0, 0.0))).unwrap();
        assert!((8.0..12.0).contains(&(20.0 - 40.0 * t)), "{t}");
        assert!(house.walls(&[], Vec3::ZERO, Vec3::ZERO, 30.0).all(|b| b.enter(Vec3::new(20.0, 10.0, 20.0), Vec3::new(-20.0, 10.0, 20.0)).is_none()));
    }

    /// The index gives what looking at every house gives.
    #[test]
    fn houses_are_found_by_place() {
        let site = crate::city::Site { at: Vec3::new(300.0, 0.0, -200.0), heading: 0.7 };
        let all = crate::city::houses(&site);
        let found = Houses::from(all.clone());
        for k in 0..400 {
            let at = |n: f32| site.at + Vec3::new((k as f32 * n).sin() * 900.0, 12.0, (k as f32 * n * 1.7).cos() * 700.0);
            let (a, b) = (at(0.37), at(0.91));
            assert_eq!(found.roof(a.x, a.z), roofs(&all, a.x, a.z));
            let first = |walls: &mut dyn Iterator<Item = Block>| walls.filter_map(|w| w.enter(a, b)).reduce(f32::min);
            let slow = first(&mut all.iter().flat_map(|h| Houses::from(vec![*h]).walls(&[], h.at, h.at, 1.0).collect::<Vec<_>>()));
            assert_eq!(first(&mut found.walls(&[], a, b, 0.0)), slow, "{a} {b}");
        }
    }
}
