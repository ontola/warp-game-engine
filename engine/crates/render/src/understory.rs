//! Small plants for instancing on shared terrain. Meshes include root
//! sway in dynamic slots. Callers choose placement and seasonal changes.
use crate::{
    Scene,
    cluster::{ClusterMesh, Vertex},
    plant_mesh_lod::PlantCards,
    plant_recipe::{self, BuildOptions, WoodyRecipe},
    primitives::Primitive,
    scene::{BARK_LAYER, Material, THIN_FOLIAGE, TWO_SIDED},
};
use glam::Vec3;

/// Two meshes with the same root and branching structure.
pub struct ShrubMeshes {
    pub leafy: usize,
    pub wood: usize,
}

/// Bake the recipe's sprays once into a small shared atlas and retain the
/// solid stems. The wood-only mesh also keeps the tiny twigs from the atlas.
pub fn add_shrub(
    scene: &mut Scene,
    recipe: &WoodyRecipe,
    options: BuildOptions,
) -> Result<ShrubMeshes, String> {
    let plant = plant_recipe::build(recipe, options, plant_recipe::recipe_limits())?;
    let name = format!("shrub-{}-{}", recipe.id, options.seed);
    let cards = PlantCards::cook_with_atlas(&plant, 0.02, 256)?;
    let layer = scene.add_atlas(&name, cards.atlas.clone(), cards.columns);
    let materials = cards
        .materials(layer)
        .into_iter()
        .map(|mut m| {
            if m.layer == -1 && m.flags == 0 {
                m.layer = BARK_LAYER;
                m.scale = 0.018;
            }
            scene.add_material(m)
        })
        .collect::<Vec<_>>();
    let mut mesh = cards.mesh_with_materials(&materials);
    let leafy = scene.add_mesh(&mesh);
    scene.register_tree_wind(leafy);
    mesh.clusters
        .retain(|c| scene.materials[c.material as usize].flags & THIN_FOLIAGE == 0);
    let wood = scene.add_mesh(&mesh);
    scene.tree_wind_meshes.push(wood);
    Ok(ShrubMeshes { leafy, wood })
}

/// Add a patch of seven flowers, sized for [`crate::placement::flower_rule`].
/// Each stem carries two leaves and a cup of six petals in linear RGB.
pub fn add_flower_patch(scene: &mut Scene, colour: [f32; 3]) -> usize {
    fn quad(p: &mut Primitive, points: [Vec3; 4]) {
        let i = p.vertices.len() as u32;
        let normal = (points[1] - points[0])
            .cross(points[3] - points[0])
            .normalize_or(Vec3::Y)
            .to_array();
        p.vertices.extend(points.map(|v| Vertex {
            pos: v.to_array(),
            normal,
            uv: [0.; 2],
        }));
        p.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    let [mut green, mut petals, mut pollen] = [[0.10, 0.22, 0.035], colour, [0.83, 0.42, 0.025]]
        .map(|tint| {
            let material = scene.add_material(Material {
                tint,
                flags: TWO_SIDED | THIN_FOLIAGE,
                layer: -1,
                roughness: 0.87,
                scale: 1.,
                metal: 0.,
            });
            Primitive {
                material,
                ..Default::default()
            }
        });
    let radial = |a: f32| Vec3::new(a.cos(), 0., a.sin());
    for i in 0..7 {
        let outward = radial(2.4 * i as f32);
        let root = outward * (0.055 * (i as f32).sqrt());
        let tip = root + outward * 0.045 + Vec3::Y * (0.69 + 0.05 * ((i * 3) % 7) as f32);
        let foot = root - Vec3::Y * 0.36;
        for v in [Vec3::X, Vec3::Z] {
            let w = v * 0.0016;
            quad(&mut green, [foot - w, foot + w, tip + w, tip - w]);
        }
        for sign in [-1., 1.] {
            let base = root.lerp(tip, 0.38 + sign * 0.12);
            let dir = outward * (0.065 * sign) + Vec3::Y * 0.12;
            let w = outward.cross(Vec3::Y) * 0.012;
            quad(
                &mut green,
                [
                    base,
                    base + dir * 0.55 + w,
                    base + dir,
                    base + dir * 0.55 - w,
                ],
            );
        }
        for k in 0..6 {
            let r = radial(k as f32 * std::f32::consts::FRAC_PI_3 + i as f32);
            let w = Vec3::Y.cross(r) * 0.010;
            let end = tip + r * 0.024 + Vec3::Y * 0.022;
            quad(
                &mut petals,
                [tip, tip.lerp(end, 0.64) - w, end, tip.lerp(end, 0.64) + w],
            );
        }
        let c = tip + Vec3::Y * 0.009;
        quad(
            &mut pollen,
            [
                c - Vec3::X * 0.009,
                c + Vec3::Z * 0.009,
                c + Vec3::X * 0.009,
                c - Vec3::Z * 0.009,
            ],
        );
    }
    let mesh = scene.add_mesh(&ClusterMesh::build_fixed(
        &[green.part(), petals.part(), pollen.part()],
        [0., 0.32, 0., 0.75],
    ));
    scene.tree_wind_meshes.push(mesh);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plant_species, scene::ALPHA_TEST};

    #[test]
    fn shrub_shares_its_root_and_retains_wood_when_bare() {
        for name in ["juniper", "shrub"] {
            let mut scene = Scene::default();
            let recipe = plant_species::named(name).unwrap();
            let shrubs = add_shrub(&mut scene, &recipe, BuildOptions::new(37)).unwrap();
            let materials = |mesh: usize| {
                let m = &scene.meshes[mesh];
                let start = m.first_cluster as usize;
                scene.clusters[start..start + m.cluster_count as usize]
                    .iter()
                    .map(|c| scene.materials[c.material as usize])
                    .collect::<Vec<_>>()
            };
            let summer = materials(shrubs.leafy);
            let wood = materials(shrubs.wood);
            assert!(
                summer
                    .iter()
                    .any(|m| m.flags & THIN_FOLIAGE != 0 && m.flags & ALPHA_TEST != 0)
            );
            assert!(wood.iter().all(|m| m.flags & THIN_FOLIAGE == 0));
            assert!(wood.iter().any(|m| m.layer == BARK_LAYER));
            assert_eq!(
                scene.meshes[shrubs.leafy].sphere,
                scene.meshes[shrubs.wood].sphere
            );
            assert_eq!(scene.textures.len(), 1);
            assert!(
                [shrubs.leafy, shrubs.wood]
                    .iter()
                    .all(|m| scene.tree_wind_meshes.contains(m))
            );
            assert!(scene.part_wind.is_empty());
        }
    }

    #[test]
    fn flowers_are_bounded_geometry_with_no_textures() {
        let mut scene = Scene::default();
        let tint = [0.78, 0.61, 0.04];
        let mesh = add_flower_patch(&mut scene, tint);
        let [x, y, z, r] = scene.meshes[mesh].sphere;
        assert!(scene.tree_wind_meshes.contains(&mesh));
        assert!(scene.textures.is_empty());
        assert!(scene.materials.iter().any(|m| m.tint == tint));
        assert!(scene.vertices.iter().any(|v| v.pos[1] < 0.));
        assert!(scene.vertices.iter().any(|v| v.pos[1] > 0.75));
        for v in &scene.vertices {
            assert!(Vec3::from(v.pos).distance(Vec3::new(x, y, z)) <= r);
            assert!(Vec3::from(v.normal).is_normalized());
        }
    }
}
