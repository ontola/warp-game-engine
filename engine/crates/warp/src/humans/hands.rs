//! Finger shapes for pools with `fingers = true`. Each pose names what the
//! hands are doing (resting, wrapped round a grip, hooked on a handle,
//! pressed flat on a lip) and the shapes blend with the same weights that
//! move the wrists, so a hand closes as it arrives and opens as it leaves.
use super::{Bone::*, Mat4, Person, Quat, Rig, SeatedActivity, Skeleton, climb::{Body, Lip, climb_up}, ramp};
use glam::Vec3;

/// Right then left, thumb to little finger: knuckle flexion, distal
/// flexion and sideways adduction in radians (`Character::pose_fingers`).
pub(super) type Digits = [[Vec3; 5]; 2];
type Hand = [Vec3; 5];

const fn d(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Hanging loose. The curl increases from the index to the little finger
/// as in a relaxed hand; the thumb lies along the index.
const RELAXED: Hand = [
    d(0.12, 0.22, 0.10),
    d(0.30, 0.38, 0.02),
    d(0.40, 0.46, 0.),
    d(0.50, 0.52, -0.03),
    d(0.60, 0.58, -0.06),
];
/// Wrapped round a bar or a grip 3 to 4 cm across.
const GRIP: Hand = [
    d(0.55, 0.50, 0.55),
    d(1.15, 1.20, 0.04),
    d(1.30, 1.30, 0.),
    d(1.38, 1.32, -0.04),
    d(1.45, 1.30, -0.08),
];
/// Closed for a blow, the thumb folded over the middle phalanges.
const FIST: Hand = [
    d(0.75, 0.80, 0.75),
    d(1.55, 1.75, 0.),
    d(1.60, 1.75, 0.),
    d(1.62, 1.70, -0.02),
    d(1.65, 1.65, -0.04),
];
/// Pulling a door handle: the fingers hook at the middle joints, the
/// knuckles stay open and the thumb rests on the outside of the handle.
const HOOK: Hand = [
    d(0.20, 0.30, 0.25),
    d(0.75, 1.35, 0.02),
    d(0.80, 1.40, 0.),
    d(0.82, 1.38, -0.02),
    d(0.85, 1.32, -0.05),
];
/// Palm pressed on a flat top with the pads following it over the edge.
const LEDGE: Hand = [
    d(0.05, 0.10, -0.20),
    d(0.30, 0.35, 0.10),
    d(0.32, 0.36, 0.03),
    d(0.34, 0.38, -0.05),
    d(0.38, 0.40, -0.12),
];
/// Hooked over a narrow sill: bent at the knuckles so the pads press on
/// its top, the thumb under the edge.
const OVER: Hand = [
    d(0.35, 0.40, 0.30),
    d(0.85, 0.45, 0.06),
    d(0.90, 0.48, 0.),
    d(0.92, 0.50, -0.05),
    d(0.95, 0.52, -0.10),
];
/// Open, as for a pat on the shoulder or a wave.
const OPEN: Hand = [
    d(0.0, 0.05, -0.25),
    d(0.06, 0.08, 0.08),
    d(0.06, 0.08, 0.02),
    d(0.08, 0.10, -0.05),
    d(0.10, 0.12, -0.12),
];

fn mix(a: Hand, b: Hand, w: f32) -> Hand {
    std::array::from_fn(|i| a[i].lerp(b[i], w.clamp(0., 1.)))
}

/// Which hand does what this frame. `door` is how firmly the outside hand
/// holds the car door in the boarding pose (`board::grip`).
pub(super) fn shape(p: &Person, alpha: f32, door: f32) -> Digits {
    let t = (p.prev_t + (p.t - p.prev_t) * alpha).clamp(0., 1.);
    let both = |h: Hand| [h, h];
    let seat = p.seated.map(|s| s.activity);
    match p.pose.as_str() {
        "hold" => both(GRIP),
        "sit" if matches!(seat, Some(SeatedActivity::Hold | SeatedActivity::Ride)) => both(GRIP),
        "punch" | "jab" => both(mix(RELAXED, FIST, ramp(0., 0.2, t))),
        "pat" | "shove" => both(mix(RELAXED, OPEN, ramp(0., 0.6, t))),
        "wave" => both(OPEN),
        // Spread to catch the balance.
        "balance" => both(mix(RELAXED, OPEN, ramp(0.3, 0.8, t))),
        "push" => {
            let open = mix(RELAXED, OPEN, ramp(0., 0.6, t));
            if p.hold.grip.x > 0. { [RELAXED, open] } else { [open, RELAXED] }
        }
        "grab" | "climb" | "climb_up" => {
            // The palms meet the lip as the reach ends and leave it as
            // the knees come over (release times from `climb::apply`).
            // On a narrow sill the fingers hook over the edge instead.
            let lip = Lip { depth: p.hold.support.x, below: 0. };
            let on = mix(LEDGE, OVER, lip.thin());
            let [r, l] = match p.pose.as_str() {
                "grab" => [ramp(0.45, 0.9, t); 2],
                // A hand opens as it leaves a lip and closes on the next.
                "climb_up" => [false, true].map(|left| {
                    let u = climb_up(t, left);
                    1. - (std::f32::consts::PI * u).sin()
                }),
                _ => [1. - ramp(0.48, 0.77, t), 1. - ramp(0.43, 0.72, t)],
            };
            let off = if p.pose == "climb" { RELAXED } else { OPEN };
            [mix(off, on, r), mix(off, on, l)]
        }
        "vault" => {
            let plant = ramp(0., 0.27, t) * (1. - ramp(0.4, 0.72, t));
            [mix(RELAXED, OPEN, plant), mix(RELAXED, LEDGE, plant)]
        }
        "mount" => both(mix(RELAXED, OPEN, ramp(0., 0.22, t) * (1. - ramp(0.66, 0.92, t)))),
        "board" => {
            let hook = mix(RELAXED, HOOK, ramp(0.35, 0.9, door));
            // The outside hand holds the door: the left one on the
            // driver's side (`pitch < 0`).
            let rest = mix(RELAXED, GRIP, ramp(0.5, 1., t) * 0.5);
            if p.hold.pitch < 0. { [rest, hook] } else { [hook, rest] }
        }
        "dead" | "down" => limp(),
        _ => both(RELAXED),
    }
}

/// A ragdoll's hands go slack.
pub(super) fn limp() -> Digits {
    let h = mix(RELAXED, OPEN, 0.5);
    [h, h]
}

/// A palm flat on a door or wall at `target` (actor frame, metres from the
/// feet) while the legs keep walking: the hand on that side reaches it with
/// the fingers up and the palm facing away, `weight` 0 to 1.
pub(super) fn push(rig: &Rig, skeleton: &Skeleton, palette: &mut [Mat4], target: Vec3, weight: f32) {
    let left = target.x > 0.;
    let side = if left { 1. } else { -1. };
    let arm = if left { [UpperArmL, LowerArmL, HandL] } else { [UpperArmR, LowerArmR, HandR] };
    let mut actor = Body { rig, skeleton, palette };
    let shoulder = actor.at(arm[0]);
    // The surface faces the actor along the horizontal reach.
    let away = (target - shoulder).with_y(0.).normalize_or(Vec3::Z);
    let up = Vec3::Y;
    // The wrist sits below the palm's centre and just off the surface.
    let hand = shoulder.distance(actor.at(arm[1])) * 0.22;
    let wrist = target - up * hand - away * 0.03;
    actor.limb(arm, wrist, Vec3::new(side * 0.8, -0.5, -0.3), weight);
    let palm = Quat::from_mat3(&glam::Mat3::from_cols(up, -away, up.cross(-away)))
        * render::humans::hand_frame(left).inverse();
    let i = actor.joint(arm[2]);
    let start = actor.palette[i].to_scale_rotation_translation().1.normalize();
    let q = start.slerp(palm, weight);
    let at = actor.at(arm[2]);
    actor.palette[i] = Mat4::from_rotation_translation(q, at - q * skeleton.rest(arm[2]));
}
