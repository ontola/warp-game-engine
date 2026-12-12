//! Adult body controls. The seed also selects residual skeletal variation.
use super::{body_deviate, sample, seeded_height};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dna {
    pub height_m: f32,
    pub weight_kg: f32,
    /// Relative muscularity, 0 to 1.
    pub muscle: f32,
    /// Hip-led (-1) through balanced (0) to shoulder-led (+1).
    pub shape: f32,
    pub age_years: f32,
}

impl Dna {
    pub fn seeded(seed: u64, heights: [f32; 2]) -> Self {
        let height_m = seeded_height(seed, heights);
        let bmi = 24.
            + 2.4 * body_deviate(seed, 38).clamp(-3., 3.)
            + 1.4 * body_deviate(seed, 44).clamp(-3., 3.);
        Self {
            height_m,
            weight_kg: bmi * height_m * height_m,
            muscle: (0.5 + 0.18 * body_deviate(seed, 56)).clamp(0., 1.),
            shape: (body_deviate(seed, 50) / 3.).clamp(-1., 1.),
            age_years: 18. + 60. * sample(seed, 62).powf(1.4),
        }
    }

    /// Convert mass at a given stature to bounded silhouette changes.
    /// These are artistic proportions, not a physical volume solver.
    pub(super) fn proportions(self, seed: u64) -> (f32, [f32; 3]) {
        let bmi = self.weight_kg / (self.height_m * self.height_m);
        let mass = ((bmi - 24.) / 3.).clamp(-2.7, 4.);
        let frame = body_deviate(seed, 63).clamp(-2.5, 2.5);
        let muscle = self.muscle.clamp(0., 1.) - 0.5;
        let shape = self.shape.clamp(-1., 1.);
        let maturity = ((self.age_years - 40.) / 40.).clamp(-0.5, 1.);
        let breadth = 1. + 0.043 * mass + 0.017 * frame
            - 0.20 * ((self.height_m - 1.75) / 1.75).clamp(-0.25, 0.25);
        let chest = 0.009 * mass + 0.060 * shape + 0.085 * muscle - 0.012 * maturity;
        let waist = 0.033 * mass - 0.010 * shape - 0.085 * muscle + 0.032 * maturity;
        let hips = 0.012 * mass - 0.055 * shape + 0.010 * muscle;
        (breadth, [chest, waist, hips])
    }
}
