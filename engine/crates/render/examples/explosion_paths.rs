//! The same blast through each game's explosion path, for side-by-side review.
//! explosion_paths OUT [--radius R] [--dusk]
//! Writes OUT/<path>-<ms>.png for the Warp Theft Auto (Luau `fx.explosion`)
//! and Growing Guns paths, with and without GPU particles.
use glam::{Affine3A, Quat, Vec3};
use render::fx::{Effects, ExplosionBudget};
use render::gpu_particles::GpuParticles;
use render::{Camera, Gpu, Lighting, Renderer, Scene, ViewRect};

const TINT: Vec3 = Vec3::new(1.0, 0.70, 0.20);

#[derive(Clone, Copy, PartialEq)]
enum Path { Wta, Gg, GgParticles, Shared, SharedParticles }

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::Path::new(args.get(1).ok_or("explosion_paths OUT [--radius R] [--dusk] [--paths wta,gg,ggp,shared,sharedp] [--times 0.05,0.2] [--no-baked]")?);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    let radius: f32 = value("--radius").and_then(|v| v.parse().ok()).unwrap_or(5.5);
    let dusk = args.iter().any(|a| a == "--dusk");
    let baked = !args.iter().any(|a| a == "--no-baked");
    let times: Vec<f32> = value("--times").map_or("0.05,0.2,0.5,1,2".into(), |v| v.clone()).split(',').filter_map(|t| t.parse().ok()).collect();
    let paths: Vec<Path> = value("--paths").map_or("wta,gg,ggp".into(), |v| v.clone()).split(',').filter_map(|p| match p {
        "wta" => Some(Path::Wta), "gg" => Some(Path::Gg), "ggp" => Some(Path::GgParticles), "shared" => Some(Path::Shared), "sharedp" => Some(Path::SharedParticles), _ => None }).collect();
    let gpu = Gpu::new()?;
    let mut scene = Scene::default();
    scene.sky = Some((16, 8, vec![if dusk { [0.05, 0.07, 0.12, 1.0] } else { [0.45, 0.55, 0.7, 1.0] }; 128]));
    let ground = scene.add_material(render::scene::Material { tint: [0.32, 0.31, 0.29], layer: -1, roughness: 0.95, flags: 0, scale: 1.0, metal: 0.0 });
    let wall = scene.add_material(render::scene::Material { tint: [0.55, 0.42, 0.33], layer: -1, roughness: 0.9, flags: 0, scale: 1.0, metal: 0.0 });
    let floor_mesh = scene.add_mesh(&render::primitives::cube(ground).mesh());
    let wall_mesh = scene.add_mesh(&render::primitives::cube(wall).mesh());
    let block = |s: &mut Scene, m: usize, size: Vec3, at: Vec3| s.add_instance(m, Affine3A::from_scale_rotation_translation(size, Quat::IDENTITY, at));
    block(&mut scene, floor_mesh, Vec3::new(80.0, 0.2, 80.0), Vec3::new(0.0, -0.1, 0.0));
    // A street front behind the blast and a parked box beside it.
    block(&mut scene, wall_mesh, Vec3::new(40.0, 14.0, 2.0), Vec3::new(0.0, 7.0, -12.0));
    block(&mut scene, wall_mesh, Vec3::new(2.0, 1.5, 4.5), Vec3::new(-7.0, 0.75, -2.0));
    let light = if dusk { Lighting { ev100: 6.0, sun_lux: 300.0, sky_lux: 60.0, ..Default::default() } }
        else { Lighting { ev100: 13.3, sun_lux: 60000.0, sky_lux: 9000.0, ..Default::default() } };
    let renderer = Renderer::new(&gpu, &scene, &light);
    let (w, h) = (640u32, 400u32);
    let cam = Camera { pos: Vec3::new(4.0, 4.0, 22.0), target: Vec3::new(0.0, 3.0, -2.0), fov_y: 0.95, near: 0.05 };
    let pos = Vec3::new(0.0, 0.6, 0.0);
    for path in paths {
        let name = match path { Path::Wta => "wta", Path::Gg => "gg", Path::GgParticles => "gg-particles", Path::Shared => "shared", Path::SharedParticles => "shared-particles" };
        let budget = if path == Path::Wta { ExplosionBudget::LOW } else { ExplosionBudget::FULL };
        let mut fx = Effects::with_explosion_budget(budget);
        fx.set_baked_smoke(baked && renderer.supports_baked_explosion_smoke(&gpu));
        let mut sparks = GpuParticles::forced(65_536, matches!(path, Path::GgParticles | Path::SharedParticles));
        if sparks.enabled() {
            sparks.set_floor(0.0);
        }
        match path {
            Path::Wta => fx.explosion_with_light_range(0.0, pos, radius, TINT, Some((radius * 2.4).max(1.0))),
            Path::Shared | Path::SharedParticles => render::blast::explode(&mut fx, Some(&mut sparks), 0.0, &render::blast::Blast::new(pos, radius, TINT), &|_: Vec3, _: f32| Some(0.0f32)),
            _ => {
                fx.explosion(0.0, pos, radius, TINT);
                render::blast::ground_dust(&mut fx, 0.0, pos, radius, &|_: Vec3, _: f32| Some(0.0f32));
                if path == Path::GgParticles { render::blast::particles(&mut sparks, 0.0, pos, radius, TINT); }
            }
        }
        // Step the effects like a game at 30 Hz so GPU particles simulate.
        let mut t = 0.0f32;
        for &shot in &times {
            while t < shot {
                t = (t + 1.0 / 30.0).min(shot);
                fx.advance(t);
                fx.flush(&gpu, &renderer, t)?;
                sparks.flush(&gpu, &renderer, t)?;
                renderer.set_local_lights(&fx.lights(t))?;
                renderer.try_render_views(&gpu, &[ViewRect { cam, x: 0, y: 0, w, h }], &light, w, h, &[])?;
            }
            let (rgba, ..) = renderer.try_render_views(&gpu, &[ViewRect { cam, x: 0, y: 0, w, h }], &light, w, h, &[])?;
            render::write_png(&out.join(format!("{name}-{:04}.png", (shot * 1000.0) as u32)), w, h, &rgba)?;
        }
        println!("{name}: {} puffs at {t:.2} s, {:?}", fx.len(), fx.explosion_stats());
        fx.clear(); fx.flush(&gpu, &renderer, 100.0)?;
        sparks.clear(); sparks.flush(&gpu, &renderer, 100.0)?;
    }
    Ok(())
}
