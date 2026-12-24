//! Sideways' forest: the Warp Vegetation card tier, one shared cluster
//! hierarchy per grown specimen for both native road placements and the background.
use assets::woodland;
use sideways::stage::Stage;
use glam::Vec3;
use render::{
    Scene,
    cluster::{ClusterMesh, Part},
    scene::THIN_FOLIAGE,
};
use serde_json::{Value, json};

/// The four card species, each followed by its alternatives in the mesh table.
pub const TREE_IDS: [&str; 4] = ["spruce", "pine", "birch", "broadleaf"];

pub(crate) fn mix(mut v:u64)->u64 {
    v=(v^(v>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    v=(v^(v>>27)).wrapping_mul(0x94d049bb133111eb);
    v^(v>>31)
}
pub fn root_rank(root:[f32;3])->f64 {
    let key=(root[0].to_bits() as u64)^((root[2].to_bits() as u64)<<32)^0x7e55_1a8d_0ea4_6c39;
    (mix(key)>>11) as f64 / 9_007_199_254_740_992.0
}
/// Smooth value noise in 0..1 over world XZ, cell `GROVE_M` metres.
const GROVE_M:f64=55.0;
pub fn grove_noise(root:[f32;3])->f64 {
    let (x,z)=(f64::from(root[0])/GROVE_M,f64::from(root[2])/GROVE_M);
    let (ix,iz)=(x.floor(),z.floor());let (fx,fz)=(x-ix,z-iz);
    let corner=|dx:f64,dz:f64|{let k=((ix+dx) as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)^((iz+dz) as i64 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)^0x51ed_2701;
        (mix(k)>>11) as f64/9_007_199_254_740_992.0};
    let s=|t:f64|t*t*(3.0-2.0*t);let (u,v)=(s(fx),s(fz));
    let a=corner(0.0,0.0)+(corner(1.0,0.0)-corner(0.0,0.0))*u;
    let b=corner(0.0,1.0)+(corner(1.0,1.0)-corner(0.0,1.0))*u;
    a+(b-a)*v
}
/// Local keep share: clearings where the noise is low, full groves where
/// it is high; averages close to `density` over a stage.
pub fn keep_share(density:f64,root:[f32;3])->f64 {
    let n=grove_noise(root);
    (density*(0.15+1.7*n)).clamp(0.0,1.0)
}

/// The tree count Sideways ships with (data/render-baseline.toml [trees]
/// density, Joep's F10 value); the browser build uses it directly.
pub const DEFAULT_DENSITY: f32 = 0.85;

/// Whether a tree at `root` stays at this tree count (native F10 and the
/// browser build share it): clearings and groves, not even thinning.
pub fn kept(density: f32, root: [f32; 3]) -> bool {
    density >= 1.0 || root_rank(root) < keep_share(f64::from(density), root)
}

pub(crate) fn root_key(seed: u64, x: f32, z: f32) -> u64 {
    mix(seed ^ u64::from(x.to_bits()).rotate_left(17) ^ u64::from(z.to_bits()).rotate_left(41))
}

/// A dominant species per 40 m grove, with a stable minority of companions.
/// This consumes no simulation RNG and has no camera/season/growth input.
pub fn tree_index(seed: u64, x: f32, z: f32) -> usize {
    let gx = (x / 40.0).floor() as i32;
    let gz = (z / 40.0).floor() as i32;
    let grove = mix(seed ^ u64::from(gx as u32) ^ (u64::from(gz as u32) << 32));
    let local = root_key(seed ^ 0xa034_b2ad_71a6_f951, x, z);
    let identity = if local % 5 == 0 { local >> 8 } else { grove };
    identity as usize % TREE_IDS.len()
}

pub fn stage_index(stage: &Stage, x: f32, z: f32) -> usize {
    tree_index(
        stage.noise_seed as u64 ^ stage.vegetation.seed.rotate_left(23),
        x,
        z,
    )
}

pub const CARD_MESHES: usize = TREE_IDS.len() * woodland::VARIANTS;

/// Use the same clearings as tree thinning. Avoid dependence on the live
/// density slider so changing the count never swaps a standing tree.
pub fn card_index(species: usize, x: f32, z: f32) -> usize {
    let exposure = 1.0 - grove_noise([x, 0.0, z]) as f32;
    species * woodland::VARIANTS + woodland::variant(x, z, exposure)
}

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
) -> Result<Vec<Vec<assets::gltf::Primitive>>, String> {
    let first = scene.materials.len();
    let mut forms = woodland::read(scene, path)?;
    if forms.len() != woodland::VARIANTS {
        return Err(format!("{}: expected {} tree forms, got {}", path.display(), woodland::VARIANTS, forms.len()));
    }
    for prims in &mut forms {
        // Scale each asymmetric crown from the baked root, including the
        // phone tier whose bounds can extend further below the soil.
        let top = prims.iter().flat_map(|p| &p.vertices).map(|v| v.pos[1]).fold(0.0, f32::max);
        if !top.is_finite() || top <= 0.0 {
            return Err(format!("{}: no tree geometry above the root", path.display()));
        }
        let scale = height / top;
        for v in prims.iter_mut().flat_map(|p| &mut p.vertices) {
            v.pos = v.pos.map(|x| x * scale);
        }
    }
    // Forms share a palette. Apply the stage tint once per leaf material.
    for m in &mut scene.materials[first..] {
        if m.flags & THIN_FOLIAGE != 0 {
            for (channel, factor) in m.tint.iter_mut().zip(tint) {
                *channel *= factor;
            }
        }
    }
    Ok(forms)
}

fn fixed(prims: &[assets::gltf::Primitive], height: f32) -> ClusterMesh {
    let center = Vec3::Y * (0.5 * height);
    let radius = prims
        .iter()
        .flat_map(|p| &p.vertices)
        .map(|v| center.distance_squared(Vec3::from_array(v.pos)))
        .fold(0.0f32, f32::max)
        .sqrt();
    let parts: Vec<Part> = prims
        .iter()
        .map(|p| Part { vertices: &p.vertices, indices: &p.indices, material: p.material })
        .collect();
    ClusterMesh::build_fixed(&parts, [center.x, center.y, center.z, radius])
}

type Tier = Vec<Vec<assets::gltf::Primitive>>;

/// The near and far cards of one species and its last strips, or their heavy
/// steps from `render::precook` where [`species_ahead`] ran.
fn species(scene: &mut Scene, id: &str, model: &str, tint: [f32; 3], dir: &std::path::Path) -> Result<(Tier, Tier, Vec<Option<ClusterMesh>>), String> {
    let height = crate::plant_species::find(id)?.recipe.height;
    render::precook::scope(&format!("sideways/trees/{model}"), || {
        let near = card_tier(scene, &dir.join(format!("{model}.glb")), height, tint)?;
        let far = card_tier(scene, &dir.join(format!("{model}-low.glb")), height, tint)?;
        let terminals = woodland::terminal_lods(scene, &far, app::graphics::tree_impostors());
        Ok((near, far, terminals))
    })
}

/// Inside `render::precook::record`: the work of species `k` in
/// [`add_card_sources`].
#[allow(dead_code)] // The browser build's.
pub fn species_ahead(k: usize, dir: &std::path::Path) -> Result<(), String> {
    species(&mut Scene::default(), TREE_IDS[k], CARD_MODELS[k], [1.0; 3], dir).map(|_| ())
}

/// The files of species `k`.
#[allow(dead_code)]
pub fn species_files(k: usize, dir: &std::path::Path) -> [std::path::PathBuf; 2] {
    [dir.join(format!("{}.glb", CARD_MODELS[k])), dir.join(format!("{}-low.glb", CARD_MODELS[k]))]
}

pub fn add_card_sources(
    scene: &mut Scene,
    tint: [f32; 3],
    mesh_names: &mut Vec<String>,
    dir: &std::path::Path,
) -> Result<(Vec<usize>, Value), String> {
    let mut ids = Vec::with_capacity(CARD_MESHES);
    let mut sources = Vec::with_capacity(CARD_MESHES);
    for (id, model) in TREE_IDS.into_iter().zip(CARD_MODELS) {
        let height = crate::plant_species::find(id)?.recipe.height;
        let (near, far, terminals) = species(scene, id, model, tint, dir)?;
        let handoff = height * CARD_HANDOFF;
        for (form, ((near, far), terminal)) in near.iter().zip(&far).zip(terminals).enumerate() {
            let near = fixed(near, height);
            let far = fixed(far, height);
            let (near_tris, far_tris) = (near.tris.len(), far.tris.len());
            let mut mesh = near.with_coarse(far, handoff);
            let strip_tris = terminal.as_ref().map(|m| m.tris.len());
            if let Some(last) = terminal {
                mesh = render::tree_impostor::attach(mesh, &[last], |_| true);
            } else {
                mesh.sort_coarse_first();
            }
            sources.push(json!({"id":id,"model":model,"form":form,"height_m":height,"near_triangles":near_tris,
                "distant_triangles":far_tris,"impostor_triangles":strip_tris,"handoff_error_m":handoff,"clusters":mesh.clusters.len()}));
            let id = scene.add_mesh(&mesh);
            scene.register_tree_wind(id);
            ids.push(id);
            mesh_names.push(format!("card {id} {form}"));
        }
    }
    Ok((ids, json!({"route":"baked Warp Vegetation cards (assets/trees/cards)","species":TREE_IDS,
        "sources":sources,"shared_near_far":true})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::scene::{ALPHA_TEST, BARK_LAYER, TWO_SIDED};

    #[test]
    fn tree_form_follows_the_grove_without_changing_species() {
        let mut used = [false; CARD_MESHES];
        for i in -2000..2000 {
            let (x, z) = (i as f32 * 1.37, i as f32 * -3.49);
            let species = tree_index(71, x, z);
            let index = card_index(species, x, z);
            assert_eq!(index, card_index(species, x, z));
            assert_eq!(index / woodland::VARIANTS, species);
            used[index] = true;
        }
        assert!(used.into_iter().all(|v| v));
    }

    #[test]
    fn asymmetric_crowns_keep_the_trunk_on_the_stage_root_in_both_tiers() {
        let dir = sideways::game_assets::root().join("assets/trees/cards");
        let height = crate::plant_species::find("pine").unwrap().recipe.height;
        for name in ["pine-a.glb", "pine-a-low.glb"] {
            let mut scene = Scene::default();
            let forms = card_tier(&mut scene, &dir.join(name), height, [0.5, 1.0, 1.0]).unwrap();
            assert_eq!(scene.textures.len(), 1, "all forms of {name} share one atlas");
            for parts in forms {
                let top = parts.iter().flat_map(|p| &p.vertices).map(|v| v.pos[1]).fold(0.0, f32::max);
                assert!((top - height).abs() < 1e-4);
                let mut ring = Vec::new();
                for part in parts {
                    let material = &scene.materials[part.material as usize];
                    if material.layer == BARK_LAYER {
                        assert!(material.tint[0] > 0.0, "leaf tint changed the wood");
                        ring.extend(part.vertices.iter().filter(|v| v.pos[1] == 0.0).map(|v| Vec3::from_array(v.pos)));
                    } else {
                        assert_eq!(material.tint[0], 0.5 * material.tint[1], "apply tint once");
                    }
                }
                assert!(ring.len() >= 3, "{name} has no trunk at ground level");
                let root = ring.iter().copied().sum::<Vec3>() / ring.len() as f32;
                assert!(root.length() < 0.005, "{name} root moved to {root:?}");
            }
        }
    }

    #[test]
    fn card_forest_uses_open_cards_at_every_distance() {
        let mut scene = Scene::default();
        let mut names = Vec::new();
        let dir = sideways::game_assets::root().join("assets/trees/cards");
        let (ids, source) = add_card_sources(&mut scene, [1.0; 3], &mut names, &dir).unwrap();
        assert_eq!(ids.len(), CARD_MESHES);
        assert_eq!(scene.tree_wind_meshes, ids);
        assert_eq!(source["sources"].as_array().unwrap().len(), ids.len());
        for (&mesh, stats) in ids.iter().zip(source["sources"].as_array().unwrap()) {
            let mesh = &scene.meshes[mesh];
            let first = mesh.first_cluster as usize;
            let cs = &scene.clusters[first..first + mesh.cluster_count as usize];
            // Both halves of a leaf card need the same phase and joint,
            // even when a cluster boundary crosses the diagonal.
            let mut corners = std::collections::BTreeMap::new();
            let mut wood: [std::collections::BTreeSet<u32>; 2] = Default::default();
            let mut leaves: [std::collections::BTreeSet<u32>; 2] = Default::default();
            for c in cs {
                let material = &scene.materials[c.material as usize];
                let foliage = material.flags & THIN_FOLIAGE != 0;
                if c.depth == 2 {
                    assert!(foliage && c.parent_error > 1e30 && c.tri_count <= 24);
                    assert_eq!(scene.tree_branch_id(c, 0), 0);
                    continue;
                }
                let tier = c.depth as usize;
                let start = c.first_tri as usize;
                for (tri, &packed) in scene.tris[start..start + c.tri_count as usize].iter().enumerate() {
                    let tag = packed >> 24;
                    assert_eq!(tag != 0, foliage);
                    let joint = scene.tree_branch_id(c, tri as u32);
                    if joint != 0 {
                        if foliage { leaves[tier].insert(joint); }
                        if material.layer == BARK_LAYER { wood[tier].insert(joint); }
                    }
                    for i in [0, 8, 16] {
                        let corner = c.first_vert + ((packed >> i) & 255u32);
                        let vertex = scene.cluster_verts[corner as usize];
                        let motion = (tag, if foliage { joint } else { 0 });
                        assert_eq!(*corners.entry(vertex).or_insert(motion), motion, "{stats}");
                    }
                }
            }
            assert!(leaves[0].len() > 1, "single near crown joint in {stats}");
            // The distant model can have just one simplified limb.
            for coarse in [false, true] {
                let tier = usize::from(coarse);
                assert!(!leaves[tier].is_empty(), "no mobile leaves for coarse={coarse} in {stats}");
                assert!(leaves[tier].is_subset(&wood[tier]), "unsupported leaf for coarse={coarse} in {stats}");
                let mut materials = cs.iter().filter(|c| c.depth as usize == tier)
                    .map(|c| &scene.materials[c.material as usize]);
                let leaf = ALPHA_TEST | THIN_FOLIAGE | TWO_SIDED;
                assert!(materials.clone().any(|m| m.flags & leaf == leaf && m.layer >= 0));
                assert!(materials.any(|m| m.layer == BARK_LAYER), "trunks wear bark");
            }
            assert!(stats["distant_triangles"].as_u64().unwrap() < stats["near_triangles"].as_u64().unwrap());
        }
    }
}
