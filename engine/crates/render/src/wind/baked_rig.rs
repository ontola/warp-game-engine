//! Recover the rigid parts of a baked woodland tree once, at registration.
//! No per-instance copies. Cluster-local vertex numbers can differ across
//! a cut, but they point into the same authored mesh vertex array.
use crate::{
    Scene,
    cluster::GpuCluster,
    scene::{ALPHA_TEST, BARK_LAYER, THIN_FOLIAGE},
};
use glam::Vec3;
use std::collections::HashMap;

fn triangle(scene: &Scene, c: &GpuCluster, tri: u32) -> [u32; 3] {
    let packed = scene.tris[(c.first_tri + tri) as usize];
    [0, 8, 16]
        .map(|shift| scene.cluster_verts[(c.first_vert + ((packed >> shift) & 255u32)) as usize])
}

#[derive(Default)]
struct Piece {
    vertices: Vec<u32>,
    triangles: usize,
    material: u32,
    depth: u32,
    bark: bool,
}

fn root(links: &mut HashMap<u32, u32>, mut v: u32) -> u32 {
    while links[&v] != v {
        let next = links[&links[&v]];
        links.insert(v, next);
        v = next;
    }
    v
}

// Original triangles alone determine connectivity. A reduced cut can bridge
// neighbouring parts. Sideways' discrete far mesh has its own source vertices.
fn components(scene: &Scene, clusters: &[GpuCluster]) -> Vec<Piece> {
    let mut links = HashMap::new();
    let mut faces = Vec::new();
    for c in clusters {
        let mat = scene.materials[c.material as usize];
        let leaves = ALPHA_TEST | THIN_FOLIAGE;
        if (mat.layer != BARK_LAYER && mat.flags & leaves != leaves)
            || crate::tree_impostor::is_material(scene, c.material)
            || (c.own_error > 0.0 && c.depth == 0)
        {
            continue;
        }
        for tri in 0..c.tri_count {
            let ids = triangle(scene, c, tri);
            let mut first = ids[0];
            for v in ids {
                links.entry(v).or_insert(v);
                let a = root(&mut links, first);
                let b = root(&mut links, v);
                first = a.min(b);
                links.insert(a.max(b), first);
            }
            faces.push((first, c.material, c.depth));
        }
    }
    // Root is the lowest original vertex. Sorting also restores ring order
    // and the paired quads emitted by woodland.py, independent of cluster sort.
    let mut vertices: Vec<_> = links.keys().copied().collect();
    vertices.sort_unstable();
    let mut groups = Vec::<Piece>::new();
    let mut by_first = HashMap::new();
    for v in vertices {
        let first = root(&mut links, v);
        let id = *by_first.entry(first).or_insert_with(|| {
            groups.push(Piece::default());
            groups.len() - 1
        });
        groups[id].vertices.push(v);
    }
    for (v, material, depth) in faces {
        let piece = &mut groups[by_first[&root(&mut links, v)]];
        piece.triangles += 1;
        piece.material = material;
        piece.bark = scene.materials[material as usize].layer == BARK_LAYER;
        piece.depth = depth;
    }
    groups
}

struct Stem {
    piece: usize,
    axis: Vec<Vec3>,
    radius: f32,
    grounded: bool,
    joint: u32,
}

impl Stem {
    // bake_woodland_tree::sweep writes equal rings, no base cap and a
    // triangle fan on the tip. With S sides that is 2V - S - 2 triangles.
    fn read(scene: &Scene, piece: usize, group: &Piece) -> Option<Self> {
        let ids = &group.vertices;
        let sides = (2 * ids.len()).checked_sub(group.triangles + 2)?;
        if !(3..=12).contains(&sides) || ids.len() < 2 * sides || ids.len() % sides != 0 {
            return None;
        }
        let point = |&v: &u32| Vec3::from(scene.vertices[v as usize].pos);
        let axis: Vec<_> = ids
            .chunks_exact(sides)
            .map(|ring| ring.iter().map(point).sum::<Vec3>() / sides as f32)
            .collect();
        let base = axis[0];
        let radius = ids[..sides]
            .iter()
            .map(|v| point(v).distance(base))
            .fold(0., f32::max);
        // The baker cuts every trunk's foot flat to the ground. Each tree
        // in a stand can have a different ground height.
        let grounded = ids[..sides]
            .iter()
            .all(|v| (point(v).y - base.y).abs() < 1e-5)
            && axis.last()?.y > base.y;
        Some(Self {
            piece,
            axis,
            radius,
            grounded,
            joint: 0,
        })
    }

    fn distance_squared(&self, p: Vec3) -> f32 {
        self.axis
            .windows(2)
            .map(|w| {
                let d = w[1] - w[0];
                let t = (p - w[0]).dot(d) / d.length_squared().max(1e-12);
                p.distance_squared(w[0] + d * t.clamp(0., 1.))
            })
            .fold(f32::INFINITY, f32::min)
    }
}

fn bind(scene: &mut Scene, pieces: &[Piece], bindings: &mut HashMap<u32, u32>) {
    let mut stems: Vec<_> = pieces
        .iter()
        .enumerate()
        .filter(|(_, g)| g.bark)
        .filter_map(|(i, g)| Stem::read(scene, i, g))
        .collect();
    // Bound the nearest-segment search for unrelated imported models.
    if stems.len() < 2 || stems.len() > 512 {
        return;
    }
    // A very fine or near-vertical twig can have a level ring too, especially
    // after position quantization. Only the lowest level foot is grounded.
    let floor = stems
        .iter()
        .filter(|s| s.grounded)
        .map(|s| s.axis[0].y)
        .fold(f32::INFINITY, f32::min);
    for stem in &mut stems {
        stem.grounded &= stem.axis[0].y < floor + 1e-4;
    }
    // Visit trunks before their limbs, and larger supports before twigs.
    stems.sort_by(|a, b| {
        b.grounded
            .cmp(&a.grounded)
            .then(b.radius.total_cmp(&a.radius))
    });
    for i in 0..stems.len() {
        let (supports, rest) = stems.split_at_mut(i);
        let stem = &mut rest[0];
        if stem.grounded {
            continue;
        }
        let group = &pieces[stem.piece];
        let pivot = stem.axis[0];
        // Ignore the shared base of sibling branches in a whorl. Their
        // support must pass through the fork rather than start there.
        let support = supports
            .iter()
            .filter(|s| s.grounded || s.axis[0].distance(pivot) > 2. * s.radius)
            .map(|s| (s, s.distance_squared(pivot)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((parent, _)) = support else { continue };
        let direction = *stem.axis.last().unwrap() - pivot;
        let reach = stem
            .axis
            .iter()
            .map(|p| p.distance(pivot))
            .fold(0., f32::max);
        if reach < 0.01 {
            continue;
        }
        // Two rotations at most. A finer twig rides its parent's frame.
        if parent.joint != 0 && scene.tree_rig[parent.joint as usize][2] != 0 {
            stem.joint = parent.joint;
        } else {
            let phase = (pivot.dot(Vec3::new(0.73, 1.19, 0.47))
                + direction.dot(Vec3::new(1.7, 0.3, 0.9)))
            .rem_euclid(std::f32::consts::TAU);
            let heading = if direction.x.abs() + direction.z.abs() < 1e-5 {
                0.
            } else {
                direction.z.atan2(direction.x)
            };
            let angle = (0.115 / (reach + 0.35).sqrt()).clamp(0.04, 0.18);
            stem.joint = scene.tree_rig.len() as u32 + 1;
            scene
                .tree_rig
                .push(pivot.extend(phase).to_array().map(f32::to_bits));
            scene.tree_rig.push([
                reach.to_bits(),
                angle.to_bits(),
                parent.joint,
                heading.to_bits(),
            ]);
        }
        for &v in &group.vertices {
            bindings.insert(v, stem.joint);
        }
    }

    // Each folded card is one component. The two crossed cards of one
    // spray are consecutive in their material and share a central spine.
    // Measure the diagonal that stays fixed through the fold.
    let centre = |g: &Piece| {
        let point = |k: usize| Vec3::from(scene.vertices[g.vertices[k] as usize].pos);
        (point(0) + point(2)) * 0.5
    };
    let mut i = 0;
    while i < pieces.len() {
        let g = &pieces[i];
        i += 1;
        if g.vertices.len() != 4 || g.triangles != 2 || g.bark {
            continue;
        }
        let mut p = centre(g);
        let start = i - 1;
        if let Some(h) = pieces.get(i).filter(|h| {
            h.material == g.material
                && h.vertices.len() == 4
                && h.triangles == 2
                && h.vertices[0] == g.vertices[3] + 1
        }) {
            let q = centre(h);
            let half_diagonal = p.distance(Vec3::from(scene.vertices[g.vertices[0] as usize].pos));
            if p.distance(q) < half_diagonal {
                p = (p + q) * 0.5;
                i += 1;
            }
        }
        let Some((stem, _)) = stems
            .iter()
            .map(|s| (s, s.distance_squared(p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        else {
            continue;
        };
        if stem.joint != 0 {
            for card in &pieces[start..i] {
                for &v in &card.vertices {
                    bindings.insert(v, stem.joint);
                }
            }
        }
    }
}

// A chord is bounded by the arc. Compare the parent-rotated original
// point with the parent-rotated child pose: their separation is unchanged
// by the parent rotation. The sum therefore bounds either extreme.
fn travel(rig: &[[u32; 4]], mut joint: u32, p: Vec3) -> f32 {
    let mut distance = 0.0;
    while joint != 0 {
        let pivot = rig[joint as usize - 1].map(f32::from_bits);
        let params = rig[joint as usize];
        distance += p.distance(Vec3::from_slice(&pivot)) * f32::from_bits(params[1]);
        joint = params[2];
    }
    distance
}

/// Return the largest additional displacement in mesh space at full drive.
pub(super) fn register(scene: &mut Scene, mesh: usize) -> f32 {
    let m = &scene.meshes[mesh];
    let first = m.first_cluster as usize;
    let end = first + m.cluster_count as usize;
    let pieces = components(scene, &scene.clusters[first..end]);
    // Each woodland glTF node emits its sweeps then its cards. Split on
    // the next wood run so overlapping crowns in a flattened stand cannot
    // inherit a neighbour's hinge. Discrete near/far meshes also start anew.
    let mut bindings = HashMap::new();
    for tree in pieces.chunk_by(|a, b| a.depth == b.depth && (a.bark || !b.bark)) {
        bind(scene, tree, &mut bindings);
    }
    if bindings.is_empty() {
        return 0.;
    }
    let mut bound = 0.0f32;
    for id in first..end {
        let c = scene.clusters[id];
        let mut table = [[0u32; 4]; crate::cluster::MAX_TRIS.div_ceil(4)];
        let mut active = false;
        for tri in 0..c.tri_count {
            let ids = triangle(scene, &c, tri);
            let [a, b, d] = ids.map(|v| bindings.get(&v).copied().unwrap_or(0));
            let joint = if a == b || a == d {
                a
            } else if b == d {
                b
            } else {
                0
            };
            if joint == 0 {
                continue;
            }
            active = true;
            table[tri as usize / 4][tri as usize % 4] = joint;
            for v in ids {
                let p = Vec3::from(scene.vertices[v as usize].pos);
                bound = bound.max(travel(&scene.tree_rig, joint, p));
            }
        }
        if active {
            scene.clusters[id].order = (c.order & 3) | ((scene.tree_rig.len() as u32 + 1) << 2);
            scene
                .tree_rig
                .extend_from_slice(&table[..c.tri_count.div_ceil(4) as usize]);
        }
    }
    bound
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cluster::{ClusterMesh, Part, Vertex},
        scene::Material,
    };
    use bytemuck::Zeroable;

    // A trunk, main limb, secondary limb and terminal twig. Each sweep has
    // three sides, an open base and a closed tip just like the phone tier.
    fn fixture(scene: &mut Scene, limbs: usize) -> ClusterMesh {
        let bark = scene.add_material(Material {
            layer: BARK_LAYER,
            ..Material::zeroed()
        });
        let leaf = scene.add_material(Material {
            flags: ALPHA_TEST | THIN_FOLIAGE,
            ..Material::zeroed()
        });
        let vertex = |p: Vec3| Vertex {
            pos: p.to_array(),
            ..Vertex::zeroed()
        };
        let mut wood = Vec::new();
        let mut indices = Vec::new();
        let fork = Vec3::Y * 2.;
        let end = fork + Vec3::X * 2.;
        let tip = end + Vec3::Z;
        for (start, delta, radius) in [
            (Vec3::ZERO, fork, 0.2),
            (fork, end - fork, 0.10),
            (end, tip - end, 0.05),
            (tip, Vec3::X * 0.5, 0.02),
        ]
        .into_iter()
        .take(1 + limbs)
        {
            let first = wood.len() as u32;
            let (x, y) = delta.normalize().any_orthonormal_pair();
            for p in [start, start + delta] {
                for dir in [x, y, -x - y] {
                    wood.push(vertex(p + radius * dir));
                }
            }
            for k in 0..3 {
                let (a, b) = (first + k, first + (k + 1) % 3);
                indices.extend([a, b, a + 3, b, b + 3, a + 3]);
            }
            indices.extend([first + 3, first + 4, first + 5]);
        }
        let cards = [Vec3::X, Vec3::Z]
            .into_iter()
            .flat_map(|x| {
                let y = Vec3::Y;
                [-x - y, x - y, x + y, -x + y].map(|d| vertex(tip + d * 0.2))
            })
            .collect::<Vec<_>>();
        ClusterMesh::build_fixed(
            &[
                Part {
                    vertices: &wood,
                    indices: &indices,
                    material: bark,
                },
                Part {
                    vertices: &cards,
                    indices: &[0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
                    material: leaf,
                },
            ],
            [1., 1., 0., 4.],
        )
    }

    #[test]
    fn baked_rig_leaves_single_stem_unmodified() {
        let mut scene = Scene::default();
        let mesh = fixture(&mut scene, 0);
        let id = scene.add_mesh(&mesh);
        assert_eq!(register(&mut scene, id), 0.);
        assert!(scene.tree_rig.is_empty());
    }

    #[test]
    fn baked_rig_motion_keeps_each_fork_attached() {
        use crate::wind::WindState;
        use glam::Affine3A;

        let mut scene = Scene::default();
        let mesh = fixture(&mut scene, 2);
        let id = scene.add_mesh(&mesh);
        scene.register_tree_wind(id);
        scene.add_instance(id, Affine3A::IDENTITY);
        scene.dynamic_instances.push(0..1);
        scene.add_instance(id, Affine3A::IDENTITY);
        let wind = WindState {
            strength: 0.35,
            ..Default::default()
        };
        assert_eq!(
            wind.sample_tree_branch(&scene, 1, 0, 7, &[]),
            Affine3A::IDENTITY
        );

        let pose = |wind: WindState, tri| wind.sample_tree_branch(&scene, 0, 0, tri, &[]);
        for tri in [0, 7, 14] {
            assert_eq!(pose(WindState::default(), tri), Affine3A::IDENTITY);
        }
        let fork = Vec3::Y * 2.;
        let end = fork + Vec3::X * 2.;
        let tip = end + Vec3::Z;
        let mut low = [f32::INFINITY; 2];
        let mut high = [f32::NEG_INFINITY; 2];
        for frame in 0..=240 {
            let wind = WindState {
                strength: 0.35,
                time_seconds: frame as f64 / 60.,
                ..Default::default()
            };
            assert_eq!(pose(wind, 0), Affine3A::IDENTITY);
            let main = pose(wind, 7);
            let child = pose(wind, 14);
            assert!(main.transform_point3(fork).distance(fork) < 1e-5);
            let moved = main.transform_point3(end);
            assert!(child.transform_point3(end).distance(moved) < 1e-5);
            // Remove inherited sway to measure the child's own movement.
            let local_tip = main.inverse().transform_point3(child.transform_point3(tip));
            for (i, y) in [moved.y, local_tip.y].into_iter().enumerate() {
                low[i] = low[i].min(y);
                high[i] = high[i].max(y);
            }
        }
        for i in 0..2 {
            assert!(high[i] - low[i] > 0.02, "no independent sway at joint {i}");
        }
    }

    #[test]
    fn baked_rig_bounds_two_joint_chains_and_separates_tiers() {
        let mut scene = Scene::default();
        let mut mesh = fixture(&mut scene, 3).with_coarse(fixture(&mut scene, 1), 0.2);
        mesh.sort_coarse_first();
        let id = scene.add_mesh(&mesh);
        let bound = register(&mut scene, id);
        assert!(bound > 0. && bound.is_finite());
        let joint = |c: &GpuCluster, tri| scene.tree_branch_id(c, tri);
        let mut main = [0; 2];
        for depth in [0, 1] {
            let at = |n| {
                scene
                    .clusters
                    .iter()
                    .find(|c| c.depth == depth && c.tri_count == n)
                    .unwrap()
            };
            let wood = at(if depth == 0 { 28 } else { 14 });
            assert_eq!(wood.order & 3, 1);
            assert_eq!(joint(wood, 0), 0);
            let limb = joint(wood, 7);
            assert_ne!(limb, 0);
            assert_eq!(scene.tree_rig[limb as usize][2], 0);
            main[depth as usize] = limb;
            let terminal = if depth == 0 {
                let twig = joint(wood, 14);
                assert_eq!(scene.tree_rig[twig as usize][2], limb);
                assert_eq!(joint(wood, 21), twig);
                assert!(
                    (f32::from_bits(scene.tree_rig[twig as usize][3])
                        - std::f32::consts::FRAC_PI_2)
                        .abs()
                        < 1e-5
                );
                twig
            } else {
                limb
            };
            let cards = at(4);
            for t in 0..4 {
                assert_eq!(joint(cards, t), terminal);
                for v in triangle(&scene, cards, t) {
                    let p = Vec3::from(scene.vertices[v as usize].pos);
                    assert!(travel(&scene.tree_rig, terminal, p) <= bound);
                }
            }
        }
        assert_ne!(main[0], main[1]);
    }
}
