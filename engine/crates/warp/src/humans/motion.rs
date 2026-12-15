//! Optional response layered on captured movement. Game code owns the
//! root and chooses the instant of ground contact.
use super::{Bone::*, Layer, Mat4, Quat, Rig, Skeleton, Vec3, ramp, turn};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Sample {
    pub(super) flight: f32,
    pub(super) tuck: f32,
    jump_time: f32,
    compression: f32,
    lean: Vec3,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Response {
    previous: Sample,
    current: Sample,
    cruise: Vec3,
    airborne: bool,
    takeoff: f32,
    vertical: f32,
    impact: f32,
    elapsed: f32,
}

impl Response {
    pub(super) fn step(&mut self, velocity: Vec3, grounded: bool, dt: f32) {
        self.previous = self.current;
        let s = &mut self.current;
        // A short velocity history gives an acceleration cue even on a sudden stop.
        let horizontal = velocity.with_y(0.);
        let target = if grounded {
            ((horizontal - self.cruise) * 0.145).clamp_length_max(0.38)
        } else {
            Vec3::ZERO
        };
        self.cruise = self.cruise.lerp(horizontal, 1. - (-dt / 0.15).exp());
        s.lean = s.lean.lerp(target, 1. - (-dt / 0.06).exp());
        if grounded {
            if self.airborne {
                // A floor collision can shorten the last tick of a fall.
                self.impact = (-self.vertical.min(velocity.y) / 8.).clamp(0., 1.);
                self.elapsed = 0.;
            }
            self.elapsed += dt;
            s.flight = (s.flight - dt / 0.16).max(0.);
            s.tuck = 0.;
            s.compression = self.impact
                * ramp(0., 0.095, self.elapsed)
                * (1. - ramp(0.095, 0.43, self.elapsed));
        } else {
            if !self.airborne {
                self.takeoff = velocity.y.max(2.);
            }
            s.flight = (s.flight + dt / 0.105).min(1.);
            let falling = -velocity.y / self.takeoff;
            s.jump_time = 0.08 + 0.28 * (1. + falling).clamp(0., 2.);
            s.tuck = s.flight * (1. - ramp(0.25, 0.98, falling));
            s.compression = (s.compression - dt / 0.075).max(0.);
        }
        self.vertical = velocity.y;
        self.airborne = !grounded;
    }
    pub(super) fn extending(&self) -> bool {
        self.previous.tuck == 1. && self.current.tuck < 1.
    }

    pub(super) fn sample(&self, alpha: f32) -> Sample {
        let (a, b) = (self.previous, self.current);
        let mix = |x: f32, y: f32| x + (y - x) * alpha;
        Sample {
            flight: mix(a.flight, b.flight),
            tuck: mix(a.tuck, b.tuck),
            jump_time: mix(a.jump_time, b.jump_time),
            compression: mix(a.compression, b.compression),
            lean: a.lean.lerp(b.lean, alpha),
        }
    }
}

impl Sample {
    pub(super) fn jump(self, rig: &Rig, layers: &mut Vec<Layer>) {
        if self.tuck <= 0. {
            return;
        }
        if let Some(clip) = rig.lib.clip("Jump_Start") {
            let w = self.tuck * 0.84;
            for l in layers.iter_mut() {
                l.w *= 1. - w;
            }
            layers.push(Layer {
                clip,
                t: self.jump_time.max(0.08),
                looped: false,
                w,
            });
        }
    }

    pub(super) fn apply(
        self,
        rig: &Rig,
        body: &Skeleton,
        palette: &mut [Mat4],
        yaw: f32,
        legs: f32,
    ) {
        if self.compression == 0. && self.flight == 0. && self.lean.length_squared() < 1e-8 {
            return;
        }
        let joint = |b| rig.joint[b as usize];
        let at = |b, p: &[Mat4]| p[joint(b)].transform_point3(body.rest(b));
        let upper = [
            Spine1, Spine2, Spine3, Neck, Head, ClavicleL, UpperArmL, LowerArmL, HandL, ClavicleR,
            UpperArmR, LowerArmR, HandR,
        ]
        .map(joint);
        if self.compression > 0. {
            // Lower the hips while keeping both shoe transforms in place.
            let shift = -Vec3::Y * (0.28 * body.bound.hip() * self.compression);
            let forward = Quat::from_rotation_y(legs) * Vec3::Z;
            for [hip, knee, foot, toe] in
                [[ThighL, CalfL, FootL, BallL], [ThighR, CalfR, FootR, BallR]]
            {
                let (h, k, f) = (at(hip, palette), at(knee, palette), at(foot, palette));
                let hip_goal = h + shift;
                // Preserve the capture's bend plane as compression fades.
                let axis = (f - h).normalize_or(-Vec3::Y);
                let bend = k - h - axis * axis.dot(k - h);
                let pole = (bend + forward * (0.08 * self.compression)).normalize_or(forward);
                let (knee_goal, ankle_goal) =
                    body::motion::two_bone(hip_goal, f, pole, h.distance(k), k.distance(f));
                for i in [foot, toe].map(joint) {
                    palette[i] = Mat4::from_translation(ankle_goal - f) * palette[i];
                }
                for (bone, start, end, to, tip) in [
                    (hip, h, k, hip_goal, knee_goal),
                    (knee, k, f, knee_goal, ankle_goal),
                ] {
                    let q =
                        Quat::from_rotation_arc((end - start).normalize(), (tip - to).normalize());
                    let i = joint(bone);
                    palette[i] = Mat4::from_rotation_translation(q, to - q * start) * palette[i];
                }
            }
            for i in upper.into_iter().chain([joint(Pelvis)]) {
                palette[i] = Mat4::from_translation(shift) * palette[i];
            }
        }
        let lean = Quat::from_rotation_y(-yaw) * self.lean;
        let pitch = lean.z + 0.38 * self.compression;
        let roll = -lean.x;
        turn(
            palette,
            &upper,
            at(Spine1, palette),
            Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll),
        );
        turn(
            palette,
            &[joint(Neck), joint(Head)],
            at(Neck, palette),
            Quat::from_rotation_z(-0.65 * roll) * Quat::from_rotation_x(-0.65 * pitch),
        );
        for (side, bones) in [
            (1., [UpperArmL, LowerArmL, HandL]),
            (-1., [UpperArmR, LowerArmR, HandR]),
        ] {
            let spread = 0.54 * (self.flight - self.tuck) + 0.16 * self.compression;
            turn(
                palette,
                &bones.map(joint),
                at(bones[0], palette),
                Quat::from_rotation_z(side * spread)
                    * Quat::from_rotation_x(-0.85 * self.compression),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HumanPool, Humans};
    use super::*;
    use std::collections::BTreeMap;
    const DT: f32 = 1. / 60.;
    fn actor() -> (Humans, u32) {
        let pool = HumanPool {
            count: 1,
            variety: 1,
            ..Default::default()
        };
        let mut h = Humans::new(&BTreeMap::from([("runner".into(), pool)]));
        let id = h.spawn("runner", Vec3::ZERO, 0.).unwrap().unwrap();
        h.tick(DT);
        (h, id)
    }
    fn step(h: &mut Humans, id: u32, delta: Vec3, grounded: bool) {
        h.tick_start();
        let p = h.people.get_mut(&id).unwrap();
        p.pos += delta;
        p.grounded = grounded;
        h.tick(DT);
    }
    #[test]
    fn airborne_motion_is_opt_in_and_freezes_the_stride() {
        let (mut h, id) = actor();
        let step_up = Vec3::new(0., 0.06, 0.05);
        step(&mut h, id, step_up, false);
        let p = &h.people[&id];
        assert!(!p.motion && p.to.phase > 0. && p.response.current.flight == 0.);
        let phase = p.to.phase;
        h.people.get_mut(&id).unwrap().motion = true;
        for i in 0..10 {
            step(
                &mut h,
                id,
                Vec3::new(0., 0.06 - i as f32 * 0.006, 0.05),
                false,
            );
        }
        let p = &h.people[&id];
        assert_eq!(p.to.phase, phase);
        for foot in ["foot_l", "foot_r"] {
            let height = h.joint(id, foot).unwrap().y - p.pos.y;
            assert!(height > 0.22, "{foot} height {height}");
        }
        step(&mut h, id, Vec3::Y * -5., true);
        let s = &h.people[&id].response;
        assert_eq!(s.sample(0.).flight, 0.);
        assert_eq!(s.sample(1.).compression, 0.);
    }
    #[test]
    fn harder_landings_bend_deeper_with_both_shoes_planted() {
        let depth = |speed: f32| {
            let (mut h, id) = actor();
            h.people.get_mut(&id).unwrap().motion = true;
            let hips = h.joint(id, "hips").unwrap();
            let feet = ["foot_l", "foot_r"].map(|name| h.joint(id, name).unwrap());
            step(&mut h, id, Vec3::Y * speed * DT, false);
            step(&mut h, id, Vec3::NEG_Y * speed * DT, false);
            for _ in 0..6 {
                step(&mut h, id, Vec3::ZERO, true);
            }
            for (name, rest) in ["foot_l", "foot_r"].into_iter().zip(feet) {
                assert!(h.joint(id, name).unwrap().distance(rest) < 1e-4);
            }
            let drop = hips.y - h.joint(id, "hips").unwrap().y;
            assert!(h.joint(id, "knee_l").unwrap().z > hips.z + 0.1);
            for _ in 0..30 {
                step(&mut h, id, Vec3::ZERO, true);
            }
            assert!(h.joint(id, "hips").unwrap().distance(hips) < 1e-4);
            drop
        };
        assert!(depth(8.) > depth(2.) + 0.1);
    }
    #[test]
    fn running_lands_on_a_support_foot_at_different_takeoff_phases() {
        let travel = Vec3::Z * 4.1 * DT;
        for run_ticks in [30, 37, 45, 54, 60] {
            let (mut h, id) = actor();
            h.people.get_mut(&id).unwrap().motion = true;
            for _ in 0..run_ticks {
                step(&mut h, id, travel, true);
            }
            for i in 1..=37 {
                let dy = (4.75 - i as f32 * DT * 15.) * DT;
                step(&mut h, id, travel + Vec3::Y * dy, i == 37);
            }
            let foot = |h: &Humans, name| h.joint(id, name).unwrap();
            let support = if foot(&h, "foot_l").y < foot(&h, "foot_r").y {
                "foot_l"
            } else {
                "foot_r"
            };
            let contact = foot(&h, support);
            assert!(contact.y < 0.18, "airborne at touchdown: {contact}");
            for _ in 0..3 {
                step(&mut h, id, travel, true);
            }
            let drift = (foot(&h, support) - contact).with_y(0.).length();
            assert!(
                drift < 0.07,
                "{support} slipped {drift} m after {run_ticks} ticks"
            );
        }
    }

    #[test]
    fn lean_reverses_under_braking_and_interpolates_between_ticks() {
        let mut response = Response::default();
        response.step(Vec3::Z * 5., true, DT);
        let middle = response.sample(0.5).lean.z;
        assert!(middle > 0. && middle < response.sample(1.).lean.z);
        for _ in 0..60 {
            response.step(Vec3::Z * 5., true, DT);
        }
        for _ in 0..4 {
            response.step(Vec3::ZERO, true, DT);
        }
        assert!(response.sample(1.).lean.z < -0.1);
    }
}
