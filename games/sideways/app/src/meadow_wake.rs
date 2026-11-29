//! A short contact history per car, sampled at physics ticks. Two adjoining
//! swept segments approximate the last 0.4 s of travel, including corners.
use glam::{Vec2, Vec3};
use render::meadow::Bend;
use std::collections::VecDeque;

const RECOVERY_TICKS: usize = 48;

#[derive(Clone, Copy)]
struct Sample {
    position: Vec3,
    direction: Vec2,
    pressure: f32,
    radius: f32,
}

#[derive(Default)]
pub(super) struct Trail {
    samples: VecDeque<Sample>,
    last: u64,
}

impl Trail {
    pub fn clear(&mut self) { self.samples.clear(); }

    pub fn observe(&mut self, tick: u64, ground: Vec3, velocity: Vec2, wheelbase: f32, track: f32) {
        let speed = velocity.length();
        if speed < 0.25 || !speed.is_finite() || !ground.is_finite() { return; }
        let direction = velocity / speed;
        let position = ground + Vec3::new(direction.x, 0.0, direction.y) * (wheelbase * 0.34);
        let sample = Sample {
            position, direction, pressure: (speed / 4.0).min(1.0),
            radius: track * 0.5 + 0.38,
        };
        // A landing or a new pass starts at its real point of contact.
        if self.last.checked_add(1) != Some(tick) { self.samples.clear(); }
        if self.samples.len() >= RECOVERY_TICKS + 2 { self.samples.pop_front(); }
        self.samples.push_back(sample);
        self.last = tick;
    }

    fn sample(&self, tick: f64, now: f64) -> Sample {
        let first = self.last - (self.samples.len() - 1) as u64;
        let tick = tick.clamp(first as f64, self.last as f64);
        let index = (tick - first as f64) as usize;
        let a = self.samples[index];
        let b = self.samples[(index + 1).min(self.samples.len() - 1)];
        let t = tick.fract() as f32;
        let age = ((now - tick) as f32 / RECOVERY_TICKS as f32).clamp(0.0, 1.0);
        let recovery = 1.0 - age * age * (3.0 - 2.0 * age);
        Sample {
            position: a.position.lerp(b.position, t),
            direction: a.direction.lerp(b.direction, t),
            pressure: (a.pressure + t * (b.pressure - a.pressure)) * recovery,
            radius: a.radius + t * (b.radius - a.radius),
        }
    }

    pub fn segments(&self, now: f64, out: &mut Vec<Bend>) {
        if self.samples.is_empty() || now - self.last as f64 >= RECOVERY_TICKS as f64 { return; }
        let first = (self.last - (self.samples.len() - 1) as u64) as f64;
        if now < first { return; }
        let times = [now - RECOVERY_TICKS as f64, now - RECOVERY_TICKS as f64 * 0.5, now];
        for (index, span) in times.windows(2).enumerate() {
            let a = self.sample(span[0], now);
            let b = self.sample(span[1], now);
            let along = Vec2::new(b.position.x - a.position.x, b.position.z - a.position.z);
            // The leading cap stays in contact even on the first stationary
            // sample after braking. A second coincident cap carries no extra force.
            if index == 0 && along.length_squared() < 1e-8 { continue; }
            let direction = along.try_normalize().or_else(|| b.direction.try_normalize());
            if let Some(direction) = direction {
                out.push(Bend {
                    start: a.position, end: b.position, direction,
                    radius: a.radius.max(b.radius), pressure: [a.pressure, b.pressure],
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swept_contact_turns_interpolates_and_recovers_after_liftoff() {
        let mut trail = Trail::default();
        let mut bends = Vec::new();
        for tick in 0..=48 {
            let t = tick as f32 * 0.1;
            let (p,v) = if tick <= 24 { (Vec3::X*t, Vec2::X*12.0) }
                else { (Vec3::new(2.4,0.0,t-2.4), Vec2::Y*12.0) };
            trail.observe(tick, p, v, 2.6, 1.5);
        }
        trail.segments(47.5, &mut bends);
        assert_eq!(bends.len(), 2);
        assert!(bends[0].direction.x > 0.99 && bends[1].direction.y > 0.8);
        assert_eq!(bends[0].end, bends[1].start);
        assert!((bends[1].end.z - (2.35 + 2.6 * 0.34)).abs() < 0.0001);
        assert!(bends[0].pressure[0] < 0.01 && bends[1].pressure[1] > 0.99);
        bends.clear(); trail.segments(72.0, &mut bends);
        assert!((bends.last().unwrap().pressure[1] - 0.5).abs() < 0.001);
        bends.clear(); trail.segments(96.0, &mut bends);
        assert!(bends.is_empty());
        trail.observe(101, Vec3::Z*30.0, -Vec2::Y*10.0, 2.6, 1.5);
        trail.segments(101.0, &mut bends);
        assert_eq!(bends.len(),1);
        assert_eq!(bends[0].direction,-Vec2::Y);
        assert_eq!(bends[0].start,bends[0].end);
    }
}
