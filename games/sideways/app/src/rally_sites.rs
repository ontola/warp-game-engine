//! Timing controls and folding signs. Choose sites from the same terrain,
//! obstacles and spectator poses used by the race, once for all views.
use super::{rally_identity, roadside_model::Model};
use crate::{
    roadside_crowds::Ground,
    roadside_hits::{Loose, Posts},
};
use gdcompat::math::v3;
use glam::{Affine3A, Quat, Vec2, Vec3, Vec3Swizzles};
use render::{
    Scene,
    crowd::Seat,
    scene::{GeometryCategory, Material},
};
use sideways::stage::Stage;

#[path = "time_control.rs"]
mod time_control;

fn site(
    stage: &Stage,
    ground: &Ground<'_>,
    at: f64,
    flank: f32,
    offset: f32,
    turn: f32,
) -> Option<Affine3A> {
    let p = stage.point_at(at);
    let tangent = stage.dir_at(at);
    let forward = Vec2::new(tangent.x, tangent.z).normalize();
    let out = forward.perp() * flank;
    let centre = Vec2::new(p.x, p.z) + out * (stage.width_at(at) as f32 + offset);
    let y = ground.height(centre)?;
    if (y - p.y).abs() > 1.4 {
        return None;
    }
    let front = -out - forward * turn;
    Some(Affine3A::from_rotation_translation(
        Quat::from_rotation_y(front.x.atan2(front.y)),
        Vec3::new(centre.x, y, centre.y),
    ))
}

fn supported(
    stage: &Stage,
    ground: &Ground<'_>,
    xf: Affine3A,
    half: Vec2,
    edge: f64,
    max_rise: f32,
) -> bool {
    for i in -2..=2 {
        for j in -1..=1 {
            let p = xf.transform_point3(Vec3::new(i as f32 * 0.5 * half.x, 0., j as f32 * half.y));
            let Some(y) = ground.height(p.xz()) else {
                return false;
            };
            if (y - p.y).abs() > max_rise
                || stage.water_level(p.x as f64, p.z as f64) > y as f64 - 0.18
                || !ground.clear(p.xz())
                || stage.landmarks.iter().any(|l| l.occupies(p.x, p.z, 0.65))
            {
                return false;
            }
            let near = stage.locate(v3(p.x, y, p.z), -1);
            if near.index < 0 || near.offset.abs() < stage.width_at(near.along) + edge {
                return false;
            }
        }
    }
    true
}

fn occupied(xf: Affine3A, half: Vec2, seats: &[Seat]) -> bool {
    let inverse = xf.inverse();
    seats
        .iter()
        .any(|s| inverse.transform_point3(s.pos).xz().abs().cmplt(half).all())
}

fn controls(stage: &Stage, ground: &Ground<'_>, seats: &[Seat]) -> Vec<Affine3A> {
    let mut result = Vec::new();
    let Some([start, finish]) = stage.gate_markers else {
        return result;
    };
    // Prefer the approach side of each gate and the flank with open ground.
    // On a steep bank or in dense woods the control can move up the straight.
    for (gate, direction, side) in [(start, 1., -1.), (finish, -1., 1.)] {
        'candidate: for offset in [6.15, 8.5, 5.25, 10.45] {
            for d in [3., 8., 13., 18., 23., -2., -7.] {
                let along = gate + direction * d;
                for flank in [side, -side] {
                    let Some(xf) = site(stage, ground, along, flank, offset, 0.28) else {
                        continue;
                    };
                    if !occupied(xf, Vec2::new(2.6, 2.1), seats)
                        && supported(stage, ground, xf, Vec2::new(2.1, 1.64), 3.0, 0.33)
                    {
                        result.push(xf);
                        break 'candidate;
                    }
                }
            }
        }
    }
    result
}

fn frontage(
    stage: &Stage,
    ground: &Ground<'_>,
    seats: &[Seat],
    controls: &[Affine3A],
    posts: &Posts,
) -> Vec<Affine3A> {
    let mut result: Vec<Affine3A> = Vec::new();
    // Short, discontinuous groups leave sight lines to the fans and the
    // inside of the bend. Never scatter boards where there are no spectators.
    for seat in seats {
        let near = stage.locate(v3(seat.pos.x, seat.pos.y, seat.pos.z), -1);
        let at = near.along;
        if near.index < 0
            || at < 6.
            || stage
                .gate_markers
                .is_some_and(|gates| gates.iter().any(|g| (g - at).abs() < 2.3))
            || stage.ledges[near.index as usize].abs() > 0.1
        {
            continue;
        }
        let Some(xf) = site(stage, ground, at, near.offset.signum() as f32, 3.32, 0.16) else {
            continue;
        };
        let p = Vec3::from(xf.translation);
        if result
            .iter()
            .any(|s| Vec3::from(s.translation).distance_squared(p) < 4.4 * 4.4)
            || controls
                .iter()
                .any(|s| Vec3::from(s.translation).distance_squared(p) < 4.2 * 4.2)
            || posts.positions().any(|s| s.distance_squared(p) < 1.9 * 1.9)
            || occupied(xf, Vec2::new(1.63, 0.78), seats)
            || !supported(stage, ground, xf, Vec2::new(1.25, 0.23), 2.6, 0.115)
        {
            continue;
        }
        result.push(xf);
    }
    super::roadside_model::thin_plantings(&mut result, 32);
    result
}

/// Keep the timing equipment clear, with a soft transition into the field.
pub(super) struct Clearings(Vec<Vec2>);
impl Clearings {
    pub(super) fn cutback(&self, p: Vec2) -> f32 {
        self.0
            .iter()
            .map(|centre| {
                let t = ((p.distance(*centre) - 3.2) / 2.0).clamp(0.0, 1.0);
                0.90 * (1.0 - t * t * (3.0 - 2.0 * t))
            })
            .fold(0., f32::max)
    }

    fn mow(&self, field: &mut render::meadow_data::MeadowField) {
        let origin = Vec2::from_array(field.origin);
        let size = Vec2::new(field.width as f32, field.height as f32);
        for centre in &self.0 {
            let cell = (*centre - origin) / field.cell;
            let radius = Vec2::splat(5.2 / field.cell);
            let min = (cell - radius).floor().clamp(Vec2::ZERO, size).as_uvec2();
            let end = (cell + radius).ceil().clamp(Vec2::ZERO, size).as_uvec2();
            for z in min.y..end.y {
                for x in min.x..end.x {
                    let p = origin + field.cell * Vec2::new(x as f32, z as f32);
                    let cut = self.cutback(p);
                    let sample = &mut field.samples[(z * field.width + x) as usize];
                    if sample[2] > 0. && cut > 0. {
                        sample[3] = sample[3].min(-cut);
                    }
                }
            }
        }
    }
}

pub(super) fn append(
    scene: &mut Scene,
    stage: &Stage,
    ground: &Ground<'_>,
    names: &mut Vec<String>,
    seats: &[Seat],
    posts: &mut Posts,
) -> Clearings {
    let controls = controls(stage, ground, seats);
    let clearings = Clearings(
        controls
            .iter()
            .map(|xf| Vec3::from(xf.translation).xz())
            .collect(),
    );
    if let Some(field) = &mut scene.meadow {
        clearings.mow(field);
    }
    let boards = frontage(stage, ground, seats, &controls, posts);
    if !controls.is_empty() {
        let model = time_control::canopy(scene);
        let mesh = scene.add_mesh(&model.mesh());
        names.push("timing control".into());
        for xf in controls {
            scene.add_classified_instance(mesh, xf, GeometryCategory::Structures);
        }
    }
    if boards.is_empty() {
        return clearings;
    }
    let paint = [
        [0.009, 0.023, 0.053],
        [0.94, 0.92, 0.82],
        [0.88, 0.049, 0.015],
    ]
    .map(|tint| {
        scene.add_material(Material {
            tint,
            layer: -1,
            flags: 0,
            roughness: 0.72,
            scale: 1.,
            metal: 0.,
        })
    });
    let start = scene.instances.len();
    let mut mesh = [None, None];
    for (i, xf) in boards.into_iter().enumerate() {
        let dark = i % 3 != 1;
        let id = *mesh[dark as usize].get_or_insert_with(|| {
            let model = rally_identity::board(paint, dark);
            names.push("folding sponsor board".into());
            scene.add_mesh(&model.mesh())
        });
        let owner = scene.instances.len();
        scene.add_classified_instance(id, xf, GeometryCategory::Structures);
        posts.register_loose(owner, id, xf, Loose::Board, ground);
    }
    scene.dynamic_instances.push(start..scene.instances.len());
    clearings
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdcompat::Pcg;
    use sideways::{builder, stage::RUNOUT};

    #[test]
    fn timing_straights_have_supported_control_points_and_knockdown_boards() {
        let mut rng = Pcg::new(1);
        rng.next_u32();
        let stage = Stage::generate(&mut rng, 1000. + RUNOUT);
        let chunks: Vec<_> = builder::chunk_cells(&stage)
            .into_iter()
            .map(|c| builder::terrain_chunk(&stage, c))
            .collect();
        let ground = Ground::new(&chunks, &[], &[]);
        let mut scene = Scene::default();
        let mut names = Vec::new();
        let mut posts =
            super::super::rally_furniture::append(&mut scene, &stage, &ground, &mut names);
        let audience = crate::roadside_crowds::Audience::new(&mut scene, &stage, &ground);
        let seats = audience.seats();
        let tents = controls(&stage, &ground, seats);
        let signs = frontage(&stage, &ground, seats, &tents, &posts);
        assert!(frontage(&stage, &ground, &[], &tents, &posts).is_empty());
        assert_eq!(tents, controls(&stage, &ground, seats));
        assert_eq!(signs, frontage(&stage, &ground, seats, &tents, &posts));
        assert!(!tents.is_empty() && tents.len() <= 2);
        assert!(seats.is_empty() || (4..=32).contains(&signs.len()));
        let start = scene.instances.len();
        let clearings = append(&mut scene, &stage, &ground, &mut names, seats, &mut posts);
        let centre = Vec3::from(tents[0].translation).xz();
        assert_eq!(clearings.cutback(centre), 0.9);
        assert!(clearings.cutback(centre + Vec2::X * 4.) < 0.9);
        assert_eq!(clearings.cutback(centre + Vec2::X * 6.), 0.);
        assert_eq!(scene.instances.len(), start + tents.len() + signs.len());
        if !signs.is_empty() {
            assert_eq!(
                scene.dynamic_instances.last(),
                Some(&(start + tents.len()..scene.instances.len()))
            );
        }
        for sites in [tents, signs] {
            for xf in sites {
                let p = Vec3::from(xf.translation);
                let near = stage.locate(v3(p.x, p.y, p.z), -1);
                assert!(near.offset.abs() >= stage.width_at(near.along) + 3.0);
                assert_eq!(ground.height(p.xz()), Some(p.y));
                assert!(!occupied(xf, Vec2::new(1.25, 0.5), seats));
            }
        }
    }
}
