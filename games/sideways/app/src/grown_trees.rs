//! Sideways' bounded forest: one shared cluster hierarchy per species for both
//! native road placements and the background. The renderer selects the cut.
use crate::plant_species::TREE_IDS;
use glam::Vec3;
use render::{
    Scene,
    cluster::{ClusterMesh, Part, Vertex},
    scene::{ALPHA_TEST, BARK_LAYER, Material, THIN_FOLIAGE, TWO_SIDED},
    woodland_tree::{Mesh, Source, SprayAtlas, Tier},
};
use serde_json::{Value, json};

const ROADSIDE_TRIANGLES: usize = 1536;
const MID_TRIANGLES: usize = 720;
const ATLAS_PIXELS: u32 = 256;
// At the two-pixel rally LOD setting, keep open sprays until a tree is
// about 220 pixels tall. Split views and different FOVs use their own cut.
const SPRAY_HANDOFF: f32 = 0.009;
const DISTANT_TRIANGLES: usize = 96;

fn vertices(mesh: &Mesh) -> Vec<Vertex> {
    mesh.positions
        .iter()
        .zip(&mesh.normals)
        .enumerate()
        .map(|(i, (&pos, &normal))| Vertex {
            pos,
            normal,
            uv: mesh.uvs.get(i).copied().unwrap_or_default(),
        })
        .collect()
}

fn clusters(tier: &Tier, materials: &[u32; 4]) -> ClusterMesh {
    let wood = vertices(&tier.wood);
    let leaves = vertices(&tier.foliage);
    let mut by_tone: [Vec<u32>; 3] = Default::default();
    for (indices, &tone) in tier
        .foliage
        .indices
        .chunks_exact(3)
        .zip(&tier.foliage.tones)
    {
        by_tone[usize::from(tone)].extend_from_slice(indices);
    }
    let mut parts = vec![Part {
        vertices: &wood,
        indices: &tier.wood.indices,
        material: materials[0],
    }];
    for (indices, &material) in by_tone.iter().zip(&materials[1..]) {
        parts.push(Part {
            vertices: &leaves,
            indices,
            material,
        });
    }
    ClusterMesh::build(&parts)
}

// Whole-crown handoff: a simplified cut through alpha cards could again
// erase the gaps. Keep this bounded source intact until its replacement.
fn spray_clusters(tier: &Tier, wood_material: u32, leaf_material: u32, height: f32) -> ClusterMesh {
    let wood = vertices(&tier.wood);
    let leaves = vertices(&tier.foliage);
    let center = Vec3::Y * (0.5 * height);
    let radius = wood
        .iter()
        .chain(&leaves)
        .map(|v| center.distance_squared(Vec3::from_array(v.pos)))
        .fold(0.0f32, f32::max)
        .sqrt();
    ClusterMesh::build_fixed(
        &[
            Part {
                vertices: &wood,
                indices: &tier.wood.indices,
                material: wood_material,
            },
            Part {
                vertices: &leaves,
                indices: &tier.foliage.indices,
                material: leaf_material,
            },
        ],
        [center.x, center.y, center.z, radius],
    )
}

// Crown support along the axes and diagonals measures where the outermost
// foliage shifts between the two fitted meshes, in tree-local metres.
fn crown_error(near: &Mesh, far: &Mesh) -> f32 {
    let support = |mesh: &Mesh, axis: Vec3| {
        mesh.positions
            .iter()
            .map(|&p| Vec3::from_array(p).dot(axis))
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let mut error = 0.0_f32;
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                if x == 0 && y == 0 && z == 0 {
                    continue;
                }
                let axis = Vec3::new(x as f32, y as f32, z as f32).normalize();
                error = error.max((support(near, axis) - support(far, axis)).abs());
            }
        }
    }
    error.max(0.01)
}

pub fn add_sources(
    scene: &mut Scene,
    tint: [f32; 3],
    mesh_names: &mut Vec<String>,
    close_sprays: bool,
) -> Result<(Vec<usize>, Value), String> {
    let mut ids = Vec::with_capacity(TREE_IDS.len());
    let mut sources = Vec::with_capacity(TREE_IDS.len());
    let mut spray_atlases: Vec<(SprayAtlas, i32)> = Vec::new();
    for id in TREE_IDS {
        let recipe = crate::plant_species::find(id)?.recipe;
        // Match the dimensions of the game's mixed-species forest. Native
        // and background placements apply their existing width and height.
        let age = 14;
        let source = Source::grow(id, recipe.id, age, recipe.height, recipe.trunk_radius)?;
        let middle = source.tier(MID_TRIANGLES)?;
        let far = source.tier(DISTANT_TRIANGLES)?;
        let wood = scene.add_material(Material {
            tint: recipe.wood_colour,
            layer: BARK_LAYER,
            scale: 0.1,
            flags: 0,
            roughness: 0.96,
            metal: 0.0,
        });
        let tones = [0.76, 1.0, 1.20].map(|gain| {
            scene.add_material(Material {
                tint: std::array::from_fn(|i| recipe.foliage_colour[i] * tint[i] * gain),
                layer: -1,
                scale: 1.0,
                flags: THIN_FOLIAGE,
                roughness: 0.92,
                metal: 0.0,
            })
        });
        let materials = [wood, tones[0], tones[1], tones[2]];
        let error = crown_error(&middle.foliage, &far.foliage);
        let mid_triangles = (middle.wood.indices.len() + middle.foliage.indices.len()) / 3;
        let mut mesh = clusters(&middle, &materials).with_coarse(clusters(&far, &materials), error);
        let close_error = recipe.height * SPRAY_HANDOFF;
        if close_sprays {
            // Species that grow the same shape of leaf spray can also share
            // the uploaded mask; their palette and crown geometry stay independent.
            let at = match spray_atlases
                .iter()
                .position(|(atlas, _)| atlas.matches(&source))
            {
                Some(at) => at,
                None => {
                    let atlas = SprayAtlas::bake(id, ATLAS_PIXELS)?;
                    let layer = scene.add_image(&format!("grown {id} sprays"), atlas.image.clone());
                    spray_atlases.push((atlas, layer));
                    spray_atlases.len() - 1
                }
            };
            let (atlas, layer) = &spray_atlases[at];
            let sprays = source.sprays(ROADSIDE_TRIANGLES, atlas)?;
            let leaf_material = scene.add_material(Material {
                tint: std::array::from_fn(|i| recipe.foliage_colour[i] * tint[i]),
                layer: *layer,
                scale: 1.0,
                flags: THIN_FOLIAGE | ALPHA_TEST | TWO_SIDED,
                roughness: 0.92,
                metal: 0.0,
            });
            mesh = spray_clusters(&sprays, wood, leaf_material, recipe.height)
                .with_coarse_hierarchy(mesh, close_error);
        }
        let far_cut = mesh
            .clusters
            .iter()
            .filter(|cluster| cluster.parent_error > 1e30)
            .map(|cluster| cluster.own_error)
            .fold(0.0_f32, f32::max);
        mesh.sort_coarse_first();
        sources.push(json!({"id":id, "botanical_name":source.botanical_name, "growth_model":source.growth_model,
            "seed":recipe.id,"age":age,"height_m":recipe.height,"trunk_radius_m":recipe.trunk_radius,
            "source_triangles":mesh.leaf_triangles(),"mid_triangles":mid_triangles,"distant_triangles":mesh.root_triangles(),
            "spray_cut_error_m":close_sprays.then_some(close_error),
            "crown_support_error_m":error,"distant_cut_error_m":far_cut,"clusters":mesh.clusters.len(),"levels":mesh.levels}));
        ids.push(scene.add_mesh(&mesh));
        mesh_names.push(format!("grown {id}"));
    }
    Ok((
        ids,
        json!({"route":"render::woodland_tree","species":TREE_IDS,"sources":sources,
        "close_sprays":close_sprays,"spray_atlases":spray_atlases.len(),"roadside_triangle_budget":if close_sprays {ROADSIDE_TRIANGLES} else {MID_TRIANGLES},
        "mid_triangle_budget":MID_TRIANGLES,"distant_triangle_budget":DISTANT_TRIANGLES,
        "shared_near_far":true}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grown_forest_shares_one_bounded_opaque_hierarchy_per_species() {
        let mut scene = Scene::default();
        let mut names = Vec::new();
        let (trees, source) = add_sources(&mut scene, [1.0; 3], &mut names, false).unwrap();
        assert_eq!(trees.len(), TREE_IDS.len());
        assert_eq!(names.len(), trees.len());
        assert!(scene.instances.is_empty());
        for (i, tree) in source["sources"].as_array().unwrap().iter().enumerate() {
            assert_eq!(tree["id"], TREE_IDS[i]);
            let near = tree["source_triangles"].as_u64().unwrap();
            let far = tree["distant_triangles"].as_u64().unwrap();
            assert!(far > 0 && far <= DISTANT_TRIANGLES as u64 && far < near);
            assert!(near <= MID_TRIANGLES as u64);
            let crown_error = tree["crown_support_error_m"].as_f64().unwrap();
            let far_cut = tree["distant_cut_error_m"].as_f64().unwrap();
            assert!(far_cut.is_finite() && far_cut >= crown_error && crown_error > 0.0);
            let recipe = crate::plant_species::find(TREE_IDS[i]).unwrap().recipe;
            assert_eq!(tree["height_m"], json!(recipe.height));
            assert_eq!(tree["trunk_radius_m"], json!(recipe.trunk_radius));
        }
    }
    #[test]
    fn close_crowns_sample_open_sprays_only_at_the_finest_cut() {
        let mut scene = Scene::default();
        let mut names = Vec::new();
        let (ids, source) = add_sources(&mut scene, [1.0; 3], &mut names, true).unwrap();
        assert_eq!(
            scene.textures.len(),
            3,
            "two needle tufts and one shared broadleaf spray"
        );
        for (mesh, stats) in ids
            .iter()
            .map(|&i| &scene.meshes[i])
            .zip(source["sources"].as_array().unwrap())
        {
            let first = mesh.first_cluster as usize;
            let cs = &scene.clusters[first..first + mesh.cluster_count as usize];
            let sprayed: Vec<_> = cs
                .iter()
                .filter(|c| scene.materials[c.material as usize].flags & ALPHA_TEST != 0)
                .collect();
            assert!(!sprayed.is_empty());
            let cut = stats["spray_cut_error_m"].as_f64().unwrap() as f32;
            for c in &sprayed {
                assert_eq!(c.own_error, 0.0);
                assert!((c.parent_error - cut).abs() < 1e-5);
            }
            let layer = scene.materials[sprayed[0].material as usize].layer;
            assert!(layer >= 0);
            let atlas = &scene.textures[layer as usize].rgba;
            assert!(atlas.pixels().any(|p| p[3] == 0) && atlas.pixels().any(|p| p[3] >= 128));
            let near = stats["source_triangles"].as_u64().unwrap();
            let mid = stats["mid_triangles"].as_u64().unwrap();
            let far = stats["distant_triangles"].as_u64().unwrap();
            assert!(near <= ROADSIDE_TRIANGLES as u64 && mid <= MID_TRIANGLES as u64);
            assert!(far <= DISTANT_TRIANGLES as u64 && far < mid);
        }
    }
}
