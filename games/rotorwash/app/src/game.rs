//! The game on the app shell: terrain_fly's world, the simulation, two
//! helmets (split screen), cockpit pointing and the helmet symbology.
use crate::displays::{self, Relief};
use crate::fate::Fate;
use crate::fly::{self, Fly};
use crate::land::{self, Land};
use crate::rig::{self, Layout};
use crate::wake::Wake;
use crate::wrecks::Wrecks;
use app::{Buttons, Controls, Draw, Frame, Game, KeyCode};
use glam::{Affine3A, Quat, Vec2, Vec3, Vec4};
use render::hud::{FontFace, HudDrawList, TextAlign, TextRun};
use render::debris::{BurstSpec, Occupancy};
use render::gpu_particles::{Emitter, GpuParticles, Shape};
use render::{Camera, Scene};
use render::procedural_terrain::TerrainView;
use rotorwash::cockpit::{Cockpit, Seat};
use render::world_constraints::Track;
use rotorwash::mission::{Definition, Phase, Plan, TargetKind};
use rotorwash::crew::Crew;
use rotorwash::hydra::Weapon;
use rotorwash::{Event, SeatInput, Sight, Vision, World, TADS, TADS_FOV, TICK_HZ};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// Half the height of a Quest 2's view, as a tangent.
const HEADSET_TAN: f32 = 1.1;
/// What leans the smoke, m/s.
const WIND: Vec3 = Vec3::new(2.2, 0.0, 1.3);
/// Particles alive at once, of all kinds.
const SPARKS: u32 = 65_536;
/// The objective's ground is as fine as seen from this high above it, from
/// wherever and however magnified they look at it.
const CAMP_DETAIL: f32 = 80.0;

/// One person at the screen: the seat they sit in and where their helmet looks.
#[derive(Clone, Copy, Debug)]
struct View {
    seat: Seat,
    yaw: f32,
    pitch: f32,
    prev: (f32, f32),
    hover: Option<usize>,
    /// The display they point at, where on its page, and what is there.
    glass: Option<(usize, Vec2)>,
    area: Option<rotorwash::glass::Touch>,
    keyboard: bool,
    outside: bool,
    /// A pilot who looks through the aircraft, as with the camera on its nose.
    through: bool,
}

use crate::menu::{Choice, Hands, Menu, Settings, Sortie};

#[path = "xr.rs"]
pub mod xr;

const KEYS: &[(KeyCode, u32)] = &[
    (KeyCode::Space, Buttons::UP), (KeyCode::ControlLeft, Buttons::DOWN), (KeyCode::KeyZ, Buttons::DOWN),
    (KeyCode::ArrowUp, Buttons::UP), (KeyCode::ArrowDown, Buttons::DOWN),
    (KeyCode::KeyQ, Buttons::LEFT), (KeyCode::KeyE, Buttons::RIGHT), (KeyCode::ArrowLeft, Buttons::LEFT), (KeyCode::ArrowRight, Buttons::RIGHT),
    (KeyCode::KeyF, Buttons::NORTH), (KeyCode::Tab, Buttons::SELECT), (KeyCode::KeyV, Buttons::RIGHT_STICK),
    (KeyCode::KeyT, Buttons::WEST), (KeyCode::KeyN, Buttons::LEFT_SHOULDER), (KeyCode::KeyG, Buttons::RIGHT_SHOULDER),
    (KeyCode::Enter, Buttons::START), (KeyCode::Backspace, Buttons::EAST), (KeyCode::KeyX, Buttons::EAST),
];

pub struct Options {
    pub seed: u32,
    pub players: usize,
    /// Played in a headset.
    pub vr: bool,
    /// Cumulus clouds; a headset does without for its frame rate.
    pub clouds: bool,
    /// Start with the rotor turning (skip the start-up).
    pub hot: bool,
    /// Start in the air near the objective (testing the gun).
    pub at_objective: bool,
    /// Begin with this one, whatever the menu was left at.
    pub sortie: Option<Sortie>,
    /// People in the town's streets, instead of what the mission says.
    pub people: Option<usize>,
    /// How many cars drive about in the town.
    pub cars: usize,
    /// Someone plays: use and keep the settings they chose in the menu.
    pub remember: bool,
    /// A computer crew member takes any seat no player sits in.
    pub ai: bool,
    pub data: PathBuf,
    pub assets: PathBuf,
}

/// The damage an earlier sortie left behind.
#[derive(Clone, Default)]
struct Before {
    houses: Option<rotorwash::village::Houses>,
    traffic: Option<rotorwash::traffic::Traffic>,
    felled: Vec<u64>,
    ruins: crate::ruins::Falling,
    craters: crate::craters::Craters,
    breaches: crate::breaches::Breaches,
}

pub struct Rotorwash {
    fly: Fly,
    world: World,
    def: Definition,
    /// The valley road, where the escort drives, and the share of it where
    /// the village lies.
    road: rotorwash::escort::Road,
    village: f32,
    /// Where the town lies, if this land has room for one.
    town: Option<rotorwash::city::Site>,
    /// What takes long to work out and stays the same: the camp's plan for the
    /// mission file as it was last read, and the way to the town.
    camp: Option<Plan>,
    mission: String,
    town_way: Vec<Vec3>,
    /// Where the first flight goes.
    range: Option<rotorwash::lesson::Range>,
    /// How hard the last shot still shakes the picture and the cockpit, 0 to 1.
    kick: f32,
    /// Who of the town's people changed their walk since the last picture;
    /// none: it still has to be told of all of them.
    people_moved: Option<Vec<u32>>,
    /// What the crowd was last told of the VIP and our team at the stage.
    team: [Option<Option<rotorwash::city::Walk>>; rotorwash::exfil::PEOPLE],
    /// Where the VIP's people were in the last picture, and since when.
    riders: (rotorwash::escort::Riders, f32),
    /// Whose body lies in each of the places for the town's people.
    gone: [Option<u32>; crate::soldiers::CIVILIANS],
    /// Seconds since the sortie was decided.
    over: f32,
    /// Whom the computer pilot called out last.
    called: Option<usize>,
    cockpit: Cockpit,
    opts: Options,
    views: Vec<View>,
    layout: Option<Layout>,
    screen: Option<render::screen::Screen>,
    screen_turn: usize,
    /// What each display last showed ([`HudDrawList::fingerprint`]).
    screens_shown: [Option<u64>; 8],
    relief: Option<Relief>,
    relief_building: Option<Receiver<Relief>>,
    /// What the vehicles lost, and the parts they come apart in.
    wrecks: Wrecks,
    parts: [Vec<crate::wrecks::Shell>; KINDS.len()],
    /// Sparks, dirt and burning bits, on the graphics card.
    sparks: GpuParticles,
    /// Remembered ground heights round the aircraft.
    land: RefCell<land::Memory>,
    /// How the machine answers its crew during the start-up.
    pub wake: Wake,
    /// Both seats to the computer, for checks.
    autocrew: bool,
    /// Seconds since one of the gunner's rounds hit a vehicle.
    since_hit: f32,
    /// Explosions, thrown dust, and the wrecks' fire and smoke.
    fx: render::fx::Effects,
    fx_ready: bool,
    /// The crowd's detailed bodies are loaded.
    bodies: bool,
    /// What headless commands hold down for the gunner.
    script: SeatInput,
    /// And for the pilot.
    pilot_fire: bool,
    /// The computer crew, one per seat (used for seats nobody sits in).
    crew: [Crew; 2],
    menu: Menu,
    settings: Settings,
    /// How long the wreck has been lying there: then the menu comes up.
    wrecked: f32,
    /// What was broken already when this sortie began: who tries again gets it so.
    before: Option<(Sortie, Before)>,
    /// Every sortie as it begins, by its place in the menu.
    plans: [Option<Plan>; Sortie::COUNT],
    /// Seconds since a crash nobody walks away from.
    ended: f32,
    /// A picture is made of that end: it does not go black.
    lingers: bool,
    /// Played in a headset (`--vr`).
    vr: bool,
    /// Where a headset looks, in the aircraft.
    gaze: Option<Vec3>,
    /// What the crew hears, and the speakers it goes to.
    /// In the headset the gunner's hand is closed on the grip: the gun may fire.
    pub arm: bool,
    pub sounds: Option<crate::sound::Sounds>,
    speaker: Option<app::sound::Speaker>,
    /// Headless: the mixer renders along with the ticks into this recording.
    tape: Option<(audio::synth::Mixer, Vec<f32>)>,
    /// The menu's last row was picked.
    leaving: bool,

    message: Option<(String, f32)>,
    /// Shells that hit armour in vain, and since when.
    bounced: (u32, f32),
    /// Whose trigger was down when the menu closed or a sortie began: it does
    /// nothing until they let go of it.
    spent: [bool; 2],
    /// How often a sortie began.
    sorties: u32,
    /// How much of the march cheers for its speaker, 0 to 1.
    cheer: f32,
    error: Option<String>,
}

/// The two sticks as Battlefield's helicopters have them: the left one is
/// power (up and down) and turning on the spot, the right one tilts the
/// aircraft: forward, back and to the sides.
pub fn sticks_fly(input: &mut SeatInput, left: [f32; 2], right: [f32; 2]) {
    input.collective = left[1];
    input.pedals = left[0];
    input.cyclic = Vec2::from(right);
}

/// The goal of the mission, over everything: a small home plate over it with
/// its name and distance. Only where it is seen, and never the points of the
/// route there: nothing in view says to look or turn away from what they are at.
/// The mark on the heading tape has the way. `look` is the pixel the eyes are
/// on: the name shows only near it (always, without one). `project` gives a
/// place's pixel, if it is ahead.
#[allow(clippy::too_many_arguments)]
pub fn goal_mark(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, eye: Vec3, k: f32, look: Option<[f32; 2]>, clip: [f32; 4]) {
    let Some(wp) = world.plan.waypoints.last() else { return };
    // At the camp the mark stands over the place to search until an enemy is in
    // sight, and those have their own marks; when none is left the place is done with.
    let camp = world.plan.escort.is_none() && wp.pos.distance(eye) < 2500.0;
    // Once the team is on its way `friend_marks` has the VIP.
    if camp && world.plan.exfil.as_ref().is_some_and(|e| e.step != rotorwash::exfil::Step::Speech) { return; }
    if camp && (0..world.plan.targets.len()).any(|k| world.plan.targets[k].alive() && world.in_sight(k)) { return; }
    if camp && !world.plan.targets.iter().any(|t| t.alive()) { return; }
    // On the first flight it is the car, as long as they are on the way to it.
    let lesson = world.plan.lesson.as_ref().map(|l| l.task());
    if lesson.is_some_and(|t| !matches!(t, rotorwash::lesson::Task::Fly | rotorwash::lesson::Task::Stop)) { return; }
    let (place, name) = (wp.pos, if camp && lesson.is_none() { "FIND THEM".into() } else { wp.name.clone() });
    // The mark's point is on the place itself.
    let at = place + Vec3::Y * if camp || world.plan.escort.is_some() { 2.4 } else { 30.0 };
    let colour = way_colour(world);
    let label = |list: &mut HudDrawList, x: f32, y: f32| {
        let id = 0x5750_0000;
        list.text.push(TextRun { id, text: { let km = (place - eye).length() / 1000.0; if km < 0.3 { name.clone() } else { format!("{name} {km:.1} KM").trim_start().into() } }, position: [x - 200.0 * k, y], bounds: clip, font_size: 16.0 * k,
            color: colour.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 400.0 * k });
        list.outline(id, 2.0, [0, 0, 0, 190]);
    };
    let near = |p: [f32; 2]| look.is_none_or(|l| (p[0] - l[0]).hypot(p[1] - l[1]) < 130.0 * k);
    let Some(p) = project(at) else { return };
    let r = 7.0 * k;
    let plate = [[-r, -r * 2.5], [r, -r * 2.5], [r, -r * 1.1], [0.0, 0.0], [-r, -r * 1.1]].map(|q| [p[0] + q[0], p[1] + q[1]]);
    for j in 0..5 { list.line(plate[j], plate[(j + 1) % 5], 1.6 * k, colour, clip); }
    // Whose car it is they always see, so that nobody shoots it.
    if near(p) || world.plan.escort.is_some() || lesson.is_some() { label(list, p[0], p[1] - r * 2.5 - 22.0 * k); }
}

/// Which part of a view's symbols to draw: in the headset the numbers hang flat
/// in the air, and what marks a place in the world is drawn for each eye, so
/// that it stands as deep as what it marks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layer {
    All,
    Flat,
    /// On the small display in the cockpit: larger letters.
    Screen,
    /// For a camera that stands this far beside the middle of the head, in a
    /// picture whose pixels are so much closer together across than up. They
    /// show in all of this rectangle: as far as the eye sees.
    Marks(Vec3, f32, [f32; 4]),
}

/// The colour of where to go: the route's pink, or the blue of the car they
/// escort, which has that one colour and name everywhere.
pub fn way_colour(world: &World) -> [f32; 4] { if world.plan.escort.is_some() || world.plan.exfil.as_ref().is_some_and(|e| e.step != rotorwash::exfil::Step::Speech) { [0.4, 0.85, 1.0, 0.95] } else { [1.0, 0.45, 0.92, 0.9] } }

/// How far the gunner can turn and where they look: the green box is all the
/// sight and the gun reach from this aircraft, its upright line the nose, the
/// small frame with the dot the gunner's line of sight. Near a limit the
/// frame turns amber: time to turn the aircraft. `half` is half its width.
pub fn regard_mark(list: &mut HudDrawList, world: &World, at: [f32; 2], half: f32, k: f32, clip: [f32; 4]) {
    let (green, faint, amber) = ([0.35, 1.0, 0.47, 0.92], [0.35, 1.0, 0.47, 0.40], [1.0, 0.72, 0.2, 1.0]);
    let (reach, (lo, hi)) = (rotorwash::AZIMUTH_LIMIT, rotorwash::ELEVATION_LIMITS);
    let tall = half * 0.36;
    let place = |a: Vec2| [at[0] + a.x / reach * half, at[1] + (0.5 - (a.y - lo) / (hi - lo)) * 2.0 * tall];
    let frame = |list: &mut HudDrawList, c: [f32; 2], w: f32, h: f32, wide: f32, colour: [f32; 4]| {
        let q = [[c[0] - w, c[1] - h], [c[0] + w, c[1] - h], [c[0] + w, c[1] + h], [c[0] - w, c[1] + h]];
        for j in 0..4 { list.line(q[j], q[(j + 1) % 4], (wide + 1.6) * k, [0.0, 0.0, 0.0, 0.45], clip); }
        for j in 0..4 { list.line(q[j], q[(j + 1) % 4], wide * k, colour, clip); }
    };
    frame(list, at, half, tall, 1.8, green);
    let nose = place(Vec2::ZERO);
    list.line([nose[0], at[1] - tall], [nose[0], at[1] + tall], 1.4 * k, faint, clip);
    list.line([at[0] - half, nose[1]], [at[0] + half, nose[1]], 1.4 * k, faint, clip);
    list.triangle([[nose[0], at[1] - tall - 9.0 * k], [nose[0] - 5.0 * k, at[1] - tall - 1.0 * k], [nose[0] + 5.0 * k, at[1] - tall - 1.0 * k]], green, clip);
    let (line, _) = world.gunner_line(1.0);
    let edge = reach - line.x.abs() < 0.26 || line.y - lo < 0.12;
    let c = place(line);
    let colour = if edge { amber } else { green };
    // As large as the picture is wide: small when the gunner looks closely.
    let h = displays::footprint(world.zoom) * half;
    frame(list, c, h * 4.0 / 3.0, h, 2.0, colour);
    list.circle(c, (h * 0.35).min(2.6 * k), colour, clip);
    let id = 0x5247_0000 | (at[0] as u64) << 32;
    list.text.push(TextRun { id, text: format!("x{:.0}", displays::magnified(world.zoom)), position: [at[0] + half + 7.0 * k, at[1] - 9.0 * k], bounds: clip, font_size: 15.0 * k, color: green.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Left, width: 60.0 * k });
    list.outline(id, 2.0, [0, 0, 0, 190]);
    // What the aim is locked on, while they look beside it.
    if world.locked().is_some() { let p = place(world.tads); list.ring(p, 5.0 * k, 1.8 * k, amber, clip); }
}

/// Seconds of flash and fire before a deadly crash goes black, and of bang
/// before it goes silent.
const FLASH: f32 = 0.15;
const BANG: f32 = 0.55;

/// Buildings that burn at once, and for how many seconds.
const FIRES: usize = 8;
const BURNS: f32 = 50.0;

/// Where the missile is that comes for them. In view: a red frame that closes on
/// the missile itself. Out of it: a thick arc at the edge of the view with arrows
/// the way to turn the head. `aside` is how far a place lies right, up and ahead
/// of where the eyes look, `centre` the pixel there and `reach` the arc's radii.
#[allow(clippy::too_many_arguments)]
pub fn threat_mark(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, aside: impl Fn(Vec3) -> Vec3, centre: [f32; 2], reach: [f32; 2], alpha: f32, k: f32, clip: [f32; 4]) {
    let (Some((_, left)), Some(s)) = (world.incoming(), &world.seekers.up) else { return };
    let at = s.body.prev.lerp(s.body.pos, alpha);
    // It beats faster as it nears.
    let beat = if left < 1.8 { 10 } else if left < 3.6 { 18 } else { 30 };
    let glow = 1.0 - 0.6 * (world.tick % beat) as f32 / beat as f32;
    let (red, dark) = ([1.0, 0.13, 0.08, glow], [0.0, 0.0, 0.0, 0.5 * glow]);
    let seen = project(at).filter(|p| ((p[0] - centre[0]) / reach[0]).hypot((p[1] - centre[1]) / reach[1]) < 1.0);
    if let Some(p) = seen {
        let (r, arm) = ((16.0 + 7.0 * left.min(5.0)) * k, 11.0 * k);
        for (wide, colour) in [(6.5, dark), (3.6, red)] {
            for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let c = [p[0] + x * r, p[1] + y * r];
                list.line(c, [c[0] - x * arm, c[1]], wide * k, colour, clip);
                list.line(c, [c[0], c[1] - y * arm], wide * k, colour, clip);
            }
        }
        return;
    }
    let d = aside(at);
    // What is behind counts as that far aside.
    let d = Vec2::new(d.x.hypot(d.z.min(0.0)).copysign(d.x), -d.y).normalize_or(Vec2::X);
    let way = (d.y / reach[1]).atan2(d.x / reach[0]);
    let on = |a: f32, out: f32| [centre[0] + a.cos() * reach[0] * out, centre[1] + a.sin() * reach[1] * out];
    for (wide, colour) in [(15.0, dark), (10.0, red)] {
        for j in -9..9 { list.line(on(way + j as f32 * 0.062, 1.0), on(way + (j + 1) as f32 * 0.062 + 0.004, 1.0), wide * k, colour, clip); }
    }
    let across = d.perp();
    for n in 0..3 {
        let tip = Vec2::from(on(way, 1.0)) + d * (22.0 + 15.0 * n as f32) * k;
        // One after the other, outwards.
        let lit = (world.tick / 5 % 4) as i32 == n;
        let colour = [1.0, if lit { 0.75 } else { 0.13 }, if lit { 0.5 } else { 0.08 }, 1.0];
        for s in [-1.0f32, 1.0] { let end = tip - d * 13.0 * k + across * s * 24.0 * k; list.line(tip.into(), end.into(), 9.0 * k, dark, clip); list.line(tip.into(), end.into(), 5.5 * k, colour, clip); }
    }
}

/// A missile is coming: the word, and at which hour round the nose. It flashes
/// faster as it nears.
fn incoming(list: &mut HudDrawList, world: &World, at: [f32; 2], size: f32, clip: [f32; 4]) {
    let Some((pos, left)) = world.incoming() else { return };
    let beat = if left < 1.8 { 10 } else if left < 3.6 { 20 } else { 40 };
    let near = left < 3.6;
    let to = world.body.rot.inverse() * (pos - world.body.pos);
    let hour = ((to.x.atan2(-to.z).to_degrees() / 30.0).round() as i32).rem_euclid(12);
    if world.tick as usize % beat >= beat * 2 / 3 { return; }
    let id = 0x494E_0000 | (at[0] as u64) << 32;
    list.text.push(TextRun { id, text: format!("{} {} O'CLOCK", if near { "BREAK!" } else { "INCOMING" }, if hour == 0 { 12 } else { hour }), position: [at[0] - 300.0, at[1]], bounds: clip, font_size: size * if near { 0.8 } else { 1.0 }, color: [255, 50, 35, 255], font: FontFace::Body, align: TextAlign::Center, width: 600.0 });
    list.outline(id, 3.0, [0, 0, 0, 230]);
}

/// The ground is coming: large, red and flashing. A missile is said below it.
pub fn pull_up(list: &mut HudDrawList, world: &World, at: [f32; 2], size: f32, clip: [f32; 4]) {
    incoming(list, world, [at[0], at[1] + size * 1.7], size, clip);
    if world.closing.is_none() || world.tick % 30 > 19 { return; }
    let id = 0x5055_0000 | (at[0] as u64) << 32;
    list.text.push(TextRun { id, text: "PULL UP".into(), position: [at[0] - 200.0, at[1]], bounds: clip, font_size: size, color: [255, 50, 35, 255], font: FontFace::Body, align: TextAlign::Center, width: 400.0 });
    list.outline(id, 3.0, [0, 0, 0, 230]);
}

/// How the car they escort is doing, and how much road it has left.
pub fn car_bar(list: &mut HudDrawList, world: &World, at: [f32; 2], k: f32, clip: [f32; 4]) {
    if let Some(c) = &world.plan.city {
        // An order, no counting: command says what matters, the numbers come at the end.
        if !c.hold_fire() && !world.awaiting_clearance() {
            if let Some(e) = &world.plan.exfil { let hit = e.seen > 1; health_bar(list, e.health, hit, if hit { "VIP UNDER FIRE" } else { "VIP" }, at, k, clip); }
            return;
        }
        let id = 0x4341_0000 | (at[0] as u64) << 32;
        let text = if world.awaiting_clearance() { "HOLD FIRE. AWAIT CLEARANCE" } else { "HOLD FIRE. FIND THE ARMED MEN" }.to_owned();
        let colour = [255, 200, 60, 245];
        list.text.push(TextRun { id, text, position: [at[0] - 200.0 * k, at[1] - 22.0 * k], bounds: clip, font_size: 15.0 * k, color: colour, font: FontFace::Body, align: TextAlign::Center, width: 400.0 * k });
        list.outline(id, 2.0, [0, 0, 0, 190]);
        return;
    }
    let Some(e) = &world.plan.escort else { return };
    let Some(car) = world.plan.targets.iter().find(|t| t.kind == TargetKind::Car && t.present) else { return };
    let hit = e.since_hit < 1.5;
    let words = match e.leaves_in() {
        Some(s) if s > 0.0 => "VIP IS ABOUT TO LEAVE",
        _ if hit => "VIP UNDER FIRE",
        _ => "VIP",
    };
    health_bar(list, car.health, hit, words, at, k, clip);
}

/// How the VIP does; red while somebody shoots at them.
fn health_bar(list: &mut HudDrawList, health: f32, hit: bool, words: &str, at: [f32; 2], k: f32, clip: [f32; 4]) {
    let (wide, high) = (190.0 * k, 9.0 * k);
    let colour = if health < 0.35 || hit { [1.0, 0.25, 0.2, 0.95] } else if health < 0.7 { [1.0, 0.72, 0.2, 0.95] } else { [0.35, 1.0, 0.47, 0.92] };
    let left = at[0] - wide * 0.5;
    list.rect([left - 2.0 * k, at[1] - 2.0 * k, wide + 4.0 * k, high + 4.0 * k], [0.0, 0.0, 0.0, 0.55], clip);
    list.rect([left, at[1], wide * health.clamp(0.0, 1.0), high], colour, clip);
    let id = 0x4341_0000 | (at[0] as u64) << 32;
    list.text.push(TextRun { id, text: words.into(), position: [at[0] - 150.0 * k, at[1] - 22.0 * k], bounds: clip, font_size: 15.0 * k, color: colour.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 300.0 * k });
    list.outline(id, 2.0, [0, 0, 0, 190]);
}

/// Where command says enemies are without knowing just where: a ring of dashes on
/// the ground and a question mark over it, until they are found.
pub fn area_marks(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, k: f32, clip: [f32; 4]) {
    let red = [1.0, 0.42, 0.30, 0.9];
    for (n, a) in world.plan.areas.iter().enumerate().filter(|(_, a)| a.told) {
        // Seen from low down the circle is only a line across the view: the sign alone then.
        let from = world.body.pos - a.at;
        let round = from.y > 0.3 * Vec2::new(from.x, from.z).length();
        for j in (0..24).filter(|_| round) {
            let at = |t: f32| { let d = Vec2::from_angle(t * std::f32::consts::TAU / 24.0) * a.radius; project(a.at + Vec3::new(d.x, 2.0, d.y)) };
            if let (Some(p), Some(q)) = (at(j as f32), at(j as f32 + 0.5)) { if (p[0] - q[0]).hypot(p[1] - q[1]) < 400.0 * k { list.line(p, q, 2.0 * k, red, clip); } }
        }
        let Some(p) = project(a.at + Vec3::Y * 14.0) else { continue };
        let id = 0x4152_0000 | n as u64 | (clip[0] as u64) << 32;
        list.ring(p, 13.0 * k, 2.0 * k, red, clip);
        list.text.push(TextRun { id, text: "?".into(), position: [p[0] - 20.0 * k, p[1] - 11.0 * k], bounds: clip, font_size: 19.0 * k, color: red.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 40.0 * k });
        list.outline(id, 2.0, [0, 0, 0, 190]);
    }
}

/// The headset shades cheaply for its frame rate, on a fast GPU: explosions
/// stay whole (RW_FULL_BLASTS=0 for measuring).
fn full_blasts(renderer: &mut render::Renderer) { renderer.set_full_explosions(std::env::var("RW_FULL_BLASTS").as_deref() != Ok("0")); }

/// How dangerous a target is to the aircraft, 0 to 2, and the colour of its marks:
/// red shoots it down, orange hurts, and light orange has a rifle or nothing.
pub fn danger(kind: TargetKind) -> (u8, [f32; 4]) {
    match kind {
        TargetKind::Aa | TargetKind::Armour => (2, [1.0, 0.20, 0.13, 1.0]),
        TargetKind::Pickup | TargetKind::Rocket => (1, [1.0, 0.43, 0.12, 1.0]),
        TargetKind::Man | TargetKind::Truck | TargetKind::Car | TargetKind::Guard => (0, [1.0, 0.66, 0.26, 1.0]),
    }
}

/// A person's mark: an open diamond on the middle of the body.
fn diamond(list: &mut HudDrawList, p: [f32; 2], half: [f32; 2], thick: f32, colour: [f32; 4], clip: [f32; 4]) {
    let tip = |x: f32, y: f32| [p[0] + x * half[0], p[1] + y * half[1]];
    let tips = [tip(0.0, -1.0), tip(1.0, 0.0), tip(0.0, 1.0), tip(-1.0, 0.0)];
    for i in 0..4 { list.line(tips[i], tips[(i + 1) % 4], thick, colour, clip); }
}
/// Half as high as the diamond on a man is: the same near and far, seen now or not.
const DIAMOND: f32 = 10.0;
/// Over somebody's feet, the middle of the body.
const CHEST: Vec3 = Vec3::new(0.0, 0.95, 0.0);

/// Our own on the ground, in blue: the VIP by name.
pub fn friend_marks(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, eye: Vec3, alpha: f32, k: f32, clip: [f32; 4]) {
    let Some(e) = &world.plan.exfil else { return };
    let time = world.clock() - (1.0 - alpha) / TICK_HZ;
    let blue = [0.30, 0.72, 1.0, 0.95];
    for (n, f) in e.people.iter().enumerate().filter(|(_, f)| !f.down) {
        let at = f.walk.at(time) + CHEST;
        if at.distance(eye) > 1600.0 || n == 0 && e.step == rotorwash::exfil::Step::Aboard { continue; }
        let Some(p) = project(at) else { continue };
        // From afar they stand on one spot: the VIP's mark will do.
        if n > 0 && at.distance(eye) > 700.0 { continue; }
        let r = DIAMOND * k * if n > 0 { 0.8 } else { 1.1 };
        diamond(list, p, [r * 0.8, r], 1.8 * k, blue, clip);
        if n > 0 { continue; }
        let id = 0x4652_0000 | (clip[0] as u64) << 32;
        // Clear of the face and a raised arm when a camera is close.
        let top = project(at + Vec3::Y * 1.0).map_or(p[1], |q| q[1]).min(p[1] - r);
        list.text.push(TextRun { id, text: "VIP".into(), position: [p[0] - 40.0 * k, top - 20.0 * k], bounds: clip, font_size: 14.0 * k, color: blue.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 80.0 * k });
        list.outline(id, 2.0, [0, 0, 0, 190]);
    }
}

/// For bare eyes: the areas to search, a diamond on every man who is marked
/// and in sight, and a small sign over every vehicle.
pub fn enemy_marks(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, eye: Vec3, alpha: f32, k: f32, clip: [f32; 4]) {
    area_marks(list, world, &project, k, clip);
    let arrow = |list: &mut HudDrawList, at: Vec3, kind: TargetKind, much: f32| {
        let (danger, mut colour) = danger(kind);
        colour[3] = much;
        if at.distance(eye) > 1600.0 { return; }
        let Some(p) = project(at) else { return };
        if kind == TargetKind::Man {
            return diamond(list, p, [DIAMOND * 0.8 * k, DIAMOND * k], 1.8 * k, colour, clip);
        }
        // Larger over who is near.
        let r = [4.5, 6.0, 7.5][danger as usize] * k * (300.0 / at.distance(eye).max(1.0)).sqrt().clamp(0.75, 2.0);
        if danger == 2 { list.triangle([[p[0], p[1] - r * 3.0], [p[0] - r, p[1] - r * 1.5], [p[0] + r, p[1] - r * 1.5]], colour, clip); }
        list.triangle([[p[0], p[1]], [p[0] - r, p[1] - r * 1.5], [p[0] + r, p[1] - r * 1.5]], colour, clip);
    };
    for (n, t) in world.plan.targets.iter().enumerate().filter(|(_, t)| t.alive()) {
        let over = if t.kind == TargetKind::Man { CHEST } else { Vec3::Y * 3.6 };
        if world.in_sight(n) { arrow(list, t.prev.0.lerp(t.pos, alpha) + over, t.kind, 0.95); }
        // Behind something, the arrow stays where they were seen and fades.
        else if let Some((at, fresh)) = world.ghost(n) { arrow(list, at + over, t.kind, 0.5 * fresh); }
    }
}

/// What one of them tagged: corners round it, for both of them, whole on it
/// and thin where it was last seen.
pub fn pointed_mark(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, k: f32, clip: [f32; 4]) {
    let Some((t, at)) = world.tag() else { return };
    let Some(p) = project(at) else { return };
    let (r, wide, colour) = (17.0 * k, 2.6 * k, [1.0, 1.0, 1.0, if t.is_none_or(|t| world.in_sight(t)) { 0.98 } else { 0.55 }]);
    for (x, y) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        let c = [p[0] + x * r, p[1] + y * r];
        list.line(c, [c[0] - x * r * 0.6, c[1]], wide, colour, clip);
        list.line(c, [c[0], c[1] - y * r * 0.6], wide, colour, clip);
    }
}

/// The pilot's rockets: how many are left and a cross where they come down.
fn hydra_mark(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, k: f32, clip: [f32; 4]) {
    let Some(p) = world.hydra_aim.filter(|_| world.hydras_left > 0).and_then(project) else { return };
    let green = [0.35, 1.0, 0.47, 0.92];
    list.ring(p, 17.0 * k, 2.0 * k, green, clip);
    list.circle(p, 1.8 * k, green, clip);
    for (x, y) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        list.line([p[0] + x * 17.0 * k, p[1] + y * 17.0 * k], [p[0] + x * 27.0 * k, p[1] + y * 27.0 * k], 2.0 * k, green, clip);
    }
}

/// Up in the picture of a camera that looks along `dir`: gyroscopes keep its horizon
/// level however the aircraft banks and dives. Straight down there is no horizon:
/// there it is the aircraft's own `craft`.
fn level(dir: Vec3, craft: Vec3) -> Vec3 {
    let across = |v: Vec3| v - dir * dir.dot(v);
    let much = across(Vec3::Y).length();
    let t = ((much - 0.08) / 0.33).clamp(0.0, 1.0);
    let (from, to) = (across(craft).normalize_or_zero(), across(Vec3::Y).normalize_or_zero());
    // Turned about the line of sight, at an even pace from one to the other.
    let turn = from.cross(to).dot(dir).atan2(from.dot(to));
    (Quat::from_axis_angle(dir, turn * t * t * (3.0 - 2.0 * t)) * from).normalize_or(craft)
}

/// A push across and up the camera's level picture, as the azimuth and
/// elevation of a sight in an aircraft that banks and dives.
fn in_picture(world: &World, push: Vec2) -> Vec2 {
    let h = rig::aircraft(world, 1.0);
    let dir = h.transform_vector3(rotorwash::turret_direction(world.tads + world.pan));
    let craft = h.transform_vector3(Vec3::Y);
    let (own, up) = ((craft - dir * dir.dot(craft)).normalize_or(Vec3::Y), level(dir, craft));
    let moved = dir.cross(up) * push.x + up * push.y;
    Vec2::new(moved.dot(dir.cross(own)), moved.dot(own))
}

/// How much of the guns' shake the camera's picture has at `fov`, the height of its
/// view: 0.45 at the widest, up to 1.6 magnified.
fn shaken(fov: f32) -> f32 { (0.45 * (rotorwash::field_of_view(0.0) / fov).sqrt()).min(1.6) }

/// The gunner's full-screen symbols in a headset, smaller than on a screen.
const SIGHT_SCALE: f32 = 0.85;

/// Where the gun's rounds go: an orange ring with a dot in it, the same for both.
/// Light on glass, so nothing dark round it. In the headset `k` makes it as large
/// to the eye in every view.
pub fn gun_ring(list: &mut HudDrawList, p: [f32; 2], k: f32, clip: [f32; 4]) {
    let colour = [1.0, 0.60, 0.12, 1.0];
    list.ring(p, 10.0 * k, 2.2 * k, colour, clip);
    list.circle(p, 2.2 * k, colour, clip);
}

/// The gun's mark, for both seats, in every view and on the small display: on
/// the same place out there, from the moment they fly, armed or not.
pub fn gun_mark(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, alpha: f32, k: f32, clip: [f32; 4]) {
    if !world.systems.avionics_up() || world.on_ground { return; }
    let Some(p) = project(world.aim_mark(alpha)) else { return };
    gun_ring(list, p, k, clip);
    // On somebody: a second ring.
    if world.locked().is_some() { list.ring(p, 14.5 * k, 1.6 * k, [1.0, 0.60, 0.12, 1.0], clip); }
}

/// The pilot's Hellfires: how many are left, a cross where the nose points,
/// and brackets on the vehicle the next one flies to. `foot` is where the
/// count stands, `None` for the marks alone.
pub fn hellfire_mark(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, foot: Option<[f32; 2]>, k: f32, clip: [f32; 4]) {
    let green = [0.35, 1.0, 0.47, 0.92];
    let text = |list: &mut HudDrawList, id: u64, s: String, at: [f32; 2], size: f32| {
        list.text.push(TextRun { id, text: s, position: [at[0] - 150.0 * k, at[1]], bounds: clip, font_size: size * k, color: green.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 300.0 * k });
        list.outline(id, 2.0, [0, 0, 0, 190]);
    };
    if world.weapon == Weapon::Hydra {
        if let Some(foot) = foot { text(list, 0x4846_0000, if world.hydras_left > 0 { format!("ROCKETS {}", world.hydras_left) } else { "NO ROCKETS".into() }, foot, 15.0); }
        if !world.on_ground { hydra_mark(list, world, project, k, clip); }
        return;
    }
    if let Some(foot) = foot { text(list, 0x4846_0000, if world.missiles_left > 0 { format!("HELLFIRE {}", world.missiles_left) } else { "NO MISSILES".into() }, foot, 15.0); }
    if world.on_ground || world.missiles_left == 0 { return; }
    if let Some(p) = project(world.body.pos + world.body.forward() * 1500.0) {
        for (x, y) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            list.line([p[0] + x * 5.0 * k, p[1] + y * 5.0 * k], [p[0] + x * 15.0 * k, p[1] + y * 15.0 * k], 2.0 * k, green, clip);
        }
        list.circle(p, 1.6 * k, green, clip);
    }
    let Some((_, at)) = world.missile_target() else { return };
    let Some(p) = project(at) else { return };
    let r = 15.0 * k;
    for (sx, sy) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        let q = [p[0] + sx * r, p[1] + sy * r];
        list.line(q, [q[0] - sx * r * 0.55, q[1]], 2.0 * k, green, clip);
        list.line(q, [q[0], q[1] - sy * r * 0.55], 2.0 * k, green, clip);
    }
    if world.locked().is_some() { text(list, 0x4846_0001, "LASER".into(), [p[0], p[1] + r + 4.0 * k], 14.0); }
}

/// A flat, dry spot near `from`: low slope over `span` metres each way, no water.
const KINDS: [TargetKind; 8] = [TargetKind::Guard, TargetKind::Armour, TargetKind::Rocket, TargetKind::Truck, TargetKind::Aa, TargetKind::Pickup, TargetKind::Man, TargetKind::Car];

/// Half the width of the valley road, and metres of driving on it.
/// Seconds between the last truck of the camp, or the loss of the car, and
/// what follows, and to enjoy bringing the car home.
const ENJOY: f32 = 7.0;
const SAVOUR: f32 = 12.0;
pub const ROAD_HALF: f32 = 3.4;
const ROAD: f32 = 5000.0;
/// How steep it is laid, and the steepest where it climbs out of the town.
const GRADE: f32 = 0.12;
/// How steep the valley with the town in it climbs.
const VALLEY: f32 = 0.085;
/// How far a bridge reaches from the middle of the river at most, metres.
const DECK: f32 = 34.0;
const CLIMB: f32 = 0.14;

/// How many people one hit turns into bodies that fall and come apart.
const CITIZENS_AT_ONCE: usize = 12;

/// The walk of the VIP's `n`th companion between a front door and the car, or
/// out of sight below the ground: in a house, or in the car.
fn rider(world: &World, (stage, since): (rotorwash::escort::Riders, f32), n: usize) -> rotorwash::city::Walk {
    use rotorwash::escort::Riders;
    const PACE: f32 = 1.45;
    let walk = |from: Vec3, to: Vec3, start: f32| {
        let d = Vec2::new(to.x - from.x, to.z - from.z);
        let half = Vec2::new((d.length() * 2.0).ceil() / 4.0, 0.25);
        rotorwash::city::Walk { middle: from.lerp(to, 0.5), yaw: (-d.y).atan2(d.x), half, along: 0.0, since: start, walk: PACE, run: 0.0, runs: 0.0, facing: 0.0, down: false, part: Default::default() }
    };
    let hidden = hidden(world);
    let Some((e, doors)) = world.plan.escort.as_ref().and_then(|e| Some((e, e.road.doors?))) else { return hidden };
    let car = &world.plan.targets[e.car];
    if !car.standing() { return hidden; }
    // The guards go first and last, each to a door of their own.
    let start = since + n as f32 * 0.9;
    let ahead = Vec3::new(car.heading.sin(), 0.0, -car.heading.cos());
    let (from, to) = match stage { Riders::Boarding => (doors[0], car.pos), Riders::Leaving => (car.pos, doors[1]), _ => return hidden };
    // To the side of the car, from the side it is seen from the door.
    let seat = ahead * [0.7, -0.5, 0.1][n];
    let (from, to) = match stage { Riders::Boarding => (from, to + seat), _ => (from + seat, to) };
    let short = (to - from).normalize_or(Vec3::X) * 0.75;
    let (from, to) = match stage { Riders::Boarding => (from, to - short), _ => (from + short, to) };
    if world.clock() >= start + from.distance(to) / PACE || (stage == Riders::Leaving && world.clock() < start) { return hidden; }
    walk(from, to, start)
}

/// Somebody who is nowhere to be seen.
fn hidden(world: &World) -> rotorwash::city::Walk { rotorwash::city::Walk { run: 0.0, ..rotorwash::city::Walk::straight(world.plan.base - Vec3::Y * 60.0, Vec2::X, 1.0, 1.0, 0.0) } }

/// The people of the escort on the valley road, on duty or not.
fn with_escort(plan: Plan, def: &Definition, road: &rotorwash::escort::Road, on: bool, fly: &Fly) -> Plan {
    let Some(escort) = &def.escort else { return plan };
    plan.with_escort(escort, road.clone(), on, |x, z| fly.ground(x, z))
}

/// The army's column on the same road, on duty or not.
fn with_column(plan: Plan, def: &Definition, road: &rotorwash::escort::Road, on: bool, fly: &Fly) -> Plan {
    let Some(column) = def.column.as_ref().filter(|_| def.escort.is_some()) else { return plan };
    plan.with_column(column, road.clone(), on, |x, z| fly.ground(x, z))
}

/// The test range of the first flight, in use or not.
fn with_lesson(plan: Plan, def: &Definition, range: Option<&rotorwash::lesson::Range>, on: bool, fly: &Fly) -> Plan {
    let (Some(lesson), Some(range)) = (&def.lesson, range) else { return plan };
    plan.with_lesson(lesson, range.clone(), on, |x, z| fly.ground(x, z))
}

/// The armed men in the town, on duty or not.
fn with_city(mut plan: Plan, def: &Definition, town: Option<rotorwash::city::Site>, on: Sortie, way: &[Vec3], fly: &Fly, cars: usize) -> Plan {
    let Some(site) = town else { return plan };
    for (sortie, city) in [(Sortie::Guns, &def.guns), (Sortie::City, &def.city), (Sortie::Protest, &def.protest)] {
        if let Some(c) = city { plan = plan.with_city(c, site, on == sortie, way, |x, z| fly.ground(x, z)); }
    }
    let mut traffic = rotorwash::traffic::Traffic::of(&plan, site, cars);
    if let Some(c) = &def.city { plan = plan.with_bystanders(c, site); }
    // The leader is got out of a town that is on fire.
    if matches!(on, Sortie::Escort | Sortie::Pass) { traffic.risen(); }
    plan.traffic = Some(traffic);
    plan
}

/// Flying, in the middle of it.
fn in_the_air(world: &mut World) {
    world.prev = world.body;
    world.on_ground = false;
    world.progress.phase = Phase::Engage;
    world.progress.waypoint = world.plan.waypoints.len() - 1;
    for d in &mut world.progress.done { *d = true; }
    world.controls.collective = world.frame.hover_collective;
    world.centre = 1.0;
    world.systems.master_arm = true;
    world.systems.gun = true;
}

/// How much the land differs `span` metres round `p`; no end to it where nothing
/// can stand.
fn flatness(fly: &Fly, p: Vec2, span: f32) -> f32 {
    let s = fly.sample(p.x, p.y);
    if s.water > 0.0 || s.wet > 0.5 || s.snow > 0.2 { return f32::INFINITY; }
    // Nor may the levelled plot dam a river that passes beside its middle.
    let wet = |r: f32| (0..8).any(|k| { let d = Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4) * r; fly.sample(p.x + d.x, p.y + d.y).water > 0.0 });
    if wet(span) || wet(span * 1.6) { return f32::INFINITY; }
    let h = |d: Vec2| fly.ground(p.x + d.x, p.y + d.y);
    let c = h(Vec2::ZERO);
    [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|d| d * span).iter().map(|d| (h(*d) - c).abs()).sum::<f32>()
}

/// How far from the town the base lies, metres.
const AWAY: f32 = 3300.0;

/// A flat place for the base that far from the `town`, about as high as its
/// `level`, in the open, and neither on top of the `camp` nor out of its reach.
fn far_site(fly: &Fly, town: Vec2, camp: Vec2, level: f32) -> Vec2 {
    let mut best = (f32::INFINITY, town + Vec2::Y * AWAY);
    for ring in -3..=3 { for k in 0..72 {
        let far = AWAY + ring as f32 * 120.0;
        let p = town + Vec2::from_angle((k as f32 + ring as f32 * 0.3) * std::f32::consts::TAU / 72.0) * far;
        let other = p.distance(camp);
        let price = flatness(fly, p, 20.0) + (far - AWAY).abs() * 0.004 + ((fly.ground(p.x, p.y) - level).abs() - 40.0).max(0.0) * 0.08
            + ((1500.0 - other).max(0.0) + (other - 3500.0).max(0.0)) * 0.02;
        if price < best.0 { best = (price, p); }
    } }
    best.1
}

fn flat_site(fly: &Fly, from: Vec2, span: f32) -> Vec2 {
    let mut best = (f32::INFINITY, from);
    for k in 0..400 {
        let a = k as f32 * 2.399;
        let r = 60.0 * (k as f32).sqrt();
        let p = from + Vec2::new(a.cos(), a.sin()) * r;
        let f = flatness(fly, p, span) + r * 0.002;
        if f < best.0 { best = (f, p); }
        if best.0 < 1.0 { break; }
    }
    best.1
}

impl Rotorwash {
    pub fn new(opts: Options) -> Result<Self, String> {
        let read = |name: &str| std::fs::read_to_string(opts.data.join(name)).map_err(|e| format!("{}: {e}", opts.data.join(name).display()));
        let cockpit = Cockpit::read(&read("cockpit.luau")?)?;
        let mission = read("mission.luau")?;
        let mut def = Definition::read(&mission)?;
        let world = fly::World { trees: true, buildings: false, clouds: opts.clouds, ..fly::World::default() };
        let mut fly = Fly::unbuilt(opts.seed, fly::DEFAULT_STYLE, world);
        fly.small_pool = Some(14_336);
        // The noise's rivers would climb hills: here they run down. The land
        // is baked again below, once the pads are placed on it.
        let courses = render::rivers::courses(fly.seed, &fly.style(), Vec2::ZERO, 7000.0);
        fly.rivers = Some(render::rivers::Rivers::along(&courses, Vec2::ZERO, 7000.0));
        let banks = rotorwash::mission::Banks::new(courses.iter().map(|c| &c.points[..]));
        fly.bake_track();
        let land = fly.current_track().cloned().ok_or("no land")?;
        let middle = flat_site(&fly, Vec2::ZERO, 20.0);
        // The objective is a camp on a levelled gravel yard, so its vehicles
        // stand in the open: the flattest spot near where the mission puts it.
        let (x, z) = Definition::offset(def.objective.bearing, def.objective.distance);
        let camp = flat_site(&fly, middle + Vec2::new(x, z), 60.0);
        // The town, wherever the land is flat enough for its streets.
        def.populate(opts.people);
        let town = def.city.as_ref().and_then(|_| {
            let (seed, style) = (fly.seed, fly.style());
            crate::city::site(middle, &[(middle, 60.0 + rotorwash::city::FEATHER), (camp, 60.0 + rotorwash::city::FEATHER)], fly.towards_sun(), |p| { let s = land.eval(p.x, p.y, 20.0, seed, &style); (s.water <= 0.0 && s.wet < 0.8).then_some(s.pos.y) })
        });
        if let Some((t, rough)) = &town { eprintln!("town: at {:.0}, {:.0}, on land that differs {rough:.0} m", t.at.x, t.at.z); }
        let town = town.map(|t| t.0);
        // The base lies far enough from it to get the feel of the machine on
        // the way there, and to hear what it is all about.
        let site = town.map_or(middle, |t| {
            let site = far_site(&fly, Vec2::new(t.at.x, t.at.z), camp, t.at.y);
            eprintln!("base: at {:.0}, {:.0}, {:.1} km from the town and {:.1} km from the camp", site.x, site.y, site.distance(Vec2::new(t.at.x, t.at.z)) / 1000.0, site.distance(camp) / 1000.0);
            site
        });
        // The aircraft stands on its pad facing the first ring of the route.
        let on_ground = |p: Vec2| Vec3::new(p.x, fly.ground(p.x, p.y), p.y);
        let first = rotorwash::mission::route(on_ground(site), town.map_or_else(|| on_ground(camp), |t| t.at), |x, z| fly.ground(x, z))[0];
        let heading = (first.x - site.x).atan2(site.y - first.z);
        let (mut lo, mut hi) = (Vec2::ZERO, Vec2::ZERO);
        for t in &def.targets { let q = Vec2::new(t.east, -t.north); lo = lo.min(q); hi = hi.max(q); }
        for (centre, size, yaw, feather) in [(site, Vec2::splat(70.0), -heading, 30.0), (camp + (lo + hi) * 0.5, hi - lo + Vec2::splat(36.0), 0.0, 40.0)] {
            let (seed, style) = (fly.seed, fly.style());
            let level = land.height(centre.x, centre.y, seed, &style);
            fly.pads.extend(crate::yard::plot(centre, size, yaw, feather, level, seed));
            // Without a town the base's road is the valley road, below.
            if centre == site && def.city.is_none() { continue; }
            fly.roads.push(crate::yard::road(centre, size, level, |p| {
                let s = land.eval(p.x, p.y, 4.0, seed, &style);
                (s.water <= 0.0 && s.wet < 0.7).then_some(s.pos.y)
            }));
        }
        // Its levelled ground and the slopes round it are the land that all the rest is laid on.
        let land = if let Some(t) = &town {
            fly.pads.push(render::world_constraints::Footprint::rect(Vec2::new(t.at.x, t.at.z), rotorwash::city::SIZE + Vec2::splat(12.0), t.heading, rotorwash::city::FEATHER, Some(t.at.y)).bare(1.0));
            // Bare: the bed of a river under it would show through the streets, wet and green.
            // Its river runs at the height of the town, and the valley climbs from there no
            // steeper than a road can.
            let within = |p: Vec2| (t.inside(Vec3::new(p.x, 0.0, p.y)).abs() - rotorwash::city::SIZE * 0.5).max_element() < 60.0;
            fly.rivers = Some(render::rivers::Rivers::graded(&courses, Vec2::ZERO, 7000.0, |p| within(p).then_some(t.at.y), VALLEY));
            fly.clear_track();
            fly.bake_track();
            fly.current_track().cloned().ok_or("no land")?
        } else { land };
        // The valley road, from the town (or else the base) to wherever the
        // land lets it go, and the way the car takes over it.
        let mut decks: Vec<Vec<Vec3>> = Vec::new();
        let road = {
            let (seed, style) = (fly.seed, fly.style());
            // Metres outside the town's streets.
            let outside = |p: Vec2| town.map_or(f32::MAX, |t| (t.inside(Vec3::new(p.x, 0.0, p.y)).abs() - rotorwash::city::SIZE * 0.5).max(Vec2::ZERO).length());
            let from = town.map_or(site, |t| Vec2::new(t.at.x, t.at.z));
            let way = rotorwash::mission::valley_road(from, ROAD, def.escort.as_ref().map_or([0.4, 0.8], |e| e.village), &banks, |p| {
                if let Some(t) = town.filter(|_| outside(p) < 30.0) { return (t.at.y, false); }
                let s = land.eval(p.x, p.y, 40.0, seed, &style);
                (s.pos.y, s.water > 0.0 || s.wet > 0.8 || p.distance(camp) < 200.0 || (town.is_some() && p.distance(site) < 120.0))
            });
            let mut streets = Vec::new();
            let way: Vec<Vec3> = if let Some(t) = town {
                // Out by the street whose end lies nearest to where it leaves.
                let k = way.iter().rposition(|p| outside(*p) < 45.0).unwrap_or(0).min(way.len() - 2);
                let goal = t.inside(Vec3::new(way[k + 1].x, 0.0, way[k + 1].y));
                let exit = rotorwash::city::exits().into_iter().min_by(|a, b| { let far = |e: &(Vec2, Vec2)| (e.0 + e.1 * 30.0).distance(goal); far(a).total_cmp(&far(b)) }).unwrap();
                streets = rotorwash::city::way_out(exit).into_iter().map(|q| t.place(q) + Vec3::Y * rotorwash::city::STREET).collect();
                [exit.0 - exit.1 * 2.0, exit.0 + exit.1 * 16.0].map(|q| t.place(q)).into_iter().chain(way[k + 1..].iter().map(|p| Vec3::new(p.x, 0.0, p.y))).collect()
            } else { way.iter().filter(|p| p.distance(site) > 60.0).map(|p| Vec3::new(p.x, 0.0, p.y)).collect() };
            let mut road = Track::spline(&way, ROAD_HALF, false);
            let crossed: Vec<Vec2> = road.points.windows(2).map(|w| [w[0], w[1]].map(|p| Vec2::new(p.x, p.z))).filter(|[a, b]| outside(*a) > 0.0 && banks.between(*a, *b)).map(|[a, b]| (a + b) * 0.5).collect();
            road.fit_heights(|x, z| {
                let s = land.eval(x, z, 4.0, seed, &style);
                // Over water on a dam.
                s.pos.y + if s.water > 0.0 { 1.2 } else { 0.0 }
            }, GRADE, 70.0);
            if std::env::var_os("RW_MAP").is_some() {
                let mut run = 0.0;
                for k in 0..road.points.len() { let p = road.points[k]; if k > 0 { run += p.distance(road.points[k - 1]); } if k % 12 == 0 { let s = land.eval(p.x, p.z, 4.0, seed, &style); let r = banks.near(Vec2::new(p.x, p.z)); eprintln!("profile {run:.0} road {:.0} land {:.0} river {:?}", p.y, s.pos.y, r.map(|r| (r.0 as i32, land.eval(r.1.x, r.1.y, 1.0, seed, &style).pos.y as i32))); } }
            }
            // High over a river it crosses, and rising to that on both sides.
            for &c in &crossed {
                let s = land.eval(c.x, c.y, 1.0, seed, &style);
                let deck = s.pos.y + s.water.max(0.0) + 5.0;
                for p in &mut road.points { p.y = p.y.max(deck - (Vec2::new(p.x, p.z).distance(c) - DECK).max(0.0) * GRADE); }
            }
            // It leaves the town level with its streets, climbing from there.
            if let Some(t) = town {
                let mut run = 0.0;
                for k in 0..road.points.len() {
                    if k > 0 { run += (road.points[k] - road.points[k - 1]).with_y(0.0).length(); }
                    road.points[k].y = road.points[k].y.clamp(t.at.y - run * CLIMB, t.at.y + run * CLIMB);
                }
            }
            // The bases' own tracks stop short of it: two roads at different heights would tear the land.
            for r in &mut fly.roads { crate::yard::stop_short(r, &road.points); }
            fly.roads.retain(|r| r.points.len() > 2);
            // The land rises to a bridge's ends; under it the river has its way.
            let open = |p: &Vec3| crossed.iter().any(|c| { let p = Vec2::new(p.x, p.z); p.distance(*c) < DECK && banks.near(p).is_some_and(|n| n.0 < 13.0) });
            let mut from = 0;
            while from < road.points.len() {
                let gap = open(&road.points[from]);
                let to = road.points[from..].iter().position(|p| open(p) != gap).map_or(road.points.len(), |k| from + k);
                if gap { decks.push(road.points[from.saturating_sub(2)..(to + 2).min(road.points.len())].to_vec()); }
                else if to - from > 2 { fly.roads.push(Track { points: road.points[from..to].to_vec(), half: road.half[from..to].to_vec(), closed: false }); }
                from = to;
            }
            // Its own points inside the town are the street's.
            let out = road.points.iter().position(|p| outside(Vec2::new(p.x, p.z)) > 1.0).unwrap_or(0);
            streets.extend(&road.points[out..]);
            rotorwash::escort::Road::new(streets)
        };
        // The safe house where it ends, on the side with the levellest ground.
        let refuge = town.map(|_| {
            let (seed, style) = (fly.seed, fly.style());
            let (end, way) = road.at(road.length() - 1.0);
            let side = |k: f32| { let p = Vec2::new(end.x, end.z) + way.perp() * k * 17.0; (p, way.perp() * -k, land.eval(p.x, p.y, 4.0, seed, &style)) };
            let price = |s: &(Vec2, Vec2, render::terrain_field::Sample)| (s.2.pos.y - end.y).abs() + if s.2.water > 0.0 || banks.near(s.0).is_some_and(|n| n.0 < 24.0) { 50.0 } else { 0.0 };
            let (a, b) = (side(1.0), side(-1.0));
            let (p, front, _) = if price(&a) < price(&b) { a } else { b };
            rotorwash::village::House { kind: rotorwash::village::HouseKind::Chalet, at: Vec3::new(p.x, end.y, p.y), heading: front.x.atan2(-front.y), paint: 1 }
        });
        let road = {
            let mut road = road;
            road.doors = town.zip(refuge).map(|(t, h)| {
                let front = Vec3::new(h.heading.sin(), 0.0, -h.heading.cos());
                [t.place(rotorwash::city::FRONT_DOOR) + Vec3::Y * rotorwash::city::KERB, h.at + front * (h.kind.size().0.y + 0.6)]
            });
            road
        };
        let mut road = road;
        // The village on it, each house on a level plot of its own.
        let (village, houses) = def.escort.as_ref().map_or((0.0, Vec::new()), |e| {
            let (seed, style) = (fly.seed, fly.style());
            rotorwash::village::find(&road, e.village, &e.foes, |p| {
                let s = land.eval(p.x, p.y, 4.0, seed, &style);
                (s.water <= 0.0 && s.wet < 0.7 && banks.near(p).is_none_or(|n| n.0 > 14.0)).then_some(s.pos.y)
            })
        });
        if let Some(e) = &mut def.escort { e.settle(village); }
        // Between the houses there is no forest: the plants thin out in a "town".
        if !houses.is_empty() {
            let way = &road;
            let middle = way.length() * village;
            let [from, to] = rotorwash::village::REACH;
            let edge = |side: f32| (0..=10).map(move |k| { let t = k as f32 / 10.0; (side, from + (to - from) * if side > 0.0 { t } else { 1.0 - t }) });
            let outline = edge(1.0).chain(edge(-1.0)).map(|(side, s)| { let (p, w) = way.at(middle + s); Vec2::new(p.x, p.z) + Vec2::new(-w.y, w.x) * side * 66.0 }).collect();
            fly.zones.push(render::zones::Zone::new("town", outline, 25.0));
        }
        let mut houses = houses;
        if let Some(h) = refuge {
            // A yard cleared of trees round it.
            let c = Vec2::new(h.at.x, h.at.z);
            fly.zones.push(render::zones::Zone::new("town", (0..8).map(|k| c + Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4) * 24.0).collect(), 8.0));
            houses.push(h);
        }
        for h in &houses {
            let size = h.kind.size().0 * 2.0 + Vec2::splat(2.0 * rotorwash::village::PLOT);
            fly.pads.push(render::world_constraints::Footprint::rect(Vec2::new(h.at.x, h.at.z), size, h.heading, 7.0, Some(h.at.y)).bare(0.35));
        }
        // Where the gun trucks wait: at the end of a path of their own, clear of every
        // building by more than a truck's width.
        let streets = town.as_ref().map_or(Vec::new(), rotorwash::city::houses);
        if let Some(e) = &mut def.escort {
            let (seed, style) = (fly.seed, fly.style());
            let way = &road;
            let height = |p: Vec2| { let s = land.eval(p.x, p.y, 4.0, seed, &style); (s.water <= 0.0 && s.wet < 0.7).then_some(s.pos.y) };
            e.park(way, |p| height(p).filter(|_| banks.near(p).is_none_or(|n| n.0 > 14.0) && houses.iter().chain(&streets).all(|h| h.off(p) > 5.0)));
            for &(s, lane) in e.foes.iter().flat_map(|f| &f.parks) {
                let (from, dir) = way.at(s);
                let across = Vec2::new(-dir.y, dir.x) * lane.signum();
                let at = |d: f32| { let p = Vec2::new(from.x, from.z) + across * d; Vec3::new(p.x, from.y, p.y) };
                let mut path = Track::spline(&[at(ROAD_HALF * 0.7), at(lane.abs() * 0.5), at(lane.abs() + 4.0)], 1.9, false);
                path.fit_heights(|x, z| if Vec2::new(x - from.x, z - from.z).length() < ROAD_HALF + 1.0 { from.y } else { height(Vec2::new(x, z)).unwrap_or(from.y) }, 0.42, 9.0);
                // The two meet at one height, or the land would tear between them.
                for q in &mut path.points {
                    let rise = (Vec2::new(q.x - from.x, q.z - from.z).length() - ROAD_HALF - 1.0).max(0.0) * 0.42;
                    q.y = q.y.clamp(from.y - rise, from.y + rise);
                }
                let end = *path.points.last().unwrap();
                fly.pads.push(render::world_constraints::Footprint::rect(Vec2::new(end.x, end.z), Vec2::splat(9.0), 0.0, 4.0, Some(end.y)).bare(0.3));
                fly.roads.push(path);
            }
        }
        if let Some(t) = &town {
            let corner = |x: f32, y: f32| { let p = t.place(Vec2::new(x, y) * (rotorwash::city::SIZE * 0.5 + Vec2::splat(12.0))); Vec2::new(p.x, p.z) };
            fly.zones.push(render::zones::Zone::new("town", vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], 10.0));
            houses.extend(streets);
            // The guns round it, each on the flattest spot near its place.
            let (seed, style) = (fly.seed, fly.style());
            let height = |p: Vec2| { let s = land.eval(p.x, p.y, 4.0, seed, &style); (s.water <= 0.0 && s.wet < 0.7).then_some(s.pos.y) };
            for at in def.guns.iter_mut().chain(&mut def.protest).flat_map(|g| g.settle(t, |at| crate::city::level(at, |p| height(p).filter(|_| road.points().iter().all(|r| Vec2::new(r.x, r.z).distance(p) > 22.0))))).collect::<Vec<_>>() {
                fly.pads.push(render::world_constraints::Footprint::rect(Vec2::new(at.x, at.z), Vec2::splat(20.0), t.heading, 8.0, Some(at.y)).bare(0.4));
            }
        }
        // The test range of the first flight: a meadow with a track to it.
        let spot = def.lesson.as_ref().and_then(|_| {
            let (seed, style) = (fly.seed, fly.style());
            let height = |p: Vec2| {
                let s = land.eval(p.x, p.y, 4.0, seed, &style);
                let clear = town.is_none_or(|t| (t.inside(Vec3::new(p.x, 0.0, p.y)).abs() - rotorwash::city::SIZE * 0.5).max_element() > 40.0) && p.distance(camp) > 250.0 && road.points().iter().all(|r| Vec2::new(r.x, r.z).distance(p) > 40.0);
                (clear && s.water <= 0.0 && s.wet < 0.7).then_some(s.pos.y)
            };
            let s = crate::lesson::find(site, height)?;
            let mut track = Track::spline(&s.track.iter().map(|p| Vec3::new(p.x, 0.0, p.y)).collect::<Vec<_>>(), 2.1, false);
            track.fit_heights(|x, z| land.eval(x, z, 4.0, seed, &style).pos.y, 0.25, 20.0);
            for (at, r) in [(s.at, crate::lesson::CLEAR), (s.hide, 13.0)] {
                fly.zones.push(render::zones::Zone::new("town", (0..16).map(|k| at + Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_8) * r * [1.0, 0.86, 1.08, 0.93][k % 4]).collect(), 12.0));
            }
            fly.roads.push(track.clone());
            Some((s, track))
        });
        let camp = camp - site;
        def.objective.at(camp.x, camp.y);
        fly.clear_track();
        fly.bake_track();
        // In the town it runs on the streets, a little above the levelled ground.
        let in_town = |p: Vec3| town.is_some_and(|t| t.inside(p).abs().cmplt(rotorwash::city::SIZE * 0.5 + Vec2::ONE).all());
        let on_deck = |p: Vec3| decks.iter().flatten().any(|d| d.distance_squared(p) < 0.01);
        road.settle(|p| if in_town(p) || on_deck(p) { p.y } else { fly.ground(p.x, p.z) });
        if let Some(f) = std::env::var_os("RW_MAP") {
            let land = fly.current_track().cloned().ok_or("no land")?;
            let (seed, style) = (fly.seed, fly.style());
            let mut o = Vec::new();
            let c = town.map_or(site, |t| Vec2::new(t.at.x, t.at.z));
            for j in 0..500 { for i in 0..500 {
                let p = c + Vec2::new(i as f32 - 250.0, j as f32 - 250.0) * 10.0;
                let s = land.eval(p.x, p.y, 4.0, seed, &style);
                for v in [s.pos.y, s.water.max(s.film), s.wet] { o.extend(v.to_le_bytes()); }
            } }
            std::fs::write(&f, o).unwrap();
            let mut t = format!("c {} {}\n", c.x, c.y);
            eprintln!("river: crossed {} times, nearest {:.0} m", road.points().windows(2).filter(|w| banks.between(Vec2::new(w[0].x, w[0].z), Vec2::new(w[1].x, w[1].z))).count(), road.points().iter().filter_map(|p| banks.near(Vec2::new(p.x, p.z))).map(|n| n.0).fold(90.0, f32::min));
            for p in road.points() { let s = land.eval(p.x, p.z, 4.0, seed, &style); t += &format!("{} {} {} {} {}\n", p.x, p.y, p.z, s.pos.y, s.water.max(s.film)); }
            std::fs::write(std::path::Path::new(&f).with_extension("txt"), t).unwrap();
        }
        let frame = rotorwash::flight::Airframe::default();
        let base = Vec3::new(site.x, fly.ground(site.x, site.y) - frame.wheels[0].y + 0.02, site.y);
        let camp = Plan::place(&def, base, heading, |x, z| fly.ground(x, z));
        let town_way = town.map_or(Vec::new(), |t| rotorwash::mission::route(camp.base, t.at, |x, z| fly.ground(x, z)));
        // Along the track lies the finished ground.
        let range = spot.map(|(s, track)| {
            let on = |p: Vec2| Vec3::new(p.x, fly.ground(p.x, p.y), p.y);
            rotorwash::lesson::Range { at: on(s.at), hide: on(s.hide), track: rotorwash::escort::Road::new(track.points.iter().map(|p| on(Vec2::new(p.x, p.z))).collect()) }
        });
        let plan = with_column(with_escort(camp.clone(), &def, &road, false, &fly), &def, &road, false, &fly);
        let plan = with_lesson(plan, &def, range.as_ref(), false, &fly);
        let bridges = rotorwash::village::bridges(&road, village, &houses);
        let plan = with_city(Plan { houses: houses.into(), bridges, decks, ..plan }, &def, town, Sortie::Camp, &town_way, &fly, opts.cars);
        let homes = plan.houses.clone();
        let mut game = Self { before: None, plans: Default::default(), kick: 0.0, people_moved: None, team: Default::default(), riders: Default::default(), gone: [None; crate::soldiers::CIVILIANS], village, town, camp: Some(camp), mission, town_way, range, over: 0.0, called: None, world: World::new(cockpit.clone(), plan), road, fly, def, cockpit, views: Vec::new(), layout: None, screen: None, screen_turn: 0, screens_shown: [None; 8],
            relief: None, relief_building: None, leaving: false, wrecks: Wrecks::default(), parts: KINDS.map(rig::vehicle_parts), sparks: GpuParticles::forced(SPARKS, true), land: RefCell::new(land::Memory::with(&homes)), since_hit: 9.0, autocrew: false, wake: Wake::default(), fx: Default::default(), fx_ready: false, bodies: false, script: SeatInput::default(), pilot_fire: false, crew: [Crew::new(), Crew::new()], menu: Menu::new(), settings: Settings::default(), wrecked: 0.0, ended: 0.0, lingers: false, vr: false, gaze: None, arm: false, sounds: None, speaker: None, tape: None, message: None, bounced: (0, -1e3), spent: [false; 2], sorties: 0, cheer: 1.0, error: None, opts };
        game.views = (0..game.opts.players.clamp(1, 2)).map(|i| View { seat: Seat::from_index(i), yaw: 0.0, pitch: -0.12, prev: (0.0, -0.12), hover: None, glass: None, area: None, keyboard: i == 0, outside: false, through: false }).collect();
        if game.opts.remember { game.settings = Settings::load(); }
        if let Some(s) = game.opts.sortie { game.settings.sortie = s; }
        game.start_sortie();
        for s in Sortie::all() { if game.plans[s.index()].is_none() { game.plans[s.index()] = Some(game.place(s)); } }
        let cockpit = Arc::new(game.cockpit.clone());
        let snapshot = Arc::new(game.world.clone());
        let assets = game.opts.assets.clone();
        let people = game.town.zip(game.def.city.as_ref().map(|c| c.people));
        game.fly.scene_extra = Some(Arc::new(move |scene: &mut Scene| -> fly::Extra {
            let before = scene.vertices.len();
            let rig = rig::build(scene, &cockpit, &snapshot, people, &assets);
            // The forest's geometry cache holds the whole scene's vertices:
            // make room for the aircraft beside the terrain and the trees.
            if std::env::var_os("RW_COUNT").is_some() { eprintln!("scene: {} vertices, {} of them the game's own, {} MB of geometry", scene.vertices.len(), scene.vertices.len() - before, (scene.vertices.len() * 32 + scene.cluster_verts.len() * 4 + scene.tris.len() * 4) / 1_000_000); }
            if let Some(forest) = &mut scene.gpu_forest { forest.source_budget.vertices += (scene.vertices.len() - before) as u32; }
            Box::new(rig)
        }));
        // What an explosion needs, compiled while the scene loads and not in
        // the first hit's frame.
        let sparks = game.sparks.capacity();
        game.fly.warm = Some(Arc::new(move |gpu, renderer, _| {
            full_blasts(renderer);
            renderer.prepare_gpu_particles(gpu, sparks);
            renderer.prepare_explosions(gpu)
        }));
        game.fly.measure_trees(!game.opts.vr);
        game.fly.pos = game.world.body.pos + Vec3::Y * 2.0;
        game.fly.prev = game.fly.pos;
        // In a headset the scene builds with its renderer, once the session's
        // GPU is known, behind a loading screen (xr.rs).
        if game.opts.vr { game.fly.patient = true; } else { game.fly.rebuild()?; }
        // The map picture, off the frame thread.
        let (tx, rx) = channel();
        let (seed, style, track) = (game.fly.seed, game.fly.style(), game.fly.current_track().cloned());
        let centre = Vec2::new(base.x, base.z);
        std::thread::spawn(move || {
            let relief = Relief::build(centre, 7000.0, 256, |x, z| {
                let s = match &track { Some(w) => w.eval(x, z, 0.0, seed, &style), None => render::terrain_field::eval(x, z, 0.0, seed, &style) };
                (s.pos.y, s.water, s.rock, s.snow, 0.0)
            });
            let _ = tx.send(relief);
        });
        game.relief_building = Some(rx);
        Ok(game)
    }

    /// The sortie the menu is set to, in this land.
    /// Placing everybody in a town takes long enough to miss frames, so each is
    /// made once, while the world loads, and copied from then on.
    fn plan(&mut self) -> Plan {
        let sortie = self.settings.sortie;
        if self.plans[sortie.index()].is_none() { self.plans[sortie.index()] = Some(self.place(sortie)); }
        self.plans[sortie.index()].clone().unwrap()
    }
    fn place(&self, sortie: Sortie) -> Plan {
        let plan = self.camp.clone().unwrap_or_else(|| Plan::place(&self.def, self.world.plan.base, self.world.plan.base_heading, |x, z| self.fly.ground(x, z)));
        let plan = with_escort(plan, &self.def, &self.road, sortie == Sortie::Escort, &self.fly);
        let plan = with_column(plan, &self.def, &self.road, sortie == Sortie::Pass, &self.fly);
        let plan = with_lesson(plan, &self.def, self.range.as_ref(), sortie == Sortie::Lesson, &self.fly);
        let plan = Plan { houses: self.world.plan.houses.clone(), bridges: self.world.plan.bridges.clone(), decks: self.world.plan.decks.clone(), village: Some(self.village).filter(|_| !self.world.plan.houses.is_empty()), ..plan };
        with_city(plan, &self.def, self.town, sortie, &self.town_way, &self.fly, self.opts.cars)
    }

    /// A sortie that is decided goes on by itself after a moment: from the guns
    /// to the march and on to the car, a lost one once more from its start, and
    /// after the last to the menu.
    fn next_sortie(&mut self, dt: f32) {
        let phase = self.world.progress.phase;
        if !matches!(phase, Phase::Complete | Phase::Failed) || self.world.crashed { self.over = 0.0; return; }
        self.over += dt;
        let next = self.settings.sortie.next().filter(|s| *s != Sortie::Lesson).filter(|s| if s.in_town() { self.town.is_some() && self.def.protest.is_some() } else if *s == Sortie::Pass { self.def.column.is_some() } else { self.def.escort.is_some() });
        if self.over < if next.is_none() && phase == Phase::Complete { SAVOUR } else { ENJOY } { return; }
        if phase == Phase::Failed { self.begin(true); return; }
        let Some(next) = next else {
            if self.over < SAVOUR + dt * 1.5 { self.menu.open(); }
            return;
        };
        self.over = 0.0;
        // Who crashes now starts again with this one.
        self.settings.sortie = next;
        if self.opts.remember { self.settings.save(); }
        let plan = self.plan();
        self.world.go_on(plan);
        self.before = Some((next, Before {
            houses: Some(self.world.plan.houses.clone()), traffic: self.world.plan.traffic.clone(), felled: self.fly.felled(),
            ruins: self.wrecks.ruins.clone(), craters: self.wrecks.craters.clone(), breaches: self.wrecks.breaches.clone(),
        }));
        if let Some(s) = &mut self.sounds { s.radio.next_sortie(); }
        self.called = None;
        self.crew = [Crew::new(), Crew::new()];
        self.people_moved = None;
        self.say(match next { Sortie::Protest => "NEW ORDERS: WATCH OVER THE MARCH. DO NOT SHOOT FIRST", Sortie::Pass => "NEW ORDERS: A COLUMN IS COMING FOR THE VIP. STOP IT IN THE VALLEY", _ => "THE VIP IS LEAVING TOWN. STAY WITH THE CAR" });
    }

    /// How it ended, large and in every view: a headline, what comes next,
    /// and whether that is good news.
    fn verdict(&self) -> Option<(String, String, bool)> {
        if self.over <= 0.0 || self.over > SAVOUR + 1.0 { return None; }
        let left = (ENJOY - self.over).max(0.0).ceil();
        let w = &self.world;
        if w.plan.lesson.is_some() {
            return Some(if w.progress.phase == Phase::Failed { ("THAT WAS OUR OWN CAR".into(), format!("ONCE MORE IN {left:.0}"), false) } else { ("SHE IS APPROVED".into(), format!("NEXT: HOLD FIRE IN {left:.0}"), true) });
        }
        let down = w.plan.targets.iter().filter(|t| t.present && !t.standing() && !t.kind.ours()).count();
        if let Some(c) = &w.plan.city {
            use rotorwash::city::Loss;
            let team = w.plan.exfil.as_ref().filter(|e| e.lost());
            let why = match c.loss() { None if team.is_some_and(|e| e.ours > 0) => "WE HIT OUR OWN PEOPLE", None if team.is_some() => "THE VIP IS DEAD", Some(Loss::First) => "WE SHOT FIRST", Some(Loss::Theirs) => "TOO MANY PEOPLE DIED", _ => "TOO MANY CIVILIANS HIT" };
            return Some(if w.progress.phase == Phase::Failed { ("MISSION FAILED".into(), format!("{why}. ONCE MORE IN {left:.0}"), false) }
                else if c.hunt { ("THE SKY IS OPEN".into(), format!("ALL GUNS ROUND THE TOWN ARE DOWN"), true) }
                else if let Some(s) = &c.standoff { ("MISSION COMPLETE".into(), format!("THE VIP IS IN THE CAR. THE SOLDIERS KILLED {}, WE HIT {}. NEXT: ROAD HOME IN {left:.0}", s.lost, c.crowd.hit), true) }
                else { ("MISSION COMPLETE".into(), format!("THE TOWN IS FREE. {down} ENEMIES DOWN, {} CIVILIANS HIT", c.crowd.hit), true) });
        }
        Some(match (w.progress.phase, &w.plan.escort) {
            (Phase::Failed, _) if w.plan.people().is_some_and(|c| c.loss().is_some()) => ("MISSION FAILED".into(), format!("TOO MANY CIVILIANS HIT. ONCE MORE IN {left:.0}"), false),
            (Phase::Failed, _) if w.plan.column.is_some() => ("MISSION FAILED".into(), format!("THE COLUMN REACHED THE SAFE HOUSE. ONCE MORE IN {left:.0}"), false),
            _ if w.plan.column.is_some() => ("MISSION COMPLETE".into(), "THE VALLEY IS CLOSED. THE VIP IS SAFE".into(), true),
            (Phase::Failed, _) => ("MISSION FAILED".into(), format!("THE VIP IS LOST. ONCE MORE IN {left:.0}"), false),
            (_, Some(e)) => {
                ("MISSION COMPLETE".into(), format!("THE VIP IS SAFE, {:.0}% WHOLE. NEXT: THE PASS IN {left:.0}", w.plan.targets[e.car].health * 100.0), true)
            }
            _ => ("CAMP CLEARED".into(), format!("{down} ENEMIES DOWN"), true),
        })
    }

    /// The verdict round `at`, or what was said last.
    fn banner(&self, list: &mut HudDrawList, at: [f32; 2], k: f32, clip: [f32; 4]) {
        let mut line = |id: u64, s: String, y: f32, size: f32, colour: [f32; 4]| {
            let id = 0x4241_0000 + id | (at[0] as u64) << 32;
            list.text.push(TextRun { id, text: s, position: [at[0] - 500.0 * k, at[1] + y * k], bounds: clip, font_size: size * k, color: colour.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 1000.0 * k });
            list.outline(id, 2.5 * k, [0, 0, 0, 220]);
        };
        if let Some((head, next, good)) = self.verdict() {
            line(0, head, -36.0, 66.0, if good { [0.45, 1.0, 0.55, 1.0] } else { [1.0, 0.36, 0.28, 1.0] });
            line(1, next, 40.0, 26.0, [1.0, 0.95, 0.85, 1.0]);
            return;
        }
        // On the first flight what to do now stands over what is said, all the time.
        let hint = self.world.plan.lesson.as_ref().and_then(|l| {
            let hands = if self.vr { Hands::Headset } else if self.views[0].keyboard { Hands::Keyboard } else { Hands::Pad };
            let who = l.task().seat();
            if self.views.len() == 1 { return crate::lesson::hint(&self.world, self.views[0].seat, hands); }
            crate::lesson::hint(&self.world, who, hands).map(|h| format!("{}: {h}", if who == Seat::Pilot { "PILOT" } else { "GUNNER" }))
        });
        let low = if let Some(h) = hint { line(3, h, 0.0, 23.0, [0.55, 1.0, 0.65, 1.0]); 32.0 } else { 0.0 };
        if let Some(m) = self.caption() { line(2, m.to_uppercase(), low, 20.0, [1.0, 0.86, 0.45, 1.0]); }
    }

    fn caption(&self) -> Option<&str> {
        if let Some(l) = self.world.plan.lesson.as_ref().filter(|_| !self.world.crashed) { return l.said(self.world.computers); }
        self.sounds.as_ref().and_then(|s| s.radio.caption.as_deref())
            .or_else(|| self.message.as_ref().map(|m| m.0.as_str()))
    }

    /// The computer pilot tells the gunner whom it brings them to.
    fn pilot_calls(&mut self) {
        if self.sounds.is_some() { return; } // the radio already covers spotted targets
        let Some((k, since)) = self.crew[0].prey() else { return };
        let alone = self.views.iter().any(|v| v.seat == Seat::Gunner) && !self.views.iter().any(|v| v.seat == Seat::Pilot);
        if !alone || self.message.is_some() || since > 1.0 || self.called == Some(k) { return; }
        self.called = Some(k);
        let t = &self.world.plan.targets[k];
        let to = rotorwash::angles(self.world.body.rot.inverse() * (t.pos - self.world.body.pos)).x;
        let side = if to.abs() < 0.26 { "DEAD AHEAD" } else if to.abs() > 2.2 { "BEHIND US, TURNING" } else if to < 0.0 { "LEFT" } else { "RIGHT" };
        let who = displays::called(t.kind);
        self.say(&format!("PILOT: {who}, {side}."));
    }

    /// Somebody is made out: say who and where, once for those who stand together.
    fn spotted(&mut self, k: usize, seat: usize) {
        let w = &self.world;
        let t = &w.plan.targets[k];
        if w.plan.targets.iter().enumerate().any(|(j, o)| j != k && o.alive() && w.knows(j) && w.intel[j].since < 12.0 && o.kind == t.kind && o.pos.distance(t.pos) < 60.0) { return; }
        let to = t.pos - w.body.pos;
        let hour = ((rotorwash::angles(w.body.rot.inverse() * to).x / std::f32::consts::TAU * 12.0).round() as i32).rem_euclid(12);
        let who = displays::called(t.kind);
        let line = format!("{}: {who}, {} O'CLOCK, {:.0} M.", if seat == 0 { "PILOT" } else { "GUNNER" }, if hour == 0 { 12 } else { hour }, (to.length() / 50.0).round() * 50.0);
        self.say(&line);
    }

    /// The computer gunner can't get the gun on whom it sees: the pilot has to turn.
    fn gunner_calls(&mut self) {
        let Some((k, since)) = self.crew[1].barred() else { return };
        let alone = self.views.iter().any(|v| v.seat == Seat::Pilot) && !self.views.iter().any(|v| v.seat == Seat::Gunner);
        if !alone || self.message.is_some() || since < 2.0 || self.world.tick % 960 != 0 { return; }
        let a = rotorwash::angles(self.world.body.rot.inverse() * (self.world.plan.targets[k].centre() - self.world.body.pos));
        if let Some(s) = &mut self.sounds { s.radio.no_shot(&self.world, a.x); return; }
        self.say(if a.x < -1.7 { "GUNNER: NO SHOT. TURN LEFT." } else if a.x > 1.7 { "GUNNER: NO SHOT. TURN RIGHT." } else { "GUNNER: NO SHOT FROM HERE." });
    }

    /// Put the crew back on the pad with a cold aircraft (or as the options say).
    fn start_sortie(&mut self) { self.begin(false); }

    /// `aloft`: in the air where the action is.
    fn begin(&mut self, aloft: bool) {
        let aloft = aloft || self.opts.at_objective;
        self.spent = [true; 2];
        self.sorties += 1;
        // Everybody starts with their own view from the cockpit.
        for v in &mut self.views { (v.through, v.outside) = (false, false); }
        // Edited data applies here (live reload at the sortie boundary).
        let read = |name: &str| std::fs::read_to_string(self.opts.data.join(name)).ok();
        if let Some(c) = read("cockpit.luau").and_then(|s| Cockpit::read(&s).map_err(|e| self.error = Some(e)).ok()) { self.cockpit = c; }
        if let Some((d, text)) = read("mission.luau").filter(|s| *s != self.mission).and_then(|s| Definition::read(&s).map(|d| (d, s)).map_err(|e| self.error = Some(e)).ok()) {
            // The camp's ground was levelled when the world was made: it stays there.
            let (x, z) = Definition::offset(self.def.objective.bearing, self.def.objective.distance);
            let parks: Vec<_> = self.def.escort.iter().flat_map(|e| &e.foes).map(|f| f.parks.clone()).collect();
            let guns: Vec<_> = self.def.guns.iter().chain(&self.def.protest).map(|g| g.foes.iter().map(|f| f.at).collect::<Vec<_>>()).collect();
            (self.def, self.mission) = (d, text);
            self.def.populate(self.opts.people);
            if let Some(e) = self.def.escort.as_mut().filter(|e| e.foes.len() == parks.len()) { for (f, p) in e.foes.iter_mut().zip(parks) { f.parks = p; } }
            self.def.objective.at(x, z);
            if let Some(e) = &mut self.def.escort { e.settle(self.village); }
            for (g, at) in self.def.guns.iter_mut().chain(&mut self.def.protest).zip(guns).filter(|(g, at)| g.foes.len() == at.len()) { for (f, at) in g.foes.iter_mut().zip(at) { f.at = at; } }
            self.camp = Some(Plan::place(&self.def, self.world.plan.base, self.world.plan.base_heading, |x, z| self.fly.ground(x, z)));
            self.plans = Default::default();
        }
        let mut plan = self.plan();
        // Back in time: the land is as it was when this sortie began.
        let before = match &self.before { Some((s, b)) if *s == self.settings.sortie => b.clone(), _ => Before::default() };
        if let Some(h) = before.houses { plan.houses = h; }
        if let (Some(new), Some(old)) = (&mut plan.traffic, before.traffic) { new.go_on(old); }
        let feet = self.fly.raise(&before.felled);
        { let mut land = self.land.borrow_mut(); land.raised(&feet); land.rebuilt(&plan.houses); }
        let learnt = self.world.plan.lesson.as_ref().map_or(0, |l| l.at);
        let mut world = World::new(self.cockpit.clone(), plan);
        // What has been learnt stays learnt after a crash.
        let mut aloft = aloft;
        if aloft && let Some(l) = &mut world.plan.lesson {
            l.go_to(if self.opts.at_objective { learnt.max(3) } else { learnt }, &mut world.plan.targets);
            aloft = l.at >= 2;
        }
        if self.opts.hot || aloft || world.plan.lesson.is_some() || self.settings.skip_start_up { world = world.hot(); world.systems.park_brake = false; world.flying = Some(Seat::Pilot); }
        if world.plan.lesson.is_some() && aloft {
            // Between the pad and the test car.
            let (car, base) = (world.plan.objective, world.plan.base);
            let d = Vec2::new(car.x - base.x, car.z - base.z).normalize_or(Vec2::NEG_Y);
            let at = Vec2::new(car.x, car.z) - d * 330.0;
            world.body = rotorwash::flight::Body::parked(Vec3::new(at.x, self.fly.ground(at.x, at.y).max(car.y) + 60.0, at.y), -d.x.atan2(-d.y));
            in_the_air(&mut world);
        } else if let Some(e) = world.plan.escort.as_ref().filter(|_| aloft) {
            // Behind the car, over the road.
            let (at, way) = e.road.at(0.0);
            let at = Vec2::new(at.x, at.z) - way * 260.0 + way.perp() * 60.0;
            let y = self.fly.ground(at.x, at.y).max(world.plan.objective.y) + if self.town.is_some() { 110.0 } else { 70.0 };
            world.body = rotorwash::flight::Body::parked(Vec3::new(at.x, y, at.y), -way.x.atan2(-way.y));
            in_the_air(&mut world);
        } else if let Some((c, head)) = world.plan.column.as_ref().filter(|_| aloft).and_then(|c| Some((c, c.head(&world.plan.targets)?))) {
            // Up the road, where they are going.
            let at = c.road.at((head.1 + 1700.0).min(c.road.length())).0;
            let (at, d) = (Vec2::new(at.x, at.z), world.plan.objective - at);
            let y = [0.0, 60.0, 120.0].iter().map(|k| { let p = at + Vec2::new(d.x, d.z).normalize_or(Vec2::X) * *k; self.fly.ground(p.x, p.y) }).fold(f32::MIN, f32::max) + 70.0;
            world.body = rotorwash::flight::Body::parked(Vec3::new(at.x, y, at.y), -d.x.atan2(-d.z));
            in_the_air(&mut world);
        } else if let Some(from) = world.plan.city.as_ref().filter(|c| aloft && c.hunt).map(|c| {
            // On the way there, out of the guns' reach.
            let far = |p: Vec3| Vec2::new(p.x - c.site.at.x, p.z - c.site.at.z).length() > 1250.0;
            (world.plan.waypoints.iter().rev().skip(1).map(|w| w.pos).find(|p| far(*p)).unwrap_or(world.plan.base + Vec3::Y * 70.0), c.site.at)
        }) {
            let d = from.1 - from.0;
            world.body = rotorwash::flight::Body::parked(from.0, -d.x.atan2(-d.z));
            in_the_air(&mut world);
        } else if let Some(c) = world.plan.city.as_ref().filter(|_| aloft) {
            // Beside the town where the land is lowest, over the roofs, the market ahead.
            let (site, fly) = (c.site, &self.fly);
            let at = (0..16).map(|k| site.at + { let d = Vec2::from_angle(k as f32 * std::f32::consts::TAU / 16.0) * 420.0; Vec3::new(d.x, 0.0, d.y) })
                .min_by(|a, b| fly.ground(a.x, a.z).total_cmp(&fly.ground(b.x, b.z))).unwrap();
            let d = site.at - at;
            world.body = rotorwash::flight::Body::parked(at + Vec3::Y * 110.0f32.max(fly.ground(at.x, at.z) - site.at.y + 60.0), -d.x.atan2(-d.z));
            in_the_air(&mut world);
        } else if aloft {
            // Where the AI pilot holds, in sight of the targets when
            // coming from the last ring.
            let from = world.plan.waypoints.iter().rev().nth(1).map_or(world.plan.base, |w| w.pos);
            let (at, face, y) = rotorwash::crew::find_hold(&world, &Land::new(&self.fly, &self.land, world.body.pos), Vec2::new(from.x, from.z), rotorwash::crew::quarry(&world));
            let d = face - at;
            world.body = rotorwash::flight::Body::parked(Vec3::new(at.x, y, at.y), -d.x.atan2(-d.y));
            in_the_air(&mut world);
        }
        self.world = world;
        self.people_moved = None;
        self.gone = [None; crate::soldiers::CIVILIANS];
        let parts = &self.parts;
        self.wrecks = Wrecks::new(&self.world.plan.targets, |kind| parts[KINDS.iter().position(|k| *k == kind).unwrap()].clone());
        (self.wrecks.ruins, self.wrecks.craters, self.wrecks.breaches) = (before.ruins, before.craters, before.breaches);
        self.sparks.clear();
        self.sparks.set_wind(WIND);
        self.sparks.set_floor(self.world.plan.objective.y);
        if let Some(l) = &mut self.layout { l.debris.set_occupancy(rig::camp_floor(self.world.plan.objective)); l.debris.clear(); }
        self.fx.clear();
        self.crew = [Crew::new(), Crew::new()];
        self.message = None;
        self.wrecked = 0.0;
        self.ended = 0.0;
        self.over = 0.0;
        self.called = None;
        self.wake = Wake::default();
        if let Some(s) = &mut self.sounds { s.restart(); }
        if self.world.plan.escort.is_some() { self.say("KEEP THE VIP ALIVE"); }
        if self.world.plan.column.is_some() { self.say("STOP THE COLUMN BEFORE IT REACHES THE SAFE HOUSE"); }
        if let Some(c) = &self.world.plan.city { self.say(if c.hunt { "TAKE OUT THE GUNS ROUND THE TOWN" } else if c.standoff.is_some() { "THE VIP SPEAKS. FIND WHOEVER IS ARMED. HOLD YOUR FIRE" } else { "FIND THE ARMED MEN. DON'T HIT THE PEOPLE" }); }
    }

    /// Play through the default output; a machine without one stays silent.
    pub fn open_sound(&mut self) {
        let mut sender = None;
        // A headset has a speaker at each ear, not two in a room.
        let vr = self.opts.vr;
        match app::sound::open(|rate, channels| {
            let layout = if vr && channels == 2 { audio::synth::Layout::headphones() } else { audio::synth::Layout::for_channels(channels) };
            let (tx, mix) = audio::synth::mixer(layout, 96, rate);
            sender = Some(tx);
            Box::new(mix)
        }) {
            Ok(speaker) => { eprintln!("sound: {} Hz, {} channels, {}", speaker.rate, speaker.channels, speaker.output_name); self.speaker = Some(speaker); }
            Err(e) => { eprintln!("sound off: {e}"); return; }
        }
        self.load_sounds(sender);
    }
    /// Headless: record what a player would hear.
    pub fn record_sound(&mut self) {
        let (tx, mix) = audio::synth::mixer(audio::synth::Layout::stereo(), 96, audio::SAMPLE_RATE);
        self.tape = Some((mix, Vec::new()));
        self.load_sounds(Some(tx));
    }
    fn load_sounds(&mut self, tx: Option<audio::synth::SoundSender>) {
        match tx.ok_or_else(|| "no mixer".to_string()).and_then(|tx| crate::sound::Sounds::new(tx, &self.opts.data.join("../sounds"))) {
            Ok(mut s) => { s.restart(); self.sounds = Some(s); }
            Err(e) => self.error = Some(format!("sounds: {e}")),
        }
    }
    /// The recording since `record_sound`: rate and interleaved stereo.
    pub fn tape(&mut self) -> Option<(u32, Vec<f32>)> { self.tape.take().map(|(_, pcm)| (audio::SAMPLE_RATE as u32, pcm)) }

    /// One tick of the menu: true while the sortie waits behind it.
    /// `point` is where a headset's controller points on it.
    fn menu_step(&mut self, c: &Controls, point: Option<[f32; 2]>) -> bool {
        if let Some(s) = &mut self.sounds { s.level(if self.ended > BANG { 0.0 } else if self.menu.is_open() { 0.12 } else { 1.0 }); }
        if !self.menu.is_open() {
            let up = c.pressed.has(Buttons::START) || self.wrecked > if self.world.fatal.is_some() { 2.0 } else { 3.0 };
            if !up { return false; }
            if self.wrecked > 0.0 { self.menu.open_lost(); } else { self.menu.open(); }
            self.wrecked = f32::NEG_INFINITY;
            return true;
        }
        self.spent = [true; 2];
        match self.menu.step(c, point, &mut self.settings) {
            Some(Choice::Again) => self.begin(true),
            Some(Choice::Restart) => self.start_sortie(),
            // The menu stays open: it says which one waits now.
            Some(Choice::Mission) => { if self.opts.remember { self.settings.save(); } self.start_sortie(); }
            Some(Choice::Seat) => self.swap_seat(0),
            Some(Choice::Quit) => self.leaving = true,
            Some(Choice::Settings) => if self.opts.remember { self.settings.save(); },
            None => {}
        }
        // The press that closed it is not also one in the cockpit.
        true
    }

    /// A deadly crash shows a flash and fire, then nothing, from one frame to
    /// the next.
    pub fn black(&self) -> bool { self.ended > FLASH }

    fn draw_menu(&self, list: &mut HudDrawList) {
        if !self.menu.is_open() { return; }
        let hands = if self.vr { Hands::Headset } else if self.views[0].keyboard { Hands::Keyboard } else { Hands::Pad };
        let struck = self.world.fatal.map(|v| format!("You hit the ground at {:.0} km/h", v * 3.6));
        let note = if let Some(s) = &struck { s } else if self.world.crashed { "You crashed" } else if self.world.progress.phase == Phase::Complete { "Mission complete" } else { "" };
        self.menu.draw(list, &self.settings, hands, note);
    }

    /// Player `p` points at this place on a display now. Gives what is there.
    fn point_at_glass(&mut self, p: usize, now: Option<(usize, Vec2)>) -> Option<(usize, rotorwash::glass::Touch)> {
        let v = &mut self.views[p];
        // A hand trembles.
        let now = now.map(|(side, at)| (side, v.glass.filter(|g| g.0 == side && g.1.distance(at) < 80.0).map_or(at, |g| g.1.lerp(at, 0.35))));
        let was = v.area.filter(|_| v.glass.map(|g| g.0) == now.map(|g| g.0));
        v.glass = now;
        v.area = now.and_then(|(side, at)| self.world.area(v.seat, side, at, was)).map(|a| a.does);
        now.map(|g| g.0).zip(v.area)
    }

    fn seat_input(&mut self, p: usize, c: &Controls) -> (Seat, SeatInput) {
        let v = &mut self.views[p];
        v.prev = (v.yaw, v.pitch);
        if c.pressed.has(Buttons::RIGHT_STICK) { v.outside = !v.outside; }
        let seat = v.seat;
        // Looking through the TADS, the hand moves the sight, not the head.
        let tads = seat == Seat::Gunner && self.world.sight == Sight::Tads && !v.outside;
        // On a pad the sticks fly the pilot's aircraft; LT held gives the
        // right stick back to the head.
        let sticks = !v.keyboard && self.world.flying == Some(seat);
        let glance = sticks && c.triggers[0] > 0.4;
        if !tads {
            v.yaw -= self.script.slew.x / TICK_HZ;
            v.pitch += self.script.slew.y / TICK_HZ;
        }
        if !tads && (!sticks || glance) {
            v.yaw = (v.yaw - c.look[0]).clamp(-2.6, 2.6);
            v.pitch = (v.pitch + c.look[1]).clamp(-1.25, 1.1);
        }
        let eye = self.world.eye(seat);
        let dir = rig::head_dir(v.yaw, v.pitch);
        let glass = if v.outside || tads { None } else { self.world.cockpit.glass(seat, eye, dir) };
        v.hover = if v.outside || glass.is_some() { None } else { self.world.cockpit.pick(seat, eye, dir) };
        let area = self.point_at_glass(p, glass);
        let v = &mut self.views[p];
        let flying = self.world.flying == Some(seat);
        let held = |b: u32| if c.held.has(b) { 1.0 } else { 0.0 };
        let mut input = SeatInput { look: dir, ..Default::default() };
        if tads {
            // Mouse or stick: the same feel as the head at the wide field,
            // finer as the sight zooms in.
            let fov = rotorwash::field_of_view(self.world.tads_zoom);
            input.slew = in_picture(&self.world, Vec2::new(c.look[0], c.look[1])) * fov / TADS_FOV[0] / (fov * 0.9 / TICK_HZ);
        }
        // The other stick (or W and S) zooms, for who has no aircraft to fly.
        if seat == Seat::Gunner && self.world.flying != Some(seat) { input.zoom = c.mv[1]; }
        let click = if v.keyboard { c.pressed.has(Buttons::RIGHT_TRIGGER) } else { c.pressed.has(Buttons::SOUTH) };
        if click && !tads { input.press = v.hover; input.touch = area; }
        if c.pressed.has(Buttons::EAST) { input.back = v.hover; }
        input.take_controls = c.pressed.has(Buttons::NORTH);
        // Shortcuts for the sight switches: T sight, N vision, G zoom (pad:
        // X sight; LB vision and RB zoom while someone else flies). The pilot's
        // X looks through the aircraft, and G or RB changes weapons.
        let shortcut = |id: &str| self.world.cockpit.find(seat, id);
        if input.press.is_none() {
            let pad_free = !v.keyboard && !flying;
            if c.pressed.has(Buttons::WEST) && seat == Seat::Pilot { v.through ^= self.world.systems.ac(); }
            else if c.pressed.has(Buttons::RIGHT_SHOULDER) && flying && seat == Seat::Pilot { input.weapon = true; }
            else if c.pressed.has(Buttons::WEST) { input.press = shortcut("sight"); }
            else if c.pressed.has(Buttons::LEFT_SHOULDER) && (v.keyboard || pad_free) { input.press = shortcut("vision"); }
            else if c.pressed.has(Buttons::RIGHT_SHOULDER) && (v.keyboard || pad_free) { input.press = shortcut("tads_zoom"); }
        }
        if sticks { sticks_fly(&mut input, c.mv, if glance { [0.0; 2] } else { c.aim }); }
        else if v.keyboard {
            input.cyclic = Vec2::new(c.mv[0], c.mv[1]);
            input.pedals = held(Buttons::RIGHT) - held(Buttons::LEFT);
            input.collective = held(Buttons::UP) - held(Buttons::DOWN);
        }
        // Right mouse button, or A: the pilot tags whom they look at; the gunner
        // with Q, or left on the cross.
        input.point = seat == Seat::Gunner && !flying && c.pressed.has(Buttons::LEFT) || seat == Seat::Pilot && flying && c.pressed.has(if v.keyboard { Buttons::LEFT_TRIGGER } else { Buttons::SOUTH }) && input.press.is_none();
        // Right mouse button, or A: lock on.
        input.lock = tads && !flying && c.pressed.has(if v.keyboard { Buttons::LEFT_TRIGGER } else { Buttons::SOUTH });
        input.fire = if v.keyboard { c.held.has(Buttons::RIGHT_TRIGGER) && (tads || v.hover.is_none() && v.area.is_none()) } else { c.triggers[1] > 0.5 };
        if seat == Seat::Pilot { input.fire |= self.pilot_fire; }
        if seat == Seat::Gunner { input.fire |= self.script.fire; input.slew += self.script.slew; }
        (seat, input)
    }

    /// One tick with the players' inputs; the computer crew plays the seats
    /// nobody sits in (unless `--ai off`).
    pub fn step(&mut self, humans: [Option<SeatInput>; 2]) {
        // `autocrew`: nobody plays, the computer flies and shoots.
        let humans = if self.autocrew { [None; 2] } else { humans };
        let mut clock = crate::timing::Clock::start();
        let dt = 1.0 / TICK_HZ;
        let ground = Land::new(&self.fly, &self.land, self.world.body.pos);
        self.land.borrow_mut().look_ahead(&self.fly, self.world.body.pos);
        let mut inputs = [SeatInput::default(); 2];
        for seat in [Seat::Pilot, Seat::Gunner] {
            let k = seat.index();
            inputs[k] = match humans[k] {
                Some(mut i) => { self.spent[k] &= i.fire; i.fire &= !self.spent[k]; i }
                None if self.opts.ai => self.crew[k].input(&self.world, seat, &ground, dt),
                None => SeatInput::default(),
            };
        }
        clock.lap("computer crew");
        self.world.tick(inputs, &ground);
        clock.lap("simulation");
        // A burst comes where the sight is laid, and then everything flies.
        if self.world.laser.is_some() { let p = self.world.sight_point(); self.land.borrow_mut().aimed_at(&self.fly, p.x, p.z); }
        // terrain_fly's clock (clouds, wind) runs at its own 60 Hz.
        if self.world.tick % 2 == 0 { self.fly.ticks += 1; }
        self.events();
        clock.skip();
        self.pilot_calls();
        self.gunner_calls();
        self.next_sortie(dt);
        clock.lap("calls and the next sortie");
    }

    /// Move player `view` to the other seat; the computer takes the one left.
    pub fn swap_seat(&mut self, view: usize) {
        let Some(v) = self.views.get_mut(view) else { return };
        v.seat = if v.seat == Seat::Pilot { Seat::Gunner } else { Seat::Pilot };
        v.through = false;
        let (seat, other) = (v.seat, if v.seat == Seat::Pilot { "GUNNER" } else { "PILOT" });
        self.crew[seat.index()] = Crew::new();
        // A gunner begins with their own eyes; the camera is a button away.
        if self.views.len() == 1 { self.world.sight = Sight::Head; }
        // The controls stay with the pilot's seat, whoever sits there now.
        if self.opts.ai && self.views.len() == 1 && self.world.flying == Some(Seat::Gunner) { self.world.flying = Some(Seat::Pilot); }
        if self.opts.ai && self.views.len() == 1 { self.say(&format!("YOU ARE THE {}  -  AI {other}", if seat == Seat::Pilot { "PILOT" } else { "GUNNER" })); }
    }

    /// The TADS picture's symbology, one green as on the real sight: where it
    /// looks (compass, azimuth and elevation), the crosshair and the next
    /// field of view, the vehicles and the tracker's gate, the laser range
    /// and where the gun's rounds will land.
    fn tads_hud(&self, list: &mut HudDrawList, rect: (u32, u32, u32, u32), fov_y: f32, alpha: f32, project: &dyn Fn(Vec3) -> Option<[f32; 2]>, layer: Layer) {
        let (flat, marks) = (!matches!(layer, Layer::Marks(..)), layer != Layer::Flat);
        let (x0, y0, w, h) = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
        let clip = if let Layer::Marks(_, _, all) = layer { all } else { [x0, y0, w, h] };
        let k = h / 720.0 * if layer == Layer::Screen { 1.2 } else if self.vr { SIGHT_SCALE } else { 1.0 };
        // What the eyes see marked outside is as large to them in here.
        let eyes = k / if self.vr && layer != Layer::Screen { SIGHT_SCALE } else { 1.0 };
        // No letters too small for a headset's pixels.
        let least = if layer == Layer::Screen { 19.0 } else if self.vr { 13.0 } else { 0.0 };
        let world = &self.world;
        // Night vision is green itself: its symbols are pale.
        let [cr, cg, cb] = if world.vision[1] == Vision::Nvg { [0.92, 1.0, 0.92] } else { [0.38, 1.0, 0.50] };
        let (green, faint) = ([cr, cg, cb, 0.95], [cr, cg, cb, 0.55]);
        let amber = [1.0, 0.80, 0.25, 0.95];
        let ink = |c: [f32; 4]| [c[0], c[1], c[2], 1.0].map(|v| (v * 255.0) as u8);
        let mut c = [x0 + w * 0.5, y0 + h * 0.5];
        // An eye beside the middle sees what the sight is on beside its own.
        if let Layer::Marks(aside, ..) = layer {
            if let (Some(p), Some(q)) = (project(self.world.sight_point()), project(self.world.sight_point() + aside)) { c = [c[0] + p[0] - q[0], c[1] + p[1] - q[1]]; }
        }
        // Lines carry a dark edge: the thermal picture can be white.
        let line = |list: &mut HudDrawList, p: [f32; 2], q: [f32; 2], wide: f32, colour: [f32; 4]| {
            list.line(p, q, (wide + 2.0) * k, [0.0, 0.0, 0.0, 0.5 * colour[3]], clip);
            list.line(p, q, wide * k, colour, clip);
        };
        let mut id = (rect.0 as u64) << 32 | 0xffff_0000;
        let mut text = |list: &mut HudDrawList, s: String, at: [f32; 2], size: f32, colour: [f32; 4], align: TextAlign| {
            id += 1;
            let wide = 700.0 * k;
            let x = match align { TextAlign::Left => at[0], TextAlign::Center => at[0] - wide * 0.5, TextAlign::Right => at[0] - wide };
            list.text.push(TextRun { id, text: s, position: [x, at[1]], bounds: clip, font_size: (size * k).max(least), color: ink(colour), font: FontFace::Body, align, width: wide });
            list.outline(id, 2.0 * k, [0, 0, 0, 200]);
        };
        // Corners of a box round `p`, `r` out and `arm` of it long.
        let corners = |list: &mut HudDrawList, p: [f32; 2], r: [f32; 2], arm: f32, wide: f32, colour: [f32; 4]| {
            for sx in [-1.0f32, 1.0] { for sy in [-1.0f32, 1.0] {
                let q = [p[0] + sx * r[0], p[1] + sy * r[1]];
                line(list, q, [q[0] - sx * r[1] * arm, q[1]], wide, colour);
                line(list, q, [q[0], q[1] - sy * r[1] * arm], wide, colour);
            } }
        };
        // Compass over the top: where the sight looks, and the nose under it.
        let los = world.body.rot * rotorwash::turret_direction(world.tads + world.pan);
        let bearing = |d: Vec3| d.x.atan2(-d.z).to_degrees();
        let look = bearing(los);
        let (ty, px) = (y0 + 66.0 * k, 5.0 * k);
        // In the headset as wide as the numbers under it.
        let reach = if self.vr && layer != Layer::Screen { (w * 0.40 / px).min(90.0) } else { 40.0 };
        if flat {
        for tick in ((look - reach) / 5.0).ceil() as i32..=((look + reach) / 5.0).floor() as i32 {
            let x = c[0] + (tick as f32 * 5.0 - look) * px;
            let long = tick.rem_euclid(6) == 0;
            line(list, [x, ty], [x, ty - if tick % 2 == 0 { 11.0 } else { 6.0 } * k], 2.0, green);
            if long && (x - c[0]).abs() > 34.0 * k {
                let name = match (tick * 5).rem_euclid(360) { 0 => "N".to_string(), 90 => "E".into(), 180 => "S".into(), 270 => "W".into(), d => format!("{:02}", d / 10) };
                text(list, name, [x, ty - 34.0 * k], 17.0, green, TextAlign::Center);
            }
        }
        line(list, [c[0] - reach * px, ty], [c[0] + reach * px, ty], 2.0, green);
        text(list, format!("{:03.0}", look.round().rem_euclid(360.0)), [c[0], ty - 42.0 * k], 26.0, green, TextAlign::Center);
        let nose = (world.body.heading().to_degrees() - look + 180.0).rem_euclid(360.0) - 180.0;
        let nx = c[0] + nose.clamp(-reach, reach) * px;
        list.triangle([[nx, ty + 3.0 * k], [nx - 7.0 * k, ty + 15.0 * k], [nx + 7.0 * k, ty + 15.0 * k]], green, clip);
        }
        // The aim: the middle of the picture, or where it is locked while they
        // look round. Out of the picture an arrow says which way it is.
        let locked = world.locked().is_some();
        // The picture goes on where the sight itself can turn no further.
        let past = project(world.sight_point()).is_none_or(|p| (p[0] - c[0]).hypot(p[1] - c[1]) > 24.0 * k);
        let aim = if locked || past { project(world.sight_point()) } else { Some(c) }.filter(|p| (p[0] - c[0]).abs() < w * 0.48 && (p[1] - c[1]).abs() < h * 0.46);
        if flat && aim.is_none_or(|p| (p[0] - c[0]).hypot(p[1] - c[1]) > 24.0 * k) { list.ring(c, 5.0 * k, 1.8 * k, faint, clip); }
        if flat && aim.is_none() {
            let limit = if world.tads.x.abs() > rotorwash::AZIMUTH_LIMIT - 0.01 { Vec2::X * -world.tads.x.signum() } else { Vec2::Y };
            let d = if locked { Vec2::new(-world.pan.x, world.pan.y).normalize_or(Vec2::X) } else { limit };
            let (tip, side) = (Vec2::from(c) + d * h * 0.30, d.perp() * 13.0 * k);
            let back = tip - d * 24.0 * k;
            list.triangle([tip.into(), (back + side).into(), (back - side).into()], amber, clip);
            let at = back - d * 34.0 * k;
            text(list, "LOCK".into(), [at.x, at.y - 10.0 * k], 18.0, amber, TextAlign::Center);
        }
        let middle = std::mem::replace(&mut c, aim.unwrap_or([-1.0e4; 2]));
        // Crosshair: a gap for the target, ticks to judge size by.
        for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].into_iter().filter(|_| marks) {
            line(list, [c[0] + dx * 16.0 * k, c[1] + dy * 16.0 * k], [c[0] + dx * 110.0 * k, c[1] + dy * 110.0 * k], 2.0, green);
            for t in [50.0, 80.0] {
                let q = [c[0] + dx * t * k, c[1] + dy * t * k];
                line(list, [q[0] - dy * 5.0 * k, q[1] - dx * 5.0 * k], [q[0] + dy * 5.0 * k, q[1] + dx * 5.0 * k], 2.0, green);
            }
        }
        let aim = std::mem::replace(&mut c, middle);
        // Corner brackets round what it would show three times as close.
        if flat && world.tads_zoom < rotorwash::ZOOM_MAX - 0.05 {
            let r = (fov_y / 6.0).tan() / (fov_y * 0.5).tan() * h * 0.5;
            corners(list, c, [r * 4.0 / 3.0, r], 0.25, 2.0, faint);
        }
        // Who is found, in a frame as large as they look; the locked one's is heavier.
        let armed = world.systems.master_arm && world.systems.gun;
        if marks {
        // Where command says to look, and where one was that got away.
        area_marks(list, world, &project, k, clip);
        for i in 0..world.plan.targets.len() {
            let Some((at, fresh)) = world.ghost(i) else { continue };
            let Some(p) = project(at + Vec3::Y * 1.2) else { continue };
            let (r, g, b) = { let c = danger(world.plan.targets[i].kind).1; (c[0], c[1], c[2]) };
            let pale = [r, g, b, 0.7 * fresh];
            if world.plan.targets[i].kind == TargetKind::Man { diamond(list, p, [DIAMOND * 0.8 * eyes, DIAMOND * eyes], 1.8 * eyes, pale, clip); } else { corners(list, p, [12.0 * k, 12.0 * k], 0.3, 1.5, pale); }
        }
        for (i, t) in world.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && world.in_sight(*k)) {
            let Some(p) = project(t.prev.0.lerp(t.pos, alpha) + (t.centre() - t.pos)) else { continue };
            let locked = world.track == Some(i);
            let (danger, colour) = danger(t.kind);
            // The frame fits round it as it looks from here.
            let stood = crate::wrecks::between(t, alpha);
            let half = match t.kind { TargetKind::Man => Vec3::new(0.38, 0.95, 0.38), TargetKind::Truck => Vec3::new(1.25, 1.55, 3.5), TargetKind::Aa => Vec3::new(1.5, 1.1, 1.8), TargetKind::Armour => Vec3::new(1.35, 1.25, 3.55), _ => Vec3::new(0.98, 1.15, 2.6) };
            let (mut lo, mut hi) = (p, p);
            for n in 0..8 {
                let s = Vec3::new(if n & 1 == 0 { -1.0 } else { 1.0 }, if n & 2 == 0 { -1.0 } else { 1.0 }, if n & 4 == 0 { -1.0 } else { 1.0 });
                let Some(q) = project(stood.transform_point3(half * s + Vec3::Y * half.y)) else { continue };
                for a in 0..2 { lo[a] = lo[a].min(q[a]); hi[a] = hi[a].max(q[a]); }
            }
            let c = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
            let r = [0, 1].map(|a| ((hi[a] - lo[a]) * 0.5 + 3.0 * k).max(6.0 * k));
            let thick = if locked { 3.0 } else { 2.0 };
            // A man wears a diamond, a vehicle corners, and the most dangerous a whole frame.
            if t.kind == TargetKind::Man { diamond(list, p, [DIAMOND * 0.8 * eyes, DIAMOND * eyes], thick * 0.9 * eyes, colour, clip); }
            else if danger < 2 { corners(list, c, r, if locked { 0.6 } else { 0.35 }, thick, colour); }
            else {
                let tip = |x: f32, y: f32| [c[0] + x * r[0] * 1.1, c[1] + y * r[1] * 1.1];
                for (a, b) in [(tip(-1.0, -1.0), tip(1.0, -1.0)), (tip(1.0, -1.0), tip(1.0, 1.0)), (tip(1.0, 1.0), tip(-1.0, 1.0)), (tip(-1.0, 1.0), tip(-1.0, -1.0))] { line(list, a, b, thick, colour); }
            }
            // How much is left of a vehicle they shoot at.
            if locked && t.kind != TargetKind::Man && t.health < 1.0 { text(list, format!("{:.0}%", t.health * 100.0), [c[0], c[1] + r[1] + 8.0 * k], 18.0, colour, TextAlign::Center); }
        }
        // The spot on the ground the laser marks.
        if let Some(p) = world.mark.and_then(project) {
            corners(list, p, [22.0 * k, 22.0 * k], 0.5, 3.0, green);
            list.circle(p, 3.0 * k, green, clip);
            text(list, "LASER".into(), [p[0], p[1] + 30.0 * k], 18.0, green, TextAlign::Center);
        }
        // Where rounds fired now would land: on the crosshair once settled.
        gun_mark(list, world, project, alpha, eyes, clip);
        // A round that hit answers in the crosshair.
        if self.since_hit < 0.16 { for (dx, dy) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            line(list, [aim[0] + dx * 10.0 * k, aim[1] + dy * 10.0 * k], [aim[0] + dx * 22.0 * k, aim[1] + dy * 22.0 * k], 3.5, amber);
        } }
        }
        if !flat { return; }
        if self.arm { text(list, "ARM".into(), [c[0], c[1] + 124.0 * k], 17.0, amber, TextAlign::Center); }
        regard_mark(list, world, [c[0], y0 + h - 62.0 * k], 105.0 * k, k, clip);
        // The numbers: aircraft left, sight and weapon in the lower corners.
        let b = &world.body;
        let agl = (b.pos.y - self.fly.ground(b.pos.x, b.pos.z) + world.frame.wheels[0].y).max(0.0) * 3.281;
        let left = x0 + 24.0 * k;
        text(list, format!("{:.0} KT", b.vel.length() * 1.944), [left, c[1] - 28.0 * k], 20.0, green, TextAlign::Left);
        text(list, format!("{agl:.0} FT"), [left, c[1]], 20.0, green, TextAlign::Left);
        let foot = y0 + h - 116.0 * k;
        let fov = displays::magnified(world.tads_zoom);
        text(list, format!("TADS x{fov:.0}"), [left, foot], 20.0, green, TextAlign::Left);
        text(list, world.vision[1].label().into(), [left, foot + 26.0 * k], 20.0, green, TextAlign::Left);
        text(list, world.laser.map_or("RNG ----".into(), |r| format!("RNG {r:.0} M")), [left, foot + 52.0 * k], 24.0, green, TextAlign::Left);
        let right = x0 + w - 24.0 * k;
        text(list, world.time_of_flight().map_or("TOF --".into(), |t| format!("TOF {t:.1} S")), [right, foot + 26.0 * k], 20.0, green, TextAlign::Right);
        text(list, if armed { format!("30MM {}", world.rounds_left) } else { "SAFE".into() }, [right, foot + 52.0 * k], 24.0, if armed { amber } else { green }, TextAlign::Right);
        pull_up(list, world, [c[0], c[1] - 170.0 * k], 34.0 * k, clip);
        car_bar(list, world, [c[0], c[1] - 205.0 * k], k, clip);
        // One line on the state of the shot.
        let settled = project(world.gun_point()).is_some_and(|p| (p[0] - aim[0]).hypot(p[1] - aim[1]) < 30.0 * k);
        let state = if world.gun_cooldown > 0.0 { "FIRING" } else if world.locked().is_some() && armed && settled { "LOCKED - SHOOT" } else if world.locked().is_some() { "LOCKED" } else { "" };
        if !state.is_empty() { text(list, state.into(), [c[0], c[1] + 124.0 * k], 22.0, if armed { amber } else { green }, TextAlign::Center); }
    }

    /// The same symbols for the gunner's display, over what its camera sees.
    fn screen_hud(&self, cam: &Camera, up: Vec3, alpha: f32) -> HudDrawList {
        let size = [683, 512];
        let mut list = HudDrawList::new(size);
        let fwd = (cam.target - cam.pos).normalize();
        let right = fwd.cross(up).normalize();
        let (above, f) = (right.cross(fwd), size[1] as f32 * 0.5 / (cam.fov_y * 0.5).tan());
        let project = |p: Vec3| { let d = p - cam.pos; let z = d.dot(fwd); (z > 0.5).then(|| [size[0] as f32 * 0.5 + d.dot(right) / z * f, size[1] as f32 * 0.5 - d.dot(above) / z * f]) };
        self.tads_hud(&mut list, (0, 0, size[0], size[1]), cam.fov_y, alpha, &project, Layer::Screen);
        list
    }

    fn vision_of(&self, v: &View) -> Vision {
        let vision = self.world.vision[v.seat.index()];
        if v.outside { Vision::Day } else if v.seat == Seat::Gunner && self.world.sight == Sight::Tads { vision } else { vision.worn() }
    }

    /// Views that see the thermal picture (bit i: view i).
    fn flir_mask(&self) -> u8 {
        self.views.iter().enumerate().filter(|(_, v)| self.vision_of(v).thermal()).fold(0, |m, (i, _)| m | 1 << i)
    }

    /// Views looking through the TADS.
    fn sight_mask(&self) -> u8 {
        self.views.iter().enumerate().filter(|(_, v)| v.seat == Seat::Gunner && self.world.sight == Sight::Tads && !v.outside).fold(0, |m, (i, _)| m | 1 << i)
    }

    /// Whether this view is a pilot's who looks through the aircraft: it needs power.
    fn looks_through(&self, v: &View) -> bool { v.through && v.seat == Seat::Pilot && !v.outside && self.world.systems.ac() }

    /// What the split-screen views are, for posing the aircraft.
    fn watch(&self) -> rig::Watch {
        let mut w = rig::Watch { flir: self.flir_mask(), sight: self.sight_mask(), kick: self.kick, ..Default::default() };
        for (i, v) in self.views.iter().enumerate() {
            if self.looks_through(v) { w.through |= 1 << i; } else if !v.outside { w.seats[v.seat.index()] |= 1 << i; }
            w.hover[i.min(1)] = v.hover;
            w.glass[i.min(1)] = v.glass.map(|(side, at)| (v.seat, side, at));
        }
        w
    }

    /// The switch the current checklist step asks for, if a player sits there.
    fn next_switch(&self) -> Option<usize> {
        if !self.settings.rings { return None; }
        let (seat, id) = self.world.next_switch()?;
        self.views.iter().any(|v| v.seat == seat && !v.outside).then(|| self.world.cockpit.find(seat, id)).flatten()
    }

    /// The nose sight's camera. `nudge` turns it on ahead of the simulation
    /// (azimuth and elevation), for a head that moved since the last tick.
    fn tads_camera(&self, alpha: f32, nudge: Vec2) -> (Camera, Vec3) {
        self.nose_camera(alpha, (self.world.prev_tads + self.world.prev_pan).lerp(self.world.tads + self.world.pan, alpha) + nudge, self.world.zoom(alpha))
    }

    /// What the gunner looks at, for the pilot's display.
    fn gunner_camera(&self, alpha: f32) -> (Camera, Vec3) {
        let (line, zoom) = self.world.gunner_line(alpha);
        self.nose_camera(alpha, line, zoom)
    }

    /// The camera in the nose along `line` (azimuth and elevation).
    fn nose_camera(&self, alpha: f32, line: Vec2, zoom: f32) -> (Camera, Vec3) {
        let h = rig::aircraft(&self.world, alpha);
        let pos: Vec3 = h.transform_point3(TADS);
        // The guns shake the picture, more the further it is zoomed in, and only
        // that: where the rounds go doesn't change.
        let (t, fov) = (self.world.clock() + alpha / TICK_HZ, rotorwash::field_of_view(zoom));
        let line = line + Vec2::new((t * 143.0).sin() + 0.6 * (t * 87.0).sin(), (t * 121.0 + 1.0).sin() + 0.7 * (t * 71.0).cos()) * self.kick * fov * 0.006 * shaken(fov);
        let dir = h.transform_vector3(rotorwash::turret_direction(line));
        (Camera { pos, target: pos + dir * 1.0e4, fov_y: rotorwash::field_of_view(zoom), near: 0.5 }, level(dir, h.transform_vector3(Vec3::Y)))
    }

    fn camera(&self, v: &View, alpha: f32) -> (Camera, Vec3) {
        let h = rig::aircraft(&self.world, alpha);
        let (_, rot, _) = h.to_scale_rotation_translation();
        if v.outside {
            let centre = h.translation.into();
            let far: f32 = std::env::var("RW_CHASE").ok().and_then(|s| s.parse().ok()).unwrap_or(24.0);
            let back = Quat::from_rotation_y(rot.to_euler(glam::EulerRot::YXZ).0 + v.yaw) * Vec3::new(0.0, far * 0.25, far);
            return (Camera { pos: centre + back, target: centre, fov_y: 55f32.to_radians(), near: 0.1 }, Vec3::Y);
        }
        if v.seat == Seat::Gunner && self.world.sight == Sight::Tads {
            return self.tads_camera(alpha, Vec2::ZERO);
        }
        let yaw = v.prev.0 + (v.yaw - v.prev.0) * alpha;
        let pitch = v.prev.1 + (v.pitch - v.prev.1) * alpha;
        let head = rot * rig::head(yaw, pitch);
        let pos: Vec3 = h.transform_point3(self.world.eye(v.seat));
        let dir = head * Vec3::NEG_Z;
        let fov = if self.views.len() > 1 { 52f32 } else { 70f32 };
        (Camera { pos, target: pos + dir * 1.0e4, fov_y: fov.to_radians(), near: 0.03 }, head * Vec3::Y)
    }

    /// Seconds played, through every sortie, `alpha` on the way to the next tick.
    fn clock(&self, alpha: f32) -> f64 { (self.fly.ticks as f64 * 2.0 + (self.world.tick % 2) as f64 + alpha as f64 - 1.0) / TICK_HZ as f64 }

    fn events(&mut self) {
        let dt = 1.0 / TICK_HZ;
        let said = self.message.clone().map(|m| m.0);
        self.since_hit += dt;
        if let Some(l) = &mut self.layout { l.debris.advance(dt); }
        let time = self.world.tick as f32 / TICK_HZ;
        let mut clock = crate::timing::Clock::start();
        self.landed_trees(time);
        for e in self.world.events.clone() {
            match e {
                Event::Impact { pos, hit } => {
                    self.shell(time, pos, hit);
                    // Shell after shell on armour: it takes something heavier.
                    if hit && self.world.plan.targets.iter().any(|t| t.alive() && t.kind == TargetKind::Armour && t.pos.distance(pos) < 4.0) {
                        if time - self.bounced.1 > 6.0 { self.bounced = (0, time); }
                        self.bounced.0 += 1;
                        if self.bounced.0 == 10 { self.say("30 MM WON'T STOP ARMOUR. MISSILES OR ROCKETS!"); self.bounced.1 = time + 20.0; }
                    }
                }
                Event::Destroyed { target } => { self.off_the_bed(time, target, 1.2); self.blow_up(time, target); self.few_left(target); }
                Event::Disabled { target } => {
                    self.off_the_bed(time, target, 0.5);
                    let t = self.world.plan.targets[target].clone();
                    self.since_hit = 0.0;
                    self.blast(t.pos + Vec3::Y * 1.3, 2.2, 0.4, 24.0);
                    self.say("TARGET STOPPED");
                }
                Event::Spotted { target, seat } => {
                    if self.sounds.is_none() || !self.world.computers[seat] { self.spotted(target, seat); }
                }
                Event::Pointed { target, seat } => if seat == 0 && !self.views.iter().any(|v| v.seat == Seat::Gunner) { self.say(if self.crew[1].barred().is_some_and(|b| b.0 == target) { "GUNNER: SEE IT. NO SHOT FROM HERE." } else { "GUNNER: SEE IT." }); },
                Event::Felled { target, from, force } => {
                    let fly = &self.fly;
                    let t = self.world.plan.targets[target].clone();
                    let much = self.wrecks.bodies.fell(target, &t, from, force, |x, z| fly.ground(x, z));
                    self.blood(time, t.centre(), from, much);
                }
                Event::Hit { pos } => self.sparks.emit(time, &Emitter { position: pos, count: 60, velocity: self.world.body.vel, speed: [2.0, 9.0], life: [0.15, 0.5], ..Emitter::sparks() }),
                // Needles, twigs and bark, thrown out flat by the blades.
                Event::Branches { pos, bite } => {
                    let green = Vec3::new(0.06, 0.10, 0.03);
                    let base = Emitter { position: pos, radius: 1.2, spread: 1.5, velocity: self.world.body.vel * 0.6, bounce: 0.1, turbulence: 1.5, ..Emitter::dust() };
                    self.sparks.emit(time, &Emitter { count: (120.0 + 500.0 * bite) as u32, speed: [4.0, 22.0], life: [0.6, 1.8], size: [0.05, 0.03], color: [green.extend(1.0), green.extend(0.0)], drag: 1.6, gravity: 5.0, shape: Shape::Trail, stretch: 0.006, ..base });
                    self.sparks.emit(time, &Emitter { count: (10.0 + 90.0 * bite) as u32, speed: [6.0, 28.0], life: [0.8, 2.0], size: [0.10, 0.08], color: [Vec4::new(0.05, 0.034, 0.022, 1.0), Vec4::new(0.05, 0.034, 0.022, 0.0)], drag: 0.6, gravity: 9.8, shape: Shape::Trail, stretch: 0.01, ..base });
                }
                // The tree falls, and is out of everybody's way.
                Event::Timber { foot, away, height } => {
                    self.fly.seconds = Some(self.clock(1.0));
                    if self.fly.fell(foot, away) {
                        self.land.borrow_mut().felled(foot);
                        self.wrecks.falling.push(crate::wrecks::Falling::new(time, foot, away, height));
                    }
                    let wood = Vec3::new(0.24, 0.15, 0.08);
                    self.sparks.emit(time, &Emitter { position: foot + Vec3::Y * 1.2, radius: 0.5, spread: 1.4, count: 420, speed: [3.0, 14.0], life: [0.6, 1.8], size: [0.12, 0.06], color: [wood.extend(1.0), wood.extend(0.0)], drag: 1.0, gravity: 9.0, ..Emitter::dust() });
                    let green = Vec3::new(0.05, 0.09, 0.03);
                    self.sparks.emit(time, &Emitter { position: foot + Vec3::Y * height * 0.6, radius: 2.0, spread: 1.5, count: 260, speed: [1.0, 5.0], life: [1.2, 3.0], size: [0.07, 0.05], color: [green.extend(1.0), green.extend(0.0)], drag: 2.0, gravity: 2.5, turbulence: 1.5, ..Emitter::dust() });
                }
                // A round into a trunk: pale chips and bark.
                Event::Splinters { pos } => {
                    let wood = Vec3::new(0.30, 0.19, 0.09);
                    self.sparks.emit(time, &Emitter { position: pos, radius: 0.3, spread: 1.3, count: 90, speed: [4.0, 16.0], life: [0.5, 1.4], size: [0.07, 0.04], color: [wood.extend(1.0), wood.extend(0.0)], drag: 1.2, gravity: 9.0, ..Emitter::dust() });
                }
                // Blades on concrete: a fan of sparks and grit.
                Event::Scrape { pos, .. } => {
                    self.sparks.emit(time, &Emitter { position: pos, count: 220, velocity: self.world.body.vel * 0.5, speed: [6.0, 32.0], life: [0.2, 0.9], ..Emitter::sparks() });
                    let grit = Vec3::splat(0.10);
                    self.sparks.emit(time, &Emitter { position: pos, count: 60, radius: 0.5, spread: 1.5, velocity: self.world.body.vel * 0.3, speed: [3.0, 14.0], life: [0.5, 1.4], size: [0.05, 0.03], color: [grit.extend(1.0), grit.extend(0.0)], drag: 0.8, gravity: 9.8, shape: Shape::Trail, stretch: 0.006, bounce: 0.2, ..Emitter::dust() });
                }
                Event::Shot { pos } => if self.world.tads_zoom < 1.5 {
                    // A tongue of fire at the muzzle, over before it can hang behind.
                    self.sparks.emit(time, &Emitter { position: pos, direction: self.world.gun_direction(), radius: 0.05, spread: 0.22, velocity: self.world.body.vel, count: 40,
                        speed: [10.0, 45.0], life: [0.015, 0.05], size: [0.16, 0.05], glow: 60_000.0, gravity: 0.0, bounce: -1.0, ..Emitter::sparks() });
                },
                Event::Launch { pos } => {
                    self.sparks.emit(time, &Emitter { position: pos, direction: -self.world.body.forward(), radius: 0.1, spread: 0.3, velocity: self.world.body.vel, count: 500,
                        duration: 0.12, speed: [8.0, 40.0], life: [0.1, 0.45], bounce: -1.0, ..Emitter::sparks() });
                    self.say("HELLFIRE AWAY");
                }
                Event::Hydra { pos } => {
                    self.sparks.emit(time, &Emitter { position: pos, direction: -self.world.body.forward(), radius: 0.08, spread: 0.35, velocity: self.world.body.vel, count: 220,
                        duration: 0.08, speed: [8.0, 34.0], life: [0.08, 0.35], bounce: -1.0, ..Emitter::sparks() });
                }
                Event::Armed { weapon } => self.say(match weapon { Weapon::Hellfire => "HELLFIRE", Weapon::Hydra => "ROCKETS" }),
                // With a mixer the radio owns these captions and their timing.
                // Keep the text-only fallback when sound is unavailable.
                Event::Column { .. } | Event::Call { .. } | Event::Team(_) | Event::Tension(_) | Event::HoldFire
                    if self.sounds.is_some() => {}
                Event::Column { call } => {
                    use rotorwash::column::Call;
                    self.say(match call {
                        Call::Hello => "COMMAND: THE COLUMN IS ON THE VALLEY ROAD. HIT THE FIRST ONE, THEN THE LAST ONE.",
                        Call::Halted => "COMMAND: THE FIRST ONE BLOCKS THE ROAD. THEY'RE STANDING STILL. NOW THE LAST ONE!",
                        Call::Shut => "COMMAND: THEY CAN'T GO FORWARD OR BACK. FINISH IT.",
                        Call::Round => "COMMAND: THEY FOUND A WAY ROUND THE WRECK. THEY'RE MOVING AGAIN.",
                        Call::Halfway => "COMMAND: THE COLUMN IS HALFWAY. DON'T LET IT THROUGH.",
                        Call::Second => "COMMAND: GOOD. THE SECOND HALF IS RIGHT BEHIND THEM. SAME AGAIN.",
                        Call::Close => "SAFE HOUSE: WE CAN SEE THEM COMING! STOP THEM!",
                    });
                }
                Event::Call { call } => {
                    use rotorwash::escort::Call;
                    self.say(match call {
                        Call::Hello => "DRIVER: GOOD TO SEE YOU UP THERE. THEY COME OUT IN A MOMENT.",
                        Call::Boarding => "DRIVER: HERE THEY ARE. DOORS OPEN.",
                        Call::Ready => "DRIVER: ENGINE'S WARM. TEN SECONDS.",
                        Call::Area => "COMMAND: ENEMIES REPORTED AHEAD. SEARCH THE MARKED AREA.",
                        Call::Exact => "COMMAND: ENEMIES AHEAD, WE KNOW ALMOST WHERE. FIND THEM.",
                        Call::Rolling => "DRIVER: WE'RE ROLLING. STAY CLOSE.",
                        Call::Behind => "DRIVER: GUN TRUCK PULLING OUT BEHIND US!",
                        Call::Left => "DRIVER: GUN TRUCK ON THE SIDE ROAD, LEFT!",
                        Call::Right => "DRIVER: GUN TRUCK ON THE SIDE ROAD, RIGHT!",
                        Call::Rockets => "DRIVER: THAT ONE HAS ROCKETS! TAKE IT FIRST!",
                        Call::Block => "DRIVER: ROADBLOCK AHEAD! WE'RE STOPPING. CLEAR THE WAY!",
                        Call::MenLeft => "DRIVER: MEN WAITING AHEAD, LEFT OF THE ROAD.",
                        Call::MenRight => "DRIVER: MEN WAITING AHEAD, RIGHT OF THE ROAD.",
                        Call::Village => "DRIVER: VILLAGE AHEAD. WATCH THE HOUSES.",
                        Call::Resort => "DRIVER: CUTTING THROUGH THE RESORT. FOLLOW ME BETWEEN THE TOWERS.",
                        Call::Hurt => "DRIVER: WE CAN'T TAKE MUCH MORE OF THIS!",
                        Call::Dying => "DRIVER: WE'RE LOSING THE VIP! HELP US!",
                    });
                }
                Event::Civilian { .. } => {
                    let c = self.world.plan.people().map_or((0, 0), |c| (c.crowd.hit, c.limit));
                    // Losing never comes out of nowhere.
                    self.say(if c.0 * 3 > c.1 * 2 { "COMMAND: CIVILIANS ARE DYING! ONCE MORE AND WE PULL YOU OUT!" } else { "COMMAND: YOU HIT A CIVILIAN! CAREFUL!" });
                }
                Event::CarHit { pos } => { self.blast(pos + Vec3::Y * 0.9, 5.5, 0.9, 60.0); self.sparks.emit(time, &Emitter { position: pos + Vec3::Y, count: 300, speed: [5.0, 22.0], ..Emitter::sparks() }); }
                Event::Torched { pos } => self.blast(pos + Vec3::Y * 0.8, 3.0, 0.8, 40.0),
                Event::Tension(mood) => {
                    use rotorwash::city::Mood;
                    self.say(match mood {
                        Mood::Warned => "COMMAND: WARNING SHOTS IN THE AIR. HOLD YOUR FIRE.",
                        Mood::Aiming => "COMMAND: THEY ARE TAKING AIM AT THE PEOPLE!",
                        _ => "SHIELD: SHOTS FIRED! SHOTS FIRED!",
                    });
                }
                Event::Team(say) => {
                    use rotorwash::exfil::Say;
                    self.say(match say {
                        Say::Ready => "TEAM: WE ARE WITH THE VIP AT THE STAGE. WATCH THE ROOFS FOR US.",
                        Say::Rifles => "SHIELD: RIFLES ACROSS THE STREET. MARKED FOR YOU. HOLD FIRE.",
                        Say::Cover => "SHIELD: SHOTS FIRED! VIP BEHIND THE STAGE!",
                        Say::Moving => "TEAM: WE ARE MOVING THE VIP. KEEP THE STREETS CLEAR!",
                        Say::Halfway => "TEAM: HALFWAY TO THE CAR. LOOK AHEAD OF US.",
                        Say::Hurt => "TEAM: WE ARE TAKING FIRE! WHERE ARE YOU?",
                        Say::Dying => "TEAM: THE VIP IS HIT! WE NEED YOU NOW!",
                        Say::Aboard => "TEAM: THE VIP IS IN THE CAR. GO, GO!",
                        Say::Ours => "TEAM: CEASE FIRE! YOU HIT ONE OF US!",
                        Say::Close => "TEAM: THAT WAS CLOSE. WATCH WHERE YOU SHOOT!",
                    });
                }
                Event::HoldFire => if self.message.is_none() { self.say("COMMAND: HOLD YOUR FIRE!"); },
                Event::Murder { pos } => self.blood(time, pos + Vec3::Y * 1.2, pos + Vec3::Y * 1.2 + (self.world.plan.objective - pos).normalize_or(Vec3::X), 0.5),
                Event::Rocket { pos } => {
                    self.sparks.emit(time, &Emitter { position: pos, radius: 0.1, spread: 0.6, count: 260, duration: 0.1, speed: [6.0, 26.0], life: [0.1, 0.4], ..Emitter::sparks() });
                    self.say("ROCKET!");
                }
                // The flash and the dust where it leaves, to find who shot it by.
                Event::Incoming { pos } => {
                    self.sparks.emit(time, &Emitter { position: pos, radius: 0.2, spread: 0.8, count: 700, duration: 0.15, speed: [6.0, 36.0], life: [0.1, 0.6], ..Emitter::burning() });
                    self.dirt(time, pos - Vec3::Y * 1.8, 1.5);
                }
                Event::Shaken { .. } => self.say("MISSILE LOST YOU"),
                Event::RocketBurst { pos } => { self.blast(pos + Vec3::Y * 0.8, 10.5, 0.85, 110.0); self.dirt(time, pos, 2.3); self.dig(pos, 2.6); }
                Event::Burst { pos } => { for p in self.wrecks.bodies.stir(pos, 8.0) { self.blood(time, p, pos, 0.8); } self.blast(pos + Vec3::Y, 14.0, 1.2, 160.0); self.dirt(time, pos, 3.0); self.dig(pos, 3.8); }
                Event::Crash if self.world.fatal.is_none() => self.say(if self.world.on_ground { "CRASHED" } else { "ENGINE FAILURE" }),
                // The last thing they see: fire coming at the windscreen.
                Event::Crash => {
                    let b = self.world.body;
                    let nose = b.point(Vec3::new(0.0, -1.0, -8.0));
                    let nose = Vec3::new(nose.x, nose.y.max(self.fly.ground(nose.x, nose.z) + 0.5), nose.z);
                    self.blast(nose, 9.0, 0.3, 90.0);
                    self.sparks.emit(time, &Emitter { position: nose, direction: -b.forward(), spread: 0.9, count: 900, duration: 0.05, speed: [20.0, 90.0], life: [0.1, 0.5], ..Emitter::burning() });
                    self.dirt(time, nose, 4.0);
                }
                Event::Complete => {}
                _ => {}
            }
        }
        if let Some(c) = self.world.plan.people_mut() { if let Some(m) = &mut self.people_moved { m.append(&mut c.crowd.changed); } }
        self.citizens(time);
        self.flash_team(time);
        // The march cheers its speaker as long as nobody threatens it.
        let calm = self.world.plan.exfil.is_some() && self.world.plan.city.as_ref().and_then(|c| c.standoff.as_ref()).is_some_and(|s| s.mood == rotorwash::city::Mood::Calm);
        self.cheer += (f32::from(calm) - self.cheer) * (dt * if calm { 0.8 } else { 4.0 }).min(1.0);
        self.crumble(time);
        clock.lap("effects");
        self.wake.tick(&self.world);
        self.kick *= (-dt / 0.09).exp();
        for e in &self.world.events {
            self.kick = self.kick.max(match e { Event::Shot { .. } => 0.45, Event::Hydra { .. } => 0.7, Event::Launch { .. } => 1.0, _ => 0.0 });
        }
        self.burn();
        self.burn_traffic();
        let fly = &self.fly;
        let shots = self.world.events.iter().filter_map(|e| match e { Event::EnemyShot { target } => Some(*target), _ => None });
        self.wrecks.bodies.watch(&self.world.plan.targets, |k| self.world.aims_at(k), self.world.body.pos, self.world.hold_fire(), shots);
        let land = &self.land;
        self.wrecks.tick(|x, z| land.borrow_mut().under(fly, x, z));
        clock.lap("bodies and wrecks");
        // Hellfires draw a line of smoke through the sky.
        if self.world.tick % 2 == 0 { for r in self.world.hydras.iter().filter(|r| r.burning()) { self.fx.exhaust_smoke(time, r.pos - r.vel.normalize_or_zero(), 0.45); } }
        if self.world.tick % 2 == 0 { for m in self.world.missiles.iter().chain(&self.world.rockets).chain(self.world.seekers.up.as_ref().map(|s| &s.body)) { self.fx.exhaust_smoke(time, m.pos - m.vel.normalize_or_zero() * 1.4, 0.9); } }
        // Not while it still falls: the menu would hold it in the air.
        if self.world.fallen { self.wrecked += dt; }
        if self.world.fatal.is_some() && !self.lingers { self.ended += dt; }
        let radio = self.message.as_ref().is_some_and(|m| said.as_ref() != Some(&m.0));
        if let (Some(s), Some(v)) = (&mut self.sounds, self.views.first()) {
            let gaze = if v.outside { Vec3::NEG_Z } else { self.gaze.unwrap_or_else(|| rig::head_dir(v.yaw, v.pitch)) };
            s.tick(&self.world, &self.wake, v.seat, gaze, v.outside, radio, self.arm);
        }
        clock.lap("sound");
        if let Some((mix, pcm)) = &mut self.tape {
            let from = pcm.len();
            pcm.resize(from + (audio::SAMPLE_RATE / TICK_HZ) as usize * 2, 0.0);
            mix.render(&mut pcm[from..], 2);
        }
        if let Some(m) = &mut self.message { m.1 -= dt; if m.1 <= 0.0 { self.message = None; } }
    }
    /// An explosion of `radius` metres of fireball that lights up the ground
    /// `light` metres round it.
    fn blast(&mut self, pos: Vec3, radius: f32, smoke: f32, light: f32) {
        let time = self.world.tick as f32 / TICK_HZ;
        let blast = render::blast::Blast { dust_radius: radius * 1.5, cluster: radius > 8.0, smoke, light_range: Some(light), ..render::blast::Blast::new(pos, radius, Vec3::new(1.0, 0.62, 0.22)) };
        let fly = &self.fly;
        // Two hundred heights for its dust: the remembered ones will do.
        let land = &self.land;
        let ground = |at: Vec3, reach: f32| { let h = land.borrow_mut().rough(fly, at.x, at.z); (at.y >= h - 0.5 && at.y - h <= reach).then_some(h) };
        render::blast::explode(&mut self.fx, Some(&mut self.sparks), time, &blast, &ground);
    }
    /// Earth thrown up, `size` metres wide at its foot and several times as high.
    fn dirt(&mut self, time: f32, pos: Vec3, size: f32) {
        self.sparks.emit(time, &Emitter { position: pos, radius: 0.25 * size, spread: 0.42, speed: [3.0 * size.sqrt(), 13.0 * size.sqrt()], count: (240.0 * size) as u32, life: [0.7, 1.7], size: [0.10 * size.sqrt(), 0.34 * size.sqrt()],
            color: [Vec3::new(0.20, 0.155, 0.11).extend(0.85), Vec3::new(0.32, 0.28, 0.22).extend(0.0)], gravity: 9.8, drag: 1.1, turbulence: 1.0, ..Emitter::dust() });
        for k in 0..3 { self.fx.ground_dust(time, pos + Vec3::Y * 0.4 * size, Vec3::Y * (1.2 + k as f32 * 1.4) * size, (0.8 + 0.25 * k as f32) * size); }
    }
    /// The small blue lights our own people wear, each flashing in their own
    /// time: a bright core in a wide halo, that far off stays as large as an eye can see.
    fn flash_team(&mut self, time: f32) {
        if self.world.plan.exfil.is_none() { return; }
        let (now, eye) = (self.world.clock(), self.world.body.pos);
        for n in 1..rotorwash::exfil::PEOPLE {
            let turn = |t: f32| (t * 0.9 + n as f32 * 0.37).floor();
            if turn(now) == turn(now - 1.0 / TICK_HZ) { continue; }
            let Some(at) = crate::city::mate(&self.world, n, now) else { continue };
            let head = |m: glam::Affine3A| m.transform_point3(Vec3::Y * 1.9);
            let velocity = crate::city::mate(&self.world, n, now + 0.1).map_or(Vec3::ZERO, |to| (head(to) - head(at)) * 10.0);
            let wide = (at.translation.distance(eye.into()) * 0.0035).max(0.10);
            let blue = Vec3::new(0.12, 0.42, 1.0);
            let base = Emitter { position: head(at), radius: 0.0, velocity, speed: [0.0; 2], count: 1, duration: 0.0, gravity: 0.0, drag: 0.0, turbulence: 0.0, bounce: -1.0, stretch: 0.0, additive: 1.0, shape: Shape::Soft, ..Emitter::sparks() };
            self.sparks.emit(time, &Emitter { size: [wide; 2], life: [0.30; 2], glow: 160_000.0, color: [Vec3::new(0.65, 0.82, 1.0).extend(1.0), blue.extend(0.0)], ..base });
            self.sparks.emit(time, &Emitter { size: [wide * 6.0, wide * 4.0], life: [0.34; 2], glow: 16_000.0, color: [blue.extend(1.0), blue.extend(0.0)], ..base });
        }
    }

    /// A crater of this radius where something hit, if there is ground, or a
    /// hole in the building that it hit.
    fn dig(&mut self, pos: Vec3, size: f32) {
        if let Some(face) = self.world.plan.houses.face(pos).filter(|f| f.out.y > 0.5 || f.at.y > f.foot + 0.6) { return self.breach(&face, size); }
        let town = self.town.filter(|t| rotorwash::city::inside_town(t.inside(pos)));
        let paved = town.map(|t| t.at.y + rotorwash::city::STREET);
        let fly = &self.fly;
        self.wrecks.craters.dig(pos, size, paved.is_some(), self.world.clock(), &|x, z| paved.unwrap_or_else(|| fly.ground(x, z)));
    }
    /// A building hit: a hole, and what was there flies out and falls down
    /// along it in dust.
    fn breach(&mut self, face: &rotorwash::village::Face, size: f32) {
        let time = self.world.tick as f32 / TICK_HZ;
        // Walls are harder than soil.
        let size = if size < 1.0 { 0.32 } else { size * 0.72 };
        // Where it went right through there is no wall to paint a hole on.
        if self.world.plan.houses.solid(face.at - face.out * 0.6) { self.wrecks.breaches.hit(face, size, self.world.clock()); }
        let (from, brick) = (face.at + face.out * 0.6, Vec3::new(0.34, 0.27, 0.21));
        let base = Emitter { position: from, radius: size * 0.6, direction: (face.out + Vec3::Y * 0.25).normalize(), spread: 0.9, turbulence: 1.0, ..Emitter::dust() };
        self.sparks.emit(time, &Emitter { count: (90.0 * size * size) as u32 + 24, speed: [2.0, 9.0 + 3.0 * size], life: [0.8, 2.4], size: [0.05 + 0.03 * size, 0.04], color: [brick.extend(1.0), brick.extend(0.8)], gravity: 9.8, drag: 0.4, ..base });
        self.sparks.emit(time, &Emitter { count: (26.0 * size) as u32 + 8, speed: [0.8, 2.5 + 1.8 * size], life: [1.6, 3.0 + size], size: [0.5 + 0.4 * size, 1.4 + 1.6 * size], color: [(brick * 1.25).extend(0.55), (brick * 1.4).extend(0.0)], gravity: 0.5, drag: 1.8, ..base });
        if size > 0.8 {
            // It runs down the wall and rolls out over the street.
            if face.out.y < 0.5 { for k in 0..4 {
                let down = from.lerp(Vec3::new(from.x, face.foot + 0.5, from.z), k as f32 / 3.0);
                self.sparks.emit(time, &Emitter { position: down, count: (16.0 * size) as u32, speed: [0.5, 1.5 + k as f32], life: [2.0, 5.0], size: [0.9, 2.6 + size], color: [(brick * 1.2).extend(0.45), (brick * 1.4).extend(0.0)], gravity: 1.2, drag: 1.4, ..base });
            } }
            self.sparks.set_floor(face.foot);
            if let Some(l) = &mut self.layout { l.debris.burst(&l.meshes, &BurstSpec { size: 0.22 + 0.10 * size, speed: 5.0 + 2.0 * size, life: 6.0, ..BurstSpec::rubble(from, size * 0.8, (70.0 * size) as u32, &l.shards) }); }
        }
    }
    /// Pieces of buildings that came loose this tick, and those that fall.
    fn crumble(&mut self, time: f32) {
        let brick = Vec3::new(0.40, 0.35, 0.29);
        if !self.world.loose.is_empty() {
            let houses = &self.world.plan.houses;
            self.wrecks.breaches.gone(|p| houses.solid(p));
            self.land.borrow_mut().rebuilt(houses);
            self.wrecks.ruins.loosen(houses, &self.world.loose, self.world.body.pos);
            let mut falls = std::collections::BTreeMap::<u32, usize>::new();
            for l in &self.world.loose { *falls.entry(l.house).or_default() += usize::from(!l.blown); }
            // A hole of some size burns for a while.
            let mut holes = std::collections::BTreeMap::<u32, (Vec3, f32)>::new();
            for l in self.world.loose.iter().filter(|l| l.blown) {
                let h = &houses[l.house as usize];
                let hole = holes.entry(l.house).or_default();
                *hole = (hole.0 + crate::ruins::stands(h).transform_point3(rotorwash::ruin::grid(h.kind).seeds[l.piece as usize]), hole.1 + 1.0);
            }
            for (_, (sum, n)) in holes.into_iter().filter(|(_, h)| h.1 >= 4.0) {
                if self.wrecks.fires.len() >= FIRES { self.wrecks.fires.remove(0); }
                self.wrecks.fires.push((sum / n, time));
            }
            // A storey gives way: dust out of every side of it, and along the street.
            for (k, n) in falls.into_iter().filter(|f| f.1 >= 8) {
                let h = houses[k as usize];
                let (half, much) = (h.kind.size().0, (n as f32 / 60.0).min(1.5));
                for i in 0..14 {
                    let (s, c) = (i as f32 / 14.0 * std::f32::consts::TAU).sin_cos();
                    let edge = 1.0 / (c.abs() / half.x).max(s.abs() / half.y);
                    let q = h.outside(glam::Vec2::new(c, s) * edge);
                    let from = Vec3::new(q.x, h.at.y + 1.5 + 5.0 * much * (i % 3) as f32, q.y);
                    let out = (from - h.at).with_y(1.0).normalize();
                    self.sparks.emit(time, &Emitter { position: from, radius: 2.5, direction: out, spread: 0.8, turbulence: 1.4, count: (34.0 + 50.0 * much) as u32, duration: 1.6, speed: [2.0, 8.0 + 6.0 * much], life: [4.0, 9.0], size: [2.2, 7.5], color: [(brick * 1.1).extend(0.5), (brick * 1.3).extend(0.0)], ..Emitter::dust() });
                }
            }
        }
        self.wrecks.fires.retain(|f| time - f.1 < BURNS);
        for (n, &(at, since)) in self.wrecks.fires.iter().enumerate() {
            let (beat, heat) = (self.world.tick + n as u64 * 5, 1.0 - (time - since) / BURNS);
            let off = Quat::from_rotation_y(beat as f32 * 2.4) * Vec3::X * (beat % 4) as f32 * 0.7;
            if beat % 9 == 0 && heat > 0.25 { let r = 0.5 + 1.0 * heat; self.fx.flame(time, at + off - Vec3::Y * 1.0, r, r * 2.2, 0.7); }
            if beat % 14 == 0 { self.fx.exhaust_smoke(time, at + off + Vec3::Y, 0.8 + 1.8 * heat); }
        }
        let (land, fly, houses) = (&self.land, &self.fly, &self.world.plan.houses);
        // On the storeys that still stand, or else on the ground.
        let mut thuds = self.wrecks.ruins.tick(1.0 / TICK_HZ, |p| {
            let bare = land.borrow_mut().under(fly, p.x, p.z);
            houses.roof(p.x, p.z).filter(|r| p.y > r - 1.6).map_or(bare, |r| r.max(bare))
        });
        thuds.sort_by(|a, b| b.fall.total_cmp(&a.fall));
        for t in thuds.iter().take(5) {
            self.sparks.emit(time, &Emitter { position: t.at, radius: 1.2, direction: Vec3::Y, spread: 1.5, count: (8.0 + 30.0 * t.fall) as u32, speed: [0.8, 2.0 + 8.0 * t.fall], life: [1.5, 4.5], size: [0.9, 3.6], color: [(brick * 1.15).extend(0.42), (brick * 1.3).extend(0.0)], ..Emitter::dust() });
        }
        if let (Some(t), Some(l)) = (thuds.first().filter(|t| t.fall > 0.25), &mut self.layout) {
            self.sparks.set_floor(t.at.y);
            l.debris.burst(&l.meshes, &BurstSpec { size: 0.3, speed: 3.0 + 6.0 * t.fall, life: 6.0, ..BurstSpec::rubble(t.at, 1.2, 10, &l.shards) });
        }
    }
    /// Dust and needles along the trees that hit the ground this tick.
    fn landed_trees(&mut self, time: f32) {
        let (down, falling) = std::mem::take(&mut self.wrecks.falling).into_iter().partition::<Vec<_>, _>(|t| t.lands <= time);
        self.wrecks.falling = falling;
        for t in down {
            let green = Vec3::new(0.05, 0.09, 0.03);
            for k in 1..=5 {
                let reach = k as f32 / 5.0;
                let p = t.foot + t.away * t.height * reach * 0.95;
                let at = Vec3::new(p.x, self.land.borrow_mut().rough(&self.fly, p.x, p.z) + 0.5, p.z);
                // The top comes down fastest.
                self.sparks.emit(time, &Emitter { position: at, radius: 1.6, spread: 1.5, count: (30.0 + 70.0 * reach) as u32, speed: [1.0, 2.0 + 7.0 * reach], life: [0.8, 2.4], size: [0.07, 0.05], color: [green.extend(1.0), green.extend(0.0)], drag: 2.0, gravity: 4.0, ..Emitter::dust() });
                let earth = Vec3::new(0.27, 0.23, 0.15);
                self.sparks.emit(time, &Emitter { position: at, radius: 1.8, spread: 1.55, count: (14.0 + 26.0 * reach) as u32, speed: [0.4, 1.0 + 1.6 * reach], life: [0.9, 2.2], size: [0.9, 2.8], color: [earth.extend(0.32), earth.extend(0.0)], drag: 2.2, gravity: 0.1, ..Emitter::dust() });
            }
        }
    }
    /// The man on a pick-up that is hit goes the way of those on foot.
    fn off_the_bed(&mut self, time: f32, k: usize, force: f32) {
        let t = self.world.plan.targets[k].clone();
        if !crate::soldiers::manned(t.kind) { return; }
        let fly = &self.fly;
        let from = t.pos + Vec3::Y * 0.7;
        let much = self.wrecks.bodies.fell(k, &t, from, force, |x, z| fly.ground(x, z));
        self.blood(time, t.pos + Vec3::Y * 1.8, from, much);
    }
    /// The town's people who were hit this tick fall as the soldiers do, those
    /// nearest to it first; past what there is room for the rest just lie down.
    fn citizens(&mut self, time: f32) {
        let Some(c) = self.world.plan.people_mut() else { return };
        let mut fallen = std::mem::take(&mut c.crowd.fallen);
        if fallen.is_empty() { return; }
        fallen.sort_by(|a, b| b.force.total_cmp(&a.force));
        // Many at once: one great stain with the crater in it.
        if fallen.len() >= 3 {
            let (from, floor) = (fallen[0].from, self.world.plan.people().unwrap().crowd.walks[fallen[0].who as usize].at(self.world.clock()).y);
            let (fly, near) = (&self.fly, fallen.iter().filter(|f| f.from.distance(from) < 1.0).count());
            self.wrecks.craters.bleed(from, near, self.world.clock(), &|x, z| fly.ground(x, z).max(floor));
        }
        let clock = self.world.clock();
        for (n, f) in fallen.into_iter().enumerate() {
            let w = self.world.plan.people().unwrap().crowd.walks[f.who as usize];
            let at = w.at(clock);
            if n >= CITIZENS_AT_ONCE { continue; }
            let way = w.way(clock) * if w.walk < 0.0 { -1.0 } else { 1.0 };
            let stood = Affine3A::from_rotation_translation(Quat::from_rotation_y(-way.x.atan2(-way.y)), at);
            let fly = &self.fly;
            let floor = at.y;
            // They lie on the pavement, which the land knows nothing of.
            let Some((place, much)) = self.wrecks.bodies.citizen(stood, crate::city::shirt(f.who as usize), f.from, f.force, |x, z| fly.ground(x, z).max(floor)) else { continue };
            // Whose body lay there comes back as one of those who just lie down.
            let before = self.gone[place].replace(f.who);
            if let Some(moved) = &mut self.people_moved { moved.extend(before); moved.push(f.who); }
            self.blood(time, at + Vec3::Y * 1.1, f.from, much);
        }
    }
    /// A shell of the gun bursts: earth flies, or steel sparks and burns.
    fn shell(&mut self, time: f32, pos: Vec3, hit: bool) {
        for p in self.wrecks.bodies.stir(pos, 3.0) { self.blood(time, p, pos, 0.5); }
        if !hit {
            // High explosive: a flash that lights the ground, earth, and a puff
            // that hangs there to correct the aim by.
            self.blast(pos + Vec3::Y * 0.4, 1.5, 0.35, 16.0);
            self.dirt(time, pos, 1.0);
            self.dig(pos, 0.75);
            self.sparks.emit(time, &Emitter { position: pos + Vec3::Y * 0.2, count: 110, speed: [6.0, 24.0], life: [0.1, 0.4], ..Emitter::sparks() });
            return;
        }
        self.since_hit = 0.0;
        self.wrecks.hit(&self.world.plan.targets, pos);
        self.blast(pos + Vec3::Y * 0.8, 2.0, 0.25, 18.0);
        self.sparks.emit(time, &Emitter { position: pos + Vec3::Y, count: 420, speed: [6.0, 26.0], ..Emitter::sparks() });
        if let Some(l) = &mut self.layout { l.debris.burst(&l.meshes, &BurstSpec::chips(pos + Vec3::Y, 1.2, 14, 0.14, &l.shards)); }
    }
    /// Blood, `much` 0..1, thrown away from a burst at `from`: drops that fall
    /// and a mist that hangs for a moment, both warm to a thermal sight.
    fn blood(&mut self, time: f32, pos: Vec3, from: Vec3, much: f32) {
        if much <= 0.0 { return; }
        let red = Vec3::new(0.11, 0.006, 0.004);
        let away = ((pos - from) * Vec3::new(1.0, 0.4, 1.0)).normalize_or(Vec3::Y);
        let base = Emitter { position: pos, radius: 0.3, direction: (away + Vec3::Y * 0.6).normalize(), warmth: 24_000.0, bounce: -1.0, turbulence: 0.0, ..Emitter::dust() };
        self.sparks.emit(time, &Emitter { count: (260.0 * much) as u32 + 30, spread: 1.0, speed: [2.0, 4.0 + 9.0 * much], life: [0.7, 1.6], size: [0.05, 0.03], color: [red.extend(1.0), red.extend(0.9)], gravity: 9.8, drag: 0.5, stretch: 0.04, ..base });
        self.sparks.emit(time, &Emitter { count: (46.0 * much) as u32 + 4, spread: 1.4, speed: [0.5, 1.5 + 3.5 * much], life: [0.7, 1.9], size: [0.35 + 0.35 * much, 1.0 + 1.5 * much], color: [(red * 1.6).extend(0.5), (red * 1.8).extend(0.0)], gravity: 0.6, drag: 2.6, ..base });
    }
    /// A vehicle goes: its parts, hundreds of shards, and the first of its fires.
    fn blow_up(&mut self, time: f32, k: usize) {
        let t = self.world.plan.targets[k].clone();
        let pos = t.pos + Vec3::Y * 1.2;
        self.since_hit = 0.0;
        if t.kind == TargetKind::Man { return; }
        self.wrecks.blow_up(k, &t);
        let fate = Fate::of(self.opts.seed, k, t.kind);
        self.blast(pos, fate.blast, fate.blast * 0.08, fate.blast * 9.5);
        self.land_debris(t.pos);
        if let Some(l) = &mut self.layout { l.debris.burst(&l.meshes, &BurstSpec { size: 0.34, speed: 15.0, life: 7.0, ..BurstSpec::rubble(pos, 2.2, 420, &l.shards) }); }
        self.sparks.emit(time, &Emitter { position: pos, count: (fate.blast * 33.0) as u32, speed: [8.0, 26.0], life: [2.0, 5.0], ..Emitter::burning() });
        self.say(match t.kind { TargetKind::Car => "THE VIP IS LOST", TargetKind::Guard => "WE LOST ONE OF THE ESCORT CARS", _ => "TARGET DESTROYED" });
    }
    /// Bits come down on the ground round `at`. The camp is level and has its
    /// own floor; along the road the floor follows the slope.
    fn land_debris(&mut self, at: Vec3) {
        const HALF: f32 = 32.0;
        const CELL: f32 = 4.0;
        if self.world.plan.escort.is_none() && self.world.plan.column.is_none() { return; }
        self.sparks.set_floor(at.y);
        let Some(l) = &mut self.layout else { return };
        let mut floor = Occupancy::new(at - Vec3::new(HALF, 12.0, HALF), at + Vec3::new(HALF, 10.0, HALF), 0.5);
        let n = (HALF * 2.0 / CELL) as i32;
        for i in 0..n * n {
            let (x, z) = (at.x - HALF + ((i % n) as f32 + 0.5) * CELL, at.z - HALF + ((i / n) as f32 + 0.5) * CELL);
            // The land's own formula, asked 256 times, costs several ms.
            let y = self.land.borrow_mut().rough(&self.fly, x, z).clamp(at.y - 11.0, at.y + 9.0);
            floor.fill_box(Vec3::new(x, y - 0.75, z), Vec3::new(CELL * 0.5, 0.75, CELL * 0.5), 0.0, true);
        }
        l.debris.set_occupancy(floor);
    }
    /// Hit vehicles smoke, then burn. After the blast that ends one its fuel
    /// goes or its ammunition cooks off, and it burns under a column of smoke,
    /// each in its own way ([`Fate`]).
    fn burn(&mut self) {
        let tick = self.world.tick;
        let time = tick as f32 / TICK_HZ;
        for k in 0..self.world.plan.targets.len() {
            let t = self.world.plan.targets[k].clone();
            if !t.present || t.kind == TargetKind::Man { continue; }
            let fate = Fate::of(self.opts.seed, k, t.kind);
            let beat = tick + k as u64 * 7;
            let at = |n: u64| Quat::from_rotation_y(beat as f32 * 2.4) * Vec3::X * (n % 5) as f32 * 0.35;
            if t.standing() {
                // Dust off the wheels of what drives.
                let fast = t.velocity().length();
                if fast > 4.0 && beat % 9 == 0 { self.sparks.emit(time, &Emitter { position: t.pos + Quat::from_rotation_y(-t.heading) * Vec3::Z * 2.2 + Vec3::Y * 0.35, radius: 0.8, count: 5, duration: 9.0 / TICK_HZ, velocity: t.velocity() * 0.25,
                    speed: [0.3, 1.4], life: [1.6, 3.4], size: [0.7, 3.2], color: [Vec4::new(0.20, 0.175, 0.14, 0.02 * fast), Vec4::new(0.22, 0.20, 0.17, 0.0)], gravity: -0.12, drag: 1.4, turbulence: 0.7, ..Emitter::dust() }); }
                if t.health < fate.smokes && beat % 14 == 0 { self.fx.exhaust_smoke(time, t.pos + at(beat / 14) + Vec3::Y * 2.0, 0.9); }
                if t.health < fate.flames && beat % 16 == 0 { self.fx.flame(time, t.pos + at(beat / 16) + Vec3::Y * 1.2, 0.8, 2.2, 0.6); }
                continue;
            }
            // Shot to a stop: fire under the bonnet that grows, and black smoke;
            // what doesn't go up burns out in a minute.
            if t.burning() {
                let heat = rotorwash::flight::smooth(0.0, 3.0, t.dead) * (1.0 - rotorwash::flight::smooth(35.0, 65.0, t.dead));
                let seat = t.pos + Quat::from_rotation_y(-t.heading) * Vec3::new(0.0, 1.0, -1.6);
                if beat % 8 == 0 && heat > 0.02 { let r = 0.4 + 0.8 * heat; self.fx.flame(time, seat + at(beat / 8) * 0.8, r, r * 2.4, 0.7); }
                if beat % 12 == 0 { self.fx.exhaust_smoke(time, seat + at(beat / 12) + Vec3::Y * 1.2, 0.6 + 1.2 * heat); }
                continue;
            }
            let passes = |s: f32| t.dead >= s && t.dead - 1.0 / TICK_HZ < s;
            if let Some((s, size)) = fate.fuel { if passes(s) { self.blast(t.pos + Vec3::Y * size * 0.2, size, size * 0.07, size * 10.0); } }
            for (n, &(s, size)) in fate.cooks.iter().enumerate() {
                if !passes(s) { continue; }
                let p = t.pos + at(n as u64 + 2) + Vec3::Y * 1.0;
                self.blast(p, size, size * 0.1, size * 10.0);
                self.sparks.emit(time, &Emitter { position: p, count: 260, spread: 0.5, speed: [15.0, 45.0], life: [0.6, 1.8], ..Emitter::burning() });
            }
            let heat = fate.heat(t.dead);
            let seat = t.pos + Quat::from_rotation_y(t.heading) * Vec3::Z * fate.aside;
            if beat % 10 == 0 { let r = fate.fire * heat; self.fx.flame(time, seat + at(beat / 10) * 1.6 * heat + Vec3::Y * 0.4, r, r * 2.5, 0.75); }
            if beat % 30 == 0 && heat > 0.5 { self.sparks.emit(time, &Emitter { position: t.pos + Vec3::Y * 1.5, radius: 1.2, count: 24, duration: 0.25, ..Emitter::embers() }); }
            // A black column that leans with the wind, wider and thinner on
            // its way up, to be seen from across the valley.
            if beat % fate.every == 0 {
                let (g, wide) = (fate.grey * 0.16, fate.wide * (0.6 + 0.4 * heat));
                self.sparks.emit(time, &Emitter { position: seat + Vec3::Y * 1.8, radius: 1.1, count: 2, spread: 0.16, speed: [5.0, 7.5], life: [9.0, 15.0], size: [3.0 * wide, 16.0 * wide],
                    color: [Vec4::new(0.012 + g, 0.011 + g, 0.010 + g, 0.62 - 0.3 * fate.grey), Vec4::new(0.05, 0.05, 0.052, 0.0)], gravity: -0.35, drag: 0.10, turbulence: 0.8, bounce: 0.0, ..Emitter::dust() });
            }
        }
    }
    /// The cars of the town that were set alight or shot: flames for a minute,
    /// and black smoke over the roofs for as long as the sortie lasts.
    fn burn_traffic(&mut self) {
        let tick = self.world.tick;
        let time = tick as f32 / TICK_HZ;
        let Some(t) = &self.world.plan.traffic else { return };
        for (i, car) in t.cars.iter().enumerate() {
            let Some(age) = car.wreck else { continue };
            let beat = tick + i as u64 * 11;
            if beat % 10 != 0 { continue; }
            let seat = t.place(i, 1.0).0 + Vec3::Y * 0.9;
            let heat = rotorwash::flight::smooth(0.0, 4.0, age) * (1.0 - 0.75 * rotorwash::flight::smooth(50.0, 110.0, age));
            let aside = Quat::from_rotation_y(beat as f32 * 2.4) * Vec3::X * 0.7;
            if beat % 20 == 0 { let r = 0.5 + 0.9 * heat; self.fx.flame(time, seat + aside * heat, r, r * 2.4, 0.75); }
            if beat % 30 == 0 {
                let wide = 0.7 + 0.5 * heat;
                self.sparks.emit(time, &Emitter { position: seat + Vec3::Y * 1.4, radius: 1.0, count: 2, spread: 0.16, speed: [5.0, 7.5], life: [9.0, 15.0], size: [3.0 * wide, 16.0 * wide],
                    color: [Vec4::new(0.012, 0.011, 0.010, 0.55), Vec4::new(0.05, 0.05, 0.052, 0.0)], gravity: -0.35, drag: 0.10, turbulence: 0.8, bounce: 0.0, ..Emitter::dust() });
            }
        }
    }
    /// Command says when it comes to the last of them.
    fn few_left(&mut self, target: usize) {
        let w = &self.world;
        if w.plan.escort.is_some() || w.plan.column.is_some() || w.plan.exfil.is_some() || w.plan.targets[target].alive() { return; }
        let hunt = w.plan.city.as_ref().is_some_and(|c| c.hunt);
        let left = w.plan.targets.iter().filter(|t| t.alive() && (!hunt || t.kind == TargetKind::Aa)).count();
        match (left, hunt) {
            (1, true) => self.say("COMMAND: ONE GUN LEFT."),
            (1, false) => self.say("COMMAND: ONE MORE. FIND HIM."),
            (3, false) => self.say("COMMAND: ONLY A FEW LEFT. KEEP LOOKING."),
            _ => {}
        }
    }

    fn say(&mut self, s: &str) { self.message = Some((s.into(), 5.0)); }

    /// The ground a headset needs: the same in every direction, and fine
    /// round the objective, where the nose camera magnifies it. Only where
    /// the aircraft is counts. Neither a turning head nor the camera changes
    /// anything: ground that follows a gaze is seen to move.
    fn headset_terrain(&self, alpha: f32, height: u32) -> Vec<TerrainView> {
        let pixels = height.min(render::procedural_terrain::LOD_HEIGHT_PX) as f32 * 0.5 / HEADSET_TAN;
        [rig::aircraft(&self.world, alpha).translation.into(), self.world.plan.objective + Vec3::Y * CAMP_DETAIL].map(|at| TerrainView::all_round(at, pixels)).into()
    }

    /// terrain_fly's scene seen by `views`, the aircraft posed and one
    /// cockpit display redrawn. `watch` says what each view is.
    fn draw_scene(&mut self, frame: &mut Frame, views: &[(Camera, Vec3)], mut watch: rig::Watch) -> Result<Draw, String> {
        let alpha = frame.alpha;
        self.fly.pos = views[0].0.pos;
        self.fly.prev = self.fly.pos;
        self.fly.turn = (0.0, 0.0);
        self.fly.views = views.iter().map(|v| v.0).collect();
        self.fly.terrain_views = if self.vr { self.headset_terrain(frame.alpha, frame.size[1]) } else { Vec::new() };
        let mut clock = crate::timing::Clock::start();
        self.fly.seconds = Some(self.clock(alpha));
        let mut draw = self.fly.draw(frame)?;
        // A town full of cars that drive: their shadows end where they are a
        // smudge, some 500 m away, so that those of the houses keep.
        draw.light.small_caster_texels = 10.0;
        clock.lap("landscape");
        clock.part("landscape: terrain patches", self.fly.last_updates[0]);
        if let Some(extra) = self.fly.extra.take() {
            let built = extra.downcast::<Result<Layout, String>>().map_err(|_| "scene extra is not a rig")?;
            self.layout = Some((*built)?);
            self.fx_ready = false;
            self.screens_shown = [None; 8];
        }
        if let Some(rx) = &self.relief_building { if let Ok(r) = rx.try_recv() { self.relief = Some(r); self.relief_building = None; } }
        let time = self.world.tick as f32 / TICK_HZ;
        // The crew's heads: players look where they look, the computer at its job.
        let head = |k: usize| rotorwash::turret_direction(self.world.prev_heads[k].lerp(self.world.heads[k], alpha));
        // At the camera, or locked on something, the gunner faces that.
        let busy = self.world.steady() || self.world.sight == Sight::Tads;
        watch.gaze = [head(0), if busy { rotorwash::turret_direction(self.world.gunner_line(alpha).0) } else { head(1) }];
        for v in &self.views { if v.seat == Seat::Pilot { watch.gaze[0] = rig::head_dir(v.yaw, v.pitch); } }
        watch.next = self.next_switch();
        if let Some(r) = frame.renderer_mut().filter(|_| !self.fx_ready) { full_blasts(r); }
        if let (Some(layout), Some(renderer)) = (&mut self.layout, frame.renderer()) {
            if let (Some(people), Some(site)) = (&mut layout.people, &self.town) {
                // Another sortie: everybody goes their way again. Otherwise only who was startled.
                match (&mut self.people_moved, self.world.plan.people()) {
                    (Some(moved), Some(c)) => for i in moved.drain(..) {
                        let mut w = c.crowd.walks[i as usize];
                        // Their body lies there in their place.
                        if self.gone.contains(&Some(i)) { w.middle.y -= 60.0; }
                        people.set_walk(i as usize, &w);
                    },
                    (Some(_), None) => {}
                    (None, city) => {
                        let idle;
                        let crowd = match city { Some(c) => &c.crowd, None => { idle = rotorwash::city::Crowd::new(site, people.len() - crate::city::EXTRA); &idle } };
                        for (i, w) in crowd.walks.iter().enumerate() { people.set_walk(i, w); }
                        self.people_moved = Some(Vec::new());
                        self.team = Default::default();
                    }
                }
                // The last of them ride along with the escort.
                let now = self.world.clock();
                let stage = self.world.plan.escort.as_ref().map_or(Default::default(), |e| e.riders());
                if self.riders.0 != stage || now < self.riders.1 { self.riders = (stage, now); }
                let first = people.len() - crate::city::EXTRA;
                for n in 0..rotorwash::escort::RIDERS { people.set_walk(first + n, &rider(&self.world, self.riders, n)); }
                // And the VIP with our team, who come and go with the march.
                let team = first + rotorwash::escort::RIDERS;
                for n in 0..rotorwash::exfil::PEOPLE {
                    let e = self.world.plan.exfil.as_ref();
                    let walk = e.filter(|e| n > 0 || e.step != rotorwash::exfil::Step::Aboard).map(|e| e.people[n].walk);
                    if self.team[n] != Some(walk) { people.set_walk(team + n, &walk.unwrap_or_else(|| hidden(&self.world))); self.team[n] = Some(walk); }
                }
                people.mood(self.cheer, 0.0);
                people.flush(frame.gpu, renderer, self.world.clock() - (1.0 - alpha) / TICK_HZ)?;
                // Their detailed bodies now: loaded on demand they all came in one frame, as
                // soon as the first stood 170 pixels tall in the sight, and looked different.
                if !self.fx_ready || !self.bodies { self.bodies = renderer.preload_crowd_detail(frame.gpu, 170).is_ok(); }
                clock.lap("people");
            }
            let instances = layout.pose(&self.world, alpha, &watch, &self.wake, &self.wrecks, time);
            renderer.update_instances(frame.gpu, layout.first(), &instances)?;
            layout.bend(frame.gpu, renderer, &self.world, &self.wrecks, alpha)?;
            clock.lap("aircraft and vehicles");
            renderer.set_camera_up_axes(&views.iter().map(|v| v.1).collect::<Vec<_>>());
            if !self.fx_ready {
                self.fx.set_explosion_budget(renderer.explosion_budget());
                self.fx.set_baked_smoke(renderer.supports_baked_explosion_smoke(frame.gpu));
                layout.debris.invalidate_renderer();
                if !self.fly.warmed { renderer.prepare_gpu_particles(frame.gpu, self.sparks.capacity()); renderer.prepare_explosions(frame.gpu)?; }
                self.fx.renderer_replaced();
                self.fx_ready = true;
            }
            self.fx.flush(frame.gpu, renderer, time)?;
            self.sparks.flush(frame.gpu, renderer, time)?;
            layout.debris.flush(frame.gpu, renderer)?;
            renderer.set_local_lights(&rig::strobe_lights(&self.world))?;
            clock.lap("effects");
            // One display a frame: the next of the seven that has changed.
            if self.screen.is_none() { self.screen = Some(render::screen::Screen::new(frame.gpu)?); }
            for n in 0..self.screens_shown.len() {
                // The card of a switch first: it is up in this very frame.
                let k = if n == 0 { if watch.tip.is_none() { continue; } 7 } else {
                    self.screen_turn += 1;
                    // The one a hand points at every other turn, for it answers the hand.
                    match self.views[0].glass.or(self.views.get(1).and_then(|v| v.glass)) { Some((side, _)) if n == 1 && self.screen_turn % 2 == 0 => self.views.iter().find(|v| v.glass.is_some()).map_or(0, |v| v.seat.index()) * 2 + side, _ => self.screen_turn % 7 }
                };
                let mut list = HudDrawList::new([render::screen::SIZE; 2]);
                let (layer, back) = match k {
                    4 => { displays::aux(&mut list, &self.world, &self.wake); (layout.aux, [0.004, 0.004, 0.004, 1.0]) }
                    5 => { displays::tedac(&mut list, &self.world); (layout.tedac, [0.0, 0.012, 0.004, 1.0]) }
                    6 => { displays::paper(&mut list, &self.world, &self.wake); (layout.paper, displays::PAPER) }
                    7 => { if let Some((_, i, more)) = watch.tip { displays::tip(&mut list, &self.world, i, more); } (layout.tip, [0.0, 0.0, 0.0, 1.0]) }
                    _ => {
                        let (seat, side) = (Seat::from_index(k / 2), k % 2);
                        let hot = self.views.iter().find(|v| v.seat == seat && v.glass.is_some_and(|g| g.0 == side)).and_then(|v| v.area);
                        displays::draw(&mut list, &self.world, seat, side, self.relief.as_ref(), hot);
                        (layout.screens[seat.index()][side], [0.0, 0.012, 0.006, 1.0])
                    }
                };
                let print = list.fingerprint();
                if self.screens_shown[k] == Some(print) { continue; }
                self.screens_shown[k] = Some(print);
                if let Some(screen) = &mut self.screen {
                    screen.draw(frame.gpu, renderer, layer, back, &list)?;
                    let cost = screen.cost();
                    if clock.on() && cost.hud.prepare_ms + cost.record_ms + cost.submit_ms > 5.0 { eprintln!("slow display {k}: {cost:.2?}"); }
                }
                break;
            }
            clock.lap("cockpit display");
        }
        Ok(draw)
    }

    fn hud(&self, list: &mut HudDrawList, rect: (u32, u32, u32, u32), v: &View, cam: &Camera, up: Vec3, alpha: f32, layer: Layer) {
        let (x0, y0, w, h) = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
        let clip = if let Layer::Marks(_, _, all) = layer { all } else { [x0, y0, w, h] };
        let k = h / 720.0;
        let mut id = (rect.0 as u64) << 32 | (rect.1 as u64) << 16;
        let mut text = |list: &mut HudDrawList, s: String, at: [f32; 2], size: f32, colour: [u8; 4], align: TextAlign| {
            id += 1;
            let wide = 900.0 * k;
            let x = match align { TextAlign::Left => at[0], TextAlign::Center => at[0] - wide * 0.5, TextAlign::Right => at[0] - wide };
            list.text.push(TextRun { id, text: s, position: [x, at[1]], bounds: clip, font_size: size * k, color: colour, font: FontFace::Body, align, width: wide });
            list.outline(id, 2.0 * k, [0, 0, 0, 200]);
        };
        let green = [90u8, 255, 120, 235];
        let centre = [x0 + w * 0.5, y0 + h * 0.5];
        // Project a world point into this view.
        let fwd = (cam.target - cam.pos).normalize();
        let right = fwd.cross(up).normalize();
        let cam_up = right.cross(fwd);
        let f = h * 0.5 / (cam.fov_y * 0.5).tan();
        let across = f * if let Layer::Marks(_, wide, _) = layer { wide } else { 1.0 };
        let project = |p: Vec3| -> Option<[f32; 2]> {
            let d = p - cam.pos;
            let z = d.dot(fwd);
            (z > 0.5).then(|| [centre[0] + d.dot(right) / z * across, centre[1] - d.dot(cam_up) / z * f])
        };
        let world = &self.world;
        let tads = v.seat == Seat::Gunner && world.sight == Sight::Tads && !v.outside;
        if tads { self.tads_hud(list, rect, cam.fov_y, alpha, &project, layer); }
        if !v.outside && !tads {
            list.circle(centre, 2.0 * k, [1.0, 1.0, 1.0, 0.8], clip);
            if let Some(i) = v.hover {
                let sw = &world.cockpit.switches[i];
                let state = displays::state(world, v.seat, i);
                text(list, format!("{}  {}", sw.name, state), [centre[0], centre[1] + 18.0 * k], 22.0, [255, 255, 255, 255], TextAlign::Center);
                for (n, line) in displays::wrap(&sw.help, 70).into_iter().enumerate() { text(list, line, [centre[0], centre[1] + (44.0 + 20.0 * n as f32) * k], 16.0, [210, 220, 210, 230], TextAlign::Center); }
            }
        }
        if world.systems.avionics_up() && !v.outside && layer != Layer::Flat {
            let side = fwd.cross(up).normalize_or(Vec3::X);
            let above = side.cross(fwd);
            friend_marks(list, world, &project, cam.pos, alpha, k, clip);
            if !tads { enemy_marks(list, world, &project, cam.pos, alpha, k, clip); }
            pointed_mark(list, world, &project, k, clip);
            threat_mark(list, world, &project, |p| { let d = p - cam.pos; Vec3::new(d.dot(side), d.dot(above), d.dot(fwd)) }, centre, [(w * 0.34).min(h * 0.46), h * 0.36], alpha, k, clip);
            goal_mark(list, world, &project, cam.pos, k, (self.vr && tads).then_some(centre), clip);
        }
        if matches!(layer, Layer::Marks(..)) { return; }
        // Helmet symbology once the avionics are up.
        if world.systems.avionics_up() && !v.outside && !tads {
            // As in the real helmet: one colour, heading over the top, power
            // and speed left, height right, and lines that follow the world.
            let b = &world.body;
            let line = [0.35, 1.0, 0.47, 0.92];
            let (cx, cy) = (centre[0], centre[1]);
            let wide = (h * 0.40).min(w * 0.40);
            // Heading tape: 10 degree ticks, a caret where the head looks.
            let heading = b.heading().to_degrees();
            let ty = y0 + 62.0 * k;
            let px = wide / 60.0;
            for tick in ((heading - 60.0) / 10.0).ceil() as i32..=((heading + 60.0) / 10.0).floor() as i32 {
                let deg = tick * 10;
                let x = cx + (deg as f32 - heading) * px;
                let long = deg.rem_euclid(30) == 0;
                list.line([x, ty], [x, ty - if long { 12.0 } else { 7.0 } * k], 2.0 * k, line, clip);
                if long && (x - cx).abs() > 40.0 * k {
                    let name = match deg.rem_euclid(360) { 0 => "N".to_string(), 90 => "E".into(), 180 => "S".into(), 270 => "W".into(), d => format!("{:02}", d / 10) };
                    text(list, name, [x, ty - 34.0 * k], 17.0, green, TextAlign::Center);
                }
            }
            list.line([cx - wide, ty], [cx + wide, ty], 2.0 * k, line, clip);
            text(list, format!("{:03.0}", heading.rem_euclid(360.0)), [cx, ty - 42.0 * k], 26.0, green, TextAlign::Center);
            let bearing = |d: Vec3| d.x.atan2(-d.z).to_degrees();
            let apart = |deg: f32| (deg - heading + 180.0).rem_euclid(360.0) - 180.0;
            let mark = |list: &mut HudDrawList, deg: f32, colour: [f32; 4]| {
                let x = cx + apart(deg).clamp(-60.0, 60.0) * px;
                list.triangle([[x, ty + 2.0 * k], [x - 7.0 * k, ty + 14.0 * k], [x + 7.0 * k, ty + 14.0 * k]], colour, clip);
            };
            mark(list, bearing(fwd), line);
            // Torque, rotor speed and airspeed on the left.
            let left = cx - wide;
            let tq = world.systems.engines.iter().map(|e| e.torque).sum::<f32>() * 50.0;
            let nr = world.systems.nr * 100.0;
            text(list, format!("{tq:.0}%"), [left, y0 + h * 0.24], 24.0, if tq > 110.0 { [255, 70, 50, 255] } else { green }, TextAlign::Center);
            if !(95.0..=105.0).contains(&nr) { text(list, format!("NR {nr:.0}"), [left, y0 + h * 0.24 + 28.0 * k], 20.0, [255, 190, 60, 255], TextAlign::Center); }
            text(list, format!("{:.0}", b.vel.length() * 1.944), [left, cy - 16.0 * k], 30.0, green, TextAlign::Center);
            // Height above the ground and the climb rate's tape on the right.
            let right_x = cx + wide;
            let agl = (b.pos.y - self.fly.ground(b.pos.x, b.pos.z) + world.frame.wheels[0].y).max(0.0) * 3.281;
            text(list, format!("{agl:.0}"), [right_x, cy - 16.0 * k], 30.0, green, TextAlign::Center);
            let (vx, half) = (right_x + 46.0 * k, 90.0 * k);
            for t in -2..=2 { let y = cy + t as f32 * half * 0.5; list.line([vx, y], [vx + if t == 0 { 14.0 } else { 9.0 } * k, y], 2.0 * k, line, clip); }
            let climb = (b.vel.y * 196.85 / 1000.0).clamp(-1.0, 1.0);
            let y = cy - climb * half;
            list.triangle([[vx - 2.0 * k, y], [vx - 13.0 * k, y - 7.0 * k], [vx - 13.0 * k, y + 7.0 * k]], line, clip);
            // The horizon ahead, level with the world, broken in the middle.
            let ahead = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::NEG_Z);
            let across = ahead.cross(Vec3::Y);
            for (from, to) in [(-0.34f32, -0.09f32), (0.09, 0.34)] {
                if let (Some(p), Some(q)) = (project(cam.pos + (ahead + across * from) * 1.0e4), project(cam.pos + (ahead + across * to) * 1.0e4)) { list.line(p, q, 2.0 * k, line, clip); }
            }
            // The line of sight, and the velocity vector: a ring with wings.
            for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                list.line([cx + dx * 9.0 * k, cy + dy * 9.0 * k], [cx + dx * 24.0 * k, cy + dy * 24.0 * k], 2.0 * k, line, clip);
            }
            if b.vel.length() > 3.0 { if let Some(p) = project(cam.pos + b.vel.normalize() * 1000.0) {
                list.ring(p, 8.0 * k, 2.0 * k, line, clip);
                for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, -1.0)] { list.line([p[0] + dx * 8.0 * k, p[1] + dy * 8.0 * k], [p[0] + dx * 19.0 * k, p[1] + dy * 19.0 * k], 2.0 * k, line, clip); }
            } }
            // Where to go, on the tape.
            if let Some(wp) = world.plan.waypoints.last() {
                let cue = way_colour(world);
                mark(list, bearing(wp.pos - b.pos), cue);
            }
            if v.seat == Seat::Pilot || world.systems.master_arm && world.systems.gun { regard_mark(list, world, [cx, y0 + h - 60.0 * k], 95.0 * k, k, clip); }
            pull_up(list, world, [cx, cy - 120.0 * k], 34.0 * k, clip);
            car_bar(list, world, [cx, cy - 175.0 * k], k, clip);
            gun_mark(list, world, &project, alpha, k, clip);
            if world.flying == Some(v.seat) && v.seat == Seat::Pilot { hellfire_mark(list, world, &project, Some([left, y0 + h * 0.76]), k, clip); }
            if v.seat == Seat::Gunner && world.systems.master_arm && world.systems.gun {
                text(list, format!("GUN {}", world.rounds_left), [right_x, y0 + h * 0.76], 18.0, [255, 230, 80, 240], TextAlign::Center);
            }
        }
        // Coaching: the next checklist step, the seat and the controls.
        let role = match v.seat { Seat::Pilot => "PILOT (REAR)", Seat::Gunner => "GUNNER (FRONT)" };
        if !tads { text(list, role.into(), [x0 + 14.0 * k, y0 + 10.0 * k], 16.0, [230, 230, 230, 220], TextAlign::Left); }
        if self.settings.rings && !tads {
            if let Some(step) = world.progress.current_step() {
                text(list, format!("NEXT: {}", world.plan.checklist[step].text), [x0 + 14.0 * k, y0 + 34.0 * k], 18.0, [255, 200, 90, 240], TextAlign::Left);
            }
        }
        self.banner(list, [centre[0], y0 + h * if self.verdict().is_some() { 0.27 } else { 0.262 }], k * 1.1, clip);
        if let Some(e) = &self.error { text(list, e.clone(), [x0 + 14.0 * k, y0 + 60.0 * k], 14.0, [255, 120, 100, 255], TextAlign::Left); }
    }
}

impl Drop for Rotorwash {
    fn drop(&mut self) { Settings::saved(); }
}

impl Game for Rotorwash {
    fn local_players(&self) -> usize { self.views.len() }
    fn quit(&self) -> bool { self.leaving }
    fn key_layout(&self) -> Option<&'static [(KeyCode, u32)]> { Some(KEYS) }
    fn devices(&mut self, devices: &[(app::Device, Controls)]) {
        let keyboard = devices.iter().any(|d| matches!(d.0, app::Device::Keyboard));
        for (i, v) in self.views.iter_mut().enumerate() { v.keyboard = keyboard && i == 0; }
    }
    fn quality_policy(&self) -> app::QualityPolicy { app::QualityPolicy { resolution_only: true, ..Default::default() } }

    fn tick(&mut self, controls: &[Controls]) {
        // Anyone opens the menu; whoever holds a stick works it.
        let mut hands = controls.first().copied().unwrap_or_default();
        for c in controls.iter().skip(1) {
            hands.held.0 |= c.held.0;
            hands.pressed.0 |= c.pressed.0;
            if hands.mv == [0.0; 2] { hands.mv = c.mv; }
        }
        // No pointer here: a click picks the row the keys are on.
        if hands.pressed.has(Buttons::RIGHT_TRIGGER) && self.menu.is_open() { hands.pressed.0 |= Buttons::SOUTH; }
        if self.menu_step(&hands, None) { return; }
        let mut inputs = [None; 2];
        for p in 0..self.views.len() {
            let c = controls.get(p).copied().unwrap_or_default();
            // Alone: swap between the seats.
            if c.pressed.has(Buttons::SELECT) && self.views.len() == 1 {
                self.swap_seat(0);
            }
            let (seat, input) = self.seat_input(p, &c);
            inputs[seat.index()] = Some(input);
        }
        self.step(inputs);
    }

    fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        // Behind the menu nothing moves, so nothing lies between two ticks.
        if self.menu.is_open() { frame.alpha = 1.0; }
        let alpha = frame.alpha;
        let views: Vec<(Camera, Vec3)> = self.views.iter().map(|v| self.camera(v, alpha)).collect();
        let mut draw = self.draw_scene(frame, &views, self.watch())?;
        let rects = render::split_rects_with(views.len(), frame.size[0], frame.size[1], self.split());
        let mut hud = HudDrawList::new(frame.size);
        for (i, v) in self.views.iter().enumerate() {
            self.hud(&mut hud, rects[i], v, &views[i].0, views[i].1, alpha, Layer::All);
        }
        if self.black() {
            hud = HudDrawList::new(frame.size);
            let [w, h] = frame.size.map(|v| v as f32);
            for t in [[[0.0, 0.0], [w, 0.0], [w, h]], [[0.0, 0.0], [w, h], [0.0, h]]] { hud.triangle(t, [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, w, h]); }
        }
        self.draw_menu(&mut hud);
        draw.cameras = views.iter().map(|v| v.0).collect();
        // Night vision and thermal pictures, per view.
        draw.light.view_looks = self.views.iter().map(|v| look(self.vision_of(v))).collect();
        draw.hud = hud;
        Ok(draw)
    }

    fn title(&self) -> Option<String> { Some(format!("Chopper Duo - {}", self.world.plan.name)) }
    fn state(&self) -> Option<String> {
        let mut s = self.world.state_json();
        s["aim"] = self.crew[1].aim().into();
        s["barred"] = self.crew[1].barred().is_some().into();
        s["agl"] = (self.world.body.pos.y - self.fly.ground(self.world.body.pos.x, self.world.body.pos.z)).into();
        s["known"] = self.world.plan.targets.iter().enumerate().filter(|(k, t)| t.alive() && self.world.knows(*k)).map(|(k, t)| serde_json::json!([k, t.kind, t.pos.distance(self.world.body.pos).round()])).collect::<Vec<_>>().into();
        s["gunner_has_targets"] = rotorwash::crew::in_the_gunners_arc(&self.world, &Land::new(&self.fly, &self.land, self.world.body.pos)).into();
        s["gunner_sees"] = serde_json::json!(rotorwash::crew::seat_report(&self.world, &Land::new(&self.fly, &self.land, self.world.body.pos)));
        s["prey"] = serde_json::json!(self.crew[0].prey().map(|p| p.0));
        s["verdict"] = serde_json::json!(self.verdict());
        s["message"] = serde_json::json!(self.caption());
        s["views"] = serde_json::json!(self.views.iter().map(|v| serde_json::json!({"seat": v.seat, "yaw": v.yaw, "pitch": v.pitch,
            "hover": v.hover.map(|i| self.world.cockpit.switches[i].id.clone()), "outside": v.outside})).collect::<Vec<_>>());
        Some(s.to_string())
    }

    fn command(&mut self, cmd: &str) -> Result<String, String> {
        let parts: Vec<&str> = cmd.split_whitespace().collect();
        let seat_of = |s: &str| match s { "pilot" => Ok(Seat::Pilot), "gunner" => Ok(Seat::Gunner), _ => Err(format!("seat {s}: pilot or gunner")) };
        match parts.as_slice() {
            ["help"] => Ok("press SEAT SWITCH | back SEAT SWITCH | fly POWER_STICK CYCLIC_X CYCLIC_Y PEDALS SECONDS | look VIEW YAW_DEG PITCH_DEG | tads AZ_DEG EL_DEG | tads target | beside BACK UP | village BACK UP | lock | fire on/off | destroy TARGET | crash SECONDS | graze SHARE | slew X Y | outside VIEW | seat VIEW SEAT | menu [down|pick|back] | restart | hot | autocrew".into()),
            ["press" | "back", seat, id] => {
                let seat = seat_of(seat)?;
                let i = self.world.cockpit.find(seat, id).ok_or(format!("no switch {id} in the {seat:?} seat"))?;
                let mut input = [SeatInput::default(); 2];
                if parts[0] == "press" { input[seat.index()].press = Some(i); } else { input[seat.index()].back = Some(i); }
                self.world.tick(input, &Land::new(&self.fly, &self.land, self.world.body.pos));
                self.events();
                Ok(format!("{:?}", self.world.events))
            }
            ["look", view, yaw, pitch] => {
                let v = self.views.get_mut(view.parse::<usize>().map_err(|_| "view")?).ok_or("no such view")?;
                v.yaw = yaw.parse::<f32>().map_err(|_| "yaw")?.to_radians();
                v.pitch = pitch.parse::<f32>().map_err(|_| "pitch")?.to_radians();
                v.prev = (v.yaw, v.pitch);
                Ok("ok".into())
            }
            ["outside", view] => { let v = self.views.get_mut(view.parse::<usize>().map_err(|_| "view")?).ok_or("no such view")?; v.outside = !v.outside; Ok("ok".into()) }
            ["seat", view, seat] => { let seat = seat_of(seat)?; self.views.get_mut(view.parse::<usize>().map_err(|_| "view")?).ok_or("no such view")?.seat = seat; Ok("ok".into()) }
            ["fly", collective, x, y, pedals, seconds] => {
                // Hold the controls of whoever flies (the pilot if nobody does).
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("fly: {s} is not a number"));
                let mut input = [SeatInput::default(); 2];
                let seat = self.world.flying.unwrap_or(Seat::Pilot);
                if self.world.flying.is_none() { self.world.flying = Some(seat); }
                let i = &mut input[seat.index()];
                i.collective = f(collective)?; i.cyclic = Vec2::new(f(x)?, f(y)?); i.pedals = f(pedals)?;
                for (k, v) in self.views.iter().enumerate() { if v.seat != seat { input[v.seat.index()].look = rig::head_dir(v.yaw, v.pitch); } let _ = k; }
                for _ in 0..(f(seconds)? * TICK_HZ) as usize { self.world.tick(input, &Land::new(&self.fly, &self.land, self.world.body.pos)); if self.world.tick % 2 == 0 { self.fly.ticks += 1; } self.events(); }
                Ok(self.world.state_json().to_string())
            }
            ["tads", "target"] => {
                // Point the sight at the nearest live vehicle.
                let w = &self.world;
                let from = w.body.point(TADS);
                let t = w.plan.targets.iter().filter(|t| t.alive()).min_by(|a, b| (a.pos - from).length().total_cmp(&(b.pos - from).length())).ok_or("no targets left")?;
                self.world.tads = rotorwash::angles(w.body.rot.inverse() * (t.pos + Vec3::Y - from));
                self.world.prev_tads = self.world.tads;
                Ok(format!("{:?}", self.world.tads))
            }
            // Hang BACK metres behind the car they escort or test, or the first of the column, and UP above it,
            // the sight on it; before it and facing it when BACK is negative. Or by target K.
            ["beside", back, up, which @ ..] => {
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("beside: {s} is not a number"));
                let car = match which {
                    [k] => k.parse::<usize>().ok().and_then(|k| self.world.plan.targets.get(k)).ok_or("no such target")?,
                    _ => { let w = &self.world.plan; let k = w.escort.as_ref().map(|e| e.car).or(w.lesson.as_ref().map(|l| l.car)).or_else(|| Some(w.column.as_ref()?.head(&w.targets)?.0)).ok_or("nobody on the road")?; &w.targets[k] }
                };
                let (at, ahead) = (car.pos, Quat::from_rotation_y(-car.heading) * Vec3::NEG_Z);
                let to = at - ahead * f(back)?;
                self.world.body = rotorwash::flight::Body::parked(Vec3::new(to.x, at.y.max(self.fly.ground(to.x, to.z)) + f(up)?, to.z), -car.heading + if f(back)? < 0.0 { std::f32::consts::PI } else { 0.0 });
                in_the_air(&mut self.world);
                self.world.tads = rotorwash::angles(self.world.body.rot.inverse() * (at + Vec3::Y - self.world.body.point(TADS)));
                self.world.prev_tads = self.world.tads;
                self.world.sight = Sight::Tads;
                self.autocrew = false;
                Ok(format!("the car is at {at:.0}"))
            }
            // Over X (right) and Z (back) of the town's middle, UP above the street, looking DEG round and DOWN.
            ["city", x, z, up, deg, down] => {
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("city: {s} is not a number"));
                let site = self.town.ok_or("no town in this land")?;
                let at = site.place(Vec2::new(f(x)?, f(z)?));
                self.world.body = rotorwash::flight::Body::parked(at.with_y((at.y + f(up)?).max(self.fly.ground(at.x, at.z) + 12.0)), -site.heading - f(deg)?.to_radians());
                in_the_air(&mut self.world);
                self.world.tads = Vec2::new(0.0, -f(down)?.to_radians());
                self.world.prev_tads = self.world.tads;
                self.world.sight = Sight::Tads;
                self.autocrew = false;
                Ok("over the town".into())
            }
            // Look at the road's first bridge from FAR metres off, UP above it and DEG round it (0 along the road).
            ["bridge", far, up, deg] => {
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("bridge: {s} is not a number"));
                let deck = self.world.plan.decks.first().ok_or("the road has no bridge in this land")?;
                let (a, b) = (deck[0], deck[deck.len() - 1]);
                let (mid, long) = ((a + b) * 0.5, a.distance(b));
                let off = Quat::from_rotation_y(f(deg)?.to_radians()) * (a - b).with_y(0.0).normalize_or(Vec3::Z) * f(far)?;
                let from = mid + off + Vec3::Y * f(up)?;
                self.world.body = rotorwash::flight::Body::parked(from, -(mid - from).x.atan2(-(mid - from).z));
                in_the_air(&mut self.world);
                self.world.tads = rotorwash::angles(self.world.body.rot.inverse() * (mid - self.world.body.point(TADS)));
                self.world.prev_tads = self.world.tads;
                self.world.sight = Sight::Tads;
                self.autocrew = false;
                Ok(format!("a deck of {long:.0} m"))
            }
            // Hang BACK metres before the village and UP above the road, the sight on it.
            ["village", back, up] => {
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("village: {s} is not a number"));
                let share = self.village;
                let road = self.road.clone();
                // Past the middle (BACK below 0) it looks on, down the street.
                let start = road.length() * share - f(back)?;
                let (at, from) = (road.at(start + f(back)?.max(70.0)).0, road.at(start).0);
                let way = at - from;
                self.world.body = rotorwash::flight::Body::parked(from + Vec3::Y * f(up)?, -way.x.atan2(-way.z));
                in_the_air(&mut self.world);
                self.world.tads = rotorwash::angles(self.world.body.rot.inverse() * (at - self.world.body.point(TADS)));
                self.world.prev_tads = self.world.tads;
                self.world.sight = Sight::Tads;
                self.autocrew = false;
                // The land bent by the plots must still carry the road.
                let off = (0..=110).map(|k| { let p = road.at(road.length() * share + (k as f32 - 40.0) * 5.0).0; (self.fly.ground(p.x, p.z) - p.y).abs() }).fold(0.0, f32::max);
                // And each house stands on level ground: how far the worst is off.
                let sunk = self.world.plan.houses.iter().map(|h| {
                    let (half, turn) = (h.kind.size().0, Quat::from_rotation_y(-h.heading));
                    [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|(a, b)| { let p = h.at + turn * Vec3::new(a * half.x, 0.0, b * half.y); (self.fly.ground(p.x, p.z) - p.y).abs() }).fold(0.0, f32::max)
                }).collect::<Vec<_>>();
                Ok(format!("{} blocks, {} bridges, {} houses round {at:.0}, {share:.2} along, the road at most {off:.2} m off its ground, {} houses over 0.3 m off theirs, the worst {:.1}", self.world.plan.houses.iter().filter(|h| h.kind.tall()).count(), self.world.plan.bridges.len(), sunk.len(), sunk.iter().filter(|d| **d > 0.3).count(), sunk.iter().copied().fold(0.0, f32::max)))
            }
            // Hold inputs of the gunner for a while: fire, lock, slew (degrees a second).
            ["lock"] => { let mut i = [SeatInput::default(); 2]; i[1].lock = true; self.world.tick(i, &Land::new(&self.fly, &self.land, self.world.body.pos)); Ok(format!("{:?}", self.world.locked())) }
            // Blow up target K, or the `car`, for looking at it.
            ["destroy", k] => {
                let car = self.world.plan.escort.as_ref().map(|e| e.car);
                let k = if *k == "car" { car.ok_or("no car here")? } else { k.parse::<usize>().map_err(|_| "target")? };
                self.world.plan.targets.get_mut(k).ok_or("no such target")?.health = 0.0;
                self.world.events = vec![Event::Destroyed { target: k }];
                self.events();
                Ok("ok".into())
            }
            // Hold the disc beside the nearest tree, at SHARE of its height.
            ["graze", share] => {
                let share = share.parse::<f32>().map_err(|_| "share")?;
                let p = self.world.body.pos;
                let trees = rotorwash::flight::Ground::trees(&Land::new(&self.fly, &self.land, p), p.x, p.z, 500.0);
                let near = |t: &rotorwash::trees::Tree| t.foot.distance_squared(p);
                let t = *trees.iter().min_by(|a, b| near(a).total_cmp(&near(b))).ok_or("no tree within 500 m")?;
                let b = &mut self.world.body;
                b.pos = t.foot + Vec3::Y * (t.height * share - self.world.frame.hub.y) - b.forward() * 6.0;
                b.vel = Vec3::ZERO;
                self.world.prev = self.world.body;
                self.world.on_ground = false;
                Ok(format!("{} trees, this one {:.1} m high, crown {:.1} m", trees.len(), t.height, t.crown))
            }
            // Fly it into the ground, to look at the end SECONDS later.
            ["crash", seconds] => {
                let after = seconds.parse::<f32>().map_err(|_| "seconds")?;
                let b = &mut self.world.body;
                b.pos.y = self.fly.ground(b.pos.x, b.pos.z) + 12.0;
                b.vel = b.forward() * 35.0 - Vec3::Y * 20.0;
                self.world.on_ground = false;
                for _ in 0..(3.0 * TICK_HZ) as usize {
                    if self.ended >= after { break; }
                    self.world.tick(Default::default(), &Land::new(&self.fly, &self.land, self.world.body.pos));
                    if self.world.tick % 2 == 0 { self.fly.ticks += 1; }
                    self.events();
                }
                self.lingers = true;
                Ok(format!("{:.2} s after hitting at {:?} m/s", self.ended, self.world.fatal))
            }
            ["pilot", "weapon"] => { self.world.weapon = Weapon::Hydra; Ok("rockets".into()) }
            // The nose this many degrees below level.
            ["pilot", "nose", down] => {
                let down = down.parse::<f32>().map_err(|_| "pilot nose DEGREES")?;
                self.world.body.rot *= Quat::from_rotation_x(-down.to_radians());
                Ok("ok".into())
            }
            ["pilot", "fire", on] => { self.pilot_fire = *on == "on"; Ok("ok".into()) }
            // Every tree within R metres of a place X right and AHEAD metres on falls away from there.
            ["fell", x, ahead, r] => {
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("fell: {s} is not a number"));
                let b = &self.world.body;
                let nose = b.point(Vec3::NEG_Z) - b.pos;
                let (on, across) = (Vec2::new(nose.x, nose.z).normalize_or(Vec2::NEG_Y), Vec2::new(-nose.z, nose.x).normalize_or(Vec2::X));
                let p = Vec2::new(b.pos.x, b.pos.z) + on * f(ahead)? + across * f(x)?;
                let trees = rotorwash::flight::Ground::trees(&Land::new(&self.fly, &self.land, b.pos), p.x, p.y, f(r)?);
                let said = format!("{} trees", trees.len());
                self.world.events = trees.into_iter().map(|t| Event::Timber { foot: t.foot, away: Vec3::new(t.foot.x - p.x, 0.0, t.foot.z - p.y).normalize_or(Vec3::X), height: t.height }).collect();
                self.events();
                Ok(said)
            }
            // `strike gun|rocket|missile RIGHT UP`: hits where the camera looks, so many degrees beside it.
            ["strike", what, x, y] => {
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("strike: {s} is not a number"));
                let weapon = match *what { "gun" => None, "rocket" => Some(Weapon::Hydra), "missile" => Some(Weapon::Hellfire), w => return Err(format!("strike: {w}?")) };
                let off = Vec2::new(f(x)?, f(y)?) * std::f32::consts::PI / 180.0;
                self.world.events.clear();
                let at = self.world.strike(weapon, off, &Land::new(&self.fly, &self.land, self.world.body.pos)).ok_or("nothing there")?;
                self.events();
                Ok(format!("{at:.1}"))
            }
            ["missile"] => { self.world.seekers.now(); Ok("ok".into()) }
            ["fire", on] => { self.script.fire = *on == "on"; Ok("ok".into()) }
            ["slew", x, y] => {
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("slew: {s} is not a number"));
                self.script.slew = Vec2::new(f(x)?, f(y)?);
                Ok("ok".into())
            }
            ["zoom", z] => { (self.world.tads_zoom, self.world.zoom) = { let z = z.parse::<f32>().map_err(|_| "zoom 0..3")?; (z, z) }; Ok("ok".into()) }
            ["tads", az, el] => {
                let f = |s: &str| s.parse::<f32>().map(f32::to_radians).map_err(|_| format!("tads: {s} is not a number"));
                self.world.tads = Vec2::new(f(az)?, f(el)?);
                self.world.prev_tads = self.world.tads;
                Ok("ok".into())
            }
            // `menu`: open or close it; `menu down|pick|back`: work it.
            ["menu", rest @ ..] => {
                let mut c = Controls::default();
                match rest { [] => c.pressed.0 = Buttons::START, ["down"] => c.held.0 = Buttons::DOWN, ["pick"] => c.pressed.0 = Buttons::SOUTH, ["back"] => c.pressed.0 = Buttons::EAST, _ => return Err("menu [down|pick|back]".into()) }
                self.menu_step(&Controls::default(), None);
                self.menu_step(&c, None);
                Ok("ok".into())
            }
            ["restart"] => { self.start_sortie(); Ok("ok".into()) }
            ["autocrew"] => { self.autocrew = true; Ok("ok".into()) }
            ["hot"] => { self.opts.hot = true; self.start_sortie(); Ok("ok".into()) }
            _ => Err(format!("unknown command {cmd}; try help")),
        }
    }

    fn debug(&self) -> (Vec<render::debug_ui::DebugMenu>, Vec<render::debug_ui::DebugControl>) { self.fly.debug() }
    fn debug_action(&mut self, action: render::debug_ui::DebugAction) { self.fly.debug_action(action) }
    fn debug_stats(&self) -> Vec<(String, String)> { self.fly.debug_stats() }
}

/// The tone change for a crew member's picture: intensified night vision is
/// green and grainy and brighter; the thermal picture is grey, hard and
/// shows the vehicles' heat (the rig draws them hot in those views).
pub fn look(vision: Vision) -> render::ViewLook {
    match vision {
        Vision::Day => render::ViewLook::default(),
        Vision::Nvg => render::ViewLook { exposure: 1.5, saturation: 0.0, grain: 0.45, tint: [0.32, 1.0, 0.42], contrast: 1.35, thermal: false },
        Vision::Flir => render::ViewLook { exposure: 1.15, saturation: 0.0, grain: 0.16, tint: [0.96, 0.98, 1.0], contrast: 1.12, thermal: true },
        // The same picture turned round: warm things black.
        Vision::FlirBlack => render::ViewLook { exposure: 1.15, saturation: 0.0, grain: 0.16, tint: [0.96, 0.98, 1.0], contrast: -1.05, thermal: true },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rotorwash::flight::{Body, Flat};

    /// However the aircraft hangs, the horizon in the nose camera is level, and
    /// it never flips on the way to straight down.
    #[test]
    fn the_nose_camera_keeps_its_horizon_level() {
        for (pitch, bank) in [(-0.35f32, 0.0f32), (0.3, 0.5), (0.0, -0.7)] {
            let craft = Quat::from_rotation_x(pitch) * Quat::from_rotation_z(bank) * Vec3::Y;
            let mut last: Option<Vec3> = None;
            for i in 0..=160 {
                let down = i as f32 * 0.01;
                let dir = Vec3::new(down.cos(), -down.sin(), 0.0);
                let up = level(dir, craft);
                assert!(up.dot(dir).abs() < 1e-4 && (up.length() - 1.0).abs() < 1e-4);
                if down < 1.15 { assert!(dir.cross(up).y.abs() < 1e-3, "{pitch} {bank} {down}: {up}"); }
                if let Some(l) = last { assert!(l.dot(up) > 0.99, "{pitch} {bank} {down}"); }
                last = Some(up);
            }
        }
    }

    /// Two seconds of these sticks from a hover facing north, high up.
    fn flown(left: [f32; 2], right: [f32; 2]) -> World {
        let g = Flat(0.0);
        let mut w = World::on_flat(0.0).hot();
        w.body = Body::parked(Vec3::new(0.0, 300.0, 0.0), 0.0);
        w.on_ground = false;
        w.flying = Some(Seat::Pilot);
        w.controls.collective = w.frame.hover_collective;
        w.centre = 1.0;
        let mut input = [SeatInput::default(); 2];
        sticks_fly(&mut input[0], left, right);
        for _ in 0..(2.0 * TICK_HZ) as usize { w.tick(input, &g); }
        w
    }

    #[test]
    fn the_goal_is_marked_and_the_route_there_never_is() {
        let mut w = World::on_flat(0.0);
        w.progress.waypoint = 0;
        let goal = w.plan.waypoints.last().unwrap().pos;
        let eye = goal + Vec3::new(0.0, 100.0, 4000.0);
        let marks = |sees: Option<Vec3>| {
            let mut list = HudDrawList::new([1280, 720]);
            goal_mark(&mut list, &w, |p| sees.filter(|s| p.distance(*s) < 60.0).map(|_| [640.0, 360.0]), eye, 1.0, None, [0.0, 0.0, 1280.0, 720.0]);
            list
        };
        assert!(marks(Some(goal)).text[0].text.contains("KM"));
        // Out of view there is no arrow, and the next ring is not a goal.
        assert!(marks(None).vertices.is_empty() && marks(Some(w.plan.waypoints[0].pos)).vertices.is_empty());
    }

    #[test]
    fn the_sticks_fly_as_in_battlefield() {
        // North is -Z, east is +X.
        let still = flown([0.0; 2], [0.0; 2]);
        let nose = |w: &World| w.body.rot * Vec3::NEG_Z;
        assert!(nose(&flown([-1.0, 0.0], [0.0; 2])).x < -0.2, "left stick left turns west");
        assert!(nose(&flown([1.0, 0.0], [0.0; 2])).x > 0.2, "left stick right turns east");
        assert!(flown([0.0, 1.0], [0.0; 2]).body.vel.y > still.body.vel.y + 1.0, "left stick up climbs");
        assert!(nose(&flown([0.0; 2], [0.0, 1.0])).y < -0.05, "right stick forward drops the nose");
        assert!(flown([0.0; 2], [0.0, 1.0]).body.vel.z < -1.0, "and flies north");
        assert!(flown([0.0; 2], [-1.0, 0.0]).body.vel.x < -1.0, "right stick left slides west");
    }
}
