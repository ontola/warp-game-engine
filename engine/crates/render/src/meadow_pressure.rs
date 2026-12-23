//! Short-lived pressures on a meadow. One oriented rectangle per moving body,
//! shared by every camera. No per-blade or world-sized CPU state.
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::collections::{BTreeMap, VecDeque};

/// Oriented ground contact for a body above the meadow. Dimensions are metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    /// Stable throughout the life of a body, independent of draw order.
    pub id: u32,
    /// World-space ground point below the centre of the body.
    pub center: Vec3,
    /// Unit world XZ direction along the length of the body.
    pub forward: Vec2,
    /// Half width, half length.
    pub half_extent: Vec2,
}

const RECOVERY: f64 = 1.25;
const MAX_SAMPLES: usize = 512;
const MAX_TRAIL: usize = 48;
// Current + last presented. Two header words, then at most two words for a
// trail's bounds/count and two per oriented sample. Indices fit in 15 bits.
pub(super) const WORDS: usize = 2 * (2 + 4 * MAX_SAMPLES);
type Word = [f32; 4];

#[derive(Clone, Copy)]
struct Sample {
    footprint: Footprint,
    seconds: f64,
}

impl Sample {
    fn strength(self, now: f64) -> f32 {
        // Stay down immediately behind the contact, then ease upright.
        let t = (((now - self.seconds) - 0.08) / (RECOVERY - 0.08)).clamp(0.0, 1.0) as f32;
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

#[derive(Default)]
struct Trail(VecDeque<Sample>);

impl Trail {
    fn update(&mut self, now: f64, footprint: Footprint, limit: usize) {
        while self.0.back().is_some_and(|p| now - p.seconds >= RECOVERY) {
            self.0.pop_back();
        }
        let next = Sample { footprint, seconds: now };
        if let Some(last) = self.0.pop_front() {
            let dt = now - last.seconds;
            let distance = last.footprint.center.distance(footprint.center);
            // A respawn or a large time skip must never mow a straight path
            // to the new location. Interpolate through dropped render frames.
            if dt > 0.3 || distance > (2.0 + 100.0 * dt as f32).min(16.0) {
                self.0.clear();
            } else if dt > 0.0
                && (distance > 0.001 || last.footprint.forward.dot(footprint.forward) < 0.99999)
            {
                let spacing = (footprint.half_extent.min_element() * 1.3).clamp(0.25, 1.5);
                let steps = ((distance / spacing).ceil() as usize).clamp(1, 16);
                for i in 0..steps {
                    let t = i as f32 / steps as f32;
                    let center = last.footprint.center.lerp(footprint.center, t);
                    let forward =
                        last.footprint.forward.lerp(footprint.forward, t).normalize_or(footprint.forward);
                    if self.0.front().is_none_or(|p| {
                        p.footprint.center.distance(center) >= spacing * 0.6
                            || p.footprint.forward.dot(forward) < 0.97
                    }) {
                        self.0.push_front(Sample {
                            seconds: last.seconds + dt * f64::from(t),
                            footprint: Footprint { center, forward, ..footprint },
                        });
                    }
                }
            }
        }
        self.0.push_front(next);
        self.0.truncate(limit);
    }

    fn pack(&self, now: f64, output: &mut Vec<Word>) -> (Vec2, Vec2) {
        let start = output.len();
        output.push([0.0; 4]);
        output.push([self.0.len() as f32, 0.0, 0.0, 0.0]);
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        for sample in &self.0 {
            let Footprint { center, forward, half_extent, .. } = sample.footprint;
            let half = forward.abs() * half_extent.y + forward.perp().abs() * half_extent.x;
            lo = lo.min(center.xz() - half);
            hi = hi.max(center.xz() + half);
            output.push(center.extend(sample.strength(now)).to_array());
            output.push([forward.x, forward.y, half_extent.x, half_extent.y]);
        }
        output[start] = [lo.x, lo.y, hi.x, hi.y];
        (lo, hi)
    }
}

#[derive(Default)]
pub(super) struct Pressure {
    trails: BTreeMap<u32, Trail>,
    seconds: Option<f64>,
    presented: Vec<Word>,
    pub(super) upload: Vec<Word>,
    pub(super) previous_offset: i32,
}

impl Pressure {
    pub(super) fn record(&mut self, seconds: f64, footprints: &[Footprint]) -> Result<(), String> {
        if !seconds.is_finite()
            || footprints.len() > MAX_SAMPLES
            || footprints.iter().any(|p| {
                !p.center.is_finite()
                    || !p.forward.is_normalized()
                    || !p.half_extent.is_finite()
                    || p.half_extent.min_element() <= 0.0
            })
        {
            return Err("invalid meadow footprint, time or count".into());
        }
        if footprints.iter().enumerate().any(|(i, f)| footprints[..i].iter().any(|other| other.id == f.id)) {
            return Err("duplicate meadow footprint id".into());
        }
        if self.seconds.is_some_and(|last| seconds < last) {
            self.trails.clear();
            self.presented.clear();
        }
        self.seconds = Some(seconds);
        self.trails.retain(|id, _| footprints.iter().any(|f| f.id == *id));
        let limit = MAX_TRAIL.min(MAX_SAMPLES / footprints.len().max(1));
        for &footprint in footprints {
            self.trails.entry(footprint.id).or_default().update(seconds, footprint, limit);
        }
        Ok(())
    }

    pub(super) fn samples(&self) -> impl Iterator<Item = (Footprint, f32)> {
        let now = self.seconds.unwrap_or_default();
        self.trails.values().flat_map(|t| t.0.iter()).map(move |s| (s.footprint, s.strength(now)))
    }

    pub(super) fn update(&mut self, seconds: f64, footprints: &[Footprint]) -> Result<(), String> {
        self.record(seconds, footprints)?;
        self.upload.clear();
        self.upload.push([footprints.len() as f32, 0.0, 0.0, 0.0]);
        if !self.trails.is_empty() {
            self.upload.push([0.0; 4]);
            let mut lo = Vec2::splat(f32::INFINITY);
            let mut hi = -lo;
            for trail in self.trails.values() {
                let (low, high) = trail.pack(seconds, &mut self.upload);
                lo = lo.min(low);
                hi = hi.max(high);
            }
            self.upload[1] = [lo.x, lo.y, hi.x, hi.y];
        }
        self.previous_offset = 0;
        if !self.presented.is_empty() && self.upload != self.presented {
            self.previous_offset = self.upload.len() as i32;
            self.upload.extend_from_slice(&self.presented);
        }
        debug_assert!(self.upload.len() <= WORDS && WORDS < 1 << 15);
        Ok(())
    }

    pub(super) fn finish_frame(&mut self) {
        if self.previous_offset > 0 {
            self.upload.truncate(self.previous_offset as usize);
            self.previous_offset = 0;
        }
        self.presented.clone_from(&self.upload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(id: u32, x: f32) -> Footprint {
        Footprint { id, center: Vec3::X * x, forward: Vec2::NEG_Y, half_extent: Vec2::new(0.9, 2.0) }
    }

    #[test]
    fn paused_and_reordered_bodies_keep_history_and_identity() {
        let mut p = Pressure::default();
        let bodies = [body(12, 0.0), body(7, 40.0)];
        p.update(0.0, &bodies).unwrap();
        let first = p.upload.clone();
        p.finish_frame();
        p.update(0.0, &[bodies[1], bodies[0]]).unwrap();
        assert_eq!(p.upload, first);
        assert_eq!(p.previous_offset, 0);
        p.update(0.12, &[body(7, 40.0), body(12, 6.0)]).unwrap();
        let moving = p.previous_offset as usize;
        assert_eq!(&p.upload[moving..], first.as_slice());
        assert_eq!(p.trails[&7].0.len(), 1);
        let samples = &p.trails[&12].0;
        assert!(samples.len() >= 5, "a sideways slide must cover the gaps");
        for (a, b) in samples.iter().zip(samples.iter().skip(1)) {
            assert!(a.footprint.center.distance(b.footprint.center) < 1.8);
        }
        p.finish_frame();
        assert_eq!(p.previous_offset, 0);
        assert_eq!(p.upload.len(), moving);
        p.update(0.12, &[body(12, 6.0), body(7, 40.0)]).unwrap();
        assert_eq!(p.upload, p.presented);
    }

    #[test]
    fn stationary_contact_persists_but_trails_recover_and_teleports_do_not_sweep() {
        let mut p = Pressure::default();
        p.update(0.0, &[body(1, 0.0)]).unwrap();
        p.update(0.1, &[body(1, 4.0)]).unwrap();
        let first = *p.trails[&1].0.back().unwrap();
        assert_eq!(first.strength(0.0), 1.0);
        assert!(first.strength(0.3) > first.strength(0.6));
        assert_eq!(first.strength(RECOVERY), 0.0);
        for tick in 2..20 {
            p.update(tick as f64 * 0.1, &[body(1, 4.0)]).unwrap();
        }
        assert_eq!(p.trails[&1].0.len(), 1);
        assert_eq!(p.trails[&1].0[0].strength(1.9), 1.0);
        p.update(2.0, &[body(1, 100.0)]).unwrap();
        assert_eq!(p.trails[&1].0.len(), 1);
        p.finish_frame();
        p.update(0.0, &[body(1, 98.0)]).unwrap();
        assert_eq!(p.trails[&1].0.len(), 1);
        assert_eq!(p.previous_offset, 0);
    }

    #[test]
    fn bounded_recording_validates_all_inputs_before_mutating_state() {
        let mut p = Pressure::default();
        let mut bodies: Vec<_> = (0..MAX_SAMPLES as u32).map(|id| body(id, id as f32)).collect();
        p.update(0.0, &bodies).unwrap();
        p.finish_frame();
        bodies[0].center.z = -1.0;
        p.update(0.1, &bodies).unwrap();
        assert_eq!(p.upload.len(), WORDS);
        let before = p.upload.clone();
        assert!(p.update(0.2, &[body(1, 0.0), body(1, 1.0)]).is_err());
        assert!(p.update(f64::NAN, &[]).is_err());
        assert!(p.update(0.2, &[body(3, f32::NAN)]).is_err());
        assert_eq!(p.upload, before);
    }
}
