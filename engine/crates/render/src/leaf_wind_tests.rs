use super::*;
use crate::{cluster::ClusterMesh, primitives::quad, scene::{Scene, Material, ALPHA_TEST, THIN_FOLIAGE, BARK_LAYER}};
use wgpu::BufferUsages as Usage;

#[test]
#[ignore = "serial GPU fixture; requires an idle adapter"]
fn card_leaves_flutter_inside_shared_wind_bounds() {
    let gpu = Gpu::new().unwrap();
    let mut scene = Scene::default();
    let mut bark = quad(scene.add_material(Material { layer: BARK_LAYER, ..Material::zeroed() }));
    let mut leaf = quad(scene.add_material(Material { flags: ALPHA_TEST | THIN_FOLIAGE, ..Material::zeroed() }));
    for v in &mut bark.vertices { v.pos[1] = (v.pos[1] + 0.5) * 10.; }
    for v in &mut leaf.vertices { v.pos[1] += 9.5; }
    let mesh = scene.add_mesh(&ClusterMesh::build(&[bark.part(), leaf.part()]));
    scene.register_tree_wind(mesh);
    scene.add_instance(mesh, glam::Affine3A::IDENTITY);
    scene.dynamic_instances.push(0..1);
    let triangle = |material| {
        let c = scene.clusters.iter().find(|c| c.material == material).unwrap();
        scene.tris[c.first_tri as usize]
    };
    let wood = triangle(bark.material);
    let spray = triangle(leaf.material);
    assert_eq!(wood >> 24, 0);
    assert_ne!(spray >> 24, 0);

    let storage = |contents: &[u8]| gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents, usage: Usage::STORAGE,
    });
    let wind = WindRenderer::for_scene(&gpu, &storage(bytemuck::cast_slice(&scene.instances)), &storage(&[0; 4]), &scene).unwrap();
    let buffer = |size, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size, usage, mapped_at_creation: false,
    });
    // Record one second, then freeze, wake and disable. A second seat near
    // the tree must keep both the trunk and the leaves moving for both views.
    const SAMPLES: usize = 25;
    const COUNT: usize = SAMPLES + 3;
    let history = buffer(COUNT as u64 * 16, Usage::COPY_DST | Usage::STORAGE);
    let far = Vec3::Z * 150.;
    let mut state = WindState { strength: 0.35, tree_shear: 0.045, ..Default::default() };
    for i in 0..COUNT {
        let cameras = [far, Vec3::ZERO];
        let seats = if i == SAMPLES { 1 } else { 2 };
        wind.set_freeze(&gpu, Some(WindFreeze::DEFAULT), &cameras[..seats]);
        state.time_seconds = i as f64 / (SAMPLES - 1) as f64;
        if i == COUNT - 1 { state.strength = 0.; }
        wind.update(&gpu, &state).unwrap();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        assert!(wind.encode(&mut enc, None));
        enc.copy_buffer_to_buffer(wind.buffer(), 0, &history, i as u64 * 16, 16);
        gpu.queue.submit([enc.finish()]);
    }

    // Treat each snapshot as an owner. Exercise the same triangle lookup and
    // deformation as raster and shadow passes, with a single GPU readback.
    let source = format!(r#"{}
        @group(0) @binding(0) var<storage, read_write> results: array<vec4<f32>>;
        @compute @workgroup_size(32) fn probe(@builtin(local_invocation_index) i: u32) {{
            if i >= arrayLength(&wind_coefficients) {{ return; }}
            let tip = vec3<f32>(0., 10., 0.);
            let a = triangle_wind_position(triangle_wind(i, 0., {wood}u), tip);
            let b = triangle_wind_position(triangle_wind(i, 0., {spray}u), tip);
            results[2u*i] = vec4<f32>(a.xz, b.xz);
            results[2u*i+1u] = wind_coefficients[i];
        }}"#, common_source());
    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None, source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None, layout: None, module: &module, entry_point: Some("probe"),
        compilation_options: Default::default(), cache: None,
    });
    let bytes = COUNT as u64 * 32;
    let output = buffer(bytes, Usage::STORAGE | Usage::COPY_SRC);
    let read = buffer(bytes, Usage::COPY_DST | Usage::MAP_READ);
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: output.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 12, resource: history.as_entire_binding() },
        ],
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    enc.copy_buffer_to_buffer(&output, 0, &read, 0, bytes);
    gpu.queue.submit([enc.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.wait();
    let data = read.slice(..).get_mapped_range().unwrap();
    let rows: &[[f32; 8]] = bytemuck::cast_slice(&data);
    assert_eq!(rows[SAMPLES], [0.; 8], "frozen");
    assert_ne!(rows[SAMPLES + 1][7], 0., "second camera wakes the leaves");
    assert_eq!(rows[SAMPLES + 2], [0.; 8], "wind off clears both modes");
    let mut trunk = Vec::new();
    let mut flutter = Vec::new();
    for &[x, z, lx, lz, sx, sz, bound, _] in &rows[..SAMPLES] {
        let wood = Vec2::new(x, z);
        let tip = Vec2::new(lx, lz);
        assert!(wood.distance(Vec2::new(sx, sz) * 10.) < 1e-6, "wood must only sway");
        assert!(tip.length() <= bound + 1e-6 && wood.length() <= bound + 1e-6);
        trunk.push(wood);
        flutter.push(tip - wood);
    }
    let travel = |p: &[Vec2]| p.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
    let (slow, fast) = (travel(&trunk), travel(&flutter));
    eprintln!("tip at 10 m, strength 0.35, 24 intervals: trunk {slow:.4} m, leaf relative to trunk {fast:.4} m");
    assert!(slow > 0.001 && fast > 0.25 && fast > 5. * slow, "trunk {slow} m, leaf relative to trunk {fast} m");
}
