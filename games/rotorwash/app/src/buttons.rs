//! The controller in a headset player's hand, looked at up close: what each
//! of its buttons does now, as labels beside them. The shapes are the Quest 2
//! Touch controllers in `assets/controllers`, made in the frame of the grip.
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::hud::{FontFace, HudDrawList, TextAlign, TextRun};
use app::Buttons;
use rotorwash::cockpit::Seat;
use rotorwash::{hydra::Weapon, World};

/// A hand this near to the eyes (metres) and this near to the middle of the
/// view (cosine) is looked at; and when it no longer is.
const NEAR: [f32; 2] = [0.36, 0.46];
const AHEAD: [f32; 2] = [0.93, 0.85];
/// For so many seconds before the labels come, so that a passing hand shows none.
const LOOK: f32 = 0.25;

/// Part of a controller; `Click` is the stick pressed down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part { Stick, Click, Trigger, Grip, Lower, Upper, Menu }

impl Part {
    /// Where it is on hand `side`'s controller (0 left), in the grip's frame.
    fn at(self, side: usize) -> Vec3 {
        let p = match self {
            Part::Stick | Part::Click => Vec3::new(0.0097, 0.003, -0.034),
            Part::Lower => Vec3::new(-0.0044, 0.0075, -0.0153),
            Part::Upper => Vec3::new(-0.0121, -0.0019, -0.0251),
            Part::Trigger => Vec3::new(-0.003, -0.029, -0.024),
            Part::Grip => Vec3::new(-0.003, -0.006, 0.013),
            Part::Menu => Vec3::new(0.0055, 0.0125, -0.0085),
        };
        if side == 0 { Vec3::new(-p.x, p.y, p.z) } else { p }
    }
    /// The bit it sets in the controls.
    pub fn button(self, side: usize) -> Option<u32> {
        Some(match (self, side) {
            (Part::Stick, _) => return None,
            (Part::Click, 0) => Buttons::LEFT_STICK,
            (Part::Click, _) => Buttons::RIGHT_STICK,
            (Part::Trigger, 0) => Buttons::LEFT_TRIGGER,
            (Part::Trigger, _) => Buttons::RIGHT_TRIGGER,
            (Part::Grip, 0) => Buttons::LEFT_SHOULDER,
            (Part::Grip, _) => Buttons::RIGHT_SHOULDER,
            (Part::Lower, 0) => Buttons::WEST,
            // Y answers as A does (`warp_xr`'s bindings).
            (Part::Lower, _) | (Part::Upper, 0) => Buttons::SOUTH,
            (Part::Upper, _) => Buttons::EAST,
            (Part::Menu, _) => Buttons::START,
        })
    }
    fn name(self, side: usize) -> &'static str {
        match (self, side) {
            (Part::Stick, _) => "STICK", (Part::Click, _) => "PRESS STICK", (Part::Trigger, _) => "TRIGGER", (Part::Grip, _) => "GRIP",
            (Part::Lower, 0) => "X", (Part::Lower, _) => "A", (Part::Upper, 0) => "Y", (Part::Upper, _) => "B", (Part::Menu, _) => "MENU",
        }
    }
}

/// What the parts of hand `side`'s controller do now for who sits in `seat`;
/// a part that does nothing is not in it. `VrGame::input` is what does it.
pub fn does(world: &World, seat: Seat, side: usize) -> Vec<(Part, &'static str)> {
    let flying = world.flying == Some(seat);
    let gunning = seat == Seat::Gunner && !flying && world.systems.ac();
    let has = |id: &str| world.cockpit.find(seat, id).is_some();
    let act = if gunning { Some(if world.locked().is_some() { "Let go of the lock" } else { "Lock the laser" }) }
        else if seat == Seat::Pilot && !flying { Some("Take the controls") } else { None };
    let mut out = Vec::new();
    let mut add = |part: Part, what: Option<&'static str>| if let Some(w) = what { out.push((part, w)); };
    if side == 0 {
        add(Part::Stick, if flying { Some("Power and turn") } else if gunning { Some("Zoom") } else { None });
        add(Part::Click, Some("Change seat"));
        add(Part::Grip, Some(if flying { "Hold the power lever" } else { "Take hold" }));
        add(Part::Lower, if seat == Seat::Pilot { Some("See through the hull").filter(|_| world.systems.ac()) }
            else if has("sight") { Some("Camera full screen") } else { None });
        // The laser is under the right thumb alone.
        add(Part::Upper, if gunning || flying && seat == Seat::Pilot { Some("Tag for Hellfires").filter(|_| world.systems.ac()) } else { act });
        add(Part::Menu, Some("Menu"));
    } else {
        add(Part::Stick, if flying { Some("Tilt the helicopter") } else if gunning { Some("Aim") } else { None });
        add(Part::Trigger, Some(if gunning { "Fire, with grip held" } else if flying && seat == Seat::Pilot { "Fire, with grip held" } else { "Work a switch" }));
        add(Part::Grip, Some(if gunning { "Arm the gun" } else if flying { "Hold the stick" } else { "Take hold" }));
        add(Part::Lower, if flying && seat == Seat::Pilot { Some(if world.weapon == Weapon::Hellfire { "Change to rockets" } else { "Change to Hellfires" }) } else { act });
        add(Part::Upper, if (flying || gunning) && has("vision") { Some("Day or night view") } else { None });
    }
    out
}

/// Whether a hand is being looked at up close.
#[derive(Clone, Copy, Debug, Default)]
pub struct Look { since: f32, pub on: bool }

impl Look {
    /// `hand` as the eyes at `eye` looking along `gaze` have it; none if it is busy.
    pub fn step(&mut self, hand: Option<Vec3>, eye: Vec3, gaze: Vec3, dt: f32) {
        let k = usize::from(self.on);
        let seen = hand.is_some_and(|h| { let d = h - eye; d.length() < NEAR[k] && d.normalize_or_zero().dot(gaze) > AHEAD[k] });
        self.since = if seen { self.since + dt } else { 0.0 };
        self.on = seen && (self.on || self.since > LOOK);
    }
    /// Its buttons only show what they do while it is: none of them does it.
    /// The menu's does, and the sticks go on flying.
    pub fn quiet(&self, side: usize) -> u32 {
        if !self.on { return 0; }
        [Part::Click, Part::Trigger, Part::Grip, Part::Lower, Part::Upper].into_iter().filter_map(|p| p.button(side)).fold(0, |a, b| a | b)
    }
}

/// The labels of hand `side`'s controller, which is at `grip` in the world, as
/// the eye behind `project` sees them: they hang as far away as it does,
/// upright to a head turned as `head`. X, Y, A and B lie on the inside of the
/// controller and have their labels there, the rest on the outside of the hand, so
/// that no line crosses another button. What is pressed in `held` lights up.
#[allow(clippy::too_many_arguments)]
pub fn labels(list: &mut HudDrawList, world: &World, seat: Seat, side: usize, grip: Affine3A, head: Quat, held: Buttons, stick: [f32; 2], only: Option<&[Part]>, project: impl Fn(Vec3) -> Option<[f32; 2]>, clip: [f32; 4]) {
    let (right, up) = (head * Vec3::X, head * Vec3::Y);
    let middle = grip.transform_point3(Vec3::new(0.0, -0.004, -0.025));
    let (Some(a), Some(b)) = (project(middle - up * 0.05), project(middle + up * 0.05)) else { return };
    // Pixels to a metre there.
    let k = Vec2::from(a).distance(b.into()) / 0.1;
    // Each part always in the same row of its column: a hand never stays still,
    // and labels that swap places can't be read.
    let mut parts = does(world, seat, side);
    if let Some(only) = only { parts.retain(|p| only.contains(&p.0)); }
    parts.sort_by_key(|p| [Part::Stick, Part::Click, Part::Upper, Part::Lower, Part::Menu, Part::Trigger, Part::Grip].iter().position(|q| *q == p.0));
    let inside = |p: Part| matches!(p, Part::Upper | Part::Lower);
    let rows = [false, true].map(|inner| parts.iter().filter(|p| inside(p.0) == inner).count());
    let mut row = [0; 2];
    for (i, (part, what)) in parts.iter().enumerate() {
        let inner = inside(*part);
        let column = if inner { 1 - side } else { side };
        let away = column as f32 * 2.0 - 1.0;
        let n = row[inner as usize];
        row[inner as usize] += 1;
        let y = (rows[inner as usize] as f32 - 1.0) * 0.5 - n as f32 + if inner { 0.6 } else { 0.0 };
        let (Some(from), Some(to)) = (project(grip.transform_point3(part.at(side))), project(middle + right * away * if inner { 0.045 } else { 0.072 } + up * y * 0.0255)) else { continue };
        let on = only.is_some() || part.button(side).is_some_and(|b| held.has(b)) || *part == Part::Stick && stick != [0.0; 2];
        let colour = if on { [1.0, 0.80, 0.25, 1.0] } else { [0.90, 0.94, 0.92, 0.95] };
        // A ring round the button itself, the line up to its edge, and the
        // letter that is on it.
        let r = if *part == Part::Stick || *part == Part::Click { 0.0088 } else { 0.0056 } * k;
        let edge = Vec2::from(from) + (Vec2::from(to) - Vec2::from(from)).normalize_or(Vec2::X) * r;
        list.line(edge.into(), to, 0.0008 * k, [colour[0], colour[1], colour[2], 0.75], clip);
        list.ring(from, r, if on { 0.0016 } else { 0.0009 } * k, colour, clip);
        if inner {
            let size = 0.0076 * k;
            list.text.push(TextRun { id: 0x4b45_5980 + (side * 16 + i) as u64, text: part.name(side).into(), position: [from[0] - r, from[1] - size * 0.62], bounds: clip, font_size: size,
                color: colour.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 2.0 * r });
        }
        let size = 0.0072 * k;
        let wide = render::hud::measure(what, FontFace::Body, size)[0].max(render::hud::measure(part.name(side), FontFace::Body, size * 0.92)[0]) + 0.008 * k;
        let (x, high) = (if column == 0 { to[0] - wide } else { to[0] }, 0.0228 * k);
        list.rect([x, to[1] - high * 0.5, wide, high], if on { [0.20, 0.13, 0.02, 0.92] } else { [0.02, 0.03, 0.035, 0.86] }, clip);
        list.rect([if column == 0 { to[0] - 0.001 * k } else { to[0] }, to[1] - high * 0.5, 0.001 * k, high], colour, clip);
        let id = 0x4b45_5900 + (side * 16 + i) as u64 * 2;
        for (n, (text, size, y, c)) in [(part.name(side), size * 0.92, -0.0104, [1.0, 0.80, 0.25, 1.0]), (*what, size, -0.0018, colour)].into_iter().enumerate() {
            list.text.push(TextRun { id: id + n as u64, text: text.into(), position: [x + 0.004 * k, to[1] + y * k], bounds: clip, font_size: size, color: c.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Left, width: wide * 1.5 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_held_up_shows_its_buttons_and_a_passing_one_does_not() {
        let mut look = Look::default();
        let hand = |z: f32| Some(Vec3::new(0.02, -0.05, z));
        let mut go = |hand, times: usize| { for _ in 0..times { look.step(hand, Vec3::ZERO, Vec3::NEG_Z, 0.02); } (look.on, look.quiet(1)) };
        assert!(!go(hand(-0.3), 5).0 && !go(hand(-0.6), 1).0 && !go(hand(-0.3), 5).0, "passing");
        let (on, quiet) = go(hand(-0.3), 20);
        assert!(on && Buttons(quiet).has(Buttons::RIGHT_TRIGGER) && !Buttons(quiet).has(Buttons::START));
        assert!(go(hand(-0.42), 1).0, "a little further away it stays");
        assert_eq!(go(None, 1), (false, 0));
    }

    #[test]
    fn labels_say_what_the_seat_can_do() {
        let mut w = World::on_flat(0.0).hot();
        let says = |w: &World, seat, side, part| does(w, seat, side).into_iter().find(|p| p.0 == part).map(|p| p.1);
        w.flying = Some(Seat::Pilot);
        assert_eq!(says(&w, Seat::Pilot, 0, Part::Stick), Some("Power and turn"));
        assert_eq!(says(&w, Seat::Gunner, 0, Part::Stick), Some("Zoom"));
        assert_eq!(says(&w, Seat::Gunner, 1, Part::Lower), Some("Lock the laser"));
        assert_eq!(says(&w, Seat::Pilot, 1, Part::Lower), Some("Change to rockets"));
        assert_eq!(says(&w, Seat::Pilot, 0, Part::Upper), Some("Tag for Hellfires"));
        w.flying = None;
        assert_eq!(says(&w, Seat::Pilot, 1, Part::Lower), Some("Take the controls"));
    }
}
