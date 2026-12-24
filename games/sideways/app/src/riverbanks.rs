//! Drift gravel and rushes along the actual waterline. The 2 m terrain
//! triangles can put it a metre away from the nominal channel edge.
use super::{Model, paint};
use crate::roadside_crowds::Ground;
use gdcompat::{Pcg, math::v3};
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::{
    Scene,
    cluster::Vertex,
    primitives,
    scene::{Material, THIN_FOLIAGE, TWO_SIDED},
};
use sideways::stage::{RIVER_STEP, River, Stage};
use std::f32::consts::TAU;

struct Palette {
    gravel: [u32; 7],
    rush: [u32; 4],
    head: u32,
}

impl Palette {
    fn new(scene: &mut Scene) -> Self {
        Self {
            // Dark, slick pebbles in the wash, paler shingle higher up.
            gravel: [
                paint(scene, [0.038, 0.043, 0.047], 0.44),
                paint(scene, [0.084, 0.064, 0.049], 0.49),
                paint(scene, [0.075, 0.083, 0.085], 0.57),
                paint(scene, [0.119, 0.106, 0.084], 0.73),
                paint(scene, [0.149, 0.079, 0.042], 0.68),
                paint(scene, [0.168, 0.147, 0.103], 0.79),
                paint(scene, [0.192, 0.181, 0.165], 0.78),
            ],
            rush: [
                [0.063, 0.125, 0.026],
                [0.165, 0.233, 0.045],
                [0.35, 0.24, 0.077],
                [0.048, 0.107, 0.045],
            ]
            .map(|tint| {
                scene.add_material(Material {
                    tint,
                    layer: -1,
                    roughness: 0.79,
                    flags: TWO_SIDED | THIN_FOLIAGE,
                    scale: 1.,
                    metal: 0.,
                })
            }),
            head: paint(scene, [0.167, 0.072, 0.023], 0.83),
        }
    }
}

struct Shore {
    center: Vec2,
    along: Vec2,
    outward: Vec2,
    level: f32,
}

fn shoreline(r: &River, ground: &Ground<'_>, distance: f32, bank: f32) -> Option<Shore> {
    let station = (r.pts.len() / 2) as f32 + distance / RIVER_STEP as f32;
    let i = station.floor() as usize;
    if r.wet.get(i..=i + 1)?.contains(&0) {
        return None;
    }
    let [a, b] = [r.pts[i], r.pts[i + 1]].map(|p| Vec2::new(p.x, p.y));
    let q = a.lerp(b, station.fract());
    let along = (b - a).try_normalize()?;
    let outward = along.perp() * bank;
    let level = r.levels[i] + station.fract() * (r.levels[i + 1] - r.levels[i]);
    let mut wet = q;
    let mut dry = q + outward * (r.half as f32 + 0.55);
    if ground.height(wet)? > level || ground.height(dry)? < level {
        return None;
    }
    for _ in 0..7 {
        let middle = (wet + dry) * 0.5;
        if ground.height(middle)? < level {
            wet = middle;
        } else {
            dry = middle;
        }
    }
    Some(Shore {
        center: dry,
        along,
        outward,
        level,
    })
}

struct Site {
    at: Vec3,
    normal: Vec3,
    rise: f32,
}

fn site(stage: &Stage, ground: &Ground<'_>, p: Vec2, level: f32, radius: f32) -> Option<Site> {
    let y = ground.height(p)?;
    let rise = y - level;
    if !(-0.13..=0.36).contains(&rise) || !ground.clear(p) {
        return None;
    }
    let road = stage.locate(v3(p.x, y, p.y), -1);
    // Keep even the outermost blade past the 80 cm drivable shoulder.
    if road.index < 0 || road.offset.abs() - stage.width_at(road.along) < (1.05 + radius) as f64 {
        return None;
    }
    let slope = |d: Vec2| Some(ground.height(p - d)? - ground.height(p + d)?);
    let normal = Vec3::new(
        slope(Vec2::X * radius)?,
        2. * radius,
        slope(Vec2::Y * radius)?,
    )
    .normalize();
    if normal.y < 0.72 {
        return None;
    }
    Some(Site {
        at: Vec3::new(p.x, y, p.y),
        normal,
        rise,
    })
}

const SIDES: usize = 8;
const ROCK_VERTICES: usize = 2 * SIDES + 2;
const LEAVES: usize = 17;
const MAX_CROWN_TRIANGLES: usize = LEAVES * 5 + 16 + 30; // leaves, stem, seed head
const TRIANGLE_BUDGET: usize = 4500;

// Two uneven rims form a fractured edge and a worn bevel. The crown is
// offset towards the thicker end of the slab. The foot sits inside the bank.
fn pebble(m: &mut Model, colors: &Palette, s: Site, radius: f32, rng: &mut Pcg) {
    let colour = if s.rise < 0.05 {
        rng.randi_range(0, 3)
    } else {
        rng.randi_range(1, 6)
    };
    let mesh = m.paint(colors.gravel[colour as usize]);
    mesh.vertices.reserve(ROCK_VERTICES);
    mesh.indices.reserve(12 * SIDES);
    let first = mesh.vertices.len() as u32;
    let rot = Quat::from_rotation_arc(Vec3::Y, s.normal) * Quat::from_rotation_y(TAU * rng.randf());
    let size = radius
        * Vec3::new(
            1.,
            rng.randf_range_f32(0.30, 0.61),
            rng.randf_range_f32(0.46, 0.89),
        );
    let shift = rng.randf_range_f32(-0.26, 0.26);
    // Sink vertically under the sampled point even if a terrain diagonal
    // crosses the stone and the slope changes beneath it.
    mesh.vertices.push(Vertex {
        pos: (s.at - Vec3::Y * size.y).to_array(),
        normal: Vec3::NEG_Y.to_array(),
        uv: [0.; 2],
    });
    let mut add = |p: Vec3, n: Vec3| {
        mesh.vertices.push(Vertex {
            pos: (s.at + rot * (size * p)).to_array(),
            normal: (rot * n.normalize()).to_array(),
            uv: [0.; 2],
        })
    };
    add(
        Vec3::new(shift, 0.86, 0.06),
        Vec3::new(-shift * 0.58, 1., 0.06),
    );
    for i in 0..SIDES {
        let a = TAU * i as f32 / SIDES as f32 + rng.randf_range_f32(-0.16, 0.16);
        let normal = Vec3::new(a.cos(), 0., a.sin());
        let edge = normal * rng.randf_range_f32(0.73, 1.08);
        let top = edge * rng.randf_range_f32(0.48, 0.86);
        add(
            edge.with_y(rng.randf_range_f32(-0.28, 0.14)),
            normal + Vec3::Y * 0.09,
        );
        add(
            top.with_y(0.66 + shift * edge.x + rng.randf_range_f32(-0.15, 0.12)),
            normal * rng.randf_range_f32(0.33, 1.16) + Vec3::Y,
        );
    }
    for i in 0..SIDES {
        let a = 2 + 2 * i as u32;
        let b = 2 + 2 * ((i + 1) % SIDES) as u32;
        mesh.indices
            .extend([0, a, b, a, a + 1, b, b, a + 1, b + 1, 1, b + 1, a + 1].map(|j| first + j));
    }
}

fn rushes(m: &mut Model, colors: &Palette, at: Vec3, height: f32, rng: &mut Pcg) {
    let phase = rng.randf() * TAU;
    let root = at - Vec3::Y * 0.055;
    // Curved, tapering leaves fan out from a submerged crown. A few old
    // straw-coloured blades lie lower than the new green shoots.
    for i in 0..LEAVES {
        let a = phase + i as f32 * 2.4 + 0.5 * rng.randf();
        let out = Vec3::new(a.cos(), 0., a.sin());
        let broad = i % 4 == 0;
        let dry = !broad && rng.randf() < 0.17;
        let length = height
            * if broad {
                rng.randf_range_f32(0.31, 0.55)
            } else {
                rng.randf_range_f32(0.60, 1.)
            };
        let bend = if broad {
            0.73
        } else if dry {
            0.62
        } else {
            rng.randf_range_f32(0.12, 0.49)
        };
        let width = out.cross(Vec3::Y)
            * if broad {
                0.064
            } else {
                rng.randf_range_f32(0.014, 0.032)
            };
        let mat = if broad {
            3
        } else if dry {
            2
        } else {
            i % 2
        };
        let blade = m.paint(colors.rush[mat]);
        let base = blade.vertices.len() as u32;
        let profile = if broad {
            [(0., 0.13), (0.54, 1.), (0.84, 0.7), (1., 0.)]
        } else {
            [(0., 1.), (0.54, 0.87), (0.84, 0.47), (1., 0.)]
        };
        for (t, w) in profile {
            let bow = bend * t * t;
            let p = root + length * (out * (0.043 + bow) + Vec3::Y * (t - bow * bow));
            let normal = (-out + Vec3::Y * (2. * bend * t)).normalize();
            for side in [-1., 1.] {
                blade.vertices.push(Vertex {
                    pos: (p + width * (w * side)).to_array(),
                    normal: normal.to_array(),
                    uv: [0., t],
                });
                if w == 0. {
                    break;
                }
            }
        }
        blade
            .indices
            .extend([0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4, 4, 5, 6].map(|j| base + j));
    }
    if height > 0.55 && rng.randf() < 0.57 {
        let dir = Vec3::new(0.14 * phase.cos(), 1., 0.14 * phase.sin()).normalize();
        let stem = height * rng.randf_range_f32(1.03, 1.31);
        let rot = Quat::from_rotation_arc(Vec3::Y, dir);
        m.rotated(
            primitives::cylinder(colors.rush[1], 0.005, 0.007, 4),
            Vec3::new(1., stem, 1.),
            rot,
            root + dir * (stem * 0.5),
        );
        m.rotated(
            primitives::sphere(colors.head, 4, 5),
            Vec3::new(0.022, 0.097, 0.022),
            rot,
            root + dir * (stem - 0.017),
        );
    }
}

fn bank(
    stage: &Stage,
    r: &River,
    ground: &Ground<'_>,
    colors: &Palette,
    rng: &mut Pcg,
    way: f32,
    side: f32,
) -> Model {
    let mut m = Model::default();
    let mut pockets = 0;
    let mut distance = 2.5;
    let mut next_rush = 0.;
    let mut stands = 0;
    let mut triangles = 0;
    let mut placed: Vec<(Vec2, f32)> = Vec::new();
    while distance < 25. && pockets < 7 {
        let station = distance;
        distance += rng.randf_range_f32(0.43, 0.92);
        let Some(shore) = shoreline(r, ground, way * station, side) else {
            continue;
        };
        let Some(base) = site(stage, ground, shore.center, shore.level, 0.18) else {
            continue;
        };
        // A couple of substantial colonies with low outer leaves leave
        // open gaps between them. Place the plants first on sheltered soil.
        let away = shore.along * way;
        if stands < 2 && station > next_rush && base.normal.y > 0.76 {
            let center = shore.center + away * rng.randf_range_f32(0.68, 1.51);
            let tall = rng.randf_range_f32(0.77, 1.04);
            let span = rng.randf_range_f32(0.83, 1.47);
            let mut crowns = 0;
            for _ in 0..26 {
                if crowns == 9 || triangles + MAX_CROWN_TRIANGLES > TRIANGLE_BUDGET {
                    break;
                }
                let t = rng.randf_range_f32(-1., 1.);
                let p =
                    center + away * (span * t) + shore.outward * rng.randf_range_f32(-0.11, 0.54);
                let Some(s) = site(stage, ground, p, shore.level, 0.59) else {
                    continue;
                };
                if s.rise > 0.29
                    || s.normal.y < 0.76
                    || placed.iter().any(|&(q, size)| p.distance(q) < size + 0.073)
                {
                    continue;
                }
                let height = tall * (1. - 0.51 * t * t) * rng.randf_range_f32(0.78, 1.);
                rushes(&mut m, colors, s.at, height, rng);
                placed.push((p, 0.091));
                crowns += 1;
                triangles += MAX_CROWN_TRIANGLES;
            }
            if crowns > 0 {
                next_rush = station + rng.randf_range_f32(5.5, 9.5);
                stands += 1;
            }
        }
        // Gravel collects irregularly behind larger slabs. Smaller chips
        // have a longer tail downstream and fill the cracks in the group.
        let span = rng.randf_range_f32(0.63, 1.72);
        let rock = shore.center
            + away * rng.randf_range_f32(0.15, 0.48)
            + shore.outward * rng.randf_range_f32(-0.06, 0.21);
        let size = rng.randf_range_f32(0.235, 0.387);
        for i in 0..rng.randi_range(20, 33) {
            if triangles + 4 * SIDES > TRIANGLE_BUDGET {
                return m;
            }
            let (radius, p) = match i {
                0 => (size, rock),
                1..=4 => (
                    size * rng.randf_range_f32(0.39, 0.68),
                    rock + shore.along * rng.randf_range_f32(-0.58, 0.51)
                        + shore.outward * rng.randf_range_f32(-0.21, 0.42),
                ),
                _ => {
                    let t = rng.randf_range_f32(-0.52, 1.);
                    let radius = 0.037 + 0.113 * rng.randf().powi(2) * (1. - 0.62 * t.abs());
                    let p = rock
                        + shore.along * (span * t)
                        + shore.outward * rng.randf_range_f32(-0.23, 0.46);
                    (radius, p)
                }
            };
            if placed
                .iter()
                .any(|&(q, size)| q.distance_squared(p) < (0.73 * (size + radius)).powi(2))
            {
                continue;
            }
            let Some(s) = site(stage, ground, p, shore.level, radius) else {
                continue;
            };
            if s.rise < -0.37 * radius {
                continue;
            }
            pebble(&mut m, colors, s, radius, rng);
            placed.push((p, radius));
            triangles += 4 * SIDES;
        }
        distance += span + rng.randf_range_f32(0.45, 2.35);
        pockets += 1;
    }
    m
}

fn placement_rng(stage: &Stage, river: &River) -> Pcg {
    Pcg::new(((stage.detail_seed as u32 as u64) << 32) | river.cross as u64)
}

pub(super) fn append(
    scene: &mut Scene,
    stage: &Stage,
    ground: &Ground<'_>,
    names: &mut Vec<String>,
) {
    let colors = Palette::new(scene);
    for river in &stage.rivers {
        let mut rng = placement_rng(stage, river);
        for way in [-1., 1.] {
            for side in [-1., 1.] {
                let model = bank(stage, river, ground, &colors, &mut rng, way, side);
                if model.0.is_empty() {
                    continue;
                }
                let mesh = scene.add_mesh(&model.mesh());
                scene.add_instance(mesh, Affine3A::IDENTITY);
                names.push("riverbank".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sideways::{
        builder::terrain_chunk,
        stage::{CHUNK, RUNOUT},
    };

    #[test]
    fn bank_detail_stays_rooted_and_clear_of_the_shoulder() {
        let mut stones = 0;
        let mut rush_roots = 0;
        for seed in 1..=4 {
            let mut rng = Pcg::new(seed);
            rng.next_u32(); // The race draws weather before the stage.
            let stage = Stage::generate(&mut rng, 1000. + RUNOUT);
            let r = &stage.rivers[0];
            let center = r.pts[r.pts.len() / 2];
            let cells = |x: f32| {
                ((x - 32.) / CHUNK as f32).floor() as i32
                    ..=((x + 32.) / CHUNK as f32).floor() as i32
            };
            let mut chunks = Vec::new();
            for x in cells(center.x) {
                for z in cells(center.y) {
                    chunks.push(terrain_chunk(&stage, (x, z)));
                }
            }
            let ground = Ground::new(&chunks, &[], &[]);
            let colors = Palette::new(&mut Scene::default());
            let mut rng = placement_rng(&stage, r);
            for way in [-1., 1.] {
                for side in [-1., 1.] {
                    let model = bank(&stage, r, &ground, &colors, &mut rng, way, side);
                    assert!(model.0.iter().map(|p| p.indices.len()).sum::<usize>() <= 4500 * 3);
                    for part in model.0 {
                        if colors.gravel.contains(&part.material) {
                            assert_eq!(part.vertices.len() % ROCK_VERTICES, 0);
                            for stone in part.vertices.chunks_exact(ROCK_VERTICES) {
                                assert!(stone.iter().any(|v| {
                                    let [x, y, z] = v.pos;
                                    y < ground.height(Vec2::new(x, z)).unwrap()
                                }));
                                stones += 1;
                            }
                        }
                        for v in part.vertices {
                            let [x, y, z] = v.pos;
                            let road = stage.locate(v3(x, y, z), r.cross as i64);
                            assert!(road.offset.abs() > stage.width_at(road.along) + 0.8);
                            if colors.rush.contains(&part.material)
                                && y < ground.height(Vec2::new(x, z)).unwrap()
                            {
                                rush_roots += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(stones > 0 && rush_roots > 0);
    }
}
