//! cargo run --release -p assets --example tree_strips -- OUT_DIR
//! Static, native-resolution GPU timestamps for the same hillside in three
//! representations. Pass sums exclude startup and image readback.
use assets::woodland;
use glam::{Affine3A, Quat, Vec3};
use render::cluster::{ClusterMesh, Part, Vertex};
use render::scene::{GeometryCategory, Material};
use render::tree_impostor::{Mode, bake};
use render::{Camera, Gpu, Lighting, Renderer, Scene, ViewRect, primitives};
use std::io::Write;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const W: u32 = 1280;
const H: u32 = 720;
const WARMUP: usize = 16;
const SAMPLES: usize = 31;

fn forest(mode: Option<Mode>, out: &Path) -> Result<Scene> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/sideways/assets/trees/cards");
    let mut scene = Scene::default();
    let mut ids = Vec::new();
    for species in ["spruce", "pine", "birch", "broadleaf"] {
        let path = dir.join(format!("{species}-a-low.glb"));
        let mut forms = woodland::read(&mut scene, &path)?;
        assert_eq!(forms.len(), woodland::VARIANTS);
        // Keep all crowns in the same projected size range, scaling from the root.
        for form in &mut forms {
            let top = form
                .iter()
                .flat_map(|p| &p.vertices)
                .map(|v| v.pos[1])
                .fold(0., f32::max);
            for v in form.iter_mut().flat_map(|p| &mut p.vertices) {
                v.pos = v.pos.map(|x| x * (10. / top));
            }
        }
        let parts: Vec<Vec<Part<'_>>> = forms
            .iter()
            .map(|form| {
                form.iter()
                    .map(|p| Part {
                        vertices: &p.vertices,
                        indices: &p.indices,
                        material: p.material,
                    })
                    .collect()
            })
            .collect();
        let meshes = match mode {
            None => parts
                .iter()
                .map(|tree| {
                    let centre = Vec3::Y * 5.;
                    let radius = tree
                        .iter()
                        .flat_map(|p| p.vertices)
                        .map(|v| centre.distance(Vec3::from(v.pos)))
                        .fold(0., f32::max);
                    ClusterMesh::build_fixed(tree, [0., 5., 0., radius])
                })
                .collect(),
            Some(m) => {
                bake(&mut scene, &parts, m).ok_or_else(|| format!("failed to bake {species}"))?
            }
        };
        assert_eq!(meshes.len(), forms.len());
        if matches!(mode, Some(Mode::Strips)) && matches!(species, "spruce" | "broadleaf") {
            scene
                .textures
                .last()
                .unwrap()
                .rgba
                .save(out.join(format!("{species}.png")))?;
            let mut uv =
                std::io::BufWriter::new(std::fs::File::create(out.join(format!("{species}.uv")))?);
            for v in meshes.iter().flat_map(|m| &m.vertices) {
                writeln!(uv, "{} {}", v.uv[0], v.uv[1])?;
            }
            uv.flush()?;
        }
        ids.extend(meshes.iter().map(|m| scene.add_mesh(m)));
    }

    scene.sky = Some(primitives::gradient_sky(
        [0.3, 0.45, 0.7],
        [0.75, 0.8, 0.85],
        [0.2; 3],
    ));
    let material = scene.add_material(Material {
        tint: [0.13, 0.16, 0.075],
        layer: -1,
        roughness: 1.,
        flags: 0,
        scale: 1.,
        metal: 0.,
    });
    let ground = |x: f32, d: f32| Vec3::new(x, 0.35 * (d - 300.), -d);
    let vertices =
        [(-250., 150.), (250., 150.), (-250., 400.), (250., 400.)].map(|(x, d)| Vertex {
            pos: ground(x, d).to_array(),
            normal: Vec3::new(0., 1., 0.35).normalize().to_array(),
            uv: [0.; 2],
        });
    let hill = scene.add_mesh(&ClusterMesh::build(&[Part {
        vertices: &vertices,
        indices: &[0, 1, 2, 1, 3, 2],
        material,
    }]));
    scene.add_instance(hill, Affine3A::IDENTITY);

    let mut seed = 1948u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    for d in (202i32..394).step_by(4) {
        let half = d * 44 / 100;
        for x in (-half..=half).step_by(4) {
            let pos = ground(
                x as f32 + 3. * random() - 1.5,
                d as f32 + 3. * random() - 1.5,
            );
            let scale = Vec3::splat(0.9 + 0.2 * random());
            let yaw = Quat::from_rotation_y(std::f32::consts::TAU * random());
            let mesh = ids[(random() * ids.len() as f32) as usize];
            scene.add_classified_instance(
                mesh,
                Affine3A::from_scale_rotation_translation(scale, yaw, pos),
                GeometryCategory::Trees,
            );
        }
    }
    Ok(scene)
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn main() -> Result<()> {
    let out = PathBuf::from(std::env::args_os().nth(1).ok_or("expected OUT_DIR")?);
    std::fs::create_dir_all(&out)?;
    let gpu = Gpu::new()?;
    let light = Lighting::default();
    let view = ViewRect {
        cam: Camera {
            pos: Vec3::new(0., 90., 0.),
            target: Vec3::new(0., -3., -300.),
            fov_y: 30f32.to_radians(),
            near: 0.1,
        },
        x: 0,
        y: 0,
        w: W,
        h: H,
    };
    println!(
        "{} {:?}, {W}x{H} native, one view, {WARMUP} warmups, {SAMPLES} samples (medians, ms)",
        gpu.info.name, gpu.info.backend
    );
    for (name, mode) in [
        ("phone", None),
        ("rectangles", Some(Mode::Rectangles)),
        ("strips", Some(Mode::Strips)),
    ] {
        let scene = forest(mode, &out)?;
        let renderer = Renderer::new(&gpu, &scene, &light);
        let mut raster = Vec::new();
        let mut total = Vec::new();
        for frame in 0..WARMUP + SAMPLES {
            let (texture, stats) =
                renderer.try_render_texture_profiled(&gpu, &[view], &light, W, H)?;
            if frame < WARMUP {
                continue;
            }
            let mut main = 0.;
            let mut sum = 0.;
            for (pass, ms) in stats.gpu_ms {
                if !ms.is_finite() || ms < 0. {
                    return Err(format!("invalid GPU timestamp for {pass}").into());
                }
                if matches!(pass, "raster" | "occluder raster" | "remaining raster") {
                    main += ms;
                }
                sum += ms;
            }
            if main <= 0. {
                return Err("main raster timestamps unavailable".into());
            }
            raster.push(main);
            total.push(sum);
            if frame + 1 == WARMUP + SAMPLES {
                println!(
                    "{name}: {} trees, {} clusters, {} tris, {} submitted vertices, main raster {:.3}, instrumented sum {:.3}",
                    scene.instances.len() - 1,
                    stats.clusters,
                    stats.triangles,
                    stats.submitted_vertices,
                    median(&mut raster),
                    median(&mut total)
                );
                image::save_buffer(
                    out.join(format!("{name}.png")),
                    &gpu.read_rgba8(&texture),
                    W,
                    H,
                    image::ColorType::Rgba8,
                )?;
            }
        }
    }
    Ok(())
}
