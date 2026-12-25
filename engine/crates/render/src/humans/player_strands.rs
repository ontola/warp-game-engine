use super::*;
use crate::frame::resource_cache::BindGroups;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Groom {
    pub fit: [[f32; 4]; 4],
    pub weights: [f32; 4],
    pub tint: [f32; 4],
    /// Owner instance, global head palette index, style, seed.
    pub info: [u32; 4],
}

pub(crate) fn guide_buffer(gpu: &Gpu) -> wgpu::Buffer {
    gpu.device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Warp hair guide surfaces"),
            contents: include_bytes!("../../../../assets/humans/strand-guides.bin"),
            usage: wgpu::BufferUsages::STORAGE,
        })
}

pub(crate) struct PlayerStrands {
    camera: wgpu::Buffer,
    commands: wgpu::Buffer,
    count: u32,
    /// Per head, in the order of the shader's `heads`.
    bounds: Vec<HeadBound>,
    select: wgpu::ComputePipeline,
    render: wgpu::RenderPipeline,
    cull_group: wgpu::BindGroup,
    draw_group: wgpu::BindGroup,
    shadow: wgpu::RenderPipeline,
    /// Strands into the frame's depth, so nearer hair hides hair behind it.
    front: wgpu::RenderPipeline,
    front_group: wgpu::BindGroup,
    front_view: BindGroups<8>,
    front_view_layout: wgpu::BindGroupLayout,
    shadow_group: wgpu::BindGroup,
    atmosphere: BindGroups<8>,
    atmosphere_layout: wgpu::BindGroupLayout,
}

/// Points per grown strand (assets' warp_hair::POINTS; the shader's 10).
const GROWN_POINTS: usize = 10;

/// Whose head it is, and when it has strands to draw.
struct HeadBound {
    owner: usize,
    instance: crate::scene::GpuInstance,
    /// Smaller than this it draws none (`choose` in the shader).
    least_pixels: f32,
    /// Its strands show in the sun maps (`casts` in the shader).
    casts: bool,
}

impl HeadBound {
    fn new(groom: &Groom, instances: &[crate::scene::GpuInstance]) -> Self {
        let owner = groom.info[0] as usize;
        let least_pixels = match groom.info[2] { 3 => groom.weights[3], 0..3 => 24.0, _ => 8.0 };
        Self { owner, instance: instances[owner], least_pixels, casts: groom.info[2] == 3 && groom.weights[3] <= 4.0 }
    }

    /// Whether the head can draw a strand in this view: `choose` on the
    /// person's bounding sphere, which holds the head. `slot` as there.
    fn seen(&self, vp: Mat4, focal: f32, slot: usize) -> bool {
        let sun = slot >= 16;
        let i = &self.instance;
        if i.cluster_count == 0 || (sun && !self.casts) || (!sun && i.flags & (256u32 << slot) != 0) { return false; }
        let rows: [glam::Vec4; 4] = std::array::from_fn(|i| vp.row(i));
        let [x, y, z, r] = i.sphere;
        let centre = Vec3::new(x, y, z).extend(1.0);
        // Hair reaches 0.4 m from the middle of the head.
        let inside = |plane: glam::Vec4| plane.dot(centre) >= -(r + 0.4) * plane.truncate().length();
        let nearest = rows[3].dot(centre) - r * rows[3].truncate().length();
        [rows[3] + rows[0], rows[3] - rows[0], rows[3] + rows[1], rows[3] - rows[1]].into_iter().all(inside)
            && 0.24 * focal > self.least_pixels * nearest
    }
}

impl PlayerStrands {
    pub(crate) fn new(
        gpu: &Gpu,
        descriptors: &[(usize, usize, Groom)],
        grown: &[[u32; 4]],
        actors: &[crate::skinning::Actor],
        instances: &[crate::scene::GpuInstance],
        owners: &wgpu::Buffer,
        palette: &wgpu::Buffer,
    ) -> Self {
        let mut offsets = Vec::new();
        let mut offset = 0;
        for actor in actors {
            offsets.push(offset);
            offset += actor.palette.len() as u32;
        }
        // Grown hair fits the device's storage binding, like the people
        // pools: heads whose strands lie past it go without (bald), rather
        // than an invalid bind group stopping every frame.
        let max_strands = (gpu.limits.max_storage_buffer_binding_size as usize / 16) / GROWN_POINTS;
        let fits = |g: &Groom| g.info[2] != 3 || g.info[3] as usize + g.weights[0] as usize <= max_strands;
        let dropped = descriptors.iter().filter(|(_, _, g)| !fits(g)).count();
        if dropped > 0 {
            eprintln!("humans: grown hair for {dropped} of {} heads does not fit this device's {} MB storage binding; they go without", descriptors.len(), gpu.limits.max_storage_buffer_binding_size >> 20);
        }
        let grown = &grown[..grown.len().min(max_strands * GROWN_POINTS)];
        let data: Vec<_> = descriptors
            .iter()
            .filter(|(_, _, g)| fits(g))
            .map(|&(actor, head, mut groom)| {
                groom.info[0] = actors[actor].owner;
                groom.info[1] = offsets[actor] + head as u32;
                // The jaw, which a beard goes along with.
                if groom.info[2] == 3 {
                    groom.weights[2] += offsets[actor] as f32;
                }
                groom
            })
            .collect();
        let count = data.len() as u32;
        let bounds = data.iter().map(|g| HeadBound::new(g, instances)).collect();
        use wgpu::BufferUsages as U;
        let buffer = |label, size, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let camera = buffer("strand camera", 80, U::UNIFORM | U::COPY_DST);
        let commands = buffer("strand draws", 16 * count as u64, U::INDIRECT | U::STORAGE);
        let springs = buffer("hair inertia", 64 * count as u64, U::STORAGE);
        let heads = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fitted hair roots"),
                contents: bytemuck::cast_slice(&data),
                usage: U::STORAGE,
            });
        let guides = guide_buffer(gpu);
        let grown = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("grown hair strands"),
                contents: bytemuck::cast_slice(if grown.is_empty() { &[[0u32; 4]] } else { grown }),
                usage: U::STORAGE,
            });
        let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor {
                label: Some("procedural player hair"),
                source: wgpu::ShaderSource::Wgsl(
                    PLAYER_SHADER.into(),
                ),
            });
        let select = gpu
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("choose strand density"),
                layout: None,
                module: &module,
                entry_point: Some("choose"),
                compilation_options: Default::default(),
                cache: gpu.pipeline_cache(),
            });
        let render = gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("individual hair fibres"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("player_strand"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions { constants: &[("AHEAD", 0.0018)], ..Default::default() },
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                multisample: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    depth_write_enabled: Some(false),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("strand_light"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: gpu.pipeline_cache(),
            });
        let front = gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("front of the hair"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("player_strand"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                multisample: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    depth_write_enabled: Some(true),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("strand_front"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: gpu.pipeline_cache(),
            });
        let shadow = gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("hair fibres into a sun map"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("strand_shadow"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                multisample: Default::default(),
                // As the shadow raster (frame.rs raster_pipe).
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    depth_write_enabled: Some(true),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
                }),
                fragment: None,
                multiview_mask: None,
                cache: gpu.pipeline_cache(),
            });
        let group = |layout: &wgpu::BindGroupLayout, last, storage: &wgpu::Buffer| {
            let entries = [
                (0, &camera),
                (1, &heads),
                (2, owners),
                (3, palette),
                (last, storage),
                (5, &springs),
            ]
            .map(|(binding, b)| wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            });
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("procedural hair sources"),
                layout,
                entries: &entries,
            })
        };
        let cull_group = group(&select.get_bind_group_layout(0), 4, &commands);
        let draw_group = {
            let entries = [(0, &camera), (1, &heads), (2, owners), (3, palette), (6, &springs), (8, &guides), (9, &grown)]
                .map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() });
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("procedural hair sources"),
                layout: &render.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let front_group = {
            let entries = [(0, &camera), (1, &heads), (2, owners), (3, palette), (6, &springs), (8, &guides), (9, &grown)]
                .map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() });
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("procedural hair sources"),
                layout: &front.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let shadow_group = {
            let entries = [(0, &camera), (1, &heads), (2, owners), (3, palette), (6, &springs), (9, &grown)]
                .map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() });
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("hair shadow sources"),
                layout: &shadow.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let front_view_layout = front.get_bind_group_layout(1);
        let atmosphere_layout = render.get_bind_group_layout(1);
        Self {
            camera,
            commands,
            count,
            bounds,
            select,
            render,
            shadow,
            front,
            front_group,
            front_view: Default::default(),
            front_view_layout,
            cull_group,
            draw_group,
            shadow_group,
            atmosphere: Default::default(),
            atmosphere_layout,
        }
    }

    /// Follow the people these heads belong to ([`Self::seen`]).
    pub(crate) fn update(&mut self, first: usize, instances: &[crate::scene::GpuInstance]) {
        for head in &mut self.bounds {
            if let Some(now) = head.owner.checked_sub(first).and_then(|i| instances.get(i)) { head.instance = *now; }
        }
    }

    /// Whether any head can have hair to draw in this view. The passes load
    /// and store the whole image, so with nobody near they cost a quarter of
    /// a millisecond at 4K for nothing.
    fn seen(&self, vp: Mat4, focal: f32, slot: usize) -> bool {
        self.bounds.iter().any(|head| head.seen(vp, focal, slot))
    }

    /// Casts grown hair into a sun map: `vp` its projection, `texels` per
    /// metre. A quarter of the strands (the shader's SUN_SHARE), a texel wide.
    pub(crate) fn cast(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, vp: Mat4, texels: f32, time: f32, depth: &wgpu::TextureView) {
        if !self.seen(vp, texels, 16) { return; }
        self.choose(gpu, enc, vp, texels, 16, time);
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hair sun shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.shadow);
        pass.set_bind_group(0, &self.shadow_group, &[]);
        for i in 0..self.count {
            pass.draw_indirect(&self.commands, u64::from(i) * 16);
        }
    }

    /// How many strands of each head this view draws.
    fn choose(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, vp: Mat4, focal: f32, slot: usize, time: f32) {
        let mut words = [0u32; 20];
        words[..16].copy_from_slice(bytemuck::cast_slice(&vp.to_cols_array()));
        words[16..].copy_from_slice(&[focal.to_bits(), slot as u32, time.to_bits(), self.count]);
        let cam = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("hair view"),
                contents: bytemuck::cast_slice(&words),
                usage: wgpu::BufferUsages::COPY_SRC,
            });
        enc.copy_buffer_to_buffer(&cam, 0, &self.camera, 0, 80);
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("strand density"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.select);
        pass.set_bind_group(0, &self.cull_group, &[]);
        pass.dispatch_workgroups(self.count.div_ceil(32), 1, 1);
    }

    pub(crate) fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        vp: Mat4,
        focal: f32,
        slot: usize,
        time: f32,
        bindings: &[(u32, wgpu::BindingResource)],
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) {
        if !self.seen(vp, focal, slot) { return; }
        self.choose(gpu, enc, vp, focal, slot, time);
        let view = self.front_view.get(gpu, &self.front_view_layout, "front strand lighting", bindings);
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("front of the hair"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.front);
            pass.set_bind_group(0, &self.front_group, &[]);
            pass.set_bind_group(1, &view, &[]);
            for i in 0..self.count {
                pass.draw_indirect(&self.commands, u64::from(i) * 16);
            }
        }
        let atmosphere =
            self.atmosphere
                .get(gpu, &self.atmosphere_layout, "strand lighting", bindings);
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("procedural hair"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.render);
        pass.set_bind_group(0, &self.draw_group, &[]);
        pass.set_bind_group(1, &atmosphere, &[]);
        for i in 0..self.count {
            pass.draw_indirect(&self.commands, u64::from(i) * 16);
        }
    }
}


const PLAYER_SHADER: &str = concat!(
    include_str!("../shaders/surface_fog.wgsl"),
    "\n",
    include_str!("strands.wgsl"),
    "\n",
    include_str!("player_strands.wgsl")
);

#[test]
fn validate_player_strands() {
    let module = naga::front::wgsl::parse_str(PLAYER_SHADER)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(PLAYER_SHADER)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    ).validate(&module).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hair_passes_only_run_with_a_head_near_enough_and_in_view() {
        let person = |x: f32, z: f32| crate::scene::GpuInstance { sphere: [x, 1.0, z, 1.1], cluster_count: 9, ..Zeroable::zeroed() };
        let mut groom = Groom { info: [0, 0, 3, 0], ..Zeroable::zeroed() };
        groom.weights[3] = 4.0;
        let vp = Mat4::perspective_infinite_reverse_rh(0.8, 1.6, 0.1);
        let head = |g: &Groom, i| HeadBound::new(g, &[i]);
        let focal = 1000.0;
        // A head is four pixels at 60 m; the body around it a metre nearer.
        assert!(head(&groom, person(0.0, -60.0)).seen(vp, focal, 0));
        assert!(!head(&groom, person(0.0, -62.0)).seen(vp, focal, 0));
        // Behind the camera and beside the picture, but not when half in it.
        assert!(!head(&groom, person(0.0, 5.0)).seen(vp, focal, 0));
        assert!(!head(&groom, person(12.0, -10.0)).seen(vp, focal, 0));
        assert!(head(&groom, person(7.0, -10.0)).seen(vp, focal, 0));
        assert!(head(&groom, person(0.0, 0.0)).seen(vp, focal, 0));
        // Hidden from this view, or gone.
        let mut own = person(0.0, -5.0);
        own.flags = 256 << 1;
        assert!(head(&groom, own).seen(vp, focal, 0) && !head(&groom, own).seen(vp, focal, 1));
        own.cluster_count = 0;
        assert!(!head(&groom, own).seen(vp, focal, 0));
        // Under a helmet: brows from nearby, no shadow of their own.
        let sun = Mat4::orthographic_rh(-6.0, 6.0, -6.0, 6.0, 0.1, 100.0);
        assert!(head(&groom, person(0.0, -20.0)).seen(sun, 170.0, 16));
        assert!(!head(&groom, person(30.0, -20.0)).seen(sun, 170.0, 16));
        groom.weights[3] = 40.0;
        assert!(!head(&groom, person(0.0, -20.0)).seen(sun, 170.0, 16));
        assert!(!head(&groom, person(0.0, -20.0)).seen(vp, focal, 0));
        assert!(head(&groom, person(0.0, -4.0)).seen(vp, focal, 0));
    }
}
