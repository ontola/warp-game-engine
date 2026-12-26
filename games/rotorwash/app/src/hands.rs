//! Hands on the cockpit in a headset: a fingertip pushes keys and throws
//! switches, a closed hand moves the power levers and takes the checklist off
//! its board. Everything here is in the body frame, metres.
//!
//! What a finger does depends on how it moves, so that brushing past does
//! little: a key goes in when pushed towards the panel, a switch goes the way
//! it is pushed.
use crate::{art, kit, rig};
use glam::{Affine3A, Vec3};
use rotorwash::cockpit::{Kind, Seat};
use rotorwash::systems::Lever;
use rotorwash::World;

/// A finger's or a hand's move on switch `.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act { Press(usize), Back(usize) }

/// How far a finger pushes a switch before it goes over.
const THROW: f32 = 0.008;
/// How far a hand moves a power lever for its next gate.
const GATE: f32 = 0.030;
/// In the air OFF, which stops that engine, takes a pull this much longer.
const FIRM: f32 = 2.5;
/// How near a power lever's grip a hand has to close to hold it: in the air it
/// may be after the lever for flying, so there it has to be round the grip.
const REACHES: [f32; 2] = [0.09, 0.055];
/// How far outside a switch the finger must go before it can work it again.
const CLEAR: f32 = 0.012;

/// Where a finger meets switch `i`, and within what distance.
fn target(world: &World, i: usize) -> Option<(Vec3, f32)> {
    let s = &world.cockpit.switches[i];
    let out = |y: f32| Vec3::from(s.at) + Vec3::from(s.face).normalize() * y;
    match s.kind {
        Kind::Key => Some((out(0.003), 0.013)),
        Kind::Button => Some((out(0.008), 0.018)),
        Kind::Toggle => Some((out(0.022), 0.020)),
        Kind::Guarded => Some((out(0.022), 0.024)),
        Kind::Lever => Some((lever(world, i), 0.030)),
        Kind::Grip => None,
    }
}

/// The grip of power lever `i` where it stands now.
fn lever(world: &World, i: usize) -> Vec3 { rig::thrown(world, i).translation.into() }

/// With the controls in hand and in the air, the switches that stop engines
/// and rotors answer the pointer and a closed hand only: a finger that brushes
/// a console must not.
fn open(world: &World, seat: Seat, i: usize) -> bool {
    let s = &world.cockpit.switches[i];
    s.seat == seat && (world.on_ground || world.flying != Some(seat) || matches!(s.kind, Kind::Key | Kind::Button))
}

/// The switch nearest to `at` within `reach` of its surface, for the ring
/// round it and the trigger.
pub fn near(world: &World, seat: Seat, at: Vec3, reach: f32) -> Option<usize> {
    (0..world.cockpit.switches.len()).filter(|&i| open(world, seat, i))
        .filter_map(|i| target(world, i).map(|(c, r)| (c.distance(at) - r, i)))
        .filter(|(d, _)| *d < reach).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, i)| i)
}

/// How far to lift a drawn fingertip at `at` so that it rests on the panel
/// instead of going through it.
pub fn rest(world: &World, seat: Seat, at: Vec3) -> Vec3 {
    let Some(i) = near(world, seat, at, 0.03) else {
        return world.cockpit.glass_near(seat, at, 0.03).and_then(|(side, _, far)| world.cockpit.display(seat, side).map(|d| d.out() * (0.003 - far).max(0.0))).unwrap_or(Vec3::ZERO);
    };
    let s = &world.cockpit.switches[i];
    if s.kind == Kind::Lever { return Vec3::ZERO; }
    let face = Vec3::from(s.face).normalize();
    face * (0.003 - (at - Vec3::from(s.at)).dot(face)).max(0.0)
}

#[derive(Clone, Copy, Debug)]
struct Contact { switch: usize, from: Vec3, done: bool }

/// One fingertip: what it touches, and whether that has answered yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Finger { last: Option<Vec3>, contact: Option<Contact> }

impl Finger {
    /// What it touches.
    pub fn on(&self) -> Option<usize> { self.contact.map(|c| c.switch) }
    /// The switch it touches was worked another way: not again by this touch.
    pub fn spent(&mut self) { if let Some(c) = &mut self.contact { c.done = true; } }

    /// The fingertip is at `tip` now (`None`: not tracked, or busy).
    pub fn step(&mut self, world: &World, seat: Seat, tip: Option<Vec3>) -> Option<Act> {
        let Some(tip) = tip else { *self = Self::default(); return None };
        let last = self.last.replace(tip).unwrap_or(tip);
        if self.contact.is_some_and(|c| !open(world, seat, c.switch) || target(world, c.switch).is_none_or(|(at, r)| at.distance(tip) > r + CLEAR)) { self.contact = None; }
        if self.contact.is_none() {
            // Along the way since the last tick: a quick poke counts too.
            let way = tip - last;
            self.contact = (0..world.cockpit.switches.len()).filter(|&i| open(world, seat, i)).filter_map(|i| {
                let (at, r) = target(world, i)?;
                let p = last + way * ((at - last).dot(way) / way.length_squared().max(1e-9)).clamp(0.0, 1.0);
                (p.distance(at) < r).then_some((p.distance(at) / r, Contact { switch: i, from: p, done: false }))
            }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|c| c.1);
        }
        let c = self.contact.as_mut().filter(|c| !c.done)?;
        let s = &world.cockpit.switches[c.switch];
        let face = Vec3::from(s.face).normalize();
        let up = face.cross(Vec3::X);
        let pushed = tip - c.from;
        let on = world.look(c.switch).position > 0.5;
        let act = match s.kind {
            Kind::Key | Kind::Button => {
                let step = tip - last;
                (-step.dot(face) > 0.5 * step.length() && step.length() > 1e-4).then_some(Act::Press(c.switch))
            }
            // The cover comes up however it is touched.
            Kind::Guarded if !world.guards[c.switch] => (pushed.length() > THROW).then_some(Act::Press(c.switch)),
            Kind::Toggle | Kind::Guarded => {
                let along = pushed.dot(up);
                let thrown = if on { along < -THROW } else { along > THROW };
                (thrown || -pushed.dot(face) > THROW * 1.3 && along.abs() < THROW).then_some(Act::Press(c.switch))
            }
            Kind::Lever => {
                let along = pushed.dot(up);
                (along.abs() > GATE * 0.6).then_some(if along > 0.0 { Act::Press(c.switch) } else { Act::Back(c.switch) })
            }
            Kind::Grip => None,
        };
        if act.is_some() { c.done = true; }
        act
    }
}

/// What a closed hand holds besides the flight controls.
#[derive(Clone, Copy, Debug)]
pub enum Grab {
    /// A power lever, and where the hand was at its last gate.
    Lever { switch: usize, from: Vec3 },
    /// The checklist, as the hand was when it closed on it.
    Paper { from: Affine3A },
    /// Nothing more until the hand opens: it threw a switch.
    Spent,
}

impl Grab {
    /// What a hand closing at `palm`, its fingertip at `tip`, gets hold of.
    pub fn take(world: &World, seat: Seat, palm: Affine3A, tip: Option<Vec3>) -> Option<(Self, Option<Act>)> {
        let at = Vec3::from(palm.translation);
        let switches = &world.cockpit.switches;
        let lever = (0..switches.len()).filter(|&i| switches[i].kind == Kind::Lever && switches[i].seat == seat)
            .map(|i| (lever(world, i).distance(at), i)).filter(|(d, _)| *d < REACHES[usize::from(!world.on_ground)]).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, switch)) = lever { return Some((Grab::Lever { switch, from: at }, None)); }
        if let Some(i) = tip.and_then(|t| near(world, seat, t, 0.012)).filter(|&i| matches!(switches[i].kind, Kind::Toggle | Kind::Guarded)) {
            return Some((Grab::Spent, Some(Act::Press(i))));
        }
        // Flying, a closing hand is after the stick, which is close by.
        if world.flying == Some(seat) { return None; }
        let sheet = sheet(world, seat)?;
        (sheet.distance(at) < 0.12 || tip.is_some_and(|t| sheet.distance(t) < 0.10)).then_some((Grab::Paper { from: palm }, None))
    }

    /// The hand is at `palm` now.
    pub fn step(&mut self, world: &World, palm: Vec3) -> Option<Act> {
        let Grab::Lever { switch, from } = self else { return None };
        // The quadrants lie on the consoles: forward is more.
        let moved = from.z - palm.z;
        let e = usize::from(world.cockpit.switches[*switch].id == "lever2");
        let gate = if moved < 0.0 && !world.on_ground && world.systems.levers[e] == Lever::Idle { GATE * FIRM } else { GATE };
        if moved.abs() < gate { return None; }
        // At the end of its slot the lever stops and the hand goes on: back
        // again it answers at once, not after all that way.
        let stop = world.systems.levers[e] == if moved > 0.0 { Lever::Fly } else { Lever::Off };
        if stop { from.z = palm.z; return None; }
        from.z -= gate * moved.signum();
        Some(if moved > 0.0 { Act::Press(*switch) } else { Act::Back(*switch) })
    }
}

/// The middle of the seat's paper checklist on its board.
fn sheet(world: &World, seat: Seat) -> Option<Vec3> {
    world.cockpit.panels.iter().find(|p| p.seat == seat && p.style == "notes").map(|p| art::sheet(p).0.translation.into())
}

/// A closed hand (`rig` draws it round an upright handle) at power lever `i`.
pub fn round_lever(world: &World, i: usize) -> Affine3A { kit::face(lever(world, i), Vec3::from(world.cockpit.switches[i].face)) }

#[cfg(test)]
mod tests {
    use super::*;
    use rotorwash::SeatInput;

    struct Flat;
    impl rotorwash::flight::Ground for Flat { fn height(&self, _: f32, _: f32) -> f32 { 0.0 } }

    fn world() -> World { World::new(rotorwash::cockpit::Cockpit::default(), World::on_flat(0.0).plan) }
    /// The switch, the way out of its panel and the way up it.
    fn frame(w: &World, id: &str) -> (usize, Vec3, Vec3, Vec3) {
        let i = w.cockpit.find(Seat::Pilot, id).unwrap();
        let s = &w.cockpit.switches[i];
        let face = Vec3::from(s.face).normalize();
        (i, s.at.into(), face, face.cross(Vec3::X))
    }
    /// Move a finger from `a` to `b` in 20 ticks, working what it works. It
    /// gets to `a` from high over the cockpit.
    fn stroke(w: &mut World, f: &mut Finger, a: Vec3, b: Vec3) -> Vec<Act> {
        let mut acts = Vec::new();
        if a.distance(f.last.unwrap_or(a)) > 0.02 { f.last = Some(a); f.contact = None; }
        for k in 0..=20 {
            let Some(act) = f.step(w, Seat::Pilot, Some(a.lerp(b, k as f32 / 20.0))) else { continue };
            let mut input = SeatInput::default();
            match act { Act::Press(i) => input.press = Some(i), Act::Back(i) => input.back = Some(i) }
            w.tick([input, SeatInput::default()], &Flat);
            acts.push(act);
        }
        acts
    }

    #[test]
    fn every_key_goes_in_once_when_pushed_and_not_when_pulled_away_from() {
        let mut w = world();
        for (i, s) in w.cockpit.switches.clone().iter().enumerate().filter(|(_, s)| s.seat == Seat::Pilot && matches!(s.kind, Kind::Key | Kind::Button)) {
            let (at, out) = (Vec3::from(s.at), Vec3::from(s.face).normalize());
            let mut f = Finger::default();
            assert_eq!(stroke(&mut w, &mut f, at + out * 0.08, at - out * 0.01), [Act::Press(i)], "{}", s.id);
            assert_eq!(stroke(&mut w, &mut f, at - out * 0.01, at + out * 0.08), [], "{} on the way out", s.id);
            assert_eq!(stroke(&mut w, &mut f, at + out * 0.08, at), [Act::Press(i)], "{} again", s.id);
        }
    }

    #[test]
    fn a_switch_goes_the_way_it_is_pushed_and_a_hand_brushing_past_leaves_it() {
        let mut w = world();
        let (i, at, out, up) = frame(&w, "battery");
        let bat = at + out * 0.022;
        let mut f = Finger::default();
        assert_eq!(stroke(&mut w, &mut f, bat - up * 0.05, bat + up * 0.05), [Act::Press(i)]);
        assert!(w.systems.battery);
        assert_eq!(stroke(&mut w, &mut f, bat - up * 0.05, bat + up * 0.05), [], "it is on already");
        assert_eq!(stroke(&mut w, &mut f, bat + up * 0.05, bat - up * 0.05), [Act::Press(i)]);
        assert!(!w.systems.battery);
        // Along the row, a little above the panel.
        assert_eq!(stroke(&mut w, &mut Finger::default(), bat - Vec3::X * 0.1, bat + Vec3::X * 0.25), []);
        assert!(!w.systems.battery && !w.systems.gens[0]);
    }

    #[test]
    fn the_cover_comes_up_first() {
        let mut w = world();
        let (i, at, out, up) = frame(&w, "apu");
        let bat = at + out * 0.022;
        let mut f = Finger::default();
        for on in [false, true] {
            assert_eq!(stroke(&mut w, &mut f, bat - up * 0.05, bat + up * 0.05), [Act::Press(i)]);
            assert_eq!((w.guards[i], w.systems.apu_switch), (true, on));
        }
    }

    fn up(l: Lever) -> Lever { if l == Lever::Off { Lever::Idle } else { Lever::Fly } }
    fn down(l: Lever) -> Lever { if l == Lever::Fly { Lever::Idle } else { Lever::Off } }

    #[test]
    fn a_closed_hand_moves_a_power_lever_both_ways_also_in_flight() {
        for aloft in [false, true] {
            let mut w = world();
            let i = w.cockpit.find(Seat::Pilot, "lever1").unwrap();
            if aloft { (w.on_ground, w.flying) = (false, Some(Seat::Pilot)); }
            let palm = Affine3A::from_translation(lever(&w, i) + Vec3::new(-0.02, 0.01, 0.02));
            let (mut grab, act) = Grab::take(&w, Seat::Pilot, palm, None).unwrap();
            assert!(matches!(grab, Grab::Lever { switch, .. } if switch == i) && act.is_none());
            let mut hand = Vec3::from(palm.translation);
            let mut pull = |w: &mut World, z: f32| { hand.z += z; let act = grab.step(w, hand); match act { Some(Act::Press(_)) => w.systems.levers[0] = up(w.systems.levers[0]), Some(Act::Back(_)) => w.systems.levers[0] = down(w.systems.levers[0]), None => {} } act.is_some() };
            assert!(!pull(&mut w, -0.01));
            assert!(pull(&mut w, -0.025) && w.systems.levers[0] == Lever::Idle);
            assert!(pull(&mut w, -0.030) && w.systems.levers[0] == Lever::Fly);
            // It is at its end: the hand slides on, and back it answers at once.
            assert!(!pull(&mut w, -0.08) && !pull(&mut w, -0.02));
            assert!(pull(&mut w, 0.032 + 0.02) && w.systems.levers[0] == Lever::Idle);
            // Off is a firm pull in the air.
            assert_eq!(pull(&mut w, 0.032), !aloft);
            assert!(!aloft || pull(&mut w, 0.05));
            assert_eq!(w.systems.levers[0], Lever::Off);
        }
        // Not a hand beside it that closes for the lever for flying.
        let mut w = world();
        (w.on_ground, w.flying) = (false, Some(Seat::Pilot));
        let i = w.cockpit.find(Seat::Pilot, "lever1").unwrap();
        assert!(Grab::take(&w, Seat::Pilot, Affine3A::from_translation(lever(&w, i) + Vec3::Y * 0.08), None).is_none());
        let bat = w.cockpit.find(Seat::Pilot, "battery").unwrap();
        assert_eq!(near(&w, Seat::Pilot, w.cockpit.switches[bat].at.into(), 0.05), None);
    }

    #[test]
    fn the_checklist_comes_off_its_board() {
        let mut w = world();
        let at = sheet(&w, Seat::Pilot).unwrap();
        let palm = Affine3A::from_translation(at + Vec3::Y * 0.03);
        assert!(matches!(Grab::take(&w, Seat::Pilot, palm, None), Some((Grab::Paper { .. }, None))));
        w.flying = Some(Seat::Pilot);
        assert!(Grab::take(&w, Seat::Pilot, palm, None).is_none());
    }
}
