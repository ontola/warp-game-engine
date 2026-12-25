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

/// Zooming out of a scene with a fixed sun area leaves its shadows alone;
/// without one the shared map goes with the camera and the shadow is gone.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_fixed_sun_area_keeps_its_shadows_at_any_camera_distance() {
    let gpu = Gpu::new().expect("GPU");
    let mut scene = Scene { sky: Some((4, 2, vec![[0.0, 0.0, 0.0, 1.0]; 8])), sky_physical: true, ..Default::default() };
    let floor = quad(&mut scene, [[-90.0, 0.0, 90.0], [90.0, 0.0, 90.0], [90.0, 0.0, -90.0], [-90.0, 0.0, -90.0]], Vec3::Y);
    scene.add_instance(floor, Affine3A::IDENTITY);
    let wall = quad(&mut scene, [[10.0, 0.0, -30.0], [10.0, 30.0, -30.0], [10.0, 30.0, 30.0], [10.0, 0.0, 30.0]], Vec3::NEG_X);
    scene.add_instance(wall, Affine3A::IDENTITY);
    let light = Lighting {
        sun_dir: Vec3::new(1.0, 1.0, 0.0).normalize(), sun_lux: 80_000.0, sky_lux: 0.0, ev100: 14.0, gi: 0.0,
        shadow_strength: 1.0, near_shadows: 1.0, contact_occlusion: 0.0, reflection_occlusion: 0.0,
        fog_density: 0.0, fog_culling: false, taa: 0.0, sharpen: 0.0, lod_pixels: 0.0, ..Default::default()
    };
    let renderer = Renderer::new(&gpu, &scene, &light);
    // The same few metres of floor, behind the wall, from any distance.
    let shade = |distance: f32| {
        let cam = Camera { pos: Vec3::new(-0.3, 0.8, 0.5).normalize() * distance, target: Vec3::ZERO, fov_y: 2.0 * (3.0 / distance).atan(), near: 0.1 };
        let mut value = 0;
        for _ in 0..9 {
            let (pixels, _) = renderer.try_render_views(&gpu, &[ViewRect { cam, x: 0, y: 0, w: SIZE, h: SIZE }], &light, SIZE, SIZE, &[]).unwrap();
            value = pixels[((SIZE / 2 * SIZE + SIZE / 2) * 4) as usize];
        }
        value
    };
    let (close, far) = (shade(60.0), shade(600.0));
    assert!(far > close.saturating_add(20), "round the camera: close {close}, far {far}");
    renderer.set_sun_area(Some((Vec3::ZERO, 100.0))).unwrap();
    for distance in [60.0, 150.0, 300.0, 600.0] {
        assert_eq!(shade(distance), close, "{distance} m");
    }
    assert!(renderer.set_sun_area(Some((Vec3::ZERO, 0.0))).is_err());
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

/// The next still map is drawn in strips while the cameras approach the edge
/// of the guard: no frame of the drive draws it whole, and what is swapped in
/// is bit for bit the map one frame would have drawn, still trees included.
#[test]
#[ignore = "needs a GPU adapter"]
fn still_map_drawn_ahead_in_strips_is_the_whole_map() {
    use crate::scene::{FOLIAGE, GeometryCategory};
    let gpu = Gpu::new().expect("GPU");
    let mut scene = Scene::default();
    scene.graphics.still_sun_guard_m = 16.0;
    let wall = quad(&mut scene, [[-3.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 9.0, 1.0], [-3.0, 9.0, 1.0]], Vec3::Z);
    for i in 0..400 {
        scene.add_instance(wall, Affine3A::from_translation(Vec3::new((i % 20) as f32 * 17.0 - 160.0, 0.0, (i / 20) as f32 * 19.0 - 180.0)));
        if i % 3 == 0 {
            let tree = scene.instances.last_mut().unwrap();
            tree.flags |= FOLIAGE;
            tree.set_category(GeometryCategory::Trees);
        }
    }
    let light = Lighting { sun_dir: Vec3::new(0.5, 0.7, 0.3).normalize(), sun_lux: 80_000.0, shadow_strength: 1.0, near_shadows: 0.0, gi: 0.0, taa: 0.0, ..Default::default() };
    let renderer = Renderer::new(&gpu, &scene, &light);
    renderer.set_wind_freeze(Some(crate::wind::WindFreeze { fade_start: 30.0, frozen_beyond: 40.0 }));
    let draw = |x: f32| {
        let view = |k: u32| ViewRect { cam: Camera { pos: Vec3::new(x + k as f32 * 9.0, 3.0, 5.0), target: Vec3::new(x + 90.0, 2.0, 0.0), fov_y: 1.0, near: 0.1 }, x: k * 64, y: 0, w: 64, h: 64 };
        renderer.try_render_views(&gpu, &[view(0), view(1)], &light, 128, 64, &[]).unwrap().1
    };
    let depth = || {
        let texture = renderer.debug_sun_depth_textures(None).unwrap().remove(0);
        let size = texture.size();
        let read = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("still map depth"), size: u64::from(size.width * size.height) * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::DepthOnly },
            wgpu::TexelCopyBufferInfo { buffer: &read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.width * 4), rows_per_image: Some(size.height) } }, size);
        gpu.submit([enc.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        gpu.wait();
        let words = bytemuck::cast_slice::<u8, u32>(&read.slice(..).get_mapped_range().unwrap()).to_vec();
        read.unmap();
        words
    };
    assert!(draw(0.0).static_sun_redrawn, "the first frame has no map to keep");
    let mut swaps = 0;
    for step in 1..60 {
        let stats = draw(step as f32 * 0.8);
        assert!(!stats.static_sun_redrawn, "step {step} drew the whole map in one frame");
        if !stats.sun_cache_guard_recentered { continue; }
        swaps += 1;
        let ahead = depth();
        assert!(ahead.iter().any(|v| *v != 1f32.to_bits()), "nothing cast into the map");
        renderer.static_sun.as_ref().unwrap().lock().unwrap().invalidate();
        assert!(draw(step as f32 * 0.8).static_sun_redrawn);
        let whole = depth();
        assert_eq!(ahead.iter().zip(&whole).filter(|(a, b)| a != b).count(), 0, "step {step}: the strips are not the whole map");
    }
    assert!(swaps >= 3, "{swaps} swaps in 47 m with a guard of 16 m");
    // Standing still starts nothing new once what was begun is done, a cut
    // draws at once.
    for _ in 0..6 { draw(48.0); }
    assert!((0..6).all(|_| { let s = draw(48.0); !s.static_sun_redrawn && !s.sun_cache_guard_recentered }));
    assert!(draw(120.0).static_sun_redrawn);
}
