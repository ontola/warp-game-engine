//! A game folder as an `app::Game`: the Luau modules' hooks at a fixed
//! tick, the world drawn from the entities, hot reload of scripts and
//! sound patches, debug commands, live control over MCP, the players (from
//! a Splitscreen Club party host when one launched the game) and the start menu.
use crate::api::{self, Cam, Core, HudItem, Phase, Player, Requests, Rng, Shared};
use crate::party::{self, Party, SeatInfo};
use crate::config::GameToml;
use crate::{knobs, luajson};
use crate::sky::SkyChoice;
use crate::sounds::{check_params, Bank, SoundOut};
use crate::surface::GameSurface;
use crate::world::World;
use app::{Buttons, Controls, Draw, Frame, Game};
use audio::synth::{Ear, SoundSender};
use glam::Vec3;
use render::atmosphere::{AtmosphereCache, BakeQuality};
use render::hud::{FontFace, HudDrawList, TextRun};
use render::sky::{bake_live, PreparedSky};
use render::{primitives, Camera, Lighting};
use script::mlua::{self, Function, Table, Value};
use script::{Host, Limits};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Top-level folders of a game that hold no Luau modules.
pub const NOT_MODULES: &[&str] = &["sounds", "assets", "scripts"];

/// How often (in ticks) files are checked for edits: about 4 times a second at 60 Hz.
const POLL_TICKS: u64 = 15;
/// Seconds of play before Start opens the menu (under a party host).
const START_GRACE: f32 = 1.0;

/// The baked skies, shared by every game in the process (`sky.warm` fills
/// it in the background so a later `sky.set` does not stall a frame).
pub(crate) fn sky_cache() -> &'static Mutex<AtmosphereCache> {
    static CACHE: std::sync::OnceLock<Mutex<AtmosphereCache>> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Bake a sky preset into the shared cache on a background thread.
pub(crate) fn warm_sky(choice: SkyChoice) {
    let SkyChoice::Preset(settings) = choice else { return };
    let bake = move || {
        let mut cache = sky_cache().lock().unwrap_or_else(|p| p.into_inner());
        let _ = bake_live(0, settings, &mut cache, BakeQuality::default());
    };
    // A browser has no threads: bake now.
    #[cfg(target_arch = "wasm32")]
    bake();
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(bake);
}

/// Options from the command line that override `game.toml`.
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    pub players: Option<usize>,
    pub bots: Option<usize>,
    pub seed: Option<u64>,
    pub sky: Option<String>,
    /// Played for real (not a script or test): `fresh_seed` applies.
    pub fresh: bool,
    /// The people and their seats, when a page host seats them (the
    /// browser): names, colours and faces, and later joins and leaves
    /// follow ([`crate::web::set_seats`]). Overrides `players`.
    pub seats: Option<Vec<SeatInfo>>,
}

/// `WARP_FACES=FILE` (a JSON list of profile payloads, or of objects with an
/// `avatar`, like the Game Room's demo-faces.json) gives players without a
/// lobby those pictures, to see a game's portraits in a script or window.
fn preview_face(i: usize) -> String {
    let Some(file) = std::env::var_os("WARP_FACES") else { return String::new() };
    let list = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let Some(list) = list.as_ref().and_then(|l| l.as_array()).filter(|l| !l.is_empty()) else {
        eprintln!("[warp] WARP_FACES: no list of faces in {}", file.to_string_lossy());
        return String::new();
    };
    let one = &list[i % list.len()];
    match one.get("avatar").unwrap_or(one) { serde_json::Value::String(s) => s.clone(), other => other.to_string() }
}

/// A seed nobody chose: the clock, mixed with the last one.
fn fresh_seed(last: u64) -> u64 {
    let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mut x = now ^ last.rotate_left(17) ^ 0x9e37_79b9_7f4a_7c15;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) % 1_000_000_000 + 1
}

/// A game's full tier while the low one draws it (`app::web::light_first`).
#[cfg(target_arch = "wasm32")]
pub(crate) struct FullTier {
    behind: app::web::Behind,
    name: String,
    /// The scene was rebuilt since: it may need other pipelines.
    stale: bool,
    /// When a frame first found the pipelines ready, and the last frame.
    ready: Option<web_time::Instant>,
    drawn: Option<web_time::Instant>,
}

#[cfg(target_arch = "wasm32")]
impl FullTier {
    /// The game's surface must be installed.
    fn compile(gpu: &render::Gpu, name: &str, scene: &render::Scene, light: &Lighting, explosions: bool) -> Self {
        let tier = render::frame::force_forward();
        render::frame::set_force_forward(false);
        let behind = app::web::compile_behind(gpu, name, || render::slowly::at_once(Self::stand_in(gpu, name, scene, light, explosions)));
        render::frame::set_force_forward(tier);
        Self::new(behind, name)
    }

    /// [`FullTier::compile`] in slices; `switches` puts in the game's surface
    /// and the full tier.
    pub(crate) async fn compile_slowly(gpu: &render::Gpu, name: &str, switches: impl Fn(bool), scene: &render::Scene, light: &Lighting, explosions: bool) -> Self {
        Self::new(app::web::compile_behind_slowly(gpu, name, switches, Self::stand_in(gpu, name, scene, light, explosions)).await, name)
    }

    fn new(behind: app::web::Behind, name: &str) -> Self { FullTier { behind, name: name.into(), stale: false, ready: None, drawn: None } }

    async fn stand_in(gpu: &render::Gpu, name: &str, scene: &render::Scene, light: &Lighting, explosions: bool) -> render::Renderer {
        let r = render::Renderer::slowly(gpu, scene, light, true).await;
        render::slowly::pause().await;
        r.warm_later_pipelines(gpu);
        render::slowly::pause().await;
        // What the frame that moves to the full tier makes besides.
        if explosions && let Err(e) = r.prepare_explosions(gpu) { app::web::log(&format!("{name}: explosions on the full tier: {e}")); }
        r
    }
}

/// How long the move to the full tier waits for a quiet moment.
#[cfg(target_arch = "wasm32")]
const FULL_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Whether this frame moves the game to the full tier. Its pipelines must be
/// compiled for the scene as it is now, or the browser compiles them in the
/// frame (Neon Trails: no frames for 32-55 s, 10 December 2026): a scene
/// rebuilt since compiles in the background again first. The move itself
/// takes a frame of 0.1 s (Neon Siege) to 0.5 s (Dead Miles), so it waits up to
/// [`FULL_WAIT`] for one nobody plays: the first, the menu, coming back
/// from the room.
#[cfg(target_arch = "wasm32")]
fn full_now(full: &mut Option<FullTier>, world: &crate::world::World, surface: &GameSurface, menu: bool, frame: &Frame, light: &Lighting) -> bool {
    let Some(f) = full else { return false };
    let now = web_time::Instant::now();
    let first = frame.renderer().is_none();
    let back = f.drawn.replace(now).is_some_and(|t| now - t > std::time::Duration::from_secs(1));
    // The first frame marks its own scene for a rebuild too: the one compiled.
    if (world.rebuild && !first) || !world.added.is_empty() || surface.pending() { f.stale = true; return false; }
    if !f.behind.ready() { return false; }
    if f.stale {
        surface.install();
        *f = FullTier::compile(frame.gpu, &f.name, &world.scene, light, world.explosions_prepared.is_some());
        return false;
    }
    let ready = *f.ready.get_or_insert(now);
    if !(first || menu || back || now - ready >= FULL_WAIT) { return false; }
    app::web::log(&format!("{}: moving to the full renderer", f.name));
    let _ = app::web::made_since();
    *full = None;
    true
}

pub struct LuaGame {
    pub dir: PathBuf,
    /// A one-file game: its file name in `dir` (the only module).
    pub single: Option<String>,
    pub cfg: GameToml,
    host: Host,
    core: Shared,
    /// Modules whose `init` has run (by name), so a reload does not re-run it.
    inited: BTreeSet<String>,
    /// The light of the applied sky, before `light.set` overrides.
    light: Lighting,
    applied_sky: Option<SkyChoice>,
    sky_upload: Option<PreparedSky>,
    /// The renderer made on a helper thread before the first frame
    /// ([`LuaGame::scene_for_renderer`]): that frame only takes it.
    renderer_ahead: Option<render::Renderer>,
    /// The game draws on the low tier while its full tier compiles.
    #[cfg(target_arch = "wasm32")]
    full: Option<FullTier>,
    daylight: Option<render::daylight::DaylightCycle>,
    /// The next one, while it is made in pieces ([`LuaGame::next_scene_piece`]).
    daylight_ahead: Option<render::daylight::DaylightBake>,
    log: VecDeque<String>,
    pub live: Option<live::Live>,
    /// The `logs` tool's buffer (usable while `live` is out serving).
    live_logs: Option<live::Logs>,
    seed: u64,
    /// A new seed each New round (`fresh_seed`, played for real).
    fresh: bool,
    default_sky: SkyChoice,
    /// Print log lines to stdout (off for tests that read `logs()`).
    pub echo: bool,
    /// Stable native pad assignments in standalone multiplayer.
    pad_seats: Vec<Option<app::Device>>,
    /// The Splitscreen Club party host that launched the game, if any.
    pub party: Option<Party>,
    /// The start menu, when open: the selected item.
    menu: Option<usize>,
    /// Stick position in the menu last tick, for one step per push.
    menu_stick: f32,
    /// Ticks the party has been running since its start or resume.
    running_for: u32,
    /// A `prepare` was handled; tell the host ready after the next frame.
    ready_due: bool,
    /// A view had depth of field last frame (`camera.set` f_stop).
    lens_open: std::cell::Cell<bool>,
    /// A window shell reported startup ([`app::Game::loading`]).
    windowed: bool,
    /// `WARP_BEAT`: a metronome or nothing instead of the host's beat.
    pub beat_override: Option<beat::Override>,
    /// The dance at the last tick; frames show it a little further on.
    groove: beat::Groove,
    /// Ticks seen, for the file checks (the game's own tick stops while paused).
    polls: u64,
    /// Notices edits to the game's files off the tick (started on the first check).
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    watch: Option<crate::watch::Watch>,
    /// Page audio belongs to this game, including while it is parked. The
    /// shell's own menu, voice chat and the next game's preload are separate.
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_audio: Option<crate::web::GameAudio>,
    /// The next player id: ids are never reused in a session.
    next_id: u32,
    quit: bool,
    /// "Back to lobby" was chosen ([`app::Game::take_back`]).
    back: bool,
    /// The last page host seats this game followed ([`crate::web::set_seats`]).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    page_seats: u64,
    /// The game's own surface shader (surface.wgsl).
    surface: GameSurface,
    /// main.luau as it runs after temporary knob changes (not saved yet).
    trial: Option<String>,
    editor_pages: (Vec<render::debug_ui::DebugMenu>, Vec<render::debug_ui::DebugControl>),
    /// Online couches: hosting other couches, or following a host.
    pub(crate) online: online_game::Online,
    /// Computer players picked in the start menu (0 to 3), over game.toml's
    /// `bots`, `min_players` and the room's AI seats; None until picked.
    bots_chosen: Option<usize>,
    /// The seats the roster was last built from, to build it again when the
    /// computer players change.
    seats_given: (Vec<SeatInfo>, bool),
}

#[path = "online_game.rs"]
mod online_game;
#[path = "mod_content.rs"]
mod mod_content;

/// The start menu's items: Joep's convention for every Splitscreen Club game
/// (the title on top, Resume, then New round; no button hints).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem { Resume, NewRound, Bots, Option(usize), BackToLobby, Quit }

impl MenuItem {
    pub fn label(self) -> &'static str { match self { MenuItem::Resume => "Resume", MenuItem::NewRound => "New round", MenuItem::Bots => "Computer players", MenuItem::Option(_) => "Option", MenuItem::BackToLobby => "Back to lobby", MenuItem::Quit => "Quit" } }
}

/// One of a game's own start-menu options (its `options` export): a label
/// and the values to pick from. `game.option(id)` reads the choice.
#[derive(Clone, Debug, PartialEq)]
pub struct GameOption { pub id: String, pub label: String, pub values: Vec<String>, pub default: String }

/// The most computer players the start menu offers.
pub const MAX_MENU_BOTS: usize = 3;

const LOG_KEEP: usize = 200;

/// How long `init` runs at a stretch beside a page that keeps drawing: at
/// least, and at most where a frame of the page takes longer.
#[cfg(target_arch = "wasm32")]
const SLICE: std::time::Duration = std::time::Duration::from_millis(8);
#[cfg(target_arch = "wasm32")]
const MOST: std::time::Duration = std::time::Duration::from_millis(250);

/// Whether the renderer must hear about the lenses this frame: while one is
/// open, and once more when the last one closes. Remembers `open` in `was`.
fn lens_due(was: &std::cell::Cell<bool>, open: bool) -> bool {
    was.replace(open) || open
}

impl LuaGame {
    /// Load a game folder, or a one-file game (a `.luau` file whose `--!`
    /// header holds its settings; `sounds/` beside it still holds patches).
    /// `sound` is where sounds go (the speakers, an offline mixer, or None
    /// for silence).
    pub fn load(path: &Path, over: &Overrides, sound: Option<SoundSender>) -> Result<Self, String> {
        Self::load_with_storage(path, over, sound, crate::storage::Location::Memory)
    }

    pub fn load_with_storage(path: &Path, over: &Overrides, sound: Option<SoundSender>, location: crate::storage::Location<'_>) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        crate::ahead::models_here(if vfs::is_dir(path) { path } else { path.parent().unwrap_or(Path::new(".")) });
        let mut g = Self::open(path, over, sound, location, None)?;
        g.start_new();
        g.load_editor_pages();
        crate::ahead::forget_models(&g.dir);
        Ok(g)
    }

    /// [`LuaGame::load_with_storage`] beside a page that keeps drawing: what
    /// can be is made in the background workers, and `init` runs in short
    /// slices.
    #[cfg(target_arch = "wasm32")]
    pub async fn load_slowly(path: &Path, over: &Overrides, sound: Option<SoundSender>, location: crate::storage::Location<'_>) -> Result<Self, String> {
        crate::ahead::in_workers(path).await;
        app::web::yield_to_browser().await;
        let bank = Self::bank(path);
        app::web::yield_to_browser().await;
        let mut g = Self::open(path, over, sound, location, Some(bank))?;
        app::web::yield_to_browser().await;
        let mut at = web_time::Instant::now();
        let (mut slices, mut longest) = (0, std::time::Duration::ZERO);
        let mut pause = async || {
            let now = web_time::Instant::now();
            slices += 1;
            longest = longest.max(now - at);
            app::web::yield_to_browser().await;
            at = web_time::Instant::now();
            // As long as the room took for its frame: half the time each,
            // however slow the machine draws.
            (at - now).clamp(SLICE, MOST)
        };
        for (i, f) in g.fresh_inits() {
            g.host.run_slowly(i, "init", &f, SLICE, &mut pause).await;
            pause().await;
            g.flush_log();
        }
        app::web::log(&format!("{}: init in {slices} pieces, longest {:.0} ms", g.dir.display(), longest.as_secs_f32() * 1000.0));
        g.load_editor_pages();
        crate::ahead::forget_models(&g.dir);
        Ok(g)
    }

    /// The game's sounds, decoded, and what to say about them.
    fn bank(path: &Path) -> (Bank, Vec<String>) {
        let dir = if vfs::is_dir(path) { path } else { path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")) };
        let sounds_dir = dir.join("sounds");
        let mut bank = Bank::new(vfs::is_dir(&sounds_dir).then_some(sounds_dir)).with_samples(dir);
        let lines = bank.scan();
        (bank, lines)
    }

    /// The game with its scripts loaded, before any `init`.
    pub(crate) fn open(path: &Path, over: &Overrides, sound: Option<SoundSender>, location: crate::storage::Location<'_>, bank: Option<(Bank, Vec<String>)>) -> Result<Self, String> {
        // A folder whose only script is its game (`my-game/my-game.luau`).
        let found = if vfs::is_dir(path) { crate::config::one_file_in(path) } else { None };
        let path = found.as_deref().unwrap_or(path);
        let single = vfs::is_file(path).then(|| path.file_name().map(|n| n.to_string_lossy().into_owned())).flatten();
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let dir = if single.is_some() { parent } else { path };
        let mut cfg = if single.is_some() { GameToml::load_file(path)? } else { GameToml::load(dir)? };
        if let Some(p) = over.players {
            let most = cfg.max_people.max(4);
            if !(1..=most).contains(&p) { return Err(format!("--players {p}: 1 to {most}")); }
            cfg.players = p;
        }
        if let Some(b) = over.bots {
            if b > 7 { return Err(format!("--bots {b}: 0 to 7")); }
            cfg.bots = b;
        }
        if let Some(s) = over.seed { cfg.seed = s; }
        let fresh = over.fresh && over.seed.is_none() && cfg.fresh_seed;
        if fresh { cfg.seed = fresh_seed(0); }
        let default_sky = SkyChoice::parse(over.sky.as_deref().unwrap_or(&cfg.sky))?;
        let (bank, lines) = bank.unwrap_or_else(|| Self::bank(path));
        let mut world = World::new(dir, cfg.max_entities);
        world.scene.style = crate::surface::load_style(dir)?;
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        let detail = app::web::query_param("detail");
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        let detail = std::env::var("WARP_SURFACE_DETAIL").ok();
        // Phones take the cheaper materials unless `detail=full`.
        world.scene.graphics.low_surface_detail = match detail.as_deref() { Some("low") => true, Some("full") => false, _ => crate::phone() };
        let core: Shared = Arc::new(Mutex::new(Core {
            draw_alpha: 1.0,
            storage: if cfg.storage { Some(crate::storage::Storage::open(dir, &cfg.id, location).map_err(|e| format!("storage: {e}"))?) } else { None },
            world,
            plants: Default::default(),
            cells: Default::default(),
            sounds: SoundOut::new(bank, sound),
            roster: Vec::new(),
            hud: Vec::new(),
            screen: cfg.size,
            views: Vec::new(),
            rng: Rng(cfg.seed),
            fresh,
            sky: default_sky,
            light: Default::default(),
            post: Default::default(),
            lamps: Vec::new(),
            rooms: crate::room_scene::RoomScene::new(cfg.room_lighting),
            spots: Vec::new(),
            prev_spot_parents: Vec::new(),
            humans: crate::humans::Humans::new(&cfg.humans),
            tick: 0,
            tick_rate: cfg.tick_rate,
            title: cfg.title.clone(),
            requests: Requests::default(),
            shared_view: !cfg.split,
            options: Vec::new(),
            phase: Phase::Sim,
            pointer: None,
            pointer_moves: 0,
            crosshair: false,
            phone_out: Vec::new(),
            phone_sent: 0,
            phone_last: Vec::new(),
            settings: Vec::new(),
            fonts: Self::fonts(dir, &cfg)?,
            beat: None,
            groove: Default::default(),
        }));
        let shared = core.clone();
        let mut host = Host::new(Limits { memory: cfg.memory_mb << 20, steps: cfg.steps }, move |lua, base| api::register(lua, base, shared))?;
        host.ignore(NOT_MODULES);
        if single.is_none() { host.enable_libraries(); }
        crate::kit::install(&mut host);
        let mut g = LuaGame { dir: dir.to_path_buf(), single: single.clone(), seed: cfg.seed, fresh, cfg, host, core, inited: BTreeSet::new(), light: Lighting::default(), applied_sky: None, sky_upload: None, renderer_ahead: None, daylight: None, daylight_ahead: None,
            log: VecDeque::new(), live: None, live_logs: None, default_sky, echo: true, party: None, pad_seats: Vec::new(), menu: None, menu_stick: 0.0, running_for: 0, ready_due: false, lens_open: Default::default(), windowed: false, beat_override: beat::Override::from_env(), groove: Default::default(), polls: 0,
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))] watch: None,
            next_id: 1, quit: false, back: false, page_seats: 0, surface: GameSurface::new(dir), trial: None, editor_pages: Default::default(),
            #[cfg(target_arch = "wasm32")] web_audio: None,
            #[cfg(target_arch = "wasm32")] full: None,
            online: Default::default(), bots_chosen: None, seats_given: (Vec::new(), false) };
        g.surface.install();
        match &over.seats {
            Some(seats) => { let seats = g.with_bots(seats); g.seat_all(&seats, true); }
            None => {
                let people: Vec<SeatInfo> = (0..g.cfg.players).map(|i| SeatInfo { seat: i, name: format!("Player {}", i + 1), color: None, bot: false, couch: None, skin: String::new(), avatar: preview_face(i), profile: String::new() }).collect();
                let people = g.with_bots(&people);
                g.seat_all(&people, false);
            }
        }
        for l in lines { g.say(l); }
        if let Some(name) = &single { g.host.only(name); }
        g.host.watch(dir.to_path_buf());
        // Players' mods the host switched on (engine/docs/mods.md).
        g.host.mods_from_env();
        g.flush_log();
        g.inline_sounds();
        g.mod_content();
        Ok(g)
    }

    /// Measure from now on where the scripts' time goes (`warp profile`).
    pub fn profile_scripts(&mut self) -> script::profile::Profile { self.host.profile() }

    pub fn core(&self) -> std::sync::MutexGuard<'_, Core> { api::lock(&self.core) }

    /// The game's own HUD fonts (game.toml `fonts`), read once per file and
    /// kept for the life of the process: reloads and new rounds reuse them.
    fn fonts(dir: &Path, cfg: &GameToml) -> Result<BTreeMap<String, FontFace>, String> {
        static LOADED: std::sync::Mutex<BTreeMap<PathBuf, &'static [u8]>> = std::sync::Mutex::new(BTreeMap::new());
        let mut out = BTreeMap::new();
        for (name, file) in &cfg.fonts {
            let path = dir.join(file);
            let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
            let bytes = match loaded.get(&path) {
                Some(b) => *b,
                None => {
                    let b: &'static [u8] = Box::leak(vfs::read(&path).map_err(|e| format!("game.toml: fonts.{name} {file:?}: {e}"))?.into_boxed_slice());
                    loaded.insert(path.clone(), b);
                    b
                }
            };
            out.insert(name.clone(), render::hud::register_font(bytes));
        }
        Ok(out)
    }

    fn say(&mut self, line: String) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.echo { println!("{line}"); }
        // In a browser the page's log (the console; on screen with ?debug).
        #[cfg(target_arch = "wasm32")]
        if self.echo { app::web::log(&line); }
        self.log.push_back(line.clone());
        while self.log.len() > LOG_KEEP { self.log.pop_front(); }
        if let Some(l) = &self.live_logs { l.push(line); }
    }

    fn flush_log(&mut self) { for l in self.host.drain_log() { self.say(l); } }

    /// Recent log lines: prints, loads, errors, reloads.
    pub fn logs(&self) -> Vec<String> { self.log.iter().cloned().collect() }

    /// Run `hook` in every module that exports it, in path order.
    fn hook(&mut self, hook: &str, args: impl Fn() -> mlua::Result<mlua::MultiValue>) {
        for (m, f) in self.host.each(hook) { self.call_one(m, hook, &f, &args); }
    }

    fn call_one(&mut self, m: usize, hook: &str, f: &Function, args: &impl Fn() -> mlua::Result<mlua::MultiValue>) {
        self.host.run(m, hook, |_| f.call::<()>(args()?));
        self.flush_log();
    }

    /// Sound patches the modules export as source (`sounds = { name = [[...]] }`).
    fn inline_sounds(&mut self) {
        let found: Vec<(String, String)> = self.host.modules().iter().filter_map(|m| m.exports.as_ref())
            .filter_map(|e| e.raw_get::<Option<mlua::Table>>("sounds").ok().flatten())
            .flat_map(|t| t.pairs::<String, String>().filter_map(|kv| kv.ok()).collect::<Vec<_>>()).collect();
        let lines: Vec<String> = { let mut c = self.core(); found.iter().filter_map(|(n, src)| c.sounds.bank.add_source(n, src)).collect() };
        for l in lines { self.say(l); }
    }

    /// `init` for every loaded module that has not had it yet.
    pub(crate) fn start_new(&mut self) {
        for (i, f) in self.fresh_inits() { self.call_one(i, "init", &f, &|| Ok(mlua::MultiValue::new())); }
    }

    /// The `init`s [`LuaGame::start_new`] is to run, now taken as run.
    fn fresh_inits(&mut self) -> Vec<(usize, Function)> {
        let fresh: Vec<(usize, String)> = self.host.modules().iter().enumerate()
            .filter(|(_, m)| m.exports.is_some() && !self.inited.contains(&m.name)).map(|(i, m)| (i, m.name.clone())).collect();
        fresh.into_iter().filter_map(|(i, name)| {
            self.inited.insert(name);
            Some((i, self.host.modules()[i].exports.as_ref()?.raw_get::<Option<Function>>("init").ok().flatten()?))
        }).collect()
    }

    /// Whether the game's files may have changed since the last reload.
    /// Natively a thread watches them ([`crate::watch`]); a browser or
    /// phone keeps its files in memory, where looking costs nothing.
    fn files_changed(&mut self) -> bool {
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        {
            let dirs = self.host.watched_dirs();
            let watch = self.watch.get_or_insert_with(|| crate::watch::Watch::new(dirs.clone()));
            watch.set_dirs(dirs);
            // Recordings still downloading land outside these folders.
            watch.take() || self.core().sounds.bank.waiting_for_samples()
        }
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        true
    }

    /// Reload edited scripts and sound patches now. Returns what changed.
    pub fn reload(&mut self) -> Vec<String> {
        let mut lines = self.core().sounds.bank.scan();
        lines.extend(self.surface.scan());
        let before = self.host.generation();
        let changed = self.host.poll();
        self.flush_log();
        if !changed.is_empty() { self.inline_sounds(); }
        if self.host.generation() != before { self.mod_content(); }
        // An edit on disk wins over temporary changes.
        if changed.iter().any(|n| *n == self.main_name()) { self.trial = None; }
        // Changed modules that already ran init get `reload()` instead.
        for name in &changed {
            let Some(i) = self.host.modules().iter().position(|m| &m.name == name) else { continue };
            let m = &self.host.modules()[i];
            if m.error.is_some() || !self.inited.contains(name) { continue; }
            if let Some(f) = m.exports.as_ref().and_then(|e| e.raw_get::<Option<Function>>("reload").ok().flatten()) {
                self.call_one(i, "reload", &f, &|| Ok(mlua::MultiValue::new()));
            }
        }
        self.inited.retain(|n| self.host.modules().iter().any(|m| &m.name == n));
        self.start_new();
        if changed.iter().any(|n| *n == self.main_name()) { self.load_editor_pages(); }
        lines.extend(changed.iter().map(|n| match self.host.modules().iter().find(|m| &m.name == n) {
            Some(m) => match &m.error { Some(e) => format!("{n}: {e}"), None => format!("{n}: reloaded") },
            None => format!("{n}"),
        }));
        for l in &lines { if l.starts_with("sounds/") { self.say(l.clone()); } }
        lines
    }

    /// Start over: clear the world and every module's `state`, reseed, run `init`.
    pub fn restart(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(audio) = self.web_audio.take() {
            // CPAL may already hold part of an old line. Drop that queue
            // rather than playing it when the new round leaves the menu.
            drop(audio);
            let (output, sender) = crate::web::game_audio();
            self.web_audio = output;
            self.core().sounds.replace_output(sender);
        }
        {
            let mut c = self.core();
            c.world.clear();
            c.plants.clear();
            c.cells = Default::default();
            c.sounds.stop_all();
            c.rng = Rng(self.seed);
            c.tick = 0;
            c.sky = self.default_sky;
            c.light = Default::default();
            c.post = Default::default();
            c.lamps.clear();
            c.rooms.clear();
            c.spots.clear();
            c.prev_spot_parents.clear();
            c.humans.clear();
            for p in &mut c.roster { p.cam = Cam::default(); }
        }
        self.menu = None;
        for m in self.host.modules() { let _ = m.state().clear(); }
        self.inited.clear();
        self.say("restarted".into());
        self.mod_content();
        self.start_new();
    }

    /// The Splitscreen Club game id: game.toml's `id`, else the folder name.
    pub fn game_id(&self) -> String { if self.cfg.id.is_empty() { self.live_name() } else { self.cfg.id.clone() } }

    /// Connect to the party host that launched the game (GAMENIGHT=1 or
    /// GAMENIGHT_ADDR). The game then waits for the host's `prepare`.
    pub fn connect_party(&mut self) -> bool {
        self.party = Party::connect(&self.game_id());
        let (companion, settings) = (self.companion(), self.declared_settings());
        if let Some(party) = &mut self.party {
            party.set_max_seats(self.cfg.max_people);
            party.offer_phone(companion, settings);
        }
        if self.party.is_some() { self.say(format!("splitscreen-club: waiting for the party host ({})", self.game_id())); }
        self.party.is_some()
    }

    /// The phone screen to offer the party host: game.toml's `companion`
    /// page as (absolute folder, page in it).
    fn companion(&self) -> Option<(String, String)> {
        let page = Path::new(self.cfg.companion.as_deref()?);
        let folder = self.dir.join(page.parent()?);
        let folder = folder.canonicalize().unwrap_or(folder);
        Some((folder.to_string_lossy().into_owned(), page.file_name()?.to_string_lossy().into_owned()))
    }

    /// The entry module's `settings` export, as `declare_settings` sends it:
    /// what the host (its app and session assistant) may change.
    fn declared_settings(&self) -> Option<Json> {
        let t = self.host.modules().iter().filter_map(|m| m.exports.as_ref()).filter_map(|e| e.raw_get::<Option<Table>>("settings").ok().flatten()).next()?;
        Some(crate::luajson::to_json(&Value::Table(t))).filter(|j| j.as_array().is_some_and(|a| !a.is_empty()))
    }

    /// A phone screen of `profile`'s player sent `data`, or opened or
    /// closed (`presence`): `phone_message(p, data)` or `phone_changed(p, connected)`.
    fn phone_event(&mut self, profile: &str, data: Option<Json>, presence: Option<bool>) {
        let found = {
            let mut c = self.core();
            let Some(p) = c.roster.iter_mut().find(|p| !p.bot && !p.profile.is_empty() && p.profile == profile) else { return };
            if let Some(on) = presence { p.phones = if on { p.phones + 1 } else { p.phones.saturating_sub(1) }; }
            p.clone()
        };
        let lua = self.host.lua().clone();
        let Ok(t) = api::player_table(&lua, &found) else { return };
        match (data, presence) {
            (Some(data), _) => self.hook("phone_message", || Ok(mlua::MultiValue::from_vec(vec![Value::Table(t.clone()), crate::luajson::from_json(&lua, &data)?]))),
            (None, Some(on)) => self.hook("phone_changed", || Ok(mlua::MultiValue::from_vec(vec![Value::Table(t.clone()), Value::Boolean(on)]))),
            _ => {}
        }
    }

    /// `phone ID JSON` / `phone ID on|off`: a player's phone as a script or
    /// agent plays it, with or without a party host.
    fn phone_command(&mut self, rest: &str) -> Result<String, String> {
        let (id, what) = rest.split_once(' ').ok_or("phone ID JSON | phone ID on|off")?;
        let id: u32 = id.trim().parse().map_err(|_| format!("phone {id}: a player id"))?;
        let profile = {
            let mut c = self.core();
            let p = c.roster.iter_mut().find(|p| p.id == id && !p.bot).ok_or_else(|| format!("phone {id}: no such person"))?;
            if p.profile.is_empty() { p.profile = format!("local-{id}"); }
            p.profile.clone()
        };
        match what.trim() {
            "on" => { self.phone_event(&profile, None, Some(true)); Ok(format!("player {id}: phone on")) }
            "off" => { self.phone_event(&profile, None, Some(false)); Ok(format!("player {id}: phone off")) }
            json => { let data: Json = serde_json::from_str(json).map_err(|e| format!("phone {id}: {e}"))?; self.phone_event(&profile, Some(data), None); Ok(format!("player {id}: phone sent")) }
        }
    }

    /// `people` and the game's own bots (`bots` in game.toml), on seats 100 and up.
    fn with_bots(&self, people: &[SeatInfo]) -> Vec<SeatInfo> {
        people.iter().filter(|s| !s.bot).cloned()
            .chain((0..self.bots_chosen.unwrap_or(self.cfg.bots)).map(|i| SeatInfo { seat: 100 + i, name: format!("Bot {}", i + 1), color: None, bot: true, couch: None, skin: String::new(), avatar: String::new(), profile: String::new() })).collect()
    }

    /// The page host's seats changed ([`crate::web::set_seats`]): follow
    /// them as a party's mid-session change does. Once per change; a game
    /// paused meanwhile follows when it ticks again.
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    fn page_seats(&mut self) {
        let Some((version, seats)) = crate::web::seats_after(self.page_seats) else { return };
        self.page_seats = version;
        let seats = self.with_bots(&seats);
        self.reseat(&seats);
        let people = self.core().roster.iter().filter(|p| !p.bot).count();
        app::web::log(&format!("{}: {people} people after the seats changed", self.cfg.title));
    }

    /// Players for these seats (people first, then bots), filled up with
    /// bots to `min_players`. `seated` keeps the Splitscreen Club seat numbers.
    fn seat_all(&mut self, seats: &[SeatInfo], seated: bool) {
        self.seats_given = (seats.to_vec(), seated);
        // Computer players picked in the menu: that many bots, whatever the
        // room's AI seats or `min_players` say.
        let chosen = self.bots_chosen;
        let mut kept = 0;
        let seats: Vec<SeatInfo> = seats.iter().filter(|s| !s.bot || chosen.is_none_or(|n| { kept += 1; kept <= n })).cloned().collect();
        let seats = &seats[..];
        // A new session numbers its players from 1 again.
        self.next_id = 1;
        let mut roster = Vec::new();
        // People left to right on the couch, so `players.list()` starts in
        // couch order whatever order the host lists its seats in.
        let mut order: Vec<&SeatInfo> = seats.iter().filter(|s| !s.bot).collect();
        order.sort_by_key(|s| s.couch.unwrap_or(i64::MAX));
        order.truncate(self.cfg.max_people);
        order.extend(seats.iter().filter(|s| s.bot));
        for s in order {
            let mut p = Player::new(self.next_id, s.name.clone(), s.color, s.bot);
            self.next_id += 1;
            if seated { p.seat = Some(s.seat); }
            p.couch = s.couch;
            if !s.bot { p.set_face(&s.skin, &s.avatar); }
            p.profile = s.profile.clone();
            roster.push(p);
        }
        let mut n = roster.iter().filter(|p| p.bot).count();
        let fill = |len: usize, bots: usize| match chosen { Some(want) => bots < want, None => len < self.cfg.min_players };
        while fill(roster.len(), n) {
            n += 1;
            roster.push(Player::new(self.next_id, format!("Bot {n}"), None, true));
            self.next_id += 1;
            if roster.len() >= 8 { break; }
        }
        roster.truncate(8);
        self.core().roster = roster;
        self.assign_views();
    }

    /// People look through the split-screen views in couch order (who sits
    /// left gets the left view), also after a move on the couch mid-game.
    /// Without people, the first player's camera fills the screen (a
    /// bots-only demo).
    fn assign_views(&mut self) {
        let mut c = self.core();
        let mut k = 0;
        let split = !c.shared_view;
        for p in &mut c.roster { p.view = None; }
        for i in api::couch_order(&c.roster) {
            let p = &mut c.roster[i];
            p.view = (!p.bot && (split || k == 0)).then(|| { k += 1; k - 1 });
        }
        if k == 0 && let Some(p) = c.roster.first_mut() { p.view = Some(0); }
    }

    fn views(&self) -> usize {
        let c = self.core();
        let mut v: Vec<usize> = c.roster.iter().filter_map(|p| p.view).collect();
        v.sort_unstable();
        v.dedup();
        v.len().max(1)
    }

    /// The party's seats changed mid-session: names and colours follow,
    /// a new seat joins (`player_joined(p)`), a gone seat leaves
    /// (`player_left(p)`), and `players_changed()` runs after any change.
    /// When the people's left-to-right order on the couch changed (a move in
    /// the lobby, or a join or leave), `couch_changed(order)` runs last.
    fn reseat(&mut self, seats: &[SeatInfo]) {
        // A restart from the bot menu must retain the latest lobby profiles.
        self.seats_given = (seats.to_vec(), true);
        let (mut joined, mut left) = (Vec::new(), Vec::new());
        let mut changed = false;
        let before = api::couch_ids(&self.core().roster);
        {
            let mut c = api::lock(&self.core);
            for p in &mut c.roster {
                let Some(seat) = p.seat else { continue };
                if let Some(s) = seats.iter().find(|s| s.seat == seat) {
                    let color = s.color.unwrap_or(p.color);
                    if p.name != s.name || p.color != color || p.couch != s.couch { changed = true; }
                    p.name = s.name.clone();
                    p.color = color;
                    p.couch = s.couch;
                    if !p.bot { changed |= p.set_face(&s.skin, &s.avatar); }
                    if p.profile != s.profile { p.profile = s.profile.clone(); p.phones = 0; }
                }
            }
            let gone: Vec<usize> = c.roster.iter().enumerate().filter(|(_, p)| p.seat.is_some_and(|seat| !seats.iter().any(|s| s.seat == seat))).map(|(i, _)| i).collect();
            for i in gone.into_iter().rev() { left.push(c.roster.remove(i)); }
            let people = c.roster.iter().filter(|p| !p.bot).count();
            let mut bots = c.roster.iter().filter(|p| p.bot).count();
            for s in seats.iter().filter(|s| !c.roster.iter().any(|p| p.seat == Some(s.seat))) {
                if !s.bot && people + joined.iter().filter(|p: &&Player| !p.bot).count() >= self.cfg.max_people { continue; }
                if s.bot && self.bots_chosen.is_some_and(|n| bots >= n) { continue; }
                if s.bot { bots += 1; }
                let mut p = Player::new(self.next_id, s.name.clone(), s.color, s.bot);
                self.next_id += 1;
                p.seat = Some(s.seat);
                p.couch = s.couch;
                if !p.bot { p.set_face(&s.skin, &s.avatar); }
                p.profile = s.profile.clone();
                joined.push(p);
            }
            for p in &joined {
                let at = if p.bot { c.roster.len() } else { c.roster.iter().position(|q| q.bot).unwrap_or(c.roster.len()) };
                c.roster.insert(at, p.clone());
            }
        }
        self.assign_views();
        let lua = self.host.lua().clone();
        for p in &left {
            if let Ok(t) = api::player_table(&lua, p) { self.hook("player_left", || Ok(mlua::MultiValue::from_vec(vec![Value::Table(t.clone())]))); }
        }
        for p in &joined {
            if let Ok(t) = api::player_table(&lua, p) { self.hook("player_joined", || Ok(mlua::MultiValue::from_vec(vec![Value::Table(t.clone())]))); }
        }
        if changed || !joined.is_empty() || !left.is_empty() { self.hook("players_changed", || Ok(mlua::MultiValue::new())); }
        self.couch_moved(&before);
    }

    /// `couch_changed(order)` when the people's couch order is no longer
    /// `before`: `order` is `players.by_couch()`, left to right.
    pub(crate) fn couch_moved(&mut self, before: &[u32]) {
        let after = api::couch_ids(&self.core().roster);
        if after == before { return; }
        self.say(format!("couch order: {after:?}"));
        let lua = self.host.lua().clone();
        let core = self.core.clone();
        self.hook("couch_changed", || {
            let c = api::lock(&core);
            let order = lua.create_table()?;
            for (n, i) in api::couch_order(&c.roster).into_iter().enumerate() { order.raw_set(n + 1, api::player_table(&lua, &c.roster[i])?)?; }
            Ok(mlua::MultiValue::from_vec(vec![Value::Table(order)]))
        });
    }

    /// The beat for the scripts this tick, or for a frame `alpha` of the way
    /// to the next: the host's, or `WARP_BEAT`'s metronome in the game's own time.
    fn keep_beat(&mut self, alpha: Option<f32>) {
        let host = self.party.as_ref().and_then(|p| p.music_beat());
        let (tick, rate) = { let c = self.core(); (c.tick as f64, c.tick_rate as f64) };
        let ahead = alpha.unwrap_or(0.0) as f64;
        let beat = match self.beat_override { Some(o) => o.beat((tick + ahead) / rate), None => host };
        if alpha.is_none() { self.groove.step(1.0 / rate, beat); }
        let groove = self.groove.later(ahead / rate);
        let mut c = self.core();
        (c.beat, c.groove) = (beat, groove);
    }

    /// Splitscreen Club's lifecycle. None without a party; Some(None) while the
    /// game waits or is paused by the host; else the seats' controls.
    fn party_tick(&mut self, dt: f32) -> Option<Option<Vec<Controls>>> {
        let evs = self.party.as_mut()?.poll();
        for ev in evs {
            match ev {
                party::Ev::Prepare(seats) => {
                    self.seat_all(&seats, true);
                    // Honest progress past the shell's 75 %: the match's own
                    // set-up (init), then its people and scene (draw).
                    if self.windowed { self.loading(80, "setting up the match"); }
                    let t = web_time::Instant::now();
                    self.restart();
                    if self.windowed { self.say(format!("{} loading: match set up in {} ms", app::manners::stamp(), t.elapsed().as_millis())); }
                    // In a window, ready once a frame of the new match is
                    // drawn: the scene is built then, so the host never shows
                    // a game still loading. Headless, at once.
                    if self.windowed { self.ready_due = true; } else { self.party.as_mut().expect("party").ready(); }
                }
                party::Ev::Seats(seats) => self.reseat(&seats),
                party::Ev::Phone { profile, data } => self.phone_event(&profile, Some(data), None),
                party::Ev::PhonePresence { profile, connected } => self.phone_event(&profile, None, Some(connected)),
                party::Ev::Setting { key, value } => {
                    self.say(format!("setting {key} = {value}"));
                    {
                        let mut c = self.core();
                        c.settings.retain(|(k, _)| *k != key);
                        c.settings.push((key.clone(), value.clone()));
                    }
                    let lua = self.host.lua().clone();
                    self.hook("setting_changed", || Ok(mlua::MultiValue::from_vec(vec![Value::String(lua.create_string(&key)?), crate::luajson::from_json(&lua, &value)?])));
                }
                party::Ev::Dispose => {
                    self.menu = None;
                    let mut c = self.core();
                    c.world.clear();
                    c.rooms.clear();
                    c.sounds.stop_all();
                }
            }
        }
        let seats: Vec<usize> = self.core().roster.iter().filter(|p| !p.bot).map(|p| p.seat.unwrap_or(usize::MAX)).collect();
        let takes = self.takes_joins();
        let party = self.party.as_mut()?;
        party.watch_joins(takes);
        self.running_for = if party.running() { self.running_for.saturating_add(1) } else { 0 };
        Some(party.running().then(|| party.controls(&seats, dt, false)))
    }

    pub fn menu_items(&self) -> Vec<MenuItem> {
        let mut items = vec![MenuItem::Resume, MenuItem::NewRound];
        if self.offers_bots() { items.push(MenuItem::Bots); }
        items.extend((0..self.game_options().len()).map(MenuItem::Option));
        // A page with a lobby (the browser host) or a Splitscreen Club host
        // goes back to it, the game paused. Alone the game quits.
        if app::host_takes_back() || self.party.is_some() { items.push(MenuItem::BackToLobby); }
        else { items.push(MenuItem::Quit); }
        items
    }

    pub fn menu_open(&self) -> bool { self.menu.is_some() }

    /// A game that plays computer players (game.toml's `bots` or
    /// `min_players`, or bots in the room) lets people pick how many,
    /// none included, in the start menu.
    fn offers_bots(&self) -> bool {
        self.cfg.bots > 0 || self.cfg.min_players > 1 || self.bots_chosen.is_some() || self.core().roster.iter().any(|p| p.bot)
    }

    /// How many computer players play now.
    pub fn bot_count(&self) -> usize { self.core().roster.iter().filter(|p| p.bot).count() }

    /// A menu item as shown: the computer players with their number.
    pub fn menu_label(&self, item: MenuItem) -> String {
        match item {
            MenuItem::Bots => format!("Computer players: {}", self.bot_count()),
            MenuItem::Option(k) => self.game_options().get(k).map(|o| format!("{}: {}", o.label, self.option_value(o))).unwrap_or_default(),
            i => i.label().into(),
        }
    }

    /// The game's own options for the start menu: the entry module's
    /// `options` export, a list of `{ id, label, values, default }`. At
    /// most eight, each with two to twelve values.
    pub fn game_options(&self) -> Vec<GameOption> {
        self.host.modules().iter().filter_map(|m| m.exports.as_ref())
            .filter_map(|e| e.raw_get::<Option<Table>>("options").ok().flatten())
            .next()
            .map(|t| t.sequence_values::<Table>().filter_map(|r| r.ok()).filter_map(|r| {
                let values: Vec<String> = r.raw_get::<Table>("values").ok()?.sequence_values::<Value>().filter_map(|v| v.ok()).filter_map(|v| v.to_string().ok()).take(12).collect();
                if values.len() < 2 { return None; }
                let id = r.raw_get::<String>("id").ok()?;
                let default = r.raw_get::<Value>("default").ok().filter(|v| !v.is_nil()).and_then(|v| v.to_string().ok()).filter(|d| values.contains(d)).unwrap_or_else(|| values[0].clone());
                Some(GameOption { label: r.raw_get::<String>("label").unwrap_or_else(|_| id.clone()), id, values, default })
            }).take(8).collect())
            .unwrap_or_default()
    }

    /// What is chosen for an option now: the people's pick, else its default.
    pub fn option_value(&self, o: &GameOption) -> String {
        self.core().options.iter().find(|(k, v)| *k == o.id && o.values.contains(v)).map(|(_, v)| v.clone()).unwrap_or_else(|| o.default.clone())
    }

    /// Pick the next (`step` 1) or previous (-1) value of option `k`. The
    /// game reads it with `game.option(id)` when it suits it (its next
    /// round, say); nothing restarts.
    pub fn step_option(&mut self, k: usize, step: i32) {
        let Some(o) = self.game_options().into_iter().nth(k) else { return };
        let at = o.values.iter().position(|v| *v == self.option_value(&o)).unwrap_or(0) as i32;
        let value = o.values[(at + step).rem_euclid(o.values.len() as i32) as usize].clone();
        self.set_option(&o.id, value);
    }

    fn set_option(&mut self, id: &str, value: String) {
        self.say(format!("{} menu: {id} = {value}", app::manners::stamp()));
        let mut c = self.core();
        c.options.retain(|(k, _)| k != id);
        c.options.push((id.to_string(), value));
    }

    /// Play with `n` computer players (0 to 3) from a new round on, the
    /// people staying as they are. The menu stays open on the same item.
    pub fn set_bots(&mut self, n: usize) {
        let n = n.min(MAX_MENU_BOTS);
        let menu = self.menu;
        self.bots_chosen = Some(n);
        let (seats, seated) = self.seats_given.clone();
        self.seat_all(&seats, seated);
        if self.fresh { self.seed = fresh_seed(self.seed); }
        self.restart();
        self.menu = menu;
        #[cfg(target_arch = "wasm32")]
        if let Some(audio) = &mut self.web_audio { audio.menu(self.menu.is_some()); }
        self.say(format!("{} menu: {n} computer players", app::manners::stamp()));
    }

    /// Where the start menu's title starts and its last item ends, in
    /// pixels: centred, or high up when the game draws under it (`menu`).
    fn menu_layout(&self, size: [u32; 2]) -> (f32, f32) {
        let s = (size[1] as f32 / 720.0).max(0.5) * crate::ui_scale();
        let n = self.menu_items().len() as f32;
        let (pitch, _, head) = Self::menu_pitch(n as usize);
        let under = (self.host.has("menu") && !self.menu_beside(size)) || !self.controls().is_empty();
        let centre = if under { size[1] as f32 * 0.26 } else { size[1] as f32 * 0.5 };
        // A long menu (a game with its own options) starts at the top edge.
        let top = (centre - (head - 32.0 + pitch * n) * s * 0.5).max(16.0 * s);
        (top, top + (head + pitch * n) * s)
    }

    /// Whether the game draws beside the start menu instead of under it:
    /// its `menu_beside` export is the narrowest aspect (width / height)
    /// for that, so a 16:9 screen uses its sides and a tall one stacks.
    fn menu_beside(&self, size: [u32; 2]) -> bool {
        let min = self.host.modules().iter().filter_map(|m| m.exports.as_ref())
            .filter_map(|e| e.raw_get::<Option<f32>>("menu_beside").ok().flatten())
            .next();
        min.is_some_and(|a| size[0] as f32 >= a * size[1].max(1) as f32)
    }

    /// Row height and font size of the menu's items and the title's height
    /// at 720p: smaller when a game's own options make the list long, so the
    /// controls list still fits under it.
    fn menu_pitch(items: usize) -> (f32, f32, f32) { if items > 6 { (38.0, 23.0, 84.0) } else { (56.0, 30.0, 96.0) } }

    /// The game's controls for the start menu: its `controls` export, a
    /// list of `{ button, what it does }` ("move", "A", "RT"...). The engine
    /// draws them per person, with each one's own glyph or key
    /// ([`api::draw_controls`]); the same in every Warp game.
    fn controls(&self) -> Vec<(String, String)> {
        self.host.modules().iter().filter_map(|m| m.exports.as_ref())
            .filter_map(|e| e.raw_get::<Option<Table>>("controls").ok().flatten())
            .next()
            .map(|t| t.sequence_values::<Table>().filter_map(|r| r.ok()).filter_map(|r| Some((r.raw_get::<String>(1).ok()?, r.raw_get::<String>(2).ok()?))).collect())
            .unwrap_or_default()
    }

    pub fn open_menu(&mut self) {
        self.menu = Some(0);
        self.menu_stick = 0.0;
        #[cfg(target_arch = "wasm32")]
        if let Some(audio) = &mut self.web_audio { audio.menu(true); }
    }

    fn close_menu(&mut self) {
        self.menu = None;
        #[cfg(target_arch = "wasm32")]
        if let Some(audio) = &mut self.web_audio { audio.menu(false); }
    }

    fn choose(&mut self, item: MenuItem) {
        if item == MenuItem::Bots { return self.set_bots((self.bot_count() + 1) % (MAX_MENU_BOTS + 1)); }
        if let MenuItem::Option(k) = item { return self.step_option(k, 1); }
        // Closing via Quit, Back or New Round must not briefly unpause
        // queued PCM. A parked game will resume on its own activation.
        if item == MenuItem::Resume { self.close_menu(); } else { self.menu = None; }
        match item {
            MenuItem::Resume => {}
            MenuItem::Bots | MenuItem::Option(_) => {}
            MenuItem::NewRound => {
                if self.fresh { self.seed = fresh_seed(self.seed); }
                self.restart()
            }
            MenuItem::BackToLobby => match self.party.as_ref() {
                Some(party) => party.to_lobby(),
                None => self.back = true,
            },
            MenuItem::Quit => self.quit = true,
        }
    }

    /// Start opens the menu; in the menu the game is frozen and any
    /// person's controller moves the selection. True while the menu has
    /// the controls (the game does not tick).
    fn menu_tick(&mut self, controls: &[Controls]) -> bool {
        let pressed = |b: u32| controls.iter().any(|c| c.pressed.has(b));
        let Some(sel) = self.menu else {
            // Not in the first moments of play: a Start tapped in the lobby
            // or while the game was loading must not open the game on its menu.
            let settled = self.party.is_none() || self.running_for as f32 >= START_GRACE * self.cfg.tick_rate;
            if pressed(Buttons::START) && settled {
                let who = controls.iter().position(|c| c.pressed.has(Buttons::START)).unwrap_or(0);
                self.say(format!("{} menu: opened by Start (player {})", app::manners::stamp(), who + 1));
                self.open_menu();
                return true;
            }
            return false;
        };
        let items = self.menu_items();
        let stick = controls.iter().map(|c| c.mv[1]).fold(0.0f32, |a, y| if y.abs() > a.abs() { y } else { a });
        let (up, down) = (pressed(Buttons::UP) || (stick > 0.5 && self.menu_stick <= 0.5), pressed(Buttons::DOWN) || (stick < -0.5 && self.menu_stick >= -0.5));
        self.menu_stick = stick;
        let n = items.len();
        if up { self.menu = Some((sel + n - 1) % n); }
        if down { self.menu = Some((sel + 1) % n); }
        let item = items[self.menu.unwrap_or(0)];
        let (left, right) = (pressed(Buttons::LEFT), pressed(Buttons::RIGHT));
        if item == MenuItem::Bots && (left || right) {
            let n = self.bot_count().min(MAX_MENU_BOTS);
            self.set_bots(if right { (n + 1).min(MAX_MENU_BOTS) } else { n.saturating_sub(1) });
        } else if let (MenuItem::Option(k), true) = (item, left || right) {
            self.step_option(k, if right { 1 } else { -1 });
        } else if pressed(Buttons::SOUTH) { self.choose(item); }
        else if pressed(Buttons::EAST) || pressed(Buttons::START) { self.close_menu(); }
        true
    }

    /// Run a menu item by label (`menu resume`, `menu new round`) for scripts and agents.
    fn menu_command(&mut self, what: &str) -> Result<String, String> {
        match what.trim() {
            "" | "open" => { self.say(format!("{} menu: opened by a command", app::manners::stamp())); self.open_menu(); Ok("menu open".into()) }
            "close" => { self.close_menu(); Ok("menu closed".into()) }
            w if w.to_lowercase().starts_with("computer players ") || w.to_lowercase().starts_with("bots ") => {
                let n: usize = w.rsplit(' ').next().unwrap_or("").parse().map_err(|_| format!("menu {w}: computer players 0 to {MAX_MENU_BOTS}"))?;
                if !self.offers_bots() { return Err("menu: this game plays no computer players".into()); }
                self.set_bots(n);
                Ok(self.menu_label(MenuItem::Bots))
            }
            w if self.game_options().iter().any(|o| w.to_lowercase().starts_with(&format!("{} ", o.id.to_lowercase()))) => {
                // `menu difficulty hard`: set one of the game's options.
                let o = self.game_options().into_iter().find(|o| w.to_lowercase().starts_with(&format!("{} ", o.id.to_lowercase()))).expect("checked above");
                let value = w[o.id.len()..].trim();
                let value = o.values.iter().find(|v| v.eq_ignore_ascii_case(value)).ok_or_else(|| format!("menu {}: one of {}", o.id, o.values.join(", ")))?.clone();
                self.set_option(&o.id, value.clone());
                Ok(format!("{}: {value}", o.label))
            }
            w => {
                let item = self.menu_items().into_iter().find(|i| i.label().eq_ignore_ascii_case(w)).ok_or_else(|| format!("menu {w}: one of open, close, {}", self.menu_items().iter().map(|i| i.label().to_lowercase()).collect::<Vec<_>>().join(", ")))?;
                self.choose(item);
                Ok(format!("{}", item.label()))
            }
        }
    }

    /// Hand the scripts' requests to the party host (or the log without one).
    fn send_requests(&mut self) {
        let phones: Vec<(Option<String>, Json)> = {
            let mut c = self.core();
            let out = std::mem::take(&mut c.phone_out);
            out.into_iter().filter_map(|(to, data)| match to {
                None => Some((None, data)),
                Some(id) => c.roster.iter().find(|p| p.id == id && !p.profile.is_empty()).map(|p| (Some(p.profile.clone()), data)),
            }).collect()
        };
        if let Some(party) = &self.party { for (to, data) in phones { party.phone_send(to.as_deref(), data); } }
        let r = std::mem::take(&mut self.core().requests);
        if r == Requests::default() { return; }
        let seats: Vec<(u32, Option<usize>)> = self.core().roster.iter().map(|p| (p.id, p.seat)).collect();
        for l in &r.logs { self.say(format!("room log: {l}")); }
        if r.finish { self.say("game.finish: the match is over".into()); }
        // In a browser page the page's host keeps the room log.
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        if self.party.is_none() { for l in &r.logs { crate::web::room_log(l); } }
        let Some(party) = self.party.as_mut() else { return };
        for l in &r.logs { party.room_log(l); }
        for (id, weak, strong, secs) in r.rumble {
            if let Some((_, Some(seat))) = seats.iter().find(|(i, _)| *i == id) { party.rumble(*seat, weak, strong, secs); }
        }
        if r.finish { party.finished(); }
    }

    fn main_state(&self) -> Option<Table> {
        let m = self.host.modules();
        m.iter().find(|m| m.name == "main.luau").or(m.first()).map(|m| m.state().clone())
    }

    /// Errors to show: load errors and modules whose hooks are off.
    pub fn errors(&self) -> Vec<String> {
        let mut out: Vec<String> = self.host.modules().iter().filter_map(|m| m.error.clone().or_else(|| m.broken.then(|| format!("{}: a hook failed; its hooks are off until the file changes (see logs)", m.name)))).collect();
        out.extend(self.core().sounds.bank.errors.iter().map(|(f, e)| match f.strip_prefix("inline:") { Some(n) => format!("sound {n}: {e}"), None => format!("sounds/{f}: {e}") }));
        out.extend(self.surface.error.clone());
        out.extend(self.core().humans.error().map(String::from));
        if self.host.modules().is_empty() { out.push("no Luau modules loaded".into()); }
        // A script error from a runtime older than its engine: say how to fix it.
        if !out.is_empty() { out.extend(crate::stale::note()); }
        out
    }

    pub fn state_json(&self) -> Json {
        let errors = self.errors();
        let game = self.main_state().map(|t| luajson::to_json(&Value::Table(t))).unwrap_or(Json::Null);
        let menu = self.menu.map(|i| json!({ "items": self.menu_items().iter().map(|m| self.menu_label(*m)).collect::<Vec<_>>(), "selected": i }));
        let modules: Vec<Json> = self.host.modules().iter().map(|m| json!({ "name": m.name, "error": m.error, "broken": m.broken })).collect();
        let c = self.core();
        let mut tags = std::collections::BTreeMap::<&str, u32>::new();
        for e in c.world.entities.values() { *tags.entry(e.tag.as_str()).or_default() += 1; }
        // One per part of the screen: the first player's on each view.
        let mut seen: Vec<(usize, Cam)> = c.roster.iter().filter_map(|p| p.view.map(|v| (v, p.cam))).collect();
        seen.sort_by_key(|(v, _)| *v);
        seen.dedup_by_key(|(v, _)| *v);
        let cams: Vec<Json> = seen.into_iter().map(|(_, k)| json!({ "pos": k.pos.to_array(), "target": k.target.to_array(), "fov": k.fov })).collect();
        let players: Vec<Json> = c.roster.iter().map(|p| json!({ "id": p.id, "name": p.name, "color": p.color, "bot": p.bot, "seat": p.seat, "couch": p.couch, "view": p.view })).collect();
        let phase = match self.party.as_ref().map(|p| p.phase()) {
            None => "standalone", Some(party::Phase::Idle) => "waiting", Some(party::Phase::Warm) => "ready", Some(party::Phase::Running) => "running", Some(party::Phase::Paused) => "paused",
        };
        let sounds = json!({ "loaded": c.sounds.bank.patches.keys().collect::<Vec<_>>(), "played": c.sounds.played,
            "recent": c.sounds.recent.iter().map(|(n, t)| json!({ "sound": n, "tick": t })).collect::<Vec<_>>() });
        json!({
            "title": c.title, "tick": c.tick, "time": c.tick as f64 / c.tick_rate as f64, "players": players, "phase": phase, "menu": menu,
            "sun_direction": match c.sky { SkyChoice::Clock {hour, ..} => Some(render::daylight::sun_at(hour).direction().to_array()), _ => None },
            "sky": c.sky.name(), "entities": c.world.entities.len(), "max_entities": c.world.capacity(), "tags": tags,
            "phones": json!({ "sent": c.phone_sent, "last": c.phone_last.iter().map(|(to, d)| json!({ "to": to, "data": d })).collect::<Vec<_>>() }),
            "cameras": cams, "sounds": sounds, "modules": modules, "errors": errors, "state": game,
            "room_lighting": c.rooms.status(),
            "clouds": c.light.sky_volume.and_then(|v| v.clouds.map(|cloud| json!({
                "coverage": cloud.coverage, "base": cloud.base_m, "thickness": cloud.thickness_m, "density": cloud.density,
                "wind": cloud.wind.to_array(), "shadow": cloud.shadow, "steps": cloud.steps, "light_steps": cloud.light_steps,
                "far": cloud.far_m, "aerial": v.aerial,
            }))),
            "grass": c.world.scene.meadow.as_ref().map(|m| json!({"patches": c.world.scene.meadow_footprints.len(),
                "grid": [m.width, m.height], "seed": m.seed, "distance": m.radius, "growth": m.growth})),
        })
    }

    /// One Luau chunk in the console, with `state` bound to main.luau's.
    pub fn luau(&mut self, code: &str) -> Result<String, String> {
        if let Some(s) = self.main_state() { let _ = self.host.console().raw_set("state", s); }
        let main = { let m = self.host.modules(); m.iter().position(|m| m.name == "main.luau").or((!m.is_empty()).then_some(0)) };
        self.host.console_in(main).map_err(|e| script::short(&e))?;
        let f = self.host.console_line(code)?;
        let r = f.call::<mlua::MultiValue>(()).map_err(|e| script::short(&e));
        self.flush_log();
        let vals = r?;
        Ok(if vals.is_empty() { "ok".into() } else { vals.iter().map(luajson::show).collect::<Vec<_>>().join("\t") })
    }

    /// Compile author source in its own restricted interpreter. The browser
    /// evaluates source in a worker and sends only its data to the live game.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn apply_story(&mut self, source: &str) -> Result<String, String> {
        let data = crate::story::evaluate(source)?;
        self.apply_story_data(data)
    }

    /// Only a game's opt-in installer can replace its active story. The
    /// trusted hook validates before committing and returns the accepted
    /// title, or (nil, message) without modifying the running mission.
    pub fn apply_story_data(&mut self, data: Json) -> Result<String, String> {
        crate::story::validate_data(&data)?;
        let name = self.main_name();
        let installer = self.host.modules().iter().find(|m| m.name == name && !m.broken)
            .and_then(|m| m.exports.as_ref()).and_then(|e| e.raw_get::<Option<Function>>("apply_story").ok().flatten())
            .ok_or("this game has no story installer")?;
        let (title, error): (Option<String>, Option<String>) = self.host.with_call_budget(|lua| {
            let value = luajson::from_json(lua, &data)?;
            installer.call(value)
        })?;
        title.ok_or_else(|| error.unwrap_or_else(|| "the game rejected the story".into()))
    }

    fn load_editor_pages(&mut self) {
        use mlua::LuaSerdeExt;
        let name = self.main_name();
        let result = (|| {
            let Some(exports) = self.host.modules().iter().find(|m| m.name == name).and_then(|m| m.exports.as_ref()) else { return Ok(Default::default()); };
            let value = exports.raw_get::<mlua::Value>("editor_pages").map_err(|e| e.to_string())?;
            if value.is_nil() { return Ok(Default::default()); }
            let pages: Vec<crate::editor_menus::Page> = self.host.lua().from_value(value).map_err(|e| e.to_string())?;
            if exports.raw_get::<Option<Function>>("editor_action").map_err(|e|e.to_string())?.is_none() {
                return Err("export an editor_action(id) handler alongside editor_pages".into());
            }
            crate::editor_menus::build(pages)
        })();
        self.editor_pages = result.unwrap_or_else(|e| { self.say(format!("editor_pages: {e}")); Default::default() });
    }

    /// The main script file (a one-file game's own file).
    fn main_file(&self) -> PathBuf { self.dir.join(self.single.as_deref().unwrap_or("main.luau")) }

    /// The game's knobs (see [`crate::knobs`]) with their current values.
    fn main_name(&self) -> String { self.single.clone().unwrap_or_else(|| "main.luau".into()) }

    /// main.luau as it runs: with temporary changes, else the file.
    fn main_source(&self) -> Result<String, String> {
        match &self.trial { Some(t) => Ok(t.clone()), None => vfs::read_to_string(self.main_file()).map_err(|e| e.to_string()) }
    }

    pub fn knobs(&self) -> Result<String, String> {
        let list = knobs::list(&knobs::parse(&self.main_source()?));
        Ok(if self.trial.is_some() { format!("{list}\n(some values are temporary: `keep` saves them in {}, `revert` undoes them)", self.main_name()) } else { list })
    }

    /// Run a module's `reload()` hook (after a load that did not come from
    /// a file poll).
    fn reloaded(&mut self, name: &str) {
        let Some(i) = self.host.modules().iter().position(|m| m.name == name) else { return };
        let m = &self.host.modules()[i];
        if m.error.is_some() || !self.inited.contains(name) { return; }
        if let Some(f) = m.exports.as_ref().and_then(|e| e.raw_get::<Option<Function>>("reload").ok().flatten()) {
            self.call_one(i, "reload", &f, &|| Ok(mlua::MultiValue::new()));
        }
    }

    /// Change a knob and reload. `persist` writes it into the file (ready
    /// to commit); otherwise only the running game changes, until `keep`
    /// saves or `revert` undoes it. A value that does not load is put back.
    pub fn set_knob(&mut self, name: &str, value: &str, persist: bool) -> Result<String, String> {
        let main = self.main_name();
        let before = self.main_source()?;
        let after = knobs::set(&before, name, value)?;
        if !persist {
            if let Err(err) = self.host.load_text(&main, &after) {
                let _ = self.host.load_text(&main, &before);
                self.flush_log();
                return Err(format!("{name} = {value} does not load, kept the old value: {err}"));
            }
            self.flush_log();
            self.trial = Some(after);
            self.mod_content();
            self.reloaded(&main);
            self.load_editor_pages();
            let broken = self.errors();
            return Ok(format!("{name} = {} (temporary: the game runs it, {main} is unchanged; `keep` saves, `revert` undoes){}", value.trim(), if broken.is_empty() { String::new() } else { format!("; {}", broken.join("; ")) }));
        }
        let file = self.main_file();
        let on_disk = vfs::read_to_string(&file).map_err(|e| e.to_string())?;
        vfs::write(&file, &after).map_err(|e| e.to_string())?;
        // 0.55 -> 0.28 keeps the size, and the time may not have moved yet.
        self.host.forget(&main);
        let lines = self.reload();
        if let Some(err) = self.host.modules().iter().find(|m| m.name == main).and_then(|m| m.error.clone()) {
            vfs::write(&file, &on_disk).map_err(|e| e.to_string())?;
            self.host.forget(&main);
            self.reload();
            return Err(format!("{name} = {value} does not load, kept the old value: {err}"));
        }
        let broken = self.errors();
        Ok(format!("{name} = {} (saved in {main}; {})", value.trim(), if broken.is_empty() { lines.join("; ") } else { broken.join("; ") }))
    }

    /// Save temporary changes into the file.
    pub fn keep(&mut self) -> Result<String, String> {
        let Some(t) = self.trial.take() else { return Ok("nothing temporary to keep".into()) };
        vfs::write(self.main_file(), &t).map_err(|e| e.to_string())?;
        let main = self.main_name();
        self.host.forget(&main);
        self.reload();
        Ok(format!("saved the temporary changes in {main}"))
    }

    /// Undo temporary changes: run the file again.
    pub fn revert(&mut self) -> Result<String, String> {
        if self.trial.take().is_none() { return Ok("nothing temporary to undo".into()); }
        let main = self.main_name();
        self.host.forget(&main);
        self.reload();
        Ok(format!("back to {main} as saved"))
    }

    pub fn help() -> &'static str {
        "commands: story SOURCE (apply a story) | lua CODE (run Luau against the game; `state` is main.luau's, and main.luau's globals and exports are in scope) | reload (scripts and sounds now) | restart (clear the world and state, run init) | sky NAME | sounds | entities [TAG] | menu [open|close|resume|new round] | phone ID JSON|on|off (a player's phone screen) | knobs | knob NAME VALUE (saved in main.luau) | trial NAME VALUE (only the running game) | keep | revert | logs | help"
    }

    fn input(&self, lua: &mlua::Lua, controls: &[Controls]) -> mlua::Result<Table> {
        const NAMES: &[(&str, u32)] = &[
            ("south", Buttons::SOUTH), ("east", Buttons::EAST), ("west", Buttons::WEST), ("north", Buttons::NORTH),
            ("left_shoulder", Buttons::LEFT_SHOULDER), ("right_shoulder", Buttons::RIGHT_SHOULDER), ("left_trigger", Buttons::LEFT_TRIGGER),
            ("right_trigger", Buttons::RIGHT_TRIGGER), ("select", Buttons::SELECT), ("start", Buttons::START),
            ("up", Buttons::UP), ("down", Buttons::DOWN), ("left", Buttons::LEFT), ("right", Buttons::RIGHT),
            ("jump", Buttons::SOUTH), ("fire", Buttons::RIGHT_TRIGGER), ("aim", Buttons::LEFT_TRIGGER),
        ];
        let none = Controls::default();
        let roster: Vec<(u32, bool)> = self.core().roster.iter().map(|p| (p.id, p.bot)).collect();
        let all = lua.create_table_with_capacity(roster.len(), 0)?;
        let mut person = 0;
        for (id, bot) in roster {
            // People's controls in roster order; bots get a neutral input.
            let c = if bot { &none } else { person += 1; controls.get(person - 1).unwrap_or(&none) };
            // Sized up front: a table that grows key by key throws away five
            // smaller copies of itself, which was most of a game's garbage per tick.
            let p = lua.create_table_with_capacity(0, 8)?;
            p.raw_set("move_x", c.mv[0])?;
            p.raw_set("move_y", c.mv[1])?;
            p.raw_set("look_x", c.look[0])?;
            p.raw_set("look_y", c.look[1])?;
            p.raw_set("aim_x", c.aim[0])?;
            p.raw_set("aim_y", c.aim[1])?;
            let (held, pressed) = (lua.create_table_with_capacity(0, NAMES.len())?, lua.create_table_with_capacity(0, NAMES.len())?);
            for &(n, b) in NAMES { held.raw_set(n, c.held.has(b))?; pressed.raw_set(n, c.pressed.has(b))?; }
            p.raw_set("held", held)?;
            p.raw_set("pressed", pressed)?;
            all.raw_set(id, p)?;
        }
        Ok(all)
    }

    /// Grown plants that changed or finished cooking go into a fresh scene
    /// (vegetation is attached last and cannot be taken out again), and the
    /// sky is applied to it again.
    /// For a host that makes the renderer on a helper thread (the Android
    /// host, so its room keeps moving: Warp Theft Auto froze it while it
    /// loaded): the scene work of the first frame now (plants, sky, people,
    /// rooms), then the scene and light to make the renderer from. Hand
    /// both back with [`LuaGame::set_renderer_ahead`].
    pub fn scene_for_renderer(&mut self, max_storage_binding: u64) -> Result<(render::Scene, Lighting), String> {
        self.attach_plants();
        self.attach_swarm()?;
        self.update_sky(1.0)?;
        let light = self.lighting(1.0);
        let mut c = api::lock(&self.core);
        let c = &mut *c;
        if !c.humans.is_empty() && !c.humans.attached() && c.humans.error().is_none()
            && let Err(e) = c.humans.attach(&mut c.world.scene, max_storage_binding) { c.humans.set_error(Some(format!("humans: {e}"))); }
        if c.rooms.enabled { crate::room_scene::prepare(&mut c.world.scene)?; }
        // Looks made in init are in this scene: not "new looks" that would
        // make the first frame throw the renderer made ahead away.
        c.world.added.clear();
        Ok((std::mem::take(&mut c.world.scene), light))
    }

    /// The next piece of what [`LuaGame::scene_for_renderer`] does in one
    /// go, for a page that keeps drawing in between; false once nothing is
    /// left but putting it together.
    pub fn next_scene_piece(&mut self, max_storage_binding: u64) -> bool {
        // Plants make a new scene: before anybody stands in it.
        self.attach_plants();
        let sky = self.core().sky;
        if let SkyChoice::Clock { weather, .. } = sky && self.daylight.as_ref().is_none_or(|d| d.weather != weather) {
            let mut baking = self.daylight_ahead.take().filter(|b| b.weather == weather).unwrap_or_else(|| render::daylight::DaylightBake::new(weather));
            match baking.step() {
                Ok(true) => self.daylight = baking.finish().ok(),
                Ok(false) => self.daylight_ahead = Some(baking),
                // The scene says so.
                Err(_) => return false,
            }
            return true;
        }
        let mut c = api::lock(&self.core);
        let c = &mut *c;
        if c.humans.is_empty() || c.humans.attached() || c.humans.error().is_some() { return false; }
        match c.humans.attach_next(&mut c.world.scene, max_storage_binding) {
            Ok(more) => more,
            Err(e) => { c.humans.set_error(Some(format!("humans: {e}"))); false }
        }
    }

    /// Resume took priority over the background renderer. Keep the scene
    /// including any attached actors for the next presentation of the room.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn restore_scene(&mut self, scene: render::Scene) {
        api::lock(&self.core).world.scene = scene;
    }

    /// Before a renderer made ahead: the game's surface.wgsl goes in (a
    /// browser reports its compile errors later, on the device's handler).
    pub fn surface_ahead(&mut self) {
        if !self.surface.pending() { self.surface.install(); return; }
        if let Some(line) = self.surface.apply(|| Ok(())) { self.say(line); }
    }

    /// The renderer made from [`LuaGame::scene_for_renderer`]'s scene, and
    /// that scene back.
    pub fn set_renderer_ahead(&mut self, renderer: render::Renderer, scene: render::Scene) {
        api::lock(&self.core).world.scene = scene;
        self.renderer_ahead = Some(renderer);
    }

    /// The full tier's pipelines, compiling for a scene that draws on the low
    /// tier until they are done ([`full_now`]).
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn set_full(&mut self, full: FullTier) { self.full = Some(full); }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn prepares_explosions(&self) -> bool { api::lock(&self.core).world.explosions_prepared.is_some() }

    fn attach_plants(&mut self) {
        let mut lines = Vec::new();
        let mut sky_again = false;
        {
            let mut c = api::lock(&self.core);
            c.plants.poll();
            lines.append(&mut c.plants.log);
            let has_plants = !c.plants.plants.is_empty();
            // Keep showing the old plants until every new one has cooked, so
            // a regrown row swaps at once instead of blinking out.
            // status() compares cook keys for every placement; settled vegetation
            // needs no polling beyond checking for newly completed cooks above.
            if (c.plants.dirty && c.plants.status().2 == 0) || (c.world.rebuild && has_plants && c.world.scene.gpu_forest.is_some()) {
                c.plants.dirty = false;
                let c = &mut *c;
                let started = web_time::Instant::now();
                let shown = c.world.fresh_scene().and_then(|_| { c.humans.detach(); c.plants.attach(&mut c.world.scene) });
                match shown {
                    Ok(n) => lines.push(format!("plants: {n} attached in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0)),
                    Err(e) => lines.push(format!("plants: not shown: {e}")),
                }
                sky_again = true;
            }
        }
        if sky_again { self.applied_sky = None; }
        for l in lines { self.say(l); }
    }

    fn attach_swarm(&self) -> Result<(), String> {
        if let Some(s) = &self.cfg.motion_swarm {
            let mut c = self.core();
            if c.world.scene.swarm.is_none() {
                render::swarm::reserve(&mut c.world.scene, s.count, s.origin.into(), s.scale)?;
                c.world.rebuild = true;
            }
        }
        Ok(())
    }

    /// The sky the scripts asked for, applied to the scene and the light.
    fn update_sky(&mut self, alpha: f32) -> Result<bool, String> {
        let want = self.core().sky;
        if let SkyChoice::Clock { previous, hour, weather } = want {
            let entering = !matches!(self.applied_sky, Some(SkyChoice::Clock { weather: w, .. }) if w == weather);
            if self.daylight.as_ref().is_none_or(|d| d.weather != weather) {
                self.daylight = Some(render::daylight::DaylightCycle::new(weather)?);
            }
            let cycle = self.daylight.as_mut().unwrap();
            let delta = (hour - previous + 12.).rem_euclid(24.) - 12.;
            let changed = cycle.sample(previous + delta * alpha.clamp(0., 1.));
            if entering {
                let mut c = api::lock(&self.core);
                cycle.sky().apply(&mut c.world.scene, &mut self.light);
                c.world.rebuild = true;
                self.sky_upload = None;
            }
            cycle.apply_lighting(&mut self.light);
            self.applied_sky = Some(want);
            return Ok(changed || entering);
        }
        if self.applied_sky == Some(want) { return Ok(false); }
        self.applied_sky = Some(want);
        let mut c = api::lock(&self.core);
        self.daylight = None;
        match want {
            SkyChoice::Clock { .. } => unreachable!(),
            SkyChoice::Gradient => {
                c.world.scene.sky = Some(primitives::gradient_sky([0.25, 0.45, 0.8], [0.75, 0.82, 0.9], [0.35, 0.33, 0.3]));
                c.world.scene.atmosphere = None;
                self.light = Lighting::default();
                c.world.rebuild = true;
                self.sky_upload = None;
            }
            SkyChoice::Preset(settings) => {
                let mut cache = sky_cache().lock().unwrap_or_else(|p| p.into_inner());
                match bake_live(0, settings, &mut cache, BakeQuality::default()) {
                    Ok(p) => {
                        let mut light = Lighting::default();
                        p.apply_scene(&mut c.world.scene, &mut light);
                        self.light = light;
                        self.sky_upload = Some(p);
                    }
                    Err(e) => { drop(c); self.say(format!("sky {}: {e}", want.name())); }
                }
            }
        }
        Ok(false)
    }

    fn lighting(&self, alpha: f32) -> Lighting {
        let mut l = self.light.clone();
        let c = self.core();
        let o = c.light;
        l.sky_volume = o.sky_volume;
        if let Some(s) = o.sun { l.sun_dir = s; }
        if let Some(v) = o.sun_lux { l.sun_lux = v; }
        if let Some(v) = o.sky_lux { l.sky_lux = v; }
        if let Some(v) = o.low_shadows { l.low_tier_shadow_m = v; }
        if let Some(v) = o.reflections { l.traced_reflections = f32::from(v); }
        if let Some(v) = o.ev100 { l.ev100 = v; }
        if let Some(a) = o.auto { l.auto_exposure = Some(a); }
        if let Some(v) = o.fog[0] { l.fog_start = v; }
        if let Some(v) = o.fog[1] { l.fog_end = v; }
        if let Some(v) = o.fog[2] { l.fog_density = v; }
        let p = c.post;
        l.contrast = p.contrast;
        l.saturation = p.saturation;
        l.vignette = p.vignette;
        l.grain = p.grain;
        l.aberration = p.aberration;
        // Surface waves and their contacts must use the same clock, including
        // frames between contacts when only the background swell is visible.
        l.time = if l.sky_volume.is_some() || self.cfg.motion_swarm.is_some() || c.world.water_active {
            c.render_time(alpha) as f32
        } else {
            c.tick as f32 / c.tick_rate
        };
        l
    }

    fn hud(&self, size: [u32; 2]) -> HudDrawList {
        let mut list = HudDrawList::new(size);
        if !has_picture(size) { return list; }
        let full = [0.0, 0.0, size[0] as f32, size[1] as f32];
        let rgba = |c: [f32; 4]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let s = (size[1] as f32 / 720.0).max(0.5) * crate::ui_scale();
        // The menu hides the game's HUD so nothing shows through it; what a
        // `menu` hook drew goes over the menu's backdrop.
        if self.menu.is_some() { list.rect(full, [0.02, 0.02, 0.05, 0.72], full); }
        let items = self.core().hud.clone();
        // `hud.tilt`: what follows is turned and scaled around a point.
        let mut turn: Option<render::hud::Turn> = None;
        for (k, item) in items.iter().enumerate() {
            match item {
                HudItem::Tilt { pivot, angle, scale } => turn = (*angle != 0.0 || *scale != 1.0).then_some(render::hud::Turn { pivot: *pivot, angle: *angle, scale: *scale }),
                HudItem::Box { rect, color, radius } => {
                    let [x, y, w, h] = *rect;
                    if w <= 0.0 || h <= 0.0 { continue; }
                    let scale = turn.map_or(1.0, |t| t.scale);
                    let at = |p: [f32; 2]| turn.map_or(p, |t| t.apply(p));
                    let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
                    if *radius > 0.25 {
                        // One outline: four quarter circles, finer when larger.
                        let r = radius.min(w / 2.0).min(h / 2.0);
                        let steps = ((r * scale).sqrt() * 1.5).ceil().clamp(2.0, 16.0) as usize;
                        let mut points = Vec::with_capacity(4 * (steps + 1));
                        for (q, c) in [[x + w - r, y + r], [x + w - r, y + h - r], [x + r, y + h - r], [x + r, y + r]].into_iter().enumerate() {
                            for s in 0..=steps {
                                let a = (q as f32 - 1.0 + s as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
                                points.push(at([c[0] + a.cos() * r, c[1] + a.sin() * r]));
                            }
                        }
                        list.smooth_polygon(&points, *color, full);
                    } else if turn.is_none() { list.rect(*rect, *color, full); }
                    else if *radius < 0.0 { list.polygon(&corners.map(at), *color, full); }
                    else { list.smooth_polygon(&corners.map(at), *color, full); }
                }
                HudItem::Polygon { points, color } => match turn {
                    Some(t) => {
                        let turned: Vec<_> = points.iter().map(|&p| t.apply(p)).collect();
                        list.polygon(&turned, *color, full);
                    }
                    None => list.polygon(points, *color, full),
                },
                HudItem::Circle { center, radius, color } => match turn {
                    Some(t) => list.circle(t.apply(*center), *radius * t.scale, *color, full),
                    None => list.circle(*center, *radius, *color, full),
                },
                HudItem::Text { text, pos, size: fs, color, align, width, outline, ink, font } => {
                    if *outline > 0.0 { list.outline(k as u64 + 1, *outline, rgba(*ink)); }
                    if let Some(t) = turn { list.turn(k as u64 + 1, t.pivot, t.angle, t.scale); }
                    list.text.push(TextRun {
                        id: k as u64 + 1, text: text.clone(), position: *pos, bounds: full, font_size: *fs, color: rgba(*color), font: *font, align: *align,
                        width: if *width > 0.0 { *width } else { (size[0] as f32 - pos[0]).max(fs * 4.0) },
                    });
                }
            }
        }
        // The start menu over the whole screen: the title, then the items.
        if let Some(sel) = self.menu {
            let w = size[0] as f32;
            let items = self.menu_items();
            let top = self.menu_layout(size).0;
            list.text.push(TextRun { id: 20_000, text: self.cfg.title.clone(), position: [0.0, top], bounds: full, font_size: 56.0 * s, color: [255, 255, 255, 255],
                font: FontFace::Title, align: render::hud::TextAlign::Center, width: w });
            let (pitch, font, head) = Self::menu_pitch(items.len());
            for (i, item) in items.iter().enumerate() {
                let y = top + (head + pitch * i as f32) * s;
                let on = i == sel;
                if on { list.rect([w * 0.5 - 210.0 * s, y - (pitch - font * 1.25) * 0.5 * s, 420.0 * s, pitch * s], [1.0, 1.0, 1.0, 0.16], full); }
                list.text.push(TextRun { id: 20_001 + i as u64, text: self.menu_label(*item), position: [0.0, y], bounds: full, font_size: font * s,
                    color: if on { [255, 214, 90, 255] } else { [230, 230, 240, 255] }, font: FontFace::Body, align: render::hud::TextAlign::Center, width: w });
            }
        }
        // Script errors stay on screen until fixed: live iteration needs to see them.
        let errors = self.errors();
        for (i, e) in errors.iter().take(6).enumerate() {
            list.text.push(TextRun { id: 10_000 + i as u64, text: e.chars().take(200).collect(), position: [12.0 * s, size[1] as f32 - (24.0 + 22.0 * (errors.len().min(6) - i) as f32) * s],
                bounds: full, font_size: 16.0 * s, color: [255, 110, 90, 255], font: FontFace::Body, align: render::hud::TextAlign::Left,
                // Never negative: the renderer refuses that, which ends the game.
                width: (size[0] as f32 - 24.0 * s).max(1.0) });
        }
        list
    }

    /// Listeners at the cameras.
    fn ears(&self) {
        let mut c = self.core();
        let ears = c.roster.iter().filter(|p| p.view.is_some()).map(|p| p.cam).map(|k| {
            let f = (k.target - k.pos).try_normalize().unwrap_or(Vec3::NEG_Z);
            let r = f.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
            Ear { pos: k.pos.to_array(), forward: f.to_array(), right: r.to_array() }
        }).collect();
        c.sounds.ears(ears);
    }

    pub fn command_line(&mut self, cmd: &str) -> Result<String, String> {
        let (head, rest) = cmd.trim().split_once(' ').map_or((cmd.trim(), ""), |(a, b)| (a, b.trim()));
        match head {
            "help" | "" => Ok(Self::help().into()),
            "lua" => self.luau(rest),
            #[cfg(not(target_arch = "wasm32"))]
            "story" => self.apply_story(rest),
            "reload" => { let l = self.reload(); Ok(if l.is_empty() { "nothing changed on disk".into() } else { l.join("\n") }) }
            "restart" => { self.restart(); Ok(format!("restarted at seed {}", self.seed)) }
            "sky" => { let s = SkyChoice::parse(rest)?; self.core().sky = s; Ok(format!("sky {}", s.name())) }
            "sounds" => Ok(self.core().sounds.bank.patches.values().map(|p| format!("{} ({})", p.name, p.params.iter().map(|(n, d)| format!("{n}={d}")).collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().join("\n")),
            "entities" => {
                let c = self.core();
                let lines: Vec<String> = c.world.entities.iter().filter(|(_, e)| rest.is_empty() || e.tag == rest)
                    .map(|(id, e)| {
                        let pos = e.world_pose().1;
                        format!("{id} {} {} pos {:.2} {:.2} {:.2}", e.shape.name(), if e.tag.is_empty() { "-" } else { &e.tag }, pos.x, pos.y, pos.z)
                    }).collect();
                Ok(if lines.is_empty() { "no entities".into() } else { lines.join("\n") })
            }
            "logs" => Ok(self.logs().join("\n")),
            "menu" => self.menu_command(rest),
            "phone" => self.phone_command(rest),
            "knobs" => self.knobs(),
            "knob" => { let (name, value) = rest.split_once(' ').ok_or("knob NAME VALUE")?; self.set_knob(name.trim(), value, true) }
            "trial" => { let (name, value) = rest.split_once(' ').ok_or("trial NAME VALUE")?; self.set_knob(name.trim(), value, false) }
            "keep" => self.keep(),
            "revert" => self.revert(),
            other => Err(format!("unknown command {other:?}; {}", Self::help())),
        }
    }

    /// Start live control: the generic MCP tools, plus `reload`, `restart` and `command`.
    pub fn start_live(&mut self, cfg: live::Config) -> Result<(), String> {
        let tools = vec![
            live::ToolSpec::new("reload", "Reload edited Luau modules and sound patches now (they also reload by themselves within a quarter second of a save). Returns what changed and any load error. A reload keeps the world and each module's `state` table and calls the module's `reload()` hook; `init` does not run again.", json!({ "type": "object", "properties": {} })),
            live::ToolSpec::new("restart", "Start the game over: remove every entity, clear every module's `state`, reseed the random generator and run `init` again.", json!({ "type": "object", "properties": {} })),
            live::ToolSpec::new("command", "One debug console line. `help` lists them: lua CODE, reload, restart, sky NAME, sounds, entities [TAG], knobs, knob NAME VALUE, logs.", json!({ "type": "object", "properties": { "line": { "type": "string" } }, "required": ["line"] })),
            live::ToolSpec::new("knobs", "The game's tweakable values (its `-- @knobs` block in main.luau) with their current values and what each does. Start here to change the look or feel.", json!({ "type": "object", "properties": {} })).read_only(),
            live::ToolSpec::new("set_knob", "Set one knob and hot-reload; the game's reload() hook applies it at once. With persist (the default) the value is written into main.luau, ready to commit. With persist false only the running game changes: `keep` saves such changes, `revert` undoes them. A value that does not load is put back.", json!({ "type": "object", "properties": { "name": { "type": "string" }, "value": { "type": "string", "description": "one Luau value, such as 0.5, true or \"#ff00ff\"" }, "persist": { "type": "boolean", "description": "write into main.luau (default true); false changes only the running game" } }, "required": ["name", "value"] })),
            live::ToolSpec::new("keep", "Save the temporary knob changes (set_knob with persist false) into main.luau.", json!({ "type": "object", "properties": {} })),
            live::ToolSpec::new("revert", "Undo the temporary knob changes: run main.luau as saved again.", json!({ "type": "object", "properties": {} })),
        ];
        let manifest = live::Manifest {
            name: self.live_name(),
            version: env!("CARGO_PKG_VERSION").into(),
            about: format!("\"{}\", a Warp game made of Luau scripts (main.luau), synth patches (sounds/*.luau) and assets, run by the `warp` executable.", self.cfg.title),
            guide: "Call `knobs` first: the values the game marks as tweakable, set with `set_knob` (live, and saved in main.luau; `persist: false` changes only the running game until `keep` or `revert`). For anything else, edit the game with write_file in the `game` folder: main.luau holds init(), tick(dt, input) and draw(); sounds/NAME.luau is the patch `NAME`. A saved file reloads at once: the world and the `state` table stay, so change code without losing the play session; call `restart` to run init again. The Luau API is in the folder's types.d.luau. `state` is the game's JSON (its `state` field is main.luau's state table); `run_luau` runs Luau against the live game, with main.luau's globals and exports in scope (call its functions: export a `debug` table of helpers); `screenshot` shows the frame; `render_sound` measures a patch without speakers. Errors appear in `state.errors`, `logs` and on screen.".into(),
            tools,
            roots: vec![live::Root::new("game", &self.dir, live::Reload::Game, "The game folder: main.luau and other modules, sounds/*.luau patches, game.toml, types.d.luau. A write reloads the scripts and sounds and reports load errors.").extensions(&["luau", "toml", "md", "json", "wgsl"])],
            features: live::Features { state: true, screenshot: true, luau: true, shaders: false, sound: true, costs: true },
        };
        let live = live::start(cfg, manifest)?;
        if let (Some(party), Some(file)) = (self.party.as_mut(), live.token_file()) {
            party.offer_live(format!("{} can be changed live while you play: its speed, difficulty, enemies, rules, colours, look and sounds, by editing the running game. Send any request to change the game as it is said.", self.cfg.title), file.to_path_buf());
        }
        for l in &self.log { live.log(l.clone()); }
        self.live_logs = Some(live.logs().clone());
        self.live = Some(live);
        Ok(())
    }

    pub fn live_name(&self) -> String {
        let stem = self.single.as_deref().and_then(|f| Path::new(f).file_stem()).map(|s| s.to_string_lossy().into_owned());
        let name = stem.or_else(|| self.dir.canonicalize().ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))).unwrap_or_else(|| self.cfg.title.clone());
        let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        slug.trim_matches('-').to_string()
    }
}

/// Bloom and the scripts' lamps onto the renderer (cheap when unchanged).
fn post(r: &render::Renderer, p: &api::Post, lamps: &[api::Lamp], spots: impl Iterator<Item = api::Spot>, mut lights: Vec<render::headlights::LocalLight>) -> Result<(), String> {
    let mut o = r.debug_options();
    let before = o;
    if let Some(b) = p.bloom {
        o.bloom_enabled = b > 0.0;
        o.bloom_strength = b;
        o.bloom_rounds = p.bloom_radius;
        o.bloom_threshold = p.bloom_threshold;
        o.bloom_screen = p.bloom_wide;
    }
    if o != before { r.set_debug_options(o)?; }
    // Transient blast lights come first. Keep script lamp order as their slots return.
    lights.truncate(api::MAX_LAMPS);
    let remaining = api::MAX_LAMPS - lights.len();
    lights.extend(lamps.iter().take(remaining).map(|l| {
        let lin = l.color.map(|c| c.clamp(0.0, 1.0).powf(2.2));
        render::headlights::LocalLight {
            position: l.pos,
            direction: glam::Vec3::NEG_Y,
            intensity_cd: glam::Vec3::from(lin) * l.intensity,
            range_m: l.range,
            inner_cos: 1.0,
            outer_cos: -1.0,
            source_radius_m: 0.1_f32.min(l.range * 0.5),
            falloff: 1.5,
        }
    }));
    r.set_local_lights(&lights)?;
    let spots: Vec<render::headlights::SpotLight> = spots.map(|l| {
        let lin = l.color.map(|c| c.clamp(0.0, 1.0).powf(2.2));
        // Any up that is not along the beam.
        let up = if l.dir.y.abs() > 0.9 { glam::Vec3::Z } else { glam::Vec3::Y };
        render::headlights::SpotLight {
            position: l.pos,
            direction: l.dir,
            up,
            intensity_cd: glam::Vec3::from(lin) * l.intensity,
            range_m: l.range,
            inner_angle_radians: l.inner,
            outer_angle_radians: l.angle,
        }
    }).collect();
    r.set_headlights(&spots)
}

impl Game for LuaGame {
    #[cfg(target_arch = "wasm32")]
    fn web_parked(&mut self, parked: bool) {
        if !parked { self.surface.install(); }
        if let Some(audio) = &mut self.web_audio { audio.park(parked, self.menu.is_some()); }
    }

    fn hdr(&self) -> Option<bool> { self.cfg.hdr }
    fn key_layout(&self) -> Option<&'static [(app::KeyCode, u32)]> {
        // A whole-keyboard alias for games with an interaction button.
        // Split keyboards keep each half's independent bindings.
        use app::{Buttons as B, KeyCode::*};
        let enabled = self.host.modules().iter().filter_map(|m| m.exports.as_ref())
            .any(|e| e.raw_get::<bool>("interact_i").unwrap_or(false));
        enabled.then_some(&[
            (Space, B::SOUTH), (Backspace, B::EAST), (KeyR, B::WEST),
            (KeyF, B::NORTH), (KeyI, B::NORTH), (KeyC, B::RIGHT_STICK),
            (KeyQ, B::LEFT_SHOULDER), (ControlLeft, B::LEFT_SHOULDER), (ControlRight, B::LEFT_SHOULDER),
            (KeyE, B::RIGHT_SHOULDER), (ShiftLeft, B::RIGHT_SHOULDER), (ShiftRight, B::RIGHT_SHOULDER),
            (Tab, B::SELECT), (Enter, B::START), (Comma, B::KEYBOARD_JOIN),
            (ArrowUp, B::UP), (ArrowDown, B::DOWN), (ArrowLeft, B::LEFT), (ArrowRight, B::RIGHT),
        ])
    }
    fn split(&self) -> render::SplitLayout {
        if self.cfg.split_layout.as_deref() == Some("side") { render::SplitLayout::SideBySide } else { render::SplitLayout::Stacked }
    }

    fn debug(&self) -> (Vec<render::debug_ui::DebugMenu>, Vec<render::debug_ui::DebugControl>) {
        self.editor_pages.clone()
    }

    fn debug_action(&mut self, action: render::debug_ui::DebugAction) {
        let render::debug_ui::DebugAction::Activate { id } = action else { return };
        if !self.editor_pages.1.iter().any(|b| b.id == id && b.enabled) { return; }
        let name = self.main_name();
        if let Some((i, f)) = self.host.each("editor_action").into_iter().find(|(i,_)| self.host.modules()[*i].name == name) {
            self.call_one(i, "editor_action", &f, &|| Ok(mlua::MultiValue::from_vec(vec![Value::Number(id as f64)])));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn beside(&mut self) -> Option<&mut (dyn Game + Send)> { Some(self) }

    /// The people; bots need no controls.
    fn local_players(&self) -> usize { self.core().roster.iter().filter(|p| !p.bot && p.remote.is_none()).count().max(1) }
    fn devices(&mut self, devices: &[(app::Device, Controls)]) {
        let players = self.local_players();
        if !self.cfg.gamepad_seats || self.party.is_some() || players < 2
            || cfg!(any(target_arch = "wasm32", target_os = "android")) {
            self.pad_seats.clear();
            return;
        }
        app::input::assign_local_pads(&mut self.pad_seats, devices, players);
    }

    fn seats(&self) -> Option<Vec<Vec<app::Device>>> {
        if self.pad_seats.is_empty() { return None; }
        let mut seats: Vec<Vec<_>> = self.pad_seats.iter().map(|p| p.iter().copied().collect()).collect();
        seats[0].push(app::Device::Keyboard);
        Some(seats)
    }

    // A new seat reaches a Luau game through the page's seats (`page_seats`,
    // then its `player_joined` hook), up to four people.
    fn takes_joins(&self) -> bool { self.core().roster.iter().filter(|p| !p.bot).count() < 4 }
    fn join_player(&mut self, _name: Option<&str>, _color: Option<[f32; 3]>) -> app::session::JoinResult { self.takes_joins().into() }
    // Under a desktop party host: the join hint and "<name> joined the game".
    fn notice(&mut self) -> Option<String> { self.party.as_mut()?.take_notice() }

    /// Under Splitscreen Club the party's controllers play: never grab the mouse
    /// (and so no click-to-capture hint on the TV).
    fn mouse_capture(&self) -> Option<bool> {
        if self.core().crosshair { return Some(false); }
        self.party.as_ref().map(|_| false)
    }

    /// The mouse for `hud.pointer`, in HUD pixels.
    fn pointer(&mut self, pointer: app::Pointer, size: [u32; 2]) {
        let mut c = self.core();
        let scale = [c.screen[0] as f32 / size[0].max(1) as f32, c.screen[1] as f32 / size[1].max(1) as f32];
        let at = pointer.position.map(|p| [p[0] * scale[0], p[1] * scale[1]]);
        if pointer.moved && at.is_some() { c.pointer_moves += 1; }
        if at.is_some() || pointer.moved { c.pointer = at; }
    }

    /// The pointer is a crosshair while the game aims with the mouse
    /// (`hud.crosshair`), not in the start menu.
    fn crosshair(&self) -> bool { self.menu.is_none() && self.core().crosshair }

    fn tick(&mut self, controls: &[Controls]) {
        // Frames until the next tick are drawn from here (Frame::alpha).
        {
            let mut c = self.core();
            c.tick_start();
            for p in &mut c.roster { p.cam_prev = p.cam; }
        }
        if self.is_following() {
            // Followers skip script reloads, but their own recordings can
            // finish downloading while they follow the host.
            self.polls += 1;
            if self.polls % POLL_TICKS == 0 { self.core().sounds.bank.scan_samples(&mut Vec::new()); }
            self.follow_tick(controls);
            return;
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::update_story(self);
        if let Some(mut l) = self.live.take() { l.serve(self); self.live = Some(l); }
        if self.polls % POLL_TICKS == 0 && self.polls > 0 && self.files_changed() { self.reload(); }
        self.polls += 1;
        let dt = 1.0 / self.cfg.tick_rate;
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        self.page_seats();
        // Under Splitscreen Club the party's controllers drive the seats; the game
        // only runs while the host says so.
        let controls = match self.party_tick(dt) {
            None => controls.to_vec(),
            Some(None) => { self.send_requests(); return; }
            Some(Some(c)) => c,
        };
        self.keep_beat(None);
        let controls = self.online_controls(controls);
        if self.menu_tick(&controls) { return; }
        // Built with the memory cap lifted: under it mlua guards every field it
        // sets with a closure of its own, some 80 KB of garbage a tick for eight players.
        let input = match self.host.unguarded(|lua| self.input(lua, &controls)) { Ok(t) => t, Err(e) => { self.say(format!("input: {e}")); return; } };
        self.core().humans.tick_start();
        self.hook("tick", || Ok(mlua::MultiValue::from_vec(vec![Value::Number(dt as f64), Value::Table(input.clone())])));
        {
            let mut c = self.core();
            c.world.step_fx(dt);
            let time = c.tick as f32 / c.tick_rate;
            if let Some(explosions) = &mut c.world.explosions {
                explosions.advance(time);
            }
            c.humans.tick(dt);
            c.tick += 1;
        }
        self.ears();
        self.send_requests();
        self.online_send();
    }

    fn screen(&self) -> app::Screen { self.party.as_ref().map_or(app::Screen::Normal, |p| p.screen()) }

    fn hidden_frame_due(&self) -> bool { self.ready_due }

    fn loading(&mut self, percent: u32, step: &str) {
        self.windowed = true;
        if let Some(p) = self.party.as_mut() { p.loading(percent, step); }
    }

    /// Escape opens and closes the start menu.
    fn escape(&mut self) -> bool {
        if self.menu.is_some() { self.close_menu(); } else { self.say(format!("{} menu: opened by Escape", app::manners::stamp())); self.open_menu(); }
        true
    }

    fn quit(&self) -> bool { self.quit }
    fn take_back(&mut self) -> bool { std::mem::take(&mut self.back) }

    fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
        // Online, this screen shows only this couch's views; the others' views
        // (and the HUD drawn into them) lie off screen.
        let shown = self.local_views();
        // A minimised window (1x1, app's floor for no pixels): scripts keep
        // the last real screen, and their draw hooks wait for the next one.
        // The rest runs on, so a game loading minimised still gets ready.
        let picture = has_picture(frame.size);
        let screen = if picture { frame.size } else { self.core().screen };
        let mut views: Vec<[f32; 4]> = render::split_rects_with(shown, screen[0], screen[1], frame.split).into_iter().map(|(x, y, w, h)| [x as f32, y as f32, w as f32, h as f32]).collect();
        views.resize(self.views().max(shown), crate::online::OFFSCREEN);
        {
            let mut c = self.core();
            c.screen = screen;
            c.views = views;
            c.hud.clear();
            c.phase = Phase::Draw;
            c.draw_alpha = frame.alpha;
        }
        self.keep_beat(Some(frame.alpha));
        // With the start menu open a game may draw under its items (its
        // `menu(y)` hook, y where the free space starts) instead of its HUD.
        if !picture {
            // Nothing to draw on.
        } else if self.is_following() {
            self.follow_hud(frame.size);
        } else if self.menu.is_some() {
            let mut below = self.menu_layout(frame.size).1;
            let controls = self.controls();
            if !controls.is_empty() { below = api::draw_controls(&mut self.core(), &controls, below, frame.size); }
            // Beside (a wide screen and the game's `menu_beside`): also
            // where the menu's column starts and ends, to draw left and right of it.
            let mut args = vec![Value::Number(below as f64)];
            if controls.is_empty() && self.menu_beside(frame.size) {
                let s = (frame.size[1] as f32 / 720.0).max(0.5) * crate::ui_scale();
                let half = frame.size[0] as f32 * 0.5;
                args.push(Value::Number((half - 230.0 * s) as f64));
                args.push(Value::Number((half + 230.0 * s) as f64));
            }
            self.hook("menu", || Ok(mlua::MultiValue::from_vec(args.clone())));
        } else {
            self.hook("draw", || Ok(mlua::MultiValue::new()));
        }
        self.core().phase = Phase::Sim;
        self.attach_plants();
        self.attach_swarm()?;
        let daylight_changed = self.update_sky(frame.alpha)?;
        let light = self.lighting(frame.alpha);
        let mut c = api::lock(&self.core);
        let mut surface_line = None;
        let added = std::mem::take(&mut c.world.added);
        let mut late = None;
        let loading = self.ready_due;
        let mut steps: Vec<String> = Vec::new();
        // Warp Humans join the scene before its first renderer.
        if !c.humans.is_empty() && !c.humans.attached() && c.humans.error().is_none() {
            if loading && let Some(p) = self.party.as_mut() { p.loading(88, "dressing the people"); }
            let t = web_time::Instant::now();
            let c = &mut *c;
            match c.humans.attach(&mut c.world.scene, u64::from(frame.gpu.limits.max_storage_buffer_binding_size)) {
                Ok(note) => if let Some(note) = note { late = Some(note); },
                // Shown in errors (and so failing script checks), tried no more.
                Err(e) => c.humans.set_error(Some(format!("humans: {e}"))),
            }
            c.world.rebuild = true;
            steps.push(format!("people {} ms", t.elapsed().as_millis()));
        }
        #[cfg(target_arch = "wasm32")]
        let full = full_now(&mut self.full, &c.world, &self.surface, self.menu.is_some(), frame, &light);
        #[cfg(not(target_arch = "wasm32"))]
        let full = false;
        let rebuild = std::mem::take(&mut c.world.rebuild) || frame.renderer().is_none() || full;
        if rebuild {
            #[cfg(target_arch = "wasm32")]
            render::startup_profile::force(true);
            if c.rooms.enabled { crate::room_scene::prepare(&mut c.world.scene)?; }
            if loading && let Some(p) = self.party.as_mut() { p.loading(93, "building the scene"); }
            let t = web_time::Instant::now();
            // A look first seen after the start stalls the game while the
            // renderer is rebuilt: name it so it can be warmed in init.
            if frame.renderer().is_some() && !added.is_empty() {
                let more = if added.len() > 4 { format!(" and {} more", added.len() - 4) } else { String::new() };
                late = Some(format!("renderer rebuilt mid-game for new looks: {}{more} (warm them in init with world.warm, or reuse a look)", added[..added.len().min(4)].join(", ")));
            }
            let ahead = self.renderer_ahead.take().filter(|_| frame.renderer().is_none() && added.is_empty() && !self.surface.pending());
            // Mid-game with an edit waiting: rebuild with the last good
            // surface (its pipelines are cached), and the edit compiles on a
            // thread from the next frame on. The low tier has no shade
            // pipelines to make apart: its surface goes in with the rebuild.
            let mid_game = !cfg!(target_arch = "wasm32") && frame.renderer().is_some_and(|r| !r.low_tier());
            if full {
                #[cfg(target_arch = "wasm32")]
                self.surface.install();
                frame.set_scene_full(&c.world.scene, &light);
            } else if let Some(r) = ahead {
                frame.set_renderer(r);
            } else if mid_game && self.surface.busy() {
                self.surface.defer();
                frame.set_scene(&c.world.scene, &light);
            } else if self.surface.pending() {
                let gpu = frame.gpu;
                surface_line = self.surface.apply(|| render::validated(gpu, || frame.set_scene(&c.world.scene, &light)));
            } else {
                // The last page prewarm may have installed a different game.
                #[cfg(target_arch = "wasm32")]
                self.surface.install();
                frame.set_scene(&c.world.scene, &light);
            }
            self.sky_upload = None;
            steps.push(format!("{} {} ms", if full { "full renderer" } else { "scene" }, t.elapsed().as_millis()));
            // A browser build has no KERN_STARTUP_PROFILE: name the slow parts.
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            if let Some(p) = frame.renderer().and_then(|r| r.startup_profile()) && p.total_cpu_ms >= 500.0 {
                app::web::log(&format!("renderer built in {}", p.slowest(6)));
            }
        } else {
            // An edited surface.wgsl compiles on a thread; frames keep the
            // last good version until it is done (a cold compile took 13 s).
            #[cfg(not(target_arch = "wasm32"))]
            if self.surface.ready() {
                let gpu = frame.gpu;
                surface_line = self.surface.finish(|job| frame.renderer_mut().ok_or("no renderer".to_string())?.finish_shader_reload(gpu, job));
            }
            if self.surface.pending() {
                let gpu = frame.gpu;
                match self.surface.begin(|| frame.renderer().ok_or("no renderer".to_string())?.begin_shader_reload(gpu)) {
                    crate::surface::Begun::Started(line) => surface_line = Some(line),
                    crate::surface::Begun::InFrame => surface_line = self.surface.apply(|| frame.renderer_mut().ok_or("no renderer".to_string())?.reload_shaders(gpu).map(|_| ())),
                    crate::surface::Begun::Nothing => {}
                }
            }
            if let Some(p) = self.sky_upload.take() {
                let gpu = frame.gpu;
                let mut l = light.clone();
                if let Some(r) = frame.renderer_mut() && let Err(e) = r.update_sky(gpu, &p.sky, &mut l) { eprintln!("sky unchanged on the GPU: {e}"); }
            }
        }
        #[cfg(target_arch = "wasm32")]
        for line in render::slow_texture_lines() { app::web::log(&line); }
        let gpu = frame.gpu;
        if (rebuild || daylight_changed) && let Some(cycle) = self.daylight.as_ref()
            && let Some(r) = frame.renderer_mut() {
            r.update_daylight(gpu, cycle);
        }
        let render_time = c.render_time(frame.alpha);
        if let Some(wakes) = c.world.water_for_draw(render_time) {
            frame.renderer_mut().ok_or("no renderer")?.set_water_wakes(gpu, wakes, render_time);
        }
        let r = frame.renderer().ok_or("no renderer")?;
        r.set_sun_area(c.light.shadow_area)?;
        // Authored detail levels follow this frame's cameras.
        let level_views: Vec<crate::world::LevelView> = c.roster.iter()
            .filter_map(|p| p.view.filter(|&v| v < shown).map(|v| (v, p.cam_prev.towards(&p.cam, frame.alpha))))
            .filter_map(|(v, k)| c.views.get(v).map(|r| crate::world::LevelView { pos: k.pos, pixels: r[3] / (2.0 * (k.fov.to_radians() * 0.5).tan()) }))
            .collect();
        c.world.choose_levels(&level_views);
        c.world.flush_at(frame.gpu, r, frame.alpha)?;
        if c.world.faces.layer.is_some() {
            let c = &mut *c;
            let want = c.world.faces.slots.clone().map(|s| match s {
                crate::world::faces::Slot::Empty => None,
                crate::world::faces::Slot::Player(id) => c.roster.iter_mut().find(|p| p.id == id).and_then(crate::api::Player::picture),
                crate::world::faces::Slot::House(face, _) => Some(face),
            });
            c.world.faces.flush(frame.gpu, r, want, rebuild)?;
        }
        if c.world.scene.meadow.is_some() {
            let contacts = c.world.vehicle_footprints(&level_views, frame.alpha);
            r.set_meadow_pressure(gpu, render_time, &contacts)?;
        }
        let sway = !c.world.scene.tree_wind_meshes.is_empty() && !r.low_tier();
        if sway || c.world.scene.meadow.is_some() {
            // Share the meadow gust and interpolated clock across all seats.
            let wind = render::wind::WindState {
                time_seconds: render_time, strength: 0.35, tree_shear: 0.045, ..Default::default()
            };
            if sway { r.set_wind(gpu, &wind)?; } else { r.set_meadow_wind(&wind)?; }
        }
        if rebuild {
            c.world.set_explosion_profile(r, frame.gpu);
        }
        if c.world.explosions_prepared.is_some_and(|prepared| rebuild || !prepared) {
            if loading && let Some(p) = self.party.as_mut() { p.loading(96, "preparing explosions"); }
            let t = web_time::Instant::now();
            r.prepare_explosions(frame.gpu)?;
            c.world.explosions_prepared = Some(true);
            steps.push(format!("explosions {} ms", t.elapsed().as_millis()));
        }
        if c.world.lens_prepared.is_some_and(|prepared| rebuild || !prepared) {
            r.prepare_depth_of_field(frame.gpu);
            c.world.lens_prepared = Some(true);
        }
        let blast_time = render_time as f32;
        let blast_lights = if let Some(explosions) = &mut c.world.explosions {
            if rebuild { explosions.renderer_replaced(); }
            explosions.flush(frame.gpu, r, blast_time)?;
            explosions.lights(blast_time)
        } else {
            Vec::new()
        };
        if let Some(sparks) = &mut c.world.sparks { sparks.flush(frame.gpu, r, blast_time)?; }
        post(r, &c.post, &c.lamps, c.render_spots(frame.alpha), blast_lights)?;
        if c.rooms.enabled {
            let c = &mut *c;
            c.rooms.update(&c.world, frame.gpu, r, light.sun_dir, rebuild)?;
        }
        {
            let c = &mut *c;
            c.humans.draw_for_views(frame.gpu, r, &mut c.world.scene, frame.alpha, &level_views)?;
        }
        let mut seen: Vec<(usize, Cam, crate::api::Lens)> = c.roster.iter().filter_map(|p| p.view.map(|v| (v, p.cam_prev.towards(&p.cam, frame.alpha), p.lens))).collect();
        // Players sharing a view: the first one's camera.
        seen.sort_by_key(|(v, _, _)| *v);
        seen.dedup_by_key(|(v, _, _)| *v);
        if seen.is_empty() { seen.push((0, Cam::default(), Default::default())); }
        seen.truncate(shown);
        // One lens per view, in view order. Nothing is allocated until a
        // script opens an aperture; closing every lens skips the passes.
        let lenses: Vec<_> = seen.iter().map(|(_, _, l)| l.settings()).collect();
        let open = lenses.iter().any(|l| l.active());
        if lens_due(&self.lens_open, open) {
            r.set_depth_of_field(frame.gpu, &lenses);
        }
        let cameras = seen.into_iter().map(|(_, k, _)| k).map(|k| Camera { pos: k.pos, target: k.target, fov_y: k.fov.to_radians(), near: k.near }).collect();
        drop(c);
        if let Some(line) = surface_line { self.say(line); }
        if let Some(line) = late { self.say(line); }
        if (loading || cfg!(target_arch = "wasm32")) && !steps.is_empty() { self.say(format!("{} loading: {}", app::manners::stamp(), steps.join(", "))); }
        #[cfg(target_arch = "wasm32")]
        if full {
            let made = app::web::made_since();
            if !made.is_empty() { self.say(format!("the move to the full renderer compiled: {}", made.join(", "))); }
        }
        let hud = self.hud(frame.size);
        if std::mem::take(&mut self.ready_due) && let Some(p) = self.party.as_mut() { p.ready(); }
        Ok(Draw { cameras, light, hud })
    }

    fn title(&self) -> Option<String> {
        let e = self.errors();
        Some(if e.is_empty() { format!("tick {}", self.core().tick) } else { format!("{} error(s): {}", e.len(), e[0]) })
    }

    fn state(&self) -> Option<String> { Some(self.state_json().to_string()) }

    fn command(&mut self, cmd: &str) -> Result<String, String> { self.command_line(cmd) }

    /// A script's `knob NAME VALUE` changes only the running game (like
    /// `trial`): a scripted or headless run never edits main.luau.
    fn script_command(&mut self, cmd: &str) -> Result<String, String> {
        match cmd.trim_start().strip_prefix("knob ") {
            Some(rest) => self.command_line(&format!("trial {rest}")),
            None => self.command_line(cmd),
        }
    }

    fn wants_capture(&self) -> bool { self.live.as_ref().is_some_and(|l| l.wants_capture()) }

    fn captured(&mut self, size: [u32; 2], rgba: Vec<u8>) { if let Some(l) = &mut self.live { l.captured(size, rgba); } }

    fn wants_costs(&self) -> Option<u32> { self.live.as_ref().and_then(|l| l.wants_costs()) }
    fn costs_progress(&mut self, status: String) { if let Some(l) = &mut self.live { l.costs_progress(status); } }
    fn costs(&mut self, report: Result<app::costs::Report, String>) { if let Some(l) = &mut self.live { l.costs(report.map(|r| r.table())); } }
}

impl live::LiveGame for LuaGame {
    fn state(&mut self) -> Result<Json, String> { Ok(self.state_json()) }

    fn call(&mut self, tool: &str, args: &Json) -> live::Reply {
        let text = match tool {
            "reload" => { let l = self.reload(); if l.is_empty() { "nothing changed on disk".to_string() } else { l.join("\n") } }
            "restart" => { self.restart(); format!("restarted at seed {}", self.seed) }
            "command" => self.command_line(args["line"].as_str().ok_or("command needs `line`")?)?,
            "knobs" => self.knobs()?,
            "set_knob" => {
                let value = match &args["value"] { Json::String(v) => v.clone(), Json::Null => return Err("set_knob needs `value`".into()), v => v.to_string() };
                self.set_knob(args["name"].as_str().ok_or("set_knob needs `name`")?, &value, args["persist"].as_bool().unwrap_or(true))?
            }
            "keep" => self.keep()?,
            "revert" => self.revert()?,
            other => return Err(format!("no tool {other}")),
        };
        let errors = self.errors();
        Ok(vec![live::Content::Text(if errors.is_empty() { text } else { format!("{text}\nerrors:\n{}", errors.join("\n")) })])
    }

    fn luau(&mut self, code: &str) -> Result<String, String> { LuaGame::luau(self, code) }

    fn file_written(&mut self, _root: &str, path: &str) -> Option<String> {
        self.host.forget(path);
        let lines = self.reload();
        let mine: Vec<&String> = lines.iter().filter(|l| l.starts_with(path) || l.contains(path)).collect();
        Some(if mine.is_empty() { format!("{path}: written (no module or patch changed: {})", if lines.is_empty() { "nothing reloaded".into() } else { lines.join("; ") }) } else { mine.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n") })
    }

    fn sound(&mut self) -> Option<&mut dyn live::SoundHook> { Some(self) }
}

impl live::SoundHook for LuaGame {
    fn sounds(&mut self) -> Vec<live::SoundInfo> {
        self.reload();
        self.core().sounds.bank.patches.values().map(|p| live::SoundInfo { name: p.name.clone(), params: p.params.clone(),
            about: format!("{}{}", if p.max_length > 0.0 { format!("up to {:.2} s", p.max_length) } else { "no fixed length".into() }, if p.looping { ", loops" } else { "" }) }).collect()
    }

    fn play(&mut self, name: &str, params: &[(String, f32)], at: Option<[f32; 3]>) -> Result<String, String> {
        let mut c = self.core();
        let tick = c.tick;
        let id = c.sounds.play(name, params, at, 0.0, 1.0, tick)?;
        Ok(format!("playing {name} (handle {id}){}{}", at.map_or(" at the listener".into(), |p| format!(" at {p:?}")), if c.sounds.has_output() { "" } else { "; this run has no audio output, render_sound measures it" }))
    }

    fn set_param(&mut self, sound: &str, param: &str, value: f32) -> Result<String, String> {
        let old = self.core().sounds.bank.set_default(sound, param, value)?;
        Ok(format!("{sound}.{param}: {old} -> {value} for every later play (values a script passes still win; saving the file resets it)"))
    }

    fn render(&mut self, name: &str, params: &[(String, f32)], seconds: Option<f32>) -> Result<live::Work, String> {
        let patch = self.core().sounds.bank.find(name)?;
        check_params(&patch, params)?;
        let opts = audio::cli::Opts { set: params.to_vec(), seconds, ..Default::default() };
        Ok(Box::new(move || audio::cli::report(&patch, &opts).map(|t| vec![live::Content::Text(t)])))
    }
}

/// Whether a screen of this size shows anything. A minimised window is 0x0,
/// which the shell floors to 1x1 for the GPU.
pub(crate) fn has_picture(size: [u32; 2]) -> bool { size[0] > 1 && size[1] > 1 }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neon_trails_survives_a_break_rejoin_and_restart() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/neon-trails");
        let seats: Vec<_> = (0..3).map(|seat| SeatInfo {
            seat, name: format!("P{seat}"), color: None, bot: false, couch: Some(seat as i64),
            skin: String::new(), avatar: String::new(), profile: format!("p{seat}"),
        }).collect();
        let opts = Overrides { seats: Some(seats.clone()), bots: Some(0), ..Default::default() };
        let mut game = LuaGame::load(&path, &opts, None).unwrap();
        let check = |game: &mut LuaGame, count: usize| {
            game.tick(&[Controls::default(); 3][..count]);
            let s = game.state_json();
            assert_eq!(s["errors"], json!([]), "{s}");
            assert_eq!(s["cameras"][0]["fov"].as_f64(), Some(50.0));
        };
        check(&mut game, 3);
        // Take a break removes the seat before calling player_left.
        game.reseat(&seats[1..]);
        check(&mut game, 2);
        assert_eq!(game.state_json()["state"]["riders"][0]["alive"], false);
        game.reseat(&seats);
        check(&mut game, 3);
        // The returning player has a fresh id. Nobody owns camera 1.
        game.restart();
        check(&mut game, 3);
        let state = game.state_json();
        let riders = state["state"]["riders"].as_array().unwrap();
        assert_eq!(riders.len(), 3);
        assert_eq!(riders[0]["id"], 4);
    }

    /// The last lens to close once left its blur pass running for good
    /// (25 December 2026: 1.2 ms a frame at 4K after every battle film).
    #[test]
    fn a_closing_lens_reaches_the_renderer_once() {
        let was = std::cell::Cell::new(false);
        let due: Vec<bool> = [false, true, true, false, false, true, false].iter().map(|&open| lens_due(&was, open)).collect();
        assert_eq!(due, [false, true, true, true, false, true, true]);
    }

    #[test]
    fn labels_follow_the_camera_the_frame_is_drawn_with() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/platformer");
        let mut game = LuaGame::load(&path, &Overrides::default(), None).unwrap();
        game.tick(&[Controls::default()]);
        let at = |game: &mut LuaGame| game.luau("local x = hud.project(vector.create(1, 1, 0)) return x").unwrap().parse::<f32>().unwrap();
        {
            let mut c = game.core();
            c.screen = [1280, 720];
            c.roster[0].cam_prev = Cam { pos: Vec3::new(0.0, 6.0, 12.0), ..Cam::default() };
            let prev = c.roster[0].cam_prev;
            let step = Vec3::new(2.0, 0.0, 0.0);
            c.roster[0].cam = Cam { pos: prev.pos + step, target: prev.target + step, ..prev };
        }
        let newest = at(&mut game);
        game.core().phase = Phase::Draw;
        let mut x = [0.0; 3];
        for (i, alpha) in [0.0, 0.5, 1.0].into_iter().enumerate() {
            game.core().draw_alpha = alpha;
            x[i] = at(&mut game);
        }
        assert_eq!(x[2], newest);
        assert!((x[0] - x[2]).abs() > 1.0 && (x[1] - x[0]) * (x[2] - x[1]) > 0.0, "{x:?}");
    }

    #[test]
    fn water_contacts_follow_the_render_clock_and_clear_once() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/platformer");
        let mut game = LuaGame::load(&path, &Overrides::default(), None).unwrap();
        game.luau(r#"
            local p = vector.create(4, -3.5, 6)
            assert(not pcall(fx.water, -1, p, 1))
            assert(not pcall(fx.water, 1.5, p, 1))
            assert(not pcall(fx.water, 1, p, 0/0))
            assert(not pcall(fx.water, 1, vector.create(0/0, 0, 0), 1))
            fx.water(2, p, 0)
            fx.water(1, p, 0.6)
        "#).unwrap();
        game.tick(&[Controls::default()]);
        game.luau("fx.water(1, vector.create(4.4, -3.5, 6), 0.8)").unwrap();
        let mid = game.core().render_time(0.5);
        assert!(mid > 0.0);
        assert_eq!(game.lighting(0.5).time, mid as f32);
        {
            let mut c = game.core();
            assert_eq!(c.world.water_for_draw(mid).unwrap().len(), 1);
            assert!(c.world.water_for_draw(mid + 1.0).unwrap().is_empty());
            assert!(c.world.water_for_draw(mid + 1.0).is_none());
            c.phase = Phase::Draw;
        }
        assert_eq!(game.lighting(0.5).time, mid as f32);
        let hit = "fx.water(1, vector.create(4, -3.5, 6), 1)";
        assert!(game.luau(hit).unwrap_err().contains("draw"));
        game.core().phase = Phase::Sim;
        game.luau(hit).unwrap();
        let now = game.core().render_time(1.0);
        assert_eq!(game.core().world.water_for_draw(now).unwrap().len(), 1);
        game.luau("world.clear()").unwrap();
        assert!(!game.core().world.water_active);
        assert!(game.core().world.water_for_draw(now).unwrap().is_empty());
        assert!(game.core().world.water_for_draw(now).is_none());
    }
}
