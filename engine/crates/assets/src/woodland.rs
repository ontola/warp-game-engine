//! Standalone trees baked by engine/tools/woodland.py. Each file holds
//! two individuals per light environment, from sheltered to open.
use crate::gltf::{self, Primitive};
use render::Scene;
use std::path::Path;

pub const VARIANTS: usize = 6;

/// Stable across detail changes, cameras and thinning. Dither the transitions
/// between light environments so clearings don't acquire hard borders.
pub fn variant(x: f32, z: f32, exposure: f32) -> usize {
    let mut h = x.to_bits().wrapping_mul(0x9e37_79b9) ^ z.to_bits().rotate_left(15);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    let jitter = ((h >> 8) as f32 / 16_777_216.0 - 0.5) * 0.30;
    let zone = ((exposure + jitter) * 3.0).clamp(0.0, 2.0) as usize;
    2 * zone + (h as usize & 1)
}

/// Read the palette once. glTF traversal order can differ between files, so
/// match the standard and phone versions by the stored specimen number.
pub fn read(scene: &mut Scene, path: &Path) -> Result<Vec<Vec<Primitive>>, String> {
    let mut nodes = gltf::read(scene, path)?.nodes;
    nodes.sort_by(|a, b| a.name.cmp(&b.name));
    if nodes.len() != VARIANTS || nodes.iter().enumerate().any(|(i, n)| {
        n.name.as_deref() != Some(format!("form-{i}").as_str()) || n.primitives.is_empty()
    }) {
        return Err(format!("{}: expected {VARIANTS} numbered woodland forms", path.display()));
    }
    Ok(nodes.into_iter().map(|n| n.primitives).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposure_selects_a_pair_and_never_switches_a_root_between_individuals() {
        for i in -64..64 {
            let at = |e| variant(i as f32, 1.25, e);
            assert!(at(0.0) < 2);
            assert!((2..4).contains(&at(0.5)));
            assert!((4..6).contains(&at(1.0)));
            assert_eq!(at(0.0) % 2, at(1.0) % 2);
        }
    }
}
