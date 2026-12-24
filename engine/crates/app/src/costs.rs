//! What a frame costs the GPU, pass by pass, and inside the shading passes
//! step by step (triangle, material, sun shadow, reflections, fog and so on;
//! [`render::shade_stages`]). `warp costs DIR`, or the `costs` step of any
//! [`crate::script`]. Guide: engine/docs/render-costs.md.
//!
//! In [`measure`] the scene stands still: every frame draws the same moment,
//! so a pass that only runs when something changes (cached sun maps) shows its
//! resting cost. A [`Run`] measures while a game plays on (the MCP tool
//! `render_costs`).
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

/// A measurement in progress, one drawn frame at a time: for a loop that
/// goes on drawing meanwhile (a window, a live server). Before each frame
/// give [`Run::every`] to [`render::Renderer::set_shade_stages`]; hand what
/// the profiler returned to [`Run::step`].
pub struct Run {
    rounds: usize,
    started: std::time::Instant,
    phase: Phase,
    /// Times the kernels changed while measuring. After [`RETRIES`] the
    /// steps are left out.
    changes: u32,
    state: StageState,
}

enum Phase {
    Settle { frames: u32 },
    Measure { steps: u32, skip: u32, frames: u32, collector: Collector },
}

const RETRIES: u32 = 5;
/// Samples come back a few frames late: the ones still on their way when
/// measuring starts do not count.
const LATE: u32 = 8;

impl Run {
    pub fn new(rounds: u32) -> Self {
        Run { rounds: rounds.max(1) as usize, started: std::time::Instant::now(), phase: Phase::Settle { frames: 0 }, changes: 0, state: StageState::Off }
    }

    pub fn every(&self) -> u32 { if self.changes > RETRIES { 0 } else { EVERY } }

    /// What it is doing, for someone waiting.
    pub fn status(&self) -> String {
        match (&self.phase, self.state) {
            (Phase::Settle { .. }, StageState::Compiling(done, all)) => format!("compiling shading steps: {done} of {all}"),
            (Phase::Settle { .. }, _) => "letting the picture settle".into(),
            (Phase::Measure { steps, collector, .. }, _) => {
                let samples: usize = collector.steps.values().map(Vec::len).sum();
                format!("measuring: {samples} of {} step samples", self.rounds * *steps as usize)
            }
        }
    }

    /// After a frame of `size`: the report once there is enough.
    pub fn step(&mut self, gpu: &render::Gpu, renderer: &render::Renderer, size: [u32; 2], samples: &[GpuProfileSample]) -> Option<Result<Report, String>> {
        self.state = if self.every() == 0 { StageState::Off } else { renderer.shade_stage_state() };
        let (collector, steps) = match self.advance(self.state, samples)? { Ok(done) => done, Err(e) => return Some(Err(e)) };
        Some(Ok(Report {
            adapter: gpu.info.name.clone(), size,
            views: renderer.upscale_status().views.iter().map(|v| v.input).collect(),
            frames: collector.frames.len(),
            gpu_ms: percentile(&mut collector.frames.clone(), 0.5), gpu_p95_ms: percentile(&mut collector.frames.clone(), 0.95),
            passes: collector.passes(), shading: collector.shading(),
            shading_note: match (steps, self.every()) {
                (_, 0) => Some("no shading steps: the scene kept changing its lighting kernels while it was measured"),
                (0, _) => Some("this renderer has no shading steps to measure (low tier, portable renderer or KERN_SPLIT_SHADE)"),
                _ => None,
            },
        }))
    }

    fn advance(&mut self, state: StageState, samples: &[GpuProfileSample]) -> Option<Result<(Collector, u32), String>> {
        let given_up = self.every() == 0;
        let warm = WARMUP.min(self.rounds as u32);
        match &mut self.phase {
            Phase::Settle { frames } => {
                *frames += 1;
                let steps = match state {
                    StageState::Compiling(done, all) => {
                        if self.started.elapsed() > COMPILE { return Some(Err(format!("the shading steps did not compile in {} s ({done} of {all})", COMPILE.as_secs()))); }
                        return None;
                    }
                    // Off: the state is known from the first frame after switching on.
                    StageState::Off if !given_up && *frames < WARMUP => return None,
                    _ if *frames < warm => return None,
                    StageState::Off | StageState::Unsupported => 0,
                    StageState::Ready(n) => n,
                };
                // The first round does not count either: a driver may finish
                // a pipeline only when it first runs.
                self.phase = Phase::Measure { steps, skip: steps * EVERY + LATE, frames: 0, collector: Collector::default() };
                None
            }
            Phase::Measure { steps, skip, frames, collector } => {
                // The kernels for a scene without local lights come in from a
                // thread of their own. If the picture changes to them (or to
                // lights) while measuring, the steps are of another kernel.
                if *steps > 0 && state != StageState::Ready(*steps) {
                    self.changes += 1;
                    self.phase = Phase::Settle { frames: 0 };
                    return None;
                }
                *frames += 1;
                for sample in samples {
                    if *skip > 0 { *skip -= 1; } else { collector.add(sample); }
                }
                let rounds = self.rounds;
                let enough = collector.frames.len() >= rounds && collector.steps.len() >= *steps as usize && collector.steps.values().all(|v| v.len() >= rounds);
                // A pass can leave the picture, and a busy ring drops samples.
                let late = *frames as usize > 3 * rounds * (*steps * EVERY).max(1) as usize + 240;
                if !enough && !late { return None; }
                if collector.frames.is_empty() { return Some(Err("this GPU returned no pass times".into())); }
                Some(Ok((std::mem::take(collector), *steps)))
            }
        }
    }
}

/// Measure the scene `game` is in now, with `rounds` samples of every
/// shading step and at least as many plain frames.
pub fn measure(headless: &mut Headless, game: &mut dyn Game, rounds: u32) -> Result<Report, String> {
    let mut run = Run::new(rounds);
    let mut said = std::time::Instant::now();
    let result = loop {
        match frame(headless, game, &mut run) {
            Ok(None) => {}
            Ok(Some(report)) => break Ok(report),
            Err(e) => break Err(e),
        }
        if let StageState::Compiling(..) = run.state {
            if said.elapsed().as_secs() >= 5 { eprintln!("{}", run.status()); said = std::time::Instant::now(); }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    if let Some(renderer) = headless.renderer() { renderer.set_shade_stages(0); }
    result
}

/// One headless frame of `run`.
pub(crate) fn frame(headless: &mut Headless, game: &mut dyn Game, run: &mut Run) -> Result<Option<Report>, String> {
    headless.render_at(game, 1.0)?;
    headless.gpu.wait();
    // The game may have put another renderer in: these are cheap to repeat.
    let renderer = headless.renderer().ok_or("the game drew without a scene")?;
    renderer.set_async_gpu_profiling(headless.gpu, true)?;
    renderer.set_shade_stages(run.every());
    let samples = renderer.drain_gpu_profiles(headless.gpu).samples;
    run.step(headless.gpu, renderer, headless.size, &samples).transpose()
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

    #[test]
    fn a_run_waits_for_kernels_starts_over_when_they_change_and_ends() {
        let ids: Vec<StageId> = StageId::all("shade surface", "shade_full_surface").take(2).collect();
        let plain = || sample(vec![("shade surface", 2.0)], None);
        let step = |i: usize| sample(vec![("shade surface", 2.0)], Some((ids[i % 2], 1.0)));
        let mut run = Run::new(3);
        assert!(run.advance(StageState::Off, &[]).is_none());
        for _ in 0..200 { assert!(run.advance(StageState::Compiling(1, 2), &[plain()]).is_none()); }
        let ready = StageState::Ready(2);
        assert!(run.advance(ready, &[]).is_none());
        for i in 0..5 { assert!(run.advance(ready, &[plain(), step(i)]).is_none()); }
        // Other kernels: what was measured so far is dropped.
        assert!(run.advance(StageState::Compiling(0, 2), &[]).is_none());
        let mut fed = 0;
        let (collector, steps) = loop {
            fed += 1;
            assert!(fed < 100);
            if let Some(done) = run.advance(ready, &[plain(), step(fed)]) { break done.unwrap(); }
        };
        assert_eq!(steps, 2);
        assert!(collector.steps.values().all(|v| v.len() >= 3) && collector.frames.len() >= 3);

        // Never the same kernels for long: the passes alone.
        let mut run = Run::new(3);
        for _ in 0..200 {
            let _ = run.advance(ready, &[plain()]);
            if run.every() == 0 { break; }
            let _ = run.advance(StageState::Ready(1), &[plain()]);
        }
        assert_eq!(run.every(), 0);
        let done = (0..200).find_map(|_| run.advance(StageState::Off, &[plain()])).unwrap().unwrap();
        assert!(done.1 == 0 && done.0.steps.is_empty());

        // A GPU without timestamps ends with an error, not never.
        let mut run = Run::new(1);
        assert!((0..2000).find_map(|_| run.advance(StageState::Unsupported, &[])).unwrap().is_err());
    }
}
