//! Lightweight roadside furniture yields at its mounting. A struck post
//! rotates around the foot, rebounds on the bank, then stays down. Loose
//! props (hay bales, cones) fly with Warp's shared `physics::knockdown`,
//! the same module as Donut Patrol's street props. None of it touches the
//! cars: the race and its replay stay exactly as they were.
use super::{HZ, Hit, Sweep};
use crate::roadside_crowds::Ground;
use glam::{Affine3A, Quat, Vec2, Vec3, Vec3Swizzles};
use physics::knockdown::{self, Knockdown};
use render::{Gpu, Renderer, Scene};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Loose roadside props.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loose {
    /// A rectangular straw bale, 1.2 m long, on the inside of a hairpin.
    Bale,
    /// A 70 cm traffic cone lining the start.
    Cone,
    /// A folding rally board, graphics facing local +Z.
    Board,
}

impl Loose {
    fn kind(self) -> knockdown::Kind {
        match self {
            Self::Board => knockdown::Kind { half: Vec3::new(1.25, 0.445, 0.23), mass: 9.0, give: 0.0, lift: 0.24, tall: false, pointed: false },
            Self::Bale => knockdown::Kind { half: Vec3::new(0.6, 0.23, 0.25), mass: 22.0, give: 0.0, lift: 0.3, tall: false, pointed: false },
            Self::Cone => knockdown::Kind { half: Vec3::new(0.18, 0.35, 0.18), mass: 3.5, give: 0.0, lift: 0.45, tall: false, pointed: true },
        }
    }
}

/// Ground heights sampled around each loose prop when the stage is built
/// (the terrain chunks are not kept), 2 m apart, 48 m around, read back
/// bilinearly: a cone struck at rally speed can fly 40 m. Beyond the samples
/// a prop lands at the lowest foot height of the stage's loose props.
const SAMPLE: f32 = 2.0;
const AROUND: i32 = 24;

struct Sampled<'a>(&'a HashMap<(i32, i32), f32>, f32);

impl knockdown::Ground for Sampled<'_> {
    fn floor(&self, p: Vec3) -> f32 {
        let (gx, gz) = (p.x / SAMPLE, p.z / SAMPLE);
        let (x0, z0) = (gx.floor() as i32, gz.floor() as i32);
        let (fx, fz) = (gx - x0 as f32, gz - z0 as f32);
        let at = |x: i32, z: i32| self.0.get(&(x, z)).copied();
        match (at(x0, z0), at(x0 + 1, z0), at(x0, z0 + 1), at(x0 + 1, z0 + 1)) {
            (Some(a), Some(b), Some(c), Some(d)) => {
                let near = a + (b - a) * fx;
                let far = c + (d - c) * fx;
                near + (far - near) * fz
            }
            _ => self.1,
        }
    }
}

struct LooseProp {
    owner: usize,
    mesh: usize,
    previous: (Vec3, Quat),
    current: (Vec3, Quat),
    drawn: f32,
}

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
    knockdown: Knockdown,
    kinds: Vec<(Loose, usize)>,
    loose: Vec<LooseProp>,
    heights: HashMap<(i32, i32), f32>,
    lowest: f32,
    /// Loose props that moved in the last tick (drawn between ticks).
    animating: Vec<u32>,
}

impl Posts {
    /// Fixture cameras can line up with the exact installed posts.
    #[allow(dead_code)]
    pub fn positions(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.posts.iter().map(|post| Vec3::from(post.rest.translation))
    }

    pub fn hit_count(&self) -> usize {
        self.posts.iter().filter(|p| p.fall.is_some()).count()
            + (0..self.loose.len() as u32).filter(|&i| !self.knockdown.prop(i).standing()).count()
    }

    /// A loose prop standing at `rest` (yaw only), drawn by instance `owner`.
    pub fn register_loose(&mut self, owner: usize, mesh: usize, rest: Affine3A, loose: Loose, ground: &Ground<'_>) {
        let kind = match self.kinds.iter().find(|(l, _)| *l == loose) {
            Some(&(_, k)) => k,
            None => {
                let k = match loose {
                    Loose::Board => self.knockdown.add_box_kind(loose.kind()),
                    Loose::Cone | Loose::Bale => self.knockdown.add_kind(loose.kind()),
                };
                self.kinds.push((loose, k));
                k
            }
        };
        let foot = Vec3::from(rest.translation);
        let (_, rotation, _) = rest.to_scale_rotation_translation();
        let (yaw, _, _) = rotation.to_euler(glam::EulerRot::YXZ);
        self.knockdown.add(kind, foot, yaw);
        if self.loose.is_empty() { self.lowest = foot.y; }
        self.lowest = self.lowest.min(foot.y);
        let (cx, cz) = ((foot.x / SAMPLE).round() as i32, (foot.z / SAMPLE).round() as i32);
        for x in cx - AROUND..=cx + AROUND {
            for z in cz - AROUND..=cz + AROUND {
                if self.heights.contains_key(&(x, z)) { continue; }
                if let Some(h) = ground.height(Vec2::new(x as f32 * SAMPLE, z as f32 * SAMPLE)) {
                    self.heights.insert((x, z), h);
                }
            }
        }
        let pose = (foot, rotation);
        self.loose.push(LooseProp { owner, mesh, previous: pose, current: pose, drawn: 2.0 });
    }

    fn step_loose(&mut self, sweeps: &[Sweep]) {
        if self.loose.is_empty() { return; }
        let cars: Vec<knockdown::Car> = sweeps.iter().map(|s| {
            let (_, rotation, center) = s.current.to_scale_rotation_translation();
            let velocity = (center - Vec3::from(s.previous.translation)) * HZ;
            knockdown::Car { id: s.id as u32, center, rotation, half: s.half_extent, velocity, mass: 1250.0 }
        }).collect();
        self.knockdown.strike(&cars);
        for &id in &self.animating {
            let prop = &mut self.loose[id as usize];
            prop.previous = prop.current;
        }
        let moved = self.knockdown.step(1.0 / HZ, &Sampled(&self.heights, self.lowest));
        for &id in &moved {
            let prop = &mut self.loose[id as usize];
            if !self.animating.contains(&id) { prop.previous = prop.current; }
            prop.current = self.knockdown.pose(id);
            prop.drawn = -1.0;
        }
        self.animating = moved;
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
        self.step_loose(sweeps);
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
        for prop in &mut self.loose {
            if prop.drawn == alpha || prop.drawn >= 2.0 { continue; }
            let a = alpha.clamp(0.0, 1.0);
            let pos = prop.previous.0.lerp(prop.current.0, a);
            let rotation = prop.previous.1.slerp(prop.current.1, a);
            scene.update_instance(prop.owner, prop.mesh, Affine3A::from_rotation_translation(rotation, pos));
            self.dirty.push(prop.owner);
            // At rest both poses agree: draw it once more, then leave it.
            prop.drawn = if prop.previous == prop.current { 2.0 } else { alpha };
        }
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
    fn a_car_sends_a_cone_flying_and_it_lands_on_the_ground_drawn_between_ticks() {
        let mut scene = Scene::default();
        let id = scene.add_mesh(&ClusterMesh::build(&[primitives::cube(0).part()]));
        let rest = Affine3A::from_translation(Vec3::new(0.0, 0.0, -1.0));
        scene.add_classified_instance(id, rest, GeometryCategory::Structures);
        let mut posts = Posts::default();
        posts.register_loose(0, id, rest, Loose::Cone, &Ground::new(&[], &[], &[]));
        let original = scene.instances[0];
        // 20 m/s at 120 Hz: the bumper reaches the cone in a few ticks.
        let mut car = impact();
        let mut hit_after = None;
        for tick in 0..30 {
            car.previous = car.current;
            car.current.translation.z -= 20.0 / HZ;
            posts.step(&[car.clone()]);
            if hit_after.is_none() && posts.hit_count() == 1 { hit_after = Some(tick); }
        }
        assert!(hit_after.is_some(), "the cone must be struck");
        posts.pose(&mut scene, 0.5);
        assert_ne!(scene.instances[0].rows, original.rows, "a flying cone is drawn where it is");
        let (flying, _) = posts.knockdown.pose(0);
        assert!(flying.z < -3.0, "thrown ahead of the car, got {flying}");
        for _ in 0..1200 { posts.step(&[]); }
        let (rest_at, _) = posts.knockdown.pose(0);
        assert!(rest_at.y.abs() < 0.4, "lies on the ground, not on its tip, got {rest_at}");
        assert!(posts.animating.is_empty(), "comes to rest");
        posts.pose(&mut scene, 1.0);
        posts.pose(&mut scene, 1.0);
        assert!(posts.dirty.is_empty(), "a prop at rest is not redrawn");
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
