//! The shell in a browser (wasm32 with WebGPU): a canvas instead of a
//! window, the browser's frame callbacks instead of a render loop, and an
//! adapter and device that arrive asynchronously. A smaller [`crate::run`]:
//! fixed ticks, keyboard, mouse and gamepads (Gamepad API), the game's
//! frame and HUD. No debug menu, screenshots, HDR or adaptive quality yet.

use crate::room_lighting::RoomLighting;
use crate::first_picture::{Hold, Trial};
use crate::room_readiness::RoomReadiness;
use crate::graphics::{Level, automatic::{self, Adapter, Plan, Profiles}};
use crate::{Draw, Frame, Game, Output, Screen, input::Devices};
use render::{Gpu, Renderer};
use std::{cell::RefCell, rc::Rc, sync::Arc};
use wasm_bindgen::JsCast;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};
use winit::window::{CursorGrabMode, Window, WindowId};

thread_local! {
    /// A game waiting to replace the running one ([`switch`]).
    static NEXT: RefCell<Option<(Parked, Option<Keep>)>> = const { RefCell::new(None) };
    /// What the page does when the game quits or someone presses Back ([`on_exit`]).
    static EXIT: RefCell<Option<Box<dyn FnMut(Exit) -> bool>>> = const { RefCell::new(None) };
    /// Players who joined since the last tick ([`player_joins`]).
    static JOINS: RefCell<Vec<(String, Option<[f32; 3]>)>> = const { RefCell::new(Vec::new()) };
    /// Seats (controls order) whose players left since the last tick ([`player_leaves`]).
    static LEAVES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// The host's players' names and colours, with a version ([`set_players`]).
    static NAMED: RefCell<(u64, Vec<(String, Option<[f32; 3]>)>)> = const { RefCell::new((0, Vec::new())) };
    /// The running game's [`crate::Game::takes_joins`], each frame.
    static TAKES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The page's seats for games without their own ([`on_devices`]).
    static SEATS: RefCell<Option<Box<dyn FnMut(&[(crate::Device, crate::Controls)]) -> Option<Vec<Vec<crate::Device>>>>>> = const { RefCell::new(None) };
    /// Lines the log box always shows above the rolling tail: the start-up
    /// lines (GPU, limits) and the first GPU error, which later errors would
    /// otherwise push out of the box.
    static PINNED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static TAIL: RefCell<std::collections::VecDeque<String>> = const { RefCell::new(std::collections::VecDeque::new()) };
    /// Whether the page shows later loading itself ([`quiet_progress`]),
    /// and whether that is in effect (from the first frame on).
    static QUIET: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
    /// The parallel pipeline compile before a game's first frame ([`prewarm`]).
    static WARM: RefCell<Warm> = const { RefCell::new(Warm::Idle) };
    /// The page's GPU, once made ([`gpu`]).
    static GPU: RefCell<Option<render::Gpu>> = const { RefCell::new(None) };
    /// The next game's pipelines were compiled while it loaded ([`prewarm_with`]).
    static PREPARED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Changes as soon as a switch is requested. Only that scene's first GPU
    /// completion may dismiss the loading card.
    static PRESENTATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The screen's refresh rate as the page's animation frames come
    /// ([`probe_refresh`]), and whether the shell has used it yet.
    static REFRESH: std::cell::Cell<(Option<f32>, bool)> = const { std::cell::Cell::new((None, false)) };
}

/// Time the page's animation frames for about two seconds: their cadence
/// is the screen's refresh rate (60 Hz, 120 Hz on a ProMotion Mac). A long
/// frame now and then (building the room) only lengthens some, so the
/// fastest quarter decides.
fn probe_refresh() {
    use wasm_bindgen::closure::Closure;
    let times: Rc<RefCell<Vec<f64>>> = Rc::default();
    let tick: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::default();
    let again = tick.clone();
    *tick.borrow_mut() = Some(Closure::new(move |at: f64| {
        let mut t = times.borrow_mut();
        t.push(at);
        if t.len() > 120 {
            let mut gaps: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).filter(|g| *g > 1.0).collect();
            gaps.sort_by(f64::total_cmp);
            // The fastest tenth, snapped to a screen's rate: frames never
            // come faster than the refresh, but a page busy loading makes
            // most of them slower (a 120 Hz XDR read as 60 and 99 Hz,
            // 8 December). A later probe only ever raises it.
            if let Some(&gap) = gaps.get(gaps.len() / 10) {
                let hz = snap_refresh((1000.0 / gap) as f32);
                if REFRESH.with(|r| r.get().0.is_none_or(|old| hz > old + 1.0)) {
                    REFRESH.with(|r| r.set((Some(hz), false)));
                    log(&format!("screen refresh about {hz:.0} Hz"));
                }
            }
            again.borrow_mut().take();
            return;
        }
        if let (Some(w), Some(f)) = (web_sys::window(), again.borrow().as_ref()) { let _ = w.request_animation_frame(f.as_ref().unchecked_ref()); }
    }));
    if let (Some(w), Some(f)) = (web_sys::window(), tick.borrow().as_ref()) { let _ = w.request_animation_frame(f.as_ref().unchecked_ref()); }
}

/// The common screen rate nearest `hz` (within 8 %), else `hz`.
fn snap_refresh(hz: f32) -> f32 {
    [50.0, 60.0, 75.0, 90.0, 100.0, 120.0, 144.0, 165.0, 240.0].into_iter()
        .min_by(|a: &f32, b: &f32| (a - hz).abs().total_cmp(&(b - hz).abs()))
        .filter(|r| (r - hz).abs() <= r * 0.08).unwrap_or(hz)
}

/// The frame rate adaptive quality chases for a game: its own target, but
/// never above the screen's refresh (a game asking 120 on a 60 Hz screen
/// would lower its resolution for nothing). None stays None (60).
/// The screen's refresh for a game without its own target to chase, as
/// natively (up to 120 fps): a computer only, a phone keeps 60.
fn screen_hz(mobile: bool) -> Option<f64> {
    if mobile { return None; }
    REFRESH.with(|r| r.get().0).map(f64::from)
}

fn chase(target: Option<f32>) -> Option<f32> {
    let hz = REFRESH.with(|r| r.get().0);
    target.map(|t| hz.map_or(t, |hz| t.min(hz)))
}

/// Once the first frame is drawn, [`progress`] only logs: the page shows
/// later loading its own way (the Game Room on its TV). A stop still shows.
pub fn quiet_progress() { QUIET.with(|q| q.set((true, q.get().1))); }

/// Mute or unmute this couch's voice chat (the page's voice.js), as Back + X does.
pub fn toggle_voice() { page_voice("toggle"); }

/// Whether this page talks with other couches now (voice.js).
pub fn voice_active() -> bool { page_voice("active") }

/// Whether this couch's microphone is muted or off (voice.js).
pub fn voice_muted() -> bool { page_voice("muted") }

fn page_voice(what: &str) -> bool {
    let Some(w) = web_sys::window() else { return false };
    let Some(v) = js_sys::Reflect::get(&w, &"splitscreenVoice".into()).ok().filter(|v| v.is_object()) else { return false };
    let Some(f) = js_sys::Reflect::get(&v, &what.into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()) else { return false };
    f.call0(&v).ok().and_then(|r| r.as_bool()).unwrap_or(false)
}

/// Write a line to the browser console and to the page's log element
/// (`#warp-log`, when the page has one), which shows the pinned lines
/// ([`log_pinned`]) and the newest others.
pub fn log(line: &str) {
    web_sys::console::log_1(&line.into());
    TAIL.with(|t| {
        let mut t = t.borrow_mut();
        t.extend(line.lines().map(str::to_string));
        while t.len() > 10 { t.pop_front(); }
    });
    show_log();
}

/// [`log`], kept in the box for good.
pub fn log_pinned(line: &str) {
    web_sys::console::log_1(&line.into());
    PINNED.with(|p| p.borrow_mut().extend(line.lines().map(str::to_string)));
    show_log();
}

fn show_log() {
    let mut text = PINNED.with(|p| p.borrow().join("\n"));
    TAIL.with(|t| for line in t.borrow().iter() { text.push('\n'); text.push_str(line); });
    page("log", &[(text.trim_start().to_string() + "\n").into()]);
}

/// Call the page's `window.warpPage[name](...args)`, when it has one: how
/// the engine tells the page what it shows (its loading box, the log, the
/// curtain), without knowing the page's elements. engine/docs/browser.md
/// "The page" lists the hooks; a page without them shows nothing of these.
fn page(name: &str, args: &[wasm_bindgen::JsValue]) {
    let Some(w) = web_sys::window() else { return };
    let Some(hooks) = js_sys::Reflect::get(&w, &"warpPage".into()).ok().filter(|v| v.is_object()) else { return };
    let Some(f) = js_sys::Reflect::get(&hooks, &name.into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()) else { return };
    let list = js_sys::Array::new();
    for a in args { list.push(a); }
    if let Err(e) = f.apply(&hooks, &list) { web_sys::console::error_2(&format!("warpPage.{name}").into(), &e); }
}

/// Whether the page asks to hold blocking work (`window.warpHold`), as
/// while it goes fullscreen.
fn page_holds() -> bool {
    web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"warpHold".into()).ok()).is_some_and(|v| v.is_truthy())
}

/// Loading progress for the page's loading box (`warpPage.progress`):
/// `fraction` 0..1, `None` hides the box. Also logged to the console.
pub fn progress(fraction: Option<f32>, step: &str) {
    web_sys::console::log_1(&format!("loading: {step}").into());
    // Work the player didn't ask for (a game prepared ahead): logged only.
    if MUTED.with(|m| m.get()) > 0 { return; }
    publish_progress(fraction, step, false);
}

/// A counter for the foreground load. Keep timing its step for the next
/// load, but do not replace the live numbers with a historical estimate.
fn update_progress(fraction: Option<f32>, step: &str) {
    if MUTED.with(|m| m.get()) > 0 { return; }
    publish_progress(fraction, step, true);
}

fn publish_progress(fraction: Option<f32>, step: &str, counter: bool) {
    let measured = crate::load_report::shown(fraction, step);
    let fraction = if counter { fraction } else { measured };
    LAST_PROGRESS.with(|l| *l.borrow_mut() = (fraction, step.to_string(), counter));
    match fraction { Some(f) => curtain_progress(f, step), None => curtain(None) }
    if fraction.is_some() && QUIET.with(|q| q.get().1) { return; }
    show_progress(fraction, step);
}

/// A running game loads inside itself (Spellstorm's next level): the
/// page's small loading card shows `step` even after the first frame, so
/// the freeze watch and the player read the wait as loading, not as a
/// hang. `None` hides it again (Joep, Firefox, 2 December 2026: 4.5 s
/// between two levels looked hung).
pub fn game_loading(step: Option<&str>) {
    // A background fetch must not hide a foreground level transition.
    if MUTED.get() > 0 && !in_game() { return; }
    GAME_LOADING.set(step.is_some());
    match step {
        Some(step) => { web_sys::console::log_1(&format!("loading: {step}").into()); show_progress(Some(0.9), step) }
        None => show_progress(None, ""),
    }
}

struct CompileBatch {
    name: String,
    n: usize,
    weight: f32,
    started: Instant,
    generation: u64,
}

thread_local! {
    // wgpu's pending list belongs to the newest batch. Only the future
    // awaiting its promises owns it, so even a failed batch stops counting.
    static BATCH: RefCell<std::rc::Weak<CompileBatch>> = const { RefCell::new(std::rc::Weak::new()) };
}

impl CompileBatch {
    fn progress(&self, from: f32) -> (f32, String) {
        let pending = wgpu::webgpu::prewarm_pending();
        let done = self.n.saturating_sub(pending.len());
        let left = pending.iter().map(|l| compile_weight(l)).sum::<f32>();
        // Only completed work advances the bar. A single shade pipeline
        // can take 14 s: the clock still advances while we wait for it.
        let finished = (1.0 - left / self.weight).clamp(0.0, 1.0);
        let step = format!("Compiling pipelines {done}/{} · {}s", self.n, self.started.elapsed().as_secs());
        (from + (0.95 - from) * finished, step)
    }
}

/// Keep the returned batch alive until its promises settle. A game built
/// ahead stays silent. Only Play can read its counters ([`PreparationWait`]).
fn count_compiles(name: &str, n: usize, fallback: f32) -> Rc<CompileBatch> {
    let weight = wgpu::webgpu::prewarm_pending().iter().map(|l| compile_weight(l)).sum::<f32>().max(1.0);
    let batch = Rc::new(CompileBatch { name: name.into(), n, weight, started: Instant::now(), generation: PRESENTATION.get() });
    let current = Rc::downgrade(&batch);
    BATCH.with_borrow_mut(|b| *b = current.clone());
    if n == 0 || MUTED.get() > 0 { return batch; }
    // Keep progress already reported for the game's world and audio.
    let from = LAST_PROGRESS.with_borrow(|p| p.0.unwrap_or(fallback).min(0.95));
    spawn(async move {
        loop {
            sleep(250).await;
            let Some(batch) = current.upgrade() else { break };
            if PRESENTATION.get() != batch.generation || !BATCH.with_borrow(|b| b.ptr_eq(&current)) { break; }
            let (fraction, step) = batch.progress(from);
            update_progress(Some(fraction), &step);
        }
    });
    batch
}

/// The foreground Play waiting for a game already being built. Report
/// only this wait to the room and curtain, leaving all background work
/// (and its audio) muted.
pub struct PreparationWait {
    started: Instant,
    generation: u64,
    fraction: std::cell::Cell<f32>,
}

impl PreparationWait {
    pub fn new() -> Self {
        // Play begins at 5%, even if a background load muted that update.
        Self { started: Instant::now(), generation: PRESENTATION.get(), fraction: std::cell::Cell::new(0.05) }
    }

    pub fn update(&self, folder: &str, phase: &str) {
        if self.generation != PRESENTATION.get() || !HOLD_AUDIO.get() || first_cover() { return; }
        let batch = BATCH.with_borrow(|b| b.upgrade());
        let (fraction, step) = match batch {
            Some(b) if b.n > 0 && b.generation == self.generation && b.name == folder => b.progress(0.05),
            _ => (self.fraction.get(), format!("{phase} · {}s", self.started.elapsed().as_secs())),
        };
        self.fraction.set(fraction);
        publish_progress(Some(fraction), &step, true);
    }
}

/// A pipeline's expected share of a compile, by its label (see
/// [`count_compiles`]): the lighting (shade) pipelines are the giants.
fn compile_weight(label: &str) -> f32 {
    if label.contains("shade") && !label.contains("sky") { 12.0 }
    else if label.contains("transparent") || label.contains("fog") { 3.0 }
    else { 1.0 }
}

fn next_presentation() -> u64 {
    GAME_SHOWN_AT.set(None);
    ROOM_READY.set(RoomReadiness::default());
    PRESENTATION.with(|current| {
        let next = current.get().wrapping_add(1);
        current.set(next);
        next
    })
}

thread_local! {
    /// The page's curtain ([`curtain`]): the presentation it covers and when it rose.
    static CURTAIN: std::cell::Cell<Option<(u64, Instant)>> = const { std::cell::Cell::new(None) };
    /// A renderer made behind the curtain, its pipelines still compiling: that presentation draws nothing yet.
    static COMPILING: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Whether a game started from the room loads behind the page's curtain
/// ([`curtain`]): in Firefox (and Zen). It compiles shaders on the thread
/// that shows WebGPU frames, every compile, also one in a worker's own
/// device: a room drawn meanwhile stands still for each one (measured,
/// Firefox 155, 3 December 2026; Joep: the room must never freeze). With
/// nothing drawn it keeps animating the page. `?curtain=on|off` overrides.
pub fn curtain_wanted() -> bool {
    match query_param("curtain").as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => firefox(),
    }
}

/// Raise the page's curtain (`#warp-curtain`: the game's cover, title and
/// progress, animated by the browser's compositor) over the room for a game
/// loading for Play, `(title, cover URL)`; `None` lowers it. Once it covers
/// the room (its fade, 0.3 s), the room is no longer drawn, so nothing
/// compiled meanwhile stops a picture on screen. It goes when the game's
/// first frame is on screen ([`on_screen`]), or the load stops.
pub fn curtain(game: Option<(&str, Option<&str>)>) {
    match game {
        Some((title, cover)) => {
            // Only a page that has a curtain (warpPage.curtain) hides the room behind it.
            if !page_has("curtain") { return; }
            page("curtain", &[title.into(), cover.map_or(wasm_bindgen::JsValue::NULL, |c| c.into())]);
            CURTAIN.set(Some((PRESENTATION.with(|p| p.get()), Instant::now())));
            log(&format!("{title}: loading behind the curtain, the room not drawn meanwhile"));
        }
        None => {
            CURTAIN.take();
            page("curtain", &[wasm_bindgen::JsValue::NULL]);
        }
    }
}

/// Whether the page has hook `name` ([`page`]).
fn page_has(name: &str) -> bool {
    web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"warpPage".into()).ok()).filter(|v| v.is_object())
        .and_then(|h| js_sys::Reflect::get(&h, &name.into()).ok()).is_some_and(|f| f.is_function())
}

/// The curtain's bar and line, while it is up.
fn curtain_progress(fraction: f32, step: &str) {
    if CURTAIN.get().is_none() { return; }
    // "Splitscreen Club: preparing the graphics": the step, not the name again.
    let step = step.rsplit_once(": ").map_or(step, |(_, s)| s);
    let mut chars = step.chars();
    let step = chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default();
    page("curtainProgress", &[fraction.clamp(0.02, 1.0).into(), step.into()]);
}

/// Whether the curtain covers what is on screen now (the room it rose
/// over, faded in): that is not drawn.
fn curtain_covers() -> bool {
    CURTAIN.get().is_some_and(|(generation, at)| generation == PRESENTATION.with(|p| p.get()) && at.elapsed().as_secs_f32() >= 0.3)
}

thread_local! {
    /// [`hold_first_cover`]: 0 off, 1 held, 2 released.
    static FIRST_COVER: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// Keep the page's first loading screen up past the room's first frame,
/// the room not drawn, until [`release_first_cover`]: a host gets the game
/// up next ready behind it (files, scripts, shaders, renderer), where a
/// browser that compiles on the thread that shows frames (Firefox, Zen)
/// can't while the room is on screen ([`curtain_wanted`]). Joep, 3
/// December 2026: the first Play then starts at once there too.
pub fn hold_first_cover() { if FIRST_COVER.get() == 0 { FIRST_COVER.set(1); } }

/// Whether the first loading screen is held ([`hold_first_cover`]).
pub fn first_cover() -> bool { FIRST_COVER.get() == 1 }

/// Seconds since the room's first frame reached the screen (0 before).
pub fn shown_for() -> f32 { ROOM_READY.get().elapsed(Instant::now()) }

/// The held first loading screen's line (not muted by a game prepared
/// ahead: that is what it waits for).
pub fn first_cover_step(step: &str) {
    if !first_cover() || LAST_PROGRESS.with(|l| l.borrow().1 == step) { return; }
    LAST_PROGRESS.with(|l| *l.borrow_mut() = (Some(0.97), step.to_string(), true));
    show_progress(Some(0.97), step);
}

/// The first loading screen goes and the room is drawn again.
pub fn release_first_cover() {
    if FIRST_COVER.replace(2) != 1 { return; }
    log(&format!("first loading screen released {:.1} s after the room was ready", shown_for()));
    publish_progress(None, "Ready", false);
}

/// Wait until a rising curtain covers the room (at most a second), so no
/// compile starts while the room still shows.
pub async fn behind_curtain() {
    for _ in 0..20 {
        match CURTAIN.get() {
            Some((generation, _)) if generation == PRESENTATION.with(|p| p.get()) && !curtain_covers() => sleep(50).await,
            _ => return,
        }
    }
}

/// The game stopped with an error: shown in the box even when quiet.
fn stopped(step: &str) {
    curtain(None);
    next_presentation();
    web_sys::console::log_1(&step.into());
    show_progress(Some(1.0), step);
}

thread_local! {
    static MUTED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Background loading (a game prepared ahead of being picked): while muted,
/// [`progress`] only logs and the page's loading card stays as it is.
/// Calls nest: each `true` needs its `false`.
pub fn mute_progress(on: bool) {
    MUTED.with(|m| m.set(if on { m.get() + 1 } else { m.get().saturating_sub(1) }));
    set_audio_aside();
}

pub fn preparing_in_background() -> bool { MUTED.get() > 0 }

thread_local! {
    static HOLD_AUDIO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static GAME_SHOWN_AT: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// A game is loading for Play: the sound it makes waits for its first frame
/// on screen. Sideways and Growing Guns played seconds of sound behind
/// "Preparing graphics" (Joep, Zen, 30 November 2026).
pub fn hold_audio() {
    HOLD_AUDIO.set(true);
    set_audio_aside();
    // Include existing contexts, e.g. a parked game returning from the room.
    if let Some(w) = web_sys::window()
        && let Ok(f) = js_sys::Reflect::get(&w, &"warpAudioHold".into()).and_then(|f| f.dyn_into::<js_sys::Function>()) {
        let _ = f.call0(&w);
    }
}

/// A failed load returns to the room without a new presentation.
pub fn cancel_audio_hold() { show_held_audio(); }

/// A foreground failure has no first frame to clear the curtain. A muted
/// background job must not suppress the return to the room.
pub fn load_failed() {
    publish_progress(None, "Could not load", false);
    cancel_audio_hold();
}

/// AudioContexts made while a game loads beside the room
/// ([`mute_progress`]: "prepare") or for Play ([`hold_audio`]: "play") stay
/// suspended, also when the game asks to resume (the page's AudioContext,
/// build-web.py), until that game's first frame is on screen.
fn set_audio_aside() {
    let kind = if MUTED.with(|m| m.get()) > 0 { "prepare".into() } else if HOLD_AUDIO.with(|h| h.get()) { "play".into() } else { wasm_bindgen::JsValue::FALSE };
    if let Some(w) = web_sys::window() { let _ = js_sys::Reflect::set(&w, &"warpAudioAside".into(), &kind); }
}

/// The game switched to is on screen: the loading card goes, and the sound
/// held for it plays.
fn on_screen() {
    ON_SCREEN.with(|n| n.set(n.get() + 1));
    SHOWN.set(true);
    // A direct selection starts *before* the room has presented. Its
    // first frame cannot finish the game's load or release the game's mixer.
    if HOLD_AUDIO.get() && !in_game() { return; }
    if in_game() { GAME_SHOWN_AT.set(Some(Instant::now())); }
    else { ROOM_READY.set(RoomReadiness::presented(Instant::now())); }
    // A timed load (load_report::begin) ends here: learned and reported.
    crate::load_report::finish();
    // The first loading screen stays while the game up next gets ready
    // behind it ([`hold_first_cover`]).
    // This is the foreground presentation, even if Up Next is suppressing
    // its own progress. Its mute must never trap the room behind the
    // loading overlay or keep the audio reveal waiting forever.
    if first_cover() { first_cover_step("Getting the first game ready") } else { publish_progress(None, "Ready", false) }
    curtain(None);
    QUIET.with(|q| q.set((q.get().0, q.get().0)));
    show_held_audio();
}

/// A game's first frame is on screen: the sound held for it plays (a game
/// prepared beside the room too, unless another one is being prepared).
fn show_held_audio() {
    HOLD_AUDIO.with(|h| h.set(false));
    set_audio_aside();
    let Some(w) = web_sys::window() else { return };
    let all = in_game() && MUTED.get() == 0;
    if let Ok(f) = js_sys::Reflect::get(&w, &"warpAudioShow".into()).and_then(|f| f.dyn_into::<js_sys::Function>()) { let _ = f.call1(&w, &all.into()); }
}

/// Whether a game up next compiles its graphics while the room is on
/// screen. Not in Firefox (and Zen): it compiles one pipeline at a time on
/// the thread that draws, so the room stood still for seconds while Warp
/// Theft Auto or Space Racer got ready (Joep, Zen, 30 November 2026). There
/// the next game only loads (files, scripts, its world) and compiles after
/// Play, behind its loading card. `?ahead=graphics|load` overrides.
pub fn graphics_ahead() -> bool {
    match query_param("ahead").as_deref() {
        Some("graphics") => true,
        Some("load") => false,
        _ if first_cover() => prewarm(),
        _ => prewarm() && !web_sys::window().and_then(|w| w.navigator().user_agent().ok()).is_some_and(|ua| ua.contains("Firefox/")),
    }
}

thread_local! {
    static LAST_PROGRESS: RefCell<(Option<f32>, String, bool)> = const { RefCell::new((None, String::new(), false)) };
}

/// The last [`progress`] reported (also after the first frame, when the
/// page may show it its own way, as the Game Room's loading card).
pub fn loading() -> (Option<f32>, String) {
    let (f, step, counter) = LAST_PROGRESS.with(|l| l.borrow().clone());
    if counter { return (f, step); }
    // Between calls, the measured bar moves on through a long step.
    match f.and_then(|_| crate::load_report::live(&step)) { Some((m, words)) => (Some(m.max(f.unwrap_or(0.0))), words), None => (f, step) }
}

fn show_progress(fraction: Option<f32>, step: &str) {
    page("progress", &[fraction.map_or(wasm_bindgen::JsValue::NULL, |f| f.clamp(0.0, 1.0).into()), step.into()]);
}

/// Let the browser draw (the progress bar) before a long blocking step.
pub async fn yield_to_browser() {
    // A worker paints nothing: one turn of its event loop is enough.
    if web_sys::window().is_none() { return sleep(0).await; }
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let window = web_sys::window().expect("window");
        // Two frames: the first lays out the change, the second paints it.
        let paint = wasm_bindgen::closure::Closure::once_into_js(move || {
            let window = web_sys::window().expect("window");
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(resolve.unchecked_ref(), 0);
        });
        let _ = window.request_animation_frame(paint.unchecked_ref());
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// Run `task` on the page's event loop (natively on Android: between the
/// render thread's frames, app::android::spawn).
pub fn spawn(task: impl std::future::Future<Output = ()> + 'static) { wasm_bindgen_futures::spawn_local(task) }

/// A future that is ready `ms` milliseconds from now.
pub async fn sleep(ms: u32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        match web_sys::window() {
            Some(w) => { let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms as i32); }
            None => { let _ = js_sys::global().unchecked_into::<web_sys::WorkerGlobalScope>().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms as i32); }
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// Fetch `url` (relative to the page) as bytes.
thread_local! {
    /// Files [`prefetch`] fetched ahead, until [`fetch`] asks for them.
    static PREFETCHED: RefCell<std::collections::HashMap<String, Vec<u8>>> = RefCell::new(Default::default());
}

/// Fetch `url` now and keep it in memory: the next [`fetch`] of the same
/// URL takes it from there (once). Returns its size.
pub async fn prefetch(url: &str) -> Result<usize, String> {
    if let Some(n) = PREFETCHED.with(|p| p.borrow().get(url).map(Vec::len)) { return Ok(n); }
    let data = fetch(url).await?;
    let n = data.len();
    PREFETCHED.with(|p| p.borrow_mut().insert(url.to_string(), data));
    Ok(n)
}

thread_local! {
    /// The page's build (`data-version`), for a worker that has no page.
    static VERSION: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// In a worker: the page's build stamp, so [`fetch`] asks for this build's files.
pub fn set_version(v: &str) { VERSION.with(|s| *s.borrow_mut() = Some(v.to_string()).filter(|v| !v.is_empty())); }

/// Forget what [`prefetch`] kept that nobody fetched.
pub fn clear_prefetched() { PREFETCHED.with(|p| p.borrow_mut().clear()); }

/// Keep the manifest alongside the files it described until Play takes it.
pub fn keep_prefetched(path: String, data: Vec<u8>) {
    PREFETCHED.with_borrow_mut(|files| { files.insert(path, data); });
}

pub async fn fetch(url: &str) -> Result<Vec<u8>, String> {
    use wasm_bindgen_futures::JsFuture;
    if let Some(data) = PREFETCHED.with(|p| p.borrow_mut().remove(url)) { return Ok(data); }
    // A file next to the page is this build's (`<html data-version>`, set
    // by build-web.py; a worker is told it, [`set_version`]): never an
    // older one from the browser's cache.
    let version = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()).and_then(|e| e.get_attribute("data-version"))
        .or_else(|| VERSION.with(|v| v.borrow().clone()));
    let versioned = match version { Some(v) if !url.contains("://") && !url.contains('?') => format!("{url}?v={v}"), _ => url.to_string() };
    let promise = match web_sys::window() {
        Some(w) => w.fetch_with_str(&versioned),
        None => js_sys::global().unchecked_into::<web_sys::WorkerGlobalScope>().fetch_with_str(&versioned),
    };
    let response: web_sys::Response = JsFuture::from(promise).await.map_err(|e| format!("{url}: {e:?}"))?
        .dyn_into().map_err(|_| format!("{url}: not a response"))?;
    if !response.ok() { return Err(format!("{url}: HTTP {}", response.status())); }
    let buffer = JsFuture::from(response.array_buffer().map_err(|e| format!("{url}: {e:?}"))?).await.map_err(|e| format!("{url}: {e:?}"))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// A request with a method, headers and a JSON body (None: no body), for
/// a web API: the HTTP status and the response body. Not an error on a
/// non-2xx status, which an API caller tells apart (401: register again).
pub async fn request(method: &str, url: &str, headers: &[(&str, &str)], json: Option<&str>) -> Result<(u16, Vec<u8>), String> {
    use wasm_bindgen_futures::JsFuture;
    let window = web_sys::window().ok_or("no window")?;
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    // No cookies: the engine's requests carry their own tokens, and the
    // site's login cookie makes the cloud demand a CSRF header on a POST
    // (403: a signed-in visitor's room never registered, no QR code).
    init.set_credentials(web_sys::RequestCredentials::Omit);
    let h = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
    for (k, v) in headers { h.set(k, v).map_err(|e| format!("{e:?}"))?; }
    if let Some(body) = json {
        h.set("content-type", "application/json").map_err(|e| format!("{e:?}"))?;
        init.set_body(&wasm_bindgen::JsValue::from_str(body));
    }
    init.set_headers(&h);
    let request = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{url}: {e:?}"))?;
    let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&request)).await.map_err(|e| format!("{url}: {e:?}"))?
        .dyn_into().map_err(|_| format!("{url}: not a response"))?;
    let buffer = JsFuture::from(response.array_buffer().map_err(|e| format!("{url}: {e:?}"))?).await.map_err(|e| format!("{url}: {e:?}"))?;
    Ok((response.status(), js_sys::Uint8Array::new(&buffer).to_vec()))
}

/// A POST the host sends as it goes away: its URL, headers and JSON body.
#[derive(Clone, Debug, Default)]
pub struct Farewell { pub url: String, pub headers: Vec<(String, String)>, pub json: Option<String> }

thread_local! { static FAREWELL: RefCell<Option<Farewell>> = const { RefCell::new(None) }; }

/// Send `f` when the page goes away (`pagehide`: a navigation away, Back,
/// a closed tab or a reload), as a `keepalive` fetch that outlives the page;
/// None sends nothing. On Android: as the host stops. Hiding the page (a
/// sleeping tablet, another app) sends nothing.
pub fn farewell(f: Option<Farewell>) {
    FAREWELL.with(|slot| *slot.borrow_mut() = f);
    static ARMED: std::sync::Once = std::sync::Once::new();
    ARMED.call_once(|| {
        let Some(window) = web_sys::window() else { return };
        let send = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(|| {
            let Some(f) = FAREWELL.with(|slot| slot.borrow().clone()) else { return };
            let Some(window) = web_sys::window() else { return };
            let init = web_sys::RequestInit::new();
            init.set_method("POST");
            // web-sys has no setter for it here: the plain property.
            let _ = js_sys::Reflect::set(&init, &"keepalive".into(), &true.into());
            init.set_credentials(web_sys::RequestCredentials::Omit);
            let Ok(h) = web_sys::Headers::new() else { return };
            for (k, v) in &f.headers { let _ = h.set(k, v); }
            if let Some(body) = &f.json {
                let _ = h.set("content-type", "application/json");
                init.set_body(&wasm_bindgen::JsValue::from_str(body));
            }
            init.set_headers(&h);
            if let Ok(request) = web_sys::Request::new_with_str_and_init(&f.url, &init) { let _ = window.fetch_with_request(&request); }
            log(&format!("left the page: {}", f.url));
        });
        let _ = window.add_event_listener_with_callback("pagehide", send.as_ref().unchecked_ref());
        send.forget();
    });
}

/// The page's `localStorage` value for `key` (None when unset or blocked).
pub fn stored(key: &str) -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item(key).ok()?
}

/// Keep `value` under `key` in `localStorage` (ignored when blocked).
pub fn store(key: &str, value: &str) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) { let _ = s.set_item(key, value); }
}

/// The page's origin (`https://splitscreen.club`).
/// A value from the page's query string.
pub fn query_param(k: &str) -> Option<String> {
    let query = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
    // Decoded: a link may carry `?cloud=http%3A%2F%2F...`.
    query.trim_start_matches('?').split('&').find_map(|kv| kv.split_once('=').filter(|(key, _)| *key == k)
        .map(|(_, v)| js_sys::decode_uri_component(v).ok().and_then(|d| d.as_string()).unwrap_or_else(|| v.to_owned())))
}

pub fn origin() -> String { web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default() }

/// The wasm module's linear memory, in MB (it only grows).
pub fn memory_mb() -> u32 {
    wasm_bindgen::memory().dyn_into::<js_sys::WebAssembly::Memory>().ok()
        .and_then(|m| m.buffer().dyn_into::<js_sys::ArrayBuffer>().ok()).map_or(0, |b| b.byte_length() >> 20)
}

/// Hand an error to the page's error reporting (`window.splitscreenReport`,
/// the browser host's Sentry reporter), when the page has one.
pub fn report(kind: &str, text: &str) {
    if let Some(window) = web_sys::window()
        && let Ok(f) = js_sys::Reflect::get(&window, &"splitscreenReport".into())
        && let Some(f) = f.dyn_ref::<js_sys::Function>() {
        let _ = f.call2(&wasm_bindgen::JsValue::NULL, &kind.into(), &text.into());
    }
}

/// Panics go to the console and the page, not into the void.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let line = format!("panic: {info}");
        web_sys::console::error_1(&line.clone().into());
        log(&line);
        // The page shows it (and can report it): `window.warpCrash(message)`.
        if let Some(window) = web_sys::window()
            && let Ok(f) = js_sys::Reflect::get(&window, &"warpCrash".into())
            && let Some(f) = f.dyn_ref::<js_sys::Function>() {
            let _ = f.call1(&wasm_bindgen::JsValue::NULL, &line.into());
        }
    }));
}

struct Live {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    out: Output,
    renderer: Option<Renderer>,
}

struct Shell {
    cfg: crate::Config,
    game: Box<dyn Game>,
    devices: Devices,
    window: Option<Arc<Window>>,
    /// Filled in by the asynchronous GPU setup.
    live: Rc<RefCell<Option<Live>>>,
    acc: f32,
    last: Instant,
    frames: u64,
    started: Instant,
    failed: bool,
    /// The scene upload was announced (see [`Shell::frame`]).
    announced: bool,
    hidden_editor: Option<bool>,
    /// Presentation and start time until its first visible frame has been submitted.
    switched: Option<(u64, Instant)>,
    /// The running game has left once ([`on_exit`]): wait for the switch.
    exited: bool,
    /// Back and its chords in a game: the room comes on Back's release.
    back: crate::back_chord::BackChords,
    /// The [`set_players`] version the running game has.
    named: u64,
    /// Per frame: time since the last frame, ticks, the game's draw, and the
    /// engine's encode and submit, in ms ([`Shell::stats`]).
    times: Vec<[f32; 4]>,
    profiling: bool,
    gpu_passes: Vec<(&'static str, f64)>,
    gpu_total: f64,
    /// `?render=H`: draw the 3D view at most H pixels high (to tell GPU-bound
    /// from CPU-bound), whatever the game asks.
    render_height: Option<u32>,
    /// A game asking for native resolution (`max_render_height: Some(0)`,
    /// the lobby) on a screen too big for the GPU: the height it starts
    /// from now, lowered while even the lowest rung misses (a Retina
    /// MacBook in Firefox, Joep 2026-12-07).
    native_cap: Option<u32>,
    /// `bench=1`: fixed heights and one `BENCH {json}` line per game ([`crate::bench`]).
    bench: Option<crate::bench::Bench>,
    /// Lowers the 3D view's resolution while frames miss the game's target
    /// (60 fps unless it names one), as the native shell does.
    quality: Option<crate::quality::AdaptiveQuality>,
    /// The phone preset ([`mobile`]): a lower resolution and no bloom,
    /// contact occlusion or traced reflections.
    mobile: bool,
    /// The page held the pointer lock last frame.
    lock_seen: bool,
    /// When a click asked for the pointer lock, until it arrives.
    lock_asked: Option<Instant>,
    /// The game took the cursor back for a moment (a card pick, a menu):
    /// the lock comes back by itself when it wants the mouse again.
    game_released: bool,
    /// The player's last click or key press: a browser locks the pointer
    /// only shortly after one.
    gesture: Option<Instant>,
    /// When a resting game ([`crate::Game::rests`]) was last drawn.
    rest_drawn: Option<Instant>,
    /// A game's clock stands still until its first picture is on screen.
    hold: Hold,
    /// The full scene being measured behind the loading screen
    /// ([`automatic::Plan::trial`]): its presentation, when it was switched
    /// to, its frame times.
    trial: Option<(u64, Instant, Trial)>,
}

/// Say in the log when the browser refuses the pointer lock (it gives no reason).
fn log_lock_errors(canvas: &web_sys::HtmlCanvasElement) {
    let Some(document) = canvas.owner_document() else { return };
    let refused = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(|| log("pointer lock refused by the browser (pointerlockerror)"));
    let _ = document.add_event_listener_with_callback("pointerlockerror", refused.as_ref().unchecked_ref());
    refused.forget();
}

/// The window's short side in CSS pixels (a phone in landscape: about
/// 400), for sizing UI to the hand rather than the pixels.
pub fn short_side_dp() -> Option<f32> {
    let w = web_sys::window()?;
    let (iw, ih) = (w.inner_width().ok()?.as_f64()?, w.inner_height().ok()?.as_f64()?);
    Some(iw.min(ih) as f32)
}

/// Phones get a cheaper preset: an Android, iPhone or iPad browser, or
/// `?graphics=medium|low` anywhere (`?graphics=high` turns it off; the older
/// `?quality=mobile|full` reads too). Adaptive
/// quality then starts from [`MOBILE_BASE_HEIGHT`] lines (or `?render=H`)
/// instead of 1440 and lowers from there, and the frame drops the passes
/// that cost a phone GPU most.
pub fn mobile() -> bool {
    // `?graphics=high` (or the older `?quality=full`) is the full renderer;
    // medium and low are this preset (crate::graphics).
    match crate::graphics::chosen() {
        Some(level) => level < crate::graphics::Level::High,
        None => web_sys::window().and_then(|w| w.navigator().user_agent().ok())
            .is_some_and(|ua| ["Android", "iPhone", "iPad", "Mobile"].iter().any(|k| ua.contains(k))),
    }
}

thread_local! {
    static QUALITY: RefCell<automatic::Session> = RefCell::new(automatic::Session::default());
    static BUILD_LEVEL: std::cell::Cell<Option<Level>> = const { std::cell::Cell::new(None) };
    static GAME_LOADING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn adapter() -> Adapter {
    GPU.with_borrow(|gpu| gpu.as_ref().map_or(Adapter::Unknown, |g|
        Adapter::classify(&g.info.name, mobile(), g.info.device_type == wgpu::DeviceType::Cpu)))
}

/// Plan before building a scene. The selected level travels with it even
/// when a match is prepared while the room is drawing, parked or resumed.
pub fn plan_game(folder: &str, players: usize, profiles: Profiles) -> Plan {
    QUALITY.with_borrow(|s| s.choose(folder, players, profiles, adapter(), crate::graphics::chosen()))
}

thread_local! {
    /// The game's first picture is drawn; its full scene is to be measured.
    static TRIAL_READY: std::cell::Cell<Option<(u64, Instant)>> = const { std::cell::Cell::new(None) };
}

/// From [`crate::Game::probed`]: the full scene does not fit here and the
/// game goes to its cheaper one ([`Level::Medium`]).
pub fn trial_too_heavy() { QUALITY.with_borrow_mut(|s| s.trial_done(false)); }

/// A pending future must not change the quality seen by the current game.
/// Install the load's level only while polling it on the browser thread.
pub async fn building_at<T>(level: Level, task: impl std::future::Future<Output = T>) -> T {
    let mut task = std::pin::pin!(task);
    std::future::poll_fn(|cx| {
        let previous = BUILD_LEVEL.replace(Some(level));
        let result = task.as_mut().poll(cx);
        BUILD_LEVEL.set(previous);
        result
    }).await
}

/// Fixed for this scene. The explicit choice remains separate so an
/// automatic plan never disables a game's own between-round safeguards.
pub fn device_level() -> Level {
    BUILD_LEVEL.get()
        .or_else(|| QUALITY.with_borrow(|s| s.active().map(|plan| plan.level)))
        .or_else(crate::graphics::chosen)
        .unwrap_or_else(|| if adapter() == Adapter::Discrete { Level::High } else { Level::Medium })
}
thread_local! {
    /// Any first frame reached the screen on this page.
    static SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Readiness belongs to one visit. A parked game can outlive the timeout.
    static ROOM_READY: std::cell::Cell<RoomReadiness> = std::cell::Cell::new(RoomReadiness::default());
}

/// The page has presented at least one frame, including a direct game start.
pub fn room_shown() -> bool { SHOWN.with(std::cell::Cell::get) }

thread_local! {
    /// How many presentations (the room, each game switched to) have put
    /// their first frame on screen.
    static ON_SCREEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts each first frame on screen: the room's, and every game's once it
/// is past its loading card or curtain. A page waits for it to show
/// something over the game itself (the Back hint), not over its loading.
pub fn on_screen_count() -> u64 { ON_SCREEN.with(std::cell::Cell::get) }

/// Heavy preparation waits for this visit's first completed frame and
/// a calm room. File downloads can continue across Back.
pub fn room_steady() -> bool {
    !in_game() && ROOM_READY.get().steady(Instant::now(), first_cover())
}

/// Count the room's calm frames ([`room_steady`]).
fn room_calm(dt_ms: f64) {
    let mut room = ROOM_READY.get();
    room.frame(dt_ms);
    ROOM_READY.set(room);
}

/// Recent stable room measurements. A light room can veto an overloaded
/// preset, but cannot establish that a full scene fits.
pub fn room_headroom() -> Option<bool> { QUALITY.with_borrow(automatic::Session::room_headroom) }

fn observe_quality(dt_ms: f64, q: &crate::quality::AdaptiveQuality, busy: bool, full_room: bool) {
    let room = !in_game();
    QUALITY.with_borrow_mut(|s| {
        if room != s.active().is_none() { return; }
        let previous = s.room_headroom();
        s.observe(automatic::Frame {
            interval_ms: dt_ms,
            target_fps: q.target_fps(),
            scale: q.rung().scale,
            rung: q.level(),
            busy: busy || q.slider() != crate::quality::Slider::default(),
        }, full_room);
        if s.room_headroom() != previous {
            log(&format!("room headroom: {:?} at {:.0} fps", s.room_headroom(), q.target_fps()));
        }
    });
}

/// The page's GPU, once the device is made.
pub fn gpu() -> Option<render::Gpu> { GPU.with(|g| g.borrow().clone()) }

/// Make something ([`render::slowly`]) while the page keeps drawing: a slice
/// of `work`, a painted frame, and so on. `switches(true)` runs before and
/// `switches(false)` after each slice, for what new renderers read from
/// process-wide switches. A slice lasts as long as the pause before it, so
/// about half the time each on a slow machine. GPU errors are dropped, as a
/// browser reports them later than they could be acted on.
pub async fn slowly<T>(gpu: &render::Gpu, switches: impl Fn(bool), work: impl Future<Output = T>) -> T {
    let mut work = Box::pin(work);
    let mut slice = 8.0;
    loop {
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        switches(true);
        let done = render::slowly::poll_for(work.as_mut(), slice);
        switches(false);
        drop(scope.pop());
        if let Some(done) = done { return done; }
        let t = Instant::now();
        yield_to_browser().await;
        slice = (t.elapsed().as_secs_f32() * 1000.0).clamp(8.0, 100.0);
    }
}

/// The switches of a renderer that only asks for its pipelines, and uploads
/// nothing.
fn stand_in(on: bool) {
    wgpu::webgpu::set_prewarm(on);
    wgpu::webgpu::set_skip_uploads(on);
    render::frame::set_pipelines_only(on);
}

/// Compile the pipelines `build` makes in parallel, while the page keeps
/// drawing (the room), before a game is switched to: `build` runs once with
/// stand-in pipelines (see `wgpu::webgpu::set_prewarm`; what it returns is
/// dropped) and `switches`, both as [`slowly`] does, then this waits for the
/// browser. Make the real ones right after: they come from the browser's
/// cache. None when the browser does not do this ([`prewarm`]); the game's
/// first frame then compiles them.
pub async fn prewarm_with<T>(gpu: &render::Gpu, name: &str, switches: impl Fn(bool), build: impl Future<Output = T>) -> Option<wasm_bindgen::JsValue> {
    if !prewarm() { return None; }
    behind_curtain().await;
    let t = Instant::now();
    drop(slowly(gpu, |on| { switches(on); stand_in(on); }, build).await);
    let (all, n) = wgpu::webgpu::prewarm_take();
    log(&format!("{name}: {n} pipelines compiling in parallel (stand-ins made in {:.0} ms)", t.elapsed().as_secs_f32() * 1000.0));
    let _batch = count_compiles(name, n as usize, 0.3);
    let t = Instant::now();
    let start = now_ms();
    let kept = wasm_bindgen_futures::JsFuture::from(all).await.unwrap_or(wasm_bindgen::JsValue::UNDEFINED);
    log(&format!("{name}: {n} pipelines compiled in {:.0} ms", t.elapsed().as_secs_f32() * 1000.0));
    log_slowest_pipelines(name, start);
    Some(kept)
}

/// The pipelines the browser was asked for since the last call that it had
/// not made before: each one a compile in the frame that needed it.
pub fn made_since() -> Vec<String> { wgpu::webgpu::made_labels() }

/// Pipelines compiling behind a scene that already draws with others
/// ([`compile_behind`]).
pub struct Behind {
    kept: Rc<RefCell<Option<wasm_bindgen::JsValue>>>,
}

impl Behind {
    /// They are all compiled: a renderer made now finds them.
    pub fn ready(&self) -> bool { self.kept.borrow().is_some() }
}

/// [`prewarm_with`] without waiting: `build` runs now with stand-in
/// pipelines and the browser compiles them while the caller goes on. What
/// `build` uploads is dropped, so it makes a renderer and nothing that
/// stays. No progress is shown. Hold what this returns until the real pipelines are
/// made (the browser forgets a cached pipeline with its last user).
pub fn compile_behind<T>(gpu: &render::Gpu, name: &str, build: impl FnOnce() -> T) -> Behind {
    let t = Instant::now();
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    stand_in(true);
    drop(build());
    stand_in(false);
    drop(scope.pop());
    wait_behind(name, t)
}

/// [`compile_behind`] with `build` in slices ([`slowly`]).
pub async fn compile_behind_slowly<T>(gpu: &render::Gpu, name: &str, switches: impl Fn(bool), build: impl Future<Output = T>) -> Behind {
    let t = Instant::now();
    drop(slowly(gpu, |on| { switches(on); stand_in(on); }, build).await);
    wait_behind(name, t)
}

fn wait_behind(name: &str, t: Instant) -> Behind {
    let (all, n) = wgpu::webgpu::prewarm_take();
    log(&format!("{name}: full renderer compiling in the background, {n} pipelines (stand-ins made in {:.0} ms)", t.elapsed().as_secs_f32() * 1000.0));
    let kept = Rc::new(RefCell::new(None));
    let (done, name, t) = (kept.clone(), name.to_string(), Instant::now());
    spawn(async move {
        let all = wasm_bindgen_futures::JsFuture::from(all).await.unwrap_or(wasm_bindgen::JsValue::UNDEFINED);
        log(&format!("{name}: full renderer compiled in {:.0} ms", t.elapsed().as_secs_f32() * 1000.0));
        *done.borrow_mut() = Some(all);
    });
    Behind { kept }
}

use wgpu::webgpu::now_ms;

thread_local! {
    /// The size the page last drew at, for [`prewarm_game`].
    static DRAW_SIZE: std::cell::Cell<[u32; 2]> = const { std::cell::Cell::new([1280, 720]) };
}

/// Compile the pipelines `game` makes in its first frame, in parallel while
/// the page keeps drawing (the room): one frame of it with stand-in
/// pipelines (see [`prewarm_with`]), its renderer dropped. Any game, one
/// way: the real ones come from wgpu's memo when a game makes them again.
/// Draw a copy that is dropped after: a game may keep what its first frame
/// did (Spellstorm: "no renderer" after a stand-in frame).
pub fn prewarm_game(game: &mut dyn crate::Game, name: &str) -> impl std::future::Future<Output = Option<wasm_bindgen::JsValue>> + use<> {
    // The frame now (the caller's render hooks in place), the wait after.
    let started = gpu().filter(|_| prewarm()).map(|gpu| {
        let (size, split, t) = (DRAW_SIZE.get(), game.split(), Instant::now());
        wgpu::webgpu::set_prewarm(true); render::frame::set_pipelines_only(true);
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut stand_in = None;
        {
            let mut frame = crate::Frame { gpu: &gpu, size, dt: 0.0, alpha: 0.0, split, scene_fps: 0.0, scene_worst_ms: 0.0, focused: true, hdr: None, stream_generated_textures: true, renderer: &mut stand_in, made: None };
            render::frame::set_force_compact_shade(game_compact());
            if let Err(e) = game.draw(&mut frame) { log(&format!("{name}: stand-in frame: {e}")); }
        }
        if let Some(r) = &stand_in { r.warm_later_pipelines(&gpu); }
        render::frame::set_force_compact_shade(false);
        drop(stand_in);
        drop(scope.pop());
        wgpu::webgpu::set_prewarm(false); render::frame::set_pipelines_only(false);
        let (all, n) = wgpu::webgpu::prewarm_take();
        log(&format!("{name}: {n} pipelines compiling in parallel (stand-in frame in {:.0} ms)", t.elapsed().as_secs_f32() * 1000.0));
        (all, n, count_compiles(name, n as usize, 0.05))
    });
    let name = name.to_string();
    async move {
        let (all, n, _batch) = started?;
        let (t, start) = (Instant::now(), now_ms());
        let kept = wasm_bindgen_futures::JsFuture::from(all).await.unwrap_or(wasm_bindgen::JsValue::UNDEFINED);
        log(&format!("{name}: {n} pipelines compiled in {:.0} ms", t.elapsed().as_secs_f32() * 1000.0));
        log_slowest_pipelines(&name, start);
        Some(kept)
    }
}

/// Which pipelines the browser took longest over, from when each finished
/// (`wgpu::webgpu::prewarm_times`): the gap before each one's finish. A
/// browser that compiles one at a time (Firefox) makes that gap its cost;
/// in parallel (Chrome) it is a lower bound.
fn log_slowest_pipelines(name: &str, start: f64) {
    let mut done = wgpu::webgpu::prewarm_times();
    if done.is_empty() { return; }
    done.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut gaps: Vec<(String, f64)> = Vec::with_capacity(done.len());
    let mut at = start;
    for (label, t) in done { gaps.push((label, (t - at).max(0.0))); at = at.max(t); }
    gaps.sort_by(|a, b| b.1.total_cmp(&a.1));
    let top: Vec<String> = gaps.iter().take(8).map(|(l, ms)| format!("{l} {ms:.0}")).collect();
    log(&format!("{name}: slowest pipelines (ms before each finished): {}", top.join(", ")));
}

/// The next game's renderer is ready (made while it loaded): its first frame
/// skips the parallel compile.
pub fn prepared() { PREPARED.with(|p| p.set(true)); }

/// Where a game's pipelines are compiled before its first frame.
enum Warm {
    Idle,
    /// Compiling in parallel for this presentation.
    Compiling(u64),
    /// Compiled: the settled pipelines, kept alive until the real ones exist
    /// (the browser forgets a cached pipeline with its last user).
    Ready(u64, wasm_bindgen::JsValue),
}

/// Compile a new game's pipelines in parallel before its first frame
/// (Chrome, Edge and desktop Safari: a pipeline made the plain way compiles alone, one after
/// the other, in the GPU process; createXPipelineAsync runs them on worker
/// threads, and the same pipeline made again comes from its cache).
/// `?prewarm=off` builds the plain way.
pub fn prewarm() -> bool {
    match query_param("prewarm").as_deref() {
        Some("off") => false,
        Some("on") => true,
        // Desktop Safari too: warm it switches in 103 ms against 301 plain;
        // cold it froze the room 4.4 s against a 7.6 s shade compile plain
        // (M5 Pro, Safari 27.2, Neon Siege, 27 November 2026).
        // Firefox (and Zen) since the pipelines made async are kept (wgpu's
        // memo), so the real ones don't compile a second time: no faster
        // there (its GPU process compiles one at a time), but the log says
        // every 5 s which pipelines it is still on (Joep's Zen on Windows
        // sat minutes at Preparing graphics, 28 November 2026).
        _ => web_sys::window().and_then(|w| w.navigator().user_agent().ok()).is_some_and(|ua| ua.contains("Chrome/")
            || (ua.contains("Safari/") && ua.contains("Version/") && !ua.contains("Mobile"))
            || (ua.contains("Firefox/") && !ua.contains("Mobile") && !ua.contains("Android"))),
    }
}

/// Whether the room, drawn first with the compact shade (1.6 s for DXC
/// against 15 s for the full one), moves to the full lighting once that has
/// compiled in the background. Not in Firefox: it compiles on the thread
/// that draws, so the room would stand still for that minute; it keeps the
/// compact lighting there. `?shade=full` the full one from the start,
/// `?shade=compact` never.
/// Renderers made now use the compact shade: the room's, until the full
/// lighting is compiled ([`room_shade_later`]).
///
/// Firefox (and Zen) draws games with the compact shade too: its full one
/// is the longest compile there by far, one at a time on the thread that
/// draws (DXC 15 s against 1.6 s on Windows), and Sideways sat at
/// "Preparing graphics" for it (Joep, Zen, 30 November 2026).
fn room_compact() -> bool {
    match query_param("shade").as_deref() {
        Some("full") => false,
        _ if firefox() => true,
        _ => !IN_GAME.with(std::cell::Cell::get) && ROOM_LIGHTING.get() != RoomLighting::FullActive,
    }
}

/// Renderers for games use the compact shade: in Firefox (and Zen), whose
/// full shade is its longest compile by far and which compiles on the
/// thread that draws the room (`?shade=full` turns it off). The shell's
/// own frames follow [`room_compact`]; a renderer a game makes ahead
/// (warp::web::load_graphics) asks this.
pub fn game_compact() -> bool {
    match query_param("shade").as_deref() {
        Some("full") => false,
        _ => firefox(),
    }
}

/// The room stays on the low tier (graphics-tiers.md: the forward renderer,
/// as the phone hosts draw it): everywhere but a GPU the browser names as
/// NVIDIA or AMD. It keeps the room smooth at full resolution on Apple and
/// integrated GPUs and in Firefox, which names none (Joep, 7 December 2026:
/// "smooth on all hardware, not too low res"; an M1 in Zen drew ~3200
/// lines). Games keep their own tier. `?graphics=high` (or `?tier=full`)
/// the full one.
fn room_stays_forward() -> bool {
    match query_param("tier").as_deref() {
        Some("full") => return false,
        Some("low") => return true,
        _ => {}
    }
    if crate::graphics::chosen() == Some(Level::High) { return false; }
    adapter() != Adapter::Discrete
}

/// Whether the room and the games that can be drawn on the low tier start on
/// it where they end up on the full one, which compiles meanwhile
/// ([`compile_behind`]): on an RTX 5070 Ti in Chrome the full tier's first
/// start took 13 s for the room and 18-36 s for Neon Siege and Neon Trails,
/// the low one's 3.4 s and 0.4-2 s (December 2026). Not in Firefox, which
/// compiles on the thread that draws. `?tier=full` or `?light_first=off`
/// waits for the full tier.
pub fn light_first() -> bool {
    if query_param("light_first").as_deref() == Some("off") || query_param("tier").as_deref() == Some("full") { return false; }
    prewarm() && !firefox() && !room_stays_forward()
}

/// The room's frames now draw on the low tier: for good
/// ([`room_stays_forward`]), or until its full lighting is compiled.
fn room_forward() -> bool {
    if IN_GAME.with(std::cell::Cell::get) { return false; }
    room_stays_forward() || (light_first() && room_shade_later() && ROOM_LIGHTING.get() != RoomLighting::FullActive)
}

/// The room in Firefox (and Zen) makes its pipelines only when it first
/// draws with them (wgpu::webgpu::set_lazy): it compiles one at a time on
/// the thread that paints, and the room's light tier uses a handful of the
/// ~50 a renderer can draw with (Joep's M1 in Zen: 56 s of 67 compiling,
/// every visit, 8 December 2026). A pipeline first used later (an item's
/// effect) compiles then, once. `?lazy=off|on`.
fn room_lazy() -> bool {
    if IN_GAME.with(std::cell::Cell::get) { return false; }
    match query_param("lazy").as_deref() {
        Some("off") => false,
        Some("on") => true,
        _ => firefox(),
    }
}

fn firefox() -> bool {
    web_sys::window().and_then(|w| w.navigator().user_agent().ok()).is_some_and(|ua| ua.contains("Firefox/"))
}

fn room_shade_later() -> bool {
    match query_param("shade").as_deref() {
        Some("compact") | Some("full") => false,
        _ => !web_sys::window().and_then(|w| w.navigator().user_agent().ok()).is_some_and(|ua| ua.contains("Firefox/")),
    }
}

fn windows() -> bool {
    web_sys::window().and_then(|w| w.navigator().user_agent().ok()).is_some_and(|ua| ua.contains("Windows"))
}

fn webkit() -> bool {
    web_sys::window().and_then(|w| w.navigator().user_agent().ok())
        .is_some_and(|ua| ua.contains("AppleWebKit") && !["Chrome", "Chromium", "Edg", "Android"].iter().any(|k| ua.contains(k)) || ua.contains("CriOS") || ua.contains("FxiOS") || ua.contains("EdgiOS"))
}

/// Where adaptive quality starts on a phone: about half of a 1080p panel.
const MOBILE_BASE_HEIGHT: u32 = 540;

/// The phone preset's lighting: no contact and reflection occlusion, traced
/// reflections, bloom or lens flare. GI stays: its volume is the only light
/// a character gets away from the lamps, which turned it pitch black in the
/// Game Room's dark corners (tablet playtest).
fn mobile_light(mut light: render::Lighting) -> render::Lighting {
    light.contact_occlusion = 0.0;
    light.reflection_occlusion = 0.0;
    light.traced_reflections = 0.0;
    light.bloom_boost = 0.0;
    light.lens_flare = 0.0;
    light
}

thread_local! {
    static CAPTURE: RefCell<Option<Box<dyn FnOnce([u32; 2], Vec<u8>)>>> = const { RefCell::new(None) };
}

/// Hand the frame this tick draws to `done` (size, RGBA8, top row first),
/// a little later. Asked from a tick (a game leaving for the room), it is
/// that game's last frame: the switch only happens on the next one.
pub fn capture_frame(done: Box<dyn FnOnce([u32; 2], Vec<u8>)>) {
    CAPTURE.with(|c| *c.borrow_mut() = Some(done));
}

/// A tap on a phone host's screen opening a page (Android only): a browser
/// host's players are at a computer, so nothing to do here.
pub fn tap_opens(_url: Option<&str>, _seconds: f32) {}

/// Whether [`capture_frame`] will answer (always, on a canvas).
pub fn can_capture() -> bool { true }

/// Copy `texture` (the canvas) to a buffer and read it when the GPU is done.
fn capture(gpu: &Gpu, texture: &wgpu::Texture, done: Box<dyn FnOnce([u32; 2], Vec<u8>)>) {
    if !texture.usage().contains(wgpu::TextureUsages::COPY_SRC) { return; }
    let (w, h) = (texture.width(), texture.height());
    let row = (w * 4).div_ceil(256) * 256;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("canvas capture"), size: u64::from(row) * u64::from(h), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.submit([enc.finish()]);
    let bgra = matches!(texture.format(), wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
    let mapped = buffer.clone();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
        if result.is_err() { return; }
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        {
            let Ok(data) = mapped.slice(..).get_mapped_range() else { return };
            for y in 0..h as usize { rgba.extend_from_slice(&data[y * row as usize..y * row as usize + w as usize * 4]); }
        }
        mapped.unmap();
        if bgra { for p in rgba.chunks_exact_mut(4) { p.swap(0, 2); } }
        for p in rgba.chunks_exact_mut(4) { p[3] = 255; }
        done([w, h], rgba);
    });
}

/// Replace the running game with `game` at the next frame, keeping the
/// canvas, the GPU device, the input devices and everything the engine has
/// compiled: a switch costs only the new game's scene upload.
pub fn switch(cfg: crate::Config, game: Box<dyn Game>) {
    resume(Parked::new(cfg, game), None);
}

/// A game set aside by [`switch_keeping`], with its scene still on the GPU:
/// [`resume`] puts it back on screen without uploading it again.
pub struct Parked {
    pub cfg: crate::Config,
    pub game: Box<dyn Game>,
    renderer: Option<Renderer>,
    plan: Option<Plan>,
}

impl Parked {
    /// A game that never ran here (its scene uploads on its first frame).
    pub fn new(cfg: crate::Config, game: Box<dyn Game>) -> Self { Parked { cfg, game, renderer: None, plan: None } }
}

/// What [`switch_keeping`] hands the replaced game to.
pub type Keep = Box<dyn FnOnce(Parked)>;

/// [`switch`], handing the replaced game to `keep` as it was (it gets no
/// ticks or frames there, its scene stays on the GPU) instead of dropping
/// it. A browser host keeps its lobby that way while a game runs, and a
/// paused game while the lobby is on screen, so either comes back at once
/// with [`resume`].
pub fn switch_keeping(cfg: crate::Config, game: Box<dyn Game>, keep: impl FnOnce(Parked) + 'static) {
    resume(Parked::new(cfg, game), Some(Box::new(keep)));
}

/// [`switch_keeping`] with `renderer` made ahead for `game` ([`draw_ahead`]):
/// its first frame on screen only draws.
pub fn switch_keeping_ahead(cfg: crate::Config, game: Box<dyn Game>, renderer: Option<Renderer>, keep: impl FnOnce(Parked) + 'static) {
    resume(Parked { cfg, game, renderer, plan: None }, Some(Box::new(keep)));
}

/// Present the exact preset the host prepared. A parked game keeps its plan
/// so that resuming it never changes the scene's content settings.
pub fn switch_planned(cfg: crate::Config, game: Box<dyn Game>, renderer: Option<Renderer>, plan: Plan, keep: Option<Keep>) {
    log(&format!("{}: {:?} ({}, {} seats, starting rung {})", plan.game, plan.level, plan.reason, plan.players, plan.start_rung));
    resume(Parked { cfg, game, renderer, plan: Some(plan) }, keep);
}

/// Draw `game` once off screen, and keep the renderer its frame uses (scene,
/// textures and buffers uploaded; pipelines from wgpu's memo once
/// [`prewarm_game`] compiled them). A host prepares the next game this
/// way while its room is on screen, then switches with
/// [`switch_planned`]. A game that shows its first scene
/// ([`Game::first_scene`]) gets the renderer made in slices, so the page
/// keeps drawing. `hooks(true)` puts the game's render hooks in place and
/// `hooks(false)` those of what the page draws.
pub async fn draw_ahead(game: &mut dyn Game, name: &str, hooks: impl Fn(bool)) -> Option<Renderer> {
    let gpu = gpu()?;
    let (size, split, t) = (DRAW_SIZE.get(), game.split(), Instant::now());
    let made = match game.first_scene() {
        Some((scene, light)) => Some(slowly(&gpu, |on| {
            render::frame::set_force_compact_shade(on && game_compact());
            render::startup_profile::force(on);
            hooks(on);
        }, async {
            let r = Renderer::slowly(&gpu, scene, &light, true).await;
            render::slowly::pause().await;
            r.warm_later_pipelines(&gpu);
            r
        }).await),
        None => None,
    };
    if made.is_some() { yield_to_browser().await; }
    let in_slices = made.is_some();
    hooks(true);
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut renderer = None;
    let t_frame = Instant::now();
    render::startup_profile::force(true);
    {
        let mut frame = Frame { gpu: &gpu, size, dt: 0.0, alpha: 0.0, split, scene_fps: 0.0, scene_worst_ms: 0.0, focused: true, hdr: None, stream_generated_textures: true, renderer: &mut renderer, made };
        render::frame::set_force_compact_shade(game_compact());
        if let Err(e) = game.draw(&mut frame) { log(&format!("{name}: frame ahead: {e}")); }
        render::frame::set_force_compact_shade(false);
    }
    render::startup_profile::force(false);
    if let Some(p) = renderer.as_ref().and_then(|r| r.startup_profile()) { log(&format!("{name}: renderer ahead {}", p.slowest(10))); }
    drop(scope.pop());
    if !in_slices && let Some(r) = &renderer { r.warm_later_pipelines(&gpu); }
    hooks(false);
    log(&format!("{name}: renderer made ahead in {:.0} ms, its frame {:.0} ms{}", t.elapsed().as_secs_f32() * 1000.0, t_frame.elapsed().as_secs_f32() * 1000.0, if renderer.is_some() { "" } else { " (none: its first frame makes it)" }));
    renderer
}

/// Bring a [`Parked`] game back on screen with its scene as it was, handing
/// the one it replaces to `keep` (when given) the same way.
pub fn resume(parked: Parked, keep: Option<Box<dyn FnOnce(Parked)>>) {
    next_presentation();
    NEXT.with(|n| *n.borrow_mut() = Some((parked, keep)));
}

/// Why the running game wants to leave ([`on_exit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Its own menu's Quit ([`Game::quit`]).
    Quit,
    /// Someone pressed and let go of Back (Select, Tab on the keyboard)
    /// without a chord: the game stays paused, as the host's Back does.
    Back,
    /// Back + RB: straight on to the next game.
    Next,
    /// Back + LB: the game played before this one.
    Previous,
    /// Back + Y, or F4: report a bug. The browser host screenshots the game
    /// ([`capture_frame`]), sends the report and returns false: the game
    /// plays on.
    ReportBug,
}

/// Call `f` when the running game quits or someone presses Back; a browser
/// host goes back to its lobby there (a [`switch`]) and returns true. When
/// it returns false (or without it) Back is the game's like any button and
/// a quit game keeps running.
thread_local! {
    static IN_GAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ROOM_LIGHTING: std::cell::Cell<RoomLighting> = const { std::cell::Cell::new(RoomLighting::Compact) };
    /// F4 went down: a game leaves to report a bug on its next tick, the room reads it with [`take_report_key`].
    static REPORT_KEY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// F4 was pressed in the room since the last call: report a bug there. In
/// a game F4 leaves it with [`Exit::ReportBug`] instead.
pub fn take_report_key() -> bool { REPORT_KEY.with(|r| r.replace(false)) }

thread_local! {
    static WANTS_STATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LAST_STATE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The pipeline log (render::pipeline_log, KERN_PIPELINE_LOG natively):
/// `window.warp.pipeline_log(true)` before the room or a game makes its
/// renderer records one JSON line per shader module and pipeline made on this
/// module (page or game worker); `pipeline_log_take()` returns them, one per
/// line, and empties the list; `pipeline_log_mark("game")` separates phases.
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn pipeline_log(on: bool) { render::pipeline_log::collect(on); }
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn pipeline_log_take() -> String { render::pipeline_log::take().join("\n") }
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn pipeline_log_mark(name: &str) { render::pipeline_log::mark(name); }

/// The quality slider (app::quality::Slider) from the page, for testing
/// and a settings screen: `window.warp.set_quality_slider("auto:85")`,
/// `"70"` (pinned) or `"auto"`. Returns false for text it does not read.
/// Like the pipeline log it is per module: call it on the one that renders.
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn set_quality_slider(value: &str) -> bool {
    crate::quality::Slider::parse(value).map(crate::quality::set_slider).is_some()
}
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn quality_slider() -> String { crate::quality::slider().to_string() }

/// Ask the running game for its next Game::state snapshot and take the previous
/// reply, if any. Poll the module which owns the canvas (page or game worker).
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn poll_game_state() -> Option<String> {
    WANTS_STATE.set(true);
    LAST_STATE.with(|reply| reply.borrow_mut().take())
}

pub(crate) fn sample_game_state(game: &dyn Game) {
    if WANTS_STATE.replace(false) {
        LAST_STATE.with(|reply| *reply.borrow_mut() = game.state());
    }
}

/// The host tells the shell whether a game (not its room) has the screen:
/// only then is Back the host's, read on release with its RB/LB chords
/// ([`crate::back_chord`]). In the room Back stays the room's.
/// A screen tap in the room (app::android::take_tap): a page has a mouse
/// and touches as pointers, so never.
pub fn take_tap() -> bool { false }

pub fn set_in_game(on: bool) { IN_GAME.with(|g| g.set(on)); }
/// Whether a game (not the room) is on screen ([`set_in_game`]).
pub fn in_game() -> bool { IN_GAME.with(std::cell::Cell::get) }
/// The room's renderer is made for good: its full lighting is in (or it
/// keeps the compact one). Until then a renderer made for another game
/// could set the global render hooks the room's next renderer reads.
pub fn room_lighting_settled() -> bool {
    // A forward-only room never schedules the FullActive transition.
    ROOM_LIGHTING.get() == RoomLighting::FullActive || !room_shade_later() || room_stays_forward() || !prewarm()
}

/// Opt-ins specific to an intentionally marked local playtest bundle.
pub fn local_playtest() -> bool {
    web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element())
        .is_some_and(|root| root.has_attribute("data-local-playtest"))
}

/// Wait for the actual first presentation before preparing the next title.
pub fn playing_steadily() -> bool {
    in_game() && GAME_SHOWN_AT.get().is_some() && !GAME_LOADING.get() && LAST_PROGRESS.with_borrow(|p| p.0.is_none())
        && COMPILING.get().is_none()
}

pub fn on_exit(f: impl FnMut(Exit) -> bool + 'static) { EXIT.with(|e| *e.borrow_mut() = Some(Box::new(f))); }

/// [`on_exit`] was called: the page has a lobby to go back to.
pub fn takes_back() -> bool { EXIT.with(|e| e.borrow().is_some()) }

fn exit(why: Exit) -> bool {
    EXIT.with(|e| match e.borrow_mut().as_mut() { Some(f) => f(why), None => false })
}

/// Call `f` with every connected device's input before each tick (the
/// lobby's and every game's), for the devices bound to each seat when the
/// running game binds none itself ([`Game::seats`]). A browser host joins a
/// pad that wakes up as a player there, and keeps each player on the same
/// pad from the room into the games.
/// Someone joined the party while a game runs: the game gets
/// [`crate::Game::join_player`] before its next tick. Only an immediate
/// join adds a player to the current controls order.
pub fn player_joins(name: &str, color: Option<[f32; 3]>) { JOINS.with(|j| j.borrow_mut().push((name.to_string(), color))); }

/// The player in controls order `seat` left the party while the game on
/// screen runs: it gets [`crate::Game::player_leaves`] before its next tick.
/// (A game parked behind the room: call it on the [`Parked`] game itself.)
pub fn player_leaves(seat: usize) { LEAVES.with(|l| l.borrow_mut().push(seat)); }

/// The host's players in controls order, with names and colours: the
/// running game gets [`crate::Game::players_named`] when they change, and
/// a game that comes on (loaded or resumed) gets them before its first tick.
pub fn set_players(players: Vec<(String, Option<[f32; 3]>)>) {
    NAMED.with(|n| {
        let mut n = n.borrow_mut();
        if n.1 != players { n.0 += 1; n.1 = players; }
    });
}

/// Apply queued joins and profile changes before routing the next tick's input.
pub(crate) fn sync_party(game: &mut dyn Game, named: &mut u64, title: &str) {
    for seat in LEAVES.with(|l| std::mem::take(&mut *l.borrow_mut())) {
        let gone = game.player_leaves(seat);
        log(&format!("{title}: seat {seat} left{}", if gone { "; the game goes on without them" } else { "; kept until the next round" }));
    }
    for (name, color) in JOINS.with(|j| std::mem::take(&mut *j.borrow_mut())) {
        let joined = game.join_player(Some(&name), color);
        log(&format!("{title}: {name} {}", joined.description()));
    }
    let profiles = NAMED.with(|n| {
        let n = n.borrow();
        (n.0 != *named).then(|| (n.0, n.1.clone()))
    });
    if let Some((version, players)) = profiles {
        *named = version;
        game.players_named(&players);
    }
}

/// Whether the running game takes a player who joins now.
pub fn game_takes_joins() -> bool { TAKES.with(|t| t.get()) }

pub fn on_devices(f: impl FnMut(&[(crate::Device, crate::Controls)]) -> Option<Vec<Vec<crate::Device>>> + 'static) {
    SEATS.with(|s| *s.borrow_mut() = Some(Box::new(f)));
}

/// Run `game` in the page's canvas `#warp` (or a new one) until the page
/// closes. Returns at once: the browser drives the frames.
pub fn run(cfg: crate::Config, game: Box<dyn Game>) {
    install_panic_hook();
    probe_refresh();
    // Again once the page has settled (the first probe ran beside the
    // room's loading): it can only raise the rate.
    {
        use wasm_bindgen::closure::Closure;
        let again = Closure::once_into_js(probe_refresh);
        if let Some(w) = web_sys::window() { let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(again.unchecked_ref(), 12_000); }
    }
    // `?split_shade=0|1|2`: the full shade pass as one kernel or split
    // (render's KERN_SPLIT_FULL_SHADE), to measure the cold compile.
    if let Some(mode) = query_param("split_shade").and_then(|m| m.parse::<u32>().ok()).filter(|m| *m <= 2) {
        render::frame::set_split_full_shade(mode);
        log(&format!("full shade pass: split mode {mode} (?split_shade)"));
    }
    let mut devices = Devices::new(cfg.keyboard);
    devices.pointer_enabled = cfg.pointer;
    let shell = Shell { cfg, game, devices, window: None, live: Rc::new(RefCell::new(None)), acc: 0.0, last: Instant::now(), frames: 0, started: Instant::now(), failed: false, announced: false, hidden_editor:None, switched: Some((next_presentation(), Instant::now())), exited: false, back: Default::default(), named: 0, times: Vec::new(), profiling: false, gpu_passes: Vec::new(), gpu_total: 0.0,
        render_height: query_param("render").and_then(|h| h.parse().ok()), native_cap: None, quality: None, mobile: mobile(), lock_seen: false, lock_asked: None, game_released: false, gesture: None, rest_drawn: None, hold: Hold::default(), trial: None,
        bench: crate::bench::Bench::from_query(query_param("bench").as_deref()) };
    if shell.mobile { log("phone preset: lower resolution, no bloom or contact occlusion (?quality=full turns it off)"); }
    // Safari (and every iOS browser: WebKit) cannot compile the trees'
    // compare-exchange shaders: the trees stay out there (render::gpu).
    // ?trees=0 leaves them out anywhere, ?trees=1 tries them anyway.
    let trees = query_param("trees");
    let why = if trees.as_deref() == Some("0") { Some("?trees=0") }
        else if trees.as_deref() == Some("1") { None }
        else if webkit() { Some("WebKit cannot compile their shaders") }
        // Chrome, Edge and Zen on Windows (D3D12): the second frame with
        // trees took 59 s and Windows reset the GPU ("A valid external
        // Instance reference no longer exists"; Sentry, 26 November 2026).
        else if windows() { Some("Windows browsers stall on their shaders") }
        else { None };
    if let Some(why) = why {
        render::gpu::cap_storage_buffers(10);
        log(&format!("no trees ({why}; ?trees=1 tries anyway)"));
    }
    match EventLoop::new() {
        Ok(events) => events.spawn_app(shell),
        Err(e) => log(&format!("event loop: {e}")),
    }
}

impl Shell {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let document = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
        let canvas = document.get_element_by_id("warp").and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
        let attributes = Window::default_attributes().with_title(self.cfg.title.clone());
        let attributes = match canvas {
            Some(c) => attributes.with_canvas(Some(c)),
            None => attributes.with_append(true),
        };
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| e.to_string())?);
        {
            use winit::platform::web::WindowExtWebSys;
            if let Some(c) = window.canvas() { log_lock_errors(&c); }
        }
        self.window = Some(window.clone());
        let live = self.live.clone();
        progress(Some(0.33), "Starting the graphics");
        wasm_bindgen_futures::spawn_local(async move {
            match setup(window.clone()).await {
                Ok(l) => {
                    log_pinned(&format!("GPU: {} ({:?}), {}x{}, {:?}", l.gpu.info.name, l.gpu.info.backend, l.config.width, l.config.height, l.config.format));
                    // Below the full renderer's limits it draws with its portable
                    // path (render::portable): terrain and sky only.
                    let limits = l.gpu.device.limits();
                    let (storage, textures) = (limits.max_storage_buffers_per_shader_stage, limits.max_sampled_textures_per_shader_stage);
                    let need = render::portable::full_sampled_textures();
                    let line = if render::portable::needed(&limits) {
                        let short = if textures < need { format!(" (the full renderer needs {need})") } else { String::new() };
                        progress(Some(0.34), &format!("This device's WebGPU offers {textures} textures per shader{short}, too few for the full renderer"));
                        format!("{storage} storage buffers, {textures} sampled textures per shader stage{short}: portable renderer (terrain and sky only)")
                    } else if storage < 16 { format!("{storage} storage buffers, {textures} sampled textures per shader stage: full renderer, no trees (they need 16 storage buffers)") }
                    else { format!("{storage} storage buffers, {textures} sampled textures per shader stage: full renderer") };
                    log_pinned(&line);
                    let glass = render::portable::glass_sampled_textures();
                    if !render::portable::needed(&limits) && textures < glass { log_pinned(&format!("no glass: transparent surfaces need {glass} sampled textures per stage")); }
                    // Firefox paints the page on the thread that compiles:
                    // its prewarm pipelines go one at a time with a painted
                    // frame between (`?serial=on|off` to try).
                    wgpu::webgpu::set_prewarm_serial(match query_param("serial").as_deref() { Some("on") => true, Some("off") => false, _ => firefox() });
                    GPU.with(|g| *g.borrow_mut() = Some(l.gpu.clone()));
                    *live.borrow_mut() = Some(l);
                    window.request_redraw();
                }
                Err(e) => { progress(Some(0.8), &format!("WebGPU could not start: {e}")); log(&format!("GPU setup failed: {e}")) }
            }
        });
        Ok(())
    }

    fn frame(&mut self) -> Result<(), String> {
        let now = Instant::now();
        let interval_ms = (now - self.last).as_secs_f64() * 1000.0;
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.game.tuning(&mut self.devices.tuning);
        let step = 1.0 / self.cfg.tick_hz;
        self.acc += dt;
        let mut steps = 0;
        let ms = |t: Instant| t.elapsed().as_secs_f32() * 1000.0;
        let mut live = self.live.borrow_mut();
        let Some(live) = live.as_mut() else { return Ok(()) };
        if let Some((next, keep)) = NEXT.with(|n| n.borrow_mut().take()) {
            let generation = PRESENTATION.with(|p| p.get());
            // The old game's scene goes with its renderer, kept or dropped;
            // a new game builds its own on its first draw, a resumed one
            // brings its renderer back.
            if next.renderer.is_none() { show_progress(Some(0.95), "Preparing graphics"); }
            let start_rung = next.plan.as_ref().map_or(0, |p| p.start_rung);
            let plan = QUALITY.with_borrow_mut(|s| s.switch(next.plan));
            GAME_LOADING.set(false);
            self.game.web_parked(true);
            let old = Parked {
                cfg: std::mem::replace(&mut self.cfg, next.cfg),
                game: std::mem::replace(&mut self.game, next.game),
                renderer: std::mem::replace(&mut live.renderer, next.renderer),
                plan,
            };
            if let Some(keep) = keep { keep(old); }
            self.game.web_parked(false);
            // Back may invalidate the game's very first GPU callback. Once
            // it is parked, that abandoned Play must not cover the room.
            if !in_game() && HOLD_AUDIO.get() {
                crate::load_report::cancel();
                cancel_audio_hold();
            }
            self.devices.keyboard_enabled = self.cfg.keyboard;
            self.devices.pointer_enabled = self.cfg.pointer;
            self.exited = false;
            self.profiling = false;
            self.back = Default::default();
            self.named = 0;
            self.acc = 0.0;
            self.switched = Some((generation, Instant::now()));
            self.hold.restart();
            self.trial = None;
            self.times.clear();
            if let Some(b) = &mut self.bench { b.restart(); }
            if let Some(q) = &mut self.quality {
                q.start_at(start_rung, now);
                q.set_target_fps(chase(self.game.quality_policy().target_fps), screen_hz(self.mobile));
            }
            if let Some(w) = &self.window {
                w.set_title(&self.cfg.title);
                // The next game (or the room) starts with a free, visible
                // mouse: a pointer the old game locked stays hidden otherwise.
                let _ = w.set_cursor_grab(CursorGrabMode::None);
                show_cursor(w, true);
            }
            self.devices.mouse_captured = false;
            self.devices.reset_mouse();
            self.game_released = false;
        }
        // The canvas takes its size from the page's layout, which can settle
        // after the device is made: follow it every frame.
        if let Some(w) = &self.window {
            let s = w.inner_size();
            let b = backing([s.width, s.height]);
            if s.width > 0 && s.height > 0 && b != [live.config.width, live.config.height] {
                [live.config.width, live.config.height] = b;
                live.surface.configure(&live.gpu.device, &live.config);
                log(&format!("canvas {}x{}", s.width, s.height));
            }
        }
        let size = [live.config.width, live.config.height];
        DRAW_SIZE.set(size);
        // The browser let go of the pointer lock itself (Escape, a switch to
        // the room, another tab): show the cursor again.
        // (The lock arrives a little after the request: only once seen.)
        let locked = self.devices.mouse_captured && web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.pointer_lock_element().is_some());
        if self.devices.mouse_captured && self.lock_seen && !locked {
            if let Some(w) = &self.window { let _ = w.set_cursor_grab(CursorGrabMode::None); show_cursor(w, true); }
            self.devices.mouse_captured = false;
            self.devices.reset_mouse();
        }
        if locked { self.lock_asked = None; }
        // Asked for and never granted (refused, or the click was not the
        // canvas's): not captured, so the next click asks again.
        if self.devices.mouse_captured && !locked && self.lock_asked.is_some_and(|t| t.elapsed().as_secs_f32() > 1.0) {
            if let Some(w) = &self.window { show_cursor(w, true); }
            self.devices.mouse_captured = false;
            self.devices.reset_mouse();
            self.lock_asked = None;
        }
        self.lock_seen = locked;
        // A crosshair for a game that aims with the mouse (Game::crosshair):
        // the browser draws it, never behind a slow frame.
        if let Some(w) = &self.window && !self.devices.mouse_captured {
            thread_local! { static CROSS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
            let on = self.game.crosshair();
            if CROSS.with(|h| h.replace(on)) != on { canvas_cursor(w, if on { "crosshair" } else { "" }); }
        }
        // The game wants the cursor (a menu, a card pick): let go of the lock.
        if self.devices.mouse_captured && self.game.mouse_capture() == Some(false) {
            if let Some(w) = &self.window { let _ = w.set_cursor_grab(CursorGrabMode::None); show_cursor(w, true); }
            self.devices.mouse_captured = false;
            self.devices.reset_mouse();
            self.game_released = true;
        }
        // And take it again once the game wants the mouse back, while the
        // click or key that closed the pick still counts as a gesture (the
        // browser allows no lock without one; then the next click takes it).
        if self.game_released && !self.devices.mouse_captured && self.lock_asked.is_none() && self.cfg.keyboard
            && self.game.mouse_capture() == Some(true) {
            self.game_released = false;
            if self.gesture.is_some_and(|t| t.elapsed().as_secs_f32() < 4.0) && let Some(w) = &self.window {
                log("pointer lock requested (the game wants the mouse back)");
                self.devices.reset_mouse();
                let ok = w.set_cursor_grab(CursorGrabMode::Locked).is_ok();
                show_cursor(w, !ok);
                self.devices.mouse_captured = ok;
                self.lock_asked = Some(Instant::now());
            }
        }
        self.devices.poll();
        let t_tick = Instant::now();
        // Behind the loading screen the match waits for its player. Back and
        // the page's own seats still work.
        let held = self.hold.holds(in_game(), GAME_SHOWN_AT.get().is_some(), self.game.shown_by_page());
        while self.acc >= step && steps < 6 {
            self.acc -= step;
            steps += 1;
            let pointer = self.devices.pointer();
            if pointer.moved || pointer.pressed || pointer.right_pressed || pointer.wheel != 0.0 { splitscreen_club::idle::heard(); }
            if !held { self.game.pointer(pointer, size); }
            self.devices.layout = self.game.key_layout();
            let mut devices = self.devices.device_controls(step);
            crate::input::heard(&devices);
            // Back is the host's: the game never sees it, nor RB/LB under it.
            // The room comes on Back's release, so Back + RB/LB go straight
            // on to another game ([`crate::back_chord`]).
            if !self.exited && takes_back() && IN_GAME.with(|g| g.get()) {
                let why = match self.back.step(&mut devices) {
                    Some(crate::back_chord::BackAction::Room) => Some(Exit::Back),
                    Some(crate::back_chord::BackAction::Next) => Some(Exit::Next),
                    Some(crate::back_chord::BackAction::Previous) => Some(Exit::Previous),
                    Some(crate::back_chord::BackAction::ReportBug) => Some(Exit::ReportBug),
                    Some(crate::back_chord::BackAction::Voice) => { toggle_voice(); None }
                    None => None,
                };
                let why = why.or_else(|| take_report_key().then_some(Exit::ReportBug));
                let why = why.or_else(|| (self.bench.is_none() && !self.game.shown_by_page() && splitscreen_club::idle::gone()).then(|| {
                    log(&format!("{}: nobody has played for {} minutes; back to the room", self.cfg.title, splitscreen_club::idle::quiet().as_secs() / 60));
                    Exit::Back
                }));
                if let Some(why) = why && exit(why) {
                    self.exited = true;
                    self.game.web_parked(true);
                    break;
                }
            }
            if !held { self.game.devices(&devices); }
            let page = SEATS.with(|s| s.borrow_mut().as_mut().and_then(|f| f(&devices)));
            sync_party(&mut *self.game, &mut self.named, &self.cfg.title);
            if held { continue; }
            let seats = self.game.seats().or(page);
            let controls = crate::input::route(&devices, seats.as_deref(), self.game.local_players());
            self.game.tick(&controls);
            if !self.exited && self.game.take_back() { self.exited = exit(Exit::Back); }
            if !self.exited && self.game.quit() { self.exited = exit(Exit::Quit); }
            if self.exited { self.game.web_parked(true); break; }
        }
        if steps == 6 { self.acc = 0.0; }
        sample_game_state(&*self.game);
        TAKES.with(|t| t.set(self.game.takes_joins()));
        // Under the curtain (a game loading for Play, Firefox): the room
        // ticks but is not drawn (see `curtain`).
        if curtain_covers() || (first_cover() && SHOWN.with(std::cell::Cell::get)) { return Ok(()); }
        let tick_ms = ms(t_tick);
        // Nobody plays: the last picture stays ([`crate::Game::rests`]).
        if self.bench.is_none() && !held && self.switched.is_none() && live.renderer.is_some() && self.game.rests(true, false) {
            if let Some(q) = &mut self.quality { q.idle(); }
            if self.rest_drawn.is_some_and(|t| t.elapsed() < crate::RESTING_DRAW_EVERY) { return Ok(()); }
            self.rest_drawn = Some(Instant::now());
        } else { self.rest_drawn = None; }
        let alpha = (self.acc / step).clamp(0.0, 1.0);
        let split = self.game.split();
        // The first scene upload blocks for seconds: show it first.
        let by_page = self.game.shown_by_page();
        if live.renderer.is_none() && !self.announced && !by_page {
            self.announced = true;
            progress(Some(0.35), "Preparing graphics");
            return Ok(());
        }
        // The page is going fullscreen: a scene upload now would block the
        // page while the window grows, leaving its new edges unpainted
        // (white) for seconds. Wait until the page says it has repainted.
        if live.renderer.is_none() && page_holds() { return Ok(()); }
        // Compile the new game's pipelines in parallel first (see `prewarm`).
        // A direct game may finish preparing while the room still has no
        // renderer. Do not spend the game's ready flag drawing that room.
        if live.renderer.is_none() && (!HOLD_AUDIO.get() || in_game()) && PREPARED.replace(false) {
            WARM.with(|w| *w.borrow_mut() = Warm::Idle);
        }
        // Only the page's first game (the room): a game may keep its own
        // "scene built" state and expect the renderer it made to stay
        // (Spellstorm: "no renderer" after a stand-in first frame).
        else if live.renderer.is_none() && self.frames == 0 && !in_game() && !by_page && prewarm() {
            let generation = PRESENTATION.with(|p| p.get());
            let state = WARM.with(|w| match &*w.borrow() { Warm::Idle => 0, Warm::Compiling(g) if *g == generation => 1, Warm::Ready(g, _) if *g == generation => 2, _ => 0 });
            if state == 0 {
                let t = Instant::now();
                wgpu::webgpu::set_prewarm(true); render::frame::set_pipelines_only(true);
                render::frame::set_force_compact_shade(room_compact());
                render::frame::set_force_forward(room_forward());
        wgpu::webgpu::set_lazy(room_lazy());
                let scope = live.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
                let mut stand_in = None;
                let mut frame = Frame { gpu: &live.gpu, size, dt, alpha, split, scene_fps: 0.0, scene_worst_ms: 0.0, focused: true, hdr: None, stream_generated_textures: true, renderer: &mut stand_in, made: None };
                let built = self.game.draw(&mut frame).map(|_| ());
                // Lazy only for the room's own renderer, made in that draw.
                wgpu::webgpu::set_lazy(false);
                // And what its renderer otherwise makes in a later frame
                // (shade without local lights, glass with motion): Sideways
                // from a link compiled shade, shade terrain and transparent
                // car surfaces again in its first real frame, 30 s more of
                // "Preparing graphics" in Firefox (Sentry, 30 November 2026).
                if let Some(r) = &stand_in { r.warm_later_pipelines(&live.gpu); }
                render::frame::set_force_compact_shade(false);
                drop(stand_in);
                drop(scope.pop());
                wgpu::webgpu::set_prewarm(false); render::frame::set_pipelines_only(false);
                let (all, n) = wgpu::webgpu::prewarm_take();
                let title = self.cfg.title.clone();
                log(&format!("{title}: {n} pipelines compiling in parallel (stand-in scene built in {:.0} ms{})", ms(t), built.err().map(|e| format!(", {e}")).unwrap_or_default()));
                WARM.with(|w| *w.borrow_mut() = Warm::Compiling(generation));
                let batch = count_compiles(&title, n as usize, 0.35);
                let t = Instant::now();
                let start = now_ms();
                // Every 5 s until done: which pipelines the browser is still
                // compiling (the stall report carries the log's last lines).
                let watch = title.clone();
                spawn(async move {
                    let t = Instant::now();
                    loop {
                        sleep(5000).await;
                        if !WARM.with(|w| matches!(*w.borrow(), Warm::Compiling(g) if g == generation)) { break; }
                        let pending = wgpu::webgpu::prewarm_pending();
                        if pending.is_empty() { break; }
                        log(&format!("{watch}: after {:.0} s still compiling {} of {n} pipelines: {}", t.elapsed().as_secs_f32(), pending.len(), pending.join(", ")));
                    }
                });
                spawn(async move {
                    let kept = wasm_bindgen_futures::JsFuture::from(all).await.unwrap_or(wasm_bindgen::JsValue::UNDEFINED);
                    drop(batch);
                    log(&format!("{title}: {n} pipelines compiled in {:.0} ms", t.elapsed().as_secs_f32() * 1000.0));
                    log_slowest_pipelines(&title, start);
                    WARM.with(|w| { let mut w = w.borrow_mut(); if matches!(*w, Warm::Compiling(g) if g == generation) { *w = Warm::Ready(generation, kept); } });
                });
                return Ok(());
            }
            if state == 1 { return Ok(()); }
        }
        // The room is up with the compact lighting: compile the full one in
        // the background (a stand-in scene, as above), then swap renderers.
        let lobby_has_renderer = !IN_GAME.get() && live.renderer.is_some();
        if lobby_has_renderer && ROOM_LIGHTING.get() == RoomLighting::Compact
            && room_shade_later() && !room_stays_forward() && prewarm() && room_steady()
        {
            ROOM_LIGHTING.set(RoomLighting::CompilingFull);
            let t = Instant::now();
            wgpu::webgpu::set_prewarm(true); render::frame::set_pipelines_only(true);
            render::frame::set_force_compact_shade(false);
            render::frame::set_force_forward(false);
            let scope = live.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let mut stand_in = None;
            let mut frame = Frame { gpu: &live.gpu, size, dt, alpha, split, scene_fps: 0.0, scene_worst_ms: 0.0, focused: true, hdr: None, stream_generated_textures: true, renderer: &mut stand_in, made: None };
            let built = self.game.draw(&mut frame).map(|_| ());
            if let Some(r) = &stand_in { r.warm_later_pipelines(&live.gpu); }
            drop(stand_in);
            drop(scope.pop());
            wgpu::webgpu::set_prewarm(false); render::frame::set_pipelines_only(false);
            let (all, n) = wgpu::webgpu::prewarm_take();
            let title = self.cfg.title.clone();
            log(&format!("{title}: full lighting compiling in the background, {n} pipelines (stand-in scene built in {:.0} ms{})", ms(t), built.err().map(|e| format!(", {e}")).unwrap_or_default()));
            let (t, start) = (Instant::now(), now_ms());
            spawn(async move {
                let _kept = wasm_bindgen_futures::JsFuture::from(all).await;
                log(&format!("{title}: full lighting compiled in {:.0} ms", t.elapsed().as_secs_f32() * 1000.0));
                log_slowest_pipelines(&title, start);
                ROOM_LIGHTING.set(ROOM_LIGHTING.get().compile_finished());
            });
        }
        // Compiled: the room makes its renderer again with it (the pipelines
        // come from wgpu's memo, no compile).
        if ROOM_LIGHTING.get().can_activate(lobby_has_renderer) {
            ROOM_LIGHTING.set(RoomLighting::FullActive);
            live.renderer = None;
            log(&format!("{}: full lighting", self.cfg.title));
        }
        let compact = room_compact();
        let forward = room_forward();
        render::frame::set_force_compact_shade(compact);
        render::frame::set_force_forward(forward);
        wgpu::webgpu::set_lazy(room_lazy());
        let fresh = live.renderer.is_none();
        let made = wgpu::webgpu::created();
        let memo_at = wgpu::webgpu::memo_hits();
        if fresh { let _ = wgpu::webgpu::made_labels(); }
        // The renderer's own sections (textures, buffers, pipelines) for the
        // log line below; a browser has no KERN_STARTUP_PROFILE.
        if fresh { render::startup_profile::force(true); }
        let t_draw = Instant::now();
        let mut frame = Frame { gpu: &live.gpu, size, dt, alpha, split, scene_fps: if dt > 0.0 { 1.0 / dt } else { 0.0 }, scene_worst_ms: dt * 1000.0, focused: true, hdr: None, stream_generated_textures: true, renderer: &mut live.renderer, made: None };
        let drawn = self.game.draw(&mut frame);
        // Lazy only for the room's own renderer, made in that draw.
        wgpu::webgpu::set_lazy(false);
        // Only the room's own renderer: a game's made ahead between frames
        // (warp::web::load_graphics) gets the full shade.
        render::frame::set_force_compact_shade(false);
        if drawn.is_err() || live.renderer.is_none() { self.hold.drew_nothing(); }
        let mut draw: Draw = drawn?;
        // As natively, the adaptive rung also drops contact occlusion and
        // bloom; a phone drops them (and GI) from the start.
        if let Some(q) = &self.quality {
            draw.light = q.apply_light(draw.light);
            if !q.rung().bloom { draw.light.bloom_boost = 0.0; }
        }
        if self.mobile { draw.light = mobile_light(draw.light); }
        // The touch stick, while a thumb is on it.
        if let Some((from, knob, r)) = self.devices.touch_stick(size) {
            let clip = [0.0, 0.0, size[0] as f32, size[1] as f32];
            draw.hud.circle(from, r, [1.0, 1.0, 1.0, 0.18], clip);
            draw.hud.circle(knob, r * 0.42, [1.0, 1.0, 1.0, 0.5], clip);
        }
        let Some(renderer) = live.renderer.as_ref() else {
            // A game the page shows itself (an HTML game's frame): on
            // screen now, no first frame of ours to wait for.
            if self.game.shown_by_page() && let Some((generation, at)) = self.switched.take() && PRESENTATION.with(|p| p.get()) == generation {
                on_screen();
                log(&format!("{}: shown by the page {:.0} ms after the switch", self.cfg.title, at.elapsed().as_secs_f32() * 1000.0));
            }
            return Ok(());
        };
        let draw_ms = ms(t_draw);
        // Behind the curtain, a renderer just made presents nothing until
        // the browser has compiled its pipelines: Firefox shows the page
        // only with every canvas frame, so a frame waiting on a compile
        // stopped the curtain too (Sideways: 30 s, 3 December 2026).
        if fresh && CURTAIN.get().is_some() {
            let generation = PRESENTATION.with(|p| p.get());
            COMPILING.set(Some(generation));
            let t = Instant::now();
            let title = self.cfg.title.clone();
            // A buffer mapped after the pipelines were asked for: the
            // browser answers it after them (Firefox handles its GPU
            // messages in order; its queue's work-done answered early).
            let probe = live.gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("curtain compile probe"), size: 4, usage: wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
            let kept = probe.clone();
            probe.slice(..).map_async(wgpu::MapMode::Read, move |_| {
                drop(kept);
                if COMPILING.get() == Some(generation) { COMPILING.set(None); }
                log(&format!("{title}: compiled behind the curtain in {:.0} ms", t.elapsed().as_secs_f32() * 1000.0));
            });
        }
        if COMPILING.get().is_some_and(|g| g == PRESENTATION.with(|p| p.get())) { return Ok(()); }
        let t_out = Instant::now();
        let texture = match live.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            other => {
                live.surface.configure(&live.gpu.device, &live.config);
                return Err(format!("canvas texture: {other:?}"));
            }
        };
        // Waiting for a free canvas image is the GPU's time, not the CPU's.
        let wait_ms = ms(t_out);
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(live.config.format.add_srgb_suffix()), ..Default::default() });
        let quality = self.quality.get_or_insert_with(|| crate::quality::AdaptiveQuality::new(chase(self.game.quality_policy().target_fps), screen_hz(self.mobile), Instant::now()).unwrap_or_else(|| unreachable!()));
        if quality.set_slider(crate::quality::slider()) { log(&format!("{}: quality slider moved, {}", self.cfg.title, quality.label())); }
        // The refresh rate just became known: chase what the screen can show.
        if REFRESH.with(|r| { let (hz, used) = r.get(); r.set((hz, true)); hz.is_some() && !used }) { quality.set_target_fps(chase(self.game.quality_policy().target_fps), screen_hz(self.mobile)); }
        // As natively: a large canvas starts from 1440 lines, 0 is native,
        // and the controller scales down from there.
        // A phone starts lower (`?render=H` is its start, not a fixed cap).
        let base = |game: Option<u32>| match (self.mobile, game) {
            (true, _) => self.render_height.unwrap_or(MOBILE_BASE_HEIGHT).min(game.filter(|h| *h > 0).unwrap_or(u32::MAX)).min(size[1]),
            // Native, up to 4K's lines: a Retina canvas (an M1's 3212 lines)
            // costs twice 4K and shows no more on a laptop screen.
            (false, Some(0)) => size[1].min(NATIVE_MAX).min(self.native_cap.unwrap_or(u32::MAX)),
            (false, Some(h)) => h,
            (false, None) => size[1].min(ADAPTIVE_BASE_HEIGHT),
        };
        let height = match self.render_height.filter(|_| !self.mobile) {
            Some(h) => Some(h),
            None => Some(quality.render_height(base(self.cfg.max_render_height))).filter(|h| *h < size[1]),
        };
        let benching = self.bench.as_mut().and_then(|b| b.height(size));
        let height = match benching { Some(h) => Some(h).filter(|h| *h < size[1]), None => height };
        live.out.draw(&live.gpu, renderer, &draw, size, split, &view, height)?;
        if let Some(done) = CAPTURE.with(|c| c.borrow_mut().take()) { capture(&live.gpu, &texture.texture, done); }
        live.gpu.queue.present(texture);
        splitscreen_club::perf::frame(size);
        self.frames += 1;
        // Where "Preparing graphics" goes: the scene built on this thread,
        // then the browser compiling what it asked for (first frame below).
        if fresh && live.renderer.is_some() {
            let now = wgpu::webgpu::created();
            log(&format!("{}: scene built here in {:.0} ms, drawn in {:.0} ms more; {} shader modules, {} render + {} compute pipelines asked of the browser ({:.0} ms in those calls), {} reused",
                self.cfg.title, draw_ms, ms(t_out), now.modules - made.modules, now.render - made.render, now.compute - made.compute, now.call_ms - made.call_ms, wgpu::webgpu::memo_hits() - memo_at));
            let labels = wgpu::webgpu::made_labels();
            if !labels.is_empty() && labels.len() <= 12 { log(&format!("{}: made in its first frame: {}", self.cfg.title, labels.join(", "))); }
            if let Some(p) = live.renderer.as_ref().and_then(|r| r.startup_profile()) { log(&format!("{}: renderer {}", self.cfg.title, p.slowest(8))); }
            // render's own line is an eprintln!, which a page never shows.
            let tier = render::graphics_tier();
            if !tier.is_empty() { log(&format!("{}: graphics tier {tier}", self.cfg.title)); }
        }
        if fresh { render::startup_profile::force(false); }
        // The real pipelines are made: the compiled ones can go.
        if fresh && live.renderer.is_some() { WARM.with(|w| *w.borrow_mut() = Warm::Idle); }
        if !IN_GAME.with(std::cell::Cell::get) && !fresh { room_calm(f64::from(dt) * 1000.0); }
        if self.switched.is_none() && benching.is_none() && (self.render_height.is_none() || self.mobile) {
            let policy = self.game.quality_policy();
            quality.resolution_only = policy.resolution_only;
            // Starting the clock when Play was pressed would count shader
            // compilation as warm-up. Time it from the first GPU completion.
            let settling = in_game() && GAME_SHOWN_AT.get().is_none_or(|t| t.elapsed().as_secs_f32() < 8.0);
            let busy = fresh || !room_shown() || settling || GAME_LOADING.get() || MUTED.get() > 0
                || LAST_PROGRESS.with_borrow(|p| p.0.is_some()) || COMPILING.get().is_some()
                || ROOM_LIGHTING.get() == RoomLighting::CompilingFull
                || web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden());
            observe_quality(f64::from(dt) * 1000.0, quality, busy || policy.fixed, !compact && !forward);
            if busy { quality.idle(); }
            // The room kept the refresh at full resolution (room_headroom):
            // a later slow spell there is the browser (a vsync missed, a tab,
            // a load), not the GPU, and a smaller picture would not help. On
            // an M1 Pro in Zen it drew every 8 ms with 3 ms of CPU, yet fell
            // from 1432 to 1054 lines chasing 120 Hz (8 December).
            // Until it has answered (its first seconds), the room also stays
            // on top: its first frames make pipelines and settle, and it
            // dipped to 1206 lines before climbing back.
            let measuring = room_headroom().is_none() && !self.mobile && self.started.elapsed().as_secs_f32() < 8.0;
            let hold = !IN_GAME.with(std::cell::Cell::get) && (room_headroom() == Some(true) || measuring) && quality.level() == 0;
            if !hold && !busy && quality.frame(f64::from(dt) * 1000.0, Instant::now()) {
                let next = quality.render_height(base(self.cfg.max_render_height));
                log(&format!("{}: 3D view now {} lines high (chasing {:.0} fps)", self.cfg.title, next.min(size[1]), quality.target_fps()));
            }
            // As natively: resolution is spent and frames still miss badly,
            // so the game cuts content (Growing Guns: a cheaper profile next round).
            if !busy && quality.content_too_heavy(Instant::now()) {
                log(&format!("{}: content too heavy at {}", self.cfg.title, quality.label()));
                // Native resolution was asked for, and it doesn't fit: start
                // a quarter lower, down to 720 lines, before cutting content.
                let native = self.cfg.max_render_height == Some(0) && !self.mobile;
                let from = self.native_cap.unwrap_or(size[1]).min(size[1]);
                if native && from > NATIVE_FLOOR {
                    let cap = ((from as f32 * 0.75) as u32 & !1).max(NATIVE_FLOOR);
                    self.native_cap = Some(cap);
                    log(&format!("{}: native {} lines too heavy here; starting from {} now", self.cfg.title, from, cap));
                } else {
                    self.game.content_too_heavy();
                }
            }
        }
        if self.switched.is_none() && let Some(b) = &mut self.bench {
            // No GPU timestamps on wasm32: the fit uses frame times.
            let sample = crate::bench::Sample { frame_ms: dt * 1000.0, cpu_ms: tick_ms + draw_ms + (ms(t_out) - wait_ms).max(0.0), wait_ms, gpu_ms: None };
            let about = crate::bench::About { game: self.cfg.title.clone(), gpu: live.gpu.info.name.clone(), platform: "browser", tier: query_param("tier").unwrap_or_else(|| if self.mobile { "medium" } else { "high" }.into()), players: self.game.local_players(), memory_mb: memory_mb() };
            if let Some(line) = b.frame(sample, size, &about) { log(&line); }
        }
        // `?gputime=on`: GPU pass times (where the browser gives timestamps).
        if live.gpu.features.contains(wgpu::Features::TIMESTAMP_QUERY) && let Some(renderer) = live.renderer.as_ref() {
            if !self.profiling { self.profiling = renderer.set_async_gpu_profiling(&live.gpu, true).is_ok(); }
            if let Some(sample) = renderer.drain_gpu_profiles(&live.gpu).samples.pop() { self.gpu_passes = sample.gpu_ms; self.gpu_total = sample.covered_union_ms; }
        }
        if self.switched.is_none() && stats(&mut self.times, &self.cfg.title, [dt * 1000.0, tick_ms, draw_ms, ms(t_out)]) && self.profiling {
            let mut passes = self.gpu_passes.clone();
            passes.sort_by(|a, b| b.1.total_cmp(&a.1));
            let top: Vec<String> = passes.iter().take(10).map(|(n, ms)| format!("{n} {ms:.1}")).collect();
            log(&format!("{}: GPU {:.1} ms at {}x{} out, 3D {} lines [tier {}]: {}", self.cfg.title, self.gpu_total, size[0], size[1], height.unwrap_or(size[1]), render::graphics_tier(), top.join(", ")));
        }
        // A 1x1 canvas can precede the first layout. Ready means the actual
        // scene reached the GPU, including cold driver compilation and the
        // final color submission. Later frames never wait for this callback.
        if size[0] > 1 && size[1] > 1 && let Some((generation, at)) = self.switched.take() {
            let title = self.cfg.title.clone();
            let submitted = Instant::now();
            // The first frame's GPU work (shaders compiling, in Firefox one
            // at a time): the card counts the seconds instead of standing still.
            let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let ticking = done.clone();
            spawn(async move {
                loop {
                    sleep(500).await;
                    if ticking.load(std::sync::atomic::Ordering::Relaxed) || PRESENTATION.with(|p| p.get()) != generation { break; }
                    let s = submitted.elapsed().as_secs();
                    if s >= 1 { update_progress(Some(0.95), &format!("Drawing first frame · {s}s")); }
                }
            });
            let trial = in_game() && QUALITY.with_borrow(|s| s.active().is_some_and(|p| p.trial)) && self.game.probe_scene().is_some();
            live.gpu.queue.on_submitted_work_done(move || {
                done.store(true, std::sync::atomic::Ordering::Relaxed);
                if PRESENTATION.with(|p| p.get()) == generation {
                    if trial { TRIAL_READY.set(Some((generation, at))); return; }
                    on_screen();
                    log(&format!("{title}: first frame completed in {:.0} ms ({:.0} ms of it the GPU, compiling and drawing, after the submit)", at.elapsed().as_secs_f32() * 1000.0, submitted.elapsed().as_secs_f32() * 1000.0));
                }
            });
        }
        if let Some((generation, at)) = TRIAL_READY.take() && PRESENTATION.with(|p| p.get()) == generation {
            update_progress(Some(0.97), "Choosing the graphics for this device");
            log(&format!("{}: drawn after {:.0} ms, timing the full scene", self.cfg.title, at.elapsed().as_secs_f32() * 1000.0));
            self.trial = Some((generation, at, Trial::default()));
        } else if let Some((generation, at, trial)) = &mut self.trial && let Some(ms) = trial.frame(interval_ms) {
            let (generation, at, frames) = (*generation, *at, trial.frames());
            self.trial = None;
            let h = height.unwrap_or(size[1]);
            let result = crate::ProbeResult { key: 1, frames, gpu_ms_median: ms, gpu_ms_p90: ms,
                render_size: [(size[0] as u64 * h as u64 / size[1].max(1) as u64) as u32, h], output_size: size,
                target_fps: 60.0, adapter: live.gpu.info.name.clone() };
            log(&format!("{}: the full scene takes {ms:.1} ms a frame here ({} lines, {frames} frames)", self.cfg.title, h));
            self.game.probed(result);
            // Nothing when the game already said it does not fit.
            QUALITY.with_borrow_mut(|s| s.trial_done(true));
            // The next frame, with a new scene or the same one, is the
            // picture the player gets.
            self.switched = Some((generation, at));
        }
        if self.frames <= 4 || self.frames.is_power_of_two() && self.frames >= 64 {
            log(&format!("frame {} after {:.1} s, wasm memory {} MB", self.frames, self.started.elapsed().as_secs_f32(), memory_mb()));
            // GPU objects made since the last line: steady frames should make none.
            if self.frames >= 128 {
                let made = wgpu::webgpu::allocations_take();
                if !made.is_empty() {
                    let total: u64 = made.iter().map(|m| m.2).sum();
                    let top: Vec<String> = made.iter().take(6).map(|(l, n, b)| format!("{l} x{n} {:.1} MB", *b as f64 / 1e6)).collect();
                    log(&format!("GPU objects made since the last frame line: {:.1} MB, {}", total as f64 / 1e6, top.join(", ")));
                }
            }
        }
        Ok(())
    }

    /// A pointer position in the window's device pixels, in the canvas's
    /// backing pixels (smaller when [`backing`] capped it).
    fn to_backing(&self, p: [f32; 2]) -> [f32; 2] {
        let Some(w) = &self.window else { return p };
        let s = w.inner_size();
        let Some(l) = self.live.try_borrow().ok() else { return p };
        let Some(l) = l.as_ref() else { return p };
        if s.width == 0 || s.height == 0 { return p; }
        [p[0] * l.config.width as f32 / s.width as f32, p[1] * l.config.height as f32 / s.height as f32]
    }

    fn capture_mouse(&mut self, on: bool) {
        let Some(w) = &self.window else { return };
        self.devices.reset_mouse();
        if on {
            // Asked for from the click's MouseInput, still inside its gesture.
            // The browser may refuse (no gesture, Esc a moment ago): then the
            // lock never arrives and the frame loop counts it as not captured.
            log("pointer lock requested");
            let ok = w.set_cursor_grab(CursorGrabMode::Locked).is_ok();
            show_cursor(w, !ok);
            self.devices.mouse_captured = ok;
            self.lock_asked = Some(Instant::now());
        } else {
            let _ = w.set_cursor_grab(CursorGrabMode::None);
            show_cursor(w, true);
            self.devices.mouse_captured = false;
        }
    }
}

/// Every 300 frames, log the frame times: the interval between frames
/// (what players see), and the page thread's ticks, the game's draw and
/// the engine's encode and submit. An interval well above their sum is
/// the GPU (or vsync); `?render=720` shows which.
fn stats(times: &mut Vec<[f32; 4]>, title: &str, sample: [f32; 4]) -> bool {
    times.push(sample);
    if times.len() < 300 { return false; }
    let pick = |k: usize, q: f32| {
        let mut v: Vec<f32> = times.iter().map(|t| t[k]).collect();
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f32 * q) as usize]
    };
    log(&format!("{}: frame every {:.1} ms (p95 {:.1}); page thread ticks {:.1}, draw {:.1}, encode {:.1} ms (medians)",
        title, pick(0, 0.5), pick(0, 0.95), pick(1, 0.5), pick(2, 0.5), pick(3, 0.5)));
    times.clear();
    true
}


/// A canvas taller than this starts its 3D view here (as natively).
const ADAPTIVE_BASE_HEIGHT: u32 = 1440;
/// The lowest height a native-resolution game (the lobby) is lowered to
/// when its screen is too big for the GPU.
const NATIVE_FLOOR: u32 = 720;
/// The most lines a native-resolution game (the lobby) renders in the browser.
const NATIVE_MAX: u32 = 2160;

/// The most pixels the page's canvas holds: 4K's. A Retina 6K screen in
/// fullscreen gives a 6016x3384 canvas (20 Mpx); the upscale, HUD and
/// present ran at that size every frame however small the 3D view (Spellstorm
/// 28 ms a frame on an M1 Pro, 8 December). The page's CSS stretches the
/// canvas; it looks the same from a sofa.
const CANVAS_MAX_PIXELS: f64 = 3840.0 * 2160.0;

/// The canvas's backing size for a layout of `size` device pixels.
fn backing(size: [u32; 2]) -> [u32; 2] {
    let [w, h] = size.map(f64::from);
    if w * h <= CANVAS_MAX_PIXELS { return size; }
    let k = (CANVAS_MAX_PIXELS / (w * h)).sqrt();
    [((w * k) as u32).max(1), ((h * k) as u32).max(1)]
}

async fn setup(window: Arc<Window>) -> Result<Live, String> {
    let instance = render::gpu::instance();
    let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
    let size = window.inner_size();
    // `?shader_salt=N`: entry points renamed, so the browser compiles every
    // shader cold (measuring the first visit after a release).
    // `?memo=off`: every equal shader and pipeline made again (wgpu's memo).
    if query_param("memo").as_deref() == Some("off") { wgpu::webgpu::set_memo(false); log("memo=off: equal shaders and pipelines are made again"); }
    if let Some(n) = query_param("shader_salt").and_then(|v| v.parse::<u32>().ok()) {
        wgpu::webgpu::set_shader_salt(n);
        log(&format!("shader_salt={n} applied: entry points renamed (shade -> shade_ws{n})"));
    }
    let [bw, bh] = backing([size.width.max(1), size.height.max(1)]);
    if query_param("gputime").as_deref() == Some("on") { render::gpu::set_web_timestamps(true); }
    let (gpu, mut config, _adapter) = Gpu::for_surface_async(&instance, &surface, bw, bh).await?;
    crate::machine::describe(&gpu.info.name);
    // The canvas can be copied from ([`capture_frame`]).
    config.usage |= wgpu::TextureUsages::COPY_SRC;
    surface.configure(&gpu.device, &config);
    // After a device loss every call fails with "is lost", and after one
    // failed creation every use of the object fails "due to a previous
    // error": the first error is pinned in the log, the follow-ups only
    // counted, so the cause stays readable.
    let first = std::sync::atomic::AtomicBool::new(false);
    let lost_said = std::sync::atomic::AtomicBool::new(false);
    let follow_ups = std::sync::atomic::AtomicU32::new(0);
    gpu.device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        use std::sync::atomic::Ordering::Relaxed;
        let internal = matches!(error, wgpu::Error::Internal { .. });
        let text = if internal { format!("internal: {error}") } else { error.to_string() };
        // The browser could not build something (a shader, a pipeline):
        // the page says so (`window.warpGpuProblem`), the room may stay dark.
        if internal && let Some(window) = web_sys::window()
            && let Ok(f) = js_sys::Reflect::get(&window, &"warpGpuProblem".into())
            && let Some(f) = f.dyn_ref::<js_sys::Function>() {
            let _ = f.call1(&wasm_bindgen::JsValue::NULL, &text.clone().into());
        }
        if text.contains("] is lost") && lost_said.swap(true, Relaxed) { return; }
        if text.contains("previous error") || (text.contains(" is invalid") && first.load(Relaxed)) {
            let n = follow_ups.fetch_add(1, Relaxed) + 1;
            web_sys::console::log_1(&format!("GPU error: {text}").into());
            if n == 1 || n.is_power_of_two() { log(&format!("{n} GPU errors follow from the first")); }
            return;
        }
        if first.swap(true, Relaxed) { log(&format!("GPU error: {text}")) } else {
            log_pinned(&format!("First GPU error: {text}"));
            // Internal errors reach the reporter through warpGpuProblem.
            if !internal { report("gpu-error", &text); }
        }
    }));
    gpu.device.set_device_lost_callback(|reason, message| {
        let error = format!("GPU device lost ({reason:?}): {message}");
        log_pinned(&error);
        if !matches!(reason, wgpu::DeviceLostReason::Destroyed) { report("device-lost", &error); }
        stopped(&error);
    });
    let out = Output::new(&gpu, config.format.add_srgb_suffix())?;
    Ok(Live { surface, config, gpu, out, renderer: None })
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() { return; }
        if let Err(e) = self.open(event_loop) { log(&format!("canvas: {e}")); }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event { self.devices.mouse_motion(delta.0, delta.1); }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized(size) => {
                if let Some(l) = self.live.borrow_mut().as_mut() {
                    [l.config.width, l.config.height] = backing([size.width.max(1), size.height.max(1)]);
                    l.surface.configure(&l.gpu.device, &l.config);
                }
            }
            WindowEvent::Focused(false) => { self.capture_mouse(false); self.devices.cursor(None); }
            WindowEvent::CursorMoved { position, .. } => { let p = self.to_backing([position.x as f32, position.y as f32]); self.devices.cursor(Some(p)) }
            WindowEvent::CursorLeft { .. } => self.devices.cursor(None),
            WindowEvent::Touch(t) => {
                let size = self.live.borrow().as_ref().map_or([1, 1], |l| [l.config.width, l.config.height]);
                let p = self.to_backing([t.location.x as f32, t.location.y as f32]);
                self.devices.touch(t.id, t.phase, p, size);
            }
            WindowEvent::MouseWheel { delta, .. } => self.devices.wheel(match delta {
                winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
            }),
            WindowEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Pressed { self.gesture = Some(Instant::now()); }
                // A page locks the pointer only on a click: one click captures
                // for a game that wants the mouse now (Some(true)) or leaves it
                // to the player (None).
                if button == MouseButton::Left && state == ElementState::Pressed && !self.devices.mouse_captured && self.cfg.keyboard && self.game.mouse_capture() != Some(false) {
                    self.capture_mouse(true);
                    return;
                }
                self.devices.mouse_button(button, state);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed && !matches!(event.physical_key, PhysicalKey::Code(KeyCode::Escape)) { self.gesture = Some(Instant::now()); }
                let PhysicalKey::Code(code) = event.physical_key else { return };
                use KeyCode::*;
                if code == F1 {
                    if event.state == ElementState::Pressed && !event.repeat {
                        let open = self.hidden_editor.take().unwrap_or_else(|| { self.hidden_editor=Some(self.game.editor_windows_open()); false });
                        self.game.set_editor_windows_open(open);
                        if open { self.capture_mouse(false); }
                    }
                    return;
                }
                if let Some(n) = [F5,F6,F7,F8,F9,F10,F11,F12].iter().position(|&k| k == code) {
                    if event.state == ElementState::Pressed && !event.repeat { self.hidden_editor=None; self.game.function_key(n as u8 + 5); }
                    return;
                }
                // F4 reports a bug, from a game or the room (as Back + Y does).
                // A game leaves on its next tick, so its screenshot is its own frame.
                if code == F4 && takes_back() {
                    if event.state == ElementState::Pressed && !event.repeat { REPORT_KEY.with(|r| r.set(true)); }
                    return;
                }
                if code == Escape && event.state == ElementState::Pressed && !event.repeat {
                    if !self.game.escape() { self.capture_mouse(false); }
                    return;
                }
                // Text entry (as the desktop shell, lib.rs): while the game
                // has a field focused, typed text and editing keys go to it
                // instead of the controls.
                if self.game.text_input() && event.state == ElementState::Pressed {
                    use crate::TextEvent as T;
                    let ev = match code {
                        Enter | NumpadEnter if !event.repeat => Some(T::Enter),
                        Backspace => Some(T::Backspace),
                        Delete => Some(T::Delete),
                        ArrowLeft => Some(T::Left),
                        ArrowRight => Some(T::Right),
                        Home => Some(T::Home),
                        End => Some(T::End),
                        ArrowUp | ArrowDown | Tab => None,
                        _ => {
                            if let Some(t) = event.text.as_ref().filter(|t| t.chars().any(|c| !c.is_control())) { self.game.text(T::Insert(t.to_string())); }
                            return;
                        }
                    };
                    if let Some(ev) = ev { self.game.text(ev); return; }
                }
                self.devices.layout = self.game.key_layout();
                self.devices.key(code, event.state, event.repeat);
            }
            WindowEvent::RedrawRequested => {
                if self.failed { return; }
                if self.game.screen() == Screen::Hidden { return; }
                if let Err(e) = self.frame() {
                    stopped(&format!("Stopped: {e}"));
                    log(&format!("frame error: {e}"));
                    self.failed = true;
                    return;
                }
                if let Some(w) = &self.window { w.request_redraw(); }
            }
            _ => {}
        }
    }
}

/// Show or hide the pointer over the canvas by its CSS, not through winit:
/// winit's `set_cursor_visible` borrows the canvas mutably, and its resize
/// observer holds that canvas borrowed while it hands us events (a
/// fullscreen toggle, then a key or a blur in the same run), which panicked
/// with "RefCell already borrowed".
fn show_cursor(w: &winit::window::Window, visible: bool) {
    canvas_cursor(w, if visible { "" } else { "none" });
}

/// The canvas's CSS cursor ("" the page's own).
fn canvas_cursor(w: &winit::window::Window, cursor: &str) {
    use winit::platform::web::WindowExtWebSys;
    let Some(c) = w.canvas() else { return };
    let Ok(style) = js_sys::Reflect::get(&c, &"style".into()) else { return };
    let _ = js_sys::Reflect::set(&style, &"cursor".into(), &cursor.into());
}
