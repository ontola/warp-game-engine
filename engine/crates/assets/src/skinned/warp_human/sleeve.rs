//! Ease the long sleeve over the shoulder and elbow once at fitting time.
//! The pullover also provides the underlying cloth for a tailored suit.
use super::{BodyVertex, Vec3, ramp};
use glam::Vec2;
use std::collections::HashMap;

struct Point {
    pos: Vec3,
    weights: Vec2,
    free: f32,
    waist: f32,
}

#[derive(Clone, Copy, Default)]
struct Sum {
    pos: Vec3,
    weights: Vec2,
    count: f32,
}

pub(super) fn ease(body: &mut [BodyVertex], indices: &[u32], suited: bool) {
    // Follow the fabric, not spatial proximity. The two sides of the
    // armpit can be very close in bind pose. Weld only exact UV splits.
    let mut weld = HashMap::new();
    let mut points = Vec::new();
    let mut ids = vec![usize::MAX; body.len()];
    for (i, v) in body.iter().enumerate() {
        let p = v.position;
        let x = p.x.abs();
        if v.material != 12 || x < 0.035 || x > 0.27 || p.y < 0.52 || p.z > 0.11 {
            continue;
        }
        let key = p.to_array().map(f32::to_bits);
        ids[i] = *weld.entry(key).or_insert_with(|| {
            // Pin the shirt front, neckline and hand transition. Weights
            // remain cumulative (forearm <= arm) under convex averaging.
            let free = ramp(0.055, 0.108, x)
                * ramp(0.245, 0.211, x)
                * ramp(0.085, 0.052, p.z)
                * ramp(0.58, 0.68, p.y);
            let [arm, fore, _, _] = v.limb_weights;
            // A pressed jacket should drape through the pullover's
            // gathered side folds. Pin the hem and centre button placket.
            let waist = if suited {
                ramp(0.042, 0.082, x)
                    * ramp(0.524, 0.568, p.y)
                    * ramp(0.69, 0.645, p.y)
                    * ramp(0.5, 0.1, arm)
            } else {
                0.
            };
            points.push(Point {
                pos: p,
                weights: Vec2::new(arm, fore),
                free,
                waist,
            });
            points.len() - 1
        });
    }
    let faces: Vec<_> = indices
        .chunks_exact(3)
        .filter_map(|t| {
            let ids = [0, 1, 2].map(|k| ids[t[k] as usize]);
            (!ids.contains(&usize::MAX)).then_some(ids)
        })
        .collect();
    // A single armpit edge can jump from 7% to 99% arm influence.
    // Spread it over three rings, easing the actual surface more gently
    // so the sleeve keeps its circumference when the elbow bends.
    let mut sums = vec![Sum::default(); points.len()];
    for _ in 0..3 {
        sums.fill(Sum::default());
        for &[a, b, c] in &faces {
            let pos = points[a].pos + points[b].pos + points[c].pos;
            let weights = points[a].weights + points[b].weights + points[c].weights;
            for i in [a, b, c] {
                sums[i].pos += pos - points[i].pos;
                sums[i].weights += weights - points[i].weights;
                sums[i].count += 2.;
            }
        }
        for (p, s) in points.iter_mut().zip(&sums) {
            if s.count > 0. && p.free.max(p.waist) > 0. {
                let ease = (0.4 * p.free).max(0.75 * p.waist);
                p.pos = p.pos.lerp(s.pos / s.count, ease);
                p.weights = p.weights.lerp(s.weights / s.count, 0.8 * p.free);
            }
        }
    }

    // Rebuild area-weighted normals from the fitted surface, sharing
    // lighting across the same seams without merging any texture coords.
    sums.fill(Sum::default());
    for &[a, b, c] in &faces {
        let ab = points[b].pos - points[a].pos;
        let ac = points[c].pos - points[a].pos;
        let n = ab.cross(ac);
        for i in [a, b, c] {
            sums[i].pos += n;
        }
    }
    for (v, i) in body.iter_mut().zip(ids) {
        if i == usize::MAX || points[i].free.max(points[i].waist) == 0. {
            continue;
        }
        let p = &points[i];
        v.position = p.pos;
        v.limb_weights[0] = p.weights.x.clamp(0., 1.);
        v.limb_weights[1] = p.weights.y.clamp(0., v.limb_weights[0]);
        let n = sums[i].pos.normalize_or(v.normal);
        v.normal = v
            .normal
            .lerp(n, 0.82 * p.free.max(p.waist))
            .normalize_or(v.normal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skinned::warp_human::{ARM_POINTS, contour};
    use glam::Quat;
    use render::humans::{Anatomy, Dna, Fabric, Fit, Garment, Instance, Top};

    // Raise one sleeve and close the elbow. Count hard folds on shared
    // edges, excluding the hem and the intentionally sharp shirt details.
    fn folds(body: &[BodyVertex], indices: &[u32]) -> usize {
        let [shoulder, elbow, wrist, _] = ARM_POINTS.map(Vec3::from_array);
        let hinge = (elbow - shoulder).cross(wrist - elbow).normalize();
        let flex = Quat::from_axis_angle(hinge, std::f32::consts::FRAC_PI_2);
        let lift = Quat::from_rotation_z(1.08) * Quat::from_rotation_y(-1.08);
        let pose = |i: u32| {
            let v = body[i as usize];
            let [arm, fore, _, _] = v.limb_weights;
            let p = v.position;
            let upper = shoulder + lift * (p - shoulder);
            let lower = shoulder + lift * (elbow - shoulder + flex * (p - elbow));
            p * (1. - arm) + upper * (arm - fore) + lower * fore
        };
        let mut edges = HashMap::new();
        let mut count = 0;
        for t in indices.chunks_exact(3) {
            let v = body[t[0] as usize];
            if v.material != 12 || !(0.09..0.23).contains(&v.position.x) {
                continue;
            }
            let [a, b, c] = [t[0], t[1], t[2]].map(pose);
            let n = (b - a).cross(c - a).normalize_or_zero();
            for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if let Some(other) = edges.insert((i.min(j), i.max(j)), n)
                    && n.dot(other) < std::f32::consts::FRAC_1_SQRT_2
                {
                    count += 1;
                }
            }
        }
        count
    }

    #[test]
    fn raised_sleeve_relaxes_without_disturbing_hand_or_shirt_front() {
        let dna = Dna {
            height_m: 1.74,
            weight_kg: 122.,
            muscle: 0.22,
            ..Dna::population(404, [1.74; 2])
        };
        let person = Instance::from_dna(404, Vec3::ZERO, 0., dna, None).with_garment(Garment {
            top: Top::Pullover,
            fit: Fit::Regular,
            fabric: Fabric::Cotton,
        });
        let (mut body, indices) = person.fitted_mesh(true);
        let profile = Anatomy::from_bits(0x8e88_8888);
        contour::fit(&mut body, profile.contour(), profile.composition(&person));
        let before = body.clone();
        ease(&mut body, &indices, false);
        let old = folds(&before, &indices);
        let new = folds(&body, &indices);
        assert!(new * 2 < old, "sharp edges {old} -> {new}");
        for (v, base) in body.iter().zip(before) {
            let p = base.position;
            if base.material != 12 || p.x.abs() <= 0.055 || p.x.abs() >= 0.245 || p.z >= 0.085 {
                assert_eq!(v.position, p);
                assert_eq!(v.limb_weights, base.limb_weights);
                assert_eq!(v.normal, base.normal);
            } else {
                let [arm, fore, _, _] = v.limb_weights;
                assert!(fore <= arm && arm <= 1. && fore >= 0.);
                assert!(v.normal.is_normalized());
            }
        }
    }
}
