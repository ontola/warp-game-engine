//! A crowd that walks is as dark from afar as from nearby. All of it is about
//! as far away, so shadows that come with size come all at once when a camera
//! zooms in.
use crate::crowd::{Crowd, Seat};
use crate::scene::Material;
use crate::{Camera, Gpu, Lighting, Renderer, Scene, ViewRect};
use glam::{Affine3A, Vec2, Vec3};
use kern::walk::Walk;

const PEOPLE: usize = 3000;

/// Mean light, 0 to 1, of a square with `people` on it, 400 m away on ground
/// drawn `high` metres too high, in a picture `size` pixels wide.
fn mean(gpu: &Gpu, people: usize, high: f32, size: u32) -> f32 {
    let mut scene = Scene::default();
    let paving = scene.add_material(Material { tint: [0.42, 0.40, 0.37], layer: -1, roughness: 0.95, flags: 0, scale: 1.0, metal: 0.0 });
    let slab = scene.add_mesh(&crate::primitives::cube(paving).mesh());
    scene.add_instance(slab, Affine3A::from_scale_rotation_translation(Vec3::new(400.0, 1.0, 400.0), Default::default(), Vec3::Y * (high - 0.5)));
    let mut crowd = Crowd::reserve(&mut scene, PEOPLE);
    let seats: Vec<Seat> = (0..PEOPLE).map(|i| Seat { pos: Vec3::ZERO, yaw: 0.0, scale: 1.75, width: 1.0, phase: i as f32 * 0.618 % 1.0, tempo: 0.5, hop: 0.0, body: slab, arms: slab }).collect();
    crowd.set_seats(&scene, &seats, Vec2::ZERO);
    crowd.set_humans(7, &seats);
    let light = Lighting { ev100: 14.0, sun_dir: Vec3::new(0.45, 0.62, 0.35).normalize(), ..Default::default() };
    let renderer = Renderer::new(gpu, &scene, &light);
    for i in 0..PEOPLE {
        // Evenly over a square of 60 m, or far out of the picture.
        let at = Vec3::new((i as f32 * 0.754_877_7) % 1.0 - 0.5, 0.0, (i as f32 * 0.569_840_3) % 1.0 - 0.5) * 60.0;
        let away = if i < people { Vec3::ZERO } else { Vec3::X * 5000.0 };
        crowd.set_walk(i, &Walk { middle: at + away, yaw: 0.0, half: Vec2::splat(0.25), along: 0.0, since: 0.0, walk: 0.0, run: 0.0, runs: 0.0, facing: i as f32, down: false, part: kern::walk::Part::Bystander });
    }
    crowd.flush(gpu, &renderer, 1.0).unwrap();
    let cam = Camera { pos: Vec3::new(0.0, 200.0, 346.0), target: Vec3::ZERO, fov_y: 0.05, near: 0.5 };
    let view = ViewRect { cam, x: 0, y: 0, w: size, h: size };
    let mut picture = Vec::new();
    for _ in 0..3 { picture = renderer.try_render_views(gpu, &[view], &light, size, size, &[]).unwrap().0; }
    picture.chunks_exact(4).map(|p| (f32::from(p[1]) / 255.0).powf(2.2)).sum::<f32>() / (size * size) as f32
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_crowd_is_as_dark_from_afar_as_from_nearby() {
    let gpu = Gpu::new().unwrap();
    // 28 pixels a person, and under 2: there the ground may be a pixel too high.
    let (empty, near, far) = (mean(&gpu, 0, 0.0, 320), mean(&gpu, PEOPLE, 0.0, 320), mean(&gpu, PEOPLE, 0.6, 20));
    println!("empty {empty:.4}, near {near:.4}, far {far:.4}");
    assert!(near < 0.8 * empty, "the crowd darkens the square: {near} of {empty}");
    assert!((far / near - 1.0).abs() < 0.12, "from afar {far}, from nearby {near}");
}
