//! Clothing is independent of stature, face, hair and animation timing.
use super::{Instance, sample, unpack_color};
use glam::Vec3;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum Top {
    Pullover,
    #[serde(rename = "tshirt")]
    TShirt,
    Jacket,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum Fit {
    #[default]
    Regular,
    Slim,
    Loose,
    Oversized,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum Fabric {
    #[default]
    Cotton,
    Knit,
    Denim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Garment {
    pub top: Top,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub fabric: Fabric,
}

impl Garment {
    pub fn seeded(seed: u64) -> Self {
        let top = [Top::Pullover, Top::TShirt, Top::Jacket][(sample(seed, 10) * 3.) as usize];
        let fit = match sample(seed, 80) {
            v if v < 0.18 => Fit::Slim,
            v if v < 0.72 => Fit::Regular,
            v if v < 0.94 => Fit::Loose,
            _ => Fit::Oversized,
        };
        let fabric = match top {
            Top::Pullover => Fabric::Knit,
            Top::TShirt => Fabric::Cotton,
            Top::Jacket => Fabric::Denim,
        };
        Self { top, fit, fabric }
    }

    // Pin the shared pullover waistband and taper the sleeve towards the hand.
    pub(super) fn weights(pullover: bool, y: f32, arm: f32, forearm: f32) -> [f32; 2] {
        let smooth = |a: f32, b: f32| {
            let t = ((y - a) / (b - a)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let free = if pullover { smooth(0.523, 0.59) } else { 1. };
        let panel = free * (1. - smooth(0.69, 0.828)) * (1. - arm);
        let sleeve = arm * (1. - 0.65 * forearm);
        [panel + 0.54 * sleeve, panel * (1. - smooth(0.49, 0.68))]
    }

    pub(super) fn drape(self, p: Vec3, n: Vec3, arm: f32, forearm: f32) -> Vec3 {
        let [clearance, drop] = Self::weights(self.top == Top::Pullover, p.y, arm, forearm);
        let room = [0., -0.002, 0.007, 0.015][self.fit as usize];
        let loft = [0., 0.002, 0.001][self.fabric as usize];
        p + n * (room + loft) * clearance - Vec3::Y * room * drop
    }
}

// Store RGB and the four garment bits in one normal finite f32. Its
// exponent prefix avoids NaNs and denormals on every shader backend.
pub(super) fn pack(shoe: u32, fit: Fit, fabric: Fabric) -> f32 {
    f32::from_bits(0x30000000 | ((fabric as u32) << 26) | ((fit as u32) << 24) | (shoe & 0xffffff))
}

impl Instance {
    pub fn shoe_color(&self) -> [f32; 3] {
        unpack_color((self.color[2].to_bits() & 0xffffff) as f32)
    }
    pub fn garment(&self) -> Garment {
        let bits = self.color[2].to_bits();
        Garment {
            top: [Top::Pullover, Top::TShirt, Top::Jacket][self.outfit()],
            fit: [Fit::Regular, Fit::Slim, Fit::Loose, Fit::Oversized][((bits >> 24) & 3) as usize],
            fabric: [Fabric::Cotton, Fabric::Knit, Fabric::Denim][((bits >> 26) & 3) as usize],
        }
    }
    pub fn with_garment(mut self, garment: Garment) -> Self {
        self.color[3] = (self.color[3] as u32 - self.outfit() as u32 + garment.top as u32) as f32;
        self.color[2] = pack(self.color[2].to_bits(), garment.fit, garment.fabric);
        self
    }
    pub(super) fn dye_shoes(&mut self, rgb: u32) {
        let g = self.garment();
        self.color[2] = pack(rgb, g.fit, g.fabric);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::humans::Constraints;

    #[test]
    fn changing_garment_preserves_identity_and_dyes() {
        let actor = Instance::person(53, Vec3::ZERO, 0., &Constraints::default());
        let dyes = Instance::person(190, Vec3::ZERO, 0., &Constraints::default());
        for top in [Top::TShirt, Top::Jacket, Top::Pullover] {
            for fit in [Fit::Regular, Fit::Slim, Fit::Loose, Fit::Oversized] {
                for fabric in [Fabric::Cotton, Fabric::Knit, Fabric::Denim] {
                    let g = Garment { top, fit, fabric };
                    let dressed = actor.with_garment(g);
                    assert_eq!(dressed.garment(), g);
                    assert_eq!(dressed.identity, actor.identity);
                    assert_eq!(dressed.size_phase, actor.size_phase);
                    assert_eq!(dressed.hair_color(), actor.hair_color());
                    assert_eq!(dressed.chest_print(), actor.chest_print());
                    assert_eq!(dressed.shoe_color(), actor.shoe_color());
                    assert!(dressed.color[2].is_normal());
                    let dyed = dressed.street_palette(&dyes, None);
                    assert_eq!(dyed.garment(), g);
                    assert_eq!(dyed.shoe_color(), dyes.shoe_color());
                }
            }
        }
    }

    #[test]
    fn fit_moves_cloth_without_opening_the_waist_or_collar() {
        let g = Garment {
            top: Top::Pullover,
            fit: Fit::Oversized,
            fabric: Fabric::Knit,
        };
        let at = |y| g.drape(Vec3::Y * y, Vec3::Z, 0., 0.);
        assert_eq!(at(0.519), Vec3::Y * 0.519);
        assert_eq!(at(0.84), Vec3::Y * 0.84);
        assert!(at(0.62).z > 0.015);
    }
}
