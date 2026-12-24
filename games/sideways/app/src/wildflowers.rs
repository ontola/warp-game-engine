//! Sun-loving meadow flowers. Each instance is a rooted bunch, so the
//! whole plant bends with the same footprint and recovery as nearby grass.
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
use sideways::{stage::Stage, surfaces::Surface, vegetation::Season};
use std::f32::consts::TAU;

const LIMIT: usize = 840;

fn face(part: &mut Primitive, a: Vec3, b: Vec3, c: Vec3) {
    let first = part.vertices.len() as u32;
    let normal = (b - a).cross(c - a).normalize().to_array();
    part.vertices.extend([a, b, c].map(|p| Vertex {
        pos: p.to_array(),
        normal,
        uv: [0.5, 0.5],
    }));
    part.indices.extend([first, first + 1, first + 2]);
}

fn radial(angle: f32) -> Vec3 {
    Vec3::new(angle.cos(), 0., angle.sin())
}

// Tiny cupped heads, angled towards the light. The taller violet flower
// has a tapered whorl of offset florets with lighter buds at the tip.
fn bunch(kind: usize, green: u32, gold: u32, petals: u32, tips: u32) -> Model {
    let mut m = Model::default();
    let mut rng = Pcg::new(267 + kind as u64);
    for i in 0..if kind == 2 { 5 } else { 9 } {
        let angle = i as f32 * 2.4 + rng.randf_range_f32(-0.2, 0.2);
        let dir = radial(angle);
        let side = Vec3::Y.cross(dir);
        let reach = (i as f32).sqrt() * 0.098;
        let head = dir * reach + Vec3::Y * (rng.randf_range_f32(0.59, 0.88) - reach * 0.43);
        let root = dir * reach * 0.17;
        for axis in [side, dir] {
            let rib = axis * 0.005;
            face(m.paint(green), root - rib, root + rib, head + rib * 0.44);
            face(
                m.paint(green),
                root - rib,
                head + rib * 0.44,
                head - rib * 0.44,
            );
        }
        for j in 0..4 {
            let base = root.lerp(head, 0.18 + j as f32 * 0.17);
            let out = radial(angle + 2.4 * j as f32);
            let mid = base + out * 0.072 + Vec3::Y * 0.063;
            let width = out.cross(Vec3::Y) * 0.019;
            face(m.paint(green), base, mid + width, mid - width);
            face(
                m.paint(green),
                mid - width,
                mid + width,
                mid + out * 0.068 + Vec3::Y * 0.027,
            );
        }
        if kind == 2 {
            for k in 0..15 {
                let t = k as f32 / 15.;
                let stem = head + Vec3::Y * (0.22 * t);
                let ray = radial(angle + k as f32 * 2.4) * (0.054 - t * 0.034);
                let w = ray.cross(Vec3::Y) * 0.57;
                let tip = stem + ray + Vec3::Y * 0.037;
                let cluster = m.paint(if k > 10 { tips } else { petals });
                face(cluster, stem, tip - w, tip + w);
                face(cluster, tip + w, tip - w, stem + Vec3::Y * 0.05);
            }
        } else {
            let tilt = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + dir * 0.58).normalize());
            for k in 0..7 {
                let axis = tilt * radial(k as f32 * TAU / 7.);
                // A folded petal catches light at the rim even when the
                // driver sees the flower edge-on through taller blades.
                let up = tilt * Vec3::Y;
                let rim = head + axis * 0.045 + up * 0.012;
                let half = axis.cross(up) * 0.020;
                let tip = head + axis * 0.059 + up * 0.018;
                face(m.paint(petals), head, rim + half, rim - half);
                face(m.paint(petals), rim - half, rim + half, tip);
            }
            let center = head + tilt * Vec3::Y * 0.009;
            let disk = [0., TAU / 3., 2. * TAU / 3.].map(|a| center + tilt * radial(a) * 0.021);
            face(m.paint(gold), disk[0], disk[2], disk[1]);
        }
    }
    m
}

#[derive(Debug, PartialEq)]
struct Plant {
    kind: usize,
    root: Vec3,
    yaw: f32,
    scale: f32,
}

fn scatter(stage: &Stage, ground: &Ground<'_>) -> Vec<Plant> {
    let mut plants = Vec::new();
    let cover = stage.land.as_ref().map_or(1., |l| l.grass);
    let growth = stage.vegetation.grass_scale();
    if cover < 0.05 || stage.vegetation.season == Season::Winter {
        return plants;
    }
    let mut rng = Pcg::new(stage.detail_seed as u32 as u64 ^ 0x7d12_ed6a);
    let mut along = 22.;
    while along < stage.finish - 12. {
        let s = along;
        along += rng.randf_range(14., 32.).max(stage.finish / 170.);
        let field = stage.road_surface_at(s) == Surface::Asphalt;
        if rng.randf() > cover * if field { 0.96 } else { 0.42 } {
            continue;
        }
        let bloom = if stage.vegetation.season == Season::Autumn {
            1
        } else {
            (rng.next_u32() % 3) as usize
        };
        let center = stage.point_at(s);
        let d = stage.dir_at(s);
        let dir = Vec2::new(d.x, d.z).normalize();
        let out = dir.perp() * if rng.randf() < 0.5 { -1. } else { 1. };
        let edge = Vec2::new(center.x, center.z) + out * stage.width_at(s) as f32;
        // Prefer sunny openings and leave the shaded edge to the ferns.
        if !ground.clear(edge + out * 4.) || !ground.clear(edge + out * 6.) {
            continue;
        }
        let length = rng.randf_range_f32(3.2, 9.5);
        let drift = rng.randf_range_f32(-0.8, 0.8);
        let count = if field { 22 } else { 12 };
        for k in 0..count {
            let t = rng.randf_range_f32(-1., 1.);
            let depth = 2.7 + t * drift + rng.randf_range_f32(-0.95, 1.4);
            let p = edge + dir * (t * length * 0.5) + out * depth;
            let Some(y) = ground.height(p) else { continue };
            let near = stage.locate(v3(p.x, y, p.y), -1);
            let clearance = near.offset.abs() - stage.width_at(near.along);
            if near.index < 0
                || !(1.52..4.65).contains(&clearance)
                || !ground.clear(p)
                || (y - near.height as f32).abs() > 0.9
                || stage.water_level(p.x as f64, p.y as f64) > y as f64 - 0.55
                || stage.landmarks.iter().any(|l| l.occupies(p.x, p.y, 0.5))
                || [out, -out, dir, -dir].iter().any(|a| {
                    ground
                        .height(p + *a * 0.32)
                        .is_none_or(|h| (h - y).abs() > 0.115)
                })
            {
                continue;
            }
            let scale = (0.74 + (clearance as f32 - 1.5) * 0.18).min(1.18);
            plants.push(Plant {
                root: Vec3::new(p.x, y - 0.026, p.y),
                yaw: rng.randf() * TAU,
                scale: growth * scale * rng.randf_range_f32(0.83, 1.3),
                kind: if k % 5 == 3 && bloom != 1 { 1 } else { bloom },
            });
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
    let plants = scatter(stage, ground);
    if plants.is_empty() {
        return;
    }
    let leaf =
        (Vec3::new(0.09, 0.22, 0.038) * Vec3::from(stage.vegetation.grass_tint())).to_array();
    let [green, gold, white, yellow, violet, tips] = [
        leaf,
        [0.81, 0.34, 0.018],
        [0.98, 0.92, 0.77],
        [0.95, 0.57, 0.032],
        [0.27, 0.115, 0.59],
        [0.64, 0.44, 0.82],
    ]
    .map(|tint| {
        scene.add_material(Material {
            tint,
            layer: -1,
            flags: TWO_SIDED | THIN_FOLIAGE,
            roughness: 0.72,
            metal: 0.58,
            scale: 1.,
        })
    });
    let meshes = [white, yellow, violet]
        .into_iter()
        .enumerate()
        .map(|(i, color)| scene.add_mesh(&bunch(i, green, gold, color, tips).mesh()))
        .collect::<Vec<_>>();
    names.extend(["meadow daisies", "golden buttercups", "violet lupines"].map(str::to_owned));
    for plant in plants {
        let xf = Affine3A::from_scale_rotation_translation(
            Vec3::splat(plant.scale),
            Quat::from_rotation_y(plant.yaw),
            plant.root,
        );
        scene.add_classified_instance(meshes[plant.kind], xf, GeometryCategory::Grass);
        scene.mark_no_shadow();
        scene.instances.last_mut().unwrap().flags |= render::scene::WIND_GRASS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sideways::builder;

    #[test]
    fn flower_groups_are_reproducible_on_dry_shoulders_and_rest_in_winter() {
        let mut rng = Pcg::new(1);
        rng.next_u32();
        let mut stage = Stage::generate(&mut rng, 1000. + sideways::stage::RUNOUT);
        let chunks: Vec<_> = builder::chunk_cells(&stage)
            .into_iter()
            .map(|cell| builder::terrain_chunk(&stage, cell))
            .collect();
        let ground = Ground::new(&chunks, &[], &[]);
        let plants = scatter(&stage, &ground);
        assert_eq!(plants, scatter(&stage, &ground));
        assert!((12..=LIMIT).contains(&plants.len()));
        for p in &plants {
            let pos = v3(p.root.x, p.root.y, p.root.z);
            let near = stage.locate(pos, -1);
            assert!(near.offset.abs() > stage.width_at(near.along) + 1.5);
            assert!(stage.water_level(pos.x as f64, pos.z as f64) < pos.y as f64);
        }
        stage.vegetation.season = Season::Winter;
        assert!(scatter(&stage, &ground).is_empty());
    }
}
