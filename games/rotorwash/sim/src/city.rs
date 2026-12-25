//! A crowded city, and a few armed men in it. Blocks of houses round a market
//! square, streets just wide enough to fly through, and thousands of people
//! who walk round the blocks, stand about the stalls and run when it gets
//! loud. Where they all are follows from [`kern::walk`]; only who was
//! startled or hit is kept. The shapes are drawn by `app/src/city.rs`.
use crate::escort::Tip;
use crate::mission::{Plan, Target, TargetKind, Waypoint};
use crate::spotting::Area;
use crate::village::{self, House, HouseKind};
use glam::{IVec2, Vec2, Vec3};
use kern::walk::Walk;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// How many blocks there are, what each takes with the street beside it, and
/// what of that is pavement, metres.
pub const BLOCKS: IVec2 = IVec2::new(6, 4);
pub const PITCH: Vec2 = Vec2::new(84.0, 72.0);
pub const PAVED: Vec2 = Vec2::new(68.0, 56.0);
/// The houses of a block stand within this.
const BUILT: Vec2 = Vec2::new(58.0, 46.0);
/// Where nothing is built: the market, and a smaller square.
pub const SQUARES: [IVec2; 2] = [IVec2::new(2, 1), IVec2::new(4, 2)];
/// The streets' and the pavements' surface over the levelled ground.
pub const STREET: f32 = 0.10;
pub const KERB: f32 = 0.22;
/// The town with its outer streets.
pub const SIZE: Vec2 = Vec2::new(BLOCKS.x as f32 * PITCH.x + 16.0, BLOCKS.y as f32 * PITCH.y + 16.0);

/// Whom a round of the gun hits, who runs from it, and the same for what the
/// Hellfires and the rifles do, metres.
const SHELL: f32 = 1.8;
const MISSILE: f32 = 8.0;
const FRIGHT: f32 = 48.0;
const RIFLE_FRIGHT: f32 = 26.0;

/// Somebody armed, as `data/mission.luau` gives them.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Foe {
    pub kind: TargetKind,
    /// Metres right and back from the middle of the town.
    pub at: [f32; 2],
    #[serde(default = "one")] pub count: usize,
    #[serde(default)] pub intel: Tip,
}
fn one() -> usize { 1 }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Definition {
    pub name: String,
    pub briefing: String,
    /// People in the streets, and how many of them may be hit.
    pub people: usize,
    pub limit: u32,
    pub foes: Vec<Foe>,
}

/// Where the town lies: its middle on the levelled ground, and which way its
/// blocks run.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Site { pub at: Vec3, pub heading: f32 }

impl Site {
    /// The place `p` metres right and back of the middle, on the ground.
    pub fn place(&self, p: Vec2) -> Vec3 {
        let right = Vec2::from_angle(self.heading);
        let q = right * p.x + right.perp() * p.y;
        self.at + Vec3::new(q.x, 0.0, q.y)
    }
    /// The middle of a block.
    pub fn block(b: IVec2) -> Vec2 { (b.as_vec2() - (BLOCKS - 1).as_vec2() * 0.5) * PITCH }
    /// Where a world position lies in the town.
    pub fn inside(&self, p: Vec3) -> Vec2 {
        let d = Vec2::new(p.x - self.at.x, p.z - self.at.z);
        let right = Vec2::from_angle(self.heading);
        Vec2::new(d.dot(right), d.dot(right.perp()))
    }
}

/// The same number 0 to 1 for the same `i` and `k`.
pub fn dice(i: usize, k: u32) -> f32 {
    let mut v = (i as u32).wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b);
    v = (v ^ v >> 15).wrapping_mul(0x2c1b_3c6d);
    v = (v ^ v >> 13).wrapping_mul(0x297a_2d39);
    ((v ^ v >> 16) >> 8) as f32 / (1u32 << 24) as f32
}

/// Every block of the town.
pub fn blocks() -> impl Iterator<Item = IVec2> { (0..BLOCKS.x * BLOCKS.y).map(|k| IVec2::new(k % BLOCKS.x, k / BLOCKS.x)) }

/// Its houses: rows round the market, offices and flats further out.
pub fn houses(site: &Site) -> Vec<House> {
    let mut out = Vec::new();
    for b in blocks().filter(|b| !SQUARES.contains(b)) {
        let (middle, n) = (Site::block(b), (b.y * BLOCKS.x + b.x) as usize);
        let mut put = |kind: HouseKind, x: f32, y: f32, turn: f32| {
            let paint = (dice(n * 8 + out.len(), 1) * 3.0) as u8;
            out.push(House { kind, at: site.place(middle + Vec2::new(x, y)) + Vec3::Y * KERB, heading: site.heading + turn, paint });
        };
        let back = std::f32::consts::PI;
        let (hx, hy) = (BUILT.x * 0.5, BUILT.y * 0.5);
        let round_market = (b - SQUARES[0]).abs().max_element() <= 1;
        match if round_market { 0 } else { 1 + (dice(n, 2) * 4.0) as usize } {
            // Rows with their backs to a yard.
            0 | 1 => {
                let d = HouseKind::Terrace.size().0;
                for x in [-d.x, d.x] { put(HouseKind::Terrace, x, d.y - hy, 0.0); put(HouseKind::Terrace, x, hy - d.y, back); }
            }
            // A glass tower beside flats.
            2 => {
                let d = HouseKind::Office.size().0;
                put(HouseKind::Office, d.x - hx, 0.0, 0.0);
                let f = HouseKind::Flats.size().0;
                put(HouseKind::Flats, hx - f.x, f.y - hy, 0.0);
                put(HouseKind::Tower, hx - f.x, hy - f.y, back);
            }
            3 => {
                let d = HouseKind::Hotel.size().0;
                for x in [d.x - hx, hx - d.x] { put(HouseKind::Hotel, x, d.y - hy, 0.0); put(HouseKind::Hotel, x, hy - d.y, back); }
            }
            // Two towers across a yard.
            _ => {
                let d = HouseKind::Office.size().0;
                put(HouseKind::Office, hx - d.x, d.y - hy + 4.0, 0.0);
                let t = HouseKind::Tower.size().0;
                put(HouseKind::Tower, t.x - hx, hy - t.y, back);
                put(HouseKind::Tower, t.x - hx, t.y - hy, 0.0);
            }
        }
    }
    out
}

/// People who go round the same block.
#[derive(Clone, Debug)]
struct Ring { middle: Vec2, half: Vec2, who: Range<usize> }

/// The crowd: where everybody goes, who changed since the picture was last
/// told, and how many were hit.
#[derive(Clone, Debug, Default)]
pub struct Crowd { pub walks: Vec<Walk>, rings: Vec<Ring>, pub changed: Vec<u32>, pub hit: u32, pub scares: u32 }

impl Crowd {
    /// `count` people: a third on the squares, the rest on the pavements.
    pub fn new(site: &Site, count: usize) -> Self {
        let mut out = Self::default();
        let blocks: Vec<IVec2> = blocks().collect();
        let on_squares = count / 3;
        let quarter = |v: Vec2| (v * 4.0).round() / 4.0;
        for (n, b) in blocks.iter().enumerate() {
            let square = SQUARES.iter().position(|s| s == b);
            let share = |total: usize, n: usize, of: usize| total * (n + 1) / of - total * n / of;
            let mut who = share(count - on_squares, n, blocks.len());
            // The market is twice as busy as the small one.
            if let Some(k) = square { who += [on_squares - on_squares / 3, on_squares / 3][k]; }
            let middle = Site::block(*b);
            let first = out.walks.len();
            for i in first..first + who {
                let edge = if square.is_some() {
                    // Anywhere on it, thinner in the middle where the fountain is.
                    let t = 0.16 + 0.84 * dice(i, 3).sqrt();
                    PAVED * 0.5 * t
                } else { BUILT * 0.5 + Vec2::splat(0.8 + 3.7 * dice(i, 3)) };
                let half = quarter(edge);
                let still = dice(i, 4) < if square.is_some() { 0.55 } else { 0.12 };
                let pace = (1.0 + 0.6 * dice(i, 5)) * if dice(i, 6) < 0.5 { 1.0 } else { -1.0 };
                out.walks.push(Walk { middle: site.place(middle) + Vec3::Y * KERB, yaw: -site.heading, half, along: dice(i, 7) * 4.0 * (half.x + half.y), since: 0.0,
                    walk: if still { 0.0 } else { pace }, run: 0.0, runs: 0.0, facing: if still { dice(i, 8) * std::f32::consts::TAU } else { 0.0 }, down: false });
            }
            out.rings.push(Ring { middle, half: PAVED * 0.5, who: first..first + who });
        }
        out
    }

    /// Those who may be within `reach` metres of `at` (in the town's directions).
    fn near(rings: &[Ring], at: Vec2, reach: f32) -> impl Iterator<Item = usize> + '_ {
        rings.iter().filter(move |r| ((at - r.middle).abs() - r.half).max(Vec2::ZERO).length() < reach).flat_map(|r| r.who.clone())
    }

    /// Whether more than `few` people stand within `reach` metres of `at`.
    pub fn crowded(&self, site: &Site, at: Vec3, reach: f32, few: usize, time: f32) -> bool {
        Self::near(&self.rings, site.inside(at), reach).filter(|&i| !self.walks[i].down && self.walks[i].at(time).distance_squared(at) < reach * reach).nth(few).is_some()
    }

    /// Something goes off at `at`: whoever is within `reach` falls, and
    /// everybody within `fright` runs. How many fell.
    pub fn startle(&mut self, site: &Site, at: Vec3, reach: f32, fright: f32, time: f32) -> u32 {
        let mut fell = 0;
        self.scares += 1;
        for i in Self::near(&self.rings, site.inside(at), reach.max(fright)) {
            let w = &mut self.walks[i];
            if w.down { continue; }
            let far = w.at(time).distance(at);
            if far < reach { w.fall(time); fell += 1; }
            // Who runs already runs on.
            else if far < fright && !(w.running(time) && time - w.since < 2.5) { w.flee(at, 3.6 + 2.2 * dice(i, 9), 5.0 + 6.0 * dice(i ^ self.scares as usize, 10), time); }
            else { continue; }
            self.changed.push(i as u32);
        }
        self.hit += fell;
        fell
    }
}

/// The sortie in the town.
#[derive(Clone, Debug, Serialize)]
pub struct City {
    pub site: Site,
    /// Its people in the plan's targets.
    pub foes: Range<usize>,
    pub limit: u32,
    #[serde(skip)] pub crowd: Crowd,
}

impl City {
    pub fn shell(&mut self, at: Vec3, time: f32) -> u32 { self.crowd.startle(&self.site, at, SHELL, FRIGHT, time) }
    pub fn missile(&mut self, at: Vec3, time: f32) -> u32 { self.crowd.startle(&self.site, at, MISSILE, FRIGHT * 1.5, time) }
    pub fn rifle(&mut self, at: Vec3, time: f32) { self.crowd.startle(&self.site, at, 0.0, RIFLE_FRIGHT, time); }
    pub fn too_many(&self) -> bool { self.crowd.hit > self.limit }
}

impl Plan {
    /// Add the armed men of the town to the targets, so that the picture of any
    /// sortie has them. It is the sortie when `on`; else none of them is there.
    pub fn with_city(mut self, def: &Definition, site: Site, on: bool, ground: impl Fn(f32, f32) -> f32) -> Self {
        let first = self.targets.len();
        let mut groups = Vec::new();
        for f in &def.foes {
            let who = self.targets.len()..self.targets.len() + f.count;
            for k in 0..f.count {
                // A few steps apart, not in a line.
                let off = if f.count == 1 { Vec2::ZERO } else { Vec2::from_angle(k as f32 * 2.4) * 1.7 * (k as f32 + 0.4).sqrt() };
                let p = Site::block(SQUARES[0]) + Vec2::from(f.at) + off;
                let at = site.place(p);
                let on_roof = village::roofs(&self.houses, at.x, at.z);
                let y = on_roof.map_or(site.at.y + if f.kind == TargetKind::Man { KERB } else { STREET }, |r| r + 0.02);
                let mut t = Target::new(f.kind, Vec3::new(at.x, y, at.z), site.heading + if f.kind == TargetKind::Man { dice(first + k, 11) * 6.0 } else { 0.0 });
                t.present = on;
                self.targets.push(t);
            }
            groups.push((who, f.intel));
        }
        if !on { return self; }
        for t in &mut self.targets[..first] { t.present = false; }
        self.areas.clear();
        self.tips.clear();
        for (n, (who, intel)) in groups.into_iter().enumerate() {
            if intel == Tip::None { continue; }
            let middle = who.clone().map(|k| self.targets[k].pos).sum::<Vec3>() / who.len() as f32;
            let off = Vec2::from_angle(n as f32 * 2.4) * 28.0;
            let exact = intel == Tip::Exact;
            let area = Area { at: middle + if exact { Vec3::ZERO } else { Vec3::new(off.x, 0.0, off.y) }, radius: 60.0, who: who.collect(), told: false };
            if exact { self.tips.push(area); } else { self.areas.push(area); }
        }
        self.name = def.name.clone();
        self.briefing = def.briefing.clone();
        self.objective = site.at;
        self.objective_radius = SIZE.length() * 0.5;
        self.waypoints = crate::mission::route(self.base, site.at, &ground).into_iter().enumerate().map(|(i, pos)| Waypoint { name: format!("RING {}", i + 1), pos }).collect();
        self.waypoints.push(Waypoint { name: def.name.to_uppercase(), pos: site.at });
        self.city = Some(City { site, foes: first..self.targets.len(), limit: def.limit, crowd: Crowd::new(&site, def.people) });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site { Site { at: Vec3::new(300.0, 40.0, -900.0), heading: 0.6 } }

    #[test]
    fn a_block_stays_on_its_pavement_and_streets_are_free() {
        let (site, houses) = (site(), houses(&site()));
        assert!(houses.len() > 75, "{}", houses.len());
        for h in &houses {
            for p in h.corners() {
                let q = site.inside(Vec3::new(p.x, 0.0, p.y));
                let off = blocks().map(|b| ((q - Site::block(b)).abs() - BUILT * 0.5).max_element()).fold(f32::MAX, f32::min);
                assert!(off < 0.01, "{:?} stands {off} m out", h.kind);
            }
        }
        for (k, h) in houses.iter().enumerate() { for o in &houses[..k] { assert!(h.gap(o) > -0.01 && h.at.distance(o.at) > 9.0, "{:?} in {:?}", h.kind, o.kind); } }
    }

    #[test]
    fn nobody_walks_through_a_wall_or_off_the_town() {
        let (site, houses) = (site(), houses(&site()));
        let crowd = Crowd::new(&site, 3000);
        assert_eq!(crowd.walks.len(), 3000);
        for w in &crowd.walks { for t in [0.0, 17.0, 230.0] {
            let p = w.at(t);
            assert!(village::roofs(&houses, p.x, p.z).is_none(), "{p}");
            assert!((site.inside(p).abs() - SIZE * 0.5).max_element() < 0.0);
        } }
    }

    #[test]
    fn a_shell_fells_who_is_close_and_the_rest_runs() {
        let site = site();
        let mut crowd = Crowd::new(&site, 4000);
        let at = site.place(Site::block(SQUARES[0])) + Vec3::Y * KERB;
        let near = |c: &Crowd, r: f32, t: f32| c.walks.iter().filter(|w| !w.down && w.at(t).distance(at) < r).count();
        let (close, about) = (near(&crowd, 12.0, 50.0), near(&crowd, 30.0, 50.0));
        assert!(crowd.crowded(&site, at, 12.0, 3, 50.0) && about > 100);
        let fell = crowd.startle(&site, at, 12.0, FRIGHT, 50.0);
        assert_eq!((fell, crowd.hit), (close as u32, close as u32));
        assert!(crowd.changed.len() >= about);
        assert!(near(&crowd, 20.0, 58.0) < about);
        // Those far off never heard of it.
        assert!(crowd.changed.len() < 3500);
    }
}
