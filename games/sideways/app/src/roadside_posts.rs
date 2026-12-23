//! Lightweight roadside furniture yields at its mounting. A struck post
//! rotates around the foot, rebounds on the bank, then stays down.
use super::{HZ, Hit, Sweep};
use crate::roadside_crowds::Ground;
use glam::{Affine3A, Quat, Vec2, Vec3, Vec3Swizzles};
use render::{Gpu, Renderer, Scene};
use std::f32::consts::{FRAC_PI_2, TAU};

const DIRECTIONS: usize = 16;

#[derive(Clone, Copy)]
pub(crate) enum PostShape {
    Reflector,
    Ford,
    Arrow,
    Feather,
}

impl PostShape {
    // Visible height and the radius of the mounting, in metres.
    fn dimensions(self) -> (f32, f32) {
        match self {
            Self::Reflector => (1.12, 0.09),
            Self::Ford => (1.65, 0.075),
            Self::Arrow => (2.02, 0.055),
            Self::Feather => (3.70, 0.03),
        }
    }
}

struct Post {
    owner: usize,
    mesh: usize,
    rest: Affine3A,
    shape: PostShape,
    // Local contact angles sampled once, while the actual terrain triangles
    // are available. No stage or heightfield copy survives scene creation.
    stops: [f32; DIRECTIONS],
    fall: Option<Fall>,
}

struct Fall {
    axis: Vec3,
    limit: f32,
    speed: f32,
    angle: f32,
    previous: f32,
    fraction: f32,
    drawn: f32,
}

impl Fall {
    fn advance(&mut self, height: f32) {
        self.previous = self.angle;
        // A uniform rod has I = m L² / 3 around its base, gravity acts at
        // half length. Integrate the remaining fraction of the impact tick.
        let dt = (1.0 - self.fraction) / HZ;
        self.speed += (1.5 * 9.81 / height * self.angle.sin() - 0.85 * self.speed) * dt;
        self.angle += self.speed * dt;
        if self.angle >= self.limit {
            self.angle = self.limit;
            self.speed = -(self.speed * 0.16).min(1.7);
            if self.speed.abs() < 0.28 {
                self.speed = 0.0;
            }
        }
        self.angle = self.angle.max(0.0);
    }

    fn interpolated(&self, alpha: f32) -> f32 {
        let u = ((alpha - self.fraction) / (1.0 - self.fraction).max(1e-6)).clamp(0.0, 1.0);
        self.previous + (self.angle - self.previous) * u
    }
}

impl Post {
    fn impact(&self, car: &Sweep) -> Option<Hit> {
        let (height, radius) = self.shape.dimensions();
        let origin = Vec3::from(self.rest.translation);
        if matches!(self.shape, PostShape::Arrow) {
            // Contact the narrow stem or any part of the one-metre plate.
            let pole = car.hit(self.rest.transform_point3(Vec3::NEG_Z * 0.09), radius, 1.57);
            pole.into_iter()
                .chain((-2..=2).filter_map(|i| {
                    let base = self.rest.transform_point3(Vec3::new(i as f32 * 0.205, 0.92, 0.0));
                    car.hit(base, 0.105, 1.10)
                }))
                .min_by(|a, b| a.fraction.total_cmp(&b.fraction))
        } else {
            car.hit(origin, radius, height)
        }
    }

    fn topple(&self, hit: Hit) -> Option<Fall> {
        let (height, radius) = self.shape.dimensions();
        let approach = hit.velocity.dot(hit.normal);
        let direction = (hit.normal.xz() * approach + hit.velocity.xz() * 0.25).try_normalize()?;
        let azimuth = direction.y.atan2(direction.x).rem_euclid(TAU) * DIRECTIONS as f32 / TAU;
        let i = azimuth.floor() as usize;
        let a = self.stops[i % DIRECTIONS];
        let b = self.stops[(i + 1) % DIRECTIONS];
        let mut limit = a + (b - a) * azimuth.fract();
        if matches!(self.shape, PostShape::Arrow) {
            // On a side swipe the plate's lower corner lands before its tip.
            let across = self.rest.transform_vector3(Vec3::X).xz().dot(direction).abs();
            limit -= (across * 0.515).atan2(0.92 - radius);
        }
        let lever = (hit.point.y - self.rest.translation.y - radius).clamp(0.12, height);
        let speed = (3.0 * approach * lever / (height * height)).clamp(1.7, 23.0);
        Some(Fall {
            axis: Vec3::new(direction.y, 0.0, -direction.x),
            limit: limit.clamp(0.55, 2.50),
            speed,
            angle: 0.0,
            previous: 0.0,
            fraction: hit.fraction,
            drawn: 0.0,
        })
    }
}

#[derive(Default)]
pub(crate) struct Posts {
    posts: Vec<Post>,
    dirty: Vec<usize>,
}

impl Posts {
    /// Fixture cameras can line up with the exact installed posts.
    #[allow(dead_code)]
    pub fn positions(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.posts.iter().map(|post| Vec3::from(post.rest.translation))
    }

    pub fn hit_count(&self) -> usize {
        self.posts.iter().filter(|p| p.fall.is_some()).count()
    }

    pub fn register(
        &mut self,
        owner: usize,
        mesh: usize,
        rest: Affine3A,
        shape: PostShape,
        ground: &Ground<'_>,
    ) {
        let (height, _) = shape.dimensions();
        let base = Vec3::from(rest.translation);
        let stops = std::array::from_fn(|i| {
            let dir = Vec2::from_angle(TAU * i as f32 / DIRECTIONS as f32);
            let slope = [0.35, 0.68, 1.0]
                .into_iter()
                .filter_map(|f| {
                    let reach = f * height;
                    ground.height(base.xz() + dir * reach).map(|h| (h - base.y) / reach)
                })
                .reduce(f32::max)
                .unwrap_or(0.0);
            FRAC_PI_2 - slope.atan()
        });
        self.posts.push(Post { owner, mesh, rest, shape, stops, fall: None });
    }

    pub fn step(&mut self, sweeps: &[Sweep]) {
        for post in &mut self.posts {
            if let Some(fall) = &mut post.fall {
                fall.fraction = 0.0;
                if fall.speed == 0.0 {
                    fall.previous = fall.angle;
                    continue;
                }
            } else {
                let hit = sweeps
                    .iter()
                    .filter_map(|s| post.impact(s))
                    .min_by(|a, b| a.fraction.total_cmp(&b.fraction));
                post.fall = hit.and_then(|h| post.topple(h));
            }
            if let Some(fall) = &mut post.fall {
                fall.advance(post.shape.dimensions().0);
            }
        }
    }

    pub fn pose(&mut self, scene: &mut Scene, alpha: f32) {
        self.dirty.clear();
        for post in &mut self.posts {
            let Some(fall) = &mut post.fall else {
                continue;
            };
            let angle = fall.interpolated(alpha);
            if angle == fall.drawn {
                continue;
            }
            let pivot = Vec3::Y * post.shape.dimensions().1;
            let spin = Quat::from_axis_angle(fall.axis, angle);
            let rotation = spin * Quat::from_affine3a(&post.rest);
            let pos = Vec3::from(post.rest.translation) + pivot - spin * pivot;
            scene.update_instance(post.owner, post.mesh, Affine3A::from_rotation_translation(rotation, pos));
            self.dirty.push(post.owner);
            fall.drawn = angle;
        }
    }

    pub fn draw(
        &mut self,
        scene: &mut Scene,
        gpu: &Gpu,
        renderer: &Renderer,
        alpha: f32,
    ) -> Result<(), String> {
        self.pose(scene, alpha);
        for &owner in &self.dirty {
            renderer.update_instances(gpu, owner, &scene.instances[owner..owner + 1])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::{cluster::ClusterMesh, primitives, scene::GeometryCategory};

    fn impact() -> Sweep {
        Sweep {
            id: 0,
            half_extent: Vec3::new(0.9, 0.4, 2.0),
            boxes: Default::default(),
            previous: Affine3A::from_translation(Vec3::new(0., 0.7, 2.4)),
            current: Affine3A::from_translation(Vec3::new(0., 0.7, 1.9)),
        }
    }

    #[test]
    fn roadside_posts_interpolate_at_contact_bounce_and_stay_down() {
        for shape in [PostShape::Reflector, PostShape::Ford, PostShape::Arrow, PostShape::Feather] {
            let mut scene = Scene::default();
            let id = scene.add_mesh(&ClusterMesh::build(&[primitives::cube(0).part()]));
            scene.add_classified_instance(id, Affine3A::IDENTITY, GeometryCategory::Structures);
            let mut posts = Posts::default();
            posts.register(0, id, Affine3A::IDENTITY, shape, &Ground::new(&[], &[], &[]));
            let original = scene.instances[0];
            posts.step(&[impact()]);
            posts.pose(&mut scene, 0.1);
            assert_eq!(scene.instances[0].rows, original.rows, "must wait for actual bumper contact");
            posts.pose(&mut scene, 1.0);
            assert!(scene.instances[0].rows[2][1] < 0.0);
            let mut bounced = false;
            for _ in 0..300 {
                posts.step(&[]);
                let f = posts.posts[0].fall.as_ref().unwrap();
                assert!(f.angle >= 0.0 && f.angle <= f.limit);
                bounced |= f.speed < 0.0;
            }
            assert!(bounced);
            posts.pose(&mut scene, 1.0);
            let down = scene.instances[0];
            assert!(down.rows[2][1] < -0.99);
            assert_eq!(down.flags, original.flags);
            assert_eq!(down.first_cluster, original.first_cluster);
            assert!((down.sphere[3] - original.sphere[3]).abs() < 1e-5);
            posts.step(&[impact()]);
            posts.pose(&mut scene, 1.0);
            assert_eq!(scene.instances[0].rows, down.rows);
            assert!(posts.dirty.is_empty());
        }
    }

    #[test]
    fn bank_limits_fall_direction_and_chevron_plate_catches_grazing_car() {
        let mut post = Post {
            owner: 0,
            mesh: 0,
            rest: Affine3A::IDENTITY,
            shape: PostShape::Arrow,
            stops: [1.2; DIRECTIONS],
            fall: None,
        };
        let mut car = impact();
        car.previous.translation.x = 1.27;
        car.current.translation.x = 1.27;
        let hit = post.impact(&car).expect("chevron edge at bonnet height");
        let fall = post.topple(hit).unwrap();
        assert!((fall.limit - 1.2).abs() < 0.001);
        post.shape = PostShape::Reflector;
        assert!(post.impact(&car).is_none());
    }
}
