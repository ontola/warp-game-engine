//! What a hit does to a building: a hole with a broken edge, soot over it and
//! the ends of floors and steel in it, on a wall or a roof, and the rubble that
//! came out of it at the foot of the wall. A breach lies on the wall and does
//! not cut into it, as a crater on the ground does.
use crate::craters::hash;
use glam::{Affine3A, Mat3, Quat, Vec3};
use render::cluster::Vertex;
use render::primitives::Primitive;
use rotorwash::village::Face;

/// How many there are at once, large and small, and heaps; the oldest goes first.
pub const LARGE: usize = 48;
pub const SMALL: usize = 200;
pub const HEAPS: usize = 32;
/// Shapes of large holes; after them come [`POCKS`] small ones.
pub const SHAPES: usize = 4;
pub const POCKS: usize = 3;
/// A hole that is hit again grows no further than this, metres.
const WIDEST: f32 = 4.2;

#[derive(Clone, Copy, Debug)]
struct Breach { at: Vec3, out: Vec3, size: f32, shape: usize, since: f32 }

#[derive(Clone, Default)]
pub struct Breaches { large: Vec<Breach>, small: Vec<Breach>, heaps: Vec<Breach>, made: usize }

fn keep(all: &mut Vec<Breach>, b: Breach, most: usize) { if all.len() >= most { all.remove(0); } all.push(b); }

impl Breaches {
    /// Something hit this wall or roof and makes a hole of `size` metres round.
    pub fn hit(&mut self, face: &Face, size: f32, time: f32) {
        self.made += 1;
        let made = self.made;
        let large = size > 0.8;
        // On the same spot again: the hole there grows by what it took.
        if let Some(b) = self.large.iter_mut().filter(|b| b.out.dot(face.out) > 0.9).find(|b| b.at.distance(face.at) < (b.size + size) * 0.62) {
            let grown = (b.size.powi(3) + size.powi(3) * if large { 0.9 } else { 0.5 }).cbrt().min(WIDEST.max(b.size));
            // It moves towards the new hit, never off the wall.
            b.at = b.at.lerp(face.at, (size.powi(3) / grown.powi(3)).min(0.5));
            b.size = grown;
            if large { b.since = time; }
        } else if large {
            // What reaches past the edge would hang in the air.
            let size = size.min((face.room * 0.95).max(size * 0.45));
            keep(&mut self.large, Breach { at: face.at, out: face.out, size, shape: made % SHAPES, since: time }, LARGE);
        } else if !self.small.iter().any(|b| b.at.distance(face.at) < size * 0.8) {
            keep(&mut self.small, Breach { at: face.at, out: face.out, size, shape: SHAPES + made % POCKS, since: time }, SMALL);
        }
        // What came out of a wall lies under it, more with every hit.
        if large && face.out.y < 0.5 {
            let foot = Vec3::new(face.at.x, face.foot, face.at.z) + face.out * (0.5 + size * 0.35);
            let wide = size * 1.15;
            match self.heaps.iter_mut().find(|h| h.at.distance(foot) < h.size) {
                Some(h) => h.size = (h.size.powi(3) + wide.powi(3) * 0.6).cbrt().min(5.0),
                None => keep(&mut self.heaps, Breach { at: foot, out: face.out, size: wide, shape: 0, since: time }, HEAPS),
            }
        }
    }

    /// The wall is gone at these places, and the holes in it.
    pub fn gone(&mut self, solid: impl Fn(Vec3) -> bool) {
        for all in [&mut self.large, &mut self.small] { all.retain(|b| solid(b.at - b.out * 0.6)); }
    }

    /// The `n`th place for a hole: where it is drawn for who looks from `eye`,
    /// and its shape.
    pub fn get(&self, n: usize, eye: Vec3) -> Option<(Affine3A, usize)> {
        let b = if n < LARGE { self.large.get(n) } else { self.small.get(n - LARGE) }?;
        // Clear of the sills and of the wall's coarser shapes far off.
        let lift = 0.04 + b.at.distance(eye) * 0.0006;
        // Y out of the wall, Z down it; on a roof any way round.
        let turn = if b.out.y > 0.5 { Quat::from_rotation_arc(Vec3::Y, b.out) * Quat::from_rotation_y(b.at.x * 1.7 + b.at.z) }
            else { Quat::from_mat3(&Mat3::from_cols(b.out.cross(Vec3::NEG_Y).normalize(), b.out, Vec3::NEG_Y)) };
        Some((Affine3A::from_scale_rotation_translation(Vec3::new(b.size, b.size.min(1.6), b.size), turn, b.at + b.out * lift), b.shape))
    }

    /// How far the `n`th has cooled at `time` ([`crate::craters::cooled`]).
    pub fn cooled(&self, n: usize, time: f32) -> usize {
        if n < LARGE { self.large.get(n) } else { self.small.get(n - LARGE) }.map_or(crate::craters::HEAT, |b| crate::craters::cooled(time - b.since, b.size * 1.4))
    }

    /// The `n`th heap of rubble.
    pub fn heap(&self, n: usize) -> Option<Affine3A> {
        let b = self.heaps.get(n)?;
        Some(Affine3A::from_scale_rotation_translation(Vec3::new(b.size, b.size * 0.75, b.size), Quat::from_rotation_y((-b.out.x).atan2(-b.out.z)), b.at))
    }
}

/// What they are made of.
#[derive(Clone, Copy)]
pub struct Stuff { pub dark: u32, pub room: u32, pub brick: u32, pub plaster: u32, pub slab: u32, pub soot: u32, pub steel: u32 }

/// A flat sheet of rings round the middle: radius of each at angle `a`, height.
fn sheet(material: u32, n: u32, rings: &[(&dyn Fn(f32) -> f32, f32)], open: bool) -> Primitive {
    let mut p = Primitive { material, ..Default::default() };
    for (j, (r, y)) in rings.iter().enumerate() {
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let (s, c) = a.sin_cos();
            let r = r(a);
            let lean = if open { 0.35 } else { 0.0 };
            p.vertices.push(Vertex { pos: [c * r, *y, s * r], normal: Vec3::new(c * lean, 1.0, s * lean).normalize().to_array(), uv: [c * r, s * r] });
            if j > 0 {
                let (b, d, k) = ((j as u32 - 1) * n, j as u32 * n, (i + 1) % n);
                p.indices.extend([b + i, d + k, d + i, b + i, b + k, d + k]);
            }
        }
    }
    p
}

fn chunk(material: u32, at: Vec3, turn: Quat, size: Vec3) -> Primitive {
    crate::kit::rbox(material, Affine3A::from_rotation_translation(turn, at), size, size.min_element() * 0.12, 1)
}

/// A hole of radius about 1 in a wall that faces +Y, its foot towards +Z.
pub fn hole(seed: u32, m: Stuff) -> Vec<Primitive> {
    const N: u32 = 44;
    let h = |n: u32| hash(seed * 7919 + n);
    // The broken edge: steps, as brickwork breaks, on a lopsided round.
    let edge = move |a: f32| {
        let i = (a / std::f32::consts::TAU * N as f32).round() as u32 % N;
        0.86 + 0.13 * (a * 2.0 + seed as f32 * 1.7).sin() + 0.08 * (a * 5.0 + seed as f32).sin() + 0.17 * (hash(seed * 977 + i / 2) - 0.5) + 0.07 * (hash(seed * 577 + i) - 0.5)
    };
    // Soot in tongues, longest up the wall (-Z).
    let soot = move |a: f32| {
        let up = (-a.sin()).max(0.0);
        let i = (a / std::f32::consts::TAU * N as f32).round() as u32 % N;
        edge(a) * (1.02 + 0.10 * hash(seed * 311 + i / 3) + up * up * (0.15 + 0.75 * hash(seed * 313 + i).powi(2)))
    };
    // Off in patches, not all round.
    let plaster = move |a: f32| { let i = (a / std::f32::consts::TAU * N as f32).round() as u32 % N; edge(a) * (0.98 + 0.42 * (hash(seed * 331 + i / 4) - 0.45).max(0.0) + 0.10 * hash(seed * 337 + i)) };
    let mut out = vec![
        sheet(m.soot, N, &[(&move |a| edge(a) * 0.98, 0.0), (&soot, 0.0)], false),
        sheet(m.plaster, N, &[(&move |a| edge(a) * 0.98, 0.022), (&plaster, 0.010)], true),
        sheet(m.brick, N, &[(&move |a| edge(a) * 0.86, 0.012), (&edge, 0.045), (&move |a| edge(a) * 1.045, 0.024)], true),
        sheet(m.dark, N, &[(&|_| 0.0, 0.016), (&move |a| edge(a) * 0.88, 0.016)], false),
    ];
    // Inside: the floors that ended here, with something of the rooms.
    let half = |z: f32| (0..N).map(|i| i as f32 / N as f32 * std::f32::consts::TAU).map(|a| (a.cos() * edge(a), a.sin() * edge(a))).filter(|p| (p.1 - z).abs() < 0.12).fold([0.0f32; 2], |w, p| [w[0].min(p.0), w[1].max(p.0)]);
    for (k, z) in [-0.42 + 0.2 * h(1), 0.40 + 0.2 * h(2)].into_iter().enumerate() {
        let [l, r] = half(z);
        // Broken off short on one side.
        let (l, r) = if h(3 + k as u32) < 0.5 { (l * 0.93, r * (0.35 + 0.5 * h(5 + k as u32))) } else { (l * (0.35 + 0.5 * h(5 + k as u32)), r * 0.93) };
        out.push(chunk(m.slab, Vec3::new((l + r) * 0.5, 0.02, z), Quat::from_rotation_y((h(9) - 0.5) * 0.12), Vec3::new(r - l, 0.05, 0.085)));
        out.push(chunk(m.room, Vec3::new((l + r) * 0.5, 0.012, z - 0.13), Quat::IDENTITY, Vec3::new((r - l) * 0.8, 0.02, 0.17)));
        // Its steel, bent out and down.
        for i in 0..5 {
            let q = |n: u32| h(40 + k as u32 * 50 + i * 7 + n);
            let long = 0.14 + 0.22 * q(0);
            let at = Vec3::new(l + (r - l) * (i as f32 + q(1)) / 5.0, 0.05, z + long * 0.35);
            out.push(chunk(m.steel, at, Quat::from_euler(glam::EulerRot::YXZ, (q(2) - 0.5) * 1.3, 0.35 * q(3), 0.0), Vec3::new(0.012, 0.012, long)));
        }
    }
    // Bricks that hang on round the edge.
    for i in 0..26 {
        let q = |n: u32| h(300 + i * 11 + n);
        let a = (i as f32 + q(0)) / 26.0 * std::f32::consts::TAU;
        let r = edge(a) * (0.86 + 0.14 * q(1));
        let s = 0.06 + 0.11 * q(2) * q(3);
        out.push(chunk(if q(4) < 0.6 { m.brick } else { m.slab }, Vec3::new(a.cos() * r, 0.02, a.sin() * r), Quat::from_euler(glam::EulerRot::YXZ, (q(5) - 0.5) * 0.9, (q(6) - 0.5) * 0.5, (q(7) - 0.5) * 0.5), Vec3::new(s * 1.7, s * 0.9, s)));
    }
    // Cracks.
    let mut p = Primitive { material: m.dark, ..Default::default() };
    for i in 0..7 {
        let q = |n: u32| h(700 + i * 13 + n);
        let mut a = (i as f32 + 0.8 * q(0)) / 7.0 * std::f32::consts::TAU;
        let mut at = Vec3::new(a.cos(), 0.0, a.sin()) * edge(a) * 0.98 + Vec3::Y * 0.028;
        let first = p.vertices.len() as u32;
        for j in 0..5u32 {
            let side = Vec3::new(-a.sin(), 0.0, a.cos()) * 0.022 * (1.0 - j as f32 / 4.0);
            for s in [-1.0, 1.0] { let v = at + side * s; p.vertices.push(Vertex { pos: v.to_array(), normal: [0.0, 1.0, 0.0], uv: [v.x, v.z] }); }
            if j > 0 { let b = first + (j - 1) * 2; p.indices.extend([b, b + 1, b + 3, b, b + 3, b + 2]); }
            a += (q(1 + j) - 0.5) * 1.2;
            at += Vec3::new(a.cos(), 0.0, a.sin()) * (0.08 + 0.12 * q(6));
        }
    }
    out.push(p);
    out
}

/// Where a shell of the gun burst on a wall: plaster off, the brick dug out.
pub fn pock(seed: u32, m: Stuff) -> Vec<Primitive> {
    const N: u32 = 14;
    let r = move |a: f32, k: u32| 0.8 + 0.45 * (hash(seed * 191 + k * 97 + (a / std::f32::consts::TAU * N as f32).round() as u32 % N) - 0.35);
    vec![
        sheet(m.plaster, N, &[(&|_| 0.0, 0.012), (&move |a| r(a, 1) * 1.35, 0.012)], false),
        sheet(m.brick, N, &[(&|_| 0.0, 0.03), (&move |a| r(a, 2) * 0.8, 0.02)], true),
        sheet(m.dark, N, &[(&|_| 0.0, 0.045), (&move |a| r(a, 3) * 0.42, 0.036)], false),
    ]
}

/// Rubble under a hole, about 1 round; the wall is behind it (+Z).
pub fn heap(m: Stuff) -> Vec<Primitive> {
    let mut out = Vec::new();
    for i in 0..58u32 {
        let q = |n: u32| hash(4243 + i * 17 + n);
        let (a, r) = (q(0) * std::f32::consts::TAU, 1.25 * q(1).powf(0.7));
        let s = (0.10 + 0.24 * q(2) * q(3)) * (1.3 - r * 0.45);
        let high = (0.42 * (1.0 - r * 0.85)).max(0.0) * q(4);
        let stuff = match i % 9 { 0..=4 => m.brick, 5 | 6 => m.slab, 7 => m.plaster, _ => m.soot };
        out.push(chunk(stuff, Vec3::new(a.cos() * r, high + s * 0.3, a.sin() * r * 0.75), Quat::from_euler(glam::EulerRot::YXZ, q(5) * 6.0, (q(6) - 0.5) * 1.2, (q(7) - 0.5) * 1.2), Vec3::new(s * 1.7, s * 0.7, s)));
    }
    // Dust and grit under it all.
    out.push(sheet(m.room, 24, &[(&|_| 0.0, 0.16), (&|a: f32| 0.75 + 0.1 * (a * 5.0).sin(), 0.09), (&|a: f32| 1.35 + 0.18 * (a * 3.0).sin() + 0.1 * (a * 8.0).cos(), 0.02)], true));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_faces_out_grows_and_leaves_rubble() {
        let mut b = Breaches::default();
        let wall = |x: f32, y: f32| Face { at: Vec3::new(x, y, 0.0), out: Vec3::NEG_Z, room: 6.0, foot: 1.0 };
        b.hit(&wall(0.0, 9.0), 2.4, 0.0);
        let (at, _) = b.get(0, Vec3::ZERO).unwrap();
        // Out of the wall, foot down, and not mirrored.
        assert!(at.transform_vector3(Vec3::Y).normalize().dot(Vec3::NEG_Z) > 0.999 && at.transform_vector3(Vec3::Z).normalize().dot(Vec3::NEG_Y) > 0.999 && at.matrix3.determinant() > 0.0);
        assert!(b.heap(0).unwrap().translation.y == 1.0);
        for _ in 0..30 { b.hit(&wall(1.0, 9.0), 2.4, 0.0); }
        assert_eq!((b.large.len(), b.heaps.len()), (1, 1));
        assert!(b.large[0].size > 4.0 && b.large[0].size <= WIDEST);
        for k in 0..SMALL + 9 { b.hit(&wall(20.0 + k as f32, 9.0), 0.3, 0.0); }
        assert_eq!(b.small.len(), SMALL);
    }
}
