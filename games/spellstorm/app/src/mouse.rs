//! Keyboard and mouse (Joep, 8 December 2026): the mouse aims at the floor
//! under it (a reticle there, the system pointer hidden), LMB shoots the
//! staff's bolts (the right stick pushed), RMB casts (RT), F swings (RB), Space rolls, Q plants a trap, 1-4 load an element
//! (Shift: the second one, as LB), and holding the middle button then
//! flicking loads one the pad's way round: up lightning (Y), down poison
//! (A), left water (X), right fire (B). The mouse takes the aim only once
//! it moves; a stick pushed takes it back.
use app::{Buttons, Controls, Device, KeyCode, Pointer};
use glam::{Mat4, Vec2, Vec3, Vec4};
use render::Camera;
use spellstorm::wizard::Pad;

/// F: the sword (RB).
const SWORD: u32 = Buttons::RIGHT_SHOULDER;

/// The keys while playing.
pub const PLAY: &[(KeyCode, u32)] = &[
    (KeyCode::Space, Buttons::LEFT_TRIGGER),
    (KeyCode::KeyQ, Buttons::LEFT_STICK),
    (KeyCode::Digit1, Buttons::SOUTH),
    (KeyCode::Digit2, Buttons::EAST),
    (KeyCode::Digit3, Buttons::WEST),
    (KeyCode::Digit4, Buttons::NORTH),
    (KeyCode::ShiftLeft, Buttons::LEFT_SHOULDER),
    (KeyCode::ShiftRight, Buttons::LEFT_SHOULDER),
    (KeyCode::KeyE, Buttons::RIGHT_STICK),
    (KeyCode::KeyF, SWORD),
    (KeyCode::KeyR, Buttons::UP),
    (KeyCode::KeyZ, Buttons::LEFT),
    (KeyCode::KeyC, Buttons::RIGHT),
    (KeyCode::ArrowUp, Buttons::UP),
    (KeyCode::ArrowDown, Buttons::DOWN),
    (KeyCode::ArrowLeft, Buttons::LEFT),
    (KeyCode::ArrowRight, Buttons::RIGHT),
    (KeyCode::Enter, Buttons::START),
    (KeyCode::Tab, Buttons::SELECT),
];

/// The keys while a menu is open: Space and Enter choose, Backspace goes back.
pub const MENU: &[(KeyCode, u32)] = &[
    (KeyCode::Space, Buttons::SOUTH),
    (KeyCode::Enter, Buttons::SOUTH),
    (KeyCode::Backspace, Buttons::EAST),
    (KeyCode::ArrowUp, Buttons::UP),
    (KeyCode::ArrowDown, Buttons::DOWN),
    (KeyCode::ArrowLeft, Buttons::LEFT),
    (KeyCode::ArrowRight, Buttons::RIGHT),
    (KeyCode::Tab, Buttons::SELECT),
];

/// The keyboard's line on the controls page: key, what it does.
pub const CONTROLS: [(&str, &str); 13] = [
    ("WASD", "Walk"),
    ("Mouse", "Aim"),
    ("1 2 3 4", "Load an element"),
    ("Middle + flick", "Load the element that way"),
    ("Shift", "Hold: each key's second element (once open)"),
    ("LMB", "Hold: shoot bolts from the staff"),
    ("RMB", "Cast ahead: winds up, hold to aim"),
    ("F", "Sword swing; hold and let go: burst"),
    ("Space", "Dodge roll"),
    ("Q", "Plant a trap at your feet"),
    ("E", "Enchant; hold: shake the staff empty"),
    ("R / Z / C", "Last spell, saved spells"),
    ("Esc", "This menu"),
];

/// Pixels the middle button's flick must travel to pick.
const FLICK: f32 = 18.0;

#[derive(Default)]
pub struct Mouse {
    /// The cursor in physical pixels, and the canvas size.
    pub at: Option<Vec2>,
    pub size: [u32; 2],
    /// The mouse aims (it moved since a stick last did).
    pub active: bool,
    left: bool,
    right: bool,
    middle: bool,
    /// Where the middle button went down (the flick starts there).
    pub flick: Option<Vec2>,
    /// A flick picked this face button: pressed for one tick.
    load: Option<u32>,
    /// The aim while the flick is made (it holds still meanwhile).
    held_aim: Option<Vec2>,
    /// Where the reticle sits on the floor, for drawing.
    pub target: Option<Vec3>,
    /// The keyboard or mouse was used here (the menu shows the keys).
    pub used: bool,
    /// The wizard the keyboard drives.
    pub who: Option<spellstorm::world::Id>,
}

impl Mouse {
    pub fn pointer(&mut self, p: Pointer, size: [u32; 2]) {
        self.size = size;
        if p.moved && p.position.is_some() { self.active = true; self.used = true; }
        self.at = p.position.map(|q| Vec2::new(q[0], q[1]));
        self.left = p.held;
        self.right = p.right_held;
        let was = self.middle;
        self.middle = p.middle_held;
        match (was, self.middle) {
            (false, true) => self.flick = self.at,
            (true, false) => {
                if let (Some(from), Some(to)) = (self.flick.take(), self.at) {
                    let d = to - from;
                    if d.length() >= FLICK {
                        // The pad's face buttons round the cross: Y up, A down.
                        self.load = Some(if d.x.abs() > d.y.abs() { if d.x > 0.0 { Pad::B } else { Pad::X } } else if d.y < 0.0 { Pad::Y } else { Pad::A });
                    }
                }
                self.held_aim = None;
            }
            _ => {}
        }
    }

    /// The controls slot the keyboard drives: the host's seat for it, else
    /// the first (a keyboard comes first when nobody says).
    pub fn slot(players: usize) -> Option<usize> {
        if let Some(k) = (0..players).find(|&i| app::seat_device(i) == Some(Device::Keyboard)) { return Some(k); }
        (players > 0 && (0..players).all(|i| app::seat_device(i).is_none())).then_some(0)
    }

    /// `pad` (from the keyboard's controls `c`) with the mouse in it: aim at
    /// the floor point under the cursor from the wizard at `from`, its
    /// buttons, F's bolts and a flick's element.
    pub fn apply(&mut self, mut pad: Pad, c: &Controls, from: Vec3, cam: &Camera) -> Pad {
        if pad.aim.length() > 0.3 { self.active = false; }
        if self.left || self.right { self.used = true; }
        pad.fire |= self.left;
        if self.right { pad.set(Pad::RT, true); }
        if let Some(b) = self.load.take() { pad.set(b, true); }
        self.target = None;
        if !self.active { return pad; }
        let Some(at) = self.at else { return pad };
        let Some(hit) = floor_at(cam, self.size, at, from.y) else { return pad };
        self.target = Some(hit);
        let d = Vec2::new(hit.x - from.x, hit.z - from.z);
        let aim = if self.flick.is_some() { *self.held_aim.get_or_insert(d) } else { d };
        if aim.length() > 0.05 {
            // The wizard turns to any aim past 0.3, and fires past 0.5: the
            // aim is what crosses the network (NetPad::pad), so the mouse
            // aims at 0.4 and only a held LMB makes it a whole stick (Joep:
            // the staff fired all the time, LMB or not).
            pad.aim = aim.normalize() * if pad.fire { 1.0 } else { 0.4 };
        }
        pad
    }
}

fn view_proj(cam: &Camera, size: [u32; 2]) -> Mat4 {
    let aspect = size[0] as f32 / size[1].max(1) as f32;
    Mat4::perspective_rh(cam.fov_y, aspect, cam.near, 1000.0) * Mat4::look_at_rh(cam.pos, cam.target, Vec3::Y)
}

/// Where the ray under pixel `at` meets the plane at height `y`.
pub fn floor_at(cam: &Camera, size: [u32; 2], at: Vec2, y: f32) -> Option<Vec3> {
    let inv = view_proj(cam, size).inverse();
    let ndc = Vec2::new(at.x / size[0].max(1) as f32 * 2.0 - 1.0, 1.0 - at.y / size[1].max(1) as f32 * 2.0);
    let p = |z: f32| { let v = inv * Vec4::new(ndc.x, ndc.y, z, 1.0); v.truncate() / v.w };
    let (a, b) = (p(0.0), p(1.0));
    let d = b - a;
    if d.y.abs() < 1e-5 { return None; }
    let t = (y - a.y) / d.y;
    (t > 0.0).then(|| a + d * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> Camera { Camera { pos: Vec3::new(0.0, 20.0, 12.0), target: Vec3::ZERO, fov_y: 42f32.to_radians(), near: 0.1 } }

    #[test]
    fn the_middle_of_the_screen_is_where_the_camera_looks() {
        let hit = floor_at(&cam(), [1920, 1080], Vec2::new(960.0, 540.0), 0.0).unwrap();
        assert!(hit.length() < 0.01, "{hit}");
    }

    #[test]
    fn the_mouse_right_of_the_wizard_aims_right() {
        let mut m = Mouse::default();
        m.pointer(Pointer { position: Some([1500.0, 540.0]), moved: true, ..Default::default() }, [1920, 1080]);
        let p = m.apply(Pad::default(), &Controls::default(), Vec3::ZERO, &cam());
        let dir = p.aim.normalize();
        assert!(dir.x > 0.99 && dir.y.abs() < 0.05, "{}", p.aim);
        assert!(!p.fire, "bolts only while LMB is held");
        // What the wizard reads is what crossed the network: no LMB, no fire.
        let sent = spellstorm::net::NetPad::from_pad(&p).pad();
        assert!(!sent.fire && sent.aim.length() > 0.3, "turns, does not shoot: {}", sent.aim);
        m.left = true;
        let p = m.apply(Pad::default(), &Controls::default(), Vec3::ZERO, &cam());
        assert!(spellstorm::net::NetPad::from_pad(&p).pad().fire, "LMB held fires");
    }

    #[test]
    fn a_flick_up_loads_the_y_element_and_holds_the_aim() {
        let mut m = Mouse::default();
        let at = |x: f32, y: f32, middle: bool| Pointer { position: Some([x, y]), moved: true, middle_held: middle, ..Default::default() };
        m.pointer(at(1500.0, 540.0, false), [1920, 1080]);
        m.pointer(at(1500.0, 540.0, true), [1920, 1080]);
        m.pointer(at(1500.0, 480.0, true), [1920, 1080]);
        let p = m.apply(Pad::default(), &Controls::default(), Vec3::ZERO, &cam());
        assert!(p.aim.normalize().x > 0.99, "the aim holds while flicking: {}", p.aim);
        m.pointer(at(1500.0, 480.0, false), [1920, 1080]);
        let p = m.apply(Pad::default(), &Controls::default(), Vec3::ZERO, &cam());
        assert!(p.down(Pad::Y) && !p.down(Pad::A));
        let p = m.apply(Pad::default(), &Controls::default(), Vec3::ZERO, &cam());
        assert!(!p.down(Pad::Y), "one tick only");
    }

    #[test]
    fn a_pushed_stick_takes_the_aim_back() {
        let mut m = Mouse::default();
        m.pointer(Pointer { position: Some([1500.0, 540.0]), moved: true, ..Default::default() }, [1920, 1080]);
        let stick = Pad { aim: Vec2::new(0.0, 1.0), ..Default::default() };
        let p = m.apply(stick, &Controls::default(), Vec3::ZERO, &cam());
        assert_eq!(p.aim, Vec2::new(0.0, 1.0));
        assert!(!m.active && m.target.is_none());
    }
}
