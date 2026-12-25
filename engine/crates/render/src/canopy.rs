//! Persistent world-anchored canopy extinction, shared by sun and sky queries.
//!
//! This is a rest-pose ellipsoid approximation, not source-needle voxel data.
//! `KERN_SOURCE_CROWN_BOUNDS=1` tests source-leaf envelopes instead of the
//! whole-tree sphere. This fixes placement/scale, not lost light transmission;
//! it remains opt-in pending source-alpha/mean-transmission GPU validation.
//! Extinction adds between crowns at EVERY level (the old field used max).
//! Structural tree changes invalidate the field; a future wind phase must not
//! be treated as a structural revision or trigger per-leaf rebuilds.
//! Each view owns its receiver window so other players cannot change its LOD
//! blend or lighting. Three levels cost 27 MiB per view, 108 MiB for four,
//! plus 25 MiB per view for the sky transmittance cache: three more Y slabs
//! in the same texture, baked by the renderer (`shade.wgsl`
//! `bake_sky_visibility`) through a scratch level whenever a level changes.
//! `KERN_CANOPY_COMPACT_SUPPORT=1` additionally bounds reconstruction by the
//! source leaves' vertical envelope. It preserves integrated proxy mass, not
//! directional gaps/mean transmission. Opt-in pending matched GPU acceptance;
//! scratch adds 18 MiB per view and sampling uses eight loads per active level.
use crate::{scene::{GpuInstance, Scene, FOLIAGE, ALPHA_TEST, THIN_FOLIAGE, GRASS}, Gpu};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

pub const CANOPY_DIMS: [u32; 3] = [128, 48, 128];
/// Y slabs in the canopy texture: extinction levels 0..3, then the cached
/// sky transmittance of each level (L1: mean and gradient). Optional
/// sun bounce occupies 24 extra rows (3 MiB per supported view).
const CANOPY_SLABS: u32 = 6;
pub const CANOPY_SNAP_CELLS: f32 = 8.0;
/// Half the snap displacement plus one trilinear-filter cell.
pub const CANOPY_SUPPORT_GUARD_CELLS: f32 = 5.0;
pub const CANOPY_FADE_CELLS: f32 = 8.0;
const COUNT: u64 = 128 * 48 * 128;
const MAX_CROWN_CELLS: u64 = 32_768;
/// Crowns filled row by row (`canopy_fill.wgsl` `large`): their instance
/// list follows the mass levels in the density buffer.
const MAX_LARGE_CROWNS: usize = 65_535;
const LARGE_WORDS: u64 = 4 + MAX_LARGE_CROWNS as u64;
/// Pitches of the two resident fine levels; the coarse one is chosen per frame.
const FINE_PITCHES: [f32; 2] = [1.5, 6.0];
// Sideways supports 8 km stages: native corridor crowns are additional to
// the 200k distant-forest budget. This limit does not size the fixed atlas.
const MAX_FOLIAGE: usize = 1_048_575;
const RENDER_REACH: f32 = 1000.0;
const RAY_GUARD: f32 = 60.0;
/// Extinction per metre of unit canopy density (`shade.wgsl` `transmittance`
/// and `reflected_visibility` multiply `foliage` by the same 0.9).
pub const CROWN_EXTINCTION: f32 = 0.9;

/// Crowns are clumps: light passes between them. A cell coarser than a crown
/// holds its mass as a uniform fog, and the mean of exp(-tau) through
/// separate crowns is far above exp(-mean tau). At the 6 m and coarse levels
/// a forest floor saw a fifth to a seventh of its true sky (Monte Carlo
/// against exact crowns, 12 November). `canopy_fill.wgsl` therefore scales an
/// unresolved crown's mass by (1 - t) / tau: tau its mean chord depth, t the
/// mean transmittance of its chords. A uniform fog then has the gap fraction
/// of a Poisson forest of those crowns (within 2 % in the test below, the
/// plain fog 3-17x too dark). KERN_CANOPY_CLUMPING=0 keeps the old fog for A/B.
fn clumping_on() -> bool { !crate::switches::CANOPY_CLUMPING.off() }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FillUniform {
    origins: [[f32; 4]; 3],
    dims: [u32; 4],
    mass: [f32; 4],
    state: [u32; 4],
    /// Fixed-point scale per level (`level_scales`).
    scales: [f32; 4],
}

#[derive(Clone, Copy, PartialEq)]
struct Layout {
    origins: [[f32; 4]; 3],
    anchors: [[f32; 4]; 3],
}

#[derive(Default)]
struct Cache {
    origins: Option<[[f32; 4]; 3]>,
    revision: u64,
    coarse_pitch: f32,
}

pub struct CanopyFrame {
    pub view: wgpu::TextureView,
    /// The whole canopy texture, for copying a baked transmittance level
    /// into its slab (`CANOPY_DIMS[1] * (3 + level)`).
    pub texture: wgpu::Texture,
    /// One level's worth of scratch the transmittance bake writes.
    pub scratch: wgpu::TextureView,
    /// xyz is storage lower corner, w is metres per voxel.
    pub origins: [[f32; 4]; 3],
    /// Continuous centres for blending, independent of snapped storage.
    pub anchors: [[f32; 4]; 3],
    pub dims: [u32; 3],
    /// Bit mask of levels rebuilt this frame; zero means an actual cache hit.
    pub updated_levels: u32,
    /// GiUniform.vol_dims.w bit 1 selects bounded reconstruction (bit 0: GI).
    pub compact_support: bool,
}

pub struct CanopyClipmap {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    scratch: wgpu::TextureView,
    atomic: wgpu::Buffer,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    indirect: wgpu::Buffer,
    bind_layout: wgpu::BindGroupLayout,
    /// Fill, giant crown fill and filter; none on the low tier, which
    /// encodes no canopy (its frame has no shade to read it).
    pipelines: crate::frame::VbOnly<[wgpu::ComputePipeline; 3]>,
    cache: Mutex<Cache>,
    // Original enclosing radius and integrated source-envelope mass.
    initial_crowns: Arc<Vec<Option<[f64; 2]>>>,
    initial_heights: Arc<Vec<Option<[f32; 2]>>>,
    /// Crowns in initial_crowns and their summed mass, kept so a streamed
    /// edit is checked against the budget without walking every instance.
    crown_count: usize,
    crown_mass: MassBounds,
    foliage_y: [f32; 2],
    mass_scales: [f32; 3],
    /// Crowns whose bounding sphere could make them large under rigid motion
    /// (an envelope's half extents never exceed the sphere radius). Zero
    /// skips the `large` pass; past MAX_LARGE_CROWNS no crown may turn large.
    large_bound: usize,
    source_crowns: Arc<SourceCrowns>,
    source_buffer: wgpu::Buffer,
    compact_support: bool,
    source_bounds: bool,
}

/// Per-view resident data: 27 MiB, bounded at 108 MiB for four views.
/// Pipelines and scene validation metadata are shared by `fork_view`.
struct ViewResources {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    scratch: wgpu::TextureView,
    atomic: wgpu::Buffer,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    indirect: wgpu::Buffer,
}

fn view_resources(gpu: &Gpu, layout: &wgpu::BindGroupLayout, source_buffer: &wgpu::Buffer, compact_support: bool, height: u32) -> ViewResources {
    let atomic = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("canopy clipmap mass/support"), size: (COUNT * 3 * if compact_support { 3 } else { 1 } + LARGE_WORDS) * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("canopy clipmap extinction"),
        size: wgpu::Extent3d { width: 128, height, depth_or_array_layers: 128 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let scratch = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("canopy sky transmittance scratch"),
        size: wgpu::Extent3d { width: 128, height: 48, depth_or_array_layers: 128 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    }).create_view(&Default::default());
    let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("canopy clipmap fill parameters"), size: std::mem::size_of::<FillUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let view = texture.create_view(&Default::default());
    let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("canopy clipmap fill"), layout, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: atomic.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 3, resource: source_buffer.as_entire_binding() },
        ],
    });
    // A dispatch cannot read its arguments from a buffer it binds as storage.
    let indirect = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("canopy giant crown dispatch"), size: 16,
        usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    ViewResources { texture, view, scratch, atomic, uniform, bind, indirect }
}

fn legacy_crown(instance: &GpuInstance) -> (Vec3, Vec3) {
    let r = instance.sphere[3];
    (Vec3::new(instance.sphere[0], instance.sphere[1] + r * 0.25, instance.sphere[2]),
        Vec3::new(r * 0.38, r * 0.62, r * 0.38))
}

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct CrownBounds { centre: [f32; 4], half: [f32; 4] }

/// One compact ID per instance; local bounds are shared by every reuse of a
/// mesh. This buffer is shared across views, unlike the resident clipmaps.
struct SourceCrowns { ids: Vec<u32>, bounds: Vec<CrownBounds> }

impl SourceCrowns {
    fn new(scene: &Scene) -> Self {
        let mut result = Self { ids: Vec::with_capacity(scene.instances.len()), bounds: vec![CrownBounds::default()] };
        let mut meshes = HashMap::new();
        for instance in &scene.instances {
            if instance.flags & FOLIAGE == 0 { result.ids.push(0); continue; }
            let id = *meshes.entry((instance.first_cluster, instance.cluster_count)).or_insert_with(|| {
                let mut lo = Vec3::splat(f32::INFINITY); let mut hi = Vec3::splat(f32::NEG_INFINITY);
                let start = instance.first_cluster as usize;
                let end = start.saturating_add(instance.cluster_count as usize).min(scene.clusters.len());
                for c in scene.clusters.get(start..end).unwrap_or_default() {
                    if c.own_error != 0.0 { continue; }
                    let Some(m) = scene.materials.get(c.material as usize) else { continue; };
                    if m.flags & (ALPHA_TEST | THIN_FOLIAGE) == 0 || m.flags & GRASS != 0 { continue; }
                    for ti in c.first_tri..c.first_tri.saturating_add(c.tri_count) {
                        let Some(&tri) = scene.tris.get(ti as usize) else { continue; };
                        for corner in 0..3 {
                            let local = ((tri >> (corner * 8)) & 255) as usize;
                            let Some(v) = scene.cluster_verts.get(c.first_vert as usize + local).and_then(|i| scene.vertices.get(*i as usize)) else { continue; };
                            let p = Vec3::from(v.pos);
                            if p.is_finite() { lo = lo.min(p); hi = hi.max(p); }
                        }
                    }
                }
                let half = (hi - lo) * 0.5;
                // A flat source sheet cannot define a volumetric crown. Keep
                // the legacy fallback for unsupported/untagged foliage only.
                if !half.is_finite() || half.min_element() <= 0.001 { return 0; }
                let centre = (hi + lo) * 0.5;
                let id = result.bounds.len() as u32;
                result.bounds.push(CrownBounds { centre: [centre.x, centre.y, centre.z, 1.0], half: [half.x, half.y, half.z, 0.0] });
                id
            });
            result.ids.push(id);
        }
        result
    }

    fn packed(&self) -> Vec<u32> {
        let mut data = self.ids.clone();
        data.extend_from_slice(bytemuck::cast_slice(&self.bounds));
        data
    }

    fn crown(&self, index: usize, instance: &GpuInstance) -> (Vec3, Vec3) {
        let id = self.ids.get(index).copied().unwrap_or(0) as usize;
        if id == 0 { return legacy_crown(instance); }
        let local = self.bounds[id]; let p = Vec3::from_slice(&local.centre); let r = Vec3::from_slice(&local.half);
        let centre = Vec3::from_array(std::array::from_fn(|k| Vec3::from_slice(&instance.rows[k]).dot(p) + instance.rows[k][3]));
        let radii = Vec3::from_array(std::array::from_fn(|k| Vec3::from_slice(&instance.rows[k]).abs().dot(r)));
        (centre, radii)
    }

    fn proxy(&self, index: usize, instance: &GpuInstance, source_bounds: bool) -> (Vec3, Vec3) {
        if source_bounds { self.crown(index, instance) } else { legacy_crown(instance) }
    }
}
fn crown_mass(r: Vec3) -> f64 {
    (8.0 * std::f64::consts::PI / 15.0) * f64::from(r.x) * f64::from(r.y) * f64::from(r.z)
}
fn footprint_bound(r: Vec3, pitch: f32) -> u64 {
    [r.x, r.y, r.z].into_iter().map(|v| ((2.0 * v / pitch).ceil() as u64) + 2).product()
}
/// Whether the fill can write a crown, and whether it needs the row-by-row
/// `large` pass. One thread fills a crown of up to MAX_CROWN_CELLS cells per
/// level. A larger one (SpaceRacer's 80-650 m trees) is filled one row per
/// thread without normalization, which is exact only when the pitch is at
/// most an eighth of its smallest radius; the coarse level (24 m or more)
/// still fits one thread. Compact support has no row path.
fn crown_supported(r: Vec3, compact: bool) -> Option<bool> {
    if footprint_bound(r, FINE_PITCHES[0]) <= MAX_CROWN_CELLS { return Some(false); }
    let rows = !compact && footprint_bound(r, 24.0) <= MAX_CROWN_CELLS
        && FINE_PITCHES.iter().all(|&p| footprint_bound(r, p) <= MAX_CROWN_CELLS || r.min_element() >= 8.0 * p);
    rows.then_some(true)
}
/// Largest power-of-two fixed-point scale (at most 65536) that keeps a sum
/// of `bound` mass, rounded once per crown, under half of u32.
fn fixed_scale(bound: f64, count: usize) -> Option<f32> {
    let budget = (u32::MAX as f64 * 0.5 - count as f64) / bound.max(1.0);
    let scale = 2.0f64.powf(budget.log2().floor()).min(65_536.0) as f32;
    (scale.is_finite() && scale > 0.0).then_some(scale)
}
/// Mass bounds per level: a fine cell holds at most its own volume of one
/// crown (twice it, for the clumping factor and rounding), so giant crowns
/// do not coarsen the fixed point of the fine levels. The coarse pitch moves
/// with the layout, so its bound is the whole scene's mass.
#[derive(Clone, Copy, Default)]
struct MassBounds { fine: [f64; 2], total: f64 }
impl MassBounds {
    fn crown(m: f64) -> Self {
        Self { fine: FINE_PITCHES.map(|p| m.min(2.0 * f64::from(p).powi(3))), total: m }
    }
    fn add(&mut self, o: Self, sign: f64) {
        for k in 0..2 { self.fine[k] += sign * o.fine[k]; }
        self.total += sign * o.total;
    }
    fn scales(&self, count: usize) -> Option<[f32; 3]> {
        // A float sum kept across edits; the 1e-9 margin covers its rounding.
        let m = |v: f64| (v * (1.0 + 1e-9)).max(0.0);
        Some([fixed_scale(m(self.fine[0]), count)?, fixed_scale(m(self.fine[1]), count)?, fixed_scale(m(self.total), count)?])
    }
}

fn choose_layout(receivers: &[Vec3], foliage_y: [f32; 2], previous_pitch: f32) -> Layout {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &p in receivers.iter().filter(|p| p.is_finite()) { lo = lo.min(p); hi = hi.max(p); }
    if !lo.is_finite() { lo = Vec3::ZERO; hi = Vec3::ZERO; }
    let centre = lo * 0.5 + hi * 0.5;
    let low_y = lo.y.min(foliage_y[0]);
    let high_y = hi.y.max(foliage_y[1]);
    let coarse_centre = Vec3::new(centre.x, low_y * 0.5 + high_y * 0.5, centre.z);
    let half = (hi - lo) * 0.5;
    // All desired receivers and their light rays remain in the full-weight
    // region, even after the storage window has moved by half a snap step.
    let usable = Vec3::new(64.0, 24.0, 64.0)
        - Vec3::splat(CANOPY_SUPPORT_GUARD_CELLS + CANOPY_FADE_CELLS);
    let needed = Vec3::new(half.x + RENDER_REACH + RAY_GUARD,
        (high_y - low_y) * 0.5 + RAY_GUARD, half.z + RENDER_REACH + RAY_GUARD);
    let required = (needed / usable).max_element();
    let mut coarse_pitch = previous_pitch.max(24.0);
    while coarse_pitch < required { coarse_pitch *= 2.0; }
    let mut origins = [[0.0; 4]; 3];
    let mut anchors = origins;
    let half_dims = Vec3::new(64.0, 24.0, 64.0);
    for (level, pitch) in [1.5, 6.0, coarse_pitch].into_iter().enumerate() {
        let anchor = if level == 2 { coarse_centre } else { centre };
        let desired = anchor - half_dims * pitch;
        let origin = (desired / (CANOPY_SNAP_CELLS * pitch)).round() * (CANOPY_SNAP_CELLS * pitch);
        origins[level] = [origin.x, origin.y, origin.z, pitch];
        anchors[level] = [anchor.x, anchor.y, anchor.z, pitch];
    }
    Layout { origins, anchors }
}

/// A checked streamed proxy edit: per edited instance its new crown and
/// height span, and the scene's crown count, mass and mass scale after it.
pub(crate) struct ProxyBudget {
    edits: Vec<(usize, Option<[f64;2]>, Option<[f32;2]>)>, scales: [f32; 3],
    count: usize, mass: MassBounds,
}

impl CanopyClipmap {
    pub fn new(gpu: &Gpu, scene: &Scene, scene_layout: &wgpu::BindGroupLayout, used: bool, bounce_rows: u32) -> Result<Self, String> {
        let source_bounds = crate::switches::SOURCE_CROWN_BOUNDS.on();
        let compact_support = crate::switches::CANOPY_COMPACT_SUPPORT.on();
        let source_crowns = Arc::new(if source_bounds || compact_support {
            SourceCrowns::new(scene)
        } else { SourceCrowns {ids:Vec::new(),bounds:vec![CrownBounds::default()]} });
        let mut initial_crowns = vec![None; scene.instances.len()];
        let mut initial_heights = vec![None; scene.instances.len()];
        let mut foliage_y = [f32::INFINITY, f32::NEG_INFINITY];
        let mut bounds = MassBounds::default();
        let (mut large_count, mut large_bound) = (0usize, 0usize);
        let mut count = 0usize;
        for (index, instance) in scene.instances.iter().enumerate() {
            if instance.flags & FOLIAGE == 0 { continue; }
            let (centre, radii) = source_crowns.proxy(index, instance, source_bounds);
            if !centre.is_finite() || !radii.is_finite() || radii.min_element() <= 0.0
                || centre.abs().max_element() > 1_000_000.0 {
                return Err(format!("canopy instance {index} has invalid or unsupported world bounds"));
            }
            match crown_supported(radii, compact_support) {
                None => return Err(format!("canopy instance {index} exceeds {MAX_CROWN_CELLS} finest-cell work limit")),
                Some(true) => large_count += 1,
                Some(false) => {}
            }
            if footprint_bound(Vec3::splat(instance.sphere[3]), FINE_PITCHES[0]) > MAX_CROWN_CELLS { large_bound += 1; }
            initial_crowns[index] = Some([f64::from(instance.sphere[3]), crown_mass(radii)]);
            foliage_y[0] = foliage_y[0].min(centre.y - radii.y);
            foliage_y[1] = foliage_y[1].max(centre.y + radii.y);
            if compact_support {
                let (c, r) = source_crowns.crown(index, instance);
                foliage_y[0] = foliage_y[0].min(c.y-r.y);
                foliage_y[1] = foliage_y[1].max(c.y+r.y);
            }
            let (c,r)=if compact_support {source_crowns.crown(index,instance)}else{(centre,radii)};
            initial_heights[index]=Some([(centre.y-radii.y).min(c.y-r.y),(centre.y+radii.y).max(c.y+r.y)]);
            bounds.add(MassBounds::crown(crown_mass(radii)), 1.0);
            count += 1;
        }
        if count > MAX_FOLIAGE { return Err(format!("canopy has {count} crowns; maximum is {MAX_FOLIAGE}")); }
        if large_count > MAX_LARGE_CROWNS { return Err(format!("canopy has {large_count} giant crowns; maximum is {MAX_LARGE_CROWNS}")); }
        if count == 0 { foliage_y = [0.0, 0.0]; }
        // A cell receives at most its level's mass bound. Leave a factor-two
        // margin for float/rounding error and one integer per tree.
        // Integrated mass quantization remains useful even in huge far cells.
        let mass_scales = bounds.scales(count).ok_or("canopy fixed-point mass scale is not representable")?;
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("canopy clipmap fill"), entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D3 }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None },
            ],
        });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("canopy clipmap"), bind_group_layouts: &[Some(scene_layout), Some(&layout)], immediate_size: 0,
        });
        let pipeline = |label, source: std::borrow::Cow<'static, str>, entry| {
            let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(source) });
            gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label), layout: Some(&pipeline_layout), module: &module, entry_point: Some(entry),
                compilation_options: Default::default(), cache: gpu.pipeline_cache(),
            })
        };
        let pipelines = crate::frame::VbOnly(used.then(|| [
            pipeline("canopy mass fill", include_str!("shaders/canopy_fill.wgsl").into(), "main"),
            pipeline("canopy giant crown fill", include_str!("shaders/canopy_fill.wgsl").into(), "large"),
            pipeline("canopy mass to density", include_str!("shaders/canopy_filter.wgsl").into(), "main")]));
        let source_buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shared source crown bounds"), contents: bytemuck::cast_slice(&source_crowns.packed()), usage: wgpu::BufferUsages::STORAGE,
        });
        let resources = view_resources(gpu, &layout, &source_buffer, compact_support, CANOPY_DIMS[1] * CANOPY_SLABS + bounce_rows);
        Ok(Self { texture: resources.texture, view: resources.view, scratch: resources.scratch, atomic: resources.atomic,
            uniform: resources.uniform, bind: resources.bind, indirect: resources.indirect, bind_layout: layout,
            pipelines, cache: Mutex::new(Cache::default()),
            initial_crowns: Arc::new(initial_crowns), initial_heights: Arc::new(initial_heights), crown_count: count, crown_mass: bounds, foliage_y, mass_scales, large_bound, source_crowns, source_buffer,
            compact_support, source_bounds })
    }

    /// Create an independent persistent view without reloading scene data or
    /// recompiling pipelines. A view's receiver slice must contain only that
    /// camera's position, target and lookahead, never the other players.
    /// Cache state starts empty: no inherited union/spread-dependent pitch.
    pub fn fork_view(&self, gpu: &Gpu) -> Self {
        let resources = view_resources(gpu, &self.bind_layout, &self.source_buffer, self.compact_support, self.texture.height());
        Self { texture: resources.texture, view: resources.view, scratch: resources.scratch, atomic: resources.atomic,
            uniform: resources.uniform, bind: resources.bind, indirect: resources.indirect, bind_layout: self.bind_layout.clone(),
            pipelines: crate::frame::VbOnly(self.pipelines.0.clone()), cache: Mutex::new(Cache::default()),
            initial_crowns: Arc::clone(&self.initial_crowns), initial_heights: Arc::clone(&self.initial_heights), crown_count: self.crown_count, crown_mass: self.crown_mass,
            foliage_y: self.foliage_y, mass_scales: self.mass_scales, large_bound: self.large_bound,
            source_crowns: Arc::clone(&self.source_crowns), source_buffer: self.source_buffer.clone(),
            compact_support: self.compact_support, source_bounds: self.source_bounds }
    }

    /// Validate a geometry-free proxy replacement and recompute the fixed-point
    /// mass budget. GPU texture/pipelines remain resident; every view shares
    /// the new metadata. Do not bypass overflow checks for streamed vegetation.
    pub(crate) fn prepare_proxy_update(&self, first: usize, instances: &[GpuInstance]) -> Result<ProxyBudget, String> {
        self.prepare_proxy_edits(instances.iter().enumerate().map(|(i,s)|(first+i,s)))
    }
    /// Checks streamed edits against the crown budget from the kept count
    /// and mass, in time proportional to the edits. (It cloned and walked
    /// every instance's crown: several ms per forest recentre, Joep's
    /// playtest, 9 November.)
    pub(crate) fn prepare_proxy_edits<'a>(&self, edits:impl IntoIterator<Item=(usize,&'a GpuInstance)>)->Result<ProxyBudget,String> {
        let (mut count,mut mass)=(self.crown_count as i64,self.crown_mass);
        let mut out:Vec<(usize,Option<[f64;2]>,Option<[f32;2]>)>=Vec::new();
        // Streamed edits arrive in owner order; only unordered ones need a sort
        // to reject repeats (a HashSet cost ms on the 86k-root first load).
        let (mut last,mut ordered)=(None::<usize>,true);
        for (i,instance) in edits {
            if i>=self.initial_crowns.len(){return Err("canopy proxy range exceeds reserved scene".into());}
            if instance.cluster_count!=0 || self.source_crowns.ids.get(i).copied().unwrap_or(0)!=0 {return Err("canopy relocation only supports geometry-free proxies".into());}
            if last.is_some_and(|l|i<=l) {ordered=false;}
            last=Some(i);
            if let Some(old)=self.initial_crowns[i] {count-=1;mass.add(MassBounds::crown(old[1]),-1.0);}
            if instance.flags & FOLIAGE == 0 {out.push((i,None,None));continue;}
            let (c,r)=legacy_crown(instance);
            if !c.is_finite() || !r.is_finite() || r.min_element()<=0.0 || c.abs().max_element()>1_000_000.0 ||
                !instance.scale.is_finite() || instance.scale<=0.0 || footprint_bound(r,1.5)>MAX_CROWN_CELLS {
                return Err("streamed canopy exceeds finite world/work bounds".into());
            }
            let m=crown_mass(r);count+=1;mass.add(MassBounds::crown(m),1.0);
            out.push((i,Some([instance.sphere[3] as f64,m]),Some([c.y-r.y,c.y+r.y])));
        }
        if !ordered {
            let mut ids:Vec<usize>=out.iter().map(|e|e.0).collect();ids.sort_unstable();
            if ids.windows(2).any(|w|w[0]==w[1]) {return Err("canopy proxy edit repeats an instance".into());}
        }
        if count<0 || count as usize>MAX_FOLIAGE {return Err("streamed canopy exceeds crown budget".into());}
        let scales=mass.scales(count as usize).ok_or("streamed canopy mass budget is not representable")?;
        Ok(ProxyBudget {edits:out,scales,count:count as usize,mass})
    }
    /// Applies a checked edit to every view at once. The views share one crown
    /// table, so it is edited in place once instead of copied per view (each
    /// copy of the whole table cost about a millisecond per forest recentre).
    pub(crate) fn commit_proxy_update_all(views: &mut [Self], budget: &ProxyBudget) {
        let Some(first)=views.first_mut() else {return};
        let mut crowns=std::mem::take(&mut first.initial_crowns);
        let mut heights=std::mem::take(&mut first.initial_heights);
        for view in views.iter_mut().skip(1) {view.initial_crowns=Arc::default();view.initial_heights=Arc::default();}
        {
            let c=Arc::make_mut(&mut crowns);let h=Arc::make_mut(&mut heights);
            for &(i,crown,height) in &budget.edits {c[i]=crown;h[i]=height;}
        }
        let mut y=[f32::INFINITY,f32::NEG_INFINITY];
        for s in heights.iter().flatten() {y[0]=y[0].min(s[0]);y[1]=y[1].max(s[1]);}
        if budget.count==0 {y=[0.0,0.0];}
        for view in views.iter_mut() {
            view.initial_crowns=Arc::clone(&crowns);view.initial_heights=Arc::clone(&heights);
            view.crown_count=budget.count;view.crown_mass=budget.mass;
            view.foliage_y=y;view.mass_scales=budget.scales;
            *view.cache.lock().unwrap()=Cache::default();
        }
    }

    /// Call before changing the shared instance buffer. Rigid motion is valid;
    /// new crowns, rescaling, or leaving the initial height envelope require a
    /// renderer rebuild so integer mass bounds remain checked, never wrapped.
    pub fn validate_update(&self, first: usize, instances: &[GpuInstance]) -> Result<(), String> {
        for (offset, instance) in instances.iter().enumerate() {
            if instance.flags & FOLIAGE == 0 { continue; }
            let index = first.checked_add(offset).ok_or("canopy update index overflow")?;
            let [original, original_mass] = self.initial_crowns.get(index).copied().flatten()
                .ok_or_else(|| format!("new foliage at instance {index} requires renderer rebuild"))?;
            let original = original as f32;
            // Rotation matrix normalization may perturb a bounding radius by
            // a few ulps. The fixed-point budget has a factor-two margin;
            // this tolerance does not permit an actual art/geometry rescale.
            let radius_tolerance = original.abs().max(1.0) * 1e-5;
            if !instance.sphere[3].is_finite() || (instance.sphere[3] - original).abs() > radius_tolerance {
                return Err(format!("rescaling foliage instance {index} requires renderer rebuild"));
            }
            let (centre, radii) = self.source_crowns.proxy(index, instance, self.source_bounds);
            // Preserve the original fixed-point precision. The existing 2x
            // headroom covers ordinary rigid envelope changes; an extreme
            // rotated/squeezed envelope must rebuild, never overflow atomics.
            if crown_mass(radii) > original_mass * 2.0 {
                return Err(format!("foliage instance {index} exceeded its validated mass envelope; rebuild renderer"));
            }
            if !centre.is_finite() || !radii.is_finite() || radii.min_element() <= 0.0
                || centre.abs().max_element() > 1_000_000.0
                || instance.rows.iter().flatten().any(|v| !v.is_finite())
                || !instance.scale.is_finite() || instance.scale <= 0.0
                || crown_supported(radii, self.compact_support).is_none_or(|large| large && self.large_bound > MAX_LARGE_CROWNS)
                || centre.y - radii.y < self.foliage_y[0] - radius_tolerance
                || centre.y + radii.y > self.foliage_y[1] + radius_tolerance {
                return Err(format!("foliage instance {index} left its validated world/height envelope; rebuild renderer"));
            }
            if self.compact_support {
                let (c, r) = self.source_crowns.crown(index, instance);
                if !c.is_finite() || !r.is_finite() || c.y-r.y < self.foliage_y[0]-radius_tolerance
                    || c.y+r.y > self.foliage_y[1]+radius_tolerance {
                    return Err(format!("foliage instance {index} left its source support envelope; rebuild renderer"));
                }
            }
        }
        Ok(())
    }

    pub fn needs_update(&self, receivers: &[Vec3], foliage_revision: u64) -> bool {
        let cache = self.cache.lock().unwrap();
        let layout = choose_layout(receivers, self.foliage_y, cache.coarse_pitch);
        cache.origins != Some(layout.origins) || cache.revision != foliage_revision
    }

    /// Emits two timestamp intervals only when a level actually changes.
    /// The caller must use `needs_update` before reserving its query indices.
    pub fn prepare(&self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder,
        scene_bind: &wgpu::BindGroup, instance_count: u32, receivers: &[Vec3], foliage_revision: u64,
        timestamps: [Option<(&wgpu::QuerySet, u32)>; 2]) -> CanopyFrame {
        let mut cache = self.cache.lock().unwrap();
        let layout = choose_layout(receivers, self.foliage_y, cache.coarse_pitch);
        let mut dirty = 0u32;
        for level in 0..3 {
            if cache.revision != foliage_revision || cache.origins.is_none_or(|o| o[level] != layout.origins[level]) {
                dirty |= 1 << level;
            }
        }
        if dirty != 0 {
            let large_word = COUNT * 3 * if self.compact_support { 3 } else { 1 };
            let [s0, s1, s2] = self.mass_scales;
            let fill_uniform = FillUniform { origins: layout.origins, dims: [128, 48, 128, large_word as u32],
                mass: [s2, 1.0 / s2, CROWN_EXTINCTION, clumping_on() as u32 as f32], state: [dirty, instance_count, self.source_crowns.ids.len() as u32,
                    self.source_bounds as u32 | ((self.compact_support as u32)<<1)], scales: [s0, s1, s2, 0.0] };
            gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&fill_uniform));
            // Indirect arguments for `large`: one thread per resident (y, z)
            // row in groups of 64, one group row per listed crown.
            gpu.queue.write_buffer(&self.atomic, large_word * 4, bytemuck::cast_slice(&[48u32 * 128 / 64, 0, 1, 0]));
            for level in 0..3 {
                let bytes = COUNT * 4 * if self.compact_support { 3 } else { 1 };
                if dirty & (1 << level) != 0 { encoder.clear_buffer(&self.atomic, level as u64 * bytes, Some(bytes)); }
            }
            for (index, pipeline) in self.pipelines.iter().enumerate() {
                if index == 1 {
                    if self.large_bound == 0 { continue; }
                    encoder.copy_buffer_to_buffer(&self.atomic, large_word * 4, &self.indirect, 0, 16);
                }
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(["canopy clipmap fill", "canopy giant crown fill", "canopy clipmap filter"][index]),
                    timestamp_writes: [timestamps[0], None, timestamps[1]][index].map(|(query_set, i)| wgpu::ComputePassTimestampWrites {
                        query_set, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1),
                    }),
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, scene_bind, &[]);
                pass.set_bind_group(1, &self.bind, &[]);
                match index {
                    0 => {
                        let groups = instance_count.div_ceil(64).max(1);
                        pass.dispatch_workgroups(groups.min(65535), groups.div_ceil(65535), 1);
                    }
                    1 => pass.dispatch_workgroups_indirect(&self.indirect, 0),
                    _ => pass.dispatch_workgroups(16, 36, 16),
                }
            }
            cache.origins = Some(layout.origins);
            cache.revision = foliage_revision;
            cache.coarse_pitch = layout.origins[2][3];
        }
        CanopyFrame { view: self.view.clone(), texture: self.texture.clone(), scratch: self.scratch.clone(), origins: layout.origins,
            anchors: layout.anchors, dims: CANOPY_DIMS, updated_levels: dirty, compact_support: self.compact_support }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source_scene() -> Scene {
        use crate::cluster::{ClusterMesh, Part, Vertex};
        use crate::scene::Material;
        let mut scene = Scene::default();
        for flags in [0, ALPHA_TEST] {
            scene.materials.push(Material { tint: [1.0; 3], layer: -1, roughness: 1.0, flags, scale: 1.0, metal: 0.0 });
        }
        let box_vertices = |lo:Vec3,hi:Vec3| -> Vec<Vertex> {
            (0..8).map(|i| Vertex { pos:std::array::from_fn(|a| if i&(1<<a)==0 {lo[a]} else {hi[a]}), normal:[0.0,1.0,0.0], uv:[0.0;2] }).collect()
        };
        let indices = [0,2,1,1,2,3,4,5,6,5,7,6,0,1,4,1,5,4,2,6,3,3,6,7,0,4,2,2,4,6,1,3,5,3,7,5];
        let trunk = box_vertices(Vec3::new(-0.3,0.0,-0.3),Vec3::new(0.3,18.0,0.3));
        let leaves = box_vertices(Vec3::new(-2.0,7.0,-3.0),Vec3::new(2.0,16.0,3.0));
        let mesh = ClusterMesh::build(&[Part {vertices:&trunk,indices:&indices,material:0}, Part {vertices:&leaves,indices:&indices,material:1}]);
        let id = scene.add_mesh(&mesh);
        for transform in [glam::Affine3A::IDENTITY, glam::Affine3A::from_scale_rotation_translation(Vec3::new(2.0,0.5,1.0),glam::Quat::from_rotation_y(0.73),Vec3::new(-7.0,11.0,4.0))] {
            scene.add_instance(id,transform);scene.mark_foliage();
        }
        scene
    }

    #[test]
    fn source_leaf_bounds_exclude_stem_and_share_mesh_data() {
        let scene = source_scene(); let source = SourceCrowns::new(&scene);
        assert_eq!(source.bounds.len(),2); assert_eq!(source.ids,vec![1,1]);
        let (c,r) = source.crown(0,&scene.instances[0]);
        assert!(c.abs_diff_eq(Vec3::new(0.0,11.5,0.0),1e-6));
        assert!(r.abs_diff_eq(Vec3::new(2.0,4.5,3.0),1e-6));
        assert_eq!(c.y-r.y,7.0,"the bare stem must not become a low canopy");
        assert_eq!(source.packed().len()*4,2*4+2*32);
    }

    #[test]
    fn source_crown_envelope_follows_actual_nonuniform_transform() {
        let scene = source_scene(); let source = SourceCrowns::new(&scene);
        let inst = &scene.instances[1]; let (c,r) = source.crown(1,inst);
        let xf = glam::Affine3A::from_scale_rotation_translation(Vec3::new(2.0,0.5,1.0),glam::Quat::from_rotation_y(0.73),Vec3::new(-7.0,11.0,4.0));
        let mut lo = Vec3::splat(f32::INFINITY); let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for x in [-2.0,2.0] {for y in [7.0,16.0] {for z in [-3.0,3.0] {
            let p = xf.transform_point3(Vec3::new(x,y,z)); lo=lo.min(p);hi=hi.max(p);
        }}}
        assert!((c-r).abs_diff_eq(lo,2e-6)); assert!((c+r).abs_diff_eq(hi,2e-6));
        assert_eq!(r.y,2.25,"vertical scale must not be replaced by largest axis scale");
        assert!(crown_mass(r)<=crown_mass(Vec3::splat(inst.sphere[3])));
    }

    #[test]
    fn untagged_opaque_foliage_keeps_legacy_fallback() {
        let mut scene = source_scene(); scene.materials[1].flags=0;
        let source = SourceCrowns::new(&scene); assert_eq!(source.ids,vec![0,0]);
        assert_eq!(source.crown(0,&scene.instances[0]),legacy_crown(&scene.instances[0]));
    }

    #[test]
    fn giant_crowns_fill_by_rows_and_keep_fine_precision() {
        // An ordinary spruce crown fits one thread.
        assert_eq!(crown_supported(Vec3::new(3.0, 6.0, 3.0), false), Some(false));
        // SpaceRacer's 400 m tree: rows at 1.5 and 6 m, one thread at 24 m.
        let giant = Vec3::new(60.0, 100.0, 60.0);
        assert_eq!(crown_supported(giant, false), Some(true));
        assert_eq!(crown_supported(giant, true), None, "compact support has no row path");
        // Too thin for the unnormalized row path at 6 m.
        assert_eq!(crown_supported(Vec3::new(300.0, 20.0, 300.0), false), None);
        // A crown too large for one thread even at the coarse level.
        assert_eq!(crown_supported(Vec3::splat(500.0), false), None);
        // Giant crowns must not quantize the fine levels away.
        let mut bounds = MassBounds::default();
        for _ in 0..2000 { bounds.add(MassBounds::crown(crown_mass(giant)), 1.0); }
        for _ in 0..100_000 { bounds.add(MassBounds::crown(crown_mass(Vec3::new(3.0, 6.0, 3.0))), 1.0); }
        let scales = bounds.scales(102_000).unwrap();
        assert!(scales[0] >= 1024.0 && scales[1] >= 16.0, "{scales:?}");
        assert!(scales[2] * bounds.total as f32 <= u32::MAX as f32 * 0.5);
    }

    #[test]
    fn storage_and_uniform_contract_are_bounded() {
        assert_eq!(std::mem::size_of::<FillUniform>(), 112);
        assert_eq!(COUNT * 3 * (4 + 8), 27 * 1024 * 1024);
        assert_eq!(4 * COUNT * 3 * (4 + 8), 108 * 1024 * 1024);
        assert_eq!(std::mem::offset_of!(FillUniform, state), 80);
    }

    #[test]
    fn continuous_centres_do_not_jump_when_storage_recentres() {
        let a = choose_layout(&[Vec3::new(5.999, 0.0, 0.0)], [-10.0, 100.0], 24.0);
        let b = choose_layout(&[Vec3::new(6.001, 0.0, 0.0)], [-10.0, 100.0], 24.0);
        assert_ne!(a.origins[0], b.origins[0]);
        assert!((b.anchors[0][0] - a.anchors[0][0] - 0.002).abs() < 1e-5);
        for layout in [a, b] { for level in 0..3 {
            let p = layout.origins[level][3];
            let origin = Vec3::from_slice(&layout.origins[level]);
            let anchor = Vec3::from_slice(&layout.anchors[level]);
            let snapped_centre = origin + Vec3::new(64.0, 24.0, 64.0) * p;
            assert!((anchor - snapped_centre).abs().max_element() <= 4.0 * p + 1e-3);
        }}
    }

    #[test]
    fn far_level_covers_spread_players_and_high_hills_with_full_weight() {
        let cameras = [Vec3::new(-1800.0, -20.0, -1200.0), Vec3::new(1800.0, 400.0, 1200.0)];
        let layout = choose_layout(&cameras, [-100.0, 1000.0], 24.0);
        let pitch = layout.origins[2][3];
        let anchor = Vec3::from_slice(&layout.anchors[2]);
        let full = Vec3::new(51.0, 11.0, 51.0) * pitch;
        for p in cameras {
            let d = (p - anchor).abs();
            assert!(d.x + RENDER_REACH + RAY_GUARD <= full.x);
            assert!(d.z + RENDER_REACH + RAY_GUARD <= full.z);
        }
        assert!(1000.0 - anchor.y + RAY_GUARD <= full.y);
        assert!(anchor.y + 100.0 + RAY_GUARD <= full.y);
        let reunited = choose_layout(&[Vec3::ZERO], [-100.0, 1000.0], pitch);
        assert_eq!(reunited.origins[2][3], pitch);
    }

    #[test]
    fn kernels_have_known_mass_and_scale_cubically() {
        let r = Vec3::new(2.0, 5.0, 3.0);
        assert!((crown_mass(r) - 16.0 * std::f64::consts::PI).abs() < 1e-12);
        assert!((crown_mass(r * 2.0) / crown_mass(r) - 8.0).abs() < 1e-12);
    }

    // Independent f64 quadrature oracle for the cell-average construction.
    // It has no resident-grid loop or shader index arithmetic. Translation
    // exercises centre sampling versus overlap integration, including a
    // complete small crown wholly between a coarse cell's sample centres.
    fn numeric_cells(centre: [f64; 3], radii: [f64; 3], pitch: f64) -> Vec<f64> {
        let mut cells = Vec::new();
        let low: [i32; 3] = std::array::from_fn(|a| ((centre[a] - radii[a]) / pitch).floor() as i32);
        let high: [i32; 3] = std::array::from_fn(|a| ((centre[a] + radii[a]) / pitch).floor() as i32);
        let fine = pitch <= radii.into_iter().fold(f64::INFINITY, f64::min) * 0.5;
        let nodes = [-(3.0f64 / 5.0).sqrt(), 0.0, (3.0f64 / 5.0).sqrt()];
        let weights = [5.0 / 9.0, 8.0 / 9.0, 5.0 / 9.0];
        for z in low[2]..=high[2] { for y in low[1]..=high[1] { for x in low[0]..=high[0] {
            let base = [x, y, z].map(|i| f64::from(i) * pitch);
            let sample = |p: [f64; 3]| (1.0 - (0..3).map(|a| ((p[a] - centre[a]) / radii[a]).powi(2)).sum::<f64>()).max(0.0);
            if fine { cells.push(sample(base.map(|v| v + pitch * 0.5)) * pitch.powi(3)); continue; }
            let lo: [f64; 3] = std::array::from_fn(|a| base[a].max(centre[a] - radii[a]));
            let hi: [f64; 3] = std::array::from_fn(|a| (base[a] + pitch).min(centre[a] + radii[a]));
            let half: [f64; 3] = std::array::from_fn(|a| (hi[a] - lo[a]).max(0.0) * 0.5);
            let middle: [f64; 3] = std::array::from_fn(|a| (hi[a] + lo[a]) * 0.5);
            let mut integral = 0.0;
            for k in 0..27 {
                let n = [k % 3, k / 3 % 3, k / 9];
                let p = std::array::from_fn(|a| middle[a] + half[a] * nodes[n[a]]);
                integral += sample(p) * n.map(|i| weights[i]).into_iter().product::<f64>();
            }
            cells.push(integral * half.into_iter().product::<f64>());
        }}}
        cells
    }

    #[test]
    fn translated_small_and_large_crowns_preserve_mass_on_all_grids() {
        for radii in [[0.3, 0.7, 0.4], [3.0, 5.0, 3.5]] {
            let exact = 8.0 * std::f64::consts::PI / 15.0 * radii.into_iter().product::<f64>();
            for pitch in [1.5, 6.0, 24.0, 96.0] {
                for phase in [-1.000001, -1.0, -0.999999, -0.5, 0.0, 0.499999, 0.5, 0.500001, 0.999999] {
                    let cells = numeric_cells([phase * pitch, 0.37 * pitch, -0.23 * pitch], radii, pitch);
                    let integral: f64 = cells.iter().sum();
                    assert!(integral > 0.0, "coarse centre sampling lost a whole crown");
                    assert!((integral / exact - 1.0).abs() < 0.15, "bad overlap quadrature: {integral} / {exact}");
                    // The actual scheme preserves analytic mass before window
                    // clipping. Integer deposition's remaining error is at
                    // most half a quantum for every nonzero cell.
                    let encoded: f64 = cells.iter().map(|w| (w * exact / integral * 128.0).round()).sum();
                    let rounding_bound = cells.iter().filter(|w| **w > 0.0).count() as f64 * 0.5 / 128.0;
                    assert!((encoded / 128.0 - exact).abs() <= rounding_bound + 1e-10);
                    assert!(encoded > 0.0);
                    let near_density_integral: f64 = cells.iter().map(|w| (w * exact / integral / pitch.powi(3)) * pitch.powi(3)).sum();
                    assert!((near_density_integral - exact).abs() < exact * 1e-12);
                }
            }
        }
    }

    fn compact_kernel(u:f64,lo:f64,hi:f64,width:f64)->f64 {
        let smooth = |t:f64| {let t=t.clamp(0.0,1.0);t*t*(3.0-2.0*t)};
        let lower=if lo<=-1.0 {1.0} else {smooth((u-lo)/width)};
        let upper=if hi>=1.0 {1.0} else {smooth((hi-u)/width)};
        (1.0-u.abs()).max(0.0)*lower*upper
    }

    fn compact_integral(lo:f64,hi:f64,width:f64)->f64 {
        let cuts=[lo,lo+width,0.0f64.clamp(lo+width,hi-width),hi-width,hi];
        let nodes=[-(3.0f64/5.0).sqrt(),0.0,(3.0f64/5.0).sqrt()];
        let weights=[5.0/9.0,8.0/9.0,5.0/9.0];
        let mut integral=0.0;
        for pair in cuts.windows(2) {
            let at=0.0f64.clamp(pair[0],pair[1]);
            for (a,b) in [(pair[0],at),(at,pair[1])] {
                let middle=(a+b)*0.5;let half=(b-a)*0.5;
                for i in 0..3 {integral+=half*weights[i]*compact_kernel(middle+half*nodes[i],lo,hi,width);}
            }
        }
        integral
    }

    fn compact_cell(height:f64,centre:f64,pitch:f64,support:[f64;2],mass:f64)->f64 {
        let lo=(((support[0]-centre)/pitch).clamp(-1.0,1.0)*1024.0).ceil()/1024.0;
        let hi=(((support[1]-centre)/pitch).clamp(-1.0,1.0)*1024.0).floor()/1024.0;
        if hi<=lo {return 0.0;}
        let width=(0.25*(hi-lo)).min(0.5);
        let integral=compact_integral(lo,hi,width);
        mass/pitch.powi(3)/integral*compact_kernel((height-centre)/pitch,lo,hi,width)
    }

    #[test]
    fn compact_tent_normalization_matches_independent_numeric_integration() {
        assert_eq!(compact_integral(-1.0,1.0,0.5),1.0,"unclipped cells retain the original tent");
        // Independent midpoint quadrature catches the tent kink occurring
        // inside either taper, not only inside the central polynomial piece.
        for (lo,hi) in [(-1.0,1.0),(-0.9,-0.02),(-0.01,0.02),(-0.01,0.95),(-0.95,0.01),(0.02,0.9)] {
            let width=(0.25f64*(hi-lo)).min(0.5);
            let exact=compact_integral(lo,hi,width);
            let n=40_000;let step=(hi-lo)/n as f64;
            let numeric=(0..n).map(|i| compact_kernel(lo+(i as f64+0.5)*step,lo,hi,width)*step).sum::<f64>();
            assert!(exact.is_finite() && exact>0.0);
            assert!((numeric/exact-1.0).abs()<1e-8,"{lo}..{hi}: {numeric} vs {exact}");
        }
    }

    #[test]
    fn compact_source_support_keeps_air_clear_without_losing_cell_mass() {
        let scene=source_scene();let sources=SourceCrowns::new(&scene);
        let (centre,radius)=sources.crown(0,&scene.instances[0]);
        let support=[f64::from(centre.y-radius.y),f64::from(centre.y+radius.y)];
        assert_eq!(support,[7.0,16.0]);
        let (pitch,cell_centre,mass)=(24.0f64,12.0f64,200.0f64);
        // The old tent is nonzero at20m: FOUR metres above all source leaves.
        assert!((1.0f64-(20.0-cell_centre).abs()/pitch).max(0.0)>0.0);
        for height in [6.99,16.001,20.0,35.9] {
            assert_eq!(compact_cell(height,cell_centre,pitch,support,mass),0.0);
        }
        let n=40_000;let step=2.0*pitch/n as f64;
        let integrated=(0..n).map(|i| compact_cell(cell_centre-pitch+(i as f64+0.5)*step,cell_centre,pitch,support,mass)*step).sum::<f64>()*pitch* pitch;
        // X/Z tent integrals are each pitch. Y is numerically integrated.
        assert!((integrated/mass-1.0).abs()<1e-7,"{integrated} != {mass}");
    }

    #[test]
    fn compact_overlap_and_lod_blend_preserve_zero_above_source_union() {
        // Conservatively union two overlapping crowns in a coarse cell. We
        // intentionally do not claim to recover gaps within that union.
        let supports=[[7.0f64,16.0],[11.0,20.0]];
        let union=[supports[0][0].min(supports[1][0]),supports[0][1].max(supports[1][1])];
        for height in [20.01,21.0,35.0] {
            let levels=[(1.5,19.5),(6.0,21.0),(24.0,12.0)].map(|(p,c)|compact_cell(height,c,p,union,300.0));
            for weight in [0.0,0.1,0.5,0.9,1.0] {
                assert_eq!(levels[0]*weight+levels[1]*(1.0-weight),0.0);
                assert_eq!(levels[1]*weight+levels[2]*(1.0-weight),0.0);
            }
        }
        for pitch in [1.5,6.0,24.0] {
            let centre=(13.0f64/pitch).floor()*pitch+pitch*0.5;
            let n=40_000;let step=2.0*pitch/n as f64;
            let integral=(0..n).map(|i| compact_cell(centre-pitch+(i as f64+0.5)*step,centre,pitch,union,300.0)*step).sum::<f64>()*pitch*pitch;
            assert!((integral/300.0-1.0).abs()<1e-7);
        }
    }

    #[test]
    fn compact_support_does_not_silently_enable_source_proxy_mass_change() {
        let scene=source_scene();let source=SourceCrowns::new(&scene);
        for (index,instance) in scene.instances.iter().enumerate() {
            assert_eq!(source.proxy(index,instance,false),legacy_crown(instance));
            assert_eq!(source.proxy(index,instance,true),source.crown(index,instance));
        }
        let ordered=|v:f32| {let b=v.to_bits();if b&0x80000000!=0 {!b} else {b^0x80000000}};
        let decode=|k:u32| f32::from_bits(if k&0x80000000!=0 {k^0x80000000} else {!k});
        let heights=[-1000.0f32,-12.3,-0.01,0.0,0.01,12.3,1000.0];
        for pair in heights.windows(2) {assert!(ordered(pair[0])<ordered(pair[1]));}
        let min_key=heights.iter().fold(0u32,|key,&y|key.max(ordered(-y)));
        let max_key=heights.iter().fold(0u32,|key,&y|key.max(ordered(y)));
        assert_eq!(-decode(min_key),-1000.0);assert_eq!(decode(max_key),1000.0);
    }

    #[test]
    fn canopy_shaders_validate() {
        for source in [include_str!("shaders/canopy_fill.wgsl"), include_str!("shaders/canopy_filter.wgsl")] {
            let module = naga::front::wgsl::parse_str(source).unwrap();
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap();
        }
    }

    // canopy_fill.wgsl clump_share, for the unresolved limit (weight 1).
    fn clump_share(r: [f64; 3]) -> f64 {
        let (a, b, c) = (r[0], r[1], r[2]);
        let p = 1.6075;
        let surface = 4.0 * std::f64::consts::PI * (((a*b).powf(p) + (a*c).powf(p) + (b*c).powf(p)) / 3.0).powf(1.0 / p);
        let tau = f64::from(CROWN_EXTINCTION) * 0.4 * 4.0 * (4.0 / 3.0 * std::f64::consts::PI * a * b * c) / surface;
        // Mean transmittance over the crown's chords, as a sphere of that
        // mean depth: depth (15/8) tau u^1.5 at area fraction u from the rim.
        let nodes: [f64; 4] = [0.0694318442, 0.3300094782, 0.6699905218, 0.9305681558];
        let weights: [f64; 4] = [0.1739274226, 0.3260725774, 0.3260725774, 0.1739274226];
        let through: f64 = nodes.iter().zip(weights).map(|(u, w)| w * (-(15.0 / 8.0) * tau * u.powf(1.5)).exp()).sum();
        (1.0 - through) / tau
    }

    #[test]
    fn clumped_crowns_let_through_the_sky_a_uniform_fog_blocks() {
        // A Poisson forest of the fill's proxy crowns (sphere radius 8-14 m),
        // cosine-weighted rays from the floor, exact chord integrals of the
        // 1 - q^2 profile. Each ray's own crowns against the same mass as
        // a uniform layer (a cell much coarser than a crown) with and
        // without clump_share.
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as f64 / (1u64 << 53) as f64 };
        let side = 400.0;
        let ext = f64::from(CROWN_EXTINCTION);
        for cover in [0.3, 0.6, 0.9] {
            let mut crowns = Vec::new();
            let mut covered = 0.0;
            while covered < cover * side * side {
                let r = 8.0 + 6.0 * rnd();
                let radii = [0.38 * r, 0.62 * r, 0.38 * r];
                crowns.push(([rnd() * side, 1.25 * r, rnd() * side], radii));
                covered += std::f64::consts::PI * radii[0] * radii[2];
            }
            let mut exact = 0.0;
            let rays = 4000;
            for _ in 0..rays {
                let o = [100.0 + 200.0 * rnd(), 0.2, 100.0 + 200.0 * rnd()];
                let (u, phi) = (rnd(), std::f64::consts::TAU * rnd());
                let d = [u.sqrt() * phi.cos(), (1.0 - u).sqrt(), u.sqrt() * phi.sin()];
                let mut tau = 0.0;
                for (c, r) in &crowns {
                    let oc: Vec<f64> = (0..3).map(|i| (o[i] - c[i]) / r[i]).collect();
                    let dd: Vec<f64> = (0..3).map(|i| d[i] / r[i]).collect();
                    let a: f64 = dd.iter().map(|v| v * v).sum();
                    let b: f64 = 2.0 * (0..3).map(|i| oc[i] * dd[i]).sum::<f64>();
                    let cc: f64 = oc.iter().map(|v| v * v).sum::<f64>() - 1.0;
                    let disc = b * b - 4.0 * a * cc;
                    if disc <= 0.0 { continue; }
                    let t0 = ((-b - disc.sqrt()) / (2.0 * a)).max(0.0);
                    let t1 = (-b + disc.sqrt()) / (2.0 * a);
                    if t1 <= t0 { continue; }
                    let f = |t: f64| -(a * t * t * t / 3.0 + b * t * t / 2.0 + cc * t);
                    tau += ext * (f(t1) - f(t0));
                }
                exact += (-tau).exp();
            }
            // The same mass as a uniform layer: its column depth over the slant path.
            let (mut mean_tau, mut mean_share) = (0.0, 0.0);
            let mass = |r: &[f64; 3]| 8.0 * std::f64::consts::PI / 15.0 * r[0] * r[1] * r[2];
            let column: f64 = crowns.iter().map(|(_, r)| mass(r)).sum::<f64>() / (side * side);
            let column_share: f64 = crowns.iter().map(|(_, r)| mass(r) * clump_share(*r)).sum::<f64>() / (side * side);
            for _ in 0..rays {
                let mu = (1.0 - rnd()).sqrt().max(0.05);
                mean_tau += (-ext * column / mu).exp();
                mean_share += (-ext * column_share / mu).exp();
            }
            let fog = mean_tau / rays as f64;
            let clumped = mean_share / rays as f64;
            let exact = exact / rays as f64;
            assert!(fog < 0.5 * exact, "cover {cover}: a uniform fog should block far more sky ({fog:.3} vs {exact:.3})");
            eprintln!("cover {cover}: fog {fog:.3} clumped {clumped:.3} exact {exact:.3}");
            assert!((clumped / exact - 1.0).abs() < 0.1, "cover {cover}: clumped {clumped:.3} vs exact {exact:.3}");
        }
    }
}
