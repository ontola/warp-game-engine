//! A crowded city, and a few armed men in it. Blocks of houses round a market
//! square, streets just wide enough to fly through, and thousands of people
//! who walk round the blocks, stand about the stalls and run when it gets
//! loud. Where they all are follows from [`kern::walk`]; only who was
//! startled or hit is kept. The shapes are drawn by `app/src/city.rs`.
use crate::escort::Tip;
use crate::mission::{Plan, Target, TargetKind, Waypoint};
use crate::spotting::Area;
use crate::village::{House, HouseKind};
use glam::{IVec2, Vec2, Vec3};
pub use kern::walk::{applause, Part, Walk};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// How many blocks there are, what each takes with the street beside it, and
/// what of that is pavement, metres.
pub const BLOCKS: IVec2 = IVec2::new(18, 12);
/// The old centre round the squares, where the sorties play: its first block, and how many.
const CORE: (IVec2, IVec2) = (IVec2::new(6, 4), IVec2::new(6, 4));
pub const PITCH: Vec2 = Vec2::new(84.0, 72.0);
pub const PAVED: Vec2 = Vec2::new(68.0, 56.0);
/// The houses of a block stand within this.
const BUILT: Vec2 = Vec2::new(58.0, 46.0);
/// Where nothing is built: the market, a smaller square, and the bare one
/// before the ministry where people march.
pub const SQUARES: [IVec2; 3] = [IVec2::new(8, 5), IVec2::new(10, 6), IVec2::new(7, 6)];
/// The streets' and the pavements' surface over the levelled ground.
pub const STREET: f32 = 0.10;
pub const KERB: f32 = 0.22;
/// The town with its outer streets.
pub const SIZE: Vec2 = Vec2::new(BLOCKS.x as f32 * PITCH.x + 16.0, BLOCKS.y as f32 * PITCH.y + 16.0);

/// Metres outside its streets over which the levelled ground meets the land again.
pub const FEATHER: f32 = 500.0;

/// What a part of the town is like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum District {
    /// Rows, offices and flats round the squares.
    Centre,
    /// Old houses of six storeys, wall to wall round a yard.
    Rows,
    /// Glass towers and flats.
    Towers,
    /// Halls round a yard.
    Works,
    /// Small houses in gardens, on the edge of the town.
    Homes,
    /// Grass and paths, nothing built.
    Park,
}
/// The ministry looks out over the square where people march.
pub const MINISTRY: IVec2 = IVec2::new(7, 7);
/// Parks at fixed places; more come by chance.
const PARKS: [IVec2; 4] = [IVec2::new(3, 5), IVec2::new(9, 10), IVec2::new(12, 7), IVec2::new(8, 2)];

/// A block of the centre is its number there, for all that is left to chance
/// in it: it stays as it is however far the town grows.
fn number(b: IVec2) -> usize {
    let c = b - CORE.0;
    (if c.cmpge(IVec2::ZERO).all() && c.cmplt(CORE.1).all() { c.y * CORE.1.x + c.x } else { 24 + b.y * BLOCKS.x + b.x }) as usize
}
pub fn district(b: IVec2) -> District {
    let n = number(b);
    if n < 24 { return District::Centre; }
    if PARKS.contains(&b) || dice(n, 3) < 0.05 { return District::Park; }
    // A garden is for whoever lives on the very edge, and there only here and there.
    if (b.x == 0 || b.y == 0 || b.x == BLOCKS.x - 1) && dice(n, 9) < 0.45 { return District::Homes; }
    // The edges between them are not ruled lines.
    let p = b.as_vec2() + Vec2::new(dice(n, 4) - 0.5, dice(n, 5) - 0.5) * 1.4;
    if p.y > 9.6 { District::Works } else if p.x > 11.6 && p.y < 6.6 { District::Towers } else { District::Rows }
}

/// Whom a round of the gun hits, who runs from it, and the same for what the
/// Hellfires and the rifles do, metres.
pub const SHELL: f32 = 1.8;
pub const MISSILE: f32 = 8.0;
const FRIGHT: f32 = 48.0;
const RIFLE_FRIGHT: f32 = 26.0;

/// Somebody armed, as `data/mission.luau` gives them.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Foe {
    pub kind: TargetKind,
    /// Metres right and back from the middle of the sortie's square.
    pub at: [f32; 2],
    #[serde(default = "one")] pub count: usize,
    /// A rank: from one to the next, metres. Else they stand about.
    #[serde(default)] pub rank: Option<[f32; 2]>,
    /// Men with rifles round it.
    #[serde(default)] pub guards: usize,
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
    /// Which of [`SQUARES`] it is about.
    #[serde(default)] pub square: usize,
    /// People who march there, before a regime that may open fire.
    #[serde(default)] pub march: Option<March>,
    /// As many already stand there, with nobody before them yet.
    #[serde(default)] pub gathered: usize,
    pub foes: Vec<Foe>,
    /// Those past the centre stand outside the town.
    #[serde(default)] pub outside: bool,
}

impl Definition {
    fn square(&self) -> Vec2 { Site::block(SQUARES[self.square.min(SQUARES.len() - 1)]) }
    /// The guns that stand outside the town, and where (in its directions).
    /// Each is moved to where `find` says it stands best near there.
    pub fn settle(&mut self, site: &Site, find: impl Fn(Vec3) -> Vec3) -> Vec<Vec3> {
        let square = self.square();
        let mut out = Vec::new();
        for f in &mut self.foes {
            let mut p = square + Vec2::from(f.at);
            // Given as if the centre were all there is: as far outside the town's streets.
            let core = CORE.1.as_vec2() * PITCH * 0.5 + Vec2::splat(8.0);
            let past = p - p.clamp(-core, core);
            if past == Vec2::ZERO || !self.outside { continue; }
            p += past.signum() * (SIZE * 0.5 - core) * Vec2::new((past.x != 0.0) as u8 as f32, (past.y != 0.0) as u8 as f32);
            let at = find(site.place(p));
            f.at = (site.inside(at) - square).to_array();
            out.push(at);
        }
        out
    }
}
/// Within the outer streets, `p` in the town's directions.
pub fn inside_town(p: Vec2) -> bool { (p.abs() - SIZE * 0.5).max_element() < 0.0 }

/// A protest and the soldiers before it: nobody may shoot at them until they
/// shoot at the people.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct March {
    /// How many of the town's people march, and how many may die.
    pub people: usize,
    pub spare: u32,
    /// Seconds from the aircraft's arrival to the first shot at them, at least and at most.
    pub calm: [f32; 2],
}

/// How far it has come between the soldiers and the people.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Mood { #[default] Calm, Warned, Aiming, Shooting }

/// Why it was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Loss { Ours, Theirs, First }

#[derive(Clone, Debug, Serialize)]
pub struct Standoff {
    pub mood: Mood,
    /// When the aircraft came, and when they open fire, on the clock.
    pub came: Option<f32>,
    pub opens: f32,
    pub calm: [f32; 2],
    /// People the soldiers killed, and how many are too many.
    pub lost: u32,
    pub spare: u32,
    /// We shot before they did.
    pub first: bool,
    /// Where the people stand.
    pub square: Vec3,
    #[serde(skip)] pub marchers: Range<usize>,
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

/// Where the car waits for the leader: in the street before one of the houses
/// beside the market (in the town's directions, like all of these).
pub const PICK_UP: Vec2 = Vec2::new(56.5, -72.0);
/// The front door of that house.
pub const FRONT_DOOR: Vec2 = Vec2::new(56.5, -58.4);

/// Where a street leaves the town, and which way it goes there.
pub fn exits() -> Vec<(Vec2, Vec2)> {
    let mut out = Vec::new();
    for s in [-1.0f32, 1.0] {
        for i in 0..=BLOCKS.x { out.push((Vec2::new((i - BLOCKS.x / 2) as f32 * PITCH.x, s * SIZE.y * 0.5), Vec2::Y * s)); }
        for j in 0..=BLOCKS.y { out.push((Vec2::new(s * SIZE.x * 0.5, (j - BLOCKS.y / 2) as f32 * PITCH.y), Vec2::X * s)); }
    }
    out
}

/// The way the car takes from [`PICK_UP`] through the streets to one of the
/// [`exits`], its corners rounded.
pub fn way_out((edge, out): (Vec2, Vec2)) -> Vec<Vec2> {
    let mut turns = vec![PICK_UP];
    if out.x == 0.0 { turns.push(Vec2::new(edge.x, PICK_UP.y)); } else if edge.y != PICK_UP.y {
        // By the next street over.
        let x = if out.x > 0.0 { PITCH.x } else { 0.0 };
        turns.extend([Vec2::new(x, PICK_UP.y), Vec2::new(x, edge.y)]);
    }
    turns.push(edge);
    let mut way = vec![PICK_UP];
    for k in 1..turns.len() - 1 {
        const WIDE: f32 = 9.0;
        let (a, b) = (turns[k] + (turns[k - 1] - turns[k]).normalize() * WIDE, turns[k] + (turns[k + 1] - turns[k]).normalize() * WIDE);
        way.extend((0..=6).map(|i| { let t = i as f32 / 6.0; a.lerp(turns[k], t).lerp(turns[k].lerp(b, t), t) }));
    }
    way.push(edge);
    way
}

/// The same number 0 to 1 for the same `i` and `k`.
pub fn dice(i: usize, k: u32) -> f32 {
    let mut v = (i as u32).wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b);
    v = (v ^ v >> 15).wrapping_mul(0x2c1b_3c6d);
    v = (v ^ v >> 13).wrapping_mul(0x297a_2d39);
    ((v ^ v >> 16) >> 8) as f32 / (1u32 << 24) as f32
}

/// Every block of the town, those of the centre first.
pub fn blocks() -> impl Iterator<Item = IVec2> {
    let all = || (0..BLOCKS.x * BLOCKS.y).map(|k| IVec2::new(k % BLOCKS.x, k / BLOCKS.x));
    all().filter(|b| number(*b) < 24).chain(all().filter(|b| number(*b) >= 24))
}
/// The blocks that come within `reach` metres of `p`.
fn blocks_near(p: Vec2, reach: f32) -> impl Iterator<Item = IVec2> {
    let at = |q: Vec2| (q / PITCH + (BLOCKS - 1).as_vec2() * 0.5).round().as_ivec2().clamp(IVec2::ZERO, BLOCKS - 1);
    let (a, b) = (at(p - reach), at(p + reach));
    (a.y..=b.y).flat_map(move |y| (a.x..=b.x).map(move |x| IVec2::new(x, y)))
}

/// Its houses: rows round the market, offices and flats further out.
pub fn houses(site: &Site) -> Vec<House> {
    let mut out = Vec::new();
    for b in blocks().filter(|b| !SQUARES.contains(b)) {
        let (middle, n) = (Site::block(b), number(b));
        let mut put = |kind: HouseKind, x: f32, y: f32, turn: f32| {
            let paint = (dice(n * 8 + out.len(), 1) * 3.0) as u8;
            out.push(House { kind, at: site.place(middle + Vec2::new(x, y)) + Vec3::Y * KERB, heading: site.heading + turn, paint });
        };
        let back = std::f32::consts::PI;
        let (hx, hy) = (BUILT.x * 0.5, BUILT.y * 0.5);
        let round_market = (b - SQUARES[0]).abs().max_element() <= 1;
        let luck = dice(n, 2);
        match if b == MINISTRY { 7 } else { match district(b) {
            District::Centre if round_market => 0,
            District::Centre => 1 + (luck * 4.0) as usize,
            District::Rows => if luck < 0.8 { 8 } else { 3 },
            District::Towers => 2 + (luck * 3.0) as usize,
            District::Works => 5,
            District::Homes => 6,
            District::Park => continue,
        } } {
            7 => put(HouseKind::Ministry, 0.0, 14.0 - hy, 0.0),
            // Halls with their gates to the street, some with a yard beside them.
            5 => {
                let d = HouseKind::Hall.size().0;
                for (k, x) in [d.x - hx, hx - d.x].into_iter().enumerate() { for (j, y) in [d.y - hy, hy - d.y].into_iter().enumerate() {
                    if dice(n * 4 + k * 2 + j, 6) < 0.8 { put(HouseKind::Hall, x, y, if j == 0 { 0.0 } else { back }); }
                } }
            }
            6 => for k in 0..4 { for (j, turn) in [(-1.0f32, 0.0), (1.0, back)] {
                let kind = if dice(n * 8 + k * 2 + (j > 0.0) as usize, 7) < 0.6 { HouseKind::Stone } else { HouseKind::Chalet };
                put(kind, (k as f32 - 1.5) * 15.0, j * (hy - kind.size().0.y - 3.0 * dice(n * 8 + k, 8)), turn);
            } },
            // Rows with their backs to a yard.
            0 | 1 => {
                let d = HouseKind::Terrace.size().0;
                for x in [-d.x, d.x] { put(HouseKind::Terrace, x, d.y - hy, 0.0); put(HouseKind::Terrace, x, hy - d.y, back); }
            }
            // The same closed at the sides: flats on one end, on some on both.
            8 => {
                let (d, f) = (HouseKind::Terrace.size().0, HouseKind::Flats.size().0);
                for x in [-d.x, d.x] { put(HouseKind::Terrace, x, d.y - hy, 0.0); put(HouseKind::Terrace, x, hy - d.y, back); }
                put(HouseKind::Flats, hx - f.y, 0.0, back * 0.5);
                if dice(n, 10) < 0.4 { put(HouseKind::Flats, f.y - hx, 0.0, -back * 0.5); }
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

/// Two rows of stalls stand round the market's fountain, one behind the other:
/// how far out as a share of the square, and what they and their keepers take
/// of it to either side.
pub const STALLS: [f32; 2] = [0.42, 0.74];
const STALL: f32 = 0.075;
/// The strips people walk in, metres wide, and how many fit on a pavement.
const LANE: f32 = 1.0;
const LANES: usize = 4;

/// Where between those rows somebody walks, for `t` from 0 to 1.
fn between_stalls(t: f32) -> f32 {
    let mut at = 0.17 + (0.83 - 4.0 * STALL) * t;
    for s in STALLS { if at > s - STALL { at += 2.0 * STALL; } }
    at
}

/// People who go round the same block.
#[derive(Clone, Debug)]
struct Ring { middle: Vec2, half: Vec2, who: Range<usize> }

/// The crowd: where everybody goes, who changed since the picture was last
/// told, and how many were hit.
#[derive(Clone, Debug, Default)]
pub struct Crowd {
    pub walks: Vec<Walk>, rings: Vec<Ring>, pub changed: Vec<u32>, pub fallen: Vec<Fallen>, pub hit: u32, pub scares: u32,
    /// Those who cry out this tick: how many got a fright, and their places added up.
    pub cries: (u32, Vec3),
    /// What everybody is up to, who left the way round their block, and the
    /// places it went off lately with the time of it.
    minds: Vec<Mind>, loose: Vec<u32>, dangers: Vec<(Vec2, f32)>,
    /// The first `sorted` of the loose by the cell of the town they were in at
    /// `sorted_at`: whoever asks who is near doesn't go through all of them.
    cells: Vec<((i32, i32), u32)>, sorted: usize, sorted_at: f32,
}

/// Side of such a cell in metres, seconds until they are sorted again, and how
/// far somebody runs in the meantime.
const CELL: f32 = 8.0;
const SORTS: f32 = 0.2;
const DRIFT: f32 = 2.0;
fn cell(p: Vec2) -> (i32, i32) { ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32) }

/// What goes on in somebody who was frightened: until when they are, and when
/// they choose a new way.
#[derive(Clone, Copy, Debug)]
struct Mind { calm: f32, due: f32, loose: bool }
impl Default for Mind { fn default() -> Self { Self { calm: 0.0, due: f32::MAX, loose: false } } }

/// Seconds a place stays one to run from, and how many choose a way in a tick:
/// the rest follow in the next, a moment later.
const DREAD: f32 = 14.0;
const AT_ONCE: usize = 220;

/// How near it has to be for the boldest and for the most timid, in frights.
const BOLD: (f32, f32) = (0.55, 1.45);

/// Somebody the crowd's next picture has to show going down: who, what hit them
/// from where, and how hard, 0 at the edge of it to 1 and over in the middle.
#[derive(Clone, Copy, Debug)]
pub struct Fallen { pub who: u32, pub from: Vec3, pub force: f32 }

impl Crowd {
    /// `count` people: a third on the squares, the rest on the pavements.
    pub fn new(site: &Site, count: usize) -> Self { Self::spread(site, count, 1.0 / 3.0) }

    /// The same with a `share` of them on the squares.
    fn spread(site: &Site, count: usize, share: f32) -> Self {
        let mut out = Self::default();
        let blocks: Vec<IVec2> = blocks().collect();
        let on_squares = (count as f32 * share) as usize;
        let quarter = |v: Vec2| (v * 4.0).round() / 4.0;
        // The centre is far busier than what lies round it.
        let busy = |b: &IVec2| match district(*b) { District::Centre => 1.0f32, District::Rows | District::Towers => 0.10, District::Park => 0.08, _ => 0.04 };
        let all: f32 = blocks.iter().map(busy).sum();
        let mut sum = 0.0;
        for b in blocks.iter() {
            let square = SQUARES.iter().position(|s| s == b);
            let upto = |sum: f32| ((count - on_squares) as f32 * (sum / all).min(1.0)).round() as usize;
            let before = upto(sum);
            sum += busy(b);
            let n = number(*b);
            let mut who = upto(sum) - before;
            // The market is three times as busy as the small one.
            if let Some(k) = square { who += [on_squares - on_squares / 4, on_squares / 4, 0][k]; }
            let middle = Site::block(*b);
            let first = out.walks.len();
            for i in first..first + who {
                let edge = if square.is_some() {
                    // Anywhere on it, thinner in the middle where the fountain
                    // is, and not through the stalls or between the tables.
                    let t = dice(i, 3).sqrt();
                    PAVED * 0.5 * if square == Some(0) { between_stalls(t) } else { 0.88 + 0.12 * t }
                } else { BUILT * 0.5 };
                // Nobody walks through anybody: they go in lanes, all in one at
                // the same pace and the same way, evenly apart, and who stands
                // has a strip of their own.
                let still = dice(i, 4) < if square.is_some() { 0.55 } else { 0.12 };
                let (half, lane) = if square.is_some() {
                    let ring = (edge.y / LANE / 2.0).floor() * 2.0 + if still { 1.0 } else { 0.0 };
                    (edge * (ring * LANE / edge.y), ring as usize)
                } else if still { (edge + Vec2::splat(0.5), 0) } else { let lane = (i - first) % LANES; (edge + Vec2::splat(1.0 + LANE * lane as f32), 1 + lane) };
                // Not on a string either.
                let half = quarter(half) + Vec2::splat(((dice(i, 9) * 3.0).floor() - 1.0) * 0.25);
                let pace = (1.0 + 0.5 * dice(n * 64 + lane, 5)) * if dice(n * 64 + lane, 6) < 0.5 { 1.0 } else { -1.0 };
                let share = if square.is_some() || still { dice(i, 7) } else { (((i - first) / LANES) as f32 + 0.6 * dice(i, 7)) / (who / LANES).max(1) as f32 };
                out.walks.push(Walk { middle: site.place(middle) + Vec3::Y * KERB, yaw: -site.heading, half, along: share * 4.0 * (half.x + half.y), since: 0.0,
                    walk: if still { 0.0 } else { pace }, run: 0.0, runs: 0.0, facing: if still { dice(i, 8) * std::f32::consts::TAU } else { 0.0 }, down: false, part: Default::default() });
            }
            out.rings.push(Ring { middle, half: PAVED * 0.5, who: first..first + who });
        }
        out.minds = vec![Mind::default(); out.walks.len()];
        out
    }

    /// The town while `marchers` of its people stand close together on the bare
    /// square, all looking at the ministry (+y), denser towards the front; or, for
    /// a `speech`, at the stage on the other side.
    pub fn marching(site: &Site, count: usize, marchers: usize, speech: bool) -> Self {
        let marchers = marchers.min(count);
        // Everybody is there and not at the market.
        let mut out = Self::spread(site, count - marchers, 0.145);
        let (middle, first) = (Site::block(SQUARES[2]), out.walks.len());
        // The others leave the square to them.
        let ring = number(SQUARES[2]);
        for i in out.rings[ring].who.clone() { let w = &mut out.walks[i]; w.half = Vec2::new(32.5, 26.5); if w.walk == 0.0 { w.walk = 1.2; } }
        for i in first..first + marchers { 
            let p = if speech { listener(i - first) } else { spot(i - first) };
            let mut w = standing(site, middle + p, i);
            if speech {
                w.facing += std::f32::consts::PI;
                // The cheer runs through them from the front.
                w.part = Part::Listener((p.distance(crate::exfil::STAGE) / 55.0).min(0.99));
            }
            out.walks.push(w);
        }
        out.rings.push(Ring { middle, half: Vec2::new(SPILL.y, PAVED.y * 0.5), who: first..first + marchers });
        out.minds = vec![Mind::default(); out.walks.len()];
        out
    }

    /// Those who may be within `reach` metres of `at` (in the town's directions).
    fn near(&self, at: Vec2, reach: f32) -> impl Iterator<Item = usize> + '_ {
        self.rings.iter().filter(move |r| ((at - r.middle).abs() - r.half).max(Vec2::ZERO).length() < reach).flat_map(|r| r.who.clone()).filter(|&i| !self.minds[i].loose)
            .chain(self.loose_near(at, reach))
    }

    /// The loose among them.
    fn loose_near(&self, at: Vec2, reach: f32) -> impl Iterator<Item = usize> + '_ {
        let (low, high) = (cell(at - reach - DRIFT), cell(at + reach + DRIFT));
        (low.0..=high.0).flat_map(move |x| {
            let from = self.cells.partition_point(|c| c.0 < (x, low.1));
            self.cells[from..].iter().take_while(move |c| c.0 <= (x, high.1)).map(|c| c.1 as usize)
        }).chain(self.loose[self.sorted..].iter().map(|&i| i as usize))
    }

    fn sort(&mut self, site: &Site, time: f32) {
        (self.sorted, self.sorted_at) = (self.loose.len(), time);
        self.cells.clear();
        self.cells.extend(self.loose.iter().filter(|&&i| !self.walks[i as usize].down).map(|&i| (cell(site.inside(self.walks[i as usize].at(time))), i)));
        self.cells.sort_unstable();
    }

    /// Whether more than `few` people stand within `reach` metres of `at`.
    pub fn crowded(&self, site: &Site, at: Vec3, reach: f32, few: usize, time: f32) -> bool {
        self.near(site.inside(at), reach).filter(|&i| !self.walks[i].down && self.walks[i].at(time).distance_squared(at) < reach * reach).nth(few).is_some()
    }

    /// Something goes off at `at`: whoever is within `reach` falls, and
    /// everybody within `fright` runs from it, those close by first. How many fell.
    pub fn startle(&mut self, site: &Site, at: Vec3, reach: f32, fright: f32, time: f32) -> u32 {
        let mut fell = 0;
        let place = site.inside(at);
        // One burst of fire is one fright.
        if reach == 0.0 && self.dangers.iter().any(|d| d.0.distance(place) < 8.0 && time - d.1 < 0.25) { return 0; }
        self.scares += 1;
        // Shots from about the same place are one place to run from.
        match self.dangers.iter_mut().find(|d| d.0.distance(place) < 8.0) {
            Some(d) => *d = (place, time),
            None => { if self.dangers.len() >= 8 { self.dangers.remove(0); } self.dangers.push((place, time)); }
        }
        for i in self.near(place, reach.max(fright * BOLD.1)).collect::<Vec<_>>() {
            let w = &mut self.walks[i];
            if w.down { continue; }
            let p = w.at(time);
            let far = p.distance(at);
            if far < reach {
                w.fall(time);
                fell += 1;
                self.fallen.push(Fallen { who: i as u32, from: at, force: 1.15 - far / reach });
                self.changed.push(i as u32);
                self.cries = (self.cries.0 + 1, self.cries.1 + p);
                continue;
            }
            // One runs from what leaves the next standing: no edge to be seen.
            if far >= fright * (BOLD.0 + (BOLD.1 - BOLD.0) * dice(i, 14)) { continue; }
            self.cries = (self.cries.0 + 1, self.cries.1 + p);
            let (luck, scared) = (dice(i ^ self.scares as usize, 10), time < self.minds[i].calm);
            let to = Vec2::new(at.x - p.x, at.z - p.z);
            let m = &mut self.minds[i];
            m.calm = m.calm.max(time + 9.0 + 9.0 * luck);
            // Who runs from it already runs on, who runs to it turns round.
            if scared && w.running(time) && w.way(time).dot(to) < 0.3 * far { continue; }
            // Fear goes through a crowd like a wave, and some freeze first.
            let stunned = if scared { 0.1 } else { 0.05 + far * 0.012 + 0.3 * luck + if dice(i, 12) < 0.08 { 1.4 } else { 0.0 } };
            m.due = m.due.min(time + stunned);
        }
        self.hit += fell;
        fell
    }

    /// Whoever comes to the end of their way, or just got a fright, chooses the next.
    pub fn tick(&mut self, site: &Site, time: f32) {
        self.dangers.retain(|d| time - d.1 < DREAD);
        if !self.loose.is_empty() && !(0.0..SORTS).contains(&(time - self.sorted_at)) { self.sort(site, time); }
        let due: Vec<usize> = (0..self.minds.len()).filter(|&i| self.minds[i].due <= time).take(AT_ONCE).collect();
        for i in due {
            self.minds[i].due = f32::MAX;
            if self.walks[i].down { continue; }
            if !std::mem::replace(&mut self.minds[i].loose, true) { self.loose.push(i as u32); }
            let p = self.walks[i].at(time);
            let q = site.inside(p);
            let luck = |n: u32| dice(i ^ (time * 60.0) as usize, n);
            // Away from all of it, the nearest most.
            let mut away = Vec2::ZERO;
            let mut near = f32::MAX;
            for d in &self.dangers { let v = q - d.0; near = near.min(v.length()); away += v / v.length_squared().max(4.0); }
            let afraid = time < self.minds[i].calm;
            let still = |w: &Walk, look: f32| Walk { along: w.reached(time), since: time, walk: 0.0, run: 0.0, runs: 0.0, facing: look, ..*w };
            // Far enough off they stop and look back, and once it is over some
            // stand about for a while.
            if if afraid { near > 75.0 && luck(30) < 0.6 } else { luck(30) < 0.35 } {
                let w = &mut self.walks[i];
                let was = if w.run < 0.0 || w.walk < 0.0 { 0.0 } else { std::f32::consts::PI };
                *w = still(w, was + (luck(31) - 0.5) * 1.2);
                self.minds[i].due = time + if afraid { 1.5 + 3.0 * luck(32) } else { 5.0 + 20.0 * luck(32) };
                self.changed.push(i as u32);
                continue;
            }
            let ahead = if afraid { away.normalize_or(Vec2::from_angle(luck(33) * std::f32::consts::TAU)) } else { Vec2::from_angle(luck(33) * std::f32::consts::TAU) };
            let (speed, want) = if afraid { (3.6 + 2.2 * dice(i, 9), 14.0 + 26.0 * luck(34)) } else { (1.0 + 0.5 * dice(i, 5), 12.0 + 30.0 * luck(34)) };
            // Everybody has their own idea of away; round a house if one is there.
            let own = (luck(35) - 0.5) * 1.3;
            let side = if luck(36) < 0.5 { -1.0 } else { 1.0 };
            let mut best = (0.0, ahead);
            for turn in [0.0, 0.45, -0.45, 0.9, -0.9, 1.35, -1.35] {
                let dir = Vec2::from_angle((own + turn * side).clamp(-1.45, 1.45)).rotate(ahead);
                let free = free_way(q, dir, want);
                if free > best.0 { best = (free, dir); }
                if free >= want.min(12.0) { break; }
            }
            let w = &mut self.walks[i];
            if best.0 < 2.5 {
                // Cornered: against the wall until there is a way out.
                *w = still(w, std::f32::consts::PI);
                self.minds[i].due = time + 0.8 + 1.5 * luck(37);
            } else {
                let to = site.place(best.1) - site.place(Vec2::ZERO);
                *w = Walk::straight(p, Vec2::new(to.x, to.z).normalize(), best.0, speed, time);
                self.minds[i].due = time + w.runs;
            }
            self.changed.push(i as u32);
        }
    }
}

/// How far somebody at `p` gets along `dir` (both in the town's directions), up
/// to `want` metres: to a house, the market's fountain or the end of the town.
fn free_way(p: Vec2, dir: Vec2, want: f32) -> f32 {
    let mut free = want;
    let per = 1.0 / Vec2::new(if dir.x.abs() < 1e-4 { 1e-4 } else { dir.x }, if dir.y.abs() < 1e-4 { 1e-4 } else { dir.y });
    let edge = SIZE * 0.5 - Vec2::ONE;
    let out = ((edge * per.signum() - p) * per).min_element();
    free = free.min(out.max(0.0));
    for b in blocks_near(p, want + PITCH.x * 0.5) {
        let mut half = match SQUARES.iter().position(|s| *s == b) { None => BUILT * 0.5 + Vec2::splat(0.4), Some(0) => Vec2::splat(4.5), _ => continue };
        let q = p - Site::block(b);
        if (q.abs() - half).max_element() > free { continue; }
        // Who stands right against the wall gets off along it.
        if (q.abs() - half).max_element() < 0.0 { half -= Vec2::splat(0.35); }
        let (a, c) = ((-half - q) * per, (half - q) * per);
        let (enter, leave) = (a.min(c).max_element(), a.max(c).min_element());
        if enter < leave && leave > 0.0 { free = free.min((enter - 0.3).max(0.0)); }
    }
    free
}

/// How far to either side of the middle of the square they fill the streets along
/// it: from the edge of the pavement to the houses across.
const SPILL: Vec2 = Vec2::new(28.0, 49.0);

/// Where the `n`th marcher stands, from the middle of the square: most on it, the
/// rest in the streets on both sides, thinner to the far end.
pub fn spot(n: usize) -> Vec2 {
    if dice(n, 47) < 0.36 {
        let side = if dice(n, 48) < 0.5 { 1.0 } else { -1.0 };
        return Vec2::new(side * (SPILL.x + (SPILL.y - SPILL.x) * dice(n, 40).powf(1.25)), -24.0 + 48.0 * dice(n, 41).powf(0.85));
    }
    let deep = dice(n, 41).powf(0.7);
    Vec2::new((dice(n, 40) - 0.5) * 66.0 * (0.86 + 0.14 * deep), -21.0 + 44.0 * deep)
}

/// The same at a speech: they turn their backs on the soldiers, densest at the stage.
pub fn listener(n: usize) -> Vec2 { let p = spot(n); Vec2::new(p.x, 2.0 - p.y) }

/// The height of the ground at `q` from the middle of a square: its pavement or the street.
pub fn footing(q: Vec2) -> f32 { if (q.abs() - PAVED * 0.5).max_element() < 0.0 { KERB } else { STREET } }

/// Somebody who stands at `p` and looks at +y, give or take: on the edge of a
/// block of their own size, to run round it.
fn standing(site: &Site, p: Vec2, i: usize) -> Walk {
    let middle = Site::block(SQUARES[2]);
    let q = p - middle;
    let half = Vec2::new((q.x.abs() * 4.0 + 6.0).ceil().max(124.0) / 4.0, (q.y.abs() * 4.0).round().max(2.0) / 4.0);
    let r = 1.5f32.min(half.y);
    let side = 2.0 * (half - Vec2::splat(r));
    let turn = std::f32::consts::FRAC_PI_2;
    let lap = 2.0 * (side.x + side.y + 2.0 * turn * r);
    // Along -y the way leads to +x, along +y back again.
    let (along, facing) = if q.y < 0.0 { (q.x + 0.5 * side.x, -turn) } else { (0.5 * lap - q.x + 0.5 * side.x, turn) };
    Walk { middle: site.place(middle) + Vec3::Y * footing(q), yaw: -site.heading, half, along, since: 0.0, walk: 0.0, run: 0.0, runs: 0.0, facing: facing + (dice(i, 42) - 0.5) * 0.7, down: false, part: Default::default() }
}

/// The sortie in the town.
#[derive(Clone, Debug, Serialize)]
pub struct City {
    pub site: Site,
    /// Its people in the plan's targets.
    pub foes: Range<usize>,
    pub limit: u32,
    pub standoff: Option<Standoff>,
    /// It is about the guns round the town: with those gone it is done, and the
    /// next of them is the way to go.
    pub hunt: bool,
    #[serde(skip)] pub crowd: Crowd,
}

/// Seconds between the salvos of the warning, and how long it lasts: three.
pub const SALVO: f32 = 4.0;
const WARNING: f32 = 2.0 * SALVO + 2.0;
/// Who is this near to a warning salvo gives way.
const WARN_FRIGHT: f32 = 34.0;

impl Standoff {
    /// When the warning shots begin: halfway.
    pub fn warns(&self) -> f32 { self.came.map_or(f32::MAX, |came| came + (self.opens - came) * 0.5) }
    /// Weapons are up for the warning, or it is being fired.
    pub fn warning(&self, time: f32) -> bool { self.mood == Mood::Warned && time - self.warns() < WARNING }
}

impl City {
    /// Shots in the air before the marchers: the first rows back off.
    pub fn warn(&mut self, from: Vec3, time: f32) { self.crowd.startle(&self.site, from, 0.0, WARN_FRIGHT, time); }
    pub fn shell(&mut self, at: Vec3, time: f32) -> u32 { self.crowd.startle(&self.site, at, SHELL, FRIGHT, time) }
    pub fn missile(&mut self, at: Vec3, time: f32) -> u32 { self.crowd.startle(&self.site, at, MISSILE, FRIGHT * 1.5, time) }
    pub fn rifle(&mut self, at: Vec3, time: f32) { self.crowd.startle(&self.site, at, 0.0, RIFLE_FRIGHT, time); }
    /// An anti-aircraft gun fires.
    pub fn cannon(&mut self, at: Vec3, time: f32) { self.crowd.startle(&self.site, at, 0.0, FRIGHT, time); }
    /// Nobody may shoot at the soldiers yet.
    pub fn hold_fire(&self) -> bool { self.standoff.as_ref().is_some_and(|s| s.mood < Mood::Shooting) }
    /// It stands in the open before the marchers; the others watch from roofs
    /// and side streets.
    pub fn before_people(&self, t: &Target) -> bool {
        let q = self.site.inside(t.pos) - Site::block(SQUARES[2]);
        self.standoff.is_some() && q.x.abs() < 32.0 && (24.0..42.0).contains(&q.y) && t.pos.y < self.site.at.y + 1.0
    }
    /// It shoots at the marchers once it comes to that; one in three of those
    /// before them, and everybody else, shoots at the aircraft.
    pub fn at_people(&self, t: &Target, k: usize) -> bool { k % 3 != 0 && self.before_people(t) }
    /// A burst from `from` into the marchers: one of them falls, near the front, and all run.
    pub fn volley(&mut self, from: Vec3, luck: f32, time: f32) -> Option<Vec3> {
        let s = self.standoff.as_mut()?;
        let near = |i: &usize| { let w = &self.crowd.walks[*i]; (!w.down).then(|| w.at(time).distance(from)) };
        let mut close: Vec<(f32, usize)> = s.marchers.clone().filter_map(|i| near(&i).filter(|d| *d < 70.0).map(|d| (d, i))).collect();
        if close.is_empty() { return None; }
        let few = close.len().min(200);
        close.select_nth_unstable_by(few - 1, |a, b| a.0.total_cmp(&b.0));
        let i = close[(luck * few as f32) as usize % few].1;
        let w = &mut self.crowd.walks[i];
        let at = w.at(time);
        w.fall(time);
        self.crowd.fallen.push(Fallen { who: i as u32, from: at.lerp(from, 0.02) + Vec3::Y * 1.2, force: 0.06 });
        self.crowd.changed.push(i as u32);
        s.lost += 1;
        // They run from who shot, not from who fell.
        self.crowd.startle(&self.site, from, 0.0, from.distance(at) + 26.0, time);
        Some(at)
    }
    pub fn loss(&self) -> Option<Loss> {
        let s = self.standoff.as_ref();
        if s.is_some_and(|s| s.first) { Some(Loss::First) } else if self.crowd.hit > self.limit { Some(Loss::Ours) } else if s.is_some_and(|s| s.lost > s.spare) { Some(Loss::Theirs) } else { None }
    }
}

impl Plan {
    /// The town and who walk there, whatever the sortie.
    pub fn people(&self) -> Option<&City> { self.city.as_ref().or(self.bystanders.as_ref()) }
    pub fn people_mut(&mut self) -> Option<&mut City> { self.city.as_mut().or(self.bystanders.as_mut()) }
    /// The town's people in a sortie elsewhere.
    pub fn with_bystanders(mut self, def: &Definition, site: Site) -> Self {
        if self.city.is_none() { self.bystanders = Some(City { site, foes: 0..0, limit: def.limit, standoff: None, hunt: false, crowd: Crowd::new(&site, def.people) }); }
        self
    }

    /// Add the armed men of the town to the targets, so that the picture of any
    /// sortie has them. It is the sortie when `on`; else none of them is there.
    /// `way`: from the base to the town ([`crate::mission::route`]); `ground`
    /// is the height of the land round it.
    pub fn with_city(mut self, def: &Definition, site: Site, on: bool, way: &[Vec3], ground: impl Fn(f32, f32) -> f32) -> Self {
        let first = self.targets.len();
        self.sorties.push(first);
        let mut groups = Vec::new();
        let square = def.square();
        let mut hunt = false;
        for f in &def.foes {
            let who = self.targets.len()..self.targets.len() + f.count + f.guards;
            hunt |= def.march.is_none() && !inside_town(square + Vec2::from(f.at));
            for k in 0..f.count + f.guards {
                let kind = if k < f.count { f.kind } else { TargetKind::Man };
                // A few steps apart, not in a line.
                let off = if k >= f.count { Vec2::from_angle((k - f.count) as f32 * 2.4 + 0.7) * 6.5 } else if let Some(r) = f.rank { Vec2::from(r) * (k as f32 - (f.count - 1) as f32 * 0.5) } else if f.count == 1 { Vec2::ZERO } else { Vec2::from_angle(k as f32 * 2.4) * 1.7 * (k as f32 + 0.4).sqrt() };
                let p = square + Vec2::from(f.at) + off;
                let at = site.place(p);
                let on_roof = self.houses.roof(at.x, at.z);
                let y = if inside_town(p) { on_roof.map_or(site.at.y + if kind == TargetKind::Man { KERB } else { STREET }, |r| r + 0.02) } else { ground(at.x, at.z) };
                let mut t = Target::new(kind, Vec3::new(at.x, y, at.z), site.heading + if kind == TargetKind::Man && f.rank.is_none() { dice(first + k, 11) * 6.0 } else { 0.0 });
                t.present = on;
                self.targets.push(t);
            }
            groups.push((who, f.intel));
        }
        if !on { return self; }
        for t in &mut self.targets[..first] { t.present = false; }
        // The leader speaks, and the car waits for them.
        if def.march.is_some() {
            self.exfil = Some(crate::exfil::Exfil::new(&site));
            if let Some(car) = self.targets[..first].iter_mut().find(|t| t.kind == TargetKind::Car) { car.present = true; }
        }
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
        let goal = if def.march.is_some() { site.place(square) } else { site.at };
        self.objective = goal;
        self.objective_radius = if hunt { SIZE } else { CORE.1.as_vec2() * PITCH }.length() * 0.5;
        self.waypoints = way.iter().enumerate().map(|(i, &pos)| Waypoint { name: format!("RING {}", i + 1), pos }).collect();
        self.waypoints.push(Waypoint { name: def.name.to_uppercase(), pos: goal });
        let marchers = def.march.map_or(0, |m| m.people.min(def.people));
        let standoff = def.march.map(|m| Standoff { mood: Mood::Calm, came: None, opens: f32::MAX, calm: m.calm, lost: 0, spare: m.spare, first: false, square: goal, marchers: def.people - marchers..def.people });
        let marchers = marchers.max(def.gathered.min(def.people));
        let crowd = if marchers > 0 { Crowd::marching(&site, def.people, marchers, def.march.is_some()) } else { Crowd::new(&site, def.people) };
        self.city = Some(City { site, foes: first..self.targets.len(), limit: def.limit, standoff, hunt, crowd });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site { Site { at: Vec3::new(300.0, 40.0, -900.0), heading: 0.6 } }

    /// The car gets out of every street end without driving through a house,
    /// over a pavement or round a corner in one step.
    /// The car that waits in Hold Fire was drawn between where it stood and
    /// where it was first put, in every frame.
    /// A shell in an empty field makes nobody cry out, one in the square many.
    #[test]
    fn only_who_is_there_cries_out() {
        let site = site();
        let mut crowd = Crowd::marching(&site, 3000, 1000, false);
        crowd.startle(&site, site.at + Vec3::X * 9000.0, 0.0, 60.0, 1.0);
        assert_eq!(crowd.cries.0, 0);
        let there = crowd.walks[0].at(3.0);
        crowd.startle(&site, there, 0.0, 60.0, 3.0);
        assert!(crowd.cries.0 > 0 && (crowd.cries.1 / crowd.cries.0 as f32).distance(there) < 90.0);
    }

    #[test]
    fn what_stands_still_is_not_drawn_in_between() {
        let mut w = over_the_march();
        wait(&mut w, 2.0 / crate::TICK_HZ);
        for (k, t) in w.plan.targets.iter().enumerate().filter(|(_, t)| t.present) { assert!(t.velocity().length() < 9.0 && (t.prev.1 - t.heading).abs() < 0.1, "{k}: {:?} {:?}", t.kind, t.prev); }
    }

    #[test]
    fn the_car_gets_out_by_every_street() {
        let site = Site::default();
        let houses = houses(&site);
        for exit in exits() {
            let way = way_out(exit);
            assert!(way[0] == PICK_UP && *way.last().unwrap() == exit.0);
            for w in way.windows(2) {
                let steps = (w[0].distance(w[1]) / 2.0).ceil() as usize;
                for k in 0..=steps {
                    let p = w[0].lerp(w[1], k as f32 / steps.max(1) as f32);
                    assert!(crate::village::roofs(&houses, p.x, p.y).is_none(), "{exit:?}: a house at {p}");
                    let paved = blocks().any(|b| { let d = (p - Site::block(b)).abs() - PAVED * 0.5; d.x < -1.0 && d.y < -1.0 });
                    assert!(!paved, "{exit:?}: the pavement at {p}");
                }
            }
            for w in way.windows(3) { assert!((w[1] - w[0]).normalize_or(Vec2::X).dot((w[2] - w[1]).normalize_or(Vec2::X)) > 0.9, "{exit:?}: a kink at {}", w[1]); }
        }
    }

    /// Whoever walks on a pavement meets nobody in their own lane.
    #[test]
    fn lanes_go_one_way() {
        let crowd = Crowd::new(&Site::default(), 10_000);
        let ring = &crowd.rings[0];
        let mut lanes = std::collections::HashMap::<i32, Vec<f32>>::new();
        for w in ring.who.clone().map(|i| &crowd.walks[i]).filter(|w| w.walk != 0.0) { lanes.entry((w.half.x - BUILT.x * 0.5).round() as i32).or_default().push(w.walk); }
        assert_eq!(lanes.len(), LANES);
        for (lane, paces) in lanes { assert!(paces.iter().all(|p| *p == paces[0]), "lane {lane}: {paces:?}"); }
    }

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
            assert!(crate::village::roofs(&houses, p.x, p.z).is_none(), "{p}");
            assert!((site.inside(p).abs() - SIZE * 0.5).max_element() < 0.0);
        } }
    }

    #[test]
    fn marchers_stand_where_they_should_and_look_at_the_soldiers() {
        let site = site();
        let crowd = Crowd::marching(&site, 5000, 2000, false);
        assert_eq!(crowd.walks.len(), 5000);
        let middle = Site::block(SQUARES[2]);
        for n in 0..2000 {
            let w = &crowd.walks[3000 + n];
            let p = site.inside(w.at(9.0)) - middle;
            assert!((p - spot(n)).length() < 1.6, "{n}: {p} for {}", spot(n));
            assert_eq!(w.at(0.0), w.at(80.0));
        }
        // All out of the soldiers' street.
        assert!(crowd.walks[3000..].iter().all(|w| site.inside(w.at(0.0)).y - middle.y < 25.0));
    }

    /// Whatever goes off, everybody gets away from it their own way: not
    /// towards it, not through a wall and without a jump.
    #[test]
    fn people_scatter_from_where_it_goes_off() {
        let (site, houses) = (site(), houses(&site()));
        let middle = Site::block(SQUARES[2]);
        for spot in [Vec2::Y * 24.0, Vec2::ZERO, Vec2::new(-20.0, -10.0)] {
            let mut crowd = Crowd::marching(&site, 4000, 1500, false);
            let at = site.place(middle + spot);
            let place = |c: &Crowd, t: f32| -> Vec<Vec3> { c.walks.iter().map(|w| w.at(t)).collect() };
            let before = place(&crowd, 20.0);
            crowd.startle(&site, at, 0.0, FRIGHT, 20.0);
            let step = 1.0 / 60.0;
            let mut last = before.clone();
            let mut slowest = 0.0f32;
            for k in 1..=(40.0 / step) as usize {
                let t = 20.0 + k as f32 * step;
                let clock = std::time::Instant::now();
                crowd.tick(&site, t);
                slowest = slowest.max(clock.elapsed().as_secs_f32());
                let now = place(&crowd, t);
                for (i, (a, b)) in last.iter().zip(&now).enumerate() {
                    assert!(a.distance(*b) < 0.15, "{i} jumps from {a} to {b} at {t}");
                    if k % 30 == 0 { assert!(crate::village::roofs(&houses, b.x, b.z).is_none(), "{i} in a house at {b}"); }
                }
                last = now;
                if k == 240 {
                    let who: Vec<usize> = (0..before.len()).filter(|&i| before[i].distance(at) < FRIGHT * 0.8).collect();
                    let nearer = who.iter().filter(|&&i| last[i].distance(at) < before[i].distance(at) - 1.0).count();
                    assert!(nearer * 50 < who.len(), "{nearer} of {} came nearer", who.len());
                    let gone = who.iter().filter(|&&i| last[i].distance(at) > before[i].distance(at) + 5.0).count();
                    assert!(gone * 10 > who.len() * 8, "{gone} of {} got away", who.len());
                    // Every which way: no eighth of the circle has a third of them.
                    let mut ways = [0; 8];
                    for &i in &who { let d = last[i] - before[i]; ways[((d.z.atan2(d.x) / std::f32::consts::TAU + 1.0) * 8.0) as usize % 8] += 1; }
                    assert!(spot != Vec2::ZERO || ways.iter().all(|n| n * 3 < who.len()), "{ways:?}");
                }
            }
            println!("slowest tick {:.2} ms", slowest * 1e3);
        }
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
        for k in 0..480 { crowd.tick(&site, 50.0 + k as f32 / 60.0); }
        assert!(crowd.changed.len() >= about);
        assert!(near(&crowd, 20.0, 58.0) < about / 4);
        // Those far off never heard of it.
        assert!(crowd.loose.len() < 2500, "{}", crowd.loose.len());
    }

    /// Over the bare square of the march, 120 m up, the soldiers before it.
    fn over_the_march() -> crate::World {
        let w = crate::World::on_flat(0.0);
        let def = crate::mission::Definition::read(crate::MISSION_SOURCE).unwrap();
        let site = Site { at: Vec3::new(1500.0, 0.0, 0.0), heading: 0.0 };
        let mut plan = Plan::place(&def, w.plan.base, 0.0, |_, _| 0.0);
        plan.houses = houses(&site).into();
        let mut march = def.protest.clone().unwrap();
        (march.people, march.march.as_mut().unwrap().calm) = (4000, [6.0, 6.0]);
        let plan = plan.with_city(&march, site, true, &[], |_, _| 0.0);
        let mut w = crate::World::new(w.cockpit, plan).hot();
        w.progress.phase = crate::mission::Phase::Engage;
        w.on_ground = false;
        w.body.pos = w.plan.objective + Vec3::Y * 120.0;
        w
    }

    fn wait(w: &mut crate::World, seconds: f32) {
        for _ in 0..(seconds * crate::TICK_HZ) as usize {
            // It hangs there whatever hits it.
            (w.body.pos, w.body.vel, w.damage) = (w.plan.objective + Vec3::Y * 120.0, Vec3::ZERO, 0.0);
            w.tick([crate::SeatInput::default(); 2], &crate::flight::Flat(0.0));
        }
    }

    #[test]
    fn the_warning_is_three_salvos_and_the_first_rows_back_off() {
        let mut w = over_the_march();
        w.plan.city.as_mut().unwrap().standoff.as_mut().unwrap().calm = [40.0, 40.0];
        let mut salvos: Vec<f32> = Vec::new();
        let mut shots = 0;
        for _ in 0..(35.0 * crate::TICK_HZ) as usize {
            wait(&mut w, 1.0 / crate::TICK_HZ);
            let n = w.events.iter().filter(|e| matches!(e, crate::Event::EnemyShot { .. })).count();
            if n > 0 { shots += n; if salvos.last().is_none_or(|s| w.clock() - s > 1.0) { salvos.push(w.clock()); } }
        }
        assert_eq!(salvos.len(), 3, "{salvos:?}");
        assert!(shots >= 6, "{shots}");
        let c = w.plan.city.as_ref().unwrap();
        let s = c.standoff.as_ref().unwrap();
        let loose = c.crowd.minds[s.marchers.clone()].iter().filter(|m| m.loose).count();
        assert!(s.lost == 0 && loose > 20 && loose < s.marchers.len() / 3, "{loose} of {}", s.marchers.len());
    }

    #[test]
    fn nobody_shoots_before_the_regime_does() {
        let mut w = over_the_march();
        let guns: Vec<usize> = w.plan.targets.iter().enumerate().filter(|(_, t)| t.present && t.kind == TargetKind::Aa).map(|(k, _)| k).collect();
        assert!(!guns.is_empty(), "they keep still for now");
        assert!(w.plan.targets.iter().any(|t| t.present && t.pos.y > 15.0), "somebody stands on a roof");
        wait(&mut w, 5.0);
        let s = w.plan.city.as_ref().unwrap().standoff.as_ref().unwrap();
        assert!(w.hold_fire() && s.lost == 0 && s.mood == Mood::Aiming, "{:?}", s.mood);
        assert!(w.rounds.iter().all(|r| !r.enemy));
        let mut shots = false;
        for _ in 0..40 { wait(&mut w, 0.25); shots |= w.rounds.iter().any(|r| r.enemy); }
        let c = w.plan.city.as_ref().unwrap();
        let s = c.standoff.as_ref().unwrap();
        assert!(!w.hold_fire() && s.lost > 0 && shots, "{} lost", s.lost);
        let ran = c.crowd.minds[s.marchers.clone()].iter().filter(|m| m.loose).count();
        assert!(ran > s.marchers.len() / 2, "{ran} ran");
    }

    #[test]
    fn who_shoots_first_has_lost() {
        let mut w = over_the_march();
        wait(&mut w, 2.0);
        let k = w.plan.city.as_ref().unwrap().foes.start;
        w.plan.targets[k].health = 0.5;
        wait(&mut w, 0.1);
        assert_eq!(w.plan.city.as_ref().unwrap().loss(), Some(Loss::First));
        assert_eq!(w.progress.phase, crate::mission::Phase::Failed);
    }

    /// What the team says it sees is marked, that and no more.
    #[test]
    fn the_team_marks_the_rifles_it_reports() {
        let mut w = over_the_march();
        w.plan.city.as_mut().unwrap().standoff.as_mut().unwrap().calm = [80.0, 80.0];
        let mut told = None;
        for k in 0..40 * 120 {
            // Too high and far off for the crew to make anybody out.
            (w.body.pos, w.body.vel, w.damage) = (w.plan.objective + Vec3::new(400.0, 500.0, 0.0), Vec3::ZERO, 0.0);
            if told.is_none() { for i in w.intel.iter_mut() { (i.known, i.seen, i.ago) = (false, 0.0, 99.0); } }
            w.tick([crate::SeatInput::default(); 2], &crate::flight::Flat(0.0));
            if w.events.iter().any(|e| matches!(e, crate::Event::Team(crate::exfil::Say::Rifles))) { told = Some(k); break; }
        }
        assert!(told.is_some_and(|k| k > 20 * 120), "{told:?}");
        let c = w.plan.city.as_ref().unwrap();
        let known: Vec<usize> = (0..w.plan.targets.len()).filter(|&k| w.intel[k].known).collect();
        let rank = w.plan.targets.iter().filter(|t| t.alive() && c.before_people(t)).count();
        println!("{} of {rank} marked", known.len());
        assert!(known.len() * 3 > rank * 2, "{} of {rank}", known.len());
        assert!(known.iter().all(|&k| c.before_people(&w.plan.targets[k])));
        assert!(w.hold_fire());
    }

    /// With the soldiers gone the team brings the leader to the car; with all of
    /// them left it does not get there.
    #[test]
    fn the_team_gets_the_leader_out_if_somebody_covers_them() {
        use crate::exfil::{Say, Step};
        for covered in [true, false] {
            let mut w = over_the_march();
            wait(&mut w, 5.0);
            assert_eq!(w.plan.exfil.as_ref().unwrap().step, Step::Speech);
            let houses = w.plan.houses.clone();
            let (mut said, mut last) = (Vec::new(), None::<Vec<Vec3>>);
            for k in 0..200 * 120 {
                (w.body.pos, w.body.vel, w.damage) = (w.plan.objective + Vec3::Y * 120.0, Vec3::ZERO, 0.0);
                w.tick([crate::SeatInput::default(); 2], &crate::flight::Flat(0.0));
                said.extend(w.events.iter().filter_map(|e| match e { crate::Event::Team(s) => Some(*s), _ => None }));
                if covered && k == 20 * 120 { for t in w.plan.targets.iter_mut().filter(|t| t.alive()) { t.health = 0.0; } }
                let e = w.plan.exfil.as_ref().unwrap();
                let now: Vec<Vec3> = e.people.iter().map(|f| f.pos).collect();
                if let Some(was) = last { for (a, b) in was.iter().zip(&now) { assert!(Vec2::new(a.x - b.x, a.z - b.z).length() < 0.1, "{a} to {b}"); } }
                for p in &now { assert!(crate::village::roofs(&houses, p.x, p.z).is_none(), "in a house at {p}"); }
                last = Some(now);
                if w.progress.phase != crate::mission::Phase::Engage { println!("{covered}: {:?} after {} s, {:?}, health {:.2}, {said:?}", w.progress.phase, k / 120, e.step, e.health); break; }
            }
            let e = w.plan.exfil.as_ref().unwrap();
            if covered {
                assert_eq!((w.progress.phase, e.step), (crate::mission::Phase::Complete, Step::Aboard));
                assert!(said.contains(&Say::Moving) && said.last() == Some(&Say::Aboard), "{said:?}");
            } else { assert_eq!(w.progress.phase, crate::mission::Phase::Failed); }
        }
    }

    #[test]
    fn a_shell_of_ours_on_the_team_counts() {
        let mut w = over_the_march();
        wait(&mut w, 1.0);
        let e = w.plan.exfil.as_mut().unwrap();
        let at = e.people[7].pos;
        assert_eq!((e.hit(at, SHELL, 1.0), e.lost(), { let p = e.people[0].pos; e.hit(p, SHELL, 1.0) }, e.lost()), (1, false, 1, true));
    }

    /// The guns stand outside the town with their men, the way leads to the
    /// next one that is left, and with the last gun gone it is done.
    #[test]
    fn the_guns_round_the_town_come_first() {
        let mut def = crate::mission::Definition::read(crate::MISSION_SOURCE).unwrap();
        let site = Site { at: Vec3::new(1500.0, 0.0, 0.0), heading: 0.4 };
        let w = crate::World::on_flat(0.0);
        let mut plan = Plan::place(&def, w.plan.base, 0.0, |_, _| 0.0);
        plan.houses = houses(&site).into();
        let guns = def.guns.as_mut().unwrap();
        guns.people = 2000;
        assert_eq!(guns.settle(&site, |p| p + Vec3::X * 5.0).len(), guns.foes.len());
        let plan = plan.with_city(guns, site, true, &[], |_, _| 0.0);
        let mut w = crate::World::new(w.cockpit, plan).hot();
        (w.progress.phase, w.on_ground) = (crate::mission::Phase::Engage, false);
        let left = |w: &crate::World| w.plan.targets.iter().enumerate().filter(|(_, t)| t.kind == TargetKind::Aa && t.alive()).map(|(k, _)| k).collect::<Vec<_>>();
        assert!(left(&w).len() >= 4);
        for &k in &left(&w) { assert!(!inside_town(site.inside(w.plan.targets[k].pos))); }
        while let Some(&k) = left(&w).first() {
            (w.body.pos, w.body.vel, w.damage) = (w.plan.targets[k].pos + Vec3::new(300.0, 120.0, 0.0), Vec3::ZERO, 0.0);
            for _ in 0..13 { w.tick([crate::SeatInput::default(); 2], &crate::flight::Flat(0.0)); }
            assert!(left(&w).iter().any(|&j| w.plan.targets[j].pos == w.plan.objective), "the way leads to one of them");
            w.plan.targets[k].health = 0.0;
        }
        for _ in 0..13 { w.tick([crate::SeatInput::default(); 2], &crate::flight::Flat(0.0)); }
        assert_eq!(w.progress.phase, crate::mission::Phase::Complete);
    }

    #[test]
    fn who_is_near_is_found_without_asking_everybody_who_fled() {
        let site = Site { at: Vec3::ZERO, heading: 0.3 };
        let mut crowd = Crowd::marching(&site, 9000, 7000, true);
        let square = site.place(Site::block(SQUARES[2]));
        let mut time = 5.0;
        for n in 0..1400 {
            if n % 60 == 0 && n < 600 { crowd.startle(&site, square + Vec3::new((n % 7) as f32 * 4.0, 0.0, (n % 5) as f32 * 3.0), 0.0, 60.0, time); }
            time += 1.0 / 120.0;
            crowd.tick(&site, time);
        }
        assert!(crowd.loose.len() > 4000, "{}", crowd.loose.len());
        // Late in a period between two sortings.
        for n in 0..300 {
            let who = crowd.loose[n * 13 % crowd.loose.len()] as usize;
            let at = crowd.walks[who].at(time);
            let all: std::collections::BTreeSet<usize> = (0..crowd.walks.len()).filter(|&i| crowd.minds[i].loose && !crowd.walks[i].down && crowd.walks[i].at(time).distance(at) < 4.0).collect();
            let found: std::collections::BTreeSet<usize> = crowd.loose_near(site.inside(at), 4.0).filter(|&i| !crowd.walks[i].down && crowd.walks[i].at(time).distance(at) < 4.0).collect();
            assert_eq!(all, found);
        }
        let asked: usize = (0..50).map(|n| crowd.loose_near(site.inside(crowd.walks[crowd.loose[n * 70] as usize].at(time)), 4.0).count()).sum();
        assert!(asked / 50 < crowd.loose.len() / 8, "{asked} of {}", crowd.loose.len());
    }
}
