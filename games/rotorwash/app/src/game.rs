//! The game on the app shell: terrain_fly's world, the simulation, two
//! helmets (split screen), cockpit pointing and the helmet symbology.
use crate::displays::{self, Relief};
use crate::fly::{self, Fly};
use crate::rig::{self, Flash, Layout};
use app::{Buttons, Controls, Draw, Frame, Game, KeyCode};
use glam::{Affine3A, Quat, Vec2, Vec3};
use render::hud::{FontFace, HudDrawList, TextAlign, TextRun};
use render::{Camera, Scene};
use render::procedural_terrain::TerrainView;
use rotorwash::cockpit::{Cockpit, Kind, Seat};
use rotorwash::flight::Ground;
use rotorwash::mission::{Definition, Phase, Plan, TargetKind};
use rotorwash::crew::Crew;
use rotorwash::{Event, SeatInput, Sight, Vision, World, TADS, TADS_FOV, TICK_HZ};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// Half the height of a Quest 2's view, as a tangent.
const HEADSET_TAN: f32 = 1.1;
/// The nose camera's ground is chosen as for a picture this large. More fills
/// the patch pool: four times magnified shows four times the ground's detail.
const SIGHT_LOD: [u32; 2] = [512, 400];

/// The ground the simulation flies over: terrain_fly's, pads included.
struct FlyGround<'a>(&'a Fly);
impl Ground for FlyGround<'_> {
    fn height(&self, x: f32, z: f32) -> f32 { self.0.ground(x, z) }
}

/// One person at the screen: the seat they sit in and where their helmet looks.
#[derive(Clone, Copy, Debug)]
struct View {
    seat: Seat,
    yaw: f32,
    pitch: f32,
    prev: (f32, f32),
    hover: Option<usize>,
    keyboard: bool,
    outside: bool,
}

use crate::menu::{Choice, Hands, Menu, Settings};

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
    /// Start with the rotor turning (skip the start-up).
    pub hot: bool,
    /// Start in the air near the objective (testing the gun).
    pub at_objective: bool,
    /// Someone plays: use and keep the settings they chose in the menu.
    pub remember: bool,
    /// A computer crew member takes any seat no player sits in.
    pub ai: bool,
    pub data: PathBuf,
    pub assets: PathBuf,
}

pub struct Rotorwash {
    fly: Fly,
    world: World,
    def: Definition,
    cockpit: Cockpit,
    opts: Options,
    views: Vec<View>,
    layout: Option<Layout>,
    screen: Option<render::screen::Screen>,
    screen_turn: usize,
    relief: Option<Relief>,
    relief_building: Option<Receiver<Relief>>,
    flashes: Vec<Flash>,
    /// Explosions, thrown dust, and the wrecks' fire and smoke.
    fx: render::fx::Effects,
    fx_ready: bool,
    /// What headless commands hold down for the gunner.
    script: SeatInput,
    /// The computer crew, one per seat (used for seats nobody sits in).
    crew: [Crew; 2],
    menu: Menu,
    settings: Settings,
    /// How long the wreck has been lying there: then the menu comes up.
    wrecked: f32,
    /// Played in a headset (`--vr`).
    vr: bool,
    /// Where a headset looks, in the aircraft.
    gaze: Option<Vec3>,
    /// What the crew hears, and the speakers it goes to.
    pub sounds: Option<crate::sound::Sounds>,
    speaker: Option<app::sound::Speaker>,
    /// Headless: the mixer renders along with the ticks into this recording.
    tape: Option<(audio::synth::Mixer, Vec<f32>)>,
    /// The menu's last row was picked.
    leaving: bool,

    message: Option<(String, f32)>,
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

/// The way to go, over everything: a small home plate on the waypoint to fly
/// to, with its name and distance. It is never lost: outside `reach` (pixels either side of `centre`) an arrow at
/// the edge points the way to turn. `look` is the pixel the eyes are on: the
/// name shows only near it (always, without one). `project` gives a place's pixel, if it is
/// ahead, and `aside` how far it lies right, up and ahead.
#[allow(clippy::too_many_arguments)]
pub fn waypoint_marks(list: &mut HudDrawList, world: &World, project: impl Fn(Vec3) -> Option<[f32; 2]>, aside: impl Fn(Vec3) -> Vec3,
    eye: Vec3, centre: [f32; 2], reach: [f32; 2], k: f32, look: Option<[f32; 2]>, clip: [f32; 4]) {
    let Some(wp) = world.plan.waypoints.get(world.progress.waypoint) else { return };
    let at = wp.pos + Vec3::Y * 30.0;
    let colour = [1.0, 0.45, 0.92, 0.8];
    let label = |list: &mut HudDrawList, x: f32, y: f32| {
        let id = 0x5750_0000;
        list.text.push(TextRun { id, text: format!("{} {:.1} KM", wp.name, (wp.pos - eye).length() / 1000.0), position: [x - 200.0 * k, y], bounds: clip, font_size: 16.0 * k,
            color: colour.map(|v| (v * 255.0) as u8), font: FontFace::Body, align: TextAlign::Center, width: 400.0 * k });
        list.outline(id, 2.0, [0, 0, 0, 190]);
    };
    let near = |p: [f32; 2]| look.is_none_or(|l| (p[0] - l[0]).hypot(p[1] - l[1]) < 130.0 * k);
    let seen = project(at).filter(|p| ((p[0] - centre[0]) / reach[0]).hypot((p[1] - centre[1]) / reach[1]) < 1.0);
    if let Some(p) = seen {
        let r = 7.0 * k;
        let plate = [[-r, -r], [r, -r], [r, r * 0.4], [0.0, r * 1.5], [-r, r * 0.4]].map(|q| [p[0] + q[0], p[1] + q[1]]);
        for j in 0..5 { list.line(plate[j], plate[(j + 1) % 5], 1.6 * k, colour, clip); }
        if near(p) { label(list, p[0], p[1] - r - 22.0 * k); }
    } else {
        let d = aside(at);
        let d = Vec2::new(d.x.atan2(d.z), -d.y.atan2(d.x.hypot(d.z))).normalize_or(Vec2::X);
        // From the middle to the edge of the ellipse, that way.
        let edge = Vec2::from(centre) + d * (1.0 / (d.x / reach[0]).hypot(d.y / reach[1]));
        let across = d.perp() * 7.0 * k;
        let (tip, back) = (edge + d * 11.0 * k, edge - d * 2.0 * k);
        list.triangle([tip.into(), (back + across).into(), (back - across).into()], colour, clip);
        let text = edge - d * Vec2::new(70.0, 24.0) * k;
        if look.is_none() { label(list, text.x, text.y - 10.0 * k); }
    }
}

/// A flat, dry spot near `from`: low slope over `span` metres each way, no water.
fn flat_site(fly: &Fly, from: Vec2, span: f32) -> Vec2 {
    let (seed, style) = (fly.seed, fly.style());
    let flatness = |p: Vec2| {
        let s = render::terrain_field::eval(p.x, p.y, 0.0, seed, &style);
        if s.water > 0.0 || s.wet > 0.5 || s.snow > 0.2 { return f32::INFINITY; }
        let h = |d: Vec2| render::terrain_field::height(p.x + d.x, p.y + d.y, seed, &style);
        let c = h(Vec2::ZERO);
        [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|d| d * span).iter().map(|d| (h(*d) - c).abs()).sum::<f32>()
    };
    let mut best = (f32::INFINITY, from);
    for k in 0..400 {
        let a = k as f32 * 2.399;
        let r = 60.0 * (k as f32).sqrt();
        let p = from + Vec2::new(a.cos(), a.sin()) * r;
        let f = flatness(p) + r * 0.002;
        if f < best.0 { best = (f, p); }
        if best.0 < 1.0 { break; }
    }
    best.1
}

impl Rotorwash {
    pub fn new(opts: Options) -> Result<Self, String> {
        let read = |name: &str| std::fs::read_to_string(opts.data.join(name)).map_err(|e| format!("{}: {e}", opts.data.join(name).display()));
        let cockpit = Cockpit::read(&read("cockpit.luau")?)?;
        let mut def = Definition::read(&read("mission.luau")?)?;
        let world = fly::World { trees: true, buildings: false, ..fly::World::default() };
        let mut fly = Fly::unbuilt(opts.seed, fly::DEFAULT_STYLE, world);
        let site = flat_site(&fly, Vec2::ZERO, 20.0);
        let to_wp1 = def.route.first().map_or(0.0, |w| w.bearing).to_radians();
        fly.pads.push(render::world_constraints::Footprint::rect(site, Vec2::new(70.0, 70.0), -to_wp1, 30.0, None).bare(1.0));
        // The objective is a camp on a levelled gravel yard, so its vehicles
        // stand in the open: the flattest spot near where the mission puts it.
        let (x, z) = Definition::offset(def.objective.bearing, def.objective.distance);
        let camp = flat_site(&fly, site + Vec2::new(x, z), 60.0);
        let (mut lo, mut hi) = (Vec2::ZERO, Vec2::ZERO);
        for t in &def.targets { let q = Vec2::new(t.east, -t.north); lo = lo.min(q); hi = hi.max(q); }
        fly.pads.push(render::world_constraints::Footprint::rect(camp + (lo + hi) * 0.5, hi - lo + Vec2::splat(36.0), 0.0, 40.0, None).bare(1.0));
        let camp = camp - site;
        def.objective.at(camp.x, camp.y);
        fly.bake_track();
        let frame = rotorwash::flight::Airframe::default();
        let base = Vec3::new(site.x, fly.ground(site.x, site.y) - frame.wheels[0].y + 0.02, site.y);
        let plan = Plan::place(&def, base, to_wp1, |x, z| fly.ground(x, z));
        let mut game = Self { world: World::new(cockpit.clone(), plan), fly, def, cockpit, views: Vec::new(), layout: None, screen: None, screen_turn: 0,
            relief: None, relief_building: None, leaving: false, flashes: Vec::new(), fx: Default::default(), fx_ready: false, script: SeatInput::default(), crew: [Crew::new(), Crew::new()], menu: Menu::new(), settings: Settings::default(), wrecked: 0.0, vr: false, gaze: None, sounds: None, speaker: None, tape: None, message: None, error: None, opts };
        game.views = (0..game.opts.players.clamp(1, 2)).map(|i| View { seat: Seat::from_index(i), yaw: 0.0, pitch: -0.12, prev: (0.0, -0.12), hover: None, keyboard: i == 0, outside: false }).collect();
        if game.opts.remember { game.settings = Settings::load(); }
        game.start_sortie();
        let cockpit = Arc::new(game.cockpit.clone());
        let snapshot = Arc::new(game.world.clone());
        let assets = game.opts.assets.clone();
        game.fly.scene_extra = Some(Arc::new(move |scene: &mut Scene| -> fly::Extra {
            let before = scene.vertices.len();
            let rig = rig::build(scene, &cockpit, &snapshot, &assets);
            // The forest's geometry cache holds the whole scene's vertices:
            // make room for the aircraft beside the terrain and the trees.
            if let Some(forest) = &mut scene.gpu_forest { forest.source_budget.vertices += (scene.vertices.len() - before) as u32; }
            Box::new(rig)
        }));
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

    /// Put the crew back on the pad with a cold aircraft (or as the options say).
    fn start_sortie(&mut self) {
        // Edited data applies here (live reload at the sortie boundary).
        let read = |name: &str| std::fs::read_to_string(self.opts.data.join(name)).ok();
        if let Some(c) = read("cockpit.luau").and_then(|s| Cockpit::read(&s).map_err(|e| self.error = Some(e)).ok()) { self.cockpit = c; }
        if let Some(d) = read("mission.luau").and_then(|s| Definition::read(&s).map_err(|e| self.error = Some(e)).ok()) {
            // The camp's ground was levelled when the world was made: it stays there.
            let (x, z) = Definition::offset(self.def.objective.bearing, self.def.objective.distance);
            self.def = d;
            self.def.objective.at(x, z);
        }
        let plan = Plan::place(&self.def, self.world.plan.base, self.world.plan.base_heading, |x, z| self.fly.ground(x, z));
        let mut world = World::new(self.cockpit.clone(), plan);
        if self.opts.hot || self.opts.at_objective || self.settings.skip_start_up { world = world.hot(); world.systems.park_brake = false; world.flying = Some(Seat::Pilot); }
        if self.opts.at_objective {
            // Where the AI pilot holds: in sight of the targets.
            let (at, face, y) = rotorwash::crew::find_hold(&world, &FlyGround(&self.fly));
            let d = face - at;
            world.body = rotorwash::flight::Body::parked(Vec3::new(at.x, y, at.y), -d.x.atan2(-d.y));
            world.prev = world.body;
            world.on_ground = false;
            world.progress.phase = Phase::Engage;
            world.show_camera();
            for d in &mut world.progress.done { *d = true; }
            world.controls.collective = world.frame.hover_collective;
            world.centre = 1.0;
            world.systems.master_arm = true;
            world.systems.gun = true;
        }
        self.world = world;
        self.flashes.clear();
        self.fx.clear();
        self.crew = [Crew::new(), Crew::new()];
        self.message = None;
        self.wrecked = 0.0;
        if let Some(s) = &mut self.sounds { s.restart(); }
    }

    /// Play through the default output; a machine without one stays silent.
    pub fn open_sound(&mut self) {
        let mut sender = None;
        match app::sound::open(|rate, channels| {
            let (tx, mix) = audio::synth::mixer(audio::synth::Layout::for_channels(channels), 96, rate);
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
        if let Some(s) = &mut self.sounds { s.level(if self.menu.is_open() { 0.12 } else { 1.0 }); }
        if !self.menu.is_open() {
            let up = c.pressed.has(Buttons::START) || self.wrecked > 3.0;
            if !up { return false; }
            self.menu.open();
            self.wrecked = f32::NEG_INFINITY;
            return true;
        }
        match self.menu.step(c, point, &mut self.settings) {
            Some(Choice::Restart) => self.start_sortie(),
            Some(Choice::Seat) => self.swap_seat(0),
            Some(Choice::Quit) => self.leaving = true,
            Some(Choice::Settings) => if self.opts.remember { self.settings.save(); },
            None => {}
        }
        // The press that closed it is not also one in the cockpit.
        true
    }

    fn draw_menu(&self, list: &mut HudDrawList) {
        if !self.menu.is_open() { return; }
        let hands = if self.vr { Hands::Headset } else if self.views[0].keyboard { Hands::Keyboard } else { Hands::Pad };
        let note = if self.world.crashed { "You crashed" } else if self.world.progress.phase == Phase::Complete { "Mission complete" } else { "" };
        self.menu.draw(list, &self.settings, hands, note);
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
        v.hover = if v.outside { None } else { self.world.cockpit.pick(seat, eye, dir) };
        let flying = self.world.flying == Some(seat);
        let held = |b: u32| if c.held.has(b) { 1.0 } else { 0.0 };
        let mut input = SeatInput { look: dir, ..Default::default() };
        if tads {
            // Mouse or stick: the same feel as the head at the wide field,
            // finer as the sight zooms in.
            let fov = TADS_FOV[self.world.tads_fov] / TADS_FOV[0];
            input.slew = Vec2::new(c.look[0], c.look[1]) * fov / (TADS_FOV[self.world.tads_fov] * 0.9 / TICK_HZ);
        }
        let click = if v.keyboard { c.pressed.has(Buttons::RIGHT_TRIGGER) } else { c.pressed.has(Buttons::SOUTH) };
        if click && !tads { input.press = v.hover; }
        if c.pressed.has(Buttons::EAST) { input.back = v.hover; }
        input.take_controls = c.pressed.has(Buttons::NORTH);
        // Shortcuts for the sight switches: T sight, N vision, G zoom (pad:
        // X sight; LB vision and RB zoom while someone else flies).
        let shortcut = |id: &str| self.world.cockpit.find(seat, id);
        if input.press.is_none() {
            let pad_free = !v.keyboard && !flying;
            if c.pressed.has(Buttons::WEST) { input.press = shortcut("sight"); }
            else if c.pressed.has(Buttons::LEFT_SHOULDER) && (v.keyboard || pad_free) { input.press = shortcut("vision"); }
            else if c.pressed.has(Buttons::RIGHT_SHOULDER) && (v.keyboard || pad_free) { input.press = shortcut("tads_zoom"); }
        }
        if sticks { sticks_fly(&mut input, c.mv, if glance { [0.0; 2] } else { c.aim }); }
        else if v.keyboard {
            input.cyclic = Vec2::new(c.mv[0], c.mv[1]);
            input.pedals = held(Buttons::RIGHT) - held(Buttons::LEFT);
            input.collective = held(Buttons::UP) - held(Buttons::DOWN);
        }
        // Right mouse button, or LT: lock on.
        input.lock = tads && !flying && c.pressed.has(Buttons::LEFT_TRIGGER);
        input.fire = if v.keyboard { c.held.has(Buttons::RIGHT_TRIGGER) && (tads || v.hover.is_none()) } else { !flying && c.triggers[1] > 0.5 };
        if seat == Seat::Gunner { input.fire |= self.script.fire; input.slew += self.script.slew; }
        (seat, input)
    }

    /// One tick with the players' inputs; the computer crew plays the seats
    /// nobody sits in (unless `--ai off`).
    pub fn step(&mut self, humans: [Option<SeatInput>; 2]) {
        let dt = 1.0 / TICK_HZ;
        let ground = FlyGround(&self.fly);
        let mut inputs = [SeatInput::default(); 2];
        for seat in [Seat::Pilot, Seat::Gunner] {
            let k = seat.index();
            inputs[k] = match humans[k] {
                Some(i) => i,
                None if self.opts.ai => self.crew[k].input(&self.world, seat, &ground, dt),
                None => SeatInput::default(),
            };
        }
        self.world.tick(inputs, &ground);
        // terrain_fly's clock (clouds, wind) runs at its own 60 Hz.
        if self.world.tick % 2 == 0 { self.fly.ticks += 1; }
        self.events();
    }

    /// Move player `view` to the other seat; the computer takes the one left.
    pub fn swap_seat(&mut self, view: usize) {
        let Some(v) = self.views.get_mut(view) else { return };
        v.seat = if v.seat == Seat::Pilot { Seat::Gunner } else { Seat::Pilot };
        let (seat, other) = (v.seat, if v.seat == Seat::Pilot { "GUNNER" } else { "PILOT" });
        self.crew[seat.index()] = Crew::new();
        // The controls stay with the pilot's seat, whoever sits there now.
        if self.opts.ai && self.views.len() == 1 && self.world.flying == Some(Seat::Gunner) { self.world.flying = Some(Seat::Pilot); }
        if self.opts.ai && self.views.len() == 1 { self.say(&format!("YOU ARE THE {}  -  AI {other}", if seat == Seat::Pilot { "PILOT" } else { "GUNNER" })); }
    }

    /// The TADS picture's symbology, one green as on the real sight: where it
    /// looks (compass, azimuth and elevation), the crosshair and the next
    /// field of view, the vehicles and the tracker's gate, the laser range
    /// and where the gun's rounds will land.
    fn tads_hud(&self, list: &mut HudDrawList, rect: (u32, u32, u32, u32), fov_y: f32, project: &dyn Fn(Vec3) -> Option<[f32; 2]>) {
        let (x0, y0, w, h) = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
        let clip = [x0, y0, w, h];
        let k = h / 720.0 * if self.vr { 0.85 } else { 1.0 };
        // No letters too small for a headset's pixels.
        let least = if self.vr { 13.0 } else { 0.0 };
        let world = &self.world;
        // Night vision is green itself: its symbols are pale.
        let [cr, cg, cb] = if world.vision[1] == Vision::Nvg { [0.92, 1.0, 0.92] } else { [0.38, 1.0, 0.50] };
        let (green, faint) = ([cr, cg, cb, 0.95], [cr, cg, cb, 0.55]);
        let amber = [1.0, 0.80, 0.25, 0.95];
        let ink = |c: [f32; 4]| [c[0], c[1], c[2], 1.0].map(|v| (v * 255.0) as u8);
        let c = [x0 + w * 0.5, y0 + h * 0.5];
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
        let los = world.tads_direction();
        let bearing = |d: Vec3| d.x.atan2(-d.z).to_degrees();
        let look = bearing(los);
        let (ty, px) = (y0 + 66.0 * k, 5.0 * k);
        for tick in ((look - 40.0) / 5.0).ceil() as i32..=((look + 40.0) / 5.0).floor() as i32 {
            let x = c[0] + (tick as f32 * 5.0 - look) * px;
            let long = tick.rem_euclid(6) == 0;
            line(list, [x, ty], [x, ty - if tick % 2 == 0 { 11.0 } else { 6.0 } * k], 2.0, green);
            if long && (x - c[0]).abs() > 34.0 * k {
                let name = match (tick * 5).rem_euclid(360) { 0 => "N".to_string(), 90 => "E".into(), 180 => "S".into(), 270 => "W".into(), d => format!("{:02}", d / 10) };
                text(list, name, [x, ty - 34.0 * k], 17.0, green, TextAlign::Center);
            }
        }
        line(list, [c[0] - 40.0 * px, ty], [c[0] + 40.0 * px, ty], 2.0, green);
        text(list, format!("{:03.0}", look.round().rem_euclid(360.0)), [c[0], ty - 42.0 * k], 26.0, green, TextAlign::Center);
        let nose = (world.body.heading().to_degrees() - look + 180.0).rem_euclid(360.0) - 180.0;
        let nx = c[0] + nose.clamp(-40.0, 40.0) * px;
        list.triangle([[nx, ty + 3.0 * k], [nx - 7.0 * k, ty + 15.0 * k], [nx + 7.0 * k, ty + 15.0 * k]], green, clip);
        // Crosshair: a gap for the target, ticks to judge size by.
        for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            line(list, [c[0] + dx * 16.0 * k, c[1] + dy * 16.0 * k], [c[0] + dx * 110.0 * k, c[1] + dy * 110.0 * k], 2.0, green);
            for t in [50.0, 80.0] {
                let q = [c[0] + dx * t * k, c[1] + dy * t * k];
                line(list, [q[0] - dy * 5.0 * k, q[1] - dx * 5.0 * k], [q[0] + dy * 5.0 * k, q[1] + dx * 5.0 * k], 2.0, green);
            }
        }
        // Corner brackets: what the next field of view in will show.
        if let Some(next) = TADS_FOV.get(world.tads_fov + 1) {
            let r = (next * 0.5).tan() / (fov_y * 0.5).tan() * h * 0.5;
            corners(list, c, [r * 4.0 / 3.0, r], 0.25, 2.0, faint);
        }
        // Vehicles: a small diamond with its kind; the locked one in a gate
        // its own size, with range and state.
        let from = world.body.point(TADS);
        let scale = h * 0.5 / (fov_y * 0.5).tan();
        for (i, t) in world.plan.targets.iter().enumerate().filter(|(_, t)| t.alive()) {
            let Some(p) = project(t.centre()) else { continue };
            let away = (t.centre() - from).length();
            let kind = match t.kind { TargetKind::Aa => "AAA", TargetKind::Truck => "TRUCK" };
            let r = (3.4 / away * scale).max(13.0 * k);
            if world.track == Some(i) {
                corners(list, p, [r * 1.25, r * 1.1], 0.5, 3.0, green);
                text(list, format!("{kind}  {:.0}%", t.health * 100.0), [p[0], p[1] + r * 1.1 + 8.0 * k], 18.0, green, TextAlign::Center);
            } else {
                let q = [p[0], p[1] - r - 12.0 * k];
                let d = 7.0 * k;
                for (a, b) in [([0.0, -d], [d, 0.0]), ([d, 0.0], [0.0, d]), ([0.0, d], [-d, 0.0]), ([-d, 0.0], [0.0, -d])] { line(list, [q[0] + a[0], q[1] + a[1]], [q[0] + b[0], q[1] + b[1]], 2.0, green); }
                if world.tads_fov > 0 { text(list, kind.into(), [q[0], q[1] - 28.0 * k], 14.0, green, TextAlign::Center); }
            }
        }
        // Where rounds fired now would land: on the crosshair once settled.
        let armed = world.systems.master_arm && world.systems.gun;
        if armed { if let Some(p) = project(world.gun_point()) {
            list.ring(p, 9.0 * k, 2.0 * k, amber, clip);
            list.circle(p, 2.0 * k, amber, clip);
        } }
        // Where the sight looks against its limits.
        let (bx, by, bw) = (c[0] - 120.0 * k, y0 + h - 58.0 * k, 240.0 * k);
        line(list, [bx, by], [bx + bw, by], 1.5, green);
        for t in 0..=4 { let x = bx + bw * t as f32 / 4.0; line(list, [x, by], [x, by - 6.0 * k], 1.5, green); }
        let ax = bx + bw * (world.tads.x / rotorwash::AZIMUTH_LIMIT * 0.5 + 0.5);
        list.triangle([[ax, by + 1.0 * k], [ax - 7.0 * k, by + 13.0 * k], [ax + 7.0 * k, by + 13.0 * k]], green, clip);
        let (sx, sy, sh) = (x0 + w - 46.0 * k, c[1] - 90.0 * k, 180.0 * k);
        line(list, [sx, sy], [sx, sy + sh], 1.5, green);
        let (lo, hi) = rotorwash::ELEVATION_LIMITS;
        for deg in [10.0f32, 0.0, -20.0, -40.0, -60.0] { let y = sy + sh * (hi - deg.to_radians()) / (hi - lo); if deg.to_radians() <= hi { line(list, [sx, y], [sx + if deg == 0.0 { 12.0 } else { 7.0 } * k, y], 1.5, green); } }
        let ey = sy + sh * (hi - world.tads.y) / (hi - lo);
        list.triangle([[sx - 2.0 * k, ey], [sx - 14.0 * k, ey - 7.0 * k], [sx - 14.0 * k, ey + 7.0 * k]], green, clip);
        // The numbers: aircraft left, sight and weapon in the lower corners.
        let b = &world.body;
        let agl = (b.pos.y - self.fly.ground(b.pos.x, b.pos.z) + world.frame.wheels[0].y).max(0.0) * 3.281;
        let left = x0 + 24.0 * k;
        text(list, format!("{:.0} KT", b.vel.length() * 1.944), [left, c[1] - 28.0 * k], 20.0, green, TextAlign::Left);
        text(list, format!("{agl:.0} FT"), [left, c[1]], 20.0, green, TextAlign::Left);
        let foot = y0 + h - 116.0 * k;
        let fov = ["WIDE", "MEDIUM", "NARROW", "ZOOM"][world.tads_fov];
        text(list, format!("TADS {fov}"), [left, foot], 20.0, green, TextAlign::Left);
        text(list, world.vision[1].label().into(), [left, foot + 26.0 * k], 20.0, green, TextAlign::Left);
        text(list, world.laser.map_or("RNG ----".into(), |r| format!("RNG {r:.0} M")), [left, foot + 52.0 * k], 24.0, green, TextAlign::Left);
        let right = x0 + w - 24.0 * k;
        text(list, format!("TGT {}/{}", world.plan.targets.iter().filter(|t| !t.alive()).count(), world.plan.targets.len()), [right, foot], 20.0, green, TextAlign::Right);
        text(list, world.time_of_flight().map_or("TOF --".into(), |t| format!("TOF {t:.1} S")), [right, foot + 26.0 * k], 20.0, green, TextAlign::Right);
        text(list, if armed { format!("30MM {}", world.rounds_left) } else { "SAFE".into() }, [right, foot + 52.0 * k], 24.0, if armed { amber } else { green }, TextAlign::Right);
        // One line on the state of the shot.
        let settled = project(world.gun_point()).is_some_and(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < 30.0 * k);
        let state = if world.gun_cooldown > 0.0 { "FIRING" } else if world.track.is_some() && armed && settled { "LOCKED - SHOOT" } else if world.track.is_some() { "LOCKED" } else { "" };
        if !state.is_empty() { text(list, state.into(), [c[0], c[1] + 124.0 * k], 22.0, if armed { amber } else { green }, TextAlign::Center); }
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

    /// What the split-screen views are, for posing the aircraft.
    fn watch(&self) -> rig::Watch {
        let mut w = rig::Watch { flir: self.flir_mask(), sight: self.sight_mask(), ..Default::default() };
        for (i, v) in self.views.iter().enumerate() {
            if !v.outside { w.seats[v.seat.index()] |= 1 << i; }
            w.hover[i.min(1)] = v.hover;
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
        self.nose_camera(alpha, self.world.prev_tads.lerp(self.world.tads, alpha) + nudge, self.world.tads_fov)
    }

    /// What the gunner looks at, for the pilot's display.
    fn gunner_camera(&self, alpha: f32) -> (Camera, Vec3) {
        let (line, fov) = self.world.gunner_line(alpha);
        self.nose_camera(alpha, line, fov)
    }

    /// The camera in the nose along `line` (azimuth and elevation).
    fn nose_camera(&self, alpha: f32, line: Vec2, fov: usize) -> (Camera, Vec3) {
        let h = rig::aircraft(&self.world, alpha);
        let pos: Vec3 = h.transform_point3(TADS);
        let dir = h.transform_vector3(rotorwash::turret_direction(line));
        (Camera { pos, target: pos + dir * 1.0e4, fov_y: TADS_FOV[fov], near: 0.5 }, h.transform_vector3(Vec3::Y))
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

    fn events(&mut self) {
        let dt = 1.0 / TICK_HZ;
        let said = self.message.clone().map(|m| m.0);
        for f in &mut self.flashes { f.age += dt; }
        self.flashes.retain(|f| f.age < 0.4);
        for e in self.world.events.clone() {
            match e {
                Event::Impact { pos, hit } => { self.flash(pos, if hit { 1.6 } else { 1.0 }); self.blast(pos, if hit { 1.8 } else { 1.3 }, 0.5); }
                Event::Destroyed { target } => { let p = self.world.plan.targets[target].pos; self.blast(p + Vec3::Y, 7.0, 1.0); self.say("TARGET DESTROYED"); }
                Event::Hit { pos } => self.flash(pos, 0.8),
                Event::Waypoint { index } => self.say(&format!("{} PASSED", self.world.plan.waypoints[index].name)),
                Event::Crash => self.say("CRASHED"),
                Event::Complete => self.say("ALL TARGETS DESTROYED - SORTIE COMPLETE"),
                _ => {}
            }
        }
        self.burn();
        if self.world.crashed { self.wrecked += dt; }
        let radio = self.message.as_ref().is_some_and(|m| said.as_ref() != Some(&m.0));
        if let (Some(s), Some(v)) = (&mut self.sounds, self.views.first()) {
            let gaze = if v.outside { Vec3::NEG_Z } else { self.gaze.unwrap_or_else(|| rig::head_dir(v.yaw, v.pitch)) };
            s.tick(&self.world, v.seat, gaze, v.outside, radio);
        }
        if let Some((mix, pcm)) = &mut self.tape {
            let from = pcm.len();
            pcm.resize(from + (audio::SAMPLE_RATE / TICK_HZ) as usize * 2, 0.0);
            mix.render(&mut pcm[from..], 2);
        }
        if let Some(m) = &mut self.message { m.1 -= dt; if m.1 <= 0.0 { self.message = None; } }
    }
    /// A shell's or a vehicle's explosion, `radius` metres of fireball.
    fn blast(&mut self, pos: Vec3, radius: f32, smoke: f32) {
        let time = self.world.tick as f32 / TICK_HZ;
        let blast = render::blast::Blast { dust_radius: radius * 2.0, cluster: false, smoke, ..render::blast::Blast::new(pos, radius, Vec3::new(1.0, 0.62, 0.22)) };
        let fly = &self.fly;
        let ground = |at: Vec3, reach: f32| { let h = fly.ground(at.x, at.z); (at.y >= h - 0.5 && at.y - h <= reach).then_some(h) };
        render::blast::explode(&mut self.fx, None, time, &blast, &ground);
    }
    /// Wrecks burn: tongues of flame, and soot welling up.
    fn burn(&mut self) {
        let tick = self.world.tick;
        let time = tick as f32 / TICK_HZ;
        for (k, t) in self.world.plan.targets.iter().enumerate().filter(|(_, t)| !t.alive()) {
            let beat = tick + k as u64 * 7;
            let at = |n: u64| Quat::from_rotation_y(beat as f32 * 2.4) * Vec3::X * (n % 5) as f32 * 0.35;
            if beat % 18 == 0 { self.fx.flame(time, t.pos + at(beat / 18) + Vec3::Y * 0.8, 1.5, 4.5, 0.7); }
            // A column leaning with the wind, wider and thinner on its way up.
            if beat % 40 == 0 {
                let step = (beat / 40 % 3) as f32;
                let lean = Vec3::new(1.5, 5.0, 0.8) * step;
                self.fx.smoke_cloud(time, t.pos + Vec3::Y * 2.0 + lean, 3.5 + 1.8 * step, Vec3::splat(0.05 + 0.02 * step), 1.2 - 0.25 * step);
            }
        }
    }
    fn flash(&mut self, pos: Vec3, size: f32) { if self.flashes.len() >= rig::FLASHES { self.flashes.remove(0); } self.flashes.push(Flash { pos, age: 0.0, size }); }
    fn say(&mut self, s: &str) { self.message = Some((s.into(), 5.0)); }

    /// The ground a headset needs: the same in every direction, so that a
    /// turning head changes nothing, and ahead of the nose camera what it
    /// magnifies, one step of its zoom further than it shows.
    fn headset_terrain(&self, alpha: f32, height: u32) -> Vec<TerrainView> {
        let pos = rig::aircraft(&self.world, alpha).translation.into();
        let mut out = vec![TerrainView::all_round(pos, height.min(render::procedural_terrain::LOD_HEIGHT_PX) as f32 * 0.5 / HEADSET_TAN)];
        if !self.world.systems.ac() { return out; }
        let human = self.views[0].seat == Seat::Gunner;
        if !human && !(0..2).any(|side| self.world.camera_on(side)) { return out; }
        let (line, fov) = if human { (self.world.prev_tads.lerp(self.world.tads, alpha), self.world.tads_fov + 1) } else { self.world.gunner_line(alpha) };
        for k in 1..=fov.min(TADS_FOV.len() - 1) { out.push(TerrainView::new(&self.nose_camera(alpha, line, k).0, SIGHT_LOD[0], SIGHT_LOD[1])); }
        out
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
        let draw = self.fly.draw(frame)?;
        if let Some(extra) = self.fly.extra.take() {
            let built = extra.downcast::<Result<Layout, String>>().map_err(|_| "scene extra is not a rig")?;
            self.layout = Some((*built)?);
            self.fx_ready = false;
        }
        if let Some(rx) = &self.relief_building { if let Ok(r) = rx.try_recv() { self.relief = Some(r); self.relief_building = None; } }
        let time = self.world.tick as f32 / TICK_HZ;
        // The crew's heads: players look where they look, the computer at its job.
        watch.gaze = [Vec3::NEG_Z, rotorwash::turret_direction(self.world.turret)];
        for v in &self.views { if v.seat == Seat::Pilot { watch.gaze[0] = rig::head_dir(v.yaw, v.pitch); } }
        watch.next = self.next_switch();
        if let (Some(layout), Some(renderer)) = (&self.layout, frame.renderer()) {
            let instances = layout.pose(&self.world, alpha, &watch, &self.flashes, time);
            renderer.update_instances(frame.gpu, layout.first(), &instances)?;
            renderer.set_camera_up_axes(&views.iter().map(|v| v.1).collect::<Vec<_>>());
            if !self.fx_ready {
                // Compiled while the scene loads, not in the first hit's frame.
                self.fx.set_explosion_budget(renderer.explosion_budget());
                renderer.prepare_explosions(frame.gpu)?;
                self.fx.renderer_replaced();
                self.fx_ready = true;
            }
            self.fx.flush(frame.gpu, renderer, time)?;
            // One display a frame.
            if self.screen.is_none() { self.screen = Some(render::screen::Screen::new(frame.gpu)?); }
            let k = self.screen_turn % 7;
            self.screen_turn += 1;
            let mut list = HudDrawList::new([render::screen::SIZE; 2]);
            let (layer, back) = match k {
                4 => { displays::aux(&mut list, &self.world); (layout.aux, [0.004, 0.004, 0.004, 1.0]) }
                5 => { displays::tedac(&mut list, &self.world); (layout.tedac, [0.0, 0.012, 0.004, 1.0]) }
                6 => { displays::paper(&mut list, &self.world); (layout.paper, displays::PAPER) }
                _ => {
                    let (seat, side) = (Seat::from_index(k / 2), k % 2);
                    displays::draw(&mut list, &self.world, seat, side, self.relief.as_ref());
                    (layout.screens[seat.index()][side], [0.0, 0.012, 0.006, 1.0])
                }
            };
            if let Some(screen) = &mut self.screen { screen.draw(frame.gpu, renderer, layer, back, &list)?; }
        }
        Ok(draw)
    }

    fn hud(&self, list: &mut HudDrawList, rect: (u32, u32, u32, u32), v: &View, cam: &Camera, up: Vec3) {
        let (x0, y0, w, h) = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
        let clip = [x0, y0, w, h];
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
        let project = |p: Vec3| -> Option<[f32; 2]> {
            let d = p - cam.pos;
            let z = d.dot(fwd);
            (z > 0.5).then(|| [centre[0] + d.dot(right) / z * f, centre[1] - d.dot(cam_up) / z * f])
        };
        let world = &self.world;
        let tads = v.seat == Seat::Gunner && world.sight == Sight::Tads && !v.outside;
        if tads { self.tads_hud(list, rect, cam.fov_y, &project); }
        if !v.outside && !tads {
            list.circle(centre, 2.0 * k, [1.0, 1.0, 1.0, 0.8], clip);
            if let Some(i) = v.hover {
                let sw = &world.cockpit.switches[i];
                let look = world.look(i);
                let state = match sw.kind {
                    Kind::Lever => ["OFF", "IDLE", "FLY"][look.position as usize].to_string(),
                    Kind::Toggle | Kind::Guarded => format!("{}{}", if look.position > 0.5 { "ON" } else { "OFF" }, if sw.kind == Kind::Guarded && !look.guard_open { " (GUARD CLOSED)" } else { "" }),
                    Kind::Grip => if world.flying == Some(v.seat) { "YOU HAVE CONTROLS".into() } else { "PRESS TO TAKE CONTROLS".into() },
                    _ => String::new(),
                };
                text(list, format!("{}  {}", sw.label, state), [centre[0], centre[1] + 18.0 * k], 22.0, [255, 255, 255, 255], TextAlign::Center);
                text(list, sw.help.clone(), [centre[0], centre[1] + 44.0 * k], 16.0, [210, 220, 210, 230], TextAlign::Center);
            }
        }
        if world.systems.avionics_up() && !v.outside {
            let side = fwd.cross(up).normalize_or(Vec3::X);
            let above = side.cross(fwd);
            waypoint_marks(list, world, &project, |p| { let d = p - cam.pos; Vec3::new(d.dot(side), d.dot(above), d.dot(fwd)) }, cam.pos, centre, [w * 0.40, h * 0.36], k, (self.vr && tads).then_some(centre), clip);
        }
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
            if let Some(wp) = world.plan.waypoints.get(world.progress.waypoint) {
                let cue = [1.0, 0.45, 0.92, 0.95];
                mark(list, bearing(wp.pos - b.pos), cue);
            }
            if v.seat == Seat::Gunner && world.systems.master_arm && world.systems.gun {
                if let Some(p) = project(world.gun_point()) {
                    list.line([p[0] - 14.0 * k, p[1]], [p[0] + 14.0 * k, p[1]], 2.0 * k, [1.0, 0.9, 0.3, 0.95], clip);
                    list.line([p[0], p[1] - 14.0 * k], [p[0], p[1] + 14.0 * k], 2.0 * k, [1.0, 0.9, 0.3, 0.95], clip);
                }
                text(list, format!("GUN {}", world.rounds_left), [x0 + w * 0.5, y0 + h - 70.0 * k], 18.0, [255, 230, 80, 240], TextAlign::Center);
                for t in world.plan.targets.iter().filter(|t| t.alive()) {
                    if (t.pos - b.pos).length() < 2500.0 { if let Some(p) = project(t.pos + Vec3::Y * 1.5) { list.ring(p, 6.0 * k, 1.5 * k, [1.0, 0.3, 0.2, 0.8], clip); } }
                }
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
        if let Some((m, _)) = &self.message { text(list, m.clone(), [centre[0], y0 + h * 0.3], 30.0, [255, 230, 120, 255], TextAlign::Center); }
        if let Some(e) = &self.error { text(list, e.clone(), [x0 + 14.0 * k, y0 + 60.0 * k], 14.0, [255, 120, 100, 255], TextAlign::Left); }
    }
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
            self.hud(&mut hud, rects[i], v, &views[i].0, views[i].1);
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
        s["views"] = serde_json::json!(self.views.iter().map(|v| serde_json::json!({"seat": v.seat, "yaw": v.yaw, "pitch": v.pitch,
            "hover": v.hover.map(|i| self.world.cockpit.switches[i].id.clone()), "outside": v.outside})).collect::<Vec<_>>());
        Some(s.to_string())
    }

    fn command(&mut self, cmd: &str) -> Result<String, String> {
        let parts: Vec<&str> = cmd.split_whitespace().collect();
        let seat_of = |s: &str| match s { "pilot" => Ok(Seat::Pilot), "gunner" => Ok(Seat::Gunner), _ => Err(format!("seat {s}: pilot or gunner")) };
        match parts.as_slice() {
            ["help"] => Ok("press SEAT SWITCH | back SEAT SWITCH | fly POWER_STICK CYCLIC_X CYCLIC_Y PEDALS SECONDS | look VIEW YAW_DEG PITCH_DEG | tads AZ_DEG EL_DEG | tads target | lock | fire on/off | slew X Y | outside VIEW | seat VIEW SEAT | menu [down|pick|back] | restart | hot".into()),
            ["press" | "back", seat, id] => {
                let seat = seat_of(seat)?;
                let i = self.world.cockpit.find(seat, id).ok_or(format!("no switch {id} in the {seat:?} seat"))?;
                let mut input = [SeatInput::default(); 2];
                if parts[0] == "press" { input[seat.index()].press = Some(i); } else { input[seat.index()].back = Some(i); }
                self.world.tick(input, &FlyGround(&self.fly));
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
                for _ in 0..(f(seconds)? * TICK_HZ) as usize { self.world.tick(input, &FlyGround(&self.fly)); if self.world.tick % 2 == 0 { self.fly.ticks += 1; } self.events(); }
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
            // Hold inputs of the gunner for a while: fire, lock, slew (degrees a second).
            ["lock"] => { let mut i = [SeatInput::default(); 2]; i[1].lock = true; self.world.tick(i, &FlyGround(&self.fly)); Ok(format!("{:?}", self.world.track)) }
            ["fire", on] => { self.script.fire = *on == "on"; Ok("ok".into()) }
            ["slew", x, y] => {
                let f = |s: &str| s.parse::<f32>().map_err(|_| format!("slew: {s} is not a number"));
                self.script.slew = Vec2::new(f(x)?, f(y)?);
                Ok("ok".into())
            }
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
        Vision::Nvg => render::ViewLook { exposure: 1.5, saturation: 0.0, grain: 0.45, tint: [0.32, 1.0, 0.42], contrast: 1.35 },
        Vision::Flir => render::ViewLook { exposure: 1.15, saturation: 0.0, grain: 0.16, tint: [0.96, 0.98, 1.0], contrast: 1.12 },
        // The same picture turned round: warm things black.
        Vision::FlirBlack => render::ViewLook { exposure: 1.15, saturation: 0.0, grain: 0.16, tint: [0.96, 0.98, 1.0], contrast: -1.05 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rotorwash::flight::{Body, Flat};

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
    fn a_waypoint_behind_points_the_way_to_turn() {
        let mut w = World::on_flat(0.0);
        let at = w.plan.waypoints[0].pos;
        w.progress.waypoint = 0;
        // Behind the right shoulder and a little above.
        let eye = at + Vec3::new(-30.0, 10.0, -200.0);
        let mut list = HudDrawList::new([1280, 720]);
        waypoint_marks(&mut list, &w, |_| None, |p| { let d = p - eye; Vec3::new(d.x, d.y, -d.z) }, eye, [640.0, 360.0], [400.0, 200.0], 1.0, None, [0.0, 0.0, 1280.0, 720.0]);
        let tip = list.vertices[0].position;
        assert!(tip[0] > 1000.0 && (tip[1] - 360.0).abs() < 40.0, "{tip:?}");
        assert!(list.text[0].text.contains("KM"));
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
