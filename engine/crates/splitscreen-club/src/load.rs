//! Loading progress that is measured, not guessed (Joep, 10 December 2026:
//! "Preparing game" crept to ~93% and then sat there for half a minute in
//! Warp Theft Auto and Space Racer, while the renderer compiled its
//! pipelines as one silent step).
//!
//! Every load of a game is a run of named steps: the shell's ("opening the
//! window", "starting the graphics card", ...), the game's ("dressing the
//! people", "building the scene", ...) and the renderer's own sections
//! (`scene/shade_pipeline`, `scene/albedo_array`, ...), which
//! `render::startup_profile` reports as they end. The clock times each step
//! and keeps the last durations per game on this machine, apart for a cold
//! load (the first after a new build: no pipeline cache yet, 20-30x slower
//! than warm on the Mancave), a warm one and a later one in the same process
//! (`again`). The next load's bar is weighted by those durations, so 50%
//! means half the expected time, and a thread moves the bar through a long
//! step while the main thread is blocked in it.
//!
//! A host that loads games in its own process (the browser page, the
//! Android app) uses the same clock without a party: [`begin`] when Play is
//! pressed, [`local_step`] for each step it shows, [`live`] for the bar now,
//! [`finish`] when the game is on screen. It keeps its history in the
//! host's own storage ([`set_store`]: localStorage, the app's files).
//!
//! The desktop's lobby uses it too, before the host shows it: its steps go
//! out as `lobby_progress` ([`lobby_step`]) and move the launcher's bar.
//!
//! What is measured also goes to a report sink ([`set_report`]): the app
//! shell sends it to GlitchTip as a transaction with one span per step, so load
//! times per game, step, device and cold/warm can be compared.
use serde_json::{json, Value};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
#[cfg(any(test, not(target_arch = "wasm32")))]
use std::time::Duration;
use web_time::Instant;

/// Prefix of the renderer's own sections.
pub const SCENE: &str = "scene/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Cold, Warm, Again }
impl Kind {
    pub fn name(self) -> &'static str { match self { Kind::Cold => "cold", Kind::Warm => "warm", Kind::Again => "again" } }
}

/// One finished load, for [`set_report`].
#[derive(Clone, Debug)]
pub struct Report {
    pub game: String,
    pub kind: Kind,
    /// Wall-clock time the load started, seconds since the Unix epoch.
    pub started_unix: f64,
    pub total_ms: f64,
    /// Every step in order with its start (ms after the load began) and length.
    pub steps: Vec<(String, f64, f64)>,
    /// The bar's shown percent when each step ended: how accurate it was.
    pub shown: Vec<u32>,
    /// What this machine expected the load to take (0 when it had no history).
    pub expected_ms: f64,
}
impl Report {
    pub fn to_json(&self) -> Value {
        json!({"game": self.game, "kind": self.kind.name(), "total_ms": self.total_ms.round(), "expected_ms": self.expected_ms.round(),
            "steps": self.steps.iter().zip(&self.shown).map(|((n, at, ms), p)| json!({"name": n, "at_ms": at.round(), "ms": ms.round(), "shown": p})).collect::<Vec<_>>()})
    }
    /// The `n` longest steps, for one log line.
    pub fn slowest(&self, n: usize) -> String {
        let mut s: Vec<_> = self.steps.iter().collect();
        s.sort_by(|a, b| b.2.total_cmp(&a.2));
        s.iter().take(n).map(|(name, _, ms)| format!("{name} {ms:.0}")).collect::<Vec<_>>().join(", ")
    }
}

struct Clock {
    game: String,
    kind: Kind,
    began: Instant,
    began_unix: f64,
    /// Finished steps: key (name, `#2` for a second step of the same name), ms.
    done: Vec<(String, f64, f64)>,
    shown_at_done: Vec<u32>,
    /// The step running now, its key and its start (ms after `began`).
    current: Option<(String, f64)>,
    /// Since the last step or section ended.
    boundary: f64,
    /// The expected steps in order with their ms.
    expected: Vec<(String, f64)>,
    learned: bool,
    finished: bool,
    sent: (u32, String),
    session: Option<String>,
}

struct Global {
    clock: Option<Clock>,
    out: Option<Sender<Value>>,
    /// This process is the host's lobby: progress is the lobby's own, not a
    /// game session's.
    lobby: bool,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    ticker: bool,
}

fn global() -> &'static Mutex<Global> {
    static G: OnceLock<Mutex<Global>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(Global { clock: None, out: None, lobby: false, ticker: false }))
}
type Sink = Box<dyn Fn(Report) + Send + Sync>;
fn sink() -> &'static Mutex<Option<Sink>> { static S: OnceLock<Mutex<Option<Sink>>> = OnceLock::new(); S.get_or_init(|| Mutex::new(None)) }

type Read = fn(&str) -> Option<String>;
type Write = fn(&str, &str);
static STORE: OnceLock<(Read, Write)> = OnceLock::new();
static BUILD: OnceLock<String> = OnceLock::new();
/// Keep history in the host's storage instead of files (the browser's
/// localStorage, the Android app's data). Once per process.
pub fn set_store(read: Read, write: Write) { let _ = STORE.set((read, write)); }
/// What identifies this build when the executable does not (the page's
/// `data-version`): a new one is a cold load. Once per process.
pub fn set_build(stamp: &str) { let _ = BUILD.set(stamp.to_string()); }

static LEARNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Loads in this process are real ones: keep their times for the next.
/// The app shell says so. Without it nothing is stored: a game's own tests
/// play a whole session with no window or renderer, and on the ManCave those
/// 59 ms replaced Growing Guns' measured load (22 December 2026).
pub fn learn_loads() { LEARNING.store(true, std::sync::atomic::Ordering::Relaxed); }

/// Measured progress is on unless WARP_LOAD_CLOCK=off.
pub fn enabled() -> bool { std::env::var("WARP_LOAD_CLOCK").map_or(true, |v| v != "off" && v != "0") }

/// Where each finished load goes (the app shell: a log line, GlitchTip).
pub fn set_report(f: impl Fn(Report) + Send + Sync + 'static) { *sink().lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f)); }

/// A step starts (or goes on, when it is the step running now). `session`:
/// the host's session to report against, if known; `out` the client's
/// queue to the host (the ticker sends there too). Returns the percent.
pub fn step(game: &str, name: &str, session: Option<&str>, out: &Sender<Value>) -> u32 {
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    g.out = Some(out.clone());
    let now = Instant::now();
    let restart = g.clock.as_ref().is_none_or(|c| c.finished);
    if restart {
        let again = g.clock.is_some();
        g.clock = Some(Clock::new(game, again, now));
    }
    let c = g.clock.as_mut().unwrap();
    if let Some(s) = session { c.session = Some(s.to_string()); }
    if c.current.as_ref().is_none_or(|(k, _)| base(k) != name) {
        let at = c.ms(now);
        c.end_current(at);
        let key = c.key(name);
        c.current = Some((key, at));
        c.boundary = at;
    }
    let p = c.report_due(now).map(|(p, l)| { send(&g, &p, &l); p });
    let percent = p.unwrap_or(g.clock.as_ref().unwrap().sent.0);
    start_ticker(&mut g);
    percent
}

/// A step of the lobby's own start, before its first frame: goes to the
/// host as `lobby_progress` when `out` is given (the host understands it).
pub fn lobby_step(lobby: &str, name: &str, out: Option<&Sender<Value>>) {
    // `step` also starts the ticker, which reads `lobby` under the lock.
    global().lock().unwrap_or_else(|e| e.into_inner()).lobby = out.is_some();
    match out {
        Some(out) => { step(lobby, name, None, out); }
        None => { step(lobby, name, None, &std::sync::mpsc::channel().0); }
    }
}

/// A renderer section ended (render::startup_profile's marks).
pub fn section(name: &str) {
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    let Some(c) = g.clock.as_mut().filter(|c| !c.finished) else { return };
    let now = Instant::now();
    let at = c.ms(now);
    let key = c.key(&format!("{SCENE}{name}"));
    let shown = c.sent.0;
    c.done.push((key, c.boundary, at - c.boundary));
    c.shown_at_done.push(shown);
    c.boundary = at;
    if let Some((p, l)) = c.report_due(now) { send(&g, &p, &l); }
}

/// The game is ready: the load ends, is learned and reported.
pub fn finish() -> Option<Report> {
    let report = {
        let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
        let c = g.clock.as_mut().filter(|c| !c.finished)?;
        let at = c.ms(Instant::now());
        c.end_current(at);
        c.finished = true;
        c.session = None;
        let expected_ms = if c.learned { c.expected.iter().map(|e| e.1).sum() } else { 0.0 };
        Report { game: c.game.clone(), kind: c.kind, started_unix: c.began_unix, total_ms: at, steps: c.done.clone(), shown: c.shown_at_done.clone(), expected_ms }
    };
    if LEARNING.load(std::sync::atomic::Ordering::Relaxed) { History::learn(&report); }
    eprintln!("load: {} {} in {:.0} ms (expected {:.0}); slowest {}", report.game, report.kind.name(), report.total_ms, report.expected_ms, report.slowest(5));
    if let Some(f) = sink().lock().unwrap_or_else(|e| e.into_inner()).as_ref() { f(report.clone()); }
    Some(report)
}

/// A host in this process starts loading `game` (Play): a new clock, an
/// unfinished one before it dropped.
pub fn begin(game: &str) {
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    g.clock = Some(Clock::new(game, false, Instant::now()));
}

/// A step the host shows while a [`begin`] load runs. Numbers in `text`
/// ("3 of 43 shaders", "12 s") do not make a new step. Returns where the
/// bar should be, 0..1, once this machine has loaded the game before;
/// None: keep the host's own guess.
pub fn local_step(text: &str) -> Option<f32> {
    let name = normalize(text);
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    let c = g.clock.as_mut().filter(|c| !c.finished && c.session.is_none())?;
    let now = Instant::now();
    if c.current.as_ref().is_none_or(|(k, _)| base(k) != name) {
        let at = c.ms(now);
        c.end_current(at);
        let key = c.key(&name);
        c.current = Some((key, at));
        c.boundary = at;
    }
    let (p, _) = c.report_due(now).unwrap_or_else(|| c.sent.clone());
    c.learned.then_some(p as f32 / 100.0)
}

/// The bar now while a [`begin`] load runs and this machine knows the game:
/// 0..1 and what it is doing (a renderer section's words when in one).
pub fn live() -> Option<(f32, Option<&'static str>)> {
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    let c = g.clock.as_mut().filter(|c| !c.finished && c.session.is_none() && c.learned)?;
    let section = c.running().and_then(|r| label(&r.0));
    let (p, _) = c.report_due(Instant::now()).unwrap_or_else(|| c.sent.clone());
    Some((p as f32 / 100.0, section))
}

/// A [`begin`] load that will not finish (the game did not load): dropped,
/// not learned.
pub fn cancel() {
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    if g.clock.as_ref().is_some_and(|c| !c.finished && c.session.is_none()) { g.clock = None; }
}

/// "Loading Spellstorm (3/12)" and "(4/12)" are one step.
fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut digits = false;
    for ch in text.chars() {
        if ch.is_ascii_digit() || (digits && ch == '.') { if !digits { out.push('#'); } digits = true; } else { digits = false; out.push(ch); }
    }
    out
}

fn send(g: &Global, percent: &u32, label: &str) {
    let session = g.clock.as_ref().and_then(|c| c.session.as_deref());
    if let (Some(out), Some(m)) = (&g.out, message(g.lobby, session, *percent, label)) { let _ = out.send(m); }
}

/// What the host reads. The step is `label`: it was `text` until 22 December
/// 2026, which the desktop host ignored, so its room only said "Preparing game".
fn message(lobby: bool, session: Option<&str>, percent: u32, label: &str) -> Option<Value> {
    if lobby { return Some(json!({"type":"lobby_progress", "percent":percent, "label":label})); }
    Some(json!({"type":"progress", "session":session?, "percent":percent, "label":label}))
}

#[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
fn start_ticker(g: &mut Global) {
    #[cfg(not(target_arch = "wasm32"))]
    if !g.ticker {
        g.ticker = true;
        let _ = std::thread::Builder::new().name("load-clock".into()).spawn(|| loop {
            std::thread::sleep(Duration::from_millis(200));
            let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
            let due = g.clock.as_mut().filter(|c| !c.finished).and_then(|c| c.report_due(Instant::now()));
            if let Some((p, l)) = due { send(&g, &p, &l); }
        });
    }
}

/// "shade_pipeline#2" -> "shade_pipeline".
fn base(key: &str) -> &str { key.split_once('#').map_or(key, |(b, _)| b) }

/// What a player reads for a renderer section.
pub fn label(key: &str) -> Option<&'static str> {
    let s = base(key).strip_prefix(SCENE)?;
    Some(if s.contains("pipeline") || s.contains("shader_module") || s.contains("module") { "compiling shaders" }
        else if s.contains("array") || s.contains("texture") { "preparing textures" }
        else if s.contains("terrain") || s.contains("heightfield") || s.contains("forest") || s.contains("grass") || s.contains("meadow") { "preparing the landscape" }
        else { "building the scene" })
}

impl Clock {
    fn new(game: &str, again: bool, now: Instant) -> Clock {
        let history = History::read(game);
        let stamp = build_stamp();
        let kind = if again { Kind::Again } else if history.as_ref().is_some_and(|h| h["build"].as_str() == Some(stamp.as_str())) { Kind::Warm } else { Kind::Cold };
        let steps = |k: &str| history.as_ref().and_then(|h| steps_of(&h[k])).filter(|s| STORE.get().is_some() || whole(s));
        let learned = steps(kind.name()).or_else(|| steps("warm")).or_else(|| steps("cold"));
        let began_unix = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        Clock { game: game.into(), kind, began: now, began_unix, done: vec![], shown_at_done: vec![], current: None, boundary: 0.0,
            learned: learned.is_some(), expected: learned.unwrap_or_else(defaults), finished: false, sent: (0, String::new()), session: None }
    }
    fn ms(&self, now: Instant) -> f64 { now.duration_since(self.began).as_secs_f64() * 1000.0 }
    /// `name`, or `name#n` for its n-th time in this load.
    fn key(&self, name: &str) -> String {
        let n = self.done.iter().map(|d| &d.0).chain(self.current.as_ref().map(|c| &c.0)).filter(|k| base(k) == name).count();
        if n == 0 { name.to_string() } else { format!("{name}#{}", n + 1) }
    }
    /// The current step ends at `at`: its time since the last section.
    fn end_current(&mut self, at: f64) {
        if let Some((key, _)) = self.current.take() {
            let shown = self.sent.0;
            self.done.push((key, self.boundary, at - self.boundary));
            self.shown_at_done.push(shown);
            self.boundary = at;
        }
    }
    fn expected_ms(&self, key: &str) -> Option<f64> { self.expected.iter().find(|e| e.0 == key).map(|e| e.1) }
    /// The step running now, by the expected order. A renderer section runs
    /// inside the step announced now and is learned right before it, since it
    /// ends first: the announced step's own sections come first, then the
    /// step itself. Expected steps before those did not come this time.
    /// (Until 22 December 2026 those sections counted as skipped, so a learned
    /// load stood still through the shader compile.)
    fn running(&self) -> Option<&(String, f64)> {
        let last = self.done.iter().rev().find_map(|d| self.expected.iter().position(|e| e.0 == d.0));
        let mut from = last.map_or(0, |i| i + 1).min(self.expected.len());
        let current = self.current.as_ref().map(|c| c.0.as_str());
        let announced = current.and_then(|k| self.expected.iter().position(|e| e.0 == k));
        if let Some(i) = announced.filter(|i| *i > from) {
            let own = self.expected[from..i].iter().rev().take_while(|e| e.0.starts_with(SCENE)).count();
            from = i - own;
        }
        let next = self.expected[from..].iter().find(|e| self.done.iter().all(|d| d.0 != e.0));
        if next.is_some_and(|n| n.0.starts_with(SCENE) || Some(n.0.as_str()) == current) { return next; }
        announced.map(|i| &self.expected[i]).or(next)
    }
    /// The bar now: 0..=99 and a label.
    fn progress(&self, now: Instant) -> (u32, String) {
        let total: f64 = self.expected.iter().map(|e| e.1).sum::<f64>().max(1.0);
        let done: f64 = self.done.iter().filter_map(|d| self.expected_ms(&d.0)).sum();
        let elapsed = self.ms(now) - self.boundary;
        let running = self.running();
        let budget = running.map_or(0.0, |r| r.1);
        // Linear to 90% of what the step is expected to take, then slower and
        // slower: the bar never passes a step it has not finished.
        let partial = if elapsed <= 0.9 * budget { elapsed } else { 0.9 * budget + 0.1 * budget * (1.0 - (-(elapsed - 0.9 * budget) / (0.5 * budget).max(1.0)).exp()) };
        let percent = ((done + partial) / total * 100.0).floor().clamp(0.0, 99.0) as u32;
        let main = self.current.as_ref().map_or("loading", |c| base(&c.0));
        let mut text = running.and_then(|r| label(&r.0)).filter(|_| main == "building the scene" || main.is_empty()).unwrap_or(main).to_string();
        // Longer than this machine has ever taken for it: say it is alive.
        let late = elapsed - budget;
        if elapsed >= 5000.0 && late >= 2000.0 { text = format!("{text} ({:.0} s)", elapsed / 1000.0); }
        (percent, text)
    }
    fn report_due(&mut self, now: Instant) -> Option<(u32, String)> {
        let (p, text) = self.progress(now);
        let p = p.max(self.sent.0);
        if (p, &text) == (self.sent.0, &self.sent.1) { return None; }
        self.sent = (p, text.clone());
        Some((p, text))
    }
}

fn steps_of(v: &Value) -> Option<Vec<(String, f64)>> {
    let a = v.as_array()?;
    let s: Vec<_> = a.iter().filter_map(|e| Some((e[0].as_str()?.to_string(), e[1].as_f64()?))).collect();
    (!s.is_empty()).then_some(s)
}

/// A stored load that started a graphics card or built a scene. One without
/// is a test's (see [`learn_loads`]), left by a build from before that check.
fn whole(steps: &[(String, f64)]) -> bool { steps.iter().any(|(k, _)| k.starts_with(SCENE) || k == "starting the graphics card") }

/// A first load on this machine: rough costs (ms) measured on the Mancave,
/// in the order they come.
fn defaults() -> Vec<(String, f64)> {
    let main = [("opening the window", 300.0), ("starting the graphics card", 1500.0), ("preparing the screen", 300.0), ("setting up the match", 300.0), ("dressing the people", 1500.0), ("building the scene", 200.0)];
    let mut e: Vec<(String, f64)> = main.iter().map(|(n, ms)| (n.to_string(), *ms)).collect();
    for s in ["geometry_material_buffers", "albedo_array", "normal_array", "generated_textures", "transparency_resources_pipelines", "grass_resources_pipelines",
        "meadow_resources_pipelines", "voxel_forest_resources_pipelines", "world_terrain_hierarchy", "cull_shader_module", "raster_shader_module", "shade_shader_module",
        "cull_finalize_scatter_pipelines", "raster_shadow_pipelines", "shade_pipeline", "tonemap_taa_pipelines", "exhaust_resources_pipelines", "wheel_particle_resources_pipelines", "pipeline_cache_persist"] {
        let ms = if s == "shade_pipeline" { 12000.0 } else if s.contains("pipelines") { 2500.0 } else if s.contains("array") { 1500.0 } else if s.contains("module") { 500.0 } else { 300.0 };
        e.push((format!("{SCENE}{s}"), ms));
    }
    e.push(("building the scene#2".into(), 300.0));
    e.push(("preparing explosions".into(), 800.0));
    e
}

/// What identifies this build: a new executable is a cold load (its shaders
/// are not in the pipeline cache yet).
fn build_stamp() -> String {
    if let Some(b) = BUILD.get() { return b.clone(); }
    #[cfg(target_os = "android")]
    if let Some(s) = module_stamp() { return s; }
    std::env::current_exe().ok().and_then(|p| std::fs::metadata(p).ok())
        .map(|m| format!("{}-{}", m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())))
        .unwrap_or_default()
}

/// Android runs inside app_process: the library this code is in says the build.
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
fn module_stamp() -> Option<String> {
    let here = build_stamp as fn() -> String as usize;
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    let path = maps.lines().find_map(|l| {
        let (range, rest) = l.split_once(' ')?;
        let (a, b) = range.split_once('-')?;
        let (a, b) = (usize::from_str_radix(a, 16).ok()?, usize::from_str_radix(b, 16).ok()?);
        (a <= here && here < b).then(|| rest.split_whitespace().nth(4).map(str::to_string)).flatten()
    })?;
    let m = std::fs::metadata(path).ok()?;
    Some(format!("{}-{}", m.len(), m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs()))
}

struct History;
impl History {
    fn dir() -> Option<std::path::PathBuf> {
        if cfg!(test) { return Some(std::env::temp_dir().join(format!("warp-load-times-test-{}", std::process::id()))); }
        if let Some(p) = std::env::var_os("WARP_LOAD_TIMES_DIR").filter(|p| !p.is_empty()) { return Some(p.into()); }
        if cfg!(target_os = "windows") { return std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("Warp/Cache/load-times-v1")); }
        std::env::var_os("XDG_CACHE_HOME").map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| std::path::PathBuf::from(p).join(".cache")))
            .map(|p| p.join("warp/load-times-v1"))
    }
    fn path(game: &str) -> Option<std::path::PathBuf> {
        let safe: String = game.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        Some(Self::dir()?.join(format!("{safe}.json")))
    }
    fn key(game: &str) -> String { format!("load-times-{}.json", game.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect::<String>()) }
    fn read(game: &str) -> Option<Value> {
        if let Some((read, _)) = STORE.get() { return serde_json::from_str(&read(&Self::key(game))?).ok(); }
        serde_json::from_slice(&std::fs::read(Self::path(game)?).ok()?).ok()
    }
    /// Keep this load's steps for the next one of its kind, blended with the
    /// last so one odd load does not throw the bar off.
    fn learn(r: &Report) {
        let mut h = Self::read(&r.game).unwrap_or_else(|| json!({}));
        let old = steps_of(&h[r.kind.name()]).unwrap_or_default();
        let blended: Vec<Value> = r.steps.iter().map(|(k, _, ms)| {
            let ms = old.iter().find(|o| &o.0 == k).map_or(*ms, |o| 0.6 * ms + 0.4 * o.1);
            json!([k, ms.round()])
        }).collect();
        h[r.kind.name()] = Value::Array(blended);
        if r.kind != Kind::Again { h["build"] = json!(build_stamp()); }
        if let Some((_, write)) = STORE.get() { return write(&Self::key(&r.game), &h.to_string()); }
        let Some(path) = Self::path(&r.game) else { return };
        if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, h.to_string()).is_ok() { let _ = std::fs::rename(&tmp, &path); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(expected: &[(&str, f64)]) -> Clock {
        let now = Instant::now();
        Clock { game: "t".into(), kind: Kind::Warm, began: now, began_unix: 0.0, done: vec![], shown_at_done: vec![], current: None, boundary: 0.0,
            expected: expected.iter().map(|(k, v)| (k.to_string(), *v)).collect(), learned: true, finished: false, sent: (0, String::new()), session: None }
    }
    fn at(c: &Clock, ms: f64) -> Instant { c.began + Duration::from_secs_f64(ms / 1000.0) }

    #[test]
    fn a_long_section_moves_the_bar_by_its_measured_share() {
        let mut c = clock(&[("opening the window", 1000.0), ("building the scene", 0.0), ("scene/albedo_array", 1000.0), ("scene/shade_pipeline", 8000.0)]);
        c.current = Some(("opening the window".into(), 0.0));
        assert_eq!(c.progress(at(&c, 500.0)).0, 5);
        c.end_current(1000.0);
        c.current = Some(("building the scene".into(), 1000.0));
        c.done.push(("scene/albedo_array".into(), 1000.0, 1000.0)); c.boundary = 2000.0;
        // Half way through the shader compile: 2 + 4 of 10 seconds.
        let (p, text) = c.progress(at(&c, 6000.0));
        assert_eq!(p, 60);
        assert_eq!(text, "compiling shaders");
        // Far past what it took before: stays under the step's end and says so.
        let (p, text) = c.progress(at(&c, 30000.0));
        assert!(p < 100 && p >= 98, "{p}");
        assert!(text.starts_with("compiling shaders ("), "{text}");
    }

    #[test]
    fn steps_that_do_not_come_are_skipped() {
        let mut c = clock(&[("dressing the people", 500.0), ("scene/shade_pipeline", 8000.0), ("building the scene", 100.0), ("preparing explosions", 1000.0)]);
        c.current = Some(("building the scene".into(), 0.0));
        assert_eq!(c.running().unwrap().0, "scene/shade_pipeline", "nobody to dress");
        c.end_current(100.0);
        c.current = Some(("preparing explosions".into(), 100.0));
        assert_eq!(c.running().unwrap().0, "preparing explosions", "renderer made ahead: no shaders compiled");
    }

    #[test]
    fn a_learned_load_moves_through_its_sections() {
        // As History::learn stores it: a section ends, so is listed, before
        // the step it ran in.
        let mut c = clock(&[("preparing the screen", 1000.0), ("scene/albedo_array", 1000.0), ("scene/shade_pipeline", 7000.0), ("building the scene", 1000.0)]);
        c.current = Some(("preparing the screen".into(), 0.0));
        c.end_current(1000.0);
        c.current = Some(("building the scene".into(), 1000.0));
        assert_eq!(c.progress(at(&c, 1500.0)), (15, "preparing textures".into()));
        c.done.push(("scene/albedo_array".into(), 1000.0, 1000.0)); c.boundary = 2000.0;
        assert_eq!(c.progress(at(&c, 5500.0)), (55, "compiling shaders".into()));
        c.done.push(("scene/shade_pipeline".into(), 2000.0, 7000.0)); c.boundary = 9000.0;
        assert_eq!(c.progress(at(&c, 9500.0)), (95, "building the scene".into()));
    }

    #[test]
    fn repeated_names_are_counted_apart() {
        let mut c = clock(&[]);
        c.current = Some(("building the scene".into(), 0.0));
        c.end_current(10.0);
        assert_eq!(c.key("building the scene"), "building the scene#2");
        assert_eq!(base("scene/x#3"), "scene/x");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_library_this_code_is_in_has_a_stamp() { assert!(module_stamp().is_some_and(|s| s.contains('-'))); }

    #[test]
    fn numbers_do_not_make_new_steps() {
        assert_eq!(normalize("Preparing graphics: 3 of 43 shaders"), normalize("Preparing graphics: 40 of 43 shaders"));
        assert_eq!(normalize("Preparing graphics, 12.5 s"), "Preparing graphics, # s");
    }

    #[test]
    fn labels_say_what_the_renderer_does() {
        assert_eq!(label("scene/shade_pipeline"), Some("compiling shaders"));
        assert_eq!(label("scene/albedo_array#2"), Some("preparing textures"));
        assert_eq!(label("dressing the people"), None);
    }

    #[test]
    fn the_host_gets_the_step_as_label() {
        assert_eq!(message(true, None, 40, "compiling shaders"), Some(json!({"type":"lobby_progress","percent":40,"label":"compiling shaders"})));
        assert_eq!(message(false, Some("s1"), 40, "x"), Some(json!({"type":"progress","session":"s1","percent":40,"label":"x"})));
        assert_eq!(message(false, None, 40, "x"), None, "no session yet: nothing to report against");
    }

    #[test]
    fn a_load_is_learned_and_weights_the_next() {
        let r = Report { game: "learn-test".into(), kind: Kind::Cold, started_unix: 0.0, total_ms: 10.0, steps: vec![("starting the graphics card".into(), 0.0, 4.0), ("b".into(), 4.0, 6.0)], shown: vec![0, 0], expected_ms: 0.0 };
        History::learn(&r);
        let c = Clock::new("learn-test", false, Instant::now());
        assert_eq!(c.kind, Kind::Warm, "same executable");
        assert!(c.learned);
        assert_eq!(c.expected, vec![("starting the graphics card".to_string(), 4.0), ("b".to_string(), 6.0)]);
    }

    #[test]
    fn a_tests_load_without_a_window_is_no_history() {
        let r = Report { game: "poisoned-test".into(), kind: Kind::Cold, started_unix: 0.0, total_ms: 59.0, steps: vec![("setting up the match".into(), 0.0, 59.0)], shown: vec![0], expected_ms: 0.0 };
        History::learn(&r);
        let c = Clock::new("poisoned-test", false, Instant::now());
        assert!(!c.learned);
        assert_eq!(c.expected, defaults());
    }
}
