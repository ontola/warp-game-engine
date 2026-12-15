//! Terrain-aware foot placement. The caller owns the root. Metres, +Y up, +Z forward.
use glam::{Quat, Vec2, Vec3, Vec3Swizzles};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub struct Leg {
    /// Hip and preferred knee direction in the torso's coordinate frame.
    pub hip: Vec3,
    pub pole: Vec3,
    /// Resting offset (x,z) in the heading frame.
    pub stance: Vec2,
    pub upper: f32,
    pub lower: f32,
    /// Members of the same group lift together.
    pub group: usize,
}
#[derive(Clone, Debug)]
pub struct Rig {
    pub legs: Vec<Leg>,
    pub height: f32,
    pub stride: f32,
    pub lift: f32,
    pub swing_time: f32,
}
impl Rig {
    /// Alternating groups of four. Front to back, positive X first.
    pub fn spider() -> Self {
        let mut legs = vec![];
        for (i, (x, z)) in [(0.88, 1.18), (1.22, 0.44), (1.22, -0.44), (0.88, -1.18)]
            .into_iter()
            .enumerate()
        {
            for (j, s) in [1., -1.].into_iter().enumerate() {
                legs.push(Leg {
                    hip: Vec3::new(s * 0.23, 0., z * 0.29),
                    pole: Vec3::new(s * 0.35, 1., z * 0.25),
                    stance: Vec2::new(s * x, z),
                    upper: 0.74,
                    lower: 1.10,
                    group: (i + j) % 2,
                });
            }
        }
        Self {
            legs,
            height: 0.48,
            stride: 0.46,
            lift: 0.20,
            swing_time: 0.16,
        }
    }
    pub fn robot() -> Self {
        let mut legs = vec![];
        for (i, z) in [1., -1.].into_iter().enumerate() {
            for (j, s) in [1., -1.].into_iter().enumerate() {
                legs.push(Leg {
                    hip: Vec3::new(s * 0.40, 0., z * 0.48),
                    pole: Vec3::new(s * 0.45, 0., z),
                    stance: Vec2::new(s * 0.90, z * 0.95),
                    upper: 0.96,
                    lower: 1.12,
                    group: (i + j) % 2,
                });
            }
        }
        Self {
            legs,
            height: 1.48,
            stride: 0.66,
            lift: 0.29,
            swing_time: 0.24,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Limb {
    pub hip: Vec3,
    pub knee: Vec3,
    pub foot: Vec3,
    pub planted: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Pose {
    pub center: Vec3,
    pub rotation: Quat,
    pub legs: Vec<Limb>,
}
#[derive(Clone, Copy, Default)]
struct Foot {
    anchor: Vec3,
    target: Vec3,
    lift: f32,
}
#[derive(Clone, Copy)]
struct Swing {
    group: usize,
    t: f32,
    duration: f32,
}

#[derive(Clone)]
pub struct Walker {
    /// Opt in to five extra height queries per swing for a fitted clearance estimate.
    pub learned_clearance: bool,
    rig: Rig,
    feet: Vec<Foot>,
    swing: Option<Swing>,
    last: Option<(Vec3, f32)>,
    vertical_speed: f32,
    up: Vec3,
    pose: Pose,
}

fn home(pos: Vec3, yaw: Quat, leg: &Leg) -> Vec3 {
    pos + yaw * Vec3::new(leg.stance.x, 0., leg.stance.y)
}

/// Two rigid segments between root and goal, bending toward the projected pole.
/// Return the reachable end point too, so no segment stretches across a ledge.
pub fn two_bone(root: Vec3, goal: Vec3, pole: Vec3, a: f32, b: f32) -> (Vec3, Vec3) {
    let delta = goal - root;
    let axis = delta.normalize_or(Vec3::NEG_Y);
    let bend = (pole - axis * pole.dot(axis)).normalize_or(axis.any_orthonormal_vector());
    let range = delta.length();
    let d = range.clamp((a - b).abs().max(1e-6), a + b);
    let along = ((a * a - b * b + d * d) / (2. * d)).clamp(-a, a);
    let joint = root + axis * along + bend * (a * a - along * along).max(0.).sqrt();
    (joint, if d == range { goal } else { root + axis * d })
}

impl Walker {
    pub fn new(rig: Rig) -> Self {
        assert!(!rig.legs.is_empty() && rig.stride > 0. && rig.swing_time > 0.);
        assert!(rig.legs.iter().all(|l| l.upper > 1e-6 && l.lower > 1e-6));
        let n = rig.legs.len();
        Self {
            rig,
            feet: vec![Foot::default(); n],
            swing: None,
            last: None,
            vertical_speed: 0.,
            up: Vec3::Y,
            learned_clearance: false,
            pose: Pose {
                legs: vec![Limb::default(); n],
                ..Pose::default()
            },
        }
    }
    pub fn reset(&mut self) {
        self.last = None;
    }
    /// One simulation tick. Position is the centre at ground level, yaw in radians.
    pub fn step(&mut self, pos: Vec3, yaw: f32, dt: f32, ground: impl Fn(Vec2) -> f32) -> &Pose {
        let rig = &self.rig;
        let (prev, angle) = self.last.unwrap_or((pos, yaw));
        let turn = (yaw - angle + PI).rem_euclid(TAU) - PI;
        let reset = self.last.is_none() || pos.distance(prev) > rig.stride * 2. || turn.abs() > 1.3;
        if !reset && dt <= 0. {
            return &self.pose;
        }
        self.last = Some((pos, yaw));
        let heading = Quat::from_rotation_y(yaw);
        let on_ground = |p: Vec3| p.with_y(ground(p.xz()));
        if reset {
            self.swing = None;
            self.vertical_speed = 0.;
            for (f, l) in self.feet.iter_mut().zip(&rig.legs) {
                f.anchor = on_ground(home(pos, heading, l));
            }
        } else if self.swing.is_none() {
            // The most displaced foot selects its support group, including in-place turns.
            let velocity = (pos - prev) / dt;
            let spin = turn / dt;
            let mut speed = 0_f32;
            let mut worst = 0.;
            let mut group = 0;
            for (l, f) in rig.legs.iter().zip(&self.feet) {
                let rest = home(pos, heading, l);
                let error = rest.xz().distance(f.anchor.xz());
                speed = speed.max((velocity + Vec3::Y.cross(rest - pos) * spin).xz().length());
                if error > worst {
                    worst = error;
                    group = l.group;
                }
            }
            let duration = rig.swing_time.min(rig.stride / speed.max(0.01));
            let threshold =
                (0.50 * speed * duration).max(rig.stride * if speed < 0.01 { 0.04 } else { 0.22 });
            if worst > threshold {
                // Land half a support phase ahead of the future hip.
                let ahead = duration * 1.5;
                let facing = Quat::from_rotation_y(yaw + spin * ahead);
                for (l, f) in rig.legs.iter().zip(&mut self.feet) {
                    if l.group != group {
                        continue;
                    }
                    f.target = on_ground(home(pos + velocity * ahead, facing, l));
                    f.lift = if self.learned_clearance {
                        rig.lift
                            .max(crate::clearance::predict(f.anchor, f.target, &ground))
                    } else {
                        rig.lift
                    };
                }
                self.swing = Some(Swing {
                    group,
                    t: 0.,
                    duration,
                });
            }
        }
        if let Some(s) = &mut self.swing {
            s.t = (s.t + dt / s.duration).min(1.);
        }
        let swing = self.swing;
        let t = swing.map_or(0., |s| s.t);
        let arc = 4. * t * (1. - t);
        let progress = t * t * (3. - 2. * t);
        let r = rig.stride;
        let slope =
            |axis: Vec2| (ground(pos.xz() - axis * r) - ground(pos.xz() + axis * r)) / (2. * r);
        let normal = Vec3::new(slope(Vec2::X), 1., slope(Vec2::Y)).normalize();
        let height = ground(pos.xz()) + rig.height - rig.lift * 0.16 * arc;
        let center = &mut self.pose.center;
        center.x = pos.x;
        center.z = pos.z;
        if reset {
            self.up = normal;
            center.y = height;
        } else {
            // Exact critically damped spring with a piecewise constant target.
            let w = 4. / rig.swing_time;
            let decay = (-w * dt).exp();
            let error = center.y - height;
            let c = self.vertical_speed + w * error;
            center.y = height + (error + c * dt) * decay;
            self.vertical_speed = (self.vertical_speed - w * c * dt) * decay;
            self.up = self.up.lerp(normal, 1. - decay).normalize();
        }
        let rotation = Quat::from_rotation_arc(Vec3::Y, self.up) * heading;
        self.pose.rotation = rotation;
        for ((l, f), limb) in rig.legs.iter().zip(&mut self.feet).zip(&mut self.pose.legs) {
            let moving = swing.is_some_and(|s| s.group == l.group);
            if moving && t >= 1. {
                f.anchor = f.target;
            }
            let goal = if moving && t < 1. {
                let p = f.anchor.lerp(f.target, progress) + Vec3::Y * (arc * f.lift);
                p.with_y(p.y.max(ground(p.xz())))
            } else {
                f.anchor
            };
            let hip = *center + rotation * l.hip;
            let (knee, foot) = two_bone(hip, goal, rotation * l.pole, l.upper, l.lower);
            *limb = Limb {
                hip,
                knee,
                foot,
                planted: (!moving || t >= 1.) && foot == goal,
            };
        }
        if t >= 1. {
            self.swing = None;
        }
        &self.pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slope_turn_reverse_and_settle() {
        let floor = |p: Vec2| 0.12 * p.x - 0.07 * p.y;
        let up = Vec3::new(-0.12, 1., 0.07).normalize();
        let dt = 1. / 60.;
        for n in [2, 4, 6, 8] {
            let mut rig = if n == 4 { Rig::robot() } else { Rig::spider() };
            rig.legs.truncate(n);
            let mut w = Walker::new(rig.clone());
            w.learned_clearance = n > 4;
            let mut pos = Vec3::ZERO;
            let mut yaw = 0.;
            let mut last = w.step(pos, yaw, dt, floor).clone();
            let mut lifted = vec![false; n];
            for i in 0..360 {
                match i {
                    0..120 => pos.z += dt,
                    120..180 => pos.z -= dt,
                    180..240 => yaw += dt,
                    _ => (),
                }
                pos.y = floor(pos.xz());
                let pose = w.step(pos, yaw, dt, floor);
                assert!((pose.rotation * Vec3::Y).distance(up) < 1e-4);
                assert!(pose.legs.iter().any(|l| l.planted));
                for (j, l) in pose.legs.iter().enumerate() {
                    let leg = &rig.legs[j];
                    assert!((l.hip.distance(l.knee) - leg.upper).abs() < 1e-4);
                    assert!((l.knee.distance(l.foot) - leg.lower).abs() < 1e-4);
                    assert!(l.foot.y >= floor(l.foot.xz()) - 1e-4);
                    if l.planted {
                        assert!((l.foot.y - floor(l.foot.xz())).abs() < 1e-5);
                        if last.legs[j].planted {
                            assert_eq!(l.foot, last.legs[j].foot);
                        }
                    } else {
                        lifted[j] = true;
                    }
                    if i >= 330 {
                        assert!(l.planted);
                    }
                }
                last.clone_from(pose);
            }
            assert!(lifted.iter().all(|l| *l));
        }
    }

    #[test]
    fn teleport_cancels_the_swing() {
        let mut w = Walker::new(Rig::spider());
        for i in 0..=12 {
            w.step(Vec3::Z * i as f32 * 0.03, 0., 0.016, |_| 0.);
        }
        let pos = Vec3::X * 100.;
        let pose = w.step(pos, 1., 0.016, |_| 0.);
        assert!(
            pose.legs
                .iter()
                .all(|l| l.planted && l.foot.distance(pos) < 2.)
        );
    }
}
