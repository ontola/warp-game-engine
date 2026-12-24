//! Shared roadside markers for native and web. Local +Z faces the driver,
//! local +X points to the driver's right. Only the verge carries geometry.
#[path = "marker_detail.rs"]
mod marker_detail;
use super::roadside_model::Model;
use crate::roadside_crowds::Ground;
use crate::roadside_hits::{Loose, PostShape, Posts};
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::{
    Scene,
    cluster::ClusterMesh,
    scene::{GeometryCategory, Material, TWO_SIDED},
};
use sideways::{
    stage::{STEP, Stage},
    surfaces::Surface,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marker {
    Start,
    Finish,
    Feather,
    Left,
    Right,
    Reflector,
    Ford,
    /// Loose props that cars knock flying (`physics::knockdown`).
    Bale,
    Cone,
}

fn mesh(marker: Marker, [ink, cream, red, amber, steel, straw, orange]: [u32; 7]) -> ClusterMesh {
    use Marker::*;
    let mut m = Model::default();
    match marker {
        Start | Finish => super::rally_identity::tower(&mut m, marker == Finish, [ink,cream,red,amber,steel]),
        Feather => super::rally_identity::feather(&mut m, ink, cream, red, steel),
        Left | Right => marker_detail::chevron(&mut m, marker == Right, steel, ink, amber),
        Reflector => marker_detail::reflector(&mut m, cream, ink, amber, red),
        Ford => marker_detail::ford(&mut m, cream, red, ink),
        Bale => marker_detail::bale(&mut m, straw, cream, ink),
        Cone => marker_detail::cone(&mut m, ink, orange, cream),
    }
    m.mesh()
}

fn placements(stage: &Stage, ground: &Ground<'_>) -> Vec<(Marker, Affine3A)> {
    use Marker::*;
    let mut placed: Vec<(Marker, Affine3A)> = Vec::new();
    let mut put = |marker: Marker, along: f64, side: f32| {
        let road = stage.point_at(along);
        let d = stage.dir_at(along);
        let right = Vec2::new(-d.z, d.x).normalize() * side;
        // The tall posts stand behind the rail, which is centred 1.3 m
        // beyond the road. Keep even the outer edges short of the crowd.
        let offsets = match marker {
            Start | Finish => [2.35, 1.72],
            Feather => [2.07, 1.81],
            Left | Right => [2.12, 1.86],
            Reflector | Ford => [1.50, 1.76],
            Bale | Cone => [1.40, 1.65],
        };
        let on_drop = stage.ledges[(along / STEP) as usize] * side < -0.25;
        if marker == Reflector && on_drop {
            return;
        }
        for offset in offsets {
            if on_drop && offset < 1.8 {
                continue;
            }
            let p = Vec2::new(road.x, road.z) + right * (stage.width_at(along) as f32 + offset);
            let Some(y) = ground.height(p) else {
                continue;
            };
            // A board on a sloping verge still needs to clear the wall.
            if (on_drop && y < road.y - 0.35)
                || (y - road.y).abs() > 0.8
                || stage.water_level(p.x as f64, p.y as f64) > y as f64 - 0.15
                || !ground.clear(p)
            {
                continue;
            }
            let base = Vec3::new(p.x, y, p.y);
            if placed
                .iter()
                .any(|(_, xf)| Vec3::from(xf.translation).distance_squared(base) < 16.0)
            {
                continue;
            }
            // Aim each board back at the approach, including the ones
            // around the outside of a hairpin that would otherwise be edge-on.
            let eye = stage.point_at(along - 16.0);
            let mut yaw = (eye.x - p.x).atan2(eye.z - p.y);
            if marker == Feather && side < 0.0 {
                yaw += std::f32::consts::PI;
            }
            placed.push((
                marker,
                Affine3A::from_rotation_translation(Quat::from_rotation_y(yaw), base),
            ));
            return;
        }
    };

    if let Some([start, finish]) = stage.gate_markers {
        for side in [-1.0, 1.0] {
            put(Start, start, side);
            put(Finish, finish, side);
            for at in [start + 13.0, start + 25.0, finish - 24.0, finish - 12.0] {
                put(Feather, at, side);
            }
            for at in [start + 7.0, start + 19.0, start + 31.0] {
                put(Cone, at, side);
            }
        }
    }
    // Paired depth markers on dry ground outline the entry and exit.
    for r in stage.rivers.iter().filter(|r| r.ford) {
        for end in [-1.0, 1.0] {
            let at = r.cross as f64 * STEP + end * (r.half + 6.0);
            for side in [-1.0, 1.0] {
                put(Ford, at, side);
            }
        }
    }
    for note in &stage.notes {
        if note.grade > 3 || note.at < 46.0 || note.at >= stage.finish - 30.0 {
            continue;
        }
        let (arrow, side) = match note.kind {
            "left" => (Left, 1.0),
            "right" => (Right, -1.0),
            _ => continue,
        };
        let apex = (note.at + note.end) * 0.5;
        let gap = ((note.end - note.at) * 0.3).clamp(5.0, 11.0);
        for at in [apex - gap, apex, apex + gap] {
            if at < stage.finish - 30.0 && (at <= apex || note.grade <= 2) {
                put(arrow, at, side);
            }
        }
        // Straw bales mark the inside of a hairpin, where drivers cut it.
        if note.grade <= 2 {
            for at in [apex - 4.5, apex, apex + 4.5] {
                if at < stage.finish - 30.0 {
                    put(Bale, at, -side);
                }
            }
        }
    }
    for at in (54..stage.finish as usize).step_by(26).map(|m| m as f64) {
        if at < stage.finish - 30.0
            && stage.road_surface_at(at) == Surface::Asphalt
            && stage.curvature_at(at).abs() < 1.0 / 60.0
            && !stage
                .rivers
                .iter()
                .any(|r| (r.cross as f64 * STEP - at).abs() < r.half + 10.0)
        {
            for side in [-1.0, 1.0] {
                put(Reflector, at, side);
            }
        }
    }
    placed
}

pub(super) fn append(
    scene: &mut Scene,
    stage: &Stage,
    ground: &Ground<'_>,
    names: &mut Vec<String>,
) -> Posts {
    use Marker::*;
    let mut posts = Posts::default();
    let placed = placements(stage, ground);
    if placed.is_empty() {
        return posts;
    }
    let paint = [
        [0.012, 0.017, 0.024],
        [0.94, 0.91, 0.78],
        [0.9, 0.048, 0.014],
        [1.0, 0.57, 0.014],
        [0.32, 0.34, 0.36],
        [0.56, 0.42, 0.16],
        [0.85, 0.16, 0.015],
    ]
    .map(|tint| {
        scene.add_material(Material {
            tint,
            layer: -1,
            roughness: 0.62,
            flags: TWO_SIDED,
            scale: 1.0,
            metal: 0.0,
        })
    });
    let mut first_moving = None;
    for marker in [Start, Finish, Feather, Left, Right, Reflector, Ford, Bale, Cone] {
        let mut instances = placed.iter().filter(|(kind, _)| *kind == marker).peekable();
        if instances.peek().is_none() {
            continue;
        }
        let id = scene.add_mesh(&mesh(marker, paint));
        names.push(format!("rally {marker:?}"));
        for (_, xf) in instances {
            let owner = scene.instances.len();
            scene.add_classified_instance(id, *xf, GeometryCategory::Structures);
            let shape = match marker {
                Start | Finish => continue,
                Bale | Cone => {
                    first_moving.get_or_insert(owner);
                    posts.register_loose(owner, id, *xf, if marker == Bale { Loose::Bale } else { Loose::Cone }, ground);
                    continue;
                }
                Left | Right => PostShape::Arrow,
                Feather => PostShape::Feather,
                Reflector => PostShape::Reflector,
                Ford => PostShape::Ford,
            };
            first_moving.get_or_insert(owner);
            posts.register(owner, id, *xf, shape, ground);
        }
    }
    // Exclude the movable owners from the stage-static sun depth texture.
    // The gate towers remain static at the beginning of the instance list.
    if let Some(first) = first_moving {
        scene.dynamic_instances.push(first..scene.instances.len());
    }
    posts
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdcompat::{Pcg, math::v3};
    use sideways::{
        builder,
        stage::{CHUNK, RUNOUT},
    };

    #[test]
    fn markers_clear_the_road_and_face_the_approach() {
        for seed in [1, 7, 42] {
            check_course(seed);
        }
    }

    fn check_course(seed: u64) {
        let mut rng = Pcg::new(seed);
        rng.next_u32(); // The race draws weather before its first stage.
        let stage = Stage::generate(&mut rng, 1000.0 + RUNOUT);
        let tile = CHUNK as f32;
        let chunks: Vec<_> = builder::chunk_cells(&stage)
            .into_iter()
            .filter(|&(x, z)| {
                stage.points.iter().step_by(8).any(|p| {
                    (p.x - (x as f32 + 0.5) * tile).abs() < 0.5 * tile + 20.0
                        && (p.z - (z as f32 + 0.5) * tile).abs() < 0.5 * tile + 20.0
                })
            })
            .map(|cell| builder::terrain_chunk(&stage, cell))
            .collect();
        let ground = Ground::new(&chunks, &[], &[]);
        let placed = placements(&stage, &ground);
        assert_eq!(placed, placements(&stage, &ground));
        let mut scene = Scene::default();
        let mut names = Vec::new();
        append(&mut scene, &stage, &ground, &mut names);
        assert_eq!(scene.instances.len(), placed.len());
        assert_eq!(scene.dynamic_instances, [4..placed.len()], "both gate pairs stay rigid");
        assert_eq!(scene.meshes.len(), names.len());
        assert!(scene.meshes.len() <= 9 && scene.tris.len() < 3200, "marker triangle budget: {}", scene.tris.len());
        assert!(scene.vertices.iter().all(|v| Vec3::from(v.pos).is_finite()));
        for marker in [Marker::Start, Marker::Finish] {
            assert_eq!(
                placed.iter().filter(|(kind, _)| *kind == marker).count(),
                2,
                "seed {seed} missing {marker:?} gate"
            );
        }
        assert!(placed.iter().any(|(kind, _)| *kind == Marker::Feather));
        assert!(placed.iter().any(|(kind, _)| *kind == Marker::Reflector));
        if seed == 1 {
            assert!(placed.iter().any(|(kind, _)| *kind == Marker::Ford));
        }
        assert!(
            placed
                .iter()
                .any(|(kind, _)| matches!(kind, Marker::Left | Marker::Right))
        );
        for (marker, xf) in placed {
            let p = Vec3::from(xf.translation);
            let near = stage.locate(v3(p.x, p.y, p.z), -1);
            let edge = near.offset.abs() - stage.width_at(near.along);
            assert!((1.3..2.6).contains(&edge), "{marker:?} {edge}");
            assert_eq!(ground.height(Vec2::new(p.x, p.z)), Some(p.y));
            if marker == Marker::Feather {
                continue;
            }
            let eye = stage.point_at(near.along - 16.0);
            let to_eye = Vec3::new(eye.x - p.x, 0.0, eye.z - p.z).normalize();
            assert!(xf.transform_vector3(Vec3::Z).dot(to_eye) > 0.99);
            match marker {
                Marker::Left => assert!(near.offset > 0.0),
                Marker::Right => assert!(near.offset < 0.0),
                Marker::Finish => assert!((near.along - stage.finish).abs() < 0.01),
                Marker::Reflector => {
                    assert_eq!(stage.road_surface_at(near.along.round()), Surface::Asphalt)
                }
                _ => {}
            }
        }
    }
}
