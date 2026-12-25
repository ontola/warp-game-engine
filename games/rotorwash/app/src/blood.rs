//! Spilt blood on the ground: thick and nearly black where it pooled, thinner
//! and browner to the edges, torn into fingers and flung drops the way the
//! blast threw it (-Z of the mesh is where it came from). Bare ground shows
//! between.
use glam::{Vec2, Vec3};
use render::cluster::{ClusterMesh, Vertex};
use render::primitives::Primitive;
use std::collections::HashMap;

/// Shades of it, a film to a pool, and how thick each begins.
pub const SHADES: usize = 5;
const BANDS: [f32; SHADES + 1] = [0.0, 0.07, 0.17, 0.30, 0.46, f32::MAX];
/// Metres between the samples of the pool.
const GRID: f32 = 0.045;

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}

/// Smooth noise about zero, -0.5 to 0.5.
fn noise(p: Vec2, seed: u32) -> f32 {
    let (i, f) = (p.floor(), p - p.floor());
    let f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let at = |x: i32, y: i32| hash(i.x as i32 + x, i.y as i32 + y, seed);
    let (a, b) = (at(0, 0) + (at(1, 0) - at(0, 0)) * f.x, at(0, 1) + (at(1, 1) - at(0, 1)) * f.x);
    a + (b - a) * f.y - 0.5
}

/// How thick it lies at `p`; none below zero.
fn depth(p: Vec2, seed: u32) -> f32 {
    // Drawn out the way it was thrown.
    let q = Vec2::new(p.x, if p.y > 0.0 { p.y * 0.62 } else { p.y * 1.25 });
    let r = q.length();
    let way = q.normalize_or(Vec2::Y);
    let fingers = noise(way * 3.4 + Vec2::splat(9.0), seed ^ 5).max(0.0) * (0.55 + 0.35 * way.y.max(0.0));
    // There is always a pool where he lay.
    let pool = 0.22 * (-14.0 * r * r).exp();
    0.36 + pool + fingers - r + 0.55 * noise(p * 2.1, seed) + 0.38 * noise(p * 5.3, seed ^ 1) + 0.30 * noise(p * 11.0, seed ^ 2) + 0.16 * noise(p * 23.0, seed ^ 3)
}

#[derive(Default)]
struct Band { prim: Primitive, seen: HashMap<[i32; 2], u32> }
impl Band {
    fn vertex(&mut self, p: Vec2, seed: u32) -> u32 {
        let next = self.prim.vertices.len() as u32;
        let id = *self.seen.entry((p * 2000.0).round().as_ivec2().to_array()).or_insert(next);
        if id == next {
            // It bulges a little: the wet parts glint here and there, not all at once.
            let e = 0.04;
            let slope = Vec2::new(depth(p + Vec2::X * e, seed) - depth(p - Vec2::X * e, seed), depth(p + Vec2::Y * e, seed) - depth(p - Vec2::Y * e, seed)) / (2.0 * e);
            let n = Vec3::new(-slope.x * 0.12, 1.0, -slope.y * 0.12).normalize();
            self.prim.vertices.push(Vertex { pos: [p.x, 0.0, p.y], normal: n.to_array(), uv: [p.x, p.y] });
        }
        id
    }
}

/// The part of a convex polygon where `sign * (depth - level)` is not negative.
fn clip(poly: &[(Vec2, f32)], level: f32, sign: f32) -> Vec<(Vec2, f32)> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (k, &(p, d)) in poly.iter().enumerate() {
        let (q, e) = poly[(k + 1) % poly.len()];
        let (a, b) = ((d - level) * sign, (e - level) * sign);
        if a >= 0.0 { out.push((p, d)); }
        if (a >= 0.0) != (b >= 0.0) { out.push((p.lerp(q, a / (a - b)), level)); }
    }
    out
}

/// One splash about a metre round, with a material for each shade.
pub fn splash(seed: u32, materials: [u32; SHADES]) -> ClusterMesh {
    let mut bands: [Band; SHADES] = Default::default();
    let n = (1.9 / GRID) as i32;
    let at = |x: i32, y: i32| { let p = Vec2::new(x as f32, y as f32 + 10.0) * GRID; (p, depth(p, seed)) };
    for y in -n..n {
        for x in -n..n {
            let c = [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)];
            if c.iter().all(|c| c.1 < 0.0) { continue; }
            for tri in [[c[0], c[2], c[1]], [c[0], c[3], c[2]]] {
                for (b, band) in bands.iter_mut().enumerate() {
                    let poly = clip(&clip(&tri, BANDS[b], 1.0), BANDS[b + 1], -1.0);
                    if poly.len() < 3 { continue; }
                    let ids: Vec<u32> = poly.iter().map(|p| band.vertex(p.0, seed)).collect();
                    for k in 1..ids.len() - 1 {
                        let t = [ids[0], ids[k], ids[k + 1]];
                        if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] { band.prim.indices.extend(t); }
                    }
                }
            }
        }
    }
    // Drops: many small, few large, drawn out along their way, most ahead.
    for k in 0..90 {
        let r = |n: i32| hash(k, n, seed ^ 77);
        let a = (r(0) - 0.5) * std::f32::consts::TAU * (0.35 + 0.65 * r(1));
        let way = Vec2::new(a.sin(), a.cos());
        let far = (0.55 + 1.5 * r(2) * r(2)) * if way.y > 0.0 { 1.0 + 0.7 * way.y } else { 0.75 };
        let size = 0.010 + 0.055 * r(3).powi(4);
        let long = 1.0 + (1.5 * r(4) * (far - 0.4).max(0.0)).min(1.4);
        let prim = &mut bands[if size > 0.03 { 2 + (r(5) * 2.0) as usize } else { (r(5) * 3.0) as usize }].prim;
        let base = prim.vertices.len() as u32;
        let sides = if size > 0.025 { 14 } else { 7 };
        for i in 0..sides {
            let b = i as f32 / sides as f32 * std::f32::consts::TAU;
            let p = way * (far + b.cos() * size * long) + way.perp() * (b.sin() * size * (0.88 + 0.24 * hash(k, 10 + i, seed)));
            prim.vertices.push(Vertex { pos: [p.x, 0.0, p.y], normal: [0.0, 1.0, 0.0], uv: [p.x, p.y] });
        }
        for i in 1..sides as u32 - 1 { prim.indices.extend([base, base + i, base + i + 1]); }
    }
    for (band, m) in bands.iter_mut().zip(materials) {
        band.prim.material = m;
        for t in band.prim.indices.chunks_exact_mut(3) {
            let p = |i: u32| Vec3::from(band.prim.vertices[i as usize].pos);
            // Every face up.
            if (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).y < 0.0 { t.swap(1, 2); }
        }
    }
    ClusterMesh::build(&bands.iter().filter(|b| !b.prim.indices.is_empty()).map(|b| b.prim.part()).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_splash_is_thick_thin_and_torn() {
        for seed in 1..4 {
            let m = splash(seed, [1, 2, 3, 4, 5]);
            assert!(m.vertices.len() < 12000, "{} vertices", m.vertices.len());
            let mut area = [0.0f32; SHADES + 1];
            for c in m.clusters.iter().filter(|c| c.own_error == 0.0) {
                for t in &m.tris[c.first_tri as usize..(c.first_tri + c.tri_count) as usize] {
                    let p = [t & 255, t >> 8 & 255, t >> 16 & 255].map(|i| Vec3::from(m.vertices[m.cluster_verts[(c.first_vert + i) as usize] as usize].pos));
                    let up = (p[1] - p[0]).cross(p[2] - p[0]).y;
                    assert!(up >= 0.0);
                    area[c.material as usize] += up * 0.5;
                }
            }
            assert!(area[1..].iter().all(|a| *a > 0.02), "every thickness shows: {area:?}");
            assert!((0.4..3.0).contains(&area.iter().sum::<f32>()), "{area:?}");
        }
    }
}
