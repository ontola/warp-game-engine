//! A forest of recipe plants, the way every game draws one: a few cooked
//! variants of a recipe are shared by every tree; the trees nearest the
//! camera are full assemblies (branch groups pick source or voxels by
//! projected error), every other tree is the same plant as one whole-plant
//! voxel proxy (docs/log/voxel-raster-plan.md); in between, card trees
//! (plant_mesh_lod: foliage as quads, wood as geometry; add_cards) take the
//! middle distance. Cooks run in parallel and are
//! cached on disk (CookedPlant::cached), so a warm start loads in
//! milliseconds.

use crate::aggregate_lod::Policy;
use crate::plant_mesh_lod::PlantCards;
use crate::plant_recipe::{self, BuildOptions, WoodyRecipe};
use crate::scene::{GeometryCategory, GpuInstance};
use crate::vegetation_aggregate::Config;
use crate::vegetation_asset::{AttachLimits, AttachmentReport, CookedPlant, MovablePlant, PlantInstance, ProxyShow, SceneVegetation};
use crate::{Gpu, Renderer, Scene};
use glam::{Affine3A, Mat4, Quat, Vec3};
use std::path::Path;

/// Levels of the whole-plant proxy: 10 cm cells, then 20 cm .. 3.2 m.
pub const PROXY_LEVELS: u32 = 6;

/// The aggregate cook every recipe tree uses: each branch group also gets
/// voxel levels.
/// Coarse voxel levels keep their children's gaps (vegetation_aggregate
/// gap_preserving_area); KERN_VOXEL_GAP_MIPS=0 adds their areas as before.
/// KERN_BRANCH_CELL_M (experiment) sets the finest branch voxel cell: each
/// halving below the default 7.5 cm adds a level (so the coarsest stays) and
/// four times the total brick and voxel caps, so the cut can stay on voxels
/// closer in before it falls back to the source mesh. A group still keeps 128
/// bricks per level (GPU cluster), so only groups small enough get the finer
/// cells; larger ones start coarser, as before.
pub fn aggregate_config() -> Config {
    let base = Config { max_placements: 8192, max_source_triangles: 40_000_000, max_samples: 150_000_000, triangle_refinements: true,
        max_reference_voxels: 262_144, max_diagnostic_steps: 80_000_000,
        gap_mips: !crate::switches::VOXEL_GAP_MIPS.off(), ..Default::default() };
    // KERN_BRANCH_BRICKS (experiment, up to 4096): bricks a branch group's
    // level may hold. At 128 only a third of the spruce groups got 3.75 cm
    // cells; the rest started at 7.5 cm (recipe_forest fine_cell_probe).
    let bricks = crate::switches::BRANCH_BRICKS.parse::<usize>()
        .filter(|b| (1..=crate::foliage_volume_data::MAX_PACKED_BRICKS_PER_LEVEL).contains(b)).unwrap_or(base.max_bricks_per_level);
    let more = bricks.div_ceil(base.max_bricks_per_level);
    let base = Config { max_bricks_per_level: bricks, max_total_bricks: base.max_total_bricks * more, max_output_voxels: base.max_output_voxels * more, ..base };
    let cell = crate::switches::BRANCH_CELL_M.parse::<f32>()
        .filter(|c| (0.01..base.reference_cell_size).contains(c));
    let Some(cell) = cell else { return base };
    let extra = (base.reference_cell_size / cell).log2().ceil().max(0.0) as u32;
    let area = 4usize.pow(extra);
    Config { reference_cell_size: cell, levels: base.levels + extra,
        max_total_bricks: base.max_total_bricks * area,
        max_reference_voxels: base.max_reference_voxels * area * 2, max_output_voxels: base.max_output_voxels * area,
        max_samples: base.max_samples * area as u64, max_diagnostic_steps: base.max_diagnostic_steps * area as u64,
        max_scratch_bytes: base.max_scratch_bytes * area, max_build_bytes: base.max_build_bytes * area * 2, ..base }
}

/// The whole-plant proxy cook: 10 cm reference cells.
pub fn proxy_config() -> Config {
    Config { reference_cell_size: 0.1, max_reference_voxels: 1 << 21, max_build_bytes: 1 << 30, ..aggregate_config() }
}

/// One cooked variant and whether it came from the cache.
pub struct Cooked {
    pub plant: CookedPlant,
    pub loaded: bool,
    pub millis: f64,
}

/// Cook each (recipe, seed) variant in parallel, each with its whole-plant
/// proxy. With `cache`, a variant cooked before with the same recipe, seed,
/// configs and engine cook code loads from disk instead.
pub fn cook_variants(variants: &[(WoodyRecipe, u64)], cache: Option<&Path>) -> Result<Vec<Cooked>, String> {
    let (config, proxy) = (aggregate_config(), proxy_config());
    crate::par::scope(|scope| {
        let jobs: Vec<_> = variants.iter().map(|(recipe, seed)| scope.spawn(move || -> Result<Cooked, String> {
            let seed = *seed;
            let started = web_time::Instant::now();
            let cook = || {
                let assembly = plant_recipe::build(recipe, BuildOptions::new(seed), plant_recipe::recipe_limits())?;
                let mut plant = CookedPlant::cook_aggregate(&assembly, config)?;
                plant.cook_proxy(&assembly, proxy, PROXY_LEVELS)?;
                plant.cook_cards(&assembly, CARD_WOOD_ERROR_M)?;
                Ok(plant)
            };
            let (plant, loaded) = match cache {
                Some(dir) => {
                    let what = format!("{recipe:?} {:?} {:?} {config:?} {proxy:?} {PROXY_LEVELS}",
                        BuildOptions::new(seed), plant_recipe::recipe_limits());
                    CookedPlant::cached(dir, &what, cook)?
                }
                None => (cook()?, false),
            };
            Ok(Cooked { plant, loaded, millis: started.elapsed().as_secs_f64() * 1000.0 })
        })).collect();
        jobs.into_iter().map(|job| job.join().map_err(|_| "recipe cook panicked".to_string())?).collect()
    })
}

/// Bump when plant_growth or plant_growth_assembly change what they build:
/// the cook cache key holds their inputs, not their code.
const GROWN_ASSEMBLY_VERSION: u32 = 20;

/// A grown limb holds many more parts than a recipe branch: sixteen times
/// the reference cells, scratch and samples, and 4 GiB of build memory per group.
/// Bricks a level of a grown tree's group may hold (the most a level packs).
const GROWN_BRICKS: usize = crate::foliage_volume_data::MAX_PACKED_BRICKS_PER_LEVEL;
fn grown_config(base: Config) -> Config {
    // The root's whole-subtree cook takes every placement: room for all a
    // grown plant may have. Errors are estimated (KERN_MEASURED_ERRORS=1
    // measures them with rays, minutes for an old tree).
    let bricks = base.max_bricks_per_level.max(GROWN_BRICKS);
    Config { max_placements: base.max_placements.max(crate::plant_growth_assembly::limits().max_instances),
        max_reference_voxels: base.max_reference_voxels * 16, max_scratch_bytes: base.max_scratch_bytes * 16,
        max_samples: base.max_samples * 16, max_source_triangles: base.max_source_triangles * 4,
        max_diagnostic_steps: base.max_diagnostic_steps * 16, max_build_bytes: base.max_build_bytes.max(4 << 30),
        estimated_errors: crate::switches::MEASURED_ERRORS.var().map_or(true, |v| v == "0"),
        // A grown tree's groups are 5 to 20 m long. At a recipe branch's 128
        // bricks their finest level had 30 to 120 cm cells (the whole oak:
        // 1.2 m), which the camera showed as balls wherever it drew voxels.
        // Room for the cells the config asks for, and three more levels so
        // the coarse ones stay for far trees and shadows.
        max_bricks_per_level: bricks, levels: base.levels + if bricks > base.max_bricks_per_level { 3 } else { 0 },
        max_total_bricks: base.max_total_bricks.max(2 * bricks), max_output_voxels: base.max_output_voxels.max(96 * bricks), ..base }
}

/// The aggregate cook of a grown plant: limbs down to 15 cm cells and the
/// whole plant down to 30 cm. A voxel takes about 56 bytes on the GPU: at
/// 7.5 cm a 55 year oak is over a million of them, eight ages did not fit
/// the voxel page cache and the trees fell back to their coarsest level.
fn grown_aggregate_config() -> Config {
    let base = grown_config(aggregate_config());
    Config { reference_cell_size: base.reference_cell_size * 2.0, root_cell_scale: 2.0, ..base }
}
/// Cook the same fitted assembly that supplies the high-detail mesh and
/// optional card fallback. Keep its actual dimensions, branching and pose.
pub fn cook_grown_assembly(assembly: &crate::foliage_assembly::Assembly) -> Result<CookedPlant, String> {
    let mut cooked = CookedPlant::cook_aggregate(assembly, grown_aggregate_config())?;
    cooked.cook_proxy(assembly, grown_config(proxy_config()), PROXY_LEVELS)?;
    cooked.cook_cards(assembly, CARD_WOOD_ERROR_M)?;
    Ok(cooked)
}

/// One grown plant without the cache, and the milliseconds of each stage:
/// grow, assemble, cook_aggregate (source + voxel levels per branch and
/// geometry group) and cook_proxy (the whole-plant voxel pyramid, and cards).
pub fn cook_grown_stages(species: crate::plant_growth::Species, age: u32, seed: u64, parts: &crate::plant_growth_assembly::Parts,
    look: crate::plant_growth_assembly::Look) -> Result<(CookedPlant, [f64; 4]), String> {
    let (config, proxy) = (grown_aggregate_config(), grown_config(proxy_config()));
    let mut at = web_time::Instant::now();
    let mut lap = || { let ms = at.elapsed().as_secs_f64() * 1000.0; at = web_time::Instant::now(); ms };
    let plant = crate::plant_growth::grow(&species, age, seed);
    let grown = lap();
    let (assembly, _) = crate::plant_growth_assembly::assemble(&plant, parts, look, seed, crate::plant_growth_assembly::limits())?;
    let assembled = lap();
    let mut cooked = CookedPlant::cook_aggregate(&assembly, config)?;
    let aggregated = lap();
    cooked.cook_proxy(&assembly, proxy, PROXY_LEVELS)?;
    cooked.cook_cards(&assembly, CARD_WOOD_ERROR_M)?;
    Ok((cooked, [grown, assembled, aggregated, lap()]))
}

/// Cook grown plants: each (species, age, seed) grows by its rules and is
/// assembled from `parts`, then cooked like any recipe tree. Age changes the
/// counts and placement of parts, never their geometry.
pub fn cook_grown(variants: &[(crate::plant_growth::Species, u32, u64)], parts: &crate::plant_growth_assembly::Parts,
    look: crate::plant_growth_assembly::Look, cache: Option<&Path>) -> Result<Vec<Cooked>, String> {
    // A grown limb carries far more parts than a recipe branch: give each
    // group the proxy's working memory.
    let (config, proxy) = (grown_aggregate_config(), grown_config(proxy_config()));
    let limits = crate::plant_growth_assembly::limits();
    crate::par::scope(|scope| {
        let _ = scope;
        variants.iter().map(|&(species, age, seed)| (|| -> Result<Cooked, String> {
            let started = web_time::Instant::now();
            let cook = || cook_grown_stages(species, age, seed, parts, look).map(|(c, _)| c);
            let (plant, loaded) = match cache {
                Some(dir) => {
                    // The growth and assembly code is part of the cook code key.
                    let what = format!("grown v{GROWN_ASSEMBLY_VERSION} {species:?} {age} {seed} {look:?} {:?} {config:?} {proxy:?} {PROXY_LEVELS} {limits:?}",
                        parts.stems.iter().chain(std::iter::once(&parts.collar)).chain(&parts.tufts).map(|p| (p.id, p.vertices.len(), p.indices.len())).collect::<Vec<_>>());
                    CookedPlant::cached(dir, &what, cook)?
                }
                None => (cook()?, false),
            };
            Ok(Cooked { plant, loaded, millis: started.elapsed().as_secs_f64() * 1000.0 })
        })()).collect()
    })
}

/// Cook grass into the same shared source/voxel/articulated asset contract as
/// woody species. No runtime meadow buffers or grass-only residency are created.
/// Geometry is explicit ribbon blades; voxel optics derive from those surfaces.
pub fn cook_meadow_variants(variants:&[(u64,f32)],cache:Option<&Path>)->Result<Vec<Cooked>,String> {
    use crate::foliage_assembly::{self,Parameters,Limits,MeadowBladeBudget};
    let config=Config {reference_cell_size:0.025,triangle_refinements:true,..Config::default()};
    let proxy=Config {reference_cell_size:0.025,..config};
    let budget=MeadowBladeBudget::Blades120;
    variants.iter().map(|&(seed,season)| {
        let started=web_time::Instant::now();
        let mut parameters=Parameters::meadow_patch(seed);parameters.season=season;
        let cook=|| {
            let assembly=foliage_assembly::generate_meadow_patch_budget(parameters,budget,Limits::meadow_patch())?;
            let mut plant=CookedPlant::cook_aggregate(&assembly,config)?;
            plant.cook_proxy(&assembly,proxy,5)?;Ok(plant)
        };
        let (plant,loaded)=match cache {
            Some(path)=>CookedPlant::cached(path,&format!("unified meadow {parameters:?} {budget:?} {config:?} {proxy:?} levels5"),cook)?,
            None=>(cook()?,false),
        };
        Ok(Cooked {plant,loaded,millis:started.elapsed().as_secs_f64()*1000.})
    }).collect()
}

/// Nine reusable patches per world cell; the runtime sees one cell root.
pub const MEADOW_CELL_SIZE: f32 = 1.5;
pub fn cook_meadow_cells(variants:&[(u64,f32)],cache:Option<&Path>)->Result<Vec<Cooked>,String> {
    use crate::foliage_assembly::{self,Parameters,Limits,MeadowBladeBudget};
    // Keep the same total ribbon width but spread it across finer blades.
    let budget = MeadowBladeBudget::Blades180;
    let config=Config {reference_cell_size:0.04,triangle_refinements:true,..Config::default()};
    variants.iter().map(|&(seed,season)| {
        let started=web_time::Instant::now();
        let mut parameters=Parameters::meadow_patch(seed);parameters.season=season;
        let cook=|| {
            let source=foliage_assembly::generate_meadow_patch_budget(parameters,budget,Limits::meadow_patch())?;
            // Patches sit jittered within their third of the cell, each at
            // its own turn: on the bare 0.5 m lattice the patches' feathered
            // edges lined up into stripes across the whole field from above
            // (Joep, playtest 4). Each patch is uniform over its whole third
            // (+-0.25 m): a uniform jitter as wide as the 0.5 m spacing cancels
            // that lattice's frequency and its harmonics exactly, where the
            // earlier +-0.15 m left half of it (measured lattice at 4-7x noise
            // with variants and turns on).
            let unit=|i:u64,k:u64|{let mut z=seed^(i<<32)^k.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                z=(z^(z>>30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);z=(z^(z>>27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                ((z^(z>>31))>>40) as f32/16_777_216.0};
            let members=(0..9).map(|i|crate::vegetation_cell::Placement {id:i+1,
                rest:Mat4::from_rotation_translation(glam::Quat::from_rotation_y(unit(i,1)*std::f32::consts::TAU),
                    Vec3::new((i%3)as f32*0.5-0.5+(unit(i,2)-0.5)*0.5,0.,(i/3)as f32*0.5-0.5+(unit(i,3)-0.5)*0.5))}).collect::<Vec<_>>();
            let cell=crate::vegetation_cell::compose(seed,&source,&members,Limits {max_branches:64,max_instances:members.len()*budget.blades(),..Limits::default()})?;
            let mut plant=CookedPlant::cook_aggregate(&cell,config)?;
            plant.cook_proxy(&cell,config,7)?;Ok(plant)
        };
        let (plant,loaded)=match cache {
            Some(path)=>CookedPlant::cached(path,&format!("meadow cell 3x3 stratified {parameters:?} {budget:?} {config:?} levels7"),cook)?,
            None=>(cook()?,false),
        };
        Ok(Cooked {plant,loaded,millis:started.elapsed().as_secs_f64()*1000.})
    }).collect()
}

/// Wood of the card tier is cut at this error (metres); its foliage is cards.
pub const CARD_WOOD_ERROR_M: f32 = 0.03;

/// Each (recipe, seed) variant as cards (plant_mesh_lod): the middle
/// distance's mesh, between the full trees and the proxies. With `cache`,
/// loaded like the plants.
pub fn cook_cards(variants: &[(WoodyRecipe, u64)], cache: Option<&Path>) -> Result<Vec<PlantCards>, String> {
    crate::par::scope(|scope| {
        let jobs: Vec<_> = variants.iter().map(|(recipe, seed)| scope.spawn(move || -> Result<PlantCards, String> {
            let cook = || {
                let assembly = plant_recipe::build(recipe, BuildOptions::new(*seed), plant_recipe::recipe_limits())?;
                PlantCards::cook(&assembly, CARD_WOOD_ERROR_M)
            };
            match cache {
                Some(dir) => Ok(PlantCards::cached(dir, &format!("{recipe:?} {:?} {:?} {CARD_WOOD_ERROR_M}",
                    BuildOptions::new(*seed), plant_recipe::recipe_limits()), cook)?.0),
                None => cook(),
            }
        })).collect();
        jobs.into_iter().map(|job| job.join().map_err(|_| "card cook panicked".to_string())?).collect()
    })
}

/// One tree: its foot, turn about +Y, uniform scale and cooked variant.
/// Compatibility name for the shared vegetation placement contract.
pub type Tree = crate::foliage_runtime::RootPlacement;

/// Put `trees` into `scene`: the first `full` as full assemblies, the rest
/// as whole-plant proxies (pass them nearest first). `policy` sets the
/// screen error of both. Stable plant ids are the trees' indices + 1.
pub fn plant(scene: &mut Scene, variants: &[CookedPlant], trees: &[Tree], full: usize, policy: Policy) -> Result<AttachmentReport, String> {
    if trees.is_empty() { return Ok(AttachmentReport::default()); }
    if let Some(tree) = trees.iter().find(|t| t.variant >= variants.len()) {
        return Err(format!("recipe forest variant {} of {}", tree.variant, variants.len()));
    }
    let full = full.min(trees.len());
    let mut vegetation = SceneVegetation::new(scene, limits(variants, full))?;
    for (i, tree) in trees[..full].iter().enumerate() { vegetation.append(&variants[tree.variant], instance(i, tree))?; }
    for (i, tree) in trees[full..].iter().enumerate() {
        vegetation.append_proxy(&variants[tree.variant], instance(full + i, tree))?;
    }
    vegetation.finish_aggregate(policy)
}

static VIRTUAL_MEMBERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Full plants as virtual members (vegetation_asset AttachLimits): a game's
/// choice (set_virtual_members), or KERN_VIRTUAL_MEMBERS=1/0 to force it.
pub fn virtual_members() -> bool {
    match crate::switches::VIRTUAL_MEMBERS.var().as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => VIRTUAL_MEMBERS.load(std::sync::atomic::Ordering::Relaxed),
    }
}

/// Turn virtual members on for plants planted from now on.
pub fn set_virtual_members(on: bool) { VIRTUAL_MEMBERS.store(on, std::sync::atomic::Ordering::Relaxed); }

fn limits(variants: &[CookedPlant], full: usize) -> AttachLimits {
    let branches = variants.iter().map(|c| c.stats().branches).max().unwrap_or(64);
    // KERN_VIRTUAL_MEMBERS=1: placements as shared templates composed with
    // their branch pose on the GPU (docs/log/foliage-assemblies-plan.md).
    let virtual_members = virtual_members();
    let mut limits = AttachLimits { virtual_members, max_poses: branches.max(64) * full.max(4),
        max_primitive_instances: crate::part_wind::MAX_ATTACHMENTS, ..Default::default() };
    limits.pack.max_instances = limits.max_poses.min(crate::foliage_volume_data::MAX_INSTANCES);
    // Every variant brings its branch volumes and its proxy: a mixed forest
    // of six species needs more than the default 256.
    let assets: usize = variants.iter().map(|c| c.stats().volume_assets + 1).sum();
    limits.pack.max_assets = limits.pack.max_assets.max(assets);
    limits.fit_voxels(variants.iter());
    limits
}

fn root(t: &Tree) -> Mat4 {
    Mat4::from_scale_rotation_translation(Vec3::splat(t.scale), Quat::from_rotation_arc(Vec3::Y,t.up)*Quat::from_rotation_y(t.yaw), t.pos)
}

fn instance(i: usize, t: &Tree) -> PlantInstance {
    PlantInstance { id: i as u64 + 1, generation: 0, root: root(t), category: GeometryCategory::Trees }
}

/// Legacy CPU-assigned detail pool (not GPU assembly streaming): every
/// tree is its whole-plant proxy, and a fixed pool of full assemblies (`slots`
/// per variant) moves to the trees nearest the cameras, hiding their proxies
/// (Renderer::move_plant, set_plant_proxies). A full tree still picks
/// per frame on the GPU between its branches and its own voxels.
pub struct Pool {
    trees: Vec<Tree>,
    proxy_templates: Vec<Option<(Tree, crate::foliage_volume_data::GpuTree, GpuInstance)>>,
    proxy_owners: Vec<u32>,
    slot_scales: Vec<f32>,
    slots: Vec<Slot>,
    /// Forest volume index of tree 0's proxy; the rest follow in order.
    first_proxy: u32,
    by_variant: Vec<Vec<usize>>,
    last: Vec<Vec3>,
    cards: Option<Cards>,
    /// Trees whose proxies are hidden now (a full slot or a card stands there).
    hidden: std::collections::HashMap<usize, ProxyShow>,
}

struct Slot { variant: usize, plant: MovablePlant, tree: Option<usize> }

/// The card tier (add_cards): a fixed set of card instances per variant that
/// Pool::update gives to the nearest trees past the full slots, within `radius`.
struct Cards {
    meshes: Vec<crate::scene::MeshRef>,
    first: usize,
    slots: Vec<(usize, Option<usize>)>,
    radius: f32,
}

/// Where unused card instances wait: far below any ground, outside every view.
const PARKED: Vec3 = Vec3::new(0.0, -100_000.0, 0.0);

fn card_instance(mesh: &crate::scene::MeshRef, root: Mat4) -> GpuInstance {
    let xf = Affine3A::from_mat4(root);
    let c = xf.transform_point3(Vec3::from_slice(&mesh.sphere[..3]));
    let scale = xf.matrix3.x_axis.length().max(xf.matrix3.y_axis.length()).max(xf.matrix3.z_axis.length());
    let r = root.transpose();
    let mut instance = GpuInstance { rows: [r.x_axis.to_array(), r.y_axis.to_array(), r.z_axis.to_array()],
        sphere: [c.x, c.y, c.z, mesh.sphere[3] * scale], first_cluster: mesh.first_cluster, cluster_count: mesh.cluster_count, scale,
        // The tree's proxy casts its shadow (ProxyShow::ShadowOnly).
        flags: crate::scene::NO_SHADOW };
    instance.set_category(GeometryCategory::Trees);
    instance
}

/// Add the card tier to `pool`: `cards` (one per variant, cook_cards) into
/// `scene` as `per_variant` card instances each, which Pool::update gives to
/// the trees nearest the cameras past the full slots, within `radius_m`,
/// hiding their proxies. Call before the renderer is built.
pub fn add_cards(scene: &mut Scene, pool: &mut Pool, cards: &[PlantCards], per_variant: usize, radius_m: f32) -> Result<(), String> {
    if cards.len() != pool.by_variant.len() { return Err(format!("{} card sets for {} variants", cards.len(), pool.by_variant.len())); }
    let mut meshes = Vec::new();
    for (v, c) in cards.iter().enumerate() {
        let layer = scene.add_atlas(&format!("recipe forest cards {v}"), c.atlas.clone(), c.columns);
        let materials: Vec<u32> = c.materials(layer).into_iter().map(|m| scene.add_material(m)).collect();
        let mesh = scene.add_mesh(&c.mesh_with_materials(&materials));
        let m = &scene.meshes[mesh];
        meshes.push(crate::scene::MeshRef { first_cluster: m.first_cluster, cluster_count: m.cluster_count, sphere: m.sphere });
    }
    let first = scene.instances.len();
    let mut slots = Vec::new();
    for (v, mesh) in meshes.iter().enumerate() {
        for _ in 0..per_variant.min(pool.by_variant[v].len()) {
            scene.instances.push(card_instance(mesh, Mat4::from_translation(PARKED)));
            slots.push((v, None));
        }
    }
    pool.cards = Some(Cards { meshes, first, slots, radius: radius_m });
    Ok(())
}

/// The members of `members` nearest `points`, at most `count`, within
/// `radius` and not in `skip`.
/// Distance factor a tree already in a tier gets when that tier is chosen
/// again: a newcomer must be over 15 % nearer to take its place.
const STICKY: f32 = 0.87;

fn nearest(trees: &[Tree], members: &[usize], points: &[Vec3], count: usize, radius: f32, skip: &std::collections::HashSet<usize>,
    held: &std::collections::HashSet<usize>) -> Vec<usize> {
    let mut near: Vec<(f32, usize)> = members.iter().filter(|i| !skip.contains(i)).map(|&i| (points.iter()
        .map(|p| p.distance_squared(trees[i].pos)).fold(f32::INFINITY, f32::min)
        * if held.contains(&i) { STICKY * STICKY } else { 1.0 }, i)).filter(|&(d, _)| d <= radius * radius).collect();
    let count = count.min(near.len());
    if count < near.len() { near.select_nth_unstable_by(count, |a, b| a.0.total_cmp(&b.0)); }
    near.truncate(count);
    near.into_iter().map(|(_, i)| i).collect()
}

/// Pool statistics for logs and tests. `slots` can be fewer than asked:
/// plant_streamed fits the pool to the renderer's budgets.
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct PoolStats { pub slots: usize, pub placed: usize, pub moved: usize }

/// Put `trees` into `scene` as proxies, plus `slots` full assemblies per
/// variant that Pool::update gives to the trees nearest the cameras. Each
/// slot is built at its variant's largest scale (moves may
/// only shrink it) on that variant's first tree, so pass trees nearest first.
pub fn plant_streamed(scene: &mut Scene, variants: &[CookedPlant], trees: &[Tree], slots: usize,
    policy: Policy) -> Result<(AttachmentReport, Pool), String> {
    plant_streamed_reserved(scene, variants, trees, slots, policy, 0)
}

/// Reserve spare whole-plant instance slots for relocating a forest without
/// rebuilding shaders, geometry or view resources. Unused slots are parked.
pub fn plant_streamed_reserved(scene: &mut Scene, variants: &[CookedPlant], trees: &[Tree], slots: usize,
    policy: Policy, spare: usize) -> Result<(AttachmentReport, Pool), String> {
    if trees.is_empty() { return Err("a streamed recipe forest needs trees".into()); }
    if let Some(tree) = trees.iter().find(|t| t.variant >= variants.len()) {
        return Err(format!("recipe forest variant {} of {}", tree.variant, variants.len()));
    }
    // The pool's members and branch volumes share the renderer's fixed
    // budgets (part wind attachments, view groups): past them, the variant
    // with the most members gives up a slot until the pool fits.
    let counts: Vec<usize> = (0..variants.len()).map(|v| trees.iter().filter(|t| t.variant == v).count()).collect();
    let mut per: Vec<usize> = counts.iter().map(|&n| slots.min(n)).collect();
    let total = |per: &[usize], cost: &dyn Fn(&CookedPlant) -> usize| per.iter().zip(variants).map(|(&n, c)| n * cost(c)).sum::<usize>();
    // Virtual members keep no attachment per placement.
    let members = |c: &CookedPlant| if virtual_members() { 0 } else { c.stats().placements };
    while total(&per, &members) > crate::part_wind::MAX_ATTACHMENTS
        || total(&per, &|c| c.stats().volume_assets) > crate::voxel_forest::MAX_VIEW_GROUPS {
        let worst = (0..per.len()).filter(|&v| per[v] > 0)
            .max_by_key(|&v| per[v] * variants[v].stats().volume_assets.max(members(&variants[v]))).ok_or("not one full plant fits the renderer")?;
        per[worst] -= 1;
    }
    let mut slot_scales = vec![0.0; variants.len()];
    let mut built = Vec::new();
    for (variant, &n) in per.iter().enumerate() {
        let Some(first) = trees.iter().find(|t| t.variant == variant) else { continue; };
        let scale = trees.iter().filter(|t| t.variant == variant).map(|t| t.scale).fold(0.0, f32::max);
        let scale = scale * if spare > 0 { 1.25 } else { 1.0 };
        slot_scales[variant] = scale;
        for _ in 0..n { built.push(Tree { scale, ..*first }); }
    }
    let mut reserved = trees.to_vec();
    reserved.extend((0..spare).map(|_| Tree { pos: PARKED, ..trees[0] }));
    let mut vegetation = SceneVegetation::new(scene, limits(variants, built.len()))?;
    let mut pool = Vec::with_capacity(built.len());
    for (k, tree) in built.iter().enumerate() {
        let handle = vegetation.append(&variants[tree.variant], instance(reserved.len() + k, tree))?;
        pool.push(Slot { variant: tree.variant, plant: handle.movable, tree: None });
    }
    for (i, tree) in reserved.iter().enumerate() { vegetation.append_proxy(&variants[tree.variant], instance(i, tree))?; }
    let report = vegetation.finish_aggregate(policy)?;
    let first_proxy = report.volume_instances as u32;
    // Reserved slots must not enlarge the canopy's height/mass envelope.
    for v in &mut scene.voxel_forest.as_mut().ok_or("missing packed forest")?.instances[first_proxy as usize+trees.len()..] {
        v.bounds_min[3]=ProxyShow::Hidden as u32 as f32;
        scene.instances[v.meta[0] as usize].flags=0;
    }
    let proxies = &scene.voxel_forest.as_ref().ok_or("missing packed forest")?.instances[first_proxy as usize..];
    let proxy_owners = proxies.iter().map(|t| t.meta[0]).collect();
    let proxy_templates = (0..variants.len()).map(|v| trees.iter().position(|t| t.variant == v)
        .map(|i| (trees[i], proxies[i], scene.instances[proxies[i].meta[0] as usize]))).collect();
    Ok((report, Pool { trees: trees.to_vec(), proxy_templates, proxy_owners, slot_scales, slots: pool, first_proxy, last: Vec::new(), cards: None, hidden: Default::default(),
        by_variant: (0..variants.len()).map(|v| (0..trees.len()).filter(|&i| trees[i].variant == v).collect()).collect() }))
}

/// Move an immutable proxy template. The transformed AABB is conservative;
/// the inverse transform still addresses exactly the same shared voxel asset.
fn relocated_proxy(template: &(Tree, crate::foliage_volume_data::GpuTree, GpuInstance), tree: &Tree,
    owner: u32) -> (crate::foliage_volume_data::GpuTree, GpuInstance) {
    let (old, mut volume, mut source) = *template;
    let delta = root(tree) * root(&old).inverse();
    let inverse = crate::foliage_volume_data::matrix(volume.inverse) * delta.inverse();
    volume.inverse = [inverse.row(0).to_array(), inverse.row(1).to_array(), inverse.row(2).to_array()];
    let lo = Vec3::from_slice(&volume.bounds_min);
    let hi = Vec3::from_slice(&volume.bounds_max);
    let mut a = Vec3::splat(f32::INFINITY);
    let mut b = Vec3::splat(f32::NEG_INFINITY);
    for k in 0..8 {
        let p = delta.transform_point3(Vec3::new(if k&1==0 {lo.x}else{hi.x}, if k&2==0 {lo.y}else{hi.y}, if k&4==0 {lo.z}else{hi.z}));
        a = a.min(p); b = b.max(p);
    }
    volume.bounds_min = a.extend(0.0).to_array();
    volume.bounds_max = b.extend(0.0).to_array();
    volume.meta[0] = owner;
    let transform = delta * crate::foliage_volume_data::matrix(source.rows);
    source.rows = [transform.row(0).to_array(), transform.row(1).to_array(), transform.row(2).to_array()];
    source.sphere = delta.transform_point3(Vec3::from_slice(&source.sphere)).extend(source.sphere[3] * tree.scale / old.scale).to_array();
    source.scale = tree.scale;
    (volume, source)
}

impl Pool {
    /// Replace placements atomically before drawing. False means capacity,
    /// species or scale requires a real rebuild; no partial writes are made.
    pub fn replace_trees(&mut self, renderer: &Renderer, gpu: &Gpu, trees: Vec<Tree>) -> Result<bool, String> {
        if trees.len() > self.proxy_owners.len() || trees.iter().any(|t|
            !t.pos.is_finite() || !t.yaw.is_finite() || !t.scale.is_finite() || t.scale < 1e-4 ||
            self.proxy_templates.get(t.variant).is_none_or(|v| v.is_none()) ||
            t.scale > self.slot_scales.get(t.variant).copied().unwrap_or(0.0)) { return Ok(false); }
        if self.by_variant.iter().enumerate().any(|(v,_)| trees.iter().filter(|t| t.variant == v).count() < self.slots.iter().filter(|s| s.variant == v).count()) { return Ok(false); }
        let fallback = self.proxy_templates.iter().flatten().next().ok_or("no proxy template")?;
        let mut volumes = Vec::with_capacity(self.proxy_owners.len());
        let mut sources = Vec::with_capacity(self.proxy_owners.len());
        for (i, &owner) in self.proxy_owners.iter().enumerate() {
            let (mut volume, mut source) = if let Some(tree) = trees.get(i) {
                relocated_proxy(self.proxy_templates[tree.variant].as_ref().unwrap(), tree, owner)
            } else { relocated_proxy(fallback, &Tree {pos: PARKED, ..fallback.0}, owner) };
            if i >= trees.len() { volume.bounds_min[3] = ProxyShow::Hidden as u32 as f32; source.flags = 0; }
            volumes.push(volume); sources.push(source);
        }
        renderer.replace_plant_proxy_instances(gpu, self.first_proxy, &volumes, &sources)?;
        self.trees = trees;
        self.by_variant = (0..self.proxy_templates.len()).map(|v| (0..self.trees.len()).filter(|&i| self.trees[i].variant == v).collect()).collect();
        self.reset();
        Ok(true)
    }
    /// Forget where the slots stand, for a renderer built anew from the
    /// scene: the next update places every slot again.
    pub fn reset(&mut self) {
        for slot in &mut self.slots { slot.tree = None; }
        if let Some(cards) = &mut self.cards { for slot in &mut cards.slots { slot.1 = None; } }
        self.last.clear();
        self.hidden.clear();
    }

    /// Give each variant's slots to its trees nearest `points` (the cameras).
    /// Call before the first frame: until then slots stand unplaced. Slots
    /// on trees still wanted stay; a slot moves only when a nearer tree needs
    /// it. Cheap when the cameras stand still.
    pub fn update(&mut self, renderer: &Renderer, gpu: &Gpu, points: &[Vec3]) -> Result<PoolStats, String> {
        let mut stats = PoolStats { slots: self.slots.len(), placed: self.slots.iter().filter(|s| s.tree.is_some()).count(), moved: 0 };
        let still = points.len() == self.last.len() && points.iter().zip(&self.last).all(|(a, b)| a.distance(*b) < 1.0);
        if still || points.is_empty() { return Ok(stats); }
        self.last = points.to_vec();
        for (variant, members) in self.by_variant.iter().enumerate() {
            let mine: Vec<usize> = (0..self.slots.len()).filter(|&k| self.slots[k].variant == variant).collect();
            if mine.is_empty() { continue; }
            // O(trees): the nearest few by selection, not a full sort. A tree
            // already full counts as STICKY nearer, so one at the edge of the
            // set does not flip between full and card at every camera metre.
            let held: std::collections::HashSet<usize> = mine.iter().filter_map(|&k| self.slots[k].tree).collect();
            let mut near: Vec<(f32, usize)> = members.iter().map(|&i| (points.iter()
                .map(|p| p.distance_squared(self.trees[i].pos)).fold(f32::INFINITY, f32::min)
                * if held.contains(&i) { STICKY * STICKY } else { 1.0 }, i)).collect();
            let count = mine.len().min(near.len());
            if count < near.len() { near.select_nth_unstable_by(count, |a, b| a.0.total_cmp(&b.0)); }
            near.truncate(count);
            let wanted: Vec<usize> = near.iter().map(|&(_, i)| i).collect();
            let mut free: Vec<usize> = mine.iter().copied().filter(|&k| self.slots[k].tree.is_none_or(|t| !wanted.contains(&t))).collect();
            // Unplaced slots are taken first (pop from the back).
            free.sort_by_key(|&k| std::cmp::Reverse(self.slots[k].tree.is_some()));
            for tree in wanted {
                if mine.iter().any(|&k| self.slots[k].tree == Some(tree)) { continue; }
                let Some(k) = free.pop() else { break; };
                let slot = &mut self.slots[k];
                renderer.move_plant(gpu, &slot.plant, root(&self.trees[tree]))?;
                slot.tree = Some(tree);
                stats.moved += 1;
            }
        }
        let full: std::collections::HashSet<usize> = self.slots.iter().filter_map(|s| s.tree).collect();
        let mut wanted: std::collections::HashMap<usize, ProxyShow> = full.iter().map(|&t| (t, ProxyShow::Hidden)).collect();
        // Cards: the nearest trees past the full ones, within the radius. A
        // card stays on a tree still wanted; freed cards take the new ones.
        if let Some(cards) = &mut self.cards {
            let mut moved = false;
            for (variant, members) in self.by_variant.iter().enumerate() {
                let mine: Vec<usize> = (0..cards.slots.len()).filter(|&k| cards.slots[k].0 == variant).collect();
                if mine.is_empty() { continue; }
                let held: std::collections::HashSet<usize> = mine.iter().filter_map(|&k| cards.slots[k].1).collect();
                let near = nearest(&self.trees, members, points, mine.len(), cards.radius, &full, &held);
                let mut free: Vec<usize> = mine.iter().copied().filter(|&k| cards.slots[k].1.is_none_or(|t| !near.contains(&t))).collect();
                for &tree in &near {
                    if mine.iter().any(|&k| cards.slots[k].1 == Some(tree)) { continue; }
                    let Some(k) = free.pop() else { break; };
                    cards.slots[k].1 = Some(tree);
                    moved = true;
                }
                for k in free { if cards.slots[k].1.take().is_some() { moved = true; } }
            }
            // Cards cast no shadow: their proxies keep casting, as every
            // other non-full tree's does.
            wanted.extend(cards.slots.iter().filter_map(|s| s.1).map(|t| (t, ProxyShow::ShadowOnly)));
            if moved {
                let instances: Vec<GpuInstance> = cards.slots.iter().map(|&(v, tree)| card_instance(&cards.meshes[v],
                    tree.map_or(Mat4::from_translation(PARKED), |t| root(&self.trees[t])))).collect();
                renderer.update_instances(gpu, cards.first, &instances)?;
            }
        }
        // Proxies hide where a full tree or a card stands, and show again
        // where none does, in one call (no frame without either).
        let mut changes: Vec<(u32, ProxyShow)> = wanted.iter().filter(|(t, s)| self.hidden.get(t) != Some(s))
            .map(|(&t, &s)| (self.first_proxy + t as u32, s)).collect();
        changes.extend(self.hidden.keys().filter(|t| !wanted.contains_key(t)).map(|&t| (self.first_proxy + t as u32, ProxyShow::Shown)));
        renderer.set_plant_proxies(gpu, &changes)?;
        self.hidden = wanted;
        stats.placed = self.slots.iter().filter(|s| s.tree.is_some()).count();
        Ok(stats)
    }
}

/// The renderer policy for a recipe forest in a game: ordinary screen-error
/// cluster LOD, sampled optics, proxies at Policy's defaults.
pub fn game_policy() -> Policy {
    // Branch groups take their voxels at up to 32 px of spatial error. The
    // screen-error triangle cut thins sprays as they shrink (forest_ladder
    // spruce: 84 % of the source's cover at 40 m, 50 % at 80 m with 8 px);
    // the voxels keep their measured coverage, and since shade lights them
    // like the leaves (VOXEL_SURFACE) their tone too: 40-300 m within 96-105 %
    // cover and 99-106 % tone for spruce and birch, grove 51 -> 19 ms.
    Policy { max_error_pixels: 32.0, allow_sampled_optics: true, measured_source_cuts: false, ..Default::default() }
}

#[cfg(test)]
mod streaming_tests {
    use super::*;
    use bytemuck::Zeroable;

    #[test]
    fn relocated_proxy_keeps_local_samples_owner_and_asset() {
        let old = Tree {up:Vec3::Y,pos:Vec3::new(100.0,20.0,-30.0),yaw:0.7,scale:1.3,variant:0};
        let inv = root(&old).inverse();
        let transform = root(&old);
        let mut volume = crate::foliage_volume_data::GpuTree::zeroed();
        volume.inverse = [inv.row(0).to_array(), inv.row(1).to_array(), inv.row(2).to_array()];
        volume.meta = [9,12,6,u32::MAX];
        let mut lo=Vec3::splat(f32::INFINITY); let mut hi=Vec3::splat(f32::NEG_INFINITY);
        let points:Vec<_>=(0..8).map(|k| Vec3::new(if k&1==0 {-2.0}else{2.0}, if k&2==0 {0.0}else{14.0}, if k&4==0 {-3.0}else{3.0})).collect();
        for p in &points {let w=transform.transform_point3(*p);lo=lo.min(w);hi=hi.max(w);}
        volume.bounds_min=lo.extend(0.0).to_array();volume.bounds_max=hi.extend(0.0).to_array();
        let source=GpuInstance {rows:[transform.row(0).to_array(),transform.row(1).to_array(),transform.row(2).to_array()],sphere:old.pos.extend(10.0).to_array(),scale:old.scale,..GpuInstance::zeroed()};
        for yaw in [-2.0,0.0,1.7] {for scale in [0.2,1.0,2.0] {
            let new=Tree {pos:Vec3::new(-400.0,50.0,190.0),yaw,scale,..old};
            let (v,s)=relocated_proxy(&(old,volume,source),&new,47);
            assert_eq!(v.meta,[47,12,6,u32::MAX]);
            for p in &points {
                let w=root(&new).transform_point3(*p);
                assert!(crate::foliage_volume_data::matrix(v.inverse).transform_point3(w).distance(*p)<0.001);
                assert!((w-Vec3::from_slice(&v.bounds_min)).min_element()>-0.001);
                assert!((Vec3::from_slice(&v.bounds_max)-w).min_element()>-0.001);
                assert!(crate::foliage_volume_data::matrix(s.rows).transform_point3(*p).distance(w)<0.001);
            }
        }}
    }
}

#[cfg(test)]
mod fine_cell_probe {
    /// Cook statistics of a young swiss spruce's branch voxels per level, at
    /// the default finest cell and at KERN_BRANCH_CELL_M (diagnostic, prints):
    /// KERN_BRANCH_CELL_M=0.0375 cargo test --release -p render --lib fine_cell_probe -- --ignored --nocapture
    #[test]
    #[ignore]
    fn branch_voxel_levels() {
        let parts = crate::plant_growth_assembly::Parts::for_look(&crate::plant_growth_assembly::Look::norway_spruce());
        let (plant, ms) = super::cook_grown_stages(crate::plant_growth::Species::norway_spruce(), crate::switches::PROBE_AGE.parse().unwrap_or(12), 1, &parts,
            crate::plant_growth_assembly::Look::norway_spruce()).unwrap();
        println!("cell env {:?} bricks {:?}, cook ms {ms:?}", crate::switches::BRANCH_CELL_M.get(), crate::switches::BRANCH_BRICKS.get());
        let mut rows: std::collections::BTreeMap<u32, (f32, usize, f64, f64, f64, f64, usize)> = Default::default();
        for asset in plant.voxel_assets() {
            for level in &asset.levels {
                let key = (level.cell_size * 1e5).round() as u32;
                let row = rows.entry(key).or_insert((level.cell_size, 0, 0.0, 0.0, 0.0, 0.0, 0));
                row.6 += 1;
                for v in &level.voxels {
                    let a = f64::from(v.surface_area);
                    let luma = 0.2126 * f64::from(v.albedo[0]) + 0.7152 * f64::from(v.albedo[1]) + 0.0722 * f64::from(v.albedo[2]);
                    row.1 += 1; row.2 += a; row.3 += luma * a;
                    row.4 += f64::from(v.directional_area.iter().copied().fold(0.0f32, f32::max)) / f64::from(level.cell_size).powi(3);
                    row.5 += f64::from(v.leaf_fraction);
                }
            }
        }
        // Page sizes as the GPU forest would hold them (foliage_pages.rs).
        let world = [crate::foliage_population::WorldRoot { id: 1, placement: crate::foliage_runtime::RootPlacement { up: glam::Vec3::Y, pos: glam::Vec3::ZERO, yaw: 0., scale: 1., variant: 0 } }];
        let mut scene = crate::Scene::default();
        match crate::foliage_runtime::plant_population(&mut scene, std::slice::from_ref(&plant), &world, 4, 65_536, crate::aggregate_lod::Policy { allow_sampled_optics: true, max_coverage_error: 1., max_color_error: 1., ..Default::default() }) {
            Ok(_) => {
                let forest = scene.voxel_forest.as_ref().unwrap();
                let mut pages: std::collections::BTreeMap<u32, (f32, usize, [usize; 4])> = Default::default();
                for id in 0..forest.levels.len() {
                    let (cell, words) = crate::foliage_pages::VoxelPage::cook(forest, id).unwrap().grouped().sizes();
                    let row = pages.entry((cell * 1e5).round() as u32).or_insert((cell, 0, [0; 4]));
                    row.1 += 1; for i in 0..4 { row.2[i] += words[i]; }
                }
                for (_, (cell, n, w)) in pages {
                    println!("pages cell {cell:.4} m: {n:4} pages, directory {:9} words, brick records {:9} words, splat bricks {:9} words, cells {:8} ({:.1} MB index, {:.1} MB cells)",
                        w[0], w[1], w[2], w[3], (w[0] + w[1] + w[2]) as f64 * 4.0 / 1048576.0, w[3] as f64 * 128.0 / 1048576.0);
                }
            }
            Err(e) => println!("plant_population failed: {e}"),
        }
        for (_, (cell, n, area, luma, sigma, leaf, assets)) in rows {
            println!("cell {cell:.4} m: assets {assets:4} voxels {n:8} area {area:9.2} m2 albedo luma {:.4} mean max-sigma {:.1}/m leaf {:.3}",
                luma / area.max(1e-12), sigma / n.max(1) as f64, leaf / n.max(1) as f64);
        }
    }
}

#[cfg(test)]
mod voxel_cells {
    /// What cells each grown species' voxels have: the proxy, the root and
    /// the branch groups. `cargo test --release -p render --lib voxel_cells -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn print() {
        use crate::{plant_growth::Species, plant_growth_assembly::{Look, Parts}};
        for (name, species, look) in [("spruce", Species::norway_spruce(), Look::norway_spruce()), ("pine", Species::jeffrey_pine(), Look::jeffrey_pine()),
            ("birch", Species::silver_birch(), Look::silver_birch()), ("oak", Species::english_oak(), Look::english_oak())] {
            let (plant, _) = super::cook_grown_stages(species, 55, 1, &Parts::for_look(&look), look).unwrap();
            let levels = |a: &crate::foliage_voxel::VoxelAsset| a.levels.iter().map(|l| format!("{:.3}m:{}", l.cell_size, l.voxels.len())).collect::<Vec<_>>().join(" ");
            println!("{name} proxy  {}", plant.proxy().map(levels).unwrap_or_default());
            let assets: Vec<_> = plant.voxel_assets().collect();
            println!("{name} root   {}", levels(assets[0]));
            let policy = crate::aggregate_lod::Policy { max_error_pixels: 1., allow_sampled_optics: true, measured_source_cuts: false, proxy_pixels: 1., proxy_pixels_from: 0., ..Default::default() };
            println!("{name} evidence {:?}", plant.selection_evidence(policy));
            let recipe = plant.shared_selection_recipe(policy).unwrap();
            println!("{name} recipe nodes {} of which root direct {}", recipe.nodes.len(), recipe.representations.iter().filter(|r| matches!(r, crate::vegetation_asset::SelectedRepresentation::Voxel { branch: 0, .. })).count());
            {
                const NONE: u32 = u32::MAX;
                let n = &recipe.nodes;
                let mut stack = vec![(0usize, 0usize)];
                let mut by_depth = std::collections::BTreeMap::<usize, Vec<usize>>::new();
                while let Some((i, d)) = stack.pop() {
                    let (first, end) = (n[i].links[0], n[i].links[1]);
                    if first == NONE { continue; }
                    let mut c = first; let mut k = 0;
                    while c != NONE && c < end { stack.push((c as usize, d + 1)); k += 1; c = n[c as usize].links[1]; }
                    by_depth.entry(d).or_default().push(k);
                }
                for (d, v) in by_depth { let max = v.iter().max().unwrap(); let sum: usize = v.iter().sum(); println!("{name} depth {d}: {} parents, children mean {:.1} max {max}", v.len(), sum as f32 / v.len() as f32); }
            }
            let mut by_cell = std::collections::BTreeMap::<u32, (usize, usize, f32)>::new();
            for a in &assets[1..] {
                let (l, b) = (&a.levels[0], a.source_bounds);
                let e = by_cell.entry((l.cell_size * 10000.0) as u32).or_default();
                e.0 += 1; e.1 += l.voxels.len(); e.2 += (0..3).map(|k| b[1][k] - b[0][k]).fold(0.0, f32::max);
            }
            for (cell, (n, voxels, extent)) in by_cell { println!("{name} groups finest {:.4} m: {n} groups, {} voxels each, {:.1} m longest side", cell as f32 / 10000.0, voxels / n, extent / n as f32); }
        }
    }
}
