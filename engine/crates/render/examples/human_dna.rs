//! Headless DNA reference lineup. Run with cargo run -p render --example human_dna.
use glam::Vec3;
use render::{
    Camera, Gpu,
    humans::{Dna, Far, Instance, ReviewRenderer},
};

fn main() -> Result<(), String> {
    let (w, h) = (2880, 1800);
    // Seed, height, weight, muscle, shoulder balance, age and shirt dye.
    let cast = [
        (249, 1.58, 64., 0.32, -0.95, 34., [0.80, 0.34, 0.30]),
        (10409, 1.90, 77., 0.36, 0.12, 25., [0.23, 0.34, 0.57]),
        (53, 1.80, 95., 0.98, 0.92, 42., [0.19, 0.31, 0.24]),
        (376, 1.68, 91., 0.22, 0.05, 72., [0.85, 0.59, 0.23]),
    ];
    let instances: Vec<_> = cast
        .into_iter()
        .enumerate()
        .map(
            |(i, (seed, height_m, weight_kg, muscle, shape, age_years, shirt))| {
                let dna = Dna {
                    height_m,
                    weight_kg,
                    muscle,
                    shape,
                    age_years,
                };
                Instance::from_dna(
                    seed,
                    Vec3::X * ((i as f32 - 1.5) * 0.79),
                    0.,
                    dna,
                    Some(shirt),
                )
            },
        )
        .collect();
    let far = Far::Mesh;
    let gpu = Gpu::new()?;
    let mut renderer = ReviewRenderer::new(&gpu, &instances, far)?;
    renderer.neutral_pose = true;
    let texture = |format, usage| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let col = texture(
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        wgpu::TextureFormat::Depth32Float,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let camera = Camera {
        pos: Vec3::new(0., 0.96, 7.5),
        target: Vec3::Y * 0.96,
        near: 0.04,
        fov_y: 15.6f32.to_radians(),
    };
    let start = std::time::Instant::now();
    while !renderer.detail_ready {
        renderer.load_detail(&gpu);
        if start.elapsed().as_secs() > 30 {
            return Err("Detail page timed out".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let sample = renderer.draw(&gpu, &camera, 0., &col, &depth)?;
    assert_eq!(sample.counts[2], 4);
    std::fs::create_dir_all("build").map_err(|e| e.to_string())?;
    let pixels = image::RgbaImage::from_raw(w, h, gpu.read_rgba8(&col)).unwrap();
    let resolved =
        image::imageops::resize(&pixels, w / 2, h / 2, image::imageops::FilterType::Lanczos3);
    resolved
        .save("build/human-dna.png")
        .map_err(|e| e.to_string())
}
