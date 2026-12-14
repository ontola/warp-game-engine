//! A single revolved shell with an inset observation deck. Dimensions in metres.
use super::*;

pub(crate) fn build_parts(scene: &mut Scene, ids: [u32; 5]) -> Vec<Primitive> {
    let [deck, glass, cyan, warm, metal] = ids;
    let layer = scene.add_image("spaceracer-hull-panels", panel_tile());
    let enamel = material(scene, [0.95, 0.97, 1.], 0.53, 0.);
    scene.materials[enamel as usize].layer = layer;
    let orange = material(scene, [1., 0.24, 0.018], 0.55, 0.);
    let [
        mut hull,
        mut band,
        mut frame,
        mut panes,
        mut lights,
        mut cabin,
        mut steel,
    ] = [enamel, orange, deck, glass, cyan, warm, metal].map(|material| Primitive {
        material,
        ..Default::default()
    });

    // (radius, elevation). Shared edges keep the stripe flush with the curved skin.
    for sign in [-1., 1.] {
        let ring = |p: &mut Primitive, r: f32, h: f32, s: f32, k: f32| {
            let at = |j: usize, r: f32, h: f32| {
                let t = j as f32 / 48.;
                let (x, z) = (t * TAU).sin_cos();
                (Vec3::new(x * r, h * sign, z * r), [t * 8., h / 24. + 0.08])
            };
            for j in 0..48 {
                let corners = [at(j, r, h), at(j + 1, r, h), at(j + 1, s, k), at(j, s, k)];
                let normals = [j, j + 1, j + 1, j].map(|idx| {
                    let (x, z) = (TAU * idx as f32 / 48.).sin_cos();
                    Vec3::new(x * (k - h), (r - s) * sign, z * (k - h)).normalize()
                });
                quad(p, corners.map(|c| c.0), normals, corners.map(|c| c.1));
            }
        };
        ring(&mut panes, 24., 0., 24., 4.8);
        ring(&mut steel, 24., 4.8, 30., 4.8);
        ring(&mut frame, 30., 4.8, 30., 5.7);
        ring(&mut hull, 30., 5.7, 28.6, 9.);
        ring(&mut band, 28.6, 9., 27.5, 10.6);
        ring(&mut hull, 27.5, 10.6, 25., 13.);
        ring(&mut hull, 25., 13., 21., 15.5);
        ring(&mut frame, 21., 15.5, 15., 18.);
        ring(&mut frame, 15., 18., 7., 19.5);
        ring(&mut frame, 7., 19.5, 3., 19.5);
        ring(&mut cabin, 24.2, 3.65, 24.2, 4.12);
    }
    let block = |p: &mut Primitive, theta: f32, r: f32, y: f32, size: Vec3| {
        let rot = Quat::from_rotation_y(theta);
        let pos = rot * Vec3::new(0., y, r);
        append(
            p,
            primitives::cube(0),
            Affine3A::from_scale_rotation_translation(size, rot, pos),
        );
    };
    for j in 0..12 {
        let t = TAU * j as f32 / 12.;
        block(&mut frame, t, 29., 0., Vec3::new(0.7, 9.8, 1.1));
        for sign in [-1., 1.] {
            block(&mut steel, t, 30., 5.35 * sign, Vec3::new(3.6, 1.4, 0.8));
            block(&mut lights, t, 30.5, 5.35 * sign, Vec3::new(2.8, 0.82, 0.3));
        }
        let bay = t + TAU / 24.;
        block(&mut frame, bay, 26., -3.8, Vec3::new(10., 2., 2.));
        block(&mut cabin, bay, 27.2, -2.9, Vec3::new(9., 0.18, 0.2));
        for x in [-0.11, 0.09] {
            block(&mut steel, bay + x, 26., -1.95, Vec3::new(2.8, 1.9, 0.48));
            block(
                &mut cabin,
                bay + x,
                26.29,
                -1.95,
                Vec3::new(2.36, 1.45, 0.14),
            );
        }
    }
    scaled(
        &mut frame,
        primitives::sphere(0, 8, 24),
        Vec3::ZERO,
        Vec3::new(6., 20., 6.),
    );
    vec![hull, band, frame, panes, lights, cabin, steel]
}

#[test]
fn station_fits_the_reserved_envelope() {
    let mut scene = Scene::default();
    let parts = build_parts(&mut scene, [0; 5]);
    assert_eq!(scene.textures.len(), 1);
    assert_eq!(scene.materials.len(), 2);
    for p in parts {
        for v in p.vertices {
            let [x, y, z] = v.pos;
            assert!(x.hypot(z) < 31. && y.abs() <= 20.);
            assert!(Vec3::from(v.normal).is_finite());
        }
    }
}
