//! Procedural ledge contacts. The game places the root and supplies the
//! centre of the lip in the actor's local frame, measured from the feet,
//! with the distance travelled along the lip since the hang began in X.
use super::{Bone, Bone::*, Mat4, Quat, Rig, Skeleton, Vec3, ramp, turn};

pub(super) struct Body<'a> {
    pub rig: &'a Rig,
    pub skeleton: &'a Skeleton,
    pub palette: &'a mut [Mat4],
}

impl Body<'_> {
    pub fn joint(&self, b: Bone) -> usize {
        self.rig.joint[b as usize]
    }
    pub fn at(&self, b: Bone) -> Vec3 {
        self.palette[self.joint(b)].transform_point3(self.skeleton.rest(b))
    }

    // Keep the segment lengths of the fitted actor even for unreachable
    // targets. Rotating both segments from their bind pose avoids the
    // near-180 degree swing of a hanging arm as it reaches straight up.
    pub fn limb(&mut self, bones: [Bone; 3], target: Vec3, pole: Vec3, weight: f32) {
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

/// One stride of a hand-over-hand traverse along the lip, in metres.
const STRIDE: f32 = 0.28;

/// Hand over hand: each wrist stays where it was planted on the lip while
/// the other one moves. Going towards +X the +X hand reaches out first and
/// the other one follows it back to the usual span; going towards -X the
/// order turns round. Returns the wrist's offset from its resting place in
/// the actor frame and how far it is off the lip (0..1) after `travel`
/// metres along +X. Both hands rest at the usual span at zero.
fn shuffle(travel: f32, plus: bool) -> (f32, f32) {
    let phase = travel / STRIDE;
    let f = phase - phase.floor();
    let start = if plus { 0. } else { 0.5 };
    let moved = ramp(start, start + 0.5, f);
    let u = ((f - start) / 0.5).clamp(0., 1.);
    (STRIDE * (moved - f), 4. * u * (1. - u))
}

/// More about the hold, from `support`: how far the lip sticks out of the
/// wall (0 for a deep top) and, moving up with `climb_up`, how far below
/// the new lip the old one is, both in metres.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Lip {
    pub depth: f32,
    pub below: f32,
}

impl Lip {
    /// 1 for a sill too narrow to lay the fingers on, so they hook over it.
    pub fn thin(self) -> f32 {
        if self.depth > 0. { 1. - ramp(0.06, 0.14, self.depth) } else { 0. }
    }
}

/// The hands' progress from the old lip to the new one moving up: the
/// right hand leads, the left lets go once the right one holds.
pub(super) fn climb_up(t: f32, left: bool) -> f32 {
    if left { ramp(0.42, 0.95, t) } else { ramp(0., 0.55, t) }
}

pub(super) fn apply(
    rig: &Rig,
    body: &Skeleton,
    palette: &mut [Mat4],
    pose: &str,
    t: f32,
    edge: Vec3,
    lip: Lip,
) {
    let mut actor = Body {
        rig,
        skeleton: body,
        palette,
    };
    if pose == "mount" {
        return mount(&mut actor, t, edge, lip.below);
    }
    let vault = pose == "vault";
    let grab = pose == "grab";
    let up = pose == "climb_up";
    let pull = if grab || up { 0. } else { t };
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
            let (x, lift, drop) = if up {
                // Each hand leaves the old lip, swings out past it and
                // lands on the new one.
                let u = climb_up(t, left);
                (0., (std::f32::consts::PI * u).sin(), lip.below * (1. - u))
            } else {
                let (x, lift) = shuffle(edge.x, left);
                (x, lift, 0.)
            };
            // A moving hand comes off the lip and back a little.
            Vec3::new(
                side * 0.245 + x,
                edge.y + 0.012 + 0.035 * lip.thin() + 0.075 * lift - drop,
                edge.z - 0.047 - (0.04 + 0.08 * up as u8 as f32) * lift,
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

/// Getting up onto something about knee to chest high, such as a car's
/// bonnet: both palms go down on the edge, the leading knee comes up and
/// that foot is set on top, the body is pushed up over it and the trailing
/// foot steps up beside it. `edge` is the middle of the edge and `ground`
/// the height of the ground the climber left, both from the feet.
fn mount(actor: &mut Body, t: f32, edge: Vec3, ground: f32) {
    let ankle = actor.skeleton.rest(FootL).y;
    let hands = ramp(0., 0.22, t) * (1. - ramp(0.66, 0.92, t));
    // Lean in over the hands while they bear the weight, upright again
    // once standing on top.
    let lean = 0.62 * ramp(0., 0.3, t) * (1. - ramp(0.55, 0.95, t));
    let hip = actor.at(Pelvis);
    let upper = [
        Spine1, Spine2, Spine3, Neck, Head, ClavicleL, UpperArmL, LowerArmL, HandL, ClavicleR,
        UpperArmR, LowerArmR, HandR,
    ]
    .map(|b| actor.joint(b));
    turn(actor.palette, &upper, hip, Quat::from_rotation_x(lean));
    let neck = actor.at(Neck);
    turn(
        actor.palette,
        &[actor.joint(Neck), actor.joint(Head)],
        neck,
        Quat::from_rotation_x(-0.7 * lean),
    );
    for (side, arms, legs) in [
        (1., [UpperArmL, LowerArmL, HandL], [ThighL, CalfL, FootL]),
        (-1., [UpperArmR, LowerArmR, HandR], [ThighR, CalfR, FootR]),
    ] {
        let left = side > 0.;
        let palm = Vec3::new(side * 0.24, edge.y + 0.03, edge.z + 0.05);
        actor.limb(arms, palm, Vec3::new(side * 0.8, -0.3, -0.5), hands);
        let i = actor.joint(arms[2]);
        let base = actor.skeleton.to_rest[arms[2] as usize]
            .to_scale_rotation_translation()
            .1;
        let flat = Quat::from_rotation_z(side * std::f32::consts::FRAC_PI_2)
            * actor.rig.palms[if left { 1 } else { 0 }];
        let q = base.slerp(flat, hands);
        let wrist = actor.at(arms[2]);
        actor.palette[i] = Mat4::from_rotation_translation(q, wrist - q * actor.skeleton.rest(arms[2]));

        // The leading (left) foot goes up first and stays where it was set
        // down; the trailing one pushes off the ground, then follows.
        // Onto something chest high the arms lift the body first, so the
        // knee comes up later and less far.
        let high = ramp(0.9, 1.4, edge.y - ground);
        let (start, set) = if left { (0.12 + 0.2 * high, 0.42 + 0.12 * high) } else { (0.5 + 0.06 * high, 0.76) };
        let lift = ramp(start, set, t);
        let on = Vec3::new(side * 0.12, edge.y + ankle + 0.01, edge.z + if left { 0.2 } else { 0.27 });
        let off = Vec3::new(side * 0.12, ground + ankle, if left { 0. } else { -0.12 });
        // The knee rises above the line between the two footholds.
        let arc = Vec3::new(0., 0.22, 0.06) * (4. * lift * (1. - lift));
        let goal = off.lerp(on, lift) + arc;
        let weight = 1. - ramp(0.86, 1., t);
        actor.limb(legs, goal, Vec3::new(side * 0.15, 0.2, 1.), weight);
    }
}

#[cfg(test)]
mod tests {
    use super::super::JOINTS;
    use super::*;

    #[test]
    fn a_traverse_moves_one_hand_at_a_time_and_plants_the_other() {
        // In world terms (actor offset plus distance travelled) a hand
        // either stays put or is lifted off the lip, and the two hands
        // never move together.
        let world = |d: f32, plus: bool| shuffle(d, plus).0 + d;
        for direction in [1., -1.] {
            for i in 0..400 {
                let (d, next) = (direction * i as f32 * 0.003, direction * (i + 1) as f32 * 0.003);
                let lift = |x: f32| [true, false].map(|plus| shuffle(x, plus).1);
                assert!(lift(d).iter().any(|l| *l == 0.), "both hands off the lip at {d}");
                for (k, plus) in [true, false].into_iter().enumerate() {
                    if lift(d)[k] == 0. && lift(next)[k] == 0. {
                        assert!((world(next, plus) - world(d, plus)).abs() < 1e-5);
                    }
                }
            }
        }
        assert_eq!([shuffle(0., true), shuffle(0., false)], [(0., 0.), (0., 0.)]);
    }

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
            apply(rig, body, &mut pose, name, t, Vec3::new(0., 1.8, 0.36), Lip::default());
            pose
        };
        let grab = sample("grab", 1.);
        let hang = sample("climb", 0.);
        let stand = sample("climb", 1.);
        for (b, _) in JOINTS {
            assert!(pos(&grab, b).distance(pos(&hang, b)) < 1e-4);
            assert!(pos(&stand, b).distance(pos(&rest, b)) < 1e-4);
        }
        for name in ["vault", "mount", "grab", "climb", "climb_up"] {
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
