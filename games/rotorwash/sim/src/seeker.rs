//! Missiles that somebody on the ground shoots at the aircraft now and then.
//! One flies at a time, with a warning from the moment it leaves. It flies to
//! where the aircraft will be, so flying on straight means a hit; a hard turn
//! shakes it off when it is near, and so does a hill or a house in between.
use crate::mission::TargetKind;
use crate::{flight::Ground, Event, Missile, World};
use glam::Vec3;

/// Seconds in the air within somebody's reach until the first, and between two
/// (the least, and how much more at most).
const FIRST: f32 = 22.0;
const PAUSE: [f32; 2] = [30.0, 25.0];
/// From where they shoot, metres.
const REACH: [f32; 2] = [380.0, 1300.0];
/// Metres a second it leaves with and flies at, and how fast it gets there.
const SPEED: [f32; 2] = [40.0, 150.0];
const THRUST: f32 = 70.0;
/// How fast it turns, radians a second.
const TURN: f32 = 0.7;
/// The aircraft shakes it off by pulling this hard, m/s2 held for about a second,
/// across its path, with less than so many seconds to go.
const BREAK: f32 = 5.0;
const HELD: f32 = 0.7;
const NEAR: f32 = 3.6;
/// Or by being out of its sight this long, seconds.
const BLIND: f32 = 0.35;
/// It goes off this near, and what that costs.
const HITS: f32 = 5.0;
const HARM: f32 = 0.55;

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Seeker {
    pub body: Missile,
    /// It lost the aircraft and flies on straight.
    pub lost: bool,
    blind: f32,
    least: f32,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Seekers { pub up: Option<Seeker>, wait: f32,
    /// The aircraft's velocity, about a second late.
    held: Vec3 }

impl Default for Seekers { fn default() -> Self { Self { up: None, wait: FIRST, held: Vec3::ZERO } } }

impl Seekers {
    /// The next one comes as soon as somebody can.
    pub fn now(&mut self) { self.wait = 0.0; }
}

impl World {
    /// The missile on its way here: where it is, and seconds until it arrives.
    pub fn incoming(&self) -> Option<(Vec3, f32)> {
        let s = self.seekers.up.filter(|s| !s.lost)?;
        Some((s.body.pos, self.body.pos.distance(s.body.pos) / (s.body.vel - self.body.vel).length().max(60.0)))
    }

    pub(crate) fn seek(&mut self, ground: &dyn Ground, dt: f32) {
        let (me, vel) = (self.body.pos, self.body.vel);
        self.seekers.held += (vel - self.seekers.held) * (dt / HELD).min(1.0);
        let pull = (vel - self.seekers.held) / HELD;
        let Some(mut s) = self.seekers.up else {
            if !self.crashed && !self.on_ground && !self.hold_fire() { self.shoot_up(ground, dt); }
            return;
        };
        let m = &mut s.body;
        m.prev = m.pos;
        m.age += dt;
        let speed = (m.vel.length() + THRUST * dt).min(SPEED[1]);
        let (dir, far) = (m.vel.normalize_or(Vec3::Y), me.distance(m.pos));
        if !s.lost {
            // Up out of the tube first, then to where the two meet.
            let to = me + vel * (far / SPEED[1].max(speed)) - m.pos;
            let want = to.normalize_or(dir);
            let angle = dir.angle_between(want);
            let turn = if m.age < 0.3 { 0.0 } else { (TURN * dt / angle.max(1e-4)).min(1.0) };
            m.vel = dir.lerp(want, turn).normalize_or(dir) * speed;
            let across = pull - want * pull.dot(want);
            let (from, sees) = (m.pos, self.sees(m.pos, me, ground));
            s.blind = if sees { 0.0 } else { s.blind + dt };
            s.lost = far / speed < NEAR && across.length() > BREAK || s.blind > BLIND || m.age > 14.0;
            if s.lost { self.events.push(Event::Shaken { pos: from }); }
        } else {
            // On past where the aircraft was, away from it and up.
            let away = (m.pos - me).normalize_or(Vec3::Y);
            m.vel = (dir + (away - dir * away.dot(dir) + Vec3::Y * 0.3) * 0.5 * dt).normalize_or(dir) * speed;
        }
        let before = m.pos;
        m.pos += m.vel * dt;
        // The nearest it was within the tick: it moves metres in one.
        let along = ((me - before).dot(m.pos - before) / (m.pos - before).length_squared().max(1e-6)).clamp(0.0, 1.0);
        let near = me.distance(before.lerp(m.pos, along));
        let hit = !s.lost && near < HITS && !self.crashed;
        let (pos, gone) = (m.pos, ground.holds(m.pos) || s.lost && near > s.least + 40.0 || m.age > 16.0);
        s.least = s.least.min(near);
        if hit {
            self.damage += HARM;
            self.since_hit = 0.0;
            self.events.push(Event::Hit { pos });
            if self.damage >= 1.0 { self.break_up(); }
        }
        if gone && !hit && !s.lost { self.events.push(Event::Shaken { pos }); }
        if hit || gone {
            self.events.push(Event::RocketBurst { pos });
            self.among_people(pos, true, false);
            self.seekers.up = None;
            self.seekers.wait = PAUSE[0] + PAUSE[1] * self.random();
        } else { self.seekers.up = Some(s); }
    }

    /// Somebody who sees the aircraft shoots one, if it is time.
    fn shoot_up(&mut self, ground: &dyn Ground, dt: f32) {
        let me = self.body.pos;
        let able = |k: usize| {
            let t = &self.plan.targets[k];
            t.alive() && matches!(t.kind, TargetKind::Man | TargetKind::Rocket | TargetKind::Truck) && (REACH[0]..REACH[1]).contains(&t.pos.distance(me))
        };
        let all: Vec<usize> = (0..self.plan.targets.len()).filter(|k| able(*k)).collect();
        if all.is_empty() { return; }
        self.seekers.wait -= dt;
        if self.seekers.wait > 0.0 { return; }
        let k = all[(self.random() * all.len() as f32) as usize % all.len()];
        let pos = self.plan.targets[k].pos + Vec3::Y * 2.2;
        if !self.seen_by(k) || !self.sees(pos, me, ground) { self.seekers.wait = 0.5; return; }
        let vel = ((me - pos).normalize_or(Vec3::Y) + Vec3::Y * 0.35).normalize() * SPEED[0];
        self.seekers.up = Some(Seeker { body: Missile { pos, prev: pos, vel, age: 0.0, target: None, at: me, free: false }, lost: false, blind: 0.0, least: f32::MAX });
        self.events.push(Event::Incoming { pos });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::Target;
    use crate::{SeatInput, Seat, TICK_HZ};

    struct Flat;
    impl Ground for Flat { fn height(&self, _: f32, _: f32) -> f32 { 0.0 } }
    /// A ridge between the two from x = 200 on.
    struct Ridge;
    impl Ground for Ridge { fn height(&self, x: f32, z: f32) -> f32 { if x > 200.0 && (-420.0..-400.0).contains(&z) { 300.0 } else { 0.0 } } }

    /// Damage by a missile from `from` at an aircraft that flies `vel` and turns
    /// `pull` m/s2 to the right with `at` seconds to go.
    fn shot(from: Vec3, vel: Vec3, pull: f32, at: f32, ground: &dyn Ground) -> (f32, bool) {
        let mut w = World::on_flat(0.0).hot();
        w.plan.targets = vec![Target::new(TargetKind::Man, from, 0.0)];
        w.enemy_cooldown = vec![1e9];
        w.stared_at();
        w.body.pos = Vec3::new(0.0, 80.0, 0.0);
        w.body.vel = vel;
        w.on_ground = false;
        w.seekers = Seekers { wait: 0.0, held: vel, up: None };
        let (mut warned, mut shaken, dt) = (false, false, 1.0 / TICK_HZ);
        for _ in 0..(20.0 * TICK_HZ) as usize {
            w.events.clear();
            let side = w.body.vel.cross(Vec3::Y).normalize_or(Vec3::X);
            if w.incoming().is_some_and(|(_, t)| t < at) { w.body.vel += side * pull * dt; }
            w.body.pos += w.body.vel * dt;
            w.seek(ground, dt);
            warned |= w.events.iter().any(|e| matches!(e, Event::Incoming { .. }));
            shaken |= w.events.iter().any(|e| matches!(e, Event::Shaken { .. }));
            if warned && w.seekers.up.is_none() { break; }
        }
        assert!(warned && w.seekers.up.is_none());
        (w.damage, shaken)
    }

    #[test]
    fn flying_on_is_a_hit_and_a_hard_turn_shakes_it_off() {
        for from in [Vec3::new(300.0, 0.0, -600.0), Vec3::new(-900.0, 0.0, 100.0), Vec3::new(50.0, 40.0, 700.0)] {
            for vel in [Vec3::ZERO, Vec3::new(0.0, 0.0, -45.0), Vec3::new(30.0, 0.0, 10.0)] {
                assert_eq!(shot(from, vel, 0.0, 0.0, &Flat), (HARM, false), "straight on, from {from} at {vel}");
                assert_eq!(shot(from, vel, 2.0, 9.0, &Flat).0, HARM, "a gentle bend, from {from} at {vel}");
                if vel != Vec3::ZERO && from.normalize().cross(vel.normalize()).length() < 0.9 {
                    assert_eq!(shot(from, vel, 9.0, 3.0, &Flat), (0.0, true), "a hard turn, from {from} at {vel}");
                }
            }
        }
    }

    #[test]
    fn behind_a_ridge_it_loses_the_aircraft() {
        assert_eq!(shot(Vec3::new(120.0, 0.0, -900.0), Vec3::new(45.0, 0.0, 0.0), 0.0, 0.0, &Ridge), (0.0, true));
    }

    /// Played by the AI in both seats, a missile is dodged most times.
    #[test]
    fn the_ai_pilot_turns_away_in_time() {
        let mut dodged = 0;
        for n in 0..8 {
            let g = Flat;
            let mut w = World::on_flat(0.0).hot();
            w.plan.targets = vec![Target::new(TargetKind::Man, Vec3::new(0.0, 0.0, -2600.0), 0.0)];
            w.enemy_cooldown = vec![1e9];
            w.body = crate::flight::Body::parked(Vec3::new(0.0, 90.0, 0.0), 0.0);
            w.body.vel = Vec3::new(0.0, 0.0, -40.0);
            w.on_ground = false;
            w.flying = Some(Seat::Pilot);
            w.controls.collective = w.frame.hover_collective;
            w.centre = 1.0;
            let mut crew = crate::crew::Crew::new();
            for _ in 0..(3.0 * TICK_HZ) as usize { let mut input = [SeatInput::default(); 2]; input[0] = crew.input(&w, Seat::Pilot, &g, 1.0 / TICK_HZ); w.tick(input, &g); }
            let a = n as f32 * 0.7;
            let from = w.body.pos + Vec3::new(a.cos() * 800.0, -85.0, a.sin() * 800.0);
            w.seekers.up = Some(Seeker { body: Missile { pos: from, prev: from, vel: (w.body.pos - from).normalize() * SPEED[0], age: 0.0, target: None, at: w.body.pos, free: false }, lost: false, blind: 0.0, least: f32::MAX });
            while w.seekers.up.is_some() { let mut input = [SeatInput::default(); 2]; input[0] = crew.input(&w, Seat::Pilot, &g, 1.0 / TICK_HZ); w.tick(input, &g); }
            assert!(!w.crashed, "{n}");
            if w.damage < 0.3 { dodged += 1; }
        }
        assert!(dodged >= 6, "{dodged} of 8");
    }
}
