//! The ground the simulation flies over: terrain_fly's, pads included. One
//! height of it costs microseconds (the terrain is a formula, and a pad bends
//! it), and the wheels, the hull and the blade tips ask for hundreds a tick.
//! So near the aircraft heights come from a lattice of remembered points, and
//! the computer crew, who look a kilometre ahead every tick, get a coarser one.
//! Where a round far away meets the ground the formula itself answers.
use crate::fly::Fly;
use glam::{Vec2, Vec3};
use rotorwash::{flight::Ground, trees::Tree, village::Houses};
use std::{cell::RefCell, collections::HashMap};

/// Within this many metres of the aircraft the fine lattice answers.
const NEAR: f32 = 40.0;
/// Trees are looked up once per square of this many metres.
const WOOD: f32 = 32.0;

/// Remembered heights at points `step` metres apart, in a wrapped store of
/// `side` by `side` (a power of two). A point's height depends on its place
/// alone, so what has been asked before never changes an answer.
struct Lattice { step: f32, side: i32, points: Vec<Option<(i32, i32, f32)>> }

impl Lattice {
    fn new(step: f32, side: i32) -> Self { Self { step, side, points: vec![None; (side * side) as usize] } }

    fn height(&mut self, x: f32, z: f32, exact: impl Fn(f32, f32) -> f32) -> f32 {
        let (x, z) = (x / self.step, z / self.step);
        let (gx, gz) = (x.floor(), z.floor());
        let (u, v) = (x - gx, z - gz);
        let (step, side) = (self.step, self.side);
        let mut at = |i: i32, j: i32| {
            let slot = &mut self.points[((j & (side - 1)) * side + (i & (side - 1))) as usize];
            match slot {
                Some((a, b, h)) if (*a, *b) == (i, j) => *h,
                _ => { let h = exact(i as f32 * step, j as f32 * step); *slot = Some((i, j, h)); h }
            }
        };
        let (i, j) = (gx as i32, gz as i32);
        let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
        (a + (b - a) * u) * (1.0 - v) + (c + (d - c) * u) * v
    }
}

/// What is remembered of the world on screen: a metre apart under the
/// aircraft, finer than the land's own bumps, eight all round it, and half a
/// metre where bodies and wreckage come down: many of them, on one spot.
pub struct Memory { land: Option<(u32, usize)>, fine: Lattice, coarse: Lattice, fallen: Lattice, woods: HashMap<(i32, i32), Vec<Tree>>, houses: Houses }
impl Memory {
    /// The tree at `foot` is down.
    pub fn felled(&mut self, foot: Vec3) { for w in self.woods.values_mut() { w.retain(|t| t.foot != foot); } }
    /// The trees at `feet` stand again.
    pub fn raised(&mut self, feet: &[Vec3]) {
        let tile = |v: f32| (v / WOOD).floor() as i32;
        for f in feet { self.woods.remove(&(tile(f.x), tile(f.z))); }
    }
    /// The bare land under something that falls.
    pub fn under(&mut self, fly: &Fly, x: f32, z: f32) -> f32 { self.fallen.height(x, z, |x, z| fly.ground(x, z)) }
    /// About as high as the bare land: remembered eight metres apart.
    pub fn rough(&mut self, fly: &Fly, x: f32, z: f32) -> f32 { self.coarse.height(x, z, |x, z| fly.ground(x, z)) }
    /// Some of them broke.
    pub fn rebuilt(&mut self, houses: &Houses) { self.houses = houses.clone(); }
    /// Houses stand on the land: whatever asks for its height gets their roofs.
    pub fn with(houses: &Houses) -> Self { Self { houses: houses.clone(), ..Default::default() } }
}
impl Default for Memory {
    fn default() -> Self { Self { land: None, fine: Lattice::new(1.0, 128), coarse: Lattice::new(8.0, 512), fallen: Lattice::new(0.5, 512), woods: HashMap::new(), houses: Houses::default() } }
}

pub struct Land<'a> { fly: &'a Fly, memory: &'a RefCell<Memory>, houses: Houses, centre: Vec2 }

impl<'a> Land<'a> {
    /// `centre`: the aircraft.
    pub fn new(fly: &'a Fly, memory: &'a RefCell<Memory>, centre: Vec3) -> Self {
        let mut m = memory.borrow_mut();
        // Another world came on screen: other ground.
        if m.land != Some(fly.shown) { *m = Memory { land: Some(fly.shown), houses: m.houses.clone(), ..Default::default() }; }
        let houses = m.houses.clone();
        drop(m);
        Self { fly, memory, houses, centre: Vec2::new(centre.x, centre.z) }
    }
}

impl Ground for Land<'_> {
    fn height(&self, x: f32, z: f32) -> f32 {
        let land = self.land(x, z);
        self.houses.roof(x, z).map_or(land, |r| r.max(land))
    }
    fn land(&self, x: f32, z: f32) -> f32 {
        let exact = |x, z| self.fly.ground(x, z);
        if (Vec2::new(x, z) - self.centre).abs().max_element() > NEAR { exact(x, z) } else { self.memory.borrow_mut().fine.height(x, z, exact) }
    }
    /// The rough heights lie eight metres apart: a crag between two of them is lower than this.
    fn holds(&self, p: Vec3) -> bool { p.y <= self.about(p.x, p.z) + 24.0 && p.y <= self.height(p.x, p.z) }
    fn trees(&self, x: f32, z: f32, reach: f32) -> Vec<Tree> {
        let mut m = self.memory.borrow_mut();
        let tile = |v: f32| (v / WOOD).floor() as i32;
        let mut out = Vec::new();
        for j in tile(z - reach)..=tile(z + reach) { for i in tile(x - reach)..=tile(x + reach) {
            if m.woods.len() > 4096 { m.woods.clear(); }
            let wood = m.woods.entry((i, j)).or_insert_with(|| {
                let middle = Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * WOOD;
                self.fly.trees(middle, WOOD * 0.71).into_iter().filter(|t| (tile(t.0.x), tile(t.0.z)) == (i, j))
                    .map(|(foot, height, crown)| Tree { foot, height, crown }).collect()
            });
            out.extend(wood.iter().filter(|t| Vec2::new(t.foot.x - x, t.foot.z - z).length() < reach));
        } }
        out
    }
    fn about(&self, x: f32, z: f32) -> f32 {
        let land = self.memory.borrow_mut().coarse.height(x, z, |x, z| self.fly.ground(x, z));
        self.houses.roof(x, z).map_or(land, |r| r.max(land))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_land_whatever_was_asked_before() {
        let land = |x: f32, z: f32| (x * 0.11).sin() * 3.0 + (z * 0.07).cos() * 4.0;
        let fresh = || Lattice::new(1.0, 128);
        let mut used = fresh();
        for k in 0..4000 {
            // Far enough to wrap the store several times.
            let (x, z) = (k as f32 * 0.37 - 700.0, (k as f32 * 0.13).sin() * 300.0);
            let h = used.height(x, z, land);
            assert!((h - land(x, z)).abs() < 0.02, "{x} {z}: {h}");
            assert_eq!(h, fresh().height(x, z, land));
        }
    }
}
