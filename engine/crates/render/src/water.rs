//! Short-lived surface disturbances in world space. Physics supplies the
//! samples, all views see the same interpolated trails on the water.
use crate::Gpu;
use glam::Vec3;
use std::collections::VecDeque;

const CAPACITY: usize = 32;
// Header, stroke pairs and a final vec4 for the terrain wave clock.
pub(crate) const TERRAIN_WORDS: u32 = 2 + 2 * CAPACITY as u32;
const LIFETIME: f64 = 0.90;

#[derive(Clone, Copy)]
struct Segment {
    source: u32,
    start: Vec3,
    end: Vec3,
    from: f64,
    to: f64,
    energy: f32,
}

/// One trail per moving contact, split at bends and gaps. Time is simulation
/// time in seconds. Clear the trails when the world or its clock resets.
#[derive(Default)]
pub struct Wakes {
    segments: VecDeque<Segment>,
}

impl Wakes {
    pub fn clear(&mut self) {
        self.segments.clear();
    }

    pub fn expire(&mut self, now: f64) {
        self.segments.retain(|s| now - s.to < LIFETIME);
    }

    pub fn disturb(&mut self, source: u32, at: Vec3, time: f64, energy: f32) {
        if !at.is_finite() || !time.is_finite() || !energy.is_finite() || energy <= 0.0 {
            return;
        }
        let energy = energy.min(1.);
        let (mut start, mut from) = (at, time);
        if let Some(last) = self.segments.iter_mut().rev().find(|s| s.source == source) {
            if time <= last.to {
                return;
            }
            if time - last.to <= 0.035 && at.distance_squared(last.end) < 1.0 {
                let path = last.end - last.start;
                let step = at - last.end;
                let aligned = path.length_squared() < 0.01
                    || path.dot(step) > 0.94 * path.length() * step.length();
                if time - last.from < 0.19 && aligned {
                    last.end = at;
                    last.to = time;
                    last.energy = last.energy.max(energy);
                    return;
                }
                (start, from) = (last.end, last.to);
            }
        }
        if self.segments.len() == CAPACITY {
            self.segments.pop_front();
        }
        self.segments.push_back(Segment { source, start, end: at, from, to: time, energy });
    }

    pub fn len(&self) -> usize { self.segments.len() }
    pub fn is_empty(&self) -> bool { self.segments.is_empty() }

    // Two vec4s per stroke. Relative ages preserve precision late in a race.
    pub(crate) fn pack(&self, now: f64) -> [[f32; 4]; 1 + CAPACITY * 2] {
        let mut data = [[0.; 4]; 1 + CAPACITY * 2];
        let mut n = 0;
        for s in &self.segments {
            if s.from > now || now - s.to >= LIFETIME {
                continue;
            }
            let t = ((now - s.from) / (s.to - s.from).max(1e-8)).clamp(0., 1.) as f32;
            let end = s.start.lerp(s.end, t);
            data[1 + n * 2] = [s.start.x, s.start.z, end.x, end.z];
            data[2 + n * 2] = [(now - s.from) as f32, (now - s.to).max(0.) as f32, end.y, s.energy];
            n += 1;
        }
        data[0] = [n as f32, LIFETIME as f32, 0., 0.];
        data
    }
}

pub(crate) struct WakeBuffer {
    pub buffer: wgpu::Buffer,
    active: bool,
}

impl WakeBuffer {
    pub fn new(gpu: &Gpu) -> Self {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water wakes"),
            size: (1 + 2 * CAPACITY) as u64 * 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { buffer, active: false }
    }

    pub fn update(&mut self, gpu: &Gpu, wakes: &Wakes, time: f64) {
        if !self.active && wakes.is_empty() { return; }
        let data = wakes.pack(time);
        let count = data[0][0] as usize;
        if self.active || count > 0 {
            gpu.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&data[..1 + count * 2]));
        }
        self.active = count > 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trails_interpolate_and_never_bridge_teleports_or_rewinds() {
        let mut wakes = Wakes::default();
        wakes.disturb(1, Vec3::ZERO, 10., 0.7);
        wakes.disturb(1, Vec3::X * 0.4, 10.02, 0.7);
        assert_eq!(wakes.len(), 1);
        assert_eq!(wakes.pack(9.99)[0][0], 0.);
        assert!((wakes.pack(10.01)[1][2] - 0.2).abs() < 1e-5);
        wakes.disturb(1, Vec3::X * 40., 10.03, 1.);
        assert_eq!(wakes.pack(10.04)[3], [40., 0., 40., 0.]);
        wakes.disturb(1, Vec3::X * 41., 10.02, 1.);
        assert_eq!(wakes.len(), 2);
        wakes.expire(11.);
        assert!(wakes.is_empty());
    }

    #[test]
    fn wake_upload_is_bounded_even_for_many_emitters() {
        let mut wakes = Wakes::default();
        for source in 0..100 { wakes.disturb(source, Vec3::X, 0., 0.8); }
        assert_eq!(wakes.pack(0.1)[0][0] as usize, CAPACITY);
        assert_eq!(wakes.pack(1.)[0][0], 0.);
        wakes.clear();
        assert!(wakes.is_empty());
    }
}
