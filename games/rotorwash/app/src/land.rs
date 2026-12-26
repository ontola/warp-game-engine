//! The ground the simulation flies over: terrain_fly's, pads included. One
//! height of it costs microseconds (the terrain is a formula, and a pad bends
//! it), and the wheels, the hull and the blade tips ask for hundreds a tick.
//! So near the aircraft heights come from a lattice of remembered points, and
//! the computer crew, who look a kilometre ahead every tick, get a coarser one.
//! Where a round far away meets the ground the formula itself answers.
use crate::fly::Fly;
use glam::{Vec2, Vec3};
use rotorwash::{flight::Ground, trees::Tree, village::Houses};
use std::{cell::RefCell, collections::HashMap, sync::mpsc::{channel, Receiver, Sender}};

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
        let (step, side) = (self.step, self.side);
        between(x / step, z / step, |i, j| {
            let slot = &mut self.points[((j & (side - 1)) * side + (i & (side - 1))) as usize];
            match slot {
                Some((a, b, h)) if (*a, *b) == (i, j) => *h,
                _ => { let h = exact(i as f32 * step, j as f32 * step); *slot = Some((i, j, h)); h }
            }
        })
    }
}

/// Metres between the points of the rough heights: their store is wider than
/// the reach of the laser every way.
const ROUGH: f32 = 8.0;
/// And between those where bodies and wreckage come down.
const FALLEN: f32 = 0.5;
/// A survey's points a side, wrapped. They come in squares of `SHEET` a side.
const SIDE: i32 = 1024;
const SHEET: i32 = 32;
const SHEETS: i32 = SIDE / SHEET;
/// Squares the other thread is asked for at a time, of all that lies ahead.
const ORDERED: usize = 4;

/// Heights `step` metres apart that another thread fills ahead of time. The
/// gun's and the laser's line cross kilometres of land and swing over more all
/// the time, and a salvo throws hundreds of pieces over one field: asked for
/// then, that took hundreds of heights in one tick. A height that isn't there
/// yet is worked out on the spot, and is the same one: when the other thread is
/// done changes no answer.
struct Survey { step: f32, heights: Vec<f32>, sheets: Vec<Sheet>, crew: Option<(Sender<(i32, i32)>, Receiver<((i32, i32), Vec<f32>)>)>, ordered: Vec<(i32, i32)>, done_at: Option<(i32, i32)> }

/// Which square of the land a part of the store holds, and whether all of it.
#[derive(Clone, Copy, PartialEq)]
struct Sheet { at: (i32, i32), whole: bool }

impl Survey {
    fn new(step: f32) -> Self {
        Self { step, heights: vec![f32::NAN; (SIDE * SIDE) as usize], sheets: vec![Sheet { at: (i32::MAX, i32::MAX), whole: false }; (SHEETS * SHEETS) as usize], crew: None, ordered: Vec::new(), done_at: None }
    }
    fn place((a, b): (i32, i32)) -> usize { (b.rem_euclid(SHEETS) * SHEETS + a.rem_euclid(SHEETS)) as usize }
    fn first(place: usize) -> usize { place * (SHEET * SHEET) as usize }

    fn point(&mut self, i: i32, j: i32, exact: &impl Fn(f32, f32) -> f32) -> f32 {
        let at = (i.div_euclid(SHEET), j.div_euclid(SHEET));
        let place = Self::place(at);
        let work = || exact(i as f32 * self.step, j as f32 * self.step);
        let sheet = self.sheets[place];
        if sheet.at != at {
            // Land from beyond the store does not push out a finished square.
            if sheet.whole { return work(); }
            self.sheets[place].at = at;
            self.heights[Self::first(place)..][..(SHEET * SHEET) as usize].fill(f32::NAN);
        }
        let slot = &mut self.heights[Self::first(place) + (j.rem_euclid(SHEET) * SHEET + i.rem_euclid(SHEET)) as usize];
        if slot.is_nan() { *slot = work(); }
        *slot
    }

    fn height(&mut self, x: f32, z: f32, exact: impl Fn(f32, f32) -> f32) -> f32 {
        between(x / self.step, z / self.step, |i, j| self.point(i, j, &exact))
    }

    /// Takes in what the other thread has ready.
    fn take_in(&mut self) {
        while let Some((at, sheet)) = self.crew.as_ref().and_then(|(_, ready)| ready.try_recv().ok()) {
            let place = Self::place(at);
            self.heights[Self::first(place)..][..sheet.len()].copy_from_slice(&sheet);
            self.sheets[place] = Sheet { at, whole: true };
            self.ordered.retain(|o| *o != at);
        }
    }

    /// Asks the other thread for a square. `land` makes its own copy of the land.
    fn order<F: Fn(f32, f32) -> f32 + Send + 'static>(&mut self, at: (i32, i32), land: impl FnOnce() -> F) {
        let step = self.step;
        let (orders, _) = self.crew.get_or_insert_with(|| {
            let (orders, asked) = channel::<(i32, i32)>();
            let (done, ready) = channel();
            let land = land();
            std::thread::spawn(move || for (a, b) in asked {
                let sheet = (0..SHEET * SHEET).map(|k| land((a * SHEET + k % SHEET) as f32 * step, (b * SHEET + k / SHEET) as f32 * step)).collect();
                if done.send(((a, b), sheet)).is_err() { break; }
            });
            (orders, ready)
        });
        if orders.send(at).is_ok() { self.ordered.push(at); }
    }

    fn square(&self, x: f32, z: f32) -> (i32, i32) {
        let across = SHEET as f32 * self.step;
        ((x / across).floor() as i32, (z / across).floor() as i32)
    }
    fn missing(&self, at: (i32, i32)) -> bool { self.sheets[Self::place(at)] != Sheet { at, whole: true } }

    /// Asks for the nearest squares round (x, z) that are missing, until the
    /// whole store is there.
    fn look_ahead<F: Fn(f32, f32) -> f32 + Send + 'static>(&mut self, x: f32, z: f32, land: impl Fn() -> F) {
        self.take_in();
        let middle = self.square(x, z);
        if !self.ordered.is_empty() || self.done_at == Some(middle) { return; }
        let half = SHEETS / 2;
        let mut missing: Vec<_> = (-half..half).flat_map(|b| (-half..half).map(move |a| (middle.0 + a, middle.1 + b))).filter(|&at| self.missing(at)).collect();
        if missing.is_empty() { self.done_at = Some(middle); return; }
        missing.sort_unstable_by_key(|at| (at.0 - middle.0).pow(2) + (at.1 - middle.1).pow(2));
        for at in missing.into_iter().take(ORDERED) { self.order(at, &land); }
    }

    /// Asks for the square (x, z) is in and the eight round it.
    fn look_round<F: Fn(f32, f32) -> f32 + Send + 'static>(&mut self, x: f32, z: f32, land: impl Fn() -> F) {
        let middle = self.square(x, z);
        if !self.missing(middle) || self.ordered.contains(&middle) { return; }
        for (a, b) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)] {
            let at = (middle.0 + a, middle.1 + b);
            if self.missing(at) && !self.ordered.contains(&at) { self.order(at, &land); }
        }
    }
}

/// The height at (x, z) between the four points of a lattice one apart.
fn between(x: f32, z: f32, mut at: impl FnMut(i32, i32) -> f32) -> f32 {
    let (gx, gz) = (x.floor(), z.floor());
    let (u, v) = (x - gx, z - gz);
    let (i, j) = (gx as i32, gz as i32);
    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
    (a + (b - a) * u) * (1.0 - v) + (c + (d - c) * u) * v
}

/// What is remembered of the world on screen: a metre apart under the
/// aircraft, finer than the land's own bumps, eight all round it, and half a
/// metre where bodies and wreckage come down: many of them, on one spot.
pub struct Memory { land: Option<(u32, usize)>, fine: Lattice, coarse: Survey, fallen: Survey, woods: HashMap<(i32, i32), Vec<Tree>>, houses: Houses }
impl Memory {
    /// The tree at `foot` is down.
    pub fn felled(&mut self, foot: Vec3) { for w in self.woods.values_mut() { w.retain(|t| t.foot != foot); } }
    /// The trees at `feet` stand again.
    pub fn raised(&mut self, feet: &[Vec3]) {
        let tile = |v: f32| (v / WOOD).floor() as i32;
        for f in feet { self.woods.remove(&(tile(f.x), tile(f.z))); }
    }
    /// The bare land under something that falls.
    pub fn under(&mut self, fly: &Fly, x: f32, z: f32) -> f32 {
        // What flies here is followed by more, that lands round it.
        self.falls_near(fly, x, z);
        self.fallen.height(x, z, |x, z| fly.ground(x, z))
    }
    /// Something may come down round (x, z) soon, but what does already goes first.
    pub fn aimed_at(&mut self, fly: &Fly, x: f32, z: f32) { if self.fallen.ordered.is_empty() { self.falls_near(fly, x, z); } }
    fn falls_near(&mut self, fly: &Fly, x: f32, z: f32) { if self.land == Some(fly.shown) { self.fallen.look_round(x, z, || fly.surveyor()); } }
    /// About as high as the bare land: remembered eight metres apart.
    pub fn rough(&mut self, fly: &Fly, x: f32, z: f32) -> f32 { self.coarse.height(x, z, |x, z| fly.ground(x, z)) }
    /// Once a tick: the land round the aircraft is looked up before anybody asks.
    pub fn look_ahead(&mut self, fly: &Fly, centre: Vec3) { self.fallen.take_in(); if self.land == Some(fly.shown) { self.coarse.look_ahead(centre.x, centre.z, || fly.surveyor()); } }
    /// Some of them broke.
    pub fn rebuilt(&mut self, houses: &Houses) { self.houses = houses.clone(); }
    /// Houses stand on the land: whatever asks for its height gets their roofs.
    pub fn with(houses: &Houses) -> Self { Self { houses: houses.clone(), ..Default::default() } }
}
impl Default for Memory {
    fn default() -> Self { Self { land: None, fine: Lattice::new(1.0, 128), coarse: Survey::new(ROUGH), fallen: Survey::new(FALLEN), woods: HashMap::new(), houses: Houses::default() } }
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

    #[test]
    fn another_thread_fills_the_land_ahead_and_changes_no_answer() {
        let land = |x: f32, z: f32| (x * 0.011).sin() * 30.0 + (z * 0.007).cos() * 40.0;
        let mut ahead = Survey::new(ROUGH);
        for centre in [Vec2::ZERO, Vec2::new(900.0, -3000.0)] {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while ahead.done_at != Some(((centre.x / 256.0).floor() as i32, (centre.y / 256.0).floor() as i32)) {
                assert!(std::time::Instant::now() < until, "never done");
                ahead.look_ahead(centre.x, centre.y, || land);
            }
            for k in 0..4000 {
                let angle = k as f32 * 0.7;
                let p = centre + Vec2::new(angle.cos(), angle.sin()) * (k as f32 - 90.0);
                let asked = std::cell::Cell::new(0);
                let h = ahead.height(p.x, p.y, |x, z| { asked.set(asked.get() + 1); land(x, z) });
                if k < 3800 { assert_eq!(asked.get(), 0, "{p} was not there"); }
                assert_eq!(h, between(p.x / 8.0, p.y / 8.0, |i, j| land(i as f32 * 8.0, j as f32 * 8.0)));
            }
            // From far outside: right, and it pushes nothing out.
            let far = centre + Vec2::splat(9000.0);
            assert_eq!(ahead.height(far.x, far.y, land), between(far.x / 8.0, far.y / 8.0, |i, j| land(i as f32 * 8.0, j as f32 * 8.0)));
            assert!(ahead.sheets.iter().all(|s| s.whole));
        }
    }

    #[test]
    fn where_one_piece_falls_the_land_is_ready_for_the_rest() {
        let land = |x: f32, z: f32| (x * 0.11).sin() * 3.0 + (z * 0.07).cos() * 4.0;
        let mut fallen = Survey::new(FALLEN);
        for hit in [Vec2::new(-700.0, 300.0), Vec2::new(-700.0 + SIDE as f32 * FALLEN, 300.0), Vec2::new(-690.0, 300.0)] {
            fallen.look_round(hit.x, hit.y, || land);
            // Asked again before it is there: no second order.
            let n = fallen.ordered.len();
            fallen.look_round(hit.x, hit.y, || land);
            assert_eq!(fallen.ordered.len(), n);
            let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while !fallen.ordered.is_empty() { assert!(std::time::Instant::now() < until, "never done"); fallen.take_in(); }
            for k in 0..500 {
                let p = hit + Vec2::from_angle(k as f32) * (k as f32 / 32.0);
                let h = fallen.height(p.x, p.y, |_, _| panic!("{p} was not there"));
                assert_eq!(h, between(p.x / FALLEN, p.y / FALLEN, |i, j| land(i as f32 * FALLEN, j as f32 * FALLEN)));
            }
        }
    }
}
