//! Local blade pivots for full-detail virtual sprays on articulated trees.
//! Prepare after clustering, before page packing. The cook, simplification,
//! optical voxels and authored source data keep their original UVs.
use crate::{Scene, cluster::Vertex, scene::{GeometryCategory, PART_WIND, THIN_FOLIAGE}};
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

fn prepare_mesh(scene: &mut Scene, first: u32, count: u32) -> f32 {
    let clusters = &mut scene.clusters[first as usize..(first + count) as usize];
    let material = scene.materials[clusters[0].material as usize];
    if material.layer != -1 || material.flags & THIN_FOLIAGE == 0 { return 0.; }
    // A cooked primitive is a single mesh part. Its finest vertices are
    // contiguous in authoring order, even after sorting the cluster table.
    let mut lo = usize::MAX;
    let mut hi = 0;
    for c in clusters.iter().filter(|c| c.own_error == 0.) {
        for &tri in &scene.tris[c.first_tri as usize..(c.first_tri + c.tri_count) as usize] {
            for shift in [0, 8, 16] {
                let v = scene.cluster_verts[(c.first_vert + ((tri >> shift) & 255)) as usize] as usize;
                lo = lo.min(v);
                hi = hi.max(v + 1);
            }
        }
    }
    if hi <= lo { return 0.; }
    let pad = prepare_vertices(&mut scene.vertices[lo..hi]);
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
        assert!(uv.iter().all(|v| (8.0..16.0).contains(v)));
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
