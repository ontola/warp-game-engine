//! What the objective's vehicles lose: hits knock parts off, the last one
//! blows the rest apart. Loose parts fly, bounce and stay lying, burnt once
//! the vehicle is. Looks only; the simulation knows health and nothing of it.
//! Each vehicle has a small physics world of its own while parts of it move:
//! wheels roll on and fall over, plates come to lie flat.
use glam::{Affine3A, Quat, Vec3};
use rotorwash::mission::{Target, TargetKind};
use rotorwash::TICK_HZ;
use physics::{Body, BodyDesc, Physics, Shape, Static};
use crate::soldiers::{Bodies, Rest, looks};

const GRAVITY: f32 = 9.81;

/// Parts bump into each other from this long after they came off, s.
const CLEAR: f32 = 0.35;
/// After this long they lie where they are, s.
const SETTLES: f32 = 14.0;

/// A part of a vehicle: its middle, and points round it for its convex hull,
/// about that middle.
#[derive(Clone, Debug)]
pub struct Shell { pub middle: Vec3, pub hull: Vec<Vec3> }

impl Shell {
    /// Round `points`: the outermost ones in directions all about, and more
    /// round the axle, for a wheel has to roll.
    pub fn new(points: impl Iterator<Item=Vec3>) -> Self {
        let points: Vec<Vec3> = points.collect();
        let (lo, hi) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let middle = if points.is_empty() { Vec3::ZERO } else { (lo + hi) * 0.5 };
        // Every point costs the solver: a dozen round the axle and as few as will do elsewhere.
        let round = (0..12).flat_map(|k| { let (s, c) = ((k as f32 + 0.5) * std::f32::consts::TAU / 12.0).sin_cos(); [-0.2f32, 0.2].map(|t| Vec3::new(t, s, c)) });
        let about = (0..12).map(|k| { let y = 1.0 - (k as f32 + 0.5) / 6.0; let (s, c) = (k as f32 * 2.399_963).sin_cos(); let r = (1.0 - y * y).sqrt(); Vec3::new(s * r, y, c * r) });
        let mut hull: Vec<Vec3> = Vec::new();
        for way in round.chain(about) {
            let Some(p) = points.iter().max_by(|a, b| a.dot(way).total_cmp(&b.dot(way))) else { break };
            let p = *p - middle;
            if !hull.iter().any(|q| q.distance_squared(p) < 1e-4) { hull.push(p); }
        }
        Self { middle, hull }
    }
}

/// A part on its own: where its middle is, how it is turned, and what moves
/// it until it lies still.
#[derive(Clone, Copy, Debug)]
struct Loose { pos: Vec3, prev: Vec3, rot: Quat, prev_rot: Quat, age: f32, lay: Rest, moves: Option<(Body, Static)> }

struct Vehicle {
    parts: Vec<Shell>,
    /// Those that came off; the first, the chassis, once it blew up, with
    /// what is still on it.
    loose: Vec<Option<Loose>>,
    /// Those a shell burst on: blackened.
    scorched: Vec<bool>,
    phys: Option<Physics>,
}

#[derive(Default)]
pub struct Wrecks {
    vehicles: Vec<Vehicle>,
    seed: u32,
    /// The men on foot who went down.
    pub bodies: Bodies,
    /// Where shells and missiles hit the ground.
    pub craters: crate::craters::Craters,
    pub breaches: crate::breaches::Breaches,
    /// Pieces of buildings.
    pub ruins: crate::ruins::Falling,
    /// Holes in them that burn: where, and since when.
    pub fires: Vec<(Vec3, f32)>,
    /// Trees on their way down.
    pub falling: Vec<Falling>,
}

/// A felled tree: when it hits the ground, its foot, which way it goes and its height.
pub struct Falling { pub lands: f32, pub foot: Vec3, pub away: Vec3, pub height: f32 }

impl Falling {
    /// Cut down at `time`. The same fall as terrain_fly's `felling.rs` draws, onto level ground.
    pub fn new(time: f32, foot: Vec3, away: Vec3, height: f32) -> Self {
        let (mut angle, mut speed, mut lands) = (0.0f32, 0.35f32, time);
        while angle < 1.51 {
            speed += 14.7 / height.max(1.0) * angle.sin() / 60.0;
            angle += speed / 60.0;
            lands += 1.0 / 60.0;
        }
        Self { lands, foot, away, height }
    }
}

fn stand(t: &Target) -> Affine3A { between(t, 1.0) }

/// Where it stands `alpha` of the way from the last tick to this one.
pub fn between(t: &Target, alpha: f32) -> Affine3A {
    let turn = |heading: f32, slope: f32| Quat::from_rotation_y(-heading) * Quat::from_rotation_x(slope);
    Affine3A::from_rotation_translation(turn(t.prev.1, t.prev.2).slerp(turn(t.heading, t.slope), alpha), t.prev.0.lerp(t.pos, alpha))
}

impl Wrecks {
    /// Whole vehicles; `parts` gives the parts of each kind.
    pub fn new(targets: &[Target], parts: impl Fn(TargetKind) -> Vec<Shell>) -> Self {
        Self { vehicles: targets.iter().map(|t| { let parts = parts(t.kind); Vehicle { loose: vec![None; parts.len()], scorched: vec![false; parts.len()], phys: None, parts } }).collect(), seed: 0x9e37_79b9, bodies: Bodies::new(targets.len()), craters: Default::default(), breaches: Default::default(), ruins: Default::default(), fires: Vec::new(), falling: Vec::new() }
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
        let v = &self.vehicles[k];
        if i == 0 || v.loose[i].is_some() || v.parts[i].hull.is_empty() { return; }
        let pos: Vec3 = stand(t).transform_point3(v.parts[i].middle);
        let out = ((pos - from) * Vec3::new(1.0, 0.3, 1.0)).normalize_or(Vec3::Y);
        let vel = (out * (0.7 + 0.3 * r[0]) + Vec3::new(r[1], 0.0, r[2]) * 0.35 + Vec3::Y * (0.9 + 0.4 * r[3])) * speed;
        let spin = Vec3::new(r[4], r[5] * 0.4, r[0]).normalize_or(Vec3::X) * speed * (0.7 + 0.5 * r[1]);
        let hull = v.parts[i].hull.clone();
        self.release(k, i, t, &hull, vel, spin);
    }

    /// Part `i` with this hull is on its own from now on.
    fn release(&mut self, k: usize, i: usize, t: &Target, hull: &[Vec3], vel: Vec3, spin: Vec3) {
        let v = &mut self.vehicles[k];
        let at = stand(t);
        let (pos, rot): (Vec3, Quat) = (at.transform_point3(v.parts[i].middle), Quat::from_mat3a(&at.matrix3));
        let phys = v.phys.get_or_insert_with(|| { let mut p = Physics::new(Vec3::Y * -GRAVITY, TICK_HZ); p.substeps = 2; p });
        let bit = 1u32 << (i % 31);
        let d = BodyDesc { rot, vel, spin, density: if i == 0 { 50.0 } else { 300.0 }, friction: 0.9, restitution: 0.25, damping: 0.35, ..BodyDesc::new(Shape::Sphere(0.1), pos) };
        let moves = phys.add_hull_for(&d, hull, bit).map(|b| (b, phys.add_slope_for(Vec3::Y * -1e4, Vec3::Y, bit)));
        v.loose[i] = Some(Loose { pos, prev: pos, rot, prev_rot: rot, age: 0.0, lay: Rest::default(), moves });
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
        let near = |i: &usize| at.transform_point3(v.parts[*i].middle).distance(pos);
        let i = (1..v.parts.len()).filter(|i| v.loose[*i].is_none() && !v.parts[*i].hull.is_empty()).min_by(|a, b| near(a).total_cmp(&near(b)));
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
        // The chassis jumps, and comes down askew on what wheels it has left.
        let v = &self.vehicles[k];
        if v.loose[0].is_some() || v.parts[0].hull.is_empty() { return; }
        let hull = v.parts.iter().zip(&v.loose).filter(|(_, l)| l.is_none()).flat_map(|(p, _)| p.hull.iter().map(|q| *q + p.middle - v.parts[0].middle));
        let whole = Shell::new(hull);
        let hull: Vec<Vec3> = whole.hull.iter().map(|q| *q + whole.middle).collect();
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let spin = stand(t).transform_vector3(Vec3::new(-0.25, 0.0, 0.9 * side));
        self.release(k, 0, t, &hull, Vec3::Y * 4.2, spin);
    }

    /// One tick; `ground(x, z)` is its height.
    pub fn tick(&mut self, ground: impl Fn(f32, f32) -> f32) {
        let dt = 1.0 / TICK_HZ;
        self.bodies.tick(&ground);
        for v in &mut self.vehicles {
            let Some(phys) = &mut v.phys else { continue };
            for (l, p) in v.loose.iter_mut().zip(&v.parts) {
                let Some(l) = l else { continue };
                (l.prev, l.prev_rot) = (l.pos, l.rot);
                let Some((body, floor)) = l.moves else { continue };
                // Its floor is the ground under its lowest point, as it slopes there.
                let low = p.hull.iter().map(|q| l.rot * *q).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or(Vec3::ZERO);
                let (at, up) = crate::soldiers::lie(l.pos + low, &ground);
                phys.move_slope(floor, at, up);
                if l.age < CLEAR && l.age + dt >= CLEAR { phys.meet(body); }
                l.age += dt;
            }
            phys.step();
            let mut moving = false;
            for l in v.loose.iter_mut().flatten() {
                let Some((body, floor)) = l.moves else { continue };
                if let Some((pos, rot)) = phys.pose(body) { (l.pos, l.rot) = (pos, rot); }
                if looks(l.age, dt) && l.lay.still((l.pos, l.rot)) || l.age > SETTLES {
                    phys.remove(body);
                    phys.remove_static(floor);
                    l.moves = None;
                } else { moving = true; }
            }
            if !moving { v.phys = None; for l in v.loose.iter_mut().flatten() { (l.prev, l.prev_rot) = (l.pos, l.rot); } }
        }
    }

    /// Where part `i` of vehicle `k` is drawn; what is still on the chassis goes with it.
    pub fn pose(&self, k: usize, i: usize, t: &Target, alpha: f32) -> Affine3A {
        let loose = self.vehicles.get(k).and_then(|v| { let i = if v.loose.get(i)?.is_some() { i } else { 0 }; Some((v.loose.get(i)?.as_ref()?, v.parts[i].middle)) });
        let Some((l, middle)) = loose else { return between(t, alpha) };
        Affine3A::from_rotation_translation(l.prev_rot.slerp(l.rot, alpha), l.prev.lerp(l.pos, alpha)) * Affine3A::from_translation(-middle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vehicle_comes_apart_and_its_parts_come_to_rest_on_the_ground() {
        for (kind, slope) in [(TargetKind::Truck, 0.0), (TargetKind::Truck, 0.25), (TargetKind::Pickup, 0.1), (TargetKind::Aa, 0.0), (TargetKind::Car, 0.15)] {
            let ground = |x: f32, _: f32| 5.0 + slope * x;
            let mut t = Target::new(kind, Vec3::new(10.0, ground(10.0, 0.0), -20.0), 0.7);
            let mut w = Wrecks::new(std::slice::from_ref(&t), crate::rig::vehicle_parts);
            // The car is ours: only at once.
            if kind != TargetKind::Car { for _ in 0..8 { assert_eq!(w.hit(std::slice::from_ref(&t), t.pos + Vec3::new(1.0, 1.0, 0.0)), Some(0)); } }
            let off = w.vehicles[0].loose.iter().flatten().count();
            assert!((1..8).contains(&off) || kind == TargetKind::Car, "{off} parts shot off");
            assert!(w.vehicles[0].loose[0].is_none(), "the chassis stays");
            t.health = 0.0;
            w.blow_up(0, &t);
            let n = w.vehicles[0].parts.len();
            assert!(w.vehicles[0].loose.iter().flatten().count() + 2 >= n);
            let begun = std::time::Instant::now();
            for _ in 0..(16.0 * TICK_HZ) as usize { t.dead += 1.0 / TICK_HZ; w.tick(ground); }
            println!("{kind:?} on {slope}: {:.3} ms a tick", begun.elapsed().as_secs_f32() * 1000.0 / (16.0 * TICK_HZ));
            assert!(w.vehicles[0].phys.is_none(), "they lie still");
            for i in 0..n {
                let Some(l) = w.vehicles[0].loose[i] else { continue };
                // The lowest point of it, against the ground there.
                let low = w.vehicles[0].parts[i].hull.iter().map(|p| { let p = l.pos + l.rot * *p; p.y - ground(p.x, p.z) }).fold(f32::MAX, f32::min);
                assert!(low > -0.06, "{kind:?} on {slope}: part {i} is {low} m in the ground");
                assert!(low < 1.6 && l.pos.distance(t.pos) < 70.0, "{kind:?} on {slope}: part {i} at {}, {low} m up", l.pos);
            }
        }
    }
}
