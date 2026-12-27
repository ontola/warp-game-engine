//! Riding a bicycle (`pose = "cycle"`): the game puts the hips, chest, hands
//! and feet where its bike wants them (`humans.set(id, {ride = {...}})`, in
//! the person's own space: +x left, +y up, +z ahead, metres from the feet
//! position), and the body follows: the trunk leans from the hips to the
//! chest, the shoulders turn with the bars, the body comes closer to them
//! until the elbows are bent, the arms and legs reach by two-bone IK with the
//! elbows out and the knees ahead, the feet stay along the pedals and the
//! head looks ahead. Someone thrown off (`loose = true`) keeps the trunk
//! where the game puts it.
use super::{Bone::*, Mat4, Quat, Rig, Skeleton, Vec3, turn};

/// From the wrist to the middle of a closed fist: metres along the hand and
/// out of its back.
const FIST: Vec3 = Vec3::new(0.09, -0.03, 0.0);

/// How far the arms stretch to the bars, as a part of their length. Straight
/// arms cannot soak up a bump, so a rider comes closer until they bend.
const BENT: f32 = 0.92;
/// How much of the bars' turn the shoulders follow.
const FOLLOW_BARS: f32 = 0.5;

/// Where the body's ends go (person space). The defaults are a rider
/// standing on the pedals of a mountain bike, cranks level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ride {
    pub pelvis: Vec3,
    pub chest: Vec3,
    pub hand_l: Vec3,
    pub hand_r: Vec3,
    pub foot_l: Vec3,
    pub foot_r: Vec3,
    /// Off the bike: the trunk does not move or turn towards the hands.
    pub loose: bool,
}

impl Default for Ride {
    fn default() -> Self {
        Self {
            pelvis: Vec3::new(0.0, 0.92, -0.18),
            chest: Vec3::new(0.0, 1.28, 0.12),
            hand_l: Vec3::new(0.3, 1.0, 0.42),
            hand_r: Vec3::new(-0.3, 1.0, 0.42),
            foot_l: Vec3::new(0.12, 0.33, 0.13),
            foot_r: Vec3::new(-0.12, 0.33, -0.13),
            loose: false,
        }
    }
}

impl Ride {
    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self {
            pelvis: self.pelvis.lerp(o.pelvis, t),
            chest: self.chest.lerp(o.chest, t),
            hand_l: self.hand_l.lerp(o.hand_l, t),
            hand_r: self.hand_r.lerp(o.hand_r, t),
            foot_l: self.foot_l.lerp(o.foot_l, t),
            foot_r: self.foot_r.lerp(o.foot_r, t),
            loose: if t < 0.5 { self.loose } else { o.loose },
        }
    }

    pub fn is_finite(&self) -> bool {
        [self.pelvis, self.chest, self.hand_l, self.hand_r, self.foot_l, self.foot_r].iter().all(|v| v.is_finite())
    }
}

/// Turn the shoulders with the bars and bring the whole body towards them
/// until both arms reach their grips with bent elbows; the legs make up for
/// it. `upper` is the body above the hips.
fn come_closer(at: &impl Fn(super::Bone, &[Mat4]) -> Vec3, r: &Ride, upper: &[usize], all: &[usize], palette: &mut [Mat4]) {
    let bars = r.hand_l - r.hand_r;
    let turned = -bars.z.atan2(bars.x.max(1e-3));
    turn(palette, &upper[1..], at(Spine2, palette), Quat::from_rotation_y(turned * FOLLOW_BARS));

    let [(left, short_l), (right, short_r)] = [(UpperArmL, LowerArmL, HandL, r.hand_l), (UpperArmR, LowerArmR, HandR, r.hand_r)].map(|(shoulder, elbow, hand, grip)| {
        let [s, e, h] = [shoulder, elbow, hand].map(|b| at(b, palette));
        (grip - s, s.distance(grip) - (s.distance(e) + e.distance(h)) * BENT - FIST.x)
    });
    // Along the middle of both arms, so nothing jumps when the other arm
    // becomes the one that is short.
    let pull = Mat4::from_translation((left + right).normalize_or_zero() * short_l.max(short_r).max(0.0));
    for &j in all { palette[j] = pull * palette[j]; }
}

/// Pose `palette` (at the rest pose) onto the bike. `size` turns person
/// metres into the model's space.
pub(super) fn apply(rig: &Rig, body: &Skeleton, palette: &mut [Mat4], ride: Ride, size: Vec3) {
    let joint = |b| rig.joint[b as usize];
    let at = |b, p: &[Mat4]| p[joint(b)].transform_point3(body.rest(b));
    let r = Ride {
        pelvis: ride.pelvis / size,
        chest: ride.chest / size,
        hand_l: ride.hand_l / size,
        hand_r: ride.hand_r / size,
        foot_l: ride.foot_l / size,
        foot_r: ride.foot_r / size,
        loose: ride.loose,
    };
    let all: Vec<usize> = rig.joint.to_vec();

    // The whole body leans so the trunk runs from the hips to the chest,
    // keeping its heading (the hips' left-right axis stays level about +z).
    let hips = at(Pelvis, palette);
    let trunk = (at(Spine3, palette) - hips).normalize_or(Vec3::Y);
    let want = (r.chest - r.pelvis).normalize_or(Vec3::Y);
    let lean = Quat::from_rotation_arc(trunk, want);
    // The pelvis tilts less than the back: most of the bend is in the spine.
    let pelvis_tilt = Quat::IDENTITY.slerp(lean, 0.45);
    turn(palette, &all, hips, pelvis_tilt);
    let shift = Mat4::from_translation(r.pelvis - hips);
    for &j in &all { palette[j] = shift * palette[j]; }
    let upper = [Spine1, Spine2, Spine3, Neck, Head, ClavicleL, UpperArmL, LowerArmL, HandL, ClavicleR, UpperArmR, LowerArmR, HandR].map(joint);
    let waist = at(Spine1, palette);
    let now = (at(Spine3, palette) - waist).normalize_or(Vec3::Y);
    let back = Quat::from_rotation_arc(now, (r.chest - waist).normalize_or(want));
    turn(palette, &upper, waist, back);
    // A little round in the upper back, the shoulders forward to the bars.
    let chest = at(Spine3, palette);
    turn(palette, &upper[2..], chest, Quat::from_rotation_x(0.12));
    if !r.loose { come_closer(&at, &r, &upper, &all, palette); }

    // The head comes up to see the trail ahead.
    let neck = at(Neck, palette);
    let face = palette[joint(Head)].transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
    let level = Vec3::new(face.x, 0.0, face.z).normalize_or(Vec3::Z);
    let ahead = (level + Vec3::new(0.0, -0.35, 0.0)).normalize();
    turn(palette, &[joint(Neck), joint(Head)], neck, Quat::IDENTITY.slerp(Quat::from_rotation_arc(face, ahead), 0.85));

    // Legs: knees ahead and a little out, the feet flat along the pedals.
    for (sign, [hip, knee, foot, toe], goal) in [(1.0f32, [ThighL, CalfL, FootL, BallL], r.foot_l), (-1.0, [ThighR, CalfR, FootR, BallR], r.foot_r)] {
        let (h, k, f) = (at(hip, palette), at(knee, palette), at(foot, palette));
        let (bend, ankle) = body::motion::two_bone(h, goal, Vec3::new(sign * 0.25, 0.1, 1.0), h.distance(k), k.distance(f));
        for (bone, start, end, to, tip) in [(hip, h, k, h, bend), (knee, k, f, bend, ankle)] {
            let q = Quat::from_rotation_arc((end - start).normalize_or(Vec3::NEG_Y), (tip - to).normalize_or(Vec3::NEG_Y));
            let j = joint(bone);
            palette[j] = Mat4::from_rotation_translation(q, to - q * start) * palette[j];
        }
        // The foot and toes go with the ankle (each joint is posed on its
        // own), then lose what the chain did to them, so the foot points
        // ahead, toes a touch down.
        let follow = Mat4::from_translation(ankle - f);
        for b in [foot, toe] { palette[joint(b)] = follow * palette[joint(b)]; }
        let (_, rot, _) = palette[joint(foot)].to_scale_rotation_translation();
        let (_, rest_rot, _) = body.to_rest[foot as usize].to_scale_rotation_translation();
        let level = rest_rot * rot.inverse();
        turn(palette, &[joint(foot), joint(toe)], ankle, Quat::from_rotation_x(0.12) * level);
        let _ = sign;
    }

    // Arms: each fist closes on its grip, elbows out and down. The hand
    // carries on from the forearm, bent up a little at the wrist, its back to
    // the sky, so it lies over a bar and still looks right thrown off one.
    for (left, [elbow, hand], grip) in [(false, [LowerArmR, HandR], r.hand_r), (true, [LowerArmL, HandL], r.hand_l)] {
        let mut wrist = grip;
        let mut hold = Quat::IDENTITY;
        for _ in 0..3 {
            let side = if left { 1.0 } else { -1.0 };
            body.arms.reach_bent(palette, left, wrist, Vec3::new(side, 0.15, -0.35));
            let forearm = (at(hand, palette) - at(elbow, palette)).normalize_or(Vec3::Z);
            let sky = Vec3::new(if left { 0.25 } else { -0.25 }, 1.0, 0.0);
            let along = (forearm + 0.35 * sky.reject_from_normalized(forearm).normalize_or(Vec3::Y)).normalize();
            let back = sky.reject_from_normalized(along).normalize_or(Vec3::Y);
            hold = Quat::from_mat3(&glam::Mat3::from_cols(along, back, along.cross(back)));
            wrist = grip - hold * FIST;
        }
        let q = hold * render::humans::hand_frame(left).inverse();
        let i = joint(hand);
        palette[i] = Mat4::from_rotation_translation(q, at(hand, palette) - q * body.rest(hand));
    }
}

#[cfg(test)]
mod tests {
    use super::super::Humans;
    use super::*;
    use crate::humans::HumanPool;

    /// Steering and pitching the bike in small steps moves the arms in small
    /// steps too: the elbows stay out and never flip to the other side.
    #[test]
    fn elbows_stay_out_and_bent_while_the_bike_moves() {
        let pools = std::collections::BTreeMap::from([("rider".to_owned(), HumanPool { count: 1, ..Default::default() })]);
        let mut h = Humans::new(&pools);
        let id = h.spawn("rider", Vec3::ZERO, 0.0).unwrap().unwrap();
        h.people.get_mut(&id).unwrap().pose = "cycle".into();
        let mut last: Option<[Vec3; 2]> = None;
        for i in 0..400 {
            let t = i as f32 * 0.05;
            let (steer, pitch) = (0.5 * (t * 1.3).sin(), 0.14 * (t * 0.9).sin());
            let mut ride = Ride::default();
            let bars = Vec3::new(0.0, 1.0 + pitch, 0.5 + pitch.abs());
            let across = Quat::from_rotation_y(steer) * Vec3::X * 0.36;
            (ride.hand_l, ride.hand_r) = (bars + across, bars - across);
            h.people.get_mut(&id).unwrap().ride = ride;
            h.tick(1.0 / 60.0);
            let at = |n: &str| h.joint(id, n).unwrap();
            let elbows = ["l", "r"].map(|s| {
                let [shoulder, elbow, hand] = ["shoulder", "elbow", "hand"].map(|j| at(&format!("{j}_{s}")));
                let arm = shoulder.distance(elbow) + elbow.distance(hand);
                assert!(shoulder.distance(hand) < arm * 0.985, "{s} arm straight at step {i}");
                let out = (elbow - shoulder.lerp(hand, 0.5)).x * if s == "l" { 1.0 } else { -1.0 };
                assert!(out > 0.0, "{s} elbow points inward at step {i}: {out}");
                elbow
            });
            if let Some(last) = last {
                for (a, b) in last.iter().zip(&elbows) { assert!(a.distance(*b) < 0.04, "elbow jumped from {a} to {b} at step {i}"); }
            }
            last = Some(elbows);
        }
    }
}
