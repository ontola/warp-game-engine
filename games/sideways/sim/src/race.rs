//! Rounds of stages with bots, as main.gd runs them for `--sim`: countdown,
//! racing, recovery when lost or stuck, finish, results, the next stage.
//! Implements `kern::Sim`, so every engine tool works on it.

use kern::slowly;
use crate::ai::RallyAi;
use crate::builder;
use crate::car::{Car, Ground};
use crate::physics::{HZ, Physics};
use crate::spec::{Cars, GRID};
use crate::stage::{RUNOUT, Stage};
use crate::surfaces::{Surface, Surfaces};
use gdcompat::Pcg;
use gdcompat::math::v3;
use kern::{Digest, Sim, Timings};
use rapier3d::glamx::{Pose3, Quat, Vec3};
use serde::Serialize;
use serde_json::{Value, json};

pub const COUNTDOWN: f64 = 3.0;
pub const RESULTS_SECONDS: f64 = 9.0;
pub const FINISH_GRACE: f64 = 40.0;
pub const RECOVER_PENALTY: f64 = 5.0;
pub const GHOST_SECONDS: f64 = 2.0;
pub const WEATHERS: [(&str, f64); 4] = [("clear", 0.0), ("overcast", 0.25), ("mist", 0.45), ("wet", 1.0)];
/// Particle systems per car in src/wheel_fx.gd (dust, debris, spray x 2).
pub const WHEEL_FX_PARTICLES: usize = 6;
const NAMES: [&str; 8] = ["Red", "Blue", "Yellow", "Green", "Purple", "Orange", "Pink", "Grey"];

/// One human seat's input for a single fixed simulation tick. `None` in
/// `step_with_inputs` leaves the existing AI in control; an explicit neutral
/// value must be supplied for a disconnected human seat. Shift/recover are
/// edges, not held buttons. Camera/menu input belongs to the presentation layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, serde::Deserialize)]
pub struct Control {
    pub throttle: f64,
    pub brake: f64,
    pub steer: f64,
    pub handbrake: f64,
    pub shift: i8,
    pub recover: bool,
}

impl Control {
    pub fn sanitized(self) -> Self {
        fn finite(v: f64, min: f64, max: f64) -> f64 { if v.is_finite() { v.clamp(min, max) } else { 0.0 } }
        Self { throttle: finite(self.throttle, 0.0, 1.0), brake: finite(self.brake, 0.0, 1.0),
            steer: finite(self.steer, -1.0, 1.0), handbrake: finite(self.handbrake, 0.0, 1.0),
            shift: self.shift.signum(), recover: self.recover }
    }
}

#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct Settings {
    pub vegetation: crate::vegetation::Vegetation,
    /// Live play only. Replays store the resolved season in vegetation.
    #[serde(skip)]
    pub shuffle_seasons: bool,
    pub stage_km: f64,
    pub rivals: usize,
    pub contact: bool,
    pub weather: Option<String>,
    pub manual: bool,
    pub bots: usize,
    /// Metres along the stage where the cars start (`--at`).
    pub start_at: f64,
    /// The ground stages are laid on; None is Sideways' own noise.
    #[serde(skip)]
    pub land: Option<crate::stage::Land>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { vegetation: Default::default(), shuffle_seasons: false, stage_km: 3.0, rivals: 1, contact: true, weather: None, manual: false, bots: 1, start_at: 0.0, land: None }
    }
}

/// Use a separate stream so changing the season cannot move the route,
/// change the weather draw or affect the AI. Avoid back-to-back duplicates.
fn draw_season(route: Pcg, last: Option<crate::vegetation::Season>) -> crate::vegetation::Season {
    use crate::vegetation::Season::*;
    let choices = [Spring, Summer, Autumn, Winter];
    let mut draw = Pcg::new(route.stream_state() ^ 0x7365_6173_6f6e_7321);
    let count = choices.len() - usize::from(last.is_some());
    choices.into_iter().filter(|&s| Some(s) != last)
        .nth(draw.next_u32() as usize % count).unwrap()
}

/// The season of the first stage of a race with `shuffle_seasons`.
pub fn first_season(seed: u64) -> crate::vegetation::Season { draw_season(Pcg::new(seed), None) }

#[derive(Clone, Debug, Serialize)]
pub struct Player {
    /// Configuration key for the selected vehicle, independent of its body mesh.
    #[serde(skip)]
    pub car_id: &'static str,
    pub name: String,
    pub rival: bool,
    pub car: Car,
    pub ai: RallyAi,
    pub time: f64,
    pub finished: bool,
    pub penalty: f64,
    pub hint: i64,
    pub along: f64,
    pub ghost: f64,
    pub off_road: f64,
    pub off_track: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub stages: u32,
    pub finishes: u32,
    pub shifts: u32,
    pub recoveries: u32,
    pub airtime: f64,
    pub slides: f64,
}

pub struct Race {
    pub stage_origin: Option<(Pcg, Settings, u64)>,
    pub settings: Settings,
    pub rng: Pcg,
    pub cars: Cars,
    pub stage: Stage,
    /// Optional placements retained while building collision, for lightweight clients.
    pub scenery: Option<StageScenery>,
    pub phys: Physics,
    pub surfaces: Surfaces,
    pub weather: &'static str,
    pub players: Vec<Player>,
    pub phase: &'static str,
    pub clock: f64,
    pub results: f64,
    pub first_finish: f64,
    pub round: u32,
    pub frame: u64,
    pub stats: Stats,
    /// One line per event when tracing (finish, recover, new stage).
    pub events: Vec<String>,
}

struct StageGround<'a>(&'a Stage);

impl Ground for StageGround<'_> {
    fn road_surface(&self, p: Vec3, hint: i64) -> (Surface, i64) {
        self.0.surface_near(v3(p.x, p.y, p.z), hint)
    }
    fn water_level(&self, x: f64, z: f64) -> f64 {
        if self.0.rivers.is_empty() { f64::NEG_INFINITY } else { self.0.water_level(x, z) }
    }
}

#[derive(Default)]
pub struct StageScenery {
    /// Captured collision heights and road distances, shared with the renderer.
    pub terrain: Vec<builder::Chunk>,
    pub trees: Vec<builder::Spot>,
    pub rocks: Vec<builder::Spot>,
}

/// Colliders for a whole stage, inserted in the same cell order on every host.
pub fn build_colliders(stage: &Stage) -> (Physics, usize, usize) {
    slowly::at_once(build_colliders_for_scene(stage, None))
}

async fn build_colliders_for_scene(stage: &Stage, mut scenery: Option<&mut StageScenery>) -> (Physics, usize, usize) {
    let mut phys = Physics::new();
    let cells = builder::chunk_cells(stage);
    let mut trees = 0;
    let mut insert = |mut chunk: builder::Chunk| {
        phys.add_chunk(&chunk);
        for tree in &chunk.trees {
            phys.add_trunk(tree);
        }
        trees += chunk.trees.len();
        if let Some(scene) = scenery.as_deref_mut() {
            scene.trees.append(&mut chunk.trees);
            scene.rocks.append(&mut chunk.rocks);
            scene.terrain.push(chunk);
        }
    };
    // Browser workers/SharedArrayBuffer are optional. Build one chunk at a time
    // so browser boot needs neither threading nor a second copy of the terrain.
    #[cfg(target_arch = "wasm32")]
    for &cell in &cells {
        insert(builder::terrain_chunk(stage, cell));
        slowly::pause().await;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(16);
        let mut chunks: Vec<Option<builder::Chunk>> = (0..cells.len()).map(|_| None).collect();
        std::thread::scope(|scope| {
            let batch = cells.len().div_ceil(threads);
            for (group, outputs) in chunks.chunks_mut(batch).enumerate() {
                let input = &cells[group * batch..][..outputs.len()];
                scope.spawn(move || {
                    for (out, &cell) in outputs.iter_mut().zip(input) {
                        *out = Some(builder::terrain_chunk(stage, cell));
                    }
                });
            }
        });
        for chunk in chunks.into_iter().flatten() {
            insert(chunk);
            slowly::pause().await;
        }
    }
    phys.add_road(&builder::road(stage));
    for b in builder::barriers(stage) {
        phys.add_block(&b);
    }
    for landmark in &stage.landmarks {
        phys.add_block(&landmark.collider());
    }
    (phys, cells.len(), trees)
}

impl Race {
    pub fn new(seed: u64, settings: Settings, cars: Cars) -> Race {
        Self::from_stage_stream(Pcg::new(seed), settings, cars, 0, 0)
    }

    pub fn from_stage_stream(rng: Pcg, settings: Settings, cars: Cars, frame: u64, previous_round: u32) -> Race {
        slowly::at_once(Self::init(rng, settings, cars, frame, previous_round, None))
    }

    /// Race with stage placements for a renderer that shares the collision build.
    pub fn with_scenery(seed: u64, settings: Settings, cars: Cars) -> Self {
        slowly::at_once(Self::with_scenery_slowly(seed, settings, cars))
    }

    /// [`Race::with_scenery`] with pauses (`kern::slowly`): the same race.
    pub async fn with_scenery_slowly(seed: u64, settings: Settings, cars: Cars) -> Self {
        Self::init(Pcg::new(seed), settings, cars, 0, 0, Some(StageScenery::default())).await
    }

    async fn init(rng: Pcg, settings: Settings, cars: Cars, frame: u64, previous_round: u32, scenery: Option<StageScenery>) -> Self {
        let empty = Stage::generate(&mut Pcg::new(0), 10.0);
        let mut race = Race {
            settings,
            rng,
            stage_origin: None,
            cars,
            stage: empty,
            scenery,
            phys: Physics::new(),
            surfaces: Surfaces::default(),
            weather: "clear",
            players: vec![],
            phase: "countdown",
            clock: 0.0,
            results: 0.0,
            first_finish: -1.0,
            round: previous_round,
            frame,
            stats: Stats::default(),
            events: vec![],
        };
        race.new_stage_slowly(&mut Timings::default()).await;
        race
    }

    fn event(&mut self, s: String) {
        self.events.push(format!("[{:>6}] {s}", self.frame));
    }

    pub fn new_stage(&mut self, timings: &mut Timings) { slowly::at_once(self.new_stage_slowly(timings)); }

    async fn new_stage_slowly(&mut self, timings: &mut Timings) {
        if self.settings.shuffle_seasons {
            let last = (self.round > 0).then_some(self.settings.vegetation.season);
            self.settings.vegetation.season = draw_season(self.rng, last);
        }
        let mut captured = self.settings.clone();
        captured.shuffle_seasons = false;
        self.stage_origin = Some((self.rng, captured, self.frame));
        self.round += 1;
        self.stats.stages += 1;
        let (w, wet) = WEATHERS[(self.rng.next_u32() % 4) as usize];
        self.weather = match &self.settings.weather {
            Some(f) => WEATHERS.iter().find(|x| x.0 == f).map(|x| x.0).unwrap_or(w),
            None => w,
        };
        let wet = WEATHERS.iter().find(|x| x.0 == self.weather).map(|x| x.1).unwrap_or(wet);
        self.surfaces = Surfaces::with_wetness(&Surfaces::default(), wet);
        let km = self.settings.stage_km;
        let rng = &mut self.rng;
        let land = self.settings.land.clone();
        self.stage = timings.span("layout", || Stage::generate_on(rng, km * 1000.0 + RUNOUT, land));
        self.stage.vegetation = self.settings.vegetation;
        if let Some(land) = &self.settings.land { self.stage.vegetation.land_tint = land.tint; }
        let stage = &self.stage;
        if let Some(scene) = &mut self.scenery {
            scene.terrain.clear();
            scene.trees.clear();
            scene.rocks.clear();
        }
        slowly::pause().await;
        let (started, waited) = (web_time::Instant::now(), slowly::waited());
        let (phys, chunks, trees) = build_colliders_for_scene(stage, self.scenery.as_mut()).await;
        timings.add("colliders", (started.elapsed().saturating_sub(slowly::waited() - waited)).as_nanos());
        slowly::pause().await;
        self.phys = phys;
        let ledges: Vec<String> = (1..self.stage.ledges.len())
            .filter(|&k| self.stage.ledges[k] != 0.0 && self.stage.ledges[k - 1] == 0.0)
            .map(|k| format!("{} m", k as f64 * crate::stage::STEP))
            .collect();
        let streams: Vec<String> = self.stage.rivers.iter().map(|r| format!("{} m {}", r.cross as f64 * crate::stage::STEP, if r.ford { "ford" } else { "bridge" })).collect();
        self.event(format!("stage {}: {:.0} m, {} chunks, {} trees, weather {}, ledges at {}, streams at {}", self.round, self.stage.length, chunks, trees, self.weather, ledges.join(", "), streams.join(", ")));
        // Bots with views, then the rivals.
        let mut roster: Vec<(String, bool)> = (0..self.settings.bots).map(|i| (NAMES[i % 8].to_string(), false)).collect();
        let rivals = if self.settings.rivals == 1 && self.settings.bots >= 2 { 0 } else { self.settings.rivals };
        for r in 0..rivals {
            roster.push((format!("AI {}", r + 1), true));
        }
        self.players.clear();
        for (i, (name, rival)) in roster.into_iter().enumerate() {
            let car_id = GRID[i % GRID.len()];
            let spec = self.cars.get(car_id).expect("car spec");
            let body = self.phys.add_car(&spec, Pose3::IDENTITY, self.settings.contact);
            let mut car = Car::new(spec, body);
            car.manual = self.settings.manual;
            // WheelFx's six GPUParticles3D per car each seed themselves from
            // Godot's global RNG, before the AI is made.
            self.rng.skip(WHEEL_FX_PARTICLES);
            let pace = if rival { self.rng.randf_range(0.86, 0.97) } else { 0.95 };
            let _wobble = self.rng.randf_global(); // RallyAI draws it; keeps the stream in step
            let ai = RallyAi::new(&self.stage, &self.surfaces, pace);
            self.players.push(Player { car_id, name, rival, car, ai, time: 0.0, finished: false, penalty: 0.0, hint: -1, along: 0.0, ghost: 0.0, off_road: 0.0, off_track: 0.0 });
            self.place(i, self.settings.start_at, i);
        }
        self.phase = "countdown";
        self.clock = -COUNTDOWN;
        self.first_finish = -1.0;
        self.results = 0.0;
    }

    fn place(&mut self, i: usize, along: f64, slot: usize) {
        let mut a = along.clamp(4.0, self.stage.finish - 12.0);
        let mut offset = 0.0;
        if self.settings.contact {
            a -= (slot / 2) as f64 * 8.0;
            offset = if slot % 2 == 0 { -1.3 } else { 1.3 };
        }
        let mut pos = self.stage.point_at(a);
        let dir = self.stage.dir_at(a);
        let right = v3(-dir.z, 0.0, dir.x);
        pos += right * offset as f32;
        // Where a stream's valley is cut under the road, the terrain lies far
        // below the road: the car belongs on the road, not in the valley.
        let road = pos.y as f64 - 0.08;
        let ground = self.stage.height(pos.x as f64, pos.z as f64);
        pos.y = (if ground < road - 0.3 { road } else { ground } + 0.36) as f32;
        let rot = Quat::from_rotation_arc(Vec3::NEG_Z, Vec3::new(dir.x, dir.y, dir.z).normalize());
        let pose = Pose3::from_parts(Vec3::new(pos.x, pos.y, pos.z), rot);
        let p = &mut self.players[i];
        p.car.teleport(&mut self.phys, pose);
        p.hint = -1;
        p.along = a;
    }

    fn dry_along(&self, along: f64) -> f64 {
        let mut a = along;
        while a > 4.0 {
            let wet = [-10.0, -5.0, 0.0, 5.0, 10.0].iter().any(|d| {
                let q = self.stage.point_at((a + d).clamp(0.0, self.stage.length));
                let (x, z) = (q.x as f64, q.z as f64);
                self.stage.water_level(x, z) > self.stage.height(x, z) - 0.3
            });
            if !wet {
                return a;
            }
            a -= 4.0;
        }
        a
    }

    fn near_other(&self, i: usize, r: f32) -> bool {
        let me = self.players[i].car.pose(&self.phys).translation;
        self.players.iter().enumerate().any(|(j, o)| j != i && o.car.pose(&self.phys).translation.distance(me) < r)
    }

    fn recover(&mut self, i: usize) {
        self.stats.recoveries += 1;
        let along = self.players[i].along;
        {
            let p = &mut self.players[i];
            p.off_track = 0.0;
            p.off_road = 0.0;
            p.penalty += RECOVER_PENALTY;
        }
        let a = self.dry_along(along - 6.0);
        self.place(i, a, 0);
        if self.settings.contact {
            self.players[i].ghost = GHOST_SECONDS;
            self.phys.set_car_contact(self.players[i].car.body, false);
        }
        self.players[i].ai.stuck = 0.0;
        self.players[i].ai.hint = -1;
        let name = self.players[i].name.clone();
        self.event(format!("recover {name}"));
    }

    fn drive(&mut self, i: usize, dt: f64, input: Option<Control>) {
        let input = input.map(Control::sanitized);
        if input.is_some_and(|c| c.recover) && self.phase == "racing" && !self.players[i].finished {
            self.recover(i);
        }
        let pos = self.players[i].car.pose(&self.phys).translation;
        let loc = self.stage.locate(v3(pos.x, pos.y, pos.z), self.players[i].hint);
        if loc.index >= 0 {
            self.players[i].hint = loc.index;
            self.players[i].along = loc.along;
        }
        let racing = self.phase != "countdown";
        let finished = self.players[i].finished;
        self.players[i].car.hold = !racing || finished;
        if self.players[i].ghost > 0.0 {
            self.players[i].ghost -= dt;
            if self.players[i].ghost <= 0.0 && self.near_other(i, 6.0) {
                self.players[i].ghost = 0.3;
            } else if self.players[i].ghost <= 0.0 {
                self.phys.set_car_contact(self.players[i].car.body, true);
            }
        }
        let p = &mut self.players[i];
        if !racing {
            p.car.throttle = input.map(|c| c.throttle).unwrap_or_else(|| if self.clock > -0.8 { 0.6 } else { 0.0 });
            return;
        }
        if finished {
            p.car.throttle = 0.0;
            p.car.brake = 1.0;
            p.car.handbrake = 0.0;
            p.car.steer_input = 0.0;
            return;
        }
        if let Some(control) = input {
            p.car.throttle = control.throttle;
            p.car.brake = control.brake;
            p.car.steer_input = control.steer;
            p.car.handbrake = control.handbrake;
            if p.car.manual && control.shift != 0 {
                p.car.request_shift(control.shift as i32);
            }
        } else {
            p.ai.drive(&mut p.car, &self.phys, &self.stage, dt);
        }
        self.stats.airtime = self.stats.airtime.max(p.car.stats.air_time);
        for w in &p.car.wheels {
            if w.slide > 0.3 {
                self.stats.slides += dt * 0.25;
            }
        }
        let (lin, up_y) = {
            let b = &self.phys.world.bodies[p.car.body];
            (b.linvel(), (b.position().rotation * Vec3::Y).y)
        };
        let width = self.stage.width_at(p.along);
        let lost = loc.index < 0 || loc.offset.abs() > width + 22.0;
        let upside = up_y < 0.2;
        let stuck = lin.length() < 1.0 && (p.car.throttle > 0.5 || p.car.brake > 0.5);
        let off_track = lost || upside || stuck || loc.offset.abs() > width + 2.5;
        p.off_track = if off_track { p.off_track + dt } else { 0.0 };
        p.off_road = if lost || upside || stuck || (input.is_none() && p.ai.stuck > 3.0) { p.off_road + dt } else { 0.0 };
        let limit = if upside || lost { 2.5 } else { 5.0 };
        if p.off_road > limit {
            let line = format!("lost {} at {:.0} m: lost {lost} upside {upside} stuck {stuck} offset {:.1}", p.name, p.along, loc.offset);
            self.event(line);
            self.recover(i);
        }
        let p = &mut self.players[i];
        if p.along >= self.stage.finish {
            p.finished = true;
            p.time = self.clock + p.penalty;
            self.stats.finishes += 1;
            if self.first_finish < 0.0 {
                self.first_finish = self.clock;
            }
            let line = format!("finish {} {:.2}", p.name, p.time);
            self.event(line);
        }
    }

    fn end_stage(&mut self) {
        self.phase = "results";
        self.results = RESULTS_SECONDS;
        for p in &mut self.players {
            if !p.finished {
                p.time = f64::INFINITY;
            }
            self.stats.shifts += p.car.stats.shifts;
        }
        let winner = self.players.iter().min_by(|a, b| a.time.partial_cmp(&b.time).unwrap()).map(|p| p.name.clone()).unwrap_or_default();
        self.event(format!("stage {} won by {winner}", self.round));
    }

    /// Colliders within `r` of (x, z) at any height: what is there.
    pub fn probe(&self, x: f32, z: f32, r: f32) -> Vec<String> {
        let mut out = Vec::new();
        for (h, c) in self.phys.world.colliders.iter() {
            let aabb = c.compute_aabb();
            if aabb.mins.x - r > x || aabb.maxs.x + r < x || aabb.mins.z - r > z || aabb.maxs.z + r < z {
                continue;
            }
            let t = c.translation();
            let kind = format!("{:?}", c.shape().shape_type());
            out.push(format!("{h:?} {kind} tag {} at ({:.1},{:.1},{:.1}) aabb y {:.1}..{:.1}", c.user_data, t.x, t.y, t.z, aabb.mins.y, aabb.maxs.y));
        }
        out
    }

    /// The summary main.gd prints at the end of `--sim`.
    pub fn summary(&self) -> (Stats, String) {
        let mut stats = self.stats.clone();
        stats.shifts += self.players.iter().map(|p| p.car.stats.shifts).sum::<u32>();
        let state: Vec<String> = self
            .players
            .iter()
            .map(|p| {
                let t = p.car.pose(&self.phys).translation;
                format!("{:.3},{:.3},{:.3},{:.2}", t.x, t.y, t.z, p.along)
            })
            .collect();
        let mut d = Digest::default();
        d.bytes(state.join(";").as_bytes());
        (stats, d.hex16())
    }
}

impl Race {
    /// Advances one 120 Hz tick. Missing entries preserve the established AI
    /// path byte for byte; callers pause by not calling this method at all.
    pub fn step_with_inputs(&mut self, timings: &mut Timings, inputs: &[Option<Control>]) {
        let dt = 1.0 / HZ;
        self.frame += 1;
        self.clock += dt;
        if self.phase == "results" {
            self.results -= dt;
            if self.results <= 0.0 {
                self.new_stage(timings);
                return;
            }
        }
        timings.span("drive", || {
            for i in 0..self.players.len() {
                self.drive(i, dt, inputs.get(i).copied().flatten());
            }
        });
        if self.phase == "countdown" && self.clock >= 0.0 {
            self.phase = "racing";
        }
        if self.phase == "racing" {
            let all_done = self.players.iter().all(|p| p.finished);
            if all_done || (self.first_finish >= 0.0 && self.clock - self.first_finish > FINISH_GRACE) {
                self.end_stage();
            }
        }
        timings.span("car forces", || {
            let ground = StageGround(&self.stage);
            for p in &mut self.players {
                p.car.integrate(&mut self.phys, &ground, &self.surfaces, dt);
            }
        });
        timings.span("rapier step", || self.phys.step());
    }
}

impl Sim for Race {
    fn step(&mut self, timings: &mut Timings) {
        self.step_with_inputs(timings, &[]);
    }

    fn tick(&self) -> u64 {
        self.frame
    }

    fn digest(&self, d: &mut Digest) {
        d.u64(self.frame);
        for p in &self.players {
            let b = &self.phys.world.bodies[p.car.body];
            let t = b.position().translation;
            let r = b.position().rotation;
            let (l, a) = (b.linvel(), b.angvel());
            for x in [t.x, t.y, t.z, r.x, r.y, r.z, r.w, l.x, l.y, l.z, a.x, a.y, a.z] {
                d.f32(x);
            }
            d.f64(p.car.engine_omega);
            for w in &p.car.wheels {
                d.f64(w.omega);
                d.f64(w.kappa);
                d.f64(w.tan_alpha);
            }
        }
    }

    fn query(&self, path: &str) -> Option<Value> {
        let parts: Vec<&str> = path.split('.').collect();
        let root = match parts[0] {
            "players" | "p" => {
                let list: Vec<Value> = self
                    .players
                    .iter()
                    .map(|p| {
                        let b = &self.phys.world.bodies[p.car.body];
                        let mut v = serde_json::to_value(p).unwrap();
                        let t = b.position().translation;
                        let l = b.linvel();
                        v["pos"] = json!([t.x, t.y, t.z]);
                        v["vel"] = json!([l.x, l.y, l.z]);
                        v["kmh"] = json!(l.length() * 3.6);
                        v["rpm"] = json!(p.car.rpm());
                        let r = b.position().rotation;
                        v["up_y"] = json!((r * Vec3::Y).y);
                        v["av"] = json!([b.angvel().x, b.angvel().y, b.angvel().z]);
                        v["contacts"] = json!(p.car.wheels.iter().map(|w| if w.contact { 1 } else { 0 }).sum::<u32>());
                        v
                    })
                    .collect();
                Value::Array(list)
            }
            "stats" => serde_json::to_value(&self.stats).ok()?,
            "phase" => return Some(json!(self.phase)),
            "clock" => return Some(json!(self.clock)),
            "weather" => return Some(json!(self.weather)),
            "round" => return Some(json!(self.round)),
            _ => return None,
        };
        kern::walk(&root, &parts[1..]).cloned()
    }
}

#[cfg(test)]
mod human_control_tests {
    use super::*;

    #[test]
    fn control_rejects_nonfinite_and_clamps_device_ranges() {
        assert_eq!(Control { throttle: f64::NAN, brake: f64::INFINITY, steer: -4.0, handbrake: 3.0, shift: -9, recover: true }.sanitized(),
            Control { throttle: 0.0, brake: 0.0, steer: -1.0, handbrake: 1.0, shift: -1, recover: true });
    }

    #[test]
    fn shuffled_seasons_cover_the_year_without_changing_the_route_or_replays() {
        use crate::vegetation::Season::*;
        for season in [Spring, Summer, Autumn, Winter] {
            assert!((0..64).any(|s| draw_season(Pcg::new(s), None) == season));
            assert!((0..64).all(|s| draw_season(Pcg::new(s), Some(season)) != season));
        }
        let cars = Cars::load(None).unwrap();
        let fixed = Settings { stage_km: 0.2, ..Settings::default() };
        let mut a = Race::new(73, fixed.clone(), cars.clone());
        let mut b = Race::new(73, Settings { shuffle_seasons: true, ..fixed }, cars.clone());
        let first = b.stage.vegetation.season;
        assert_eq!(a.rng, b.rng);
        for race in [&mut a, &mut b] { race.new_stage(&mut Timings::default()); }
        assert_eq!(a.stage.vegetation.season, Summer);
        assert_ne!(b.stage.vegetation.season, first);
        assert_eq!(a.rng, b.rng);
        assert_eq!(a.stage.noise_seed, b.stage.noise_seed);
        assert_eq!(a.stage.detail_seed, b.stage.detail_seed);
        let (stream, resolved, frame) = b.stage_origin.clone().unwrap();
        assert!(!resolved.shuffle_seasons);
        let replay = Race::from_stage_stream(stream, resolved, cars, frame, 1);
        assert_eq!(b.stage.vegetation, replay.stage.vegetation);
        assert_eq!(b.rng, replay.rng);
    }

    #[test]
    fn the_next_stage_replaces_the_whole_landscape() {
        let settings = Settings { stage_km: 1.0, ..Settings::default() };
        let mut race = Race::with_scenery(4, settings, Cars::load(None).unwrap());
        let seed = race.stage.noise_seed;
        race.new_stage(&mut Timings::default());
        assert_ne!(race.stage.noise_seed, seed);
        let scenery = race.scenery.as_ref().unwrap();
        let cells = scenery.terrain.iter().map(|c| c.cell).collect::<Vec<_>>();
        assert_eq!(cells, builder::chunk_cells(&race.stage));
        assert!(!race.stage.landmarks.is_empty());
        for item in &race.stage.landmarks {
            let centre = item.collider().centre;
            assert!(race.phys.world.colliders.iter().any(|(_, c)| {
                c.shape().as_cuboid().is_some() && c.translation() == Vec3::new(centre.x, centre.y, centre.z)
            }));
            assert!(scenery.trees.iter().all(|tree| !item.occupies(tree.pos.0, tree.pos.2, 3.5)));
        }
    }

    #[test]
    fn recovery_puts_the_car_on_the_road_over_a_valley() {
        let mut spots = 0;
        for seed in 1..=12 {
            let settings = Settings { stage_km: 3.0, rivals: 0, bots: 1, ..Default::default() };
            let mut race = Race::new(seed, settings, Cars::load(None).unwrap());
            let mut along = 8.0;
            while along < race.stage.finish - 16.0 && spots < 8 {
                let q = race.stage.point_at(along);
                if race.stage.height(q.x as f64, q.z as f64) < q.y as f64 - 1.5 {
                    spots += 1;
                    race.place(0, along, 0);
                    let y = race.players[0].car.pose(&race.phys).translation.y;
                    assert!((y - q.y).abs() < 0.6, "seed {seed} at {along} m: car at {y}, road at {}", q.y);
                    along += 60.0;
                }
                along += 2.0;
            }
            if spots >= 8 { break; }
        }
        assert!(spots > 0, "no stage has a road over a valley");
    }

    #[test]
    fn manual_control_neutral_countdown_finish_and_recovery() {
        // A short real route/collider fixture exercises the production driver
        // path without a renderer. Simulation parity is checked separately
        // against the preserved pre-control executable, not against itself.
        let settings = Settings { stage_km: 0.2, rivals: 0, bots: 2, ..Settings::default() };
        let mut race = Race::new(1, settings, Cars::load(None).unwrap());
        let dt = 1.0 / HZ;
        race.drive(0, dt, Some(Control { throttle: 0.8, ..Control::default() }));
        assert_eq!(race.players[0].car.throttle, 0.8);
        assert!(race.players[0].car.hold);
        race.phase = "racing";
        race.drive(0, dt, Some(Control { throttle: 0.7, brake: 0.1, steer: -0.4, handbrake: 0.2, ..Control::default() }));
        assert_eq!(race.players[0].car.throttle, 0.7);
        assert_eq!(race.players[0].car.brake, 0.1);
        assert_eq!(race.players[0].car.steer_input, -0.4);
        assert_eq!(race.players[0].car.handbrake, 0.2);
        race.drive(0, dt, Some(Control::default()));
        assert_eq!(race.players[0].car.throttle, 0.0, "Neutral human must not fall back to AI");
        let recoveries = race.stats.recoveries;
        race.drive(0, dt, Some(Control { recover: true, ..Control::default() }));
        assert_eq!(race.stats.recoveries, recoveries + 1);
        race.drive(0, dt, Some(Control::default()));
        assert_eq!(race.stats.recoveries, recoveries + 1, "Recovery is a consumed edge");
        race.players[0].finished = true;
        race.drive(0, dt, Some(Control { throttle: 1.0, steer: 1.0, recover: true, ..Control::default() }));
        assert_eq!(race.players[0].car.throttle, 0.0);
        assert_eq!(race.players[0].car.brake, 1.0);
        assert!(race.players[0].car.hold);
        assert_eq!(race.stats.recoveries, recoveries + 1);
    }
}
