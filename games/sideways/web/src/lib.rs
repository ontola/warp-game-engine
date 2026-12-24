//! The rally race hosted by Warp's Game Room shell, sharing one renderer and input system.
use app::{Buttons, Controls, Draw, Frame, Game};
use glam::{Quat, Vec3};
use kern::Timings;
use render::{Camera, Lighting, SplitLayout};
use serde_json::json;
use sideways::race::{Control, Race, Settings};
use sideways::spec::{Cars, DEFAULT_CARS, GRID};

#[path = "../../app/src/car_audio.rs"]
mod car_audio;
#[path = "../../app/src/car_look.rs"]
mod car_look;
#[path = "../../app/src/card_trees.rs"]
mod card_trees;
#[path = "../../app/src/chase_camera.rs"]
mod chase_camera;
mod controls;
pub mod ahead;
#[path = "../../app/src/driving_controls.rs"]
mod driving_controls;
#[path = "../../app/src/exhaust_fx.rs"]
mod exhaust_fx;
#[path = "../../app/src/race_hud.rs"]
mod hud;
#[path = "../../app/src/plant_species.rs"]
mod plant_species;
#[path = "../../app/src/roadside_crowds.rs"]
mod roadside_crowds;
#[path = "../../app/src/roadside_hits.rs"]
mod roadside_hits;
mod scene;
mod sound;
#[path = "../../app/src/wheel_effects.rs"]
mod wheel_effects;

use scene::{CarPose, SceneAssets, Wheel};

const HZ: f32 = 120.0;
const COLORS: [[f32; 3]; 4] = [
    [0.35, 0.035, 0.025],
    [0.025, 0.15, 0.45],
    [0.45, 0.28, 0.025],
    [0.03, 0.3, 0.08],
];

fn pose(race: &Race, index: usize) -> CarPose {
    let car = &race.players[index].car;
    let mut result = CarPose {
        pos: Vec3::ZERO,
        rot: Quat::IDENTITY,
        model: car.spec.model.clone(),
        color: Vec3::from_array(COLORS[index % COLORS.len()]),
        ride: car.spec.ride as f32,
        wheels: Vec::with_capacity(4),
    };
    update_pose(&mut result, race, index);
    result
}

fn update_pose(pose: &mut CarPose, race: &Race, seat: usize) {
    let car = &race.players[seat].car;
    let body = car.pose(&race.phys);
    pose.pos = Vec3::from_array(body.translation.to_array());
    pose.rot = Quat::from_array(body.rotation.to_array());
    pose.wheels.clear();
    pose.wheels.extend(car.wheels.iter().map(|w| Wheel {
        anchor: Vec3::from_array(w.anchor.to_array()),
        compression: w.compression as f32,
        steer: w.steer as f32,
        spin: w.spin as f32,
    }));
}

// The simulation wraps wheel spin at 2π, including when reversing.
fn angle_lerp(start: f32, end: f32, alpha: f32) -> f32 {
    start
        + ((end - start + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI)
            * alpha
}

fn blend(previous: &CarPose, current: &CarPose, alpha: f32) -> CarPose {
    let mut out = current.clone();
    // A recovery teleports onto the road. Cut both the body and camera on that tick.
    if previous.pos.distance_squared(current.pos) > 16.0 {
        return out;
    }
    out.pos = previous.pos.lerp(current.pos, alpha);
    out.rot = previous.rot.slerp(current.rot, alpha);
    for (w, old) in out.wheels.iter_mut().zip(&previous.wheels) {
        w.compression = old.compression + (w.compression - old.compression) * alpha;
        w.steer = old.steer + (w.steer - old.steer) * alpha;
        w.spin = angle_lerp(old.spin, w.spin, alpha);
    }
    out
}

fn driver(input: Controls, keyboard: Option<bool>) -> Control {
    let button = |key| i8::from(input.held.has(key));
    let left_right = button(Buttons::RIGHT) - button(Buttons::LEFT);
    let mut throttle = input.triggers[1];
    let mut brake = input.triggers[0];
    let mut steer = input.mv[0];
    if keyboard != Some(false) {
        throttle = throttle.max(f32::from(u8::from(
            input.mv[1] > 0.0 || input.held.has(Buttons::UP),
        )));
        brake = brake.max(f32::from(u8::from(
            input.mv[1] < 0.0 || input.held.has(Buttons::DOWN),
        )));
        steer = if left_right != 0 {
            f32::from(left_right)
        } else if keyboard == Some(true) && steer != 0.0 {
            steer.signum()
        } else {
            steer
        };
    }
    Control {
        throttle: f64::from(throttle),
        brake: f64::from(brake),
        steer: f64::from(steer),
        handbrake: f64::from(button(Buttons::SOUTH)),
        shift: i8::from(input.pressed.has(Buttons::RIGHT_SHOULDER))
            - i8::from(input.pressed.has(Buttons::LEFT_SHOULDER)),
        recover: input.pressed.has(Buttons::WEST),
    }
    .sanitized()
}

/// The trees the scene leaves out (card_trees::kept, as native's tree count)
/// lose their trunk colliders too: no crashing into a tree that isn't drawn.
fn thin_trees(race: &mut Race) {
    let Some(scenery) = race.scenery.as_ref() else {
        return;
    };
    let sources: Vec<_> = scenery
        .trees
        .iter()
        .map(|t| sideways::physics::TreeColliderSource {
            root: [t.pos.0, t.pos.1, t.pos.2],
            scale: [t.scale, t.scale_y],
        })
        .collect();
    let enabled: Vec<_> = sources
        .iter()
        .map(|s| card_trees::kept(card_trees::DEFAULT_DENSITY, s.root))
        .collect();
    let result = sideways::physics::TreeColliderBaseline::capture(&race.phys, &sources)
        .and_then(|baseline| baseline.apply(&mut race.phys, 1.0, &enabled));
    if let Err(error) = result {
        eprintln!("Sideways: tree colliders kept as built: {error}");
    }
}

struct Driving {
    race: Race,
    timings: Timings,
    seats: usize,
    /// The players' cars (Race.players indices) in controls order: the
    /// first `seats` until someone leaves, whose car the rally AI then
    /// drives to the finish (Joep: a player leaving never restarts).
    humans: Vec<usize>,
    wheels: wheel_effects::WheelEffects,
    traffic: roadside_hits::Traffic,
    exhaust: exhaust_fx::ExhaustFx,
    previous: Vec<CarPose>,
    current: Vec<CarPose>,
    yaw: [f32; 4],
    previous_yaw: [f32; 4],
    orbit: [bool; 4],
    far: [bool; 4],
    rest: [chase_camera::RestAnchor; 4],
}

impl Driving {
    #[cfg(test)]
    fn new(seats: usize, seed: u64) -> Result<Self, String> { kern::slowly::at_once(Self::slowly(seats, seed)) }

    /// With pauses (`kern::slowly`).
    async fn slowly(seats: usize, seed: u64) -> Result<Self, String> {
        let settings = Settings {
            bots: seats,
            rivals: usize::from(seats == 1),
            stage_km: 1.0,
            shuffle_seasons: true,
            weather: Some("clear".to_owned()),
            ..Default::default()
        };
        let mut race = Race::with_scenery_slowly(seed, settings, Cars::parse(DEFAULT_CARS)?).await;
        thin_trees(&mut race);
        let current: Vec<_> = (0..race.players.len()).map(|i| pose(&race, i)).collect();
        let mut wheels = wheel_effects::WheelEffects::new(seed);
        let mut exhaust = exhaust_fx::ExhaustFx::new(seed);
        wheels.step(&race);
        exhaust.step(&race);
        Ok(Self {
            traffic: roadside_hits::Traffic::new(&race),
            race,
            timings: Timings::default(),
            seats,
            humans: (0..seats).collect(),
            wheels,
            exhaust,
            previous: current.clone(),
            current,
            yaw: [0.0; 4],
            previous_yaw: [0.0; 4],
            orbit: [false; 4],
            far: [false; 4],
            rest: Default::default(),
        })
    }

    fn tick(&mut self, controls: &[Controls]) {
        let mut inputs = [None; 4];
        self.previous_yaw = self.yaw;
        for (seat, &i) in self.humans.iter().enumerate() {
            let input = controls.get(seat).copied().unwrap_or_default();
            let keyboard = app::seat_device(seat).map(|d| d.is_keys());
            inputs[i] = Some(driver(input, keyboard));
            self.yaw[i] = chase_camera::orbit(self.yaw[i], input.aim, 1.0 / HZ, &mut self.orbit[i]);
            if input.pressed.has(Buttons::NORTH | Buttons::RIGHT_STICK) {
                self.far[i] = !self.far[i];
            }
        }
        let round = self.race.round;
        self.race
            .step_with_inputs(&mut self.timings, &inputs[..self.seats]);
        self.wheels.step(&self.race);
        self.exhaust.step(&self.race);
        std::mem::swap(&mut self.previous, &mut self.current);
        for (i, pose) in self.current.iter_mut().enumerate() {
            update_pose(pose, &self.race, i);
        }
        if round != self.race.round {
            thin_trees(&mut self.race);
            self.reset_view();
        }
    }

    /// The player in controls slot `seat` left: their car drives on under
    /// the rally AI (no input is Race::drive's bot) with their name, their
    /// view closes and the stage goes on. The last player stays (the host
    /// ends the game then). `names` by car, as the HUD had them.
    fn leave(&mut self, seat: usize, names: &[String]) -> bool {
        if seat >= self.humans.len() || self.humans.len() == 1 {
            return false;
        }
        for (i, name) in names.iter().enumerate() {
            if let Some(p) = self.race.players.get_mut(i) {
                p.name.clone_from(name);
            }
        }
        self.humans.remove(seat);
        true
    }

    fn reset_view(&mut self) {
        self.previous.clone_from(&self.current);
        self.rest = Default::default();
        self.yaw = [0.0; 4];
        self.previous_yaw = self.yaw;
        self.orbit = [false; 4];
    }

    fn next_stage(&mut self) {
        self.race.new_stage(&mut self.timings);
        thin_trees(&mut self.race);
        self.wheels.step(&self.race);
        self.exhaust.step(&self.race);
        self.current = (0..self.race.players.len())
            .map(|i| pose(&self.race, i))
            .collect();
        self.reset_view();
    }

    fn cameras(&mut self, poses: &[CarPose], order: &[usize], alpha: f32) -> Vec<Camera> {
        order
            .iter()
            .map(|&i| {
                let car = &self.race.players[i].car;
                let (pos, heading) = self.rest[i].sample(
                    poses[i].pos,
                    poses[i].rot,
                    Vec3::from_array(car.linvel(&self.race.phys).to_array()),
                    Vec3::from_array(car.angvel(&self.race.phys).to_array()),
                );
                chase_camera::camera(
                    &self.race.stage,
                    pos,
                    heading,
                    angle_lerp(self.previous_yaw[i], self.yaw[i], alpha),
                    self.far[i],
                )
            })
            .collect()
    }
}

struct RallyGame {
    /// None only while it is dropped (see [`SPARE`]).
    driving: Option<Driving>,
    seed: u64,
    /// Whether the race moved (a tick or a join): an untouched game hands
    /// its race and stage to the next load with the same seed.
    touched: bool,
    assets: SceneAssets,
    built: Option<(u32, scene::Built)>,
    sound: Option<sound::Sound>,
    names: Vec<String>,
    menu: Option<(usize, app::ui::Menu)>,
    back: bool,
    /// Drawn frames in a row that came quickly, for [`COUNTDOWN_SMOOTH`];
    /// None until the first draw (headless runs never hold the start).
    smooth: Option<u32>,
}

/// The start lights only count down once the stage has drawn this many
/// quick frames: in the browser the first frames of a stage compile
/// shaders for seconds, and the countdown ran out behind them so the
/// bots seemed to have a head start (Joep, Zen on an M1).
const COUNTDOWN_SMOOTH: u32 = 20;
const SMOOTH_DT: f32 = 0.1;

impl RallyGame {
    fn d(&self) -> &Driving {
        self.driving
            .as_ref()
            .expect("the race lives until the game is dropped")
    }
    fn dm(&mut self) -> &mut Driving {
        self.driving
            .as_mut()
            .expect("the race lives until the game is dropped")
    }
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
thread_local! {
    /// A race and first stage generated for (seats, seed) by a game that
    /// was only drawn, never ticked: the page prepares a same-seed copy
    /// for a stand-in frame and then the game itself, and generating the
    /// race (about 300 ms on a Mac, all on the page's one thread) once
    /// instead of twice keeps the room moving (Joep: never freeze).
    static SPARE: std::cell::RefCell<Option<(usize, u64, Driving, Option<(u32, scene::Built)>)>> = const { std::cell::RefCell::new(None) };
}

impl Drop for RallyGame {
    fn drop(&mut self) {
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        if !self.touched {
            if let Some(mut driving) = self.driving.take() {
                driving.reset_view();
                let built = self.built.take();
                SPARE.with(|s| *s.borrow_mut() = Some((driving.seats, self.seed, driving, built)));
            }
        }
    }
}

impl Game for RallyGame {
    fn local_players(&self) -> usize {
        self.d().humans.len()
    }
    fn takes_joins(&self) -> bool {
        let d = self.d();
        d.humans.len() == d.seats && d.race.players.get(d.seats).is_some_and(|p| p.rival)
    }

    fn player_leaves(&mut self, seat: usize) -> bool {
        let names = std::mem::take(&mut self.names);
        let left = self.dm().leave(seat, &names);
        self.names = names;
        if !left {
            return false;
        }
        if self.menu.as_ref().is_some_and(|(s, _)| *s >= seat) {
            self.menu = None;
        }
        self.touched = true;
        true
    }

    fn join_player(&mut self, name: Option<&str>, _color: Option<[f32; 3]>) -> app::session::JoinResult {
        if !self.takes_joins() {
            return app::session::JoinResult::Rejected;
        }
        // The solo rival already has a body, render pose and audio voice.
        self.touched = true;
        let driving = self.dm();
        let player = &mut driving.race.players[driving.seats];
        player.rival = false;
        player.name = name.unwrap_or("Player 2").to_owned();
        driving.humans.push(driving.seats);
        driving.seats += 1;
        driving.race.settings.bots = driving.seats;
        driving.race.settings.rivals -= 1;
        app::session::JoinResult::Joined
    }

    fn split(&self) -> SplitLayout {
        SplitLayout::SideBySide
    }
    fn mouse_capture(&self) -> Option<bool> {
        Some(false)
    }
    fn players_named(&mut self, players: &[(String, Option<[f32; 3]>)]) {
        // By car (Race.players index), as race_hud reads them.
        let humans = &self.d().humans;
        let mut names: Vec<String> = self.d().race.players.iter().map(|p| p.name.clone()).collect();
        for (seat, (name, _)) in players.iter().enumerate() {
            if let Some(slot) = humans.get(seat).and_then(|&i| names.get_mut(i)) {
                slot.clone_from(name);
            }
        }
        self.names = names;
    }
    fn tick(&mut self, controls: &[Controls]) {
        self.touched = true;
        if let Some((seat, menu)) = &mut self.menu {
            let input = controls.get(*seat).copied().unwrap_or_default();
            match menu.update(
                &input,
                if app::host_takes_back() { 3 } else { 2 },
                1,
                1.0 / HZ,
            ) {
                app::ui::MenuEvent::Select(i) => {
                    if i == 1 {
                        self.dm().next_stage();
                        self.smooth = self.smooth.map(|_| 0);
                    }
                    if i == 2 {
                        self.back = true;
                    }
                    self.menu = None;
                }
                app::ui::MenuEvent::Back => self.menu = None,
                _ => (),
            }
        } else if let Some(seat) = controls.iter().position(|c| c.pressed.has(Buttons::START)) {
            self.menu = Some((seat, Default::default()));
        } else if self.d().race.phase == "countdown"
            && self.smooth.is_some_and(|n| n < COUNTDOWN_SMOOTH)
        {
            // Hold the lights until the stage draws smoothly.
        } else {
            let round = self.d().race.round;
            let d = self.driving.as_mut().expect("driving");
            d.tick(controls);
            if let Some((_, built)) = self.built.as_mut().filter(|(stage, _)| *stage == d.race.round) {
                d.traffic.advance(&d.race, &mut built.posts, &mut built.audience);
            } else {
                d.traffic.step(&d.race);
            }
            if round != self.d().race.round && self.smooth.is_some() {
                self.smooth = Some(0);
            }
        }
    }
    fn escape(&mut self) -> bool {
        self.menu = if self.menu.is_some() {
            None
        } else {
            Some((0, Default::default()))
        };
        true
    }
    fn take_back(&mut self) -> bool {
        std::mem::take(&mut self.back)
    }
    fn first_scene(&self) -> Option<(&render::Scene, Lighting)> {
        let (round, built) = self.built.as_ref()?;
        (*round == self.d().race.round).then(|| (&built.scene, stage_light(self.d().race.frame.saturating_sub(1) as f64 / f64::from(HZ), &self.d().race.stage)))
    }
    fn gpu_reset(&mut self) {
        self.built = None;
    }
    fn state(&self) -> Option<String> {
        let race = &self.d().race;
        let cars: Vec<_> = race.players.iter().enumerate().map(|(i,p)| json!({
            "pos": p.car.pose(&race.phys).translation.to_array(), "speed": p.car.linvel(&race.phys).length() * 3.6,
            "steer":p.car.steer_input, "gear":p.car.gear, "along":p.along,"model":GRID[i%GRID.len()],"rival":p.rival,
            "finished":p.finished,"penalty":p.penalty
        })).collect();
        Some(json!({"game":"sideways","tick":race.frame,"phase":race.phase,"clock":race.clock,"round":race.round,
            "seed":self.seed,"route":race.stage.noise_seed,"season":race.stage.vegetation.season,
            "crowds":self.built.as_ref().map(|(_, b)| roadside_crowds::metadata(&b.scene)),
            "seats":self.d().humans.len(),"finish":race.stage.finish,"paused":self.menu.is_some(),"cars":cars}).to_string())
    }
    fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        let d = self
            .driving
            .as_mut()
            .expect("the race lives until the game is dropped");
        let alpha = if self.menu.is_some() {
            1.0
        } else {
            frame.alpha.clamp(0.0, 1.0)
        };
        let poses: Vec<_> = d
            .previous
            .iter()
            .zip(&d.current)
            .map(|(a, b)| blend(a, b, alpha))
            .collect();
        let couch: Vec<_> = (0..d.humans.len()).map(app::seat_couch).collect();
        let seats_order = app::couch_order(&couch);
        let order: Vec<usize> = seats_order.iter().map(|&s| d.humans[s]).collect();
        let cameras = d.cameras(&poses, &order, alpha);
        let seconds = (d.race.frame.saturating_sub(1) as f64 + f64::from(alpha)) / f64::from(HZ);
        let light = stage_light(seconds, &d.race.stage);
        let stage_changed = self.built.as_ref().is_none_or(|(r, _)| *r != d.race.round);
        self.smooth = Some(if stage_changed || frame.dt > SMOOTH_DT {
            0
        } else {
            self.smooth.unwrap_or(0).saturating_add(1)
        });
        if stage_changed {
            self.built = Some((d.race.round, scene::build(&d.race, &self.assets, &poses)?));
        }
        let (_, built) = self
            .built
            .as_mut()
            .expect("the current stage has been built");
        let upload = stage_changed || frame.renderer().is_none();
        if upload {
            frame.set_scene(&built.scene, &light);
        }
        let gpu = frame.gpu;
        let renderer = frame.renderer_mut().expect("uploaded scene has a renderer");
        if upload {
            built.audience.prepare(&built.scene, gpu, renderer)?;
        }
        built.posts.draw(&mut built.scene, gpu, renderer, alpha)?;
        built.audience.animate_at(gpu, renderer, light.time, poses.iter().map(|p| p.pos), alpha)?;
        renderer.set_wind(gpu, &render::wind::WindState {
            time_seconds: seconds,
            strength: 0.3,
            ..Default::default()
        })?;
        built.update_cars(&d.race, &poses, seconds, renderer, gpu)?;
        renderer.set_exhaust(gpu, &d.exhaust.sprites())?;
        d.wheels.upload(gpu, renderer, f64::from(alpha))?;
        let rects: Vec<_> = frame
            .rects(order.len())
            .iter()
            .map(|r| r.map(|v| v as u32))
            .collect();
        let seat_devices: Vec<_> = (0..d.race.players.len()).map(|i| app::seat_device(i).unwrap_or(app::Device::Pad(i as u32))).collect();
        let mut hud = hud::build(&d.race, &order, &rects, &self.names, &seat_devices, false, frame.size);
        if let Some((seat, menu)) = &self.menu {
            let devices: Vec<_> = (0..d.humans.len()).map(app::seat_device).collect();
            controls::menu(
                &mut hud,
                *seat,
                menu.focus,
                &devices,
                app::host_takes_back(),
            );
        } else if d.race.phase == "countdown" {
            for (&seat, &rect) in seats_order.iter().zip(&rects) {
                let device = app::seat_device(seat);
                let can_join = controls::can_join(d.humans.len(), device) && d.humans.len() == d.seats;
                controls::grid_hint(&mut hud, rect, seat, device, can_join);
            }
        }
        if let Some(sound) = &mut self.sound {
            sound.update(&d.race, &cameras, frame.dt, self.menu.is_some());
        }
        Ok(Draw {
            cameras,
            light,
            hud,
        })
    }
}

fn stage_light(seconds: f64, stage: &sideways::stage::Stage) -> Lighting {
    Lighting { time: seconds as f32, snow: stage.vegetation.ground_snow(), taa: 1.0, ..Default::default() }
}

/// Load in the same shell and GPU device as the room or another built-in game.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub async fn load(players: usize, seed: u64) -> Result<(app::Config, Box<dyn Game>), String> {
    render::clear_game_hooks();
    let t = web_time::Instant::now();
    let assets = SceneAssets::load().await?;
    app::web::progress(Some(0.8), "Building the rally stage");
    app::web::yield_to_browser().await;
    let t_race = web_time::Instant::now();
    let seats = players.clamp(1, 4);
    let spare = SPARE
        .with(|s| s.borrow_mut().take())
        .filter(|(n, s, _, _)| *n == seats && *s == seed);
    #[cfg(target_arch = "wasm32")]
    let ahead = spare.is_none().then(|| ahead::Ahead::start(&assets, seats, seed));
    let (driving, spare_built) = match spare {
        Some((_, _, driving, built)) => (driving, built),
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        None => (app::paced(Driving::slowly(seats, seed)).await?, None),
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        None => (Driving::slowly(seats, seed).await?, None),
    };
    // Which step of loading holds the page (Joep: the room never freezes).
    app::web::log(&format!(
        "Sideways: assets {:.0} ms, race {:.0} ms{}",
        (t_race - t).as_secs_f32() * 1000.0,
        t_race.elapsed().as_secs_f32() * 1000.0,
        if spare_built.is_some() {
            " (race and stage from the prepared copy)"
        } else {
            ""
        }
    ));
    let sound = match sound::Sound::new(&driving.race) {
        Ok(sound) => Some(sound),
        Err(error) => {
            app::web::log(&format!("Sideways audio: {error}"));
            None
        }
    };
    // The first stage now, a step at a time (the page draws between): its
    // first frame then only uploads it. Prepared ahead, the room keeps
    // moving (Joep: never freeze).
    app::web::yield_to_browser().await;
    let poses: Vec<_> = driving.current.clone();
    let built = match spare_built.filter(|(round, _)| *round == driving.race.round) {
        Some(built) => Some(built),
        None => {
            #[cfg(target_arch = "wasm32")]
            if let Some(ahead) = ahead { app::paced(ahead.finish()).await; }
            let built = scene::build_async(&driving.race, &assets, &poses).await;
            render::precook::forget("sideways/");
            Some((driving.race.round, built?))
        }
    };
    let game = RallyGame {
        driving: Some(driving),
        seed,
        touched: false,
        assets,
        built,
        sound,
        names: Vec::new(),
        menu: None,
        back: false,
        smooth: None,
    };
    let config = app::Config {
        title: "Sideways".into(),
        tick_hz: HZ,
        keyboard: true,
        pointer: false,
        ..Default::default()
    };
    Ok((config, Box::new(game)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meadow_pressure_uses_interpolated_bodies_including_the_solo_rival() {
        let d = Driving::new(1, 73).unwrap();
        let mut poses = d.current.clone();
        poses[1].pos += Vec3::X * 0.75;
        poses[1] = blend(&d.previous[1], &poses[1], 0.5);
        let contacts = scene::meadow_footprints(&d.race, &poses);
        assert_eq!(contacts.len(), 2);
        assert!(d.race.players[1].rival);
        let rival = &d.race.players[1].car.spec;
        let (center, _, _) = rival.ground_footprint(d.current[1].pos, d.current[1].rot);
        assert!((contacts[1].center.x - center.x - 0.375).abs() < 0.001);
    }

    #[test]
    fn shell_input_matches_native_race_on_both_seats() {
        let mut driving = Driving::new(2, 73).unwrap();
        let mut native = Race::new(
            73,
            driving.race.settings.clone(),
            Cars::parse(DEFAULT_CARS).unwrap(),
        );
        let shell = [
            Controls {
                triggers: [0.0, 1.0],
                ..Default::default()
            },
            Controls {
                triggers: [0.12, 0.0],
                ..Default::default()
            },
        ];
        let native_inputs = [
            Some(Control {
                throttle: 1.0,
                ..Control::default()
            }),
            Some(Control {
                brake: 0.12,
                ..Control::default()
            }),
        ];
        let mut times = Timings::default();
        for tick in 1..=720 {
            driving.tick(&shell);
            native.step_with_inputs(&mut times, &native_inputs);
            if tick % 120 == 0 {
                assert_eq!(kern::digest_of(&driving.race), kern::digest_of(&native));
            }
        }
        let speed = |index: usize| {
            driving.race.players[index]
                .car
                .linvel(&driving.race.phys)
                .length()
                * 3.6
        };
        assert!(speed(0) > 15.0 && speed(1) < 2.0);
        let a = &driving.previous[0];
        let b = &driving.current[0];
        let between = blend(a, b, 0.5);
        assert!(
            a.pos.distance(b.pos) > 0.01 && between.pos.distance(a.pos.lerp(b.pos, 0.5)) < 1e-4
        );
        assert!((angle_lerp(6.25, 0.05, 0.5) - std::f32::consts::TAU).abs() < 0.02);
    }

    #[test]
    fn a_player_leaving_hands_their_car_to_the_ai_and_the_next_seat_moves_up() {
        let mut driving = Driving::new(2, 7).unwrap();
        let names = vec!["Ada".to_owned(), "Bo".to_owned()];
        assert!(!driving.leave(2, &names));
        assert!(driving.leave(0, &names));
        assert_eq!(driving.humans, [1]);
        assert_eq!(driving.race.players[0].name, "Ada");
        assert!(!driving.leave(0, &names), "the last player stays");
        // Seat 0's input now drives car 1; car 0 is the AI's.
        let full = Controls { triggers: [0.0, 1.0], ..Default::default() };
        for _ in 0..(sideways::race::COUNTDOWN as f32 * HZ) as usize + 240 {
            driving.tick(&[full]);
        }
        let speed = |i: usize| driving.race.players[i].car.linvel(&driving.race.phys).length();
        assert!(speed(1) > 4.0 && speed(0) > 1.0, "{} {}", speed(0), speed(1));
    }

    #[test]
    fn pedals_and_steering_are_independent() {
        let input = Controls {
            mv: [0.4, 0.9],
            triggers: [0.2, 0.7],
            ..Default::default()
        };
        let analog = driver(input, Some(false));
        assert!((analog.steer - 0.4).abs() < 0.01 && (analog.throttle - 0.7).abs() < 0.01);
        assert!((analog.brake - 0.2).abs() < 0.01);
        let keys = driver(input, Some(true));
        assert_eq!((keys.steer, keys.throttle), (1.0, 1.0));
    }
}
