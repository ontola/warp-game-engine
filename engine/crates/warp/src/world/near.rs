//! Which entities a query can touch at all: a bounding sphere per entity,
//! packed so that a query looks past thousands of them in a few microseconds.
//! It only leaves out entities the exact test would refuse; the caller tests
//! the rest in id order, so an answer is the one a scan of every entity gives.
use super::Entity;
use glam::Vec3;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Near {
    /// Centre and radius; infinite for what must always be tested in full.
    spheres: Vec<(Vec3, f32)>,
    ids: Vec<u32>,
    solid: Vec<bool>,
    rows: HashMap<u32, usize>,
}

/// Metres added to every sphere, for rounding.
const SLACK: f32 = 0.01;

impl Near {
    /// `id` is new, or moved, or changed size, shape, parent or solidity.
    pub fn put(&mut self, id: u32, e: &Entity) {
        let sphere = e.sphere().map_or((Vec3::ZERO, f32::INFINITY), |(c, r)| (c, r * 1.0001 + SLACK));
        if let Some(&row) = self.rows.get(&id) {
            self.spheres[row] = sphere;
            self.solid[row] = e.solid;
        } else {
            self.rows.insert(id, self.ids.len());
            self.ids.push(id);
            self.spheres.push(sphere);
            self.solid.push(e.solid);
        }
    }

    pub fn drop(&mut self, id: u32) {
        let Some(row) = self.rows.remove(&id) else { return };
        self.ids.swap_remove(row);
        self.spheres.swap_remove(row);
        self.solid.swap_remove(row);
        if let Some(moved) = self.ids.get(row) { self.rows.insert(*moved, row); }
    }

    /// Ids, rising, of the entities whose sphere passes `keep(centre, radius)`.
    /// `all` includes those that are not solid.
    pub fn select(&self, all: bool, mut keep: impl FnMut(Vec3, f32) -> bool) -> Vec<u32> {
        let mut found: Vec<u32> = self.spheres.iter().enumerate().filter(|&(_, &(c, r))| keep(c, r))
            .filter(|&(row, _)| all || self.solid[row]).map(|(row, _)| self.ids[row]).collect();
        found.sort_unstable();
        found
    }

    /// Those a ray of `max` metres along the unit vector `dir` can hit.
    pub fn along(&self, origin: Vec3, dir: Vec3, max: f32, all: bool) -> Vec<u32> {
        let max = max.max(0.0);
        self.select(all, |c, r| {
            let near = origin + dir * (c - origin).dot(dir).clamp(0.0, max);
            // Written so that NaN keeps the entity: the exact test decides.
            !(near.distance_squared(c) > r * r)
        })
    }

    /// Those within `radius` metres of a point.
    pub fn around(&self, center: Vec3, radius: f32, all: bool) -> Vec<u32> {
        let radius = radius.max(0.0);
        self.select(all, |c, r| !(center.distance_squared(c) > (r + radius) * (r + radius)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    /// Every change of an entity reaches the index: rays, spheres and moves
    /// find what a look at every entity finds.
    #[test]
    fn queries_match_a_scan_of_every_entity() {
        let mut w = World::new(Path::new("."), 400);
        let mut rng = crate::api::Rng(77);
        let mut r = |span: f32| (rng.float() as f32 - 0.5) * 2.0 * span;
        let mut ids = Vec::new();
        for step in 0..1500 {
            let pos = Vec3::new(r(30.0), r(6.0), r(30.0));
            let rot = Vec3::new(r(1.0), r(3.0), r(1.0));
            let size = Vec3::new(r(3.0), r(3.0), r(3.0)).abs() + 0.05;
            let pick = |x: f32, ids: &Vec<u32>| ids.get(((x + 1.0) * 0.5 * ids.len() as f32) as usize).copied();
            match step % 7 {
                _ if ids.len() < 60 => ids.push(w.spawn(Spawn { pos, rot, size, solid: r(1.0) > -0.6, ..Default::default() }).unwrap()),
                0 => if let Some(id) = pick(r(1.0), &ids) { w.place(id, pos, Some(rot.y)).unwrap(); }
                1 => if let Some(id) = pick(r(1.0), &ids) { w.update(id, |e| { e.size = size; e.solid = !e.solid; }).unwrap(); }
                2 => if let (Some(a), Some(b)) = (pick(r(1.0), &ids), pick(r(1.0), &ids)) { let _ = w.set_parent(a, Some(b)); }
                3 => if let Some(id) = pick(r(1.0), &ids) { w.set_parent(id, None).unwrap(); }
                4 => if let Some(id) = pick(r(1.0), &ids) { w.remove(id); ids.retain(|&i| w.get(i).is_some()); }
                5 => if let Some(id) = pick(r(1.0), &ids) { ids.push(w.spawn(Spawn { pos: pos * 0.1, rot, size, solid: true, parent: Some(id), ..Default::default() }).unwrap()); }
                _ => if let Some(id) = pick(r(1.0), &ids) { w.set_pose(id, pos, rot, size).unwrap(); }
            }
            let filter = Filter { all: step % 5 == 0, ..Default::default() };
            let (origin, dir, reach) = (Vec3::new(r(30.0), r(6.0), r(30.0)), Vec3::new(r(1.0), r(0.3), r(1.0)), r(20.0).abs());
            let mut best = None;
            for (&id, e) in &w.entities {
                if filter.wants(id, e, true) { ray_entity(id, e, origin, dir.normalize(), reach, &mut best); }
            }
            assert_eq!(w.raycast(origin, dir, reach, &filter), best, "ray at step {step}");
            let around: Vec<u32> = w.entities.iter().filter(|(_, e)| sphere_touches(&e.bounds(), origin, reach * 0.3)).map(|(&id, _)| id).collect();
            assert_eq!(w.overlap(origin, reach * 0.3, &Filter::default()), around, "sphere at step {step}");
        }
        w.fresh_scene().unwrap();
        assert_eq!(w.overlap(Vec3::ZERO, 1e4, &Filter::default()).len(), w.entities.len());
        w.clear();
        assert!(w.overlap(Vec3::ZERO, 1e4, &Filter::default()).is_empty());
    }
}
