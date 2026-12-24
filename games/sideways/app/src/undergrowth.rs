//! Small colonies in the light between the tree line and the logging road.
//! Three shared meshes, built once. The stage and the race RNG are read-only.
use super::roadside_model::Model;
use crate::roadside_crowds::Ground;
use gdcompat::{Pcg, math::v3};
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::{
    Scene,
    cluster::Vertex,
    primitives::Primitive,
    scene::{GeometryCategory, Material, THIN_FOLIAGE, TWO_SIDED},
};
use sideways::{
    stage::{STEP, Stage},
    surfaces::Surface,
};

const LIMIT: usize = 240;

// Broad leaves carry 0..1 UVs so the renderer can add filtered veins.
fn quad(part: &mut Primitive, positions: [Vec3; 4], uv: [[f32; 2]; 4]) {
    let first = part.vertices.len() as u32;
    let [a, b, c, d] = positions;
    let normal = (c - a).cross(d - b).normalize_or(Vec3::Y).to_array();
    part.vertices
        .extend(positions.into_iter().zip(uv).map(|(p, uv)| Vertex {
            pos: p.to_array(),
            normal,
            uv,
        }));
    part.indices
        .extend([first, first + 1, first + 2, first, first + 2, first + 3]);
}

fn fern(colors: [u32; 3], upright: bool) -> Model {
    let mut model = Model::default();
    let mut rng = Pcg::new(if upright { 223 } else { 431 });
    for i in 0..7 {
        let angle = i as f32 * 2.40 + rng.randf_range_f32(-0.2, 0.2);
        let out = Vec3::new(angle.cos(), 0., angle.sin());
        let side = out.cross(Vec3::Y);
        let age = i as f32 / 6.;
        let height = (0.95 - 0.21 * age) * rng.randf_range_f32(0.9, 1.12);
        let reach = (0.28 + 0.58 * age) * if upright { 0.72 } else { 1. };
        let curl = rng.randf_range_f32(-0.12, 0.12);
        let at = |t: f32| {
            out * (reach * t * (0.39 + 0.61 * t))
                + side * (curl * t * t)
                + Vec3::Y * (height * t * (1.71 - 0.71 * t) - age * 0.40 * t * t * t)
        };
        let mut start = 0.;
        for j in 0..9 {
            let end = 0.2 + j as f32 * 0.1;
            let a = at(start);
            let b = at(end);
            let w = side * (0.011 - 0.008 * start);
            quad(
                model.paint(colors[1]),
                [a - w, b - w, b + w, a + w],
                [[0., start], [0., end], [1., end], [1., start]],
            );
            start = end;
            if j == 0 {
                continue;
            }
            // Stagger opposite pinnae. The widening gaps and the downward
            // curl keep the saw-tooth silhouette when seen against the sky.
            let forward = (b - a).normalize();
            let span = 0.18 * (1. - ((end - 0.43) * 1.58).powi(2));
            let tone = if i < 2 || j >= 7 {
                2
            } else if i > 4 {
                0
            } else {
                1
            };
            for sign in [-1.0f32, 1.] {
                let base = a.lerp(b, if sign > 0. { 0.34 } else { 0.10 });
                let leaf = (side * sign + forward * (0.40 + 0.48 * end))
                    * span
                    * rng.randf_range_f32(0.88, 1.10);
                let rib = base + leaf * 0.42 + Vec3::Y * (span * 0.10);
                let half = forward * (0.016 + 0.126 * span);
                quad(
                    model.paint(colors[tone]),
                    [
                        base,
                        rib - half,
                        base + leaf - Vec3::Y * (span * 0.16),
                        rib + half,
                    ],
                    [[0.5, 0.], [0., 0.42], [0.5, 1.], [1., 0.42]],
                );
            }
        }
    }
    model
}

fn rosette(colors: [u32; 3]) -> Model {
    let mut model = Model::default();
    for i in 0..8 {
        let angle = i as f32 * 2.40;
        let out = Vec3::new(angle.cos(), 0., angle.sin());
        let age = i as f32 / 7.;
        let side = out.cross(Vec3::Y);
        let at = |t: f32| {
            out * (t * (0.19 + 0.35 * age))
                + Vec3::Y * (t * (0.84 - 0.17 * age) - t * t * (0.31 + 0.22 * age))
        };
        let part = model.paint(
            colors[if i < 2 {
                2
            } else if i < 5 {
                1
            } else {
                0
            }],
        );
        let widths = [0.009f32, 0.064, 0.122, 0.092, 0.003];
        for sign in [-1.0f32, 1.] {
            let u = 0.5 + 0.5 * sign;
            let edge = |j: usize| {
                at(j as f32 * 0.25) + (side * sign - Vec3::Y * (0.27 + 0.13 * sign)) * widths[j]
            };
            for j in 0..4 {
                let t = j as f32 * 0.25;
                quad(
                    part,
                    [at(t), edge(j), edge(j + 1), at(t + 0.25)],
                    [[0.5, t], [u, t], [u, t + 0.25], [0.5, t + 0.25]],
                );
            }
        }
    }
    model
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Plant {
    kind: usize,
    root: Vec3,
    yaw: f32,
    scale: f32,
}

fn colonies(stage: &Stage, ground: &Ground<'_>) -> Vec<Plant> {
    let mut plants = Vec::new();
    let mut rng = Pcg::new(stage.detail_seed as u32 as u64 ^ 0x7ce0_fa13);
    let cover = stage
        .land
        .as_ref()
        .map_or(1., |land| land.ferns.min(land.trees));
    let mut at = 49.;
    while at < stage.finish - 45. {
        let along = at;
        at += rng.randf_range(11., 19.).max(stage.finish / 80.);
        if !matches!(
            stage.road_surface_at(along),
            Surface::Gravel | Surface::Dirt
        ) || stage.ledges[(along / STEP) as usize].abs() > 0.12
            || stage
                .rivers
                .iter()
                .any(|r| (r.cross as f64 * STEP - along).abs() < 22.)
            || rng.randf() >= cover
        {
            continue;
        }
        let road = stage.point_at(along);
        let d = stage.dir_at(along);
        let forward = Vec2::new(d.x, d.z).normalize();
        let choice = if rng.randf() < 0.5 { 1.0f32 } else { -1. };
        for sign in [choice, -choice] {
            let out = forward.perp() * sign;
            let verge = Vec2::new(road.x, road.z) + out * stage.width_at(along) as f32;
            // Probe the actual trunk and rock clearances behind the verge.
            // Wide gaps in the woods stay open. Avoid chevron clusters.
            if ![5.5f32, 7.5, 9.5, 11.5].into_iter().any(|depth| {
                [-2.0f32, 0., 2.]
                    .into_iter()
                    .any(|shift| !ground.clear(verge + out * depth + forward * shift))
            }) || stage.notes.iter().any(|n| {
                n.grade <= 3
                    && along > n.at - 4.
                    && along < n.end + 4.
                    && ((n.kind == "left" && sign > 0.) || (n.kind == "right" && sign < 0.))
            }) {
                continue;
            }
            let mut patch = Vec::with_capacity(8);
            let spacing = rng.randf_range_f32(0.78, 1.52);
            let drift = rng.randf_range_f32(-1.08, 1.08);
            for i in 0..8 {
                if matches!(i, 0 | 2 | 5 | 7) && rng.randf() < 0.26 {
                    continue;
                }
                let fern = i < 4;
                let distance = match i {
                    3 => rng.randf_range_f32(8.4, 10.2),
                    0..=2 => rng.randf_range_f32(2.58, 3.28),
                    _ => rng.randf_range_f32(1.72, 2.38),
                };
                let shift = if fern {
                    (i as f32 % 3. - 1.) * 1.12 * spacing
                } else {
                    (i as f32 - 5.5) * 0.89 * spacing + drift
                };
                let p =
                    verge + out * distance + forward * (shift + rng.randf_range_f32(-0.21, 0.21));
                let Some(y) = ground.height(p) else { continue };
                let near = stage.locate(v3(p.x, y, p.y), -1);
                let edge = near.offset.abs() - stage.width_at(near.along);
                if near.index < 0
                    || edge < 1.53
                    || (3.45..8.).contains(&edge)
                    || !ground.clear(p)
                    || (y - near.height as f32).abs() > 1.1
                    || stage.landmarks.iter().any(|l| l.occupies(p.x, p.y, 1.))
                    || stage.water_level(p.x as f64, p.y as f64) > y as f64 - 0.45
                    || [out, -out, forward, -forward].iter().any(|dir| {
                        ground
                            .height(p + *dir * 0.48)
                            .is_none_or(|h| (h - y).abs() > 0.23)
                    })
                {
                    continue;
                }
                let kind = if !fern {
                    2
                } else if i == 3 {
                    1
                } else {
                    rng.next_u32() as usize % 2
                };
                let scale = if i == 3 {
                    1.28
                } else {
                    rng.randf_range_f32(0.90, 1.29)
                };
                patch.push(Plant {
                    kind,
                    root: Vec3::new(p.x, y - 0.018, p.y),
                    yaw: rng.randf() * std::f32::consts::TAU,
                    scale: scale * stage.vegetation.grass_scale(),
                });
            }
            if patch.len() >= 4 && patch.iter().any(|p| p.kind < 2) {
                plants.extend(patch);
                break;
            }
        }
    }
    super::roadside_model::thin_plantings(&mut plants, LIMIT);
    plants
}

pub(super) fn append(
    scene: &mut Scene,
    stage: &Stage,
    ground: &Ground<'_>,
    names: &mut Vec<String>,
) {
    let plants = colonies(stage, ground);
    if plants.is_empty() {
        return;
    }
    let season = Vec3::from(stage.vegetation.grass_tint());
    let colors = [
        [0.024, 0.115, 0.036],
        [0.067, 0.228, 0.040],
        [0.175, 0.348, 0.048],
    ]
    .map(|tint| {
        scene.add_material(Material {
            tint: (Vec3::from(tint) * season).to_array(),
            layer: -1,
            flags: TWO_SIDED | THIN_FOLIAGE,
            roughness: 0.64,
            metal: 0.88,
            scale: 1.,
        })
    });
    let ids = [fern(colors, false), fern(colors, true), rosette(colors)]
        .map(|m| scene.add_mesh(&m.mesh()));
    names.extend(["woodland fern", "upright fern", "woodland rosette"].map(str::to_owned));
    for p in plants {
        let xf = Affine3A::from_scale_rotation_translation(
            Vec3::splat(p.scale),
            Quat::from_rotation_y(p.yaw),
            p.root,
        );
        scene.add_classified_instance(ids[p.kind], xf, GeometryCategory::Grass);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sideways::{
        builder,
        stage::{CHUNK, RUNOUT},
    };

    #[test]
    fn shared_leaf_geometry_and_rooted_woodland_patches() {
        let colors = [0, 1, 2];
        for model in [fern(colors, false), fern(colors, true), rosette(colors)] {
            let triangles: usize = model.0.iter().map(|p| p.indices.len() / 3).sum();
            assert!((100..=350).contains(&triangles));
            for part in model.0 {
                for v in part.vertices {
                    assert!(Vec3::from(v.normal).is_normalized());
                    assert!(v.uv.iter().all(|u| (0.0..=1.0).contains(u)));
                    assert!(Vec3::from(v.pos).length() < 1.45);
                }
            }
        }
        let mut rng = Pcg::new(1);
        rng.next_u32();
        let stage = Stage::generate(&mut rng, 1000. + RUNOUT);
        let chunks: Vec<_> = builder::chunk_cells(&stage)
            .into_iter()
            .filter(|&(x, z)| {
                stage.points.iter().step_by(5).any(|p| {
                    (p.x - (x as f32 + 0.5) * CHUNK as f32).abs() < 55.
                        && (p.z - (z as f32 + 0.5) * CHUNK as f32).abs() < 55.
                })
            })
            .map(|cell| builder::terrain_chunk(&stage, cell))
            .collect();
        let ground = Ground::new(&chunks, &[], &[]);
        let plants = colonies(&stage, &ground);
        assert_eq!(plants, colonies(&stage, &ground));
        assert!((8..=LIMIT).contains(&plants.len()));
        assert!(plants.iter().any(|p| p.kind == 2));
        // The vehicle pressure solver receives a contiguous set of local
        // root transforms. It can bend even one frond cluster independently.
        let mut scene = Scene::default();
        let mut names = Vec::new();
        append(&mut scene, &stage, &ground, &mut names);
        assert_eq!(scene.meshes.len(), 3);
        assert_eq!(scene.instances.len(), plants.len());
        for (instance, plant) in scene.instances.iter().zip(&plants) {
            assert_eq!(instance.rows.map(|row| row[3]), plant.root.to_array());
        }
        let mut pressure = render::meadow::TuftPressure::new(&scene, 0..plants.len());
        let index = plants.iter().position(|p| p.kind < 2).unwrap();
        let rest = scene.instances[index].rows;
        let contact = render::meadow::Footprint {
            id: 1,
            center: plants[index].root,
            forward: Vec2::X,
            half_extent: Vec2::new(0.92, 1.9),
        };
        let changed = pressure.update(&mut scene, 1., &[contact]).unwrap();
        assert!(changed.iter().any(|r| r.contains(&index)));
        let bent = scene.instances[index].rows;
        assert!(bent[1][1] < rest[1][1] * 0.3);
        assert_eq!(bent.map(|row| row[3]), rest.map(|row| row[3]));
        pressure.update(&mut scene, 2.3, &[]).unwrap();
        assert_eq!(scene.instances[index].rows, rest);
        for plant in plants {
            let p = plant.root;
            let xz = Vec2::new(p.x, p.z);
            assert!(ground.clear(xz));
            assert!((ground.height(xz).unwrap() - p.y - 0.018).abs() < 1e-4);
            let near = stage.locate(v3(p.x, p.y, p.z), -1);
            assert!(near.offset.abs() > stage.width_at(near.along) + 1.5);
        }
    }
}
