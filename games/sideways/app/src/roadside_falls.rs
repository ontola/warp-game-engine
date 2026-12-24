//! Spectators leave the cheering animation at the first contact. The race
//! exposes its static collision shapes read-only. A small secondary Rapier
//! world owns the falling people and kinematic copies of nearby cars.
use crate::roadside_hits::{Hit, Sweep};
use glam::{Mat3, Mat4, Quat, Vec3};
use physics::{
    Body, Physics, StaticMirror, Support,
    ragdoll::{Ragdoll, Segment, human},
};
use render::{
    crowd::{Dance, Seat},
    humans::{Instance, PhysicalPose},
};
use sideways::physics::Physics as Road;
use std::collections::BTreeMap;

const ACTIVE: usize = 24;
const HZ: f32 = 120.;

pub(super) struct Falls {
    struck: Vec<bool>,
    world: Option<World>,
    pub(super) resting: Vec<(usize, PhysicalPose)>,
    uploaded: usize,
    draw: Vec<(usize, PhysicalPose)>,
    /// The music they were jumping to when a car hits them.
    pub(super) dance: Dance,
}

struct World {
    physics: Physics,
    scenery: StaticMirror,
    cars: BTreeMap<usize, Body>,
    moving: Vec<Fall>,
}

struct Fall {
    id: usize,
    bit: u32,
    rig: Ragdoll,
    origin: Vec3,
    time: f32,
    tick: u32,
    fraction: f32,
}

impl Fall {
    fn sample(&self, alpha: f32) -> PhysicalPose {
        let alpha = if self.tick == 1 {
            ((alpha - self.fraction) / (1. - self.fraction).max(0.001)).clamp(0., 1.)
        } else {
            alpha
        };
        PhysicalPose::new(
            self.rig.root_position(alpha),
            self.origin,
            self.time,
            1.,
            std::array::from_fn(|i| self.rig.delta(i, alpha)),
        )
    }

    fn at_rest(&self, physics: &Physics) -> bool {
        if self.tick < 120 {
            return false;
        }
        // A stopped car can drive away again. Keep solving if even one
        // limb is propped up by the bonnet and the others touch the road.
        let still = (0..self.rig.len()).all(|i| {
            let (speed, spin) = match (self.tick, i) {
                (0..=480, _) => (0.05, 0.25),
                (_, 0 | 1) => (0.18, 0.6),
                _ => (0.18, f32::INFINITY),
            };
            physics.motion_below(self.rig.body(i), speed, spin)
        });
        still
            && (0..self.rig.len())
                .filter_map(|i| physics.support(self.rig.body(i)))
                .max()
                == Some(Support::Ground)
    }
}

impl Falls {
    pub(super) fn new(count: usize) -> Self {
        Self {
            struck: vec![false; count],
            world: None,
            resting: Vec::new(),
            uploaded: 0,
            draw: Vec::new(),
            dance: Dance::default(),
        }
    }

    pub(super) fn count(&self) -> usize {
        self.resting.len() + self.world.as_ref().map_or(0, |w| w.moving.len())
    }

    pub(super) fn step(
        &mut self,
        cars: &[Sweep],
        road: &Road,
        seconds: f32,
        seed: u64,
        seats: &[Seat],
    ) -> usize {
        let mut hits = 0;
        for (id, seat) in seats.iter().enumerate() {
            if self.struck[id] {
                continue;
            }
            let Some(hit) = cars
                .iter()
                .filter_map(|car| car.hit(seat.pos, 0.115 * seat.scale, seat.scale))
                .min_by(|a, b| a.fraction.total_cmp(&b.fraction))
            else {
                continue;
            };
            let world = self.world.get_or_insert_with(World::new);
            if world.moving.len() == ACTIVE {
                break;
            }
            let time = (seconds - (1. - hit.fraction) / HZ).max(0.);
            let person = Instance::spectator(seed, id, seat);
            if world.strike(id, &person, seat, hit, time, &self.dance) {
                self.struck[id] = true;
                hits += 1;
            }
        }
        if let Some(world) = &mut self.world {
            world.step(cars, road, &mut self.resting);
            if world.moving.is_empty() {
                self.world = None;
            }
        }
        hits
    }

    /// The renderer retains the last pose. Send settled bodies only once.
    pub(super) fn poses(&mut self, alpha: f32) -> &[(usize, PhysicalPose)] {
        self.draw.clear();
        self.draw.extend_from_slice(&self.resting[self.uploaded..]);
        self.uploaded = self.resting.len();
        if let Some(world) = &self.world {
            self.draw
                .extend(world.moving.iter().map(|f| (f.id, f.sample(alpha))));
        }
        &self.draw
    }
}

impl World {
    fn new() -> Self {
        Self {
            physics: Physics::new(Vec3::NEG_Y * 9.81, HZ),
            scenery: StaticMirror::default(),
            cars: BTreeMap::new(),
            moving: Vec::new(),
        }
    }

    fn strike(&mut self, id: usize, person: &Instance, seat: &Seat, hit: Hit, time: f32, dance: &Dance) -> bool {
        let used = self.moving.iter().fold(0u32, |bits, f| bits | f.bit);
        let bit = 1u32 << used.trailing_ones();
        let (origin, parts, frames) = skeleton(person, seat, time, dance);
        let hips = parts[0].anchor;
        // Transfer the normal component. A glancing wing strike carries
        // much less energy than a square hit. Continuing contacts with
        // the bumper, bonnet and roof come from the kinematic chassis.
        let speed = hit.normal.dot(hit.velocity).clamp(0., 42.);
        let motion = hit.normal * speed;
        let velocity = motion * 0.35 + Vec3::Y * (0.09 * speed);
        let spin = ((hit.point - hips).cross(motion) * 1.8).clamp_length_max(7.);
        let physics = &mut self.physics;
        let Ok(mut rig) = Ragdoll::spawn(physics, &parts, velocity, spin, bit) else {
            return false;
        };
        let local: [Quat; 11] = std::array::from_fn(|i| {
            let body = physics.pose(rig.body(i)).expect("new limb").1;
            (body.inverse() * frames[i]).normalize()
        });
        for i in 1..parts.len() {
            let parent = parts[i].parent.expect("connected limb");
            if rig
                .set_angular_profile_with_brace(
                    physics,
                    i,
                    local[parent],
                    local[i],
                    human::profile(i),
                    Some(human::fall(i)),
                )
                .is_err()
            {
                rig.remove(physics);
                return false;
            }
        }
        // Strike the closest actual capsule, off-centre when appropriate,
        // so the contacted limb turns before its neighbours are pulled along.
        let (index, point) = parts
            .iter()
            .enumerate()
            .map(|(i, part)| (i, part.closest(Mat4::IDENTITY, hit.point)))
            .min_by(|a, b| {
                a.1.distance_squared(hit.point)
                    .total_cmp(&b.1.distance_squared(hit.point))
            })
            .expect("eleven body segments");
        rig.impulse_at(physics, index, point, motion * 0.45);
        self.moving.push(Fall {
            id,
            bit,
            rig,
            origin,
            time,
            tick: 0,
            fraction: hit.fraction,
        });
        true
    }

    fn step(&mut self, sweeps: &[Sweep], road: &Road, resting: &mut Vec<(usize, PhysicalPose)>) {
        let physics = &mut self.physics;
        for f in &self.moving {
            self.scenery
                .cover(physics, &road.world, f.rig.root_position(1.));
        }
        let near = |car: &Sweep| {
            self.moving.iter().any(|f| {
                f.rig
                    .root_position(1.)
                    .distance_squared(car.current.translation.into())
                    < 9. * 9.
            })
        };
        // A recovery or a ghost emits no sweep. Remove the obstacle rather
        // than connecting its old and new positions through the crowd.
        self.cars.retain(|id, body| {
            if sweeps.iter().any(|car| car.id == *id && near(car)) {
                return true;
            }
            physics.remove(*body);
            false
        });
        let mut travel = 0.0_f32;
        for car in sweeps.iter().filter(|s| near(s)) {
            let previous = Quat::from_affine3a(&car.previous).normalize();
            let current = Quat::from_affine3a(&car.current).normalize();
            let arc = previous.angle_between(current).abs() * car.half_extent.length();
            travel = travel.max(car.previous.translation.distance(car.current.translation) + arc);
            self.cars.entry(car.id).or_insert_with(|| {
                physics.add_kinematic_boxes(car.previous.translation.into(), previous, car.boxes())
            });
        }
        // Subdivide rapid bumper travel, as for the other Warp Human
        // obstacles. Keep one presentation sample per race tick.
        let steps = (travel / 0.075).ceil().clamp(1., 4.) as u32;
        let dt = physics.world.integration_parameters.dt;
        physics.world.integration_parameters.dt = dt / steps as f32;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            for car in sweeps {
                let Some(&body) = self.cars.get(&car.id) else {
                    continue;
                };
                let start = Quat::from_affine3a(&car.previous).normalize();
                let end = Quat::from_affine3a(&car.current).normalize();
                physics.move_kinematic(
                    body,
                    car.previous
                        .translation
                        .lerp(car.current.translation, t)
                        .into(),
                    start.slerp(end, t),
                );
            }
            physics.step();
        }
        physics.world.integration_parameters.dt = dt;
        self.moving.retain_mut(|f| {
            f.tick += 1;
            f.rig.update(physics);
            if !f.at_rest(physics) {
                return true;
            }
            resting.push((f.id, f.sample(1.)));
            f.rig.remove(physics);
            false
        });
    }
}

/// Match the standing spectator's pose in world space. Keep the same
/// T-pose reference axes as the articulated fitted humans. The capsules
/// start at the shoulder and knee angles captured on this particular tick.
fn skeleton(person: &Instance, seat: &Seat, time: f32, dance: &Dance) -> (Vec3, [Segment; 11], [Quat; 11]) {
    let pose = person.contact_pose(seat, time, 1., dance);
    let origin = seat.pos + Vec3::Y * pose.lift;
    let yaw = Quat::from_rotation_y(seat.yaw);
    let at = |v: Vec3| origin + yaw * (person.body_scale() * v);
    let height = seat.scale;
    let waist = Vec3::Y * 0.49;
    let torso = |p: Vec3| at(pose.pelvis + waist + pose.chest * (p - waist));
    let hips = at(pose.pelvis + Vec3::Y * 0.527);
    let neck = torso(Vec3::Y * 0.835);
    let head = neck + yaw * pose.chest * pose.glance * Vec3::Y * (height * 0.165);
    let capsule = |start, end, r: f32, parent, anchor| Segment {
        start,
        end,
        radius: r * height / 1.76,
        parent,
        anchor,
    };
    let pelvis = capsule(
        hips - Vec3::Y * 0.10,
        hips + Vec3::Y * 0.10,
        0.14,
        None,
        hips,
    );
    let mut parts = [pelvis; 11];
    let mut frames = [yaw; 11];
    frames[1] = yaw * pose.chest;
    frames[2] = frames[1] * pose.glance;
    parts[1] = capsule(hips, neck, 0.16, Some(0), hips);
    parts[2] = capsule(neck, head, 0.105, Some(1), neck);
    for (n, side) in [1., -1.].into_iter().enumerate() {
        let a = 3 + 2 * n;
        let shoulder = at(pose.shoulders[1 - n]);
        let elbow = at(pose.elbows[1 - n]);
        let wrist = at(pose.wrists[1 - n].translation.into());
        let lower = (wrist - elbow).normalize();
        parts[a] = capsule(shoulder, elbow, 0.064, Some(1), shoulder);
        parts[a + 1] = capsule(
            elbow,
            wrist + lower * (height * 0.055),
            0.052,
            Some(a),
            elbow,
        );
        let x = (elbow - shoulder).normalize() * side;
        let y = lower.cross(x).normalize_or(
            (yaw * Vec3::Z)
                .cross(x)
                .normalize_or(x.any_orthonormal_vector()),
        );
        frames[a] = Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y))).normalize();
        frames[a + 1] = Quat::from_rotation_arc(x, lower * side) * frames[a];

        let t = 7 + 2 * n;
        let hip = at(pose.pelvis + Vec3::new(side * 0.055, 0.527, 0.));
        let ankle = at(pose.ankles[1 - n]);
        let down = (ankle - hip).normalize();
        let length = hip.distance(ankle).max(0.01);
        let thigh = height * 0.258;
        let shin = height * 0.223;
        let along = (thigh * thigh - shin * shin + length * length) / (2. * length);
        let forward = (yaw * Vec3::X).cross(down).normalize_or(Vec3::NEG_Z);
        let knee = hip + down * along - forward * (thigh * thigh - along * along).max(0.).sqrt();
        parts[t] = capsule(hip, knee, 0.090, Some(0), hip);
        parts[t + 1] = capsule(
            knee,
            ankle - Vec3::Y * (height * 0.04),
            0.075,
            Some(t),
            knee,
        );
        frames[t] = Quat::from_rotation_arc(Vec3::NEG_Y, (knee - hip).normalize()) * yaw;
        frames[t + 1] = Quat::from_rotation_arc(Vec3::NEG_Y, (ankle - knee).normalize()) * yaw;
    }
    (origin, parts, frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Affine3A;
    use sideways::surfaces::Surface;

    fn seat() -> Seat {
        Seat {
            pos: Vec3::ZERO,
            yaw: std::f32::consts::PI,
            scale: 1.75,
            width: 1.,
            phase: 0.31,
            tempo: 0.63,
            hop: 0.04,
            body: 0,
            arms: 0,
        }
    }

    fn drive(x: f32, z: f32) -> Sweep {
        let pose = |at| Affine3A::from_translation(Vec3::new(x, 0.83, at));
        Sweep {
            id: 0,
            previous: pose(z - 0.20),
            current: pose(z),
            half_extent: Vec3::new(0.9, 0.54, 2.),
            boxes: [
                (Vec3::new(0., -0.27, 0.), Vec3::new(0.9, 0.27, 2.)),
                (Vec3::new(0., 0.27, 0.1), Vec3::new(0.73, 0.27, 1.)),
                (Vec3::ZERO, Vec3::ZERO),
            ],
        }
    }

    #[test]
    fn every_cheering_pose_starts_with_connected_capsules() {
        for i in 0..36 {
            let seat = Seat {
                yaw: i as f32 * 0.8,
                ..seat()
            };
            let person = Instance::spectator(17, i, &seat);
            let (origin, parts, frames) = skeleton(&person, &seat, i as f32 * 0.41, &Dance::default());
            assert!(origin.is_finite());
            assert!(parts[0].parent.is_none());
            for (j, part) in parts.iter().enumerate().skip(1) {
                assert!(part.parent.unwrap() < j);
                assert_eq!(part.start, part.anchor);
                assert!(part.start.distance(part.end) > 0.1);
                assert!(frames[j].is_normalized());
            }
        }
    }

    #[test]
    fn bumper_knocks_the_rig_forward_without_changing_the_race() {
        let mut road = Road::new();
        road.add_flat_ground(Surface::Grass);
        road.step();
        let seats = [seat()];
        let mut falls = Falls::new(1);
        assert_eq!(falls.step(&[drive(2., -2.1)], &road, 1., 17, &seats), 0);
        assert!(falls.world.is_none());
        let hit = drive(0., -2.1);
        assert_eq!(falls.step(&[hit, hit], &road, 1., 17, &seats), 1);
        assert_eq!(falls.poses(0.5).len(), 1);
        for tick in 1..25 {
            let car = drive(0., -2.1 + tick as f32 * 0.2);
            assert_eq!(
                falls.step(&[car], &road, 1. + tick as f32 / HZ, 17, &seats),
                0
            );
        }
        let world = falls.world.as_ref().unwrap();
        assert_eq!(world.moving.len(), 1);
        let rig = &world.moving[0].rig;
        assert_eq!(rig.len(), 11);
        assert!(rig.root_position(1.).z > 0.4);
        let mid = rig.root_position(0.).lerp(rig.root_position(1.), 0.5);
        assert!(mid.distance(rig.root_position(0.5)) < 0.001);
        assert_ne!(rig.delta(2, 1.), rig.delta(0, 1.));
        assert!((0..rig.len()).all(|i| rig.delta(i, 1.).is_finite()));
        assert_eq!(falls.count(), 1);
        assert_eq!(road.world.bodies.len(), 0);
        assert_eq!(road.world.colliders.len(), 1);
    }
}
