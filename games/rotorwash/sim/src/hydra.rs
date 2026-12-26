//! Hydra 70 rockets: unguided, aimed with the whole aircraft, fired in a ripple
//! from the pods under the stub wings as long as the trigger is held.
use crate::cockpit::Seat;
use crate::flight::{self, Ground};
use crate::mission::TargetKind;
use crate::{Event, World, TICK_HZ};
use glam::Vec3;
use serde::Serialize;

/// What the pilot's trigger lets go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Weapon { #[default] Hellfire, Hydra }

/// Two pods of nineteen.
pub const HYDRAS: u32 = 38;
/// Seconds between two rockets of a ripple.
const RIPPLE: f32 = 0.11;
/// How it leaves the tube, how long the motor burns and what that gives, m/s
/// and m/s2: at burnout it does about 600 m/s.
const KICK: f32 = 45.0;
const BURN: f32 = 1.05;
const THRUST: f32 = 540.0;
/// What the air takes off once the motor is out, per second.
const DRAG: f32 = 0.22;
/// Seconds until it bursts by itself.
const FUSE: f32 = 6.0;
/// How far off a rocket goes, radians either way.
const SPREAD: f32 = 0.004;
/// Whatever has its outside this near to where one bursts is gone; past it the
/// harm fades out over so many metres more, and two near misses do it too.
const KILLS: f32 = 5.0;
const FADES: f32 = 6.0;
/// Armour takes two of them on its plates, and feels little of one beside it.
const ON_ARMOUR: f32 = 0.55;
/// A pod's mouth, body frame, right side.
const POD: Vec3 = Vec3::new(1.35 * flight::MODEL_SCALE, -0.30 * flight::MODEL_SCALE, -0.35 * flight::MODEL_SCALE);

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Hydra { pub pos: Vec3, pub prev: Vec3, pub vel: Vec3, pub age: f32 }

impl Hydra {
    fn leaving(pos: Vec3, carried: Vec3, dir: Vec3) -> Self { Self { pos, prev: pos, vel: carried + dir * KICK, age: 0.0 } }
    pub fn burning(&self) -> bool { self.age < BURN }
    fn step(&mut self, dt: f32) {
        self.prev = self.pos;
        let dir = self.vel.normalize_or(Vec3::NEG_Z);
        self.vel += if self.burning() { dir * THRUST * dt } else { -self.vel * DRAG * dt };
        self.vel.y -= flight::GRAVITY * dt;
        self.pos += self.vel * dt;
        self.age += dt;
    }
}

impl World {
    pub(crate) fn hydras(&mut self, change: bool, fire: bool, ground: &dyn Ground, dt: f32) {
        if change && self.flying == Some(Seat::Pilot) {
            self.weapon = if self.weapon == Weapon::Hellfire { Weapon::Hydra } else { Weapon::Hellfire };
            self.events.push(Event::Armed { weapon: self.weapon });
        }
        self.ripple = (self.ripple - dt).max(0.0);
        let up = self.flying == Some(Seat::Pilot) && self.systems.ac() && !self.on_ground && !self.crashed && self.weapon == Weapon::Hydra;
        if up && fire && self.hydras_left > 0 && self.ripple == 0.0 {
            self.ripple = RIPPLE;
            self.hydras_left -= 1;
            let side = if self.hydras_left % 2 == 0 { 1.0 } else { -1.0 };
            let off = Vec3::new(self.random() - 0.5, self.random() - 0.5, self.random() - 0.5) * 2.0 * SPREAD;
            let pos = self.body.point(POD * Vec3::new(side, 1.0, 1.0));
            self.hydras.push(Hydra::leaving(pos, self.body.vel, (self.body.forward() + off).normalize()));
            self.events.push(Event::Hydra { pos });
        }
        self.hydra_aim = up.then(|| self.hydra_falls(ground));
        let mut i = 0;
        while i < self.hydras.len() {
            self.hydras[i].step(dt);
            let r = self.hydras[i];
            let Some(pos) = self.meets(&r, ground).or((r.age > FUSE).then_some(r.pos)) else { i += 1; continue };
            self.hydras.swap_remove(i);
            self.hydra_bursts(pos);
        }
    }

    /// Where a rocket's last step ended: a wall, a vehicle, a man or the ground.
    fn meets(&self, r: &Hydra, ground: &dyn Ground) -> Option<Vec3> {
        let walls = self.plan.houses.walls(&self.plan.bridges, r.prev, r.pos, 0.0).filter_map(|b| b.enter(r.prev, r.pos));
        let bodies = self.plan.targets.iter().filter(|t| if t.kind == TargetKind::Man { t.standing() } else { t.present }).filter_map(|t| t.enter(r.prev, r.pos));
        let above = |p: Vec3| p.y - ground.height(p.x, p.z);
        let soil = (above(r.pos) <= 0.0).then(|| { let h = above(r.prev).max(0.0); h / (h - above(r.pos)).max(1e-3) });
        walls.chain(bodies).chain(soil).reduce(f32::min).map(|t| r.prev.lerp(r.pos, t))
    }

    /// Where a rocket fired now comes down, midway between the pods.
    fn hydra_falls(&self, ground: &dyn Ground) -> Vec3 {
        let mut r = Hydra::leaving(self.body.point(POD * Vec3::new(0.0, 1.0, 1.0)), self.body.vel, self.body.forward());
        let below = |p: Vec3| ground.holds(p);
        while r.age < FUSE {
            let from = r.pos;
            // The ground is only asked every so many steps: that is the cost.
            for _ in 0..4 { r.step(1.0 / TICK_HZ); }
            if below(r.pos) {
                let (mut a, mut b) = (from, r.pos);
                for _ in 0..5 { let m = (a + b) * 0.5; if below(m) { b = m; } else { a = m; } }
                return b;
            }
        }
        r.pos
    }

    pub(crate) fn hydra_bursts(&mut self, pos: Vec3) {
        self.events.push(Event::RocketBurst { pos });
        self.crumble(pos, crate::ruin::ROCKET);
        self.among_people(pos, true, true);
        self.blast_trees(pos, crate::timber::ROCKET);
        for (k, t) in self.plan.targets.iter_mut().enumerate().filter(|(_, t)| t.alive()) {
            let d = t.clear(pos);
            let harm = (1.0 - (d - KILLS) / FADES).clamp(0.0, 1.0);
            if harm == 0.0 { continue; }
            // Steel takes a near miss, a man does not.
            t.health -= match t.kind {
                TargetKind::Armour => if d < 0.6 { ON_ARMOUR } else if d < 3.0 { 0.2 } else { 0.0 },
                _ if d < KILLS => 1.2,
                TargetKind::Man => harm * 1.6,
                _ => harm * 0.8,
            };
            if t.alive() { continue; }
            if t.kind == TargetKind::Man { self.events.push(Event::Felled { target: k, from: pos, force: (1.25 - d / 8.0).max(0.1) }); }
            self.events.push(Event::Destroyed { target: k });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{flight::Body, SeatInput};
    struct Flat;
    impl Ground for Flat { fn height(&self, _: f32, _: f32) -> f32 { 0.0 } }

    /// The cross tells where they come down, also flying fast with the nose
    /// off the way it goes, and the ripple goes on while the trigger is held.
    #[test]
    fn rockets_come_down_at_the_cross() {
        for vel in [Vec3::ZERO, Vec3::new(18.0, 0.0, -55.0)] {
            let mut w = World::on_flat(0.0).hot();
            w.body = Body::parked(Vec3::new(3000.0, 120.0, 3000.0), 0.0);
            w.body.rot = glam::Quat::from_rotation_x(-0.12);
            w.body.vel = vel;
            (w.on_ground, w.flying) = (false, Some(Seat::Pilot));
            let mut input = [SeatInput::default(); 2];
            input[0].weapon = true;
            w.tick(input, &Flat);
            assert_eq!(w.weapon, Weapon::Hydra);
            input[0] = SeatInput { fire: true, ..Default::default() };
            let aim = w.hydra_aim.expect("a cross");
            w.tick(input, &Flat);
            assert_eq!((w.hydras.len(), w.hydras_left, w.missiles.len()), (1, HYDRAS - 1, 0));
            input[0].fire = false;
            let burst = (0..800).find_map(|_| { w.tick(input, &Flat); w.events.iter().find_map(|e| match e { Event::RocketBurst { pos } => Some(*pos), _ => None }) }).expect("it bursts");
            let range = aim.distance(Vec3::new(3000.0, 120.0, 3000.0));
            assert!(range > 500.0 && range < 2500.0, "{range} m");
            // Along the ground a small angle is a long way: judge across and by angle.
            let from = Vec3::new(3000.0, 120.0, 3000.0);
            assert!((aim - from).angle_between(burst - from) < 0.016, "{burst} for {aim}");
        }
        let mut w = World::on_flat(0.0).hot();
        w.body = Body::parked(Vec3::new(3000.0, 200.0, 3000.0), 0.0);
        (w.on_ground, w.flying, w.weapon) = (false, Some(Seat::Pilot), Weapon::Hydra);
        for _ in 0..TICK_HZ as usize { w.tick([SeatInput { fire: true, ..Default::default() }, SeatInput::default()], &Flat); }
        assert!((8..=10).contains(&(HYDRAS - w.hydras_left)), "{} left", w.hydras_left);
    }

    #[test]
    fn a_rocket_stops_a_truck_and_leaves_what_is_far_from_it() {
        let mut w = World::on_flat(0.0).hot();
        let truck = w.plan.targets.iter().position(|t| t.kind == TargetKind::Truck).unwrap();
        let at = w.plan.targets[truck].centre();
        w.hydra_bursts(at + Vec3::X * 30.0);
        assert!(w.plan.targets[truck].alive());
        // Beside it, however long it is.
        for off in [Vec3::X * 5.0, Vec3::Z * 7.5] {
            w.plan.targets[truck].health = 1.0;
            w.hydra_bursts(w.plan.targets[truck].pos + glam::Quat::from_rotation_y(-w.plan.targets[truck].heading) * off);
            assert!(!w.plan.targets[truck].alive(), "{off}");
        }
        // One that passes through its nose stops there.
        let mut t = w.plan.targets[truck].clone();
        t.health = 1.0;
        let nose = t.pos + glam::Quat::from_rotation_y(-t.heading) * Vec3::new(0.0, 1.0, -3.2);
        assert!(t.enter(nose + Vec3::Y * 4.0, nose - Vec3::Y * 0.5).is_some());
        // Armour takes two on its plates.
        t.kind = TargetKind::Armour;
        w.plan.targets[truck] = t.clone();
        let mut hits = 0;
        while w.plan.targets[truck].alive() { w.hydra_bursts(t.pos + Vec3::Y * 2.4); w.hydra_bursts(t.pos + Vec3::Y * 9.0); hits += 1; }
        assert_eq!(hits, 2);
    }
}
