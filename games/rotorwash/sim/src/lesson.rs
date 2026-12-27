//! The first flight in the new machine: the crew learns what it does while its
//! engineer talks along. One [`Task`] at a time, each waits until it has
//! worked. Nothing fires before its turn, the machine catches itself before it
//! falls over or flies into the ground, and what has been learnt stays learnt after a crash.
use crate::cockpit::Seat;
use crate::escort::Road;
use crate::flight::Ground;
use crate::mission::{Phase, Plan, Target, TargetKind, Waypoint};
use crate::{Event, Round, SeatInput, World};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// What the crew has to do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Task {
    /// Up from the pad.
    Lift,
    /// Hands off: it hangs still by itself.
    Hold,
    /// To the test car.
    Fly,
    /// Slow down and hang still there.
    Stop,
    /// Shield's car, with the camera.
    Find,
    /// The old trucks, with the gun.
    Gun,
    /// The tank, for the pilot's missile.
    Tag,
    Hellfire,
    Rockets,
    /// It is no exercise any more.
    Raid,
    /// The last words.
    Done,
}

impl Task {
    /// Whose task it is.
    pub fn seat(self) -> Seat { if matches!(self, Task::Find | Task::Gun | Task::Tag) { Seat::Gunner } else { Seat::Pilot } }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Step {
    pub task: Task,
    /// What is said as it begins, each with who says it.
    #[serde(default)] pub lines: Vec<String>,
    /// Instead of that, if anything, when the computer sits in the seat whose task it is.
    #[serde(default)] pub other: Vec<String>,
}

/// Something to shoot at, metres `ahead` of the test car as seen from the pad and to its `right`.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Old { pub task: Task, pub kind: TargetKind, pub ahead: f32, pub right: f32, #[serde(default)] pub heading: f32 }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Definition {
    pub name: String,
    pub briefing: String,
    pub steps: Vec<Step>,
    pub range: Vec<Old>,
    /// How many pick-ups come for the car, and metres a second.
    pub raiders: usize,
    pub speed: f32,
    /// What the engineer says each time the machine catches itself.
    pub caught: Vec<String>,
}

/// Where it is held: the test car's place, the track there from afar, and
/// where Shield hides.
#[derive(Clone, Debug)]
pub struct Range { pub at: Vec3, pub track: Road, pub hide: Vec3 }

#[derive(Clone, Copy, Debug, Serialize)]
struct Raider { target: usize, s: f32, speed: f32, stops: f32, lane: f32 }

#[derive(Clone, Debug, Serialize)]
pub struct Lesson {
    pub name: String,
    pub briefing: String,
    #[serde(skip)] steps: Vec<Step>,
    #[serde(skip)] caught: Vec<String>,
    #[serde(skip)] track: Road,
    cruise: f32,
    /// The step they are at, and how long.
    pub at: usize,
    since: f32,
    /// How long they have been doing what is asked, and whether it has worked.
    going: f32,
    worked: bool,
    /// The line being said and how long it still stands.
    line: usize,
    left: f32,
    pub car: usize,
    pub shield: usize,
    old: Vec<(Task, usize)>,
    raiders: Vec<Raider>,
    /// Seconds the machine still flies itself, how often it had to, and how long the
    /// engineer still talks about it.
    pub flies: f32,
    pub catches: usize,
    remark: f32,
    /// Seconds each step took.
    pub took: Vec<f32>,
}

/// How long the stick has to be left alone, and the machine to hang still, seconds.
const HOLDS: f32 = 2.5;
/// Beside the car: metres, and metres a second.
pub const BESIDE: f32 = 240.0;
const STILL: f32 = 4.0;
/// Found: this near the middle of the sight, radians, for so long, seconds.
const FOUND: f32 = 0.03;
const LOOKS: f32 = 0.8;
/// The ground so many seconds ahead, and the machine takes over for at least this long.
const CATCH: f32 = 2.2;
const FLIES: f32 = 2.6;
/// Tilted further than this (the cosine) it would soon fall, however high it is.
const TILTS: f32 = 0.68;
/// It hands her back no lower than this, metres.
const CLEAR: f32 = 40.0;
/// It is never shot out of the sky, nor the car to pieces.
const WHOLE: f32 = 0.6;
const CAR: f32 = 0.35;

/// How long a line stands, seconds.
fn reads(line: &str) -> f32 { 1.3 + 0.32 * line.split_whitespace().count() as f32 }

impl Lesson {
    pub fn task(&self) -> Task { self.steps[self.at].task }

    /// What is being said, for a crew with these computers.
    pub fn said(&self, computers: [bool; 2]) -> Option<&str> {
        if self.remark > 0.0 && !self.caught.is_empty() { return Some(&self.caught[(self.catches - 1) % self.caught.len()]); }
        self.lines(computers).get(self.line).map(String::as_str)
    }
    fn lines(&self, computers: [bool; 2]) -> &[String] {
        let s = &self.steps[self.at];
        if computers[s.task.seat().index()] && !s.other.is_empty() { &s.other } else { &s.lines }
    }

    /// Start at step `n`: what came before has been done.
    pub fn go_to(&mut self, n: usize, targets: &mut [Target]) {
        self.at = n.min(self.steps.len() - 1);
        (self.since, self.going, self.worked, self.line, self.left) = (0.0, 0.0, false, 0, 0.0);
        for (task, k) in &self.old { if *task < self.task() { (targets[*k].health, targets[*k].dead) = (0.0, 60.0); } }
    }

    /// Whether `seat` may fire yet.
    pub fn may_fire(&self, seat: Seat) -> bool { self.task() >= if seat == Seat::Gunner { Task::Gun } else { Task::Hellfire } }

    /// What it is about now.
    pub fn subject(&self, targets: &[Target]) -> Vec3 {
        let task = self.task();
        if task == Task::Find { return targets[self.shield].pos; }
        let prey = self.prey().into_iter().find(|k| targets[*k].alive());
        targets[prey.unwrap_or(self.car)].pos
    }
    /// What to shoot at in this step.
    fn prey(&self) -> Vec<usize> {
        let task = if self.task() == Task::Tag { Task::Hellfire } else { self.task() };
        if task == Task::Raid { return self.raiders.iter().map(|r| r.target).collect(); }
        self.old.iter().filter(|o| o.0 == task).map(|o| o.1).collect()
    }
}

impl Plan {
    /// Add the test range to the targets; it is the sortie when `on`.
    pub fn with_lesson(mut self, def: &Definition, range: Range, on: bool, ground: impl Fn(f32, f32) -> f32) -> Self {
        self.sorties.push(self.targets.len());
        let ahead = Vec2::new(range.at.x - self.base.x, range.at.z - self.base.z).normalize_or(Vec2::NEG_Y);
        let first = self.targets.len();
        let mut add = |kind, p: Vec2, heading: f32| {
            let mut t = Target { present: false, ..Target::new(kind, Vec3::new(p.x, ground(p.x, p.y), p.y), heading) };
            let way = Vec2::new(heading.sin(), -heading.cos()) * 1.6;
            t.slope = ((ground(p.x + way.x, p.y + way.y) - ground(p.x - way.x, p.y - way.y)) / 3.2).atan();
            t.still();
            self.targets.push(t);
            self.targets.len() - 1
        };
        let middle = Vec2::new(range.at.x, range.at.z);
        let facing = |d: Vec2| d.x.atan2(-d.y);
        let car = add(TargetKind::Car, middle, facing(ahead) + 1.1);
        let shield = add(TargetKind::Guard, Vec2::new(range.hide.x, range.hide.z), facing(middle - Vec2::new(range.hide.x, range.hide.z)));
        let old = def.range.iter().map(|o| (o.task, add(o.kind, middle + ahead * o.ahead + ahead.perp() * o.right, facing(ahead) + o.heading.to_radians()))).collect();
        let length = range.track.length();
        let raiders = (0..def.raiders).map(|k| {
            let s = 4.0 + 26.0 * (def.raiders - 1 - k) as f32;
            let (at, way) = range.track.at(s);
            Raider { target: add(TargetKind::Pickup, Vec2::new(at.x, at.z), facing(way)), s, speed: 0.0, stops: length - 58.0 - 16.0 * k as f32, lane: if k % 2 == 0 { 7.0 } else { -7.0 } }
        }).collect();
        if !on { return self; }
        for t in &mut self.targets { t.present = false; }
        let lesson = Lesson { name: def.name.clone(), briefing: def.briefing.clone(), steps: def.steps.clone(), caught: def.caught.clone(), track: range.track, cruise: def.speed,
            at: 0, since: 0.0, going: 0.0, worked: false, line: 0, left: 0.0, car, shield, old, raiders, flies: 0.0, catches: 0, remark: 0.0, took: Vec::new() };
        for t in &mut self.targets[first..] { t.present = true; }
        for r in &lesson.raiders { self.targets[r.target].present = false; }
        self.name = lesson.name.clone();
        self.briefing = lesson.briefing.clone();
        self.objective = self.targets[car].pos;
        self.objective_radius = 60.0;
        self.waypoints = vec![Waypoint { name: "TEST CAR".into(), pos: self.objective }];
        (self.areas, self.tips) = (Vec::new(), Vec::new());
        self.lesson = Some(lesson);
        self
    }
}

impl World {
    /// Before the controls: who pulls the trigger too early gets nothing, and
    /// the machine takes over before the ground does.
    pub(crate) fn guided(&mut self, mut input: [SeatInput; 2], ground: &dyn Ground, dt: f32) -> [SeatInput; 2] {
        let Some(l) = &self.plan.lesson else { return input };
        for seat in [Seat::Pilot, Seat::Gunner] { if !l.may_fire(seat) { input[seat.index()].fire = false; } }
        let Some(who) = self.flying.filter(|s| !self.computers[s.index()] && !self.crashed && !self.on_ground) else { return input };
        let (mut flies, mut fresh) = ((l.flies - dt).max(0.0), false);
        if self.closing.is_some_and(|t| t < CATCH) || self.body.up().y < TILTS { fresh = flies == 0.0; flies = FLIES; }
        // Until it is upright and well clear.
        if flies > 0.0 {
            if self.body.pos.y - ground.height(self.body.pos.x, self.body.pos.z) < CLEAR { flies = flies.max(0.3); }
            let own = crate::crew::recover(self, ground);
            let i = &mut input[who.index()];
            (i.cyclic, i.pedals, i.collective) = (own.cyclic, own.pedals, if self.body.vel.y < 3.0 && self.body.up().y > 0.3 { 1.0 } else { own.collective });
        }
        let l = self.plan.lesson.as_mut().unwrap();
        l.flies = flies;
        if fresh {
            l.catches += 1;
            l.remark = l.caught.get((l.catches - 1) % l.caught.len().max(1)).map_or(0.0, |s| reads(s));
            self.events.push(Event::Caught);
        }
        input
    }

    /// Whether what is asked now is being done, and for how long it must be.
    fn learns(&self, l: &Lesson) -> (bool, f32) {
        let targets = &self.plan.targets;
        let alone = self.computers[l.task().seat().index()];
        let car = targets[l.car].pos;
        let far = Vec2::new(self.body.pos.x - car.x, self.body.pos.z - car.z).length();
        let down = || l.prey().iter().all(|k| !targets[*k].alive());
        let aloft = !self.on_ground;
        match l.task() {
            Task::Lift => (aloft && self.body.pos.y - self.plan.base.y > 12.0, 0.3),
            Task::Hold => (aloft && l.flies == 0.0 && (alone || self.held_height.is_some() && self.controls.cyclic.length() < 0.1 && self.controls.pedals.abs() < 0.1), HOLDS),
            Task::Fly => (far < BESIDE, 0.0),
            Task::Stop => (aloft && far < BESIDE && self.body.vel.length() < STILL && self.body.pos.y - car.y < 130.0, HOLDS),
            Task::Find => {
                let (from, dir) = self.sight_line(crate::turret_direction(self.heads[1]));
                (dir.angle_between(targets[l.shield].centre() - from) < FOUND, LOOKS)
            }
            Task::Tag => (down() || l.prey().iter().any(|k| self.pointed == Some(*k)), 0.0),
            // Rockets are the player's to try.
            Task::Rockets => (alone || down(), 0.0),
            Task::Gun | Task::Hellfire | Task::Raid => (down(), 0.0),
            Task::Done => (l.line >= l.lines(self.computers).len(), 0.0),
        }
    }

    pub(crate) fn lesson(&mut self, ground: &dyn Ground, dt: f32) {
        let Some(mut l) = self.plan.lesson.take() else { return };
        if !matches!(self.progress.phase, Phase::Complete | Phase::Failed) && !self.crashed {
            self.damage = self.damage.min(WHOLE);
            // Free of charge.
            if self.rounds_left == 0 { self.rounds_left = 1200; }
            if self.missiles_left == 0 && self.missiles.is_empty() { self.missiles_left = crate::MISSILES; }
            if self.hydras_left == 0 { self.hydras_left = crate::hydra::HYDRAS; }
            l.since += dt;
            l.remark = (l.remark - dt).max(0.0);
            let (does, long) = self.learns(&l);
            l.going = if does { l.going + dt } else { 0.0 };
            if does && l.going >= long { l.worked = true; }
            if l.remark == 0.0 { l.left -= dt; }
            let lines = l.lines(self.computers);
            let mut pause = l.line >= lines.len();
            if l.left <= 0.0 && !pause {
                // Nobody is cut off in the middle of a sentence.
                if l.since > 2.0 * dt { l.line += 1; pause = true; }
                l.left = l.lines(self.computers).get(l.line).map_or(0.0, |s| reads(s));
            }
            if l.worked && pause {
                l.took.push(l.since);
                self.events.push(Event::Learnt);
                if l.at + 1 == l.steps.len() {
                    self.progress.phase = Phase::Complete;
                    self.events.push(Event::Complete);
                } else { l.go_to(l.at + 1, &mut self.plan.targets); }
            }
            if l.task() == Task::Raid { self.raid(&mut l, ground, dt); }
            // What they are to shoot at is marked, the rest nobody mentions.
            let prey = l.prey();
            for &(_, k) in &l.old { if !prey.contains(&k) { self.intel[k] = crate::spotting::Intel::new(self.plan.targets[k].pos); } }
            for k in prey { if self.plan.targets[k].alive() { self.tell(k); } }
            if [l.car, l.shield].iter().any(|k| !self.plan.targets[*k].standing()) { self.progress.phase = Phase::Failed; }
        }
        self.plan.lesson = Some(l);
    }

    /// The pick-ups come down the track and shoot at the car, and at whoever comes between.
    fn raid(&mut self, l: &mut Lesson, ground: &dyn Ground, dt: f32) {
        let (time, car) = (self.clock(), self.plan.targets[l.car].centre());
        for r in &mut l.raiders {
            let t = &mut self.plan.targets[r.target];
            t.present = true;
            let want = if t.alive() { ((r.stops - r.s) * 0.4).clamp(0.0, l.cruise) } else { 0.0 };
            r.speed += (want - r.speed).clamp(-6.0 * dt, 3.0 * dt);
            if r.speed > 0.02 {
                r.s += r.speed * dt;
                let lane = r.lane * crate::flight::smooth(r.stops - 90.0, r.stops, r.s);
                let (pos, heading, slope) = l.track.pose(r.s, lane, (1.0, 0.0), &|x, z| ground.land(x, z));
                t.put(pos, heading, slope);
            }
            if !t.alive() { continue; }
            let from = t.pos + Vec3::Y * 2.2;
            let k = r.target;
            self.enemy_cooldown[k] -= dt;
            if self.enemy_cooldown[k] > 0.0 || from.distance(car) > 260.0 { continue; }
            let beat = (time + k as f32 * 1.83) % 4.4;
            if beat > 0.9 { self.enemy_cooldown[k] = 4.4 - beat; continue; }
            self.enemy_cooldown[k] = 0.12;
            // Every other burst is for the helicopter.
            let up = ((time + k as f32 * 1.83) / 4.4) as u32 % 2 == 1 && from.distance(self.body.pos) < 420.0;
            let to = if up { self.body.pos + self.body.vel * (from.distance(self.body.pos) / 700.0) } else { car } - from;
            let spread = Vec3::new(self.random() - 0.5, self.random() - 0.4, self.random() - 0.5) * 0.07;
            let dir = (to.normalize_or(Vec3::Y) + spread).normalize();
            self.rounds.push(Round { pos: from + dir * 2.5, vel: dir * 700.0, age: 0.0, enemy: true, heavy: false });
            self.events.push(Event::EnemyShot { target: k });
            if !up { let c = &mut self.plan.targets[l.car]; if c.health > CAR { c.health -= 0.004; } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::{Body, Flat};
    use crate::{mission, TICK_HZ};

    /// On the pad with the rotor turning, the range 700 m to the north.
    fn world() -> World {
        let w = World::on_flat(0.0);
        let def = mission::Definition::read(crate::MISSION_SOURCE).unwrap().lesson.unwrap();
        let at = w.plan.base.with_y(0.0) - Vec3::Z * 700.0;
        let range = Range { at, track: Road::new(vec![at + Vec3::X * 420.0, at + Vec3::X * 6.0]), hide: at + Vec3::new(-100.0, 0.0, -120.0) };
        let plan = w.plan.with_lesson(&def, range, true, |_, _| 0.0);
        let mut w = World::new(w.cockpit, plan).hot();
        w.systems.park_brake = false;
        w.flying = Some(Seat::Pilot);
        w
    }
    fn task(w: &World) -> Task { w.plan.lesson.as_ref().unwrap().task() }
    fn aloft(w: &mut World, at: usize, pos: Vec3, vel: Vec3) {
        let targets = &mut w.plan.targets;
        w.plan.lesson.as_mut().unwrap().go_to(at, targets);
        w.body = Body::parked(pos, 0.0);
        w.body.vel = vel;
        w.prev = w.body;
        w.on_ground = false;
        w.progress.phase = Phase::Engage;
        w.controls.collective = w.frame.hover_collective;
    }

    /// The computer crew flies it from the pad to the end, and hurts nobody of ours.
    #[test]
    fn the_crew_flies_it_through() {
        let mut w = world();
        let mut crew = [crate::crew::Crew::new(), crate::crew::Crew::new()];
        let mut said = std::collections::HashSet::new();
        let mut step = 0;
        while w.progress.phase != Phase::Complete && w.tick < (420.0 * TICK_HZ) as u64 {
            let input = [Seat::Pilot, Seat::Gunner].map(|s| crew[s.index()].input(&w, s, &Flat(0.0), 1.0 / TICK_HZ));
            w.tick(input, &Flat(0.0));
            let l = w.plan.lesson.as_ref().unwrap();
            if l.at != step { step = l.at; eprintln!("{:?} at {:.0} s", l.task(), w.clock()); }
            said.extend(l.said(w.computers).map(str::to_owned));
        }
        let l = w.plan.lesson.as_ref().unwrap();
        assert_eq!(w.progress.phase, Phase::Complete, "stuck at {:?} after {:?}", l.task(), l.took);
        assert!(!w.crashed && l.catches == 0 && w.plan.targets[l.car].health >= CAR - 0.01);
        assert!(said.len() > 15, "{said:?}");
    }

    /// Nothing goes off before its turn, and the guns come one after the other.
    #[test]
    fn no_shot_before_its_turn() {
        let mut w = world();
        let pos = w.plan.objective + Vec3::new(0.0, 50.0, 180.0);
        for (at, guns, missiles) in [(4, false, false), (5, true, false), (7, true, true)] {
            aloft(&mut w, at, pos, Vec3::ZERO);
            let (rounds, left) = (w.rounds_left, w.missiles_left);
            for _ in 0..90 {
                (w.body.pos, w.body.vel) = (pos, Vec3::ZERO);
                w.tick([SeatInput { fire: true, ..Default::default() }, SeatInput { fire: true, look: Vec3::NEG_Z, ..Default::default() }], &Flat(0.0));
            }
            assert_eq!((w.rounds_left < rounds, w.missiles_left < left), (guns, missiles), "step {at}");
        }
    }

    /// Stick forward all the way down: it pulls up by itself, each time.
    #[test]
    fn it_never_flies_into_the_ground() {
        for (up, forward, power) in [(60.0, 1.0, -1.0), (120.0, 0.6, -0.4), (25.0, 1.0, 0.0), (40.0, 0.0, -1.0), (200.0, 1.0, -1.0)] {
            let mut log = Vec::new();
            let mut w = world();
            aloft(&mut w, 2, Vec3::new(0.0, up, 3000.0), Vec3::NEG_Z * 25.0);
            for _ in 0..(40.0 * TICK_HZ) as usize {
                w.tick([SeatInput { cyclic: Vec2::new(0.0, forward), collective: power, ..Default::default() }, SeatInput { computer: true, look: Vec3::NEG_Z, ..Default::default() }], &Flat(0.0));
                if !w.crashed && w.tick % 20 == 0 { log.push((w.body.pos.y as i32, w.body.vel.y as i32, w.body.vel.length() as i32, (w.body.up().y * 100.0) as i32, w.closing.map(|c| (c * 10.0) as i32), w.plan.lesson.as_ref().unwrap().flies > 0.0)); if log.len() > 24 { log.remove(0); } }
            }
            assert!(!w.crashed, "from {up} m: {log:?}");
            assert!(w.plan.lesson.as_ref().unwrap().catches > 0, "from {up} m");
        }
    }

    /// A player who does what is asked gets on; who does nothing is waited for.
    #[test]
    fn it_waits_for_the_player() {
        let mut w = world();
        let mut run = |w: &mut World, seconds: f32, pilot: SeatInput| for _ in 0..(seconds * TICK_HZ) as usize {
            w.tick([pilot, SeatInput { computer: true, look: Vec3::NEG_Z, ..Default::default() }], &Flat(0.0));
        };
        run(&mut w, 30.0, SeatInput::default());
        assert_eq!(task(&w), Task::Lift);
        run(&mut w, 6.0, SeatInput { collective: 0.8, ..Default::default() });
        assert_eq!(task(&w), Task::Hold);
        run(&mut w, 10.0, SeatInput::default());
        assert_eq!(task(&w), Task::Fly, "{:?}", w.held_height);
        run(&mut w, 20.0, SeatInput::default());
        assert_eq!(task(&w), Task::Fly);
    }

    /// A crash goes back to the step it happened in, with what was shot before still down.
    #[test]
    fn what_is_learnt_stays_learnt() {
        let mut w = world();
        let targets = &mut w.plan.targets;
        w.plan.lesson.as_mut().unwrap().go_to(8, targets);
        let l = w.plan.lesson.as_ref().unwrap();
        assert_eq!(l.task(), Task::Rockets);
        assert_eq!(l.old.iter().filter(|(_, k)| w.plan.targets[*k].alive()).count(), 2);
        assert!(l.prey().iter().all(|k| w.plan.targets[*k].alive()));
    }
}
