//! Builds a Warp Scene from the collision terrain and the native Sideways car,
//! foliage, road and barrier assets. The GPU owns instancing, lighting and shadows.
use glam::{Affine3A, Quat, Vec3};
use render::cluster::{ClusterMesh, Part, Vertex};
use render::scene::{ALPHA_TEST, GeometryCategory, Material, ROAD, TERRAIN, TRIPLANAR, TWO_SIDED};
use render::{Gpu, Renderer, Scene};
use sideways::builder::{self, Chunk, N};
use sideways::race::Race;
use sideways::vegetation::TreeArchetype;
use std::{collections::HashMap, path::PathBuf};

#[path = "../../app/src/car_model.rs"]
mod car_model;
#[path = "../../app/src/grass_clump.rs"]
mod grass_clump;
#[path = "../../app/src/grown_trees.rs"]
mod grown_trees;
#[path = "../../app/src/grass_field.rs"]
mod grass_field;
#[path = "../../app/src/stage_mesh.rs"]
mod stage_mesh;
#[path = "../../app/src/tree_assets.rs"]
mod tree_assets;

pub use car_model::Wheel;

#[derive(Clone)]
pub struct CarPose {
    pub pos: Vec3,
    pub rot: Quat,
    pub color: Vec3,
    pub model: String,
    pub ride: f32,
    pub wheels: Vec<Wheel>,
}

pub struct SceneAssets {
    root: PathBuf,
}

impl SceneAssets {
    pub async fn load(grass: GrassMode, forest: ForestMode) -> Result<Self, String> {
        let root = PathBuf::from("games/sideways");
        #[cfg(target_arch = "wasm32")]
        {
            let paths: Vec<String> =
                serde_json::from_slice(&app::web::fetch("games/sideways/files.json").await?)
                    .map_err(|e| format!("Sideways asset manifest: {e}"))?;
            let paths: Vec<_> = paths.into_iter().filter(|path| needs_asset(path, grass, forest)).collect();
            for (i, path) in paths.iter().enumerate() {
                let file = root.join(path);
                if !vfs::is_file(&file) {
                    app::web::progress(
                        Some((i as f32 + 1.0) / paths.len() as f32 * 0.7),
                        &format!("Loading Sideways ({}/{})", i + 1, paths.len()),
                    );
                    let bytes = app::web::fetch(&format!("games/sideways/{path}")).await?;
                    vfs::insert(&file, bytes);
                }
            }
        }
        Ok(Self { root })
    }

    fn texture(&self, scene: &mut Scene, path: &str) -> Result<i32, String> {
        scene.add_texture(&self.root.join("assets").join(path))
    }

    fn bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        let path = self.root.join("assets").join(path);
        render::files::read(&path).map_err(|err| format!("{}: {err}", path.display()))
    }
}

/// The procedural sources replace all authored fir geometry and its bark/needle maps.
fn needs_asset(path: &str, grass: GrassMode, forest: ForestMode) -> bool {
    if path.starts_with("assets/trees/") || path.starts_with("assets/meshes/fir_") {
        return forest == ForestMode::Reference;
    }
    if path == "assets/grass/tuft.png" {
        return grass == GrassMode::Tufts;
    }
    true
}

pub struct Built {
    pub scene: Scene,
    cars: Vec<(usize, car_model::CarMeshes)>,
}

impl Built {
    /// Car instances are contiguous and their world matrices come from interpolated physics.
    pub fn update_cars(
        &mut self,
        poses: &[CarPose],
        renderer: &Renderer,
        gpu: &Gpu,
    ) -> Result<(), String> {
        for ((first, model), pose) in self.cars.iter().zip(poses) {
            let world = Affine3A::from_rotation_translation(pose.rot, pose.pos);
            car_model::update(
                &mut self.scene,
                *first,
                model,
                world,
                pose.ride,
                &pose.wheels,
            );
        }
        if let Some((first, _)) = self.cars.first() {
            renderer.update_instances(gpu, *first, &self.scene.instances[*first..])?;
        }
        Ok(())
    }
}

fn surface(scene: &mut Scene, tint: [f32; 3], layer: i32, flags: u32, scale: f32) -> u32 {
    scene.add_material(Material {
        tint,
        layer,
        flags,
        scale,
        roughness: 0.9,
        metal: 0.0,
    })
}

fn add_mesh(scene: &mut Scene, mesh: ClusterMesh, category: GeometryCategory) {
    let id = scene.add_mesh(&mesh);
    scene.add_classified_instance(id, Affine3A::IDENTITY, category);
}

/// Each chunk uses the same 2 m vertices and triangle diagonal as the collision heightfield.
/// The heightfield halo also gives neighboring chunks identical edge normals.
fn ground(chunk: &Chunk, field: &render::scene::Heightfield, material: u32) -> ClusterMesh {
    let (src, triangles) = chunk.triangles();
    let x0 = ((chunk.x0 as f32 - field.origin[0]) / field.cell).round() as i32;
    let z0 = ((chunk.z0 as f32 - field.origin[1]) / field.cell).round() as i32;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let vertices = src
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let pos = Vec3::new(p.x, p.y, p.z);
            lo = lo.min(pos);
            hi = hi.max(pos);
            let x = x0 + (i % N) as i32;
            let z = z0 + (i / N) as i32;
            let height = |x: i32, z: i32| {
                if x < 0 || z < 0 || x >= field.w as i32 || z >= field.h as i32 {
                    return p.y;
                }
                let h = field.heights[z as usize * field.w as usize + x as usize];
                if h < -1e8 { p.y } else { h }
            };
            let n = Vec3::new(
                height(x - 1, z) - height(x + 1, z),
                2.0 * field.cell,
                height(x, z - 1) - height(x, z + 1),
            )
            .normalize();
            Vertex {
                pos: pos.to_array(),
                normal: n.to_array(),
                uv: [chunk.road_d[i], 1.0 + n.y],
            }
        })
        .collect::<Vec<_>>();
    let indices = triangles
        .into_iter()
        .flat_map(|[a, b, c]| [a, c, b])
        .collect::<Vec<_>>();
    let centre = (lo + hi) * 0.5;
    ClusterMesh::build_fixed(
        &[Part {
            vertices: &vertices,
            indices: &indices,
            material,
        }],
        [centre.x, centre.y, centre.z, centre.distance(hi)],
    )
}

/// Normal browser profile: cap the static tuft instances for the entire rally.
fn add_tufts(
    scene: &mut Scene,
    assets: &SceneAssets,
    chunks: &[Chunk],
    vegetation: sideways::vegetation::Vegetation,
) -> Result<usize, String> {
    let tuft = assets.texture(scene, "grass/tuft.png")?;
    let grass = scene.add_material(Material {
        tint: vegetation.grass_tint(),
        layer: tuft,
        roughness: 0.85,
        metal: 0.0,
        flags: ALPHA_TEST | TWO_SIDED | render::scene::GRASS,
        scale: 1.0,
    });
    let clump = scene.add_mesh(&grass_clump::mesh(grass));
    // Native tuft footprints are sampled in course order. Bound the total GPU
    // instance list regardless of stage size, with the same distribution for every seat.
    let count: usize = chunks.iter().map(|chunk| chunk.grass.len()).sum();
    let stride = count.div_ceil(12_000).max(1);
    for spot in chunks
        .iter()
        .flat_map(|chunk| &chunk.grass)
        .step_by(stride)
    {
        let size = Vec3::new(spot.scale, spot.scale_y, spot.scale) * vegetation.grass_scale();
        let xf = Affine3A::from_scale_rotation_translation(
            size,
            Quat::from_rotation_y(spot.yaw),
            Vec3::new(spot.pos.0, spot.pos.1, spot.pos.2),
        );
        scene.add_classified_instance(clump, xf, GeometryCategory::Grass);
        scene.mark_no_shadow();
        scene.instances.last_mut().unwrap().flags |= render::scene::WIND_GRASS;
    }
    Ok(count.div_ceil(stride))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrassMode {
    Tufts,
    Windswept { contact: bool },
}

impl GrassMode {
    pub fn from_query(grass: Option<&str>, contact: Option<&str>) -> Self {
        if grass == Some("windswept") {
            Self::Windswept { contact: contact != Some("off") }
        } else {
            Self::Tufts
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForestMode {
    Reference,
    Grown,
    GrownLow,
}

impl ForestMode {
    pub fn from_query(value: Option<&str>) -> Self {
        match value {
            Some("grown") => Self::Grown,
            Some("grown-low") => Self::GrownLow,
            _ => Self::Reference,
        }
    }
}

fn reference_trees(scene: &mut Scene, assets: &SceneAssets, tint: [f32; 3]) -> Result<Vec<usize>, String> {
    let wood_a = assets.texture(scene, "trees/trunk_a_albedo.jpg")?;
    let wood_b = assets.texture(scene, "trees/trunk_b_albedo.jpg")?;
    let bark = assets.texture(scene, "trees/bark_albedo.jpg")?;
    let needles = assets.texture(scene, "trees/authored_pine_albedo.png")?;
    let wood_a = surface(scene, [1.0; 3], wood_a, 0, 1.0);
    let wood_b = surface(scene, [1.0; 3], wood_b, 0, 1.0);
    let bark = surface(scene, [1.0; 3], bark, 0, 1.0);
    let crown = surface(
        scene,
        [0.62 * tint[0], 0.66 * tint[1], 0.55 * tint[2]],
        needles,
        ALPHA_TEST | TWO_SIDED,
        1.0,
    );
    let mut firs = Vec::with_capacity(3);
    for archetype in TreeArchetype::ALL {
        let source = tree_assets::load_with_fullness(&assets.root, archetype, 1.0)?;
        let mesh = tree_assets::cluster(&source, wood_a, wood_b, bark, crown);
        firs.push(scene.add_mesh(&mesh));
    }
    Ok(firs)
}

pub fn build(race: &Race, assets: &SceneAssets, poses: &[CarPose], grass: GrassMode, forest: ForestMode) -> Result<Built, String> {
    let stage = &race.stage;
    let scenery = race
        .scenery
        .as_ref()
        .ok_or("Sideways render needs captured stage scenery")?;
    let mut scene = Scene::default();
    scene.graphics.instance_groups = true;
    scene.graphics.texture_mip_bias = 1;
    #[cfg(target_arch = "wasm32")]
    if app::web::mobile() {
        scene.graphics.texture_mip_bias = 2;
    }

    // The terrain shader reads five adjacent layers from the first forest material.
    let mut layers = Vec::new();
    for name in [
        "forest_leaves_02",
        "forrest_ground_03",
        "grass_ground",
        "forest_ground_04",
        "rock_face_03",
    ] {
        layers.push(assets.texture(&mut scene, &format!("textures/{name}_albedo.jpg"))?);
    }
    let terrain = surface(
        &mut scene,
        stage.vegetation.land_tint,
        layers[0],
        TERRAIN,
        4.0,
    );
    let gravel = scene.add_texture_with_normal_encoding(
        &assets.root.join("assets/textures/gravel_ground_01_albedo.jpg"),
        render::scene::NormalEncoding::SrgbTransferred,
    )?;
    // ROAD reads the adjoining forest-ground layer to blend its native shoulder.
    assets.texture(&mut scene, "textures/forest_ground_04_albedo.jpg")?;
    let road = surface(&mut scene, [1.9, 1.85, 1.8], gravel, ROAD, 3.0);
    scene.aux = stage.road_surfaces.iter().map(|s| *s as u32).collect();
    scene.heightfield = stage_mesh::heightfield(&scenery.terrain);
    scene.terrain_visibility_complete = true;
    for chunk in &scenery.terrain {
        let mesh = ground(chunk, &scene.heightfield, terrain);
        add_mesh(&mut scene, mesh, GeometryCategory::Terrain);
    }
    add_mesh(
        &mut scene,
        stage_mesh::road_mesh(stage, road),
        GeometryCategory::Terrain,
    );

    let stone = assets.texture(&mut scene, "textures/stone_wall_04_albedo.jpg")?;
    let stone = surface(&mut scene, [0.78, 0.76, 0.72], stone, TRIPLANAR, 1.0 / 0.6);
    let steel = scene.add_material(Material {
        tint: [0.342, 0.368, 0.392],
        layer: -1,
        roughness: 0.42,
        flags: 0,
        scale: 1.0,
        metal: 0.7,
    });
    for line in builder::barrier_lines(stage) {
        let points = line
            .points
            .into_iter()
            .map(|p| Vec3::new(p.x, p.y, p.z))
            .collect::<Vec<_>>();
        if line.rail {
            add_mesh(
                &mut scene,
                stage_mesh::rail_mesh(&points, steel),
                GeometryCategory::Other,
            );
        } else {
            add_mesh(
                &mut scene,
                stage_mesh::wall_mesh(&points, stone),
                GeometryCategory::Terrain,
            );
        }
    }

    let tint = stage.vegetation.pine_tint();
    let tree_meshes = match forest {
        ForestMode::Reference => reference_trees(&mut scene, assets, tint)?,
        ForestMode::Grown | ForestMode::GrownLow => {
            let (meshes, _) = grown_trees::add_sources(
                &mut scene, tint, &mut Vec::new(), forest == ForestMode::Grown,
            )?;
            meshes
        }
    };
    for tree in &scenery.trees {
        let variant = match forest {
            ForestMode::Reference => stage.vegetation.tree(stage.noise_seed as u64, tree.pos.0, tree.pos.2).archetype.index(),
            ForestMode::Grown => crate::plant_species::stage_specimen_index(stage, tree.pos.0, tree.pos.2),
            ForestMode::GrownLow => crate::plant_species::stage_index(stage, tree.pos.0, tree.pos.2),
        };
        let xf = Affine3A::from_scale_rotation_translation(
            tree_assets::native_scale(tree),
            Quat::from_rotation_y(tree.yaw),
            Vec3::new(tree.pos.0, tree.pos.1, tree.pos.2),
        );
        scene.add_classified_instance(tree_meshes[variant], xf, GeometryCategory::Trees);
        scene.mark_foliage();
    }
    let rock_tex = assets.texture(&mut scene, "textures/mossy_rock_albedo.jpg")?;
    let rock_mat = surface(&mut scene, [1.0; 3], rock_tex, TRIPLANAR, 1.0);
    let rocks = render::cluster::read_kmesh(&assets.bytes("meshes/rock_moss_set_01.kmesh")?)?;
    let parts = rocks
        .iter()
        .map(|(_, v, i)| Part {
            vertices: v,
            indices: i,
            material: rock_mat,
        })
        .collect::<Vec<_>>();
    let rock_mesh = scene.add_mesh(&ClusterMesh::build(&parts));
    for rock in &scenery.rocks {
        let xf = Affine3A::from_scale_rotation_translation(
            Vec3::new(rock.scale, rock.scale_y, rock.scale),
            Quat::from_rotation_y(rock.yaw),
            Vec3::new(rock.pos.0, rock.pos.1, rock.pos.2),
        );
        scene.add_classified_instance(rock_mesh, xf, GeometryCategory::Other);
    }
    let tuft_count = match grass {
        GrassMode::Tufts => add_tufts(&mut scene, assets, &scenery.terrain, stage.vegetation)?,
        GrassMode::Windswept { contact } => {
            if grass_field::stage_has_grass(stage) {
                let long_range = app::graphics::chosen() == Some(app::graphics::Level::High);
                grass_field::attach(
                    &mut scene, &scenery.terrain, stage.vegetation, grass_field::Recipe::web_preview(long_range), contact,
                )?;
            }
            0
        }
    };
    // Preserve the HDR radiance while bounding the resident CPU and GPU sky
    // at 512x256. The original 2048x1024 RGBA32F panorama alone is 32 MiB.
    let sky_path = assets.root.join("assets/sky/sky_2k.hdr");
    let sky = render::files::open_image(&sky_path)
        .map_err(|e| format!("{}: {e}", sky_path.display()))?
        .resize(512, 256, image::imageops::FilterType::Triangle)
        .into_rgba32f();
    scene.sky = Some((
        sky.width(),
        sky.height(),
        sky.pixels().map(|p| p.0).collect(),
    ));

    let looks = crate::car_look::Looks::bundled()?;
    let mut textures = HashMap::new();
    let mut slots = Vec::new();
    let mut cars = Vec::new();
    for (seat, pose) in poses.iter().enumerate() {
        let path = pose
            .model
            .strip_prefix("res://assets/")
            .ok_or_else(|| format!("Unknown rally model {}", pose.model))?;
        let mesh = car_model::load(
            &mut scene,
            &assets.root.join("assets").join(path),
            seat,
            pose.color.to_array(),
            &looks,
            &mut slots,
            &mut textures,
        )?;
        let first = scene.instances.len();
        let xf = Affine3A::from_rotation_translation(pose.rot, pose.pos);
        car_model::place(&mut scene, &mesh, xf, pose.ride, &pose.wheels);
        scene.set_instance_categories(first..scene.instances.len(), GeometryCategory::Cars);
        cars.push((first, mesh));
    }
    if let Some((first, _)) = cars.first() {
        scene.dynamic_instances.push(*first..scene.instances.len());
    }
    #[cfg(target_arch = "wasm32")]
    app::web::log(&format!(
        "Sideways stage: {} trees ({forest:?}, {} shared meshes), {} grass tufts, {} terrain chunks, {} cars. {}",
        scenery.trees.len(),
        tree_meshes.len(),
        tuft_count,
        scenery.terrain.len(),
        cars.len(),
        scene.stats()
    ));
    Ok(Built { scene, cars })
}

#[cfg(test)]
mod grass_preview_tests {
    use super::*;

    #[test]
    fn forest_preview_loads_the_assets_its_source_uses() {
        let grass = GrassMode::Windswept { contact: true };
        for (name, mode) in [("grown", ForestMode::Grown), ("grown-low", ForestMode::GrownLow)] {
            assert_eq!(ForestMode::from_query(Some(name)), mode);
            assert!(!needs_asset("assets/trees/trunk_a_normal.jpg", grass, mode));
            assert!(!needs_asset("assets/meshes/fir_a_near.kmesh", grass, mode));
            assert!(!needs_asset("assets/grass/tuft.png", grass, mode));
            assert!(needs_asset("assets/meshes/rock_moss_set_01.kmesh", grass, mode));
            assert!(needs_asset("assets/textures/forest_leaves_02_normal.jpg", grass, mode));
        }
        assert_eq!(ForestMode::from_query(None), ForestMode::Reference);
        assert!(needs_asset("assets/meshes/fir_b_near.kmesh", GrassMode::Tufts, ForestMode::Reference));
        assert!(needs_asset("assets/grass/tuft.png", GrassMode::Tufts, ForestMode::Grown));
    }

    #[test]
    fn only_explicit_windswept_selects_the_preview() {
        assert_eq!(GrassMode::from_query(None, None), GrassMode::Tufts);
        assert_eq!(GrassMode::from_query(None, Some("off")), GrassMode::Tufts);
        assert_eq!(GrassMode::from_query(Some("other"), None), GrassMode::Tufts);
        assert_eq!(GrassMode::from_query(Some("windswept"), None), GrassMode::Windswept { contact: true });
        assert_eq!(GrassMode::from_query(Some("windswept"), Some("off")), GrassMode::Windswept { contact: false });
    }

    #[test]
    fn contact_comparison_has_identical_source_blades_and_soil() {
        let vegetation = sideways::vegetation::Vegetation::new(4242, 0.7, sideways::vegetation::Season::Summer).unwrap();
        let build = |contact, long_range| {
            let mut scene = Scene::default();
            scene.heightfield = render::scene::Heightfield {
                origin: [0.0; 2], cell: sideways::stage::GRID as f32, w: 2, h: 2,
                heights: vec![0.0, 0.1, 0.3, 0.4],
            };
            let (_, metadata) = grass_field::attach(&mut scene, &[], vegetation, grass_field::Recipe::web_preview(long_range), contact).unwrap();
            assert_eq!(metadata["recipe"], "meadow_windswept_v1");
            assert_eq!(metadata["source_blades_per_root"], 40);
            assert_eq!(scene.meadow_contact_sun, contact);
            assert_eq!(scene.meadow_contact_ao, if contact { 0.6 } else { 0.0 });
            scene.meadow.unwrap()
        };
        let on = build(true, false);
        let off = build(false, false);
        let high = build(true, true);
        assert_eq!((on.fade_start, on.radius), (36.0, 48.0));
        assert_eq!((high.fade_start, high.radius), (64.0, 80.0));
        assert_eq!(on.seed, high.seed);
        assert_eq!(on.samples, high.samples);
        assert_eq!(on.growth, high.growth);
        assert_eq!(on.geometry.vertices, high.geometry.vertices);
        assert_eq!(on.seed, off.seed);
        assert_eq!(on.samples, off.samples);
        assert_eq!(on.geometry.lod_ranges, off.geometry.lod_ranges);
        assert_eq!(on.geometry.vertices, off.geometry.vertices);
    }
}
