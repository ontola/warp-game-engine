//! Grown plants by name, and the flora a biome grows from them: what
//! `plant_species` is for recipe plants. A game picks a species by name
//! (`named`), or takes a biome's whole grown flora: `Biome::grown_rules`
//! places it and `cook` makes its plants, in the same order.
//!
//! ```ignore
//! let lands = Lands { biomes: vec![Biome::named("jungle").unwrap()] };
//! let plants = grown_flora::cook(&lands.grown(), Some(&cache))?;      // Vec<Cooked>
//! let placed = placement::place(&lands.grown_rules(), &world, c, r);  // variant indexes plants
//! ```
use crate::plant_growth::Species;
use crate::plant_growth_assembly::{Look, Parts};
use crate::recipe_forest::{cook_grown, Cooked};
use std::path::Path;

/// Every grown species by name.
pub const NAMES: [&str; 10] = ["jeffrey_pine", "norway_spruce", "silver_birch", "english_oak",
    "kapok", "canopy_tree", "cecropia", "palm", "tree_fern", "banana"];

/// A grown species' rules and look by name.
pub fn named(name: &str) -> Option<(Species, Look)> {
    Some(match name {
        "jeffrey_pine" => (Species::jeffrey_pine(), Look::jeffrey_pine()),
        "norway_spruce" => (Species::norway_spruce(), Look::norway_spruce()),
        "silver_birch" => (Species::silver_birch(), Look::silver_birch()),
        "english_oak" => (Species::english_oak(), Look::english_oak()),
        "kapok" => (Species::kapok(), Look::kapok()),
        "canopy_tree" => (Species::canopy_tree(), Look::canopy_tree()),
        "cecropia" => (Species::cecropia(), Look::cecropia()),
        "palm" => (Species::palm(), Look::palm()),
        "tree_fern" => (Species::tree_fern(), Look::tree_fern()),
        "banana" => (Species::banana(), Look::banana()),
        _ => return None,
    })
}

/// One plant of a flora: a species (`NAMES`) at an age, and its share of
/// its layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrownPlant {
    pub species: &'static str,
    pub age: u32,
    pub share: f32,
}

const fn plant(species: &'static str, age: u32, share: f32) -> GrownPlant { GrownPlant { species, age, share } }

/// A biome's grown plants in two layers, placed by the same rules as its
/// recipe trees and shrubs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrownFlora {
    /// The canopy: stands where the forest's trees do.
    pub trees: &'static [GrownPlant],
    /// The understory: stands where the shrubs do.
    pub shrubs: &'static [GrownPlant],
}

impl GrownFlora {
    /// Lowland rainforest: emergent kapok over a broadleaf canopy with
    /// cecropia and palms, and palms, ferns, bananas and saplings below. A
    /// five-year tree fern is a rosette on the ground, the floor's fern.
    pub const RAINFOREST: GrownFlora = GrownFlora {
        trees: &[plant("kapok", 70, 0.07), plant("kapok", 100, 0.06),
            plant("canopy_tree", 35, 0.2), plant("canopy_tree", 55, 0.22), plant("canopy_tree", 80, 0.15),
            plant("cecropia", 14, 0.1), plant("cecropia", 22, 0.1), plant("palm", 32, 0.1)],
        shrubs: &[plant("canopy_tree", 9, 0.1), plant("palm", 16, 0.12), plant("palm", 24, 0.08),
            plant("tree_fern", 5, 0.16), plant("tree_fern", 14, 0.14), plant("tree_fern", 26, 0.12),
            plant("banana", 3, 0.15), plant("banana", 5, 0.13)],
    };

    /// Mixed temperate wood, its shares those of `Flora::TEMPERATE`. No
    /// grown shrubs yet, so its floor stays open.
    pub const TEMPERATE: GrownFlora = GrownFlora {
        trees: &[plant("norway_spruce", 24, 0.15), plant("norway_spruce", 36, 0.2), plant("norway_spruce", 50, 0.2),
            plant("jeffrey_pine", 38, 0.15), plant("silver_birch", 20, 0.07), plant("silver_birch", 38, 0.08),
            plant("english_oak", 38, 0.07), plant("english_oak", 55, 0.08)],
        shrubs: &[],
    };

    /// Trees, then shrubs: the order `Biome::grown_rules`' variants index.
    pub fn plants(&self) -> Vec<GrownPlant> { self.trees.iter().chain(self.shrubs).copied().collect() }
}

/// Cook a flora's plants, in order (each seed 1). Plants of one species are
/// cooked together, so they share their parts.
pub fn cook(plants: &[GrownPlant], cache: Option<&Path>) -> Result<Vec<Cooked>, String> {
    let mut out: Vec<Option<Cooked>> = plants.iter().map(|_| None).collect();
    for name in NAMES {
        let at: Vec<usize> = (0..plants.len()).filter(|&i| plants[i].species == name).collect();
        if at.is_empty() { continue; }
        let (species, look) = named(name).expect("a listed species");
        let variants: Vec<_> = at.iter().map(|&i| (species, plants[i].age, 1)).collect();
        for (i, c) in at.into_iter().zip(cook_grown(&variants, &Parts::for_look(&look), look, cache)?) { out[i] = Some(c); }
    }
    out.into_iter().zip(plants).map(|(c, p)| c.ok_or_else(|| format!("unknown grown species {:?}", p.species))).collect()
}

/// The voxel page cache (MiB) a view of this many grown variants needs.
/// Measured on the rainforest's sixteen: a ground view keeps about 3850
/// pages (630 MB); with 512 MiB pages were missed every frame and near
/// plants stayed coarse voxel clouds. Never under the default 256.
pub fn voxel_cache_mib(variants: usize) -> u32 { (variants as u32 * 64).clamp(256, 1024) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flora_names_grown_species_and_shares_its_layers() {
        for name in NAMES { assert!(named(name).is_some(), "{name}"); }
        assert!(named("plastic_palm").is_none());
        for flora in [GrownFlora::RAINFOREST, GrownFlora::TEMPERATE] {
            for layer in [flora.trees, flora.shrubs] {
                assert!(layer.iter().all(|p| named(p.species).is_some() && p.share > 0.0 && p.age > 0));
                let total: f32 = layer.iter().map(|p| p.share).sum();
                assert!(layer.is_empty() || (total - 1.0).abs() < 1e-3, "shares add up to {total}");
            }
        }
        let err = cook(&[GrownPlant { species: "plastic_palm", age: 3, share: 1.0 }], None).err().unwrap();
        assert!(err.contains("plastic_palm"), "{err}");
    }
}
