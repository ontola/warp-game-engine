//! Local silhouette controls on the common clothed hm08 bind pose. The
//! fitting pass runs before the joint transfer and street mesh reduction.
use super::{BodyVertex, LEG_POINTS, Vec3, ramp};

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

pub(super) fn fit(body: &mut [BodyVertex], _indices: &[u32], traits: [f32; 4]) {
    if traits == [0.; 4] {
        return;
    }
    let traits = traits.map(|t| t.clamp(-1., 1.));
    for v in body {
        let p = v.position;
        // Apply the same field on either side of material and UV splits.
        // Exclude the hands, arms and sleeves in the diagonal bind pose.
        if !(0.286..0.813).contains(&p.y) || !matches!(v.material, 4 | 12 | 14) {
            continue;
        }
        let trunk = 1. - v.limb_weights[0];
        let displacement = |at| offset(at, traits) * trunk;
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
    use render::humans::{Constraints, Fabric, Fit, Garment, Instance, Top};

    #[test]
    fn contours_keep_the_same_bind_pose_and_vertex_attributes() {
        let person = Instance::person(42, Vec3::ZERO, 0., &Constraints::default());
        for top in [Top::TShirt, Top::Pullover, Top::Jacket] {
            let (source, indices) = person
                .with_garment(Garment {
                    top,
                    fit: Fit::Slim,
                    fabric: Fabric::Cotton,
                })
                .fitted_mesh(false);
            for shape in [[0.; 4], [-1.; 4], [1.; 4], [-0.8, 0.6, 0.8, 0.5]] {
                let mut fitted = source.clone();
                fit(&mut fitted, &indices, shape);
                let mut changed = [false; 2];
                for (a, b) in source.iter().zip(fitted) {
                    assert_eq!(a.material, b.material);
                    assert_eq!(a.position.y, b.position.y);
                    assert_eq!(a.uv, b.uv);
                    assert_eq!(a.limb_weights, b.limb_weights);
                    assert!(a.position.distance(b.position) < 0.05);
                    if shape == [0.; 4]
                        || a.limb_weights[0] == 1.
                        || !(0.286..0.813).contains(&a.position.y)
                    {
                        assert_eq!(a.position, b.position);
                        assert_eq!(a.normal, b.normal);
                    } else if a.position != b.position {
                        assert!(b.normal.is_normalized());
                        changed[0] |= a.material == 12;
                        changed[1] |= a.material == 14;
                    }
                }
                assert_eq!(changed, [shape != [0.; 4]; 2]);
            }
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
