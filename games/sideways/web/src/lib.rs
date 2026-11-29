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
#[path = "../../app/src/plant_species.rs"]
mod plant_species;
#[path = "../../app/src/car_look.rs"]
mod car_look;
#[path = "../../app/src/chase_camera.rs"]
mod chase_camera;
#[path = "../../app/src/exhaust_fx.rs"]
mod exhaust_fx;
#[path = "../../app/src/race_hud.rs"]
mod hud;
#[path = "../../app/src/driving_controls.rs"]
mod driving_controls;
mod controls;
mod scene;
mod sound;
#[path = "../../app/src/wheel_effects.rs"]
mod wheel_effects;

use scene::{CarPose, ForestMode, GrassMode, SceneAssets, Wheel};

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

struct Driving {
    race: Race,
    timings: Timings,
    seats: usize,
    wheels: wheel_effects::WheelEffects,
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
    fn new(seats: usize, seed: u64) -> Result<Self, String> {
        let settings = Settings {
            bots: seats,
            rivals: usize::from(seats == 1),
            stage_km: 1.0,
            weather: Some("clear".to_owned()),
            ..Default::default()
        };
        let race = Race::with_scenery(seed, settings, Cars::parse(DEFAULT_CARS)?);
        let current: Vec<_> = (0..race.players.len()).map(|i| pose(&race, i)).collect();
        let mut wheels = wheel_effects::WheelEffects::new(seed);
        let mut exhaust = exhaust_fx::ExhaustFx::new(seed);
        wheels.step(&race);
        exhaust.step(&race);
        Ok(Self {
            race,
            timings: Timings::default(),
            seats,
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
        for (i, slot) in inputs.iter_mut().enumerate().take(self.seats) {
            let input = controls.get(i).copied().unwrap_or_default();
            let keyboard = app::seat_device(i).map(|d| d.is_keys());
            *slot = Some(driver(input, keyboard));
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
            self.reset_view();
        }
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
    driving: Driving,
    assets: SceneAssets,
    grass: GrassMode,
    forest: ForestMode,
    built: Option<(u32, scene::Built)>,
    sound: Option<sound::Sound>,
    names: Vec<String>,
    menu: Option<(usize, app::ui::Menu)>,
    back: bool,
}

impl Game for RallyGame {
    fn local_players(&self) -> usize {
        self.driving.seats
    }
    fn takes_joins(&self) -> bool {
        self.driving.race.players.get(self.driving.seats).is_some_and(|p| p.rival)
    }

    fn player_joins(&mut self, name: Option<&str>, _color: Option<[f32; 3]>) -> bool {
        if !self.takes_joins() {
            return false;
        }
        // The solo rival already has a body, render pose and audio voice.
        let driving = &mut self.driving;
        let player = &mut driving.race.players[driving.seats];
        player.rival = false;
        player.name = name.unwrap_or("Player 2").to_owned();
        driving.seats += 1;
        driving.race.settings.bots = driving.seats;
        driving.race.settings.rivals -= 1;
        true
    }

    fn split(&self) -> SplitLayout {
        SplitLayout::SideBySide
    }
    fn mouse_capture(&self) -> Option<bool> {
        Some(false)
    }
    fn players_named(&mut self, players: &[(String, Option<[f32; 3]>)]) {
        self.names = players.iter().map(|p| p.0.clone()).collect();
    }
    fn tick(&mut self, controls: &[Controls]) {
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
                        self.driving.next_stage();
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
        } else {
            self.driving.tick(controls);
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
    fn gpu_reset(&mut self) {
        self.built = None;
    }
    fn state(&self) -> Option<String> {
        let race = &self.driving.race;
        let cars: Vec<_> = race.players.iter().enumerate().map(|(i,p)| json!({
            "pos": p.car.pose(&race.phys).translation.to_array(), "speed": p.car.linvel(&race.phys).length() * 3.6,
            "steer":p.car.steer_input, "gear":p.car.gear, "along":p.along,"model":GRID[i%GRID.len()],"rival":p.rival,
            "finished":p.finished,"penalty":p.penalty
        })).collect();
        Some(json!({"game":"sideways","tick":race.frame,"phase":race.phase,"clock":race.clock,"round":race.round,
            "seats":self.driving.seats,"finish":race.stage.finish,"paused":self.menu.is_some(),"cars":cars}).to_string())
    }
    fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        let d = &mut self.driving;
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
        let couch: Vec<_> = (0..d.seats).map(app::seat_couch).collect();
        let order = app::couch_order(&couch);
        let cameras = d.cameras(&poses, &order, alpha);
        let light = Lighting {
            time: (d.race.frame.saturating_sub(1) as f64 + f64::from(alpha)) as f32 / HZ,
            taa: 1.0,
            ..Default::default()
        };
        let stage_changed = self.built.as_ref().is_none_or(|(r, _)| *r != d.race.round);
        if stage_changed {
            self.built = Some((d.race.round, scene::build(&d.race, &self.assets, &poses, self.grass, self.forest)?));
        }
        let (_, built) = self
            .built
            .as_mut()
            .expect("the current stage has been built");
        if stage_changed || frame.renderer().is_none() {
            frame.set_scene(&built.scene, &light);
            #[cfg(target_arch = "wasm32")]
            if let GrassMode::Windswept { contact } = self.grass
                && let Some(field) = &built.scene.meadow
                && let Some(renderer) = frame.renderer()
            {
                app::web::log(&format!(
                    "Sideways stage: grass=windswept radius_m={} contact_requested={} contact_strength={:.3} contact_sun={}",
                    field.radius, if contact { "on" } else { "off" },
                    renderer.meadow_contact_ao_strength(), renderer.meadow_contact_sun_enabled()
                ));
            }
        }
        let gpu = frame.gpu;
        let renderer = frame.renderer_mut().expect("uploaded scene has a renderer");
        built.update_cars(&poses, renderer, gpu)?;
        renderer.set_exhaust(gpu, &d.exhaust.sprites())?;
        d.wheels.upload(gpu, renderer, f64::from(alpha))?;
        let rects: Vec<_> = frame
            .rects(order.len())
            .iter()
            .map(|r| r.map(|v| v as u32))
            .collect();
        let mut hud = hud::build(&d.race, &order, &rects, &self.names, false, frame.size);
        if let Some((seat, menu)) = &self.menu {
            let devices: Vec<_> = (0..d.seats).map(app::seat_device).collect();
            controls::menu(&mut hud, *seat, menu.focus, &devices, app::host_takes_back());
        } else if d.race.phase == "countdown" {
            for (&seat, &rect) in order.iter().zip(&rects) {
                let device = app::seat_device(seat);
                let can_join = controls::can_join(d.seats, device);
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

/// Load in the same shell and GPU device as the room or another built-in game.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub async fn load(players: usize, seed: u64) -> Result<(app::Config, Box<dyn Game>), String> {
    render::clear_game_hooks();
    let grass = GrassMode::from_query(
        app::web::query_param("grass").as_deref(), app::web::query_param("grassContact").as_deref(),
    );
    let forest = ForestMode::from_query(app::web::query_param("forest").as_deref());
    let assets = SceneAssets::load(grass, forest).await?;
    app::web::progress(Some(0.8), "Building the rally stage");
    app::web::yield_to_browser().await;
    // Pin vegetation experiments to the same route and placement for comparisons.
    let stage_seed = if matches!(grass, GrassMode::Tufts) && forest == ForestMode::Reference { seed } else { 4242 };
    let driving = Driving::new(players.clamp(1, 4), stage_seed)?;
    let sound = match sound::Sound::new(&driving.race) {
        Ok(sound) => Some(sound),
        Err(error) => {
            app::web::log(&format!("Sideways audio: {error}"));
            None
        }
    };
    let game = RallyGame {
        driving,
        assets,
        grass,
        forest,
        built: None,
        sound,
        names: Vec::new(),
        menu: None,
        back: false,
    };
    let config = app::Config {
        title: "Sideways".into(),
        // Keep the HUD at the Retina canvas resolution while limiting the
        // dense vegetation pass. The browser's explicit render height wins.
        max_render_height: if matches!(grass, GrassMode::Windswept { .. })
            && app::graphics::chosen() != Some(app::graphics::Level::High)
        { Some(1080) } else { None },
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
