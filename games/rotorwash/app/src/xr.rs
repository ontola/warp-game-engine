//! Chopper Duo in a headset on a PC (`rotorwash --vr`): OpenXR through
//! whatever runtime the PC has (Virtual Desktop, Quest Link, SteamVR).
//!
//! The room rides in the seat: the head looks round the cockpit, fingers push
//! its switches and closed hands hold things ([`crate::hands`]), the right
//! controller points at what is out of reach (trigger presses, B moves back), the left
//! stick is power (up/down) and turning (left/right) and the right stick
//! tilts the aircraft once you have the controls. The computer crew takes the seat
//! you leave (left stick press swaps). Through the TADS the gunner sees only
//! the camera's picture, steered with the head and the right stick; the display
//! between the handgrips shows it too when they look round the cockpit (X).
//!
//! Nothing to read is locked to the head: flight data and messages stand in the
//! windscreen like a head-up display, and the menu hangs still in the room.
//!
//! The scene uses the full renderer: both eyes side by side, copied into the
//! runtime's images ([`warp_xr::Present::Copy`]).
use super::*;
use crate::wake::{Cue, Wake};
use crate::buttons::{self, Look};
use crate::hands::{self, Act, Finger, Grab};
use warp_xr::{Eye, PlaySpace, Pose, Quad, Tracking, HUD_SIZE};

/// Half the size of the camera's picture before the gunner, as tangents
/// (90 by 77 degrees: nearly all a Quest 2 shows). At the widest zoom that is
/// also what the camera sees, so the picture stands still in the world when
/// the head turns.
const WINDOW: [f32; 2] = [1.00, 0.80];
/// Up to this zoom the picture that fills the eyes shrinks to the window.
const FRAMED: f32 = 0.45;
/// Where the windscreen's data hangs: a little above straight ahead, clear of
/// the coaming, and far away so that its marks lie on what they mark.
const GLASS_UP: f32 = 0.10;
const GLASS_FAR: f32 = 60.0;
const GLASS_AHEAD: Vec3 = Vec3::new(0.0, GLASS_UP, -1.0);
/// Looking further aside than this (cosine: 58 degrees) nothing of the flight
/// data is in view, and the quad brings the messages along instead; back
/// within the second (54) it hangs in the windscreen again.
const GLASS_LEFT: [f32; 2] = [0.53, 0.59];
/// This close to a switch (metres) the right trigger works it.
const NEAR: f32 = 0.015;
/// A finger this near to a display points at it; nearer than the first of these
/// it touches it, and past the second it may do so again, metres.
const GLASS_NEAR: f32 = 0.05;
const POKED: [f32; 2] = [0.004, 0.014];
/// Pointing at a switch for this many seconds also shows how it works.
const TIP_AFTER: f32 = 0.7;
/// How hard the controller shakes when a finger meets a switch and when the
/// switch goes over.
const TOUCH: f32 = 0.18;
const CLICK: f32 = 0.75;
/// As far as the hand moves the aim off the head's, so that it stays in view.
const LEAN: Vec2 = Vec2::new(0.5, 0.35);
/// The nose camera's display is live while they look within this of it
/// (cosine: 40 degrees, near the edge of a Quest 2's view). The camera costs
/// 1.3 ms of graphics time in flight on an RTX 5070 Ti, at any size.
const FEED_REACH: f32 = 0.77;
/// This near to the middle of the display (radians) the gunner looks at it,
/// and this far off no longer.
const SCREEN_AT: f32 = 0.30;
const SCREEN_LEFT: f32 = 0.38;
/// The flight data's and the sight's quad is this much larger to the eye than
/// the menu's: it reaches 27 degrees up and down, so that places above the
/// compass fit on it.
const SPAN: f32 = 1.5;
/// From a controller's grip to the hand round it: an OpenXR grip is a tube
/// along Z, a fist's is upright.
fn fist() -> Affine3A { Affine3A::from_rotation_x(-std::f32::consts::FRAC_PI_2) }
/// HUD pixels to the tangent on such a quad.
const PER_TANGENT: f32 = HUD_SIZE[1] as f32 * warp_xr::HUD_DISTANCE / (warp_xr::HUD_METRES[1] * SPAN);
/// Where the gunner's symbols and the zoomed picture hang: as good as
/// infinitely far, as the world in it is.
const SIGHT_FAR: f32 = 60.0;
/// How much faster the stick turns the camera on the small display in the cockpit.
const SCREEN_SLEW: f32 = 1.7;
/// Room round the gunner's numbers on their quad, pixels: they stand 35 degrees
/// to each side, still sharp in the headset's lenses.
const SIGHT_RECT: (u32, u32, u32, u32) = (140, 40, HUD_SIZE[0] - 280, HUD_SIZE[1] - 80);
/// Metres between the gunner's two cameras high up. Eyes 64 mm apart see no
/// depth at gun range; wider apart the valley has it. It looks as much
/// smaller as they are further apart.
const BASELINE: f32 = 0.5;
const EYES: f32 = 0.064;

/// A quad as [`Quad::seen_from`] hangs it, [`SPAN`] times as large.
fn wide(mut quad: Quad) -> Quad { quad.metres = quad.metres.map(|m| m * SPAN); quad }

/// How far apart the gunner's cameras stand `height` metres above the ground:
/// near things would tear apart.
fn baseline(height: f32) -> f32 { (height * 0.02).clamp(EYES, BASELINE) }
/// A wrist turned this far, radians, is the whole way of a held control.
const WRIST: f32 = 0.6;
/// A hand raised this far, metres, is all the power there is.
const LIFT: f32 = 0.15;

/// A control held in a closed hand: where the hand closed, and where it was
/// last tick and is now. The place where it closed is the control's centre.
#[derive(Clone, Copy, Debug)]
struct Hold { from: Pose, now: Pose }

impl Hold {
    /// Fine near the centre, and never as fast as the thumbsticks.
    fn fine(x: f32) -> f32 { let x = x.clamp(-1.0, 1.0); x * (0.2 + 0.6 * x.abs()) }
    /// Roll right, pitch forward and turn right, from the turned wrist.
    fn stick(&self) -> [f32; 3] {
        let d = (self.now.orientation * self.from.orientation.inverse()).to_scaled_axis() / WRIST;
        // Nobody bends a wrist without twisting it a little.
        let twist = d.y.signum() * (d.y.abs() - 0.25).max(0.0);
        [Self::fine(-d.z), Self::fine(-d.x), Self::fine(-twist)]
    }
    /// Up for more power: the raised hand, or the wrist bent up.
    fn power(&self) -> f32 {
        let d = (self.now.orientation * self.from.orientation.inverse()).to_scaled_axis();
        Self::fine((self.now.position.y - self.from.position.y) / LIFT + d.x / WRIST)
    }
}

/// GPU milliseconds per pass, summed over the frames since the last line.
#[derive(Default)]
struct PassTimes { on: bool, frames: u32, whole: f64, worst: f64, passes: std::collections::BTreeMap<&'static str, f64> }

impl PassTimes {
    fn collect(&mut self, gpu: &render::Gpu, renderer: &render::Renderer) {
        // A GPU without timestamps answers with an error: then there is no line.
        if !self.on { self.on = true; let _ = renderer.set_async_gpu_profiling(gpu, true); }
        for sample in renderer.drain_gpu_profiles(gpu).samples {
            self.frames += 1;
            self.whole += sample.covered_union_ms;
            self.worst = self.worst.max(sample.covered_union_ms);
            for (name, ms) in sample.gpu_ms { *self.passes.entry(name).or_default() += ms; }
        }
    }

    /// Mean of the whole frame and of every pass from 0.1 ms, the largest first.
    fn line(&mut self) -> Option<String> {
        let t = std::mem::replace(self, Self { on: self.on, ..Self::default() });
        if t.frames == 0 { return None; }
        let mean = |ms: f64| ms / t.frames as f64;
        let mut passes: Vec<_> = t.passes.iter().map(|(name, ms)| (*name, mean(*ms))).filter(|p| p.1 >= 0.1).collect();
        passes.sort_by(|a, b| b.1.total_cmp(&a.1));
        let list: Vec<String> = passes.iter().map(|(name, ms)| format!("{name} {ms:.2}")).collect();
        Some(format!("GPU ms: mean {:.2}, worst {:.2} over {} frames: {}", mean(t.whole), t.worst, t.frames, list.join(", ")))
    }
}

pub struct VrGame {
    game: Rotorwash,
    renderer: Option<render::Renderer>,
    /// What the renderer draws into: both eyes, then the TADS picture.
    scene: Option<wgpu::Texture>,
    /// Both eyes with the TADS window laid in, for the runtime to copy.
    output: Option<wgpu::Texture>,
    /// Both eyes with only the camera's picture; black round it.
    sight: Option<wgpu::Texture>,
    /// Draws what marks a place in the world into each eye's picture.
    marks: Option<(wgpu::TextureFormat, [render::hud::HudRenderer; 2])>,
    /// This frame went straight into the eyes' images.
    drawn: bool,
    /// Triangles in both eyes together, of the last frame drawn that way.
    triangles: u32,
    /// Where the menu (or the loading screen) hangs in the room.
    panel: Option<Quad>,
    /// Where the flight data hangs in the aircraft: which way its quad faces.
    aside: bool,
    /// The nose camera's picture is being drawn for a display.
    feeding: bool,
    /// The gunner's eyes are on the camera's display.
    on_screen: bool,
    /// Frames still to draw the camera's picture in, seen or not: the first
    /// time makes its buffers, and that belongs to the loading.
    warming: u8,
    /// Left and right hand, and what each holds, in the seat's frame.
    palms: [Option<Pose>; 2],
    holds: [Option<Hold>; 2],
    /// The hands in aircraft space: each palm, and each fingertip pointing
    /// along -Z (the right one also points at switches out of reach).
    grips: [Option<Affine3A>; 2],
    tips: [Option<Affine3A>; 2],
    /// Where each controller points.
    aims: [Option<Affine3A>; 2],
    fingers: [Finger; 2],
    /// How far each hand is closed and its forefinger bent, 0 to 1.
    curl: [[f32; 2]; 2],
    /// Which hands are looked at up close, and what is pressed on them.
    looks: [Look; 2],
    keys: (Buttons, [[f32; 2]; 2]),
    /// What a closed hand holds instead of the flight controls.
    grabs: [Option<Grab>; 2],
    /// What the hands did that the simulation has yet to hear of.
    acts: std::collections::VecDeque<Act>,
    /// How hard to shake the controllers next.
    buzz: [f32; 2],
    /// Where the head pointed (azimuth, elevation in the aircraft) at the last
    /// two ticks: what the camera has followed.
    followed: [Vec2; 2],
    /// How far stick and wrist have moved the gunner's aim off the middle of
    /// where the head points, right and up.
    lean: Vec2,
    /// The switch a hand points at or touches, and for how many seconds.
    pointed: (Option<usize>, f32),
    /// The seat, sight and way of aiming it belongs to.
    leaned: (Seat, Sight, bool, bool),
    /// The gunner's right hand is closed on the gun's controls.
    gunning: bool,
    /// The trigger was pulled with nothing else under the hand.
    firing: bool,
    /// Each hand's finger is on a display.
    poked: [bool; 2],
    /// How far the head has turned the camera's picture past where the sight
    /// itself can go: the picture goes on, or it would stick to the head.
    beyond: Vec2,
    /// Which sortie of the game's this is.
    sorties: u32,
    space: PlaySpace,
    seating: Seating,
    accumulator: f32,
    pending: u32,
    /// The head's look direction in aircraft space.
    gaze: Vec3,
    /// When the scene started building.
    loading: std::time::Instant,
    /// In a headset session: the GPU's time per pass since the last log line.
    passes: Option<PassTimes>,
}

/// Puts the player in the seat. The first pose is often of a headset still in
/// the hands, so the seat follows the head once that keeps still: while loading,
/// once when the loading is done, and later only from a height nobody sits at.
#[derive(Default)]
struct Seating {
    /// Where the head came to rest and for how many seconds.
    rest: (Vec3, f32),
    /// Seated after the loading.
    done: bool,
}

impl Seating {
    /// True if the seat moved.
    fn update(&mut self, space: &mut PlaySpace, t: &Tracking, loaded: bool, dt: f32) -> bool {
        if !t.focused { self.rest.1 = 0.0; return false; }
        if t.head.position.distance(self.rest.0) > 0.04 { self.rest = (t.head.position, 0.0); }
        self.rest.1 += dt;
        if self.rest.1 < 0.5 { return false; }
        let away = space.away(t.head);
        let wrong = if loaded { !self.done || away.y.abs() > 0.4 } else { away.length() > 0.15 || space.heading(t.head).abs() > 0.9 };
        if !wrong { return false; }
        space.sit(t.head, 0.0);
        self.done = loaded;
        eprintln!("seated: the head was {:.2} m off, {:.2} up", away.length(), away.y);
        true
    }
}

impl VrGame {
    pub fn new(mut game: Rotorwash) -> Self {
        game.vr = true;
        // The ground is as fine in every direction, which a window's is not:
        // a little coarser it fits the pool, and stays put.
        game.fly.terrain_settings.cell_pixels = 36.0;
        game.fly.terrain_settings.error_pixels = 2.25;
        // The pool is full all round: finer cliffs only where they are worst.
        game.fly.terrain_settings.measured_error = 3.0;
        // To weigh the detail along the water: 0 is none beyond the land's own.
        if let Some(v) = std::env::var("RW_SHORE").ok().and_then(|v| v.parse().ok()) { game.fly.terrain_settings.shore_error = v; }
        // Snap turn would turn you out of your seat: the right stick flies.
        let mut space = PlaySpace::new(0.0);
        space.snap_degrees = 0.0;
        Self { game, renderer: None, scene: None, output: None, sight: None, marks: None, drawn: false, triangles: 0, panel: None, aside: false, sorties: 0, feeding: false, on_screen: false, warming: 0, seating: Seating::default(), palms: [None; 2], holds: [None; 2], grips: [None; 2], tips: [None; 2], aims: [None; 2], fingers: Default::default(), curl: Default::default(), looks: Default::default(), keys: Default::default(), grabs: [None; 2], acts: Default::default(), buzz: [0.0; 2], followed: [Vec2::ZERO; 2], lean: Vec2::ZERO, beyond: Vec2::ZERO, pointed: (None, 0.0), leaned: (Seat::Pilot, Sight::Head, true, false), gunning: false, firing: false, poked: [false; 2], space, accumulator: 0.0, pending: 0, gaze: Vec3::NEG_Z, loading: std::time::Instant::now(), passes: cfg!(target_os = "android").then(PassTimes::default) }
    }

    /// The seat the room is carried by: the crew eye on the aircraft.
    fn seat(&self, alpha: f32) -> Affine3A {
        let h = rig::aircraft(&self.game.world, alpha);
        h * Affine3A::from_translation(self.game.world.eye(self.game.views[0].seat))
    }

    /// The gunner sees only the camera's picture (not behind the menu).
    fn through_sight(&self) -> bool {
        let g = &self.game;
        g.views[0].seat == Seat::Gunner && g.world.sight == Sight::Tads && !g.menu.is_open()
    }

    /// The camera turns with the head as much less as the picture is
    /// magnified, so that what it shows stays put when the head turns.
    fn follow(&self, alpha: f32) -> f32 { self.half_view(alpha) / WINDOW[1] }
    /// The tangent of half the camera's height of view.
    fn half_view(&self, alpha: f32) -> f32 {
        let zoom = self.game.world.zoom(alpha);
        // From all that the window shows, evenly to what the camera does.
        let narrow = |z: f32| (rotorwash::field_of_view(z) * 0.5).tan();
        if zoom < 1.0 { WINDOW[1] * (narrow(1.0) / WINDOW[1]).powf(zoom) } else { narrow(zoom) }
    }

    fn input(&mut self, c: &Controls) -> SeatInput {
        let (full, follow) = (self.through_sight(), self.follow(1.0));
        // From the camera to their own eyes, or a lock let go: right where the head points.
        let was = (self.game.views[0].seat, self.game.world.sight, self.game.world.head_aim, self.game.world.locked().is_some());
        if std::mem::replace(&mut self.leaned, was) != was { self.lean = Vec2::ZERO; }
        // A new sortie starts with nothing left of the last one.
        let n = self.game.sorties;
        if std::mem::replace(&mut self.sorties, n) != n { (self.lean, self.beyond, self.firing, self.aside) = (Vec2::ZERO, Vec2::ZERO, false, false); }
        let g = &mut self.game;
        if c.pressed.has(Buttons::LEFT_STICK) { g.swap_seat(0); }
        let seat = g.views[0].seat;
        let flying = g.world.flying == Some(seat);
        // A closed hand holds a control and moves it by hand, for fine work.
        for (i, button) in [Buttons::LEFT_SHOULDER, Buttons::RIGHT_SHOULDER].into_iter().enumerate() {
            if !c.held.has(button) { self.grabs[i] = None; }
            else if self.grabs[i].is_none() && self.holds[i].is_none() && !full {
                // Closing just now: on what is there, or else on a flight control.
                if let Some((grab, act)) = self.grips[i].and_then(|palm| Grab::take(&g.world, seat, palm, self.tips[i].map(|t| t.translation.into()))) {
                    self.grabs[i] = Some(grab);
                    self.fingers[i].spent();
                    self.acts.extend(act);
                    self.buzz[i] = if act.is_some() { CLICK } else { TOUCH };
                }
            }
            if let Some(grab) = &mut self.grabs[i] {
                self.holds[i] = None;
                if let Some(act) = self.grips[i].and_then(|p| grab.step(&g.world, p.translation.into())) { self.acts.push_back(act); self.buzz[i] = CLICK; }
                continue;
            }
            self.holds[i] = match (self.palms[i], self.holds[i]) {
                (Some(now), Some(h)) if c.held.has(button) => Some(Hold { now, ..h }),
                (Some(now), None) if c.held.has(button) => Some(Hold { from: now, now }),
                _ => None,
            };
        }
        let holding = self.holds[1].is_some();
        self.gunning = seat == Seat::Gunner && !flying && g.world.systems.ac();
        // Looking through the camera, or holding the stick, the hand points at nothing.
        for i in 0..2 {
            let busy = full || self.holds[i].is_some() || self.grabs[i].is_some();
            let was = self.fingers[i].on();
            let act = self.fingers[i].step(&g.world, seat, self.tips[i].filter(|_| !busy).map(|t| t.translation.into()));
            if self.fingers[i].on().is_some() && self.fingers[i].on() != was { self.buzz[i] = self.buzz[i].max(TOUCH); }
            if act.is_some() { self.buzz[i] = CLICK; }
            self.acts.extend(act);
        }
        // What the right hand is at counts before what it points at, and what
        // is on a display before the keys round it.
        let free = |i: usize| self.tips[i].filter(|_| !full && self.holds[i].is_none() && self.grabs[i].is_none()).map(|t| Vec3::from(t.translation));
        let at = free(1).and_then(|h| hands::near(&g.world, seat, h, NEAR));
        let touched = [1, 0].map(|i| free(i).filter(|_| self.fingers[i].on().is_none()).and_then(|h| g.world.cockpit.glass_near(seat, h, GLASS_NEAR)));
        let ray = self.aims[1].filter(|_| free(1).is_some() && at.is_none()).map(|a| (Vec3::from(a.translation), a.transform_vector3(Vec3::NEG_Z)));
        let glass = touched.iter().flatten().next().map(|t| (t.0, t.1)).or_else(|| ray.and_then(|(o, d)| g.world.cockpit.glass(seat, o, d)));
        let hover = at.or_else(|| ray.filter(|_| glass.is_none()).and_then(|(o, d)| g.world.cockpit.pick(seat, o, d)));
        let before = g.views[0].area;
        let area = g.point_at_glass(0, glass);
        let mut touch = None;
        for (i, t) in [1usize, 0].into_iter().zip(touched) {
            let far = t.map(|t| t.2);
            // Once each time a finger comes to it.
            if far.is_none_or(|f| f > POKED[1]) { self.poked[i] = false; }
            else if !self.poked[i] && far.is_some_and(|f| f < POKED[0]) { (self.poked[i], touch) = (true, area); if area.is_some() { self.buzz[i] = CLICK; } }
        }
        if area.is_some() && area.map(|a| a.1) != before { self.buzz[1] = self.buzz[1].max(TOUCH); }
        g.views[0].hover = hover;
        let mut input = SeatInput { look: self.gaze, ..Default::default() };
        if c.pressed.has(Buttons::RIGHT_TRIGGER) { input.press = hover; if touch.is_none() && area.is_some() { touch = area; self.buzz[1] = CLICK; } }
        input.touch = touch;
        if c.pressed.has(Buttons::EAST) { input.back = hover; }
        if input.press.or(input.back).is_some() { self.fingers[1].spent(); }
        else { match self.acts.pop_front() { Some(Act::Press(i)) => input.press = Some(i), Some(Act::Back(i)) => input.back = Some(i), None => {} } }
        // A: take the controls without reaching for the stick.
        // Closing the hand on the pilot's stick takes them too.
        // The weapons are the right hand's: Y does not answer for A there.
        let right_a = c.pressed.has(Buttons::SOUTH) && !c.pressed.has(warp_xr::LEFT_UPPER);
        input.take_controls = seat == Seat::Pilot && !flying && (c.pressed.has(Buttons::SOUTH) || holding && c.pressed.has(Buttons::RIGHT_SHOULDER));
        if input.press.is_none() {
            let find = |id: &str| g.world.cockpit.find(seat, id);
            if c.pressed.has(Buttons::WEST) && seat == Seat::Pilot { g.views[0].through ^= g.world.systems.ac(); }
            else if right_a && flying && seat == Seat::Pilot { input.weapon = true; }
            else if c.pressed.has(warp_xr::LEFT_UPPER) && (flying || seat == Seat::Gunner) { input.point = true; }
            else if c.pressed.has(Buttons::WEST) { input.press = find("sight"); }
            else if c.pressed.has(Buttons::EAST) && hover.is_none() && (full || flying || self.gunning) { input.press = find("vision"); }
            else if c.pressed.has(Buttons::NORTH) { input.press = find("head_aim"); }
        }
        if flying {
            super::sticks_fly(&mut input, c.mv, c.aim);
            let [left, right] = &self.holds;
            if let Some(h) = right {
                let [x, y, twist] = h.stick();
                input.cyclic = (input.cyclic + Vec2::new(x, y)).clamp(Vec2::NEG_ONE, Vec2::ONE);
                input.pedals = (input.pedals + twist).clamp(-1.0, 1.0);
            }
            if let Some(h) = left { input.collective = (input.collective + h.power()).clamp(-1.0, 1.0); }
        }
        // The camera follows the head, if they chose so, also beside a lock.
        let now = rotorwash::angles(self.gaze);
        let turned = super::in_picture(&g.world, turn(self.followed[1], now));
        self.followed = [self.followed[1], now];
        if seat == Seat::Gunner && !flying {
            let rate = g.world.slew_rate() / TICK_HZ;
            input.by_hand = !g.world.head_aim;
            input.lock = right_a;
            input.zoom = c.mv[1];
            // Their eyes on the small display: it works as the full picture does,
            // and a glance past its edge doesn't let go of it.
            let near = if self.on_screen { SCREEN_LEFT } else { SCREEN_AT };
            self.on_screen = !full && g.world.systems.ac() && g.world.cockpit.find(seat, "sight")
                .is_some_and(|i| self.gaze.angle_between(Vec3::from(g.world.cockpit.switches[i].at) - g.world.eye(seat)) < near)
                // Magnified it is that camera wherever they look: only zoomed
                // all the way out does the sight go just where the head points.
                || !full && g.world.systems.ac() && g.world.head_aim && g.world.tads_zoom > if self.on_screen { 0.0 } else { 0.05 };
            input.on_screen = self.on_screen;
            // Through the camera the stick steers, the same at every zoom, and
            // the head turns it along as far as the picture is magnified.
            let locked = g.world.locked().is_some();
            // From the seat it moves the laser's dot, wherever they look.
            if self.gunning || full || locked || self.on_screen {
                let stick = Vec2::from(c.aim);
                // The small display shows the same picture much smaller: a full
                // push turns faster there, a light one aims as finely.
                let quick = if self.on_screen && !full { 1.0 + (SCREEN_SLEW - 1.0) * stick.length().min(1.0) } else { 1.0 };
                input.slew = super::in_picture(&g.world, stick * quick);
            }
            if !full && !self.on_screen { self.beyond = Vec2::ZERO; }
            if full || self.on_screen {
                if g.world.head_aim && !input.lock && (full || !locked) {
                    let line = g.world.tads + g.world.pan;
                    let (to, rest) = past_limits(line, self.beyond + turned * follow, input.slew * rate);
                    (input.slew, self.beyond) = ((to - line) / rate, rest);
                }
            } else if !input.lock && !locked && !self.on_screen && g.world.head_aim {
                // With their own eyes the sight goes where the head points, and
                // as far beside it as the stick has moved it.
                self.lean = (self.lean + Vec2::from(c.aim) * rate).clamp(-LEAN, LEAN);
                input.look = rotorwash::turret_direction(now + self.lean);
            }
        }
        // The gunner's trigger fires, unless the hand was at a switch when it
        // was pulled: then it works that. The pilot's weapons leave only
        // from the hand that holds the stick.
        if !c.held.has(Buttons::RIGHT_TRIGGER) { self.firing = false; }
        else if c.pressed.has(Buttons::RIGHT_TRIGGER) { self.firing = hover.is_none() && glass.is_none() && self.fingers[1].on().is_none() && self.grabs[1].is_none(); }
        // Armed only with the right hand closed on the grip.
        g.arm = self.gunning && holding;
        input.fire = if self.gunning { self.firing && holding } else { holding && flying && seat == Seat::Pilot && c.held.has(Buttons::RIGHT_TRIGGER) };
        input
    }

    /// What marks a place in the world for a pilot, or a gunner who isn't
    /// aiming, as one eye sees it: the way to go, and where missiles and rockets go.
    fn glass_marks(&self, list: &mut HudDrawList, eye: &Eye, side: usize, head: Pose, size: [u32; 2], alpha: f32) {
        let world = &self.game.world;
        if !world.systems.avionics_up() { return; }
        let (project, clip) = (into_eye(eye, side, size), [(side as u32 * size[0]) as f32, 0.0, size[0] as f32, size[1] as f32]);
        // As large as on the quad beside them.
        let k = eye_axes(eye.fov, size).1[0] / PER_TANGENT;
        // Far off, so that both eyes have the middle and the edge in one place.
        let along = |d: Vec3| eye.pose.position + d * 1.0e5;
        self.horizon(list, &project, eye.pose.position, k, clip);
        super::goal_mark(list, world, &project, head.position, 0.85 * k, project(along(head.orientation * Vec3::NEG_Z)).or(Some([-1e4; 2])), clip);
        self.threat(list, eye, &project, head, k, alpha, clip);
        // Whom they have found, the same marks as the gunner's.
        super::friend_marks(list, world, &project, head.position, alpha, k / SPAN, clip);
        super::enemy_marks(list, world, &project, head.position, alpha, k / SPAN, clip);
        super::pointed_mark(list, world, &project, k / SPAN, clip);
        super::gun_mark(list, world, &project, alpha, k / SPAN, clip);
        if world.flying == Some(Seat::Pilot) && self.game.views[0].seat == Seat::Pilot { super::hellfire_mark(list, world, &project, None, k, clip); }
    }

    /// The horizon all round with a tick every ten degrees of heading, and the
    /// way the aircraft really goes: to the edges of what the eye sees,
    /// wherever it looks.
    fn horizon(&self, list: &mut HudDrawList, project: &impl Fn(Vec3) -> Option<[f32; 2]>, eye: Vec3, k: f32, clip: [f32; 4]) {
        let b = &self.game.world.body;
        let green = [0.35, 1.0, 0.47];
        let ink = |a: f32| [green[0], green[1], green[2], a];
        let at = |d: Vec3| project(eye + d * 1.0e5);
        let heading = b.heading().to_degrees();
        let on = |deg: f32, up: f32| { let a = deg.to_radians(); at(Vec3::new(a.sin(), up, -a.cos())) };
        for n in 0..72 {
            let deg = n as f32 * 5.0;
            // Open where the nose points, bright beside it and faint further on.
            let off = |d: f32| ((d - heading + 180.0).rem_euclid(360.0) - 180.0).abs();
            let alpha = if off(deg + 2.5) < 14.0 { 0.65 } else { 0.32 };
            if off(deg + 2.5) > 4.5 { if let (Some(p), Some(q)) = (on(deg, 0.0), on(deg + 5.0, 0.0)) { list.line(p, q, 1.6 * k, ink(alpha), clip); } }
            if n % 2 == 0 && off(deg) > 4.5 { if let (Some(p), Some(q)) = (on(deg, 0.0), on(deg, if n % 6 == 0 { 0.022 } else { 0.012 })) { list.line(p, q, 1.6 * k, ink(alpha), clip); } }
        }
        if b.vel.length() > 3.0 { if let Some(p) = at(b.vel.normalize()) {
            list.ring(p, 6.0 * k, 1.8 * k, ink(0.92), clip);
            for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, -1.0)] { list.line([p[0] + dx * 6.0 * k, p[1] + dy * 6.0 * k], [p[0] + dx * 14.0 * k, p[1] + dy * 14.0 * k], 1.8 * k, ink(0.92), clip); }
        } }
    }

    /// The missile that comes for them, round the middle of where the head looks.
    fn threat(&self, list: &mut HudDrawList, eye: &Eye, project: &impl Fn(Vec3) -> Option<[f32; 2]>, head: Pose, k: f32, alpha: f32, clip: [f32; 4]) {
        let Some(centre) = project(eye.pose.position + head.orientation * Vec3::NEG_Z * 1.0e5) else { return };
        let looking = head.orientation.inverse();
        super::threat_mark(list, &self.game.world, project, |p| { let d = looking * (p - head.position); Vec3::new(d.x, d.y, -d.z) },
            centre, [0.46, 0.40].map(|t| t * k * PER_TANGENT), alpha, k, clip);
    }

    /// The same for a gunner who aims with their own eyes: also who is found,
    /// the cross, and where the rounds land.
    fn gunner_marks(&self, list: &mut HudDrawList, eye: &Eye, side: usize, head: Pose, size: [u32; 2], alpha: f32) {
        let world = &self.game.world;
        let (project, clip) = (into_eye(eye, side, size), [(side as u32 * size[0]) as f32, 0.0, size[0] as f32, size[1] as f32]);
        let k = eye_axes(eye.fov, size).1[0] / (PER_TANGENT * SPAN);
        let craft = rig::aircraft(world, alpha);
        // Steady, also through the small display, it is on what the sight is on
        // out there; else it rides along with the head, as far away. The
        // display has its own cross.
        let aim = if world.steady() { world.sight_point() } else {
            head.position + craft.transform_vector3(rotorwash::turret_direction(rotorwash::angles(self.gaze) + self.lean)) * world.sight_point().distance(head.position)
        };
        if let Some(p) = project(aim) {
            let green = [0.35, 1.0, 0.47, 0.92];
            for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] { list.line([p[0] + dx * 10.0 * k, p[1] + dy * 10.0 * k], [p[0] + dx * 28.0 * k, p[1] + dy * 28.0 * k], 2.5 * k, green, clip); }
            if self.game.arm {
                let id = 0x4152_4d00;
                list.text.push(TextRun { id, text: "ARM".into(), position: [p[0] - 60.0 * k, p[1] + 34.0 * k], bounds: clip, font_size: 15.0 * k, color: [255, 205, 80, 245], font: FontFace::Body, align: TextAlign::Center, width: 120.0 * k });
                list.outline(id, 2.0, [0, 0, 0, 190]);
            }
            // Locked on it: a box round it.
            if world.locked().is_some() { for (a, b) in [([-1.0f32, -1.0f32], [1.0f32, -1.0f32]), ([1.0, -1.0], [1.0, 1.0]), ([1.0, 1.0], [-1.0, 1.0]), ([-1.0, 1.0], [-1.0, -1.0])] { list.line([p[0] + a[0] * 32.0 * k, p[1] + a[1] * 32.0 * k], [p[0] + b[0] * 32.0 * k, p[1] + b[1] * 32.0 * k], 2.0 * k, green, clip); } }
        }
        super::gun_mark(list, world, &project, alpha, k, clip);
        if !world.systems.avionics_up() { return; }
        super::friend_marks(list, world, &project, head.position, alpha, k, clip);
        super::enemy_marks(list, world, &project, head.position, alpha, k, clip);
        super::pointed_mark(list, world, &project, k, clip);
        self.threat(list, eye, &project, head, k * SPAN, alpha, clip);
        let ahead = project(eye.pose.position + head.orientation * Vec3::NEG_Z * 1.0e5);
        super::goal_mark(list, world, &project, head.position, 1.1 * k, ahead.or(Some([-1e4; 2])), clip);
    }

    /// What stands in the windscreen: heading, speed, height and climb, the
    /// horizon, where the aircraft goes and where to go, and messages. `quad`
    /// hangs in the world, `eye` is the head.
    fn glass(&self, list: &mut HudDrawList, quad: &Quad, eye: Vec3) {
        let g = &self.game;
        let world = &g.world;
        let clip = [0.0, 0.0, HUD_SIZE[0] as f32, HUD_SIZE[1] as f32];
        let green = [0.35, 1.0, 0.47, 0.92];
        let cue = super::way_colour(world);
        let mut id = 0x474c_0000u64;
        let mut text = |list: &mut HudDrawList, s: String, at: [f32; 2], size: f32, c: [f32; 4]| {
            id += 1;
            list.text.push(TextRun { id, text: s, position: [at[0] - 400.0, at[1]], bounds: clip, font_size: size, color: c.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 800.0 });
            list.outline(id, 2.0, [0, 0, 0, 190]);
        };
        let far = |d: Vec3| quad.cross(eye, d);
        let h = rig::aircraft(world, 1.0);
        // The nose: the rest is laid out round where it points, if that is on the quad.
        let Some([cx, cy]) = far(h.transform_vector3(Vec3::NEG_Z)).filter(|p| p[0].abs() < 4000.0 && p[1].abs() < 4000.0) else {
            g.banner(list, [clip[2] * 0.5, 230.0], 1.0, clip);
            return;
        };
        let (top, side) = (cy - 200.0, 290.0);
        g.banner(list, [cx, top + if g.verdict().is_some() { 64.0 } else { 24.0 }], 1.0, clip);
        if let Some(e) = &g.error { text(list, e.clone(), [cx, top + 50.0], 14.0, [1.0, 0.45, 0.4, 1.0]); }
        if !world.systems.avionics_up() { return; }
        let b = &world.body;
        let heading = b.heading().to_degrees();
        let px = side / 40.0;
        for tick in ((heading - 40.0) / 10.0).ceil() as i32..=((heading + 40.0) / 10.0).floor() as i32 {
            let deg = tick * 10;
            let x = cx + (deg as f32 - heading) * px;
            let long = deg.rem_euclid(30) == 0;
            list.line([x, top], [x, top - if long { 9.0 } else { 5.0 }], 1.8, green, clip);
            if long && (x - cx).abs() > 26.0 {
                let name = match deg.rem_euclid(360) { 0 => "N".to_string(), 90 => "E".into(), 180 => "S".into(), 270 => "W".into(), d => format!("{:02}", d / 10) };
                text(list, name, [x, top - 27.0], 14.0, green);
            }
        }
        list.line([cx - side, top], [cx + side, top], 1.8, green, clip);
        text(list, format!("{:03.0}", heading.round().rem_euclid(360.0)), [cx, top - 33.0], 19.0, green);
        // Speed on the left, height on the right with the climb rate beside it.
        text(list, format!("{:.0}", b.vel.length() * 1.944), [cx - side, cy - 76.0], 23.0, green);
        text(list, "KT".into(), [cx - side, cy - 50.0], 13.0, green);
        let agl = (b.pos.y - g.fly.ground(b.pos.x, b.pos.z) + world.frame.wheels[0].y).max(0.0) * 3.281;
        text(list, format!("{agl:.0}"), [cx + side, cy - 76.0], 23.0, green);
        text(list, "FT".into(), [cx + side, cy - 50.0], 13.0, green);
        let (vx, vy, half) = (cx + side + 40.0, cy - 60.0, 48.0);
        for t in -2..=2 { let y = vy + t as f32 * half * 0.5; list.line([vx, y], [vx + if t == 0 { 9.0 } else { 6.0 }, y], 1.8, green, clip); }
        let y = vy - (b.vel.y / 5.08).clamp(-1.0, 1.0) * half;
        list.triangle([[vx - 3.0, y], [vx - 10.0, y - 5.0], [vx - 10.0, y + 5.0]], green, clip);
        let tq = world.systems.engines.iter().map(|e| e.torque).sum::<f32>() * 50.0;
        if tq > 95.0 { text(list, format!("TORQUE {tq:.0}%"), [cx - side, cy - 104.0], 15.0, if tq > 110.0 { [1.0, 0.27, 0.2, 1.0] } else { [1.0, 0.75, 0.24, 1.0] }); }
        // The nose; the horizon and the way it really goes are in the eyes' pictures.
        for s in [-1.0f32, 1.0] { list.line([cx + s * 8.0, cy], [cx + s * 23.0, cy], 1.8, green, clip); list.line([cx + s * 8.0, cy], [cx + s * 8.0, cy + 5.0], 1.8, green, clip); }
        super::pull_up(list, world, [cx, cy - 175.0], 34.0, clip);
        super::car_bar(list, world, [cx, cy - 116.0], 1.0, clip);
        // What the controls do right now, whatever moves them: power up and
        // down with a notch where it hovers, the stick, and the pedals.
        if world.flying == Some(g.views[0].seat) {
            let (r, c, w) = (19.0, [cx, cy + 112.0], &world.controls);
            let faint = [green[0], green[1], green[2], 0.5];
            for (a, b) in [([-1.0f32, -1.0f32], [1.0f32, -1.0f32]), ([1.0, -1.0], [1.0, 1.0]), ([1.0, 1.0], [-1.0, 1.0]), ([-1.0, 1.0], [-1.0, -1.0])] { list.line([c[0] + a[0] * r, c[1] + a[1] * r], [c[0] + b[0] * r, c[1] + b[1] * r], 1.4, faint, clip); }
            list.line([c[0] - 4.0, c[1]], [c[0] + 4.0, c[1]], 1.2, faint, clip);
            list.line([c[0], c[1] - 4.0], [c[0], c[1] + 4.0], 1.2, faint, clip);
            list.circle([c[0] + w.cyclic.x.clamp(-1.0, 1.0) * r, c[1] - w.cyclic.y.clamp(-1.0, 1.0) * r], 3.2, green, clip);
            let (x, level) = (c[0] - r - 12.0, |v: f32| c[1] + r - v.clamp(0.0, 1.0) * 2.0 * r);
            list.line([x, c[1] - r], [x, c[1] + r], 1.4, faint, clip);
            list.line([x - 5.0, level(world.frame.hover_collective)], [x, level(world.frame.hover_collective)], 1.4, faint, clip);
            list.line([x, c[1] + r], [x, level(w.collective)], 3.2, green, clip);
            list.line([x - 4.0, level(w.collective)], [x + 4.0, level(w.collective)], 2.4, green, clip);
            let y = c[1] + r + 10.0;
            list.line([c[0] - r, y], [c[0] + r, y], 1.4, faint, clip);
            list.line([c[0], y - 4.0], [c[0], y + 4.0], 1.2, faint, clip);
            list.circle([c[0] + w.pedals.clamp(-1.0, 1.0) * r, y], 3.2, green, clip);
        }
        if g.views[0].seat == Seat::Pilot { super::regard_mark(list, world, [cx, cy + 195.0], 85.0, 1.0, clip); }
        if world.flying == Some(Seat::Pilot) && g.views[0].seat == Seat::Pilot { super::hellfire_mark(list, world, |_| None, Some([cx + side, cy + 150.0]), 1.0, clip); }
        // Where to go, on the tape.
        if let Some(wp) = world.plan.waypoints.last() {
            let way = wp.pos - b.pos;
            let off = (way.x.atan2(-way.z).to_degrees() - heading + 180.0).rem_euclid(360.0) - 180.0;
            let x = cx + off.clamp(-40.0, 40.0) * px;
            list.triangle([[x, top + 2.0], [x - 6.0, top + 13.0], [x + 6.0, top + 13.0]], cue, clip);
        }
    }
}

/// Where a place lands in an eye's image, if it is ahead; the second eye's
/// (`side` 1) lies to the right of the first's.
fn into_eye(eye: &Eye, side: usize, size: [u32; 2]) -> impl Fn(Vec3) -> Option<[f32; 2]> {
    let ((mut centre, px), from, back) = (eye_axes(eye.fov, size), eye.pose.position, eye.pose.orientation.inverse());
    centre[0] += (side as u32 * size[0]) as f32;
    move |p| { let d = back * (p - from); (d.z < -0.1).then(|| [centre[0] - d.x / d.z * px[0], centre[1] + d.y / d.z * px[1]]) }
}

/// Lay the two eyes' `marks` over their pictures: side by side in one target,
/// or an eye's own each.
fn lay_marks(gpu: &render::Gpu, renderers: &mut Option<(wgpu::TextureFormat, [render::hud::HudRenderer; 2])>, marks: &[HudDrawList; 2], targets: &[&wgpu::Texture]) -> Result<(), String> {
    let format = targets[0].format();
    if renderers.as_ref().is_none_or(|r| r.0 != format) { *renderers = Some((format, [render::hud::HudRenderer::new(gpu, format)?, render::hud::HudRenderer::new(gpu, format)?])); }
    let (_, renderers) = renderers.as_mut().unwrap();
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    for (i, (r, list)) in renderers.iter_mut().zip(marks).enumerate() {
        // On a tile GPU a pass loads and stores the whole image again.
        if list.text.is_empty() && list.vertices.is_empty() { continue; }
        r.prepare(gpu, list)?;
        let target = targets[i.min(targets.len() - 1)];
        let view = target.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("marks in the world"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        let ([w, h], beside) = (list.size, targets.len() < 2);
        // The whole of both: the shader cuts geometry off by where it lands in the target.
        pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
        if beside { pass.set_scissor_rect(i as u32 * w / 2, 0, w / 2, h); }
        r.render(&mut pass)?;
    }
    gpu.submit([enc.finish()]);
    Ok(())
}

/// Where the sight goes from `line` when the head turns it by `head` and the
/// stick by `stick`, and what the head turned further than it can go.
fn past_limits(line: Vec2, head: Vec2, stick: Vec2) -> (Vec2, Vec2) {
    let want = line + head + stick;
    let to = rotorwash::clamp_sight(want);
    (to, (want - to).clamp(-head.abs(), head.abs()))
}

/// From one direction to another (azimuth, elevation), the short way round.
fn turn(from: Vec2, to: Vec2) -> Vec2 {
    let pi = std::f32::consts::PI;
    Vec2::new((to.x - from.x + pi).rem_euclid(2.0 * pi) - pi, to.y - from.y)
}

/// Where an eye's straight-ahead lands in its image, and its pixels per
/// tangent, for an OpenXR field of view `[left, right, up, down]`.
fn eye_axes(fov: [f32; 4], size: [u32; 2]) -> ([f32; 2], [f32; 2]) {
    let [l, r, u, d] = fov.map(f32::tan);
    let scale = [size[0] as f32 / (r - l), size[1] as f32 / (u - d)];
    ([-l * scale[0], u * scale[1]], scale)
}

/// The size of the camera's picture on the cockpit's display: no more than its
/// feed keeps.
const FEED: [u32; 2] = [512, 384];
/// It is drawn to the right of the eyes.
fn feed_rect(cam: Camera, size: [u32; 2]) -> render::ViewRect { render::ViewRect { cam, x: size[0] * 2, y: 0, w: FEED[0], h: FEED[1].min(size[1]) } }
/// The eyes next to each other.
fn eye_rects(eyes: impl Iterator<Item = Camera>, size: [u32; 2]) -> Vec<render::ViewRect> {
    eyes.enumerate().map(|(i, cam)| render::ViewRect { cam, x: i as u32 * size[0], y: 0, w: size[0], h: size[1] }).collect()
}

/// What the headset shows while the world builds: that it is alive, roughly
/// how far it is, and the controls to read meanwhile.
pub fn loading_screen(seconds: f32) -> HudDrawList {
    let mut list = HudDrawList::new(HUD_SIZE);
    let [w, h] = HUD_SIZE.map(|v| v as f32);
    let k = h / 720.0;
    let clip = [0.0, 0.0, w, h];
    let mut line = |s: &str, y: f32, size: f32, c: [u8; 4]| {
        let id = list.text.len() as u64 + 1;
        list.text.push(TextRun { id, text: s.into(), position: [0.0, y * k], bounds: [0.0, 0.0, w, h], font_size: size * k, color: c,
            font: FontFace::Body, align: TextAlign::Center, width: w });
    };
    line("CHOPPER DUO", 190.0, 54.0, [235, 240, 235, 255]);
    line(&format!("Building the mountains  {seconds:.0} s"), 268.0, 26.0, [120, 235, 150, 255]);
    let rows = ["Touch a switch with your finger, or point at it and pull the trigger    Hold a grip: take hold of things", "A: take the controls    Left stick: climb, sink and turn    Right stick: tilt",
        "Press the left stick: change seats    Menu button: menu, controls, skip the start-up"];
    for (i, row) in rows.iter().enumerate() { line(row, 400.0 + i as f32 * 36.0, 21.0, [205, 210, 205, 235]); }
    // Builds take 15 to 60 s: the bar slows down as it fills and never lies
    // that it is done; the light running along it shows nothing hangs.
    let (x, y, bw, bh) = (w * 0.5 - 220.0 * k, 326.0 * k, 440.0 * k, 10.0 * k);
    let done = 1.0 - (-seconds / 16.0).exp();
    list.rect([x, y, bw, bh], [0.10, 0.18, 0.12, 1.0], clip);
    list.rect([x, y, bw * done, bh], [0.36, 0.90, 0.50, 1.0], clip);
    list.rect([x + (bw - 26.0 * k) * (0.5 - 0.5 * (seconds * 2.4).cos()), y + bh + 5.0 * k, 26.0 * k, 3.0 * k], [0.80, 1.0, 0.85, 1.0], clip);
    list
}

impl warp_xr::Game for VrGame {
    fn name(&self) -> &str { "Chopper Duo" }
    /// The Quest on its own (without a PC) has less to spare.
    fn refresh_rate(&self) -> Option<f32> { Some(if cfg!(target_os = "android") { 72.0 } else { 90.0 }) }
    fn quit(&self) -> bool { self.game.leaving }
    fn vibration(&mut self) -> [f32; 2] { std::mem::take(&mut self.buzz) }
    /// The headset was put on or off; without it no frame comes to keep the sound company.
    fn focus(&mut self, on: bool) { if !on { if let Some(s) = &mut self.game.sounds { s.level(0.0); } } }
    /// Without a PC the eyes' own images are the `targets`: what is not drawn
    /// straight into them is copied there.
    fn frame(&mut self, gpu: &render::Gpu, t: &Tracking, size: [u32; 2], dt: f32, targets: Option<&[&wgpu::Texture]>) -> Result<warp_xr::FrameOutput, String> {
        self.drawn = false;
        let output = self.picture(gpu, t, size, dt, targets)?;
        if let Some(targets) = targets.filter(|_| !self.drawn) { into_eyes(gpu, output.color.as_ref(), size, targets); }
        Ok(output)
    }
}

/// Both halves of a picture into the eyes' images, or black.
fn into_eyes(gpu: &render::Gpu, picture: Option<&wgpu::Texture>, size: [u32; 2], targets: &[&wgpu::Texture]) {
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    for (i, eye) in targets.iter().enumerate() {
        if let Some(picture) = picture {
            enc.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo { texture: picture, mip_level: 0, origin: wgpu::Origin3d { x: i as u32 * size[0], y: 0, z: 0 }, aspect: wgpu::TextureAspect::All },
                eye.as_image_copy(), wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 });
        }
        // The pass also gives OpenXR its image back as an attachment.
        let load = if picture.is_some() { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) };
        let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("eye image"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &eye.create_view(&Default::default()), resolve_target: None, depth_slice: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })], ..Default::default() });
    }
    gpu.submit([enc.finish()]);
}

impl VrGame {
    fn picture(&mut self, gpu: &render::Gpu, t: &Tracking, size: [u32; 2], dt: f32, targets: Option<&[&wgpu::Texture]>) -> Result<warp_xr::FrameOutput, String> {
        if let Some(parts) = crate::timing::held_up(16.0) { eprintln!("held up by the game: {parts} ms, tick {}", self.game.world.tick); }
        self.space.update(t);
        if self.seating.update(&mut self.space, t, self.renderer.is_some(), dt) { self.panel = Some(Quad::ahead(t.head)); }
        let tick = 1.0 / TICK_HZ;
        // The world and its renderer build on their own thread with this GPU;
        // the sortie starts when they are there.
        if self.game.fly.patient && self.game.fly.gpu.is_none() {
            self.game.fly.gpu = Some(gpu.clone());
            self.game.fly.terrain_views = self.game.headset_terrain(1.0, size[1]);
            // One frame nobody sees, as large as the first they will: the
            // renderer makes its targets and last pipelines in it.
            let (effects, at) = (self.game.fly.warm.take(), self.game.world.body.pos + Vec3::Y * 2.0);
            self.game.fly.warm = Some(std::sync::Arc::new(move |gpu, renderer, light| {
                renderer.set_edge_shading(gpu, edge_degrees());
                if let Some(effects) = &effects { effects(gpu, renderer, light)?; }
                let cam = Camera { pos: at, target: at + Vec3::NEG_Z, fov_y: 1.6, near: 0.05 };
                let mut rects = eye_rects([cam; 2].into_iter(), size);
                rects.push(feed_rect(cam, size));
                renderer.set_lighting_focus(&vec![at; rects.len()])?;
                renderer.try_render_into(gpu, &rects, light, &render::Renderer::output_texture(gpu, size[0] * 2 + FEED[0], size[1]))?;
                gpu.settle();
                Ok(())
            }));
            self.game.fly.rebuild()?;
            self.loading = std::time::Instant::now();
        }
        if self.game.fly.patient && self.renderer.is_none() { self.accumulator = 0.0; self.pending = 0; }
        self.pending |= t.controls.pressed.0;
        if t.focused && !(self.game.fly.patient && self.renderer.is_none()) { self.accumulator = (self.accumulator + dt).min(tick * 8.0); } else { self.accumulator = 0.0; self.pending = 0; }
        if self.panel.is_none() && t.focused {
            self.panel = Some(Quad::ahead(t.head));
            println!("headset: each eye sees (left, right, up, down) {:.1?} and {:.1?} degrees", t.eyes[0].fov.map(f32::to_degrees), t.eyes[1].fov.map(f32::to_degrees));
        }
        // Head and hand in aircraft space, from the latest pose.
        let seat = self.seat(1.0);
        let to_local = rig::aircraft(&self.game.world, 1.0).inverse();
        let head = self.space.place_on(t.head, seat);
        self.gaze = to_local.transform_vector3(head.orientation * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z);
        self.game.gaze = Some(self.gaze);
        let on_board = |p: Pose| {
            let a = self.space.place_on(p, seat);
            to_local * Affine3A::from_rotation_translation(a.orientation, a.position)
        };
        self.aims = [t.left_aim, t.aim].map(|p| p.map(on_board));
        self.grips = t.hands.map(|p| p.map(on_board));
        self.tips = std::array::from_fn(|i| self.grips[i].map(|g| g * fist() * crate::fingers::pointing(i)).or(self.aims[i]));
        let room = Quat::from_rotation_y(self.space.yaw);
        self.palms = t.hands.map(|h| h.map(|h| Pose { position: room * h.position, orientation: room * h.orientation }));
        // A hand held up before the eyes shows its controller and what the
        // buttons do, and they can be tried: none of them does it meanwhile.
        let eye = to_local.transform_point3(head.position);
        let busy = self.through_sight() || self.game.menu.is_open();
        for i in 0..2 {
            let free = !busy && self.holds[i].is_none() && self.grabs[i].is_none() && self.fingers[i].on().is_none() && !(i == 1 && self.firing);
            self.looks[i].step(self.grips[i].filter(|_| free).map(|g| g.translation.into()), eye, self.gaze, dt);
        }
        // Fingers move, they don't jump.
        let curl = |i: usize| [t.squeeze[i].max(f32::from(t.controls.held.has([Buttons::LEFT_SHOULDER, Buttons::RIGHT_SHOULDER][i]))), t.controls.triggers[i]];
        for i in 0..2 { for (now, to) in self.curl[i].iter_mut().zip(curl(i)) { *now += (to - *now).clamp(-dt * 12.0, dt * 12.0); } }
        self.keys = (t.controls.held, [t.controls.mv, t.controls.aim]);
        let quiet = self.looks[0].quiet(0) | self.looks[1].quiet(1);
        self.pending &= !quiet;
        while self.accumulator >= tick {
            self.accumulator -= tick;
            let mut c = t.controls;
            c.held.0 &= !quiet;
            c.pressed.0 = std::mem::take(&mut self.pending);
            let was = self.game.menu.is_open();
            let point = t.aim.and_then(|aim| self.panel?.point(aim));
            if self.game.menu_step(&c, point) {
                if !was { self.panel = Some(Quad::ahead(t.head)); self.game.views[0].hover = None; self.game.point_at_glass(0, None); }
                self.followed = [rotorwash::angles(self.gaze); 2];
                continue;
            }
            let input = self.input(&c);
            let mut humans = [None; 2];
            humans[self.game.views[0].seat.index()] = Some(input);
            self.game.step(humans);
            let w = &self.game.world;
            for e in &w.events {
                let felt = match *e {
                    rotorwash::Event::Shot { .. } if self.gunning => [0.0, 0.35],
                    rotorwash::Event::Shot { .. } => [0.08, 0.08],
                    rotorwash::Event::Launch { .. } => [0.6, 0.9],
                    rotorwash::Event::Destroyed { target } if w.plan.targets[target].pos.distance(w.body.pos) < 1500.0 => [0.45; 2],
                    rotorwash::Event::Hit { .. } => [0.7; 2],
                    rotorwash::Event::Crash => [1.0; 2],
                    _ => continue,
                };
                for (b, f) in self.buzz.iter_mut().zip(felt) { *b = b.max(f); }
            }
            // The machine waking up, in the hands: each answer, the blades
            // coming round one by one, and the APU as a faint tingle.
            let wake = &self.game.wake;
            for cue in &wake.cues {
                let felt = match cue {
                    Cue::Struck => [0.0, 0.25],
                    Cue::Servos => [0.0, 0.35],
                    Cue::Display(..) => continue,
                    Cue::Ready => [0.4; 2],
                    Cue::Generator(_) => [0.35; 2],
                    Cue::Brake | Cue::Park | Cue::LightOff(_) => [0.6; 2],
                };
                for (b, f) in self.buzz.iter_mut().zip(felt) { *b = b.max(f); }
            }
            let (w, quarter) = (&self.game.world, std::f32::consts::FRAC_PI_2);
            if w.progress.phase == rotorwash::mission::Phase::StartUp && !w.crashed {
                let blade = (w.rotor_azimuth / quarter).floor() != (w.prev_rotor[0] / quarter).floor();
                let felt = if blade && w.systems.nr > 0.03 { 0.10 + 0.3 * Wake::shake(w) } else if w.systems.nr < 0.03 { 0.05 * w.systems.apu } else { 0.0 };
                for b in &mut self.buzz { *b = b.max(felt); }
            }
            // Where they are, beside the session's frame rates in the log.
            if self.game.world.tick % (5 * TICK_HZ as u64) == 0 {
                let (g, w) = (&self.game, &self.game.world);
                eprintln!("{} (seed {}), {:?}, {} rounds {} rockets {} missiles left, {} people hit", w.plan.name, g.fly.seed, w.weapon, w.rounds_left, w.hydras_left, w.missiles_left, w.plan.city.as_ref().map_or(0, |c| c.crowd.hit));
                eprintln!("{:?} seat, sight {:?} zoom {:.2}, {:?}, {:.0} m up, {:.0} m/s, flown by {:?}, damage {:.2}, camera feed {}, ground {} patches at x{:.2}, {} triangles straight into the eyes", g.views[0].seat, w.sight, w.tads_zoom, w.progress.phase,
                    w.body.pos.y - g.fly.ground(w.body.pos.x, w.body.pos.z), w.body.vel.length(), w.flying, w.damage, self.feeding, g.fly.stats.patches, g.fly.stats.lod_scale, self.triangles);
                for line in [self.passes.as_mut().and_then(PassTimes::line), crate::timing::line()].into_iter().flatten() { eprintln!("{line}"); }
            }
        }
        // Behind the menu nothing moves, so nothing lies between two ticks.
        let alpha = if self.game.menu.is_open() { 1.0 } else { self.accumulator / tick };

        // The end: a flash, then black at once, and the menu after a while.
        if self.game.black() {
            let mut hud = HudDrawList::new(HUD_SIZE);
            self.game.draw_menu(&mut hud);
            return Ok(warp_xr::FrameOutput { color: None, hud, hud_at: self.panel });
        }
        let g = &self.game;
        let view = &g.views[0];
        let seat = self.seat(alpha);
        let eyes: [Eye; 2] = t.eyes.map(|eye| Eye { pose: self.space.place_on(eye.pose, seat), ..eye });
        let head = self.space.place_on(t.head, seat);
        let full = self.through_sight();
        let g = &self.game;
        // Two cameras wide apart, for depth at a distance.
        let at: Vec3 = seat.translation.into();
        let apart = baseline(at.y - g.fly.ground(at.x, at.z));
        // The camera's picture for each eye hangs ahead of the head: all the eye
        // sees at the widest, a window in black zoomed in. What of it is in
        // each eye's image, that and no more is drawn.
        let (_, px) = eye_axes(eyes[0].fov, size);
        let window = [0, 1].map(|i| (WINDOW[i] * 2.0 * px[i]) as u32 & !1);
        let window = window_at(g.world.zoom(alpha), size, window);
        let shown = eyes.map(|e| place_window(head, &e, size, window));
        // The nose camera shows live on the gunner's sight display, and on
        // the pilot's camera page, while they look that way: it is a whole
        // view more to draw. Through the sight, it is all there is to draw.
        let cockpit = &g.world.cockpit;
        let display = match view.seat {
            Seat::Gunner => cockpit.find(Seat::Gunner, "sight").map(|i| cockpit.switches[i].at).filter(|_| g.world.systems.ac()),
            Seat::Pilot => cockpit.displays.iter().find(|d| d.seat == Seat::Pilot && g.world.camera_on(d.side)).map(|d| d.at),
        };
        // Once shown it stays a little longer, not to flicker at the edge.
        let near = if self.feeding { FEED_REACH - 0.05 } else { FEED_REACH };
        let warming = self.warming > 0 && self.renderer.is_some();
        if warming { self.warming -= 1; }
        let through = g.looks_through(view);
        // Without a PC that view is too dear.
        let feed = targets.is_none() && !full && !through && (warming || display.is_some_and(|at| self.gaze.dot((Vec3::from(at) - g.world.eye(view.seat)).normalize()) > near));
        self.feeding = feed;
        let g = &self.game;
        let view = &g.views[0];
        let mut cams: Vec<(Camera, Vec3)> = Vec::new();
        if full {
            let late = super::in_picture(&g.world, turn(self.followed[0] + turn(self.followed[0], self.followed[1]) * alpha, rotorwash::angles(self.gaze)));
            let nudge = if g.world.head_aim { self.beyond + late * self.follow(alpha) } else { Vec2::ZERO };
            let (mut cam, up) = g.tads_camera(alpha, nudge);
            cam.fov_y = 2.0 * (self.follow(alpha) * window[1].min(size[1]) as f32 * 0.5 / px[1]).atan();
            // A tilted head tilts the picture back, or the ground would lean with it.
            let local = Quat::from_mat3a(&to_local.matrix3) * head.orientation;
            let roll = local.to_euler(glam::EulerRot::YXZ).2;
            let dir = (cam.target - cam.pos).normalize();
            let up = Quat::from_axis_angle(dir, -roll) * up;
            // Magnified, depth is too: the cameras stand closer together.
            let apart = apart * (4.0 * self.follow(alpha)).min(1.0);
            for side in [-0.5, 0.5] {
                let aside = dir.cross(up).normalize_or(Vec3::X) * apart * side;
                cams.push((Camera { pos: cam.pos + aside, target: cam.target + aside, ..cam }, up));
            }
        } else {
            cams.extend(eyes.iter().map(|e| (e.camera(), e.pose.orientation * Vec3::Y)));
            if feed { cams.push(g.gunner_camera(alpha)); }
        }
        let vision = g.world.vision[view.seat.index()];
        let eye_vision = vision.worn();
        // The display shows what the camera sees, whatever the helmet does.
        // The pilot's small picture is thermal unless the gunner chose
        // otherwise: what matters stands out in it.
        let feed_vision = match (view.seat, g.world.vision[Seat::Gunner.index()]) {
            (Seat::Gunner, _) => vision,
            (Seat::Pilot, Vision::Day) => Vision::Flir,
            (Seat::Pilot, chosen) => chosen,
        };
        let (crew, sight) = if full { (0, 0b11) } else { (if through { 0 } else { 0b11 }, if feed { 0b100 } else { 0 }) };
        let flir = if eye_vision.thermal() && !full { 0b11 } else { 0 } | if feed_vision.thermal() { sight } else { 0 };
        let mut watch = rig::Watch { flir, sight, live: feed.then_some(view.seat), kick: self.game.kick, through: if through { 0b11 } else { 0 }, ..Default::default() };
        watch.seats[view.seat.index()] = crew;
        watch.hover[0] = view.hover;
        watch.glass[0] = view.glass.map(|(side, at)| (view.seat, side, at));
        // A closed hand is on the control it holds, not in the air.
        let flying = g.world.flying == Some(view.seat);
        watch.holds = [self.holds[0].is_some() && flying, self.holds[1].is_some() && flying];
        watch.curl = self.curl;
        for i in 0..2 {
            // The gunner's hand that fires or is closed is on the sight's grip.
            if let Some(grip) = cockpit.find(Seat::Gunner, "ort").filter(|_| i == 1 && self.gunning && self.grabs[1].is_none() && (self.firing || self.holds[1].is_some())) {
                watch.fists[1] = Some(Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.12), Vec3::from(cockpit.switches[grip].at)));
                continue;
            }
            if self.looks[i].on { watch.controllers[i] = self.grips[i]; continue; }
            let (Some(tip), false) = (self.tips[i], watch.holds[i]) else { continue };
            let at = Vec3::from(tip.translation);
            let palm = self.grips[i].map(|p| p * fist());
            match (self.grabs[i], self.grips[i]) {
                (Some(Grab::Lever { switch, .. }), _) => watch.fists[i] = Some(hands::round_lever(&g.world, switch)),
                (Some(Grab::Paper { from }), Some(now)) => { watch.fists[i] = palm; watch.paper = Some((view.seat, now * from.inverse())); }
                _ => {
                    // The finger rests on the panel, it does not go through.
                    watch.hands[i] = Some(Affine3A::from_translation(hands::rest(&g.world, view.seat, at)) * tip);
                }
            }
        }
        // The switch a hand is at says its name at once, and how it works to
        // who stays on it.
        let on = view.hover.or_else(|| self.fingers.iter().find_map(|f| f.on())).filter(|_| !full && !g.menu.is_open());
        if on != self.pointed.0 { self.pointed = (on, 0.0); }
        self.pointed.1 += dt;
        watch.tip = on.map(|i| (view.seat, i, self.pointed.1 > TIP_AFTER));
        let mut frame = app::Frame::new(gpu, &mut self.renderer, size, dt, alpha);
        let mut draw = self.game.draw_scene(&mut frame, &cams, watch)?;
        draw.light.view_looks = (0..cams.len()).map(|i| look(if i < 2 && !full { eye_vision } else { feed_vision })).collect();

        if self.renderer.is_none() { self.warming = 3; return Ok(warp_xr::FrameOutput { color: None, hud: loading_screen(self.loading.elapsed().as_secs_f32()), hud_at: self.panel }); }
        // Made while loading in the headset; pictures and benches build their world otherwise.
        if let Some(renderer) = &mut self.renderer { renderer.set_edge_shading(gpu, edge_degrees()); }
        let mut clock = crate::timing::Clock::start();
        // The HUD's quad: the menu in the room, the camera's symbols on its
        // picture, or flight data in the windscreen.
        let mut hud = HudDrawList::new(HUD_SIZE);
        let g = &self.game;
        let view = &g.views[0];
        let armed = view.seat == Seat::Gunner && g.world.flying != Some(Seat::Gunner) && g.world.systems.ac() && !g.world.crashed
            && (self.gunning || g.world.locked().is_some() || g.world.systems.master_arm && g.world.systems.gun);
        // Straight into the eyes' images, or side by side in one picture.
        let direct = targets.filter(|_| !full);
        let slot = |eye: usize| if direct.is_some() { 0 } else { eye };
        let mut marks = [0; 2].map(|_| HudDrawList::new([size[0] * (1 + slot(1) as u32), size[1]]));
        let hud_at = if g.menu.is_open() {
            g.draw_menu(&mut hud);
            self.panel
        } else if full {
            // The symbols lie on what the camera's picture shows.
            let tan = SIGHT_RECT.3 as f32 * 0.5 / PER_TANGENT;
            let fov_y = 2.0 * (self.follow(alpha) * tan).atan();
            let middle = (cams[0].0.pos + cams[1].0.pos) * 0.5;
            let up = cams[0].1;
            let towards = cams[0].0.target - cams[0].0.pos;
            g.hud(&mut hud, SIGHT_RECT, view, &Camera { pos: middle, target: middle + towards, fov_y, ..cams[0].0 }, up, alpha, super::Layer::Flat);
            // What marks a place, as deep as the place is to these two cameras.
            for i in 0..2 {
                let Some((from, to, _)) = shown[i] else { continue };
                let extent = [SIGHT_RECT.2, SIGHT_RECT.3].map(|v| (v as f32 / PER_TANGENT * px[1]) as u32);
                let corner = [0, 1].map(|a| (to[a] + window[a] / 2).saturating_sub(from[a] + extent[a] / 2));
                let cam = Camera { fov_y, ..cams[i].0 };
                g.hud(&mut marks[i], (corner[0] + i as u32 * size[0], corner[1], extent[0], extent[1]), view, &cam, up, alpha, super::Layer::Marks(cam.pos - middle, px[0] / px[1], [(i as u32 * size[0]) as f32, 0.0, size[0] as f32, size[1] as f32]));
            }
            Some(wide(Quad::seen_from(t.head, Vec3::NEG_Z, SIGHT_FAR)))
        } else if armed {
            // How far the gunner can turn, and messages. The marks and the cross
            // are drawn into each eye's picture (`marks`).
            let clip = [0.0, 0.0, HUD_SIZE[0] as f32, HUD_SIZE[1] as f32];
            let c = [HUD_SIZE[0] as f32 * 0.5, HUD_SIZE[1] as f32 * 0.5];
            // How the gun stands, only for who holds its grip: the display has it too.
            if self.gunning { super::regard_mark(&mut hud, &g.world, [c[0], c[1] * 1.72], 85.0, 1.0, clip); }
            super::car_bar(&mut hud, &g.world, [c[0], c[1] * 0.5], 1.0, clip);
            g.banner(&mut hud, [c[0], c[1] * if g.verdict().is_some() { 0.75 } else { 0.62 }], 1.0, clip);
            for (i, (list, e)) in marks.iter_mut().zip(&eyes).enumerate() { self.gunner_marks(list, e, slot(i), head, size, alpha); }
            Some(Quad::seen_from(t.head, Vec3::NEG_Z, SIGHT_FAR))
        } else {
            for (i, (list, e)) in marks.iter_mut().zip(&eyes).enumerate() { self.glass_marks(list, e, slot(i), head, size, alpha); }
            // The flight data is fixed in the windscreen, wherever they look.
            let off = self.gaze.dot(GLASS_AHEAD.normalize());
            self.aside = off < GLASS_LEFT[self.aside as usize];
            if self.aside {
                let (middle, clip) = ([HUD_SIZE[0] as f32 * 0.5, HUD_SIZE[1] as f32 * 0.5], [0.0, 0.0, HUD_SIZE[0] as f32, HUD_SIZE[1] as f32]);
                super::pull_up(&mut hud, &g.world, [middle[0], middle[1] - 175.0], 34.0, clip);
                g.banner(&mut hud, [middle[0], middle[1] * if g.verdict().is_some() { 0.75 } else { 0.62 }], 1.0, clip);
                Some(wide(Quad::seen_from(t.head, Vec3::NEG_Z, GLASS_FAR)))
            } else {
                let (_, rotation, _) = seat.to_scale_rotation_translation();
                let quad = wide(Quad::seen_from(Pose { position: seat.translation.into(), orientation: rotation }, GLASS_AHEAD, GLASS_FAR));
                self.glass(&mut hud, &quad, head.position);
                let mut room = wide(Quad::seen_from(Pose::default(), GLASS_AHEAD, GLASS_FAR));
                room.pose = self.space.in_room(room.pose);
                Some(room)
            }
        };
        // On the controllers over everything, as deep as they are.
        let craft = rig::aircraft(&g.world, alpha);
        for i in (0..2).filter(|&i| self.looks[i].on && !full && !g.menu.is_open()) {
            let Some(grip) = self.grips[i] else { continue };
            for (n, (list, e)) in marks.iter_mut().zip(&eyes).enumerate() {
                let clip = [(slot(n) as u32 * size[0]) as f32, 0.0, size[0] as f32, size[1] as f32];
                buttons::labels(list, &g.world, view.seat, i, craft * grip, head.orientation, self.keys.0, self.keys.1[i], into_eye(e, slot(n), size), clip);
            }
        }
        hud.optics.clear();
        clock.lap("HUD");

        let renderer = self.renderer.as_ref().ok_or("no renderer")?;
        if let Some(p) = &mut self.passes { p.collect(gpu, renderer); }
        renderer.set_camera_up_axes(&cams.iter().map(|c| c.1).collect::<Vec<_>>());
        renderer.set_camera_projections(&if full { [0, 1].map(|i| {
            // The part of the picture this eye sees, turned with the head as `follow` has it.
            let (from, _, extent) = shown[i].unwrap_or(([0; 2], [0; 2], window));
            let side = |axis: usize, at: u32| ((at as f32 - window[axis] as f32 * 0.5) / px[axis] * self.follow(alpha)).atan();
            warp_xr::projection([side(0, from[0]), side(0, from[0] + extent[0]), -side(1, from[1]), -side(1, from[1] + extent[1])], cams[i].0.near)
        }) } else { eyes.map(Eye::projection) });
        let mut rects: Vec<render::ViewRect> = if full { (0..2).map(|i| { let [w, h] = shown[i].map_or(window, |s| s.2); render::ViewRect { cam: cams[i].0, x: i as u32 * size[0], y: 0, w: w.min(size[0]), h: h.min(size[1]) } }).collect() } else { eye_rects(eyes.iter().map(|e| e.camera()), size) };
        if feed { rects.push(feed_rect(cams[2].0, size)); }
        renderer.set_live_screen_overlay(feed.then(|| self.game.screen_hud(&cams[2].0, cams[2].1, alpha)));
        // Shadows and sky light gathered round one point for every view (the
        // ground below the aircraft, as terrain_fly does), so that the sun is
        // drawn once and not for each eye.
        let p = seat.translation;
        renderer.set_lighting_focus(&vec![Vec3::new(p.x, self.game.fly.ground(p.x, p.z).min(p.y), p.z); rects.len()])?;
        if let Some(targets) = direct {
            self.triangles = renderer.try_render_eye_targets(gpu, &rects, &draw.light, targets)?.triangles;
            lay_marks(gpu, &mut self.marks, &marks, targets)?;
            self.drawn = true;
            return Ok(warp_xr::FrameOutput { color: None, hud, hud_at });
        }
        // The gunner's two ways of looking share one size: changing costs a frame.
        let beside = full || feed || display.is_some();
        let scene_w = size[0] * 2 + if beside { FEED[0] } else { 0 };
        if self.scene.as_ref().is_none_or(|s| s.width() != scene_w || s.height() != size[1]) {
            // As `Renderer::output_texture`, and to draw the marks on.
            let usage = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT;
            self.scene = Some(gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("scene of both eyes"), size: wgpu::Extent3d { width: scene_w, height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage, view_formats: &[] }));
        }
        let scene = self.scene.as_ref().unwrap();
        renderer.try_render_into(gpu, &rects, &draw.light, scene)?;
        if !beside { lay_marks(gpu, &mut self.marks, &marks, &[scene])?; return Ok(warp_xr::FrameOutput { color: Some(scene.clone()), hud, hud_at }); }
        // Both eyes next to each other: without the display's picture beside
        // them, or with the camera's picture laid into black.
        let window_only = full;
        let target = if window_only { &mut self.sight } else { &mut self.output };
        if target.as_ref().is_none_or(|o| o.width() != size[0] * 2 || o.height() != size[1]) {
            let usage = wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT;
            *target = Some(gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("both eyes"), size: wgpu::Extent3d { width: size[0] * 2, height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: scene.format(), usage, view_formats: &[] }));
        }
        let output = target.as_ref().unwrap();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        let copy = |enc: &mut wgpu::CommandEncoder, from: [u32; 2], to: [u32; 2], extent: [u32; 2]| {
            enc.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo { texture: scene, mip_level: 0, origin: wgpu::Origin3d { x: from[0], y: from[1], z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyTextureInfo { texture: output, mip_level: 0, origin: wgpu::Origin3d { x: to[0], y: to[1], z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::Extent3d { width: extent[0], height: extent[1], depth_or_array_layers: 1 });
        };
        if window_only {
            // The window was larger a moment ago: black round it again.
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sight border"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &output.create_view(&Default::default()), resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            for (i, s) in shown.iter().enumerate() {
                if let Some((_, to, extent)) = *s { copy(&mut enc, [i as u32 * size[0], 0], [i as u32 * size[0] + to[0], to[1]], extent); }
            }
        } else {
            copy(&mut enc, [0, 0], [0, 0], [size[0] * 2, size[1]]);
        }
        gpu.submit([enc.finish()]);
        lay_marks(gpu, &mut self.marks, &marks, &[output])?;
        Ok(warp_xr::FrameOutput { color: Some(output.clone()), hud, hud_at })
    }
}

/// The camera's picture in pixels at this zoom, from more than an eye of
/// `size` sees on any side at the widest to `window`, so that the black round
/// it closes in and does not appear at once.
fn window_at(zoom: f32, size: [u32; 2], window: [u32; 2]) -> [u32; 2] {
    let t = (zoom / FRAMED).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    [0, 1].map(|i| { let all = size[i] as f32 * 1.3; (all + (window[i] as f32 - all) * t) as u32 & !1 })
}

/// Where a `window` of pixels straight ahead of the head, far away
/// ([`SIGHT_FAR`]), lands in an eye's image: what to copy from it, to where, and how
/// much. What falls outside the eye is cut off.
fn place_window(head: Pose, eye: &Eye, size: [u32; 2], window: [u32; 2]) -> Option<([u32; 2], [u32; 2], [u32; 2])> {
    let d = eye.pose.orientation.inverse() * (head.position + head.orientation * Vec3::NEG_Z * SIGHT_FAR - eye.pose.position);
    if d.z >= -0.1 { return None; }
    let (centre, px) = eye_axes(eye.fov, size);
    let middle = [centre[0] + d.x / -d.z * px[0], centre[1] - d.y / -d.z * px[1]];
    let mut out = ([0; 2], [0; 2], [0; 2]);
    for i in 0..2 {
        let start = (middle[i] - window[i] as f32 * 0.5).round() as i32;
        let end = (start + window[i] as i32).min(size[i] as i32);
        let from = start.max(0);
        if end <= from { return None; }
        out.0[i] = (from - start) as u32;
        out.1[i] = from as u32;
        out.2[i] = (end - from) as u32;
    }
    Some(out)
}

/// The lightest vegetation tier, unless `KERN_VEGETATION_QUALITY` names one:
/// two eyes pay for every tree twice, and beside the pad it saves 2 of 12.7 ms
/// (RTX 5070 Ti) for a picture that looks the same.
fn lighter_trees() {
    if std::env::var_os("KERN_VEGETATION_QUALITY").is_none() { render::vegetation_quality::set(render::vegetation_quality::Tier::Low); }
}

/// `rotorwash --vr`: play in the PC's headset until its session ends.
/// `RW_XR_SCALE` (default 0.73) scales the runtime's recommended eye size;
/// `RW_XR_UPSCALE` draws fewer pixels and reconstructs them (`temporal-quality`).
#[cfg(not(target_os = "android"))]
pub fn run(mut game: Rotorwash) -> Result<(), String> {
    crate::timing::watch();
    let _awake = app::awake::keep_screen_on();
    app::awake::go_first();
    lighter_trees();
    if let Ok(mode) = std::env::var("RW_XR_UPSCALE") { game.fly.upscale = mode.parse()?; }
    let scale = std::env::var("RW_XR_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(0.73);
    let mut vr = VrGame::new(game);
    vr.passes = Some(PassTimes::default());
    warp_xr::run_desktop(vr, scale)
}

/// What one `--vr-bench` run draws: eye size and reconstruction, written
/// `1728x1824` or `1728x1824:temporal-quality`.
struct BenchRun { eye: [u32; 2], mode: render::upscale::UpscaleMode }

impl std::str::FromStr for BenchRun {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let (size, mode) = s.split_once(':').unwrap_or((s, "native"));
        let (w, h) = size.split_once('x').ok_or_else(|| format!("{s}: WIDTHxHEIGHT[:MODE]"))?;
        let side = |v: &str| v.parse::<u32>().ok().filter(|v| *v >= 64).ok_or_else(|| format!("{s}: bad eye size"));
        Ok(Self { eye: [side(w)?, side(h)?], mode: mode.parse()? })
    }
}

/// `--vr-bench RUNS --frames N`: the headset's frame without a headset, for
/// every run in the comma separated list, from the seat and place `--do` set
/// up. The head sweeps round the cockpit so culling and history see motion.
/// One JSON line per run: CPU wall time of the whole frame call and the GPU's
/// measured passes, apart. Leaves out the runtime's compositor and streaming.
pub fn bench(game: Rotorwash, runs: &str, frames: usize) -> Result<(), String> {
    let _awake = app::awake::keep_screen_on();
    app::awake::go_first();
    use warp_xr::Game as _;
    let runs = runs.split(',').map(str::parse).collect::<Result<Vec<BenchRun>, _>>()?;
    lighter_trees();
    let gpu = render::Gpu::new()?;
    let mut vr = VrGame::new(game);
    const WARMUP: usize = 120;
    let fov = [-0.85, 0.75, 0.80, -0.85];
    let tracking = |i: usize| {
        let t = i as f32 / 90.0;
        let orientation = Quat::from_rotation_y((t * 0.9).sin() * 0.6) * Quat::from_rotation_x((t * 0.6).sin() * 0.25 - 0.1);
        let head = Pose { position: Vec3::new((t * 1.3).sin() * 0.03, 1.2, 0.0), orientation };
        let eyes = [-0.032, 0.032].map(|x| Eye { pose: Pose { position: head.position + orientation * Vec3::X * x, ..head }, fov });
        Tracking { eyes, head, aim: None, left_aim: None, hands: [None; 2], squeeze: [0.0; 2], controls: Default::default(), turn: 0.0, focused: true, recentered: false }
    };
    // Build the scene and let the forest and shadows stream in.
    let started = std::time::Instant::now();
    let mut images = eye_images(&gpu, runs[0].eye);
    let mut frame = |vr: &mut VrGame, i: usize, size: [u32; 2]| {
        if images.as_ref().is_some_and(|e| [e[0].width(), e[0].height()] != size) { images = eye_images(&gpu, size); }
        vr.frame(&gpu, &tracking(i), size, 1.0 / 90.0, images.as_ref().map(|e| e.each_ref()).as_ref().map(|e| &e[..])).map(|_| vr.renderer.is_some())
    };
    while !frame(&mut vr, 0, runs[0].eye)? {
        if started.elapsed().as_secs() > 600 { return Err("the scene did not build in ten minutes".into()); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for run in &runs {
        // Every run flies the same stretch of the head's sweep.
        vr.game.fly.upscale = run.mode;
        let (mut cpu, mut whole, mut passes) = (Vec::new(), Vec::new(), std::collections::BTreeMap::<&'static str, Vec<f64>>::new());
        let (mut busy, mut late) = (Vec::new(), 0);
        let mut systems = std::collections::BTreeMap::<&'static str, Vec<f64>>::new();
        for i in 0..WARMUP + frames {
            if let Some(r) = vr.renderer.as_ref() {
                r.set_gpu_profile_frame_id(i as u64);
                if i == 0 { r.set_async_gpu_profiling(&gpu, true)?; }
            }
            let start = std::time::Instant::now();
            frame(&mut vr, i, run.eye)?;
            let encoded = start.elapsed().as_secs_f64() * 1000.0;
            gpu.wait();
            let done = start.elapsed().as_secs_f64() * 1000.0;
            let drain = vr.renderer.as_ref().ok_or("the renderer went away")?.drain_gpu_profiles(&gpu);
            let spent = crate::timing::take();
            if i < WARMUP { continue; }
            for (name, ms) in &spent { systems.entry(name).or_default().push(*ms); }
            if i == WARMUP { let _ = vr.renderer.as_ref().and_then(|r| r.cpu_spans()); }
            cpu.push(encoded);
            whole.push(done);
            if encoded > 1000.0 / 90.0 { late += 1; }
            for sample in drain.samples.iter().filter(|s| s.frame_id >= WARMUP as u64) {
                busy.push(sample.covered_union_ms);
                for (name, ms) in &sample.gpu_ms { passes.entry(name).or_default().push(*ms); }
            }
        }
        let status = vr.renderer.as_ref().unwrap().upscale_status();
        let mut top: Vec<_> = passes.iter().map(|(n, v)| (*n, (v.iter().sum::<f64>() / v.len() as f64 * 100.0).round() / 100.0)).collect();
        top.sort_by(|a, b| b.1.total_cmp(&a.1));
        println!("{}", serde_json::json!({ "vr_bench": run.eye, "mode": status.mode.as_str(),
            "input": status.views.first().map(|v| [v.input[0], v.input[1]]),
            "seat": format!("{:?}", vr.game.views[0].seat), "frames": frames, "gpu": gpu.info.name,
            "cpu_ms": app::profile::distribution(&cpu), "cpu_frames_over_11_1_ms": late,
            "gpu_ms": app::profile::distribution(&busy), "serialized_ms": app::profile::distribution(&whole),
            // Where the frame call's time went, with KERN_CPU_SPANS=1.
            "cpu_span_mean_ms": vr.renderer.as_ref().and_then(|r| r.cpu_spans()).map(|(spans, _)| spans),
            // And the game's part of it per system, of the frames it ran in.
            "game_cpu_ms": systems.iter().map(|(name, ms)| (*name, app::profile::distribution(ms))).collect::<std::collections::BTreeMap<_, _>>(),
            "gpu_pass_mean_ms": top }));
    }
    Ok(())
}

/// Eye images as a headset's runtime hands them out, for headless frames of
/// the renderer that draws straight into them ([`render::frame::set_direct_eyes_srgb`]).
fn eye_images(gpu: &render::Gpu, size: [u32; 2]) -> Option<[wgpu::Texture; 2]> {
    render::frame::direct_eyes_srgb().then(|| [0; 2].map(|_| gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("eye"), size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8UnormSrgb, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST, view_formats: &[] })))
}

/// From this angle off the lens' axis the landscape is shaded a block of 2 x 2
/// pixels at a time; `RW_EDGE` in degrees for a comparison, 0 for never.
fn edge_degrees() -> Option<f32> {
    Some(std::env::var("RW_EDGE").ok().and_then(|v| v.parse().ok()).unwrap_or(40.0)).filter(|d| *d > 0.0)
}

/// Headless stereo check on the desktop GPU: two eyes from the pilot's or
/// gunner's seat (`--do` has set the scene up), side by side. Not a headset test.
/// `pose` turns the head once the world is there (yaw, pitch and roll, degrees),
/// and holds the left stick that far forward and the right grip if the last isn't 0.
pub fn shot(game: Rotorwash, path: &str, eye: u32, frames: usize, pose: [f32; 5]) -> Result<(), String> {
    use warp_xr::Game as _;
    lighter_trees();
    let gpu = render::Gpu::new()?;
    let mut vr = VrGame::new(game);
    let head = Pose { position: Vec3::new(0.0, 1.2, 0.0), orientation: Quat::IDENTITY };
    let fov = [-0.85, 0.75, 0.80, -0.85];
    let eyes = [-0.032, 0.032].map(|x| Eye { pose: Pose { position: head.position + Vec3::X * x, ..head }, fov });
    // The right hand forward and down, pointing at the panel.
    let aim = Pose { position: head.position + Vec3::new(0.18, -0.35, -0.25), orientation: Quat::from_rotation_x(-0.35) };
    let mut tracking = Tracking { eyes, head, aim: Some(aim), left_aim: None, hands: [None, Some(Pose { orientation: Quat::from_rotation_x(0.7), ..aim })], squeeze: [0.0; 2], controls: Default::default(), turn: 0.0, focused: true, recentered: false };
    let mut out = None;
    let images = eye_images(&gpu, [eye, eye]);
    let mut quad = None;
    let mut shown = 0;
    // A software GPU takes minutes to build the scene.
    let started = std::time::Instant::now();
    while started.elapsed().as_secs() < 600 {
        let output = vr.frame(&gpu, &tracking, [eye, eye], 1.0 / 90.0, images.as_ref().map(|e| e.each_ref()).as_ref().map(|e| &e[..]))?;
        quad = Some((output.hud, output.hud_at.unwrap_or(Quad::locked(head))));
        out = output.color.or_else(|| images.as_ref().filter(|_| vr.drawn).map(|e| e[0].clone()));
        tracking.recentered = false;
        if out.is_some() && shown == 0 {
            let [yaw, pitch, roll, stick, grip] = pose;
            let turned = Quat::from_euler(glam::EulerRot::YXZ, -yaw.to_radians(), pitch.to_radians(), -roll.to_radians());
            tracking.head.orientation = turned;
            for (e, x) in tracking.eyes.iter_mut().zip([-0.032, 0.032]) { e.pose = Pose { position: head.position + turned * (Vec3::X * x), orientation: turned }; }
            tracking.controls.mv[1] = stick;
            // 2: both hands up before the eyes, to see their buttons.
            if grip == 2.0 { for l in &mut vr.looks { l.on = true; } tracking.hands = [-0.11, 0.11].map(|x| Some(Pose { position: head.position + turned * Vec3::new(x, -0.03, -0.27), orientation: turned * Quat::from_rotation_x(1.0) })); }
            else if grip != 0.0 { tracking.controls.held.0 |= Buttons::RIGHT_SHOULDER; }
        }
        if out.is_some() { shown += 1; if shown >= frames.max(1) { break; } } else { std::thread::sleep(std::time::Duration::from_millis(50)); }
    }
    let tex = out.ok_or("no picture")?;
    let mut pixels = match images.as_ref().filter(|_| vr.drawn) {
        None => gpu.read_rgba8(&tex),
        Some(eyes) => {
            let eyes = eyes.each_ref().map(|e| gpu.read_rgba8(e));
            let row = eye as usize * 4;
            (0..eye as usize).flat_map(|y| eyes.iter().flat_map(move |e| e[y * row..(y + 1) * row].iter().copied())).collect()
        }
    };
    if let Some((hud, quad)) = &quad { composite(&gpu, &mut pixels, [eye, eye], &tracking.eyes, hud, quad)?; }
    render::write_png(std::path::Path::new(path), eye * 2, eye, &pixels)?;
    eprintln!("vr shot {path}: {}x{}, {} ground patches at x{:.2}, {} triangles straight into the eyes, seat {:?}, hover {:?}", eye * 2, eye, vr.game.fly.stats.patches, vr.game.fly.stats.lod_scale, vr.triangles, vr.game.views[0].seat, vr.game.views[0].hover.map(|i| vr.game.world.cockpit.switches[i].id.clone()));
    Ok(())
}

/// What the runtime's compositor does with the HUD's quad, for pictures:
/// lay it over both eyes' pixels where it hangs.
fn composite(gpu: &render::Gpu, pixels: &mut [u8], size: [u32; 2], eyes: &[Eye; 2], hud: &HudDrawList, quad: &Quad) -> Result<(), String> {
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("HUD picture"), size: wgpu::Extent3d { width: HUD_SIZE[0], height: HUD_SIZE[1], depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
    warp_xr::draw_hud(gpu, &mut render::hud::HudRenderer::new(gpu, format)?, hud, &target)?;
    let image = gpu.read_rgba8(&target);
    let linear = |v: u8| (v as f32 / 255.0).powf(2.2);
    for (i, e) in eyes.iter().enumerate() {
        let (centre, px) = eye_axes(e.fov, size);
        for y in 0..size[1] { for x in 0..size[0] {
            let ray = e.pose.orientation * Vec3::new((x as f32 + 0.5 - centre[0]) / px[0], (centre[1] - y as f32 - 0.5) / px[1], -1.0);
            let Some([u, v]) = quad.cross(e.pose.position, ray) else { continue };
            if u < 0.0 || v < 0.0 || u >= HUD_SIZE[0] as f32 || v >= HUD_SIZE[1] as f32 { continue; }
            let from = (v as usize * HUD_SIZE[0] as usize + u as usize) * 4;
            let to = (y as usize * size[0] as usize * 2 + i * size[0] as usize + x as usize) * 4;
            let over = 1.0 - image[from + 3] as f32 / 255.0;
            for c in 0..3 { pixels[to + c] = ((linear(image[from + c]) + linear(pixels[to + c]) * over).min(1.0).powf(1.0 / 2.2) * 255.0) as u8; }
        } }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_puts_the_headset_on_late_sits_in_the_seat() {
        let pose = |y: f32, yaw: f32| {
            let head = Pose { position: Vec3::new(0.0, y, 0.0), orientation: Quat::from_rotation_y(yaw) };
            Tracking { eyes: [Eye { pose: head, fov: [-0.8, 0.8, 0.8, -0.8] }; 2], head, aim: None, left_aim: None, hands: [None; 2], squeeze: [0.0; 2], controls: Default::default(), turn: 0.0, focused: true, recentered: false }
        };
        let (mut space, mut seating, dt) = (PlaySpace::new(0.0), Seating::default(), 1.0 / 90.0);
        // In the lap, then lifted, then worn; loaded somewhere on the way.
        for k in 0..200 {
            let t = pose((0.4 + k as f32 * 0.01).min(1.3), 0.3);
            space.update(&t);
            seating.update(&mut space, &t, k > 60, dt);
        }
        let worn = pose(1.3, 0.3).head;
        assert!(seating.done && space.away(worn).length() < 0.02 && space.heading(worn).abs() < 1e-3);
        // Bending down or looking aside does not move the seat.
        let aside = pose(1.1, 0.8);
        for _ in 0..90 { space.update(&aside); assert!(!seating.update(&mut space, &aside, true, dt)); }
    }

    #[test]
    fn the_black_round_the_sight_closes_in() {
        let (size, window) = ([1700, 1800], [1200, 900]);
        assert_eq!((window_at(0.0, size, window), window_at(1.0, size, window)), ([2210, 2340], window));
        let heights: Vec<_> = (0..=60).map(|k| window_at(k as f32 * 0.01, size, window)[1]).collect();
        assert!(heights.windows(2).all(|p| p[1] <= p[0] && p[0] - p[1] < 56), "{heights:?}");
    }

    #[test]
    fn the_cameras_picture_meets_its_symbols_in_both_eyes() {
        let head = Pose { position: Vec3::new(0.0, 1.2, 0.0), orientation: Quat::from_rotation_y(0.3) };
        let eyes = [-0.032, 0.032].map(|x| Eye { pose: Pose { position: head.position + head.orientation * Vec3::X * x, ..head }, fov: [-0.85, 0.75, 0.80, -0.85] });
        let (size, window) = ([1700, 1800], [1200, 900]);
        for e in &eyes {
            let (from, to, extent) = place_window(head, e, size, window).unwrap();
            assert_eq!((from, extent), ([0, 0], window));
            // The picture's middle and the symbols' middle are one place.
            let (centre, px) = eye_axes(e.fov, size);
            let ray = e.pose.orientation * Vec3::new((to[0] as f32 + 600.0 - centre[0]) / px[0], (centre[1] - to[1] as f32 - 450.0) / px[1], -1.0);
            let [u, v] = Quad::seen_from(head, Vec3::NEG_Z, SIGHT_FAR).cross(e.pose.position, ray).unwrap();
            assert!((u - 640.0).abs() < 1.0 && (v - 360.0).abs() < 1.0, "{u} {v}");
        }
        // Wider than the eye sees: cut, not squeezed or shifted.
        let (from, to, extent) = place_window(head, &eyes[0], size, [3000, 900]).unwrap();
        assert!(from[0] > 0 && to[0] == 0 && extent[0] == 1700);
    }

    #[test]
    fn the_picture_goes_on_past_the_sights_limits() {
        let top = rotorwash::ELEVATION_LIMITS.1;
        // The head looks 0.3 past the top, and back.
        let (to, rest) = past_limits(Vec2::new(0.0, top - 0.1), Vec2::new(0.0, 0.4), Vec2::ZERO);
        assert!((to.y - top).abs() < 1e-5 && (rest.y - 0.3).abs() < 1e-5, "{to} {rest}");
        let (to, rest) = past_limits(to, rest - Vec2::Y * 0.4, Vec2::ZERO);
        assert!((to.y - top + 0.1).abs() < 1e-5 && rest == Vec2::ZERO, "{to} {rest}");
        // The stick stops at the limit.
        assert_eq!(past_limits(Vec2::new(0.0, top), Vec2::ZERO, Vec2::Y).1, Vec2::ZERO);
    }

    #[test]
    fn a_held_stick_follows_the_wrist_from_where_the_hand_closed() {
        // However the hand was turned when it closed, that is the centre.
        let from = Pose { position: Vec3::new(0.2, 0.9, -0.3), orientation: Quat::from_euler(glam::EulerRot::YXZ, 0.4, -0.7, 0.3) };
        let held = |turn: Quat, up: f32| Hold { from, now: Pose { position: from.position + Vec3::Y * up, orientation: turn * from.orientation } };
        assert_eq!(held(Quat::IDENTITY, 0.0).stick(), [0.0; 3]);
        // The top of the hand away from you: the nose goes down.
        let [x, y, twist] = held(Quat::from_rotation_x(-0.2), 0.0).stick();
        assert!(y > 0.05 && y < 0.25 && x.abs() < 1e-3 && twist == 0.0, "{x} {y} {twist}");
        let [x, ..] = held(Quat::from_rotation_z(-0.2), 0.0).stick();
        assert!(x > 0.05, "leaning right rolls right: {x}");
        let [.., twist] = held(Quat::from_rotation_y(-0.5), 0.0).stick();
        assert!(twist > 0.05, "twisting right turns right: {twist}");
        assert!(held(Quat::IDENTITY, 0.08).power() > 0.1 && held(Quat::IDENTITY, -0.08).power() < -0.1);
        // Never the thumbstick's whole speed.
        assert!(held(Quat::from_rotation_x(-1.5), 0.0).stick()[1] <= 0.81);
    }

    #[test]
    fn the_short_way_round_behind_the_tail() {
        assert!((turn(Vec2::new(3.1, 0.0), Vec2::new(-3.1, 0.1)) - Vec2::new(0.0832, 0.1)).length() < 1e-3);
    }
}
