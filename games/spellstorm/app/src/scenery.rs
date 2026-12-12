//! Static details anchored to the same route as the walking and wading tests.
use crate::office::{cube, plain};
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::cluster::{ClusterMesh, Part, Vertex};
use render::scene::{Material, SURFACE};
use render::Scene;
use spellstorm::level::{Deco, Level, PATH_W};

fn block(scene: &mut Scene, mesh: usize, at: Vec3, size: Vec3) {
    scene.add_instance(
        mesh,
        Affine3A::from_scale_rotation_translation(size, Quat::IDENTITY, at),
    );
}

// Extrude a trapezoid. Duplicate the corners to retain sharp edge normals.
fn prism(scene: &mut Scene, mat: u32, face: [Vec3; 4], depth: Vec3, at: Vec3) {
    let centre = face.iter().copied().sum::<Vec3>() * 0.25 + depth * 0.5;
    // Tangent in the face plane, kept in metres so grain follows the timber.
    let u = (face[1] - face[0] + face[2] - face[3]).normalize_or_zero();
    let across = depth.normalize_or_zero().cross(u);
    let mut v = Vec::with_capacity(24);
    let mut idx = Vec::with_capacity(36);
    let mut quad = |mut q: [Vec3; 4]| {
        let mut n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero();
        if n.dot(q[0] - centre) < 0.0 {
            n = -n;
            q.reverse();
        }
        let b = v.len() as u32;
        for p in q {
            v.push(Vertex {
                pos: (p - centre).to_array(),
                normal: n.to_array(),
                uv: [(p - centre).dot(u), (p - centre).dot(across)],
            });
        }
        idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    };
    quad(face);
    quad(face.map(|p| p + depth));
    for i in 0..4 {
        let (a, b) = (face[i], face[(i + 1) % 4]);
        quad([a, b, b + depth, a + depth]);
    }
    let mesh = scene.add_mesh(&ClusterMesh::build(&[Part {
        vertices: &v,
        indices: &idx,
        material: mat,
    }]));
    scene.add_instance(mesh, Affine3A::from_translation(at + centre));
}

// Level::band_walls offsets each run outwards. At a convex turn this
// pulls the backs of adjacent stones apart. Cap those turns with a pier.
fn wall_corners(scene: &mut Scene, l: &Level, block: usize) {
    use spellstorm::level::WallMesh;
    let mut previous = None;
    for w in &l.walls {
        let WallMesh::Box(size) = w.mesh else {
            continue;
        };
        // Only the main wall course. Its local X runs from b towards a.
        if w.mat != 0 || size.z != 0.8 {
            continue;
        }
        let along = -Vec3::from(w.xf.matrix3.x_axis).normalize();
        let mid = Vec3::from(w.xf.translation).with_y(0.0);
        let half = along * ((size.x - 0.35) * 0.5);
        let start = mid - half;
        let Some((end, tangent, height)) = previous.replace((mid + half, along, size.y)) else {
            continue;
        };
        let gap = end.distance(start);
        // Disconnected chains (especially the gate) stay open.
        if !(0.24..=0.93).contains(&gap) || along.dot(tangent) > 0.94 {
            continue;
        }
        let foot = (start + end) * 0.5;
        let p = Vec2::new(foot.x, foot.z);
        if l.path_dist(p) < PATH_W * 0.5 + 0.85 {
            continue;
        }
        let dir = along + tangent;
        let rot = Quat::from_rotation_y((-dir.z).atan2(dir.x));
        let h = height.min(size.y) + 0.17;
        let width = gap + 0.39;
        for (y, scale) in [
            (h * 0.5, Vec3::new(width, h, 1.04)),
            (h + 0.08, Vec3::new(width + 0.15, 0.16, 1.2)),
        ] {
            scene.add_instance(
                block,
                Affine3A::from_scale_rotation_translation(scale, rot, foot + Vec3::Y * y),
            );
        }
    }
}

pub fn build(scene: &mut Scene, l: &Level, stone: u32) {
    let gate = l.gate_at();
    let ashlar = cube(scene, stone);
    if l.corridor {
        wall_corners(scene, l, ashlar);
    }
    for side in [-1.0, 1.0] {
        let foot = gate + Vec3::X * (side * 2.08);
        for i in 0..6 {
            block(
                scene,
                ashlar,
                foot + Vec3::Y * (0.21 + i as f32 * 0.42),
                Vec3::new(0.94, 0.412, 1.08 + 0.04 * (i % 2) as f32),
            );
        }
        for y in [0.16, 2.61] {
            block(
                scene,
                ashlar,
                foot + Vec3::Y * y,
                Vec3::new(1.21, 0.30, 1.38),
            );
        }
        for i in 0..4 {
            block(
                scene,
                ashlar,
                foot + Vec3::new(side * 1.30, 0.24 + 0.48 * i as f32, 0.0),
                Vec3::new(1.61, 0.47, 1.28),
            );
        }
    }
    let step = std::f32::consts::PI / 15.0;
    for i in 0..15 {
        let a = Vec2::from_angle(step * i as f32 + 0.003);
        let b = Vec2::from_angle(step * (i + 1) as f32 - 0.003);
        let (inner, outer, z) = if i == 7 {
            (1.48, 2.76, 0.72)
        } else {
            (1.65, 2.5, 0.53)
        };
        prism(
            scene,
            stone,
            [a * inner, a * outer, b * outer, b * inner].map(|p| p.extend(z)),
            Vec3::NEG_Z * (2.0 * z),
            gate + Vec3::Y * 2.74,
        );
    }
    for i in -1..=1 {
        for j in 0..3 {
            block(
                scene,
                ashlar,
                gate + Vec3::new(i as f32, -0.05, 0.26 + 0.62 * j as f32),
                Vec3::new(0.984, 0.14, 0.606),
            );
        }
    }
    if l.isles.is_empty() {
        return;
    }
    let deck = scene.add_material(Material {
        tint: [0.118, 0.079, 0.053],
        layer: crate::look::surface_layer(crate::look::TIMBER, 0),
        roughness: 0.85,
        flags: SURFACE,
        scale: 1.0,
        metal: 0.0,
    });
    let wood = plain(scene, [0.077, 0.049, 0.031], 0.88);
    let post = cube(scene, wood);
    let band = plain(scene, [0.032, 0.026, 0.023], 0.48);
    let iron = cube(scene, band);
    let hemp = plain(scene, [0.17, 0.108, 0.065], 0.94);
    let rope = cube(scene, hemp);
    // Share cross sections between boards so the two edges follow bends together.
    let count = (l.length() / 0.39).ceil() as usize;
    let station = |i: usize| {
        let s = i as f32 * l.length() / count.max(1) as f32;
        let c = l.point_at(s);
        let normal = (l.point_at(s + 0.85) - l.point_at(s - 0.85))
            .normalize_or_zero()
            .perp()
            * PATH_W
            * 0.5;
        let wet = [c, c - normal, c + normal]
            .iter()
            .any(|&p| l.shore(p) > -0.4);
        (c - normal, c + normal, wet)
    };
    let mut prev = station(0);
    for i in 1..=count {
        let next = station(i);
        if prev.2 || next.2 {
            let y = 0.052 + 0.004 * (i % 3) as f32;
            let edge = |a: Vec2, b: Vec2| {
                let p = a.lerp(b, 0.018);
                Vec3::new(p.x, y, p.y)
            };
            prism(
                scene,
                deck,
                [
                    edge(prev.0, next.0),
                    edge(prev.1, next.1),
                    edge(next.1, prev.1),
                    edge(next.0, prev.0),
                ],
                Vec3::NEG_Y * 0.105,
                Vec3::ZERO,
            );
        }
        prev = next;
    }
    let mut last = [None::<Vec3>; 2];
    let posts = l.deco.iter().filter_map(|d| match d {
        Deco::Post(p) => Some(*p),
        _ => None,
    });
    for (i, p) in posts.enumerate() {
        block(
            scene,
            post,
            p + Vec3::Y * 0.12,
            Vec3::new(0.145, 0.79, 0.145),
        );
        let end = p + Vec3::Y * 0.39;
        block(scene, iron, end, Vec3::new(0.162, 0.088, 0.162));
        if let Some(start) = last[i % 2].replace(end).filter(|a| a.distance(end) < 2.55) {
            let mut a = start;
            for k in 1..=4 {
                let t = k as f32 * 0.25;
                let b = start.lerp(end, t) - Vec3::Y * (0.48 * t * (1.0 - t));
                let d = b - a;
                scene.add_instance(
                    rope,
                    Affine3A::from_scale_rotation_translation(
                        Vec3::new(0.035, d.length() + 0.01, 0.035),
                        Quat::from_rotation_arc(Vec3::Y, d.normalize()),
                        (a + b) * 0.5,
                    ),
                );
                a = b;
            }
        }
    }
}

// Short clumps on exposed banks, including the shoulders of landings.
// A separate stream keeps level generation and replay seeds untouched.
pub fn shoreline(
    l: &Level,
    seed: u64,
    reeds: usize,
    rocks: usize,
    mut place: impl FnMut(&str, Affine3A),
) {
    use spellstorm::rng::{Pcg, Rand};
    let mut rng = Pcg::new(seed);
    let biome = l.biome();
    for island in &l.isles {
        let centre = Vec2::new(island.x, island.y);
        let radii = Vec2::new(island.z, island.w);
        let count = radii.max_element().ceil() as usize;
        for i in 0..count {
            let angle = (i as f32 + rng.f()) * std::f32::consts::TAU / count as f32;
            let dir = Vec2::from_angle(angle);
            let bank = centre + dir * radii;
            if l.shore(bank) < -0.3 {
                continue;
            }
            for j in 0..rng.int(2, 4) {
                let p = bank + dir.perp() * rng.range(-0.88, 0.88) + dir * rng.range(-0.4, 0.23);
                if l.path_dist(p) < PATH_W * 0.5 + 0.56 || l.shore(p) < -0.78 {
                    continue;
                }
                let (kind, variants, scale) = if j == 0 {
                    ("rock", rocks, rng.range(0.31, 0.68))
                } else {
                    ("reeds", reeds, rng.range(0.46, 1.03))
                };
                if variants == 0 {
                    continue;
                }
                let name = format!("prop/{}/{}/{}", biome.id, kind, rng.pick(variants));
                let at = Affine3A::from_scale_rotation_translation(
                    Vec3::splat(scale),
                    Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU)),
                    Vec3::new(p.x, -0.04, p.y),
                );
                place(&name, at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_piers_leave_the_walkway_open() {
        let level = Level::build(0, 7);
        let mut scene = Scene::default();
        let stone = plain(&mut scene, [0.2; 3], 0.9);
        let mesh = cube(&mut scene, stone);
        wall_corners(&mut scene, &level, mesh);
        assert!(!scene.instances.is_empty());
        for pier in &scene.instances {
            let at = Vec2::new(pier.rows[0][3], pier.rows[2][3]);
            assert!(level.path_dist(at) > PATH_W * 0.5 + 0.8);
        }
    }

    #[test]
    fn wet_route_has_a_continuous_deck() {
        let biome = spellstorm::biome::biomes()
            .iter()
            .position(|b| b.isles)
            .unwrap();
        for seed in [7, 23] {
            let l = Level::build(biome, seed);
            let mut plants = 0;
            shoreline(&l, seed, 6, 6, |_, xf| {
                let p = xf.translation;
                assert!(l.path_dist(Vec2::new(p.x, p.z)) > PATH_W * 0.5);
                plants += 1;
            });
            assert!(plants > 0);
            let mut scene = Scene::default();
            let stone = plain(&mut scene, [0.2; 3], 0.9);
            build(&mut scene, &l, stone);
            let mut boards = vec![];
            for instance in &scene.instances {
                let [x, y, z] = instance.rows;
                assert!(instance.rows.iter().flatten().all(|v| v.is_finite()));
                // Only the planks are centred at the waterline.
                if y[3].abs() < 0.01 {
                    boards.push(Vec2::new(x[3], z[3]));
                }
            }
            assert!(!boards.is_empty());
            for i in 0..(l.length() * 10.0) as usize {
                let p = l.point_at(i as f32 * 0.1);
                if l.shore(p) > 0.0 {
                    assert!(
                        boards.iter().any(|b| b.distance(p) < 0.21),
                        "uncovered at {p:?}"
                    );
                }
            }
        }
    }
}
