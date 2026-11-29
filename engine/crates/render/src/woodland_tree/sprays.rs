//! Near-field foliage from the same shoots that supply the closed distance meshes.
use super::{Leaf, Mesh, Source, Tier, mean, sample_groups, shoot_axis, wood};
use crate::{
    plant_growth_assembly::{Look, Parts},
    plant_mesh_lod,
    plant_recipe::FoliageKind,
    plant_species, plant_spray,
};
use glam::{Vec2, Vec3};
use image::{Rgba, RgbaImage};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Kind {
    Pine,
    Spruce,
    Recipe(FoliageKind),
}

/// Three alpha silhouettes rasterized from the species' needle tufts or leaf sprays.
/// Share the atlas across seeds and ages. Upload the image as a two-sided cutout
/// with the species' foliage tint.
pub struct SprayAtlas {
    pub image: RgbaImage,
    kind: Kind,
    pub(super) rects: [[Vec2; 2]; 3],
}

impl SprayAtlas {
    /// True when this specimen uses the same source foliage primitives.
    pub fn matches(&self, source: &Source) -> bool {
        self.kind == source.spray_kind
    }

    pub fn bake(species: &str, size: u32) -> Result<Self, String> {
        if !(64..=512).contains(&size) || !size.is_power_of_two() {
            return Err("spray atlas side must be a power of two from 64 to 512".into());
        }
        let kind = match species {
            "pine" => Kind::Pine,
            "spruce" => Kind::Spruce,
            _ => Kind::Recipe(
                plant_species::named(species)
                    .ok_or_else(|| format!("unknown Warp Vegetation species '{species}'"))?
                    .foliage,
            ),
        };
        Self::for_kind(kind, size)
    }

    pub(super) fn for_kind(kind: Kind, size: u32) -> Result<Self, String> {
        let templates = match kind {
            Kind::Pine => Parts::for_look(&Look::jeffrey_pine()).tufts,
            Kind::Spruce => Parts::for_look(&Look::norway_spruce()).tufts,
            Kind::Recipe(family) => (0..3)
                .map(|variant| {
                    let (mut wood, foliage) = match family {
                        FoliageKind::Needle => plant_spray::needle_spray(variant),
                        FoliageKind::Broadleaf => plant_spray::broadleaf_spray(variant),
                    };
                    // Include the petioles and small twigs joining the leaves.
                    let offset = wood.vertices.len() as u32;
                    wood.vertices.extend(foliage.vertices);
                    wood.indices
                        .extend(foliage.indices.into_iter().map(|i| i + offset));
                    wood
                })
                .collect(),
        };
        let mut image = RgbaImage::from_pixel(size, size, Rgba([255, 255, 255, 0]));
        let cell = size / 2;
        let rects = std::array::from_fn(|i| {
            plant_mesh_lod::bake_upright_spray(
                &templates[i],
                &mut image,
                i as u32 % 2 * cell,
                i as u32 / 2 * cell,
                cell,
            )
        });
        Ok(Self { image, kind, rects })
    }
}

impl Source {
    /// Fit folded, alpha-masked sprays to the fitted specimen. Trunk, boughs
    /// and foliage together stay within the supplied 48-4000 triangle budget.
    pub fn sprays(&self, triangle_budget: usize, atlas: &SprayAtlas) -> Result<Tier, String> {
        if !(48..=4000).contains(&triangle_budget) {
            return Err("triangle budget must be in 48..=4000".into());
        }
        if !atlas.matches(self) {
            return Err("spray mask does not match the source species' foliage".into());
        }
        let wood = wood(self, triangle_budget);
        let mut foliage = Mesh::default();
        let count = (triangle_budget - wood.indices.len() / 3) / 4;
        for (i, (points, _)) in sample_groups(&self.leaves, count, true).iter().enumerate() {
            add_spray(&mut foliage, points, i, atlas.rects[i % 3]);
        }
        Ok(Tier { wood, foliage })
    }
}

fn add_spray(mesh: &mut Mesh, points: &[Leaf], i: usize, uv: [Vec2; 2]) {
    let center = mean(points);
    let axis = shoot_axis(points, center);
    let horizontal = Vec3::Y
        .cross(axis)
        .normalize_or(axis.any_orthonormal_vector());
    let around = axis.cross(horizontal);
    // Leaves on successive shoots roll independently, while each spray still
    // follows the actual branch. A roof-like fold keeps its edge view open.
    let roll = 0.85 * (i as f32 * 2.3999631).sin();
    let (sin, cos) = roll.sin_cos();
    let across = horizontal * cos + around * sin;
    let face = across.cross(axis);
    let span = |direction: Vec3| {
        points
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                let d = (p.pos - center).dot(direction);
                (lo.min(d - p.radius), hi.max(d + p.radius))
            })
    };
    let (start, end) = span(axis);
    let (left, right) = span(across);
    let middle = (left + right) * 0.5;
    let base = mesh.positions.len() as u32;
    for (side, u, depth, normal) in [
        (left, uv[0].x, 0.0, face - across * 0.35),
        (
            middle,
            (uv[0].x + uv[1].x) * 0.5,
            (right - left) * 0.22,
            face,
        ),
        (right, uv[1].x, 0.0, face + across * 0.35),
    ] {
        for (along, v) in [(start, uv[1].y), (end, uv[0].y)] {
            mesh.positions
                .push((center + across * side + axis * along + face * depth).to_array());
            mesh.normals.push(normal.normalize().to_array());
            mesh.uvs.push([u, v]);
        }
    }
    for j in [0, 2] {
        mesh.indices.extend([
            base + j,
            base + j + 2,
            base + j + 1,
            base + j + 1,
            base + j + 2,
            base + j + 3,
        ]);
    }
    mesh.tones.extend([1; 4]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_follow_species_and_open_sprays_fit_the_combined_budget() {
        let mut masks = Vec::new();
        for name in ["pine", "spruce", "birch"] {
            let atlas = SprayAtlas::bake(name, 128).unwrap();
            let coverage = atlas.image.pixels().filter(|p| p[3] >= 107).count();
            assert!(
                coverage > 100 && coverage < 128 * 128 / 2,
                "{name}: {coverage} opaque texels"
            );
            let source = Source::grow(name, 18, 14, 12., 0.25).unwrap();
            for budget in [48, 850] {
                let tier = source.sprays(budget, &atlas).unwrap();
                let cards = tier.foliage;
                let again = source.sprays(budget, &atlas).unwrap().foliage;
                assert_eq!(cards.positions, again.positions);
                assert_eq!(cards.uvs, again.uvs);
                assert_eq!(cards.indices, again.indices);
                assert!((cards.indices.len() + tier.wood.indices.len()) / 3 <= budget);
                assert_eq!(cards.normals.len(), cards.positions.len());
                assert_eq!(cards.uvs.len(), cards.positions.len());
                assert_eq!(cards.indices.len() / 3, cards.tones.len());
                assert!(!cards.positions.is_empty());
                assert!(cards.uvs.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
                for ids in cards.indices.chunks_exact(3) {
                    let tri = [0, 1, 2].map(|k| Vec3::from(cards.positions[ids[k] as usize]));
                    let area = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
                    let n = Vec3::from(cards.normals[ids[0] as usize]);
                    assert!(area.is_finite() && area.dot(n) > 0.0);
                }
            }
            masks.push(atlas.image);
        }
        assert!(masks[0] != masks[1] && masks[1] != masks[2] && masks[0] != masks[2]);
        assert!(SprayAtlas::bake("pine", 255).is_err());
        assert!(SprayAtlas::bake("unknown", 128).is_err());
        let pine = Source::grow("pine", 1, 5, 5., 0.1).unwrap();
        assert!(
            pine.sprays(128, &SprayAtlas::bake("birch", 64).unwrap())
                .is_err()
        );
    }
}
