//! Buildings that break. Each kind is divided into some hundreds of pieces
//! round jittered points ([`grid`]; the app cuts its mesh the same way). A hit
//! wears out the pieces near it. One that goes takes along what it carried: a
//! piece stands on the one below, or hangs on to a neighbour that does, up to
//! [`HANGS`] pieces far; a storey with too little left gives way whole, and
//! everything above comes down with it.
use crate::village::{House, HouseKind, GROUND_FLOOR, STOREY};
use glam::{Vec2, Vec3};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Power, where 1 breaks a piece, and reach in metres.
pub const SHELL: (f32, f32) = (0.10, 0.9);
pub const ROCKET: (f32, f32) = (1.35, 2.4);
pub const MISSILE: (f32, f32) = (2.4, 5.9);
/// How many buildings may have pieces gone, and pieces of them in all: each
/// is drawn by itself.
pub const RUINS: usize = 16;
pub const PIECES: usize = 4200;
/// A piece hangs on to its neighbours this many pieces from what is held up.
const HANGS: u8 = 2;
/// The share of a storey that can carry what is above.
const CARRIES: f32 = 0.60;

/// How a kind of house is divided: `n` pieces across, up and deep.
pub struct Grid { pub n: [usize; 3], pub half: Vec2, lows: Vec<f32>, pub seeds: Vec<Vec3> }

fn dice(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9E37_79B1);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}

const KINDS: [HouseKind; 11] = [HouseKind::Chalet, HouseKind::Stone, HouseKind::Barn, HouseKind::Chapel, HouseKind::Hotel, HouseKind::Flats, HouseKind::Tower, HouseKind::Terrace, HouseKind::Office, HouseKind::Hall, HouseKind::Ministry];

pub fn grid(kind: HouseKind) -> &'static Grid {
    static ALL: OnceLock<Vec<Grid>> = OnceLock::new();
    let n = KINDS.iter().position(|k| *k == kind).expect("every kind is listed");
    &ALL.get_or_init(|| KINDS.iter().map(|k| Grid::new(*k)).collect())[n]
}

impl Grid {
    fn new(kind: HouseKind) -> Self {
        let (half, _, top) = kind.size();
        // The glass tower breaks two storeys at a time.
        let (wide, floors) = if kind == HouseKind::Office { (4.4, 2) } else { (3.5, 1) };
        let mut lows = vec![0.0];
        if kind.tall() { lows.extend((0..kind.storeys()).step_by(floors).map(|f| GROUND_FLOOR + STOREY * f as f32)); }
        else { let layers = (top / 3.4).round().max(2.0); lows.extend((1..layers as usize).map(|k| top * k as f32 / layers)); }
        lows.push(top);
        let n = [(half.x * 2.0 / wide).round() as usize, lows.len() - 1, (half.y * 2.0 / wide).round() as usize];
        let mut g = Self { n, half, lows, seeds: Vec::new() };
        g.seeds = (0..n.iter().product::<usize>()).map(|c| {
            let ((low, high), h) = (g.cell(c), |k: u32| dice(c as u32 * 3 + k + kind as u32 * 7919) - 0.5);
            (low + high) * 0.5 + (high - low) * Vec3::new(h(0) * 0.5, h(1) * 0.16, h(2) * 0.5)
        }).collect();
        g
    }
    /// Across, up and deep of piece `c`, and back.
    pub fn place(&self, c: usize) -> [usize; 3] { let [x, _, z] = self.n; [c % x, c / (x * z), c / x % z] }
    pub fn number(&self, [x, y, z]: [usize; 3]) -> usize { x + self.n[0] * (z + self.n[2] * y) }
    /// The corners of its box in the house.
    pub fn cell(&self, c: usize) -> (Vec3, Vec3) {
        let [x, y, z] = self.place(c);
        let (w, d) = (self.half.x * 2.0 / self.n[0] as f32, self.half.y * 2.0 / self.n[2] as f32);
        let low = Vec3::new(x as f32 * w - self.half.x, self.lows[y], z as f32 * d - self.half.y);
        (low, Vec3::new(low.x + w, self.lows[y + 1], low.z + d))
    }
    /// Those that touch it with a side, itself left out.
    pub fn beside(&self, c: usize) -> impl Iterator<Item = usize> + '_ {
        let p = self.place(c);
        [(0, -1i32), (0, 1), (2, -1), (2, 1)].into_iter().filter_map(move |(axis, step)| {
            let mut q = p;
            q[axis] = p[axis].checked_add_signed(step as isize).filter(|v| *v < self.n[axis])?;
            Some(self.number(q))
        })
    }
}

/// Whether something at `at` in a house of this kind reaches it at all.
pub(crate) fn reached(kind: HouseKind, at: Vec3, reach: f32) -> bool {
    let (half, _, top) = kind.size();
    let off = (Vec2::new(at.x, at.z).abs() - half).max(Vec2::ZERO).length();
    off < reach && at.y < top + reach && at.y > -reach
}

/// A piece that comes loose: blown out, or `after` so many seconds because
/// nothing holds it up any more.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Loose { pub house: u32, pub piece: u16, pub blown: bool, pub after: f32 }

/// What is left of one building.
#[derive(Clone, Debug)]
pub struct Ruin { kind: HouseKind, health: Vec<f32> }

impl Ruin {
    pub fn stands(&self, piece: usize) -> bool { self.health[piece] > 0.0 }
    /// Upright boxes round what stands: middle, half size, foot and top.
    pub(crate) fn columns(&self) -> impl Iterator<Item = (Vec2, Vec2, f32, f32)> + '_ {
        let g = grid(self.kind);
        let [nx, ny, nz] = g.n;
        (0..nx * nz).flat_map(move |c| {
            let mut y = 0;
            std::iter::from_fn(move || {
                while y < ny && !self.stands(c + y * nx * nz) { y += 1; }
                if y == ny { return None; }
                let from = y;
                while y < ny && self.stands(c + y * nx * nz) { y += 1; }
                let ((low, side), (_, high)) = (g.cell(c + from * nx * nz), g.cell(c + (y - 1) * nx * nz));
                let (a, b) = (Vec2::new(low.x, low.z), Vec2::new(side.x, side.z));
                Some(((a + b) * 0.5, (b - a) * 0.5, if from == 0 { -4.0 } else { low.y }, high.y))
            })
        })
    }
    /// The highest thing that stands at `q` in the house; its floor, once it is down.
    pub(crate) fn top(&self, house: &House, q: Vec2) -> Option<f32> {
        let g = grid(self.kind);
        if q.x.abs() >= g.half.x || q.y.abs() >= g.half.y { return None; }
        let at = |v: f32, half: f32, n: usize| (((v + half) / (half * 2.0) * n as f32) as usize).min(n - 1);
        let c = at(q.x, g.half.x, g.n[0]) + g.n[0] * at(q.y, g.half.y, g.n[2]);
        let layer = g.n[0] * g.n[2];
        Some(house.at.y + (0..g.n[1]).rev().find(|y| self.stands(c + y * layer)).map_or(0.4, |y| g.lows[y + 1]))
    }
    /// What nothing holds up any more, in the order it lets go.
    fn unheld(&self) -> Vec<(usize, f32)> {
        let g = grid(self.kind);
        let layer = g.n[0] * g.n[2];
        let mut far = vec![u8::MAX; self.health.len()];
        let mut out = Vec::new();
        let mut broke = None;
        for y in 0..g.n[1] {
            let here = y * layer..(y + 1) * layer;
            for c in here.clone().filter(|c| self.stands(*c)) { if y == 0 || far[c - layer] != u8::MAX { far[c] = 0; } }
            for _ in 0..HANGS { for c in here.clone().filter(|c| self.stands(*c)) {
                let next = g.beside(c).map(|b| far[b].saturating_add(1)).min().unwrap_or(u8::MAX);
                if next <= HANGS { far[c] = far[c].min(next); }
            } }
            // Too little left to carry the rest.
            if (here.clone().filter(|c| far[*c] != u8::MAX).count() as f32) < layer as f32 * CARRIES { for c in here.clone() { far[c] = u8::MAX; } }
            for c in here.filter(|c| self.stands(*c) && far[*c] == u8::MAX) {
                let from = *broke.get_or_insert(y);
                out.push((c, 0.12 + 0.10 * (y - from) as f32 + 0.35 * dice(c as u32 * 5 + 11)));
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Ruins { all: BTreeMap<u32, Ruin>, opened: Vec<u32>, pieces: usize }

impl Ruins {
    pub fn open(&self, house: u32) -> Option<&Ruin> { if self.opened.contains(&house) { self.all.get(&house) } else { None } }
    pub fn opened(&self) -> &[u32] { &self.opened }

    pub fn hit(&mut self, house: u32, kind: HouseKind, at: Vec3, power: f32, reach: f32, out: &mut Vec<Loose>) {
        let g = grid(kind);
        let count = g.seeds.len();
        let open = self.opened.contains(&house);
        // No room for another: it keeps standing, with holes painted on.
        if !open && (self.opened.len() >= RUINS || self.pieces + count > PIECES) { return; }
        let ruin = self.all.entry(house).or_insert_with(|| Ruin { kind, health: vec![1.0; count] });
        let before = out.len();
        for c in 0..count {
            if !ruin.stands(c) { continue; }
            let (low, high) = g.cell(c);
            let off = at.distance(at.clamp(low, high));
            if off >= reach { continue; }
            ruin.health[c] -= power * (1.0 - off / reach);
            if !ruin.stands(c) { out.push(Loose { house, piece: c as u16, blown: true, after: 0.0 }); }
        }
        if out.len() == before { return; }
        if !open { self.opened.push(house); self.pieces += count; }
        for (c, after) in ruin.unheld() {
            ruin.health[c] = 0.0;
            out.push(Loose { house, piece: c as u16, blown: false, after });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::village::Houses;

    fn one(kind: HouseKind) -> Houses { Houses::from(vec![House { kind, at: Vec3::new(100.0, 5.0, -40.0), heading: 0.4, paint: 0 }]) }
    /// A spot on its front, `x` of the way across, `y` up.
    fn front(h: &Houses, x: f32, y: f32) -> Vec3 {
        let half = h[0].kind.size().0;
        let p = h[0].outside(Vec2::new(x * half.x, -half.y));
        Vec3::new(p.x, h[0].at.y + y, p.y)
    }

    #[test]
    fn a_missile_opens_a_wall_and_a_burst_of_the_gun_does_too() {
        for kind in KINDS {
            let mut h = one(kind);
            let p = front(&h, 0.3, 2.5);
            let gone = h.hit(p, MISSILE.0, MISSILE.1);
            assert!((1..=grid(kind).seeds.len()).contains(&gone.len()) && h.ruin(0).is_some(), "{kind:?}: {}", gone.len());
        }
        let mut h = one(HouseKind::Terrace);
        let p = front(&h, 0.31, 8.4);
        let shots = (1..).find(|_| !h.hit(p, SHELL.0, SHELL.1).is_empty()).unwrap();
        assert!((6..=20).contains(&shots), "{shots}");
        // A round goes in where the wall was.
        let into = (Vec3::new(front(&h, 0.31, 8.4).x, 0.0, p.z) - Vec3::new(h[0].at.x, 0.0, h[0].at.z)).normalize();
        let (a, b) = (p + into * 5.0, p - into * 1.0);
        assert!(h.walls(&[], a, b, 0.0).all(|w| w.enter(a, b).is_none()), "still a wall there");
    }

    #[test]
    fn what_is_broken_stays_broken_in_the_next_mission_and_the_plan_stays_whole() {
        let mut w = crate::World::on_flat(0.0);
        w.plan.houses = one(HouseKind::Terrace);
        let next = w.plan.clone();
        let p = front(&w.plan.houses, 0.3, 2.5);
        assert!(!w.plan.houses.hit(p, MISSILE.0, MISSILE.1).is_empty());
        assert!(next.houses.broken().is_empty());
        w.go_on(next.clone());
        assert_eq!(w.plan.houses.broken(), [0]);
        assert!(next.houses.broken().is_empty());
    }

    #[test]
    fn a_tower_comes_down_when_a_storey_is_shot_away_and_stands_before() {
        let mut h = one(HouseKind::Tower);
        let top = h.roof(100.0, -40.0).unwrap();
        let count = grid(HouseKind::Tower).seeds.len();
        // Each flies on through the hole of the last.
        let mut shoot = |h: &mut Houses, x: f32| {
            let at = front(h, x, 14.0);
            let ahead = (h[0].outside(Vec2::new(0.0, 1.0)) - h[0].outside(Vec2::ZERO)) * 40.0;
            let (a, b) = (at - Vec3::new(ahead.x, 0.0, ahead.y) * 0.2, at + Vec3::new(ahead.x, 0.0, ahead.y));
            let Some(t) = h.walls(&[], a, b, 0.0).filter_map(|w| w.enter(a, b)).reduce(f32::min) else { return 0 };
            h.hit(a.lerp(b, t), MISSILE.0, MISSILE.1).len()
        };
        let mut gone = shoot(&mut h, 0.0);
        assert!(gone < 14 && h.roof(100.0, -40.0) == Some(top), "one missile: {gone}");
        let mut missiles = 1;
        while gone < count / 2 && missiles < 12 { gone += shoot(&mut h, if missiles % 2 == 0 { -0.6 } else { 0.6 }); missiles += 1; }
        assert!((2..=6).contains(&missiles), "{missiles} missiles, {gone} of {count} gone");
        // The storeys below stay.
        let left = h.roof(100.0, -40.0).unwrap();
        assert!(left < top - 20.0 && left > 5.0, "{left}");
    }

    #[test]
    fn no_more_buildings_break_than_can_be_drawn() {
        let all: Vec<House> = (0..40).map(|k| House { kind: HouseKind::Terrace, at: Vec3::new(k as f32 * 60.0, 0.0, 0.0), heading: 0.0, paint: 0 }).collect();
        let mut h = Houses::from(all);
        for k in 0..40 { h.hit(Vec3::new(k as f32 * 60.0, 8.0, -6.5), MISSILE.0, MISSILE.1); }
        assert!(h.broken().len() <= RUINS && h.broken().len() * grid(HouseKind::Terrace).seeds.len() <= PIECES && h.broken().len() > 8, "{}", h.broken().len());
        // The one that was there first is still as it was.
        let h2 = h.clone();
        h.hit(Vec3::new(0.0, 8.0, -6.5), MISSILE.0, MISSILE.1);
        assert!(h2.ruin(0).unwrap().health != h.ruin(0).unwrap().health || h.broken().len() == h2.broken().len());
    }
}
