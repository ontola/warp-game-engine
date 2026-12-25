//! Trees the weapons bring down: a trunk takes a few rounds of the gun, a
//! rocket takes the trees round where it bursts. The app lets them fall
//! ([`Event::Timber`]); [`Ground::trees`] no longer has them from then on.
use crate::flight::Ground;
use crate::trees::Tree;
use crate::{Event, World};
use glam::{Vec2, Vec3};

/// What one round does to a trunk, and one that bursts at its foot: 1 is down.
const ROUND: f32 = 0.34;
const NEAR_MISS: f32 = 0.2;
/// How far a burst reaches: of a round, a rocket and a Hellfire, metres.
pub const SHELL: f32 = 1.6;
pub const ROCKET: f32 = 5.0;
pub const HELLFIRE: f32 = 9.0;
/// How near to the middle of a trunk a round hits it: a little more than it is thick.
const TRUNK: f32 = 0.5;

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Timber {
    /// The trunks that were hit and still stand, by their foot.
    hurt: Vec<(Vec3, f32)>,
    /// What went off this tick, and how far it reaches.
    blasts: Vec<(Vec3, f32)>,
}

impl World {
    /// Where on the way from `a` to `b` a round meets a trunk, 0 to 1.
    pub(crate) fn trunk(a: Vec3, b: Vec3, ground: &dyn Ground) -> Option<(f32, Tree)> {
        let (p, way) = (Vec2::new(a.x, a.z), Vec2::new(b.x - a.x, b.z - a.z));
        let middle = p + way * 0.5;
        ground.trees(middle.x, middle.y, way.length() * 0.5 + TRUNK).into_iter().filter_map(|t| {
            let to = Vec2::new(t.foot.x, t.foot.z) - p;
            let along = (to.dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
            let share = (a.y + (b.y - a.y) * along - t.foot.y) / t.height;
            ((to - way * along).length() < TRUNK * (1.0 - 0.6 * share) && (0.0..0.8).contains(&share)).then_some((along, t))
        }).min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// A round hits this trunk at `pos`, on its way along `way`.
    pub(crate) fn chop(&mut self, t: &Tree, pos: Vec3, way: Vec3) {
        self.events.push(Event::Splinters { pos });
        self.wound(t, ROUND, way);
    }

    /// Something goes off that trees may not survive.
    pub(crate) fn blast_trees(&mut self, pos: Vec3, reach: f32) { self.timber.blasts.push((pos, reach)); }

    pub(crate) fn fell_trees(&mut self, ground: &dyn Ground) {
        for (pos, reach) in std::mem::take(&mut self.timber.blasts) {
            for t in ground.trees(pos.x, pos.z, reach) {
                let off = t.foot - pos;
                if off.y > reach || -off.y > t.height * 0.7 { continue; }
                let near = 1.0 - Vec2::new(off.x, off.z).length() / reach;
                self.wound(&t, if reach <= SHELL { NEAR_MISS } else { 0.35 + 1.4 * near }, off);
            }
        }
    }

    fn wound(&mut self, t: &Tree, much: f32, away: Vec3) {
        let k = self.timber.hurt.iter().position(|h| h.0 == t.foot).unwrap_or_else(|| {
            // Only the last few hundred are remembered.
            if self.timber.hurt.len() >= 400 { self.timber.hurt.remove(0); }
            self.timber.hurt.push((t.foot, 0.0));
            self.timber.hurt.len() - 1
        });
        self.timber.hurt[k].1 += much;
        if self.timber.hurt[k].1 < 0.99 { return; }
        self.timber.hurt.swap_remove(k);
        let away = Vec3::new(away.x, 0.0, away.z).normalize_or(Vec3::NEG_Z);
        self.events.push(Event::Timber { foot: t.foot, away, height: t.height });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Round, SeatInput};

    struct Grove(Vec<Tree>);
    impl Ground for Grove {
        fn height(&self, _: f32, _: f32) -> f32 { 0.0 }
        fn trees(&self, x: f32, z: f32, reach: f32) -> Vec<Tree> { self.0.iter().filter(|t| Vec2::new(t.foot.x - x, t.foot.z - z).length() < reach).copied().collect() }
    }

    #[test]
    fn three_rounds_or_a_rocket_bring_a_tree_down() {
        let tree = |x: f32, z: f32| Tree { foot: Vec3::new(x, 0.0, z), height: 22.0, crown: 3.0 };
        let grove = Grove(vec![tree(500.0, 500.0), tree(503.0, 500.0), tree(530.0, 500.0)]);
        let mut w = World::on_flat(0.0);
        let mut down = Vec::new();
        let mut step = |w: &mut World| { w.tick([SeatInput::default(); 2], &grove); down.extend(w.events.iter().filter_map(|e| match e { Event::Timber { foot, away, .. } => Some((*foot, *away)), _ => None })); down.len() };
        for k in 0..3 {
            assert_eq!(step(&mut w), 0, "{k} rounds");
            // Low along the ground from the west; one a metre beside it goes by.
            for z in [500.0, 501.2] { w.rounds.push(Round { pos: Vec3::new(495.0, 4.0, z), vel: Vec3::X * 800.0, age: 0.0, enemy: false, heavy: false }); }
            step(&mut w);
        }
        assert_eq!(step(&mut w), 1);
        w.blast_trees(Vec3::new(529.0, 0.0, 500.0), ROCKET);
        assert_eq!(step(&mut w), 2);
        assert_eq!((down[0].0.x, down[1].0.x), (500.0, 530.0));
        assert!(down.iter().all(|d| d.1.x > 0.99), "away from what hit them: {down:?}");
    }
}
