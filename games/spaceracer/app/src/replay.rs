//! Per-view finish camera. Entry is vehicle-relative so it never freezes at the line.
use glam::{Quat, Vec3};
use render::Camera;
use spaceracer::{race::Race, race_rules::Pose};
#[derive(Clone, Default)]
pub struct Replay {
    entry: Option<(Vec3, Quat, f32)>,
    /// Free camera of the current trackside or drone shot.
    free: Option<Free>,
}
/// A camera that is not bolted to the ship (Joep, 10 December 2026: TV-style
/// cameras beside the road and a drone that cannot keep up).
#[derive(Clone)]
struct Free {
    cut: u32,
    drone: bool,
    pos: Vec3,
    velocity: Vec3,
    fov: f32,
    age: f64,
}
/// Drone top speed as a share of the ship's: it falls behind on straights.
const DRONE_PACE: f32 = 0.82;
/// Lens height (m) of a ship this many metres away fills the frame nicely.
const FRAME_M: f32 = 26.;
impl Replay {
    pub fn update(
        &mut self,
        race: &Race,
        i: usize,
        pose: Pose,
        chase: &Camera,
        up: Vec3,
        aspect: f32,
        crowds: &[Vec3],
    ) -> (Camera, Vec3) {
        let Some(v) = &race.drivers[i].victory else {
            self.entry = None;
            return (chase.clone(), up);
        };
        if v.age > 1.3 && self.entry.is_some() && matches!(v.shot.camera.as_str(), "trackside" | "drone") {
            if let Some(shot) = self.free_shot(race, i, pose, v.age, aspect, crowds) {
                return shot;
            }
        }
        self.free = None;
        let local = pose.basis.inverse();
        let entry = self.entry.get_or_insert_with(|| {
            let rotation =
                Quat::from_mat4(&glam::Mat4::look_at_rh(chase.pos, chase.target, up).inverse());
            (
                local * (chase.pos - pose.origin),
                Quat::from_mat3(&local) * rotation,
                chase.fov_y,
            )
        });
        let n = race.world.track.sample(race.pilots[i].distance);
        let mut offset = Vec3::from(v.shot.offset);
        offset.x = offset.x.clamp(
            -n.geometry.width as f32 * 0.65,
            n.geometry.width as f32 * 0.65,
        );
        if n.tunnel || n.geometry.shape_angle > 2. {
            offset.x = offset.x.clamp(-7., 7.);
            offset.y = offset.y.min(7.);
        }
        let target = pose.origin + pose.basis.y_axis;
        let desired = pose.origin + pose.basis * offset;
        let t = spaceracer::handling::smooth(0., 1.3, v.age) as f32;
        let mut pos = (pose.origin + pose.basis * entry.0).lerp(desired, t);
        if let Some(hit) = race.environment.trace(&race.obstacles, target, pos) {
            pos = hit.position + hit.normal * 0.7;
        }
        let rot =
            Quat::from_mat4(&glam::Mat4::look_at_rh(pos, target, pose.basis.y_axis).inverse());
        let rot = (Quat::from_mat3(&pose.basis) * entry.1)
            .slerp(rot, t)
            .normalize();
        let fitted =
            2. * ((v.shot.fov.to_radians() * 0.5).tan() * (16. / 9. / aspect).min(1.)).atan();
        (
            Camera {
                pos,
                target: pos - rot * Vec3::Z * 30.,
                fov_y: entry.2 + (fitted - entry.2) * t,
                near: 0.15,
            },
            rot * Vec3::Y,
        )
    }
}

impl Replay {
    /// Trackside: stands beside the road ahead of the ship, pans and zooms as
    /// it passes, then cuts to the next spot ahead. Drone: chases a point
    /// behind and above the ship at most DRONE_PACE of its speed, and cuts
    /// to a spot ahead once it has fallen too far back.
    fn free_shot(&mut self, race: &Race, i: usize, pose: Pose, age: f64, aspect: f32, crowds: &[Vec3]) -> Option<(Camera, Vec3)> {
        let v = race.drivers[i].victory.as_ref()?;
        let p = &race.pilots[i];
        let drone = v.shot.camera == "drone";
        let target = pose.origin + pose.basis.y_axis * 1.2;
        let speed = (p.speed as f32).max(60.);
        let dt = self.free.as_ref().map_or(0., |f| (age - f.age).clamp(0., 0.1)) as f32;
        let stale = match &self.free {
            None => true,
            Some(f) if f.cut != v.shot.cut || f.drone != drone => true,
            Some(f) => {
                let gap = f.pos.distance(target);
                if drone { gap > 170. } else {
                    // Behind the camera and far enough to look small.
                    let forward = pose.basis.z_axis;
                    (f.pos - target).dot(forward) < 0. && gap > speed * 0.45
                }
            }
        };
        if stale {
            let ahead = if drone { 70. } else { (speed * 1.25).clamp(120., 520.) };
            let pos = spot(race, i, p.distance + ahead as f64, drone, crowds)?;
            let velocity = if drone { pose.basis.z_axis * speed * DRONE_PACE } else { Vec3::ZERO };
            self.free = Some(Free { cut: v.shot.cut, drone, pos, velocity, fov: 0., age });
        }
        let f = self.free.as_mut()?;
        f.age = age;
        if f.drone {
            let n = race.world.track.sample(p.distance);
            let frame = n.frame(p.x);
            let goal = target - frame.z_axis * 22. + frame.y_axis * 9. + frame.x_axis * 7.;
            let mut want = (goal - f.pos) * 2.2;
            let cap = speed * DRONE_PACE;
            if want.length() > cap { want = want.normalize() * cap; }
            f.velocity = f.velocity.lerp(want, 1. - (-2.5 * dt).exp());
            let next = f.pos + f.velocity * dt;
            // A drone flies around rocks, not through them.
            f.pos = match race.environment.trace(&race.obstacles, f.pos, next) {
                Some(hit) => hit.position + hit.normal * 1.5,
                None => next,
            };
        }
        let gap = f.pos.distance(target).max(1.);
        let fitted = 2. * (FRAME_M * 0.5 / gap).atan();
        let lens = if f.drone { 58f32.to_radians() } else { fitted.clamp(9f32.to_radians(), 55f32.to_radians()) };
        let lens = 2. * ((lens * 0.5).tan() * (16. / 9. / aspect).min(1.)).atan();
        f.fov = if f.fov == 0. || stale { lens } else { f.fov + (lens - f.fov) * (1. - (-4. * dt).exp()) };
        Some((Camera { pos: f.pos, target, fov_y: f.fov, near: 0.15 }, Vec3::Y))
    }
}
/// A camera spot at track distance `d`: beside the road on the open side,
/// or inside tubes and tunnels; the drone starts above the road. Never
/// among spectators (`crowds`: viewing spots; the start grandstands line
/// the first and last few hundred metres).
fn spot(race: &Race, i: usize, d: f64, drone: bool, crowds: &[Vec3]) -> Option<Vec3> {
    let n = race.world.track.sample(d);
    let width = n.geometry.width;
    let enclosed = n.tunnel || n.geometry.shape_angle > 0.3;
    let length = race.world.track.length;
    let grandstands = d.rem_euclid(length) < 600. || d.rem_euclid(length) > length - 300.;
    let side = if (i + (d / 500.) as usize) % 2 == 0 { 1. } else { -1. };
    let look = n.point(0., 2.);
    let candidates = if drone {
        vec![n.point(side * width * 0.4, 16.), n.point(-side * width * 0.4, 16.)]
    } else if grandstands {
        // Over the road, above the stands' heads.
        vec![n.point(side * width * 0.3, 16.), n.point(0., 20.)]
    } else if enclosed {
        vec![n.point(side * width * 0.75, 4.), n.point(-side * width * 0.75, 4.)]
    } else {
        let b = n.geometry.basis();
        let beside = |s: f64, h: f32| n.geometry.p - b.x_axis * (s * (width + 14.)) as f32 + b.y_axis * h;
        vec![beside(side, 7.), beside(-side, 7.), beside(side, 22.), n.point(0., 18.)]
    };
    candidates.into_iter()
        .filter(|c| crowds.iter().all(|k| k.distance(*c) > 45.))
        .find(|&c| race.environment.trace(&race.obstacles, look, c).is_none())
        .or_else(|| Some(n.point(0., 14.)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finish_entry_is_continuous_and_split_lens_preserves_horizontal_fov() {
        let mut r = Race::new(35, "easy", "city", 1, 1);
        let pose = r.pose(0);
        let chase = Camera {
            pos: pose.origin + pose.basis * Vec3::new(0., 6., -20.),
            target: pose.origin,
            fov_y: 70f32.to_radians(),
            near: 0.15,
        };
        r.begin_victory(0);
        r.over = true;
        let mut replay = Replay::default();
        let (entry, up) = replay.update(&r, 0, pose, &chase, pose.basis.y_axis, 32. / 9., &[]);
        assert!(entry.pos.distance(chase.pos) < 0.001);
        assert!(
            (entry.target - entry.pos)
                .normalize()
                .dot((chase.target - chase.pos).normalize())
                > 0.9999
        );
        assert!(up.is_finite());
        for _ in 0..180 {
            r.step(&[]);
        }
        let (shot, _) = replay.update(&r, 0, r.pose(0), &chase, pose.basis.y_axis, 32. / 9., &[]);
        let expected = 2. * ((58f32.to_radians() * 0.5).tan() * 0.5).atan();
        assert!((shot.fov_y - expected).abs() < 0.0001);
        assert!(shot.pos.is_finite());
    }
}
