//! People walking, running, standing and lying down, by day and in a thermal
//! view: `walkers OUT [PEOPLE]` writes one picture for each view.
use glam::{Affine3A, Vec2, Vec3};
use kern::walk::Walk;
use render::crowd::{Crowd, Seat};
use render::scene::Material;
use render::{Camera, Gpu, Lighting, Renderer, Scene, ViewLook, ViewRect};

const SIZE: (u32, u32) = (1280, 720);

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::PathBuf::from(args.get(1).ok_or("walkers OUT [PEOPLE]")?);
    let people: usize = args.get(2).map_or(Ok(600), |n| n.parse()).map_err(|_| "PEOPLE is a number")?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let gpu = Gpu::new()?;
    let mut scene = Scene::default();
    let paving = scene.add_material(Material { tint: [0.42, 0.40, 0.37], layer: -1, roughness: 0.95, flags: 0, scale: 1.0, metal: 0.0 });
    let slab = scene.add_mesh(&render::primitives::cube(paving).mesh());
    scene.add_instance(slab, Affine3A::from_scale_rotation_translation(Vec3::new(400.0, 1.0, 400.0), Default::default(), Vec3::Y * -0.5));
    let mut crowd = Crowd::reserve(&mut scene, people);
    let dice = |i: usize, k: u32| { let mut v = (i as u32).wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b); v = (v ^ v >> 15).wrapping_mul(0x2c1b_3c6d); (v ^ v >> 13) as f32 / u32::MAX as f32 };
    let seats: Vec<Seat> = (0..people).map(|i| Seat { pos: Vec3::ZERO, yaw: 0.0, scale: 1.58 + 0.3 * dice(i, 1), width: 1.0, phase: dice(i, 2), tempo: dice(i, 3), hop: 0.0, body: slab, arms: slab }).collect();
    crowd.set_seats(&scene, &seats, Vec2::ZERO);
    crowd.set_humans(7, &seats);
    let light = Lighting { ev100: 14.0, sun_dir: Vec3::new(0.45, 0.62, 0.35).normalize(), ..Default::default() };
    let renderer = Renderer::new(&gpu, &scene, &light);
    // A street scene round the middle: rings of people, some of them startled.
    let now = 40.0;
    let ring = |i: usize| 3.0 + 0.9 * (people as f32).sqrt() * dice(i, 4);
    let mut walks: Vec<Walk> = (0..people).map(|i| {
        let half = Vec2::splat((ring(i) * 4.0).round() / 4.0);
        let still = i % 7 == 0;
        Walk { middle: Vec3::ZERO, yaw: 0.3, half, along: dice(i, 5) * half.x * 8.0, since: 0.0, walk: if still { 0.0 } else { (1.1 + 0.5 * dice(i, 6)) * if i % 2 == 0 { 1.0 } else { -1.0 } },
            run: 0.0, runs: 0.0, facing: if still { dice(i, 7) * 6.0 } else { 0.0 }, down: false, part: Default::default() }
    }).collect();
    for (i, w) in walks.iter_mut().enumerate() {
        if i % 3 == 0 { w.flee(Vec3::new(4.0, 0.0, 4.0), 4.6, 5.0, now - 2.0); }
        if i % 17 == 1 { w.fall(now - 1.5); }
        crowd.set_walk(i, w);
    }
    crowd.flush(&gpu, &renderer, now)?;
    renderer.preload_crowd_detail(&gpu, 90)?;
    let views = [("street", Vec3::new(1.5, 1.7, 13.0), Vec3::new(0.0, 0.9, 0.0), 0.8, false), ("step", Vec3::new(-6.0, 1.3, 7.5), Vec3::new(-1.0, 0.9, 3.0), 0.5, false),
        ("above", Vec3::new(25.0, 45.0, 40.0), Vec3::ZERO, 0.6, false), ("thermal", Vec3::new(25.0, 45.0, 40.0), Vec3::ZERO, 0.4, true)];
    for (name, pos, target, fov_y, thermal) in views {
        for (n, later) in if name == "step" { vec![(0, 0.0), (1, 0.18), (2, 0.36)] } else { vec![(0, 0.0)] } {
            crowd.flush(&gpu, &renderer, now + later)?;
            let light = Lighting { view_looks: vec![if thermal { ViewLook { saturation: 0.0, thermal: true, ..Default::default() } } else { ViewLook::default() }], ..light.clone() };
            let view = ViewRect { cam: Camera { pos, target, fov_y, near: 0.05 }, x: 0, y: 0, w: SIZE.0, h: SIZE.1 };
            let mut picture = Vec::new();
            // The sky and the sun's maps settle.
            for _ in 0..3 { picture = renderer.try_render_views(&gpu, &[view], &light, SIZE.0, SIZE.1, &[])?.0; }
            render::write_png(&out.join(format!("{name}{n}.png")), SIZE.0, SIZE.1, &picture)?;
        }
    }
    Ok(())
}
