//! The frame: per view, cull clusters on the GPU, raster the survivors
//! into a visibility buffer, shade every pixel once in HDR, tonemap. The
//! sun's shadow map is a view of its own through the same cluster path.

mod camera;
pub(crate) use camera::ViewMatrices;
#[cfg(test)]
use camera::camera_view;
use crate::Gpu;
use crate::scene::{Scene, SkyBackdrop};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use std::f32::consts::PI;
use wgpu::util::DeviceExt;

#[path = "resource_cache.rs"]
pub(crate) mod resource_cache;
pub use resource_cache::CacheStats as ResourceCacheStats;

/// The compact shade pass as two kernels (KERN_SPLIT_SHADE, shade.wgsl
/// shade_compact_surface and shade_compact_light) with the surface words
/// between them in an Rgba32Uint target.
struct SplitShade {
    surface: wgpu::ComputePipeline,
    light: wgpu::ComputePipeline,
    write_layout: wgpu::BindGroupLayout,
    read_layout: wgpu::BindGroupLayout,
    /// KERN_SPLIT_SHADE=2: the light half as an ambient kernel (sky, GI,
    /// sun into an Rgba16Float target) and a lamps kernel, with their layouts.
    ambient: Option<(wgpu::ComputePipeline, wgpu::ComputePipeline, wgpu::BindGroupLayout, wgpu::BindGroupLayout)>,
}

/// The full shade pass as two kernels (KERN_SPLIT_FULL_SHADE, shade.wgsl
/// shade_full_surface and shade_full_light): the material into
/// `split_target` and the `split_emit` buffer, then the light from them.
struct SplitFullShade {
    surface: wgpu::ComputePipeline,
    /// The terrain's surface, in scenes that have it (KERN_SPLIT_CLASSES).
    terrain_surface: Option<wgpu::ComputePipeline>,
    /// The game's own materials over it (KERN_SPLIT_GAME_SURFACE).
    game_surface: Option<wgpu::ComputePipeline>,
    light: wgpu::ComputePipeline,
    write_layout: wgpu::BindGroupLayout,
    read_layout: wgpu::BindGroupLayout,
    /// KERN_SPLIT_FULL_SHADE=2: sun shadow and contact/SSAO in a pass of
    /// their own (`shade_full_terms`) between surface and light.
    terms: Option<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
    /// The pipeline layouts of the surface, light and terms kernels, kept
    /// to remake them (`reload_shaders`) and to make their variants
    /// without local lights ([`UnlitShade::Split`]).
    surface_pl: wgpu::PipelineLayout,
    light_pl: wgpu::PipelineLayout,
    terms_pl: Option<wgpu::PipelineLayout>,
    /// KERN_HALF_AO: ambient occlusion at half resolution before the terms.
    half_ao: Option<HalfAo>,
    /// The constants its kernels are made with: the shade constants for
    /// terrain and the rest together (no `SHADE_CLASS`).
    constants: Vec<(&'static str, f64)>,
}

struct HalfAo { pipeline: wgpu::ComputePipeline, layout: wgpu::BindGroupLayout, pl: wgpu::PipelineLayout }

/// A kernel of the full split: (label, entry point).
type SplitKernel = (&'static str, &'static str);
const SPLIT_SURFACE: SplitKernel = ("shade surface", "shade_full_surface");
const SPLIT_TERRAIN_SURFACE: SplitKernel = ("shade terrain surface", "shade_full_terrain_surface");
const SPLIT_GAME_SURFACE: SplitKernel = ("shade game surface", "shade_full_game_surface");
const SPLIT_TERMS: SplitKernel = ("shade terms", "shade_full_terms");
/// KERN_HALF_AO: the terms with ambient occlusion from [`SPLIT_HALF_AO`].
const SPLIT_TERMS_AO: SplitKernel = ("shade terms", "shade_full_terms_ao");
const SPLIT_HALF_AO: SplitKernel = ("shade ao", "shade_half_ao");
const SPLIT_LIGHT_TERMS: SplitKernel = ("shade", "shade_full_light_terms");
const SPLIT_LIGHT: SplitKernel = ("shade", "shade_full_light");

impl SplitFullShade {
    /// The light kernel this split runs (with or without a terms pass).
    fn light_kernel(&self) -> SplitKernel { if self.terms.is_some() { SPLIT_LIGHT_TERMS } else { SPLIT_LIGHT } }
    fn terms_kernel(&self) -> SplitKernel { if self.half_ao.is_some() { SPLIT_TERMS_AO } else { SPLIT_TERMS } }
}

/// Gives each [`Renderer`] its id.
static NEXT_RENDERER_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The opaque lighting a reload makes: the one-kernel shade (if it was
/// made), the full split's kernels, classify, the RSM gather and filters,
/// and fog injection.
type ShadeBuilt = (Option<wgpu::ComputePipeline>, Option<SplitBuilt>,
    wgpu::ComputePipeline, Option<crate::rsm::Pipelines>, Option<wgpu::ComputePipeline>);

/// The kernels of a [`SplitFullShade`], made again.
struct SplitBuilt {
    surface: wgpu::ComputePipeline,
    terrain_surface: Option<wgpu::ComputePipeline>,
    game_surface: Option<wgpu::ComputePipeline>,
    light: wgpu::ComputePipeline,
    terms: Option<wgpu::ComputePipeline>,
    half_ao: Option<wgpu::ComputePipeline>,
}

/// What a [`SplitBuilt`] is made from.
struct SplitJob {
    surface_pl: wgpu::PipelineLayout,
    light_pl: wgpu::PipelineLayout,
    terms_pl: Option<wgpu::PipelineLayout>,
    half_ao_pl: Option<wgpu::PipelineLayout>,
    terms_kernel: SplitKernel,
    light_kernel: SplitKernel,
    terrain: bool,
    constants: Vec<(&'static str, f64)>,
}

/// Everything [`ShadeBuilt`] is made from, owned, so a thread can make it
/// while the renderer keeps drawing.
struct ShadeJob {
    gpu: Gpu,
    layout: wgpu::PipelineLayout,
    /// The one-kernel shade's entry, when the renderer made it.
    entry: Option<&'static str>,
    split: Option<SplitJob>,
    rsm: bool,
    fog: Option<wgpu::PipelineLayout>,
    /// The constants the renderer was made with (scene features or their
    /// profile, lights, sky tiles, voxels, switches).
    constants: Vec<(&'static str, f64)>,
    text: String,
    game_free: crate::shaders::GameFree,
}

impl ShadeJob {
    fn build(&self) -> Result<ShadeBuilt, String> {
        let (gpu, game_free, constants) = (&self.gpu, &self.game_free, &self.constants);
        crate::shaders::checked(gpu, || {
            let game_module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some("shade"), source: wgpu::ShaderSource::Wgsl(self.text.as_str().into()) });
            let free_module = game_free.text.as_deref().map(|text| crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some("shade game-free"), source: wgpu::ShaderSource::Wgsl(text.into()) }));
            let module_for = |entry: &str| match &free_module { Some(free) if game_free.wants(entry) => free, _ => &game_module };
            let make = |entry: &str| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&self.layout),
                module: module_for(entry),
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {constants:&game_free.constants(entry, constants),..Default::default()},
                cache: gpu.pipeline_cache(),
            });
            // The full split's kernels from the layouts and constants they
            // were made with: with the split on, they are what frames run.
            // The one-kernel shade only if it was made (else on first use,
            // from the new text).
            let split = self.split.as_ref().map(|job| {
                let kernel = |layout: &wgpu::PipelineLayout, kernel: SplitKernel|
                    split_full_kernel(&gpu.device, gpu.pipeline_cache(), layout, module_for(kernel.1), game_free, kernel, &job.constants);
                SplitBuilt {
                    surface: kernel(&job.surface_pl, SPLIT_SURFACE),
                    terrain_surface: job.terrain.then(|| kernel(&job.surface_pl, SPLIT_TERRAIN_SURFACE)),
                    game_surface: game_free.game_surface().then(|| kernel(&job.surface_pl, SPLIT_GAME_SURFACE)),
                    light: kernel(&job.light_pl, job.light_kernel),
                    terms: job.terms_pl.as_ref().map(|layout| kernel(layout, job.terms_kernel)),
                    half_ao: job.half_ao_pl.as_ref().map(|layout| kernel(layout, SPLIT_HALF_AO)),
                }
            });
            (self.entry.map(make), split, make("classify"),
                self.rsm.then(|| crate::rsm::Pipelines { gather: make("rsm_gather"), filters: [make("rsm_filter1"), make("rsm_filter2"), make("rsm_filter4")] }),
                self.fog.as_ref().map(|layout| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("fog_inject"), layout: Some(layout), module: module_for("fog_inject"), entry_point: Some("fog_inject"),
                    compilation_options: wgpu::PipelineCompilationOptions {constants:&game_free.constants("fog_inject", constants),..Default::default()}, cache: gpu.pipeline_cache() })))
        }).map_err(|e| format!("opaque reload: {e}"))
    }
}

/// A shader reload compiling on its own thread
/// ([`Renderer::begin_shader_reload`]); the renderer keeps drawing with its
/// current pipelines until [`Renderer::finish_shader_reload`].
#[cfg(not(target_arch = "wasm32"))]
pub struct ShaderReload {
    job: std::thread::JoinHandle<Result<ShadeBuilt, String>>,
    renderer: u64,
    generation: u64,
    sources: crate::shaders::LightingSources,
    game_free: crate::shaders::GameFree,
}

/// A browser compiles on its page's thread: it never begins one.
#[cfg(target_arch = "wasm32")]
pub struct ShaderReload { _never: std::convert::Infallible }

impl ShaderReload {
    /// The thread is done: committing it now does not wait.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_ready(&self) -> bool { self.job.is_finished() }
    #[cfg(target_arch = "wasm32")]
    pub fn is_ready(&self) -> bool { match self._never {} }
}

/// A shade-module kernel from `module` with `constants` (the shade
/// constants before the per-entry cut), cut to what `entry` reads
/// ([`crate::shaders::GameFree::constants`]).
#[allow(clippy::too_many_arguments)]
fn shade_kernel(device: &wgpu::Device, cache: Option<&wgpu::PipelineCache>, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule,
        game_free: &crate::shaders::GameFree, label: &str, entry: &str, constants: &[(&str, f64)]) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label), layout: Some(layout), module, entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions { constants: &game_free.constants(entry, constants), ..Default::default() }, cache,
    })
}

/// One kernel of the full split ([`shade_kernel`]).
fn split_full_kernel(device: &wgpu::Device, cache: Option<&wgpu::PipelineCache>, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule,
        game_free: &crate::shaders::GameFree, (label, entry): SplitKernel, constants: &[(&str, f64)]) -> wgpu::ComputePipeline {
    shade_kernel(device, cache, layout, module, game_free, label, entry, &split_constants_for(entry, constants))
}

/// What KERN_HALF_AO's pass writes for the terms kernel (shade.wgsl half_ao_in).
fn half_ao_target(gpu: &Gpu, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("shade half ao"), size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::R32Uint,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
    let view = tex.create_view(&Default::default());
    (tex, view)
}

/// The split's constants as its kernel `entry` gets them.
fn split_constants_for<'a>(entry: &str, constants: &[(&'a str, f64)]) -> Vec<(&'a str, f64)> {
    let terrain = entry == SPLIT_TERRAIN_SURFACE.1;
    constants.iter().map(|&(k, v)| if terrain && NOT_ON_TERRAIN.contains(&k) { (k, 0.0) } else { (k, v) })
        .chain((entry == SPLIT_GAME_SURFACE.1).then_some(("GAME_PIXELS", 1.0))).collect()
}

/// Scene features no terrain pixel reaches.
const NOT_ON_TERRAIN: [&str; 7] = ["FEATURE_CARS", "FEATURE_FOLIAGE", "FEATURE_PROCEDURAL", "FEATURE_GRASS", "FEATURE_ROAD", "FEATURE_BARK", "FEATURE_TRIPLANAR"];

/// The terrain class's constants (`shade terrain`) from those of the rest.
fn terrain_class(constants: &[(&'static str, f64)]) -> Vec<(&'static str, f64)> {
    constants.iter().map(|&(k, v)| match k {
        k if NOT_ON_TERRAIN.contains(&k) => (k, 0.0), "FEATURE_TERRAIN" => (k, 1.0), "SHADE_CLASS" => (k, 1.0), _ => (k, v) }).collect()
}

/// `constants` for frames without spot or local lights: the local light
/// loop and the clustered lights compiled out (about 0.5 ms of shading at
/// 2296x1440 on an M5 Pro, fewer registers).
fn unlit_constants(constants: &[(&'static str, f64)]) -> Vec<(&'static str, f64)> {
    constants.iter().copied().filter(|c| c.0 != "FEATURE_CLUSTERED_LIGHTS" && c.0 != "FEATURE_LOCAL_LIGHTS")
        .chain([("FEATURE_LOCAL_LIGHTS", 0.0), ("FEATURE_CLUSTERED_LIGHTS", 0.0)]).collect()
}

/// KERN_SPLIT_UNLIT: where the full shade is split, frames without local
/// lights run the split too, with terms and light kernels without local
/// lights, and the unsplit `shade` is made only when asked for. On by
/// default (`=0` turns it off): on an RTX 5070 Ti the unsplit kernel without
/// lights cost more than the split one with them (shade-split-plan.md).
fn split_unlit() -> bool { !crate::switches::SPLIT_UNLIT.off() }

/// Makes the [`UnlitShade`] pipelines: on a thread natively, in place in a
/// browser (no threads there, and its GPU objects are not `Send`).
#[cfg(not(target_arch = "wasm32"))]
type UnlitJob = Box<dyn FnOnce() + Send>;
#[cfg(target_arch = "wasm32")]
type UnlitJob = Box<dyn FnOnce()>;

/// One split kernel without local lights, to make off the frame: its
/// layout, module label and text, and (label, entry).
struct UnlitKernel { layout: wgpu::PipelineLayout, label: &'static str, text: String, kernel: SplitKernel }

/// Override constants as wgpu reads them: by name, the last value wins.
fn constant_map(constants: Vec<(&'static str, f64)>) -> std::collections::BTreeMap<&'static str, u64> {
    constants.into_iter().map(|(k, v)| (k, v.to_bits())).collect()
}

/// The shade pipelines for frames without spot or local lights.
enum UnlitShade {
    /// The unsplit `shade` and `shade terrain` without them.
    Whole(wgpu::ComputePipeline, Option<wgpu::ComputePipeline>),
    /// The full split's terms and light kernels without them
    /// (KERN_SPLIT_UNLIT); the surface kernel serves both. `terms` is
    /// `None` when the split has no terms pass or its terms kernel reads
    /// neither constant (then the lit one serves both).
    Split { terms: Option<wgpu::ComputePipeline>, light: wgpu::ComputePipeline },
}

/// KERN_SPLIT_FULL_SHADE: 0 one kernel, 1 surface + light, 2 (native
/// default) surface + terms + light: on an M5 Pro at 1440p FULL 2 was
/// 2.1 ms faster GPU median and 7.7 ms at p95 (27 November 2026). The
/// browser splits too: smaller kernels compile in parallel, Warp Theft
/// Auto ready 29-43 s after Play instead of 52-76 s in Chromium on an
/// RTX 5070 Ti, every shelf game's picture unchanged (10 December 2026,
/// engine/docs/log/2026-12-10-split-shade-in-chrome.md).
fn split_full_shade_mode() -> u32 {
    let sw = &crate::switches::SPLIT_FULL_SHADE;
    let web = WEB_SPLIT_FULL_SHADE.load(std::sync::atomic::Ordering::Relaxed);
    if sw.off() { 0 } else if sw.on() { 1 } else if sw.is("2") { 2 } else if web <= 2 { web } else { 2 }
}

/// KERN_SPLIT_CLASSES: the full split also in scenes with terrain, grass,
/// tracks, a meadow or cars, the terrain's surface in a kernel of its own.
/// On: in a browser for load time (Sideways waited 19 of its 25 s for one
/// kernel that holds everything, RTX 5070 Ti, 22 December 2026), natively
/// for GPU time too (Donut Patrol, four players in 4K on that card: 1.9 to
/// 2.2 ms less a frame, 24 December 2026). 0: one kernel in those scenes.
fn split_classes() -> bool { !crate::switches::SPLIT_CLASSES.off() }

/// The browser has no environment: `?split_shade=0|1|2` there sets
/// [`split_full_shade_mode`] through this (app::web), to measure whether
/// smaller shade kernels compile faster in parallel (the room's shade took
/// 2.2 s of a 3 s cold compile on an M5 Pro, 28 November 2026).
static WEB_SPLIT_FULL_SHADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
pub fn set_split_full_shade(mode: u32) { WEB_SPLIT_FULL_SHADE.store(mode, std::sync::atomic::Ordering::Relaxed); }

static FORCE_COMPACT_SHADE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Renderers made while this is on use the compact shade (as
/// KERN_COMPACT_SHADE=1). The browser host draws its room with it first:
/// its full shade took DXC 15 s on the release check and Firefox on Windows
/// a minute, the compact one 1.6 s (29 November 2026).
static PIPELINES_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A renderer made while this is on only asks for its pipelines: its
/// texture arrays are one blank layer each and no texture streams. A
/// browser makes such a stand-in to compile a game's pipelines ahead
/// (app::web prewarm) without decoding and uploading its textures on the
/// page's only thread (the room stood still 0.2-0.3 s for them).
pub fn set_pipelines_only(on: bool) { PIPELINES_ONLY.store(on, std::sync::atomic::Ordering::Relaxed); }
pub(crate) fn pipelines_only() -> bool { PIPELINES_ONLY.load(std::sync::atomic::Ordering::Relaxed) }

/// The low tier (forward renderer) for renderers made from now on, as
/// `KERN_FORWARD=auto` would: where the browser has no environment, its
/// shell picks it for the room on GPUs that are not discrete.
static FORCE_FORWARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_force_forward(on: bool) { FORCE_FORWARD.store(on, std::sync::atomic::Ordering::Relaxed); }
/// What [`set_force_forward`] last set.
pub fn force_forward() -> bool { FORCE_FORWARD.load(std::sync::atomic::Ordering::Relaxed) }

/// Whether renderers made from now on draw into direct Rgba8UnormSrgb eye
/// targets (`Renderer::try_render_eye_targets`; the OpenXR swapchains). The
/// low tier then makes only its sRGB pipelines with the renderer; otherwise
/// only those for Rgba8Unorm, which every other output (window, browser
/// canvas, headless capture) copies from. The other format's are made at
/// the first frame into it (`forward::Forward::prepare`).
static DIRECT_EYES_SRGB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_direct_eyes_srgb(on: bool) { DIRECT_EYES_SRGB.store(on, std::sync::atomic::Ordering::Relaxed); }
pub(crate) fn direct_eyes_srgb() -> bool { DIRECT_EYES_SRGB.load(std::sync::atomic::Ordering::Relaxed) }
pub fn set_force_compact_shade(on: bool) { FORCE_COMPACT_SHADE.store(on, std::sync::atomic::Ordering::Relaxed); }

/// A pipeline (or GPU object) only the visibility-buffer path uses. `None`
/// on a renderer of the low tier (`Renderer::minimal_forward`), whose frames
/// return before cull, raster, shade and post are encoded, so nothing there
/// reads it; reading it anyway is a bug and panics instead of drawing.
pub(crate) struct VbOnly<T>(pub(crate) Option<T>);
impl<T> std::ops::Deref for VbOnly<T> {
    type Target = T;
    fn deref(&self) -> &T { self.0.as_ref().expect("a visibility-buffer pipeline used on the low tier") }
}

#[derive(Default)]
struct FrameResources {
    split_target: Option<(wgpu::Texture, wgpu::TextureView)>,
    split_ambient: Option<(wgpu::Texture, wgpu::TextureView)>,
    split_emit: Option<wgpu::Buffer>,
    split_terms: Option<wgpu::Buffer>,
    half_ao: Option<(wgpu::Texture, wgpu::TextureView)>,
    split_bind: resource_cache::BindGroups<4>,
    style_input: Option<(wgpu::Texture, wgpu::TextureView)>,
    style_bind: resource_cache::BindGroups<1>,
    targets: [resource_cache::TextureViews<1>; 3],
    near_shadow_off: resource_cache::TextureViews<1>,
    history: resource_cache::TextureViews<2>,
    result: resource_cache::TextureViews<2>,
    shade: resource_cache::BindGroups<8>,
    taa: resource_cache::BindGroups<2>,
    tone: resource_cache::BindGroups<2>,
    volume: resource_cache::BindGroups<1>,
}
impl FrameResources {
    fn stats(&self) -> ResourceCacheStats {
        let mut stats = ResourceCacheStats::default();
        for target in &self.targets { stats.add(target.stats()); }
        for other in [self.near_shadow_off.stats(), self.history.stats(), self.result.stats(),
            self.style_bind.stats(), self.split_bind.stats(), self.shade.stats(), self.taa.stats(), self.tone.stats(), self.volume.stats()] { stats.add(other); }
        stats
    }
}

#[path = "texture_mips.rs"]
pub(crate) mod texture_mips;

pub const MAX_VISIBLE: u32 = 4 << 20;

/// Upper bound for a shadow pass's visible cluster list. A pooled slot may
/// change mesh after upload, even when it started occupied. Empty owners
/// outside pools (e.g. GPU particles) can also acquire any scene mesh.
pub(crate) fn shadow_capacity(scene: &Scene, owners: Option<&[bool]>) -> u32 {
    let largest = scene.meshes.iter().map(|m| m.cluster_count).max().unwrap_or(1);
    let mut pooled = vec![false; scene.instances.len()];
    for range in scene.dynamic_instances.iter().chain(&scene.tree_wind_ranges) {
        let end = range.end.min(pooled.len());
        if range.start < end {
            pooled[range.start..end].fill(true);
        }
    }
    let mut count = 0u64;
    for (id, instance) in scene.instances.iter().enumerate() {
        if (!pooled[id] && instance.flags & crate::scene::NO_SHADOW != 0)
            || owners.is_some_and(|mask| !mask.get(id).copied().unwrap_or(false))
        {
            continue;
        }
        let clusters = if pooled[id] || instance.cluster_count == 0 {
            largest.max(instance.cluster_count)
        } else {
            instance.cluster_count
        };
        count += u64::from(clusters);
    }
    count.clamp(1, u64::from(MAX_VISIBLE)) as u32
}

/// Albedo array resolution: the Poly Haven sets are 2K.
/// Side of every albedo array layer; `screen::Screen` draws layers at this size.
pub const TEXTURE_SIZE: u32 = if SMALL_TEXTURES { 512 } else { 2048 };
/// Normal map array resolution.
const NORMAL_SIZE: u32 = if SMALL_TEXTURES { 512 } else { 1024 };
/// Headsets (Android without the `phone` feature) keep texture arrays small;
/// a phone host draws the browser's sizes (painted screens stay sharp).
const SMALL_TEXTURES: bool = cfg!(target_os = "android") && !cfg!(feature = "phone");
pub(crate) const SHADOW_SIZE: u32 = if cfg!(target_os = "android") { 2048 } else { 4096 };
const NEAR_SHADOW_SIZE: u32 = if cfg!(target_os = "android") { 1024 } else { 2048 };
/// Half side of the near sun map. 24 m (2.3 cm texels): with the round fade
/// in shade.wgsl, full detail reaches ~11 m and fades out by ~23 m.
const NEAR_SHADOW_EXTENT: f32 = 24.0;
/// The near shadow's cluster LOD error, in multiples of the camera's
/// (KERN_NEAR_SHADOW_LOD, for A/B runs). Its 1.6 cm texels pick full detail:
/// a full spruce assembly casts for ~2.5 ms (low2, 8 trees: 18 ms; 2x: 9.5,
/// 4x: 1.5). But coarser spray cards lose coverage, and the crowns' shadows
/// on the ground thin out visibly already at 2x, so 1 until their LOD keeps it.
/// The finest voxel cell a sun map splats (texel_m only picks the level):
/// at their texels (near 1.6 cm, shared ~4.4 cm) every tree would take its
/// 10 cm level, ~80k cells each. The near map takes 0.5 m cells (the 40 cm
/// level), the shared map, which only shades past it, 1 m. terrain_fly low2,
/// 3 full spruces: near sun splats 2.26 -> 0.63 ms, their raster 2.0 -> 0.44;
/// Sideways' 32k recipe trees, shared map: splats 30 -> 2.4 ms, raster 62 ->
/// 5.5. KERN_SUN_VOXEL_M sets both.
/// 6 November: 0.5 m near cells printed leopard spots (round blobs) on the
/// ground and trunks under a crown; 0.25 m makes them leaf-sized for +0.14 ms
/// (lowland, both maps at 0.25; 0.125 adds another 0.45 ms for little gain).
/// The shared map's 1 m cells drew tree shadows past the near map as metre
/// squares (Joep, playtest 3, 22 m up): 0.5 m.
const NEAR_SUN_VOXEL_M: f32 = 0.25;
const SHARED_SUN_VOXEL_M: f32 = 0.5;
fn sun_voxel_m(texel: f32, cell: f32) -> f32 {
    static CELL: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    CELL.get_or_init(|| crate::switches::SUN_VOXEL_M.parse()).unwrap_or(cell).max(texel)
}
fn near_sun_source() -> bool {
    static SOURCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SOURCE.get_or_init(|| crate::switches::NEAR_SUN_SOURCE.on())
}
/// Sun clipmap levels round each camera (KERN_SUN_LEVELS, 1 to 4): level k
/// covers NEAR_SHADOW_EXTENT * 2^k at the same resolution, so a texel spans
/// about the same share of the screen at every distance (as Unreal's virtual
/// shadow maps do) and mesh and voxel trees take their shadows, their own
/// crowns included, from the same maps. 1 is the single near map.
pub(crate) const NEAR_LEVELS_MAX: usize = 8;
/// Levels of the separate-maps mode; the clipmap mode (sun_clipmap) has
/// CLIPMAP_LEVELS. KERN_SUN_LEVELS overrides either.
const SEPARATE_LEVELS: usize = 4;
/// 24 m to 3072 m half extents from the ground: the last level covers the
/// real trees' reach (terrain_fly draws them to about 2.5 km).
const CLIPMAP_LEVELS: usize = 8;
/// Coarsest first clipmap level (clipmap_base): 24 m * 2^4 = 384 m.
const CLIPMAP_BASE_MAX: usize = 4;
/// First clipmap level for a camera `above` metres over its lighting focus:
/// the nearest ground it sees is about that far, so finer levels would hold
/// only texels far smaller than a pixel there, and the coarse end would stop
/// short of the visible forest. Level 0 keeps a half extent of at least half
/// the height. Keeps `prev` within a band so hovering does not flip it (a
/// change redraws the one level new to the ladder; the others keep their
/// depth under a new index).
fn clipmap_base(above: f32, prev: Option<usize>) -> usize {
    let target = |h: f32| ((h.max(1.0) / (2.0 * NEAR_SHADOW_EXTENT)).log2().ceil().max(0.0) as usize).min(CLIPMAP_BASE_MAX);
    match prev {
        Some(b) if target(above * 1.25) >= b && target(above * 0.8) <= b => b,
        _ => target(above),
    }
}
/// Share of a level's half extent it covers in full in a scene without voxel
/// casters. Voxel shadows are soft enough to need the wide fade from 0.45;
/// trees of ordinary triangles keep more of their own shade when the finer
/// level lasts longer.
const PLAIN_LEVEL_FULL: f32 = 0.75;
fn near_levels_for(clipmap: bool) -> usize {
    static LEVELS: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    LEVELS.get_or_init(|| crate::switches::SUN_LEVELS.parse())
        .unwrap_or(if clipmap { CLIPMAP_LEVELS } else { SEPARATE_LEVELS }).clamp(if clipmap { 2 } else { 1 }, NEAR_LEVELS_MAX)
}
/// Half extent of clipmap level `k` (metres).
fn near_level_extent(k: usize) -> f32 { NEAR_SHADOW_EXTENT * (1u32 << k) as f32 }
/// Whether `levels` sun levels of a scene of plain instances cover every tree
/// drawn before the terrain paints the forest (`far_forest_handover`) in full.
/// The terrain then needs no shadows of its own for them (`far_tree_cast`).
fn sun_maps_reach_the_trees(scene: &Scene, levels: usize) -> bool {
    use crate::scene::{SURFACE, TERRAIN};
    let reach = if levels == 0 { 0.0 } else { PLAIN_LEVEL_FULL * near_level_extent(levels - 1) };
    scene.materials.iter().filter(|m| m.flags & (TERRAIN | SURFACE) == TERRAIN | SURFACE && m.scale < 0.0)
        .all(|m| scene.materials.get((-m.scale - 0.5) as usize + 2).is_some_and(|forest| forest.tint[1] <= 0.0 || forest.scale <= reach))
}
/// Half extents of the clipmap's levels in a scene with skin, seen from the
/// ground (base 0): people are looked at from a metre away, where the
/// doubling ladder's first level (24 m, 2.3 cm a texel) draws the shadow of
/// a nose in steps as wide as the nose. Two finer levels (2.9 mm and 1.2 cm
/// a texel) come before the doubling ladder, which then ends two levels
/// sooner (768 m of eight).
const CLOSE_LADDER: [f32; NEAR_LEVELS_MAX] = [3.0, 12.0, 24.0, 48.0, 96.0, 192.0, 384.0, 768.0];
/// Half extent of level `k` of a clipmap whose first level is `base`
/// (clipmap_base); `close` selects CLOSE_LADDER near the ground.
fn clipmap_extent(k: usize, base: usize, close: bool) -> f32 {
    if close && base == 0 { CLOSE_LADDER[k.min(NEAR_LEVELS_MAX - 1)] } else { near_level_extent(k + base) }
}
/// Centre of a clipmap level finer than the doubling ladder's first: ahead
/// of the camera, at what it looks at when that is near, so that the level's
/// full-weight core (0.45 of its half extent) lies in view and not half
/// behind the camera. `ahead` is off when the game set its own lighting focus.
fn close_level_centre(centre: Vec3, cam: &Camera, extent: f32, ahead: bool) -> Vec3 {
    if !ahead || extent >= NEAR_SHADOW_EXTENT { return centre; }
    let to = cam.target - cam.pos;
    let reach = to.length();
    if !(reach > 1e-4) { return centre; }
    centre + to / reach * reach.min(0.45 * extent)
}
/// The doubling ladder's level that a half extent stands for (levels finer
/// than its first count as the first): what near_level_voxel_m takes.
fn extent_level(extent: f32) -> usize { (extent / NEAR_SHADOW_EXTENT).log2().round().max(0.0) as usize }
// The separate near maps can update only whole layers. Track the bounds of
// changed casters so a moving car cannot shade itself with its previous pose
// in the 12 m close level. Uploads can span many untouched static instances.
struct CloseCasterChanges {
    previous: Vec<crate::scene::GpuInstance>,
    changed: Vec<[f32; 4]>,
    overflow: bool,
}
impl CloseCasterChanges {
    const CAP: usize = 4096;
    fn update(&mut self, first: usize, instances: &[crate::scene::GpuInstance]) -> bool {
        let before = self.changed.len();
        for (old,new) in self.previous[first..first+instances.len()].iter_mut().zip(instances) {
            if bytemuck::bytes_of(old)==bytemuck::bytes_of(new) { continue; }
            for source in [&*old,new] {
                if source.cluster_count>0 && source.flags & crate::scene::NO_SHADOW==0 {
                    // With no frame drawn for a while (headless ticks) the list
                    // only grows: past the cap every level counts as touched.
                    if self.changed.len()<Self::CAP {self.changed.push(source.sphere);} else {self.overflow=true;}
                }
            }
            *old=*new;
        }
        self.changed.len() != before || self.overflow
    }
    // An orthographic sunlight map sees a sphere's full silhouette along the
    // sun axis. Check the old and new bounds, including a disappearing caster.
    fn touches(&self, projection: Mat4, extent: f32) -> bool {
        self.overflow || self.changed.iter().any(|&[x,y,z,r]| {
            let p=projection*Vec4::new(x,y,z,1.0);
            p.x.abs().max(p.y.abs()) <= 1.0+r/extent
        })
    }
}
/// World spheres of the shadow casters that whole-tree wind moves. The sun
/// clipmap compares instances, which the wind leaves alone, so it asks here
/// which of its close levels a swaying tree can shade at all.
struct SwayingCasters {
    /// Per instance; a negative radius neither sways nor casts.
    spheres: Vec<[f32; 4]>,
    /// First clusters of the meshes tagged as trees, sorted.
    trees: Vec<u32>,
    /// Instances that sway whatever mesh they show.
    always: Vec<bool>,
}
impl SwayingCasters {
    /// How far a crown leans out of the sphere it has at rest.
    const LEAN: f32 = 1.2;
    /// How far along the sun, in half extents from the camera, shade.wgsl
    /// near_level_weight reads a close level (its SUN_CLOSE_DEPTH).
    const DEPTH: f32 = 3.0;
    fn new(scene: &Scene) -> Self {
        let mut trees: Vec<u32> = scene.tree_wind_meshes.iter().filter_map(|&m| scene.meshes.get(m)).map(|m| m.first_cluster).collect();
        trees.sort_unstable();
        let mut always = vec![false; scene.instances.len()];
        for owner in scene.tree_wind_ranges.iter().cloned().flatten().chain(scene.tree_wind_batches.iter().flat_map(|b| b.owners.iter().copied())) {
            if let Some(a) = always.get_mut(owner) { *a = true; }
        }
        let mut all = Self { spheres: vec![[0.0, 0.0, 0.0, -1.0]; scene.instances.len()], trees, always };
        all.update(0, &scene.instances);
        all
    }
    fn update(&mut self, first: usize, instances: &[crate::scene::GpuInstance]) {
        use crate::scene::{FOLIAGE, LIVE_GRASS, NO_SHADOW, PART_WIND, WIND_GRASS};
        for (k, i) in instances.iter().enumerate().map(|(k, i)| (first + k, i)) {
            let sways = i.cluster_count > 0 && i.flags & (NO_SHADOW | PART_WIND) == 0
                && (self.always[k] || i.flags & (FOLIAGE | LIVE_GRASS | WIND_GRASS) != 0 || self.trees.binary_search(&i.first_cluster).is_ok());
            self.spheres[k] = if sways && i.sphere[3] >= 0.0 { [i.sphere[0], i.sphere[1], i.sphere[2], i.sphere[3] * Self::LEAN] } else { [0.0, 0.0, 0.0, -1.0] };
        }
    }
    /// Which of these orthographic maps (projection, half extent) one of them
    /// shades, where they are read: near `camera`. `sun` points at the sun.
    fn touch(&self, maps: &[(Mat4, f32)], camera: Vec3, sun: Vec3) -> Vec<bool> {
        let mut hit = vec![false; maps.len()];
        for &[x, y, z, r] in self.spheres.iter().filter(|s| s[3] >= 0.0) {
            for (hit, &(projection, extent)) in hit.iter_mut().zip(maps).filter(|(h, _)| !**h) {
                let p = projection * Vec4::new(x, y, z, 1.0);
                let past = (Vec3::new(x, y, z) - camera).dot(sun) + r < -Self::DEPTH * extent;
                *hit = !past && p.x.abs().max(p.y.abs()) <= 1.0 + r / extent;
            }
            if hit.iter().all(|h| *h) { break; }
        }
        hit
    }
}
/// How many of the separate near levels a view draws. The outermost ones stop
/// where the shared map behind them is about as fine and reaches as far: at
/// 180 m of reach it has 9.4 cm texels, so the levels of 96 and 192 m (9.4 and
/// 18.8 cm) only repeated it. With players far apart that map grows and they
/// come back; a game with a short reach keeps them for the ground past it.
/// `extent`: half extent of a level, `shared`: of the shared map, `reaches`:
/// metres it covers round this view, all in metres.
fn levels_finer_than_shared(levels: usize, extent: impl Fn(usize) -> f32, shared: f32, reaches: f32) -> usize {
    if crate::switches::SUN_REPEAT_LEVELS.on() { return levels; }
    let repeats = |k: usize| {
        let (texel, shared_texel) = (extent(k) / NEAR_SHADOW_SIZE as f32, shared / SHADOW_SIZE as f32);
        // A level is read to 0.45 to 0.95 of its half extent.
        texel * 1.5 > shared_texel && reaches >= 0.7 * extent(k)
    };
    (1..levels).rev().find(|k| !repeats(*k)).map_or(1, |k| k + 1).min(levels)
}
/// How often a level with movers in it redraws (Graphics::shadows_follow_movers).
/// The 3 m and 12 m levels always follow. Farther out, with three or more
/// views on the screen, each view draws its levels in turn: a shadow over
/// about 5 m away is then one frame late at most.
/// KERN_SUN_MOVERS_EVERY=N sets it for any number of views, 1 follows on
/// every frame.
fn movers_every(views: usize) -> u64 {
    static EVERY: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    EVERY.get_or_init(|| crate::switches::SUN_MOVERS_EVERY.parse::<u64>().filter(|n| *n > 0))
        .unwrap_or(if views > 2 { 2 } else { 1 })
}
/// Whether level `k` of view `view` takes its turn among levels with movers.
fn movers_turn(k: usize, view: usize, frame: u64, every: u64) -> bool {
    k < 2 || (frame + (view + k) as u64) % every == 0
}
/// Whether the retained depth of a level no longer stands in for `now`: the
/// view jumped (a respawn, a camera cut), by a tenth of the level's width.
fn level_jumped(drawn: Mat4, now: Mat4) -> bool {
    (now.w_axis - drawn.w_axis).truncate().truncate().abs().max_element() > 0.2
}
/// Finest voxel cell level `k` splats: half a pixel's growth per level.
/// Level 0 redraws every frame, level 1 every other frame, level 2 every
/// fourth and level 3 every eighth (on different frames): at most two levels
/// per frame. All
/// four every frame cost ~6.5 ms at 4K-class settings (Mancave, f5af817).
/// KERN_SUN_STAGGER=0 redraws every level every frame.
/// Each view counts from its own frame, so split screen spreads the outer
/// levels instead of drawing one level for every view at once.
fn near_level_due(k: usize, view: usize, frame: u64) -> bool {
    static STAGGER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if k == 0 || !*STAGGER.get_or_init(|| !crate::switches::SUN_STAGGER.off()) { return true; }
    let frame = frame.wrapping_add(view as u64);
    match k { 1 => frame % 2 == 0, 2 => frame % 4 == 1, _ => frame % 8 == 3 }
}
/// One sun shadow system (on by default since 9 November, KERN_SUN_CLIPMAP=0
/// for the separate maps; streamed GPU-forest worlds without the static split,
/// KERN_STATIC_SUN_CACHE=1): CLIPMAP_LEVELS levels per view from 24 m to
/// 3 km (clipmap_base raises the first one from high up) replace the shared
/// map and the anchored far map. Every
/// level keeps its depth across frames: projections snap to whole texels,
/// so camera movement scrolls the retained depth, and one caster history
/// (shadow_damage.rs) marks the tiles whose casters changed in every level.
/// Only those tiles redraw; outer levels on a stagger or when they move. The outermost level
/// takes the shared map's place in shading; past it the coarse transmittance
/// fallback applies as before past the far map.
pub(crate) fn sun_clipmap_requested() -> bool {
    !crate::switches::SUN_CLIPMAP.off()
        && !crate::switches::STATIC_SUN_CACHE.on()
}
/// Clipmap redraw schedule: level 0 every frame, 1 every other frame, 2
/// every fourth, 3 and up every eighth on different frames (at most three
/// levels per frame). Between redraws a level collects its damage. Split-screen
/// views take turns, so four views draw five outer levels in every frame
/// instead of the same ones all at once.
/// KERN_SUN_STAGGER=0 redraws every level every frame.
fn clipmap_level_due(k: usize, view: usize, frame: u64) -> bool {
    static STAGGER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if k == 0 || !*STAGGER.get_or_init(|| !crate::switches::SUN_STAGGER.off()) { return true; }
    let frame = frame.wrapping_add(view as u64);
    match k { 1 => frame % 2 == 0, 2 => frame % 4 == 1, _ => frame % 8 == [3, 7, 5, 1][(k - 3) % 4] }
}
/// Snapping grid (`resolution` of stable_shadow) of level `k`: the clipmap's
/// outer levels move by whole damage tiles (32 texels), so a level keeps
/// its projection, and deferred damage stays valid, until the camera crosses
/// a tile (3 m at level 1, 96 m at level 6). Level 0 redraws every frame
/// and keeps texel snapping, so its finest detail stays centred.
fn clipmap_level_grid(clipmap: bool, k: usize) -> u32 {
    if clipmap && k > 0 { NEAR_SHADOW_SIZE / 32 } else { NEAR_SHADOW_SIZE }
}
/// Damage slot of view `view`'s clipmap level `k` (slot 0 is the shared map).
fn clipmap_slot(view: usize, k: usize) -> usize { 1 + view * NEAR_LEVELS_MAX + k }
// The outermost level (96-192 m) splats a voxel LOD coarser: walking its
// cells was a fixed ~1 ms whatever reached the raster (Mancave, bbf410b).
fn near_level_voxel_m(k: usize) -> f32 { NEAR_SUN_VOXEL_M * std::f32::consts::SQRT_2.powi(k as i32) * if k >= 3 { 1.42 } else { 1.0 } }
fn shadow_distance_lod(light: f32) -> Option<f32> {
    static FACTOR: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    let f = FACTOR.get_or_init(|| crate::switches::SHADOW_DISTANCE_LOD.parse::<f32>()).unwrap_or(light);
    (f.is_finite() && f > 0.0).then_some(f)
}
fn sun_camera_lod(light: f32) -> Option<f32> {
    static FACTOR: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    let f = FACTOR.get_or_init(|| crate::switches::SUN_CAMERA_LOD.parse::<f32>()).unwrap_or(light);
    (f.is_finite() && f > 0.0).then_some(f)
}
fn near_shadow_lod() -> f32 {
    static SCALE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *SCALE.get_or_init(|| crate::switches::NEAR_SHADOW_LOD.parse().unwrap_or(1.0))
}
const TIMESTAMP_CAPACITY: u32 = 512; // includes per-view aggregate depth/material/illumination

/// Keep the grass rejection in culling identical to its opaque raster path.
#[cfg(test)]
pub(crate) fn cull_source() -> String { cull_source_with(true) }

/// Without receiver demand (opt-in, KERN_RECEIVER_SHADOW_DEMAND=1) cull
/// keeps every caster and needs no binding 14, which keeps it at the 8
/// storage buffers per stage of the engine rule (browser.md).
pub(crate) fn cull_source_with(receiver_demand: bool) -> String {
    format!("{}\n{}\n{}\n{}\n{}", concat!(include_str!("shaders/virtual_member.wgsl"), "\n", include_str!("shaders/tree_history_key.wgsl"), "\n", include_str!("shaders/grass_common.wgsl")), concat!(include_str!("shaders/lod_coverage.wgsl"), "\n", include_str!("shaders/cull.wgsl"), "\n", include_str!("shaders/shadow_damage_query.wgsl")), include_str!("shaders/cluster_traversal.wgsl"), crate::receiver_shadow_demand::cull_source(receiver_demand),crate::source_replacement::query_source())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Readback { None, Metrics, ImageAndMetrics, Visibility }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TaaUniform {
    inv_view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    size: [f32; 4],
    params: [f32; 4],
}

/// One view's TAA history: last frame's result and camera.
struct History {
    size: (u32, u32),
    tex: [wgpu::Texture; 2],
    cur: usize,
    prev_view_proj: Mat4,
}

/// Allocation lifetime is independent of the validity of the rendered depth.
struct ShadowCache {
    content: ShadowContent,
    tex: wgpu::Texture,
    clusters: u32,
    triangles: u32,
    submitted_vertices: u32,
}

#[derive(Clone, Copy, Debug)]
struct ShadowContent {
    view_proj: Mat4,
    alpha_cut: f32,
    lod_pixels: f32,
    valid: bool,
    /// Depth for `view_proj` was submitted, even if casters moved since
    /// (`shared_sun_every`: phones show it one more frame).
    drawn: bool,
}

impl ShadowContent {
    fn pending(view_proj: Mat4, alpha_cut: f32, lod_pixels: f32) -> Self {
        Self { view_proj, alpha_cut, lod_pixels, valid: false, drawn: false }
    }
    fn reusable(&self, view_proj: Mat4, alpha_cut: f32, lod_pixels: f32) -> bool {
        self.valid && self.view_proj.abs_diff_eq(view_proj, 1e-6)
            && self.alpha_cut.to_bits() == alpha_cut.to_bits()
            && self.lod_pixels.to_bits() == lod_pixels.to_bits()
    }
    fn invalidate(&mut self) { self.valid = false; }
    fn submitted(&mut self) { self.valid = true; self.drawn = true; }
}

/// Keep diagnostic shadow views operational even when direct sunlight is zero.
/// Nonfinite illuminance is not silently treated as a dark scene.
fn sun_visibility_required(fast_path: bool, sun_lux: f32, debug: f32) -> bool {
    !fast_path || !sun_lux.is_finite() || !(sun_lux <= 0.0) || debug != 0.0
}

/// Per-camera sun detail, retained across frames rather than reallocating.
struct NearShadow {
    /// One layer per clipmap level (self.near_levels()), level 0 the finest.
    tex: wgpu::Texture,
    targets: ViewTargets,
    /// Culling targets of levels 1.. (level 0 uses `targets`).
    outer: Vec<ViewTargets>,
    /// Stable per-layer and whole-array views. Caches downstream (voxel sun
    /// splat targets, bind groups) key on view identity, so a fresh view per
    /// frame would allocate a new full splat target every frame.
    layers: Vec<wgpu::TextureView>,
    array: wgpu::TextureView,
    /// The projection each level was last drawn with: outer levels redraw
    /// on alternate frames (near_level_due) and keep shading with it.
    drawn: [std::cell::Cell<Option<Mat4>>; NEAR_LEVELS_MAX],
    /// Something moved in the level since it was drawn (movers_every).
    stale: [std::cell::Cell<bool>; NEAR_LEVELS_MAX],
}

#[derive(Default)]
struct Upscaling {
    mode: crate::upscale::UpscaleMode,
    backend: Option<crate::dlss::DlssContext>,
    /// The portable upscaler, for the `temporal-*` modes.
    portable: Option<crate::temporal_upscale::TemporalUpscaler>,
    motion: Option<crate::motion::MotionRenderer>,
    status: crate::upscale::UpscaleStatus,
    layout: Vec<(u32, u32, u32, u32)>,
}

impl Upscaling {
    /// Render size of one view with this output size.
    fn render_size(&mut self, output: (u32, u32)) -> Result<(u32, u32), String> {
        if let Some(size) = self.mode.portable_size(output) { return Ok(size); }
        match &mut self.backend {
            Some(backend) => backend.optimal_size(self.mode, output),
            None => Ok(output),
        }
    }
}


/// KERN_CULL_PROFILE=1: where the camera cull's per-owner work goes. Each
/// owner is one 64-lane workgroup looping its clusters, so a few huge owners
/// serialise into a long tail.
fn cull_profile(scene:&crate::scene::Scene) {
    let n=scene.instances.len();
    let mut sizes:Vec<(u32,usize,u32)>=scene.instances.iter().enumerate().map(|(k,i)|(i.cluster_count,k,i.flags)).collect();
    let total:u64=sizes.iter().map(|s|s.0 as u64).sum();
    let mut hist=[0u64;8];let mut clusters=[0u64;8];
    for s in &sizes {let b=match s.0 {0=>0,1..=64=>1,65..=256=>2,257..=1024=>3,1025..=4096=>4,4097..=16384=>5,16385..=65536=>6,_=>7};hist[b]+=1;clusters[b]+=s.0 as u64;}
    eprintln!("cull profile: {n} owners, {total} clusters");
    for (b,l) in ["0","1-64","65-256","257-1k","1k-4k","4k-16k","16k-64k",">64k"].iter().enumerate() {
        eprintln!("  owners with {l:>7} clusters: {:>8} owners, {:>10} clusters, {:>8} loop iterations",hist[b],clusters[b],if b==0 {0} else {clusters[b].div_ceil(64)});
    }
    let mut branches:Vec<(u32,usize)>=scene.instances.iter().enumerate().filter(|(_,i)|i.cluster_count==0 && i.first_cluster!=0 && i.flags&32!=0)
        .map(|(k,i)|(i.first_cluster&0xfff,k)).collect();
    let members:u64=branches.iter().map(|b|b.0 as u64).sum();
    branches.sort_by(|a,b|b.0.cmp(&a.0));
    eprintln!("  virtual branch owners: {} with {members} templates; largest {:?}",branches.len(),&branches[..branches.len().min(12)]);
    // Which meshes the scene's triangles come from: instances per mesh
    // (by first cluster), finest-level triangles per instance.
    let mut per:std::collections::HashMap<u32,(u32,u64,u64,f32,u32)>=Default::default();
    for i in &scene.instances {
        if i.cluster_count==0 {continue;}
        let cl=&scene.clusters[i.first_cluster as usize..(i.first_cluster+i.cluster_count) as usize];
        let leaf:u64=cl.iter().filter(|c|c.own_error<=0.0).map(|c|c.tri_count as u64).sum();
        let all:u64=cl.iter().map(|c|c.tri_count as u64).sum();
        let e=per.entry(i.first_cluster).or_insert((0,leaf,all,i.sphere[3],i.flags));e.0+=1;
    }
    let mut per:Vec<_>=per.into_iter().collect();
    per.sort_by_key(|(_,(n,leaf,_,_,_))|std::cmp::Reverse(*n as u64* *leaf));
    for (first,(n,leaf,all,r,f)) in per.iter().take(25) {eprintln!("  mesh@{first}: {n} instances x {leaf} finest tris ({all} all levels), radius {r:.1}, flags {f:#x}");}
    sizes.sort_by(|a,b|b.0.cmp(&a.0));
    for (c,k,f) in sizes.iter().take(12) {let i=&scene.instances[*k];eprintln!("  owner {k}: {c} clusters, first {}, flags {f:#x}, radius {:.1}",i.first_cluster,i.sphere[3]);}
}

/// Metres from a camera within which skinned bodies cast into the shared
/// sun map (`KERN_SUN_SKINNED_M`; 0 = everywhere). Android: 0.5, i.e. only
/// the near map (24 m, full detail to ~11 m) draws them. At 24 they were
/// ~370k of Warp Theft Auto's 495k shared-map triangles by day (12: 284k).
fn sun_skinned_metres() -> Option<f32> {
    static M: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *M.get_or_init(|| crate::switches::SUN_SKINNED_M.parse::<f32>()
        .or(cfg!(target_os = "android").then_some(0.5)).filter(|m| *m > 0.0))
}

/// Frames per shared sun map redraw (`KERN_SHARED_SUN_EVERY`; Android 2).
fn shared_sun_every() -> u32 {
    static N: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *N.get_or_init(|| crate::switches::SHARED_SUN_EVERY.parse::<u32>()
        .unwrap_or(if cfg!(target_os = "android") { 2 } else { 1 }).max(1))
}

fn split_cull_timing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::switches::SPLIT_CULL_TIMING.on())
}

fn timestamp_pair(next: &mut u32) -> u32 {
    assert!(*next <= TIMESTAMP_CAPACITY - 2, "frame exceeds timestamp query capacity");
    let first = *next;
    *next += 2;
    first
}

/// Halton(2, 3) sample k: sub-pixel offsets in [-0.5, 0.5).
fn halton(k: u32) -> (f32, f32) {
    let h = |mut i: u32, b: u32| {
        let (mut f, mut r) = (1.0f32, 0.0f32);
        while i > 0 {
            f /= b as f32;
            r += f * (i % b) as f32;
            i /= b;
        }
        r
    };
    (h(k, 2) - 0.5, h(k, 3) - 0.5)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ViewUniform {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    cam: [f32; 4],
    planes: [[f32; 4]; 6],
    params: [f32; 4],
    size: [f32; 4],
    extra: [f32; 4],
    grass: [f32; 4],
    /// Camera: full-fog distance, cull enabled, terrain sun visibility, diagnostic exclusion mask.
    /// Orthographic sun views instead reserve z/w for caster LOD diagnostics.
    fog_cull: [f32; 4],
    /// Shared sun map only (KERN_SHADOW_DISTANCE_LOD): the cameras (xyz and
    /// the radians one of their pixels spans) whose screens the shadow
    /// serves, and [count, factor / texel metres]. Only cull.wgsl reads it;
    /// the other shaders' View structs stop before it.
    lod_cams: [[f32; 4]; 4],
    lod: [f32; 4],
}

/// The last renderer's tier and why (graphics-tiers.md), for hosts to log.
static GRAPHICS_TIER: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// The tier the last renderer made draws with: "low (forward_lit)", or
/// "medium; low tier wanted but ...", or empty when the low tier was not asked for.
pub fn graphics_tier() -> String { GRAPHICS_TIER.lock().unwrap().clone() }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightUniform {
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    shadow_view_proj: [[f32; 4]; 4],
    sky: [f32; 4],
    fog_color: [f32; 4],
    fog: [f32; 4],
    fog_scattering: [f32; 4],
    sh: [[f32; 4]; 9],
    near_shadow_view_proj: [[f32; 4]; 4],
    /// x: world texel size, y: blend-start NDC radius, z: enabled.
    near_shadow: [f32; 4],
    /// Stellar peak radiance, zenith optical depth, zero-sun fast path, stable seed.
    night_stars: [f32; 4],
    /// x: seconds for animated procedural materials (Lighting::time).
    anim: [f32; 4],
    /// x is the fog integration phase. y selects native spatial (0),
    /// TAA (1) or temporal upscaling (-1).
    fog_sampling: [f32; 4],
    /// Sun clipmap levels 1.. (level 0 is near_shadow_view_proj).
    near_levels_view_proj: [[[f32; 4]; 4]; NEAR_LEVELS_MAX - 1],
    /// x: levels drawn (0 when the near maps are off), w: where in the shared
    /// map (its clip-space radius) its shadows start to fade out.
    near_levels: [f32; 4],
    /// Cloud layer for cloud shadows (cloud_weather.wgsl): coverage, base m,
    /// thickness m, extinction per m; then wind offset xz m, shadow, enabled.
    clouds: [f32; 4],
    cloud_motion: [f32; 4],
}

/// Traced reflections: surfaces at least this rough keep the environment
/// (their lobe is wider than one jittered ray per frame can average).
const TRACE_ROUGHNESS_CUT: f32 = 0.45;
/// How far a reflected ray marches through the depth buffer, in metres.
const TRACE_REACH_M: f32 = 250.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GiUniform {
    vol_origins: [[f32; 4]; 3],
    vol_anchors: [[f32; 4]; 3],
    vol_dims: [u32; 4],
    hf: [f32; 4],
    hf_dims: [u32; 4],
    bounce: [f32; 4],
    params: [f32; 4],
    /// Traced reflections: last frame's unjittered view-projection.
    prev_view_proj: [[f32; 4]; 4],
    /// x: on with a valid history, y: roughness cut, z: reach (m).
    trace: [f32; 4],
    /// Reflective shadow maps (rsm.wgsl Gi.rsm) and last frame's view-projection.
    rsm: [f32; 4],
    rsm_prev: [[f32; 4]; 4],
    /// Reflection probes (reflection_probes.rs): x 1 in a probe's capture,
    /// y the box count; then per box capture (w 1 when complete), min, max.
    probes: [f32; 4],
    probe_boxes: [[f32; 4]; 3 * crate::reflection_probes::MAX_PROBES],
    /// Froxel fog (froxel_fog.wgsl): density, anisotropy, far, 0 off / 1 on /
    /// 2 on with last frame's cells; albedo and the frame; last frame's
    /// unjittered view-projection.
    fog: [f32; 4],
    fog_albedo: [f32; 4],
    fog_prev: [[f32; 4]; 4],
    /// Where the medium is: min (w 1 a box, 2 the probes' room boxes), max.
    fog_bounds: [[f32; 4]; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ToneUniform {
    exposure: f32,
    contrast: f32,
    saturation: f32,
    sharpen: f32,
    offset: [u32; 2],
    bloom_strength:f32,
    screen:u32,
    vignette: f32,
    grain: f32,
    aberration: f32,
    time: f32,
    sun: [f32; 4], // view UV, angular footprint in UV-y, exposed flare strength
    sun_tint: [f32; 4],
    hdr: [f32; 4], // display headroom (1 or less: no HDR copy), knee, per-neighbour forest weight
    tint: [f32; 4], // per-view colour factor after the look (ViewLook::tint), extra contrast in w
}

/// Project a direction (w=0), so camera translation cannot move the distant sun.
fn solar_projection(cam: &Camera, view: Mat4, aspect: f32, light: &Lighting, visibility: f32) -> [f32; 4] {
    if !light.sun_disc || light.lens_flare <= 0.0 || light.sun_lux <= 0.0 || light.sun_dir.y <= 0.0 { return [0.0;4]; }
    let direction = light.sun_dir.normalize_or_zero();
    let projected = Mat4::perspective_infinite_reverse_rh(cam.fov_y, aspect, cam.near) * view * direction.extend(0.0);
    if projected.w <= 0.01 { return [0.0;4]; }
    let uv = projected.truncate() / projected.w;
    let radius = 0.00465 / (cam.fov_y * 0.5).tan() * 0.5 / projected.w;
    let strength = light.lens_flare * visibility * (light.sun_lux / (1.2 * 2f32.powf(light.ev100))).min(4.0);
    [uv.x * 0.5 + 0.5, 0.5 - uv.y * 0.5, radius, strength]
}

/// Where the camera is and what it sees.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub pos: Vec3,
    pub target: Vec3,
    pub fov_y: f32,
    pub near: f32,
}

/// A finite orthonormal view even when the craft points straight up/down.
/// Light and look for a frame, in physical units.
#[derive(Clone, Debug)]
pub struct Lighting {
    /// Unit vector towards the sun.
    pub sun_dir: Vec3,
    /// Illuminance of the sun on a surface facing it (lux).
    pub sun_lux: f32,
    pub sun_color: Vec3,
    /// Visible analytic solar disc; enabled by Warp Sky, off for legacy HDR skies.
    pub sun_disc: bool,
    /// Angular radius of the visible sun, in radians.
    pub sun_radius: f32,
    /// Optical glare/ghost strength, computed and occluded on the GPU per view.
    pub lens_flare: f32,
    /// Artistic highlight bloom multiplier over the debug/quality control.
    pub bloom_boost: f32,
    /// Minimum blur rounds for this game's look (1..=6).
    pub bloom_rounds: u32,
    /// Maximum exposed threshold for this game's highlights.
    pub bloom_threshold: f32,
    pub shadow_strength: f32,
    /// Horizontal irradiance of the sky without the sun (lux).
    pub sky_lux: f32,
    /// Background stars only: peak radiance, zenith optical depth, reserved,
    /// numeric 24-bit seed. Atmosphere::NightSky supplies this automatically.
    /// A zero peak disables stars for legacy HDR environments.
    /// Seconds on the clock that animated procedural materials (flowing
    /// lava) follow. Keep it running with the game, not the wall clock.
    pub time: f32,
    pub night_stars: [f32; 4],
    /// Exposure value at ISO 100 (sunny 16: about 15). With
    /// `auto_exposure` this is where each view starts before it is metered.
    pub ev100: f32,
    /// Meter every view and adapt its exposure like an eye (`None`: the
    /// fixed `ev100`). See [`crate::auto_exposure`].
    pub auto_exposure: Option<crate::auto_exposure::AutoExposure>,
    /// Exposure compensation for emitted light (EMISSIVE and LAVA materials,
    /// car lamps), 0 (off: physical) to 1: emission is shown as if the frame
    /// were exposed at `emissive_ev100`, so a glow tuned for one exposure
    /// keeps its colour when the exposure drops for night instead of
    /// clipping to white. Light that local lights cast is unchanged.
    pub emissive_compensation: f32,
    /// The exposure (EV100) emission is shown at with full compensation.
    pub emissive_ev100: f32,
    /// Blast fire and smoke (`fx`) are unlit and drawn as white under the
    /// sun and sky. They are drawn at least as bright as this fraction of
    /// the exposure's white (1.2 * 2^ev100), so a night or a room lit by
    /// lamps does not turn them black. 1 (default) is Growing Guns'; 0 ties
    /// them to sun and sky only (fire turns black without them).
    pub fx_white_floor: f32,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_density: f32,
    /// Zero retains legacy image fog. Positive values enable a local aerosol
    /// layer whose density decays above world y=0, in metres.
    pub fog_height_m: f32,
    /// Normalised aerosol phase asymmetry; shared with the atmosphere bake.
    pub fog_phase_g: f32,
    /// Scattering / extinction ratio, not a display colour multiplier.
    pub fog_scattering_albedo: Vec3,
    /// Camera-only rejection after exact full fog; disable for A/B fixtures.
    pub fog_culling: bool,
    pub contrast: f32,
    pub saturation: f32,
    /// Cluster error allowed on screen, in pixels.
    pub lod_pixels: f32,
    /// Sun shadow casters may grow their LOD error to this many times what
    /// one screen pixel of the nearest camera spans at their distance. 0 is
    /// off; `KERN_SHADOW_DISTANCE_LOD=F` overrides (0 turns it off).
    pub shadow_distance_lod: f32,
    /// The low tier (phones, Quest) draws the sun's shadows up to this many
    /// metres from the camera, in one map. 0 is none, which costs nothing;
    /// `KERN_LOW_SHADOW_M=F` overrides.
    pub low_tier_shadow_m: f32,
    /// Sun levels (near map and its outer levels) select casters at least as
    /// fine as each view's camera sees them there, times this; terrain and
    /// road take exactly the camera's cut. Outer levels' wider texels
    /// otherwise pick coarser leaf cards (lighter tree shadows past ~10 m,
    /// darkening as you approach) and a coarser slope that shades the visible
    /// one in triangles. 0 is off; `KERN_SUN_CAMERA_LOD=F` overrides.
    pub sun_camera_lod: f32,
    /// What spans fewer texels than this casts nothing into a sun clipmap
    /// level of over 10 cm a texel, terrain and trees excepted: for scenes
    /// with hundreds of cars or props in motion, which would keep far levels
    /// from being reused. 0 is off.
    pub small_caster_texels: f32,
    /// 1: sky visibility, canopy sun and bounce from the GI volume; 0: off.
    pub gi: f32,
    /// Low-cost diffuse room return in lux, attenuated by material/contact AO.
    pub indirect_fill_lux: f32,
    /// Analytic near-field visibility from moving opaque car geometry.
    pub contact_occlusion: f32,
    /// Visibility along the glossy reflected direction.
    pub reflection_occlusion: f32,
    /// Traced reflections (dynamic-gi.md): glossy surfaces show the scene
    /// around them, traced through the depth buffer and lit by last frame's
    /// image. 1 on, 0 off. Needs TAA (its history); off under DLSS.
    pub traced_reflections: f32,
    /// Per-view high-resolution sun detail; set 0 for an isolated cost check.
    pub near_shadows: f32,
    /// Debug: 1 sky visibility, 2 albedo, 3 direct, 4 diffuse indirect,
    /// 5 environment specular, 6 contact visibility, 7 reflection visibility,
    /// 8 final sun visibility, 9 shadow maps/fallback, 10 local grass/terrain sun,
    /// 11 shaded normal, 12 source normal, 13 shaded N.L, 14 source N.L.
    pub debug: f32,
    /// Temporal anti-aliasing: 1 on (jittered frames, history), 0 off.
    pub taa: f32,
    /// Least weight of the new frame in the TAA blend (lower: smoother, more ghosting).
    pub taa_blend: f32,
    /// How far (in sigmas) a still image's history may differ from the frame.
    pub taa_gamma: f32,
    /// Fixed alpha contour for masked surfaces, including needle cards.
    pub alpha_cut: f32,
    /// Developer reference: 0 blended grass, 1 near geometry, 2 far volume.
    pub grass_reference: f32,
    /// Sharpening after TAA, 0..1.
    pub sharpen: f32,
    /// Darkening towards each view's corners, 0 (off) to 1.
    pub vignette: f32,
    /// Film grain, 0 (off) to 1 (strong); it moves with `time`.
    pub grain: f32,
    /// Chromatic aberration towards the corners, in pixels at the corner (0 off).
    pub aberration: f32,
    /// Rain: how wet surfaces are, 0..1. Materials take it by their
    /// `MaterialLayers::wet` (darker where porous, glossier everywhere);
    /// roads and verges use their own wet look.
    pub wetness: f32,
    /// Snow cover on upward faces, 0..1, by each material's `MaterialLayers::snow`.
    pub snow: f32,
    /// Opt-in in-scattering from local lights with a scatter weight
    /// (`Renderer::set_local_lights_scattering`); `None` adds no pass.
    pub volumetric: Option<crate::volumetric::Volumetric>,
    /// How strongly sunlit spots light what stands around them
    /// (`shaders/sun_bounce.wgsl`): 0 (default) off, 1 physical. Needs a
    /// forest volume and the near sun shadows.
    pub sun_bounce: f32,
    /// A participating medium in a camera froxel grid, lit by every
    /// clustered light (shadowed), the sun and the room's ambient light
    /// (`froxel_fog`); `None` (default) for none.
    pub froxel_fog: Option<crate::froxel_fog::FroxelFog>,
    /// Opt-in aerial perspective and volumetric clouds (`sky_volume`): the
    /// air integrated with the sky bake's atmosphere instead of the shade
    /// pass's distance fog, a cumulus layer and its shadows. `None` adds no pass.
    pub sky_volume: Option<crate::sky_volume::SkyVolume>,
    /// Water optics on terrain water: the bed seen through refracting,
    /// absorbing water, with Fresnel and caustics (engine/docs/water.md).
    /// Its reflections are the traced reflections every glossy surface
    /// gets. Opt-in until it has been checked on real hardware.
    pub water: bool,
    /// Tone changes for single split-screen views, by view index (night
    /// vision, a thermal scope): views past the end keep the frame's look.
    /// Full renderer only; automatic exposure replaces `exposure`.
    pub view_looks: Vec<ViewLook>,
}

/// One view's tone change ([`Lighting::view_looks`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewLook {
    /// Factor on the exposure (16: four stops brighter).
    pub exposure: f32,
    /// Factor on the saturation (0: grey).
    pub saturation: f32,
    /// Film grain added to the frame's, 0..1.
    pub grain: f32,
    /// Colour factor on the finished picture (night vision green: grey
    /// with saturation 0, then this tint). White keeps the colours.
    pub tint: [f32; 3],
    /// Factor on the frame's contrast (a thermal sight's hard contrast).
    pub contrast: f32,
    /// A thermal sight: warm particles ([`crate::gpu_particles::Emitter::warmth`])
    /// show their heat. Warm meshes are the game's: a second, glowing copy
    /// hidden in the other views ([`crate::scene::GpuInstance::hide_in_views`]).
    pub thermal: bool,
}
impl Default for ViewLook { fn default() -> Self { Self { exposure: 1.0, saturation: 1.0, grain: 0.0, tint: [1.0; 3], contrast: 1.0, thermal: false } } }

impl Lighting {
    fn terrain_shadow_sun(&self) -> Option<Vec3> {
        self.sun_dir.try_normalize().filter(|s| s.y > 0.0 && self.sun_lux > 0.0 && self.shadow_strength > 0.0)
    }

    /// The factor on emitted radiance: 2^((ev100 - emissive_ev100) * compensation).
    pub fn emissive_scale(&self) -> f32 {
        let s = 2f32.powf((self.ev100 - self.emissive_ev100) * self.emissive_compensation.clamp(0.0, 1.0));
        if s.is_finite() { s } else { 1.0 }
    }

    /// Set a field by name (`sun_lux=50000`): tune the look without a rebuild.
    pub fn set(&mut self, kv: &str) -> Result<(), String> {
        let (k, v) = kv.split_once('=').ok_or_else(|| format!("expected key=value, got {kv}"))?;
        let f: f32 = v.parse().map_err(|_| format!("{k}: not a number: {v}"))?;
        match k {
            "sun_lux" => self.sun_lux = f,
            "shadow_strength" => self.shadow_strength = f,
            "sky_lux" => self.sky_lux = f,
            "ev100" => self.ev100 = f,
            "auto_exposure" if f == 0.0 || f == 1.0 => self.auto_exposure = (f == 1.0).then(|| self.auto_exposure.unwrap_or_default()),
            k if k.starts_with("auto_") => self.auto_exposure.get_or_insert_with(Default::default).set(k, f)?,
            "sun_disc" if f == 0.0 || f == 1.0 => self.sun_disc = f > 0.0,
            "bloom_boost" if (0.0..=32.0).contains(&f) => self.bloom_boost = f,
            "bloom_rounds" if (1.0..=6.0).contains(&f) && f.fract() == 0.0 => self.bloom_rounds = f as u32,
            "bloom_threshold" if (0.0..=16.0).contains(&f) => self.bloom_threshold = f,
            "lens_flare" if (0.0..=2.0).contains(&f) => self.lens_flare = f,
            "emissive_compensation" if (0.0..=1.0).contains(&f) => self.emissive_compensation = f,
            "emissive_ev100" if f.is_finite() => self.emissive_ev100 = f,
            "fx_white_floor" if f.is_finite() && f >= 0.0 => self.fx_white_floor = f,
            "low_tier_shadow_m" if (0.0..=1000.0).contains(&f) => self.low_tier_shadow_m = f,
            "fog_start" => self.fog_start = f,
            "fog_end" => self.fog_end = f,
            "fog_density" => self.fog_density = f,
            "fog_height_m" if f.is_finite() && f >= 0.0 => self.fog_height_m = f,
            "fog_phase_g" if f.is_finite() && f.abs() < 0.99 => self.fog_phase_g = f,
            "sun_bounce" if f.is_finite() && f >= 0.0 => self.sun_bounce = f,
            // `froxel_fog=0|1` and its medium (froxel_fog::FroxelFog).
            "froxel_fog" if f == 0.0 || f == 1.0 => self.froxel_fog = (f == 1.0).then(|| self.froxel_fog.unwrap_or_default()),
            "froxel_density" | "froxel_ambient" | "froxel_anisotropy" | "froxel_far" => {
                let mut next = self.froxel_fog.unwrap_or_default();
                match k { "froxel_density" => next.density = f, "froxel_ambient" => next.ambient = f, "froxel_anisotropy" => next.anisotropy = f, _ => next.far_m = f }
                self.froxel_fog = Some(next.validated()?);
            }
            "fog_culling" if f == 0.0 || f == 1.0 => self.fog_culling = f == 1.0,
            "contrast" => self.contrast = f,
            "saturation" => self.saturation = f,
            "lod_pixels" => self.lod_pixels = f,
            "gi" => self.gi = f,
            "indirect_fill_lux" if f.is_finite() && f >= 0.0 => self.indirect_fill_lux = f,
            "contact_occlusion" => self.contact_occlusion = f,
            "reflection_occlusion" => self.reflection_occlusion = f,
            "traced_reflections" => self.traced_reflections = f,
            "near_shadows" => self.near_shadows = f,
            "debug" => self.debug = f,
            "taa" => self.taa = f,
            "taa_blend" => self.taa_blend = f,
            "taa_gamma" => self.taa_gamma = f,
            "alpha_cut" => self.alpha_cut = f,
            "grass_reference" if f == 0.0 || f == 1.0 || f == 2.0 => self.grass_reference = f,
            "sharpen" => self.sharpen = f,
            "vignette" if (0.0..=1.0).contains(&f) => self.vignette = f,
            "grain" if (0.0..=1.0).contains(&f) => self.grain = f,
            "aberration" if (0.0..=16.0).contains(&f) => self.aberration = f,
            "wetness" if (0.0..=1.0).contains(&f) => self.wetness = f,
            "snow" if (0.0..=1.0).contains(&f) => self.snow = f,
            // `volumetric=0` turns it off, `volumetric=1` on with defaults.
            "water" if f == 0.0 || f == 1.0 => self.water = f == 1.0,
            "volumetric" if f == 0.0 || f == 1.0 => self.volumetric = (f == 1.0).then(|| self.volumetric.unwrap_or_default()),
            k if k.starts_with("vol_") => self.volumetric.get_or_insert_with(Default::default).set(k, f)?,
            // `sky_volume=0|1` (aerial perspective and clouds), `clouds=0|1`,
            // `sky_aerial=0|1`, `cloud_*` (sky_volume::SkyVolume::set).
            "sky_volume" if f == 0.0 || f == 1.0 => self.sky_volume = (f == 1.0).then(|| self.sky_volume.unwrap_or_default()),
            k if k == "clouds" || k.starts_with("cloud_") || k.starts_with("sky_aerial") => {
                let mut next = self.sky_volume.unwrap_or(crate::sky_volume::SkyVolume { clouds: None, ..Default::default() });
                next.set(k, f)?;
                self.sky_volume = Some(next);
            }
            "sun_elevation" | "sun_azimuth" => {
                let el = if k == "sun_elevation" { f } else { self.sun_dir.y.asin().to_degrees() };
                let az = if k == "sun_azimuth" { f } else { self.sun_dir.x.atan2(-self.sun_dir.z).to_degrees() };
                let (el, az) = (el.to_radians(), az.to_radians());
                self.sun_dir = Vec3::new(az.sin() * el.cos(), el.sin(), -az.cos() * el.cos());
            }
            _ => return Err(format!("unknown light setting {k}")),
        }
        Ok(())
    }
}

impl Default for Lighting {
    fn default() -> Self {
        let el = 30f32.to_radians();
        let az = 125f32.to_radians();
        Lighting {
            sun_dir: Vec3::new(az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()),
            sun_lux: 100_000.0,
            sun_color: Vec3::new(1.0, 0.96, 0.9),
            sun_disc: false,
            sun_radius: 0.00465,
            lens_flare: 0.0,
            bloom_boost: 1.0,
            bloom_rounds: 1,
            bloom_threshold: crate::bloom::THRESHOLD,
            shadow_strength: 1.0,
            sky_lux: 18_000.0,
            night_stars: [0.0; 4],
            time: 0.0,
            ev100: 14.0,
            auto_exposure: None,
            emissive_compensation: 0.0,
            emissive_ev100: 14.0,
            fx_white_floor: 1.0,
            fog_start: 140.0,
            fog_end: 750.0,
            fog_density: 0.0,
            fog_height_m: 0.0,
            fog_phase_g: 0.8,
            fog_scattering_albedo: Vec3::splat(0.9),
            fog_culling: true,
            contrast: 1.0,
            saturation: 1.0,
            lod_pixels: 1.0,
            shadow_distance_lod: 0.0,
            low_tier_shadow_m: 0.0,
            sun_camera_lod: 0.0,
            small_caster_texels: 0.0,
            gi: 1.0,
            indirect_fill_lux: 0.0,
            contact_occlusion: 1.0,
            reflection_occlusion: 1.0,
            traced_reflections: 1.0,
            near_shadows: 1.0,
            debug: 0.0,
            taa: 1.0,
            taa_blend: 0.1,
            taa_gamma: 1.5,
            alpha_cut: 0.42,
            grass_reference: 0.0,
            sharpen: 0.5,
            vignette: 0.0,
            grain: 0.0,
            aberration: 0.0,
            wetness: 0.0,
            snow: 0.0,
            volumetric: None,
            sun_bounce: 0.0,
            froxel_fog: None,
            sky_volume: None,
            water: crate::switches::WATER.on(),
            view_looks: Vec::new(),
        }
    }
}

/// Source visibility before HUD, transparency and reconstruction, per split viewport.
#[derive(Debug, Clone)]
pub struct VisibilityCapture {
    pub rect: [u32; 4],
    pub size: [u32; 2],
    pub ids: Vec<u8>,
    pub visible: Vec<[u32; 2]>,
}

impl VisibilityCapture {
    fn used_entries(ids: &[u8], entries: &[[u32;2]]) -> Result<Vec<[u32;2]>, String> {
        let count = ids.chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap()))
            .filter(|id|id & 0x80000000 == 0).max().map_or(0,|id|(id >> 7) as usize+1);
        Ok(entries.get(..count).ok_or("capture visibility index outside visible list")?.to_vec())
    }
}

/// Immutable GPU copies from one submitted frame. Only explicit feedback
/// captures allocate these buffers. Later frames may reuse all render targets.
pub struct PendingVisibility {
    rect: [u32; 4],
    size: [u32; 2],
    ids: wgpu::Buffer,
    visible: wgpu::Buffer,
    stride: u32,
}

impl PendingVisibility {
    fn stage(
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        view: &ViewRect,
        ids: &wgpu::Texture,
        visible: &wgpu::Buffer,
    ) -> Self {
        let stride = (ids.width() * 4).div_ceil(256) * 256;
        let buffer = |size| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("queued feedback readback"),
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let pixels = buffer(u64::from(stride) * u64::from(ids.height()));
        enc.copy_texture_to_buffer(
            ids.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &pixels,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(ids.height()),
                },
            },
            ids.size(),
        );
        let list = buffer(visible.size());
        enc.copy_buffer_to_buffer(visible, 0, &list, 0, list.size());
        Self {
            rect: [view.x, view.y, view.w, view.h],
            size: [ids.width(), ids.height()],
            ids: pixels,
            visible: list,
            stride,
        }
    }

    pub fn read(self, gpu: &Gpu) -> Result<VisibilityCapture, String> {
        let (send, recv) = std::sync::mpsc::channel();
        for buffer in [&self.ids, &self.visible] {
            let send = send.clone();
            buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                let _ = send.send(r);
            });
        }
        drop(send);
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e|e.to_string())?;
        for _ in 0..2 {
            recv.recv()
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
        }
        let pixels = self
            .ids
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let row = self.size[0] as usize * 4;
        let mut ids = Vec::with_capacity(row * self.size[1] as usize);
        for line in pixels.chunks_exact(self.stride as usize) {
            ids.extend_from_slice(&line[..row]);
        }
        drop(pixels);
        self.ids.unmap();
        let mapped = self
            .visible
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let entries: &[[u32; 2]] = bytemuck::cast_slice(&mapped);
        let visible = VisibilityCapture::used_entries(&ids, entries)?;
        drop(mapped);
        self.visible.unmap();
        Ok(VisibilityCapture {
            rect: self.rect,
            size: self.size,
            ids,
            visible,
        })
    }
}

struct FeedbackSubmission<'a> {
    show: &'a mut dyn FnMut(&wgpu::Texture) -> Result<(), String>,
    views: &'a mut Vec<PendingVisibility>,
}

/// One sun clipmap level's decision in a frame: whether its damage was
/// deferred (staggered outer level), whether it drew, and its projection's
/// translation (a change means the level scrolled).
#[derive(Clone,Copy,Debug,serde::Serialize)]
pub struct SunLevelLog {pub level:u32,pub deferred:bool,pub drawn:bool,pub force:bool,pub shift:[i32;2],pub origin:[f32;3]}
#[derive(Debug, Default, Clone)]
pub struct FrameStats {
    /// Experimental exact static/dynamic partition of the shared sun map.
    pub static_sun_cache: bool,
    pub static_sun_redrawn: bool,
    pub static_sun_reused: bool,
    pub static_sun_seed_bytes: u64,
    /// Incremental retained GPU resources: depth, owner lists and static
    /// cull/raster targets. Excludes the already-existing final sun target.
    pub static_sun_gpu_bytes: u64,
    pub static_sun_casters: u32,
    pub dynamic_sun_casters: u32,
    /// Retained static source selection, whether newly drawn or cached.
    pub static_sun_clusters: u32,
    pub static_sun_triangles: u32,
    /// Actual submitted vertices this frame; zero on a cache hit.
    pub static_sun_submitted_vertices: u64,
    pub dynamic_sun_clusters: u32,
    pub dynamic_sun_triangles: u32,
    pub sun_cache_guard_m: f32,
    pub sun_cache_guard_recentered: bool,
    /// Wind freeze radius in use (0 = off) and whether the frozen-tree static
    /// casters were re-pinned around the cameras this frame.
    pub wind_freeze_m: f32,
    pub wind_freeze_repinned: bool,
    pub shared_sun_extent_m: f32,
    pub shared_sun_texel_m: f32,
    /// One shared static source-alpha map, regardless of player count.
    pub world_terrain_visibility: bool,
    pub world_terrain_bytes: u64,
    /// CPU construction / submission only; not a GPU build-time measurement.
    pub world_terrain_setup_cpu_ms: f64,
    pub far_sun_cache_updated: bool,
    pub far_sun_extent_m: f32,
    pub far_sun_texel_m: f32,
    pub far_sun_lod_pixels: f32,
    pub far_sun_clusters: u32,
    pub far_sun_triangles: u32,
    pub far_sun_submitted_vertices: u64,
    pub foliage_sun_requested_pages: u32,
    pub foliage_sun_resident_pages: u32,
    pub foliage_sun_missing_pages: u32,
    pub foliage_sun_updated_pages: u32,
    /// CPU indexing/request work; excludes raster and GPU waits.
    pub foliage_sun_prepare_cpu_ms: f64,
    pub foliage_sun_index_rebuilt: bool,
    pub foliage_sun_revision: u32,
    pub foliage_sun_cache_bytes: u64,
    pub foliage_sun_clusters: u32,
    pub foliage_sun_triangles: u32,
    pub upscale: crate::upscale::UpscaleStatus,
    pub clusters: u32,
    pub triangles: u32,
    /// Actual vertex invocations submitted by the opaque cluster draws.
    /// Includes padding, excludes later glass/grass/volume passes.
    pub submitted_vertices: u64,
    pub shadow_submitted_vertices: u64,
    /// Live-grass instances whose opaque draw was already invisible.
    pub early_grass_rejects: u64,
    pub cluster_buckets: bool,
    pub early_grass_cull: bool,
    /// Optional compact per-view owner list before unchanged cluster selection.
    pub instance_broadphase: bool,
    /// Current-pose spatial groups before camera instance/cluster selection.
    pub instance_groups: bool,
    pub sun_instance_groups: bool,
    pub headlight_instance_groups: bool,
    /// Conservative shared mesh-cluster BVH; independent of owner grouping.
    pub cluster_traversal: bool,
    /// Current-frame two-phase occlusion, never applied to shadows.
    pub occlusion: bool,
    pub shadow_clusters: u32,
    pub shadow_triangles: u32,
    /// Subset of total shadow work spent on the per-view near maps.
    pub near_shadow_clusters: u32,
    pub near_shadow_triangles: u32,
    /// Per view: bit mask of rebuilt forest levels; zero is a cache hit.
    pub canopy_updated_levels: Vec<u32>,
    /// Per view: world voxel pitch of the three forest levels, in metres.
    pub canopy_pitch_m: Vec<[f32; 3]>,
    /// Per view: visible fraction of the sun above the camera's terrain horizon.
    /// Applies only to direct solar fog scattering, not diffuse sky illumination.
    pub camera_sun_visibility: Vec<f32>,
    /// GPU time per pass in ms, when the GPU has timestamps.
    pub gpu_ms: Vec<(&'static str, f64)>,
    /// For each requested composite-output pixel: (instance, cluster, triangle)
    /// or None for sky, a split-screen gap, or a point outside all views.
    pub visibility: Vec<VisibilityCapture>,
    pub picks: Vec<Option<(u32, u32, u32)>>,
}

/// cull.wgsl OCCLUDERS_ONLY: the foliage seed view draws only rigid opaque geometry.
const OCCLUDERS_ONLY:u32=128;
fn terrain_only_occluders()->bool {
    static ONLY:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ONLY.get_or_init(||crate::switches::FOLIAGE_OCCLUDERS.is("terrain"))
}
struct FoliageSeedTarget {
    targets:ViewTargets, depth:wgpu::TextureView, color:wgpu::TextureView,
    pyramid:crate::depth_pyramid::PyramidTarget,
}
struct FoliageSeedDepth {
    pyramid:crate::depth_pyramid::DepthPyramid,
    targets:std::sync::Mutex<Vec<FoliageSeedTarget>>,
}

#[derive(Clone)]
struct ViewTargets {
    /// Which of the frame's views this is, if it is one of them.
    eye: Option<usize>,
    uniform: wgpu::Buffer,
    foliage_selection: wgpu::Buffer,
    visible: wgpu::Buffer,
    /// Cull counters (COUNTER_BYTES at 0), then the draw args from ARGS (also
    /// the indirect draws), then from DRAW_MAP the bucket draw map: one
    /// storage binding for cull and one for raster (cull.wgsl CullDraw).
    counter: wgpu::Buffer,
    spatial_owners: wgpu::Buffer,
    instance_dispatch: Option<wgpu::Buffer>,
    cull_bind: wgpu::BindGroup,
    raster_bind: wgpu::BindGroup,
}

/// Identity and source geometry of one colour view in the last submitted frame.
/// This diagnostic is independent of internal target-pool slot numbering.
#[derive(Debug)]
pub struct VisibleClusterDiagnostic {
    pub frame_id: u64,
    pub render_sequence: u64,
    pub view_index: usize,
    pub view_count: u32,
    pub viewport: [u32; 4],
    pub input_size: [u32; 2],
    pub output_size: [u32; 2],
    pub camera: Camera,
    pub pairs: Vec<[u32; 2]>,
    pub categories: Option<[crate::geometry_diagnostics::Counts;6]>,
    /// Actual submitted per-volume [enabled, maximum mip, reserved, reserved]
    /// selection, read from this view's GPU buffer. Empty without foliage bindings.
    pub foliage_selection: Vec<[u32; 4]>,
}

struct ColorDiagnosticView {
    counter: wgpu::Buffer,
    visible: wgpu::Buffer,
    view: ViewRect,
    input_size: [u32; 2],
    visibility: Option<wgpu::Texture>,
    foliage_selection: wgpu::Buffer,
}
#[derive(Default)]
struct ColorDiagnostics {
    context: Option<crate::gpu_profile::Context>,
    views: Vec<ColorDiagnosticView>,
    owners: Option<std::sync::Arc<Vec<crate::scene::GeometryCategory>>>,
}
impl ColorDiagnostics {
    fn submitted(&mut self, context: crate::gpu_profile::Context, views: &[ViewRect],
        rendered: &[(ViewTargets, wgpu::Texture, wgpu::Texture, wgpu::Texture)],
        owners: Option<std::sync::Arc<Vec<crate::scene::GeometryCategory>>>) {
        debug_assert_eq!(views.len(), rendered.len());
        self.views.clear();
        self.views.extend(views.iter().zip(rendered).map(|(&view,(target,visibility,..))| ColorDiagnosticView {
            counter: target.counter.clone(), visible: target.visible.clone(), view,
            input_size: [visibility.width(),visibility.height()],
            visibility: owners.is_some().then(||visibility.clone()),
            foliage_selection: target.foliage_selection.clone(),
        }));
        self.context = Some(context);
        self.owners = owners;
    }
}

/// Explicit bounded native-only experiment. Never selected by a game setting.
/// The fixture must enclose all source grass, read publication status, and fail
/// if any brick is invalid. This is not a world streaming/fallback policy.
struct MeadowBrickFixture {
    field: crate::meadow_brick_field::MeadowBrickField,
    renderer: crate::vegetation_brick_render::VegetationBrickRenderer,
    lod_pixels: f32,
    generation: std::sync::atomic::AtomicU32,
    frozen: bool,
}

pub struct Renderer {
    terrain_shadow_sun: std::sync::Mutex<Option<Vec3>>,
    // Optional per-view roll for flight games. Empty preserves world-up cameras.
    camera_up_axes: std::sync::Mutex<Vec<Vec3>>,
    camera_projections: std::sync::Mutex<Vec<Mat4>>,
    resource_device: wgpu::Device,
    albedo_array: wgpu::Texture,
    albedo_encoding: crate::texture_stream::Encoding,
    /// Normal maps, then material maps (`material_maps`).
    normal_array: wgpu::Texture,
    /// Full texture chains still on their way (`Scene::texture_streaming`).
    texture_stream: Option<crate::texture_stream::Stream>,
    live_screens: Option<std::sync::Mutex<crate::screen_feed::LiveScreens>>,
    dents: Option<(usize, usize)>,
    dfao: Option<(usize, crate::dfao::Grid)>,
    irradiance_volume: Option<(usize, crate::irradiance_volume::Grid)>,
    irradiance_atlas: Option<crate::irradiance_volume::Atlas>,
    irradiance_slots_live: std::sync::atomic::AtomicU32,
    probe_visibility: Option<usize>,
    visibility_uploaded: std::sync::atomic::AtomicBool,
    sun_diagnostics: std::sync::Mutex<crate::shadow_diagnostics::State>,
    headlight_diagnostics: std::sync::Mutex<crate::shadow_diagnostics::State>,
    geometry_diagnostics: crate::geometry_diagnostics::State,
    debug_options: std::sync::Mutex<crate::debug_settings::DebugRenderOptions>,
    upscaling: std::sync::Mutex<Upscaling>,
    motion_blur: std::sync::Mutex<Option<crate::motion_blur::Resources>>,
    depth_of_field: std::sync::Mutex<Option<crate::depth_of_field::Resources>>,
    frame_time_ms: std::sync::atomic::AtomicU32,
    scene_bind: wgpu::BindGroup,
    cull_scene_bind: wgpu::BindGroup,
    far_cull_scene_bind: wgpu::BindGroup,
    foliage_cull_scene_bind: wgpu::BindGroup,
    voxel_scene_bind: wgpu::BindGroup,
    forest_lighting_bind: wgpu::BindGroup,
    voxel_scene_layout: wgpu::BindGroupLayout,
    meadow_brick_fixture: Option<MeadowBrickFixture>,
    shadow_scene_bind: wgpu::BindGroup,
    far_sun_scene_bind: wgpu::BindGroup,
    far_sun: crate::far_sun::Resources,
    foliage_sun_pages: crate::foliage_sun_pages::Resources,
    async_shadow_validation: Option<std::sync::Mutex<crate::shadow_validation::State>>,
    foliage_sun_scene_bind: wgpu::BindGroup,
    foliage_page_targets: std::sync::Mutex<Vec<(u32, ViewTargets)>>,
    world_visibility: crate::world_visibility::Resources,
    far_sun_targets: std::sync::Mutex<Option<ViewTargets>>,
    headlights: crate::headlights::Resources,
    tracks: crate::tracks::Resources,
    exhaust: crate::exhaust::ExhaustRenderer,
    wheel_particles: crate::wheel_particles::WheelParticles,
    headlight_state: std::sync::Mutex<Vec<crate::headlights::SpotLight>>,
    headlight_exclusions: std::sync::Mutex<Vec<(u32,u32)>>,
    local_light_state: std::sync::Mutex<Vec<crate::headlights::LocalLight>>,
    clustered: crate::clustered_lights::Resources,
    clustered_targets: std::sync::Mutex<Vec<ViewTargets>>,
    spot_falloff: std::sync::Mutex<Vec<f32>>,
    spot_softness: std::sync::Mutex<f32>,
    lighting_focus: std::sync::Mutex<Vec<Vec3>>,
    /// Metres of shared sun map around the focus; 0 uses the default (set_shadow_reach).
    shadow_reach: std::sync::Mutex<f32>,
    /// The fixed area the shared sun map covers, whatever the cameras do (set_sun_area).
    sun_area: std::sync::Mutex<Option<(Vec3, f32)>>,
    diagnostic_sun_focus: std::sync::Mutex<Vec<Vec3>>,
    legacy_light_lookahead: bool,
    headlight_targets: std::sync::Mutex<Vec<ViewTargets>>,
    instance_buffer: wgpu::Buffer,
    wind: crate::wind::WindRenderer,
    part_wind: Option<crate::part_wind::PartWindRenderer>,
    gpu_forest: Option<(crate::foliage_runtime::Runtime,u32)>,
    forest_snapshot_frozen: std::sync::atomic::AtomicBool,
    /// Diagnostic projection jitter override (temporal capture references).
    debug_jitter: std::sync::Mutex<Option<[f32; 2]>>,
    /// Armed flag and the copies of an armed frame (temporal_capture.rs).
    temporal_capture: std::sync::Mutex<(bool, Option<crate::temporal_capture::Capture>)>,
    foliage_seed_depth:Option<FoliageSeedDepth>,
    part_wind_lod: bool,
    aggregate_lod: Option<crate::aggregate_lod::Selector>,
    aggregate_lod_enabled: std::sync::atomic::AtomicBool,
    baked_animations: Option<crate::baked_animation::AnimationRenderer>,
    skinning: Option<crate::skinning::SkinningRenderer>,
    hair: Option<std::sync::Mutex<crate::humans::PlayerStrands>>,
    /// Topology, cluster table and skinned actor ranges for skinned motion.
    motion_geometry: (crate::topology::Topology, wgpu::Buffer, Vec<[u32; 3]>),
    motion_leaf_maps: crate::motion::LeafMaps,
    debris: Option<crate::debris::DebrisRenderer>,
    procedural_terrain: Option<crate::procedural_terrain::TerrainRenderer>,
    pub(crate) crowd: Option<crate::crowd::CrowdRenderer>,
    swarm: Option<crate::swarm::SwarmRenderer>,
    humans: std::sync::Mutex<Option<crate::humans::ReviewRenderer>>,
    fx: crate::fx::FxSlot,
    volumetric: crate::volumetric::VolumetricSlot,
    sky_volume: crate::sky_volume::SkyVolumeSlot,
    sprites: crate::sprites::SpriteSlot,
    gpu_particles: crate::gpu_particles::ParticleSlot,
    transparency: Option<crate::transparency::Transparency>,
    grass: Option<crate::grass::GrassRenderer>,
    meadow: Option<crate::meadow::MeadowRenderer>,
    meadow_substrate_enabled: bool,
    meadow_substrate_buffer: wgpu::Buffer,
    meadow_substrate_settings: crate::meadow_substrate::Uniform,
    grass_detail: crate::vegetation_detail::DistanceProfile,
    spatial_vegetation_aa: bool,
    far_grass: Option<crate::far_grass::FarGrassRenderer>,
    voxel_forest: Option<crate::voxel_forest::VoxelRenderer>,
    foliage_world: Option<crate::foliage_world_render::WorldRenderer>,
    source_replacement: Option<crate::source_replacement::Selector>,
    source_readiness: Option<wgpu::Buffer>,
    foliage_world_enabled: std::sync::atomic::AtomicBool,
    foliage_world_valid: std::sync::atomic::AtomicBool,
    foliage_world_error_pixels: f32,
    foliage_representations: Vec<crate::foliage_representation::Binding>,
    foliage_representation_policy: crate::foliage_representation::Policy,
    foliage_planners: std::sync::Mutex<Vec<crate::foliage_representation::ViewPlanner>>,
    /// Per view: size, visibility, depth and HDR targets reused across frames.
    #[allow(clippy::type_complexity)]
    view_targets: std::sync::Mutex<Vec<Option<((u32, u32), wgpu::Texture, wgpu::Texture, wgpu::Texture)>>>,
    /// Per view: the gi, view light, TAA and tone uniforms, rewritten each frame.
    view_uniforms: std::sync::Mutex<Vec<[Option<wgpu::Buffer>; 5]>>,
    frame_resources: std::sync::Mutex<Vec<FrameResources>>,
    output_view: std::sync::Mutex<resource_cache::TextureViews<1>>,
    shadow_view: std::sync::Mutex<resource_cache::TextureViews<1>>,
    volume_view_layout: wgpu::BindGroupLayout,
    cull: VbOnly<wgpu::ComputePipeline>,
    split_sun_cull: Option<(wgpu::ComputePipeline, wgpu::ComputePipeline)>,
    compact_cull: Option<(wgpu::ComputePipeline, wgpu::ComputePipeline, wgpu::ComputePipeline)>,
    spatial_cull: Option<(wgpu::ComputePipeline, wgpu::ComputePipeline, wgpu::ComputePipeline)>,
    cached_sun_cull: Option<(wgpu::ComputePipeline,wgpu::ComputePipeline)>,
    sun_spatial_cull: Option<(wgpu::ComputePipeline, wgpu::ComputePipeline, wgpu::ComputePipeline)>,
    headlight_spatial_cull: Option<(wgpu::ComputePipeline, wgpu::ComputePipeline, wgpu::ComputePipeline)>,
    instance_groups: crate::cull_groups::Resources,
    receiver_demand: crate::receiver_shadow_demand::Resources,
    meadow_receivers: Option<crate::meadow_shadow_receivers::MeadowReceivers>,
    cluster_traversal: crate::cluster_traversal::Resources,
    finalize: VbOnly<wgpu::ComputePipeline>,
    scatter: VbOnly<wgpu::ComputePipeline>,
    prepare_tree_phase: Option<wgpu::ComputePipeline>,
    recover_tree_clusters:Option<wgpu::ComputePipeline>,
    occlusion: crate::occlusion::Resources,
    cluster_buckets: bool,
    simple_lighting: bool,
    /// Full explosions whatever the shading ([`Renderer::set_full_explosions`]).
    full_explosions: bool,
    compact_shade_scene: Option<wgpu::BindGroup>,
    sharp_sprites: bool,
    fx_over_sprites: bool,
    simple_cull: bool,
    small_cluster_vertices:u32,
    minimal_forward: Option<std::sync::Mutex<crate::forward::Forward>>,
    /// Procedural terrain and sky for devices below 16 storage buffers per stage.
    portable: Option<std::sync::Mutex<crate::portable::Portable>>,
    direct_bounds: Option<std::sync::Mutex<crate::direct_draw::Bounds>>,
    raster_large_first: bool,
    early_grass_cull: bool,
    raster: VbOnly<wgpu::RenderPipeline>,
    raster_depth: VbOnly<wgpu::RenderPipeline>,
    broadcast_raster: Option<wgpu::RenderPipeline>,
    broadcast_view: std::sync::OnceLock<ViewTargets>,
    /// Opaque twins of the pipelines above (no `discard`), when cull splits
    /// opaque from masked clusters (`RASTER_SPLIT`). Order: colour, depth,
    /// sun receiver plane depth, far sun depth.
    raster_opaque: Option<[Option<wgpu::RenderPipeline>;4]>,
    /// Opt-in sun receiver-plane experiment; headlights retain their old bias.
    raster_sun_depth: Option<wgpu::RenderPipeline>,
    raster_cached_sun:Option<wgpu::RenderPipeline>,
    shadow_damage:std::sync::Mutex<Option<crate::shadow_damage::Damage>>,
    legacy_shadow_wind:bool,
    /// Whole-tree wind moved its casters since the clipmap last drew them.
    swayed:std::sync::atomic::AtomicBool,
    /// The other half of the close clipmap levels still has last frame's sway to draw.
    sway_owed:std::sync::atomic::AtomicBool,
    close_caster_changes: Option<std::sync::Mutex<CloseCasterChanges>>,
    swaying_casters: Option<std::sync::Mutex<SwayingCasters>>,
    /// Graphics::shadows_follow_movers.
    shadows_follow_movers: bool,
    /// KERN_SUN_CLIPMAP in a scene that supports it (sun_clipmap_requested).
    sun_clipmap:bool,
    /// Alpha cut and LOD the cached clipmap levels were drawn with.
    clipmap_policy:std::sync::Mutex<Option<(u32,u32,u32,u32)>>,
    /// Last frame's sun clipmap levels of view 0: requested, drawn and their
    /// projection (diagnostic; terrain_fly --dump-cut).
    clipmap_log:std::sync::Mutex<Vec<SunLevelLog>>,
    /// First clipmap level per view (clipmap_base), kept between frames.
    clipmap_bases:std::sync::Mutex<Vec<usize>>,
    /// Half extents of the levels each view's retained clipmap depth was
    /// drawn with (empty while the clipmap is off): a level whose extent
    /// survives a change of the first level keeps its depth under a new index.
    clipmap_extents:std::sync::Mutex<Vec<[f32;NEAR_LEVELS_MAX]>>,
    /// Coarse cached source maps must not shift steep leaf casters by metres.
    raster_far_sun_depth: Option<wgpu::RenderPipeline>,
    /// Clustered shadow tiles with their reflective shadow maps.
    raster_rsm: Option<wgpu::RenderPipeline>,
    /// The live bounce of clustered lights (rsm.rs): its gather, per-view
    /// targets, and the surface voxels in aux (offset, words) once uploaded.
    rsm_gather: Option<crate::rsm::Pipelines>,
    /// Froxel fog: its injection (compiled with shade) and per-view volumes.
    fog_inject: Option<wgpu::ComputePipeline>,
    split_shade: Option<SplitShade>,
    split_full_shade: Option<SplitFullShade>,
    froxels: VbOnly<std::sync::Mutex<crate::froxel_fog::FroxelVolumes>>,
    /// Live reflection probes (reflection_probes.rs): their cube arrays, and
    /// the capture view's cull and raster targets.
    probes: crate::reflection_probes::Probes,
    probe_view: std::sync::OnceLock<Vec<ViewTargets>>,
    /// The full split's group 3 for a probe face (surface, terms, light),
    /// when captures run the split ([`Self::unlit_split`]).
    probe_split: std::sync::OnceLock<[wgpu::BindGroup; 3]>,
    /// The fog of a reflection probe's capture, made for the first capture
    /// with fog; its layout and that of its group 3.
    probe_fog: std::sync::OnceLock<wgpu::ComputePipeline>,
    probe_fog_layout: (wgpu::PipelineLayout, wgpu::BindGroupLayout),
    rsm: std::sync::Mutex<crate::rsm::Targets>,
    bounce_voxels: Option<(usize, crate::rsm::VoxelBounds)>,
    scene_voxels: std::sync::Mutex<Option<crate::rsm::SceneVoxels>>,
    voxels_uploaded: std::sync::atomic::AtomicBool,
    sun_scene_bounds: Option<std::sync::Mutex<crate::stability::SunSceneBounds>>,
    sun_guard_bounds: Option<std::sync::Mutex<crate::stability::SunSceneBounds>>,
    sun_cache_guard_m: f32,
    sun_cache_anchor: std::sync::Mutex<crate::static_sun::GuardedAnchor>,
    /// `KERN_WIND_FREEZE=start,end`: trees past `end` from every camera stand
    /// still; with the static sun cache and a guard they are cached casters.
    wind_freeze: std::sync::Mutex<Option<crate::wind::WindFreeze>>,
    /// Camera positions the frozen-tree partition was pinned around.
    wind_freeze_pin: std::sync::Mutex<Option<(f32, Vec<Vec3>)>>,
    sun_terrain_error: bool,
    sun_surface_source: bool,
    camera_sun_occlusion: bool,
    /// The one-kernel shade (`shade`, `shade_compact` or `shade_simple`),
    /// made with the renderer unless the full split serves every frame
    /// (KERN_SPLIT_UNLIT); then on first use ([`Self::shade_pipeline`]).
    shade: std::sync::OnceLock<wgpu::ComputePipeline>,
    shade_entry: &'static str,
    /// Coarse shading at the edge of a headset's view: its kernel, and the
    /// tangent of the angle it starts at ([`Self::set_edge_shading`]).
    shade_edge: Option<(wgpu::ComputePipeline, f32)>,
    /// What a headset's lens hides of each view ([`Self::set_lens_mask`]).
    lens_mask: Option<crate::lens_mask::LensMask>,
    /// The full split serves frames without local lights too
    /// (KERN_SPLIT_UNLIT, decided with the renderer).
    unlit_split: bool,
    /// Sky tiles (off by default, KERN_SKY_TILES=1: slower on an RTX 5070 Ti, shade 1.74 vs 1.56 ms at 4K x4): `shade_classify` writes
    /// the sky of 8x8 tiles without geometry and lists the rest, and `shade`
    /// runs indirectly over the listed tiles only. Same image either way.
    sky_tiles: bool,
    shade_classify: VbOnly<wgpu::ComputePipeline>,
    /// Shade binding 18 without rasterized voxels: no voxel in front.
    voxel_depth_fallback: wgpu::TextureView,
    /// Rasterized voxels draw into the scene's visibility buffer and shade
    /// lights them from their surface (binding 20); stand-in without.
    voxel_surface: bool,
    voxel_surface_fallback: wgpu::TextureView,
    /// Bound as the reflection history when there is none (traced reflections off).
    history_fallback: wgpu::TextureView,
    /// KERN_TRACED_REFLECTIONS=0 turns traced reflections off.
    traced_reflections: bool,
    /// shade_voxels (KERN_VOXEL_PASS=1): voxel pixels in their own pass.
    voxel_pass: Option<wgpu::ComputePipeline>,
    /// shade for procedural terrain pixels only (SHADE_CLASS 1); `shade`
    /// then lights everything else (2).
    terrain_shade: Option<wgpu::ComputePipeline>,
    /// The one-kernel shade runs per class: terrain, then the rest
    /// (KERN_SHADE_CLASSES).
    shade_classes: bool,
    /// Constants of the shade pipelines with their diagnostics, and those
    /// pipelines (shade, terrain shade), built the first time
    /// Lighting::debug asks for a component view.
    diagnostic_constants: Vec<(&'static str, f64)>,
    shade_diagnostic: std::sync::OnceLock<(wgpu::ComputePipeline, Option<wgpu::ComputePipeline>)>,
    /// shade and shade terrain without spot and local lights
    /// (FEATURE_LOCAL_LIGHTS off), built the first frame that has none: about
    /// 0.5 ms less shading at 2296x1440 on an M5 Pro (fewer registers).
    /// Shade pipelines without the local light loop, built on a worker thread
    /// the first time a frame has no lights; frames use the full pipelines
    /// until they are ready, so a cold shader compile never stalls a frame.
    /// Procedural terrain style blocks with whether their pipelines kept
    /// region ground and roads (update_materials must not turn either on).
    field_features: (Vec<usize>, bool, bool),
    shade_unlit: std::sync::Mutex<Option<std::sync::Arc<std::sync::OnceLock<UnlitShade>>>>,
    /// What each step of the shading passes costs ([`Self::set_shade_stages`]).
    shade_stages: crate::shade_stages::ShadeStages,
    /// Coarse terrain material (shade.wgsl terrain_coarse; KERN_TERRAIN_COARSE=0
    /// turns it off), its half-resolution target per view, the stand-in
    /// bound while it is written, and its output layout.
    terrain_coarse: Option<wgpu::ComputePipeline>,
    terrain_coarse_targets: std::sync::Mutex<Vec<Option<(wgpu::Texture, wgpu::TextureView)>>>,
    terrain_coarse_fallback: wgpu::TextureView,
    terrain_coarse_layout: wgpu::BindGroupLayout,
    /// Group 2 of the coarse terrain pass, which writes through group 3.
    empty_bind: wgpu::BindGroup,
    /// Bakes each changed canopy level's sky transmittance into the canopy
    /// texture, so shading reads it instead of marching per pixel
    /// (`KERN_SKY_VIS_CACHE=0` keeps the per-pixel march).
    sky_vis_bake: Option<SkyVisBake>,
    /// Light from sunlit spots; made when a frame first asks for it.
    sun_bounce: Option<SunBounce>,
    /// Per view: tile list (count first) and the indirect dispatch
    /// arguments copied from it (a buffer cannot be storage and indirect in
    /// one dispatch).
    shade_tiles: std::sync::Mutex<Vec<Option<(wgpu::Buffer, wgpu::Buffer)>>>,
    /// Kept to rebuild `shade` when its source changes on disk.
    shade_pl: wgpu::PipelineLayout,
    fog_inject_pl: wgpu::PipelineLayout,
    fog_out_layout: wgpu::BindGroupLayout,
    shade_text: String,
    /// The game-free text the classify, rsm and fog kernels may use, when
    /// it differs from `shade_text` (reload compares both), and which
    /// override constants each shade-module entry reads.
    shade_game_free: crate::shaders::GameFree,
    /// The override constants of the shade module's pipelines, before each
    /// is cut to what its entry reads ([`crate::shaders::GameFree::constants`]).
    shade_constants: Vec<(&'static str, f64)>,
    style_lighting: Option<String>,
    style_finish: Option<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
    shader_wind_text: String,
    shader_generation: u64,
    /// Unique per renderer: a [`ShaderReload`] begun on another renderer
    /// is never committed to this one.
    renderer_id: u64,
    shade_features: crate::shade_features::ShadeFeatures,
    cpu_spans: Option<crate::cpu_spans::Collector>,
    /// No foliage instance, forest field or heightfield: GI rays cannot be
    /// attenuated, so sky, reflection and sun-fallback marches are skipped
    /// (exactly 1). Foliage cannot be added later without a rebuild.
    empty_gi_volume: bool,
    scene_tables: crate::scene_tables::SceneTables,
    car_material_count: usize,
    /// The scene's materials, rewritable with [`Renderer::update_materials`].
    materials: wgpu::Buffer,
    material_count: usize,
    tone: VbOnly<wgpu::ComputePipeline>,
    bloom: VbOnly<crate::bloom::Bloom>,
    reflection_mips: VbOnly<crate::reflection_mips::ReflectionMips>,
    sssr: VbOnly<crate::sssr::Sssr>,
    light_shapes: crate::light_shapes::LightShapes,
    auto_exposure: crate::auto_exposure::AutoExposureGpu,
    hdr_target: std::sync::Mutex<crate::hdr::HdrTarget>,
    shade_layout: wgpu::BindGroupLayout,
    tone_layout: wgpu::BindGroupLayout,
    view_cull_layout: wgpu::BindGroupLayout,
    view_raster_layout: wgpu::BindGroupLayout,
    instances: u32,
    sky_view: wgpu::TextureView,
    sky_backdrop: bool,
    sky_sh: [[f32; 4]; 9],
    sky_horizon: Vec3,
    sky_scale: f32,
    sky_limit: f32,
    sky_rotation: f32,
    shadow_samp: wgpu::Sampler,
    canopies: std::sync::Mutex<Vec<crate::canopy::CanopyClipmap>>,
    instance_flags: std::sync::Mutex<Vec<u32>>,
    foliage_revision: std::sync::atomic::AtomicU64,
    density_sampler: wgpu::Sampler,
    solid_count: u32,
    heightfield: wgpu::TextureView,
    hf: crate::scene::Heightfield,
    query: Option<(wgpu::QuerySet, wgpu::Buffer, wgpu::Buffer)>,
    async_gpu_profile: std::sync::Mutex<crate::gpu_profile::Profiler>,
    profile_sequence: std::sync::atomic::AtomicU64,
    profile_frame_id: std::sync::atomic::AtomicU64,
    startup_profile: Option<crate::startup_profile::StartupProfile>,
    taa: VbOnly<wgpu::ComputePipeline>,
    taa_layout: wgpu::BindGroupLayout,
    clamp_samp: wgpu::Sampler,
    history: std::sync::Mutex<Vec<Option<History>>>,
    frame: std::sync::atomic::AtomicU32,
    shadow_cache: std::sync::Mutex<Option<ShadowCache>>,
    static_sun: Option<std::sync::Mutex<crate::static_sun::StaticSun>>,
    cull_tables: crate::cull_tables::CullTables,
    static_sun_targets: std::sync::Mutex<Option<ViewTargets>>,
    reuse_sun_texture: bool,
    zero_sun_fast_path: bool,
    shadow_extent: std::sync::Mutex<f32>,
    near_shadows: std::sync::Mutex<Vec<NearShadow>>,
    shadow_capacity: u32,
    cluster_views: std::sync::Mutex<Vec<ViewTargets>>,
    color_diagnostics: std::sync::Mutex<ColorDiagnostics>,
}

#[derive(Clone, Copy)]
enum RasterPass { Color, Broadcast, Sun, SunStatic(u32), SunStrip(u32), SunDynamic(u32), FarSun, FoliagePage, Headlight }

/// A shadow raster into one tile of a layer (clustered light shadows):
/// texel rectangle (x, y, size), and whether its passes are timed.
#[derive(Clone, Copy)]
struct RasterTile { rect: [u32; 3], timed: bool }

/// Cull draw records: four opaque (or all) draws and their starts, then
/// four masked draws and their starts (cull.wgsl `args`).
const ARGS_BYTES: u64 = 40 * 4;
/// Where the draw args and the bucket draw map start in ViewTargets::counter
/// (cull.wgsl CullDraw).
const ARGS: u64 = crate::occlusion::COUNTER_BYTES;
const DRAW_MAP: u64 = 512;

fn raster_bucket_order(bucketed:bool,large_first:bool,kind:RasterPass)->&'static [u64] {
    if !bucketed {return &[0];}
    // Size-order experiment, NOT material classification. All indirect
    // records/visible IDs stay unchanged; exact-depth first-writer ties may
    // change in the colour view. Shadow/lamp/page order is never altered.
    if large_first && matches!(kind,RasterPass::Color) {&[3,2,1,0]} else {&[0,1,2,3]}
}

/// How many leading views are where they were last frame, so that what is
/// kept per view still belongs to them. One view and several differ in
/// how each is drawn: then none.
fn kept_views(last: &[(u32, u32, u32, u32)], now: &[(u32, u32, u32, u32)]) -> usize {
    if (last.len() > 1) != (now.len() > 1) { return 0; }
    last.iter().zip(now).take_while(|(a, b)| a == b).count()
}

#[cfg(test)]
#[test]
fn views_keep_their_history_beside_one_that_comes_and_goes() {
    let (left, right, feed) = ((0, 0, 100, 90), (100, 0, 100, 90), (200, 0, 32, 24));
    assert_eq!(kept_views(&[left, right], &[left, right]), 2);
    assert_eq!(kept_views(&[left, right], &[left, right, feed]), 2);
    assert_eq!(kept_views(&[left, right, feed], &[left, right]), 2);
    assert_eq!(kept_views(&[left, right, feed], &[left, right, (200, 0, 64, 48)]), 2);
    assert_eq!(kept_views(&[left], &[left, right]), 0, "one view is drawn differently");
    assert_eq!(kept_views(&[left, right], &[(0, 0, 50, 45), right]), 0);
}

/// Share of the shared sun map's half extent that shades in full; past it the
/// coarse distant visibility takes over. Round the views that starts early, to
/// hide the seam; a fixed area (set_sun_area) is in full up to its radius.
const SHARED_SUN_FADE: f32 = 0.45;
const SUN_AREA_FADE: f32 = 0.9;

fn resolve_lighting_focus(views:&[ViewRect], requested:&[Vec3])->Result<Vec<Vec3>,String> {
    if !requested.is_empty() && requested.len()!=views.len() {
        return Err(format!("{} lighting receivers for {} views",requested.len(),views.len()));
    }
    let points=if requested.is_empty(){views.iter().map(|v|v.cam.pos).collect()} else {requested.to_vec()};
    if points.iter().any(|p|!p.is_finite()) {return Err("nonfinite lighting receiver".into());}
    Ok(points)
}

/// How many frames the next still sun map is spread over (static_sun.rs
/// Ahead): KERN_STILL_SUN_STRIPS, 1 draws every map whole in one frame.
fn still_sun_strips() -> u32 {
    static STRIPS: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *STRIPS.get_or_init(|| crate::switches::STILL_SUN_STRIPS.parse::<u32>().unwrap_or(4).clamp(1, 16))
}

/// Metres the cameras can still go before one is more than the guard from
/// where the still trees were pinned.
fn pin_slack(pinned: &[Vec3], cameras: &[Vec3], guard_m: f32) -> f32 {
    if pinned.len() != cameras.len() { return -1.0; }
    guard_m - pinned.iter().zip(cameras).map(|(a, b)| glam::Vec2::new(a.x - b.x, a.z - b.z).length()).fold(0.0, f32::max)
}

/// For each view the first view with the same lighting receiver: that one
/// draws the sun maps both read. Every view its own when not `shared`.
fn sun_map_owners(focus:&[Vec3], shared:bool)->Vec<usize> {
    (0..focus.len()).map(|v|if shared {focus.iter().position(|p|*p==focus[v]).unwrap_or(v)} else {v}).collect()
}

pub(crate) fn storage(read_only: bool) -> wgpu::BindingType {
    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None }
}

fn uniform() -> wgpu::BindingType {
    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }
}

fn layout_entries(entries: &[(u32, wgpu::BindingType)]) -> Vec<wgpu::BindGroupLayoutEntry> {
    let all = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE;
    // Writable bindings are for compute only (vertex stages cannot write).
    let writable = |ty: &wgpu::BindingType| matches!(ty, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, .. } | wgpu::BindingType::StorageTexture { .. });
    entries
        .iter()
        .map(|(b, ty)| wgpu::BindGroupLayoutEntry { binding: *b, visibility: if writable(ty) { wgpu::ShaderStages::COMPUTE } else { all }, ty: *ty, count: None })
        .collect()
}

/// `shade.wgsl` `bake_sky_visibility`: its own group 1 (heightfield, gi,
/// canopy texture and sampler) and group 3 (scratch level, level index).
struct SkyVisBake {
    pipeline: wgpu::ComputePipeline,
    inputs: wgpu::BindGroupLayout,
    output: wgpu::BindGroupLayout,
    levels: [wgpu::Buffer; 3],
}

/// The scene bind group's bindings (group 0 of shade and the passes that
/// light like it).
fn scene_layout_bindings() -> Vec<(u32, wgpu::BindingType)> {
    let tex_array = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false };
    vec![
                (0, storage(true)),
                (3, storage(true)),
                (4, storage(true)),
                (5, storage(true)),
                (6, tex_array),
                (7, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                (9, tex_array),
                (10, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                (12, storage(true)),
                (13, uniform()),
                (14, wgpu::BindingType::Texture { sample_type:wgpu::TextureSampleType::Float {filterable:false},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false }),
                (15, wgpu::BindingType::Texture { sample_type:wgpu::TextureSampleType::Float {filterable:false},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false }),
                (16, wgpu::BindingType::Texture { sample_type:wgpu::TextureSampleType::Float {filterable:false},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false }),
                (17, uniform()),
                (18, wgpu::BindingType::Texture {sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2Array,multisampled:false}),
                (20, wgpu::BindingType::Texture {sample_type:wgpu::TextureSampleType::Float {filterable:false},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}),
                (21, wgpu::BindingType::Texture {sample_type:wgpu::TextureSampleType::Sint,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}),
                (22, uniform()),
                (23, wgpu::BindingType::Texture {sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2Array,multisampled:false}),
                (25, uniform()),
                (27, uniform()),
                (28, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (29, storage(true)),
                (30, tex_array),
    ]
}

// Resources used by shade_compact and classify on WebGPU baseline devices.
// Keep the same visibility buffer, directional shadows and forest geometry.
const COMPACT_SHADE_SCENE: &[u32] = &[0,3,4,5,6,7,9,12,17,18,22,23,25];
const COMPACT_SHADE_VIEW: &[u32] = &[0,1,2,3,4,5,6,7,8,10,11,13,14,15,16];

fn shade_subset<'a,T:Clone>(bindings:&'a [(u32,T)], compact:bool, used:&[u32]) -> std::borrow::Cow<'a,[(u32,T)]> {
    if compact { bindings.iter().filter(|(id,_)| used.contains(id)).cloned().collect::<Vec<_>>().into() }
    else { bindings.into() }
}

/// Shade's per-view bindings (group 1).
fn shade_layout_bindings() -> Vec<(u32, wgpu::BindingType)> {
    vec![
                (0, uniform()),
                (1, storage(true)),
                (2, uniform()),
                (3, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (4, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (5, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (6, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                (7, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (8, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 }),
                (10, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (11, uniform()),
                (13, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false }),
                (14, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                (15, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }),
                (16, storage(false)),
                (18, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (19, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (20, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (21, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (22, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba32Uint, view_dimension: wgpu::TextureViewDimension::D2 }),
                // Reflective shadow maps (rsm.wgsl): the tiles' surfaces, the gather's
                // output, last frame's gather, and the gather shade reads.
                (23, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }),
                (24, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 }),
                (25, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (26, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                // Reflection probes (reflection_probes.rs), prefiltered.
                (27, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::CubeArray, multisampled: false }),
                // Froxel fog (froxel_fog.wgsl): last frame's cells, the
                // integrated volume shade reads (the cells it writes are
                // fog_inject's own group 3, `fog_out_bindings`).
                (29, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false }),
                (30, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false }),
    ]
}

/// Sampled textures shade's pipeline layout binds in its busiest stage:
/// scene (group 0) and view (group 1) as `layout_entries` gives them
/// visibility (group 2, the clustered light grid, is a uniform). A device
/// must offer this many per stage for the full renderer
/// (`portable::needed`); WebGPU counts every texture a layout makes visible
/// to a stage, used or not.
pub(crate) fn shade_sampled_textures() -> u32 {
    let mut scene = layout_entries(&scene_layout_bindings());
    for entry in &mut scene { if entry.binding == 29 { entry.visibility = wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE; } }
    let all: Vec<wgpu::BindGroupLayoutEntry> = scene.into_iter().chain(layout_entries(&shade_layout_bindings())).collect();
    [wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT, wgpu::ShaderStages::COMPUTE].iter()
        .map(|&stage| all.iter().filter(|e| e.visibility.contains(stage) && matches!(e.ty, wgpu::BindingType::Texture { .. })).count() as u32)
        .max().unwrap_or(0)
}

/// Sampled textures the glass pass's fragment stage sees (transparency.rs):
/// the scene group's, its view group's and, when glass refracts, the
/// refraction group's three.
pub(crate) fn transparency_sampled_textures(refraction: bool) -> u32 {
    let is_texture = |ty: &wgpu::BindingType| matches!(ty, wgpu::BindingType::Texture { .. });
    let scene = layout_entries(&scene_layout_bindings()).iter().filter(|e| e.visibility.contains(wgpu::ShaderStages::FRAGMENT) && is_texture(&e.ty)).count();
    let view = crate::transparency::view_bindings(false).iter().filter(|(_, ty)| is_texture(ty)).count();
    (scene + view) as u32 + if refraction { 3 } else { 0 }
}

pub(crate) fn glass_sampled_textures() -> u32 { transparency_sampled_textures(false) }

fn storage_3d_out(binding: u32) -> (u32, wgpu::BindingType) {
    (binding, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D3 })
}

/// Group 3 of `terrain_coarse` (shade.wgsl): the coarse terrain it writes.
fn terrain_coarse_out_bindings() -> Vec<(u32, wgpu::BindingType)> {
    vec![(32, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba32Uint, view_dimension: wgpu::TextureViewDimension::D2 })]
}

/// Group 3 of `fog_inject` (froxel_fog.wgsl): the cells it writes. Its own
/// group, so that shade's view group does not carry a storage texture that
/// only the fog writes.
fn fog_out_bindings() -> Vec<(u32, wgpu::BindingType)> { vec![storage_3d_out(28)] }

/// Group 3 of `shade_probe_fog` (shade.wgsl): the lit face it goes over.
fn probe_fog_bindings() -> Vec<(u32, wgpu::BindingType)> {
    vec![(41, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false })]
}

/// Group 3 of `sun_bounce_inject` and `sun_bounce_gather` (sun_bounce.wgsl).
fn sun_bounce_bindings() -> Vec<(u32, wgpu::BindingType)> { vec![(35, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }), storage_3d_out(36)] }
/// The grid's cells and its bytes (sun_bounce.wgsl: 1 m and 2 m cells, two words each).
const SUN_BOUNCE_GRID: [u32; 3] = [64, 24, 64];
const SUN_BOUNCE_BYTES: u64 = (64 * 24 * 64 + 32 * 12 * 32) * 8;
struct SunBounce { inject: wgpu::ComputePipeline, gather: wgpu::ComputePipeline, layout: wgpu::BindGroupLayout, cells: wgpu::Buffer }

/// Groups 1 and 3 of `bake_sky_visibility` (shade.wgsl).
fn sky_vis_bindings() -> [Vec<(u32, wgpu::BindingType)>; 2] {
    [vec![
        (10, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
        (11, uniform()),
        (13, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false }),
        (14, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
    ], vec![storage_3d_out(30), (31, uniform())]]
}

/// Every compute pipeline layout built from shade's module, by its groups'
/// bindings (the clustered light group, 2, holds buffers only).
#[cfg(test)]
fn shade_compute_layouts() -> Vec<(&'static str, Vec<Vec<(u32, wgpu::BindingType)>>)> {
    let [sky_in, sky_out] = sky_vis_bindings();
    vec![
        ("shade, classify, rsm, voxels", vec![scene_layout_bindings(), shade_layout_bindings()]),
        ("terrain coarse", vec![scene_layout_bindings(), shade_layout_bindings(), vec![], terrain_coarse_out_bindings()]),
        ("fog inject", vec![scene_layout_bindings(), shade_layout_bindings(), vec![], fog_out_bindings()]),
        ("probe fog", vec![scene_layout_bindings(), shade_layout_bindings(), vec![], probe_fog_bindings()]),
        ("sun bounce", vec![scene_layout_bindings(), shade_layout_bindings(), vec![], sun_bounce_bindings()]),
        ("bake sky visibility", vec![vec![], sky_in, vec![], sky_out]),
    ]
}

/// The most storage textures any of shade's pipeline layouts makes visible
/// to one stage. WebGPU counts every one a layout binds, used or not;
/// wgpu's default (and portable) limit is 4.
#[cfg(test)]
pub(crate) fn shade_storage_textures() -> u32 {
    shade_compute_layouts().iter().flat_map(|(_, groups)| {
        let all: Vec<wgpu::BindGroupLayoutEntry> = groups.iter().flat_map(|g| layout_entries(g)).collect();
        [wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT, wgpu::ShaderStages::COMPUTE].map(|stage|
            all.iter().filter(|e| e.visibility.contains(stage) && matches!(e.ty, wgpu::BindingType::StorageTexture { .. })).count() as u32)
    }).max().unwrap_or(0)
}

fn layout(gpu: &Gpu, label: &str, entries: &[(u32, wgpu::BindingType)]) -> wgpu::BindGroupLayout {
    let e = layout_entries(entries);
    gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries: &e })
}

fn buffer(gpu: &Gpu, label: &str, data: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    // Storage bindings cannot be empty.
    let pad = [0u8; 16];
    gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: if data.is_empty() { &pad } else { data }, usage })
}

fn bind(gpu: &Gpu, layout: &wgpu::BindGroupLayout, entries: &[(u32, wgpu::BindingResource)]) -> wgpu::BindGroup {
    let e: Vec<_> = entries.iter().map(|(b, r)| wgpu::BindGroupEntry { binding: *b, resource: r.clone() }).collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &e })
}

/// Textures as one array with mips, all resized to `size`. Layers without
/// an image get `fill`. Cut-out albedo keeps its alpha-test coverage per mip.
/// Mips are built on all cores, then encoded (texture_stream.rs). Layers
/// marked in `tail` get only their mips from `texture_stream::TAIL` down;
/// the stream fills the rest later.
/// [`texture_array_built`], reused in a browser when the same scene's
/// renderer is made again (the room switching to its full lighting rebuilt
/// both arrays on the page's only thread: 0.2-0.3 s still on a Mac). One
/// array per label is kept; the key is the images (where they live, their
/// size and a sample of their pixels) and every setting.
/// GPU bytes the albedo and normal arrays may take together before a scene's
/// layers drop their top mips (see `texture_mip_bias`).
const TEXTURE_ARRAY_BUDGET: u64 = 1 << 30;

/// Bytes of a texture array with a full mip chain (a third more than the top level).
fn texture_array_bytes(layers: usize, size: u32, encoding: crate::texture_stream::Encoding) -> u64 {
    let texel = match encoding { crate::texture_stream::Encoding::Rgba8 => 4, crate::texture_stream::Encoding::Bc7 => 1 };
    layers.max(1) as u64 * u64::from(size) * u64::from(size) * texel * 4 / 3
}

async fn texture_array(gpu: &Gpu, label: &'static str, images: &[Option<&image::RgbaImage>], size: u32, format: wgpu::TextureFormat, encoding: crate::texture_stream::Encoding, fill: [u8; 4], cutout_layers: &[crate::texture_cache::Cutout], tail: &[bool], profile: &mut crate::startup_profile::Trace) -> wgpu::Texture {
    #[cfg(target_arch = "wasm32")]
    {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (label, size, format, encoding as u8, fill, cutout_layers, tail, images.len()).hash(&mut h);
        for image in images {
            match image {
                None => 0u8.hash(&mut h),
                Some(i) => {
                    let raw = i.as_raw();
                    (raw.as_ptr() as usize, i.width(), i.height()).hash(&mut h);
                    for at in [0, raw.len() / 3, raw.len() / 2, raw.len() * 2 / 3, raw.len().saturating_sub(64)] { raw[at.min(raw.len())..(at + 64).min(raw.len())].hash(&mut h); }
                }
            }
        }
        let key = h.finish();
        thread_local! { static KEPT: std::cell::RefCell<Vec<(&'static str, u64, wgpu::Texture)>> = const { std::cell::RefCell::new(Vec::new()) }; }
        if let Some(t) = KEPT.with(|k| k.borrow().iter().find(|(l, k, _)| *l == label && *k == key).map(|(_, _, t)| t.clone())) { return t; }
        let t = texture_array_built(gpu, label, images, size, format, encoding, fill, cutout_layers, tail, profile).await;
        KEPT.with(|k| { let mut k = k.borrow_mut(); k.retain(|(l, _, _)| *l != label); k.push((label, key, t.clone())); });
        return t;
    }
    #[allow(unreachable_code)]
    texture_array_built(gpu, label, images, size, format, encoding, fill, cutout_layers, tail, profile).await
}

async fn texture_array_built(gpu: &Gpu, label: &'static str, images: &[Option<&image::RgbaImage>], size: u32, format: wgpu::TextureFormat, encoding: crate::texture_stream::Encoding, fill: [u8; 4], cutout_layers: &[crate::texture_cache::Cutout], tail: &[bool], profile: &mut crate::startup_profile::Trace) -> wgpu::Texture {
    let enabled=profile.enabled();
    let allocation_start=enabled.then(web_time::Instant::now);
    // A browser bakes on the page's one thread, where this pass took
    // over a second a cutout layer: it keeps the plain mips.
    let linear_cutout_rgb = !crate::switches::CUTOUT_LINEAR_RGB.off() && !cfg!(target_arch = "wasm32");
    let layers = images.len().max(1) as u32;
    let mips = size.ilog2() + 1;
    let compressed = encoding != crate::texture_stream::Encoding::Rgba8;
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: crate::texture_stream::gpu_format(format, encoding),
        // RENDER_ATTACHMENT: `screen::Screen` redraws live layers on the GPU
        // (never compressed: a scene with screen layers keeps RGBA8).
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST
            | if compressed { wgpu::TextureUsages::empty() } else { wgpu::TextureUsages::RENDER_ATTACHMENT },
        view_formats: &[],
    });
    let allocation_cpu_ms=crate::startup_profile::elapsed(allocation_start);
    let cache=crate::texture_cache::Cache::from_env();
    let chain = |src: Option<&image::RgbaImage>, cutout: crate::texture_cache::Cutout, layer:usize| {
        let tail_only = tail.get(layer).copied().unwrap_or(false);
        let size = if tail_only { crate::texture_stream::TAIL.min(size) } else { size };
        let settings=crate::texture_cache::Settings{size,format,fill,cutout,linear_cutout_rgb};
        let total=enabled.then(web_time::Instant::now);
        let mut cache_profile=crate::startup_profile::TextureCacheProfile::default();
        let source_size=src.map_or([0,0],|s|[s.width(),s.height()]);
        if let Some(out)=crate::texture_stream::cached_blocks(cache.key_of(src,settings),size,encoding,&cache) {
            cache_profile.enabled=true;cache_profile.hits=1;
            let timing=crate::startup_profile::TextureLayerProfile{layer,source_size,output_bytes:out.iter().map(|i|i.len()as u64).sum(),
                total_cpu_ms:crate::startup_profile::elapsed(total),cache:cache_profile,..Default::default()};
            return (out,timing);
        }
        let mips_cached=crate::texture_stream::caches_mips(encoding);
        let (cached,key)=if mips_cached {cache.load(src,settings,enabled,&mut cache_profile)} else {(None,cache.key_of(src,settings))};
        let (out,mut timing)=if let Some(out)=cached {
            (out,crate::startup_profile::TextureLayerProfile{layer,source_size:src.map_or([0,0],|s|[s.width(),s.height()]),..Default::default()})
        } else {
            let (out,timing)=texture_mips::build(src,settings,enabled,layer);
            if mips_cached && let Some(key)=key {cache.store(key,settings,&out,enabled,&mut cache_profile);}
            (out,timing)
        };
        let out=crate::texture_stream::encode(out,encoding,key,&cache);
        timing.output_bytes=out.iter().map(|i|i.len()as u64).sum();
        timing.total_cpu_ms=crate::startup_profile::elapsed(total);
        timing.cache=cache_profile;
        (out,timing)
    };
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    // Linear RGBA scratch is 16 bytes/texel, plus resize/frontier storage.
    // Bound transient CPU memory while building large cutout colour arrays.
    // Six of them (about 0.5 GB at 2048 texels) instead of four: Warp Theft
    // Auto's 72 colour layers took 21 s on four of the ManCave's 24 threads.
    let threads = if format == wgpu::TextureFormat::Rgba8UnormSrgb { threads.min(6) } else { threads };
    let build_start=enabled.then(web_time::Instant::now);
    // Workers take the next layer as they finish one: a cached layer takes
    // milliseconds and a rebuilt one seconds, so fixed shares left most
    // workers idle while one ground through its misses.
    let next = std::sync::atomic::AtomicUsize::new(0);
    #[cfg(target_arch = "wasm32")]
    let chains: Vec<(Vec<Vec<u8>>,crate::startup_profile::TextureLayerProfile)> = {
        let _ = next;
        let mut all = Vec::new();
        for (layer, image) in images.iter().enumerate() {
            all.push(chain(*image, cutout_layers.get(layer).copied().unwrap_or(crate::texture_cache::Cutout::No), layer));
            crate::slowly::pause().await;
        }
        all
    };
    #[cfg(not(target_arch = "wasm32"))]
    let chains: Vec<(Vec<Vec<u8>>,crate::startup_profile::TextureLayerProfile)> = crate::par::scope(|sc| {
        let (next, chain) = (&next, &chain);
        let handles: Vec<_> = (0..threads.min(images.len()).max(1)).map(|_| sc.spawn(move || {
            let mut done = Vec::new();
            loop {
                let layer = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(image) = images.get(layer) else { break done };
                done.push((layer, chain(*image, cutout_layers.get(layer).copied().unwrap_or(crate::texture_cache::Cutout::No), layer)));
            }
        })).collect();
        let mut all: Vec<_> = handles.into_iter().flat_map(|h| h.join().unwrap()).collect();
        all.sort_by_key(|(layer, _)| *layer);
        all.into_iter().map(|(_, c)| c).collect()
    });
    let build_wall_ms=crate::startup_profile::elapsed(build_start);
    let upload_start=enabled.then(web_time::Instant::now);
    let mut unsettled = 0;
    for (layer, (levels,_)) in chains.iter().enumerate() {
        let first = if tail.get(layer).copied().unwrap_or(false) { mips - crate::texture_stream::TAIL.min(size).ilog2() - 1 } else { 0 };
        crate::texture_stream::upload(gpu, &tex, layer as u32, first, levels, encoding);
        unsettled += levels.iter().map(Vec::len).sum::<usize>();
        if unsettled >= Gpu::PIECE { gpu.settle(); unsettled = 0; }
    }
    if unsettled > 0 { gpu.settle(); }
    let upload_cpu_ms=crate::startup_profile::elapsed(upload_start);
    let layers=if enabled {chains.iter().map(|(_,p)|p.clone()).collect()}else{Vec::new()};
    let release_start=enabled.then(web_time::Instant::now);
    drop(chains);
    profile.texture(crate::startup_profile::TextureArrayProfile {name:label,size,layers,workers:threads.min(images.len()),
        allocation_cpu_ms,build_wall_ms,upload_cpu_ms,release_cpu_ms:crate::startup_profile::elapsed(release_start)});
    tex
}

/// The atmosphere LUT is smooth, but a silhouette needs more angular samples.
/// Use an odd subdivision to preserve the original texel centres and bilinear
/// interpolation between them. Match sky_dir_uv: wrap longitude, clamp poles.
fn physical_backdrop(w: u32, h: u32, source: &[[f32; 4]], paint: &SkyBackdrop,
                     horizon: Vec3, sun: Vec3) -> (u32, u32, Vec<[f32; 4]>) {
    let limit = (1280 / w).min(640 / h);
    let scale = limit.saturating_sub(1) | 1;
    let (width, height) = (w * scale, h * scale);
    let mut pixels = if scale == 1 {
        source.to_vec()
    } else {
        let axis = |i: u32| {
            let p = i as i32 - (scale / 2) as i32;
            (p.div_euclid(scale as i32), p.rem_euclid(scale as i32) as f32 / scale as f32)
        };
        let columns: Vec<_> = (0..width).map(|x| {
            let (i, t) = axis(x);
            (i.rem_euclid(w as i32) as usize, (i + 1) as usize % w as usize, t)
        }).collect();
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            let (j, t) = axis(y);
            let row = |j: i32| &source[j.clamp(0, h as i32 - 1) as usize * w as usize..];
            let (a, b) = (row(j), row(j + 1));
            for &(i, k, u) in &columns {
                let sample = |r: &[[f32; 4]]| Vec4::from(r[i]).lerp(Vec4::from(r[k]), u);
                pixels.push(sample(a).lerp(sample(b), t).to_array());
            }
        }
        pixels
    };
    paint(width, height, &mut pixels, 0.0, horizon, sun);
    (width, height, pixels)
}

fn upload_sky(gpu: &Gpu, width: u32, height: u32, pixels: &[[f32; 4]]) -> wgpu::Texture {
    gpu.device.create_texture_with_data(&gpu.queue, &wgpu::TextureDescriptor {
        label: Some("sky"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float, usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }, Default::default(), bytemuck::cast_slice(pixels))
}

fn scene_environment(gpu: &Gpu, scene: &Scene, light: &Lighting) -> (wgpu::Texture, [[f32;4];9], Vec3, f32, f32, f32) {
        // Sky: turn the HDRI so its sun sits where our sun is, scale it so
        // its diffuse light matches `sky_lux`.
        let (sw, shh, mut spx) = scene.sky.clone().unwrap_or((2, 1, vec![[0.5, 0.6, 0.8, 1.0]; 2]));
        let (mut bx, mut by, mut bv) = (0, 0, 0.0f32);
        for y in 0..shh / 2 {
            for x in 0..sw {
                let c = spx[(y * sw + x) as usize];
                let l = c[0] + c[1] + c[2];
                if l > bv {
                    (bx, by, bv) = (x, y, l);
                }
            }
        }
        let hdri_az = ((bx as f32 + 0.5) / sw as f32 - 0.5) * 2.0 * PI;
        let our_az = light.sun_dir.x.atan2(-light.sun_dir.z);
        let rotation = if scene.sky_physical { 0.0 } else { hdri_az - our_az };
        let _ = by;
        let mean: f32 = spx.iter().map(|c| c[0] + c[1] + c[2]).sum::<f32>() / (spx.len() as f32 * 3.0);
        let (raw_sh, raw_horizon) = if scene.sky_physical {
            // Baked atmosphere is already calibrated and contains no solar
            // disc. Integrate every finite texel; no HDRI sun clipping.
            sky_sh_small(sw, shh, &spx, 0.0, f32::MAX)
        } else { sky_sh(sw, shh, &spx, rotation, mean * 8.0) };
        let up = eval_irradiance_up(&raw_sh).max(1e-6);
        let sky_scale = if scene.sky_physical { 1.0 } else { light.sky_lux / up };
        let sky_limit = if scene.sky_physical {
            spx.iter().flat_map(|p|p[..3].iter().copied()).fold(0.0,f32::max)
        } else { mean * 8.0 * sky_scale };
        let mut sky_sh = raw_sh;
        for c in sky_sh.iter_mut() {
            for k in 0..3 {
                c[k] *= sky_scale;
            }
        }
        // A distant backdrop belongs in the visible and reflected sky,
        // without changing sun alignment, skylight exposure or diffuse SH.
        let sky_tex = match scene.sky_backdrop.as_ref().filter(|_| scene.sky.is_some()) {
            Some(paint) if scene.sky_physical => {
                let (w, h, painted) = physical_backdrop(sw, shh, &spx, paint, raw_horizon, light.sun_dir);
                upload_sky(gpu, w, h, &painted)
            }
            Some(paint) => {
                paint(sw, shh, &mut spx, rotation, raw_horizon, light.sun_dir);
                upload_sky(gpu, sw, shh, &spx)
            }
            None => upload_sky(gpu, sw, shh, &spx),
        };
    (sky_tex, sky_sh, raw_horizon * sky_scale, sky_scale, sky_limit, rotation)
}

fn sky_sh(w: u32, h: u32, px: &[[f32; 4]], rotation: f32, clamp: f32) -> ([[f32; 4]; 9], Vec3) {
    // A coarse HDRI texel covers a finite spherical patch. Point sampling a
    // 2x1 constant fallback (especially with step=4) turns it into a false
    // directional light. Integrate low-resolution texels exactly; retain the
    // existing sampled path for production-resolution HDRIs.
    if w < 64 || h < 32 { return sky_sh_small(w,h,px,rotation,clamp); }
    let mut sh = [[0.0f32; 4]; 9];
    let mut horizon = Vec3::ZERO;
    let mut horizon_w = 0.0f32;
    let step = 4;
    for y in (0..h).step_by(step) {
        let theta = (y as f32 + 0.5) / h as f32 * PI;
        let dw = (2.0 * PI / w as f32) * (PI / h as f32) * theta.sin() * (step * step) as f32;
        for x in (0..w).step_by(step) {
            let phi = ((x as f32 + 0.5) / w as f32 - 0.5) * 2.0 * PI;
            // Inverse of sky_dir_uv in the shader.
            let (sx, sz) = (phi.sin() * theta.sin(), -phi.cos() * theta.sin());
            let d = Vec3::new(sx * rotation.cos() + sz * rotation.sin(), theta.cos(), -sx * rotation.sin() + sz * rotation.cos());
            let c = px[(y * w + x) as usize];
            let c = Vec3::new(c[0].min(clamp), c[1].min(clamp), c[2].min(clamp));
            let basis = [
                0.282095,
                0.488603 * d.y,
                0.488603 * d.z,
                0.488603 * d.x,
                1.092548 * d.x * d.y,
                1.092548 * d.y * d.z,
                0.315392 * (3.0 * d.z * d.z - 1.0),
                1.092548 * d.x * d.z,
                0.546274 * (d.x * d.x - d.y * d.y),
            ];
            for k in 0..9 {
                sh[k][0] += c.x * basis[k] * dw;
                sh[k][1] += c.y * basis[k] * dw;
                sh[k][2] += c.z * basis[k] * dw;
            }
            if d.y.abs() < 0.1 {
                horizon += c;
                horizon_w += 1.0;
            }
        }
    }
    // Shader uses Ramamoorthi-Hanrahan coefficient order (y, z, x terms),
    // with s[6] for the z^2 term; this order matches it.
    (sh, horizon / horizon_w.max(1.0))
}

pub(crate) fn sky_sh_small(w:u32,h:u32,px:&[[f32;4]],rotation:f32,clamp:f32)->([[f32;4];9],Vec3) {
    use std::f64::consts::PI;
    let mut sh=[[0.0f64;3];9];let mut horizon=[0.0f64;3];let mut horizon_weight=0.0;
    let band=(0.1f64.acos(),(-0.1f64).acos());
    for y in 0..h {
        let t0=y as f64/h as f64*PI;let t1=(y+1) as f64/h as f64*PI;
        let (s0,c0)=t0.sin_cos();let (s1,c1)=t1.sin_cos();
        let sin1=c0-c1;
        let sin2=(t1-t0)*0.5-((2.0*t1).sin()-(2.0*t0).sin())*0.25;
        let sin3=(-c1+c1.powi(3)/3.0)-(-c0+c0.powi(3)/3.0);
        let sin_cos=(s1*s1-s0*s0)*0.5;
        let sin2_cos=(s1.powi(3)-s0.powi(3))/3.0;
        let sin_cos2=(c0.powi(3)-c1.powi(3))/3.0;
        let horizon_sin=if t1.min(band.1)>t0.max(band.0) {t0.max(band.0).cos()-t1.min(band.1).cos()}else{0.0};
        for x in 0..w {
            // World direction is (sin(phi)*sin(theta), cos(theta),
            // -cos(phi)*sin(theta)), with the HDRI rotation subtracted.
            let p0=(x as f64/w as f64-0.5)*2.0*PI-rotation as f64;
            let p1=((x+1)as f64/w as f64-0.5)*2.0*PI-rotation as f64;
            let dp=p1-p0;let sin_phi=p0.cos()-p1.cos();let cos_phi=p1.sin()-p0.sin();
            let sin2_phi=dp*0.5-((2.0*p1).sin()-(2.0*p0).sin())*0.25;
            let cos2_phi=dp-sin2_phi;let sin_cos_phi=(p1.sin().powi(2)-p0.sin().powi(2))*0.5;
            let area=sin1*dp;
            let moments=[0.282095*area,0.488603*sin_cos*dp,-0.488603*sin2*cos_phi,
                0.488603*sin2*sin_phi,1.092548*sin2_cos*sin_phi,-1.092548*sin2_cos*cos_phi,
                0.315392*(3.0*sin3*cos2_phi-area),-1.092548*sin3*sin_cos_phi,
                0.546274*(sin3*sin2_phi-sin_cos2*dp)];
            let horizon_area=horizon_sin*dp;horizon_weight+=horizon_area;
            for channel in 0..3 {
                let radiance=px[(y*w+x)as usize][channel].min(clamp)as f64;
                for k in 0..9 {sh[k][channel]+=radiance*moments[k];}
                horizon[channel]+=radiance*horizon_area;
            }
        }
    }
    (sh.map(|c|[c[0]as f32,c[1]as f32,c[2]as f32,0.0]),
        Vec3::from_array(horizon.map(|v|(v/horizon_weight.max(1e-12))as f32)))
}

fn eval_irradiance_up(sh: &[[f32; 4]; 9]) -> f32 {
    // Same formula as the shader for n = +Y (the shader's convention).
    let (c1, c2, c4, c5) = (0.429043, 0.511664, 0.886227, 0.247708);
    let g = |k: usize| sh[k][1];
    c1 * g(8) * (-1.0) + c4 * g(0) - c5 * g(6) + 2.0 * c2 * g(1)
}

/// No plants, crowds or wind: what the low tier can draw.
fn plain_meshes(scene: &Scene) -> bool {
    scene.meadow.is_none() && scene.far_grass.is_none()
        && scene.voxel_forest.is_none() && scene.foliage_world.is_none()
        && scene.foliage_representations.is_empty() && scene.foliage_source_groups.is_empty()
        && scene.part_wind.is_empty() && scene.part_attachments.is_empty()
        && scene.tree_wind_batches.is_empty() && scene.tree_wind_ranges.is_empty()
        && scene.aggregate_lod.is_none() && scene.baked_animations.is_none()
        && scene.procedural_terrain.is_none() && scene.crowd.is_none() && scene.swarm.is_none()
        && scene.instances.iter().all(|i|i.flags & (crate::scene::FOLIAGE | crate::scene::LIVE_GRASS
            | crate::scene::WIND_GRASS | crate::scene::PART_WIND)==0)
}

/// A scene the low tier a host asks for ([`set_force_forward`]) never draws,
/// so its renderer reads the full shade whatever the host wants.
pub fn needs_full_tier(scene: &Scene) -> bool {
    !plain_meshes(scene) || scene.debris.is_some_and(|d| d.capacity > 0)
        || scene.materials.iter().any(|m| m.flags & crate::scene::TERRAIN != 0)
}

impl Renderer {
    /// Set independent up axes for split-screen cameras (roll/loops/free flight).
    /// Pass an empty slice to restore the legacy world-up convention.
    pub fn set_camera_up_axes(&self, axes: &[Vec3]) {
        let mut stored = self.camera_up_axes.lock().unwrap();
        stored.clear(); stored.extend_from_slice(axes);
    }

    /// Runtime-provided asymmetric, reversed-Z projections, one per view.
    /// XR callers update these together with the predicted eye poses. Empty restores perspective FOV.
    pub fn set_camera_projections(&self, projections: &[Mat4]) {
        *self.camera_projections.lock().unwrap() = projections.to_vec();
    }

    /// For headsets with the compact shade: further than `degrees` from each
    /// view's axis one shade serves 2 x 2 pixels, outlines still pixel by
    /// pixel. A flat picture has more pixels a degree there than in the
    /// middle (1.7 times at 40 degrees, along the radius) and the lens blurs
    /// them. `None` turns it off. Makes a pipeline: call it before play.
    /// Without effect on the other shade passes.
    pub fn set_edge_shading(&mut self, gpu: &Gpu, degrees: Option<f32>) {
        let Some(degrees) = degrees.filter(|_| self.shade_entry == "shade_compact" && self.split_shade.is_none()) else { self.shade_edge = None; return };
        let kernel = self.shade_edge.take().map(|(kernel, _)| kernel).unwrap_or_else(|| self.shade_kernel_for(gpu, "shade_compact_edge"));
        self.shade_edge = Some((kernel, degrees.clamp(1.0, 85.0).to_radians().tan()));
    }

    /// The parts of the first views that nobody sees, as a headset's runtime
    /// tells: triangles in clip space per view. Those pixels stay black and
    /// cost almost nothing. Makes a pipeline: call it before play. Only shade
    /// passes with a simple material (the compact one) leave them black, the
    /// others draw sky there.
    pub fn set_lens_mask(&mut self, gpu: &Gpu, hidden: &[Vec<[f32; 2]>]) { self.lens_mask = crate::lens_mask::LensMask::new(gpu, hidden); }

    /// The mipmapped sRGB albedo array. Renderable screen layers retain TEXTURE_SIZE. Live
    /// layers are redrawn through `screen::Screen`; do not resize it.
    pub fn albedo_array(&self) -> &wgpu::Texture { &self.albedo_array }

    /// How a picture for a `Scene::add_picture_texture` layer must be baked
    /// for this renderer: run `PictureBake::bake` on any thread, then
    /// `upload_picture`.
    pub fn picture_bake(&self) -> crate::texture_stream::PictureBake {
        crate::texture_stream::PictureBake { size: self.albedo_array.width(), encoding: self.albedo_encoding }
    }

    /// Put a baked picture in its albedo layer. False when it was baked for
    /// a renderer with another layer size or encoding: bake it again.
    pub fn upload_picture(&self, gpu: &Gpu, layer: i32, picture: &crate::texture_stream::BakedPicture) -> Result<bool, String> {
        if pipelines_only() { return Ok(true); }
        if layer < 0 || layer as u32 >= self.albedo_array.depth_or_array_layers() { return Err(format!("picture layer {layer} is not in the albedo array")); }
        if picture.bake != self.picture_bake() { return Ok(false); }
        crate::texture_stream::upload(gpu, &self.albedo_array, layer as u32, 0, &picture.levels, self.albedo_encoding);
        Ok(true)
    }

    /// Texture layers still streaming in (`Scene::texture_streaming`); 0
    /// once every layer has its full mip chain.
    pub fn textures_streaming(&self) -> usize { self.texture_stream.as_ref().map_or(0, |s| s.remaining()) }

    /// Block until every streamed texture layer is uploaded (captures).
    pub fn finish_texture_streaming(&self, gpu: &Gpu) {
        if let Some(stream) = &self.texture_stream { stream.pump(gpu, &self.albedo_array, &self.normal_array, &self.scene_tables, true); }
    }

    /// Debug: pretend texture layer `layer` has only mips from LOD `albedo`
    /// (albedo array) and `normal` (normal and material map array) resident,
    /// as while it streams. A later streamed upload resets it.
    #[doc(hidden)]
    pub fn debug_texture_lod_floor(&self, gpu: &Gpu, layer: u32, albedo: f32, normal: f32, material_map: Option<u32>) {
        self.scene_tables.write_layer_map(gpu, layer as usize, crate::material_maps::layer_word(material_map, albedo, normal));
    }

    /// Change how material `material` takes wet, snow and moss (material_maps.rs).
    pub fn set_material_layers(&self, gpu: &Gpu, material: u32, layers: crate::material_maps::MaterialLayers) {
        self.scene_tables.write_material_layers(gpu, material as usize, &[layers.word()]);
    }

    /// Update a game-owned range reserved in `Scene::aux` before construction.
    /// The caller owns the range; engine reservations must not be overwritten.
    pub fn update_aux_words(&self, gpu: &Gpu, offset: usize, words: &[u32]) -> Result<(), String> {
        self.scene_tables.write_aux(gpu, offset, words)
    }

    /// Replace the bullet dents reserved with `Scene::reserve_dents`.
    pub fn set_dents(&self, gpu: &Gpu, dents: &[crate::dents::Dent]) -> Result<(), String> {
        let (offset, capacity) = self.dents.ok_or("the scene reserved no dents")?;
        let words = crate::dents::pack(capacity, dents);
        self.scene_tables.write_aux(gpu, offset, &words)?;
        Ok(())
    }

    /// Replace the 3D distance field reserved with `Scene::reserve_dfao`.
    pub fn set_dfao(&self, gpu: &Gpu, words: &[u32]) -> Result<(), String> {
        let (offset, grid) = self.dfao.ok_or("the scene reserved no dfao field")?;
        if words.len() != grid.words() { return Err("dfao word count differs from the grid".into()); }
        self.scene_tables.write_aux(gpu, offset, words)?;
        Ok(())
    }

    /// Replace the probes reserved with `Scene::reserve_irradiance_volume`
    /// (for example after `irradiance_volume::BoxRoom::bake`).
    pub fn set_irradiance_volume(&self, gpu: &Gpu, probes: &[crate::irradiance_volume::Probe]) -> Result<(), String> {
        let (offset, grid) = self.irradiance_volume.ok_or("the scene reserved no irradiance volume")?;
        let words = crate::irradiance_volume::pack(&grid, probes)?;
        self.scene_tables.write_aux(gpu, offset, &words)?;
        if let Some(forward) = &self.minimal_forward { forward.lock().unwrap().set_probes(gpu, grid, probes); }
        Ok(())
    }

    /// Install a world-space room baked with `pack_sky_emission`. Bounds
    /// restrict its influence to the room, independently of the probe padding.
    pub fn set_irradiance_slot(&self, gpu: &Gpu, slot: usize, min: Vec3, max: Vec3, packed: &[u32]) -> Result<(), String> {
        let atlas = self.irradiance_atlas.ok_or("no reserved irradiance atlas")?;
        let entry = atlas.entry(slot, min, max, packed)?;
        self.scene_tables.write_aux(gpu, entry[3] as usize, packed)?;
        self.scene_tables.write_aux(gpu, atlas.directory_entry(slot)?, &entry)?;
        self.irradiance_slots_live.fetch_or(1 << slot, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    /// Remove a room's lookup while retaining its reservation for the next room.
    pub fn clear_irradiance_slot(&self, gpu: &Gpu, slot: usize) -> Result<(), String> {
        let atlas = self.irradiance_atlas.ok_or("no reserved irradiance atlas")?;
        self.scene_tables.write_aux(gpu, atlas.directory_entry(slot)? + 3, &[0])?;
        self.irradiance_slots_live.fetch_and(!(1 << slot), std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn irradiance_offset(&self) -> f32 {
        if let Some((offset, _)) = self.irradiance_volume { return offset as f32; }
        if self.irradiance_slots_live.load(std::sync::atomic::Ordering::Relaxed) != 0 {
            return self.irradiance_atlas.map_or(0.0, |atlas| atlas.offset as f32);
        }
        0.0
    }

    /// Upload geometry-only ambient visibility into the reserved probe grid.
    pub fn set_sky_occlusion(&self, gpu: &Gpu, probes: &[crate::irradiance_volume::Probe]) -> Result<(), String> {
        let (offset, grid) = self.irradiance_volume.ok_or("no reserved probe volume")?;
        let mut words = crate::irradiance_volume::pack(&grid, probes)?;
        words[7] = 1;
        self.scene_tables.write_aux(gpu, offset, &words)?;
        Ok(())
    }

    /// Upload visibility, one diffuse return, and valid-probe weights.
    pub fn set_sky_diffuse(&self, gpu: &Gpu, probes: &[crate::irradiance_volume::Probe]) -> Result<(), String> {
        let (offset, grid) = self.irradiance_volume.ok_or("no reserved probe volume")?;
        let mut words = crate::irradiance_volume::pack(&grid, probes)?;
        words[7] = 2;
        self.scene_tables.write_aux(gpu, offset, &words)?;
        Ok(())
    }

    /// Upload direct sky visibility, sky return and shadowed sun return.
    pub fn set_sky_sun(&self, gpu: &Gpu, probes: &[crate::irradiance_volume::Probe]) -> Result<(), String> {
        let (offset, grid) = self.irradiance_volume.ok_or("no reserved probe volume")?;
        let mut words = crate::irradiance_volume::pack(&grid, probes)?;
        words[7] = 3;
        if std::env::var("WARP_SKY_PACKED").as_deref()==Ok("1") || std::env::var("WARP_SKY_TRILINEAR").as_deref()==Ok("1") {
            words[7]=if std::env::var("WARP_SKY_TRILINEAR").as_deref()==Ok("1") { 6 } else { 4 };
            for (i,p) in probes.iter().enumerate() {
                for (a,v) in p.axes.iter().enumerate() {
                    words[8+i*18+a*3]=crate::irradiance_volume::pack_transport(*v);
                }
            }
        }
        self.scene_tables.write_aux(gpu, offset, &words)?;
        Ok(())
    }

    /// Upload probe words prepared off the render thread with irradiance_volume::pack*.
    /// The reserved grid must match; encoding/validation of probes belongs to packing.
    pub fn set_packed_irradiance_volume(&self, gpu:&Gpu, words:&[u32])->Result<(),String> {
        let (offset,grid)=self.irradiance_volume.ok_or("no reserved probe volume")?;
        let header=[grid.origin.x.to_bits(),grid.origin.y.to_bits(),grid.origin.z.to_bits(),grid.cell.to_bits(),grid.dims[0],grid.dims[1],grid.dims[2]];
        if words.len()!=crate::irradiance_volume::HEADER_WORDS+grid.count()*crate::irradiance_volume::PROBE_WORDS
            || words[..7]!=header || (words[7]>7 && words[7]!=crate::irradiance_volume::UNIFORM) { return Err("packed irradiance grid mismatch".into()); }
        self.scene_tables.write_aux(gpu, offset, words)?;
        Ok(())
    }

    /// Combine cached emitter light with the sky/sun cache, without extra bindings.
    pub fn set_sky_sun_emission(&self, gpu: &Gpu, probes: &[crate::irradiance_volume::Probe], emission: &[crate::irradiance_volume::Probe], planes: &[[f32;4]]) -> Result<(),String> {
        let (offset,grid)=self.irradiance_volume.ok_or("no reserved probe volume")?;
        let words=crate::irradiance_volume::pack_sky_emission(&grid,probes,emission,planes)?;
        self.scene_tables.write_aux(gpu, offset, &words)?;
        Ok(())
    }

    /// Upload the probe visibility maps reserved with
    /// `Scene::reserve_probe_visibility` (`room_bake::bake_visibility`); from
    /// then on shading weights probes by them.
    pub fn set_probe_visibility(&self, gpu: &Gpu, maps: &[[u32; crate::room_bake::VISIBILITY_SIDE * crate::room_bake::VISIBILITY_SIDE]], offsets: &[u32], reach: &[[u32; crate::room_bake::REACH_WORDS]]) -> Result<(), String> {
        let offset = self.probe_visibility.ok_or("the scene reserved no probe visibility")?;
        let (_, grid) = self.irradiance_volume.ok_or("no reserved probe volume")?;
        if maps.len() != grid.count() { return Err("one visibility map per probe".into()); }
        self.scene_tables.write_aux(gpu, offset, bytemuck::cast_slice(maps))?;
        if offsets.len() != grid.count() { return Err("one offset per probe (room_bake::pack_offsets)".into()); }
        self.scene_tables.write_aux(gpu, offset + maps.len() * crate::room_bake::VISIBILITY_SIDE * crate::room_bake::VISIBILITY_SIDE, offsets)?;
        if reach.len() != grid.count() { return Err("one reach mask per probe (room_bake::bake_reach)".into()); }
        self.scene_tables.write_aux(gpu, offset + maps.len() * (crate::room_bake::VISIBILITY_SIDE * crate::room_bake::VISIBILITY_SIDE + 1), bytemuck::cast_slice(reach))?;
        self.visibility_uploaded.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    /// Upload the probes' gradients (`irradiance_volume::pack_gradients`, for
    /// the probes last given to `set_sky_sun_emission`) into the region
    /// `Scene::reserve_probe_visibility` reserved after the reach masks. From
    /// then on shading continues each probe along its gradient and blends
    /// with C1 weights (no kinks at the probe spacing).
    pub fn set_probe_gradients(&self, gpu: &Gpu, words: &[u32]) -> Result<(), String> {
        let offset = self.probe_visibility.ok_or("the scene reserved no probe visibility")?;
        let (_, grid) = self.irradiance_volume.ok_or("no reserved probe volume")?;
        if words.len() != 1 + grid.count() * crate::irradiance_volume::GRADIENT_WORDS { return Err("gradients for another grid".into()); }
        let at = offset + grid.count() * (crate::room_bake::VISIBILITY_SIDE * crate::room_bake::VISIBILITY_SIDE + 1 + crate::room_bake::REACH_WORDS);
        // KERN_PROBE_GRADIENTS=0: off (the header word 0), for comparisons.
        if crate::switches::PROBE_GRADIENTS.off() { return self.scene_tables.write_aux(gpu, at, &[0]); }
        self.scene_tables.write_aux(gpu, at, words)
    }

    /// Reflection probes, one box per room (`reflection_probes::ProbeBox`):
    /// the renderer captures them itself, one probe per frame, and glossy
    /// surfaces inside a box reflect it where screen-space reflections miss.
    /// An empty list turns them off. A moved box is captured anew.
    pub fn set_reflection_probes(&self, boxes: &[crate::reflection_probes::ProbeBox]) -> Result<(), String> { self.probes.set(boxes) }

    /// Refresh at most one populated cubemap per this many render frames
    /// (default one). New or moved boxes still get their first capture on
    /// successive frames, including while periodic refreshes are waiting.
    pub fn set_reflection_probe_interval(&self, frames: u32) { self.probes.set_interval(frames); }

    /// Faces drawn per frame (1 to 6, default 6) when a probe is captured
    /// again. Fewer spreads its cost over frames, for captures of things that
    /// stand still; the last whole capture stays in use until the new one is
    /// complete. A probe's first capture always takes one frame.
    pub fn set_reflection_probe_faces(&self, faces: usize) { self.probes.set_faces(faces); }

    /// Draw one probe's six faces: cull, raster and shade as views, with
    /// view 0's lights, shadow maps and gi, no temporal state; then into
    /// the cubes. All six in one frame, so a moving object (a swinging lamp)
    /// sits in one place in all of them.
    #[allow(clippy::too_many_arguments)]
    fn render_probe_face(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, job: &crate::reflection_probes::Job, light: &Lighting,
            light_buf: &wgpu::Buffer, shadow_v: &wgpu::TextureView, near_view: &wgpu::TextureView, density_view: &wgpu::TextureView,
            mut gi: GiUniform, excluded: f32, ts: &mut u32, names: &mut Vec<&'static str>) {
        use crate::reflection_probes::{FACE, NEAR};
        const CAPACITY: u32 = 1 << 18;
        // view_uniform's slots for the capture (past any player view).
        const UNIFORMS: usize = 63;
        // One set of cull targets per face: each holds its own view uniform.
        let all = self.probe_view.get_or_init(|| (0..6).map(|_| self.view_targets_capacity(gpu, "reflection probe", CAPACITY, RasterPass::Color, false)).collect());
        let (vis, depth, hdr, scratch, indirect) = self.probes.targets(gpu);
        let f = FACE as f32;
        // No traced reflections, live bounce or probes inside a capture.
        gi.trace[0] = 0.0;
        gi.prev_view_proj = Mat4::IDENTITY.to_cols_array_2d();
        gi.rsm[1] = 0.0;
        gi.vol_anchors[0][3] = 0.0; // the grid stands around the player's camera
        gi.rsm_prev = Mat4::IDENTITY.to_cols_array_2d();
        gi.probes[0] = 1.0;
        // Fog: no froxel grid for a capture; shade marches each capture ray
        // through the same medium (froxel_fog.wgsl fog_capture).
        if gi.fog[0] > 0.0 { gi.fog[3] = 3.0; }
        let gi_buf = self.view_uniform(gpu, UNIFORMS, 0, "probe gi", bytemuck::bytes_of(&gi));
        let (rsm_store, rsm_none) = { let r = self.rsm.lock().unwrap(); (r.fallback_storage.clone(), r.fallback.clone()) };
        let fog_none = self.froxels.lock().unwrap().fallback.clone();
        for (face, targets) in all.iter().enumerate().filter(|(face, _)| job.faces.contains(face)) {
        let mut u = view_uniform(crate::reflection_probes::face_view_proj(job.bounds.capture, face), job.bounds.capture, f * 0.5,
            [light.lod_pixels, NEAR, 0.0, CAPACITY as f32], [f, f, 1.0 / f, 1.0 / f], light.alpha_cut);
        u.fog_cull = camera_fog_cull(light);
        u.fog_cull[2] = if self.camera_sun_occlusion && light.sun_lux > 0.0 {
            crate::terrain_visibility::camera_sun_visibility(&self.hf, job.bounds.capture, light.sun_dir) } else { 1.0 };
        u.fog_cull[3] = excluded;
        gpu.queue.write_buffer(&targets.uniform, 0, bytemuck::bytes_of(&u));
        self.cull_and_raster(enc, gpu, targets, Some(vis), depth, ts, names, "probe cull", RasterPass::Color);
        let shade_bind = bind(gpu, &self.shade_layout, &shade_subset(&[
            (0, targets.uniform.as_entire_binding()),
            (1, targets.visible.as_entire_binding()),
            (2, light_buf.as_entire_binding()),
            (3, wgpu::BindingResource::TextureView(vis)),
            (4, wgpu::BindingResource::TextureView(depth)),
            (5, wgpu::BindingResource::TextureView(shadow_v)),
            (6, wgpu::BindingResource::Sampler(&self.shadow_samp)),
            (7, wgpu::BindingResource::TextureView(&self.sky_view)),
            (8, wgpu::BindingResource::TextureView(hdr)),
            (10, wgpu::BindingResource::TextureView(&self.heightfield)),
            (11, gi_buf.as_entire_binding()),
            (13, wgpu::BindingResource::TextureView(density_view)),
            (14, wgpu::BindingResource::Sampler(&self.density_sampler)),
            (15, wgpu::BindingResource::TextureView(near_view)),
            (16, scratch.as_entire_binding()),
            (18, wgpu::BindingResource::TextureView(&self.voxel_depth_fallback)),
            (19, wgpu::BindingResource::TextureView(&self.terrain_coarse_fallback)),
            (20, wgpu::BindingResource::TextureView(&self.voxel_surface_fallback)),
            (21, wgpu::BindingResource::TextureView(&self.history_fallback)),
            (22, wgpu::BindingResource::TextureView(&self.sssr.fallback)),
            (23, wgpu::BindingResource::TextureView(&self.clustered.rsm_array)),
            (24, wgpu::BindingResource::TextureView(&rsm_store)),
            (25, wgpu::BindingResource::TextureView(&rsm_none)),
            (26, wgpu::BindingResource::TextureView(&rsm_none)),
            (27, wgpu::BindingResource::TextureView(&self.probes.view)),
            (29, wgpu::BindingResource::TextureView(&fog_none)),
            (30, wgpu::BindingResource::TextureView(&fog_none)),
        ], self.compact_shade_scene.is_some(), COMPACT_SHADE_VIEW));
        let binds = [self.compact_shade_scene.as_ref().unwrap_or(&self.scene_bind), &shade_bind, &self.clustered.bind];
        let t = self.query.as_ref().map(|(qs, _, _)| { names.push("probe shade"); (qs, timestamp_pair(ts)) });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("probe shade"),
            timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }) });
        for (k, b) in binds.iter().enumerate() { pass.set_bind_group(k as u32, *b, &[]); }
        let groups = FACE.div_ceil(8);
        if let Some(terrain) = &self.terrain_shade { pass.set_pipeline(terrain); pass.dispatch_workgroups(groups, groups, 1); }
        if let Some(voxels) = &self.voxel_pass { pass.set_pipeline(voxels); pass.dispatch_workgroups(groups, groups, 1); }
        if self.sky_tiles {
            pass.set_pipeline(&self.shade_classify);
            pass.dispatch_workgroups(groups, groups, 1);
            drop(pass);
            enc.copy_buffer_to_buffer(scratch, crate::shade_scratch::TILES, indirect, 0, 16);
            let t = self.query.as_ref().map(|(qs, _, _)| { names.push("probe shade tiles"); (qs, timestamp_pair(ts)) });
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("probe shade tiles"),
                timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }) });
            for (k, b) in binds.iter().enumerate() { pass.set_bind_group(k as u32, *b, &[]); }
            pass.set_pipeline(self.shade_pipeline(gpu));
            pass.dispatch_workgroups_indirect(indirect, 0);
            drop(pass);
        } else if let Some(split) = self.split_full_shade.as_ref().filter(|_| self.unlit_split()) {
            // The frame's split kernels (KERN_SPLIT_UNLIT: the unsplit
            // shade is not made), through a face-sized surface target.
            let [write, terms, read] = self.probe_split.get_or_init(|| {
                let tex = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("probe shade surface"),
                    size: wgpu::Extent3d { width: FACE, height: FACE, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
                    dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba32Uint,
                    usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
                let view = tex.create_view(&Default::default());
                let words = |label| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: u64::from(FACE * FACE) * 8,
                    usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
                let (emit, terms) = (words("probe shade emission"), words("probe shade terms"));
                let write = bind(gpu, &split.write_layout, &[(33, wgpu::BindingResource::TextureView(&view)), (37, emit.as_entire_binding())]);
                match &split.terms {
                    Some((_, terms_layout)) => {
                        let mut entries = vec![(34, wgpu::BindingResource::TextureView(&view)), (38, emit.as_entire_binding()), (39, terms.as_entire_binding())];
                        // A capture has no half-resolution occlusion: zero is none.
                        let open = split.half_ao.as_ref().map(|_| half_ao_target(gpu, 1, 1));
                        if let Some((_, view)) = &open { entries.push((42, wgpu::BindingResource::TextureView(view))); }
                        [write, bind(gpu, terms_layout, &entries),
                        bind(gpu, &split.read_layout, &[(34, wgpu::BindingResource::TextureView(&view)), (38, emit.as_entire_binding()), (40, terms.as_entire_binding())])]
                    }
                    None => {
                        let read = bind(gpu, &split.read_layout, &[(34, wgpu::BindingResource::TextureView(&view)), (38, emit.as_entire_binding())]);
                        [write, read.clone(), read]
                    }
                }
            });
            pass.set_bind_group(3, write, &[]);
            for pipe in [Some(&split.surface), split.terrain_surface.as_ref(), split.game_surface.as_ref()].into_iter().flatten() {
                pass.set_pipeline(pipe);
                pass.dispatch_workgroups(groups, groups, 1);
            }
            if let Some((pipe, _)) = &split.terms {
                pass.set_bind_group(3, terms, &[]);
                pass.set_pipeline(pipe);
                pass.dispatch_workgroups(groups, groups, 1);
            }
            pass.set_bind_group(3, read, &[]);
            pass.set_pipeline(&split.light);
            pass.dispatch_workgroups(groups, groups, 1);
            drop(pass);
        } else {
            pass.set_pipeline(self.shade_pipeline(gpu));
            pass.dispatch_workgroups(groups, groups, 1);
            drop(pass);
        }
        // The compact shade has no froxel fog, in a capture either.
        if gi.fog[0] > 0.0 && self.shade_entry == "shade" {
            let pipe = self.probe_fog.get_or_init(|| {
                let free = self.shade_game_free.text.as_deref().filter(|_| self.shade_game_free.wants("shade_probe_fog"));
                let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some(if free.is_some() { "shade game-free" } else { "shade" }),
                    source: wgpu::ShaderSource::Wgsl(free.unwrap_or(&self.shade_text).into()) });
                shade_kernel(&gpu.device, gpu.pipeline_cache(), &self.probe_fog_layout.0, &module, &self.shade_game_free, "probe fog", "shade_probe_fog", &self.shade_constants)
            });
            let radiance = bind(gpu, &self.probe_fog_layout.1, &[(41, wgpu::BindingResource::TextureView(self.probes.copy_radiance(gpu, enc)))]);
            let t = self.query.as_ref().map(|(qs, _, _)| { names.push("probe fog"); (qs, timestamp_pair(ts)) });
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("probe fog"),
                timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }) });
            for (k, b) in binds.iter().copied().chain([&radiance]).enumerate() { pass.set_bind_group(k as u32, b, &[]); }
            pass.set_pipeline(pipe);
            pass.dispatch_workgroups(groups, groups, 1);
        }
        self.probes.copy_face(enc, job.probe, face);
        }
        if job.faces.end < 6 { return; }
        let t = self.query.as_ref().map(|(qs, _, _)| { names.push("probe filter"); (qs, timestamp_pair(ts)) });
        self.probes.finish(gpu, enc, job, t);
    }

    /// Bring the surface voxels reserved with `Scene::reserve_bounce_voxels`
    /// up to `scene` (`rsm::SceneVoxels`): the first call voxelises every
    /// instance, later ones only those that moved or changed their mesh.
    /// Call it each frame after moving instances; returns whether it uploaded.
    pub fn update_bounce_voxels(&self, gpu: &Gpu, scene: &crate::scene::Scene) -> Result<bool, String> {
        let (offset, bounds) = self.bounce_voxels.ok_or("the scene reserved no bounce voxels")?;
        let mut cell = self.scene_voxels.lock().unwrap();
        let voxels = cell.get_or_insert_with(|| crate::rsm::SceneVoxels::new(bounds));
        if !voxels.update(scene) && self.voxels_uploaded.load(std::sync::atomic::Ordering::Relaxed) { return Ok(false); }
        self.scene_tables.write_aux(gpu, offset, &voxels.grid.pack())?;
        self.voxels_uploaded.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(true)
    }

    /// Opt-in packed transport with a nearest-static-surface separation plane.
    pub fn set_sky_sun_separated(&self, gpu:&Gpu, probes:&[crate::irradiance_volume::Probe], planes:&[[f32;4]]) -> Result<(),String> {
        let (offset,grid)=self.irradiance_volume.ok_or("no reserved probe volume")?;
        let mut words=crate::irradiance_volume::pack(&grid,probes)?;
        if planes.len()!=probes.len() || planes.iter().flatten().any(|x|!x.is_finite()) { return Err("invalid separation planes".into()); }
        words[7]=5;
        for (i,p) in probes.iter().enumerate() {
            for (a,v) in p.axes.iter().enumerate() {
                words[8+i*18+a*3]=crate::irradiance_volume::pack_transport(*v);
            }
            for (j,slot) in [1,2,4,5].into_iter().enumerate() { words[8+i*18+slot]=planes[i][j].to_bits(); }
        }
        self.scene_tables.write_aux(gpu, offset, &words)?;
        Ok(())
    }

    fn near_levels(&self) -> usize { near_levels_for(self.sun_clipmap) }

    pub fn new(gpu: &Gpu, scene: &Scene, light: &Lighting) -> Renderer {
        Self::with_generated_streaming(gpu, scene, light, false)
    }

    /// Interactive shells can show procedural previews while detailed layers
    /// bake on a worker. Headless captures use the full textures at creation.
    pub fn with_generated_streaming(gpu: &Gpu, scene: &Scene, light: &Lighting, stream_generated: bool) -> Renderer {
        crate::slowly::at_once(Self::slowly(gpu, scene, light, stream_generated))
    }

    /// [`Self::with_generated_streaming`] with pauses ([`crate::slowly`]). The
    /// switches set for new renderers (`set_force_forward` and the like) must
    /// be the same in every slice.
    pub async fn slowly(gpu: &Gpu, scene: &Scene, light: &Lighting, stream_generated: bool) -> Renderer {
        let mut startup=crate::startup_profile::Trace::new();
        let plain_meshes = plain_meshes(scene);
        // The low tier (KERN_FORWARD=1): the forward renderer with per-pixel
        // light; a game's own minimum profile keeps its vertex light.
        // `auto` (the phone hosts' default) only where the low tier draws the
        // scene as it is: no game surfaces or terrain, which it shows as tint.
        let procedural=scene.materials.iter().any(|m|m.flags&crate::scene::TERRAIN!=0);
        let auto=crate::switches::FORWARD.is("auto") || (FORCE_FORWARD.load(std::sync::atomic::Ordering::Relaxed) && !crate::switches::FORWARD.off());
        let wanted=(crate::switches::FORWARD.on() || (auto && !procedural) || (scene.graphics.forward_lit && !crate::switches::FORWARD.off())) && !scene.graphics.minimal_forward;
        let forward_source=if wanted {crate::shaders::forward_lit_source().map_err(|e|eprintln!("low tier off: the game surface does not compile there: {e}")).ok()} else {None};
        let forward_lit=forward_source.is_some();
        // Decided first: a renderer on the low tier (or the minimum profile)
        // draws every frame with `minimal_forward` and returns before cull,
        // raster and shade, so it makes none of the visibility buffer's
        // pipelines (`vb` false: those are `VbOnly` or `None`). It keeps its
        // tier for its whole life.
        let low_tier=(forward_lit || scene.graphics.minimal_forward) && plain_meshes && (forward_lit || scene.skinning.actors.is_empty())
            && scene.debris.is_none_or(|d|d.capacity==0);
        // Optional tree sway keeps forward rendering available, but a moving
        // tree in the visibility buffer needs the wind-aware culler.
        let plain_meshes = plain_meshes && scene.tree_wind_meshes.is_empty();
        let vb=!low_tier;
        let geometry_diagnostics=crate::geometry_diagnostics::State::new(scene);
        let u = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let forest_assets=crate::foliage_pages::cache::Cache::for_scene(gpu,scene).expect("invalid forest asset cache");
        let source=forest_assets.as_ref().and_then(|c|c.source.as_ref());
        // Vertices, cluster vertices and triangles share one storage buffer
        // (topology.rs): the foliage source cache's, or one built here.
        let topology = source.map(|s|s.topology.clone()).unwrap_or_else(||crate::topology::Topology::with(gpu, "topology",
            if scene.vertices.is_empty() {&[0u8;std::mem::size_of::<crate::cluster::Vertex>()]} else {bytemuck::cast_slice(&scene.vertices)},
            bytemuck::cast_slice(&scene.cluster_verts), bytemuck::cast_slice(&scene.tris), wgpu::BufferUsages::COPY_SRC));
        let clusters = source.map(|s|s.clusters.clone()).unwrap_or_else(||buffer(gpu, "clusters", if scene.clusters.is_empty() {&[0u8;std::mem::size_of::<crate::cluster::GpuCluster>()]} else {bytemuck::cast_slice(&scene.clusters)}, u | wgpu::BufferUsages::COPY_SRC));
        let instances = buffer(gpu, "instances", if scene.instances.is_empty() {&[0u8;std::mem::size_of::<crate::scene::GpuInstance>()]} else {bytemuck::cast_slice(&scene.instances)}, u | wgpu::BufferUsages::COPY_SRC);
        let materials = buffer(gpu, "materials", if scene.materials.is_empty() {&[0u8;std::mem::size_of::<crate::scene::Material>()]} else {bytemuck::cast_slice(&scene.materials)}, u | wgpu::BufferUsages::COPY_SRC);
        // Never empty: a binding needs at least one element.
        let car_list = if scene.car_materials.is_empty() { vec![crate::scene::GpuCarMaterial::default()] } else { scene.car_materials.clone() };
        let solids = scene.solid_occluders();
        let solid_count = solids.len() as u32;
        startup.mark("geometry_material_buffers");
        crate::slowly::pause().await;
        crate::foliage_representation::validate_bindings(scene).expect("invalid foliage representation bindings");
        let replacement_words = crate::voxel_forest::replacement_materials(scene);
        let voxel_replacement = buffer(gpu, "voxel crown replacement", bytemuck::cast_slice(&replacement_words), u | wgpu::BufferUsages::COPY_SRC);
        let wind = crate::wind::WindRenderer::for_scene(gpu, &instances, &voxel_replacement, scene)
            .expect("scene exceeds bounded wind storage");
        startup.mark("foliage_validation_wind_resources");
        crate::slowly::pause().await;
        let albedo_src: Vec<Option<&image::RgbaImage>> = scene.textures.iter().map(|t| Some(&t.rgba)).collect();
        // Continuous alpha must average coverage naturally. Applying foliage's
        // threshold-preserving mip scale to glass/decals changes their opacity.
        use crate::texture_cache::Cutout;
        let mut cutout_layers = vec![Cutout::Balanced; scene.textures.len()];
        for &layer in &scene.halftone_layers {
            if let Some(cutout) = cutout_layers.get_mut(layer as usize) { *cutout = Cutout::Halftone; }
        }
        for &layer in &scene.continuous_alpha_layers {
            if let Some(cutout) = cutout_layers.get_mut(layer as usize) { *cutout = Cutout::No; }
        }
        for &material in scene.blended_materials.keys() {
            let layer = scene.materials[material as usize].layer;
            if layer >= 0 { cutout_layers[layer as usize] = Cutout::No; }
        }
        // Nor is the alpha of SKIN with HAIR a hole: it says which of the two a
        // texel is, and hair (0) keeps its own colour. Taken for a cutout, a
        // head's scalp was filled in with the skin round it.
        for m in &scene.materials {
            if m.layer >= 0 && m.flags & (crate::scene::SKIN | crate::scene::HAIR) == crate::scene::SKIN | crate::scene::HAIR {
                cutout_layers[m.layer as usize] = Cutout::No;
            }
        }
        // BC7 where the device has it; screen layers are drawn into (RGBA8).
        let encoding = crate::texture_stream::compression(gpu);
        let albedo_encoding = if scene.screen_layers.is_empty() { encoding } else { crate::texture_stream::Encoding::Rgba8 };
        // Streamed layers start with their small mips (texture_stream.rs).
        // Not with the portable renderer: its shader has no LOD floor.
        let (stream_scene, stream_generated) = match crate::switches::TEXTURE_STREAMING.var().as_deref() {
            Ok("0") => (false, false),
            Ok("1") => (true, true),
            // A browser bakes on the page's only thread: every layer streams,
            // one a frame, so a scene never stalls the page for seconds.
            _ if cfg!(target_arch = "wasm32") => (stream_generated, stream_generated),
            // Phones and tablets: baking WTA's 40 layers took 18 s of a Tab
            // S9+ start (10 December 2026). A worker bakes them after the
            // first frame instead; samples clamp to what is resident.
            _ if cfg!(feature = "phone") => (true, true),
            _ => (scene.texture_streaming, stream_generated),
        };
        let can_stream = (stream_scene || stream_generated)
            && !(scene.procedural_terrain.is_some() && crate::portable::wanted(gpu));
        let streamed: Vec<bool> = (0..scene.textures.len()).map(|l| {
            let layer = l as u32;
            can_stream && !scene.screen_layers.contains(&layer) && !scene.picture_layers.contains(&layer)
                && (stream_scene || (stream_generated && scene.generated_textures.contains_key(&layer)))
        }).collect();
        // Generated layers keep compact previews in the scene. Initialize only
        // their mip tails here, then generate both full maps together below.
        let tails: Vec<bool> = streamed.iter().enumerate().map(|(l, &stream)| stream || scene.generated_textures.contains_key(&(l as u32))).collect();
        // Streaming defers uploads, but the allocation always contains the whole
        // resident mip chain. Apply the scene budget before allocating or baking.
        // Phones and tablets draw at most ~1200 lines: half-size layers
        // (a quarter of the memory and of the baking).
        let phone_bias = if cfg!(feature = "phone") { 1 } else { 0 };
        let max_bias = NORMAL_SIZE.ilog2() - 2;
        let mut bias = u32::from(scene.graphics.texture_mip_bias).max(phone_bias).min(max_bias);
        // A memory budget for the two arrays: every layer costs the full
        // layer size, however small its source. Warp Theft Auto's street
        // props took it to 64 albedo + 91 normal layers, 1.9 GB of RGBA8 in
        // a browser (no BC7 there), and Chromium ran out of GPU memory
        // (release check, 10 December 2026). Over the budget, drop top mips
        // until it fits (the renderer's log line shows the layer size).
        // Renderable screen layers keep their size: only scenes without
        // them shrink.
        if scene.screen_layers.is_empty() {
            let normal_layers = scene.textures.len() + scene.textures.iter().filter(|t| t.orm.is_some()).count();
            while bias < max_bias && texture_array_bytes(scene.textures.len(), TEXTURE_SIZE >> bias, albedo_encoding)
                + texture_array_bytes(normal_layers, NORMAL_SIZE >> bias, encoding) > TEXTURE_ARRAY_BUDGET { bias += 1; }
        }
        let albedo_size = if scene.screen_layers.is_empty() { TEXTURE_SIZE >> bias } else { TEXTURE_SIZE };
        let normal_size = NORMAL_SIZE >> bias;
        let pipelines_only = PIPELINES_ONLY.load(std::sync::atomic::Ordering::Relaxed);
        let albedo = if pipelines_only {
            texture_array_built(gpu, "albedo", &[None], albedo_size, wgpu::TextureFormat::Rgba8UnormSrgb, albedo_encoding, [255; 4], &[Cutout::Balanced], &[false], &mut startup).await
        } else {
            texture_array(gpu, "albedo", &albedo_src, albedo_size, wgpu::TextureFormat::Rgba8UnormSrgb, albedo_encoding, [255; 4], &cutout_layers, &tails, &mut startup).await
        };
        let albedo_view = albedo.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        startup.mark("albedo_array");
        crate::slowly::pause().await;
        // Normal maps, same layers; flat where a texture has none. Material
        // maps (occlusion, roughness, metalness) follow as extra layers.
        let mut normal_src: Vec<Option<&image::RgbaImage>> = scene.textures.iter().map(|t| t.normal.as_ref()).collect();
        let mut normal_streamed = tails;
        let mut material_maps = vec![None; scene.textures.len()];
        for (layer, t) in scene.textures.iter().enumerate() {
            if let Some(orm) = &t.orm {
                material_maps[layer] = Some(normal_src.len() as u32);
                normal_src.push(Some(orm));
                normal_streamed.push(streamed[layer]);
            }
        }
        let normals = if pipelines_only {
            texture_array_built(gpu, "normals", &[None], normal_size, wgpu::TextureFormat::Rgba8Unorm, encoding, [128, 128, 255, 255], &[], &[false], &mut startup).await
        } else {
            texture_array(gpu, "normals", &normal_src, normal_size, wgpu::TextureFormat::Rgba8Unorm, encoding, [128, 128, 255, 255], &[], &normal_streamed, &mut startup).await
        };
        startup.mark("normal_array");
        crate::slowly::pause().await;
        let floor = |size: u32, streamed: bool| if streamed { (size.ilog2() - crate::texture_stream::TAIL.min(size).ilog2()) as f32 } else { 0.0 };
        let layer_maps: Vec<[u32; 4]> = (0..scene.textures.len()).map(|l| crate::material_maps::layer_word(material_maps[l],
            floor(albedo_size, streamed[l]), floor(normal_size, streamed[l]))).collect();
        // A browser bakes on the page's one thread, where this pass took
    // over a second a cutout layer: it keeps the plain mips.
    let linear_cutout_rgb = !crate::switches::CUTOUT_LINEAR_RGB.off() && !cfg!(target_arch = "wasm32");
        let settings = |size, format, fill, cutout| crate::texture_cache::Settings { size, format, fill, cutout, linear_cutout_rgb };
        let encodings = [albedo_encoding, encoding];
        let mut jobs = Vec::new();
        let mut baked_now = Vec::new();
        for (l, t) in scene.textures.iter().enumerate() {
            let layer = l as u32;
            let generate = scene.generated_textures.get(&layer).cloned();
            if pipelines_only || (!streamed[l] && generate.is_none()) { continue; }
            let (rgba, normal) = if generate.is_some() { (None, None) } else { (Some(t.rgba.clone()), t.normal.clone()) };
            let normal_settings = settings(normal_size, wgpu::TextureFormat::Rgba8Unorm, [128, 128, 255, 255], Cutout::No);
            let albedo_settings = settings(albedo_size, wgpu::TextureFormat::Rgba8UnormSrgb, [255; 4], cutout_layers[l]);
            // A generated layer is cached by its recipe (name, preview, build).
            let key = |s| generate.as_ref().and_then(|_| crate::texture_cache::generated_key(&t.name, &t.rgba, t.normal.as_ref(), s));
            // Non-streamed material maps were already uploaded with the ordinary normals.
            let material = material_maps[l].filter(|_| streamed[l]).map(|at| crate::texture_stream::Job {
                source: t.orm.clone(), array_layer: at, settings: normal_settings, key: None,
            });
            let job = crate::texture_stream::LayerJobs {
                albedo: crate::texture_stream::Job { source: rgba, array_layer: layer, settings: albedo_settings, key: key(albedo_settings) },
                normal: crate::texture_stream::Job { source: normal, array_layer: layer, settings: normal_settings, key: key(normal_settings) },
                layer, generate, material,
            };
            if streamed[l] { jobs.push(job); } else { baked_now.push(job); }
        }
        // Generated layers wanted at creation (headless captures) bake on
        // several workers: each face bake is mostly serial (fitting, settling,
        // normals), and WTA's took 71 s one after another on the ManCave.
        // Each one uploads as it is done, so staging never piles up.
        #[cfg(target_arch = "wasm32")]
        for job in baked_now.drain(..) {
            job.build(encodings).upload(gpu, &albedo, &normals, encodings);
            gpu.submit([]);
            crate::slowly::pause().await;
        }
        if !baked_now.is_empty() {
            let workers = crate::par::workers().div_ceil(3).clamp(1, 8).min(baked_now.len());
            let queue = std::sync::Mutex::new(baked_now.into_iter());
            let (send, done) = std::sync::mpsc::sync_channel::<crate::texture_stream::Ready>(workers);
            crate::par::scope(|sc| {
                for _ in 0..workers {
                    let (queue, send) = (&queue, send.clone());
                    sc.spawn(move || loop {
                        let Some(job) = queue.lock().unwrap().next() else { break };
                        if send.send(job.build(encodings)).is_err() { break; }
                    });
                }
                drop(send);
                for ready in done {
                    ready.upload(gpu, &albedo, &normals, encodings);
                    gpu.submit([]);
                }
            });
        }
        let texture_stream = (!jobs.is_empty()).then(|| crate::texture_stream::Stream::start(jobs, encodings, material_maps));
        let normals_view = normals.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        if !scene.generated_textures.is_empty() { startup.mark("generated_textures"); }
        let samp = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        // A cropped plant is a single photograph, not a tiling surface.
        // Clamp both axes so anisotropic taps cannot wrap roots into tips.
        let plant_samp = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let compact_shade = gpu.limits.max_sampled_textures_per_shader_stage < shade_sampled_textures() || crate::switches::COMPACT_SHADE.on()
            || FORCE_COMPACT_SHADE.load(std::sync::atomic::Ordering::Relaxed)
            || (scene.graphics.compact_shade && !crate::switches::COMPACT_SHADE.off());
        let scene_bindings = scene_layout_bindings();
        let compact_scene_layout = compact_shade.then(|| layout(gpu, "compact material lighting",
            &shade_subset(&scene_bindings, true, COMPACT_SHADE_SCENE)));
        let mut scene_entries = layout_entries(&scene_bindings);
        for entry in &mut scene_entries {
            if entry.binding == 29 { entry.visibility = wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE; }
        }
        let scene_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene"), entries: &scene_entries,
        });
        let voxel_scene_bindings: Vec<_> = scene_bindings.iter().copied()
            .filter(|(binding, _)| crate::voxel_forest::SCENE_BINDINGS.contains(binding)).collect();
        let voxel_scene_layout = layout(gpu, "voxel lighting scene", &voxel_scene_bindings);
        startup.mark("scene_samplers_layouts");
        // Glass is the visibility buffer's; the low tier draws blended materials itself.
        let transparency = if vb { crate::transparency::Transparency::new(gpu, scene, &scene_layout) } else { None };
        crate::motion::warm(gpu);
        crate::volumetric::warm(gpu);
        startup.mark("transparency_resources_pipelines");
        crate::slowly::pause().await;
        let grass = crate::grass::GrassRenderer::new(gpu, scene, &scene_layout, &instances, wind.buffer());
        startup.mark("grass_resources_pipelines");
        crate::slowly::pause().await;
        let meadow = crate::meadow::MeadowRenderer::new(gpu, scene, &scene_layout)
            .expect("invalid procedural meadow scene");
        startup.mark("meadow_resources_pipelines");
        crate::slowly::pause().await;
        let volume_view_layout=crate::volume_view::create_layout(&gpu.device);
        let far_grass = scene.far_grass.as_ref().map(|field|
            // Far grass uses physical-lighting inputs only. Reuse the reduced
            // volume scene layout rather than unused material/track textures;
            // the full layout would exceed the portable16 sampled-texture cap.
            crate::far_grass::FarGrassRenderer::new(gpu, field, &voxel_scene_layout, &volume_view_layout)
                .expect("invalid far grass field"));
        startup.mark("far_grass_resources_pipelines");
        crate::slowly::pause().await;
        crate::aggregate_lod::validate_scene(scene).expect("valid aggregate scene");
        let aggregate_lod=scene.aggregate_lod.as_ref().map(|s|crate::aggregate_lod::Selector::new(gpu,s))
            .transpose().expect("invalid aggregate error selection");
        let forest_lighting_layout = layout(gpu, "forest lighting", &voxel_scene_bindings.iter().copied()
            .filter(|(binding,_)|crate::voxel_forest::FOREST_LIGHTING_BINDINGS.contains(binding)).collect::<Vec<_>>());
        let voxel_forest = crate::voxel_forest::VoxelRenderer::new(gpu, scene, &instances, &forest_lighting_layout, &volume_view_layout,forest_assets);
        let gpu_forest=scene.gpu_forest.as_ref().map(|spec| crate::foliage_runtime::Runtime::new(gpu,spec,&instances,
            voxel_forest.as_ref().expect("GPU forest volumes").tree_buffer()).map(|runtime|(runtime,spec.first_owner)))
            .transpose().expect("invalid GPU forest runtime");
        let shadow_damage=scene.gpu_forest.as_ref().map(|spec|crate::shadow_damage::Damage::new(gpu,&instances,voxel_forest.as_ref().unwrap().tree_buffer(),&gpu_forest.as_ref().unwrap().0.choices,
            [scene.instances.len()as u32,(voxel_forest.as_ref().unwrap().tree_buffer().size()/96)as u32,spec.slots,spec.first_owner])).transpose().expect("invalid forest shadow damage cache");
        // Scene::sun_clipmap: the same cache for instances alone, without a forest.
        let shadow_damage=shadow_damage.or_else(||(scene.sun_clipmap && sun_clipmap_requested() && vb && !scene.instances.is_empty()).then(|| {
            let empty=|label|gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some(label),size:96,usage:wgpu::BufferUsages::STORAGE,mapped_at_creation:false});
            crate::shadow_damage::Damage::new(gpu,&instances,&empty("no voxel casters"),&empty("no branch slots"),[scene.instances.len() as u32,0,0,0])
                .inspect_err(|e|eprintln!("Scene::sun_clipmap: {e}; using the separate sun maps")).ok()
        }).flatten());
        let legacy_shadow_wind=!scene.tree_wind_meshes.is_empty() || !scene.tree_wind_batches.is_empty() || !scene.tree_wind_ranges.is_empty() || scene.instances.iter().any(|i|i.sphere[3]>=0. && (i.first_cluster!=0 || i.cluster_count!=0) && i.flags&crate::scene::PART_WIND==0 && i.flags&(crate::scene::FOLIAGE|crate::scene::WIND_GRASS)!=0);
        if let (Some(voxels),Some((forest,_)))=(&voxel_forest,&gpu_forest){voxels.initialize_pages(gpu,forest).expect("invalid voxel cache publication");}
        let foliage_world=scene.foliage_world.as_ref().map(|field|
            crate::foliage_world_render::WorldRenderer::new(gpu,field,scene.instances.len()as u32,
                &voxel_scene_layout,&volume_view_layout,scene.foliage_world_error_pixels))
            .transpose().expect("invalid world foliage provider");
        let replacement_plan=scene.foliage_world.as_ref().map(|field|
            crate::source_replacement::Plan::new(scene,&field.groups)).transpose().expect("invalid whole-owner source replacement");
        let source_replacement=replacement_plan.as_ref().map(|plan|crate::source_replacement::Selector::new(gpu,plan))
            .transpose().expect("invalid source replacement selector");
        let source_readiness=scene.foliage_world.as_ref().map(|field| {
            let ready:Vec<_>=field.groups.iter().map(|group|crate::source_replacement::Readiness {
                generation:group.generation,ready:1,valid:1,frame_generation:0}).collect();
            buffer(gpu,"world foliage immutable readiness",bytemuck::cast_slice(&ready),wgpu::BufferUsages::STORAGE)
        });
        startup.mark("voxel_forest_resources_pipelines");
        crate::slowly::pause().await;
        let part_wind = if scene.part_wind.is_empty() && scene.part_attachments.is_empty() { None } else {
            Some(crate::part_wind::PartWindRenderer::new(gpu, &scene.part_wind, &scene.part_attachments,
                &scene.instances, &instances,
                scene.voxel_forest.as_ref().zip(voxel_forest.as_ref().map(|f| f.tree_buffer())))
                .expect("invalid procedural vegetation part hierarchy"))
        };
        let baked_animations = scene.baked_animations.as_ref().map(|animation|
            crate::baked_animation::AnimationRenderer::new(gpu, animation, &scene.instances, &instances)
                .expect("invalid baked animation scene"));
        let skinning = if scene.skinning.actors.is_empty() { None } else {
            Some(crate::skinning::SkinningRenderer::slowly(gpu, &scene.skinning, &scene.vertices, &scene.instances, &topology, &instances).await
                .expect("invalid weighted skinning scene"))
        };
        // Strand hair draws in the visibility buffer's frame only.
        let hair = skinning.as_ref().filter(|_| vb && !scene.hair_grooms.is_empty()).map(|s| {
            std::sync::Mutex::new(crate::humans::PlayerStrands::new(gpu, &scene.hair_grooms, &scene.hair_strands,
                &scene.skinning.actors, &scene.instances, &instances, s.palette_buffer()))
        });
        let debris = scene.debris.map(|spec| crate::debris::DebrisRenderer::new(gpu, spec, &instances));
        let crowd = scene.crowd.map(|spec| crate::crowd::CrowdRenderer::new(gpu, &spec, &instances));
        let swarm = scene.swarm.map(|spec| crate::swarm::SwarmRenderer::new(gpu, spec, &instances));
        startup.mark("part_wind_animation_resources");
        crate::slowly::pause().await;
        let grass_lighting=crate::grass_lighting::Resources::new(gpu,scene.far_grass.as_ref().zip(far_grass.as_ref()),scene.terrain_visual_offset_m);
        startup.mark("grass_lighting_resources");
        // Clustered lights (opt-in) keep their shadow tiles in extra layers
        // of the spot shadow array, so shade binds no further texture.
        let clustered_on=crate::clustered_lights::enabled(scene.graphics.clustered_lights)
            && !compact_shade && crate::switches::SIMPLE_LIGHTING.var().map_or(!scene.graphics.simple_lighting,|v|v!="1");
        let clustered_budget=crate::clustered_lights::budget(clustered_on);
        let headlights=crate::headlights::Resources::with_layers(gpu,clustered_budget.layers);
        let tracks=crate::tracks::Resources::new(gpu);
        startup.mark("headlight_track_resources");
        crate::slowly::pause().await;
        let hf = scene.heightfield.clone();
        let (hw, hh, hdata) = if hf.w > 1 && hf.h > 1 { (hf.w, hf.h, hf.heights.clone()) } else { (2, 2, vec![-1e9f32; 4]) };
        // Green holds the baked sun visibility (Scene::terrain_sun), 1 without one.
        let sun_ok = scene.terrain_sun.len() == hdata.len();
        let hdata: Vec<f32> = hdata.iter().enumerate().flat_map(|(i, &h)| [h, if sun_ok { scene.terrain_sun[i] } else { 1.0 }]).collect();
        let hf_tex = gpu.device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("heightfield"),
                size: wgpu::Extent3d { width: hw, height: hh, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rg32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            Default::default(),
            bytemuck::cast_slice(&hdata),
        );

        let height_view=hf_tex.create_view(&Default::default());
        startup.mark("heightfield_clone_upload");
        crate::slowly::pause().await;
        let world_visibility=crate::world_visibility::Resources::new(gpu,scene,&height_view)
            .expect("world terrain visibility resources");
        startup.mark("world_terrain_hierarchy");
        crate::slowly::pause().await;
        let far_sun=crate::far_sun::Resources::new(gpu,scene,vb);
        startup.mark("far_sun_resources");
        crate::slowly::pause().await;
        let foliage_sun_pages=crate::foliage_sun_pages::Resources::new(gpu,scene).expect("foliage sun pages");
        // The terrain hierarchy is built once; the sun page table is copied in
        // again each frame it can change (frame_output_into).
        let scene_tables = crate::scene_tables::SceneTables::new(gpu, &scene.materials, &car_list, &solids, &scene.tree_rig, &scene.aux, &replacement_words,
            &crate::material_maps::Extension::new(layer_maps, scene), topology.starts(),
            [world_visibility.buffer.size(), foliage_sun_pages.metadata.size(), crate::clustered_lights::arena_bytes(clustered_on,clustered_budget)]);
        let procedural_terrain = scene.procedural_terrain.clone().map(|spec| crate::procedural_terrain::TerrainRenderer::new(gpu, spec, &topology, &clusters, &scene_tables));
        let clustered=crate::clustered_lights::Resources::new(gpu,clustered_on,clustered_budget,&scene_tables.buffer,scene_tables.clustered);
        if scene_tables.buffer.size() > gpu.limits.max_storage_buffer_binding_size as u64 {
            panic!("scene tables need {} bytes, over the device's {} byte storage binding", scene_tables.buffer.size(), gpu.limits.max_storage_buffer_binding_size);
        }
        {
            let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("scene table copies") });
            // A disabled or baked hierarchy is a placeholder that shading never reads.
            if world_visibility.enabled && !world_visibility.baked { scene_tables.copy_in(&mut enc, &world_visibility.buffer, scene_tables.terrain); }
            if foliage_sun_pages.enabled { scene_tables.copy_in(&mut enc, &foliage_sun_pages.metadata, scene_tables.sun); }
            gpu.submit([enc.finish()]);
        }
        startup.mark("foliage_sun_page_resources");
        crate::slowly::pause().await;
        let meadow_substrate_enabled = crate::meadow_substrate::enabled(
            crate::switches::MEADOW_AGGREGATE.on(),
            crate::switches::MEADOW_SUBSTRATE.get().as_deref(),
        );
        let meadow_contact_ao = crate::switches::MEADOW_CONTACT_AO.on();
        let meadow_substrate_settings = crate::meadow_substrate::Uniform::from_field(
            scene.meadow.as_ref(), meadow_substrate_enabled || meadow_contact_ao,
        ).expect("invalid meadow substrate material").with_features(meadow_substrate_enabled, meadow_contact_ao);
        if meadow_contact_ao {
            eprintln!("GPU meadow contact AO: actual strength {}; analytic retained-root basal footprint, terrain diffuse skylight only, not a cast shadow",
                f32::from_bits(meadow_substrate_settings.control[3]));
        }
        let meadow_substrate = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shared meadow substrate material"),
            contents: bytemuck::bytes_of(&meadow_substrate_settings),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let meadow_edge_fallback = buffer(gpu, "disabled meadow edge occupancy", &[0; 256], wgpu::BufferUsages::STORAGE);
        let meadow_edge_buffer = meadow.as_ref().and_then(|m| m.edge_shadow_buffer()).unwrap_or(&meadow_edge_fallback);
        assert!(!(far_sun.enabled && foliage_sun_pages.enabled),"choose paged foliage or legacy experimental far sun map, not both");
        let noise_view = crate::noise_field::texture(gpu, scene.noise.as_ref());
        let light_shapes = crate::light_shapes::LightShapes::new(gpu);
        let make_scene_bind = |compact_layout:Option<&wgpu::BindGroupLayout>, headlight_view:&wgpu::TextureView, far_view:&wgpu::TextureView, instance_data:&wgpu::Buffer, wind_data:&wgpu::Buffer| bind(
            gpu,
            compact_layout.unwrap_or(&scene_layout),
            &shade_subset(&[
                (0, topology.buffer.as_entire_binding()),
                (3, clusters.as_entire_binding()),
                (4, instance_data.as_entire_binding()),
                (5, scene_tables.buffer.as_entire_binding()),
                (6, wgpu::BindingResource::TextureView(&albedo_view)),
                (7, wgpu::BindingResource::Sampler(&samp)),
                (9, wgpu::BindingResource::TextureView(&normals_view)),
                (10, wgpu::BindingResource::Sampler(&plant_samp)),
                (12, wind_data.as_entire_binding()),
                (13, grass_lighting.uniform.as_entire_binding()),
                (14, wgpu::BindingResource::TextureView(&grass_lighting.terrain)),
                (15, wgpu::BindingResource::TextureView(&grass_lighting.coverage)),
                (16, wgpu::BindingResource::TextureView(&grass_lighting.tiles)),
                (17, headlights.uniform.as_entire_binding()),
                (18, wgpu::BindingResource::TextureView(headlight_view)),
                (20, wgpu::BindingResource::TextureView(&tracks.atlas_view)),
                (21, wgpu::BindingResource::TextureView(&tracks.lookup_view)),
                (22, far_sun.uniform.as_entire_binding()),
                (23, wgpu::BindingResource::TextureView(far_view)),
                (25, world_visibility.uniform.as_entire_binding()),
                (27, meadow_substrate.as_entire_binding()),
                (28, wgpu::BindingResource::TextureView(&noise_view)),
                (29, meadow_edge_buffer.as_entire_binding()),
                (30, wgpu::BindingResource::TextureView(&light_shapes.view)),
            ], compact_layout.is_some(), COMPACT_SHADE_SCENE),
        );
        let sampled_far=if foliage_sun_pages.enabled {&foliage_sun_pages.sampled}else{&far_sun.view};
        let scene_bind=make_scene_bind(None,&headlights.sampled,sampled_far,&instances,wind.buffer());
        let compact_shade_scene = compact_scene_layout.as_ref().map(|layout|
            make_scene_bind(Some(layout), &headlights.sampled, sampled_far, &instances, wind.buffer()));
        let shadow_scene_bind=make_scene_bind(None,&headlights.empty,&far_sun.empty,&instances,wind.buffer());
        let far_sun_scene_bind=make_scene_bind(None,&headlights.empty,&far_sun.empty,&far_sun.instances,&far_sun.wind);
        let foliage_sun_scene_bind=make_scene_bind(None,&headlights.empty,&foliage_sun_pages.empty,&foliage_sun_pages.instances,&foliage_sun_pages.wind);
        // Cull consumes four buffers, not the full material/lighting layout.
        // Spatial grouping, sun owners and cluster traversal keep this layout
        // within the device's sixteen-storage-buffer stage limit.
        let cull_scene_bindings:Vec<_>=scene_bindings.iter().copied()
            .filter(|(binding,_)|crate::cull_groups::SCENE_BINDINGS.contains(binding)).collect();
        let cull_scene_layout=layout(gpu,"cull scene",&cull_scene_bindings);
        let make_cull_bind=|instance_data:&wgpu::Buffer,wind_data:&wgpu::Buffer|bind(gpu,&cull_scene_layout,&[
            (3,clusters.as_entire_binding()),(4,instance_data.as_entire_binding()),
            (12,wind_data.as_entire_binding())]);
        let cull_scene_bind=make_cull_bind(&instances,wind.buffer());
        let far_cull_scene_bind=make_cull_bind(&far_sun.instances,&far_sun.wind);
        let foliage_cull_scene_bind=make_cull_bind(&foliage_sun_pages.instances,&foliage_sun_pages.wind);
        let instance_groups=crate::cull_groups::Resources::new(gpu,&scene.instances,&instances,wind.buffer(),replacement_plan.as_ref(),scene.graphics.instance_groups)
            .expect("invalid spatial instance group resources");
        let receiver_demand=crate::receiver_shadow_demand::Resources::new(gpu,&instances,wind.buffer(),&clusters,scene.instances.len()as u32)
            .expect("invalid receiver shadow demand resources");
        let meadow_receivers=if receiver_demand.enabled() {
            scene.meadow.as_ref().map(|field|crate::meadow_shadow_receivers::MeadowReceivers::new(
                field,meadow.as_ref().is_some_and(|m|m.aggregate_enabled()))).transpose()
                .expect("invalid meadow receiver support")
        } else {None};
        let cluster_traversal=crate::cluster_traversal::Resources::new(gpu,scene)
            .expect("invalid shared cluster traversal resources");
        let voxel_resources = [
            (4, instances.as_entire_binding()),
            (12,wind.buffer().as_entire_binding()),
            (13, grass_lighting.uniform.as_entire_binding()),
            (14, wgpu::BindingResource::TextureView(&grass_lighting.terrain)),
            (15, wgpu::BindingResource::TextureView(&grass_lighting.coverage)),
            (16, wgpu::BindingResource::TextureView(&grass_lighting.tiles)),
            (17, headlights.uniform.as_entire_binding()),
            (18, wgpu::BindingResource::TextureView(&headlights.sampled)),
            (22, far_sun.uniform.as_entire_binding()),
            (23, wgpu::BindingResource::TextureView(sampled_far)),
            (25, world_visibility.uniform.as_entire_binding()),
            (5, scene_tables.buffer.as_entire_binding()),
        ];
        let voxel_scene_bind = bind(gpu, &voxel_scene_layout, &voxel_resources);
        let forest_lighting_bind = bind(gpu, &forest_lighting_layout, &voxel_resources.iter()
            .filter(|(binding,_)|crate::voxel_forest::FOREST_LIGHTING_BINDINGS.contains(binding)).cloned().collect::<Vec<_>>());
        let view_cull_layout = layout(gpu, "view cull", &[(0, uniform()), (1, storage(false)), (2, storage(false)), (5, storage(true)), (6, uniform()),
            (7,wgpu::BindingType::Texture {sample_type:wgpu::TextureSampleType::Float {filterable:false},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}),
            (8,storage(true)),(10,storage(false)),(14,storage(false)),(15,uniform())].into_iter()
            .filter(|(binding,_)|*binding!=14||receiver_demand.enabled()).collect::<Vec<_>>());
        // Only raster's vertex stage reads the visible list, draws and foliage
        // choices; fragments would otherwise count them against the 8 storage
        // buffers per stage beside the scene's.
        let mut view_raster_entries = layout_entries(&[(0, uniform()), (1, storage(true)), (2, storage(true)), (4, storage(true))]);
        for entry in &mut view_raster_entries { if entry.binding != 0 { entry.visibility = wgpu::ShaderStages::VERTEX; } }
        let view_raster_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("view raster"), entries: &view_raster_entries });
        let shade_layout = layout(gpu, "shade", &shade_subset(&shade_layout_bindings(), compact_shade, COMPACT_SHADE_VIEW));
        let simple_lighting=compact_shade || crate::switches::SIMPLE_LIGHTING.var().map_or(scene.graphics.simple_lighting,|v|v=="1");
        let empty_gi_volume = scene.heightfield.heights.iter().all(|&h| h <= -6e4) && scene.voxel_forest.is_none() && scene.foliage_world.is_none()
            && !scene.instances.iter().any(|i| i.flags & crate::scene::FOLIAGE != 0);
        // The atomic grid adds one storage buffer to the full shade layout.
        // Reserve only its 24 rows and only where the pipelines can run.
        let can_bounce_sun = vb && !simple_lighting && !empty_gi_volume && !crate::switches::SKY_VIS_CACHE.off()
            && gpu.limits.max_storage_buffers_per_shader_stage > crate::portable::FULL_STORAGE_BUFFERS;
        let bounce_rows = if can_bounce_sun { SUN_BOUNCE_GRID[1] } else { 0 };
        let canopy = crate::canopy::CanopyClipmap::new(gpu, scene, &scene_layout, vb, bounce_rows)
            .expect("scene exceeds the bounded canopy representation");
        startup.mark("scene_bindings_canopy_resources");
        crate::slowly::pause().await;
        let tone_layout = layout(
            gpu,
            "tone",
            &[
                (0, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (1, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba8Unorm, view_dimension: wgpu::TextureViewDimension::D2 }),
                (2, uniform()),
                (3, wgpu::BindingType::Texture {sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false}),
                (4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                (5, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (6, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 }),
                (7, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (8, storage(true)),
            ],
        );
        let float_tex = |filterable| wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let taa_layout = layout(
            gpu,
            "taa",
            &[
                (0, float_tex(false)),
                (1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (2, float_tex(true)),
                (3, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 }),
                (4, uniform()),
                (5, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                (6, float_tex(false)),
                (7, float_tex(false)),
            ],
        );
        let module = |name: &str, src: &str| crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(src.into()) });
        startup.mark("postprocess_layouts");
        // On the low tier (`vb` false) none of these modules is made; every
        // pipeline below that would read one is `VbOnly(None)` or `None`.
        const VB: &str = "a visibility-buffer module on the low tier";
        let cull_mod = vb.then(|| module("cull", &cull_source_with(receiver_demand.enabled())));
        let cull_mod = || cull_mod.as_ref().expect(VB);
        startup.mark("cull_shader_module");
        crate::slowly::pause().await;
        let raster_mod = vb.then(|| module("raster", &crate::grass::raster_source()));
        let raster_mod = raster_mod.as_ref();
        startup.mark("raster_shader_module");
        crate::slowly::pause().await;
        let style_lighting = scene.style.lighting_module();
        let shade_text = if vb { crate::wind::shade_source_with(style_lighting.as_deref()) } else { String::new() };
        let shade_mod = vb.then(|| module("shade", &shade_text));
        startup.mark("shade_shader_module");
        crate::slowly::pause().await;
        // Kernels that cannot reach a hook this game changed are made from
        // the game-free module, the same text for every game (shaders::GameFree).
        if vb { crate::shaders::read_game_free_shade().await; }
        let game_free = if vb { crate::shaders::GameFree::new(&shade_text, crate::shaders::game_free_shade_source(),
            crate::shaders::customised_hooks(style_lighting.as_deref())) } else { crate::shaders::GameFree::unused() };
        let free_mod = game_free.text.as_deref().map(|text| module("shade game-free", text));
        let shade_mod_for = |entry: &str| match &free_mod { Some(free) if game_free.wants(entry) => free, _ => shade_mod.as_ref().expect(VB) };
        startup.mark("shade_game_free_module");
        crate::slowly::pause().await;
        let tone_mod = vb.then(|| module("tonemap", include_str!("shaders/tonemap.wgsl")));
        let bloom=VbOnly(vb.then(|| crate::bloom::Bloom::new(gpu)));
        let reflection_mips=VbOnly(vb.then(|| crate::reflection_mips::ReflectionMips::new(gpu)));
        let sssr=VbOnly(vb.then(|| crate::sssr::Sssr::new(gpu)));
        let auto_exposure=crate::auto_exposure::AutoExposureGpu::new(gpu, vb);
        startup.mark("tone_shader_module");
        crate::slowly::pause().await;
        let pl = |layouts: &[&wgpu::BindGroupLayout]| {
            let l: Vec<Option<&wgpu::BindGroupLayout>> = layouts.iter().map(|x| Some(*x)).collect();
            gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &l, immediate_size: 0 })
        };
        let compute = |layout: &wgpu::PipelineLayout, m: &wgpu::ShaderModule, entry: &str| {
            gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(layout),
                module: m,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: gpu.pipeline_cache(),
            })
        };
        let style_finish = scene.style.finish.as_ref().filter(|_| vb).map(|finish| {
            let source = format!("{}\n{finish}", include_str!("shaders/game_finish.wgsl"));
            let shader = module("game finish", &source);
            let layout = layout(gpu, "game finish", &[
                (0, float_tex(false)),
                (1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                (2, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 }),
            ]);
            (compute(&pl(&[&layout]), &shader, "apply_finish"), layout)
        });
        let cull_pl = pl(&[&cull_scene_layout, &view_cull_layout]);
        // Constructor-time switches permit same-binary ABBA comparisons with
        // identical assets, LOD thresholds, lighting and camera inputs.
        let cluster_buckets = !crate::switches::CLUSTER_BUCKETS.off();
        let occlusion = crate::occlusion::Resources::new(gpu,cluster_buckets,scene.gpu_forest.is_some(),vb);
        // Graphics::still_sun_guard_m, or the switch.
        let still_sun = crate::switches::STATIC_SUN_CACHE.on()
            || (vb && scene.graphics.still_sun_guard_m > 0.0 && scene.gpu_forest.is_none() && !crate::switches::STATIC_SUN_CACHE.off());
        let simple_cull=crate::switches::SIMPLE_CULL.var().map_or(scene.graphics.simple_mesh_culling,|v|v=="1")
            && plain_meshes && shadow_damage.is_none() && !instance_groups.allocated() && !cluster_traversal.enabled && !occlusion.enabled
            && !still_sun
            && !crate::switches::INSTANCE_BROADPHASE.on();
        let early_grass_cull = !crate::switches::EARLY_GRASS_CULL.off();
        let far_trees = if scene.voxel_forest.is_some() { f64::from(scene.voxel_far_distance_m) } else { 0.0 };
        let small_cluster_triangles=if simple_cull {12}else{8};
        // Quest Adreno drivers silently drop indirect draws. Plain mesh scenes
        // can use a conservative direct draw with GPU-side count rejection.
        let adreno=cfg!(target_os="android") && gpu.info.backend==wgpu::Backend::Vulkan && gpu.info.vendor==0x5143;
        let bounded_draws=plain_meshes && crate::switches::BOUNDED_DRAWS.var().map_or(adreno && simple_cull,|v|v=="1");
        let minimal_forward=if !low_tier {None} else {Some(std::sync::Mutex::new(crate::forward::Forward::slowly(gpu,scene,&materials,
                forward_source.map(|source|crate::forward::LitInputs{albedo:&albedo_view,headlights:&headlights.uniform,scene_tables:&scene_tables.buffer,instances:&instances,source,prepass:scene.materials.iter().any(|m|m.flags&crate::scene::SURFACE!=0)})).await))};
        // A volume the scene packed into aux itself (Space Racer's ambient
        // cube, Spellstorm's baked rooms) reaches the low tier's probe texture too.
        if let (Some(f),Some((offset,grid)))=(&minimal_forward,scene.irradiance_volume) {
            let start=offset+8;let n=grid.count();
            if let Some(words)=scene.aux.get(start..start+n*crate::irradiance_volume::PROBE_WORDS) {
                let probes:Vec<_>=words.chunks(crate::irradiance_volume::PROBE_WORDS).map(|w|crate::irradiance_volume::Probe{axes:std::array::from_fn(|i|Vec3::new(f32::from_bits(w[i*3]),f32::from_bits(w[i*3+1]),f32::from_bits(w[i*3+2])))}).collect();
                if probes.iter().any(|p|p.axes.iter().any(|a|a.max_element()>0.0)) {f.lock().unwrap().set_probes(gpu,grid,&probes);}
            }
        }
        if wanted {
            // Which tier draws, and why not the low one (logcat on the phone hosts).
            let skinned=!forward_lit && !scene.skinning.actors.is_empty();let debris=scene.debris.is_some_and(|d|d.capacity>0);
            let tier=if minimal_forward.is_some() {"low (forward_lit)".to_string()}
            else {format!("medium; low tier wanted but {}",[(!forward_lit,"game surface"),(!plain_meshes,"foliage/grass/terrain/crowd/wind"),(skinned,"skinned meshes"),(debris,"debris")]
                .iter().filter(|(on,_)|*on).map(|(_,why)|*why).collect::<Vec<_>>().join(", "))};
            eprintln!("graphics tier: {tier}");
            *GRAPHICS_TIER.lock().unwrap()=tier;
        } else {GRAPHICS_TIER.lock().unwrap().clear();}
        let portable=scene.procedural_terrain.as_ref().filter(|_|crate::portable::wanted(gpu)).map(|spec|std::sync::Mutex::new(
            crate::portable::Portable::new(gpu,scene,spec,&topology,&instances,&materials,&albedo,&samp)));
        let direct_bounds=bounded_draws.then(||std::sync::Mutex::new(crate::direct_draw::Bounds::new(scene,small_cluster_triangles)));
        // Opaque clusters skip the `discard` pipeline (early depth). Off with
        // a game mask, which may cut any material, and for bounded draws.
        let raster_split=cluster_buckets && !bounded_draws && !crate::shaders::has_game_mask()
            && !crate::switches::RASTER_SPLIT.off();
        let cull_constants = [("SMALL_CLUSTER_TRIANGLES",small_cluster_triangles as f64),("CLUSTER_BUCKETS", u8::from(cluster_buckets) as f64),
                              ("EARLY_GRASS_CULL", u8::from(early_grass_cull) as f64), ("VOXEL_FAR_M", far_trees), ("RASTER_SPLIT", u8::from(raster_split) as f64),
                              ("VIRTUAL_PARALLEL", u8::from(!crate::switches::VIRTUAL_SERIAL_CULL.on()) as f64)];
        let raster_constants = [("CLUSTER_BUCKETS", u8::from(cluster_buckets) as f64), ("VOXEL_FAR_M", far_trees), ("DIRECT_BOUNDED",u8::from(bounded_draws)as f64)];
        let cull_compute = |entry: &str| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry), layout: Some(&cull_pl), module: cull_mod(), entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions { constants: &cull_constants, ..Default::default() },
            cache: gpu.pipeline_cache(),
        });
        let cull = VbOnly(vb.then(|| cull_compute(if simple_cull {"cull_simple"} else {"cull"})));
        let cached_sun_cull=(shadow_damage.is_some() && vb).then(|| {
            let layout=pl(&[&cull_scene_layout,&view_cull_layout,&crate::shadow_damage::mask_layout(gpu)]);
            let make=|entry|gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label:Some(entry),layout:Some(&layout),module:cull_mod(),entry_point:Some(entry),
                compilation_options:wgpu::PipelineCompilationOptions {constants:&cull_constants,..Default::default()},cache:gpu.pipeline_cache(),
            });
            (make("cull_cached_sun"),make("cull_spatial_cached_sun"))
        });
        let static_sun = if still_sun {
            Some(crate::static_sun::StaticSun::new(gpu, scene, SHADOW_SIZE, still_sun_strips() > 1)
                .expect("static sun cache exceeds device/source limits"))
        } else { None };
        let split_sun_cull = static_sun.as_ref().filter(|_| vb).map(|_| (cull_compute("cull_sun_static"), cull_compute("cull_sun_dynamic")));
        let sun_owner_buffer = static_sun.as_ref().map(|s| s.owner_buffer().clone()).unwrap_or_else(||
            buffer(gpu, "disabled static sun owners", bytemuck::cast_slice(&[0u32,0,4,4]), wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC));
        let cull_tables = crate::cull_tables::CullTables::new(gpu, [&cluster_traversal.buffer, &instance_groups.owners, &sun_owner_buffer, &instance_groups.groups, &materials, &voxel_replacement], scene.instances.len() as u32);
        let compact_cull = (vb && crate::switches::INSTANCE_BROADPHASE.on())
            .then(|| (cull_compute("instance_broadphase"), cull_compute("instance_dispatch"), cull_compute("cull_compacted")));
        let spatial_cull=(vb && instance_groups.enabled).then(||(cull_compute("spatial_select"),cull_compute("spatial_dispatch"),cull_compute("cull_spatial")));
        let sun_spatial_cull=(vb && instance_groups.sun_enabled).then(||(cull_compute("sun_spatial_select"),cull_compute("spatial_dispatch"),cull_compute("cull_spatial")));
        let headlight_spatial_cull=(vb && instance_groups.headlight_enabled).then(||(cull_compute("headlight_spatial_select"),cull_compute("spatial_dispatch"),cull_compute("cull_spatial")));
        let finalize = VbOnly(vb.then(|| cull_compute("finalize")));
        let scatter = VbOnly(vb.then(|| cull_compute("scatter")));
        let prepare_tree_phase = (vb && occlusion.enabled).then(||cull_compute("prepare_tree_phase"));
        let recover_tree_clusters=(vb && occlusion.history_first).then(||cull_compute("recover_tree_clusters"));
        startup.mark("cull_finalize_scatter_pipelines");
        crate::slowly::pause().await;
        let raster_pl = pl(&[&scene_layout, &view_raster_layout]);
        let shadow_mask_layout=crate::shadow_damage::mask_layout(gpu);
        let cached_raster_pl=pl(&[&scene_layout,&view_raster_layout,&shadow_mask_layout]);
        let raster_pipe_with = |color: bool, sun_receiver_plane: bool, cached:bool, opaque:bool, broadcast:bool| {
            let targets = [Some(wgpu::ColorTargetState { format: if broadcast {wgpu::TextureFormat::Rgba16Float} else {wgpu::TextureFormat::R32Uint}, blend: None, write_mask: wgpu::ColorWrites::ALL })];
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(match (color,opaque) {(true,false)=>"raster",(true,true)=>"raster opaque",(false,false)=>"raster depth",(false,true)=>"raster depth opaque"}),
                layout: Some(if cached {&cached_raster_pl}else{&raster_pl}),
                vertex: wgpu::VertexState { module: raster_mod.expect(VB), entry_point: Some("vs"), compilation_options: wgpu::PipelineCompilationOptions { constants: &raster_constants, ..Default::default() }, buffers: &[] },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    // Main view: reversed Z (1 near, 0 at infinity). Shadow: ordinary.
                    depth_compare: Some(if color { wgpu::CompareFunction::Greater } else { wgpu::CompareFunction::Less }),
                    stencil: Default::default(),
                    bias: if color { Default::default() } else { wgpu::DepthBiasState { constant: 2, slope_scale: if sun_receiver_plane { 0.0 } else { 2.0 }, clamp: 0.0 } },
                }),
                multisample: Default::default(),
                // Opaque depth needs no fragment stage at all.
                fragment: (color || !opaque).then(|| wgpu::FragmentState {
                    module: raster_mod.expect(VB),
                    entry_point: Some(if broadcast {"fs_broadcast"} else if color && opaque {"fs_opaque"} else if color { "fs" } else if cached {"fs_cached_depth"} else { "fs_depth" }),
                    compilation_options: Default::default(),
                    targets: if color { &targets } else { &[] },
                }),
                multiview_mask: None,
                cache: gpu.pipeline_cache(),
            })
        };
        let raster_pipe = |color: bool, sun_receiver_plane: bool, cached:bool| raster_pipe_with(color,sun_receiver_plane,cached,false,false);
        let broadcast_raster=(vb && !scene.live_screen_feeds.is_empty()).then(||raster_pipe_with(true,false,false,false,true));
        let raster = VbOnly(vb.then(|| raster_pipe(true, false,false)));
        let raster_depth = VbOnly(vb.then(|| raster_pipe(false, false,false)));
        let raster_sun_depth = (vb && crate::switches::SUN_RECEIVER_PLANE.on())
            .then(|| raster_pipe(false, true,false));
        let raster_far_sun_depth=(vb && (far_sun.enabled || foliage_sun_pages.enabled)).then(||raster_pipe(false,true,false));
        let raster_cached_sun=(shadow_damage.is_some() && vb).then(||raster_pipe(false,raster_sun_depth.is_some(),true));
        // Clustered shadow tiles: depth as the shadow raster, plus the
        // reflective shadow map (raster.wgsl fs_rsm, clustered_lights rsm).
        let raster_rsm=clustered.rsm.as_ref().filter(|_| vb).map(|_|gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("raster shadow and rsm"), layout: Some(&raster_pl),
            vertex: wgpu::VertexState { module: raster_mod.expect(VB), entry_point: Some("vs"), compilation_options: wgpu::PipelineCompilationOptions { constants: &raster_constants, ..Default::default() }, buffers: &[] },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 } }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: raster_mod.expect(VB), entry_point: Some("fs_rsm"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: crate::clustered_lights::RSM_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None, cache: gpu.pipeline_cache() }));
        // The cached sun keeps one pipeline: its tile mask discards either way.
        let raster_opaque=(vb && raster_split).then(||[Some(raster_pipe_with(true,false,false,true,false)),Some(raster_pipe_with(false,false,false,true,false)),
            raster_sun_depth.as_ref().map(|_|raster_pipe_with(false,true,false,true,false)),raster_far_sun_depth.as_ref().map(|_|raster_pipe_with(false,true,false,true,false))]);
        startup.mark("raster_shadow_pipelines");
        crate::slowly::pause().await;
        // A stage scene (stage_sun) has tall static casters far up the sun
        // ray: the fixed 400 m reach toward the sun clipped a Space Racer
        // looping, so its shadow on a canyon wall vanished as the camera came
        // near (Joep, 10 December 2026). Its caster bounds give the depth.
        let sun_scene_bounds = (shadow_damage.is_some() || (scene.stage_sun && !crate::switches::SUN_SCENE_DEPTH.off())
            || crate::switches::SUN_SCENE_DEPTH.on())
            .then(|| std::sync::Mutex::new(crate::stability::SunSceneBounds::from_scene(scene)));
        let sun_cache_guard_m=match crate::switches::SUN_CACHE_GUARD_METRES.get() {
            None if still_sun => scene.graphics.still_sun_guard_m.clamp(0.0, 128.0),
            value => crate::static_sun::configured_guard(value.as_deref()),
        };
        let sun_guard_bounds=(sun_cache_guard_m>0.0)
            .then(||std::sync::Mutex::new(crate::stability::SunSceneBounds::from_scene(scene)));
        startup.mark("sun_scene_bounds");
        crate::slowly::pause().await;
        let lighting_scene_layout = compact_scene_layout.as_ref().unwrap_or(&scene_layout);
        let shade_pl = pl(&[lighting_scene_layout, &shade_layout, &clustered.layout]);
        let rock_variation=crate::switches::ROCK_VARIATION.on();
        let skip_hidden_meadow=meadow.as_ref().is_some_and(|m|m.skip_hidden_shade_enabled());
        let meadow_edge_enabled=meadow.as_ref().is_some_and(|m|m.edge_shadow_stats().is_some_and(|s|s.enabled));
        let shade_features=crate::shade_features::ShadeFeatures::for_scene(scene,world_visibility.enabled,foliage_sun_pages.enabled,meadow_substrate_settings.control[0]!=0 || meadow_edge_enabled);
        let sky_tiles=!simple_lighting && crate::switches::SKY_TILES.on();
        // KERN_SHADE_PROFILES: the constants are those of the smallest fixed
        // profile holding the scene's features (shade_features.rs), so games
        // with slightly different scenes compile the same kernels. Frame
        // logic below keeps the scene's exact features.
        let constant_features = (if crate::shade_features::profiles_on(compact_shade) { shade_features.profile().1 } else { shade_features }).with_forced();
        let mut shade_constants=constant_features.constants(rock_variation,skip_hidden_meadow);
        shade_constants.push(("FEATURE_CLUSTERED_LIGHTS", if clustered.enabled {1.0} else {0.0}));
        shade_constants.push(("SKY_TILES", if sky_tiles {1.0} else {0.0}));
        shade_constants.push(("WORLD_TERRAIN_BAKED", if world_visibility.baked {1.0} else {0.0}));
        // KERN_VOXEL_SURFACE=0: rasterized voxels keep their own lighting
        // (resolve and composite) instead of drawing into the scene's
        // visibility buffer for shade (VOXEL_SURFACE).
        let voxel_surface = !simple_lighting && voxel_forest.as_ref().is_some_and(|f| f.casts_sun())
            && !crate::switches::VOXEL_SURFACE.off();
        shade_constants.push(("VOXEL_OCCLUSION", if scene.style.finish.is_none() && voxel_forest.as_ref().is_some_and(|f| f.casts_sun()) && !voxel_surface {1.0} else {0.0}));
        shade_constants.push(("VOXEL_SURFACE", if voxel_surface {1.0} else {0.0}));
        // Voxel pixels in their own pass (KERN_VOXEL_PASS=0 keeps them in
        // shade): the big kernel's register footprint was the limit, not
        // their lighting (playtest cameras 2560x1440: 29-34 -> 33-38 fps,
        // frames identical).
        let voxel_pass_on = vb && voxel_surface && !crate::switches::VOXEL_PASS.off();
        shade_constants.push(("VOXEL_PASS", if voxel_pass_on {1.0} else {0.0}));
        let terrain_coarse_on = vb && !simple_lighting && shade_features.terrain && !crate::switches::TERRAIN_COARSE.off();
        shade_constants.push(("TERRAIN_COARSE", if terrain_coarse_on {1.0} else {0.0}));
        let sun_levels = if scene.sun_clipmap && shadow_damage.is_some() && static_sun.is_none() { near_levels_for(true) } else { 0 };
        if sun_maps_reach_the_trees(scene, sun_levels) { shade_constants.push(("FAR_TREE_CAST", 0.0)); }
        if let Some(m) = crate::switches::COARSE_FOOTPRINT_M.parse::<f64>() { shade_constants.push(("COARSE_FOOTPRINT_M", m)); }
        shade_constants.extend(far_crown_constants());
        // KERN_SHADE_CLASSES=0: one shade pipeline for terrain and the rest.
        let shade_classes = !simple_lighting && shade_features.terrain && !crate::switches::SHADE_CLASSES.off();
        // The terrain class keeps every feature terrain pixels can reach.
        let terrain_constants: Vec<(&'static str, f64)> = shade_constants.iter().map(|&(k, v)| match k {
            k if NOT_ON_TERRAIN.contains(&k) => (k, 0.0), _ => (k, v) })
            .chain([("SHADE_CLASS", 1.0)]).collect();
        // The split's kernels take both classes (a surface kernel for each).
        let mut split_constants = shade_constants.clone();
        // The rest class has no terrain.
        if shade_classes {
            for c in shade_constants.iter_mut() { if c.0 == "FEATURE_TERRAIN" { c.1 = 0.0; } }
        }
        shade_constants.push(("SHADE_CLASS", if shade_classes {2.0} else {0.0}));
        // Component diagnostics (Lighting::debug) are compiled out of the
        // shade pipelines; the first frame that asks for one builds the
        // diagnostic pair (shade_diagnostic). They cost 1.3-3.6 fps at the
        // playtest cameras in registers alone.
        let diagnostic_constants: Vec<(&'static str, f64)> = shade_constants.clone();
        shade_constants.push(("SHADE_DIAGNOSTICS", 0.0));
        if let Some(stage) = crate::switches::SHADE_PROBE.parse::<u32>() { shade_constants.push(("SHADE_PROBE", f64::from(stage))); }
        if crate::switches::PHONE_GI.on() { shade_constants.push(("GI_PHONE", 1.0)); }
        if crate::switches::LIGHT_TILES.off() { shade_constants.push(("LIGHT_TILES", 0.0)); }
        if crate::switches::FOOTPRINT_LOD.on() { shade_constants.push(("FOOTPRINT_LOD", 1.0)); }
        if crate::switches::COMPACT_MIRROR.on() { shade_constants.push(("COMPACT_MIRROR", 1.0)); }
        if let Some(bias) = crate::switches::ALBEDO_LOD_BIAS.parse::<f64>() { shade_constants.push(("ALBEDO_LOD_BIAS", bias)); }
        split_constants.extend(shade_constants[split_constants.len()..].iter().map(|&(k, v)| if k == "SHADE_CLASS" { (k, 0.0) } else { (k, v) }));
        let shade_entry = if compact_shade {"shade_compact"} else if simple_lighting {"shade_simple"} else {"shade"};
        let split_shade = (vb && compact_shade && (crate::switches::SPLIT_SHADE.on() || crate::switches::SPLIT_SHADE.is("2"))).then(|| {
            let write_layout = layout(gpu, "shade surface out", &[(33, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba32Uint, view_dimension: wgpu::TextureViewDimension::D2 })]);
            let read_layout = layout(gpu, "shade surface in", &[(34, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false })]);
            // The surface half has no lights: no tile list (its barriers).
            let surface_constants: Vec<(&str, f64)> = shade_constants.iter().copied().filter(|c| c.0 != "LIGHT_TILES").chain([("LIGHT_TILES", 0.0)]).collect();
            let make = |label: &str, entry: &str, group3: &wgpu::BindGroupLayout, constants: &[(&str, f64)]| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label), layout: Some(&pl(&[lighting_scene_layout, &shade_layout, &clustered.layout, group3])), module: shade_mod_for(entry), entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &game_free.constants(entry, constants), ..Default::default() }, cache: gpu.pipeline_cache(),
            });
            let surface_in = (34, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false });
            let ambient = crate::switches::SPLIT_SHADE.is("2").then(|| {
                let out = layout(gpu, "shade ambient out", &[surface_in.clone(), (36, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 })]);
                let input = layout(gpu, "shade ambient in", &[surface_in.clone(), (35, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false })]);
                (make("shade ambient", "shade_compact_ambient", &out, &surface_constants), make("shade", "shade_compact_lamps", &input, &shade_constants), out, input)
            });
            SplitShade { surface: make("shade surface", "shade_compact_surface", &write_layout, &surface_constants),
                light: make("shade", "shade_compact_light", &read_layout, &shade_constants), write_layout, read_layout, ambient }
        });
        // A car part with the game's own surface has more to store than fits
        // (shade.wgsl store_full_surface); no scene has one. The table also
        // holds settings of terrain and forest, whose bits are no real tag.
        let car_surface = scene.materials.iter().any(|m| m.flags & crate::scene::SURFACE != 0
            && (1..=scene.car_materials.len()).contains(&(crate::scene::car_tag(m.flags) as usize)));
        let plain = !voxel_surface && !shade_features.cars && !shade_features.terrain && !shade_features.grass && !shade_features.tracks && !shade_features.meadow;
        let split_full_shade = (vb && !compact_shade && !simple_lighting && !sky_tiles
            && (plain || split_classes() && !car_surface && (!voxel_surface || voxel_pass_on))
            && split_full_shade_mode() > 0).then(|| {
            let with_terms = split_full_shade_mode() == 2;
            let write_layout = layout(gpu, "shade full surface out", &[
                (33, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba32Uint, view_dimension: wgpu::TextureViewDimension::D2 }),
                (37, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None })]);
            let surface_in = (34, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false });
            let buffer = |read_only| wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None };
            let read_layout = if with_terms {
                layout(gpu, "shade full light in", &[surface_in, (38, buffer(true)), (40, buffer(true))])
            } else {
                layout(gpu, "shade full surface in", &[surface_in, (38, buffer(true))])
            };
            let group3_pl = |group3: &wgpu::BindGroupLayout| pl(&[lighting_scene_layout, &shade_layout, &clustered.layout, group3]);
            let make = |layout: &wgpu::PipelineLayout, kernel: SplitKernel|
                split_full_kernel(&gpu.device, gpu.pipeline_cache(), layout, shade_mod_for(kernel.1), &game_free, kernel, &split_constants);
            let (surface_pl, light_pl) = (group3_pl(&write_layout), group3_pl(&read_layout));
            let half_ao = (with_terms && !crate::switches::HALF_AO.off()).then(|| {
                let layout = layout(gpu, "shade half ao", &[(41, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::R32Uint, view_dimension: wgpu::TextureViewDimension::D2 })]);
                let pl = group3_pl(&layout);
                HalfAo { pipeline: make(&pl, SPLIT_HALF_AO), layout, pl }
            });
            let terms_layout = with_terms.then(|| {
                let mut entries = vec![surface_in, (38, buffer(true)), (39, buffer(false))];
                if half_ao.is_some() { entries.push((42, surface_in.1)); }
                layout(gpu, "shade full terms", &entries)
            });
            let terms_pl = terms_layout.as_ref().map(group3_pl);
            let terms = terms_layout.map(|terms_layout| (make(terms_pl.as_ref().unwrap(), if half_ao.is_some() { SPLIT_TERMS_AO } else { SPLIT_TERMS }), terms_layout));
            SplitFullShade { surface: make(&surface_pl, SPLIT_SURFACE), terrain_surface: shade_features.terrain.then(|| make(&surface_pl, SPLIT_TERRAIN_SURFACE)), game_surface: game_free.game_surface().then(|| make(&surface_pl, SPLIT_GAME_SURFACE)), light: make(&light_pl, if with_terms { SPLIT_LIGHT_TERMS } else { SPLIT_LIGHT }),
                write_layout, read_layout, terms, surface_pl, light_pl, terms_pl, half_ao, constants: split_constants.clone() }
        });
        // The one-kernel shade. With the full split and KERN_SPLIT_UNLIT no
        // frame runs it (frames without local lights run the split too, a
        // reflection probe capture as well, diagnostics have their own), so
        // it is made only if something asks ([`Renderer::shade_pipeline`]).
        let shade = std::sync::OnceLock::new();
        let unlit_split = split_full_shade.is_some() && split_unlit();
        if vb && !unlit_split {
            let _ = shade.set(shade_kernel(&gpu.device, gpu.pipeline_cache(), &shade_pl, shade_mod_for(shade_entry), &game_free, "shade", shade_entry, &shade_constants));
        }
        // The live bounce of clustered lights (rsm.wgsl), before shade.
        let rsm_pipe = |entry: &str| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label:Some(entry),layout:Some(&shade_pl),module:shade_mod_for(entry),entry_point:Some(entry),
            compilation_options:wgpu::PipelineCompilationOptions {constants:&game_free.constants(entry, &shade_constants),..Default::default()},cache: gpu.pipeline_cache(),
        });
        // Froxel fog injection: shade's groups and its own group 3 (the cells).
        let fog_out_layout = layout(gpu, "fog inject out", &fog_out_bindings());
        let fog_inject_pl = pl(&[lighting_scene_layout, &shade_layout, &clustered.layout, &fog_out_layout]);
        let probe_fog_in = layout(gpu, "probe fog in", &probe_fog_bindings());
        let probe_fog_layout = (pl(&[lighting_scene_layout, &shade_layout, &clustered.layout, &probe_fog_in]), probe_fog_in);
        let fog_inject = (vb && !simple_lighting).then(|| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label:Some("fog_inject"),layout:Some(&fog_inject_pl),module:shade_mod_for("fog_inject"),entry_point:Some("fog_inject"),
            compilation_options:wgpu::PipelineCompilationOptions {constants:&game_free.constants("fog_inject", &shade_constants),..Default::default()},cache: gpu.pipeline_cache(),
        }));
        let rsm_gather = (vb && clustered.rsm.is_some() && !simple_lighting).then(|| crate::rsm::Pipelines {
            gather: rsm_pipe("rsm_gather"), filters: [rsm_pipe("rsm_filter1"), rsm_pipe("rsm_filter2"), rsm_pipe("rsm_filter4")] });
        let voxel_depth_fallback = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("no voxel depth"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] }).create_view(&Default::default());
        let empty_layout = layout(gpu, "empty", &[]);
        let empty_bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("empty"), layout: &empty_layout, entries: &[] });
        let terrain_coarse_layout = layout(gpu, "terrain coarse out", &terrain_coarse_out_bindings());
        let terrain_coarse = terrain_coarse_on.then(|| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label:Some("terrain coarse"),layout:Some(&pl(&[&scene_layout, &shade_layout, &empty_layout, &terrain_coarse_layout])),module:shade_mod_for("terrain_coarse"),entry_point:Some("terrain_coarse"),
            compilation_options:wgpu::PipelineCompilationOptions {constants:&game_free.constants("terrain_coarse", &shade_constants),..Default::default()},cache: gpu.pipeline_cache(),
        }));
        let terrain_coarse_fallback = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("no coarse terrain"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba32Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] }).create_view(&Default::default());
        // Not where every frame runs the split (as `shade`).
        let terrain_shade = (vb && shade_classes && !unlit_split).then(|| {
            let mut constants = terrain_constants.clone();
            constants.push(("SHADE_DIAGNOSTICS", 0.0));
            if let Some(stage) = crate::switches::SHADE_PROBE.parse::<u32>() { constants.push(("SHADE_PROBE", f64::from(stage))); }
            gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label:Some("shade terrain"),layout:Some(&shade_pl),module:shade_mod_for("shade"),entry_point:Some("shade"),
                compilation_options:wgpu::PipelineCompilationOptions {constants:&game_free.constants("shade", &constants),..Default::default()},cache: gpu.pipeline_cache(),
            })
        });
        let voxel_pass = voxel_pass_on.then(|| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label:Some("shade voxels"),layout:Some(&shade_pl),module:shade_mod_for("shade_voxels"),entry_point:Some("shade_voxels"),
            compilation_options:wgpu::PipelineCompilationOptions {constants:&game_free.constants("shade_voxels", &shade_constants),..Default::default()},cache: gpu.pipeline_cache(),
        }));
        let shade_classify = VbOnly(vb.then(|| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label:Some("shade sky tiles"),layout:Some(&shade_pl),module:shade_mod_for("classify"),entry_point:Some("classify"),
            compilation_options:wgpu::PipelineCompilationOptions {constants:&game_free.constants("classify", &shade_constants),..Default::default()},cache: gpu.pipeline_cache(),
        })));
        let sky_vis_bake = (vb && !crate::switches::SKY_VIS_CACHE.off()).then(|| {
            let [sky_in, sky_out] = sky_vis_bindings();
            let inputs = layout(gpu, "sky transmittance inputs", &sky_in);
            let output = layout(gpu, "sky transmittance output", &sky_out);
            let empty = layout(gpu, "empty", &[]);
            let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("bake sky transmittance"), layout: Some(&pl(&[&empty, &inputs, &empty, &output])), module: shade_mod_for("bake_sky_visibility"),
                entry_point: Some("bake_sky_visibility"),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &game_free.constants("bake_sky_visibility", &shade_constants), ..Default::default() }, cache: gpu.pipeline_cache(),
            });
            let levels = [0u32, 1, 2].map(|l| buffer(gpu, "sky transmittance level", bytemuck::cast_slice(&[l, 0, 0, 0]), wgpu::BufferUsages::UNIFORM));
            SkyVisBake { pipeline, inputs, output, levels }
        });
        let sun_bounce = can_bounce_sun.then(|| {
            let bounce_layout = layout(gpu, "sun bounce", &sun_bounce_bindings());
            let bounce_pl = pl(&[lighting_scene_layout, &shade_layout, &clustered.layout, &bounce_layout]);
            let make = |entry: &str| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry), layout: Some(&bounce_pl), module: shade_mod_for(entry), entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &game_free.constants(entry, &shade_constants), ..Default::default() }, cache: gpu.pipeline_cache() });
            SunBounce { inject: make("sun_bounce_inject"), gather: make("sun_bounce_gather"),
                cells: gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("sun bounce cells"), size: SUN_BOUNCE_BYTES,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }), layout: bounce_layout }
        });
        startup.mark("shade_pipeline");
        crate::slowly::pause().await;
        // Tonemap and TAA read their neighbourhoods from a shared tile;
        // KERN_TILED_POST=0 selects the direct versions (same image).
        let post_entry = if crate::switches::TILED_POST.off() { "main_direct" } else { "main" };
        let tone = VbOnly(tone_mod.as_ref().map(|m| compute(&pl(&[&tone_layout]), m, post_entry)));
        let taa = VbOnly(vb.then(|| compute(&pl(&[&taa_layout]), &module("taa", include_str!("shaders/taa.wgsl")), post_entry)));
        startup.mark("tonemap_taa_pipelines");
        crate::slowly::pause().await;
        let clamp_samp = gpu.device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let density_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor { label: Some("linear canopy"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });

        let (sky_tex, sky_sh, raw_horizon_scaled, sky_scale, sky_limit, rotation) = scene_environment(gpu, scene, light);
        let shadow_samp = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        startup.mark("sky_sh_integration_upload");
        crate::slowly::pause().await;
        let query = if gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY) {
            let n = TIMESTAMP_CAPACITY;
            let qs = gpu.device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("timestamps"), ty: wgpu::QueryType::Timestamp, count: n });
            let resolve = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 8 * n as u64, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
            let read = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 8 * n as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
            Some((qs, resolve, read))
        } else {
            None
        };
        let async_gpu_profile = std::sync::Mutex::new(crate::gpu_profile::Profiler::new(query.is_some(), TIMESTAMP_CAPACITY));
        startup.mark("timestamp_resources");
        crate::slowly::pause().await;
        let exhaust=crate::exhaust::ExhaustRenderer::new(gpu, vb);
        startup.mark("exhaust_resources_pipelines");
        crate::slowly::pause().await;
        let wheel_particles=crate::wheel_particles::WheelParticles::new(gpu, vb);
        startup.mark("wheel_particle_resources_pipelines");
        crate::slowly::pause().await;
        let mut renderer=Renderer {
            resource_device: gpu.device.clone(),
            albedo_array: albedo.clone(),
            albedo_encoding,
            normal_array: normals.clone(),
            texture_stream,
            live_screens: (!scene.live_screen_feeds.is_empty()).then(|| std::sync::Mutex::new(crate::screen_feed::LiveScreens::new(gpu, &albedo, &scene.live_screen_feeds))),
            irradiance_volume: scene.irradiance_volume,
            irradiance_atlas: scene.irradiance_atlas,
            irradiance_slots_live: std::sync::atomic::AtomicU32::new(0),
            probe_visibility: scene.probe_visibility,
            visibility_uploaded: std::sync::atomic::AtomicBool::new(false),
            dents: scene.dents,
            dfao: scene.dfao,
            geometry_diagnostics,
            debug_options: Default::default(),
            upscaling: Default::default(),
            motion_blur: Default::default(),
            depth_of_field: Default::default(),
            async_gpu_profile,
            profile_sequence: std::sync::atomic::AtomicU64::new(0),
            profile_frame_id: std::sync::atomic::AtomicU64::new(u64::MAX),
            startup_profile: None,
            frame_time_ms: std::sync::atomic::AtomicU32::new((1000.0f32 / 60.0).to_bits()),
            scene_bind,
            cull_scene_bind,
            far_cull_scene_bind,
            foliage_cull_scene_bind,
            voxel_scene_bind, forest_lighting_bind,
            voxel_scene_layout,
            meadow_brick_fixture: None,
            shadow_scene_bind,
            far_sun_scene_bind,
            far_sun,
            foliage_sun_pages,
            // On by default (10 November): the synchronous check stalled the
            // CPU on the GPU for every far-sun redraw and foliage page update
            // (r61). KERN_ASYNC_SHADOW_VALIDATION=0 keeps the explicit wait.
            async_shadow_validation: (!crate::switches::ASYNC_SHADOW_VALIDATION.off())
                .then(Default::default),
            foliage_sun_scene_bind,
            foliage_page_targets:Default::default(),
            world_visibility,
            far_sun_targets: Default::default(),
            headlights,
            tracks,
            exhaust,
            wheel_particles,
            headlight_state: Default::default(),
            headlight_exclusions: Default::default(),
            camera_up_axes: Default::default(),
            camera_projections: Default::default(),
            local_light_state: Default::default(),
            clustered,
            clustered_targets: Default::default(),
            spot_falloff: Default::default(),
            spot_softness: Default::default(),
            lighting_focus: Default::default(),
            shadow_reach: Default::default(),
            sun_area: Default::default(),
            diagnostic_sun_focus: Default::default(),
            legacy_light_lookahead: crate::switches::LEGACY_LIGHT_LOOKAHEAD.on(),
            headlight_targets: Default::default(),
            instance_buffer: instances,
            wind,
            part_wind,
            foliage_seed_depth:gpu_forest.as_ref().map(|_|FoliageSeedDepth {pyramid:crate::depth_pyramid::DepthPyramid::new(gpu),targets:Default::default()}),
            gpu_forest,
            forest_snapshot_frozen: Default::default(),
            debug_jitter: Default::default(),
            temporal_capture: Default::default(),
            part_wind_lod: scene.part_wind_lod,
            aggregate_lod,
            aggregate_lod_enabled: std::sync::atomic::AtomicBool::new(true),
            baked_animations,
            skinning,
            hair,
            motion_leaf_maps: crate::motion::LeafMaps {
                tables: scene_tables.buffer.clone(), atlas: normals_view.clone(), sampler: samp.clone(),
            },
            motion_geometry: (topology.clone(), clusters.clone(),
                scene.skinning.actors.iter().map(|a| [a.owner, a.first_vertex, a.vertex_count]).collect()),
            debris,
            procedural_terrain,
            crowd,
            swarm,
            humans: std::sync::Mutex::new(None),
            fx: Default::default(),
            volumetric: Default::default(),
            sky_volume: { let slot = crate::sky_volume::SkyVolumeSlot::default(); slot.set_tables(scene.atmosphere.clone()); slot },
            sprites: Default::default(),
            gpu_particles: Default::default(),
            transparency,
            grass,
            meadow,
            meadow_substrate_enabled: meadow_substrate_settings.control[0] != 0,
            meadow_substrate_buffer: meadow_substrate,
            meadow_substrate_settings,
            grass_detail: scene.grass_detail,
            spatial_vegetation_aa: scene.spatial_vegetation_aa,
            far_grass,
            voxel_forest,
            foliage_world,source_replacement,source_readiness,
            foliage_world_enabled:std::sync::atomic::AtomicBool::new(scene.foliage_world_experimental),
            foliage_world_valid:std::sync::atomic::AtomicBool::new(true),
            foliage_world_error_pixels:scene.foliage_world_error_pixels,
            foliage_representations: scene.foliage_representations.clone(),
            foliage_representation_policy: scene.foliage_representation_policy,
            foliage_planners: Default::default(),
            view_targets: Default::default(),
            view_uniforms: Default::default(),
            frame_resources: Default::default(),
            output_view: Default::default(),
            shadow_view: Default::default(),
            volume_view_layout,
            cull,
            split_sun_cull,
            compact_cull,
            spatial_cull,
            cached_sun_cull,
            sun_spatial_cull,
            headlight_spatial_cull,
            instance_groups,
            receiver_demand,
            meadow_receivers,
            cluster_traversal,
            sun_diagnostics:Default::default(),
            headlight_diagnostics:Default::default(),
            finalize,
            scatter,
            prepare_tree_phase,recover_tree_clusters,
            occlusion,
            cluster_buckets,
            simple_lighting, full_explosions: false, compact_shade_scene,
            terrain_shadow_sun: std::sync::Mutex::new(light.terrain_shadow_sun()),
            sharp_sprites: scene.graphics.sharp_sprites,
            fx_over_sprites: scene.graphics.fx_over_sprites,
            simple_cull,
            small_cluster_vertices:small_cluster_triangles*3,
            direct_bounds,
            minimal_forward,
            portable,
            raster_large_first: crate::switches::RASTER_LARGE_FIRST.on(),
            early_grass_cull,
            raster,
            raster_depth, broadcast_raster, broadcast_view: std::sync::OnceLock::new(),
            raster_opaque,
            raster_sun_depth,
            shadows_follow_movers: scene.graphics.shadows_follow_movers,
            swaying_casters: (sun_clipmap_requested() && shadow_damage.is_some() && static_sun.is_none() && scene.gpu_forest.is_none() && legacy_shadow_wind)
                .then(||std::sync::Mutex::new(SwayingCasters::new(scene))),
            close_caster_changes: ((scene.graphics.shadows_follow_movers || shade_features.skin_hair && !crate::switches::SUN_CLOSE.off())
                && !(sun_clipmap_requested() && shadow_damage.is_some() && static_sun.is_none()))
                .then(||std::sync::Mutex::new(CloseCasterChanges {previous:scene.instances.clone(),changed:Vec::new(),overflow:false})),
            raster_cached_sun,sun_clipmap:sun_clipmap_requested() && shadow_damage.is_some() && static_sun.is_none(),clipmap_policy:std::sync::Mutex::new(None),clipmap_log:Default::default(),clipmap_bases:std::sync::Mutex::new(Vec::new()),clipmap_extents:std::sync::Mutex::new(Vec::new()),shadow_damage:std::sync::Mutex::new(shadow_damage),legacy_shadow_wind,swayed:Default::default(),sway_owed:Default::default(),
            raster_far_sun_depth,
            raster_rsm,
            probes: crate::reflection_probes::Probes::new(gpu, vb), probe_view: std::sync::OnceLock::new(), probe_split: std::sync::OnceLock::new(), probe_fog: std::sync::OnceLock::new(), probe_fog_layout,
            fog_inject, split_shade, split_full_shade, froxels: VbOnly(vb.then(|| std::sync::Mutex::new(crate::froxel_fog::FroxelVolumes::new(gpu)))),
            rsm_gather, rsm: std::sync::Mutex::new(crate::rsm::Targets::new(gpu)), bounce_voxels: scene.bounce_voxels, scene_voxels: Default::default(), voxels_uploaded: Default::default(),
            sun_scene_bounds,
            sun_guard_bounds,
            sun_cache_guard_m,
            sun_cache_anchor: Default::default(),
            wind_freeze: std::sync::Mutex::new(crate::wind::WindFreeze::configured(crate::switches::WIND_FREEZE.get().as_deref())),
            wind_freeze_pin: Default::default(),
            sun_terrain_error: crate::switches::SUN_TERRAIN_ERROR.on(),
            sun_surface_source: crate::switches::SUN_SURFACE_SOURCE.on(),
            camera_sun_occlusion: !crate::switches::CAMERA_SUN_OCCLUSION.off(),
            shade, shade_entry, shade_edge: None, lens_mask: None, unlit_split,
            shade_pl,
            fog_inject_pl, fog_out_layout,
            sky_tiles,
            shade_classify,
            voxel_depth_fallback,
            voxel_surface,
            voxel_pass,
            terrain_shade, shade_classes,
            diagnostic_constants,
            shade_diagnostic: std::sync::OnceLock::new(),
            field_features: (crate::shade_features::field_style_blocks(scene), shade_features.field_regions, shade_features.field_roads),
            shade_unlit: std::sync::Mutex::new(None),
            shade_stages: Default::default(),
            history_fallback: gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("no reflection history"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
                dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] }).create_view(&Default::default()),
            traced_reflections: !crate::switches::TRACED_REFLECTIONS.off(),
            voxel_surface_fallback: gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("no voxel surface"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
                dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba32Uint,
                usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] }).create_view(&Default::default()),
            terrain_coarse,
            terrain_coarse_targets: std::sync::Mutex::new(Vec::new()),
            terrain_coarse_fallback,
            terrain_coarse_layout,
            empty_bind,
            sky_vis_bake,
            sun_bounce,
            shade_tiles: std::sync::Mutex::new(Vec::new()),
            shade_game_free: game_free.clone(), shade_constants: shade_constants.clone(), shade_text, style_lighting, style_finish,
            shader_wind_text: crate::wind::wind_sources(crate::shaders::source),
            shader_generation: 0,
            renderer_id: NEXT_RENDERER_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            shade_features,
            cpu_spans: crate::cpu_spans::Collector::from_env(),
            empty_gi_volume,
            scene_tables,
            car_material_count: car_list.len(),
            materials,
            material_count: scene.materials.len(),
            tone,
            bloom,
            reflection_mips,
            sssr,
            light_shapes,
            auto_exposure,
            hdr_target: std::sync::Mutex::new(crate::hdr::HdrTarget::new()),
            shade_layout,
            tone_layout,
            view_cull_layout,
            view_raster_layout,
            instances: scene.instances.len() as u32,
            sky_view: sky_tex.create_view(&Default::default()),
            sky_backdrop: scene.sky_backdrop.is_some() && scene.sky.is_some(),
            sky_sh,
            sky_horizon: raw_horizon_scaled,
            sky_scale,
            sky_limit,
            sky_rotation: rotation,
            shadow_samp,
            canopies: std::sync::Mutex::new(vec![canopy]),
            instance_flags: std::sync::Mutex::new(scene.instances.iter().map(|i| i.flags).collect()),
            foliage_revision: Default::default(),
            density_sampler,
            solid_count,
            heightfield: height_view,
            hf,
            query,
            taa,
            taa_layout,
            clamp_samp,
            history: Default::default(),
            frame: Default::default(),
            shadow_cache: Default::default(),
            static_sun: static_sun.map(std::sync::Mutex::new),
            cull_tables,
            static_sun_targets: Default::default(),
            // Explicit reference switches for paired captures; both preserve
            // the existing caster geometry, filtering and daylight lighting.
            reuse_sun_texture: !crate::switches::REUSE_SUN_TEXTURE.off(),
            zero_sun_fast_path: !crate::switches::ZERO_SUN_FAST_PATH.off(),
            shadow_extent: Default::default(),
            near_shadows: Default::default(),
            cluster_views: Default::default(),
            color_diagnostics: Default::default(),
            shadow_capacity: shadow_capacity(scene, None),
        };
        if crate::switches::CULL_PROFILE.on() {cull_profile(scene);}
        let pipeline_cache=gpu.persist_pipeline_cache();
        startup.mark("pipeline_cache_persist");
        startup.pipeline_cache(pipeline_cache);
        renderer.startup_profile=startup.finish();
        renderer
    }

    fn view_targets(&self, gpu: &Gpu, label: &str, index: usize) -> ViewTargets {
        // These buffers depend on cluster capacity, not output resolution.
        // Reuse them across frames/resizes; queue writes remain submission-ordered.
        let mut views = self.cluster_views.lock().unwrap();
        while views.len() <= index {
            let camera= !views.is_empty(); // slot0 shared sun; slots1..N colour views
            views.push(self.view_targets_capacity(gpu, label, MAX_VISIBLE,if camera {RasterPass::Color}else{RasterPass::Sun},!camera&&self.instance_groups.sun_enabled));
        }
        ViewTargets { eye: index.checked_sub(1), ..views[index].clone() }
    }

    /// Explicit blocking diagnostic, never called by normal rendering. Returns
    /// the actual GPU-selected (source instance, cluster) pairs for one colour
    /// view so optimizations can be compared independently of atomic draw order.
    /// `expected_render_sequence` rejects stale cross-call requests. Only views
    /// from the last successful submit are accessible; old pooled targets are not.
    pub fn debug_visible_clusters(&self, gpu: &Gpu, view: usize, expected_render_sequence: Option<u64>) -> Result<VisibleClusterDiagnostic, String> {
        // Hold this guard through readback: another render cannot overwrite the
        // referenced buffers while their immutable frame identity is being read.
        let diagnostics = self.color_diagnostics.lock().unwrap();
        let context = diagnostics.context.ok_or("no submitted colour frame is available")?;
        if expected_render_sequence.is_some_and(|sequence| sequence != context.render_sequence) {
            return Err("stale colour-frame diagnostic request".into());
        }
        let target = diagnostics.views.get(view).ok_or("colour view is not active in the last submitted frame")?;
        let read = |source: &wgpu::Buffer, bytes: u64| -> Result<Vec<u8>, String> {
            let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {label: Some("explicit cluster diagnostic"),
                size: bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false});
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(source, 0, &dst, 0, bytes);
            gpu.submit([enc.finish()]);
            dst.slice(..).map_async(wgpu::MapMode::Read, |_| {}); gpu.wait();
            let result = dst.slice(..).get_mapped_range().map_err(|e|e.to_string())?.to_vec();
            dst.unmap(); Ok(result)
        };
        let bytes = read(&target.counter, 4)?;
        let count = u32::from_le_bytes(bytes.try_into().unwrap());
        if count > MAX_VISIBLE { return Err("visible-cluster capacity exceeded".into()); }
        let pairs = if count == 0 { Vec::new() } else {
            read(&target.visible, u64::from(count) * 8)?.chunks_exact(8).map(|b|
                [u32::from_le_bytes(b[..4].try_into().unwrap()),u32::from_le_bytes(b[4..].try_into().unwrap())]).collect()
        };
        let categories=diagnostics.owners.as_ref().map(|owners|self.geometry_diagnostics.count(&pairs,owners,self.cluster_buckets)).transpose()?;
        let foliage_selection=if self.foliage_representations.is_empty() {Vec::new()} else {
            read(&target.foliage_selection,target.foliage_selection.size())?
                .chunks_exact(4).map(|b|crate::voxel_forest::selection_unpack(u32::from_le_bytes(b.try_into().unwrap()))).collect()
        };
        Ok(VisibleClusterDiagnostic { frame_id:context.frame_id, render_sequence:context.render_sequence,
            view_index:view,view_count:context.views,output_size:context.output_size,input_size:target.input_size,
            viewport:[target.view.x,target.view.y,target.view.w,target.view.h],camera:target.view.cam,pairs,categories,foliage_selection })
    }

    /// Constructor-time diagnostic, absent unless KERN_DIAGNOSTIC_HIDE is set.
    /// 'none' enables baseline counts; exclusions affect colour geometry only.
    pub fn geometry_diagnostic_config(&self)->Result<crate::geometry_diagnostics::Config,String> {
        self.geometry_diagnostics.config()
    }

    pub fn debug_sun_culling(&self,gpu:&Gpu,expected_render_sequence:Option<u64>)
        ->Result<Vec<crate::shadow_diagnostics::Diagnostic>,String> {
        crate::shadow_diagnostics::capture(gpu,&self.instance_groups,&self.sun_diagnostics.lock().unwrap(),expected_render_sequence)
    }

    /// Independent perspective light selections; never camera/sun visibility.
    pub fn debug_headlight_culling(&self,gpu:&Gpu,expected_render_sequence:Option<u64>)
        ->Result<Vec<crate::shadow_diagnostics::Diagnostic>,String> {
        crate::shadow_diagnostics::capture(gpu,&self.instance_groups,&self.headlight_diagnostics.lock().unwrap(),expected_render_sequence)
    }

    pub fn debug_headlight_depth_hashes(&self,gpu:&Gpu,expected_render_sequence:Option<u64>)->Result<Vec<String>,String> {
        let state=self.headlight_diagnostics.lock().unwrap();
        let context=state.context.ok_or("no submitted headlight diagnostic frame")?;
        if expected_render_sequence.is_some_and(|s|s!=context.render_sequence){return Err("stale headlight depth request".into());}
        self.headlights.depth_hashes(gpu,state.passes.len())
    }

    /// Explicit current-frame request/caster accounting, never a gameplay wait.
    pub fn receiver_shadow_demand_diagnostics(&self,gpu:&Gpu)
        ->Result<crate::receiver_shadow_demand::Diagnostics,String> {
        self.receiver_demand.diagnostics(gpu)
    }
    /// Raw maps for the requested-texel oracle. A sparse map is not expected to
    /// match reference depth outside requested tiles. Call before another render.
    pub fn debug_sun_depth_textures(&self,expected_render_sequence:Option<u64>)->Result<Vec<wgpu::Texture>,String> {
        let diagnostics=self.sun_diagnostics.lock().unwrap();
        let context=diagnostics.context.ok_or("no submitted solar diagnostic frame")?;
        if expected_render_sequence.is_some_and(|s|s!=context.render_sequence){return Err("stale solar depth request".into());}
        let cache=self.shadow_cache.lock().unwrap();
        let mut textures=vec![cache.as_ref().ok_or("solar depth unavailable")?.tex.clone()];
        let near=self.near_shadows.lock().unwrap();
        for pass in &diagnostics.passes {
            if pass.name=="near_sun" {if let Some(i)=pass.view_index {textures.push(near.get(i).ok_or("missing active near shadow")?.tex.clone());}}
        }
        Ok(textures)
    }

    /// Exact current-view occlusion counters. Explicit blocking capture only;
    /// ordinary gameplay uses GPU-side decisions without counter readback.
    #[cfg(test)]
    pub(crate) fn debug_occlusion_enabled(&self)->bool {self.occlusion.enabled}
    /// The cull counters of a view's foliage seed pass (cull.wgsl CullDraw:
    /// 0 candidate clusters, 1 triangles, 2 vertices, 4..7 bucket counts).
    /// Explicit blocking capture for diagnostics.
    pub fn debug_seed_counters(&self,gpu:&Gpu,view:usize)->Result<Vec<u32>,String> {
        let seed=self.foliage_seed_depth.as_ref().ok_or("scene has no foliage seed depth")?;
        let targets=seed.targets.lock().unwrap();
        let target=targets.get(view).ok_or("no seed target for this view")?;
        let read=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("seed counters"),size:192,usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
        let mut enc=gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&target.targets.counter,0,&read,0,192);
        gpu.submit([enc.finish()]);read.slice(..).map_async(wgpu::MapMode::Read,|_|{});gpu.wait();
        let words=bytemuck::cast_slice::<u8,u32>(&read.slice(..).get_mapped_range().map_err(|e|e.to_string())?).to_vec();
        read.unmap();Ok(words)
    }
    pub fn debug_tree_occlusion(&self,gpu:&Gpu,view:usize,expected_render_sequence:Option<u64>)
        ->Result<crate::occlusion::Diagnostics,String> {
        let diagnostics=self.color_diagnostics.lock().unwrap();
        let context=diagnostics.context.ok_or("no submitted colour frame is available")?;
        if expected_render_sequence.is_some_and(|s|s!=context.render_sequence) {return Err("stale occlusion diagnostic request".into());}
        let target=diagnostics.views.get(view).ok_or("colour view is not active in last submitted frame")?;
        let read=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("occlusion counters"),
            size:crate::occlusion::COUNTER_BYTES,usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
        let mut enc=gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&target.counter,0,&read,0,crate::occlusion::COUNTER_BYTES);
        gpu.submit([enc.finish()]);read.slice(..).map_async(wgpu::MapMode::Read,|_|{});gpu.wait();
        let result={let mapped=read.slice(..).get_mapped_range().map_err(|e|e.to_string())?;
            let words:&[u32]=bytemuck::cast_slice(&mapped);
            if words[0]>MAX_VISIBLE {return Err("visible-cluster capacity exceeded".into());}
            self.occlusion.decode(words,context.frame_id,context.render_sequence,view).and_then(|mut result|{
                result.instance_groups=Some(self.instance_groups.diagnostics(words)?);Ok(result)
            })};
        read.unmap();
        let mut result=result?;
        let bytes=crate::cluster_traversal::COUNTER_BYTES;
        let traversal_read=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("cluster traversal counters"),
            size:bytes,usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
        let mut enc=gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&target.counter,crate::cluster_traversal::COUNTER_OFFSET,&traversal_read,0,bytes);
        gpu.submit([enc.finish()]);traversal_read.slice(..).map_async(wgpu::MapMode::Read,|_|{});gpu.wait();
        let decoded={let mapped=traversal_read.slice(..).get_mapped_range().map_err(|e|e.to_string())?;
            self.cluster_traversal.diagnostics(bytemuck::cast_slice(&mapped))};
        traversal_read.unmap();result.cluster_traversal=Some(decoded?);Ok(result)
    }

    /// Blocking INPUT visibility-buffer coverage, including opaque grass but
    /// before transition/far grass, glass, effects, reconstruction and HUD.
    /// Run at explicit captures only, marking the frame diagnostic in profiles.
    pub fn debug_geometry_pixels(&self,gpu:&Gpu,view:usize,expected_render_sequence:Option<u64>)
        ->Result<crate::geometry_diagnostics::PixelCoverage,String> {
        let (capture,categories)=self.read_geometry_owner_pixels(gpu,view,expected_render_sequence)?;
        let mut pixels=[0u64;5];let mut uncovered=0;
        for &owner in &capture.owners {
            if owner==u32::MAX {uncovered+=1;}else{pixels[categories[owner as usize]as usize]+=1;}
        }
        Ok(crate::geometry_diagnostics::PixelCoverage {frame_id:capture.frame_id,render_sequence:capture.render_sequence,
            view_index:capture.view_index,input_size:capture.input_size,pixels,uncovered})
    }

    /// Explicit blocking source-instance mask at INPUT resolution. Requires
    /// KERN_DIAGNOSTIC_HIDE=none for a baseline, including experimental foliage.
    /// Only opaque visibility is represented: a selected volume has no owner
    /// pixels here. Keep these readbacks outside measured performance frames.
    pub fn debug_geometry_owner_pixels(&self,gpu:&Gpu,view:usize,expected_render_sequence:Option<u64>)
        ->Result<crate::geometry_diagnostics::OwnerPixels,String> {
        self.read_geometry_owner_pixels(gpu,view,expected_render_sequence).map(|(pixels,_)|pixels)
    }

    fn read_geometry_owner_pixels(&self,gpu:&Gpu,view:usize,expected_render_sequence:Option<u64>)
        ->Result<(crate::geometry_diagnostics::OwnerPixels,std::sync::Arc<Vec<crate::scene::GeometryCategory>>),String> {
        let selected=self.debug_visible_clusters(gpu,view,expected_render_sequence)?;
        let diagnostics=self.color_diagnostics.lock().unwrap();
        let context=diagnostics.context.ok_or("no submitted colour frame")?;
        if context.render_sequence!=selected.render_sequence {return Err("colour frame changed during diagnostic".into());}
        let target=diagnostics.views.get(view).ok_or("colour view no longer active")?;
        let texture=target.visibility.as_ref().ok_or("category diagnostics disabled; set KERN_DIAGNOSTIC_HIDE=none for baseline")?;
        let owners=diagnostics.owners.as_ref().ok_or("category diagnostic owner snapshot missing")?;
        // read_rgba8 copies four bytes per texel without colour conversion for
        // R32Uint, stripping row padding. No shader or additional GPU binding.
        let raw=gpu.read_rgba8(texture);
        let pixels=self.geometry_diagnostics.owner_pixels(&raw,target.input_size,&selected.pairs,owners.len())?;
        Ok((crate::geometry_diagnostics::OwnerPixels {frame_id:context.frame_id,render_sequence:context.render_sequence,
            view_index:view,input_size:target.input_size,owners:pixels},owners.clone()))
    }

    /// The view cull entries, without receiver demand's when it is off
    /// (cull_source_with).
    fn cull_view_entries<'a>(&self, entries: [(u32, wgpu::BindingResource<'a>); 10]) -> Vec<(u32, wgpu::BindingResource<'a>)> {
        entries.into_iter().filter(|(binding, _)| *binding != 14 || self.receiver_demand.enabled()).collect()
    }

    fn view_targets_capacity(&self, gpu: &Gpu, label: &str, capacity: u32,kind:RasterPass,light_groups:bool) -> ViewTargets {
        let camera=matches!(kind,RasterPass::Color | RasterPass::Broadcast);
        let mut choices=crate::voxel_forest::default_selection();
        if let Some((forest,_))=&self.gpu_forest {
            choices.resize(((forest.choice_table_bytes()/4) as usize).max(choices.len()),choices[0]);
        }
        let foliage_selection = buffer(gpu, "per-view foliage representation", bytemuck::cast_slice(&choices),
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC);
        let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: std::mem::size_of::<ViewUniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let visible = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("visible"), size: (capacity as u64 + if matches!(kind,RasterPass::Color) && self.occlusion.history_first {self.occlusion.deferred_capacity as u64*3}else{0})*8, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let counter = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("cull counters, args and draw map"), size: DRAW_MAP + capacity as u64 * 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        // Separate from writable storage args: indirect dispatch cannot alias a
        // storage-write binding in the same compute pass. No CPU readback.
        let instance_dispatch = ((camera && (self.compact_cull.is_some() || self.spatial_cull.is_some() || self.occlusion.history_first))
            || light_groups).then(|| gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instance dispatch"), size: 12,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
        let spatial_owners=gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("per-view spatial owner scratch"),
            size:if camera&&(self.instance_groups.enabled||self.instance_groups.replacement_enabled){self.instance_groups.scratch_bytes()}else if light_groups{self.instance_groups.owner_scratch_bytes()}else{4},usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::COPY_SRC,mapped_at_creation:false});
        let cull_bind = bind(gpu, &self.view_cull_layout, &self.cull_view_entries([(0, uniform.as_entire_binding()), (1, visible.as_entire_binding()), (2, counter.as_entire_binding()), (5, foliage_selection.as_entire_binding()),
            (6,self.occlusion.reference.as_entire_binding()),(7,wgpu::BindingResource::TextureView(&self.occlusion.empty)),
            (8,self.cull_tables.buffer.as_entire_binding()),(10,spatial_owners.as_entire_binding()),
            (14,self.receiver_demand.buffer().as_entire_binding()),(15,self.occlusion.empty_history.as_entire_binding())]));
        let raster_bind = bind(gpu, &self.view_raster_layout, &[(0, uniform.as_entire_binding()), (1, visible.as_entire_binding()), (2, counter.as_entire_binding()), (4, foliage_selection.as_entire_binding())]);
        ViewTargets { eye: None, uniform, foliage_selection, visible, counter, spatial_owners,instance_dispatch, cull_bind, raster_bind }
    }

    fn cull_and_raster(&self, enc: &mut wgpu::CommandEncoder, gpu: &Gpu, v: &ViewTargets, color: Option<&wgpu::TextureView>, depth: &wgpu::TextureView, ts: &mut u32, names: &mut Vec<&'static str>, name: &'static str, kind: RasterPass) {
        self.cull_and_raster_pass(enc,gpu,v,color,depth,ts,names,name,kind,None,false,None,None);
    }

    fn cull_and_raster_pass(&self, enc: &mut wgpu::CommandEncoder, gpu: &Gpu, v: &ViewTargets, color: Option<&wgpu::TextureView>, depth: &wgpu::TextureView, ts: &mut u32, names: &mut Vec<&'static str>, name: &'static str, kind: RasterPass, phase_bind:Option<&wgpu::BindGroup>, append:bool,damage:Option<&wgpu::BindGroup>,tile:Option<RasterTile>) {
        if !append && matches!(kind,RasterPass::Color | RasterPass::Broadcast) {enc.clear_buffer(&v.counter,crate::cluster_traversal::COUNTER_OFFSET,Some(crate::cluster_traversal::COUNTER_BYTES));}
        let scene_bind=match kind {RasterPass::Color | RasterPass::Broadcast=>&self.scene_bind,RasterPass::FarSun=>&self.far_sun_scene_bind,RasterPass::FoliagePage=>&self.foliage_sun_scene_bind,_=>&self.shadow_scene_bind};
        let cull_scene_bind=match kind {RasterPass::FarSun=>&self.far_cull_scene_bind,RasterPass::FoliagePage=>&self.foliage_cull_scene_bind,_=>&self.cull_scene_bind};
        // Reset in command order without allocating upload staging. A tree's
        // appended phase must retain the preceding visible prefix and counters.
        if phase_bind.is_none() || !append {
            enc.clear_buffer(&v.counter, 0, Some(crate::occlusion::PHASE_COUNTER_BYTES));
            enc.clear_buffer(&v.counter, crate::occlusion::SPLIT_COUNTER_OFFSET, Some(crate::occlusion::SPLIT_COUNTER_BYTES));
        }
        let cull_bind=phase_bind.unwrap_or(&v.cull_bind);
        let timed=tile.is_none_or(|t|t.timed) && !matches!(kind,RasterPass::Broadcast);
        // KERN_SPLIT_CULL_TIMING=1 times the camera cull's finalize/scatter separately.
        let split_timing=timed && matches!(kind,RasterPass::Color) && self.query.is_some() && split_cull_timing();
        let tw = |ts: &mut u32| {
            self.query.as_ref().filter(|_|timed).map(|(qs, _, _)| {
                let i = timestamp_pair(ts);
                (qs, i)
            })
        };
        // Camera, solar and headlamp selections share bounds, never visibility.
        // Cached rest-pose pages and split-cache owners retain flat culling.
        let solar=matches!(kind,RasterPass::Sun)&&self.sun_spatial_cull.is_some();
        let lamp=matches!(kind,RasterPass::Headlight)&&self.headlight_spatial_cull.is_some();
        let spatial=(matches!(kind,RasterPass::Color | RasterPass::Broadcast)&&self.spatial_cull.is_some())||solar||lamp;
        let recover=append && phase_bind.is_some() && self.occlusion.history_first;
        let compact = if recover {None}else if lamp {self.headlight_spatial_cull.as_ref()} else if solar {self.sun_spatial_cull.as_ref()} else if spatial {self.spatial_cull.as_ref()}
            else if matches!(kind, RasterPass::Color) && phase_bind.is_none() { self.compact_cull.as_ref() } else { None };
        if recover {
            let t=tw(ts);if t.is_some(){names.push("tree recovery dispatch");}
            {let mut pass=enc.begin_compute_pass(&wgpu::ComputePassDescriptor {label:Some("tree recovery dispatch"),timestamp_writes:t.map(|(qs,i)|wgpu::ComputePassTimestampWrites {query_set:qs,beginning_of_pass_write_index:Some(i),end_of_pass_write_index:Some(i+1)})});
             pass.set_bind_group(0,cull_scene_bind,&[]);pass.set_bind_group(1,cull_bind,&[]);
             pass.set_pipeline(self.prepare_tree_phase.as_ref().unwrap());pass.dispatch_workgroups(1,1,1);}
            enc.copy_buffer_to_buffer(&v.counter,ARGS,v.instance_dispatch.as_ref().unwrap(),0,12);
        }
        if let Some((broadphase, dispatch, _)) = compact {
            let t = tw(ts);
            let label=if lamp {"headlight instance group select"}else if solar {"sun instance group select"}else if spatial {"instance group select"}else{"instance broadphase"};
            if t.is_some() { names.push(label); }
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(label),
                    timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites {
                        query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }),
                });
                pass.set_bind_group(0, cull_scene_bind, &[]);
                pass.set_bind_group(1, cull_bind, &[]);
                // Reset phase-local scratch before selection, preserving the
                // previous visible prefix and all phase1 raster IDs.
                if append {pass.set_pipeline(self.prepare_tree_phase.as_ref().expect("tree phase preparation"));pass.dispatch_workgroups(1,1,1);}
                pass.set_pipeline(broadphase);
                let groups = if spatial {self.instance_groups.parents}else{self.instances.div_ceil(64)};
                pass.dispatch_workgroups(groups.min(65535), groups.div_ceil(65535), 1);
                pass.set_pipeline(dispatch);
                pass.dispatch_workgroups(1, 1, 1);
            }
            enc.copy_buffer_to_buffer(&v.counter, ARGS, v.instance_dispatch.as_ref().unwrap(), 0, 12);
        }
        {
            let t = tw(ts);
            if t.is_some() {
                names.push(name);
            }
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("cull"),
                timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }),
            });
            let cull_pipeline = if damage.is_some() {
                let cached=self.cached_sun_cull.as_ref().expect("sun damage culling");
                if compact.is_some() {&cached.1}else{&cached.0}
            }else{match kind {
                RasterPass::SunStatic(_) | RasterPass::SunStrip(_) => &self.split_sun_cull.as_ref().expect("enabled static sun cull").0,
                RasterPass::SunDynamic(_) => &self.split_sun_cull.as_ref().expect("enabled dynamic sun cull").1,
                _ => if recover {self.recover_tree_clusters.as_ref().unwrap()}else{compact.map_or(&*self.cull, |(_, _, cull)| cull)},
            }};
            pass.set_pipeline(cull_pipeline);
            if let Some(mask)=damage {pass.set_bind_group(2,mask,&[]);}
            pass.set_bind_group(0, cull_scene_bind, &[]);
            pass.set_bind_group(1, cull_bind, &[]);
            if append && compact.is_none() && !recover {
                pass.set_pipeline(self.prepare_tree_phase.as_ref().expect("tree phase preparation"));
                pass.dispatch_workgroups(1,1,1);
                pass.set_pipeline(&self.cull);
            }
            if compact.is_some() || recover {
                pass.dispatch_workgroups_indirect(v.instance_dispatch.as_ref().unwrap(), 0);
            } else {
                let n = match kind { RasterPass::SunStatic(n) | RasterPass::SunStrip(n) | RasterPass::SunDynamic(n) => n, _ => self.instances };
                let n=if self.simple_cull {n.div_ceil(64)} else {n};
                pass.dispatch_workgroups(n.min(65535), n.div_ceil(65535), 1);
            }
            if !split_timing {
                pass.set_pipeline(&self.finalize);
                pass.dispatch_workgroups(1, 1, 1);
                if self.cluster_buckets {
                    pass.set_pipeline(&self.scatter);
                    // Bounded persistent grid: no full-capacity empty scan, no
                    // CPU count readback and no storage/indirect buffer alias.
                    pass.dispatch_workgroups(256, 1, 1);
                }
            }
        }
        if split_timing {
            // Diagnostic: finalize and scatter in their own timed passes so
            // their cost is not hidden behind the cull pass's end timestamp.
            let (finalize_name, scatter_name) = match name {
                "occluder cull" => ("occluder cull finalize", "occluder cluster scatter"),
                "remaining cull" => ("remaining cull finalize", "remaining cluster scatter"),
                _ => ("cull finalize", "cluster scatter"),
            };
            for (step, label) in [(0u32, finalize_name), (1, scatter_name)] {
                if step == 1 && !self.cluster_buckets { continue; }
                let t = tw(ts);
                if t.is_some() { names.push(label); }
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(label),
                    timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }),
                });
                if let Some(mask)=damage {pass.set_bind_group(2,mask,&[]);}
                pass.set_bind_group(0, cull_scene_bind, &[]);
                pass.set_bind_group(1, cull_bind, &[]);
                if step == 0 { pass.set_pipeline(&self.finalize); pass.dispatch_workgroups(1, 1, 1); }
                else { pass.set_pipeline(&self.scatter); pass.dispatch_workgroups(256, 1, 1); }
            }
        }
        let t = tw(ts);
        if t.is_some() {
            names.push(if name=="occluder cull" {"occluder raster"} else if name=="remaining cull" {"remaining raster"} else if name=="probe cull" {"probe raster"} else if color.is_some() && !matches!(kind,RasterPass::Headlight) { "raster" } else if name == "near shadow cull" { "near shadow raster" }
                else if name=="headlight shadow cull" {"headlight shadow raster"}
                else if name=="clustered shadow cull" {"clustered shadow raster"}
                else if matches!(kind,RasterPass::SunStatic(_) | RasterPass::SunStrip(_)) {"static sun raster"}
                else if matches!(kind,RasterPass::SunDynamic(_)) {"dynamic sun raster"}
                else if name=="far sun cull" {"far sun raster"} else if name=="foliage page cull" {"foliage page raster"} else { "shadow raster" });
        }
        let bounds=self.direct_bounds.as_ref().map(|b|b.lock().unwrap().counts(self.cluster_buckets));
        let direct = if bounds.is_none() && crate::switches::DIRECT_DRAWS.on() {
            let read = gpu.device.create_buffer(&wgpu::BufferDescriptor {label:Some("direct draw arguments"),size:ARGS_BYTES,
                usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
            enc.copy_buffer_to_buffer(&v.counter,ARGS,&read,0,ARGS_BYTES);
            let pending=std::mem::replace(enc,gpu.device.create_command_encoder(&Default::default()));
            gpu.submit([pending.finish()]);
            read.slice(..).map_async(wgpu::MapMode::Read,|_|{});gpu.wait();
            let words:Vec<u32>=bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("draw arguments")).to_vec();
            read.unmap();eprintln!("direct draw {name}: {words:?}");Some(words)
        } else {None};
        let attachments = [color.map(|c| wgpu::RenderPassColorAttachment {
            view: c,
            depth_slice: None,
            resolve_target: None,
            // Empty pixels read as u32::MAX.
            ops: wgpu::Operations { load: if append || tile.is_some() {wgpu::LoadOp::Load} else if matches!(kind,RasterPass::Broadcast) {wgpu::LoadOp::Clear(wgpu::Color {r:0.12,g:0.17,b:0.22,a:1.})} else {wgpu::LoadOp::Clear(wgpu::Color { r: u32::MAX as f64, g: 0.0, b: 0.0, a: 0.0 })}, store: wgpu::StoreOp::Store },
        })];
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("raster"),
            color_attachments: if color.is_some() { &attachments } else { &[] },
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: if tile.is_some() || damage.is_some() || append || matches!(kind,RasterPass::SunStrip(_) | RasterPass::SunDynamic(_)) {wgpu::LoadOp::Load} else {wgpu::LoadOp::Clear(if color.is_some() { 0.0 } else { 1.0 })}, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: t.map(|(qs, i)| wgpu::RenderPassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let masked:&wgpu::RenderPipeline=if damage.is_some(){self.raster_cached_sun.as_ref().expect("cached sun pipeline")}else{match kind {
            RasterPass::Broadcast => self.broadcast_raster.as_ref().unwrap(),
            RasterPass::Color => &self.raster,
            RasterPass::Sun | RasterPass::SunStatic(_) | RasterPass::SunStrip(_) | RasterPass::SunDynamic(_) => self.raster_sun_depth.as_ref().unwrap_or(&self.raster_depth),
            RasterPass::FarSun => self.raster_far_sun_depth.as_ref().expect("enabled far sun pipeline"),
            RasterPass::FoliagePage => self.raster_far_sun_depth.as_ref().expect("enabled foliage page pipeline"),
            // A clustered tile with its reflective shadow map.
            RasterPass::Headlight => if tile.is_some() && color.is_some() {self.raster_rsm.as_ref().expect("rsm pipeline")} else {&self.raster_depth},
        }};
        // With RASTER_SPLIT the opaque records (args words 0..19) draw first
        // without `discard`, then the masked ones (words 20..39).
        let opaque=self.raster_opaque.as_ref().map(|p|if damage.is_some() {None} else {match kind {
            RasterPass::Broadcast => None,
            RasterPass::Color => p[0].as_ref(),
            RasterPass::Sun | RasterPass::SunStatic(_) | RasterPass::SunStrip(_) | RasterPass::SunDynamic(_) => if self.raster_sun_depth.is_some() {p[2].as_ref()} else {p[1].as_ref()},
            RasterPass::FarSun | RasterPass::FoliagePage => p[3].as_ref(),
            RasterPass::Headlight => if color.is_some() {None} else {p[1].as_ref()},
        }}.unwrap_or(masked));
        if let (Some(mask), Some(eye), RasterPass::Color, false) = (&self.lens_mask, v.eye, kind, append) { mask.draw(&mut pass, eye); }
        // A shadow tile: clear only its rectangle, then draw into it.
        if let Some(t)=tile {
            let [x,y,size]=t.rect;
            pass.set_viewport(x as f32,y as f32,size as f32,size as f32,0.0,1.0);
            pass.set_scissor_rect(x,y,size,size);
            pass.set_pipeline(self.clustered.clear_tile.as_ref().expect("clustered shadow tiles"));
            pass.draw(0..3,0..1);
        }
        let halves:&[(u64,&wgpu::RenderPipeline)]=&match opaque {Some(o)=>vec![(0,o),(1,masked)],None=>vec![(0,masked)]};
        if let Some(mask)=damage {pass.set_bind_group(2,mask,&[]);}
        pass.set_bind_group(0, scene_bind, &[]);
        pass.set_bind_group(1, &v.raster_bind, &[]);
        for &(half,pipeline) in halves {
        pass.set_pipeline(pipeline);
        for &bucket in raster_bucket_order(self.cluster_buckets,self.raster_large_first,kind) {
            if let Some(bounds)=bounds {
                let vertices=if self.cluster_buckets {[self.small_cluster_vertices,96,192,384][bucket as usize]}else{384};
                let start=if self.cluster_buckets {bucket as u32*384}else{0};
                pass.draw(start..start+vertices,0..bounds[bucket as usize]);
            } else if let Some(words)=&direct {
                let at=half as usize*20+bucket as usize*4;
                pass.draw(words[at+2]..words[at+2]+words[at],words[at+3]..words[at+3]+words[at+1]);
            }else{pass.draw_indirect(&v.counter, ARGS + half*80+bucket * 16);}

        }
        }
    }

    /// Invalidate all source depth after an external geometry/material change.
    /// Ordinary dynamic movement uses the narrower internal invalidation.
    pub fn invalidate_shadow(&self) {
        if let Some(cache) = &self.static_sun { cache.lock().unwrap().invalidate(); }
        self.invalidate_dynamic_shadow();
    }

    fn invalidate_dynamic_shadow(&self) {
        let mut cache = self.shadow_cache.lock().unwrap();
        if self.reuse_sun_texture {
            if let Some(cache) = cache.as_mut() { cache.content.invalidate(); }
        } else {
            *cache = None;
        }
    }

    /// Apply live visual controls atomically. Invalid input leaves both the
    /// previous settings and temporal history untouched. Scene resources and
    /// simulation emitters remain available for subsequent re-enabling.
    pub fn set_debug_options(&self, options: crate::debug_settings::DebugRenderOptions) -> Result<(), String> {
        options.validate()?;
        let reset = {
            let mut previous = self.debug_options.lock().unwrap();
            let reset = options.resets_history(*previous);
            *previous = options;
            reset
        };
        if reset {
            if let Some(meadow) = &self.meadow { meadow.invalidate_history(); }
            self.reset_history();
        }
        Ok(())
    }

    /// Whether opaque clusters draw through their own pipeline without
    /// `discard` (on by default; KERN_RASTER_SPLIT=0 turns it off).
    pub fn debug_raster_split(&self) -> bool { self.raster_opaque.is_some() }

    pub fn debug_options(&self) -> crate::debug_settings::DebugRenderOptions {
        *self.debug_options.lock().unwrap()
    }

    /// Replace the bounded car-light set atomically; zero lights disables it.
    /// Does not alter the sky, ambient light, simulation or temporal history.
    /// Commit persistent world-space material marks once before rendering all
    /// views. The caller retains pending stamps until this succeeds.
    pub fn update_tracks(&self,gpu:&Gpu,stamps:&[crate::tracks::Stamp])->Result<crate::tracks::Stats,String> {
        if stamps.len()>crate::tracks::MAX_STAMPS_PER_UPDATE {return Err("track update exceeds8192 stamps; upload bounded batches".into());}
        Ok(self.tracks.update(gpu,stamps))
    }
    pub fn clear_tracks(&self,gpu:&Gpu) {self.tracks.clear(gpu);}

    /// Upload all moving surface disturbances once before drawing any views.
    pub fn set_water_wakes(&mut self, gpu: &Gpu, wakes: &crate::water::Wakes, time: f64) {
        self.scene_tables.write_water(gpu, wakes, time);
    }
    pub fn track_stats(&self)->crate::tracks::Stats {self.tracks.stats()}

    /// Transfer world-space effects when rebuilding the same scene on the
    /// same device. Call between frames, after construction succeeds and before
    /// discarding the old renderer. A different stage must start with fresh
    /// effects instead. Scene-dependent lighting, shadows, canopy, temporal
    /// reconstruction and profiling history deliberately remain fresh.
    ///
    /// Track textures stay bound to the replacement scene and receive retained
    /// CPU pages. Particle/exhaust resources move with their pool clocks, GPU
    /// buffers and self-contained pipelines; no birth replay or readback occurs.
    /// The previous renderer remains valid: its tracks are cleared and it takes
    /// the replacement's prior transient effects (empty after construction).
    pub fn take_runtime_effects_from(&mut self,gpu:&Gpu,previous:&mut Self)->Result<(),String> {
        if self.resource_device!=gpu.device || previous.resource_device!=gpu.device {
            return Err("runtime effects can only transfer between renderers on the supplied GPU device".into());
        }
        self.tracks.take_from(gpu,&mut previous.tracks);
        // Not across tiers: the low tier's exhaust and wheel particles have
        // no pipelines (`ExhaustRenderer::new`), which the other tiers draw with.
        if self.minimal_forward.is_some() == previous.minimal_forward.is_some() {
            std::mem::swap(&mut self.exhaust,&mut previous.exhaust);
            std::mem::swap(&mut self.wheel_particles,&mut previous.wheel_particles);
        }
        Ok(())
    }

    /// Distance exponent per shadowed spot, in `set_headlights` order
    /// (Godot's `spot_attenuation`); missing entries are 2 (inverse square).
    /// A negative value is the exponent with the local lights' range window
    /// (Godot's (1 - (d/range)^4)^2) instead of a fade over the last fifth.
    pub fn set_spot_falloff(&self,spot_falloff:&[f32]) {
        *self.spot_falloff.lock().unwrap()=spot_falloff.to_vec();
    }
    /// Soft shadows for the shadowed spots: the light's size in metres
    /// (0, the default: hard). Shadows are sharp at the foot of what casts
    /// them and widen with the distance to it (PCSS).
    pub fn set_spot_softness(&self,light_size_m:f32) {
        *self.spot_softness.lock().unwrap()=light_size_m;
    }
    pub fn set_headlights(&self,lights:&[crate::headlights::SpotLight])->Result<(),String> {
        let validated=crate::headlights::validate(lights)?;
        *self.headlight_state.lock().unwrap()=validated;
        self.headlight_exclusions.lock().unwrap().clear();Ok(())
    }

    /// Per-lamp owner instance ranges (start, count), in set_headlights order.
    /// Reset by set_headlights, so unrelated spotlights never inherit exclusions.
    pub fn set_headlight_exclusions(&self, ranges: &[(u32,u32)]) {
        *self.headlight_exclusions.lock().unwrap() = ranges.iter().copied().take(crate::headlights::MAX_LIGHTS).collect();
    }

    /// Short-range direct spill, independently bounded from shadowed lights.
    /// No shadow target allocation or culling/raster pass is added. Call with
    /// an empty set when emitters expire; invalid sets leave the old set intact.
    /// Replace this frame's clustered lights (up to 1024, some shadowed;
    /// clustered_lights.rs). Needs `Graphics::clustered_lights` or
    /// `KERN_CLUSTERED_LIGHTS=1`; otherwise an error, and the caller keeps
    /// using `set_local_lights`. Independent of the headlights and local
    /// lights, which still apply.
    pub fn set_clustered_lights(&self,lights:&[crate::clustered_lights::ClusteredLight])->Result<(),String> {
        if !self.clustered.enabled {return Err("clustered lights are off for this scene (Graphics::clustered_lights or KERN_CLUSTERED_LIGHTS=1)".into());}
        let validated=crate::clustered_lights::validate(lights)?;
        *self.clustered.lights.lock().unwrap()=validated;Ok(())
    }
    /// Whether `set_clustered_lights` is available.
    pub fn clustered_lights_enabled(&self)->bool {self.clustered.enabled}
    /// Last frame's clustered light numbers.
    pub fn clustered_light_stats(&self)->crate::clustered_lights::Stats {*self.clustered.stats.lock().unwrap()}

    pub fn set_local_lights(&self,lights:&[crate::headlights::LocalLight])->Result<(),String> {
        self.set_local_lights_scattering(lights,&[])
    }

    /// `set_local_lights`, plus a scatter weight per light (in order; missing
    /// weights are zero) for `Lighting::volumetric`. Weight 1 scatters the
    /// light's own intensity; surface lighting is unaffected by the weights.
    pub fn set_local_lights_scattering(&self,lights:&[crate::headlights::LocalLight],scatter:&[f32])->Result<(),String> {
        let validated=crate::headlights::validate_local(lights)?;
        self.volumetric.set_lights(&validated,scatter);
        *self.local_light_state.lock().unwrap()=validated;Ok(())
    }

    /// Cookie `index` (1..=15) for clustered spot lights: 256x256 values in
    /// 0..1, row by row, projected through the spot's outer cone (see
    /// `light_shapes`). A light uses it with `ClusteredLight::with_shape`.
    pub fn set_light_cookie(&self, gpu: &Gpu, index: u8, values: &[f32]) -> Result<(), String> {
        self.light_shapes.set_cookie(gpu, index, values)
    }

    /// Angular profile `index` (1..=255): 256 values in 0..1 from the
    /// light's axis to straight behind it (an IES-like curve).
    pub fn set_light_profile(&self, gpu: &Gpu, index: u8, values: &[f32]) -> Result<(), String> {
        self.light_shapes.set_profile(gpu, index, values)
    }

    /// Restrict `Lighting::volumetric` to `bounds` (axis-aligned boxes, e.g.
    /// rooms; at most `volumetric::MAX_BOUNDS`) and ray-march it there with
    /// shadows: each scattering light's visibility is tested against
    /// `occluders` (unit boxes under these transforms: walls, furniture, a
    /// door), and `sun` times the sun's irradiance scatters in the bounds,
    /// occluded the same way. Empty `bounds`: the unbounded analytic mode.
    pub fn set_volumetric_bounded(&self, bounds: &[(Vec3, Vec3)], occluders: &[glam::Affine3A], sun: f32) {
        self.volumetric.set_bounded(bounds, occluders, sun);
    }

    /// Lights that only scatter in `Lighting::volumetric` and light no
    /// surface: for example narrow visible beams inside a wide floodlight
    /// whose surface light is one `set_local_lights` entry. Together with
    /// the weighted local lights at most 32 scatter (local lights first).
    /// `set_volumetric_beams` with a cookie and profile per beam (the
    /// bounded, shadowed mode applies them, so a flashlight's pattern shows
    /// in the fog).
    pub fn set_volumetric_beams_shaped(&self,beams:&[crate::headlights::LocalLight],shapes:&[crate::light_shapes::LightShape])->Result<(),String> {
        let validated=crate::headlights::validate_local(beams)?;
        self.volumetric.set_beams_shaped(&validated,shapes);Ok(())
    }

    pub fn set_volumetric_beams(&self,beams:&[crate::headlights::LocalLight])->Result<(),String> {
        let validated=crate::headlights::validate_local(beams)?;
        self.volumetric.set_beams(&validated);Ok(())
    }

    /// Physical receivers in view order (for example each player car), not
    /// camera targets. Orbiting a stationary receiver must not move its sun
    /// projection or density grids. Empty uses each camera position. A supplied
    /// list must match the next frame's views; stale split-screen mappings fail.
    /// Views given the very same point share one set of sun maps: give both eyes
    /// of a headset one point and the sun is drawn once.
    pub fn set_lighting_focus(&self, points:&[Vec3])->Result<(),String> {
        if points.iter().any(|p|!p.is_finite()) {
            return Err("lighting focus must contain finite world positions".into());
        }
        *self.lighting_focus.lock().unwrap()=points.to_vec(); Ok(())
    }

    /// Metres of sharp shared sun shadow around the focus (default 180).
    /// A game raises it with altitude: from high up the edge of the map reads
    /// as a ring through the forest. Texels grow with it; the per-view near
    /// maps keep close shadows sharp. KERN_SHADOW_REACH still overrides.
    pub fn set_shadow_reach(&self, metres:f32) {
        *self.shadow_reach.lock().unwrap()=if metres.is_finite() {metres.max(0.0)} else {0.0};
    }

    /// A fixed area for the shared sun map: within `radius` metres of `centre`
    /// every point keeps the same shadow wherever the cameras go. For a stage
    /// watched from afar (a board, an island): a map round a camera that zooms
    /// lets shadows fade in and out. Only near levels finer than this map still
    /// follow the cameras. None returns to `set_shadow_reach` round the views.
    /// The one sun clipmap (`Scene::sun_clipmap`) ignores it.
    pub fn set_sun_area(&self, area:Option<(Vec3,f32)>)->Result<(),String> {
        if area.is_some_and(|(centre,radius)|!centre.is_finite() || !radius.is_finite() || radius<=0.0) {
            return Err("a sun area needs a finite centre and a radius above zero".into());
        }
        *self.sun_area.lock().unwrap()=area; Ok(())
    }

    /// Diagnostic shadow-coverage override. Empty restores the normal physical
    /// lighting anchors. Nonempty points move only the sun maps; canopy grids,
    /// indirect light and camera remain unchanged for matched reference tests.
    /// A supplied list must match the next frame's views. Not a gameplay LOD API.
    pub fn set_sun_shadow_focus(&self, points:&[Vec3])->Result<(),String> {
        if points.iter().any(|p|!p.is_finite()) {
            return Err("diagnostic sun focus must contain finite world positions".into());
        }
        *self.diagnostic_sun_focus.lock().unwrap()=points.to_vec();Ok(())
    }

    /// Replace the shared world sky between frames. The caller bakes off the
    /// render thread; this uploads only the small radiance LUT and commits its
    /// diffuse SH, reflection/background data and direct solar state together.
    /// Geometry, instances, controllers and the race are not reconstructed.
    /// Update sky radiance/rotation without rebuilding geometry, pipelines or texture arrays.
    pub fn update_scene_environment(&mut self, gpu: &Gpu, scene: &Scene, light: &Lighting) {
        let (texture, sh, horizon, scale, limit, rotation) = scene_environment(gpu, scene, light);
        self.sky_view = texture.create_view(&Default::default());
        self.sky_backdrop = scene.sky_backdrop.is_some() && scene.sky.is_some();
        self.sky_sh = sh; self.sky_horizon = horizon; self.sky_scale = scale;
        self.sky_limit = limit; self.sky_rotation = rotation;
        self.invalidate_dynamic_shadow(); self.reset_history();
    }

    /// Stream a changing clock into the existing sky texture. All cameras share
    /// this upload. Temporal history and geometry shadow maps stay valid.
    pub fn update_daylight(&mut self, gpu: &Gpu, cycle: &crate::daylight::DaylightCycle) {
        let sky = cycle.sky();
        if self.sky_backdrop {
            // Switching to a continuously streamed clock drops the static
            // backdrop and restores the original LUT dimensions once.
            self.sky_view = upload_sky(gpu, sky.width, sky.height, &sky.pixels).create_view(&Default::default());
            self.sky_backdrop = false;
        } else {
            let tex = self.sky_view.texture();
            debug_assert_eq!((tex.width(), tex.height()), (sky.width, sky.height));
            gpu.queue.write_texture(tex.as_image_copy(), bytemuck::cast_slice(&sky.pixels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(sky.width * 16), rows_per_image: None },
                tex.size());
        }
        self.sky_sh = sky.sh;
        self.sky_horizon = sky.horizon;
        self.sky_scale = 1.0;
        self.sky_rotation = 0.0;
        self.sky_limit = cycle.radiance_limit();
        let upper = sky.sky_horizontal_rgb_lux / PI;
        let ground = sky.tables.model.ground_albedo.as_vec3()
            * (upper + sky.sun_rgb_lux * (sky.sun_dir.y.max(0.) / PI));
        self.sky_volume.set_ambient(upper, ground);
    }

    pub fn update_sky(&mut self, gpu:&Gpu, sky:&crate::atmosphere::BakedSky,
        light:&mut Lighting)->Result<(),String> {
        self.update_sky_with_backdrop(gpu, sky, light, None)
    }

    /// Apply a discrete time or weather change with the scene's optional
    /// distant landscape. Only the uploaded panorama receives the backdrop.
    pub fn update_sky_with_backdrop(&mut self, gpu: &Gpu, sky: &crate::atmosphere::BakedSky,
        light: &mut Lighting, backdrop: Option<&SkyBackdrop>) -> Result<(), String> {
        sky.validate()?;
        let texture = if let Some(paint) = backdrop {
            let (w, h, painted) = physical_backdrop(sky.width, sky.height, &sky.pixels, paint, sky.horizon, sky.sun_dir);
            upload_sky(gpu, w, h, &painted)
        } else {
            upload_sky(gpu, sky.width, sky.height, &sky.pixels)
        };
        self.sky_backdrop = backdrop.is_some();
        self.sky_view=texture.create_view(&Default::default());
        self.sky_sh=sky.sh;
        self.sky_horizon=sky.horizon;
        self.sky_scale=1.0;
        self.sky_rotation=0.0;
        self.sky_limit=sky.pixels.iter().flat_map(|p|p[..3].iter().copied()).fold(0.0,f32::max);
        self.sky_volume.set_tables(Some(sky.tables.clone()));
        sky.apply_lighting(light);
        self.invalidate_dynamic_shadow();
        self.reset_history();
        Ok(())
    }

    /// Change the fade distance for all views. None keeps wind active at every distance.
    /// The next render updates both wind and the cached shadow caster partition.
    pub fn set_wind_freeze(&self, freeze: Option<crate::wind::WindFreeze>) {
        if freeze.is_some_and(|f| !f.fade_start.is_finite() || !f.frozen_beyond.is_finite()
            || f.fade_start < 0. || f.frozen_beyond <= f.fade_start) { return; }
        *self.wind_freeze.lock().unwrap() = freeze;
    }

    /// One world wind field for every camera, source mesh LOD and sun map.
    /// This changes animation only; static canopy density is not rebuilt.
    /// Call before rendering, using simulation time rather than frame count.
    pub fn set_wind(&self, gpu: &Gpu, state: &crate::wind::WindState) -> Result<(), String> {
        let state_valid=state.validated()?;
        if self.foliage_world.as_ref().is_some_and(|f|state_valid.strength*state_valid.tree_amplitude()>f.max_wind_shear) {
            self.foliage_world_valid.store(false,std::sync::atomic::Ordering::Relaxed);
        }
        if let Some((forest,_))=&self.gpu_forest {forest.set_wind(state)?;}
        if self.wind.update(gpu, state)? && (self.gpu_forest.is_none() || self.legacy_shadow_wind) {
            self.invalidate_dynamic_shadow();
            self.swayed.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(parts) = &self.part_wind {
            // Branch wind moves the shared sun map's casters only when they
            // cast as source: with voxel casting their groups splat 1 m cells
            // there (the near map, redrawn each frame, keeps the sway).
            if parts.update(gpu, state)? && !self.voxel_forest.as_ref().is_some_and(|f|f.casts_sun()) {
                self.invalidate_dynamic_shadow();
            }
        }
        self.set_meadow_wind(state)
    }

    /// Animate the procedural blades independently of a scene's mesh and tree wind.
    pub fn set_meadow_wind(&self, state: &crate::wind::WindState) -> Result<(), String> {
        if let Some(meadow) = &self.meadow {
            // Ordinary elapsed time retains correspondence with the previous
            // rendered wind state. Only discontinuous field changes reset it.
            if meadow.set_wind(state)? { self.reset_history(); }
        }
        Ok(())
    }

    /// (rounds encoded last frame, working rounds last reported, depth bound) of GPU forest selection.
    #[cfg(test)]
    pub(crate) fn test_forest_rounds(&self,full:bool,hint:Option<u32>)->(u32,Option<u32>,u32) {let (r,_)=self.gpu_forest.as_ref().unwrap();r.test_rounds(full,hint)}
    #[cfg(test)]
    pub(crate) fn test_warm_foliage_assets(&self,gpu:&Gpu){if let(Some(v),Some((r,_)))=(&self.voxel_forest,&self.gpu_forest){v.warm_page_fixture(gpu,r);}}
    #[cfg(test)]
    pub(crate) fn test_tree_deferred_capacity(&mut self,gpu:&Gpu,capacity:u32) {
        assert!(self.cluster_views.lock().unwrap().is_empty());
        self.occlusion=crate::occlusion::Resources::with_history_capacity(gpu,self.cluster_buckets,self.gpu_forest.is_some(),capacity,self.minimal_forward.is_none());
    }
    /// The GPU forest's runtime, for offline diagnostics (cut snapshots).
    /// Last frame's sun clipmap levels (view 0); empty when no level was requested.
    pub fn sun_clipmap_log(&self)->Vec<SunLevelLog> {self.clipmap_log.lock().unwrap().clone()}
    pub(crate) fn terrain_shadow_sun(&self) -> Option<Vec3> {
        *self.terrain_shadow_sun.lock().unwrap()
    }

    /// Diagnostic: use this projection jitter (render pixels, as frame.rs
    /// `jx, jy`) instead of the mode's Halton sequence, also without TAA.
    pub fn set_debug_jitter(&self, jitter: Option<[f32; 2]>) { *self.debug_jitter.lock().unwrap() = jitter; }
    /// Diagnostic: copy the next frame's first-view temporal inputs and output.
    pub fn arm_temporal_capture(&self) { self.temporal_capture.lock().unwrap().0 = true; }
    /// The copies of the last armed frame, once it was submitted.
    /// Returns the frame's jitter, exposure and images.
    pub fn take_temporal_capture(&self, gpu: &Gpu) -> Result<Option<([f32; 2], f32, Vec<crate::temporal_capture::Image>)>, String> {
        let Some(capture) = self.temporal_capture.lock().unwrap().1.take() else { return Ok(None) };
        let (jitter, exposure) = (capture.jitter, capture.exposure);
        Ok(Some((jitter, exposure, capture.read(gpu)?)))
    }

    /// Hold the last published forest (cut, poses and owners) during an offline
    /// camera replay, so geometry changes can be isolated from disocclusion.
    pub fn freeze_forest_snapshot(&self, frozen: bool) {
        self.forest_snapshot_frozen.store(frozen, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn gpu_forest_runtime(&self)->Option<&crate::foliage_runtime::Runtime> {self.gpu_forest.as_ref().map(|(forest,_)|forest)}
    pub fn gpu_forest_diagnostics(&self,gpu:&Gpu)->Result<Option<crate::foliage_runtime::Diagnostics>,String> {
        self.gpu_forest.as_ref().map(|(forest,_)|forest.diagnostics(gpu)).transpose()
    }
    /// Replace the loaded world population without replacing the renderer.
    /// Stable IDs preserve unchanged GPU residency and motion history.
    pub fn replace_gpu_forest_roots(&self,gpu:&Gpu,roots:&[crate::foliage_population::WorldRoot])->Result<crate::foliage_runtime::PopulationStats,String> {
        let prepared=self.gpu_forest_population_seed()?.prepare(roots)?;
        self.commit_gpu_forest_roots(gpu,prepared)
    }
    pub fn gpu_forest_population_seed(&self)->Result<crate::foliage_runtime::PopulationSeed,String> {
        Ok(self.gpu_forest.as_ref().ok_or("scene has no GPU forest")?.0.population_seed())
    }
    pub fn commit_gpu_forest_roots(&self,gpu:&Gpu,prepared:crate::foliage_runtime::PreparedPopulation)->Result<crate::foliage_runtime::PopulationStats,String> {
        let (runtime,_)=self.gpu_forest.as_ref().ok_or("scene has no GPU forest")?;
        runtime.commit_population(gpu,prepared,|changes| {
            if changes.is_empty(){return Ok(());}
            let budget=self.canopies.lock().unwrap()[0].prepare_proxy_edits(changes.iter().map(|c|(c.proxy.meta[0]as usize,&c.source)))?;
            if changes.iter().any(|c|c.proxy.meta[0]>=self.instances || c.source.cluster_count!=0) {return Err("invalid GPU forest root owner".into());}
            let mut first=0;
            while first<changes.len() {
                let mut end=first+1;while end<changes.len() && changes[end].proxy.meta[0]==changes[end-1].proxy.meta[0]+1 {end+=1;}
                let sources=changes[first..end].iter().map(|c|c.source).collect::<Vec<_>>();
                self.write_instances_metadata(gpu,changes[first].proxy.meta[0]as usize,&sources,true,false)?;
                first=end;
            }
            crate::canopy::CanopyClipmap::commit_proxy_update_all(&mut self.canopies.lock().unwrap(),&budget);
            // Root proxies have zero source clusters, so ordinary instance
            // bounds deliberately skip them. Include the animated hierarchy
            // envelope on population transactions, independently of residency.
            for bounds in [&self.sun_scene_bounds,&self.sun_guard_bounds].into_iter().flatten() {
                let mut bounds=bounds.lock().unwrap();
                for change in changes {if let Some(s)=runtime.root_shadow_bound(change.root) {
                    bounds.sphere(Vec3::from_slice(&s),s[3]);
                }}
            }
            // Root generation and GPU-owned epoch invalidate changed roots only.
            // Do not reset_history(): retained roots/cameras keep their history.
            Ok(())
        })
    }

    /// Shared presentation clock for all rigid actors, shadows and cameras.
    /// Independent of wind strength and simulation input/focus.
    pub fn set_animation_time(&self, seconds: f64) -> Result<(), String> {
        if let Some(animation) = &self.baked_animations {
            if animation.set_time(seconds)? { self.invalidate_dynamic_shadow(); }
        }
        Ok(())
    }

    /// Upload one actor's final object-space skin matrices. Call before render;
    /// one shared compute pass updates color and all shadow views. The palette
    /// must remain within the actor mesh's declared animation bounds.
    pub fn set_skinning_palette(&self, gpu: &Gpu, actor: usize, matrices: &[Mat4]) -> Result<(), String> {
        self.skinning.as_ref().ok_or("scene has no weighted actors")?.set_palette(gpu, actor, matrices)?;
        self.invalidate_dynamic_shadow();
        Ok(())
    }

    /// Upload the complete actor palette set in one submission-ordered write.
    pub fn set_skinning_palettes<'a>(&self, gpu: &Gpu,
        palettes: impl ExactSizeIterator<Item = &'a [Mat4]> + Clone) -> Result<(), String> {
        if palettes.len() == 0 && self.skinning.is_none() { return Ok(()); }
        self.skinning.as_ref().ok_or("scene has no weighted actors")?.set_palettes(gpu, palettes)?;
        self.invalidate_dynamic_shadow();
        Ok(())
    }

    /// Replace the procedural car surfaces, one per `Scene::car_materials`
    /// entry: retuning paint, wear or grime needs no new renderer.
    pub fn set_car_materials(&self, gpu: &Gpu, materials: &[crate::scene::GpuCarMaterial]) -> Result<(), String> {
        if materials.is_empty() {
            return Ok(());
        }
        if materials.len() != self.car_material_count {
            return Err(format!("{} car materials for a scene built with {}", materials.len(), self.car_material_count));
        }
        self.scene_tables.write_cars(gpu, materials);
        Ok(())
    }

    /// The one-kernel shade pipeline: made with the renderer, or (full split
    /// with KERN_SPLIT_UNLIT, where no frame path runs it) here on first
    /// use, from the renderer's module texts and constants.
    fn shade_pipeline(&self, gpu: &Gpu) -> &wgpu::ComputePipeline {
        self.shade.get_or_init(|| self.shade_kernel_for(gpu, self.shade_entry))
    }

    /// An entry point with the one-kernel shade's layout and constants.
    fn shade_kernel_for(&self, gpu: &Gpu, entry: &'static str) -> wgpu::ComputePipeline {
        let free = self.shade_game_free.text.as_deref().filter(|_| self.shade_game_free.wants(entry));
        let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some(if free.is_some() { "shade game-free" } else { "shade" }),
            source: wgpu::ShaderSource::Wgsl(free.unwrap_or(&self.shade_text).into()) });
        shade_kernel(&gpu.device, gpu.pipeline_cache(), &self.shade_pl, &module, &self.shade_game_free, "shade", entry, &self.shade_constants)
    }

    /// Whether the one-kernel shade exists (tests: it is not made with the
    /// full split and KERN_SPLIT_UNLIT).
    #[cfg(test)]
    pub(crate) fn shade_made(&self) -> bool { self.shade.get().is_some() }

    /// Whether frames without local lights run the full split with their
    /// own terms and light kernels ([`UnlitShade::Split`]).
    fn unlit_split(&self) -> bool { self.unlit_split }

    /// The full split's kernels without local lights: terms (only when
    /// that kernel reads the local light constants, else the lit one serves
    /// both; never the surface kernel, which reads neither) and light.
    /// Whether a kernel reads them is decided from the game-free text's
    /// table; that a game's own hook (surface, glow) adds no such read is
    /// the test `split_kernels_read_no_light_feature_beyond_the_table`
    /// (shaders.rs) over every game's surface.
    fn unlit_split_kernels(&self, split: &SplitFullShade) -> (Option<UnlitKernel>, UnlitKernel) {
        let lit = &split.constants;
        let unlit = unlit_constants(lit);
        let reads_lights = |(_, entry): SplitKernel| constant_map(crate::shaders::only_reached(self.shade_game_free.overrides(), entry, lit))
            != constant_map(crate::shaders::only_reached(self.shade_game_free.overrides(), entry, &unlit));
        let kernel = |layout: &wgpu::PipelineLayout, kernel: SplitKernel| {
            let (label, text) = match &self.shade_game_free.text {
                Some(free) if self.shade_game_free.wants(kernel.1) => ("shade game-free without local lights", free.clone()),
                _ => ("shade without local lights", self.shade_text.clone()),
            };
            UnlitKernel { layout: layout.clone(), label, text, kernel }
        };
        debug_assert!(!reads_lights(SPLIT_SURFACE), "the split surface kernel reads a local light constant");
        // The light kernel always reads them (its local light loop).
        debug_assert!(reads_lights(split.light_kernel()));
        (split.terms_pl.as_ref().filter(|_| reads_lights(split.terms_kernel())).map(|layout| kernel(layout, split.terms_kernel())),
            kernel(&split.light_pl, split.light_kernel()))
    }

    /// The override constants of the split kernels without local lights,
    /// by entry, as their pipelines get them (tests: the same key in
    /// every plain scene).
    #[cfg(test)]
    pub(crate) fn unlit_split_constants(&self) -> Vec<(&'static str, std::collections::BTreeMap<&'static str, u64>)> {
        let Some(split) = &self.split_full_shade else { return Vec::new() };
        let (terms, light) = self.unlit_split_kernels(split);
        let unlit = unlit_constants(&split.constants);
        terms.into_iter().chain([light]).map(|k| (k.kernel.1, constant_map(self.shade_game_free.constants(k.kernel.1, &unlit)))).collect()
    }

    /// The shade pipelines for frames without spot or local lights, made
    /// once (on a thread natively; here in a browser): the unsplit `shade`
    /// (and `shade terrain`) without them, or with the full split and
    /// KERN_SPLIT_UNLIT its terms and light kernels without them.
    fn shade_unlit_cell(&self, gpu: &Gpu) -> std::sync::Arc<std::sync::OnceLock<UnlitShade>> {
        self.shade_unlit.lock().unwrap().get_or_insert_with(|| {
                let cell = std::sync::Arc::new(std::sync::OnceLock::new());
                let (device, cache, out) = (gpu.device.clone(), gpu.pipeline_cache().cloned(), cell.clone());
                let build: UnlitJob = match self.split_full_shade.as_ref().filter(|_| self.unlit_split) {
                    Some(split) => {
                        let (terms, light) = self.unlit_split_kernels(split);
                        let unlit = unlit_constants(&split.constants);
                        let game_free = self.shade_game_free.clone();
                        Box::new(move || {
                            let mut modules: Vec<(String, wgpu::ShaderModule)> = Vec::new();
                            let mut make = |UnlitKernel { layout, label, text, kernel }: UnlitKernel| {
                                let at = modules.iter().position(|(t, _)| *t == text).unwrap_or_else(|| {
                                    let module = crate::gpu::shader_module(&device, wgpu::ShaderModuleDescriptor { label: Some(label),
                                        source: wgpu::ShaderSource::Wgsl(text.as_str().into()) });
                                    modules.push((text, module));
                                    modules.len() - 1
                                });
                                split_full_kernel(&device, cache.as_ref(), &layout, &modules[at].1, &game_free, kernel, &unlit)
                            };
                            let terms = terms.map(&mut make);
                            let _ = out.set(UnlitShade::Split { terms, light: make(light) });
                        })
                    }
                    None => {
                        let unlit=[("SHADE_DIAGNOSTICS",0.0),("FEATURE_LOCAL_LIGHTS",0.0),("FEATURE_CLUSTERED_LIGHTS",0.0)];
                        let rest: Vec<(&'static str, f64)> = self.diagnostic_constants.iter().copied().filter(|c|c.0!="FEATURE_CLUSTERED_LIGHTS").chain(unlit).collect();
                        let terrain = terrain_class(&rest);
                        // Cut to what `shade` reads like the full pipelines: with
                        // profiles, the same key in every game of a profile.
                        let (rest, terrain) = (self.shade_game_free.constants("shade", &rest), self.shade_game_free.constants("shade", &terrain));
                        let (layout, text, with_terrain) = (self.shade_pl.clone(), self.shade_text.clone(), self.shade_classes);
                        Box::new(move || {
                            let module = crate::gpu::shader_module(&device, wgpu::ShaderModuleDescriptor { label: Some("shade without local lights"),
                                source: wgpu::ShaderSource::Wgsl(text.as_str().into()) });
                            let make = |label: &'static str, constants: &[(&str, f64)]| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                                label: Some(label), layout: Some(&layout), module: &module, entry_point: Some("shade"),
                                compilation_options: wgpu::PipelineCompilationOptions { constants, ..Default::default() }, cache: cache.as_ref() });
                            let _ = out.set(UnlitShade::Whole(make("shade", &rest), with_terrain.then(|| make("shade terrain", &terrain))));
                        })
                    }
                };
                // Without a thread the cell stays empty and frames keep the full pipelines.
                #[cfg(not(target_arch = "wasm32"))]
                let _ = std::thread::Builder::new().name("shade unlit".into()).spawn(build);
                // A browser has no threads and its GPU objects aren't Send: build here.
                #[cfg(target_arch = "wasm32")]
                build();
                cell
            }).clone()
    }

    /// Time the steps inside the shading passes (triangle, material, sun
    /// shadow, reflections, fog and so on; [`crate::shade_stages`]): one of
    /// every `every` frames also runs a shading pass up to one step, before
    /// the real one, which leaves the picture as it is. That frame's GPU cost
    /// rises by at most that pass. The times come with the asynchronous GPU
    /// profile ([`Self::set_async_gpu_profiling`],
    /// [`crate::gpu_profile::GpuProfileSample::stage`]). 0 turns it off and
    /// frees its pipelines. Cheap to call every frame.
    pub fn set_shade_stages(&self, every: u32) { self.shade_stages.set(every); }

    /// How far [`Self::set_shade_stages`] is.
    pub fn shade_stage_state(&self) -> crate::shade_stages::StageState {
        use crate::shade_stages::StageState;
        match self.shade_stages.state() {
            StageState::Off if self.minimal_forward.is_some() || self.portable.is_some() => StageState::Unsupported,
            state => state,
        }
    }

    /// What the steps of the shading passes are compiled from, for frames
    /// lit `way`: the kernels those frames run, with the same constants.
    fn shade_stage_recipes(&self, way: crate::shade_stages::Way) -> Vec<crate::shade_stages::Recipe> {
        use crate::shade_stages::Recipe;
        // Kernels of its own that the steps do not cover.
        if self.split_shade.is_some() { return Vec::new(); }
        let game: std::sync::Arc<str> = self.shade_text.as_str().into();
        let free: Option<std::sync::Arc<str>> = self.shade_game_free.text.as_deref().map(Into::into);
        let recipe = |pass, entry: &'static str, layout: &wgpu::PipelineLayout, constants: &[(&'static str, f64)]| Recipe { pass, entry, layout: layout.clone(),
            text: free.as_ref().filter(|_| self.shade_game_free.wants(entry)).unwrap_or(&game).clone(), constants: self.shade_game_free.constants(entry, constants) };
        let lit = |constants: &[(&'static str, f64)]| if way.lights { constants.to_vec() } else { unlit_constants(constants) };
        if let Some(split) = self.split_full_shade.as_ref().filter(|_| way.split) {
            let kernel = |layout: &wgpu::PipelineLayout, (pass, entry): SplitKernel, constants: &[(&'static str, f64)]|
                recipe(pass, entry, layout, &split_constants_for(entry, constants));
            let light = lit(&split.constants);
            let mut all = vec![kernel(&split.surface_pl, SPLIT_SURFACE, &split.constants)];
            if split.terrain_surface.is_some() { all.push(kernel(&split.surface_pl, SPLIT_TERRAIN_SURFACE, &split.constants)); }
            if split.game_surface.is_some() { all.push(kernel(&split.surface_pl, SPLIT_GAME_SURFACE, &split.constants)); }
            if let Some(layout) = &split.terms_pl { all.push(kernel(layout, split.terms_kernel(), &light)); }
            all.push(kernel(&split.light_pl, split.light_kernel(), &light));
            return all;
        }
        let rest = lit(&self.shade_constants);
        let mut all = Vec::new();
        if self.shade_classes { all.push(recipe("shade terrain", "shade", &self.shade_pl, &terrain_class(&rest))); }
        // With sky tiles `shade` is an indirect dispatch behind its classify.
        if !self.sky_tiles { all.push(recipe("shade", self.shade_entry, &self.shade_pl, &rest)); }
        all
    }

    /// Whether frames without local lights switch to their own shade
    /// pipelines ([`Self::shade_unlit_cell`]). Not with the compact shade:
    /// those are made from the full shade's entry point, so a compact
    /// renderer (a browser's room, every game in Firefox) compiled the full
    /// shade after all, its longest compile (Stack Together in Firefox:
    /// 5 s more of a frozen room, 2 December 2026).
    fn shade_unlit_wanted(&self) -> bool {
        self.minimal_forward.is_none() && !self.simple_lighting && self.compact_shade_scene.is_none() && !crate::switches::SHADE_UNLIT.off()
    }

    /// Browser: the pipelines a renderer otherwise makes in a later frame
    /// (glass with motion, shade without local lights), made now. A game
    /// prepared ahead calls this while its pipelines compile, so its first
    /// frame after Play compiles nothing (Mac, 30 November 2026: 2.2-2.7 s
    /// GPU in a prepared game's first frame for these).
    pub fn warm_later_pipelines(&self, gpu: &Gpu) {
        if let Some(t) = &self.transparency { t.warm_motion(gpu); }
        if self.shade_unlit_wanted() { let _ = self.shade_unlit_cell(gpu); }
    }

    /// Re-read one shader generation (`KERN_SHADER_DIR`, see shaders.rs).
    /// Opaque, glass, near/far grass and voxel lighting commit together, only
    /// after every active consumer validates against its retained layout.
    /// Failure leaves all live pipelines and temporal histories unchanged.
    /// The full split's kernels are remade too; the one-kernel shade only
    /// if it was made, the pipelines without local lights and the
    /// diagnostic ones when next asked for.
    /// Wind deformation/layout changes require a renderer rebuild.
    pub fn reload_shaders(&mut self, gpu: &Gpu) -> Result<bool, String> {
        let (snapshot, sources, game_free, job) = self.shader_plan(gpu)?;
        let shade = job.map(|job| job.build()).transpose()?;
        self.commit_shader_reload(gpu, sources, game_free, shade, || snapshot.ensure_current())
    }

    /// [`Self::reload_shaders`] with the opaque lighting (the shade
    /// pipelines, which hold the game's surface.wgsl and take seconds to
    /// compile on a cold cache: 13 s mid-match on the Mancave, 20 December
    /// 2026) compiled on a thread while frames keep the current pipelines.
    /// Commit with [`Self::finish_shader_reload`] once
    /// [`ShaderReload::is_ready`]. `None` when there is nothing to compile
    /// away from the frame (no shade change, the low tier, a browser):
    /// [`Self::reload_shaders`] is then cheap or the only way. Glass, grass
    /// and voxel lighting are prepared when it commits. The shader sources
    /// are read now: a later edit needs a new reload.
    pub fn begin_shader_reload(&self, gpu: &Gpu) -> Result<Option<ShaderReload>, String> {
        if cfg!(target_arch = "wasm32") { return Ok(None); }
        let (_, sources, game_free, job) = self.shader_plan(gpu)?;
        let Some(job) = job else { return Ok(None) };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let job = std::thread::Builder::new().name("shader reload".into()).spawn(move || job.build())
                .map_err(|e| format!("shader reload thread: {e}"))?;
            Ok(Some(ShaderReload { job, renderer: self.renderer_id, generation: self.shader_generation, sources, game_free }))
        }
        #[cfg(target_arch = "wasm32")]
        { let _ = (sources, game_free, job); Ok(None) }
    }

    /// Commit a [`Self::begin_shader_reload`]: waits for its thread if it
    /// has not finished. A reload begun on another renderer, or before
    /// another reload committed, is refused and changes nothing.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn finish_shader_reload(&mut self, gpu: &Gpu, reload: ShaderReload) -> Result<bool, String> {
        let ShaderReload { job, renderer, generation, sources, game_free } = reload;
        let shade = job.join().map_err(|_| "shader reload thread panicked".to_string())??;
        if renderer != self.renderer_id || generation != self.shader_generation {
            return Err("the renderer changed while the shaders compiled; reload again".into());
        }
        self.commit_shader_reload(gpu, sources, game_free, Some(shade), || Ok(()))
    }

    /// What a reload compiles: the current shader sources, and the opaque
    /// lighting's job when its text changed (and the renderer has shade
    /// pipelines: the low tier has none).
    fn shader_plan(&self, gpu: &Gpu) -> Result<(crate::shaders::Snapshot, crate::shaders::LightingSources, crate::shaders::GameFree, Option<ShadeJob>), String> {
        if self.foliage_world.is_some() {
            return Err("experimental world foliage currently requires a renderer rebuild for shader changes; no lighting pipelines were reloaded".into());
        }
        if self.meadow.is_some() {
            return Err("procedural meadow currently requires a renderer rebuild for shader changes; no lighting pipelines were reloaded".into());
        }
        let snapshot = crate::shaders::Snapshot::load()?;
        if crate::wind::wind_sources(|name| snapshot.source(name).to_owned()) != self.shader_wind_text {
            return Err("Plant wind affects raster/cull/motion geometry; rebuild the renderer to change it".into());
        }
        let sources = snapshot.lighting(self.style_lighting.as_deref());
        let game_free = crate::shaders::GameFree::new(&sources.shade, snapshot.shade_game_free(), snapshot.customised(self.style_lighting.as_deref()));
        // The low tier made no shade pipelines and draws with none (its own
        // forward_lit.wgsl is not reloaded either).
        let job = (self.minimal_forward.is_none() && (sources.shade != self.shade_text || game_free.text != self.shade_game_free.text)).then(|| ShadeJob {
            gpu: gpu.clone(), layout: self.shade_pl.clone(), entry: self.shade.get().map(|_| self.shade_entry),
            split: self.split_full_shade.as_ref().map(|split| SplitJob {
                surface_pl: split.surface_pl.clone(), light_pl: split.light_pl.clone(), terms_pl: split.terms_pl.clone(), half_ao_pl: split.half_ao.as_ref().map(|ao| ao.pl.clone()), terms_kernel: split.terms_kernel(), light_kernel: split.light_kernel(),
                terrain: split.terrain_surface.is_some(), constants: split.constants.clone() }),
            rsm: self.rsm_gather.is_some(), fog: self.fog_inject.as_ref().map(|_| self.fog_inject_pl.clone()),
            constants: self.shade_constants.clone(), text: sources.shade.clone(), game_free: game_free.clone(),
        });
        Ok((snapshot, sources, game_free, job))
    }

    /// Prepare glass, grass and voxel lighting from `sources`, then commit
    /// everything together (`ensure` last, before any assignment).
    fn commit_shader_reload(&mut self, gpu: &Gpu, sources: crate::shaders::LightingSources, game_free: crate::shaders::GameFree,
            shade: Option<ShadeBuilt>, ensure: impl FnOnce() -> Result<(), String>) -> Result<bool, String> {
        // No live assignment above or below until all prepares have succeeded.
        let transparency = self.transparency.as_ref().map(|t| t.prepare_reload(gpu, sources.transparency))
            .transpose().map_err(|e| format!("glass reload: {e}"))?.flatten();
        let grass = self.grass.as_ref().map(|g| g.prepare_reload(gpu, sources.grass, sources.grass_selection))
            .transpose().map_err(|e| format!("near grass reload: {e}"))?.flatten();
        let far_grass = self.far_grass.as_ref().map(|g| g.prepare_reload(gpu, sources.far_grass))
            .transpose().map_err(|e| format!("far grass reload: {e}"))?.flatten();
        let voxel = self.voxel_forest.as_ref().map(|v| v.prepare_reload(gpu, sources.voxel))
            .transpose().map_err(|e| format!("voxel reload: {e}"))?.flatten();
        let rebuilt = shade.is_some() || transparency.is_some() || grass.is_some() || far_grass.is_some() || voxel.is_some();
        ensure()?;
        if !rebuilt { return Ok(false); }
        if let Some((pipeline, split, classify, gather, fog)) = shade {
            self.shade = pipeline.map(std::sync::OnceLock::from).unwrap_or_default();
            if let (Some(live), Some(made)) = (self.split_full_shade.as_mut(), split) {
                live.surface = made.surface;
                live.terrain_surface = made.terrain_surface;
                live.game_surface = made.game_surface;
                live.light = made.light;
                if let (Some(t), Some(terms)) = (live.terms.as_mut(), made.terms) { t.0 = terms; }
                if let (Some(ao), Some(pipeline)) = (live.half_ao.as_mut(), made.half_ao) { ao.pipeline = pipeline; }
            }
            self.shade_classify = VbOnly(Some(classify)); self.rsm_gather = gather; self.fog_inject = fog; self.shade_text = sources.shade; self.shade_game_free = game_free;
            // Made again from the new text when next asked for.
            *self.shade_unlit.lock().unwrap() = None;
            self.shade_stages.forget();
            self.shade_diagnostic = std::sync::OnceLock::new();
            self.probe_fog = std::sync::OnceLock::new();
        }
        if let Some(reload) = transparency { self.transparency.as_mut().unwrap().commit_reload(reload); }
        if let Some(reload) = grass { self.grass.as_mut().unwrap().commit_reload(reload); }
        if let Some(reload) = far_grass { self.far_grass.as_mut().unwrap().commit_reload(reload); }
        if let Some(reload) = voxel { self.voxel_forest.as_mut().unwrap().commit_reload(reload); }
        self.shader_generation += 1;
        self.invalidate_shadow();
        self.reset_history();
        gpu.persist_pipeline_cache();
        Ok(true)
    }

    /// Successful whole-lighting reloads since this renderer was constructed.
    pub fn shader_generation(&self) -> u64 { self.shader_generation }

    /// Live frame-cache counters; steady-frame deltas expose unexpected GPU
    /// resource creation without enabling timestamp profiling or readback.
    pub fn resource_cache_stats(&self) -> ResourceCacheStats {
        let mut stats = self.output_view.lock().unwrap().stats();
        stats.add(self.shadow_view.lock().unwrap().stats());
        for resources in self.frame_resources.lock().unwrap().iter() { stats.add(resources.stats()); }
        if let Some(fx) = self.fx.0.lock().unwrap().as_ref() { stats.add(fx.resource_cache_stats()); }
        stats
    }

    /// The exposure (EV100) automatic exposure chose for `view`, as it
    /// reached the CPU a few frames after the GPU adapted it. `None` without
    /// [`Lighting::auto_exposure`] or before the view's first measurement.
    pub fn exposure_ev100(&self, view: usize) -> Option<f32> { self.auto_exposure.mirrored(view).map(|m| m[0]) }

    /// What automatic exposure's meter read for `view`: the scene's EV100
    /// before the range and compensation. Tune `min_ev100`/`max_ev100` with it.
    pub fn metered_ev100(&self, view: usize) -> Option<f32> { self.auto_exposure.mirrored(view).map(|m| m[1]) }

    /// Also tone every frame for an HDR screen: `headroom` is how many times
    /// brighter than SDR white the display can show (from
    /// [`crate::hdr::HdrDisplay`]); 1 or less turns the HDR copy off. The
    /// SDR output is unchanged either way. See [`crate::hdr`].
    pub fn set_hdr_headroom(&self, headroom: f32) {
        self.hdr_target.lock().unwrap().headroom = if headroom.is_finite() { headroom.clamp(1.0, 64.0) } else { 1.0 };
    }
    pub fn hdr_headroom(&self) -> f32 { self.hdr_target.lock().unwrap().headroom }

    /// The last frame for an HDR screen (`Rgba16Float`, linear, 1.0 = SDR
    /// white, the output's size), while a headroom above 1 is set. The
    /// minimum graphics profile tones SDR only and has none.
    pub fn hdr_output(&self) -> Option<wgpu::Texture> {
        if self.minimal_forward.is_some() || self.portable.is_some() { return None; }
        self.hdr_target.lock().unwrap().texture()
    }

    /// Snap automatic exposure to the next measurement (a level change, a
    /// teleport) without forgetting TAA history.
    pub fn reset_exposure(&self) { self.auto_exposure.reset(); }

    /// Forget TAA history: the next frame starts from scratch (a camera cut).
    /// Automatic exposure snaps to its next measurement too.
    pub fn reset_history(&self) {
        self.history.lock().unwrap().clear();
        self.auto_exposure.reset();
        if let Some(sssr) = &self.sssr.0 { sssr.reset(); }
        self.rsm.lock().unwrap().reset();
        if let Some(froxels) = &self.froxels.0 { froxels.lock().unwrap().reset(); }
        self.foliage_planners.lock().unwrap().clear();
        let mut up = self.upscaling.lock().unwrap();
        if let Some(motion) = &up.motion { motion.reset(); }
        if let Some(portable) = &mut up.portable { portable.reset(); }
        up.layout.clear();
    }

    /// Restart subpixel sampling for a deterministic stationary A/B capture.
    /// Render/profile sequence IDs remain monotonic. Normal camera cuts should
    /// call reset_history() and let the temporal sampling sequence continue.
    pub fn reset_capture_sampling(&self) {
        self.reset_history();
        self.frame.store(0, std::sync::atomic::Ordering::Relaxed);
    }

    /// Opt-in, one shutter policy per view. Empty disables the post effect.
    /// Ignored on the low tier, which has no motion blur: its pipelines
    /// would otherwise compile in the frame that asks, for nothing.
    pub fn set_motion_blur(&self, gpu: &Gpu, settings: &[crate::motion_blur::Settings]) {
        if self.minimal_forward.is_some() { return; }
        let mut blur=self.motion_blur.lock().unwrap();
        if blur.is_none() && settings.iter().any(|s|s.strength>0.) {
            *blur=Some(crate::motion_blur::Resources::new(gpu));
        }
        if let Some(blur)=blur.as_mut() {blur.settings=settings.to_vec();}
    }

    /// Opt-in thin-lens depth of field, one lens per view in view order.
    /// Empty or `f_stop <= 0` skips it; resources exist only once opted in.
    /// Ignored on the low tier, which has no depth of field.
    pub fn set_depth_of_field(&self, gpu: &Gpu, settings: &[crate::depth_of_field::Settings]) {
        if self.minimal_forward.is_some() { return; }
        let mut dof=self.depth_of_field.lock().unwrap();
        if dof.is_none() && settings.iter().any(|s|s.active()) {
            *dof=Some(crate::depth_of_field::Resources::new(gpu));
        }
        if let Some(dof)=dof.as_mut() {dof.settings=settings.to_vec();}
    }

    /// Build the depth of field pipelines ahead of the first open lens.
    pub fn prepare_depth_of_field(&self, gpu: &Gpu) {
        if self.minimal_forward.is_some() { return; }
        let mut dof=self.depth_of_field.lock().unwrap();
        if dof.is_none() { *dof=Some(crate::depth_of_field::Resources::new(gpu)); }
    }

    /// Select an explicit reconstruction mode. Failure keeps the prior mode.
    /// Native allocates no DLSS feature; motion history is optional for blur.
    /// The low tier draws at its output size and refuses any mode but
    /// Native (no upscaler or motion pipelines made for it).
    pub fn set_upscale(&self, gpu: &Gpu, mode: crate::upscale::UpscaleMode) -> Result<(), String> {
        if self.minimal_forward.is_some() {
            return if mode == crate::upscale::UpscaleMode::Native { Ok(()) } else { Err("the low tier draws at its output size: no upscaling".into()) };
        }
        if mode != crate::upscale::UpscaleMode::Native
            && self.meadow.as_ref().is_some_and(|m|m.group_cache_enabled()) {
            return Err("experimental meadow group cache is native-only until page/reference motion history is validated; disable KERN_MEADOW_GROUP_CACHE for DLSS".into());
        }
        let mut up = self.upscaling.lock().unwrap();
        if up.mode == mode { return Ok(()); }
        if mode == crate::upscale::UpscaleMode::Native {
            *up = Upscaling::default();
        } else {
            // Initialize everything before committing a requested mode.
            let (backend, portable) = if mode.is_dlss() {
                (Some(crate::dlss::DlssContext::new(gpu)?), None)
            } else {
                (None, Some(crate::temporal_upscale::TemporalUpscaler::new(gpu)?))
            };
            let motion = self.motion_renderer(gpu)?;
            if let Some(forest)=&self.voxel_forest {forest.prepare_temporal(gpu)?;}
            *up = Upscaling { mode, backend, portable, motion: Some(motion),
                status: crate::upscale::UpscaleStatus { mode, views: Vec::new() }, layout: Vec::new() };
        }
        if let Some(forest)=&self.voxel_forest {forest.reset_targets();}
        drop(up);
        self.history.lock().unwrap().clear();
        gpu.persist_pipeline_cache();
        Ok(())
    }

    fn motion_renderer(&self, gpu: &Gpu) -> Result<crate::motion::MotionRenderer, String> {
        let (topology, clusters, skinned) = &self.motion_geometry;
        crate::motion::MotionRenderer::with_geometry(gpu, &self.instance_buffer, self.wind.buffer(), self.instances as usize,
            Some(crate::motion::Geometry { topology, clusters, skinned, leaves: Some(self.motion_leaf_maps.clone()) }))
    }

    pub fn upscale_status(&self) -> crate::upscale::UpscaleStatus {
        self.upscaling.lock().unwrap().status.clone()
    }

    /// One bounded world-space visual pool, shared by every split view.
    pub fn set_exhaust(&self, gpu: &Gpu, sprites: &[crate::exhaust::Sprite]) -> Result<(), String> {
        self.exhaust.set(gpu, sprites)
    }

    /// Shared visual birth pool; advance using simulation time, never render delta.
    pub fn update_wheel_particles(&self, gpu: &Gpu, simulation_time: f64, births: &[crate::wheel_particles::Birth]) -> Result<(), String> {
        self.wheel_particles.update(gpu, simulation_time, births)
    }
    pub fn reset_wheel_particles(&self) { self.wheel_particles.reset(); }

    /// Render-frame duration, not CPU submission time. Pauses/hitches are bounded.
    pub fn set_frame_time_ms(&self, milliseconds: f32) {
        let ms = if milliseconds.is_finite() { milliseconds.clamp(1.0, 100.0) } else { 1000.0 / 60.0 };
        self.frame_time_ms.store(ms.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }

    /// Enable delayed GPU pass timestamps. Repeated calls preserve in-flight
    /// samples and reuse the four buffers; unsupported devices return an error.
    pub fn set_async_gpu_profiling(&self, gpu: &Gpu, enabled: bool) -> Result<(), String> {
        if let Some(forward)=&self.minimal_forward {let mut f=forward.lock().unwrap();f.profiler.configure(gpu,enabled)?;f.profiling=enabled;return Ok(());}
        self.async_gpu_profile.lock().unwrap().configure(gpu, enabled)
    }

    /// Constructor CPU attribution, present only with KERN_STARTUP_PROFILE=1.
    /// Image decoding occurs before Renderer::new; queued GPU work is not timed.
    /// With KERN_CPU_SPANS=1: average CPU ms per frame for each phase of
    /// the frame since the last call, and the number of frames.
    pub fn cpu_spans(&self) -> Option<(Vec<(&'static str, f64)>, u64)> { self.cpu_spans.as_ref().map(|c| c.take()) }

    /// A per-view uniform buffer reused across frames: written with
    /// `write_buffer`, which lands before this frame's commands run and
    /// after the previous frame's (one queue), instead of a new buffer.
    fn view_uniform(&self, gpu: &Gpu, view: usize, slot: usize, label: &str, data: &[u8]) -> wgpu::Buffer {
        let mut all = self.view_uniforms.lock().unwrap();
        if all.len() <= view { all.resize_with(view + 1, Default::default); }
        let entry = &mut all[view][slot];
        if entry.as_ref().is_none_or(|b| b.size() != data.len() as u64) {
            *entry = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: data.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
        }
        let b = entry.clone().unwrap();
        gpu.queue.write_buffer(&b, 0, data);
        b
    }

    /// Advance queued GPU debris without shading a frame. Replay seeking uses
    /// this once per recorded tick so spawning/collisions retain their order.
    pub fn advance_replay_debris(&self, gpu: &Gpu) {
        if let Some(debris) = &self.debris {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            if debris.encode(gpu, &mut enc, None) { gpu.submit(Some(enc.finish())); }
        }
    }

    /// Optional shade-shader features this renderer's scene can reach.
    pub fn shade_features(&self) -> crate::shade_features::ShadeFeatures { self.shade_features }

    pub fn startup_profile(&self) -> Option<&crate::startup_profile::StartupProfile> {
        self.startup_profile.as_ref()
    }

    /// Associate the next render with the caller's frame ID. If not supplied,
    /// the renderer uses its own monotonically increasing render sequence.
    pub fn set_gpu_profile_frame_id(&self, frame_id: u64) {
        if let Some(forward)=&self.minimal_forward {forward.lock().unwrap().profile_frame_id=Some(frame_id);return;}
        self.profile_frame_id.store(frame_id, std::sync::atomic::Ordering::Relaxed);
    }

    /// Collect only completed timestamp copies, including while paused. This
    /// polls callbacks without waiting for a GPU submission to finish.
    pub fn drain_gpu_profiles(&self, gpu: &Gpu) -> crate::gpu_profile::GpuProfileDrain {
        if let Some(forward)=&self.minimal_forward {return forward.lock().unwrap().profiler.drain(gpu);}
        self.async_gpu_profile.lock().unwrap().drain(gpu)
    }

    /// Render one view to an RGBA8 image.
    pub fn render(&self, gpu: &Gpu, cam: &Camera, light: &Lighting, w: u32, h: u32) -> (Vec<u8>, FrameStats) {
        self.render_picking(gpu, cam, light, w, h, &[])
    }

    /// Render, and report what covers each of `picks` (pixel coordinates).
    pub fn render_picking(&self, gpu: &Gpu, cam: &Camera, light: &Lighting, w: u32, h: u32, picks: &[(u32, u32)]) -> (Vec<u8>, FrameStats) {
        self.render_views(gpu, &[ViewRect { cam: *cam, x: 0, y: 0, w, h }], light, w, h, picks)
    }

    /// Split screen: every view is culled, rastered and shaded on its own
    /// and tonemapped into its rectangle of one `out_w` x `out_h` image.
    /// One sun shadow map covers all the cameras. Picks refer to view 0.
    pub fn render_views(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, out_w: u32, out_h: u32, picks: &[(u32, u32)]) -> (Vec<u8>, FrameStats) {
        self.try_render_views(gpu, views, light, out_w, out_h, picks).expect("render views")
    }

    pub fn try_render_views(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, out_w: u32, out_h: u32, picks: &[(u32, u32)]) -> Result<(Vec<u8>, FrameStats), String> {
        let (_, pixels, stats) = self.frame_output(gpu, views, light, out_w, out_h, picks, Readback::ImageAndMetrics)?;
        Ok((pixels, stats))
    }

    /// Render directly to a GPU texture for an explicit interactive surface.
    /// No counter, timestamp or full-image readback stalls the live frame.
    pub fn render_texture(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, out_w: u32, out_h: u32) -> wgpu::Texture {
        self.try_render_texture(gpu, views, light, out_w, out_h).expect("render texture")
    }

    /// An output texture for `try_render_into`, made once per size.
    pub fn output_texture(gpu: &Gpu, out_w: u32, out_h: u32) -> wgpu::Texture {
        gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("frame output"),
            size: wgpu::Extent3d { width: out_w, height: out_h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] })
    }

    /// Like `try_render_texture`, but into the caller's texture (from
    /// `output_texture`), so a game loop allocates no output per frame.
    /// The texture is overwritten; present or copy it before the next call.
    pub fn try_render_into(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, target: &wgpu::Texture) -> Result<(), String> {
        self.frame_output_into(gpu, views, light, target.width(), target.height(), &[], Readback::None, Some(target), None).map(|_| ())
    }

    pub fn try_render_texture(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, out_w: u32, out_h: u32) -> Result<wgpu::Texture, String> {
        Ok(self.frame_output(gpu, views, light, out_w, out_h, &[], Readback::None)?.0)
    }

    /// Measure the exact rendered frame for an explicit developer capture.
    /// This waits for GPU counters/timestamps, but avoids an image readback.
    /// Normal gameplay should use `render_texture` instead.
    pub fn render_texture_profiled(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, out_w: u32, out_h: u32) -> (wgpu::Texture, FrameStats) {
        self.try_render_texture_profiled(gpu, views, light, out_w, out_h).expect("profiled render texture")
    }

    pub fn try_render_texture_profiled(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, out_w: u32, out_h: u32) -> Result<(wgpu::Texture, FrameStats), String> {
        let (texture, _, stats)=self.frame_output(gpu, views, light, out_w, out_h, &[], Readback::Metrics)?;
        Ok((texture,stats))
    }

    pub fn capture_visibility(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, w: u32, h: u32) -> Result<(wgpu::Texture, FrameStats), String> {
        let (texture, _, stats) = self.frame_output(gpu, views, light, w, h, &[], Readback::Visibility)?;
        Ok((texture, stats))
    }

    /// Present a submitted capture before the diagnostic CPU readbacks. The callback
    /// may enqueue more GPU work but must not re-enter the renderer.
    pub fn capture_visibility_submitted(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting,
        w: u32, h: u32, submitted: &mut dyn FnMut(&wgpu::Texture) -> Result<(), String>,
    ) -> Result<(wgpu::Texture, FrameStats, Vec<PendingVisibility>), String> {
        let mut pending=Vec::new();
        let (texture, _, stats) = self.frame_output_into(gpu, views, light, w, h, &[],
            Readback::Metrics, None, Some(FeedbackSubmission {show:submitted,views:&mut pending}))?;
        Ok((texture, stats, pending))
    }

    /// Replace the ENTIRE meadow only in an explicit bounded test scene.
    /// The caller supplies an enclosed source field and validates current GPU
    /// publication after every diagnostic render. No interactive game enables
    /// this API; live replacement additionally needs spatial source fallback.
    pub fn install_meadow_brick_fixture(&mut self, gpu: &Gpu,
        source: &crate::meadow_voxel_samples::MeadowVoxelSamples,
        plan: crate::meadow_brick_field::BrickPlan, lod_pixels: f32) -> Result<(), String> {
        if !lod_pixels.is_finite() || lod_pixels < 0.0 {
            return Err("invalid brick projected error".into());
        }
        let meadow = self.meadow.as_ref().ok_or("brick fixture requires source meadow")?;
        let field = meadow.new_brick_field(gpu, source, plan)?;
        let renderer = crate::vegetation_brick_render::VegetationBrickRenderer::new(gpu,
            &self.voxel_scene_layout, &self.volume_view_layout, field.levels(),
            field.levels_buffer(), field.cells_buffer(), field.status_buffer())?;
        self.meadow_brick_fixture = Some(MeadowBrickFixture { field, renderer, lod_pixels,
            generation: std::sync::atomic::AtomicU32::new(0), frozen: false });
        Ok(())
    }

    /// Explicit consumer-only fixture A/B. The caller must first read and
    /// validate publication. Freeze retains the same cells/status/generation;
    /// it is not a production current-pose cache and must be cleared on pose changes.
    pub fn set_meadow_brick_fixture_frozen(&mut self, frozen: bool) -> Result<(), String> {
        let b=self.meadow_brick_fixture.as_mut().ok_or("brick fixture not installed")?;
        if frozen && b.generation.load(std::sync::atomic::Ordering::Relaxed)==0 {
            return Err("cannot freeze brick fixture before first generation".into());
        }
        b.frozen=frozen;Ok(())
    }

    pub fn set_meadow_brick_fixture_empty_skip(&mut self, enabled: bool) -> Result<(), String> {
        self.meadow_brick_fixture.as_mut().ok_or("brick fixture not installed")?
            .renderer.set_empty_skip(enabled);Ok(())
    }

    pub fn set_meadow_brick_fixture_empty_jump(&mut self, enabled: bool) -> Result<(), String> {
        self.meadow_brick_fixture.as_mut().ok_or("brick fixture not installed")?
            .renderer.set_empty_jump(enabled);Ok(())
    }

    pub fn set_meadow_brick_fixture_smooth_mips(&mut self, enabled: bool) -> Result<(), String> {
        self.meadow_brick_fixture.as_mut().ok_or("brick fixture not installed")?
            .renderer.set_smooth_mips(enabled);Ok(())
    }
    pub fn set_meadow_brick_fixture_lod_pixels(&mut self, pixels:f32) -> Result<(),String> {
        if !pixels.is_finite() || pixels<0.0 {return Err("invalid brick projected error".into());}
        self.meadow_brick_fixture.as_mut().ok_or("brick fixture not installed")?.lod_pixels=pixels;Ok(())
    }

    /// Provider buffers are COPY_SRC; readback is explicit and excluded from
    /// GPU frame time. Returns generation, levels, cells, status, allocation.
    pub fn meadow_brick_fixture_buffers(&self) -> Option<(u32, wgpu::Buffer, wgpu::Buffer, wgpu::Buffer, u64)> {
        self.meadow_brick_fixture.as_ref().map(|b| (
            b.generation.load(std::sync::atomic::Ordering::Relaxed),
            b.field.levels_buffer().clone(), b.field.cells_buffer().clone(),
            b.field.status_buffer().clone(), b.field.gpu_bytes()))
    }

    pub fn meadow_brick_fixture_diagnostics(&self, gpu: &Gpu)
        -> Result<Vec<crate::vegetation_brick_render::VegetationBrickStats>, String> {
        self.meadow_brick_fixture.as_ref().map(|b| b.renderer.diagnostics(gpu)).unwrap_or(Ok(Vec::new()))
    }

    pub fn meadow_brick_fixture_layers(&self) -> Vec<wgpu::Texture> {
        self.meadow_brick_fixture.as_ref().map(|b| b.renderer.layers()).unwrap_or_default()
    }

    /// Actual source colour/alpha for bounded, explicit optical comparisons.
    /// Includes no GPU wait or readback and does not expose aggregate layers.
    pub fn meadow_source_fixture_layers(&self) -> Vec<wgpu::Texture> {
        self.meadow.as_ref().map(|m|m.source_fixture_layers()).unwrap_or_default()
    }
    /// Explicit capture-only raw aggregate layers, before scene composition or DLSS.
    pub fn meadow_aggregate_raw(&self, gpu: &Gpu) -> Result<Vec<crate::meadow::MeadowAggregateRaw>, String> {
        self.meadow.as_ref().map_or_else(|| Ok(Vec::new()), |m| m.aggregate_raw(gpu))
    }

    /// Explicit offline validation readback; normal frame rendering never waits.
    /// Expensive explicit offline diagnostic; never part of the frame loop.
    pub fn voxel_raster_profile(&self,gpu:&Gpu)->Result<Vec<serde_json::Value>,String> {
        let mut profiles=self.voxel_forest.as_ref().map_or(Ok(Vec::new()),|f|f.raster_profile(gpu))?;
        if let Some(forest)=&self.gpu_forest {forest.0.annotate_raster_profile(gpu,&mut profiles)?;}
        Ok(profiles)
    }
    pub fn voxel_diagnostics(&self, gpu: &Gpu) -> Result<Option<Vec<crate::voxel_forest::VoxelViewDiagnostics>>,String> {
        self.voxel_forest.as_ref().map(|forest|forest.diagnostics(gpu)).transpose()
    }
    /// Explicit experimental native comparison; no interactive default changes.
    pub fn set_aggregate_lod_enabled(&self,enabled:bool) {
        self.aggregate_lod_enabled.store(enabled,std::sync::atomic::Ordering::Relaxed);
        self.reset_history();
    }
    pub fn set_foliage_world_enabled(&self,enabled:bool) {
        self.foliage_world_enabled.store(enabled,std::sync::atomic::Ordering::Relaxed);
    }
    pub fn foliage_world_diagnostics(&self,gpu:&Gpu)->Result<Vec<crate::foliage_world_render::WorldFoliageDiagnostics>,String> {
        self.foliage_world.as_ref().map_or_else(||Ok(Vec::new()),|f|f.diagnostics(gpu))
    }
    pub fn foliage_world_layers_rgba16(&self,gpu:&Gpu)->Result<Vec<(u32,u32,Vec<u8>)>,String> {
        self.foliage_world.as_ref().map_or_else(||Ok(Vec::new()),|f|f.layers(gpu))
    }

    /// Explicit development-fixture access to the actual post-render pose,
    /// source-instance and optional volume-instance buffers. No automatic
    /// readback, synchronization or CPU updates occur in the live renderer.
    pub fn part_wind_debug_buffers(&self) -> Option<(&wgpu::Buffer, &wgpu::Buffer, Option<&wgpu::Buffer>)> {
        self.part_wind.as_ref().map(|parts| (parts.poses(), &self.instance_buffer,
            self.voxel_forest.as_ref().map(|forest|forest.tree_buffer())))
    }

    /// Explicit validation only: read post-compute rigid actor transforms
    /// without a duplicate CPU animation path or normal-gameplay readback.
    pub fn baked_animation_debug_instances(&self)->Option<&wgpu::Buffer> {
        self.baked_animations.as_ref().map(|_|&self.instance_buffer)
    }

    /// Explicit validation only: the debris pool's instances as the GPU
    /// last wrote them (waits for the GPU).
    pub fn debris_debug_instances(&self, gpu: &Gpu) -> Result<Vec<crate::scene::GpuInstance>, String> {
        let d = self.debris.as_ref().ok_or("no debris pool")?;
        d.read_instances(gpu, &self.instance_buffer)
    }

    /// Explicit offline validation; no readback or wait in normal play.
    pub fn far_grass_diagnostics(&self, gpu: &Gpu) -> Result<Option<Vec<crate::far_grass::FarGrassDiagnostics>>,String> {
        self.far_grass.as_ref().map(|grass|grass.diagnostics(gpu)).transpose()
    }

    pub fn far_grass_layers_rgba16(&self, gpu: &Gpu) -> Result<Vec<(u32,u32,Vec<u8>)>,String> {
        match &self.far_grass { Some(grass)=>grass.layers_rgba16(gpu), None=>Ok(Vec::new()) }
    }

    /// Explicit raw premultiplied HDR + alpha readback for voxel validation.
    pub fn voxel_layers_rgba16(&self,gpu:&Gpu)->Result<Vec<(u32,u32,Vec<u8>)>,String> {
        match &self.voxel_forest {Some(forest)=>forest.layers_rgba16(gpu),None=>Ok(Vec::new())}
    }

    fn tree_cull_and_raster(&self,enc:&mut wgpu::CommandEncoder,gpu:&Gpu,v:&ViewTargets,color:&wgpu::TextureView,depth:&wgpu::TextureView,
        index:usize,size:(u32,u32),ts:&mut u32,names:&mut Vec<&'static str>) {
        let mut targets=self.occlusion.targets.lock().unwrap();
        if targets.len()<=index {targets.resize_with(index+1,||None);}
        let pyramid=self.occlusion.pyramid.as_ref().expect("enabled tree pyramid");
        if !targets[index].as_ref().is_some_and(|t|t.size==size) {targets[index]=Some(pyramid.target(gpu,size));}
        let target=targets[index].as_ref().unwrap();
        let history=self.occlusion.history_buffer(gpu,index,self.instances);
        let phases: [wgpu::BindGroup;2]=std::array::from_fn(|phase|bind(gpu,&self.view_cull_layout,&self.cull_view_entries([
            (0,v.uniform.as_entire_binding()),(1,v.visible.as_entire_binding()),(2,v.counter.as_entire_binding()),
            (5,v.foliage_selection.as_entire_binding()),
            (6,self.occlusion.phases[phase].as_entire_binding()),(7,wgpu::BindingResource::TextureView(&target.view)),
            (8,self.cull_tables.buffer.as_entire_binding()),(10,v.spatial_owners.as_entire_binding()),
            (14,self.receiver_demand.buffer().as_entire_binding()),(15,history.as_entire_binding())])));
        self.cull_and_raster_pass(enc,gpu,v,Some(color),depth,ts,names,"occluder cull",RasterPass::Color,Some(&phases[0]),false,None,None);
        let time=self.query.as_ref().map(|(qs,_,_)|{names.push("occlusion pyramid");(qs,timestamp_pair(ts))});
        pyramid.encode(gpu,enc,depth,target,time);
        self.cull_and_raster_pass(enc,gpu,v,Some(color),depth,ts,names,"remaining cull",RasterPass::Color,Some(&phases[1]),true,None,None);
        let time=self.query.as_ref().filter(|_|self.occlusion.history_first).map(|(qs,_,_)|{names.push("visibility history");(qs,timestamp_pair(ts))});
        self.occlusion.capture_history(gpu,enc,&history,color,&v.visible,size,time);
        if self.occlusion.history_first {enc.copy_buffer_to_buffer(&v.counter,18*4,&history,32772,4);}
    }
    /// Blocking diagnostic only: per-input-pixel opacity-weighted
    /// (previous_world-current_world).xyz and current ray distance.w, RGBA32F.
    /// Empty with native reconstruction; normal frames never read this back.
    pub fn voxel_motion_layers_rgba32(&self,gpu:&Gpu)->Result<Vec<(u32,u32,Vec<u8>)>,String> {
        match &self.voxel_forest {Some(forest)=>forest.motion_layers_rgba32(gpu),None=>Ok(Vec::new())}
    }

    /// Press the source meadow under oriented ground contacts. Supply up to
    /// 512 bodies with stable IDs once per displayed frame, including resting
    /// bodies. Simulation seconds drive trail recovery across all views.
    /// Scenes without a GPU meadow accept this call without doing work.
    pub fn set_meadow_pressure(&self, gpu: &Gpu, seconds: f64, footprints: &[crate::meadow::Footprint]) -> Result<(), String> {
        match &self.meadow {
            Some(meadow) => meadow.set_pressure(gpu, seconds, footprints),
            None => Ok(()),
        }
    }

    /// Stream ground samples without replacing the renderer or meadow geometry.
    pub fn update_meadow_ground(&mut self, gpu: &Gpu, origin: [f32; 2], samples: &[[f32; 4]]) -> Result<(), String> {
        self.meadow.as_mut().ok_or("scene has no meadow")?.update_ground(gpu, origin, samples)
    }

    /// Explicit blocking diagnostic for the per-view GPU placement/LOD lists.
    /// Normal gameplay and asynchronous GPU profiling never read these back.
    pub fn meadow_diagnostics(&self,gpu:&Gpu)->Result<Vec<crate::meadow::MeadowStats>,String> {
        if !self.debug_options().draws_meadow() { return Ok(Vec::new()); }
        match &self.meadow {Some(meadow)=>meadow.diagnostics(gpu),None=>Ok(Vec::new())}
    }

    /// Configured material state with the live meadow toggle applied. False
    /// when no meadow source exists in this scene; never rereads process env.
    pub fn meadow_substrate_enabled(&self) -> bool {
        self.meadow_substrate_enabled && self.debug_options().draws_meadow()
    }

    /// Actual configured/live analytic ground AO strength; never a fresh env
    /// query. Zero without a meadow field or when live meadow/count is off.
    pub fn meadow_contact_ao_strength(&self) -> f32 {
        f32::from_bits(self.meadow_substrate_settings.with_debug(self.debug_options()).control[3])
    }
    pub fn meadow_contact_ao_radius(&self) -> f32 {
        self.meadow_substrate_settings.with_debug(self.debug_options()).contact[1]
    }
    pub fn meadow_edge_shadow_stats(&self) -> Option<crate::meadow::MeadowEdgeShadowStats> {
        let mut stats = self.meadow.as_ref()?.edge_shadow_stats()?;
        stats.enabled &= self.debug_options().draws_meadow() && self.meadow_brick_fixture.is_none();
        Some(stats)
    }

    /// Blast effects (`fx::Effects::flush`): the clock, and the live puffs
    /// when they changed.
    /// Sprites for the next frames (`sprites::Sprite`), replacing the last set.
    pub fn set_sprites(&self, gpu: &Gpu, sprites: &[crate::sprites::Sprite]) -> Result<(), String> { self.sprites.set(gpu, sprites) }
    /// Upload a sprite picture (sheets, faces, prompts) under `id`.
    pub fn set_sprite_image(&self, gpu: &Gpu, id: crate::sprites::SpriteImage, picture: &crate::picture::Picture, filter: crate::hud::ImageFilter) { self.sprites.set_picture(gpu, id, picture, filter) }
    /// Use a texture (a `sprites::Canvas`, sRGB premultiplied) as sprite `id`.
    pub fn set_sprite_texture(&self, gpu: &Gpu, id: crate::sprites::SpriteImage, texture: &wgpu::Texture, filter: crate::hud::ImageFilter) { self.sprites.set_texture(gpu, id, texture, filter) }
    pub fn remove_sprite_image(&self, id: crate::sprites::SpriteImage) { self.sprites.remove(id) }

    /// Last per-view smoke resolution/sample decisions; no GPU readback.
    pub fn smoke_quality_stats(&self) -> Vec<crate::fx::SmokeQualityStats> {
        self.fx.0.lock().unwrap().as_ref().map_or_else(Vec::new, |fx| fx.quality_stats())
    }

    /// Whether the current lighting path and requested device limits support the smoke volume.
    pub fn supports_baked_explosion_smoke(&self, gpu: &Gpu) -> bool {
        (!self.simple_lighting || self.full_explosions) && self.minimal_forward.is_none()
            && crate::fx::baked_smoke_fits(gpu.device.limits().max_texture_dimension_3d)
    }

    /// Explosions as on desktop lighting, baked smoke included, also with the
    /// simple or compact shade pass: for a game that shades cheaply on a fast
    /// GPU (a headset's frame rate), not on a weak one. Before
    /// [`Self::prepare_explosions`].
    pub fn set_full_explosions(&mut self, on: bool) { self.full_explosions = on; }

    /// The explosion budget of this lighting profile: full on desktop
    /// lighting, low on simple lighting, minimum on the minimal forward path.
    pub fn explosion_budget(&self) -> crate::fx::ExplosionBudget {
        if self.minimal_forward.is_some() { crate::fx::ExplosionBudget::MINIMUM }
        else if self.simple_lighting && !self.full_explosions { crate::fx::ExplosionBudget::LOW }
        else { crate::fx::ExplosionBudget::FULL }
    }

    /// Whether this profile draws GPU particles (the minimal forward path does not).
    pub fn draws_gpu_particles(&self) -> bool { self.minimal_forward.is_none() }
    /// Whether this renderer draws on the low tier (the forward renderer).
    pub fn low_tier(&self) -> bool { self.minimal_forward.is_some() }

    /// Compile effect pipelines during loading instead of the first explosion.
    pub fn prepare_effects(&self, gpu: &Gpu) { self.fx.prepare(gpu); }

    /// Upload the applicable smoke and submit an offscreen explosion during startup.
    pub fn prepare_explosions(&self, gpu: &Gpu) -> Result<(), String> {
        self.prepare_effects(gpu);
        self.fx.0.lock().unwrap().as_mut().expect("effects prepared").warm_explosion(
            gpu, self.supports_baked_explosion_smoke(gpu), self.minimal_forward.is_some())
    }

    /// The GPU particle pool and its pipelines, made while loading rather
    /// than in the frame of the first burst (Spellstorm, 30 November 2026:
    /// a hitch in the browser when the first watcher blew up).
    /// The low tier neither runs nor draws the pool: no pool, no pipelines
    /// (here or at the first burst, which would compile in a frame).
    pub fn prepare_gpu_particles(&self, gpu: &Gpu, capacity: u32) {
        if self.minimal_forward.is_none() { self.gpu_particles.prepare(gpu, capacity); }
    }

    /// Emitters and clock for the GPU particle pool (`gpu_particles::GpuParticles::flush`).
    /// Ignored on the low tier (see [`Renderer::prepare_gpu_particles`]).
    pub fn update_gpu_particles(&self, gpu: &Gpu, update: crate::gpu_particles::Update) -> Result<(), String> {
        if self.minimal_forward.is_some() { return Ok(()); }
        self.gpu_particles.update(gpu, update)
    }

    pub fn set_effects(&self, gpu: &Gpu, time: f32, puffs: Option<&[crate::fx::Puff]>) -> Result<(), String> {
        self.fx.set(gpu, time, puffs);
        Ok(())
    }

    /// Symbols over the picture of the first live screen, from the next frame
    /// on, `None` for none. Their size is that of the list, whose shape is the
    /// display's; the picture itself holds 512 by 512.
    pub fn set_live_screen_overlay(&self, list: Option<crate::hud::HudDrawList>) {
        if let Some(screens) = &self.live_screens { screens.lock().unwrap().overlay = list; }
    }

    pub fn set_screen_broadcast(&self, shot: Option<(u32, std::sync::Arc<crate::screen_feed::BroadcastShot>, u32)>) {
        if let Some(screens) = &self.live_screens { screens.lock().unwrap().cutaway.shot = shot; }
    }

    pub(crate) fn set_crowd_humans(&self, gpu: &Gpu, actors: Option<&[crate::humans::Instance]>, first: u32, ambient_lux: Option<f32>, physical: bool) -> Result<(), String> {
        let mut humans = self.humans.lock().unwrap();
        let Some(actors) = actors.filter(|a| !a.is_empty()) else { *humans = None; return Ok(()) };
        // A new round reseats the crowd: keep the compiled pipelines, meshes
        // and detail (making them anew stalled the frame 20-300 ms).
        if let Some(r) = humans.as_mut() && r.reseat(gpu, actors, &self.instance_buffer, first, physical).is_ok() {
            r.ambient_lux = ambient_lux;
            return Ok(());
        }
        *humans = Some(crate::humans::ReviewRenderer::for_match(gpu, actors, &self.instance_buffer, first, physical)
            .map(|mut r| { r.ambient_lux = ambient_lux; r })?);
        Ok(())
    }

    /// Somebody in the crowd walks (`crowd::Crowd::set_walk`): their shadows
    /// are drawn from now on.
    pub(crate) fn crowd_walks(&self, gpu: &Gpu) {
        if let Some(h) = self.humans.lock().unwrap().as_mut() { h.walkers(gpu, &self.instance_buffer); }
    }

    /// Preload the shared human mesh and atlas for a small crowd seen up
    /// close. Call on the scene worker after the first `Crowd::flush`. The
    /// cutoff is projected body height in render pixels (minimum 32).
    /// Crowds that skip this stream detail on demand above 170 pixels.
    pub fn preload_crowd_detail(&self, gpu: &Gpu, above_px: u16) -> Result<(), String> {
        let mut humans = self.humans.lock().unwrap();
        let crowd = humans.as_mut().ok_or("no human crowd uploaded")?;
        crowd.preload_detail(gpu, above_px);
        Ok(())
    }

    /// Replace the specified seats' poses once for every view. A default
    /// pose returns a seat to normal animation. Reseating clears all poses.
    pub fn update_crowd_poses(&self, gpu: &Gpu, poses: &[(usize, crate::humans::PhysicalPose)]) -> Result<(), String> {
        if poses.is_empty() { return Ok(()); }
        let mut humans = self.humans.lock().unwrap();
        humans.as_mut().ok_or("no human crowd uploaded")?.update_poses(gpu, poses)
    }

    /// The crowd's mood, flee ring and kills (`crowd::Crowd::flush`).
    pub fn update_crowd(&self, gpu: &Gpu, uniform: &[u8], seats: Option<&[u8]>, alive: Option<(usize, &[u32])>) -> Result<(), String> {
        self.crowd.as_ref().ok_or("this scene reserved no crowd")?.update(gpu, uniform, seats, alive)
    }

    /// Spawns, grid changes and simulation steps for the scene's debris pool
    /// (called by `debris::Debris::flush`).
    #[allow(clippy::too_many_arguments)]
    pub fn update_debris(&self, gpu: &Gpu, spawns: &[crate::debris::Shard], occupancy: Option<(usize, &[u32])>, meta: Option<&crate::debris::Occupancy>,
        steps: u32, reset: bool, active: bool, tuning: &crate::debris::Tuning) -> Result<(), String> {
        if let Some(bounds)=&self.direct_bounds {bounds.lock().unwrap().shards(spawns,reset)?;}
        self.debris.as_ref().ok_or("this scene reserved no debris pool")?.update(gpu, spawns, occupancy, meta, steps, reset, active, tuning)
    }

    /// Update an existing instance range without rebuilding static geometry.
    /// Rewrite materials from `first` (an emissive sign flickering, a lamp
    /// changing colour). Layers and flags may change; the blend set of the
    /// scene (which materials are drawn blended) stays as built.
    pub fn update_materials(&self, gpu: &Gpu, first: usize, materials: &[crate::scene::Material]) -> Result<(), String> {
        if first.checked_add(materials.len()).is_none_or(|end| end > self.material_count) { return Err("material update exceeds uploaded scene".into()); }
        let (blocks, regions, roads) = &self.field_features;
        for (i, m) in materials.iter().enumerate() {
            let at = first + i;
            if (!regions && m.roughness >= 0.5 && blocks.iter().any(|b| b + crate::shade_features::REGION_WORD == at))
                || (!roads && m.metal >= 0.5 && blocks.iter().any(|b| b + crate::shade_features::ROAD_WORD == at)) {
                return Err("material update adds terrain regions or roads the scene was built without".into());
            }
        }
        gpu.queue.write_buffer(&self.materials, (first * std::mem::size_of::<crate::scene::Material>()) as u64, bytemuck::cast_slice(materials));
        self.scene_tables.write_materials(gpu, first, materials);
        self.cull_tables.write(gpu, crate::cull_tables::MATERIALS, (first * std::mem::size_of::<crate::scene::Material>()) as u64, bytemuck::cast_slice(materials));
        Ok(())
    }

    /// Stand a full plant (SceneVegetation::append) at `root`: its built root
    /// moved rigidly and at most shrunk. Poses, members, branch volumes and
    /// aggregate groups follow on the GPU from the next frame; no rebuild.
    pub fn move_plant(&self, gpu: &Gpu, plant: &crate::vegetation_asset::MovablePlant, root: Mat4) -> Result<(), String> {
        let parts = self.part_wind.as_ref().ok_or("moved plant has no part wind rig")?;
        let ratio = max_column(root) / max_column(plant.built);
        let delta = root * plant.built.inverse();
        parts.move_assembly(gpu, plant.pose, delta, ratio)?;
        if !plant.groups.is_empty() {
            self.aggregate_lod.as_ref().ok_or("moved plant has no aggregate selection")?
                .move_groups(gpu, plant.groups.clone(), delta, ratio)?;
        }
        self.invalidate_dynamic_shadow();
        Ok(())
    }

    /// How whole-plant proxies (forest volume indices) draw while a moved
    /// full assembly or a card tree stands in for their plant.
    pub fn set_plant_proxies(&self, gpu: &Gpu, volumes: &[(u32, crate::vegetation_asset::ProxyShow)]) -> Result<(), String> {
        if volumes.is_empty() { return Ok(()); }
        let forest = self.voxel_forest.as_ref().ok_or("no voxel forest")?;
        for &(volume, show) in volumes { forest.set_proxy_show(gpu, volume, show)?; }
        self.invalidate_dynamic_shadow();
        Ok(())
    }

    /// Relocate reserved whole-plant proxies, preserving their owner indices
    /// and shared asset data. Branch volumes remain GPU-posed and immutable here.
    pub fn replace_plant_proxy_instances(&self, gpu: &Gpu, first: u32,
        volumes: &[crate::foliage_volume_data::GpuTree], sources: &[crate::scene::GpuInstance]) -> Result<(), String> {
        let forest = self.voxel_forest.as_ref().ok_or("no voxel forest")?;
        forest.validate_proxy_update(first, volumes)?;
        if volumes.is_empty() { return Ok(()); }
        let owner = volumes[0].meta[0] as usize;
        if sources.len() != volumes.len() || volumes.iter().enumerate().any(|(i,v)| v.meta[0] as usize != owner+i) ||
            sources.iter().any(|s| s.cluster_count != 0 || !s.rows.iter().flatten().chain(s.sphere.iter()).all(|x| x.is_finite())) {
            return Err("proxy owners must be contiguous, finite, geometry-free instances".into());
        }
        let budget = self.canopies.lock().unwrap()[0].prepare_proxy_update(owner, sources)?;
        self.write_instances_inner(gpu, owner, sources, true)?;
        crate::canopy::CanopyClipmap::commit_proxy_update_all(&mut self.canopies.lock().unwrap(),&budget);
        gpu.queue.write_buffer(forest.tree_buffer(), first as u64 * std::mem::size_of::<crate::foliage_volume_data::GpuTree>() as u64, bytemuck::cast_slice(volumes));
        // Relocated volume IDs must not reproject the previous tree's pixels.
        self.reset_history();
        Ok(())
    }

    /// Update a same-sized baked terrain sun field without a new renderer.
    pub fn update_baked_terrain_sun(&mut self, gpu: &Gpu, hf: crate::scene::Heightfield, sun: &[f32]) -> Result<(), String> {
        if (self.world_visibility.enabled && !self.world_visibility.baked) || hf.w != self.hf.w || hf.h != self.hf.h || hf.heights.len() != sun.len() ||
            sun.len() != hf.w as usize * hf.h as usize || !hf.cell.is_finite() || hf.cell <= 0.0 ||
            hf.origin.iter().chain(hf.heights.iter()).chain(sun.iter()).any(|x| !x.is_finite()) {
            return Err("baked terrain sun update must preserve dimensions and finite samples".into());
        }
        let data: Vec<[f32;2]> = hf.heights.iter().zip(sun).map(|(&h,&v)| [h,v]).collect();
        gpu.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: self.heightfield.texture(), mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(&data), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(hf.w*8), rows_per_image: Some(hf.h) },
            wgpu::Extent3d {width:hf.w,height:hf.h,depth_or_array_layers:1});
        self.hf = hf;
        self.invalidate_shadow();
        Ok(())
    }

    /// Restore the instance array of the same reserved scene during a rewind.
    /// Geometry and pool layout must be unchanged. The caller must also reset
    /// GPU simulation owners (debris/crowd/actors) before the next rendered frame.
    pub fn reset_instance_state(&self, gpu: &Gpu, instances: &[crate::scene::GpuInstance]) -> Result<(), String> {
        if instances.len() != self.instances as usize { return Err("rewind instance layout changed".into()); }
        self.write_instances(gpu, 0, instances)?;
        self.invalidate_dynamic_shadow();
        Ok(())
    }

    /// Update vertex positions/normals in a previously reserved range. The same
    /// topology backs the main, shadow, transparency and motion passes.
    pub fn update_vertices(&self, gpu: &Gpu, first: usize, vertices: &[crate::cluster::Vertex]) -> Result<(), String> {
        let bytes = bytemuck::cast_slice(vertices);
        let offset = (first * std::mem::size_of::<crate::cluster::Vertex>()) as u64;
        let topology = &self.motion_geometry.0;
        if offset.checked_add(bytes.len() as u64).is_none_or(|end| end > topology.regions[0].1) { return Err("vertex update outside scene".into()); }
        topology.write(gpu,0,offset,bytes);
        self.invalidate_dynamic_shadow();
        if let Some(f) = &self.minimal_forward { f.lock().unwrap().update_vertices(gpu,offset,bytes); }
        Ok(())
    }

    pub fn update_instances(&self, gpu: &Gpu, first: usize, instances: &[crate::scene::GpuInstance]) -> Result<(), String> {
        if self.baked_animations.as_ref().is_some_and(|animation|animation.contains_owner_range(first,instances.len())) {
            return Err("baked actor parts are driven by the shared GPU animation pass".into());
        }
        if self.crowd.as_ref().is_some_and(|c| c.contains_owner_range(first, instances.len())) {
            return Err("crowd instances are posed by the GPU crowd pass".into());
        }
        if self.swarm.as_ref().is_some_and(|s| s.contains_owner_range(first, instances.len())) {
            return Err("swarm instances are posed by the GPU swarm pass".into());
        }
        if self.debris.as_ref().is_some_and(|d| d.contains_owner_range(first, instances.len())) {
            return Err("debris instances are written by the GPU debris pass".into());
        }
        if self.procedural_terrain.as_ref().is_some_and(|t| t.contains_owner_range(first, instances.len())) {
            return Err("procedural terrain instances are written by procedural_terrain::ProceduralTerrain".into());
        }
        self.write_instances(gpu, first, instances)
    }

    /// Patch slot updates from `procedural_terrain::ProceduralTerrain`.
    pub fn write_procedural_instances(&self, gpu: &Gpu, first: usize, instances: &[crate::scene::GpuInstance]) -> Result<(), String> {
        let t = self.procedural_terrain.as_ref().ok_or("this scene reserved no procedural terrain")?;
        if !t.contains_owner_range(first, instances.len()) || !t.contains_owner_range(first + instances.len() - 1, 1) {
            return Err("write outside the procedural terrain pool".into());
        }
        self.write_instances(gpu, first, instances)
    }

    /// Validation readback of one procedural terrain slot.
    pub fn procedural_terrain_debug(&self, gpu: &Gpu, slot: u32) -> Option<(Vec<f32>, Vec<u32>, Vec<f32>)> {
        self.procedural_terrain.as_ref().map(|t| t.debug_slot(gpu, slot, &self.instance_buffer))
    }

    /// Queue patches for the GPU build at the start of the next frame.
    /// The minimum renderer's characters this frame (`Scene::rigid_models`).
    pub fn set_rigid_actors(&self, gpu: &Gpu, actors: &[crate::scene::RigidActor]) {
        if let Some(forward) = &self.minimal_forward { forward.lock().unwrap().set_rigid_actors(gpu, actors); }
    }

    pub(crate) fn queue_procedural_terrain(&self, jobs: Vec<crate::procedural_terrain::Job>, slides: crate::procedural_terrain::Slides) -> Result<(), String> {
        self.procedural_terrain.as_ref().ok_or("this scene reserved no procedural terrain")?.queue(jobs, slides);
        Ok(())
    }
    /// The next frame draws every cached sun map whole. After a cut to another
    /// place the maps hold its ground as coarse as it was seen from the last
    /// one, tens of metres off, and new detail alone marks no tiles
    /// (`shadow_damage.wgsl`): the old ground shaded the new in patches.
    pub(crate) fn redraw_sun_maps(&self) {
        if let Some(damage) = self.shadow_damage.lock().unwrap().as_mut() {
            for slot in 0..crate::shadow_damage::MAX_MAPS { damage.invalidate_slot(slot); }
        }
    }
    /// Ground is queued that a frame must draw before it changes again.
    pub(crate) fn terrain_slides_wait(&self) -> bool { self.procedural_terrain.as_ref().is_some_and(|t| t.slides_wait()) }

    fn write_instances(&self, gpu: &Gpu, first: usize, instances: &[crate::scene::GpuInstance]) -> Result<(), String> {
        self.write_instances_inner(gpu, first, instances, false)
    }

    fn write_instances_inner(&self, gpu: &Gpu, first: usize, instances: &[crate::scene::GpuInstance], proxies: bool) -> Result<(), String> {
        self.write_instances_metadata(gpu,first,instances,proxies,true)
    }
    fn write_instances_metadata(&self,gpu:&Gpu,first:usize,instances:&[crate::scene::GpuInstance],proxies:bool,upload:bool)->Result<(),String> {
        if self.part_wind.as_ref().is_some_and(|parts|parts.contains_owner_range(first,instances.len())) {
            return Err("procedural part owners are driven by shared GPU poses, not CPU instance updates".into());
        }
        if first.checked_add(instances.len()).is_none_or(|end|end>self.instances as usize) { return Err("instance update exceeds uploaded scene".into()); }
        if !proxies && self.voxel_forest.as_ref().is_some_and(|forest|forest.contains_owner_range(first,instances.len())) {
            return Err("voxel test trees are static; rebuild their packed scene before changing transforms".into());
        }
        if self.foliage_world.as_ref().is_some_and(|forest|forest.contains_owner_range(first,instances.len())) {
            // Ordinary moving cars do not invalidate the immutable forest.
            // Changed source plants retain meshes until their provider is rebuilt.
            self.foliage_world_valid.store(false,std::sync::atomic::Ordering::Relaxed);
        }
        if !proxies { self.canopies.lock().unwrap()[0].validate_update(first, instances)?; }
        if let Some(bounds)=&self.direct_bounds {bounds.lock().unwrap().update(first,instances)?;}
        if let Some(forward)=&self.minimal_forward {forward.lock().unwrap().update(first,instances)?;}
        if let Some(portable)=&self.portable {portable.lock().unwrap().update(first,instances);}
        if let Some(hair)=&self.hair {hair.lock().unwrap().update(first,instances);}
        if let Some(cache) = &self.static_sun { cache.lock().unwrap().update_instances(gpu,first,instances)?; }
        if !instances.is_empty() {
            if let Some(swaying) = &self.swaying_casters { swaying.lock().unwrap().update(first,instances); }
            let changed_caster = self.close_caster_changes.as_ref().map(|c| c.lock().unwrap().update(first,instances));
            // Canopy density only changes with foliage. Moving cars and the
            // streamed grass pool must not rebuild the static forest volumes.
            let mut flags = self.instance_flags.lock().unwrap();
            let old = &mut flags[first..first + instances.len()];
            // Coverage changes modify an instance buffer, not a shadowcaster.
            // The close-map mirror also recognises unchanged casters inside a
            // wide slot upload. Other scenes conservatively check both masks.
            let invalidate_sun = !upload || changed_caster.unwrap_or_else(||
                old.iter().zip(instances).any(|(&before,after)| (before & after.flags) & crate::scene::NO_SHADOW == 0));
            if old.iter().zip(instances).any(|(&before, after)|
                (before | after.flags) & crate::scene::FOLIAGE != 0) {
                self.foliage_revision.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            for (before, after) in old.iter_mut().zip(instances) { *before = after.flags; }
            drop(flags);
            self.geometry_diagnostics.update(first,instances);
            if let Some(bounds) = &self.sun_scene_bounds {
                bounds.lock().unwrap().extend_instances(instances);
            }
            if let Some(bounds) = &self.sun_guard_bounds {
                bounds.lock().unwrap().extend_instances(instances);
            }
            if upload {gpu.queue.write_buffer(&self.instance_buffer, (first * std::mem::size_of::<crate::scene::GpuInstance>()) as u64, bytemuck::cast_slice(instances));}
            self.far_sun.update(gpu,first,instances);
            self.foliage_sun_pages.update(gpu,first,instances);
            if let Some(transparency) = &self.transparency { transparency.update_instances(first, instances); }
            if invalidate_sun { self.invalidate_dynamic_shadow(); }
        }
        Ok(())
    }

    fn view_matrices(&self, views: &[ViewRect]) -> Vec<ViewMatrices> {
        let up_axes = self.camera_up_axes.lock().unwrap();
        let projections = self.camera_projections.lock().unwrap();
        views.iter().enumerate().map(|(index, view)| {
            ViewMatrices::for_view(view, up_axes.get(index).copied(), projections.get(index).copied())
        }).collect()
    }

    /// Render a plain minimum-profile scene directly into one full-size colour
    /// attachment per view. External owners (e.g. OpenXR) retain the textures.
    pub fn try_render_eye_targets(&self,gpu:&Gpu,views:&[ViewRect],light:&Lighting,targets:&[&wgpu::Texture])->Result<FrameStats,String> {
        let forward=self.minimal_forward.as_ref().ok_or("direct eye targets require the minimum renderer")?;
        if views.is_empty()||views.len()>8||views.len()!=targets.len()||views.iter().zip(targets).any(|(v,t)|
            v.w==0||v.h==0||(v.w,v.h)!=(t.width(),t.height())||t.depth_or_array_layers()!=1||t.sample_count()!=1||
            !matches!(t.format(),wgpu::TextureFormat::Rgba8Unorm|wgpu::TextureFormat::Rgba8UnormSrgb)||!t.usage().contains(wgpu::TextureUsages::RENDER_ATTACHMENT)) {
            return Err("direct eyes require matching single-layer full-size RGBA8 colour attachments".into());
        }
        let matrices = self.view_matrices(views);
        forward.lock().unwrap().render(gpu,views,&matrices,&self.sprites,&self.fx,light,&self.headlight_state.lock().unwrap(),&[],None,Some(targets))
    }

    pub fn foliage_page_stats(&self)->Option<crate::foliage_pages::cache::Stats>{self.voxel_forest.as_ref().and_then(|v|v.page_stats())}
    fn frame_output(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, out_w: u32, out_h: u32, picks: &[(u32, u32)], readback: Readback) -> Result<(wgpu::Texture, Vec<u8>, FrameStats), String> {
        self.frame_output_into(gpu, views, light, out_w, out_h, picks, readback, None, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn frame_output_into(&self, gpu: &Gpu, views: &[ViewRect], light: &Lighting, out_w: u32, out_h: u32, picks: &[(u32, u32)], readback: Readback, target: Option<&wgpu::Texture>, submitted: Option<FeedbackSubmission<'_>>) -> Result<(wgpu::Texture, Vec<u8>, FrameStats), String> {
        if let Some(stream)=&self.texture_stream { stream.pump(gpu, &self.albedo_array, &self.normal_array, &self.scene_tables, false); }
        if let Some(portable)=&self.portable {
            let output=target.cloned().unwrap_or_else(||Self::output_texture(gpu,out_w,out_h));
            let matrices = self.view_matrices(views);
            let mut enc=gpu.device.create_command_encoder(&Default::default());
            if let Some(terrain)=&self.procedural_terrain {terrain.encode(gpu,&mut enc,None,None);}
            let stats=portable.lock().unwrap().render(gpu,enc,views,&matrices,light,self.sky_horizon,&output);
            if let Some(submission)=submitted {(submission.show)(&output)?;}
            let pixels=if readback==Readback::ImageAndMetrics {gpu.read_rgba8(&output)}else{Vec::new()};
            return Ok((output,pixels,stats));
        }
        if let Some(forward)=&self.minimal_forward {
            if views.len()>8 || views.iter().any(|v|v.w==0||v.h==0||v.x.checked_add(v.w).is_none_or(|n|n>out_w)||v.y.checked_add(v.h).is_none_or(|n|n>out_h)) {
                return Err("minimum renderer requires up to eight nonempty views inside its output".into());
            }
            if target.is_some_and(|t|(t.width(),t.height())!=(out_w,out_h)||t.format()!=wgpu::TextureFormat::Rgba8Unorm||!t.usage().contains(wgpu::TextureUsages::COPY_DST)) {
                return Err("minimum renderer requires Renderer::output_texture".into());
            }
            if !picks.is_empty() {return Err("pixel picking is unavailable in the minimum graphics profile".into());}
            let output=target.cloned().unwrap_or_else(||Self::output_texture(gpu,out_w,out_h));
            let matrices = self.view_matrices(views);
            let mut forward=forward.lock().unwrap();
            // Weighted characters: the same skinning pass, then their posed
            // vertices into the forward renderer's copy of the scene's.
            if let Some(skinning)=&self.skinning {
                let mut enc=gpu.device.create_command_encoder(&Default::default());
                skinning.encode(&mut enc,None);
                let (topology,_,ranges)=&self.motion_geometry;
                forward.copy_skinned(&mut enc,&topology.buffer,topology.regions[0].0,ranges);
                gpu.submit([enc.finish()]);
            }
            if forward.lit() {
                // The HDR bloom's strength, on the 8-bit image (tuned by eye on the Game Room), from
                // the brightness on screen that the HDR threshold comes out at.
                let options=self.debug_options();
                forward.set_sky_sh(self.sky_sh);
                forward.set_glow(if options.bloom_enabled {options.bloom_strength*4.0} else {0.0},crate::forward::glow_threshold(options.bloom_threshold.min(light.bloom_threshold)));
                let spots=if options.headlights_enabled {self.headlight_state.lock().unwrap().clone()} else {Vec::new()};
                let spot_falloff=self.spot_falloff.lock().unwrap().clone();
                // The low tier has no light clusters: it takes the local lights
                // and the clustered ones nearest the cameras, unshadowed, up to
                // the headlights' 32 (the lamps of Spellstorm's levels).
                let mut locals=self.local_light_state.lock().unwrap().clone();
                let clustered=self.clustered.lights.lock().unwrap();
                if locals.len()<crate::headlights::MAX_LOCAL_LIGHTS && !clustered.is_empty() {
                    let gap=|l:&crate::headlights::LocalLight|views.iter().map(|v|v.cam.pos.distance(l.position)-l.range_m).fold(f32::MAX,f32::min);
                    let mut near:Vec<_>=clustered.iter().map(|c|c.light).collect();
                    near.sort_by(|a,b|gap(a).total_cmp(&gap(b)));
                    locals.extend(near.into_iter().take(crate::headlights::MAX_LOCAL_LIGHTS-locals.len()));
                }
                drop(clustered);
                self.headlights.upload(gpu,&spots,&locals,&spot_falloff,*self.spot_softness.lock().unwrap());
            }
            let beams=if forward.lit() {self.volumetric.scattering()} else {Vec::new()};
            let stats=forward.render(gpu,views,&matrices,&self.sprites,&self.fx,light,&self.headlight_state.lock().unwrap(),&beams,Some(&output),None)?;
            if let Some(submission)=submitted {(submission.show)(&output)?;}
            let pixels=if readback==Readback::ImageAndMetrics {gpu.read_rgba8(&output)}else{Vec::new()};
            return Ok((output,pixels,stats));
        }
        // Automatic exposure: tone, bloom and TAA take each view's exposure
        // from the GPU (copied into their uniforms below). Everything else
        // that follows exposure on the CPU (emissive compensation, flare,
        // fx white) uses the views' mean exposure as it reached the CPU.
        let auto_exposure = light.auto_exposure.map(|a| a.sanitized());
        let manual_ev100 = light.ev100;
        self.auto_exposure.set_view_count(views.len());
        let exposure_dt = if auto_exposure.is_some() {
            self.auto_exposure.drain(gpu);
            self.auto_exposure.frame_dt()
        } else {
            self.auto_exposure.clear_mirror();
            0.0
        };
        let auto_light;
        let light: &Lighting = match auto_exposure {
            Some(_) => {
                let evs: Vec<f32> = (0..views.len()).filter_map(|v| self.auto_exposure.mirrored(v).map(|m| m[0])).collect();
                if evs.is_empty() { light } else {
                    auto_light = Lighting { ev100: evs.iter().sum::<f32>() / evs.len() as f32, ..light.clone() };
                    &auto_light
                }
            }
            None => light,
        };
        // KERN_TAA=0: native frames without temporal anti-aliasing, whatever
        // the game asks (renderer-switches.md), to see what each pass looks
        // like on its own.
        let no_taa_light;
        let light: &Lighting = if light.taa > 0.5 && crate::switches::TAA.off() {
            no_taa_light = Lighting { taa: 0.0, ..light.clone() };
            &no_taa_light
        } else { light };
        // Serialize explicit diagnostic readbacks with writes to reused targets.
        // Errors before submission leave no stale frame advertised as current.
        let mut cpu = crate::cpu_spans::Spans::start(self.cpu_spans.as_ref());
        let mut color_diagnostics = self.color_diagnostics.lock().unwrap();
        color_diagnostics.context = None;
        if let (Some(voxels),Some((forest,_)))=(&self.voxel_forest,&self.gpu_forest){voxels.service_pages(gpu,forest)?;}
        let mut shadow_validation=self.async_shadow_validation.as_ref().map(|state|state.lock().unwrap());
        if let Some(state)=shadow_validation.as_mut() {state.drain(gpu)?;}
        let async_pages=readback==Readback::None && shadow_validation.is_some();
        let geometry_diagnostic=self.geometry_diagnostic_config()?;
        let debug_options = self.debug_options();
        self.bloom.set_view_count(views.len());
        self.reflection_mips.set_view_count(views.len());
        self.sssr.set_view_count(views.len());
        let meadow_substrate_settings = self.meadow_substrate_settings.with_debug(debug_options);
        gpu.queue.write_buffer(&self.meadow_substrate_buffer, 0, bytemuck::bytes_of(&meadow_substrate_settings));
        let render_sequence = self.profile_sequence.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let frame_id = self.profile_frame_id.swap(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        let mut profile_context = crate::gpu_profile::Context {
            frame_id: if frame_id == u64::MAX { render_sequence } else { frame_id },
            render_sequence, output_size: [out_w, out_h], views: views.len() as u32, stage: None,
        };
        let tex2d = |label: &str, w: u32, h: u32, format, usage| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let rt = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        let ldr_usage = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING;
        let ldr = match target {
            Some(t) => {
                if (t.width(), t.height()) != (out_w, out_h) || t.format() != wgpu::TextureFormat::Rgba8Unorm || !t.usage().contains(ldr_usage) {
                    return Err("render target must be Rgba8Unorm at the output size with STORAGE_BINDING, COPY_SRC and TEXTURE_BINDING (Renderer::output_texture)".into());
                }
                t.clone()
            }
            None => tex2d("ldr", out_w, out_h, wgpu::TextureFormat::Rgba8Unorm, ldr_usage),
        };
        let ldr_v = self.output_view.lock().unwrap().get(&ldr);
        let (hdr_headroom, hdr_out_v) = self.hdr_target.lock().unwrap().prepare(gpu, out_w, out_h);
        let mut up = self.upscaling.lock().unwrap();
        let dlss_on = up.mode != crate::upscale::UpscaleMode::Native;
        let blur=self.motion_blur.lock().unwrap();
        let dof=self.depth_of_field.lock().unwrap();
        // TAA reprojects with these per-pixel vectors too: wind-blown trees
        // otherwise lose their history every frame and shimmer.
        if (blur.is_some() || (light.taa > 0.5 && !dlss_on)) && up.motion.is_none() {
            up.motion=Some(self.motion_renderer(gpu)?);
            // Voxel trees write their motion layer from here on (as for DLSS).
            // Where the device's binding limits allow its temporal pipelines;
            // otherwise voxel pixels reproject with the surface behind them.
            if let Some(forest)=&self.voxel_forest {
                if let Err(e)=forest.prepare_temporal(gpu) {eprintln!("voxel motion layer off: {e}");}
                forest.reset_targets();
            }
        }

        if self.meadow_brick_fixture.is_some() && (dlss_on || light.taa > 0.5) {
            return Err("meadow brick fixture supports native spatial frames only".into());
        }
        let motion_on = up.motion.is_some();
        let mode = up.mode;
        let view_layout: Vec<_> = views.iter().map(|v| (v.x, v.y, v.w, v.h)).collect();
        // Views that stay where they were keep their history when one is added
        // or leaves behind them (a camera feed that comes and goes).
        let kept = kept_views(&up.layout, &view_layout);
        if up.layout != view_layout {
            if let Some(motion) = &up.motion { motion.keep(kept); }
            if let Some(portable) = &mut up.portable { portable.keep(kept); }
        }
        let mut upscale_views = Vec::with_capacity(views.len());
        // Integrate subpixel coverage by shifting sample positions. The opacity
        // defining a cutout's contour stays fixed, even on a magnified leaf.
        let frame = self.frame.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let taa_on = light.taa > 0.5 && !dlss_on;
        // Native frames without TAA keep last frame's lit image for traced
        // reflections instead of TAA's history (the portable upscaler and
        // DLSS keep no such history yet: reflections stay off there).
        let plain_history = !taa_on && !dlss_on;
        let (jx, jy) = if let Some([x, y]) = *self.debug_jitter.lock().unwrap() { (x, y) }
            else if dlss_on { halton(frame % 32 + 1) } else if taa_on { halton(frame % 16 + 1) } else { (0.0, 0.0) };
        let mut capture = std::mem::take(&mut self.temporal_capture.lock().unwrap().0)
            .then(|| crate::temporal_capture::Capture { jitter: [jx, jy], ..Default::default() });
        let cut = light.alpha_cut;

        // Anchor lighting to physical receivers. A look direction changes the
        // visible pixels, never the sun/occlusion field at a fixed world point.
        // The old policy remains an explicit diagnostic A/B only.
        let focus = resolve_lighting_focus(views,&self.lighting_focus.lock().unwrap())?;
        let ahead = |c: &Camera| {
            let f = (c.target-c.pos).normalize_or(Vec3::NEG_Z);
            c.pos + Vec3::new(f.x,0.0,f.z).normalize_or_zero()*54.0
        };
        let mut anchors:Vec<_>=if self.legacy_light_lookahead {
            views.iter().map(|v|ahead(&v.cam)).collect()
        } else {focus.clone()};
        let diagnostic_sun=self.diagnostic_sun_focus.lock().unwrap().clone();
        if !diagnostic_sun.is_empty() {anchors=resolve_lighting_focus(views,&diagnostic_sun)?;}
        // What the shared map stands round: the views, or the game's fixed area.
        let sun_area=if self.sun_clipmap || !diagnostic_sun.is_empty() {None} else {*self.sun_area.lock().unwrap()};
        let shared_anchors=sun_area.map_or_else(||anchors.clone(),|(at,_)|vec![at;anchors.len()]);
        let centre = shared_anchors.iter().copied().sum::<Vec3>() / views.len().max(1) as f32;
        let spread = shared_anchors.iter().map(|p|p.distance(centre)).fold(0.0f32,f32::max);
        let mut previous_extent = self.shadow_extent.lock().unwrap();
        // Metres the shared sun map covers around the focus (KERN_SHADOW_REACH
        // overrides). Past it the coarse distant visibility takes over, whose
        // dark crown-sphere blobs read as a seam against sharp tree shadows:
        // at 90 m that seam ran through the view from 140 m up (terrain_fly
        // playtest); 180 m costs no measurable time at 1440p.
        // Phones and tablets: 64 m of shared sun map unless the game sets
        // its own reach (the near map covers the closest 24 m sharply). At
        // 180 m Warp Theft Auto's sun map was 1.5-2.5 M triangles by day.
        let set_reach={let r=*self.shadow_reach.lock().unwrap(); if r>0.0 {r} else if cfg!(target_os="android") {64.0} else {0.0}};
        let reach = crate::switches::SHADOW_REACH.parse::<f32>().unwrap_or(match sun_area {
            Some((_,radius)) => radius/SUN_AREA_FADE,
            None => if set_reach>0.0 {set_reach} else {180.0},
        });
        // A guarded map covers what the plain one covers in full (0.75 of its
        // reach round the cameras) wherever they stand within the guard.
        let full_reach = reach*crate::static_sun::FULL_COVERAGE_NDC;
        let required_extent = if self.sun_cache_guard_m>0.0 {
            reach+(spread+self.sun_cache_guard_m)/crate::static_sun::FULL_COVERAGE_NDC+0.5
        } else {reach+spread};
        let explicit = crate::switches::SHADOW_REACH.parse::<f32>().is_some() || set_reach>0.0 || sun_area.is_some();
        // A fixed area has one size: no larger map kept from before it was set.
        if sun_area.is_some() {*previous_extent=0.0;}
        let extent = if explicit {crate::stability::stable_shadow_extent_set(required_extent, *previous_extent)}
            else {crate::stability::stable_shadow_extent(required_extent, *previous_extent)};
        *previous_extent = extent;
        drop(previous_extent);
        // The guard's extra ground makes the texels larger, not the casters
        // coarser: their detail stays that of the map without a guard.
        let guard_share = self.sun_cache_guard_m/crate::static_sun::FULL_COVERAGE_NDC/extent;
        let shadow_lod = light.lod_pixels*2.0*(1.0-guard_share);
        let texel = 2.0 * extent / SHADOW_SIZE as f32;
        // One conservative Z range for every sun map, including animated
        // caster bounds. XY coverage/snapping/LOD remain exactly independent.
        let sun_depth = self.sun_scene_bounds.as_ref().map(|bounds| bounds.lock().unwrap().depth_range(light.sun_dir, &[&anchors[..],&shared_anchors].concat()));
        let sun_projection = |focus, half_width, resolution| match sun_depth {
            Some(range) => crate::stability::stable_shadow_depth(focus, light.sun_dir, half_width, resolution, range),
            None => crate::stability::stable_shadow(focus, light.sun_dir, half_width, resolution),
        };
        let sun_eye = |focus:Vec3| match sun_depth {
            Some(range) => crate::stability::shadow_eye(focus, light.sun_dir, range),
            None => focus + light.sun_dir * 400.0,
        };
        // This switch is independent of the split cache so its cost can be
        // measured with IDENTICAL guarded projections in both A/B variants.
        // Per-view near maps below keep their original projection and Z range.
        let guard_depth=self.sun_guard_bounds.as_ref().map(|b|b.lock().unwrap().depth_range(light.sun_dir,&[&anchors[..],&shared_anchors].concat()));
        // The next still map (static_sun.rs Ahead): in use as soon as it is
        // whole, if it still is the map this frame would draw round it.
        let still_vp=|anchor:Vec3|guard_depth.map(|range|crate::stability::stable_shadow_depth(anchor,light.sun_dir,extent,SHADOW_SIZE,range));
        let still_key=|vp|crate::static_sun::SunRasterKey::new(vp,light.alpha_cut,shadow_lod,self.shader_generation).ok();
        let still_cameras:Vec<Vec3>=views.iter().map(|v|v.cam.pos).collect();
        let still_freeze=self.wind_freeze.lock().unwrap().filter(|_|still_cameras.len()<=crate::wind::MAX_FREEZE_CAMERAS).map(|f|f.frozen_beyond);
        let mut still_adopted=false;
        if let Some(split)=self.static_sun.as_ref().filter(|_|guard_depth.is_some()) {
            let mut split=split.lock().unwrap();
            if let Some((ahead,..))=split.ahead() {
                let pinned=match (&ahead.pin,still_freeze) {
                    (Some((radius,at)),Some(freeze))=>*radius==freeze && pin_slack(at,&still_cameras,self.sun_cache_guard_m)>=0.0,
                    (None,None)=>true,
                    _=>false,
                };
                if !pinned || still_vp(ahead.anchor).and_then(still_key)!=Some(ahead.key) {split.drop_ahead();}
            }
            if let Some(ahead)=split.adopt_ahead() {
                self.sun_cache_anchor.lock().unwrap().adopt(ahead.anchor,light.sun_dir,extent);
                if ahead.pin.is_some() {*self.wind_freeze_pin.lock().unwrap()=ahead.pin;}
                still_adopted=true;
            }
        }
        let (shared_centre,guard_recentered)=if self.sun_cache_guard_m>0.0 {
            let (anchor,recentred)=self.sun_cache_anchor.lock().unwrap().update(&shared_anchors,light.sun_dir,extent,full_reach,SHADOW_SIZE)?;
            (anchor,recentred || still_adopted)
        } else {(centre,false)};
        let svp=still_vp(shared_centre).unwrap_or_else(||sun_projection(centre,extent,SHADOW_SIZE));
        // Phones and tablets redraw the shared map every other frame
        // (KERN_SHARED_SUN_EVERY=N): between redraws the last map and its
        // projection stay, so they still agree. Moving people are not in it
        // (sun_skinned_metres); a car's far shadow lags a frame. Warp Theft
        // Auto by day on a Tab S9+: shared raster 15-29 ms (10 Dec 2026).
        let held_sun = match shared_sun_every() {
            n if n > 1 && frame % n != 0 => self.shadow_cache.lock().unwrap().as_ref()
                .filter(|c| c.content.drawn && c.content.alpha_cut.to_bits() == light.alpha_cut.to_bits()
                    && c.content.lod_pixels.to_bits() == shadow_lod.to_bits())
                .map(|c| c.content.view_proj),
            _ => None,
        };
        let svp = held_sun.unwrap_or(svp);
        let shared_eye=guard_depth.map_or_else(||sun_eye(centre),|range|crate::stability::shadow_eye(shared_centre,light.sun_dir,range));
        *self.terrain_shadow_sun.lock().unwrap() = light.terrain_shadow_sun();
        let sun_needed = (!self.simple_lighting || self.compact_shade_scene.is_some()) && sun_visibility_required(self.zero_sun_fast_path, light.sun_lux, light.debug);
        let near_enabled = light.near_shadows > 0.5 && light.shadow_strength > 0.0 && light.sun_lux > 0.0;
        // The clipmap replaces the shared map this frame (near maps on, every
        // level of every view has a damage slot).
        let clipmap_frame = self.sun_clipmap && sun_needed && near_enabled
            && clipmap_slot(views.len().max(1) - 1, self.near_levels() - 1) < crate::shadow_damage::MAX_MAPS;
        // People up close need sun texels far finer than the ladder's first,
        // with or without the clipmap (the separate maps' levels: 3, 12, 24, 48 m).
        let clipmap_close = self.shade_features.skin_hair && !crate::switches::SUN_CLOSE.off();
        let close_ahead = clipmap_close && self.lighting_focus.lock().unwrap().is_empty() && diagnostic_sun.is_empty() && !self.legacy_light_lookahead;
        // Views with one receiver (a headset's two eyes, a picture in picture)
        // need one set of sun maps: the first of them draws it, the others read it.
        let sun_owner = sun_map_owners(&focus, clipmap_frame && !close_ahead && diagnostic_sun.is_empty()
            && !self.legacy_light_lookahead && !self.receiver_demand.enabled());
        // Level k of view v covers clipmap_extent(k, bases[v], clipmap_close).
        let clipmap_bases: Vec<usize> = {
            let mut kept = self.clipmap_bases.lock().unwrap();
            let bases: Vec<usize> = (0..views.len()).map(|v| {
                let vi = sun_owner[v];
                let view = &views[vi];
                if !clipmap_frame || !diagnostic_sun.is_empty() || self.legacy_light_lookahead {return 0;}
                clipmap_base(view.cam.pos.y - focus[vi].y, kept.get(vi).copied())
            }).collect();
            *kept = bases.clone();
            bases
        };
        // Snapshot the same lamps used by the shadow passes below. Animation
        // scheduling must see all consumers before any source transforms move.
        let headlights = if debug_options.headlights_enabled {
            self.headlight_state.lock().unwrap().clone()
        } else { Vec::new() };
        let matrices = self.view_matrices(views);
        let mut part_animation_views=Vec::new();
        if (self.part_wind_lod && self.part_wind.is_some()) || self.gpu_forest.is_some() {
            use crate::part_wind::AnimationView;
            for (vi,view) in views.iter().enumerate() {
                let (w,h)=up.render_size((view.w,view.h))?;
                let camera = &matrices[vi];
                part_animation_views.push(AnimationView {
                    view_projection: camera.jittered_projection(jx, jy, w, h) * camera.view,
                    // Preserve the error budget in final output pixels when
                    // the color pass shades at a lower internal resolution.
                    viewport:[view.w,view.h],
                });
            }
            if sun_needed && !clipmap_frame {part_animation_views.push(AnimationView {view_projection:svp,viewport:[SHADOW_SIZE;2]});}
            if light.near_shadows>0.5 && light.shadow_strength>0.0 && light.sun_lux>0.0 {
                for (vi,view) in views.iter().enumerate().filter(|(vi,_)|sun_owner[*vi]==*vi) {
                    let center=if !diagnostic_sun.is_empty(){anchors[vi]}
                        else if self.legacy_light_lookahead{view.cam.target}else{focus[vi]};
                    // Every clipmap level is a shadow consumer: its casters
                    // need the same wind poses and LOD cut as level 0.
                    for k in 0..self.near_levels() {
                        let level_grid = clipmap_level_grid(clipmap_frame, k);
                        part_animation_views.push(AnimationView {
                            view_projection:{let e=clipmap_extent(k, clipmap_bases[vi], clipmap_close);sun_projection(close_level_centre(center,&view.cam,e,close_ahead),e,level_grid)},
                            viewport:[NEAR_SHADOW_SIZE;2],
                        });
                    }
                }
            }
            for lamp in &headlights {part_animation_views.push(AnimationView {
                view_projection:lamp.shadow_matrix(),viewport:[crate::headlights::SHADOW_SIZE;2],
            });}
            // Far/static foliage maps own immutable copies of their instance
            // buffers and do not consume the animated PartWind transforms.
            // Nor does the shared map with voxel casting (see set_wind): the
            // views change every frame (TAA jitter), which redrew it each frame.
            if self.part_wind.as_ref().map(|p|p.animation_views_changed(&part_animation_views)).transpose()?.unwrap_or(false)
                && !self.voxel_forest.as_ref().is_some_and(|f|f.casts_sun()) {
                self.invalidate_dynamic_shadow();
            }
        }
        let page_views:Vec<_>=views.iter().map(|view|crate::foliage_sun_pages::ReceiverView {
            camera:view.cam,aspect:view.w as f32/view.h as f32,
        }).collect();
        let page_lod=light.lod_pixels.min(self.foliage_sun_pages.lod_pixels);
        // A saturated validation queue defers new pages. Never drop their
        // overflow checks or drain the GPU to make room during gameplay.
        let page_update_budget=if async_pages && !shadow_validation.as_ref().unwrap().available(){0}else{8};
        let page_prepare_started=web_time::Instant::now();
        let page_plan=if sun_needed {
            self.foliage_sun_pages.prepare(gpu,light.sun_dir,light.alpha_cut,page_lod,&page_views,page_update_budget)?
        } else { crate::foliage_sun_pages::Plan::disabled() };
        let page_prepare_cpu_ms=if sun_needed {page_prepare_started.elapsed().as_secs_f64()*1000.} else {0.};
        let mut page_targets=self.foliage_page_targets.lock().unwrap();
        for (index,page) in page_plan.updates.iter().enumerate() {
            let capacity=page.capacity.max(1);
            assert!(capacity<=MAX_VISIBLE,"foliage page exceeds bounded cluster capacity");
            if page_targets.len()<=index {
                page_targets.push((capacity,self.view_targets_capacity(gpu,"foliage sun page",capacity,RasterPass::Sun,false)));
            } else if page_targets[index].0<capacity {
                page_targets[index]=(capacity,self.view_targets_capacity(gpu,"foliage sun page",capacity,RasterPass::Sun,false));
            }
            let size=crate::foliage_sun_pages::SIZE as f32;
            let vu=view_uniform(page.vp,page.eye,size/(2.0*page.extent),
                [page_lod,1.0,1.0,capacity as f32],[size;4],light.alpha_cut);
            gpu.queue.write_buffer(&page_targets[index].1.uniform,0,bytemuck::bytes_of(&vu));
        }
        // A generated level bake must not change as adaptive camera quality changes.
        let far_lod=if self.far_sun.stage {self.far_sun.lod_pixels}else{crate::far_sun::effective_lod(self.far_sun.lod_pixels,light.lod_pixels)};
        // Anchored far map: every caster within its reach, the land included
        // (up to 600 m above or below the focus), on the sun axis.
        let far_range=|focus:Vec3,reach:f32| {
            let corners=(0..8).map(|k|focus+Vec3::new(if k&1==0{-reach}else{reach},if k&2==0{-600.}else{600.},if k&4==0{-reach}else{reach})).collect::<Vec<_>>();
            self.sun_scene_bounds.as_ref().map_or_else(||{
                let (_,_,z)=crate::stability::sun_basis(light.sun_dir);
                let d=corners.iter().map(|p|z.dot(*p));[d.clone().fold(f32::INFINITY,f32::min),d.fold(f32::NEG_INFINITY,f32::max)]
            },|b|b.lock().unwrap().depth_range(light.sun_dir,&corners))
        };
        let far_projection=if sun_needed {self.far_sun.prepare(gpu,light.sun_dir,light.alpha_cut,far_lod,centre,far_range)} else {None};
        let far_updated=far_projection.is_some_and(|(_,updated)|updated);
        let mut far_targets=self.far_sun_targets.lock().unwrap();
        if let Some((projection,true))=far_projection {
            let target=far_targets.get_or_insert_with(||self.view_targets_capacity(gpu,"far static sun",self.far_sun.capacity,RasterPass::Sun,false));
            let size=self.far_sun.size as f32;
            let mut vu=view_uniform(projection.vp,projection.eye,size/(2.*projection.extent),
                [far_lod,1.,1.,self.far_sun.capacity as f32],[size;4],light.alpha_cut);
            configure_sun_terrain_error(&mut vu,self.sun_terrain_error);
            vu.fog_cull[3]=if self.sun_surface_source{1.}else{0.};
            gpu.queue.write_buffer(&target.uniform,0,bytemuck::bytes_of(&vu));
        }
        // Legacy split maps still redraw moving casters. The normal GPU forest
        // tracks per-tile source/voxel changes after shared materialization.
        if self.gpu_forest.is_some() && self.static_sun.is_some() {self.invalidate_dynamic_shadow();}
        let mut static_sun = self.static_sun.as_ref().map(|s| s.lock().unwrap());
        // Wind freeze: one view-independent radius for every pass (wind.wgsl).
        // More than four views would exceed the freeze uniform: keep wind.
        let cameras: Vec<Vec3> = views.iter().map(|v| v.cam.pos).collect();
        let wind_freeze = self.wind_freeze.lock().unwrap().filter(|_| cameras.len() <= crate::wind::MAX_FREEZE_CAMERAS);
        if self.wind.set_freeze(gpu, wind_freeze, &cameras) {
            self.invalidate_dynamic_shadow();
        }
        let mut wind_freeze_repinned = false;
        if let (Some(freeze), Some(cache)) = (wind_freeze, static_sun.as_mut()) {
            // Trees >= frozen_beyond + guard from the pinned cameras stay at
            // rest while no camera has moved more than guard: re-pin first.
            if self.sun_cache_guard_m > 0.0 {
                let guard = self.sun_cache_guard_m;
                let mut pin = self.wind_freeze_pin.lock().unwrap();
                let stale = pin.as_ref().is_none_or(|(radius,p)| *radius != freeze.frozen_beyond || p.len() != cameras.len()
                    || p.iter().zip(&cameras).any(|(a, b)| glam::Vec2::new(a.x - b.x, a.z - b.z).length() > guard));
                if stale {
                    cache.pin_frozen_trees(gpu, &cameras, freeze.frozen_beyond + guard);
                    *pin = Some((freeze.frozen_beyond, cameras.clone()));
                    wind_freeze_repinned = true;
                }
            }
        } else if let Some(cache) = static_sun.as_mut() {
            // More than four views disables the GPU freeze field. Previously
            // pinned trees must resume dynamic shadows as well.
            let mut pin = self.wind_freeze_pin.lock().unwrap();
            if pin.take().is_some() {
                cache.pin_frozen_trees(gpu, &[], 0.0);
                wind_freeze_repinned = true;
            }
        }
        let mut static_targets = self.static_sun_targets.lock().unwrap();
        let mut cache = self.shadow_cache.lock().unwrap();
        let static_plan = if sun_needed {
            static_sun.as_ref().map(|s| crate::static_sun::SunRasterKey::new(svp,light.alpha_cut,shadow_lod,self.shader_generation)
                .map(|key| s.prepare(key))).transpose()?
        } else { None };
        // Demand changes with cameras even when the light and all casters stay
        // fixed. Old partial depth never certifies newly requested tiles.
        let reuse = sun_needed && !self.receiver_demand.enabled() && self.swarm.is_none()
            && cache.as_ref().is_some_and(|c| c.content.reusable(svp, light.alpha_cut, shadow_lod));
        let tile_cache_enabled=(self.gpu_forest.is_some() || self.sun_clipmap) && static_sun.is_none();
        // A crowd's instances cast no shadow (`Crowd::reserve`): they keep the
        // sun's maps, though the GPU moves them.
        let damage_force=cache.as_ref().is_none_or(|c|!c.content.valid || c.content.alpha_cut.to_bits()!=light.alpha_cut.to_bits() || c.content.lod_pixels.to_bits()!=shadow_lod.to_bits()) || !self.reuse_sun_texture
            || self.receiver_demand.enabled() || self.hair.is_some() || self.swarm.is_some();
        let draw_main_sun = sun_needed && !clipmap_frame && held_sun.is_none() && (tile_cache_enabled || !reuse || static_plan.is_some_and(|p|p.redraw_static));
        let draw_static_sun = draw_main_sun && static_plan.is_some_and(|p|p.redraw_static);
        // Draw a strip of the next still map, or start it when a camera nears
        // the edge of the guard. A whole redraw this frame replaces it.
        let mut still_strip=None;
        if let Some(split)=static_sun.as_mut().filter(|_|guard_depth.is_some()) {
            let moved=split.moved(&cameras);
            if draw_static_sun || !sun_needed || clipmap_frame || held_sun.is_some() {split.drop_ahead();}
            else if split.ahead().is_none() && still_sun_strips()>1 {
                let strips=still_sun_strips();
                let guard=self.sun_cache_guard_m;
                let lead=crate::static_sun::ahead_metres(moved,strips,guard);
                let map=self.sun_cache_anchor.lock().unwrap().slack(&shared_anchors,light.sun_dir,extent,full_reach).unwrap_or(f32::INFINITY);
                let trees=self.wind_freeze_pin.lock().unwrap().as_ref().map_or(f32::INFINITY,|(_,at)|pin_slack(at,&cameras,guard));
                if map.min(trees)<lead {
                    if let Some(key)=still_vp(centre).and_then(still_key) {
                        split.begin_ahead(gpu,key,centre,still_freeze.map(|radius|(radius,cameras.clone())),guard,strips);
                    }
                }
            }
            if let Some((ahead,depth,owners))=split.ahead() {
                if let Some((strip,strips))=ahead.next_strip() {
                    still_strip=Some((ahead.anchor,ahead.static_casters(),strip,strips,depth.create_view(&Default::default()),owners.clone()));
                }
            }
        }
        let static_counts = static_sun.as_ref().map_or(Default::default(),|s|s.counts());
        let mut split_stats = FrameStats {
            cluster_buckets:self.cluster_buckets,early_grass_cull:self.early_grass_cull,
            instance_broadphase:self.compact_cull.is_some()&&!self.occlusion.enabled&&!self.instance_groups.enabled,
            instance_groups:self.instance_groups.enabled,sun_instance_groups:self.instance_groups.sun_enabled,cluster_traversal:self.cluster_traversal.enabled,
            headlight_instance_groups:self.instance_groups.headlight_enabled,
            occlusion:self.occlusion.enabled,
            static_sun_cache: static_sun.is_some(), static_sun_redrawn: draw_static_sun,
            static_sun_reused: sun_needed && static_plan.is_some_and(|p|!p.redraw_static),
            static_sun_seed_bytes: if static_sun.is_some() && draw_main_sun {u64::from(SHADOW_SIZE).pow(2)*4}else{0},
            static_sun_gpu_bytes: static_sun.as_ref().map_or(0,|s|s.gpu_bytes()),
            static_sun_casters: static_counts.static_casters, dynamic_sun_casters: static_counts.dynamic_casters,
            sun_cache_guard_m:self.sun_cache_guard_m, sun_cache_guard_recentered:guard_recentered,
            wind_freeze_m: wind_freeze.map_or(0.0, |f| f.frozen_beyond), wind_freeze_repinned,
            shared_sun_extent_m:extent, shared_sun_texel_m:texel,
            ..Default::default()
        };
        if cache.is_none() || (draw_main_sun && !self.reuse_sun_texture) {
            let usage = if static_sun.is_some() {rt|wgpu::TextureUsages::COPY_DST}else{rt};
            *cache = Some(ShadowCache { content: ShadowContent::pending(svp, light.alpha_cut, shadow_lod), tex: tex2d("shadow", SHADOW_SIZE, SHADOW_SIZE, wgpu::TextureFormat::Depth32Float, usage), clusters: 0, triangles: 0, submitted_vertices: 0 });
        }
        if draw_main_sun {
            cache.as_mut().unwrap().content = ShadowContent::pending(svp, light.alpha_cut, shadow_lod);
        } else if !sun_needed {
            // Dawn must redraw, including after a dark frame with no instance
            // uploads and a sun direction numerically equal to the old one.
            cache.as_mut().unwrap().content.invalidate();
        }
        let shadow_v = self.shadow_view.lock().unwrap().get(&cache.as_ref().unwrap().tex);
        let shadow_t = self.view_targets(gpu, "sun view", 0);
        let mut shadow_uniform=view_uniform(svp, shared_eye, SHADOW_SIZE as f32 / (2.0 * extent),
            [shadow_lod, 1.0, 1.0, MAX_VISIBLE as f32], [SHADOW_SIZE as f32; 4], light.alpha_cut);
        configure_sun_terrain_error(&mut shadow_uniform,self.sun_terrain_error);
        // Lighting::shadow_distance_lod / KERN_SHADOW_DISTANCE_LOD=F (off by default): a caster's LOD error
        // may grow to F x what one screen pixel of the nearest camera spans
        // at its distance, in shadow texels. Far trees cast coarser shadows
        // nobody can resolve. The map then depends on the cameras, so not
        // with the static sun cache.
        if let Some(factor) = shadow_distance_lod(light.shadow_distance_lod).filter(|_| static_sun.is_none()) {
            for (k, v) in views.iter().take(4).enumerate() {
                let angle = 2.0 * (v.cam.fov_y * 0.5).tan() / v.h.max(1) as f32;
                shadow_uniform.lod_cams[k] = [v.cam.pos.x, v.cam.pos.y, v.cam.pos.z, angle];
            }
            shadow_uniform.lod = [views.len().min(4) as f32, factor * SHADOW_SIZE as f32 / (2.0 * extent), 0.0, 0.0];
        }
        // Skinned bodies cast into the shared map only near a camera
        // (KERN_SUN_SKINNED_M, default 0.5 m on Android, off elsewhere; the
        // static sun cache needs camera-independent depth, so not with it).
        if let Some(metres) = sun_skinned_metres().filter(|_| static_sun.is_none()) {
            for (k, v) in views.iter().take(4).enumerate() {
                let angle = shadow_uniform.lod_cams[k][3];
                shadow_uniform.lod_cams[k] = [v.cam.pos.x, v.cam.pos.y, v.cam.pos.z, angle];
            }
            shadow_uniform.lod[2] = metres;
            shadow_uniform.lod[3] = views.len().min(4) as f32;
        }
        if shadow_uniform.lod[2] == 0.0 { shadow_uniform.lod[3] = light.small_caster_texels; }
        shadow_uniform.fog_cull[3]=if self.sun_surface_source{1.0}else{0.0};
        // Positive extra.z is the camera material mip-gradient scale.
        // Reserve negative values for sun demand without changing alpha mips.
        if self.receiver_demand.enabled() {shadow_uniform.extra[2]=-1.0;}
        if draw_main_sun { gpu.queue.write_buffer(&shadow_t.uniform, 0, bytemuck::bytes_of(&shadow_uniform)); }
        // Rasterized voxels cast the replaced branch groups in the shared sun
        // map; their source stops casting there (cull.wgsl, selection w 2).
        if draw_main_sun && self.voxel_forest.as_ref().is_some_and(|f|f.casts_sun()) {
            gpu.queue.write_buffer(&shadow_t.foliage_selection,0,bytemuck::cast_slice(&crate::voxel_forest::VoxelRenderer::sun_selection()));
        }
        if draw_static_sun {
            let target = static_targets.get_or_insert_with(||self.view_targets_capacity(gpu,"static shared sun",self.shadow_capacity,RasterPass::Sun,false));
            gpu.queue.write_buffer(&target.uniform,0,bytemuck::bytes_of(&shadow_uniform));
        }
        if let Some((anchor,_,strip,strips,..))=&still_strip {
            let (vp,range)=(still_vp(*anchor).unwrap(),guard_depth.unwrap());
            let mut uniform=view_uniform(vp,crate::stability::shadow_eye(*anchor,light.sun_dir,range),SHADOW_SIZE as f32/(2.0*extent),
                [shadow_lod,1.0,1.0,MAX_VISIBLE as f32],[SHADOW_SIZE as f32;4],light.alpha_cut);
            configure_sun_terrain_error(&mut uniform,self.sun_terrain_error);
            uniform.fog_cull[3]=shadow_uniform.fog_cull[3];
            uniform.extra=shadow_uniform.extra;
            uniform.planes[..2].copy_from_slice(&crate::static_sun::strip_planes(vp,*strip,*strips));
            let target=static_targets.get_or_insert_with(||self.view_targets_capacity(gpu,"static shared sun",self.shadow_capacity,RasterPass::Sun,false));
            gpu.queue.write_buffer(&target.uniform,0,bytemuck::bytes_of(&uniform));
        }
        if let Some(target)=static_targets.as_ref() {
            split_stats.static_sun_gpu_bytes += [&target.uniform,&target.foliage_selection,&target.visible,
                &target.counter,&target.spatial_owners].iter().map(|b|b.size()).sum::<u64>()
                +target.instance_dispatch.as_ref().map_or(0,|b|b.size());
        }
        let mut sh = self.sky_sh;
        sh.iter_mut().for_each(|c| c[3] = 0.0);
        // The SH's spare w carries snow cover (shade.wgsl material weathering).
        sh[0][3] = light.snow.clamp(0.0, 1.0);
        // Only opted-in skies use texture alpha to hide stars and the sun.
        sh[1][3] = if self.sky_backdrop { 1.0 } else { 0.0 };
        // The ground colour in the sky's lower half (shade.wgsl land_shade).
        let ground = self.sky_volume.ground_albedo();
        for k in 0..3 { sh[2 + k][3] = ground[k]; }
        let sky_volume = light.sky_volume.and_then(|s| s.validated().ok());
        let aerial_on = sky_volume.is_some_and(|s| s.aerial);
        let cloud_uniforms = sky_volume.map_or(([0.0; 4], [0.0; 4]), |s| s.shade_uniforms(light.time));
        let lu = LightUniform {
            sun_dir: [light.sun_dir.x, light.sun_dir.y, light.sun_dir.z, light.sun_lux],
            sun_color: [light.sun_color.x, light.sun_color.y, light.sun_color.z, light.shadow_strength],
            shadow_view_proj: svp.to_cols_array_2d(),
            sky: [self.sky_scale, self.sky_rotation, light.debug, texel],
            fog_color: [self.sky_horizon.x, self.sky_horizon.y, self.sky_horizon.z, light.fog_start],
            // Aerial perspective (sky_volume) replaces the distance fog: the
            // physical fog path with zero extinction returns surfaces unchanged.
            fog: if aerial_on { [light.fog_end, 0.0, light.fog_height_m.max(1.0), light.wetness.clamp(0.0, 1.0)] }
                else { [light.fog_end, light.fog_density, light.fog_height_m, light.wetness.clamp(0.0, 1.0)] },
            fog_scattering: [light.fog_scattering_albedo.x, light.fog_scattering_albedo.y,
                light.fog_scattering_albedo.z, light.fog_phase_g],
            sh,
            near_shadow_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            near_shadow: [2.0 * NEAR_SHADOW_EXTENT / NEAR_SHADOW_SIZE as f32, if self.sun_clipmap && self.gpu_forest.is_none() {PLAIN_LEVEL_FULL} else {0.45}, 0.0, if self.raster_sun_depth.is_some() {1.0} else {0.0}],
            night_stars: [light.night_stars[0], light.night_stars[1],
                if self.zero_sun_fast_path {1.0} else {0.0}, light.night_stars[3]],
            anim: [light.time, light.emissive_scale(), 1.2 * 2f32.powf(light.ev100), if light.sun_disc {light.sun_radius} else {0.0}],
            fog_sampling: [((frame % 16) * 7 % 16) as f32 / 16.0, if taa_on { 1.0 } else if dlss_on { -1.0 } else { 0.0 }, light.indirect_fill_lux.max(0.0), if light.water { 1.0 } else { 0.0 }],
            near_levels_view_proj: [Mat4::IDENTITY.to_cols_array_2d(); NEAR_LEVELS_MAX - 1],
            near_levels: [0.0, 0.0, 0.0, if sun_area.is_some() {SUN_AREA_FADE} else {SHARED_SUN_FADE}],
            clouds: cloud_uniforms.0,
            cloud_motion: cloud_uniforms.1,
        };
        let exposure = 1.0 / (1.2 * 2f32.powf(light.ev100));

        // Each camera retains its own coverage/resolution. A second player
        // moving away must not change this player's forest illumination.
        let revision = self.foliage_revision.load(std::sync::atomic::Ordering::Relaxed);
        cpu.mark("setup");
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        if self.foliage_sun_pages.enabled {
            self.scene_tables.copy_in(&mut enc, &self.foliage_sun_pages.metadata, self.scene_tables.sun);
        }
        // wgpu30 requires native API commands on a separate encoder. All
        // tracked and native segments still submit once, in queue order;
        // each view records into its own part, finished in parallel.
        let mut segments = crate::segments::Segments::default();
        let mut ts = 0u32;
        let mut names = Vec::new();
        let mut timing_views = Vec::with_capacity(views.len());
        let mut timing_envelopes = Vec::with_capacity(views.len());
        // Compute once for the shared scene, before all camera and shadow
        // passes. The same frozen state still updates recycled grass slots.
        let wind_time = self.query.as_ref().map(|(qs, _, _)| (qs, ts));
        if self.wind.encode(&mut enc, wind_time) && wind_time.is_some() {
            timestamp_pair(&mut ts);
            names.push("plant wind");
        }
        if let Some(parts) = &self.part_wind {
            let times = self.query.as_ref().map(|(qs, _, _)| (qs, ts));
            let encoded=if self.part_wind_lod {parts.encode_with_views(gpu,&mut enc,&part_animation_views,times)?}
                else {parts.encode(gpu,&mut enc,times)};
            if encoded && times.is_some() {
                timestamp_pair(&mut ts);
                names.push("vegetation branch poses");
            }
        }
        if let Some(animation) = &self.baked_animations {
            let times = self.query.as_ref().map(|(qs, _, _)| (qs, timestamp_pair(&mut ts)));
            animation.encode(gpu, &mut enc, times);
            if times.is_some() { names.push("baked crowd animation"); }
        }
        if let Some(swarm) = &self.swarm {
            let times = self.query.as_ref().map(|(qs, _, _)| (qs, timestamp_pair(&mut ts)));
            swarm.encode(gpu, &mut enc, light.time, times);
            if times.is_some() { names.push("swarm animation"); }
        }
        if let Some(skinning) = &self.skinning {
            let times = self.query.as_ref().map(|(qs, _, _)| (qs, timestamp_pair(&mut ts)));
            skinning.encode(&mut enc, times);
            if times.is_some() { names.push("weighted character skinning"); }
        }
        if let Some(crowd) = &self.crowd {
            let times = self.query.as_ref().map(|(qs, _, _)| (qs, ts));
            if crowd.encode(&mut enc, times) && times.is_some() {
                timestamp_pair(&mut ts);
                names.push("crowd");
            }
        }
        if let Some(terrain) = &self.procedural_terrain {
            // Includes the displacement of already resident water patches.
            let times = self.query.as_ref().map(|(qs, _, _)| (qs, ts));
            if terrain.encode(gpu, &mut enc, times, light.water.then_some(light.time)) && times.is_some() {
                timestamp_pair(&mut ts);
                names.push("procedural terrain");
            }
        }
        if let Some(debris) = &self.debris {
            let times = self.query.as_ref().map(|(qs, _, _)| (qs, ts));
            if debris.encode(gpu, &mut enc, times) && times.is_some() {
                timestamp_pair(&mut ts);
                names.push("debris");
            }
        }
        if let Some(particles) = self.gpu_particles.0.lock().unwrap().as_mut() {
            let times = self.query.as_ref().map(|(qs, _, _)| (qs, ts));
            if particles.encode(gpu, &mut enc, times) && times.is_some() {
                timestamp_pair(&mut ts);
                names.push("gpu particles sim");
            }
        }
        if let Some((forest,first_owner))=self.gpu_forest.as_ref().filter(|_|
            !self.forest_snapshot_frozen.load(std::sync::atomic::Ordering::Relaxed)) {
            // CURRENT terrain depth is safe before vegetation publication. No old
            // vegetation slots/pages/poses enter this seed, so recycled owners and
            // rejected partial cuts cannot leave false occluders behind.
            let seed=self.foliage_seed_depth.as_ref().unwrap();
            let mut seed_targets=seed.targets.lock().unwrap();
            for (vi,v) in views.iter().enumerate() {
                let size=up.render_size((v.w,v.h))?;
                if seed_targets.len()<=vi || seed_targets[vi].pyramid.size!=size {
                    let texture=|format|gpu.device.create_texture(&wgpu::TextureDescriptor {label:Some("foliage current terrain seed"),size:wgpu::Extent3d {width:size.0,height:size.1,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}).create_view(&Default::default());
                    let t=FoliageSeedTarget {targets:self.view_targets_capacity(gpu,"foliage seed view",8192,RasterPass::Color,false),depth:texture(wgpu::TextureFormat::Depth32Float),color:texture(wgpu::TextureFormat::R32Uint),pyramid:seed.pyramid.target(gpu,size)};
                    if seed_targets.len()==vi {seed_targets.push(t);}else{seed_targets[vi]=t;}
                }
                let t=&seed_targets[vi];
                // The forest cut and its seed depth use the unjittered camera
                // so a still view keeps the same visibility and detail.
                let projection = matrices[vi].projection;
                let mut uniform=view_uniform(matrices[vi].view_projection,v.cam.pos,projection.y_axis.y*0.5*v.h as f32,[light.lod_pixels,v.cam.near,0.,8192.],[size.0 as f32,size.1 as f32,1./size.0 as f32,1./size.1 as f32],cut);
                // Any rigid opaque geometry may occlude upstream: everything but
                // trees and grass, minus see-through materials and deforming or
                // per-view hidden instances (cull.wgsl OCCLUDERS_ONLY). This is
                // current-frame depth, so moving rigid bodies are fine.
                // Missing seed clusters at the bounded capacity fail open
                // (less occlusion).
                let foliage=crate::scene::GeometryCategory::Trees.exclusion_bit()|crate::scene::GeometryCategory::Grass.exclusion_bit();
                // KERN_FOLIAGE_OCCLUDERS=terrain: A/B diagnostic, only the land occludes.
                let not_occluding=if terrain_only_occluders() {63&!crate::scene::GeometryCategory::Terrain.exclusion_bit()} else {foliage};
                uniform.fog_cull[3]=(not_occluding|geometry_diagnostic.excluded_mask|OCCLUDERS_ONLY) as f32;
                gpu.queue.write_buffer(&t.targets.uniform,0,bytemuck::bytes_of(&uniform));
                let start=names.len();
                self.cull_and_raster(&mut enc,gpu,&t.targets,Some(&t.color),&t.depth,&mut ts,&mut names,"foliage seed terrain cull",RasterPass::Color);
                for name in &mut names[start..] {*name=match *name {"raster"=>"foliage seed terrain raster","instance group select"=>"foliage seed groups","instance broadphase"=>"foliage seed broadphase",other=>other};}
                let time=self.query.as_ref().map(|(qs,_,_)|{names.push("foliage seed pyramid");(qs,timestamp_pair(&mut ts))});
                seed.pyramid.encode(gpu,&mut enc,&t.depth,&t.pyramid,time);
            }
            let current=seed_targets.iter().take(views.len()).enumerate().map(|(i,t)|crate::foliage_seed_visibility::CameraDepth {projection:matrices[i].view_projection,pyramid:&t.pyramid.view}).collect::<Vec<_>>();
            // Encoder-level timestamps: GPUs without them (Apple) leave these
            // untimed, so reserve no pairs that would keep stale values.
            let time=self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS))
                .map(|(qs,_,_)| {let first=timestamp_pair(&mut ts);timestamp_pair(&mut ts);timestamp_pair(&mut ts);(qs,first)});
            if time.is_some(){names.extend(["GPU forest selection residency","GPU forest shared poses","GPU forest materialize"]);}
            // KERN_SPLIT_SELECTION_TIMING=1: the selection's parts, timed separately.
            let split=time.filter(|_|crate::switches::SPLIT_SELECTION_TIMING.on()).map(|(qs,_)| {
                let first=timestamp_pair(&mut ts);for _ in 0..3 {timestamp_pair(&mut ts);}
                names.extend(["GPU forest seed classify","GPU forest refine","GPU forest compact and finish","GPU forest residency"]);(qs,first)});
            // Cameras were appended first; all following consumers are shadow
            // maps (including perspective headlights). Do not infer roles from VP.
            let mut consumers=part_animation_views.iter().copied().enumerate().map(|(i,v)| {
                if i<views.len(){crate::foliage_select::ConsumerView::camera(crate::part_wind::AnimationView {view_projection:matrices[i].view_projection,..v})}
                else{crate::foliage_select::ConsumerView::shadow(v)}
            }).collect::<Vec<_>>();
            // The anchored far sun map is a shadow consumer every frame, not only
            // when it is redrawn, so its presence never changes the shared cut
            // (and with it the cached main sun map) from frame to frame.
            if let Some((projection,_))=far_projection.filter(|_|self.far_sun.anchored) {
                consumers.push(crate::foliage_select::ConsumerView::shadow(crate::part_wind::AnimationView {view_projection:projection.vp,viewport:[self.far_sun.size;2]}));
            }
            // A camera cut needs deeper refinement than last frame's readback
            // says; encode the full round bound until the GPU reports again.
            forest.note_cameras(&views.iter().map(|v|(v.cam.pos,(v.cam.target-v.cam.pos).normalize_or_zero(),v.cam.fov_y)).collect::<Vec<_>>());
            forest.encode_split(gpu,&mut enc,&consumers,*first_owner,time,Some(&current),split)?;
            enc.copy_buffer_to_buffer(&forest.choices,forest.choice_table_bytes(),&shadow_t.foliage_selection,0,forest.choice_table_bytes());
        }
        // Actual updated instance/branch spheres and wind bounds, once shared
        // across cameras and solar views. They each select independent owners.
        let group_time=self.query.as_ref().map(|(qs,_,_)|(qs,ts));
        if self.instance_groups.encode(&mut enc,group_time) && group_time.is_some() {
            timestamp_pair(&mut ts);names.push("instance group refit");
        }
        // Cull reads the refitted groups and the sun owner lists from its
        // tables (cull_tables.rs).
        self.cull_tables.copy(&mut enc,crate::cull_tables::GROUPS,&self.instance_groups.groups);
        if let Some(split)=static_sun.as_ref() {self.cull_tables.copy(&mut enc,crate::cull_tables::SUN_OWNERS,split.owner_buffer());}
        if self.receiver_demand.enabled() && sun_needed {
            use crate::receiver_shadow_demand::{ReceiverCamera,ShadowMap};
            let near_enabled=light.near_shadows>0.5&&light.shadow_strength>0.0&&light.sun_lux>0.0;
            let mut maps=vec![ShadowMap {view_projection:svp,size:SHADOW_SIZE}];
            if near_enabled {for (vi,v) in views.iter().enumerate() {
                let center=if !diagnostic_sun.is_empty(){anchors[vi]}else if self.legacy_light_lookahead{v.cam.target}else{focus[vi]};
                maps.push(ShadowMap {view_projection:sun_projection(center,NEAR_SHADOW_EXTENT,NEAR_SHADOW_SIZE),size:NEAR_SHADOW_SIZE});
            }}
            let mut cameras=Vec::new();let mut extra=Vec::new();
            for (vi,v) in views.iter().enumerate() {
                let (w,h)=up.render_size((v.w,v.h))?;
                let camera = &matrices[vi];
                let vp = camera.jittered_projection(jx, jy, w, h) * camera.view;
                let mask=1|if near_enabled {1<<(vi+1)}else{0};
                cameras.push(ReceiverCamera {view_projection:vp,map_mask:mask});
                if let Some(meadow) = self.meadow_receivers.as_ref().filter(|_| self.meadow.as_ref()
                    .is_some_and(|m| m.in_view_range(v.cam.pos, debug_options.meadow_distance_scale))) {meadow.append(v.cam.pos,vp,0.5*v.h as f32/(v.cam.fov_y*0.5).tan(),mask,debug_options,&mut extra);}
            }
            extra.extend(self.wheel_particles.shadow_receiver_bounds((1u32<<maps.len())-1));
            // Unsupported receiver providers must keep full maps. Registration
            // is explicit; absence from opaque camera depth is not evidence.
            let mut fallback=0u32;
            if self.grass.is_some()||self.far_grass.is_some() {fallback|=1<<8;}
            if self.voxel_forest.is_some()||self.meadow_brick_fixture.is_some() {fallback|=1<<9;}
            if static_sun.is_some() {fallback|=1<<10;}
            if self.part_wind.is_some()||self.baked_animations.is_some()||self.skinning.is_some()||self.debris.is_some()||self.crowd.is_some()||self.swarm.is_some() {fallback|=1<<11;}
            let time=self.query.as_ref().map(|(qs,_,_)|(qs,timestamp_pair(&mut ts)));
            if time.is_some(){names.push("shadow receiver demand");}
            self.receiver_demand.encode(gpu,&mut enc,(render_sequence as u32).wrapping_add(1).max(1),&cameras,&maps,&extra,fallback,time)?;
        }
        // One perspective map per headlamp, shared by every split view. The
        // shadow bind group contains a different dummy sampled texture so the
        // active depth attachment is never simultaneously bound for reading.
        let local_lights=self.local_light_state.lock().unwrap().clone();
        let spot_falloff=self.spot_falloff.lock().unwrap().clone();
        let softness=*self.spot_softness.lock().unwrap();
        self.headlights.upload(gpu,&headlights,&local_lights,&spot_falloff,softness);
        let mut headlight_targets=self.headlight_targets.lock().unwrap();
        while headlight_targets.len()<headlights.len() {
            headlight_targets.push(self.view_targets_capacity(gpu,"headlight shadow",self.shadow_capacity,RasterPass::Sun,self.instance_groups.headlight_enabled));
        }
        for (index,lamp) in headlights.iter().enumerate() {
            let target=&headlight_targets[index];let size=crate::headlights::SHADOW_SIZE as f32;
            let mut vu=view_uniform(lamp.shadow_matrix(),lamp.position,lamp.focal_pixels(),
                [light.lod_pixels,crate::headlights::SHADOW_NEAR,0.0,self.shadow_capacity as f32],[size;4],light.alpha_cut);
            // Explicit perspective-shadow marker. params.z remains zero so
            // projected CLOD error uses perspective distance, not ortho math.
            // 1 is already a split-screen camera: it must retain NO_SHADOW
            // receivers. Reserve 2 for the actual perspective shadow pass.
            vu.extra[1]=2.0;
            if let Some(&(start,count))=self.headlight_exclusions.lock().unwrap().get(index) {
                vu.grass[2]=start as f32; vu.grass[3]=count as f32;
            }
            gpu.queue.write_buffer(&target.uniform,0,bytemuck::bytes_of(&vu));
            let layer=self.headlights.layer(index as u32);
            self.cull_and_raster(&mut enc,gpu,target,None,&layer,&mut ts,&mut names,"headlight shadow cull",RasterPass::Headlight);
        }
        // Clustered lights: bin them, then redraw this frame's shadow tiles.
        let clustered_draws=self.clustered.prepare(gpu,&mut enc,&cameras);
        let mut clustered_targets=self.clustered_targets.lock().unwrap();
        while clustered_targets.len()<clustered_draws.len() {
            clustered_targets.push(self.view_targets_capacity(gpu,"clustered shadow",self.shadow_capacity,RasterPass::Sun,self.instance_groups.headlight_enabled));
        }
        for (draw,target) in clustered_draws.iter().zip(clustered_targets.iter()) {
            let size=crate::clustered_lights::TILE as f32;
            let mut vu=view_uniform(draw.face.view_proj,draw.position,draw.face.focal,
                [light.lod_pixels,draw.face.near,0.0,self.shadow_capacity as f32],[size;4],light.alpha_cut);
            // A perspective shadow pass, as the headlights' (extra[1] 2).
            vu.extra[1]=2.0;
            if let Some((start,count))=draw.exclude {vu.grass[2]=start as f32;vu.grass[3]=count as f32;}
            gpu.queue.write_buffer(&target.uniform,0,bytemuck::bytes_of(&vu));
            let layer=self.headlights.layer(draw.layer());
            // Its reflective shadow map beside the depth (clustered_lights rsm).
            let rsm=self.clustered.rsm.as_ref().map(|t|t.create_view(&wgpu::TextureViewDescriptor {dimension:Some(wgpu::TextureViewDimension::D2),
                base_array_layer:draw.rsm_layer(),array_layer_count:Some(1),..Default::default()}));
            // Timestamps only while the frame's query set has room.
            let timed=ts+8<TIMESTAMP_CAPACITY-128;
            self.cull_and_raster_pass(&mut enc,gpu,target,rsm.as_ref(),&layer,&mut ts,&mut names,"clustered shadow cull",RasterPass::Headlight,None,false,None,
                Some(RasterTile {rect:draw.rect(),timed}));
        }
        drop(clustered_targets);
        let mut canopies = self.canopies.lock().unwrap();
        while canopies.len() < views.len() {
            let next = canopies[0].fork_view(gpu);
            canopies.push(next);
        }
        let mut canopy_updated_levels = Vec::with_capacity(views.len());
        let mut canopy_pitch_m = Vec::with_capacity(views.len());
        let mut camera_sun_visibility = Vec::with_capacity(views.len());
        let mut new_near_views = Vec::new();
        let mut near_shadows = self.near_shadows.lock().unwrap();
        if near_enabled {
            // Up to the last view that draws its own.
            while near_shadows.len() <= sun_owner.iter().copied().max().unwrap_or(0) {
                new_near_views.push(near_shadows.len());
                let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("near sun shadow"),
                        size: wgpu::Extent3d { width: NEAR_SHADOW_SIZE, height: NEAR_SHADOW_SIZE, depth_or_array_layers: self.near_levels() as u32 },
                        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Depth32Float,
                        // COPY_DST: a retained level moves to another layer when the clipmap's first level changes.
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[] });
                let layers = (0..self.near_levels()).map(|k| tex.create_view(&wgpu::TextureViewDescriptor { label: Some("sun clipmap level"),
                    dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: k as u32, array_layer_count: Some(1), ..Default::default() })).collect();
                let array = tex.create_view(&wgpu::TextureViewDescriptor { label: Some("sun clipmap"),
                    dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
                near_shadows.push(NearShadow {
                    tex, layers, array, drawn: Default::default(), stale: Default::default(),
                    targets: self.view_targets_capacity(gpu, "near sun view", self.shadow_capacity,RasterPass::Sun,self.instance_groups.sun_enabled),
                    outer: (1..self.near_levels()).map(|_| self.view_targets_capacity(gpu, "sun clipmap view", self.shadow_capacity,RasterPass::Sun,self.instance_groups.sun_enabled)).collect(),
                });
            }
        }
        // Clipmap level projections, per view: the same centre and snapped
        // grid every pass below uses.
        let near_vps: Vec<[Mat4; NEAR_LEVELS_MAX]> = views.iter().enumerate().map(|(vi, view)| {
            let centre = if !diagnostic_sun.is_empty() {anchors[vi]} else if self.legacy_light_lookahead {view.cam.target} else {focus[vi]};
            std::array::from_fn(|k| {let e=clipmap_extent(k, clipmap_bases[vi], clipmap_close);sun_projection(close_level_centre(centre,&view.cam,e,close_ahead), e, clipmap_level_grid(clipmap_frame, k))})
        }).collect();
        // Refresh only views whose close map contains a changed caster. The
        // forest clipmap already tracks individual dirty tiles on the GPU.
        // With Graphics::shadows_follow_movers that holds for every level.
        let mut level_dirty=vec![[false; NEAR_LEVELS_MAX]; views.len()];
        if let Some(changes)=&self.close_caster_changes {
            let mut changes=changes.lock().unwrap();
            for (vi,vps) in near_vps.iter().enumerate() {
                if clipmap_close {level_dirty[vi][1]=changes.touches(vps[1],CLOSE_LADDER[1]);}
                if self.shadows_follow_movers {
                    let Some(near)=near_shadows.get(vi) else {continue;};
                    for k in 1..self.near_levels() {
                        if changes.touches(vps[k],clipmap_extent(k,clipmap_bases[vi],clipmap_close)) {near.stale[k].set(true);}
                        level_dirty[vi][k]=near.stale[k].get() && movers_turn(k,vi,render_sequence,movers_every(views.len()))
                            || near.drawn[k].get().is_some_and(|drawn|level_jumped(drawn,vps[k]));
                    }
                }
            }
            changes.changed.clear();
            changes.overflow=false;
        }
        let near_cached = clipmap_frame;
        // Separate levels stop where the shared map is as fine. Not with
        // voxel casters (their cells differ per map) or bodies that only the
        // levels hold (KERN_SUN_SKINNED_M).
        let view_levels:Vec<usize>=near_vps.iter().enumerate().map(|(vi,vps)|{
            if near_cached || self.voxel_forest.is_some() || self.gpu_forest.is_some() || sun_skinned_metres().is_some() {return self.near_levels();}
            let at=svp.project_point3(vps[0].inverse().project_point3(Vec3::new(0.0,0.0,0.5)));
            let shared=lu.sky[3]*SHADOW_SIZE as f32*0.5;
            levels_finer_than_shared(self.near_levels(),|k|clipmap_extent(k,clipmap_bases[vi],clipmap_close),
                // Past a fixed area nothing may appear as a camera nears it.
                shared,if sun_area.is_some() {f32::INFINITY} else {shared*(1.0-at.x.abs().max(at.y.abs()))})
        }).collect();
        // Clipmap levels that redraw their damaged tiles this frame.
        let mut level_drawn = vec![[false; NEAR_LEVELS_MAX]; views.len()];
        // Of those, the ones that redraw whole. They clear and draw like any
        // sun map: the damage mask needs a fragment shader on every caster,
        // also on the opaque ground that otherwise has none.
        let mut level_whole = vec![[false; NEAR_LEVELS_MAX]; views.len()];
        let mut shadow_damage=self.shadow_damage.lock().unwrap();
        let damage_bind=if tile_cache_enabled && (draw_main_sun || near_cached) {
            let damage=shadow_damage.as_mut().expect("sun damage cache");
            // Skinned bodies damage the tiles under them; strands of hair are
            // drawn over a level unmasked, so a scene with them redraws whole.
            damage.small_texels=light.small_caster_texels;
            damage.posed=self.skinning.as_ref().is_some_and(|s|s.take_posed());
            if damage_force {damage.invalidate_slot(0);}
            // The levels' own policy: the shared map's validity says nothing
            // about them while it is not drawn.
            let policy=(light.alpha_cut.to_bits(),(light.lod_pixels*near_shadow_lod()).to_bits(),sun_camera_lod(light.sun_camera_lod).unwrap_or(0.0).to_bits(),light.small_caster_texels.to_bits());
            let mut drawn_policy=self.clipmap_policy.lock().unwrap();
            if *drawn_policy!=Some(policy) || !self.reuse_sun_texture || self.receiver_demand.enabled() || self.hair.is_some() || self.swarm.is_some() {
                for slot in 1..crate::shadow_damage::MAX_MAPS {damage.invalidate_slot(slot);}
            }
            *drawn_policy=near_cached.then_some(policy);
            // A view reading another's maps leaves its own undrawn: start over
            // when it draws again.
            for vi in (0..).take_while(|&vi|clipmap_slot(vi,NEAR_LEVELS_MAX-1)<crate::shadow_damage::MAX_MAPS).filter(|&vi|sun_owner.get(vi)!=Some(&vi)) {
                for k in 0..NEAR_LEVELS_MAX {damage.invalidate_slot(clipmap_slot(vi,k));}
            }
            // Damage compares instances, which whole-tree wind leaves alone.
            // Levels to 24 m follow the sway of the trees that shade them;
            // wider ones, the only ones from high up, keep the pose they were
            // drawn in. They take turns: a leaf's shadow is a frame late at most.
            let (now,relaxed)=(near_cached && self.swayed.swap(false,std::sync::atomic::Ordering::Relaxed),std::sync::atomic::Ordering::Relaxed);
            if (self.sway_owed.swap(now,relaxed) || now) && near_cached && self.gpu_forest.is_none() {
                for vi in (0..views.len()).filter(|&vi|sun_owner[vi]==vi) {
                    let close:Vec<usize>=(0..NEAR_LEVELS_MAX).filter(|&k|clipmap_extent(k,clipmap_bases[vi],clipmap_close)<=NEAR_SHADOW_EXTENT && (k as u64+render_sequence)%2==0).collect();
                    let maps:Vec<(Mat4,f32)>=close.iter().map(|&k|(near_vps[vi][k],clipmap_extent(k,clipmap_bases[vi],clipmap_close))).collect();
                    let shaded=self.swaying_casters.as_ref().map_or_else(||vec![true;maps.len()],|c|c.lock().unwrap().touch(&maps,views[vi].cam.pos,light.sun_dir));
                    for (&k,_) in close.iter().zip(&shaded).filter(|(_,shaded)|**shaded) {damage.invalidate_slot(clipmap_slot(vi,k));}
                }
            }
            for &vi in &new_near_views {for k in 0..NEAR_LEVELS_MAX {damage.invalidate_slot(clipmap_slot(vi,k));}}
            // The clipmap's first level changed (the camera climbed or came
            // down): every level whose extent is still in the ladder keeps
            // its retained depth and pending damage under its new index, so
            // only the level that is new to the ladder redraws.
            {
                let levels=self.near_levels();
                let mut drawn_extents=self.clipmap_extents.lock().unwrap();
                let extents:Vec<[f32;NEAR_LEVELS_MAX]>=if near_cached {(0..views.len()).map(|vi|std::array::from_fn(|k|clipmap_extent(k,clipmap_bases[vi],clipmap_close))).collect()} else {Vec::new()};
                for (vi,now) in extents.iter().enumerate().filter(|(vi,_)|sun_owner[*vi]==*vi) {
                    let Some(old)=drawn_extents.get(vi).filter(|old|*old!=now && !new_near_views.contains(&vi)) else {continue;};
                    let sources:Vec<Option<usize>>=now[..levels].iter().map(|e|old[..levels].iter().position(|o|o==e)).collect();
                    damage.renumber_slots(gpu,&mut enc,clipmap_slot(vi,0),&sources)?;
                    // Extents grow with the index in both ladders, so a move
                    // to a lower layer never overwrites a layer still to move
                    // when taken in ascending order, and the reverse.
                    let mut moves:Vec<(usize,usize)>=sources.iter().enumerate().filter_map(|(k,j)|j.filter(|&j|j!=k).map(|j|(j,k))).collect();
                    if moves.first().is_some_and(|&(j,k)|j<k) {moves.reverse();}
                    let tex=&near_shadows[vi].tex;
                    for (j,k) in moves {
                        enc.copy_texture_to_texture(
                            wgpu::TexelCopyTextureInfo {texture:tex,mip_level:0,origin:wgpu::Origin3d {x:0,y:0,z:j as u32},aspect:wgpu::TextureAspect::All},
                            wgpu::TexelCopyTextureInfo {texture:tex,mip_level:0,origin:wgpu::Origin3d {x:0,y:0,z:k as u32},aspect:wgpu::TextureAspect::All},
                            wgpu::Extent3d {width:NEAR_SHADOW_SIZE,height:NEAR_SHADOW_SIZE,depth_or_array_layers:1});
                    }
                }
                *drawn_extents=extents;
            }
            let time=self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(q,_,_)|(q,timestamp_pair(&mut ts)));
            if let Some((q,i))=time {names.push("shadow tile damage and clear");enc.write_timestamp(q,i);}
            let mut maps=Vec::new();
            if draw_main_sun {maps.push(crate::shadow_damage::MapRequest {slot:0,vp:svp,size:SHADOW_SIZE,depth:Some((&cache.as_ref().unwrap().tex,0)),defer:false});}
            if near_cached {
                for (vi,vps) in near_vps.iter().enumerate().filter(|(vi,_)|sun_owner[*vi]==*vi) {for k in 0..self.near_levels() {
                    // Outer levels collect damage every frame and redraw it on
                    // a stagger, or as soon as they move.
                    maps.push(crate::shadow_damage::MapRequest {slot:clipmap_slot(vi,k),vp:vps[k],size:NEAR_SHADOW_SIZE,depth:Some((&near_shadows[vi].tex,k as u32)),
                        defer:k>0 && !(k==1 && clipmap_close && clipmap_bases[vi]==0) && !clipmap_level_due(k,vi,render_sequence)});
                }}
            }
            if draw_main_sun {maps[0].defer=false;}
            let drawn=damage.encode_maps(gpu,&mut enc,self.shader_generation,&maps)?;
            *self.clipmap_log.lock().unwrap()=maps.iter().zip(&drawn).zip(&damage.last_force).filter(|((m,_),_)|m.slot>0 && m.slot<=NEAR_LEVELS_MAX)
                .map(|((m,&drawn),&(force,shift))|SunLevelLog {level:(m.slot-1) as u32,deferred:m.defer,drawn,force,shift,origin:[m.vp.w_axis.x,m.vp.w_axis.y,m.vp.w_axis.z]}).collect();
            if draw_main_sun {damage.clear_tiles(&mut enc,&shadow_v);}
            for ((map,&draw),&(force,_)) in maps.iter().zip(&drawn).zip(&damage.last_force) {
                if map.slot==0 || !draw {continue;}
                let (vi,k)=((map.slot-1)/NEAR_LEVELS_MAX,(map.slot-1)%NEAR_LEVELS_MAX);
                level_drawn[vi][k]=true;
                if force && self.gpu_forest.is_none() {level_whole[vi][k]=true;continue;}
                damage.clear_slot(&mut enc,map.slot,&near_shadows[vi].layers[k]);
            }
            if let Some((q,i))=time {enc.write_timestamp(q,i+1);}
            draw_main_sun.then(||damage.raster_bind(0).clone())
        }else{None};
        if draw_main_sun {
            if let (Some(split),Some(plan)) = (static_sun.as_ref(),static_plan.as_ref()) {
                if plan.redraw_static {
                    let depth = split.texture().create_view(&Default::default());
                    self.cull_and_raster(&mut enc,gpu,static_targets.as_ref().unwrap(),None,&depth,
                        &mut ts,&mut names,"static sun cull",RasterPass::SunStatic(static_counts.static_casters));
                }
                let copy_time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS))
                    .map(|(qs,_,_)|(qs,timestamp_pair(&mut ts)));
                if let Some((qs,index)) = copy_time { names.push("static sun depth seed"); enc.write_timestamp(qs,index); }
                split.encode_seed(&mut enc,&cache.as_ref().unwrap().tex,plan)?;
                if let Some((qs,index)) = copy_time { enc.write_timestamp(qs,index+1); }
                self.cull_and_raster(&mut enc,gpu,&shadow_t,None,&shadow_v,
                    &mut ts,&mut names,"dynamic sun cull",RasterPass::SunDynamic(static_counts.dynamic_casters));
            } else {
                self.cull_and_raster_pass(&mut enc, gpu, &shadow_t, None, &shadow_v, &mut ts, &mut names, "shadow cull",RasterPass::Sun,None,false,damage_bind.as_ref(),None);
            }
            if let Some(forest)=self.voxel_forest.as_ref().filter(|f|f.casts_sun()) {
                let times=["voxel sun splats","voxel sun splat raster"].map(|name|self.query.as_ref().map(|(qs,_,_)|{
                    let i=timestamp_pair(&mut ts);names.push(name);(qs,i)}));
                forest.render_sun(gpu,&mut enc,&shadow_t.foliage_selection,crate::voxel_forest::SunSplatView {
                    damage:damage_bind.as_ref(),depth:&shadow_v,view_proj:svp,planes:shadow_uniform.planes,direction:light.sun_dir,texel_m:sun_voxel_m(texel,SHARED_SUN_VOXEL_M),map_size:SHADOW_SIZE},times)?;
            }
        }
        // After the shared map: its owner list takes the place of the current
        // one in the cull tables, which every frame fills again.
        if let Some((_,casters,strip,_,depth,owners))=&still_strip {
            self.cull_tables.copy(&mut enc,crate::cull_tables::SUN_OWNERS,owners);
            self.cull_and_raster(&mut enc,gpu,static_targets.as_ref().unwrap(),None,depth,&mut ts,&mut names,"static sun cull",
                if *strip==0 {RasterPass::SunStatic(*casters)} else {RasterPass::SunStrip(*casters)});
        }
        if far_updated {
            self.cull_and_raster(&mut enc,gpu,far_targets.as_ref().unwrap(),None,&self.far_sun.target,
                &mut ts,&mut names,"far sun cull",RasterPass::FarSun);
            // Streamed worlds: the GPU forest casts into the anchored map once
            // per redraw, not every frame.
            if let (true,Some((projection,_)),Some(forest))=(self.far_sun.anchored,far_projection,self.voxel_forest.as_ref().filter(|f|f.casts_sun())) {
                let texel=2.*projection.extent/self.far_sun.size as f32;
                let planes=view_uniform(projection.vp,projection.eye,1.,[0.;4],[0.;4],0.).planes;
                forest.render_sun(gpu,&mut enc,&shadow_t.foliage_selection,crate::voxel_forest::SunSplatView {
                    damage:None,depth:&self.far_sun.target,view_proj:projection.vp,planes,direction:light.sun_dir,texel_m:sun_voxel_m(texel,SHARED_SUN_VOXEL_M),map_size:self.far_sun.size},[None,None])?;
            }
        }
        for (index,page) in page_plan.updates.iter().enumerate() {
            let layer=self.foliage_sun_pages.layer_view(page.layer);
            self.cull_and_raster(&mut enc,gpu,&page_targets[index].1,None,&layer,
                &mut ts,&mut names,"foliage page cull",RasterPass::FoliagePage);
        }
        let mut histories = self.history.lock().unwrap();
        if histories.len() < views.len() {
            histories.resize_with(views.len(), || None);
        }
        if let Some(grass) = &self.grass { grass.set_view_count(views.len()); }
        if let Some(meadow) = &self.meadow {
            meadow.set_view_count(views.len());
            meadow.set_views(views, render_sequence);
            meadow.set_spatial_filter_temporal_active(dlss_on || taa_on);
        }
        if let Some(grass) = &self.far_grass { grass.set_view_count(views.len()); }
        if let Some(forest) = &self.voxel_forest { forest.set_view_count(views.len()); }
        if let Some(forest) = &self.foliage_world { forest.set_view_count(views.len()); }
        let mut foliage_planners = self.foliage_planners.lock().unwrap();
        foliage_planners.truncate(kept);
        foliage_planners.resize_with(views.len(), Default::default);
        cpu.mark("shadows and prepasses");
        let mut keep = Vec::new(); // per view: targets and textures, alive until the readback
        let mut frame_resources = self.frame_resources.lock().unwrap();
        frame_resources.resize_with(views.len(), FrameResources::default);
        // Reflection probes: their boxes for shade, and this frame's face
        // drawn after the views with view 0's lights and shadows.
        // KERN_REFLECTION_PROBES=0 turns them off (renderer-switches.md).
        let probes_on = !crate::switches::REFLECTION_PROBES.off();
        // The boxes go up with the probes off too: they are where the scene's
        // rooms are (the froxel fog's FogBounds::Rooms); z says whether the
        // probes reflect.
        let (probe_boxes, probe_count) = self.probes.uniform();
        let mut probe_ctx: Option<(wgpu::Buffer, wgpu::TextureView, wgpu::TextureView, wgpu::TextureView, GiUniform)> = None;
        // The step of a shading pass this frame measures, chosen by the first view.
        let mut stage_turn: Option<Option<crate::shade_stages::Turn>> = None;
        for (vi, view) in views.iter().enumerate() {
            // One view finishes faster alone than split across threads.
            if views.len() > 1 { segments.cut(&gpu.device, &mut enc); }
            let resources = &mut frame_resources[vi];
            let timing_start = names.len();
            let (w, h) = up.render_size((view.w, view.h))?;
            let cam = &view.cam;
            upscale_views.push(crate::upscale::UpscaleViewStatus { input: [w, h], output: [view.w, view.h] });
            let receivers = if self.legacy_light_lookahead { vec![cam.pos,cam.target,ahead(cam)] }
                else { vec![focus[vi]] };
            let canopy_times = if canopies[vi].needs_update(&receivers, revision) {
                ["canopy volume", "filter canopy"].map(|name| self.query.as_ref().map(|(qs, _, _)| {
                    names.push(name);
                    (qs, timestamp_pair(&mut ts))
                }))
            } else { [None, None] };
            cpu.mark("view start");
            let canopy = canopies[vi].prepare(gpu, &mut enc, &self.scene_bind,
                self.instances, &receivers, revision, canopy_times);
            cpu.mark("view canopy");
            canopy_updated_levels.push(canopy.updated_levels);
            canopy_pitch_m.push(canopy.origins.map(|origin| origin[3]));
            let density_view = canopy.view;
            // Traced reflections read last frame's TAA history: on only with
            // one of this view's size (a fresh history holds no image yet).
            // Stochastic reflections (sssr.rs) where traced reflections run; KERN_SSSR=0 keeps the single mirror ray.
            let sssr_on = !crate::switches::SSSR.off();
            // Without TAA (native, no upscaler) the history is a plain copy of
            // last frame's lit image (`plain_history` below), so reflections
            // do not need TAA.
            let trace_prev = ((taa_on || plain_history) && self.traced_reflections && light.traced_reflections > 0.5 && !self.simple_lighting)
                .then(|| histories[vi].as_ref().filter(|hh| hh.size == (w, h)).map(|hh| hh.prev_view_proj)).flatten();
            // The live bounce of clustered lights (rsm.rs), while a light asks
            // for it: this view's gather targets and last frame's camera.
            // KERN_RSM=0 turns it off, KERN_RSM=open drops its visibility test (renderer-switches.md).
            let camera = &matrices[vi];
            let rsm_frame = (self.rsm_gather.is_some() && light.gi > 0.0 && !crate::switches::RSM.off()
                && self.clustered.lights.lock().unwrap().iter().any(|l| l.bounce && l.shadow.is_some())).then(|| {
                self.rsm.lock().unwrap().begin(gpu, vi, (w, h), camera.view_projection)
            });
            // Froxel fog (froxel_fog.rs): this view's cell volumes and last
            // frame's camera, while the lighting has a medium.
            let fog_frame = light.froxel_fog.filter(|f| f.density > 0.0 && !self.simple_lighting && !crate::switches::FROXEL_FOG.off())
                .and_then(|f| f.validated().ok()).map(|f| {
                let projection = camera.projection;
                (f, self.froxels.lock().unwrap().begin(gpu, vi, camera.view_projection,
                    (1.0 / projection.x_axis.x, 1.0 / projection.y_axis.y), f.far_m, plain_history))
            });
            let sun_bounce_on = self.sun_bounce.is_some() && light.sun_bounce > 0.0 && light.gi > 0.0 && !self.empty_gi_volume
                && near_enabled && light.sun_lux > 0.0;
            let fog_ambient = fog_frame.as_ref().map_or(1.0, |(m, _)| m.ambient);
            let gi_u = GiUniform {
                vol_origins: canopy.origins,
                // The first anchor's w: the strength of sun_bounce.wgsl, 0 off.
                vol_anchors: { let mut a = canopy.anchors; a[0][3] = if sun_bounce_on { light.sun_bounce } else { 0.0 }; a },
                vol_dims: [canopy.dims[0], canopy.dims[1], canopy.dims[2], if light.gi>0.0 {1|((canopy.compact_support as u32)<<1)|((self.empty_gi_volume as u32)<<2)
                    |((self.sky_vis_bake.is_some() as u32)<<3)} else {0}],
                hf: [self.hf.origin[0], self.hf.origin[1], self.hf.cell.max(1e-3),
                    if light.contact_occlusion > 0.0 || light.gi > 0.0 { self.dfao.map_or(0.0, |(offset, _)| offset as f32) } else { 0.0 }],
                hf_dims: [self.hf.w.max(2), self.hf.h.max(2), self.solid_count, self.dents.map_or(0, |(offset, _)| offset as u32)],
                // Reflectance, conditioned on local sun and sky visibility.
                bounce: [0.12 * 0.85, 0.12, 0.12 * 0.7, light.sky_lux],
                params: [light.contact_occlusion, light.reflection_occlusion, self.sky_limit,
                    if light.gi > 0.0 { self.irradiance_offset() } else { 0.0 }],
                prev_view_proj: trace_prev.unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
                // w: the probe visibility maps' aux offset (0: none).
                trace: [if trace_prev.is_some() { if sssr_on { 2.0 } else { 1.0 } } else { 0.0 }, TRACE_ROUGHNESS_CUT, TRACE_REACH_M, if self.visibility_uploaded.load(std::sync::atomic::Ordering::Relaxed) { self.probe_visibility.map_or(0.0, |o| o as f32) } else { 0.0 }],
                rsm: [if self.voxels_uploaded.load(std::sync::atomic::Ordering::Relaxed) && !crate::switches::RSM.is("open") { self.bounce_voxels.map_or(0.0, |(o, _)| o as f32) } else { 0.0 },
                    rsm_frame.as_ref().map_or(0.0, |f| if !plain_history && f.prev_view_proj.is_some() { 2.0 } else { 1.0 }),
                    rsm_frame.as_ref().filter(|_| !plain_history).map_or(0.0, |f| (f.frame & 0xff_ffff) as f32), crate::rsm::TEXELS as f32],
                rsm_prev: rsm_frame.as_ref().and_then(|f| f.prev_view_proj).unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
                probes: [0.0, probe_count as f32, if probes_on { 1.0 } else { 0.0 }, 0.0],
                probe_boxes,
                fog: fog_frame.as_ref().map_or([0.0; 4], |(m, f)| [m.density, m.anisotropy, m.far_m, if !plain_history && f.prev_view_proj.is_some() { 2.0 } else { 1.0 }]),
                fog_albedo: fog_frame.as_ref().map_or([0.0; 4], |(m, f)| m.albedo.extend((f.frame & 0xff_ffff) as f32).to_array()),
                fog_prev: fog_frame.as_ref().and_then(|(_, f)| f.prev_view_proj).unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
                fog_bounds: match fog_frame.as_ref().map(|(m, _)| m.bounds) {
                    Some(crate::froxel_fog::FogBounds::Box(lo, hi)) => [lo.extend(1.0).to_array(), hi.extend(fog_ambient).to_array()],
                    Some(crate::froxel_fog::FogBounds::Rooms) => [[0.0, 0.0, 0.0, 2.0], [0.0, 0.0, 0.0, fog_ambient]],
                    Some(crate::froxel_fog::FogBounds::Forest) => [[0.0, 0.0, 0.0, 3.0], [0.0, 0.0, 0.0, fog_ambient]],
                    _ => [[0.0; 4], [0.0, 0.0, 0.0, fog_ambient]],
                },
            };
            let gi_buf = self.view_uniform(gpu, vi, 0, "gi", bytemuck::bytes_of(&gi_u));
            // A rebuilt canopy level gets its sky transmittance baked now,
            // with GI on or off, so the cache is never stale when GI returns.
            if let Some(bake) = &self.sky_vis_bake && canopy.updated_levels != 0 && !self.empty_gi_volume {
                let mut bake_gi = gi_u;
                bake_gi.vol_dims[3] = 1 | ((canopy.compact_support as u32) << 1);
                let bake_gi = self.view_uniform(gpu, vi, 4, "gi bake", bytemuck::bytes_of(&bake_gi));
                let inputs = bind(gpu, &bake.inputs, &[
                    (10, wgpu::BindingResource::TextureView(&self.heightfield)), (11, bake_gi.as_entire_binding()),
                    (13, wgpu::BindingResource::TextureView(&density_view)), (14, wgpu::BindingResource::Sampler(&self.density_sampler))]);
                for level in 0..3u32 {
                    if canopy.updated_levels & (1 << level) == 0 { continue; }
                    let output = bind(gpu, &bake.output, &[
                        (30, wgpu::BindingResource::TextureView(&canopy.scratch)), (31, bake.levels[level as usize].as_entire_binding())]);
                    let time = self.query.as_ref().map(|(qs, _, _)| { names.push("canopy sky transmittance"); (qs, timestamp_pair(&mut ts)) });
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("bake sky transmittance"),
                        timestamp_writes: time.map(|(query_set, i)| wgpu::ComputePassTimestampWrites { query_set, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }) });
                    pass.set_pipeline(&bake.pipeline);
                    pass.set_bind_group(1, &inputs, &[]);
                    pass.set_bind_group(3, &output, &[]);
                    let [x, y, z] = canopy.dims;
                    pass.dispatch_workgroups(x.div_ceil(8), y.div_ceil(8), z.div_ceil(8));
                    drop(pass);
                    let scratch_texture = canopy.scratch.texture();
                    enc.copy_texture_to_texture(scratch_texture.as_image_copy(), wgpu::TexelCopyTextureInfo {
                        texture: &canopy.texture, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: canopy.dims[1] * (3 + level), z: 0 }, aspect: wgpu::TextureAspect::All },
                        wgpu::Extent3d { width: x, height: y, depth_or_array_layers: z });
                }
            }
            let mut view_light = lu;
            let (near_view, near_layer0) = if near_enabled && sun_owner[vi] != vi {
                // Drawn for an earlier view of this frame.
                let near = &near_shadows[sun_owner[vi]];
                for k in 0..view_levels[sun_owner[vi]] {
                    let vp = near_vps[vi][k].to_cols_array_2d();
                    if k == 0 { view_light.near_shadow_view_proj = vp; view_light.near_shadow[2] = 1.0; } else { view_light.near_levels_view_proj[k - 1] = vp; }
                }
                view_light.near_levels[0] = view_levels[sun_owner[vi]] as f32;
                (near.array.clone(), near.layers[0].clone())
            } else if near_enabled {
                let near = &near_shadows[vi];
                let near_centre=if !diagnostic_sun.is_empty() {anchors[vi]}
                    else if self.legacy_light_lookahead {cam.target} else {focus[vi]};
                // Branch groups with voxels cast them here too, not their
                // source sprays: a full spruce's sprays cost ~2.5 ms each in
                // this 1.6 cm map, its voxels a fraction, at the same coverage
                // (a coarser source cut thins it). KERN_NEAR_SUN_SOURCE=1
                // keeps the source, for A/B runs.
                let voxel_casters=self.voxel_forest.as_ref().is_some_and(|f|f.casts_sun())&&!near_sun_source();
                let mut layer0 = None;
                // A level that comes back is drawn at once.
                for drawn in &near.drawn[view_levels[vi]..] { drawn.set(None); }
                for k in 0..view_levels[vi] {
                    let extent = clipmap_extent(k, clipmap_bases[vi], clipmap_close);
                    let targets = if k == 0 { &near.targets } else { &near.outer[k - 1] };
                    if near_cached && !level_drawn[vi][k] {
                        // Deferred: retained depth, drawn with this projection.
                        view_light.near_levels_view_proj[k - 1] = near_vps[vi][k].to_cols_array_2d();
                        continue;
                    }
                    if let Some(vp) = near.drawn[k].get().filter(|_| !near_cached && !level_dirty[vi][k] && !near_level_due(k, vi, render_sequence)) {
                        view_light.near_levels_view_proj[k - 1] = vp.to_cols_array_2d();
                        continue;
                    }
                    let near_vp = near_vps[vi][k];
                    let level_damage = if near_cached && !level_whole[vi][k] {shadow_damage.as_ref().map(|d|d.raster_bind(clipmap_slot(vi,k)).clone())} else {None};
                    near.drawn[k].set(Some(near_vp));
                    near.stale[k].set(false);
                    let mut near_uniform=view_uniform(
                        near_vp, sun_eye(close_level_centre(near_centre,cam,extent,close_ahead)), NEAR_SHADOW_SIZE as f32 / (2.0 * extent),
                        [light.lod_pixels * near_shadow_lod(), 1.0, 1.0, self.shadow_capacity as f32], [NEAR_SHADOW_SIZE as f32; 4], light.alpha_cut);
                    configure_sun_terrain_error(&mut near_uniform,self.sun_terrain_error);
                    near_uniform.fog_cull[3]=if self.sun_surface_source{1.0}else{0.0};
                    // Lighting::sun_camera_lod: this view's camera sets the
                    // casters' finest LOD (cull.wgsl projected_for).
                    if let Some(factor)=sun_camera_lod(light.sun_camera_lod) {
                        let mut readers=0;
                        for v in views.iter().zip(&sun_owner).filter(|(_,owner)|**owner==vi).map(|(v,_)|v).take(near_uniform.lod_cams.len()) {
                            let angle=2.0*(v.cam.fov_y*0.5).tan()/v.h.max(1) as f32;
                            near_uniform.lod_cams[readers]=[v.cam.pos.x,v.cam.pos.y,v.cam.pos.z,angle];
                            readers+=1;
                        }
                        near_uniform.lod=[readers as f32,-factor,0.0,0.0];
                    }
                    near_uniform.lod[3]=light.small_caster_texels;
                    if self.receiver_demand.enabled() && k == 0 {near_uniform.extra[2]=-((vi+2)as f32);}
                    gpu.queue.write_buffer(&targets.uniform, 0, bytemuck::bytes_of(&near_uniform));
                    let texture_view = near.layers[k].clone();
                    if voxel_casters {
                        gpu.queue.write_buffer(&targets.foliage_selection,0,bytemuck::cast_slice(&crate::voxel_forest::VoxelRenderer::sun_selection()));
                    }
                    if let Some((forest,_))=&self.gpu_forest {enc.copy_buffer_to_buffer(&forest.choices,forest.choice_table_bytes(),&targets.foliage_selection,0,forest.choice_table_bytes());}
                    let label = if k == 0 { "near shadow cull" } else { "sun clipmap cull" };
                    self.cull_and_raster_pass(&mut enc, gpu, targets, None, &texture_view, &mut ts, &mut names, label,RasterPass::Sun,None,false,level_damage.as_ref(),None);
                    // Grown hair casts its strands into the levels fine
                    // enough to hold them (texels up to 1.2 cm).
                    if let Some(hair) = self.hair.as_ref().filter(|_| extent <= 12.0) {
                        let timer = self.query.as_ref().filter(|_| gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS))
                            .map(|(qs,_,_)| { names.push("hair sun shadow"); (qs,timestamp_pair(&mut ts)) });
                        if let Some((qs,i))=timer { enc.write_timestamp(qs,i); }
                        hair.lock().unwrap().cast(gpu,&mut enc,near_vp,NEAR_SHADOW_SIZE as f32 / (2.0 * extent),light.time,&texture_view);
                        if let Some((qs,i))=timer { enc.write_timestamp(qs,i+1); }
                    }
                    // Whole-plant proxies have no source to cast here.
                    if let Some(forest)=self.voxel_forest.as_ref().filter(|f|f.has_proxies()||voxel_casters) {
                        let times=(if k == 0 {["voxel near sun splats","voxel near sun splat raster"]} else {["voxel sun clipmap splats","voxel sun clipmap splat raster"]})
                            .map(|name|self.query.as_ref().map(|(qs,_,_)|{let i=timestamp_pair(&mut ts);names.push(name);(qs,i)}));
                        forest.render_sun(gpu,&mut enc,&targets.foliage_selection,crate::voxel_forest::SunSplatView {
                            damage:level_damage.as_ref(),depth:&texture_view,view_proj:near_vp,planes:near_uniform.planes,direction:light.sun_dir,
                            texel_m:sun_voxel_m(2.0*extent/NEAR_SHADOW_SIZE as f32,near_level_voxel_m(extent_level(extent))),map_size:NEAR_SHADOW_SIZE},times)?;
                    }
                    if k == 0 {
                        view_light.near_shadow_view_proj = near_vp.to_cols_array_2d();
                        view_light.near_shadow[2] = 1.0;
                        layer0 = Some(texture_view);
                    } else {
                        view_light.near_levels_view_proj[k - 1] = near_vp.to_cols_array_2d();
                    }
                }
                view_light.near_levels[0] = view_levels[vi] as f32;
                (near.array.clone(), layer0.unwrap())
            } else {
                // Valid but unused binding when the feature is disabled.
                (resources.near_shadow_off.get_array(&cache.as_ref().unwrap().tex), shadow_v.clone())
            };
            // One system: the outermost clipmap level stands in for the shared
            // map in every shading path (binding 5, shadow_view_proj, texel),
            // and the finer levels blend over it as before.
            let shadow_v = if near_cached {
                let outer = self.near_levels() - 1;
                view_light.shadow_view_proj = near_vps[vi][outer].to_cols_array_2d();
                view_light.sky[3] = 2.0 * clipmap_extent(outer, clipmap_bases[vi], clipmap_close) / NEAR_SHADOW_SIZE as f32;
                view_light.near_levels[0] = outer as f32;
                view_light.near_levels[1] = 1.0;
                // Level 0's texel and the base level (shade.wgsl near_level_visibility).
                view_light.near_shadow[0] = 2.0 * clipmap_extent(0, clipmap_bases[vi], clipmap_close) / NEAR_SHADOW_SIZE as f32;
                view_light.near_levels[2] = clipmap_bases[vi] as f32;
                near_shadows[sun_owner[vi]].layers[outer].clone()
            } else { shadow_v.clone() };
            // Where shade.wgsl's edge_tile starts: (0, 0, -1) on the screen and
            // the screen's scale over the tangent.
            if let Some((_, tangent)) = &self.shade_edge {
                let p = camera.projection;
                for (k, v) in [-p.z_axis.x, -p.z_axis.y, p.x_axis.x, p.y_axis.y].into_iter().enumerate() {
                    view_light.sh[5 + k][3] = if k < 2 { v } else { 1.0 / (v * tangent) };
                }
            }
            let light_buf = self.view_uniform(gpu, vi, 1, "view light", bytemuck::bytes_of(&view_light));
            // Per-view targets live across frames while the view keeps its size:
            // allocating three full-screen textures per view per frame cost
            // CPU time and driver memory churn. Every pass writes them fully.
            let (vis, depth, hdr) = {
                let mut targets = self.view_targets.lock().unwrap();
                if targets.len() <= vi { targets.resize_with(vi + 1, || None); }
                match &targets[vi] {
                    Some(t) if t.0 == (w, h) => (t.1.clone(), t.2.clone(), t.3.clone()),
                    _ => {
                        let made = (tex2d("vis", w, h, wgpu::TextureFormat::R32Uint, rt),
                            tex2d("depth", w, h, wgpu::TextureFormat::Depth32Float, rt | wgpu::TextureUsages::COPY_SRC),
                            tex2d("hdr", w, h, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC));
                        targets[vi] = Some(((w, h), made.0.clone(), made.1.clone(), made.2.clone()));
                        made
                    }
                }
            };
            let (vis_v, depth_v, hdr_v) = (resources.targets[0].get(&vis), resources.targets[1].get(&depth), resources.targets[2].get(&hdr));
            let style_input = self.style_finish.as_ref().map(|_| {
                if resources.style_input.as_ref().is_none_or(|(t, _)| t.width() != w || t.height() != h) {
                    let tex = tex2d("game finish input", w, h, wgpu::TextureFormat::Rgba16Float,
                        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING);
                    let view = tex.create_view(&Default::default());
                    resources.style_input = Some((tex, view));
                }
                resources.style_input.as_ref().unwrap().1.clone()
            });
            cpu.mark("view lights and targets");
            // Reversed-Z infinite perspective.
            let view_m = camera.view;
            let proj = camera.projection;
            let jittered = camera.jittered_projection(jx, jy, w, h);
            let main = self.view_targets(gpu, "view", vi + 1);
            if let Some((forest,_))=&self.gpu_forest {enc.copy_buffer_to_buffer(&forest.choices,0,&main.foliage_selection,0,forest.choice_table_bytes());}
            if let Some(selector)=&self.aggregate_lod {
                let time=self.query.as_ref().map(|(q,_,_)|(q,timestamp_pair(&mut ts)));
                if time.is_some(){names.push("aggregate error selection");}
                selector.encode(gpu,&mut enc,&main.foliage_selection,camera.view_projection,[view.w,view.h],
                    self.aggregate_lod_enabled.load(std::sync::atomic::Ordering::Relaxed),time)?;
            } else if !self.foliage_representations.is_empty() {
                // Output-pixel, unjittered selection; every split view owns its
                // own history and the same 4 KiB source/volume decision buffer.
                let decisions = foliage_planners[vi].plan(&self.foliage_representations,
                    crate::foliage_representation::View { view_projection: camera.view_projection,
                        width: view.w, height: view.h }, self.foliage_representation_policy)?;
                let mut selection = crate::voxel_forest::default_selection();
                for decision in decisions {
                    selection[decision.volume as usize] = crate::voxel_forest::selection_pack(match decision.representation {
                        crate::foliage_representation::Representation::Source => [0, 0, 0, 0],
                        crate::foliage_representation::Representation::Voxel { level } => [1, level, 0, 0],
                    });
                }
                gpu.queue.write_buffer(&main.foliage_selection, 0, bytemuck::cast_slice(&selection));
            }
            // Preserve geometry error in output pixels even at lower shading resolution.
            let px_scale = proj.y_axis.y * 0.5 * view.h as f32;
            let vp = jittered * view_m;
            let mut main_uniform = view_uniform(vp, cam.pos, px_scale, [light.lod_pixels, cam.near, 0.0, MAX_VISIBLE as f32], [w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32], cut);
            main_uniform.extra[1] = if views.len() > 1 { 1.0 } else { 0.0 };
            // Zero and one both mean native mip scale. Reserve zero on the
            // main camera for the spatial leaf filter, never a temporal view.
            main_uniform.extra[2] = if dlss_on { h as f32 / view.h as f32 }
                else if self.spatial_vegetation_aa && !taa_on { 0.0 } else { 1.0 };
            main_uniform.extra[3] = light.grass_reference;
            let grass_band = self.grass_detail.for_views(views.len());
            main_uniform.grass = [grass_band.fade_start, grass_band.fade_end, (vi + 1) as f32, 0.0];
            let view_meadow = self.meadow.as_ref().filter(|m| self.meadow_brick_fixture.is_none()
                && debug_options.draws_meadow() && geometry_diagnostic.grass_enabled()
                && m.in_view_range(cam.pos, debug_options.meadow_distance_scale));
            let meadow_edge_active = view_meadow.is_some_and(|m| m.edge_shadow_stats().is_some_and(|s| s.enabled));
            main_uniform.grass[3] = if meadow_edge_active { 1.0 } else { 0.0 };
            main_uniform.fog_cull = camera_fog_cull(light);
            // One allocation-free terrain horizon query per physical camera.
            // Independent of camera rotation, jitter, exposure and shadow-map focus.
            let sun_visibility = if self.camera_sun_occlusion && light.sun_lux > 0.0 {
                crate::terrain_visibility::camera_sun_visibility(&self.hf, cam.pos, light.sun_dir)
            } else { 1.0 };
            main_uniform.fog_cull[2] = sun_visibility;
            main_uniform.fog_cull[3] = geometry_diagnostic.excluded_mask as f32;
            camera_sun_visibility.push(sun_visibility);
            gpu.queue.write_buffer(&main.uniform, 0, bytemuck::bytes_of(&main_uniform));
            cpu.mark("view foliage and camera");
            // TAA history for this view (new, or reset when the size changes).
            let hist = &mut histories[vi];
            let fresh = !hist.as_ref().is_some_and(|hh| hh.size == (w, h));
            let plain_trace = plain_history && self.traced_reflections && light.traced_reflections > 0.5 && !self.simple_lighting;
            if fresh && (taa_on || plain_trace) {
                let usage = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
                *hist = Some(History { size: (w, h), tex: [tex2d("taa a", w, h, wgpu::TextureFormat::Rgba16Float, usage), tex2d("taa b", w, h, wgpu::TextureFormat::Rgba16Float, usage)], cur: 0, prev_view_proj: camera.view_projection });
            }
            let taa_pass = if taa_on {
                let hh = hist.as_mut().unwrap();
                let (src, dst) = (resources.history.get(&hh.tex[hh.cur]), resources.history.get(&hh.tex[1 - hh.cur]));
                let u = TaaUniform {
                    inv_view_proj: vp.inverse().to_cols_array_2d(),
                    prev_view_proj: hh.prev_view_proj.to_cols_array_2d(),
                    size: [w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32],
                    params: [exposure, light.taa_blend, fresh as u32 as f32, light.taa_gamma],
                };
                hh.prev_view_proj = camera.view_projection;
                hh.cur = 1 - hh.cur;
                let taa_buf = self.view_uniform(gpu, vi, 2, "taa", bytemuck::bytes_of(&u));
                // TAA runs before this frame's meter: last frame's exposure.
                if let Some(state) = auto_exposure.and_then(|_| self.auto_exposure.previous_state(vi)) {
                    enc.copy_buffer_to_buffer(&state, 0, &taa_buf, std::mem::offset_of!(TaaUniform, params) as u64, 4);
                }
                Some((src, dst, taa_buf))
            } else {
                None
            };
            // Traced reflections read last frame's image prefiltered into mips
            // (reflection_mips): glossy surfaces pick the mip of their cone.
            // With TAA: its previous output (tex[1 - cur] after the swap);
            // without: tex[cur], last frame's copy of the lit image.
            let reflection_history = (taa_pass.is_some() || plain_trace).then_some(()).filter(|_| trace_prev.is_some()).and_then(|_| hist.as_ref())
                .map(|hh| {
                    let time = self.query.as_ref().map(|(qs, _, _)| { names.push("reflection mips"); (qs, timestamp_pair(&mut ts)) });
                    let source = if taa_pass.is_some() { &hh.tex[1 - hh.cur] } else { &hh.tex[hh.cur] };
                    self.reflection_mips.build(gpu, &mut enc, vi, source, &hdr_v, time)
                });
            let sssr_rays = (sssr_on && reflection_history.is_some()).then(|| self.sssr.rays(gpu, &mut enc, vi, (w, h)));
            let bloom_strength=(debug_options.bloom_strength*light.bloom_boost.clamp(0.0,32.0)).min(2.0);
            let bloom_on=crate::bloom::active(debug_options.bloom_enabled,bloom_strength);
            let solar = solar_projection(cam, view_m, view.w as f32 / view.h as f32, light, sun_visibility);
            let look = light.view_looks.get(vi).copied().unwrap_or_default();
            // Native automatic forests mix splats and virtual mesh branches in the main ID buffer.
            let forest_weight = if self.spatial_vegetation_aa && self.voxel_surface && !taa_on && !dlss_on { 0.125 } else { 0.0 };
            let tone_buf = self.view_uniform(gpu, vi, 3, "tone", bytemuck::bytes_of(&ToneUniform { exposure: exposure * look.exposure, contrast: light.contrast, saturation: light.saturation * look.saturation, sharpen: if taa_on { light.sharpen } else { 0.0 }, offset: [view.x, view.y], bloom_strength:if bloom_on {bloom_strength}else{0.0},screen:u32::from(bloom_on&&debug_options.bloom_screen), vignette: light.vignette, grain: (light.grain + look.grain).min(1.0), aberration: light.aberration, time: light.time, sun: solar, sun_tint: [light.sun_color.x, light.sun_color.y, light.sun_color.z, 0.0], hdr: [hdr_headroom, crate::hdr::KNEE, forest_weight, 0.0], tint: [look.tint[0], look.tint[1], look.tint[2], look.contrast] }));
            cpu.mark("view setup");
            if self.occlusion.enabled {
                if let Some(selector)=&self.source_replacement {
                    let time=self.query.as_ref().map(|(qs,_,_)| {names.push("world foliage select");(qs,timestamp_pair(&mut ts))});
                    selector.encode(gpu,&mut enc,&self.instance_groups.owners,&main.spatial_owners,self.source_readiness.as_ref().unwrap(),
                        crate::source_replacement::View {view_projection:camera.view_projection,output_size:[view.w,view.h],max_error_pixels:self.foliage_world_error_pixels,
                            generation:(render_sequence as u32).wrapping_add(1).max(1),enabled:self.foliage_world_enabled.load(std::sync::atomic::Ordering::Relaxed),
                            native_supported:!dlss_on&&!taa_on&&self.foliage_world_valid.load(std::sync::atomic::Ordering::Relaxed),optical_opt_in:true},time)?;
                }
                self.tree_cull_and_raster(&mut enc,gpu,&main,&vis_v,&depth_v,vi,(w,h),&mut ts,&mut names);
            } else {
                if let Some(selector)=&self.source_replacement {
                    let time=self.query.as_ref().map(|(qs,_,_)| {names.push("world foliage select");(qs,timestamp_pair(&mut ts))});
                    selector.encode(gpu,&mut enc,&self.instance_groups.owners,&main.spatial_owners,self.source_readiness.as_ref().unwrap(),
                        crate::source_replacement::View {view_projection:camera.view_projection,output_size:[view.w,view.h],max_error_pixels:self.foliage_world_error_pixels,
                            generation:(render_sequence as u32).wrapping_add(1).max(1),enabled:self.foliage_world_enabled.load(std::sync::atomic::Ordering::Relaxed),
                            native_supported:!dlss_on&&!taa_on&&self.foliage_world_valid.load(std::sync::atomic::Ordering::Relaxed),optical_opt_in:true},time)?;
                }
                self.cull_and_raster(&mut enc, gpu, &main, Some(&vis_v), &depth_v, &mut ts, &mut names, "cull",RasterPass::Color);
            }
            cpu.mark("view cull and raster");
            let meadow_bindings = [
                            (0, main.uniform.as_entire_binding()), (2, light_buf.as_entire_binding()),
                            (5, wgpu::BindingResource::TextureView(&shadow_v)),
                            (6, wgpu::BindingResource::Sampler(&self.shadow_samp)),
                            (7, wgpu::BindingResource::TextureView(&self.sky_view)),
                            (10, wgpu::BindingResource::TextureView(&self.heightfield)),
                            (11, gi_buf.as_entire_binding()),
                            (13, wgpu::BindingResource::TextureView(&density_view)),
                            (14, wgpu::BindingResource::Sampler(&self.density_sampler)),
                            (15, wgpu::BindingResource::TextureView(&near_view)),
                        ];
            if meadow_edge_active {
                let time = self.query.as_ref().map(|(qs, _, _)| {
                    names.push("meadow edge occupancy"); (qs, timestamp_pair(&mut ts))
                });
                self.meadow.as_ref().unwrap().prepare_edge_shadow(gpu, &mut enc, vi, &main.uniform, debug_options, time)?;
            }
            let hidden_meadow=if let Some(meadow)=view_meadow.filter(|m|m.skip_hidden_shade_enabled()) {
                let mut times=[None;10];
                for (slot,name) in [(0,"meadow placement"),(6,"meadow visibility")] {
                    times[slot]=self.query.as_ref().map(|(qs,_,_)| {names.push(name);(qs,timestamp_pair(&mut ts))});
                }
                Some(meadow.prepare_visibility(gpu,&mut enc,vi,(w,h),&self.scene_bind,&meadow_bindings,
                    &hdr_v,&depth,times,motion_on,debug_options)?)
            } else {None};
            // Shade scratch for this view (shade_scratch.rs): the meadow's
            // certified IDs when it skips hidden shading, else our own; the
            // tile list inside it resets to an empty indirect dispatch.
            let shade_tiles = {
                let ids = hidden_meadow.is_some();
                let mut all = self.shade_tiles.lock().unwrap();
                if all.len() <= vi { all.resize_with(vi + 1, || None); }
                if all[vi].as_ref().is_none_or(|b| !ids && b.0.size() < crate::shade_scratch::bytes((w, h), false)) {
                    all[vi] = Some((gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("shade scratch"), size: crate::shade_scratch::bytes((w, h), false),
                        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
                        gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("shade tile dispatch"), size: 16,
                        usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })));
                }
                let (own, dispatch) = all[vi].clone().unwrap();
                let scratch = hidden_meadow.clone().unwrap_or(own);
                gpu.queue.write_buffer(&scratch, crate::shade_scratch::TILES, bytemuck::cast_slice(&crate::shade_scratch::tile_header((w, h), ids)));
                (scratch, dispatch)
            };
            let volume_view=(self.far_grass.is_some() || self.voxel_forest.is_some() || self.foliage_world.is_some() || self.meadow_brick_fixture.is_some()).then(||
                crate::volume_view::VolumeViewInputs {
                    camera:&main.uniform, light:&light_buf, opaque_depth:&depth_v,
                    sun_shadow:&shadow_v, shadow_sampler:&self.shadow_samp,
                    sky:&self.sky_view, heightfield:&self.heightfield, gi:&gi_buf,
                    canopy:&density_view, canopy_sampler:&self.density_sampler,
                    near_shadow:&near_view,
                }.bind_cached(gpu,&self.volume_view_layout,&mut resources.volume));
            // Rasterized voxel trees go down before the opaque shade, which
            // then skips the ground and trees they hide (shade.wgsl
            // VOXEL_OCCLUSION); they are resolved and composited after it.
            let voxel_times = self.voxel_forest.as_ref().map(|forest| forest.timing_names(self.voxel_surface).map(|name|{
                let name=name?;
                self.query.as_ref().map(|(qs,_,_)|{let i=timestamp_pair(&mut ts); names.push(name); (qs,i)})
            }));
            if let Some(forest) = &self.voxel_forest {
                forest.render(gpu,&mut enc,vi,(w,h),&self.forest_lighting_bind,
                    volume_view.as_ref().unwrap(),&hdr_v,&main.foliage_selection,
                    up.motion.as_ref().filter(|_|motion_on && forest.has_temporal()).map(|motion|crate::voxel_forest::TemporalInputs {
                        previous_instances:motion.previous_instances(),snapshot_valid:motion.snapshot_valid()}),voxel_times.unwrap(),
                    crate::voxel_forest::Stage::Splats, self.voxel_surface.then_some((&vis_v, &depth_v)), &depth_v)?;
            }
            // The first view's stored camera splats calibrate next frame's booking.
            if vi==0 {if let (Some(voxels),Some((forest,_)))=(&self.voxel_forest,&self.gpu_forest) {
                let (state,offset)=forest.splat_feedback();voxels.copy_camera_splat_count(&mut enc,0,state,offset);
            }}
            let voxel_depth = self.voxel_forest.as_ref().and_then(|forest| forest.splat_depth(vi));
            let voxel_surface = self.voxel_forest.as_ref().filter(|_| self.voxel_surface).and_then(|forest| forest.surface(vi));
            let coarse_target = self.terrain_coarse.as_ref().map(|_| {
                let mut all = self.terrain_coarse_targets.lock().unwrap();
                if all.len() <= vi { all.resize_with(vi + 1, || None); }
                let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
                if all[vi].as_ref().is_none_or(|t| t.0.width() != cw || t.0.height() != ch) {
                    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("terrain coarse"),
                        size: wgpu::Extent3d { width: cw, height: ch, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
                        dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba32Uint,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING, view_formats: &[] });
                    let view = texture.create_view(&Default::default());
                    all[vi] = Some((texture, view));
                }
                all[vi].clone().unwrap()
            });
            // The live bounce: the gather writes `out` and reads `prev`; shade
            // reads `out` (rsm.wgsl bindings 24..26).
            let (rsm_store_fallback, rsm_fallback) = { let r = self.rsm.lock().unwrap(); (r.fallback_storage.clone(), r.fallback.clone()) };
            let fog_fallback = self.froxels.lock().unwrap().fallback.clone();
            let fog_shade = [&fog_fallback, fog_frame.as_ref().map_or(&fog_fallback, |(_, f)| &f.integrated)];
            let rsm_shade = [&rsm_store_fallback, &rsm_fallback, rsm_frame.as_ref().map_or(&rsm_fallback, |f| &f.filter[0]), fog_shade[0], fog_shade[1]];
            let shade_bind_with = |resources: &mut FrameResources, coarse: &wgpu::TextureView, rsm: [&wgpu::TextureView; 5]| resources.shade.get(
                gpu,
                &self.shade_layout,
                "cached shade view",
                &shade_subset(&[
                    (0, main.uniform.as_entire_binding()),
                    (1, main.visible.as_entire_binding()),
                    (2, light_buf.as_entire_binding()),
                    (3, wgpu::BindingResource::TextureView(&vis_v)),
                    (4, wgpu::BindingResource::TextureView(&depth_v)),
                    (5, wgpu::BindingResource::TextureView(&shadow_v)),
                    (6, wgpu::BindingResource::Sampler(&self.shadow_samp)),
                    (7, wgpu::BindingResource::TextureView(&self.sky_view)),
                    (8, wgpu::BindingResource::TextureView(style_input.as_ref().unwrap_or(&hdr_v))),
                    (10, wgpu::BindingResource::TextureView(&self.heightfield)),
                    (11, gi_buf.as_entire_binding()),
                    (13, wgpu::BindingResource::TextureView(&density_view)),
                    (14, wgpu::BindingResource::Sampler(&self.density_sampler)),
                    (15, wgpu::BindingResource::TextureView(&near_view)),
                    (16, shade_tiles.0.as_entire_binding()),
                    (18, wgpu::BindingResource::TextureView(voxel_depth.as_ref().unwrap_or(&self.voxel_depth_fallback))),
                    (19, wgpu::BindingResource::TextureView(coarse)),
                    (20, wgpu::BindingResource::TextureView(voxel_surface.as_ref().unwrap_or(&self.voxel_surface_fallback))),
                    (21, wgpu::BindingResource::TextureView(reflection_history.as_ref().unwrap_or(&self.history_fallback))),
                    (22, wgpu::BindingResource::TextureView(sssr_rays.as_ref().unwrap_or(&self.sssr.fallback))),
                    (23, wgpu::BindingResource::TextureView(&self.clustered.rsm_array)),
                    (24, wgpu::BindingResource::TextureView(rsm[0])),
                    (25, wgpu::BindingResource::TextureView(rsm[1])),
                    (26, wgpu::BindingResource::TextureView(rsm[2])),
                    (27, wgpu::BindingResource::TextureView(&self.probes.view)),
                    (29, wgpu::BindingResource::TextureView(rsm[3])),
                    (30, wgpu::BindingResource::TextureView(rsm[4])),
                ], self.compact_shade_scene.is_some(), COMPACT_SHADE_VIEW),
            );
            let shade_bind = shade_bind_with(resources, coarse_target.as_ref().map_or(&self.terrain_coarse_fallback, |t| &t.1), rsm_shade);
            // The gather (out from prev), then the filter: out to a, a to b, b to a.
            let rsm_binds = rsm_frame.as_ref().map(|f| [[&f.out, &f.prev], [&f.filter[0], &f.out], [&f.filter[1], &f.filter[0]], [&f.filter[0], &f.filter[1]]]
                .map(|[w, r]| shade_bind_with(resources, &self.terrain_coarse_fallback, [w, r, &rsm_fallback, fog_shade[0], fog_shade[1]])));
            // Froxel fog: the cells written, last frame's read.
            let fog_bind = fog_frame.as_ref().map(|(_, f)| (shade_bind_with(resources, &self.terrain_coarse_fallback,
                [&rsm_store_fallback, &rsm_fallback, &rsm_fallback, &f.cells_prev, &fog_fallback]),
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("fog inject out"), layout: &self.fog_out_layout,
                    entries: &[wgpu::BindGroupEntry { binding: 28, resource: wgpu::BindingResource::TextureView(&f.cells_out) }] })));
            let coarse_binds = coarse_target.as_ref().map(|t| (shade_bind_with(resources, &self.terrain_coarse_fallback, rsm_shade),
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("terrain coarse out"), layout: &self.terrain_coarse_layout,
                    entries: &[wgpu::BindGroupEntry { binding: 32, resource: wgpu::BindingResource::TextureView(&t.1) }] })));
            // Before every pass that lights a surface or the air.
            if let Some(sb) = self.sun_bounce.as_ref().filter(|_| sun_bounce_on) {
                enc.clear_buffer(&sb.cells, 0, None);
                let out = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sun bounce"), layout: &sb.layout, entries: &[
                    wgpu::BindGroupEntry { binding: 35, resource: sb.cells.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 36, resource: wgpu::BindingResource::TextureView(&canopy.scratch) }] });
                let [x, y, z] = SUN_BOUNCE_GRID;
                {
                    let time = self.query.as_ref().map(|(qs, _, _)| { names.push("sun bounce"); (qs, timestamp_pair(&mut ts)) });
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sun bounce"),
                        timestamp_writes: time.map(|(query_set, i)| wgpu::ComputePassTimestampWrites { query_set, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }) });
                    for (k, b) in [&self.scene_bind, &shade_bind, &self.clustered.bind, &out].into_iter().enumerate() { pass.set_bind_group(k as u32, b, &[]); }
                    pass.set_pipeline(&sb.inject);
                    pass.dispatch_workgroups(64, 64, 1);
                    pass.set_pipeline(&sb.gather);
                    pass.dispatch_workgroups(x / 4, y / 4, z / 4);
                }
                enc.copy_texture_to_texture(canopy.scratch.texture().as_image_copy(), wgpu::TexelCopyTextureInfo {
                    texture: &canopy.texture, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: canopy.dims[1] * 6, z: 0 }, aspect: wgpu::TextureAspect::All },
                    wgpu::Extent3d { width: x, height: y, depth_or_array_layers: z });
            }
            let mut passes: Vec<(&'static str, &wgpu::ComputePipeline, Vec<&wgpu::BindGroup>)> = Vec::new();
            if let (Some(coarse), Some((bind, out))) = (&self.terrain_coarse, &coarse_binds) { passes.push(("terrain coarse", coarse, vec![&self.scene_bind, bind, &self.empty_bind, out])); }
            if let (Some(p), Some(binds)) = (&self.rsm_gather, &rsm_binds) {
                passes.push(("rsm gather", &p.gather, vec![&self.scene_bind, &binds[0], &self.clustered.bind]));
                for k in 0..3 { passes.push(("rsm filter", &p.filters[k], vec![&self.scene_bind, &binds[k + 1], &self.clustered.bind])); }
            }
            if let (Some(p), Some((bind, out))) = (&self.fog_inject, &fog_bind) { passes.push(("fog inject", p, vec![&self.scene_bind, bind, &self.clustered.bind, out])); }
            let diagnostic = (light.debug != 0.0 && !self.simple_lighting).then(|| self.shade_diagnostic.get_or_init(|| {
                let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some("shade diagnostics"),
                    source: wgpu::ShaderSource::Wgsl(self.shade_text.as_str().into()) });
                let make = |constants: &[(&str, f64)]| gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("shade diagnostics"), layout: Some(&self.shade_pl), module: &module, entry_point: Some("shade"),
                    compilation_options: wgpu::PipelineCompilationOptions { constants, ..Default::default() }, cache: gpu.pipeline_cache() });
                let terrain = terrain_class(&self.diagnostic_constants);
                (make(&self.diagnostic_constants), self.shade_classes.then(|| make(&terrain)))
            }));
            // No spot or local light this frame: the pipelines without them.
            let lights=!self.headlight_state.lock().unwrap().is_empty() || !self.local_light_state.lock().unwrap().is_empty()
                || !self.clustered.lights.lock().unwrap().is_empty();
            let unlit_cell=(!lights && self.shade_unlit_wanted()).then(|| self.shade_unlit_cell(gpu));
            let (unlit, unlit_split) = match unlit_cell.as_ref().and_then(|c| c.get()) {
                Some(UnlitShade::Whole(shade, terrain)) => (Some((shade, terrain)), None),
                Some(UnlitShade::Split { terms, light }) => (None, Some((terms.as_ref(), light))),
                None => (None, None),
            };
            // The one-kernel shade's terrain class (the split takes all).
            let split_on = self.split_full_shade.is_some() && diagnostic.is_none() && unlit.is_none();
            if let Some(terrain) = diagnostic.and_then(|d| d.1.as_ref()).or(unlit.and_then(|u| u.1.as_ref())).or(self.terrain_shade.as_ref()).filter(|_| !split_on) {
                passes.push(("shade terrain", terrain, vec![&self.scene_bind, &shade_bind, &self.clustered.bind]));
            }
            if let Some(voxels) = &self.voxel_pass { passes.push(("shade voxels", voxels, vec![&self.scene_bind, &shade_bind, &self.clustered.bind])); }
            // Split compact shade: the surface words, then the light from them
            // (not with a diagnostic view or the sky tiles' indirect dispatch).
            let split = self.split_shade.as_ref().filter(|_| diagnostic.is_none() && !self.sky_tiles).map(|split| {
                if resources.split_target.as_ref().is_none_or(|(t, _)| t.width() != w || t.height() != h) {
                    let tex = tex2d("shade surface", w, h, wgpu::TextureFormat::Rgba32Uint, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING);
                    let view = tex.create_view(&Default::default());
                    resources.split_target = Some((tex, view));
                }
                let view = &resources.split_target.as_ref().unwrap().1;
                let write = resources.split_bind.get(gpu, &split.write_layout, "shade surface out", &[(33, wgpu::BindingResource::TextureView(view))]);
                let read = resources.split_bind.get(gpu, &split.read_layout, "shade surface in", &[(34, wgpu::BindingResource::TextureView(view))]);
                let ambient = split.ambient.as_ref().map(|(ambient_pipe, lamps_pipe, out_layout, in_layout)| {
                    if resources.split_ambient.as_ref().is_none_or(|(t, _)| t.width() != w || t.height() != h) {
                        let tex = tex2d("shade ambient", w, h, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING);
                        let view = tex.create_view(&Default::default());
                        resources.split_ambient = Some((tex, view));
                    }
                    let (surface_v, ambient_v) = (&resources.split_target.as_ref().unwrap().1, &resources.split_ambient.as_ref().unwrap().1);
                    let out = resources.split_bind.get(gpu, out_layout, "shade ambient out", &[(34, wgpu::BindingResource::TextureView(surface_v)), (36, wgpu::BindingResource::TextureView(ambient_v))]);
                    let input = resources.split_bind.get(gpu, in_layout, "shade ambient in", &[(34, wgpu::BindingResource::TextureView(surface_v)), (35, wgpu::BindingResource::TextureView(ambient_v))]);
                    (ambient_pipe, lamps_pipe, out, input)
                });
                (split, write, read, ambient)
            });
            let split_full = self.split_full_shade.as_ref().filter(|_| split_on).map(|split| {
                if resources.split_target.as_ref().is_none_or(|(t, _)| t.width() != w || t.height() != h || t.format() != wgpu::TextureFormat::Rgba32Uint) {
                    let tex = tex2d("shade surface", w, h, wgpu::TextureFormat::Rgba32Uint, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING);
                    let view = tex.create_view(&Default::default());
                    resources.split_target = Some((tex, view));
                }
                // Two u32 (rgb as halves) a pixel.
                let emit_size = (w as u64 * h as u64 * 8).max(8);
                if resources.split_emit.as_ref().is_none_or(|b| b.size() != emit_size) {
                    resources.split_emit = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("shade emission"), size: emit_size, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false }));
                }
                if split.terms.is_some() && resources.split_terms.as_ref().is_none_or(|b| b.size() != emit_size) {
                    resources.split_terms = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("shade terms"), size: emit_size, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false }));
                }
                let (surface_v, emit) = (&resources.split_target.as_ref().unwrap().1, resources.split_emit.as_ref().unwrap());
                let write = resources.split_bind.get(gpu, &split.write_layout, "shade full surface out", &[(33, wgpu::BindingResource::TextureView(surface_v)), (37, emit.as_entire_binding())]);
                let (aw, ah) = (w.div_ceil(2), h.div_ceil(2));
                if split.half_ao.is_some() && resources.half_ao.as_ref().is_none_or(|(t, _)| t.width() != aw || t.height() != ah) {
                    resources.half_ao = Some(half_ao_target(gpu, aw, ah));
                }
                let half_ao = split.half_ao.as_ref().zip(resources.half_ao.as_ref()).map(|(ao, (_, view))|
                    (&ao.pipeline, resources.split_bind.get(gpu, &ao.layout, "shade half ao", &[(41, wgpu::BindingResource::TextureView(view))])));
                let (read, terms) = match (&split.terms, resources.split_terms.as_ref()) {
                    (Some((pipe, terms_layout)), Some(t)) => {
                        let mut entries = vec![(34, wgpu::BindingResource::TextureView(surface_v)), (38, emit.as_entire_binding()), (39, t.as_entire_binding())];
                        if let Some((_, view)) = resources.half_ao.as_ref().filter(|_| half_ao.is_some()) { entries.push((42, wgpu::BindingResource::TextureView(view))); }
                        let terms = resources.split_bind.get(gpu, terms_layout, "shade full terms", &entries);
                        let read = resources.split_bind.get(gpu, &split.read_layout, "shade full light in", &[(34, wgpu::BindingResource::TextureView(surface_v)), (38, emit.as_entire_binding()), (40, t.as_entire_binding())]);
                        (read, Some((pipe, terms)))
                    }
                    _ => (resources.split_bind.get(gpu, &split.read_layout, "shade full surface in", &[(34, wgpu::BindingResource::TextureView(surface_v)), (38, emit.as_entire_binding())]), None),
                };
                (split, write, read, terms, half_ao)
            });
            let shade_scene = self.compact_shade_scene.as_ref().unwrap_or(&self.scene_bind);
            if let Some((split, write, read, terms, half_ao)) = &split_full {
                passes.push(("shade surface", &split.surface, vec![shade_scene, &shade_bind, &self.clustered.bind, write]));
                if let Some(pipe) = &split.terrain_surface {
                    passes.push((SPLIT_TERRAIN_SURFACE.0, pipe, vec![shade_scene, &shade_bind, &self.clustered.bind, write]));
                }
                if let Some(pipe) = &split.game_surface {
                    passes.push(("shade game surface", pipe, vec![shade_scene, &shade_bind, &self.clustered.bind, write]));
                }
                if let Some((pipe, bind)) = half_ao {
                    passes.push((SPLIT_HALF_AO.0, *pipe, vec![shade_scene, &shade_bind, &self.clustered.bind, bind]));
                }
                // Without local lights (KERN_SPLIT_UNLIT) their own terms
                // (when that kernel reads them) and light kernels.
                if let Some((pipe, bind)) = terms {
                    passes.push(("shade terms", unlit_split.and_then(|u| u.0).unwrap_or(*pipe), vec![shade_scene, &shade_bind, &self.clustered.bind, bind]));
                }
                passes.push(("shade", unlit_split.map_or(&split.light, |u| u.1), vec![shade_scene, &shade_bind, &self.clustered.bind, read]));
            } else if let Some((split, write, read, ambient)) = &split {
                passes.push(("shade surface", &split.surface, vec![shade_scene, &shade_bind, &self.clustered.bind, write]));
                match ambient {
                    Some((ambient_pipe, lamps_pipe, out, input)) => {
                        passes.push(("shade ambient", ambient_pipe, vec![shade_scene, &shade_bind, &self.clustered.bind, out]));
                        passes.push(("shade", lamps_pipe, vec![shade_scene, &shade_bind, &self.clustered.bind, input]));
                    }
                    None => passes.push(("shade", &split.light, vec![shade_scene, &shade_bind, &self.clustered.bind, read])),
                }
            } else {
                passes.push(("shade", diagnostic.map(|d| &d.0).or(unlit.map(|u| u.0)).unwrap_or_else(|| self.shade_pipeline(gpu)), vec![shade_scene, &shade_bind, &self.clustered.bind]));
            }
            let mut far_motion_layer = None;
            let stage_turn = stage_turn.get_or_insert_with(|| {
                if self.query.is_none() || diagnostic.is_some() { return None; }
                let way = crate::shade_stages::Way { split: split_on, lights: unlit.is_none() && unlit_split.is_none() };
                let turn = self.shade_stages.turn(gpu, way, || self.shade_stage_recipes(way));
                profile_context.stage = turn.as_ref().map(|t| t.id());
                turn
            });
            for (label, pipe, bindings) in passes {
                // The same pass cut short, for its time only: the pass itself
                // writes every pixel this one does.
                if let (Some(turn), Some((qs, _, _))) = (stage_turn.as_ref().filter(|t| t.id().pass == label), &self.query) {
                    names.push(crate::shade_stages::PASS);
                    let i = timestamp_pair(&mut ts);
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some(crate::shade_stages::PASS),
                        timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }),
                    });
                    for (k, b) in bindings.iter().enumerate() { pass.set_bind_group(k as u32, *b, &[]); }
                    pass.set_pipeline(turn.pipeline());
                    pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
                }
                let t = self.query.as_ref().map(|(qs, _, _)| {
                    let i = timestamp_pair(&mut ts);
                    (qs, i)
                });
                if t.is_some() {
                    names.push(label);
                }
                if label == "shade" && self.sky_tiles {
                    // Sky tiles, then the listed tiles; the timestamps span both.
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("shade sky tiles"),
                        timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: None }),
                    });
                    for (k, b) in bindings.iter().enumerate() { pass.set_bind_group(k as u32, *b, &[]); }
                    pass.set_pipeline(&self.shade_classify);
                    pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
                    drop(pass);
                    enc.copy_buffer_to_buffer(&shade_tiles.0, crate::shade_scratch::TILES, &shade_tiles.1, 0, 16);
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some(label),
                        timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: None, end_of_pass_write_index: Some(i + 1) }),
                    });
                    for (k, b) in bindings.iter().enumerate() { pass.set_bind_group(k as u32, *b, &[]); }
                    pass.set_pipeline(pipe);
                    pass.dispatch_workgroups_indirect(&shade_tiles.1, 0);
                    drop(pass);
                } else {
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some(label),
                        timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }),
                    });
                    for (k, b) in bindings.iter().enumerate() { pass.set_bind_group(k as u32, *b, &[]); }
                    pass.set_pipeline(pipe);
                    // The coarse terrain pass runs one invocation per 2x2 pixels.
                    let (dw, dh) = if label == "terrain coarse" || label == SPLIT_HALF_AO.0 { (w.div_ceil(2), h.div_ceil(2)) }
                        else if label == "rsm gather" || label == "rsm filter" { (w.div_ceil(crate::rsm::scale(h)), h.div_ceil(crate::rsm::scale(h))) } else { (w, h) };
                    if label == "fog inject" {
                        let g = crate::froxel_fog::GRID;
                        pass.dispatch_workgroups(g[0], g[1], 1);
                    } else { pass.dispatch_workgroups(dw.div_ceil(8), dh.div_ceil(8), 1); }
                    if let Some((edge, _)) = self.shade_edge.as_ref().filter(|_| label == "shade" && diagnostic.is_none()) {
                        pass.set_pipeline(edge);
                        pass.dispatch_workgroups(w.div_ceil(16), h.div_ceil(16), 1);
                    }
                    drop(pass);
                    if label == "fog inject" {
                        let t = self.query.as_ref().map(|(qs, _, _)| { names.push("fog integrate"); (qs, timestamp_pair(&mut ts)) });
                        self.froxels.lock().unwrap().integrate(&mut enc, &fog_frame.as_ref().unwrap().1, t);
                    }
                }
                if label == "shade" {
                    if let (Some((pipeline, layout)), Some(input)) = (&self.style_finish, &style_input) {
                        let bind = resources.style_bind.get(gpu, layout, "game finish", &[
                            (0, wgpu::BindingResource::TextureView(input)),
                            (1, wgpu::BindingResource::TextureView(&depth_v)),
                            (2, wgpu::BindingResource::TextureView(&hdr_v)),
                        ]);
                        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                            label: Some("game finish"), timestamp_writes: None,
                        });
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(0, &bind, &[]);
                        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
                    }
                    if let (Some(_), Some(history), Some(prev)) = (&sssr_rays, &reflection_history, trace_prev) {
                        let time = self.query.as_ref().map(|(qs, _, _)| { names.push("sssr resolve"); (qs, timestamp_pair(&mut ts)) });
                        self.sssr.render(gpu, &mut enc, crate::sssr::ViewInput { index: vi, depth: &depth_v, history,
                            history_levels: crate::reflection_mips::LEVELS.min(32 - w.max(h).leading_zeros()), hdr: &hdr_v,
                            view_proj: vp, prev_view_proj: prev, camera: cam.pos, proj_scale: proj.y_axis.y, frame: frame as u32,
                            motion: crate::sssr::Motion { visibility: &vis_v, visible: &main.visible, instances: &self.instance_buffer, wind: self.wind.buffer(),
                                previous: up.motion.as_ref().filter(|m| m.snapshot_valid() && vi < kept).map(|m| (m.previous_instances(), m.previous_wind())) } }, time);
                    }
                    // People test against the shaded scene and write its opaque depth.
                    // Vegetation seeds private depth from that image, so nearer blades
                    // can cover their legs without letting distant grass through them.
                    if let Some(humans) = self.humans.lock().unwrap().as_mut() {
                        let time = self.query.as_ref()
                            .filter(|_| gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS))
                            .map(|(qs, _, _)| { names.push("warp humans"); (qs, timestamp_pair(&mut ts)) });
                        if let Some((qs, i)) = time { enc.write_timestamp(qs, i); }
                        let crowd = self.crowd.as_ref().expect("human crowd");
                        // Bare skin as warm as `scene::EMISSIVE` bodies are drawn (nits).
                        humans.warm = if light.view_looks.get(vi).is_some_and(|l| l.thermal) { crate::crowd::WARM_SKIN } else { 0.0 };
                        let lamps = &[
                            (5, wgpu::BindingResource::TextureView(&shadow_v)),
                            (6, wgpu::BindingResource::Sampler(&self.shadow_samp)),
                            (17, self.headlights.uniform.as_entire_binding()),
                            (18, wgpu::BindingResource::TextureView(&self.headlights.sampled)),
                            (19, crowd.pose_uniform().as_entire_binding()),
                            (20, crowd.reaction_state().as_entire_binding()),
                            (21, crowd.seat_buffer().as_entire_binding()),
                            (22, self.far_sun.uniform.as_entire_binding()),
                            (23, wgpu::BindingResource::TextureView(&self.far_sun.view)),
                        ];
                        let atmosphere = &[
                            (0, main.uniform.as_entire_binding()),
                            (2, light_buf.as_entire_binding()),
                            (5, wgpu::BindingResource::TextureView(&shadow_v)),
                            (6, wgpu::BindingResource::Sampler(&self.shadow_samp)),
                            (7, wgpu::BindingResource::TextureView(&self.sky_view)),
                        ];
                        humans.draw_match(gpu, &mut enc, cam, vp, view_m, px_scale, light, &view_light.shadow_view_proj,
                            lamps, atmosphere, &hdr_v, &depth_v, None);
                        if let Some((qs, i)) = time { enc.write_timestamp(qs, i + 1); }
                        if vi == 0 {
                            if let Some(screens) = &self.live_screens {
                                let mut screens = screens.lock().unwrap();
                                if let Some(shot) = screens.cutaway.pending().filter(|s| s.seats.is_some()) {
                                    let timer = self.query.as_ref()
                                        .filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS))
                                        .map(|(qs,_,_)| { names.push("TV audience"); (qs,timestamp_pair(&mut ts)) });
                                    if let Some((qs,i)) = timer { enc.write_timestamp(qs,i); }
                                    let (cv,dv) = screens.begin_cutaway(gpu, &mut enc);
                                    let (vp,view) = shot.matrices();
                                    let focal = 0.5 * shot.size[1] as f32 / (0.5 * shot.camera.fov_y).tan();
                                    humans.draw_match(gpu,&mut enc,&shot.camera,vp,view,focal,light,&view_light.shadow_view_proj,
                                        lamps,atmosphere,cv,dv,shot.seats.as_ref());
                                    if let Some((qs,i)) = timer { enc.write_timestamp(qs,i+1); }
                                }
                            }
                        }
                    }
                    let far_grass = self.far_grass.as_ref().filter(|_|geometry_diagnostic.grass_enabled()).map(|grass| {
                        let time = self.query.as_ref().map(|(qs,_,_)| {
                            let i=timestamp_pair(&mut ts); names.push("far grass volume"); (qs,i)
                        });
                        grass.render(gpu,&mut enc,vi,(w,h),&self.voxel_scene_bind,
                            volume_view.as_ref().unwrap(),views.len()>1,time)
                    });
                    if let Some(forest)=&self.foliage_world {
                        let times=["world foliage integrate","world foliage composite"].map(|name|self.query.as_ref().map(|(qs,_,_)|{names.push(name);(qs,timestamp_pair(&mut ts))}));
                        forest.render(gpu,&mut enc,vi,(w,h),&self.forest_lighting_bind,volume_view.as_ref().unwrap(),&hdr_v,
                            &main.spatial_owners,&self.instance_groups.owners,times);
                    }
                    if let Some(forest) = &self.voxel_forest {
                        forest.render(gpu,&mut enc,vi,(w,h),&self.forest_lighting_bind,
                            volume_view.as_ref().unwrap(),&hdr_v,&main.foliage_selection,
                            up.motion.as_ref().filter(|_|motion_on && forest.has_temporal()).map(|motion|crate::voxel_forest::TemporalInputs {
                                previous_instances:motion.previous_instances(),snapshot_valid:motion.snapshot_valid()}),voxel_times.unwrap(),
                            crate::voxel_forest::Stage::Rest, self.voxel_surface.then_some((&vis_v, &depth_v)), &depth_v)?;
                    }
                    let mut vegetation_depth = None;
                    if let Some(grass) = self.grass.as_ref().filter(|_|geometry_diagnostic.grass_enabled()) {
                        let transition_times = self.query.as_ref().map(|(qs, _, _)| {
                            let i = timestamp_pair(&mut ts);
                            names.push("grass copy + nearest");
                            wgpu::RenderPassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }
                        });
                        let composite_times = self.query.as_ref().map(|(qs, _, _)| {
                            let i = timestamp_pair(&mut ts);
                            names.push("grass composite");
                            wgpu::RenderPassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }
                        });
                        vegetation_depth = Some(grass.render(gpu, &mut enc, vi, (w, h), &self.scene_bind, &[
                            (0, main.uniform.as_entire_binding()), (2, light_buf.as_entire_binding()),
                            (5, wgpu::BindingResource::TextureView(&shadow_v)),
                            (6, wgpu::BindingResource::Sampler(&self.shadow_samp)),
                            (7, wgpu::BindingResource::TextureView(&self.sky_view)),
                            (10, wgpu::BindingResource::TextureView(&self.heightfield)),
                            (11, gi_buf.as_entire_binding()),
                            (13, wgpu::BindingResource::TextureView(&density_view)),
                            (14, wgpu::BindingResource::Sampler(&self.density_sampler)),
                            (15, wgpu::BindingResource::TextureView(&near_view)),
                        ], &hdr_v, &depth, far_grass.as_ref(), transition_times, composite_times, motion_on, light.grass_reference));
                    }
                    if let Some(brick) = &self.meadow_brick_fixture {
                        if vi == 0 {
                            brick.renderer.set_view_count(views.len());
                        }
                        if vi == 0 && !brick.frozen {
                            let generation = brick.generation.fetch_add(1, std::sync::atomic::Ordering::Relaxed).checked_add(1)
                                .ok_or("brick fixture generation exhausted")?;
                            let times = crate::meadow_brick_field::PASS_NAMES.map(|name|self.query.as_ref().map(|(qs,_,_)| {
                                names.push(name); (qs,timestamp_pair(&mut ts))
                            }));
                            self.meadow.as_ref().unwrap().encode_brick_field(gpu, &mut enc,
                                &brick.field, &main.uniform, debug_options, generation, times)?;
                        }
                        let times = ["meadow brick tiles", "meadow brick integrate", "meadow brick composite"]
                            .map(|name|self.query.as_ref().map(|(qs,_,_)| {
                                names.push(name); (qs,timestamp_pair(&mut ts))
                            }));
                        brick.renderer.render(gpu,&mut enc,vi,(w,h),&self.voxel_scene_bind,
                            volume_view.as_ref().unwrap(),&hdr_v,
                            brick.generation.load(std::sync::atomic::Ordering::Relaxed),brick.lod_pixels,times)?;
                    }
                    if let Some(meadow) = view_meadow {
                        let times = ["meadow placement", "meadow render", "meadow aggregate placement",
                            "meadow aggregate depth", "meadow merge", "meadow composite",
                            "meadow visibility", "meadow resolve", "meadow aggregate material",
                            "meadow aggregate illumination"].map(|name|
                            self.query.as_ref().filter(|_| meadow.aggregate_enabled()
                                || !matches!(name, "meadow aggregate placement" | "meadow aggregate depth"
                                    | "meadow aggregate material" | "meadow aggregate illumination" | "meadow merge"))
                            .filter(|_| match name {
                                "meadow render" => !meadow.visibility_enabled(),
                                "meadow visibility" => meadow.visibility_enabled() && !meadow.skip_hidden_shade_enabled(),
                                "meadow placement" => !meadow.skip_hidden_shade_enabled(),
                                "meadow resolve" => meadow.visibility_enabled(),
                                _ => true,
                            })
                            .map(|(qs,_,_)| {
                                names.push(name); (qs,timestamp_pair(&mut ts))
                            }));
                        if let (Some((_, depth)), Some((_, material)), Some((_, illumination))) = (times[3], times[8], times[9]) {
                            timing_envelopes.push(crate::gpu_profile::Envelope {
                                name: "meadow aggregate render", children: [depth, material, illumination],
                            });
                        }
                        meadow.render(gpu, &mut enc, vi, (w,h), &self.scene_bind, &meadow_bindings, &hdr_v, &depth, times, dlss_on, debug_options)?;
                        vegetation_depth = meadow.blend_depth(vi).or(vegetation_depth);
                    }
                    if vi == 0 && let Some(screens) = &self.live_screens {
                        let mut screens = screens.lock().unwrap();
                        if let Some(shot) = screens.cutaway.pending().filter(|s| s.seats.is_none()) {
                            // An ordinary colour camera has per-player visibility masks. The TV sees all players.
                            const TV_CLUSTERS: u32 = 32768;
                            let targets = self.broadcast_view.get_or_init(|| self.view_targets_capacity(gpu,"battle camera",TV_CLUSTERS,RasterPass::Broadcast,false));
                            let (vp,_) = shot.matrices();
                            let [w,h] = shot.size.map(|n| n as f32);
                            let focal = 0.5*h/(shot.camera.fov_y*0.5).tan();
                            let mut uniform = view_uniform(vp,shot.camera.pos,focal,[4.,shot.camera.near,0.,TV_CLUSTERS as f32],[w,h,1./w,1./h],cut);
                            let exposure = crate::auto_exposure::exposure(light.ev100);
                            uniform.lod_cams[0] = light.sun_dir.extend(light.sky_lux*exposure).to_array();
                            uniform.lod_cams[1] = (light.sun_color*light.sun_lux*exposure).extend(exposure).to_array();
                            gpu.queue.write_buffer(&targets.uniform,0,bytemuck::bytes_of(&uniform));
                            let timer = self.query.as_ref()
                                .filter(|_| gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS))
                                .map(|(qs,_,_)| { names.push("TV battle"); (qs,timestamp_pair(&mut ts)) });
                            if let Some((qs,i)) = timer { enc.write_timestamp(qs,i); }
                            let (cv,dv) = screens.begin_cutaway(gpu,&mut enc);
                            self.cull_and_raster(&mut enc,gpu,targets,Some(cv),dv,&mut ts,&mut names,"TV battle cull",RasterPass::Broadcast);
                            if let Some((qs,i)) = timer { enc.write_timestamp(qs,i+1); }
                        }
                    }
                    if let Some(hair) = &self.hair {
                        let timer = self.query.as_ref().filter(|_| gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS))
                            .map(|(qs,_,_)| { names.push("player hair"); (qs,timestamp_pair(&mut ts)) });
                        if let Some((qs,i))=timer { enc.write_timestamp(qs,i); }
                        hair.lock().unwrap().draw(gpu,&mut enc,vp,px_scale,vi,light.time,&[
                            (0, main.uniform.as_entire_binding()), (2, light_buf.as_entire_binding()),
                            (5, wgpu::BindingResource::TextureView(&shadow_v)), (6, wgpu::BindingResource::Sampler(&self.shadow_samp)),
                            (7, wgpu::BindingResource::TextureView(&self.sky_view)),
                        ],&hdr_v,&depth_v);
                        if let Some((qs,i))=timer { enc.write_timestamp(qs,i+1); }
                    }
                    if let Some(transparency) = self.transparency.as_ref().filter(|_|debug_options.transparency_enabled) {
                        // Taken only when it drew: a reserved pair nobody writes
                        // reads back as some pass of an earlier frame.
                        let t = self.query.as_ref().map(|(qs, _, _)| (qs, ts));
                        let drew = transparency.render(gpu, &mut enc, vi, cam, &self.scene_bind, &[
                            (0, main.uniform.as_entire_binding()), (2, light_buf.as_entire_binding()),
                            (5, wgpu::BindingResource::TextureView(&shadow_v)),
                            (6, wgpu::BindingResource::Sampler(&self.shadow_samp)),
                            (7, wgpu::BindingResource::TextureView(&self.sky_view)),
                            (10, wgpu::BindingResource::TextureView(&self.heightfield)),
                            (11, gi_buf.as_entire_binding()),
                            (13, wgpu::BindingResource::TextureView(&density_view)),
                            (14, wgpu::BindingResource::Sampler(&self.density_sampler)),
                            (15, wgpu::BindingResource::TextureView(&near_view)),
                            (27, wgpu::BindingResource::TextureView(&self.probes.view)),
                            // The froxel fog (froxel_fog.wgsl), read at each pane's depth.
                            (30, wgpu::BindingResource::TextureView(fog_shade[1])),
                        ], &hdr_v, &depth_v, vegetation_depth.as_ref(),
                            t.map(|(qs, i)| wgpu::RenderPassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }), motion_on,geometry_diagnostic.excluded_mask);
                        if drew && t.is_some() { timestamp_pair(&mut ts); names.push("transparency"); }
                    }
                    far_motion_layer = far_grass;
                }
            }
            cpu.mark("view shade and layers");
            let motion_output = if up.motion.is_some() {
                let grass_motion = self.grass.as_ref().filter(|_|geometry_diagnostic.grass_enabled()).and_then(|g| g.motion_layer(vi));
                let glass_motion = self.transparency.as_ref().filter(|_|debug_options.transparency_enabled).and_then(|t| t.motion_layer(vi));
                let voxel_motion = self.voxel_forest.as_ref().and_then(|v|v.motion_layer(vi));
                let meadow_motion = view_meadow.and_then(|g| g.motion_layer(vi));
                let motion_time = self.query.as_ref().map(|(qs, _, _)| {
                    names.push("motion vectors"); (qs, timestamp_pair(&mut ts))
                });
                let motion = up.motion.as_ref().unwrap().render(gpu, &mut enc, vi,
                    crate::motion::MotionView { key: vi as u64, size: (w, h),
                        inverse_jittered_view_proj: vp.inverse(), view_proj: camera.view_projection,
                        camera: cam.pos, reset: vi >= kept, split: views.len() > 1,
                        grass_detail: self.grass_detail },
                    crate::motion::MotionInputs { opaque_depth: &depth_v, visibility: &vis_v,
                        visible: &main.visible, grass: grass_motion.as_ref(), transparency: glass_motion.as_ref(),
                        far_grass: far_motion_layer.as_ref().map(|layer| (&layer.color, &layer.distance)),
                        voxel:voxel_motion.as_ref().map(|(color,reprojection)|(color,reprojection)),
                        meadow:meadow_motion.as_ref().map(|(color,reprojection)|(color,reprojection)) }, motion_time)?;
                Some(motion)
            } else {None};
            // TAA after the motion vectors it reprojects with.
            if let (Some((src, dst, u)), Some(motion)) = (taa_pass.as_ref(), motion_output.as_ref()) {
                let vectors = motion.vectors.create_view(&Default::default());
                let bias = motion.bias.create_view(&Default::default());
                let bind = resources.taa.get(gpu, &self.taa_layout, "cached TAA view", &[
                    (0, wgpu::BindingResource::TextureView(&hdr_v)),
                    (1, wgpu::BindingResource::TextureView(&depth_v)),
                    (2, wgpu::BindingResource::TextureView(src)),
                    (3, wgpu::BindingResource::TextureView(dst)),
                    (4, u.as_entire_binding()),
                    (5, wgpu::BindingResource::Sampler(&self.clamp_samp)),
                    (6, wgpu::BindingResource::TextureView(&vectors)),
                    (7, wgpu::BindingResource::TextureView(&bias)),
                ]);
                let t = self.query.as_ref().map(|(qs, _, _)| { names.push("taa"); (qs, timestamp_pair(&mut ts)) });
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("taa"),
                    timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }) });
                pass.set_bind_group(0, &bind, &[]);
                pass.set_pipeline(&self.taa);
                pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
            }
            let resolved = if let Some(portable) = up.portable.as_mut() {
                let motion=motion_output.as_ref().unwrap();
                let time = self.query.as_ref().map(|(qs, _, _)| { names.push("temporal upscale"); (qs, timestamp_pair(&mut ts)) });
                // Same jitter as DLSS; the shader takes where each render
                // pixel sampled, which is opposite to how far geometry moved.
                let exposure_state = auto_exposure.and_then(|_| self.auto_exposure.previous_state(vi));
                portable.evaluate(gpu, &mut enc, vi, (w, h), (view.w, view.h), crate::temporal_upscale::Inputs {
                    color: &hdr, depth: &motion.depth, motion: &motion.vectors, bias: &motion.bias,
                    jitter: [jx, -jy], reset: motion.reset, exposure, min_blend: light.taa_blend, clip_gamma: light.taa_gamma,
                    exposure_state: exposure_state.as_ref() }, time)?
            } else if dlss_on {
                let motion=motion_output.as_ref().unwrap();
                let dlss_time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| {
                    names.push("dlss"); (qs, timestamp_pair(&mut ts))
                });
                if let Some((qs, i)) = dlss_time { enc.write_timestamp(qs, i); }
                let mut native = Vec::new();
                let result = up.backend.as_mut().unwrap().evaluate(gpu, &mut enc, &mut native, vi, mode,
                    (w, h), (view.w, view.h), crate::dlss::Inputs {
                        color: &hdr, depth: &motion.depth, motion: &motion.vectors, bias: Some(&motion.bias),
                        // Projection Z offsets move geometry by (-jx,+jy) pixels.
                        jitter: [-jx, jy], reset: motion.reset, exposure,
                        frame_time_ms: f32::from_bits(self.frame_time_ms.load(std::sync::atomic::Ordering::Relaxed)),
                    })?;
                for buffer in native { segments.push(buffer); }
                if let Some((qs, i)) = dlss_time { enc.write_timestamp(qs, i + 1); }
                result
            } else if taa_on {
                let hh = hist.as_ref().unwrap(); hh.tex[hh.cur].clone()
            } else {
                // Keep this frame's lit image for next frame's reflections
                // (the shade pass above has read the old copy already).
                if plain_trace && let Some(hh) = hist.as_mut().filter(|hh| hh.size == (w, h)) {
                    enc.copy_texture_to_texture(hdr.as_image_copy(), hh.tex[hh.cur].as_image_copy(), wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
                    hh.prev_view_proj = camera.view_projection;
                }
                hdr.clone()
            };
            if vi == 0 && let Some(c) = capture.as_mut() {
                c.exposure = exposure;
                c.copy(gpu, &mut enc, "color", &hdr)?;
                if let Some(motion) = motion_output.as_ref() {
                    c.copy(gpu, &mut enc, "depth", &motion.depth)?;
                    c.copy(gpu, &mut enc, "motion", &motion.vectors)?;
                    c.copy(gpu, &mut enc, "bias", &motion.bias)?;
                }
                c.copy(gpu, &mut enc, "resolved", &resolved)?;
                self.temporal_capture.lock().unwrap().1 = capture.take();
            }
            cpu.mark("view temporal");
            // Compose after temporal reconstruction into a separate output.
            // Never write heat/smoke back into TAA or DLSS history.
            // Blast effects (fire, smoke, embers, heat) over the resolved HDR:
            // here, or after the sprites and GPU particles (Graphics::fx_over_sprites).
            macro_rules! blast_fx { ($resolved:expr, $sky:expr) => {{ let resolved = $resolved; {
                let mut fx = self.fx.0.lock().unwrap();
                match fx.as_mut() {
                    Some(fx) => {
                        let white = ((light.sun_lux * light.sun_dir.y.max(0.0) + light.sky_lux) / std::f32::consts::PI)
                            .max(light.fx_white_floor.max(0.0) * 1.2 * 2f32.powf(light.ev100));
                        let time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| { names.push("fx"); (qs, timestamp_pair(&mut ts)) });
                        if let Some((qs, i)) = time { enc.write_timestamp(qs, i); }
                        let out = fx.render(gpu, &mut enc, vi, &resolved, &depth_v, *cam, view_m, camera.view_projection, vp, white, light, Vec3::from_slice(&self.sky_sh[0][..3]) * 0.282095, self.sky_horizon, camera_sun_visibility[vi], Some((&shadow_v, svp)), $sky)?;
                        if let Some((qs, i)) = time { enc.write_timestamp(qs, i + 1); }
                        out
                    }
                    None => None,
                }
            } }} }
            // Compose the weather over the opaque scene first. Transparent effects
            // sample the resulting cloud volume at their own depth.
            let (resolved, fx_sky) = match sky_volume.as_ref() {
                Some(settings) => {
                    let time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| { names.push("sky volume"); (qs, timestamp_pair(&mut ts)) });
                    if let Some((qs, i)) = time { enc.write_timestamp(qs, i); }
                    let out = self.sky_volume.render(gpu, &mut enc, settings, crate::sky_volume::ViewInput { index: vi, input: &resolved,
                        depth: &depth_v, depth_size: (w, h), camera: cam.pos, depth_vp: vp, view_proj: camera.view_projection, light, reset: vi >= kept,
                        canopy: (&density_view, &self.density_sampler, &gi_buf) })?;
                    if let Some((qs, i)) = time { enc.write_timestamp(qs, i + 1); }
                    (out.0, Some(out.1))
                }
                None => (resolved, None),
            };
            let fx_output = if self.fx_over_sprites { None } else { blast_fx!(&resolved, fx_sky.as_ref()) };
            let resolved = fx_output.unwrap_or(resolved);
            // Opt-in in-scattering from local lights, into a separate output.
            let resolved = match light.volumetric.as_ref() {
                Some(medium) => {
                    let time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| { names.push("volumetric"); (qs, timestamp_pair(&mut ts)) });
                    if let Some((qs, i)) = time { enc.write_timestamp(qs, i); }
                    let out = self.volumetric.render(gpu, &mut enc, medium, crate::volumetric::ViewInput { index: vi, input: &resolved,
                        depth: &depth_v, depth_size: (w, h), camera: cam.pos, near: cam.near, depth_vp: vp,
                        sun: (light.sun_dir, light.sun_color * light.sun_lux), light_shapes: &self.light_shapes.view })?;
                    if let Some((qs, i)) = time { enc.write_timestamp(qs, i + 1); }
                    out.unwrap_or(resolved)
                }
                None => resolved,
            };

            // Opt-in sharp effects: blur the moving world first. Sprite pixels
            // have no rigid-object velocities and otherwise inherit the road's,
            // producing multiple faded copies of one-frame electrical arcs.
            let resolved = if self.sharp_sprites {
                match (blur.as_ref(),motion_output.as_ref()) {
                    (Some(blur),Some(motion)) => {
                        let enabled=!motion.reset && blur.settings.get(vi).is_some_and(|s|s.scale()>0. && s.max_pixels>0.);
                        let times=self.query.as_ref().filter(|_|enabled).map(|(qs,_,_)|{names.push("motion blur");(qs,timestamp_pair(&mut ts))});
                        blur.render(gpu,&mut enc,vi,&resolved,motion,times)
                    },
                    _=>resolved,
                }
            }else{resolved};
            // Sprites (characters, tags, prompts) over the resolved HDR.
            let sprite_output = {
                let mut sprites = self.sprites.0.lock().unwrap();
                match sprites.as_mut() {
                    Some(sprites) => {
                        let time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| { names.push("sprites"); (qs, timestamp_pair(&mut ts)) });
                        if let Some((qs, i)) = time { enc.write_timestamp(qs, i); }
                        let out = sprites.render(gpu, &mut enc, vi, &resolved, &depth_v, *cam, view_m, camera.view_projection, vp)?;
                        if let Some((qs, i)) = time { enc.write_timestamp(qs, i + 1); }
                        out
                    }
                    None => None,
                }
            };
            // GPU particles (sparks, embers, dust): into the sprites' disposable
            // output when there is one, otherwise into their own copy.
            let reusable = sprite_output.is_some();
            let resolved = sprite_output.unwrap_or(resolved);
            let particle_draw = {
                let mut particles = self.gpu_particles.0.lock().unwrap();
                match particles.as_mut() {
                    Some(particles) => {
                        let time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| { names.push("gpu particles"); (qs, timestamp_pair(&mut ts)) });
                        if let Some((qs, i)) = time { enc.write_timestamp(qs, i); }
                        let out = particles.render(gpu, &mut enc, vi, &resolved, reusable, &depth_v, *cam, camera.view_projection, vp, light)?;
                        if let Some((qs, i)) = time { enc.write_timestamp(qs, i + 1); }
                        out
                    }
                    None => None,
                }
            };
            let resolved = particle_draw.unwrap_or(resolved);
            let resolved = if self.fx_over_sprites { blast_fx!(&resolved, fx_sky.as_ref()).unwrap_or(resolved) } else { resolved };
            let exhaust_output = if debug_options.exhaust_enabled {
                let exhaust_time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| {
                    names.push("exhaust"); (qs, timestamp_pair(&mut ts))
                });
                if let Some((qs, i)) = exhaust_time { enc.write_timestamp(qs, i); }
                let output = self.exhaust.render(gpu, &mut enc, vi, &resolved, &depth_v,
                    *cam, camera.view_projection, vp, light, None)?;
                if let Some((qs, i)) = exhaust_time { enc.write_timestamp(qs, i + 1); }
                output
            } else { None };
            // Reuse disposable exhaust output; a particle-only frame takes one
            // copy instead. Neither path writes to native/DLSS temporal history.
            let particle_output = if debug_options.wheel_particles_enabled {
                let particles_time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| {
                    names.push("wheel particles"); (qs, timestamp_pair(&mut ts))
                });
                if let Some((qs, i)) = particles_time { enc.write_timestamp(qs, i); }
                let output = self.wheel_particles.render(gpu, &mut enc, vi,
                    exhaust_output.as_ref().unwrap_or(&resolved), exhaust_output.is_some(),
                    &depth_v, *cam, camera.view_projection, vp, light, crate::wheel_particles::Shadows {
                        far: &shadow_v, near: &near_layer0, sampler: &self.shadow_samp,
                        far_vp: Mat4::from_cols_array_2d(&view_light.shadow_view_proj),
                        near_vp: Mat4::from_cols_array_2d(&view_light.near_shadow_view_proj),
                        far_texel: view_light.sky[3], near_texel: view_light.near_shadow[0],
                        near_enabled: view_light.near_shadow[2] > 0.5,
                    })?;
                if let Some((qs, i)) = particles_time { enc.write_timestamp(qs, i + 1); }
                output
            } else { None };
            let result=particle_output.as_ref().or(exhaust_output.as_ref()).unwrap_or(&resolved);
            let blurred=match (blur.as_ref(),motion_output.as_ref()) {
                (Some(blur),Some(motion)) if !self.sharp_sprites => {
                    let enabled=!motion.reset && blur.settings.get(vi).is_some_and(|s|s.scale()>0. && s.max_pixels>0.);
                    let times=self.query.as_ref().filter(|_|enabled).map(|(qs,_,_)|{names.push("motion blur");(qs,timestamp_pair(&mut ts))});
                    Some(blur.render(gpu,&mut enc,vi,result,motion,times))
                },
                _=>None,
            };
            let result=blurred.as_ref().unwrap_or(result);
            // Opt-in lens blur from this view's depth, before metering and bloom
            // so out-of-focus highlights bloom as soft discs.
            let focused=dof.as_ref().filter(|d|d.active(vi)).and_then(|d|{
                let times=self.query.as_ref().map(|(qs,_,_)|{names.push("depth of field");(qs,timestamp_pair(&mut ts))});
                d.render(gpu,&mut enc,vi,result,&depth_v,cam,times)
            });
            let result=focused.as_ref().unwrap_or(result);

            // Extract the actual final HDR, including lens emission and exhaust,
            // after temporal reconstruction. Every view owns separate targets.
            // Meter that same final HDR; tone and bloom then use the result.
            let exposure_state = match &auto_exposure {
                Some(settings) => {
                    let time=self.query.as_ref().map(|(qs,_,_)|{names.push("auto exposure");(qs,timestamp_pair(&mut ts))});
                    let state = self.auto_exposure.meter(gpu, &mut enc, vi, result, settings, manual_ev100, exposure_dt, time);
                    enc.copy_buffer_to_buffer(&state, 0, &tone_buf, std::mem::offset_of!(ToneUniform, exposure) as u64, 4);
                    Some(state)
                }
                None => { self.auto_exposure.idle(vi); None }
            };
            let bloom_view=if bloom_on {
                let time=self.query.as_ref().map(|(qs,_,_)|{names.push("bloom");(qs,timestamp_pair(&mut ts))});
                self.bloom.render(gpu,&mut enc,vi,result,exposure,exposure_state.as_ref(),debug_options.bloom_threshold.min(light.bloom_threshold.clamp(0.0,16.0)),debug_options.bloom_rounds.max(light.bloom_rounds.clamp(1,crate::bloom::MAX_ROUNDS)),debug_options.bloom_screen,time)
            }else{self.bloom.disabled_view()};
            let result_view = resources.result.get(result);
            let tone_bind = resources.tone.get(gpu, &self.tone_layout, "cached tone view", &[
                (0, wgpu::BindingResource::TextureView(&result_view)),
                (1, wgpu::BindingResource::TextureView(&ldr_v)), (2, tone_buf.as_entire_binding()),
                (3,wgpu::BindingResource::TextureView(&bloom_view)),(4,wgpu::BindingResource::Sampler(&self.bloom.sampler)),(5,wgpu::BindingResource::TextureView(&depth_v)),(6,wgpu::BindingResource::TextureView(&hdr_out_v)),
                (7, wgpu::BindingResource::TextureView(&vis_v)), (8, main.visible.as_entire_binding())]);
            let t = self.query.as_ref().map(|(qs, _, _)| {
                names.push("tonemap"); (qs, timestamp_pair(&mut ts))
            });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("tonemap resolved output"),
                    timestamp_writes: t.map(|(qs, i)| wgpu::ComputePassTimestampWrites {
                        query_set: qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) }) });
                pass.set_pipeline(&self.tone);
                pass.set_bind_group(0, &tone_bind, &[]);
                pass.dispatch_workgroups(view.w.div_ceil(8), view.h.div_ceil(8), 1);
            }
            if vi == 0 { probe_ctx = Some((light_buf.clone(), shadow_v.clone(), near_view.clone(), density_view.clone(), gi_u)); }
            keep.push((main, vis, depth, hdr));
            timing_views.push((vi as u32, timing_start..names.len()));
            cpu.mark("view effects, bloom, tonemap");
        }
        if let (Some(job), Some((lb, sv, nv, dv, gi))) = ((!self.simple_lighting && probes_on).then(|| self.probes.next()).flatten(), probe_ctx.as_ref()) {
            self.render_probe_face(gpu, &mut enc, &job, light, lb, sv, nv, dv, *gi, geometry_diagnostic.excluded_mask as f32, &mut ts, &mut names);
        }
        if let Some(motion) = &up.motion { motion.finish_frame(&mut enc); }
        let exposure_mirrored = auto_exposure.is_some() && self.auto_exposure.copy_for_cpu(&mut enc, views.len());
        // Every view has finished sampling the albedo array. Update shared
        // displays now for the NEXT frame, before app HUD/UI is composed.
        if let Some(screens) = &self.live_screens {
            let mut screens = screens.lock().unwrap();
            if screens.due(views, &ldr) {
                let screen_time = self.query.as_ref().filter(|_|gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)).map(|(qs, _, _)| {
                    names.push("live screens"); (qs, timestamp_pair(&mut ts))
                });
                if let Some((qs, i)) = screen_time { enc.write_timestamp(qs, i); }
                screens.encode(gpu, &mut enc, &ldr, views);
                if let Some((qs, i)) = screen_time { enc.write_timestamp(qs, i + 1); }
                cpu.mark("live screens");
            }
        }
        // One shared previous wind state, advanced only after every view has
        // encoded both meadow color and motion for this rendered frame.
        if let Some(meadow) = &self.meadow { meadow.finish_frame(); }
        up.layout = view_layout;
        up.status = crate::upscale::UpscaleStatus { mode, views: upscale_views };
        let upscale_status = up.status.clone();
        drop(up);
        drop(histories);
        drop(canopies);
        // Resolve once after every native/DLSS segment. The queued copy owns a
        // free ring slot; a full ring skips this sample instead of stalling.
        let timing_specs = crate::gpu_profile::describe_passes(&names, &timing_views, &timing_envelopes)
            .map_err(|()| "invalid submitted-frame GPU timing layout")?;
        let async_ticket = self.async_gpu_profile.lock().unwrap().reserve(
            profile_context, &timing_specs, ts, f64::from(gpu.queue.get_timestamp_period()));
        if let (Some(ticket), Some((qs, resolve, _))) = (&async_ticket, &self.query) {
            enc.resolve_query_set(qs, 0..ticket.query_count, resolve, 0);
            enc.copy_buffer_to_buffer(resolve, 0, &ticket.read, 0, u64::from(ticket.query_count) * 8);
        }
        // Cache updates always validate their raw visible count. The opt-in
        // page path checks a bounded asynchronous copy on a later frame;
        // captures, metrics and legacy far-sun updates keep their explicit wait.
        let mut solar_passes=Vec::new();
        let solar_record=|name,view_index,target:&ViewTargets,grouped|crate::shadow_diagnostics::Pass {
            name,view_index,counter:target.counter.clone(),visible:target.visible.clone(),
            capacity:(target.visible.size()/8)as u32,grouped};
        if draw_main_sun {
            solar_passes.push(solar_record(if static_sun.is_some(){"dynamic_sun"}else{"shared_sun"},None,&shadow_t,
                self.instance_groups.sun_enabled&&static_sun.is_none()));
        }
        if draw_static_sun {if let Some(target)=static_targets.as_ref() {
            solar_passes.push(solar_record("static_sun",None,target,false));
        }}
        if near_enabled {for (index,near) in near_shadows.iter().take(views.len()).enumerate() {
            solar_passes.push(solar_record("near_sun",Some(index),&near.targets,self.instance_groups.sun_enabled));
        }}
        let lamp_passes=headlight_targets.iter().take(headlights.len()).enumerate()
            .map(|(index,target)|solar_record("headlight",Some(index),target,self.instance_groups.headlight_enabled)).collect();
        // A far-sun redraw validates its visible count asynchronously too,
        // when a validation batch is free (the far map and pages exclude each other).
        let async_far=far_updated && async_pages && shadow_validation.as_ref().is_some_and(|v|v.available())
            && page_plan.updates.is_empty() && far_targets.is_some();
        if readback==Readback::None && (!far_updated || async_far) && (page_plan.updates.is_empty() || async_pages) {
            cpu.mark("diagnostics");
            let page_validation=if page_plan.updates.is_empty() && !async_far {None}else{
                let mut pages:Vec<_>=page_plan.updates.iter().zip(page_targets.iter())
                    .map(|(page,(_,target))|(page.layer,page.capacity,&target.counter)).collect();
                if async_far {pages.push((crate::shadow_validation::FAR_SUN,self.far_sun.capacity,&far_targets.as_ref().unwrap().counter));}
                Some(shadow_validation.as_mut().unwrap().encode(gpu,&mut enc,&pages)
                    .ok_or("foliage page validation queue unexpectedly full")?)
            };
            gpu.submit(segments.finish(enc));
            if exposure_mirrored { self.auto_exposure.submitted(); }
            cpu.mark("submit");
            if let Some(ticket)=page_validation {shadow_validation.as_mut().unwrap().submitted(ticket);}
            if far_updated {self.far_sun.submitted();}
            *self.sun_diagnostics.lock().unwrap()=crate::shadow_diagnostics::State {context:Some(profile_context),passes:solar_passes};
            *self.headlight_diagnostics.lock().unwrap()=crate::shadow_diagnostics::State {context:Some(profile_context),passes:lamp_passes};
            if let Some(meadow) = &self.meadow { meadow.group_cache_submitted(); }
            if draw_main_sun { cache.as_mut().unwrap().content.submitted(); }
            if let (Some(split),Some(plan)) = (static_sun.as_mut(),static_plan) { split.submitted(plan); if still_strip.is_some() {split.ahead_submitted();} }
            color_diagnostics.submitted(profile_context, views, &keep,self.geometry_diagnostics.owners());
            if let Some(ticket) = async_ticket { ticket.submitted(); }
            // The ordered queue renders/clears every pending page before any
            // view samples it. Submission commits cache reuse; asynchronous
            // counter failure is a render error on the next completed poll.
            if sun_needed { self.foliage_sun_pages.submitted(&page_plan); }
            return Ok((ldr, Vec::new(), split_stats));
        }
        cpu.mark("diagnostics (slow path)");
        let near_count = if near_enabled { views.len().min(near_shadows.len()) } else { 0 };
        let far_counter_index=views.len()+1+near_count+headlights.len();
        let page_counter_index=far_counter_index+usize::from(self.far_sun.enabled);
        let static_counter_index=page_counter_index+page_plan.updates.len();
        let counters = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16 * (static_counter_index+usize::from(static_sun.is_some())) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        if sun_needed { enc.copy_buffer_to_buffer(&shadow_t.counter, 0, &counters, 0, 16); }
        if sun_needed {if let Some(target)=static_targets.as_ref() {
            enc.copy_buffer_to_buffer(&target.counter,0,&counters,16*static_counter_index as u64,16);
        }}
        for (k, (main, ..)) in keep.iter().enumerate() {
            enc.copy_buffer_to_buffer(&main.counter, 0, &counters, 16 * (k as u64 + 1), 16);
        }
        for (k, near) in near_shadows.iter().take(near_count).enumerate() {
            enc.copy_buffer_to_buffer(&near.targets.counter, 0, &counters, 16 * (views.len() as u64 + 1 + k as u64), 16);
        }
        for (k,target) in headlight_targets.iter().take(headlights.len()).enumerate() {
            enc.copy_buffer_to_buffer(&target.counter,0,&counters,16*(views.len()+1+near_count+k)as u64,16);
        }
        if let Some(target)=far_targets.as_ref().filter(|_| sun_needed){
            enc.copy_buffer_to_buffer(&target.counter,0,&counters,16*far_counter_index as u64,16);
        }
        for (index,(_,target)) in page_targets.iter().take(page_plan.updates.len()).enumerate() {
            enc.copy_buffer_to_buffer(&target.counter,0,&counters,16*(page_counter_index+index)as u64,16);
        }
        if let Some((qs, resolve, read)) = &self.query {
            if async_ticket.is_none() { enc.resolve_query_set(qs, 0..ts, resolve, 0); }
            enc.copy_buffer_to_buffer(resolve, 0, read, 0, 8 * ts as u64);
        }
        gpu.submit(segments.finish(enc));
        if exposure_mirrored { self.auto_exposure.submitted(); }
        *self.sun_diagnostics.lock().unwrap()=crate::shadow_diagnostics::State {context:Some(profile_context),passes:solar_passes};
        *self.headlight_diagnostics.lock().unwrap()=crate::shadow_diagnostics::State {context:Some(profile_context),passes:lamp_passes};
        if let Some(meadow) = &self.meadow { meadow.group_cache_submitted(); }
        if draw_main_sun { cache.as_mut().unwrap().content.submitted(); }
        if let (Some(split),Some(plan)) = (static_sun.as_mut(),static_plan) { split.submitted(plan); if still_strip.is_some() {split.ahead_submitted();} }
        color_diagnostics.submitted(profile_context, views, &keep,self.geometry_diagnostics.owners());
        if let Some(ticket) = async_ticket { ticket.submitted(); }
        if far_updated {self.far_sun.submitted();}
        if let Some(submission)=submitted {
            (submission.show)(&ldr)?;
            let mut enc=gpu.device.create_command_encoder(&Default::default());
            for (view,(target,ids,..)) in views.iter().zip(&keep) {
                submission.views.push(PendingVisibility::stage(gpu,&mut enc,view,ids,&target.visible));
            }
            gpu.submit([enc.finish()]);
        }
        let pixels = if readback==Readback::ImageAndMetrics { gpu.read_rgba8(&ldr) } else { Vec::new() };
        let mut stats = FrameStats {
            world_terrain_visibility:self.world_visibility.enabled,
            world_terrain_bytes:self.world_visibility.bytes,
            world_terrain_setup_cpu_ms:self.world_visibility.build_cpu_ms,
            far_sun_cache_updated:far_updated,
            far_sun_extent_m:far_projection.map_or(0.,|(p,_)|p.extent),
            far_sun_texel_m:far_projection.map_or(0.,|(p,_)|2.*p.extent/self.far_sun.size as f32),
            far_sun_lod_pixels:if self.far_sun.enabled && sun_needed{far_lod}else{0.},
            foliage_sun_requested_pages:page_plan.requested,
            foliage_sun_resident_pages:page_plan.resident,
            foliage_sun_missing_pages:page_plan.missing,
            foliage_sun_updated_pages:page_plan.updates.len()as u32,
            foliage_sun_prepare_cpu_ms:page_prepare_cpu_ms,
            foliage_sun_index_rebuilt:page_plan.cpu_index_rebuilt,
            foliage_sun_revision:page_plan.revision,
            foliage_sun_cache_bytes:self.foliage_sun_pages.bytes(),
            upscale: upscale_status,
            cluster_buckets: self.cluster_buckets,
            early_grass_cull: self.early_grass_cull,
            instance_broadphase: self.compact_cull.is_some() && !self.occlusion.enabled && !self.instance_groups.enabled,
            instance_groups: self.instance_groups.enabled,
            cluster_traversal:self.cluster_traversal.enabled,
            occlusion: self.occlusion.enabled,
            canopy_updated_levels,
            canopy_pitch_m,
            camera_sun_visibility,
            ..split_stats
        };
        if !picks.is_empty() || readback == Readback::Visibility {
            stats.picks.resize(picks.len(), None);
            for (view, (main, vis, ..)) in views.iter().zip(&keep) {
                let requested: Vec<_> = picks.iter().enumerate().filter_map(|(i, &(x,y))|
                    view.local_pixel(x,y).map(|(x,y)| (i,
                        ((x as u64 * vis.width() as u64) / view.w as u64) as u32,
                        ((y as u64 * vis.height() as u64) / view.h as u64) as u32))).collect();
                if requested.is_empty() && readback != Readback::Visibility { continue; }
                let ids = gpu.read_rgba8(vis);
                let vis_list = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: MAX_VISIBLE as u64 * 8, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
                let mut pick_encoder = gpu.device.create_command_encoder(&Default::default());
                pick_encoder.copy_buffer_to_buffer(&main.visible, 0, &vis_list, 0, MAX_VISIBLE as u64 * 8);
                gpu.submit([pick_encoder.finish()]);
                vis_list.slice(..).map_async(wgpu::MapMode::Read, |_| {});
                gpu.wait();
                {
                    let mapped = vis_list.slice(..).get_mapped_range().expect("visible list");
                    let list: &[u32] = bytemuck::cast_slice(&mapped);
                    if readback == Readback::Visibility {
                        let visible = VisibilityCapture::used_entries(&ids, bytemuck::cast_slice(&mapped))?;
                        stats.visibility.push(VisibilityCapture {
                            rect: [view.x, view.y, view.w, view.h], size: [vis.width(), vis.height()], ids, visible,
                        });
                        drop(mapped);
                        vis_list.unmap();
                        continue;
                    }
                    for (i,x,y) in requested {
                        let k = ((y * vis.width() + x) * 4) as usize;
                        let id = u32::from_le_bytes(ids[k..k + 4].try_into().unwrap());
                        // Picks here identify source triangles only. Voxel
                        // visibility carries bit 31 and is not a list index.
                        if id != u32::MAX && id & 0x80000000 == 0 {
                            stats.picks[i] = Some((list[(id >> 7) as usize * 2], list[(id >> 7) as usize * 2 + 1], id & 127));
                        }
                    }
                }
                vis_list.unmap();
            }
        }
        counters.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        if let Some((_, _, read)) = &self.query {
            read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        }
        gpu.wait();
        // An explicit diagnostic already waited for this queue. Validate all
        // earlier asynchronous page copies too, including a final capture.
        if let Some(state)=shadow_validation.as_mut() {state.drain(gpu)?;}
        {
            let c = counters.slice(..).get_mapped_range().expect("counters");
            let c: &[u32] = bytemuck::cast_slice(&c);
            let sc = cache.as_mut().unwrap();
            if sun_needed {
                // The GPU counter also covers a preceding no-readback frame;
                // the retained CPU counts alone can otherwise be stale.
                (sc.clusters, sc.triangles) = (c[0], c[1]);
                sc.submitted_vertices = c[2];
                stats.shadow_clusters = sc.clusters;
                stats.shadow_triangles = sc.triangles;
                stats.shadow_submitted_vertices = if draw_main_sun { sc.submitted_vertices as u64 } else { 0 };
                if static_sun.is_some() {
                    let offset=4*static_counter_index;
                    assert!(c[offset]<=self.shadow_capacity,"static sun visible-cluster capacity exceeded");
                    assert!(c[0]<=MAX_VISIBLE,"dynamic sun visible-cluster capacity exceeded");
                    stats.static_sun_clusters=c[offset]; stats.static_sun_triangles=c[offset+1];
                    stats.static_sun_submitted_vertices=if draw_static_sun {u64::from(c[offset+2])}else{0};
                    stats.dynamic_sun_clusters=c[0]; stats.dynamic_sun_triangles=c[1];
                    stats.shadow_clusters+=stats.static_sun_clusters;
                    stats.shadow_triangles+=stats.static_sun_triangles;
                    stats.shadow_submitted_vertices+=stats.static_sun_submitted_vertices;
                }
            }
            for k in 0..views.len() {
                assert!(c[4 * (k + 1)] <= MAX_VISIBLE, "main visible-cluster capacity exceeded");
                stats.clusters += c[4 * (k + 1)];
                stats.triangles += c[4 * (k + 1) + 1];
                stats.submitted_vertices += c[4 * (k + 1) + 2] as u64;
                stats.early_grass_rejects += c[4 * (k + 1) + 3] as u64;
            }
            if let Some(transparency) = self.transparency.as_ref().filter(|_|debug_options.transparency_enabled) {
                stats.triangles += transparency.triangle_count() * views.len() as u32;
            }
            for k in 0..near_count {
                let offset = 4 * (views.len() + 1 + k);
                assert!(c[offset] <= self.shadow_capacity, "near shadow visible-cluster capacity exceeded");
                stats.near_shadow_clusters += c[offset];
                stats.near_shadow_triangles += c[offset + 1];
                stats.shadow_submitted_vertices += c[offset + 2] as u64;
            }
            stats.shadow_clusters += stats.near_shadow_clusters;
            for k in 0..headlights.len() {
                let offset=4*(views.len()+1+near_count+k);
                assert!(c[offset]<=self.shadow_capacity,"headlight shadow visible-cluster capacity exceeded");
                stats.shadow_clusters+=c[offset];stats.shadow_triangles+=c[offset+1];
                stats.shadow_submitted_vertices+=c[offset+2]as u64;
            }
            stats.shadow_triangles += stats.near_shadow_triangles;
            if self.far_sun.enabled && sun_needed {
                let offset=4*far_counter_index;
                assert!(c[offset]<=self.far_sun.capacity,"far sun visible-cluster capacity exceeded: {} > {}",c[offset],self.far_sun.capacity);
                stats.far_sun_clusters=c[offset];stats.far_sun_triangles=c[offset+1];
                stats.far_sun_submitted_vertices=if far_updated{c[offset+2]as u64}else{0};
                stats.shadow_clusters+=stats.far_sun_clusters;stats.shadow_triangles+=stats.far_sun_triangles;
                stats.shadow_submitted_vertices+=stats.far_sun_submitted_vertices;
            }
            for (index,page) in page_plan.updates.iter().enumerate() {
                let offset=4*(page_counter_index+index);
                if c[offset]>page.capacity {
                    return Err(format!("foliage page{} cluster capacity exceeded: {}>{}; cache update not committed",page.layer,c[offset],page.capacity));
                }
                stats.foliage_sun_clusters+=c[offset];stats.foliage_sun_triangles+=c[offset+1];
                stats.shadow_clusters+=c[offset];stats.shadow_triangles+=c[offset+1];
                stats.shadow_submitted_vertices+=c[offset+2]as u64;
            }
        }
        if sun_needed { self.foliage_sun_pages.submitted(&page_plan); }
        if let Some((_, _, read)) = &self.query {
            let sample = {
                let t = read.slice(..).get_mapped_range().expect("timestamps");
                let t: &[u64] = bytemuck::cast_slice(&t);
                let period = gpu.queue.get_timestamp_period() as f64;
                if ts == 0 { Ok(Vec::new()) } else {
                    crate::gpu_profile::decode_timestamps(profile_context, &timing_specs, ts, period, t)
                        .map(|sample| sample.gpu_ms)
                }
            };
            read.unmap();
            // Timings are diagnostics. Metal can report pairs that run backwards
            // when passes overlap; such a frame has no timings (never zeros),
            // but the frame itself is fine.
            stats.gpu_ms = sample.unwrap_or_default();
        }
        Ok((ldr, pixels, stats))
    }
}

/// A camera and where its picture goes in the output image.
#[derive(Clone, Copy, Debug)]
pub struct ViewRect {
    pub cam: Camera,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Godot's split-screen layout for `n` views in a `w` x `h` image: one,
/// side by side for two, a 2x2 grid for three or four, 4 px apart.
pub fn split_rects(n: usize, w: u32, h: u32) -> Vec<(u32, u32, u32, u32)> { split_rects_with(n, w, h, SplitLayout::Stacked) }

/// How two views share the screen; three and four always use quarters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitLayout {
    /// One above the other (wide views, for racing).
    #[default]
    Stacked,
    /// Left and right halves (tall views, for shooters).
    SideBySide,
}

/// [`split_rects`] with a choice of two-view layout.
pub fn split_rects_with(n: usize, w: u32, h: u32, layout: SplitLayout) -> Vec<(u32, u32, u32, u32)> {
    let gap = ((h as f32 * 4.0 / 1080.0).round() as u32).max(1).min(w.saturating_sub(2)).min(h.saturating_sub(2));
    match n {
        0 | 1 => vec![(0, 0, w, h)],
        2 if layout == SplitLayout::SideBySide => {
            let hw = (w - gap) / 2;
            vec![(0, 0, hw, h), (hw + gap, 0, w - hw - gap, h)]
        }
        2 => {
            let hh = (h - gap) / 2;
            vec![(0, 0, w, hh), (0, hh + gap, w, h - hh - gap)]
        }
        _ => {
            let (hw, hh) = ((w - gap) / 2, (h - gap) / 2);
            vec![(0, 0, hw, hh), (hw + gap, 0, w-hw-gap, hh), (0, hh + gap, hw, h-hh-gap), (hw + gap, hh + gap, w-hw-gap, h-hh-gap)].into_iter().take(n.min(4)).collect()
        }
    }
}

impl ViewRect {
    fn local_pixel(&self, x:u32, y:u32) -> Option<(u32,u32)> {
        let local=(x.checked_sub(self.x)?,y.checked_sub(self.y)?);
        (local.0<self.w && local.1<self.h).then_some(local)
    }
}

#[cfg(test)]
mod sky_tests {
    use super::{physical_backdrop, sky_sh, sky_sh_small, SkyBackdrop};
    use glam::Vec3;

    #[test]
    fn physical_backdrop_preserves_lut_centres_wraps_longitude_and_clamps_poles() {
        let source: Vec<_> = (0..128).flat_map(|y| {
            (0..256).map(move |x| [x as f32, y as f32, 0.5, 1.0])
        }).collect();
        let paint: SkyBackdrop = Box::new(|_, _, _, _, _, _| {});
        let (w, h, out) = physical_backdrop(256, 128, &source, &paint, Vec3::ONE, Vec3::Y);
        assert_eq!((w, h), (1280, 640));
        let at = |x: usize, y: usize| out[y * w as usize + x];
        for (i, &pixel) in source.iter().enumerate() {
            assert_eq!(at(5 * (i % 256) + 2, 5 * (i / 256) + 2), pixel);
        }
        assert!((at(0, 0)[0] - 102.0).abs() < 0.0001);
        assert!((at(1279, 639)[0] - 153.0).abs() < 0.0001);
        assert_eq!(at(0, 0)[1], 0.0);
        assert_eq!(at(1279, 639)[1], 127.0);
        assert!((at(3, 5)[1] - 0.6).abs() < 0.0001);
    }

    #[test]
    fn physical_backdrop_paints_only_the_upload_copy() {
        // A higher resolution bake already has sufficient angular detail.
        let source = vec![[2.0, 1.0, 0.25, 1.0]; 512 * 256];
        let lighting = sky_sh_small(512, 256, &source, 0.0, f32::MAX);
        let paint: SkyBackdrop = Box::new(move |w, h, pixels, rotation, horizon, sun| {
            assert_eq!((w, h), (512, 256));
            assert_eq!(rotation, 0.0);
            assert_eq!(horizon, lighting.1);
            assert_eq!(sun, Vec3::X);
            pixels.fill([0.0; 4]);
        });
        let (_, _, out) = physical_backdrop(512, 256, &source, &paint, lighting.1, Vec3::X);
        assert!(out.iter().all(|p| *p == [0.0; 4]));
        assert_eq!(lighting, sky_sh_small(512, 256, &source, 0.0, f32::MAX));
    }

    fn irradiance(sh:&[[f32;4];9],n:Vec3)->Vec3 {
        // Shader convention; expected values below are independent analytic
        // integrals of a constant sphere or a uniformly lit hemisphere.
        let s=|i:usize|Vec3::new(sh[i][0],sh[i][1],sh[i][2]);
        0.429043*s(8)*(n.x*n.x-n.y*n.y)+0.743125*s(6)*n.z*n.z+0.886227*s(0)-0.247708*s(6)
            +2.0*0.429043*(s(4)*n.x*n.y+s(7)*n.x*n.z+s(5)*n.y*n.z)
            +2.0*0.511664*(s(3)*n.x+s(1)*n.y+s(2)*n.z)
    }
    fn directions()->Vec<Vec3> {
        let mut result=vec![Vec3::X,-Vec3::X,Vec3::Y,-Vec3::Y,Vec3::Z,-Vec3::Z];
        for i in 0..128 {
            let y=1.0-2.0*(i as f32+0.5)/128.0;let angle=i as f32*2.3999631;
            let radius=(1.0-y*y).sqrt();result.push(Vec3::new(radius*angle.cos(),y,radius*angle.sin()));
        }
        result
    }
    #[test]
    fn constant_small_sky_is_pi_radiance_for_every_normal() {
        let source=[0.5,0.6,2.0,1.0];let expected=Vec3::new(0.5,0.6,1.2);
        for (w,h) in [(1,1),(2,1),(1,2),(3,2),(7,5),(16,8),(31,17),(32,16)] {
            for rotation in [-2.7f32,0.0,1.9] {
                let (sh,horizon)=sky_sh(w,h,&vec![source;(w*h)as usize],rotation,1.2);
                assert!((horizon-expected).abs().max_element()<1e-6,"{w}x{h} horizon");
                for n in directions() {
                    let e=irradiance(&sh,n);
                    assert!((e-expected*std::f32::consts::PI).abs().max_element()<8e-6,
                        "{w}x{h} rotation={rotation} n={n:?} irradiance={e:?}");
                }
                assert!(sh[1..].iter().all(|c|c[..3].iter().all(|v|v.abs()<1e-5)));
            }
        }
    }
    #[test]
    fn small_hemisphere_sky_keeps_orientation_and_finite_texel_extent() {
        let lit=[1.0,0.5,0.25,1.0];let dark=[0.0,0.0,0.0,1.0];let color=Vec3::new(1.0,0.5,0.25);
        for rotation in [-2.0f32,0.0,0.7,2.9] {
            let (vertical,horizon)=sky_sh(1,2,&[lit,dark],rotation,100.0);
            assert!((horizon-color*0.5).abs().max_element()<1e-6);
            let (horizontal,_)=sky_sh(2,1,&[lit,dark],rotation,100.0);
            let normal=Vec3::new(-rotation.cos(),0.0,rotation.sin());
            for n in directions() {
                for (sh,axis) in [(&vertical,Vec3::Y),(&horizontal,normal)] {
                    let expected=color*(std::f32::consts::FRAC_PI_2*(1.0+n.dot(axis)));
                    assert!((irradiance(sh,n)-expected).abs().max_element()<8e-6,
                        "rotation={rotation} normal={n:?} axis={axis:?}");
                }
            }
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::{split_rects, split_rects_with, SplitLayout, timestamp_pair, LightUniform, NEAR_SHADOW_EXTENT, NEAR_SHADOW_SIZE, TIMESTAMP_CAPACITY};
    #[test]
    fn sun_visibility_fast_path_preserves_diagnostics_and_invalid_inputs() {
        use super::sun_visibility_required as required;
        for lux in [0.0, -0.0, -1.0] {
            assert!(!required(true, lux, 0.0));
            assert!(required(false, lux, 0.0), "reference path must retain work");
            for debug in [1.0, 8.0, 9.0, 10.0, 15.0, 16.0, 17.0, 23.0, 24.0, 25.0] {
                assert!(required(true, lux, debug), "diagnostic {debug} lost its input");
            }
        }
        for lux in [f32::MIN_POSITIVE, 0.0001, 80_000.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(required(true, lux, 0.0), "do not threshold away a nonzero sun or hide invalid input");
        }
        assert!(required(true, 0.0, f32::NAN));
    }

    #[test]
    fn retained_shadow_content_rebuilds_after_motion_night_and_caster_setting_changes() {
        use super::ShadowContent;
        let projection = glam::Mat4::IDENTITY;
        let mut content = ShadowContent::pending(projection, 0.5, 2.0);
        assert!(!content.reusable(projection, 0.5, 2.0), "allocation is not rendered content");
        content.submitted();
        assert!(content.reusable(projection, 0.5, 2.0));
        assert!(!content.reusable(projection, 0.51, 2.0), "alpha changes alter tree coverage");
        assert!(!content.reusable(projection, 0.5, 3.0), "caster LOD changes alter depth");
        assert!(!content.reusable(glam::Mat4::from_translation(glam::Vec3::X), 0.5, 2.0));
        for reason in ["moving car", "branch wind", "zero-sun frame before dawn"] {
            content.invalidate();
            assert_eq!(content.view_proj, projection, "{reason}: allocation content metadata can remain resident");
            assert!(!content.reusable(projection, 0.5, 2.0), "{reason}: retained storage must not imply valid depth");
            content = ShadowContent::pending(projection, 0.5, 2.0);
            assert!(!content.reusable(projection, 0.5, 2.0), "an unsubmitted frame must retry");
            content.submitted();
            assert!(content.reusable(projection, 0.5, 2.0));
        }
    }

    #[test]
    fn zero_sun_guard_returns_before_shared_direct_visibility_queries() {
        // Inspect composed WGSL, not an isolated replacement shader. An early
        // guard must precede any texture/world query in both public helpers.
        let source = format!("{}\n{}", include_str!("shaders/virtual_member.wgsl"), crate::shaders::SHARED_NAMES.map(crate::shaders::built_in).join("\n"));
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        let function = |name: &str| module.functions.iter().find(|(_, f)| f.name.as_deref() == Some(name)).unwrap();
        let guard = function("sun_visibility_required").0;
        // shadow_at_surface only forwards to shadow_at_caster, which holds
        // the guard (shade.wgsl also calls shadow_at_caster directly).
        let caster = function("shadow_at_caster").0;
        let surface = function("shadow_at_surface").1;
        assert!(surface.body.iter().all(|s| match s {
            naga::Statement::Emit(_) | naga::Statement::Return { .. } => true,
            naga::Statement::Call { function, .. } => *function == caster,
            _ => false,
        }), "shadow_at_surface must only forward to shadow_at_caster");
        for name in ["shadow_at_caster", "grass_sun_transmittance_receiver"] {
            let f = module.functions.iter().find(|(_, f)| f.name.as_deref() == Some(name)).unwrap().1;
            let mut guard_result = None;
            let mut returned = false;
            for statement in f.body.iter() {
                match statement {
                    naga::Statement::Emit(_) => {},
                    naga::Statement::Call { function, result, .. } if guard_result.is_none() => {
                        assert_eq!(*function, guard, "{name} queried visibility before its guard");
                        guard_result = *result;
                    },
                    naga::Statement::If { condition, accept, .. } => {
                        let naga::Expression::Unary { op: naga::UnaryOperator::LogicalNot, expr } = f.expressions[*condition]
                            else { panic!("{name} must return when the visibility guard is false") };
                        assert_eq!(Some(expr), guard_result);
                        assert!(accept.iter().any(|s| matches!(s, naga::Statement::Return { value: Some(_) })));
                        returned = true;
                        break;
                    },
                    _ => panic!("{name} executed work before its zero-sun return"),
                }
            }
            assert!(returned, "{name} lost its early return");
        }
    }

    #[test]
    fn large_first_changes_only_camera_order_not_indirect_records_or_triangle_ids() {
        use super::{raster_bucket_order,RasterPass};
        for kind in [RasterPass::Color,RasterPass::Sun,RasterPass::SunStatic(10),RasterPass::SunStrip(10),RasterPass::SunDynamic(10),RasterPass::FarSun,RasterPass::FoliagePage,RasterPass::Headlight] {
            assert_eq!(raster_bucket_order(false,true,kind),[0]);
            assert_eq!(raster_bucket_order(true,false,kind),[0,1,2,3]);
            let order=raster_bucket_order(true,true,kind);
            if matches!(kind,RasterPass::Color) {assert_eq!(order,[3,2,1,0]);}
            else {assert_eq!(order,[0,1,2,3]);}
            // Record byte offset, vertex count, first_vertex and original
            // visibility slot must travel together regardless of draw order.
            let records=[(24u32,0u32,19u32,6u32),(96,384,7,31),(192,768,28,47),(384,1152,3,127)];
            let mut ids=Vec::new();let mut submitted=0;
            for &bucket in order {
                let offset=bucket*16;let (vertices,first,slot,triangles)=records[(offset/16)as usize];
                submitted+=vertices;
                for vertex in (0..vertices).step_by(3) {
                    let vi=first+vertex;
                    assert_eq!(vi/384,bucket as u32);
                    let tri=(vi%384)/3;
                    if tri<triangles {ids.push((slot<<7)|tri);}
                }
            }
            let mut expected:Vec<_>=records.iter().flat_map(|&(_,_,slot,triangles)|(0..triangles).map(move |tri|(slot<<7)|tri)).collect();
            ids.sort_unstable();expected.sort_unstable();
            assert_eq!(ids,expected);assert_eq!(submitted,696);
        }
    }
    #[test]
    fn sun_bounce_grid_matches_its_shader() {
        let source = include_str!("shaders/sun_bounce.wgsl");
        let [x, y, z] = super::SUN_BOUNCE_GRID;
        assert!(source.contains(&format!("vec3<u32>({x}u, {y}u, {z}u)")));
        assert!(source.contains(&format!("SUN_BOUNCE_CELLS: u32 = {}u", x * y * z)));
        assert_eq!(super::SUN_BOUNCE_BYTES, u64::from(x * y * z + x * y * z / 8) * 8);
        let mut light = super::Lighting::default();
        assert_eq!(light.sun_bounce, 0.0, "other scenes keep their light");
        light.set("sun_bounce=1.5").unwrap();
        assert_eq!(light.sun_bounce, 1.5);
        assert!(light.set("sun_bounce=-1").is_err());
    }

    #[test]
    fn camera_fog_cull_has_exact_linear_cutoff_and_no_exponential_approximation() {
        let mut light = super::Lighting::default();
        light.set("froxel_density=0.01").unwrap();
        assert_eq!(light.froxel_fog.unwrap().density, 0.01);
        assert!(light.set("froxel_density=-1").is_err());
        light.set("froxel_fog=0").unwrap();
        assert!(light.froxel_fog.is_none());
        light.set("fog_culling=0").unwrap();
        assert_eq!(super::camera_fog_cull(&light),[0.0;4]);
        light.set("fog_culling=1").unwrap();
        assert!(light.set("fog_culling=0.5").is_err());
        for (start, end) in [(140.0f32, 750.0f32), (10.0, 10.0), (20.0, 2.0), (0.0, 0.0)] {
            light.fog_start=start;light.fog_end=end;light.fog_density=0.0;
            let config=super::camera_fog_cull(&light);
            let full=start+(end-start).max(1.0);
            assert_eq!(config[1],1.0); assert!(config[0] > full && config[0] < full+0.02);
            // Raising exponential density never moves the hard distance.
            light.fog_density=1000.0;
            assert_eq!(super::camera_fog_cull(&light),config);
        }
        // Infinite linear distance is the exponential-only case; its tail
        // never reaches exactly zero and must not invent a clipping radius.
        light.fog_start=0.0;light.fog_end=f32::INFINITY;
        assert_eq!(super::camera_fog_cull(&light),[0.0;4]);
        light.fog_end=750.0;
        for debug in [0.1,1.0,2.0,7.0,f32::NAN] {
            light.debug=debug;assert_eq!(super::camera_fog_cull(&light),[0.0;4]);
        }
        light.debug=0.0;
        for invalid in [-1.0,f32::NAN,f32::INFINITY] {
            light.fog_density=invalid;assert_eq!(super::camera_fog_cull(&light),[0.0;4]);
        }
    }

    #[test]
    fn finite_aerosol_layer_never_uses_legacy_radial_fog_cutoff() {
        let mut light=super::Lighting::default();
        for height in [220.0,1200.0] {for density in [0.0,0.0012,0.011] {
            light.fog_height_m=height;light.fog_density=density;
            light.fog_start=20.0;light.fog_end=190.0;
            assert_eq!(super::camera_fog_cull(&light),[0.0;4],"finite-height extinction is not a fully opaque sphere");
        }}
        assert!(light.set("fog_height_m=-1").is_err());
        assert!(light.set("fog_phase_g=1").is_err());
        light.set("fog_height_m=0").unwrap();
        assert_eq!(super::camera_fog_cull(&light)[1],1.0,"legacy opaque fog remains available");
    }
    #[test]
    fn camera_fog_cull_preserves_wind_bounds_and_independent_split_views() {
        use glam::Vec3;
        let light=super::Lighting::default();let config=super::camera_fog_cull(&light);
        let hidden=|camera:Vec3,center:Vec3,radius:f32| camera.distance(center)>config[0]+radius;
        // Expanded wind sphere reaches into visible air, although its root
        // and its resting bound are both completely behind the mist.
        let center=Vec3::X*(config[0]+12.0);
        assert!(hidden(Vec3::ZERO,center,10.0));
        assert!(!hidden(Vec3::ZERO,center,10.0+3.0));
        let cameras=[Vec3::ZERO,center-Vec3::X*100.0,center+Vec3::Z*1200.0,center+Vec3::Y*50.0];
        assert_eq!(cameras.map(|camera|hidden(camera,center,13.0)),[false,false,true,false]);
        for camera in cameras { for radius in [0.01,2.0,13.0,40.0] {
            if !hidden(camera,center,radius) {continue;}
            for y in -8..=8 { for x in 0..32 {
                let up=y as f32/8.0;let angle=x as f32*std::f32::consts::TAU/32.0;
                let ring=(1.0-up*up).sqrt();
                let p=center+Vec3::new(ring*angle.cos(),up,ring*angle.sin())*radius;
                let linear=((p.distance(camera)-light.fog_start)/(light.fog_end-light.fog_start).max(1.0)).clamp(0.0,1.0);
                assert_eq!(linear,1.0,"culled sphere contained a not-fully-fogged point");
            }}
        }}
    }
    #[test]
    fn explicit_fog_view_layout_leaves_every_shadow_view_disabled() {
        use glam::{Mat4,Vec3};
        assert_eq!(std::mem::size_of::<super::ViewUniform>(),400);
        assert_eq!(std::mem::offset_of!(super::ViewUniform,fog_cull),304);
        // cull.wgsl's View appends these; the other shaders stop before them.
        assert_eq!(std::mem::offset_of!(super::ViewUniform,lod_cams),320);
        assert_eq!(std::mem::offset_of!(super::ViewUniform,lod),384);
        for orthographic in [0.0,1.0] {
            let view=super::view_uniform(Mat4::IDENTITY,Vec3::ZERO,1.0,[1.0,0.1,orthographic,100.0],[1.0;4],0.5);
            assert_eq!(view.fog_cull,[0.0;4]);
            assert_eq!(view.lod,[0.0;4],"shadow distance LOD is off unless the shared sun map sets it");
        }
        // All consumers share the appended fields; no existing grass/alpha
        // parameter slot was repurposed for a camera-only optimisation, nor
        // for the shared sun map's distance LOD (lod_cams, lod).
        for source in [include_str!("shaders/cull.wgsl"),include_str!("shaders/raster.wgsl"),include_str!("shaders/surface_fog.wgsl")] {
            // The full composed shaders are separately validated. Here the
            // declaration itself is checked without their imported helpers.
            let view_source=source.split("struct View {").nth(1).unwrap().split("};").next().unwrap();
            let isolated=format!("struct View {{{view_source}}};");
            let module=naga::front::wgsl::parse_str(&isolated).unwrap();
            let view=module.types.iter().find(|(_,t)|t.name.as_deref()==Some("View")).unwrap().1;
            if let naga::TypeInner::Struct {members,span}= &view.inner {
                assert_eq!(*span,400);assert_eq!(members.last().unwrap().offset,384);
            } else {panic!("View is not a struct");}
        }
    }
    #[test]
    fn cull_fits_eight_storage_buffers_without_receiver_demand() {
        // The engine rule (browser.md): 8 storage buffers per stage. Receiver
        // demand is opt-in and adds the ninth.
        for (demand, limit) in [(false, 8), (true, 9)] {
            let source = super::cull_source_with(demand);
            let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
                .validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            let storage = module.global_variables.iter().filter(|(_, g)| g.binding.as_ref().is_some_and(|b| b.group < 2)
                && matches!(g.space, naga::AddressSpace::Storage { .. })).count();
            assert_eq!(storage, limit, "receiver demand {demand}");
        }
    }
    #[test]
    fn bucket_indirect_encoding_preserves_every_original_triangle_id() {
        let limits = [8u32, 32, 64, 128];
        // Includes every boundary, empty lists and capacity-truncated lists.
        let source: Vec<u32> = (1..=128).rev().chain([6, 8, 9, 32, 33, 64, 65, 128]).collect();
        for capacity in [0usize, 1, 7, 64, source.len()] {
            let visible = &source[..capacity];
            let mut buckets = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            for (slot, &triangles) in visible.iter().enumerate() {
                buckets[limits.iter().position(|&n| n >= triangles).unwrap()].push(slot as u32);
            }
            // Scatter order is deliberately reversed: original visibility IDs
            // must survive arbitrary compute scheduling and bucket draw order.
            for b in &mut buckets { b.reverse(); }
            let map: Vec<_> = buckets.iter().flatten().copied().collect();
            let mut first = 0;
            let mut actual = Vec::new();
            let mut submitted = 0;
            for bucket in 0..4usize {
                let first_vertex = bucket as u32 * 384;
                for ii in 0..buckets[bucket].len() {
                    for vertex in 0..limits[bucket] * 3 {
                        let vi = first_vertex + vertex;
                        assert_eq!((vi / 384) as usize, bucket);
                        let slot = map[first + ii];
                        let tri = (vi % 384) / 3;
                        if tri < visible[slot as usize] && vertex % 3 == 0 {
                            actual.push((slot << 7) | tri);
                        }
                    }
                }
                submitted += limits[bucket] as usize * 3 * buckets[bucket].len();
                first += buckets[bucket].len();
            }
            let mut expected: Vec<_> = visible.iter().enumerate().flat_map(|(slot, &n)|
                (0..n).map(move |tri| ((slot as u32) << 7) | tri)).collect();
            actual.sort_unstable(); expected.sort_unstable();
            assert_eq!(actual, expected);
            assert!(submitted <= visible.len() * 384);
            assert_eq!(map.len(), visible.len());
        }
        assert!((super::MAX_VISIBLE as u64) * 384 <= u32::MAX as u64);
        assert!((super::MAX_VISIBLE as u64) * 384 * 4 > u32::MAX as u64);
    }

    // The cull pipelines' override constants are code switches only, the
    // same for every scene on a device; per-scene numbers (the instance
    // count, cull_tables.rs vec4 1.w) are run-time words, so two games share
    // the cull pipelines (shader-sharing log, 9 December 2026).
    #[test]
    fn cull_overrides_are_code_switches_not_scene_data() {
        let source = super::cull_source();
        let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        let mut names: Vec<_> = module.overrides.iter().filter_map(|(_, o)| o.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["CLUSTER_BUCKETS", "EARLY_GRASS_CULL", "RASTER_SPLIT", "SMALL_CLUSTER_TRIANGLES", "VIRTUAL_PARALLEL", "VOXEL_FAR_M"]);
        assert!(source.contains("fn instance_count() -> u32 { return cull_tables[1].w; }"));
    }

    #[test]
    fn cull_and_raster_specialize_all_performance_switch_combinations() {
        let cull = super::cull_source();
        let raster = crate::grass::raster_source();
        for (src, entries) in [(&cull, vec![(naga::ShaderStage::Compute, "cull"),
            (naga::ShaderStage::Compute, "instance_broadphase"), (naga::ShaderStage::Compute, "instance_dispatch"),
            (naga::ShaderStage::Compute, "cull_compacted"),
            (naga::ShaderStage::Compute, "spatial_select"), (naga::ShaderStage::Compute, "spatial_dispatch"),
            (naga::ShaderStage::Compute, "sun_spatial_select"), (naga::ShaderStage::Compute, "headlight_spatial_select"),
            (naga::ShaderStage::Compute, "cull_spatial"),
            (naga::ShaderStage::Compute, "cull_cached_sun"), (naga::ShaderStage::Compute, "cull_spatial_cached_sun"),
            (naga::ShaderStage::Compute, "prepare_tree_phase"),
            (naga::ShaderStage::Compute, "finalize"), (naga::ShaderStage::Compute, "scatter")]),
            (&raster, vec![(naga::ShaderStage::Vertex, "vs")])] {
            let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
            let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
                .validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
            for buckets in [0.0, 1.0] {
                for early in [0.0, 1.0] {
                    let mut constants = naga::back::PipelineConstants::default();
                    constants.insert("CLUSTER_BUCKETS".into(), buckets);
                    if entries.len() > 1 { constants.insert("EARLY_GRASS_CULL".into(), early); constants.insert("RASTER_SPLIT".into(), buckets*early); }
                    for &entry in &entries {
                        naga::back::pipeline_constants::process_overrides(&module, &info, Some(entry), &constants)
                            .unwrap_or_else(|e| panic!("{entry:?}, buckets={buckets}, early={early}: {e}"));
                    }
                }
            }
        }
    }

    #[test]
    fn sun_terrain_error_cap_is_equal_in_world_units_without_changing_other_view_settings() {
        let make=|scale,threshold|super::view_uniform(glam::Mat4::IDENTITY,glam::Vec3::ZERO,scale,
            [threshold,1.0,1.0,1024.0],[2048.0;4],0.5);
        let mut far=make(4096.0/192.0,2.0);let mut near=make(super::NEAR_SHADOW_SIZE as f32/(2.0*super::NEAR_SHADOW_EXTENT),1.0);
        let old_far=far;let old_near=near;
        super::configure_sun_terrain_error(&mut far,true);
        super::configure_sun_terrain_error(&mut near,true);
        assert_eq!(far.params,old_far.params);assert_eq!(near.params,old_near.params);
        assert_eq!(far.fog_cull,[0.0,0.0,2.0*super::NEAR_SHADOW_EXTENT/super::NEAR_SHADOW_SIZE as f32,0.0]);assert_eq!(near.fog_cull,far.fog_cull);
        let threshold=|v:&super::ViewUniform|v.params[0].min(v.fog_cull[2]*v.cam[3]);
        assert_eq!(threshold(&far)/far.cam[3],threshold(&near)/near.cam[3]);
        // A representative parent/child hierarchy gets the identical cut at
        // both resolutions; source-only callers remain stricter (zero).
        for (own,parent) in [(0.0,0.01),(0.01,0.02),(0.02,0.08),(0.08,1e31)] {
            let keep=|v:&super::ViewUniform|own*v.cam[3]<=threshold(v) && parent*v.cam[3]>threshold(v);
            assert_eq!(keep(&far),keep(&near));
        }
        let mut exact=make(4096.0/192.0,0.0);super::configure_sun_terrain_error(&mut exact,true);
        assert_eq!(threshold(&exact),0.0);
        super::configure_sun_terrain_error(&mut far,false);
        assert_eq!(bytemuck::bytes_of(&far),bytemuck::bytes_of(&old_far));
        // Standard camera/headlight construction remains byte-identical.
        assert_eq!(make(40.0,1.0).fog_cull,[0.0;4]);
    }
    #[test]
    fn godot_split_layout_uses_one_4k_output() {
        assert_eq!(split_rects(2,3840,2160),vec![(0,0,3840,1076),(0,1084,3840,1076)]);
        assert_eq!(split_rects_with(2,3840,2160,SplitLayout::SideBySide),vec![(0,0,1916,2160),(1924,0,1916,2160)]);
        assert_eq!(split_rects(4,3840,2160),vec![(0,0,1916,1076),(1924,0,1916,1076),(0,1084,1916,1076),(1924,1084,1916,1076)]);
        let odd=split_rects(4,1921,1081);
        assert_eq!(odd[3].0+odd[3].2,1921);
        assert_eq!(odd[3].1+odd[3].3,1081);
        assert!(odd.iter().all(|r|r.2>0&&r.3>0&&r.0+r.2<=1921&&r.1+r.3<=1081));
    }

    #[test]
    fn four_views_with_near_maps_voxels_grass_transparency_and_taa_fit_timestamp_budget() {
        // Wind + branch poses + baked actors + shared far map: 5 passes,
        // plus two cull/raster passes for each of eight shared headlights.
        // Each view: canopy/filter, near cull/raster,
        // main cull/raster, shade, voxel tiles/integrate/composite,
        // far grass, grass transition/composite, transparency, TAA,
        // exhaust, wheel particles, tonemap: 18 intervals.
        let mut next = 0;
        for _ in 0..(5 + 8 * 2 + 4 * 18) { timestamp_pair(&mut next); }
        assert_eq!(next, 186);
        assert!(next <= TIMESTAMP_CAPACITY);
        // DLSS adds motion + reconstruction and replaces TAA, including the
        // supported fractional-voxel motion producer.
        next = 0;
        for _ in 0..(5 + 8 * 2 + 4 * 19) { timestamp_pair(&mut next); }
        assert_eq!(next, 194);
        assert!(next <= TIMESTAMP_CAPACITY);
        // Eight shared page updates, four compact owner passes and four grass
        // depth prepasses still fit the same bounded timestamp array.
        for _ in 0..(8 * 2 + 4 + 4) { timestamp_pair(&mut next); }
        assert_eq!(next, 242);
        assert!(next <= TIMESTAMP_CAPACITY);
        // Meadow placement, nearest blade rendering and composition are
        // separate intervals for each view, including four-player DLSS.
        for _ in 0..(4 * 3) { timestamp_pair(&mut next); }
        assert_eq!(next, 266);
        assert!(next <= TIMESTAMP_CAPACITY);
        // Two-phase tree camera culling replaces two intervals by five.
        // Conservatively retain the broadphase budget too although that
        // experiment is bypassed by the two-phase implementation.
        for _ in 0..(4*3) {timestamp_pair(&mut next);}
        assert_eq!(next,290);
        assert!(next<=TIMESTAMP_CAPACITY);
        // Far meadow generation, coverage accumulation and source/far merge
        // have independent intervals; no overlap with source/composite cost.
        for _ in 0..(4 * 3) { timestamp_pair(&mut next); }
        assert_eq!(next, 314);
        assert!(next <= TIMESTAMP_CAPACITY);
        // Spatial groups: once-frame refit plus two selection phases/view.
        // Four old broadphase intervals were already included above.
        for _ in 0..5 {timestamp_pair(&mut next);}
        assert_eq!(next,324);
        assert!(next<=TIMESTAMP_CAPACITY);
        // Split main sun replaces the original cull/raster with static plus
        // dynamic cull/raster and a separately measured depth seed copy.
        for _ in 0..3 {timestamp_pair(&mut next);}
        assert_eq!(next,330);
        assert!(next<=TIMESTAMP_CAPACITY);
        // Near meadow visibility+resolve replaces one source-render scope by
        // two. The bounded native brick fixture replaces all six meadow scopes
        // per view by eight shared construction + three integration scopes.
        for _ in 0..4 {timestamp_pair(&mut next);}
        assert_eq!(next,338);
        assert!(next<=TIMESTAMP_CAPACITY);
        // Independent light-space hierarchy traversal for up to eight lamps.
        for _ in 0..8 {timestamp_pair(&mut next);}
        assert_eq!(next,354);
        assert!(next<=TIMESTAMP_CAPACITY);
        // Up to five independent current-pose sun group selections (shared
        // plus four near). Conservative: shared split caching is exclusive.
        for _ in 0..5 {timestamp_pair(&mut next);}
        assert_eq!(next,364);
        assert!(next<=TIMESTAMP_CAPACITY);
        // Aggregate error selection and volume binning add two passes per view.
        for _ in 0..8 {timestamp_pair(&mut next);}
        assert_eq!(next,380);
        timestamp_pair(&mut next); // shared receiver demand build + OR hierarchy
        assert_eq!(next,382);
        assert!(next<=TIMESTAMP_CAPACITY);
        for _ in 0..4 {timestamp_pair(&mut next);} // one bounded bloom scope per view
        assert_eq!(next,390);
        assert!(next<=TIMESTAMP_CAPACITY);
        // The legacy aggregate envelope aliases depth-start/illumination-end.
        // Three physical pairs replace its one pair: only two extra per view.
        for _ in 0..(4 * 2) { timestamp_pair(&mut next); }
        assert_eq!(next,406);
        assert!(next<=TIMESTAMP_CAPACITY);
        for _ in 0..4 { timestamp_pair(&mut next); } // per-view local grass occupancy
        assert_eq!(next,414);
        for _ in 0..4 {timestamp_pair(&mut next);} // separate voxel visibility stream per view
        assert_eq!(next,422);
        assert!(next<=TIMESTAMP_CAPACITY);
        for _ in 0..4 {timestamp_pair(&mut next);} // optional motion blur after temporal resolve
        assert!(next<=TIMESTAMP_CAPACITY);
        let brick_fixture_upper_bound = 330 - 4*6*2 + (8+4*3)*2;
        assert!(brick_fixture_upper_bound <= TIMESTAMP_CAPACITY);
        next = TIMESTAMP_CAPACITY - 2;
        assert_eq!(timestamp_pair(&mut next), TIMESTAMP_CAPACITY - 2);
        assert_eq!(next, TIMESTAMP_CAPACITY);
    }

    #[test]
    #[should_panic(expected = "timestamp query capacity")]
    fn timestamp_overflow_fails_before_encoding_an_invalid_gpu_query() {
        let mut next = TIMESTAMP_CAPACITY;
        timestamp_pair(&mut next);
    }

    #[test]
    fn shadow_capacity_covers_occupied_slots_after_remeshing() {
        use super::shadow_capacity;
        use crate::{scene::{MeshRef, Scene}, slots::Slots};
        use glam::Affine3A;

        let mut scene = Scene::default();
        scene.meshes.push(MeshRef { first_cluster: 0, cluster_count: 1, sphere: [0.; 4] });
        scene.meshes.push(MeshRef { first_cluster: 1, cluster_count: 6, sphere: [0.; 4] });
        scene.add_instance(0, Affine3A::IDENTITY);
        let mut trees = Slots::reserve(&mut scene, 2);
        let occupied = trees.add(&mut scene, 0, Affine3A::IDENTITY).unwrap();
        let mut grass = Slots::reserve(&mut scene, 1);
        grass.add(&mut scene, 1, Affine3A::IDENTITY).unwrap();
        grass.mark_no_shadow(&mut scene);

        // One fixed cluster, a one-cluster strip that can switch to six,
        // an initially empty slot and a noncaster which can be reused.
        let capacity = shadow_capacity(&scene, None);
        assert_eq!(capacity, 1 + 6 + 6 + 6);
        assert_eq!(shadow_capacity(&scene, Some(&[false, true, false, true])), 12);
        scene.instances[3].flags &= !crate::scene::NO_SHADOW;
        trees.set(&mut scene, occupied, 1, Affine3A::IDENTITY);
        trees.add(&mut scene, 1, Affine3A::IDENTITY).unwrap();
        assert_eq!(shadow_capacity(&scene, None), capacity);
        assert_eq!(scene.instances.iter().map(|i| i.cluster_count).sum::<u32>(), capacity);
    }

    #[test]
    fn shadow_capacity_clamps_empty_and_oversized_passes() {
        use super::{MAX_VISIBLE, shadow_capacity};
        use crate::scene::{MeshRef, Scene};
        use glam::Affine3A;

        let mut scene = Scene::default();
        scene.meshes.push(MeshRef { first_cluster: 0, cluster_count: u32::MAX, sphere: [0.; 4] });
        scene.add_instance(0, Affine3A::IDENTITY);
        scene.add_instance(0, Affine3A::IDENTITY);
        assert_eq!(shadow_capacity(&scene, Some(&[false, false])), 1);
        assert_eq!(shadow_capacity(&scene, None), MAX_VISIBLE);
    }

    #[test]
    fn levels_stop_where_the_shared_map_is_as_fine() {
        use super::{clipmap_extent, levels_finer_than_shared, near_level_due};
        // 24, 48, 96 and 192 m: 2.3, 4.7, 9.4 and 18.8 cm a texel.
        let levels = |shared: f32, reaches: f32| levels_finer_than_shared(4, |k| clipmap_extent(k, 0, false), shared, reaches);
        assert_eq!(levels(192.0, 180.0), 2);
        // Sideways' guarded map with four cars, the camera off its centre.
        assert_eq!(levels(224.0, 150.0), 2);
        // Players far apart: the shared map grows, the levels come back.
        assert_eq!(levels(400.0, 180.0), 3);
        assert_eq!(levels(900.0, 180.0), 4);
        // A short reach: the outer levels shade what lies past it.
        assert_eq!(levels(96.0, 96.0), 4);
        // A fixed area: only levels finer than its map, wherever the camera is.
        assert_eq!(levels(192.0, f32::INFINITY), 2);
        assert_eq!(levels(96.0, f32::INFINITY), 1);
        // The first level always stays.
        assert_eq!(levels_finer_than_shared(3, |k| clipmap_extent(k, 0, false), 70.0, 70.0), 1);
        // At most one of four views draws level 2 or 3 in a frame, two level 1.
        for frame in 0..16 {
            for k in 2..4 { assert!((0..4).filter(|view| near_level_due(k, *view, frame)).count() <= 1); }
            assert_eq!((0..4).filter(|view| near_level_due(1, *view, frame)).count(), 2);
        }
    }
    #[test]
    fn clipmap_views_take_turns() {
        use super::clipmap_level_due;
        for frame in 0..16 {
            let drawn = |views: usize| (0..views).map(|view| (1..7).filter(|k| clipmap_level_due(*k, view, frame)).count()).sum::<usize>();
            assert_eq!(drawn(4), 5);
            assert!(drawn(2) <= 3 && drawn(1) <= 2);
        }
        // Every level of every view still gets its turn.
        for view in 0..4 { for (k, times) in [(1, 4), (2, 2), (3, 1), (4, 1), (5, 1), (6, 1)] {
            assert_eq!((0..8).filter(|frame| clipmap_level_due(k, view, *frame)).count(), times);
        }}
    }
    #[test]
    fn far_levels_with_movers_take_turns_and_near_ones_always_follow() {
        use super::{level_jumped, movers_turn};
        use glam::{Mat4, Vec3};
        for view in 0..4 {for frame in 0..8 {
            assert!(movers_turn(1, view, frame, 2));
            // One of a view's two outer levels a frame, and all when not shared.
            assert_ne!(movers_turn(2, view, frame, 2), movers_turn(3, view, frame, 2));
            assert_ne!(movers_turn(2, view, frame, 2), movers_turn(2, view, frame + 1, 2));
            assert!((2..4).all(|k| movers_turn(k, view, frame, 1)));
        }}
        let level = Mat4::from_scale(Vec3::splat(1.0 / 48.0));
        let moved = |m: f32| level * Mat4::from_translation(Vec3::new(m, 0.0, 0.0));
        assert!(!level_jumped(level, moved(2.0)) && level_jumped(level, moved(20.0)));
    }
    #[test]
    fn only_levels_under_a_swaying_tree_follow_the_wind() {
        use crate::Scene;
        use glam::{Mat4,Vec3};
        let mut scene=Scene::default();
        let material=scene.add_material(crate::scene::Material {tint:[1.0;3],layer:-1,roughness:1.0,flags:0,scale:1.0,metal:0.0});
        let mesh=scene.add_mesh(&crate::primitives::cube(material).mesh());
        let tree=scene.add_mesh(&crate::primitives::cube(material).mesh());
        scene.tree_wind_meshes.push(tree);
        scene.add_instance(mesh,glam::Affine3A::IDENTITY);
        scene.add_instance(tree,glam::Affine3A::from_translation(Vec3::new(20.0,0.0,0.0)));
        let mut swaying=super::SwayingCasters::new(&scene);
        // Straight from above, 3, 12 and 24 m to each side.
        let maps=[3.0f32,12.0,24.0].map(|e|(Mat4::orthographic_rh(-e,e,-e,e,0.0,100.0)*Mat4::look_to_rh(Vec3::Y*50.0,Vec3::NEG_Y,Vec3::X),e));
        let touch=|s:&super::SwayingCasters,camera|s.touch(&maps,camera,Vec3::Y);
        assert_eq!(touch(&swaying,Vec3::ZERO),[false,false,true],"the house stands still, the tree is 20 m away");
        // A streamed slot shows the tree right here.
        let near=crate::scene::GpuInstance {sphere:[1.0,-40.0,0.0,0.9],..scene.instances[1]};
        swaying.update(1,&[near]);
        assert_eq!(touch(&swaying,Vec3::Y*-38.0),[true;3]);
        assert_eq!(touch(&swaying,Vec3::ZERO),[false,false,true],"40 m under the camera only the widest level is read");
        assert_eq!(touch(&swaying,Vec3::Y*-400.0),[true;3],"a tree towards the sun shades however far it stands");
        swaying.update(1,&[crate::scene::GpuInstance {flags:near.flags|crate::scene::NO_SHADOW,..near}]);
        assert_eq!(touch(&swaying,Vec3::Y*-38.0),[false;3]);
    }

    #[test]
    fn close_caster_changes_cover_old_and_new_silhouettes_per_view() {
        use super::CloseCasterChanges;
        use crate::scene::{GpuInstance, NO_SHADOW};
        use bytemuck::Zeroable;
        use glam::{Mat4, Vec3};

        let mut car = GpuInstance::zeroed();
        car.cluster_count = 1;
        car.sphere = [2.0, 0.0, 0.0, 0.5];
        let near = Mat4::from_scale(Vec3::splat(1.0 / 12.0));
        let far = near * Mat4::from_translation(Vec3::new(-100.0, 0.0, 0.0));
        let mut changes = CloseCasterChanges { previous: vec![car, car], changed: vec![], overflow: false };
        changes.update(0, &[car, car]);
        assert!(changes.changed.is_empty());

        // Rotation can change a silhouette even when its bounding sphere stays put.
        car.rows[0][0] = -1.0;
        changes.update(1, &[car]);
        assert!(changes.touches(near, 12.0));
        assert!(!changes.touches(far, 12.0));

        changes.changed.clear();
        car.sphere[0] = 112.4; // edge of the far map overlaps the caster's radius
        changes.update(1, &[car]);
        assert!(changes.touches(near, 12.0));
        assert!(changes.touches(far, 12.0));

        changes.changed.clear();
        car.flags |= NO_SHADOW;
        changes.update(1, &[car]);
        assert!(!changes.touches(near, 12.0));
        assert!(changes.touches(far, 12.0));
        changes.changed.clear();
        car.sphere[0] = 2.0;
        car.set_hit_flash(0.5); // proxy coverage shares this non-caster byte
        assert!(!changes.update(1, &[car]));
        assert!(changes.changed.is_empty());
    }

    #[test]
    fn views_with_one_receiver_share_the_suns_maps() {
        use glam::Vec3;
        let (a,b)=(Vec3::new(1.0,2.0,3.0),Vec3::new(1.0,2.0,3.01));
        assert_eq!(super::sun_map_owners(&[a,a,b,a,b],true),[0,0,2,0,2]);
        assert_eq!(super::sun_map_owners(&[a,a,b],false),[0,1,2]);
    }

    #[test]
    fn physical_lighting_focus_is_camera_rotation_independent_and_split_ordered() {
        use super::{resolve_lighting_focus,ViewRect,Camera};
        use glam::Vec3;
        let cars=[Vec3::new(-42.0,8.0,-1197.0),Vec3::new(100.0,40.0,-1300.0)];
        let sun=Vec3::new(0.9653374,0.034899495,-0.25866139);
        let reference=crate::stability::stable_shadow(cars[0],sun,96.0,4096);
        for yaw in [-180.0f32,-29.0,0.0,29.0,90.0,180.0] {
            let orbit=glam::Quat::from_rotation_y(yaw.to_radians());
            let views:Vec<_>=cars.iter().map(|&p|ViewRect{cam:Camera {
                pos:p+orbit*Vec3::new(0.0,2.0,6.0),target:p+orbit*Vec3::NEG_Z,
                near:0.1,fov_y:1.0},x:0,y:0,w:960,h:1080}).collect();
            let resolved=resolve_lighting_focus(&views,&cars).unwrap();
            assert_eq!(resolved,cars);
            assert_eq!(crate::stability::stable_shadow(resolved[0],sun,96.0,4096),reference);
            assert!(resolve_lighting_focus(&views,&cars[..1]).is_err());
            let fallback=resolve_lighting_focus(&views,&[]).unwrap();
            assert_eq!(fallback,views.iter().map(|v|v.cam.pos).collect::<Vec<_>>());
        }
    }

    #[test]
    fn emission_follows_the_exposure_only_when_asked() {
        let mut light = crate::Lighting { ev100: 11.0, emissive_ev100: 13.6, ..Default::default() };
        assert_eq!(light.emissive_scale(), 1.0, "off by default: physical emission");
        light.emissive_compensation = 1.0;
        assert!((light.emissive_scale() - 2f32.powf(-2.6)).abs() < 1e-6, "shown as at EV 13.6");
        light.emissive_compensation = 0.5;
        assert!((light.emissive_scale() - 2f32.powf(-1.3)).abs() < 1e-6);
        light.ev100 = 13.6;
        assert_eq!(light.emissive_scale(), 1.0, "no change at the reference exposure");
        assert!(light.set("emissive_compensation=2").is_err());
    }

    #[test]
    fn near_light_uniform_and_projection_cover_each_separated_car() {
        use glam::Vec3;
        assert_eq!(std::mem::size_of::<LightUniform>(), 928);
        assert_eq!(std::mem::offset_of!(LightUniform, near_levels_view_proj), 432);
        assert_eq!(std::mem::offset_of!(LightUniform, near_levels), 880);
        assert_eq!(std::mem::offset_of!(LightUniform, clouds), 896);
        assert_eq!(std::mem::offset_of!(LightUniform, fog_sampling), 416);
        assert_eq!(std::mem::offset_of!(LightUniform, anim), 400);
        assert_eq!(std::mem::offset_of!(LightUniform, fog_scattering), 144);
        assert_eq!(std::mem::offset_of!(LightUniform, near_shadow_view_proj), 304);
        assert_eq!(std::mem::offset_of!(LightUniform, near_shadow), 368);
        assert_eq!(std::mem::offset_of!(LightUniform, night_stars), 384);
        let sun = Vec3::new(0.4, 0.8, -0.3).normalize();
        for target in [Vec3::ZERO, Vec3::new(2500.0, 120.0, -4000.0)] {
            let matrix = crate::stability::stable_shadow(target, sun, NEAR_SHADOW_EXTENT, NEAR_SHADOW_SIZE);
            for point in [target, target+Vec3::X*2.5, target-Vec3::Z*2.5, target+Vec3::Y*2.0] {
                let projected = matrix.project_point3(point);
                assert!(projected.x.abs().max(projected.y.abs()) < 0.8, "car must remain fully inside near detail");
                assert!(projected.z > 0.0 && projected.z < 1.0);
            }
        }
    }
}

/// Only the finite linear term reaches exact coverage. Never infer a hard
/// clipping distance from exponential fog's asymptotic transmittance.
fn camera_fog_cull(light: &Lighting) -> [f32; 4] {
    // Physical extinction is asymptotic and height dependent. A camera-wide
    // radial cutoff would erase still-visible geometry, including clear air.
    if light.fog_height_m > 0.0 || light.sky_volume.is_some_and(|s| s.aerial) || !light.fog_culling || light.debug != 0.0 || ![light.fog_start, light.fog_end, light.fog_density]
        .iter().all(|v| v.is_finite() && *v >= 0.0) {
        return [0.0; 4];
    }
    // Matches shared distance_fog_amount, including end <= start. A small
    // outward allowance prevents float rounding from rejecting a tangent
    // sphere while its nearest point still has nonzero scene contribution.
    let full = light.fog_start + (light.fog_end - light.fog_start).max(1.0);
    let safe = full + full.max(1.0) * 1e-5 + 0.001;
    if safe.is_finite() { [safe, 1.0, 0.0, 0.0] } else { [0.0; 4] }
}

fn configure_sun_terrain_error(view:&mut ViewUniform,enabled:bool) {
    // Explicit sun-only call sites. z was reserved; x/y remain fog settings.
    // One near-map world texel is a cap, never coarsening a stricter caller.
    view.fog_cull[2]=if enabled {2.0*NEAR_SHADOW_EXTENT/NEAR_SHADOW_SIZE as f32}else{0.0};
}

fn view_uniform(vp: Mat4, cam: Vec3, px_scale: f32, params: [f32; 4], size: [f32; 4], alpha_cut: f32) -> ViewUniform {
    // Frustum planes from the view-projection (Gribb-Hartmann), normalised.
    // Reversed/infinite depth: skip the far plane (keep it permissive).
    let m = vp.transpose();
    let rows = [m.x_axis, m.y_axis, m.z_axis, m.w_axis];
    let mut planes = [[0.0f32; 4]; 6];
    let raw: [Vec4; 6] = [rows[3] + rows[0], rows[3] - rows[0], rows[3] + rows[1], rows[3] - rows[1], rows[2], rows[3] - rows[2]];
    for (k, p) in raw.iter().enumerate() {
        let n = p.truncate().length();
        planes[k] = if n > 1e-6 { (*p / n).to_array() } else { [0.0, 0.0, 0.0, 1.0] };
    }
    // For reversed-Z the "far" plane (index 5) is z <= w at the near plane;
    // for orthographic shadows both depth planes are real. Planes stay as
    // computed: both cases keep geometry in [0, 1] depth.
    ViewUniform {
        view_proj: vp.to_cols_array_2d(),
        inv_view_proj: vp.inverse().to_cols_array_2d(),
        cam: [cam.x, cam.y, cam.z, px_scale],
        planes,
        params,
        size,
        extra: [alpha_cut, 0.0, 0.0, 0.0],
        grass: [40.0, 60.0, 0.0, 0.0],
        fog_cull: [0.0; 4],
        lod_cams: [[0.0; 4]; 4],
        lod: [0.0; 4],
    }
}

#[cfg(test)]
mod solar_effect_tests {
    use super::*;
    #[test]
    fn solar_projection_is_directional_and_rejects_back_and_night() {
        let cam=Camera {pos:Vec3::ZERO,target:Vec3::new(0.0,0.2,-1.0),fov_y:1.0,near:0.1};
        let mut light=Lighting {sun_dir:cam.target.normalize(),sun_disc:true,lens_flare:0.22,..Default::default()};
        let sample=|cam:&Camera,light:&Lighting| solar_projection(cam,camera_view(*cam,None),16.0/9.0,light,1.0);
        let first=sample(&cam,&light);
        assert!((first[0]-0.5).abs()<1e-5 && (first[1]-0.5).abs()<1e-5 && first[3]>0.0);
        let shift=Vec3::new(100.0,30.0,-20.0);
        let moved=sample(&Camera {pos:cam.pos+shift,target:cam.target+shift,..cam},&light);
        for i in 0..4 { assert!((first[i]-moved[i]).abs()<1e-5); }
        light.sun_dir=-light.sun_dir; assert_eq!(sample(&cam,&light),[0.0;4]);
        light.sun_dir=cam.target.normalize(); light.sun_lux=0.0; assert_eq!(sample(&cam,&light),[0.0;4]);
    }
    #[test]
    fn solar_tonemap_shader_validates() {
        let src=include_str!("shaders/tonemap.wgsl");
        let module=naga::front::wgsl::parse_str(src).unwrap_or_else(|e|panic!("{}",e.emit_to_string(src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(),naga::valid::Capabilities::all()).validate(&module).unwrap();
        assert_eq!(std::mem::size_of::<ToneUniform>(),112);
    }
}

fn max_column(m: Mat4) -> f32 {
    m.x_axis.truncate().length().max(m.y_axis.truncate().length()).max(m.z_axis.truncate().length())
}

#[cfg(test)]
mod raster_split_tests {
    use crate::{Camera,Lighting,Renderer,ViewRect,scene::{Material,Scene,ALPHA_TEST}};
    use glam::{Affine3A,Quat,Vec3};
    #[test]
    #[ignore="exclusive GPU fixture"]
    fn gpu_proxy_coverage_reveals_the_detail_in_only_its_own_view() {
        let gpu = crate::Gpu::new().unwrap();
        let mut scene = Scene::default();
        let paint = Material { tint: [0.5;3], layer:-1, roughness:1.0, flags:0, scale:1.0, metal:0.0 };
        let far = scene.add_material(Material { layer:crate::scene::LOD_PROXY_LAYER_BIAS-1, ..paint });
        let near = scene.add_material(paint);
        let detail = scene.add_mesh(&crate::primitives::cube(near).mesh());
        let proxy = scene.add_mesh(&crate::primitives::cube(far).mesh());
        let transform = |z| Affine3A::from_scale_rotation_translation(Vec3::new(12.,12.,0.2), Quat::IDENTITY, Vec3::new(0.,0.,z));
        scene.add_instance(detail, transform(-2.));
        scene.add_instance(proxy, transform(0.));
        scene.instances[1].hide_in_views(2);
        scene.instances[1].flags |= crate::scene::NO_SHADOW;
        let light = Lighting {gi:0.,sun_lux:0.,shadow_strength:0.,..Default::default()};
        let renderer = Renderer::new(&gpu, &scene, &light);
        let cam = Camera {pos:Vec3::new(0.,0.,6.),target:Vec3::ZERO,fov_y:1.,near:0.05};
        let views = [ViewRect {cam,x:0,y:0,w:64,h:64},ViewRect {cam,x:64,y:0,w:64,h:64}];
        for byte in [255u32, 191, 128, 64, 0, 128] {
            scene.instances[1].set_hit_flash(byte as f32/255.);
            renderer.update_instances(&gpu, 1, &scene.instances[1..2]).unwrap();
            renderer.try_render_views(&gpu,&views,&light,128,64,&[]).unwrap();
            for view in 0..2 {
                let image = renderer.debug_geometry_owner_pixels(&gpu,view,None).unwrap();
                let kept = image.owners.iter().filter(|&&owner| owner==1).count();
                let expected = if view==1 {0} else if byte==255 {4096} else {byte as usize*16};
                assert_eq!(kept,expected,"view {view}, coverage {byte}");
                assert!(image.owners.iter().all(|&owner|owner==0 || owner==1),"the detail receives all uncovered rays");
            }
        }
    }

    #[test]
    #[ignore = "exclusive GPU fixture"]
    fn native_taa_keeps_a_magnified_cutout_contour_at_equal_sample_positions() {
        let gpu = crate::Gpu::new().unwrap();
        let mut scene = Scene::default();
        // Magnify a small mask so a varying alpha threshold moves the leaf edge
        // by multiple output pixels. Read visibility before the temporal resolve.
        let image = image::RgbaImage::from_fn(16, 16, |x, y| {
            let alpha = ((x + y) * 255 / 30) as u8;
            image::Rgba([38, 120, 64, alpha])
        });
        let layer = scene.add_image("leaf with a soft edge", image);
        let material = scene.add_material(Material {
            tint: [1.; 3], layer, roughness: 1., flags: ALPHA_TEST, scale: 1., metal: 0.,
        });
        let leaf = scene.add_mesh(&crate::primitives::quad(material).mesh());
        scene.add_instance(leaf, Affine3A::from_scale(Vec3::splat(5.)));
        let mut light = Lighting {
            taa: 1., alpha_cut: 0.55, gi: 0., sun_lux: 0., shadow_strength: 0.,
            ..Default::default()
        };
        let renderer = Renderer::new(&gpu, &scene, &light);
        let cam = Camera { pos: Vec3::new(0., 0., 6.), target: Vec3::ZERO, fov_y: 1., near: 0.05 };
        let views = [ViewRect { cam, x: 0, y: 0, w: 96, h: 96 }];
        let mask = |lighting: &Lighting| -> Vec<bool> {
            let (_, stats) = renderer.capture_visibility(&gpu, &views, lighting, 96, 96).unwrap();
            stats.visibility[0].ids.chunks_exact(4).map(|id| id != [255; 4]).collect()
        };
        let target = Renderer::output_texture(&gpu, 96, 96);
        let next_phase = |lighting: &Lighting| {
            for _ in 1..16 {
                renderer.try_render_into(&gpu, &views, lighting, &target).unwrap();
            }
            mask(lighting)
        };
        let first = mask(&light);
        let kept = first.iter().filter(|&&covered| covered).count();
        assert!(kept > 200 && kept < first.len() / 2);
        let repeated = next_phase(&light);
        let changed = first.iter().zip(&repeated).filter(|(a, b)| a != b).count();
        assert_eq!(changed, 0, "identical sample positions changed the cutout silhouette");

        light.alpha_cut = 0.8;
        let narrower = next_phase(&light);
        assert!(narrower.iter().filter(|&&covered| covered).count() < kept / 2);
    }

    #[test]
    #[ignore = "exclusive GPU fixture"]
    fn gpu_flat_spray_dissolves_along_its_plane_and_other_cards_do_not() {
        use crate::scene::THIN_FOLIAGE;
        let gpu = crate::Gpu::new().unwrap();
        let light = Lighting { gi: 0., sun_lux: 0., shadow_strength: 0., ..Default::default() };
        // Degrees between the view ray and the card's plane.
        let covered = |spray: f32, degrees: f32| {
            let mut scene = Scene::default();
            let layer = scene.add_image("solid spray", image::RgbaImage::from_pixel(256, 256, image::Rgba([40, 120, 60, 255])));
            let material = scene.add_material(Material {
                tint: [1.; 3], layer, roughness: 1., flags: ALPHA_TEST | THIN_FOLIAGE, scale: 1., metal: spray,
            });
            let card = scene.add_mesh(&crate::primitives::quad(material).mesh());
            scene.add_instance(card, Affine3A::from_rotation_y((90. - degrees).to_radians()));
            let renderer = Renderer::new(&gpu, &scene, &light);
            let cam = Camera { pos: Vec3::new(0., 0., 20.), target: Vec3::ZERO, fov_y: 0.06, near: 0.05 };
            let views = [ViewRect { cam, x: 0, y: 0, w: 256, h: 256 }];
            let (_, stats) = renderer.capture_visibility(&gpu, &views, &light, 256, 256).unwrap();
            stats.visibility[0].ids.chunks_exact(4).filter(|id| *id != [255; 4]).count()
        };
        for degrees in [6., 17., 40.] {
            let whole = covered(0., degrees);
            let spray = covered(1., degrees);
            assert!(whole > 1000, "the card covers {whole} pixels at {degrees} degrees");
            match degrees as u32 {
                6 => assert_eq!(spray, 0, "a spray along its plane is gone"),
                17 => assert!(spray > whole / 4 && spray < whole * 3 / 4, "half gone: {spray} of {whole}"),
                _ => assert_eq!(spray, whole, "a spray facing the camera is whole"),
            }
        }
    }

    // Opaque and alpha-tested clusters draw through different pipelines. The
    // cutout must still cut (the wall shows through its holes), and each
    // pixel must have the same owner as with the single discard pipeline.
    #[test]
    #[ignore="exclusive GPU test: sets KERN_RASTER_SPLIT and KERN_DIAGNOSTIC_HIDE"]
    fn gpu_opaque_and_masked_pipelines_draw_the_same_pixels() {
        let gpu=crate::Gpu::new().unwrap();
        let light=Lighting {gi:0.,sun_lux:0.,shadow_strength:0.,..Default::default()};
        let cam=Camera {pos:Vec3::new(0.,0.,6.),target:Vec3::ZERO,fov_y:1.,near:0.05};
        let render=|split:&str| {
            unsafe {std::env::set_var("KERN_DIAGNOSTIC_HIDE","none");std::env::set_var("KERN_RASTER_SPLIT",split);}
            let mut scene=Scene::default();
            // Left half see-through, right half solid.
            let holes=image::RgbaImage::from_fn(64,64,|x,_|image::Rgba([200,40,40,if x<32 {0} else {255}]));
            let layer=scene.add_image("raster split cutout",holes);
            let cutout=scene.add_material(Material {tint:[1.;3],layer,roughness:0.9,flags:ALPHA_TEST,scale:1.,metal:0.});
            let paint=scene.add_material(Material {tint:[0.5;3],layer:-1,roughness:0.9,flags:0,scale:1.,metal:0.});
            let cube=scene.add_mesh(&crate::primitives::cube(paint).mesh());
            let card=scene.add_mesh(&crate::primitives::quad(cutout).mesh());
            let wall=scene.instances.len() as u32;
            scene.add_instance(cube,Affine3A::from_scale_rotation_translation(Vec3::new(8.,8.,0.1),Quat::IDENTITY,Vec3::new(0.,0.,-2.)));
            let leaf=scene.instances.len() as u32;
            scene.add_instance(card,Affine3A::from_scale_rotation_translation(Vec3::splat(3.),Quat::IDENTITY,Vec3::ZERO));
            let front=scene.instances.len() as u32;
            scene.add_instance(cube,Affine3A::from_scale_rotation_translation(Vec3::splat(0.5),Quat::IDENTITY,Vec3::new(0.8,-0.8,1.)));
            let renderer=Renderer::new(&gpu,&scene,&light);
            assert_eq!(renderer.debug_raster_split(),split=="1");
            let views=[ViewRect {cam,x:0,y:0,w:96,h:96}];
            for _ in 0..6 {renderer.try_render_views(&gpu,&views,&light,96,96,&[]).unwrap();}
            let owners=renderer.debug_geometry_owner_pixels(&gpu,0,None).unwrap().owners;
            unsafe {std::env::remove_var("KERN_DIAGNOSTIC_HIDE");std::env::remove_var("KERN_RASTER_SPLIT");}
            (owners,[wall,leaf,front])
        };
        let (split,[wall,leaf,front])=render("1");
        let (single,_)=render("0");
        let at=|x:usize,y:usize|split[y*96+x];
        // The card spans about x 22..74 at this distance; its left half is holes.
        assert_eq!(at(34,40),wall,"the wall shows through the cutout's holes");
        assert_eq!(at(62,40),leaf,"the cutout's solid half is drawn");
        assert!(split.contains(&front),"the opaque cube in front is drawn");
        let differ=split.iter().zip(&single).filter(|(a,b)|a!=b).count();
        assert_eq!(differ,0,"split and single pipelines must give the same owners");
    }
}

/// The full split for frames without local lights (KERN_SPLIT_UNLIT) and
/// the one-kernel shade made only on demand. Exclusive: they set
/// environment switches. Run with `--ignored --test-threads=1`.
#[cfg(test)]
mod split_unlit_tests {
    use super::*;
    use crate::scene::{Material, Scene, ALPHA_TEST};
    use glam::{Affine3A, Quat};

    fn set(vars: &[(&str, Option<&str>)]) {
        for (k, v) in vars { unsafe { match v { Some(v) => std::env::set_var(k, v), None => std::env::remove_var(k) } } }
    }
    const SWITCHES: [&str; 10] = ["KERN_HALF_AO", "KERN_LIGHT_TILES", "KERN_COMPACT_SHADE", "KERN_SPLIT_FULL_SHADE", "KERN_SPLIT_UNLIT", "KERN_SPLIT_GAME_SURFACE", "KERN_SHADE_PROFILES", "KERN_SHADE_UNLIT", "KERN_SHADER_DIR", "KERN_SPLIT_CLASSES"];
    fn clear() { set(&SWITCHES.map(|k| (k, None))); }

    /// A plain scene: a floor and a box; `foliage` adds an alpha-tested
    /// card (another scene feature, the same `base` profile).
    fn scene(foliage: bool) -> Scene {
        let mut scene = Scene::default();
        let paint = scene.add_material(Material { tint: [0.6, 0.5, 0.4], layer: -1, roughness: 0.7, flags: 0, scale: 1.0, metal: 0.0 });
        let cube = scene.add_mesh(&crate::primitives::cube(paint).mesh());
        scene.add_instance(cube, Affine3A::from_scale_rotation_translation(Vec3::new(10.0, 0.2, 10.0), Quat::IDENTITY, Vec3::new(0.0, -0.2, 0.0)));
        scene.add_instance(cube, Affine3A::from_translation(Vec3::new(0.0, 0.5, 0.0)));
        if foliage {
            let leaf = scene.add_material(Material { tint: [0.2, 0.5, 0.1], layer: -1, roughness: 0.9, flags: ALPHA_TEST, scale: 1.0, metal: 0.0 });
            let card = scene.add_mesh(&crate::primitives::quad(leaf).mesh());
            scene.add_instance(card, Affine3A::from_translation(Vec3::new(1.5, 0.5, 0.0)));
        }
        scene
    }
    /// Terrain, a car part, leaves and plain things.
    fn mixed_scene() -> Scene {
        let mut scene = scene(true);
        for k in 0..6u8 {
            let rgba = image::RgbaImage::from_fn(16, 16, |x, y| image::Rgba([90 + 10 * k + 4 * x as u8, 110, 60 + 5 * y as u8, 255]));
            scene.textures.push(crate::scene::TextureSource { name: format!("soil {k}"), rgba, normal: None, orm: None });
        }
        let ground = scene.add_material(Material { tint: [0.5, 0.5, 0.4], layer: 0, roughness: 0.9, flags: crate::scene::TERRAIN, scale: 1.0, metal: 0.0 });
        let car = scene.add_car_material(crate::scene::GpuCarMaterial { colour: [0.6, 0.05, 0.05, 0.0], second: [0.1, 0.2, 0.6, 1.0], surface: [0.4, 0.3, 1.0, 0.05],
            flake: [0.6, 0.0006, 0.4, 0.3], wear: [0.2, 0.2, 0.2, 0.1], grime: [0.3, 0.2, 0.1, 3.0], dirt: [0.3, 0.25, 0.2, 0.3], body: [-0.5, 0.5, -0.5, 0.5], axles: [0.4, -0.4, 0.3, 0.4] });
        let paint = scene.add_material(Material { tint: [0.6, 0.05, 0.05], layer: -1, roughness: 0.4, flags: car | 32, scale: 1.0, metal: 0.3 });
        for (material, x) in [(ground, -1.4), (paint, 1.4)] {
            let cube = scene.add_mesh(&crate::primitives::cube(material).mesh());
            scene.add_instance(cube, Affine3A::from_translation(Vec3::new(x, 0.5, 0.0)));
            // As streamed terrain patches: this bit is MOLTEN_DEBRIS on
            // anything else, in scenes with rock or lava.
            if material == ground { scene.instances.last_mut().unwrap().flags |= crate::procedural_terrain::PROCEDURAL; }
        }
        scene.add_material(Material { tint: [0.5; 3], layer: -1, roughness: 0.9, flags: crate::scene::ROCK, scale: 1.0, metal: 0.0 });
        // A needle card and a broad leaf (THIN_FOLIAGE's metal word).
        for (breadth, x) in [(0.0, -0.4), (1.0, 0.6)] {
            let leaf = scene.add_material(Material { tint: [0.1, 0.3, 0.05], layer: -1, roughness: 0.5, flags: crate::scene::THIN_FOLIAGE | 8, scale: 1.0, metal: breadth });
            let card = scene.add_mesh(&crate::primitives::quad(leaf).mesh());
            scene.add_instance(card, Affine3A::from_translation(Vec3::new(x, 1.3, 1.0)));
        }
        scene
    }
    fn light() -> Lighting { Lighting { taa: 0.0, sharpen: 0.0, ..Default::default() } }
    fn views() -> [ViewRect; 1] {
        [ViewRect { cam: Camera { pos: Vec3::new(3.0, 2.5, 5.0), target: Vec3::ZERO, fov_y: 1.0, near: 0.05 }, x: 0, y: 0, w: 96, h: 64 }]
    }
    fn frame(gpu: &Gpu, renderer: &Renderer) -> Vec<u8> { renderer.try_render_views(gpu, &views(), &light(), 96, 64, &[]).unwrap().0 }
    /// Lamps by tile (KERN_LIGHT_TILES) leave the full shade's picture as it
    /// was, in one kernel and in both splits.
    #[test]
    #[ignore = "exclusive GPU test: sets KERN_LIGHT_TILES, KERN_SPLIT_FULL_SHADE, KERN_SPLIT_CLASSES"]
    fn lamps_by_tile_draw_the_same_picture() {
        let gpu = Gpu::new().unwrap();
        let lamps: Vec<_> = (0..24u32).map(|k| crate::headlights::LocalLight {
            position: Vec3::new((k % 6) as f32 - 2.5, 0.4, (k / 6) as f32 - 1.5), direction: Vec3::NEG_Y,
            intensity_cd: Vec3::new(9000.0, 7000.0, 4000.0), range_m: 1.2, inner_cos: -0.8, outer_cos: -1.0, source_radius_m: 0.05, falloff: 2.0,
        }).collect();
        for (split, classes) in [("0", "0"), ("1", "1"), ("2", "1")] {
            let mut pictures = Vec::new();
            for (tiles, lit) in [("1", true), ("0", true), ("1", false)] {
                clear();
                set(&[("KERN_SPLIT_FULL_SHADE", Some(split)), ("KERN_SPLIT_CLASSES", Some(classes)), ("KERN_LIGHT_TILES", Some(tiles))]);
                let renderer = Renderer::new(&gpu, &mixed_scene(), &light());
                if lit { renderer.set_local_lights(&lamps).unwrap(); }
                for _ in 0..3 { frame(&gpu, &renderer); }
                pictures.push(frame(&gpu, &renderer));
            }
            clear();
            assert!(pictures[0] == pictures[1], "split {split}");
            assert!(pictures[0] != pictures[2], "the lamps light the scene");
        }
    }
    /// Ambient occlusion at half resolution (KERN_HALF_AO) stays close to
    /// the picture with it at every pixel, and runs.
    #[test]
    #[ignore = "exclusive GPU test: sets KERN_HALF_AO, KERN_SPLIT_FULL_SHADE, KERN_SPLIT_CLASSES"]
    fn half_ao_stays_close_to_full() {
        let gpu = Gpu::new().unwrap();
        let picture = |half: &str| {
            clear();
            set(&[("KERN_SPLIT_FULL_SHADE", Some("2")), ("KERN_SPLIT_CLASSES", Some("1")), ("KERN_HALF_AO", Some(half))]);
            let renderer = Renderer::new(&gpu, &mixed_scene(), &light());
            assert_eq!(renderer.split_full_shade.as_ref().unwrap().half_ao.is_some(), half == "1");
            for _ in 0..3 { frame(&gpu, &renderer); }
            frame(&gpu, &renderer)
        };
        let (full, half) = (picture("0"), picture("1"));
        clear();
        assert!(full != half, "the half-resolution pass runs");
        let off = |limit: u8| full.iter().zip(&half).filter(|(a, b)| a.abs_diff(**b) > limit).count() as f64 / full.len() as f64;
        println!("over 2: {:.4}, over 8: {:.4}, over 24: {:.4}", off(2), off(8), off(24));
        assert!(off(24) < 0.01 && off(8) < 0.05);
    }
    fn unlit_kind(renderer: &Renderer) -> Option<&'static str> {
        let cell = renderer.shade_unlit.lock().unwrap().clone()?;
        cell.get().map(|u| match u { UnlitShade::Whole(..) => "whole", UnlitShade::Split { .. } => "split" })
    }
    /// The steps of the shading passes are timed beside the picture and never
    /// change it: the same frames with and without, and every step of
    /// `passes` gets its turn. One test per way to light a frame, each a
    /// process of its own (they set environment switches) and minutes long on
    /// a software GPU, which compiles every kernel once per step.
    fn steps_leave_the_picture_alone(switches: &[(&str, Option<&str>)], passes: &[&str]) {
        use crate::shade_stages::StageState;
        clear();
        set(switches);
        let gpu = Gpu::new().unwrap();
        if !gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY) { eprintln!("no timestamps on this device"); clear(); return; }
        let renderer = Renderer::new(&gpu, &mixed_scene(), &light());
        if renderer.shade_unlit_wanted() { until_unlit(&gpu, &renderer); }
        let draw = || { renderer.reset_capture_sampling(); frame(&gpu, &renderer) };
        for _ in 0..4 { draw(); }
        let want = draw();
        assert_eq!(draw(), want, "the scene is steady");
        renderer.set_async_gpu_profiling(&gpu, true).unwrap();
        renderer.set_shade_stages(1);
        let mut waited = 0;
        let steps = loop {
            assert!(draw() == want, "while the kernels compile");
            match renderer.shade_stage_state() {
                StageState::Ready(n) => break n,
                StageState::Compiling(..) if waited < 6000 => { waited += 1; std::thread::sleep(std::time::Duration::from_millis(20)); }
                state => panic!("{state:?} after {waited} waits"),
            }
        };
        renderer.drain_gpu_profiles(&gpu);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..steps * 3 {
            assert!(draw() == want, "a measured step changed the picture");
            gpu.wait();
            for sample in renderer.drain_gpu_profiles(&gpu).samples {
                assert!(sample.gpu_ms.iter().all(|p| p.0 != crate::shade_stages::PASS));
                if let Some((id, _)) = sample.stage { seen.insert(id); }
            }
        }
        assert_eq!(seen.len(), steps as usize, "every step gets its turn: {seen:?}");
        let mut measured: Vec<&str> = seen.iter().map(|id| id.pass).collect();
        measured.dedup();
        assert_eq!(measured, passes, "{switches:?}");
        renderer.set_shade_stages(0);
        frame(&gpu, &renderer);
        assert_eq!(renderer.shade_stage_state(), StageState::Off);
        clear();
    }
    #[test]
    #[ignore = "exclusive: sets environment switches and compiles every kernel per step"]
    fn measured_steps_classes() {
        steps_leave_the_picture_alone(&[("KERN_SPLIT_CLASSES", Some("0")), ("KERN_SHADE_UNLIT", Some("0"))], &["shade", "shade terrain"]);
    }
    #[test]
    #[ignore = "exclusive: sets environment switches and compiles every kernel per step"]
    fn measured_steps_split_with_terms() {
        steps_leave_the_picture_alone(&[("KERN_SPLIT_CLASSES", Some("1")), ("KERN_SHADE_UNLIT", Some("0"))], &["shade", "shade surface", "shade terms", "shade terrain surface"]);
    }
    #[test]
    #[ignore = "exclusive: sets environment switches and compiles every kernel per step"]
    fn measured_steps_split() {
        steps_leave_the_picture_alone(&[("KERN_SPLIT_CLASSES", Some("1")), ("KERN_SHADE_UNLIT", Some("0")), ("KERN_SPLIT_FULL_SHADE", Some("1"))], &["shade", "shade surface", "shade terrain surface"]);
    }
    #[test]
    #[ignore = "exclusive: sets environment switches and compiles every kernel per step"]
    fn measured_steps_without_lights() {
        steps_leave_the_picture_alone(&[("KERN_SPLIT_CLASSES", Some("0"))], &["shade", "shade terrain"]);
    }
    #[test]
    #[ignore = "exclusive: sets environment switches and compiles every kernel per step"]
    fn measured_steps_compact() {
        steps_leave_the_picture_alone(&[("KERN_COMPACT_SHADE", Some("1"))], &["shade"]);
    }

    /// Frames until the pipelines without local lights (a thread) are in:
    /// which they are, and how many frames that took.
    fn until_unlit(gpu: &Gpu, renderer: &Renderer) -> (&'static str, usize) {
        for n in 1..600 {
            frame(gpu, renderer);
            if let Some(kind) = unlit_kind(renderer) { return (kind, n); }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("no pipelines without local lights after a minute");
    }

    #[test]
    #[ignore = "exclusive GPU test: sets KERN_SPLIT_FULL_SHADE, KERN_SPLIT_UNLIT, KERN_SHADE_PROFILES, KERN_SHADE_UNLIT"]
    fn split_serves_frames_without_lights_and_shade_waits_for_demand() {
        let gpu = Gpu::new().unwrap();
        for split in ["2", "1"] {
            clear();
            set(&[("KERN_SPLIT_FULL_SHADE", Some(split)), ("KERN_SPLIT_UNLIT", Some("1")), ("KERN_SHADE_PROFILES", Some("1"))]);
            let (a, b) = (Renderer::new(&gpu, &scene(false), &light()), Renderer::new(&gpu, &scene(true), &light()));
            // The kernels without local lights have one key in both scenes.
            let constants = a.unlit_split_constants();
            // Only the light kernel: the terms kernel has no light loop.
            assert_eq!(constants.iter().map(|c| c.0).collect::<Vec<_>>(),
                [if split == "2" { "shade_full_light_terms" } else { "shade_full_light" }], "split {split}");
            assert!(constants.iter().all(|(_, c)| c.get("FEATURE_LOCAL_LIGHTS") == Some(&0f64.to_bits())), "{constants:?}");
            assert_eq!(constants, b.unlit_split_constants(), "split {split}");
            // No frame path needs the one-kernel shade: not made with the
            // renderer, nor by frames without lights, nor by a probe capture.
            assert!(!a.shade_made() && !b.shade_made());
            let (kind, frames) = until_unlit(&gpu, &a);
            assert_eq!(kind, "split");
            let unlit = frame(&gpu, &a);
            // The same frame of a renderer that keeps the lit kernels.
            set(&[("KERN_SHADE_UNLIT", Some("0"))]);
            let reference = Renderer::new(&gpu, &scene(false), &light());
            let lit = (0..=frames).map(|_| frame(&gpu, &reference)).last().unwrap();
            assert!(unlit_kind(&reference).is_none());
            set(&[("KERN_SHADE_UNLIT", None)]);
            a.set_reflection_probes(&[crate::reflection_probes::ProbeBox { capture: Vec3::new(0.0, 1.0, 0.0), min: Vec3::splat(-4.0), max: Vec3::splat(4.0) }]).unwrap();
            for _ in 0..3 { frame(&gpu, &a); }
            assert!(!a.shade_made(), "split {split}");
            // Without local lights the kernels without them give the same
            // picture as the lit ones.
            assert_eq!(lit, unlit, "split {split}");
            // The switch off: exactly as before.
            set(&[("KERN_SPLIT_UNLIT", Some("0"))]);
            let c = Renderer::new(&gpu, &scene(false), &light());
            assert!(c.shade_made() && !c.unlit_split());
            assert_eq!(until_unlit(&gpu, &c).0, "whole");
        }
        clear();
    }

    /// A game's surface edit compiles on a thread (`begin_shader_reload`)
    /// while frames keep the old pipelines; once committed the picture is
    /// a fresh renderer's. A reload begun on another renderer is refused.
    #[test]
    #[ignore = "exclusive GPU test: sets the game surface"]
    fn a_surface_edit_compiles_on_a_thread() {
        let gpu = Gpu::new().unwrap();
        clear();
        // Frame 0 of the sampling sequence each time: frames compare exactly.
        let still = |r: &Renderer| { r.reset_capture_sampling(); frame(&gpu, r) };
        let original = include_str!("shaders/game_surface.wgsl");
        let edited = original.replace("vec4<f32> { return vec4<f32>(0.0); }", "vec4<f32> { return vec4<f32>(40.0, 0.0, 0.0, 1.0); }");
        assert_ne!(edited, original);
        crate::shaders::set_game_surface(original);
        let mut renderer = Renderer::new(&gpu, &scene(false), &light());
        let before = still(&renderer);
        crate::shaders::set_game_surface(&edited);
        let reload = renderer.begin_shader_reload(&gpu).unwrap().expect("the shade compiles on a thread");
        crate::shaders::set_game_surface(original);
        assert!(still(&renderer) == before, "frames keep the old pipelines while it compiles");
        while !reload.is_ready() { std::thread::sleep(std::time::Duration::from_millis(5)); }
        crate::shaders::set_game_surface(&edited);
        assert!(renderer.finish_shader_reload(&gpu, reload).unwrap());
        assert_eq!(renderer.shader_generation(), 1);
        let after = still(&renderer);
        let changed = before.chunks_exact(4).zip(after.chunks_exact(4)).filter(|(a, b)| a[..3] != b[..3]).count();
        assert!(changed > 1000, "the edit reached {changed} pixels");
        assert!(after == still(&Renderer::new(&gpu, &scene(false), &light())), "the reload differs from a fresh renderer");
        // Nothing left to compile: no thread.
        assert!(renderer.begin_shader_reload(&gpu).unwrap().is_none());
        // Begun on another renderer: refused, nothing changes.
        crate::shaders::set_game_surface(original);
        let other = Renderer::new(&gpu, &scene(false), &light());
        crate::shaders::set_game_surface(&edited);
        let stale = other.begin_shader_reload(&gpu).unwrap().expect("the other renderer has the original");
        assert!(renderer.finish_shader_reload(&gpu, stale).is_err());
        assert_eq!(renderer.shader_generation(), 1);
        crate::shaders::set_game_surface(original);
    }

    /// KERN_SPLIT_GAME_SURFACE: the game-free surface kernel plus the game's
    /// own small one draw exactly what one surface kernel with the game's
    /// materials in it draws, beside engine materials, with a reflection
    /// probe, and after a surface edit is reloaded.
    #[test]
    #[ignore = "exclusive GPU test: sets the game surface, KERN_SPLIT_FULL_SHADE, KERN_SPLIT_UNLIT, KERN_SPLIT_GAME_SURFACE"]
    fn the_game_surface_kernel_draws_the_same_picture() {
        let gpu = Gpu::new().unwrap();
        clear();
        set(&[("KERN_SPLIT_FULL_SHADE", Some("2")), ("KERN_SPLIT_UNLIT", Some("1")), ("KERN_SHADE_UNLIT", Some("0"))]);
        let mut scene = scene(false);
        let own = scene.add_material(Material { tint: [0.3, 0.6, 0.9], layer: -3, roughness: 0.4, flags: crate::scene::SURFACE, scale: 1.0, metal: 0.2 });
        let cube = scene.add_mesh(&crate::primitives::cube(own).mesh());
        scene.add_instance(cube, Affine3A::from_translation(Vec3::new(1.2, 0.5, 0.0)));
        let original = include_str!("shaders/game_surface.wgsl");
        let stripes = |color: &str| {
            let text = original.replace("return SurfaceOut(s.tint, s.n, s.rough, s.metal, vec3<f32>(0.0));",
                &format!("let on = fract(s.p.y * 5.0) > 0.5; return SurfaceOut(select(s.tint, {color}, on), s.n, s.rough, s.metal, vec3<f32>(select(0.0, 30.0, on)));"));
            assert_ne!(text, original);
            text
        };
        let (first, second) = (stripes("vec3<f32>(0.9, 0.1, 0.1)"), stripes("vec3<f32>(0.1, 0.9, 0.1)"));
        let draw = |r: &Renderer| {
            r.set_reflection_probes(&[crate::reflection_probes::ProbeBox { capture: Vec3::new(0.0, 1.0, 0.0), min: Vec3::splat(-4.0), max: Vec3::splat(4.0) }]).unwrap();
            for _ in 0..8 { frame(&gpu, r); }
            r.reset_capture_sampling();
            frame(&gpu, r)
        };
        let fresh = |text: &str, on: &str| {
            crate::shaders::set_game_surface(text);
            set(&[("KERN_SPLIT_GAME_SURFACE", Some(on))]);
            let r = Renderer::new(&gpu, &scene, &light());
            assert_eq!(r.split_full_shade.as_ref().unwrap().game_surface.is_some(), on == "1" && text != original);
            r
        };
        let mut renderer = fresh(&first, "1");
        let picture = draw(&renderer);
        assert!(picture == draw(&fresh(&first, "0")), "two surface kernels differ from one");
        assert!(picture != draw(&fresh(original, "1")), "the game's surface shows");
        fresh(&second, "1");
        assert!(renderer.reload_shaders(&gpu).unwrap());
        assert!(draw(&renderer) == draw(&fresh(&second, "0")), "the reload differs from a fresh renderer");
        crate::shaders::set_game_surface(original);
        clear();
    }

    /// KERN_SPLIT_CLASSES: terrain, a car part, leaves and plain things drawn
    /// by the split look as they do from the one-kernel shade (within the
    /// rounding of the stored surface), also after a reload, and that shade
    /// is not made.
    #[test]
    #[ignore = "exclusive GPU test: sets KERN_SPLIT_FULL_SHADE, KERN_SPLIT_UNLIT, KERN_SHADE_UNLIT, KERN_SPLIT_CLASSES"]
    fn the_split_draws_terrain_and_cars() {
        let gpu = Gpu::new().unwrap();
        clear();
        let scene = mixed_scene();
        let draw = |r: &Renderer| {
            for _ in 0..4 { frame(&gpu, r); }
            r.reset_capture_sampling();
            frame(&gpu, r)
        };
        let made = |classes: &str, split: &str| {
            clear();
            set(&[("KERN_SPLIT_FULL_SHADE", Some(split)), ("KERN_SHADE_UNLIT", Some("0")), ("KERN_SPLIT_CLASSES", Some(classes))]);
            Renderer::new(&gpu, &scene, &light())
        };
        let whole = made("0", "2");
        assert!(whole.split_full_shade.is_none() && whole.shade_made());
        let one = draw(&whole);
        for split in ["2", "1"] {
            let mut r = made("1", split);
            assert!(r.split_full_shade.as_ref().is_some_and(|s| s.terrain_surface.is_some()) && !r.shade_made());
            for reload in [false, true] {
                if reload { r.reload_shaders(&gpu).unwrap(); }
                let picture = draw(&r);
                let off = picture.iter().zip(&one).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(off <= 2, "split {split}, reload {reload}: {off} of 255");
            }
        }
        clear();
    }

    /// A reflection probe's capture with fog: `shade_probe_fog` over the lit
    /// face gives the picture the light kernel gave when it marched the fog
    /// itself, and is made for the first such capture only.
    #[test]
    #[ignore = "exclusive GPU test: sets KERN_SHADER_DIR"]
    fn probe_fog_is_a_pass_of_its_own() {
        let gpu = Gpu::new().unwrap();
        clear();
        let mut scene = scene(false);
        let mirror = scene.add_material(Material { tint: [0.9; 3], layer: -1, roughness: 0.05, flags: 0, scale: 1.0, metal: 1.0 });
        let cube = scene.add_mesh(&crate::primitives::cube(mirror).mesh());
        scene.add_instance(cube, Affine3A::from_scale_rotation_translation(Vec3::new(2.0, 2.0, 0.2), Quat::from_rotation_y(0.4), Vec3::new(0.0, 1.0, -2.0)));
        let fog = |density: f32| { let mut l = light(); l.froxel_fog = Some(crate::froxel_fog::FroxelFog { density, ..Default::default() }); l };
        // Close to the mirror, so the fog in front of it is thin.
        let views = [ViewRect { cam: Camera { pos: Vec3::new(0.3, 1.2, -0.8), target: Vec3::new(0.0, 1.0, -2.0), fov_y: 1.0, near: 0.05 }, x: 0, y: 0, w: 96, h: 64 }];
        let draw = |light: &Lighting| {
            let r = Renderer::new(&gpu, &scene, light);
            r.set_reflection_probes(&[crate::reflection_probes::ProbeBox { capture: Vec3::new(1.5, 1.0, 1.0), min: Vec3::splat(-6.0), max: Vec3::splat(6.0) }]).unwrap();
            for _ in 0..4 { r.try_render_views(&gpu, &views, light, 96, 64, &[]).unwrap(); }
            r.reset_capture_sampling();
            (r.try_render_views(&gpu, &views, light, 96, 64, &[]).unwrap().0, r.probe_fog.get().is_some())
        };
        let (_, made) = draw(&light());
        assert!(!made, "no fog, no kernel for it");
        let (own, made) = draw(&fog(0.4));
        assert!(made);
        // The light kernel with the march in it, and nothing left to the pass.
        let whole = include_str!("shaders/shade.wgsl").replace("\r\n", "\n");
        let edit = |source: String, from: &str, to: &str| { assert_eq!(source.matches(from).count(), 1, "{from}"); source.replace(from, to) };
        let march = "fog_capture(view.cam.xyz, view.cam.xyz + dir * min(dist, gi.fog.z), px)";
        let whole = edit(whole, &format!("let fw = {march};"), "let fw = vec4<f32>(0.0, 0.0, 0.0, 1.0);");
        let whole = edit(whole, "    if fog_on() && gi.fog.w <= 2.5 {\n        // View depth from",
            &format!("    if fog_on() && gi.fog.w > 2.5 {{ let fw = {march}; rad = rad * fw.a + fw.rgb; }}\n    if fog_on() && gi.fog.w <= 2.5 {{\n        // View depth from"));
        let none = edit(whole.clone(), &format!("let fw = {march}; rad"), "let fw = vec4<f32>(0.0, 0.0, 0.0, 1.0); rad");
        let dir = std::env::temp_dir().join(format!("warp-probe-fog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut with = |source: &str| {
            std::fs::write(dir.join("shade.wgsl"), source).unwrap();
            set(&[("KERN_SHADER_DIR", dir.to_str())]);
            let picture = draw(&fog(0.4)).0;
            clear();
            picture
        };
        let (whole, none) = (with(&whole), with(&none));
        std::fs::remove_dir_all(&dir).unwrap();
        let off = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        println!("own pass {} of 255 off, without any fog {}", off(&own, &whole), off(&none, &whole));
        assert!(off(&own, &whole) <= 1, "{} of 255", off(&own, &whole));
        assert!(off(&none, &whole) > 8, "the mirror shows the fog");
    }

    /// `reload_shaders` remakes the split kernels: a shader edit reaches
    /// frames that run the split, and the one-kernel shade stays unmade.
    #[test]
    #[ignore = "exclusive GPU test: sets KERN_SPLIT_FULL_SHADE, KERN_SPLIT_UNLIT, KERN_SHADE_UNLIT, KERN_SHADER_DIR"]
    fn reload_rebuilds_the_split() {
        let gpu = Gpu::new().unwrap();
        let dir = std::env::temp_dir().join(format!("split-reload-{}", std::process::id()));
        let original = include_str!("shaders/surface_fog.wgsl");
        let edited = original.replace("fn apply_distance_fog(", "fn previous_apply_distance_fog(")
            + "\nfn apply_distance_fog(radiance:vec3<f32>,distance:f32,direction:vec3<f32>)->vec3<f32>{return vec3<f32>(4000.0,40.0,15.0);}\n";
        for (split, unlit) in [("2", "1"), ("2", "0"), ("1", "1")] {
            clear();
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            // No thread for the kernels without lights: every frame runs the lit split.
            set(&[("KERN_SPLIT_FULL_SHADE", Some(split)), ("KERN_SPLIT_UNLIT", Some(unlit)), ("KERN_SHADE_UNLIT", Some("0")),
                ("KERN_SHADER_DIR", Some(dir.to_str().unwrap()))]);
            let mut renderer = Renderer::new(&gpu, &scene(false), &light());
            assert!(renderer.split_full_shade.is_some());
            let baseline = frame(&gpu, &renderer);
            let surface = renderer.split_full_shade.as_ref().unwrap().surface.clone();
            std::fs::write(dir.join("surface_fog.wgsl"), &edited).unwrap();
            assert!(renderer.reload_shaders(&gpu).unwrap());
            assert!(renderer.split_full_shade.as_ref().unwrap().surface != surface, "the surface kernel was not remade");
            assert_eq!(renderer.shade_made(), unlit == "0", "split {split}, unlit {unlit}");
            let reloaded = frame(&gpu, &renderer);
            let changed = baseline.chunks_exact(4).zip(reloaded.chunks_exact(4)).filter(|(a, b)| a[..3] != b[..3]).count();
            assert!(changed > 1000, "split {split}, unlit {unlit}: the edit reached {changed} pixels");
            assert_eq!(reloaded, frame(&gpu, &Renderer::new(&gpu, &scene(false), &light())), "split {split}, unlit {unlit}: reload differs from a fresh renderer");
        }
        clear();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
#[path="sun_clipmap_tests.rs"]
mod sun_clipmap_tests;

/// Look tuning for the painted far forest (terrain_surface.wgsl far_crowns),
/// A/B only: KERN_FAR_CROWN="base,area,sun_loss,sky_loss,opacity,filter,gap,size,shadow_opacity,shadow_size"
/// (any may be left empty) and KERN_FAR_CROWN_DEBUG=1 (red: averaged share, green: crown
/// cover from single crowns) or 2 (white noise in 2 m world cells).
fn far_crown_constants() -> Vec<(&'static str, f64)> {
    let mut out = Vec::new();
    if let Ok(v) = crate::switches::FAR_CROWN.var() {
        let names = ["FAR_CROWN_BASE", "FAR_VIEW_AREA_MAX", "FAR_CROWN_SUN_LOSS", "FAR_CROWN_SKY_LOSS", "FAR_CROWN_OPACITY", "FAR_CROWN_FILTER", "FAR_GAP_SHADE", "FAR_CROWN_SIZE", "FAR_SHADOW_OPACITY", "FAR_SHADOW_SIZE"];
        for (name, part) in names.iter().zip(v.split(',')) {
            if let Ok(x) = part.trim().parse::<f64>() { out.push((*name, x)); }
        }
    }
    if crate::switches::FAR_TREE_SHADOWS.off() { out.push(("FAR_TREE_SHADOWS", 0.0)); }
    if let Some(x) = crate::switches::FAR_TREE_SHADOW_FROM.parse::<f64>() { out.push(("FAR_TREE_SHADOW_FROM", x)); }
    if let Some(x) = crate::switches::FOREST_FLOOR_DARK.parse::<f64>() { out.push(("FOREST_FLOOR_DARK", x)); }
    if let Some(x) = crate::switches::FAR_TREE_SHADOW_MIN_M.parse::<f64>() { out.push(("FAR_TREE_SHADOW_MIN_M", x)); }
    if let Some(x) = crate::switches::NEEDLE_BRUSH_OWN.parse::<f64>() { out.push(("NEEDLE_BRUSH_OWN", x)); }
    if let Some(x) = crate::switches::VOXEL_OWN_IN_CLIPMAP.parse::<f64>() { out.push(("VOXEL_OWN_IN_CLIPMAP", x)); }
    if let Some(x) = crate::switches::VOXEL_LEAF_PARITY.parse::<f64>() { out.push(("VOXEL_LEAF_PARITY", x)); }
    if let Some(d) = crate::switches::FAR_CROWN_DEBUG.parse::<f64>() { out.push(("FAR_CROWN_DEBUG", d)); }
    out
}
