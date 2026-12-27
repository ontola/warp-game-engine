//! Chopper Duo: a two-seat attack helicopter for a pilot and a gunner.
//!
//! The crew powers the aircraft up switch by switch, one of them takes the
//! flight controls, and they fly a route to an objective where the gunner
//! works the nose gun. Deterministic fixed ticks ([`TICK_HZ`]); the app feeds
//! one [`SeatInput`] per seat and draws [`World`].
pub mod ruin;
pub mod city;
pub mod seeker;
pub mod timber;
pub mod escort;
pub mod lesson;
pub mod exfil;
pub mod glass;
pub mod hydra;
pub mod spotting;
pub mod traffic;
pub mod trees;
pub mod village;
pub mod cockpit;
pub mod flight;
pub mod mission;
pub mod systems;
pub mod column;
pub mod crew;

use cockpit::{Cockpit, Kind, Seat};
use flight::{Airframe, Body, Controls, Drive, Ground};
use glam::{Vec2, Vec3};
use mission::{Phase, Plan, Progress, TargetKind};
use serde::Serialize;
use systems::{EngineState, Lever, Systems};

pub const TICK_HZ: f32 = 120.0;
pub const SUBSTEPS: usize = 4;
pub const COCKPIT_SOURCE: &str = include_str!("../../data/cockpit.luau");
pub const MISSION_SOURCE: &str = include_str!("../../data/mission.luau");

/// A head that turns slower than this, radians a second, looks at something.
const RESTS: f32 = 0.5;

/// One crew member's input for a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeatInput {
    /// A switch pressed (forward / on) this tick.
    pub press: Option<usize>,
    /// A switch moved back (lever back, guard closed) this tick.
    pub back: Option<usize>,
    /// Cyclic deflection wanted, x right, y forward.
    pub cyclic: Vec2,
    /// Power stick: 0 hovers, up to 1 climbs, down to -1 sinks.
    pub collective: f32,
    pub pedals: f32,
    /// Take the controls, or hand them over (the cyclic grip does the same).
    pub take_controls: bool,
    /// Where the helmet looks, body frame (the gun follows the gunner's).
    pub look: Vec3,
    /// The gunner's gun, or what the pilot chose ([`hydra::Weapon`]).
    pub fire: bool,
    /// The gunner steers the line of sight by hand ([`Self::slew`]), not with
    /// the helmet, also while looking out with their own eyes.
    pub by_hand: bool,
    /// The gunner's eyes are on the camera's small display: the hand steers the
    /// camera as it does through the full picture, the helmet nothing.
    pub on_screen: bool,
    /// Sight slew, -1..1 per axis (x right, y up): moves the TADS line of
    /// sight while the gunner looks through it.
    pub slew: Vec2,
    /// Zoom the camera, -1 (out) to 1 (in), as long as it is held.
    pub zoom: f32,
    /// Lock the sight on the vehicle nearest its crosshair, else on the spot
    /// of ground it looks at, or let go of it.
    pub lock: bool,
    /// The pilot changes between Hellfires and rockets.
    pub weapon: bool,
    /// A display of theirs, by side, and what they touch on it.
    pub touch: Option<(usize, glass::Touch)>,
    /// Tags whom they look at, and the gunner otherwise the spot there
    /// ([`World::tag`]).
    pub point: bool,
    /// The computer sits there, not a person.
    pub computer: bool,
}

/// What steers the gun: the gunner's helmet or the nose sight (TADS).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Sight { #[default] Head, Tads }

/// How a crew member sees: daylight, image-intensified night vision, or
/// the thermal (FLIR) picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Vision { #[default] Day, Nvg, Flir, FlirBlack }
impl Vision {
    pub fn next(self) -> Self { match self { Vision::Day => Vision::Nvg, Vision::Nvg => Vision::Flir, Vision::Flir => Vision::FlirBlack, Vision::FlirBlack => Vision::Day } }
    /// The thermal camera's picture, warm things white or black.
    pub fn thermal(self) -> bool { matches!(self, Vision::Flir | Vision::FlirBlack) }
    /// What the eyes see of it: goggles are worn, the thermal picture is only
    /// on the sight.
    pub fn worn(self) -> Self { if self == Vision::Nvg { self } else { Vision::Day } }
    pub fn label(self) -> &'static str { match self { Vision::Day => "DAY", Vision::Nvg => "NVG", Vision::Flir => "FLIR WHT", Vision::FlirBlack => "FLIR BLK" } }
}

/// The TADS fields of view, vertical, radians: wide, medium, narrow, close.
/// The camera zooms through everything between them.
pub const TADS_FOV: [f32; 4] = [0.90, 0.30, 0.08, 0.02];
/// Its closest zoom, how many of those steps a second the stick held right over takes,
/// and a press of the switch; how fast it gets going (seconds).
pub const ZOOM_MAX: f32 = TADS_FOV.len() as f32 - 1.0;
const ZOOM_RATE: f32 = 1.7;
const ZOOM_GLIDE: f32 = 6.0;
const ZOOM_EASE: f32 = 0.09;

/// The field of view at a zoom of 0 (widest) to [`ZOOM_MAX`], every bit of the
/// way as much closer as the last.
pub fn field_of_view(zoom: f32) -> f32 {
    let i = (zoom.max(0.0) as usize).min(TADS_FOV.len() - 2);
    TADS_FOV[i] * (TADS_FOV[i + 1] / TADS_FOV[i]).powf((zoom - i as f32).clamp(0.0, 1.0))
}
/// How near the crosshair must be to lock on a vehicle: a share of the
/// picture's height, beside the vehicle's own half size in metres.
const LOCK_NEAR: f32 = 0.05;
const LOCK_SIZE: f32 = 2.5;
/// The nose sight under the chin, body frame (ahead of the gun).
pub const TADS: Vec3 = Vec3::new(0.0, -0.30 * flight::MODEL_SCALE, -2.62 * flight::MODEL_SCALE);
/// The turret's and the sight's limits: azimuth either side, elevation range.
pub const AZIMUTH_LIMIT: f32 = 1.9;
pub const ELEVATION_LIMITS: (f32, f32) = (-1.05, 0.45);

/// How fast the tracker swings the sight onto its target, radians a second.
const TRACK_RATE: f32 = 0.6;
/// From further off nobody sees the town's cars move.
const TRAFFIC_SEEN: f32 = 3500.0;
/// The laser's longest range, metres.
pub const LASER_REACH: f32 = 4000.0;
/// A crash faster than this, metres a second, nobody walks away from.
const FATAL: f32 = 10.0;
/// From this height on, metres, a broken aircraft falls before it is over.
const FALLS: f32 = 12.0;
/// No tree reaches a rotor this high above the ground, metres.
const TALLEST: f32 = 45.0;
/// How many seconds ahead the cockpit warns of the ground.
pub const WARN_AHEAD: f32 = 3.0;
/// Seconds without a hit before damage wears off, and how fast it does.
const MEND_AFTER: f32 = 5.0;
/// The damage at which an engine fails, and at which it is back.
const SHOT_UP: [f32; 2] = [0.55, 0.3];
const MEND: f32 = 0.04;

/// How far ahead of the car command warns, metres, and the seconds of
/// searching at the camp after which it gives the place of whoever is left.
const HEADS_UP: f32 = 650.0;
const SEARCH: f32 = 60.0;

/// Metres at which a shell of the gun still fells a man.
const MAN_REACH: f32 = 4.4;

/// How far along a ray the ground lies, within the laser's reach.
fn soil(from: Vec3, dir: Vec3, ground: &dyn Ground) -> Option<f32> {
    let below = |d: f32| { ground.holds(from + dir * d) };
    let step = 25.0;
    (1..=(LASER_REACH / step) as usize).map(|i| i as f32 * step).find(|&d| below(d)).map(|far| {
        let (mut a, mut b) = (far - step, far);
        for _ in 0..8 { let m = (a + b) * 0.5; if below(m) { b = m; } else { a = m; } }
        b
    })
}

pub fn clamp_sight(v: Vec2) -> Vec2 { Vec2::new(v.x.clamp(-AZIMUTH_LIMIT, AZIMUTH_LIMIT), v.y.clamp(ELEVATION_LIMITS.0, ELEVATION_LIMITS.1)) }

/// Azimuth and elevation of a body-frame direction.
pub fn angles(dir: Vec3) -> Vec2 {
    let d = if dir.length_squared() > 0.0 { dir.normalize() } else { Vec3::NEG_Z };
    Vec2::new(d.x.atan2(-d.z), d.y.clamp(-1.0, 1.0).asin())
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Event {
    /// Command about the column.
    Column { call: column::Call },
    Click { seat: usize, switch: usize },
    Refused { seat: usize, switch: usize },
    Shot { pos: Vec3 },
    Impact { pos: Vec3, hit: bool },
    Destroyed { target: usize },
    /// A vehicle is shot to a stop and burns ([`mission::Target::burning`]).
    Disabled { target: usize },
    /// The crew in `seat` has made out an enemy ([`spotting`]).
    Spotted { target: usize, seat: usize },
    /// The pilot points somebody out.
    Pointed { target: usize, seat: usize },
    /// The gunner tagged a spot on the ground.
    SpotTagged { pos: Vec3 },
    /// A man goes down (`Destroyed` follows) by a burst at `from`: from a knock
    /// at the edge of its reach (0) to a direct hit (1 and more).
    Felled { target: usize, from: Vec3, force: f32 },
    EnemyShot { target: usize },
    /// A Hellfire leaves the wing, and bursts.
    Launch { pos: Vec3 },
    Burst { pos: Vec3 },
    /// A rocket of the enemy, the same.
    Rocket { pos: Vec3 },
    RocketBurst { pos: Vec3 },
    /// Our team on the ground: what they say, and one of them shoots.
    Team(exfil::Say),
    TeamShot { pos: Vec3 },
    /// A round hit a trunk; and a tree falls, the top the way of `away`.
    Splinters { pos: Vec3 },
    Timber { foot: Vec3, away: Vec3, height: f32 },
    /// Somebody shot a missile at the aircraft; and it lost it.
    Incoming { pos: Vec3 },
    Shaken { pos: Vec3 },
    /// One of our own rockets leaves its pod.
    Hydra { pos: Vec3 },
    /// The pilot chose this weapon.
    /// A display was touched.
    Touched { seat: usize, side: usize },
    Armed { weapon: hydra::Weapon },
    /// The driver of the car on the radio.
    Call { call: escort::Call },
    /// Somebody who had nothing to do with it was hit.
    Civilian { pos: Vec3, fell: u32 },
    /// Somebody in the town set a car alight.
    Torched { pos: Vec3 },
    /// A car of the town's traffic was shot to a wreck.
    CarHit { pos: Vec3 },
    /// The soldiers shot one of the people.
    Murder { pos: Vec3 },
    /// It gets worse between the soldiers and the people; `first`: a shot of ours fell among them too early.
    Tension(city::Mood),
    HoldFire,
    Hit { pos: Vec3 },
    /// The blades chew through a tree, `bite` 0..1.
    Branches { pos: Vec3, bite: f32 },
    /// The blades or the hull along a wall.
    Scrape { pos: Vec3, hull: bool },
    Waypoint { index: usize },
    Crash,
    Complete,
    /// A step of the lesson has worked.
    Learnt,
    /// The new machine took over before it hit the ground.
    Caught,
}

/// A display page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Page { #[default] Eng, Tsd, Flt, Chk,
    /// The gunner's camera, for the pilot to watch along.
    Cam,
    /// What the aircraft carries, and which of it the pilot fires.
    Wpn }
impl Page {
    pub fn next(self) -> Self { match self { Page::Eng => Page::Tsd, Page::Tsd => Page::Flt, Page::Flt => Page::Chk, Page::Chk => Page::Cam, Page::Cam => Page::Wpn, Page::Wpn => Page::Eng } }
    pub fn named(s: &str) -> Self { match s { "tsd" => Page::Tsd, "flt" => Page::Flt, "chk" => Page::Chk, "cam" => Page::Cam, "wpn" => Page::Wpn, _ => Page::Eng } }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Mfd { pub page: Page, /// Map half-width in metres.
    pub range: f32 }

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Round { pub pos: Vec3, pub vel: Vec3, pub age: f32, pub enemy: bool,
    /// Of a cannon, not of a rifle or machine gun.
    pub heavy: bool }

/// A Hellfire on its way to a vehicle or a spot on the ground.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Missile { pub pos: Vec3, pub prev: Vec3, pub vel: Vec3, pub age: f32, pub target: Option<usize>, pub at: Vec3,
    /// It left without anything to fly to: the next tag calls it.
    pub free: bool }

pub const MISSILES: u32 = 16;
/// Seconds between two launches, the speed it burns up to and how fast that
/// goes, and how hard it turns (radians a second).
const LAUNCH_INTERVAL: f32 = 0.8;
const MISSILE_SPEED: f32 = 300.0;
const MISSILE_THRUST: f32 = 130.0;
const MISSILE_TURN: f32 = 2.4;
/// It goes off at the nearest it comes to what it flies to, within this.
const MISSILE_FUSE: f32 = 6.0;
/// Everything this near to where it bursts is gone.
const MISSILE_KILLS: f32 = 9.0;
/// Without a laser it takes the vehicle nearest the nose, within this angle.
const SEEKER: f32 = 0.2;
/// The launch rails under the stub wings, body frame, right side.
const RAIL: Vec3 = Vec3::new(1.9 * flight::MODEL_SCALE, -0.25 * flight::MODEL_SCALE, 0.1 * flight::MODEL_SCALE);

/// The gun turret under the nose, body frame.
pub const TURRET: Vec3 = Vec3::new(0.0, -0.48 * flight::MODEL_SCALE, -2.08 * flight::MODEL_SCALE);
pub const GUN_SPEED: f32 = 805.0;
const GUN_INTERVAL: f32 = 0.1;

/// What a switch looks like now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct SwitchLook {
    /// 0 off / back, 1 on; levers 0, 1, 2.
    pub position: f32,
    pub guard_open: bool,
    /// Its lamp is lit.
    pub lit: bool,
    /// Seconds since it was pressed (button travel).
    pub pressed: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct World {
    #[serde(skip)]
    pub frame: Airframe,
    pub body: Body,
    #[serde(skip)]
    pub prev: Body,
    /// Where it stands on its wheels. The springs under it never lie quite
    /// still, and what is drawn must ([`World::stands`]).
    #[serde(skip)]
    rest: Option<Body>,
    pub controls: Controls,
    pub systems: Systems,
    #[serde(skip)]
    pub cockpit: Cockpit,
    #[serde(skip)]
    pub guards: Vec<bool>,
    #[serde(skip)]
    pub since_press: Vec<f32>,
    /// The seat flying the aircraft.
    pub flying: Option<Seat>,
    pub mfd: [[Mfd; 2]; 2],
    pub plan: Plan,
    pub progress: Progress,
    /// Gun azimuth (positive right) and elevation, radians.
    pub turret: Vec2,
    #[serde(skip)]
    pub prev_turret: Vec2,
    /// Where either head points in the body frame, and a tick ago.
    pub heads: [Vec2; 2],
    pub prev_heads: [Vec2; 2],
    pub gun_cooldown: f32,
    /// The height the SAS keeps while the power stick is centred.
    pub held_height: Option<f32>,
    /// How far the centred power stick has risen from no power (0, on the
    /// wheels) to hover (1).
    pub centre: f32,
    /// What aims the gun, the TADS line of sight (azimuth, elevation) and
    /// its zoom, 0 to [`ZOOM_MAX`] ([`field_of_view`]).
    pub sight: Sight,
    pub tads: Vec2,
    #[serde(skip)]
    pub prev_tads: Vec2,
    /// Where rounds fired now would land, a tick ago and now ([`World::aim_mark`]).
    aim: [Vec3; 2],
    /// How far beside a lock the nose camera looks (azimuth, elevation), and a
    /// tick ago: the aim stays on the lock while the gunner looks round.
    pub pan: Vec2,
    pub prev_pan: Vec2,
    /// The zoom as the marks show it: it slides from the gun's to the camera's.
    pub zoom: f32,
    pub tads_zoom: f32,
    prev_zoom: f32,
    /// Steps a second it zooms now, and where a press of the switch sent it.
    zooming: f32,
    zoom_to: Option<f32>,
    /// The vehicle the laser falls on, ten times a second.
    #[serde(skip)]
    under: Option<usize>,
    /// The vehicle (index into the plan's targets) the sight is locked on:
    /// it follows it until the gunner slews, it dies or a hill hides it.
    pub track: Option<usize>,
    /// Whom one of them tagged: marked for both, the first for the computer
    /// gunner, and where a Hellfire goes.
    pub pointed: Option<usize>,
    /// The spot the gunner tagged instead, with nobody near the sight.
    pub spot: Option<Vec3>,
    /// The spot on the ground the laser marks: the sight stays on it.
    pub mark: Option<Vec3>,
    /// The stick is moving the mark.
    dragging: bool,
    /// The gunner aims by hand, not with the helmet (this tick's input).
    pub by_hand: bool,
    /// Their eyes are on the camera's display.
    pub on_screen: bool,
    /// What the gunner last looked at while their head was still.
    rested: Vec2,
    /// The switch for that: the sight follows the gunner's head.
    pub head_aim: bool,
    pub missiles: Vec<Missile>,
    /// Rockets of the enemy: straight on, whatever happens.
    pub rockets: Vec<Missile>,
    /// The missile at the aircraft, and when the next comes.
    pub seekers: seeker::Seekers,
    timber: timber::Timber,
    pub missiles_left: u32,
    launch_cooldown: f32,
    pub weapon: hydra::Weapon,
    pub hydras: Vec<hydra::Hydra>,
    pub hydras_left: u32,
    /// Where a rocket fired now comes down, while they are chosen.
    pub hydra_aim: Option<Vec3>,
    ripple: f32,
    /// Laser range along the gunner's line of sight, metres.
    pub laser: Option<f32>,
    /// Each seat's picture: daylight, night vision or thermal.
    pub vision: [Vision; 2],
    pub rounds_left: u32,
    #[serde(skip)]
    pub rounds: Vec<Round>,
    pub damage: f32,
    /// Seconds since a round last hit the aircraft.
    #[serde(skip)]
    since_hit: f32,
    pub crashed: bool,
    /// It is down: a wreck that broke in the air has come to the ground.
    pub fallen: bool,
    /// Hit so hard that it is all over at once: the speed, metres a second.
    /// Nothing moves any more.
    pub fatal: Option<f32>,
    /// Seconds until it flies into the ground as it goes now, if that is
    /// soon and hard: the cockpit warns.
    pub closing: Option<f32>,
    pub on_ground: bool,
    pub rotor_azimuth: f32,
    pub tail_azimuth: f32,
    #[serde(skip)]
    pub prev_rotor: [f32; 2],
    pub tick: u64,
    #[serde(skip)]
    pub events: Vec<Event>,
    /// Pieces of buildings that came loose in this tick.
    pub loose: Vec<ruin::Loose>,
    #[serde(skip)]
    enemy_cooldown: Vec<f32>,
    /// What the crew knows of each target, whose turn it is to be looked for, and
    /// for how long only the unknown are left.
    pub intel: Vec<spotting::Intel>,
    /// The seats the computer has, by their last input.
    pub computers: [bool; 2],
    #[serde(skip)]
    looking: usize,
    #[serde(skip)]
    searching: f32,
    rng: u64,
}

fn lever_value(l: Lever) -> f32 { l.index() as f32 }

/// The collective that carries the aircraft level or tilted, up to about 50
/// degrees; steeper than that (and without the SAS) it is plain hover power.
fn trim(frame: &Airframe, body: &Body, nr: f32, sas: bool) -> f32 {
    let up = body.up().y;
    if sas && up > 0.0 { flight::collective_for(frame, 1.0 / up.max(0.65), nr.max(0.8)) } else { frame.hover_collective }
}

impl World {
    pub fn new(cockpit: Cockpit, plan: Plan) -> Self {
        let frame = Airframe::default();
        let body = Body::parked(plan.base, -plan.base_heading);
        let n = cockpit.switches.len();
        let page = |seat: Seat, side: usize| cockpit.displays.iter().find(|d| d.seat == seat && d.side == side).map_or(Page::Eng, |d| Page::named(&d.page));
        let mfd = [[Mfd { page: page(Seat::Pilot, 0), range: 2500.0 }, Mfd { page: page(Seat::Pilot, 1), range: 2500.0 }],
            [Mfd { page: page(Seat::Gunner, 0), range: 2500.0 }, Mfd { page: page(Seat::Gunner, 1), range: 2500.0 }]];
        let progress = Progress::new(&plan);
        let targets = plan.targets.len();
        let intel = spotting::brief(&plan);
        Self { intel, computers: [false; 2], looking: 0, searching: 0.0, frame, prev: body, rest: None, body, controls: Controls::default(), systems: Systems::default(), cockpit, guards: vec![false; n], since_press: vec![10.0; n],
            flying: None, mfd, plan, progress, turret: Vec2::ZERO, prev_turret: Vec2::ZERO, aim: [Vec3::ZERO; 2], heads: [Vec2::ZERO; 2], prev_heads: [Vec2::ZERO; 2], held_height: None, centre: 0.0, gun_cooldown: 0.0, pan: Vec2::ZERO, prev_pan: Vec2::ZERO, zoom: 1.0, sight: Sight::Head, tads: Vec2::new(0.0, -0.05), prev_tads: Vec2::new(0.0, -0.05), tads_zoom: 0.0, prev_zoom: 0.0, zooming: 0.0, zoom_to: None, track: None, pointed: None, spot: None, under: None, laser: None, vision: [Vision::Day; 2], rounds_left: 1200, rounds: Vec::new(), damage: 0.0, since_hit: 0.0,
            crashed: false, fallen: false, fatal: None, closing: None, mark: None, dragging: false, by_hand: false, on_screen: false, rested: Vec2::ZERO, head_aim: true, missiles: Vec::new(), rockets: Vec::new(), seekers: Default::default(), timber: Default::default(), missiles_left: MISSILES, launch_cooldown: 0.0, weapon: Default::default(), hydras: Vec::new(), hydras_left: hydra::HYDRAS, hydra_aim: None, ripple: 0.0, on_ground: true,
            // Parked with the blades on the diagonals, clear of the windscreen.
            loose: Vec::new(), rotor_azimuth: std::f32::consts::FRAC_PI_4, tail_azimuth: 0.0, prev_rotor: [std::f32::consts::FRAC_PI_4, 0.0], tick: 0, events: Vec::new(),
            enemy_cooldown: vec![3.0; targets], rng: 0x9e37_79b9_7f4a_7c15 }
    }

    /// The shipped cockpit and mission on flat ground at the origin (tests).
    pub fn on_flat(height: f32) -> Self {
        let cockpit = Cockpit::read(COCKPIT_SOURCE).expect("cockpit.luau");
        let def = mission::Definition::read(MISSION_SOURCE).expect("mission.luau");
        let frame = Airframe::default();
        let plan = Plan::place(&def, Vec3::new(0.0, height - frame.wheels[0].y, 0.0), 0.0, |_, _| height);
        Self::new(cockpit, plan)
    }

    /// Ready to lift off: everything on, rotor at 100 %.
    pub fn hot(mut self) -> Self {
        self.systems = Systems::running();
        // The start-up's steps are done (all but the last two: take the
        // controls and lift off).
        let n = self.progress.done.len();
        for d in self.progress.done.iter_mut().take(n.saturating_sub(2)) { *d = true; }
        for seat in [Seat::Pilot, Seat::Gunner] {
            for (i, s) in self.cockpit.switches.iter().enumerate() {
                if s.seat == seat && s.kind == Kind::Guarded && s.id == "apu" { self.guards[i] = true; }
            }
        }
        self
    }

    /// On to the next sortie in the same land without landing: everything loaded
    /// and mended, the aircraft where it is. What was shot up at the last
    /// objective stays there; both plans have the same targets in the same order.
    pub fn go_on(&mut self, mut plan: Plan) {
        for (new, old) in plan.targets.iter_mut().zip(&self.plan.targets) { if old.present && !old.alive() && !old.kind.ours() { *new = old.clone(); } }
        self.progress = mission::Progress::new(&plan);
        for d in &mut self.progress.done { *d = true; }
        self.progress.phase = Phase::Transit;
        self.enemy_cooldown = vec![3.0; plan.targets.len()];
        self.intel = spotting::brief(&plan);
        // The team has put the leader in the car already.
        if self.plan.exfil.as_ref().is_some_and(|e| e.step == exfil::Step::Aboard) && let Some(e) = &mut plan.escort { e.ready = escort::ABOARD; }
        if let (Some(new), Some(old)) = (&mut plan.traffic, self.plan.traffic.take()) { new.go_on(old); }
        // What was shot to pieces stays so.
        plan.houses = std::mem::take(&mut self.plan.houses);
        self.plan = plan;
        (self.track, self.mark, self.under, self.pointed, self.spot) = (None, None, None, None, None);
        self.rockets.clear();
        self.seekers = Default::default();
        for m in &mut self.missiles { m.target = None; }
        (self.rounds_left, self.missiles_left, self.hydras_left, self.damage) = (1200, MISSILES, hydra::HYDRAS, 0.0);
    }

    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn eye(&self, seat: Seat) -> Vec3 { self.cockpit.eye(seat) }

    /// Where the parked aircraft is, the same in every tick.
    pub fn stands(&self) -> Option<Body> { self.rest.filter(|r| r.same_place(&self.prev) && r.same_place(&self.body)) }

    /// How switch `i` should be drawn.
    pub fn look(&self, i: usize) -> SwitchLook {
        let s = &self.cockpit.switches[i];
        let sys = &self.systems;
        let seat = s.seat.index();
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let dc = sys.dc();
        let position = match s.id.as_str() {
            "battery" => on(sys.battery), "boost_pump" => on(sys.boost_pump), "apu" => on(sys.apu_switch), "rotor_brake" => on(sys.rotor_brake),
            "gen1" => on(sys.gens[0]), "gen2" => on(sys.gens[1]), "sas" => on(sys.sas), "anti_collision" => on(sys.anti_collision),
            "nav_lights" => on(sys.nav_lights), "park_brake" => on(sys.park_brake), "master_arm" => on(sys.master_arm), "gun" => on(sys.gun),
            "mfd_l" => on(sys.mfd[seat][0]), "mfd_r" => on(sys.mfd[seat][1]),
            "lever1" => lever_value(sys.levers[0]), "lever2" => lever_value(sys.levers[1]),
            "cyclic" => on(self.flying == Some(s.seat)),
            "sight" | "ort" => on(self.sight == Sight::Tads),
            "head_aim" => on(self.head_aim),
            "vision" => self.vision[seat] as usize as f32,
            "tads_zoom" => self.tads_zoom,
            _ => 0.0,
        };
        let lit = dc && match s.id.as_str() {
            "master_caution" => sys.master_caution && (self.tick / 30).is_multiple_of(2),
            "eng1_start" => sys.engines[0].state == EngineState::Cranking,
            "eng2_start" => sys.engines[1].state == EngineState::Cranking,
            "apu" => sys.apu_running(),
            "master_arm" => sys.master_arm,
            "gun" => sys.gun && sys.master_arm,
            "sight" => self.sight == Sight::Tads && sys.ac(),
            "head_aim" => self.head_aim && sys.ac(),
            "vision" => self.vision[seat] != Vision::Day && sys.ac(),
            _ => false,
        };
        SwitchLook { position, guard_open: self.guards[i], lit, pressed: self.since_press[i] }
    }

    /// Apply a crew member's hand on a switch. Returns whether it moved.
    fn operate(&mut self, seat: Seat, i: usize, forward: bool, ground: &dyn Ground) -> bool {
        let Some(s) = self.cockpit.switches.get(i).cloned() else { return false };
        if s.seat != seat { return false; }
        self.since_press[i] = 0.0;
        let sys = &mut self.systems;
        let si = seat.index();
        if s.kind == Kind::Guarded {
            if !forward { self.guards[i] = false; return true; }
            if !self.guards[i] { self.guards[i] = true; return true; }
        }
        let flip = |b: &mut bool| { *b = if forward { !*b } else { false }; };
        match s.id.as_str() {
            "battery" => flip(&mut sys.battery),
            "boost_pump" => flip(&mut sys.boost_pump),
            "apu" => flip(&mut sys.apu_switch),
            "rotor_brake" => { sys.rotor_brake = if forward { !sys.rotor_brake } else { true }; }
            "gen1" => flip(&mut sys.gens[0]),
            "gen2" => flip(&mut sys.gens[1]),
            "sas" => flip(&mut sys.sas),
            "anti_collision" => flip(&mut sys.anti_collision),
            "nav_lights" => flip(&mut sys.nav_lights),
            "park_brake" => {
                let held = sys.park_brake;
                sys.park_brake = if forward { !held } else { true };
                // The wheels were braced against it: the aircraft sinks a
                // little into its struts and comes back up.
                if held && !sys.park_brake && self.on_ground { self.body.vel.y -= 0.35; }
            }
            "master_arm" => flip(&mut sys.master_arm),
            "gun" => flip(&mut sys.gun),
            "mfd_l" => flip(&mut sys.mfd[si][0]),
            "mfd_r" => flip(&mut sys.mfd[si][1]),
            "eng1_start" => sys.start(0),
            "eng2_start" => sys.start(1),
            "master_caution" => sys.acknowledge(),
            "lever1" | "lever2" => {
                let e = if s.id == "lever1" { 0 } else { 1 };
                let l = if forward { sys.levers[e].up() } else { sys.levers[e].down() };
                sys.set_lever(e, l);
            }
            "cyclic" => self.take_controls(seat),
            // The sights need AC power (the TADS and the helmet sensors).
            "sight" | "ort" if self.systems.ac() => {
                let tads = if s.id == "ort" { forward } else if forward { self.sight == Sight::Head } else { false };
                if tads && !self.steady() { self.tads = self.turret; self.prev_tads = self.tads; }
                // Back to their own eyes without a lock: the gun and the camera go
                // right where the head points, at the widest view.
                if !tads && self.sight == Sight::Tads && self.locked().is_none() {
                    (self.head_aim, self.tads_zoom, self.zoom_to, self.zooming, self.pan) = (true, 0.0, None, 0.0, Vec2::ZERO);
                }
                self.sight = if tads { Sight::Tads } else { Sight::Head };
            }
            "vision" if self.systems.ac() => {
                // The pilot has goggles only: the thermal camera is the gunner's.
                let next = self.vision[si].next();
                self.vision[si] = match seat { _ if !forward => Vision::Day, Seat::Pilot => next.worn(), Seat::Gunner => next };
            }
            "tads_zoom" if self.systems.ac() => {
                let at = self.zoom_to.unwrap_or(self.tads_zoom);
                self.zoom_to = Some(if !forward { ((at - 0.05).ceil() - 1.0).max(0.0) } else if at > ZOOM_MAX - 0.05 { 0.0 } else { (at + 0.05).floor() + 1.0 });
            }
            "tads_lock" if self.systems.ac() => self.lock(ground),
            "head_aim" if self.systems.ac() => flip(&mut self.head_aim),
            "sight" | "ort" | "vision" | "tads_zoom" | "tads_lock" | "head_aim" => return false,
            id if id.starts_with("mfd_") => {
                let side = if id.starts_with("mfd_l") { 0 } else { 1 };
                if !self.systems.mfd_on(si, side) { return false; }
                let m = &mut self.mfd[si][side];
                if id.ends_with("_page") { m.page = if forward { m.page.next() } else { Page::Eng }; }
                else if id.ends_with("_zoom_in") { m.range = (m.range / 1.6).max(400.0); }
                else if id.ends_with("_zoom_out") { m.range = (m.range * 1.6).min(16_000.0); }
                else if id.ends_with("_waypoint") {
                    let n = self.plan.waypoints.len().max(1);
                    self.progress.waypoint = (self.progress.waypoint + if forward { 1 } else { n - 1 }) % n;
                }
            }
            _ => return false,
        }
        true
    }

    fn take_controls(&mut self, seat: Seat) {
        self.flying = if self.flying == Some(seat) { None } else { Some(seat) };
    }

    /// Where to hold the power stick for `collective`, for the computer pilot.
    pub fn stick_for(&self, collective: f32) -> f32 {
        let centre = trim(&self.frame, &self.body, self.systems.nr, self.systems.sas && self.systems.dc()) * self.centre;
        let stick = if collective >= centre { (collective - centre) / (1.0 - centre).max(0.05) } else { collective / centre.max(0.05) - 1.0 };
        stick.clamp(-1.0, 1.0)
    }

    /// The switch the current checklist step asks for next, and whose it is;
    /// none while the step waits for the machine (an engine spooling up).
    pub fn next_switch(&self) -> Option<(Seat, &'static str)> {
        let s = &self.systems;
        let step = &self.plan.checklist[self.progress.current_step()?];
        let pilot = |wanted: bool, id: &'static str| wanted.then_some((Seat::Pilot, id));
        match step.check.as_str() {
            "battery" => pilot(!s.battery, "battery"),
            "anti_collision" => pilot(!s.anti_collision, "anti_collision"),
            "boost_pump" => pilot(!s.boost_pump, "boost_pump"),
            "apu_running" => pilot(!s.apu_switch, "apu"),
            "mfds" if s.avionics_up() => [Seat::Pilot, Seat::Gunner].into_iter()
                .find_map(|seat| s.mfd[seat.index()].iter().position(|on| !on).map(|side| (seat, ["mfd_l", "mfd_r"][side]))),
            "rotor_brake_off" => pilot(s.rotor_brake, "rotor_brake"),
            "eng1_idle" | "eng2_idle" => {
                let e = usize::from(step.check == "eng2_idle");
                let engine = &s.engines[e];
                if s.levers[e] != Lever::Off { return None; }
                // Fuel in once the starter has the engine turning well.
                match engine.state {
                    EngineState::Off => Some((Seat::Pilot, ["eng1_start", "eng2_start"][e])),
                    EngineState::Cranking => pilot(engine.ng > 0.2, ["lever1", "lever2"][e]),
                    _ => None,
                }
            }
            "gens" => s.gens.iter().position(|on| !on).map(|k| (Seat::Pilot, ["gen1", "gen2"][k])),
            "apu_off" => pilot(s.apu_switch, "apu"),
            "levers_fly" => s.levers.iter().position(|l| *l != Lever::Fly).map(|k| (Seat::Pilot, ["lever1", "lever2"][k])),
            "sas" => pilot(!s.sas, "sas"),
            "park_brake_off" => pilot(s.park_brake, "park_brake"),
            "controls" => pilot(self.flying.is_none(), "cyclic"),
            _ => None,
        }
    }

    fn check(&self, name: &str) -> bool {
        let s = &self.systems;
        let lit = |i: usize| s.engines[i].state == EngineState::Running && s.levers[i] != Lever::Off;
        match name {
            "battery" => s.battery,
            "anti_collision" => s.anti_collision,
            "boost_pump" => s.boost_pump,
            "apu_running" => s.apu_running(),
            "mfds" => s.avionics_up() && s.mfd.iter().all(|m| m[0] && m[1]),
            "rotor_brake_off" => !s.rotor_brake,
            "eng1_idle" => lit(0),
            "eng2_idle" => lit(1),
            "gens" => s.gens[0] && s.gens[1],
            "apu_off" => !s.apu_switch,
            "levers_fly" => s.levers.iter().all(|l| *l == Lever::Fly),
            "nr_100" => s.nr > 0.97,
            "sas" => s.sas,
            "park_brake_off" => !s.park_brake,
            "controls" => self.flying.is_some(),
            "airborne" => !self.on_ground && self.body.pos.y - self.plan.base.y > 3.0,
            _ => false,
        }
    }

    /// One fixed tick: crew input for the pilot (0) and the gunner (1).
    pub fn tick(&mut self, input: [SeatInput; 2], ground: &dyn Ground) {
        let dt = 1.0 / TICK_HZ;
        self.tick += 1;
        self.events.clear();
        if let Some(c) = self.plan.people_mut() { c.crowd.cries = (0, Vec3::ZERO); }
        self.loose.clear();
        self.prev = self.body;
        if self.rest.is_none_or(|r| !r.same_place(&self.body)) { self.rest = self.on_ground.then_some(self.body); }
        self.prev_turret = self.turret;
        self.prev_heads = self.heads;
        // Every sortie: what nobody moves this tick stands still.
        for t in &mut self.plan.targets { t.still(); }
        for k in 0..2 { self.heads[k] = angles(input[k].look); }
        self.computers = input.map(|i| i.computer);
        let input = self.guided(input, ground, dt);
        (self.prev_tads, self.prev_zoom) = (self.tads, self.tads_zoom);
        self.prev_pan = self.pan;
        self.prev_rotor = [self.rotor_azimuth, self.tail_azimuth];
        if self.fatal.is_some() { return; }
        for t in &mut self.since_press { *t += dt; }

        // Hands on switches.
        for (si, inp) in input.iter().enumerate() {
            let seat = Seat::from_index(si);
            if self.crashed { break; }
            for (i, forward) in [(inp.press, true), (inp.back, false)].into_iter().filter_map(|(p, f)| p.map(|p| (p, f))) {
                if self.operate(seat, i, forward, ground) { self.events.push(Event::Click { seat: si, switch: i }); }
                else { self.events.push(Event::Refused { seat: si, switch: i }); }
            }
            if let Some((side, what)) = inp.touch { self.touch(seat, side, what); }
            if inp.take_controls { self.take_controls(seat); }
        }

        // Flight controls follow whoever has them; released ones centre.
        let dead = self.crashed;
        let (want_cyclic, want_pedals, power) = match self.flying {
            Some(seat) if !dead => { let i = input[seat.index()]; (i.cyclic.clamp_length_max(1.0), i.pedals.clamp(-1.0, 1.0), i.collective.clamp(-1.0, 1.0)) }
            _ => (Vec2::ZERO, 0.0, 0.0),
        };
        let c = &mut self.controls;
        let toward = |x: f32, t: f32, rate: f32| x + (t - x).clamp(-rate * dt, rate * dt);
        c.cyclic = Vec2::new(toward(c.cyclic.x, want_cyclic.x, 4.0), toward(c.cyclic.y, want_cyclic.y, 4.0));
        c.pedals = toward(c.pedals, want_pedals, 4.0);
        // The power stick is the collective: centred it hovers, up climbs,
        // down sinks. On the wheels centred is no power at all, or it would
        // take off by itself; the centre rises to hover over the first
        // second in the air.
        self.centre = (self.centre + if self.on_ground { -dt * 1.5 } else { dt }).clamp(0.0, 1.0);
        let c = &mut self.controls;
        let sas = self.systems.sas && self.systems.dc();
        let mut centre = trim(&self.frame, &self.body, self.systems.nr, sas) * self.centre;
        // Centred, the SAS also stops the climb or descent and keeps that
        // height, as long as it stands upright enough to.
        let holding = sas && !dead && self.flying.is_some() && self.centre >= 1.0 && power.abs() < 0.05 && self.body.up().y > 0.6;
        if holding {
            let (y, vy) = (self.body.pos.y, self.body.vel.y);
            if self.held_height.is_none() && vy.abs() < 0.8 { self.held_height = Some(y); }
            let climb = self.held_height.map_or(0.0, |h| ((h - y) * 0.6).clamp(-4.0, 4.0));
            centre = flight::collective_for(&self.frame, (1.0 + (climb - vy) * 0.12) / self.body.up().y, self.systems.nr);
        } else { self.held_height = None; }
        let want = if power >= 0.0 { centre + (1.0 - centre) * power } else { centre * (1.0 + power) };
        c.collective = toward(c.collective, want, 2.2).clamp(0.0, 1.0);

        self.systems.shot_up = self.damage > if self.systems.shot_up { SHOT_UP[1] } else { SHOT_UP[0] };
        self.systems.step(dt, self.controls.collective, !self.on_ground);
        if self.crashed { self.systems.nr = (self.systems.nr - dt * 0.5).max(0.0); }

        // Flight.
        // Feet stay on the wheel brakes while the power is down and the stick
        // is centred, or it creeps off the pad.
        let resting = self.on_ground && self.controls.collective < self.frame.hover_collective * 0.5 && self.controls.cyclic.length() < 0.05;
        let drive = Drive { nr: self.systems.nr, sas: self.systems.sas && self.systems.dc(), wheel_brakes: self.systems.park_brake || resting, on_wheels: self.on_ground };
        let sub = dt / SUBSTEPS as f32;
        let mut down = 0;
        for _ in 0..SUBSTEPS {
            let speed = self.body.vel.length();
            let contact = flight::step(&self.frame, &mut self.body, &self.controls, drive, ground, sub);
            down = down.max(contact.wheels_down);
            if !self.crashed && (contact.struck || contact.impact > 7.5) {
                self.crashed = true;
                self.events.push(Event::Crash);
                self.progress.phase = Phase::Failed;
            }
            if self.crashed && (contact.struck || contact.wheels_down > 0) {
                self.fallen = true;
                if speed > FATAL {
                    // Broken in the air, this is the blow.
                    if self.fatal.is_none() && !self.events.iter().any(|e| matches!(e, Event::Crash)) { self.events.push(Event::Crash); }
                    self.fatal = Some(speed);
                    return;
                }
                // Broken, it stays where it came down.
                self.body.vel.y = self.body.vel.y.min(0.0);
                self.body.vel *= 0.97;
                self.body.omega *= 0.97;
            }
        }
        self.on_ground = down > 0;
        self.foliage(ground, dt);
        self.walls(ground, dt);
        if self.fatal.is_some() { return; }
        let spin = std::f32::consts::TAU * self.frame.rotor_hz * self.systems.nr * dt;
        self.rotor_azimuth = (self.rotor_azimuth + spin) % std::f32::consts::TAU;
        self.tail_azimuth = (self.tail_azimuth + spin * 4.6) % std::f32::consts::TAU;

        // The TADS line of sight slews with the gunner's hand, slower when
        // zoomed in; without AC power the sight drops back to the helmet.
        if !self.systems.ac() { self.sight = Sight::Head; for v in &mut self.vision { *v = Vision::Day; } }
        let by_hand = input[1].by_hand && self.systems.ac();
        if by_hand && !self.steady() { self.tads = self.turret; self.prev_tads = self.tads; }
        self.by_hand = by_hand;
        // On the way down to the display the helmet swept over the ground: the
        // camera goes on from what they looked at before that.
        let on_screen = input[1].on_screen && self.systems.ac();
        if on_screen && !self.steady() { self.tads = self.rested; self.prev_tads = self.tads; }
        self.on_screen = on_screen;
        if self.steady() { self.rested = self.tads + self.pan; }
        else if (self.heads[1] - self.prev_heads[1]).length() < RESTS * dt { self.rested = clamp_sight(self.heads[1]); }
        // A lock through the helmet starts where it looks.
        if input[1].lock && !self.steady() { self.tads = angles(input[1].look); self.prev_tads = self.tads; }
        if self.systems.ac() && !self.crashed && (self.steady() || input[1].lock) {
            let rate = self.slew_rate();
            if input[1].lock { self.lock(ground); }
            // Gyro steadied: the sight keeps its bearing while the aircraft
            // turns and pitches under it.
            let steady = angles(self.body.rot.inverse() * self.prev.rot * turret_direction(self.tads));
            let slew = input[1].slew.clamp(Vec2::splat(-6.0), Vec2::splat(6.0)) * rate * dt;
            self.tads = clamp_sight(match self.locked() {
                // The tracker pulls the target into the crosshair.
                Some(at) => {
                    let want = angles(self.body.rot.inverse() * (at - self.body.point(TADS)));
                    steady + (want - steady).clamp_length_max(TRACK_RATE * dt)
                }
                None => steady + slew,
            });
            // Locked, head and stick turn the full picture's camera alone;
            // from the seat the stick takes the laser's dot along.
            if self.sight != Sight::Tads { self.drag(input[1].slew, rate * dt, ground); }
            else if self.locked().is_some() { self.pan = clamp_sight(self.tads + self.pan + slew) - self.tads; }
        } else {
            (self.track, self.mark) = (None, None);
        }
        // The tracker and the laser look ten times a second.
        if self.tick % 12 == 0 {
            if self.track.is_some_and(|k| !self.plan.targets[k].alive()) { self.track = None; }
            // Out of sight for a while: it stays where that one was last seen.
            if let Some(k) = self.track.filter(|k| self.intel[*k].ago > 3.0) { (self.track, self.mark) = (None, Some(self.intel[k].last)); }
            (self.laser, self.under) = if self.systems.ac() { self.range_along(input[1].look, ground) } else { (None, None) };
        }
        // The lock is gone: the aim goes on from where the camera looks.
        if self.locked().is_none() || !self.through_camera() { self.look_on(); }
        self.zoom_camera(input[1].zoom, dt);
        self.zoom += (self.gunner_line(1.0).1 - self.zoom).clamp(-7.0 * dt, 7.0 * dt);
        if self.tick % 12 == 0 { self.closing = self.collision(ground); }
        // Out of the fire for a while, the damage wears off.
        self.since_hit += dt;
        if self.since_hit > MEND_AFTER { self.damage = (self.damage - MEND * dt).max(0.0); }
        if input[0].point && self.systems.ac() { self.point_out(input[0].look); }
        if input[1].point && self.systems.ac() { self.tag_from_the_sight(input[1].look, ground); }
        if self.pointed.is_some_and(|k| !self.plan.targets[k].alive()) { self.pointed = None; }
        // The ground report and Command's reply take a fixed time even with
        // audio disabled. Keep rounds in flight moving while we wait.
        let mut weapons = input;
        if self.awaiting_clearance() { for seat in &mut weapons { seat.fire = false; } }
        self.gun(weapons[1], ground, dt);
        let land = self.lands(ground);
        // The very first has nothing to come from.
        self.aim = [if self.aim[1] == Vec3::ZERO { land } else { self.aim[1] }, land];
        self.hellfires(weapons[0].fire && self.weapon == hydra::Weapon::Hellfire, ground, dt);
        self.hydras(weapons[0].weapon, weapons[0].fire, ground, dt);
        for (k, t) in self.plan.targets.iter_mut().enumerate().filter(|(_, t)| t.present && !t.standing()) {
            t.dead += dt;
            if t.burning() {
                t.fuse -= dt;
                if !t.burning() { (t.fuse, t.dead) = (0.0, 0.0); self.events.push(Event::Destroyed { target: k }); }
            }
        }
        self.escort(ground, dt);
        self.column(ground, dt);
        self.enemies(ground, dt);
        self.seek(ground, dt);
        self.fell_trees(ground);
        self.standoff(dt);
        self.exfil(dt);
        let time = self.clock();
        if let Some(c) = self.plan.people_mut() { let site = c.site; c.crowd.tick(&site, time); }
        self.town(ground, dt);
        self.traffic(dt);
        self.spot_enemies(ground, dt);
        self.lesson(ground, dt);
        self.mission(dt);
    }

    /// The rotor and the hull against the trees round them.
    fn foliage(&mut self, ground: &dyn Ground, dt: f32) {
        let hub = self.body.point(self.frame.hub);
        if hub.y - ground.about(hub.x, hub.z) > TALLEST { return; }
        let touch = trees::touch(&self.frame, &self.body, &ground.trees(hub.x, hub.z, self.frame.rotor_radius + 8.0));
        if touch.bite > 0.0 && self.systems.nr > 0.2 {
            // Twigs cost little, a trunk in the disc a third of the aircraft.
            self.damage += (0.08 + 0.95 * touch.bite * touch.bite) * dt * self.systems.nr;
            self.since_hit = 0.0;
            self.body.vel *= 1.0 - (0.9 * touch.bite * dt);
            // The disc is dragged round and jolts the stick.
            let beat = (self.tick as f32 * 0.9).sin();
            self.body.omega += Vec3::new(beat, 0.5, -beat) * (1.6 * touch.bite * dt);
            if self.tick % 10 == 0 { self.events.push(Event::Branches { pos: touch.at, bite: touch.bite }); }
        }
        if let Some(way) = touch.trunk {
            let into = Vec2::new(self.body.vel.x, self.body.vel.z).dot(way);
            if into > FATAL && self.fatal.is_none() {
                if !self.crashed { self.break_up(); }
                self.thrown_back(way, into, ground);
                return;
            }
            // Slowly against a trunk, it just stops.
            if into > 0.0 { self.body.vel -= Vec3::new(way.x, 0.0, way.y) * into; self.damage += 0.02 * into; }
        }
        if self.damage >= 1.0 && !self.crashed { self.break_up(); }
    }

    /// The rotor and the hull against the village's walls: blades that touch
    /// one cost a lot and throw the aircraft back, flying into one is the end.
    fn walls(&mut self, ground: &dyn Ground, dt: f32) {
        if self.fallen || self.plan.houses.is_empty() { return; }
        let near = self.plan.houses.walls(&self.plan.bridges, self.body.pos, self.body.pos, 14.0);
        let Some(touch) = village::scrape(&self.frame, &self.body, near) else { return };
        let into = Vec2::new(self.body.vel.x, self.body.vel.z).dot(touch.way);
        if into > FATAL && self.fatal.is_none() {
            if !self.crashed { self.break_up(); }
            self.thrown_back(touch.way, into, ground);
            return;
        }
        self.damage += (if touch.hull { 0.5 } else { 0.7 }) * dt * self.systems.nr + 0.02 * into.max(0.0);
        self.since_hit = 0.0;
        // Out again, a little faster than it came.
        let back = (into + 2.5).max(0.0);
        self.body.vel -= Vec3::new(touch.way.x, 0.0, touch.way.y) * back;
        if self.tick % 6 == 0 { self.events.push(Event::Scrape { pos: touch.at, hull: touch.hull }); }
        if self.damage >= 1.0 && !self.crashed { self.break_up(); }
    }

    /// Flown into something that stands: near the ground that is the end, from
    /// higher up what is left of it comes down along it first.
    fn thrown_back(&mut self, way: Vec2, into: f32, ground: &dyn Ground) {
        let p = self.body.pos;
        if p.y - ground.about(p.x, p.z) < FALLS { self.fatal = Some(self.body.vel.length()); self.fallen = true; return; }
        let side = Vec3::new(way.x, 0.0, way.y);
        self.body.vel -= side * (into + 4.0);
        self.body.omega += Vec3::Y * 1.2 + side.cross(Vec3::Y) * 0.5;
    }

    fn break_up(&mut self) {
        self.crashed = true;
        self.progress.phase = Phase::Failed;
        self.events.push(Event::Crash);
    }

    /// The gunner sees what the nose camera sees: full size, or on its display.
    pub fn through_camera(&self) -> bool { self.sight == Sight::Tads || self.on_screen }

    /// The line of sight is the steadied one of the nose, not the helmet's:
    /// through the camera, aimed by hand, or locked.
    pub fn steady(&self) -> bool { self.through_camera() || self.by_hand || self.locked().is_some() }

    /// The stick zooms, gently at first; a press of the switch glides to the next step.
    fn zoom_camera(&mut self, stick: f32, dt: f32) {
        // The first bit of the stick does nothing, the middle goes slowly.
        let push = ((stick.abs() - 0.12) / 0.88).clamp(0.0, 1.0) * stick.signum();
        if push != 0.0 { self.zoom_to = None; }
        self.zooming += (push * push.abs() * ZOOM_RATE - self.zooming) * (dt / ZOOM_EASE).min(1.0);
        if let Some(to) = self.zoom_to {
            self.tads_zoom += (to - self.tads_zoom).clamp(-ZOOM_GLIDE * dt, ZOOM_GLIDE * dt);
            if self.tads_zoom == to { self.zoom_to = None; }
        } else if self.zooming.abs() > 1e-3 {
            self.tads_zoom = (self.tads_zoom + self.zooming * dt).clamp(0.0, ZOOM_MAX);
        }
    }

    /// The height of what the gunner sees, radians: the camera's, or the widest by eye.
    fn camera_view(&self) -> f32 { field_of_view(if self.through_camera() { self.tads_zoom } else { 0.0 }) }

    /// Radians a second at a full slew: slower through a magnified camera.
    pub fn slew_rate(&self) -> f32 { self.camera_view() * 0.9 }

    /// Where the line of sight ends: the lasered spot, or far out.
    pub fn sight_point(&self) -> Vec3 { self.locked().unwrap_or_else(|| self.body.point(TADS) + self.tads_direction() * self.laser.unwrap_or(LASER_REACH)) }

    /// What the sight is locked on: a vehicle or a marked spot. A ridge in
    /// between does not break it, the sight knows where it is.
    pub fn locked(&self) -> Option<Vec3> { self.track.map(|k| self.plan.targets[k].centre()).or(self.mark) }

    /// The ground under the sight's crosshair.
    fn spot(&self, ground: &dyn Ground) -> Option<Vec3> {
        let (from, dir) = (self.body.point(TADS), self.tads_direction());
        self.surface(from, dir, ground).map(|d| from + dir * d)
    }

    /// How far along a ray the laser ends: on the ground, a wall or a roof.
    fn surface(&self, from: Vec3, dir: Vec3, ground: &dyn Ground) -> Option<f32> {
        let far = soil(from, dir, ground);
        let end = from + dir * far.unwrap_or(LASER_REACH);
        self.plan.houses.walls(&self.plan.bridges, from, end, 0.0)
            .filter_map(|b| b.enter(from, end)).min_by(f32::total_cmp).map(|share| share * from.distance(end)).or(far)
    }

    /// The stick moves the marked spot over the ground, slowly at first; let go
    /// near a vehicle and the mark is on that. `turn` is the whole stick's, radians.
    fn drag(&mut self, stick: Vec2, turn: f32, ground: &dyn Ground) {
        let push = stick.length().min(1.0);
        let Some(at) = self.locked() else { self.dragging = false; return };
        if push < 0.12 {
            if std::mem::take(&mut self.dragging) { if let Some(k) = self.beside(at - self.body.point(TADS), ground) { (self.track, self.mark) = (Some(k), None); } }
            return;
        }
        self.dragging = true;
        let from = self.body.point(TADS);
        let line = angles(self.body.rot.inverse() * (at - from)) + stick / stick.length() * push * push * 0.45 * turn;
        let dir = self.body.rot * turret_direction(clamp_sight(line));
        // Past the edge of a hill it stays where it was.
        if let Some(d) = self.surface(from, dir, ground) { (self.track, self.mark) = (None, Some(from + dir * d)); }
    }

    /// Lock the sight on the live vehicle under its crosshair, or right beside
    /// it, else on the ground there, or let go. How near counts in the picture:
    /// a small part of its height past the vehicle's own edge, at every zoom.
    /// What a ridge hides is not there to lock on.
    fn lock(&mut self, ground: &dyn Ground) {
        if self.locked().is_some() { (self.track, self.mark) = (None, None); self.look_on(); return; }
        self.track = self.beside(self.tads_direction(), ground);
        if self.track.is_none() { self.mark = self.spot(ground); }
    }

    /// The live enemy on this line from the camera, or right beside it. Only one
    /// they have found and have in plain sight: the laser gives nobody away.
    fn beside(&self, los: Vec3, ground: &dyn Ground) -> Option<usize> {
        let from = self.body.point(TADS);
        let near = LOCK_NEAR * self.camera_view();
        self.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && self.in_plain_sight(*k) && t.centre().distance(from) < LASER_REACH)
            .map(|(k, t)| (k, los.angle_between(t.centre() - from), t.centre() - from)).filter(|(_, a, to)| *a < near + LOCK_SIZE / to.length().max(1.0))
            .filter(|(_, _, to)| soil(from, to.normalize_or(Vec3::NEG_Z), ground).is_none_or(|d| d > to.length() - 25.0) && self.unwalled(from, from + *to))
            .min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, ..)| k)
    }

    /// When it hits the ground if nobody does anything, and that breaks it.
    /// A landing, and flying low over what lies flat ahead, are no danger.
    fn collision(&self, ground: &dyn Ground) -> Option<f32> {
        let (p, v) = (self.body.pos, self.body.vel);
        if self.crashed || self.on_ground || v.length() < 5.0 { return None; }
        let feet = self.frame.wheels[0].y;
        let over = |t: f32| { let q = p + v * t; q.y + feet - ground.height(q.x, q.z) };
        let t = (1..=24).map(|i| i as f32 * WARN_AHEAD / 24.0).find(|t| over(*t) < 0.0)?;
        // How fast it closes on the ground there, square to the slope.
        let q = p + v * t;
        let h = |x: f32, z: f32| ground.height(q.x + x, q.z + z);
        let normal = Vec3::new(h(-4.0, 0.0) - h(4.0, 0.0), 8.0, h(0.0, -4.0) - h(0.0, 4.0)).normalize();
        (-v.dot(normal) > 5.0).then_some(t)
    }

    /// Aim where the camera looks.
    fn look_on(&mut self) {
        if self.through_camera() { (self.tads, self.prev_tads) = (self.tads + self.pan, self.prev_tads + self.prev_pan); }
        (self.pan, self.prev_pan) = (Vec2::ZERO, Vec2::ZERO);
    }

    /// The gunner's line of sight in the world: where it starts and its
    /// direction (`look` is the helmet's, body frame).
    fn sight_line(&self, look: Vec3) -> (Vec3, Vec3) {
        if self.steady() { (self.body.point(TADS), self.tads_direction()) }
        else { (self.body.point(self.eye(Seat::Gunner)), self.body.rot * look.normalize_or(Vec3::NEG_Z)) }
    }

    /// What the laser meets first along the line of sight: a vehicle, or
    /// the ground.
    fn range_along(&self, look: Vec3, ground: &dyn Ground) -> (Option<f32>, Option<usize>) {
        let (from, dir) = self.sight_line(look);
        let soil = soil(from, dir, ground);
        let vehicle = self.plan.targets.iter().enumerate().filter(|(_, t)| t.present).filter_map(|(k, t)| {
            let to = t.centre() - from;
            let along = to.dot(dir);
            (along > 0.0 && along < LASER_REACH && (to - dir * along).length() < 2.5).then_some((along, k))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        match (soil, vehicle) { (s, Some((v, k))) if s.is_none_or(|s| v < s + 3.0) => (Some(v), Some(k)), (s, _) => (s, None) }
    }

    /// Where the barrel points (turret angles) so its rounds land on the line
    /// of sight at the lasered range: they drop on the way and carry the
    /// aircraft's own speed.
    fn fire_solution(&self, look: Vec3) -> Vec2 {
        let (from, dir) = self.sight_line(look);
        let muzzle = self.body.point(TURRET);
        let point = self.locked().unwrap_or(from + dir * self.laser.unwrap_or(LASER_REACH * 0.5));
        // Ahead of what drives.
        let lead = self.track.or(self.under).map_or(Vec3::ZERO, |k| self.plan.targets[k].velocity());
        // The aircraft's own speed makes the way through the air longer or
        // shorter, and so the time it takes: a few rounds settle it.
        let mut aim = point;
        for _ in 0..4 {
            let time = (aim - muzzle).length() / GUN_SPEED;
            aim = point + Vec3::Y * (0.5 * flight::GRAVITY * time * time) + (lead - self.body.vel) * time;
        }
        angles(self.body.rot.inverse() * (aim - muzzle))
    }

    /// Seconds a round takes to the lasered range.
    pub fn time_of_flight(&self) -> Option<f32> { self.laser.map(|r| self.flight_time(r)) }

    /// Seconds a round fired now takes to get `range` away.
    fn flight_time(&self, range: f32) -> f32 {
        let leaves = self.gun_direction() * GUN_SPEED + self.body.vel;
        (0..4).fold(range / GUN_SPEED, |time, _| range / (leaves - Vec3::Y * (0.5 * flight::GRAVITY * time)).length().max(1.0))
    }

    /// Where rounds fired now would be at the lasered range.
    pub fn gun_point(&self) -> Vec3 {
        let time = self.flight_time(self.laser.unwrap_or(LASER_REACH * 0.5));
        self.body.point(TURRET) + (self.gun_direction() * GUN_SPEED + self.body.vel) * time - Vec3::Y * (0.5 * flight::GRAVITY * time * time)
    }

    /// The one point every view marks for the gun: where its rounds land.
    pub fn aim_mark(&self, alpha: f32) -> Vec3 { self.aim[0].lerp(self.aim[1], alpha) }

    /// Follows a round fired now to the ground, a wall or its longest reach.
    fn lands(&self, ground: &dyn Ground) -> Vec3 {
        const STEP: f32 = 0.05;
        let (muzzle, leaves) = (self.body.point(TURRET), self.gun_direction() * GUN_SPEED + self.body.vel);
        let at = |t: f32| muzzle + leaves * t - Vec3::Y * (0.5 * flight::GRAVITY * t * t);
        let mut from = muzzle;
        for k in 1..=(LASER_REACH / GUN_SPEED / STEP).ceil() as usize {
            let to = at(k as f32 * STEP);
            let wall = self.plan.houses.walls(&self.plan.bridges, from, to, 0.0).filter_map(|b| b.enter(from, to)).min_by(f32::total_cmp);
            let soil = ground.holds(to).then(|| {
                let (mut a, mut b) = (0.0, 1.0);
                for _ in 0..10 { let m = (a + b) * 0.5; if ground.holds(from.lerp(to, m)) { b = m; } else { a = m; } }
                b
            });
            if let Some(share) = wall.into_iter().chain(soil).min_by(f32::total_cmp) { return from.lerp(to, share); }
            from = to;
        }
        from
    }

    fn gun(&mut self, gunner: SeatInput, ground: &dyn Ground, dt: f32) {
        // The trigger is all it takes: in the air it arms the gun as well.
        if gunner.fire && self.systems.ac() && !self.on_ground && !self.crashed { self.systems.master_arm = true; self.systems.gun = true; }
        // The turret slews after the gunner's helmet, or the TADS line of
        // sight, within its limits.
        let want = clamp_sight(self.fire_solution(gunner.look));
        let armed = self.systems.master_arm && self.systems.gun && self.systems.ac() && !self.crashed;
        // Stowed on the ground, or its crew would be before it; in the air it
        // follows from the first moment, whether it may fire yet or not.
        let target = if armed || self.systems.ac() && !self.crashed && !self.on_ground { want } else { Vec2::new(0.0, -0.05) };
        // Fast enough to stay under a turning head.
        let slew = 6.0 * dt;
        self.turret += (target - self.turret).clamp(Vec2::splat(-slew), Vec2::splat(slew));
        self.gun_cooldown = (self.gun_cooldown - dt).max(0.0);
        let on_target = (want - self.turret).length() < 0.08;
        if armed && gunner.fire && on_target && self.gun_cooldown == 0.0 && self.rounds_left > 0 && !self.on_ground {
            self.gun_cooldown = GUN_INTERVAL;
            self.rounds_left -= 1;
            let dir = self.gun_direction();
            let spread = Vec3::new(self.random() - 0.5, self.random() - 0.5, self.random() - 0.5) * 0.006;
            let muzzle = self.body.point(TURRET) + dir * 1.6;
            self.rounds.push(Round { pos: muzzle, vel: self.body.vel + (dir + spread).normalize() * GUN_SPEED, age: 0.0, enemy: false, heavy: false });
            self.events.push(Event::Shot { pos: muzzle });
        }
        // Rounds fly ballistically until they meet the ground.
        let mut i = 0;
        while i < self.rounds.len() {
            let r = &mut self.rounds[i];
            let before = r.pos;
            r.vel.y -= flight::GRAVITY * dt;
            r.pos += r.vel * dt;
            r.age += dt;
            let h = if ground.holds(r.pos) { ground.height(r.pos.x, r.pos.z) } else { f32::MIN };
            let enemy = r.enemy;
            // A wall on the way: it goes off there.
            if let Some(t) = self.plan.houses.walls(&self.plan.bridges, before, r.pos, 0.0).filter_map(|b| b.enter(before, r.pos)).reduce(f32::min) {
                let pos = before.lerp(r.pos, t);
                self.rounds.swap_remove(i);
                if !enemy { self.impact(pos); }
                continue;
            }
            // What it meets on the way: it bursts on them, not on the slope behind.
            if !enemy {
                let (to, way) = (r.pos, r.pos - before);
                let met = self.plan.targets.iter().filter(|t| if t.kind == TargetKind::Man { t.standing() } else { t.present }).filter_map(|t| {
                    let to = t.centre() - before;
                    let along = (to.dot(way) / way.length_squared()).clamp(0.0, 1.0);
                    ((to - way * along).length() < if t.kind == TargetKind::Man { 0.8 } else { 1.7 }).then_some(along)
                }).reduce(f32::min);
                if let Some((t, tree)) = Self::trunk(before, to, ground).filter(|t| met.is_none_or(|m| t.0 < m)) {
                    self.rounds.swap_remove(i);
                    self.chop(&tree, before.lerp(to, t), way);
                    continue;
                }
                if let Some(t) = met {
                    let pos = before.lerp(r.pos, t);
                    self.rounds.swap_remove(i);
                    self.impact(pos);
                    continue;
                }
            }
            if r.pos.y <= h || r.age > 6.0 {
                let pos = if r.pos.y <= h { let hb = ground.height(before.x, before.z); let t = ((before.y - hb) / ((before.y - hb) - (r.pos.y - h))).clamp(0.0, 1.0); before.lerp(r.pos, t) } else { r.pos };
                self.rounds.swap_remove(i);
                if !enemy { self.impact(pos); }
                continue;
            }
            if enemy && (r.pos - self.body.pos).length() < 4.5 {
                let (pos, heavy) = (r.pos, r.heavy);
                self.rounds.swap_remove(i);
                self.damage += if heavy { 0.02 } else { 0.007 };
                self.since_hit = 0.0;
                self.events.push(Event::Hit { pos });
                if self.damage >= 1.0 && !self.crashed { self.break_up(); }
                continue;
            }
            i += 1;
        }
    }

    /// What a Hellfire launched now would fly to: what is tagged, else whoever
    /// is nearest the nose. The gunner's laser is for their own gun.
    pub fn missile_target(&self) -> Option<(Option<usize>, Vec3)> {
        let (from, nose) = (self.body.pos, self.body.forward());
        if let Some(tag) = self.tag().filter(|(k, at)| k.is_none_or(|k| self.in_plain_sight(k)) && nose.angle_between(*at - from) < 1.0) { return Some(tag); }
        self.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && self.in_plain_sight(*k) && t.centre().distance(from) < LASER_REACH && self.missiles.iter().all(|m| m.target != Some(*k)))
            .map(|(k, t)| (k, nose.angle_between(t.centre() - from))).filter(|(_, a)| *a < SEEKER)
            .min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| (Some(k), self.plan.targets[k].centre()))
    }

    fn hellfires(&mut self, fire: bool, ground: &dyn Ground, dt: f32) {
        self.launch_cooldown = (self.launch_cooldown - dt).max(0.0);
        if fire && self.flying == Some(Seat::Pilot) && self.systems.ac() && !self.on_ground && !self.crashed && self.missiles_left > 0 && self.launch_cooldown == 0.0 {
            self.launch_cooldown = LAUNCH_INTERVAL;
            self.missiles_left -= 1;
            // One wing, then the other. Without anything to fly to it goes
            // where the nose points.
            let side = if self.missiles_left % 2 == 0 { 1.0 } else { -1.0 };
            let pos = self.body.point(RAIL * Vec3::new(side, 1.0, 1.0));
            let nose = self.body.forward();
            let known = self.missile_target();
            let (target, at) = known.unwrap_or_else(|| (None, self.body.pos + nose * soil(self.body.pos, nose, ground).unwrap_or(LASER_REACH)));
            self.missiles.push(Missile { pos, prev: pos, vel: self.body.vel + nose * 25.0, age: 0.0, target, at, free: known.is_none() });
            self.events.push(Event::Launch { pos });
        }
        let tag = self.tag();
        let mut i = 0;
        while i < self.missiles.len() {
            let m = &mut self.missiles[i];
            if let Some((k, at)) = tag.filter(|_| m.free) { (m.at, m.target, m.free) = (at, k, false); }
            // What it follows may drive on.
            if let Some(t) = m.target.map(|k| &self.plan.targets[k]).filter(|t| t.standing()) { m.at = t.centre(); }
            m.prev = m.pos;
            m.age += dt;
            let to = m.at - m.pos;
            let level = Vec2::new(to.x, to.z).length();
            // It climbs on the way there, to come down on the roof.
            let aim = to + Vec3::Y * ((level - 160.0).max(0.0) * 0.22).min(140.0);
            let (dir, want) = (m.vel.normalize_or(Vec3::NEG_Z), aim.normalize_or(Vec3::NEG_Y));
            let turn = if m.age < 0.25 { 0.0 } else { MISSILE_TURN * dt };
            let angle = dir.angle_between(want);
            let dir = if angle > 1e-4 { dir.lerp(want, (turn / angle).min(1.0)).normalize_or(dir) } else { dir };
            m.vel = dir * (m.vel.length() + MISSILE_THRUST * dt).min(MISSILE_SPEED);
            let from = m.pos;
            m.pos += m.vel * dt;
            let wall = self.plan.houses.walls(&self.plan.bridges, from, m.pos, 0.0).filter_map(|b| b.enter(from, m.pos)).reduce(f32::min);
            let h = ground.height(m.pos.x, m.pos.z);
            let step = m.pos - from;
            let nearest = from + step * ((m.at - from).dot(step) / step.length_squared().max(1e-4)).clamp(0.0, 1.0);
            let ends = wall.is_some() || m.pos.y <= h;
            // In flat, it may touch the ground just before the wheels.
            let there = nearest.distance(m.at) < if ends { MISSILE_KILLS } else { MISSILE_FUSE } && (ends && wall.is_none() || (m.pos - m.at).dot(step) >= 0.0);
            if !ends && !there && m.age < 25.0 { i += 1; continue; }
            // On what it flew to; against a wall, not on the roof over it.
            let pos = if there { m.at } else { wall.map_or(Vec3::new(m.pos.x, m.pos.y.max(h), m.pos.z), |t| from.lerp(m.pos, t)) };
            self.missiles.swap_remove(i);
            self.missile_bursts(pos);
        }
    }

    fn missile_bursts(&mut self, pos: Vec3) {
        self.events.push(Event::Burst { pos });
        self.crumble(pos, ruin::MISSILE);
        self.blast_trees(pos, timber::HELLFIRE);
        self.among_people(pos, true, true);
        for (k, t) in self.plan.targets.iter_mut().enumerate().filter(|(_, t)| t.alive()) {
            let d = t.centre().distance(pos);
            t.health -= if d < MISSILE_KILLS { 2.0 } else { (1.0 - (d - MISSILE_KILLS) / 12.0).max(0.0) * 0.6 };
            if !t.alive() && t.kind == TargetKind::Man { self.events.push(Event::Felled { target: k, from: pos, force: (1.35 - d / 12.0).max(0.1) }); }
            if !t.alive() { self.events.push(Event::Destroyed { target: k }); }
        }
    }

    /// What stands there breaks; `loose` says which pieces, until the next tick.
    pub(crate) fn crumble(&mut self, pos: Vec3, (power, reach): (f32, f32)) {
        if self.plan.houses.is_empty() { return; }
        self.loose.extend(self.plan.houses.hit(pos, power, reach));
    }

    /// What a weapon does where the camera looks, `off` radians beside it
    /// (tests and pictures): `None` a shell of the gun, else a rocket or a missile.
    pub fn strike(&mut self, weapon: Option<hydra::Weapon>, off: Vec2, ground: &dyn Ground) -> Option<Vec3> {
        let from = self.body.point(TADS);
        let d = self.tads_direction();
        let right = d.cross(Vec3::Y).normalize();
        let dir = (d + right * off.x.tan() + right.cross(d) * off.y.tan()).normalize();
        let pos = from + dir * self.surface(from, dir, ground)?;
        match weapon { None => self.impact(pos), Some(hydra::Weapon::Hydra) => self.hydra_bursts(pos), Some(_) => self.missile_bursts(pos) }
        Some(pos)
    }

    /// The gun barrel's direction in the world.
    pub fn gun_direction(&self) -> Vec3 { self.body.rot * turret_direction(self.turret) }

    #[cfg(test)]
    pub(crate) fn shell_at(&mut self, pos: Vec3) { self.impact(pos); }

    fn impact(&mut self, pos: Vec3) {
        let mut hit = false;
        // Of what the gun stops one in four goes up at once; most burn for some
        // seconds first, and some burn out.
        let dice = (self.tick as u32).wrapping_mul(0x9e37_79b9) >> 8;
        let fuse = match dice as f32 / (1u32 << 24) as f32 { r if r < 0.25 => 0.0, r if r < 0.70 => 1.5 + (r - 0.25) * 9.0, _ => f32::INFINITY };
        for (k, t) in self.plan.targets.iter_mut().enumerate() {
            if !t.alive() { continue; }
            let d = (t.pos - pos).length();
            if d < 5.0 {
                t.health -= (0.34 * (1.0 - d / 5.0) + 0.08) / t.armour();
                // A man is no steel: round him the shell bursts on the ground.
                hit |= t.kind != TargetKind::Man;
                if !t.alive() && t.kind == TargetKind::Man { self.events.push(Event::Felled { target: k, from: pos, force: (1.15 - d.min(t.centre().distance(pos)) / MAN_REACH).max(0.0) }); }
                if !t.alive() {
                    if t.kind != TargetKind::Man { t.fuse = fuse; }
                    self.events.push(if t.burning() { Event::Disabled { target: k } } else { Event::Destroyed { target: k } });
                }
            }
        }
        self.events.push(Event::Impact { pos, hit });
        self.crumble(pos, ruin::SHELL);
        self.among_people(pos, false, true);
        self.blast_trees(pos, timber::SHELL);
    }

    /// Seconds on the clock the people in the streets walk by.
    pub fn clock(&self) -> f32 { self.tick as f32 / TICK_HZ }

    /// Somebody shoots there: whoever walks near runs.
    fn gunfire(&mut self, from: Vec3) { let time = self.clock(); if let Some(c) = self.plan.people_mut() { c.cannon(from, time); }
        if let Some(t) = &mut self.plan.traffic { t.gunfire(from); }
    }

    /// What goes off in the town does something to the people there, whether it
    /// was one of `ours` or not.
    pub(crate) fn among_people(&mut self, pos: Vec3, missile: bool, ours: bool) {
        let time = self.clock();
        for k in self.plan.traffic.as_mut().map_or(Vec::new(), |t| t.bang(pos, missile)) {
            let at = self.plan.traffic.as_ref().unwrap().place(k, 1.0).0;
            self.events.push(Event::CarHit { pos: at });
            // Somebody was in it.
            if let Some(c) = self.plan.people_mut().filter(|_| ours) { c.crowd.hit += 1; self.events.push(Event::Civilian { pos: at, fell: 1 }); }
        }
        if let Some(e) = self.plan.exfil.as_mut().filter(|_| ours) {
            let reach = if missile { city::MISSILE } else { city::SHELL };
            if e.hit(pos, reach, time) > 0 { self.events.push(Event::Team(exfil::Say::Ours)); }
            else if e.step < exfil::Step::Aboard && e.people.iter().any(|f| !f.down && f.pos.distance(pos) < reach + 9.0) { self.events.push(Event::Team(exfil::Say::Close)); }
        }
        let Some(c) = self.plan.people_mut() else { return };
        let fell = if missile { c.missile(pos, time) } else { c.shell(pos, time) };
        if !ours {
            c.crowd.hit -= fell;
            if fell > 0 { self.events.push(Event::Murder { pos }); }
            return;
        }
        if fell > 0 { self.events.push(Event::Civilian { pos, fell }); }
        if let Some(s) = c.standoff.as_mut().filter(|s| s.mood < city::Mood::Shooting) {
            // Our shell among them before they did anything.
            if fell > 0 { s.first = true; } else if s.square.distance(pos) < 160.0 { self.events.push(Event::HoldFire); }
        }
        if c.loss().is_some() && matches!(self.progress.phase, Phase::Transit | Phase::Engage) { self.progress.phase = Phase::Failed; }
    }

    /// The soldiers and the marchers: warning shots, then they take aim, then
    /// they shoot into the crowd until somebody stops them.
    fn standoff(&mut self, dt: f32) {
        let (time, me, dice) = (self.clock(), self.body.pos, self.random());
        let Some(c) = &mut self.plan.city else { return };
        let Some(s) = &mut c.standoff else { return };
        if self.progress.phase != Phase::Engage { return; }
        if s.came.is_none() {
            if me.distance(s.square) < 700.0 { (s.came, s.opens) = (Some(time), time + s.calm[0] + (s.calm[1] - s.calm[0]) * dice); }
            return;
        };
        if s.mood < city::Mood::Shooting && self.plan.targets[c.foes.clone()].iter().any(|t| t.present && t.health < 1.0) { s.first = true; self.progress.phase = Phase::Failed; return; }
        let mood = if time >= s.opens { city::Mood::Shooting } else if time > s.opens - 4.0 { city::Mood::Aiming } else if time > s.warns() { city::Mood::Warned } else { city::Mood::Calm };
        if mood > s.mood {
            s.mood = mood;
            self.events.push(Event::Tension(mood));
            // The warning goes off as one: weapons up, then a salvo together.
            for k in c.foes.clone() { self.enemy_cooldown[k] = if mood == city::Mood::Warned { 0.9 + k as f32 * 0.37 % 0.3 } else { k as f32 * 0.37 % 2.6 }; }
            // Whoever shoots into the crowd from the rank before it, everybody sees.
            if mood == city::Mood::Shooting {
                let Some(c) = &self.plan.city else { return };
                let rank: Vec<usize> = c.foes.clone().filter(|&k| self.plan.targets[k].alive() && c.at_people(&self.plan.targets[k], k)).collect();
                for k in rank { self.tell(k); }
                return;
            }
        }
        if !matches!(s.mood, city::Mood::Warned | city::Mood::Shooting) { return; }
        let shooting = s.mood == city::Mood::Shooting;
        if !shooting && !s.warning(time) { return; }
        let square = s.square;
        let mut salvo = None;
        for k in c.foes.clone() {
            let Some(c) = &self.plan.city else { return };
            let t = &self.plan.targets[k];
            if !t.alive() || !c.at_people(t, k) || !shooting && k % 5 != 0 { continue; }
            let from = t.pos + Vec3::Y * if t.kind == TargetKind::Man { 1.45 } else { 2.0 };
            self.enemy_cooldown[k] -= dt;
            if self.enemy_cooldown[k] > 0.0 { continue; }
            let luck = [self.random(), self.random(), self.random()];
            self.enemy_cooldown[k] = if shooting { 0.35 + 1.5 * luck[1] } else { salvo = Some(from); city::SALVO };
            self.events.push(Event::EnemyShot { target: k });
            let mut aim = if shooting { square + Vec3::new(luck[0] - 0.5, 0.03, luck[2] - 0.5) * 34.0 } else { from + Vec3::new(luck[0] - 0.5, 1.6, luck[2] - 0.5) * 60.0 };
            // Most shots miss: fear is what they are for.
            if shooting && luck[1] < 0.09 {
                if let Some(at) = self.plan.city.as_mut().and_then(|c| c.volley(from, luck[0], time)) { self.events.push(Event::Murder { pos: at }); aim = at + Vec3::Y; }
            }
            // Who shoots at people is who they run from.
            else if shooting {
                if let Some(c) = &mut self.plan.city { c.rifle(from, time); }
                if let Some(t) = &mut self.plan.traffic { t.gunfire(from); }
            }
            let way = (aim - from).normalize_or(Vec3::Y);
            self.rounds.push(Round { pos: from + way * 1.2, vel: way * 700.0, age: 0.0, enemy: true, heavy: false });
        }
        // Those in front give way to it.
        if let (Some(from), Some(c)) = (salvo, &mut self.plan.city) { c.warn(from, time); }
        if self.plan.city.as_ref().is_some_and(|c| c.loss().is_some()) { self.progress.phase = Phase::Failed; }
    }

    /// What the soldier `k` points his weapon at, if not at the aircraft.
    pub fn threatens(&self, k: usize) -> Option<Vec3> {
        let c = self.plan.city.as_ref().filter(|c| c.foes.contains(&k))?;
        let s = c.standoff.as_ref()?;
        let t = &self.plan.targets[k];
        (s.mood < city::Mood::Shooting && c.before_people(t) || c.at_people(t, k)).then(|| {
            // Straight ahead, low until they mean it; up for the warning.
            let ahead = c.site.inside(self.plan.targets[k].pos) - city::Site::block(city::SQUARES[2]);
            c.site.place(city::Site::block(city::SQUARES[2]) + Vec2::new(ahead.x * 0.7, 10.0)) + Vec3::Y * match s.mood { city::Mood::Calm => 0.0, city::Mood::Warned if k % 5 == 0 && s.warning(self.clock()) => 24.0, _ => 1.4 }
        })
    }
    /// What one of the enemy has his weapon on, other than the aircraft: the
    /// people of the town, or the car he waits for.
    pub fn aims_at(&self, k: usize) -> Option<Vec3> {
        if let Some(e) = &self.plan.escort {
            let (car, t) = (&self.plan.targets[e.car], &self.plan.targets[k]);
            let far = car.pos.distance(t.pos);
            // Once it is near it comes first; until then whoever is nearest.
            if car.standing() && (far < 130.0 || far < 330.0 && far < self.body.pos.distance(t.pos)) { return Some(car.centre()); }
        }
        self.threatens(k)
    }
    /// Nobody may shoot at the soldiers yet.
    pub fn hold_fire(&self) -> bool { self.plan.city.as_ref().is_some_and(|c| c.hold_fire()) }

    /// The attack has started, but the helicopter has not yet been cleared.
    /// Separate from hold_fire: the soldiers and the ground team act immediately.
    pub fn awaiting_clearance(&self) -> bool {
        self.plan.city.as_ref().and_then(|c| c.standoff.as_ref())
            .is_some_and(|s| s.mood == city::Mood::Shooting && self.clock() < s.opens + 4.1)
    }

    /// The town's cars drive on while somebody can see them.
    fn traffic(&mut self, dt: f32) {
        let (time, me) = (self.clock(), self.body.pos);
        let shooting = self.plan.city.as_ref().and_then(|c| c.standoff.as_ref()).filter(|s| s.mood == city::Mood::Shooting).map(|s| time - s.opens);
        let Some(t) = &mut self.plan.traffic else { return };
        if let Some(pos) = shooting.and_then(|since| t.rise(since)) { self.events.push(Event::Torched { pos }); }
        if me.distance(t.site.at) > TRAFFIC_SEEN { return; }
        let site = t.site;
        let others: Vec<Vec2> = self.plan.targets.iter().filter(|t| t.present && t.kind != TargetKind::Man && t.pos.distance(site.at) < 400.0).map(|t| site.inside(t.pos))
            .chain(self.plan.exfil.iter().filter(|e| e.step == exfil::Step::Moving).flat_map(|e| &e.people).filter(|f| !f.down).map(|f| site.inside(f.pos))).collect();
        t.tick(&others, time, dt);
    }

    /// The armed men in the town shoot when the aircraft comes near, in bursts,
    /// and only at what they see between the houses. It gives them away.
    fn town(&mut self, ground: &dyn Ground, dt: f32) {
        let Some(c) = &self.plan.city else { return };
        let march = c.standoff.is_some();
        if self.crashed || self.on_ground || c.hold_fire() { return; }
        let (me, time) = (self.body.pos, self.clock());
        for k in c.foes.clone() {
            let Some(c) = &self.plan.city else { return };
            let t = &self.plan.targets[k];
            let man = t.kind == TargetKind::Man;
            let from = t.pos + Vec3::Y * if man { 1.45 } else { 2.0 };
            let range = me.distance(from);
            if !t.alive() || t.kind == TargetKind::Aa || march && c.at_people(t, k) || range > if man { 300.0 } else { 420.0 } { continue; }
            self.enemy_cooldown[k] -= dt;
            if self.enemy_cooldown[k] > 0.0 { continue; }
            // A second of shots, then a while of nothing, each in their own time.
            let beat = (time + k as f32 * 1.37) % 4.3;
            if beat > 0.9 { self.enemy_cooldown[k] = 4.3 - beat; continue; }
            if !self.seen_by(k) || !self.sees(from, me, ground) { self.enemy_cooldown[k] = 0.5; continue; }
            self.enemy_cooldown[k] = 0.12;
            let to = me + self.body.vel * (range / 700.0) - from;
            let spread = Vec3::new(self.random() - 0.5, self.random() - 0.5, self.random() - 0.5) * 0.07;
            self.rounds.push(Round { pos: from + to.normalize_or(Vec3::Y) * 2.0, vel: (to.normalize_or(Vec3::Y) + spread).normalize() * 700.0, age: 0.0, enemy: true, heavy: false });
            self.events.push(Event::EnemyShot { target: k });
            if let Some(c) = self.plan.city.as_mut().filter(|_| beat < 0.13) { c.rifle(from, time); }
        }
    }

    /// No house or bridge between the two.
    fn unwalled(&self, from: Vec3, to: Vec3) -> bool {
        self.plan.houses.walls(&self.plan.bridges, from, to, 0.0).all(|b| b.enter(from, to).is_none())
    }

    /// Neither land nor walls between the two.
    fn sees(&self, from: Vec3, to: Vec3, ground: &dyn Ground) -> bool {
        self.unwalled(from, to)
            && (1..12).all(|s| { !ground.holds(from.lerp(to, s as f32 / 12.0)) })
    }

    fn enemies(&mut self, ground: &dyn Ground, dt: f32) {
        // In the town they keep quiet until it has come to shooting.
        if self.crashed || self.hold_fire() { return; }
        let me = self.body.pos;
        for k in 0..self.plan.targets.len() {
            let t = &self.plan.targets[k];
            if t.kind != TargetKind::Aa || !t.alive() { continue; }
            let from = t.pos + Vec3::Y * 2.0;
            let range = (me - from).length();
            // Those round the town keep it closed, not the base.
            if range > if self.plan.city.is_some() { 1100.0 } else { 1600.0 } || self.on_ground { continue; }
            // Line of sight over the terrain.
            let clear = (1..16).all(|s| { !ground.holds(from.lerp(me, s as f32 / 16.0)) });
            self.enemy_cooldown[k] -= dt;
            if !clear || self.enemy_cooldown[k] > 0.0 { continue; }
            if !self.seen_by(k) || self.plan.city.is_some() && !self.sees(from, me, ground) { self.enemy_cooldown[k] = 0.4; continue; }
            self.enemy_cooldown[k] = 0.09 + if self.tick % 240 < 120 { 0.0 } else { 2.0 };
            // Lead the target, with a spread that tightens as it closes.
            let flight_time = range / 900.0;
            let aim = me + self.body.vel * flight_time + Vec3::Y * 0.5 * flight::GRAVITY * flight_time * flight_time;
            // Many guns stand round the town, close by: each alone is less sure.
            let spread = if self.plan.city.is_some() { 0.020 } else { 0.012 } + range / 1600.0 * 0.02;
            let jitter = Vec3::new(self.random() - 0.5, self.random() - 0.5, self.random() - 0.5) * 2.0 * spread;
            let dir = ((aim - from).normalize() + jitter).normalize();
            self.rounds.push(Round { pos: from, vel: dir * 900.0, age: 0.0, enemy: true, heavy: true });
            let time = self.clock();
            if self.tick % 60 < 10 && let Some(c) = &mut self.plan.city { c.cannon(from, time); }
            self.events.push(Event::EnemyShot { target: k });
        }
    }

    /// The car, those after it, and what they shoot.
    fn escort(&mut self, ground: &dyn Ground, dt: f32) {
        let Some(mut e) = self.plan.escort.take() else { return };
        let go = matches!(self.progress.phase, Phase::Transit | Phase::Engage);
        let own = [e.car, e.guards[0], e.guards[1]];
        let was = own.map(|k| self.plan.targets[k].standing());
        let sees: Vec<bool> = (0..self.plan.targets.len()).map(|k| self.seen_by(k)).collect();
        let shots = e.step(&mut self.plan.targets, self.body.pos, &sees, go, dt, |x, z| ground.land(x, z));
        for shot in shots {
            let to = shot.at - shot.from;
            if shot.rocket {
                // One in three goes wide.
                let off = Vec3::new(self.random() - 0.5, (self.random() - 0.4) * 0.5, self.random() - 0.5) * if self.random() < 0.33 { 0.16 } else { 0.015 };
                let vel = (to.normalize_or(Vec3::Y) + off).normalize() * escort::ROCKET_SPEED;
                self.rockets.push(Missile { pos: shot.from, prev: shot.from, vel, age: 0.0, target: None, at: shot.at, free: false });
                self.events.push(Event::Rocket { pos: shot.from });
                self.gunfire(shot.from);
                continue;
            }
            let spread = Vec3::new(self.random() - 0.5, self.random() - 0.3, self.random() - 0.5) * 0.05;
            self.rounds.push(Round { pos: shot.from, vel: (to.normalize_or(Vec3::Y) + spread).normalize() * 700.0, age: 0.0, enemy: true, heavy: false });
            self.events.push(Event::EnemyShot { target: shot.target });
            self.gunfire(shot.from);
        }
        self.fly_rockets(&mut e, ground, dt);
        let village = self.plan.village;
        for k in std::mem::take(&mut e.sighted) { self.hint(k); }
        for k in std::mem::take(&mut e.called) { self.tell(k); }
        // Command calls in what it knows of the road ahead.
        let car = self.plan.targets[e.car].pos;
        let near = |a: &spotting::Area| a.at.distance(car) < HEADS_UP && e.s > 0.0;
        if self.plan.areas.iter().any(|a| !a.told && near(a)) {
            for a in self.plan.areas.iter_mut().filter(|a| near(a)) { a.told = true; }
            self.events.push(Event::Call { call: escort::Call::Area });
        }
        if let Some(i) = self.plan.tips.iter().position(near) {
            let tip = self.plan.tips.remove(i);
            self.plan.areas.push(tip.narrow());
            self.events.push(Event::Call { call: escort::Call::Exact });
        }
        for call in e.radio(&self.plan.targets, village) { self.events.push(Event::Call { call }); }
        for (k, was) in own.into_iter().zip(was) { if was && !self.plan.targets[k].standing() { self.events.push(Event::Destroyed { target: k }); } }
        self.plan.objective = self.plan.targets[e.car].pos;
        if let Some(w) = self.plan.waypoints.last_mut() { w.pos = self.plan.objective; }
        self.plan.escort = Some(e);
    }

    /// Rockets of the enemy fly straight and burst on the car, the aircraft or
    /// the ground.
    fn fly_rockets(&mut self, e: &mut escort::Escort, ground: &dyn Ground, dt: f32) {
        let mut i = 0;
        while i < self.rockets.len() {
            let r = &mut self.rockets[i];
            r.prev = r.pos;
            r.pos += r.vel * dt;
            r.age += dt;
            let (pos, age) = (r.pos, r.age);
            // Of the three cars the one it comes nearest to.
            let k = [e.car, e.guards[0], e.guards[1]].into_iter().filter(|k| self.plan.targets[*k].standing()).min_by(|a, b| { let far = |k: &usize| self.plan.targets[*k].centre().distance(pos); far(a).total_cmp(&far(b)) }).unwrap_or(e.car);
            let car = &mut self.plan.targets[k];
            let on_car = car.standing() && car.centre().distance(pos) < 2.4;
            let on_us = self.body.pos.distance(pos) < 4.0;
            if !on_car && !on_us && !ground.holds(pos) && age < 7.0 { i += 1; continue; }
            self.rockets.swap_remove(i);
            // Beside the car it still costs something.
            let near = (1.0 - (car.centre().distance(pos) - 2.4).max(0.0) / 6.0).max(0.0);
            if near > 0.0 && car.standing() { car.health -= escort::ROCKET_HIT * near; if k == e.car { e.since_hit = 0.0; } }
            if on_us {
                self.damage += 0.4;
                self.since_hit = 0.0;
                self.events.push(Event::Hit { pos });
                if self.damage >= 1.0 && !self.crashed { self.break_up(); }
            }
            self.events.push(Event::RocketBurst { pos });
            self.among_people(pos, true, false);
        }
    }

    fn mission(&mut self, dt: f32) {
        let p = &mut self.progress;
        if matches!(p.phase, Phase::Complete | Phase::Failed) { return; }
        p.seconds += dt;
        // Checklist steps latch in order.
        while let Some(k) = self.progress.current_step() {
            if self.check(&self.plan.checklist[k].check.clone()) { self.progress.done[k] = true; } else { break; }
        }
        let p = &mut self.progress;
        if p.phase == Phase::StartUp && !self.on_ground && self.body.pos.y - self.plan.base.y > 3.0 {
            p.phase = Phase::Transit;
            self.show_weapons();
        }
        // The lesson keeps its own order (lesson.rs).
        if self.plan.lesson.is_some() { return; }
        let p = &mut self.progress;
        let here = Vec2::new(self.body.pos.x, self.body.pos.z);
        // A ring counts when flown through, near enough, or past: nobody has
        // to turn back for one.
        let at = |i: usize| self.plan.waypoints.get(i).map(|w| Vec2::new(w.pos.x, w.pos.z));
        while let Some(ring) = at(p.waypoint) {
            let past = at(p.waypoint + 1).is_some_and(|next| here.distance(next) < ring.distance(next));
            if here.distance(ring) > 90.0 && !past { break; }
            let i = p.waypoint;
            if !p.reached[i] { p.reached[i] = true; self.events.push(Event::Waypoint { index: i }); }
            if i + 1 == self.plan.waypoints.len() { break; }
            p.waypoint = i + 1;
        }
        if let Some(e) = &self.plan.escort {
            if p.phase == Phase::Transit { p.phase = Phase::Engage; }
            if !self.plan.targets[e.car].standing() { p.phase = Phase::Failed; }
            else if e.arrived() { p.phase = Phase::Complete; self.events.push(Event::Complete); }
            return;
        }
        if let Some(c) = &self.plan.column {
            if p.phase == Phase::Transit { p.phase = Phase::Engage; }
            // Whoever got off is no threat to the house by themselves.
            if c.gone(&self.plan.targets) { p.phase = Phase::Complete; self.events.push(Event::Complete); }
            else if c.arrived(&self.plan.targets) { p.phase = Phase::Failed; }
            return;
        }
        let obj = Vec2::new(self.plan.objective.x, self.plan.objective.z);
        if p.phase == Phase::Transit && here.distance(obj) < self.plan.objective_radius + 1200.0 { p.phase = Phase::Engage; }
        // The team brings the leader to the car: then it is done.
        if let Some(e) = &self.plan.exfil {
            if p.phase == Phase::Engage {
                if e.lost() { p.phase = Phase::Failed; }
                else if e.step == exfil::Step::Aboard { p.phase = Phase::Complete; self.events.push(Event::Complete); return; }
                if e.step == exfil::Step::Moving && let Some(w) = self.plan.waypoints.last_mut() { w.pos = e.leader().pos; }
            }
        }
        // Round the town the way leads to the nearest gun that is left.
        if self.plan.city.as_ref().is_some_and(|c| c.hunt) {
            let guns = || self.plan.targets.iter().filter(|t| t.kind == TargetKind::Aa && t.alive());
            if p.phase == Phase::Engage && !guns().any(|t| t.pos == self.plan.objective) {
                let Some(next) = guns().map(|t| t.pos).min_by(|a, b| a.distance(self.body.pos).total_cmp(&b.distance(self.body.pos))) else {
                    p.phase = Phase::Complete;
                    self.events.push(Event::Complete);
                    return;
                };
                self.plan.objective = next;
                if let Some(w) = self.plan.waypoints.last_mut() { w.pos = next; }
            }
        }
        // Over the town command says what it knows.
        if p.phase == Phase::Engage && self.plan.city.is_some() && self.plan.areas.iter().chain(&self.plan.tips).any(|a| !a.told) {
            for a in &mut self.plan.areas { a.told = true; }
            let tips = std::mem::take(&mut self.plan.tips);
            self.plan.areas.extend(tips.into_iter().map(spotting::Area::narrow));
        }
        let p = &mut self.progress;
        // Command helps with those nobody finds.
        let hidden = p.phase == Phase::Engage && self.plan.targets.iter().zip(&self.intel).enumerate().all(|(k, (t, _))| !t.alive() || !self.fresh(k));
        self.searching = if hidden { self.searching + dt } else { 0.0 };
        if self.searching > SEARCH { self.searching = 0.0; self.narrow_down(); }
        let p = &mut self.progress;
        if p.phase == Phase::Engage && self.plan.escort.is_none() && self.plan.exfil.is_none() && self.plan.targets.iter().all(|t| !t.alive()) {
            p.phase = Phase::Complete;
            self.events.push(Event::Complete);
        }
    }

    pub fn state_json(&self) -> serde_json::Value {
        let b = &self.body;
        serde_json::json!({
            "tick": self.tick, "phase": self.progress.phase, "flying": self.flying, "crashed": self.crashed, "on_ground": self.on_ground,
            "pos": b.pos.to_array(), "heading_deg": b.heading().to_degrees(), "pitch_deg": b.pitch().to_degrees(), "bank_deg": b.bank().to_degrees(),
            "speed": b.vel.length(), "vertical_speed": b.vel.y, "nr": self.systems.nr, "collective": self.controls.collective,
            "engines": self.systems.engines, "levers": self.systems.levers, "apu": self.systems.apu,
            "cautions": self.systems.cautions.iter().map(|c| c.text()).collect::<Vec<_>>(),
            "step": self.progress.current_step().map(|k| self.plan.checklist[k].text.clone()),
            "waypoint": self.progress.waypoint, "targets_left": self.plan.targets.iter().filter(|t| t.alive()).count(),
            "houses": self.plan.houses.len(), "lesson": self.plan.lesson.as_ref().map(|l| serde_json::json!({ "at": l.at, "task": l.task(), "took": l.took, "catches": l.catches, "car": l.car, "shield": l.shield, "flies": l.flies })), "car": self.plan.escort.as_ref().map(|e| (e.done(), self.plan.targets[e.car].health)), "damage": self.damage, "closing": self.closing, "rounds": self.rounds_left, "sight": self.sight, "tads": self.tads.to_array(), "tads_zoom": self.tads_zoom, "track": self.track, "mark": self.mark.map(|m| m.to_array()), "fatal": self.fatal, "head_aim": self.head_aim, "missiles_left": self.missiles_left, "missiles": self.missiles.len(), "weapon": self.weapon, "hydras_left": self.hydras_left, "laser": self.laser, "vision": self.vision,
        })
    }
}

impl World {
    /// The TADS line of sight in the world.
    /// In the air the engines run: the pilot's display with their page is free
    /// for the weapons.
    pub fn show_weapons(&mut self) {
        for m in &mut self.mfd[Seat::Pilot.index()] { if m.page == Page::Eng { m.page = Page::Wpn; } }
    }

    /// The pilot's display `side` shows the gunner's camera.
    pub fn camera_on(&self, side: usize) -> bool {
        let seat = Seat::Pilot.index();
        self.systems.mfd_on(seat, side) && self.mfd[seat][side].page == Page::Cam
    }

    /// How far the camera is zoomed in between the last two ticks.
    pub fn zoom(&self, alpha: f32) -> f32 { self.prev_zoom + (self.tads_zoom - self.prev_zoom) * alpha }

    /// Where the gunner looks, for the pilot to watch along: angles in the
    /// body frame between the last two ticks, and the zoom. That is the sight, or the gun when it follows
    /// the helmet.
    pub fn gunner_line(&self, alpha: f32) -> (Vec2, f32) {
        let line = if self.steady() { (self.prev_tads + self.prev_pan).lerp(self.tads + self.pan, alpha) } else { self.prev_turret.lerp(self.turret, alpha) };
        (line, self.zoom(alpha))
    }

    pub fn tads_direction(&self) -> Vec3 { self.body.rot * turret_direction(self.tads) }
}

/// Barrel direction in the body frame for a turret azimuth and elevation.
pub fn turret_direction(t: Vec2) -> Vec3 {
    Vec3::new(t.x.sin() * t.y.cos(), t.y.sin(), -t.x.cos() * t.y.cos())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight::Flat;

    fn press(w: &mut World, seat: Seat, id: &str, g: &dyn Ground) {
        let i = w.cockpit.find(seat, id).unwrap_or_else(|| panic!("no {id}"));
        let mut input = [SeatInput::default(); 2];
        input[seat.index()].press = Some(i);
        w.tick(input, g);
    }
    fn wait(w: &mut World, seconds: f32, input: [SeatInput; 2], g: &dyn Ground) { for _ in 0..(seconds * TICK_HZ) as usize { w.tick(input, g); } }

    /// Every view marks one place: where a round fired now really comes down,
    /// before the first shot as after it, hovering, at speed and on a lock.
    #[test]
    fn the_guns_mark_is_where_the_rounds_land() {
        let g = Flat(0.0);
        for (vel, locked) in [(Vec3::ZERO, false), (Vec3::new(30.0, 0.0, -25.0), false), (Vec3::new(0.0, -3.0, -40.0), true)] {
            let mut w = hovering(Vec3::new(0.0, 120.0, 0.0));
            (w.systems.master_arm, w.systems.gun) = (false, false);
            w.body.vel = vel;
            w.turret = Vec2::new(0.3, -0.2);
            if locked { w.mark = Some(Vec3::new(200.0, 0.0, -500.0)); w.turret = w.fire_solution(Vec3::NEG_Z); }
            let mark = w.lands(&g);
            assert!(mark.y.abs() < 0.2, "on the ground, not at {mark}");
            if let Some(at) = w.mark { assert!(mark.distance(at) < 3.0, "{mark} and not {at}"); }
            // The round itself, as `gun` fires it, in small steps.
            let (mut p, mut v) = (w.body.point(TURRET), w.gun_direction() * GUN_SPEED + w.body.vel);
            while p.y > 0.0 { v.y -= flight::GRAVITY * 0.001; p += v * 0.001; }
            assert!(p.distance(mark) < 2.0, "it lands at {p}, marked is {mark}");
        }
    }

    /// The pilot switches between eyes and goggles; the thermal camera is the
    /// gunner's and never colours what the eyes see.
    #[test]
    fn thermal_belongs_to_the_gunners_sight() {
        let g = Flat(100.0);
        let mut w = World::on_flat(100.0);
        for id in ["battery", "boost_pump", "apu", "apu"] { press(&mut w, Seat::Pilot, id, &g); }
        wait(&mut w, 12.0, [SeatInput::default(); 2], &g);
        assert!(w.systems.ac());
        let seen = |w: &mut World, seat: Seat| [0; 3].map(|_| { press(w, seat, "vision", &g); w.vision[seat.index()] });
        assert_eq!(seen(&mut w, Seat::Pilot), [Vision::Nvg, Vision::Day, Vision::Nvg]);
        assert_eq!(seen(&mut w, Seat::Gunner), [Vision::Nvg, Vision::Flir, Vision::FlirBlack]);
        assert_eq!(Vision::Flir.worn(), Vision::Day);
    }

    /// The checklist from mission.luau, switch by switch, ends in a hover.
    #[test]
    fn a_crew_starts_up_by_the_checklist_and_lifts_off() {
        let g = Flat(100.0);
        let mut w = World::on_flat(100.0);
        let idle = [SeatInput::default(); 2];
        wait(&mut w, 2.0, idle, &g);
        assert!(w.on_ground && !w.crashed);
        let p = Seat::Pilot;
        for id in ["battery", "anti_collision", "boost_pump", "apu", "apu"] { press(&mut w, p, id, &g); }
        wait(&mut w, 12.0, idle, &g);
        for id in ["mfd_l", "mfd_r"] { press(&mut w, p, id, &g); press(&mut w, Seat::Gunner, id, &g); }
        press(&mut w, p, "rotor_brake", &g);
        for (start, lever) in [("eng1_start", "lever1"), ("eng2_start", "lever2")] {
            press(&mut w, p, start, &g);
            wait(&mut w, 7.0, idle, &g);
            press(&mut w, p, lever, &g);
            wait(&mut w, 14.0, idle, &g);
        }
        for id in ["gen1", "gen2", "apu", "lever1", "lever2"] { press(&mut w, p, id, &g); }
        wait(&mut w, 12.0, idle, &g);
        for id in ["sas", "park_brake", "cyclic"] { press(&mut w, p, id, &g); }
        assert_eq!(w.progress.current_step().map(|k| w.plan.checklist[k].check.as_str()), Some("airborne"), "{}", w.state_json());
        let mut up = idle;
        up[0].collective = 1.0;
        wait(&mut w, 2.5, up, &g);
        wait(&mut w, 3.0, idle, &g);
        assert!(!w.on_ground, "{}", w.state_json());
        assert!(!w.crashed);
        assert_eq!(w.progress.current_step(), None);
        assert_eq!(w.progress.phase, Phase::Transit);
        assert_eq!(w.mfd[0].map(|m| m.page), [Page::Wpn, Page::Tsd], "the weapons come up for the pilot");
        assert_eq!(w.gunner_line(1.0), (w.turret, 0.0), "it follows the gun while the gunner aims by helmet");
    }

    #[test]
    fn nothing_happens_without_the_battery() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0);
        for id in ["apu", "apu", "eng1_start"] { press(&mut w, Seat::Pilot, id, &g); }
        wait(&mut w, 5.0, [SeatInput::default(); 2], &g);
        assert_eq!(w.systems.apu, 0.0);
        assert_eq!(w.systems.engines[0].state, EngineState::Off);
        assert!(w.systems.cautions.is_empty(), "dark cockpit shows no cautions");
    }

    #[test]
    fn the_gunner_cannot_touch_the_pilots_switches() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0);
        let i = w.cockpit.find(Seat::Pilot, "battery").unwrap();
        let mut input = [SeatInput::default(); 2];
        input[1].press = Some(i);
        w.tick(input, &g);
        assert!(!w.systems.battery);
        assert!(matches!(w.events[..], [Event::Refused { seat: 1, .. }]));
    }

    #[test]
    fn the_gunner_hits_a_truck_from_a_hover() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0).hot();
        let truck = w.plan.targets.iter().position(|t| t.kind == TargetKind::Truck).unwrap();
        let tp = w.plan.targets[truck].pos;
        // Hover 600 m away, 80 m up, nose towards the truck.
        let from = tp + Vec3::new(0.0, 80.0, 600.0);
        w.body = Body::parked(from, 0.0);
        w.on_ground = false;
        w.systems.master_arm = true;
        w.systems.gun = true;
        w.flying = Some(Seat::Pilot);
        w.controls.collective = w.frame.hover_collective;
        w.centre = 1.0;
        let mut hits = 0;
        for _ in 0..(6.0 * TICK_HZ) as usize {
            // Look at the truck: the gun works out drop and lead itself.
            let aim = w.body.rot.inverse() * (w.plan.targets[truck].centre() - w.body.point(w.eye(Seat::Gunner))).normalize();
            let mut input = [SeatInput::default(); 2];
            input[1].look = aim;
            input[1].fire = true;
            w.tick(input, &g);
            hits += w.events.iter().filter(|e| matches!(e, Event::Impact { hit: true, .. })).count();
        }
        assert!(hits > 0, "no hits; {}", w.state_json());
        assert!(!w.plan.targets[truck].alive());
    }

    /// Through the nose sight: lock, let the tracker hold it in a drifting
    /// hover, and fire. Slewing lets go.
    #[test]
    fn the_tracker_holds_a_truck_and_the_gun_hits_it() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0).hot();
        let truck = w.plan.targets.iter().position(|t| t.kind == TargetKind::Truck).unwrap();
        let from = w.plan.targets[truck].pos + Vec3::new(0.0, 110.0, 1100.0);
        w.body = Body::parked(from, 0.0);
        w.body.vel = Vec3::new(6.0, 0.0, 0.0);
        w.on_ground = false;
        w.systems.master_arm = true;
        w.systems.gun = true;
        w.flying = Some(Seat::Pilot);
        w.controls.collective = w.frame.hover_collective;
        w.centre = 1.0;
        w.sight = Sight::Tads;
        w.tads_zoom = 1.0;
        let to = |w: &World| angles(w.body.rot.inverse() * (w.plan.targets[truck].centre() - w.body.point(TADS)));
        w.tads = to(&w) + Vec2::new(-0.012, 0.004);
        let mut input = [SeatInput::default(); 2];
        input[1].lock = true;
        w.tick(input, &g);
        assert_eq!(w.track, Some(truck));
        input[1].lock = false;
        wait(&mut w, 1.0, input, &g);
        assert!((w.tads - to(&w)).length() < 0.002, "off by {}", (w.tads - to(&w)).length());
        let range = (w.plan.targets[truck].centre() - w.body.point(TADS)).length();
        assert!((w.laser.unwrap() - range).abs() < 5.0, "{:?} for {range}", w.laser);
        input[1].fire = true;
        let mut took = 0.0;
        while w.plan.targets[truck].alive() && took < 20.0 { wait(&mut w, 0.25, input, &g); took += 0.25; }
        assert!((2.0..10.0).contains(&took), "{took} s: {}", w.state_json());
        wait(&mut w, 0.1, input, &g);
        assert_eq!(w.track, None, "a dead target is let go");
    }

    /// The stick zooms evenly all the way in and out, stops when let go and at
    /// the ends; a press of the switch goes to the next step.
    #[test]
    fn the_camera_zooms_smoothly_with_the_stick() {
        let mut w = hovering(Vec3::ZERO);
        w.sight = Sight::Tads;
        let mut input = [SeatInput::default(); 2];
        let mut run = |w: &mut World, stick: f32, seconds: f32| {
            input[1].zoom = stick;
            for _ in 0..(seconds * TICK_HZ) as usize {
                let was = field_of_view(w.tads_zoom);
                w.tick(input, &Flat(0.0));
                let step = (field_of_view(w.tads_zoom) / was).ln().abs();
                assert!(step < 0.03, "a jump of {step} at {}", w.tads_zoom);
            }
        };
        run(&mut w, 0.1, 1.0);
        assert_eq!(w.tads_zoom, 0.0, "a stick that rests a little off its middle");
        run(&mut w, 1.0, 0.8);
        let part = w.tads_zoom;
        assert!((0.9..1.6).contains(&part), "{part}");
        run(&mut w, 0.0, 0.5);
        assert!((w.tads_zoom - part).abs() < 0.2, "it stops soon after");
        run(&mut w, 1.0, 3.0);
        assert_eq!((w.tads_zoom, field_of_view(w.tads_zoom)), (ZOOM_MAX, TADS_FOV[3]));
        run(&mut w, -1.0, 3.0);
        assert_eq!(w.tads_zoom, 0.0);
    }

    /// The lock takes what the crosshair is on or right beside, at every zoom,
    /// and nothing further off in the picture or behind a ridge.
    #[test]
    fn the_lock_takes_only_what_is_at_the_crosshair() {
        struct Ridge(f32);
        impl Ground for Ridge { fn height(&self, _: f32, z: f32) -> f32 { if (z - self.0).abs() < 40.0 { 200.0 } else { 0.0 } } }
        for zoom in 0..TADS_FOV.len() {
            let mut w = hovering(Vec3::ZERO);
            let from = w.plan.targets[0].pos + Vec3::new(0.0, 110.0, 1100.0);
            w.body = Body::parked(from, 0.0);
            // One vehicle: the others stand too close by for this.
            for t in &mut w.plan.targets[1..] { t.health = 0.0; }
            w.sight = Sight::Tads;
            w.tads_zoom = zoom as f32;
            let to = angles(w.body.rot.inverse() * (w.plan.targets[0].centre() - w.body.point(TADS)));
            for (off, ground, hit) in [(0.02, &Flat(0.0) as &dyn Ground, true), (0.30, &Flat(0.0), false), (0.0, &Ridge(from.z - 500.0), false)] {
                (w.track, w.mark) = (None, None);
                w.tell(0);
                w.tads = to + Vec2::new(off * TADS_FOV[zoom], 0.0);
                w.lock(ground);
                assert_eq!(w.track, hit.then_some(0), "zoom {zoom}, {off} of the picture off");
                // One nobody has found yet is only the ground under the crosshair.
                (w.track, w.mark, w.intel[0].known) = (None, None, false);
                w.lock(ground);
                assert!(w.track.is_none() && w.mark.is_some() && !w.knows(0));
            }
        }
    }

    /// With no vehicle near the crosshair the lock marks the ground: sight
    /// and gun stay on it while the aircraft drifts and turns.
    #[test]
    fn from_the_seat_the_stick_moves_the_mark_and_lets_it_stick_to_a_vehicle() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0).hot();
        let truck = w.plan.targets.iter().position(|t| t.kind == TargetKind::Truck).unwrap();
        let at = w.plan.targets[truck].pos;
        w.body = Body::parked(at + Vec3::new(0.0, 90.0, 700.0), 0.0);
        w.on_ground = false;
        w.flying = Some(Seat::Pilot);
        w.controls.collective = w.frame.hover_collective;
        w.centre = 1.0;
        w.mark = Some(at + Vec3::new(-60.0, 0.0, 0.0));
        let mut input = [SeatInput::default(); 2];
        w.tick(input, &g);
        // Looking about leaves it where it is.
        input[1].look = Vec3::new(0.6, 0.0, -0.8);
        for _ in 0..60 { w.tick(input, &g); }
        assert!((w.mark.unwrap().x - at.x + 60.0).abs() < 1.0);
        input[1].slew = Vec2::X;
        let mut ticks = 0;
        while w.locked().unwrap().x < at.x - 3.0 { w.tick(input, &g); ticks += 1; assert!(ticks < (4.0 * TICK_HZ) as i32, "{:?}", w.locked()); }
        assert!(w.track.is_none() && w.mark.unwrap().y.abs() < 0.5);
        input[1].slew = Vec2::ZERO;
        w.tick(input, &g);
        assert_eq!(w.track, Some(truck));
        // Pushed on, it comes loose again.
        input[1].slew = Vec2::X;
        for _ in 0..(0.5 * TICK_HZ) as usize { w.tick(input, &g); }
        assert!(w.track.is_none() && w.mark.unwrap().x > at.x + 4.0, "{:?}", w.mark);
    }

    #[test]
    fn a_marked_spot_holds_the_sight_and_the_gun() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0).hot();
        w.body = Body::parked(Vec3::new(3000.0, 90.0, 3000.0), 0.0);
        w.body.vel = Vec3::new(9.0, 0.0, -5.0);
        w.on_ground = false;
        w.flying = Some(Seat::Pilot);
        w.controls.collective = w.frame.hover_collective;
        w.centre = 1.0;
        w.sight = Sight::Tads;
        w.tads = Vec2::new(0.3, -0.12);
        let mut input = [SeatInput::default(); 2];
        input[1].lock = true;
        w.tick(input, &g);
        let mark = w.mark.expect("marks the ground");
        assert!(w.track.is_none() && mark.y.abs() < 0.5, "{mark}");
        input[1].lock = false;
        input[0].pedals = 0.3;
        input[1].fire = true;
        let mut near = 0;
        for _ in 0..(5.0 * TICK_HZ) as usize {
            w.tick(input, &g);
            near += w.events.iter().filter(|e| matches!(e, Event::Impact { pos, .. } if pos.distance(mark) < 12.0)).count();
        }
        let to = (mark - w.body.point(TADS)).normalize();
        assert!(w.tads_direction().angle_between(to) < 0.003);
        assert!(near > 20, "{near} rounds near the mark");
        // The stick turns the camera and the mark stays; the button lets go,
        // and the aim is where the camera looked.
        input[1].slew = Vec2::new(1.0, 0.0);
        wait(&mut w, 0.5, input, &g);
        assert_eq!(w.mark, Some(mark));
        assert!(w.tads_direction().angle_between((mark - w.body.point(TADS)).normalize()) < 0.003);
        let looked = w.gunner_line(1.0).0;
        assert!(looked.x - w.tads.x > 0.2, "{looked} for {}", w.tads);
        input[1].slew = Vec2::ZERO;
        input[1].lock = true;
        w.tick(input, &g);
        assert_eq!(w.locked(), None);
        assert!(w.tads.distance(looked) < 0.01, "{} for {looked}", w.tads);
    }

    /// Let go of the power stick in a climb: it levels off and stays there,
    /// also tilted into a fast run.
    #[test]
    fn a_centred_power_stick_keeps_the_height() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0).hot();
        w.body = Body::parked(Vec3::Y * 100.0, 0.0);
        w.body.vel.y = 5.0;
        w.on_ground = false;
        w.flying = Some(Seat::Pilot);
        w.controls.collective = 0.7;
        w.centre = 1.0;
        wait(&mut w, 6.0, [SeatInput::default(); 2], &g);
        let height = w.held_height.expect("holds a height");
        let mut run = [SeatInput::default(); 2];
        run[0].cyclic = Vec2::new(0.0, 1.0);
        wait(&mut w, 0.45, run, &g);
        run[0].cyclic = Vec2::ZERO;
        wait(&mut w, 12.0, run, &g);
        assert!(w.body.vel.length() > 25.0, "{}", w.state_json());
        assert!((w.body.pos.y - height).abs() < 4.0, "{} m from {height}", w.body.pos.y - height);
        let mut down = [SeatInput::default(); 2];
        down[0].collective = -1.0;
        wait(&mut w, 1.0, down, &g);
        assert!(w.body.vel.y < -1.0, "the stick still commands: {}", w.body.vel.y);
        // Up to climb, and the lever itself follows the stick back.
        down[0].collective = 1.0;
        wait(&mut w, 3.0, down, &g);
        assert!(w.body.vel.y > 2.0 && w.controls.collective > 0.95, "{}", w.state_json());
        down[0].collective = 0.0;
        wait(&mut w, 3.0, down, &g);
        assert!(w.body.vel.y.abs() < 1.0 && w.controls.collective < 0.75, "{}", w.state_json());
    }

    #[test]
    fn landing_too_hard_is_a_crash() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0);
        w.body.pos.y = 40.0;
        w.body.vel.y = -14.0;
        wait(&mut w, 3.0, [SeatInput::default(); 2], &g);
        assert!(w.crashed);
        assert_eq!(w.progress.phase, Phase::Failed);
        assert!(w.fatal.is_some_and(|v| v > 14.0), "{:?}", w.fatal);
        let at = w.body.pos;
        wait(&mut w, 1.0, [SeatInput::default(); 2], &g);
        assert_eq!(w.body.pos, at, "nothing bounces");
    }

    fn hovering(at: Vec3) -> World {
        let mut w = World::on_flat(0.0).hot();
        w.body = Body::parked(at, 0.0);
        w.on_ground = false;
        w.flying = Some(Seat::Pilot);
        w.controls.collective = w.frame.hover_collective;
        w.centre = 1.0;
        w
    }

    /// With their own eyes out of the cockpit, the gunner steers the gun by
    /// hand while the head looks anywhere, and locks the ground with it.
    #[test]
    fn the_gun_follows_the_hand_and_not_the_head() {
        let g = Flat(0.0);
        let mut w = hovering(Vec3::new(3000.0, 90.0, 3000.0));
        let mut input = [SeatInput::default(); 2];
        input[1] = SeatInput { by_hand: true, look: Vec3::X, slew: Vec2::new(0.5, -0.2), ..Default::default() };
        w.systems.master_arm = true;
        w.systems.gun = true;
        wait(&mut w, 1.0, input, &g);
        assert_eq!(w.sight, Sight::Head);
        assert!((w.tads.x - 0.405).abs() < 0.02, "{}", w.tads);
        input[1].slew = Vec2::ZERO;
        wait(&mut w, 1.0, input, &g);
        assert!((w.turret.x - w.tads.x).abs() < 0.03, "{} for {}", w.turret, w.tads);
        input[1].lock = true;
        w.tick(input, &g);
        assert!(w.mark.is_some());
        // Through the helmet, the lock is where the head looks.
        let mut w = hovering(Vec3::new(3000.0, 90.0, 3000.0));
        input[1] = SeatInput { lock: true, look: Vec3::new(0.5, -0.2, -1.0).normalize(), ..Default::default() };
        w.tick(input, &g);
        assert!((w.mark.unwrap() - Vec3::new(3225.0, 0.0, 2550.0)).length() < 40.0, "{:?}", w.mark);
        assert!(w.steady());
        w.tick(input, &g);
        assert!(!w.steady());
    }

    /// The camera on its small display zooms and turns as at full size, and
    /// stays where it was when one becomes the other.
    #[test]
    fn the_small_display_and_the_full_picture_are_one_camera() {
        let g = Flat(0.0);
        let mut w = hovering(Vec3::new(3000.0, 90.0, 3000.0));
        let at = Vec3::new(0.3, -0.1, -1.0).normalize();
        let mut input = [SeatInput::default(); 2];
        input[1] = SeatInput { look: at, ..Default::default() };
        wait(&mut w, 2.0, input, &g);
        // The head goes down to the display.
        for i in 0..12 { input[1].look = at.lerp(Vec3::new(0.0, -0.6, -1.0), i as f32 / 11.0).normalize(); w.tick(input, &g); }
        input[1] = SeatInput { look: input[1].look, on_screen: true, zoom: 1.0, ..Default::default() };
        wait(&mut w, 1.0, input, &g);
        assert!(w.tads_zoom > 1.0, "{}", w.tads_zoom);
        assert!((w.gunner_line(1.0).0 - angles(at)).length() < 0.06, "it looks at {} and not at {}", w.gunner_line(1.0).0, angles(at));
        input[1] = SeatInput { on_screen: true, slew: Vec2::X, ..input[1] };
        input[1].zoom = 0.0;
        wait(&mut w, 0.5, input, &g);
        input[1].slew = Vec2::ZERO;
        wait(&mut w, 0.5, input, &g);
        let small = w.gunner_line(1.0);
        assert!(small.0.x > angles(at).x + 0.02);
        input[1].press = w.cockpit.find(Seat::Gunner, "sight");
        w.tick(input, &g);
        input[1].press = None;
        w.tick(input, &g);
        assert_eq!(w.sight, Sight::Tads);
        let full = w.gunner_line(1.0);
        assert!((full.0 - small.0).length() < 0.005 && (full.1 - small.1).abs() < 0.05, "{small:?} became {full:?}");
    }

    /// From the first moment in the air the gun is where the gunner looks, and it is
    /// again as soon as they leave the camera, unless they hold a lock.
    #[test]
    fn the_gun_follows_the_head_before_the_first_shot_and_after_the_camera() {
        let (mut w, g) = (hovering(Vec3::new(3000.0, 90.0, 3000.0)), Flat(0.0));
        let mut input = [SeatInput::default(); 2];
        let place = |a: Vec2| turret_direction(a);
        (w.systems.master_arm, w.systems.gun) = (false, false);
        input[1].look = place(Vec2::new(0.5, -0.3));
        wait(&mut w, 1.0, input, &g);
        assert!((w.turret.x - 0.5).abs() < 0.03 && !w.systems.master_arm, "{}", w.turret);
        // Through the camera, magnified, turned aside and with the head let go.
        let press = |w: &mut World, id: &str, mut input: [SeatInput; 2]| { input[1].press = w.cockpit.find(Seat::Gunner, id); w.tick(input, &g); };
        press(&mut w, "sight", input);
        press(&mut w, "head_aim", input);
        input[1].by_hand = true;
        (input[1].zoom, input[1].slew) = (1.0, Vec2::NEG_X);
        wait(&mut w, 0.8, input, &g);
        assert!(w.tads_zoom > 0.5 && w.sight == Sight::Tads);
        (input[1].zoom, input[1].slew) = (0.0, Vec2::ZERO);
        press(&mut w, "sight", input);
        assert!(w.head_aim && w.tads_zoom == 0.0 && w.sight == Sight::Head);
        input[1].by_hand = false;
        input[1].look = place(Vec2::new(-0.4, -0.2));
        wait(&mut w, 1.0, input, &g);
        assert!((w.turret.x + 0.4).abs() < 0.03, "{}", w.turret);
    }

    /// Badly hit, one engine is gone and says so, and the other still holds it up.
    #[test]
    fn an_engine_fails_when_shot_up_and_it_flies_on() {
        let (mut w, g) = (hovering(Vec3::new(3000.0, 90.0, 3000.0)), Flat(0.0));
        let input = [SeatInput::default(); 2];
        wait(&mut w, 2.0, input, &g);
        let height = w.body.pos.y;
        (w.damage, w.since_hit) = (0.6, 0.0);
        wait(&mut w, 4.0, input, &g);
        assert!(w.systems.shot_up && w.systems.cautions.contains(&systems::Caution::EngineFailure) && w.systems.master_caution);
        assert!(w.systems.nr > 0.95 && (w.body.pos.y - height).abs() < 8.0 && w.systems.ac(), "{} {}", w.systems.nr, w.body.pos.y - height);
        wait(&mut w, 15.0, input, &g);
        assert!(!w.systems.shot_up && !w.systems.cautions.contains(&systems::Caution::EngineFailure) && w.systems.engines[0].ng > 0.8);
    }

    /// Flying fast across the line of sight, rounds still go where the cross is.
    #[test]
    fn a_parked_aircraft_is_drawn_in_one_place() {
        let mut w = World::on_flat(0.0);
        for _ in 0..(3.0 * TICK_HZ) as usize { w.tick([SeatInput::default(); 2], &Flat(0.0)); }
        let at = w.stands().expect("it stands");
        for _ in 0..(2.0 * TICK_HZ) as usize {
            w.tick([SeatInput::default(); 2], &Flat(0.0));
            let now = w.stands().expect("it still stands");
            assert_eq!((now.pos, now.rot), (at.pos, at.rot));
        }
        w.body.pos.y += 0.01;
        assert!(w.stands().is_none(), "it left its place");
    }

    #[test]
    fn the_gun_points_at_the_cross_at_speed_too() {
        for (range, aside, fast) in [(600.0f32, 0.8f32, 43.0f32), (1200.0, -0.8, 43.0), (2000.0, 0.8, 60.0), (1200.0, 0.0, 0.0)] {
            let mut w = hovering(Vec3::new(0.0, 400.0, 0.0));
            w.sight = Sight::Tads;
            w.tads = Vec2::new(aside, -0.14);
            w.body.vel = w.body.rot * Vec3::NEG_Z * fast;
            w.laser = Some(range);
            w.turret = w.fire_solution(Vec3::NEG_Z);
            let off = (w.gun_point() - w.body.point(TADS)).angle_between(w.tads_direction());
            assert!(off < 3e-4, "{:.2} mrad off at {range} m", off * 1000.0);
        }
    }

    /// The pilot's Hellfire takes the vehicle ahead of the nose, or whatever
    /// the gunner's laser marks, and that is the end of it.
    #[test]
    fn a_hellfire_flies_to_the_target_or_the_tag() {
        let g = Flat(0.0);
        let truck = World::on_flat(0.0).plan.targets.iter().position(|t| t.kind == TargetKind::Truck).unwrap();
        for tagged in [false, true] {
            let mut w = hovering(Vec3::ZERO);
            let at = w.plan.targets[truck].centre();
            w.body.pos = at + if tagged { Vec3::new(900.0, 80.0, 1400.0) } else { Vec3::new(30.0, 40.0, 1400.0) };
            // What the gunner's laser is locked on is none of its business.
            if tagged { (w.spot, w.mark) = (Some(at), Some(at + Vec3::X * 300.0)); }
            let mut input = [SeatInput::default(); 2];
            input[0].fire = true;
            w.tick(input, &g);
            assert_eq!((w.missiles.len(), w.missiles_left), (1, MISSILES - 1));
            assert!(w.missiles[0].target.is_some() || tagged);
            input[0].fire = false;
            let mut burst = None;
            for _ in 0..(12.0 * TICK_HZ) as usize {
                w.tick(input, &g);
                if let Some(Event::Burst { pos }) = w.events.iter().find(|e| matches!(e, Event::Burst { .. })) { burst = Some(*pos); break; }
            }
            let burst = burst.expect("it bursts");
            assert!(w.plan.targets.iter().any(|t| !t.alive()), "{burst} for {at}");
            if tagged { assert!(burst.distance(at) < 6.0 && !w.plan.targets[truck].alive()); }
        }
    }

    /// One missile, one vehicle: from near and far, off the nose, standing and driving.
    #[test]
    fn one_hellfire_stops_a_tank() {
        let g = Flat(0.0);
        for range in [250.0f32, 400.0, 800.0, 1500.0, 2500.0] { for aside in [0.0f32, 0.35, 0.7] { for drives in [0.0f32, 15.0] { for up in [15.0f32, 40.0, 120.0] {
            let mut w = hovering(Vec3::ZERO);
            for t in w.plan.targets.iter_mut().skip(1) { t.health = 0.0; }
            w.plan.targets[0].kind = TargetKind::Armour;
            let at = w.plan.targets[0].pos;
            w.body.pos = at + Vec3::new(0.0, up, range);
            w.body.rot = glam::Quat::from_rotation_y(aside);
            w.pointed = Some(0);
            w.tell(0);
            let mut input = [SeatInput::default(); 2];
            input[0].fire = true;
            w.tick(input, &g);
            input[0].fire = false;
            assert_eq!(w.missiles.first().map(|m| m.target), Some(Some(0)), "{range} {aside}");
            for _ in 0..(20.0 * TICK_HZ) as usize {
                let p = w.plan.targets[0].pos + Vec3::X * drives / TICK_HZ;
                w.plan.targets[0].put(p, 0.0, 0.0);
                w.tick(input, &g);
                if w.missiles.is_empty() { break; }
            }
            assert!(!w.plan.targets[0].alive(), "from {range} m, {up} up, {aside} aside, at {drives} m/s: health {}", w.plan.targets[0].health);
        } } } }
    }

    /// Without a tag it comes down where the nose points, not on a vehicle
    /// that stands well beside that; a tag set later calls it.
    #[test]
    fn a_hellfire_goes_where_the_nose_points_until_a_tag_calls_it() {
        let g = Flat(0.0);
        for tagged in [false, true] {
            let mut w = hovering(Vec3::ZERO);
            let at = w.plan.targets[0].centre();
            w.body.pos = at + Vec3::new(420.0, 60.0, 1400.0);
            w.body.rot = glam::Quat::from_rotation_x(-0.05);
            assert!(w.missile_target().is_none());
            let nose = soil(w.body.pos, w.body.forward(), &g).map(|d| w.body.pos + w.body.forward() * d).unwrap();
            let mut input = [SeatInput::default(); 2];
            input[0].fire = true;
            w.tick(input, &g);
            assert_eq!(w.missiles[0].target, None);
            input[0].fire = false;
            wait(&mut w, 1.0, input, &g);
            if tagged { w.spot = Some(at); }
            let mut last = Vec3::ZERO;
            while let Some(m) = w.missiles.first() { last = m.pos; w.tick(input, &g); }
            let want = if tagged { at } else { nose };
            assert!(last.distance(want) < 12.0, "{last} for {want}, tag {tagged}");
        }
    }

    /// Flying into a trunk is the end, brushing a top is a scare.
    #[test]
    fn trees_are_there() {
        struct Wood;
        impl Ground for Wood {
            fn height(&self, _: f32, _: f32) -> f32 { 0.0 }
            fn trees(&self, x: f32, z: f32, reach: f32) -> Vec<trees::Tree> {
                let t = trees::Tree { foot: Vec3::new(0.0, 0.0, -60.0), height: 24.0, crown: 3.5 };
                if Vec2::new(x - t.foot.x, z - t.foot.z).length() < reach { vec![t] } else { Vec::new() }
            }
        }
        let run = |height: f32| {
            let mut w = hovering(Vec3::Y * height);
            w.body.vel = Vec3::NEG_Z * 40.0;
            let mut heard = false;
            for _ in 0..360 { w.tick(Default::default(), &Wood); heard |= w.events.iter().any(|e| matches!(e, Event::Branches { .. })); }
            (w.fatal.is_some(), w.damage, heard)
        };
        assert!(run(9.0).0, "into the trunk");
        let (dead, damage, heard) = run(20.0);
        assert!(!dead && heard && damage < 0.4, "over the top: {dead} {damage} {heard}");
        assert_eq!(run(30.0), (false, 0.0, false), "clear of it");
    }

    /// The cockpit warns in good time of a dive and of a slope ahead, and not
    /// of a landing or of flying low.
    #[test]
    fn it_warns_before_it_hits_the_ground() {
        struct Slope;
        impl Ground for Slope { fn height(&self, _: f32, z: f32) -> f32 { (-z - 100.0).max(0.0) * 0.7 } }
        let mut w = hovering(Vec3::Y * 40.0);
        let mut warned = |vel: Vec3, height: f32, ground: &dyn Ground| { w.body.pos = Vec3::Y * height; w.body.vel = vel; w.collision(ground) };
        assert!(warned(Vec3::new(0.0, -20.0, -30.0), 45.0, &Flat(0.0)).is_some_and(|t| (1.5..2.6).contains(&t)));
        assert!(warned(Vec3::new(0.0, 0.0, -50.0), 20.0, &Slope).is_some());
        assert_eq!(warned(Vec3::new(0.0, -2.0, -3.5), 4.0, &Flat(0.0)), None, "a landing");
        assert_eq!(warned(Vec3::new(0.0, -1.0, -60.0), 6.0, &Flat(0.0)), None, "flying low");
    }

    /// Broken in the air, it is not over before it is on the ground.
    #[test]
    fn whoever_breaks_up_falls_all_the_way() {
        let g = Flat(0.0);
        for height in [50.0, 150.0, 400.0] {
            let mut w = hovering(Vec3::Y * height);
            w.body.vel = Vec3::NEG_Z * 30.0;
            w.break_up();
            w.events.clear();
            let mut blows = 0;
            let mut fell = 0.0;
            while !w.fallen && fell < 40.0 {
                w.tick([SeatInput::default(); 2], &g);
                blows += w.events.iter().filter(|e| matches!(e, Event::Crash)).count();
                fell += 1.0 / TICK_HZ;
                assert!(w.crashed && (w.fatal.is_none() || w.fallen));
            }
            println!("from {height} m: {fell:.1} s, {:?} m/s", w.fatal);
            assert!(w.body.pos.y < 5.0 && w.fatal.is_some() && blows == 1, "{height} m: {fell} s, {blows}, {}", w.state_json());
        }
    }

    /// Just past what the wheels take: broken, but no end to everything.
    #[test]
    fn a_hard_landing_is_not_fatal() {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0);
        w.body.pos.y += 0.3;
        w.body.vel.y = -8.5;
        wait(&mut w, 3.0, [SeatInput::default(); 2], &g);
        assert!(w.crashed && w.fatal.is_none(), "{:?}", w.fatal);
        assert!(w.body.vel.length() < 0.5, "{}", w.state_json());
    }
}
