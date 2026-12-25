//! Small, deterministic forward pass for continuous-alpha and additive surfaces.
//!
//! Only source triangles carrying blend metadata enter this pass. They reuse
//! the opaque renderer's geometry, materials and live instance transforms,
//! and sort by camera-space triangle depth per view. There is no stochastic
//! coverage, opaque depth write, shadow-map draw or ambient proxy for glass.
//!
//! Materials with a [`crate::scene::Refraction`] bend the opaque scene behind
//! them when refraction is on (`Graphics::refraction`, `KERN_REFRACTION=1`):
//! the view's HDR is copied before this pass and read, with the opaque depth,
//! through an optional fourth bind group without storage buffers.

use crate::Gpu;
use crate::frame::Camera;
use crate::scene::{GpuInstance, Scene, HIDE_IN_VIEW_SHIFT};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::collections::HashMap;
use std::sync::Mutex;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Triangle {
    vertices: [u32; 3],
    owner: u32,
    material: u32,
    alpha: f32,
    /// Bit 0 double sided, 1 additive, 2 refracts (as transparency.wgsl).
    flags: u32,
    optics: u32,
}

const DOUBLE_SIDED: u32 = 1;
const ADDITIVE: u32 = 2;
const REFRACTS: u32 = 4;
const WATER: u32 = 8;

/// Index of refraction and thickness in 16 bits each (see transparency.wgsl).
fn pack_optics(refraction: crate::scene::Refraction) -> u32 {
    let ior = (((refraction.ior.clamp(1.0, 3.0) - 1.0) / 2.0) * 65535.0).round() as u32;
    let thickness = if refraction.thickness.is_nan() { 65535 } else {
        (refraction.thickness.max(0.0) * 1e4).round().min(65535.0) as u32
    };
    ior | (thickness << 16)
}

#[derive(Clone, Copy)]
struct SortTriangle {
    owner: u32,
    center: Vec3,
    refracts: bool,
}

struct Refraction {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Groups 0..2 only: the front-depth pass writes what group 3 reads.
    front_layout: wgpu::PipelineLayout,
    // Per view: the HDR copy read by refracting glass and the depth of the
    // nearest refracting surface (or opaque, where there is none).
    targets: Mutex<Vec<Option<RefractionTargets>>>,
}

struct RefractionTargets {
    color: wgpu::Texture,
    front: wgpu::Texture,
    bind: wgpu::BindGroup,
}

/// Draw phases, in the top two bits of each order entry (transparency.wgsl).
const PHASE_BEHIND: u32 = 0;
const PHASE_FRONT: u32 = 1;
const PHASE_NEARER: u32 = 2;
const PHASE_ALL: u32 = 3;

/// Whether the renderer draws refraction for this scene.
pub(crate) fn refraction_requested(scene: &Scene) -> bool {
    scene.graphics.refraction || crate::switches::REFRACTION.on()
}

struct OrderBuffer {
    buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

impl Transparency {
    /// The motion variant made now (lazy in a browser): a game prepared
    /// ahead compiles it then, not in its first frame.
    pub(crate) fn warm_motion(&self, gpu: &Gpu) { let _ = self.pipelines.draw(gpu, true); }
}

pub(crate) struct Transparency {
    obstacles: wgpu::Buffer,
    pipelines: Pipelines,
    /// Kept to rebuild both native and DLSS pipelines when source changes.
    layout: wgpu::PipelineLayout,
    source: String,
    view_layout: wgpu::BindGroupLayout,
    geometry_layout: wgpu::BindGroupLayout,
    geometry: Mutex<BlendGeometry>,
    draws: Mutex<DrawGeometry>,
    motion_targets: Mutex<Vec<Option<wgpu::TextureView>>>,
    refraction: Option<Refraction>,
    room_reflections: bool,
}

struct Pipelines {
    draw: wgpu::RenderPipeline,
    /// With DLSS motion metadata; in a browser made on first use (the
    /// room's glass never asks, and this module is one of its slowest to
    /// compile: 3.5 s in Chrome on Windows, 29 November 2026).
    motion: std::sync::OnceLock<wgpu::RenderPipeline>,
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    /// Depth only: the nearest refracting surface per pixel.
    front: Option<wgpu::RenderPipeline>,
}

pub(crate) struct Reload {
    pipelines: Pipelines,
    source: String,
}

/// Compose the real production lighting helpers with the forward entry points.
/// Unused compute bindings are absent from the forward pipeline layout: HDR is
/// a render attachment here, never also a bound writable storage texture.
pub(crate) fn shader_source() -> String {
    format!(
        "{}\n{}",
        crate::wind::shade_source(),
        crate::shaders::source("transparency.wgsl")
    )
}

/// The forward source with the refraction group, or with its stub.
pub(crate) fn with_refraction(source: &str, refraction: bool, room_reflections: bool) -> String {
    let room = if room_reflections { "return probe_reflection(p, r, rough);" } else { "return vec4<f32>(0.0);" };
    format!("{source}\nfn glass_room_reflection(p: vec3<f32>, r: vec3<f32>, rough: f32) -> vec4<f32> {{ {room} }}\n{}", if refraction {
        include_str!("shaders/transparency_refraction.wgsl")
    } else {
        include_str!("shaders/transparency_refraction_off.wgsl")
    })
}

/// Native glass and glass with DLSS motion metadata from one composed source.
fn pipelines(gpu: &Gpu, layout: &wgpu::PipelineLayout, source: &str, front: Option<&wgpu::PipelineLayout>, room_reflections: bool) -> Pipelines {
    let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor {
        label: Some("transparent car surfaces"),
        source: wgpu::ShaderSource::Wgsl(with_refraction(source, front.is_some(), room_reflections).into()),
    });
    let front = front.map(|front_layout| gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("refracting glass front depth"),
        layout: Some(front_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("transparent_vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: None,
        multiview_mask: None,
        cache: gpu.pipeline_cache(),
    }));
    let draw = draw_pipeline(gpu, layout, &module, false);
    let motion = std::sync::OnceLock::new();
    #[cfg(not(target_arch = "wasm32"))]
    let _ = motion.set(draw_pipeline(gpu, layout, &module, true));
    Pipelines { draw, motion, module, layout: layout.clone(), front }
}

impl Pipelines {
    fn draw(&self, gpu: &Gpu, motion: bool) -> &wgpu::RenderPipeline {
        if motion { self.motion.get_or_init(|| draw_pipeline(gpu, &self.layout, &self.module, true)) } else { &self.draw }
    }
}

fn draw_pipeline(gpu: &Gpu, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, motion: bool) -> wgpu::RenderPipeline {
    {
        let mut targets = vec![Some(wgpu::ColorTargetState {
            format: wgpu::TextureFormat::Rgba16Float,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        if motion {
            targets.push(Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rg32Uint,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }));
        }
        gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("transparent car surfaces"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("transparent_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(if motion { "transparent_motion_fs" } else { "transparent_fs" }),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: gpu.pipeline_cache(),
        })
    }
}

type MeshKey = (u32, u32);
struct MeshTriangles {
    triangles: Vec<Triangle>,
    sorting: Vec<SortTriangle>,
}
struct BlendGeometry {
    templates: HashMap<MeshKey, MeshTriangles>,
    owners: HashMap<u32, GpuInstance>,
    topology_changed: bool,
}
struct DrawGeometry {
    triangles: wgpu::Buffer,
    sorting: Vec<SortTriangle>,
    orders: Vec<OrderBuffer>,
}

fn mesh_triangles(scene: &Scene, start: u32, count: u32) -> MeshTriangles {
    let mut triangles = Vec::new();
    let mut sorting = Vec::new();
    let start = start as usize;
    let end = start + count as usize;
    for cluster in &scene.clusters[start..end] {
        if cluster.own_error != 0.0 {
            continue;
        }
        let Some(blend) = scene.blended_materials.get(&cluster.material) else {
            continue;
        };
        for triangle in cluster.first_tri..cluster.first_tri + cluster.tri_count {
            let packed = scene.tris[triangle as usize];
            let indices = std::array::from_fn(|corner| {
                scene.cluster_verts
                    [cluster.first_vert as usize + ((packed >> (corner * 8)) & 255) as usize]
            });
            let center = indices
                .iter()
                .map(|&index| Vec3::from(scene.vertices[index as usize].pos))
                .sum::<Vec3>()
                / 3.0;
            let emissive = scene.materials[cluster.material as usize].flags & crate::scene::EMISSIVE != 0;
            let refraction = blend.refraction.filter(|_| !blend.additive && !emissive);
            triangles.push(Triangle {
                vertices: indices,
                owner: 0,
                material: cluster.material,
                alpha: blend.alpha,
                flags: u32::from(blend.double_sided) * DOUBLE_SIDED
                    | u32::from(blend.additive) * ADDITIVE
                    | u32::from(blend.water) * WATER
                    | u32::from(refraction.is_some()) * REFRACTS,
                optics: refraction.map_or(0, pack_optics),
            });
            sorting.push(SortTriangle {
                owner: 0,
                center: if blend.object_sort { Vec3::ZERO } else { center },
                refracts: refraction.is_some(),
            });
        }
    }
    MeshTriangles { triangles, sorting }
}

impl BlendGeometry {
    fn new(scene: &Scene) -> Self {
        // Warmed meshes can have no live instances yet. Compile their glass
        // once so slot reuse can add and remove owners without a scene rebuild.
        let mut keys = std::collections::BTreeSet::new();
        keys.extend(scene.meshes.iter().map(|m| (m.first_cluster, m.cluster_count)));
        keys.extend(scene.instances.iter().map(|i| (i.first_cluster, i.cluster_count)));
        let mut templates = HashMap::new();
        for (start, count) in keys {
            if count == 0 { continue; }
            let mesh = mesh_triangles(scene, start, count);
            if !mesh.triangles.is_empty() { templates.insert((start, count), mesh); }
        }
        let mut geometry = Self { templates, owners: HashMap::new(), topology_changed: false };
        geometry.update(0, &scene.instances);
        geometry
    }

    fn update(&mut self, first: usize, instances: &[GpuInstance]) {
        for (i, instance) in instances.iter().enumerate() {
            let owner = (first + i) as u32;
            let mesh = (instance.first_cluster, instance.cluster_count);
            if self.templates.contains_key(&mesh) {
                let prev = self.owners.insert(owner, *instance);
                if prev.is_none_or(|p| (p.first_cluster, p.cluster_count) != mesh) { self.topology_changed = true; }
            } else if self.owners.remove(&owner).is_some() {
                self.topology_changed = true;
            }
        }
    }

    fn assemble(&self) -> (Vec<Triangle>, Vec<SortTriangle>) {
        let mut triangles = Vec::new();
        let mut sorting = Vec::new();
        let mut owners: Vec<_> = self.owners.keys().copied().collect();
        owners.sort_unstable();
        for owner in owners {
            let instance = self.owners[&owner];
            let mesh = &self.templates[&(instance.first_cluster, instance.cluster_count)];
            triangles.extend(mesh.triangles.iter().map(|t| Triangle { owner, ..*t }));
            sorting.extend(mesh.sorting.iter().map(|t| SortTriangle { owner, ..*t }));
        }
        (triangles, sorting)
    }

    fn upload(&mut self, gpu: &Gpu) -> DrawGeometry {
        let (triangles, sorting) = self.assemble();
        self.topology_changed = false;
        let empty = Triangle::zeroed();
        let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("transparent triangles"),
            contents: if triangles.is_empty() { bytemuck::bytes_of(&empty) } else { bytemuck::cast_slice(&triangles) },
            usage: wgpu::BufferUsages::STORAGE,
        });
        DrawGeometry { triangles: buffer, sorting, orders: Vec::new() }
    }
}

#[cfg(test)]
fn source_triangles(scene: &Scene) -> (Vec<Triangle>, Vec<SortTriangle>, HashMap<u32, GpuInstance>) {
    let geometry = BlendGeometry::new(scene);
    let (triangles, sorting) = geometry.assemble();
    (triangles, sorting, geometry.owners)
}

fn sorted_indices(
    triangles: &[SortTriangle],
    owners: &HashMap<u32, GpuInstance>,
    camera: &Camera,
    view_index: usize,
    excluded_categories: u32,
) -> Vec<u32> {
    let forward = (camera.target - camera.pos).normalize_or(Vec3::NEG_Z);
    // Triangles come in runs of one owner: look each run's owner up once
    // (the hashing cost more than the depths in the Game Room, in a browser).
    let mut last: Option<(u32, Option<[glam::Vec4; 3]>)> = None;
    let mut keys: Vec<u64> = Vec::with_capacity(triangles.len());
    for (index, triangle) in triangles.iter().enumerate() {
        let rows = match last {
            Some((owner, rows)) if owner == triangle.owner => rows,
            _ => {
                let instance = &owners[&triangle.owner];
                let rows = visible_in_view(instance, view_index, excluded_categories)
                    .then(|| [0, 1, 2].map(|r| glam::Vec4::from(instance.rows[r])));
                last = Some((triangle.owner, rows));
                rows
            }
        };
        let Some(rows) = rows else { continue };
        let p = triangle.center.extend(1.0);
        let world = Vec3::new(rows[0].dot(p), rows[1].dot(p), rows[2].dot(p));
        let depth = (world - camera.pos).dot(forward);
        // Farthest first, then by index (a stable tie-break keeps equal-depth
        // coplanar decals from flipping order): one u64 key per triangle.
        keys.push(u64::from(!ordered_bits(depth)) << 32 | index as u64);
    }
    keys.sort_unstable();
    keys.into_iter().map(|k| k as u32).collect()
}

/// `f`'s bits as a u32 that sorts in the same order as the floats.
fn ordered_bits(f: f32) -> u32 {
    let b = f.to_bits();
    if b & 0x8000_0000 != 0 { !b } else { b | 0x8000_0000 }
}

fn visible_in_view(instance: &GpuInstance, view_index: usize, excluded_categories: u32) -> bool {
    instance.cluster_count != 0
        && instance.scale > 0.0
        && (view_index >= 8 || (instance.flags >> HIDE_IN_VIEW_SHIFT) & (1 << view_index) == 0)
        && instance.category().exclusion_bit() & excluded_categories == 0
}

/// The transparent view group (group 1 of transparency.wgsl): the view
/// uniforms, shadows, sky and fog the glass is lit with.
pub(crate) fn view_bindings(room_reflections: bool) -> Vec<(u32, wgpu::BindingType)> {
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let texture = |sample_type, view_dimension| wgpu::BindingType::Texture {
        sample_type,
        view_dimension,
        multisampled: false,
    };
    let mut entries = vec![
        (0, uniform),
        (2, uniform),
        (
            5,
            texture(
                wgpu::TextureSampleType::Depth,
                wgpu::TextureViewDimension::D2,
            ),
        ),
        (
            6,
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
        ),
        (
            7,
            texture(
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            ),
        ),
        (
            10,
            texture(
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            ),
        ),
        (11, uniform),
        (
            13,
            texture(
                wgpu::TextureSampleType::Float { filterable: true },
                wgpu::TextureViewDimension::D3,
            ),
        ),
        (
            14,
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        ),
        (
            15,
            // The near sun clipmap levels (shade.wgsl near_shadow_tex).
            texture(
                wgpu::TextureSampleType::Depth,
                wgpu::TextureViewDimension::D2Array,
            ),
        ),
        (
            30,
            // The integrated froxel fog (froxel_fog.wgsl fog_volume).
            texture(
                wgpu::TextureSampleType::Float { filterable: true },
                wgpu::TextureViewDimension::D3,
            ),
        ),
    ];
    if room_reflections {
        entries.push((27, texture(wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::CubeArray)));
    }
    entries
}

impl Transparency {
    pub(crate) fn triangle_count(&self) -> u32 {
        self.draws.lock().unwrap().sorting.len() as u32
    }

    pub(crate) fn new(
        gpu: &Gpu,
        scene: &Scene,
        scene_layout: &wgpu::BindGroupLayout,
    ) -> Option<Self> {
        if scene.blended_materials.is_empty() { return None; }
        let mut geometry = BlendGeometry::new(scene);
        if geometry.templates.is_empty() { return None; }
        // A browser's WebGPU may offer fewer sampled textures per stage than
        // glass reads (16 against 17): the scene draws without it there.
        let limit = gpu.limits.max_sampled_textures_per_shader_stage;
        if crate::frame::transparency_sampled_textures(false) > limit { return None; }
        let refracts = refraction_requested(scene) && crate::frame::transparency_sampled_textures(true) <= limit
            && geometry.templates.values().any(|m| m.sorting.iter().any(|t| t.refracts));
        let room_reflections = crate::frame::transparency_sampled_textures(refracts) < limit;
        let read_buffer = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture = |sample_type, view_dimension| wgpu::BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        };
        let all = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let entries = view_bindings(room_reflections);
        let view_layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("transparent view"),
                entries: &entries
                    .iter()
                    .map(|&(binding, ty)| wgpu::BindGroupLayoutEntry {
                        binding,
                        // Only the uniforms reach the vertex stage: a browser
                        // allows 16 sampled textures per stage, and the scene
                        // group already shows the vertex stage most of them.
                        visibility: if matches!(ty, wgpu::BindingType::Buffer { .. }) { all } else { wgpu::ShaderStages::FRAGMENT },
                        ty,
                        count: None,
                    })
                    .collect::<Vec<_>>(),
            });
        let geometry_layout =
            gpu.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("transparent triangles"),
                    entries: &[0, 1, 2].map(|binding| wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: all,
                        ty: if binding == 2 {
                            wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            }
                        } else { read_buffer },
                        count: None,
                    }),
                });
        let refraction = refracts.then(|| {
            let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("transparent refraction"),
                entries: &[
                    (0, texture(wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2)),
                    (1, texture(wgpu::TextureSampleType::Depth, wgpu::TextureViewDimension::D2)),
                    (2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                    (3, texture(wgpu::TextureSampleType::Depth, wgpu::TextureViewDimension::D2)),
                ].map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
                    binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None,
                }),
            });
            let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("transparent refraction"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            let front_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("refracting glass front depth"),
                bind_group_layouts: &[Some(scene_layout), Some(&view_layout), Some(&geometry_layout)],
                immediate_size: 0,
            });
            Refraction { layout, sampler, front_layout, targets: Mutex::new(Vec::new()) }
        });
        let mut groups = vec![Some(scene_layout), Some(&view_layout), Some(&geometry_layout)];
        if let Some(refraction) = &refraction { groups.push(Some(&refraction.layout)); }
        let layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("transparent car surfaces"),
                bind_group_layouts: &groups,
                immediate_size: 0,
            });
        let source = shader_source();
        let pipelines = pipelines(gpu, &layout, &source, refraction.as_ref().map(|r| &r.front_layout), room_reflections);
        let draws = geometry.upload(gpu);
        Some(Self {
            obstacles: crate::water::obstacles(gpu, &scene.water_obstacles),
            pipelines,
            layout,
            source,
            view_layout,
            geometry_layout,
            geometry: Mutex::new(geometry),
            draws: Mutex::new(draws),
            motion_targets: Mutex::new(Vec::new()),
            refraction, room_reflections,
        })
    }

    /// Preparation never changes a live pipeline; Renderer commits all
    /// material consumers together, including both motion variants.
    pub(crate) fn prepare_reload(&self, gpu: &Gpu, source: String) -> Result<Option<Reload>, String> {
        if source == self.source {
            return Ok(None);
        }
        let pipelines = crate::shaders::checked(gpu, || pipelines(gpu, &self.layout, &source, self.refraction.as_ref().map(|r| &r.front_layout), self.room_reflections))?;
        Ok(Some(Reload { pipelines, source }))
    }
    pub(crate) fn commit_reload(&mut self, reload: Reload) {
        self.pipelines = reload.pipelines;
        self.source = reload.source;
    }

    pub(crate) fn update_instances(&self, first: usize, instances: &[GpuInstance]) {
        self.geometry.lock().unwrap().update(first, instances);
    }

    /// Whether it drew: a view with nothing transparent writes no timestamps.
    pub(crate) fn render(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        view_index: usize,
        camera: &Camera,
        scene_bind: &wgpu::BindGroup,
        bindings: &[(u32, wgpu::BindingResource<'_>)],
        hdr: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        vegetation_depth: Option<&wgpu::TextureView>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
        motion: bool,
        excluded_categories: u32,
    ) -> bool {
        let mut geometry = self.geometry.lock().unwrap();
        let mut draws = self.draws.lock().unwrap();
        if geometry.topology_changed { *draws = geometry.upload(gpu); }
        let DrawGeometry { triangles, sorting, orders } = &mut *draws;
        let indices = sorted_indices(sorting, &geometry.owners, camera, view_index, excluded_categories);
        drop(geometry);
        if indices.is_empty() {
            if let Some(layer) = self.motion_targets.lock().unwrap().get_mut(view_index) { *layer = None; }
            return false;
        }
        while orders.len() <= view_index {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("transparent view order"),
                // Refraction draws the list up to three times (see PHASE_*).
                size: (sorting.len() as u64 * 4 * if self.refraction.is_some() { 3 } else { 1 }).max(4),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("transparent triangles"),
                layout: &self.geometry_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: triangles.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.obstacles.as_entire_binding(),
                    },
                ],
            });
            orders.push(OrderBuffer { buffer, bind });
        }
        let order = &orders[view_index];
        // Only a view that shows refracting glass pays for the copies and the
        // extra passes: glass behind the nearest refracting surface first,
        // then a copy of the HDR, then that surface bent over the copy, then
        // glass nearer than it.
        let refracting: Vec<u32> = self.refraction.as_ref().map_or_else(Vec::new, |_| {
            indices.iter().copied().filter(|&i| sorting[i as usize].refracts).collect()
        });
        let entries: Vec<u32> = if refracting.is_empty() {
            indices.iter().map(|&i| i | PHASE_ALL << 30).collect()
        } else {
            let tag = |list: &[u32], phase: u32| list.iter().map(|&i| i | phase << 30).collect::<Vec<_>>();
            [tag(&indices, PHASE_BEHIND), tag(&refracting, PHASE_FRONT), tag(&indices, PHASE_NEARER)].concat()
        };
        if !entries.is_empty() { gpu.queue.write_buffer(&order.buffer, 0, bytemuck::cast_slice(&entries)); }
        let refraction_bind = self.refraction.as_ref().map(|refraction| {
            let size = hdr.texture().size();
            let mut targets = refraction.targets.lock().unwrap();
            while targets.len() <= view_index { targets.push(None); }
            if targets[view_index].as_ref().is_none_or(|t| t.color.size() != size) {
                let make = |label, format, usage| gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label), size, mip_level_count: 1, sample_count: 1,
                    dimension: wgpu::TextureDimension::D2, format, usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let color = make("refraction background", hdr.texture().format(), wgpu::TextureUsages::COPY_DST);
                let front = make("refraction front depth", wgpu::TextureFormat::Depth32Float,
                    wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT);
                let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("transparent refraction"),
                    layout: &refraction.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&color.create_view(&Default::default())) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&refraction.sampler) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&front.create_view(&Default::default())) },
                    ],
                });
                targets[view_index] = Some(RefractionTargets { color, front, bind });
            }
            let t = targets[view_index].as_ref().unwrap();
            (t.color.clone(), t.front.clone(), t.bind.clone())
        });
        let view_bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("transparent view"),
            layout: &self.view_layout,
            entries: &bindings
                .iter().filter(|(binding, _)| *binding != 27 || self.room_reflections)
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect::<Vec<_>>(),
        });
        let mut motion_targets=self.motion_targets.lock().unwrap();
        while motion_targets.len()<=view_index {motion_targets.push(None);}
        let size=hdr.texture().size();
        if motion && motion_targets[view_index].as_ref().is_none_or(|v|v.texture().size()!=size) {
            let tex=gpu.device.create_texture(&wgpu::TextureDescriptor {label:Some("transparent motion owner"),size,
                mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rg32Uint,
                usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]});
            motion_targets[view_index]=Some(tex.create_view(&Default::default()));
        }
        let (query_set, begin, end) = match &timestamps {
            Some(t) => (Some(t.query_set), t.beginning_of_pass_write_index, t.end_of_pass_write_index),
            None => (None, None, None),
        };
        let stamp = |first: bool, last: bool| query_set.map(|query_set| wgpu::RenderPassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: begin.filter(|_| first),
            end_of_pass_write_index: end.filter(|_| last),
        });
        let n = indices.len() as u32;
        let r = refracting.len() as u32;
        let split = r > 0;
        if let (true, Some((_, front, _))) = (split, &refraction_bind) {
            // The nearest refracting surface, over the opaque depth.
            encoder.copy_texture_to_texture(depth.texture().as_image_copy(), front.as_image_copy(), size);
            let front_view = front.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("refracting glass front depth"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &front_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: stamp(true, false),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(self.pipelines.front.as_ref().unwrap());
            pass.set_bind_group(0, scene_bind, &[]);
            pass.set_bind_group(1, &view_bind, &[]);
            pass.set_bind_group(2, &order.bind, &[]);
            pass.draw(0..3, n..n + r);
        }
        let draw_pass = |encoder: &mut wgpu::CommandEncoder, first_pass: bool, instances: std::ops::Range<u32>,
            timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>| {
            let mut attachments=vec![Some(wgpu::RenderPassColorAttachment {
                view:hdr,resolve_target:None,depth_slice:None,ops:wgpu::Operations {load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store},
            })];
            if motion {attachments.push(Some(wgpu::RenderPassColorAttachment {
                view:motion_targets[view_index].as_ref().unwrap(),resolve_target:None,depth_slice:None,
                ops:wgpu::Operations {load:if first_pass {wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)} else {wgpu::LoadOp::Load},store:wgpu::StoreOp::Store},
            }));}
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("transparency"),
                color_attachments: &attachments,
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    // The foliage pass has already composited into HDR. Test
                    // blends against its nearer surfaces, retaining the original
                    // scene depth for refraction sampling and temporal effects.
                    view: vegetation_depth.unwrap_or(depth),
                    // Read-only while refraction also samples it (no glass writes depth).
                    depth_ops: self.refraction.is_none().then_some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(self.pipelines.draw(gpu, motion));
            pass.set_bind_group(0, scene_bind, &[]);
            pass.set_bind_group(1, &view_bind, &[]);
            pass.set_bind_group(2, &order.bind, &[]);
            if let Some((_, _, bind)) = &refraction_bind { pass.set_bind_group(3, bind, &[]); }
            pass.draw(0..3, instances);
        };
        if !split {
            draw_pass(encoder, true, 0..n, stamp(true, true));
            return true;
        }
        draw_pass(encoder, true, 0..n, None);
        let (color, _, _) = refraction_bind.as_ref().unwrap();
        encoder.copy_texture_to_texture(hdr.texture().as_image_copy(), color.as_image_copy(), size);
        draw_pass(encoder, false, n..2 * n + r, stamp(false, true));
        true
    }

    pub(crate) fn motion_layer(&self,view:usize)->Option<wgpu::TextureView> {
        self.motion_targets.lock().unwrap().get(view).and_then(Clone::clone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordering_tracks_updated_owner_pose_and_keeps_equal_depth_stable() {
        let camera = Camera {
            pos: Vec3::ZERO,
            target: Vec3::NEG_Z,
            fov_y: 1.0,
            near: 0.1,
        };
        let triangles = [
            SortTriangle {
                owner: 7,
                center: Vec3::new(0.0, 0.0, -2.0),
                refracts: false,
            },
            SortTriangle {
                owner: 3,
                center: Vec3::new(0.0, 0.0, -4.0),
                refracts: false,
            },
            SortTriangle {
                owner: 3,
                center: Vec3::new(0.0, 0.0, -4.0),
                refracts: false,
            },
        ];
        let identity = GpuInstance {
            rows: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ],
            sphere: [0.0; 4],
            first_cluster: 0,
            cluster_count: 1,
            scale: 1.0,
            flags: 0,
        };
        let mut owners = HashMap::from([(7, identity), (3, identity)]);
        assert_eq!(sorted_indices(&triangles, &owners, &camera, 0, 0), vec![1, 2, 0]);
        owners.get_mut(&7).unwrap().rows[2][3] = -8.0;
        assert_eq!(sorted_indices(&triangles, &owners, &camera, 0, 0), vec![0, 1, 2]);
    }

    #[test]
    fn ordering_omits_empty_collapsed_hidden_and_excluded_owners() {
        let camera = Camera { pos: Vec3::ZERO, target: Vec3::NEG_Z, fov_y: 1.0, near: 0.1 };
        let triangles = [SortTriangle { owner: 0, center: Vec3::ZERO, refracts: false }];
        let instance = GpuInstance { cluster_count: 1, scale: 1.0, ..GpuInstance::zeroed() };
        let mut owners = HashMap::from([(0, instance)]);
        let visible = |owners: &HashMap<u32, GpuInstance>, view, categories| {
            sorted_indices(&triangles, owners, &camera, view, categories)
        };
        assert_eq!(visible(&owners, 0, 0), vec![0]);
        owners.get_mut(&0).unwrap().cluster_count = 0;
        assert!(visible(&owners, 0, 0).is_empty());
        owners.get_mut(&0).unwrap().cluster_count = 1;
        owners.get_mut(&0).unwrap().scale = 0.0;
        assert!(visible(&owners, 0, 0).is_empty());
        owners.get_mut(&0).unwrap().scale = 1.0;
        owners.get_mut(&0).unwrap().hide_in_views(1 << 1);
        assert_eq!(visible(&owners, 0, 0), vec![0]);
        assert!(visible(&owners, 1, 0).is_empty());
        owners.get_mut(&0).unwrap().set_category(crate::scene::GeometryCategory::Cars);
        assert!(visible(&owners, 0, crate::scene::GeometryCategory::Cars.exclusion_bit()).is_empty());
        owners.get_mut(&0).unwrap().hide_in_views(0);
        assert_eq!(visible(&owners, 1, 0), vec![0]);
    }

    #[test]
    fn refraction_packs_into_one_word_and_skips_additive_and_emissive_glass() {
        use crate::scene::Refraction;
        assert_eq!(pack_optics(Refraction::WINDOW), 0 | (40 << 16) | 16384);
        assert_eq!(pack_optics(Refraction { ior: 1.0, thickness: Refraction::SOLID }) >> 16, 65535);
        assert_eq!(pack_optics(Refraction { ior: 9.0, thickness: -1.0 }), 65535);
        use crate::cluster::{ClusterMesh, GpuCluster, Vertex};
        use crate::scene::{EMISSIVE, Material};
        let mut scene = Scene::default();
        let plain = Material { tint: [1.0; 3], layer: -1, roughness: 0.1, flags: 0, scale: 1.0, metal: 0.0 };
        let glass = scene.add_material(plain);
        let added = scene.add_material(plain);
        let sign = scene.add_material(Material { flags: EMISSIVE, ..plain });
        scene.set_material_blend(glass, 0.2, true);
        scene.set_material_refraction(glass, Refraction::WINDOW);
        // Blending again keeps the refraction.
        scene.set_material_blend(glass, 0.3, true);
        scene.set_material_additive(added, 0.5, false);
        scene.set_material_refraction(added, Refraction::WINDOW);
        scene.set_material_blend(sign, 0.5, false);
        scene.set_material_refraction(sign, Refraction::WINDOW);
        let vertices = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            .map(|pos| Vertex { pos, normal: [0.0, 0.0, 1.0], uv: [0.0; 2] }).to_vec();
        let clusters = [glass, added, sign].map(|material| GpuCluster { tri_count: 1, material, ..GpuCluster::zeroed() }).to_vec();
        let mesh = scene.add_mesh(&ClusterMesh { vertices, cluster_verts: vec![0, 1, 2],
            tris: vec![0 | (1 << 8) | (2 << 16)], clusters, sphere: [0.0, 0.0, 0.0, 2.0], levels: 1 });
        scene.add_instance(mesh, glam::Affine3A::IDENTITY);
        let (triangles, sorting, _) = source_triangles(&scene);
        assert_eq!(triangles.iter().map(|t| t.flags & REFRACTS != 0).collect::<Vec<_>>(), [true, false, false]);
        assert_eq!(sorting.iter().map(|t| t.refracts).collect::<Vec<_>>(), [true, false, false]);
        assert_eq!(triangles[0].optics, pack_optics(Refraction::WINDOW));
        assert_eq!(triangles[0].alpha, 0.3);
    }

    #[test]
    fn warmed_glass_follows_reused_slots_without_loading_distant_instances() {
        use crate::scene::{Material, Refraction};
        let mut scene = Scene::default();
        let material = Material { tint: [1.0; 3], layer: -1, roughness: 0.04, flags: 0, scale: 1.0, metal: 0.0 };
        let wall = scene.add_material(material);
        let glass = scene.add_material(material);
        scene.set_material_blend(glass, 0.045, true);
        scene.set_material_refraction(glass, Refraction::WINDOW);
        let cube = scene.add_mesh(&crate::primitives::cube(wall).mesh());
        let pane = scene.add_mesh(&crate::primitives::quad(glass).mesh());
        scene.add_instance(cube, glam::Affine3A::IDENTITY);
        let mut geometry = BlendGeometry::new(&scene);
        assert!(geometry.assemble().0.is_empty());
        scene.add_instance(pane, glam::Affine3A::IDENTITY);
        let mut active = scene.instances[1];
        geometry.update(0, &[active]);
        let (triangles, _) = geometry.assemble();
        assert_eq!(triangles.len(), 2);
        assert!(triangles.iter().all(|t| t.owner == 0 && t.optics == pack_optics(Refraction::WINDOW)));
        geometry.topology_changed = false;
        active.rows[0][3] = 9.0;
        geometry.update(0, &[active]);
        assert!(!geometry.topology_changed);
        assert_eq!(geometry.owners[&0].rows[0][3], 9.0);
        geometry.update(0, &scene.instances[..1]);
        assert!(geometry.topology_changed && geometry.assemble().0.is_empty());
        geometry.update(0, &[active]);
        assert_eq!(geometry.assemble().0.len(), 2);
    }

    #[test]
    fn blended_triangle_layout_is_two_vec4_slots() {
        assert_eq!(std::mem::size_of::<Triangle>(), 32);
    }

    #[test]
    fn blend_geometry_preserves_badges_and_glass_but_excludes_opaque_and_lod_copies() {
        use crate::cluster::{ClusterMesh, GpuCluster, Vertex};
        use crate::scene::{BLEND, EMISSIVE, Material, NO_AMBIENT_OCCLUSION};
        let mut scene = Scene::default();
        let material = Material {
            tint: [1.0; 3],
            layer: -1,
            roughness: 0.2,
            flags: 0,
            scale: 1.0,
            metal: 0.0,
        };
        let opaque = scene.add_material(material);
        let glass = scene.add_material(material);
        let badge = scene.add_material(material);
        let energy = scene.add_material(Material { flags: EMISSIVE, ..material });
        scene.set_material_blend(glass, 0.8, true);
        scene.set_material_blend(badge, 1.0, false);
        scene.set_material_additive(energy, 0.2, true);
        let vertices = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            .map(|pos| Vertex {
                pos,
                normal: [0.0, 0.0, 1.0],
                uv: [0.0; 2],
            })
            .to_vec();
        let clusters = [(opaque, 0.0), (glass, 0.0), (badge, 0.0), (energy, 0.0), (glass, 0.1)]
            .map(|(material, own_error)| GpuCluster {
                tri_count: 1,
                material,
                own_error,
                ..GpuCluster::zeroed()
            })
            .to_vec();
        let mesh = scene.add_mesh(&ClusterMesh {
            vertices,
            cluster_verts: vec![0, 1, 2],
            tris: vec![0 | (1 << 8) | (2 << 16)],
            clusters,
            sphere: [0.0, 0.0, 0.0, 2.0],
            levels: 2,
        });
        scene.add_instance(mesh, glam::Affine3A::IDENTITY);
        // Collapsed pool entries still need their geometry registered at startup.
        scene.add_instance(mesh, glam::Affine3A::from_scale(Vec3::ZERO));
        let (triangles, _, owners) = source_triangles(&scene);
        assert_eq!(triangles.len(), 6);
        assert_eq!(owners.len(), 2);
        for group in triangles.chunks_exact(3) {
            assert_eq!(
                (group[0].material, group[0].alpha, group[0].flags),
                (glass, 0.8, DOUBLE_SIDED)
            );
            assert_eq!(
                (group[1].material, group[1].alpha, group[1].flags),
                (badge, 1.0, 0)
            );
            assert_eq!(
                (group[2].material, group[2].alpha, group[2].flags),
                (energy, 0.2, DOUBLE_SIDED | ADDITIVE)
            );
        }
        assert_eq!(
            scene.materials[glass as usize].flags & (BLEND | NO_AMBIENT_OCCLUSION),
            BLEND | NO_AMBIENT_OCCLUSION
        );
        assert_eq!(scene.materials[opaque as usize].flags & BLEND, 0);
        assert_eq!(scene.materials[energy as usize].flags, EMISSIVE | BLEND | NO_AMBIENT_OCCLUSION);
        scene.set_material_blend(energy, 2.0, false);
        assert!(!scene.blended_materials[&energy].additive);
        assert_eq!(scene.blended_materials[&energy].alpha, 1.0);
        scene.set_material_additive(energy, -1.0, true);
        assert!(scene.blended_materials[&energy].additive);
        assert_eq!(scene.blended_materials[&energy].alpha, 0.0);
    }

    /// A view with nothing transparent must report no transparency: a reserved
    /// timestamp pair nobody writes reads back as a pass of an earlier frame.
    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_view_without_glass_reports_no_transparency_time() {
        use crate::cluster::{ClusterMesh, Part, Vertex};
        use crate::scene::{Material, Scene, TWO_SIDED};
        let gpu = Gpu::new().expect("GPU");
        let reported = |hidden: u8| {
            let mut scene = Scene::default();
            let quad = |scene: &mut Scene, material: u32, z: f32| {
                let vertices = [[-2.0, -2.0, z], [2.0, -2.0, z], [2.0, 2.0, z], [-2.0, 2.0, z]]
                    .map(|pos| Vertex { pos, normal: [0.0, 0.0, 1.0], uv: [0.0; 2] });
                scene.add_mesh(&ClusterMesh::build(&[Part { vertices: &vertices, indices: &[0, 1, 2, 0, 2, 3], material }]))
            };
            let plain = Material { tint: [0.5; 3], layer: -1, roughness: 1.0, flags: TWO_SIDED, scale: 1.0, metal: 0.0 };
            let (wall, glass) = (scene.add_material(plain), scene.add_material(plain));
            scene.set_material_blend(glass, 0.4, true);
            let (wall, glass) = (quad(&mut scene, wall, -4.0), quad(&mut scene, glass, -2.0));
            scene.add_instance(wall, glam::Affine3A::IDENTITY);
            scene.add_instance(glass, glam::Affine3A::IDENTITY);
            scene.instances.last_mut().unwrap().hide_in_views(hidden);
            let light = crate::Lighting { gi: 0.0, ..Default::default() };
            let renderer = crate::Renderer::new(&gpu, &scene, &light);
            let camera = Camera { pos: Vec3::ZERO, target: Vec3::NEG_Z, fov_y: 1.0, near: 0.1 };
            let names = |stats: crate::FrameStats| stats.gpu_ms.iter().map(|pass| pass.0).collect::<Vec<_>>();
            renderer.render(&gpu, &camera, &light, 64, 64);
            names(renderer.render(&gpu, &camera, &light, 64, 64).1)
        };
        let (shown, hidden) = (reported(0), reported(1));
        if shown.is_empty() { return; } // an adapter without timestamps
        assert!(shown.contains(&"transparency"), "{shown:?}");
        assert!(!hidden.contains(&"transparency"), "{hidden:?}");
    }
}
