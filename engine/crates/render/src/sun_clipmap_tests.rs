//! Scene::sun_clipmap: cached sun levels in a scene of plain instances.
use crate::cluster::{ClusterMesh, Part, Vertex};
use crate::scene::{Material, TWO_SIDED};
use crate::{Camera, Gpu, Lighting, Renderer, Scene, ViewRect};
use glam::{Affine3A, Vec3};

const SIZE: u32 = 128;

fn quad(scene: &mut Scene, positions: [[f32; 3]; 4], normal: Vec3) -> usize {
    let material = scene.add_material(Material { tint: [0.5; 3], layer: -1, roughness: 1.0, flags: TWO_SIDED, scale: 1.0, metal: 0.0 });
    let vertices = positions.map(|pos| Vertex { pos, normal: normal.to_array(), uv: [0.0; 2] });
    scene.add_mesh(&ClusterMesh::build(&[Part { vertices: &vertices, indices: &[0, 1, 2, 0, 2, 3], material }]))
}

/// A wall 600 m off, far past the separate maps' reach, shades the floor; the
/// shadow stays while nothing changes and leaves with the wall.
#[test]
#[ignore = "needs a GPU adapter"]
fn plain_instances_cast_and_clear_kilometre_shadows() {
    let gpu = Gpu::new().expect("GPU");
    let mut scene = Scene { sun_clipmap: true, ..Default::default() };
    scene.sky = Some((4, 2, vec![[0.0, 0.0, 0.0, 1.0]; 8]));
    scene.sky_physical = true;
    let floor = quad(&mut scene, [[-22.0, 0.0, 22.0], [22.0, 0.0, 22.0], [22.0, 0.0, -22.0], [-22.0, 0.0, -22.0]], Vec3::Y);
    scene.add_instance(floor, Affine3A::IDENTITY);
    let wall = quad(&mut scene, [[600.0, 5.0, -40.0], [600.0, 40.0, -40.0], [600.0, 40.0, 40.0], [600.0, 5.0, 40.0]], Vec3::NEG_X);
    scene.add_instance(wall, Affine3A::IDENTITY);
    let low = 2f32.to_radians();
    let light = Lighting {
        sun_dir: Vec3::new(low.cos(), low.sin(), 0.0), sun_lux: 80_000.0, sky_lux: 0.0, ev100: 11.0, gi: 0.0,
        shadow_strength: 1.0, near_shadows: 1.0, contact_occlusion: 0.0, reflection_occlusion: 0.0,
        fog_density: 0.0, fog_culling: false, taa: 0.0, sharpen: 0.0, lod_pixels: 0.0, ..Default::default()
    };
    let renderer = Renderer::new(&gpu, &scene, &light);
    assert!(renderer.sun_clipmap, "the scene did not get the clipmap");
    let cam = Camera { pos: Vec3::new(0.0, 80.0, 180.0), target: Vec3::ZERO, fov_y: 8f32.to_radians(), near: 0.1 };
    // Outer levels take turns, so a change may need eight frames to show.
    let centre = || {
        let mut value = 0;
        for _ in 0..9 {
            let (pixels, _) = renderer.try_render_views(&gpu, &[ViewRect { cam, x: 0, y: 0, w: SIZE, h: SIZE }], &light, SIZE, SIZE, &[]).unwrap();
            value = pixels[((SIZE / 2 * SIZE + SIZE / 2) * 4) as usize];
        }
        value
    };
    let shaded = centre();
    let kept = centre();
    scene.add_instance(wall, Affine3A::from_translation(Vec3::Z * 200.0));
    let away = scene.instances[2];
    renderer.update_instances(&gpu, 1, &[away]).unwrap();
    let lit = centre();
    assert_eq!(shaded, kept, "a cached shadow changed by itself");
    assert!(lit > shaded.saturating_add(20), "shaded {shaded}, lit {lit}");
}

/// The terrain keeps its own tree shadows unless the sun levels cover every
/// drawn tree.
#[test]
fn terrain_shades_drawn_trees_only_past_the_sun_levels() {
    use crate::procedural_terrain as terrain;
    let forest = |end: f32| {
        let mut scene = Scene { sun_clipmap: true, ..Default::default() };
        let ground = scene.add_material(Material { tint: [1.0; 3], layer: -1, roughness: 0.9, flags: crate::scene::TERRAIN | crate::scene::SURFACE, scale: 4.0, metal: 0.0 });
        terrain::far_forest(&mut scene, ground, end, 0.6, &Default::default());
        terrain::pair_camera_forest(&mut scene, ground, false);
        scene
    };
    assert!(super::sun_maps_reach_the_trees(&forest(1200.0), 8));
    assert!(!super::sun_maps_reach_the_trees(&forest(2500.0), 8), "2304 m are covered in full");
    assert!(!super::sun_maps_reach_the_trees(&forest(1200.0), 4));
    assert!(!super::sun_maps_reach_the_trees(&forest(1200.0), 0), "separate maps");
}
