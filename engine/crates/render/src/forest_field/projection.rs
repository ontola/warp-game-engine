//! Project the same whole-tree optical volumes that Terrain Fly draws up close.

use crate::{
    Scene,
    foliage_voxel::{VoxelAsset, VoxelLevel},
    tree_impostor::CrownProjection,
};
use glam::{IVec2, Vec2, Vec3};
use image::{GrayImage, Luma, Rgba, RgbaImage, imageops};
use std::sync::Arc;

// Eight views fit in a 3 × 3 grid. Leave room for the shader's maximum
// footprint (one tenth of a mask) before the next tile at coarse mips.
const ATLAS: u32 = 256;
const MASK: u32 = 64;
const GUTTER: u32 = 8;

const SIDE: usize = 1024;
const EMPTY: f32 = -1e9;

/// Sliding window of planted root elevations for the distant forest.
/// A clone shares immutable data until the worker moves the window.
#[derive(Clone, Debug)]
pub struct RecipeSites {
    offset: usize,
    words: Arc<[u32]>,
    seed: u32,
    style: crate::terrain_field::Style,
    density: f32,
    adjustable: bool,
    constraints: Option<Arc<crate::world_constraints::World>>,
}

impl RecipeSites {
    pub(crate) fn reserve(
        scene: &mut Scene,
        centre: Vec2,
        seed: u32,
        density: f32,
        constraints: Option<Arc<crate::world_constraints::World>>,
    ) -> Self {
        let mut sites = Self {
            offset: scene.aux.len(),
            words: Arc::default(),
            seed,
            style: scene
                .procedural_terrain
                .as_ref()
                .map(|t| t.style)
                .unwrap_or_default(),
            density,
            adjustable: false,
            constraints,
        };
        sites.recenter(centre);
        scene.aux.extend_from_slice(sites.words());
        sites
    }

    pub(crate) fn adjustable(
        scene: &mut Scene,
        centre: Vec2,
        seed: u32,
        style: crate::terrain_field::Style,
    ) -> Self {
        let mut sites = Self {
            offset: scene.aux.len(),
            words: Arc::default(),
            seed,
            style,
            density: 1.,
            adjustable: true,
            constraints: None,
        };
        sites.recenter(centre);
        scene.aux.extend_from_slice(sites.words());
        sites
    }

    /// Upload the complete window, including its origin, at this word offset.
    pub fn offset(&self) -> usize {
        self.offset
    }
    pub fn words(&self) -> &[u32] {
        &self.words
    }

    /// Centre in world XZ, snapped to a planting cell.
    pub fn centre(&self) -> Vec2 {
        let first = IVec2::new(self.words[0] as i32, self.words[1] as i32);
        (first + IVec2::splat(SIDE as i32 / 2)).as_vec2() * super::CELL
    }

    /// Sample only entering strips. Publish with Renderer::update_aux_words
    /// when this returns true. Run on a worker between streaming updates.
    pub fn recenter(&mut self, centre: Vec2) -> bool {
        let first = (centre / super::CELL).floor().as_ivec2() - IVec2::splat(SIDE as i32 / 2);
        if self.words.starts_with(&[first.x as u32, first.y as u32]) {
            return false;
        }
        self.words = self.sample_window(first, SIDE);
        true
    }

    fn sample_window(&self, first: IVec2, side: usize) -> Arc<[u32]> {
        let (seed, density) = (self.seed, self.density);
        if self.adjustable {
            use crate::placement::{self, Cell, Spot, TerrainWorld, World};
            let world = TerrainWorld {
                seed,
                style: &self.style,
                constraints: None,
            };
            let tree = placement::check_tree_footing(placement::tree_rule(1.));
            window(first, side, &self.words, |i, j| {
                let cell = Cell::new(i, j, seed);
                let x = (i as f32 + cell.hash(1)) * tree.cell;
                let z = (j as f32 + cell.hash(2)) * tree.cell;
                let spot = Spot {
                    cell,
                    ground: world.ground(x, z),
                    world: &world,
                };
                let share = (tree.density)(&spot);
                let roll = cell.hash(3);
                if roll >= share {
                    return EMPTY;
                }
                adjustable_root(spot.ground.pos.y + (tree.shape)(&spot).lift, (100. * roll / share) as u32)
            })
        } else if let Some(constraints) = self.constraints.as_deref() {
            use crate::placement::{self, Cell, Spot, TerrainWorld, World};
            let world = TerrainWorld {
                seed,
                style: &self.style,
                constraints: Some(constraints),
            };
            // Same rule as the single-biome population, including road
            // clearance, zone weights and the elevation of the graded land.
            let rules = placement::regional(vec![vec![placement::tree_rule(density)]], |_, v| v);
            let rules = placement::thinned(rules, "zone:town");
            let tree = &rules[0];
            window(first, side, &self.words, |i, j| {
                let cell = Cell::new(i, j, seed);
                let roll = cell.hash(3);
                if roll >= tree.cap {
                    return EMPTY;
                }
                let x = (i as f32 + cell.hash(1)) * tree.cell;
                let z = (j as f32 + cell.hash(2)) * tree.cell;
                let spot = Spot {
                    cell,
                    ground: world.ground(x, z),
                    world: &world,
                };
                if roll >= (tree.density)(&spot) {
                    return EMPTY;
                }
                spot.ground.pos.y + (tree.shape)(&spot).lift
            })
        } else {
            window(first, side, &self.words, |i, j| {
                super::tree(i, j, seed, &self.style, density).map_or(EMPTY, |t| t.pos.y)
            })
        }
    }
}

// The density slider selects integer percentages. Store the minimum roll
// in the seven low mantissa bits of the elevation (under 2 cm at 1500 m).
fn adjustable_root(y: f32, threshold: u32) -> f32 {
    f32::from_bits((y.to_bits() & !127) | threshold.min(100))
}

// A fixed second planting grid fills gaps in the natural forest near the
// world origin. Reuse its actual planting decisions, including avoidance.
pub(crate) fn grove_window(
    cell: f32,
    radius: f32,
    roots: &[crate::placement::Instance],
) -> Arc<[u32]> {
    let side = (2 * (radius / cell).ceil() as usize + 2).next_multiple_of(32);
    let first = IVec2::splat(-(side as i32 / 2));
    let mut heights = vec![EMPTY; side * side];
    for root in roots {
        let cell = (Vec2::new(root.pos.x, root.pos.z) / cell).floor().as_ivec2() - first;
        if cell.min_element() >= 0 && cell.max_element() < side as i32 {
            heights[cell.y as usize * side + cell.x as usize] =
                adjustable_root(root.pos.y, root.variant);
        }
    }
    window(first, side, &[], |x, y| {
        heights[(y - first.y) as usize * side + (x - first.x) as usize]
    })
}

// Three header words (first cell and row stride), then the world-space Y
// of each trunk, including its planting depth. Parallelize by row to share
// the cost of the new strips even when only the Z coordinate changed.
fn window(
    first: IVec2,
    side: usize,
    old: &[u32],
    sample: impl Fn(i32, i32) -> f32 + Sync,
) -> Arc<[u32]> {
    let n = side as i32;
    let delta = if old.is_empty() {
        IVec2::splat(n)
    } else {
        first - IVec2::new(old[0] as i32, old[1] as i32)
    };
    let start = (-delta.x).clamp(0, n) as usize;
    let end = (n - delta.x).clamp(0, n) as usize;
    let rows = crate::par::map(side, |y| {
        let j = first.y + y as i32;
        let prev = y as i32 + delta.y;
        let height = |x: usize| sample(first.x + x as i32, j).to_bits();
        let mut row = Vec::with_capacity(side);
        if (0..n).contains(&prev) && start < end {
            let at = 3 + prev as usize * side + (start as i32 + delta.x) as usize;
            row.extend((0..start).map(height));
            row.extend_from_slice(&old[at..at + end - start]);
            row.extend((end..side).map(height));
        } else {
            row.extend((0..side).map(height));
        }
        row
    });
    // The shader scans short runs on either axis. One bit per cell in
    // each direction lets it visit populated cells only, even on rock.
    let pitch = side.div_ceil(32);
    let cols = 3 + side * side;
    let rows_at = cols + pitch * side;
    let mut words = Vec::with_capacity(rows_at + pitch * side);
    words.extend([first.x as u32, first.y as u32, side as u32]);
    for row in rows {
        words.extend(row);
    }
    words.resize(rows_at + pitch * side, 0);
    for y in 0..side {
        for x in 0..side {
            if words[3 + y * side + x] != EMPTY.to_bits() {
                words[cols + x * pitch + y / 32] |= 1 << (y % 32);
                words[rows_at + y * pitch + x / 32] |= 1 << (x % 32);
            }
        }
    }
    words.into()
}

/// Integrate depth along the remaining axis, then filter coverage. Adding
/// opacities directly would fill gaps in overlapping branches too early.
fn project(
    atlas: &mut RgbaImage,
    slot: u32,
    level: &VoxelLevel,
    [u, v, depth]: [usize; 3],
) -> Option<[f32; 3]> {
    let w = level.dimensions[u];
    let h = level.dimensions[v];
    let count = w.checked_mul(h)?;
    // Bound scratch memory even for invalid or unusually sparse cache data.
    if count == 0 || count > 1024 * 1024 {
        return None;
    }
    let mut tau = vec![0.0f32; count as usize];
    let area = level.cell_size * level.cell_size;
    for voxel in &level.voxels {
        let p = voxel.coord;
        if p[u] >= w || p[v] >= h || p[depth] >= level.dimensions[depth] {
            return None;
        }
        let optical = voxel.directional_area[depth] / area;
        if !optical.is_finite() || optical < 0.0 {
            return None;
        }
        tau[((h - 1 - p[v]) * w + p[u]) as usize] += optical;
    }
    let mask = GrayImage::from_fn(w, h, |x, y| {
        let opacity = 1.0 - (-tau[(y * w + x) as usize]).exp();
        Luma([(opacity * 255.0).round() as u8])
    });
    let mask = imageops::resize(&mask, MASK, MASK, imageops::FilterType::Triangle);
    let offset = |cell| cell * (MASK + 2 * GUTTER) + GUTTER;
    let (left, top) = (offset(slot % 3), offset(slot / 3));
    for (x, y, p) in mask.enumerate_pixels() {
        atlas.put_pixel(left + x, top + y, Rgba([255, 255, 255, p[0]]));
    }
    Some([left, top, MASK].map(|n| n as f32 / ATLAS as f32))
}

/// In species order. Publish the layer only if every form is usable.
pub(crate) fn bake(scene: &mut Scene, proxies: &[&VoxelAsset]) -> Option<Vec<CrownProjection>> {
    if !(1..=4).contains(&proxies.len()) {
        return None;
    }
    let mut atlas = RgbaImage::new(ATLAS, ATLAS);
    let mut forms = Vec::with_capacity(proxies.len());
    for (i, asset) in proxies.iter().enumerate() {
        let level = asset.levels.first()?;
        if level.voxels.is_empty() || !level.cell_size.is_finite() || level.cell_size <= 0.0 {
            return None;
        }
        let [lo, hi] = level.local_bounds(asset.origin).map(Vec3::from_array);
        let size = hi - lo;
        if !size.is_finite() || size.min_element() <= 0.0 {
            return None;
        }
        let slot = 2 * i as u32;
        forms.push(CrownProjection {
            side: project(&mut atlas, slot, level, [0, 1, 2])?,
            top: project(&mut atlas, slot + 1, level, [2, 0, 1])?,
            layer: -1,
            size,
            centre: lo + size * 0.5,
        });
    }
    let layer = scene.add_image("forest-crown-masks", atlas);
    scene.continuous_alpha_layers.push(layer);
    for form in &mut forms {
        form.layer = layer;
    }
    Some(forms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foliage_voxel::Voxel;
    use crate::forest_field;

    #[test]
    fn sliding_window_only_samples_entering_strips() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let side = 32;
        let first = IVec2::new(-15, -28);
        let sample = |i, j| (i + 256 * j) as f32;
        let old = window(first, side, &[], sample);
        for (x, y) in [(0, 0), (3, -6), (-9, 12), (31, 0), (0, -32), (121, 7)] {
            let shift = IVec2::new(x, y);
            let count = AtomicUsize::new(0);
            let moved = window(first + shift, side, &old, |i, j| {
                count.fetch_add(1, Ordering::Relaxed);
                sample(i, j)
            });
            let kept = (IVec2::splat(side as i32) - shift.abs()).max(IVec2::ZERO);
            assert_eq!(count.into_inner(), side * side - (kept.x * kept.y) as usize);
            assert_eq!(moved, window(first + shift, side, &[], sample));
        }
    }

    #[test]
    fn adjustable_roots_match_the_swiss_slopes_at_several_densities() {
        let sites = RecipeSites {
            offset: 0,
            words: Arc::default(),
            seed: 115,
            style: crate::terrain_field::Style {
                forest_slopes: 0.,
                ..crate::terrain_field::Style::swiss()
            },
            density: 1.,
            adjustable: true,
            constraints: None,
        };
        let world = crate::placement::TerrainWorld { seed: sites.seed, style: &sites.style, constraints: None };
        let mut rejected = 0;
        // The last window includes the cliff in Swiss 115 capture 1798034995071.
        for centre in [Vec2::new(-422., -732.), Vec2::new(2771., 2326.), Vec2::new(-2690., -1300.)] {
            let first = (centre / forest_field::CELL).floor().as_ivec2() - IVec2::splat(16);
            let words = sites.sample_window(first, 32);
            let heights = &words[3..3 + 32 * 32];
            assert!(heights.iter().any(|&w| w != EMPTY.to_bits()));
            for (k, &word) in heights.iter().enumerate() {
                let i = first.x + (k % 32) as i32;
                let j = first.y + (k / 32) as i32;
                for percent in [0, 62, 100] {
                    let near = forest_field::tree(i, j, sites.seed, &sites.style, percent as f32 / 100.)
                        .filter(|tree| {
                            let ok = crate::placement::supports_tree(&world, tree.pos);
                            if !ok { rejected += 1; }
                            ok
                        });
                    let present = word != EMPTY.to_bits() && (word & 127) < percent;
                    assert_eq!(present, near.is_some(), "cell {i},{j} density {percent}");
                    if let Some(tree) = near {
                        assert!((tree.pos.y - f32::from_bits(word & !127)).abs() < 0.02);
                    }
                }
            }
        }
        assert!(rejected > 0, "exercise steep sites that pass the analytic slope test");
    }

    #[test]
    fn grove_grid_keeps_each_planted_root_and_its_density_threshold() {
        let root = crate::placement::Instance {
            rule: crate::placement::TREE,
            id: crate::placement::instance_id(crate::placement::TREE, -2, 1),
            pos: Vec3::new(-6., 122.37, 8.),
            yaw: 0.,
            scale: Vec3::ONE,
            variant: 61,
        };
        let words = grove_window(5.5, 66., &[root]);
        assert_eq!(&words[..3], &[(-16i32) as u32, (-16i32) as u32, 32]);
        let heights = &words[3..3 + 32 * 32];
        assert_eq!(heights.iter().filter(|&&w| w != EMPTY.to_bits()).count(), 1);
        let packed = heights[17 * 32 + 14];
        assert_eq!(packed & 127, 61);
        assert!((f32::from_bits(packed & !127) - root.pos.y).abs() < 0.02);
    }

    #[test]
    fn swiss_root_heights_match_near_placement() {
        use crate::placement::{self, TerrainWorld};
        use crate::world_constraints::{Constraints, Track};
        use crate::zones::Zone;
        let side = 48;
        let centre = Vec2::new(-2945., -3393.);
        let first =
            (centre / forest_field::CELL).floor().as_ivec2() - IVec2::splat(side as i32 / 2);
        let mut sites = RecipeSites {
            offset: 0,
            words: Arc::default(),
            seed: 115,
            style: crate::terrain_field::Style::swiss(),
            density: 0.6,
            adjustable: false,
            constraints: None,
        };
        let road = Track::spline(
            &[
                Vec3::new(centre.x, 320., centre.y - 180.),
                Vec3::new(centre.x, 320., centre.y + 180.),
            ],
            4.,
            false,
        );
        let town = Zone::new(
            "town",
            vec![
                centre - Vec2::splat(125.),
                centre + Vec2::new(125., -125.),
                centre + Vec2::new(0., 125.),
            ],
            20.,
        );
        let track = Constraints {
            tracks: vec![road],
            zones: vec![town],
            ..Default::default()
        }
        .bake(sites.seed, &sites.style);
        for constraints in [None, Some(Arc::new(track))] {
            sites.constraints = constraints;
            let words = sites.sample_window(first, side);
            let world = TerrainWorld {
                seed: sites.seed,
                style: &sites.style,
                constraints: sites.constraints.as_deref(),
            };
            let rules = placement::thinned(vec![placement::tree_rule(sites.density)], "zone:town");
            let near = placement::place(&rules, &world, centre, side as f32 * forest_field::CELL);
            let roots: std::collections::HashMap<_, _> =
                near.iter().map(|tree| (tree.id, tree.pos.y)).collect();
            let elevations = &words[3..3 + side * side];
            assert!(elevations.iter().any(|&w| w != EMPTY.to_bits()));
            let pitch = side.div_ceil(32);
            let (cols, rows) = words[3 + side * side..].split_at(pitch * side);
            for (k, &word) in elevations.iter().enumerate() {
                let cell = first + IVec2::new((k % side) as i32, (k / side) as i32);
                let id = placement::instance_id(placement::TREE, cell.x, cell.y);
                assert_eq!(f32::from_bits(word), *roots.get(&id).unwrap_or(&EMPTY));
                let (x, y) = (k % side, k / side);
                let present = word != EMPTY.to_bits();
                assert_eq!((cols[x * pitch + y / 32] >> (y % 32)) & 1 != 0, present);
                assert_eq!((rows[y * pitch + x / 32] >> (x % 32)) & 1 != 0, present);
            }
        }
    }

    fn two_voxels() -> VoxelAsset {
        let voxel = |z| Voxel {
            coord: [0, 1, z],
            directional_area: {
                let mut areas = [std::f32::consts::LN_2 * 0.25; 13];
                if z == 1 {
                    areas[1] *= 2.0;
                }
                areas
            },
            projected_area: [0.0; 3],
            surface_area: 1.0,
            albedo: [1.0; 3],
            roughness: 1.0,
            leaf_fraction: 1.0,
            normal_weights: [0.0; 6],
            normal_centroids: [[0.0; 3]; 6],
        };
        VoxelAsset {
            projection_measure: Default::default(),
            origin: [-0.5, 0.5, -0.75],
            source_bounds: [[0.0; 3], [1.0; 3]],
            levels: vec![VoxelLevel {
                cell_size: 0.5,
                dimensions: [2, 2, 2],
                voxels: vec![voxel(0), voxel(1)],
            }],
            stats: Default::default(),
        }
    }

    #[test]
    fn masks_keep_optical_overlap_orientation_and_root_offset() {
        let mut asset = two_voxels();
        let mut scene = Scene::default();
        let forms = bake(&mut scene, &[&asset; 4]).unwrap();
        assert_eq!(scene.textures.len(), 1);
        assert_eq!(scene.continuous_alpha_layers, [forms[0].layer]);
        let last = forms[3];
        assert_eq!(last.size, Vec3::ONE);
        assert_eq!(last.centre, Vec3::new(0.0, 1.0, -0.25));
        let image = &scene.textures[last.layer as usize].rgba;
        let alpha = |tile: [f32; 3], x: u32, y: u32| {
            let [u, v, _] = tile.map(|n| (n * ATLAS as f32) as u32);
            image.get_pixel(u + x, v + y)[3]
        };
        assert_eq!(alpha(last.side, 8, 8), 191);
        assert_eq!(alpha(last.side, 56, 8), 0);
        assert_eq!(alpha(last.side, 8, 56), 0);
        assert_eq!(alpha(last.top, 8, 8), 0);
        assert_eq!(alpha(last.top, 8, 56), 128);
        assert_eq!(alpha(last.top, 56, 56), 191);
        assert_eq!(alpha(last.top, MASK, 56), 0);

        asset.levels[0].voxels[0].coord[2] = 2;
        assert!(bake(&mut scene, &[&asset]).is_none());
        assert_eq!(scene.textures.len(), 1);
    }

    #[test]
    fn terrain_links_species_table_and_cache_at_their_actual_offsets() {
        // The shader reads a one-based style block, then the table index,
        // then the two data materials belonging to the selected variant.
        use crate::{procedural_terrain as terrain, scene::Material};
        use bytemuck::Zeroable;
        let asset = two_voxels();
        let mut scene = Scene::default();
        let ground = scene.add_material(Material::zeroed());
        terrain::far_forest(&mut scene, ground, 420., 0.01, &Default::default());
        terrain::pair_camera_forest(&mut scene, ground, false);
        let first = (-scene.materials[ground as usize].scale) as usize - 1;
        assert_eq!(scene.materials[first + 2].roughness, 0.);
        scene.aux.push(123);
        let at = glam::Vec2::new(-1., 17.);
        assert!(terrain::recipe_forest_projections(
            &mut scene,
            ground,
            &[(&asset, 1.), (&asset, 3.)],
            0.5,
            at
        ));
        let table = scene.materials[first + 2].roughness as usize;
        assert_eq!(scene.materials[table].tint, [0.25, 1., 1.]);
        assert_eq!(scene.materials[table].flags, 1);
        assert_eq!(
            &scene.aux[..4],
            &[123, (-513i32) as u32, (-510i32) as u32, 1024]
        );
        assert_eq!(scene.materials[table + 3].scale, 0.5);
        assert_eq!(scene.materials[table + 4].metal, -0.125);
        assert_eq!(
            scene.materials[table + 3].layer,
            scene.continuous_alpha_layers[0]
        );
        assert!(!terrain::recipe_forest_projections(
            &mut scene,
            ground,
            &[(&asset, 1.)],
            0.5,
            at
        ));

        assert_eq!(scene.textures.len(), 1);
    }

    #[test]
    fn only_card_trees_bring_their_own_colours() {
        use crate::{procedural_terrain as terrain, scene::Material, tree_impostor::Canopy};
        use bytemuck::Zeroable;
        let asset = two_voxels();
        let own = Vec3::new(0.1, 0.2, 0.05);
        for cards in [false, true] {
            let mut scene = Scene::default();
            let ground = scene.add_material(Material::zeroed());
            terrain::far_forest(&mut scene, ground, 420., 0.01, &Default::default());
            terrain::pair_camera_forest(&mut scene, ground, false);
            let first = (-scene.materials[ground as usize].scale) as usize - 1;
            let palette = scene.materials[first].tint;
            let at = glam::Vec2::ZERO;
            if cards {
                let mask = bake(&mut scene, &[&asset]).unwrap().remove(0);
                let tree = Canopy { mask, colour: own, area: 4., height: 3. };
                terrain::canopy_forest_sites(&mut scene, ground, &[(tree, 1.)], 1., at, None).unwrap();
            } else {
                terrain::recipe_forest_sites(&mut scene, ground, &[(&asset, 1.)], 1., at, None).unwrap();
            }
            let table = scene.materials[first + 2].roughness as usize;
            assert_eq!(scene.materials[first].tint, if cards { own.to_array() } else { palette });
            assert_eq!(scene.materials[table].metal, f32::from(u8::from(cards)));
        }
    }
}
