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
    // A branch and its lateral. Rig addresses are one-based relative
    // to the end of the three-vec4 scene header, as in SceneTables.
    scene.tree_rig = vec![
        [0., 8., 0., 0.8f32].map(f32::to_bits),
        [2f32.to_bits(), 0.11f32.to_bits(), 0, 0],
        [1., 9., 0., 2.5f32].map(f32::to_bits),
        [1f32.to_bits(), 0.15f32.to_bits(), 1, std::f32::consts::FRAC_PI_2.to_bits()],
        [3, 3, 0, 0],
    ];
    let card = scene.clusters.iter().position(|c| c.material == leaf.material).unwrap();
    scene.clusters[card].order |= 5 << 2;
    scene.tree_wind_bounds[mesh] = 0.4;
    let mut tables = vec![[0u32; 4]; 3];
    tables.extend_from_slice(&scene.tree_rig);
    let tables = storage(bytemuck::cast_slice(&tables));
    let wind = WindRenderer::for_scene(&gpu, &storage(bytemuck::cast_slice(&scene.instances)), &storage(&[0; 4]), &scene).unwrap();
    let buffer = |size, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size, usage, mapped_at_creation: false,
    });
    // Record one second, then freeze, wake, storm and disable. A second seat near
    // the tree must keep both the trunk and the leaves moving for both views.
    const SAMPLES: usize = 61;
    const COUNT: usize = SAMPLES + 5;
    let history = buffer(COUNT as u64 * 16, Usage::COPY_DST | Usage::STORAGE);
    let far = Vec3::Z * 150.;
    let storm = WindState { strength: 1., time_seconds: 1.7, ..Default::default() };
    let mut state = WindState { strength: 0.35, tree_shear: 0.045, ..Default::default() };
    for i in 0..COUNT {
        let near = if i == SAMPLES + 2 { Vec3::Z * 50. } else { Vec3::ZERO };
        let cameras = [far, near];
        let seats = if i == SAMPLES { 1 } else { 2 };
        wind.set_freeze(&gpu, Some(WindFreeze::DEFAULT), &cameras[..seats]);
        state.time_seconds = i as f64 / (SAMPLES - 1) as f64;
        if i == COUNT - 1 { state.strength = 0.; }
        wind.update(&gpu, if i == SAMPLES + 3 { &storm } else { &state }).unwrap();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        assert!(wind.encode(&mut enc, None));
        enc.copy_buffer_to_buffer(wind.buffer(), 0, &history, i as u64 * 16, 16);
        gpu.queue.submit([enc.finish()]);
    }

    // Treat each snapshot as an owner. Exercise the same triangle lookup and
    // deformation as raster and shadow passes, with a single GPU readback.
    let source = format!(r#"{}
        struct Instance {{ r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>, scale: f32 }}
        @group(0) @binding(1) var<storage, read> scene_tables: array<vec4<u32>>;
        {}
        @group(0) @binding(0) var<storage, read_write> results: array<vec4<f32>>;
        @compute @workgroup_size(128) fn probe(@builtin(local_invocation_index) i: u32) {{
            if i >= arrayLength(&wind_coefficients) {{ return; }}
            let tip = vec3<f32>(0., 10., 0.);
            let a = triangle_wind_position(triangle_wind(i, 0., {wood}u), tip);
            let b = triangle_wind_position(triangle_wind(i, 0., {spray}u), tip);
            let pulse = wind_coefficients[i].w;
            let tag = {spray}u >> 24u;
            let pin = vec2<f32>(128.0 / 255.0);
            let root = leaf_lookup(pulse, tag, vec4<f32>(pin, 1.0, 0.4));
            let blade = vec4<f32>(pin + vec2<f32>(0.16, 0.0), 1.0, 0.4);
            let twig = leaf_lookup(pulse, tag, vec4<f32>(blade.xy, 0.0, 0.4));
            let slow = leaf_lookup(pulse, tag, blade);
            let fast = leaf_lookup(pulse, tag, vec4<f32>(blade.xy, 0.1, 0.4));
            // Same spray, same length, different blade. A whole-card
            // translation cannot pass this relative travel check.
            let peer = leaf_lookup(pulse, tag, vec4<f32>(blade.xyz, 0.65));
            let long = leaf_lookup(pulse, tag, vec4<f32>(1., 1., 1., 0.4));
            results[6u*i] = vec4<f32>(a.xz, b.xz);
            results[6u*i+1u] = wind_coefficients[i];
            results[6u*i+2u] = vec4<f32>(root.xy, twig.xy);
            results[6u*i+3u] = vec4<f32>(slow.xy, slow.z, fast.z);
            results[6u*i+4u] = vec4<f32>(peer.xy, slow.w, length(long.xy));
            let rest = Instance(vec4<f32>(1,0,0,0), vec4<f32>(0,1,0,0), vec4<f32>(0,0,1,0), 1.0);
            let joint = baked_branch(rest, 5u << 2u, 0u, pulse);
            let p = vec4<f32>(1,9,1,1);
            let bent = vec3<f32>(dot(joint.r0,p), dot(joint.r1,p), dot(joint.r2,p));
            results[6u*i+5u] = vec4<f32>(bent - p.xyz, 0.0);
        }}"#, common_source(), branch_source());
    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None, source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None, layout: None, module: &module, entry_point: Some("probe"),
        compilation_options: Default::default(), cache: None,
    });
    let bytes = COUNT as u64 * 96;
    let output = buffer(bytes, Usage::STORAGE | Usage::COPY_SRC);
    let read = buffer(bytes, Usage::COPY_DST | Usage::MAP_READ);
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: output.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: tables.as_entire_binding() },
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
    let rows: &[[f32; 24]] = bytemuck::cast_slice(&data);
    assert_eq!(rows[SAMPLES], [0.; 24], "frozen");
    assert_ne!(rows[SAMPLES + 1][7], 0., "second camera wakes the leaves");
    assert_eq!(rows[SAMPLES + 2][7], 0., "distant flutter fades first");
    assert!(rows[SAMPLES + 2][6] > 0., "wood still sways at 50 m");
    let crest = &rows[SAMPLES + 3];
    let tip = Vec2::new(crest[0], crest[1]);
    assert_eq!(&crest[..2], &crest[2..4], "wood and leaves ride the same gust");
    assert!(tip.distance(storm.sample_instance_shear(&scene, 0) * 10.) < 1e-4);
    assert!(tip.length() > 0.6 && tip.length() <= crest[6], "storm within the culling envelope");
    assert_eq!(rows[SAMPLES + 4], [0.; 24], "wind off clears both modes");
    let samples = &rows[..SAMPLES];
    let mut peak = 0f32;
    let mut relative = 0f32;
    let mut roll = 0f32;
    for r in samples {
        let wood = Vec2::new(r[0], r[1]);
        assert_eq!(&r[..2], &r[2..4], "whole card follows the branch at any height");
        assert!(wood.distance(Vec2::new(r[4], r[5]) * 10.) < 1e-6);
        assert!(wood.length() <= r[6] + 1e-6);
        assert!(r[7] < 0.);
        assert_eq!(r[8..12], [0.; 4], "no flutter at the attachment or on a twig");
        let delta = Vec2::new(r[12], r[13]);
        assert!(((Vec2::X * 0.01 + delta).length() - 0.01).abs() < 0.00001);
        peak = peak.max(delta.length());
        relative += delta.distance_squared(Vec2::new(r[16], r[17]));
        roll = roll.max(r[18].abs());
        assert!(r[19] <= 0.007501, "long blades stay inside the projected rim");
    }
    let crossings = |k: usize| samples.windows(2)
        .filter(|pair| pair[0][k].is_sign_positive() != pair[1][k].is_sign_positive()).count();
    eprintln!("strength 0.35, 60 intervals, long/short zero crossings: {}/{}, peak tip displacement {:.1}% of radius",
        crossings(14), crossings(15), 100. * peak / 0.01);
    assert!((5..=6).contains(&crossings(14)) && (8..=9).contains(&crossings(15)));
    let relative_rms = (relative / SAMPLES as f32).sqrt() / 0.01;
    eprintln!("equal-length neighbours, relative RMS {relative_rms:.3} radii, peak roll {roll:.3}");
    assert!((0.0021..0.0033).contains(&peak));
    assert!((0.20..0.34).contains(&relative_rms) && (0.21..0.34).contains(&roll));
    // At 10 m above the root the supporting wood should travel several
    // centimetres in a second, without following the fast leaf cycles.
    let crosswind = state.direction.perp();
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    let mut last = Vec2::new(samples[0][0], samples[0][1]);
    for (i, r) in samples.iter().enumerate() {
        let wind = WindState { strength: 0.35, time_seconds: i as f64 / 60., ..state };
        let picked = wind.sample_instance_shear(&scene, 0);
        assert!(picked.distance(Vec2::new(r[4], r[5])) < 1e-6, "CPU/GPU card wind at {i}");
        let rest = Vec3::new(1., 9., 1.);
        let branch = wind.sample_tree_branch(&scene, 0, card, 0, &[]);
        let offset = branch.transform_point3(rest) - rest;
        assert!(offset.distance(Vec3::from_slice(&r[20..23])) < 2e-5, "CPU/GPU fork at {i}");
        let tip = Vec2::new(r[0], r[1]);
        assert!(offset.length() + tip.length() <= r[6] + 1e-5);
        let lateral = tip.dot(crosswind);
        low = low.min(lateral);
        high = high.max(lateral);
        assert!(tip.distance(last) < 0.005, "no rapid whole-branch shake");
        assert!(tip.length() <= 10. * 0.35 * state.tree_shear + 1e-6);
        last = tip;
    }
    assert!(samples.iter().any(|r| Vec3::from_slice(&r[20..23]).length() > 0.01));
    assert_eq!(rows[SAMPLES + 2][20..23], [0.; 3], "branch stops before the trunk");
    eprintln!("lateral wood travel at 10 m: {:.1} cm", (high - low) * 100.);
    assert!((0.045..0.080).contains(&(high - low)));
}
