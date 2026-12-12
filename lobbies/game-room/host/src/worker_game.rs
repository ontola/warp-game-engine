//! A game in a Web Worker with its own canvas (`game-worker.js`,
//! app::web_offscreen): it loads and draws its first frame while the page
//! keeps the room running, as the desktop host warms the next game in its
//! own process. The page starts it with [`game_in_worker`] and sends the
//! players' controls with [`worker_controls`].

use app::{Buttons, Controls, Game};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

/// Load game `folder` for `players` in this worker and draw it into
/// `canvas`. Posts `{type: "loaded", ms}` once the game is built, then
/// `first-frame` (app::web_offscreen::run). `version` is the page's build.
#[wasm_bindgen]
pub async fn game_in_worker(canvas: web_sys::OffscreenCanvas, folder: String, players: u32, version: String) -> Result<(), JsValue> {
    if web_sys::window().is_some() { return Err("game_in_worker runs in a worker".into()); }
    std::panic::set_hook(Box::new(|info| {
        let text = format!("worker game panicked: {info}");
        web_sys::console::error_1(&text.clone().into());
        app::web_offscreen::post(&json!({"type": "error", "error": text}));
    }));
    script::web::init();
    app::web::set_version(&version);
    let started = web_time::Instant::now();
    let players = players.max(1) as usize;
    super::mods::before_load(&folder);
    let loaded = match super::builtin::load(&folder, players).await {
        Some(l) => l,
        None => warp::web::load(&folder, Some(players)).await.map(|(c, g)| (c, Box::new(g) as Box<dyn Game>)),
    };
    let (cfg, game) = loaded.map_err(|e| JsValue::from_str(&format!("{folder}: {e}")))?;
    app::web_offscreen::post(&json!({"type": "loaded", "ms": started.elapsed().as_secs_f32() * 1000.0}));
    app::web_offscreen::run(canvas, cfg, game, started).await.map_err(|e| JsValue::from_str(&e))
}

/// Each local player's controls, from the page: a JSON array of
/// `{mv, look, aim, triggers, held, pressed, device, couch}`. Older hosts may
/// omit the seat metadata; games then receive unassigned devices and places.
#[wasm_bindgen]
pub fn worker_controls(json: &str) {
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(json) else { return };
    let pair = |v: &Value| [v[0].as_f64().unwrap_or(0.0) as f32, v[1].as_f64().unwrap_or(0.0) as f32];
    if list.iter().any(|seat| seat.get("device").is_some()) {
        app::set_seat_devices(list.iter().map(|seat| {
            seat["device"].as_str().and_then(|name| app::Device::parse(name).ok())
        }).collect());
    }
    if list.iter().any(|seat| seat.get("couch").is_some()) {
        app::set_seat_couch(list.iter().map(|seat| seat["couch"].as_i64()).collect());
    }
    let players = list.iter().map(|c| Controls {
        mv: pair(&c["mv"]), look: pair(&c["look"]), aim: pair(&c["aim"]), triggers: pair(&c["triggers"]),
        held: Buttons(c["held"].as_u64().unwrap_or(0) as u32), pressed: Buttons(c["pressed"].as_u64().unwrap_or(0) as u32),
    }).collect();
    app::web_offscreen::set_controls(players);
}

/// Party changes are infrequent, and are delivered in page order before
/// the worker processes its next input tick.
#[wasm_bindgen]
pub fn worker_party(message: &str) {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Change {
        Join(String, Option<[f32; 3]>),
        Leave(usize),
        Names(Vec<(String, Option<[f32; 3]>)>),
    }
    match serde_json::from_str(message) {
        Ok(Change::Join(name, color)) => app::web::player_joins(&name, color),
        Ok(Change::Leave(seat)) => app::web::player_leaves(seat),
        Ok(Change::Names(players)) => app::web::set_players(players),
        Err(e) => app::web::log(&format!("worker party: {e}")),
    }
}

/// The players' mods switched on at the table (mods.rs), from the page.
#[wasm_bindgen]
pub fn worker_mods(json: &str) { super::mods::apply(json); }

/// The page resized the worker's canvas.
#[wasm_bindgen]
pub fn worker_resize(width: u32, height: u32) { app::web_offscreen::resize([width, height]); }

// The page's side: the next game warmed in a worker (worker-host.js).

#[wasm_bindgen(module = "/web/worker-host.js")]
extern "C" {
    #[wasm_bindgen(js_name = spawnGame)]
    fn spawn_game(folder: &str, players: u32) -> u32;
    #[wasm_bindgen(js_name = gameState)]
    fn game_state(id: u32) -> String;
    #[wasm_bindgen(js_name = gameCapture)]
    fn game_capture(id: u32) -> i32;
    #[wasm_bindgen(js_name = takeExit)]
    fn take_exit(id: u32) -> String;
    #[wasm_bindgen(js_name = gamePlayers)]
    fn game_players(id: u32) -> u32;
    #[wasm_bindgen(js_name = gameTakesJoins)]
    fn game_takes_joins(id: u32) -> bool;
    #[wasm_bindgen(js_name = gameParty)]
    fn game_party(id: u32, message: &str);
    #[wasm_bindgen(js_name = gameControls)]
    fn game_controls(id: u32, json: &str);
    #[wasm_bindgen(js_name = disposeGame)]
    fn dispose_game(id: u32);
    #[wasm_bindgen(js_name = gameMods)]
    fn game_mods(json: &str);
}

/// The mods on at the table, to every game worker now and later (mods.rs).
pub(crate) fn send_mods(json: &str) { game_mods(json); }

struct Warm { folder: String, players: usize, id: u32 }

thread_local! {
    static WARM: std::cell::RefCell<Option<Warm>> = const { std::cell::RefCell::new(None) };
    /// The game whose files are here, to warm once the room is quiet.
    static WANTED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// Since when the room has been on screen with nothing paused.
    static QUIET: std::cell::Cell<Option<web_time::Instant>> = const { std::cell::Cell::new(None) };
}

/// The next game's files are here: warm it once the room is quiet ([`poll`]).
pub(crate) fn want(folder: &str) { WANTED.with(|w| *w.borrow_mut() = Some(folder.to_string())); }

/// `Some(players)` while the room is on screen with nothing paused or
/// loading (each room tick), or while a game plays that has been on screen
/// a few seconds (main.rs `while_playing`); None otherwise. Once the room's
/// own start is done ([`app::web::room_steady`]) and that has held for a
/// second, the wanted game warms: the next one as soon as the room is up,
/// the one after that as soon as the current game runs (Joep, 28 November
/// 2026).
pub(crate) fn poll(quiet: Option<usize>) {
    // Not before the room's own start is done (its shaders compiled).
    let Some(players) = quiet.filter(|_| app::web::room_steady()) else { return QUIET.set(None) };
    let since = *QUIET.get().get_or_insert_with(web_time::Instant::now);
    QUIET.set(Some(since));
    if since.elapsed().as_secs_f32() < 1.0 { return; }
    if let Some(folder) = WANTED.with(|w| w.borrow().clone()) { warm(&folder, players); }
}

/// Warming the next game in a worker (its own engine and GPU device): off
/// by default since 29 November 2026. Every browser now prepares the next
/// game on the page itself, files to renderer ([`prepare_on_page`]), one
/// way for all (Joep: no browser-specific preloading). The worker lost the
/// GPU process on Windows and froze the page 11 s warming Sideways.
/// `?warm=worker` still tries it (not on phones), `?warm=off` neither.
pub(crate) fn enabled() -> bool {
    app::web::query_param("warm").as_deref() == Some("worker") && !app::web::mobile()
}

/// `?warm=off`: nothing prepared ahead.
fn off() -> bool { app::web::query_param("warm").as_deref() == Some("off") }

/// A Luau game prepared on the page where workers don't warm games
/// (Firefox, Windows): its files, scripts and init, then, while the room is
/// on screen, its pipelines compiled and its renderer made
/// (warp::web::load_graphics), so Play only switches (Joep, 29 November
/// 2026: a prepared game took 12 s after Y on Windows).
struct Prepared { folder: String, players: usize, game: Option<warp::LuaGame>, cfg: Option<app::Config>, busy: bool }

thread_local! {
    static PAGE: std::cell::RefCell<Option<Prepared>> = const { std::cell::RefCell::new(None) };
}

/// Prepare Luau game `folder` for `players` on the page ([`Prepared`]),
/// unless it already is; any other prepared game goes. Built-in Rust games
/// set global render hooks as they load, so they aren't prepared beside
/// another game.
fn prepare_on_page(folder: &str, players: usize) {
    if super::builtin::is_builtin(folder) { return prepare_builtin(folder, players); }
    let state = PAGE.with(|p| {
        let mut p = p.borrow_mut();
        match p.as_mut() {
            Some(p) if p.folder == folder && p.players == players => {
                // Scripts done, graphics not yet: now, if the room is on screen.
                if p.busy || p.cfg.is_some() || p.game.is_none() || !app::web::graphics_ahead() { return 0; }
                p.busy = true;
                2
            }
            _ => { *p = Some(Prepared { folder: folder.to_string(), players, game: None, cfg: None, busy: true }); 1 }
        }
    });
    if state == 0 { return; }
    let folder = folder.to_string();
    app::web::spawn(async move {
        let started = web_time::Instant::now();
        if state == 1 {
            app::web::log(&format!("{folder}: preparing on the page for {players}"));
            // Nobody picked it yet: its progress is only logged. A loading card
            // over the room read as the game starting by itself (Mancave,
            // 29 November: "Loading Dead Miles" with nobody playing).
            app::web::mute_progress(true);
            let result = warp::web::load_scripts(&folder, Some(players)).await;
            app::web::mute_progress(false);
            let ok = PAGE.with(|p| {
                let mut p = p.borrow_mut();
                let Some(prep) = p.as_mut().filter(|p| p.folder == folder && p.players == players && p.game.is_none()) else { return false };
                match result {
                    Ok(game) => { prep.game = Some(game); app::web::log(&format!("{folder}: scripts prepared on the page in {:.0} ms", started.elapsed().as_secs_f32() * 1000.0)); true }
                    Err(e) => { app::web::log(&format!("{folder}: not prepared: {e}")); *p = None; false }
                }
            });
            if !ok { return; }
        }
        if app::web::graphics_ahead() { graphics_on_page(&folder, players).await; }
        else if state == 1 { app::web::log(&format!("{folder}: prepared on the page in {:.0} ms (load only)", started.elapsed().as_secs_f32() * 1000.0)); }
    });
}

/// The prepared game's graphics, once the room is on screen with its own
/// renderer settled (a game's renderer sets global render hooks: not
/// beside another game's, nor before the room's last one).
async fn graphics_on_page(folder: &str, players: usize) {
    let ready = || !app::web::in_game() && app::web::room_steady() && app::web::room_lighting_settled();
    if !ready() {
        PAGE.with(|p| if let Some(p) = p.borrow_mut().as_mut().filter(|p| p.folder == folder) { p.busy = false; });
        return;
    }
    let Some(game) = PAGE.with(|p| p.borrow_mut().as_mut().filter(|p| p.folder == folder && p.players == players).and_then(|p| p.game.take())) else { return };
    let started = web_time::Instant::now();
    app::web::mute_progress(true);
    let result = warp::web::load_graphics(folder, game).await;
    app::web::mute_progress(false);
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let Some(prep) = p.as_mut().filter(|p| p.folder == folder && p.players == players && p.game.is_none()) else { return };
        prep.busy = false;
        match result {
            Ok((cfg, game)) => {
                prep.game = Some(game);
                prep.cfg = Some(cfg);
                app::web::log(&format!("{folder}: prepared on the page in {:.0} ms (graphics too)", started.elapsed().as_secs_f32() * 1000.0));
            }
            Err(e) => { app::web::log(&format!("{folder}: graphics not prepared: {e}")); *p = None; }
        }
    });
}

/// A built-in Rust game prepared on the page, the same way for each: a
/// copy loaded and drawn once with stand-in pipelines while the room is on
/// screen (app::web::prewarm_game: the browser compiles them in parallel),
/// that copy dropped, then the game itself loaded, undrawn. Its first frame
/// after Play makes its renderer with the compiled pipelines (wgpu's
/// memo). Its render hooks wait aside until then; the room keeps its own.
struct Builtin { folder: String, players: usize, game: Option<(app::Config, Box<dyn app::Game>, render::GameHooks, Option<render::Renderer>)>, busy: bool }

thread_local! {
    /// The renderer made ahead for the built-in game just taken ([`take_builtin`]), for the switch ([`take_renderer`]).
    static AHEAD: std::cell::RefCell<Option<render::Renderer>> = const { std::cell::RefCell::new(None) };
}

/// The renderer made ahead for the game being switched to, if any.
pub(crate) fn take_renderer() -> Option<render::Renderer> { AHEAD.with(|a| a.borrow_mut().take()) }

thread_local! {
    static BUILTIN: std::cell::RefCell<Option<Builtin>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// A built-in game loading aside: its render hooks are in place meanwhile.
    static LOADING_ASIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Load built-in `folder` with its render hooks set aside, the ones in
/// place before put back. Only one at a time; a game the page starts
/// waits for it ([`take_builtin`]).
async fn load_aside(folder: &str, players: usize, seed: u64) -> Option<(super::builtin::Loaded, render::GameHooks)> {
    LOADING_ASIDE.set(true);
    let before = render::take_game_hooks();
    let loaded = super::builtin::load_seeded(folder, players, seed).await;
    let mine = render::take_game_hooks();
    render::put_game_hooks(before);
    LOADING_ASIDE.set(false);
    loaded.map(|l| (l, mine))
}

fn alive(folder: &str, players: usize) -> bool { BUILTIN.with(|b| b.borrow().as_ref().is_some_and(|b| b.folder == folder && b.players == players)) }

fn prepare_builtin(folder: &str, players: usize) {
    if !(app::web::prewarm() && !app::web::in_game() && app::web::room_steady() && app::web::room_lighting_settled()) { return; }
    let start = BUILTIN.with(|b| {
        let mut b = b.borrow_mut();
        if b.as_ref().is_some_and(|b| b.busy || (b.folder == folder && b.players == players)) { return false; }
        *b = Some(Builtin { folder: folder.to_string(), players, game: None, busy: true });
        true
    });
    if !start { return; }
    let folder = folder.to_string();
    app::web::spawn(async move {
        let started = web_time::Instant::now();
        app::web::log(&format!("{folder}: preparing on the page for {players}"));
        app::web::mute_progress(true);
        let seed = super::builtin::new_seed();
        // A game that takes a new renderer (Game::gpu_reset) keeps the one
        // loaded for the stand-in frame: its race is built once.
        let mut kept = None;
        let mut result: Result<(), String> = match load_aside(&folder, players, seed).await {
            // A game started meanwhile: not beside it (GPU memory: Firefox
            // ran out with Growing Guns, release run 46320487842).
            Some((Ok(_), _)) if !alive(&folder, players) || app::web::in_game() => Err("a game started".into()),
            // No graphics ahead (Firefox): the game loads, that is all.
            Some((Ok((cfg, copy)), hooks)) if !app::web::graphics_ahead() => { kept = Some((cfg, copy, hooks)); Ok(()) }
            Some((Ok((cfg, mut copy)), hooks)) => {
                // The copy's frame with its own hooks (synchronous: the room
                // does not draw meanwhile), then the room's back.
                let room = render::take_game_hooks();
                render::put_game_hooks(hooks.clone());
                let compiling = app::web::prewarm_game(&mut *copy, &folder);
                render::put_game_hooks(room);
                if super::builtin::keeps_stand_in_game(&folder) {
                    copy.gpu_reset();
                    kept = Some((cfg, copy, hooks));
                } else {
                    drop(copy);
                }
                compiling.await;
                Ok(())
            }
            Some((Err(e), _)) => Err(e),
            None => Err("not built in".into()),
        };
        // The copy drew a stand-in frame: the game itself loads fresh (or is
        // that copy, kept above).
        let mut game = None;
        if result.is_ok() && alive(&folder, players) && !app::web::in_game() {
            let loaded = match kept.take() { Some((cfg, g, hooks)) => Some((Ok((cfg, g)), hooks)), None => load_aside(&folder, players, seed).await };
            match loaded {
                // Its renderer made now too (scene uploaded, pipelines from
                // the memo), with its own hooks: Play then only switches.
                Some((Ok((cfg, mut g)), hooks)) if alive(&folder, players) && !app::web::in_game() && app::web::graphics_ahead() => {
                    let room = render::take_game_hooks();
                    render::put_game_hooks(hooks.clone());
                    let renderer = app::web::draw_ahead(&mut *g, &folder);
                    render::put_game_hooks(room);
                    game = Some((cfg, g, hooks, renderer));
                }
                Some((Ok((cfg, g)), hooks)) => game = Some((cfg, g, hooks, None)),
                Some((Err(e), _)) => result = Err(e),
                None => {}
            }
        }
        app::web::mute_progress(false);
        BUILTIN.with(|b| {
            let mut b = b.borrow_mut();
            let Some(prep) = b.as_mut().filter(|b| b.folder == folder && b.players == players) else { return };
            prep.busy = false;
            match (result, game) {
                (Ok(()), Some(g)) => { prep.game = Some(g); app::web::log(&format!("{folder}: prepared on the page in {:.0} ms ({})", started.elapsed().as_secs_f32() * 1000.0, if app::web::graphics_ahead() { "graphics too" } else { "load only" })); }
                (Err(e), _) => { app::web::log(&format!("{folder}: not prepared: {e}")); *b = None; }
                _ => *b = None,
            }
        });
    });
}

/// The built-in game prepared on the page for `folder` and `players`, its
/// render hooks in place; None: load it as usual. Waits for a built-in
/// game loading aside (render hooks are global), and for this game's own
/// preparing to finish (a minute at most).
pub(crate) async fn take_builtin(folder: &str, players: usize) -> Option<(app::Config, Box<dyn app::Game>)> {
    AHEAD.with(|a| *a.borrow_mut() = None);
    for _ in 0..1200 {
        // Another game preparing: it stops (one game's GPU memory at a time).
        BUILTIN.with(|b| { let mut b = b.borrow_mut(); if b.as_ref().is_some_and(|b| b.folder != folder || b.players != players) { *b = None; } });
        let wait = LOADING_ASIDE.get() || BUILTIN.with(|b| b.borrow().as_ref().is_some_and(|b| b.busy && b.folder == folder && b.players == players));
        if !wait { break; }
        app::web::sleep(50).await;
    }
    BUILTIN.with(|b| {
        let mut b = b.borrow_mut();
        let prep = b.take()?;
        if prep.folder != folder || prep.players != players || prep.busy { return None; }
        let (cfg, game, hooks, renderer) = prep.game?;
        render::put_game_hooks(hooks);
        AHEAD.with(|a| *a.borrow_mut() = renderer);
        app::web::log(&format!("{folder}: using the game prepared on the page{}", if AHEAD.with(|a| a.borrow().is_some()) { ", graphics too" } else { "" }));
        Some((cfg, game))
    })
}

/// A built-in game started before the room prepared it ([`prepare_builtin`]
/// had not run, or was stopped): its pipelines compiled in parallel first,
/// the same way (a copy drawn once with stand-in pipelines, then dropped),
/// while the room keeps drawing behind the loading card. Without this its
/// first frame made them with the synchronous calls and the browser
/// compiled them one by one: Sideways' first frame took 117-151 s in
/// Chromium on an RTX 5070 Ti, the GPU idle and the room frozen
/// (10 December 2026).
pub(crate) async fn load_builtin_warm(folder: &str, players: usize) -> Option<super::builtin::Loaded> {
    let seed = super::builtin::new_seed();
    if app::web::prewarm() && app::web::graphics_ahead() {
        match super::builtin::load_seeded(folder, players, seed).await {
            Some(Ok((cfg, mut copy))) => {
                let compiling = app::web::prewarm_game(&mut *copy, folder);
                if super::builtin::keeps_stand_in_game(folder) {
                    copy.gpu_reset();
                    compiling.await;
                    return Some(Ok((cfg, copy)));
                }
                drop(copy);
                compiling.await;
            }
            other => return other,
        }
    }
    super::builtin::load_seeded(folder, players, seed).await
}

/// The game prepared on the page, if it is `folder` for `players`, with
/// its config once its graphics are made too (start() then switches at
/// once; without it, it finishes with warp::web::load_graphics).
pub(crate) fn take_prepared(folder: &str, players: usize) -> Option<(warp::LuaGame, Option<app::Config>)> {
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let prep = p.take()?;
        if prep.folder == folder && prep.players == players && prep.game.is_some() && !prep.busy {
            app::web::log(&format!("{folder}: using the game prepared on the page{}", if prep.cfg.is_some() { ", graphics too" } else { "" }));
            Some((prep.game?, prep.cfg))
        } else {
            // Still loading for this game and players: keep waiting for it.
            if prep.folder == folder && prep.players == players { *p = Some(prep); }
            None
        }
    })
}

/// Whether `folder` is prepared on the page with its graphics (shaders
/// compiled, renderer made).
pub(crate) fn ready_ahead(folder: &str) -> bool {
    if super::builtin::is_builtin(folder) {
        return BUILTIN.with(|b| b.borrow().as_ref().filter(|b| b.folder == folder).is_some_and(|b| !b.busy && b.game.is_some()));
    }
    PAGE.with(|p| p.borrow().as_ref().filter(|p| p.folder == folder).is_some_and(|p| !p.busy && p.cfg.is_some()))
}

/// Build `folder` for `players` in a worker, unless it already is; any
/// other warmed game goes. Where workers don't warm games, the game is
/// prepared on the page instead ([`prepare_on_page`]).
pub(crate) fn warm(folder: &str, players: usize) {
    if off() { return; }
    if !enabled() { return prepare_on_page(folder, players); }
    WARM.with(|w| {
        let mut w = w.borrow_mut();
        if w.as_ref().is_some_and(|w| w.folder == folder && w.players == players) { return; }
        if let Some(old) = w.take() { dispose_game(old.id); }
        app::web::log(&format!("{folder}: warming in a worker for {players}"));
        *w = Some(Warm { folder: folder.to_string(), players, id: spawn_game(folder, players as u32) });
    });
}

/// The warmed game, if it is `folder` for `players` and drew its first
/// frame; any other warmed game goes.
pub(crate) fn take(folder: &str, players: usize, title: &str) -> Option<(app::Config, Box<dyn Game>)> {
    WANTED.with(|w| if w.borrow().as_deref() == Some(folder) { *w.borrow_mut() = None; });
    let warm = WARM.with(|w| w.borrow_mut().take())?;
    let state = game_state(warm.id);
    if warm.folder != folder || warm.players != players || state != "ready" {
        app::web::log(&format!("{}: warmed worker not used ({state}, for {} players)", warm.folder, warm.players));
        dispose_game(warm.id);
        return None;
    }
    let cfg = app::Config { title: title.to_string(), keyboard: true, pointer: false, ..Default::default() };
    Some((cfg, Box::new(WorkerGame { id: warm.id, back: false, quit: false })))
}

/// The game in a worker, as the room's shell sees it: it hands over the
/// players' controls and draws nothing (the worker's canvas is over it).
struct WorkerGame { id: u32, back: bool, quit: bool }

impl Game for WorkerGame {
    fn local_players(&self) -> usize { game_players(self.id) as usize }
    fn takes_joins(&self) -> bool { game_takes_joins(self.id) }
    fn join_player(&mut self, name: Option<&str>, color: Option<[f32; 3]>) -> app::session::JoinResult {
        if !self.takes_joins() { return app::session::JoinResult::Rejected; }
        game_party(self.id, &json!({"join": [name.unwrap_or_default(), color]}).to_string());
        app::session::JoinResult::Joined
    }
    fn player_leaves(&mut self, seat: usize) -> bool {
        // The worker's game answers in its own log; a leave never restarts it.
        game_party(self.id, &json!({"leave": seat}).to_string());
        true
    }
    fn players_named(&mut self, players: &[(String, Option<[f32; 3]>)]) {
        game_party(self.id, &json!({"names": players}).to_string());
    }
    fn tick(&mut self, controls: &[Controls]) {
        let list: Vec<Value> = controls.iter().enumerate().map(|(i,c)| json!({
            "mv": c.mv, "look": c.look, "aim": c.aim, "triggers": c.triggers, "held": c.held.0, "pressed": c.pressed.0,
            "device": app::seat_device(i).map(|d| d.to_string()), "couch": app::seat_couch(i),
        })).collect();
        game_controls(self.id, &Value::Array(list).to_string());
        match take_exit(self.id).as_str() {
            "back" => self.back = true,
            "quit" => self.quit = true,
            _ => {}
        }
        let state = game_state(self.id);
        if let Some(e) = state.strip_prefix("error: ") {
            app::web::log(&format!("worker game: {e}"));
            self.quit = true;
        }
    }
    /// The worker's game decides (a shooter locks the mouse for aiming);
    /// the page's shell locks it, and the mouse look reaches the worker
    /// as each player's `look`.
    fn mouse_capture(&self) -> Option<bool> {
        match game_capture(self.id) { 1 => Some(true), 0 => Some(false), _ => None }
    }
    fn draw(&mut self, frame: &mut app::Frame) -> Result<app::Draw, String> {
        Ok(app::Draw { cameras: Vec::new(), light: Default::default(), hud: render::hud::HudDrawList::new(frame.size) })
    }
    fn take_back(&mut self) -> bool { std::mem::take(&mut self.back) }
    fn quit(&self) -> bool { self.quit }
}

impl Drop for WorkerGame {
    fn drop(&mut self) { dispose_game(self.id); }
}
