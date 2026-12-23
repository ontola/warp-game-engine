//! Project the same whole-tree optical volumes that Terrain Fly draws up close.

use crate::{
    Scene,
    foliage_voxel::{VoxelAsset, VoxelLevel},
    tree_impostor::CrownProjection,
};
use glam::Vec3;
use image::{GrayImage, Luma, Rgba, RgbaImage, imageops};

// Eight views fit in a 3 × 3 grid. Leave room for the shader's maximum
// footprint (one tenth of a mask) before the next tile at coarse mips.
const ATLAS: u32 = 256;
const MASK: u32 = 64;
const GUTTER: u32 = 8;

// At a trunk the noise and hedgerows in share() are constant. Only the
// terrain's site term varies across pixels. Invert the linear ramp once
// per cell rather than re-evaluating six octaves in each projection.
fn minimum_site(i: i32, j: i32, seed: u32, density: f32) -> f32 {
    let Some((p, ..)) = super::spot(i, j, seed, density, 0.) else {
        return f32::INFINITY;
    };
    let roll = super::hash(i, j, 3, seed);
    if roll < density * 0.04_f32.max(0.8 * super::hedgerow(p.x, p.y, seed)) {
        return super::NO_FOREST;
    }
    roll / (5. * density) - 0.05 - super::stand(p.x, p.y, seed, 0., 0.)
}

/// A fixed 8 km window. Outside this cache the same test runs in WGSL.
/// The three header words are the first cell and the row stride.
pub(crate) fn cache_sites(scene: &mut Scene, centre: glam::Vec2, seed: u32, density: f32) -> u32 {
    const SIDE: usize = 1024;
    let first = (centre / super::CELL).floor().as_ivec2() - glam::IVec2::splat(SIDE as i32 / 2);
    let at = scene.aux.len();
    scene
        .aux
        .extend([first.x as u32, first.y as u32, SIDE as u32]);
    scene.aux.resize(at + 3 + SIDE * SIDE, 0);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let rows = SIDE.div_ceil(workers);
    crate::par::scope(|s| {
        for (k, chunk) in scene.aux[at + 3..].chunks_mut(rows * SIDE).enumerate() {
            s.spawn(move || {
                for (index, word) in chunk.iter_mut().enumerate() {
                    let i = first.x + (index % SIDE) as i32;
                    let j = first.y + (k * rows + index / SIDE) as i32;
                    *word = minimum_site(i, j, seed, density).to_bits();
                }
            });
        }
    });
    at as u32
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
    fn cached_threshold_matches_stands_hedges_and_open_ground() {
        for density in [0., 0.15, 0.6, 1.] {
            for i in -500..500 {
                let (j, seed) = (-i / 9, 115);
                let min = minimum_site(i, j, seed, density);
                let (p, ..) = forest_field::spot(i, j, seed, 1., 0.).unwrap();
                let roll = forest_field::hash(i, j, 3, seed);
                for site in [forest_field::NO_FOREST, -0.5, 0., 0.13, 0.4, 1.2] {
                    let share = forest_field::share(p.x, p.y, seed, site, 0.);
                    assert_eq!(site > min, roll < density * share);
                }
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
        terrain::far_forest(&mut scene, ground, 420., 0.6, &Default::default());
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
}
