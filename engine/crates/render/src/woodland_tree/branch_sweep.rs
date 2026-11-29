//! Close-range wood retains ring centres from the grown axis. A whorl's lateral
//! branches share the cross section leaving the leader at that height.
use super::{Joint, Mesh, Source, sweep};

fn fitted_rings(stem: &[Joint], max_spans: usize, radius_scale: f32) -> Vec<Joint> {
    let mut kept = vec![0, stem.len() - 1];
    while kept.len() < max_spans + 1 {
        let mut best = None;
        let mut error = 0.0;
        for (interval, pair) in kept.windows(2).enumerate() {
            let a = stem[pair[0]];
            let b = stem[pair[1]];
            let chord = b.pos - a.pos;
            for i in pair[0] + 1..pair[1] {
                let joint = stem[i];
                let t = ((joint.pos - a.pos).dot(chord) / chord.length_squared().max(1e-9))
                    .clamp(0., 1.);
                let dr = (joint.radius - (a.radius + t * (b.radius - a.radius))) * radius_scale;
                let loss = joint.pos.distance_squared(a.pos + t * chord) + dr * dr;
                if loss > error {
                    error = loss;
                    best = Some((interval + 1, i));
                }
            }
        }
        let Some((slot, i)) = best else { break };
        kept.insert(slot, i);
    }
    kept.into_iter()
        .map(|i| Joint {
            pos: stem[i].pos,
            radius: stem[i].radius * radius_scale,
        })
        .collect()
}

/// Annual growth supplies individual limb sizes. Where several limbs emerge
/// together their combined area can exceed even their common trunk. Keep
/// their relative sizes and bound their total by the upstream/downstream loss.
fn lateral_scales(stems: &[Vec<Joint>]) -> Vec<f32> {
    let leader = &stems[0];
    let mut area = vec![0.; leader.len()];
    let whorls: Vec<_> = stems[1..]
        .iter()
        .map(|limb| {
            let base = limb[0];
            let (node, joint) = leader
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    base.pos
                        .distance_squared(a.pos)
                        .total_cmp(&base.pos.distance_squared(b.pos))
                })
                .unwrap();
            let attached = base.pos.distance_squared(joint.pos) <= joint.radius.powi(2);
            if attached {
                area[node] += base.radius * base.radius;
            }
            attached.then_some(node)
        })
        .collect();
    whorls
        .into_iter()
        .map(|node| {
            let Some(i) = node else { return 1.0 };
            let incoming = leader[i].radius;
            let outgoing = leader.get(i + 1).map_or(0.0, |j| j.radius);
            // A straight cylindrical section of a recipe has no measured taper.
            // For that case retain its authored diameters.
            let released = incoming * incoming - outgoing * outgoing;
            if released <= 0.0 || area[i] <= released {
                1.0
            } else {
                (released / area[i]).sqrt()
            }
        })
        .collect()
}

pub(super) fn wood(source: &Source, total: usize) -> Mesh {
    // Share small budgets with the inexpensive sweep. Realistic trees call
    // this at 720 and 1536 triangles, including foliage.
    if total < 400 {
        return super::wood(source, total);
    }
    let limit = total * 27 / 100;
    let mut mesh = Mesh::default();
    let leader = fitted_rings(&source.stems[0], 6, 1.);
    sweep(&mut mesh, &leader, leader.len() - 1, 6);
    let scales = lateral_scales(&source.stems);
    for (limb, scale) in source.stems[1..].iter().zip(scales) {
        let sides = 4;
        let available = limit.saturating_sub(mesh.indices.len() / 3);
        let spans = available.saturating_sub(sides - 2) / (2 * sides);
        if spans == 0 {
            break;
        }
        let rings = fitted_rings(limb, spans.min(if total >= 1000 { 4 } else { 3 }), scale);
        sweep(&mut mesh, &rings, rings.len() - 1, sides);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    #[test]
    fn whorled_limbs_keep_their_bend_and_share_the_leader_area() {
        let joint = |p: [f32; 3], radius| Joint {
            pos: Vec3::from(p),
            radius,
        };
        let leader = vec![
            joint([0., 0., 0.], 1.),
            joint([0., 1., 0.], 0.9),
            joint([0., 2., 0.], 0.8),
        ];
        let branch = vec![
            joint([0., 1., 0.], 0.8),
            joint([0.1, 1.6, 0.], 0.65),
            joint([0.7, 1.2, 0.], 0.24),
            joint([1., 1., 0.], 0.03),
        ];
        let scales = lateral_scales(&[leader, branch.clone(), branch.clone()]);
        assert_eq!(scales[0], scales[1]);
        assert!((2. * (scales[0] * 0.8).powi(2) - (0.9f32.powi(2) - 0.8f32.powi(2))).abs() < 1e-5);
        let rings = fitted_rings(&branch, 2, scales[0]);
        assert_eq!(rings[1].pos, branch[1].pos);
        assert!(rings[0].radius > rings[1].radius && rings[1].radius > rings[2].radius);
    }
}
