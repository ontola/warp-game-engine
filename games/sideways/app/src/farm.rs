//! Road-facing farm buildings and field details. All geometry is in local
//! metres and shared by every placement of a model in the stage.
use super::{Kind, Model, paint};
use gdcompat::Pcg;
use glam::{Quat, Vec3};
use render::{Scene, cluster::Vertex, primitives, scene::Material};
use std::f32::consts::{FRAC_PI_2, TAU};

// Recesses have a dark solid backing. Board faces, streaks of wear and cut
// ends need only their exposed triangles, wound for the corresponding end.
fn face<const N: usize>(m: &mut Model, mat: u32, p: [Vec3; N], n: [Vec3; N]) {
    let part = m.paint(mat);
    let first = part.vertices.len() as u32;
    for (v, normal) in p.into_iter().zip(n) {
        part.vertices.push(Vertex {
            pos: v.to_array(),
            normal: normal.to_array(),
            uv: [0.; 2],
        });
    }
    for i in 1..N - 1 {
        let a = first + i as u32;
        let forward = (p[i] - p[0]).cross(p[i + 1] - p[0]).dot(n[0]) > 0.;
        part.indices.extend(if forward {
            [first, a, a + 1]
        } else {
            [first, a + 1, a]
        });
    }
}

pub(super) fn barn(scene: &mut Scene) -> Model {
    let mut m = Model::default();
    let mut rng = Pcg::new(743);
    let reds = [
        [0.247, 0.038, 0.023],
        [0.219, 0.030, 0.018],
        [0.290, 0.045, 0.026],
        [0.175, 0.024, 0.017],
    ]
    .map(|t| paint(scene, t, 0.88));
    let seam = paint(scene, [0.073, 0.013, 0.008], 0.91);
    let trim = paint(scene, [0.64, 0.594, 0.47], 0.79);
    let iron = paint(scene, [0.033, 0.032, 0.029], 0.53);
    let slate = paint(scene, [0.057, 0.068, 0.073], 0.61);
    let zinc = paint(scene, [0.094, 0.105, 0.106], 0.48);
    let rust = paint(scene, [0.138, 0.053, 0.021], 0.85);
    let glass = paint(scene, [0.017, 0.032, 0.039], 0.22);
    let reflection = paint(scene, [0.065, 0.103, 0.123], 0.26);
    let stone = paint(scene, [0.135, 0.12, 0.101], 0.94);
    let size = Kind::Barn.size();
    m.block(stone, [0., -0.58, 0.], [size.x + 0.08, 1.58, size.z + 0.08]);
    m.block(seam, [0., 2.2, 0.], [size.x, 4., size.z]);
    for sign in [-1., 1.] {
        let gable = Vec3::X * sign;
        face(
            &mut m,
            seam,
            [-3., 0., 3.].map(|z: f32| Vec3::new(4.5 * sign, 6.15 - z.abs() * 0.65, z)),
            [gable; 3],
        );
        // Saw each plank to the roof pitch. The narrow gaps show the
        // backing and the lower ends sit behind the dark drip course.
        for (normal, along, count, depth) in
            [(gable, Vec3::Z, 24, 4.5), (Vec3::Z * sign, Vec3::X, 36, 3.)]
        {
            for i in 0..count {
                let left = (i as f32 - count as f32 * 0.5) * 0.25 + 0.006;
                let right = left + 0.238;
                let top = |x: f32| {
                    if normal.x != 0. {
                        6.15 - x.abs() * 0.65
                    } else {
                        4.19
                    }
                };
                let plank = reds[rng.randi_range(0, 2) as usize];
                let p = |x: f32, y: f32, d: f32| normal * (depth + d) + along * x + Vec3::Y * y;
                face(
                    &mut m,
                    plank,
                    [
                        p(left, 0.23, 0.009),
                        p(right, 0.23, 0.009),
                        p(right, top(right), 0.009),
                        p(left, top(left), 0.009),
                    ],
                    [normal; 4],
                );
                let worn = rng.randf_range_f32(0.33, 0.68);
                face(
                    &mut m,
                    reds[3],
                    [
                        p(left, 0.23, 0.014),
                        p(right, 0.23, 0.014),
                        p(right, 0.31, 0.014),
                        p(left, worn, 0.014),
                    ],
                    [normal; 4],
                );
            }
        }
        m.block(iron, [0., 0.209, 3.027 * sign], [9., 0.08, 0.11]);
        m.block(iron, [4.53 * sign, 0.209, 0.], [0.1, 0.08, 6.]);
        for z in [-2.96, 2.96] {
            m.block(trim, [4.45 * sign, 2.2, z], [0.18, 4.08, 0.19]);
        }
        m.block(trim, [4.51 * sign, 4.15, 0.], [0.12, 0.15, 6.12]);
        // Hooded ventilation louvres under the gable apex.
        m.block(trim, [4.52 * sign, 4.94, 0.], [0.12, 0.93, 0.94]);
        m.block(iron, [4.59 * sign, 4.94, 0.], [0.04, 0.74, 0.73]);
        for i in 0..5 {
            m.block(
                reds[3],
                [4.63 * sign, 4.66 + i as f32 * 0.14, 0.],
                [0.095, 0.08, 0.71],
            );
        }
        // Framed panes with a cooler reflected sky above the meeting rail.
        for z in [-1.4, 1.4] {
            m.block(trim, [4.55 * sign, 2.42, z], [0.10, 1.40, 1.16]);
            m.block(glass, [4.61 * sign, 2.42, z], [0.045, 1.18, 0.96]);
            m.block(reflection, [4.635 * sign, 2.72, z], [0.015, 0.55, 0.96]);
            m.block(trim, [4.65 * sign, 2.42, z], [0.055, 1.20, 0.055]);
            m.block(trim, [4.65 * sign, 2.42, z], [0.055, 0.055, 1.]);
            m.block(trim, [4.61 * sign, 1.72, z], [0.22, 0.083, 1.26]);
        }
        let x = 3.08 * sign;
        m.block(trim, [x, 2.33, 3.06], [1.38, 1.55, 0.12]);
        m.block(glass, [x, 2.33, 3.13], [1.14, 1.30, 0.05]);
        m.block(reflection, [x, 2.66, 3.16], [1.14, 0.61, 0.018]);
        m.block(trim, [x, 2.33, 3.18], [0.055, 1.36, 0.05]);
        m.block(trim, [x, 2.33, 3.18], [1.19, 0.055, 0.05]);
        m.block(trim, [x, 1.54, 3.13], [1.52, 0.085, 0.24]);

        let pitch = Quat::from_rotation_x(sign * 0.65f32.atan());
        let roof = Vec3::new(0., 5.11, sign * 1.63);
        m.rotated(
            primitives::cube(slate),
            Vec3::new(9.82, 0.17, 4.03),
            pitch,
            roof,
        );
        for x in [-4.89, 4.89] {
            m.rotated(
                primitives::cube(trim),
                Vec3::new(0.14, 0.24, 4.08),
                pitch,
                roof + Vec3::X * x,
            );
        }
        // Raised standing seams and occasional oxidised runnels towards the eaves.
        for j in -8..=8 {
            let x = j as f32 * 0.55;
            m.rotated(
                primitives::cube(zinc),
                Vec3::new(0.039, 0.067, 3.98),
                pitch,
                roof + pitch * Vec3::new(x, 0.105, 0.),
            );
            if rng.randf() < 0.45 {
                let p = |dx, d| roof + pitch * Vec3::new(x + dx, 0.093, d * sign);
                face(
                    &mut m,
                    rust,
                    [
                        p(0.018, 1.94),
                        p(0.145, 1.94),
                        p(0.027, rng.randf_range_f32(0.32, 1.7)),
                    ],
                    [pitch * Vec3::Y; 3],
                );
            }
        }
        m.block(iron, [0., 3.94, sign * 3.23], [9.65, 0.19, 0.17]);
        m.block(trim, [0., 4., sign * 3.31], [9.84, 0.14, 0.13]);
        m.block(zinc, [0., 3.86, sign * 3.34], [9.66, 0.13, 0.13]);
        m.block(zinc, [4.36 * sign, 3.85, sign * 3.21], [0.11, 0.10, 0.34]);
        m.block(zinc, [4.36 * sign, 2.07, sign * 3.12], [0.106, 3.58, 0.106]);
        for y in [0.48, 2.9] {
            m.block(rust, [4.36 * sign, y, sign * 3.12], [0.14, 0.078, 0.15]);
        }

        // Hinged double doors with diagonal bracing, kick boards and straps.
        m.block(seam, [sign * 0.85, 1.83, 3.06], [1.66, 3.26, 0.09]);
        for j in 0..8 {
            let x = (0.12 + j as f32 * 0.2) * sign;
            let c = reds[rng.randi_range(1, 3) as usize];
            m.panel(
                c,
                3.116,
                [
                    [x - 0.093, 0.24],
                    [x + 0.093, 0.24],
                    [x + 0.093, 3.45],
                    [x - 0.093, 3.45],
                ],
            );
        }
        m.rotated(
            primitives::cube(trim),
            Vec3::new(0.12, 3.41, 0.067),
            Quat::from_rotation_z(sign * 0.46),
            Vec3::new(sign * 0.85, 1.83, 3.145),
        );
        m.block(trim, [sign * 1.68, 1.87, 3.16], [0.15, 3.35, 0.13]);
        m.block(reds[3], [sign * 0.85, 0.34, 3.164], [1.61, 0.19, 0.073]);
        for y in [0.56, 3.14] {
            m.block(iron, [sign * 1.38, y, 3.20], [0.65, 0.083, 0.043]);
            m.block(rust, [sign * 1.63, y, 3.22], [0.062, 0.15, 0.062]);
        }
        m.block(iron, [0.18 * sign, 1.51, 3.16], [0.058, 0.29, 0.092]);
    }
    m.block(trim, [0., 1.83, 3.17], [0.1, 3.3, 0.1]);
    m.block(trim, [0., 3.55, 3.17], [3.58, 0.2, 0.16]);
    m.block(slate, [0., 6.17, 0.], [9.95, 0.14, 0.31]);
    m
}

fn radial(a: f32) -> Vec3 {
    Vec3::new(a.cos(), a.sin(), 0.)
}

pub(super) fn bale(scene: &mut Scene) -> Model {
    let mut m = Model::default();
    let mut rng = Pcg::new(123);
    let stubble = [
        [0.422, 0.266, 0.081],
        [0.501, 0.321, 0.103],
        [0.367, 0.217, 0.063],
        [0.573, 0.393, 0.148],
        [0.267, 0.144, 0.038],
    ]
    .map(|t| paint(scene, t, 0.96));
    let cord = paint(scene, [0.174, 0.12, 0.051], 0.88);
    let size = Kind::Hay.size();
    let half = size.z * 0.5;
    let centre = Vec3::Y * 0.731;
    // Chamfer the pressed ends, pinch the two sisal ties into the straw.
    let profile = [
        (-half, 0.714),
        (-0.80, 0.784),
        (-0.57, 0.787),
        (-0.538, 0.775),
        (0., 0.799),
        (0.538, 0.775),
        (0.57, 0.787),
        (0.80, 0.784),
        (half, 0.714),
    ];
    const AROUND: usize = 22;
    for i in 0..AROUND {
        let [a, b] = [i, i + 1].map(|i| radial(i as f32 * TAU / AROUND as f32));
        for (j, pair) in profile.windows(2).enumerate() {
            let [(z, r), (end, other)] = [pair[0], pair[1]];
            let shade = if j == 2 || j == 5 {
                cord
            } else {
                stubble[rng.randi_range(0, 2) as usize]
            };
            let point = |dir: Vec3, r: f32, z: f32| centre + dir * r + Vec3::Z * z;
            let n = |dir: Vec3| (dir + Vec3::Z * ((r - other) / (end - z))).normalize();
            face(
                &mut m,
                shade,
                [
                    point(a, r, z),
                    point(b, r, z),
                    point(b, other, end),
                    point(a, other, end),
                ],
                [n(a), n(b), n(b), n(a)],
            );
        }
        for sign in [-1., 1.] {
            let at = centre + Vec3::Z * (sign * half);
            face(
                &mut m,
                stubble[1],
                [at, at + a * 0.714, at + b * 0.714],
                [Vec3::Z * sign; 3],
            );
        }
    }

    // Trace the continuous winding spiral. Layer a broken pale
    // edge over each darker crease and let loose fibres catch the light.
    for sign in [-1., 1.] {
        let n = Vec3::Z * sign;
        let at = centre + n * (half + 0.006);
        let turn = |k: usize| {
            let t = k as f32 / 78.;
            let a = 4.31 * TAU * t;
            let dir = radial(a);
            let r = 0.034 + 0.644 * t + 0.011 * (3. * a).sin() + 0.009 * (7. * a).sin();
            (dir, r)
        };
        for i in 0..78 {
            let (a, r) = turn(i);
            let (b, s) = turn(i + 1);
            let c = if rng.randf() < 0.28 {
                stubble[2]
            } else {
                stubble[4]
            };
            face(
                &mut m,
                c,
                [
                    at + a * r,
                    at + a * (r + 0.028),
                    at + b * (s + 0.028),
                    at + b * s,
                ],
                [n; 4],
            );
            let o = at + n * 0.002;
            let h = rng.randf_range_f32(0.012, 0.041);
            face(
                &mut m,
                stubble[3],
                [o + a * r, o + a * (r - h), o + b * (s - 0.011), o + b * s],
                [n; 4],
            );
        }
        for _ in 0..58 {
            let angle = TAU * rng.randf();
            let dir = radial(angle);
            let cross = radial(angle + FRAC_PI_2 + rng.randf_range_f32(-0.47, 0.47));
            let p = at + dir * (0.71 * rng.randf().sqrt()) + n * 0.008;
            let mat = stubble[rng.randi_range(2, 4) as usize];
            face(
                &mut m,
                mat,
                [
                    p - dir * 0.009,
                    p + dir * 0.009,
                    p + cross * rng.randf_range_f32(0.05, 0.13),
                ],
                [n; 3],
            );
        }
    }
    m
}

// Bark, sapwood and heartwood meet on a single cut surface. The pith
// wanders away from the centre, with a radial drying check at each end.
pub(super) fn timber(scene: &mut Scene) -> Model {
    let mut rng = Pcg::new(387);
    let bark = [
        [0.107, 0.06, 0.039],
        [0.077, 0.047, 0.031],
        [0.145, 0.079, 0.039],
    ]
    .map(|tint| {
        scene.add_material(Material {
            tint,
            layer: render::scene::BARK_LAYER,
            roughness: 0.92,
            flags: 0,
            scale: 0.142,
            metal: 0.,
        })
    });
    let sap = paint(scene, [0.539, 0.335, 0.159], 0.90);
    let heart = [
        paint(scene, [0.346, 0.174, 0.070], 0.94),
        paint(scene, [0.423, 0.235, 0.104], 0.92),
    ];
    let split = paint(scene, [0.069, 0.033, 0.015], 0.95);
    let mut m = Model::default();
    let size = Kind::Timber.size();
    let branch = |a: f32| Vec3::new(0., a.cos(), a.sin());
    for level in 0..4 {
        for row in 0..5 - level {
            let at = Vec3::new(
                0.,
                0.143 + level as f32 * 0.39,
                (2. - row as f32 - 0.5 * level as f32) * 0.46,
            );
            let [left, right] = [-1., 1.]
                .map(|s| at + Vec3::X * s * (0.5 * size.x - rng.randf_range_f32(0., 0.265)));
            let [ra, rb] = [0, 1].map(|_| rng.randf_range_f32(0.218, 0.24));
            let jacket = bark[rng.randi_range(0, 2) as usize];
            let core = heart[rng.randi_range(0, 1) as usize];
            let phi = TAU * rng.randf();
            let pith = branch(phi) * rng.randf_range_f32(0.012, 0.039);
            let ratio = rng.randf_range_f32(0.47, 0.71);
            const SIDES: usize = 9;
            for j in 0..SIDES {
                let [a, b] = [j, j + 1].map(|j| branch(phi + TAU * j as f32 / SIDES as f32));
                face(
                    &mut m,
                    jacket,
                    [left + a * ra, left + b * ra, right + b * rb, right + a * rb],
                    [a, b, b, a],
                );
                for (o, r, n) in [(left, ra, Vec3::NEG_X), (right, rb, Vec3::X)] {
                    let p = o + pith;
                    let sa = o + a * (r * 0.88);
                    let sb = o + b * (r * 0.88);
                    let ca = p + a * (ratio * r);
                    let cb = p + b * (ratio * r);
                    face(&mut m, jacket, [o + a * r, o + b * r, sb, sa], [n; 4]);
                    face(&mut m, sap, [sa, sb, cb, ca], [n; 4]);
                    face(&mut m, core, [p, ca, cb], [n; 3]);
                }
            }
            for (o, n) in [(left, Vec3::NEG_X), (right, Vec3::X)] {
                let angle = TAU * rng.randf();
                let p = o + n * 0.005;
                face(
                    &mut m,
                    split,
                    [
                        p + pith,
                        p + branch(angle) * 0.197,
                        p + branch(angle + 0.112) * 0.194,
                    ],
                    [n; 3],
                );
            }
        }
    }
    // Oak chocks and stakes keep the bottom row in place. The feet extend
    // below the local base to meet the low corner of a sloping verge.
    for x in [-1.76, 1.76] {
        m.block(bark[1], [x, -0.1, 0.], [0.189, 0.221, 2.29]);
        for sign in [-1., 1.] {
            let z = sign * 1.11;
            m.block(bark[2], [x, 0.273, z], [0.133, 0.969, 0.114]);
            face(
                &mut m,
                sap,
                [[-1., -1.], [-1., 1.], [1., 1.], [1., -1.]]
                    .map(|[dx, dz]| Vec3::new(x + dx * 0.065, 0.76, z + dz * 0.055)),
                [Vec3::Y; 4],
            );
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use sideways::stage::{RUNOUT, Stage};

    #[test]
    fn farm_models_fit_their_sites_and_share_material_batches() {
        let mut scene = Scene::default();
        for (kind, model, overhang, top, limit) in [
            (Kind::Barn, barn(&mut scene), 0.50, 6.42, 2650),
            (Kind::Hay, bale(&mut scene), 0.05, 1.60, 1200),
            (Kind::Timber, timber(&mut scene), 0.05, 1.65, 1650),
        ] {
            let size = kind.size();
            let triangles = model.0.iter().map(|p| p.indices.len() / 3).sum::<usize>();
            assert!(triangles > 0 && triangles <= limit, "{kind:?}: {triangles}");
            for (i, p) in model.0.iter().enumerate() {
                assert!(
                    model.0[..i]
                        .iter()
                        .all(|other| other.material != p.material)
                );
                for v in &p.vertices {
                    let [x, y, z] = v.pos;
                    assert!(
                        x.abs() <= size.x * 0.5 + overhang && z.abs() <= size.z * 0.5 + overhang,
                        "{kind:?} at {x},{z}"
                    );
                    assert!(y <= top && y >= -1.38, "{kind:?} at height {y}");
                    assert!(Vec3::from(v.normal).is_normalized());
                }
                for indices in p.indices.chunks_exact(3) {
                    let [a, b, c] = [indices[0], indices[1], indices[2]]
                        .map(|i| Vec3::from(p.vertices[i as usize].pos));
                    let normal = Vec3::from(p.vertices[indices[0] as usize].normal);
                    assert!(
                        (b - a).cross(c - a).dot(normal) > 0.,
                        "{kind:?} invalid triangle {a:?} {b:?} {c:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn farm_models_have_reproducible_roadside_views() {
        let mut seen = [false; 3];
        for seed in 1..=4 {
            let mut rng = Pcg::new(seed);
            rng.next_u32();
            let stage = Stage::generate(&mut rng, 1000. + RUNOUT);
            for (i, kind) in [Kind::Barn, Kind::Hay, Kind::Timber]
                .into_iter()
                .enumerate()
            {
                let Some(site) = stage.landmarks.iter().find(|site| site.kind == kind) else {
                    continue;
                };
                let near = stage.locate(site.base, -1);
                assert!(near.offset.abs() >= stage.width_at(near.along) + 9.);
                seen[i] = true;
            }
            if seed >= 2 && seen.iter().all(|&b| b) {
                break;
            }
        }
        assert!(seen.iter().all(|&b| b));
    }
}
