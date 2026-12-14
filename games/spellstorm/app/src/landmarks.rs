//! Small, reusable silhouettes. All dimensions in metres, local +Z faces the path.
use crate::office::plain;
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::{
    cluster::{ClusterMesh, Part, Vertex},
    scene::{Material, EMISSIVE},
    Scene,
};
use spellstorm::level::{Level, WallMesh};

pub(crate) mod dressing;

#[derive(Default)]
struct Shape {
    v: Vec<Vertex>,
    i: Vec<u32>,
}
impl Shape {
    // A tapered course between two horizontal rectangles.
    fn course(&mut self, a: Vec3, b: Vec3, foot: Vec2, crown: Vec2) {
        let corners = |c: Vec3, s: Vec2| {
            [(-1., 1.), (1., 1.), (1., -1.), (-1., -1.)]
                .map(|(x, z)| c + Vec3::new(x * s.x, 0., z * s.y) * 0.5)
        };
        let lo = corners(a, foot);
        let hi = corners(b, crown);
        let mut face = |q: [Vec3; 4]| {
            let normal = (q[1] - q[0]).cross(q[2] - q[0]).normalize().to_array();
            let k = self.v.len() as u32;
            self.v.extend(q.map(|p| Vertex {
                pos: p.to_array(),
                normal,
                uv: [0.; 2],
            }));
            self.i.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
        };
        face(hi);
        face([lo[3], lo[2], lo[1], lo[0]]);
        for j in 0..4 {
            let k = (j + 1) % 4;
            face([lo[j], lo[k], hi[k], hi[j]]);
        }
    }
    fn slab(&mut self, at: [f32; 3], size: [f32; 3]) {
        let a = Vec3::from(at);
        let width = Vec2::new(size[0], size[2]);
        self.course(a, a + Vec3::Y * size[1], width, width);
    }
}
fn mesh(scene: &mut Scene, parts: &[(&Shape, u32)]) -> usize {
    let parts: Vec<_> = parts
        .iter()
        .filter(|(s, _)| !s.v.is_empty())
        .map(|(s, m)| Part {
            vertices: &s.v,
            indices: &s.i,
            material: *m,
        })
        .collect();
    scene.add_mesh(&ClusterMesh::build(&parts))
}
fn luminous(scene: &mut Scene, tint: [f32; 3]) -> u32 {
    scene.add_material(Material {
        tint,
        layer: -1,
        flags: EMISSIVE,
        scale: 1.,
        roughness: 1.,
        metal: 0.,
    }) as u32
}

fn facade(scene: &mut Scene, stone: u32, id: &str) -> usize {
    let mut pier = Shape::default();
    let mut iron = Shape::default();
    let mut detail = Shape::default();
    let keep = id == "keep";
    let dark = plain(scene, [0.024, 0.019, 0.017], 0.72);
    for x in [-0.88, 0.88] {
        pier.slab([x, 0., 0.], [0.65, 0.38, 1.31]);
        pier.course(
            Vec3::new(x, 0.38, 0.),
            Vec3::new(x, 3.38, -0.17),
            Vec2::new(0.52, 1.21),
            Vec2::new(0.31, 0.77),
        );
        for y in [0.4, 2.38, 3.34] {
            pier.slab([x, y, -0.07], [0.59, 0.15, 1.15]);
        }
        pier.course(
            Vec3::new(x, 3.49, -0.12),
            Vec3::new(x, 4.32, -0.12),
            Vec2::splat(0.46),
            Vec2::splat(0.055),
        );
    }
    pier.slab([0., 0., -0.42], [1.68, 3.14, 0.47]);
    pier.course(
        Vec3::new(0., 3.14, -0.42),
        Vec3::new(0., 3.92, -0.42),
        Vec2::new(1.7, 0.48),
        Vec2::new(0.08, 0.48),
    );
    let accent = if keep {
        iron.slab([0., 3.08, 0.19], [1.58, 0.07, 0.09]);
        for j in -3i32..=3 {
            let x = j as f32 * 0.151;
            let y = 0.56 + 0.15 * (j.abs() as f32) + 0.085 * (j * 7).rem_euclid(5) as f32;
            detail.slab(
                [x, y, 0.22 + 0.034 * (j as f32 * 2.).sin()],
                [0.154, 3.1 - y, 0.072],
            );
        }
        pier.slab([0., 1.4, 0.31], [0.08, 1.26, 0.035]);
        pier.slab([0., 2.2, 0.31], [0.63, 0.08, 0.035]);
        plain(scene, [0.19, 0.012, 0.011], 1.)
    } else {
        for j in -1i32..=1 {
            let x = j as f32 * 0.398;
            let y = 2.86 - j.abs() as f32 * 0.4;
            for (s, z, w) in [(&mut iron, 0.115, 0.389), (&mut detail, 0.164, 0.233)] {
                s.slab([x, 0.86, z], [w, y - 0.86, 0.075]);
                s.course(
                    Vec3::new(x, y, z),
                    Vec3::new(x, y + w * 1.6, z),
                    Vec2::new(w, 0.075),
                    Vec2::new(0.012, 0.075),
                );
            }
        }
        for y in [1.32, 1.94, 2.44] {
            iron.slab([0., y, 0.217], [1.17, 0.058, 0.05]);
        }
        pier.slab([0., 0.74, 0.11], [1.52, 0.18, 0.55]);
        luminous(
            scene,
            if id == "chapel" {
                [0.73, 0.23, 0.043]
            } else {
                [0.31, 0.073, 0.013]
            },
        )
    };
    mesh(scene, &[(&pier, stone), (&iron, dark), (&detail, accent)])
}

fn outcrop(scene: &mut Scene, stone: u32, pit: bool) -> usize {
    let mut root = Shape::default();
    let mut tip = Shape::default();
    for (x, z, h, w) in [
        (-0.49, 0.05, 1.65, 0.45),
        (0., -0.27, 2.64, 0.69),
        (0.52, 0., 1.94, 0.54),
        (0.14, 0.36, 1.03, 0.41),
    ] {
        let a = Vec3::new(x, -0.2, z);
        let b = Vec3::new(x * 1.63, h, z * 1.52);
        let joint = a.lerp(b, if pit { 0.68 } else { 0.73 });
        root.course(a, joint, Vec2::splat(w), Vec2::splat(w * 0.79));
        let shoulder = Vec2::splat(w * 0.79);
        if pit {
            let fissure = joint + Vec3::Y * 0.066;
            tip.course(joint, fissure, shoulder, shoulder);
            root.course(
                fissure,
                b + Vec3::new(-w * 0.32, 0., 0.17),
                shoulder,
                Vec2::new(0.06, 0.12),
            );
        } else {
            tip.course(joint, b, shoulder, Vec2::splat(0.01));
        }
    }
    let accent = luminous(
        scene,
        if pit {
            [0.48, 0.057, 0.006]
        } else {
            [0.047, 0.32, 0.39]
        },
    );
    let shaft = if pit {
        stone
    } else {
        plain(scene, [0.07, 0.28, 0.33], 0.23)
    };
    mesh(scene, &[(&root, shaft), (&tip, accent)])
}

// Broken moorings emerge in the shallows, never across the bridge.
fn moorings(scene: &mut Scene, l: &Level) {
    let mut wood = Shape::default();
    let mut ties = Shape::default();
    for x in [-0.74, 0.74] {
        let post = Vec3::new(x, -0.2, 0.);
        wood.course(
            post,
            Vec3::new(x * 1.14, if x < 0. { 1.75 } else { 1.28 }, 0.),
            Vec2::splat(0.26),
            Vec2::splat(0.22),
        );
        for h in [0.72, 0.86] {
            ties.slab([x * 1.08, h, 0.], [0.306, 0.091, 0.31]);
        }
    }
    wood.slab([0., 0.47, 0.158], [2.25, 0.23, 0.12]);
    wood.slab([-0.43, 0.24, 0.16], [1.16, 0.15, 0.12]);
    let timber = plain(scene, [0.113, 0.071, 0.038], 0.84);
    let rope = plain(scene, [0.28, 0.196, 0.117], 1.);
    let pier = mesh(scene, &[(&wood, timber), (&ties, rope)]);
    let mut last = Vec2::splat(1e4);
    for isle in &l.isles {
        for dir in [Vec2::X, Vec2::NEG_X, Vec2::NEG_Y, Vec2::Y] {
            let at =
                Vec2::new(isle.x, isle.y) + dir * (Vec2::new(isle.z, isle.w) + Vec2::splat(0.62));
            if l.shore(at) < 0.31 || l.path_dist(at) < 3.0 || at.distance(last) < 4. {
                continue;
            }
            last = at;
            let turn = Quat::from_rotation_y(dir.x.atan2(dir.y) + 0.23)
                * Quat::from_rotation_z(dir.x * 0.19);
            scene.add_instance(
                pier,
                Affine3A::from_rotation_translation(turn, Vec3::new(at.x, 0., at.y)),
            );
        }
    }
}

pub fn build(scene: &mut Scene, l: &Level, stone: u32) {
    let id = l.biome().id;
    if !l.corridor && id != "isles" {
        return;
    }
    let rock = matches!(id, "pit" | "caves");
    let mesh = match id {
        "isles" => return moorings(scene, l),
        "chapel" | "catacombs" | "keep" => facade(scene, stone, id),
        "pit" | "caves" => outcrop(scene, stone, id == "pit"),
        _ => return,
    };
    let mut anchors = Vec::new();
    for w in &l.walls {
        if w.mat != 0 {
            continue;
        }
        match w.mesh {
            WallMesh::Box(size) if size.z == 0.8 && size.y > 1.52 => {}
            WallMesh::Crag(..) if rock => {}
            _ => continue,
        }
        let p = Vec2::new(w.xf.translation.x, w.xf.translation.z);
        let out = l.bound_out(p);
        // Keep tall details off the camera-facing cutaway and out of doorways.
        if out.y > 0.34
            || l.path_dist(p) < 3.4
            || anchors.iter().any(|a: &Vec2| p.distance_squared(*a) < 49.)
        {
            continue;
        }
        let at = p - out * (l.bound(p) + 0.04);
        if l.torches
            .iter()
            .any(|t| at.distance_squared(Vec2::new(t.x, t.z)) < 1.6)
        {
            continue;
        }
        anchors.push(p);
        let yaw = (-out.x).atan2(-out.y);
        let h = 0.86 + 0.17 * (p.x * 1.72 + p.y).sin();
        scene.add_instance(
            mesh,
            Affine3A::from_scale_rotation_translation(
                Vec3::new(1., h, 1.),
                Quat::from_rotation_y(yaw),
                Vec3::new(at.x, 0., at.y),
            ),
        );
    }
}

// Bake soft soil stains under scenery. These are ground wear, so breaking a
// prop can expose its footprint. One shared border sample between chunks.
const N: usize = 24;
pub fn ground(aux: &mut Vec<u32>, l: &Level, lo: Vec2, span: f32) {
    let mut tile = [[0u8; N + 4]; N + 1];
    let step = span / N as f32;
    let mut touched = false;
    let mut stamp = |at: Vec3, r: f32| {
        let p = Vec2::new(at.x, at.z) - lo;
        if p.min_element() < -r || p.max_element() > span + r {
            return;
        }
        let start = ((p - Vec2::splat(r)) / step)
            .ceil()
            .max(Vec2::ZERO)
            .as_uvec2();
        let end = ((p + Vec2::splat(r)) / step)
            .floor()
            .min(Vec2::splat(N as f32))
            .as_uvec2();
        for y in start.y..=end.y {
            for x in start.x..=end.x {
                let d = p.distance_squared(Vec2::new(x as f32, y as f32) * step) / (r * r);
                if d >= 1. {
                    continue;
                }
                let v = &mut tile[y as usize][x as usize];
                *v = (*v).max((255. * (1. - d) * (1. - d)) as u8);
                touched = true;
            }
        }
    };
    for p in &l.props {
        stamp(p.pos, (p.r * 1.6 + 0.46).clamp(0.65, 2.4));
    }
    for lamp in &l.lamps {
        stamp(lamp.pos, 0.68);
    }
    aux.push(touched as u32);
    if touched {
        for row in tile {
            aux.extend(
                row.chunks_exact(4)
                    .map(|p| u32::from_le_bytes(p.try_into().unwrap())),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn landmarks_stay_clear_of_routes() {
        for biome in 0..6 {
            let level = Level::build(biome, 7);
            let mut scene = Scene::default();
            let stone = plain(&mut scene, [0.15; 3], 1.);
            build(&mut scene, &level, stone);
            assert!(!scene.instances.is_empty(), "{biome}");
            assert_eq!(scene.meshes.len(), 1);
            for item in &scene.instances {
                let p = Vec2::new(item.rows[0][3], item.rows[2][3]);
                assert!(level.path_dist(p) > 2.5, "{biome} {p:?}");
            }
        }
    }

    #[test]
    fn wear_is_continuous_across_chunk_edges() {
        let mut l = Level::build(0, 7);
        l.props.clear();
        l.lamps.clear();
        l.lamps.push(spellstorm::level::Lamp {
            pos: Vec3::new(10., 0., 5.),
            yaw: 0.,
        });
        let tile = |x| {
            let mut aux = Vec::new();
            ground(&mut aux, &l, Vec2::new(x, 0.), 10.);
            aux
        };
        let (a, b) = (tile(0.), tile(10.));
        assert_eq!(tile(20.), vec![0]);
        assert_eq!(a.len(), 1 + 25 * 7);
        assert_eq!(a[1 + 12 * 7 + 6] & 255, 255);
        for y in 0..=24 {
            assert_eq!(a[1 + y * 7 + 6] & 255, b[1 + y * 7] & 255);
        }
    }
}
