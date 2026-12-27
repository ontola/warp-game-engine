//! A computer crew member for the seat no player sits in: the AI pilot
//! works the start-up checklist, lifts off, flies the route and holds a
//! hover short of the objective; the AI gunner arms the gun and engages the
//! objective's vehicles it can see. Both act through the same [`SeatInput`]
//! a player gives, a switch at a time, so the other seat sees every switch
//! move. Deterministic: the same world gives the same input.
use crate::cockpit::Seat;
use crate::flight::Ground;
use crate::systems::{EngineState, Lever};
use crate::{SeatInput, Sight, World};
use glam::{Quat, Vec2, Vec3};

/// Seconds between two switch actions, like a person's hand.
const PACE: f32 = 0.7;
/// Seconds before a missile arrives that the pilot turns away.
const DODGE: f32 = 3.2;
/// Cruise height above the ground and speed of the AI pilot.
const CRUISE_AGL: f32 = 70.0;
const CRUISE_SPEED: f32 = 45.0;
/// Where the AI pilot holds: this far short of the objective, this high.
const STANDOFF: f32 = 480.0;
const HOLD_AGL: f32 = 60.0;
/// While it engages it slides this far to either side of the hold point,
/// nose on the targets, one way and back in this many seconds: slow enough
/// for the gunner to aim.
const WEAVE: f32 = 35.0;
const WEAVE_SECONDS: f32 = 50.0;
/// Never nearer to the targets than this on the way to where it holds.
const KEEP_OFF: f32 = 350.0;
/// How far it hangs from an anti-aircraft gun, metres.
const KEEP_CLEAR: f32 = 550.0;
/// How long the pilot waits before looking for a better place, seconds.
const BLIND: f32 = 6.0;
/// How far ahead it looks for ground in the way, metres, and how high it
/// wants to pass over that.
const LOOKOUT: f32 = 1000.0;
const CLEARANCE: f32 = 28.0;
/// The climb it plans with, metres a second.
const CLIMB: f32 = 11.0;

#[derive(Clone, Debug, Default)]
pub struct Crew {
    /// Seconds until the next switch action.
    wait: f32,
    /// Pilot: the tagged spot it sent a missile to.
    answered: Option<Vec3>,
    /// Pilot: to which side it turns away from a missile, 0 for none.
    dodge: f32,
    /// Gunner: seconds left in this burst, then of the pause after it.
    burst: f32,
    pause: f32,
    /// Pilot: where to hold to engage and at what altitude, found once.
    hold: Option<(Vec2, f32)>,
    /// Pilot: the search for such a place, a spot a tick.
    search: Option<HoldSearch>,
    /// Pilot: seconds at the hold with nothing for the gunner to shoot at.
    blind: f32,
    /// Pilot: its place in the escort of the car.
    guard: Guard,
    /// Pilot: where it hangs over the town for whoever aims the gun.
    perch: Perch,
    /// Pilot: how it turns for a gunner whose arc ends, -1 to 1 (to the right).
    urge: f32,
    /// Gunner: whom they aim at, and whom they would but can't, for how long.
    aim: Option<usize>,
    barred: Option<(usize, f32)>,
    /// Gunner: how far beside it they aim, metres right and up at the target,
    /// how often they have thrown for that, and how long they look at one that is down.
    miss: Vec2,
    throws: u32,
    lingers: f32,
    /// Gunner: per enemy whether people stand round them, and until when that holds.
    amid: Vec<(f32, bool)>,
    /// Where the head points (azimuth and elevation), and its glances round.
    head: Vec2,
    glance: Glance,
}

/// A turn of the head to something, and how long it stays there.
#[derive(Clone, Copy, Debug, Default)]
struct Glance { from: Vec2, to: Vec2, takes: f32, stays: f32, t: f32, count: u32 }

/// How fast a head turns to an enemy, radians a second.
const SNAP: f32 = 6.0;

/// How fast the gunner's look swings to the next one, and settles on it.
const SWINGS: f32 = 2.3;
const SETTLES: f32 = 0.5;
/// How far beside the next one the gunner's first burst may go, metres.
const MISSES: f32 = 7.0;

/// The `n`th throw, 0 to 1: the same every time.
fn dice(n: u32) -> f32 {
    let mut h = n;
    for _ in 0..2 { h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d); h = (h ^ h >> 12).wrapping_mul(0x297a_2d39); }
    (h >> 8) as f32 / (1u32 << 24) as f32
}

impl Crew {
    pub fn new() -> Self { Self::default() }

    /// Whom the pilot of an escort brings the gunner to, and for how long.
    pub fn prey(&self) -> Option<(usize, f32)> { self.guard.prey.map(|k| (k, self.guard.since)) }

    /// Whom the gunner aims at.
    pub fn aim(&self) -> Option<usize> { self.aim }

    /// Whom the gunner has seen but can't get the gun on, and for how long.
    pub fn barred(&self) -> Option<(usize, f32)> { self.barred }

    /// This tick's input for `seat`, played by the computer.
    pub fn input(&mut self, world: &World, seat: Seat, ground: &dyn Ground, dt: f32) -> SeatInput {
        self.wait = (self.wait - dt).max(0.0);
        let mut input = SeatInput { look: Vec3::NEG_Z, computer: true, ..Default::default() };
        if world.crashed { return input; }
        match seat {
            Seat::Pilot => self.pilot(world, ground, dt, &mut input),
            Seat::Gunner => self.gunner(world, dt, &mut input),
        }
        // Somebody who sees nothing to shoot at looks for it.
        if input.look == Vec3::NEG_Z { self.look_round(world, seat, dt); }
        else {
            let to = crate::angles(input.look) - self.head;
            // A gunner swings over, and slows down as the sight comes on.
            let most = if seat == Seat::Gunner { SWINGS.min(SETTLES + to.length() * 5.0) } else { SNAP };
            self.head += to.clamp_length_max(most * dt);
            self.glance = Glance { from: self.head, to: self.head, count: self.glance.count, ..Default::default() };
        }
        input.look = crate::turret_direction(self.head);
        input
    }

    /// Scan the land: a slow sweep, a quick look at a ridge, the way ahead, the
    /// car they guard, the instruments, with a rest at each.
    fn look_round(&mut self, world: &World, seat: Seat, dt: f32) {
        self.glance.t += dt;
        if self.glance.t >= self.glance.takes + self.glance.stays {
            let count = self.glance.count + 1;
            // Other for either seat.
            let dice = |n: u32| dice(count * 8 + n ^ (seat.index() as u32 + 1) << 20);
            let side = if dice(1) < 0.5 { -1.0 } else { 1.0 };
            let at = |p: Vec3| crate::angles(world.body.rot.inverse() * (p - world.body.point(world.eye(seat))));
            // What command warns of draws the eye, and so does something that is
            // there: it takes a longer look, and may make somebody out.
            let hint = world.plan.areas.iter().filter(|a| a.told).map(|a| a.at + Vec3::new(dice(7) - 0.5, 0.0, dice(8) - 0.5) * a.radius).chain(
                world.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && !world.knows(*k) && world.intel[*k].clear).map(|(_, t)| t.centre()))
                .filter(|p| p.distance(world.body.pos) < 800.0 && { let a = at(*p); a.x.abs() < 1.3 && a.y > -0.7 }).min_by(|a, b| a.distance(world.body.pos).total_cmp(&b.distance(world.body.pos)));
            let post = world.plan.escort.as_ref().map(|e| world.plan.targets[e.car].pos).or(world.plan.waypoints.get(world.progress.waypoint).map(|w| w.pos));
            // The pilot mostly minds the way ahead.
            let wide = if seat == Seat::Pilot { 0.55 } else { 1.0 };
            let (to, stays) = match dice(0) {
                p if p < 0.45 && let Some(p) = hint => (at(p), 1.2 + 1.6 * dice(4)),
                p if p < 0.34 => (Vec2::new(side * (0.5 + 0.75 * dice(2)) * wide, 0.12 - 0.3 * dice(3)), 0.5 + 1.8 * dice(4)),
                p if p < 0.60 => (Vec2::new(side * 0.45 * dice(2), -0.12 - 0.28 * dice(3)), 0.8 + 2.4 * dice(4)),
                p if p < 0.80 && !world.on_ground => (post.map_or(Vec2::ZERO, at), 0.8 + 2.0 * dice(4)),
                p if p < 0.90 => (Vec2::new(side * 0.2 * dice(2), -0.6), 0.5 + 0.7 * dice(4)),
                _ => (Vec2::new(side * 0.12 * dice(2), -0.04), 1.0 + 2.5 * dice(4)),
            };
            let to = Vec2::new(to.x.clamp(-1.35, 1.35), to.y.clamp(-0.7, 0.3));
            // Some looks are quick, most take their time.
            let speed = if dice(5) < 0.35 { 3.5 + 2.0 * dice(6) } else { 0.6 + 1.0 * dice(6) };
            self.glance = Glance { from: self.head, to, takes: (to.distance(self.head) / speed).max(0.15), stays, t: 0.0, count };
        }
        let g = &self.glance;
        self.head = g.from.lerp(g.to, crate::flight::smooth(0.0, 1.0, g.t / g.takes.max(1e-3)));
    }

    fn press(&mut self, world: &World, seat: Seat, id: &str, input: &mut SeatInput) {
        if self.wait > 0.0 || input.press.is_some() { return; }
        if let Some(i) = world.cockpit.find(seat, id) {
            input.press = Some(i);
            self.wait = PACE;
        }
    }

    fn pilot(&mut self, world: &World, ground: &dyn Ground, dt: f32, input: &mut SeatInput) {
        let s = &world.systems;
        let me = Seat::Pilot;
        // An engine that failed to start: lever back to OFF, then try again.
        if let Some(e) = (0..2).find(|&e| s.engines[e].state == EngineState::Failed && s.levers[e] != Lever::Off) {
            if self.wait == 0.0 {
                input.back = world.cockpit.find(me, ["lever1", "lever2"][e]);
                self.wait = PACE;
            }
            return;
        }
        // The checklist, a switch at a time; the gunner does their own displays.
        match world.next_switch() {
            Some((Seat::Pilot, id)) => self.press(world, me, id, input),
            Some((Seat::Gunner, _)) | None => {}
        }
        // Nobody has the controls in the air, or since they were taken: its job.
        if world.flying.is_none() && !world.next_switch().is_some_and(|(_, id)| id == "cyclic") && (!world.on_ground || world.progress.current_step().is_none_or(|k| world.plan.checklist[k].check == "airborne")) {
            input.take_controls = true;
        }
        if world.flying == Some(me) && s.nr > 0.9 && !s.rotor_brake {
            if lead(world).is_none() && world.plan.city.is_none() && world.plan.lesson.is_none() && destination(world).2.is_some() && self.hold.is_none() && self.search.is_none() {
                self.search = Some(HoldSearch::new(Vec2::new(world.body.pos.x, world.body.pos.z), quarry(world)));
            }
            // A spot a tick: the whole search at once is a frame of 50 ms.
            if let Some(found) = self.search.as_mut().and_then(|s| s.step(world, ground)) {
                self.hold = Some(found);
                self.search = None;
            }
            // What is left hides from here: go and look at the nearest.
            if let Some((at, _)) = self.hold {
                let here = Vec2::new(world.body.pos.x, world.body.pos.z);
                let idle = here.distance(at) < WEAVE * 3.0 && !in_the_gunners_arc(world, ground);
                self.blind = if idle { self.blind + dt } else { 0.0 };
                let left = world.plan.targets.iter().filter(|t| t.alive()).map(|t| Vec2::new(t.pos.x, t.pos.z)).min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
                if let Some(prey) = left.filter(|_| self.blind > BLIND && self.search.is_none()) {
                    self.blind = 0.0;
                    self.search = Some(HoldSearch::new(here, prey));
                }
            }
            self.urge += (urge(world) - self.urge) * (dt * 3.0).min(1.0);
            let helm = Helm { person: !world.computers[Seat::Gunner.index()], urge: self.urge };
            if lead(world).is_some() && world.body.pos.y - ground.height(world.body.pos.x, world.body.pos.z) > 14.0 && self.guard.step(world, ground, dt) { self.guard.fly(world, ground, helm, input); }
            else if let Some((at, y, face)) = self.perch.step(world, ground, dt) { fly(world, ground, Some((at, y)), Some(face), helm, input); }
            else { fly(world, ground, self.hold, None, helm, input); }
            // The gunner's tag first, once for each; else armour before the nose,
            // one missile at a time for each.
            let holds = world.plan.city.as_ref().is_some_and(|c| c.hold_fire());
            let tag = world.tag().filter(|_| !holds && world.missiles_left > 0);
            if tag.is_none() { self.answered = None; }
            let asked = tag.filter(|(k, at)| match k {
                Some(k) => !world.missiles.iter().any(|m| m.target == Some(*k)),
                None => self.answered.is_none_or(|a| a.distance(*at) > 1.0),
            }).filter(|(_, at)| !world.plan.people().is_some_and(|c| c.crowd.crowded(&c.site, *at, 14.0, 1, world.clock())));
            // Round to it, if it is too far aside for the missile.
            if let Some((_, at)) = asked && world.missile_target() != asked {
                let to = at - world.body.pos;
                let turn = wrap(to.x.atan2(-to.z) - world.body.heading());
                if turn.abs() > 0.6 { input.pedals = helm.turn(turn * 1.3).clamp(-0.7, 0.7); }
            }
            if asked.is_some() && world.weapon != crate::hydra::Weapon::Hellfire { input.weapon = true; }
            let tagged = world.weapon == crate::hydra::Weapon::Hellfire && asked.is_some() && world.missile_target() == asked
                && asked.is_some_and(|t| (180.0..LAUNCHES).contains(&t.1.distance(world.body.pos)));
            if tagged { self.answered = asked.map(|t| t.1); }
            input.fire = tagged || world.weapon == crate::hydra::Weapon::Hellfire && world.missile_target().is_some_and(|(k, at)| k.is_some_and(|k| world.plan.targets[k].kind == crate::mission::TargetKind::Armour && world.plan.targets[k].alive()
                && !world.missiles.iter().any(|m| m.target == Some(k))) && (180.0..LAUNCHES).contains(&at.distance(world.body.pos)));
            // A missile is near: a hard turn, the way the aircraft leans already.
            if let Some((_, _)) = world.incoming().filter(|(_, t)| *t < DODGE) {
                let right = world.body.rot * Vec3::X;
                if self.dodge == 0.0 { self.dodge = if right.y > 0.05 { -1.0 } else { 1.0 }; }
                let bank = right.y.clamp(-1.0, 1.0).asin();
                input.cyclic.x = ((-self.dodge * 1.0 - bank) * -2.5).clamp(-1.0, 1.0);
                input.cyclic.y = input.cyclic.y.clamp(-0.3, 0.3);
                input.collective = input.collective.max(0.5);
            } else { self.dodge = 0.0; }
        }
    }

    fn gunner(&mut self, world: &World, dt: f32, input: &mut SeatInput) {
        let s = &world.systems;
        let me = Seat::Gunner;
        if s.avionics_up() {
            if !s.mfd[1][0] { self.press(world, me, "mfd_l", input); } else if !s.mfd[1][1] { self.press(world, me, "mfd_r", input); }
        }
        if world.sight == Sight::Tads { self.press(world, me, "sight", input); }
        // In the lesson it does what is asked, after a moment.
        if let Some(l) = &world.plan.lesson {
            use crate::lesson::Task;
            let to = l.subject(&world.plan.targets) + Vec3::Y * 1.2 - world.body.point(world.eye(me));
            match l.task() {
                Task::Find | Task::Tag => {
                    self.pause += dt;
                    // It looks about for a while first.
                    let way = world.body.rot.inverse() * to.normalize();
                    let off = if self.pause < 5.0 { Vec2::new(0.6 - 0.12 * self.pause, 0.0) } else { Vec2::ZERO };
                    input.look = crate::turret_direction(crate::angles(way) + off);
                    if l.task() == Task::Tag && self.pause > 6.0 && world.pointed.is_none() { input.point = true; self.pause = 5.0; }
                    return;
                }
                Task::Gun | Task::Raid => {}
                _ => { self.pause = 0.0; return; }
            }
        }
        // What a person left locked it lets go: it aims with its helmet.
        if world.locked().is_some() { input.lock = true; return; }
        // Weapons live once airborne and on the way.
        if !world.on_ground && s.ac() {
            if !s.master_arm { self.press(world, me, "master_arm", input); }
            else if !s.gun { self.press(world, me, "gun", input); }
        }
        // Is it down? They look a moment, and the rest of the burst still goes there.
        if let Some(t) = self.aim.map(|k| &world.plan.targets[k]).filter(|t| t.present && !t.alive()) {
            if self.lingers == 0.0 { self.lingers = 0.6 + 1.1 * self.throw(); self.burst = self.burst.min(0.45); }
            self.lingers = (self.lingers - dt).max(0.0);
            self.burst = (self.burst - dt).max(0.0);
            input.look = world.body.rot.inverse() * (t.centre() - world.body.point(world.eye(me))).normalize();
            input.fire = self.burst > 0.0;
            if self.lingers == 0.0 { self.aim = None; }
            return;
        }
        self.lingers = 0.0;
        // Whom they have made out, near enough to hit, and where the gun gets to.
        let muzzle = world.body.point(crate::TURRET);
        let first = urgent(world);
        let known = |k: usize| { let i = &world.intel[k]; i.known && i.since > REACTS && i.ago < 0.5 };
        let at = |t: &crate::mission::Target| crate::angles(world.body.rot.inverse() * (t.centre() - muzzle));
        let mut wanted = Vec::new();
        // Not a shot before the car is on its way: that would wake the valley.
        let holds = world.plan.escort.as_ref().is_some_and(|e| e.s == 0.0) || world.plan.city.as_ref().is_some_and(|c| c.hold_fire());
        for (k, t) in world.plan.targets.iter().enumerate().filter(|(k, t)| !holds && t.alive() && known(*k)) {
            let far = t.pos.distance(muzzle);
            if far > gun_reach(t.kind, world.plan.column.is_some(), world.plan.city.is_some()) { continue; }
            let score = far * if first == Some(k) { 0.4 } else { 1.0 } * if self.aim == Some(k) { 0.35 } else { 1.0 }
                // The one next to it, before one far aside; whom the pilot points out before all.
                * (1.0 + 0.6 * (at(t) - self.head).length()) * if world.pointed == Some(k) { 0.1 } else { 1.0 }
                // What can shoot us down goes first.
                * if world.plan.city.is_some() && t.kind == crate::mission::TargetKind::Aa { 0.1 } else { 1.0 }
                // Armour is for the missiles.
                * if t.kind == crate::mission::TargetKind::Armour { 8.0 } else { 1.0 };
            wanted.push((score, k, in_arc(at(t))));
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Not through people who have nothing to do with it. Asked for the best
        // ones only, and not again at once: a frightened town is thousands.
        let mut clear = |arc: bool| wanted.iter().filter(|w| w.2 == arc).find(|w| !self.amid(world, w.1)).map(|w| (w.0, w.1));
        let best = clear(true);
        let beyond = clear(false);
        self.barred = match (best, beyond) { (None, Some((_, k))) => Some((k, self.barred.map_or(0.0, |b| b.1) + dt)), _ => None };
        let Some((_, k)) = best else {
            // Lost from view for a moment is not forgotten.
            self.burst = 0.0;
            // Out of the gun's reach: keep an eye on it.
            if let Some((_, k)) = beyond { input.look = world.body.rot.inverse() * (world.plan.targets[k].centre() - world.body.point(world.eye(me))).normalize(); }
            return;
        };
        let t = &world.plan.targets[k];
        let sight = t.centre() - world.body.point(world.eye(me));
        // With people about they take more care.
        let care = if world.plan.city.is_some() { 0.35 } else { 1.0 };
        // Whoever is being shot to pieces does not take their time.
        let haste = if world.damage > 0.15 || t.kind == crate::mission::TargetKind::Aa { 0.5 } else { 1.0 };
        if self.aim != Some(k) {
            // Over to the next: they have to find it, and they hesitate.
            let turn = (crate::angles(world.body.rot.inverse() * sight) - self.head).length();
            (self.aim, self.burst, self.pause) = (Some(k), 0.0, haste * (0.4 + 1.1 * self.throw()) + 0.4 * turn);
            let side = if self.throw() < 0.5 { -1.0 } else { 1.0 };
            let far = (sight.length() / 300.0).clamp(0.5, 1.6) * if t.velocity().length() > 2.0 { 1.3 } else { 1.0 };
            self.miss = Vec2::new(side * (0.35 + 0.65 * self.throw()), (self.throw() - 0.5) * 0.5) * MISSES * far * care;
        }
        // Look at it: the fire control adds the drop and the lead. The hand is
        // never still.
        let time = world.clock();
        let sway = Vec2::new((time * 1.9).sin() + (time * 3.1).sin() * 0.5, (time * 2.3).cos() * 0.5) * 0.5 * care;
        let (off, right) = (self.miss + sway, sight.cross(Vec3::Y).normalize_or(Vec3::X));
        input.look = world.body.rot.inverse() * (sight + right * off.x + Vec3::Y * off.y).normalize();
        // Bursts, then a pause to see where they go. Never before eyes and
        // barrel are on it.
        if self.pause > 0.0 { self.pause -= dt; return; }
        if (crate::angles(input.look) - self.head).length() > 0.035 || (at(t) - world.turret).length() > 0.14 { return; }
        if self.burst <= 0.0 { self.burst = 0.7 + 0.8 * self.throw(); }
        self.burst -= dt;
        input.fire = true;
        if self.burst <= 0.0 {
            self.pause = haste * (0.8 + 1.0 * self.throw());
            // They saw where it went, and correct for most of it.
            self.miss = self.miss * 0.35 + Vec2::new(self.throw() - 0.5, (self.throw() - 0.5) * 0.4) * 1.4 * care;
        }
    }

    /// Whether people who are no enemies stand close round enemy `k`.
    fn amid(&mut self, world: &World, k: usize) -> bool {
        let Some(c) = &world.plan.city else { return false };
        let now = world.clock();
        self.amid.resize(world.plan.targets.len(), (0.0, false));
        let (until, was) = self.amid[k];
        if now < until && until - now <= ASKS { return was; }
        let is = c.crowd.crowded(&c.site, world.plan.targets[k].pos, 4.0, 0, now);
        self.amid[k] = (now + ASKS, is);
        is
    }

    /// The gunner's next throw of the dice, 0 to 1.
    fn throw(&mut self) -> f32 { self.throws += 1; dice(self.throws ^ 5 << 20) }
}

/// How far off the pilot launches at armour.
const LAUNCHES: f32 = 1300.0;

/// Seconds the gunner trusts the last look at who stands round an enemy.
const ASKS: f32 = 0.12;

/// Seconds between making somebody out and the first shot.
const REACTS: f32 = 1.2;

/// How far off the gunner opens fire: where a person sees what is shot at.
fn gun_reach(kind: crate::mission::TargetKind, column: bool, town: bool) -> f32 {
    use crate::mission::TargetKind::*;
    match kind { Man => if town { 460.0 } else { 350.0 }, Aa => 1500.0, Truck | Armour => 950.0, Pickup | Rocket if column => 950.0, _ => 520.0 }
}

/// The gun gets there, with something to spare.
fn in_arc(a: Vec2) -> bool { a.x.abs() < crate::AZIMUTH_LIMIT - 0.06 && a.y > crate::ELEVATION_LIMITS.0 + 0.05 && a.y < crate::ELEVATION_LIMITS.1 - 0.05 }

/// What the sortie on the road is about: the car they guard, or the first of
/// the column they stop. Where it is, and how much further off than round the
/// car the pilot stays: armour hits hard.
struct Lead<'a> { road: &'a crate::escort::Road, s: f32, speed: f32, at: Vec3, wide: f32 }

fn lead(world: &World) -> Option<Lead<'_>> {
    if let Some(e) = &world.plan.escort { return Some(Lead { road: &e.road, s: e.s, speed: e.speed, at: world.plan.targets[e.car].pos, wide: 1.0 }); }
    let c = world.plan.column.as_ref()?;
    let (k, s, speed) = c.head(&world.plan.targets)?;
    Some(Lead { road: &c.road, s, speed, at: world.plan.targets[k].pos, wide: 1.9 })
}

/// Where one of them is on that road: along it, and its pace.
fn on_road(world: &World, k: usize) -> Option<(f32, f32)> {
    world.plan.escort.as_ref().and_then(|e| e.whereabouts(k)).or_else(|| world.plan.column.as_ref()?.whereabouts(k)).map(|w| (w.0, w.2))
}

/// How the pilot flies with the car, for whoever aims the gun. It weighs places
/// over the road by what the gunner gets there: the enemy ahead and not too far,
/// a clear line past trees and houses, no other gun close by. It goes to the
/// best one and stays there; a new one has to be clearly better.
#[derive(Clone, Copy, Debug, Default)]
struct Guard {
    on: bool,
    /// Whom it brings the gunner to, and for how long already.
    prey: Option<usize>,
    since: f32,
    /// Its place now: metres along the road and how fast that moves, metres to
    /// the right of the road and up from it; where the nose points.
    s: f32,
    pace: f32,
    side: f32,
    up: f32,
    nose: Vec2,
    /// The place it wants, from whom it is about ([`Guard::subject`]).
    goal: Post,
    /// The next place to weigh, and the best of this round.
    next: usize,
    best: (f32, Post),
    /// Shot at badly: away from them until that has worn off.
    away: bool,
}

/// A place: metres along the road from the subject, right of the road, and up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Post { ahead: f32, side: f32, up: f32 }

const AHEAD: [f32; 7] = [-320.0, -260.0, -200.0, -150.0, -100.0, 180.0, 250.0];
const SIDES: [f32; 5] = [0.0, 45.0, -45.0, 95.0, -95.0];
const UPS: [f32; 4] = [42.0, 62.0, 88.0, 120.0];
/// Beside the car and a little ahead when all is quiet: the road it still has to
/// go lies before the gunner, and the car is in sight below.
const QUIET: Post = Post { ahead: 25.0, side: 60.0, up: 48.0 };
/// Before the column, until they have made somebody out.
const AFAR: Post = Post { ahead: 520.0, side: 60.0, up: 60.0 };
/// How much faster or slower than its subject it goes to change its place, how
/// hard it speeds up for that, and how fast the nose swings, radians a second.
const SHIFT: f32 = 17.0;
const EASE: f32 = 5.0;
const SWING: f32 = 0.5;

/// Whom or what it flies about: the way along the road, the pace there, the
/// place on the ground and its speed.
struct Subject { s: f32, pace: f32, at: Vec3, vel: Vec3, man: bool }

impl Guard {
    /// Choose the place for this tick; false while the car is still far off.
    fn step(&mut self, world: &World, ground: &dyn Ground, dt: f32) -> bool {
        let Some(e) = lead(world) else { return false };
        let quiet = if world.plan.column.is_some() { AFAR } else { QUIET };
        let here = Vec2::new(world.body.pos.x, world.body.pos.z);
        let car = e.at;
        let away = here.distance(Vec2::new(car.x, car.z));
        if away > if self.on { 1100.0 } else { 700.0 } * e.wide.sqrt() { *self = Self::default(); return false; }
        // Metres along the road, near the car, to a place beside it.
        let along = |p: Vec2| (-40..=60).map(|k| e.s + k as f32 * 15.0).min_by(|a, b| {
            let d = |s: f32| { let q = e.road.at(s).0; Vec2::new(q.x, q.z).distance_squared(p) };
            d(*a).total_cmp(&d(*b))
        }).unwrap_or(e.s);
        if !self.on {
            let s = along(here);
            let (at, way) = e.road.at(s);
            *self = Self { on: true, s, side: (here - Vec2::new(at.x, at.z)).dot(way.perp()).clamp(-150.0 * e.wide, 150.0 * e.wide), up: (world.body.pos.y - at.y).clamp(40.0, 90.0), goal: quiet, best: (f32::MAX, quiet),
                nose: Vec2::new(world.body.forward().x, world.body.forward().z).normalize_or(Vec2::NEG_Y), ..Default::default() };
        }
        self.since += dt;
        // Stay with one enemy, unless another has become far more urgent.
        let score = |k: usize| { let t = &world.plan.targets[k]; (t.alive() && world.fresh(k) && concern(world, t, car, 60.0)).then(|| danger(world, t, car)) };
        let first = urgent(world);
        let keep = self.prey.and_then(score).is_some_and(|now| first.and_then(score).is_none_or(|other| self.since < 4.0 || other * 1.8 > now));
        if !keep && self.prey != first { (self.prey, self.since, self.next, self.best.0) = (first, 0.0, 0, f32::MAX); }
        // Nobody to shoot at: where command says to look, else with the car.
        let search = world.plan.areas.iter().filter(|a| a.told && a.at.distance(car) < 600.0).min_by(|a, b| a.at.distance(car).total_cmp(&b.at.distance(car)));
        let subject = if let Some(k) = self.prey {
            let t = &world.plan.targets[k];
            let (s, pace) = on_road(world, k).unwrap_or((along(Vec2::new(t.pos.x, t.pos.z)), 0.0));
            Some(Subject { s, pace, at: t.centre(), vel: t.velocity(), man: t.kind == crate::mission::TargetKind::Man })
        } else if world.plan.column.is_some() {
            // Command says where its first one is: to where that can be seen.
            Some(Subject { s: e.s, pace: e.speed, at: e.at + Vec3::Y * 1.5, vel: Vec3::ZERO, man: false })
        } else { search.map(|a| Subject { s: along(Vec2::new(a.at.x, a.at.z)), pace: 0.0, at: a.at + Vec3::Y * 2.0, vel: Vec3::ZERO, man: false }) };
        self.away = world.damage > if self.away { 0.12 } else { 0.32 };
        let (s, pace, post) = match &subject {
            _ if self.away => {
                // To the far side of the car from whoever is near.
                let from = subject.as_ref().map_or(1.0, |f| if f.s < e.s - 20.0 { 1.0 } else { -1.0 });
                (e.s, e.speed, Post { ahead: if world.plan.column.is_some() { 820.0 } else { from * 330.0 }, side: self.goal.side, up: 80.0 })
            }
            None => { self.goal = quiet; (e.s, e.speed, quiet) }
            Some(f) => {
                // A place a tick; the one it has comes first and has the edge.
                let posts = AHEAD.len() * SIDES.len() * UPS.len();
                let post = match self.next.checked_sub(1) { None => self.goal, Some(k) => Post { ahead: AHEAD[k % AHEAD.len()] * e.wide, side: SIDES[k / AHEAD.len() % SIDES.len()] * e.wide, up: UPS[k / AHEAD.len() / SIDES.len()] } };
                let cost = self.weigh(world, ground, f, post, Vec2::new(car.x, car.z)) - if self.next == 0 { 1.3 } else { 0.0 };
                if self.next == 0 || cost < self.best.0 { self.best = (cost, post); }
                self.next += 1;
                if self.next > posts { (self.goal, self.next) = (self.best.1, 0); }
                (f.s, f.pace, self.goal)
            }
        };
        // Glide there: along the road, across it and up.
        let want = pace + ((s + post.ahead - self.s) * 0.4).clamp(-SHIFT, SHIFT);
        self.pace += (want.clamp(-20.0, 34.0) - self.pace).clamp(-EASE * dt, EASE * dt);
        self.s = (self.s + self.pace * dt).clamp(-400.0, e.road.length() + 400.0);
        self.side += (post.side - self.side).clamp(-9.0 * dt, 9.0 * dt);
        self.up += (post.up - self.up).clamp(-6.0 * dt, 6.0 * dt);
        // The nose at whom it is about, else down the road. It swings round at an
        // easy pace, and not after one right below: the gun follows that one.
        let look = subject.map_or(if world.plan.column.is_some() { e.at } else { e.road.at(self.s + 220.0).0 }, |f| f.at + f.vel);
        let off = Vec2::new(look.x, look.z) - here;
        if off.length() > 70.0 {
            let turn = wrap(off.x.atan2(-off.y) - self.nose.x.atan2(-self.nose.y));
            self.nose = Vec2::from_angle((turn * 1.4).clamp(-SWING, SWING) * dt).rotate(self.nose).normalize_or(Vec2::NEG_Y);
        }
        true
    }

    /// What it costs to shoot at `f` from there, a few seconds from now.
    fn weigh(&self, world: &World, ground: &dyn Ground, f: &Subject, post: Post, car: Vec2) -> f32 {
        const SOON: f32 = 3.0;
        let Some(e) = lead(world) else { return 0.0 };
        let (road, way) = e.road.at(f.s + f.pace * SOON + post.ahead);
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        let p = flat(road) + way.perp() * post.side;
        let floor = [Vec2::ZERO, Vec2::X * 25.0, Vec2::X * -25.0, Vec2::Y * 25.0, Vec2::Y * -25.0].iter().map(|o| ground.about(p.x + o.x, p.y + o.y)).fold(f32::MIN, f32::max);
        let place = Vec3::new(p.x, (road.y + post.up).max(floor + 24.0), p.y);
        let at = f.at + f.vel * SOON;
        let far = place.distance(at);
        let (near, ideal) = if f.man { (130.0, 210.0) } else { (150.0 * e.wide, 260.0 * e.wide) };
        let down = ((place.y - at.y) / far).asin();
        let mut cost = (far - ideal).abs() / 70.0 + if far < near { 3.0 } else { 0.0 } + (down - 0.45).max(0.0) * 9.0 + (0.10 - down).max(0.0) * 9.0;
        if !crate::spotting::clear_line(world, ground, place, at) { cost += 6.0; }
        // Not beside anybody else with a gun.
        for (k, t) in world.plan.targets.iter().enumerate() {
            if t.alive() && world.fresh(k) && t.pos.distance(at) > 40.0 { cost += ((190.0 - t.pos.distance(place)) / 50.0).clamp(0.0, 2.5); }
        }
        // The car stays in sight too, and it doesn't fall behind that: the way must be clear before it comes.
        if world.plan.escort.is_some() {
            if !crate::spotting::clear_line(world, ground, place, e.road.at(e.s + e.speed * SOON).0 + Vec3::Y * 1.5) { cost += 2.5; }
            cost += ((e.s - 60.0 - (f.s + post.ahead)) / 60.0).clamp(0.0, 4.0);
        }
        // Near the car it guards, not far to go, and not over the enemy.
        let here = flat(world.body.pos);
        let leg = p - here;
        let t = ((flat(at) - here).dot(leg) / leg.length_squared().max(1.0)).clamp(0.0, 1.0);
        cost + (p.distance(car) - 380.0 * e.wide).max(0.0) / 70.0 + leg.length() / 110.0 + if (here + leg * t).distance(flat(at)) < near.min(here.distance(flat(at)) * 0.8) { 3.0 } else { 0.0 }
            + (place.y - road.y - 65.0).max(0.0) / 35.0
    }

    /// Hold that place: hover controls that move with it.
    fn fly(&self, world: &World, ground: &dyn Ground, helm: Helm, input: &mut SeatInput) {
        let Some(e) = lead(world) else { return };
        let b = &world.body;
        let (here, vel) = (Vec2::new(b.pos.x, b.pos.z), Vec2::new(b.vel.x, b.vel.z));
        let (at, way) = e.road.at(self.s);
        // Under fire it weaves: who aims ahead of it misses.
        let weave = (world.tick as f32 / crate::TICK_HZ * 1.1).sin() * 26.0 * if self.away { 1.0 } else { 0.0 };
        let place = Vec2::new(at.x, at.z) + way.perp() * (self.side + weave) + way * (self.s - self.s.clamp(0.0, e.road.length()));
        // What it would run into in the next seconds, and where it goes to.
        let ahead = if vel.length() > 5.0 { vel.normalize() } else { (place - here).normalize_or(way) };
        let (limit, floor) = lookout(world, ground, b.pos, ahead, 420.0, (vel.length() * 5.0).clamp(70.0, 160.0));
        let floor = floor.max(ground.about(place.x, place.y)).max(ground.height(b.pos.x, b.pos.z));
        // More than the lookout asks for, or it would wait there for ever.
        let want_alt = (at.y + self.up).max(floor + CLEARANCE + 2.0) + 1.95;
        let desired = (way * self.pace + ((place - here) * 0.3).clamp_length_max(24.0)).clamp_length_max(limit.min(CRUISE_SPEED));
        let err = desired - vel;
        let fwd = Vec2::new(b.forward().x, b.forward().z).normalize_or(Vec2::NEG_Y);
        let turn = wrap(self.nose.x.atan2(-self.nose.y) - b.heading());
        input.pedals = helm.turn(turn * 1.3).clamp(-0.7, 0.7);
        steer(world, (-err.dot(fwd) * 0.022).clamp(-0.24, 0.24), (err.dot(fwd.perp()) * 0.04).clamp(-0.30, 0.30), want_alt, false, input);
    }
}

/// How the nose is turned. A person at the gun aims from an aircraft that keeps
/// still: small errors are left, and it swings slowly, but for a gunner who
/// looks past the edge of their arc it turns that way.
#[derive(Clone, Copy, Debug)]
struct Helm { person: bool, urge: f32 }

impl Helm {
    fn turn(&self, wants: f32) -> f32 {
        if !self.person { return wants; }
        if self.urge.abs() > 0.06 { return self.urge * 0.65; }
        (wants - wants.clamp(-0.55, 0.55)).clamp(-0.28, 0.28)
    }
}

/// Which way a person at the gun would have it turn, -1 to 1: from this far
/// aside, radians, more and more to the edge of their arc.
fn urge(world: &World) -> f32 {
    const FROM: f32 = 1.0;
    if world.computers[Seat::Gunner.index()] || !world.systems.ac() { return 0.0; }
    let a = world.gunner_line(1.0).0.x;
    ((a.abs() - FROM) / (crate::AZIMUTH_LIMIT - 0.15 - FROM)).clamp(0.0, 1.0).copysign(a)
}

/// Where the pilot hangs over the town, for whoever aims the gun: a place from
/// which one enemy is in plain sight over the roofs. It keeps to that one, and to
/// that place while it is good.
#[derive(Clone, Copy, Debug, Default)]
struct Perch {
    /// The enemy, and seconds since it was chosen.
    prey: Option<usize>,
    since: f32,
    /// The place, its height, and seconds that it has been no good.
    at: Option<(Vec2, f32)>,
    poor: f32,
    /// Where the computer's gunner had its chance and did not take it, because
    /// of the people there or what stands before it: others first.
    tried: Option<(Vec3, f32)>,
    away: bool,
    /// The next place to weigh and the best of this round.
    next: usize,
    best: Option<(f32, Vec2, f32)>,
}

impl Perch {
    const RINGS: [f32; 3] = [190.0, 260.0, 340.0];
    const UPS: [f32; 2] = [75.0, 110.0];
    const ROUND: usize = 20;

    /// The place, its height and what the nose is for; none away from the town.
    fn step(&mut self, world: &World, ground: &dyn Ground, dt: f32) -> Option<(Vec2, f32, Vec2)> {
        let city = world.plan.city.as_ref()?;
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        let here = flat(world.body.pos);
        let middle = flat(world.plan.objective);
        if lead(world).is_some() || here.distance(middle) > CIRCLE + 700.0 { *self = Self::default(); return None; }
        self.since += dt;
        // Whoever the gunner aims near, or else the nearest; not a new one every moment.
        let person = !world.computers[Seat::Gunner.index()];
        let line = world.body.rot * crate::turret_direction(world.gunner_line(1.0).0);
        if !person && !city.hold_fire() && self.since > 22.0 && let Some(k) = self.prey { self.tried = Some((world.plan.targets[k].pos, world.clock())); }
        let cost = |k: usize| {
            let t = &world.plan.targets[k];
            if !t.alive() || !world.fresh(k) || flat(t.pos).distance(middle) > CIRCLE + 650.0 { return None; }
            let aside = if person { line.angle_between(t.centre() - world.body.point(crate::TADS)) } else { 0.0 };
            let gun = if t.kind == crate::mission::TargetKind::Aa && !city.hold_fire() { 0.4 } else { 1.0 };
            if self.tried.is_some_and(|(p, when)| p.distance(t.pos) < 40.0 && world.clock() - when < 30.0) { return None; }
            Some((t.pos.distance(world.body.pos) + 80.0) * (1.0 + aside) * gun)
        };
        let first = (0..world.plan.targets.len()).filter_map(|k| Some((cost(k)?, k))).min_by(|a, b| a.0.total_cmp(&b.0));
        let stays = self.prey.and_then(cost).is_some_and(|now| self.since < 7.0 || first.is_none_or(|f| f.0 * 1.7 > now));
        if !stays && self.prey != first.map(|f| f.1) {
            // The place may do for the next one as well: `poor` tells.
            (self.prey, self.since, self.next, self.best, self.poor) = (first.map(|f| f.1), 0.0, 0, None, 0.0);
        }
        // Nobody to shoot at: slowly round it all, so that they see into every street in turn.
        let Some(k) = self.prey.filter(|_| !city.hold_fire()) else {
            let round = Vec2::from_angle(CIRCLE_STEP).rotate((here - middle).normalize_or(Vec2::Y));
            self.at = None;
            return Some((middle + round * CIRCLE, ground.about(middle.x, middle.y) + 115.0, middle));
        };
        let at = world.plan.targets[k].centre();
        // Shot at badly: back, higher and from side to side until that has worn off.
        // Not so far that nobody holds the soldiers off the square meanwhile.
        self.away = world.damage > if self.away { 0.2 } else { 0.35 };
        if self.away {
            let out = (here - flat(at)).normalize_or(Vec2::Y);
            let weave = (world.tick as f32 / crate::TICK_HZ * 0.9).sin() * 45.0;
            return Some((flat(at) + out * 430.0 + out.perp() * weave, at.y + 150.0, flat(at)));
        }
        let good = |p: Vec2, y: f32| {
            let far = p.distance(flat(at));
            (120.0..480.0).contains(&far) && crate::spotting::clear_line(world, ground, Vec3::new(p.x, y, p.y), at)
        };
        if let Some((p, y)) = self.at { self.poor = if good(p, y) { 0.0 } else { self.poor + dt }; }
        if self.at.is_none() || self.poor > 1.0 || self.next > 0 {
            // A place a tick.
            let k = self.next;
            let (ring, up) = (Self::RINGS[k / Self::ROUND % Self::RINGS.len()], Self::UPS[k / Self::ROUND / Self::RINGS.len()]);
            let p = flat(at) + Vec2::from_angle(k as f32 / Self::ROUND as f32 * std::f32::consts::TAU) * ring;
            let roofs = [Vec2::ZERO, Vec2::X * 22.0, Vec2::X * -22.0, Vec2::Y * 22.0, Vec2::Y * -22.0].iter().map(|o| ground.about(p.x + o.x, p.y + o.y)).fold(f32::MIN, f32::max);
            let y = (at.y + up).max(roofs + CLEARANCE + 12.0);
            let look = flat(at) - p;
            let swing = wrap(look.x.atan2(-look.y) - world.body.heading()).abs();
            let mut cost = p.distance(here) / 80.0 + (ring - 230.0).abs() / 120.0 + swing * 0.8 + (y - at.y - 90.0).max(0.0) / 30.0 + if good(p, y) { 0.0 } else { 7.0 };
            for (j, t) in world.plan.targets.iter().enumerate() {
                if Some(j) != self.prey && t.alive() && world.fresh(j) { cost += ((150.0 - t.pos.distance(Vec3::new(p.x, y, p.y))) / 50.0).clamp(0.0, 2.0); }
                // Nor before the guns of others.
                if Some(j) != self.prey && t.alive() && world.fresh(j) && t.kind != crate::mission::TargetKind::Man && t.pos.distance(world.body.pos) < 700.0 && crate::spotting::clear_line(world, ground, Vec3::new(p.x, y, p.y), t.centre()) { cost += 0.7; }
            }
            if self.best.is_none_or(|b| cost < b.0) { self.best = Some((cost, p, y)); }
            self.next += 1;
            if self.next >= Self::ROUND * Self::RINGS.len() * Self::UPS.len() {
                (self.at, self.next, self.poor) = (self.best.take().map(|(_, p, y)| (p, y)), 0, 0.0);
            }
        }
        // Until it has found one it stays over where it is.
        let (p, y) = self.at.unwrap_or((here, world.body.pos.y.max(at.y + 75.0)));
        Some((p, y, flat(at)))
    }
}

fn visible(ground: &dyn Ground, from: Vec3, to: Vec3) -> bool {
    // Shells scatter: a line that only just clears a rise puts them into it.
    (1..24).all(|s| { let p = from.lerp(to, s as f32 / 24.0); p.y > ground.about(p.x, p.z) + 0.5 + (p.distance(to) * 0.008).min(3.0) })
}

/// Whether the gunner has something to shoot at: a live vehicle in clear
/// sight, well inside the gun's arc and its useful range.
pub fn in_the_gunners_arc(world: &World, ground: &dyn Ground) -> bool {
    let from = world.body.point(crate::TADS);
    world.plan.targets.iter().filter(|t| t.alive()).any(|t| {
        let to = t.centre() - from;
        let a = crate::angles(world.body.rot.inverse() * to);
        to.length() < 1800.0 && a.x.abs() < 1.2 && (crate::ELEVATION_LIMITS.0..crate::ELEVATION_LIMITS.1).contains(&a.y) && visible(ground, from, t.centre())
    })
}

fn wrap(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }

/// How the machine flies itself out of trouble: upright, slower and up.
pub(crate) fn recover(world: &World, ground: &dyn Ground) -> SeatInput {
    let mut input = SeatInput::default();
    let here = Vec2::new(world.body.pos.x, world.body.pos.z);
    fly(world, ground, Some((here, ground.height(here.x, here.y) + 40.0)), None, Helm { person: false, urge: 0.0 }, &mut input);
    input
}

/// Where the AI pilot is going and how high: the next waypoint, or the hold
/// point short of the objective (facing it) once past the route.
fn destination(world: &World) -> (Vec2, f32, Option<Vec2>) { destination_for(world, world.progress.waypoint) }

/// What the gunner has of it, to judge the pilot by: the nearest enemy within
/// 900 m of the car (azimuth from the nose, metres off, in plain sight), and the
/// same for the car.
pub fn seat_report(world: &World, ground: &dyn Ground) -> [Option<(f32, f32, bool)>; 2] {
    let from = world.body.point(crate::TADS);
    let seen = |t: &crate::mission::Target| {
        let to = t.centre() - from;
        (crate::angles(world.body.rot.inverse() * to).x, to.length(), visible(ground, from, t.centre()))
    };
    let car = world.plan.escort.as_ref().map(|e| &world.plan.targets[e.car]);
    [urgent(world).map(|k| seen(&world.plan.targets[k])), car.map(seen)]
}

/// How near the car somebody has to be to go after them, metres.
const CONCERNS: f32 = 520.0;

fn concern(world: &World, t: &crate::mission::Target, car: Vec3, more: f32) -> bool { world.plan.column.is_some() || t.pos.distance(car) < CONCERNS + more }

/// How far off somebody is as a danger to the car: rockets and guns on wheels
/// count as nearer than men who wait.
fn danger(world: &World, t: &crate::mission::Target, car: Vec3) -> f32 {
    use crate::mission::TargetKind::*;
    // In the column: who hits the aircraft, near it. Armour while there is a missile for it.
    if world.plan.column.is_some() { return (t.pos.distance(world.body.pos) + 60.0) * match t.kind { Rocket => 0.5, Pickup => 0.6, Armour => if world.missiles_left > 0 { 0.45 } else { 1.6 }, Man => 2.0, _ => 1.0 }; }
    t.pos.distance(car) * match t.kind { crate::mission::TargetKind::Man => 1.0, crate::mission::TargetKind::Rocket => 0.25, _ => 0.4 }
}

/// Whom of those after the car to deal with first: who is at it, then who
/// waits for it down the road.
fn urgent(world: &World) -> Option<usize> {
    let car = lead(world)?.at;
    world.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && world.fresh(*k) && concern(world, t, car, 0.0)).map(|(k, t)| (k, danger(world, t, car))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
}

/// The middle of the vehicles still standing, or the objective.
pub fn quarry(world: &World) -> Vec2 {
    if lead(world).is_some() { return destination_for(world, usize::MAX).2.unwrap_or_default(); }
    let (sum, n) = world.plan.targets.iter().filter(|t| t.alive()).fold((Vec2::ZERO, 0.0), |(s, n), t| (s + Vec2::new(t.pos.x, t.pos.z), n + 1.0));
    if n > 0.0 { sum / n } else { Vec2::new(world.plan.objective.x, world.plan.objective.z) }
}

/// How far from what it circles over the town the AI pilot stays, metres, and
/// how far ahead on that circle it steers, radians.
const CIRCLE: f32 = 240.0;
const CIRCLE_STEP: f32 = 0.35;

/// How badly the aircraft is shot at over the town, 0 to 1.
fn hurt_in_town(world: &World) -> f32 { if world.plan.city.is_none() || world.hold_fire() { 0.0 } else { ((world.damage - 0.2) / 0.2).clamp(0.0, 1.0) } }

fn destination_for(world: &World, waypoint: usize) -> (Vec2, f32, Option<Vec2>) {
    let here = Vec2::new(world.body.pos.x, world.body.pos.z);
    if let Some(e) = &world.plan.escort {
        // Behind and beside whoever is the most urgent, so that they lie ahead.
        let (at, way) = e.road.at(e.s);
        let (prey, back) = urgent(world).map_or((Vec2::new(at.x, at.z) + way * 250.0, 420.0), |k| {
            let t = world.plan.targets[k].pos;
            (Vec2::new(t.x, t.z), 330.0)
        });
        // Shot at badly it backs off, higher, until that has worn off.
        let hurt = ((world.damage - 0.15) / 0.3).clamp(0.0, 1.0);
        return (prey - way * (back + 260.0 * hurt) + way.perp() * 110.0, 45.0 + 40.0 * hurt, Some(prey));
    }
    if let Some(l) = &world.plan.lesson {
        // Beside the test car, with what it is about before the nose.
        let at = l.subject(&world.plan.targets);
        let (at, car) = (Vec2::new(at.x, at.z), Vec2::new(world.plan.objective.x, world.plan.objective.z));
        let out = (here - car).normalize_or(Vec2::Y);
        return (car + out * 170.0, 45.0, Some(at));
    }
    if let Some(c) = lead(world) {
        // On the road before them, facing them.
        let at = c.road.at((c.s + 560.0).min(c.road.length())).0;
        return (Vec2::new(at.x, at.z), 55.0, Some(Vec2::new(c.at.x, c.at.z)));
    }
    let obj = Vec2::new(world.plan.objective.x, world.plan.objective.z);
    // Slowly round the town, over the roofs, so that the gunner sees into
    // every street in turn; closer round whoever was made out.
    if world.plan.city.is_some() && here.distance(obj) < CIRCLE + 900.0 {
        let prey = world.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && (world.fresh(*k) || world.intel[*k].called) && !world.hold_fire())
            .map(|(_, t)| (Vec2::new(t.pos.x, t.pos.z), t.kind == crate::mission::TargetKind::Aa)).min_by(|a, b| b.1.cmp(&a.1).then(a.0.distance(here).total_cmp(&b.0.distance(here)))).map(|p| p.0);
        let middle = prey.unwrap_or(obj);
        let out = (here - middle).normalize_or(Vec2::Y);
        // Shot at badly it goes out of reach of the rifles until that has worn off.
        let hurt = hurt_in_town(world);
        return (middle + Vec2::from_angle(CIRCLE_STEP).rotate(out) * (if prey.is_some() { CIRCLE * 0.75 } else { CIRCLE } + 330.0 * hurt), 105.0 + 30.0 * hurt, Some(middle));
    }
    let last = world.plan.waypoints.len().saturating_sub(1);
    let wp = waypoint.min(last);
    let heading_to_obj = wp == last || here.distance(obj) < STANDOFF + 600.0;
    if heading_to_obj {
        let from = world.plan.waypoints.get(last.saturating_sub(1)).map_or(Vec2::new(world.plan.base.x, world.plan.base.z), |w| Vec2::new(w.pos.x, w.pos.z));
        let back = (from - obj).normalize_or(Vec2::Y);
        return (obj + back * STANDOFF, HOLD_AGL, Some(obj));
    }
    let w = world.plan.waypoints[wp].pos;
    (Vec2::new(w.x, w.z), CRUISE_AGL, None)
}

/// Where the AI pilot holds to engage, and the point it faces (the objective).
pub fn hold_point(world: &World) -> (Vec2, Vec2) {
    let (at, _, face) = destination_for(world, usize::MAX);
    (at, face.unwrap_or(at))
}

/// The search for where to hold to engage: the default hold point if the
/// targets can be seen from low down there, else the spot round them (400 to
/// 1500 m out) that sees them from the least height, on the side it comes
/// `from`: the way there never leads over the targets, whose middle is
/// `face`. The sight line clears the ground by 20 m. It weighs one spot at a
/// time ([`HoldSearch::step`]), as each asks for some fifty heights.
#[derive(Clone, Debug)]
pub struct HoldSearch { from: Vec2, face: Vec2, next: usize, best: (f32, Vec2, f32) }

impl HoldSearch {
    const RINGS: [f32; 6] = [400.0, 520.0, 680.0, 900.0, 1200.0, 1500.0];
    const ROUND: usize = 24;

    pub fn new(from: Vec2, face: Vec2) -> Self { Self { from, face, next: 0, best: (f32::MAX, from, 0.0) } }

    /// Weigh the next spot. After the last one: the best and its altitude.
    pub fn step(&mut self, world: &World, ground: &dyn Ground) -> Option<(Vec2, f32)> {
        let (at, extra) = match self.next.checked_sub(1) {
            None => (hold_point(world).0, 0.0),
            Some(k) => {
                let r = Self::RINGS[k / Self::ROUND];
                let a = (k % Self::ROUND) as f32 / Self::ROUND as f32 * std::f32::consts::TAU;
                (self.face + Vec2::new(a.cos(), a.sin()) * r, 0.25 * (r - STANDOFF).max(0.0))
            }
        };
        let (cost, y) = self.weigh(world, ground, at);
        if cost + extra < self.best.0 { self.best = (cost + extra, at, y); }
        self.next += 1;
        (self.next > Self::RINGS.len() * Self::ROUND).then_some((self.best.1, self.best.2))
    }

    /// What holding `at` costs, and the altitude it takes.
    fn weigh(&self, world: &World, ground: &dyn Ground, at: Vec2) -> (f32, f32) {
        let (from, face) = (self.from, self.face);
        let obj = Vec3::new(face.x, ground.about(face.x, face.y), face.y);
        let low = ground.about(at.x, at.y) + 1.95 + 50.0;
        let mut y = low;
        for k in 1..24 {
            let t = k as f32 / 24.0;
            let p = at.lerp(face, t);
            // Over the treetops, but near the targets as low as the line gets.
            let clear = (0.05 * p.distance(face)).min(20.0);
            y = y.max((ground.about(p.x, p.y) + clear - obj.y * t) / (1.0 - t));
        }
        // Low over the ground, and not looking down so steeply that the gunner
        // would have to aim through their own instrument panel (about 9 degrees).
        // Nor close to an anti-aircraft gun that still fires.
        let guns = world.plan.targets.iter().filter(|t| t.alive() && t.kind == crate::mission::TargetKind::Aa).map(|t| Vec2::new(t.pos.x, t.pos.z));
        let near = guns.map(|g| (KEEP_CLEAR - g.distance(at)).max(0.0)).fold(0.0, f32::max);
        let price = near + (y - low) + 2.0 * (y - obj.y - 0.15 * at.distance(face)).max(0.0)
            + if visible(ground, Vec3::new(at.x, y, at.y), obj + Vec3::Y * 1.5) { 0.0 } else { 1000.0 };
        let leg = at - from;
        let t = ((face - from).dot(leg) / leg.length_squared().max(1.0)).clamp(0.0, 1.0);
        let way = 0.06 * leg.length() + if (from + leg * t).distance(face) < KEEP_OFF.min(from.distance(face) * 0.9) { 400.0 } else { 0.0 };
        (price + way, y)
    }
}

/// The whole [`HoldSearch`] at once: the point, `face` and the altitude.
pub fn find_hold(world: &World, ground: &dyn Ground, from: Vec2, face: Vec2) -> (Vec2, Vec2, f32) {
    let mut search = HoldSearch::new(from, face);
    loop { if let Some((at, y)) = search.step(world, ground) { return (at, face, y); } }
}

/// How fast it may fly from `from` along `dir` and still climb over what
/// stands there, and the highest ground within `near` metres ahead. Looks a rotor's width
/// or two to the sides as well.
fn lookout(world: &World, ground: &dyn Ground, from: Vec3, dir: Vec2, reach: f32, near: f32) -> (f32, f32) {
    let side = dir.perp() * 25.0;
    let (mut speed, mut floor) = (f32::MAX, f32::MIN);
    // A tower block fits between the points below.
    for h in world.plan.houses.near(from, from + Vec3::new(dir.x, 0.0, dir.y) * reach, 40.0).filter(|h| h.kind.tall()) {
        let to = Vec2::new(h.at.x - from.x, h.at.z - from.z);
        let (s, top) = (to.dot(dir), h.at.y + h.kind.size().1);
        if s < -30.0 || s > reach || to.dot(dir.perp()).abs() > 40.0 { continue; }
        if s <= near { floor = floor.max(top); }
        let up = top + CLEARANCE * 0.5 - from.y;
        if up > 0.0 { speed = speed.min(CLIMB * (s - 45.0).max(0.0) / up); }
    }
    for k in 1..=25 {
        let s = reach * k as f32 / 25.0;
        for lane in [-1.0f32, 0.0, 1.0] {
            let p = Vec2::new(from.x, from.z) + dir * s + side * lane;
            let h = ground.about(p.x, p.y);
            if s <= near { floor = floor.max(h); }
            let up = h + CLEARANCE - from.y;
            // The last stretch before it is not for climbing any more.
            if up > 0.0 { speed = speed.min(CLIMB * (s - 25.0).max(0.0) / up); }
        }
    }
    (speed, floor)
}

/// Fly towards the destination at cruise height, then stay round it (at
/// `hold`, when found, instead of the default hold point), the nose at what it
/// is `about` if that is known. It takes over
/// whatever attitude it is given, and never goes faster than it can climb
/// over the ground ahead.
fn fly(world: &World, ground: &dyn Ground, hold: Option<(Vec2, f32)>, about: Option<Vec2>, helm: Helm, input: &mut SeatInput) {
    let b = &world.body;
    let here = Vec2::new(b.pos.x, b.pos.z);
    let below = ground.height(b.pos.x, b.pos.z);
    let agl = b.pos.y - below - 1.95;
    // Once it knows where to hold it goes there, whatever ring it skipped.
    let (mut to, want_agl, face) = if hold.is_some() { destination_for(world, usize::MAX) } else { destination(world) };
    let hold = hold.filter(|_| face.is_some());
    if let Some((at, _)) = hold { to = at; }
    // Slide from side to side over the hold point.
    // Both the slide and the height kept there come in gradually: a switch
    // at some distance would send it to and fro across it.
    let there = 1.0 - crate::flight::smooth(WEAVE, WEAVE * 3.0, here.distance(to));
    if let Some(f) = face.filter(|_| lead(world).is_none() && world.plan.city.is_none() && world.plan.lesson.is_none()) {
        let phase = world.tick as f32 / crate::TICK_HZ / WEAVE_SECONDS * std::f32::consts::TAU;
        to += (f - to).normalize_or(Vec2::NEG_Y).perp() * WEAVE * there * phase.sin();
    }
    let off = to - here;
    let dist = off.length();
    let vel = Vec2::new(b.vel.x, b.vel.z);
    // Climb clear of the pad before moving off.
    let climbing_out = agl < 15.0 && world.progress.phase == crate::mission::Phase::StartUp || agl < 12.0 && b.vel.length() < 5.0;
    let way = off.normalize_or(Vec2::NEG_Y);
    let near = (vel.length() * 10.0).clamp(60.0, 400.0);
    let (mut limit, mut floor) = lookout(world, ground, b.pos, way, dist.clamp(150.0, LOOKOUT), near);
    if vel.length() > 4.0 {
        let (l, f) = lookout(world, ground, b.pos, vel.normalize(), LOOKOUT, near);
        limit = limit.min(l);
        floor = floor.max(f);
    }
    let floor = floor.max(below);
    // Through the rings on the way; near the hold as high as the sight line
    // to the targets needs, and that height it keeps.
    let want_alt = match (hold, world.plan.waypoints.get(world.progress.waypoint)) {
        (Some((at, alt)), _) if here.distance(at) < 800.0 => alt.max(floor + (below - floor) * there + 1.95 + 35.0),
        (None, Some(ring)) if face.is_none() => ring.pos.y.max(floor + 1.95 + CLEARANCE),
        _ => floor + 1.95 + want_agl,
    };
    let fwd3 = b.forward();
    let fwd = Vec2::new(fwd3.x, fwd3.z).normalize_or(Vec2::NEG_Y);
    let right = Vec2::new(-fwd.y, fwd.x);
    let v_f = vel.dot(fwd);
    // Speed: slow down to arrive, for ground in the way and for a turn.
    let astray = wrap(off.x.atan2(-off.y) - b.heading()).abs();
    let turning = if dist > 200.0 && astray > 0.9 { 18.0 } else { CRUISE_SPEED };
    let speed = if climbing_out { 0.0 } else { if face.is_some() { (dist * 0.06).max(30.0 * hurt_in_town(world) * (dist / 80.0).min(1.0)) } else { CRUISE_SPEED }.min(turning).min(limit) };
    // With the car it keeps the car's pace.
    let pace = lead(world).filter(|_| !climbing_out).map_or(Vec2::ZERO, |e| e.road.at(e.s).1 * e.speed);
    let desired = (way * speed + pace).clamp_length_max(limit.min(CRUISE_SPEED));
    let err = desired - vel;
    let (err_f, err_r) = (err.dot(fwd), err.dot(right));
    // Heading: along the track when far, at the targets when near them, so
    // that the gunner always has them ahead.
    let prey = about.unwrap_or_else(|| quarry(world)) - here;
    let track = match face {
        Some(_) if about.is_some() && dist < 450.0 => prey.x.atan2(-prey.y),
        Some(_) if dist < 250.0 || prey.length() < 1300.0 && prey.normalize_or(Vec2::NEG_Y).dot(way) > 0.5 => prey.x.atan2(-prey.y),
        Some(_) if lead(world).is_some() && prey.length() < 1300.0 && dist < 500.0 => prey.x.atan2(-prey.y),
        _ if dist > 60.0 => off.x.atan2(-off.y),
        _ => b.heading(),
    };
    let turn = wrap(track - b.heading());
    // Near what it is about the nose is the gunner's.
    let serves = about.is_some() && dist < 450.0;
    // Bank and pitch to fly at.
    let bank = if serves {
        input.pedals = helm.turn(turn * 1.3).clamp(-0.7, 0.7);
        (err_r * 0.05).clamp(-0.26, 0.26)
    } else if v_f > 15.0 {
        // Bank into the turn; the SAS coordinates it.
        input.pedals = 0.0;
        ((turn * 1.2).clamp(-0.5, 0.5) + (err_r * 0.02).clamp(-0.1, 0.1)).clamp(-0.55, 0.55)
    } else {
        input.pedals = (turn * 1.6).clamp(-1.0, 1.0);
        (err_r * 0.062).clamp(-0.31, 0.31)
    };
    // Pitch for speed: nose down to go, up to stop.
    let pitch = (-err_f * 0.025).clamp(-0.24, 0.26);
    steer(world, pitch, bank, want_alt, climbing_out, input);
}

/// The stick and the lever for this pitch and bank at that altitude.
fn steer(world: &World, pitch: f32, bank: f32, want_alt: f32, climbing_out: bool, input: &mut SeatInput) {
    let b = &world.body;
    let v_f = Vec2::new(b.vel.x, b.vel.z).dot(Vec2::new(b.forward().x, b.forward().z).normalize_or(Vec2::NEG_Y));
    // The stick turns the mast towards where it should point, the short way
    // round, also from upside down.
    let mast = Quat::from_rotation_y(-b.heading()) * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(-bank) * Vec3::Y;
    let u = b.rot.inverse() * mast;
    let lean = Vec2::new(u.x, -u.z);
    let lean = if u.y < 0.0 { lean.normalize_or(Vec2::X) } else { lean };
    input.cyclic = (lean * Vec2::new(1.8 / crate::flight::ROLL_RATE, 1.6 / crate::flight::PITCH_RATE)).clamp_length_max(1.0);
    // Collective: a vertical speed for the height error, trimmed to hover.
    let want_vy = ((want_alt - b.pos.y) * 0.35).clamp(if b.pos.y - want_alt > 25.0 { -9.0 } else { -4.0 }, if climbing_out { 3.0 } else { 14.0 });
    let target = world.frame.hover_collective + (want_vy - b.vel.y) * 0.06 - (v_f.abs() / 40.0).min(1.0) * 0.06;
    // Power only helps with the rotor over the cabin.
    let target = if b.up().y < 0.2 { 0.05 } else { target / b.up().y.max(0.6) };
    input.collective = world.stick_for(target.clamp(0.05, 0.98));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Flat;
    use crate::mission::Phase;
    use crate::TICK_HZ;

    /// Its head rests, sweeps and flicks to both sides, until there is an enemy.
    #[test]
    fn a_gunner_with_nothing_to_shoot_at_looks_round() {
        let mut w = World::on_flat(100.0);
        for t in &mut w.plan.targets { t.present = false; }
        let (mut crew, g) = (Crew::new(), Flat(100.0));
        let dt = 1.0 / crate::TICK_HZ;
        let (mut last, mut reach, mut still, mut fast) = (Vec2::ZERO, Vec2::ZERO, 0, 0);
        for _ in 0..(60.0 / dt) as usize {
            let now = crate::angles(crew.input(&w, Seat::Gunner, &g, dt).look);
            let rate = now.distance(last) / dt;
            assert!(rate < 9.0, "no jumps: {rate}");
            (still, fast) = (still + i32::from(rate < 0.05), fast + i32::from(rate > 2.5));
            reach = Vec2::new(reach.x.min(now.x), reach.y.max(now.x));
            last = now;
        }
        assert!(reach.x < -0.6 && reach.y > 0.6, "both sides: {reach}");
        assert!(still > 1800 && fast > 40, "rests {still} and quick looks {fast}");
        // An enemy it has made out has its whole attention.
        w.body.pos.y += 40.0;
        let t = &mut w.plan.targets[0];
        t.present = true;
        t.put(w.body.pos + Vec3::new(350.0, 0.0, -350.0), 0.0, 0.0);
        w.tell(0);
        w.intel[0].since = 5.0;
        for _ in 0..120 { crew.input(&w, Seat::Gunner, &g, dt); }
        let to = w.body.rot.inverse() * (w.plan.targets[0].centre() - w.body.point(w.eye(Seat::Gunner)));
        assert!(crew.input(&w, Seat::Gunner, &g, dt).look.angle_between(to) < 0.03);
    }

    /// A person burnt an engine and left the seat: the AI pilot takes the
    /// lever back and starts it properly.
    #[test]
    fn an_ai_pilot_recovers_from_a_hot_start() {
        let g = Flat(100.0);
        let mut w = World::on_flat(100.0);
        let mut pilot = Crew::new();
        let mut burnt = false;
        for _ in 0..(180.0 * TICK_HZ) as usize {
            let mut i = pilot.input(&w, Seat::Pilot, &g, 1.0 / TICK_HZ);
            if !burnt && w.systems.engines[0].state == EngineState::Cranking {
                i.press = w.cockpit.find(Seat::Pilot, "lever1");
                burnt = true;
            }
            w.tick([i, SeatInput::default()], &g);
            // The gunner's displays, so that the checklist moves on.
            w.systems.mfd[1] = [true; 2];
        }
        assert!(burnt);
        assert_eq!(w.systems.engines[0].state, EngineState::Running);
    }

    /// An AI pilot does the whole cold start alone (the gunner's displays by
    /// an AI gunner) and flies the route to the hold point.
    #[test]
    fn an_ai_crew_starts_up_and_flies_to_the_objective() {
        let g = Flat(100.0);
        let mut w = World::on_flat(100.0);
        let (mut pilot, mut gunner) = (Crew::new(), Crew::new());
        let dt = 1.0 / TICK_HZ;
        let mut airborne_at = None;
        for tick in 0..(600.0 * TICK_HZ) as usize {
            let input = [pilot.input(&w, Seat::Pilot, &g, dt), gunner.input(&w, Seat::Gunner, &g, dt)];
            w.tick(input, &g);
            assert!(!w.crashed, "crashed at {:.0} s: {}", tick as f32 * dt, w.state_json());
            if airborne_at.is_none() && w.progress.phase == Phase::Transit { airborne_at = Some(tick as f32 * dt); }
            if matches!(w.progress.phase, Phase::Engage | Phase::Complete) && w.body.vel.length() < 3.0 { break; }
        }
        let airborne = airborne_at.expect("never lifted off");
        assert!(airborne < 180.0, "lift-off after {airborne:.0} s");
        assert!(w.progress.done.iter().all(|d| *d), "checklist: {:?}", w.progress.done);
        assert!(w.progress.reached[..w.plan.waypoints.len() - 1].iter().all(|r| *r), "missed a ring: {}", w.state_json());
        // On flat ground the hold sees the targets from far out: the AI
        // gunner may have finished them on the way in.
        assert!(matches!(w.progress.phase, Phase::Engage | Phase::Complete), "{}", w.state_json());
        let agl = w.body.pos.y - 100.0;
        assert!(agl > 40.0, "holding at {agl:.0} m");
    }

    /// Alps to fly in: ridges of 300 m, with slopes of up to about 45 degrees.
    struct Alps;
    impl Ground for Alps {
        fn height(&self, x: f32, z: f32) -> f32 {
            let pad = crate::flight::smooth(150.0, 700.0, x.hypot(z));
            let ridge = |v: f32| 1.0 - v.sin().abs();
            100.0 + pad * (260.0 * ridge(x / 420.0 + (z / 900.0).sin()) + 160.0 * ridge(z / 330.0 + (x / 700.0).cos()))
        }
    }

    fn in_the_alps() -> World {
        let g = Alps;
        let def = crate::mission::Definition::read(crate::MISSION_SOURCE).unwrap();
        let frame = crate::flight::Airframe::default();
        let plan = crate::mission::Plan::place(&def, Vec3::new(0.0, 100.0 - frame.wheels[0].y, 0.0), 0.0, |x, z| g.height(x, z));
        World::new(crate::cockpit::Cockpit::read(crate::COCKPIT_SOURCE).unwrap(), plan).hot()
    }

    /// With nobody shooting for it (a person in the gunner's seat who looks
    /// about), the AI pilot crosses the ridges, gets to the objective and
    /// stays there, undamaged by the ground.
    #[test]
    fn an_ai_pilot_crosses_the_alps_and_stays_near_the_objective() {
        let g = Alps;
        let mut w = in_the_alps();
        w.systems.park_brake = false;
        w.flying = Some(Seat::Pilot);
        let mut pilot = Crew::new();
        let dt = 1.0 / TICK_HZ;
        let (mut arrived, mut low) = (None, f32::MAX);
        let (mut engaged, mut served) = (0.0f32, 0.0f32);
        for tick in 0..(600.0 * TICK_HZ) as usize {
            let i = pilot.input(&w, Seat::Pilot, &g, dt);
            w.tick([i, SeatInput::default()], &g);
            assert!(!w.crashed, "crashed at {:.0} s: {}", tick as f32 * dt, w.state_json());
            let away = Vec2::new(w.body.pos.x - w.plan.objective.x, w.body.pos.z - w.plan.objective.z).length();
            if w.progress.phase == Phase::Transit { low = low.min(if tick > 3600 { w.body.pos.y - g.height(w.body.pos.x, w.body.pos.z) } else { f32::MAX }); }
            if arrived.is_none() && w.progress.phase == Phase::Engage && w.body.vel.length() < 12.0 { arrived = Some(tick as f32 * dt); }
            if w.progress.phase == Phase::Engage {
                engaged += dt;
                if in_the_gunners_arc(&w, &g) { served += dt; }
                assert!(away > 250.0, "flew over the targets");
            }
            if arrived.is_some_and(|t| tick as f32 * dt > t + 60.0) { assert!(away < 1500.0, "{away:.0} m away"); }
        }
        let arrived = arrived.expect("never got there");
        assert!(arrived < 300.0, "after {arrived:.0} s");
        assert!(low > 15.0, "passed {low:.0} m over a ridge");
        assert!(served > engaged * 0.85, "targets in the gunner's arc {served:.0} of {engaged:.0} s");
    }

    /// Whatever attitude a person leaves the aircraft in, with the controls
    /// let go too, the AI pilot takes over and rights it.
    #[test]
    fn an_ai_pilot_takes_over_from_any_attitude() {
        let g = Alps;
        for k in 0..12 {
            let mut w = in_the_alps();
            let a = k as f32 / 12.0 * std::f32::consts::TAU;
            w.body.pos = Vec3::new(900.0, g.height(900.0, -300.0) + 160.0, -300.0);
            w.body.rot = Quat::from_rotation_y(a) * Quat::from_rotation_z(a) * Quat::from_rotation_x(0.6 * a.cos());
            w.body.vel = w.body.forward() * 30.0;
            w.on_ground = false;
            w.centre = 1.0;
            w.controls.collective = w.frame.hover_collective;
            for d in &mut w.progress.done { *d = true; }
            w.progress.phase = Phase::Transit;
            w.flying = None;
            let mut pilot = Crew::new();
            for tick in 0..(40.0 * TICK_HZ) as usize {
                let i = pilot.input(&w, Seat::Pilot, &g, 1.0 / TICK_HZ);
                w.tick([i, SeatInput::default()], &g);
                assert!(!w.crashed, "attitude {k}, after {:.1} s: {}", tick as f32 / TICK_HZ, w.state_json());
            }
            assert_eq!(w.flying, Some(Seat::Pilot));
            assert!(w.body.up().y > 0.7, "{}", w.state_json());
        }
    }

    /// Over the objective, an AI gunner clears it with the gun.
    #[test]
    fn an_ai_gunner_destroys_the_objective() {
        let g = Flat(100.0);
        let mut w = World::on_flat(100.0).hot();
        let obj = w.plan.objective;
        w.body.pos = obj + Vec3::new(0.0, 90.0, 900.0);
        w.body.rot = glam::Quat::IDENTITY;
        w.on_ground = false;
        w.controls.collective = w.frame.hover_collective;
        w.centre = 1.0;
        w.flying = Some(Seat::Pilot);
        let (mut pilot, mut gunner) = (Crew::new(), Crew::new());
        let dt = 1.0 / TICK_HZ;
        for _ in 0..(240.0 * TICK_HZ) as usize {
            let input = [pilot.input(&w, Seat::Pilot, &g, dt), gunner.input(&w, Seat::Gunner, &g, dt)];
            w.tick(input, &g);
            assert!(!w.crashed, "{}", w.state_json());
            if w.progress.phase == Phase::Complete { break; }
        }
        let left = w.plan.targets.iter().filter(|t| t.alive()).count();
        assert_eq!(left, 0, "{left} vehicles left: {}", w.state_json());
    }
}
