//! Adaptive quality: hold the frame rate (the display's, at most 120) by
//! trading render resolution and grass, one rung of a fixed ladder at a time.
//! Grass never thins below the F2 floor (engine_debug GRASS_FLOOR): Joep
//! found bare ground under load worse than a softer picture (10 December
//! 2026), so past the floor only resolution drops.
//!
//! The only signal is the presented frame interval. With vsync a frame that
//! fits shows up at the refresh period, so there is no measure of headroom:
//! the controller steps up after a calm spell and, when that step misses,
//! waits twice as long before trying again.
//!
//! One or two players get up to 120 fps. With three or four on the screen it
//! aims at a steady 60 in a nearly full-resolution picture instead (Joep, 25
//! December 2026): at 4K, 120 took them to half resolution and still missed.
//! Steady means a whole number of refreshes a frame, so 72 on a 144 Hz display.
//! Every fifth frame shown a refresh late reads as stutter while the median is
//! still fine, so late frames count too.
use std::time::{Duration, Instant};

/// Best first. Render scale applies to both axes of the output; the grass
/// factors multiply the debug menu's own distance and patch-count values.
/// Grass is the costliest layer, so it gives way before resolution drops far:
/// a mild resolution cut, then grass down to nothing, then the rest of the
/// resolution. Past the shortened blades the terrain shades the field as a
/// canopy (render's meadow_canopy.wgsl), so a short reach still reads as grass.
const LADDER: [Rung; 12] = [
    Rung { scale: 1.00, grass_distance: 1.00, grass_count: 1.00 },
    Rung { scale: 0.90, grass_distance: 1.00, grass_count: 1.00 },
    Rung { scale: 0.85, grass_distance: 0.70, grass_count: 1.00 },
    Rung { scale: 0.80, grass_distance: 0.50, grass_count: 0.90 },
    Rung { scale: 0.80, grass_distance: 0.35, grass_count: 0.80 },
    Rung { scale: 0.80, grass_distance: 0.25, grass_count: 0.65 },
    Rung { scale: 0.80, grass_distance: 0.18, grass_count: 0.50 },
    Rung { scale: 0.80, grass_distance: 0.12, grass_count: 0.30 },
    Rung { scale: 0.75, grass_distance: 0.10, grass_count: 0.10 },
    Rung { scale: 0.70, grass_distance: 0.10, grass_count: 0.00 },
    Rung { scale: 0.60, grass_distance: 0.10, grass_count: 0.00 },
    Rung { scale: 0.50, grass_distance: 0.10, grass_count: 0.00 },
];
const WINDOW: usize = 24;
/// A median this far over the period means frames are being missed.
const SLOW: f64 = 1.12;
/// A median this close to the period counts as calm.
const CALM: f64 = 1.04;
/// A frame this far over the period came a refresh late.
const LATE: f64 = 1.25;
/// This share of late frames in the window is too many, and this few is calm.
const LATE_SHARE: f64 = 0.18;
const CALM_LATE_SHARE: f64 = 0.05;
const SETTLE: Duration = Duration::from_millis(600);
const FIRST_TRY_UP: Duration = Duration::from_secs(3);
const MAX_TRY_UP: Duration = Duration::from_secs(40);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rung { pub scale: f32, pub grass_distance: f32, pub grass_count: f32 }

/// Joep's target on the Mancave: 120 fps. A faster display (144 Hz) is not a
/// reason to drop to the bottom rung chasing frames nobody asked for.
const MAX_TARGET_FPS: f64 = 120.0;
/// What three or four players aim at, to the nearest whole number of refreshes.
const SPLIT_TARGET_FPS: f64 = 60.0;

fn target_fps(refresh: f64, views: usize) -> f64 {
    if views > 2 { refresh / (refresh / SPLIT_TARGET_FPS).round().max(1.0) } else { refresh.min(MAX_TARGET_FPS) }
}

pub struct AdaptiveQuality {
    target_ms: f64,
    /// The display's rate; none with SIDEWAYS_FPS_TARGET, which holds for any
    /// number of players.
    refresh: Option<f64>,
    /// Off (F2 Grass): the top rung, whatever the frame rate.
    enabled: bool,
    level: usize,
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
        let refresh = refresh_hz.filter(|hz| hz.is_finite() && *hz >= 24.0).unwrap_or(60.0);
        let (fps, refresh) = match std::env::var("SIDEWAYS_FPS_TARGET").ok().and_then(|v| v.parse::<f64>().ok()) {
            Some(v) if v <= 0.0 => return None,
            Some(v) => (v, None),
            None => (target_fps(refresh, 1), Some(refresh)),
        };
        Some(Self { target_ms: 1000.0 / fps, refresh, enabled: true, level: 0, samples: Vec::with_capacity(WINDOW), changed: now,
            calm_since: None, try_up: FIRST_TRY_UP, probing: None })
    }

    /// How many players' views are on the screen. A new target starts from the
    /// top rung.
    pub fn set_views(&mut self, views: usize, now: Instant) {
        let Some(refresh) = self.refresh else { return; };
        let target_ms = 1000.0 / target_fps(refresh, views);
        if (target_ms - self.target_ms).abs() < 1e-9 { return; }
        self.target_ms = target_ms;
        self.restart(now);
    }

    fn restart(&mut self, now: Instant) {
        self.level = 0;
        self.changed = now;
        self.calm_since = None;
        self.probing = None;
        self.try_up = FIRST_TRY_UP;
        self.samples.clear();
    }

    pub fn rung(&self) -> Rung { LADDER[if self.enabled { self.level } else { 0 }] }

    /// F2's switch. Turning it back on starts again from the top rung.
    pub fn set_enabled(&mut self, enabled: bool, now: Instant) {
        if enabled == self.enabled { return; }
        self.enabled = enabled;
        self.restart(now);
    }

    /// Feed one presented frame interval. Returns true when the rung changed.
    pub fn frame(&mut self, dt_ms: f64, now: Instant) -> bool {
        if !self.enabled || !dt_ms.is_finite() || dt_ms <= 0.0 { return false; }
        // A changed rung reallocates targets: skip its own hitch.
        if now.duration_since(self.changed) < SETTLE { self.samples.clear(); return false; }
        if self.samples.len() == WINDOW { self.samples.remove(0); }
        self.samples.push(dt_ms);
        if self.samples.len() < WINDOW / 2 { return false; }
        let mut sorted = self.samples.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let late = sorted.iter().filter(|ms| **ms > self.target_ms * LATE).count() as f64 / sorted.len() as f64;
        // Two late frames in half a window say nothing yet about their share.
        let too_many_late = self.samples.len() == WINDOW && late > LATE_SHARE;
        if median > self.target_ms * SLOW || too_many_late {
            self.calm_since = None;
            if self.probing.take().is_some_and(|t| now.duration_since(t) < self.try_up) {
                self.try_up = (self.try_up * 2).min(MAX_TRY_UP);
            }
            // Far behind: skip a rung so a heavy scene settles within seconds.
            return self.step(if median > self.target_ms * 1.6 { 2 } else { 1 }, now);
        }
        if self.probing.is_some_and(|t| now.duration_since(t) >= self.try_up) {
            // A step up that held shortens the wait again, but not at once: on
            // a stage of easy and heavy stretches the next one may not hold.
            self.probing = None;
            self.try_up = (self.try_up / 2).max(FIRST_TRY_UP);
        }
        if median <= self.target_ms * CALM && late <= CALM_LATE_SHARE {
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
        self.level = next;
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

    /// The debug menu's grass settings scaled down by the current rung, never
    /// below `floor` (0..1) of them.
    pub fn apply(&self, mut options: render::debug_settings::DebugRenderOptions, floor: f32) -> render::debug_settings::DebugRenderOptions {
        let r = self.rung();
        let floor = floor.clamp(0.0, 1.0);
        options.meadow_distance_scale = (options.meadow_distance_scale * r.grass_distance.max(floor)).clamp(render::debug_settings::MEADOW_DISTANCE_SCALE_MIN, 1.0);
        options.meadow_density = (options.meadow_density * r.grass_count.max(floor)).clamp(0.0, 1.0);
        options
    }

    pub fn metadata(&self) -> serde_json::Value {
        let r = self.rung();
        serde_json::json!({"target_fps": 1000.0 / self.target_ms, "enabled": self.enabled, "level": self.level, "levels": LADDER.len(),
            "render_scale": r.scale, "grass_distance": r.grass_distance, "grass_count": r.grass_count})
    }

    pub fn label(&self) -> String {
        let r = self.rung();
        if !self.enabled { return format!("off ({:.0} fps target): full quality", 1000.0 / self.target_ms); }
        format!("{:.0} fps target: render {:.0}%, grass reach {:.0}%, grass count {:.0}%",
            1000.0 / self.target_ms, r.scale * 100.0, r.grass_distance * 100.0, r.grass_count * 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(q: &mut AdaptiveQuality, start: &mut Instant, dt: f64, frames: usize) {
        for _ in 0..frames { *start += Duration::from_secs_f64(dt / 1000.0); q.frame(dt, *start); }
    }

    fn quality(now: Instant) -> AdaptiveQuality {
        AdaptiveQuality { target_ms: 1000.0 / 120.0, refresh: Some(120.0), enabled: true, level: 0, samples: vec![], changed: now - SETTLE,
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
    fn grass_never_thins_below_the_floor_and_off_means_full_quality() {
        let now = Instant::now();
        let mut q = quality(now);
        q.level = LADDER.len() - 1;
        let full = render::debug_settings::DebugRenderOptions::default();
        let kept = q.apply(full, 0.5);
        assert!(kept.meadow_density >= full.meadow_density * 0.5 - 1e-6);
        assert!(kept.meadow_distance_scale >= (full.meadow_distance_scale * 0.5).max(render::debug_settings::MEADOW_DISTANCE_SCALE_MIN) - 1e-6);
        assert_eq!(q.apply(full, 0.0).meadow_density, 0.0);
        q.set_enabled(false, now);
        assert_eq!(q.rung(), LADDER[0]);
        assert_eq!(q.render_size(3840, 2160), (3840, 2160));
        let mut t = now + SETTLE;
        run(&mut q, &mut t, 30.0, 200);
        assert_eq!(q.rung(), LADDER[0], "off never steps down");
    }

    #[test]
    fn a_144_hz_display_still_aims_at_120_fps() {
        if std::env::var("SIDEWAYS_FPS_TARGET").is_ok() { return; }
        let q = AdaptiveQuality::new(Some(144.0), Instant::now()).unwrap();
        assert!((q.target_ms - 1000.0 / 120.0).abs() < 1e-9);
        let q = AdaptiveQuality::new(Some(60.0), Instant::now()).unwrap();
        assert!((q.target_ms - 1000.0 / 60.0).abs() < 1e-9);
    }

    #[test]
    fn three_or_four_players_aim_at_a_steady_60() {
        for (hz, views, fps) in [(60.0, 4, 60.0), (120.0, 4, 60.0), (119.88, 3, 59.94), (144.0, 4, 72.0), (165.0, 4, 55.0), (50.0, 4, 50.0), (120.0, 2, 120.0), (144.0, 1, 120.0)] {
            assert!((target_fps(hz, views) - fps).abs() < 1e-9, "{hz} Hz, {views} views");
        }
        let mut now = Instant::now();
        let mut q = quality(now);
        q.set_views(4, now);
        now += SETTLE;
        run(&mut q, &mut now, 16.6, 600);
        assert_eq!(q.level, 0, "60 fps on a 120 Hz display is on target");
        q.set_views(1, now);
        run(&mut q, &mut now, 16.6, 200);
        assert!(q.level > 0);
    }

    #[test]
    fn a_late_frame_in_every_five_is_too_many_and_a_rare_one_is_not() {
        for (every, steps) in [(5, true), (30, false)] {
            let mut now = Instant::now();
            let mut q = quality(now);
            q.set_views(4, now);
            now += SETTLE;
            for i in 0..600 { run(&mut q, &mut now, if i % every == 0 { 25.0 } else { 16.6 }, 1); }
            assert_eq!(q.level > 0, steps, "one late in {every}");
        }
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
