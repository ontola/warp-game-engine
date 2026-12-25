//! What the objective's vehicles lose: hits knock parts off, the last one
//! blows the rest apart. Loose parts fly, bounce and stay lying, burnt once
//! the vehicle is. Looks only; the simulation knows health and nothing of it.
use glam::{Affine3A, Quat, Vec3};
use rotorwash::mission::{Target, TargetKind};
use rotorwash::TICK_HZ;
use crate::soldiers::Bodies;

const GRAVITY: f32 = 9.81;

/// A part on its own: where its middle is, and how it turns.
#[derive(Clone, Copy, Debug)]
struct Loose { pos: Vec3, prev: Vec3, vel: Vec3, rot: Quat, prev_rot: Quat, axis: Vec3, spin: f32 }

#[derive(Clone, Debug)]
struct Vehicle {
    /// The middle and the half height of each part, in the vehicle.
    parts: Vec<(Vec3, f32)>,
    /// Those that came off (never the first, the chassis).
    loose: Vec<Option<Loose>>,
    /// Those a shell burst on: blackened.
    scorched: Vec<bool>,
}

#[derive(Default)]
pub struct Wrecks {
    vehicles: Vec<Vehicle>,
    seed: u32,
    /// The men on foot who went down.
    pub bodies: Bodies,
}

fn stand(t: &Target) -> Affine3A { between(t, 1.0) }

/// Where it stands `alpha` of the way from the last tick to this one.
pub fn between(t: &Target, alpha: f32) -> Affine3A {
    let turn = |heading: f32, slope: f32| Quat::from_rotation_y(-heading) * Quat::from_rotation_x(slope);
    Affine3A::from_rotation_translation(turn(t.prev.1, t.prev.2).slerp(turn(t.heading, t.slope), alpha), t.prev.0.lerp(t.pos, alpha))
}

impl Wrecks {
    /// Whole vehicles; `parts` gives the middle and half height of the parts
    /// of each kind.
    pub fn new(targets: &[Target], parts: impl Fn(TargetKind) -> Vec<(Vec3, f32)>) -> Self {
        Self { vehicles: targets.iter().map(|t| { let parts = parts(t.kind); Vehicle { loose: vec![None; parts.len()], scorched: vec![false; parts.len()], parts } }).collect(), seed: 0x9e37_79b9, bodies: Bodies::new(targets.len()) }
    }

    /// -1 to 1.
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Throw part `i` off, away from `from` at about `speed`.
    fn throw(&mut self, k: usize, i: usize, t: &Target, from: Vec3, speed: f32) {
        let r: [f32; 6] = std::array::from_fn(|_| self.random());
        let v = &mut self.vehicles[k];
        if i == 0 || v.loose[i].is_some() { return; }
        let at = stand(t);
        let pos: Vec3 = at.transform_point3(v.parts[i].0);
        let out = ((pos - from) * Vec3::new(1.0, 0.3, 1.0)).normalize_or(Vec3::Y);
        let vel = (out * (0.7 + 0.3 * r[0]) + Vec3::new(r[1], 0.0, r[2]) * 0.35 + Vec3::Y * (0.9 + 0.4 * r[3])) * speed;
        let rot = Quat::from_mat3a(&at.matrix3);
        v.loose[i] = Some(Loose { pos, prev: pos, vel, rot, prev_rot: rot, axis: Vec3::new(r[4], r[5] * 0.4, r[0]).normalize_or(Vec3::X), spin: speed * (0.7 + 0.5 * r[1]) });
    }

    /// Whether part `i` of vehicle `k` came off.
    pub fn off(&self, k: usize, i: usize) -> bool { self.vehicles.get(k).is_some_and(|v| v.loose.get(i).is_some_and(Option::is_some)) }

    /// Whether part `i` of vehicle `k` is black.
    pub fn burnt(&self, k: usize, i: usize, t: &Target) -> bool { t.wrecked() || self.vehicles.get(k).is_some_and(|v| v.scorched[i]) }

    /// A shell burst at `pos` on a vehicle that still stands: the part
    /// nearest to it is blackened, and now and then goes. Gives the vehicle that was hit.
    pub fn hit(&mut self, targets: &[Target], pos: Vec3) -> Option<usize> {
        let (k, t) = targets.iter().enumerate().filter(|(_, t)| t.alive() && t.kind != TargetKind::Man).min_by(|a, b| a.1.pos.distance(pos).total_cmp(&b.1.pos.distance(pos)))?;
        let off = self.random() > 0.0;
        let at = stand(t);
        let v = self.vehicles.get_mut(k)?;
        let near = |i: &usize| at.transform_point3(v.parts[*i].0).distance(pos);
        let i = (1..v.parts.len()).filter(|i| v.loose[*i].is_none()).min_by(|a, b| near(a).total_cmp(&near(b)));
        if let Some(i) = i {
            v.scorched[i] = true;
            if off { self.throw(k, i, t, pos, 4.0); }
        }
        Some(k)
    }

    /// Everything that can come off does, but for a wheel or two.
    pub fn blow_up(&mut self, k: usize, t: &Target) {
        let Some(n) = self.vehicles.get(k).map(|v| v.parts.len()) else { return };
        for i in 1..n {
            if i + 2 >= n && self.random() > 0.2 { continue; }
            let speed = 8.0 + 4.0 * self.random();
            self.throw(k, i, t, t.pos + Vec3::Y * 0.6, speed);
        }
    }

    /// One tick; `ground(x, z)` is its height.
    pub fn tick(&mut self, ground: impl Fn(f32, f32) -> f32) {
        let dt = 1.0 / TICK_HZ;
        self.bodies.tick(&ground);
        for v in &mut self.vehicles {
            for (l, (_, half)) in v.loose.iter_mut().zip(&v.parts).filter_map(|(l, p)| l.as_mut().map(|l| (l, p))) {
                (l.prev, l.prev_rot) = (l.pos, l.rot);
                if l.vel == Vec3::ZERO { continue; }
                l.vel.y -= GRAVITY * dt;
                l.pos += l.vel * dt;
                l.rot = (Quat::from_axis_angle(l.axis, l.spin * dt) * l.rot).normalize();
                let floor = ground(l.pos.x, l.pos.z) + half.min(0.35);
                if l.pos.y < floor {
                    l.pos.y = floor;
                    // Each bounce takes most of it; then it lies still.
                    l.vel = if l.vel.length() < 1.6 { Vec3::ZERO } else { l.vel * Vec3::new(0.55, -0.32, 0.55) };
                    l.spin *= 0.5;
                }
            }
        }
    }

    /// Where part `i` of vehicle `k` is drawn. The chassis jumps when it
    /// blows up and sinks askew on what wheels it has left.
    pub fn pose(&self, k: usize, i: usize, t: &Target, alpha: f32) -> Affine3A {
        let v = self.vehicles.get(k);
        if let Some((l, (middle, _))) = v.and_then(|v| Some((v.loose.get(i)?.as_ref()?, v.parts[i]))) {
            return Affine3A::from_rotation_translation(l.prev_rot.slerp(l.rot, alpha), l.prev.lerp(l.pos, alpha)) * Affine3A::from_translation(-middle);
        }
        let at = between(t, alpha);
        if !t.wrecked() { return at; }
        let s = t.dead + (alpha - 1.0) / TICK_HZ;
        let up = (4.2 * s - 0.5 * GRAVITY * s * s).max(0.0);
        let lie = (s / 0.86).clamp(0.0, 1.0);
        let tilt = if k % 2 == 0 { 0.13 } else { -0.10 };
        at * Affine3A::from_rotation_translation(Quat::from_rotation_z(tilt * lie + 0.25 * up.min(0.6) * tilt.signum()) * Quat::from_rotation_x(-0.05 * lie), Vec3::Y * (up - 0.24 * lie))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vehicle_comes_apart_and_its_parts_come_to_rest() {
        let mut t = Target::new(TargetKind::Truck, Vec3::new(10.0, 5.0, -20.0), 0.7);
        let parts = |_| (0..13).map(|i| (Vec3::new((i % 2) as f32 - 0.5, 1.0, i as f32 * 0.5 - 3.0), 0.3)).collect();
        let mut w = Wrecks::new(std::slice::from_ref(&t), parts);
        for _ in 0..8 { assert_eq!(w.hit(std::slice::from_ref(&t), t.pos + Vec3::new(1.0, 1.0, 0.0)), Some(0)); }
        let off = w.vehicles[0].loose.iter().flatten().count();
        assert!((1..8).contains(&off), "{off} parts shot off");
        assert!(w.vehicles[0].loose[0].is_none(), "the chassis stays");
        t.health = 0.0;
        w.blow_up(0, &t);
        assert!(w.vehicles[0].loose.iter().flatten().count() >= 10);
        for _ in 0..(15.0 * TICK_HZ) as usize { t.dead += 1.0 / TICK_HZ; w.tick(|_, _| 5.0); }
        for i in 1..13 {
            let at = w.pose(0, i, &t, 1.0).transform_point3(w.vehicles[0].parts[i].0);
            assert!((4.0..8.0).contains(&at.y) && at.distance(t.pos) < 60.0, "part {i} at {at}");
            if let Some(l) = w.vehicles[0].loose[i] { assert_eq!(l.vel, Vec3::ZERO, "part {i} never stops"); }
        }
        assert!((w.pose(0, 0, &t, 1.0).translation.y - 4.76).abs() < 0.02);
    }
}
