//! What each step of a shading pass costs, measured beside the running
//! picture.
//!
//! A pass timestamp says that `shade` takes 2.5 ms, not whether that is
//! textures, sun shadows, reflections or fog. Every shade kernel can stop
//! after a step (`SHADE_PROBE` in shade.wgsl). While this is on, a frame in
//! every N runs one such cut-off kernel right before the pass it was cut
//! from, on the same bindings and pixels, with timestamps of its own. The
//! real pass then writes every pixel the short one touched, so the picture
//! does not change. The next measured frame takes the next step; the
//! difference between a step and the one before it is what that step costs.
//!
//! The kernels compile on threads while frames go on. Off, there is nothing:
//! no pipelines, no dispatch. [`crate::Renderer::set_shade_stages`] turns it
//! on; the times arrive in [`crate::gpu_profile::GpuProfileSample::stage`]
//! and are left out of the picture's own totals.
use std::sync::{Arc, Mutex, OnceLock, atomic::{AtomicU32, Ordering}};

/// The timestamp name of the extra passes.
pub(crate) const PASS: &str = "shade step";

/// (SHADE_PROBE, what this step adds to the one before).
type Step = (u32, &'static str);

const READS: Step = (1, "visibility and depth reads");
const TRIANGLE: Step = (2, "triangle and normal");
const LIGHT: [Step; 5] = [(9, "ambient and irradiance"), (10, "reflections and sun"), (5, "skin, coat, local lights"),
    (13, "emission, styling, glow"), (0, "fog")];

const FULL: &[Step] = &[READS, TRIANGLE, (3, "material and textures"), (4, "sun shadow"), (6, "sky visibility"),
    (7, "screen-space AO and contact"), (8, "sun bounce, reflected sky"), LIGHT[0], LIGHT[1], LIGHT[2], LIGHT[3], LIGHT[4]];
const SURFACE: &[Step] = &[READS, TRIANGLE, (0, "material and textures")];
const TERMS: &[Step] = &[READS, TRIANGLE, (4, "sun shadow"), (6, "sky visibility"), (0, "screen-space AO and contact")];
const LIGHT_TERMS: &[Step] = &[READS, TRIANGLE, (7, "stored surface and shadow"), (8, "sun bounce, reflected sky"),
    LIGHT[0], LIGHT[1], LIGHT[2], LIGHT[3], LIGHT[4]];
const LIGHT_ONLY: &[Step] = &[READS, TRIANGLE, (4, "stored surface, sun shadow"), (6, "sky visibility"), (7, "screen-space AO and contact"),
    (8, "sun bounce, reflected sky"), LIGHT[0], LIGHT[1], LIGHT[2], LIGHT[3], LIGHT[4]];
const COMPACT: &[Step] = &[READS, TRIANGLE, (8, "material and game surface"), (3, "sun shadow"), (9, "albedo texture"),
    (4, "ambient, GI and sun"), (5, "local lights"), (6, "emission and styling"), (0, "flash, glow and fog")];
const SIMPLE: &[Step] = &[READS, TRIANGLE, (9, "albedo texture"), (4, "ambient, GI and sun"), (5, "local lights"),
    (6, "emission and styling"), (0, "flash, glow and fog")];

/// The steps of a kernel by its entry point, in the order it runs them.
fn steps(entry: &str) -> &'static [Step] {
    match entry {
        "shade" => FULL,
        "shade_full_surface" | "shade_full_terrain_surface" | "shade_full_game_surface" => SURFACE,
        "shade_full_terms" | "shade_full_terms_ao" => TERMS,
        "shade_full_light_terms" => LIGHT_TERMS,
        "shade_full_light" => LIGHT_ONLY,
        "shade_compact" => COMPACT,
        "shade_simple" => SIMPLE,
        _ => &[],
    }
}

/// One step of one shading pass. Its time is that of the kernel up to and
/// including it: subtract the previous [`Self::index`] of the same pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StageId {
    /// The pass as the GPU timings name it.
    pub pass: &'static str,
    /// Its kernel's entry point: the same pass name can be another kernel
    /// (the full split's light, the compact shade).
    pub entry: &'static str,
    pub index: usize,
}

impl StageId {
    /// The steps of the kernel `entry` that runs as `pass`.
    pub fn all(pass: &'static str, entry: &'static str) -> impl Iterator<Item = StageId> {
        (0..steps(entry).len()).map(move |index| StageId { pass, entry, index })
    }
    /// What it adds to the step before it.
    pub fn name(&self) -> &'static str { steps(self.entry)[self.index].1 }
    /// `KERN_SHADE_PROBE`'s number for it.
    pub fn probe(&self) -> u32 { steps(self.entry)[self.index].0 }
    /// The last step: the whole pass.
    pub fn is_whole(&self) -> bool { self.index + 1 == steps(self.entry).len() }
}

/// Whether steps are being measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StageState {
    #[default]
    Off,
    /// This renderer's lighting has no steps: the low tier and the portable
    /// renderer light in their raster pass, `KERN_SPLIT_SHADE` is not
    /// covered, and a browser has no thread to compile on.
    Unsupported,
    /// The cut-off kernels are being made: (done, all).
    Compiling(u32, u32),
    /// This many steps take turns.
    Ready(u32),
}

/// What one pass's kernels are made from.
pub(crate) struct Recipe {
    pub pass: &'static str,
    pub entry: &'static str,
    pub layout: wgpu::PipelineLayout,
    /// The shader text its module is made from.
    pub text: Arc<str>,
    /// As the real kernel's, cut to what the entry reads, without SHADE_PROBE.
    pub constants: Vec<(&'static str, f64)>,
}

/// The kernels of one way to light a frame.
pub(crate) struct Kernels {
    all: Vec<OnceLock<(StageId, wgpu::ComputePipeline)>>,
    done: AtomicU32,
}

impl Kernels {
    fn state(&self) -> StageState {
        let (done, all) = (self.done.load(Ordering::Acquire), self.all.len() as u32);
        if all == 0 { StageState::Unsupported } else if done < all { StageState::Compiling(done, all) } else { StageState::Ready(all) }
    }

    #[cfg(target_arch = "wasm32")]
    fn start(_: &crate::Gpu, _: Vec<Recipe>) -> Arc<Self> { Arc::new(Self { all: Vec::new(), done: AtomicU32::new(0) }) }

    #[cfg(not(target_arch = "wasm32"))]
    fn start(gpu: &crate::Gpu, recipes: Vec<Recipe>) -> Arc<Self> {
        let jobs: Vec<(usize, StageId)> = recipes.iter().enumerate()
            .flat_map(|(r, recipe)| StageId::all(recipe.pass, recipe.entry).map(move |id| (r, id))).collect();
        let kernels = Arc::new(Self { all: jobs.iter().map(|_| OnceLock::new()).collect(), done: AtomicU32::new(0) });
        let shared = Arc::new((recipes, jobs, AtomicU32::new(0), Mutex::new(Vec::<(Arc<str>, wgpu::ShaderModule)>::new())));
        // Leave cores to the game.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4);
        for _ in 0..threads {
            let (gpu, kernels, shared) = (gpu.clone(), Arc::downgrade(&kernels), shared.clone());
            let _ = std::thread::Builder::new().name("shade steps".into()).spawn(move || {
                let (recipes, jobs, next, modules) = &*shared;
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed) as usize;
                    let Some(&(recipe, id)) = jobs.get(at) else { return };
                    // Switched off or replaced meanwhile: nobody waits for them.
                    if kernels.strong_count() == 0 { return; }
                    let recipe = &recipes[recipe];
                    let module = {
                        let mut modules = modules.lock().unwrap();
                        match modules.iter().find(|(text, _)| *text == recipe.text) {
                            Some((_, module)) => module.clone(),
                            None => {
                                let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor {
                                    label: Some("shade steps"), source: wgpu::ShaderSource::Wgsl(recipe.text.as_ref().into()) });
                                modules.push((recipe.text.clone(), module.clone()));
                                module
                            }
                        }
                    };
                    // By name the last value wins, so this also beats KERN_SHADE_PROBE.
                    let constants: Vec<(&str, f64)> = recipe.constants.iter().copied().filter(|c| c.0 != "SHADE_PROBE")
                        .chain([("SHADE_PROBE", f64::from(id.probe()))]).collect();
                    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(PASS), layout: Some(&recipe.layout), module: &module, entry_point: Some(recipe.entry),
                        compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() }, cache: gpu.pipeline_cache(),
                    });
                    let Some(kernels) = kernels.upgrade() else { return };
                    let _ = kernels.all[at].set((id, pipeline));
                    kernels.done.fetch_add(1, Ordering::Release);
                }
            });
        }
        kernels
    }
}

/// The step a frame measures.
pub(crate) struct Turn { kernels: Arc<Kernels>, at: usize }

impl Turn {
    pub fn id(&self) -> StageId { self.kernels.all[self.at].get().expect("a turn is given once all are made").0 }
    pub fn pipeline(&self) -> &wgpu::ComputePipeline { &self.kernels.all[self.at].get().expect("a turn is given once all are made").1 }
}

#[derive(Default)]
struct Inner {
    every: u32,
    frame: u32,
    turn: usize,
    /// By [`Way`]; made when a frame first lights that way.
    kernels: [Option<Arc<Kernels>>; 4],
    state: StageState,
}

/// How a frame is lit: with the full split's kernels or one, and with or
/// without local lights. Each has kernels of its own.
#[derive(Clone, Copy)]
pub(crate) struct Way { pub split: bool, pub lights: bool }

#[derive(Default)]
pub(crate) struct ShadeStages(Mutex<Inner>);

impl ShadeStages {
    /// Measure one step in one of every `every` frames; 0 stops and drops
    /// the kernels.
    pub fn set(&self, every: u32) {
        let mut inner = self.0.lock().unwrap();
        if inner.every == every { return; }
        if every == 0 { *inner = Inner::default(); } else { inner.every = every; }
    }

    /// The shaders changed: make the kernels again when next asked for.
    pub fn forget(&self) {
        let mut inner = self.0.lock().unwrap();
        *inner = Inner { every: inner.every, ..Default::default() };
    }

    pub fn state(&self) -> StageState { self.0.lock().unwrap().state }

    /// The step this frame measures, if any. Call once per frame.
    pub fn turn(&self, gpu: &crate::Gpu, way: Way, recipes: impl FnOnce() -> Vec<Recipe>) -> Option<Turn> {
        let mut inner = self.0.lock().unwrap();
        if inner.every == 0 { return None; }
        let kernels = inner.kernels[usize::from(way.split) * 2 + usize::from(way.lights)].get_or_insert_with(|| Kernels::start(gpu, recipes())).clone();
        inner.state = kernels.state();
        if !matches!(inner.state, StageState::Ready(_)) { return None; }
        inner.frame = inner.frame.wrapping_add(1);
        if inner.frame % inner.every != 0 { return None; }
        inner.turn = (inner.turn + 1) % kernels.all.len();
        Some(Turn { at: inner.turn, kernels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kernel ends whole, names each step once and stops only where
    /// shade.wgsl does.
    #[test]
    fn steps_end_with_the_whole_kernel_and_exist_in_the_shader() {
        let wgsl = include_str!("shaders/shade.wgsl");
        for entry in ["shade", "shade_full_surface", "shade_full_terrain_surface", "shade_full_game_surface", "shade_full_terms",
            "shade_full_light_terms", "shade_full_light", "shade_compact", "shade_simple"] {
            assert!(wgsl.contains(&format!("fn {entry}(")), "{entry} is gone from shade.wgsl");
            let ids: Vec<StageId> = StageId::all("shade", entry).collect();
            assert!(ids.last().unwrap().is_whole() && ids.last().unwrap().probe() == 0, "{entry}");
            let mut probes: Vec<u32> = ids.iter().map(|i| i.probe()).collect();
            probes.sort_unstable(); probes.dedup();
            assert_eq!(probes.len(), ids.len(), "{entry} repeats a step");
            for probe in probes.into_iter().filter(|p| *p != 0) { assert!(wgsl.contains(&format!("SHADE_PROBE == {probe}u")), "{entry}: no stop {probe}"); }
        }
    }
}
