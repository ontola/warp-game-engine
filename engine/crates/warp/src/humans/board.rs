//! A reversible transition from standing to the car seat. The game moves
//! the root across the sill and supplies the door side in vehicle space.
use super::{Bone::*, Mat4, Quat, Rig, Skeleton, Vec3, ramp, sit, turn};

pub(super) fn apply(rig: &Rig, body: &Skeleton, palette: &mut [Mat4], t: f32, side: f32) {
    if t <= 0. {
        return;
    }
    let joint = |b| rig.joint[b as usize];
    let at = |b, p: &[Mat4]| p[joint(b)].transform_point3(body.rest(b));
    let side = if side > 0. { 1. } else { -1. };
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
                apply(rig, body, &mut pose, i as f32 / 60., side);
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
