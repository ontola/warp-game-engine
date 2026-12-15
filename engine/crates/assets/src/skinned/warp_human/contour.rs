//! Local silhouette controls on the common clothed hm08 bind pose. The
//! fitting pass runs before the joint transfer and street mesh reduction.
use super::{ARM_POINTS, BodyVertex, LEG_POINTS, Vec3, ramp};

// y is the fraction of standing height and +z faces forward. Fade every
// region to zero with a flat tangent where it meets the next joint.
fn offset(p: Vec3, [waist, hips, chest, thighs]: [f32; 4]) -> Vec3 {
    let band = |lo, mid, hi| ramp(lo, mid, p.y) * ramp(hi, mid, p.y);
    let belt = waist * band(0.464, 0.585, 0.709);
    let pelvis = hips * band(0.345, 0.467, 0.580);
    let ribs = chest * band(0.643, 0.719, 0.813);
    let thigh = thighs * band(0.286, 0.387, 0.478);

    // Keep the side seams continuous through the waistband. Most added
    // pelvic depth sits behind the hip axis, chest depth in front of it.
    let x = p.x.abs();
    let front = ramp(-0.02, 0.065, p.z);
    let back = ramp(0.006, -0.067, p.z);
    let panel = ramp(0.114, 0.046, x) * (0.87 + 0.13 * ramp(0., 0.038, x));
    let dx = p.x * (0.177 * belt + 0.107 * pelvis);
    let dz = p.z * (0.124 * belt + 0.044 * pelvis) + 0.006 * belt * front - 0.013 * pelvis * back
        + 0.024 * ribs * front * panel;

    // Enlarge each trouser leg about its own thigh, tapering to zero
    // before the inseam crosses the centre plane. Never move a knee.
    let hip = Vec3::from_array(LEG_POINTS[0]);
    let knee = Vec3::from_array(LEG_POINTS[1]);
    let axis = hip.lerp(knee, (hip.y - p.y) / (hip.y - knee.y));
    let radial = Vec3::new(p.x.signum() * (x - axis.x), 0., p.z - axis.z);
    Vec3::new(dx, 0., dz) + radial * (0.18 * thigh * ramp(0., 0.052, x))
}

// Arm weights are cumulative. Project onto the two bind axes so the arm
// gains girth without lengthening either segment or shifting the elbow.
fn arm_offset(p: Vec3, arm: f32, fore: f32, soft: f32, muscle: f32) -> Vec3 {
    let mirror = Vec3::new(p.x.signum(), 1., 1.);
    let p = p * mirror;
    let [shoulder, elbow, wrist, _] = ARM_POINTS.map(Vec3::from_array);
    let radial = |a: Vec3, b: Vec3| {
        let axis = b - a;
        let t = (p - a).dot(axis) / axis.length_squared();
        (t, p - a - axis * t)
    };
    let (u, upper) = radial(shoulder, elbow);
    let (f, lower) = radial(elbow, wrist);
    // Soft tissue rounds the whole arm, including the back of the elbow.
    // The base mesh already has a muscle bulge at mid-biceps. Add a
    // separate shoulder cap and the shorter peak below the elbow.
    let cap = ramp(-0.15, 0.18, u) * ramp(0.52, 0.21, u);
    let biceps = ramp(0.35, 0.62, u) * ramp(0.90, 0.62, u);
    let upper_gain = 0.51 * soft * ramp(-0.12, 0.34, u) * (1. - 0.28 * ramp(0.65, 1., u))
        + muscle * (0.18 * cap + 0.07 * biceps);
    let fore_gain = 0.36 * soft * ramp(1., 0.42, f)
        + 0.17 * muscle * ramp(-0.07, 0.26, f) * ramp(0.84, 0.26, f);
    // Finish before the fitted hand's X/Z weight ramps, also for a fist.
    let fade = ramp(0.245, 0.223, p.x) * ramp(0.085, 0.061, p.z);
    mirror * fade * (upper * ((arm - fore) * upper_gain) + lower * (fore * fore_gain))
}

fn leg_offset(p: Vec3, soft: f32, muscle: f32) -> Vec3 {
    let [hip, knee, ankle, _] = LEG_POINTS.map(Vec3::from_array);
    let radial = |a: Vec3, b: Vec3| {
        let axis = a.lerp(b, (p.y - a.y) / (b.y - a.y));
        Vec3::new(p.x - p.x.signum() * axis.x, 0., p.z - axis.z)
    };
    // The leg already receives the full body breadth. Keep the extra
    // effect modest and away from the knee, trouser cuff and shoes.
    let band = |lo, mid, hi| ramp(lo, mid, p.y) * ramp(hi, mid, p.y);
    let calf = 0.13 * soft * band(0.09, 0.178, knee.y) + 0.19 * muscle * band(0.12, 0.204, knee.y);
    let quad = 0.12 * muscle * band(knee.y, 0.355, 0.456);
    (radial(knee, ankle) * calf + radial(hip, knee) * quad) * ramp(0., 0.052, p.x.abs())
}

pub(super) fn fit(body: &mut [BodyVertex], traits: [f32; 4], (soft, muscle): (f32, f32)) {
    if traits == [0.; 4] && soft == 0. && muscle == 0. {
        return;
    }
    // At fixed weight shift the silhouette from waist to chest and
    // shoulders as muscle rises. Keep the independent hip/taper choice.
    let [waist, hips, chest, thighs] = traits;
    let trunk =
        [waist - 0.60 * muscle, hips, chest + 0.34 * muscle, thighs].map(|t| t.clamp(-1., 1.));
    for v in body {
        let p = v.position;
        // Apply the same field on either side of material and UV splits.
        if !(0.09..0.85).contains(&p.y) || !matches!(v.material, 4 | 12 | 14) {
            continue;
        }
        let [arm, fore, leg, _] = v.limb_weights;
        let displacement = |at: Vec3| {
            let mut d = offset(at, trunk);
            // Breadth, regional width and the shirt's front already scale
            // with mass. Soften their combined peak at the navel.
            let abdomen = ramp(0.43, 0.59, at.y) * ramp(0.73, 0.59, at.y);
            d.z -= (0.33 * soft.max(0.) + 0.30 * muscle) * (at.z - 0.065).max(0.) * abdomen;
            let upper_back = ramp(0.60, 0.753, at.y) * ramp(0.84, 0.753, at.y);
            d.x += at.x * (0.11 * muscle * upper_back);
            d *= 1. - arm;
            if arm > 0. {
                d += arm_offset(at, arm, fore, soft, muscle);
            }
            if leg > 0. {
                d += leg_offset(at, soft, muscle) * leg;
            }
            d
        };
        let delta = displacement(p);
        if delta == Vec3::ZERO {
            continue;
        }
        // Inverse transpose of the local map preserves the original
        // crease normals without scratch vertex or triangle buffers.
        let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| {
            let d = axis * 0.0005;
            axis + (displacement(p + d) - displacement(p - d)) * 1000.
        });
        let n = v.normal;
        v.normal = (y.cross(z) * n.x + z.cross(x) * n.y + x.cross(y) * n.z).normalize_or(n);
        v.position += delta;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::humans::{Anatomy, Constraints, Dna, Fabric, Fit, Garment, Instance, Top};

    #[test]
    fn contours_keep_the_same_bind_pose_and_vertex_attributes() {
        let person = Instance::person(42, Vec3::ZERO, 0., &Constraints::default());
        for top in [Top::TShirt, Top::Pullover, Top::Jacket] {
            let (source, _) = person
                .with_garment(Garment {
                    top,
                    fit: Fit::Slim,
                    fabric: Fabric::Cotton,
                })
                .fitted_mesh(false);
            for shape in [[0.; 4], [-1.; 4], [1.; 4], [-0.8, 0.6, 0.8, 0.5]] {
                let mut fitted = source.clone();
                fit(&mut fitted, shape, (shape[0], shape[1].max(0.)));
                let mut changed = [false; 3];
                for (a, b) in source.iter().zip(fitted) {
                    assert_eq!(a.material, b.material);
                    if a.limb_weights[0] == 0. {
                        assert_eq!(a.position.y, b.position.y);
                    }
                    assert_eq!(a.uv, b.uv);
                    assert_eq!(a.limb_weights, b.limb_weights);
                    assert!(a.position.distance(b.position) < 0.05);
                    if shape == [0.; 4]
                        || !(0.09..0.85).contains(&a.position.y)
                        || (a.limb_weights[1] > 0.
                            && (a.position.x.abs() >= 0.245 || a.position.z >= 0.085))
                    {
                        assert_eq!(a.position, b.position);
                        assert_eq!(a.normal, b.normal);
                    } else if a.position != b.position {
                        assert!(b.normal.is_normalized());
                        changed[0] |= a.material == 12;
                        changed[1] |= a.material == 14;
                        changed[2] |= a.material == 12 && a.limb_weights[0] == 1.;
                    }
                }
                assert_eq!(changed, [shape != [0.; 4]; 3]);
            }
        }
    }

    #[test]
    fn weight_and_volume_reach_sleeves_and_bare_arms() {
        let dna = Dna {
            height_m: 1.62,
            weight_kg: 61.,
            muscle: 0.35,
            ..Dna::population(25, [1.62; 2])
        };
        // Measure the change in mean radius on real sleeve, upper arm
        // and forearm vertices against their unmodified fitted mesh.
        let gains = |weight_kg, volume: u32, gripping| {
            let person = Instance::from_dna(25, Vec3::ZERO, 0., Dna { weight_kg, ..dna }, None)
                .with_garment(Garment {
                    top: Top::TShirt,
                    fit: Fit::Regular,
                    fabric: Fabric::Cotton,
                });
            let profile = Anatomy::from_bits(0x8088_8888u32 | (volume << 24));
            let (mut body, _) = person.fitted_mesh(gripping);
            let base = body.clone();
            fit(&mut body, profile.contour(), profile.composition(&person));
            let [shoulder, elbow, wrist, _] = ARM_POINTS.map(Vec3::from_array);
            let mut radius = [[0f32; 2]; 3];
            for (v, w) in base.iter().zip(body) {
                if v.limb_weights[0] != 1. {
                    continue;
                }
                if v.position.x.abs() >= 0.245 || v.position.z >= 0.085 {
                    assert_eq!(v.position, w.position);
                    assert_eq!(v.normal, w.normal);
                    continue;
                }
                let (i, start, end) = match (v.material, v.limb_weights[1]) {
                    (12, 0.) => (0, shoulder, elbow),
                    (4, 0.) => (1, shoulder, elbow),
                    (4, 1.) => (2, elbow, wrist),
                    _ => continue,
                };
                let axis = end - start;
                let mirror = Vec3::new(v.position.x.signum(), 1., 1.);
                let t = (v.position * mirror - start).dot(axis) / axis.length_squared();
                if !(0.12..0.87).contains(&t) {
                    continue;
                }
                for (j, p) in [v.position, w.position].into_iter().enumerate() {
                    radius[i][j] += (p * mirror - start - axis * t).length();
                }
            }
            radius.map(|[a, b]| b / a)
        };
        for gripping in [false, true] {
            let neutral = gains(61., 8u32, gripping);
            let heavy = gains(91., 8u32, gripping);
            let full = gains(91., 14u32, gripping);
            eprintln!(
                "sleeve / upper arm / forearm radius ratios: {neutral:?}, {heavy:?}, {full:?}"
            );
            for i in 0..3 {
                assert!(heavy[i] > neutral[i] + 0.05 && full[i] > heavy[i] + 0.04);
            }
        }
    }

    #[test]
    fn soft_arms_and_muscular_arms_have_different_profiles() {
        let [shoulder, elbow, wrist, _] = ARM_POINTS.map(Vec3::from_array);
        let mirror = Vec3::new(-1., 1., 1.);
        let (a, b) = (wrist - elbow).normalize().any_orthonormal_pair();
        let gain = |t, soft, muscle| {
            // Average a whole ring. The outer edge enters the wrist
            // blend sooner than the inner one on this diagonal bind.
            let mut radius = 0.;
            for i in 0..16 {
                let (s, c) = (std::f32::consts::TAU * i as f32 / 16.).sin_cos();
                let p = elbow.lerp(wrist, t) + (a * c + b * s) * 0.015;
                let d = arm_offset(p, 1., 1., soft, muscle);
                assert_eq!(arm_offset(p * mirror, 1., 1., soft, muscle), d * mirror);
                assert!(d.dot(wrist - elbow).abs() < 1e-7);
                radius += d.length();
            }
            radius / 16.
        };
        let soft = gain(0.60, 1., 0.) / gain(0.26, 1., 0.);
        let muscle = gain(0.60, 0., 1.) / gain(0.26, 0., 1.);
        assert!(
            soft > 0.45 && muscle > 0. && muscle < 0.6 * soft,
            "{soft} / {muscle}"
        );
        for (p, fore) in [(shoulder, 0.), (elbow, 0.5), (wrist, 1.)] {
            assert!(arm_offset(p, 1., fore, 1., 1.).length() < 1e-7);
        }
    }

    #[test]
    fn controls_are_local_and_mirrored() {
        for (i, p) in [
            Vec3::new(0.08, 0.585, 0.04),
            Vec3::new(0.10, 0.467, -0.06),
            Vec3::new(0.04, 0.719, 0.08),
            Vec3::new(0.12, 0.387, 0.02),
        ]
        .into_iter()
        .enumerate()
        {
            let mut knob = [0.; 4];
            knob[i] = 1.;
            let delta = offset(p, knob);
            assert!(delta.length() > 0.005);
            let mirror = Vec3::new(-1., 1., 1.);
            assert_eq!(offset(p * mirror, knob), delta * mirror);
            knob[i] = -1.;
            assert_eq!(offset(p, knob), -delta);
        }
    }
}
