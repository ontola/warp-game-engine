//! A body in pieces: the posed mesh cut along its joints, with raw flesh on
//! every cut, for what an explosion leaves of someone. Growing Guns throws
//! them with its physics, Chopper Duo lets them hang together as a ragdoll
//! until a shell comes too close.
use super::Character;
use glam::{Affine3A, Mat4, Vec3};
use render::cluster::{ClusterMesh, Part as MeshPart, Vertex};
use render::{primitives, Scene};

/// A cut piece: its place among the body's or the head's, its mesh about
/// its middle, that middle, and half its size.
pub type CutPiece = (usize, ClusterMesh, Vec3, Vec3);

/// The material number of the raw caps in [`Character::cut`]'s meshes; every
/// other number is a surface of the model.
pub const CAP: u32 = u32::MAX;

/// The segment of `physics::ragdoll::human` a joint moves with: pelvis, chest,
/// head, upper and lower left arm, right arm, left thigh and shin, right ones.
pub fn segment(joint: &str) -> usize {
    match joint.rsplit(['_', ':']).next().unwrap_or(joint) {
        "Hips" => 0,
        "Neck" | "Head" | "LeftEye" | "RightEye" | "LidXp" | "LidXn" | "LidYp" | "LidYn" | "LidZp" | "LidZn"
        | "RightSmile" | "LeftSmile" | "RightBrow" | "LeftBrow" | "Brows" | "Jaw" => 2,
        "LeftArm" => 3,
        "LeftForeArm" => 4,
        "RightArm" => 5,
        "RightForeArm" => 6,
        "LeftUpLeg" => 7,
        "LeftLeg" | "LeftFoot" | "LeftToeBase" => 8,
        "RightUpLeg" => 9,
        "RightLeg" | "RightFoot" | "RightToeBase" => 10,
        n if n.starts_with("LeftHand") => 4,
        n if n.starts_with("RightHand") => 6,
        _ => 1, // spine and clavicles follow the chest
    }
}

impl Character {
    /// Cut the body as `palette` poses it, in `transform` space: eleven body
    /// pieces (pelvis, two halves of the chest, then the limbs numbered as
    /// [`segment`]) and three of the head. A surface's material is its number.
    pub fn cut(&self, palette: &[Mat4], transform: Affine3A) -> (Vec<CutPiece>, Vec<CutPiece>) {
        let mut surfaces = self.posed_surfaces(&mut Scene::default(), palette, transform);
        for (number, surface) in surfaces.iter_mut().enumerate() { surface.0 = number as u32; }
        let joint_parts: Vec<usize> = self.joints().map(|(name, _)| segment(name)).collect();

        // Compute head center so head triangles split into 3 balanced chunks.
        let mut head_sum = Vec3::ZERO;
        let mut head_count = 0usize;
        for (_, vertices, indices, dom) in &surfaces {
            for tri in indices.chunks_exact(3) {
                let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                if joint_parts.get(dom[a]).copied().unwrap_or(1) == 2
                    || joint_parts.get(dom[b]).copied().unwrap_or(1) == 2
                    || joint_parts.get(dom[c]).copied().unwrap_or(1) == 2
                {
                    let tc = (Vec3::from(vertices[a].pos) + Vec3::from(vertices[b].pos) + Vec3::from(vertices[c].pos)) / 3.0;
                    head_sum += tc;
                    head_count += 1;
                }
            }
        }
        let head_center = if head_count > 0 { head_sum / head_count as f32 } else { Vec3::new(0.0, 0.55, 0.0) };

        // 11 body buckets (0: pelvis, 1: left chest, 2: right chest, 3..11: limbs 3..=10)
        // and 3 head buckets (left face, right face, crown/back).
        let mut body_tris: Vec<Vec<(usize, [u32; 3])>> = vec![Vec::new(); 11];
        let mut head_tris: Vec<Vec<(usize, [u32; 3])>> = vec![Vec::new(); 3];

        for (surf_idx, (_, vertices, indices, dom)) in surfaces.iter().enumerate() {
            for tri in indices.chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]];
                let pa = joint_parts.get(dom[a as usize]).copied().unwrap_or(1);
                let pb = joint_parts.get(dom[b as usize]).copied().unwrap_or(1);
                let pc = joint_parts.get(dom[c as usize]).copied().unwrap_or(1);
                let tc = (Vec3::from(vertices[a as usize].pos) + Vec3::from(vertices[b as usize].pos) + Vec3::from(vertices[c as usize].pos)) / 3.0;
                let part = if pa == 2 || pb == 2 || pc == 2 { 2 } else { pa };
                if part == 2 {
                    let rel = tc - head_center;
                    let angle = rel.z.atan2(rel.x);
                    let bucket = (((angle + std::f32::consts::PI) / std::f32::consts::TAU * 3.0).floor() as usize).min(2);
                    head_tris[bucket].push((surf_idx, [a, b, c]));
                } else {
                    let bucket = match part {
                        0 => 0,
                        1 => if tc.x < 0.0 { 1 } else { 2 },
                        p => p.clamp(3, 10),
                    };
                    body_tris[bucket].push((surf_idx, [a, b, c]));
                }
            }
        }

        // Which pieces meet at each edge: only where a cut parts two of them is
        // there flesh to see. A collar or a cuff was open before.
        let mut meet: Meet = Default::default();
        for (piece, tris) in body_tris.iter().chain(&head_tris).enumerate() {
            for &(surface, t) in tris {
                for e in 0..3 {
                    let at = |k: usize| Vec3::from(surfaces[surface].1[t[k % 3] as usize].pos);
                    let pieces = meet.entry(edge(at(e), at(e + 1))).or_default();
                    if !pieces.contains(&piece) { pieces.push(piece); }
                }
            }
        }

        let body = body_tris
            .into_iter()
            .enumerate()
            .filter_map(|(k, tris)| build_character_shard(&surfaces, &tris, k, &meet).map(|(mesh, centroid, half)| (k, mesh, centroid, half)))
            .collect();
        let head = head_tris
            .into_iter()
            .enumerate()
            .filter_map(|(k, tris)| build_character_shard(&surfaces, &tris, 11 + k, &meet).map(|(mesh, centroid, half)| (k, mesh, centroid, half)))
            .collect();
        (body, head)
    }
}

/// An edge by its ends' places, whichever way round.
type Edge = (glam::IVec3, glam::IVec3);
/// The pieces that have an edge.
type Meet = std::collections::HashMap<Edge, Vec<usize>>;

fn edge(a: Vec3, b: Vec3) -> Edge {
    let key = |v: Vec3| (v * 1e4).round().as_ivec3();
    let (a, b) = (key(a), key(b));
    if a.to_array() <= b.to_array() { (a, b) } else { (b, a) }
}

/// How far inside its cloth a piece's lining lies, metres: less and the two
/// flicker through each other.
const LINING: f32 = 0.006;

fn build_character_shard(
    surfaces: &[(u32, Vec<Vertex>, Vec<u32>, Vec<usize>)],
    tris: &[(usize, [u32; 3])],
    piece: usize,
    meet: &Meet,
) -> Option<(ClusterMesh, Vec3, Vec3)> {
    if tris.is_empty() {
        return None;
    }
    let mut sub_surfaces: Vec<(u32, Vec<Vertex>, Vec<u32>)> = Vec::new();
    let mut remap: std::collections::HashMap<(usize, u32), (usize, u32)> = std::collections::HashMap::new();
    let mut surf_slot: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut pos_sum = Vec3::ZERO;
    let mut pos_count = 0usize;

    for &(surf_idx, [a, b, c]) in tris {
        let slot = *surf_slot.entry(surf_idx).or_insert_with(|| {
            let s = sub_surfaces.len();
            sub_surfaces.push((surfaces[surf_idx].0, Vec::new(), Vec::new()));
            s
        });
        for v_idx in [a, b, c] {
            let (_, local_idx) = *remap.entry((surf_idx, v_idx)).or_insert_with(|| {
                let v = surfaces[surf_idx].1[v_idx as usize];
                pos_sum += Vec3::from(v.pos);
                pos_count += 1;
                let sub = &mut sub_surfaces[slot].1;
                sub.push(v);
                (slot, sub.len() as u32 - 1)
            });
            sub_surfaces[slot].2.push(local_idx);
        }
    }
    if pos_count < 3 {
        return None;
    }
    let centroid = pos_sum / pos_count as f32;
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for (_, verts, _) in &mut sub_surfaces {
        for v in verts {
            let p = Vec3::from(v.pos) - centroid;
            lo = lo.min(p);
            hi = hi.max(p);
            v.pos = p.to_array();
        }
    }

    // Close every cut with raw flesh, a fan round the middle of the edges it
    // shares with that neighbour. Sorted, so that meshlets pack the same way in
    // every replay.
    let mut cuts: std::collections::BTreeMap<usize, std::collections::BTreeMap<([i32; 3], [i32; 3]), (Vec3, Vec3)>> = Default::default();
    for &(surface, t) in tris {
        for e in 0..3 {
            let at = |k: usize| Vec3::from(surfaces[surface].1[t[k % 3] as usize].pos);
            let (a, b) = (at(e), at(e + 1));
            let k = edge(a, b);
            if k.0 == k.1 { continue; }
            if let Some(&other) = meet.get(&k).into_iter().flatten().find(|p| **p != piece) {
                cuts.entry(other).or_default().insert((k.0.to_array(), k.1.to_array()), (a - centroid, b - centroid));
            }
        }
    }
    let mut cap_verts = Vec::new();
    let mut cap_indices = Vec::new();
    for edges in cuts.values() {
        let middle = edges.values().map(|(a, b)| (*a + *b) * 0.5).sum::<Vec3>() / edges.len() as f32;
        // A little hollow, as torn flesh is.
        let middle = middle * 0.88;
        for &(pa, pb) in edges.values() {
            let n = (pa - middle).cross(pb - middle).normalize_or(Vec3::Y);
            // Both ways round, each facing where it is seen from: outward.
            let n = if n.dot(middle) < 0.0 { -n } else { n };
            for tri in [[middle, pa, pb], [middle, pb, pa]] {
                let base = cap_verts.len() as u32;
                for (i, v) in tri.iter().enumerate() {
                    cap_verts.push(Vertex { pos: v.to_array(), normal: n.to_array(), uv: [i as f32 * 0.5, 0.0] });
                }
                cap_indices.extend([base, base + 1, base + 2]);
            }
        }
    }

    // Add inner backfaces so open armor/clothing shells never look hollow when tumbling.
    for (_, verts, idx) in &mut sub_surfaces {
        let back: Vec<u32> = idx.chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).collect();
        let flipped = verts.len() as u32;
        let inner: Vec<Vertex> = verts.iter().map(|v| Vertex { pos: (Vec3::from(v.pos) - Vec3::from(v.normal) * LINING).to_array(), normal: (-Vec3::from(v.normal)).to_array(), ..*v }).collect();
        verts.extend(inner);
        idx.extend(back.into_iter().map(|k| k + flipped));
    }

    let coarse_mat = sub_surfaces[0].0;
    let mut parts: Vec<MeshPart> = sub_surfaces
        .iter()
        .filter(|(_, _, idx)| !idx.is_empty())
        .map(|(mat, verts, idx)| MeshPart { vertices: verts, indices: idx, material: *mat })
        .collect();
    if !cap_indices.is_empty() {
        parts.push(MeshPart { vertices: &cap_verts, indices: &cap_indices, material: CAP });
    }
    if parts.is_empty() {
        return None;
    }
    // Far off a box does, a little smaller than the piece because limbs are round.
    let mut far = primitives::cube(coarse_mat);
    for v in &mut far.vertices { v.pos = ((lo + hi) * 0.5 - centroid + Vec3::from(v.pos) * (hi - lo) * 0.8).to_array(); }
    let cluster_mesh = ClusterMesh::build(&parts).with_coarse(far.mesh(), 0.04);
    let half = ((hi - lo) * 0.5).clamp(Vec3::splat(0.03), Vec3::splat(0.45));
    Some((cluster_mesh, centroid, half))
}
