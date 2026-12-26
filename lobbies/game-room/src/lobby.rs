//! The lobby's logic (main.gd): the party snapshot onto the platformer
//! world, controller frames into player input, the stations, the Start
//! menu, toasts, and the host commands they send. Drawing stays in live.rs
//! and hud.rs.

use crate::godot::Color;
use crate::host::{get, s, Station};
use crate::live::{Lobby, Profile};
use game_room_sim::world::{self, BTN_A, BTN_B, BTN_DOWN, BTN_LEFT, BTN_LB, BTN_RB, BTN_RIGHT, BTN_RT, BTN_START, BTN_UP, BTN_X, BTN_Y};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub const AMBER: Color = crate::room::AMBER;
pub const VIOLET: Color = crate::room::VIOLET;
pub const GREEN: Color = crate::room::GREEN;
pub const PINK: Color = crate::room::PINK;
pub const TEXT: Color = crate::room::TEXT;
pub const DIM: Color = crate::room::DIM;

/// A player without a controller leaves after this long.
pub const LOST_SECONDS: f32 = 30.0;
/// How long Y is held at a door to swap profiles.
pub const HOLD_SECONDS: f32 = 0.8;
/// X held at the jukebox, the stick all the way over: from both in full to
/// music only.
const CROSSFADE_SECONDS: f32 = 2.0;

/// The jukebox crossfade while someone moves it.
#[derive(Default)]
pub(crate) struct Crossfade {
    /// Who holds X at the jukebox.
    by: Option<String>,
    /// Their stick, left to right.
    stick: f32,
    /// Their stick does not walk until it is back in the middle.
    still: HashSet<String>,
    /// The games' volume, 0 to 100, ahead of the host's echo.
    volume: f32,
    sent: u8,
    /// The prompt shows the balance until then.
    until: f32,
}

impl Crossfade {
    pub(crate) fn shown(&self, time: f32) -> Option<f32> { (time < self.until).then_some(self.volume) }
}

/// One player's open Start menu.
#[derive(Clone, Debug, Default)]
pub struct Menu { pub index: usize, pub confirm: bool, pub page: String, stick: bool, stick_x: bool }

#[derive(Clone, Debug)]
pub struct MenuItem { pub label: String, pub action: String, pub player: String, pub name: String, pub lobby: String, pub title: String, pub current: bool }

impl MenuItem {
    fn new(label: &str, action: &str) -> Self {
        Self { label: label.into(), action: action.into(), player: String::new(), name: String::new(), lobby: String::new(), title: String::new(), current: false }
    }
}

/// How long an open beta is played before the table is asked about it.
pub const BETA_PLAY: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Clone, Debug)]
pub struct Toast { pub text: String, pub color: Color, pub until: f32 }

/// What came back from the host's web port on a worker thread.
pub enum Web { Links(Value), PickupRefused(String) }

pub(crate) fn monotonic() -> f64 {
    static START: std::sync::OnceLock<web_time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(web_time::Instant::now).elapsed().as_secs_f64()
}

impl Profile {
    pub fn from_player(p: &Value) -> Self {
        Self { id: get(p, "id", ""), name: get(p, "name", "Player"), color: get(p, "color", ""), skin: get(p, "skin_color", ""),
            avatar: get(p, "avatar", ""), couch: p.get("couch").and_then(Value::as_f64).map(|c| c as i64) }
    }
}

/// Whether a controller token is a keyboard: the browser host's
/// `web:keyboard` (and its halves) or the Windows host's `local:keyboard`.
pub(crate) fn is_keyboard(token: &str) -> bool { token.contains(":keyboard") }

impl Lobby {
    pub fn profile(&self, id: &str) -> Option<&Profile> { self.profiles.iter().find(|p| p.id == id) }

    pub fn name(&self, id: &str) -> String { self.profile(id).map_or_else(|| "Player".into(), |p| p.name.clone()) }

    pub fn toast(&mut self, message: impl Into<String>, color: Color) {
        let text = message.into();
        // A reconnect loop repeats the same refusal; keep one, refreshed.
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast { text, color, until: self.time + 3.5 });
        if self.toasts.len() > 3 { self.toasts.remove(0); }
    }

    /// A toast that stays `seconds`.
    pub fn toast_for(&mut self, message: impl Into<String>, color: Color, seconds: f32) {
        self.toast(message, color);
        if let Some(t) = self.toasts.last_mut() { t.until = self.time + seconds; }
    }

    /// Back in the room after an open beta (gamenight.json "beta") played
    /// a minute or more: a notice asks the table for feedback in the app,
    /// and whoever has no phone in the room yet to scan the room's code.
    /// The same on every host: it reads only the party (Joep, 30 November
    /// 2026: in the lobby, no browser-only panel and no QR of its own).
    pub(crate) fn watch_beta(&mut self) {
        let party = &self.host.party;
        let session = &party["active_session"];
        let active = if session.is_object() { get(session, "game", "") } else { String::new() };
        let running = !active.is_empty() && session["phase"] != "paused";
        let warm = if party["warm_session"].is_object() { get(&party["warm_session"], "game", "") } else { String::new() };
        for game in [&warm, &active] {
            if !game.is_empty() && self.host.game_meta(game).is_some_and(|m| m["beta"] == true) {
                self.beta_seen.entry(game.clone()).or_insert_with(web_time::Instant::now);
            }
        }
        let done: Vec<String> = self.beta_seen.keys().filter(|g| **g != warm && !(running && **g == active)).cloned().collect();
        for game in done {
            let Some(at) = self.beta_seen.remove(&game) else { continue };
            if at.elapsed() < BETA_PLAY || !self.beta_told.insert(game.clone()) { continue; }
            let title = self.host.game_meta(&game).map(|m| get(m, "title", "it")).unwrap_or_else(|| "it".into());
            let seated: Vec<String> = self.host.party["seats"].as_array().into_iter().flatten()
                .filter_map(|seat| seat["occupant"].get("player_id").filter(|v| !v.is_null()).map(s)).collect();
            let all_phones = !seated.is_empty() && seated.iter().all(|id| self.phones.contains(id));
            let text = if all_phones { format!("How was {title}? It's a beta: tell its maker in the app") }
                else { format!("How was {title}? Tell its maker in the app · no app yet? Scan the room's code") };
            self.toast_for(text, AMBER, 15.0);
        }
    }

    /// Send a host command; a refusal while reconnecting shows as a toast.
    pub fn command(&mut self, message: Value) {
        let Some(client) = &self.client else { self.ask_host(crate::embed::Request::Command(message)); return };
        if let Err(e) = client.command(message) { self.toast(e, PINK); }
    }

    /// Ask the host in the same program (embed.rs); without one, nothing.
    pub(crate) fn ask_host(&mut self, request: crate::embed::Request) {
        if let Some(e) = &mut self.embedded { e.requests.push(request); }
    }

    /// What the host in the same program can do (all false for the daemon's).
    pub(crate) fn caps(&self) -> crate::embed::Caps { self.embedded.as_ref().map(|e| e.caps.clone()).unwrap_or_default() }

    pub fn accepts_input(&self) -> bool { self.host.demo || self.client.as_ref().is_some_and(|c| c.connected && c.active) }

    /// The host counts its connected, unjoined controllers itself (the
    /// browser host): that many on the coffee table.
    pub fn set_idle_controllers(&mut self, n: usize) {
        self.table.external = true;
        self.table.set(n);
    }

    // ------------------------------------------------------------ party

    /// The simulation can tell that a throw hit the door. Only the host
    /// knows whether the player actually left the party.
    pub(crate) fn request_leave(&mut self, id: &str, notice: String) {
        if self.host.party["remote"].as_array().is_some_and(|ids| ids.iter().any(|other| other == id)) { return; }
        self.pending_leaves.insert(id.to_string(), (notice, self.time + 5.0));
        self.command(json!({"type": "leave_party", "player_id": id}));
    }

    pub fn set_party(&mut self, snapshot: Value) {
        let was_ready = self.host.update_ready();
        let issues = |p: &Value| -> Vec<(String, String)> { p["game_issues"].as_array().into_iter().flatten()
            .map(|i| (get(i, "game", ""), get(i, "kind", ""))).collect() };
        let (old_issues, old_failed) = (issues(&self.host.party), self.host.party["load_error"].clone());
        self.party_heard(&snapshot);
        self.host.party = snapshot;
        // A game that would not start, said in the room on every host
        // (Joep, 10 December 2026: it was skipped without a word).
        for (game, kind) in issues(&self.host.party) {
            if old_issues.contains(&(game.clone(), kind.clone())) { continue; }
            let why = match kind.as_str() {
                "failed_to_start" => "The game would not start on this computer.",
                "startup_timeout" => "The game did not answer in time.",
                "exited_unexpectedly" => "The game closed unexpectedly.",
                _ => continue,
            };
            let title = self.host.game_meta(&game).map(|m| get(m, "title", &game)).unwrap_or(game);
            self.load_error = Some((title, why.into(), self.time));
        }
        let failed = &self.host.party["load_error"];
        if failed.is_object() && *failed != old_failed {
            self.load_error = Some((get(failed, "title", "the game"), get(failed, "error", ""), self.time));
        }
        if failed.is_null() && old_failed.is_object() { self.load_error = None; }
        if let Some((game, _)) = &self.host.quitting {
            let active = &self.host.party["active_session"];
            if !(active.is_object() && get(active, "game", "") == *game) { self.host.quitting = None; }
        }
        if was_ready.is_empty() && !self.host.update_ready().is_empty() {
            self.toast("New Splitscreen Club version ready. It installs when the room is quiet, or press Start.", GREEN);
        }
        self.profiles = self.host.party["players"].as_array().map(|a| a.iter().map(Profile::from_player).collect()).unwrap_or_default();
        self.apply_claims();
        self.controllers.clear();
        let mut slots = HashMap::new();
        for seat in self.host.party["seats"].as_array().cloned().unwrap_or_default() {
            let Some(id) = seat["occupant"].get("player_id").filter(|v| !v.is_null()).map(s) else { continue };
            slots.insert(id.clone(), seat.get("index").and_then(Value::as_f64).unwrap_or(0.0) as usize);
            if let Some(c) = seat.get("controller").filter(|c| !c.is_null()) { self.controllers.insert(s(c), id); }
        }
        let walkers: Vec<String> = self.controllers.values().cloned().collect();
        self.phones = self.host.party["phones"].as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default();
        // People on another couch in this online room (the browser host's
        // `remote`): they stand in the room, awake, and never time out here;
        // their own couch has their controllers.
        let remote: Vec<String> = self.host.party["remote"].as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default();
        // A character whose controller went keeps standing, asleep and marked,
        // until it comes back or the player is taken out.
        let (phone_only, mut bench): (Vec<String>, Vec<String>) = self.profiles.iter().map(|p| p.id.clone())
            .filter(|id| !walkers.contains(id) && !remote.contains(id) && (self.phones.contains(id) || self.world.player(id).is_none()))
            .partition(|id| self.phones.contains(id));
        // Without a controller but on a phone: in the room all the same
        // (phone.rs), as long as it has places.
        let others = self.profiles.len() - phone_only.len() - bench.len();
        bench.extend(self.seat_phones(phone_only, others));
        self.bench = bench;
        let ids: Vec<String> = self.world.players.iter().map(|p| p.id.clone()).collect();
        for id in ids {
            if self.profile(&id).is_none() || self.bench.contains(&id) {
                self.world.remove_player(&id);
                self.menus.remove(&id);
            }
        }
        let on_break = self.host.on_break();
        for p in self.profiles.clone() {
            // On a break the seat waits, also for a pad that switched itself off.
            if on_break.contains(&p.id) || walkers.contains(&p.id) || self.phones.contains(&p.id) || remote.contains(&p.id) { self.lost_since.remove(&p.id); }
            else { self.lost_since.entry(p.id.clone()).or_insert(self.time); }
        }
        let known: Vec<String> = self.profiles.iter().map(|p| p.id.clone()).collect();
        let mut left = vec![];
        self.pending_leaves.retain(|id, (notice, until)| {
            if self.time > *until { return false; }
            if known.contains(id) { return true; }
            left.push(std::mem::take(notice));
            false
        });
        for notice in left { self.toast(notice, DIM); }
        self.lost_since.retain(|id, _| known.contains(id));
        for (i, id) in known.iter().enumerate() {
            if walkers.contains(id) || remote.contains(id) || self.on_phone.contains_key(id) { self.world.ensure_player(id, *slots.get(id).unwrap_or(&i)); }
        }
        let ids: Vec<String> = self.world.players.iter().map(|p| p.id.clone()).collect();
        for id in ids { let sits = on_break.contains(&id) || self.lounging(&id); self.world.sit(&id, sits); }
        self.update_sleep();
        let shelf = self.host.shelf_games().len();
        if shelf > 0 { self.host.shelf_offset %= shelf; }
        self.screens_dirty = true;
    }

    pub fn update_sleep(&mut self) {
        let sleeping: Vec<String> = self.host.party["presence"].as_array().map(|a| a.iter()
            .filter(|p| p["state"] == "sleeping").map(|p| get(p, "player_id", "")).collect()).unwrap_or_default();
        let time = self.world.time;
        for p in &mut self.world.players {
            let quiet = time - p.last_input > 1.0;
            p.sleeping = p.sitting.is_none() && ((sleeping.contains(&p.id) && quiet) || self.lost_since.contains_key(&p.id));
        }
    }

    /// Takes out players whose controller (and phone) stayed gone. Only
    /// counts while the room is on screen.
    pub fn remove_lost(&mut self, delta: f32) {
        let accepts = self.accepts_input();
        for id in self.lost_since.keys().cloned().collect::<Vec<_>>() {
            if !accepts { *self.lost_since.get_mut(&id).unwrap() += delta; continue; }
            if self.time - self.lost_since[&id] < LOST_SECONDS { continue; }
            self.lost_since.remove(&id);
            let name = self.name(&id);
            if self.embedded.is_some() && self.client.is_none() {
                self.ask_host(crate::embed::Request::ControllerTimeout(id));
                self.toast(format!("{name} lost their controller."), DIM);
            } else {
                self.request_leave(&id, format!("{name} left the party: no controller."));
            }
        }
    }

    pub fn lost_left(&self, id: &str) -> Option<i64> {
        self.lost_since.get(id).map(|since| (LOST_SECONDS - (self.time - since)).ceil().max(0.0) as i64)
    }

    // ------------------------------------------------------------ input

    fn clear_player_input(&mut self, id: &str) {
        if let Some(p) = self.world.player_mut(id) { p.held = 0; p.pressed = 0; p.stick = [0.0; 2]; p.buffer = 0.0; p.vx = 0.0; }
    }

    pub fn suspend_input(&mut self) {
        self.menus.clear();
        let ids: Vec<String> = self.world.players.iter().map(|p| p.id.clone()).collect();
        for id in ids { self.input_blocked.insert(id.clone()); self.clear_player_input(&id); }
    }

    /// Raw controller frames from the host.
    pub fn controllers_changed(&mut self, frames: &[Value]) {
        for frame in frames {
            let token = get(frame, "controller", "");
            let mut buttons = frame.get("buttons").and_then(Value::as_f64).unwrap_or(0.0) as u32;
            let axes: Vec<f64> = frame["axes"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect()).unwrap_or_else(|| vec![0.0; 6]);
            let Some(id) = self.controllers.get(&token).cloned() else {
                // A controller that hasn't joined: show it's heard on the table.
                let pushed = axes.iter().any(|a| a.abs() > 12000.0);
                let (before, was_pushed) = self.unjoined.get(&token).copied().unwrap_or((0, false));
                let keyboard = is_keyboard(&token);
                // The keyboard joins with Enter (Start) too, as A on a pad.
                let join = if keyboard { BTN_A | BTN_START } else { BTN_A };
                let fresh = buttons & !before & !join != 0 || (pushed && !was_pushed);
                self.unjoined.insert(token, (buttons, pushed));
                if fresh && keyboard {
                    // The host's keyboard (the Windows host sends it as
                    // `local:keyboard`): the keyboard on the table hops,
                    // never a controller there.
                    let code = buttons & !before | u32::from(axes.first().is_some_and(|a| *a > 12000.0)) << 30 | u32::from(axes.get(1).is_some_and(|a| *a > 12000.0)) << 31;
                    self.key_pressed(code);
                    if self.accepts_input() { self.key_hint(); self.unjoined_heard(); }
                } else if self.accepts_input() && fresh { self.mood.pad_activity = 2.0; self.mood.pad_hop = 0.0; self.unjoined_heard(); }
                continue;
            };
            let stick = if axes.len() >= 2 { [(axes[0] / 32767.0) as f32, (axes[1] / 32767.0) as f32] } else { [0.0; 2] };
            // Items are used with the right trigger, so it becomes a button here.
            if axes.len() >= 6 && axes[5] / 32767.0 > 0.5 { buttons |= BTN_RT; }
            self.input(&id, buttons, stick);
        }
        // A frame lists every connected controller: one on the table for
        // each that hasn't joined.
        if !self.table.external {
            // The keyboard is no controller: it has its own place on the table.
            let idle: HashSet<&str> = frames.iter().filter_map(|f| f["controller"].as_str()).filter(|t| !t.is_empty() && !is_keyboard(t) && !self.controllers.contains_key(*t)).collect();
            self.table.set(idle.len());
        }
    }

    /// One player's controller state; demo bots and local keys use it too.
    pub fn input(&mut self, id: &str, buttons: u32, stick: [f32; 2]) {
        if self.world.player(id).is_none() { return; }
        let length = (stick[0] * stick[0] + stick[1] * stick[1]).sqrt();
        if !self.accepts_input() {
            self.held.insert(id.into(), buttons);
            self.input_blocked.insert(id.into());
            self.clear_player_input(id);
            return;
        }
        if self.input_blocked.contains(id) {
            self.held.insert(id.into(), buttons);
            self.clear_player_input(id);
            if buttons == 0 && length <= 0.25 { self.input_blocked.remove(id); }
            return;
        }
        let before = self.held.get(id).copied().unwrap_or(0);
        let pressed = buttons & !before;
        self.held.insert(id.into(), buttons);
        if buttons != 0 || length > 0.3 {
            let time = self.world.time;
            let p = self.world.player_mut(id).unwrap();
            p.last_input = time;
            p.sleeping = false;
        }
        // Spelling a room code over the QR code (visit.rs).
        if self.visit.owner.as_deref() == Some(id) {
            self.visit_pad(pressed, stick);
            self.world.set_input(id, 0, [0.0; 2]);
            return;
        }
        if pressed & BTN_START != 0 {
            if self.menus.remove(id).is_none() { self.menus.insert(id.into(), Menu::default()); }
        }
        if self.menus.contains_key(id) {
            self.menu_input(id, pressed, stick);
            self.world.set_input(id, 0, [0.0; 2]);
            return;
        }
        // R3, anywhere, switches between the room and the catalog view.
        if pressed & world::BTN_RS != 0 && !self.host.shelf_games().is_empty() {
            if self.catalog_open() { self.close_catalog(); } else {
                if self.station_for(id).is_some_and(|s| s.kind == "shelf") { self.press_prompt("shelf", "R3"); }
                self.open_catalog();
                self.catalog.sticks.insert(id.into(), stick);
            }
            self.world.set_input(id, 0, [0.0; 2]);
            return;
        }
        // The catalog view: buttons browse and play; nobody walks.
        if self.catalog_open() {
            self.catalog_input(Some(id), pressed, stick);
            self.world.set_input(id, 0, [0.0; 2]);
            return;
        }
        // On a break: Y gets up, nothing else does anything.
        if self.world.player(id).is_some_and(|p| p.sitting.is_some()) {
            self.world.set_input(id, 0, [0.0; 2]);
            if pressed & BTN_Y != 0 { self.use_station(id, false); }
            return;
        }
        if pressed & BTN_B != 0 {
            let i = self.world.players.iter().position(|p| p.id == id).unwrap();
            if let Some(k) = self.world.pickup_target(i) {
                let item = &self.world.items[k];
                self.item_presses.insert(item.id, (item.kind, glam::Vec3::new(item.x as f32, item.y as f32, 0.05), self.time));
            }
        }
        let station = self.station_for(id);
        let kind = station.as_ref().map_or("", |s| s.kind.as_str()).to_string();
        // The room-code field: Y on the ledge under the JOIN sign, as every
        // station (Joep, 10 December; X from the floor was odd).
        let station_x = matches!(kind.as_str(), "shelf" | "queue");
        if kind == "music" && pressed & BTN_X != 0 { self.start_crossfade(id); }
        let (walk, stick) = self.crossfade_stick(id, buttons, stick);
        // X only works the room's buttons; the world never sees it.
        self.world.set_input(id, walk & !BTN_X, stick);
        if station.as_ref().is_some_and(|s| s.hold) {
            if pressed & BTN_Y != 0 { self.holds.insert(id.into(), (station.as_ref().unwrap().id.clone(), self.time)); }
        } else if pressed & BTN_Y != 0 { self.use_station(id, false); }
        if station_x && pressed & BTN_X != 0 { self.use_station(id, true); }
        if kind == "shelf" && pressed & (BTN_LB | BTN_RB) != 0 {
            let key = if pressed & BTN_LB != 0 { "LB" } else { "RB" };
            self.press_prompt("shelf", key);
            self.browse(if pressed & BTN_LB != 0 { -1 } else { 1 });
        } else if kind == "tv" && pressed & (BTN_LB | BTN_RB) != 0 {
            self.skip_game(Some(id), if pressed & BTN_LB != 0 { -1 } else { 1 });
        } else if pressed & (BTN_LB | BTN_RB) != 0 {
            self.skip_music(id, if pressed & BTN_LB != 0 { -1 } else { 1 });
        }
    }

    /// Play next with a game on: it closes, and the TV shows the next game
    /// at once (loading, if it is not ready yet) while the host switches.
    fn close_current(&mut self) {
        let Some(current) = self.host.current_game() else { return };
        self.host.quitting = Some((get(&current, "id", ""), self.time + 15.0));
        self.screens_dirty = true;
    }

    /// Only one player is left, on a host that can quit (a browser tab
    /// cannot): the exit quits Splitscreen Club instead of leaving.
    pub(crate) fn last_one_out(&self) -> bool { self.world.players.len() == 1 && !self.caps().no_quit }

    /// LB/RB at the TV while a game runs or waits paused: start the
    /// previous game or the next one, for a player or (None) the mouse.
    pub(crate) fn skip_game(&mut self, _id: Option<&str>, direction: i32) {
        let upcoming = self.host.upcoming();
        let current = self.host.current_game();
        if current.is_none() && !self.host.tv_station().loading { return; }
        if direction > 0 && upcoming.len() < if current.is_some() { 1 } else { 2 } { return; }
        if !self.cooldown(format!("tv:skip{direction}")) { return; }
        self.press_prompt("tv", if direction < 0 { "LB" } else { "RB" });
        if direction < 0 {
            self.command(json!({"type": "previous"}));
            self.toast("Back to the previous game.", GREEN);
        } else if current.is_none() {
            // Nothing on yet (the TV's game may still be loading): skip it
            // to the back of the queue and start the one after it.
            let first = &upcoming[0];
            let expected = self.host.party["playlist"].clone();
            self.command(json!({"type": "remove_playlist_entry", "expected": expected, "index": first.index}));
            self.command(json!({"type": "next"}));
            self.toast(format!("Skipped {}. {} is next.", first.title, upcoming[1].title), GREEN);
            self.screens_dirty = true;
        } else {
            let current = current.unwrap();
            self.command(json!({"type": "next"}));
            self.toast(format!("Next game. {} closes.", get(&current, "title", "This game")), GREEN);
            self.host.quitting = Some((get(&current, "id", ""), self.time + 15.0));
            self.screens_dirty = true;
        }
    }

/// Whether player `id` plays on a keyboard (their seat's controller is
    /// one, as the browser host's "web:keyboard").
    pub fn on_keyboard(&self, id: &str) -> bool {
        self.controllers.iter().any(|(token, player)| player == id && token.contains("keyboard"))
    }

    /// Which keys player `id` has: 0 the whole keyboard, 1 or 2 its left or
    /// right half (`web:keyboard-left` / `-right`); None off the keyboard.
    pub fn keyboard_half(&self, id: &str) -> Option<u8> {
        self.controllers.iter().find(|(token, player)| player.as_str() == id && token.contains("keyboard"))
            .map(|(token, _)| if token.ends_with("-left") { 1 } else if token.ends_with("-right") { 2 } else { 0 })
    }

    /// Pad button `button` as the room names it for everyone: the key when
    /// all players play on the same keys, else the pad button.
    pub fn room_button(&self, button: &str) -> String {
        let mut halves = self.world.players.iter().map(|p| self.keyboard_half(&p.id));
        match halves.next().flatten() {
            Some(h) if halves.all(|x| x == Some(h)) => crate::paint::key_cap_on(h, button).unwrap_or(button).into(),
            _ => button.into(),
        }
    }

    /// Pad button `button` as player `id` presses it: its key on a keyboard.
    pub fn button_name(&self, id: &str, button: &str) -> String {
        if let Some(half) = self.keyboard_half(id) { if let Some(cap) = crate::paint::key_cap_on(half, button) { return cap.into(); } }
        button.into()
    }

    pub fn station_for(&self, id: &str) -> Option<Station> { self.world.player(id).and_then(|p| self.host.station_for(p)) }

    fn cooldown(&mut self, key: String) -> bool {
        let now = monotonic();
        if now < *self.station_cooldown.get(&key).unwrap_or(&0.0) { return false; }
        self.station_cooldown.insert(key, now + 0.4);
        true
    }

    fn skip_music(&mut self, id: &str, direction: i32) {
        if self.station_for(id).is_none_or(|s| s.kind != "music") { return; }
        self.skip_music_as(Some(id), direction);
    }

    /// LB/RB at the jukebox, for a player or (None) the mouse.
    pub(crate) fn skip_music_as(&mut self, id: Option<&str>, direction: i32) {
        if !self.host.has_track() { return; }
        let action = if direction < 0 { "previous_track" } else { "next_track" };
        let station = if direction < 0 { "music0" } else { "music2" };
        if !self.cooldown(format!("{station}:{action}")) { return; }
        self.press_prompt("music", if direction < 0 { "LB" } else { "RB" });
        self.command(json!({"type": "media_control", "action": action}));
        self.celebrate_as(id, station);
    }

    /// Hold X at the jukebox: the crossfade between the host's music and the
    /// games (Joep, 22 December 2026) starts moving, away from the end it is
    /// at, else the other way than last time (like a dimmer).
    fn start_crossfade(&mut self, id: &str) {
        let Some(volume) = self.host.game_volume() else { return };
        let volume = self.crossfade.shown(self.time).unwrap_or(volume as f32);
        // The first touch shows the balance at once.
        self.crossfade.until = self.time + 2.5;
        self.crossfade.by = Some(id.into());
        self.crossfade.stick = 0.0;
        self.crossfade.still.insert(id.into());
        self.crossfade.volume = volume;
        self.crossfade.sent = volume.round() as u8;
        self.press_prompt("music", "X");
    }

    /// The buttons and stick as the room sees them: whoever holds X at the
    /// jukebox moves the crossfade with the stick (or the D-pad) and stands
    /// still, also after letting go of X, until both have been at rest.
    fn crossfade_stick(&mut self, id: &str, buttons: u32, stick: [f32; 2]) -> (u32, [f32; 2]) {
        const PAD: u32 = BTN_LEFT | BTN_RIGHT | BTN_UP | BTN_DOWN;
        if self.crossfade.by.as_deref() == Some(id) {
            if buttons & BTN_X != 0 {
                let pad = (buttons & BTN_RIGHT != 0) as i32 - (buttons & BTN_LEFT != 0) as i32;
                self.crossfade.stick = if pad != 0 { pad as f32 } else { stick[0] };
                return (buttons & !PAD, [0.0; 2]);
            }
            self.crossfade.by = None;
            self.screens_dirty = true;
        }
        if !self.crossfade.still.contains(id) { return (buttons, stick); }
        if buttons & PAD == 0 && stick[0].hypot(stick[1]) <= 0.25 { self.crossfade.still.remove(id); }
        (buttons & !PAD, [0.0; 2])
    }

    /// The mouse has no hold: each click a step towards the music, then back.
    pub fn step_crossfade(&mut self) {
        let Some(volume) = self.host.game_volume() else { return };
        let volume = self.crossfade.shown(self.time).unwrap_or(volume as f32);
        self.press_prompt("music", "X");
        self.set_crossfade(if volume <= 0.0 { 100.0 } else { (volume - 25.0).max(0.0) });
    }

    fn set_crossfade(&mut self, volume: f32) {
        self.crossfade.volume = volume;
        self.crossfade.until = self.time + 2.5;
        self.screens_dirty = true;
        // In steps of 5: the host hears of it ten times a second at most.
        let step = (volume / 5.0).round() as u8 * 5;
        if step != self.crossfade.sent {
            self.crossfade.sent = step;
            self.command(json!({"type": "set_game_volume", "volume": step}));
        }
    }

    /// Moves the crossfade with the stick of whoever keeps X down at the
    /// jukebox: left to the music, right to the games, as the row reads. The
    /// stick in the middle leaves it where it is (Joep, 23 December).
    pub(crate) fn update_crossfade(&mut self, delta: f32) {
        if self.crossfade.until > 0.0 && self.time > self.crossfade.until { self.crossfade.until = 0.0; self.screens_dirty = true; }
        let Some(id) = self.crossfade.by.clone() else { return };
        let held = self.held.get(&id).copied().unwrap_or(0) & BTN_X != 0;
        if !held || self.station_for(&id).is_none_or(|s| s.kind != "music") || self.host.game_volume().is_none() { self.crossfade.by = None; return; }
        // Full tilt is full speed; a little tilt is for fine tuning.
        let stick = self.crossfade.stick.clamp(-1.0, 1.0);
        let tilt = ((stick.abs() - 0.25) / 0.75).max(0.0) * stick.signum();
        let move_by = delta * 100.0 / CROSSFADE_SECONDS * tilt;
        self.set_crossfade((self.crossfade.volume + move_by).clamp(0.0, 100.0));
    }

    pub(crate) fn browse(&mut self, step: i64) {
        let n = self.host.shelf_games().len() as i64;
        if n == 0 { return; }
        self.host.shelf_offset = (self.host.shelf_offset as i64 + step).rem_euclid(n) as usize;
        self.pop_box = Some((step as f32, self.time));
        self.screens_dirty = true;
    }

    /// Y uses the station; X is its second button (queue, skip, quit).
    pub fn use_station(&mut self, id: &str, queue: bool) {
        let Some(station) = self.station_for(id) else { return };
        self.use_station_as(Some(id), station, queue);
    }

    /// Throw the online switch: Public lets strangers find the room, Friends
    /// only keeps it to people with the code or QR.
    pub fn set_public(&mut self, public: bool) {
        if self.host.public == public { return; }
        // Strangers only after a one-time yes (Joep, 29 November 2026): the
        // host page asks (16+, no young children talking) and then calls
        // this again with `public_confirmed` set.
        if public && !self.host.public_confirmed {
            self.command(json!({"type": "confirm_public"}));
            return;
        }
        self.host.public = public;
        self.screens_dirty = true;
        self.command(json!({"type": "set_public", "public": public}));
        if public { self.toast("Public: strangers can join this room.", GREEN); }
        else { self.toast("Private: only people with the code can join.", GREEN); }
    }

    /// Use `station` for a player, or for the mouse (None), which is nobody:
    /// it never leaves the party or picks up a profile.
    pub(crate) fn use_station_as(&mut self, id: Option<&str>, station: Station, queue: bool) {
        if !station.enabled { return; }
        // Y on the TV's game that starts once loaded: it only loads now. The
        // host's queue_game puts it first again, which ends a pending start.
        if !queue && station.loading && station.kind == "tv" && station.action == "hold" {
            if !self.cooldown(format!("{}:wait", station.id)) { return; }
            self.press_prompt(&station.id, "Y");
            if let Some(first) = self.host.upcoming().first() { self.command(json!({"type": "queue_game", "game": first.game, "first": true})); }
            return;
        }
        // Y on a game still loading starts it once it has loaded.
        if !queue && station.loading && matches!(station.kind.as_str(), "tv" | "queue") && station.action == "next" {
            if !self.cooldown(format!("{}:wait", station.id)) { return; }
            self.press_prompt(&station.id, "Y");
            self.command(json!({"type": "next"}));
            if station.kind == "queue" { self.close_current(); }
            // No toast: its loading bar shows on the TV and its card.
            return;
        }
        if !self.cooldown(format!("{}:{}:{}", station.id, station.action, if queue { "X" } else { "Y" })) { return; }
        self.press_prompt(if station.kind == "music" { "music" } else { &station.id }, if queue { "X" } else { "Y" });
        match station.kind.as_str() {
            "shelf" => {
                if queue {
                    self.command(json!({"type": "queue_game", "game": station.game, "first": false}));
                    self.toast(format!("{} is in the queue.", station.title), GREEN);
                } else if self.host.current_game().is_some_and(|g| get(&g, "id", "") == station.game) {
                    self.command(json!({"type": "close_overlay"}));
                } else {
                    // Play now: on top of the queue, then switch once it has loaded.
                    // The game named: the host starts that one, or says why it
                    // can't, never the next one that fits (Joep, 10 December:
                    // Spellstorm on the tablet started Space Racer).
                    self.command(json!({"type": "queue_next", "game": station.game}));
                    self.command(json!({"type": "next", "game": station.game}));
                }
            }
            "queue" => {
                let entries = self.host.cabinet_queue();
                let Some(first) = entries.first() else { return };
                if queue {
                    let expected = self.host.party["playlist"].clone();
                    self.command(json!({"type": "remove_playlist_entry", "expected": expected, "index": first.index}));
                    self.toast(format!("Skipped {}.", first.title), GREEN);
                } else if self.host.upcoming().first() != Some(first) {
                    // The cabinet's game is not the TV's: put it first, then start it.
                    self.command(json!({"type": "queue_next", "game": first.game}));
                    self.command(json!({"type": "next", "game": first.game}));
                    self.close_current();
                } else {
                    self.command(json!({"type": "next"}));
                    self.close_current();
                }
            }
            "tv" => {
                if queue {
                    if !station.quit { return; }
                    let quit = self.host.current_game().unwrap_or_default();
                    self.toast(format!("Quit {}. The next game is up.", get(&quit, "title", "the game")), GREEN);
                    self.command(json!({"type": "next"}));
                    // The TV shows the next game now, while the host closes this one.
                    self.host.quitting = Some((get(&quit, "id", ""), self.time + 15.0));
                    self.screens_dirty = true;
                    return;
                }
                match station.action.as_str() {
                    "resume" => self.command(json!({"type": "close_overlay"})),
                    "next" => self.command(json!({"type": "next"})),
                    _ => {}
                }
            }
            "music" => self.command(json!({"type": "media_control", "action": station.action})),
            "privacy" => self.set_public(!self.host.public),
            "couch" => if let Some(id) = id { self.set_break(id, station.action == "break"); },
            // A pad spells the code with the stick, and a keyboard here types it.
            "visit" => {
                let Some(id) = id else { self.open_visit(None); return };
                let pad = self.keyboard_half(id).is_none();
                self.open_visit(pad.then(|| id.to_string()));
            }
            "exit" => {
                let Some(id) = id else { return };
                // The last one out quits Splitscreen Club (Y twice).
                if self.last_one_out() {
                    if self.mouse_quit_armed() {
                        self.mouse.quit_until = 0.0;
                        if self.client.as_ref().is_some_and(|c| c.connected) { self.command(json!({"type": "quit_party"})); } else { self.quit = true; }
                    } else {
                        self.mouse.quit_until = self.time + 3.0;
                    }
                    self.screens_dirty = true;
                    return;
                }
                let name = self.name(id);
                self.request_leave(id, format!("{name} left. Press a button to join again."));
            }
            "door" => {
                let Some(id) = id else { return };
                let base = self.client.as_ref().map(|c| c.config.links_base.clone()).unwrap_or_default();
                let now = monotonic();
                // Without a host the program around the lobby picks up (the browser build).
                let embedded = self.client.is_none() && self.embedded.is_some();
                if (base.is_empty() && !embedded) || now < self.pickup_cooldown { return; }
                self.pickup_cooldown = now + 5.0;
                let (pending, player, swap, tx) = (station.pending.clone(), id.to_string(), station.hold, self.web_tx.clone());
                if embedded {
                    self.ask_host(crate::embed::Request::RoomPickup { pending: pending.clone(), player_id: player, swap });
                } else { std::thread::spawn(move || {
                    let mut headers = vec!["X-GameNight-Local-Pickup: 1"];
                    if swap { headers.push("X-GameNight-Swap: 1"); }
                    let path = format!("/api/room-pickup/{}/{}", path_part(&pending), path_part(&player));
                    if let Err(e) = splitscreen_club::lobby::http(&base, "POST", &path, &headers) {
                        eprintln!("game-room: pickup refused: {e}");
                        let _ = tx.send(Web::PickupRefused(e));
                    }
                }); }
                // Instant: the character becomes the profile and the door empties now.
                self.claim(id, &station);
                let name = self.name(id);
                self.toast(format!("Welcome in, {name}!"), GREEN);
            }
            _ => {}
        }
        self.celebrate_as(id, &station.id);
    }

    /// Sit down on the couch or get up again (Joep, 24 December 2026): the
    /// games go on without this player, who keeps character, profile and
    /// controller. The host answers with `on_break`, which seats them.
    fn set_break(&mut self, id: &str, on: bool) {
        self.command(json!({"type": "set_break", "player_id": id, "on": on}));
        let name = self.name(id);
        self.toast(if on { format!("{name} takes a break. The others can play on.") } else { format!("{name} is back in the game.") }, GREEN);
    }

    fn celebrate_as(&mut self, id: Option<&str>, station: &str) {
        match id {
            Some(id) => self.celebrate(id, station),
            None => {
                self.pressed_flash.insert(station.into(), self.time);
                let time = self.time;
                if let Some(s) = &mut self.sound { s.play("confirm", 0.0, 0.0, time); }
            }
        }
    }

    pub fn celebrate(&mut self, id: &str, station: &str) {
        self.pressed_flash.insert(station.into(), self.time);
        let Some(p) = self.world.player_mut(id) else { return };
        p.cheer = 0.45;
        let (x, y) = (p.x as f32, p.y as f32);
        self.props.confetti(glam::Vec3::new(x, y + 1.6, 0.3));
        let time = self.time;
        if let Some(s) = &mut self.sound { s.play("confirm", x, 0.0, time); }
        self.props.flash_at(glam::Vec3::new(x, 1.2, 1.0), AMBER, 4.0, 4.0);
    }

    // ------------------------------------------------------------ menu

    pub fn menu_items(&self, id: &str) -> Vec<MenuItem> {
        let page = self.menus.get(id).map(|m| m.page.as_str()).unwrap_or("");
        if page == "lobbies" { return self.lobby_items(); }
        if page == "remove" { return self.remove_items(id); }
        if let Some(player) = page.strip_prefix("player:") { return self.player_items(player); }
        if id == crate::mouse::MOUSE { return self.mouse_items(); }
        let mut items = vec![MenuItem::new("Close menu", "close"), MenuItem::new("Visit another room", "visit"), MenuItem::new("Leave the party", "leave")];
        if self.catalog_open() { items.insert(1, MenuItem::new("Show the room", "room")); }
        else if !self.host.shelf_games().is_empty() { items.insert(1, MenuItem::new("Show all games", "catalog")); }
        // Hosts that predate couch positions don't send them.
        if self.profile(id).is_some_and(|p| p.couch.is_some()) { items.insert(1, MenuItem::new("Couch position", "couch")); }
        if self.host.has_breaks() { items.insert(1, MenuItem::new(if self.host.on_break().iter().any(|p| p == id) { "Back in the game" } else { "Take a break" }, "break")); }
        if !self.host.update_ready().is_empty() { items.insert(0, MenuItem::new("Update Splitscreen Club now", "update")); }
        if self.host.is_linked(id) { items.insert(1, MenuItem::new("Unlink my phone profile", "unlink")); }
        if self.profiles.len() > 1 { items.push(MenuItem::new("Remove a player", "remove_page")); }
        if self.host.party["lobbies"].as_array().is_some_and(|l| l.len() > 1) { items.push(MenuItem::new("Switch lobby", "lobbies")); }
        // A browser page or the app is closed with its tab or app (embed.rs).
        if !self.caps().no_quit { items.push(MenuItem::new("Quit Splitscreen Club", "quit")); }
        items
    }

    pub fn couch_place(&self, id: &str) -> i64 { self.profile(id).and_then(|p| p.couch).unwrap_or(0) }

    fn move_on_couch(&mut self, id: &str, step: i64) {
        let from = self.couch_place(id);
        let to = from + step;
        if to < 0 || to >= self.profiles.len() as i64 { return; }
        for p in &mut self.profiles {
            if p.id != id && p.couch == Some(to) { p.couch = Some(from); }
            if p.id == id { p.couch = Some(to); }
        }
        self.command(json!({"type": "set_couch_position", "player_id": id, "position": to}));
    }

    /// The mouse's menu: nobody's, so only what the room itself can do.
    fn mouse_items(&self) -> Vec<MenuItem> {
        let mut items = vec![MenuItem::new("Close menu", "close")];
        if self.catalog_open() { items.push(MenuItem::new("Show the room", "room")); }
        else if !self.host.shelf_games().is_empty() { items.push(MenuItem::new("Show all games", "catalog")); }
        if !self.host.update_ready().is_empty() { items.push(MenuItem::new("Update Splitscreen Club now", "update")); }
        if self.host.party["lobbies"].as_array().is_some_and(|l| l.len() > 1) { items.push(MenuItem::new("Switch lobby", "lobbies")); }
        items.push(MenuItem::new("Visit another room", "visit"));
        // A browser page or the app is closed with its tab or app (embed.rs).
        if !self.caps().no_quit { items.push(MenuItem::new("Quit Splitscreen Club", "quit")); }
        items
    }

    /// What the mouse can do with a player it clicked: nobody's own menu,
    /// so only what the room may do to anyone.
    fn player_items(&self, player: &str) -> Vec<MenuItem> {
        let name = self.name(player);
        let with = |label: &str, action: &str| MenuItem { player: player.into(), name: name.clone(), ..MenuItem::new(label, action) };
        let mut items = vec![];
        if self.profile(player).is_some_and(|p| p.couch.is_some()) && self.profiles.len() > 1 {
            let place = self.couch_place(player);
            if place > 0 { items.push(with("Move left on the couch", "couch_left")); }
            if place + 1 < self.profiles.len() as i64 { items.push(with("Move right on the couch", "couch_right")); }
        }
        if self.host.is_linked(player) && self.client.is_some() { items.push(with("Unlink their phone profile", "unlink_player")); }
        items.push(with(&format!("Remove {} from the party", short(&name, 14)), "remove"));
        items.push(MenuItem::new("Close", "close"));
        items
    }

    /// Player `id`'s Start menu opens (screenshots).
    pub fn open_menu(&mut self, id: &str) { self.menus.insert(id.into(), Menu::default()); self.screens_dirty = true; }

    /// The mouse clicked player `id`: its menu opens on that player.
    pub(crate) fn open_player_menu(&mut self, id: &str) {
        self.menus.insert(crate::mouse::MOUSE.into(), Menu::default());
        self.menu_page(crate::mouse::MOUSE, &format!("player:{id}"));
        self.screens_dirty = true;
    }

    fn remove_items(&self, id: &str) -> Vec<MenuItem> {
        let mut items = vec![];
        let others: Vec<String> = self.bench.iter().cloned().chain(self.world.players.iter().map(|p| p.id.clone())).collect();
        for other in others {
            if other == id || self.profile(&other).is_none() { continue; }
            let mut label = short(&self.name(&other), 18);
            if self.bench.contains(&other) { label += if self.phones.contains(&other) { "  (phone)" } else { "  (no controller)" }; }
            else if self.on_phone.contains_key(&other) { label += "  (phone)"; }
            else if self.world.player(&other).is_some_and(|p| p.sitting.is_some()) { label += "  (on a break)"; }
            else if self.lost_since.contains_key(&other) { label += "  (no controller)"; }
            else if self.world.player(&other).is_some_and(|p| p.sleeping) { label += "  (away)"; }
            items.push(MenuItem { player: other.clone(), name: self.name(&other), ..MenuItem::new(&label, "remove") });
        }
        items.push(MenuItem::new("Back", "back"));
        items
    }

    fn lobby_items(&self) -> Vec<MenuItem> {
        let mut items = vec![];
        for lobby in self.host.party["lobbies"].as_array().cloned().unwrap_or_default() {
            let current = lobby["current"].as_bool().unwrap_or(false);
            let title = lobby.get("title").map(s).unwrap_or_else(|| get(&lobby, "id", ""));
            let label = format!("{title}{}", if current { "  (here now)" } else { "" });
            items.push(MenuItem { lobby: get(&lobby, "id", ""), title, current, ..MenuItem::new(&label, "lobby") });
        }
        items.push(MenuItem::new("Back", "back"));
        items
    }

    pub(crate) fn menu_page(&mut self, id: &str, page: &str) {
        let current = self.host.party["lobbies"].as_array().and_then(|l| l.iter().position(|x| x["current"].as_bool().unwrap_or(false)));
        let Some(menu) = self.menus.get_mut(id) else { return };
        menu.page = page.into();
        menu.confirm = false;
        menu.index = 0;
        if page == "lobbies" { if let Some(i) = current { menu.index = i; } }
    }

    pub(crate) fn menu_input(&mut self, id: &str, pressed: u32, stick: [f32; 2]) {
        let items = self.menu_items(id);
        let menu = self.menus.get_mut(id).unwrap();
        menu.index = menu.index.min(items.len() - 1);
        let up = pressed & BTN_UP != 0 || (stick[1] < -0.6 && !menu.stick);
        let down = pressed & BTN_DOWN != 0 || (stick[1] > 0.6 && !menu.stick);
        let left = pressed & BTN_LEFT != 0 || (stick[0] < -0.6 && !menu.stick_x);
        let right = pressed & BTN_RIGHT != 0 || (stick[0] > 0.6 && !menu.stick_x);
        menu.stick = stick[1].abs() > 0.6;
        menu.stick_x = stick[0].abs() > 0.6;
        let n = items.len();
        if up { menu.index = (menu.index + n - 1) % n; menu.confirm = false; }
        if down { menu.index = (menu.index + 1) % n; menu.confirm = false; }
        let (index, confirm, page) = (menu.index, menu.confirm, menu.page.clone());
        if (left || right) && !up && !down && items[index].action == "couch" { self.move_on_couch(id, if left { -1 } else { 1 }); }
        if pressed & BTN_B != 0 {
            if !page.is_empty() { self.menu_page(id, ""); } else { self.menus.remove(id); }
            return;
        }
        if pressed & BTN_A == 0 { return; }
        let item = items[index].clone();
        let set_confirm = |lobby: &mut Lobby| if let Some(m) = lobby.menus.get_mut(id) { m.confirm = true; };
        match item.action.as_str() {
            "close" => { self.menus.remove(id); }
            "break" => { self.menus.remove(id); let on = !self.host.on_break().iter().any(|p| p == id); self.set_break(id, on); }
            "catalog" => { self.menus.remove(id); self.open_catalog(); }
            // A pad spells the code; the mouse and keyboard players type it.
            "visit" => {
                self.menus.remove(id);
                if self.catalog_open() { self.close_catalog(); }
                let pad = id != crate::mouse::MOUSE && self.keyboard_half(id).is_none();
                self.open_visit(pad.then(|| id.to_string()));
            }
            "room" => { self.menus.remove(id); self.close_catalog(); }
            "lobbies" => self.menu_page(id, "lobbies"),
            "remove_page" => self.menu_page(id, "remove"),
            "remove" => if confirm {
                if page.starts_with("player:") { self.menus.remove(id); } else { self.menu_page(id, ""); }
                self.request_leave(&item.player, format!("{} left the party.", item.name));
            } else { set_confirm(self) },
            "back" => self.menu_page(id, ""),
            "couch_left" | "couch_right" => self.move_on_couch(&item.player, if item.action == "couch_left" { -1 } else { 1 }),
            "unlink_player" => {
                self.menus.remove(id);
                let base = self.client.as_ref().map(|c| c.config.links_base.clone()).unwrap_or_default();
                if !base.is_empty() {
                    let path = format!("/api/player-links/{}/unlink", path_part(&item.player));
                    std::thread::spawn(move || { let _ = splitscreen_club::lobby::http(&base, "POST", &path, &["X-GameNight-Local-Pickup: 1"]); });
                }
                self.toast(format!("{} is a guest again.", item.name), DIM);
            }
            "lobby" => if item.current {
                self.toast(format!("You're already in the {}.", item.title), DIM);
            } else {
                self.menus.clear();
                self.toast(format!("Opening the {}… everyone stays in the party.", item.title), GREEN);
                self.command(json!({"type": "switch_lobby", "lobby": item.lobby}));
            },
            "update" => {
                self.menus.remove(id);
                self.toast("Updating Splitscreen Club… everyone stays in the party.", GREEN);
                self.command(json!({"type": "apply_update"}));
            }
            "leave" => { self.menus.remove(id); self.command(json!({"type": "leave_party", "player_id": id})); }
            "unlink" => {
                self.menus.remove(id);
                let base = self.client.as_ref().map(|c| c.config.links_base.clone()).unwrap_or_default();
                if !base.is_empty() {
                    let path = format!("/api/player-links/{}/unlink", path_part(id));
                    std::thread::spawn(move || { let _ = splitscreen_club::lobby::http(&base, "POST", &path, &["X-GameNight-Local-Pickup: 1"]); });
                }
            }
            "quit" => if confirm {
                if self.client.as_ref().is_some_and(|c| c.connected) { self.command(json!({"type": "quit_party"})); } else { self.quit = true; }
            } else { set_confirm(self) },
            _ => {}
        }
    }

    // ------------------------------------------------------------ phone links

    /// Show a pickup straight away, before the host has done it.
    fn claim(&mut self, id: &str, station: &Station) {
        for entry in self.host.pending_profiles() {
            if get(&entry, "id", "") != station.pending { continue; }
            self.claims.insert(id.into(), (entry["profile"].clone(), self.time + 8.0));
            // The door list lags behind the party, so keep the door empty on its own.
            self.host.claimed_doors.insert(get(&entry, "id", ""), self.time + 8.0);
            self.apply_claims();
            return;
        }
    }

    /// Lay unconfirmed pickups over the host's players.
    fn apply_claims(&mut self) {
        let time = self.time;
        let claims: Vec<(String, (Value, f32))> = self.claims.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (id, (profile, until)) in claims {
            let name = get(&profile, "display_name", "");
            let avatar = get(&profile, "avatar", "");
            let Some(player) = self.profiles.iter_mut().find(|p| p.id == id) else { self.claims.remove(&id); continue };
            if time > until || (player.name == name && player.avatar == avatar) { self.claims.remove(&id); continue; }
            if !name.is_empty() { player.name = name; }
            if !avatar.is_empty() { player.avatar = avatar; }
            if profile.get("skin_color").is_some_and(|v| !v.is_null()) { player.skin = get(&profile, "skin_color", ""); }
            if profile.get("preferred_color").is_some_and(|v| !v.is_null()) { player.color = get(&profile, "preferred_color", ""); }
        }
    }

    pub fn drop_claims(&mut self) {
        if self.claims.is_empty() && self.host.claimed_doors.is_empty() { return; }
        self.claims.clear();
        self.host.claimed_doors.clear();
        let party = self.host.party.clone();
        self.set_party(party);
    }

    pub fn set_links(&mut self, links: Value) {
        // Someone scanned the code and waits at a door.
        let waiting = |l: &Value| l["room"]["pending"].as_array().map_or(0, Vec::len);
        if waiting(&links) > waiting(&self.host.links) { splitscreen_club::idle::heard(); }
        self.host.links = links;
        self.show.room_code = {
            let room = &self.host.links["room"];
            let code = room.get("room_code").or_else(|| room.get("code")).map(s).unwrap_or_default();
            if code == "<null>" { String::new() } else { code }
        };
        let svg = get(&self.host.links["room"], "qr_svg", "");
        self.show.qr = if svg.len() < 200_000 { crate::qr::modules(&svg) } else { vec![] };
        // A bug reported at the table (Back + Y): its describe page.
        let bug = &self.host.links["bug"];
        let id = get(bug, "id", "");
        let same = self.show.bug.as_ref().is_some_and(|b| b.link == get(bug, "link", ""));
        self.show.bug = match bug.is_object() && !id.is_empty() {
            false => None,
            true if same => self.show.bug.take(),
            true => {
                let svg = get(bug, "qr_svg", "");
                Some(crate::paint::BugNote {
                    kicker: get(bug, "kicker", ""),
                    title: get(bug, "title", ""),
                    line: get(bug, "line", ""),
                    link: get(bug, "link", ""),
                    qr: if svg.len() < 200_000 { crate::qr::modules(&svg) } else { vec![] },
                    since: self.time,
                })
            }
        };
        self.screens_dirty = true;
    }

    // ------------------------------------------------------------ prompts

    pub fn set_prompt(&mut self, name: &str, items: &[(&str, &str, bool)], enabled: bool, active: bool) {
        let Some(p) = self.prompts.get_mut(name) else { return };
        self.prompt_active.insert(name.into(), active);
        let items: Vec<(String, String, bool)> = items.iter().map(|(k, t, on)| (k.to_string(), t.to_string(), *on)).collect();
        if p.items != items || p.enabled != enabled {
            p.items = items;
            p.enabled = enabled;
            self.screens_dirty = true;
        }
    }

    /// A nudge from afar shows only its words; the button pops in when
    /// someone (or the mouse) is there.
    /// `was_active`: whether it showed before this update; one that just
    /// appears takes its look at once instead of animating into it.
    fn tuck_prompt(&mut self, name: &str, tucked: bool, was_active: bool) {
        let Some(p) = self.prompts.get_mut(name) else { return };
        p.conceal_to = if tucked { 1.0 } else { 0.0 };
        if !was_active || !self.prompt_active.get(name).copied().unwrap_or(false) { p.conceal = p.conceal_to; }
    }

    pub fn press_prompt(&mut self, name: &str, key: &str) {
        if let Some(p) = self.prompts.get_mut(name) { p.pressed = Some((key.into(), 1.0)); self.screens_dirty = true; }
        if name == "shelf" && (key == "LB" || key == "RB") { self.show.bumper_presses[(key == "RB") as usize] = 1.0; }
    }

    fn hold_prompt(&mut self, name: &str, key: &str, amount: f32) {
        let Some(p) = self.prompts.get_mut(name) else { return };
        let current = p.hold.as_ref().filter(|h| h.0 == key).map_or(0.0, |h| h.1);
        if (current - amount).abs() < 1e-4 { return; }
        p.hold = (amount > 0.0).then(|| (key.into(), amount));
        self.screens_dirty = true;
    }

    /// The floating buttons light up while someone stands where they work.
    pub fn update_prompts(&mut self) {
        let mut occupied: HashMap<String, Station> = HashMap::new();
        // Per prompt: whether everyone standing there plays on the keyboard.
        let mut keys: HashMap<String, bool> = HashMap::new();
        // Someone at the couch who isn't sitting yet: it offers them a break.
        let mut newcomer = false;
        // And on which keys: one layout, or None when the halves are mixed.
        let mut halves: HashMap<String, Option<u8>> = HashMap::new();
        let ids: Vec<String> = self.world.players.iter().map(|p| p.id.clone()).collect();
        // The browser host without any controller: whoever plays, plays on
        // the keyboard or mouse, so prompts never show pad buttons.
        let no_pads = !matches!(self.join_with, crate::live::JoinWith::Pad);
        for id in &ids {
            if self.menus.contains_key(id) { continue; }
            if let Some(station) = self.station_for(id) {
                // To someone on a phone their own page says what they can do.
                if station.kind == "couch" && self.on_phone.contains_key(id) { continue; }
                newcomer |= station.action == "break";
                let k = keys.entry(crate::mouse::prompt_name(&station).to_string()).or_insert(true);
                *k = *k && (self.on_keyboard(id) || no_pads);
                let half = self.keyboard_half(id).unwrap_or(0);
                // Two keyboard halves at one place: the first player's keys
                // (a keyboard player never sees a pad button).
                halves.entry(crate::mouse::prompt_name(&station).to_string()).or_insert(Some(half));
                if !occupied.contains_key(&station.id) || station.enabled { occupied.insert(station.id.clone(), station); }
            }
        }
        // A prompt nobody stands at (the TV's first-game nudge, a door):
        // keycaps when everyone here plays on the same keys.
        let everyone_keys: Option<u8> = {
            let mut it = ids.iter().map(|id| self.keyboard_half(id));
            match it.next().flatten() { Some(h) if it.all(|x| x == Some(h)) => Some(h), _ => None }
        }.or_else(|| no_pads.then_some(0));
        // (No controller connected at all: the keyboard's keys.)
        // The mouse lights what it points at, as if someone stood there;
        // where no player stands, the buttons show the mouse instead of Y/X.
        let mut mouse_only = None;
        if let Some(station) = self.mouse_station() {
            if !occupied.contains_key(&station.id) { mouse_only = Some(crate::mouse::prompt_name(&station).to_string()); }
            if !occupied.contains_key(&station.id) || station.enabled { occupied.insert(station.id.clone(), station); }
        }
        // Onboarding: a profile someone scanned in hops at its door until it
        // is picked up.
        self.nudges.clear();
        // Pick up only nudges while someone still plays without a profile.
        let unlinked = self.world.players.iter().any(|p| !self.host.is_linked(&p.id) && !self.claims.contains_key(&p.id));
        if self.host.current_game().is_some() { self.started_once = true; }
        let tv = self.host.tv_station();
        // A game on: LB and RB start the previous and the next game.
        // Also while the TV's game loads or waits to start.
        let on = self.host.current_game().is_some() || tv.loading;
        // (RB is what X Quit was: the next game, this one closes.)
        // Y greyed where it does nothing (a start the host can't hold).
        let mut tv_items: Vec<(&str, &str, bool)> = vec![("Y", &tv.short, tv.enabled)];
        if on { tv_items.insert(0, ("LB", "Previous", true)); }
        let more = self.host.upcoming().len() > if self.host.current_game().is_some() { 0 } else { 1 };
        if on && more { tv_items.push(("RB", "Next", true)); }
        // No hop from afar (Joep, 2026-11-27: "F Play" over the TV read as
        // a key that works from anywhere; it works only standing there).
        self.set_prompt("tv", &tv_items, tv.enabled || on, occupied.contains_key("tv"));
        let q = self.host.queue_station();
        self.set_prompt("queue", &[("Y", &q.short, !q.loading), ("X", "Skip", true)], q.enabled, occupied.contains_key("queue"));
        let shelf_live = !self.host.shelf_games().is_empty();
        self.featured_visible = shelf_live && occupied.contains_key("shelf");
        let shelf_enabled = occupied.get("shelf").map_or(shelf_live, |s| s.enabled);
        self.set_prompt("shelf", &[("Y", "Play now", true), ("X", "Queue", true), ("R3", "All games", true)], shelf_enabled, occupied.contains_key("shelf"));
        self.bumpers_visible = occupied.contains_key("shelf") && self.host.shelf_games().len() > 1;
        let playing = self.host.party["now_playing"]["playing"].as_bool().unwrap_or(false);
        // While it moves the row is the balance: whoever holds X stands in
        // front of the jukebox's own screen.
        let balance = self.crossfade.shown(self.time).map(|v| format!("Music {:.0}%   Games {:.0}%", 100.0 - v / 2.0, v / 2.0));
        let music: Vec<(&str, &str, bool)> = if let Some(balance) = &balance { vec![(if self.crossfade.by.is_some() { "LS" } else { "X" }, balance, true)] } else if self.host.has_track() {
            let mut keys = vec![("LB", "Previous", true), ("Y", if playing { "Pause" } else { "Play" }, true)];
            if self.host.game_volume().is_some() { keys.push(("X", "Crossfade", true)); }
            keys.push(("RB", "Next", true));
            keys
        } else { vec![("Y", "Play", true)] };
        self.set_prompt("music", &music, true, occupied.contains_key("music1"));
        let privacy = if self.host.public { "Private" } else { "Public" };
        self.set_prompt("privacy", &[("Y", privacy, true)], true, occupied.contains_key("privacy"));
        let exit = if mouse_only.as_deref() == Some("exit") { if self.mouse_quit_armed() { "Click again to quit" } else { "Quit Splitscreen Club" } }
            else if self.last_one_out() { if self.mouse_quit_armed() { "Press again to quit" } else { "Quit Splitscreen Club" } } else { "Leave" };
        self.set_prompt("exit", &[("Y", exit, true)], true, occupied.contains_key("exit"));
        self.set_prompt("couch", &[("Y", if newcomer { "Take a break" } else { "Back in the game" }, true)], true, occupied.contains_key("couch"));
        // Over the JOIN sign, for whoever stands on the ledge under it.
        self.set_prompt("visit", &[("Y", "Enter a code", true)], true, occupied.contains_key("visit") && !self.visit.open);
        let keyed_join = matches!(self.join_with, crate::live::JoinWith::Key(_));
        for (name, p) in self.prompts.iter_mut() {
            let mouse = mouse_only.as_deref() == Some(name.as_str());
            let hover = if mouse { self.mouse.hover.as_ref().and_then(|h| h.1.clone()) } else { None };
            if p.mouse != mouse || p.hover != hover { p.mouse = mouse; p.hover = hover; self.screens_dirty = true; }
            let half = if keys.contains_key(name) { halves.get(name).copied().flatten() } else { everyone_keys };
            // Left and right halves at one place: neither's keys fit both.
            let k = keys.get(name).copied().unwrap_or(everyone_keys.is_some()) && half.is_some();
            let half = half.unwrap_or(0);
            // The join prompt without a controller: the whole keyboard's key.
            let (k, half) = if name == "join" && keyed_join { (true, 0) } else { (k, half) };
            if p.keys != k || p.half != half { p.keys = k; p.half = half; self.screens_dirty = true; }
        }
        let waiting = self.host.pending_profiles().len();
        for i in 0..game_room_sim::layout::PROFILE_DOORS.len() {
            let key = format!("door{i}");
            let nudge = unlinked && i < waiting && !occupied.contains_key(&key);
            if nudge { self.nudges.insert(key.clone()); }
            let enabled = nudge || occupied.get(&key).is_some_and(|s| s.enabled);
            let swap = occupied.get(&key).is_some_and(|s| s.hold);
            let was = self.prompt_active.get(&key).copied().unwrap_or(false);
            self.set_prompt(&key, &[("Y", if swap { "Hold to swap" } else { "Pick up" }, true)], enabled, occupied.contains_key(&key) || nudge);
            self.tuck_prompt(&key, nudge, was);
            let charge = self.holds.iter().filter(|(_, h)| h.0 == key).map(|(id, _)| self.hold_charge(id)).fold(0.0, f32::max);
            self.hold_prompt(&key, "Y", charge);
        }
        let join_hint = self.profiles.is_empty() && (self.host.demo || self.client.as_ref().is_some_and(|c| c.connected));
        match self.join_with {
            crate::live::JoinWith::Pad => {
                let join = join_hint || self.mood.pad_activity > 0.0;
                self.set_prompt("join", &[("A", "Join", true)], true, join);
            }
            // No controller: the keyboard's join key, as a keycap. Enter
            // until someone plays on it, then G for a second player there.
            crate::live::JoinWith::Key(key) => {
                let join = join_hint || key == "JOIN2" || self.key_activity > 0.0;
                let label = if key == "JOIN2" { "Join player 2" } else { "Join" };
                self.set_prompt("join", &[(key, label, true)], true, join);
            }
            crate::live::JoinWith::Nobody => self.set_prompt("join", &[("A", "Join", true)], true, false),
        }
    }

    /// Fire a hold once Y has stayed down long enough at the same door.
    pub fn update_holds(&mut self) {
        for id in self.holds.keys().cloned().collect::<Vec<_>>() {
            let station = self.station_for(&id);
            let held = self.held.get(&id).copied().unwrap_or(0) & BTN_Y != 0;
            let same = station.as_ref().is_some_and(|s| s.id == self.holds[&id].0 && s.hold);
            if self.world.player(&id).is_none() || !held || !same { self.holds.remove(&id); }
            else if self.hold_charge(&id) >= 1.0 { self.holds.remove(&id); self.use_station(&id, false); }
        }
    }

    pub fn hold_charge(&self, id: &str) -> f32 { self.holds.get(id).map_or(0.0, |h| ((self.time - h.1) / HOLD_SECONDS).clamp(0.0, 1.0)) }

    /// Badges over items someone can pick up (and ones just picked up).
    /// With each, the keyboard half of the (first) player who can: their
    /// key shows instead of B ([`Lobby::keyboard_half`]).
    pub fn pickup_hint_items(&self) -> Vec<(u32, world::Kind, Option<u8>)> {
        let mut out: Vec<(u32, world::Kind, Option<u8>)> = vec![];
        for (i, p) in self.world.players.iter().enumerate() {
            if self.menus.contains_key(&p.id) { continue; }
            if let Some(k) = self.world.pickup_target(i) {
                let item = &self.world.items[k];
                if !out.iter().any(|o| o.0 == item.id) { out.push((item.id, item.kind, self.keyboard_half(&p.id))); }
            }
        }
        out
    }
}

pub fn short(value: &str, length: usize) -> String {
    if value.chars().count() <= length { value.into() } else { value.chars().take(length - 1).collect::<String>() + "…" }
}

fn path_part(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).collect() }

/// demo.gd's offline party: six players, a library, a queue, music, doors.
pub fn demo_party(count: usize, names: &[&str], colors: &[&str], skins: &[&str]) -> (Value, Value) {
    let players: Vec<Value> = (0..count).map(|i| json!({"id": format!("p{i}"), "name": names[i % names.len()], "color": colors[i % colors.len()],
        "skin_color": skins[i % skins.len()], "avatar": crate::face::demo(i), "couch": i})).collect();
    let seats: Vec<Value> = (0..count).map(|i| json!({"index": i, "occupant": {"kind": "local", "player_id": format!("p{i}")}, "controller": format!("demo:{i}")})).collect();
    let library = json!([
        {"id": "spaceracer", "title": "Space Racer", "color": "#38d6ff", "players": "1-8", "max_players": 8},
        {"id": "ballkickers", "title": "Ball Kickers", "color": "#3ddc97", "players": "2-8", "max_players": 8},
        {"id": "downhill-rush", "title": "Downhill Rush", "color": "#ffb454", "players": "1-4", "max_players": 4},
        {"id": "god-game", "title": "God Game", "color": "#ff4f8b", "players": "2-6", "max_players": 6, "play_with": "controller_or_phone", "min_phones": 1},
        {"id": "hexstead", "title": "Hexstead", "color": "#e8c14a", "players": "2-6", "min_players": 2, "max_players": 6, "play_with": "phone"},
        {"id": "blast-party", "title": "Blast Party", "color": "#a78bfa", "players": "2-4", "max_players": 4},
    ]);
    let phones: Vec<&str> = ["p0", "p2", "p3"].into_iter().filter(|id| players.iter().any(|p| p["id"] == *id)).collect();
    let party = json!({"players": players, "seats": seats, "library": library,
        "playlist": {"entries": if count == 0 { json!([]) } else { json!([{"game": "spaceracer", "title": "Space Racer"}, {"game": "ballkickers", "title": "Ball Kickers"},
            {"game": "god-game", "title": "God Game"}, {"game": "blast-party", "title": "Blast Party"}]) }},
        "presence": [], "phones": phones,
        "warm_session": {"game": "spaceracer", "phase": "preparing", "progress": 64, "progress_label": "Loading"},
        "now_playing": {"title": "Midnight City", "artist": "M83", "playing": true, "source": "Spotify"}, "game_volume": 100});
    let links = json!({"room": {"room_code": "KJX4", "pending": [
        {"id": "pend1", "profile": {"display_name": "Sanne", "skin_color": "#edc59a", "avatar": crate::face::demo(8)}},
        {"id": "pend2", "profile": {"display_name": "Thijs", "skin_color": "#b77b50", "avatar": crate::face::demo(9)}},
        {"id": "pend3", "profile": {"display_name": "Lotte", "skin_color": "#f0d2b4", "avatar": crate::face::demo(10)}}]}, "linked": {}});
    (party, links)
}
