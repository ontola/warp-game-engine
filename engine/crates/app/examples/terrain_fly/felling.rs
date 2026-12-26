//! Trees a game cuts down ([`Fly::fell`](super::Fly::fell)): they topple
//! over their foot and stay where they come to lie. A felled tree stands in
//! nobody's way ([`Fly::trees`](super::Fly::trees)).
use glam::{Affine3A, Quat, Vec2, Vec3};
use std::collections::BTreeMap;

/// What a hit gives a trunk to start with (radians a second).
const PUSH: f32 = 0.35;
/// Branches keep a lying trunk this far off the ground (radians).
const PROP: f32 = 0.06;
/// Its branches give and throw it back with this much of its speed.
const SPRING: f32 = 0.25;
/// Slower than this it stays down (radians a second).
const STILL: f32 = 0.05;
const STEP: f64 = 1.0 / 120.0;

pub(super) struct Felled {
    /// How it stood.
    base: Affine3A,
    foot: Vec3,
    /// Level, towards where its top goes.
    away: Vec3,
    height: f32,
    /// The lean at which it meets the ground (radians).
    rest: f32,
    since_s: f64,
}

/// The felled trees of the land on screen, by placement id.
#[derive(Default)]
pub(super) struct Felling {
    trees: BTreeMap<u64, Felled>,
    /// Lying, and drawn that way.
    laid: std::collections::BTreeSet<u64>,
    /// To stand up again, and how each stood.
    raised: Vec<(u64, Affine3A)>,
}

/// A trunk of `height` metres, `seconds` after it broke: its lean, and
/// whether it still moves. It bounces on its branches before it lies still.
fn lean(height: f32, rest: f32, seconds: f64) -> (f32, bool) {
    // A rod tipping over its foot: 3 g / 2 h.
    let pull = 1.5 * 9.81 / height.max(1.0);
    let (mut angle, mut speed, mut left) = (0.0f32, PUSH, seconds.clamp(0.0, 30.0));
    while left > 0.0 {
        let dt = left.min(STEP) as f32;
        speed += pull * angle.sin() * dt;
        angle += speed * dt;
        left -= STEP;
        if angle >= rest {
            if speed * SPRING < STILL { return (rest, false); }
            angle = rest;
            speed *= -SPRING;
        }
    }
    (angle, true)
}

impl Felled {
    pub(super) fn new(base: Affine3A, height: f32, away: Vec3, ground: impl Fn(f32, f32) -> f32, since_s: f64) -> Self {
        let foot = Vec3::from(base.translation);
        let away = away.with_y(0.0).try_normalize().unwrap_or(Vec3::X);
        // The first thing the trunk meets on its way down stops it.
        let rest = [0.3, 0.6, 0.9].into_iter().map(|k| {
            let at = foot + away * height * k;
            std::f32::consts::FRAC_PI_2 - (ground(at.x, at.z) - foot.y).atan2(height * k)
        }).fold(f32::MAX, f32::min) - PROP;
        Felled { base, foot, away, height, rest: rest.clamp(0.3, 2.6), since_s }
    }

    /// Its pose, and whether it still moves.
    fn pose(&self, now_s: f64) -> (Affine3A, bool) {
        let (angle, moves) = lean(self.height, self.rest, now_s - self.since_s);
        let turn = Quat::from_axis_angle(Vec3::Y.cross(self.away), angle);
        let over = Affine3A::from_translation(self.foot) * Affine3A::from_quat(turn) * Affine3A::from_translation(-self.foot);
        (over * self.base, moves)
    }
}

impl Felling {
    pub(super) fn len(&self) -> usize { self.trees.len() }
    /// In order.
    pub(super) fn ids(&self) -> Vec<u64> { self.trees.keys().copied().collect() }
    pub(super) fn has(&self, id: u64) -> bool { self.trees.contains_key(&id) }
    pub(super) fn add(&mut self, id: u64, tree: Felled) { self.raised.retain(|r| r.0 != id); self.trees.entry(id).or_insert(tree); }
    /// Only `ids` stay down: the others stand again, as if never felled. Gives
    /// their feet.
    pub(super) fn keep(&mut self, ids: &[u64]) -> Vec<Vec3> {
        let mut feet = Vec::new();
        self.trees.retain(|id, t| ids.contains(id) || { self.raised.push((*id, t.base)); feet.push(t.foot); false });
        self.laid.retain(|id| self.trees.contains_key(id));
        feet
    }
    pub(super) fn clear(&mut self) { *self = Self::default(); }
    /// Newly planted trees stand upright: put every felled one down again.
    pub(super) fn replanted(&mut self) { self.laid.clear(); self.raised.clear(); }

    /// The trees to move this frame.
    pub(super) fn poses(&mut self, now_s: f64) -> Vec<(u64, Affine3A)> {
        let raised = std::mem::take(&mut self.raised);
        if self.laid.len() == self.trees.len() { return raised; }
        let mut out = Vec::new();
        for (&id, tree) in self.trees.iter().filter(|(id, _)| !self.laid.contains(id)) {
            let (pose, moves) = tree.pose(now_s);
            out.push((id, pose, moves));
        }
        self.laid.extend(out.iter().filter(|t| !t.2).map(|t| t.0));
        raised.into_iter().chain(out.into_iter().map(|(id, pose, _)| (id, pose))).collect()
    }
}

/// The placed tree at `foot`, among `(position, ..)`.
pub(super) fn at<T>(trees: impl IntoIterator<Item = (Vec3, T)>, foot: Vec3) -> Option<(Vec3, T)> {
    let off = |p: Vec3| Vec2::new(p.x - foot.x, p.z - foot.z).length_squared();
    trees.into_iter().filter(|t| off(t.0) < 0.25).min_by(|a, b| off(a.0).total_cmp(&off(b.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fell(slope: f32) -> Felled {
        Felled::new(Affine3A::from_translation(Vec3::new(5.0, 10.0, 7.0)), 20.0, Vec3::new(3.0, 1.0, 0.0), move |x, _| 10.0 + (x - 5.0) * slope, 1.0)
    }
    fn top(f: &Felled, s: f64) -> Vec3 { f.pose(s).0.transform_point3(Vec3::Y * 20.0) }

    #[test]
    fn a_trunk_topples_away_from_the_hit_and_comes_to_lie_on_the_ground() {
        for slope in [-0.5f32, 0.0, 0.5] {
            let f = fell(slope);
            assert!(top(&f, 1.0).distance(Vec3::new(5.0, 30.0, 7.0)) < 1e-4, "it starts as it stood");
            let mut last = 0.0;
            for k in 0..600 {
                let s = 1.0 + f64::from(k) / 60.0;
                let (lean, _) = lean(20.0, f.rest, s - 1.0);
                assert!((lean - last).abs() < 0.06 && lean <= f.rest, "a jump of {} at {s}", lean - last);
                last = lean;
                assert!(f.pose(s).0.transform_point3(Vec3::ZERO).distance(f.foot) < 1e-4, "the foot stays");
            }
            // It hits, comes up a little and is down for good.
            let hit = (0..).map(|k| f64::from(k) / 60.0).find(|&s| lean(20.0, f.rest, s).0 > f.rest - 0.02).unwrap();
            let up = (0..120).map(|k| f.rest - lean(20.0, f.rest, hit + 0.1 + f64::from(k) / 60.0).0).fold(0.0, f32::max);
            assert!((0.01..0.12).contains(&up), "slope {slope}: it bounces {up} radians");
            let (_, moves) = f.pose(11.0);
            let lies = top(&f, 11.0);
            assert!(!moves && lies.x > 15.0, "slope {slope}: {lies}");
            let above = lies.y - (10.0 + (lies.x - 5.0) * slope);
            assert!((0.0..2.5).contains(&above), "slope {slope}: the top lies {above} m above the ground");
        }
    }

    #[test]
    fn a_lying_tree_is_moved_once_and_again_after_replanting() {
        let mut all = Felling::default();
        all.add(4, fell(0.0));
        assert_eq!(all.poses(1.5).len(), 1);
        assert_eq!(all.poses(20.0).len(), 1);
        assert!(all.poses(21.0).is_empty());
        all.replanted();
        assert_eq!(all.poses(22.0).len(), 1);
        assert!(all.has(4) && !all.has(5) && all.len() == 1);
    }

    #[test]
    fn trees_stand_again_as_they_stood() {
        let mut all = Felling::default();
        all.add(4, fell(0.0));
        all.add(5, fell(0.0));
        all.poses(20.0);
        assert_eq!(all.keep(&[4]), [Vec3::new(5.0, 10.0, 7.0)]);
        assert!(all.has(4) && !all.has(5));
        assert_eq!(all.poses(21.0), [(5, Affine3A::from_translation(Vec3::new(5.0, 10.0, 7.0)))]);
        assert!(all.poses(22.0).is_empty());
        // Felled once more, before it was drawn upright.
        all.keep(&[]);
        all.add(4, fell(0.0));
        assert_eq!(all.poses(1.5).len(), 1);
    }
}
