//! The escort: a car drives along the valley road, and people want it dead.
//! Pick-ups with a gun on the bed come after it, men wait for it along the
//! road. Everything on wheels is moved in road coordinates: metres along the
//! road and a lane beside its middle, so nothing has to steer.
use crate::mission::{Target, TargetKind};
use crate::spotting::Area;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// The middle of a road, in order, and the distance along it at each point.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Road {
    points: Vec<Vec3>,
    along: Vec<f32>,
    /// The front doors the riders come out of at the start, and go in at at the end.
    pub doors: Option<[Vec3; 2]>,
}

impl Road {
    pub fn new(points: Vec<Vec3>) -> Self {
        let mut along = vec![0.0f32; points.len()];
        for i in 1..points.len() { along[i] = along[i - 1] + flat(points[i] - points[i - 1]).length(); }
        Self { points, along, doors: None }
    }
    pub fn points(&self) -> &[Vec3] { &self.points }
    /// Lay it on the finished `ground`, where another path or plot bent that a little.
    pub fn settle(&mut self, ground: impl Fn(Vec3) -> f32) { for p in &mut self.points { p.y = ground(*p); } }
    pub fn length(&self) -> f32 { self.along.last().copied().unwrap_or(0.0) }
    /// The point `s` metres along and the way the road goes there (x, z).
    pub fn at(&self, s: f32) -> (Vec3, Vec2) {
        let k = self.along.partition_point(|&d| d <= s).clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[k - 1], self.points[k]);
        let t = ((s - self.along[k - 1]) / (self.along[k] - self.along[k - 1]).max(0.01)).clamp(0.0, 1.0);
        (a.lerp(b, t), flat(b - a).normalize_or(Vec2::NEG_Y))
    }
    /// How far along the road `p` lies, and how far beside its middle (right positive).
    pub fn beside(&self, p: Vec2) -> (f32, f32) {
        self.points.windows(2).zip(&self.along).map(|(w, s)| {
            let (a, d) = (flat(w[0]), flat(w[1] - w[0]));
            let t = ((p - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
            let off = p - (a + d * t);
            (off.length(), s + d.length() * t, off.dot(d.normalize_or(Vec2::NEG_Y).perp()))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map_or((0.0, 0.0), |(_, s, lane)| (s, lane))
    }
    /// Place, heading and slope there, for what goes `along` the road and `across` it.
    pub(crate) fn pose(&self, s: f32, lane: f32, (along, across): (f32, f32), ground: &impl Fn(f32, f32) -> f32) -> (Vec3, f32, f32) {
        let (p, way) = self.eased(s);
        let side = Vec2::new(-way.y, way.x);
        let q = Vec2::new(p.x, p.z) + side * lane;
        if across != 0.0 {
            let way = way * along + side * across;
            let slope = (ground(q.x + way.x * 1.6, q.y + way.y * 1.6) - ground(q.x - way.x * 1.6, q.y - way.y * 1.6)) / 3.2;
            return (Vec3::new(q.x, ground(q.x, q.y), q.y), way.x.atan2(-way.y), slope.atan());
        }
        // The road is flat across; off it the land counts.
        let height = |s: f32, q: Vec2| if lane.abs() < 2.6 { self.at(s).0.y } else { ground(q.x, q.y) };
        let slope = (height(s + 1.6, q + way * 1.6) - height(s - 1.6, q - way * 1.6)) / 3.2;
        (Vec3::new(q.x, height(s, q), q.y), way.x.atan2(-way.y), slope.atan())
    }
    /// `at`, with the bends eased: the way over a car's length and more.
    fn eased(&self, s: f32) -> (Vec3, Vec2) {
        let (a, b) = (self.at(s - 6.0).0, self.at(s + 6.0).0);
        (self.at(s).0, flat(b - a).normalize_or(Vec2::NEG_Y))
    }
}

fn flat(v: Vec3) -> Vec2 { Vec2::new(v.x, v.z) }

/// Where a foe of the escort waits, as the car comes along. Those `behind` let
/// it pass first.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum From { Behind, Left, Right }

/// Somebody who wants the car, as `data/mission.luau` gives them.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Foe {
    pub kind: TargetKind,
    /// The share of the road, 0 to 1. Men stand there; a pick-up comes when
    /// the car gets there.
    pub at: f32,
    pub from: From,
    /// In the village, wherever that came to lie: `at` counts from there.
    #[serde(default)] pub village: bool,
    /// What command knows of them when the car comes near.
    #[serde(default)] pub intel: Tip,
    /// Where the pick-ups are parked, metres along the road and beside it
    /// ([`Definition::park`]).
    #[serde(skip)] pub parks: Vec<(f32, f32)>,
    /// They stand across the road there and let nobody by: the car waits until
    /// they are gone.
    #[serde(default)] pub block: bool,
    /// How many, a few metres or a few seconds apart.
    #[serde(default = "one")] pub count: usize,
}
fn one() -> usize { 1 }

/// Command knows nothing, about where, or just where.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tip { #[default] None, Area, Exact }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Definition {
    pub name: String,
    pub briefing: String,
    /// The car's speed, metres a second.
    pub speed: f32,
    /// The part of the road where the village may lie, 0 to 1.
    pub village: [f32; 2],
    pub foes: Vec<Foe>,
}

impl Definition {
    /// The village lies there: its foes go with it.
    pub fn settle(&mut self, village: f32) {
        for f in self.foes.iter_mut().filter(|f| f.village) { f.at = (f.at + village).clamp(0.0, 1.0); f.village = false; }
    }

    /// Find each pick-up a place to wait: at the end of a side path of 50 to 100
    /// metres that it can drive down. `land` gives the height, or none where
    /// nothing can stand.
    pub fn park(&mut self, road: &Road, land: impl Fn(Vec2) -> Option<f32>) {
        let mut taken: Vec<Vec2> = Vec::new();
        for f in self.foes.iter_mut().filter(|f| f.kind != TargetKind::Man && !f.block) {
            f.parks.clear();
            for n in 0..f.count {
                let at = f.at * road.length() + n as f32 * 24.0;
                let sides: &[f32] = match f.from { From::Left => &[-1.0], From::Right => &[1.0], From::Behind => &[1.0, -1.0] };
                let mut best = (f32::MAX, (at, sides[0] * 16.0));
                for (&side, step, deep) in sides.iter().flat_map(|side| (-24i32..=24).flat_map(move |step| [52.0f32, 64.0, 78.0, 94.0].map(|deep| (side, step, deep)))) {
                    let s = at + step as f32 * 14.0;
                    let (p, way) = road.at(s);
                    let place = |lane: f32| Vec2::new(p.x, p.z) + Vec2::new(-way.y, way.x) * side * lane;
                    let end = place(deep);
                    if taken.iter().any(|t| t.distance(end) < 16.0) { continue; }
                    // Along the path and a car's width beside it.
                    let mut steep = 0.0f32;
                    let mut last = p.y;
                    let open = (1..=(deep / 6.0) as i32 + 1).all(|k| {
                        let q = place(k as f32 * 6.0);
                        let Some(h) = land(q) else { return false };
                        steep = steep.max((h - last).abs() / 6.0);
                        last = h;
                        [-3.0, 3.0].iter().all(|o| land(q + way * *o).is_some_and(|side| { steep = steep.max((side - h).abs() / 4.0); true }))
                    });
                    let cost = steep * 8.0 + (step as f32).abs() * 0.08 + (deep - 70.0).abs() * 0.012;
                    // Nor may it lead over another bend of the road.
                    let clear = || (3..=(deep / 6.0) as i32 + 1).all(|k| road.beside(place(k as f32 * 6.0)).1.abs() > k as f32 * 4.0);
                    if open && steep < 0.42 && cost < best.0 && clear() { best = (cost, (s, side * deep)); }
                }
                // Too steep or built up for a path: on the nearest open verge.
                if best.0 == f32::MAX {
                    for (&side, step, lane) in sides.iter().flat_map(|side| (-24i32..=24).flat_map(move |step| [12.0f32, 16.0, 22.0].map(|lane| (side, step, lane)))) {
                        let s = at + step as f32 * 14.0;
                        let (p, way) = road.at(s);
                        let end = Vec2::new(p.x, p.z) + Vec2::new(-way.y, way.x) * side * lane;
                        if taken.iter().any(|t| t.distance(end) < 16.0) { continue; }
                        let Some(h) = land(end) else { continue };
                        let cost = (h - p.y).abs() / lane * 8.0 + (step as f32).abs() * 0.08;
                        if cost < best.0 { best = (cost, (s, side * lane)); }
                    }
                }
                let (p, way) = road.at(best.1.0);
                taken.push(Vec2::new(p.x, p.z) + Vec2::new(-way.y, way.x) * best.1.1);
                f.parks.push(best.1);
            }
        }
    }
}

/// What moves a target of the escort.
#[derive(Clone, Copy, Debug, Serialize)]
struct Mover {
    target: usize,
    /// Along the road, beside its middle (right positive), and its speed.
    s: f32,
    lane: f32,
    speed: f32,
    /// A pick-up starts when the car has come this far.
    starts: f32,
    /// Where it is parked, along and beside the road, and how far it has come
    /// down its path; none once on the road.
    park: (f32, f32),
    path: Option<f32>,
    /// The lane it wants.
    slot: f32,
    /// It stands across the road and stays there.
    block: bool,
    /// Seconds to its next shot, and how many have hit the car.
    next: f32,
    hits: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Escort {
    pub name: String,
    pub briefing: String,
    #[serde(skip)] pub road: Road,
    /// The car among the plan's targets, how far along it is and its speed.
    pub car: usize,
    /// The soldiers' cars before and behind it, and what they drive at.
    pub guards: [usize; 2],
    lead: [Follower; 2],
    pub s: f32,
    pub lane: f32,
    pub speed: f32,
    cruise: f32,
    /// Seconds the helicopter has been with the parked car.
    pub ready: f32,
    movers: Vec<Mover>,
    /// Seconds since the car was last hit.
    pub since_hit: f32,
    /// What the driver has called out already, a bit each, and what is new.
    told: u32,
    pub calls: Vec<Call>,
    /// Those across the road the driver has seen.
    blocks: Vec<usize>,
    /// Whom somebody gives away: where to look.
    pub sighted: Vec<usize>,
    /// Whom the driver calls out: they are marked.
    pub called: Vec<usize>,
}

/// One of the soldiers' cars on the road.
#[derive(Clone, Copy, Debug, Serialize)]
struct Follower { s: f32, lane: f32, speed: f32 }
/// How far before and behind the car they drive, metres.
const GAP: f32 = 15.0;
/// Beside the car at the kerb while it waits, and where one that is hit comes to rest.
const ASIDE: f32 = -3.4;
const VERGE: f32 = 3.6;

/// How far off the car waits for those who stand across the road, and how far
/// they stand from its middle.
const HOLDS_OFF: f32 = 120.0;
const BLOCKS: f32 = 4.4;

/// What the driver says over the radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Call { Hello, Boarding, Ready, Rolling, Area, Exact, Behind, Left, Right, Rockets, Block, MenLeft, MenRight, Village, Resort, Hurt, Dying }

/// A shot at the car or at the aircraft: who, from where, to where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot { pub target: usize, pub from: Vec3, pub at: Vec3, /// A rocket instead of a round.
    pub rocket: bool }

/// Metres a second of a rocket.
pub const ROCKET_SPEED: f32 = 85.0;

/// How near the car its enemies shoot, and what a hit costs it.
const REACH: f32 = 150.0;
const MEN_REACH: f32 = 190.0;
const HIT: f32 = 0.0008;
const MAN_HIT: f32 = 0.0005;
/// Rounds after which the driver has seen where they come from.
const GIVES_AWAY: u32 = 14;
/// What a rocket that lands on the car costs it, the seconds from one to the
/// next, and to the first once in reach.
pub const ROCKET_HIT: f32 = 0.12;
const RELOAD: f32 = 6.5;
const TAKES_AIM: f32 = 3.0;
/// They shoot at an aircraft nearer than this when the car is out of reach.
const ALOFT: f32 = 330.0;
/// A pick-up's top speed on the road, on its side path, and the turn from one
/// to the other.
const TOP: f32 = 27.0;
const PATH_SPEED: f32 = 10.0;
const TURN: f32 = 10.0;
/// The car leaves once the helicopter has been this near for so long: time to
/// look at each other, and at the road.
const WAITS: f32 = 450.0;
pub const READY: f32 = 30.0;
/// The riders come out of the house then, and all sit in the car after that.
const COME_OUT: f32 = 9.0;
pub const ABOARD: f32 = 20.0;

/// Where the car's riders are: the leader of the opposition and two who guard them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Riders { #[default] Inside, Boarding, Aboard, Leaving }
pub const RIDERS: usize = 3;
/// The car's way before a side path when the pick-up there sets off, and past it
/// for one that wants to be behind.
const EARLY: f32 = 60.0;
const PASSED: f32 = 12.0;

impl Mover {
    /// `u` metres down its side path: where that is, and which way it goes there,
    /// along the road and across it. Straight at the road, then a bend into its lane.
    fn down(&self, u: f32) -> (f32, f32, (f32, f32)) {
        let side = self.park.1.signum();
        let straight = self.straight();
        if u < straight { return (self.park.0, self.park.1 - side * u, (0.0, -side)); }
        let a = ((u - straight) / TURN).min(std::f32::consts::FRAC_PI_2);
        (self.park.0 + TURN * (1.0 - a.cos()), self.slot + side * TURN * (1.0 - a.sin()), (a.sin(), if a < 1.55 { -side * a.cos() } else { 0.0 }))
    }
    fn straight(&self) -> f32 { ((self.park.1 - self.slot).abs() - TURN).max(0.0) }
}

impl Escort {
    /// Put the escort on `road`: its targets are added to `targets`, not
    /// there yet ([`Target::present`]).
    pub fn place(def: &Definition, road: Road, targets: &mut Vec<Target>, ground: impl Fn(f32, f32) -> f32) -> Self {
        let far = road.length();
        let mut add = |kind| { targets.push(Target { present: false, ..Target::new(kind, road.at(0.0).0, 0.0) }); targets.len() - 1 };
        let car = add(TargetKind::Car);
        let guards = [add(TargetKind::Guard), add(TargetKind::Guard)];
        let mut movers = Vec::new();
        let mut rank = 0;
        let mut def = def.clone();
        if def.foes.iter().any(|f| f.kind != TargetKind::Man && !f.block && f.parks.len() != f.count) { def.park(&road, |p| Some(ground(p.x, p.y))); }
        for foe in &def.foes {
            let side = match foe.from { From::Left => -1.0, From::Right => 1.0, From::Behind => 0.0 };
            for n in 0..foe.count {
                let at = foe.at * far + n as f32 * 5.0;
                let park = foe.parks.get(n).copied().unwrap_or_default();
                let target = add(foe.kind);
                let slot = if rank % 2 == 0 { 1.7 } else { -1.7 };
                let (s, lane) = match (foe.kind, foe.from) {
                    // Men lie in wait a little off the road, not in a row.
                    (TargetKind::Man, _) => (at, if side == 0.0 { 9.0 } else { side * (9.0 + (n * 7 % 5) as f32 * 1.6) }),
                    // From both sides, with a car's width between them.
                    _ if foe.block => (at, if n % 2 == 0 { BLOCKS } else { -BLOCKS }),
                    _ => park,
                };
                let starts = park.0 + if foe.from == From::Behind { PASSED } else { -EARLY } + n as f32 * 26.0;
                if foe.kind != TargetKind::Man { rank += 1; }
                movers.push(Mover { target, s, lane, speed: 0.0, starts, park, path: (foe.kind != TargetKind::Man && !foe.block).then_some(0.0), slot, block: foe.block, next: if foe.kind == TargetKind::Rocket { TAKES_AIM } else { 0.5 + n as f32 * 0.37 }, hits: 0 });
            }
        }
        let mut escort = Self { name: def.name.clone(), briefing: def.briefing.clone(), road, car, guards, lead: [(GAP, 0.0), (0.0, ASIDE)].map(|(s, lane)| Follower { s, lane, speed: 0.0 }), s: 0.0, lane: 0.0, speed: 0.0, cruise: def.speed, ready: 0.0, movers, since_hit: 9.0, told: 0, calls: Vec::new(), blocks: Vec::new(), sighted: Vec::new(), called: Vec::new() };
        for m in 0..escort.movers.len() { escort.stand(m, targets, &ground); }
        escort.park(targets, &ground);
        escort.convoy(None, targets, &ground);
        for k in [car, guards[0], guards[1]].into_iter().chain(escort.movers.iter().map(|m| m.target)) { targets[k].still(); }
        escort
    }

    /// The sortie is the escort: everybody is there from the start.
    pub fn begin(&self, targets: &mut [Target]) {
        for t in targets.iter_mut() { t.present = false; }
        targets[self.car].present = true;
        for k in self.guards { targets[k].present = true; }
        for m in &self.movers { targets[m.target].present = true; }
    }

    /// What command can tell: where the groups of `def` are, or about where.
    pub fn areas(&self, def: &Definition, targets: &[Target]) -> Vec<(Area, bool)> {
        let mut first = 0;
        def.foes.iter().filter_map(|f| {
            let who: Vec<usize> = self.movers[first..first + f.count].iter().map(|m| m.target).collect();
            first += f.count;
            if f.intel == Tip::None { return None; }
            let middle = who.iter().map(|&k| targets[k].pos).sum::<Vec3>() / who.len() as f32;
            let radius = if f.kind == TargetKind::Man { 110.0 } else { 150.0 };
            // They are in it, not in the middle of it.
            let exact = f.intel == Tip::Exact;
            let off = if exact { Vec2::ZERO } else { Vec2::from_angle(first as f32 * 2.4) * radius * 0.45 };
            Some((Area { at: middle + Vec3::new(off.x, 0.0, off.y), radius, who, told: false }, exact))
        }).collect()
    }

    /// Where a target of the escort is in road coordinates, if it moves by them.
    pub fn whereabouts(&self, target: usize) -> Option<(f32, f32, f32)> { self.movers.iter().find(|m| m.target == target).map(|m| (m.s, m.lane, if m.path.is_some() { 0.0 } else { m.speed })) }

    /// Seconds until the car leaves, while the helicopter is with it.
    pub fn leaves_in(&self) -> Option<f32> { (self.s == 0.0 && self.ready > 0.0).then(|| (READY - self.ready).max(0.0)) }

    /// Where its riders are.
    pub fn riders(&self) -> Riders {
        if self.arrived() { if self.speed < 1.2 { Riders::Leaving } else { Riders::Aboard } }
        else if self.s > 0.0 || self.ready >= ABOARD { Riders::Aboard }
        else if self.ready > COME_OUT { Riders::Boarding } else { Riders::Inside }
    }

    /// How far it is, 0 to 1.
    pub fn done(&self) -> f32 { (self.s / self.road.length().max(1.0)).min(1.0) }
    pub fn arrived(&self) -> bool { self.s >= self.road.length() - 1.0 }

    fn stand(&mut self, m: usize, targets: &mut [Target], ground: &impl Fn(f32, f32) -> f32) {
        let m = self.movers[m];
        let (pos, heading, slope) = self.road.pose(m.s, m.lane, if m.block { (-0.5, -0.87 * m.lane.signum()) } else { m.path.map_or((1.0, 0.0), |u| m.down(u).2) }, ground);
        let t = &mut targets[m.target];
        // Men face the road, where the car will come from.
        if t.kind == TargetKind::Man { t.put(pos, heading + std::f32::consts::PI + 0.9 * m.lane.signum(), 0.0); } else { t.put(pos, heading, slope); }
    }

    fn park(&mut self, targets: &mut [Target], ground: &impl Fn(f32, f32) -> f32) {
        let (pos, heading, slope) = self.road.pose(self.s, self.lane, (1.0, 0.0), ground);
        targets[self.car].put(pos, heading, slope);
    }

    /// Put the soldiers' cars where they are; `stood`: where they were a tick ago.
    fn convoy(&self, stood: Option<[Follower; 2]>, targets: &mut [Target], ground: &impl Fn(f32, f32) -> f32) {
        for (i, (k, g)) in self.guards.into_iter().zip(self.lead).enumerate() {
            if targets[k].present && !targets[k].standing() && g.speed == 0.0 { continue; }
            if stood.is_some_and(|was| (g.s, g.lane) == (was[i].s, was[i].lane)) { targets[k].still(); continue; }
            // At the start the last of them stands beside the kerb until there is room.
            let (pos, heading, slope) = self.road.pose(g.s, g.lane, (1.0, 0.0), ground);
            targets[k].put(pos, heading, slope);
        }
    }

    /// Somebody stands across the road before the car.
    pub fn held_up(&self, targets: &[Target]) -> bool {
        self.movers.iter().any(|m| m.block && targets[m.target].alive() && (0.0..HOLDS_OFF).contains(&(m.s - self.s)))
    }

    /// Say it, once a sortie for each `bit`.
    fn call(&mut self, bit: u32, call: Call) {
        if self.told >> bit & 1 == 0 { self.told |= 1 << bit; self.calls.push(call); }
    }

    /// The driver sees what comes and says so.
    fn watch(&mut self, targets: &[Target], village: Option<f32>) {
        let car = &targets[self.car];
        if car.health <= 0.0 { return; }
        if self.speed > 1.0 { self.call(0, Call::Rolling); }
        if car.health < 0.55 { self.call(1, Call::Hurt); }
        if car.health < 0.28 { self.call(2, Call::Dying); }
        if village.is_some_and(|v| (0.0..420.0).contains(&(v * self.road.length() - self.s))) { self.call(3, Call::Village); }
        if village.is_some_and(|v| (0.0..160.0).contains(&(v * self.road.length() + crate::village::RESORT[0] - self.s))) { self.call(4, Call::Resort); }
        for i in 0..self.movers.len() {
            let (m, t) = (self.movers[i], &targets[self.movers[i].target]);
            if m.block && t.alive() && (0.0..330.0).contains(&(m.s - self.s)) && !self.blocks.contains(&m.target) {
                if self.blocks.iter().all(|k| self.movers.iter().all(|o| o.target != *k || (o.s - m.s).abs() > 60.0)) { self.calls.push(Call::Block); }
                self.blocks.push(m.target);
                self.called.push(m.target);
            }
            // Of men who wait together only the first is called.
            if t.kind == TargetKind::Man && t.alive() && m.s > self.s && m.s - self.s < 330.0 {
                let first = self.movers[..i].iter().all(|o| targets[o.target].kind != TargetKind::Man || (o.s - m.s).abs() > 60.0 || o.lane * m.lane < 0.0);
                if first && i < 27 && self.told >> (5 + i as u32) & 1 == 0 {
                    self.call(5 + i as u32, if m.lane < 0.0 { Call::MenLeft } else { Call::MenRight });
                    let with = |o: &&Mover| targets[o.target].kind == TargetKind::Man && targets[o.target].alive() && (o.s - m.s).abs() <= 60.0 && o.lane * m.lane >= 0.0;
                    self.called.extend(self.movers.iter().filter(with).map(|o| o.target));
                }
            }
        }
    }

    /// One tick; `go` once the car may leave, `sees` who has the aircraft in sight. Gives the shots fired.
    pub fn step(&mut self, targets: &mut [Target], aircraft: Vec3, sees: &[bool], go: bool, dt: f32, ground: impl Fn(f32, f32) -> f32) -> Vec<Shot> {
        self.since_hit += dt;
        // The driver waits for the helicopter, and gives them a moment.
        if go && self.s == 0.0 && targets[self.car].pos.distance(aircraft) < WAITS {
            self.ready += dt;
            self.call(30, Call::Hello);
            if self.ready > COME_OUT { self.call(29, Call::Boarding); }
            if self.ready > READY - 10.0 { self.call(31, Call::Ready); }
        }
        let go = go && (self.s > 0.0 || self.ready >= READY);
        let mut shots = Vec::new();
        // What stands on the road and has to be passed.
        let wrecks: Vec<(f32, f32)> = self.movers.iter().filter(|m| { let t = &targets[m.target]; t.present && t.health <= 0.0 && t.kind != TargetKind::Man && m.speed < 1.0 && m.lane.abs() < 6.0 }).map(|m| (m.s, m.lane)).collect();
        let round = |s: f32, lane: f32| wrecks.iter().filter(|w| w.0 > s - 5.0 && w.0 < s + 45.0 && (w.1 - lane).abs() < 3.0)
            .min_by(|a, b| a.0.total_cmp(&b.0)).map(|w| if w.1 > 0.0 { w.1 - 3.6 } else { w.1 + 3.6 });
        if targets[self.car].health > 0.0 {
            let want = if go && !self.arrived() && !self.held_up(targets) { self.cruise } else { 0.0 };
            // It eases off before the end.
            let want = want.min(2.0 + (self.road.length() - self.s).max(0.0) * 0.25);
            self.speed += (want - self.speed).clamp(-5.0 * dt, 2.5 * dt);
            self.s += self.speed * dt;
            let lane = round(self.s, 0.0).unwrap_or(0.0);
            let was = self.lane;
            self.lane += (lane - self.lane).clamp(-2.5 * dt, 2.5 * dt);
            if self.speed == 0.0 && self.lane == was { targets[self.car].still(); } else { self.park(targets, &ground); }
        } else { self.speed = 0.0; }
        let car = targets[self.car].clone();
        let stood = self.lead;
        for (i, k) in self.guards.into_iter().enumerate() {
            let mut g = self.lead[i];
            if !targets[k].standing() {
                // Hit, it rolls out onto the verge and leaves the road free.
                g.speed = (g.speed - 6.0 * dt).max(0.0);
                g.s += g.speed * dt;
                g.lane += (VERGE - g.lane).clamp(-2.6 * dt, 2.6 * dt) * f32::from(g.speed > 0.0);
                self.lead[i] = g;
                continue;
            }
            // The first keeps ahead, the last comes after; both stop with the car.
            let gap = (self.s + if i == 0 { GAP } else { -GAP }).clamp(0.0, self.road.length()) - g.s;
            let want = if self.s > 0.0 && car.health > 0.0 { (self.speed + 0.5 * gap).clamp(0.0, TOP) } else { 0.0 };
            g.speed += (want - g.speed).clamp(-6.0 * dt, 4.0 * dt);
            g.s = (g.s + g.speed * dt).min(self.road.length());
            let lane = if i == 1 && self.s - g.s < 9.0 && g.s < 9.0 { ASIDE } else { round(g.s, 0.0).unwrap_or(0.0) };
            g.lane += (lane - g.lane).clamp(-2.5 * dt, 2.5 * dt);
            self.lead[i] = g;
        }
        self.convoy(Some(stood), targets, &ground);
        // The pick-ups queue up behind the last of them, the oldest in front.
        let mut queue = if targets[self.guards[1]].standing() { -22.0 - GAP } else { -22.0 };
        for i in 0..self.movers.len() {
            let mut m = self.movers[i];
            let man = targets[m.target].kind == TargetKind::Man;
            if !targets[m.target].alive() {
                // Shot on the move it rolls out.
                if !man && m.speed > 0.0 && targets[m.target].burning() {
                    let step = m.speed * dt;
                    m.speed = (m.speed - 6.0 * dt).max(0.0);
                    if let Some(u) = m.path { m.path = Some(u + step); (m.s, m.lane, _) = m.down(u + step); } else { m.s += step; m.lane += m.slot.signum() * step * 0.12; }
                    self.movers[i] = m;
                    self.stand(i, targets, &ground);
                }
                self.movers[i] = m;
                continue;
            }
            if let Some(u) = m.path {
                // Parked until the car is there, then down its side path.
                if self.s < m.starts || self.s == 0.0 || car.health <= 0.0 { m.speed = 0.0; } else {
                    if m.speed == 0.0 {
                        self.called.push(m.target);
                        self.calls.push(if targets[m.target].kind == TargetKind::Rocket { Call::Rockets } else if self.s > m.park.0 { Call::Behind } else if m.lane < 0.0 { Call::Left } else { Call::Right });
                    }
                    m.speed = (m.speed + 3.5 * dt).min(PATH_SPEED);
                }
                // At the road it lets by who stands or comes there.
                let out = m.park.0 + TURN;
                if u > m.straight() - 6.0 && u < m.straight() && self.movers.iter().enumerate().any(|(j, o)| j != i && o.path.is_none() && targets[o.target].kind != TargetKind::Man
                    && targets[o.target].standing() && (o.lane - m.slot).abs() < 2.6 && (-14.0..9.0).contains(&(o.s - out))) { m.speed = 0.01; }
                let u = u + m.speed * dt;
                (m.s, m.lane, _) = m.down(u);
                m.path = (u < m.straight() + TURN * std::f32::consts::FRAC_PI_2).then_some(u);
                if m.path.is_none() { m.lane = m.slot; }
                self.movers[i] = m;
                // Parked it stands where it stood: the land far off is dear to ask.
                if m.speed == 0.0 { targets[m.target].still(); } else { self.stand(i, targets, &ground); }
            } else if !man && !m.block {
                let gap = self.s + queue - m.s;
                queue -= 11.0;
                let want = if car.health > 0.0 { (self.speed + 0.35 * gap).clamp(0.0, TOP) } else { 0.0 };
                m.speed += (want - m.speed).clamp(-7.0 * dt, 4.5 * dt);
                m.s += m.speed * dt;
                let lane = round(m.s, m.slot).unwrap_or(m.slot);
                let across = 2.5 * (m.speed / 12.0).min(1.0);
                m.lane += (lane - m.lane).clamp(-across * dt, across * dt);
                self.movers[i] = m;
                self.stand(i, targets, &ground);
            }
            // Who waits in hiding holds their fire, unless they are found out.
            if m.path.is_some() && m.speed == 0.0 && targets[m.target].health > 0.99 { continue; }
            // Bursts of a second, a breath in between.
            let from = targets[m.target].pos + Vec3::Y * if man { 1.4 } else { 2.1 };
            if targets[m.target].kind == TargetKind::Rocket {
                // One rocket at a time: at the car, or at an aircraft that
                // hangs nearer than the car.
                let near = car.pos.distance(from) < REACH && car.health > 0.0;
                let up = aircraft + Vec3::Y * 0.5;
                let aloft = sees[m.target] && up.distance(from) < ALOFT * 0.6;
                if near || aloft { m.next -= dt; }
                if m.next <= 0.0 {
                    m.next = RELOAD;
                    let at = if near && (!aloft || car.pos.distance(from) < up.distance(from) * 1.6) {
                        // Where the car will be.
                        car.centre() + car.velocity() * (car.pos.distance(from) / ROCKET_SPEED)
                    } else { up };
                    shots.push(Shot { target: m.target, from: from + Vec3::Y * 0.3, at, rocket: true });
                }
                self.movers[i] = m;
                continue;
            }
            m.next -= dt;
            if m.next <= 0.0 && car.health > 0.0 {
                let reach = if man { MEN_REACH } else { REACH };
                let near = car.pos.distance(from) < reach;
                let up = aircraft + Vec3::Y * 0.5;
                m.next = if man { 0.14 } else { 0.11 };
                // The rhythm of the bursts follows the car's way.
                let pause = ((self.s * 0.055 + i as f32 * 0.37).fract()) > 0.55;
                if near && !pause {
                    // One burst in three is for whoever drives along.
                    let who = [self.car, self.guards[i / 3 % 2]][usize::from(i % 3 == 2)];
                    let who = if targets[who].standing() { who } else { self.car };
                    let wounded = &mut targets[who];
                    wounded.health -= if man { MAN_HIT } else { HIT };
                    if who == self.car { self.since_hit = 0.0; }
                    m.hits += 1;
                    if m.hits == GIVES_AWAY { self.sighted.push(m.target); }
                    shots.push(Shot { target: m.target, from, at: targets[who].centre(), rocket: false });
                } else if !near && !pause && sees[m.target] && up.distance(from) < if man { ALOFT * 0.6 } else { ALOFT } { shots.push(Shot { target: m.target, from, at: up, rocket: false }); }
            }
            self.movers[i] = m;
        }
        shots
    }

    /// What is new on the radio; `village` is where it lies on the road.
    pub fn radio(&mut self, targets: &[Target], village: Option<f32>) -> Vec<Call> {
        self.watch(targets, village);
        std::mem::take(&mut self.calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::{Flat, Ground};
    use crate::{mission, Plan, Seat, SeatInput, World, TICK_HZ};

    /// A bending road over flat ground, and the shipped escort on it.
    fn sortie() -> World {
        let w = World::on_flat(0.0);
        let def = mission::Definition::read(crate::MISSION_SOURCE).unwrap();
        let road = Road::new((0..130).map(|k| { let x = k as f32 * 40.0; Vec3::new(x + 150.0, 0.0, 250.0 * (x / 700.0).sin()) }).collect());
        let plan = Plan::place(&def, w.plan.base, 0.0, |_, _| 0.0).with_escort(def.escort.as_ref().unwrap(), road, true, |_, _| 0.0);
        World::new(w.cockpit, plan).hot()
    }

    fn fly(crew: bool) -> (World, f32) {
        let mut w = sortie();
        let g = Flat(0.0);
        let mut crews = [crate::crew::Crew::new(), crate::crew::Crew::new()];
        w.systems.park_brake = false;
        w.flying = Some(Seat::Pilot);
        // Or the aircraft stays on its pad and the car goes alone.
        if !crew { w.progress.phase = mission::Phase::Engage; }
        let mut lost = 0.0;
        for _ in 0..(480.0 * TICK_HZ) as usize {
            let mut input = [SeatInput::default(); 2];
            for (i, c) in crews.iter_mut().enumerate() { if crew { input[i] = c.input(&w, Seat::from_index(i), &g as &dyn Ground, 1.0 / TICK_HZ); } }
            w.tick(input, &g);
            let car = w.plan.escort.as_ref().unwrap().car;
            lost = 1.0 - w.plan.targets[car].health;
            if matches!(w.progress.phase, mission::Phase::Complete | mission::Phase::Failed) { break; }
        }
        (w, lost)
    }

    /// Alone on the road: the car is lost. The computer crew at work: it
    /// gets home, not without a scratch.
    #[test]
    fn the_car_needs_its_escort() {
        let (w, _) = fly(false);
        eprintln!("alone: {:?} after {:.0} s at {:.2}, aircraft {:.2}", w.progress.phase, w.progress.seconds, w.plan.escort.as_ref().unwrap().done(), w.damage);
        assert_eq!(w.progress.phase, mission::Phase::Failed);
        let (w, lost) = fly(true);
        let left = w.plan.targets.iter().filter(|t| t.alive()).count();
        eprintln!("escorted: {:?} after {:.0} s at {:.2}, {:.2} lost, {left} left, {} rounds", w.progress.phase, w.progress.seconds, w.plan.escort.as_ref().unwrap().done(), lost, w.rounds_left);
        assert_eq!(w.progress.phase, mission::Phase::Complete);
    }

    /// Vehicles drive without jumps, and none inside another.
    #[test]
    fn it_drives_smoothly() {
        let mut w = sortie();
        w.progress.phase = mission::Phase::Engage;
        for _ in 0..(200.0 * TICK_HZ) as usize {
            w.escort(&Flat(0.0), 1.0 / TICK_HZ);
            let on: Vec<_> = w.plan.targets.iter().filter(|t| t.standing() && t.kind != TargetKind::Man).collect();
            for (i, t) in on.iter().enumerate() {
                assert!(t.velocity().length() < 34.0, "{:?} at {} m/s", t.kind, t.velocity().length());
                for o in &on[..i] { assert!(t.pos.distance(o.pos) > 2.4, "{:?} {:?} {} apart at {:.0}", t.kind, o.kind, t.pos.distance(o.pos), w.plan.escort.as_ref().unwrap().s); }
            }
            let car = w.plan.escort.as_ref().unwrap().car;
            w.plan.targets[car].health = 1.0;
        }
    }
}
