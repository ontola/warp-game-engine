//! Procedural ledge contacts. The game places the root and supplies the
//! centre of the lip in the actor's local frame, measured from the feet.
use super::{Bone, Bone::*, Mat4, Quat, Rig, Skeleton, Vec3, ramp, turn};

struct Body<'a> {
    rig: &'a Rig,
    skeleton: &'a Skeleton,
    palette: &'a mut [Mat4],
}

impl Body<'_> {
    fn joint(&self, b: Bone) -> usize {
        self.rig.joint[b as usize]
    }
    fn at(&self, b: Bone) -> Vec3 {
        self.palette[self.joint(b)].transform_point3(self.skeleton.rest(b))
    }

    // Keep the segment lengths of the fitted actor even for unreachable
    // targets. Rotating both segments from their bind pose avoids the
    // near-180 degree swing of a hanging arm as it reaches straight up.
    fn limb(&mut self, bones: [Bone; 3], target: Vec3, pole: Vec3, weight: f32) {
        if weight <= 0. {
            return;
        }
        let [a, b, c] = bones;
        let (root, mid, end) = (self.at(a), self.at(b), self.at(c));
        // Blend the bend direction too. Re-solving a resting wrist with
        // a climbing pole would still move the elbow at zero weight.
        let axis = (end - root).normalize_or(-Vec3::Y);
        let natural = mid - root - axis * axis.dot(mid - root);
        let pole = natural.lerp(pole, weight);
        let (bend, tip) = body::motion::two_bone(
            root,
            end.lerp(target, weight),
            pole,
            root.distance(mid),
            mid.distance(end),
        );
        for (start, next, from, to) in [(a, b, root, bend), (b, c, bend, tip)] {
            let origin = self.skeleton.rest(start);
            let dir = (self.skeleton.rest(next) - origin).normalize();
            let q = Quat::from_rotation_arc(dir, (to - from).normalize());
            self.palette[self.joint(start)] = Mat4::from_rotation_translation(q, from - q * origin);
        }
        let shift = Mat4::from_translation(tip - end);
        let i = self.joint(c);
        self.palette[i] = shift * self.palette[i];
        if matches!(c, FootL | FootR) {
            let j = self.joint(if c == FootL { BallL } else { BallR });
            self.palette[j] = shift * self.palette[j];
        }
    }
}

pub(super) fn apply(
    rig: &Rig,
    body: &Skeleton,
    palette: &mut [Mat4],
    pose: &str,
    t: f32,
    edge: Vec3,
) {
    let mut actor = Body {
        rig,
        skeleton: body,
        palette,
    };
    let vault = pose == "vault";
    let grab = pose == "grab";
    let pull = if grab { 0. } else { t };
    let reach = if grab { ramp(0., 0.82, t) } else { 1. };
    let swing = (t * std::f32::consts::PI).sin().max(0.);
    let weight = if vault {
        ramp(0., 0.38, t) * (1. - ramp(0.60, 1., t))
    } else {
        reach * (1. - ramp(0.69, 1., pull))
    };
    let hip = actor.at(Pelvis);
    // Keep shorter and taller climbers at the same handhold.
    let shoulder = actor.at(UpperArmL);
    let arm =
        shoulder.distance(actor.at(LowerArmL)) + actor.at(LowerArmL).distance(actor.at(HandL));
    let adjust = (1.80 - shoulder.y - arm * 0.73).clamp(-0.2, 0.2)
        * if vault {
            0.
        } else {
            reach * (1. - ramp(0.12, 0.6, pull))
        };
    let shift = Vec3::Y * adjust
        + if vault {
            Vec3::X * (0.13 * weight)
        } else {
            Vec3::ZERO
        };
    for &j in &rig.joint {
        actor.palette[j] = Mat4::from_translation(shift) * actor.palette[j];
    }
    let lean = if vault {
        0.92 * weight
    } else {
        weight * (0.18 + 1.08 * ramp(0.10, 0.65, pull))
    };
    let upper = [
        Spine1, Spine2, Spine3, Neck, Head, ClavicleL, UpperArmL, LowerArmL, HandL, ClavicleR,
        UpperArmR, LowerArmR, HandR,
    ]
    .map(|b| actor.joint(b));
    turn(
        actor.palette,
        &upper,
        hip + shift,
        Quat::from_rotation_z(if vault { 0.40 * weight } else { 0. }) * Quat::from_rotation_x(lean),
    );
    let neck = actor.at(Neck);
    turn(
        actor.palette,
        &[actor.joint(Neck), actor.joint(Head)],
        neck,
        Quat::from_rotation_x(
            -0.58 * lean
                - if vault {
                    0.
                } else {
                    0.31 * weight * (1. - ramp(0., 0.4, pull))
                },
        ),
    );

    for (side, arms, legs) in [
        (1., [UpperArmL, LowerArmL, HandL], [ThighL, CalfL, FootL]),
        (-1., [UpperArmR, LowerArmR, HandR], [ThighR, CalfR, FootR]),
    ] {
        let left = side > 0.;
        let release = if left { 0.43 } else { 0.48 };
        let plant = if vault {
            ramp(0., 0.27, t) * (1. - ramp(0.4, 0.72, t))
        } else {
            reach * (1. - ramp(release, release + 0.29, pull))
        };
        let hand = if vault && left {
            actor.at(UpperArmL) + Vec3::new(0.29, 0.05, 0.30)
        } else {
            // X adjusts the half-span between planted hands during a traverse.
            Vec3::new(
                side * (0.245 + edge.x.clamp(-0.1, 0.1)),
                edge.y + 0.025,
                edge.z - 0.047,
            )
        };
        let w = if vault && left { swing } else { plant };
        actor.limb(arms, hand, Vec3::new(side * 0.68, -0.7, -0.68), w);
        // Fingers over the lip, palm down. Release into the rest orientation.
        let i = actor.joint(arms[2]);
        let base = body.to_rest[arms[2] as usize]
            .to_scale_rotation_translation()
            .1;
        let palm = Quat::from_rotation_z(side * std::f32::consts::FRAC_PI_2)
            * rig.palms[if left { 1 } else { 0 }];
        let q = base.slerp(palm, w);
        let wrist = actor.at(arms[2]);
        actor.palette[i] = Mat4::from_rotation_translation(q, wrist - q * body.rest(arms[2]));

        let foot = actor.at(legs[2]);
        let (goal, pole, step) = if vault {
            let beat = if left { t } else { t - 0.09 };
            let tuck = ramp(0., 0.32, beat) * (1. - ramp(0.55, 0.91, beat));
            (
                Vec3::new(0.35 + 0.12 * side, foot.y + 0.65, 0.27 * side),
                Vec3::new(0.67 + side * 0.26, 0., 1.),
                tuck,
            )
        } else {
            // Brace on the facade, then hook the leading foot over the lip
            // while the trailing leg pushes off and follows.
            let step = if left {
                ramp(0.25, 0.61, pull)
            } else {
                ramp(0.53, 0.87, pull)
            };
            let brace = Vec3::new(
                side * 0.19,
                foot.y + if left { 0.25 } else { 0.07 },
                edge.z - 0.19,
            );
            let hook = edge.with_x(0.)
                + Vec3::new(side * 0.17, foot.y + 0.035, if left { 0.22 } else { 0.32 });
            let up = Vec3::Y * (0.23 * 4. * step * (1. - step));
            let plant = if left { 0.81 } else { 0.9 };
            (
                brace.lerp(hook, step) + up,
                Vec3::new(side * 0.94, 0., 0.52),
                reach * (1. - ramp(plant, 1., pull)),
            )
        };
        actor.limb(legs, goal, pole, step);
    }
}

#[cfg(test)]
mod tests {
    use super::super::JOINTS;
    use super::*;

    #[test]
    fn a_grab_meets_the_hang_and_releases_into_a_standing_pose() {
        let rig = Rig::shared().unwrap();
        let body = &rig.skeleton;
        let mut rest = vec![Mat4::IDENTITY; rig.character.joint_count];
        for (bone, _) in JOINTS {
            rest[rig.joint[bone as usize]] = body.to_rest[bone as usize];
        }
        let pos =
            |pose: &[Mat4], b: Bone| pose[rig.joint[b as usize]].transform_point3(body.rest(b));
        let sample = |name: &str, t: f32| {
            let mut pose = rest.clone();
            apply(rig, body, &mut pose, name, t, Vec3::new(0., 1.8, 0.36));
            pose
        };
        let grab = sample("grab", 1.);
        let hang = sample("climb", 0.);
        let stand = sample("climb", 1.);
        for (b, _) in JOINTS {
            assert!(pos(&grab, b).distance(pos(&hang, b)) < 1e-4);
            assert!(pos(&stand, b).distance(pos(&rest, b)) < 1e-4);
        }
        for name in ["vault", "grab", "climb"] {
            for i in 0..=60 {
                let pose = sample(name, i as f32 / 60.);
                assert!(pose.iter().all(|m| m.is_finite()));
                for chain in [
                    [UpperArmL, LowerArmL, HandL],
                    [UpperArmR, LowerArmR, HandR],
                    [ThighL, CalfL, FootL],
                    [ThighR, CalfR, FootR],
                ] {
                    for pair in chain.windows(2) {
                        let length = |p: &[Mat4]| pos(p, pair[0]).distance(pos(p, pair[1]));
                        assert!((length(&pose) - length(&rest)).abs() < 1e-4);
                    }
                }
            }
        }
    }
}
