//! Serialized raster-pool addressing. The source/brick plant ABI stays intact.
use super::{meadow_pool_bytes, meadow_pool_plant_words, meadow_pool_profile, Settings};
use bytemuck::Zeroable;
use wgpu::util::DeviceExt;

#[test]
fn compact_pool_requires_homogeneous_windswept_and_keeps_mixed_branches() {
    use crate::{foliage_assembly::MeadowBladeBudget, meadow_data::MeadowGeometry};
    let mut classic =
        MeadowGeometry::cook_with_blade_budget(73, 0.0, MeadowBladeBudget::Blades120).unwrap();
    let mut windswept =
        MeadowGeometry::cook_windswept(73, 0.0, MeadowBladeBudget::Blades120).unwrap();
    assert_eq!(meadow_pool_profile(&classic), 0.0);
    assert_eq!(meadow_pool_profile(&windswept), 2.0);
    classic.vertices[0].anchor[3] = 0.5;
    windswept.vertices[0].anchor[3] = 0.0;
    for mixed in [&classic, &windswept] {
        assert_eq!(meadow_pool_profile(mixed), 1.0);
        assert_eq!(meadow_pool_plant_words(meadow_pool_profile(mixed)), 28);
    }
    // A frame update must preserve the layout chosen when the pool was
    // allocated, including the compact discriminator rather than just >0.
    for profile in [0.0, 1.0, 2.0] {
        let mut settings = Settings::zeroed();
        settings.shape[3] = 25.0;
        settings.range[0] = 35.0;
        settings.wind_history[3] = profile;
        let wind = crate::wind::WindState::default();
        let frame = settings
            .for_frame(
                Default::default(),
                &super::Clock {
                    current: wind,
                    previous: wind,
                    valid: true,
                },
            )
            .unwrap();
        assert_eq!(frame.wind_history[3], profile);
    }
}

#[test]
fn species_recipes_share_one_compact_pool_and_unchanged_capacity() {
    use crate::{foliage_assembly::MeadowBladeBudget,meadow_data::MeadowGeometry,meadow_windswept::WindsweptRecipe};
    let geometry=MeadowGeometry::cook_windswept_recipes(73,0.0,MeadowBladeBudget::Blades120,
        [WindsweptRecipe {height_scale:0.5,width_scale:0.9,..Default::default()},
            WindsweptRecipe {height_scale:0.7,width_scale:1.4,..Default::default()},
            WindsweptRecipe {height_scale:1.15,..Default::default()}],12.0).unwrap();
    let profile=meadow_pool_profile(&geometry);
    assert_eq!(profile,2.0);assert_eq!(meadow_pool_plant_words(profile),12);
    assert_eq!(meadow_pool_bytes(1_252_161,profile),75_129_660);
}

#[test]
fn compact_pool_ranges_are_disjoint_and_250m_fits_128mib_binding() {
    let dimension = ((250.0 / crate::meadow_data::ROOT_CELL).ceil() as u32 + 3) * 2 + 1;
    let capacity = dimension * dimension;
    assert_eq!((dimension, capacity), (1119, 1_252_161));
    assert_eq!(meadow_pool_bytes(capacity, 0.0), 155_267_964);
    assert_eq!(meadow_pool_bytes(capacity, 2.0), 75_129_660);
    assert!(meadow_pool_bytes(capacity, 2.0) < 128 * 1024 * 1024);
    assert!(meadow_pool_bytes(capacity, 0.0) > 128 * 1024 * 1024);
    for count in [1, 3, 7, capacity] {
        for (profile, stride) in [(0.0, 28u32), (1.0, 28), (2.0, 12)] {
            assert_eq!(meadow_pool_plant_words(profile), stride);
            let list_start = count * stride;
            assert_eq!((count - 1) * stride + stride - 1, list_start - 1);
            for lod in 0..3 {
                let first = list_start + lod * count;
                let last = first + count - 1;
                assert!(first >= list_start && last < count * (stride + 3));
                if lod > 0 {
                    assert_eq!(first, list_start + (lod - 1) * count + count);
                }
            }
            assert_eq!(
                u64::from(list_start + 3 * count) * 4,
                meadow_pool_bytes(count, profile)
            );
        }
    }
}

fn item<'a>(source: &'a str, marker: &str) -> &'a str {
    let start = source
        .find(marker)
        .unwrap_or_else(|| panic!("missing WGSL item {marker}"));
    let body = source[start..].find('{').unwrap() + start;
    let mut depth = 0;
    for (index, byte) in source.as_bytes().iter().enumerate().skip(body) {
        if *byte == b'{' {
            depth += 1;
        }
        if *byte == b'}' {
            depth -= 1;
            if depth == 0 {
                return &source[start..=index];
            }
        }
    }
    panic!("unterminated WGSL item {marker}");
}

// Exercise the real GPU selection and source fold with the renderer's actual
// packed history. The probes include a 1.6 m blade on a steep bank.
fn pressure_source() -> String {
    [
        include_str!("shaders/meadow_field.wgsl"),
        include_str!("shaders/meadow_common.wgsl"),
        r#"
@group(0) @binding(0) var<uniform> meadow:MeadowSettings;
@group(0) @binding(1) var<storage,read> meadow_recipe:array<vec4<f32>>;
@group(0) @binding(2) var<storage,read_write> probes:array<vec4<f32>>;
"#,
        item(include_str!("shaders/meadow_generate.wgsl"), "fn meadow_pressure_sample("),
        item(include_str!("shaders/meadow_render.wgsl"), "fn meadow_press_blade("),
        r#"
@compute @workgroup_size(1)
fn verify(@builtin(global_invocation_id) id:vec3<u32>) {
    let i=id.x;
    let sites=array<vec3<f32>,9>(
        vec3<f32>(-0.6,0.0,0.0),vec3<f32>(0.6,0.0,0.0),
        vec3<f32>(8.0,0.90,1.8),vec3<f32>(16.0,0.0,0.0),
        vec3<f32>(24.0,0.0,0.0),vec3<f32>(24.0,0.0,0.0),
        vec3<f32>(24.0,0.0,-5.0),vec3<f32>(24.0,0.0,-5.0),
        vec3<f32>(100.0,0.0,0.0));
    let pivot=sites[i];
    let root=vec4<f32>(pivot,1.6);
    let yaw=vec4<f32>(1.0,0.0,0.0,select(0.0,0.5,i==2u));
    let history=select(0u,u32(meadow.dispatch.y),i==5u || i==7u);
    let stamp=meadow_pressure_sample(root,yaw.zw,u32(meadow.dispatch.x),history);
    let p=meadow_press_blade(pivot+vec3<f32>(0.0,1.6,0.0),pivot,yaw,root,stamp);
    let base=meadow_press_blade(pivot,pivot,yaw,root,stamp);
    probes[i]=vec4<f32>(meadow_ground_shear(p.xyz-pivot,-yaw.zw),distance(base.xyz,pivot));
}
"#,
    ].join("\n")
}

#[test]
fn meadow_pressure_compute_fixture_validates() {
    let source = pressure_source();
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
}

#[test]
#[ignore = "serial GPU fixture; requires an idle adapter"]
fn meadow_pressure_gpu_keeps_roots_folds_blades_and_reprojects_tracks() {
    use super::{Footprint, pressure::Pressure};
    use glam::{Vec2, Vec3};
    use wgpu::BufferUsages as Usage;
    let mut pressure = Pressure::default();
    let mut bodies = [0, 1, 2, 3].map(|id| Footprint {
        id, center: Vec3::new(id as f32 * 8.0, if id == 2 { 2.0 } else { 0.0 }, 0.0),
        forward: Vec2::NEG_Y, half_extent: Vec2::new(1.0, 2.0),
    });
    pressure.update(0.0, &bodies).unwrap();
    pressure.finish_frame();
    bodies[3].center.z = -5.0;
    for t in [0.1, 0.3, 0.5, 0.7] { pressure.update(t, &bodies).unwrap(); }
    let mut settings = Settings::zeroed();
    settings.support = [0.25, 1.0, 0.0, 0.0];
    settings.dispatch = [21, pressure.previous_offset, 0, 0];
    let mut recipe = vec![[0.0f32; 4]; 21];
    recipe.extend_from_slice(&pressure.upload);
    let gpu = crate::Gpu::new().expect("headless GPU");
    let shader = super::shader(&gpu, "meadow pressure oracle", pressure_source());
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("meadow pressure probes"), layout: None, module: &shader,
        entry_point: Some("verify"), compilation_options: Default::default(), cache: None,
    });
    let uniform = super::buffer(&gpu, "pressure settings", bytemuck::bytes_of(&settings), Usage::UNIFORM);
    let input = super::buffer(&gpu, "pressure samples", bytemuck::cast_slice(&recipe), Usage::STORAGE);
    let output = super::buffer(&gpu, "probe output", &[0u8; 9 * 16], Usage::STORAGE | Usage::COPY_SRC);
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("pressure"), layout: &pipeline.get_bind_group_layout(0),
        entries: &[(0, &uniform), (1, &input), (2, &output)]
            .map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }),
    });
    let read = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe readback"), size: output.size(),
        usage: Usage::COPY_DST | Usage::MAP_READ, mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(9, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &read, 0, output.size());
    gpu.queue.submit([encoder.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map pressure readback"));
    gpu.wait();
    let bytes = read.slice(..).get_mapped_range().unwrap();
    let probes: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
    assert!(probes.iter().all(|p| p[3] < 1e-5), "detached roots: {probes:?}");
    assert!(probes[0][0] < -0.5 && probes[1][0] > 0.5, "blades must part: {probes:?}");
    for i in [0, 1, 2, 5, 6] { assert!(probes[i][1].abs() < 0.041, "under body: {probes:?}"); }
    for i in [3, 7, 8] { assert!((probes[i][1] - 1.6).abs() < 1e-5, "unaffected: {probes:?}"); }
    assert!((0.2..1.5).contains(&probes[4][1]), "trail should be recovering: {probes:?}");
}

fn sentinel_source() -> String {
    let generate = include_str!("shaders/meadow_generate.wgsl");
    let render = include_str!("shaders/meadow_render.wgsl");
    let visibility = include_str!("shaders/meadow_visibility.wgsl");
    let visible_variant = visibility
        .lines()
        .find(|line| {
            line.trim_start()
                .starts_with("let variant=meadow_pool[owner*")
        })
        .unwrap();
    [
        include_str!("shaders/meadow_field.wgsl").to_owned(),
        include_str!("shaders/meadow_common.wgsl").to_owned(),
        item(generate, "struct MeadowDrawArgs ").to_owned() + ";",
        item(generate, "struct MeadowCandidate ").to_owned() + ";",
        r#"
@group(0) @binding(0) var<uniform> meadow:MeadowSettings;
@group(0) @binding(1) var<storage,read_write> meadow_pool:array<u32>;
@group(0) @binding(2) var<storage,read_write> meadow_args:array<MeadowDrawArgs,3>;
"#
        .to_owned(),
        item(generate, "fn meadow_write4(").to_owned(),
        item(generate, "fn meadow_store_candidate(").to_owned(),
        item(render, "fn meadow_read4(").to_owned(),
        item(render, "fn meadow_source_owner(").to_owned(),
        format!("fn visible_variant(owner:u32)->u32 {{{visible_variant}\nreturn variant;}}"),
        r#"
@compute @workgroup_size(1) fn verify() {
    let capacity=u32(meadow.dispatch.w);let stride=meadow_plant_words(meadow.wind_history.w);
    for(var slot=0u;slot<capacity;slot++) {
        var c:MeadowCandidate;c.valid=true;c.lod=slot%3u;
        let base=slot*100u;
        c.plant.root_scale=vec4<f32>(f32(base),f32(base+1u),f32(base+2u),f32(base+3u));
        c.plant.yaw=vec4<f32>(f32(base+4u),f32(base+5u),f32(base+6u),f32(base+7u));
        c.plant.road_variant_tint=vec4<u32>(base+8u,base+9u,base+10u,base+11u);
        for(var branch=0u;branch<4u;branch++) {
            let n=base+12u+branch*4u;
            c.plant.branches[branch]=vec4<f32>(f32(n),f32(n+1u),f32(n+2u),f32(n+3u));
        }
        meadow_store_candidate(c,slot,capacity);
    }
    // One invocation deliberately serializes writes and dependent reads.
    // Test the real draw-list consumer plus the real visibility variant read.
    let footer=meadow_pool_words(capacity,meadow.wind_history.w);var index=0u;
    for(var lod=0u;lod<3u;lod++) {
        let count=atomicLoad(&meadow_args[lod].instance_count);
        for(var draw=0u;draw<count;draw++) {
            let owner=meadow_source_owner(draw,lod,capacity);
            let root=meadow_read4(owner*stride);
            meadow_pool[footer+index*3u]=owner;
            meadow_pool[footer+index*3u+1u]=bitcast<u32>(root.x);
            meadow_pool[footer+index*3u+2u]=visible_variant(owner);index++;
        }
        meadow_pool[footer+capacity*3u+lod]=count;
    }
    meadow_pool[footer+capacity*3u+3u]=meadow_source_owner(capacity,0u,capacity);
    meadow_pool[footer+capacity*3u+4u]=meadow_source_owner(0u,3u,capacity);
}
"#
        .to_owned(),
    ]
    .join("\n")
}

#[test]
fn compact_pool_shader_validates_and_source_brick_abi_is_unchanged() {
    let source = sentinel_source();
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    let plant = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("MeadowPlant"))
        .unwrap()
        .1;
    let naga::TypeInner::Struct { span, members } = &plant.inner else {
        panic!("plant ABI must be a struct")
    };
    assert_eq!(*span, 112);
    assert_eq!(
        members
            .iter()
            .find(|member| member.name.as_deref() == Some("branches"))
            .unwrap()
            .offset,
        48
    );
    let source = format!(
        "{}\n{};",
        include_str!("shaders/meadow_common.wgsl"),
        item(
            include_str!("shaders/meadow_brick_field.wgsl"),
            "struct BrickRoot "
        )
    );
    // Parsing resolves layout independently of unrelated source-field helpers.
    let module = naga::front::wgsl::parse_str(&format!(
        "{}\n{source}",
        include_str!("shaders/meadow_field.wgsl")
    ))
    .unwrap();
    let brick = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("BrickRoot"))
        .unwrap()
        .1;
    assert!(matches!(
        brick.inner,
        naga::TypeInner::Struct { span: 128, .. }
    ));
}

#[test]
#[ignore = "serial GPU fixture; requires an idle adapter"]
fn compact_pool_gpu_serialization_preserves_legacy_and_drawlists() {
    const CAPACITY: u32 = 7;
    const SENTINEL: u32 = 0xa5a5a5a5;
    let gpu = crate::Gpu::new().expect("headless GPU");
    let shader = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("actual meadow pool serialization"),
            source: wgpu::ShaderSource::Wgsl(sentinel_source().into()),
        });
    let pipeline = gpu
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("meadow pool sentinel"),
            layout: None,
            module: &shader,
            entry_point: Some("verify"),
            compilation_options: Default::default(),
            cache: None,
        });
    let mut classic = None;
    for profile in [0.0, 1.0, 2.0] {
        let stride = meadow_pool_plant_words(profile);
        let footer = (CAPACITY * (stride + 3)) as usize;
        let count = footer + (CAPACITY * 3) as usize + 8;
        let mut settings = Settings::zeroed();
        settings.dispatch[3] = CAPACITY as i32;
        settings.wind_history[3] = profile;
        let uniform = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pool layout profile"),
                contents: bytemuck::bytes_of(&settings),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let pool = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sentinel meadow pool"),
                contents: bytemuck::cast_slice(&vec![SENTINEL; count]),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            });
        let args = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sentinel draw arguments"),
                contents: bytemuck::cast_slice(&[0u32; 15]),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let read = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pool sentinel readback"),
            size: (count * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pool sentinel"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: pool.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: args.as_entire_binding(),
                },
            ],
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&pool, 0, &read, 0, (count * 4) as u64);
        gpu.queue.submit([encoder.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map pool sentinel"));
        gpu.wait();
        let bytes = read.slice(..).get_mapped_range().unwrap();
        let actual: &[u32] = bytemuck::cast_slice(&bytes);
        let mut expected = vec![SENTINEL; count];
        for owner in 0..CAPACITY {
            for word in 0..stride {
                let value = owner * 100 + word;
                expected[(owner * stride + word) as usize] = if (8..12).contains(&word) {
                    value
                } else {
                    (value as f32).to_bits()
                };
            }
            expected[(CAPACITY * stride + (owner % 3) * CAPACITY + owner / 3) as usize] = owner;
        }
        let mut draw = 0;
        for lod in 0..3u32 {
            let owners: Vec<_> = (0..CAPACITY).filter(|owner| owner % 3 == lod).collect();
            expected[footer + (CAPACITY * 3 + lod) as usize] = owners.len() as u32;
            for owner in owners {
                expected[footer + draw * 3] = owner;
                expected[footer + draw * 3 + 1] = ((owner * 100) as f32).to_bits();
                // High bits address pressure samples. Visibility decodes
                // only the two-bit variant from the unmodified pool word.
                expected[footer + draw * 3 + 2] = (owner * 100 + 10) & 3;
                draw += 1;
            }
        }
        expected[footer + (CAPACITY * 3 + 3) as usize] = u32::MAX;
        expected[footer + (CAPACITY * 3 + 4) as usize] = u32::MAX;
        assert_eq!(
            actual, expected,
            "profile={profile}: owners, branches, lists, visibility or guard words changed"
        );
        if profile == 0.0 {
            classic = Some(actual.to_vec());
        }
        if profile == 1.0 {
            assert_eq!(
                actual,
                classic.as_ref().unwrap(),
                "mixed source retains classic serialized ABI"
            );
        }
    }
}
