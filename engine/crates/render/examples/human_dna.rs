//! Headless DNA reference lineup. Run with cargo run -p render --example human_dna.
use glam::Vec3;
use render::{
    Camera, Gpu,
    humans::{Dna, Far, HairStyle, Instance, ReviewRenderer},
};

fn main() -> Result<(), String> {
    let wardrobe = std::env::args().any(|arg| arg == "--wardrobe");
    let styles = std::env::args().any(|arg| arg == "--styles");
    let clock = std::env::args()
        .skip_while(|a| a != "--time")
        .nth(1)
        .map_or(Ok(0.), |s| s.parse::<f32>())
        .map_err(|e| e.to_string())?;
    let reactions = std::env::args().any(|arg| arg == "--reactions");
    let expressions = reactions || std::env::args().any(|arg| arg == "--expressions");
    let hair = expressions || styles || std::env::args().any(|arg| arg == "--hair");
    let faces = hair || std::env::args().any(|arg| arg == "--faces");
    let (w, h) = if reactions {
        (1728, 864)
    } else if expressions {
        (1728, 504)
    } else if faces {
        (720, 800)
    } else {
        (2880, 1800)
    };
    let position = |i: usize| {
        Vec3::X
            * ((i as f32 - 1.5)
                * if reactions {
                    0.64
                } else if expressions {
                    0.314
                } else {
                    0.79
                })
    };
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
                if wardrobe {
                    use render::humans::{Fabric, Fit, Garment, Top};
                    let actor = Instance::from_dna(10409, position(i), 0.14,
                        Dna::seeded(10409, [1.75, 1.75]), Some([0.38,0.52,0.64]));
                    let (top, fit, fabric) = [
                        (Top::TShirt, Fit::Slim, Fabric::Cotton),
                        (Top::TShirt, Fit::Oversized, Fabric::Cotton),
                        (Top::Pullover, Fit::Regular, Fabric::Knit),
                        (Top::Jacket, Fit::Loose, Fabric::Denim),
                    ][i];
                    return actor.with_garment(Garment { top, fit, fabric });
                }
                if styles {
                    let seed = if i == 3 { 10409 } else { 53 };
                    let mut dna = Dna::seeded(seed, [1.75, 1.75]);
                    dna.age_years = 27.;
                    let cut = [
                        HairStyle::Afro,
                        HairStyle::Locs,
                        HairStyle::Straight,
                        HairStyle::Straight,
                    ][i];
                    return Instance::from_dna(
                        seed,
                        position(i),
                        [-0.31, -0.31, -0.31, 0.93][i],
                        dna,
                        Some(shirt),
                    )
                    .with_hair(cut);
                }
                if hair {
                    let mut dna = Dna::seeded(seed, [1.75, 1.75]);
                    dna.age_years = age_years;
                    let person = Instance::from_dna(
                        seed,
                        position(i),
                        if expressions {
                            [0.20, -0.07, 0.02, -0.24][i]
                        } else {
                            0.32
                        },
                        dna,
                        Some(shirt),
                    );
                    // A young curl, a blond crop, a bob and a receding grey cut.
                    let outfits = if reactions { [7, 2, 3, 1] } else { [7, 1, 4, 1] };
                    return person.street_body(outfits[i]);
                }
                if faces {
                    // Same identity, lighting and weight. Sweep only the androgen control.
                    let mut dna = Dna::seeded(10409, [1.75, 1.75]);
                    dna.age_years = 32.;
                    dna.androgen = i as f32 / 3.;
                    return Instance::from_dna(
                        10409,
                        position(i),
                        0.,
                        dna,
                        Some([0.23, 0.34, 0.57]),
                    );
                }
                let dna = Dna {
                    height_m,
                    weight_kg,
                    muscle,
                    shape,
                    age_years,
                    androgen: [0.08, 0.56, 0.95, 0.76][i],
                    frame: [0.39, 0.26, 0.72, 0.54][i],
                    fat_distribution: [0.24, 0.48, 0.42, 0.92][i],
                    angularity: [0.25, 0.85, 0.67, 0.16][i],
                };
                Instance::from_dna(seed, position(i), 0., dna, Some(shirt))
            },
        )
        .collect();
    let far = Far::Mesh;
    let gpu = Gpu::new()?;
    let mut renderer = ReviewRenderer::new(&gpu, &instances, far)?;
    renderer.neutral_pose = !reactions;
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
    let camera = if wardrobe {
        Camera {
            pos: Vec3::new(0., 1.26, 4.),
            target: Vec3::Y * 1.26,
            near: 0.04,
            fov_y: 27.5f32.to_radians(),
        }
    } else if faces {
        let eye_level = if reactions {
            1.368
        } else if styles {
            1.56
        } else if hair {
            1.618
        } else {
            1.60
        };
        Camera {
            pos: Vec3::new(0., eye_level, 1.95),
            target: Vec3::Y * eye_level,
            near: 0.04,
            fov_y: (if reactions {
                36.86
            } else if styles {
                19.
            } else {
                10.74f32
            })
            .to_radians(),
        }
    } else {
        Camera {
            pos: Vec3::new(0., 0.96, 7.5),
            target: Vec3::Y * 0.96,
            near: 0.04,
            fov_y: 15.6f32.to_radians(),
        }
    };
    let start = std::time::Instant::now();
    while !renderer.detail_ready {
        renderer.load_detail(&gpu);
        if start.elapsed().as_secs() > 30 {
            return Err("Detail page timed out".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if expressions {
        let path = if reactions {
            "build/human-reactions"
        } else {
            "build/human-expressions"
        };
        std::fs::create_dir_all(path).map_err(|e| e.to_string())?;
        for frame in 0..96 {
            let time = clock + frame as f32 / 20.;
            if reactions {
                let ramp = |start: f32, duration: f32| ((time - start) / duration).clamp(0., 1.);
                renderer.mood = [
                    ramp(0.55, 0.65) - ramp(1.7, 0.58),
                    ramp(2.4, 0.41) - ramp(3.43, 0.94),
                ];
            }
            let sample = renderer.draw(&gpu, &camera, time, &col, &depth)?;
            assert_eq!(sample.counts[2], 4);
            image::RgbaImage::from_raw(w, h, gpu.read_rgba8(&col))
                .unwrap()
                .save(format!("{path}/{frame:03}.png"))
                .map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    // Keep the eye line and perspective identical for each portrait.
    let views = if faces { 4 } else { 1 };
    let mut pixels = image::RgbaImage::new(w * views, h);
    for i in 0..views {
        let offset = if faces {
            position(i as usize)
        } else {
            Vec3::ZERO
        };
        let view = Camera {
            pos: camera.pos + offset,
            target: camera.target + offset,
            ..camera
        };
        let sample = renderer.draw(&gpu, &view, clock, &col, &depth)?;
        if faces {
            assert!(sample.counts[2] > 0);
        } else {
            assert_eq!(sample.counts[2], 4);
        }
        let frame = image::RgbaImage::from_raw(w, h, gpu.read_rgba8(&col)).unwrap();
        image::imageops::replace(&mut pixels, &frame, i64::from(i * w), 0);
    }
    std::fs::create_dir_all("build").map_err(|e| e.to_string())?;
    let resolved = image::imageops::resize(
        &pixels,
        w * views / 2,
        h / 2,
        image::imageops::FilterType::Lanczos3,
    );
    resolved
        .save(if wardrobe {
            "build/human-wardrobe.png"
        } else if styles {
            "build/human-styles.png"
        } else if hair {
            "build/human-hair.png"
        } else if faces {
            "build/human-faces.png"
        } else {
            "build/human-dna.png"
        })
        .map_err(|e| e.to_string())
}
