//! Spacing for a crowd of walkers: steer apart before contact, then push
//! overlapping pairs apart without leaving the pavement. One call does the
//! whole crowd, so a game with hundreds of pedestrians makes one crossing
//! instead of hundreds of Luau loops and raycasts ([`World::separate`]).
use super::{Entity, Filter, Hit, World, ray_entity};
use glam::Vec3;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Plan cells hashed with one multiply: these maps are rebuilt every call,
/// where SipHash cost more than the spacing itself.
#[derive(Default)]
struct CellHasher(u64);

impl Hasher for CellHasher {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, bytes: &[u8]) { for &b in bytes { self.write_u64(b as u64); } }
    fn write_i32(&mut self, n: i32) { self.write_u64(n as u32 as u64); }
    fn write_u64(&mut self, n: u64) { self.0 = (self.0.rotate_left(26) ^ n).wrapping_mul(0x9e37_79b9_7f4a_7c15); }
}

type Cells<T> = HashMap<(i32, i32), T, BuildHasherDefault<CellHasher>>;

/// One walker of [`World::separate`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    /// Where the walker would stand without anyone else: walls are checked from here.
    pub base: Vec3,
    /// The position to space, `base` plus any sidestep it already has.
    pub pos: Vec3,
    pub radius: f32,
    /// How much time this step covers: a sidestep moves at most 1.35 m/s.
    pub dt: f32,
    pub vel: Vec3,
}

/// Neighbours closer than this steer around each other.
const CELL: f32 = 4.0;
/// Pairs this close are pushed apart.
const NEAR: f32 = 2.1;
/// Walls are checked from knee height.
const KNEE: Vec3 = Vec3::new(0.0, 0.66, 0.0);

impl World {
    /// Space `walkers` in place. Each pair steers to the shorter side of a
    /// projected encounter (head-on pairs pass on the right), then up to 8
    /// rounds push overlapping pairs apart. A sidestep stops at the first
    /// solid entity `filter` sees, so one walker blocked by a wall leaves the
    /// rest of the step to the other. Order matters: earlier walkers are the
    /// neighbours of later ones, so pass them in a stable order.
    pub fn separate(&self, walkers: &mut [Walker], filter: &Filter) {
        let rays = Rays::new(self, filter, walkers);
        let mut grid: Cells<Vec<usize>> = Cells::default();
        let mut near = Vec::new();
        for i in 0..walkers.len() {
            let cell = (cell(walkers[i].pos.x), cell(walkers[i].pos.z));
            for x in -1..=1 {
                for z in -1..=1 {
                    let Some(bucket) = grid.get(&(cell.0 + x, cell.1 + z)) else { continue };
                    for &j in bucket {
                        let delta = walkers[i].pos - walkers[j].pos;
                        let d2 = delta.dot(delta);
                        if d2 > CELL * CELL { continue; }
                        predict(walkers, i, j, delta);
                        if d2 < NEAR * NEAR { near.push((i, j)); }
                    }
                }
            }
            grid.entry(cell).or_default().push(i);
        }
        // A second neighbour can push a waiting walker back against the first.
        // Project the small contact set again, including people who have stopped.
        for w in walkers.iter_mut() { w.pos = rays.constrain(w, w.pos); }
        for _ in 0..8 {
            let mut changed = false;
            for &(i, j) in &near {
                let (a, b) = (walkers[i], walkers[j]);
                let delta = a.pos - b.pos;
                let distance = delta.length();
                let gap = a.radius + b.radius + 0.025;
                let overlap = gap - distance;
                if overlap <= 0.001 { continue; }
                let normal = if distance > 0.0001 { delta / distance } else { Vec3::X };
                let first = rays.constrain(&a, a.pos + normal * (overlap * 0.5));
                let second = rays.constrain(&b, b.pos - normal * (overlap - (first - a.pos).dot(normal)));
                let remainder = gap - (first - second).dot(normal);
                walkers[i].pos = if remainder > 0.001 { rays.constrain(&a, first + normal * remainder) } else { first };
                walkers[j].pos = second;
                changed = true;
            }
            if !changed { break; }
        }
    }
}

fn cell(x: f32) -> i32 { (x / CELL).floor() as i32 }

/// Steer before contact: both walkers take half the room they need, sideways
/// to their relative velocity.
fn predict(w: &mut [Walker], i: usize, j: usize, delta: Vec3) {
    let (a, b) = (w[i], w[j]);
    let vel = a.vel - b.vel;
    let closing = -delta.dot(vel);
    if closing <= 0.0 { return; }
    let vv = vel.dot(vel);
    if closing > 0.55 * vv { return; }
    let side = Vec3::new(-vel.z, 0.0, vel.x) / vv.sqrt();
    let gap = delta.dot(side);
    let room = a.radius + b.radius + 0.13 - gap.abs();
    if room <= 0.0 { return; }
    let shift = side * if gap < 0.0 { -1.0 } else { 1.0 } * (room * 0.5).min(1.35 * a.dt.min(b.dt));
    w[i].pos += shift;
    w[j].pos -= shift;
}

/// The entities a crowd's short wall rays can hit, binned once per call
/// into plan cells, only around the walkers.
struct Rays<'a> {
    entities: Vec<(u32, &'a Entity)>,
    /// Indices into `entities`, ascending, per cell near a walker.
    cells: Cells<Vec<u32>>,
    /// Entities without a bounding sphere or too big to bin (terrain).
    always: Vec<u32>,
    /// A ray that leaves `cells` asks the world.
    world: &'a World,
    filter: &'a Filter,
}

const RAY_CELL: f32 = 8.0;
/// An entity spanning more cells than this is tested by every ray.
const MAX_SPAN: i32 = 6;
/// Sidesteps rarely reach this far from a walker's base; a ray that does
/// leaves the binned cells and asks the world.
const PAD: f32 = 4.0;

fn ray_cell(x: f32) -> i32 { (x / RAY_CELL).floor() as i32 }

impl<'a> Rays<'a> {
    fn new(world: &'a World, filter: &'a Filter, walkers: &[Walker]) -> Self {
        let mut rays = Rays { entities: Vec::new(), cells: Cells::default(), always: Vec::new(), world, filter };
        for w in walkers {
            let pad = PAD + w.radius + (w.pos - w.base).length();
            if !pad.is_finite() { continue; }
            for x in ray_cell(w.base.x - pad)..=ray_cell(w.base.x + pad) {
                for z in ray_cell(w.base.z - pad)..=ray_cell(w.base.z + pad) { rays.cells.entry((x, z)).or_default(); }
            }
        }
        if rays.cells.is_empty() { return rays; }
        // The cells an entity is in; None for one that every ray tests.
        let span = |c: Vec3, r: f32| {
            let (x0, x1, z0, z1) = (ray_cell(c.x - r), ray_cell(c.x + r), ray_cell(c.z - r), ray_cell(c.z + r));
            (r.is_finite() && x1 - x0 <= MAX_SPAN && z1 - z0 <= MAX_SPAN).then_some((x0..=x1, z0..=z1))
        };
        let near = world.near.select(filter.all, |c, r| span(c, r).is_none_or(|(xs, zs)|
            xs.into_iter().any(|x| zs.clone().any(|z| rays.cells.contains_key(&(x, z))))));
        for id in near {
            let e = &world.entities[&id];
            if !filter.wants(id, e, true) { continue; }
            let index = rays.entities.len() as u32;
            rays.entities.push((id, e));
            let Some((xs, zs)) = e.sphere().and_then(|(c, r)| span(c, r)) else { rays.always.push(index); continue };
            for x in xs {
                for z in zs.clone() {
                    if let Some(list) = rays.cells.get_mut(&(x, z)) { list.push(index); }
                }
            }
        }
        rays
    }

    /// The same hit as [`World::raycast`] with this filter.
    fn cast(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        let dir = dir.try_normalize()?;
        let end = origin + dir * max;
        let (x0, x1) = (ray_cell(origin.x.min(end.x)), ray_cell(origin.x.max(end.x)));
        let (z0, z1) = (ray_cell(origin.z.min(end.z)), ray_cell(origin.z.max(end.z)));
        let mut best = None;
        let mut candidates = self.always.clone();
        if x1 - x0 > MAX_SPAN || z1 - z0 > MAX_SPAN { return self.world.raycast(origin, dir, max, self.filter); }
        for x in x0..=x1 {
            for z in z0..=z1 {
                match self.cells.get(&(x, z)) {
                    Some(list) => candidates.extend_from_slice(list),
                    None => return self.world.raycast(origin, dir, max, self.filter),
                }
            }
        }
        // Id order, as World::raycast: equal distances keep the lower id.
        candidates.sort_unstable();
        candidates.dedup();
        for i in candidates {
            let (id, e) = self.entities[i as usize];
            ray_entity(id, e, origin, dir, max, &mut best);
        }
        best
    }

    /// Shorten a sidestep from `w.base` to `point` at the first wall.
    fn constrain(&self, w: &Walker, point: Vec3) -> Vec3 {
        let offset = point - w.base;
        let length = offset.length();
        if length > 0.06 {
            let dir = offset / length;
            if let Some(hit) = self.cast(w.base + KNEE, dir, length + w.radius) {
                return w.base + dir * (hit.distance - w.radius).max(0.0);
            }
        }
        point
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walker(x: f32, vx: f32) -> Walker {
        let p = Vec3::new(x, 0.0, 0.0);
        Walker { base: p, pos: p, radius: 0.3, dt: 0.1, vel: Vec3::new(vx, 0.0, 0.0) }
    }

    #[test]
    fn overlapping_walkers_end_apart() {
        let world = World::new(std::path::Path::new("."), 16);
        let mut w = [walker(0.0, 0.0), walker(0.2, 0.0)];
        world.separate(&mut w, &Filter::default());
        assert!(w[0].pos.distance(w[1].pos) >= 0.6, "{w:?}");
    }

    #[test]
    fn head_on_walkers_pass_on_the_right() {
        let world = World::new(std::path::Path::new("."), 16);
        let mut w = [walker(0.0, 1.4), walker(1.0, -1.4)];
        world.separate(&mut w, &Filter::default());
        // Opposite sidesteps: one left of the line, one right.
        assert!(w[0].pos.z * w[1].pos.z < 0.0, "{w:?}");
    }
}
