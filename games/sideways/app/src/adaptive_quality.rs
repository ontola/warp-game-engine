//! Adaptive quality: hold the display's frame rate by trading render
//! resolution and grass coverage, one rung of a fixed ladder at a time.
//!
//! The only signal is the presented frame interval. With vsync a frame that
//! fits shows up at the refresh period, so there is no measure of headroom:
//! the controller steps up after a calm spell and, when that step misses,
//! waits twice as long before trying again.
use std::time::{Duration, Instant};

/// Best first. Render scale applies to both axes of the output; the grass
/// factors multiply the debug menu's own distance and patch-count values.
/// Keep grass on the near banks in a chase view. In an 80 m windswept field
/// the shortest rung still draws to 24 m. The player's fade width sets the
/// start of its transition. The distance and patch fractions together retain about 3% of the full field's
/// expected patches before habitat and view culling. Lower rungs then trade
/// render resolution for frame time.
const LADDER: [Rung; 12] = [
    Rung { scale: 1.00, grass_distance: 1.00, grass_count: 1.00 },
    Rung { scale: 0.90, grass_distance: 1.00, grass_count: 1.00 },
    Rung { scale: 0.85, grass_distance: 0.70, grass_count: 1.00 },
    Rung { scale: 0.80, grass_distance: 0.50, grass_count: 0.90 },
    Rung { scale: 0.80, grass_distance: 0.40, grass_count: 0.80 },
    Rung { scale: 0.80, grass_distance: 0.35, grass_count: 0.65 },
    Rung { scale: 0.80, grass_distance: 0.32, grass_count: 0.50 },
    Rung { scale: 0.80, grass_distance: 0.30, grass_count: 0.40 },
    Rung { scale: 0.75, grass_distance: 0.30, grass_count: 0.35 },
    Rung { scale: 0.70, grass_distance: 0.30, grass_count: 0.35 },
    Rung { scale: 0.60, grass_distance: 0.30, grass_count: 0.35 },
    Rung { scale: 0.50, grass_distance: 0.30, grass_count: 0.35 },
];
const WINDOW: usize = 24;
/// A median this far over the period means frames are being missed.
const SLOW: f64 = 1.12;
/// A median this close to the period counts as calm.
const CALM: f64 = 1.04;
const SETTLE: Duration = Duration::from_millis(600);
const FIRST_TRY_UP: Duration = Duration::from_secs(3);
const MAX_TRY_UP: Duration = Duration::from_secs(40);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rung { pub scale: f32, pub grass_distance: f32, pub grass_count: f32 }

pub struct AdaptiveQuality {
    target_ms: f64,
    level: usize,
    previous_level: usize,
    grass_progress: f32,
    samples: Vec<f64>,
    changed: Instant,
    calm_since: Option<Instant>,
    try_up: Duration,
    /// The last step up, while a miss right after it still counts against it.
    probing: Option<Instant>,
}

impl AdaptiveQuality {
    /// `SIDEWAYS_FPS_TARGET` overrides the refresh rate; 0 turns this off.
    pub fn new(refresh_hz: Option<f64>, now: Instant) -> Option<Self> {
        let fps = match std::env::var("SIDEWAYS_FPS_TARGET").ok().and_then(|v| v.parse::<f64>().ok()) {
            Some(v) if v <= 0.0 => return None,
            Some(v) => v,
            None => refresh_hz.filter(|hz| hz.is_finite() && *hz >= 24.0).unwrap_or(60.0),
        };
        Some(Self { target_ms: 1000.0 / fps, level: 0, previous_level: 0, grass_progress: 1.0, samples: Vec::with_capacity(WINDOW), changed: now,
            calm_since: None, try_up: FIRST_TRY_UP, probing: None })
    }

    pub fn rung(&self) -> Rung {
        let target = LADDER[self.level];
        if self.grass_progress >= 1.0 { return target; }
        let from = LADDER[self.previous_level];
        let t = self.grass_progress;
        let weight = t * t * (3.0 - 2.0 * t);
        Rung {
            scale: target.scale,
            grass_distance: from.grass_distance + (target.grass_distance - from.grass_distance) * weight,
            grass_count: from.grass_count + (target.grass_count - from.grass_count) * weight,
        }
    }

    /// Feed one presented frame interval. Returns true when the rung changed.
    pub fn frame(&mut self, dt_ms: f64, now: Instant) -> bool {
        if !dt_ms.is_finite() || dt_ms <= 0.0 { return false; }
        // Resolution changes once. Move the grass boundary across subsequent
        // presentations and finish before another quality decision is due.
        self.grass_progress = (now.duration_since(self.changed).as_secs_f32() / SETTLE.as_secs_f32()).min(1.0);
        // A changed rung reallocates targets: skip its own hitch.
        if now.duration_since(self.changed) < SETTLE { self.samples.clear(); return false; }
        if self.samples.len() == WINDOW { self.samples.remove(0); }
        self.samples.push(dt_ms);
        if self.samples.len() < WINDOW / 2 { return false; }
        let mut sorted = self.samples.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        if median > self.target_ms * SLOW {
            self.calm_since = None;
            if self.probing.take().is_some_and(|t| now.duration_since(t) < self.try_up) {
                self.try_up = (self.try_up * 2).min(MAX_TRY_UP);
            }
            // Far behind: skip a rung so a heavy scene settles within seconds.
            return self.step(if median > self.target_ms * 1.6 { 2 } else { 1 }, now);
        }
        if self.probing.is_some_and(|t| now.duration_since(t) >= self.try_up) {
            self.probing = None;
            self.try_up = FIRST_TRY_UP;
        }
        if median <= self.target_ms * CALM {
            let since = *self.calm_since.get_or_insert(now);
            if self.level > 0 && now.duration_since(since) >= self.try_up {
                self.probing = Some(now);
                return self.step(-1, now);
            }
        } else {
            self.calm_since = None;
        }
        false
    }

    fn step(&mut self, by: isize, now: Instant) -> bool {
        let next = (self.level as isize + by).clamp(0, LADDER.len() as isize - 1) as usize;
        if next == self.level { return false; }
        self.previous_level = self.level;
        self.level = next;
        self.grass_progress = 0.0;
        self.changed = now;
        self.calm_since = None;
        self.samples.clear();
        true
    }

    /// The render size for an output size, rounded to even pixels.
    pub fn render_size(&self, width: u32, height: u32) -> (u32, u32) {
        let s = self.rung().scale;
        let even = |v: u32| (((v as f32 * s) as u32) & !1).max(2);
        if s >= 1.0 { (width, height) } else { (even(width), even(height)) }
    }

    /// The debug menu's grass settings scaled down by the current rung.
    pub fn apply(&self, options: render::debug_settings::DebugRenderOptions) -> render::debug_settings::DebugRenderOptions {
        let r = self.rung();
        scale_grass(options, r.grass_distance, r.grass_count)
    }

    pub fn metadata(&self) -> serde_json::Value {
        let r = self.rung();
        serde_json::json!({"target_fps": 1000.0 / self.target_ms, "level": self.level, "levels": LADDER.len(),
            "render_scale": r.scale, "grass_distance": r.grass_distance, "grass_count": r.grass_count})
    }

    pub fn label(&self) -> String {
        let r = LADDER[self.level];
        format!("{:.0} fps target: render {:.0}%, grass reach {:.0}%, grass count {:.0}%",
            1000.0 / self.target_ms, r.scale * 100.0, r.grass_distance * 100.0, r.grass_count * 100.0)
    }
}

/// Combine the player's grass controls with live or recorded adaptive factors.
pub(crate) fn scale_grass(
    mut options: render::debug_settings::DebugRenderOptions,
    distance: f32,
    count: f32,
) -> render::debug_settings::DebugRenderOptions {
    options.meadow_distance_scale = (options.meadow_distance_scale * distance)
        .clamp(render::debug_settings::MEADOW_DISTANCE_SCALE_MIN, 1.0);
    options.meadow_density = (options.meadow_density * count).clamp(0.0, 1.0);
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(q: &mut AdaptiveQuality, start: &mut Instant, dt: f64, frames: usize) {
        for _ in 0..frames { *start += Duration::from_secs_f64(dt / 1000.0); q.frame(dt, *start); }
    }

    fn quality(now: Instant) -> AdaptiveQuality {
        AdaptiveQuality { target_ms: 1000.0 / 120.0, level: 0, previous_level: 0, grass_progress: 1.0, samples: vec![], changed: now - SETTLE,
            calm_since: None, try_up: FIRST_TRY_UP, probing: None }
    }

    #[test]
    fn slow_frames_step_down_and_calm_frames_step_back_up() {
        let mut now = Instant::now();
        let mut q = quality(now);
        run(&mut q, &mut now, 16.0, 200);
        assert!(q.level >= 2, "level {}", q.level);
        let low = q.level;
        run(&mut q, &mut now, 8.3, 120 * 4);
        assert!(q.level < low);
    }

    #[test]
    fn grass_transitions_between_rungs_without_a_frame_wide_jump() {
        let now = Instant::now();
        let mut q = quality(now);
        assert!(q.step(4, now));
        assert_eq!(q.rung().scale, LADDER[4].scale);
        assert_eq!(q.rung().grass_distance, LADDER[0].grass_distance);
        let mut previous = q.rung();
        for frame in 1..=60 {
            q.frame(10.0, now + Duration::from_millis(frame * 10));
            let r = q.rung();
            assert!((previous.grass_distance - r.grass_distance).abs() < 0.016);
            assert!(r.grass_count <= previous.grass_count);
            assert_eq!(q.metadata()["grass_distance"], serde_json::json!(r.grass_distance));
            previous = r;
        }
        assert_eq!(q.rung(), LADDER[4]);
        assert!(q.step(-3, now + SETTLE));
        assert_eq!(q.rung().grass_distance, LADDER[4].grass_distance);
        q.frame(10.0, now + SETTLE + SETTLE);
        assert_eq!(q.rung(), LADDER[1]);
    }

    #[test]
    fn calm_frames_at_the_top_stay_there() {
        let mut now = Instant::now();
        let mut q = quality(now);
        run(&mut q, &mut now, 8.33, 1200);
        assert_eq!(q.level, 0);
    }

    #[test]
    fn a_failed_step_up_waits_longer_before_the_next() {
        let mut now = Instant::now();
        let mut q = quality(now);
        q.level = 3;
        run(&mut q, &mut now, 8.3, 120 * 4);
        assert_eq!(q.level, 2);
        run(&mut q, &mut now, 12.0, 40);
        assert_eq!(q.level, 3);
        assert_eq!(q.try_up, FIRST_TRY_UP * 2);
    }

    #[test]
    fn roadside_grass_survives_at_every_rung_and_respects_the_players_settings() {
        use render::debug_settings::DebugRenderOptions;
        let mut quality = quality(Instant::now());
        let requested = DebugRenderOptions { meadow_density: 0.55, ..Default::default() };
        let mut previous = requested;
        for level in 0..LADDER.len() {
            quality.level = level;
            let active = quality.apply(requested);
            assert!(active.meadow_enabled);
            assert!(active.meadow_distance_scale * 80.0 >= 24.0);
            assert!(active.meadow_density >= requested.meadow_density * 0.35);
            assert!(active.meadow_distance_scale <= previous.meadow_distance_scale);
            assert!(active.meadow_density <= previous.meadow_density);
            assert!(!quality.apply(DebugRenderOptions { meadow_enabled: false, ..requested }).meadow_enabled);
            assert_eq!(quality.apply(DebugRenderOptions { meadow_density: 0.0, ..requested }).meadow_density, 0.0);
            previous = active;
        }
        let footprint = previous.meadow_distance_scale.powi(2) * previous.meadow_density / requested.meadow_density;
        assert!(footprint <= 0.032);
    }

    #[test]
    fn render_size_keeps_even_pixels_and_native_at_the_top() {
        let now = Instant::now();
        let mut q = quality(now);
        assert_eq!(q.render_size(3840, 2160), (3840, 2160));
        q.level = LADDER.len() - 1;
        assert_eq!(q.render_size(3840, 2160), (1920, 1080));
        q.level = 3;
        let (w, h) = q.render_size(3841, 2161);
        assert!(w % 2 == 0 && h % 2 == 0);
    }
}
