//! What a frame costs the GPU, pass by pass, and inside the shading passes
//! step by step (triangle, material, sun shadow, reflections, fog and so on;
//! [`render::shade_stages`]). `warp costs DIR`, or the `costs` step of any
//! [`crate::script`]. Guide: engine/docs/render-costs.md.
//!
//! The scene stands still: every frame draws the same moment, so a pass that
//! only runs when something changes (cached sun maps) shows its resting cost.
use crate::{Game, Headless};
use render::debug_timing::pass_group;
use render::gpu_profile::GpuProfileSample;
use render::shade_stages::{StageId, StageState};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;

/// A step is measured in one of this many frames; the others time the
/// passes with nothing extra in front of them.
const EVERY: u32 = 2;
/// Frames before anything counts: temporal history, streaming, GPU clocks.
const WARMUP: u32 = 60;
/// Longest wait for the cut-off shading kernels to compile.
const COMPILE: std::time::Duration = std::time::Duration::from_secs(900);

#[derive(Clone, Debug, Serialize)]
pub struct Pass {
    pub name: &'static str,
    pub group: &'static str,
    /// Over all views; a frame without the pass counts as 0.
    pub median_ms: f64,
    pub p95_ms: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub name: &'static str,
    /// What `KERN_SHADE_PROBE` calls it.
    pub probe: u32,
    /// The pass up to and including this step.
    pub up_to_ms: f64,
    /// What this step adds to the one before. Within the noise it can be
    /// below zero: it is not clamped.
    pub ms: f64,
    pub samples: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Shading {
    pub pass: &'static str,
    /// The shader entry point: which kernel this renderer runs here.
    pub kernel: &'static str,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub adapter: String,
    pub size: [u32; 2],
    /// Each view's rendered size (below `size` with an upscaler or a cap).
    pub views: Vec<[u32; 2]>,
    pub frames: usize,
    /// Union of all timed passes in a frame.
    pub gpu_ms: f64,
    pub gpu_p95_ms: f64,
    pub passes: Vec<Pass>,
    pub shading: Vec<Shading>,
    /// Why `shading` is empty, if it is.
    pub shading_note: Option<&'static str>,
}

fn percentile(values: &mut [f64], p: f64) -> f64 {
    if values.is_empty() { return 0.0; }
    values.sort_by(f64::total_cmp);
    let at = (values.len() - 1) as f64 * p;
    let (low, high) = (values[at.floor() as usize], values[at.ceil() as usize]);
    low + (high - low) * at.fract()
}

/// Gathers GPU samples of any renderer into a [`Report`]'s numbers, for a
/// host that draws its frames itself (a headset).
#[derive(Default)]
pub struct Collector {
    frames: Vec<f64>,
    passes: BTreeMap<&'static str, Vec<f64>>,
    steps: BTreeMap<StageId, Vec<f64>>,
}

impl Collector {
    pub fn add(&mut self, sample: &GpuProfileSample) {
        if let Some((id, ms)) = sample.stage {
            self.steps.entry(id).or_default().push(ms);
            // The pass itself ran on caches the step had just warmed.
            return;
        }
        self.frames.push(sample.covered_union_ms);
        for &(name, ms) in &sample.gpu_ms { self.passes.entry(name).or_default().push(ms); }
    }

    /// Passes, dearest first.
    pub fn passes(&self) -> Vec<Pass> {
        let mut passes: Vec<Pass> = self.passes.iter().map(|(&name, values)| {
            let mut values = values.clone();
            values.resize(self.frames.len().max(values.len()), 0.0);
            Pass { name, group: pass_group(name), median_ms: percentile(&mut values, 0.5), p95_ms: percentile(&mut values, 0.95) }
        }).collect();
        passes.sort_by(|a, b| b.median_ms.total_cmp(&a.median_ms).then(b.p95_ms.total_cmp(&a.p95_ms)));
        passes
    }

    /// The steps of every measured shading pass, the dearest pass first.
    pub fn shading(&self) -> Vec<Shading> {
        let mut all: Vec<Shading> = Vec::new();
        // Ordered by pass, kernel, step.
        for (id, values) in &self.steps {
            if all.last().is_none_or(|s| (s.pass, s.kernel) != (id.pass, id.entry)) {
                all.push(Shading { pass: id.pass, kernel: id.entry, steps: Vec::new() });
            }
            let steps = &mut all.last_mut().unwrap().steps;
            let up_to_ms = percentile(&mut values.clone(), 0.5);
            let before = steps.last().map_or(0.0, |s: &Step| s.up_to_ms);
            steps.push(Step { name: id.name(), probe: id.probe(), up_to_ms, ms: up_to_ms - before, samples: values.len() });
        }
        all.sort_by(|a, b| b.whole_ms().total_cmp(&a.whole_ms()));
        all
    }
}

impl Shading {
    fn whole_ms(&self) -> f64 { self.steps.last().map_or(0.0, |s| s.up_to_ms) }
}

/// Measure the scene `game` is in now, with `rounds` samples of every
/// shading step and at least as many plain frames.
pub fn measure(headless: &mut Headless, game: &mut dyn Game, rounds: u32) -> Result<Report, String> {
    let result = measure_on(headless, game, rounds.max(1));
    if let Some(renderer) = headless.renderer() { renderer.set_shade_stages(0); }
    result
}

fn measure_on(headless: &mut Headless, game: &mut dyn Game, rounds: u32) -> Result<Report, String> {
    let mut state;
    let started = std::time::Instant::now();
    let mut said = std::time::Instant::now();
    // Frame ids of this run, apart from the renderer's own numbering.
    let base = 1u64 << 40;
    let mut id = base;
    let mut frame = |headless: &mut Headless, collector: Option<&mut Collector>, from: u64| -> Result<StageState, String> {
        if let Some(r) = headless.renderer() { r.set_gpu_profile_frame_id(id); }
        id += 1;
        headless.render_at(game, 1.0)?;
        headless.gpu.wait();
        // The game may have put another renderer in: these are cheap to repeat.
        let renderer = headless.renderer().ok_or("the game drew without a scene")?;
        renderer.set_async_gpu_profiling(headless.gpu, true)?;
        renderer.set_shade_stages(EVERY);
        let samples = renderer.drain_gpu_profiles(headless.gpu).samples;
        if let Some(c) = collector { for s in samples.iter().filter(|s| s.frame_id >= from && s.frame_id < u64::MAX) { c.add(s); } }
        Ok(renderer.shade_stage_state())
    };
    let mut drawn = 0u32;
    // The kernels for a scene without local lights come in from a thread of
    // their own. If the picture changes to them (or to lights) while
    // measuring, the steps are of another kernel: start again.
    for _ in 0..5 {
        let mut warm = 0;
        let steps = loop {
            state = frame(headless, None, u64::MAX)?;
            warm += 1;
            drawn += 1;
            match state {
                StageState::Compiling(done, all) => {
                    if started.elapsed() > COMPILE { return Err(format!("the shading steps did not compile in {} s ({done} of {all})", COMPILE.as_secs())); }
                    if said.elapsed().as_secs() >= 5 { eprintln!("compiling shading steps: {done} of {all}"); said = std::time::Instant::now(); }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                // Off: the state is known from the first frame after switching on.
                StageState::Off if warm < WARMUP => {}
                StageState::Off | StageState::Unsupported if warm >= WARMUP.min(rounds) => break 0,
                StageState::Ready(n) if warm >= WARMUP.min(rounds) => break n,
                _ => {}
            }
        };
        let mut collector = Collector::default();
        // A first round that does not count: a driver may finish a pipeline
        // only when it first runs.
        let unmeasured = steps * EVERY;
        let from = base + u64::from(drawn + unmeasured);
        let total = if steps > 0 { rounds * steps * EVERY + unmeasured } else { rounds };
        let mut changed = false;
        for _ in 0..total {
            state = frame(headless, Some(&mut collector), from)?;
            drawn += 1;
            if steps > 0 && state != StageState::Ready(steps) { changed = true; break; }
        }
        if changed { continue; }
        if collector.frames.is_empty() { return Err("this GPU returned no pass times".into()); }
        let renderer = headless.renderer().ok_or("the game drew without a scene")?;
        return Ok(Report {
            adapter: headless.gpu.info.name.clone(), size: headless.size,
            views: renderer.upscale_status().views.iter().map(|v| v.input).collect(),
            frames: collector.frames.len(),
            gpu_ms: percentile(&mut collector.frames.clone(), 0.5), gpu_p95_ms: percentile(&mut collector.frames.clone(), 0.95),
            passes: collector.passes(), shading: collector.shading(),
            shading_note: (steps == 0).then_some("this renderer has no shading steps to measure (low tier, portable renderer or KERN_SPLIT_SHADE)"),
        });
    }
    Err("the scene kept changing its lighting kernels while it was measured".into())
}

impl Report {
    /// The report as text, for a terminal.
    pub fn table(&self) -> String {
        let mut t = String::new();
        let views = self.views.iter().map(|v| format!("{}x{}", v[0], v[1])).collect::<Vec<_>>().join(", ");
        let _ = writeln!(t, "{}, {}x{}, rendered at {views}, {} plain frames", self.adapter, self.size[0], self.size[1], self.frames);
        let _ = writeln!(t, "GPU {:.2} ms a frame (median; p95 {:.2})\n", self.gpu_ms, self.gpu_p95_ms);
        let _ = writeln!(t, "{:<34}{:>9}{:>9}", "pass", "ms", "p95");
        for p in self.passes.iter().filter(|p| p.median_ms >= 0.01) { let _ = writeln!(t, "{:<34}{:>9.2}{:>9.2}", p.name, p.median_ms, p.p95_ms); }
        for s in &self.shading {
            let whole = s.whole_ms();
            let _ = writeln!(t, "\n{:<34}{:>9}{:>9}{:>8}", format!("inside {}", s.pass), "ms", "up to", "share");
            for step in &s.steps {
                let share = if whole > 0.0 { step.ms / whole * 100.0 } else { 0.0 };
                let _ = writeln!(t, "  {:<32}{:>9.2}{:>9.2}{:>7.0}%", step.name, step.ms, step.up_to_ms, share);
            }
        }
        if let Some(note) = self.shading_note { let _ = writeln!(t, "\n{note}"); }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(gpu_ms: Vec<(&'static str, f64)>, stage: Option<(StageId, f64)>) -> GpuProfileSample {
        let sum = gpu_ms.iter().map(|p| p.1).sum();
        GpuProfileSample { frame_id: 0, render_sequence: 0, gpu_ms, instrumented_gpu_ms: sum, covered_interval_ms: sum, covered_union_ms: sum,
            intervals: Vec::new(), output_size: [64, 64], views: 1, stage }
    }

    #[test]
    fn steps_are_differences_in_the_kernels_order_and_frames_with_a_step_time_no_pass() {
        let mut c = Collector::default();
        let ids: Vec<StageId> = StageId::all("shade surface", "shade_full_surface").collect();
        // Samples arrive in any order; medians 0.5, 0.75, 2.0.
        for (id, ms) in [(2, 2.0), (0, 0.5), (1, 0.75), (2, 9.0), (0, 0.5), (1, 0.75), (2, 1.0)] {
            c.add(&sample(vec![("shade surface", 77.0)], Some((ids[id], ms))));
        }
        for ms in [2.0, 2.0, 2.5] { c.add(&sample(vec![("shade surface", ms), ("raster", 1.0)], None)); }
        c.add(&sample(vec![("raster", 1.0)], None));
        let shading = c.shading();
        assert_eq!(shading.len(), 1);
        assert_eq!(shading[0].steps.iter().map(|s| s.ms).collect::<Vec<_>>(), [0.5, 0.25, 1.25]);
        assert_eq!(shading[0].steps[2].samples, 3);
        let passes = c.passes();
        // Four plain frames, one without the pass: 0, 2, 2, 2.5.
        assert_eq!((passes[0].name, passes[0].median_ms), ("shade surface", 2.0));
        assert!((passes[0].p95_ms - 2.425).abs() < 1e-9);
        assert_eq!(passes[1].name, "raster");
    }
}
