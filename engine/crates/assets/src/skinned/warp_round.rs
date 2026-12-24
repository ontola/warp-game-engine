//! Rounds off a close-up head: the shared body has triangles of up to a
//! centimetre, which show as corners where the surface bends (the rim of an
//! ear, the jaw, a cheek seen against the light). Edges that lie too far from
//! the curve their normals describe get a point on that curve.
//!
//! Everyone gets the same points, chosen on one plain head: people share the
//! order of their vertices and triangles, and keep doing so.
use super::warp_skin::{FACE, METRES};
use glam::{IVec3, Vec3};
use render::humans::BodyVertex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Metres an edge may lie off the curve.
const OFF: f32 = 0.000_12;

fn place(p: Vec3) -> IVec3 {
    (p * 20000.).round().as_ivec3()
}

/// One round: the edges that get a point, in order, and the skin's triangles
/// after. Clothes shift a body's numbers, so these count skin vertices only.
struct Round {
    edges: Vec<(u32, u32)>,
    skin: Vec<u32>,
}

/// Put the points in a body that has its shape.
pub(super) fn head(body: &mut Vec<BodyVertex>, indices: &mut Vec<u32>) {
    static ROUNDS: OnceLock<Vec<Round>> = OnceLock::new();
    let rounds = ROUNDS.get_or_init(|| {
        let plain = render::humans::Instance::person(5, Vec3::ZERO, 0., &Default::default());
        let (mut body, mut indices) = plain.fitted_mesh(false);
        let eyes = super::warp_human::eye_midpoint(&body);
        // An ear needs two rounds: its rim turns right over in a centimetre.
        let mut lids: HashSet<(u32, u32)> = super::warp_lid::along().into_iter().collect();
        // An edge along a seam of the texture has a twin that would not follow.
        let own = skin(&body);
        let mut at: HashMap<IVec3, u32> = HashMap::new();
        own.iter().for_each(|&i| *at.entry(place(body[i as usize].position)).or_default() += 1);
        let seam = |k: u32| at[&place(body[own[k as usize] as usize].position)] > 1;
        lids.retain(|&(a, b)| !(seam(a) && seam(b)));
        (0..2).map(|_| {
            let round = choose(&body, &indices, eyes, &mut lids);
            apply(&round, &mut body, &mut indices);
            round
        }).collect()
    });
    for round in rounds {
        apply(round, body, indices);
    }
}

/// The skin's normal at each place: the mesh is split along its seams.
fn normals(body: &[BodyVertex], indices: &[u32]) -> HashMap<IVec3, Vec3> {
    let mut normals: HashMap<IVec3, Vec3> = HashMap::new();
    for t in indices.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| &body[t[k] as usize]);
        if v[0].material == FACE {
            let n = (v[1].position - v[0].position).cross(v[2].position - v[0].position);
            for v in v {
                *normals.entry(place(v.position)).or_insert(Vec3::ZERO) += n;
            }
        }
    }
    normals.values_mut().for_each(|n| *n = n.normalize_or_zero());
    normals
}

/// How far the middle of an edge lies from the curve between its ends.
fn off(normals: &HashMap<IVec3, Vec3>, a: Vec3, b: Vec3) -> Vec3 {
    let bend = |from: Vec3, to: Vec3| {
        let n = normals[&place(from)];
        n * n.dot(to - from)
    };
    -(bend(a, b) + bend(b, a)) / 8.
}

/// The skin's vertices in order.
fn skin(body: &[BodyVertex]) -> Vec<u32> {
    (0..body.len() as u32).filter(|&i| body[i as usize].material == FACE).collect()
}

/// The skin's triangles, by the place of their vertices in that order.
fn triangles(body: &[BodyVertex], indices: &[u32]) -> Vec<u32> {
    let mut at = vec![u32::MAX; body.len()];
    for (k, &i) in skin(body).iter().enumerate() {
        at[i as usize] = k as u32;
    }
    indices.chunks_exact(3).filter(|t| body[t[0] as usize].material == FACE).flatten().map(|&i| at[i as usize]).collect()
}

/// `lids`: edges along the eyelids, which are split whatever their curve; the
/// halves take their place.
fn choose(body: &[BodyVertex], indices: &[u32], eyes: Vec3, lids: &mut HashSet<(u32, u32)>) -> Round {
    let edge = |a: u32, b: u32| {
        let (a, b) = (place(body[a as usize].position), place(body[b as usize].position));
        if a.to_array() < b.to_array() { (a, b) } else { (b, a) }
    };
    let normals = normals(body, indices);
    // An edge that something else than skin shares stays as it is.
    let fixed: HashSet<_> = indices.chunks_exact(3).filter(|t| body[t[0] as usize].material != FACE)
        .flat_map(|t| [0, 1, 2].map(|k| edge(t[k], t[(k + 1) % 3]))).collect();
    // Lids lie on the ball of the eye and lips on each other: those stay.
    let kept = |v: &BodyVertex| {
        let p = (v.position - eyes) * METRES;
        v.lid_closure != Vec3::ZERO || p.y < -0.16
            || (p.x.abs() < 0.034 && (-0.092..-0.060).contains(&p.y) && p.z > -0.03)
            || (p.x.abs() < 0.052 && p.y.abs() < 0.014 && p.z > -0.03)
    };
    let mut between: HashMap<(u32, u32), Option<u32>> = HashMap::new();
    let mut round = Round { edges: vec![], skin: vec![] };
    let mut halves = Vec::new();
    let skin = skin(body);
    for t in triangles(body, indices).chunks_exact(3) {
        let mid = [0, 1, 2].map(|k| {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *between.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let next = (skin.len() + round.edges.len()) as u32;
                if lids.remove(&(a.min(b), a.max(b))) {
                    halves.extend([(a, next), (b, next)]);
                    round.edges.push((a, b));
                    return Some(next);
                }
                let (u, v) = (&body[skin[a as usize] as usize], &body[skin[b as usize] as usize]);
                let away = off(&normals, u.position, v.position).length();
                // Where the surface folds sharply the normals describe no curve.
                if kept(u) || kept(v) || fixed.contains(&edge(skin[a as usize], skin[b as usize]))
                    || away * METRES < OFF || away > STEEP * u.position.distance(v.position) {
                    return None;
                }
                round.edges.push((a, b));
                Some(next)
            })
        });
        // One, two or three edges of a triangle are split.
        match mid {
            [None, None, None] => round.skin.extend(t),
            [Some(x), Some(y), Some(z)] => round.skin.extend([t[0], x, z, x, t[1], y, z, y, t[2], x, y, z]),
            _ => {
                // Turn it so that the first edge is split and the last is not.
                let k = (0..3).find(|&k| mid[k].is_some() && mid[(k + 2) % 3].is_none()).unwrap();
                let [a, b, c] = [0, 1, 2].map(|i| t[(k + i) % 3]);
                let x = mid[k].unwrap();
                match mid[(k + 1) % 3] {
                    None => round.skin.extend([a, x, c, x, b, c]),
                    Some(y) => round.skin.extend([x, b, y, a, x, y, a, y, c]),
                }
            }
        }
    }
    lids.extend(halves);
    round
}

/// The most a point may stand off its edge, over the edge's length.
const STEEP: f32 = 0.25;

fn apply(round: &Round, body: &mut Vec<BodyVertex>, indices: &mut Vec<u32>) {
    let normals = normals(body, indices);
    let own = skin(body);
    for &(a, b) in &round.edges {
        let (u, v) = (&body[own[a as usize] as usize], &body[own[b as usize] as usize]);
        let away = off(&normals, u.position, v.position).clamp_length_max(STEEP * u.position.distance(v.position));
        let both = |x: f32, y: f32| 0.5 * (x + y);
        let point = BodyVertex {
            position: 0.5 * (u.position + v.position) + away,
            normal: (u.normal + v.normal).normalize_or(u.normal),
            uv: std::array::from_fn(|i| both(u.uv[i], v.uv[i])),
            limb_weights: std::array::from_fn(|i| both(u.limb_weights[i], v.limb_weights[i])),
            lid_closure: 0.5 * (u.lid_closure + v.lid_closure),
            expression: std::array::from_fn(|i| both(u.expression[i], v.expression[i])),
            head_weight: both(u.head_weight, v.head_weight),
            material: FACE,
        };
        body.push(point);
    }
    let all = skin(body);
    // The skin's triangles in the place of the old ones.
    let first = indices.chunks_exact(3).position(|t| body[t[0] as usize].material == FACE).unwrap_or(0) * 3;
    let mut rest: Vec<u32> = indices.chunks_exact(3).filter(|t| body[t[0] as usize].material != FACE).flatten().copied().collect();
    rest.splice(first..first, round.skin.iter().map(|&k| all[k as usize]));
    *indices = rest;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_head_has_no_cracks_and_everyone_shares_its_points() {
        // Edges of the skin that only one triangle has.
        let open = |body: &[BodyVertex], indices: &[u32]| {
            let mut count: HashMap<(IVec3, IVec3), i32> = HashMap::new();
            for t in indices.chunks_exact(3).filter(|t| body[t[0] as usize].material == FACE) {
                for k in 0..3 {
                    let (a, b) = (place(body[t[k] as usize].position), place(body[t[(k + 1) % 3] as usize].position));
                    // (Both ends in one place, a tenth of a millimetre: no crack.)
                    if a == b { continue }
                    if a.to_array() < b.to_array() { *count.entry((a, b)).or_default() += 1 } else { *count.entry((b, a)).or_default() -= 1 }
                }
            }
            count.values().filter(|&&n| n != 0).count()
        };
        let mut shared: Option<(usize, Vec<u32>)> = None;
        for seed in 0..12 {
            let person = render::humans::Instance::person(seed, Vec3::ZERO, 0., &Default::default());
            let (mut body, mut indices) = person.fitted_mesh(seed % 2 == 1);
            // The points are chosen by number, on another head.
            let same = (skin(&body).len(), triangles(&body, &indices));
            assert!(*shared.get_or_insert_with(|| same.clone()) == same, "person {seed} has other skin");
            let (was, had, triangles) = (open(&body, &indices), body.len(), indices.len() / 3);
            head(&mut body, &mut indices);
            if seed == 0 { println!("{had} to {} vertices, {triangles} to {} triangles", body.len(), indices.len() / 3); }
            assert!(body.len() > had && indices.len() / 3 < triangles + 16_000);
            assert_eq!(open(&body, &indices), was, "person {seed}");
            assert!(body.iter().all(|v| v.position.is_finite() && v.normal.is_normalized()));
        }
    }
}
