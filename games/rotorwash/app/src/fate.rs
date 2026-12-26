//! How a vehicle ends: every one goes up and burns in its own way, the same
//! way each time for the same world and vehicle.

use rotorwash::mission::TargetKind;

#[derive(Clone, Debug, PartialEq)]
pub struct Fate {
    /// Metres of the first fireball.
    pub blast: f32,
    /// When the fuel goes, seconds after, and how large.
    pub fuel: Option<(f32, f32)>,
    /// Ammunition that goes off after that: when, and how large.
    pub cooks: Vec<(f32, f32)>,
    /// The fire: its size, how far off the middle, and how long it burns well.
    pub fire: f32,
    pub aside: f32,
    pub burns: f32,
    /// The column: ticks between two puffs, their width as a share, and how
    /// grey it is, 0 black oil to 1 pale.
    pub every: u64,
    pub wide: f32,
    pub grey: f32,
    /// Health below which it smokes, and below which it burns.
    pub smokes: f32,
    pub flames: f32,
}

impl Fate {
    pub fn of(seed: u32, k: usize, kind: TargetKind) -> Self {
        let mut s = seed.wrapping_mul(0x9e37_79b9) ^ (k as u32 + 1).wrapping_mul(0x85eb_ca77);
        let mut any = |a: f32, b: f32| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            a + (b - a) * (s >> 8) as f32 / (1 << 24) as f32
        };
        for _ in 0..4 { any(0.0, 1.0); }
        let (smokes, flames, aside) = (any(0.55, 0.75), any(0.25, 0.42), any(-1.6, 1.6));
        // Neighbours are never the same kind of wreck.
        let way = if kind == TargetKind::Car { 0 } else if matches!(kind, TargetKind::Aa | TargetKind::Armour) { 1 } else { (seed as usize + k) % 3 };
        let (blast, fuel, fire, burns, every, wide, grey) = match way {
            // A full tank: one great ball of fire and thick black smoke.
            0 => (any(12.0, 16.0), Some((any(0.15, 0.9), any(19.0, 25.0))), any(2.4, 3.2), any(90.0, 200.0), 5, any(1.1, 1.4), any(0.0, 0.12)),
            // Ammunition: a sharp blow, then one bang after another.
            1 => (any(13.0, 18.0), None, any(1.6, 2.3), any(60.0, 120.0), 7, any(0.8, 1.05), any(0.15, 0.4)),
            // Nearly empty: it breaks, smoulders and goes grey.
            _ => (any(9.0, 12.0), None, any(0.9, 1.4), any(25.0, 45.0), 9, any(0.6, 0.85), any(0.5, 0.9)),
        };
        let bangs = match way { 0 => any(0.0, 2.0), 1 => any(4.0, 8.0), _ => 0.0 } as usize;
        let mut at = any(0.8, 1.6);
        let cooks = (0..bangs).map(|_| { let c = (at, any(3.0, 6.5)); at += any(0.15, 1.7); c }).collect();
        Self { blast, fuel, cooks, fire, aside, burns, every, wide, grey, smokes, flames }
    }

    /// How hard it still burns `dead` seconds after: 1, then down to a smoulder.
    pub fn heat(&self, dead: f32) -> f32 { (1.0 - (dead - self.burns) / 20.0).clamp(0.25, 1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_trucks_end_alike_and_each_the_same_every_time() {
        for seed in 0..20 {
            let all: Vec<_> = (0..4).map(|k| Fate::of(seed, k, TargetKind::Truck)).collect();
            for (k, a) in all.iter().enumerate() {
                assert_eq!(*a, Fate::of(seed, k, TargetKind::Truck));
                for b in &all[..k] { assert!((a.blast - b.blast).abs() + (a.wide - b.wide).abs() + (a.aside - b.aside).abs() > 0.05, "{a:?} {b:?}"); }
            }
            assert!(all.iter().any(|f| f.fuel.is_some()) && all.iter().any(|f| f.cooks.len() > 3) && all.iter().any(|f| f.grey > 0.4));
        }
    }
}
