//! A continuous facial displacement field in the existing hm08 bind pose.
//! The same field moves skin on both sides of UV seams, brows and lid targets.
use super::{BodyVertex, Vec3, eye_midpoint, ramp, warp_skin};

pub(super) const CHIN_DROP_MM: f32 = 48.;

struct Sculpt {
    traits: [f32; 9],
    soft: f32,
    caricature: f32,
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
        // Tissue follows the same build as the trunk and limbs. Carry it
        // around the silhouette behind the mouth, leaving the sockets,
        // nose, lip seam and the rim of the ear in their original places.
        let sidewall = ramp(22., 57., x) * ramp(88., 69., x) * ramp(-72., -36., z);
        let cheek = band(y + 62., 52.);
        let jowl = band(y + 98., 49.);
        d.x += side * self.soft * sidewall * (9.0 * cheek + 6.4 * jowl);
        let cushion = band(x - 43., 27.) * band(y + 57., 42.) * ramp(-42., 0., z);
        d.z += self.soft * 6.8 * cushion;
        d.y -= self.soft * (1.7 * cushion + 2.8 * jowl * sidewall);

        // Roll under the chin into the upper neck across the face/skin
        // boundary. The tip of the chin remains a skeletal landmark.
        let under = band(y + 117., 41.) * band(x, 69.) * ramp(-72., -18., z) * ramp(32., -4., z);
        d += Vec3::new(0.14 * p.x, -10., 6.8) * (self.soft * under);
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
        if self.caricature > 0. {
            // Pull a broad shelf forward below the lip, then blend back
            // towards the jaw hinges and throat. Keep the centre flat.
            let lower = ramp(-78., -113., y)
                * ramp(-212., -128., y)
                * ramp(-68., -2., z)
                * ramp(88., 56., x);
            let chin = lower * ramp(70., 32., x);
            let width = 11. * ramp(0., 27., x) * lower + 8. * ramp(9., 54., x) * jawline;
            d += Vec3::new(
                side * width,
                -(CHIN_DROP_MM - 11.) * lower - 11. * chin,
                4. * lower + 20. * chin,
            ) * self.caricature;
            // Pull outwards, with a flatter lip seam between the dimples.
            // The animated smile still adds its own lift at both corners.
            let dimple = band(x - 29., 23.) * band(y + 72., 25.) * ramp(-6., 11., z);
            let inner = band(x - 17., 21.) * band(y - 14., 15.) * front;
            d.x += self.caricature * side * 8. * corner;
            d.y += self.caricature
                * ((3. + 2.5 * side) * dimple + (2. - 1.4 * side) * brow - 3. * inner);
            d.z -= self.caricature * 1.5 * dimple;
        }
        d
    }
}

pub(super) fn sculpt(body: &mut [BodyVertex], traits: [f32; 9], soft: f32, caricature: u8) {
    if traits == [0.; 9] && soft == 0. && caricature == 0 {
        return;
    }
    let eyes = eye_midpoint(body);
    if !eyes.is_finite() {
        return;
    }
    // The seed stays within 1; a face asked for may go further.
    let traits = traits.map(|t| t.clamp(-1.8, 1.8));
    let (sin, cos) = (traits[5] * 0.096).sin_cos();
    let sculpt = Sculpt {
        traits,
        soft,
        caricature: f32::from(caricature) / 255.,
        sin,
        cos,
    };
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
    let floor = if caricature == 0 { -158. } else { -212. };
    for v in body {
        if !matches!(v.material, 4 | 6 | 11 | 13) {
            continue;
        }
        let p = (v.position - eyes) * scale;
        if p.y < floor || p.y > 35. || p.z < -72. || p.x.abs() > 97. {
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
            let (base, _) = person.fitted_mesh(false);
            let mut body = base.clone();
            sculpt(&mut body, [0.; 9], 0., 0);
            for (a, b) in body.iter().zip(&base) {
                assert_eq!(a.position, b.position);
                assert_eq!(a.normal, b.normal);
                assert_eq!(a.lid_closure, b.lid_closure);
            }
            // The seed's reach, and that of a face asked for.
            for sign in [-1f32, 1., -1.6, 1.6] {
                body.copy_from_slice(&base);
                sculpt(&mut body, [sign; 9], 0., 0);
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
                    assert!(displacement < 0.012 * sign.abs());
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
    fn caricature_squares_the_chin_and_cocks_the_brow_opposite_the_smile() {
        let field = Sculpt {
            traits: [0.; 9],
            soft: 0.,
            caricature: 1.,
            sin: 0.,
            cos: 1.,
        };
        let at = |x, y, z| field.displacement(Vec3::new(x, y, z), false);
        let tip = at(0., -118., 9.);
        let edge = at(28., -118., 6.);
        assert!(tip.y < -45. && tip.z > 20.);
        assert_eq!((edge.y, edge.z), (tip.y, tip.z));
        assert!(edge.x > 10.);
        assert_eq!(at(0., -72., 29.), Vec3::ZERO);
        assert!(at(24., -74., 17.).y > at(-24., -74., 17.).y + 4.);
        assert!(at(-39., 16., 12.).y > at(39., 16., 12.).y + 2.);
        assert_eq!(at(0., -133., -73.), Vec3::ZERO);
    }

    #[test]
    fn caricature_works_without_anatomy_and_keeps_the_rig_and_eyes() {
        let person = Instance::person(25, Vec3::ZERO, 0., &Default::default());
        let (base, _) = person.fitted_mesh(false);
        let mut full = base.clone();
        sculpt(&mut full, [0.; 9], 0., 255);
        let mut drop = 0f32;
        for (a, b) in base.iter().zip(full) {
            assert_eq!(a.limb_weights, b.limb_weights);
            assert_eq!(a.head_weight, b.head_weight);
            assert_eq!(a.expression, b.expression);
            assert_eq!(a.uv, b.uv);
            assert!(b.normal.is_finite());
            if a.material == 6 {
                assert_eq!(a.position, b.position);
            }
            drop = drop.max((a.position.y - b.position.y) * warp_skin::METRES);
        }
        assert!((0.032..0.049).contains(&drop), "chin drop: {drop} m");
    }

    #[test]
    fn cheek_and_chin_fullness_follow_build_without_changing_lids_or_lips() {
        let field = Sculpt {
            traits: [0.; 9],
            soft: 1.,
            caricature: 0.,
            sin: 0.,
            cos: 1.,
        };
        let at = |x, y, z| field.displacement(Vec3::new(x, y, z), false);
        assert!(at(60., -64., -34.).x > 8.);
        assert!(at(43., -57., 3.).z > 6.);
        let chin = at(0., -121., -12.);
        assert!(chin.y < -9. && chin.z > 6.);
        assert!(at(0., -142., -35.).length() < 4.);
        assert_eq!(at(0., -72., 29.), Vec3::ZERO);
        assert_eq!(at(10., -38., 25.), Vec3::ZERO);
        let mirror = Vec3::new(-1., 1., 1.);
        assert_eq!(at(-54., -78., -15.), at(54., -78., -15.) * mirror);

        let person = Instance::person(25, Vec3::ZERO, 0., &Default::default());
        let (base, _) = person.fitted_mesh(false);
        let eyes = eye_midpoint(&base);
        let mm = warp_skin::METRES * 1000.;
        let mut full = base.clone();
        sculpt(&mut full, [0.; 9], 1., 0);
        let mut cheek = 0f32;
        let mut chin = 0f32;
        for (a, b) in base.iter().zip(full) {
            assert_eq!(a.limb_weights, b.limb_weights);
            assert_eq!(a.uv, b.uv);
            assert_eq!(a.lid_closure, b.lid_closure);
            assert!(b.normal.is_finite());
            let p = (a.position - eyes) * mm;
            let d = (b.position - a.position) * mm;
            if p.y > -10. || p.y < -158. || a.material == 6 {
                assert_eq!(a.position, b.position);
            }
            if (-85. ..-45.).contains(&p.y) && p.x.abs() > 45. {
                cheek = cheek.max(d.x.abs());
            }
            if p.y < -115. && p.x.abs() < 15. {
                chin = chin.max(-d.y);
            }
        }
        eprintln!("reference mesh: peak lateral cheek gain {cheek:.2} mm, under chin {chin:.2} mm");
        assert!(cheek > 6. && chin > 5.);
    }

    #[test]
    fn signed_controls_move_their_landmarks_without_drifting_across_the_face() {
        let sculpt = Sculpt {
            traits: [1.; 9],
            soft: 0.,
            caricature: 0.,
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
