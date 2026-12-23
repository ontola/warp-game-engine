//! Joint drives for an eleven-capsule Warp Human. Pelvis, chest, head,
//! upper/lower left arm, right arm, left thigh/shin, then right thigh/shin.
//! The positive X side of the bind pose is the person's left.
use super::{AngularProfile, JointBrace};
use glam::Vec3;

// Model coordinates: +y up, +z ahead. Degrees from the bind skeleton (a
// T-pose); game tuning, not anatomy.
pub fn profile(part: usize) -> AngularProfile {
    let (min, max, neutral) = match part {
        1 => ([-25., -25., -20.], [35., 25., 20.], [5., 0., 0.]),
        2 => ([-40., -65., -35.], [50., 65., 35.], [8., 0., 0.]),
        3 => ([-80., -80., -100.], [90., 80., 50.], [10., 0., -65.]),
        5 => ([-80., -80., -50.], [90., 80., 100.], [10., 0., 65.]),
        4 => ([-12., -145., -12.], [12., 5., 12.], [0., -35., 0.]),
        6 => ([-12., -5., -12.], [12., 145., 12.], [0., 35., 0.]),
        7 | 9 => ([-110., -35., -45.], [30., 35., 45.], [-15., 0., 0.]),
        _ => ([-5., -10., -10.], [145., 10., 10.], [25., 0., 0.]),
    };
    let radians = |v: [f32; 3]| Vec3::from_array(v.map(f32::to_radians));
    AngularProfile {
        min: radians(min),
        max: radians(max),
        neutral: radians(neutral),
        soft_zone: 4.0_f32.to_radians(),
        stiffness: 0.35,
        limit_stiffness: 18.0,
        damping: 0.25,
        max_torque: 12.0,
    }
}

/// Draw limbs inward briefly, then return to the passive limits.
pub fn fall(part: usize) -> JointBrace {
    let (degrees, stiffness, damping) = match part {
        1 => ([16., 0., 0.], 3., 0.65),       // round the torso slightly
        2 => ([17., 0., 0.], 1., 0.15),       // tuck the chin
        3 => ([-10., -28., -55.], 2.1, 0.32), // bring the arms forward
        5 => ([-10., 28., 55.], 2.1, 0.32),
        4 => ([0., -85., 0.], 1.25, 0.17), // draw the forearms toward the body
        6 => ([0., 85., 0.], 1.25, 0.17),
        7 | 9 => ([-44., 0., 0.], 4.2, 0.58), // hips and knees flex together
        8 | 10 => ([74., 0., 0.], 2.6, 0.32),
        _ => unreachable!("only articulated limb joints have a fall response"),
    };
    JointBrace {
        target: Vec3::from_array(degrees.map(f32::to_radians)),
        stiffness,
        damping,
        ramp: 0.19,
        hold: 0.28,
        release: 0.78,
    }
}
