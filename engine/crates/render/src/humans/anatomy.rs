//! A four-byte extension to a seeded adult. A zero nibble asks for a draw,
//! 1..15 store signed values -7..7. The word is used at fitting time only.
use super::{Dna, body_deviate};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(try_from = "Controls")]
#[repr(transparent)]
pub struct Anatomy(u32);

#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Controls {
    structure: Option<f32>,
    breadth: Option<f32>,
    relief: Option<f32>,
    fullness: Option<f32>,
    eyes: Option<f32>,
    taper: Option<f32>,
    volume: Option<f32>,
    asymmetry: Option<f32>,
}

impl TryFrom<Controls> for Anatomy {
    type Error = &'static str;
    fn try_from(v: Controls) -> Result<Self, Self::Error> {
        let mut out = Self::default();
        for (i, value) in [
            v.structure,
            v.breadth,
            v.relief,
            v.fullness,
            v.eyes,
            v.taper,
            v.volume,
            v.asymmetry,
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(x) = value {
                if !(-1.0..=1.0).contains(&x) {
                    return Err("anatomy factors must be in -1..1");
                }
                out.set(i, x);
            }
        }
        Ok(out)
    }
}

impl Anatomy {
    pub fn from_bits(bits: u32) -> Self {
        Self(bits)
    }
    pub fn bits(self) -> u32 {
        self.0
    }
    fn set(&mut self, i: usize, value: f32) {
        let n = (value.clamp(-1., 1.) * 7.).round() as i32 + 8;
        self.0 |= (n as u32) << (4 * i);
    }

    /// Disjoint channels leave the base identity, clothing and gait alone.
    /// Six uniform draws give a bounded bell curve. These loadings are
    /// artistic choices, not estimates of population statistics.
    pub fn resolve(mut self, seed: u64, dna: Dna) -> Self {
        let draw = |i: u64| body_deviate(seed, 112 + i * 6) / 2.8;
        let bmi = dna.weight_kg / (dna.height_m * dna.height_m);
        let offsets = [
            0.48 * (dna.androgen - 0.5),
            0.80 * (dna.frame - 0.5),
            0.50 * (dna.angularity - 0.5),
            0.,
            0.,
            -0.5 * dna.shape - 0.35 * (dna.fat_distribution - 0.5),
            ((bmi - 24.) / 21.).clamp(-0.4, 0.4),
            0.,
        ];
        for (i, offset) in offsets.into_iter().enumerate() {
            if self.0 >> (4 * i) & 15 == 0 {
                self.set(i, draw(i as u64) + offset);
            }
        }
        self
    }

    fn values(self) -> [f32; 8] {
        std::array::from_fn(|i| {
            let code = (self.0 >> (4 * i)) & 15;
            if code == 0 {
                0.
            } else {
                (code as f32 - 8.) / 7.
            }
        })
    }

    /// Correlated landmarks. The same fullness controls both lips, and
    /// jaw, chin and nose share structure without locking them together.
    pub fn face(self) -> [f32; 9] {
        let [s, b, r, f, e, _, _, a] = self.values();
        [
            0.78 * s + 0.47 * b,
            0.83 * r + 0.32 * b,
            0.72 * b + 0.37 * s + 0.12 * f,
            0.89 * f - 0.26 * s,
            0.61 * b + 0.33 * e,
            0.81 * e + 0.18 * r,
            0.48 * e + 0.40 * r - 0.21 * s,
            0.79 * s - 0.35 * b + 0.15 * r,
            a,
        ]
        .map(|x| x.clamp(-1., 1.))
    }

    pub fn contour(self) -> [f32; 4] {
        let [_, _, _, _, _, t, v, _] = self.values();
        [
            0.78 * v - 0.90 * t,
            0.62 * t + 0.55 * v,
            0.75 * t + 0.64 * v,
            0.44 * t + 0.63 * v,
        ]
        .map(|x| x.clamp(-1., 1.))
    }

    /// Smooth fullness and localized muscle definition for the fitter.
    /// The shoulder transform preserves reach by scaling arms with height.
    /// Recover the missing breadth from the same packed build as the trunk.
    /// These are shape weights, not estimates of tissue percentages.
    pub fn composition(self, person: &super::Instance) -> (f32, f32) {
        let scale = person.body_scale();
        let breadth = scale.x / scale.y - super::dna::FRAME_SCALE;
        let volume = self.values()[6];
        let muscle = (2. * person.muscle() - 1.).max(0.);
        let soft = (3.6 * breadth + 0.53 * volume - 0.46 * muscle).clamp(-0.33, 1.);
        (soft, muscle)
    }

    /// A moderate residual of the four registered heads keeps their
    /// individual character without letting one corner dominate the mix.
    pub fn weights(self, base: [f32; 4]) -> [f32; 4] {
        base.map(|x| 0.25 + 0.58 * (x - 0.25))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::humans::Instance;

    #[test]
    fn body_mass_and_muscle_have_separate_effects_at_fixed_stature() {
        let dna = Dna::population(25, [1.62; 2]);
        let profile = Anatomy::default().resolve(25, dna);
        let sample = |weight_kg, muscle| {
            let body = Dna {
                weight_kg,
                muscle,
                ..dna
            };
            let person = Instance::from_dna(25, glam::Vec3::ZERO, 0., body, None);
            profile.composition(&person)
        };
        let light = sample(61., 0.35);
        let full = sample(91., 0.35);
        let strong = sample(91., 0.95);
        assert!(full.0 > light.0 && full.1 == light.1);
        assert!(strong.0 < full.0 && strong.1 > full.1);
    }

    #[test]
    fn seeded_population_is_central_correlated_and_replayable() {
        assert_eq!(std::mem::size_of::<Anatomy>(), 4);
        assert_eq!(std::mem::size_of::<Instance>(), 64);
        let (mut center, mut tails) = (0, 0);
        let (mut sum, mut jaw2, mut chin2, mut cross) = (0., 0., 0., 0.);
        let n = 16384;
        for seed in 0..n {
            let dna = Dna::seeded(seed, [1.50, 2.0]);
            let p = Anatomy::default().resolve(seed, dna);
            assert_eq!(Anatomy::from_bits(p.bits()).resolve(seed + 1, dna), p);
            let f = p.face();
            assert!(f.into_iter().chain(p.contour()).all(|x| x.abs() <= 1.));
            if f[0].abs() < 0.35 {
                center += 1;
            }
            if f[0].abs() > 0.85 {
                tails += 1;
            }
            sum += f[0];
            jaw2 += f[0] * f[0];
            chin2 += f[7] * f[7];
            cross += f[0] * f[7];
        }
        let corr = cross / (jaw2 * chin2).sqrt();
        eprintln!(
            "{n} samples, jaw mean {:.4}, center {center}, tails {tails}, jaw/chin cosine {corr:.3}",
            sum / n as f32
        );
        assert!((0.3..0.85).contains(&corr));
        assert!(sum.abs() < n as f32 * 0.03 && center > n / 2 && tails > 0 && tails < n / 15);
    }
}
