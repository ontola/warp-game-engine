//! Two hinges per finger on the open hm08 mesh. Fitted once, after the
//! existing wrist and face joints, so the shared motion clips stay intact.
use super::*;

pub(crate) struct Fingers {
    first: usize,
    wrists: [usize; 2],
}

// From wrist in thousandths of stature, in hand_frame coordinates
// (forward, dorsal, towards thumb). Knuckle and second joint, thumb first.
const PIVOTS: [[[f32; 3]; 2]; 5] = [
    [[26., -7., 22.], [44., -14., 34.]],
    [[54., 9., 18.], [77., 8., 24.]],
    [[55., 10., 5.], [80., 11., 6.]],
    [[52., 10., -7.], [75., 11., -8.]],
    [[48., 7., -17.], [65., 7., -21.]],
];

// The fingers fan out past the webbing. Follow those channels in the
// open mesh rather than cutting the fingertips into parallel strips.
fn weights(p: Vec3) -> (usize, f32, f32) {
    let digit = if p.x < 63. && p.z > 17. && p.y < -1. {
        0
    } else if p.z > 12. + ((p.x - 52.) * 0.25).clamp(0., 5.) {
        1
    } else if p.z > 0. {
        2
    } else if p.z > -11. - ((p.x - 49.) * 0.26).clamp(0., 5.) {
        3
    } else {
        4
    };
    let [base, mid] = PIVOTS[digit];
    let mut bend = ramp(base[0] - 10., base[0] + 9., p.x);
    if digit == 0 {
        bend *= ramp(16., 28., p.z) * ramp(0., 7., -p.y);
    }
    (digit, bend, ramp(mid[0] - 6., mid[0] + 6., p.x))
}

impl Character {
    /// Opt in on a fitted anatomical human with open hands, before upload.
    pub fn articulate_fingers(&mut self, height: f32) -> Result<(), String> {
        if self.fingers.is_some() {
            return Ok(());
        }
        let first = self.joints.len();
        if first + 20 > skinning::MAX_JOINTS || !height.is_finite() || height <= 0. {
            return Err("invalid size or joint budget for finger rig".into());
        }
        let wrist = |name| {
            self.joints
                .iter()
                .position(|(n, _)| n == name)
                .ok_or("missing hand joint")
        };
        let wrists = [wrist("RightHand")?, wrist("LeftHand")?];
        let unit = height * 0.001;
        for (i, (side, sign)) in SIDES.into_iter().enumerate() {
            let frame = render::humans::hand_frame(i == 1);
            let origin = self.joints[wrists[i]].1.w_axis.truncate();
            let mirror = Vec3::new(1., 1., sign);
            let start = self.joints.len();
            for (name, points) in ["Thumb", "Index", "Middle", "Ring", "Little"]
                .into_iter()
                .zip(PIVOTS)
            {
                for (j, point) in points.into_iter().enumerate() {
                    let pivot = origin + frame * (Vec3::from(point) * mirror * unit);
                    self.joints
                        .push((format!("{side}{name}{j}"), Mat4::from_translation(pivot)));
                }
            }
            for surface in &mut self.surfaces {
                if surface.material.name != "warp-human-4" {
                    continue;
                }
                for (v, inf) in surface.vertices.iter().zip(&mut surface.influences) {
                    // The anatomical fitter puts the hand in slot 4, with
                    // leg weights zero on both arms. Preserve wrist seams.
                    if inf.joints[4] as usize != wrists[i] || inf.weights[4] == 0. {
                        continue;
                    }
                    let p = (frame.inverse() * (Vec3::from(v.pos) - origin)) * mirror / unit;
                    let (digit, bend, tip) = weights(p);
                    if bend == 0. {
                        continue;
                    }
                    debug_assert_eq!(&inf.weights[5..7], &[0., 0.]);
                    let w = inf.weights[4] * bend;
                    inf.weights[4] -= w;
                    inf.joints[5] = (start + digit * 2) as u32;
                    inf.joints[6] = inf.joints[5] + 1;
                    inf.weights[5] = w * (1. - tip);
                    inf.weights[6] = w * tip;
                }
            }
        }
        self.joint_count = self.joints.len();
        self.fingers = Some(Fingers { first, wrists });
        Ok(())
    }

    /// Right then left, thumb to little finger. Angles in radians for
    /// knuckle flexion, distal flexion and sideways adduction.
    pub fn pose_fingers(&self, palette: &mut [Mat4], angles: [[Vec3; 5]; 2]) {
        let Some(rig) = &self.fingers else { return };
        for (hand, digits) in angles.into_iter().enumerate() {
            let frame = render::humans::hand_frame(hand == 1);
            let wrist = palette[rig.wrists[hand]];
            let pivot = |j: usize, rot: Quat| {
                let p = self.joints[j].1.w_axis.truncate();
                let q = frame * rot * frame.inverse();
                Mat4::from_rotation_translation(q, p - q * p)
            };
            for (k, a) in digits.into_iter().enumerate() {
                let j = rig.first + 10 * hand + 2 * k;
                let spread = Quat::from_rotation_y(SIDES[hand].1 * a.z);
                palette[j] = wrist * pivot(j, spread * Quat::from_rotation_z(-a.x));
                palette[j + 1] = palette[j] * pivot(j + 1, Quat::from_rotation_z(-a.y));
            }
        }
    }
}
