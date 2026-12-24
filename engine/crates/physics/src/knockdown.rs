//! Breakable street props: cones, barriers, crates, bins, posts. A prop stands
//! still until a car's chassis box or a blast reaches it. It then leaves with
//! the striker's momentum (and a kick up and aside), tumbles about its centre,
//! bounces off walls and the ground and comes to rest on one of its faces.
//!
//! Props are not rigid bodies in a solver: a game can register hundreds and
//! only the few in flight cost anything. The striking car is reported with
//! the impulse the prop took from it, which a game may apply to the car (Warp
//! Theft Auto) or leave alone so a replay stays exact (Sideways).
//!
//! A prop's origin is its foot point (glTF props stand on y = 0) and its box
//! is `half` extents centred `half.y` above it, turned by its rotation.
use glam::{EulerRot, Quat, Vec3};
use std::collections::HashMap;

/// What a kind of prop weighs and how it breaks loose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kind {
    /// Half extents of its box in its own frame (y up).
    pub half: Vec3,
    /// Mass in kg: the momentum it carries away.
    pub mass: f32,
    /// Momentum (N s) it takes from a car before it lets go: a bolted
    /// hydrant or bollard, a bench on its feet. Zero for loose props.
    pub give: f32,
    /// Upward kick per m/s of impact speed.
    pub lift: f32,
    /// A tall pole: it topples rather than spins.
    pub tall: bool,
    /// Narrow at the top (a cone): it never comes to rest standing on it.
    pub pointed: bool,
}

impl Default for Kind {
    fn default() -> Self { Self { half: Vec3::splat(0.25), mass: 5.0, give: 0.0, lift: 0.4, tall: false, pointed: false } }
}

/// A striker for one tick: a car's chassis box.
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub id: u32,
    /// Centre of the chassis box.
    pub center: Vec3,
    pub rotation: Quat,
    pub half: Vec3,
    /// World velocity, m/s.
    pub velocity: Vec3,
    pub mass: f32,
}

/// One prop knocked loose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub prop: u32,
    /// The car that hit it, or none for a blast.
    pub car: Option<u32>,
    pub point: Vec3,
    /// Speed of the striker (or blast push) at the prop, m/s.
    pub speed: f32,
    /// 0 for a nudge, 1 for a full-speed hit or a blast at the centre.
    pub strength: f32,
    /// Impulse on the car (N s), against its motion. Zero for a blast.
    pub impulse: Vec3,
}

/// Where a flying prop can land and what it bounces off.
pub trait Ground {
    /// Height of the ground below `p` (the prop's centre).
    fn floor(&self, p: Vec3) -> f32;
    /// The first wall between `from` and `to`: hit point and unit normal.
    fn wall(&self, _from: Vec3, _to: Vec3) -> Option<(Vec3, Vec3)> { None }
}

/// Flat ground at one height, no walls.
pub struct Flat(pub f32);
impl Ground for Flat { fn floor(&self, _: Vec3) -> f32 { self.0 } }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    Standing,
    /// `wall`: the surface ahead, probed every `PROBE` seconds.
    Flying { vel: Vec3, spin: Vec3, life: f32, probe: f32, wall: Option<(Vec3, Vec3)> },
    Settling { target: Quat, floor: f32 },
    Down,
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub kind: usize,
    pub home: Vec3,
    pub yaw: f32,
    /// Centre of its box.
    center: Vec3,
    rotation: Quat,
    motion: Motion,
    /// Seconds since it was knocked, counted by `step`.
    pub down_for: f32,
}

impl Prop {
    pub fn standing(&self) -> bool { self.motion == Motion::Standing }
    pub fn moving(&self) -> bool { matches!(self.motion, Motion::Flying { .. } | Motion::Settling { .. }) }
}

const CELL: f32 = 8.0;
const GRAVITY: f32 = 9.81;
/// A flying prop longer than this lands where it is.
const MAX_FLIGHT: f32 = 12.0;
/// How often a flying prop looks for a wall along its next stretch of flight.
const PROBE: f32 = 0.12;

pub struct Knockdown {
    kinds: Vec<Kind>,
    oriented: Vec<usize>,
    props: Vec<Prop>,
    grid: HashMap<(i32, i32), Vec<u32>>,
    flying: Vec<u32>,
    /// Props simulated at once; the oldest lands on the spot when full.
    pub limit: usize,
}

fn cell(p: Vec3) -> (i32, i32) { ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32) }

fn flat(v: Vec3) -> Vec3 { Vec3::new(v.x, 0.0, v.z) }

impl Default for Knockdown { fn default() -> Self { Self::new() } }

impl Knockdown {
    pub fn new() -> Self { Self { kinds: Vec::new(), oriented: Vec::new(), props: Vec::new(), grid: HashMap::new(), flying: Vec::new(), limit: 48 } }

    pub fn add_kind(&mut self, kind: Kind) -> usize { self.kinds.push(kind); self.kinds.len() - 1 }
    /// Use the actual oriented box for thin or wide props. A single contact
    /// radius would knock them over from the side or miss the outer ends.
    pub fn add_box_kind(&mut self, kind: Kind) -> usize {
        let index = self.add_kind(kind);
        self.oriented.push(index);
        index
    }

    pub fn kind(&self, index: usize) -> &Kind { &self.kinds[index] }
    /// Change a kind (live tuning); standing props keep their place.
    pub fn set_kind(&mut self, index: usize, kind: Kind) { self.kinds[index] = kind; }
    pub fn len(&self) -> usize { self.props.len() }
    pub fn is_empty(&self) -> bool { self.props.is_empty() }
    pub fn prop(&self, id: u32) -> &Prop { &self.props[id as usize] }
    pub fn flying(&self) -> &[u32] { &self.flying }

    /// Stand a prop of `kind` with its foot at `foot`, turned `yaw` about +Y.
    pub fn add(&mut self, kind: usize, foot: Vec3, yaw: f32) -> u32 {
        assert!(kind < self.kinds.len(), "unknown prop kind");
        let id = self.props.len() as u32;
        let rotation = Quat::from_rotation_y(yaw);
        let center = foot + Vec3::Y * self.kinds[kind].half.y;
        self.props.push(Prop { kind, home: foot, yaw, center, rotation, motion: Motion::Standing, down_for: 0.0 });
        self.grid.entry(cell(foot)).or_default().push(id);
        id
    }

    /// Foot point and rotation, for drawing.
    pub fn pose(&self, id: u32) -> (Vec3, Quat) {
        let p = &self.props[id as usize];
        (p.center - p.rotation * Vec3::Y * self.kinds[p.kind].half.y, p.rotation)
    }

    /// The same pose with Warp's Euler angles (x pitch, y yaw, z roll; applied yaw, pitch, roll).
    pub fn pose_euler(&self, id: u32) -> (Vec3, Vec3) {
        let (foot, q) = self.pose(id);
        let (y, x, z) = q.to_euler(EulerRot::YXZ);
        (foot, Vec3::new(x, y, z))
    }

    /// Stand a knocked prop back where it was placed.
    pub fn restore(&mut self, id: u32) {
        let half = self.kinds[self.props[id as usize].kind].half;
        let p = &mut self.props[id as usize];
        p.center = p.home + Vec3::Y * half.y;
        p.rotation = Quat::from_rotation_y(p.yaw);
        p.motion = Motion::Standing;
        p.down_for = 0.0;
        self.flying.retain(|&f| f != id);
    }

    fn standing_near(&self, center: Vec3, reach: f32) -> Vec<u32> {
        let (x0, z0) = cell(center - Vec3::splat(reach));
        let (x1, z1) = cell(center + Vec3::splat(reach));
        let mut out = Vec::new();
        for x in x0..=x1 {
            for z in z0..=z1 {
                if let Some(list) = self.grid.get(&(x, z)) {
                    out.extend(list.iter().copied().filter(|&id| self.props[id as usize].standing()));
                }
            }
        }
        out
    }

    /// Throw a standing prop with velocity `vel`.
    fn throw(&mut self, id: u32, vel: Vec3) {
        let p = &mut self.props[id as usize];
        let kind = self.kinds[p.kind];
        let speed = flat(vel).length();
        let across = if speed > 0.1 { Vec3::new(vel.z, 0.0, -vel.x) / speed } else { Vec3::X };
        // Tumble about the horizontal axis across the throw, faster for a light
        // prop; a tall pole topples more than it spins. A little deterministic
        // twist about the vertical keeps a row of props from flying in step.
        let rate = ((2.0 + speed * 1.1) * if kind.tall { 0.45 } else { 1.0 } * (30.0 / kind.mass).clamp(0.35, 1.6)).min(16.0);
        let twist = ((id * 7) % 11) as f32 * 0.35 - 1.75;
        p.motion = Motion::Flying { vel, spin: across * rate + Vec3::Y * twist, life: 0.0, probe: 0.0, wall: None };
        p.down_for = 0.0;
        if self.flying.len() >= self.limit {
            let old = self.flying.remove(0);
            self.props[old as usize].motion = Motion::Down;
        }
        self.flying.push(id);
    }

    /// Knock every standing prop a car's box reaches this tick.
    pub fn strike(&mut self, cars: &[Car]) -> Vec<Strike> {
        let mut out = Vec::new();
        // Include the furthest corner, even across a spatial grid boundary.
        let margin = self.oriented.iter().map(|&i| self.kinds[i].half.length()).fold(1.0, f32::max);
        for car in cars {
            let speed = flat(car.velocity).length();
            // Below a walking pace nothing breaks; far above any car's top
            // speed the pose jumped (a relocation), it did not drive there.
            if !(1.2..=120.0).contains(&speed) { continue; }
            let reach = car.half.length() + margin;
            let inverse = car.rotation.inverse();
            for id in self.standing_near(car.center, reach) {
                let p = &self.props[id as usize];
                let kind = self.kinds[p.kind];
                let local = inverse * (p.center - car.center);
                let r = kind.half.x.max(kind.half.z) * 0.8;
                if self.oriented.contains(&p.kind) {
                    use rapier3d::{parry::{query::details::intersection_test_cuboid_cuboid, shape::Cuboid}, prelude::Pose3};
                    let relative = Pose3::from_parts(crate::to(local), crate::to_q(inverse * p.rotation));
                    if !intersection_test_cuboid_cuboid(
                        &relative,
                        &Cuboid::new(crate::to(car.half)),
                        &Cuboid::new(crate::to(kind.half)),
                    ) { continue; }
                } else if local.x.abs() > car.half.x + r || local.z.abs() > car.half.z + r || local.y.abs() > car.half.y + kind.half.y { continue; }
                // Momentum exchange along the car's velocity: the prop leaves a
                // little faster than the bumper, pushed out to the side it was on.
                let share = car.mass / (car.mass + kind.mass);
                let right = car.rotation * Vec3::X;
                let side = right * ((local.x / (car.half.x + r)).clamp(-1.0, 1.0) * speed * 0.35);
                let vel = flat(car.velocity) * (1.25 * share) + side + Vec3::Y * (1.2 + speed * kind.lift);
                let point = Vec3::new(p.center.x, p.center.y.min(p.home.y + 0.6), p.center.z);
                let loss = kind.mass * speed * 1.25 * share + kind.give * (speed / 10.0).clamp(0.3, 1.0);
                let dir = car.velocity / car.velocity.length().max(0.01);
                out.push(Strike { prop: id, car: Some(car.id), point, speed, strength: (speed / 18.0).clamp(0.0, 1.0), impulse: -dir * loss });
                self.throw(id, vel);
            }
        }
        out
    }

    /// Push every standing prop within reach of a blast away from it.
    pub fn blast(&mut self, pos: Vec3, radius: f32) -> Vec<Strike> {
        let reach = radius * 2.2 + 2.0;
        let mut out = Vec::new();
        for id in self.standing_near(pos, reach) {
            let p = &self.props[id as usize];
            let kind = self.kinds[p.kind];
            let d = p.center - pos;
            let dist = d.length();
            if dist > reach { continue; }
            let near = 1.0 - dist / reach;
            let power = near * (140.0 / (kind.mass + kind.give / 40.0)).clamp(3.0, 24.0);
            let away = if dist > 0.05 { flat(d / dist) } else { Vec3::ZERO };
            out.push(Strike { prop: id, car: None, point: p.center, speed: power, strength: near, impulse: Vec3::ZERO });
            self.throw(id, away * power + Vec3::Y * (3.0 + power * 0.6));
        }
        out
    }

    /// Lowest point of a prop's box below its centre.
    fn reach_down(&self, id: u32) -> f32 {
        let p = &self.props[id as usize];
        let h = self.kinds[p.kind].half;
        let r = p.rotation;
        // Sum of the absolute vertical components of the three half axes.
        (r * Vec3::X).y.abs() * h.x + (r * Vec3::Y).y.abs() * h.y + (r * Vec3::Z).y.abs() * h.z
    }

    /// The rotation that puts the face nearest the ground flat on it,
    /// keeping the prop's heading.
    /// The rotation nearest to `rotation` that rests on a face of the box; a
    /// pointed prop lies on its side or its foot, never on its top.
    fn rest_on_face(rotation: Quat, pointed: bool) -> Quat {
        let axes = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
        let down = axes.iter().filter(|&&a| !(pointed && a == Vec3::Y)).map(|&a| rotation * a)
            .max_by(|a, b| (-a.y).total_cmp(&-b.y)).unwrap();
        Quat::from_rotation_arc(down, Vec3::NEG_Y) * rotation
    }

    /// Advance every moving prop by `dt`. Returns the props whose pose changed.
    pub fn step(&mut self, dt: f32, ground: &dyn Ground) -> Vec<u32> {
        for p in &mut self.props {
            if !p.standing() { p.down_for += dt; }
        }
        let mut moved = Vec::with_capacity(self.flying.len());
        let mut i = 0;
        while i < self.flying.len() {
            let id = self.flying[i];
            let reach = self.reach_down(id);
            let p = &mut self.props[id as usize];
            match p.motion {
                Motion::Flying { mut vel, mut spin, mut life, mut probe, mut wall } => {
                    if life >= probe {
                        let ahead = flat(vel) * PROBE;
                        wall = ground.wall(p.center, p.center + ahead + ahead.normalize_or_zero() * 0.25)
                            .filter(|(_, n)| n.y.abs() < 0.65);
                        probe = life + PROBE;
                    }
                    life += dt;
                    vel.y -= GRAVITY * dt;
                    let mut next = p.center + vel * dt;
                    if let Some((point, normal)) = wall {
                        let depth = 0.25 - (next - point).dot(normal);
                        if vel.dot(normal) < 0.0 && depth > 0.0 {
                            next += normal * depth;
                            vel = (vel - normal * (1.4 * vel.dot(normal))) * 0.6;
                            spin *= 0.6;
                            wall = None;
                            probe = life;
                        }
                    }
                    p.rotation = (Quat::from_scaled_axis(spin * dt) * p.rotation).normalize();
                    let floor = ground.floor(next);
                    if next.y - reach < floor && vel.y < 0.0 {
                        next.y = floor + reach;
                        let drag = if self.kinds[p.kind].mass < 10.0 { 0.7 } else { 0.55 };
                        vel = Vec3::new(vel.x * drag, -vel.y * 0.28, vel.z * drag);
                        spin *= drag;
                        if vel.length() < 0.7 {
                            p.center = next;
                            p.motion = Motion::Settling { target: Self::rest_on_face(p.rotation, self.kinds[p.kind].pointed), floor };
                            moved.push(id);
                            i += 1;
                            continue;
                        }
                    }
                    p.center = next;
                    p.motion = if life > MAX_FLIGHT { Motion::Settling { target: Self::rest_on_face(p.rotation, self.kinds[p.kind].pointed), floor } } else { Motion::Flying { vel, spin, life, probe, wall } };
                    moved.push(id);
                    i += 1;
                }
                Motion::Settling { target, floor } => {
                    p.rotation = p.rotation.slerp(target, (9.0 * dt).min(1.0));
                    let done = p.rotation.angle_between(target) < 0.02;
                    if done { p.rotation = target; }
                    let reach = self.reach_down(id);
                    let p = &mut self.props[id as usize];
                    p.center.y = floor + reach;
                    moved.push(id);
                    if done {
                        p.motion = Motion::Down;
                        self.flying.remove(i);
                    } else { i += 1; }
                }
                Motion::Standing | Motion::Down => { self.flying.remove(i); }
            }
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(x: f32, speed: f32) -> Car {
        Car { id: 1, center: Vec3::new(x, 0.8, 0.0), rotation: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            half: Vec3::new(1.0, 0.65, 2.2), velocity: Vec3::new(speed, 0.0, 0.0), mass: 1300.0 }
    }

    fn cone() -> Kind { Kind { half: Vec3::new(0.19, 0.35, 0.19), mass: 3.5, lift: 0.45, pointed: true, ..Default::default() } }

    #[test]
    fn long_boards_ignore_a_parallel_pass_but_catch_an_end_on_clip() {
        let mut k = Knockdown::new();
        let kind = k.add_box_kind(Kind { half: Vec3::new(1.25, 0.445, 0.23), ..Default::default() });
        let parallel = k.add(kind, Vec3::new(0.0, 0.0, 1.55), 0.0);
        let across = k.add(kind, Vec3::new(0.0, 0.0, -2.15), std::f32::consts::FRAC_PI_2);
        let hits = k.strike(&[car(0., 15.)]);
        assert!(k.prop(parallel).standing());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].prop, across);
    }

    #[test]
    fn a_car_throws_a_cone_ahead_and_it_comes_to_rest_on_a_face() {
        let mut k = Knockdown::new();
        let cone = k.add_kind(cone());
        let id = k.add(cone, Vec3::new(3.0, 0.0, 0.0), 0.0);
        assert!(k.strike(&[car(-5.0, 15.0)]).is_empty(), "too far");
        let hits = k.strike(&[car(1.2, 15.0)]);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].impulse.x < 0.0 && hits[0].impulse.length() < 100.0, "a cone barely slows a car");
        assert!(!k.prop(id).standing());
        for _ in 0..60 * 12 { k.step(1.0 / 60.0, &Flat(0.0)); }
        let (foot, rot) = k.pose(id);
        assert!(foot.x > 8.0, "flew ahead: {foot}");
        assert!(k.flying().is_empty());
        // At rest one box axis points straight down and the box touches the ground.
        let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| (rot * a).y.abs());
        assert!(axes.iter().any(|&y| (y - 1.0).abs() < 1e-3), "{axes:?}");
        assert!((k.prop(id).center.y - k.reach_down(id)).abs() < 1e-3);
        k.restore(id);
        assert!(k.prop(id).standing());
        assert_eq!(k.pose(id).0, Vec3::new(3.0, 0.0, 0.0));
    }

    #[test]
    fn a_bolted_hydrant_costs_the_car_momentum_and_a_blast_throws_props_outward() {
        let mut k = Knockdown::new();
        let hydrant = k.add_kind(Kind { half: Vec3::new(0.22, 0.4, 0.22), mass: 80.0, give: 2600.0, lift: 0.15, ..Default::default() });
        k.add(hydrant, Vec3::new(3.0, 0.0, 0.3), 0.0);
        let hit = k.strike(&[car(1.2, 15.0)])[0];
        assert!(hit.impulse.x < -2500.0, "{:?}", hit.impulse);
        let cone = k.add_kind(cone());
        let a = k.add(cone, Vec3::new(10.0, 0.0, 0.0), 0.0);
        let b = k.add(cone, Vec3::new(-10.0, 0.0, 0.0), 0.0);
        assert_eq!(k.blast(Vec3::ZERO, 5.0).len(), 2);
        for _ in 0..30 { k.step(1.0 / 60.0, &Flat(0.0)); }
        assert!(k.pose(a).0.x > 10.5 && k.pose(b).0.x < -10.5);
    }
}
