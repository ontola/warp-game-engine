//! The sortie, read from `data/mission.luau`: checklist, route, objective
//! and targets. The definition gives places as bearing and distance from
//! the base; the game resolves them on its terrain into a [`Plan`].
use crate::escort::{self, Escort};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Step {
    pub text: String,
    pub check: String,
    #[serde(default)] pub seat: String,
    /// The console its switch is on, `L` or `R`, printed on the paper checklist.
    #[serde(default)] pub side: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Place { pub name: String, pub bearing: f32, pub distance: f32, #[serde(default)] pub radius: f32 }
impl Place {
    /// Move it to `x` east and `z` south of the base ([`Definition::offset`]'s inverse).
    pub fn at(&mut self, x: f32, z: f32) {
        self.bearing = x.atan2(-z).to_degrees();
        self.distance = x.hypot(z);
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Truck,
    Aa,
    /// An armoured car with a cannon in a turret: missiles and rockets stop it, the gun as good as never.
    Armour,
    /// A pick-up with a gun on the bed.
    Pickup,
    /// A pick-up with a man on the bed who shoots rockets.
    Rocket,
    /// A man with a rifle.
    Man,
    /// The car to protect.
    Car,
    /// A soldiers' car of our own that drives along with it.
    Guard,
}
impl TargetKind {
    /// Whoever shoots at these shoots at friends.
    pub fn ours(self) -> bool { matches!(self, Self::Car | Self::Guard) }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TargetDef { pub kind: TargetKind, pub east: f32, pub north: f32, #[serde(default)] pub heading: f32 }

/// What stands round the targets: to look at, nothing hits it.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum SceneryKind { Tent, Stores, Sandbags, Drums, Mast }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SceneryDef { pub kind: SceneryKind, pub east: f32, pub north: f32, #[serde(default)] pub heading: f32 }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Definition {
    pub name: String,
    pub briefing: String,
    pub checklist: Vec<Step>,
    pub objective: Place,
    pub targets: Vec<TargetDef>,
    #[serde(default)] pub scenery: Vec<SceneryDef>,
    /// The other sortie in this land.
    #[serde(default)] pub escort: Option<escort::Definition>,
    /// The column on the same road.
    #[serde(default)] pub column: Option<crate::column::Definition>,
    /// The first flight in the new machine.
    #[serde(default)] pub lesson: Option<crate::lesson::Definition>,
    /// And the one in the town.
    #[serde(default)] pub city: Option<crate::city::Definition>,
    /// First of all the guns round it.
    #[serde(default)] pub guns: Option<crate::city::Definition>,
    /// The protest there.
    #[serde(default)] pub protest: Option<crate::city::Definition>,
}

pub const CHECKS: &[&str] = &["battery", "anti_collision", "boost_pump", "apu_running", "mfds", "rotor_brake_off", "eng1_idle", "eng2_idle",
    "gens", "apu_off", "levers_fly", "nr_100", "sas", "park_brake_off", "controls", "airborne"];

impl Definition {
    /// All sorties in the town share its people: `count` of them, or as many as the first has.
    pub fn populate(&mut self, count: Option<usize>) {
        let Some(c) = &mut self.city else { return };
        if let Some(n) = count { c.people = n; }
        for p in [&mut self.guns, &mut self.protest].into_iter().flatten() { p.people = c.people; }
    }

    pub fn read(source: &str) -> Result<Self, String> {
        let d: Definition = script::data::read("mission.luau", source, "mission")?;
        for s in &d.checklist {
            if !CHECKS.contains(&s.check.as_str()) { return Err(format!("mission.luau: unknown check {} (one of {})", s.check, CHECKS.join(", "))); }
        }
        if d.objective.radius <= 0.0 { return Err("mission.luau: the objective needs a radius".into()); }
        Ok(d)
    }

    /// Bearing and distance from `base` in the horizontal plane (north is -z).
    pub fn offset(bearing_deg: f32, distance: f32) -> (f32, f32) {
        let b = bearing_deg.to_radians();
        (b.sin() * distance, -b.cos() * distance)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Waypoint { pub name: String, pub pos: Vec3 }

#[derive(Clone, Debug, Serialize)]
pub struct Target { pub kind: TargetKind, pub pos: Vec3, pub heading: f32, /// What is left of it, 1 when whole.
    pub health: f32,
    /// Seconds since it was destroyed.
    pub dead: f32,
    /// Shot to a stop, it burns, and goes up when this runs out: seconds, or
    /// never. 0 for what is whole or has gone up.
    pub fuse: f32,
    /// Part of this sortie.
    pub present: bool,
    /// Nose up, radians, and where it was a tick ago: place, heading, slope.
    pub slope: f32,
    #[serde(skip)] pub prev: (Vec3, f32, f32) }
impl Target {
    pub fn new(kind: TargetKind, pos: Vec3, heading: f32) -> Self { Self { kind, pos, heading, health: 1.0, dead: 0.0, fuse: 0.0, present: true, slope: 0.0, prev: (pos, heading, 0.0) } }
    /// An enemy that can still do harm: to be shot at.
    pub fn alive(&self) -> bool { self.standing() && !self.kind.ours() }
    /// There and in one piece, whoever's it is.
    pub fn standing(&self) -> bool { self.present && self.health > 0.0 }
    /// Out of action and on fire, still in one piece.
    pub fn burning(&self) -> bool { self.present && self.health <= 0.0 && self.fuse > 0.0 }
    /// Blown apart.
    pub fn wrecked(&self) -> bool { self.present && self.health <= 0.0 && self.fuse <= 0.0 }
    /// Its armour: damage is divided by it.
    pub fn armour(&self) -> f32 { match self.kind { TargetKind::Truck => 2.0, TargetKind::Aa => 2.6, TargetKind::Armour => 80.0, TargetKind::Pickup | TargetKind::Rocket => 1.2, TargetKind::Man => 0.12, TargetKind::Car | TargetKind::Guard => 4.0 } }
    /// The middle of its body, what a sight aims at.
    pub fn centre(&self) -> Vec3 { self.pos + Vec3::Y * if self.kind == TargetKind::Man { 0.9 } else { 1.2 } }
    /// Half as wide, high and long as it is, metres.
    pub fn half(&self) -> Vec3 {
        match self.kind {
            TargetKind::Man => Vec3::new(0.35, 0.9, 0.35),
            TargetKind::Truck => Vec3::new(1.3, 1.5, 3.6),
            TargetKind::Armour => Vec3::new(1.5, 1.2, 3.3),
            TargetKind::Aa => Vec3::new(1.2, 1.2, 1.6),
            TargetKind::Pickup | TargetKind::Rocket | TargetKind::Car | TargetKind::Guard => Vec3::new(1.0, 1.0, 2.5),
        }
    }
    /// `p` seen from it: its right, up and back, from the middle of its hull.
    fn beside(&self, p: Vec3) -> Vec3 { glam::Quat::from_rotation_y(self.heading) * (p - self.pos) - Vec3::Y * self.half().y }
    /// How far `p` is from its outside; nothing within.
    pub fn clear(&self, p: Vec3) -> f32 { (self.beside(p).abs() - self.half()).max(Vec3::ZERO).length() }
    /// How far along the way from `a` to `b`, 0 to 1, it is hit.
    pub fn enter(&self, a: Vec3, b: Vec3) -> Option<f32> {
        let (a, half) = (self.beside(a), self.half());
        let way = self.beside(b) - a;
        let (mut near, mut far) = (0.0f32, 1.0f32);
        for i in 0..3 {
            if way[i].abs() < 1e-6 { if a[i].abs() > half[i] { return None; } continue; }
            let (p, q) = ((-half[i] - a[i]) / way[i], (half[i] - a[i]) / way[i]);
            (near, far) = (near.max(p.min(q)), far.min(p.max(q)));
        }
        (near <= far).then_some(near)
    }
    /// Move it there, this tick.
    pub fn put(&mut self, pos: Vec3, heading: f32, slope: f32) {
        self.prev = (self.pos, self.heading, self.slope);
        (self.pos, self.heading, self.slope) = (pos, heading, slope);
    }
    /// It stands where it stands: nothing between two ticks.
    pub fn still(&mut self) { self.prev = (self.pos, self.heading, self.slope); }
    /// Metres a second.
    pub fn velocity(&self) -> Vec3 { (self.pos - self.prev.0) * crate::TICK_HZ }
}

/// A sortie placed on the ground.
#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub name: String,
    pub briefing: String,
    pub checklist: Vec<Step>,
    /// Where the aircraft stands on the pad (its body origin) and its heading.
    pub base: Vec3,
    pub base_heading: f32,
    /// The route: rings in the air to fly through ([`route`]), then the objective.
    pub waypoints: Vec<Waypoint>,
    pub objective: Vec3,
    pub objective_radius: f32,
    pub targets: Vec<Target>,
    /// Kind, place on the ground and heading.
    pub scenery: Vec<(SceneryKind, Vec3, f32)>,
    /// The car to bring home, when that is the sortie ([`Plan::with_escort`]).
    pub escort: Option<Escort>,
    /// The army's column to stop, when that is the sortie ([`Plan::with_column`]).
    pub column: Option<crate::column::Column>,
    /// The first flight, when that is the sortie ([`Plan::with_lesson`]).
    pub lesson: Option<crate::lesson::Lesson>,
    /// The armed men in a crowded town, when that is the sortie ([`Plan::with_city`]).
    pub city: Option<crate::city::City>,
    /// The town's people when the sortie is another one: they have no part in it,
    /// but they are there.
    pub bystanders: Option<crate::city::City>,
    /// The town's ordinary traffic, in every sortie.
    #[serde(skip)] pub traffic: Option<crate::traffic::Traffic>,
    /// Our team on the ground and whom they get out.
    pub exfil: Option<crate::exfil::Exfil>,
    /// Where command says enemies are, and whether it knows exactly.
    pub areas: Vec<crate::spotting::Area>,
    #[serde(skip)] pub tips: Vec<crate::spotting::Area>,
    /// The village on the valley road, whatever the sortie.
    pub houses: crate::village::Houses,
    pub bridges: Vec<crate::village::Bridge>,
    /// The road's own bridges over a river: the middle of each deck's top.
    pub decks: Vec<Vec<Vec3>>,
    /// Where it lies on the road, 0 to 1.
    pub village: Option<f32>,
    /// The first target of each sortie after the camp's: those of one at a time are there.
    #[serde(skip)] pub sorties: Vec<usize>,
}

/// Metres between two rings, from the pad to the first, and from the last to
/// the objective: about where the guns come into reach.
const RING_SPACING: f32 = 450.0;
const FIRST_RING: f32 = 400.0;
const LAST_RING: f32 = 900.0;
/// How high the rings hang above the highest ground around them.
const RING_AGL: f32 = 60.0;
/// The steepest way between two rings, metres up a metre along.
const RING_SLOPE: f32 = 0.16;

/// The way a pilot would fly from `base` to the `objective`: along low
/// ground, round the mountains rather than over them. Rings in the air to
/// fly through, a comfortable climb apart.
pub fn route(base: Vec3, objective: Vec3, ground: impl Fn(f32, f32) -> f32) -> Vec<Vec3> {
    const STEP: f32 = 100.0;
    let (a, b) = (Vec2::new(base.x, base.z), Vec2::new(objective.x, objective.z));
    let corner = a.min(b) - Vec2::splat(1500.0);
    let size = ((a.max(b) + Vec2::splat(1500.0) - corner) / STEP).ceil();
    let (w, h) = (size.x as usize + 1, size.y as usize + 1);
    let place = |i: usize| corner + Vec2::new((i % w) as f32, (i / w) as f32) * STEP;
    let cell = |p: Vec2| { let q = ((p - corner) / STEP).round(); q.y as usize * w + q.x as usize };
    let heights: Vec<f32> = (0..w * h).map(|i| { let p = place(i); ground(p.x, p.y) }).collect();
    let low = base.y.min(objective.y);
    // Squared: a rise is nothing, a ridge is worth a long way round.
    let toll = |i: usize| 1.0 + ((heights[i] - low).max(0.0) / 100.0).powi(2);
    // Dijkstra, in centimetres so that the order is exact.
    let (from, to) = (cell(a), cell(b));
    let mut best = vec![u64::MAX; w * h];
    let mut back = vec![from; w * h];
    let mut open = std::collections::BinaryHeap::from([(std::cmp::Reverse(0u64), from)]);
    best[from] = 0;
    while let Some((std::cmp::Reverse(cost), i)) = open.pop() {
        if i == to { break; }
        if cost > best[i] { continue; }
        for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (x, y) = ((i % w) as i32 + dx, (i / w) as i32 + dy);
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { continue; }
            let j = y as usize * w + x as usize;
            let next = cost + (Vec2::new(dx as f32, dy as f32).length() * STEP * 100.0 * (toll(i) + toll(j)) * 0.5) as u64;
            if next < best[j] { best[j] = next; back[j] = i; open.push((std::cmp::Reverse(next), j)); }
        }
    }
    let mut path = vec![b];
    let mut i = to;
    while i != from { i = back[i]; path.push(place(i)); }
    path.push(a);
    path.reverse();
    // The grid's corners rounded off.
    for _ in 0..12 {
        for k in 1..path.len() - 1 { path[k] = (path[k - 1] + path[k] * 2.0 + path[k + 1]) * 0.25; }
    }
    let mut along = vec![0.0f32];
    for k in 1..path.len() { along.push(along[k - 1] + path[k].distance(path[k - 1])); }
    let at = |s: f32| {
        let k = along.partition_point(|&d| d < s).clamp(1, path.len() - 1);
        path[k - 1].lerp(path[k], ((s - along[k - 1]) / (along[k] - along[k - 1]).max(0.01)).clamp(0.0, 1.0))
    };
    let far = along[along.len() - 1];
    let run = (far - FIRST_RING - LAST_RING).max(0.0);
    let gaps = (run / RING_SPACING).round().max(1.0);
    let mut rings: Vec<Vec3> = (0..=gaps as usize).map(|k| {
        let s = FIRST_RING + run * k as f32 / gaps;
        let p = at(s);
        let top = (-3..=3).map(|d| at(s + d as f32 * 80.0)).flat_map(|q| [Vec2::ZERO, Vec2::X * 50.0, Vec2::X * -50.0, Vec2::Y * 50.0, Vec2::Y * -50.0].map(|o| q + o))
            .map(|q| ground(q.x, q.y)).fold(f32::MIN, f32::max);
        Vec3::new(p.x, top + RING_AGL, p.y)
    }).collect();
    // Climb early for what is ahead, and come down as gently behind it.
    let gap = |p: Vec3, q: Vec3| Vec2::new(p.x - q.x, p.z - q.z).length() * RING_SLOPE;
    for k in (0..rings.len() - 1).rev() { rings[k].y = rings[k].y.max(rings[k + 1].y - gap(rings[k], rings[k + 1])); }
    for k in 1..rings.len() { rings[k].y = rings[k].y.max(rings[k - 1].y - gap(rings[k], rings[k - 1])); }
    rings
}

/// A road from `from` along the valleys to somewhere about `far` metres of
/// driving away: gentle, out of the water (`land` gives a height and whether
/// it is wet), and the best such place there is. `village` is the part of the
/// way that should pass a meadow wide enough for houses. A point every 40 m.
pub fn valley_road(from: Vec2, far: f32, village: [f32; 2], rivers: &Banks, land: impl Fn(Vec2) -> (f32, bool)) -> Vec<Vec2> {
    const STEP: f32 = 40.0;
    let half = (far * 0.8 / STEP).ceil() as usize;
    let w = half * 2 + 1;
    let place = |i: usize| from + (Vec2::new((i % w) as f32, (i / w) as f32) - Vec2::splat(half as f32)) * STEP;
    let t0 = std::time::Instant::now();
    let spots: Vec<(f32, bool)> = (0..w * w).map(|i| land(place(i))).collect();
    // Beside a river, not in it.
    let near: Vec<f32> = (0..w * w).map(|i| rivers.near(place(i)).map_or(f32::MAX, |n| n.0)).collect();
    let start = half * w + half;
    // By where it is and which way it came: a bend costs, so that it climbs a
    // steep slope in long legs with a few hairpins.
    const WAYS: [(i32, i32); 16] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1), (2, 1), (1, 2), (-2, 1), (-1, 2), (2, -1), (1, -2), (-2, -1), (-1, -2)];
    let dirs = WAYS.map(|(x, y)| Vec2::new(x as f32, y as f32).normalize());
    let bends = dirs.map(|a| dirs.map(|b| { let turn = a.angle_to(b).abs() / std::f32::consts::PI; 260.0 * turn * turn }));
    let mut cheap = vec![(u64::MAX, 0.0f32); w * w * 16];
    let mut back = vec![usize::MAX; w * w * 16];
    let mut open = std::collections::BinaryHeap::new();
    for d in 0..16 { cheap[start * 16 + d] = (0, 0.0); open.push((std::cmp::Reverse(0u64), start * 16 + d)); }
    while let Some((std::cmp::Reverse(cost), at)) = open.pop() {
        if cost > cheap[at].0 { continue; }
        let (i, came) = (at / 16, at % 16);
        // Far enough: nobody looks further.
        if cheap[at].1 > far * 1.3 { continue; }
        for (d, (dx, dy)) in WAYS.into_iter().enumerate() {
            let (x, y) = ((i % w) as i32 + dx, (i / w) as i32 + dy);
            if x < 0 || y < 0 || x >= w as i32 || y >= w as i32 { continue; }
            let j = y as usize * w + x as usize;
            let run = Vec2::new(dx as f32, dy as f32).length() * STEP;
            let grade = (spots[j].0 - spots[i].0).abs() / run;
            // Up to 5 % is nothing, 10 % is worth twice the way round.
            let toll = 1.0 + (grade / 0.09).powi(4) + if spots[j].1 { 25.0 } else { 0.0 } + if near[j] < BANK { 4.0 } else { 0.0 };
            // A bridge only where there is no other way.
            let bridge = if near[i].min(near[j]) < STEP * 2.5 && rivers.between(place(i), place(j)) { CROSSING } else { 0.0 };
            let next = cost + ((run * toll + bridge + if i == start { 0.0 } else { bends[came][d] }) * 100.0) as u64;
            let to = j * 16 + d;
            if next < cheap[to].0 { cheap[to] = (next, cheap[at].1 + run); back[to] = at; open.push((std::cmp::Reverse(next), to)); }
        }
    }
    // The best of the ways into each spot.
    let into: Vec<usize> = (0..w * w).map(|i| (0..16).map(|d| i * 16 + d).min_by_key(|s| cheap[*s].0).unwrap()).collect();
    let best: Vec<(u64, f32)> = into.iter().map(|s| cheap[*s]).collect();
    let trail = |end: usize| { let mut out = vec![end]; let mut s = into[end]; while back[s] != usize::MAX { s = back[s]; out.push(s / 16); } out };
    // How much of the land within 160 m is dry and about as high: 0 to 1.
    let meadow: Vec<f32> = (0..w * w).map(|i| {
        let (x, y) = (i % w, i / w);
        if x < 4 || y < 4 || x + 4 >= w || y + 4 >= w { return 0.0; }
        let level = |dx: usize, dy: usize| { let s = spots[(y + dy - 4) * w + x + dx - 4]; !s.1 && (s.0 - spots[i].0).abs() < 9.0 };
        (0..81).filter(|k| level(k % 9, k / 9)).count() as f32 / 81.0
    }).collect();
    let passes = |end: usize| {
        trail(end).into_iter().filter(|i| (village[0]..village[1]).contains(&(best[*i].1 / best[end].1))).map(|i| meadow[i]).fold(0.0, f32::max)
    };
    // The cheapest per metre of those far enough and a way off as the crow flies, one to each side ...
    let price = |i: usize| best[i].0 as f32 / best[i].1 / (0.4 + place(i).distance(from) / far) / (0.2 + passes(i)).powi(2);
    let mut sides = std::collections::BTreeMap::<i32, (f32, usize)>::new();
    for i in (0..w * w).filter(|&i| (far..far * 1.25).contains(&best[i].1) && best[i].0 != u64::MAX && !spots[i].1) {
        let d = place(i) - from;
        let p = price(i);
        let side = sides.entry((d.y.atan2(d.x) * 24.0 / std::f32::consts::TAU).floor() as i32).or_insert((p, i));
        if p < side.0 { *side = (p, i); }
    }
    // Drawn smooth, each point staying on its own bank and clear of the water.
    let drawn = |end: usize| {
        let mut way: Vec<Vec2> = trail(end).into_iter().rev().map(place).collect();
        let grade = |a: Vec2, b: Vec2| (land(a).0 - land(b).0).abs() / a.distance(b).max(1.0);
        for _ in 0..24 { for k in 1..way.len() - 1 {
            let mut p = (way[k - 1] + way[k] * 2.0 + way[k + 1]) * 0.25;
            if let Some((d, at)) = rivers.near(p).filter(|n| n.0 < BANK) {
                let over = rivers.between(way[k - 1], way[k]) || rivers.between(way[k], way[k + 1]);
                if !over && d > 0.1 { p = at + (p - at) / d * BANK; }
            }
            // It keeps the bends that take it up a slope.
            let steep = |p: Vec2| grade(way[k - 1], p).max(grade(p, way[k + 1]));
            if !rivers.between(way[k], p) && steep(p) <= steep(way[k]).max(CLIMBS) { way[k] = p; }
        } }
        way
    };
    // ... and of those the one that needs no deep cuttings or high dams: how far
    // the land lies from the best line a road can climb.
    let cut = |way: &[Vec2]| {
        let mut run = 0.0;
        let line: Vec<(f32, f32)> = way.iter().enumerate().map(|(k, p)| { if k > 0 { run += p.distance(way[k - 1]); } (run, land(*p).0) }).collect();
        line.iter().map(|(s, _)| {
            let (under, over) = line.iter().fold((f32::MAX, f32::MIN), |(u, o), (t, h)| { let run = (s - t).abs() * CLIMBS; (u.min(h + run), o.max(h - run)) });
            (over - under) * 0.5
        }).fold(0.0, f32::max)
    };
    if std::env::var_os("RW_MAP").is_some() { eprintln!("way: searched in {:?}", t0.elapsed()); }
    sides.into_values().map(|(p, i)| {
        let way = drawn(i);
        let c = cut(&way);
        if std::env::var_os("RW_MAP").is_some() { eprintln!("way: price {p:.1}, cut {c:.0} m, village {:.2}, to {}", passes(i), place(i) - from); }
        (p * (1.0 + (c / 6.0).powi(2)), way)
    }).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(vec![from, from + Vec2::X * STEP], |b| b.1)
}

/// Metres a road keeps from the middle of a river, and how long a way round it
/// takes rather than cross one.
const BANK: f32 = 30.0;
/// The steepest a road climbs.
const CLIMBS: f32 = 0.12;
const CROSSING: f32 = 4000.0;

/// Where the rivers run, to ask how near one is.
#[derive(Clone, Debug, Default)]
pub struct Banks { all: std::collections::HashMap<(i32, i32), Vec<[Vec2; 2]>> }

impl Banks {
    const TILE: f32 = 100.0;
    pub fn new<'a>(courses: impl IntoIterator<Item = &'a [Vec2]>) -> Self {
        let mut b = Self::default();
        for c in courses { for w in c.windows(2) { b.all.entry(Self::tile(w[0])).or_default().push([w[0], w[1]]); } }
        b
    }
    fn tile(p: Vec2) -> (i32, i32) { ((p.x / Self::TILE).floor() as i32, (p.y / Self::TILE).floor() as i32) }
    fn round(&self, p: Vec2) -> impl Iterator<Item = &[Vec2; 2]> {
        let (x, y) = Self::tile(p);
        (-1..=1).flat_map(move |i| (-1..=1).map(move |j| (x + i, y + j))).filter_map(|t| self.all.get(&t)).flatten()
    }
    /// How far the nearest river within 90 m is, and where.
    pub fn near(&self, p: Vec2) -> Option<(f32, Vec2)> {
        self.round(p).map(|[a, b]| {
            let d = *b - *a;
            let q = *a + d * ((p - *a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
            (p.distance(q), q)
        }).filter(|n| n.0 < 90.0).min_by(|a, b| a.0.total_cmp(&b.0))
    }
    /// Whether a river runs between two places up to 90 m apart.
    pub fn between(&self, p: Vec2, q: Vec2) -> bool {
        let side = |a: Vec2, b: Vec2, c: Vec2| (b - a).perp_dot(c - a) > 0.0;
        self.round(p).any(|[a, b]| side(p, q, *a) != side(p, q, *b) && side(*a, *b, p) != side(*a, *b, q))
    }
}

impl Plan {
    /// Place the definition around `base`, with `ground(x, z)` for heights.
    pub fn place(def: &Definition, base: Vec3, base_heading: f32, ground: impl Fn(f32, f32) -> f32) -> Self {
        let at = |bearing: f32, distance: f32| {
            let (x, z) = Definition::offset(bearing, distance);
            let (x, z) = (base.x + x, base.z + z);
            Vec3::new(x, ground(x, z), z)
        };
        let objective = at(def.objective.bearing, def.objective.distance);
        let mut waypoints: Vec<Waypoint> = route(base, objective, &ground).into_iter().enumerate().map(|(i, pos)| Waypoint { name: format!("RING {}", i + 1), pos }).collect();
        waypoints.push(Waypoint { name: def.objective.name.clone(), pos: objective });
        let targets = def.targets.iter().map(|t| {
            let (x, z) = (objective.x + t.east, objective.z - t.north);
            Target::new(t.kind, Vec3::new(x, ground(x, z), z), t.heading.to_radians())
        }).collect();
        let scenery = def.scenery.iter().map(|s| {
            let (x, z) = (objective.x + s.east, objective.z - s.north);
            (s.kind, Vec3::new(x, ground(x, z), z), s.heading.to_radians())
        }).collect();
        Plan { sorties: Vec::new(), name: def.name.clone(), briefing: def.briefing.clone(), checklist: def.checklist.clone(), base, base_heading,
            decks: Vec::new(), waypoints, objective, objective_radius: def.objective.radius, targets, scenery, escort: None, column: None, lesson: None, city: None, bystanders: None, traffic: None, exfil: None, areas: Vec::new(), tips: Vec::new(), houses: Default::default(), bridges: Vec::new(), village: None }
    }

    /// Add the escort's people on `road` to the targets, so that the picture
    /// of either sortie has them. It is the sortie when `on`; else nobody of
    /// it is there.
    pub fn with_escort(mut self, def: &escort::Definition, road: escort::Road, on: bool, ground: impl Fn(f32, f32) -> f32) -> Self {
        self.sorties.push(self.targets.len());
        let escort = Escort::place(def, road, &mut self.targets, ground);
        if !on { return self; }
        escort.begin(&mut self.targets);
        for (area, exact) in escort.areas(def, &self.targets) { if exact { self.tips.push(area); } else { self.areas.push(area); } }
        self.name = escort.name.clone();
        self.briefing = escort.briefing.clone();
        self.objective = self.targets[escort.car].pos;
        self.objective_radius = 60.0;
        self.waypoints = vec![Waypoint { name: "VIP".into(), pos: self.objective }];
        self.escort = Some(escort);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Phase { #[default] StartUp, Transit, Engage, Complete, Failed }

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub phase: Phase,
    /// Checklist steps done (latched, in order).
    pub done: Vec<bool>,
    /// The waypoint the displays steer to.
    pub waypoint: usize,
    /// Waypoints flown past.
    pub reached: Vec<bool>,
    pub seconds: f32,
}

impl Progress {
    pub fn new(plan: &Plan) -> Self {
        Self { phase: Phase::StartUp, done: vec![false; plan.checklist.len()], waypoint: 0, reached: vec![false; plan.waypoints.len()], seconds: 0.0 }
    }
    /// The first step not yet done.
    pub fn current_step(&self) -> Option<usize> { self.done.iter().position(|d| !d) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over a wall with a pass in it, the route takes the pass, keeps clear
    /// of the ground between the rings, and never climbs steeply.
    #[test]
    fn the_gun_stops_a_truck_and_as_good_as_never_armour() {
        let mut w = crate::World::on_flat(0.0);
        let shells = |w: &mut crate::World, kind: TargetKind| {
            w.plan.targets[0].kind = kind;
            w.plan.targets[0].health = 1.0;
            let at = w.plan.targets[0].pos + glam::Vec3::Y * 0.5;
            (1..2000).find(|_| { w.shell_at(at); !w.plan.targets[0].alive() }).unwrap()
        };
        assert!(shells(&mut w, TargetKind::Truck) < 8);
        // Most of what the aircraft has with it.
        assert!((150..400).contains(&shells(&mut w, TargetKind::Armour)));
    }

    #[test]
    fn the_route_takes_the_pass() {
        let ground = |x: f32, z: f32| 400.0 * (-((x - 2000.0) / 350.0).powi(2)).exp() * (1.0 - (-((z - 700.0) / 300.0).powi(2)).exp());
        let rings = route(Vec3::ZERO, Vec3::new(4000.0, 0.0, 0.0), ground);
        assert!(rings.len() > 5);
        let middle = rings.iter().min_by(|a, b| (a.x - 2000.0).abs().total_cmp(&(b.x - 2000.0).abs())).unwrap();
        assert!((middle.z - 700.0).abs() < 260.0, "{middle}");
        for w in rings.windows(2) {
            let run = Vec2::new(w[1].x - w[0].x, w[1].z - w[0].z).length();
            assert!((300.0..650.0).contains(&run), "{run}");
            assert!((w[1].y - w[0].y).abs() < run * 0.3, "{} to {}", w[0], w[1]);
            for t in 0..=10 { let p = w[0].lerp(w[1], t as f32 / 10.0); assert!(p.y > ground(p.x, p.z) + 25.0, "{p}"); }
        }
    }

    #[test]
    fn a_place_moves_to_where_it_is_put() {
        let mut p = Place { name: "X".into(), bearing: 0.0, distance: 1.0, radius: 0.0 };
        for (x, z) in [(300.0, -400.0), (-120.0, 50.0), (0.0, 900.0)] {
            p.at(x, z);
            let (a, b) = Definition::offset(p.bearing, p.distance);
            assert!((a - x).abs() < 0.1 && (b - z).abs() < 0.1, "{a} {b}");
        }
    }
}
