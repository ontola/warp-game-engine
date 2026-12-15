//! A continuous facial displacement field in the existing hm08 bind pose.
//! The same field moves skin on both sides of UV seams, brows and lid targets.
use super::{BodyVertex, Vec3, eye_midpoint, ramp, warp_skin};

struct Sculpt {
    traits: [f32; 9],
    sin: f32,
    cos: f32,
}

// Compact, smooth falloff. Distances below are millimetres from the
// midpoint of the registered eyes, +X left, +Y up, +Z forward.
fn band(x: f32, radius: f32) -> f32 {
    let u = x / radius;
    let t = (1. - u * u).max(0.);
    t * t
}

impl Sculpt {
    fn displacement(&self, p: Vec3, globe: bool) -> Vec3 {
        let [jaw, cheek, nose, lips, spacing, _, arch, chin, bias] = self.traits;
        let side = p.x.signum();
        let (x, y, z) = (p.x.abs(), p.y, p.z);
        // Rotate the lid and globe about the eye together. Taper the
        // socket into the temple and bridge outside the lid margin.
        let dx = x - 30.6;
        let eye = Vec3::new(
            side * (spacing * 3.2 + (self.cos - 1.) * dx - self.sin * y),
            self.sin * dx + (self.cos - 1.) * y,
            0.,
        );
        if globe {
            return eye;
        }
        let socket =
            ramp(0., 15., x) * ramp(69., 50., x) * ramp(35., 10., y.abs()) * ramp(-25., 4., z);
        let mut d = eye * socket;
        let front = ramp(-34., 6., z);
        let jawline = band(y + 83., 57.) * ramp(-72., -18., z);
        d.x += side * jaw * 6.7 * ramp(7., 49., x) * jawline;
        d.y -= chin
            * 6.
            * ramp(-77., -112., y)
            * ramp(-158., -119., y)
            * band(x, 65.)
            * ramp(-53., 4., z);
        let cheekbone = band(x - 44., 33.) * band(y + 32., 26.) * front;
        d += Vec3::new(side * 2.8, 1.2, 4.) * (cheek * cheekbone);
        // Lower cheek volume follows the soft tissue around the mouth.
        // This eases the transition into the jaw without moving the teeth.
        let pad = band(x - 42., 28.) * band(y + 59., 37.) * ramp(-31., 3., z);
        d += Vec3::new(side * 4.1, 0., 3.2) * (lips * pad);
        // Expand the wings of the nose around the midline. Keep the
        // philtrum and lip corners in place when changing lip volume.
        let wing = band(x, 33.) * band(y + 38., 29.) * ramp(1., 21., z);
        d.x += nose * 0.32 * p.x * wing;
        let mouth = band(x, 34.) * band(y + 72., 23.) * ramp(0., 22., z);
        d.y += lips * 0.29 * (y + 72.) * mouth;
        d.z += lips * 3.3 * mouth;
        let brow = band(x - 39., 29.) * band(y - 16., 16.) * ramp(5., 12., y) * front;
        d.y += arch * 3.7 * brow;
        // A slight, opposing cant of the mouth and brow. Keep the pupils level.
        let corner = band(x - 24., 22.) * band(y + 74., 23.) * ramp(-4., 13., z);
        d.y += side * bias * (1.35 * corner - 0.82 * brow);
        d
    }
}

pub(super) fn sculpt(body: &mut [BodyVertex], _indices: &[u32], traits: [f32; 9]) {
    if traits == [0.; 9] {
        return;
    }
    let eyes = eye_midpoint(body);
    if !eyes.is_finite() {
        return;
    }
    let traits = traits.map(|t| t.clamp(-1., 1.));
    let (sin, cos) = (traits[5] * 0.096).sin_cos();
    let sculpt = Sculpt { traits, sin, cos };
    // fitted_mesh compensates for body breadth in both horizontal axes.
    // Undo that scale in the field using the shared 46 mm outer eye radius.
    let mm = warp_skin::METRES * 1000.;
    let extent = body
        .iter()
        .filter(|v| v.material == 6)
        .map(|v| (v.position.x - eyes.x).abs())
        .fold(0., f32::max);
    let horizontal = 46. / extent.max(0.001);
    let scale = Vec3::new(horizontal, mm, horizontal);
    for v in body {
        if !matches!(v.material, 4 | 6 | 11 | 13) {
            continue;
        }
        let p = (v.position - eyes) * scale;
        if p.y < -158. || p.y > 35. || p.z < -72. || p.x.abs() > 97. {
            continue;
        }
        let offset = |q| sculpt.displacement(q, v.material == 6) / scale;
        let delta = offset(p);
        // Evaluate both endpoints so a blink still closes at the new margin.
        if v.lid_closure != Vec3::ZERO {
            v.lid_closure += offset(p + v.lid_closure * scale) - delta;
        }
        // Transport the authored normal by the local change of tangent
        // plane. No extra vertex buffers or adjacency map, even at seams.
        let tangent = |t: Vec3| {
            let step = t * (0.25 / mm);
            step * 2. + (offset(p + step * scale) - offset(p - step * scale))
        };
        let (t, b) = v.normal.normalize_or(Vec3::Z).any_orthonormal_pair();
        v.normal = tangent(t).cross(tangent(b)).normalize_or(v.normal);
        v.position += delta;
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Instance, LID_RANGE};
    use super::*;

    #[test]
    fn sculpt_preserves_bind_weights_and_blink_budget() {
        for seed in [7, 85, 2901] {
            let person = Instance::person(seed, Vec3::ZERO, 0., &Default::default());
            let (base, indices) = person.fitted_mesh(false);
            let mut body = base.clone();
            sculpt(&mut body, &indices, [0.; 9]);
            for (a, b) in body.iter().zip(&base) {
                assert_eq!(a.position, b.position);
                assert_eq!(a.normal, b.normal);
                assert_eq!(a.lid_closure, b.lid_closure);
            }
            for sign in [-1., 1.] {
                body.copy_from_slice(&base);
                sculpt(&mut body, &indices, [sign; 9]);
                let mut lids = 0;
                let mut moved = 0;
                for (a, b) in body.iter().zip(&base) {
                    assert_eq!(a.uv, b.uv);
                    assert_eq!(a.material, b.material);
                    assert_eq!(a.limb_weights, b.limb_weights);
                    assert_eq!(a.head_weight, b.head_weight);
                    assert_eq!(a.expression, b.expression);
                    assert!(a.normal.is_finite());
                    let displacement = a.position.distance(b.position);
                    assert!(displacement < 0.012);
                    if a.position.y < 0.82 {
                        assert_eq!(a.position, b.position);
                    }
                    if a.material == 11 && displacement > 0.0005 {
                        moved += 1;
                    }
                    if b.lid_closure != Vec3::ZERO {
                        lids += 1;
                        let closure = a.lid_closure.abs().element_sum() / LID_RANGE;
                        assert!(closure + 0.5 * a.expression.iter().sum::<f32>() <= 1.);
                    }
                }
                assert!(lids > 0 && moved > 50);
                assert!(eye_midpoint(&body).distance(eye_midpoint(&base)) < 0.0003);
            }
        }
    }

    #[test]
    fn signed_controls_move_their_landmarks_without_drifting_across_the_face() {
        let sculpt = Sculpt {
            traits: [1.; 9],
            sin: 0.,
            cos: 1.,
        };
        let offset = |x, y, z| sculpt.displacement(Vec3::new(x, y, z), false);
        assert!(offset(49., -83., 0.).x > 5.);
        assert!(offset(44., -32., 9.).z > 3.);
        assert!(offset(15., -38., 28.).x > 2.);
        assert!(offset(0., -72., 29.).z > 3.);
        assert!(offset(30., 0., 12.).x > 3.);
        assert!(offset(39., 16., 12.).y > 2.);
        assert!(offset(0., -115., 0.).y < -5.);
        let left = offset(24., -74., 17.);
        let right = offset(-24., -74., 17.);
        assert!(((left.y - right.y) * 0.5 - 1.35).abs() < 0.01);
    }
}
