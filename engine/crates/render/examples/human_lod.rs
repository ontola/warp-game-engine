//! Headless LOD regression check. All positions are specified in projected pixels.
use glam::Vec3;
use render::{
    Camera, Gpu,
    humans::{Constraints, Far, HairStyle, Instance, ReviewRenderer},
};
use wgpu::{TextureFormat, TextureUsages};

fn main() -> Result<(), String> {
    let gpu = Gpu::new()?;
    let (w, h) = (960, 540);
    let tex = |format| {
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
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let col = tex(TextureFormat::Rgba8Unorm);
    let depth = tex(TextureFormat::Depth32Float);
    let focal = h as f32;
    let cam = Camera {
        pos: Vec3::ZERO,
        target: Vec3::NEG_Z,
        near: 0.04,
        fov_y: 2. * 0.5f32.atan(),
    };
    let person = |seed, pixels: f32, x: f32, y: f32| {
        let z = 1.75 * focal / pixels;
        let pos = Vec3::new(x * z / focal, y * z / focal - 1.645, -z);
        Instance::person(
            seed,
            pos,
            0.,
            &Constraints {
                height_m: Some(1.75),
                ..Default::default()
            },
        )
    };
    let renderer_for = |people: &[Instance]| -> Result<ReviewRenderer, String> {
        let mut renderer = ReviewRenderer::new(&gpu, people, Far::Impostor)?;
        let start = std::time::Instant::now();
        while !renderer.detail_ready {
            renderer.load_detail(&gpu);
            if start.elapsed().as_secs() > 30 {
                return Err("Detail timeout".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Ok(renderer)
    };
    if std::env::args().any(|a| a == "--bench") {
        println!("960x540 native, one view, 5 warmup and 15 timestamp samples");
        for (label, cols, rows, px) in [
            ("far", 32, 12, 25.),
            ("medium", 12, 4, 96.),
            ("near", 4, 1, 235.),
            ("mixed", 4, 1, 610.),
        ] {
            let people: Vec<_> = (0..cols * rows)
                .map(|i| {
                    let x = ((i % cols) as f32 + 0.5) * 930. / cols as f32 - 465.;
                    let y = ((i / cols) as f32 + 0.5) * 480. / rows as f32 - 200.;
                    let height = if i == 0 && label == "mixed" {
                        1350.
                    } else {
                        px
                    };
                    let actor = person(i as u64 + 1, height, x, y);
                    if i == 0 {
                        actor.with_hair(HairStyle::Afro)
                    } else {
                        actor
                    }
                })
                .collect();
            let renderer = renderer_for(&people)?;
            let mut timings = Vec::new();
            for frame in 0..20 {
                let s = renderer.draw(&gpu, &cam, frame as f32 / 60., &col, &depth)?;
                if frame >= 5 {
                    timings.push(s.gpu_ms.ok_or("Adapter lacks timestamp queries")?);
                }
                if frame == 19 {
                    timings.sort_by(f64::total_cmp);
                    println!(
                        "{label} bodies {:?}, heads {:?}, median {:.2} ms, p90 {:.2} ms",
                        s.counts, s.hair_heads, timings[7], timings[13]
                    );
                }
            }
        }
        return Ok(());
    }
    // Same body and lens centre on both sides of the body LOD gates.
    // Nearest-neighbour enlargement keeps single-pixel gaps visible.
    let mut bodies = image::RgbaImage::new(720, 680);
    for (row, yaw) in [0., std::f32::consts::FRAC_PI_2].into_iter().enumerate() {
        let actor = Instance::person(
            53,
            Vec3::new(0., -0.875, -6.),
            yaw,
            &Constraints {
                height_m: Some(1.75),
                shirt: None,
            },
        );
        let mut model = renderer_for(&[actor])?;
        model.neutral_pose = true;
        for (col_idx, px) in [30u32, 34, 150, 186].into_iter().enumerate() {
            let view = Camera {
                fov_y: 2. * (0.5 * focal * 1.75 / (6. * px as f32)).atan(),
                ..cam
            };
            let sample = model.draw(&gpu, &view, 0., &col, &depth)?;
            assert_eq!(
                sample.counts,
                [[1, 0, 0], [0, 1, 0], [0, 1, 0], [0, 0, 1]][col_idx]
            );
            let frame = image::RgbaImage::from_raw(w, h, gpu.read_rgba8(&col)).unwrap();
            let half = (px * 17 + 16) / 32;
            let width = (px * 9 + 16) / 32;
            let crop =
                image::imageops::crop_imm(&frame, w / 2 - width, h / 2 - half, 2 * width, 2 * half);
            let enlarged = image::imageops::resize(
                &crop.to_image(),
                180,
                340,
                image::imageops::FilterType::Nearest,
            );
            image::imageops::replace(
                &mut bodies,
                &enlarged,
                col_idx as i64 * 180,
                row as i64 * 340,
            );
        }
    }
    std::fs::create_dir_all("build").map_err(|e| e.to_string())?;
    bodies
        .save("build/human-body-lod.png")
        .map_err(|e| e.to_string())?;
    // Vary focal length with one head centred in the view. Check both sides
    // of every gate and the return to a lower tier after a close-up.
    let single = renderer_for(&[person(53, 540., 0., 0.).with_hair(HairStyle::Afro)])?;
    for (body, counts, heads) in [
        (31., [1, 0, 0], [0, 0]),
        (33., [0, 1, 0], [0, 0]),
        (169., [0, 1, 0], [0, 0]),
        (171., [0, 0, 1], [0, 0]),
        (41. * 1.75 / 0.22, [0, 0, 1], [0, 0]),
        (43. * 1.75 / 0.22, [0, 0, 1], [1, 0]),
        (115. * 1.75 / 0.22, [0, 0, 1], [1, 0]),
        (117. * 1.75 / 0.22, [0, 0, 1], [0, 1]),
        (33., [0, 1, 0], [0, 0]),
    ] {
        let view = Camera {
            fov_y: 2. * (0.5 * focal / body).atan(),
            ..cam
        };
        let s = single.draw(&gpu, &view, 0., &col, &depth)?;
        assert_eq!((s.counts, s.hair_heads), (counts, heads), "height {body}");
    }
    // At half resolution a 150–260 px spectator uses just 75–130 render
    // pixels. Preloaded crowds must show faces on the first frame without
    // promoting distant bodies or changing the independent strand budget.
    let mut close = ReviewRenderer::new(
        &gpu,
        &[person(53, 540., 0., 0.).with_hair(HairStyle::Afro)],
        Far::Impostor,
    )?;
    close.preload_detail(&gpu, 56);
    assert!(close.detail_ready && close.appearance_bytes > 4);
    for (body, counts) in [
        (75., [0, 0, 1]),
        (130., [0, 0, 1]),
        (55., [0, 1, 0]),
        (57., [0, 0, 1]),
        (31., [1, 0, 0]),
    ] {
        let view = Camera {
            fov_y: 2. * (0.5 * focal / body).atan(),
            ..cam
        };
        let s = close.draw(&gpu, &view, 0., &col, &depth)?;
        assert_eq!((s.counts, s.hair_heads), (counts, [0, 0]), "height {body}");
    }
    let classic = renderer_for(&[person(1, 540., 0., 0.).street_body(0)])?;
    for (pixels, expected) in [(69., [0, 0]), (71., [1, 0]), (117., [1, 0])] {
        let view = Camera {
            fov_y: 2. * (0.5 * focal * 0.22 / (pixels * 1.75)).atan(),
            ..cam
        };
        assert_eq!(
            classic.draw(&gpu, &view, 0., &col, &depth)?.hair_heads,
            expected
        );
    }
    let mut strip = image::RgbaImage::new(w, 3 * 300);
    for (row, style) in [HairStyle::Afro, HairStyle::Locs, HairStyle::Straight]
        .into_iter()
        .enumerate()
    {
        let mut cast = Vec::new();
        for (col, pixels) in [19., 25., 41., 48., 65., 115., 117.]
            .into_iter()
            .enumerate()
        {
            cast.push(
                person(
                    53,
                    pixels * 1.75 / 0.22,
                    [-440., -366., -278., -177., -54., 121., 354.][col],
                    0.,
                )
                .with_hair(style),
            );
        }
        let mut lineup = renderer_for(&cast)?;
        lineup.neutral_pose = true;
        let sample = lineup.draw(&gpu, &cam, 0., &col, &depth)?;
        assert_eq!(sample.counts, [0, 1, 6]);
        assert_eq!(sample.hair_heads, [3, 1]);
        let picture = image::RgbaImage::from_raw(w, h, gpu.read_rgba8(&col)).unwrap();
        let heads = image::imageops::crop_imm(&picture, 0, 142, w, 300).to_image();
        image::imageops::replace(&mut strip, &heads, 0, row as i64 * 300);
    }
    std::fs::create_dir_all("build").map_err(|e| e.to_string())?;
    strip
        .save("build/human-lod.png")
        .map_err(|e| e.to_string())?;
    println!("LOD boundaries and mixed draws passed");
    Ok(())
}
