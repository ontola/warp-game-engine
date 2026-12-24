//! Neural TAA experiment (engine/docs/log/2026-12-24-neural-taa.md): the
//! portable upscaler's reconstruction with a tiny trained network choosing
//! the blend per pixel (`shaders/neural_taa.wgsl`). Same inputs and output
//! as `TemporalUpscaler`. Four compute passes; textures and uniforms only, at
//! most four storage textures per pass, so it fits WebGPU's minimum limits.
//! Not wired into the frame: `examples/neural_taa_probe.rs` runs it on
//! captured clips and times it.
use crate::Gpu;
use crate::temporal_upscale::Inputs;
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

pub const SHADER: &str = include_str!("shaders/neural_taa.wgsl");
const NIN: usize = 25;
const NOUT: usize = 13;
/// Floats per weight uniform (array<vec4<f32>, 1024>).
const SLOT: usize = 4096;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    render: [f32; 4],
    output: [f32; 4],
    jitter: [f32; 4],
    params: [f32; 4],
}

/// Trained weights, flattened as model.py stores them (HWIO convolutions).
pub struct Weights {
    /// Hidden channels: 4, 8 or 12.
    pub hidden: usize,
    pub w1: Vec<f32>, pub b1: Vec<f32>,
    pub w2: Vec<f32>, pub b2: Vec<f32>,
    pub w3: Vec<f32>, pub b3: Vec<f32>,
}

impl Weights {
    /// Little-endian f32: w1 (3,3,25,H), b1 (H), w2 (3,3,H,H), b2 (H), w3 (H,13), b3 (13), H = 4, 8 or 12.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let f: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let sizes = |h: usize| [9 * NIN * h, h, 9 * h * h, h, h * NOUT, NOUT];
        let hidden = [4, 8, 12].into_iter().find(|&h| sizes(h).iter().sum::<usize>() == f.len())
            .ok_or_else(|| format!("neural TAA weights: {} floats fit no network of 4, 8 or 12 channels", f.len()))?;
        let sizes = sizes(hidden);
        let mut at = 0;
        let mut take = |n: usize| { let v = f[at..at + n].to_vec(); at += n; v };
        Ok(Self { hidden, w1: take(sizes[0]), b1: take(sizes[1]), w2: take(sizes[2]), b2: take(sizes[3]), w3: take(sizes[4]), b3: take(sizes[5]) })
    }
}

struct View {
    output: (u32, u32),
    input: (u32, u32),
    hist: [wgpu::Texture; 2],
    fb: [wgpu::Texture; 2],
    h1: [wgpu::Texture; 3],
    h2: [wgpu::Texture; 3],
    blend: [wgpu::Texture; 4],
    cur: usize,
}

pub struct NeuralTaa {
    pipelines: [wgpu::ComputePipeline; 4],
    group0: wgpu::BindGroupLayout,
    group1: [wgpu::BindGroupLayout; 4],
    weights: [wgpu::Buffer; 4],
    sampler: wgpu::Sampler,
    views: Vec<Option<View>>,
}

/// The shader for a network of `hidden` channels.
pub fn shader(hidden: usize) -> String {
    SHADER.replace("const HID: u32 = 12u;", &format!("const HID: u32 = {hidden}u;"))
}

fn pack(parts: &[&[f32]]) -> Vec<f32> {
    let mut v: Vec<f32> = parts.iter().flat_map(|p| p.iter().copied()).collect();
    v.resize(SLOT, 0.0);
    v
}

impl NeuralTaa {
    pub fn new(gpu: &Gpu, weights: &Weights) -> Result<Self, String> {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty };
        let tex = |filterable| wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let storage = |format| wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format,
            view_dimension: wgpu::TextureViewDimension::D2 };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let group0 = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("neural taa inputs"), entries: &[
            entry(0, tex(false)), entry(1, tex(false)), entry(2, tex(false)), entry(3, tex(false)),
            entry(4, tex(true)), entry(5, tex(true)), entry(6, uniform),
            entry(7, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ] });
        let rgba = wgpu::TextureFormat::Rgba16Float;
        // Per pass: weights, sampled inputs, storage outputs.
        let layouts: [Vec<wgpu::BindGroupLayoutEntry>; 4] = [
            vec![entry(0, uniform), entry(4, storage(rgba)), entry(5, storage(rgba)), entry(6, storage(rgba))],
            vec![entry(0, uniform), entry(1, tex(false)), entry(2, tex(false)), entry(3, tex(false)),
                entry(4, storage(rgba)), entry(5, storage(rgba)), entry(6, storage(rgba))],
            vec![entry(0, uniform), entry(1, tex(false)), entry(2, tex(false)), entry(3, tex(false)),
                entry(4, storage(rgba)), entry(5, storage(rgba)), entry(6, storage(rgba)), entry(7, storage(rgba))],
            vec![entry(1, tex(false)), entry(2, tex(false)), entry(3, tex(false)), entry(9, tex(false)),
                entry(4, storage(rgba)), entry(8, storage(rgba))],
        ];
        let group1 = layouts.map(|e| gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("neural taa pass"), entries: &e }));
        let source = shader(weights.hidden);
        let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("neural taa"), source: wgpu::ShaderSource::Wgsl(source.into()) });
        let entry_points = ["features_conv1", "conv2", "blend", "kernel"];
        let pipelines = std::array::from_fn(|i| {
            let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("neural taa"),
                bind_group_layouts: &[Some(&group0), Some(&group1[i])], immediate_size: 0 });
            gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry_points[i]), layout: Some(&layout),
                module: &module, entry_point: Some(entry_points[i]), compilation_options: Default::default(), cache: gpu.pipeline_cache() })
        });
        let buffer = |data: Vec<f32>| gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("neural taa weights"),
            contents: bytemuck::cast_slice(&data), usage: wgpu::BufferUsages::UNIFORM });
        let weights = [
            buffer(pack(&[&weights.w1, &weights.b1])),
            buffer(pack(&[&weights.w2, &weights.b2])),
            buffer(pack(&[&weights.w3, &weights.b3])),
            buffer(pack(&[])),
        ];
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor { label: Some("neural taa history"),
            address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Ok(Self { pipelines, group0, group1, weights, sampler, views: Vec::new() })
    }

    pub fn reset(&mut self) { self.views.clear(); }

    /// Record one view's reconstruction; returns the output-resolution HDR
    /// image (rgb + sample count), valid until this view's next frame.
    /// `timestamps`: one pair of query indices per pass.
    pub fn evaluate(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, index: usize,
        input: (u32, u32), output: (u32, u32), inputs: Inputs<'_>,
        timestamps: Option<(&wgpu::QuerySet, [u32; 4])>) -> Result<wgpu::Texture, String> {
        if input.0 == 0 || input.1 == 0 || output.0 < input.0 || output.1 < input.1 {
            return Err("neural TAA needs a non-empty input no larger than its output".into());
        }
        while self.views.len() <= index { self.views.push(None); }
        let fresh = self.views[index].as_ref().is_none_or(|v| v.output != output || v.input != input);
        if fresh {
            let make = |label, format| gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label), size: wgpu::Extent3d { width: output.0, height: output.1, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[] });
            let rgba = wgpu::TextureFormat::Rgba16Float;
            self.views[index] = Some(View { output, input,
                hist: [make("neural taa history a", rgba), make("neural taa history b", rgba)],
                fb: [make("neural taa feedback a", rgba), make("neural taa feedback b", rgba)],
                h1: std::array::from_fn(|_| make("neural taa hidden 1", rgba)),
                h2: std::array::from_fn(|_| make("neural taa hidden 2", rgba)),
                blend: std::array::from_fn(|_| make("neural taa blend", rgba)),
                cur: 0 });
        }
        let view = self.views[index].as_mut().unwrap();
        let (cur, next) = (view.cur, 1 - view.cur);
        let uniform = Uniform {
            render: [input.0 as f32, input.1 as f32, 1.0 / input.0 as f32, 1.0 / input.1 as f32],
            output: [output.0 as f32, output.1 as f32, 1.0 / output.0 as f32, 1.0 / output.1 as f32],
            jitter: [inputs.jitter[0], inputs.jitter[1], output.0 as f32 / input.0 as f32, output.1 as f32 / input.1 as f32],
            params: [inputs.exposure, 1.0 / inputs.min_blend.clamp(0.01, 1.0), (fresh || inputs.reset) as u32 as f32, inputs.clip_gamma],
        };
        let ubuf = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("neural taa"),
            contents: bytemuck::bytes_of(&uniform), usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST });
        if let Some(state) = inputs.exposure_state { encoder.copy_buffer_to_buffer(state, 0, &ubuf, crate::temporal_upscale::EXPOSURE_OFFSET, 4); }
        let tv = |t: &wgpu::Texture| t.create_view(&Default::default());
        let g0_views = [inputs.color, inputs.depth, inputs.motion, inputs.bias, &view.hist[cur], &view.fb[cur]].map(tv);
        let mut e0: Vec<_> = g0_views.iter().enumerate().map(|(i, v)| wgpu::BindGroupEntry { binding: i as u32, resource: wgpu::BindingResource::TextureView(v) }).collect();
        e0.push(wgpu::BindGroupEntry { binding: 6, resource: ubuf.as_entire_binding() });
        e0.push(wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.sampler) });
        let g0 = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("neural taa inputs"), layout: &self.group0, entries: &e0 });
        // (binding, texture) per pass for group 1.
        let passes: [Vec<(u32, &wgpu::Texture)>; 4] = [
            vec![(4, &view.h1[0]), (5, &view.h1[1]), (6, &view.h1[2])],
            vec![(1, &view.h1[0]), (2, &view.h1[1]), (3, &view.h1[2]), (4, &view.h2[0]), (5, &view.h2[1]), (6, &view.h2[2])],
            vec![(1, &view.h2[0]), (2, &view.h2[1]), (3, &view.h2[2]), (4, &view.blend[0]), (5, &view.blend[1]), (6, &view.blend[2]), (7, &view.blend[3])],
            vec![(1, &view.blend[0]), (2, &view.blend[1]), (3, &view.blend[2]), (9, &view.blend[3]), (4, &view.hist[next]), (8, &view.fb[next])],
        ];
        let groups: Vec<wgpu::BindGroup> = passes.iter().enumerate().map(|(i, list)| {
            let views: Vec<_> = list.iter().map(|(b, t)| (*b, tv(t))).collect();
            let mut entries: Vec<_> = views.iter().map(|(b, v)| wgpu::BindGroupEntry { binding: *b, resource: wgpu::BindingResource::TextureView(v) }).collect();
            if i < 3 { entries.push(wgpu::BindGroupEntry { binding: 0, resource: self.weights[i].as_entire_binding() }); }
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("neural taa pass"), layout: &self.group1[i], entries: &entries })
        }).collect();
        let names = ["neural taa features+conv1", "neural taa conv2", "neural taa blend", "neural taa kernel"];
        for i in 0..4 {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(names[i]),
                timestamp_writes: timestamps.map(|(query_set, q)| wgpu::ComputePassTimestampWrites { query_set,
                    beginning_of_pass_write_index: Some(q[i]), end_of_pass_write_index: Some(q[i] + 1) }) });
            pass.set_pipeline(&self.pipelines[i]);
            pass.set_bind_group(0, &g0, &[]);
            pass.set_bind_group(1, &groups[i], &[]);
            pass.dispatch_workgroups(output.0.div_ceil(8), output.1.div_ceil(8), 1);
        }
        let result = view.hist[next].clone();
        view.cur = next;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn shader_validates_for_every_width() {
        for hidden in [4, 8, 12] {
            let source = super::shader(hidden);
            let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
                .validate(&module).unwrap_or_else(|e| panic!("{hidden}: {}", e.emit_to_string(&source)));
        }
    }
}
