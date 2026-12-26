//! The army's column on the valley road: vehicles in line on their way to the
//! house where the VIP hides. A wreck holds up everybody behind it until they
//! have found a way round; with a wreck before them and one behind them they
//! have found a way round; with a wreck before them and one behind them they
//! are shut in, and stay there. A lorry that stands still lets its men out.
use crate::escort::Road;
use crate::flight::Ground;
use crate::mission::{Plan, Target, TargetKind, Waypoint};
use crate::{Event, Round, World};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Definition {
    pub name: String,
    pub briefing: String,
    /// Metres a second.
    pub speed: f32,
    /// Where on the road the first one is at the start, 0 to 1.
    pub at: f32,
    /// Metres from one to the next.
    pub gap: f32,
    /// The groups, each from the first to the last.
    pub line: Vec<Vec<TargetKind>>,
    /// Metres from one group to the next.
    pub apart: f32,
    /// Men in each lorry.
    #[serde(default)] pub men: usize,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Unit {
    target: usize,
    /// Along the road, beside its middle (right positive), and its speed.
    s: f32,
    lane: f32,
    speed: f32,
    /// Seconds others have stood behind its wreck.
    held: f32,
    /// The group it is in, and metres it keeps to the one before it.
    group: usize,
    keep: f32,
    /// Seconds it has stood still, the men it carries among the targets (the
    /// first, how many), and seconds since they got off.
    stood: f32,
    men: (usize, usize),
    off: Option<f32>,
    /// How far its turret is turned from straight ahead, now and a tick ago.
    aim: [f32; 2],
}

/// What command says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Call { Hello, Halted, Shut, Round, Halfway, Close, Second }

#[derive(Clone, Debug, Serialize)]
pub struct Column {
    pub name: String,
    pub briefing: String,
    #[serde(skip)] pub road: Road,
    cruise: f32,
    units: Vec<Unit>,
    /// Wrecks that were on the road already: along it and beside its middle.
    #[serde(skip)] litter: Option<Vec<(f32, f32)>>,
    /// Which groups are shut in between two wrecks, a bit each.
    pub shut: u32,
    told: u32,
    calls: Vec<Call>,
}

/// How long a wreck holds them up, seconds.
const HOLDS: f32 = 25.0;
/// How far before it they stop, and how fast they creep past it.
const STOPS: f32 = 13.0;
const CREEP: f32 = 3.0;
/// To the side of a wreck, metres: just off the road.
const ASIDE: f32 = 4.6;
/// They are there this far before the end of the road.
const DOOR: f32 = 45.0;
/// Shut in: the two wrecks are no further than this from those between them.
const BESIDE: f32 = 70.0;
/// A lorry's men get off after it has stood this long, and run this far to
/// the side of the road, seconds and metres a second.
const GET_OFF: f32 = 3.0;
const RUN: f32 = 3.6;
/// How far an armoured car's gun and a truck's machine gun and a rifle reach, metres, and how
/// fast its turret turns, radians a second.
const CANNON: f32 = 1000.0;
const GUNS: f32 = 450.0;
const RIFLES: f32 = 320.0;
const TURNS: f32 = 0.9;

impl Column {
    pub fn place(def: &Definition, road: Road, targets: &mut Vec<Target>, ground: impl Fn(f32, f32) -> f32) -> Self {
        let mut s = def.at * road.length();
        let mut units: Vec<Unit> = Vec::new();
        for (group, line) in def.line.iter().enumerate() {
            for (n, &kind) in line.iter().enumerate() {
                let keep = if n == 0 { def.apart } else { def.gap };
                if !units.is_empty() { s -= keep; }
                let (pos, heading, slope) = road.pose(s, 0.0, (1.0, 0.0), &ground);
                let mut add = |kind| {
                    let mut t = Target { present: false, ..Target::new(kind, pos, heading) };
                    t.put(pos, heading, slope);
                    t.still();
                    targets.push(t);
                    targets.len() - 1
                };
                let target = add(kind);
                let men = if kind == TargetKind::Truck { def.men } else { 0 };
                for _ in 0..men { add(TargetKind::Man); }
                units.push(Unit { target, s, lane: 0.0, speed: 0.0, held: 0.0, group, keep, stood: 0.0, men: (target + 1, men), off: None, aim: [0.0; 2] });
            }
        }
        Self { name: def.name.clone(), briefing: def.briefing.clone(), road, cruise: def.speed, units, litter: None, shut: 0, told: 0, calls: Vec::new() }
    }

    /// Where one of them is: along the road, beside it, and its speed.
    pub fn whereabouts(&self, target: usize) -> Option<(f32, f32, f32)> { self.units.iter().find(|u| u.target == target).map(|u| (u.s, u.lane, u.speed)) }
    /// How far the turret of one is turned.
    pub fn turret(&self, target: usize, alpha: f32) -> f32 { self.units.iter().find(|u| u.target == target).map_or(0.0, |u| u.aim[0] + (u.aim[1] - u.aim[0]) * alpha) }
    /// The first that still drives, along the road, and its speed.
    pub fn head(&self, targets: &[Target]) -> Option<(usize, f32, f32)> {
        self.units.iter().filter(|u| targets[u.target].alive()).max_by(|a, b| a.s.total_cmp(&b.s)).map(|u| (u.target, u.s, u.speed))
    }
    /// None of the vehicles is left.
    pub fn gone(&self, targets: &[Target]) -> bool { self.head(targets).is_none() }
    /// The first of them is at the house.
    pub fn arrived(&self, targets: &[Target]) -> bool { self.head(targets).is_some_and(|h| h.1 >= self.road.length() - DOOR - 1.0) }
    /// Metres the first still has to go.
    pub fn left(&self, targets: &[Target]) -> f32 { self.head(targets).map_or(f32::MAX, |h| (self.road.length() - DOOR - h.1).max(0.0)) }

    fn call(&mut self, call: Call) {
        let bit = 1 << call as u32;
        if self.told & bit == 0 { self.told |= bit; self.calls.push(call); }
    }

    /// One tick; they drive once `go`.
    pub fn step(&mut self, targets: &mut [Target], go: bool, dt: f32, ground: impl Fn(f32, f32) -> f32) {
        let litter = self.litter.get_or_insert_with(|| {
            let own: Vec<usize> = self.units.iter().map(|u| u.target).collect();
            targets.iter().enumerate().filter(|(k, t)| !own.contains(k) && t.present && !t.standing() && t.kind != TargetKind::Man)
                .map(|(_, t)| self.road.beside(Vec2::new(t.pos.x, t.pos.z))).filter(|(_, lane)| lane.abs() < 6.0).collect()
        }).clone();
        let down: Vec<(f32, f32, usize, bool)> = self.units.iter().enumerate().filter(|(_, u)| !targets[u.target].alive() && u.speed == 0.0 && u.lane.abs() < 6.5).map(|(n, u)| (u.s, u.lane, n, u.held >= HOLDS)).collect();
        let living: Vec<(f32, f32, usize)> = self.units.iter().filter(|u| targets[u.target].alive()).map(|u| (u.s, u.speed, u.group)).collect();
        // One wreck before all of a group and one behind: nobody of it gets out.
        let mut halted = false;
        for g in 0..=self.units.last().map_or(0, |u| u.group) {
            let (most, least) = living.iter().filter(|u| u.2 == g).fold((f32::MIN, f32::MAX), |(a, b), u| (a.max(u.0), b.min(u.0)));
            if most < least || self.shut >> g & 1 == 1 { continue; }
            let before = down.iter().any(|w| w.0 > most && w.0 - most < BESIDE);
            if before && down.iter().any(|w| w.0 < least && least - w.0 < BESIDE) {
                self.shut |= 1 << g;
                self.call(Call::Shut);
            } else { halted |= before; }
        }
        let every = self.shut;
        let mut waits = Vec::new();
        for u in &mut self.units {
            let shut = every >> u.group & 1 == 1;
            u.aim[0] = u.aim[1];
            get_off(u, targets, &self.road, dt, &ground);
            let t = &mut targets[u.target];
            if !t.alive() {
                // Shot on the move it rolls out.
                if u.speed > 0.0 {
                    u.speed = (u.speed - 6.0 * dt).max(0.0);
                    u.s += u.speed * dt;
                    let (pos, heading, slope) = self.road.pose(u.s, u.lane, (1.0, 0.0), &ground);
                    t.put(pos, heading, slope);
                }
                continue;
            }
            let mut want = if go && !shut { self.cruise } else { 0.0 };
            want = want.min(((self.road.length() - DOOR - u.s).max(0.0) * 0.3 + 0.8).min(self.cruise));
            // Those before it: keep the distance, and catch up when it grew.
            if let Some(next) = living.iter().filter(|o| o.0 > u.s + 0.1).min_by(|a, b| a.0.total_cmp(&b.0)) {
                want = (next.1 + (next.0 - u.s - u.keep) * 0.35).clamp(0.0, if want > 0.0 { self.cruise * 1.4 } else { 0.0 });
            }
            // Wrecks on its way: old ones it drives round, one of its own stops it first.
            let ahead = |s: f32| s > u.s - 7.0 && s < u.s + 42.0;
            let way = |lane: f32| if lane > 0.4 { lane - ASIDE } else { lane + ASIDE };
            let mut lane = litter.iter().filter(|w| ahead(w.0)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |w| way(w.1));
            if let Some(w) = down.iter().filter(|w| ahead(w.0)).min_by(|a, b| a.0.total_cmp(&b.0)) {
                let off = w.0 - u.s;
                if off < STOPS + 5.0 && u.speed < 1.0 { waits.push(w.2); }
                if !w.3 || shut { want = want.min((off - STOPS).max(0.0) * 0.4); if off > 0.0 && off < STOPS + 0.5 { want = 0.0; } }
                else { lane = way(w.1); want = want.min(if (u.lane - lane).abs() > 1.0 && off > 0.0 { CREEP * 0.6 } else { CREEP * 1.6 }); }
            }
            u.speed += (want - u.speed).clamp(-5.0 * dt, 1.6 * dt);
            if want == 0.0 && u.speed < 0.02 { u.speed = 0.0; }
            u.stood = if go && u.speed < 0.3 { u.stood + dt } else { 0.0 };
            u.s += u.speed * dt;
            let across = 1.4 * (u.speed / 3.0).min(1.0) * dt;
            u.lane += (lane - u.lane).clamp(-across, across);
            let (pos, heading, slope) = self.road.pose(u.s, u.lane, (1.0, 0.0), &ground);
            t.put(pos, heading, slope);
        }
        // Who has found the way round one wreck knows the way round those beside it.
        for n in waits {
            let at = self.units[n].s;
            for u in self.units.iter_mut().filter(|u| (u.s - at).abs() < 150.0) { if down.iter().any(|w| w.0 == u.s) { u.held += dt; } }
            if self.units[n].held >= HOLDS && every >> self.units[n].group & 1 == 0 { self.call(Call::Round); }
        }
        // The next group is told about once this one is gone, and all of it anew.
        if living.first().is_some_and(|u| u.2 > 0) && self.told >> Call::Second as u32 & 1 == 0 {
            for c in [Call::Halted, Call::Shut, Call::Round] { self.told &= !(1 << c as u32); }
            self.call(Call::Second);
        }
        if halted { self.call(Call::Halted); }
        if go { self.call(Call::Hello); }
        let left = self.left(targets);
        if left < self.road.length() * 0.45 { self.call(Call::Halfway); }
        if left < 900.0 { self.call(Call::Close); }
    }

    /// Turn the turrets to what they aim at, straight ahead without anything.
    fn slew(&mut self, targets: &[Target], at: Option<Vec3>, dt: f32) {
        for u in &mut self.units {
            let t = &targets[u.target];
            if !t.alive() { continue; }
            let to = at.filter(|p| p.distance(t.pos) < CANNON * 1.3).map_or(0.0, |p| turned((p.x - t.pos.x).atan2(-(p.z - t.pos.z)) - t.heading));
            u.aim[1] = u.aim[0] + turned(to - u.aim[0]).clamp(-TURNS * dt, TURNS * dt);
        }
    }
}

/// The men in a lorry that stands jump off the back and run to the side of the road.
fn get_off(u: &mut Unit, targets: &mut [Target], road: &Road, dt: f32, ground: &impl Fn(f32, f32) -> f32) {
    if u.off.is_none() && u.stood > GET_OFF && u.men.1 > 0 && targets[u.target].alive() {
        u.off = Some(0.0);
        for t in &mut targets[u.men.0..u.men.0 + u.men.1] { t.present = true; }
    }
    let Some(time) = &mut u.off else { return };
    let ran = *time * RUN;
    if ran > 14.0 { return; }
    *time += dt;
    for n in 0..u.men.1 {
        let t = &mut targets[u.men.0 + n];
        if !t.alive() { continue; }
        let side = if n % 2 == 0 { 1.0 } else { -1.0 };
        // Out from behind the tail, then along the verge.
        let (out, along) = (ran.min(5.0 + (n * 5 % 4) as f32 * 0.8), (ran - 5.0).clamp(0.0, 1.5 + n as f32 * 2.3));
        let (pos, heading, _) = road.pose(u.s - 4.6 - along, u.lane + side * (0.6 + out), (1.0, 0.0), ground);
        let fresh = ran == 0.0;
        t.put(Vec3::new(pos.x, ground(pos.x, pos.z), pos.z), heading + side * 0.5, 0.0);
        if fresh { t.still(); }
    }
}

/// An angle as the short way round.
fn turned(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }

impl Plan {
    /// Add the column on `road` to the targets; it is the sortie when `on`.
    pub fn with_column(mut self, def: &Definition, road: Road, on: bool, ground: impl Fn(f32, f32) -> f32) -> Self {
        self.sorties.push(self.targets.len());
        let column = Column::place(def, road, &mut self.targets, ground);
        if !on { return self; }
        for t in &mut self.targets { t.present = false; }
        for u in &column.units { self.targets[u.target].present = true; }
        self.name = column.name.clone();
        self.briefing = column.briefing.clone();
        self.objective = self.targets[column.units[0].target].pos;
        self.objective_radius = 60.0;
        self.waypoints = vec![Waypoint { name: "COLUMN".into(), pos: self.objective }];
        (self.areas, self.tips) = (Vec::new(), Vec::new());
        self.column = Some(column);
        self
    }
}

impl World {
    /// The column drives, and shoots at the aircraft.
    pub(crate) fn column(&mut self, ground: &dyn Ground, dt: f32) {
        let Some(mut c) = self.plan.column.take() else { return };
        for t in &mut self.plan.targets { t.still(); }
        let go = matches!(self.progress.phase, crate::mission::Phase::Transit | crate::mission::Phase::Engage);
        c.step(&mut self.plan.targets, go, dt, |x, z| ground.height(x, z));
        for call in c.calls.drain(..) { self.events.push(Event::Column { call }); }
        if let Some((k, ..)) = c.head(&self.plan.targets) {
            self.plan.objective = self.plan.targets[k].pos;
            if let Some(w) = self.plan.waypoints.last_mut() { w.pos = self.plan.objective; }
        }
        let aloft = !self.on_ground && !self.crashed;
        c.slew(&self.plan.targets, aloft.then_some(self.body.pos), dt);
        let time = self.clock();
        for u in c.units.iter().filter(|_| aloft) {
            let t = &self.plan.targets[u.target];
            let cannon = t.kind == TargetKind::Armour;
            if !t.alive() || !cannon && t.kind != TargetKind::Pickup { continue; }
            let from = t.pos + Vec3::Y * 2.2;
            let range = from.distance(self.body.pos);
            if range > if cannon { CANNON } else { GUNS } { continue; }
            self.enemy_cooldown[u.target] -= dt;
            if self.enemy_cooldown[u.target] > 0.0 { continue; }
            // Short bursts, each in its own time, with a long breath between two.
            let (cycle, burst) = if cannon { (5.6, 1.1) } else { (4.1, 1.0) };
            let beat = (time + u.target as f32 * 1.83) % cycle;
            if beat > burst { self.enemy_cooldown[u.target] = cycle - beat; continue; }
            let off = turned((self.body.pos.x - from.x).atan2(-(self.body.pos.z - from.z)) - t.heading - u.aim[1]);
            if cannon && off.abs() > 0.12 || !self.sees(from, self.body.pos, ground) { self.enemy_cooldown[u.target] = 0.4; continue; }
            self.enemy_cooldown[u.target] = if cannon { 0.22 } else { 0.12 };
            let speed = if cannon { 900.0 } else { 700.0 };
            let to = self.body.pos + self.body.vel * (range / speed) - from;
            let spread = Vec3::new(self.random() - 0.5, self.random() - 0.5, self.random() - 0.5) * if cannon { 0.045 } else { 0.07 };
            let dir = (to.normalize_or(Vec3::Y) + spread).normalize();
            self.rounds.push(Round { pos: from + dir * 2.5, vel: dir * speed, age: 0.0, enemy: true, heavy: cannon });
            self.events.push(Event::EnemyShot { target: u.target });
        }
        // The men on foot have rifles.
        for k in c.units.iter().filter(|u| u.off.is_some_and(|o| o > 2.0)).flat_map(|u| u.men.0..u.men.0 + u.men.1).filter(|_| aloft) {
            let from = self.plan.targets[k].pos + Vec3::Y * 1.45;
            if !self.plan.targets[k].alive() || from.distance(self.body.pos) > RIFLES { continue; }
            self.enemy_cooldown[k] -= dt;
            if self.enemy_cooldown[k] > 0.0 { continue; }
            let beat = (time + k as f32 * 1.37) % 4.3;
            if beat > 0.9 { self.enemy_cooldown[k] = 4.3 - beat; continue; }
            if !self.sees(from, self.body.pos, ground) { self.enemy_cooldown[k] = 0.5; continue; }
            self.enemy_cooldown[k] = 0.12;
            let to = self.body.pos + self.body.vel * (from.distance(self.body.pos) / 700.0) - from;
            let dir = (to.normalize_or(Vec3::Y) + Vec3::new(self.random() - 0.5, self.random() - 0.5, self.random() - 0.5) * 0.07).normalize();
            self.rounds.push(Round { pos: from + dir, vel: dir * 700.0, age: 0.0, enemy: true, heavy: false });
            self.events.push(Event::EnemyShot { target: k });
        }
        self.plan.column = Some(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TargetKind::*;

    const DT: f32 = 1.0 / crate::TICK_HZ;

    fn column() -> (Column, Vec<Target>) {
        let road = Road::new(vec![Vec3::ZERO, Vec3::new(0.0, 0.0, -1500.0), Vec3::new(800.0, 0.0, -2800.0)]);
        let def = Definition { name: String::new(), briefing: String::new(), speed: 8.0, at: 0.2, gap: 24.0, line: vec![vec![Armour, Truck, Rocket, Truck, Armour]], apart: 300.0, men: 2 };
        let mut targets = Vec::new();
        let c = Column::place(&def, road, &mut targets, |_, _| 0.0);
        for t in targets.iter_mut().filter(|t| t.kind != Man) { t.present = true; }
        (c, targets)
    }
    fn run(c: &mut Column, t: &mut [Target], seconds: f32) -> Vec<Call> {
        for _ in 0..(seconds / DT) as usize { c.step(t, true, DT, |_, _| 0.0); }
        // Never into each other.
        for (n, a) in c.units.iter().enumerate() { for b in &c.units[..n] { assert!((a.s - b.s).abs() > 9.0 || (a.lane - b.lane).abs() > 3.5, "{a:?} {b:?}"); } }
        std::mem::take(&mut c.calls)
    }

    #[test]
    fn left_alone_it_keeps_its_distance_and_reaches_the_house() {
        let (mut c, mut t) = column();
        run(&mut c, &mut t, 60.0);
        assert!((c.units[0].speed - 8.0).abs() < 0.1);
        for w in c.units.windows(2) { assert!((w[0].s - w[1].s - 24.0).abs() < 3.0, "{} {}", w[0].s, w[1].s); }
        let calls = run(&mut c, &mut t, 360.0);
        assert!(c.arrived(&t) && calls.contains(&Call::Halfway) && calls.contains(&Call::Close));
    }

    #[test]
    fn the_first_one_down_holds_the_rest_up_until_they_find_a_way_round() {
        let (mut c, mut t) = column();
        run(&mut c, &mut t, 20.0);
        t[c.units[0].target].health = 0.0;
        assert_eq!(run(&mut c, &mut t, 20.0), [Call::Halted]);
        let stood = c.units[1].s;
        assert_eq!(c.units[1].speed, 0.0);
        // Its men got off, and stand on either side of the road.
        let men: Vec<&Target> = t.iter().filter(|t| t.kind == Man && t.alive()).collect();
        assert_eq!(men.len(), 4);
        assert!(men.iter().all(|m| (3.0..12.0).contains(&c.road.beside(Vec2::new(m.pos.x, m.pos.z)).1.abs())));
        assert!(run(&mut c, &mut t, 60.0).contains(&Call::Round));
        assert!(c.units[1].s > stood + 60.0 && c.units[4].s > c.units[0].s - 60.0, "{:?}", c.units);
        run(&mut c, &mut t, 60.0);
        assert!(c.units[1..].iter().all(|u| u.s > c.units[0].s + 10.0 && u.lane.abs() < 0.1), "{:?}", c.units);
    }

    #[test]
    fn a_wreck_at_either_end_shuts_the_rest_in() {
        let (mut c, mut t) = column();
        run(&mut c, &mut t, 20.0);
        t[c.units[4].target].health = 0.0;
        assert!(run(&mut c, &mut t, 2.0).is_empty(), "the last one alone stops nobody");
        t[c.units[0].target].health = 0.0;
        assert!(run(&mut c, &mut t, 20.0).contains(&Call::Shut));
        let at = c.units[1].s;
        run(&mut c, &mut t, 120.0);
        assert!(c.shut == 1 && c.units[1].s == at);
    }
}
