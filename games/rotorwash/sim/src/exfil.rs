//! Our own people on the ground: a team that guards the leader of the
//! opposition while they speak to the march, and gets them out on foot to the
//! car once it goes wrong.
use crate::city::{dice, Mood, Site, PICK_UP, SQUARES, STREET, KERB};
use crate::mission::{Phase, TargetKind};
use crate::{Event, Round, World};
use glam::{Vec2, Vec3};
use kern::walk::{Part, Walk};
use serde::Serialize;

/// The stage on the marchers' square, from its middle, half its size, and how high it is.
pub const STAGE: Vec2 = Vec2::new(0.0, -23.5);
pub const STAGE_HALF: Vec2 = Vec2::new(4.2, 2.2);
pub const STAGE_HIGH: f32 = 1.1;
/// The leader, and the team: so many by the stage, and as many by the car.
pub const PEOPLE: usize = 9;
const BY_THE_STAGE: usize = 5;
/// Metres a second, on the run.
const PACE: f32 = 3.0;
/// They wait behind the stage until no more than so many of the enemy have
/// them in sight, but no longer than this, seconds.
const DARE: usize = 3;
const PATIENCE: f32 = 40.0;
/// What one of the enemy who has them in sight costs the leader in a second:
/// behind the stage, and in the open. No more than some of them shoot well.
const HARM: [f32; 2] = [0.0012, 0.0045];
const SHOOTERS: usize = 6;
const REACH: f32 = 130.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Step { Speech, Cover, Moving, Aboard }

/// What the team says over the radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Say {
    Ready,
    /// Riflemen before them: whoever they see is marked for the aircraft.
    Rifles,
    Cover, Moving, Halfway, Hurt, Dying, Aboard, Ours, Close,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Friend {
    pub pos: Vec3,
    /// What the picture shows: where they walk or stand.
    #[serde(skip)] pub walk: Walk,
    goal: Vec3,
    pub down: bool,
    /// Seconds to the next shot.
    next: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Exfil {
    /// The leader first.
    pub people: Vec<Friend>,
    pub step: Step,
    /// How the leader does, 1 to 0.
    pub health: f32,
    /// Our own that we hit.
    pub ours: u32,
    way: Vec<Vec3>,
    /// The middle of the stage's back edge, and the direction along it.
    edge: Vec3,
    across: Vec3,
    /// Which leg of the way, and seconds in this step.
    leg: usize,
    since: f32,
    /// The enemies that have them in sight.
    pub seen: usize,
    told: u32,
    /// Whose walk changed.
    pub changed: Vec<usize>,
}

/// Somebody who stands at `at` and looks along `look` (x, z).
fn standing(at: Vec3, look: Vec2, part: Part) -> Walk { Walk { part, run: 0.0, runs: 0.0, ..Walk::straight(at, look.normalize_or(Vec2::X), 1.0, 1.0, 0.0) } }

impl Exfil {
    pub fn new(site: &Site) -> Self {
        let square = Site::block(SQUARES[2]);
        let stage = square + STAGE;
        let ground = |p: Vec2, y: f32| site.place(p) + Vec3::Y * y;
        // Off the stage at the back, and by the middle of the streets to the car.
        let (x, y) = (square.x + 42.0, PICK_UP.y);
        let way = [stage + Vec2::new(0.0, -STAGE_HALF.y - 1.6), Vec2::new(square.x + 3.0, square.y - 35.0), Vec2::new(x - 2.0, square.y - 36.0), Vec2::new(x, square.y - 39.0), Vec2::new(x, y + 3.0), Vec2::new(x + 3.0, y + 0.5), PICK_UP + Vec2::new(-7.0, 2.2), PICK_UP + Vec2::new(-0.5, 1.6)]
            .map(|p| ground(p, STREET)).to_vec();
        let to = |a: Vec3, b: Vec3| Vec2::new(b.x - a.x, b.z - a.z);
        let crowd = ground(square + Vec2::new(0.0, 10.0), 0.0);
        let people = (0..PEOPLE).map(|n| {
            let (at, look) = match n {
                0 => (ground(stage + Vec2::new(0.0, 0.9), KERB + STAGE_HIGH), crowd),
                // Two before the stage, two on it behind the leader.
                1..BY_THE_STAGE => { let s = if n % 2 == 0 { 1.0 } else { -1.0 }; let p = stage + if n < 3 { Vec2::new(s * 5.4, 1.2) } else { Vec2::new(s * 2.8, -1.3) }; (ground(p, KERB + if n < 3 { 0.0 } else { STAGE_HIGH }), crowd) }
                _ => { let k = (n - BY_THE_STAGE) as f32; let p = PICK_UP + [Vec2::new(-4.6, 2.8), Vec2::new(4.2, 2.6), Vec2::new(-3.6, -2.4), Vec2::new(3.4, -2.6)][k as usize % 4]; (ground(p, STREET), ground(p + (p - PICK_UP) * 8.0, STREET)) }
            };
            Friend { pos: at, walk: standing(at, to(at, look), if n == 0 { Part::Speaker } else { Part::Guard }), goal: at, down: false, next: 0.4 * n as f32 }
        }).collect();
        Self { people, step: Step::Speech, health: 1.0, ours: 0, edge: ground(stage - Vec2::Y * (STAGE_HALF.y - 0.2), KERB + STAGE_HIGH), across: (ground(stage + Vec2::X, 0.0) - ground(stage, 0.0)).normalize(), way, leg: 0, since: 0.0, seen: 0, told: 0, changed: Vec::new() }
    }

    pub fn leader(&self) -> &Friend { &self.people[0] }
    /// The leader is lost, or we hit too many of our own.
    pub fn lost(&self) -> bool { self.health <= 0.0 || self.people[0].down || self.ours > 1 }

    fn go(&mut self, n: usize, to: Vec3, time: f32) {
        let f = &mut self.people[n];
        if f.down || f.goal.distance(to) < 0.05 { return; }
        let from = f.walk.at(time);
        // Whoever is on the stage goes to its back edge first, and jumps off.
        let edge = self.edge + self.across * (from - self.edge).dot(self.across);
        let to = if from.y > to.y + 0.6 && Vec2::new(edge.x - from.x, edge.z - from.z).length() > 0.35 { edge } else { to };
        if f.goal.distance(to) < 0.05 { return; }
        f.goal = to;
        let from = Vec3::new(from.x, to.y, from.z);
        let d = Vec2::new(to.x - from.x, to.z - from.z);
        if d.length() < 0.3 { return; }
        // Whoever has fallen behind runs faster.
        let far = d.length();
        f.walk = Walk::straight(from, d / far, far, PACE + 1.2 * dice(n, 71), time);
        if n > 0 { f.walk.part = Part::Guard; }
        self.changed.push(n);
    }

    /// Something of ours goes off at `at`: how many of them it hits.
    pub fn hit(&mut self, at: Vec3, reach: f32, time: f32) -> u32 {
        let mut n = 0;
        for k in 0..self.people.len() {
            let f = &mut self.people[k];
            if f.down || f.walk.at(time).distance(at) > reach { continue; }
            f.walk.fall(time);
            f.down = true;
            n += 1;
            self.changed.push(k);
        }
        self.ours += n;
        n
    }
}

impl World {
    /// The team on the ground, for a tick.
    pub(crate) fn exfil(&mut self, dt: f32) {
        let time = self.clock();
        let mood = self.plan.city.as_ref().and_then(|c| c.standoff.as_ref()).map_or(Mood::Calm, |s| s.mood);
        let Some(mut e) = self.plan.exfil.take() else { return };
        for f in &mut e.people { f.pos = f.walk.at(time); }
        if self.progress.phase == Phase::Engage { self.lead(&mut e, mood, time, dt); }
        self.plan.exfil = Some(e);
    }

    fn lead(&mut self, e: &mut Exfil, mood: Mood, time: f32, dt: f32) {
        let mut said = Vec::new();
        self.step_team(e, mood, time, dt, &mut said);
        self.events.extend(said);
    }

    fn step_team(&mut self, e: &mut Exfil, mood: Mood, time: f32, dt: f32, said: &mut Vec<Event>) {
        let mut tell = |e: &mut Exfil, s: Say| if e.told & 1 << s as u32 == 0 { e.told |= 1 << s as u32; said.push(Event::Team(s)); };
        e.since += dt;
        if e.step == Step::Speech {
            let came = self.plan.city.as_ref().and_then(|c| c.standoff.as_ref()).and_then(|s| s.came);
            if came.is_some_and(|t| time - t > 14.0) { tell(e, Say::Ready); }
            // Then what they have before them, once they have it in sight.
            if mood == Mood::Calm && e.told & 1 << Say::Rifles as u32 == 0 && self.tick % 30 == 0 && came.is_some_and(|t| time - t > 24.0) {
                let rank = self.team_sees(e, |c, t, _| c.before_people(t));
                if !rank.is_empty() { for k in rank { self.tell(k); } tell(e, Say::Rifles); }
            }
            if mood < Mood::Shooting { return; }
            (e.step, e.since) = (Step::Cover, 0.0);
            tell(e, Say::Cover);
        }
        if e.lost() || e.step == Step::Aboard { return; }
        // Who has the leader in sight.
        let head = e.people[0].pos + Vec3::Y * 1.2;
        if self.tick % 30 == 0 {
            let on_them: Vec<usize> = self.plan.targets.iter().enumerate().filter(|(_, t)| t.alive() && t.kind != TargetKind::Aa).filter(|(_, t)| {
                let from = t.pos + Vec3::Y * if t.kind == TargetKind::Man { 1.5 } else { 2.2 };
                from.distance(head) < REACH && self.open(from, head)
            }).map(|(k, _)| k).collect();
            e.seen = on_them.len();
            // Whoever shoots at them they report.
            for k in on_them { self.tell(k); }
        }
        let moving = e.step == Step::Moving;
        e.health = (e.health - HARM[usize::from(moving)] * e.seen.min(SHOOTERS) as f32 * dt).max(0.0);
        if e.health < 0.6 { tell(e, Say::Hurt); }
        if e.health < 0.3 { tell(e, Say::Dying); }
        if e.health <= 0.0 { e.people[0].walk.fall(time); e.people[0].down = true; e.changed.push(0); return; }
        if e.step == Step::Cover && e.since > 5.0 && (e.seen <= DARE || e.since > PATIENCE) { (e.step, e.since, e.leg) = (Step::Moving, 0.0, 1); tell(e, Say::Moving); }

        // The leader goes from corner to corner, the others round them.
        let to = e.way[e.leg];
        let near = Vec2::new(to.x - e.people[0].pos.x, to.z - e.people[0].pos.z).length() < 0.6;
        if moving && near {
            if e.leg + 1 == e.way.len() {
                (e.step, e.since) = (Step::Aboard, 0.0);
                tell(e, Say::Aboard);
                return;
            }
            e.leg += 1;
            if e.leg == 5 { tell(e, Say::Halfway); }
        }
        let to = e.way[e.leg];
        e.go(0, to, time);
        let ahead = if e.leg > 0 { (to - e.way[e.leg - 1]).normalize_or(Vec3::X) } else { Vec3::X };
        let side = Vec3::new(-ahead.z, 0.0, ahead.x);
        for n in 1..BY_THE_STAGE {
            let s = if n % 2 == 0 { 1.0 } else { -1.0 };
            e.go(n, to + side * s * 1.5 + ahead * if n < 3 { 1.7 } else { -1.6 }, time);
        }
        // They shoot back at whoever they can see.
        for n in 1..PEOPLE {
            let f = &mut e.people[n];
            f.next -= dt;
            if f.down || f.next > 0.0 { continue; }
            let from = f.pos + Vec3::Y * 1.45;
            let luck = [self.random(), self.random(), self.random()];
            let foe = self.plan.targets.iter().enumerate().filter(|(_, t)| t.alive() && t.kind != TargetKind::Aa && t.pos.distance(from) < 110.0)
                .min_by(|a, b| a.1.pos.distance(from).total_cmp(&b.1.pos.distance(from))).map(|(k, t)| (k, t.centre()));
            let Some((k, at)) = foe.filter(|(_, at)| self.open(from, *at)) else { e.people[n].next = 0.6 + luck[0]; continue };
            // Bursts of a few.
            e.people[n].next = if luck[0] < 0.7 { 0.12 } else { 1.0 + 2.0 * luck[1] };
            let way = (at + Vec3::new(luck[1] - 0.5, luck[2] - 0.4, luck[0] - 0.5) * at.distance(from) * 0.05 - from).normalize_or(Vec3::Y);
            self.rounds.push(Round { pos: from + way, vel: way * 700.0, age: 0.0, enemy: true, heavy: false });
            self.events.push(Event::TeamShot { pos: from });
            // They keep heads down more than they hit.
            let t = &mut self.plan.targets[k];
            if luck[2] < 0.05 && t.kind == TargetKind::Man {
                t.health -= 0.5;
                if !t.alive() { self.events.push(Event::Felled { target: k, from, force: 0.06 }); self.events.push(Event::Destroyed { target: k }); }
            }
        }
    }

    /// Nothing built stands between.
    fn team_sees(&self, e: &Exfil, which: impl Fn(&crate::city::City, &crate::mission::Target, usize) -> bool) -> Vec<usize> {
        let Some(c) = &self.plan.city else { return Vec::new() };
        self.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && which(c, t, *k)).filter(|(_, t)| {
            let to = t.centre();
            e.people.iter().skip(1).filter(|f| !f.down).any(|f| { let eye = f.pos + Vec3::Y * 1.6; eye.distance(to) < REACH && self.open(eye, to) })
        }).map(|(k, _)| k).collect()
    }

    fn open(&self, a: Vec3, b: Vec3) -> bool {
        self.plan.houses.walls(&self.plan.bridges, a, b, 0.0).all(|h| h.enter(a, b).is_none())
    }
}
