use super::*;

// Local +X is the bow. Livery boundaries share the same rings as the skin.
const PROFILE: &[(f32, f32)] = &[
    (-43., 0.),
    (-42., 2.),
    (-38., 4.3),
    (-32., 7.),
    (-26., 9.8),
    (-23., 11.),
    (-21., 11.7),
    (-17., 13.),
    (-15., 13.55),
    (-12., 14.3),
    (-8., 15.),
    (0., 15.9),
    (8., 16.2),
    (15., 16.),
    (21., 15.3),
    (26., 14.1),
    (31., 12.35),
    (35., 10.),
    (38., 7.),
    (39.5, 4.),
    (40., 0.),
];

fn patch(p: &mut Primitive, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
    let n = (b - a).cross(c - a).normalize();
    quad(p, [a, b, c, d], [n; 4], [[0.; 2]; 4]);
}

pub(super) fn build_parts(scene: &mut Scene, paint: u32) -> Vec<Primitive> {
    let mut parts = [
        material(scene, [0.95, 0.93, 0.84], 0.54, 0.),
        material(scene, [0.022, 0.045, 0.09], 0.55, 0.),
        paint,
        material(scene, [0.14, 0.84, 1.], 0.6, 92.),
        material(scene, [1., 0.74, 0.34], 0.6, 75.),
        material(scene, [0.98, 0.99, 1.], 0.6, 54.),
    ]
    .map(|material| Primitive {
        material,
        ..Default::default()
    });
    // Two mirrored half shells, from the keel to the crown.
    for side in [-1., 1.] {
        let surface = |i: usize, a: f32| {
            let (x, r) = PROFILE[i];
            let u = Vec3::new(0., a.sin(), side * a.cos());
            let (x0, r0) = PROFILE[i.saturating_sub(1)];
            let (x1, r1) = PROFILE[(i + 1).min(PROFILE.len() - 1)];
            let normal = if r == 0. {
                Vec3::X * x.signum()
            } else {
                (u * (x1 - x0) - Vec3::X * (r1 - r0)).normalize()
            };
            (Vec3::X * x + u * r, normal)
        };
        for i in 0..PROFILE.len() - 1 {
            let x = PROFILE[i].0;
            let angles = [
                -PI * 0.5,
                -1.34,
                -1.12,
                -0.9,
                -0.7,
                -0.52,
                -0.46,
                -0.30,
                -0.25,
                -0.1,
                0.1,
                0.3,
                0.5,
                0.68,
                0.83,
                1.,
                1.2,
                1.4,
                PI * 0.5,
            ];
            for pair in angles.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                let color = if a < -0.52 {
                    1
                } else if a < -0.46 {
                    3
                } else if a < -0.30 || x < -23. || (-21.0..-17.0).contains(&x) {
                    2
                } else if a < -0.25 || x < -15. {
                    1
                } else {
                    0
                };
                let corners = [
                    surface(i, a),
                    surface(i, b),
                    surface(i + 1, b),
                    surface(i + 1, a),
                ];
                let p = &mut parts[color];
                if i == 0 || i + 2 == PROFILE.len() {
                    let ids = if i == 0 { [0, 2, 3] } else { [0, 1, 2] };
                    let [v, w, z] = ids.map(|j| corners[j].0);
                    if (w - v).cross(z - v).dot(corners[0].1) > 0. {
                        triangle(p, v, w, z);
                    } else {
                        triangle(p, v, z, w);
                    }
                } else {
                    quad(p, corners.map(|v| v.0), corners.map(|v| v.1), [[0.; 2]; 4]);
                }
            }
        }
        // Slanted illuminated race numbers conform to the curved flank.
        let decal = |u: f32, v: f32| {
            let x = 6. + side * (u + v * 0.19);
            let i = PROFILE.partition_point(|p| p.0 < x);
            let (x0, r0) = PROFILE[i - 1];
            let (x1, r1) = PROFILE[i];
            let r = r0 + (r1 - r0) * (x - x0) / (x1 - x0) + 0.19;
            let a = (v + 2.) / 16.;
            Vec3::new(x, r * a.sin(), side * r * a.cos())
        };
        for (u, v, w, h) in [
            (-8., -5., 2.3, 10.),
            (-5.7, -5., 3.1, 2.),
            (-5.7, 3., 3.1, 2.),
            (-2.6, -5., 2.3, 10.),
            (1., 3., 7., 2.),
            (5.7, -5., 2.3, 8.),
        ] {
            for j in 0..h as i32 {
                let y = v + j as f32;
                let u = if u > 5. { u + (y - 3.) * 0.46 } else { u };
                patch(
                    &mut parts[5],
                    decal(u, y),
                    decal(u + w, y),
                    decal(u + w, y + 1.),
                    decal(u, y + 1.),
                );
            }
        }
    }

    // Swept stabilizers in an X around the narrow stern, with luminous tips.
    for k in 0..4 {
        let a = TAU * (k as f32 + 0.5) / 4.;
        let out = Vec3::new(0., a.sin(), a.cos());
        let across = Vec3::X.cross(out);
        let point = |t: f32, x: f32, z: f32| {
            Vec3::X * (-36. - 8. * t + x * (18. - 13. * t))
                + out * (4. + 19. * t)
                + across * z * (1.3 - t)
        };
        for (a, b, m) in [
            (0., 0.74, 2),
            (0.74, 0.86, 0),
            (0.86, 0.95, 1),
            (0.95, 1., 3),
        ] {
            for side in [-1., 1.] {
                let (l, r) = if side > 0. { (0., 1.) } else { (1., 0.) };
                patch(
                    &mut parts[m],
                    point(a, l, side),
                    point(a, r, side),
                    point(b, r, side),
                    point(b, l, side),
                );
                patch(
                    &mut parts[1],
                    point(a, r, side),
                    point(a, r, -side),
                    point(b, r, -side),
                    point(b, r, side),
                );
            }
        }
        patch(
            &mut parts[3],
            point(1., 0., 1.),
            point(1., 1., 1.),
            point(1., 1., -1.),
            point(1., 0., -1.),
        );
    }

    // Streamlined passenger deck and two outboard engine nacelles.
    let mut oval = |m: usize, x, y, z, w, h, d| {
        scaled(
            &mut parts[m],
            primitives::sphere(0, 8, 16),
            Vec3::new(x, y, z),
            Vec3::new(w, h, d),
        );
    };
    oval(1, 7., -15., 0., 16., 6., 7.);
    oval(4, 8., -17.3, 0., 14., 2., 7.1);
    oval(2, 7., -19., 0., 13., 2.8, 6.6);
    for s in [-1., 1.] {
        oval(1, -13., -9., s * 12., 5., 1.4, 7.);
        oval(2, -13., -10., s * 17., 10., 3.6, 3.6);
        oval(1, -19., -10., s * 17., 4.5, 3.5, 3.5);
        oval(3, -21., -10., s * 17., 1.6, 3.5, 3.5);
    }
    parts.into()
}

#[test]
fn drifting_airship_fits_reserved_space() {
    let mut scene = Scene::default();
    let paint = material(&mut scene, [1., 0., 0.], 0.56, 0.);
    let parts = build_parts(&mut scene, paint);
    let mut triangles = 0;
    for part in parts {
        triangles += part.indices.len() / 3;
        for v in part.vertices {
            let p = Vec3::from(v.pos);
            assert!(Vec3::from(v.normal).is_finite());
            assert!(p.y.abs() + 4.5 <= 27.);
            assert!(p.x.hypot(p.z) + 4.5 <= 54.);
        }
    }
    assert!(triangles < 5000);
}
