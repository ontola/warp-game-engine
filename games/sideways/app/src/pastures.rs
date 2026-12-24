//! Short timber boundaries on open farmland. One static mesh for the stage.
use super::roadside_model::{Model, thin_plantings};
use crate::roadside_crowds::Ground;
use gdcompat::{Pcg, math::v3};
use glam::{Affine3A, Vec2, Vec3, Vec3Swizzles};
use render::{
    Scene,
    cluster::Vertex,
    scene::{GeometryCategory, Material},
};
use sideways::{
    countryside::Kind,
    stage::{STEP, Stage},
    surfaces::Surface,
};

const LIMIT: usize = 10;

struct Fence {
    posts: Vec<Vec3>,
    front: Vec3,
    gate: Option<usize>,
}

fn soil(stage: &Stage, ground: &Ground<'_>, p: Vec2) -> Option<Vec3> {
    let at = stage.locate(v3(p.x, 0., p.y), -1);
    if at.index < 0
        || at.along < 52.
        || at.along > stage.finish - 52.
        || stage.road_surface_at(at.along) != Surface::Asphalt
        || at.offset.abs() < stage.width_at(at.along) + 8.7
        || stage.ledges[at.index as usize].abs() > 0.05
        || stage.rivers.iter().any(|r| (at.along - r.cross as f64 * STEP).abs() < 22.)
        || !ground.clear(p)
        || [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y].iter().any(|d| !ground.clear(p + *d * 0.28))
    {
        return None;
    }
    for l in &stage.landmarks {
        let rel = v3(p.x, 0., p.y) - l.base;
        // Keep a clear approach from the road to the front of the barn.
        if l.occupies(p.x, p.y, 1.05)
            || (l.kind == Kind::Barn
                && rel.dot(l.back) < 0.
                && (rel.x * l.back.z - rel.z * l.back.x).abs() < 3.4)
        {
            return None;
        }
    }
    let y = ground.height(p)?;
    if (y - at.height as f32).abs() > 2.5 || stage.water_level(p.x as f64, p.y as f64) > y as f64 - 0.65 {
        return None;
    }
    Some(Vec3::new(p.x, y, p.y))
}

fn fences(stage: &Stage, ground: &Ground<'_>) -> Vec<Fence> {
    let mut runs = Vec::new();
    let mut rng = Pcg::new(stage.detail_seed as u32 as u64 ^ 0x3279_7112);
    let mut at = 56.;
    while at < stage.finish - 56. {
        let s = at;
        at += 6.;
        if stage.road_surface_at(s) != Surface::Asphalt {
            continue;
        }
        let p = stage.point_at(s);
        let d = stage.dir_at(s);
        let along = Vec2::new(d.x, d.z).normalize();
        let sign = if rng.randf() < 0.5 { -1.0f32 } else { 1. };
        for side in [sign, -sign] {
            let out = along.perp() * side;
            let start =
                Vec2::new(p.x, p.z) + out * (stage.width_at(s) as f32 + rng.randf_range_f32(9.6, 12.4));
            let Some(first) = soil(stage, ground, start) else { continue };
            let mut posts = vec![first];
            let spacing = rng.randf_range_f32(2.85, 3.55);
            let bays = rng.randi_range(5, 8);
            let turn = rng.randf() < 0.42;
            // End some runs with a short return across the field. Check
            // intermediate points too, so no rail cuts into a bank or bale.
            for i in 0..bays {
                let prev = *posts.last().unwrap();
                let dir = if turn && i >= bays - 2 { (out + along * 0.18).normalize() } else { along };
                let q = prev.xz() + dir * spacing;
                let Some(next) = soil(stage, ground, q) else {
                    break;
                };
                if (next.y - prev.y).abs() > 0.76
                    || (1..5).any(|k| {
                        let mid = prev.lerp(next, k as f32 / 5.);
                        soil(stage, ground, mid.xz()).is_none_or(|v| (v.y - mid.y).abs() > 0.27)
                    })
                {
                    break;
                }
                posts.push(next);
            }
            if posts.len() < 5 {
                continue;
            }
            let gate = if runs.is_empty() || rng.randf() < 0.34 {
                (1..posts.len() - 2).min_by(|&a, &b| {
                    let rise = |k: usize| (posts[k + 1].y - posts[k].y).abs();
                    rise(a).total_cmp(&rise(b))
                })
            } else {
                None
            };
            at += spacing as f64 * posts.len() as f64 + rng.randf_range(14., 31.);
            runs.push(Fence { posts, front: Vec3::new(-out.x, 0., -out.y), gate });
            break;
        }
    }
    thin_plantings(&mut runs, LIMIT);
    runs
}

struct Timber {
    boards: [u32; 3],
    cut: u32,
    iron: u32,
}

/// Orient each piece along the actual grade. The sun-bleached upper
/// edge and a tapered streak on the grain side survive at driving scale.
fn beam(model: &mut Model, wood: &Timber, color: u32, a: Vec3, b: Vec3, front: Vec3, size: [f32; 2]) {
    let x = b - a;
    let y = front.cross(x).normalize() * size[0] * 0.5;
    let z = x.cross(y).normalize() * size[1] * 0.5;
    let mut face = |mat, p: [Vec3; 4]| {
        let part = model.paint(mat);
        let first = part.vertices.len() as u32;
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize().to_array();
        part.vertices.extend(p.map(|pos| Vertex { pos: pos.to_array(), normal, uv: [0.; 2] }));
        part.indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    };
    let exposed = if color == wood.iron { color } else { wood.cut };
    for sign in [-1.0f32, 1.] {
        let u = y * sign;
        let v = z * sign;
        face(color, [a - u + v, b - u + v, b + u + v, a + u + v]);
        face(if u.y > 0.01 { exposed } else { color }, [a + u + v, b + u + v, b + u - v, a + u - v]);
    }
    face(color, [a - y - z, a - y + z, a + y + z, a + y - z]);
    face(if x.y > 0.6 { exposed } else { color }, [b - y - z, b + y - z, b + y + z, b - y + z]);
    if color != wood.iron && x.length_squared() > 4. {
        // Different splits in each plank, fixed in world space.
        let grain = (a.x * 0.37 + a.z * 0.46 + a.y * 5.7).sin();
        let r = a + z * 1.05 + y * (grain * 0.39);
        face(
            wood.cut,
            [
                r + x * (0.17 + grain * 0.12) - y * 0.47,
                r + x * (0.63 + grain * 0.12) - y * 0.38,
                r + x * (0.84 + grain * 0.12) - y * 0.30,
                r + x * (0.25 + grain * 0.12) - y * 0.16,
            ],
        );
    }
}

fn joinery(model: &mut Model, wood: &Timber, run: &Fence, rng: &mut Pcg) {
    let up = Vec3::Y;
    for (i, &p) in run.posts.iter().enumerate() {
        let jamb = run.gate.is_some_and(|k| i == k || i == k + 1);
        let width = if jamb { 0.21 } else { 0.156 };
        let height = if jamb { 1.56 } else { rng.randf_range_f32(1.33, 1.48) };
        let tilt = run.front * rng.randf_range_f32(-0.027, 0.027);
        beam(model, wood, wood.boards[0], p - up * 0.28, p + up * height + tilt, run.front, [width; 2]);
    }
    for (i, pair) in run.posts.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let tangent = (b - a).xz().normalize();
        let mut front = Vec3::new(-tangent.y, 0., tangent.x);
        if front.dot(run.front) < 0. {
            front = -front;
        }
        if run.gate == Some(i) {
            let (left, right) = (a.lerp(b, 0.062), a.lerp(b, 0.938));
            for h in [0.42f32, 0.83, 1.24] {
                beam(model, wood, wood.boards[2], left + up * h, right + up * h, front, [0.129, 0.07]);
            }
            for base in [left, right] {
                let pole = base + front * 0.068;
                beam(model, wood, wood.boards[1], pole + up * 0.34, pole + up * 1.32, front, [0.15, 0.085]);
            }
            beam(
                model,
                wood,
                wood.boards[1],
                left + up * 0.42 + front * 0.071,
                right + up * 1.24 + front * 0.071,
                front,
                [0.119, 0.057],
            );
            for h in [0.42f32, 1.24] {
                let mount = up * h + front * 0.121;
                beam(model, wood, wood.iron, a + mount, a.lerp(b, 0.21) + mount, front, [0.067, 0.04]);
            }
        } else {
            for h in [0.68f32, 1.17] {
                let offset = front * 0.09 + up * h;
                let board = wood.boards[rng.randi_range(0, 2) as usize];
                beam(model, wood, board, a + offset, b + offset, front, [0.148, 0.076]);
            }
        }
    }
}

pub(super) fn append(scene: &mut Scene, stage: &Stage, ground: &Ground<'_>, names: &mut Vec<String>) {
    let runs = fences(stage, ground);
    if runs.is_empty() {
        return;
    }
    let [oak, ash, pine, cut, iron] = [
        [0.154, 0.106, 0.067],
        [0.253, 0.190, 0.128],
        [0.33, 0.276, 0.192],
        [0.407, 0.332, 0.232],
        [0.04, 0.034, 0.024],
    ]
    .map(|tint| {
        scene.add_material(Material { tint, roughness: 0.87, metal: 0., flags: 0, layer: -1, scale: 1. })
    });
    let wood = Timber { boards: [oak, ash, pine], cut, iron };
    let mut model = Model::default();
    let mut rng = Pcg::new(197);
    for run in &runs {
        joinery(&mut model, &wood, run, &mut rng);
    }
    let mesh = scene.add_mesh(&model.mesh());
    scene.add_classified_instance(mesh, Affine3A::IDENTITY, GeometryCategory::Structures);
    names.push("weathered paddock fences".into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use sideways::{
        builder,
        stage::{CHUNK, RUNOUT},
    };

    #[test]
    fn pasture_gates_clear_the_road_and_follow_the_bank() {
        let mut rng = Pcg::new(1);
        rng.next_u32();
        let stage = Stage::generate(&mut rng, 1000. + RUNOUT);
        let chunks: Vec<_> = builder::chunk_cells(&stage)
            .into_iter()
            .filter(|&(x, z)| {
                stage.points.iter().enumerate().step_by(4).any(|(i, p)| {
                    stage.road_surface_at(i as f64 * STEP) == Surface::Asphalt
                        && (p.x - (x as f32 + 0.5) * CHUNK as f32).abs() < 64.
                        && (p.z - (z as f32 + 0.5) * CHUNK as f32).abs() < 64.
                })
            })
            .map(|cell| builder::terrain_chunk(&stage, cell))
            .collect();
        let ground = Ground::new(&chunks, &[], &[]);
        let runs = fences(&stage, &ground);
        assert!((1..=LIMIT).contains(&runs.len()));
        assert!(runs.iter().any(|r| r.gate.is_some()));
        for r in &runs {
            assert!((5..=9).contains(&r.posts.len()));
            for &post in &r.posts {
                let pose = stage.locate(v3(post.x, post.y, post.z), -1);
                assert!(pose.offset.abs() > stage.width_at(pose.along) + 6.);
                assert_eq!(ground.height(post.xz()), Some(post.y));
            }
        }
        let mut scene = Scene::default();
        let mut names = Vec::new();
        append(&mut scene, &stage, &ground, &mut names);
        assert_eq!(scene.instances.len(), 1);
        assert_eq!(scene.meshes.len(), 1);
        assert!(scene.tris.len() < 6000);
        for v in &scene.vertices {
            let [x, y, z] = v.pos;
            let near = stage.locate(v3(x, y, z), -1);
            assert!((50.0..stage.finish - 50.).contains(&near.along));
            assert!(near.offset.abs() >= stage.width_at(near.along) + 8.);
            assert!(ground.clear(Vec2::new(x, z)));
            assert!(stage.landmarks.iter().all(|l| !l.occupies(x, z, 0.5)));
            assert!(Vec3::from(v.normal).is_normalized());
        }
    }
}
