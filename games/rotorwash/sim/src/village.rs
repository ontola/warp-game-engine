//! A village along the valley road: where its houses stand, and what of them
//! is in the way of an aircraft, a round or a laser. The shapes are drawn by
//! `app/src/village.rs`.
use crate::escort::{Foe, From, Road};
use crate::mission::TargetKind;
use glam::{Vec2, Vec3};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, Hash)]
pub enum HouseKind { Chalet, Stone, Barn, Chapel }

/// A house with a gable roof, its front and one gable towards the road.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct House {
    pub kind: HouseKind,
    /// The middle of its floor.
    pub at: Vec3,
    pub heading: f32,
    /// Which of its paints, 0..3.
    pub paint: u8,
}

/// The chapel's tower: half its width, how far in front of the middle it
/// stands and how high it is, spire left out.
pub const TOWER: (f32, f32, f32) = (1.8, 6.2, 11.0);

impl HouseKind {
    /// Half the width and half the depth, and the height of eaves and ridge.
    pub fn size(self) -> (Vec2, f32, f32) {
        match self {
            HouseKind::Chalet => (Vec2::new(5.0, 6.2), 5.2, 8.0),
            HouseKind::Stone => (Vec2::new(4.2, 5.0), 4.9, 7.7),
            HouseKind::Barn => (Vec2::new(5.4, 7.6), 4.0, 8.0),
            HouseKind::Chapel => (Vec2::new(3.8, 7.0), 5.4, 9.4),
        }
    }
}

impl House {
    /// A point in the house's own directions: x to its right, y towards its back.
    fn inside(&self, x: f32, z: f32) -> Vec2 {
        let d = Vec2::new(x - self.at.x, z - self.at.z);
        let front = Vec2::new(self.heading.sin(), -self.heading.cos());
        Vec2::new(d.dot(Vec2::new(-front.y, front.x)), -d.dot(front))
    }
    /// The roof's height over (x, z), if that is under it.
    pub fn roof(&self, x: f32, z: f32) -> Option<f32> {
        let (half, eaves, ridge) = self.kind.size();
        let q = self.inside(x, z);
        if self.kind == HouseKind::Chapel && q.x.abs() < TOWER.0 && (q.y + TOWER.1).abs() < TOWER.0 { return Some(self.at.y + TOWER.2); }
        (q.x.abs() < half.x && q.y.abs() < half.y).then(|| self.at.y + ridge + (eaves - ridge) * q.x.abs() / half.x)
    }
}

/// The highest roof over (x, z).
pub fn roofs(houses: &[House], x: f32, z: f32) -> Option<f32> {
    houses.iter().filter(|h| (h.at.x - x).abs() < 11.0 && (h.at.z - z).abs() < 11.0).filter_map(|h| h.roof(x, z)).reduce(f32::max)
}

/// Metres of level ground round a house, and how steep a bank beside the road
/// may be.
pub const PLOT: f32 = 1.5;
const BANK: f32 = 0.45;

/// Half the length of the village, along the road.
const HALF: f32 = 170.0;

/// The place between two shares of the road where the most houses fit, and
/// those houses.
pub fn find(road: &Road, within: [f32; 2], foes: &[Foe], land: impl Fn(Vec2) -> Option<f32>) -> (f32, Vec<House>) {
    let steps = ((within[1] - within[0]) * road.length() / 90.0).ceil().max(1.0) as usize;
    let mut best = (within[0], Vec::new());
    for k in 0..=steps {
        let share = within[0] + (within[1] - within[0]) * k as f32 / steps as f32;
        let foes: Vec<Foe> = foes.iter().map(|f| Foe { at: if f.village { f.at + share } else { f.at }, ..f.clone() }).collect();
        let houses = along(road, share, &foes, &land);
        if houses.len() > best.1.len() { best = (share, houses); }
    }
    best
}

/// Houses on both sides of `road` round its `share`, where the `land` (its
/// height, or none where nothing can stand) is not too steep and nobody of
/// `foes` waits. Always the same for the same road.
pub fn along(road: &Road, share: f32, foes: &[Foe], land: impl Fn(Vec2) -> Option<f32>) -> Vec<House> {
    let middle = road.length() * share;
    let mut dice = 0x51ed_270bu32;
    let mut roll = move || { dice ^= dice << 13; dice ^= dice >> 17; dice ^= dice << 5; (dice >> 8) as f32 / (1u32 << 24) as f32 };
    let mut out: Vec<House> = Vec::new();
    for row in 0..2 {
        for side in [-1.0f32, 1.0] {
            let mut s = middle - HALF * if row == 0 { 1.0 } else { 0.7 };
            while s < middle + HALF * if row == 0 { 1.0 } else { 0.7 } {
                let (kind, paint, back, gap) = (roll(), (roll() * 3.0) as u8, roll(), roll());
                let chapel = !out.iter().any(|h| h.kind == HouseKind::Chapel) && row == 0 && s > middle - 30.0;
                let kind = if chapel { HouseKind::Chapel } else if kind < 0.5 { HouseKind::Chalet } else if kind < 0.8 || row == 0 { HouseKind::Stone } else { HouseKind::Barn };
                let (half, ..) = kind.size();
                let lane = side * (8.5 + half.y + back * 4.0 + row as f32 * 26.0);
                let from = s;
                s += half.x * 2.0 + 5.0 + gap * 9.0;
                // The men of the escort stand here.
                let waits = |f: &Foe| f.kind == TargetKind::Man && (f.from == From::Left) == (side < 0.0)
                    && from > f.at * road.length() - 9.0 && from < f.at * road.length() + f.count as f32 * 5.0 + 9.0;
                if row == 0 && foes.iter().any(waits) { continue; }
                let (p, way) = road.at(from);
                let across = Vec2::new(-way.y, way.x);
                let c = Vec2::new(p.x, p.z) + across * lane;
                let front = -across * side;
                let corners = [Vec2::ZERO, across * half.y + way * half.x, across * half.y - way * half.x, -across * half.y + way * half.x, -across * half.y - way * half.x].map(|d| land(c + d));
                let Some(heights) = corners.into_iter().collect::<Option<Vec<f32>>>() else { continue };
                let (low, high) = heights.iter().fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(*y), h.max(*y)));
                if high - low > 9.0 || (heights[0] - p.y).abs() > 13.0 { continue; }
                // A bend in the road brings houses together, or onto the road.
                let clear = |o: &House| Vec2::new(o.at.x, o.at.z).distance(c) > half.length() + o.kind.size().0.length() * 0.75;
                let on_road = (0..80).any(|k| { let q = road.at(from + (k as f32 - 40.0) * 6.0).0; Vec2::new(q.x, q.z).distance(c) < half.length() + 3.6 });
                if on_road || !out.iter().all(clear) { continue; }
                // Into the slope rather than on stilts.
                let level = heights[0] * 0.7 + (low * 0.5 + p.y * 0.5) * 0.3;
                // And near the road no higher or lower than the bank between
                // them can take up, or the plot would bend the road.
                let level = (0..80).map(|k| road.at(from + (k as f32 - 40.0) * 2.0).0).fold(level, |level, q| {
                    let bank = BANK * (Vec2::new(q.x, q.z).distance(c) - half.y - PLOT - 4.0).max(0.0);
                    level.clamp(q.y - bank, q.y + bank)
                });
                out.push(House { kind, at: Vec3::new(c.x, level, c.y), heading: front.x.atan2(-front.y), paint });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn houses_line_the_road_and_block_the_way() {
        let road = Road::new((0..100).map(|k| { let x = k as f32 * 40.0; Vec3::new(x, 0.0, 200.0 * (x / 600.0).sin()) }).collect());
        let men = Foe { kind: TargetKind::Man, at: 0.62, from: From::Right, village: false, count: 4 };
        let houses = along(&road, 0.62, &[men], |_| Some(1.0));
        assert!((18..60).contains(&houses.len()), "{} houses", houses.len());
        assert_eq!(houses.iter().filter(|h| h.kind == HouseKind::Chapel).count(), 1);
        for h in &houses {
            // Its front looks at the road: nearer to it than its back.
            let front = Vec2::new(h.heading.sin(), -h.heading.cos());
            let to_road = |p: Vec2| (0..1000).map(|k| { let q = road.at(k as f32 * 4.0).0; Vec2::new(q.x, q.z).distance(p) }).fold(f32::MAX, f32::min);
            let c = Vec2::new(h.at.x, h.at.z);
            assert!(to_road(c + front * 6.0) < to_road(c - front * 6.0));
            let (half, _, ridge) = h.kind.size();
            assert!(to_road(c) > half.y + 3.4);
            assert!((roofs(&houses, h.at.x, h.at.z).unwrap() - h.at.y - ridge).abs() < 1e-3);
        }
        for k in 0..900 { let p = road.at(k as f32 * 4.0).0; assert_eq!(roofs(&houses, p.x, p.z), None); }
    }
}
