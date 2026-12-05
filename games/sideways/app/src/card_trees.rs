//! Sideways' forest: the Warp Vegetation card tier, one shared cluster
//! hierarchy per species for both native road placements and the background.
use super::TREE_IDS;
use glam::Vec3;
use render::{
    Scene,
    cluster::{ClusterMesh, Part, Vertex},
    scene::{ALPHA_TEST, BARK_LAYER, THIN_FOLIAGE, TWO_SIDED},
};
use serde_json::{Value, json};

/// Baked card trees (the Warp Vegetation card tier, as Space Racer and Warp
/// Theft Auto use): each species' own needles and leaves on crossed
/// alpha-tested cards, so crowns and their shadows stay open at every
/// distance. Never the closed crown tiers or voxel proxies.
const CARD_MODELS: [&str; 4] = ["spruce-a", "pine-a", "birch-a", "broadleaf-a"];
/// Standard cards until about 100 px tall at the 2 px LOD setting, then the
/// phone-tier cards of the same tree.
const CARD_HANDOFF: f32 = 0.02;

fn card_tier(
    scene: &mut Scene,
    path: &std::path::Path,
    height: f32,
    tint: [f32; 3],
    wood_colour: [f32; 3],
) -> Result<(Vec<(Vec<Vertex>, Vec<u32>, u32)>, usize), String> {
    let doc = assets::gltf::read(scene, path)?;
    let mut prims: Vec<(Vec<Vertex>, Vec<u32>, u32)> = doc
        .nodes
        .into_iter()
        .flat_map(|n| n.primitives)
        .filter(|p| !p.detached_only && !p.indices.is_empty())
        .map(|p| (p.vertices, p.indices, p.material))
        .collect();
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for v in prims.iter().flat_map(|p| &p.0) {
        lo = lo.min(Vec3::from_array(v.pos));
        hi = hi.max(Vec3::from_array(v.pos));
    }
    if prims.is_empty() || !(hi.y > lo.y) {
        return Err(format!("{}: no tree geometry", path.display()));
    }
    // Base centred on the root, scaled to the species' stage height so the
    // existing per-placement width/height policy applies unchanged.
    let k = height / (hi.y - lo.y);
    let base = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
    for v in prims.iter_mut().flat_map(|p| p.0.iter_mut()) {
        v.pos = ((Vec3::from_array(v.pos) - base) * k).to_array();
    }
    for &m in &doc.materials {
        let m = &mut scene.materials[m as usize];
        m.metal = 0.0;
        m.roughness = if m.flags & ALPHA_TEST != 0 { 0.92 } else { 0.96 };
        if m.flags & ALPHA_TEST == 0 {
            // The baked wood is a flat colour: give it the procedural bark
            // of the grown trees (plates and furrows in object space, no UVs).
            m.tint = wood_colour;
            m.layer = BARK_LAYER;
            m.scale = 0.1;
        } else {
            m.flags |= THIN_FOLIAGE | TWO_SIDED;
            for i in 0..3 {
                m.tint[i] *= tint[i];
            }
        }
    }
    let triangles = prims.iter().map(|p| p.1.len() / 3).sum();
    Ok((prims, triangles))
}

fn fixed(prims: &[(Vec<Vertex>, Vec<u32>, u32)], height: f32) -> ClusterMesh {
    let center = Vec3::Y * (0.5 * height);
    let radius = prims
        .iter()
        .flat_map(|p| &p.0)
        .map(|v| center.distance_squared(Vec3::from_array(v.pos)))
        .fold(0.0f32, f32::max)
        .sqrt();
    let parts: Vec<Part> = prims
        .iter()
        .map(|(vertices, indices, material)| Part { vertices, indices, material: *material })
        .collect();
    ClusterMesh::build_fixed(&parts, [center.x, center.y, center.z, radius])
}

pub fn add_card_sources(
    scene: &mut Scene,
    tint: [f32; 3],
    mesh_names: &mut Vec<String>,
    dir: &std::path::Path,
) -> Result<(Vec<usize>, Value), String> {
    let mut ids = Vec::with_capacity(TREE_IDS.len());
    let mut sources = Vec::with_capacity(TREE_IDS.len());
    for (id, model) in TREE_IDS.into_iter().zip(CARD_MODELS) {
        let recipe = crate::plant_species::find(id)?.recipe;
        let (near, near_tris) = card_tier(scene, &dir.join(format!("{model}.glb")), recipe.height, tint, recipe.wood_colour)?;
        let (far, far_tris) = card_tier(scene, &dir.join(format!("{model}-low.glb")), recipe.height, tint, recipe.wood_colour)?;
        let handoff = recipe.height * CARD_HANDOFF;
        let mut mesh = fixed(&near, recipe.height).with_coarse(fixed(&far, recipe.height), handoff);
        mesh.sort_coarse_first();
        sources.push(json!({"id":id,"model":model,"height_m":recipe.height,"near_triangles":near_tris,
            "distant_triangles":far_tris,"handoff_error_m":handoff,"clusters":mesh.clusters.len()}));
        ids.push(scene.add_mesh(&mesh));
        mesh_names.push(format!("card {id}"));
    }
    Ok((ids, json!({"route":"baked Warp Vegetation cards (assets/trees/cards)","species":TREE_IDS,
        "sources":sources,"shared_near_far":true})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_forest_uses_open_cards_at_every_distance() {
        let mut scene = Scene::default();
        let mut names = Vec::new();
        let dir = sideways::game_assets::root().join("assets/trees/cards");
        let (ids, source) = add_card_sources(&mut scene, [1.0; 3], &mut names, &dir).unwrap();
        assert_eq!(ids.len(), TREE_IDS.len());
        for (&mesh, stats) in ids.iter().zip(source["sources"].as_array().unwrap()) {
            let mesh = &scene.meshes[mesh];
            let first = mesh.first_cluster as usize;
            let cs = &scene.clusters[first..first + mesh.cluster_count as usize];
            // Every cut, near and far, keeps alpha-tested cards: no closed crowns.
            for coarse in [false, true] {
                assert!(cs.iter().filter(|c| (c.parent_error > 1e30) == coarse)
                    .any(|c| scene.materials[c.material as usize].flags & ALPHA_TEST != 0));
            }
            assert!(stats["distant_triangles"].as_u64().unwrap() < stats["near_triangles"].as_u64().unwrap());
            assert!(cs.iter().any(|c| scene.materials[c.material as usize].layer == BARK_LAYER), "trunks wear bark");
        }
    }
}
