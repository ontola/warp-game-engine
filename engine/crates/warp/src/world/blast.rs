//! Luau `fx.explosion`: the engine's shared blast (`render::blast`), with
//! its dust kept on this world's solid ground.
use super::{Filter, World};
use glam::Vec3;
use kern::collide::YawBox;
use physics::terrain::PlacedGrid;

/// The solid boxes and terrain around one blast, gathered once so its
/// few hundred dust rays do not each walk every entity.
pub(crate) struct Site { boxes: Vec<YawBox>, grids: Vec<PlacedGrid> }

impl Site {
    fn ray(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        let mut best: Option<(f32, Vec3)> = None;
        for b in &self.boxes {
            if let Some(hit) = b.ray(origin, dir, best.map_or(max, |h| h.0)) { best = Some(hit); }
        }
        for g in &self.grids {
            if let Some(hit) = g.ray(origin, dir, best.map_or(max, |h| h.0)) { best = Some(hit); }
        }
        best
    }
}

impl render::blast::Site for Site {
    fn ground(&self, at: Vec3, reach: f32) -> Option<f32> {
        let (t, n) = self.ray(at, Vec3::NEG_Y, reach)?;
        (n.y > 0.7).then_some(at.y - t)
    }
    fn blocked(&self, from: Vec3, travel: Vec3) -> bool {
        let len = travel.length();
        len > 1e-4 && self.ray(from, travel / len, len).is_some()
    }
}

impl World {
    /// Solid entities that can reach within `extent` metres of `pos`.
    pub(crate) fn blast_site(&self, pos: Vec3, extent: f32) -> Site {
        let solid = Filter::default();
        let mut site = Site { boxes: Vec::new(), grids: Vec::new() };
        for id in self.near.around(pos, extent, false) {
            let e = &self.entities[&id];
            if !solid.wants(id, e, true) { continue; }
            if let Some(grid) = e.terrain() { site.grids.push(grid); continue; }
            let b = e.bounds();
            if b.center.distance(pos) <= extent + b.half.length() { site.boxes.push(b); }
        }
        site
    }

    /// One blast: fire, smoke, embers, heat shell, flash, ground dust and,
    /// with GPU particles on, sparks, embers, burning chunks and grit.
    pub(crate) fn explode(&mut self, time: f32, pos: Vec3, radius: f32, tint: Vec3, light_range: Option<f32>, cluster: bool, smoke: f32, heat: f32) {
        // Dust starts up to 1.2 reach out and travels 1.9 reach further.
        let site = self.blast_site(pos, radius.min(12.0) * 3.2 + 2.0);
        // Take the pool out to borrow it beside the effects.
        let mut sparks = if self.blast_sparks().is_some() { self.sparks.take() } else { None };
        if let Some(sparks) = sparks.as_mut() && let Some(y) = render::blast::Site::ground(&site, pos + Vec3::Y * 0.5, 50.0) {
            // The pool has one floor: the ground under the latest blast.
            sparks.set_floor(y);
        }
        let b = render::blast::Blast { light_range: light_range.or(Some(render::blast::default_reach(radius))), cluster, smoke, heat, ..render::blast::Blast::new(pos, radius, tint) };
        render::blast::explode(self.render_effects(), sparks.as_mut(), time, &b, &site);
        if sparks.is_some() { self.sparks = sparks; }
    }
}
