//! Craters where shells, rockets and missiles hit the ground. A crater lies on
//! the ground and doesn't cut into it: its floor has the normals of a bowl and
//! is dark, its rim does stand up, and earth and clods lie flung round it.
use crate::soldiers::lie;
use glam::{Affine3A, Quat, Vec3};
use render::cluster::Vertex;
use render::primitives::Primitive;

/// How many lie there at once, large and small; the oldest of a kind goes first.
pub const LARGE: usize = 40;
pub const SMALL: usize = 220;
/// Shapes, and grounds: soil and pavement.
pub const SHAPES: usize = 3;
pub const GROUNDS: usize = 2;

#[derive(Clone, Copy, Debug)]
pub struct Crater { at: Vec3, up: Vec3, size: f32, pub shape: usize, pub ground: usize }

#[derive(Default)]
pub struct Craters { large: Vec<Crater>, small: Vec<Crater>, made: usize }

impl Craters {
    /// Something hit at `pos` and digs a hole of this radius, metres.
    pub fn dig(&mut self, pos: Vec3, size: f32, paved: bool, ground: &impl Fn(f32, f32) -> f32) {
        let (at, up) = lie(pos, ground);
        // On a roof or against a wall there is no ground to dig in, nor on a cliff.
        if pos.y > at.y + 1.0 || up.y < 0.6 { return; }
        // In a hole that is there already it makes no new one.
        if self.large.iter().chain(&self.small).any(|c| c.size >= size * 0.8 && c.at.distance(at) < c.size * 0.75) { return; }
        self.made += 1;
        let c = Crater { at, up, size, shape: self.made % SHAPES, ground: usize::from(paved) };
        let (all, most) = if size > 1.5 { (&mut self.large, LARGE) } else { (&mut self.small, SMALL) };
        if all.len() >= most { all.remove(0); }
        all.push(c);
    }

    /// The `n`th place for one, and where it is drawn for who looks from `eye`.
    pub fn get(&self, n: usize, eye: Vec3) -> Option<(Affine3A, Crater)> {
        let c = *if n < LARGE { self.large.get(n) } else { self.small.get(n - LARGE) }?;
        // Clear of the ground by more than its coarser patches far off are out.
        let lift = 0.03 + c.at.distance(eye) * 0.0005;
        let turn = Quat::from_rotation_arc(Vec3::Y, c.up) * Quat::from_rotation_y(c.at.x * 1.7 + c.at.z);
        Some((Affine3A::from_scale_rotation_translation(Vec3::splat(c.size), turn, c.at + Vec3::Y * lift), c))
    }
}

fn hash(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9E37_79B1);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}

/// One of radius 1: `[floor, rim, flung]` are its materials.
pub fn shape(seed: u32, [floor, rim, flung]: [u32; 3]) -> Vec<Primitive> {
    const N: u32 = 36;
    let wave = |a: f32| 0.07 * (a * 3.0 + seed as f32).sin() + 0.05 * (a * 7.0 + seed as f32 * 2.3).sin();
    // Radius, height and the slope of the ground it stands for.
    let bowl = [(0.0, 0.0, 0.0), (0.25, 0.0, 0.35), (0.5, 0.0, 0.75), (0.72, 0.005, 1.0), (0.86, 0.02, 0.9)];
    let edge = [(0.86, 0.02, 0.9), (0.96, 0.10, 0.5), (1.05, 0.13, 0.0), (1.20, 0.08, -0.5), (1.42, 0.015, -0.22)];
    let sheet = |material: u32, rings: &[(f32, f32, f32)]| {
        let mut p = Primitive { material, ..Default::default() };
        for (j, &(r, y, slope)) in rings.iter().enumerate() {
            for i in 0..N {
                let a = i as f32 / N as f32 * std::f32::consts::TAU;
                let rough = (hash(seed * 977 + i * 31 + (r * 100.0) as u32 * 7) - 0.5) * 0.10 * f32::from(r > 0.0);
                let r = r * (1.0 + wave(a)) + rough * 0.5;
                let (s, c) = a.sin_cos();
                let n = Vec3::new(-c * (slope + rough * 3.0), 1.0, -s * (slope + rough * 3.0)).normalize();
                p.vertices.push(Vertex { pos: [c * r, y * (1.0 + rough * 4.0), s * r], normal: n.to_array(), uv: [c * r, s * r] });
                if j > 0 {
                    let (b, d) = ((j as u32 - 1) * N, j as u32 * N);
                    let k = (i + 1) % N;
                    p.indices.extend([b + i, d + k, d + i, b + i, b + k, d + k]);
                }
            }
        }
        p
    };
    let mut out = vec![sheet(floor, &bowl), sheet(rim, &edge)];
    // Fingers of earth, thrown outward.
    let mut p = Primitive { material: flung, ..Default::default() };
    for k in 0..15u32 {
        let h = |n: u32| hash(seed * 131 + k * 17 + n);
        let a = (k as f32 + h(0)) / 15.0 * std::f32::consts::TAU;
        let (out, side) = (Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()));
        let (long, wide) = (1.7 + 1.2 * h(1) * h(2), 0.07 + 0.12 * h(3));
        let first = p.vertices.len() as u32;
        for (r, w) in [(1.15, 0.6), (1.5, 1.0), (long, 0.45), (long + 0.2, 0.0)] { for s in [-1.0f32, 1.0] {
            let q = out * r + side * s * wide * w;
            p.vertices.push(Vertex { pos: [q.x, 0.004, q.z], normal: [0.0, 1.0, 0.0], uv: [q.x, q.z] });
        } }
        for j in 0..3 { let b = first + j * 2; p.indices.extend([b, b + 1, b + 3, b, b + 3, b + 2]); }
    }
    out.push(p);
    // Clods.
    for k in 0..14u32 {
        let h = |n: u32| hash(seed * 71 + k * 29 + n + 5000);
        let (a, r) = (h(0) * std::f32::consts::TAU, 1.0 + 1.5 * h(1) * h(2));
        let s = 0.05 + 0.09 * h(3) * (1.8 - r * 0.5).max(0.3);
        let at = Vec3::new(a.cos() * r, s * 0.3, a.sin() * r);
        let turn = Quat::from_euler(glam::EulerRot::YXZ, h(4) * 6.0, h(5) - 0.5, h(6) - 0.5);
        out.push(crate::kit::rbox(rim, Affine3A::from_rotation_translation(turn, at), Vec3::new(s, s * 0.7, s * 0.85) * 1.6, s * 0.3, 1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn craters_lie_on_the_ground_and_the_oldest_go() {
        let ground = |x: f32, _: f32| x * 0.2;
        let mut c = Craters::default();
        c.dig(Vec3::new(5.0, 1.0, 0.0), 3.0, false, &ground);
        // In the same hole, and on a roof: nothing new.
        c.dig(Vec3::new(5.5, 1.1, 0.0), 0.7, false, &ground);
        c.dig(Vec3::new(50.0, 22.0, 0.0), 0.7, true, &ground);
        assert_eq!((c.large.len(), c.small.len()), (1, 0));
        for k in 0..SMALL + 10 { c.dig(Vec3::new(20.0, 4.0, k as f32 * 3.0), 0.7, false, &ground); }
        assert_eq!(c.small.len(), SMALL);
        assert_eq!(c.small[0].at.z, 30.0);
        let (at, _) = c.get(LARGE, Vec3::ZERO).unwrap();
        assert!((at.translation.y - 4.0).abs() < 0.1 && at.transform_vector3a(glam::Vec3A::Y).x < 0.0);
    }
}
