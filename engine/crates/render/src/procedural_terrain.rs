//! Procedural terrain: no heightmap, no voxels, no stored mesh. The ground
//! is a function (`terrain_field`), and every frame the cameras pick a
//! quadtree of patches (CDLOD) whose cells project to a few pixels. Each
//! patch is one 128-triangle cluster in a reserved pool; a compute pass
//! samples the function into a patch when it first appears, then the
//! normal cluster pipeline culls, rasters, shades and shadows it.
//!
//! ```ignore
//! let pool = procedural_terrain::reserve(&mut scene, 16384, terrain_material, seed, Style::default());
//! let renderer = Renderer::new(&gpu, &scene, &light);
//! let mut terrain = ProceduralTerrain::new(pool, Settings::default());
//! terrain.update(&gpu, &renderer, &[TerrainView::new(&camera, width_px, height_px)])?; // per frame
//! ```
use crate::cluster::{GpuCluster, Vertex};
use crate::scene::{GeometryCategory, GpuInstance, Material, Scene, INSTANCE_CATEGORY_SHIFT};
use crate::tree_impostor::Canopy;
use crate::{forest_field, terrain_field, vegetation_style, world_constraints, Camera, Gpu, Renderer};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;
use std::sync::Mutex;

/// Cells per patch side. 8x8 cells = 128 triangles = one cluster.
pub const CELLS: i32 = 8;
const VERTS: u32 = 81;
/// Instance flag: geometry rewritten at runtime (a dynamic shadow caster).
pub const PROCEDURAL: u32 = 128;

mod layers;
mod slide;
pub(crate) use slide::Batch as Slides;
pub use layers::{ForestBand, GrassProxy, TerrainLayers};

pub(crate) const SHADER: &str = concat!(include_str!("shaders/water_motion.wgsl"), "\n", include_str!("shaders/procedural_terrain.wgsl"));

/// The reserved pool, made by [`reserve`] before the renderer.
#[derive(Clone, Debug)]
pub struct TerrainSpec {
    pub first_instance: u32,
    pub first_cluster: u32,
    pub first_vertex: u32,
    pub capacity: u32,
    pub seed: u32,
    pub style: terrain_field::Style,
    /// Roads and pads the land bends to (none: the bare function).
    pub constraints: Option<std::sync::Arc<world_constraints::World>>,
}

impl TerrainSpec {
    /// The ground at (x, z) for this terrain, constraints included.
    pub fn eval(&self, x: f32, z: f32, cut: f32) -> terrain_field::Sample {
        match &self.constraints {
            Some(w) => w.eval(x, z, cut, self.seed, &self.style),
            None => terrain_field::eval(x, z, cut, self.seed, &self.style),
        }
    }

    /// Ground height under world (x, z) at full detail, for physics.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        match &self.constraints {
            Some(w) => w.height(x, z, self.seed, &self.style),
            None => terrain_field::height(x, z, self.seed, &self.style),
        }
    }
}

/// Bend the scene's procedural terrain to `world`'s roads and pads. Call
/// before the renderer is made, with the spec `reserve` returned.
pub fn constrain(scene: &mut Scene, world: std::sync::Arc<world_constraints::World>) -> TerrainSpec {
    let spec = scene.procedural_terrain.as_mut().expect("reserve the procedural terrain first");
    spec.constraints = Some(world);
    spec.clone()
}

/// How far below the land `sun_heightfield` puts its heights.
pub const FAR_LAND: f32 = 131072.0;

/// Sun visibility baked for `size` metres square around `centre` at `cell`
/// spacing, for terrain shadows past the shadow maps: returns the grid for
/// `Scene::heightfield` and the visibility for `Scene::terrain_sun`. The
/// grid's heights are hidden `FAR_LAND` below the true ones: the coarse
/// samples lie above the finer mesh in places, and the heightfield's ground
/// tests would black out the ground under them. Only what looks far away, a
/// mountain in a lake's reflection (shade.wgsl `land_opens`), adds it back.
/// `constraints` bend the land and give it its regions, as the mesh does.
pub fn sun_heightfield(seed: u32, style: &terrain_field::Style, constraints: Option<&world_constraints::World>, centre: [f32; 2], size: f32, cell: f32, sun: Vec3)
    -> (crate::scene::Heightfield, Vec<f32>) {
    let n = (size / cell).ceil() as usize + 1;
    let origin = [(centre[0] / cell).floor() * cell - (n / 2) as f32 * cell, (centre[1] / cell).floor() * cell - (n / 2) as f32 * cell];
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get());
    let rows = n.div_ceil(threads);
    let mut raw = vec![0.0f32; n * n];
    crate::par::scope(|s| {
        for (k, chunk) in raw.chunks_mut(rows * n).enumerate() {
            s.spawn(move || {
                for (i, h) in chunk.iter_mut().enumerate() {
                    let (x, z) = ((i % n) as f32, (k * rows + i / n) as f32);
                    let (u, v) = (origin[0] + x * cell, origin[1] + z * cell);
                    *h = match constraints {
                        Some(w) => w.eval(u, v, cell, seed, style).pos.y,
                        None => terrain_field::eval(u, v, cell, seed, style).pos.y,
                    };
                }
            });
        }
    });
    let sun_vis = bake_sun(&raw, n, cell, sun);
    (crate::scene::Heightfield { origin, cell, w: n as u32, h: n as u32, heights: raw.iter().map(|h| h - FAR_LAND).collect() }, sun_vis)
}

/// Sun visibility per sample of an n x n height grid: march toward the sun
/// and compare the steepest rise on the way with the sun's elevation, with
/// a few degrees of soft edge so shadows past the shadow maps are not
/// stair-stepped by the grid.
fn bake_sun(raw: &[f32], n: usize, cell: f32, sun: Vec3) -> Vec<f32> {
    let flat = (sun.x * sun.x + sun.z * sun.z).sqrt();
    if sun.y <= 0.0 { return vec![0.0; raw.len()]; }
    if flat < 1e-4 { return vec![1.0; raw.len()]; }
    let (dx, dz, rise) = (sun.x / flat, sun.z / flat, sun.y / flat);
    let top = raw.iter().copied().fold(f32::MIN, f32::max);
    let soft = 0.05f32;
    let sample = |x: f32, z: f32| -> Option<f32> {
        if x < 0.0 || z < 0.0 || x >= (n - 1) as f32 || z >= (n - 1) as f32 { return None; }
        let (ix, iz) = (x as usize, z as usize);
        let (fx, fz) = (x - ix as f32, z - iz as f32);
        let r = |i: usize, j: usize| raw[j * n + i];
        Some((r(ix, iz) * (1.0 - fx) + r(ix + 1, iz) * fx) * (1.0 - fz) + (r(ix, iz + 1) * (1.0 - fx) + r(ix + 1, iz + 1) * fx) * fz)
    };
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get());
    let rows = n.div_ceil(threads);
    let mut vis = vec![1.0f32; n * n];
    crate::par::scope(|s| {
        for (k, chunk) in vis.chunks_mut(rows * n).enumerate() {
            s.spawn(move || {
                for (i, v) in chunk.iter_mut().enumerate() {
                    let (x, z) = ((i % n) as f32, (k * rows + i / n) as f32);
                    let h0 = raw[(k * rows + i / n) * n + i % n];
                    let mut steepest = f32::MIN;
                    // Steps in grid cells; past `top` nothing can block.
                    let mut t = 1.5f32;
                    loop {
                        let Some(h) = sample(x + dx * t, z + dz * t) else { break };
                        steepest = steepest.max((h - h0) / (t * cell));
                        if steepest > rise + soft || h0 + t * cell * (rise - soft) > top { break; }
                        t += 1.0;
                    }
                    *v = 1.0 - smooth(rise - soft, rise + soft, steepest);
                }
            });
        }
    });
    vis
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Data materials the terrain material's scale points at, -(first + 1):
/// the ForestStyle (2), far forest start and density (1), the GroundStyle
/// (4), terrain shape params (1: tint.x the ditch amount);
/// terrain_surface.wgsl far_forest_params, field_ground and field_ditch
/// read them.
/// Created with the defaults (no far forest) on first use.
fn style_block(scene: &mut Scene, material: u32) -> usize {
    let scale = scene.materials[material as usize].scale;
    if scale < 0.0 { return (-scale - 1.0).round() as usize; }
    let first = scene.materials.len();
    assert!(first < 1 << 24, "terrain style material index out of range");
    let forest: [Material; 2] = bytemuck::cast(forest_field::ForestStyle::default());
    let mut ground = vegetation_style::GroundStyle::default();
    ground.reserved[2] = scene.procedural_terrain.as_ref().map(|spec| spec.style).unwrap_or_default().snow_line;
    let ground: [Material; 4] = bytemuck::cast(ground);
    scene.materials.extend(forest);
    scene.materials.push(Material { tint: [0.0; 3], layer: -1, roughness: 1.0, flags: 0, scale: 1.0, metal: 0.0 });
    scene.materials.extend(ground);
    scene.materials.push(Material { tint: [0.0; 3], layer: -1, roughness: 1.0, flags: 0, scale: 1.0, metal: 0.0 });
    scene.materials[material as usize].scale = -(first as f32 + 1.0);
    first
}

/// Draw the terrain in `style`'s palette: its ground tints, and its forest
/// for far_forest (call that with `style.forest`). The meadow's season is the
/// caller's, for its meadow cook.
pub fn vegetation_style(scene: &mut Scene, material: u32, style: &vegetation_style::VegetationStyle) {
    let first = style_block(scene, material);
    let forest: [Material; 2] = bytemuck::cast(style.forest);
    let ground: [Material; 4] = bytemuck::cast(style.ground);
    // Keep the region pointer and the terrain's snow line when changing
    // the palette, including seasonal snow cover.
    let regions = scene.materials[first + 6].roughness;
    let snow_line = scene.materials[first + 6].scale;
    scene.materials[first..first + 2].copy_from_slice(&forest);
    scene.materials[first + 3..first + 7].copy_from_slice(&ground);
    scene.materials[first + 6].roughness = regions;
    scene.materials[first + 6].scale = snow_line;
}

/// Ground colours per region (crate::regions): region kind k is drawn in
/// `grounds[k]` (its biome's palette at the season), blended across
/// borders the way the terrain's shape is, per pixel
/// (terrain_surface.wgsl region_ground). Replaces the single palette of
/// `vegetation_style` wherever the regions' grid reaches (its edge holds
/// beyond). The data goes into materials after the style block; the
/// GroundStyle's reserved.x points at it (first + 1, 0 for none).
pub fn region_ground(scene: &mut Scene, material: u32, regions: &crate::regions::Regions, grounds: &[vegetation_style::GroundStyle]) {
    let first = style_block(scene, material);
    // Blend the forest's altitude limit with the same weights as the land.
    let mut grounds = grounds.to_vec();
    for (ground, style) in grounds.iter_mut().zip(&regions.styles) {
        ground.reserved[2] = style.snow_line;
    }
    let words = regions.surface_words(bytemuck::cast_slice(&grounds), 32);
    let at = scene.materials.len();
    assert!(at + words.len() / 8 < 1 << 24, "region ground material index out of range");
    for chunk in words.chunks(8) {
        let mut w = [0.0f32; 8];
        w[..chunk.len()].copy_from_slice(chunk);
        scene.materials.push(Material { tint: [w[0], w[1], w[2]], layer: w[3].to_bits() as i32, roughness: w[4], flags: w[5].to_bits(), scale: w[6], metal: w[7] });
    }
    scene.materials[first + 6].roughness = at as f32 + 1.0;
}

/// Past `radius_m` from the camera, where the drawn grass cells end, colour
/// grass ground by `tint` (multiplying the ground): a near-free far proxy for
/// the blades (terrain_surface.wgsl grass_proxy). Radius 0 turns it off.
pub fn grass_proxy(scene: &mut Scene, material: u32, radius_m: f32, tint: [f32; 3]) {
    let first = style_block(scene, material);
    let m = &mut scene.materials[first + 7];
    m.tint[1] = radius_m.max(0.0);
    m.tint[2] = 0.0;
    m.roughness = tint[0]; m.scale = tint[1]; m.metal = tint[2];
}

/// Minimum cover for a patch of procedural meadow. The same field in
/// terrain_surface.wgsl carries the patches past the streamed blade grid.
pub fn meadow_threshold(xz: glam::Vec2, seed: u32) -> f32 {
    let patch = terrain_field::noised(xz / 8., seed.wrapping_add(31)).x;
    let clump = terrain_field::noised(xz / 2.5, seed.wrapping_add(52)).x;
    (0.42 + 0.52 * patch + 0.26 * clump).clamp(0., 0.99)
}

// Pack linear RGB into the data material's unused layer word. Keep it
// negative so it cannot reference a texture. See field_albedo in WGSL.
fn pack_field_albedo(rgb: Vec3) -> i32 {
    let [r, g, b] = (rgb * 4096.).round().clamp(Vec3::ZERO, Vec3::splat(1023.)).as_ivec3().to_array();
    i32::MIN | r | (g << 10) | (b << 20)
}

fn meadow_blade_colour(dry: f32, edits: [f32; 3]) -> i32 {
    pack_field_albedo(crate::meadow_windswept::mean_albedo(dry) * Vec3::from_array(edits))
}

/// Terrain beneath recipe grass. A negative threshold distinguishes the
/// 1.5 m cells from streamed windswept blades and the simple soil tint.
pub fn grass_cell_proxy(scene: &mut Scene, material: u32, fade: [f32; 2], cover: f32,
    dry: f32, tint: [f32; 3]) {
    let at = style_block(scene, material) + 7;
    let m = &mut scene.materials[at];
    m.layer = pack_field_albedo(crate::foliage_assembly::grass_pigment(dry) * Vec3::from_array(tint));
    m.tint[1] = if cover > 0. { fade[1] } else { 0. };
    m.tint[2] = -cover.clamp(0., 1.);
    m.roughness = fade[0];
    m.scale = 1.;
    m.metal = 1.;
}

/// Match a streamed meadow's fade, patch coverage and live quality settings.
/// Returns the changed material index for a partial GPU upload. Shares the
/// grass proxy slot with the simpler tint used by static grass cells.
pub fn meadow_proxy(scene: &mut Scene, material: u32, fade: [f32; 2], cover: f32,
    options: crate::debug_settings::DebugRenderOptions) -> Option<usize> {
    let at = style_block(scene, material) + 7;
    let dry = scene.meadow.as_ref().map_or(0., |field| field.dry_season);
    let m = &mut scene.materials[at];
    let enabled = options.draws_meadow() && cover > 0.;
    let pigment = if enabled { meadow_blade_colour(dry, options.meadow_color_multiplier) } else { -1 };
    let [start, end, ..] = crate::debug_settings::meadow_ranges(fade, options.meadow_distance_scale);
    let params = if enabled {
        [end, cover.clamp(0., 1.), start, options.meadow_density, options.meadow_size_scale]
    } else {
        [0.; 5]
    };
    if m.layer == pigment && [m.tint[1], m.tint[2], m.roughness, m.scale, m.metal] == params { return None; }
    m.layer = pigment;
    [m.tint[1], m.tint[2], m.roughness, m.scale, m.metal] = params;
    Some(at)
}

/// Draw the forest of `forest_field` into the terrain from `start_m` from
/// the camera on, where single trees end: its canopy from above in `style`,
/// no geometry. `density` as forest_field's (terrain_surface.wgsl far_forest).
pub fn far_forest(scene: &mut Scene, material: u32, start_m: f32, density: f32, style: &forest_field::ForestStyle) {
    let first = style_block(scene, material);
    let forest: [Material; 2] = bytemuck::cast(*style);
    scene.materials[first..first + 2].copy_from_slice(&forest);
    scene.materials[first + 2] = Material { tint: [(start_m - 150.0).max(0.0), density.clamp(0.0, 1.0), 0.0],
        layer: -1, roughness: 0.0, flags: 0, scale: start_m.max(0.0), metal: 0.0 };
}

/// The far forest's `terrain_field::Style::forest_slopes`, `forest_cover`
/// and `snow_line` (after far_forest or far_forest_handover), so the painted
/// forest and the ground's colour keep to the same sites as the placed
/// trees. (The params' layer, two snorm16; its unset -1 reads as 0, 0.)
pub fn far_forest_site(scene: &mut Scene, material: u32, style: &terrain_field::Style) {
    let first = style_block(scene, material);
    let word = |x: f32| u32::from((x.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16);
    scene.materials[first + 2].layer = (word(style.forest_slopes) | word(style.forest_cover) << 16) as i32;
    scene.materials[first + 6].scale = style.snow_line;
}

/// Pair a statistical forest with voxel roots using camera-relative variant
/// fades. The loaded population needs a guard beyond the visible band.
/// Call after far_forest_handover. The unused centre Z can then point
/// to the species table built by [recipe_forest_projections].
pub fn pair_camera_forest(scene: &mut Scene, material: u32, grown: bool) {
    let first = style_block(scene, material);
    let params = &mut scene.materials[first + 2];
    // Paired, without a fixed centre. The unused X selects the scale rule.
    params.flags = 2;
    params.tint[2] = if grown { 1. } else { 0. };
    params.roughness = 0.;
}

/// far_forest for trees placed around `centre` (x, z) and handed over in the
/// band `start_m..end_m` (forest_field::handover_keep drops the objects the
/// layer takes over), so drawn and painted forest sum to one share at every
/// distance, also while the camera moves away from where the trees were
/// placed.
pub fn far_forest_handover(scene: &mut Scene, material: u32, centre: [f32; 2], start_m: f32, end_m: f32, density: f32,
    style: &forest_field::ForestStyle) {
    let first = style_block(scene, material);
    let forest: [Material; 2] = bytemuck::cast(*style);
    scene.materials[first..first + 2].copy_from_slice(&forest);
    scene.materials[first + 2] = Material { tint: [start_m.max(0.0), density.clamp(0.0, 1.0), centre[0]],
        layer: scene.materials[first + 2].layer, roughness: centre[1], flags: 1, scale: end_m.max(start_m + 1e-3), metal: scene.materials[first + 2].metal };
}

/// Store two data materials per form, pointing at the existing strip atlas.
/// The stand supplies its 4 species x 3 ages x 2 seedlings in site-hash
/// order. A filtered stand can redirect several entries to the same form.
pub fn forest_projections(scene: &mut Scene, ground: u32, forms: &[crate::tree_impostor::CrownProjection; 24]) {
    forest_projections_with_albedo(scene, ground, &forms.map(|mask| (mask, None)));
}

/// As [`forest_projections`], with optional linear albedos measured from
/// the same plants as the stand mean. Unmeasured forms use the stand tint.
pub fn forest_projections_with_albedo(
    scene: &mut Scene, ground: u32, forms: &[(crate::tree_impostor::CrownProjection, Option<Vec3>); 24],
) {
    let params = style_block(scene, ground) + 7;
    // The grass proxy leaves flags unused. Zero selects analytical crowns.
    if scene.materials[params].flags == 0 {
        scene.materials[params].flags = scene.materials.len() as u32;
        scene.materials.resize(scene.materials.len() + 2 * forms.len(), Material::zeroed());
    }
    let start = scene.materials[params].flags as usize;
    write_projections(scene, start, forms);
}

fn write_projections(scene: &mut Scene, start: usize, forms: &[(crate::tree_impostor::CrownProjection, Option<Vec3>)]) {
    for (i, (p, albedo)) in forms.iter().enumerate() {
        scene.materials[start + i * 2] = Material {
            tint: p.side, layer: p.layer, roughness: p.size.x, scale: p.size.y, metal: p.size.z, flags: 0,
        };
        scene.materials[start + i * 2 + 1] = Material {
            tint: p.top, layer: albedo.map_or(-1, pack_field_albedo),
            roughness: p.centre.x, scale: p.centre.y, metal: p.centre.z, flags: 0,
        };
    }
}

// Match biome::layered's normalized choice on channel 7. Pad the last
// threshold to one so roundoff never selects a missing species.
fn species_thresholds(weights: &[f32]) -> Option<[f32; 3]> {
    let total: f32 = weights.iter().sum();
    if !(1..=4).contains(&weights.len()) || !total.is_finite() || weights.iter().any(|&w| w <= 0.) {
        return None;
    }
    let mut cuts = [1.; 3];
    let mut sum = 0.;
    for (i, &weight) in weights[..weights.len() - 1].iter().enumerate() {
        sum += weight / total;
        cuts[i] = sum;
    }
    Some(cuts)
}

pub use forest_field::projection::RecipeSites;

/// Project the same canopy species that the GPU forest draws. The pairs
/// are whole-plant proxies and their placement weights, in variant order.
/// Missing masks leave the analytic canopy intact. Call once after reserve
/// and pair_camera_forest. This appends 4 MiB to Scene::aux around centre.
pub fn recipe_forest_projections(
    scene: &mut Scene, ground: u32, trees: &[(&crate::foliage_voxel::VoxelAsset, f32)], scale: f32,
    centre: glam::Vec2,
) -> bool {
    let constraints = scene.procedural_terrain.as_ref().and_then(|spec| spec.constraints.clone());
    recipe_forest_sites(scene, ground, trees, scale, centre, constraints).is_some()
}

/// Like recipe_forest_projections, with a movable window of planted root
/// elevations. Pass the same constraints as the near population.
pub fn recipe_forest_sites(
    scene: &mut Scene, ground: u32, trees: &[(&crate::foliage_voxel::VoxelAsset, f32)], scale: f32,
    centre: glam::Vec2, constraints: Option<Arc<world_constraints::World>>,
) -> Option<RecipeSites> {
    let first = style_block(scene, ground);
    let params = scene.materials[first + 2];
    if params.flags != 2 || params.tint[2] != 0. || params.roughness != 0. || params.tint[1] <= 0.
        || !scale.is_finite() || scale <= 0. { return None; }
    let plants: Vec<_> = trees.iter().map(|t| t.0).collect();
    species_thresholds(&trees.iter().map(|t| t.1).collect::<Vec<_>>())?;
    let masks = forest_field::projection::bake(scene, &plants)?;
    let canopy: Vec<_> = masks.into_iter().zip(trees).map(|(mask, &(asset, weight))| {
        let measured = forest_field::ForestStyle::default().measured(&[asset]);
        let [r, g, b, _] = measured.needles;
        (Canopy { mask, colour: Vec3::new(r, g, b), area: measured.crown[1] * forest_field::CELL * forest_field::CELL, height: measured.far[3] }, weight)
    }).collect();
    // Voxel trees take the landscape's palette, so the painted ones do too.
    // Only the species differ, about their mean.
    forest_sites(scene, ground, &canopy, scale, centre, constraints, false)
}

/// [`recipe_forest_sites`] for trees measured elsewhere, such as baked card
/// trees (`tree_impostor::canopy`), in the placement's species order. These
/// trees keep their own colours near by, so the painted ones have the same.
pub fn canopy_forest_sites(
    scene: &mut Scene, ground: u32, trees: &[(Canopy, f32)], scale: f32,
    centre: glam::Vec2, constraints: Option<Arc<world_constraints::World>>,
) -> Option<RecipeSites> {
    forest_sites(scene, ground, trees, scale, centre, constraints, true)
}

fn forest_sites(
    scene: &mut Scene, ground: u32, trees: &[(Canopy, f32)], scale: f32,
    centre: glam::Vec2, constraints: Option<Arc<world_constraints::World>>, own_colours: bool,
) -> Option<RecipeSites> {
    let first = style_block(scene, ground);
    let params = scene.materials[first + 2];
    if params.flags != 2 || params.tint[2] != 0. || params.roughness != 0. || params.tint[1] <= 0.
        || !scale.is_finite() || scale <= 0. { return None; }
    let weights: Vec<_> = trees.iter().map(|t| t.1).collect();
    let cuts = species_thresholds(&weights)?;
    let mut radius = 0.0_f32;
    let mut height = 0.0_f32;
    let mut mean = Vec3::ZERO;
    let mut area = 0.;
    let mut mean_height = 0.;
    let total: f32 = weights.iter().sum();
    let forms: Vec<_> = trees.iter().map(|&(tree, weight)| {
        let mut p = tree.mask;
        p.centre *= scale;
        p.size *= scale;
        let edge = p.centre.abs() + 0.5 * p.size;
        radius = radius.max(edge.x.max(edge.z));
        height = height.max(edge.y);
        let share = weight / total;
        area += share * tree.area / (forest_field::CELL * forest_field::CELL) * scale * scale;
        mean_height += share * tree.height * scale;
        mean += share * tree.colour;
        (p, Some(tree.colour))
    }).collect();
    // The shader applies the species colours relative to their mean. Use the
    // measured dimensions for subpixel crowns.
    let mut style: forest_field::ForestStyle = bytemuck::cast([scene.materials[first], scene.materials[first + 1]]);
    if own_colours {
        style.needles[..3].copy_from_slice(&mean.to_array());
        style.far[..3].copy_from_slice(&mean.to_array());
    }
    style.far[3] = mean_height;
    style.crown[0] = (area / std::f32::consts::PI).sqrt() * forest_field::CELL;
    style.crown[1] = area;
    let forest: [Material; 2] = bytemuck::cast(style);
    scene.materials[first..first + 2].copy_from_slice(&forest);
    let table = scene.materials.len();
    scene.materials[first + 2].roughness = table as f32;
    let seed = scene.materials[ground as usize].metal as u32;
    let sites = RecipeSites::reserve(scene, centre, seed, params.tint[1], constraints);
    scene.materials.push(Material { tint: cuts, scale: height, roughness: radius, layer: pack_field_albedo(mean), flags: sites.offset() as u32,
        metal: f32::from(u8::from(own_colours)), ..Material::zeroed() });
    scene.materials.resize(table + 1 + forms.len() * 2, Material::zeroed());
    write_projections(scene, table + 1, &forms);
    Some(sites)
}

/// The far edge of a stand of baked trees in the ordinary raster path. Their
/// strips dissolve into the forest the terrain paints, on the same pixels
/// it leaves open (lod_coverage.wgsl strip_discards), while the camera moves.
/// Trees nearer than `start_m` never fade.
#[derive(Clone, Copy, Debug)]
pub struct StripFade {
    index: usize,
    material: Material,
}

impl StripFade {
    /// After pair_camera_forest, with the band given to far_forest_handover.
    /// Links every strip atlas in the scene.
    pub fn new(scene: &mut Scene, centre: [f32; 2], start_m: f32, end_m: f32) -> Self {
        let index = scene.materials.len();
        assert!((3..1 << 24).contains(&index));
        for i in 0..index {
            if scene.materials[i].scale == crate::tree_impostor::STRIP_SCALE && crate::tree_impostor::is_material(scene, i as u32) {
                scene.materials[i].scale = -(index as f32);
            }
        }
        // Read as the terrain's FarForest parameters: flags 2 is its per-pixel pairing.
        let material = Material { tint: [start_m, 0., centre[0]], roughness: centre[1], scale: end_m, layer: -1, flags: 2, metal: 0. };
        scene.materials.push(material);
        Self { index, material }
    }

    /// The material to upload once the camera is at `centre` (x, z).
    pub fn move_to(&mut self, centre: [f32; 2]) -> Option<(usize, Material)> {
        if [self.material.tint[2], self.material.roughness] == centre { return None; }
        self.material.tint[2] = centre[0];
        self.material.roughness = centre[1];
        Some((self.index, self.material))
    }
}

/// Link this stand's strip atlases to the same handover as the terrain.
/// Collect before dropping the texture names. Other trees and rectangular
/// control impostors retain their normal coverage.
pub struct StripHandover {
    strips: Vec<usize>,
    params: usize,
    sites: Option<(usize, i32, f32)>,
    root_grids: Option<u32>,
}

impl StripHandover {
    pub fn new(scene: &mut Scene, ground: u32) -> Self {
        let params = style_block(scene, ground) + 2;
        // A strip uses atlas UVs. Its spare repeat scale holds either -2
        // or the negated terrain parameter index (lod_coverage.wgsl).
        assert!((3..1 << 24).contains(&params));
        let strips = (0..scene.materials.len()).filter(|&i| {
            scene.materials[i].scale == crate::tree_impostor::STRIP_SCALE
                && crate::tree_impostor::is_material(scene, i as u32)
        }).collect();
        Self { strips, params, sites: None, root_grids: None }
    }

    /// Project the strip atlas from planted elevations. The natural grid
    /// follows the camera through RecipeSites::recenter. The supplementary
    /// grove remains at world zero. Both grids select trees by the same
    /// integer density threshold as the near population.
    pub fn reserve_root_grids(
        &mut self, scene: &mut Scene, centre: glam::Vec2, seed: u32,
        style: terrain_field::Style, grove_cell: f32, grove_radius: f32,
        grove: &[crate::placement::Instance],
    ) -> RecipeSites {
        assert!(self.sites.is_none() && self.root_grids.is_none());
        let sites = RecipeSites::adjustable(scene, centre, seed, style);
        let grove_at = scene.aux.len();
        let fixed = forest_field::projection::grove_window(grove_cell, grove_radius, grove);
        scene.aux.extend_from_slice(&fixed);
        self.root_grids = Some(scene.materials.len() as u32);
        scene.materials.push(Material {
            flags: sites.offset() as u32 + 1,
            // Keep auxiliary pointers distinct from texture layers.
            layer: !(grove_at as i32),
            metal: grove_cell,
            tint: [grove_radius, 0., 0.],
            ..Material::zeroed()
        });
        sites
    }

    /// Reserve before upload. One bit per natural forest cell, stored as
    /// three exact 24-bit integers per data material (44 KiB for 1.26 km).
    /// The margin keeps a moving camera inside the completed disc.
    pub fn reserve_sites(&mut self, scene: &mut Scene, radius: f32, margin: f32) {
        assert!(self.sites.is_none() && self.root_grids.is_none() && radius > margin && margin >= 0.);
        let at = scene.materials.len();
        let side = 2 * (radius / forest_field::CELL).ceil() as i32 + 1;
        let words = (side as usize).pow(2).div_ceil(72);
        scene.materials.resize(at + 1 + words, Material { layer: -1, ..Material::zeroed() });
        self.sites = Some((at, side, radius - margin));
    }

    /// Match the projected crowns to planted cells, including over water
    /// and bare rock where the point behind the tree cannot grow one.
    pub fn update_sites(&self, scene: &mut Scene, centre: glam::Vec2, roots: impl Iterator<Item = Vec3>) {
        let Some((at, side, reach)) = self.sites else { return };
        let first = (centre / forest_field::CELL).floor().as_ivec2() - glam::IVec2::splat(side / 2);
        scene.materials[at].tint = [first.x as f32, first.y as f32, side as f32];
        scene.materials[at].scale = reach;
        scene.materials[self.params].flags |= (at as u32) << 2;
        let table = &mut scene.materials[at + 1..][..(side as usize).pow(2).div_ceil(72)];
        for m in table.iter_mut() { m.tint = [0.; 3]; }
        for pos in roots {
            let cell = (glam::Vec2::new(pos.x, pos.z) / forest_field::CELL).floor().as_ivec2() - first;
            if cell.min_element() < 0 || cell.max_element() >= side { continue; }
            let bit = (cell.y * side + cell.x) as usize;
            let word = &mut table[bit / 72].tint[(bit / 24) % 3];
            *word = (*word as u32 | (1 << (bit % 24))) as f32;
        }
    }

    /// Set after far_forest_handover when changing the selected cut.
    pub fn enable(&self, scene: &mut Scene, enabled: bool) {
        let scale = if enabled { -(self.params as f32) } else { crate::tree_impostor::STRIP_SCALE };
        for &i in &self.strips { scene.materials[i].scale = scale; }
    }

    /// Call after far_forest_handover. Rasterized volumes share one
    /// coverage decision per camera pixel with the projected stand.
    pub fn pair_voxels(&self, scene: &mut Scene) {
        scene.materials[self.params].flags |= 2;
        if let Some(at) = self.root_grids {
            let atlas = scene.materials[self.params + 5].flags as usize;
            assert_ne!(atlas, 0);
            let mut extent = Vec3::ZERO;
            for form in scene.materials[atlas..atlas + 48].chunks_exact(2) {
                let [a, b] = [form[0], form[1]];
                let size = Vec3::new(a.roughness, a.scale, a.metal);
                let centre = Vec3::new(b.roughness, b.scale, b.metal);
                extent = extent.max(centre.abs() + 0.5 * size);
            }
            scene.materials[at as usize].scale = extent.y;
            scene.materials[at as usize].roughness = extent.x.max(extent.z);
            scene.materials[self.params].flags |= at << 2;
        }
    }

    /// Move only the fade, leaving the streamed population in place.
    /// Returns the single material that needs uploading, if any.
    pub fn move_to(&self, scene: &mut Scene, centre: [f32; 2]) -> Option<usize> {
        let p = &mut scene.materials[self.params];
        if [p.tint[2], p.roughness] == centre { return None; }
        p.tint[2] = centre[0];
        p.roughness = centre[1];
        Some(self.params)
    }
}

/// Draw `world`'s roads into the terrain's pixels: gravel with two worn
/// wheel lines, a ragged edge and a shoulder of loose stone, sharp at any
/// mesh detail (terrain_surface.wgsl road_at). The roads go into data
/// materials after the style block; its far forest params' metal points
/// at them (first + 1, 0 for none).
pub fn road_surface(scene: &mut Scene, material: u32, world: &world_constraints::World) {
    let first = style_block(scene, material);
    let words = world.surface_words();
    if words.is_empty() { scene.materials[first + 2].metal = 0.0; return; }
    let at = scene.materials.len();
    assert!(at < 1 << 24, "road data material index out of range");
    for chunk in words.chunks(8) {
        let mut w = [0.0f32; 8];
        w[..chunk.len()].copy_from_slice(chunk);
        scene.materials.push(Material { tint: [w[0], w[1], w[2]], layer: w[3].to_bits() as i32, roughness: w[4], flags: w[5].to_bits(), scale: w[6], metal: w[7] });
    }
    scene.materials[first + 2].metal = at as f32 + 1.0;
}

/// Reserve `capacity` patch slots that draw with `material`.
pub fn reserve(scene: &mut Scene, capacity: u32, material: u32, seed: u32, style: terrain_field::Style) -> TerrainSpec {
    assert!(scene.procedural_terrain.is_none(), "one procedural terrain per scene");
    // terrain_surface.wgsl reads the seed from the material's metalness
    // (terrain is never metal) for detail finer than the mesh.
    scene.materials[material as usize].metal = seed as f32;
    // Ditches are drawn into the pixels too (terrain_surface.wgsl field_ditch).
    // A style block created before reserve also needs the terrain's snow line.
    if style.ditches > 0.0 || scene.materials[material as usize].scale < 0.0 {
        let first = style_block(scene, material);
        scene.materials[first + 6].scale = style.snow_line;
        scene.materials[first + 7].tint[0] = style.ditches;
    }
    let first_vertex = scene.vertices.len() as u32;
    let first_tri = scene.tris.len() as u32;
    let first_cluster = scene.clusters.len() as u32;
    let first_instance = scene.instances.len() as u32;
    scene.vertices.resize(scene.vertices.len() + (capacity * VERTS) as usize, Vertex::zeroed());
    // One shared topology; diagonals alternate so slopes do not all lean one way.
    let at = |i: i32, j: i32| (j * (CELLS + 1) + i) as u32;
    for j in 0..CELLS {
        for i in 0..CELLS {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
            let pack = |x: u32, y: u32, z: u32| x | y << 8 | z << 16;
            if (i + j) & 1 == 0 {
                scene.tris.push(pack(a, c, b));
                scene.tris.push(pack(b, c, d));
            } else {
                scene.tris.push(pack(a, c, d));
                scene.tris.push(pack(a, d, b));
            }
        }
    }
    let hidden = [0.0, -1.0e7, 0.0, 0.0];
    for slot in 0..capacity {
        let first_vert = scene.cluster_verts.len() as u32;
        scene.cluster_verts.extend((0..VERTS).map(|k| first_vertex + slot * VERTS + k));
        scene.clusters.push(GpuCluster {
            cull: hidden, parent: hidden, own: hidden,
            parent_error: f32::MAX, own_error: 0.0,
            first_tri, tri_count: (CELLS * CELLS * 2) as u32, first_vert, material, depth: 0, order: 0,
        });
        scene.instances.push(GpuInstance {
            rows: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
            sphere: hidden,
            first_cluster: first_cluster + slot,
            cluster_count: 0,
            scale: 1.0,
            flags: PROCEDURAL | (GeometryCategory::Terrain as u32) << INSTANCE_CATEGORY_SHIFT,
        });
    }
    let spec = TerrainSpec { first_instance, first_cluster, first_vertex, capacity, seed, style, constraints: None };
    scene.procedural_terrain = Some(spec.clone());
    spec
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Largest projected length of one cell, in pixels.
    pub cell_pixels: f32,
    /// Largest projected geometric error, in pixels.
    pub error_pixels: f32,
    /// What a cell at the edge of a lake or river counts for, as a share of
    /// its size, in geometric error. The sky lies bright along that one line:
    /// cells too coarse for it draw bays as spikes and a river as loose spots.
    pub shore_error: f32,
    /// Largest distance between a patch's triangles and the ground, measured,
    /// as a multiple of `error_pixels`. The estimate behind `error_pixels`
    /// samples a patch once, at its centre: it misses the crest or the foot of
    /// a cliff, and a coarse cell draws those as teeth. 0 leaves it out: in a
    /// browser, where the selection runs in the frame.
    pub measured_error: f32,
    /// Patches farther than this from every camera are not drawn (metres).
    pub view_distance: f32,
    /// Cell size of the finest patches (metres, a power of two).
    pub finest: f32,
    /// Level of the root patches (cell = finest * 2^level).
    pub root_level: u32,
    /// Cell target multiplier for patches outside every view.
    pub offscreen_factor: f32,
    /// Degrees added around the view cone before a patch counts as outside:
    /// a small turn does not refine what was just outside. A magnified view
    /// gets no more than half its own half angle: 15 degrees round a sight of
    /// one degree would be 900 times the ground it shows.
    pub cone_margin_deg: f32,
    /// New patches built per frame. A turn that wants more builds them
    /// hidden over the next frames and shows them all at once, so the frame
    /// never stalls and the ground never has holes.
    pub build_budget: usize,
    /// The selection reruns only after the camera moves this far (metres)
    /// or turns this much (degrees).
    pub reselect_m: f32,
    pub reselect_deg: f32,
    /// Seconds in which the ground slides from what was on screen into its own
    /// shape after a change of detail (0: swap at once). A far patch moves 2
    /// to 9 pixels when it gets finer: in a third of a second that is seen.
    pub morph_s: f32,
}

impl Default for Settings {
    // offscreen_factor 8 swung a 5K view between 4k and 12k patches as it
    // turned (6.9k new in one 30 degree step): mouse turns hitched.
    fn default() -> Self { Settings { cell_pixels: 24.0, error_pixels: 1.5, shore_error: 0.25, measured_error: if cfg!(target_arch = "wasm32") { 0.0 } else { 2.0 }, view_distance: 20000.0, finest: 1.0 / 16.0, root_level: 13,
        offscreen_factor: 2.5, cone_margin_deg: 15.0, build_budget: 1024, reselect_m: 0.5, reselect_deg: 1.0, morph_s: 1.0 } }
}

/// One camera as the LOD sees it.
#[derive(Clone, Copy, Debug)]
pub struct TerrainView {
    pub pos: Vec3,
    /// Pixels per radian at the screen centre: (height / 2) / tan(fov / 2).
    pub pixels_per_radian: f32,
    /// Unit view direction.
    pub forward: Vec3,
    /// Cosine of the half angle of a cone around `forward` that holds the
    /// whole view (its corners included).
    pub cos_half_cone: f32,
    /// Pixels per radian that ground outside the cone and the shadows it
    /// casts are chosen for: never a magnified view's own, which would
    /// refine the whole world round what it shows.
    pub outside_pixels_per_radian: f32,
}

/// Pixel thresholds count pixels of a view at most this tall. Patches grow
/// with the square of the height, so a 5K Retina view wanted four times the
/// geometry of 1440p (and ran at a quarter of the frame rate) for detail
/// finer than its pixels show; shading stays at full resolution.
pub const LOD_HEIGHT_PX: u32 = 1440;

/// A magnified view gives up detail to this factor before the others do when
/// the patch pool is full.
const MAGNIFIED_FIRST: f32 = 16.0;

/// Tangent of half a 65 degree view's height: views narrower than that magnify.
const UNMAGNIFIED: f32 = 0.637;

impl TerrainView {
    /// Every direction from `pos` alike: turning the head then changes
    /// nothing on the ground. For a headset, where a glance over the shoulder
    /// takes less time than new ground takes to slide in.
    pub fn all_round(pos: Vec3, pixels_per_radian: f32) -> Self {
        TerrainView { pos, pixels_per_radian, outside_pixels_per_radian: pixels_per_radian, forward: Vec3::NEG_Z, cos_half_cone: -1.0 }
    }

    pub fn new(camera: &Camera, width_px: u32, height_px: u32) -> Self {
        let tan_y = (camera.fov_y * 0.5).tan();
        let tan_x = tan_y * width_px as f32 / height_px.max(1) as f32;
        let corner = (tan_x * tan_x + tan_y * tan_y).sqrt();
        let half_height = height_px.min(LOD_HEIGHT_PX) as f32 * 0.5;
        TerrainView { pos: camera.pos, pixels_per_radian: half_height / tan_y, outside_pixels_per_radian: half_height / tan_y.max(UNMAGNIFIED),
            forward: (camera.target - camera.pos).normalize_or(Vec3::NEG_Z), cos_half_cone: 1.0 / (1.0 + corner * corner).sqrt() }
    }

    /// Nearest potential receiver along the shadow of this patch. A distant
    /// ridge can project onto the camera's feet, even when behind the camera.
    /// At the caster the solar disc subtends a footprint of separation times
    /// its angular radius. Finer detail cannot move the whole shadow edge.
    fn shadow_needs_detail(&self, sun: Option<Vec3>, centre: Vec3, radius: f32, cell: f32, error: f32, settings: &Settings, lod: f32) -> bool {
        let Some(sun) = sun else { return false };
        let delta = centre - self.pos;
        let along = delta.dot(sun);
        if along <= radius { return false; }
        let transverse = ((delta - along * sun).length() - radius).max(0.0);
        let receiver_pixel = transverse / self.outside_pixels_per_radian;
        let sun_footprint = (along - radius) * crate::terrain_visibility::SUN_RADIUS as f32;
        cell > (settings.cell_pixels * receiver_pixel * lod).max(sun_footprint)
            || error > (settings.error_pixels * receiver_pixel * lod).max(sun_footprint)
    }

    fn magnified(&self) -> bool { self.pixels_per_radian > self.outside_pixels_per_radian }

    /// Radians of a view's cone that a selection covers beyond it.
    fn margin(&self, most: f32) -> f32 { most.min(self.cos_half_cone.clamp(-1.0, 1.0).acos() * 0.5) }

    /// Whether a sphere can be inside the view cone.
    #[cfg(test)]
    fn sees(&self, centre: Vec3, radius: f32) -> bool { self.sees_within(centre, radius, self.cone(0.0)) }

    fn cone(&self, margin: f32) -> (f32, f32) {
        (self.cos_half_cone.clamp(-1.0, 1.0).acos() + self.margin(margin)).min(std::f32::consts::PI).sin_cos()
    }

    /// [`Self::sees`] with the cone widened by `margin` radians.
    fn sees_within(&self, centre: Vec3, radius: f32, (sin_c, cos_c): (f32, f32)) -> bool {
        let to = centre - self.pos;
        let d = to.length();
        if d <= radius { return true; }
        // Cone/sphere test: angle to the centre minus the sphere's angular size.
        let cos_a = to.dot(self.forward) / d;
        let sin_r = (radius / d).min(1.0);
        let cos_r = (1.0 - sin_r * sin_r).sqrt();
        // cos(cone + r) <= cos_a, and past half a turn that is everything.
        cos_r <= -cos_c || cos_a >= cos_c * cos_r - sin_c * sin_r
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Job {
    origin: [f32; 2],
    spacing: f32,
    mask: u32,
    slot: u32,
    _pad: [u32; 3],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub patches: usize,
    pub built: usize,
    pub freed: usize,
    /// Patches dropped because the pool was full.
    pub overflow: usize,
    /// Wanted patches still to build before the shown set changes.
    pub pending: usize,
    pub finest_level: u32,
    /// Pixel thresholds were multiplied by this to fit the pool (1 = as set).
    pub lod_scale: f32,
}

/// Quadtree keys are a few small integers, looked up millions of times per
/// second while the camera moves: the default SipHash was most of that cost.
#[derive(Default)]
struct NodeHash(u64);
impl Hasher for NodeHash {
    fn write(&mut self, bytes: &[u8]) { for &b in bytes { self.write_u32(u32::from(b)); } }
    fn write_u32(&mut self, n: u32) { self.0 = (self.0.rotate_left(5) ^ u64::from(n)).wrapping_mul(0xf135_7aea_2e62_a9c5); }
    fn write_i32(&mut self, n: i32) { self.write_u32(n as u32); }
    fn finish(&self) -> u64 { self.0.rotate_left(26) }
}
type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<NodeHash>>;
type HashSet<K> = std::collections::HashSet<K, BuildHasherDefault<NodeHash>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Node { level: u32, ix: i32, iz: i32 }

impl Node {
    fn parent(self) -> Node { Node { level: self.level + 1, ix: self.ix >> 1, iz: self.iz >> 1 } }
    fn children(self) -> [Node; 4] {
        let (l, x, z) = (self.level - 1, self.ix * 2, self.iz * 2);
        [Node { level: l, ix: x, iz: z }, Node { level: l, ix: x + 1, iz: z }, Node { level: l, ix: x, iz: z + 1 }, Node { level: l, ix: x + 1, iz: z + 1 }]
    }
}

/// The CPU half: patch selection and slot bookkeeping.
pub struct ProceduralTerrain {
    /// Sun direction used to select the current patch set.
    sun: Option<Vec3>,
    pub spec: TerrainSpec,
    pub settings: Settings,
    slots: HashMap<(Node, u32), u32>,
    free: Vec<u32>,
    /// Chooses the patches; None while it runs on the worker thread.
    sel: Option<Selector>,
    /// The background selection ([`Self::select_in_background`]).
    worker: Option<SelectWorker>,
    /// The last selection was made for another sun: choose again.
    stale: bool,
    /// Patches built but not shown yet: slot and the instance that shows it.
    hidden: HashMap<(Node, u32), (u32, GpuInstance)>,
    /// Last balanced leaves and the stitch mask of each patch.
    selection: Option<Arc<TerrainSelection>>,
    /// The selection whose patches are all built and shown: while it stands,
    /// a frame has nothing to plan.
    settled: Option<Arc<HashSet<(Node, u32)>>>,
    /// What each slot's instance holds on the GPU.
    instances: Vec<GpuInstance>,
    /// The slot that shows each node.
    shown: HashMap<Node, u32>,
    slides: slide::Slides,
    /// Where the last plan's views stood.
    eyes: Vec<Vec3>,
    /// Since the last swap one view cut to another place, or all did.
    cut_waits: bool,
    cut_all: bool,
    /// The patches of a cut that still slide.
    landing: Option<HashSet<u32>>,
    /// What the last plan said, for a frame that makes none.
    stats: Stats,
    clock: web_time::Instant,
}

struct TerrainSelection {
    views: Vec<TerrainView>,
    root_level: u32,
    leaves: HashSet<Node>,
    keys: Arc<HashSet<(Node, u32)>>,
    finest: u32,
    /// Centre height of each leaf (for the patch's bounding sphere).
    heights: HashMap<Node, f32>,
    /// The threshold scale it was chosen at (Selector::lod).
    lod: f32,
}

/// The patch selection: the views' quadtree, balanced and fitted to the
/// pool. It owns the node sample cache, so it can run on a worker thread.
struct Selector {
    spec: TerrainSpec,
    settings: Settings,
    /// Sun direction used to select the current patch set.
    sun: Option<Vec3>,
    /// Multiplies the pixel thresholds when the views want more patches than
    /// the pool holds; eases back towards 1 when there is room again.
    lod: f32,
    /// Centre height and geometric error per node: the field never changes,
    /// and evaluating it was most of the per-frame selection time.
    /// Node samples: this generation, then the previous one (see sample).
    samples: std::cell::RefCell<[HashMap<Node, (f32, f32, bool)>; 2]>,
    /// Measured errors (`measure`), kept the same way.
    measured: std::cell::RefCell<[HashMap<Node, f32>; 2]>,
}

/// What a background selection needs that can change between frames.
struct SelectRequest { views: Vec<TerrainView>, settings: Settings, sun: Option<Vec3> }

/// A thread that makes selections; at most one is in flight.
struct SelectWorker {
    requests: std::sync::mpsc::Sender<SelectRequest>,
    results: std::sync::mpsc::Receiver<Arc<TerrainSelection>>,
    pending: bool,
}

/// One frame of terrain changes: instance writes and patch builds.
pub struct Plan {
    pub stats: Stats,
    changed: Vec<(u32, GpuInstance)>,
    jobs: Vec<Job>,
    /// The patches on their way into their own shape (Settings::morph_s).
    slides: Slides,
    /// The ground of a cut is in its place: what sun maps kept of it is not.
    landed: bool,
}

/// Node samples per cache generation before the oldest is dropped.
const SAMPLE_CACHE: usize = 1 << 19;

/// Share of the pool the selection may fill; the rest absorbs the patches
/// that balancing and the next frame's movement add.
const BUDGET: f32 = 0.9;

impl ProceduralTerrain {
    pub fn new(spec: TerrainSpec, settings: Settings) -> Self {
        let capacity = spec.capacity;
        let instances = (0..capacity).map(|slot| hidden_instance(&spec, slot)).collect();
        let sel = Some(Selector { spec: spec.clone(), settings, sun: None, lod: 1.0, samples: Default::default(), measured: Default::default() });
        ProceduralTerrain { sun: None, free: (0..spec.capacity).rev().collect(), instances, spec, settings, slots: HashMap::default(), sel, worker: None, stale: false,
            hidden: HashMap::default(), selection: None, settled: None, shown: HashMap::default(), slides: slide::Slides::new(capacity), eyes: Vec::new(), cut_waits: false, cut_all: false, landing: None, stats: Stats::default(), clock: web_time::Instant::now() }
    }

    /// Choose the patches on a worker thread from now on. A frame then plans
    /// from the last finished selection while the next one is made, so the
    /// shown patches trail a moving camera by a frame or two. Choosing took
    /// 2 to 5 ms a frame flying over alpine terrain at 80 m/s, every frame
    /// (Mancave, 21 December). Without threads (the web) it stays inline.
    pub fn select_in_background(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(mut sel) = self.sel.take() else { return };
            let (requests, rx) = std::sync::mpsc::channel::<SelectRequest>();
            let (tx, results) = std::sync::mpsc::channel();
            let mut last = self.selection.clone();
            let spawned = std::thread::Builder::new().name("terrain select".into()).spawn(move || {
                while let Ok(r) = rx.recv() {
                    sel.settings = r.settings;
                    sel.sun = r.sun;
                    let s = Arc::new(sel.selection(&r.views, last.as_deref()));
                    last = Some(s.clone());
                    if tx.send(s).is_err() { break; }
                }
            });
            if spawned.is_ok() { self.worker = Some(SelectWorker { requests, results, pending: false }); }
            else {
                // No thread: keep choosing inline, with a fresh cache.
                self.sel = Some(Selector { spec: self.spec.clone(), settings: self.settings, sun: self.sun, lod: 1.0, samples: Default::default(), measured: Default::default() });
            }
        }
    }

    fn cell(&self, level: u32) -> f32 { self.settings.finest * (1u32 << level) as f32 }
    fn size(&self, level: u32) -> f32 { self.cell(level) * CELLS as f32 }

    #[cfg(test)]
    fn sample(&self, n: Node) -> (f32, f32, bool) { self.sel.as_ref().unwrap().sample(n) }
    #[cfg(test)]
    fn wants_split(&self, n: Node, views: &[(TerrainView, (f32, f32))]) -> bool { self.sel.as_ref().unwrap().wants_split(n, views) }
    #[cfg(test)]
    fn select(&mut self, views: &[TerrainView]) -> HashSet<Node> { self.sync_selector().select(views) }
    #[cfg(test)]
    fn select_within_budget(&mut self, views: &[TerrainView]) -> HashSet<Node> { self.sync_selector().select_within_budget(views) }
    #[cfg(test)]
    fn lod(&self) -> f32 { self.sel.as_ref().unwrap().lod }

    /// The inline selector with this frame's settings and sun.
    fn sync_selector(&mut self) -> &mut Selector {
        let sel = self.sel.as_mut().expect("selection runs on its worker");
        sel.settings = self.settings;
        sel.sun = self.sun;
        sel
    }
}

/// The farthest a patch's triangles stray from the ground, square to them
/// (metres): the middle of each cell against the field at a quarter of its cut.
fn surface_error(spec: &TerrainSpec, x0: f32, z0: f32, cell: f32) -> f32 {
    const N: usize = CELLS as usize;
    let height = |x: f32, z: f32, cut: f32| { let s = spec.eval(x0 + x * cell, z0 + z * cell, cut); s.pos.y + s.water };
    let mut h = [[0f32; N + 1]; N + 1];
    for (i, row) in h.iter_mut().enumerate() {
        for (j, h) in row.iter_mut().enumerate() { *h = height(i as f32, j as f32, cell); }
    }
    let mut worst = 0f32;
    for i in 0..N {
        for j in 0..N {
            let (a, b, c, d) = (h[i][j], h[i + 1][j], h[i][j + 1], h[i + 1][j + 1]);
            let (gx, gz) = ((b + d - a - c) / (2.0 * cell), (c + d - a - b) / (2.0 * cell));
            let off = (a + b + c + d) * 0.25 - height(i as f32 + 0.5, j as f32 + 0.5, cell * 0.25);
            worst = worst.max(off.abs() / (1.0 + gx * gx + gz * gz).sqrt());
        }
    }
    worst
}

impl Selector {
    fn cell(&self, level: u32) -> f32 { self.settings.finest * (1u32 << level) as f32 }
    fn size(&self, level: u32) -> f32 { self.cell(level) * CELLS as f32 }

    /// A node's centre height and geometric error, and whether a lake or
    /// river ends in it.
    fn sample(&self, n: Node) -> (f32, f32, bool) {
        // Two generations, so a full cache never starts over cold: clearing
        // all 1M samples at once made the next selection sample every node
        // again (a 270 ms frame skimming a hillside, 9 November).
        let mut cache = self.samples.borrow_mut();
        if let Some(&s) = cache[0].get(&n) { return s; }
        if let Some(s) = cache[1].remove(&n) { cache[0].insert(n, s); return s; }
        if cache[0].len() >= SAMPLE_CACHE { cache[1] = std::mem::take(&mut cache[0]); }
        let (size, cell) = (self.size(n.level), self.cell(n.level));
        let (x, z) = ((n.ix as f32 + 0.5) * size, (n.iz as f32 + 0.5) * size);
        let e = self.spec.eval(x, z, cell * CELLS as f32);
        let mut error = e.error(cell);
        // A road's edge and banks are sharper than the land: refine there.
        if let Some(w) = &self.spec.constraints {
            if w.clearance(x, z) < size { error = error.max(0.2 * cell); }
        }
        let s = (e.pos.y, error, e.shore < 0.6 * size);
        cache[0].insert(n, s);
        s
    }

    /// `lod` for ordinary views. Too many patches: what a sight magnifies
    /// gives way first, so that zooming does not move the ground all round.
    fn unmagnified_lod(&self, views: &[(TerrainView, (f32, f32))]) -> f32 {
        if views.iter().any(|(v, _)| v.magnified()) { (self.lod / MAGNIFIED_FIRST).max(1.0) } else { self.lod }
    }

    fn wants_split(&self, n: Node, views: &[(TerrainView, (f32, f32))]) -> bool {
        if n.level == 0 { return false; }
        let size = self.size(n.level);
        let cell = self.cell(n.level);
        let (x0, z0) = (n.ix as f32 * size, n.iz as f32 * size);
        let (centre_y, error, shore) = self.sample(n);
        let error = if shore { error.max(self.settings.shore_error * cell) } else { error };
        let reach = size * 0.75 + 8.0;
        let centre = Vec3::new(x0 + size * 0.5, centre_y, z0 + size * 0.5);
        let radius = (size * size * 0.5 + reach * reach).sqrt();
        let all = self.unmagnified_lod(views);
        views.iter().any(|(v, cone)| {
            let lod = if v.magnified() { self.lod } else { all };
            let dx = (v.pos.x - centre.x).abs() - size * 0.5;
            let dz = (v.pos.z - centre.z).abs() - size * 0.5;
            let dy = (v.pos.y - centre_y).abs() - reach;
            let d = (dx.max(0.0).powi(2) + dz.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt().max(0.05);
            // Out of view, patches only cast shadows: much coarser is fine.
            let (scale, px) = if v.sees_within(centre, radius, *cone) { (1.0, v.pixels_per_radian) } else { (self.settings.offscreen_factor, v.outside_pixels_per_radian) };
            let (scale, px) = (lod * scale, px / d);
            cell * px > self.settings.cell_pixels * scale || error * px > self.settings.error_pixels * scale
                || v.shadow_needs_detail(self.sun, centre, radius, cell, error, &self.settings, all)
        })
    }

    /// How far this patch may stray from the ground (metres) in the views that
    /// see it. None where its cells are too small on screen to stray farther.
    fn allowed_error(&self, n: Node, views: &[(TerrainView, (f32, f32))]) -> Option<f32> {
        let cell = self.cell(n.level);
        // Ledges move finer vertices sideways too; the estimate counts those.
        if self.settings.measured_error <= 0.0 || cell < 2.0 { return None; }
        let size = self.size(n.level);
        let height = self.sample(n).0;
        let centre = Vec3::new((n.ix as f32 + 0.5) * size, height, (n.iz as f32 + 0.5) * size);
        let reach = size * 0.75 + 8.0;
        let radius = (size * size * 0.5 + reach * reach).sqrt();
        let all = self.unmagnified_lod(views);
        let allowed = views.iter().filter(|(v, cone)| v.sees_within(centre, radius, *cone)).map(|(v, _)| {
            let d = ((v.pos - centre).length() - size * 0.5).max(1.0);
            self.settings.error_pixels * self.settings.measured_error * if v.magnified() { self.lod } else { all } * d / v.pixels_per_radian
        }).fold(f32::INFINITY, f32::min);
        (allowed < 2.0 * cell).then_some(allowed)
    }

    fn measured(&self, n: Node) -> Option<f32> {
        let mut cache = self.measured.borrow_mut();
        if let Some(&e) = cache[0].get(&n) { return Some(e); }
        let e = cache[1].remove(&n)?;
        cache[0].insert(n, e);
        Some(e)
    }

    /// Measure these patches, on several threads when there are many: the
    /// first selection of a world has thousands, a frame in flight a few.
    fn measure(&self, nodes: &[Node]) {
        const EACH: usize = 32;
        let (spec, settings) = (&self.spec, self.settings);
        let error = |n: &Node| {
            let cell = settings.finest * (1u32 << n.level) as f32;
            let size = cell * CELLS as f32;
            surface_error(spec, n.ix as f32 * size, n.iz as f32 * size, cell)
        };
        let threads = if cfg!(target_arch = "wasm32") { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(nodes.len() / EACH) };
        let errors: Vec<f32> = if threads < 2 {
            nodes.iter().map(error).collect()
        } else {
            std::thread::scope(|scope| {
                let parts: Vec<_> = nodes.chunks(nodes.len().div_ceil(threads))
                    .map(|part| scope.spawn(move || part.iter().map(error).collect::<Vec<_>>())).collect();
                parts.into_iter().flat_map(|p| p.join().expect("terrain measuring thread")).collect()
            })
        };
        let mut cache = self.measured.borrow_mut();
        if cache[0].len() >= SAMPLE_CACHE { cache[1] = std::mem::take(&mut cache[0]); }
        cache[0].extend(nodes.iter().copied().zip(errors));
    }

    /// Leaves of the patch quadtree for these views, balanced so that
    /// neighbours (diagonals too) differ by at most one level.
    fn select(&self, views: &[TerrainView]) -> HashSet<Node> {
        let root = self.settings.root_level;
        let rs = self.size(root);
        let vd = self.settings.view_distance;
        let mut roots = HashSet::default();
        for v in views {
            let (a, b) = (((v.pos.x - vd) / rs).floor() as i32, ((v.pos.x + vd) / rs).floor() as i32);
            let (c, d) = (((v.pos.z - vd) / rs).floor() as i32, ((v.pos.z + vd) / rs).floor() as i32);
            for ix in a..=b {
                for iz in c..=d {
                    let cx = ((ix as f32 + 0.5) * rs - v.pos.x).abs() - rs * 0.5;
                    let cz = ((iz as f32 + 0.5) * rs - v.pos.z).abs() - rs * 0.5;
                    if cx.max(0.0).hypot(cz.max(0.0)) <= vd { roots.insert(Node { level: root, ix, iz }); }
                }
            }
        }
        let margin = self.settings.cone_margin_deg.to_radians();
        let cones: Vec<_> = views.iter().map(|v| (*v, v.cone(margin))).collect();
        let mut splits = vec![HashSet::default(); root as usize + 1];
        // One level at a time, so that what needs measuring is measured together.
        let mut nodes: Vec<_> = roots.iter().copied().collect();
        while !nodes.is_empty() {
            let mut next = Vec::new();
            let mut split = |n: Node| { splits[n.level as usize].insert(n); next.extend(n.children()); };
            let mut close = Vec::new();
            for n in nodes {
                if self.wants_split(n, &cones) { split(n); }
                else if let Some(allowed) = self.allowed_error(n, &cones) { close.push((n, allowed)); }
            }
            let new: Vec<_> = close.iter().map(|c| c.0).filter(|&n| self.measured(n).is_none()).collect();
            self.measure(&new);
            for (n, allowed) in close {
                if self.measured(n).is_some_and(|error| error > allowed) { split(n); }
            }
            nodes = next;
        }
        balanced_leaves(roots, splits, root)
    }

    /// [`Self::select`], coarsened until it fits the pool. Patches fall
    /// roughly with the square of the thresholds, so each retry scales them
    /// by the square root of the excess. Between frames the scale relaxes
    /// slowly, so it does not flicker between two levels of detail.
    fn select_within_budget(&mut self, views: &[TerrainView]) -> HashSet<Node> {
        let budget = (self.spec.capacity as f32 * BUDGET) as usize;
        let mut leaves = self.select(views);
        // Patches along a shore fall with the factor, not with its square, so
        // the steps for ground alone fall short there: allow a few more.
        for _ in 0..12 {
            if leaves.len() <= budget { break; }
            let excess = leaves.len() as f32 / budget as f32;
            // A view that slowly fills the pool: a step of 10 % had half of
            // all ground change at once, 9 ms of work and a visible move.
            self.lod *= if excess < 1.05 { 1.02 } else { excess.sqrt().max(1.05) * 1.05 };
            leaves = self.select(views);
        }
        if leaves.len() < budget * 2 / 3 { self.lod = (self.lod * 0.98).max(1.0); }
        leaves
    }

    /// This frame's selection for these views, with its stitch masks (kept
    /// from `last` where little changed) and its leaves' centre heights.
    fn selection(&mut self, views: &[TerrainView], last: Option<&TerrainSelection>) -> TerrainSelection {
        let leaves = self.select_within_budget(views);
        let root_level = self.settings.root_level;
        let keys = last
            .filter(|last| last.root_level == root_level)
            .and_then(|last| last.updated_stitches(&leaves))
            .unwrap_or_else(|| Arc::new(leaves.iter().map(|&n| (n, mask(&leaves, n, root_level))).collect()));
        let finest = leaves.iter().map(|n| n.level).min().unwrap_or(u32::MAX);
        let heights = leaves.iter().map(|&n| (n, self.sample(n).0)).collect();
        TerrainSelection { views: views.to_vec(), root_level, leaves, keys, finest, heights, lod: self.lod }
    }
}

impl ProceduralTerrain {
    /// A selection made for views within the reselect thresholds of these.
    fn still_holds(&self, s: &TerrainSelection, views: &[TerrainView]) -> bool {
        // A magnified view turns past its margin in far less than a degree.
        let most = self.settings.cone_margin_deg.to_radians();
        let cos_turn = |v: &TerrainView| self.settings.reselect_deg.to_radians().min(v.margin(most) * 0.5).cos();
        !self.stale && s.views.len() == views.len() && s.views.iter().zip(views).all(|(a, b)| a.pos.distance(b.pos) <= self.settings.reselect_m
            && a.forward.dot(b.forward) >= cos_turn(a) - 1e-7 && a.pixels_per_radian == b.pixels_per_radian && a.cos_half_cone == b.cos_half_cone)
    }

    /// The wanted patches (with their stitch masks) for these views; the
    /// last selection while the views stay within the reselect thresholds.
    /// On the worker: the last finished one, and a new one is asked for.
    fn wanted(&mut self, views: &[TerrainView]) -> Arc<TerrainSelection> {
        if let Some(mut w) = self.worker.take() {
            if w.pending { if let Ok(s) = w.results.try_recv() { w.pending = false; self.selection = Some(s); } }
            let holds = self.selection.as_ref().is_some_and(|s| self.still_holds(s, views));
            if !holds && !w.pending {
                let sent = w.requests.send(SelectRequest { views: views.to_vec(), settings: self.settings, sun: self.sun }).is_ok();
                w.pending = sent;
                self.stale = false;
                // The first selection is waited for: there is nothing to show yet.
                if sent && self.selection.is_none() {
                    if let Ok(s) = w.results.recv() { w.pending = false; self.selection = Some(s); }
                }
            }
            self.worker = Some(w);
            if let Some(s) = &self.selection { return s.clone(); }
            // The worker is gone: choose inline from here on.
            self.worker = None;
            self.sel = Some(Selector { spec: self.spec.clone(), settings: self.settings, sun: self.sun, lod: 1.0, samples: Default::default(), measured: Default::default() });
        }
        if let Some(s) = &self.selection { if self.still_holds(s, views) { return s.clone(); } }
        let last = self.selection.take();
        let s = Arc::new(self.sync_selector().selection(views, last.as_deref()));
        self.stale = false;
        self.selection = Some(s.clone());
        s
    }

    /// The instance that shows a built patch.
    fn shown_instance(&self, n: Node, slot: u32) -> GpuInstance {
        let size = self.size(n.level);
        let origin = [n.ix as f32 * size, n.iz as f32 * size];
        // Every new patch is a leaf of the current selection, which carries
        // its height.
        let centre_y = self.selection.as_ref().and_then(|s| s.heights.get(&n).copied())
            .unwrap_or_else(|| self.spec.eval((n.ix as f32 + 0.5) * size, (n.iz as f32 + 0.5) * size, size).pos.y);
        let half = size * 0.5;
        let radius = (2.0 * half * half).sqrt() + size + 8.0 + terrain_field::MAX_PUSH;
        let mut inst = hidden_instance(&self.spec, slot);
        inst.sphere = [origin[0] + half, centre_y, origin[1] + half, radius];
        inst.cluster_count = 1;
        inst
    }

    /// Input grids for comparing built slots with the CPU field. Ledges
    /// displace the output vertices horizontally, including patch corners.
    pub fn debug_grids(&self) -> impl Iterator<Item = (u32, [f32; 2], f32)> + '_ {
        self.slots.iter().map(|(&key, &slot)| {
            let job = self.job(key, slot);
            (slot, job.origin, job.spacing)
        })
    }

    fn job(&self, (n, m): (Node, u32), slot: u32) -> Job {
        let size = self.size(n.level);
        Job { origin: [n.ix as f32 * size, n.iz as f32 * size], spacing: self.cell(n.level), mask: m, slot, _pad: [0; 3] }
    }

    /// This frame's changes, CPU only. Up to `build_budget` new patches are
    /// built; when the views want more, they are built hidden and the shown
    /// set changes only once all of them exist (no holes, no stall).
    pub fn plan(&mut self, views: &[TerrainView]) -> Plan { self.plan_at(views, self.clock.elapsed().as_secs_f64()) }

    fn plan_at(&mut self, views: &[TerrainView], now_s: f64) -> Plan {
        // Further than anything flies in a frame: a cut, not a movement.
        const CUT_M: f32 = 100.0;
        let jumped = |v: &TerrainView| !self.eyes.iter().any(|e| e.distance(v.pos) < CUT_M);
        self.cut_waits |= views.iter().any(jumped);
        self.cut_all |= views.iter().all(jumped);
        self.eyes = views.iter().map(|v| v.pos).collect();
        let selection = self.wanted(views);
        let wanted = selection.keys.clone();
        let mut stats = Stats { patches: selection.leaves.len(), finest_level: selection.finest, lod_scale: selection.lod, ..Default::default() };
        let span_s = self.settings.morph_s;
        let settled = self.settled.as_ref().is_some_and(|s| Arc::ptr_eq(s, &wanted));
        if settled || (!self.cut_waits && self.slides.holds(now_s, span_s)) {
            stats.pending = usize::from(!settled);
            let slides = self.slides.go_on(now_s, span_s);
            let landed = self.landed(&slides, &[]);
            return Plan { stats, changed: Vec::new(), jobs: Vec::new(), slides, landed };
        }
        let mut changed: Vec<(u32, GpuInstance)> = Vec::new();
        let mut jobs = Vec::new();
        // Hidden patches no longer wanted go back to the pool (still hidden).
        let free = &mut self.free;
        self.hidden.retain(|key, (slot, _)| { if wanted.contains(key) { return true; } free.push(*slot); stats.freed += 1; false });
        let mut new: Vec<(Node, u32)> = wanted.iter().filter(|k| !self.slots.contains_key(k) && !self.hidden.contains_key(k)).copied().collect();
        // Coarse first: if the pool still runs out, far ground stays and only
        // some detail goes missing.
        new.sort_by_key(|(n, m)| (std::cmp::Reverse(n.level), n.ix, n.iz, *m));
        let budget = self.settings.build_budget.max(1);
        // With nothing shown yet (the first frame) there is nothing to keep.
        if new.len() > budget && new.len() <= self.free.len() && !self.slots.is_empty() {
            // Build ahead, hidden; the shown set stays as it is.
            for key in new.into_iter().take(budget) {
                let slot = self.free.pop().unwrap();
                jobs.push(self.job(key, slot));
                let inst = self.shown_instance(key.0, slot);
                self.hidden.insert(key, (slot, inst));
                stats.built += 1;
            }
            stats.pending = wanted.len() - self.slots.keys().filter(|k| wanted.contains(*k)).count() - self.hidden.len();
            let slides = self.slides.go_on(now_s, span_s);
            let landed = self.landed(&slides, &[]);
            return Plan { stats, changed, jobs, slides, landed };
        }
        // Swap: everything wanted is built by the end of this frame (or the
        // pool has no room to build ahead, which is the old behaviour).
        // The old ground under each new patch, before its slots are let go.
        let slid = span_s > 0.0 && !self.shown.is_empty();
        let root = self.settings.root_level;
        let mut sources = Vec::new();
        let mut under = |n: Node| slid.then(|| slide::sources(&self.shown, n, root, &mut sources)).flatten();
        let hidden: Vec<_> = self.hidden.drain().map(|(key, at)| (key, at, under(key.0))).collect();
        let new: Vec<_> = new.into_iter().map(|key| (key, under(key.0))).collect();
        let mut gone = Vec::new();
        self.slots.retain(|key, slot| {
            if wanted.contains(key) { return true; }
            gone.push(*slot);
            self.shown.remove(&key.0);
            self.free.push(*slot);
            changed.push((*slot, hidden_instance(&self.spec, *slot)));
            stats.freed += 1;
            false
        });
        let mut fresh = Vec::with_capacity(hidden.len() + new.len());
        let mut show = |shown: &mut HashMap<Node, u32>, (n, mask): (Node, u32), slot, from: Option<slide::Under>| {
            shown.insert(n, slot);
            fresh.extend(from.map(|from| (slot, mask, from)));
        };
        for (key, (slot, inst), from) in hidden {
            changed.push((slot, inst));
            self.slots.insert(key, slot);
            show(&mut self.shown, key, slot, from);
        }
        for (key, from) in new {
            let Some(slot) = self.free.pop() else { stats.overflow += 1; continue; };
            jobs.push(self.job(key, slot));
            changed.push((slot, self.shown_instance(key.0, slot)));
            self.slots.insert(key, slot);
            show(&mut self.shown, key, slot, from);
            stats.built += 1;
        }
        let slides = self.slides.swap(&gone, fresh, sources, self.cut_all, now_s, span_s);
        // A selection still on its way from the last place does not end a cut.
        let here = self.eyes.iter().all(|e| selection.views.iter().any(|v| v.pos.distance(*e) < CUT_M));
        if self.cut_waits && here {
            self.landing = Some(slides.jobs.iter().map(|j| j.slot).collect());
            (self.cut_waits, self.cut_all) = (false, false);
        }
        let landed = self.landed(&slides, &gone);
        // Stable: a slot let go and taken again is in here twice, and the
        // last one counts. The other way round its ground is missing.
        changed.sort_by_key(|c| c.0);
        if stats.overflow == 0 { self.settled = Some(wanted); }
        Plan { stats, changed, jobs, slides, landed }
    }

    /// Whether the last patch of a cut comes to rest in this batch.
    fn landed(&mut self, slides: &Slides, gone: &[u32]) -> bool {
        let Some(landing) = &mut self.landing else { return false };
        for slot in gone { landing.remove(slot); }
        for j in slides.jobs.iter().filter(|j| j.state == slide::DONE) { landing.remove(&j.slot); }
        let landed = landing.is_empty();
        if landed { self.landing = None; }
        landed
    }

    /// Choose this frame's patches, build the new ones on the GPU and hide
    /// the ones no longer needed. Call once per frame before rendering.
    pub fn update(&mut self, gpu: &Gpu, renderer: &Renderer, views: &[TerrainView]) -> Result<Stats, String> {
        let sun = renderer.terrain_shadow_sun();
        if self.sun != sun {
            self.sun = sun;
            self.stale = true;
        }
        // The last slides are not drawn yet: they read the ground on screen.
        if renderer.terrain_slides_wait() { return Ok(self.stats); }
        let Plan { stats, changed, jobs, slides, landed } = self.plan(views);
        self.stats = stats;
        // One upload from the first changed slot to the last: freed slots are
        // scattered, and every separate write costs more than the bytes between.
        if let (Some(&(first, _)), Some(&(last, _))) = (changed.first(), changed.last()) {
            for &(slot, instance) in &changed { self.instances[slot as usize] = instance; }
            renderer.write_procedural_instances(gpu, (self.spec.first_instance + first) as usize, &self.instances[first as usize..=last as usize])?;
        }
        if !jobs.is_empty() || !slides.jobs.is_empty() { renderer.queue_procedural_terrain(jobs, slides)?; }
        if landed { renderer.redraw_sun_maps(); }
        Ok(stats)
    }
}

fn hidden_instance(spec: &TerrainSpec, slot: u32) -> GpuInstance {
    GpuInstance {
        rows: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
        sphere: [0.0, -1.0e7, 0.0, 0.0],
        first_cluster: spec.first_cluster + slot,
        cluster_count: 0,
        scale: 1.0,
        flags: PROCEDURAL | (GeometryCategory::Terrain as u32) << INSTANCE_CATEGORY_SHIFT,
    }
}

/// The leaf covering node `n`'s area at `n.level` or coarser, if any.
#[cfg(test)]
fn covering(leaves: &HashSet<Node>, mut n: Node, root: u32) -> Option<Node> {
    loop {
        if leaves.contains(&n) { return Some(n); }
        if n.level >= root { return None; }
        n = n.parent();
    }
}

/// Balance the initial LOD splits, from finest to coarsest. Each of the four
/// children of a split must face neighbours no coarser than the split itself.
/// Across its edges and corners these neighbours belong to just four parents
/// at the next level. Request those parent splits, stopping at the selected
/// world boundary. Requests can only propagate towards coarser levels.
fn balanced_leaves(roots: HashSet<Node>, mut splits: Vec<HashSet<Node>>, root: u32) -> HashSet<Node> {
    for level in 1..root {
        let (finer, coarser) = splits.split_at_mut(level as usize + 1);
        let parents = &mut coarser[0];
        for &n in &finer[level as usize] {
            let parent = n.parent();
            let dx = if n.ix & 1 == 0 { -1 } else { 1 };
            let dz = if n.iz & 1 == 0 { -1 } else { 1 };
            let to_root = root - parent.level;
            parents.insert(parent);
            for (x, z) in [(dx, 0), (0, dz), (dx, dz)] {
                let adjacent = Node { ix: parent.ix + x, iz: parent.iz + z, ..parent };
                let owner = Node { level: root, ix: adjacent.ix >> to_root, iz: adjacent.iz >> to_root };
                if roots.contains(&owner) { parents.insert(adjacent); }
            }
        }
    }
    let mut leaves = roots;
    for level in (1..=root).rev() {
        for &split in &splits[level as usize] {
            leaves.remove(&split);
            leaves.extend(split.children());
        }
    }
    leaves
}

/// The balanced terrain has at most one level between neighbours. A coarser
/// neighbour must therefore be a leaf in the parent's level. A patch occupies
/// one quadrant of its parent and can touch just three other such parents.
fn mask(leaves: &HashSet<Node>, n: Node, root: u32) -> u32 {
    if n.level == root { return 0; }
    let p = n.parent();
    let east = n.ix & 1 != 0;
    let south = n.iz & 1 != 0;
    let dx = if east { 1 } else { -1 };
    let dz = if south { 1 } else { -1 };
    let x = leaves.contains(&Node { ix: p.ix + dx, ..p });
    let z = leaves.contains(&Node { iz: p.iz + dz, ..p });
    let corner = (east as u32) + 2 * (south as u32);
    let mut m = 0;
    if x { m |= if east { 2 | 32 | 128 } else { 1 | 16 | 64 }; }
    if z { m |= if south { 8 | 64 | 128 } else { 4 | 16 | 32 }; }
    if !x && !z && leaves.contains(&Node { ix: p.ix + dx, iz: p.iz + dz, ..p }) {
        m |= 16 << corner;
    }
    m
}

impl TerrainSelection {
    /// Reuse stitch keys when a moving view changes a small part of the tree.
    /// A coarser leaf can change the stitch of a retained finer leaf only if
    /// it touches the perimeter of the coarser leaf's 2x2 footprint.
    fn updated_stitches(&self, leaves: &HashSet<Node>) -> Option<Arc<HashSet<(Node, u32)>>> {
        let limit = leaves.len() / 10;
        let changed: Vec<_> = leaves.symmetric_difference(&self.leaves).take(limit + 1).copied().collect();
        if changed.len() > limit { return None; }
        if changed.is_empty() { return Some(self.keys.clone()); }

        let root = self.root_level;
        let mut keys = (*self.keys).clone();
        let mut neighbours = HashSet::default();
        for n in changed {
            if self.leaves.contains(&n) {
                keys.remove(&(n, mask(&self.leaves, n, root)));
            } else {
                keys.insert((n, mask(leaves, n, root)));
            }
            if n.level == 0 { continue; }
            for dz in -1..=2 {
                for dx in -1..=2 {
                    if (0..=1).contains(&dx) && (0..=1).contains(&dz) { continue; }
                    let q = Node { level: n.level - 1, ix: n.ix * 2 + dx, iz: n.iz * 2 + dz };
                    if leaves.contains(&q) && self.leaves.contains(&q) { neighbours.insert(q); }
                }
            }
        }
        for n in neighbours {
            let before = mask(&self.leaves, n, root);
            let after = mask(leaves, n, root);
            if before != after {
                keys.remove(&(n, before));
                keys.insert((n, after));
            }
        }
        Some(Arc::new(keys))
    }
}

/// The GPU half, owned by the renderer.
pub(crate) struct TerrainRenderer {
    spec: TerrainSpec,
    pipeline: wgpu::ComputePipeline,
    waves: wgpu::ComputePipeline,
    displaced: std::sync::atomic::AtomicBool,
    rest: wgpu::Buffer,
    tables: wgpu::Buffer,
    clock_offset: u64,
    layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    jobs: Mutex<(wgpu::Buffer, wgpu::BindGroup)>,
    pending: Mutex<(Vec<Job>, slide::Batch)>,
    slider: slide::Slider,
    vertices: crate::topology::Topology,
    clusters: wgpu::Buffer,
    world: world_constraints::GpuWorld,
}

impl TerrainRenderer {
    pub fn new(gpu: &Gpu, spec: TerrainSpec, vertices: &crate::topology::Topology, clusters: &wgpu::Buffer, tables: &crate::scene_tables::SceneTables) -> Self {
        let source = format!("{}\n{}\n{}", terrain_field::WGSL, world_constraints::wgsl(0, 4), SHADER);
        let world = world_constraints::GpuWorld::new(gpu, spec.constraints.as_deref().unwrap_or(&world_constraints::World::empty()));
        let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some("procedural terrain"), source: wgpu::ShaderSource::Wgsl(source.into()) });
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let st = |read_only| wgpu::BufferBindingType::Storage { read_only };
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("procedural terrain"), entries: &[
            entry(0, wgpu::BufferBindingType::Uniform), entry(1, st(true)), entry(2, st(false)), entry(3, st(false)),
            entry(4, st(true)), entry(5, st(true)), entry(6, st(true)), entry(7, st(false)), entry(8, st(true))] });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("procedural terrain"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("procedural terrain build"), layout: Some(&pipeline_layout),
            module: &module, entry_point: Some("build"), compilation_options: Default::default(), cache: gpu.pipeline_cache() });
        let params = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("procedural terrain params"), size: 16 + std::mem::size_of::<terrain_field::Style>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let waves = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("terrain water motion"), layout: Some(&pipeline_layout),
            module: &module, entry_point: Some("displace"), compilation_options: Default::default(), cache: gpu.pipeline_cache() });
        // WaterRest in procedural_terrain.wgsl. Only fine wet patches populate the heights.
        let rest = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("terrain water rest heights"), size: 83 * 4 * u64::from(spec.capacity.max(1)),
            usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let jobs = Self::job_buffer(gpu, 1024);
        let bind = Self::bind(gpu, &layout, &params, &jobs, vertices, clusters, &world, &rest, &tables.buffer);
        let slider = slide::Slider::new(gpu, &spec);
        TerrainRenderer { spec, pipeline, layout, params, jobs: Mutex::new((jobs, bind)), pending: Default::default(), slider,
            waves, displaced: false.into(), rest, tables: tables.buffer.clone(), clock_offset: tables.terrain - 16,
            vertices: vertices.clone(), clusters: clusters.clone(), world }
    }

    fn job_buffer(gpu: &Gpu, count: usize) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("procedural terrain jobs"), size: (count * std::mem::size_of::<Job>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
    }

    #[allow(clippy::too_many_arguments)]
    fn bind(gpu: &Gpu, layout: &wgpu::BindGroupLayout, params: &wgpu::Buffer, jobs: &wgpu::Buffer, vertices: &crate::topology::Topology, clusters: &wgpu::Buffer,
        world: &world_constraints::GpuWorld, rest: &wgpu::Buffer, tables: &wgpu::Buffer) -> wgpu::BindGroup {
        let [w0, w1, w2] = world.entries(4);
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("procedural terrain"), layout, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: jobs.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: vertices.vertices() },
            wgpu::BindGroupEntry { binding: 3, resource: clusters.as_entire_binding() }, w0, w1, w2,
            wgpu::BindGroupEntry { binding: 7, resource: rest.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 8, resource: tables.as_entire_binding() }] })
    }

    /// Validation readback: slot `slot`'s 81 vertices and its cluster words.
    pub fn debug_slot(&self, gpu: &Gpu, slot: u32, instances: &wgpu::Buffer) -> (Vec<f32>, Vec<u32>, Vec<f32>) {
        let read = |src: &wgpu::Buffer, offset: u64, bytes: u64| -> Vec<u8> {
            let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(src, offset, &dst, 0, bytes);
            gpu.submit([enc.finish()]);
            dst.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            let v = dst.slice(..).get_mapped_range().expect("mapped").to_vec();
            v
        };
        let v = read(&self.vertices.buffer, ((self.spec.first_vertex + slot * VERTS) * 32) as u64, (VERTS * 32) as u64);
        let c = read(&self.clusters, ((self.spec.first_cluster + slot) * 80) as u64, 80);
        let i = read(instances, ((self.spec.first_instance + slot) * 80) as u64, 80);
        (bytemuck::cast_slice(&v).to_vec(), bytemuck::cast_slice(&c).to_vec(), bytemuck::cast_slice(&i).to_vec())
    }

    pub fn contains_owner_range(&self, first: usize, count: usize) -> bool {
        let (a, b) = (self.spec.first_instance as usize, (self.spec.first_instance + self.spec.capacity) as usize);
        first < b && first.saturating_add(count) > a
    }

    /// Slides are queued that a frame must draw before the next plan.
    pub fn slides_wait(&self) -> bool { self.pending.lock().unwrap().1.must_draw() }

    pub fn queue(&self, jobs: Vec<Job>, slides: slide::Batch) {
        let mut pending = self.pending.lock().unwrap();
        pending.1 = slides;
        let pending = &mut pending.0;
        // A slot rebuilt twice before a frame keeps only its last job.
        let mut seen = HashSet::default();
        for j in jobs.iter() { seen.insert(j.slot); }
        pending.retain(|j| !seen.contains(&j.slot));
        pending.extend(jobs);
    }

    /// Build queued patches. Runs before every view and shadow pass. With
    /// `time` the pass writes its begin and end timestamps at that pair.
    pub fn encode(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, time: Option<(&wgpu::QuerySet, u32)>, clock: Option<f32>) -> bool {
        let (jobs, slides) = std::mem::take(&mut *self.pending.lock().unwrap());
        // On disable run once more to restore the undisplaced waterline.
        let was_active = self.displaced.swap(clock.is_some(), std::sync::atomic::Ordering::Relaxed);
        let animate = (was_active || clock.is_some()) && self.spec.capacity > 0;
        if jobs.is_empty() && slides.jobs.is_empty() && !animate { return false; }
        let mut held = self.jobs.lock().unwrap();
        let bytes = (jobs.len() * std::mem::size_of::<Job>()) as u64;
        if held.0.size() < bytes {
            let buffer = Self::job_buffer(gpu, jobs.len().next_power_of_two());
            let bind = Self::bind(gpu, &self.layout, &self.params, &buffer, &self.vertices, &self.clusters, &self.world, &self.rest, &self.tables);
            *held = (buffer, bind);
        }
        if !jobs.is_empty() {
            gpu.queue.write_buffer(&held.0, 0, bytemuck::cast_slice(&jobs));
            let params = [self.spec.first_vertex, self.spec.first_cluster, jobs.len() as u32, self.spec.seed];
            gpu.queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
            gpu.queue.write_buffer(&self.params, 16, bytemuck::bytes_of(&self.spec.style));
        }
        if animate {
            let wave = [clock.unwrap_or_default(), u32::from(clock.is_some()) as f32, 0., 0.];
            gpu.queue.write_buffer(&self.tables, self.clock_offset, bytemuck::cast_slice(&wave));
        }
        let slide = (!slides.jobs.is_empty()).then(|| self.slider.prepare(gpu, &self.spec, &slides,
            slide::Buffers { vertices: self.vertices.vertices(), clusters: &self.clusters, rest: &self.rest }));
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("procedural terrain"),
            timestamp_writes: time.map(|(query_set, i)| wgpu::ComputePassTimestampWrites { query_set, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }) });
        if let Some(bind) = &slide { self.slider.before_builds(&mut pass, bind, &slides); }
        pass.set_bind_group(0, &held.1, &[]);
        if !jobs.is_empty() {
            pass.set_pipeline(&self.pipeline);
            let n = jobs.len() as u32;
            pass.dispatch_workgroups(n.min(65535), n.div_ceil(65535), 1);
        }
        if let Some(bind) = &slide {
            self.slider.after_builds(&mut pass, bind, &slides);
            pass.set_bind_group(0, &held.1, &[]);
        }
        if animate {
            pass.set_pipeline(&self.waves);
            let n = self.spec.capacity;
            pass.dispatch_workgroups(n.min(65535), n.div_ceil(65535), 1);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projected_species_match_tree_rules_including_nonuniform_weights() {
        use crate::placement::{Cell, Spot, TerrainWorld, World};
        for name in ["swiss", "temperate", "alpine", "lowland", "tundra"] {
            let biome = crate::biome::Biome::named(name).unwrap();
            let world = TerrainWorld { seed: 115, style: &biome.terrain, constraints: None };
            let ground = world.ground(0., 0.);
            let trees = biome.rules().remove(0);
            let weights: Vec<_> = biome.flora.trees.iter().map(|&(_, w)| w).filter(|&w| w > 0.).collect();
            let cuts = species_thresholds(&weights).unwrap();
            for i in -512..512 {
                let cell = Cell::new(i, -i / 7, world.seed);
                let shape = (trees.shape)(&Spot { cell, ground, world: &world });
                let variant = cuts.iter().filter(|&&cut| cell.hash(7) >= cut).count();
                assert_eq!(variant as u32, shape.variant, "{name} at {i}");
                let scale = (0.75 + 0.5 * cell.hash(4)) * (0.9 + 0.25 * cell.hash(5));
                assert!((scale * biome.flora.tree_scale - shape.scale.y).abs() < 1e-6);
                assert_eq!(shape.lift, -0.2);
            }
        }
        assert_eq!(species_thresholds(&[2.]), Some([1.; 3]));
        for weights in [&[][..], &[0.], &[-1.], &[f32::NAN], &[1.; 5]] {
            assert!(species_thresholds(weights).is_none());
        }
    }

    #[test]
    fn forest_snow_line_follows_terrain_across_regions_and_palette_changes() {
        let mut scene = Scene::default();
        let ground = scene.add_material(Material { layer: -1, ..Material::zeroed() });
        let high = terrain_field::Style::swiss();
        let low = terrain_field::Style { snow_line: 600., ..high };
        let first = style_block(&mut scene, ground);
        reserve(&mut scene, 1, ground, 3, high);
        assert_eq!(scene.materials[first + 6].scale, high.snow_line);
        far_forest_site(&mut scene, ground, &low);
        let regions = crate::regions::Regions::split([low, high], glam::Vec2::ZERO, 512., glam::Vec2::X, 320., 0., 3);
        region_ground(&mut scene, ground, &regions, &[Default::default(); 2]);
        let mut palette = vegetation_style::VegetationStyle::default();
        palette.ground.snow[3] = 1.;
        vegetation_style(&mut scene, ground, &palette);
        let params = scene.materials[first + 6];
        assert_eq!(params.scale, low.snow_line);
        // The encoded pointer is one-based. Skipping the grid header
        // puts us at the first palette, four materials per region.
        let palettes = params.roughness as usize;
        for x in [-256., -38., 0., 67., 256.] {
            let snow_line: f32 = regions.mix(x, 0.).into_iter().map(|(kind, weight)| {
                scene.materials[palettes + 4 * kind as usize + 3].scale * weight
            }).sum();
            assert!((snow_line - regions.style_at(x, 0.).snow_line).abs() < 0.001);
        }
    }

    #[test]
    fn projected_sites_track_negative_cells_and_clear_on_stream_swap() {
        let mut scene = Scene::default();
        let ground = scene.add_material(Material { layer: -1, ..Material::zeroed() });
        let mut handover = StripHandover::new(&mut scene, ground);
        handover.reserve_sites(&mut scene, 40., 8.);
        let count = scene.materials.len();
        let centre = glam::Vec2::new(-1., 1.);
        // 11 by 11, first cell (-6,-5). Cross both component and material boundaries.
        let roots = [0, 23, 24, 71, 72, 120].into_iter().map(|bit| {
            Vec3::new((bit % 11 - 6) as f32 * 8. + 1., 0., (bit / 11 - 5) as f32 * 8. + 1.)
        });
        handover.update_sites(&mut scene, centre, roots);
        let at = (scene.materials[handover.params].flags >> 2) as usize;
        assert_eq!(scene.materials[at].tint, [-6., -5., 11.]);
        assert_eq!(scene.materials[at].scale, 32.);
        assert_eq!(scene.materials[at + 1].tint, [8388609., 1., 8388608.]);
        assert_eq!(scene.materials[at + 2].tint, [1., 0., 1.]);
        handover.update_sites(&mut scene, glam::Vec2::ZERO, std::iter::once(Vec3::splat(-200.)));
        assert_eq!(scene.materials.len(), count);
        assert_eq!(scene.materials[at].tint, [-5., -5., 11.]);
        assert_eq!(scene.materials[at + 1].tint, [0.; 3]);
        assert_eq!(scene.materials[at + 2].tint, [0.; 3]);
    }

    #[test]
    fn projected_stand_preserves_form_colour_and_resets_pairing() {
        let mut scene = Scene::default();
        let ground = scene.add_material(Material { layer: -1, ..Material::zeroed() });
        let mask = crate::tree_impostor::CrownProjection {
            side: [0.; 3], top: [0.; 3], layer: 7, size: Vec3::ONE, centre: Vec3::ZERO,
        };
        let mut forms = [(mask, None); 24];
        forms[23].1 = Some(Vec3::new(0.125, 0.0625, 0.25));
        forest_projections_with_albedo(&mut scene, ground, &forms);
        let at = style_block(&mut scene, ground);
        let first = scene.materials[at + 7].flags as usize;
        assert_eq!(scene.materials[first + 1].layer, -1);
        assert_eq!(scene.materials[first + 46].layer, 7);
        assert_eq!(scene.materials[first + 47].layer, i32::MIN | 512 | (256 << 10) | (1023 << 20));
        let handover = StripHandover::new(&mut scene, ground);
        let reset = |scene: &mut Scene| {
            far_forest_handover(scene, ground, [0.; 2], 680., 1100., 0.62, &Default::default());
        };
        reset(&mut scene);
        handover.pair_voxels(&mut scene);
        assert_eq!(scene.materials[at + 2].flags, 3);
        reset(&mut scene);
        assert_eq!(scene.materials[at + 2].flags, 1);
        forest_projections(&mut scene, ground, &[mask; 24]);
        assert_eq!(scene.materials[first + 47].layer, -1);
    }

    #[test]
    fn meadow_proxy_tracks_fade_and_turns_off_without_touching_ditches() {
        let mut scene = Scene::default();
        let material = scene.add_material(Material {
            tint: [1.; 3], layer: -1, roughness: 1., flags: 0, scale: 1., metal: 0.,
        });
        let at = style_block(&mut scene, material) + 7;
        scene.materials[at].tint[0] = 0.4;
        scene.materials[at].flags = 337;
        let mut options = crate::debug_settings::DebugRenderOptions {
            meadow_distance_scale: 0.5, ..Default::default()
        };
        let fade = [22., 36.];
        assert_eq!(meadow_proxy(&mut scene, material, fade, 0.68, options), Some(at));
        assert_eq!(scene.materials[at].tint, [0.4, 18., 0.68]);
        assert_eq!(scene.materials[at].roughness, 11.);
        assert_eq!(meadow_proxy(&mut scene, material, fade, 0.68, options), None);
        let unpack = |word: i32| {
            assert!(word < -1);
            [0, 10, 20].map(|shift| ((word >> shift) & 1023) as f32 / 4096.)
        };
        let green = unpack(scene.materials[at].layer);
        for (got, expected) in green.into_iter().zip([0.0341, 0.0577, 0.0153]) {
            assert!((got - expected).abs() < 1. / 4096.);
        }
        let dry = unpack(meadow_blade_colour(1., [1.; 3]));
        assert!(dry[0] > green[0] && dry[2] > green[2]);
        options.meadow_color_multiplier = [0., 1., 2.];
        assert_eq!(meadow_proxy(&mut scene, material, fade, 0.68, options), Some(at));
        let edited = unpack(scene.materials[at].layer);
        assert_eq!(edited[0], 0.);
        assert_eq!(edited[1], green[1]);
        assert!((edited[2] - 2. * green[2]).abs() <= 1. / 4096.);
        options.meadow_enabled = false;
        assert_eq!(meadow_proxy(&mut scene, material, fade, 0.68, options), Some(at));
        assert_eq!(scene.materials[at].layer, -1);
        assert_eq!(scene.materials[at].flags, 337);
        assert_eq!(scene.materials[at].tint, [0.4, 0., 0.]);
        assert_eq!(meadow_proxy(&mut scene, material, fade, 0., Default::default()), None);

        grass_cell_proxy(&mut scene, material, [12., 42.], 0.7, 0.4, [1.; 3]);
        let data = scene.materials[at];
        assert_eq!(data.flags, 337);
        assert_eq!(data.tint, [0.4, 42., -0.7]);
        assert_eq!(data.roughness, 12.);
        let pigment = crate::foliage_assembly::grass_pigment(0.4);
        assert!(Vec3::from_array(unpack(data.layer)).abs_diff_eq(pigment, 1. / 4096.));
        grass_cell_proxy(&mut scene, material, [12., 42.], 0., 0.4, [1.; 3]);
        assert_eq!(scene.materials[at].tint[1], 0.);
    }

    fn terrain() -> ProceduralTerrain {
        ProceduralTerrain::new(TerrainSpec { first_instance: 0, first_cluster: 0, first_vertex: 0, capacity: 1 << 16, seed: 1, style: terrain_field::Style::default(), constraints: None }, Settings::default())
    }

    // Independent oracle: repeatedly split an offending coarse neighbour
    // until the entire forest meets the 2:1 rule.
    fn reference_balance(mut leaves: HashSet<Node>, root: u32) -> HashSet<Node> {
        loop {
            let mut required = HashSet::default();
            for &n in &leaves {
                for dz in -1..=1 { for dx in -1..=1 {
                    let q = Node { ix: n.ix + dx, iz: n.iz + dz, ..n };
                    if let Some(c) = covering(&leaves, q, root) {
                        if c.level > n.level + 1 { required.insert(c); }
                    }
                }}
            }
            if required.is_empty() { return leaves; }
            for n in required {
                leaves.remove(&n);
                leaves.extend(n.children());
            }
        }
    }

    fn reference_mask(leaves: &HashSet<Node>, n: Node, root: u32) -> u32 {
        let coarser = |dx: i32, dz: i32| {
            covering(leaves, Node { ix: n.ix + dx, iz: n.iz + dz, ..n }, root)
                .is_some_and(|c| c.level > n.level)
        };
        let mut m = 0;
        for (bit, (dx, dz)) in [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().enumerate() {
            if coarser(dx, dz) { m |= 1 << bit; }
        }
        for (bit, (dx, dz)) in [(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().enumerate() {
            if coarser(dx, 0) || coarser(0, dz) || coarser(dx, dz) { m |= 16 << bit; }
        }
        m
    }

    #[test]
    fn balanced_leaves_and_stitches_match_neighbour_search() {
        let root = 7;
        // A hole, a disconnected island and negative coordinates exercise
        // the root boundary and all four parent quadrants.
        let roots: HashSet<_> = [(-1, -1), (0, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (3, -2)]
            .into_iter().map(|(ix, iz)| Node { level: root, ix, iz }).collect();
        let mut leaves = roots.clone();
        let mut splits = vec![HashSet::default(); root as usize + 1];
        let mut seed = 13u32;
        let mut previous: Option<TerrainSelection> = None;
        let mut reused = 0;
        for step in 0..250 {
            let mut ordered: Vec<_> = leaves.iter().copied().filter(|n| n.level > 0).collect();
            ordered.sort_by_key(|n| (n.level, n.ix, n.iz));
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = ordered[seed as usize % ordered.len()];
            leaves.remove(&n);
            leaves.extend(n.children());
            splits[n.level as usize].insert(n);
            if step % 7 == 0 || step == 249 {
                let expected = reference_balance(leaves.clone(), root);
                let actual = balanced_leaves(roots.clone(), splits.clone(), root);
                assert_eq!(actual, expected, "split {step}");
                let keys: HashSet<_> = expected.iter().map(|&n| (n, reference_mask(&expected, n, root))).collect();
                for &(n, m) in &keys { assert_eq!(mask(&actual, n, root), m, "{n:?}"); }
                if let Some(cached) = previous.as_ref().and_then(|p| p.updated_stitches(&actual)) {
                    assert_eq!(*cached, keys, "incremental stitches after split {step}");
                    reused += 1;
                }
                let next = TerrainSelection { views: Vec::new(), root_level: root, leaves: actual, keys: Arc::new(keys), finest: 0, heights: HashMap::default(), lod: 1.0 };
                assert!(Arc::ptr_eq(&next.keys, &next.updated_stitches(&next.leaves).unwrap()));
                previous = Some(next);
            }
        }
        assert!(reused > 0, "never exercised a small topology change");
    }

    #[test]
    fn ridge_casting_onto_a_near_receiver_uses_its_projected_shadow_error() {
        let settings = Settings::default();
        let receiver = Vec3::new(-23.52, 653.95, -125.20);
        let sun = Vec3::new(0.6243382, 0.4694716, 0.6243382);
        let ridge = receiver + 593.2 * sun;
        for displacement in [0.0, 2.6] {
            let pos = receiver + Vec3::Y * 1.7 - Vec3::Z * displacement;
            let camera = Camera { pos, target: pos - Vec3::Z, fov_y: 1.0, near: 0.05 };
            let view = TerrainView::new(&camera, 2560, 1440);
            assert!(view.shadow_needs_detail(Some(sun), ridge, 30.0, 8.0, 1.0, &settings, 1.0));
            assert!(!view.shadow_needs_detail(Some(sun), ridge, 8.0, 2.0, 0.5, &settings, 1.0));
            assert!(!view.shadow_needs_detail(Some(sun), ridge + Vec3::X * 1500.0, 30.0, 8.0, 1.0, &settings, 1.0));
            assert!(!view.shadow_needs_detail(None, ridge, 30.0, 8.0, 1.0, &settings, 1.0));
        }
    }

    #[test]
    fn swiss_shelf_resolves_before_the_approach() {
        let mut t = ProceduralTerrain::new(TerrainSpec { first_instance: 0, first_cluster: 0, first_vertex: 0, capacity: 24576,
            seed: 115, style: terrain_field::Style::swiss(), constraints: None }, Settings::default());
        let start = Vec3::new(1393.572, 91.529, -1549.1415);
        let forward = Vec3::new(0.955, -0.118, 0.274);
        for metres in [0.0, 14.0, 28.0, 42.0] {
            let pos = start + metres * forward;
            let camera = Camera { pos, target: pos + forward, fov_y: 60f32.to_radians(), near: 0.05 };
            let leaves = t.select_within_budget(&[TerrainView::new(&camera, 1600, 842)]);
            // The crest crosses several patch boundaries. A coarse
            // neighbour here can drag an otherwise settled face down.
            for x in 1444..1454 {
                for z in -1539..-1530 {
                    let at = Node { level: 0, ix: (x as f32 / t.size(0)).floor() as i32, iz: (z as f32 / t.size(0)).floor() as i32 };
                    let n = covering(&leaves, at, t.settings.root_level).unwrap();
                    assert!(t.cell(n.level) <= 0.25, "coarse rock at {x},{z} after {metres} m: {n:?}");
                }
            }
        }
    }

    #[test]
    fn selection_is_balanced_and_detailed_near_the_camera() {
        let mut t = terrain();
        let y = terrain_field::height(10.0, 20.0, 1, &terrain_field::Style::default());
        let pos = Vec3::new(10.0, y + 1.7, 20.0);
        let camera = Camera { pos, target: pos + Vec3::new(1.0, -0.1, 0.3), fov_y: 1.0, near: 0.1 };
        let views = [TerrainView::new(&camera, 1920, 1080)];
        let leaves = t.select(&views);
        let finest = leaves.iter().map(|n| n.level).min().unwrap();
        assert!(finest <= 2, "fine patches near the camera: finest {finest}, camera {pos:?}");
        for &n in &leaves {
            for dz in -1..=1 { for dx in -1..=1 {
                if let Some(c) = covering(&leaves, Node { level: n.level, ix: n.ix + dx, iz: n.iz + dz }, t.settings.root_level) {
                    assert!(c.level <= n.level + 1, "unbalanced {n:?} next to {c:?}");
                }
            }}
        }
        let mut hist = std::collections::BTreeMap::new();
        for n in &leaves { *hist.entry(n.level).or_insert(0) += 1; }
        let mut raw = HashSet::default();
        let mut stack: Vec<Node> = Vec::new();
        let rs = t.size(t.settings.root_level);
        for ix in -3..=3 { for iz in -3..=3 { stack.push(Node { level: t.settings.root_level, ix, iz }); } }
        let cones: Vec<_> = views.iter().map(|v| (*v, v.cone(t.settings.cone_margin_deg.to_radians()))).collect();
        while let Some(n) = stack.pop() { if t.wants_split(n, &cones) { stack.extend(n.children()); } else { raw.insert(n); } }
        let mut seen = 0; let mut far = Vec::new();
        for n in leaves.iter().filter(|n| n.level == 6) {
            let size = t.size(6);
            let c = Vec3::new((n.ix as f32 + 0.5) * size, views[0].pos.y, (n.iz as f32 + 0.5) * size);
            if views[0].sees(c, size) { seen += 1; }
            far.push((c - views[0].pos).length() as i32);
        }
        far.sort();
        eprintln!("cam {:?} level6 seen {seen} dist p10 {} p50 {} p90 {}", views[0].pos, far[far.len()/10], far[far.len()/2], far[far.len()*9/10]);
        eprintln!("{} patches {:?}, unbalanced {} root size {rs}", leaves.len(), hist, raw.len());
        assert!(leaves.len() < 20000, "{} patches", leaves.len());
    }

    /// Joep's playtest spot (x 164, z -163, 46 m up), a 5K view at `yaw_deg`.
    fn turn_view(t: &ProceduralTerrain, yaw_deg: f32) -> TerrainView {
        let probe = Node { level: 2, ix: (164.0 / t.size(2)).floor() as i32, iz: (-163.0 / t.size(2)).floor() as i32 };
        let pos = Vec3::new(164.0, t.sample(probe).0 + 46.0, -163.0);
        let yaw = yaw_deg.to_radians();
        TerrainView::new(&Camera { pos, target: pos + Vec3::new(-yaw.sin(), -0.03, -yaw.cos()), fov_y: 65f32.to_radians(), near: 0.05 }, 5120, 2880)
    }

    #[test]
    fn turns_build_within_budget_and_show_whole_selections() {
        let mut t = terrain();
        let budget = t.settings.build_budget;
        let mut now_s = 0.0;
        while t.plan_at(&[turn_view(&t, 0.0)], now_s).stats.pending > 0 {}
        let mut shown: HashSet<(Node, u32)> = t.slots.keys().copied().collect();
        let mut deferred = 0;
        for step in 1..=12 {
            let view = turn_view(&t, step as f32 * 30.0);
            for _ in 0..64 {
                let plan = t.plan_at(&[view], now_s);
                now_s += 1.0 / 60.0;
                assert!(plan.jobs.len() <= budget, "{} builds in one frame", plan.jobs.len());
                let now: HashSet<(Node, u32)> = t.slots.keys().copied().collect();
                let wanted = (*t.selection.as_ref().unwrap().keys).clone();
                // The shown set is the previous selection or the new one,
                // never a mix with holes or overlaps.
                assert!(now == shown || now == wanted, "partial swap at step {step}");
                if now != shown { shown = now; }
                if plan.stats.pending == 0 && shown == wanted { break; }
                deferred += 1;
            }
            assert_eq!(shown, *t.selection.as_ref().unwrap().keys, "step {step} never completed");
        }
        assert!(deferred > 0, "no turn needed more than one frame's budget");
    }

    #[test]
    fn turns_change_far_fewer_patches_than_with_eightfold_offscreen() {
        let worst = |settings: Settings| {
            let mut t = ProceduralTerrain::new(TerrainSpec { first_instance: 0, first_cluster: 0, first_vertex: 0, capacity: 1 << 16, seed: 1,
                style: terrain_field::Style::default(), constraints: None }, settings);
            let mut prev = HashSet::default();
            let mut worst = 0;
            for step in 0..=24 {
                let view = turn_view(&t, step as f32 * 30.0);
                t.wanted(&[view]);
                let keys = (*t.selection.as_ref().unwrap().keys).clone();
                if step > 12 { worst = worst.max(keys.difference(&prev).count()); }
                prev = keys;
            }
            worst
        };
        let old = worst(Settings { offscreen_factor: 8.0, cone_margin_deg: 0.0, ..Settings::default() });
        let new = worst(Settings::default());
        assert!(new * 10 <= old * 9, "worst new patches per 30 degree turn: {new}, was {old}");
    }

    /// A headset over the Alps, and a sight of 0.3, 0.08 or 0.02 radians.
    fn headset(t: &ProceduralTerrain) -> (TerrainView, impl Fn(f32, f32) -> TerrainView + use<>) {
        let pos = turn_view(t, 0.0).pos;
        (TerrainView::all_round(pos, 650.0), move |fov: f32, yaw: f32| TerrainView::new(&Camera { pos, target: pos + Vec3::new(-yaw.sin(), -0.1, -yaw.cos()), fov_y: fov, near: 0.5 }, 512, 400))
    }

    #[test]
    fn a_turning_head_leaves_the_ground_alone_in_a_view_all_round() {
        let mut t = terrain();
        let (round, _) = headset(&t);
        t.plan(&[round]);
        while t.plan(&[round]).stats.pending > 0 {}
        let near = TerrainView::all_round(round.pos + Vec3::X * 0.1, 650.0);
        let plan = t.plan(&[near]);
        assert!(plan.jobs.is_empty() && plan.changed.is_empty());
        // It holds what a camera would want in every direction.
        let leaves = t.select(&[round]);
        for yaw in [0.0f32, 1.5, 3.0, 4.5] {
            let look = TerrainView { forward: Vec3::new(-yaw.sin(), -0.1, -yaw.cos()).normalize(), cos_half_cone: 0.6, ..round };
            for n in t.select(&[look]) { assert!(covering(&leaves, n, t.settings.root_level).is_none_or(|c| c == n), "{n:?} is coarser all round"); }
        }
    }

    #[test]
    fn a_magnified_view_refines_what_it_shows_and_nothing_else() {
        let mut t = terrain();
        let (round, sight) = headset(&t);
        let all = t.select(&[round]);
        for fov in [0.3f32, 0.08, 0.02] {
            let v = sight(fov, 0.4);
            let with = t.select(&[round, v]);
            assert!(with.len() < all.len() * 3, "{} patches, {} without the sight of {fov}", with.len(), all.len());
            let behind = |n: &Node| { let size = t.size(n.level); let c = Vec3::new((n.ix as f32 + 0.5) * size, v.pos.y, (n.iz as f32 + 0.5) * size) - v.pos; c.dot(v.forward) < -size * 4.0 - 40.0 };
            let changed = with.difference(&all).filter(|n| behind(n)).count();
            assert!(changed < 40, "{changed} patches behind a sight of {fov} changed");
        }
    }

    #[test]
    fn the_edge_of_a_far_lake_gets_finer_cells_than_the_land_round_it() {
        // Along the glacial lake of water_moves_cached_patches_on_gpu.
        let mut t = ProceduralTerrain::new(TerrainSpec { first_instance: 0, first_cluster: 0, first_vertex: 0, capacity: 16_000, seed: 115,
            style: terrain_field::Style::swiss(), constraints: None }, Settings::default());
        let view = TerrainView::all_round(Vec3::new(-801.0, 400.0, 1100.0), 650.0);
        let finest = |t: &mut ProceduralTerrain| {
            let leaves = t.select(&[view]);
            let (mut shore, mut land) = (Vec::new(), Vec::new());
            for n in &leaves {
                let size = t.size(n.level);
                let d = glam::Vec2::new((n.ix as f32 + 0.5) * size + 801.0, (n.iz as f32 + 0.5) * size - 1100.0).length();
                if (800.0..1200.0).contains(&d) { if t.sample(*n).2 { shore.push(t.cell(n.level)) } else { land.push(t.cell(n.level)) } }
            }
            let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
            (leaves.len(), mean(&shore), mean(&land))
        };
        let (with, shore, _) = finest(&mut t);
        t.settings.shore_error = 0.0;
        let (without, before, _) = finest(&mut t);
        assert!(shore < 0.7 * before, "cells along the water {before} to {shore} m");
        assert!(with < without * 3 / 2, "{without} to {with} patches");
    }

    #[test]
    fn a_full_pool_coarsens_the_magnified_view_first() {
        let mut t = ProceduralTerrain::new(TerrainSpec { first_instance: 0, first_cluster: 0, first_vertex: 0, capacity: 24_576, seed: 1,
            style: terrain_field::Style::alpine(), constraints: None }, Settings::default());
        let (round, sight) = headset(&t);
        let all = t.select(&[round]);
        assert!(all.len() < 22_000);
        let views = [round, TerrainView { pixels_per_radian: 60_000.0, ..sight(0.08, 0.4) }];
        assert!(t.select(&views).len() > 24_576);
        let fitted = t.select_within_budget(&views);
        assert!(fitted.len() <= 22_118);
        for n in &all { assert!(covering(&fitted, *n, t.settings.root_level).is_none_or(|c| c == *n), "{n:?} went coarser for the sight's sake"); }
    }

    #[test]
    fn water_moves_cached_patches_on_gpu() {
        let Ok(gpu) = Gpu::new() else { return };
        let gpu = &gpu;
        let topology = crate::topology::Topology::new(gpu, "wave test", [2 * 81 * 32, 0, 0], wgpu::BufferUsages::COPY_SRC);
        let clusters = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 2 * 80,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let ext = crate::material_maps::Extension::new(vec![], &Scene::default());
        let tables = crate::scene_tables::SceneTables::new(gpu, &[], &[], &[], &[], &[], &[], &ext, topology.starts(), [0; 3]);
        let spec = TerrainSpec { first_vertex: 0, first_cluster: 0, first_instance: 0, capacity: 2, seed: 115,
            style: terrain_field::Style::swiss(), constraints: None };
        let terrain = TerrainRenderer::new(gpu, spec, &topology, &clusters, &tables);
        // Two adjacent patches on a level lake at y=112. Fine east edge
        // joins the first half of the coarse west edge.
        terrain.queue(vec![
            Job { origin: [-801., 100.], spacing: 0.125, mask: 2 | 32 | 128, ..Job::default() },
            Job { origin: [-800., 100.], spacing: 0.25, slot: 1, ..Job::default() },
        ], Slides::default());
        let draw = |clock| {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            assert!(terrain.encode(gpu, &mut enc, None, clock));
            gpu.submit([enc.finish()]);
            let heights = |slot| terrain.debug_slot(gpu, slot, &clusters).0.chunks_exact(8).map(|p| p[1]).collect::<Vec<_>>();
            let (fine, coarse) = (heights(0), heights(1));
            for j in 0..9 {
                let expected = 0.5 * (coarse[j / 2 * 9] + coarse[(j + 1) / 2 * 9]);
                assert!((fine[j * 9 + 8] - expected).abs() < 0.0001);
            }
            fine
        };
        let rest = draw(None);
        assert!(rest.iter().all(|y| (y - 112.).abs() < 0.0001));
        let wind = draw(Some(0.));
        assert_ne!(wind, draw(Some(0.4)));
        assert_eq!(wind, draw(Some(0.)));
        let mut wakes = crate::water::Wakes::default();
        wakes.disturb(0, Vec3::new(-800.5, 112., 100.5), 1., 1.);
        tables.write_water(gpu, &wakes, 1.);
        let hit = draw(Some(0.));
        assert!(hit[40] > wind[40] + 0.07);
        tables.write_water(gpu, &wakes, 1.15);
        let ring = draw(Some(0.));
        assert!(ring[36] > wind[36] + 0.06);
        tables.write_water(gpu, &wakes, 2.);
        assert_eq!(draw(Some(0.)), wind);
        assert_eq!(draw(None), rest);
    }

    #[test]
    fn build_shader_validates() {
        let source = format!("{}\n{}\n{}", terrain_field::WGSL, world_constraints::wgsl(0, 4), SHADER);
        let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        assert_eq!(std::mem::size_of::<Job>(), 32);
    }

    /// Every plan's slides, checked against what the last one showed.
    #[test]
    fn walking_slides_new_detail_in_and_then_rests() {
        let mut t = terrain();
        let mut view = turn_view(&t, 40.0);
        let mut now = 0.0;
        while t.plan_at(&[view], now).stats.pending > 0 {}
        let (mut finer, mut coarser, mut swaps) = (0, 0, 0);
        for _ in 0..80 {
            view.pos += Vec3::new(0.0, 0.0, -1.0);
            now += 0.05;
            let old = t.shown.clone();
            let plan = t.plan_at(&[view], now);
            assert_eq!(t.shown.len(), t.slots.len());
            for ((n, _), slot) in &t.slots { assert_eq!(t.shown[n], *slot); }
            if !plan.slides.begins { continue; }
            swaps += 1;
            let mut keeps = HashSet::default();
            for j in &plan.slides.jobs {
                assert!(keeps.insert(j.keep), "two slides in one place");
                assert!(t.slots.values().any(|&s| s == j.slot), "a sliding slot is shown");
                if j.state != slide::STARTS { continue; }
                let first = &plan.slides.sources[j.first as usize];
                assert!(old.values().any(|&s| s == first.slot), "it starts from ground that was shown");
                finer += usize::from(first.scale < 1.0);
                coarser += usize::from(first.scale > 1.0);
            }
            // Whatever was built is seen to slide.
            for j in &plan.jobs { assert!(plan.slides.jobs.iter().any(|s| s.slot == j.slot)); }
        }
        assert!(finer > 0 && coarser > 0, "{finer} finer, {coarser} coarser");
        assert!(swaps <= 17, "{swaps} swaps in 4 s");
        for _ in 0..40 { now += 0.05; t.plan_at(&[view], now); }
        assert!(t.plan_at(&[view], now).slides.jobs.is_empty(), "a still view comes to rest");
        // A cut elsewhere shows its ground at once.
        view.pos.x += 3000.0;
        let mut plan = t.plan_at(&[view], now + 0.01);
        while plan.stats.pending > 0 { plan = t.plan_at(&[view], now + 0.02); }
        assert!(plan.slides.jobs.is_empty());
    }

    /// A swap that lets go of a slot and takes it again uploads the new patch.
    #[test]
    fn every_patch_of_a_swap_is_there_after_it() {
        let mut t = terrain();
        let mut view = turn_view(&t, 40.0);
        let mut uploaded: HashMap<u32, GpuInstance> = HashMap::default();
        let mut twice = 0;
        for step in 0..60 {
            view.pos += Vec3::new(0.0, 0.0, -12.0);
            let plan = t.plan_at(&[view], f64::from(step));
            twice = twice.max(plan.changed.windows(2).filter(|w| w[0].0 == w[1].0).count());
            uploaded.extend(plan.changed);
            for (n, slot) in &t.slots { assert_eq!(uploaded[slot].cluster_count, 1, "step {step}: {n:?} is missing"); }
        }
        assert!(twice > 20, "{twice} slots used again in one swap");
    }

    /// A cut has the sun maps redrawn once, when its own ground is at rest;
    /// flying on never does.
    #[test]
    fn only_a_cut_lands_and_it_lands_once() {
        let mut t = terrain();
        let mut view = turn_view(&t, 40.0);
        let still = TerrainView { pos: view.pos, ..view };
        let mut now = 0.0;
        for _ in 0..80 { now += 0.05; t.plan_at(&[view, still], now); }
        for _ in 0..80 {
            view.pos += Vec3::new(0.0, 0.0, -1.0);
            now += 0.05;
            assert!(!t.plan_at(&[view, still], now).landed);
        }
        // One view cuts: its ground slides, and lands when that is done.
        for (both, waits) in [(false, true), (true, false)] {
            view.pos.x += 3000.0;
            let views = [view, if both { TerrainView { pos: view.pos, ..still } } else { still }];
            let (mut landed, mut slid) = (0, false);
            for _ in 0..80 {
                now += 0.05;
                let plan = t.plan_at(&views, now);
                slid |= plan.slides.jobs.iter().any(|j| j.state == slide::GOES_ON);
                if plan.landed {
                    landed += 1;
                    assert!(plan.slides.jobs.iter().all(|j| j.state == slide::DONE), "at rest");
                }
            }
            assert_eq!((landed, slid), (1, waits), "all views cut: {both}");
        }
    }

    /// Four levels of ground swap for one another on the GPU.
    #[test]
    fn a_change_of_detail_starts_from_the_ground_on_screen_and_never_tears() {
        let Ok(gpu) = Gpu::new() else { return };
        let gpu = &gpu;
        let capacity = 400u32;
        let topology = crate::topology::Topology::new(gpu, "slide test", [u64::from(capacity) * 81 * 32, 0, 0], wgpu::BufferUsages::COPY_SRC);
        let clusters = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(capacity) * 80,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let ext = crate::material_maps::Extension::new(vec![], &Scene::default());
        let tables = crate::scene_tables::SceneTables::new(gpu, &[], &[], &[], &[], &[], &[], &ext, topology.starts(), [0; 3]);
        let spec = TerrainSpec { first_vertex: 0, first_cluster: 0, first_instance: 0, capacity, seed: 115,
            style: terrain_field::Style::swiss(), constraints: None };
        let terrain = TerrainRenderer::new(gpu, spec.clone(), &topology, &clusters, &tables);
        let t = ProceduralTerrain::new(spec, Settings::default());
        let mut slides = slide::Slides::new(capacity);
        // One root of level 6 at a mountain side, and how it is divided.
        let root = Node { level: 6, ix: 3, iz: -4 };
        let divide = |to: &dyn Fn(Node) -> bool| {
            let (mut splits, mut open) = (vec![HashSet::default(); 7], vec![root]);
            while let Some(n) = open.pop() {
                if to(n) { splits[n.level as usize].insert(n); open.extend(n.children()); }
            }
            balanced_leaves(std::iter::once(root).collect(), splits, 6)
        };
        type Shown = HashMap<Node, (u32, u32)>;
        let draw = |jobs: Vec<Job>, batch: Slides| {
            terrain.queue(jobs, batch);
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            terrain.encode(gpu, &mut enc, None, None);
            gpu.submit([enc.finish()]);
        };
        let points = |shown: &Shown| -> HashMap<Node, Vec<Vec3>> {
            shown.iter().map(|(&n, &(slot, _))| (n, terrain.debug_slot(gpu, slot, &clusters).0.chunks_exact(8).map(|p| Vec3::new(p[0], p[1], p[2])).collect())).collect()
        };
        // Height of drawn ground at a point, by its triangles.
        let height = |ground: &HashMap<Node, Vec<Vec3>>, x: f32, z: f32| {
            let mut found = Vec::new();
            for (n, p) in ground {
                let cell = t.cell(n.level);
                let g = glam::Vec2::new(x / cell - n.ix as f32 * 8.0, z / cell - n.iz as f32 * 8.0);
                if g.min_element() < -1e-3 || g.max_element() > 8.001 { continue; }
                let c = g.floor().clamp(glam::Vec2::ZERO, glam::Vec2::splat(7.0));
                let f = g - c;
                let i = (c.x + 9.0 * c.y) as usize;
                let (a, b, d, e) = (p[i].y, p[i + 1].y, p[i + 9].y, p[i + 10].y);
                found.push(if (c.x + c.y) as i32 & 1 == 0 {
                    if f.x + f.y <= 1.0 { a + (b - a) * f.x + (d - a) * f.y } else { e + (d - e) * (1.0 - f.x) + (b - e) * (1.0 - f.y) }
                } else if f.x >= f.y { b + (a - b) * (1.0 - f.x) + (e - b) * f.y } else { d + (e - d) * f.x + (a - d) * (1.0 - f.y) });
            }
            found
        };
        // All patches that meet at a point agree on it.
        let whole = |ground: &HashMap<Node, Vec<Vec3>>, when: &str| {
            for p in ground.values() {
                for (k, v) in p.iter().enumerate() {
                    if (1..8).contains(&(k % 9)) && (1..8).contains(&(k / 9)) { continue; }
                    for y in height(ground, v.x, v.z) { assert!((y - v.y).abs() < 0.02, "{when}: a gap of {} m at {v}", y - v.y); }
                }
            }
        };
        let size0 = t.size(0);
        let towards = move |x: f32, z: f32, reach: f32| move |n: Node| {
            let s = size0 * (1u32 << n.level) as f32;
            let c = glam::Vec2::new((n.ix as f32 + 0.5) * s, (n.iz as f32 + 0.5) * s);
            let b = size0 * 64.0;
            n.level > 1 && (c - glam::Vec2::new((3.0 + x) * b, (-4.0 + z) * b)).abs().max_element() < s * reach
        };
        let steps: Vec<HashSet<Node>> = vec![divide(&towards(0.2, 0.2, 1.6)), divide(&towards(0.5, 0.4, 1.6)), divide(&towards(0.9, 0.9, 1.6)),
            // All of it coarser than five levels at once, and back.
            divide(&|n: Node| n.level > 5), divide(&towards(0.2, 0.2, 1.6))];
        let mut shown: Shown = HashMap::default();
        let mut free: Vec<u32> = (0..capacity).rev().collect();
        let mut now = 0.0;
        for (step, leaves) in steps.iter().enumerate() {
            let before = points(&shown);
            let by_node: HashMap<Node, u32> = shown.iter().map(|(&n, s)| (n, s.0)).collect();
            let mut gone = Vec::new();
            shown.retain(|n, &mut (slot, m)| {
                let stays = leaves.contains(n) && mask(leaves, *n, 6) == m;
                if !stays { gone.push(slot); free.push(slot); }
                stays
            });
            let (mut jobs, mut fresh, mut sources) = (Vec::new(), Vec::new(), Vec::new());
            for &n in leaves {
                if shown.contains_key(&n) { continue; }
                let (slot, m) = (free.pop().expect("room"), mask(leaves, n, 6));
                jobs.push(t.job((n, m), slot));
                if step > 0 { fresh.push((slot, m, slide::sources(&by_node, n, 6, &mut sources).expect("ground below"))); }
                shown.insert(n, (slot, m));
            }
            draw(jobs.clone(), slides.swap(&gone, fresh, sources, false, now, 1.0));
            if step == 0 { whole(&points(&shown), "as built"); continue; }
            let start = points(&shown);
            whole(&start, &format!("at swap {step}"));
            for (n, p) in &start {
                let m = shown[n].1;
                for (k, v) in p.iter().enumerate() {
                    // Points on a coarser patch's line are that patch's.
                    let (i, j) = (k % 9, k / 9);
                    if (j & 1 == 1 && ((i == 0 && m & 1 != 0) || (i == 8 && m & 2 != 0))) || (i & 1 == 1 && ((j == 0 && m & 4 != 0) || (j == 8 && m & 8 != 0))) { continue; }
                    let was = height(&before, v.x, v.z);
                    assert!(was.iter().any(|y| (y - v.y).abs() < 0.02), "step {step}: {v} was at {was:?}");
                }
            }
            // Half way, where the next swap cuts in on every other step.
            now += 0.5;
            draw(Vec::new(), slides.go_on(now, 1.0));
            whole(&points(&shown), "half way");
            if step % 2 == 1 { continue; }
            now += 0.6;
            draw(Vec::new(), slides.go_on(now, 1.0));
            let end = points(&shown);
            whole(&end, "at rest");
            draw(shown.iter().map(|(&n, &(slot, m))| t.job((n, m), slot)).collect(), Slides::default());
            for (n, p) in points(&shown) { for (a, b) in p.iter().zip(&end[&n]) { assert!(a.distance(*b) < 0.02, "{a} ends at {b}"); } }
        }
    }

    #[test]
    fn a_pool_that_slowly_fills_coarsens_the_ground_in_small_steps() {
        let spec = TerrainSpec { first_vertex: 0, first_cluster: 0, first_instance: 0, capacity: 0, seed: 1, style: terrain_field::Style::swiss(), constraints: None };
        let mut s = Selector { spec, settings: Settings { measured_error: 0.0, ..Settings::default() }, sun: None, lod: 1.0, samples: Default::default(), measured: Default::default() };
        let views = [TerrainView::all_round(Vec3::new(0.0, 900.0, 0.0), 700.0)];
        let full = s.select(&views).len();
        // One patch in a hundred too many.
        s.spec.capacity = (full as f32 / BUDGET / 1.01) as u32;
        let budget = (s.spec.capacity as f32 * BUDGET) as usize;
        let fits = s.select_within_budget(&views).len();
        assert!(fits <= budget && fits > budget * 9 / 10 && s.lod < 1.05, "{fits} of {budget} at {}", s.lod);
        // Far too many still go at once.
        s.spec.capacity /= 3;
        assert!(s.select_within_budget(&views).len() <= budget / 3 + 1);
    }

    #[test]
    fn a_still_camera_plans_nothing() {
        let mut t = terrain();
        let view = turn_view(&t, 40.0);
        while t.plan(&[view]).stats.pending > 0 {}
        let plan = t.plan(&[view]);
        assert!(plan.jobs.is_empty() && plan.changed.is_empty());
    }

    #[test]
    fn background_selection_matches_the_inline_one() {
        let make = || ProceduralTerrain::new(TerrainSpec { first_instance: 0, first_cluster: 0, first_vertex: 0, capacity: 1 << 16, seed: 1,
            style: terrain_field::Style::default(), constraints: None }, Settings::default());
        let (mut inline, mut background) = (make(), make());
        background.select_in_background();
        let mut shown = HashSet::default();
        for step in 0..6 {
            let view = turn_view(&inline, step as f32 * 30.0);
            let want = inline.plan(&[view]).stats.patches;
            assert_eq!(want, inline.selection.as_ref().unwrap().leaves.len());
            // The first plan waits for its selection; later ones show the
            // last finished one until the new one is in.
            let mut frames = 0;
            loop {
                background.plan(&[view]);
                let keys = background.selection.as_ref().unwrap().keys.clone();
                if *keys == *inline.selection.as_ref().unwrap().keys { break; }
                assert!(step > 0 && *keys == shown, "step {step}: a selection that is neither the last nor this one");
                frames += 1;
                assert!(frames < 10_000, "step {step}: the background selection never came");
                std::thread::yield_now();
            }
            shown = (*background.selection.as_ref().unwrap().keys).clone();
        }
    }

    #[test]
    fn alpine_views_fit_the_pool() {
        let style = terrain_field::Style::named("alpine").unwrap();
        let mut t = ProceduralTerrain::new(TerrainSpec { first_instance: 0, first_cluster: 0, first_vertex: 0, capacity: 16384, seed: 1, style, constraints: None }, Settings::default());
        // (x, z, metres above ground, yaw, pitch in degrees); the last two
        // are F12 screenshots that were mostly holes.
        for (x, z, above, yaw, pitch) in [(0.0f32, 0.0f32, 60.0, 35.0f32, -9.0f32), (-350.0, -742.0, 3.0, 35.0, -6.0), (542.0, -375.0, 257.0, 35.0, -17.0),
            (2000.0, 1500.0, 900.0, 35.0, -27.0), (-32.7, -28.1, 61.9, 86.6, -13.0), (-63.5, -77.1, 45.6, 108.0, -10.2)] {
            let pos = Vec3::new(x, terrain_field::height(x, z, 1, &style) + above, z);
            let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
            let forward = Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos());
            let camera = Camera { pos, target: pos + forward, fov_y: 65f32.to_radians(), near: 0.05 };
            // A Retina window at 5K renders at 5120x2880.
            let views = [TerrainView::new(&camera, 5120, 2880)];
            let raw = t.select(&views).len();
            let started = web_time::Instant::now();
            let fit = t.select_within_budget(&views).len();
            let first = started.elapsed().as_secs_f64() * 1e3;
            let started = web_time::Instant::now();
            t.select_within_budget(&views);
            eprintln!("at {pos:?}: wanted {raw}, fits {fit} at lod {:.2} in {first:.1} ms, next frame {:.1} ms", t.lod(), started.elapsed().as_secs_f64() * 1e3);
            assert!(fit <= 16384 * 9 / 10, "{fit} patches");
        }
    }

    /// The crest and the foot of a cliff miss a patch's centre, which was all
    /// the estimate looked at: far domes had teeth of 5 to 8 pixels.
    #[test]
    fn no_patch_in_sight_strays_far_from_the_ground() {
        let style = crate::biome::Biome::named("swiss").unwrap().terrain;
        let spec = TerrainSpec { first_instance: 0, first_cluster: 0, first_vertex: 0, capacity: 24576, seed: 1, style, constraints: None };
        let pos = Vec3::new(0., spec.height(0., 0.) + 60., 0.);
        let forward = Vec3::new(0.4f32.sin(), -0.25, -(0.4f32.cos()));
        let view = TerrainView::new(&Camera { pos, target: pos + forward, fov_y: 1., near: 0.1 }, 1280, 720);
        let teeth = |measured_error: f32| {
            let mut t = ProceduralTerrain::new(spec.clone(), Settings { measured_error, ..Settings::default() });
            let leaves = t.select(&[view]);
            let sel = t.sel.as_ref().unwrap();
            let teeth = leaves.iter().filter(|n| sel.cell(n.level) >= 2.).filter_map(|&n| {
                let size = sel.size(n.level);
                let centre = Vec3::new((n.ix as f32 + 0.5) * size, sel.sample(n).0, (n.iz as f32 + 0.5) * size);
                if !view.sees_within(centre, 0., view.cone(0.)) { return None; }
                let d = ((view.pos - centre).length() - size * 0.5).max(1.);
                Some(surface_error(&spec, n.ix as f32 * size, n.iz as f32 * size, sel.cell(n.level)) * view.pixels_per_radian / d)
            }).filter(|&e| e > 3.01).count();
            (leaves.len(), teeth)
        };
        let (before, missed) = teeth(0.);
        let (after, left) = teeth(2.);
        assert!(missed > 100, "{missed}");
        assert!(left * 50 < missed, "{left} of {missed}");
        assert!(after < before * 6 / 5, "{before} to {after} patches");
    }
}
