//! Standalone trees baked by engine/tools/woodland.py. Each file holds
//! two individuals per light environment, from sheltered to open.
use crate::gltf::{self, Primitive};
use render::Scene;
use std::path::Path;

pub const VARIANTS: usize = 6;

/// Stable across detail changes, cameras and thinning. Dither the transitions
/// between light environments so clearings don't acquire hard borders.
pub fn variant(x: f32, z: f32, exposure: f32) -> usize {
    let mut h = x.to_bits().wrapping_mul(0x9e37_79b9) ^ z.to_bits().rotate_left(15);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    let jitter = ((h >> 8) as f32 / 16_777_216.0 - 0.5) * 0.30;
    let zone = ((exposure + jitter) * 3.0).clamp(0.0, 2.0) as usize;
    2 * zone + (h as usize & 1)
}

/// Read the palette once. glTF traversal order can differ between files, so
/// match the standard and phone versions by the stored specimen number.
pub fn read(scene: &mut Scene, path: &Path) -> Result<Vec<Vec<Primitive>>, String> {
    let mut nodes = gltf::read(scene, path)?.nodes;
    nodes.sort_by(|a, b| a.name.cmp(&b.name));
    if nodes.len() != VARIANTS || nodes.iter().enumerate().any(|(i, n)| {
        n.name.as_deref() != Some(format!("form-{i}").as_str()) || n.primitives.is_empty()
    }) {
        return Err(format!("{}: expected {VARIANTS} numbered woodland forms", path.display()));
    }
    Ok(nodes.into_iter().map(|n| n.primitives).collect())
}

/// Bake a single atlas for the whole family. The game supplies its scaled
/// and tinted specimens. Only Warp Vegetation builds the distant cut.
pub fn terminal_lods(scene: &mut Scene, forms: &[Vec<Primitive>],
                     mode: Option<render::tree_impostor::Mode>) -> Vec<Option<render::cluster::ClusterMesh>> {
    mode.and_then(|mode| {
        let trees: Vec<_> = forms.iter().map(|form| tree_parts(form)).collect();
        render::tree_impostor::bake(scene, &trees, mode)
    }).map(|lods| lods.into_iter().map(Some).collect())
      .unwrap_or_else(|| (0..forms.len()).map(|_| None).collect())
}

fn tree_parts(form: &[Primitive]) -> Vec<render::cluster::Part<'_>> {
    form.iter().filter(|p| !p.detached_only).map(|p| render::cluster::Part {
        vertices: &p.vertices, indices: &p.indices, material: p.material
    }).collect()
}

pub(crate) fn stand_lod(scene: &mut Scene, doc: &gltf::Document, mesh: render::cluster::ClusterMesh,
                       mode: render::tree_impostor::Mode) -> render::cluster::ClusterMesh {
    use render::tree_impostor::{attach, bake, is_tree};
    let mut trees = Vec::new();
    let mut other = std::collections::HashSet::new();
    for node in &doc.nodes {
        let parts = tree_parts(&node.primitives);
        if is_tree(scene, &parts) { trees.push(parts); }
        else { other.extend(parts.iter().map(|p| p.material)); }
    }
    // Clusters are addressed by material, not by node. Don't replace
    // mixed material runs if an unrelated prop shares the same material.
    if trees.iter().flatten().any(|p| other.contains(&p.material)) { return mesh; }
    let Some(far) = bake(scene, &trees, mode) else { return mesh };
    attach(mesh, &far, |m| !other.contains(&m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn city_trees_share_branch_joints() {
        use render::scene::{ALPHA_TEST, BARK_LAYER, THIN_FOLIAGE};
        use std::collections::BTreeSet;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto/assets/plants");
        let mut scene = Scene::default();
        for file in ["street-tree.glb", "forest-stand.glb"] {
            // Use the same combined model and registration as the Luau runtime.
            let mesh = gltf::load(&mut scene, &dir.join(file)).unwrap().mesh;
            let start = scene.tree_rig.len();
            scene.register_tree_wind(mesh);
            assert!(scene.tree_wind_meshes.contains(&mesh), "{file}");
            let bound = scene.tree_wind_bounds[mesh];
            assert!(bound.is_finite() && bound > 0., "{file} has no branch travel bound");
            let mesh = &scene.meshes[mesh];
            let first = mesh.first_cluster as usize;
            let mut wood = BTreeSet::new();
            let mut leaves = BTreeSet::new();
            for c in &scene.clusters[first..first + mesh.cluster_count as usize] {
                if c.own_error != 0. { continue; }
                let material = &scene.materials[c.material as usize];
                let mask = ALPHA_TEST | THIN_FOLIAGE;
                for tri in 0..c.tri_count {
                    let joint = scene.tree_branch_id(c, tri);
                    if joint == 0 { continue; }
                    if material.layer == BARK_LAYER {
                        wood.insert(joint);
                    } else {
                        assert_eq!(material.flags & mask, mask, "{file} moved non-tree geometry");
                        leaves.insert(joint);
                    }
                }
            }
            assert!(leaves.len() > 1, "{file} moves the entire crown on one joint");
            // Both the card and every supporting joint must follow real wood.
            for mut joint in leaves {
                let mut path = BTreeSet::new();
                while joint != 0 {
                    assert!(path.insert(joint), "{file} has a cycle at joint {joint}");
                    assert!(wood.contains(&joint), "{file} leaf joint {joint} has no supporting wood");
                    let at = joint as usize - 1;
                    assert!(at >= start, "{file} points into another tree's rig");
                    let pivot = scene.tree_rig[at].map(f32::from_bits);
                    let [reach, angle, parent, heading] = scene.tree_rig[at + 1];
                    assert!(pivot.iter().all(|v| v.is_finite()));
                    assert!(f32::from_bits(heading).is_finite());
                    for v in [reach, angle].map(f32::from_bits) {
                        assert!(v.is_finite() && v > 0., "{file} cannot move joint {joint}");
                    }
                    joint = parent;
                }
            }
        }
    }

    #[test]
    fn exposure_selects_a_pair_and_never_switches_a_root_between_individuals() {
        for i in -64..64 {
            let at = |e| variant(i as f32, 1.25, e);
            assert!(at(0.0) < 2);
            assert!((2..4).contains(&at(0.5)));
            assert!((4..6).contains(&at(1.0)));
            assert_eq!(at(0.0) % 2, at(1.0) % 2);
        }
    }
}
