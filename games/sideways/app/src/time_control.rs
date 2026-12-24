//! Road-facing timing control. One static mesh per stage, including the
//! double-sided fabric, concertina frame, timing desk and control board.
use super::Model;
use glam::{Quat, Vec3};
use render::{
    Scene,
    cluster::Vertex,
    primitives,
    scene::{EMISSIVE, Material, TWO_SIDED},
};
use std::f32::consts::TAU;

struct Paint {
    canvas: u32,
    red: u32,
    navy: u32,
    frame: u32,
    black: u32,
    case: u32,
    lamp: u32,
}

impl Paint {
    fn new(scene: &mut Scene) -> Self {
        let mut add = |tint, roughness, metal, flags| {
            scene.add_material(Material {
                tint,
                roughness,
                metal,
                flags,
                layer: -1,
                scale: if flags == EMISSIVE { 2400. } else { 1. },
            })
        };
        Self {
            canvas: add([0.82, 0.805, 0.73], 0.87, 0., TWO_SIDED),
            red: add([0.65, 0.024, 0.012], 0.80, 0., TWO_SIDED),
            navy: add([0.012, 0.038, 0.068], 0.84, 0., TWO_SIDED),
            frame: add([0.41, 0.44, 0.45], 0.45, 0.52, 0),
            black: add([0.009, 0.013, 0.017], 0.55, 0., 0),
            case: add([0.033, 0.096, 0.102], 0.78, 0., 0),
            lamp: add([1., 0.27, 0.021], 0.41, 0., EMISSIVE),
        }
    }
}

// Flat facets keep the creases in the cloth legible at road distance.
fn sheet<const N: usize>(m: &mut Model, mat: u32, front: Vec3, p: [Vec3; N]) {
    let part = m.paint(mat);
    let mut normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
    let reverse = normal.dot(front) < 0.;
    if reverse {
        normal = -normal;
    }
    let start = part.vertices.len() as u32;
    part.vertices.extend(p.map(|pos| Vertex {
        pos: pos.to_array(),
        normal: normal.to_array(),
        uv: [0.; 2],
    }));
    for i in 1..N - 1 {
        let k = start + i as u32;
        part.indices.extend(if reverse {
            [start, k + 1, k]
        } else {
            [start, k, k + 1]
        });
    }
}

fn strut(m: &mut Model, mat: u32, a: Vec3, b: Vec3, width: f32) {
    let axis = b - a;
    let rot = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
    let part = m.paint(mat);
    let first = part.vertices.len() as u32;
    let beam = primitives::cube(mat);
    let size = Vec3::new(width, axis.length(), width);
    let mid = (a + b) * 0.5;
    part.vertices.extend(beam.vertices.into_iter().map(|mut v| {
        v.pos = (mid + rot * (Vec3::from(v.pos) * size)).into();
        v.normal = (rot * Vec3::from(v.normal)).into();
        v
    }));
    part.indices
        .extend(beam.indices.into_iter().map(|i| first + i));
}

fn roof(m: &mut Model, p: &Paint) {
    for out in [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X] {
        let along = Vec3::Y.cross(out);
        let end = out.x != 0.;
        let (width, depth) = if end { (1.62, 2.08) } else { (2.08, 1.62) };
        let edge =
            |u: f32| out * depth + along * (width * u) + Vec3::Y * (2.44 - 0.045 * (1. - u * u));
        let ridge = |u: f32| Vec3::new(0.47 * if end { out.x } else { u * along.x }, 3.42, 0.);
        // All four sides meet exactly at the hip seams. The middle of
        // each panel bows under tension between the ridge and eaves.
        let sail = |u: f32, t: f32| {
            let sag = (1. - u * u) * (0.108 + 0.034 * (u * 16.).cos());
            edge(u).lerp(ridge(u), t) - Vec3::Y * (4. * t * (1. - t) * sag)
        };
        let fabric = if end { p.red } else { p.canvas };
        let stripe = if end { p.canvas } else { p.red };
        let seams = [
            -1., -0.82, -0.65, -0.59, -0.51, -0.26, 0., 0.26, 0.51, 0.59, 0.65, 0.82, 1.,
        ];
        for pair in seams.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let offset = ((a + b) * 0.5_f32).abs();
            let cloth = if offset > 0.64 {
                stripe
            } else if offset > 0.58 {
                p.navy
            } else {
                fabric
            };
            let front = out + Vec3::Y;
            for (lo, hi) in [(0., 0.14), (0.14, 0.56)] {
                sheet(
                    m,
                    if lo == 0. { p.red } else { cloth },
                    front,
                    [sail(a, lo), sail(b, lo), sail(b, hi), sail(a, hi)],
                );
            }
            if end {
                sheet(m, cloth, front, [sail(a, 0.56), sail(b, 0.56), ridge(a)]);
            } else {
                sheet(
                    m,
                    cloth,
                    front,
                    [sail(a, 0.56), sail(b, 0.56), ridge(b), ridge(a)],
                );
            }
            let hem = Vec3::Y * (if end { 0.24 } else { 0.29 });
            sheet(
                m,
                p.navy,
                out,
                [edge(a), edge(b), edge(b) - hem, edge(a) - hem],
            );
            sheet(
                m,
                p.red,
                out,
                [
                    edge(a) - hem,
                    edge(b) - hem,
                    edge(b) - hem - Vec3::Y * 0.035,
                    edge(a) - hem - Vec3::Y * 0.035,
                ],
            );
        }
        // Paired chequered corners are visible down the course too.
        for sign in [-1., 1.] {
            for i in 0..5 {
                let u = sign * (width - 0.12 - 0.103 * i as f32);
                let top =
                    edge(u / width) + out * 0.012 - Vec3::Y * (0.016 + (i % 2) as f32 * 0.103);
                let x = along * 0.052;
                let down = Vec3::Y * 0.104;
                sheet(
                    m,
                    p.canvas,
                    out,
                    [top - x, top + x, top + x - down, top - x - down],
                );
            }
        }
        // Two pairs of folding scissor stays on each side.
        let span = if end { 1.49 } else { 1.95 };
        let corner = out * (if end { 1.95 } else { 1.49 });
        for side in [-1., 1.] {
            for dy in [-0.195, 0.195] {
                let q = corner + Vec3::Y * 2.15 + out * (0.10 * dy);
                strut(
                    m,
                    p.frame,
                    q + along * (span * side) + Vec3::Y * dy,
                    q - Vec3::Y * dy,
                    0.039,
                );
            }
        }
    }
    for x in [-1.95, 1.95] {
        for z in [-1.49, 1.49] {
            m.block(p.frame, [x, 0.995, z], [0.067, 2.83, 0.067]);
            m.block(p.navy, [x, 1.84, z], [0.088, 1.105, 0.088]);
            m.block(p.red, [x, 1.29, z], [0.111, 0.105, 0.111]);
        }
    }
    // A waist-high folding windbreak behind the seated official.
    m.block(p.navy, [0., 1.02, -1.49], [3.91, 1.25, 0.027]);
    m.block(p.red, [0., 1.645, -1.49], [3.93, 0.054, 0.043]);
    for x in [-1.79, -1.45, -1.11, 0.39, 0.73, 1.07] {
        m.panel(
            p.canvas,
            -1.468,
            [
                [x, 0.43],
                [x + 0.12, 0.43],
                [x + 0.68, 1.60],
                [x + 0.56, 1.60],
            ],
        );
    }
}

fn desk(m: &mut Model, p: &Paint) {
    // Separate folding legs and crossbar keep a clear seat behind the desk.
    m.block(p.canvas, [-0.38, 0.775, 0.74], [2.38, 0.075, 0.79]);
    m.block(p.navy, [-0.38, 0.704, 0.74], [2.32, 0.073, 0.758]);
    for x in [-1.31, 0.55] {
        for side in [-1., 1.] {
            let dx = side * 0.028;
            strut(
                m,
                p.frame,
                Vec3::new(x + dx, -0.27, 0.74 + side * 0.49),
                Vec3::new(x + dx, 0.71, 0.74 - side * 0.31),
                0.045,
            );
        }
    }
    m.block(p.frame, [-0.38, 0.34, 0.74], [1.91, 0.039, 0.039]);
    // Operator laptop facing away from the road and an upright radio.
    m.block(p.black, [-1.11, 0.836, 0.593], [0.49, 0.042, 0.32]);
    m.block(p.frame, [-1.11, 1.011, 0.739], [0.483, 0.322, 0.033]);
    m.block(p.black, [-1.11, 1.011, 0.716], [0.441, 0.283, 0.018]);
    m.block(p.red, [-1.11, 1.011, 0.761], [0.091, 0.091, 0.015]);
    m.block(p.black, [0.625, 0.986, 0.80], [0.131, 0.355, 0.205]);
    m.block(p.lamp, [0.625, 1.062, 0.907], [0.068, 0.029, 0.012]);
    strut(
        m,
        p.black,
        Vec3::new(0.661, 1.16, 0.79),
        Vec3::new(0.739, 1.867, 0.786),
        0.017,
    );

    // Timekeeper's LED board in standby. No fixed race time on the clock.
    m.block(p.case, [-0.149, 1.033, 0.948], [1.23, 0.442, 0.245]);
    m.block(p.black, [-0.149, 1.033, 1.076], [1.17, 0.368, 0.024]);
    let amber = |m: &mut Model, x: f32, y: f32, w: f32, h: f32| {
        let x = x - 0.149;
        m.panel(
            p.lamp,
            1.095,
            [
                [x - w, y - h],
                [x + w, y - h],
                [x + w, y + h],
                [x - w, y + h],
            ],
        );
    };
    for x in [-0.429, -0.186, 0.186, 0.429] {
        amber(m, x, 1.033, 0.079, 0.023);
    }
    for y in [0.975, 1.091] {
        amber(m, 0., y, 0.023, 0.023);
    }
}

fn control_board(m: &mut Model, p: &Paint) {
    // Standard roadside silhouette of a stopwatch on a circular red field.
    let x = 1.521;
    let y = 1.38;
    m.block(p.canvas, [x, y, 1.488], [0.84, 0.875, 0.068]);
    let center = Vec3::new(x, y, 1.533);
    for (mat, r, depth) in [
        (p.red, 0.385, 0.),
        (p.black, 0.247, 0.008),
        (p.canvas, 0.197, 0.016),
    ] {
        let o = center + Vec3::Z * depth;
        for i in 0..18 {
            let [a, b] = [i, i + 1].map(|j| {
                let angle = TAU * j as f32 / 18.;
                o + Vec3::new(angle.cos(), angle.sin(), 0.) * r
            });
            sheet(m, mat, Vec3::Z, [o, a, b]);
        }
    }
    m.block(p.black, [x, y + 0.272, 1.553], [0.111, 0.075, 0.024]);
    let hub = center + Vec3::Z * 0.036;
    strut(m, p.black, hub, hub + Vec3::new(0.089, 0.114, 0.), 0.036);
    strut(m, p.black, hub, hub - Vec3::X * 0.108, 0.036);
    for height in [1.01, 1.74] {
        m.block(p.black, [1.941, height, 1.48], [0.163, 0.06, 0.112]);
    }
}

pub(super) fn canopy(scene: &mut Scene) -> Model {
    let p = Paint::new(scene);
    let mut m = Model::default();
    roof(&mut m, &p);
    desk(&mut m, &p);
    control_board(&mut m, &p);
    // Stacked, road-worn equipment cases. Extend the lower case into
    // the ground a little so it sits on the verge even across a slope.
    for (y, width, mat) in [(0.117, 0.818, p.black), (0.503, 0.729, p.case)] {
        let x = 1.36;
        let z = 0.259;
        let h = if y < 0.2 { 0.511 } else { 0.258 };
        m.block(mat, [x, y, z], [width, h, 0.56]);
        m.block(p.navy, [x, y + 0.5 * h, z], [width + 0.031, 0.058, 0.581]);
        for sign in [-1., 1.] {
            m.block(
                p.frame,
                [x + sign * width * 0.333, y + 0.5 * h - 0.024, z + 0.301],
                [0.066, 0.095, 0.033],
            );
        }
        m.block(p.frame, [x, y + 0.027, z + 0.291], [0.178, 0.051, 0.022]);
    }
    m
}

#[test]
fn time_control_fits_the_site_with_one_batch_per_material() {
    let mut scene = Scene::default();
    let before = scene.materials.len();
    let m = canopy(&mut scene);
    assert!(scene.materials.len() - before <= 10);
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut triangles = 0;
    let mut feet = [false; 4];
    for (i, p) in m.0.iter().enumerate() {
        assert!(m.0[..i].iter().all(|other| other.material != p.material));
        assert_eq!(p.indices.len() % 3, 0);
        triangles += p.indices.len() / 3;
        for v in &p.vertices {
            let q = Vec3::from(v.pos);
            assert!(q.is_finite() && Vec3::from(v.normal).is_normalized());
            lo = lo.min(q);
            hi = hi.max(q);
            if q.y < -0.41 {
                feet[usize::from(q.x > 0.) + 2 * usize::from(q.z > 0.)] = true;
            }
        }
        for ids in p.indices.chunks_exact(3) {
            let [a, b, c] =
                [ids[0], ids[1], ids[2]].map(|j| Vec3::from(p.vertices[j as usize].pos));
            assert!((b - a).cross(c - a).length_squared() > 1e-14);
        }
    }
    assert!((1..=1500).contains(&triangles), "{triangles} triangles");
    assert_eq!(feet, [true; 4]);
    assert!((lo.y + 0.42).abs() < 0.001 && (hi.y - 3.42).abs() < 0.001);
    let extent = lo.abs().max(hi.abs());
    assert!(extent.x <= 2.2 && extent.z <= 1.8);
}
