//! Fixed-tick roadside contacts shared by the desktop and browser clients.
//! The vehicle solver owns the cars. Lightweight roadside objects react to
//! those poses without changing tyre forces, the race RNG or the replay.
use glam::{Affine3A, Quat, Vec3};
use sideways::race::Race;

#[path = "roadside_posts.rs"]
mod posts;
pub(crate) use posts::{Loose, PostShape, Posts};

const HZ: f32 = 120.0;

/// Chassis-centred transforms, including the offset of the collision boxes
/// from the vehicle's axle origin. Car IDs are stable across camera changes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sweep {
    pub id: usize,
    pub previous: Affine3A,
    pub current: Affine3A,
    pub half_extent: Vec3,
    /// Local centre and half size relative to the chassis-centred pose.
    /// The authored rally vehicles have one body box and at most one cab.
    pub boxes: [(Vec3, Vec3); 3],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub point: Vec3,
    pub velocity: Vec3,
    /// Points from the vehicle surface towards the struck object.
    pub normal: Vec3,
    /// First contact within this physics tick, from zero to one.
    pub fraction: f32,
}

#[derive(Clone, Copy)]
struct Body {
    pose: Affine3A,
    half: Vec3,
    penalty: f64,
    ghost: bool,
}

#[derive(Default)]
pub(crate) struct Traffic {
    tick: Option<(u32, u64, i32, i32)>,
    previous: Vec<Body>,
    sweeps: Vec<Sweep>,
}

impl Traffic {
    pub fn new(race: &Race) -> Self {
        let mut traffic = Self::default();
        traffic.step(race);
        traffic
    }

    pub fn advance(
        &mut self,
        race: &Race,
        posts: &mut Posts,
        audience: &mut crate::roadside_crowds::Audience,
    ) {
        let sweeps = self.step(race);
        posts.step(sweeps);
        audience.step(sweeps, &race.phys, race.frame as f32 / HZ);
    }

    /// Observe the initial grid, then every 120 Hz tick, once for all views.
    pub fn step(&mut self, race: &Race) -> &[Sweep] {
        let tick = (race.round, race.frame, race.stage.noise_seed, race.stage.detail_seed);
        self.sweeps.clear();
        if self.tick == Some(tick) {
            return &self.sweeps;
        }
        let continuous = self.tick.is_some_and(|(round, frame, noise, detail)| {
            round == tick.0 && frame.checked_add(1) == Some(tick.1) && noise == tick.2 && detail == tick.3
        });
        if !continuous {
            self.previous.clear();
        }
        self.tick = Some(tick);
        for (id, player) in race.players.iter().enumerate() {
            let car = &player.car;
            let xf = car.pose(&race.phys);
            let rotation = Quat::from_array(xf.rotation.to_array());
            let pos = Vec3::from_array(xf.translation.to_array());
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            let mut boxes = [(Vec3::ZERO, Vec3::ZERO); 3];
            for (slot, &[w, h, d, x, y, z]) in car.spec.boxes.iter().enumerate() {
                let center = Vec3::new(x as f32, y as f32, z as f32);
                let half = Vec3::new(w as f32, h as f32, d as f32) * 0.5;
                if car.spec.boxes.len() <= boxes.len() {
                    boxes[slot] = (center, half);
                }
                lo = lo.min(center - half);
                hi = hi.max(center + half);
            }
            let center = (lo + hi) * 0.5;
            for (offset, half) in &mut boxes {
                if *half != Vec3::ZERO {
                    *offset -= center;
                }
            }
            let now = Body {
                pose: Affine3A::from_rotation_translation(rotation, pos + rotation * center),
                half: (hi - lo) * 0.5,
                penalty: player.penalty,
                ghost: player.ghost > 0.0,
            };
            if let Some(slot) = self.previous.get_mut(id) {
                let old = std::mem::replace(slot, now);
                // A recovery can be only a few metres away. Check the game
                // event as well as a travel bound, even with contact disabled.
                if now.ghost
                    || now.penalty > old.penalty
                    || now.half != old.half
                    || old.pose.translation.distance_squared(now.pose.translation) > 4.0
                {
                    continue;
                }
                self.sweeps.push(Sweep {
                    id,
                    previous: old.pose,
                    current: now.pose,
                    half_extent: now.half,
                    boxes,
                });
            } else {
                self.previous.push(now);
            }
        }
        self.previous.truncate(race.players.len());
        &self.sweeps
    }
}

/// Closest points on a finite segment and an axis-aligned box. The derivative
/// of squared distance along the segment is monotone. In the common upright
/// case its zero is found on the first or second iteration.
fn closest(start: Vec3, segment: Vec3, half: Vec3) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..10 {
        let t = (lo + hi) * 0.5;
        let p = start + segment * t;
        let q = p.clamp(-half, half);
        let slope = segment.dot(p - q);
        if slope.abs() < 1e-8 {
            return (p, q);
        }
        if slope > 0.0 {
            hi = t;
        } else {
            lo = t;
        }
    }
    let p = start + segment * ((lo + hi) * 0.5);
    (p, p.clamp(-half, half))
}

impl Sweep {
    pub fn boxes(&self) -> impl Iterator<Item = (Vec3, Vec3)> {
        let mut boxes = self.boxes;
        if boxes[0].1 == Vec3::ZERO {
            boxes[0] = (Vec3::ZERO, self.half_extent);
        }
        boxes.into_iter().filter(|(_, half)| *half != Vec3::ZERO)
    }

    /// Sweep the moving, rotating chassis against a vertical capsule.
    /// Conservative advancement limits each step by both translation and
    /// angular travel, so a pole can be struck between rendered positions.
    pub fn hit(&self, base: Vec3, radius: f32, height: f32) -> Option<Hit> {
        let start = Vec3::from(self.previous.translation);
        let end = Vec3::from(self.current.translation);
        let centre = base + Vec3::Y * (0.5 * height);
        let extent = self.half_extent.length();
        let travel = start.distance(end);
        if start.distance_squared(centre) > (extent + travel + height * 0.5 + radius).powi(2) {
            return None;
        }
        let a = Quat::from_affine3a(&self.previous).normalize();
        let b = Quat::from_affine3a(&self.current).normalize();
        let bound = travel + a.angle_between(b).abs() * extent;
        if bound < 1e-5 {
            return None;
        }
        let spine = Vec3::Y * (0.5 * height - radius).max(0.0);
        self.boxes()
            .filter_map(|(offset, half)| {
                let mut fraction = 0.0;
                for _ in 0..18 {
                    let rot = a.slerp(b, fraction);
                    let origin = start.lerp(end, fraction);
                    let inv = rot.conjugate();
                    let (p, q) = closest(inv * (centre - spine - origin) - offset, inv * (spine * 2.0), half);
                    let separation = p - q;
                    let gap = separation.length() - radius;
                    if gap <= 0.002 {
                        let local = q + offset;
                        let velocity = (self.current.transform_point3(local)
                            - self.previous.transform_point3(local))
                            * HZ;
                        let normal = rot * separation.try_normalize()?;
                        if velocity.dot(normal) <= 0.12 {
                            return None;
                        }
                        return Some(Hit { point: origin + rot * local, velocity, normal, fraction });
                    }
                    fraction += gap / bound;
                    if fraction > 1.0 {
                        return None;
                    }
                }
                None
            })
            .min_by(|a, b| a.fraction.total_cmp(&b.fraction))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crossing(start: Vec3, end: Vec3) -> Sweep {
        Sweep {
            id: 1,
            previous: Affine3A::from_translation(start),
            current: Affine3A::from_translation(end),
            half_extent: Vec3::new(0.9, 0.5, 2.0),
            boxes: Default::default(),
        }
    }

    #[test]
    fn swept_hits_resolve_first_contact_both_ways_and_reject_air_and_misses() {
        for sign in [-1.0, 1.0] {
            let car = crossing(Vec3::new(0., 0.75, sign * 4.), Vec3::new(0., 0.75, -sign * 4.));
            let hit = car.hit(Vec3::ZERO, 0.1, 1.12).unwrap();
            assert!((hit.fraction - (4.0 - 2.1) / 8.).abs() < 0.001);
            assert!((hit.point.z - sign * 0.1).abs() < 0.002);
            assert!(hit.normal.z * sign < -0.99);
            assert!(hit.velocity.z * sign < -900.);
            assert!(car.hit(Vec3::X * 1.1, 0.1, 1.12).is_none());
            assert!(car.hit(Vec3::NEG_Y * 2.0, 0.1, 1.12).is_none());
        }
        let overlap = Vec3::new(0., 0.75, 2.05);
        assert!(crossing(overlap, overlap).hit(Vec3::ZERO, 0.1, 1.12).is_none());
        assert!(crossing(overlap, overlap + Vec3::Z).hit(Vec3::ZERO, 0.1, 1.12).is_none());
    }

    #[test]
    fn rotating_corner_strikes_without_translation_and_cab_does_not_fill_bonnet() {
        let p = Vec3::Y * 0.7;
        let mut turn = crossing(p, p);
        turn.current = Affine3A::from_rotation_translation(Quat::from_rotation_y(0.22), p);
        let hit = turn.hit(Vec3::new(1.1, 0., 1.8), 0.075, 1.7).unwrap();
        assert!(hit.velocity.x > 10.0 && hit.fraction > 0.0 && hit.fraction < 1.0);
        let mut car = crossing(Vec3::new(0., 0.8, 2.4), Vec3::new(0., 0.8, 1.6));
        car.boxes[0] = (Vec3::NEG_Y * 0.25, Vec3::new(0.9, 0.25, 2.0));
        car.boxes[1] = (Vec3::Y * 0.25, Vec3::new(0.7, 0.25, 1.0));
        assert!(car.hit(Vec3::Y * 0.95, 0.08, 0.7).is_none());
        assert!(car.hit(Vec3::ZERO, 0.08, 1.65).unwrap().point.y <= 0.801);
    }

    #[test]
    fn sweep_history_drops_recoveries_ghosts_skips_and_stage_changes() {
        use sideways::{
            race::Settings,
            spec::{Cars, DEFAULT_CARS},
        };
        let mut race = Race::new(
            1,
            Settings { stage_km: 0.2, bots: 1, rivals: 1, ..Default::default() },
            Cars::parse(DEFAULT_CARS).unwrap(),
        );
        let mut traffic = Traffic::default();
        assert!(traffic.step(&race).is_empty());
        race.frame += 1;
        let cars = traffic.step(&race);
        assert_eq!(cars.len(), 2);
        assert_eq!(cars[0].boxes().count(), race.players[0].car.spec.boxes.len());
        assert!(traffic.step(&race).is_empty());
        race.players[0].penalty += 5.;
        race.frame += 1;
        assert_eq!(traffic.step(&race).iter().map(|s| s.id).collect::<Vec<_>>(), [1]);
        race.players[1].ghost = 1.;
        race.frame += 1;
        assert_eq!(traffic.step(&race).iter().map(|s| s.id).collect::<Vec<_>>(), [0]);
        race.frame += 2;
        assert!(traffic.step(&race).is_empty());
        race.round += 1;
        race.frame += 1;
        assert!(traffic.step(&race).is_empty());
    }
}
