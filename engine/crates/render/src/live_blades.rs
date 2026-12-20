//! Local blade pivots for full-detail virtual sprays on articulated trees.
//! Prepare after clustering, before page packing. The cook, simplification,
//! optical voxels and authored source data keep their original UVs.
use crate::{Scene, cluster::{GpuCluster, Vertex}, scene::{GeometryCategory, PART_WIND, THIN_FOLIAGE, TWO_SIDED}};
use glam::Vec3;
use std::collections::HashMap;

// GpuCluster.order bit 0 is the coarse-first sort flag. Bit 1 explicitly
// opts full-detail blade clusters into the live UV interpretation.
const LIVE_BLADE_CLUSTER: u32 = 1 << 1;

/// Each basis is two finite floats in [8, 16). Their mantissas store three
/// signed coordinates at 1/2048 m and a 7-bit length. See leaf_wind.wgsl.
fn encode(pivot: Vec3, length: f32) -> [f32; 2] {
    let [x, y, z] = (pivot * 2048.0 + Vec3::splat(4096.0)).round().as_uvec3().to_array();
    let reach = ((length / 0.16).clamp(0.1, 1.0) * 127.0).round() as u32;
    [(x << 10) | (z & 1023), (y << 10) | ((z >> 10) << 7) | reach]
        .map(|code| f32::from_bits(0x4100_0000 | code))
}

/// Only accept the authored ring layouts in plant_spray and the folded
/// broadleaf blade in plant_growth_assembly. Negative octahedral needle
/// bases and stalks must keep their widening directions.
fn blade(v: &[Vertex]) -> Option<(usize, Vec3)> {
    let root = Vec3::from(v[0].pos);
    // ThinPieces emits vertices in first-triangle order. An inward
    // folded leaf reverses its first face, swapping tip and right edge.
    if v.len() >= 4 && v[0].uv == [0.5, 0.1] && v[3].uv == [0., 0.42]
        && ((v[1].uv == [1., 0.42] && v[2].uv == [0.5, 1.])
            || (v[2].uv == [1., 0.42] && v[1].uv == [0.5, 1.])) {
        return Some((4, root));
    }
    if v.len() >= 26 && v[0].uv == [0.5, 0.] && v[25].uv == [0.5, 1.]
        && v[1..25].chunks_exact(6).zip([0.16, 0.39, 0.65, 0.85])
            .all(|(ring, t)| ring.iter().all(|p| p.uv[1] == t)) {
        return Some((26, root));
    }
    if v.len() >= 10 && v[9].uv == [0.5, 1.]
        && v[..9].chunks_exact(3).zip([0., 0.4, 0.77]).all(|(ring, t)| {
            ring[0].uv == [0., t] && ring[1].uv == [1., t] && ring[2].uv == [0.5, t]
        }) {
        return Some((10, (root + Vec3::from(v[1].pos) + Vec3::from(v[2].pos)) / 3.0));
    }
    None
}

fn prepare_vertices(vertices: &mut [Vertex]) -> f32 {
    let mut pad = 0.0f32;
    let mut i = 0;
    while i < vertices.len() {
        let Some((count, pivot)) = blade(&vertices[i..]) else { i += 1; continue; };
        let piece = &mut vertices[i..i + count];
        i += count;
        let length = piece.iter().map(|v| Vec3::from(v.pos).distance(pivot)).fold(0.0, f32::max);
        if pivot.abs().max_element() > 1.99 || !(0.008..=0.25).contains(&length) { continue; }
        let uv = encode(pivot, length);
        for v in piece { v.uv = uv; }
        // Arc length bounds chord length, including half a quantization cell.
        pad = pad.max((length + 0.0005) * 0.44);
    }
    pad
}

/// The cook needs closed solids for extinction. For two-sided rasterization
/// spend the same four faces on a curved, pointed blade with two shoulders.
/// Only accept complete clusters of the folded oak/birch leaves.
/// Leave the original buffers intact for clusters sharing their geometry.
fn ovate_leaves(
    c: &mut GpuCluster,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    tris: &mut Vec<u32>,
) -> Option<f32> {
    let count = c.tri_count as usize;
    // At most 128 triangles = 32 leaves = 192 local vertices. Each
    // triangle packs three byte indices and one untouched wind tag.
    if count == 0 || count % 4 != 0 || count / 4 * 6 > 256 { return None; }
    // Young trees have fewer than MIN_THIN_PIECES per tuft. Their meshlet
    // builder can reorder both faces and local indices. The vertex buffer
    // retains the authored groups of four in either clustering policy.
    let original = &tris[c.first_tri as usize..][..count];
    let last = original.iter().flat_map(|t| {
        let [a, b, d, _] = t.to_le_bytes();
        [a, b, d]
    }).max()?;
    if last as usize + 1 != count { return None; }
    let source = &indices[c.first_vert as usize..][..count];
    let mut order: Vec<_> = (0..count).collect();
    order.sort_unstable_by_key(|&i| source[i]);
    let mut rank = [0u8; 256];
    for (i, &local) in order.iter().enumerate() { rank[local] = i as u8; }
    let mut blades = Vec::with_capacity(count / 4 * 6);
    let mut pad = 0.0f32;
    for group in order.chunks_exact(4) {
        let v: [Vertex; 4] = std::array::from_fn(|j| vertices[source[group[j]] as usize]);
        let (4, root) = blade(&v)? else { return None; };
        let (right, tip) = if v[1].uv[0] == 1. { (1, 2) } else { (2, 1) };
        let span = (Vec3::from(v[right].pos) - Vec3::from(v[3].pos)) * 0.5;
        let axis = Vec3::from(v[tip].pos) - root;
        let length = axis.length();
        // Saplings have fewer, larger leaves. Their encoded wind response
        // saturates at 16 cm, but the motion bounds use the full length.
        if root.abs().max_element() > 1.99 || !(0.008..=0.35).contains(&length) { return None; }
        let across = span.try_normalize()?;
        let arch = span.cross(axis / length);
        let n = Vec3::from(v[0].normal);
        // The sign marks this six-vertex layout in shade.wgsl. Wind
        // decodes only the mantissas and keeps the original pivot.
        let [u, v] = encode(root, length);
        let uv = [-u, v];
        // Projected area relative to the kite is .81*.62 + .65*.77 ≈ 1.
        // Stagger the margins slightly and roll the shading over the blade.
        for (t, x, lift) in [(0., 0., 0.), (0.21, 0.81, 0.15), (0.25, -0.81, 0.15),
                            (0.64, 0.65, 0.19), (0.60, -0.65, 0.19), (1., 0., 0.)] {
            let pos = root + axis * t + span * x + arch * lift;
            let normal = (n - across * (0.30 * x) + axis / length * (0.30 * t - 0.15)).normalize_or(n);
            blades.push(Vertex { pos: pos.to_array(), normal: normal.to_array(), uv });
        }
        // Include both the reshaped rim and the maximum wind rotation.
        pad = pad.max((length + 0.0005) * 0.44 + span.length() * 0.45);
    }
    // Require all four distinct faces of each tetrahedron. Keep each
    // triangle's wind tag and slot even if the source order is scrambled.
    let mut seen = [0u8; 64];
    let mut faces = Vec::with_capacity(count);
    for tri in original {
        let [a, b, d, tag] = tri.to_le_bytes();
        let [a, b, d] = [a, b, d].map(|i| rank[i as usize]);
        let leaf = a / 4;
        if b / 4 != leaf || d / 4 != leaf || a == b || a == d || b == d { return None; }
        // XOR of the four corners is zero, so the three give the missing one.
        let missing = ((a ^ b ^ d) & 3) as usize;
        let mask = &mut seen[leaf as usize];
        if *mask & (1 << missing) != 0 { return None; }
        *mask |= 1 << missing;
        let [i, j, k] = [[0, 1, 2], [1, 3, 2], [2, 3, 4], [3, 5, 4]][missing];
        let base = leaf * 6;
        faces.push(u32::from_le_bytes([base + i, base + j, base + k, tag]));
    }
    let base = vertices.len() as u32;
    c.first_vert = indices.len() as u32;
    indices.extend(base..base + blades.len() as u32);
    vertices.extend(blades);
    c.first_tri = tris.len() as u32;
    tris.extend(faces);
    Some(pad)
}

fn prepare_mesh(scene: &mut Scene, first: u32, count: u32) -> f32 {
    let clusters = &mut scene.clusters[first as usize..(first + count) as usize];
    let material_id = clusters[0].material;
    let material = scene.materials[material_id as usize];
    if material.layer != -1 || material.flags & THIN_FOLIAGE == 0 { return 0.; }
    // A cooked primitive is a single mesh part. Its finest vertices are
    // contiguous in authoring order, even after sorting the cluster table.
    let mut lo = usize::MAX;
    let mut hi = 0;
    let mut pad = 0.0f32;
    for c in clusters.iter_mut().filter(|c| c.own_error == 0. && c.order & LIVE_BLADE_CLUSTER == 0) {
        if material.flags & TWO_SIDED != 0 && c.material == material_id {
            if let Some(margin) = ovate_leaves(c, &mut scene.vertices, &mut scene.cluster_verts, &mut scene.tris) {
                pad = pad.max(margin);
                continue;
            }
        }
        for &tri in &scene.tris[c.first_tri as usize..(c.first_tri + c.tri_count) as usize] {
            for shift in [0, 8, 16] {
                let v = scene.cluster_verts[(c.first_vert + ((tri >> shift) & 255)) as usize] as usize;
                lo = lo.min(v);
                hi = hi.max(v + 1);
            }
        }
    }
    if hi > lo { pad = pad.max(prepare_vertices(&mut scene.vertices[lo..hi])); }
    if pad > 0. {
        for c in clusters.iter_mut().filter(|c| c.own_error == 0.) {
            c.order |= LIVE_BLADE_CLUSTER;
            c.cull[3] += pad;
        }
    }
    pad
}

/// One set of pivots per mesh, one margin per attachment. Return the largest
/// local motion so the tree hierarchy can bound it at any planting scale.
pub(super) fn prepare(scene: &mut Scene) -> f32 {
    let mut pads = HashMap::new();
    let mut largest = 0.0f32;
    for i in 0..scene.instances.len() {
        let t = scene.instances[i];
        if t.sphere[3] >= 0. || t.cluster_count == 0 || t.flags & PART_WIND == 0
            || t.category() != GeometryCategory::Trees { continue; }
        let pad = pads.entry(t.first_cluster)
            .or_insert_with(|| prepare_mesh(scene, t.first_cluster, t.cluster_count));
        let scaled = *pad * t.scale;
        scene.instances[i].sphere[3] -= scaled;
        largest = largest.max(scaled);
    }
    largest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plant_growth_assembly::{Look, Parts}, plant_spray};
    fn decode(uv: [f32; 2]) -> (Vec3, f32) {
        assert!((8.0..16.0).contains(&uv[0].abs()) && (8.0..16.0).contains(&uv[1]));
        let [a, b] = uv.map(|v| v.to_bits() & 0x7f_ffff);
        let z = (a & 1023) | (((b >> 7) & 7) << 10);
        (Vec3::new((a >> 10) as f32, (b >> 10) as f32, z as f32) / 2048.0 - Vec3::splat(2.0),
            (b & 127) as f32 / 127.0)
    }

    #[test]
    fn live_blades_keep_one_attachment_per_real_leaf() {
        let mut birch = Parts::for_look(&Look::silver_birch()).tufts.remove(0);
        let (mut wood, mut leaves) = plant_spray::broadleaf_spray(0);
        let (_, mut needles) = plant_spray::needle_spray(0);
        for (mesh, size) in [(&mut birch, 4), (&mut leaves, 26), (&mut needles, 10)] {
            let pad = prepare_vertices(&mut mesh.vertices);
            assert!(pad > 0.);
            for group in mesh.vertices.chunks_exact(size) {
                let (pivot, reach) = decode(group[0].uv);
                let root = if size == 10 {
                    group[..3].iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>() / 3.
                } else { Vec3::from(group[0].pos) };
                assert!(root.distance(pivot) < 0.0005);
                assert!(group.iter().all(|v| v.uv == group[0].uv));
                let length = group.iter().map(|v| Vec3::from(v.pos).distance(pivot)).fold(0.0, f32::max);
                assert!((reach * 0.16 - length).abs() < 0.0012);
                assert!(length * 0.44 <= pad);
            }
        }
        let mut spruce = Parts::for_look(&Look::norway_spruce()).tufts.remove(0);
        for mesh in [&mut spruce, &mut wood] {
            let uv = mesh.vertices.iter().map(|v| v.uv).collect::<Vec<_>>();
            assert_eq!(prepare_vertices(&mut mesh.vertices), 0.);
            assert!(mesh.vertices.iter().map(|v| v.uv).eq(uv));
        }
    }

    #[test]
    fn folded_broadleaves_keep_area_pivots_and_the_four_face_budget() {
        use crate::cluster::{ClusterMesh, Part, SimplificationPolicy};
        let mut sapling = Look::english_oak();
        sapling.brush_needles = 9;
        sapling.needle_length = 0.26;
        for look in [sapling, Look::english_oak(), Look::silver_birch()] {
            let mut scene = Scene::default();
            let material = scene.add_material(crate::scene::Material {
                tint: [1.; 3], layer: -1, flags: THIN_FOLIAGE | TWO_SIDED,
                roughness: 0.8, metal: 0., scale: 1.,
            });
            let spray = Parts::for_look(&look).tufts.remove(0);
            let mut mesh = ClusterMesh::build_with_policy(&[Part {
                vertices: &spray.vertices, indices: &spray.indices, material,
            }], |_| SimplificationPolicy::ThinPieces);
            mesh.sort_coarse_first();
            for tri in &mut mesh.tris { *tri |= 17 << 24; }
            scene.add_mesh(&mesh);
            let count = mesh.clusters.len() as u32;
            let margin = prepare_mesh(&mut scene, 0, count);
            assert!(margin > 0.);
            let sizes = (scene.vertices.len(), scene.cluster_verts.len(), scene.tris.len());
            assert_eq!(prepare_mesh(&mut scene, 0, count), 0.);
            assert_eq!(sizes, (scene.vertices.len(), scene.cluster_verts.len(), scene.tris.len()));
            let mut leaves = 0;
            for (c, old) in scene.clusters.iter().zip(&mesh.clusters) {
                assert_eq!(c.tri_count, old.tri_count);
                if c.own_error != 0. {
                    assert_eq!((c.first_vert, c.first_tri), (old.first_vert, old.first_tri));
                    continue;
                }
                assert_eq!(c.cull[3], old.cull[3] + margin);
                let at = |i: usize| scene.vertices[scene.cluster_verts[c.first_vert as usize + i] as usize];
                for i in 0..c.tri_count as usize / 4 {
                    leaves += 1;
                    let (root, tip) = (Vec3::from(at(6*i).pos), Vec3::from(at(6*i + 5).pos));
                    let source = spray.vertices.chunks_exact(4)
                        .find(|v| Vec3::from(v[0].pos).distance(root) < 1e-6).unwrap();
                    assert!(tip.distance(Vec3::from(source[2].pos)) < 1e-6);
                    let cross = (Vec3::from(source[1].pos) - Vec3::from(source[3].pos)).cross(tip - root);
                    let mut area = 0.;
                    for &tri in &scene.tris[c.first_tri as usize..][..c.tri_count as usize] {
                        if (tri & 255) as usize / 6 != i { continue; }
                        assert_eq!(tri >> 24, 17);
                        let [a, b, d, _] = tri.to_le_bytes();
                        let [a, b, d] = [a, b, d].map(|index| {
                            let index = index as usize;
                            assert_eq!(index / 6, i);
                            let v = at(index);
                            assert!(Vec3::from(v.normal).is_normalized());
                            assert!(v.uv[0] < 0.);
                            assert!(decode(v.uv).0.distance(root) < 0.0005);
                            Vec3::from(v.pos)
                        });
                        let projected = (b - a).cross(d - a).dot(cross) / cross.length_squared();
                        assert!(projected > 0.);
                        area += projected;
                    }
                    assert!((area - 1.).abs() < 0.01, "{area}");
                }
            }
            assert_eq!(leaves, spray.indices.len() / 12);
        }
    }

    #[test]
    fn standalone_source_blades_expand_the_template_and_every_planting() {
        use crate::foliage_assembly::{Assembly, BranchGroup, Limits, Parameters, PartInstance};
        use crate::vegetation_asset::{AttachLimits, CookedPlant, PlantInstance, SceneVegetation};
        use glam::Mat4;

        let spray = Parts::for_look(&Look::silver_birch()).tufts.remove(0);
        let source = Assembly::from_parts(Parameters::conifer_twig(17), vec![spray],
            vec![BranchGroup { id: 1, parent: None, rest: Mat4::IDENTITY, stiffness: 1. }],
            vec![PartInstance { id: 2, part: 0, branch: 0, rest: Mat4::IDENTITY, material: 0 }],
            vec![crate::scene::Material { tint: [1.; 3], layer: -1, roughness: 0.8,
                flags: THIN_FOLIAGE, scale: 1., metal: 0. }], Limits::default()).unwrap();
        let plant = CookedPlant::cook_source(&source).unwrap();
        let mut scene = Scene::default();
        let mut builder = SceneVegetation::new(&mut scene, AttachLimits {
            virtual_members: true, ..Default::default()
        }).unwrap();
        for id in 1..=2 {
            builder.append(&plant, PlantInstance { id, generation: 0,
                root: Mat4::from_scale(Vec3::splat(id as f32)), category: GeometryCategory::Trees }).unwrap();
        }
        builder.finish_source().unwrap();
        let before = scene.instances.clone();
        assert_eq!(before.len(), 3); // one shared template and two virtual owners
        crate::foliage_runtime::prepare_source_blades(&mut scene);
        let pad = before[0].sphere[3] - scene.instances[0].sphere[3];
        assert!(pad > 0.);
        for (old, branch) in before[1..].iter().zip(&scene.instances[1..]) {
            assert!((branch.sphere[3] - old.sphere[3] - pad * branch.scale).abs() < 1e-6);
        }
        assert!(scene.clusters.iter().any(|c| c.order & LIVE_BLADE_CLUSTER != 0));
        assert!(scene.vertices.iter().any(|v| v.uv[0] >= 8.));
    }

    #[test]
    fn live_blades_prepare_only_virtual_untextured_trees() {
        use crate::{cluster::{ClusterMesh, Part}, scene::Material};
        use glam::Affine3A;
        let mut scene = Scene::default();
        let (_, leaves) = plant_spray::broadleaf_spray(1);
        for (layer, category, flags, animated) in [
            (-1, GeometryCategory::Trees, THIN_FOLIAGE, true),
            (-1, GeometryCategory::Grass, THIN_FOLIAGE, false),
            (0, GeometryCategory::Trees, THIN_FOLIAGE, false),
            (-1, GeometryCategory::Trees, 0, false),
        ] {
            let material = scene.add_material(Material {
                tint:[1.; 3], layer, flags, roughness:0.7, metal:0., scale:1.,
            });
            let mesh = ClusterMesh::build(&[Part { vertices: &leaves.vertices, indices: &leaves.indices, material }]);
            let first = scene.vertices.len();
            let id = scene.add_mesh(&mesh);
            scene.add_classified_instance(id, Affine3A::IDENTITY, category);
            let template = scene.instances.last_mut().unwrap();
            template.flags |= PART_WIND;
            template.sphere[3] *= -1.;
            let before = template.sphere[3];
            let margin = prepare(&mut scene);
            assert_eq!(margin > 0., animated);
            let start = scene.meshes[id].first_cluster as usize;
            for (c, original) in scene.clusters[start..].iter().zip(&mesh.clusters) {
                let active = animated && c.own_error == 0.;
                assert_eq!(c.order & LIVE_BLADE_CLUSTER != 0, active);
                assert_eq!(c.cull[3] > original.cull[3], active);
            }
            assert_eq!(scene.instances.last().unwrap().sphere[3] < before, animated);
            assert_eq!(scene.vertices[first].uv[0] >= 8., animated);
            scene.instances.clear();
        }
    }
}
