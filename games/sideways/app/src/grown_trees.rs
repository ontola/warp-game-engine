//! Sideways' bounded forest: shared cluster hierarchies for grown specimens for both
//! native road placements and the background. The renderer selects the cut.
use crate::plant_species::{SPECIMENS_PER_SPECIES, TREE_IDS, specimen_seed};
use glam::Vec3;
use render::{
    Scene,
    cluster::{ClusterMesh, Part, Vertex},
    plant_growth_assembly::Look,
    plant_recipe::WoodyRecipe,
    scene::{
        ALPHA_TEST, BARK_LAYER, CROWN_NORMAL_SCALE, FISSURED_BARK_LAYER, Material,
        PAPER_BARK_LAYER, THIN_FOLIAGE, TWO_SIDED,
    },
    woodland_tree::{BoughAtlas, Mesh, Source, Tier},
};
use serde_json::{Value, json};

const ROADSIDE_TRIANGLES: usize = 1536;
const MID_TRIANGLES: usize = 720;
const ATLAS_PIXELS: u32 = 512;
// At the two-pixel rally setting the detailed boughs take over at about
// 220 pixels of tree height. The open middle canopy lasts to about 65.
const SPRAY_HANDOFF: f32 = 0.009;
const BOUGH_HANDOFF: f32 = 0.031;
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

struct SpeciesMaterials {
    opaque: [u32; 4],
    bough: Option<(BoughAtlas, u32)>,
}

fn species_materials(
    scene: &mut Scene,
    id: &str,
    recipe: &WoodyRecipe,
    source: &Source,
    stage_tint: [f32; 3],
    realistic: bool,
) -> Result<SpeciesMaterials, String> {
    let (leaves, bark, layer) = match (realistic, id) {
        (true, "spruce") => {
            let look = Look::norway_spruce();
            (look.needles, look.wood, FISSURED_BARK_LAYER)
        }
        (true, "pine") => {
            let look = Look::jeffrey_pine();
            (look.needles, look.wood, BARK_LAYER)
        }
        (true, "birch") => (recipe.foliage_colour, recipe.wood_colour, PAPER_BARK_LAYER),
        (true, _) => (
            recipe.foliage_colour.map(|v| v * 0.84),
            recipe.wood_colour,
            FISSURED_BARK_LAYER,
        ),
        (false, _) => (recipe.foliage_colour, recipe.wood_colour, BARK_LAYER),
    };
    let wood = scene.add_material(Material {
        tint: bark,
        layer,
        scale: 0.1,
        flags: 0,
        roughness: 0.96,
        metal: 0.0,
    });
    let tint: [f32; 3] = std::array::from_fn(|i| leaves[i] * stage_tint[i]);
    let make_leaf = |gain, layer, flags| Material {
        tint: tint.map(|v| v * gain),
        layer,
        scale: 1.0,
        flags,
        roughness: 0.92,
        metal: 0.0,
    };
    let tones = [0.76, 1.0, 1.20].map(|g| scene.add_material(make_leaf(g, -1, THIN_FOLIAGE)));
    let bough = if realistic {
        let atlas = BoughAtlas::bake(source, ATLAS_PIXELS)?;
        let layer = scene.add_image(&format!("grown {id} boughs"), atlas.image.clone());
        let leaf = scene.add_material(Material {
            scale: CROWN_NORMAL_SCALE,
            ..make_leaf(1.0, layer, THIN_FOLIAGE | ALPHA_TEST | TWO_SIDED)
        });
        Some((atlas, leaf))
    } else {
        None
    };
    Ok(SpeciesMaterials {
        opaque: [wood, tones[0], tones[1], tones[2]],
        bough,
    })
}

pub fn add_sources(
    scene: &mut Scene,
    tint: [f32; 3],
    mesh_names: &mut Vec<String>,
    close_sprays: bool,
) -> Result<(Vec<usize>, Value), String> {
    let variants = if close_sprays {
        SPECIMENS_PER_SPECIES
    } else {
        1
    };
    let mut ids = Vec::with_capacity(TREE_IDS.len() * variants);
    let mut sources = Vec::with_capacity(ids.capacity());
    let mut shared = Vec::with_capacity(TREE_IDS.len());
    for variant in 0..variants {
        for (species, id) in TREE_IDS.into_iter().enumerate() {
            let recipe = crate::plant_species::find(id)?.recipe;
            let age = 14;
            let seed = specimen_seed(recipe.id, variant);
            let source = Source::grow(id, seed, age, recipe.height, recipe.trunk_radius)?;
            if variant == 0 {
                shared.push(species_materials(
                    scene,
                    id,
                    &recipe,
                    &source,
                    tint,
                    close_sprays,
                )?);
            }
            let materials = &shared[species];
            let middle = source.tier(MID_TRIANGLES)?;
            let far = source.tier(DISTANT_TRIANGLES)?;
            let error = crown_error(&middle.foliage, &far.foliage);
            let mut mid_triangles = (middle.wood.indices.len() + middle.foliage.indices.len()) / 3;
            let mut mesh = clusters(&middle, &materials.opaque)
                .with_coarse(clusters(&far, &materials.opaque), error);
            let close_error = recipe.height * SPRAY_HANDOFF;
            let bough_error = recipe.height * BOUGH_HANDOFF;
            if let Some((atlas, leaf)) = &materials.bough {
                let bough_mesh = |budget| -> Result<ClusterMesh, String> {
                    let tier = source.boughs(budget, atlas)?;
                    Ok(spray_clusters(
                        &tier,
                        materials.opaque[0],
                        *leaf,
                        recipe.height,
                    ))
                };
                let open_middle = bough_mesh(MID_TRIANGLES)?;
                mid_triangles = open_middle.leaf_triangles();
                mesh = open_middle.with_coarse_hierarchy(mesh, bough_error);
                mesh = bough_mesh(ROADSIDE_TRIANGLES)?.with_coarse_hierarchy(mesh, close_error);
            }
            let far_cut = mesh
                .clusters
                .iter()
                .filter(|c| c.parent_error > 1e30)
                .map(|c| c.own_error)
                .fold(0.0_f32, f32::max);
            mesh.sort_coarse_first();
            sources.push(json!({"id":id, "botanical_name":source.botanical_name, "growth_model":source.growth_model,
                "seed":seed,"variant":variant,"age":age,"height_m":recipe.height,"trunk_radius_m":recipe.trunk_radius,
                "source_triangles":mesh.leaf_triangles(),"mid_triangles":mid_triangles,"distant_triangles":mesh.root_triangles(),
                "spray_cut_error_m":close_sprays.then_some(close_error),"bough_cut_error_m":close_sprays.then_some(bough_error),
                "crown_support_error_m":error,"distant_cut_error_m":far_cut,"clusters":mesh.clusters.len(),"levels":mesh.levels}));
            ids.push(scene.add_mesh(&mesh));
            mesh_names.push(if variant == 0 {
                format!("grown {id}")
            } else {
                format!("grown {id} {}", variant + 1)
            });
        }
    }
    Ok((
        ids,
        json!({"route":"render::woodland_tree","species":TREE_IDS,"sources":sources,
        "close_sprays":close_sprays,"spray_atlases":shared.iter().filter(|m|m.bough.is_some()).count(),
        "roadside_triangle_budget":if close_sprays {ROADSIDE_TRIANGLES} else {MID_TRIANGLES},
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
    fn realistic_forest_keeps_open_boughs_through_middle_and_shares_species_materials() {
        let mut scene = Scene::default();
        let mut names = Vec::new();
        let (ids, source) = add_sources(&mut scene, [1.0; 3], &mut names, true).unwrap();
        assert_eq!(ids.len(), TREE_IDS.len() * SPECIMENS_PER_SPECIES);
        assert_eq!(scene.textures.len(), TREE_IDS.len());
        assert_eq!(scene.materials.len(), TREE_IDS.len() * 5);
        let stats = source["sources"].as_array().unwrap();
        let mut layers = Vec::new();
        for (i, (&id, stats)) in ids.iter().zip(stats).enumerate() {
            let mesh = &scene.meshes[id];
            assert_eq!(stats["id"], TREE_IDS[i % TREE_IDS.len()]);
            let first = mesh.first_cluster as usize;
            let cs = &scene.clusters[first..first + mesh.cluster_count as usize];
            let alpha: Vec<_> = cs
                .iter()
                .filter(|c| scene.materials[c.material as usize].flags & ALPHA_TEST != 0)
                .collect();
            let layer = scene.materials[alpha[0].material as usize].layer;
            assert_eq!(
                scene.materials[alpha[0].material as usize].scale,
                CROWN_NORMAL_SCALE
            );
            assert!(
                alpha
                    .iter()
                    .all(|c| scene.materials[c.material as usize].layer == layer)
            );
            let close = stats["spray_cut_error_m"].as_f64().unwrap() as f32;
            let middle = stats["bough_cut_error_m"].as_f64().unwrap() as f32;
            assert!(
                alpha
                    .iter()
                    .any(|c| c.own_error == 0.0 && (c.parent_error - close).abs() < 1e-5)
            );
            assert!(
                alpha.iter().any(|c| (c.own_error - close).abs() < 1e-5
                    && (c.parent_error - middle).abs() < 1e-5)
            );
            assert!(alpha.iter().all(|c| c.parent_error <= middle + 1e-5));
            if i < TREE_IDS.len() {
                assert!(!layers.contains(&layer));
                layers.push(layer);
                let atlas = &scene.textures[layer as usize].rgba;
                assert_eq!(atlas.dimensions(), (ATLAS_PIXELS, ATLAS_PIXELS));
                assert!(atlas.pixels().any(|p| p[3] == 0) && atlas.pixels().any(|p| p[3] >= 128));
            } else {
                assert_eq!(layers[i % TREE_IDS.len()], layer);
                assert_ne!(stats["seed"], source["sources"][i % TREE_IDS.len()]["seed"]);
            }
            let near = stats["source_triangles"].as_u64().unwrap();
            let mid = stats["mid_triangles"].as_u64().unwrap();
            let far = stats["distant_triangles"].as_u64().unwrap();
            assert!(near <= ROADSIDE_TRIANGLES as u64 && mid <= MID_TRIANGLES as u64);
            assert!(far <= DISTANT_TRIANGLES as u64 && far < mid);
        }
    }
}
