//! Ruined perimeter architecture and short, articulated standards.
//! Local +Z faces the court. No simulation entities, lights or collision.
use super::{Shape, luminous, mesh, plain};
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::Scene;
use spellstorm::level::Level;

#[derive(Default)]
pub(crate) struct Dressing {
    standards: Vec<(Vec3, Quat)>,
    cloth: [usize; 2],
    lite: bool,
}

fn court_piece(scene: &mut Scene, id: &str, stone: u32, iron: u32) -> usize {
    let (mut shell, mut frame, mut inset) = (Shape::default(), Shape::default(), Shape::default());
    let tip = Vec2::splat(0.035);
    shell.slab([0., -0.18, 0.], [2.78, 0.58, 1.66]);
    shell.slab([0., 0.4, 0.], [2.47, 0.19, 1.36]);
    let accent = match id {
        "chapel" => {
            // Twin lancets under a broken pointed arch.
            for s in [-1., 1.] {
                shell.slab([1.01 * s, 0.59, 0.], [0.42, 3.8, 0.96]);
                shell.slab([1.01 * s, 4.35, 0.], [0.57, 0.23, 1.08]);
                shell.course(
                    Vec3::new(s, 4.55, 0.),
                    Vec3::new(s * 0.08, 5.97, 0.),
                    Vec2::new(0.48, 0.8),
                    Vec2::new(0.28, 0.74),
                );
                inset.slab([0.41 * s, 1.38, -0.23], [0.68, 2.52, 0.09]);
                inset.course(
                    Vec3::new(0.41 * s, 3.90, -0.23),
                    Vec3::new(0.41 * s, 4.95, -0.23),
                    Vec2::new(0.68, 0.09),
                    tip,
                );
                frame.slab([0.41 * s, 1.35, -0.14], [0.056, 3.58, 0.12]);
            }
            for y in [1.32, 2.7, 3.84] {
                frame.slab([0., y, -0.12], [1.68, 0.11, 0.18]);
            }
            shell.slab([0., 0.58, 0.], [0.15, 4.93, 0.32]);
            luminous(scene, [0.84, 0.37, 0.10])
        }
        "catacombs" => {
            // Tiers of dark burial niches with small votive candles.
            shell.slab([0., 0.55, -0.43], [2.25, 3.08, 0.37]);
            for x in [-1., 0., 1.] {
                shell.slab([x, 0.58, 0.1], [0.22, 3.02, 0.76]);
            }
            for i in 0..4 {
                let y = 0.6 + i as f32 * 0.97;
                shell.slab([0., y, 0.], [2.42, 0.14, 1.23]);
                for s in [-1., 1.] {
                    frame.slab([0.5 * s, y + 0.14, 0.], [0.74, 0.21, 0.79]);
                    inset.slab([s * 0.63, y + 0.35, 0.37], [0.065, 0.14, 0.065]);
                }
            }
            luminous(scene, [1.58, 0.57, 0.15])
        }
        "isles" => {
            // Splayed ribs and mast of a wreck, bronze bands at the waterline.
            for s in [-1., 1.] {
                frame.course(
                    Vec3::new(0.55 * s, 0.5, 0.),
                    Vec3::new(1.63 * s, 3.42 + 0.4 * s, 0.32),
                    Vec2::new(0.42, 0.55),
                    Vec2::new(0.19, 0.29),
                );
                frame.slab([0., 1.5 + s * 0.24, 0.28], [2.26, 0.19, 0.17]);
            }
            frame.slab([0., 0.5, 0.], [0.31, 4.88, 0.29]);
            for y in [0.85, 1.08, 3.9] {
                inset.slab([0., y, 0.], [0.42, 0.14, 0.39]);
            }
            plain(scene, [0.16, 0.22, 0.15], 0.46)
        }
        "keep" => {
            // Ice hangs between the teeth of a parapet.
            shell.slab([0., 0.57, 0.], [2.33, 2.89, 0.98]);
            shell.slab([0., 3.4, 0.], [2.72, 0.24, 1.38]);
            for x in [-1., 0., 1.] {
                shell.slab([x, 3.63, 0.], [0.55, 0.82, 1.05]);
                frame.slab([x, 2.0, 0.5], [0.12, 0.88, 0.04]);
            }
            for i in -5..=5 {
                let x = i as f32 * 0.22;
                inset.course(
                    Vec3::new(x, 2.5 + 0.52 * (x * 13.).sin(), 0.62),
                    Vec3::new(x, 3.47, 0.62),
                    tip,
                    Vec2::new(0.21, 0.15),
                );
            }
            plain(scene, [0.42, 0.61, 0.74], 0.17)
        }
        "pit" => {
            // Black horns curl in above a split, incandescent furnace.
            for s in [-1., 1.] {
                let elbow = Vec3::new(1.24 * s, 3.25, 0.);
                shell.course(
                    Vec3::new(0.7 * s, 0.58, 0.),
                    elbow,
                    Vec2::splat(1.16),
                    Vec2::splat(0.71),
                );
                frame.course(elbow, Vec3::new(0.31 * s, 5.85, 0.), Vec2::splat(0.72), tip);
                inset.course(
                    Vec3::new(0.43 * s, 0.6, 0.59),
                    Vec3::new(1.24 * s, 3.15, 0.36),
                    Vec2::new(0.105, 0.08),
                    tip,
                );
            }
            luminous(scene, [1.6, 0.14, 0.012])
        }
        _ => {
            for i in -2..=2 {
                let x = i as f32 * 0.43;
                let top = Vec3::new(x * 1.94, 5.3 - 2.45 * x.abs() + 0.32 * x, 0.2);
                let shoulder = Vec3::new(x, 0.49, 0.).lerp(top, 0.76);
                shell.course(
                    Vec3::new(x, 0.47, 0.),
                    shoulder,
                    Vec2::splat(0.56),
                    Vec2::splat(0.39),
                );
                inset.course(shoulder, top, Vec2::splat(0.4), tip);
            }
            luminous(scene, [0.112, 0.39, 0.54])
        }
    };
    mesh(scene, &[(&shell, stone), (&frame, iron), (&inset, accent)])
}

fn standards(scene: &mut Scene, id: &str, iron: u32) -> (usize, [usize; 2]) {
    let mut pole = Shape::default();
    pole.slab([0., 0., -0.11], [0.105, 3.32, 0.105]);
    pole.slab([0., 3.05, 0.], [1.3, 0.074, 0.28]);
    pole.course(
        Vec3::new(0., 3.32, -0.11),
        Vec3::new(0., 3.65, -0.11),
        Vec2::splat(0.18),
        Vec2::splat(0.018),
    );
    let color = match id {
        "isles" | "keep" => [0.027, 0.091, 0.128],
        "catacombs" | "caves" => [0.095, 0.038, 0.071],
        _ => [0.094, 0.012, 0.009],
    };
    let wool = plain(scene, color, 0.96);
    let thread = plain(scene, [0.21, 0.121, 0.043], 0.76);
    let cloth = [false, true].map(|torn| {
        let (mut fabric, mut braid) = (Shape::default(), Shape::default());
        for i in -3..=3 {
            let x = i as f32 * 0.14;
            let z = 0.033 * (x * 23.).cos();
            let h = if torn {
                0.12 + 0.37 * (x * 13. + 0.71).sin().abs()
            } else {
                0.345
            };
            fabric.slab([x, -h, z], [0.145, h + 0.01, 0.048]);
            if i == 0 || i == 3 || i == -3 {
                braid.slab([x, -h, z + 0.027], [0.038, h, 0.012]);
            }
        }
        mesh(scene, &[(&fabric, wool), (&braid, thread)])
    });
    (mesh(scene, &[(&pole, iron)]), cloth)
}

impl Dressing {
    pub fn build(scene: &mut Scene, l: &Level, stone: u32, lite: bool) -> Self {
        let Some(&court) = l.clearings.get(2) else {
            return Self::default();
        };
        let id = l.biome().id;
        let iron = plain(
            scene,
            if id == "isles" {
                [0.092, 0.045, 0.022]
            } else {
                [0.034, 0.022, 0.017]
            },
            0.61,
        );
        let monument = court_piece(scene, id, stone, iron);
        let (pole, cloth) = standards(scene, id, iron);
        let mut set = Self {
            standards: vec![],
            cloth,
            lite,
        };
        let plant = |scene: &mut Scene, set: &mut Self, at: Vec3, q: Quat| {
            scene.add_instance(pole, Affine3A::from_rotation_translation(q, at));
            set.standards.push((at + Vec3::Y * 3.1, q));
        };
        // Framing on the sides and far wall. Leave the gate, approach and
        // near cutaway open. The playable floor ends inside the plinths.
        for side in [-1., 1.] {
            for (j, a) in [0.49_f32, 0.89, 1.27, 1.64, 1.99].into_iter().enumerate() {
                let radial = Vec3::new(side * a.sin(), 0., -a.cos());
                let p = Vec3::new(court.x, 0., court.y) + radial * (court.z + 0.96);
                if l.path_dist(Vec2::new(p.x, p.z)) < 3.5 {
                    continue;
                }
                let q = Quat::from_rotation_y((-radial.x).atan2(-radial.z));
                let h = if j % 2 == 0 { 1.19 } else { 0.69 };
                scene.add_instance(
                    monument,
                    Affine3A::from_scale_rotation_translation(Vec3::new(1., h, 1.), q, p),
                );
                if j == 2 || j == 3 {
                    plant(scene, &mut set, p - radial * 1.07, q);
                }
            }
        }

        // Wind-cut grass and fragments of fallen coping share one mesh.
        let mut rock = Shape::default();
        let mut grass = Shape::default();
        for i in 0..4 {
            let x = i as f32 * 0.31 - 0.5;
            let a = Vec3::new(x, -0.06, 0.22 * (x * 17.).sin());
            rock.course(
                a,
                a + Vec3::new(0.067, 0.14 + 0.19 * (x * 4.3).cos().abs(), 0.038),
                Vec2::new(0.37, 0.28),
                Vec2::new(0.21, 0.15),
            );
        }
        for i in 0..if lite { 5 } else { 13 } {
            let a = i as f32 * 2.396;
            let d = Vec3::new(a.sin(), 0., a.cos());
            let root = Vec3::new(0.33 * (a * 0.8).cos(), -0.016, 0.06) + 0.13 * d;
            grass.course(
                root,
                root + Vec3::Y * (0.34 + 0.22 * (a * 5.).cos()) + 0.26 * d,
                Vec2::new(0.035, 0.017),
                Vec2::splat(0.004),
            );
        }
        let sedge = plain(
            scene,
            match id {
                "pit" => [0.085, 0.042, 0.023],
                "keep" => [0.245, 0.244, 0.191],
                "caves" => [0.057, 0.102, 0.077],
                _ => [0.067, 0.072, 0.031],
            },
            0.93,
        );
        let verge = mesh(scene, &[(&rock, stone), (&grass, sedge)]);
        let mut next = 6.;
        for i in 0..((l.length() / 2.0) as usize) {
            let phi = i as f32 * 2.399;
            let d = 2. * i as f32 + 0.8 + 0.74 * (phi * 1.12).sin();
            let p = l.point_at(d);
            let dir = (l.point_at(d + 0.4) - p).normalize_or_zero();
            let n = Vec2::new(dir.y, -dir.x) * if phi.cos() > 0. { 1. } else { -1. };
            let offset = 2.18 + 0.83 * (phi * 0.82).cos().abs();
            let foot = p + n * offset;
            if l.path_dist(foot) < 1.9
                || l.in_clearing(foot, 0.5)
                || l.shore(foot) > -0.3
                || l.bound(foot) > -0.4
            {
                continue;
            }
            let at = Vec3::new(foot.x, 0., foot.y);
            let scale = 0.81 + 0.38 * (phi * 1.41).sin();
            scene.add_instance(
                verge,
                Affine3A::from_scale_rotation_translation(
                    Vec3::splat(scale),
                    Quat::from_rotation_y(phi),
                    at,
                ),
            );
            scene.mark_no_shadow();
            // Standards along the road stand back against the wall.
            if d >= next && matches!(id, "chapel" | "keep" | "catacombs") {
                let base = foot + n * 1.65;
                let pos = Vec3::new(base.x, 0., base.y);
                if l.bound(base) < -0.45
                    && l.path_dist(base) > 3.4
                    && l.props.iter().all(|p| p.pos.distance_squared(pos) > 1.8)
                {
                    plant(
                        scene,
                        &mut set,
                        pos,
                        Quat::from_rotation_y((-n.x).atan2(-n.y)),
                    );
                    next = d + 18.;
                }
            }
        }
        set
    }

    pub fn pose(&self, near: Vec3, time: f32, out: &mut Vec<(usize, Affine3A, bool)>) {
        for &(mut point, yaw) in &self.standards {
            let d = point.distance_squared(near);
            if d > 32. * 32. {
                continue;
            }
            let lod = self.lite || d > 22. * 22.;
            let phase = time * 2.93 + point.x * 0.83 + point.z * 0.47;
            for j in 0..6 {
                let f = j as f32 / 5.;
                let pitch = -0.15
                    - f * (0.32
                        + 0.24 * (phase - 3.1 * f).sin()
                        + 0.093 * (phase * 1.8 - 4.2 * f).sin());
                let q = yaw * Quat::from_rotation_x(pitch);
                out.push((
                    self.cloth[usize::from(j == 5)],
                    Affine3A::from_rotation_translation(q, point),
                    !lod,
                ));
                point += q * Vec3::NEG_Y * 0.334;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn courts_have_side_landmarks_and_articulated_standards() {
        for i in 0..6 {
            let l = Level::build(i, 7);
            let mut s = Scene::default();
            let stone = plain(&mut s, [0.12; 3], 0.9);
            let d = Dressing::build(&mut s, &l, stone, true);
            assert!(d.standards.len() >= 2, "{i}");
            let mut a = vec![];
            let mut b = vec![];
            d.pose(d.standards[0].0, 0., &mut a);
            d.pose(d.standards[0].0, 0.5, &mut b);
            assert_eq!(a[0].1, b[0].1);
            assert_ne!(a[5].1, b[5].1);
            for inst in &s.instances {
                let p = Vec2::new(inst.rows[0][3], inst.rows[2][3]);
                assert!(l.path_dist(p) >= 1.9, "{i}: {p:?}");
            }
        }
    }
}
