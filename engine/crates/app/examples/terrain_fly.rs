//! Fly over the procedural terrain: a debug game for looking at the world
//! the way a player would, at any height and speed.
//!
//!   cargo run --release -p app --example terrain_fly
//!   cargo run --release -p app --example terrain_fly -- --style alpine --seed 3
//!   cargo run --release -p app --example terrain_fly -- --track   (a gravel road the land bends to)
//!   cargo run --release -p app --example terrain_fly -- --style alpine --regions polder   (alpine west of x = 0, polder east)
//!   cargo run --release -p app --example terrain_fly -- --profile low   (Quest-class settings)
//!   cargo run --release -p app --example terrain_fly -- --town   (a zone with buildings of 1 to 16 storeys on levelled plots)
//!   cargo run --release -p app --example terrain_fly -- --town --no-buildings   (the bare plots)
//!   cargo run --release -p app --example terrain_fly -- --town --at 40,120,1.7,0.6,0   (start at x,z, metres above ground, yaw, pitch)
//!   cargo run --release -p app --example terrain_fly -- --shot fly.png
//!   cargo run --release -p app --example terrain_fly -- --light cloud_coverage=0.8   (more cloud; --no-clouds for none)
//!   cargo run --release -p app --example terrain_fly -- --wind 0.8   (wind strength 0..1 on trees and grass; 0.4 unless given, 0 is still air)
//!   cargo run --release -p app --example terrain_fly -- --fullscreen --frames 600   # fps benchmark
//!   ... --validate-world --grass   (normal CPU scene build, no GPU/window)
//!   ... --grass --branch-slots 4096   (bounded GPU vegetation residency)
//!   cargo run --release -p app --example terrain_fly -- --bench 120 [--size 2560x1440]   # headless GPU pass times
//!
//! Mouse or right stick looks, WASD or left stick flies, Space or A climbs,
//! Q or LB sinks, Shift/E or RB goes fast, the wheel or arrows up/down set
//! the speed. F12 default, F11 lowland, F10 alpine (F2 opens the debug
//! overlay), F9 the next seed, F8 jumps somewhere new, F7 hugs the ground,
//! F5 cycles upscaling (native, then Warp's portable temporal upscaler at
//! quality, balanced and performance; --upscale MODE picks one at start; the
//! window starts at temporal-quality, headless captures at native),
//! F4 saves a screenshot with its position and terrain stats for feedback,
//! F2 opens the debug menu (engine render/light switches plus trees, grass
//! and terrain LOD under "Terrain fly").
//!
//! Grass cells and biome trees share GPU selection, poses and paging across a
//! disc around the camera; root/ground/sun data stream without renderer rebuilds.
//! GPU visibility and detail selection cover every root with shared recipes,
//! articulated wind and bounded source/voxel residency.
//!
//! --arboretum flies through the shared game trees. Bake once with
//! python engine/tools/woodland.py --arboretum --out build/arboretum.
//! F1 toggles Dev Mode. F12 opens all tree and flight settings.
//! In the Swiss arboretum with seed 115, F7 visits the river and F8 the lake.
//! R throws a stone. With --dump, --throw-at N presses R on tick N after warmup.
//! --dump-sparse draws only the frames --dump-every keeps.
//! --dump with --fell-at N fells the three trees nearest to 40 m ahead on tick N after warmup.
#[path = "terrain_fly/arboretum.rs"]
mod arboretum;
#[path = "terrain_fly/card_forest.rs"]
mod card_forest;
#[path = "terrain_fly/felling.rs"]
mod felling;
use app::{Buttons, Controls, Draw, Frame, Game, Pointer};
use glam::{Vec2, Vec3};
use render::debug_ui::{DebugAction, DebugControl, DebugMenu, DebugValue};
use render::recipe_forest;
use render::vegetation_asset::CookedPlant;
use render::foliage_population::WorldRoot;
use render::foliage_runtime::RootPlacement;
use render::atmosphere::{Atmosphere, AtmosphereCache, BakeQuality, SolarState};
use render::hud::{FontFace, HudDrawList, TextAlign, TextRun};
use render::procedural_terrain::{self, ProceduralTerrain, Settings, Stats, TerrainView};
use render::scene::{GeometryCategory, Material, SURFACE, TERRAIN};
use render::terrain_field::{self, Style};
use render::world_constraints::{Constraints as WorldConstraints, Track, World as Constraints};
use std::sync::Arc;
use render::vegetation_style::VegetationStyle;
use render::{Camera, Lighting, Scene};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

// Room beside the shown patches for the ones a turn builds ahead
// (procedural_terrain build_budget).
const POOL: u32 = 24576;
pub(crate) const TICK_HZ: f32 = 60.0;
/// The biomes (render::biome), as F12/F11/F10 and F6 step through them.
/// Swiss (last, so the F keys keep their biomes) is the default look.
pub(crate) const STYLES: [&str; 8] = ["default", "lowland", "alpine", "polder", "tundra", "desert", "swiss", "jungle"];
pub(crate) const DEFAULT_STYLE: usize = 6;

/// The season and hour from --season (spring|summer|autumn|winter|0..1)
/// and --hour (0..24); without --hour the sun stands as it always did.
fn environment(style: usize) -> render::biome::Environment {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
    let mut env = render::biome::Environment::new(render::biome::Biome::named(STYLES[style]).unwrap());
    if let Some(s) = arg("--season").and_then(|s| render::biome::Season::named(&s)) { env.season = s; }
    if let Some(h) = arg("--hour").and_then(|h| h.parse().ok()) { env.hour = h; }
    env
}

/// The sun (elevation, azimuth degrees): from the environment with --hour.
fn sun_degrees(env: &render::biome::Environment) -> (f32, f32) {
    if std::env::args().any(|a| a == "--hour") { env.sun_degrees() } else { (28.0, 135.0) }
}
/// Move the grass field in small horizontal steps so its outer edge fades
/// smoothly into the ground proxy. The worker reuses overlapping world cells.
const GRASS_RECENTRE: f32 = 15.0;
/// Loaded forest cells recenter independently of ground and shadow streaming.
const TREES_RECENTRE: f32 = 150.0;
/// Mountain shadows past the shadow maps come from a heightfield this many
/// metres square at this spacing, rebuilt once the camera has moved
/// `SHADOW_RECENTRE` from its centre.
const SHADOW_SIZE: f32 = 20000.0;
const SHADOW_CELL: f32 = 20.0;
const SHADOW_RECENTRE: f32 = 4000.0;
/// The GPU measures blade visibility from the eye. Keep the stream boundary
/// outside the last visible cell even while the next population is cooking.
const GRASS_FADE: [f32; 2] = [12., 42.];
const GRASS_RADIUS: f32 = GRASS_FADE[1] + GRASS_RECENTRE + 40.;
/// Grass cells tile their 1.5 m step exactly. At 1.15 (against bare seams
/// of the old 3x3 lattice) the overlap doubled the blades along every seam:
/// lines from the air. Jittered patches (cook_meadow_cells) cover the seams.
const GRASS_CELL_OVERLAP: f32 = 1.0;

/// A scene owns its cell cache. The streaming worker takes it while generating
/// the next population and returns it alongside the matching centre.
#[derive(Default)]
struct GrassCells {
    placements: render::placement::CellCache<usize, Option<WorldRoot>>,
}
struct ForestArea {
    cards: Option<(card_forest::CardForest, procedural_terrain::StripFade)>,
    stand: Option<arboretum::Stand>,
    centre: Vec3,
    grass: GrassCells,
    sites: Option<procedural_terrain::RecipeSites>,
}

enum ForestUpdate {
    Replace(Vec3, GrassCells, Result<render::foliage_runtime::PreparedPopulation, String>),
    /// The card forest's next trees. The forest itself stays on the frame
    /// until they are known, so trees can fall meanwhile.
    Roots(Vec3, Vec<WorldRoot>),
    /// The card forest's: planted on the worker, uploaded on the frame.
    Cards(Vec3, Box<card_forest::CardForest>, Result<(), String>),
    Grow,
}

type Built = Result<(Scene, Lighting, procedural_terrain::TerrainSpec, ForestArea), String>;
/// A scene from the builder thread, with its renderer when the thread had
/// the GPU (every rebuild after the first): the swap then costs nothing on
/// the frame instead of ~300 ms of uploads.
type Ready = Result<(Option<(render::Renderer, ProceduralTerrain)>, Scene, Lighting, procedural_terrain::TerrainSpec, ForestArea, Option<Extra>), String>;
/// What a game embedding this world adds to every scene it builds
/// ([`Fly::scene_extra`]), and the value it gets back with the scene.
pub(crate) type Extra = Box<dyn std::any::Any + Send>;
/// What a game compiles on a renderer before its first frame ([`Fly::warm`]).
pub(crate) type Warm = Arc<dyn Fn(&render::Gpu, &mut render::Renderer, &Lighting) -> Result<(), String> + Send + Sync>;
pub(crate) type SceneExtra = Arc<dyn Fn(&mut Scene) -> Extra + Send + Sync>;

/// What goes into a scene besides the terrain; changing it rebuilds.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct World {
    pub(crate) arboretum: bool,
    pub(crate) grass: bool,
    pub(crate) trees: bool,
    /// Share of suitable ground that grows a tree, 0..1.
    pub(crate) tree_density: f32,
    /// Trees are placed this far around the camera (metres).
    pub(crate) tree_radius: f32,
    /// Bounded GPU branch residency, shared by every camera and shadow consumer.
    pub(crate) branch_slots: u32,
    /// Buildings on the zoned plots of a constrained world. A game that
    /// embeds this demo with its own pads turns them off.
    pub(crate) buildings: bool,
    /// Cumulus clouds and their shadows; without them the aerial perspective stays.
    pub(crate) clouds: bool,
    /// Baked card trees instead of the GPU forest (KERN_FOREST_CARDS=1),
    /// where there is no meadow.
    pub(crate) cards: bool,
}

// Debug menu ids (app::debug::GAME_IDS and up).
const MENU: u32 = 1000;
const TREES: u32 = 1001;
const GRASS: u32 = 1002;
const TREE_DENSITY: u32 = 1003;
const TREE_RADIUS: u32 = 1004;
const CELL_PX: u32 = 1005;
const ERROR_PX: u32 = 1006;
const BRANCH_SLOTS: u32 = 1007;

pub(crate) struct Fly {
    pub(crate) inspector: Option<arboretum::Inspector>,
    pub(crate) seed: u32,
    pub(crate) style: usize,
    pub(crate) pos: Vec3,
    pub(crate) prev: Vec3,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    /// The last tick's turn (yaw, pitch): drawn between ticks with
    /// Frame::alpha, so turns are smooth on a 120 Hz screen.
    pub(crate) turn: (f32, f32),
    /// Cruise speed, metres per second.
    pub(crate) speed: f32,
    /// Immediate feedback while a biome rebuild runs asynchronously.
    pub(crate) last_action: String,
    /// Keep a fixed height above the ground, like walking with a drone.
    pub(crate) hug: Option<f32>,
    pub(crate) wheel: f32,
    /// A scene being built on another thread (style, seed or grass moved).
    pub(crate) building: Option<Receiver<Ready>>,
    /// Seed and style the scene in `building` is for, and when it started.
    pub(crate) building_for: (u32, usize), building_started: web_time::Instant,
    /// Seed and style of the scene on screen. The camera follows its ground
    /// until a new scene swaps in (F1-F6 take 30-50 s to build).
    pub(crate) shown: (u32, usize),
    /// Lift the camera above the new ground once the requested scene shows.
    pub(crate) lift_on_swap: bool,
    /// The GPU, cloned from the first frame, for building renderers off the
    /// frame thread.
    pub(crate) gpu: Option<render::Gpu>,
    /// How many patches of ground there is room for on a device that binds
    /// 128 MB of a buffer, when a game brings much geometry of its own.
    pub(crate) small_pool: Option<u32>,
    /// Draw without a scene while the first one builds, for a host with its
    /// own loading screen, instead of waiting for it inside the frame.
    pub(crate) patient: bool,
    /// Another rebuild was asked for while one was building.
    pub(crate) stale: bool,
    pub(crate) world: World,
    /// What the current (or building) scene was made with.
    pub(crate) built_world: World,
    /// Centre of the grass and trees in the current scene.
    pub(crate) world_at: Option<Vec3>,
    pub(crate) forest_at:Option<Vec3>,
    pub(crate) grass_cells:GrassCells,
    pub(crate) forest_building: Option<Receiver<ForestUpdate>>,
    pub(crate) sites: Option<procedural_terrain::RecipeSites>,
    cards: Option<card_forest::CardForest>,
    felling: felling::Felling,
    /// How many were felled when the GPU forest was last planted.
    felled_planted: usize,
    /// The game's own clock (seconds) for falling trees, set before every
    /// frame by a game whose ticks are not this file's.
    pub(crate) seconds: Option<f64>,
    card_fade: Option<procedural_terrain::StripFade>,
    pub(crate) sites_building: Option<Receiver<procedural_terrain::RecipeSites>>,
    pub(crate) forest_material:Option<(usize,Material)>,
    pub(crate) sun_building:Option<Receiver<(Vec3,render::scene::Heightfield,Vec<f32>)>>,
    /// Terrain LOD from the debug menu, kept across rebuilds.
    pub(crate) terrain_settings: Settings,
    pub(crate) terrain: Option<ProceduralTerrain>,
    pub(crate) light: Lighting,
    pub(crate) stats: Stats,
    pub(crate) last_updates: [f64;2],
    pub(crate) jumps: u32,
    pub(crate) fps: f32,
    pub(crate) worst_ms: f32,
    /// Ticks since start: the clock clouds drift on (Lighting::time).
    pub(crate) ticks: u64,
    /// --wind S: wind strength 0..1 on trees and grass (0.4 unless given, 0 is still air).
    pub(crate) wind: f32,
    /// --track: a winding gravel road the land is bent to (render::world_constraints),
    /// baked for the seed and style it was made for.
    pub(crate) track: bool,
    /// --regions NAME: the world turns into biome NAME east of x = 0
    /// (render::regions), over about 1.5 km along a wandering border.
    pub(crate) regions: Option<usize>,
    /// --town: a "town" zone round the origin (render::zones) with a block
    /// of buildings on plots the land is levelled to, and no forest in it.
    pub(crate) town: bool,
    pub(crate) constraints: Option<(u32, usize, Arc<Constraints>)>,
    /// --upscale MODE, F5 cycles native and the portable temporal modes.
    pub(crate) upscale: render::upscale::UpscaleMode,
    /// Levelled bare plots a game asks for (helipads), baked with the track.
    pub(crate) pads: Vec<render::world_constraints::Footprint>,
    /// Places with their own amount of trees that a game asks for (a village).
    pub(crate) zones: Vec<render::zones::Zone>,
    /// The rivers of the game's area, made to run downhill.
    pub(crate) rivers: Option<render::rivers::Rivers>,
    /// Height and crown radius of each kind of plant ([`Fly::measure_trees`]).
    tree_sizes: Arc<std::sync::OnceLock<Vec<[f32; 2]>>>,
    /// Roads a game lays between them.
    pub(crate) roads: Vec<Track>,
    /// Run on every scene before its renderer is built; the result arrives
    /// in `extra` when that scene shows.
    pub(crate) scene_extra: Option<SceneExtra>,
    pub(crate) extra: Option<Extra>,
    /// Run off the frame on every renderer built there; `warmed` says the one
    /// that shows went through it.
    pub(crate) warm: Option<Warm>,
    pub(crate) warmed: bool,
    /// Views the terrain refines for; empty: the free-flight camera alone.
    pub(crate) views: Vec<Camera>,
    /// The same said exactly, for a headset or a magnifying sight; used
    /// instead of `views` when there are any.
    pub(crate) terrain_views: Vec<TerrainView>,
}

impl Fly {
    pub(crate) fn unbuilt(seed: u32, style: usize, world: World) -> Self {
        Fly { inspector: None, seed, style, pos: Vec3::ZERO, prev: Vec3::ZERO, yaw: 0.6, pitch: -0.15, turn: (0.0, 0.0), speed: 40.0, last_action: "Ready".into(), hug: None, wheel: 0.0,
            sites: None, cards: None, felling: Default::default(), felled_planted: 0, seconds: None, card_fade: None, sites_building: None,
            building: None, building_for: (seed, style), building_started: web_time::Instant::now(), shown: (seed, style), lift_on_swap: false, gpu: None, small_pool: None, patient: false, stale: false, world, built_world: world, world_at: None, sun_building:None, forest_at:None, grass_cells:GrassCells::default(), forest_building:None, forest_material:None, terrain_settings: Settings::default(), terrain: None, light: Lighting::default(), stats: Stats::default(), last_updates: [0.0;2], jumps: 0, fps: 0.0, worst_ms: 0.0, ticks: 0, wind: std::env::args().collect::<Vec<_>>().windows(2).find(|w| w[0] == "--wind").and_then(|w| w[1].parse::<f32>().ok()).unwrap_or(0.4).clamp(0.0, 1.0),
            track: std::env::args().any(|a| a == "--track"), regions: None, town: std::env::args().any(|a| a == "--town"), constraints: None,
            upscale: Default::default(), pads: Vec::new(), zones: Vec::new(), rivers: None, tree_sizes: Default::default(), roads: Vec::new(), scene_extra: None, extra: None, warm: None, warmed: false, views: Vec::new(), terrain_views: Vec::new() }
    }

    pub(crate) fn new(seed: u32, style: usize, world: World) -> Result<Self, String> {
        let mut fly = Self::unbuilt(seed, style, world);
        if let Some(name) = std::env::args().collect::<Vec<_>>().windows(2).find(|w| w[0] == "--regions").map(|w| w[1].clone()) {
            fly.regions = Some(STYLES.iter().position(|n| *n == name).ok_or_else(|| format!("unknown biome {name}; one of {}", STYLES.join(", ")))?);
        }
        fly.bake_track();
        if let Some((start, yaw)) = fly.track_start() { fly.pos = start; fly.yaw = yaw; fly.pitch = -0.05; }
        if fly.track_start().is_none() { fly.pos = Vec3::new(0.0, fly.ground(0.0, 0.0) + 60.0, 0.0); }
        fly.prev = fly.pos;
        if world.arboretum {
            fly.inspector = Some(arboretum::Inspector::new(fly.wind));
            fly.tree_home();
            fly.tree_controls();
        }
        // --from: a JSON written by F4 (or just its "state"), to stand where the playtester stood.
        if let Some(path) = std::env::args().collect::<Vec<_>>().windows(2).find(|w| w[0] == "--from").map(|w| w[1].clone()) {
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?).map_err(|e| format!("{path}: {e}"))?;
            let st = v.get("state").unwrap_or(&v);
            if st["arboretum"].is_object() && fly.inspector.is_none() {
                fly.world = World {arboretum:true, trees:false, grass:false, ..world};
                fly.inspector = Some(arboretum::Inspector::new(fly.wind));
            }
            let f = |k: &str| st.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
            if let Some(name) = st.get("style").and_then(|x| x.as_str()) { fly.style = STYLES.iter().position(|n| *n == name).ok_or("unknown style")?; }
            if let Some(seed) = st.get("seed").and_then(|x| x.as_u64()) { fly.seed = seed as u32; }
            if let Some(p) = st.get("pos").and_then(|x| x.as_array()) {
                let c: Vec<f32> = p.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
                if c.len() == 3 { fly.pos = Vec3::new(c[0], c[1], c[2]); fly.prev = fly.pos; }
            }
            if let Some(y) = f("yaw_deg") { fly.yaw = y.to_radians(); }
            if let Some(p) = f("pitch_deg") { fly.pitch = p.to_radians(); }
            if let Some(s) = f("speed") { fly.tree_speed(s); }
            if let Some(t) = &mut fly.inspector { t.restore(st); fly.tree_controls(); }
        }
        // Start the first streaming disc at the requested viewpoint so
        // distant --at shots never open on the origin's plant population.
        if let Some(at) = std::env::args().skip_while(|a| a != "--at").nth(1) {
            let at = at.split(',').map(|n| n.parse::<f32>().map_err(|_| "--at X,Z,ABOVE,YAW,PITCH")).collect::<Result<Vec<_>, _>>()?;
            let &[x, z, above, yaw, pitch] = at.as_slice() else { return Err("--at X,Z,ABOVE,YAW,PITCH".into()); };
            fly.place_camera([x, z, above, yaw, pitch]);
        }
        fly.rebuild()?;
        Ok(fly)
    }

    /// Towards the sun, before the scene (and `light` with it) is there.
    pub fn towards_sun(&self) -> Vec3 {
        let (up, round) = sun_degrees(&environment(self.style));
        SolarState::from_degrees(up as f64, round as f64).map_or(Vec3::Y, |s| s.direction().as_vec3())
    }
    pub(crate) fn style(&self) -> Style { environment(self.style).biome.terrain }

    /// The world's biomes as region kinds: the style's, then --regions'.
    /// Their tree densities follow the density knob (60 % by default).
    fn lands(&self) -> render::biome::Lands {
        let biomes = std::iter::once(self.style).chain(self.regions).map(|k| {
            let b = environment(k).biome;
            render::biome::Biome { tree_density: self.world.tree_density / 0.6 * b.tree_density, ..b }
        }).collect();
        render::biome::Lands { biomes }
    }
    /// [`Fly::ground`] of the land on screen now, for another thread.
    #[allow(dead_code)] // for games that embed this file
    pub(crate) fn surveyor(&self) -> impl Fn(f32, f32) -> f32 + Send + 'static {
        let (seed, style) = self.shown;
        let style = environment(style).biome.terrain;
        let track = self.current_track().filter(|_| self.shown == (self.seed, self.style)).cloned();
        move |x, z| match &track { Some(w) => w.height(x, z, seed, &style), None => terrain_field::height(x, z, seed, &style) }
    }

    pub(crate) fn ground(&self, x: f32, z: f32) -> f32 {
        // Until a requested world swaps in, the ground on screen is the old one.
        if self.shown != (self.seed, self.style) {
            return terrain_field::height(x, z, self.shown.0, &environment(self.shown.1).biome.terrain);
        }
        match self.current_track() {
            Some(w) => w.height(x, z, self.seed, &self.style()),
            None => terrain_field::height(x, z, self.seed, &self.style()),
        }
    }

    /// The trees that stand within `radius` metres of `centre`: foot, height
    /// and crown radius, the ones the forest draws there. Reads the plants
    /// the scene was built from; none until [`Fly::measure_trees`] is done.
    #[allow(dead_code)] // for games that embed this file
    pub(crate) fn trees(&self, centre: Vec2, radius: f32) -> Vec<(Vec3, f32, f32)> {
        self.standing(centre, radius).into_iter().map(|(t, height, crown)| (t.pos, height, crown)).collect()
    }

    /// Fell the tree [`Fly::trees`] gives at `foot`: its top goes towards
    /// `away`, and it stays lying there. It is out of [`Fly::trees`] at once.
    /// False when no tree stands there. The card forest shows the fall; from
    /// the GPU forest the tree goes at its next planting. A copy the terrain
    /// paints, past the drawn trees, stays.
    #[allow(dead_code)]
    pub(crate) fn fell(&mut self, foot: Vec3, away: Vec3) -> bool {
        let trees = self.standing(Vec2::new(foot.x, foot.z), 1.0);
        let Some((_, (tree, height))) = felling::at(trees.into_iter().map(|(t, h, _)| (t.pos, (t, h))), foot) else { return false };
        let base = glam::Affine3A::from_scale_rotation_translation(Vec3::splat(tree.scale.y), glam::Quat::from_rotation_y(tree.yaw), tree.pos);
        let since = self.seconds.unwrap_or(self.ticks as f64 / f64::from(TICK_HZ));
        let felled = felling::Felled::new(base, height, away, |x, z| self.ground(x, z), since);
        self.felling.add(tree.id, felled);
        true
    }

    /// The trees that are down now, for [`Fly::raise`].
    #[allow(dead_code)]
    pub(crate) fn felled(&self) -> Vec<u64> { self.felling.ids() }

    /// All felled trees but `felled` stand again at once, without building
    /// the scene anew. Gives their feet.
    #[allow(dead_code)]
    pub(crate) fn raise(&mut self, felled: &[u64]) -> Vec<Vec3> {
        let feet = self.felling.keep(felled);
        if !feet.is_empty() { self.felled_planted = usize::MAX; }
        feet
    }

    /// Every felled tree stands again (a new round).
    #[allow(dead_code)]
    pub(crate) fn unfell(&mut self) -> Result<(), String> {
        if self.felling.len() == 0 { return Ok(()); }
        self.felling.clear();
        self.rebuild()
    }

    fn standing(&self, centre: Vec2, radius: f32) -> Vec<(render::placement::Instance, f32, f32)> {
        use render::placement::{self, TerrainWorld};
        let Some(sizes) = self.tree_sizes.get().filter(|_| self.world.trees && self.shown == (self.seed, self.style)) else { return Vec::new() };
        let (style, lands) = (self.style(), self.lands());
        let land = TerrainWorld { seed: self.seed, style: &style, constraints: self.current_track().map(Arc::as_ref) };
        let mut rules = placement::thinned(if grown() { lands.grown_rules() } else { lands.rules() }, "zone:town");
        rules.retain(|r| placement::base_rule(r.id) == placement::TREE);
        placement::place(&rules, &land, centre, radius).into_iter().filter(|t| !self.felling.has(t.id)).filter_map(|t| {
            let [height, crown] = *sizes.get(t.variant as usize)?;
            Some((t, height * t.scale.y, crown * t.scale.y))
        }).collect()
    }

    /// Load the plants' sizes for [`Fly::trees`], off this thread or on it.
    #[allow(dead_code)]
    pub(crate) fn measure_trees(&self, wait: bool) {
        let (lands, sizes) = (self.lands(), self.tree_sizes.clone());
        let measure = move || match cooked_flora(&lands) {
            Ok(plants) => { let _ = sizes.set(plants.iter().map(|p| p.proxy().map_or([0.0; 2], |a| {
                let [lo, hi] = a.source_bounds;
                [hi[1], (hi[0] - lo[0]).max(hi[2] - lo[2]) * 0.5]
            })).collect()); }
            Err(e) => eprintln!("tree sizes: {e}"),
        };
        if wait { measure(); } else { background(measure); }
    }

    /// The track baked for the current seed and style, if any.
    pub(crate) fn current_track(&self) -> Option<&Arc<Constraints>> {
        self.constraints.as_ref().filter(|c| c.0 == self.seed && c.1 == self.style).map(|c| &c.2)
    }

    /// What the land is bent to changed: the next [`Fly::bake_track`] is fresh.
    pub(crate) fn clear_track(&mut self) { self.constraints = None; }

    /// Bake the --track road and --regions for the current seed and style:
    /// a winding loop about 700 m round the origin, laid on the land at
    /// grades up to 10 %, and the second biome east of x = 0.
    pub(crate) fn bake_track(&mut self) {
        if (!self.track && self.regions.is_none() && !self.town && self.pads.is_empty() && self.roads.is_empty() && self.rivers.is_none()) || self.current_track().is_some() { return; }
        let (seed, style) = (self.seed, self.style());
        let regions = self.regions.map(|other| render::regions::Regions::split([style, environment(other).biome.terrain], Vec2::ZERO, 16_000.0,
            Vec2::X, 1_500.0, 600.0, seed));
        let mut tracks = Vec::new();
        if self.track {
            let mut track = Track::wander_loop(Vec2::ZERO, 700.0, 3.5, seed);
            let land = |x: f32, z: f32| regions.as_ref().map_or(style, |r| r.style_at(x, z));
            track.fit_heights(|x, z| terrain_field::height(x, z, seed, &land(x, z)), 0.10, 120.0);
            tracks.push(track);
        }
        tracks.extend(self.roads.iter().cloned());
        let (mut zones, mut footprints) = (Vec::new(), Vec::new());
        if self.town {
            let outline = (0..7).map(|k| {
                let a = k as f32 / 7.0 * std::f32::consts::TAU;
                Vec2::from_angle(a) * (420.0 + 90.0 * (2.0 * a + 1.0).sin())
            }).collect();
            zones.push(render::zones::Zone::new("town", outline, 120.0).density(0.6).age(0.4));
            // Plots on a turned grid, each levelled at its own land height.
            let turn = Vec2::from_angle(0.35);
            for j in -2..=2 {
                for i in -3..=3 {
                    let c = turn.rotate(Vec2::new(i as f32 * 70.0, j as f32 * 55.0));
                    footprints.push(render::world_constraints::Footprint::rect(c, Vec2::new(30.0, 18.0), 0.35, 6.0, None).bare(1.0));
                }
            }
        }
        footprints.extend(self.pads.iter().cloned());
        zones.extend(self.zones.iter().cloned());
        let world = WorldConstraints { tracks, regions, footprints, zones, rivers: self.rivers.clone(), ..Default::default() }.bake(seed, &style);
        self.constraints = Some((self.seed, self.style, Arc::new(world)));
    }

    /// Above the start of the track, and the yaw looking along it.
    fn track_start(&self) -> Option<(Vec3, f32)> {
        let w = self.current_track().filter(|_| self.track)?;
        let (s, ahead) = (w.segments.first()?, w.segments.get(10)?);
        let (dx, dz) = (ahead.a[0] - s.a[0], ahead.a[2] - s.a[2]);
        Some((Vec3::new(s.a[0], s.a[1] + 4.0, s.a[2]), (-dx).atan2(-dz)))
    }

    /// The ground at (x, z) at full detail, the track included.
    pub(crate) fn sample(&self, x: f32, z: f32) -> terrain_field::Sample {
        match self.current_track() {
            Some(w) => w.eval(x, z, 0.0, self.seed, &self.style()),
            None => terrain_field::eval(x, z, 0.0, self.seed, &self.style()),
        }
    }

    /// Build a new scene for the current seed, style and position on another
    /// thread; [`Game::draw`] uploads it when it is done.
    pub(crate) fn rebuild(&mut self) -> Result<(), String> {
        if self.building.is_some() { self.stale = true; return Ok(()); }
        self.bake_track();
        self.building_for = (self.seed, self.style);
        self.building_started = web_time::Instant::now();
        let track = self.current_track().cloned();
        let (seed, style, pos, lands) = (self.seed, self.style(), self.pos, self.lands());
        // Each biome has its palette, turned by the season (render::biome).
        let env = environment(self.style);
        let palette = env.vegetation();
        // The density knob (60 % by default) scales the biome's own.
        let world = World { tree_density: self.world.tree_density / 0.6 * environment(self.style).biome.tree_density, ..self.world };
        self.built_world = World { grass: world.grass, ..self.world };
        self.forest_building=None;self.sun_building=None;
        let (tx, rx) = channel();
        let (gpu, settings, extra) = (self.gpu.clone(), self.terrain_settings, self.scene_extra.clone());
        let small = render::gpu::largest_binding() < 256 << 20;
        let patches = self.small_pool.filter(|_| small).unwrap_or(POOL);
        let (warm, terrain_views) = (self.warm.clone(), self.terrain_views.clone());
        background(move || {
            let started = web_time::Instant::now();
            let ready = build_scene(seed, style, &lands, &env, &palette, sun_degrees(&env), pos, world, track, patches).map(|(mut scene, light, pool, at)| {
                let extra = extra.map(|add| add(&mut scene));
                let scene_ms = started.elapsed().as_secs_f64() * 1000.0;
                let renderer_started = web_time::Instant::now();
                let built = gpu.map(|gpu| -> Result<_, String> {
                    let (mut renderer, mut terrain) = renderer_for(&gpu, &scene, &light, pool.clone(), settings);
                    // Thousands of first patches: 130 ms in the first frame.
                    if !terrain_views.is_empty() { terrain.update(&gpu, &renderer, &terrain_views)?; }
                    if let Some(warm) = &warm { warm(&gpu, &mut renderer, &light)?; }
                    Ok((renderer, terrain))
                });
                eprintln!("terrain stream: scene_cpu_ms={scene_ms:.2} renderer_build_wall_ms={:.2}", renderer_started.elapsed().as_secs_f64()*1000.0);
                Ok::<_, String>((built.transpose()?, scene, light, pool, at, extra))
            }).and_then(|built| built);
            let _ = tx.send(ready);
        });
        self.building = Some(rx);
        Ok(())
    }

    /// The scene's grass or trees no longer fit the settings or no longer
    /// cover what the camera sees.
    fn world_stale(&self) -> bool {self.world!=self.built_world}

    /// A cut, with no interpolation from the previous location or direction.
    fn place_camera(&mut self, [x, z, above, yaw, pitch]: [f32; 5]) {
        self.pos = Vec3::new(x, self.ground(x, z) + above, z);
        self.prev = self.pos;
        (self.yaw, self.pitch) = (yaw, pitch);
        self.turn = (0., 0.);
    }

    /// Somewhere new on a spiral out from the origin: high ground with a view.
    fn jump(&mut self) {
        self.jumps += 1;
        let a = self.jumps as f32 * 2.399;
        let r = 1500.0 * (self.jumps as f32).sqrt();
        let (x, z) = (r * a.cos(), r * a.sin());
        self.pos = Vec3::new(x, self.ground(x, z) + 120.0, z);
        self.prev = self.pos;
    }

    /// The camera between the last two ticks (`alpha` 0..1).
    fn camera(&self, pos: Vec3, alpha: f32) -> Camera {
        let back = 1.0 - alpha;
        let forward = look(self.yaw - self.turn.0 * back, self.pitch - self.turn.1 * back);
        // The target a long way out: 100 km from the origin pos + forward
        // rounds to ~8 mm in f32, which turned the view by up to half a
        // degree at random every frame (flashing clouds, shaking horizon).
        Camera { pos, target: pos + forward * 1.0e4, fov_y: self.inspector.as_ref().map_or(65f32.to_radians(), |t| t.fov()), near: 0.05 }
    }

    fn terrain_hud(&self, hud: &mut HudDrawList, pos: Vec3) {
        let [w, h] = hud.size;
        let s = self.sample(pos.x, pos.z);
        let above = pos.y - s.pos.y;
        let lines = [
            format!("{}  seed {}  {:.0} fps  worst {:.0} ms", STYLES[self.style], self.seed, self.fps, self.worst_ms),
            format!("x {:.0}  z {:.0}  height {:.0} m  {:.0} m above ground", pos.x, pos.z, pos.y, above),
            format!("speed {:.0} m/s{}", self.speed, if self.hug.is_some() { "  ground hug" } else { "" }),
            format!("patches {}  overflow {}  finest {}  lod x{:.2}", self.stats.patches, self.stats.overflow, self.stats.finest_level, self.stats.lod_scale),
            format!("ground: rock {:.2}  scree {:.2}  snow {:.2}  water {:.2}  slope {:.0}°", s.rock, s.scree, s.snow, s.water, s.up.clamp(0.0, 1.0).acos().to_degrees()),
            format!("{}{}", self.last_action, if self.building.is_some() {
                format!(" - building {} seed {}: {:.0} s (takes 30-50 s){}", STYLES[self.building_for.1], self.building_for.0,
                    self.building_started.elapsed().as_secs_f32(), if self.stale { ", then the latest request" } else { "" })
            } else { String::new() }),
            "F12 default  F11 lowland  F3 stats  F10 alpine  F6 next biome  F9 seed  F8 jump  F7 hug  F5 upscaling  wheel speed  F4 screenshot".to_string(),
        ];
        for (i, text) in lines.into_iter().enumerate() {
            hud.text.push(TextRun { id: i as u64 + 1, text, position: [20.0, 16.0 + 26.0 * i as f32], bounds: [0.0, 0.0, w as f32, h as f32],
                font_size: 20.0, color: [255, 255, 255, 230], font: FontFace::Body, align: TextAlign::Left, width: w as f32 });
        }
    }

    fn forward(&self) -> Vec3 { look(self.yaw, self.pitch) }
}

/// Work off the frame: on its own thread natively. A browser build has no
/// threads (and GPU objects cannot cross them there), so it runs at once.
#[cfg(not(target_arch = "wasm32"))]
fn background(work: impl FnOnce() + Send + 'static) { std::thread::spawn(work); }
#[cfg(target_arch = "wasm32")]
fn background(work: impl FnOnce() + 'static) { work() }

fn look(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos())
}

impl Game for Fly {
    fn local_players(&self) -> usize { 1 }

    // This is a renderer inspection demo: changing resolution or density while
    // judging LOD hides failures. Keep the requested quality stable by default.
    fn quality_policy(&self) -> app::QualityPolicy { app::QualityPolicy { fixed: true, ..Default::default() } }

    fn pointer(&mut self, pointer: Pointer, _size: [u32; 2]) { self.wheel += pointer.wheel; }

    fn tick(&mut self, c: &[Controls]) {
        let dt = 1.0 / TICK_HZ;
        let c: Controls = c[0];
        self.ticks += 1;
        self.tree_controls();
        self.prev = self.pos;
        let pitch = (self.pitch + c.look[1]).clamp(-1.5, 1.5);
        self.turn = (-c.look[0], pitch - self.pitch);
        self.yaw -= c.look[0];
        self.pitch = pitch;
        let steps = std::mem::take(&mut self.wheel) + if c.pressed.has(Buttons::UP) { 1.0 } else { 0.0 } - if c.pressed.has(Buttons::DOWN) { 1.0 } else { 0.0 };
        if steps != 0. { self.tree_speed((self.speed * 1.25f32.powf(steps)).clamp(1.0, 4000.0)); }
        let boost = if c.held.has(Buttons::RIGHT_SHOULDER) { 6.0 } else { 1.0 };
        let fwd = self.forward();
        let right = Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin());
        let lift = (c.held.has(Buttons::SOUTH) as i32 - c.held.has(Buttons::LEFT_SHOULDER) as i32) as f32;
        self.pos += (fwd * c.mv[1] + right * c.mv[0] + Vec3::Y * lift) * self.speed * boost * dt;
        let floor = self.ground(self.pos.x, self.pos.z);
        match self.hug {
            Some(h) => self.pos.y = floor + h,
            None => self.pos.y = self.pos.y.max(floor + 1.7),
        }
        if c.pressed.has(Buttons::WEST) { self.throw_stone(); }
    }

    fn scene_tuning(&self) -> Option<&app::editor::SceneTuning> { self.inspector.as_ref().map(|t| &t.panel) }
    fn scene_tuning_mut(&mut self) -> Option<&mut app::editor::SceneTuning> { self.inspector.as_mut().map(|t| &mut t.panel) }
    fn editor_shortcut(&self,key:u8)->Option<(&'static str,bool)> {
        if let Some(t) = &self.inspector {
            if key == 12 { return Some(("Bomen", t.panel.is_open())); }
            return self.water_view(key).map(|(name, _)| (name, false));
        }
        Some(match key {11=>("Lowland",self.style==1),10=>("Alpine",self.style==2),9=>("Seed",false),8=>("Jump",false),7=>("Hug",self.hug.is_some()),6=>("Biome",false),12=>("Default",self.style==0),_=>return None})
    }
    fn function_key(&mut self, n: u8) -> bool {
        if let Some(t) = &mut self.inspector {
            if n != 12 { return self.jump_to_water(n); }
            t.panel.set_visible(!t.panel.is_open());
            return true;
        }
        let style = match n { 12 => Some(0), 11 => Some(1), 10 => Some(2), 6 => Some((self.style + 1) % STYLES.len()), _ => None };
        let result = match n {
            12 | 11 | 10 | 6 => { self.style = style.unwrap(); self.rebuild() }
            9 => { self.seed += 1; self.rebuild() }
            8 => { self.jump(); Ok(()) }
            7 => { self.hug = match self.hug { Some(_) => None, None => Some(1.7) }; Ok(()) }
            5 => {
                use render::upscale::UpscaleMode as M;
                self.upscale = match self.upscale { M::Native => M::TemporalQuality, M::TemporalQuality => M::TemporalBalanced,
                    M::TemporalBalanced => M::TemporalPerformance, _ => M::Native };
                Ok(())
            }
            _ => return false,
        };
        self.last_action = match n {
            12 | 11 | 10 | 6 => format!("F{n}: {} requested", STYLES[self.style]),
            9 => format!("F9: seed {} requested", self.seed),
            8 => format!("F8: jumped to x {:.0}, z {:.0}", self.pos.x, self.pos.z),
            7 => format!("F7: ground hug {}", if self.hug.is_some() { "on" } else { "off" }),
            5 => format!("F5: upscaling {}", self.upscale.as_str()),
            _ => unreachable!(),
        };
        if let Err(e) = result { self.last_action = format!("F{n}: {e}"); }
        println!("terrain input: {}", self.last_action);
        // Rise above the new ground only once it shows (lift_on_swap).
        if matches!(n,12|11|10|9|6) { self.lift_on_swap = true; }
        true
    }

    fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        if self.gpu.is_none() { self.gpu = Some(frame.gpu.clone()); }
        // The first scene is waited for; later ones swap in when ready.
        let ready = match &self.building {
            Some(rx) if self.terrain.is_none() && !self.patient => Some(rx.recv().map_err(|e| e.to_string())),
            Some(rx) => match rx.try_recv() {
                Err(TryRecvError::Disconnected) if self.terrain.is_none() => return Err("the first scene failed to build".into()),
                built => built.ok().map(Ok),
            },
            None => None,
        };
        if let Some(built) = ready {
            self.building = None;
            let (prebuilt, mut scene, light, pool, area, extra) = built??;
            self.extra = extra;
            let world_at = Some(area.centre);
            self.sites = area.sites;
            self.sites_building = None;
            self.grass_cells = area.grass;
            self.forest_at=world_at;self.forest_building=None;self.sun_building=None;
            self.forest_material=scene.materials.iter().find(|m|m.flags&TERRAIN!=0 && m.scale<0.)
                .map(|m|{let i=(-m.scale-1.).round()as usize+2;(i,scene.materials[i])});
            self.warmed = prebuilt.is_some();
            match prebuilt {
                Some((renderer, terrain)) => { frame.set_renderer(renderer); self.terrain = Some(terrain); }
                None => { frame.set_scene(&scene, &light); self.terrain = Some(ProceduralTerrain::new(pool, self.terrain_settings)); }
            }
            (self.cards, self.card_fade) = area.cards.unzip();
            if let Some(cards) = &mut self.cards { cards.install(&mut scene); }
            // Another land has other trees.
            if self.shown != self.building_for { self.felling.clear(); }
            self.felling.replanted();
            self.felled_planted = 0;
            // Patch choice on its own thread: 2 to 5 ms a frame over mountains.
            if let Some(terrain) = &mut self.terrain { terrain.select_in_background(); }
            if let (Some(t), Some(stand)) = (&mut self.inspector, area.stand) {
                t.install(stand, scene);
            } else {
                // Freeing the finished scene's arrays held the first frame up for 15 ms.
                background(move || drop(scene));
            }
            self.light = light;
            self.world_at = world_at;
            self.shown = self.building_for;
            if self.lift_on_swap && self.shown == (self.seed, self.style) {
                self.lift_on_swap = false;
                let floor = self.ground(self.pos.x, self.pos.z);
                self.pos.y = self.pos.y.max(floor + 30.0);
                self.prev = self.pos;
            }
            if std::mem::take(&mut self.stale) { self.rebuild()?; }
        }
        if self.building.is_none() && self.world_stale() { self.rebuild()?; }
        // The distant forest spans 8 km. Move its grid independently of the
        // small grass disc so terrain sampling never delays a near-tree swap.
        if self.building.is_none() {
            if let Some(sites) = self.sites_building.as_ref().and_then(|rx| rx.try_recv().ok()) {
                let renderer = frame.renderer().ok_or("forest sites have no renderer")?;
                renderer.update_aux_words(frame.gpu, sites.offset(), sites.words())?;
                self.sites = Some(sites);
                self.sites_building = None;
            }
            let centre = Vec2::new(self.pos.x, self.pos.z);
            if let Some(mut sites) = self.sites.take_if(|s| s.centre().distance(centre) > 512.) {
                let (tx, rx) = channel();
                background(move || {
                    sites.recenter(centre);
                    let _ = tx.send(sites);
                });
                self.sites_building = Some(rx);
            }
        }
        if self.building.is_none() && (self.built_world.trees || self.built_world.grass) {
            if let Some(update)=self.forest_building.as_ref().and_then(|rx|rx.try_recv().ok()) {
                match update {
                    // A treeless starting point can have a much smaller
                    // pool than the valley below. Keep drawing during the
                    // rebuild and reserve for the new population there.
                    ForestUpdate::Grow => self.rebuild()?,
                    ForestUpdate::Cards(centre, mut cards, planted) => {
                        planted?;
                        cards.flush(frame.gpu, frame.renderer().ok_or("forest streaming has no renderer")?)?;
                        self.cards = Some(*cards);
                        self.felling.replanted();
                        self.forest_at = Some(centre);
                        self.forest_building = None;
                    }
                    ForestUpdate::Roots(centre, roots) => match self.cards.take() {
                        Some(mut cards) if cards.fits(&roots) => {
                            let (tx, rx) = channel();
                            background(move || {
                                let planted = cards.replant(&roots);
                                let _ = tx.send(ForestUpdate::Cards(centre, Box::new(cards), planted));
                            });
                            self.forest_building = Some(rx);
                        }
                        cards => { self.cards = cards; self.forest_building = None; self.rebuild()?; }
                    },
                    ForestUpdate::Replace(centre, grass, roots) => {
                        let renderer = frame.renderer().ok_or("forest streaming has no renderer")?;
                        let started = web_time::Instant::now();
                        let stats = renderer.commit_gpu_forest_roots(frame.gpu, roots?)?;
                        self.grass_cells = grass;
                        if let Some((index, mut material)) = self.forest_material && material.flags & 1 != 0 {
                            material.tint[2] = centre.x;
                            material.roughness = centre.z;
                            renderer.update_materials(frame.gpu, index, &[material])?;
                            self.forest_material = Some((index, material));
                        }
                        eprintln!("forest stream: {} enqueue_cpu_ms={:.2}", serde_json::to_string(&stats).unwrap(), started.elapsed().as_secs_f64()*1000.);
                        self.forest_at = Some(centre);
                        self.forest_building = None;
                    }
                }
            }
            if self.building.is_none() && self.forest_building.is_none() && (self.forest_at.is_none_or(|p|(p-self.pos).with_y(0.).length()>self.built_world.recentre())
                || (self.cards.is_none() && self.felled_planted != self.felling.len())) {
                let Some(renderer)=frame.renderer() else {return Err("forest streaming has no renderer".into());};
                let preparation = if self.cards.is_some() { None } else { Some(renderer.gpu_forest_population_seed()?) };
                let felled = if self.cards.is_some() { Vec::new() } else { self.felling.ids() };
                self.felled_planted = self.felling.len();
                let (tx,rx)=channel();let (seed,style,centre)=(self.seed,self.style(),self.pos);
                let biome=environment(self.style).biome;let world=World {tree_density:self.world.tree_density/0.6*biome.tree_density,..self.world};let track=self.current_track().cloned();let lands=self.lands();
                let mut grass = std::mem::take(&mut self.grass_cells);
                background(move || {
                    let mut roots = forest(seed, &style, &lands, centre, world, track.as_ref(), &mut grass);
                    if !felled.is_empty() { roots.retain(|r| felled.binary_search(&r.id).is_err()); }
                    let update = match preparation {
                        None => ForestUpdate::Roots(centre, roots),
                        Some(seed) if roots.len() <= seed.capacity() => ForestUpdate::Replace(centre, grass, seed.prepare(&roots)),
                        _ => ForestUpdate::Grow,
                    };
                    let _ = tx.send(update);
                });
                self.forest_building=Some(rx);
            }
        }
        if self.building.is_none() {
            if let Some((centre,heightfield,sun))=self.sun_building.as_ref().and_then(|rx|rx.try_recv().ok()) {
                let gpu=frame.gpu.clone();
                if let Some(renderer)=frame.renderer_mut(){renderer.update_baked_terrain_sun(&gpu,heightfield,&sun)?;}
                self.world_at=Some(centre);self.sun_building=None;
            }
            if self.sun_building.is_none() && self.world_at.is_none_or(|p|(p-self.pos).with_y(0.).length()>SHADOW_RECENTRE) {
                let (tx,rx)=channel();let (seed,style,centre,sun)=(self.seed,self.style(),self.pos,self.light.sun_dir);let track=self.current_track().cloned();
                background(move||{let (field,visibility)=procedural_terrain::sun_heightfield(seed,&style,track.as_deref(),[centre.x,centre.z],SHADOW_SIZE,SHADOW_CELL,sun);let _=tx.send((centre,field,visibility));});
                self.sun_building=Some(rx);
            }
        }
        let pos = self.prev.lerp(self.pos, frame.alpha);
        let cam = self.camera(pos, frame.alpha);
        let time = (self.ticks as f32 - 1.0 + frame.alpha) / TICK_HZ;
        if let Some(t) = &mut self.inspector { t.update(frame, pos, time)?; }
        let [w, h] = frame.size;
        // Sharp sun shadow reaches about four times the height above the
        // ground, in steps of sqrt(2) (each step resizes the map), at most out
        // to the trees: from 600 m up its edge read as a ring in the forest.
        if let Some(renderer)=frame.renderer() {
            if self.inspector.is_none() && (self.built_world.trees || self.built_world.grass)
                && let Some(runtime) = renderer.gpu_forest_runtime() {
                runtime.set_variant_fade_camera(pos.to_array());
            }
            if let Some(cards) = &mut self.cards {
                let poses = self.felling.poses(self.seconds.unwrap_or(f64::from(time)));
                if !poses.is_empty() { cards.pose(frame.gpu, renderer, &poses)?; }
            }
            if let Some(fade) = &mut self.card_fade { card_forest::follow(fade, frame.gpu, renderer, pos)?; }
            // A rebuilt renderer starts native: apply the mode to each one.
            if let Err(e)=renderer.set_upscale(frame.gpu,self.upscale) {
                self.last_action=format!("upscaling {} unavailable: {e}",self.upscale.as_str());
                self.upscale=render::upscale::UpscaleMode::Native;
            }
            let above=(pos.y-self.ground(pos.x,pos.z)).max(0.0);
            let steps=(2.0*(4.0*above/180.0).max(1.0).log2()).ceil();
            renderer.set_shadow_reach((180.0*2f32.powf(steps/2.0)).min(self.world.tree_radius.min(SHADOW_REACH_MAX).max(180.0)));
            // Centre the sun maps on the ground under the camera, not on the
            // camera: seen from the sun, a map round the eye lands height /
            // tan(sun elevation) downsun on the ground, so 16 m up the sharp
            // near map missed the ground below and the closest shadows blurred.
            let foot=Vec3::new(pos.x,pos.y-above,pos.z);
            let _=renderer.set_lighting_focus(&[foot]);
            // One wind field for trees and grass, on simulation time so a replay sways the same.
            renderer.set_wind(frame.gpu,&render::wind::WindState{time_seconds:f64::from((self.ticks as f32-1.0+frame.alpha).max(0.0)/TICK_HZ),strength:self.wind,
                direction:self.inspector.as_ref().map_or_else(|| render::wind::WindState::default().direction, |t|t.direction()),
                ..Default::default()})?;
        }
        if let (Some(terrain), Some(renderer)) = (self.terrain.as_mut(), frame.renderer()) {
            let started=web_time::Instant::now();
            let views: Vec<TerrainView> = if !self.terrain_views.is_empty() { self.terrain_views.clone() } else if self.views.is_empty() { vec![TerrainView::new(&cam, w, h)] } else { self.views.iter().map(|c| TerrainView::new(c, w, h)).collect() };
            self.stats = terrain.update(frame.gpu, renderer, &views)?;
            self.last_updates=[started.elapsed().as_secs_f64()*1000.0,0.0];
        }
        // Scene frames only: with the debug menu open the HUD redraws faster.
        self.fps = frame.scene_fps;
        self.worst_ms = frame.scene_worst_ms;

        let mut hud = HudDrawList::new(frame.size);
        if !std::env::args().any(|a| a == "--no-hud") {
            if let Some(t) = &self.inspector { t.hud(&mut hud, self.has_water_views()); }
            else { self.terrain_hud(&mut hud, pos); }
        }
        let mut light = self.light.clone();
        if let Some(t) = &self.inspector { light.snow = t.winter(); }
        light.time = time;
        // KERN_LIGHT_DEBUG=N: the renderer's lighting debug view (1 sky
        // visibility, 2 albedo, 3 direct, 4 indirect, 5 specular), for crops.
        if let Some(d) = std::env::var("KERN_LIGHT_DEBUG").ok().and_then(|d| d.parse().ok()) { light.debug = d; }
        Ok(Draw { cameras: vec![cam], light, hud })
    }

    fn debug(&self) -> (Vec<DebugMenu>, Vec<DebugControl>) {
        if self.inspector.is_some() { return Default::default(); }
        let menu = vec![DebugMenu { id: MENU, parent: None, label: "Terrain fly".into(), help: "Trees, grass and terrain LOD. Trees and grass rebuild the scene in the background.".into() }];
        let toggle = |id, label: &str, value, help: &str| DebugControl { id, label: label.into(), value: DebugValue::Toggle(value), enabled: true, menu: Some(MENU), advanced: false, help: help.into() };
        let number = |id, label: &str, value: f64, (min, max, step, decimals): (f64, f64, f64, u8), unit: &str, help: &str| DebugControl {
            id, label: label.into(), value: DebugValue::Number { value, min, max, step, decimals, unit: unit.into() }, enabled: true, menu: Some(MENU), advanced: false, help: help.into() };
        let w = &self.world;
        let t = &self.terrain_settings;
        (menu, vec![
            toggle(TREES, "Trees", w.trees, "Spruce forest around the camera."),
            number(TREE_DENSITY, "Tree density", f64::from(w.tree_density) * 100.0, (5.0, 100.0, 5.0, 0), "%", "Share of forest ground that grows a tree."),
            number(BRANCH_SLOTS, "GPU branch budget", f64::from(w.branch_slots), (256.0, 131072.0, 1024.0, 0), "", "Shared resident branch capacity; the GPU selects detail for all trees."),
            number(TREE_RADIUS, "Tree radius", f64::from(w.tree_radius), (200.0, 3000.0, 100.0, 0), "m", "Trees are placed this far around the camera."),
            toggle(GRASS, "Grass in scene", w.grass, "Streams shared articulated grass cells; GPU selects source or voxel detail. The Grass menu only hides it."),
            number(CELL_PX, "Terrain cell size", f64::from(t.cell_pixels), (4.0, 96.0, 4.0, 0), "px", "Largest projected terrain cell before a patch splits."),
            number(ERROR_PX, "Terrain error", f64::from(t.error_pixels), (0.25, 12.0, 0.25, 2), "px", "Largest projected height error before a patch splits."),
        ])
    }

    fn debug_action(&mut self, action: DebugAction) {
        if self.inspector.is_some() { return; }
        match action {
            DebugAction::ResetDefaults => { self.world = World::default(); self.terrain_settings = Settings::default(); }
            DebugAction::SetToggle { id: TREES, value } => self.world.trees = value,
            DebugAction::SetToggle { id: GRASS, value } => self.world.grass = value,
            DebugAction::SetNumber { id: TREE_DENSITY, value } => self.world.tree_density = (value / 100.0).clamp(0.05, 1.0) as f32,
            DebugAction::SetNumber { id: BRANCH_SLOTS, value } => self.world.branch_slots = value.clamp(256.0, 131072.0) as u32,
            DebugAction::SetNumber { id: TREE_RADIUS, value } => self.world.tree_radius = value.clamp(200.0, 3000.0) as f32,
            DebugAction::SetNumber { id: CELL_PX, value } => self.terrain_settings.cell_pixels = value.clamp(4.0, 96.0) as f32,
            DebugAction::SetNumber { id: ERROR_PX, value } => self.terrain_settings.error_pixels = value.clamp(0.25, 12.0) as f32,
            _ => return,
        }
        if let Some(t) = &mut self.terrain { t.settings = self.terrain_settings; }
    }

    fn title(&self) -> Option<String> { if self.inspector.is_some() { return Some("Warp Vegetation".into()); } Some(format!("Terrain fly: {} seed {}", STYLES[self.style], self.seed)) }

    fn debug_stats(&self) -> Vec<(String, String)> {
        let t = &self.stats;
        let above = self.pos.y - self.ground(self.pos.x, self.pos.z);
        let mut lines = vec![
            ("World".into(), format!("{} seed {}", STYLES[self.style], self.seed)),
            ("Camera".into(), format!("x {:.0} z {:.0}, {:.0} m up, {:.0} m/s", self.pos.x, self.pos.z, above, self.speed)),
            ("Terrain".into(), format!("{} patches, finest level {}, lod x{:.2}", t.patches, t.finest_level, t.lod_scale)),
            ("Streaming".into(), format!("{} built, {} freed, {} pending, {} overflow", t.built, t.freed, t.pending, t.overflow)),
            ("Terrain CPU".into(), format!("{:.2} ms quadtree update", self.last_updates[0])),
        ];
        if self.building.is_some() {
            lines.push(("Rebuilding".into(), format!("{} seed {}, {:.0} s", STYLES[self.building_for.1], self.building_for.0, self.building_started.elapsed().as_secs_f32())));
        }
        lines
    }

    fn state(&self) -> Option<String> {
        let g = self.sample(self.pos.x, self.pos.z);
        let mut state = serde_json::json!({
            "style": STYLES[self.style], "seed": self.seed, "pos": self.pos.to_array(),
            "trees": self.inspector.is_some() || self.built_world.trees, "grass": self.built_world.grass, "tree_density": self.world.tree_density, "tree_radius_m": self.world.tree_radius, "branch_slots": self.world.branch_slots, "vegetation_backend": "gpu",
            "yaw_deg": self.yaw.to_degrees(), "pitch_deg": self.pitch.to_degrees(),
            "above_ground_m": self.pos.y - g.pos.y, "speed": self.speed, "ground_hug": self.hug, "fps": self.fps,
            "terrain": {"patches": self.stats.patches, "overflow": self.stats.overflow, "finest_level": self.stats.finest_level, "lod_scale": self.stats.lod_scale},
            "ground": {"rock": g.rock, "scree": g.scree, "snow": g.snow, "water": g.water, "slope_deg": g.up.clamp(0.0, 1.0).acos().to_degrees()},
            "repro": format!("teleport {:.1} {:.1} {:.1} | look {:.1} {:.1}", self.pos.x, self.pos.z, self.pos.y - g.pos.y, self.yaw.to_degrees(), self.pitch.to_degrees()),
        });
        if let Some(t) = &self.inspector { t.describe(&mut state); }
        Some(state.to_string())
    }

    fn command(&mut self, cmd: &str) -> Result<String, String> {
        let parts: Vec<&str> = cmd.split_whitespace().collect();
        match parts.as_slice() {
            ["help"] => Ok("teleport X Z [HEIGHT_ABOVE] | look YAW PITCH | style default|lowland|alpine | seed N".into()),
            ["teleport", x, z, rest @ ..] => {
                let (x, z): (f32, f32) = (x.parse().map_err(|_| "x")?, z.parse().map_err(|_| "z")?);
                let above: f32 = rest.first().map(|h| h.parse().map_err(|_| "height")).transpose()?.unwrap_or(60.0);
                self.pos = Vec3::new(x, self.ground(x, z) + above, z);
                self.prev = self.pos;
                Ok(format!("at {:?}", self.pos))
            }
            ["look", yaw, pitch] => {
                self.yaw = yaw.parse::<f32>().map_err(|_| "yaw")?.to_radians();
                self.pitch = pitch.parse::<f32>().map_err(|_| "pitch")?.to_radians();
                Ok("ok".into())
            }
            ["style", name] => {
                self.style = STYLES.iter().position(|s| s == name).ok_or("no such style")?;
                self.rebuild()?;
                Ok("ok".into())
            }
            ["seed", n] => { self.seed = n.parse().map_err(|_| "seed")?; self.rebuild()?; Ok("ok".into()) }
            _ => Err(format!("unknown command {cmd}; try help")),
        }
    }
}

impl Default for World {
    // 32768 slots (6 November, settled pages): forest 25.2 -> 22.2 ms, near 21.0 -> 17.3,
    // mostly voxel splat walk and occluder cull; 541 of 2.2M splats over 2 px.
    // 65536 (9 November, swiss spruce forest): 32768 refused ~43k refinements a
    // frame and left 15-40 px voxel discs at 40-100 m (Joep: 'te grote
    // balletjes'); doubling makes them ~1.8x smaller for ~2 ms GPU at 1440p,
    // ~3 at 4K. The 2^24 splat store binds next.
    fn default() -> Self {
        let cards = card_forest::wanted();
        World { arboretum: false, grass: false, trees: true, tree_density: 0.6, tree_radius: if cards { card_forest::RADIUS } else { 2500.0 },
            branch_slots: 65536, buildings: true, clouds: true, cards }
    }
}

/// Terrain textures, the patch pool, the sky, and grass and trees around
/// `centre` as `world` asks, and the shadow heightfield around it. Returns the centre.
/// Metres from floor to floor.
const STOREY: f32 = 3.2;

/// How many storeys the building on plot `k` has: mostly low, some mid-rise,
/// a few towers, so that they hide different amounts of what stands behind.
fn storeys(k: usize, seed: u32) -> u32 {
    let cell = render::placement::Cell::new(k as i32, 0, seed);
    let (kind, pick) = (cell.hash(91), cell.hash(92));
    let (low, high) = if kind < 0.45 { (1, 3) } else if kind < 0.8 { (4, 8) } else { (10, 16) };
    low + (pick * (high - low + 1) as f32) as u32
}

/// A plain block with a floor slab and a ribbon of windows on each storey on
/// every --town plot. The solid body is one box, so it hides what is behind it.
fn buildings(scene: &mut Scene, world: &Constraints, seed: u32, style: &Style) {
    let mut paint = |tint: [f32; 3], roughness: f32| {
        let material = scene.add_material(Material { tint, layer: -1, roughness, flags: 0, scale: 1.0, metal: 0.0 });
        scene.add_mesh(&render::primitives::cube(material).mesh())
    };
    let walls = [paint([0.55, 0.33, 0.24], 0.9), paint([0.62, 0.58, 0.5], 0.9), paint([0.34, 0.36, 0.4], 0.8)];
    let (slab, glass, roof) = (paint([0.7, 0.7, 0.68], 0.8), paint([0.06, 0.09, 0.12], 0.15), paint([0.2, 0.2, 0.21], 0.95));
    // Opaque buildings hide forest before it is selected, like the land and
    // any other rigid opaque geometry (frame.rs, "foliage seed"). The category
    // is only a label; --no-building-occlusion (in main) is the A/B switch.
    let category = GeometryCategory::Structures;
    let mut block = |mesh: usize, at: Vec2, yaw: f32, bottom: f32, size: Vec3| {
        let centre = Vec3::new(at.x, bottom + size.y * 0.5, at.y);
        scene.add_classified_instance(mesh, glam::Affine3A::from_scale_rotation_translation(size, glam::Quat::from_rotation_y(-yaw), centre), category);
    };
    for (k, plot) in world.shapes.chunks_exact(4).enumerate() {
        let at = plot.iter().sum::<Vec2>() / 4.0;
        let (along, across) = (plot[1] - plot[0], plot[3] - plot[0]);
        let yaw = along.y.atan2(along.x);
        let (wide, deep) = (along.length() - 6.0, across.length() - 5.0);
        let floors = storeys(k, seed);
        let ground = world.height(at.x, at.y, seed, style);
        let top = ground + floors as f32 * STOREY;
        block(walls[k % walls.len()], at, yaw, ground - 1.0, Vec3::new(wide, top - ground + 1.0, deep));
        for floor in 0..floors {
            let level = ground + floor as f32 * STOREY;
            block(glass, at, yaw, level + 1.0, Vec3::new(wide + 0.1, 1.4, deep + 0.1));
            block(slab, at, yaw, level + 2.9, Vec3::new(wide + 0.5, 0.3, deep + 0.5));
        }
        block(roof, at, yaw, top, Vec3::new(wide + 0.5, 0.5, deep + 0.5));
    }
}

fn build_scene(seed: u32, style: Style, lands: &render::biome::Lands, env: &render::biome::Environment, palette: &VegetationStyle, sun: (f32, f32), centre: Vec3, world: World, track: Option<Arc<Constraints>>, patches: u32) -> Built {
    let mut grass = GrassCells::default();
    // A forest of grown pines paints its far part with their measured crowns
    // (cover, height, colour) instead of the biome's generic canopy.
    let measured;
    let palette = match (world.trees && (pine_forest().is_some() || pine_ages() || grown())).then(|| cooked_flora(lands)) {
        Some(Ok(plants)) if std::env::var("KERN_FAR_FOREST_MEASURED").map_or(true, |v| v != "0") => {
            // The canopy only: a flora's understory is not seen from afar.
            let forest = if grown() && !pine_ages() && pine_forest().is_none() {
                let shares = lands.biomes.iter().filter_map(|b| b.flora.grown).flat_map(|g|
                    g.trees.iter().map(|p| p.share).chain(std::iter::repeat_n(0., g.shrubs.len()))
                );
                palette.forest.measured_weighted(plants.iter().zip(shares).filter_map(|(p, share)| Some((p.proxy()?, share))))
            } else {
                palette.forest.measured_weighted(plants.iter().filter_map(|p| Some((p.proxy()?, 1.))))
            };
            measured = VegetationStyle { forest, ..*palette };
            eprintln!("far forest from measured canopy: {:?}", measured.forest);
            &measured
        }
        _ => palette,
    };
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../games/sideways/assets");
    let root = world.arboretum.then(|| arboretum::data().join("textures"))
        .filter(|dir| dir.is_dir()).unwrap_or_else(|| assets.join("textures"));
    let mut scene = Scene::default();
    // Layers in the order terrain_surface.wgsl reads them.
    let t0 = scene.add_texture(&root.join("grass_ground_albedo.jpg"))?;
    scene.add_texture(&root.join("forest_leaves_02_albedo.jpg"))?;
    scene.add_texture(&root.join("forest_ground_04_albedo.jpg"))?;
    scene.add_texture(&root.join("rock_face_03_albedo.jpg"))?;
    scene.add_texture_with_normal_encoding(&root.join("gravel_ground_01_albedo.jpg"), render::scene::NormalEncoding::SrgbTransferred)?;
    scene.add_texture(&root.join("mossy_rock_albedo.jpg"))?;
    let material = scene.add_material(Material { tint: [1.0; 3], layer: t0, roughness: 0.9, flags: TERRAIN | SURFACE, scale: 4.0, metal: 0.0 });
    let mut cards = None;
    if world.trees || world.grass {
        scene.spatial_vegetation_aa = true;
        let roots = forest(seed, &style, lands, centre, world, track.as_ref(), &mut grass);
        if world.card_trees() {
            cards = Some(card_forest::CardForest::load(&mut scene, lands, &roots, &assets.join("trees/cards"), sun.0)?);
        } else {
            recipe_spruces(&mut scene, lands, palette.meadow_dry_season, world, &roots, world.branch_slots)?;
        }
    }
    // Beyond the trees the terrain draws the same forest as colour, out to
    // the horizon.
    let mut layers = procedural_terrain::TerrainLayers { palette: *palette, ..Default::default() };
    // --regions: each region's ground in its own biome's colours.
    if let Some(regions) = track.as_ref().and_then(|w| w.regions.as_ref()) {
        let grounds: Vec<_> = lands.biomes.iter().map(|b| render::biome::Environment { biome: *b, ..*env }.vegetation().ground).collect();
        layers.regions = Some((regions, grounds));
    }
    // Both sides use the outer 15% for the camera-relative coverage change.
    if world.trees {
        let (start, end) = if camera_forest() { world.tree_band() } else { handover_band(world) };
        layers.forest = Some(procedural_terrain::ForestBand {
            centre: [centre.x, centre.z], start, end, density: world.tree_density,
        });
    }
    let mut stand = if world.arboretum {
        layers.forest = Some(arboretum::band(Vec2::new(centre.x, centre.z)));
        Some(arboretum::Stand::load(&mut scene, seed, *env, material, Vec2::new(centre.x, centre.z), world.branch_slots)?)
    } else { None };
    if world.arboretum && let Some(forest) = &mut scene.gpu_forest {
        // Terrain writes a fixed vertex prefix after the model catalog. Keep
        // space for both that prefix and the paged copies of all 24 forms.
        let prefix = scene.vertices.len() as u32;
        forest.source_budget.vertices = forest.source_budget.vertices.max(patches * 81 + 2 * prefix);
        // All 24 models are selectable without notice. Load their cuts before
        // presenting the first frame if the device can fit the catalog.
        forest.preload_pages = true;
        forest.page_budget.cells = 4 << 20;
        forest.page_budget.splats = 4 << 20;
        forest.page_budget.index_words = 32 << 20;
        forest.page_budget.uploads = 256;
        forest.page_budget.upload_bytes = 24 << 20;
    }
    let mut pool = layers.build(&mut scene, patches, material, seed, style);
    if world.grass {
        let tint = std::env::var("KERN_GRASS_PROXY").ok().and_then(|v| {
            v.split(',').map(|x| x.trim().parse::<f32>()).collect::<Result<Vec<_>, _>>().ok()?.try_into().ok()
        }).unwrap_or([1.; 3]);
        procedural_terrain::grass_cell_proxy(&mut scene, material, GRASS_FADE, style.grass, palette.meadow_dry_season, tint);
    }
    let mut sites = stand.as_mut().and_then(|s| s.reserve_projections(&mut scene));
    if world.trees && !world.arboretum && camera_forest() {
        procedural_terrain::pair_camera_forest(&mut scene, material, grown());
        // A single recipe flora has a known variant order and one set of
        // weights. Region mixtures and ditch rows use their own placement.
        if let ([biome], Some(cards)) = (lands.biomes.as_slice(), &cards) {
            let weights: Vec<_> = biome.flora.trees.iter().map(|t| t.1).filter(|w| *w > 0.).collect();
            if !biome.flora.tree_rows && let Some(trees) = cards.canopy(&weights) {
                sites = procedural_terrain::canopy_forest_sites(&mut scene, material, &trees,
                    biome.flora.tree_scale, Vec2::new(centre.x, centre.z), track.clone());
            }
        } else if let [biome] = lands.biomes.as_slice() && !grown() && !biome.flora.tree_rows {
            let plants = cooked_flora(lands)?;
            let canopy = biome.flora.trees.iter().filter(|(_, w)| *w > 0.)
                .zip(plants).map(|((_, w), plant)| Some((plant.proxy()?, *w)))
                .collect::<Option<Vec<_>>>();
            if let Some(trees) = canopy {
                sites = procedural_terrain::recipe_forest_sites(&mut scene, material, &trees,
                    biome.flora.tree_scale, Vec2::new(centre.x, centre.z), track.clone());
            }
        }
    }
    let (start, end) = world.tree_band();
    let cards = cards.map(|cards| (cards, procedural_terrain::StripFade::new(&mut scene, [centre.x, centre.z], start, end)));
    // The --track road: the land bends to it, and its pixels draw gravel.
    if let Some(w) = track.clone() {
        // A game that brings its own pads (Fly::pads) builds its own scene.
        if world.buildings && !std::env::args().any(|a| a == "--no-buildings") { buildings(&mut scene, &w, seed, &style); }
        procedural_terrain::road_surface(&mut scene, material, &w);
        pool = procedural_terrain::constrain(&mut scene, w);
    }
    let mut light = Lighting::default();
    // Sunlit valleys bounce light onto the slopes facing away from the sun:
    // with the default 0.15 a lee slope 3 km out rendered near black.
    let atmosphere = Atmosphere { ground_albedo: glam::DVec3::splat(0.25), ..Atmosphere::default() };
    let sky = AtmosphereCache::default().get_or_bake(&atmosphere, SolarState::from_degrees(sun.0 as f64, sun.1 as f64)?, BakeQuality::default())?;
    sky.apply(&mut scene, &mut light);
    // Sun visibility baked on a coarse heightfield shades the valleys behind
    // mountains past the reach of the shadow maps.
    (scene.heightfield, scene.terrain_sun) = procedural_terrain::sun_heightfield(seed, &style, track.as_deref(), [centre.x, centre.z], SHADOW_SIZE, SHADOW_CELL, light.sun_dir);
    scene.terrain_visibility_complete = true;
    scene.world_terrain_visibility = true;
    // A light summer haze (~60 km visibility): distant lee slopes
    // and forests fade towards the sky instead of staying near black.
    // With the sky volume (the default) aerial perspective integrates the
    // same atmosphere as the sky instead; this fog is then off.
    light.fog_density = 0.00005;
    light.fog_end = 60000.0;
    // Fair-weather cumulus with their shadows, drifting with the clock, and
    // aerial perspective. --no-clouds keeps only the aerial perspective,
    // --light sky_volume=0 the earlier distance fog.
    light.sky_volume = Some(render::sky_volume::SkyVolume {
        clouds: (world.clouds && !std::env::args().any(|a| a == "--no-clouds")).then(|| env.biome.clouds().unwrap_or_default()), ..Default::default() });
    // TAA reprojects with per-pixel motion vectors (wind and parts too):
    // turning the camera, foliage shimmers about 75 % less than without it
    // (motion pan test, playtest cameras 3 and 4). Its history converges
    // slowly (blend 0.04) and is barely sharpened, which re-adds shimmer.
    // --taa 0 turns it off.
    let low = std::env::args().collect::<Vec<_>>().windows(2).any(|w| w[0] == "--profile" && w[1] == "low");
    light.taa = std::env::args().collect::<Vec<_>>().windows(2).find(|w| w[0] == "--taa").and_then(|w| w[1].parse().ok()).unwrap_or(if low { 0.0 } else { 1.0 });
    light.taa_blend = 0.04;
    light.sharpen = 0.2;
    // Expose for bark and the underside of crowns at eye height.
    if world.arboretum {
        light.ev100 = 13.1;
        light.water = !render::switches::WATER.off();
    }
    // --light key=value[,key=value]: Lighting::set, for look and TAA tuning.
    // Under a closed rainforest canopy the eye adapts, but not all the way: at
    // the open-sky exposure the understory was near black, and followed in
    // full its deep shade looked like an overcast field.
    if world.trees && style.forest_cover > 0.5 {
        light.auto_exposure = Some(render::auto_exposure::AutoExposure { adaptation: 0.85, ..Default::default() });
        // Warm shafts at low sun, cooler scattered light in the understory.
        let low_sun = (1.0 - light.sun_dir.y).clamp(0.0, 1.0);
        light.sun_color *= Vec3::ONE.lerp(Vec3::new(1.0, 0.83, 0.60), low_sun);
        light.froxel_fog = Some(render::froxel_fog::FroxelFog {
            albedo: Vec3::new(0.80, 0.96, 1.0), ambient: 0.22,
            ..render::froxel_fog::FroxelFog::forest()
        });
        light.sun_bounce = 1.5; // sunlit spots, and some for the light's further bounces
    }
    for kv in std::env::args().collect::<Vec<_>>().windows(2).filter(|w| w[0] == "--light").flat_map(|w| w[1].split(',').map(String::from).collect::<Vec<_>>()) {
        if let Err(e) = light.set(&kv) { eprintln!("--light {kv}: {e}"); }
    }
    Ok((scene, light, pool, ForestArea { centre, grass, stand, sites, cards }))
}

/// The renderer for `scene`, built on the scene thread: the swap then
/// costs the frame nothing instead of ~300 ms of uploads. (Also warming it
/// up with a first terrain update and a small frame did not measurably help
/// and competed with the live frames for the GPU.)
fn renderer_for(gpu: &render::Gpu, scene: &Scene, light: &Lighting, pool: procedural_terrain::TerrainSpec, settings: Settings) -> (render::Renderer, ProceduralTerrain) {
    (render::Renderer::new(gpu, scene, light), ProceduralTerrain::new(pool, settings))
}

/// Shared recipes are cooked once per set of biomes, independently of world population.
/// --pine-ages: the forest is replaced by one Jeffrey pine per age, in a row
/// north of the start, grown by render::plant_growth.
const PINE_AGES: [u32; 9] = [3, 6, 12, 25, 50, 80, 120, 200, 300];
fn pine_ages() -> bool { std::env::args().any(|a| a == "--pine-ages") }

/// --pine-forest [TUNING.json]: every forest tree is a grown Jeffrey pine,
/// one of these ages, from pine-lab's tuning file (default
/// games/pine-lab/tuning.json; missing rules keep the defaults).
const FOREST_AGES: [u32; 8] = [5, 9, 14, 20, 28, 38, 48, 55];
/// A closed spruce stand is mostly grown trees: fewer saplings.
const SPRUCE_AGES: [u32; 8] = [12, 18, 24, 30, 36, 42, 48, 55];
fn forest_ages() -> [u32; 8] { if spruce_forest() { SPRUCE_AGES } else { FOREST_AGES } }
/// --spruce-forest [TUNING.json]: the same with grown Norway spruce
/// (plant_growth::Species::norway_spruce), the swiss forest; without a file
/// the spruce's own rules.
fn pine_forest() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|a| a == "--pine-forest" || a == "--spruce-forest" || a == "--birch-forest" || a == "--oak-forest")?;
    Some(args.get(at + 1).filter(|a| !a.starts_with("--")).map(PathBuf::from)
        .unwrap_or_else(|| if spruce_forest() || birch_forest() || oak_forest() { PathBuf::new() } else { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../games/pine-lab/tuning.json") }))
}
fn spruce_forest() -> bool { std::env::args().any(|a| a == "--spruce-forest") }
/// --birch-forest [TUNING.json]: the same with grown silver birch.
fn birch_forest() -> bool { std::env::args().any(|a| a == "--birch-forest") }
/// --oak-forest [TUNING.json]: the same with grown English oak.
fn oak_forest() -> bool { std::env::args().any(|a| a == "--oak-forest") }
/// --grown: the biomes' own grown floras (render::biome::Flora::grown,
/// render::grown_flora) instead of the recipe trees and shrubs. The jungle
/// and temperate styles have one.
fn grown() -> bool { std::env::args().any(|a| a == "--grown") }

/// How many tree and shrub variants the forest uses (grass follows them).
fn flora_count(lands: &render::biome::Lands) -> usize {
    if pine_ages() { PINE_AGES.len() } else if pine_forest().is_some() { FOREST_AGES.len() } else if grown() { lands.grown().len() } else { lands.species().len() }
}

fn cooked_flora(lands: &render::biome::Lands) -> Result<&'static Vec<CookedPlant>, String> {
    if let Some(path) = pine_forest() {
        static FOREST: std::sync::OnceLock<Result<Vec<CookedPlant>, String>> = std::sync::OnceLock::new();
        let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../build/cook-cache");
        return FOREST.get_or_init(|| {
            let (mut species, mut look) = if spruce_forest() {
                (render::plant_growth::Species::norway_spruce(), render::plant_growth_assembly::Look::norway_spruce())
            } else if birch_forest() {
                (render::plant_growth::Species::silver_birch(), render::plant_growth_assembly::Look::silver_birch())
            } else if oak_forest() {
                (render::plant_growth::Species::english_oak(), render::plant_growth_assembly::Look::english_oak())
            } else {
                (render::plant_growth::Species::jeffrey_pine(), render::plant_growth_assembly::Look::jeffrey_pine())
            };
            if path.as_os_str().is_empty() { eprintln!("grown forest: default rules"); } else { match std::fs::read_to_string(&path) {
                Ok(text) => {
                    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                    if let Some(s) = v.get("species") { species = serde_json::from_value(s.clone()).map_err(|e| e.to_string())?; }
                    if let Some(l) = v.get("look") { look = serde_json::from_value(l.clone()).map_err(|e| e.to_string())?; }
                    eprintln!("pine forest: rules from {}", path.display());
                }
                Err(e) => eprintln!("pine forest: {} ({e}); default rules", path.display()),
            } }
            let variants: Vec<_> = forest_ages().iter().map(|&age| (species, age, 1)).collect();
            let started = web_time::Instant::now();
            let cooked = recipe_forest::cook_grown(&variants, &render::plant_growth_assembly::Parts::for_look(&look), look, Some(&cache))?;
            for (c, age) in cooked.iter().zip(forest_ages()) {
                eprintln!("pine forest age {age}: {} in {:.0} ms", if c.loaded { "loaded" } else { "cooked" }, c.millis);
            }
            eprintln!("pine forest: {} variants in {:.1} s", cooked.len(), started.elapsed().as_secs_f64());
            Ok(cooked.into_iter().map(|c| c.plant).collect())
        }).as_ref().map_err(|e| e.clone());
    }
    if pine_ages() {
        static GROWN: std::sync::OnceLock<Result<Vec<CookedPlant>, String>> = std::sync::OnceLock::new();
        let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../build/cook-cache");
        return GROWN.get_or_init(|| {
            let species = render::plant_growth::Species::jeffrey_pine();
            let variants: Vec<_> = PINE_AGES.iter().map(|&age| (species, age, 1)).collect();
            let cooked = recipe_forest::cook_grown(&variants, &render::plant_growth_assembly::Parts::long_needle_pine(),
                render::plant_growth_assembly::Look::jeffrey_pine(), Some(&cache))?;
            for (c, age) in cooked.iter().zip(PINE_AGES) {
                eprintln!("jeffrey pine age {age}: {} in {:.0} ms", if c.loaded { "loaded" } else { "cooked" }, c.millis);
            }
            Ok(cooked.into_iter().map(|c| c.plant).collect())
        }).as_ref().map_err(|e| e.clone());
    }
    type Flora = Vec<CookedPlant>;
    static COOKED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, &'static Flora>>> = std::sync::OnceLock::new();
    let mut map = COOKED.get_or_init(Default::default).lock().unwrap();
    let key = format!("{}{}", if grown() { "grown " } else { "" }, lands.biomes.iter().map(|b| b.name).collect::<Vec<_>>().join("+"));
    if let Some(&flora) = map.get(&key) { return Ok(flora); }
    let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../build/cook-cache");
    if grown() {
        let plants = lands.grown();
        if plants.is_empty() { return Err(format!("--grown: {key} has no grown flora (jungle and temperate do)")); }
        let started = web_time::Instant::now();
        let cooked = render::grown_flora::cook(&plants, Some(&cache))?;
        let loaded = cooked.iter().filter(|c| c.loaded).count();
        eprintln!("{key}: {} plants in {:.1} s, {loaded} from the cache", cooked.len(), started.elapsed().as_secs_f64());
        let flora: &'static Flora = Box::leak(Box::new(cooked.into_iter().map(|c| c.plant).collect()));
        map.insert(key, flora);
        return Ok(flora);
    }
    let species = lands.species();
    let recipes: Vec<_> = species.iter().map(|(_, r)| (*r, 1)).collect();
    let cooked = recipe_forest::cook_variants(&recipes, Some(&cache))?;
    for (c, (name, _)) in cooked.iter().zip(&species) {
        eprintln!("{name}: {} in {:.0} ms", if c.loaded { "loaded" } else { "cooked" }, c.millis);
    }
    let flora: &'static Flora = Box::leak(Box::new(cooked.into_iter().map(|c| c.plant).collect()));
    map.insert(key, flora);
    Ok(flora)
}

// Quality is a rendering requirement, not a performance pressure valve.
fn vegetation_quality_policy()->render::aggregate_lod::Policy {
    render::aggregate_lod::Policy {max_error_pixels:1.,allow_sampled_optics:true,
        measured_source_cuts:false,proxy_pixels:1.,proxy_pixels_from:0.,..Default::default()}
}

fn recipe_spruces(scene:&mut Scene,lands:&render::biome::Lands,season:f32,world:World,roots:&[WorldRoot],branch_slots:u32)->Result<(),String> {
    let cooked=if world.trees {Some(cooked_flora(lands)?)} else {None};
    let cache=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../build/cook-cache");
    let grass=if world.grass {recipe_forest::cook_meadow_cells(&GRASS_VARIANT_SEEDS.map(|seed|(seed,season)),Some(&cache))?} else {Vec::new()};
    for (i,c) in grass.iter().enumerate() {
        eprintln!("grass cell {i}: {} in {:.1} ms, {} placements, {} branches, {} mesh bindings",if c.loaded {"loaded"} else {"cooked"},c.millis,c.plant.stats().placements,c.plant.stats().branches,c.plant.stats().primitive_meshes);
    }
    let species=cooked.into_iter().flat_map(|c|c.iter()).map(|plant|render::foliage_runtime::Species {plant,category:render::scene::GeometryCategory::Trees,deformation:render::foliage_runtime::Deformation::Rigid})
        .chain(grass.iter().map(|c|render::foliage_runtime::Species {plant:&c.plant,category:render::scene::GeometryCategory::Grass,deformation:render::foliage_runtime::Deformation::BasalShear})).collect::<Vec<_>>();
    let policy=vegetation_quality_policy();
    if std::env::args().any(|a|a=="--validate-world") {
        for (index,species) in species.iter().enumerate() {
            println!("vegetation selection evidence {index}: {}",serde_json::to_string(&species.plant.selection_evidence(policy)).map_err(|e|e.to_string())?);
        }
    }
    // Reserve the complete grass domain even when the initial location is
    // bare. Entering a meadow must not overflow an initially tiny population.
    let grass_capacity=if world.grass {((2.*GRASS_RADIUS/recipe_forest::MEADOW_CELL_SIZE).ceil()as usize+3).pow(2)} else {0};
    // Keep spare space for streaming, but don't duplicate a whole dense
    // biome. Each parked root also spends one of the 19-bit owner IDs
    // shared with the species templates and all resident branches.
    let spare = roots.len().min(1 << 16);
    let capacity=(roots.len()+spare).max(grass_capacity).max(16384);
    render::foliage_runtime::plant_species_population(scene,&species,roots,capacity,branch_slots,policy)?;
    if world.grass {
        let forest = scene.gpu_forest.as_mut().unwrap();
        for variant in species.len() - grass.len()..species.len() {
            forest.set_ground_cover_fade(variant, GRASS_FADE[0], GRASS_FADE[1])?;
        }
    }
    if world.trees && camera_forest() {
        let forest = scene.gpu_forest.as_mut().unwrap();
        for (variant, shrub) in shrub_variants(lands, grown()).into_iter().enumerate() {
            let (start, end) = if shrub { world.shrub_band() } else { world.tree_band() };
            if end > 0. { forest.set_variant_fade(variant, start, end)?; }
        }
    }
    // Budget override for reproducible pressure tests; the same cache path is
    // used at every size, including normal gameplay.
    let args=std::env::args().collect::<Vec<_>>();
    if let Some(value)=args.windows(2).find(|a|a[0]=="--splat-budget") {
        let budget=value[1].parse::<u32>().ok().filter(|n|*n>0).ok_or("--splat-budget needs a positive u32")?;
        scene.gpu_forest.as_mut().unwrap().raster_budget=budget;
        println!("Requested vegetation splat budget per consumer class: {budget}; bounded by GPU record capacity");
    }
    // A flora of many big plants needs more voxel pages than the default
    // cache holds; the low profile's view keeps about half as many.
    let grown_cache=(world.trees&&grown()).then(||{
        let mib=render::grown_flora::voxel_cache_mib(lands.grown().len());
        if args.windows(2).any(|a|a[0]=="--profile"&&a[1]=="low") {(mib/2).max(256)} else {mib}.to_string()});
    if let Some(value)=args.windows(2).find(|a|a[0]=="--voxel-cache-mib").map(|a|a[1].clone()).or(grown_cache) {
        let mib=value.parse::<u32>().map_err(|_|"--voxel-cache-mib needs a positive integer")?;
        let bytes=mib.checked_mul(1024*1024).filter(|n|*n>0).ok_or("voxel cache budget overflow/zero")?;
        // Cells are 128 bytes packed; grow the index and splat arenas with them
        // (the defaults are sized for 256 MiB of cells).
        let budget=&mut scene.gpu_forest.as_mut().unwrap().page_budget;
        let scale=|n:u32|(u64::from(n)*u64::from(mib)/256).clamp(1,u64::from(u32::MAX))as u32;
        budget.cells=bytes/128;budget.index_words=scale(budget.index_words);budget.splats=scale(budget.splats);
    }
    if let Some(value)=args.windows(2).find(|a|a[0]=="--source-cache-mib") {
        let mib=value[1].parse::<u32>().map_err(|_|"--source-cache-mib needs a positive integer")?;
        let bytes=mib.checked_mul(1024*1024).filter(|n|*n>0).ok_or("source cache budget overflow/zero")?;
        scene.gpu_forest.as_mut().unwrap().source_budget.vertices=bytes/32;
    }
    println!("GPU vegetation: {} world roots, {capacity} reserved roots, {branch_slots} shared branch slots",roots.len());Ok(())
}

// Pinned trees stand regardless of distance within the placement disc.
// Keep the authored and single-species inspection modes on their own cut.
fn camera_forest() -> bool {
    OVERRIDES.get().is_none_or(|o| o.is_empty()) && !pine_ages() && pine_forest().is_none()
        && !std::env::args().any(|a| a == "--pine-solo")
}

// Grown variants concatenate each region's two layers. Recipes are
// deduplicated by name, so a species used in both keeps the tree range.
fn shrub_variants(lands: &render::biome::Lands, grown: bool) -> Vec<bool> {
    if grown {
        lands.biomes.iter().filter_map(|b| b.flora.grown).flat_map(|g|
            std::iter::repeat_n(false, g.trees.len()).chain(std::iter::repeat_n(true, g.shrubs.len()))
        ).collect()
    } else {
        lands.species().into_iter().map(|(name, _)| !lands.biomes.iter().any(|b|
            b.flora.trees.iter().any(|&(n, share)| n == name && share > 0.)
        )).collect()
    }
}

impl World {
    /// The meadow's cells still need the GPU forest, which then draws both.
    fn card_trees(self) -> bool { self.cards && self.trees && !self.grass && camera_forest() && !grown() }
    fn recentre(self) -> f32 { if self.grass { GRASS_RECENTRE } else { TREES_RECENTRE } }
    // Let the worker finish after crossing the streaming threshold. Spend
    // the outer part of large discs on this guard to bound root residency.
    fn guard(self) -> f32 { self.recentre() + 40. }
    fn tree_band(self) -> (f32, f32) {
        let end = (self.tree_radius - self.guard()).max(self.tree_radius * 0.85);
        (0.85 * end, end)
    }
    fn shrub_band(self) -> (f32, f32) {
        let end = self.tree_band().1.min((SHRUB_RADIUS - self.guard()).max(0.75 * SHRUB_RADIUS));
        (0.75 * end, end)
    }
}

/// Place all regions' trees first so shrubs can keep clear of every trunk.
/// A short tree range still needs the neighbouring trunks just outside it.
fn woody_roots(trees: &[render::placement::Rule], shrubs: &[render::placement::Rule],
    land: &dyn render::placement::World, centre: Vec2, world: World, edits: Option<&render::overrides::Overrides>,
) -> Vec<WorldRoot> {
    use render::placement::{self, Instance, Rule};
    // Guard roots are culled before GPU refinement.
    let moving = edits.is_none() && camera_forest();
    let (start, end) = if moving { world.tree_band() } else { handover_band(world) };
    let guard = if moving { world.guard() } else { 0. };
    let radius = if moving { world.shrub_band().1 + guard } else { world.tree_radius.min(SHRUB_RADIUS) };
    let margin = shrubs.iter().flat_map(|r| &r.avoid).map(|&(_, d)| d).fold(0., f32::max);
    let reach = (end + guard).max(radius + margin);
    let edited = |placed: Vec<Instance>, rules: &[Rule], radius| match edits {
        Some(o) => o.apply(placed, rules, land, centre, radius),
        None => placed,
    };
    // Moved or added trees block at their actual position. A tree handed
    // over to the terrain still stands there. Pinned shrubs win over rules.
    let trunks = edited(placement::place(trees, land, centre, reach), trees, reach);
    let plants = edited(placement::place_after(shrubs, land, centre, radius, &trunks), shrubs, radius);
    trunks.into_iter().filter(|t| {
        if moving { return Vec2::new(t.pos.x, t.pos.z).distance_squared(centre) <= (end + guard).powi(2); }
        if edits.is_some_and(|o| o.edits.contains_key(&t.id)) {
            return Vec2::new(t.pos.x, t.pos.z).distance(centre) <= world.tree_radius;
        }
        render::forest_field::handover_keep(t.pos, centre, start, end)
    }).chain(plants).map(|t| WorldRoot { id: t.id, placement: RootPlacement {
        up: Vec3::Y, pos: t.pos, yaw: t.yaw, scale: t.scale.y, variant: t.variant as usize,
    }}).collect()
}

/// Trees within `world.tree_radius` of `centre`, from the engine's forest
/// field (the distant terrain draws the same forest). Position, yaw, scale
/// and variant.
fn forest(seed: u32, style: &Style, lands: &render::biome::Lands, centre: Vec3, world: World, track: Option<&Arc<Constraints>>, grass: &mut GrassCells) -> Vec<WorldRoot> {
    use render::placement::{self, TerrainWorld};
    let c = Vec2::new(centre.x, centre.z);
    // Bent to the --track road; the rules keep off it (placement::off_road).
    let land = TerrainWorld { seed, style, constraints: track.map(Arc::as_ref) };
    // Each region grows its own biome's flora (render::biome::Lands).
    // No forest in a town (--town: render::zones).
    let (trees, shrubs): (Vec<_>, Vec<_>) = placement::thinned(if grown() { lands.grown_rules() } else { lands.rules() }, "zone:town").into_iter().partition(|r| placement::base_rule(r.id) == placement::TREE);
    // Trees out to the painted forest, handed over to it tree by tree;
    // shrubs only near, where a knee-high bush is more than a pixel.
    // --overrides FILE (render::overrides): removed, moved and added objects
    // by id. Pinned trees stand whatever the handover to the far forest says.
    // --write-overrides FILE: an example edit around the start, written out
    // and used: the 30 trees nearest the camera go, the next one moves 6 m
    // and a row of five trees is added 20 m north.
    if let (None,Some(path))=(OVERRIDES.get(),std::env::args().skip_while(|a|a!="--write-overrides").nth(1)) {
        let mut near=placement::place(&trees,&land,c,120.0);
        near.sort_by(|a,b|a.pos.distance_squared(centre).total_cmp(&b.pos.distance_squared(centre)));
        let mut edits=render::overrides::Overrides::default();
        for t in near.iter().take(30) {edits.remove(t.id);}
        if let Some(t)=near.get(30) {let mut p=render::overrides::Pinned::of(t,&land);p.x+=6.;edits.replace(t.id,p);}
        if let Some(t)=near.first() {
            for k in 0..5 {let mut p=render::overrides::Pinned::of(t,&land);p.x=c.x-10.+5.*k as f32;p.z=c.y-20.;p.lift=0.;edits.add(p);}
        }
        if let Err(e)=std::fs::write(&path,edits.to_text()) {eprintln!("--write-overrides {path}: {e}");}
        else {eprintln!("overrides: wrote {} edits to {path}",edits.edits.len());}
        let _=OVERRIDES.set(edits);
    }
    let woody = if world.trees {
        // The single-species modes turn every root into a full tree. Keep
        // shrubs out so whole trees never pop in and out at SHRUB_RADIUS.
        let edits = OVERRIDES.get().filter(|o| !o.is_empty());
        woody_roots(&trees, if pine_forest().is_some() { &[] } else { &shrubs }, &land, c, world, edits)
    } else { Vec::new() };
    // One pine per age in a row 30 m north of the start, spaced by size.
    let woody:Vec<WorldRoot>=if world.trees && pine_ages() {
        // Anchored where the first build put it: the forest centre follows the
        // camera, and a row rebuilt round it walked along with the player.
        static ROW:std::sync::OnceLock<Vec2>=std::sync::OnceLock::new();
        // --pine-row X,Z places it in the world instead.
        let c=*ROW.get_or_init(||std::env::args().skip_while(|a|a!="--pine-row").nth(1)
            .and_then(|s|s.split_once(',').and_then(|(x,z)|Some(Vec2::new(x.parse().ok()?,z.parse::<f32>().ok()?-30.))))
            .unwrap_or(c));
        let mut x=c.x-60.;
        PINE_AGES.iter().enumerate().map(|(i,&age)|{
            let gap=2.+0.06*age as f32;x+=gap;let at=Vec2::new(x,c.y+30.);x+=gap;
            WorldRoot {id:render::placement::instance_id(2000,i as i32,0),placement:RootPlacement {up:Vec3::Y,pos:placement::World::ground(&land,at.x,at.y).pos,yaw:0.,scale:1.,variant:i}}
        }).collect()
    } else {woody};
    // --pine-solo V[,X,Z]: only one grown pine, variant V (FOREST_AGES), at
    // X,Z (default 0,0): its forest counters are that tree's representation.
    let solo=std::env::args().skip_while(|a|a!="--pine-solo").nth(1);
    let woody:Vec<WorldRoot>=if let (true,Some(s))=(world.trees && (pine_forest().is_some() || grown()),solo) {
        let n:Vec<f32>=s.split(',').filter_map(|v|v.parse().ok()).collect();
        let (v,x,z)=(n.first().copied().unwrap_or(0.) as usize,n.get(1).copied().unwrap_or(0.),n.get(2).copied().unwrap_or(0.));
        vec![WorldRoot {id:render::placement::instance_id(3000,v as i32,0),placement:RootPlacement {up:Vec3::Y,pos:placement::World::ground(&land,x,z).pos,yaw:0.,scale:1.,variant:v.min(flora_count(lands).max(1)-1)}}]
    } else {woody};
    // Every tree and shrub becomes a grown pine of a stable random age.
    let woody:Vec<WorldRoot>=if world.trees && pine_forest().is_some() && !std::env::args().any(|a|a=="--pine-solo") {
        woody.into_iter().map(|mut r|{
            let h=r.id.wrapping_mul(0x9e37_79b9_7f4a_7c15)>>40;
            r.placement.variant=(h as usize)%FOREST_AGES.len();r.placement.scale=1.;r
        }).collect()
    } else {woody};
    if !world.grass {return woody;}
    let offset=if world.trees {flora_count(lands)} else {0};
    let mut roots=woody;
    let started=web_time::Instant::now();
    let cells=grass.roots(seed,style,track,&land,|x,z|land.style_at(x,z).grass,c,offset,GRASS_RADIUS);
    eprintln!("grass world cells: count={} generation_cpu_ms={:.2} radius_m={GRASS_RADIUS}",cells.len(),started.elapsed().as_secs_f64()*1000.);
    roots.extend(cells);roots
}

/// Artist edits from --overrides FILE, read once at start.
static OVERRIDES: std::sync::OnceLock<render::overrides::Overrides> = std::sync::OnceLock::new();

/// Farthest sharp sun shadow from high up (metres). At 2500 m the default
/// style's 170k shadow-only roots overflowed the shadow splat budget even at
/// their coarsest level (scale pegged, long streaks on slopes).
const SHADOW_REACH_MAX: f32 = 1500.0;

/// Nominal shrub radius, including the usual streaming margin (metres).
const SHRUB_RADIUS: f32 = 400.0;

/// Where drawn trees hand over to the painted forest (metres from the centre).
fn handover_band(world: World) -> (f32, f32) {
    (world.tree_radius * 0.85, world.tree_radius)
}

/// Stable world cells share two cooked assemblies. Terrain sampling happens
/// only on world streaming; no CPU visibility or near-source shortlist.
/// Seeds of the cooked meadow cell variants (recipe_forest::cook_meadow_cells).
const GRASS_VARIANT_SEEDS: [u64; 4] = [47, 83, 131, 197];

impl GrassCells {
    fn roots(&mut self, seed: u32, style: &Style, track: Option<&Arc<Constraints>>, land: &impl render::placement::World, grass: impl Fn(f32, f32) -> f32,
        centre: Vec2, variant_offset: usize, radius: f32) -> Vec<WorldRoot> {
        use render::placement::Cell;
        let cell = recipe_forest::MEADOW_CELL_SIZE;
        let lo = ((centre - Vec2::splat(radius)) / cell).floor().as_ivec2();
        let hi = ((centre + Vec2::splat(radius)) / cell).ceil().as_ivec2();
        let placements = self.placements.cells_for(seed, style, track, variant_offset);
        placements.retain(|&(i, j), _| i >= lo.x - 1 && i <= hi.x && j >= lo.y && j <= hi.y);
        let mut roots = Vec::new();
        for j in lo.y..=hi.y {
            // Each row slides by its own fraction of a cell to break up the grid.
            let shift = Cell::new(0, j, seed).hash(79) * cell;
            let z = (j as f32 + 0.5) * cell;
            for i in lo.x - 1..=hi.x {
                let x = (i as f32 + 0.5) * cell + shift;
                let d = Vec2::new(x, z).distance(centre);
                if d > radius { continue; }
                // All overlapping cells survive a stream swap. Only the GPU
                // changes coverage, continuously from the current camera.
                let key = Cell::new(i, j, seed);
                let root = placements.entry((i, j)).or_insert_with(|| {
                    let ground = land.ground(x, z);
                    let sparse = 0.5 + 0.8 * terrain_field::noised(Vec2::new(x, z) / 40., seed.wrapping_add(31)).x > grass(x, z);
                    if sparse || ground.scree > 0.8 || ground.water > 0.02 || land.clearance(x, z) < cell { return None; }
                    let smooth = |v: f32, a: f32, b: f32| ((v - a) / (b - a)).clamp(0., 1.);
                    let cut = key.hash(78);
                    if cut < smooth(ground.rock, 0.2, 0.6) || cut < smooth(ground.snow, 0.15, 0.45) { return None; }

                    let dx = land.ground(x + 0.5, z).pos.y - land.ground(x - 0.5, z).pos.y;
                    let dz = land.ground(x, z + 0.5).pos.y - land.ground(x, z - 0.5).pos.y;
                    let up = Vec3::new(-dx, 1., -dz).normalize();
                    let quarter = (key.hash(77) * 8.).floor() as u32 % 4;
                    let variant = ((key.hash(80) * GRASS_VARIANT_SEEDS.len() as f32) as usize).min(GRASS_VARIANT_SEEDS.len() - 1);
                    Some(WorldRoot {
                        id: render::placement::instance_id(1000, i, j),
                        placement: RootPlacement {
                            pos: Vec3::new(x, ground.pos.y - 0.015, z),
                            up,
                            yaw: quarter as f32 * std::f32::consts::FRAC_PI_2,
                            // Tilted cells must still meet along the fall line.
                            scale: GRASS_CELL_OVERLAP / up.y.max(0.7),
                            variant: variant_offset + variant,
                        },
                    })
                });
                if let Some(root) = *root { roots.push(root); }
            }
        }
        roots
    }
}

/// --diff-images A B HEAT: how far two captures differ, as JSON on stdout,
/// and a heat map of the difference (black is equal, 32 levels is full red).
/// Used by engine/tools/render-suite.py; needs no GPU or world.
fn diff_images(a:&str,b:&str,heat:&str)->Result<(),String> {
    let load=|path:&str|image::open(path).map(|i|i.to_rgb8()).map_err(|e|format!("{path}: {e}"));
    let (a,b)=(load(a)?,load(b)?);
    if a.dimensions()!=b.dimensions() {return Err(format!("sizes differ: {:?} and {:?}",a.dimensions(),b.dimensions()));}
    let (w,h)=a.dimensions();
    let (mut over4,mut over16,mut max,mut sum,mut square)=(0u64,0u64,0u8,0u64,0u64);
    let mut map=image::RgbImage::new(w,h);
    for ((pa,pb),out) in a.pixels().zip(b.pixels()).zip(map.pixels_mut()) {
        let d=(0..3).map(|c|pa[c].abs_diff(pb[c])).max().unwrap_or(0);
        over4+=u64::from(d>4);over16+=u64::from(d>16);max=max.max(d);sum+=u64::from(d);square+=u64::from(d)*u64::from(d);
        let v=(u32::from(d)*8).min(255) as u8;
        *out=image::Rgb([v,v/4,0]);
    }
    map.save(heat).map_err(|e|format!("{heat}: {e}"))?;
    // Mean SSIM on luma over 8x8 blocks.
    let luma=|p:&image::Rgb<u8>|0.2126*f64::from(p[0])+0.7152*f64::from(p[1])+0.0722*f64::from(p[2]);
    let (mut ssim,mut blocks)=(0.0,0u32);
    for y in (0..h.saturating_sub(7)).step_by(8) {for x in (0..w.saturating_sub(7)).step_by(8) {
        let (mut ma,mut mb,mut aa,mut bb,mut ab)=(0.0,0.0,0.0,0.0,0.0);
        for j in 0..8 {for i in 0..8 {
            let (u,v)=(luma(a.get_pixel(x+i,y+j)),luma(b.get_pixel(x+i,y+j)));
            ma+=u;mb+=v;aa+=u*u;bb+=v*v;ab+=u*v;
        }}
        let n=64.0;(ma,mb)=(ma/n,mb/n);
        let (va,vb,cov)=(aa/n-ma*ma,bb/n-mb*mb,ab/n-ma*mb);
        ssim+=((2.0*ma*mb+6.5025)*(2.0*cov+58.5225))/((ma*ma+mb*mb+6.5025)*(va+vb+58.5225));blocks+=1;
    }}
    let pixels=f64::from(w)*f64::from(h);
    println!("{}",serde_json::json!({"over4_pct":over4 as f64/pixels*100.,"over16_pct":over16 as f64/pixels*100.,"max":max,"mean":sum as f64/pixels,
        "rmse":(square as f64/pixels).sqrt(),"ssim":ssim/f64::from(blocks.max(1))}));
    Ok(())
}

/// Ground textures `build_scene` reads (albedo and normal maps): a browser
/// build fetches them from `assets/` next to the page before it starts.
#[cfg(target_arch = "wasm32")]
const WEB_TEXTURES: [&str; 6] = ["grass_ground", "forest_leaves_02", "forest_ground_04", "rock_face_03", "gravel_ground_01", "mossy_rock"];

/// In a browser: `?style=alpine&seed=2` picks the world, `?trees=1` adds
/// the trees (or `#alpine-trees`); the low profile.
#[cfg(target_arch = "wasm32")]
fn main() {
    app::web::install_panic_hook();
    wasm_bindgen_futures::spawn_local(async {
        let names: Vec<String> = WEB_TEXTURES.iter().flat_map(|t| [format!("{t}_albedo.jpg"), format!("{t}_normal.jpg")]).collect();
        for (i, name) in names.iter().enumerate() {
            app::web::progress(Some(0.3 + 0.3 * i as f32 / names.len() as f32), &format!("Downloading ground textures ({}/{})", i + 1, names.len()));
            match app::web::fetch(&format!("assets/{name}")).await {
                Ok(bytes) => render::files::preload(name, bytes),
                Err(e) => app::web::log(&format!("asset {e}")),
            }
        }
        let query = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
        let param = |k: &str| query.trim_start_matches('?').split('&').find_map(|kv| kv.split_once('=').filter(|(key, _)| *key == k).map(|(_, v)| v.to_owned()));
        // Hosts that pass only a `#name` get the same as words: `#alpine-trees`.
        let hash = web_sys::window().and_then(|w| w.location().hash().ok()).unwrap_or_default();
        let words: Vec<&str> = hash.trim_start_matches('#').split('-').collect();
        let seed = param("seed").and_then(|s| s.parse().ok()).unwrap_or(1);
        let style = param("style").or_else(|| words.iter().find(|w| STYLES.contains(w)).map(|w| w.to_string()))
            .and_then(|s| STYLES.iter().position(|n| *n == s)).unwrap_or(DEFAULT_STYLE);
        // Trees are opt-in here: without threads or the native cook cache,
        // preparing them blocks the page for minutes.
        let trees = param("trees").as_deref() == Some("1") || words.contains(&"trees");
        let world = World { trees, branch_slots: 512, ..World::default() };
        app::web::log(&format!("terrain fly: seed {seed}, style {}, trees {trees}", STYLES[style]));
        app::web::progress(Some(0.6), if trees { "Building the world and cooking trees (minutes, the page freezes meanwhile)" } else { "Building the world" });
        app::web::yield_to_browser().await;
        match Fly::new(seed, style, world) {
            Ok(game) => app::web::run(app::Config { title: "Terrain fly".into(), tick_hz: TICK_HZ, max_render_height: Some(720), ..Default::default() }, Box::new(game)),
            Err(e) => app::web::log(&format!("terrain fly: {e}")),
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), String> {
    // Normal vegetation renderer. These diagnostic overrides can disable a
    // culling stage, but never select a different CPU population backend.
    for name in ["KERN_TREE_OCCLUSION", "KERN_CLUSTER_TRAVERSAL"] {
        if std::env::var_os(name).is_none() {unsafe {std::env::set_var(name,"1");}}
    }
    if let Some(path) = std::env::args().skip_while(|a| a != "--overrides").nth(1) {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("--overrides {path}: {e}"))?;
        let edits = render::overrides::Overrides::parse(&text)?;
        eprintln!("overrides: {} edits from {path}", edits.edits.len());
        let _ = OVERRIDES.set(edits);
    }
    // A/B: only the land hides forest, as if no other geometry were there.
    if std::env::args().any(|a| a == "--no-building-occlusion") { unsafe { std::env::set_var("KERN_FOLIAGE_OCCLUDERS", "terrain"); } }
    let args: Vec<String> = std::env::args().collect();
    if let Some(w) = args.windows(4).find(|w| w[0] == "--diff-images") { return diff_images(&w[1],&w[2],&w[3]); }
    let arg = |k: &str| args.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
    for retired in ["--recipe", "--firs", "--cards", "--forest-layer-only"] {
        if args.iter().any(|a| a == retired) {
            return Err(format!("{retired} selected a retired CPU forest mode; use --branch-slots N for the GPU residency budget"));
        }
    }
    // Low profile changes lighting/resolution and the shared branch budget,
    // never the population backend. Historical CPU-pool timings do not apply.
    let low = arg("--profile").as_deref() == Some("low");
    if low {
        // Single-threaded here: nothing has started yet.
        if std::env::var_os("KERN_SIMPLE_LIGHTING").is_none() { unsafe { std::env::set_var("KERN_SIMPLE_LIGHTING", "1"); } }
        if std::env::var_os("WARP_RENDER_HEIGHT").is_none() { unsafe { std::env::set_var("WARP_RENDER_HEIGHT", "720"); } }
    }
    let demo = arboretum::enabled();
    let seed = arg("--seed").map(|s| s.parse().map_err(|_| "--seed N")).transpose()?.unwrap_or(if demo { 115 } else { 1 });
    let style = arg("--style").map(|s| STYLES.iter().position(|n| *n == s).ok_or("--style swiss|default|lowland|alpine|polder|tundra|desert|jungle")).transpose()?.unwrap_or(DEFAULT_STYLE);
    let world = World { arboretum: demo, trees: !demo && !args.iter().any(|a| a == "--no-trees"), grass: !demo && args.iter().any(|a| a == "--grass"),
        tree_radius: arg("--tree-radius").map(|n| n.parse().map_err(|_| "--tree-radius M")).transpose()?.unwrap_or(World::default().tree_radius),
        branch_slots: arg("--branch-slots").map(|n|n.parse().map_err(|_|"--branch-slots N")).transpose()?.unwrap_or(if low {512}else{World::default().branch_slots}), ..World::default() };
    let mut game = Fly::new(seed, style, world)?;
    game.upscale = arg("--upscale").unwrap_or_else(|| "native".into()).parse()?;
    // Explicit speed overrides captured camera state in interactive runs too.
    if let Some(speed) = arg("--speed") {
        let speed = speed.parse::<f32>().map_err(|_| "--speed needs metres per second")?;
        if !speed.is_finite() || !(1.0..=4000.0).contains(&speed) { return Err("--speed must be between 1 and 4000 m/s".into()); }
        game.tree_speed(speed);
    }
    // Build the exact normal world/catalog without acquiring an adapter or
    // opening a window. Useful while another game owns the GPU.
    if args.iter().any(|a|a=="--validate-world") {
        let (_,scene,_,_,area,_)=game.building.take().ok_or("no scene build pending")?.recv().map_err(|e|e.to_string())??;
        if let Some(stand)=area.stand {
            println!("{}", serde_json::json!({"validation":"arboretum","forms":stand.form_count(),"meshes":scene.meshes.len(),"gpu_rendered":false}));
            return Ok(());
        }
        let forest=scene.gpu_forest.as_ref();
        if world.grass && scene.meadow.is_some() {return Err("terrain grass used legacy meadow".into());}
        println!("{}",serde_json::json!({"validation":"normal_scene_cpu_only","grass":world.grass,"trees":world.trees,
            "legacy_meadow":scene.meadow.is_some(),"roots_reserved":forest.map(|f|f.roots.len()).unwrap_or(0),
            "roots_active":forest.map(|f|f.roots.iter().filter(|r|r.info[3]==0).count()).unwrap_or(0),
            "branch_slots":forest.map(|f|f.slots).unwrap_or(0),"hierarchy_nodes":forest.map(|f|f.nodes.len()).unwrap_or(0),
            "meshes":scene.meshes.len(),"source_vertices":scene.vertices.len(),"gpu_rendered":false}));
        return Ok(());
    }

    // --bench N: N headless frames at --size (default 2560x1440), GPU pass times.
    if let Some(n) = arg("--bench") {
        let [w, h] = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([2560, 1440]);
        let gpu = render::Gpu::new()?;
        let (fps, passes) = app::bench(&mut game, &gpu, [w, h], n.parse().map_err(|_| "--bench N")?, TICK_HZ)?;
        println!("{w}x{h}: {fps:.1} fps");
        for (pass, ms) in passes.iter().filter(|p| p.1 >= 0.05) { println!("  {pass:>28} {ms:7.2} ms"); }
        return Ok(());
    }
    // --fly N: N headless frames flying straight ahead at --speed (m/s,
    // default 80), or --stationary for fixed-camera streaming convergence.
    // One tick per frame; prints frame-time percentiles, so
    // hitches from scene rebuilds show without a window.
    if let Some(n) = arg("--fly") {
        let [w, h] = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1280, 720]);
        game.tree_speed(arg("--speed").and_then(|s| s.parse().ok()).unwrap_or(80.0));
        let upscale=arg("--upscale").unwrap_or_else(||"native".into()).parse::<render::upscale::UpscaleMode>()?;
        let gpu = render::Gpu::new()?;
        let mut headless = app::Headless::new(&gpu, [w, h], TICK_HZ)?;
        let mut times = Vec::new();
        let mut cpu_times = Vec::new();
        let mut gpu_samples = Vec::new();
        let mut page_samples = Vec::new();
        let stationary=std::env::args().any(|a|a=="--stationary");
        println!("Headless camera stationary={stationary}; wind and asset streaming continue");
        let forward = Controls { mv: [0.0, if stationary {0.0}else{1.0}], ..Default::default() };
        let frames = n.parse::<u32>().map_err(|_| "--fly N")?;
        if frames <= 5 { return Err("--fly needs at least six frames".into()); }
        // --fly-yaws Y1,Y2,..: hold each yaw for an equal share of the
        // frames; at each share's end save PREFIX-N.png (--fly-shot PREFIX)
        // and print that frame's GPU forest counters.
        let yaws:Vec<f32>=arg("--fly-yaws").map(|s|s.split(',').filter_map(|v|v.parse().ok()).collect()).unwrap_or_default();
        for i in 0..frames {
            let t = web_time::Instant::now();
            let segment=(i as usize*yaws.len())/frames as usize;
            if let Some(&yaw)=yaws.get(segment) {game.yaw=yaw;}
            game.tick(&[forward]);
            let rgba = headless.frame(&mut game)?;
            let next=((i as usize+1)*yaws.len())/(frames as usize);
            if !yaws.is_empty() && next>segment {
                if let Some(prefix)=arg("--fly-shot") {render::write_png(std::path::Path::new(&format!("{prefix}-{segment}.png")),w,h,&rgba)?;}
                if let Some(renderer)=headless.renderer() {
                    println!("fly segment {segment} yaw {} frame {i}: {}",yaws[segment],serde_json::to_string(&renderer.gpu_forest_diagnostics(&gpu)?).map_err(|e|e.to_string())?);
                }
            }
            if i >= 5 {
                times.push(t.elapsed().as_secs_f64() * 1e3);
                cpu_times.push(serde_json::json!({"frame":i,"draw":headless.last_draw_timings(),"terrain_ms":game.last_updates[0],"tree_pool_ms":game.last_updates[1],
                    "renderer_spans":headless.renderer().and_then(|r|r.cpu_spans())}));
            }
            if let Some(renderer)=headless.renderer() {
                renderer.set_upscale(&gpu,upscale)?;
                // Rebuilds may replace a Renderer at the same address. Enable
                // profiling on the actual instance, not just pointer changes.
                if let Some(stats)=renderer.foliage_page_stats(){page_samples.push(serde_json::json!({"frame":i,"cache":stats}));}
                renderer.set_async_gpu_profiling(&gpu,true)?;
                // WARP_STATS: the overlay in the shot takes the samples.
                let samples=if headless.stats.open(){Vec::new()}else{renderer.drain_gpu_profiles(&gpu).samples};
                for sample in samples {
                    gpu_samples.push(serde_json::json!({"frame":sample.render_sequence,"output":sample.output_size,"views":sample.views,
                        "covered_ms":sample.covered_interval_ms,"passes":sample.gpu_ms,
                        // Where each root pass sat in the frame: the gaps between them are untimed GPU work or idle.
                        "spans":sample.intervals.iter().filter(|s|s.parent.is_none()).map(|s|(s.name,s.start_ms,s.end_ms)).collect::<Vec<_>>(),
                        "upscale":renderer.upscale_status().mode.as_str(),
                        "reconstruction_views":renderer.upscale_status().views.iter().map(|v|serde_json::json!({"input":v.input,"output":v.output})).collect::<Vec<_>>()}));
                }
            }
            if i+1 == frames { if let Some(path) = arg("--fly-shot") { render::write_png(std::path::Path::new(&path), w, h, &rgba)?; } }
        }
        // --fly-stats PATH: counters and memory of the settled view, for
        // engine/tools/render-suite.py. Measured after the timed frames.
        if let Some(path) = arg("--fly-stats") {
            let stats=headless.measure(&mut game)?;
            let renderer=headless.renderer().ok_or("no renderer to measure")?;
            let voxels=renderer.voxel_diagnostics(&gpu)?.unwrap_or_default().iter().map(|s|serde_json::json!({"splats":s.raster_splats,"vertices":s.raster_vertices,"capacity":s.raster_capacity,"cull_queued":s.cull_queued,"first_pass_splats":s.first_pass_splats})).collect::<Vec<_>>();
            let cache=renderer.resource_cache_stats();
            let memory=gpu.device.generate_allocator_report().map(|report| {
                let mut named=std::collections::BTreeMap::<String,(u64,u32)>::new();
                for a in &report.allocations {let e=named.entry(a.name.clone()).or_default();e.0+=a.size;e.1+=1;}
                let mut top=named.into_iter().collect::<Vec<_>>();
                top.sort_by_key(|(_,(bytes,_))|std::cmp::Reverse(*bytes));
                serde_json::json!({"allocated_bytes":report.total_allocated_bytes,"reserved_bytes":report.total_reserved_bytes,"allocations":report.allocations.len(),
                    "top":top.iter().take(40).map(|(name,(bytes,count))|serde_json::json!({"name":name,"bytes":bytes,"count":count})).collect::<Vec<_>>()})
            });
            let report=serde_json::json!({"adapter":gpu.info.name,"backend":format!("{:?}",gpu.info.backend),"driver":gpu.info.driver_info,"size":[w,h],"frames":frames,
                "camera":{"clusters":stats.clusters,"triangles":stats.triangles,"submitted_vertices":stats.submitted_vertices},
                "shadow":{"clusters":stats.shadow_clusters,"triangles":stats.shadow_triangles,"submitted_vertices":stats.shadow_submitted_vertices,
                    "near_clusters":stats.near_shadow_clusters,"near_triangles":stats.near_shadow_triangles,
                    "far_clusters":stats.far_sun_clusters,"far_triangles":stats.far_sun_triangles,"far_updated":stats.far_sun_cache_updated},
                "voxel_views":voxels,"forest":renderer.gpu_forest_diagnostics(&gpu)?,"pages":renderer.foliage_page_stats(),
                "resource_cache":{"hits":cache.hits,"misses":cache.misses,"entries":cache.entries},"memory":memory});
            std::fs::write(&path,serde_json::to_vec_pretty(&report).map_err(|e|e.to_string())?).map_err(|e|format!("{path}: {e}"))?;
        }
        if let Some(renderer)=headless.renderer() {
            if args.iter().any(|a|a=="--voxel-raster-profile") {println!("Voxel raster profile: {}",serde_json::to_string(&renderer.voxel_raster_profile(&gpu)?).map_err(|e|e.to_string())?);}
            if let Some(stats)=renderer.voxel_diagnostics(&gpu)? {for (view,s) in stats.iter().enumerate(){println!("Voxel raster final: {}",serde_json::json!({"view":view,"splats":s.raster_splats,"vertices":s.raster_vertices,"capacity":s.raster_capacity}));}}
            if let Some(stats)=renderer.foliage_page_stats(){println!("GPU voxel page cache: {}",serde_json::to_string(&stats).map_err(|e|e.to_string())?);}
            if let Some(stats)=renderer.gpu_forest_diagnostics(&gpu)? {println!("GPU forest final: {}",serde_json::to_string(&stats).map_err(|e|e.to_string())?);
            let d=renderer.debug_tree_occlusion(&gpu,0,None)?;
            println!("GPU tree recovery final: {}",serde_json::json!({"history_first":d.history_first,"phase1_clusters":d.phase1_clusters,"phase2_clusters":d.phase2_clusters,"deferred_clusters":d.deferred_clusters,"deferred_capacity":d.deferred_capacity,"deferred_overflow":d.deferred_overflow,"instances_tested":d.instances_tested,"instances_rejected":d.instances_rejected,"clusters_tested":d.clusters_tested,"clusters_rejected":d.clusters_rejected}));
            }
        }
        if let Some(path) = arg("--fly-times") {
            std::fs::write(format!("{path}.gpu.json"),serde_json::to_vec(&gpu_samples).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
            std::fs::write(format!("{path}.pages.json"),serde_json::to_vec(&page_samples).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
            std::fs::write(format!("{path}.cpu.json"),serde_json::to_vec(&cpu_times).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
            std::fs::write(path, serde_json::to_vec(&times).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
        }
        times.sort_by(f64::total_cmp);
        let p = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
        let slow = times.iter().filter(|&&t| t > 3.0 * p(0.5)).count();
        println!("{w}x{h} {} frames at {} m/s: p50 {:.1} ms  p99 {:.1} ms  max {:.1} ms  {} frames over 3x p50", times.len(), game.speed, p(0.5), p(0.99), p(1.0), slow);
        if args.iter().any(|a|a=="--require-pixel-vegetation") {
            let renderer=headless.renderer().ok_or("missing renderer for pixel validation")?;
            let profile=renderer.voxel_raster_profile(&gpu)?;
            let mut violations=Vec::new();
            for (view,p) in profile.iter().enumerate() {
                let largest=p["largest_submitted_cells"].as_array().and_then(|c|c.first()).and_then(|c|c["diameter_px"].as_f64()).unwrap_or(0.);
                let missing=p["missing_records"].as_u64().unwrap_or(0);
                let crossings=p["near_plane_crossings"].as_u64().unwrap_or(0);
                if largest>1.0 || missing>0 || crossings>0 {violations.push(format!("view {view}: largest submitted cell {largest:.3}px, missing {missing}, near-plane crossings {crossings}"));}
            }
            if let Some(d)=renderer.gpu_forest_diagnostics(&gpu)? {
                if d.selected_over_target[1]>0 || d.refinement_faults!=0 || d.camera_fallback_roots>0 {
                    violations.push(format!("camera over-target {}, refinement faults {}, camera fallbacks {}",d.selected_over_target[1],d.refinement_faults,d.camera_fallback_roots));
                }
            }
            if !violations.is_empty(){return Err(format!("PIXEL VEGETATION QUALITY FAILED: {}",violations.join("; ")));}
            println!("PIXEL VEGETATION QUALITY PASS (final-frame submitted-cell check only)");
        }
        return Ok(());
    }
    // --temporal-capture N DIR: temporal reconstruction against ground truth
    // (engine/docs/temporal-upscaling.md, "Measuring against a reference"). Warm up (--dump-warm),
    // freeze the forest cut, then per tick write the first view's temporal
    // inputs and output (raw GPU bytes) and a meta.json. With
    // --ref-samples K (K a square) every tick instead renders K times on a
    // stratified jitter grid and writes their mean colour as f32 RGB: the
    // pixel-integrated reference. Run the reference with --upscale native
    // --taa 0 at the inputs' output size.
    if let Some(n) = arg("--temporal-capture") {
        let dir = PathBuf::from(args.windows(3).find(|w| w[0] == "--temporal-capture").map(|w| w[2].clone()).ok_or("--temporal-capture N DIR")?);
        let n = n.parse::<u32>().map_err(|_| "--temporal-capture N DIR")?;
        let [w, h] = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([960, 540]);
        let samples = arg("--ref-samples").map(|k| k.parse::<u32>()).transpose().map_err(|_| "--ref-samples K")?.unwrap_or(0);
        let grid = (samples as f32).sqrt().round() as u32;
        if samples > 0 && grid * grid != samples { return Err("--ref-samples must be a square".into()); }
        let gpu = render::Gpu::new()?;
        let mut headless = app::Headless::new(&gpu, [w, h], TICK_HZ)?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let pan = arg("--pan").and_then(|d| d.parse::<f32>().ok()).unwrap_or(0.0).to_radians();
        let warm = arg("--dump-warm").and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        let forward = if args.iter().any(|a| a == "--dump-forward") { 1.0 } else { 0.0 };
        for _ in 0..warm { game.tick(&[Controls::default()]); headless.frame(&mut game)?; }
        headless.renderer().ok_or("--temporal-capture needs a renderer after warm-up")?.freeze_forest_snapshot(true);
        let f16 = |b: u16| -> f32 {
            let (sign, exp, frac) = ((b >> 15) as u32, ((b >> 10) & 0x1f) as i32, (b & 0x3ff) as f32);
            let v = if exp == 0 { frac / 1024.0 * 2f32.powi(-14) } else if exp == 31 { f32::INFINITY } else { (1.0 + frac / 1024.0) * 2f32.powi(exp - 15) };
            if sign == 1 { -v } else { v }
        };
        let mut meta = Vec::new();
        for i in 0..n {
            game.tick(&[Controls { look: [pan, 0.0], mv: [0.0, forward], ..Default::default() }]);
            let frame_dir = dir.join(format!("{i:03}"));
            std::fs::create_dir_all(&frame_dir).map_err(|e| e.to_string())?;
            let cam = game.camera(game.pos, 1.0);
            if samples == 0 {
                headless.renderer().ok_or("no renderer")?.arm_temporal_capture();
                let rgba = headless.frame(&mut game)?;
                render::write_png(&frame_dir.join("frame.png"), w, h, &rgba)?;
                let (jitter, exposure, images) = headless.renderer().unwrap().take_temporal_capture(&gpu)?.ok_or("frame captured nothing")?;
                let mut list = Vec::new();
                for im in images {
                    std::fs::write(frame_dir.join(format!("{}.bin", im.name)), &im.data).map_err(|e| e.to_string())?;
                    list.push(serde_json::json!({"name": im.name, "width": im.width, "height": im.height, "format": format!("{:?}", im.format), "bytes_per_pixel": im.bytes_per_pixel}));
                }
                meta.push(serde_json::json!({"frame": i, "jitter": jitter, "exposure": exposure, "images": list, "camera": [cam.pos.x, cam.pos.y, cam.pos.z, game.yaw, game.pitch]}));
            } else {
                let mut sum: Vec<f32> = Vec::new();
                let (mut size, mut exposure) = ((0, 0), 0.0);
                for k in 0..samples {
                    let j = [((k % grid) as f32 + 0.5) / grid as f32 - 0.5, ((k / grid) as f32 + 0.5) / grid as f32 - 0.5];
                    let r = headless.renderer().ok_or("no renderer")?;
                    r.set_debug_jitter(Some(j));
                    r.arm_temporal_capture();
                    headless.frame(&mut game)?;
                    let (_, e, images) = headless.renderer().unwrap().take_temporal_capture(&gpu)?.ok_or("frame captured nothing")?;
                    let color = images.iter().find(|im| im.name == "color").ok_or("no colour captured")?;
                    if color.bytes_per_pixel != 8 { return Err("reference colour must be Rgba16Float".into()); }
                    size = (color.width, color.height);
                    exposure = e;
                    if sum.is_empty() { sum = vec![0.0; (color.width * color.height * 3) as usize]; }
                    for (p, px) in color.data.chunks_exact(8).enumerate() {
                        for c in 0..3 { sum[p * 3 + c] += f16(u16::from_le_bytes([px[c * 2], px[c * 2 + 1]])); }
                    }
                }
                headless.renderer().unwrap().set_debug_jitter(None);
                let bytes: Vec<u8> = sum.iter().flat_map(|v| (v / samples as f32).to_le_bytes()).collect();
                std::fs::write(frame_dir.join("reference.bin"), bytes).map_err(|e| e.to_string())?;
                meta.push(serde_json::json!({"frame": i, "samples": samples, "exposure": exposure, "width": size.0, "height": size.1, "camera": [cam.pos.x, cam.pos.y, cam.pos.z, game.yaw, game.pitch]}));
            }
        }
        std::fs::write(dir.join("meta.json"), serde_json::to_string_pretty(&serde_json::json!({"args": args, "frames": meta})).unwrap()).map_err(|e| e.to_string())?;
        return Ok(());
    }
    // --dump N DIR: N consecutive headless frames as PNGs (flicker checks);
    // --pan DEG turns the camera that far right each frame (motion flicker).
    if let Some(n) = arg("--dump") {
        let throw_at = arg("--throw-at").map(|s| s.parse::<u32>()).transpose().map_err(|_| "--throw-at TICK")?;
        if throw_at.is_some() && game.inspector.is_none() { return Err("--throw-at needs --arboretum".into()); }
        let fell_at = arg("--fell-at").map(|s| s.parse::<u32>()).transpose().map_err(|_| "--fell-at TICK")?;
        if fell_at.is_some() { game.measure_trees(true); }
        let dir = args.windows(3).find(|w| w[0] == "--dump").map(|w| w[2].clone()).ok_or("--dump N DIR")?;
        let [w, h] = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1280, 720]);
        let gpu = render::Gpu::new()?;
        let mut headless = app::Headless::new(&gpu, [w, h], TICK_HZ)?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let pan = arg("--pan").and_then(|d| d.parse::<f32>().ok()).unwrap_or(0.0).to_radians();
        // Clips: --dump-warm N still frames first (pages stream in), then fly
        // forward (--dump-forward) keeping every --dump-every th frame.
        let warm = arg("--dump-warm").and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        let every = arg("--dump-every").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).max(1);
        let forward = if args.iter().any(|a| a == "--dump-forward") { 1.0 } else { 0.0 };
        for _ in 0..warm { game.tick(&[Controls::default()]); headless.frame(&mut game)?; }
        // --dump-cut PATH: per frame, what each tree draws (GPU forest cut
        // snapshot) and which trees changed since the last frame, by kind,
        // as JSON lines. Diagnostic readback; finding level-of-detail pops.
        let mut cut_log = arg("--dump-cut").map(|p| std::fs::File::create(&p).map(std::io::BufWriter::new).map_err(|e| format!("{p}: {e}"))).transpose()?;
        let mut last_cut: Option<render::foliage_runtime::CutSnapshot> = None;
        let freeze = arg("--dump-freeze-cut").map(|s| s.parse::<u32>()).transpose().map_err(|_| "invalid forest freeze frame")?;
        for i in 0..n.parse::<u32>().map_err(|_| "--dump N DIR")? {
            // --climb holds climb: cloud and parallax checks while rising.
            let held = if args.iter().any(|a| a == "--climb") { Buttons(Buttons::SOUTH) } else { Buttons::default() };
            let pressed = if throw_at == Some(i) { Buttons(Buttons::WEST) } else { Buttons::default() };
            game.tick(&[Controls { look: [pan, 0.0], mv: [0.0, forward], held, pressed, ..Default::default() }]);
            if fell_at == Some(i) {
                let ahead = look(game.yaw, 0.0);
                let near = game.pos + ahead * 40.0;
                let mut trees = game.trees(Vec2::new(near.x, near.z), 60.0);
                trees.sort_by(|a, b| a.0.with_y(0.0).distance_squared(near.with_y(0.0)).total_cmp(&b.0.with_y(0.0).distance_squared(near.with_y(0.0))));
                for (k, t) in trees.iter().take(3).enumerate() {
                    let away = glam::Quat::from_rotation_y(k as f32 * 1.2 - 1.2) * ahead;
                    if !game.fell(t.0, away) { return Err(format!("no tree at {}", t.0)); }
                }
                println!("felled {} of {} trees", trees.len().min(3), trees.len());
            }
            if freeze == Some(i) {
                headless.renderer().ok_or("freezing requires a warmed forest")?.freeze_forest_snapshot(true);
            }
            // --dump-sparse draws the kept frames alone: slow motion on a
            // software adapter. Nothing streams in between.
            if i % every != 0 && args.iter().any(|a| a == "--dump-sparse") { continue; }
            let rgba = headless.frame(&mut game)?;
            if i % every == 0 { render::write_png(&PathBuf::from(&dir).join(format!("{:03}.png", i / every)), w, h, &rgba)?; }
            if let (Some(out), Some(forest)) = (cut_log.as_mut(), headless.renderer().and_then(|r| r.gpu_forest_runtime())) {
                use std::io::Write;
                let cut = forest.cut_snapshot(&gpu)?;
                let cam = game.camera(game.pos, 1.0);
                let dir3 = (cam.target - cam.pos).normalize();
                let view = glam::Mat4::look_at_rh(cam.pos, cam.pos + dir3, Vec3::Y);
                let clip = glam::Mat4::perspective_infinite_reverse_rh(cam.fov_y, w as f32 / h as f32, cam.near) * view;
                // Camera changes on screen (tree root inside the frame), off screen, shadow.
                let mut counts = [std::collections::BTreeMap::<String, u32>::new(), Default::default(), Default::default()];
                let mut changes = Vec::new();
                let mut depth_flips = [0u32; 2];
                if let Some(prev) = &last_cut {
                    for (tree, (a, b)) in prev.trees.iter().zip(&cut.trees).enumerate() {
                        for consumer in 0..2 {
                            let Some(kind) = render::foliage_runtime::CutSnapshot::change(&a[consumer], &b[consumer], forest.representation_kinds()) else { continue };
                            if consumer == 1 { *counts[2].entry(format!("{kind:?}")).or_default() += 1; continue; }
                            let p = Vec3::from(cut.positions[tree]);
                            let c = clip * p.extend(1.0);
                            let (sx, sy) = ((c.x / c.w * 0.5 + 0.5) * w as f32, (0.5 - c.y / c.w * 0.5) * h as f32);
                            let on = c.w > 0.0 && (0.0..w as f32).contains(&sx) && (0.0..h as f32).contains(&sy);
                            *counts[if on {0} else {1}].entry(format!("{kind:?}")).or_default() += 1;
                            if on {
                                use render::foliage_runtime::CutChange;
                                match (kind, prev.seed_visible[tree], cut.seed_visible[tree]) {
                                    (CutChange::Appear, 0, 1) => depth_flips[0] += 1,
                                    (CutChange::Disappear, 1, 0) => depth_flips[1] += 1,
                                    _ => {}
                                }
                                changes.push(serde_json::json!([tree, format!("{kind:?}"), sx.round(), sy.round(), p.distance(cam.pos).round()]));
                            }
                        }
                    }
                }
                // Trees on screen within 260 m: [tree, x, y, metres, source parts,
                // voxel parts, finest and coarsest voxel mip, whole-root mip + 1]:
                // what one tree is drawn as while the camera closes in.
                let kinds = forest.representation_kinds();
                let near: Vec<_> = cut.trees.iter().enumerate().filter_map(|(tree, c)| {
                    let c = &c[0];
                    if c.root == 0 && c.parts.is_empty() { return None; }
                    let p = Vec3::from(cut.positions[tree]);
                    let d = p.distance(cam.pos);
                    if d > 260.0 { return None; }
                    let q = clip * p.extend(1.0);
                    let (sx, sy) = ((q.x / q.w * 0.5 + 0.5) * w as f32, (0.5 - q.y / q.w * 0.5) * h as f32);
                    if !(q.w > 0.0 && (0.0..w as f32).contains(&sx) && (-(h as f32)..2.0 * h as f32).contains(&sy)) { return None; }
                    use render::foliage_runtime::RepKind;
                    let (mut source, mut voxel, mut fine, mut coarse, mut whole) = (0u32, 0u32, u32::MAX, 0u32, 0u32);
                    for part in &c.parts {
                        match kinds.get(part[1] as usize) {
                            Some(RepKind::Source | RepKind::RootSource) => source += 1,
                            Some(RepKind::BranchVoxel(m) | RepKind::RootVoxel(m)) => { voxel += 1; fine = fine.min(*m); coarse = coarse.max(*m); }
                            None => {}
                        }
                    }
                    if c.root != 0 && c.root != u32::MAX { if let Some(RepKind::RootVoxel(m)) = kinds.get(c.root as usize - 1) { whole = m + 1; } else { whole = u32::MAX; } }
                    Some(serde_json::json!([tree, sx.round(), sy.round(), (d * 10.0).round() / 10.0, source, voxel, if voxel > 0 { fine } else { 0 }, coarse, whole]))
                }).collect();
                writeln!(out, "{}", serde_json::json!({"frame": i, "camera": [cam.pos.x, cam.pos.y, cam.pos.z, game.yaw, game.pitch], "scale": cut.scale, "near": near, "fov_y": cam.fov_y,
                    "terrain": [game.stats.patches, game.stats.built, game.stats.freed, game.stats.pending],
                    "seed": headless.renderer().and_then(|r| r.debug_seed_counters(&gpu, 0).ok()).map(|w| w[..8].to_vec()),
                    // used slots, camera splats, shadow splats, source clusters; refusals (76 camera, 75 shadow, 86 source); shadow slots 81, allowance 88.
                    "used": [cut.state[0], cut.state[1], cut.state[2], cut.state[69]], "blocked": [cut.state[76], cut.state[75], cut.state[86]], "shadow_slots": [cut.state[81], cut.state[88]],
                    "fills": [f32::from_bits(cut.state[74]), f32::from_bits(cut.state[77])],
                    "sun_levels": headless.renderer().map(|r| r.sun_clipmap_log()).unwrap_or_default(),
                    "pages": headless.renderer().and_then(|r| r.foliage_page_stats()),
                    "depth_flips": depth_flips, "camera_changes": counts[0], "offscreen_changes": counts[1], "shadow_changes": counts[2], "changes": changes})).map_err(|e| e.to_string())?;
                last_cut = Some(cut);
            }
        }
        return Ok(());
    }
    if let Some(out) = arg("--shot") {
        let [w, h] = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1280, 720]);
        let gpu = render::Gpu::new()?;
        let rgba = app::capture(&mut game, &gpu, [w, h], 10, TICK_HZ)?;
        return render::write_png(std::path::Path::new(&out), w, h, &rgba);
    }
    let frames = arg("--frames").map(|s| s.parse().map_err(|_| "--frames N")).transpose()?.unwrap_or(0);
    // Playing: temporal-quality upscaling unless --upscale says otherwise
    // (Joep, 13 November: 4-7 ms GPU at 1440p for slightly softer needles).
    // Headless captures above stay native, so look reports compare like for like.
    if arg("--upscale").is_none() { game.upscale = render::upscale::UpscaleMode::TemporalQuality; }
    app::run(app::Config { title: if game.inspector.is_some() { "Warp Vegetation" } else { "Terrain fly" }.into(), tick_hz: TICK_HZ, fullscreen: args.iter().any(|a| a == "--fullscreen"), frames,
        // Shading dominates at 5K; WARP_RENDER_HEIGHT=0 renders native.
        max_render_height: Some(1440), ..Default::default() }, &mut game)
}

#[cfg(test)]
mod vegetation_tests {
    #[test]
    fn vegetation_policy_does_not_relax_pixel_error_with_distance() {
        let p=super::vegetation_quality_policy();
        assert_eq!(p.max_error_pixels,1.);assert_eq!(p.proxy_pixels,1.);assert_eq!(p.proxy_pixels_from,0.);
    }

    use super::*;
    struct Slope;
    impl render::placement::World for Slope {
        fn seed(&self)->u32 {1}
        fn ground(&self,x:f32,z:f32)->terrain_field::Sample {
            let mut s=terrain_field::eval(x,z,0.,1,&Style::default());
            s.pos=Vec3::new(x,0.2*x-0.1*z,z);s.rock=0.;s.scree=0.;s.water=0.;s.snow=0.;s
        }
        fn clearance(&self,x:f32,_z:f32)->f32 {if (2.0..4.0).contains(&x) {0.} else {100.}}
    }
    #[test]
    fn camera_bands_stay_inside_both_populations_during_a_stream_swap() {
        use render::biome::{Biome, Lands};
        let lands = Lands { biomes: vec![Biome::named("swiss").unwrap(), Biome::named("jungle").unwrap()] };
        let shrubs = shrub_variants(&lands, true);
        assert_eq!(shrubs.len(), lands.grown().len());
        assert_eq!(shrubs.iter().filter(|&&s| s).count(), 8);
        assert!(shrubs.ends_with(&[true; 8]));
        for ((name, _), shrub) in lands.species().into_iter().zip(shrub_variants(&lands, false)) {
            assert_eq!(shrub, matches!(name, "shrub" | "juniper"));
        }
        for grass in [false, true] {
            let world = World { grass, ..World::default() };
            assert!(world.tree_band().1 + world.guard() <= world.tree_radius);
            assert!(world.shrub_band().1 + world.guard() <= 490.);
            if grass { assert!(GRASS_FADE[1] + world.guard() <= GRASS_RADIUS); }
        }
    }

    #[test]
    fn shrubs_respect_edited_trunks_across_the_stream_edge_and_keep_pins() {
        use render::{biome::Biome, overrides::{Overrides, Pinned}, placement};
        let jungle = Biome::named("jungle").unwrap();
        let land = placement::TerrainWorld { seed: 1, style: &jungle.terrain, constraints: None };
        let (trees, shrubs): (Vec<_>, Vec<_>) = jungle.grown_rules().into_iter().partition(|r| r.id == placement::TREE);
        let world = World { tree_radius: 60., ..World::default() };
        let roots = |c, edits: &Overrides| woody_roots(&trees, &shrubs, &land, c, world, Some(edits));
        let mut edits = Overrides::default();
        let free = roots(Vec2::ZERO, &edits);
        let shrub = free.iter().find(|r| r.id >> 48 == u64::from(render::biome::SHRUB)).unwrap();
        let p = shrub.placement;
        let edge = Vec2::new(p.pos.x - 59.5, p.pos.z);
        let present = |c, edits: &Overrides, id| roots(c, edits).iter().any(|r| r.id == id);
        assert!(present(edge, &edits, shrub.id));
        let pin = Pinned { rule: placement::TREE, x: p.pos.x + 1., z: p.pos.z, lift: 0., yaw: 0., scale: Vec3::ONE, variant: 0 };
        let trunk = edits.add(pin);
        assert!(!present(edge, &edits, trunk));
        assert!(!present(edge, &edits, shrub.id));
        assert!(!present(edge + Vec2::X * 5., &edits, shrub.id));
        edits.replace(shrub.id, Pinned { rule: render::biome::SHRUB, x: p.pos.x, variant: p.variant as u32, ..pin });
        assert!(present(edge, &edits, shrub.id));
    }

    #[test]
    fn grass_cells_follow_terrain_changes() {
        let mut cache = GrassCells::default();
        let road = Arc::new(Constraints::default());
        let other = Arc::new(Constraints::default());
        let mut style = Style { grass: 1., ..Default::default() };
        let mut check = |seed, style: &Style, track: &Arc<Constraints>, offset, changed| {
            let calls = std::cell::Cell::new(0);
            let density = |_: f32, _: f32| { calls.set(calls.get() + 1); style.grass };
            let roots = cache.roots(seed, style, Some(track), &Slope, density, Vec2::ZERO, offset, 12.);
            assert_eq!(calls.get() > 0, changed);
            let fresh = GrassCells::default().roots(seed, style, Some(track), &Slope, density, Vec2::ZERO, offset, 12.);
            assert_eq!(roots, fresh);
        };
        check(1, &style, &road, 0, true);
        check(1, &style, &road.clone(), 0, false);
        check(2, &style, &road, 0, true);
        check(2, &style, &other, 0, true);
        check(2, &style, &other, 7, true);
        style.grass = 0.;
        check(2, &style, &other, 7, true);
    }

    #[test]
    fn grass_cache_reuses_samples_and_matches_fresh_streams() {
        let mut cache = GrassCells::default();
        let density_calls = std::cell::Cell::new(0);
        let density = |_: f32, _: f32| { density_calls.set(density_calls.get() + 1); 0.8 };
        let centres = [Vec2::ZERO, Vec2::ZERO, Vec2::new(-4., 3.), Vec2::new(500., -500.), Vec2::ZERO];
        for (step, centre) in centres.into_iter().enumerate() {
            density_calls.set(0);
            let roots = cache.roots(1, &Style::default(), None, &Slope, density, centre, 7, 12.);
            let generated = density_calls.get();
            let fresh = GrassCells::default().roots(1, &Style::default(), None, &Slope, density, centre, 7, 12.);
            assert_eq!(roots, fresh);
            if step == 1 {
                assert_eq!(generated, 0);
            }
            if centre == Vec2::new(-4., 3.) {
                assert!(generated < (density_calls.get() - generated) / 2);
            }
            // Leaving a field drops even its bare cells.
            assert!(cache.placements.cells_for(1, &Style::default(), None, 7).len() <= 19 * 19);
        }
    }

    #[test]
    fn streamed_grass_cells_keep_ids_terrain_orientation_and_catalog_offset() {
        let style=Style {grass:1.,..Style::default()};
        let mut cells = GrassCells::default();
        let a=cells.roots(1,&style,None,&Slope,|_,_|style.grass,Vec2::ZERO,7,12.);
        let b=cells.roots(1,&style,None,&Slope,|_,_|style.grass,Vec2::new(4.,0.),7,12.);
        assert!(!a.is_empty());let mut overlap=0;
        for root in &a {
            let p=root.placement;
            assert!((p.pos.y-(0.2*p.pos.x-0.1*p.pos.z-0.015)).abs()<1e-5);
            assert!(p.up.abs_diff_eq(Vec3::new(-0.2,1.,0.1).normalize(),1e-5));
            assert!(!(2.0..4.0).contains(&p.pos.x));assert!((7..7+GRASS_VARIANT_SEEDS.len()).contains(&p.variant));
            let next = b.iter().find(|r| r.id == root.id);
            let inside = Vec2::new(p.pos.x, p.pos.z).distance(Vec2::new(4., 0.)) <= 12.;
            assert_eq!(next.is_some(), inside, "no thinning in the overlap");
            if let Some(next) = next { assert_eq!(root,next); overlap+=1; }
        }
        assert!(overlap>a.len()/3);
    }
}
