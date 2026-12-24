//! Builds a Warp Scene from the collision terrain and the native Sideways car,
//! foliage, road and barrier assets. The GPU owns instancing, lighting and shadows.
use kern::slowly::pause;
use glam::{Affine3A, Quat, Vec3};
use render::cluster::{ClusterMesh, Part, Vertex};
use render::scene::{ALPHA_TEST, GeometryCategory, Material, ROAD, TERRAIN, TRIPLANAR, TWO_SIDED};
use render::{Gpu, Renderer, Scene};
use sideways::builder::{self, Chunk, N};
use sideways::race::Race;
use sideways::stage::Stage;
use std::{collections::HashMap, path::PathBuf};

#[path = "../../app/src/car_model.rs"]
mod car_model;
#[path = "../../app/src/grass_clump.rs"]
mod grass_clump;
#[path = "../../app/src/grass_verge.rs"]
mod grass_verge;
#[path = "../../app/src/roadside_model.rs"]
mod roadside_model;
#[path = "../../app/src/landmarks.rs"]
mod landmarks;
#[path = "../../app/src/outcrops.rs"]
mod outcrops;
#[path = "../../app/src/seasonal_ground.rs"]
mod seasonal_ground;
#[path = "../../app/src/undergrowth.rs"]
mod undergrowth;
#[path = "../../app/src/wildflowers.rs"]
mod wildflowers;
#[path = "../../app/src/pastures.rs"]
mod pastures;
#[path = "../../app/src/rally_identity.rs"]
mod rally_identity;
#[path = "../../app/src/rally_sites.rs"]
mod rally_sites;
#[path = "../../app/src/rally_furniture.rs"]
mod rally_furniture;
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
    pub(crate) root: PathBuf,
}

impl SceneAssets {
    pub async fn load() -> Result<Self, String> {
        let root = PathBuf::from("games/sideways");
        #[cfg(target_arch = "wasm32")]
        {
            let paths: Vec<String> =
                serde_json::from_slice(&app::web::fetch("games/sideways/files.json").await?)
                    .map_err(|e| format!("Sideways asset manifest: {e}"))?;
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

pub struct Built {
    pub scene: Scene,
    pub posts: crate::roadside_hits::Posts,
    pub audience: crate::roadside_crowds::Audience,
    cars: Vec<(usize, car_model::CarMeshes)>,
    grass: render::meadow::TuftPressure,
    grass_time: f64,
}

impl Built {
    /// Car instances are contiguous and their world matrices come from interpolated physics.
    pub fn update_cars(
        &mut self,
        race: &Race,
        poses: &[CarPose],
        seconds: f64,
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
        // Pausing selects the end of the current physics tick. Resuming at
        // a smaller interpolation fraction must not rewind the whole trail.
        self.grass_time = self.grass_time.max(seconds);
        let contacts = meadow_footprints(race, poses);
        for range in self.grass.update(&mut self.scene, self.grass_time, &contacts)? {
            renderer.update_instances(gpu, range.start, &self.scene.instances[range.clone()])?;
        }
        Ok(())
    }
}

pub(crate) fn meadow_footprints(race: &Race, poses: &[CarPose]) -> Vec<render::meadow::Footprint> {
    race.players.iter().zip(poses).enumerate().map(|(i, (p, pose))| {
        let (center, forward, half_extent) = p.car.spec.ground_footprint(pose.pos, pose.rot);
        render::meadow::Footprint { id: i as u32, center, forward, half_extent }
    }).collect()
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
fn ground(stage: &Stage, chunk: &Chunk, field: &render::scene::Heightfield, material: u32) -> ClusterMesh {
    let (src, triangles) = chunk.triangles();
    let x0 = ((chunk.x0 as f32 - field.origin[0]) / field.cell).round() as i32;
    let z0 = ((chunk.z0 as f32 - field.origin[1]) / field.cell).round() as i32;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut vertices = src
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
    landmarks::mark_riverbed(stage, &mut vertices);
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

/// The stage's scene, at once (a new round: the game shows its loading
/// display meanwhile).
pub fn build(race: &Race, assets: &SceneAssets, poses: &[CarPose]) -> Result<Built, String> {
    kern::slowly::at_once(build_steps(race, assets, poses))
}

/// [`build`], letting the page draw between its steps (textures decoded,
/// terrain, trees, grass, sky, cars): the first stage builds while the
/// game loads, so the room or the game before it keeps moving.
pub async fn build_async(race: &Race, assets: &SceneAssets, poses: &[CarPose]) -> Result<Built, String> {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    { app::paced(build_steps(race, assets, poses)).await }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    { build_steps(race, assets, poses).await }
}

async fn build_steps(race: &Race, assets: &SceneAssets, poses: &[CarPose]) -> Result<Built, String> {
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
    pause().await;
    let terrain = surface(
        &mut scene,
        stage.vegetation.ground_tint(),
        layers[0],
        TERRAIN,
        4.0,
    );
    pause().await;
    let gravel = scene.add_texture_with_normal_encoding(
        &assets.root.join("assets/textures/gravel_ground_01_albedo.jpg"),
        render::scene::NormalEncoding::SrgbTransferred,
    )?;
    // ROAD reads the adjoining forest-ground layer to blend its native shoulder.
    assets.texture(&mut scene, "textures/forest_ground_04_albedo.jpg")?;
    let road = surface(&mut scene, [1.9, 1.85, 1.8], gravel, ROAD, 3.0);
    scene.aux = stage.road_surfaces.iter().map(|s| *s as u32).collect();
    pause().await;
    scene.heightfield = stage_mesh::heightfield(&scenery.terrain);
    scene.terrain_visibility_complete = true;
    for chunk in &scenery.terrain {
        let mesh = ground(stage, chunk, &scene.heightfield, terrain);
        add_mesh(&mut scene, mesh, GeometryCategory::Terrain);
        pause().await;
    }
    let (verts, tris) = stage_mesh::road_surface(stage);
    pause().await;
    add_mesh(
        &mut scene,
        stage_mesh::road_clusters(&verts, &tris, road),
        GeometryCategory::Terrain,
    );

    pause().await;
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
    let mut names = Vec::new();
    let ground = crate::roadside_crowds::Ground::new(&scenery.terrain, &scenery.trees, &scenery.rocks);
    pause().await;
    outcrops::append(&mut scene, stage, &ground, terrain, &mut names);
    pause().await;
    let mut posts = rally_furniture::append(&mut scene, stage, &ground, &mut names);
    landmarks::append(&mut scene, stage, &ground, &mut names);
    pause().await;
    let audience = crate::roadside_crowds::Audience::new(&mut scene, stage, &ground);
    pause().await;
    pastures::append(&mut scene, stage, &ground, &mut names);
    pause().await;
    let clearings = rally_sites::append(&mut scene, stage, &ground, &mut names, audience.seats(), &mut posts);
    pause().await;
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

    pause().await;
    // The Warp Vegetation card trees and tree count of the native game
    // (card_trees.rs): never closed crowns, open shadows at every distance.
    let (cards, _) = crate::card_trees::add_card_sources(
        &mut scene,
        stage.vegetation.season,
        &mut names,
        &assets.root.join("assets/trees/cards"),
    )?;
    let mut planted = 0;
    for tree in &scenery.trees {
        let root = [tree.pos.0, tree.pos.1, tree.pos.2];
        if !crate::card_trees::kept(crate::card_trees::DEFAULT_DENSITY, root) {
            continue;
        }
        let xf = Affine3A::from_scale_rotation_translation(
            tree_assets::native_scale(tree),
            Quat::from_rotation_y(tree.yaw),
            Vec3::from_array(root),
        );
        let species = crate::card_trees::stage_index(stage, tree.pos.0, tree.pos.2);
        let mesh = crate::card_trees::card_index(species, tree.pos.0, tree.pos.2);
        scene.add_classified_instance(cards[mesh], xf, GeometryCategory::Trees);
        scene.mark_foliage();
        planted += 1;
    }
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    app::web::log(&format!("Sideways: {planted} card trees, {} scene", if light() { "light" } else { "full" }));
    let _ = planted;
    pause().await;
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
    pause().await;
    let tuft = assets.texture(&mut scene, "grass/tuft.png")?;
    let clumps = [Vec3::ONE, Vec3::new(1.16, 1.04, 0.88)].map(|color| {
        let material = scene.add_material(Material {
            tint: (Vec3::from(stage.vegetation.grass_tint()) * color).to_array(),
            layer: tuft,
            roughness: 0.85,
            metal: 0.0,
            flags: ALPHA_TEST | TWO_SIDED | render::scene::GRASS,
            scale: 1.0,
        });
        scene.add_mesh(&grass_clump::mesh(material))
    });
    pause().await;
    let first_tuft = scene.instances.len();
    if stage.land.as_ref().is_none_or(|land| land.grass >= 0.05) {
        undergrowth::append(&mut scene, stage, &ground, &mut names);
        pause().await;
        wildflowers::append(&mut scene, stage, &ground, &mut names);
    }
    drop(ground);
    pause().await;
    if first_tuft < scene.instances.len() {
        scene.dynamic_instances.push(first_tuft..scene.instances.len());
    }
    #[cfg(target_arch = "wasm32")]
    let first_grass = scene.instances.len();
    // Native tuft footprints are sampled in course order. Bound the total GPU
    // instance list regardless of stage size, with the same distribution for every seat.
    let count: usize = scenery.terrain.iter().map(|chunk| chunk.grass.len()).sum();
    let stride = count.div_ceil(if light() { 5_000 } else { 12_000 }).max(1);
    let mut next = 0;
    for chunk in &scenery.terrain {
        if next >= chunk.grass.len() {
            next -= chunk.grass.len();
            continue;
        }
        let origin = glam::Vec2::new(chunk.x0 as f32, chunk.z0 as f32);
        let mut edge = chunk.road_d.clone();
        grass_verge::banks(stage, origin, N as u32, N as u32, |i, d| edge[i] = edge[i].min(d));
        let sample = |grid: &[f32], x: f32, z: f32| {
            builder::terrain_triangle_height(x - origin.x, z - origin.y, &mut |i, j| {
                grid[(j as usize).min(N - 1) * N + (i as usize).min(N - 1)]
            })
        };
        while let Some(spot) = chunk.grass.get(next) {
            next += stride;
            let (x, z) = (spot.pos.0, spot.pos.2);
            let clearance = sample(&edge, x, z);
            if clearance < 1.1 { continue; }
            let p = glam::Vec2::new(x, z);
            let cut = grass_verge::cutback(stage, p, clearance).max(clearings.cutback(p));
            // Sparse cards already have gaps. Narrow them rather than
            // removing whole clumps, especially on the mobile preset.
            let width = spot.scale * (1.0 - 0.5 * cut);
            let size = Vec3::new(width, spot.scale_y * (1.0 - cut), width) * stage.vegetation.grass_scale();
            let xf = Affine3A::from_scale_rotation_translation(
                size,
                Quat::from_rotation_y(spot.yaw),
                Vec3::new(x, sample(&chunk.heights, x, z) - 0.012, z),
            );
            scene.add_classified_instance(clumps[usize::from(cut > 0.42)], xf, GeometryCategory::Grass);
            scene.mark_no_shadow();
            scene.instances.last_mut().unwrap().flags |= render::scene::WIND_GRASS;
        }
        next -= chunk.grass.len();
    }
    #[cfg(target_arch = "wasm32")]
    let planted_tufts = scene.instances.len() - first_grass;
    let grass = render::meadow::TuftPressure::new(&scene, first_tuft..scene.instances.len());
    // Preserve the HDR radiance while bounding the resident CPU and GPU sky
    // at 512x256. The original 2048x1024 RGBA32F panorama alone is 32 MiB.
    pause().await;
    let sky_path = assets.root.join("assets/sky/sky_2k.hdr");
    scene.sky = Some(sky(&sky_path)?);

    pause().await;
    let looks = crate::car_look::Looks::bundled()?;
    let mut textures = HashMap::new();
    let mut slots = Vec::new();
    let mut cars = Vec::new();
    for (seat, pose) in poses.iter().enumerate() {
        pause().await;
        let path = pose
            .model
            .strip_prefix("res://assets/")
            .ok_or_else(|| format!("Unknown rally model {}", pose.model))?;
        let path = assets.root.join("assets").join(path);
        let mesh = load_car(&mut scene, &path, seat, pose.color.to_array(), &looks, &mut slots, &mut textures)?;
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
        "Sideways stage: {} card trees, {} grass tufts, {} terrain chunks, {} cars, {} Warp Humans. {}",
        planted,
        planted_tufts,
        scenery.terrain.len(),
        cars.len(),
        audience.seats().len(),
        scene.stats()
    ));
    seasonal_ground::finish(&mut scene, stage, &[terrain, stone, rock_mat]);
    Ok(Built { scene, posts, audience, cars, grass, grass_time: 0.0 })
}

/// `car_model::load`, its heavy steps from `render::precook` where
/// [`car_ahead`] ran.
pub(crate) fn load_car(scene: &mut Scene, path: &std::path::Path, car: usize, colour: [f32; 3], looks: &crate::car_look::Looks, slots: &mut Vec<crate::car_look::Slot>, textures: &mut HashMap<String, i32>) -> Result<car_model::CarMeshes, String> {
    render::precook::scope(&format!("sideways/car/{}", path.display()), || car_model::load(scene, path, car, colour, looks, slots, textures))
}

/// What a worker does for the car at `path`.
pub(crate) fn car_ahead(path: &std::path::Path) -> Result<(), String> {
    load_car(&mut Scene::default(), path, 0, [1.0; 3], &crate::car_look::Looks::bundled()?, &mut Vec::new(), &mut HashMap::new()).map(|_| ())
}

/// The panorama at `path`, small.
pub(crate) fn sky(path: &std::path::Path) -> Result<(u32, u32, Vec<[f32; 4]>), String> {
    let mut failed = None;
    let pixels = render::precook::scope("sideways/sky", || render::precook::step_pod("sky 512x256", || {
        match render::files::open_image(path) {
            Ok(i) => i.resize_exact(512, 256, image::imageops::FilterType::Triangle).into_rgba32f().pixels().map(|p| p.0).collect(),
            Err(e) => { failed = Some(format!("{}: {e}", path.display())); Vec::new() }
        }
    }));
    match failed { Some(e) => Err(e), None => Ok((512, 256, pixels)) }
}

/// The lighter browser scene (fewer grass tufts): on a phone and on a
/// computer without an NVIDIA or AMD GPU (Apple, integrated, and Firefox,
/// which names none), as Spellstorm's lite scene (Joep, 10 December 2026:
/// Sideways ran badly in Zen on an M1). `?graphics=high` draws the full one.
pub fn light() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        app::web::mobile() || app::web::device_level() < app::graphics::Level::High
    }
    #[cfg(target_os = "android")]
    {
        app::web::mobile()
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::meadow::{Footprint, TuftPressure};

    #[test]
    fn meadow_pressure_updates_sparse_cards_preserves_bounds_and_restores_wind() {
        let mut scene = Scene::default();
        let mesh = grass_clump::mesh(0);
        let id = scene.add_mesh(&mesh);
        scene.add_classified_instance(id, Affine3A::IDENTITY, GeometryCategory::Trees);
        scene.mark_foliage();
        for n in 1..=12_000 {
            let x = match n { 1 => -0.6, 12_000 => 0.6, _ => 40.0 };
            let xf = Affine3A::from_translation(Vec3::new(x, 0.0, 0.0));
            scene.add_classified_instance(id, xf, GeometryCategory::Grass);
            scene.mark_no_shadow();
            scene.instances[n].flags |= render::scene::WIND_GRASS;
        }
        scene.add_classified_instance(id, Affine3A::IDENTITY, GeometryCategory::Cars);
        let mut field = TuftPressure::new(&scene, 1..12_001);
        let original = scene.instances.clone();
        let mut car = Footprint { id: 2, center: Vec3::ZERO, forward: glam::Vec2::NEG_Y,
            half_extent: glam::Vec2::new(0.9, 2.0) };
        let changed = field.update(&mut scene, 0.0, &[car]).unwrap();
        assert_eq!(changed, &[1..2, 12_000..12_001]);
        assert!(scene.instances[1].rows[0][1] < -0.3);
        assert!(scene.instances[12_000].rows[0][1] > 0.3);
        for n in [1, 12_000] {
            let i = scene.instances[n];
            assert_eq!(i.flags, original[n].flags);
            assert_eq!(i.cluster_count, original[n].cluster_count);
            for v in &mesh.vertices {
                let p = Vec3::from(v.pos).extend(1.0);
                let world = Vec3::from_array(i.rows.map(|row| glam::Vec4::from(row).dot(p)));
                assert!(world.y <= 0.06);
                assert!(world.distance(Vec3::from_slice(&i.sphere)) <= i.sphere[3] + 1e-5);
            }
        }
        assert!(field.update(&mut scene, 0.0, &[car]).unwrap().is_empty());
        car.center.z = -6.0;
        for t in [0.1, 0.3, 0.5, 0.7] { field.update(&mut scene, t, &[car]).unwrap(); }
        assert!((0.2..0.9).contains(&scene.instances[1].rows[1][1]));
        car.center = Vec3::Y * 2.0;
        field.update(&mut scene, 1.6, &[car]).unwrap();
        for (now, before) in scene.instances.iter().zip(&original) {
            assert_eq!(now.rows, before.rows);
            assert_eq!(now.sphere, before.sphere);
            assert_eq!(now.flags, before.flags);
        }
    }
}
