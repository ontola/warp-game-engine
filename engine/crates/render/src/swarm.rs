//! Decorative eight-legged walkers. A single compute dispatch poses all
//! segments in the renderer's instance buffer before culling and shadows.
use crate::{
    Gpu, Scene,
    cluster::ClusterMesh,
    primitives::{self, Primitive},
    scene::{EMISSIVE, Material},
};
use glam::{Affine3A, Vec3};

const PARTS: usize = 17;
const SHADER: &str = include_str!("shaders/swarm.wgsl");
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spec {
    first: u32,
    count: u32,
    origin: Vec3,
    scale: f32,
}

impl Spec {
    // The CPU instance placeholders do not follow the animated lanes.
    pub(crate) fn bounds(self) -> (Vec3, f32) {
        let last = (self.count - 1) as f32;
        let ring = (((141. + 40. * last).sqrt() - 11.) * 0.1).floor();
        (self.origin, (5. + 2. * ring) * self.scale)
    }
}

fn fit(mut p: Primitive, at: [f32; 3], scale: [f32; 3]) -> Primitive {
    let scale = Vec3::from(scale);
    for v in &mut p.vertices {
        v.pos = (Vec3::from(v.pos) * scale + Vec3::from(at)).to_array();
        v.normal = (Vec3::from(v.normal) / scale).normalize().to_array();
    }
    p
}

/// Reserve a swarm on a horizontal floor at origin.y before renderer creation.
/// One thousand walkers cover a disc of radius about 42 times scale.
pub fn reserve(scene: &mut Scene, count: u32, origin: Vec3, scale: f32) -> Result<(), String> {
    if scene.swarm.is_some()
        || !(1..=1000).contains(&count)
        || !origin.is_finite()
        || !(0.01..=100.).contains(&scale)
    {
        return Err(
            "reserve one swarm with 1..1000 walkers, a finite origin and scale 0.01..100".into(),
        );
    }
    let mut mat = |tint, metal, flags, scale| {
        scene.add_material(Material {
            tint,
            layer: -1,
            roughness: 0.32,
            flags,
            scale,
            metal,
        })
    };
    let shell = mat([0.025, 0.059, 0.088], 0.38, 0, 1.);
    let copper = mat([0.95, 0.27, 0.044], 0.31, 0, 1.);
    let eye = mat([0.08, 0.92, 1.], 0., EMISSIVE, 9800.);
    let mut body = vec![
        fit(
            primitives::sphere(shell, 6, 10),
            [0., 0.03, -0.18],
            [0.23, 0.18, 0.28],
        ),
        fit(
            primitives::sphere(shell, 6, 10),
            [0., 0., 0.15],
            [0.205, 0.145, 0.2],
        ),
    ];
    for s in [-1., 1.] {
        body.push(fit(
            primitives::sphere(copper, 4, 8),
            [0.085 * s, 0.094, -0.19],
            [0.102, 0.115, 0.218],
        ));
        body.push(fit(
            primitives::sphere(eye, 4, 6),
            [0.065 * s, 0.037, 0.33],
            [0.044, 0.042, 0.035],
        ));
        body.push(fit(
            primitives::sphere(shell, 4, 6),
            [0.075 * s, -0.062, 0.329],
            [0.047, 0.062, 0.084],
        ));
    }
    let body = scene.add_mesh(&ClusterMesh::build(
        &body.iter().map(Primitive::part).collect::<Vec<_>>(),
    ));
    let upper = primitives::cylinder(shell, 0.041, 0.058, 6);
    let knee = fit(
        primitives::sphere(copper, 4, 6),
        [0., 0.5, 0.],
        [0.063, 0.14, 0.063],
    );
    let upper = scene.add_mesh(&ClusterMesh::build(&[upper.part(), knee.part()]));
    let lower = scene.add_mesh(&primitives::cylinder(shell, 0.013, 0.049, 6).mesh());
    let first = scene.instances.len();
    let xf = Affine3A::from_translation(origin);
    for _ in 0..count {
        scene.add_instance(body, xf);
        for _ in 0..8 {
            scene.add_instance(upper, xf);
            scene.add_instance(lower, xf);
        }
    }
    scene.dynamic_instances.push(first..scene.instances.len());
    scene.swarm = Some(Spec {
        first: first as u32,
        count,
        origin,
        scale,
    });
    Ok(())
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    origin_scale: [f32; 4],
    first: u32,
    count: u32,
    time: f32,
    pad: u32,
}
pub(crate) struct SwarmRenderer {
    spec: Spec,
    pipeline: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    params: wgpu::Buffer,
}
impl SwarmRenderer {
    pub fn new(gpu: &Gpu, spec: Spec, instances: &wgpu::Buffer) -> Self {
        let label = Some("swarm animation");
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label,
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
        let pipeline = gpu
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label,
                layout: None,
                module: &module,
                entry_point: Some("animate"),
                compilation_options: Default::default(),
                cache: gpu.pipeline_cache(),
            });
        let params = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label,
            size: size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: instances.as_entire_binding(),
                },
            ],
        });
        Self {
            spec,
            pipeline,
            bind,
            params,
        }
    }
    pub fn contains_owner_range(&self, first: usize, count: usize) -> bool {
        let start = self.spec.first as usize;
        count != 0
            && first < start + PARTS * self.spec.count as usize
            && first.saturating_add(count) > start
    }
    pub fn encode(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        time: f32,
        timestamp: Option<(&wgpu::QuerySet, u32)>,
    ) {
        let Spec {
            first,
            count,
            origin,
            scale,
        } = self.spec;
        gpu.queue.write_buffer(
            &self.params,
            0,
            bytemuck::bytes_of(&Params {
                origin_scale: origin.extend(scale).to_array(),
                first,
                count,
                time,
                pad: 0,
            }),
        );
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("swarm animation"),
            timestamp_writes: timestamp.map(|(query_set, start)| {
                wgpu::ComputePassTimestampWrites {
                    query_set,
                    beginning_of_pass_write_index: Some(start),
                    end_of_pass_write_index: Some(start + 1),
                }
            }),
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.dispatch_workgroups((count * 8).div_ceil(64), 1, 1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swarm_layouts_and_ownership() {
        let m = naga::front::wgsl::parse_str(SHADER)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&m)
        .unwrap();
        for (name, bytes) in [
            ("Params", size_of::<Params>()),
            ("Instance", size_of::<crate::scene::GpuInstance>()),
        ] {
            let ty = m
                .types
                .iter()
                .find(|(_, t)| t.name.as_deref() == Some(name))
                .unwrap()
                .1;
            assert!(matches!(&ty.inner,naga::TypeInner::Struct {span,..} if *span as usize==bytes));
        }
        let mut scene = Scene::default();
        assert!(reserve(&mut scene, 0, Vec3::ZERO, 1.).is_err());
        reserve(&mut scene, 1000, Vec3::ZERO, 1.).unwrap();
        assert_eq!(scene.instances.len(), 1000 * PARTS);
        assert_eq!(scene.dynamic_instances[0], 0..1000 * PARTS);
        assert!(reserve(&mut scene, 1, Vec3::ZERO, 1.).is_err());
    }
}
