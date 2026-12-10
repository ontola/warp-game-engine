//! Online couches in the browser host (engine/docs/online.md): every Luau
//! game this page starts is open to other couches at once. The way in is
//! the room's own code and QR code: on a computer that can host (WebGPU,
//! a mouse), the join link (`/?r=CODE`, `/join?room=CODE`) opens
//! `/play/?follow=CODE`, and that page follows whatever game this one
//! plays, and the next one too. A phone still joins as a controller.
//!
//! The page holds one WebRTC link for its whole life, signalled in room
//! `club-CODE` (gamenight-cloud signal.rs), and hands each game a side of
//! it. Page messages (`Down::Lobby`, JSON): `{"game": FOLDER}` when the
//! host's game changes, sent again to a couch that connects later.

use serde_json::{json, Value};
use std::cell::RefCell;
use warp::online::{Down, FollowLink, HostLink, Shared};
use wasm_bindgen::{closure::Closure, JsCast};

enum Page {
    Off,
    /// This page hosts: its link, the game on offer and the couches told
    /// about it; each couch's people and what each was last sent of the others.
    Host { link: Shared<dyn HostLink>, game: Option<String>, told: Vec<u64>, people: Vec<(u64, Vec<Value>)>, sent: Vec<(u64, String, web_time::Instant)> },
    /// This page follows a host's room: the game it was told to play, and
    /// this couch's people as last sent to the host.
    Follow { link: Shared<dyn FollowLink>, code: String, game: Option<String>, gone: bool, sent: Option<(String, web_time::Instant)> },
}

/// How often a couch's people go out again unchanged (a message sent while
/// the link was still connecting is lost).
const PEOPLE_AGAIN: std::time::Duration = std::time::Duration::from_secs(3);

/// This page's own players as other couches see them in their room: the
/// look only (no seat, no couch place), ids starting with `prefix`.
fn own_people(prefix: &str) -> Vec<Value> {
    let (players, poses) = super::page::with(|h| (h.party["players"].as_array().cloned().unwrap_or_default(), h.poses.clone()));
    players.iter().map(|p| {
        let id = p["id"].as_str().unwrap_or_default();
        let mut v = json!({
            "id": format!("{prefix}{id}"),
            "name": p["name"], "color": p["color"], "skin_color": p["skin_color"], "avatar": p["avatar"],
        });
        // Where they stand, rounded (a message only goes out when it changed).
        if let Some(pose) = poses.get(id) { v["pose"] = json!(pose.map(|x| (x * 100.0).round() / 100.0)); }
        v
    }).collect()
}

/// The room shows `others` after its own players, standing where their
/// couch says (`pose`, which alone doesn't rebuild the party).
fn show_others(mut others: Vec<Value>) {
    let mut poses = std::collections::HashMap::new();
    for p in &mut others {
        let Some(pose) = p.as_object_mut().and_then(|o| o.remove("pose")) else { continue };
        let Some(a) = pose.as_array().filter(|a| a.len() == 5) else { continue };
        let mut q = [0.0; 5];
        for (i, x) in a.iter().enumerate() { q[i] = x.as_f64().unwrap_or(0.0); }
        if let Some(id) = p["id"].as_str() { poses.insert(id.to_string(), q); }
    }
    super::page::with(|h| {
        h.remote_poses.retain(|id, _| poses.contains_key(id));
        for (id, q) in poses { h.remote_poses.insert(id, q); }
        if h.others != others {
            // (engine/tools/follow-smoke.cjs waits for this line.)
            app::web::log(&format!("online: the room shows {} people from other couches", others.len()));
            h.others = others;
            h.dirty = true;
        }
    });
}

thread_local! {
    static PAGE: RefCell<Page> = const { RefCell::new(Page::Off) };
    /// The Game Room's online switch: Private (the default since Joep's
    /// choice on 29 November 2026) or Public, which offers the room to
    /// signed-in strangers.
    static PUBLIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The online switch was thrown. Private and Public both take anyone
/// with the code or QR; Public will also list the room for strangers (the
/// "play with strangers" button, not built yet).
pub(crate) fn set_public(public: bool) {
    PUBLIC.with(|p| p.set(public));
    app::web::log(&format!("online: the room is {}", if public { "public" } else { "private" }));
}

pub(crate) fn public() -> bool { PUBLIC.with(|p| p.get()) }

/// What the cloud poll says about strangers (cloud relay.rs `Open`): with
/// the switch on Public, this page hosts and is offered to signed-in
/// strangers ("Play with strangers", strangers.js) with the game it plays
/// and the couches here now. Null: Private, following another room, or off.
pub(crate) fn open_to_strangers(code: &str) -> Value {
    if !public() || off() || code.is_empty() || following() { return Value::Null; }
    ensure_host(code);
    PAGE.with(|p| match &*p.borrow() {
        Page::Host { link, game, .. } => json!({"game": game, "couches": link.state().clients.len()}),
        _ => Value::Null,
    })
}

fn signal_room(code: &str) -> String { format!("club-{}", code.to_ascii_uppercase()) }

fn off() -> bool { warp::web::param("online").as_deref() == Some("off") }

/// At the page's start: `?follow=CODE` follows that room (its games); this
/// page hosts once its room has a code. `?online=off` keeps it local.
pub(crate) fn start() {
    if off() { return; }
    if let Some(code) = warp::web::param("follow") {
        match warp::online_web::Client::join(&signal_room(&code)) {
            Ok(c) => {
                let link: Shared<dyn FollowLink> = Shared::new(Box::new(c));
                PAGE.with(|p| *p.borrow_mut() = Page::Follow { link, code: code.clone(), game: None, gone: false, sent: None });
                app::web::log(&format!("online: following room {code}"));
                // Phones on this couch join that same room.
                super::cloud::show_followed(&code);
                // The switch back (Joep: by device, with a switch both ways).
                if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                    if let Some(a) = doc.get_element_by_id("as-controller") { let _ = a.set_attribute("href", &format!("/app/?room={}", code.to_ascii_uppercase())); }
                    if let Some(root) = doc.document_element() { let _ = root.set_attribute("data-following", ""); }
                }
            }
            Err(e) => app::web::log(&format!("online: could not follow {code}: {e}")),
        }
    }
    // Ten times a second, also while a game has the screen (the room's
    // tick is parked then): people walking in the room go out with it.
    let tick = Closure::<dyn FnMut()>::new(tick);
    if let Some(w) = web_sys::window() {
        let _ = w.set_interval_with_callback_and_timeout_and_arguments_0(tick.as_ref().unchecked_ref(), 100);
    }
    tick.forget();
}

/// This page follows another couch's games: its own Play goes nowhere.
pub(crate) fn following() -> bool { PAGE.with(|p| matches!(*p.borrow(), Page::Follow { .. })) }

/// A Luau game loaded: open it to other couches, or follow the host's.
pub(crate) fn loaded(folder: &str, code: &str, cfg: &mut app::Config, game: &mut warp::LuaGame) {
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        if matches!(*p, Page::Off) && !off() && !code.is_empty() {
            match warp::online_web::Host::start(&signal_room(code)) {
                Ok(h) => *p = Page::Host { link: Shared::new(Box::new(h)), game: None, told: Vec::new(), people: Vec::new(), sent: Vec::new() },
                Err(e) => { app::web::log(&format!("online: could not open the game to others: {e}")); return; }
            }
        }
        match &mut *p {
            Page::Off => {}
            Page::Host { link, game: on, told, .. } => {
                game.host_with(link.host_side());
                *on = Some(folder.to_string());
                told.clear();
                app::web::log(&format!("online: {folder} is open to other couches (room {code})"));
            }
            Page::Follow { link, game: on, .. } => {
                if on.as_deref() != Some(folder) { return; }
                game.follow_with(link.follow_side(), cfg.size);
                cfg.tick_hz = game.cfg.tick_rate / warp::online::send_every(game.cfg.tick_rate) as f32;
            }
        }
    });
}

/// Open the room to other couches (this page hosts) once it has a code.
fn ensure_host(code: &str) {
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        if !matches!(*p, Page::Off) || off() || code.is_empty() { return; }
        match warp::online_web::Host::start(&signal_room(code)) {
            Ok(h) => *p = Page::Host { link: Shared::new(Box::new(h)), game: None, told: Vec::new(), people: Vec::new(), sent: Vec::new() },
            Err(e) => app::web::log(&format!("online: could not open the game to others: {e}")),
        }
    });
}

/// A Rust game that plays online itself (rollback, app::net): the page's
/// couches for it, or None (off, or following a host that plays another).
pub(crate) fn wire_for(folder: &str, code: &str) -> Option<Box<dyn app::net::Wire>> {
    ensure_host(code);
    PAGE.with(|p| match &mut *p.borrow_mut() {
        Page::Off => None,
        Page::Host { link, game, told, .. } => {
            *game = Some(folder.to_string());
            told.clear();
            app::web::log(&format!("online: {folder} is open to other couches (room {code})"));
            Some(Box::new(HostWire { side: link.host_side(), shared: link.clone() }) as Box<dyn app::net::Wire>)
        }
        Page::Follow { link, game, .. } => {
            if game.as_deref() != Some(folder) { return None; }
            Some(Box::new(FollowWire { side: link.follow_side(), closed: false }) as Box<dyn app::net::Wire>)
        }
    })
}

struct HostWire { side: Box<dyn HostLink>, shared: Shared<dyn HostLink> }

impl app::net::Wire for HostWire {
    fn hosting(&self) -> bool { true }
    fn send(&mut self, data: Vec<u8>) {
        // (The list first: the state stays borrowed for a loop's whole head.)
        let clients = self.shared.state().clients.clone();
        for c in clients { self.side.send(c, Down::Game { from: 0, data: data.clone() }); }
    }
    fn poll(&mut self) -> Vec<(u64, Vec<u8>)> {
        let mut got = Vec::new();
        while let Some(ev) = self.side.poll() {
            if let warp::online::LinkEvent::Message(c, warp::online::Up::Game(data)) = ev {
                // Passed on to every other couch.
                let clients = self.shared.state().clients.clone();
                for o in clients {
                    if o != c { self.side.send(o, Down::Game { from: c, data: data.clone() }); }
                }
                got.push((c, data));
            }
        }
        got
    }
    fn couches(&self) -> Vec<u64> { let c = self.shared.state().clients.clone(); c }
}

struct FollowWire { side: Box<dyn FollowLink>, closed: bool }

impl app::net::Wire for FollowWire {
    fn hosting(&self) -> bool { false }
    fn send(&mut self, data: Vec<u8>) { self.side.send(warp::online::Up::Game(data)); }
    fn poll(&mut self) -> Vec<(u64, Vec<u8>)> {
        let mut got = Vec::new();
        loop {
            match self.side.poll() {
                warp::online::Got::Msg(Down::Game { from, data }) => got.push((from, data)),
                warp::online::Got::Msg(_) => {}
                warp::online::Got::Empty => break,
                warp::online::Got::Closed => { self.closed = true; break; }
            }
        }
        got
    }
    fn couches(&self) -> Vec<u64> { Vec::new() }
    fn closed(&self) -> bool { self.closed }
}

/// A game this page started that cannot go online (an HTML or Rust game).
/// Another couch is here (following this page, or this page following
/// one): a game then loads on this page's thread, where the link is.
pub(crate) fn couches() -> bool {
    PAGE.with(|p| match &*p.borrow() {
        Page::Off => false,
        Page::Host { link, .. } => !link.state().clients.is_empty(),
        Page::Follow { .. } => true,
    })
}

/// The other couches start it too, each on its own (Joep, 8 December:
/// starting a game on one couch started nothing on the other).
pub(crate) fn local_game(folder: &str) {
    PAGE.with(|p| if let Page::Host { link, game, told, .. } = &mut *p.borrow_mut() {
        link.set_in_game(false);
        if game.as_deref() != Some(folder) { *game = Some(folder.to_string()); told.clear(); }
    });
}

thread_local! {
    /// The game being started was picked on another couch (online `play`).
    static OTHER_PICK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The game being started was picked on another couch: it counts that
/// couch's people too, so this one's own count doesn't stop it.
pub(crate) fn picked_by_other_couch() -> bool { OTHER_PICK.with(|o| o.get()) }

/// Play on a couch that follows another: the host starts the game for
/// every couch (true: asked, don't start here). The host's own pick, sent
/// here, starts as usual.
pub(crate) fn ask_host(game: &str, folder: &str) -> bool {
    PAGE.with(|p| match &mut *p.borrow_mut() {
        Page::Follow { link, game: told, gone: false, .. } if told.as_deref() != Some(folder) => {
            link.send(warp::online::Up::Lobby(json!({"play": game}).to_string()));
            app::web::log(&format!("online: asked the host to play {game}"));
            true
        }
        _ => false,
    })
}

/// The game went off screen (Back: paused) or came back (Resume). Every
/// couch goes along (Joep, 8 December: going to the lobby and back should
/// sync between players): the host tells the others, a follower tells the
/// host, which tells everyone.
pub(crate) fn on_screen(on: bool) {
    let screen = json!({"screen": if on { "game" } else { "room" }}).to_string();
    let echo = APPLYING.with(std::cell::Cell::get);
    PAGE.with(|p| match &*p.borrow() {
        Page::Host { link, game: Some(_), .. } => {
            link.set_in_game(on);
            // The clients first: state() holds the link borrowed for as long
            // as its guard lives, and send() borrows it again (a for loop's
            // head keeps it alive: Back on a host with a follower panicked).
            let clients = link.state().clients.clone();
            for c in clients { link.send(c, Down::Lobby(screen.clone())); }
        }
        Page::Follow { link, game: Some(_), gone: false, .. } => {
            link.set_in_game(on);
            if !echo { link.send(warp::online::Up::Lobby(screen.clone())); }
        }
        _ => {}
    });
}

thread_local! {
    /// A screen change another couch made is being applied here.
    static APPLYING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Another couch went to the room or back into the game: this one too.
fn apply_screen(screen: &str) {
    APPLYING.with(|a| a.set(true));
    match screen {
        "room" => { app::web::log("online: another couch went to the room"); super::page::back_to_room(); }
        "game" => { app::web::log("online: another couch went back into the game"); super::page::resume(); }
        _ => {}
    }
    APPLYING.with(|a| a.set(false));
}

fn tick() {
    // Open the room to other couches as soon as it has a code, also while
    // it sits in the lobby: a follower ("Play on this screen") then joins
    // and waits for the next game instead of finding nobody to follow.
    if PAGE.with(|p| matches!(*p.borrow(), Page::Off)) && !off() {
        let code = super::page::with(|h| h.cloud.room_code().to_string());
        ensure_host(&code);
    }
    let mut start = None;
    let mut own = None;
    let mut play = None;
    let mut screen = None;
    PAGE.with(|p| match &mut *p.borrow_mut() {
        Page::Off => {}
        Page::Host { link, game, told, people, sent } => {
            let clients = link.state().clients.clone();
            // Each couch says who sits on it: they stand in this room, and
            // every couch sees everyone else's.
            for (c, text) in link.poll_lobby() {
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                if let Some(g) = v["play"].as_str() { play = Some(g.to_string()); continue; }
                if let Some(sc) = v["screen"].as_str() { screen = Some(sc.to_string()); continue; }
                let Some(list) = v["people"].as_array() else { continue };
                let mine: Vec<Value> = list.iter().map(|p| { let mut p = p.clone(); p["id"] = json!(format!("c{c}-{}", p["id"].as_str().unwrap_or_default())); p }).collect();
                match people.iter_mut().find(|(k, _)| *k == c) { Some(e) => e.1 = mine, None => people.push((c, mine)) }
            }
            people.retain(|(c, _)| clients.contains(c));
            sent.retain(|(c, _, _)| clients.contains(c));
            show_others(people.iter().flat_map(|(_, l)| l.clone()).collect());
            let host = own_people("h-");
            for &c in &clients {
                let others: Vec<Value> = host.iter().cloned().chain(people.iter().filter(|(k, _)| *k != c).flat_map(|(_, l)| l.clone())).collect();
                let text = json!({"others": others}).to_string();
                let due = match sent.iter().find(|(k, _, _)| *k == c) { Some((_, t, at)) => *t != text || at.elapsed() > PEOPLE_AGAIN, None => true };
                if !due { continue; }
                link.send(c, Down::Lobby(text.clone()));
                sent.retain(|(k, _, _)| *k != c);
                sent.push((c, text, web_time::Instant::now()));
            }
            told.retain(|c| clients.contains(c));
            let Some(g) = game.clone() else { return };
            let new: Vec<u64> = clients.into_iter().filter(|c| !told.contains(c)).collect();
            for c in new {
                // A player's own game: the follower fetches it by its link.
                let mut msg = json!({"game": g});
                if let Some(files) = super::page::own_files(&g) { msg["files"] = json!(files); }
                link.send(c, Down::Lobby(msg.to_string()));
                told.push(c);
            }
        }
        Page::Follow { link, code, game, gone, sent } => {
            // Who sits on this couch, for the host's room and the others.
            let text = json!({"people": own_people("")}).to_string();
            if !*gone && sent.as_ref().is_none_or(|(t, at)| *t != text || at.elapsed() > PEOPLE_AGAIN) {
                link.send(warp::online::Up::Lobby(text.clone()));
                *sent = Some((text, web_time::Instant::now()));
            }
            for (_, text) in link.poll_lobby() {
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                if let Some(sc) = v["screen"].as_str() { screen = Some(sc.to_string()); }
                if let Some(list) = v["others"].as_array() { show_others(list.clone()); }
                if let Some(g) = v["game"].as_str() {
                    // A player's own game comes again when the host
                    // reloaded it (changed by the Assistant): fetch it anew.
                    if let Some(files) = v["files"].as_str() {
                        *game = Some(g.to_string());
                        own = Some((g.to_string(), files.to_string()));
                    } else if game.as_deref() != Some(g) {
                        *game = Some(g.to_string());
                        start = Some(g.to_string());
                    }
                }
            }
            if link.closed() && !*gone {
                *gone = true;
                show_others(Vec::new());
                app::web::log(&format!("online: room {code} is not playing online"));
                // Nobody plays online under that code (a desktop host, or
                // it ended before a game): join it as a controller instead.
                if game.is_none() {
                    if let Some(w) = web_sys::window() { let _ = w.location().replace(&format!("/app/?room={}", code.to_ascii_uppercase())); }
                }
            }
        }
    });
    if let Some(sc) = screen { apply_screen(&sc); }
    if let Some(g) = play {
        app::web::log(&format!("online: another couch picked {g}"));
        OTHER_PICK.with(|o| o.set(true));
        super::page::start(g);
        OTHER_PICK.with(|o| o.set(false));
    }
    if let Some(g) = start {
        app::web::log(&format!("online: the host plays {g}"));
        super::page::start(g);
    }
    if let Some((g, files)) = own {
        app::web::log(&format!("online: the host plays its own game {g}"));
        super::page::start_own(g, files);
    }
}
