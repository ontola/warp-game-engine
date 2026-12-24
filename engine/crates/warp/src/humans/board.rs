//! A reversible transition from standing to the car seat. The game moves
//! the root across the sill and supplies the door side in vehicle space,
//! and where the outside hand holds the door.
use super::{Bone::*, Mat4, Quat, Rig, Skeleton, Vec3, climb::Body, ramp, sit, turn};

/// The outside hand on the door: the handle in the actor frame (metres from
/// the feet, already divided by the actor's size) and how firmly it holds
/// it, 0 to 1. The game moves the handle with the door, so the hand pulls
/// it open from outside and shut from the seat.
#[derive(Clone, Copy, Debug)]
pub(super) struct Door {
    pub handle: Vec3,
    pub weight: f32,
}

pub(super) fn apply(rig: &Rig, body: &Skeleton, palette: &mut [Mat4], t: f32, side: f32, door: Door) {
    let side = if side > 0. { 1. } else { -1. };
    if t > 0. {
        step_in(rig, body, palette, t, side);
    }
    if door.weight > 0. {
        hold_door(rig, body, palette, side, door);
    }
}

// The vehicle's outside is the actor's left on the driver's side.
fn door_arm(side: f32) -> [super::Bone; 3] {
    if side < 0. { [UpperArmL, LowerArmL, HandL] } else { [UpperArmR, LowerArmR, HandR] }
}

/// How firmly the posed outside hand holds the door. A long door swings out
/// of reach while it opens and comes back into reach as it closes, so the
/// hand lets go and takes hold where the arm can no longer or can again
/// reach the handle.
pub(super) fn grip(rig: &Rig, skeleton: &Skeleton, palette: &[Mat4], side: f32, door: Door) -> f32 {
    if door.weight <= 0. {
        return 0.;
    }
    let joint = |b: super::Bone| rig.joint[b as usize];
    let at = |b: super::Bone| palette[joint(b)].transform_point3(skeleton.rest(b));
    let [upper, fore, hand] = door_arm(side);
    let arm = at(upper).distance(at(fore)) * 1.27 + at(fore).distance(at(hand));
    door.weight * (1. - ramp(arm, arm * 1.25, at(upper).distance(door.handle)))
}

/// Lean from the waist towards a handle just beyond the arm's reach, as far
/// as a person would before taking a step (about 25 degrees).
fn lean(rig: &Rig, skeleton: &Skeleton, palette: &mut [Mat4], side: f32, door: Door) {
    let joint = |b: super::Bone| rig.joint[b as usize];
    let at = |b: super::Bone, p: &[Mat4]| p[joint(b)].transform_point3(skeleton.rest(b));
    let [upper, fore, hand] = door_arm(side);
    let arm = at(upper, palette).distance(at(fore, palette)) * 1.27 + at(fore, palette).distance(at(hand, palette));
    let waist = at(Spine1, palette);
    let shoulder = at(upper, palette);
    let short = shoulder.distance(door.handle) - 0.85 * arm;
    let toward = (door.handle - waist).with_y(0.);
    if short <= 0. || toward.length_squared() < 1e-6 {
        return;
    }
    // Past what leaning can make up, the hand lets go (`grip`) and so
    // the body straightens again.
    let torso = waist.distance(shoulder);
    let angle = (short / torso).min(0.45)
        * door.weight
        * (1. - ramp(0.45 * torso, 0.45 * torso + 0.25 * arm, short));
    let axis = Vec3::Y.cross(toward.normalize());
    let body = [
        Spine1, Spine2, Spine3, Neck, Head, ClavicleL, UpperArmL, LowerArmL, HandL, ClavicleR,
        UpperArmR, LowerArmR, HandR,
    ]
    .map(joint);
    turn(palette, &body, waist, Quat::from_axis_angle(axis, angle));
}

fn hold_door(rig: &Rig, skeleton: &Skeleton, palette: &mut [Mat4], side: f32, door: Door) {
    let left = side < 0.;
    let sign = -side;
    let arm = door_arm(side);
    lean(rig, skeleton, palette, side, door);
    let weight = grip(rig, skeleton, palette, side, door);
    if weight <= 0. {
        return;
    }
    let door = Door { weight, ..door };
    let mut actor = Body { rig, skeleton, palette };
    let shoulder = actor.at(arm[0]);
    let reach = (door.handle - shoulder).normalize_or(Vec3::Z);
    // The fingers curl round the handle, so the wrist stops short of it.
    let hand = shoulder.distance(actor.at(arm[1])) * 0.27;
    let wrist = door.handle - reach * hand;
    actor.limb(arm, wrist, Vec3::new(sign * 0.55, -0.8, -0.25), door.weight);
    // Fingers along the reach, the back of the hand down and out: a hook
    // under a flap handle or round an interior pull.
    let back = (Vec3::new(sign * 0.35, -1., 0.) - reach * reach.dot(Vec3::new(sign * 0.35, -1., 0.)))
        .normalize_or(Vec3::NEG_Y);
    let hold = Quat::from_mat3(&glam::Mat3::from_cols(reach, back, reach.cross(back)))
        * render::humans::hand_frame(left).inverse();
    let i = actor.joint(arm[2]);
    let start = actor.palette[i].to_scale_rotation_translation().1.normalize();
    let q = start.slerp(hold, door.weight);
    let at = actor.at(arm[2]);
    actor.palette[i] = Mat4::from_rotation_translation(q, at - q * skeleton.rest(arm[2]));
}

fn step_in(rig: &Rig, body: &Skeleton, palette: &mut [Mat4], t: f32, side: f32) {
    let joint = |b| rig.joint[b as usize];
    let at = |b, p: &[Mat4]| p[joint(b)].transform_point3(body.rest(b));
    let standing = [FootL, FootR].map(|b| at(b, palette));
    let pelvis = at(Pelvis, palette);

    // Share the actual seat height and shoe positions with the driving pose.
    sit(rig, body, palette, None);
    let seated = ramp(0.06, 0.76, t);
    let lift = (pelvis - at(Pelvis, palette)) * (1. - seated);
    let shoes = [FootL, FootR].map(|b| at(b, palette));
    for &j in &rig.joint {
        palette[j] = Mat4::from_translation(lift) * palette[j];
    }

    // Keep the outside shoe low as the inside leg passes the sill. The
    // vehicle faces -Z, so its driver (-X) steps in with the right foot.
    let legs = [[ThighL, CalfL, FootL, BallL], [ThighR, CalfR, FootR, BallR]];
    for (i, [hip, knee, foot, toe]) in legs.into_iter().enumerate() {
        if t >= 1. {
            break;
        }
        let sign = if i == 0 { 1. } else { -1. };
        let inside = sign == side;
        let progress = if inside {
            ramp(0., 0.69, t)
        } else {
            ramp(0.35, 1., t)
        };
        let step = 4. * progress * (1. - progress);
        let offset = Vec3::new(sign * 0.21, 0.18, 0.055) * step;
        let goal = standing[i].lerp(shoes[i], progress) + offset;
        let (h, k, f) = (at(hip, palette), at(knee, palette), at(foot, palette));
        let (bend, ankle) = body::motion::two_bone(
            h,
            goal,
            Vec3::new(sign * step * 0.42, 0., 1.),
            h.distance(k),
            k.distance(f),
        );
        for (bone, start, end, to, tip) in [(hip, h, k, h, bend), (knee, k, f, bend, ankle)] {
            let q = Quat::from_rotation_arc((end - start).normalize(), (tip - to).normalize());
            let j = joint(bone);
            palette[j] = Mat4::from_rotation_translation(q, to - q * start) * palette[j];
        }
        for j in [foot, toe].map(joint) {
            palette[j] = Mat4::from_translation(ankle - f) * palette[j];
        }
    }

    // Duck under the roof, then straighten and bring the arms forward.
    let duck = ramp(0., 0.34, t) * (1. - ramp(0.64, 1., t));
    let upper = [
        Spine1, Spine2, Spine3, Neck, Head, ClavicleL, UpperArmL, LowerArmL, HandL, ClavicleR,
        UpperArmR, LowerArmR, HandR,
    ]
    .map(joint);
    turn(
        palette,
        &upper,
        at(Spine1, palette),
        Quat::from_rotation_z(-0.3 * side * duck) * Quat::from_rotation_x(0.69 * duck),
    );
    turn(
        palette,
        &[joint(Neck), joint(Head)],
        at(Neck, palette),
        Quat::from_rotation_x(-0.24 * duck),
    );
    let hands = ramp(0., 0.76, t);
    for (sign, arm) in [
        (1., [UpperArmL, LowerArmL, HandL]),
        (-1., [UpperArmR, LowerArmR, HandR]),
    ] {
        let joints = arm.map(joint);
        let brace = if sign == side { 0.14 } else { 0.48 };
        turn(
            palette,
            &joints,
            at(arm[0], palette),
            Quat::from_rotation_z(sign * (0.05 * hands + brace * duck))
                * Quat::from_rotation_x(-0.40 * hands - 0.88 * duck),
        );
        turn(
            palette,
            &joints[1..],
            at(arm[1], palette),
            Quat::from_rotation_x(-0.75 * hands),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::JOINTS;
    use super::*;

    #[test]
    fn the_outside_hand_takes_the_handle_in_reach_and_lets_go_out_of_it() {
        let rig = Rig::shared().unwrap();
        let body = &rig.skeleton;
        let mut rest = vec![Mat4::IDENTITY; rig.character.joint_count];
        for (b, _) in JOINTS {
            rest[rig.joint[b as usize]] = body.to_rest[b as usize];
        }
        let at = |b, p: &[Mat4]| p[rig.joint[b as usize]].transform_point3(body.rest(b));
        for (side, hand, other) in [(-1., HandL, HandR), (1., HandR, HandL)] {
            let shoulder = at(if side < 0. { UpperArmL } else { UpperArmR }, &rest);
            let handle = shoulder + Vec3::new(-side * 0.15, -0.25, 0.25);
            let mut pose = rest.clone();
            apply(rig, body, &mut pose, 0., side, Door { handle, weight: 1. });
            let fingers = handle.distance(at(hand, &pose));
            let w = grip(rig, body, &rest, side, Door { handle, weight: 1. });
            assert!(w > 0.99 && fingers > 0.03 && fingers < 0.12, "wrist {fingers} m from the handle, grip {w}");
            assert!(at(other, &pose).distance(at(other, &rest)) < 1e-4);
            let far = Door { handle: shoulder + Vec3::new(-side * 1.5, 0., 0.), weight: 1. };
            assert_eq!(grip(rig, body, &rest, side, far), 0.);
            let mut pose = rest.clone();
            apply(rig, body, &mut pose, 0., side, far);
            assert!(at(hand, &pose).distance(at(hand, &rest)) < 1e-4);
        }
    }

    #[test]
    fn both_sides_step_over_the_sill_and_finish_at_the_fitted_seat() {
        let rig = Rig::shared().unwrap();
        let body = &rig.skeleton;
        let mut rest = vec![Mat4::IDENTITY; rig.character.joint_count];
        for (b, _) in JOINTS {
            rest[rig.joint[b as usize]] = body.to_rest[b as usize];
        }
        let mut seated = rest.clone();
        sit(rig, body, &mut seated, None);
        let at = |b, p: &[Mat4]| p[rig.joint[b as usize]].transform_point3(body.rest(b));
        for side in [-1., 1.] {
            for i in 0..=60 {
                let mut pose = rest.clone();
                apply(rig, body, &mut pose, i as f32 / 60., side, Door { handle: Vec3::ZERO, weight: 0. });
                assert!(pose.iter().all(|m| m.is_finite()));
                for [hip, knee, foot] in [[ThighL, CalfL, FootL], [ThighR, CalfR, FootR]] {
                    for (a, b) in [(hip, knee), (knee, foot)] {
                        let length = |p: &[Mat4]| at(a, p).distance(at(b, p));
                        assert!((length(&pose) - length(&rest)).abs() < 1e-4);
                    }
                    if i == 60 {
                        for b in [hip, knee, foot] {
                            assert!(at(b, &pose).distance(at(b, &seated)) < 1e-4);
                        }
                    }
                }
                if i == 20 {
                    let [first, other] = if side < 0. {
                        [FootR, FootL]
                    } else {
                        [FootL, FootR]
                    };
                    assert!(at(first, &pose).y > at(other, &pose).y + 0.11);
                }
            }
        }
    }
}
