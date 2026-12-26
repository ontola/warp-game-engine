//! The displays are touched: a finger, or what a hand points at, on their
//! glass. Which areas a page has is told here once, for who draws them and
//! for who presses them. Places on a page are in 512ths of its side, from the
//! top left.
use crate::cockpit::{Cockpit, Display, Seat};
use crate::hydra::Weapon;
use crate::{Event, Page, World};
use glam::{Vec2, Vec3};

/// The side of a page.
pub const SIDE: f32 = 512.0;
/// The row of page names along the bottom begins here.
pub const TABS: f32 = 448.0;
/// The pages in that row.
pub const PAGES: [(Page, &str); 6] = [(Page::Tsd, "MAP"), (Page::Wpn, "WPN"), (Page::Cam, "CAM"), (Page::Flt, "FLT"), (Page::Eng, "ENG"), (Page::Chk, "CHK")];
/// Who pointed at an area stays on it until this far outside.
const HOLDS: f32 = 14.0;
/// A hand points no further than this, metres.
const REACH: f32 = 1.4;

/// What touching an area does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch { Show(Page), Arm(Weapon), Range(f32), Waypoint }

/// `[x, y, w, h]` on the page.
#[derive(Clone, Copy, Debug)]
pub struct Area { pub at: [f32; 4], pub does: Touch }

impl Area {
    fn holds(&self, p: Vec2, spare: f32) -> bool {
        let [x, y, w, h] = self.at;
        p.x >= x - spare && p.y >= y - spare && p.x <= x + w + spare && p.y <= y + h + spare
    }
}

fn frame(d: &Display) -> (Vec3, Vec3, Vec3) {
    let (s, c) = d.tilt.to_radians().sin_cos();
    (Vec3::from(d.at), Vec3::new(0.0, c, -s), Vec3::new(0.0, s, c))
}

impl Display {
    /// Which way its glass faces.
    pub fn out(&self) -> Vec3 { frame(self).2 }
    /// Where a place on the page is in the cockpit.
    pub fn place(&self, p: Vec2) -> Vec3 {
        let (at, up, _) = frame(self);
        at + (Vec3::X * (p.x / SIDE - 0.5) + up * (0.5 - p.y / SIDE)) * self.size
    }
    /// The place on the page that `p` is in front of, and how far, metres.
    fn under(&self, p: Vec3) -> (Vec2, f32) {
        let (at, up, out) = frame(self);
        let d = p - at;
        (Vec2::new(d.x / self.size + 0.5, 0.5 - d.dot(up) / self.size) * SIDE, d.dot(out))
    }
}

fn on(p: Vec2) -> bool { p.cmpge(Vec2::ZERO).all() && p.cmple(Vec2::splat(SIDE)).all() }

impl Cockpit {
    /// The display of `seat` a ray meets, and where on its page.
    pub fn glass(&self, seat: Seat, origin: Vec3, dir: Vec3) -> Option<(usize, Vec2)> {
        let dir = dir.normalize_or_zero();
        self.displays.iter().filter(|d| d.seat == seat).find_map(|d| {
            let far = d.under(origin).1 / -dir.dot(d.out()).min(-1e-3);
            let p = d.under(origin + dir * far).0;
            (far > 0.0 && far < REACH && on(p)).then_some((d.side, p))
        })
    }
    /// The display of `seat` whose glass is within `reach` metres of a
    /// fingertip, where on its page, and how far the tip is in front of it.
    pub fn glass_near(&self, seat: Seat, tip: Vec3, reach: f32) -> Option<(usize, Vec2, f32)> {
        self.displays.iter().filter(|d| d.seat == seat).find_map(|d| { let (p, far) = d.under(tip); (far.abs() < reach && on(p)).then_some((d.side, p, far)) })
    }
    pub fn display(&self, seat: Seat, side: usize) -> Option<&Display> { self.displays.iter().find(|d| d.seat == seat && d.side == side) }
}

impl World {
    /// What there is to touch on a display now.
    pub fn areas(&self, seat: Seat, side: usize) -> Vec<Area> {
        if !self.systems.mfd_on(seat.index(), side) { return Vec::new(); }
        let wide = SIDE / PAGES.len() as f32;
        let mut out: Vec<Area> = PAGES.iter().enumerate().map(|(k, p)| Area { at: [k as f32 * wide, TABS, wide, SIDE - TABS], does: Touch::Show(p.0) }).collect();
        match self.mfd[seat.index()][side].page {
            Page::Wpn if seat == Seat::Pilot => out.extend([(12.0, Weapon::Hellfire), (262.0, Weapon::Hydra)].map(|(x, w)| Area { at: [x, 58.0, 238.0, 164.0], does: Touch::Arm(w) })),
            Page::Tsd => {
                out.extend([(116.0, 1.0 / 1.6), (300.0, 1.6)].map(|(y, by)| Area { at: [6.0, y, 84.0, 84.0], does: Touch::Range(by) }));
                if self.plan.waypoints.len() > 1 { out.push(Area { at: [332.0, 6.0, 176.0, 92.0], does: Touch::Waypoint }); }
            }
            _ => {}
        }
        out
    }

    /// The area under `p`. The one that was, `was`, keeps a hand that trembles
    /// at its edge.
    pub fn area(&self, seat: Seat, side: usize, p: Vec2, was: Option<Touch>) -> Option<Area> {
        let all = self.areas(seat, side);
        all.iter().find(|a| Some(a.does) == was && a.holds(p, HOLDS)).or_else(|| all.iter().find(|a| a.holds(p, 0.0))).copied()
    }

    /// Somebody touches a display.
    pub(crate) fn touch(&mut self, seat: Seat, side: usize, what: Touch) {
        if !self.areas(seat, side).iter().any(|a| a.does == what) { return; }
        let m = &mut self.mfd[seat.index()][side];
        match what {
            Touch::Show(page) => m.page = page,
            Touch::Range(by) => m.range = (m.range * by).clamp(400.0, 16_000.0),
            Touch::Waypoint => self.progress.waypoint = (self.progress.waypoint + 1) % self.plan.waypoints.len().max(1),
            Touch::Arm(w) => if self.weapon != w { self.weapon = w; self.events.push(Event::Armed { weapon: w }); },
        }
        self.events.push(Event::Touched { seat: seat.index(), side });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Flat;
    use crate::SeatInput;

    #[test]
    fn a_hand_points_at_what_is_drawn_there() {
        let w = World::on_flat(0.0).hot();
        for d in &w.cockpit.displays {
            for p in [Vec2::new(40.0, 480.0), Vec2::new(256.0, 256.0), Vec2::new(500.0, 20.0)] {
                let at = d.place(p);
                let eye = w.cockpit.eye(d.seat);
                let (side, q) = w.cockpit.glass(d.seat, eye, at - eye).unwrap();
                assert!(side == d.side && q.distance(p) < 0.5, "{q} for {p}");
                let (side, q, far) = w.cockpit.glass_near(d.seat, at + d.out() * 0.02, 0.03).unwrap();
                assert!(side == d.side && q.distance(p) < 0.5 && (far - 0.02).abs() < 1e-4);
            }
            // Away from it there is no glass.
            let eye = w.cockpit.eye(d.seat);
            assert!(w.cockpit.glass(d.seat, eye, eye - Vec3::from(d.at)).is_none());
            // A finger wide, the smallest of them.
            for a in w.areas(d.seat, d.side) { assert!(a.at[2].min(a.at[3]) * d.size / SIDE > 0.019, "{a:?}"); }
        }
    }

    #[test]
    fn the_weapon_is_chosen_on_the_display() {
        let mut w = World::on_flat(0.0).hot();
        let mut press = |w: &mut World, side: usize, p: Vec2| {
            let does = w.area(Seat::Pilot, side, p, None).map(|a| a.does);
            let mut input = [SeatInput::default(); 2];
            input[0].touch = does.map(|d| (side, d));
            w.tick(input, &Flat(0.0));
        };
        press(&mut w, 0, Vec2::new(120.0, 480.0));
        assert_eq!(w.mfd[0][0].page, Page::Wpn);
        press(&mut w, 0, Vec2::new(380.0, 140.0));
        assert_eq!(w.weapon, Weapon::Hydra);
        press(&mut w, 0, Vec2::new(130.0, 140.0));
        assert_eq!(w.weapon, Weapon::Hellfire);
        // Nothing there.
        press(&mut w, 0, Vec2::new(256.0, 330.0));
        assert_eq!((w.weapon, w.mfd[0][0].page), (Weapon::Hellfire, Page::Wpn));
    }

    #[test]
    fn a_trembling_hand_stays_on_its_area() {
        let w = World::on_flat(0.0).hot();
        let first = w.area(Seat::Pilot, 0, Vec2::new(80.0, 480.0), None).unwrap().does;
        assert_eq!(w.area(Seat::Pilot, 0, Vec2::new(92.0, 480.0), Some(first)).unwrap().does, first);
        assert_ne!(w.area(Seat::Pilot, 0, Vec2::new(110.0, 480.0), Some(first)).unwrap().does, first);
    }
}
