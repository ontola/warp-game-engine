//! The parts of each eye's picture a headset's lens never shows. They are
//! drawn first, right in front of the camera and as no object, so every later
//! pass skips those pixels by its ordinary depth test, whole clusters of
//! geometry behind them are culled, and shade leaves them black.
use crate::Gpu;
use wgpu::util::DeviceExt;

const SOURCE: &str = "@vertex fn vs(@location(0) at: vec2<f32>) -> @builtin(position) vec4<f32> { return vec4<f32>(at, 1.0, 1.0); }
@fragment fn fs() -> @location(0) u32 { return 0xffffffffu; }";

pub(crate) struct LensMask { pipeline: wgpu::RenderPipeline, eyes: Vec<Option<(wgpu::Buffer, u32)>> }

impl LensMask {
    /// `eyes`: per view its hidden triangles, corners in clip space (-1 to 1, up is +y).
    pub(crate) fn new(gpu: &Gpu, eyes: &[Vec<[f32; 2]>]) -> Option<Self> {
        if eyes.iter().all(|t| t.len() < 3) { return None; }
        let module = crate::gpu::shader_module(&gpu.device, wgpu::ShaderModuleDescriptor { label: Some("lens mask"), source: wgpu::ShaderSource::Wgsl(SOURCE.into()) });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("lens mask"), bind_group_layouts: &[], immediate_size: 0 });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("lens mask"), layout: Some(&layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x2] })] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::R32Uint, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None, cache: gpu.pipeline_cache() });
        let eyes = eyes.iter().map(|corners| {
            let count = corners.len() / 3 * 3;
            (count > 0).then(|| (gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("lens mask"),
                contents: bytemuck::cast_slice(&corners[..count]), usage: wgpu::BufferUsages::VERTEX }), count as u32))
        }).collect();
        Some(Self { pipeline, eyes })
    }

    /// First in the pass that clears the view's depth and visibility.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, eye: usize) {
        let Some((corners, count)) = self.eyes.get(eye).and_then(Option::as_ref) else { return };
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, corners.slice(..));
        pass.draw(0..*count, 0..1);
    }
}
