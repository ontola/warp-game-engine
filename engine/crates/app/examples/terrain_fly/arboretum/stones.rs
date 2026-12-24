//! One-shot camera throws. Plan against the static surface on release, so a
//! skipped draw cannot miss a contact and pausing never advances a splash.
use super::{Affine3A, Frame, Quat, Scene, SlotId, Slots, Vec3, terrain_field};
use render::{primitives, scene::Material, water::Wakes};

const STONES: usize = 6;
const DROPS: usize = 14;
const SLOTS: usize = STONES * (1 + DROPS);
const GRAVITY: Vec3 = Vec3::new(0., -9.81, 0.);

pub(super) struct Meshes {
    pool: Slots,
    ids: [Option<SlotId>; SLOTS],
    stone: usize,
    drop: usize,
}

impl Meshes {
    pub fn load(scene: &mut Scene, ground: u32) -> Self {
        // Share the terrain's rock face albedo and normal. The pebble's
        // UVs turn with it, so the grain stays fixed during the throw.
        let rock = scene.materials[ground as usize].layer + 3;
        let stone = scene.add_material(Material {
            tint: [0.65, 0.62, 0.58],
            layer: rock,
            roughness: 0.72,
            flags: 0,
            scale: 1.,
            metal: 0.,
        });
        let drop = scene.add_material(Material {
            tint: [0.58, 0.74, 0.79],
            layer: -1,
            roughness: 0.16,
            flags: 0,
            scale: 1.,
            metal: 0.,
        });
        Self {
            stone: scene.add_mesh(&primitives::hewn_block(stone, 6, 0.42, 0.075, 72).mesh()),
            drop: scene.add_mesh(&primitives::sphere(drop, 4, 5).mesh()),
            pool: Slots::reserve(scene, SLOTS),
            ids: [None; SLOTS],
        }
    }
}

struct Flight {
    start: Vec3,
    velocity: Vec3,
    release: f32,
    end: f32,
    splash: Option<(Vec3, Vec3)>,
}

impl Flight {
    fn at(&self, t: f32) -> Vec3 {
        self.start + (self.velocity + 0.5 * GRAVITY * t) * t
    }

    fn plan(
        eye: Vec3,
        forward: Vec3,
        release: f32,
        ground: impl Fn(Vec3) -> terrain_field::Sample,
    ) -> Self {
        // Aim the low arc at the first ground under the centre of the view.
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let start = eye + forward * 0.4 + right * 0.28 - right.cross(forward) * 0.24;
        let target = (1..=104)
            .map(|k| eye + forward * (k as f32 * 0.25))
            .find(|&p| p.y <= ground(p).pos.y)
            .unwrap_or(eye + forward * 26.);
        let t = (target.distance(start) / 15.5).max(0.15);
        let velocity = (target - start) / t - 0.5 * GRAVITY * t;
        let mut shot = Self {
            start,
            velocity,
            release,
            end: release + 4.,
            splash: None,
        };
        // Trace the actual arc too. A bank or an emerged boulder stops the
        // throw before the water behind it. Refine the first crossing.
        for k in 1..=480 {
            let mut hi = k as f32 / 120.;
            let p = shot.at(hi);
            if p.y > ground(p).pos.y {
                continue;
            }
            let mut lo = hi - 1. / 120.;
            for _ in 0..6 {
                let mid = 0.5 * (hi + lo);
                let p = shot.at(mid);
                if p.y > ground(p).pos.y {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            shot.end = release + hi;
            let p = shot.at(hi);
            let surface = ground(p);
            if surface.water > 0.01 {
                let drift = Vec3::new(surface.current.x, 0., surface.current.y) * 0.28
                    + velocity.with_y(0.) * 0.04;
                shot.splash = Some((p.with_y(surface.pos.y), drift));
            }
            break;
        }
        shot
    }

    fn pose(&self, poses: &mut [Option<Affine3A>], time: f32) {
        let age = time - self.release;
        if age < 0. {
            return;
        }
        let t = time - self.end;
        if t < 0. {
            let spin = Quat::from_rotation_x(11. * age) * Quat::from_rotation_z(7. * age);
            let pose = Affine3A::from_scale_rotation_translation(
                Vec3::new(0.18, 0.12, 0.15),
                spin,
                self.at(age),
            );
            poses[0] = Some(pose);
        } else if let Some((point, drift)) = self.splash {
            // A small fan of sunlit droplets rises from the same point as
            // the expanding wave. Fall back under gravity in under a second.
            for k in 0..DROPS {
                let a = k as f32 * 2.4 + self.release;
                let v = drift
                    + Vec3::new(a.sin(), 0., a.cos()) * (0.55 + 0.45 * (k % 3) as f32)
                    + Vec3::Y * (1.3 + 0.37 * ((5 * k) % 8) as f32);
                let delta = (v + 0.5 * GRAVITY * t) * t;
                if delta.y < 0. {
                    continue;
                }
                let radius = (0.014 + 0.004 * (k % 4) as f32) * (1. - t);
                let pose = Affine3A::from_scale_rotation_translation(
                    Vec3::new(1., 1.6, 1.) * radius,
                    Quat::from_rotation_arc(Vec3::Y, (v + GRAVITY * t).normalize_or(Vec3::Y)),
                    point + delta,
                );
                poses[1 + k] = Some(pose);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Throws {
    flights: [Option<Flight>; STONES],
    wakes: Wakes,
    source: u32,
}

impl Throws {
    pub fn throw(
        &mut self,
        eye: Vec3,
        forward: Vec3,
        time: f32,
        ground: impl Fn(Vec3) -> terrain_field::Sample,
    ) {
        self.expire(time);
        let Some(slot) = self.flights.iter_mut().find(|f| f.is_none()) else {
            return;
        };
        let shot = Flight::plan(eye, forward, time, ground);
        if let Some((point, _)) = shot.splash {
            // Wakes filters future contacts until their sub-tick impact time.
            self.source = self.source.wrapping_add(1);
            self.wakes.disturb(self.source, point, shot.end.into(), 1.);
        }
        *slot = Some(shot);
    }

    fn expire(&mut self, time: f32) {
        self.wakes.expire(time.into());
        for slot in &mut self.flights {
            if let Some(shot) = slot
                && time >= shot.end + if shot.splash.is_some() { 0.8 } else { 0. }
            {
                *slot = None;
            }
        }
    }

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        scene: &mut Scene,
        meshes: &mut Meshes,
        time: f32,
    ) -> Result<(), String> {
        if self.flights.iter().all(Option::is_none) && self.wakes.is_empty() {
            return Ok(());
        }
        let gpu = frame.gpu.clone();
        let Some(renderer) = frame.renderer_mut() else {
            return Ok(());
        };
        self.expire(time);
        renderer.set_water_wakes(&gpu, &self.wakes, time.into());
        // Analytic poses already use fractional render time, as does the water.
        // Keep each droplet's instance identity for motion vectors, even
        // when other drops land or another stone is thrown between frames.
        let mut poses = [None; SLOTS];
        for (flight, dst) in self.flights.iter().zip(poses.chunks_exact_mut(1 + DROPS)) {
            if let Some(shot) = flight {
                shot.pose(dst, time);
            }
        }
        for (i, (pose, id)) in poses.into_iter().zip(&mut meshes.ids).enumerate() {
            let mesh = if i % (1 + DROPS) == 0 {
                meshes.stone
            } else {
                meshes.drop
            };
            match (pose, *id) {
                (Some(pose), Some(slot)) => meshes.pool.set(scene, slot, mesh, pose),
                (Some(pose), None) => *id = meshes.pool.add(scene, mesh, pose),
                (None, Some(slot)) => {
                    meshes.pool.remove(scene, slot);
                    *id = None;
                }
                (None, None) => {}
            }
        }
        meshes.pool.flush(&gpu, renderer, scene)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Relative, so the demo also builds as a module of another game.
    use super::super::{super::{DEFAULT_STYLE, Fly, World}, Inspector};
    use app::{Buttons, Controls, Game};

    #[test]
    fn one_press_lands_in_the_water_at_both_bookmarks() {
        for key in [7, 8] {
            let mut fly = Fly::unbuilt(115, DEFAULT_STYLE, World::default());
            fly.inspector = Some(Inspector::new(0.));
            assert!(fly.function_key(key));
            fly.tick(&[Controls {
                pressed: Buttons(Buttons::WEST),
                ..Default::default()
            }]);
            fly.tick(&[Controls {
                held: Buttons(Buttons::WEST),
                ..Default::default()
            }]);
            let throws = &fly.inspector.as_ref().unwrap().stones;
            assert_eq!(throws.wakes.len(), 1);
            assert_eq!(throws.flights.iter().flatten().count(), 1);
            let shot = throws.flights[0].as_ref().unwrap();
            let (point, _) = shot.splash.unwrap();
            let surface = fly.sample(point.x, point.z);
            assert!(surface.water > 0.1);
            assert!((point.y - surface.pos.y).abs() < 0.01);
            assert!((point - fly.pos).normalize().dot(fly.forward()) > 0.999);
            assert!((0.4..2.0).contains(&shot.end));
            let mut in_air = [None; 1 + DROPS];
            shot.pose(&mut in_air, shot.end - 0.01);
            assert!(in_air[0].is_some() && in_air[1..].iter().all(Option::is_none));
            let mut splash = [None; 1 + DROPS];
            shot.pose(&mut splash, shot.end + 0.1);
            assert!(splash[0].is_none() && splash[1..].iter().all(Option::is_some));
        }
    }

    #[test]
    fn dry_land_stops_a_stone_without_a_wake() {
        let mut throws = Throws::default();
        let mut ground = terrain_field::eval(0., 0., 0.02, 115, &terrain_field::Style::swiss());
        ground.pos.y = 0.;
        ground.water = 0.;
        throws.throw(
            Vec3::Y * 2.,
            Vec3::new(0., -0.5, -1.).normalize(),
            0.,
            |_| ground,
        );
        assert!(throws.wakes.is_empty());
        assert!(throws.flights[0].as_ref().unwrap().end < 0.5);
        throws.expire(0.5);
        assert!(throws.flights.iter().all(Option::is_none));
    }
}
