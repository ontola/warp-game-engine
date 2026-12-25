//! One explosion for every game: the fireball, smoke, flame tongues, embers,
//! heat shell and lights of [`crate::fx::Effects::explosion`], dust thrown
//! along the ground, and (when the game has a GPU particle pool) sparks,
//! rising embers, burning chunks and grit. Growing Guns and the Luau
//! `fx.explosion` both call [`explode`], so a blast looks the same in every
//! game at the same quality profile.
use crate::fx::Effects;
use crate::gpu_particles::{Emitter, GpuParticles};
use glam::Vec3;

/// What a blast needs to know about the world around it for its dust.
pub trait Site {
    /// The height of walkable ground under `at`, searching at most `reach`
    /// metres down (None over a drop, lava, water or a steep face).
    fn ground(&self, at: Vec3, reach: f32) -> Option<f32>;
    /// Whether something solid stands between `from` and `from + travel`.
    fn blocked(&self, _from: Vec3, _travel: Vec3) -> bool { false }
}

/// Flat open ground at a height, or a closure `|at, reach| -> Option<f32>`.
impl<F: Fn(Vec3, f32) -> Option<f32>> Site for F {
    fn ground(&self, at: Vec3, reach: f32) -> Option<f32> { self(at, reach) }
}

/// One blast's look.
#[derive(Clone, Copy, Debug)]
pub struct Blast {
    pub pos: Vec3,
    /// Fireball radius in metres.
    pub radius: f32,
    /// Fire colour (Growing Guns: 1, 0.7, 0.2).
    pub tint: Vec3,
    /// The flash's reach in metres: inverse-square falloff to zero there.
    /// None: the old unbounded arena flash (Godot falloff, 45 to 190 m).
    pub light_range: Option<f32>,
    /// Radius the ground dust is thrown for (usually `radius`).
    pub dust_radius: f32,
    /// Merge with blasts that go off within the budget's cluster distance in
    /// the same instant (the default). False keeps it its own blast: a row
    /// of small blasts along a line stays a row instead of one big cloud.
    pub cluster: bool,
    /// Share of the normal smoke, 0 to 1 (default 1).
    pub smoke: f32,
    /// How hot the fire burns and how bright the flash is, above 0 to 1
    /// (default 1, white hot at the core). A small blast in a sunlit scene
    /// keeps its orange at about 0.5.
    pub heat: f32,
}

impl Blast {
    pub fn new(pos: Vec3, radius: f32, tint: Vec3) -> Self { Blast { pos, radius, tint, light_range: Some(default_reach(radius)), dust_radius: radius, cluster: true, smoke: 1.0, heat: 1.0 } }
}

/// The flash's default reach: 2.4 blast radii (1 to 500 m).
pub fn default_reach(radius: f32) -> f32 { (radius * 2.4).clamp(1.0, 500.0) }

/// The whole blast. Dust follows the effects' quality profile; GPU
/// particles come only with a pool that is enabled.
pub fn explode(fx: &mut Effects, sparks: Option<&mut GpuParticles>, time: f32, b: &Blast, site: &dyn Site) {
    fx.explosion_clustered(time, b.pos, b.radius, b.tint, b.light_range, b.cluster, b.smoke, b.heat);
    if let Some(sparks) = sparks { particles(sparks, time, b.pos, b.radius, b.tint); }
    ground_dust(fx, time, b.pos, b.dust_radius, site);
}

/// The blast's GPU particles: white-hot sparks that skitter over the
/// ground, embers riding the fireball up, burning chunks that arc, bounce
/// and glow on as they cool, and lit grit thrown out low.
pub fn particles(sparks: &mut GpuParticles, now: f32, pos: Vec3, radius: f32, tint: Vec3) {
    if !sparks.enabled() { return; }
    let r = radius.clamp(0.5, 30.0);
    // Saturated: the tone curve whitens anything this bright anyway.
    let hot = tint * Vec3::new(1.0, 0.8, 0.5);
    let cool = tint * Vec3::new(1.0, 0.25, 0.05);
    sparks.emit(now, &Emitter { position: pos, radius: 0.15 * r, spread: 1.6, speed: [1.2 * r, 4.0 * r],
        count: (r * 260.0) as u32, life: [0.35, 1.5], size: [0.05, 0.025], glow: 60_000.0,
        color: [hot.extend(1.0), cool.extend(0.0)], ..Emitter::sparks() });
    sparks.emit(now, &Emitter { position: pos + Vec3::Y * 0.2 * r, radius: 0.45 * r, speed: [0.3, 0.6 * r],
        count: (r * 80.0) as u32, duration: 0.5, life: [1.2, 3.2], size: [0.08, 0.04], glow: 40_000.0,
        color: [(tint * Vec3::new(1.0, 0.45, 0.1)).extend(1.0), (tint * Vec3::new(0.7, 0.12, 0.02)).extend(0.0)], ..Emitter::embers() });
    sparks.emit(now, &Emitter { position: pos + Vec3::Y * 0.1 * r, radius: 0.25 * r, spread: 1.3, speed: [0.5 * r, 2.4 * r],
        count: (r * 120.0) as u32, life: [2.0, 5.5], size: [0.09, 0.05], glow: 20_000.0,
        color: [(tint * Vec3::new(1.0, 0.6, 0.18)).extend(1.0), (tint * Vec3::new(0.55, 0.06, 0.01)).extend(0.0)], ..Emitter::burning() });
    sparks.emit(now, &Emitter { position: pos, radius: 0.3 * r, spread: 1.4, speed: [0.5 * r, 1.8 * r],
        count: (r * 90.0) as u32, life: [1.0, 2.6], size: [0.06, 0.14],
        color: [Vec3::new(0.26, 0.23, 0.19).extend(0.85), Vec3::new(0.3, 0.28, 0.25).extend(0.0)], ..Emitter::dust() });
}

/// Dust pushed out along the ground. A few spawn-time rays keep it off
/// drops and out of walls; there is no per-frame CPU simulation. The
/// effects' budget sets the share: all on full, a quarter on low, none on
/// minimum.
pub fn ground_dust(fx: &mut Effects, time: f32, pos: Vec3, radius: f32, site: &dyn Site) {
    let share = fx.dust_share();
    if radius < 1.5 || share <= 0.0 { return; }
    let full = ((radius * 14.0) as usize).clamp(24, 100);
    let count = ((full as f32 * share) as usize).min(fx.dust_capacity(time));
    if count == 0 { return; }
    let mut rng = 0x9e37_79b9u32 ^ pos.x.to_bits() ^ pos.z.to_bits().rotate_left(9) ^ time.to_bits();
    let mut random = || { rng ^= rng << 13; rng ^= rng >> 17; rng ^= rng << 5; (rng as f64 / u32::MAX as f64) as f32 };
    let phase = (pos.x * 3.17 + pos.z * 1.29 + time * 2.3).sin() * 3.0;
    let reach = radius.min(12.0);
    let drop = reach * 0.65 + 1.0;
    for _ in 0..count {
        let angle = phase + random() * std::f32::consts::TAU;
        let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
        let start = pos + dir * reach * (0.3 + random() * 0.9);
        let travel = dir * reach * (0.7 + random() * 1.2);
        let ground = |at: Vec3| site.ground(at + Vec3::Y * 0.5, drop);
        let (Some(y), Some(end_y)) = (ground(start), ground(start + travel)) else { continue };
        if (y - end_y).abs() > 0.5 { continue; }
        let at = Vec3::new(start.x, y + 0.55, start.z);
        if site.blocked(at, travel) { continue; }
        fx.ground_dust(time, at, travel, (reach * 0.3).clamp(0.8, 2.8) * (0.65 + random() * 0.5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::ExplosionBudget;

    #[test]
    fn dust_follows_the_quality_profile_and_the_ground() {
        let flat = |_: Vec3, _: f32| Some(0.0f32);
        let count = |budget| {
            let mut fx = Effects::with_explosion_budget(budget);
            ground_dust(&mut fx, 0.0, Vec3::new(0.0, 1.0, 0.0), 7.0, &flat);
            fx.len()
        };
        let (full, low, minimum) = (count(ExplosionBudget::FULL), count(ExplosionBudget::LOW), count(ExplosionBudget::MINIMUM));
        assert!(full > 0, "ground explosion must raise dust");
        assert_eq!(low, full / 4);
        assert_eq!(minimum, 0);
        let mut fx = Effects::with_explosion_budget(ExplosionBudget::FULL);
        ground_dust(&mut fx, 0.0, Vec3::new(0.0, 100.0, 0.0), 7.0, &|at: Vec3, reach: f32| (at.y - reach <= 0.0).then_some(0.0));
        assert_eq!(fx.len(), 0, "a blast high in the air raises no dust");
    }
}
