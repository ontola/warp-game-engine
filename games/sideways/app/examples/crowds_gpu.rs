//! Bounded acceptance fixture for the production roadside crowd path.
//! Run only with an exclusive GPU. --cpu-only never creates a GPU.
//! --impact follows a scripted car crossing through an actual roadside group.
//! Warp Humans use their own colour/depth pass after the ordinary mesh picks.
#![allow(dead_code)]
#[path = "../src/car_look.rs"]
mod car_look;
#[path = "../src/car_model.rs"]
mod car_model;
#[path = "../src/distant_forest.rs"]
mod distant_forest;
#[path = "../src/far_ground_cover.rs"]
mod far_ground_cover;
#[path = "../src/grass_field.rs"]
mod grass_field;
#[path = "../src/grass_voxel_asset.rs"]
mod grass_voxel_asset;
#[path = "../src/ground_cover.rs"]
mod ground_cover;
#[path = "crowds_gpu/impact.rs"]
mod impact;
#[path = "../src/live_ground_cover.rs"]
mod live_ground_cover;
#[path = "../src/plant_population.rs"]
mod plant_population;
#[path = "../src/plant_species.rs"]
mod plant_species;
#[path = "../src/procedural_rocks.rs"]
mod procedural_rocks;
#[path = "../src/roadside_crowds.rs"]
mod roadside_crowds;
#[path = "../src/roadside_hits.rs"]
mod roadside_hits;
#[path = "../src/tree_assets.rs"]
mod tree_assets;
#[path = "../src/visuals.rs"]
mod visuals;
#[path = "../src/voxel_tree_patch.rs"]
mod voxel_tree_patch;

use glam::{Mat4, Vec3};
use render::{
    Camera, Gpu, Lighting, Renderer, ViewRect, crowd::Seat, scene::Scene, upscale::UpscaleMode,
};
use serde_json::{Value, json};
use sideways::stage::{CHUNK, Stage};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const LAST_FRAME: u32 = 15;

#[derive(Clone)]
struct Case {
    name: &'static str,
    camera: Camera,
    actors: Vec<usize>,
}

fn stage() -> Stage {
    Stage::generate(&mut gdcompat::Pcg::new(1), 1600.0)
}
fn cases(stage: &Stage, seats: &[Seat]) -> Result<Vec<Case>, String> {
    // Treat opposite verges separately, especially at both gates.
    let mut groups = Vec::new();
    for sign in [-1., 1.] {
        let mut along: Vec<_> = seats
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                let p = a.pos;
                let located = stage.locate(gdcompat::math::v3(p.x, p.y, p.z), -1);
                (located.offset * sign > 0.).then_some((located.along, i))
            })
            .collect();
        along.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut previous = f64::NEG_INFINITY;
        for (at, i) in along {
            if at - previous > 40.0 {
                groups.push(Vec::new());
            }
            groups.last_mut().unwrap().push(i);
            previous = at;
        }
    }
    let close = groups
        .iter()
        .find(|g| g.len() >= 6)
        .ok_or("no supported close group")?;
    let large = groups
        .iter()
        .max_by_key(|g| g.len())
        .ok_or("no crowd groups")?;
    let setup = |name, group: &Vec<usize>, distance: f32, elevation: f32| {
        let center = group.iter().map(|i| seats[*i].pos).sum::<Vec3>() / group.len() as f32;
        let facing = group
            .iter()
            .map(|i| Vec3::new(seats[*i].yaw.sin(), 0., seats[*i].yaw.cos()))
            .sum::<Vec3>()
            .normalize();
        let target = center + Vec3::Y * 1.0;
        let mut pos = target + facing * distance + Vec3::Y * elevation;
        let mut lift = 0.0f32;
        // The opposing verge can rise above a nominal medium-distance camera.
        // Keep the sampled sightline above the same authoritative landscape;
        // never solve a blocked crowd image by moving spectators off support.
        for step in 0..=18 {
            let t = step as f32 / 20.0;
            let p = pos.lerp(target, t);
            let ground = stage.height(p.x as f64, p.z as f64) as f32;
            lift = lift.max((ground + 0.35 + 0.65 * (1.0 - t) - p.y) / (1.0 - t));
        }
        pos.y += lift;
        Case {
            name,
            camera: Camera {
                pos,
                target,
                fov_y: 58.0f32.to_radians(),
                near: 0.1,
            },
            actors: group.clone(),
        }
    };
    Ok(vec![
        setup("close", close, 8.0, 1.0),
        setup("medium", close, 24.0, 5.0),
        setup("large", large, 27.0, 8.0),
    ])
}

fn cpu_scene(stage: &Stage) -> (Scene, roadside_crowds::Audience) {
    let mut cells = BTreeSet::new();
    for along in (0..1600).step_by(20) {
        let p = stage.point_at(along as f64);
        let cell = (
            (p.x / CHUNK as f32).floor() as i32,
            (p.z / CHUNK as f32).floor() as i32,
        );
        for dx in -1..=1 {
            for dz in -1..=1 {
                cells.insert((cell.0 + dx, cell.1 + dz));
            }
        }
    }
    let chunks: Vec<_> = cells
        .into_iter()
        .map(|c| sideways::builder::terrain_chunk(stage, c))
        .collect();
    let mut scene = Scene::default();
    scene.add_mesh(&render::cluster::ClusterMesh::default());
    let audience = roadside_crowds::Audience::new(
        &mut scene,
        stage,
        &roadside_crowds::Ground::new(&chunks, &[], &[]),
    );
    (scene, audience)
}

fn case_json(c: &Case) -> Value {
    json!({"name":c.name,"actors":c.actors.len(),"camera":{"position":c.camera.pos.to_array(),
    "target":c.camera.target.to_array(),"fov_y":c.camera.fov_y,"near":c.camera.near}})
}

// Count pixels changing near a projected spectator during a fixed-camera
// clip with wind disabled. Ordinary mesh picks do not include Warp Humans.
fn changed_pixels(case: &Case, seats: &[Seat], first: &[u8], last: &[u8]) -> usize {
    let cam = &case.camera;
    let vp = Mat4::perspective_rh(cam.fov_y, WIDTH as f32 / HEIGHT as f32, cam.near, 2000.0)
        * Mat4::look_at_rh(cam.pos, cam.target, Vec3::Y);
    let mut mask = vec![false; (WIDTH * HEIGHT) as usize];
    for &i in &case.actors {
        let p = seats[i].pos + Vec3::Y * seats[i].scale * 0.65;
        let q = vp * p.extend(1.0);
        if q.w <= 0.0 {
            continue;
        }
        let h = HEIGHT as f32 * seats[i].scale / (2. * q.w * (cam.fov_y * 0.5).tan());
        let q = q.truncate() / q.w;
        let x = (q.x * 0.5 + 0.5) * WIDTH as f32;
        let y = (0.5 - q.y * 0.5) * HEIGHT as f32;
        for row in (y - 0.65 * h).max(0.) as usize..(y + 0.65 * h).min(HEIGHT as f32) as usize {
            for col in (x - 0.34 * h).max(0.) as usize..(x + 0.34 * h).min(WIDTH as f32) as usize {
                mask[row * WIDTH as usize + col] = true;
            }
        }
    }
    first
        .chunks_exact(4)
        .zip(last.chunks_exact(4))
        .zip(mask)
        .filter(|((a, b), marked)| *marked && (0..3).any(|k| a[k].abs_diff(b[k]) > 16))
        .count()
}

fn shot(
    gpu: &Gpu,
    renderer: &Renderer,
    light: &Lighting,
    c: &Case,
    mode: UpscaleMode,
    path: &Path,
) -> Result<(Value, Vec<u8>), String> {
    let view = [ViewRect {
        cam: c.camera.clone(),
        x: 0,
        y: 0,
        w: WIDTH,
        h: HEIGHT,
    }];
    let (pixels, stats) = renderer.try_render_views(gpu, &view, light, WIDTH, HEIGHT, &[])?;
    render::write_png(path, WIDTH, HEIGHT, &pixels)?;
    if stats.upscale.mode != mode || stats.upscale.views.len() != 1 {
        return Err("requested upscaler was not evaluated".into());
    }
    Ok((
        json!({"image":path,"case":c.name,"mode":mode.as_str(),"time_seconds":light.time,"gpu_pass_ms":stats.gpu_ms,
        "size":[WIDTH,HEIGHT],"input_size":stats.upscale.views[0].input,"output_size":stats.upscale.views[0].output,
        "triangles":stats.triangles,"shadow_triangles":stats.shadow_triangles}),
        pixels,
    ))
}

fn run(out: &Path, cpu_only: bool, four_views: bool, native_only: bool) -> Result<(), String> {
    if out.exists() {
        return Err("output directory must be fresh".into());
    }
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let stage = stage();
    if cpu_only {
        let (scene, audience) = cpu_scene(&stage);
        let c = cases(&stage, audience.seats())?;
        let report = json!({"scope":"CPU only; no GPU created","crowds":roadside_crowds::metadata(&scene),"cases":c.iter().map(case_json).collect::<Vec<_>>()});
        std::fs::write(
            out.join("cpu.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .map_err(|e| e.to_string())?;
        println!("{report}");
        return Ok(());
    }
    let looks = car_look::Looks::load(None, vec![])?;
    let mut built = visuals::build_live(&stage, &[], &[], &looks)?;
    for line in &built.log {
        println!("{line}");
    }
    let cases = cases(&stage, built.audience.seats())?;
    built.update_ground_cover(&cases.iter().map(|c| c.camera.pos).collect::<Vec<_>>());
    let gpu = Gpu::new()?;
    let mut light = Lighting {
        taa: 0.0,
        ..Default::default()
    };
    let renderer = Renderer::new(&gpu, &built.scene, &light);
    built.audience.prepare(&built.scene, &gpu, &renderer)?;
    let pose = |time| {
        built
            .audience
            .animate(&gpu, &renderer, time, [cases[0].camera.target])
    };
    renderer.set_frame_time_ms(1000.0 / 60.0);
    // Freeze vegetation so the actor-only sequence really isolates actors.
    renderer.set_wind(
        &gpu,
        &render::wind::WindState {
            strength: 0.0,
            ..Default::default()
        },
    )?;
    let mut images = Vec::new();
    let mut split = Vec::new();
    let mut passed = true;
    for mode in [UpscaleMode::Native, UpscaleMode::DlssQuality] {
        if native_only && mode != UpscaleMode::Native {
            continue;
        }
        renderer.set_upscale(&gpu, mode)?;
        for c in &cases {
            renderer.reset_history();
            light.time = 0.;
            pose(0.)?;
            let mut first = Vec::new();
            let views = [ViewRect {
                cam: c.camera.clone(),
                x: 0,
                y: 0,
                w: WIDTH,
                h: HEIGHT,
            }];
            for _ in 0..8 {
                renderer.try_render_texture(&gpu, &views, &light, WIDTH, HEIGHT)?;
            }
            gpu.wait();
            for frame in 0..=LAST_FRAME {
                light.time = frame as f32 / 60.0;
                pose(light.time)?;
                if frame == 0 || frame == LAST_FRAME || (c.name == "close" && frame == 8) {
                    let path =
                        out.join(format!("{}-{}-actor-{frame:02}.png", mode.as_str(), c.name));
                    let (mut row, pixels) = shot(&gpu, &renderer, &light, c, mode, &path)?;
                    if frame == 0 {
                        first = pixels;
                    } else {
                        let changed = changed_pixels(c, built.audience.seats(), &first, &pixels);
                        if mode == UpscaleMode::Native && frame == LAST_FRAME {
                            passed &= changed > 100;
                        }
                        row["changed_pixels_in_spectator_regions"] = changed.into();
                    }
                    images.push(row);
                } else {
                    renderer.try_render_texture(&gpu, &views, &light, WIDTH, HEIGHT)?;
                }
            }
        }
        // Hold actor poses and translate only the close camera. History stays
        // live across the 16 frames, exercising rigid screen motion in DLSS.
        let start = &cases[0];
        renderer.reset_history();
        light.time = 0.25;
        pose(light.time)?;
        let side = (start.camera.target - start.camera.pos)
            .cross(Vec3::Y)
            .normalize();
        for frame in 0..=LAST_FRAME {
            let mut c = start.clone();
            let shift = side * (frame as f32 / LAST_FRAME as f32 * 0.55);
            c.camera.pos += shift;
            c.camera.target += shift;
            if frame == 0 || frame == 8 || frame == LAST_FRAME {
                let (row, _) = shot(
                    &gpu,
                    &renderer,
                    &light,
                    &c,
                    mode,
                    &out.join(format!("{}-close-camera-{frame:02}.png", mode.as_str())),
                )?;
                images.push(row);
            } else {
                renderer.try_render_texture(
                    &gpu,
                    &[ViewRect {
                        cam: c.camera,
                        x: 0,
                        y: 0,
                        w: WIDTH,
                        h: HEIGHT,
                    }],
                    &light,
                    WIDTH,
                    HEIGHT,
                )?;
            }
        }
        if four_views {
            renderer.reset_history();
            light.time = 0.25;
            pose(light.time)?;
            let views: Vec<_> = [0, 1, 2, 0]
                .into_iter()
                .enumerate()
                .map(|(i, c)| ViewRect {
                    cam: cases[c].camera.clone(),
                    x: (i as u32 % 2) * WIDTH,
                    y: (i as u32 / 2) * HEIGHT,
                    w: WIDTH,
                    h: HEIGHT,
                })
                .collect();
            for _ in 0..4 {
                renderer.try_render_texture(&gpu, &views, &light, WIDTH * 2, HEIGHT * 2)?;
            }
            gpu.wait();
            let (pixels, stats) =
                renderer.try_render_views(&gpu, &views, &light, WIDTH * 2, HEIGHT * 2, &[])?;
            let path = out.join(format!("{}-four-views.png", mode.as_str()));
            render::write_png(&path, WIDTH * 2, HEIGHT * 2, &pixels)?;
            passed &= stats.upscale.views.len() == 4;
            split.push(json!({"image":path,"mode":mode.as_str(),"size":[WIDTH*2,HEIGHT*2],"views":stats.upscale.views.iter().map(|v|json!({"input":v.input,"output":v.output})).collect::<Vec<_>>(),
                "shared_world_actors":built.audience.seats().len(),"gpu_pass_ms":stats.gpu_ms}));
        }
    }
    let report = json!({"schema":2,"numeric_checks_passed":passed,"visual_review":"pending human/model image inspection",
        "adapter":gpu.info.name,"crowds":roadside_crowds::metadata(&built.scene),"stage":{"seed":1,"length_m":1600,
            "noise_seed":stage.noise_seed,"detail_seed":stage.detail_seed},"cases":cases.iter().map(case_json).collect::<Vec<_>>(),
        "images":images,"four_views":split,"limitations":["no cars or HUD in fixture",
            "16-frame sequences are short diagnostic evidence, not a route benchmark","changes in projected regions include any overlapping geometry",
            "held-camera pass timings include the whole scene; no paired crowd-off cost measurement","4K/four-player/120FPS is not established"]});
    std::fs::write(
        out.join("report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    println!("crowd GPU report: {}", out.join("report.json").display());
    if !passed {
        return Err("crowd GPU motion check failed; inspect report and images".into());
    }
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = (|| {
        let out = args
            .first()
            .ok_or("usage: crowds_gpu FRESH_DIR [--cpu-only] [--four-views] [--native-only] [--impact]")?;
        if args.iter().skip(1).any(|a| a == "--impact") {
            if args.iter().skip(1).any(|a| a != "--impact" && a != "--native-only" && a != "--cpu-only") {
                return Err("impact fixture takes one native view".into());
            }
            return impact::run(Path::new(out), args.iter().any(|a| a == "--cpu-only"));
        }
        if args
            .iter()
            .skip(1)
            .any(|a| a != "--cpu-only" && a != "--four-views" && a != "--native-only")
        {
            return Err("unknown crowds fixture argument".into());
        }
        run(
            &PathBuf::from(out),
            args.iter().any(|a| a == "--cpu-only"),
            args.iter().any(|a| a == "--four-views"),
            args.iter().any(|a| a == "--native-only"),
        )
    })();
    if let Err(error) = result {
        eprintln!("crowd fixture: {error}");
        std::process::exit(1);
    }
}
