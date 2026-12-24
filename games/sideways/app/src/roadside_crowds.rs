//! Roadside Warp Humans. The route chooses safe viewing spots once. All
//! cameras share one GPU crowd and one clock, independent of the race RNG.
#[path = "roadside_ground.rs"]
mod ground;
pub(crate) use ground::Ground;
#[path = "roadside_falls.rs"]
mod falls;

use glam::{Vec2, Vec3};
use render::{
    Gpu, Renderer, Scene,
    crowd::{Crowd, Dance, Seat},
};
use sideways::stage::Stage;
use std::sync::{Arc, Mutex};

const ACTOR_BUDGET: usize = 256;
const ROAD_CLEARANCE: f32 = 4.0;
// Adaptive 50% rendering puts a 150 px roadside spectator at 75 px. Keep
// the face visible through the approach, including the first grid view.
const DETAIL_ABOVE_PX: u16 = 56;

#[derive(Clone, Debug, PartialEq)]
struct Spectator {
    id: u32,
    position: Vec3,
    yaw: f32,
    height: f32,
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
fn random(id: u32, salt: u32) -> f32 {
    (hash(id ^ salt.wrapping_mul(0x9e3779b9)) >> 8) as f32 / 16777216.0
}
fn vec(p: gdcompat::math::V3) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}

fn supported(stage: &Stage, ground: &Ground, p: Vec2, yaw: f32, stature: f32) -> Option<f32> {
    if !ground.clear(p) || stage.landmarks.iter().any(|l| l.occupies(p.x, p.y, 0.75)) {
        return None;
    }
    // Sample the nearest road again, in case another section passes closer.
    let near = stage.locate(gdcompat::math::v3(p.x, 0.0, p.y), -1);
    let edge = near.offset.abs() - stage.width_at(near.along);
    if near.index < 0 || !(ROAD_CLEARANCE as f64..=7.5).contains(&edge) {
        return None;
    }

    let side = Vec2::new(yaw.cos(), -yaw.sin());
    let forward = Vec2::new(-side.y, side.x);
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    // The animation is upright. Require solid support under both toes and
    // heels, and avoid banks low enough to hide the spectators from the road.
    for sideways in [-0.16, 0.16] {
        for depth in [-0.13, 0.18] {
            let foot = p + (side * sideways + forward * depth) * (stature / 1.76);
            let y = ground.height(foot)?;
            if stage.water_level(foot.x as f64, foot.y as f64) > y as f64 - 0.15 {
                return None;
            }
            lo = lo.min(y);
            hi = hi.max(y);
        }
    }
    if hi - lo > 0.055 || lo < near.height as f32 - 0.65 {
        return None;
    }
    Some((hi + lo) * 0.5 - 0.012)
}

fn placements(stage: &Stage, ground: &Ground) -> Vec<Spectator> {
    let seed = hash(stage.detail_seed as u32 ^ stage.noise_seed as u32);
    let mut result: Vec<Spectator> = Vec::new();
    let mut group = 0u32;
    let mut gather = |anchors: &[f64], signs: &[f32], desired: usize, span: f64| {
        let group_seed = hash(seed ^ group.wrapping_mul(0x63d83595));
        group += 1;
        let mut best = Vec::new();
        // Search both verges around a bend. A cliff or a wet bank can shrink
        // or skip a gathering instead of moving it into the driving corridor.
        'search: for &anchor in anchors {
            for &sign in signs {
                let mut candidate = Vec::new();
                // Sample a wider interval at the gates more densely. A rise
                // before the finish can leave few level places on the lip.
                let attempts = desired * 5 + span as usize * 3;
                for slot in 0..attempts {
                    let id = hash(group_seed ^ slot as u32);
                    let along = anchor + (random(id, 2) as f64 - 0.5) * span;
                    let center = vec(stage.point_at(along));
                    let direction = vec(stage.dir_at(along));
                    let right = Vec3::new(-direction.z, 0.0, direction.x).normalize();
                    let away = stage.width_at(along) as f32 + 4.3 + random(id, 3) * 2.9;
                    let p = center + right * away * sign;
                    let xz = Vec2::new(p.x, p.z);
                    if result
                        .iter()
                        .chain(candidate.iter())
                        .any(|other: &Spectator| {
                            Vec2::new(other.position.x, other.position.z).distance_squared(xz)
                                < 0.92 * 0.92
                        })
                    {
                        continue;
                    }
                    // Look up the road towards approaching drivers.
                    let facing = vec(stage.point_at(along - 3. - random(id, 4) as f64 * 5.)) - p;
                    let yaw = facing.x.atan2(facing.z) + (random(id, 6) - 0.5) * 0.26;
                    let height = 1.54 + random(id, 5) * 0.44;
                    let Some(y) = supported(stage, ground, xz, yaw, height) else {
                        continue;
                    };
                    candidate.push(Spectator {
                        id,
                        position: Vec3::new(p.x, y, p.z),
                        yaw,
                        height,
                    });
                    if candidate.len() == desired {
                        break;
                    }
                }
                if candidate.len() > best.len() {
                    best = candidate;
                }
                if best.len() == desired {
                    break 'search;
                }
            }
        }
        let count = best.len().min(ACTOR_BUDGET - result.len());
        if count >= 3 {
            result.extend(best.into_iter().take(count));
        }
    };
    if stage.finish > 38. {
        for sign in [-1., 1.] {
            gather(&[16., 24., 34.], &[sign], 13, 17.);
            // Straddle the crest and landing zone so both sets of fans
            // are visible on approach. The final candidate reaches 36 m
            // into the straight runout if the gate itself is too steep.
            gather(&[stage.finish - 4., stage.finish + 14.], &[sign], 16, 44.);
        }
    }
    // Distribute a bounded number of groups over the entire route, including
    // long stages. Keep the two largest cheering sections near turns.
    let sections = (stage.finish / 175.).round().clamp(0., 15.) as usize;
    for i in 0..sections {
        let at = (i + 1) as f64 * stage.finish / (sections + 1) as f64;
        let radius = (at - 60.).min(stage.finish - at - 60.).clamp(0., 36.);
        let mut anchors = [
            at - radius,
            at - radius * 0.5,
            at,
            at + radius * 0.5,
            at + radius,
        ];
        anchors.sort_by(|a, b| {
            stage
                .curvature_at(*b)
                .abs()
                .total_cmp(&stage.curvature_at(*a).abs())
        });
        let mut sides = [-1., 1.];
        if random(seed, i as u32 + 10) < 0.5 {
            sides.reverse();
        }
        let large = i % 7 == 2;
        let count = if large {
            24
        } else {
            7 + (random(seed, i as u32 + 43) * 5.) as usize
        };
        gather(&anchors, &sides, count, if large { 24. } else { 13. });
    }
    result
}

fn seat(p: &Spectator) -> Seat {
    Seat {
        pos: p.position,
        yaw: p.yaw,
        scale: p.height,
        width: 1.,
        phase: random(p.id, 8),
        tempo: random(p.id, 9),
        hop: 0.03 + 0.37 * random(p.id, 10).powi(3),
        // The procedural human pass draws its own geometry. The pose
        // slots require valid mesh references but submit no triangles.
        body: 0,
        arms: 0,
    }
}

// Some fans wear the team's colours. Others keep their generated outfit.
const TEAM_COLOURS: [[f32; 3]; 6] = [
    [0.98, 0.22, 0.08],
    [0.97, 0.75, 0.08],
    [0.05, 0.69, 0.67],
    [0.14, 0.47, 0.98],
    [0.94, 0.93, 0.85],
    [0.92, 0.21, 0.40],
];

struct Pool {
    seats: Vec<Seat>,
    seed: u64,
    crowd: Mutex<Crowd>,
    falls: Mutex<falls::Falls>,
}

// A graphics worker prepares the same pool on startup and after graphics
// changes. Only one owner uses it at a time, including on a failed rebuild
// where the current scene and renderer must still be usable.
#[derive(Clone, Default)]
pub(crate) struct Audience(Option<Arc<Pool>>);

impl Audience {
    pub(crate) fn new(scene: &mut Scene, stage: &Stage, ground: &Ground) -> Self {
        if std::env::var("SIDEWAYS_CROWDS").as_deref() == Ok("0") {
            return Self::default();
        }
        Self::from_stage(scene, stage, ground)
    }

    fn from_stage(scene: &mut Scene, stage: &Stage, ground: &Ground) -> Self {
        let seats: Vec<_> = placements(stage, ground).iter().map(seat).collect();
        if seats.is_empty() {
            return Self::default();
        }
        let seed = ((stage.noise_seed as u32 as u64) << 32) | stage.detail_seed as u32 as u64;
        let crowd = Mutex::new(Crowd::reserve(scene, seats.len()));
        let falls = Mutex::new(falls::Falls::new(seats.len()));
        Self(Some(Arc::new(Pool { seats, seed, crowd, falls })))
    }

    pub(crate) fn seats(&self) -> &[Seat] {
        self.0.as_ref().map_or(&[], |pool| &pool.seats)
    }

    /// One physics tick, independent of how many views get rendered.
    pub(crate) fn step(&self, sweeps: &[crate::roadside_hits::Sweep], road: &sideways::physics::Physics, seconds: f32) -> usize {
        let Some(pool) = &self.0 else { return 0; };
        let mut falls = pool.falls.lock().unwrap_or_else(|e| e.into_inner());
        falls.step(sweeps, road, seconds, pool.seed, &pool.seats)
    }

    pub(crate) fn hit_count(&self) -> usize {
        self.0.as_ref().map_or(0, |p| p.falls.lock().unwrap_or_else(|e| e.into_inner()).count())
    }

    /// Build the human pipelines and upload the seat table with the stage.
    /// On a renderer rebuild, the incoming device also needs all identities.
    pub(crate) fn prepare(
        &self,
        scene: &Scene,
        gpu: &Gpu,
        renderer: &Renderer,
    ) -> Result<(), String> {
        if let Some(pool) = &self.0 {
            let mut crowd = pool.crowd.lock().unwrap_or_else(|e| e.into_inner());
            pool.seat_crowd(scene, &mut crowd);
            crowd.flush(gpu, renderer, 0.)?;
            drop(crowd); // The renderer owns the shared detail page.
            renderer.preload_crowd_detail(gpu, DETAIL_ABOVE_PX)?;
            let falls = pool.falls.lock().unwrap_or_else(|e| e.into_inner());
            renderer.update_crowd_poses(gpu, &falls.resting)?;
        }
        Ok(())
    }

    /// One shared reaction per frame. Nearest car distance changes smoothly
    /// even as the lead swaps. The GPU varies the gestures for each fan.
    pub(crate) fn animate(
        &self,
        gpu: &Gpu,
        renderer: &Renderer,
        seconds: f32,
        cars: impl IntoIterator<Item = Vec3>,
    ) -> Result<(), String> {
        self.animate_at(gpu, renderer, seconds, cars, 1.)
    }

    /// The music the fans jump to.
    pub(crate) fn dance(&self, dance: Dance) {
        if let Some(pool) = &self.0 {
            pool.crowd.lock().unwrap_or_else(|e| e.into_inner()).dance(dance);
            pool.falls.lock().unwrap_or_else(|e| e.into_inner()).dance = dance;
        }
    }

    pub(crate) fn animate_at(
        &self,
        gpu: &Gpu,
        renderer: &Renderer,
        seconds: f32,
        cars: impl IntoIterator<Item = Vec3>,
        alpha: f32,
    ) -> Result<(), String> {
        if let Some(pool) = &self.0 {
            let mut crowd = pool.crowd.lock().unwrap_or_else(|e| e.into_inner());
            crowd.mood(excitement(self.seats(), cars), 0.);
            crowd.flush(gpu, renderer, seconds)?;
            drop(crowd);
            let mut falls = pool.falls.lock().unwrap_or_else(|e| e.into_inner());
            renderer.update_crowd_poses(gpu, falls.poses(alpha))?;
        }
        Ok(())
    }
}

impl Pool {
    fn seat_crowd(&self, scene: &Scene, crowd: &mut Crowd) {
        crowd.set_seats(scene, &self.seats, Vec2::ZERO);
        crowd.set_humans(self.seed, &self.seats);
        crowd.enable_physical_poses();
        for i in 0..self.seats.len() {
            let roll = hash(self.seed as u32 ^ i as u32) as usize % 10;
            if let Some(&colour) = TEAM_COLOURS.get(roll) {
                crowd.set_human_shirt(i, colour);
            }
        }
        crowd.mood(0.9, 0.);
    }
}

fn excitement(seats: &[Seat], cars: impl IntoIterator<Item = Vec3>) -> f32 {
    let d2 = cars
        .into_iter()
        .flat_map(|car| seats.iter().map(move |s| s.pos.distance_squared(car)))
        .fold(f32::INFINITY, f32::min);
    let approach = ((48. - d2.sqrt()) / 32.).clamp(0., 1.);
    0.35 + 0.65 * approach * approach * (3. - 2. * approach)
}

pub(crate) fn metadata(scene: &Scene) -> serde_json::Value {
    scene.crowd.map(|pool|serde_json::json!({"enabled":true,"quality":"warp_humans",
        "actors":pool.capacity,"actor_capacity":ACTOR_BUDGET,"scope":"one shared world pool, per-view culling",
        "detail_above_render_px":DETAIL_ABOVE_PX,
        "placement":"supported terrain triangles, road/water/obstacle rejection","collidable":true,
        "contact":"swept chassis, articulated Warp Human, one-way vehicle response"
    })).unwrap_or(serde_json::json!({"enabled":false}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sideways::{
        builder::{Chunk, terrain_chunk},
        stage::CHUNK,
    };

    fn stage_and_chunks() -> (Stage, Vec<Chunk>) {
        let stage = Stage::generate(&mut gdcompat::Pcg::new(1), 1600.0);
        let mut cells = std::collections::BTreeSet::new();
        for along in (0..1600).step_by(20) {
            let p = stage.point_at(along as f64);
            let cell = (
                (p.x / CHUNK as f32).floor() as i32,
                (p.z / CHUNK as f32).floor() as i32,
            );
            for dx in -1..=1 {
                for dz in -1..=1 {
                    cells.insert((cell.0 + dx, cell.1 + dz));
                }
            }
        }
        let chunks = cells
            .into_iter()
            .map(|cell| terrain_chunk(&stage, cell))
            .collect();
        (stage, chunks)
    }

    #[test]
    fn supported_roadside_groups_match_on_web_and_native() {
        let (stage, mut chunks) = stage_and_chunks();
        let ground = Ground::new(&chunks, &[], &[]);
        let a = placements(&stage, &ground);
        assert!(a.len() >= 32 && a.len() <= ACTOR_BUDGET);
        let mut starts = 0;
        let mut finishes = 0;
        for (i, p) in a.iter().enumerate() {
            let q = Vec2::new(p.position.x, p.position.z);
            assert_eq!(
                supported(&stage, &ground, q, p.yaw, p.height),
                Some(p.position.y)
            );
            assert!(
                a[..i]
                    .iter()
                    .all(|other| other.position.distance(p.position) >= 0.92)
            );
            let near = stage.locate(
                gdcompat::math::v3(p.position.x, p.position.y, p.position.z),
                -1,
            );
            assert!(near.offset.abs() >= stage.width_at(near.along) + ROAD_CLEARANCE as f64);
            let across = vec(stage.point_at(near.along)) - p.position;
            let facing = Vec3::new(p.yaw.sin(), 0., p.yaw.cos());
            assert!(facing.dot(across.normalize()) > 0.35);
            if near.along < 44. {
                starts += 1;
            }
            if near.along > stage.finish - 30. {
                finishes += 1;
            }
        }
        assert!(
            starts >= 6 && finishes >= 6,
            "{starts} by the start and {finishes} by the finish"
        );
        let (mut trees, mut rocks) = (Vec::new(), Vec::new());
        for c in &mut chunks {
            trees.append(&mut c.trees);
            rocks.append(&mut c.rocks);
        }
        let web = Ground::new(&chunks, &trees, &rocks);
        assert_eq!(a, placements(&stage, &web));
    }

    #[test]
    fn warp_humans_share_one_pool_and_cheer_as_cars_approach() {
        let (stage, chunks) = stage_and_chunks();
        let mut scene = Scene::default();
        scene.add_mesh(&render::cluster::ClusterMesh::default());
        let fans = Audience::from_stage(&mut scene, &stage, &Ground::new(&chunks, &[], &[]));
        let pool = fans.0.as_ref().unwrap();
        let mut crowd = pool.crowd.lock().unwrap();
        pool.seat_crowd(&scene, &mut crowd);
        assert!(crowd.uses_humans());
        assert_eq!(scene.instances.len(), 2 * crowd.len());
        assert_eq!(metadata(&scene)["actors"], crowd.len());
        let first = crowd.human(0).unwrap();
        assert!(
            (1..crowd.len()).any(|i| crowd.human(i).unwrap().shirt_color() != first.shirt_color())
        );
        let seats = fans.seats();
        let p = seats[0].pos;
        let far = p + Vec3::Y * 200.;
        assert!(excitement(seats, [far]) < excitement(seats, [far, p]));
        assert_eq!(excitement(seats, [far, p]), excitement(seats, [p, far]));
        let sample = |time| first.standing_pose(&seats[0], time, 1., 0., true, &Default::default()).wrists;
        assert_ne!(sample(0.), sample(0.35));
    }
}
