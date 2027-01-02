//! The Splitscreen Club host that runs in the same program as the Game
//! Room: in a browser page (built by `engine/tools/build-web.py --warp`,
//! its page in `web/`) and in the Android app (lobbies/game-room/android
//! depends on this crate). Native desktop builds compile it empty: there
//! the GameNight daemon is the host.
//!
//! Splitscreen Club in a browser: the Game Room first, then the Luau games
//! on its shelf, all on one engine download (`engine/tools/build-web.py
//! --warp`). A small host lives in the page: the room's commands (Play,
//! queue, skip, resume, door pickups) go to it instead of a Splitscreen
//! Club host, it loads the game with warp::web and switches to it, and Back
//! (or the game's own Quit) brings the room back without reloading it. Back
//! pauses the game: the TV offers Resume, as at home. Through the cloud
//! room (cloud.rs) phones join with the room code or QR code, wait at the
//! doors with their profile, and pick the next game.
//!
//! A device that presses a button takes a free seat or joins as a new
//! player; a pad that stays gone leaves after the room's 30 s.
//!
//! `?players=N` seats at the start (default none: the room asks for a
//! controller or the QR code until someone joins), `?game=NAME` starts in that game instead of the room,
//! `?cloud=URL` the Splitscreen Club cloud (default: the page's own origin;
//! `?cloud=off` plays without one). See engine/docs/browser.md.
//!
//! The same host runs natively in the Android app (lobbies/game-room/android,
//! engine/docs/android-host.md): app::web is the Android shell there, the
//! page's HTML hints are lines over the picture (app::android::banner) and
//! the address's query is the intent's `query` extra.

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod builtin;
#[cfg(target_arch = "wasm32")]
mod html_game;
#[cfg(target_arch = "wasm32")]
mod online;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod cloud;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod mods;
#[cfg(target_arch = "wasm32")]
mod worker_game;
#[cfg(any(test, target_arch = "wasm32"))]
mod quality;
#[cfg(any(test, target_arch = "wasm32"))]
mod up_next;

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub mod page {
    use app::{Buttons, Config, Controls, Device, Draw, Frame, Game};
    use game_room::live::Lobby;
    use serde_json::{json, Value};
    use std::cell::RefCell;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Shelf colours for the games, in library order.
    const COLORS: [&str; 6] = ["#38d6ff", "#3ddc97", "#ffb454", "#ff4f8b", "#e8c14a", "#a78bfa"];
    /// Colours for players who join with a pad, by seat.
    const PLAYER_COLORS: [&str; 8] = ["#e36c76", "#49b8bc", "#d7ad43", "#a67bdd", "#4daf7c", "#cf7aaf", "#5b8def", "#f08c4a"];
    /// Skins for players who join, by seat (the demo party's).
    const SKINS: [&str; 6] = ["#f5e9be", "#d99b72", "#efc39a", "#905c40", "#bf855b", "#654332"];
    /// The most seats a table has.
    const MAX_SEATS: usize = 8;

    /// The page's host: the party the room shows, and the screens not on screen.
    #[derive(Default)]
    pub(crate) struct Host {
        pub(crate) party: Value,
        /// The party changed since the room last saw it.
        pub(crate) dirty: bool,
        /// The room's links (room code, QR code, profiles at the doors) and
        /// whether the room has seen them.
        pub(crate) links: Value,
        pub(crate) links_dirty: bool,
        /// People on the other couches of this online room (online.rs),
        /// shown in the room after this page's own players.
        pub(crate) others: Vec<Value>,
        /// Since when the room shows a game that could not start
        /// (party `load_error`): it goes after a while, or with the next game.
        load_error_at: Option<web_time::Instant>,
        /// Where this page's own players stand in the room ([x, y, vx, vy,
        /// facing] by party id), sent to the other couches with their look.
        pub(crate) poses: std::collections::HashMap<String, [f64; 5]>,
        /// Where the other couches' people stand, as last told (moved on by
        /// their speed between messages): the room walks them there.
        pub(crate) remote_poses: std::collections::HashMap<String, [f64; 5]>,
        /// Where this page starts in the demo faces and skins: random, so two
        /// browsers (two couches in one online room) don't share a face.
        look_offset: usize,
        /// Each player's look before a phone profile replaced it.
        pub(crate) own_looks: Vec<Value>,
        /// The room, while a game has the screen.
        room: Option<app::web::Parked>,
        /// A game Back paused, while the room has the screen.
        paused: Option<(String, app::web::Parked)>,
        /// The game on screen (its store id); None: the room.
        pub(crate) on_screen: Option<String>,
        /// A game being fetched and loaded.
        pub(crate) loading: Option<String>,
        /// A direct link whose content preset needs the browser's GPU.
        #[cfg(target_arch = "wasm32")]
        after_gpu: Option<String>,
        /// A game picked while nobody had joined: its files are fetched
        /// ahead, and it starts once there are players enough.
        waiting: Option<String>,
        pub(crate) players: usize,
        /// The remaining starting seats. Only a controller timeout keeps
        /// one reserved, and later joins never inherit that reservation.
        base: usize,
        /// The device on each seat; None: free (the next device pressing a
        /// button takes it).
        pub(crate) bound: Vec<Option<Device>>,
        /// Seats of players who play on their phone alone (the cloud's
        /// "phone seat"): no device takes them.
        pub(crate) phone: Vec<bool>,
        /// The next new player's id number (ids stay when others leave).
        next_id: usize,
        pub(crate) cloud: super::cloud::Cloud,
        /// A key pressed since the room last ticked (its buttons).
        key: Option<u32>,
        /// The room log for the cloud room's phones, oldest first (its
        /// `activity`), and the next line's id.
        pub(crate) activity: Vec<Value>,
        activity_id: u64,
        /// Back held in the room: since when (or the last chord), and whether B armed leaving.
        backs: Vec<(Device, web_time::Instant, bool)>,
        /// The last bug report (Back + Y, F4): one per press.
        bug_at: Option<web_time::Instant>,
        /// Pads not playing with their stick pushed, and whether one was
        /// heard since the room last ticked (the table's pads jiggle).
        pushed: Vec<Device>,
        pad_heard: bool,
        /// Pads this page has heard from: a new one in a game gets the join hint.
        seen: Vec<Device>,
        /// Enter held on the keyboard while nobody plays on it.
        kb_enter: bool,
        /// The game whose keyboard hint is due, and when ([`keyboard_game_hint`]).
        kb_hint: Option<(String, web_time::Instant)>,
        /// The first game's Back hint, waiting for that game's first frame
        /// on screen: the game and [`app::web::on_screen_count`] at its start.
        back_hint: Option<(String, u64)>,
        /// The keyboard (or keyboard half) that last pressed a key: the one
        /// a new pad takes over when two share the keyboard.
        last_keys: Option<Device>,
        /// G was pressed on the loading page too: once the keyboard player
        /// is seated, a second one joins on the keyboard ([`share_keyboard`]).
        early_share: bool,
        /// A chord to run when the room ticks.
        chord: Option<Chord>,
        /// Games started, oldest first (Back + LB plays the last again).
        played: Vec<String>,
        /// Covers fetched for the room's catalog: (game id, PNG).
        covers: Vec<(String, Vec<u8>)>,
        /// Gameplay screenshots fetched for the room's TV: (game id, PNG).
        shots: Vec<(String, Vec<u8>)>,
        /// Pads connected that play for nobody: on the room's table.
        idle_pads: usize,
        /// The open beta on screen and since when (the table is asked about
        /// it once it was played a while, [`BETA_PLAY`]).
        beta_started: Option<(String, web_time::Instant)>,
        /// Betas this page already asked the table about.
        beta_asked: Vec<String>,
    }

    /// How long a beta is played before the table is asked how it was.
    const BETA_PLAY: std::time::Duration = std::time::Duration::from_secs(60);

    thread_local! { static HOST: RefCell<Host> = RefCell::new(Host::default()); }

    pub(crate) fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R { HOST.with(|h| f(&mut h.borrow_mut())) }

    pub(crate) fn game_meta<'a>(party: &'a Value, game: &str) -> Option<&'a Value> {
        party["library"].as_array()?.iter().find(|g| g["id"] == game || g["folder"] == game)
    }

    fn min_players(party: &Value, game: &str) -> usize {
        game_meta(party, game).and_then(|g| g["min_players"].as_u64()).unwrap_or(1) as usize
    }

    /// Whether `players` people are enough for `game`, with the bots it
    /// brings (Stack Together: one person and its bot).
    pub(crate) fn fits(party: &Value, game: &str, players: usize) -> bool {
        unfit_reason(party, game, players).is_none()
    }

    /// Why `players` people can't start `game` now, for phones (the room
    /// poll's `failure`; the app shows it instead of Add to queue), or None
    /// when they can.
    pub(crate) fn unfit_reason(party: &Value, game: &str, players: usize) -> Option<String> {
        let max = game_meta(party, game).and_then(|g| g["max_players"].as_u64()).unwrap_or(8) as usize;
        let bots = game_meta(party, game).and_then(|g| g["bots"].as_u64()).unwrap_or(0) as usize;
        let min = min_players(party, game);
        if players == 0 { return Some("Nobody at the table yet".into()); }
        if players + bots < min { return Some(format!("Needs {min} players")); }
        if players > max { return Some(format!("Up to {max} players")); }
        if !input_fits(party, game) {
            return Some(if players >= 2 { "Not for two on one keyboard".into() } else { "Plays with a controller".into() });
        }
        None
    }

    /// Whether the input at hand plays `game` (as the room's host.rs
    /// input_fits): with only keyboards seated, the game must take keys,
    /// and two on one keyboard only a game with `shared_keyboard` 2.
    fn input_fits(party: &Value, game: &str) -> bool {
        let controllers: Vec<&str> = party["seats"].as_array().into_iter().flatten()
            .filter(|s| s["occupant"].get("player_id").is_some_and(|v| !v.is_null())).map(|s| s["controller"].as_str().unwrap_or("")).collect();
        if controllers.is_empty() || !controllers.iter().all(|c| c.contains(":keyboard")) { return true; }
        let Some(g) = game_meta(party, game) else { return true };
        let shared = g["shared_keyboard"].as_u64().unwrap_or(1) as usize;
        if controllers.len() >= 2 { shared >= controllers.len() } else { g["keyboard"] == true || g["mouse"] == true || shared >= 2 }
    }

    fn title(party: &Value, game: &str) -> String {
        game_meta(party, game).and_then(|g| g["title"].as_str()).unwrap_or(game).to_string()
    }

    fn set_session(h: &mut Host, game: Option<&str>, phase: &str) {
        warp::web::reset_story_edit();
        #[cfg(target_arch = "wasm32")]
        if let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) {
            let _ = match game.filter(|_| phase == "running") {
                Some(id) => root.set_attribute("data-playing", id),
                None => root.remove_attribute("data-playing"),
            };
        }
        // One id per session, kept over pause and resume (the cloud's insights count it).
        let id = match &h.party["active_session"] { s if game.is_some_and(|g| s["game"] == g) => s["id"].clone(), _ => json!(super::cloud::uuid()) };
        h.party["active_session"] = match game { Some(g) => json!({"id": id, "game": g, "phase": phase}), None => Value::Null };
        // Its clock: play time and frames per hardware, sent with the poll (cloud.rs).
        let clock = match phase { "running" => splitscreen_club::perf::Phase::Running, "paused" => splitscreen_club::perf::Phase::Paused, _ => splitscreen_club::perf::Phase::Other };
        splitscreen_club::perf::session(if game.is_some() { id.as_str().unwrap_or_default() } else { "" }, clock);
        h.dirty = true;
        h.cloud.refresh = true;
    }

    /// A line in the room log (the phones' Room log): `kind` as the
    /// party protocol's ActivityKind (joined, left, game_started, game...).
    pub(crate) fn note(h: &mut Host, kind: &str, text: &str, game: Option<&str>) {
        h.activity_id += 1;
        let at = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut line = json!({"id": h.activity_id, "at": at, "kind": kind, "text": text.chars().take(300).collect::<String>()});
        if let Some(g) = game { line["game"] = json!(g); }
        h.activity.push(line);
        let skip = h.activity.len().saturating_sub(100);
        h.activity.drain(..skip);
        h.cloud.refresh = true;
    }

    fn name(h: &Host, seat: usize) -> String { h.party["players"][seat]["name"].as_str().unwrap_or("Someone").to_string() }

    /// Put `game` first in the queue (or last, unless `first`).
    pub(crate) fn queue(h: &mut Host, game: &str, first: bool) {
        let entry = json!({"game": game, "title": title(&h.party, game)});
        let Some(entries) = h.party["playlist"]["entries"].as_array_mut() else { return };
        entries.retain(|e| e["game"] != game);
        if first { entries.insert(0, entry) } else { entries.push(entry) }
        h.dirty = true;
        h.cloud.refresh = true;
    }

    /// Every device's input before each tick, in the room and in games. A
    /// device that presses something (the keyboard: Enter) and drives nobody takes the first free
    /// seat, or joins as a new player. A seat whose pad disconnects loses its
    /// controller in the party: the room puts that player to sleep and after
    /// its usual 30 s sends `leave_party` (see [`leave_party`]). The same pad
    /// coming back wakes its player. Returns the devices of each seat.
    /// Pad `index` pressed A on the loading page (index.html
    /// `window.splitscreenEarlyPads`): true once, then it is taken off.
    fn early_pad(index: u32) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            let Some(window) = web_sys::window() else { return false };
            let Some(list) = js_sys::Reflect::get(&window, &"splitscreenEarlyPads".into()).ok().and_then(|l| l.dyn_into::<js_sys::Array>().ok()) else { return false };
            let at = list.index_of(&wasm_bindgen::JsValue::from(index), 0);
            if at < 0 { return false; }
            let rest = list.slice(0, at as u32).concat(&list.slice(at as u32 + 1, list.length()));
            let _ = js_sys::Reflect::set(&window, &"splitscreenEarlyPads".into(), &rest);
            return true;
        }
        // The Android shell's loading screen keeps its own list.
        #[cfg(target_os = "android")]
        return app::web::take_early_pad(index);
        #[allow(unreachable_code)]
        { let _ = index; false }
    }

    /// Players who joined on the keyboard on the loading page (index.html
    /// `window.splitscreenEarlyKeyboard`: 1 after Enter, 2 after Enter
    /// then G); taken off once read.
    fn early_keyboard() -> u32 {
        #[cfg(target_arch = "wasm32")]
        {
            let Some(window) = web_sys::window() else { return 0 };
            let n = js_sys::Reflect::get(&window, &"splitscreenEarlyKeyboard".into()).ok().and_then(|v| v.as_f64()).unwrap_or(0.0) as u32;
            if n > 0 { let _ = js_sys::Reflect::set(&window, &"splitscreenEarlyKeyboard".into(), &0.into()); }
            return n;
        }
        #[allow(unreachable_code)]
        0
    }

    fn devices(h: &mut Host, devices: &[(Device, Controls)]) -> Option<Vec<Vec<Device>>> {
        // Enter then G on the loading page: the second keyboard player
        // joins once the first is seated.
        if h.early_share && h.bound.contains(&Some(Device::Keyboard)) { h.early_share = false; share_keyboard(h); }
        for (dev, c) in devices {
            // Any key on the keyboard: the keyboard on the room's table hops.
            // (WASD and the arrows move: they count as keys too.)
            let key_action = c.pressed.0 != 0 || c.mv != [0.0; 2];
            if dev.is_keys() && key_action {
                h.last_keys = Some(*dev);
                // Any key: the keyboard on the room's table hops, as the
                // controllers there do for a button. Not once two play on
                // it: it takes nobody more, like a joined controller.
                if !app::keyboard_split() { h.key = Some(c.pressed.0 | ((c.mv[0] > 0.0) as u32) << 30 | ((c.mv[1] > 0.0) as u32) << 31); }
            }
            // Comma (player 2's A) while one player has the whole keyboard: a second one joins
            // on it, and the keyboard splits in two halves.
            let solo_seat = h.on_screen.is_some() && h.bound.as_slice() == [None] && !h.phone[0];
            if *dev == Device::Keyboard && c.pressed.has(Buttons::KEYBOARD_JOIN) {
                // On a fresh solo link, comma can claim the reserved seat and join
                // the other half in one press when the game supports sharing.
                if solo_seat && h.on_screen.as_ref().is_some_and(|g| shared_keyboard(&h.party, g) >= 2) {
                    seat_device(h, Device::Keyboard);
                }
                if h.bound.contains(&Some(Device::Keyboard)) { share_keyboard(h); continue; }
            }
            if *dev == Device::Keyboard && key_action {
                if !solo_seat && !c.pressed.has(Buttons::START) && !h.bound.contains(&Some(Device::Keyboard)) {
                    if h.on_screen.is_some() { join_hint(true, None) } else { key_hint() }
                }
            }
            // A pad joins with A. In the room or when adding another player,
            // the keyboard joins with Enter, so typing doesn't add a player.
            // The keyboard joins when Enter comes back up, so that Enter
            // does not also open the new player's Start menu.
            let enter = *dev == Device::Keyboard && (c.held.has(Buttons::START) || c.pressed.has(Buttons::START));
            let released = *dev == Device::Keyboard && h.kb_enter && !enter;
            if *dev == Device::Keyboard { h.kb_enter = enter && !h.bound.contains(&Some(Device::Keyboard)); }
            let active = match dev {
                // Enter on the loading page joins as soon as the room is up.
                Device::Keyboard => released || (solo_seat && !enter && (key_action || c.look != [0.0; 2]))
                    || { let n = early_keyboard(); h.early_share |= n >= 2; n >= 1 && !h.bound.contains(&Some(Device::Keyboard)) },
                // As at home: A joins; anything else only jiggles the pads on the table.
                // A pad that pressed A on the loading page joins as soon as it shows up.
                Device::Pad(i) => c.pressed.has(Buttons::SOUTH) || (!h.seen.contains(dev) && early_pad(*i)),
                // Halves are only there while both are seated ([`share_keyboard`]).
                Device::KeyHalf(_) => false,
            };
            // A pad first heard during a game (the browser shows a pad only
            // once a button is pressed): how to join, unless it pressed A.
            if let Device::Pad(_) = dev && !h.seen.contains(dev) {
                h.seen.push(*dev);
                if h.on_screen.is_some() && !active && !h.bound.contains(&Some(*dev)) { join_hint(false, keyboard_player(h)); }
            }
            if let Device::Pad(_) = dev && !active && !h.bound.contains(&Some(*dev)) {
                let pushed = c.mv[0].abs().max(c.mv[1].abs()) > 0.6;
                let was = h.pushed.contains(dev);
                if pushed && !was { h.pushed.push(*dev); } else if !pushed { h.pushed.retain(|d| d != dev); }
                if c.pressed.0 != 0 || (pushed && !was) {
                    h.pad_heard = true;
                    // In a game nobody sees the table: say how to join.
                    if h.on_screen.is_some() { join_hint(false, keyboard_player(h)); }
                }
            }
            if !active || h.bound.contains(&Some(*dev)) { continue; }
            // Splitscreen Club is played on controllers: A on a new pad while
            // someone plays on the keyboard hands that player (seat, look,
            // profile) to the pad instead of adding a second player. The
            // keyboard is free again: Enter joins it as someone new.
            // Two on the keyboard: the one who last pressed a key.
            let kb_seat = h.bound.iter().position(|b| b.is_some() && *b == h.last_keys).or_else(|| h.bound.iter().position(|b| b.is_some_and(|d| d.is_keys())));
            if let Device::Pad(_) = dev && let Some(seat) = kb_seat {
                h.bound[seat] = Some(*dev);
                h.kb_enter = false;
                let who = name(h, seat);
                show_hint("✓", &format!("{who} plays on the controller now"), "");
                note(h, "joined", &format!("{who} switched from the keyboard to a controller"), None);
                app::web::log(&format!("{dev} takes over {who} from the keyboard"));
                whole_keyboard(h);
                continue;
            }
            seat_device(h, *dev);
        }
        whole_keyboard(h);
                show_back_hint(h);
                if h.kb_hint.as_ref().is_some_and(|(_, at)| web_time::Instant::now() >= *at) {
            let (game, _) = h.kb_hint.take().unwrap();
            if h.on_screen.as_deref() == Some(game.as_str()) && let Some(who) = keyboard_player(h) { keyboard_game_hint(h, &game, &who); }
        }
        // In the room, for as long as someone plays on the keyboard.
        controller_nudge(if h.on_screen.is_none() { keyboard_player(h) } else { None }, app::keyboard_split());
        for (i, b) in h.bound.iter().enumerate() {
            let controller = match b {
                Some(d) if devices.iter().any(|(x, _)| x == d) => json!(format!("web:{d}")),
                Some(_) => Value::Null,
                // A phone player has no controller; the party lists its phone.
                None if h.phone[i] => Value::Null,
                None => json!(format!("demo:{i}")),
            };
            if h.party["seats"][i]["controller"] != controller {
                h.party["seats"][i]["controller"] = controller;
                h.dirty = true;
            }
        }
        // Whoever plays on a phone alone touches no device here: never take
        // their game back to the room for that.
        if h.on_screen.is_some() && h.phone.contains(&true) { splitscreen_club::idle::heard(); }
        // A sign of life per seat for the cloud room (its `idle`): any button
        // held, stick moved or trigger pulled on the seat's own device.
        for i in 0..h.bound.len() {
            let Some(d) = h.bound[i] else { continue };
            if devices.iter().any(|(x, c)| *x == d && (c.held.0 != 0 || c.pressed.0 != 0 || c.mv != [0.0; 2] || c.look != [0.0; 2] || c.triggers.iter().any(|t| *t > 0.1))) { h.cloud.heard(i); }
        }
        h.idle_pads = devices.iter().filter(|(d, _)| matches!(d, Device::Pad(_)) && !h.bound.contains(&Some(*d))).count();
        back_chords(h, devices);
        warp::web::set_seats(seats(h));
        app::web::set_players(players_named(h));
        // Games draw each player's own buttons (hud.button): pad or keys.
        app::set_seat_devices(h.bound.clone());
        // Rust games lay out their views by where each seat sits (app::couch).
        app::set_seat_couch((0..h.bound.len()).map(|i| h.party["players"][i]["couch"].as_i64()).collect());
        for line in warp::web::take_room_log() { let game = h.on_screen.clone(); note(h, "game", &line, game.as_deref()); }
        Some(h.bound.iter().map(|b| b.iter().copied().collect()).collect())
    }

    /// `dev` takes the first free seat, or a new player's; false: no seat left.
    fn seat_device(h: &mut Host, dev: Device) -> bool {
        let (seat, new_player) = match (0..h.bound.len()).find(|&i| h.bound[i].is_none() && !h.phone[i]) {
            Some(i) => (i, false),
            None if h.bound.len() < MAX_SEATS => (add_player(h, false), true),
            None => return false,
        };
        h.bound[seat] = Some(dev);
        // A reserved seat already has a player in the running game.
        // Only adding a party seat needs another game player.
        if new_player && h.on_screen.is_some() {
            let info = &seats(h)[seat];
            if app::web::game_takes_joins() { show_hint("✓", &format!("{} joined the game", info.name), ""); } else { next_game_hint(&info.name); }
            app::web::player_joins(&info.name, info.color);
        }
        let text = format!("{} joined with {}", name(h, seat), if dev.is_keys() { "the keyboard" } else { "a controller" });
        note(h, "joined", &text, None);
        app::web::log(&format!("{dev} plays as {}", h.party["players"][seat]["name"].as_str().unwrap_or("?")));
        // Keyboard in a game (a game link, or Play picked with the
        // mouse): the room's banner isn't on screen, so say it once here.
        if dev == Device::Keyboard && let Some(game) = h.on_screen.clone() { h.kb_hint = Some((game, web_time::Instant::now())); }
        true
    }

    /// How many players `game` takes on one keyboard (its catalog entry's
    /// `players.shared_keyboard`; 1 when it doesn't say).
    fn shared_keyboard(party: &Value, game: &str) -> usize {
        game_meta(party, game).and_then(|g| g["shared_keyboard"].as_u64()).unwrap_or(1) as usize
    }

    /// G on the keyboard while one player has it whole: a second player
    /// joins on it. The keyboard splits ([`app::split_keyboard`]): who sits
    /// left on the couch gets the left half (WASD, Space), who sits right
    /// the arrows ([`whole_keyboard`] keeps it so). In a game, only one that
    /// takes two on a keyboard.
    fn share_keyboard(h: &mut Host) {
        if app::keyboard_split() { return; }
        let Some(first) = h.bound.iter().position(|b| *b == Some(Device::Keyboard)) else { return };
        if let Some(game) = h.on_screen.clone() && shared_keyboard(&h.party, &game) < 2 {
            return show_hint(",", &format!("{} takes one player per keyboard", title(&h.party, &game)), "A second player joins with a controller, or on the keyboard in the room");
        }
        h.bound[first] = Some(Device::KeyHalf(1));
        if !seat_device(h, Device::KeyHalf(0)) { h.bound[first] = Some(Device::Keyboard); return; }
        app::split_keyboard(true);
        // Left on the couch: WASD; right: the arrows.
        whole_keyboard(h);
        show_hint("✓", "Two players on the keyboard", "Left on the couch plays on WASD, right on the arrows");
    }

    /// One player left on a split keyboard (the other left, or took a
    /// controller): they get the whole keyboard back, with the mouse. Two:
    /// the halves follow the couch (left WASD, right arrows).
    fn whole_keyboard(h: &mut Host) {
        if !app::keyboard_split() { return; }
        let mut halves: Vec<usize> = (0..h.bound.len()).filter(|&i| matches!(h.bound[i], Some(Device::KeyHalf(_)))).collect();
        if halves.len() >= 2 {
            // Fixed by couch position (Joep): who sits left plays on WASD,
            // who sits right on the arrows, also after moving seats.
            halves.sort_by_key(|&i| (h.party["players"][i]["couch"].as_i64().unwrap_or(i as i64), i));
            for (k, &i) in halves.iter().enumerate() { h.bound[i] = Some(Device::KeyHalf(k.min(1) as u8)); }
            return;
        }
        for i in halves { h.bound[i] = Some(Device::Keyboard); }
        app::split_keyboard(false);
        h.last_keys = None;
    }

    thread_local! {
        /// The shelf size the hardware notes were last logged for.
        static NOTED: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
    }

    /// The first game in the queue these players can play; the ones before
    /// it wait at the back.
    /// The room's red "could not start" panel (party `load_error`).
    pub(crate) fn show_load_error(h: &mut Host, game: &str, error: &str) {
        h.party["load_error"] = json!({"title": title(&h.party, game), "error": error});
        h.load_error_at = Some(web_time::Instant::now());
        h.dirty = true;
    }

    /// `chosen` (Play now on that game): that one, if these players can
    /// play it; if not the room says why and nothing else starts.
    fn next_game(chosen: Option<&str>) {
        if let Some(game) = chosen.filter(|g| !g.is_empty()) {
            app::web::log(&format!("start requested {game}"));
            // Following another couch: its host counts everyone's people.
            #[cfg(target_arch = "wasm32")]
            let following = super::online::following();
            #[cfg(not(target_arch = "wasm32"))]
            let following = false;
            let unfit = if following { None } else { with(|h| unfit_reason(&h.party, game, h.players.max(1))) };
            if let Some(why) = unfit {
                app::web::log(&format!("{game}: not started: {why}"));
                with(|h| show_load_error(h, game, &why));
                return;
            }
            with(|h| if let Some(entries) = h.party["playlist"]["entries"].as_array_mut() {
                if let Some(at) = entries.iter().position(|e| e["game"] == game) {
                    let e = entries.remove(at);
                    entries.push(e);
                    h.dirty = true;
                }
            });
            return start(game.to_string());
        }
        let first = with(|h| {
            // Nobody here yet: pick as for one, so start() fetches it ahead.
            let players = h.players.max(1);
            let fits: Vec<bool> = h.party["playlist"]["entries"].as_array()?.iter().map(|e| e["game"].as_str().is_some_and(|g| fits(&h.party, g, players))).collect();
            // The first that fits: the one the TV shows up next. Never one
            // further on because this device measured it heavy (Joep, 10
            // December: Spellstorm up next on the tablet started Neon Siege).
            let at = fits.iter().position(|f| *f);
            let entries = h.party["playlist"]["entries"].as_array_mut()?;
            let queue: Vec<&str> = entries.iter().filter_map(|e| e["game"].as_str()).collect();
            let Some(at) = at else {
                app::web::log(&format!("nothing in the queue for {players} player(s) (queue: {})", queue.join(", ")));
                return None;
            };
            app::web::log(&format!("start next {} (queue: {})", entries[at]["game"].as_str().unwrap_or("?"), queue.join(", ")));
            let e = entries.remove(at);
            entries.push(e.clone());
            h.dirty = true;
            e["game"].as_str().map(String::from)
        });
        if let Some(game) = first { start(game); }
    }

    /// The game played before, again (Back + LB): the last one started.
    fn previous_game() {
        if let Some(game) = with(|h| h.played.last().cloned()) { start(game); }
    }

    /// Back held in the room ([`back_chords`]): what it asks for, done
    /// once the room ticks (a game starting needs the host free).
    #[derive(Clone, Copy, PartialEq)]
    enum Chord { Next, Previous, ReportBug }

    /// Holding Back in the room shows, after 0.16 s, what Back plus a
    /// button does (the room draws the party's `back_menu` over the
    /// player): RB the next game, LB the previous one, X mutes voice chat
    /// (with other couches online, voice.js), B twice leaves.
    /// Back tapped does nothing here. In a game Back goes to the room when
    /// it is let go without a chord; Back + RB / LB there go straight on to
    /// the next / previous game ([`app::back_chord`]).
    fn back_chords(h: &mut Host, devices: &[(Device, Controls)]) {
        let now = web_time::Instant::now();
        let mut menu = Value::Null;
        for (dev, c) in devices {
            let Some(seat) = h.bound.iter().position(|b| *b == Some(*dev)) else { continue };
            if h.on_screen.is_some() || !c.held.has(Buttons::SELECT) { h.backs.retain(|(d, ..)| d != dev); continue; }
            let k = match h.backs.iter().position(|(d, ..)| d == dev) {
                Some(k) => k,
                None => { h.backs.push((*dev, now, false)); h.backs.len() - 1 }
            };
            let id = h.party["players"][seat]["id"].as_str().unwrap_or_default().to_string();
            if c.pressed.has(Buttons::RIGHT_SHOULDER) { h.chord = Some(Chord::Next); h.backs[k].1 = now; }
            if c.pressed.has(Buttons::LEFT_SHOULDER) && !h.played.is_empty() { h.chord = Some(Chord::Previous); h.backs[k].1 = now; }
            if c.pressed.has(Buttons::NORTH) { h.chord = Some(Chord::ReportBug); h.backs[k].1 = now; }
            if c.pressed.has(Buttons::WEST) && app::web::voice_active() { app::web::toggle_voice(); h.backs[k].1 = now; }
            if c.pressed.has(Buttons::EAST) {
                if h.backs[k].2 { h.backs.remove(k); leave_party(h, &id); h.party["back_menu"] = Value::Null; h.dirty = true; return; }
                h.backs[k].2 = true;
            }
            if now.duration_since(h.backs[k].1).as_secs_f32() < 0.16 { continue; }
            let mut chords = vec![json!({"button": "rb", "action": "next", "label": "Play the next game"})];
            if !h.played.is_empty() { chords.push(json!({"button": "lb", "action": "previous", "label": "Play the previous game"})); }
            chords.push(json!({"button": "y", "action": "report_bug", "label": "Report a bug"}));
            if app::web::voice_active() {
                chords.push(json!({"button": "x", "action": "voice", "label": if app::web::voice_muted() { "Unmute voice chat" } else { "Mute voice chat" }}));
            }
            chords.push(json!({"button": "b", "action": "leave", "label": "Leave the party"}));
            menu = json!({"player": id, "controller": format!("web:{dev}"), "confirm_leave": h.backs[k].2, "chords": chords});
        }
        if h.party["back_menu"] != menu { h.party["back_menu"] = menu; h.dirty = true; }
    }

    /// The people on the seats, as a game sees them: a running game takes
    /// in a player who joins (a pad that wakes up) and drops one who
    /// leaves; a paused game does when it resumes.
    fn seats(h: &Host) -> Vec<warp::party::SeatInfo> {
        (0..h.bound.len()).map(|i| {
            let p = &h.party["players"][i];
            let text = |k: &str| p[k].as_str().unwrap_or_default().to_string();
            warp::party::SeatInfo { seat: i, name: p["name"].as_str().map_or_else(|| format!("Player {}", i + 1), String::from), color: warp::party::hex(&text("color")), bot: false, couch: p["couch"].as_i64(), skin: text("skin_color"), avatar: text("avatar"), profile: text("id") }
        }).collect()
    }

    /// The players' names and colours by seat, for Rust games
    /// (app::Game::players_named): a profile picked up at the doors renames
    /// the player in the game that is running or paused.
    fn players_named(h: &Host) -> Vec<(String, Option<[f32; 3]>)> {
        seats(h).into_iter().map(|s| (s.name, s.color)).collect()
    }

    /// The seat of player `id`.
    pub(crate) fn seat_of(h: &Host, id: &str) -> Option<usize> {
        h.party["players"].as_array()?.iter().position(|p| p["id"] == id)
    }

    /// A new player on a new seat at the end (`phone`: one who plays on
    /// their phone alone); returns the seat.
    pub(crate) fn add_player(h: &mut Host, phone: bool) -> usize {
        let i = h.bound.len();
        let id = format!("p{}", h.next_id);
        h.next_id += 1;
        let mut look = json!({});
        look["id"] = json!(id);
        look["name"] = json!(format!("Player {}", i + 1));
        look["color"] = json!(PLAYER_COLORS[i % PLAYER_COLORS.len()]);
        look["skin_color"] = json!(SKINS[(i + h.look_offset) % SKINS.len()]);
        look["avatar"] = json!(game_room::face::demo(i + h.look_offset));
        look["couch"] = json!(i);
        h.own_looks.push(look.clone());
        if let Some(list) = h.party["players"].as_array_mut() { list.push(look); }
        if let Some(seats) = h.party["seats"].as_array_mut() { seats.push(json!({"index": i, "occupant": {"kind": "local", "player_id": id}, "controller": null})); }
        if phone { if let Some(phones) = h.party["phones"].as_array_mut() { phones.push(json!(id)); } }
        h.bound.push(None);
        h.phone.push(phone);
        h.players = h.bound.len();
        h.cloud.add_seat();
        h.dirty = true;
        i
    }

    /// Keep a starting seat free when its pad stays gone. A player who
    /// joined later leaves after the same grace period.
    fn controller_timeout(h: &mut Host, id: &str) {
        let Some(i) = seat_of(h, id) else { return };
        if !h.party["seats"][i]["controller"].is_null() { return; }
        if i >= h.base { return leave_party(h, id); }
        h.bound[i] = None;
        h.phone[i] = false;
        h.cloud.free_seat(i);
        if let Some(own) = h.own_looks.get(i) { h.party["players"][i] = own.clone(); }
        h.dirty = true;
    }

    /// A departure, including throwing someone out, removes the seat
    /// even if it came from the initial player count in the URL.
    pub(crate) fn leave_party(h: &mut Host, id: &str) {
        let Some(i) = seat_of(h, id) else { return };
        let text = format!("{} left", name(h, i));
        note(h, "left", &text, None);
        if let Some(phones) = h.party["phones"].as_array_mut() { phones.retain(|p| p != id); }
        // The game in play, or paused behind the room, goes on without them.
        if h.on_screen.is_some() { app::web::player_leaves(i); }
        else if let Some((_, parked)) = &mut h.paused { parked.game.player_leaves(i); }
        if i < h.base { h.base -= 1; }
        h.bound.remove(i);
        h.phone.remove(i);
        h.own_looks.remove(i);
        if let Some(list) = h.party["players"].as_array_mut() { list.remove(i); }
        if let Some(seats) = h.party["seats"].as_array_mut() {
            seats.remove(i);
            for (k, seat) in seats.iter_mut().enumerate() { seat["index"] = json!(k); }
        }
        h.cloud.remove_seat(i);
        h.players = h.bound.len();
        h.dirty = true;
    }

    /// Whether a controller is connected: the loading page's card shows
    /// A's glyph only then (`<html data-pad>`, see index.html `.with-pad`).
    fn pad_present(pad: bool) {
        thread_local! { static SHOWN: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) }; }
        if SHOWN.with(|s| s.replace(Some(pad))) == Some(pad) { return; }
        #[cfg(target_arch = "wasm32")]
        {
            let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) else { return };
            let _ = if pad { root.set_attribute("data-pad", "") } else { root.remove_attribute("data-pad") };
        }
    }

    thread_local! {
        /// A key with nobody on the keyboard, for the room's card (card.rs).
        static KEY_HINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// Who plays on the keyboard in the room, and whether two share it.
        static KEYBOARD: RefCell<(Option<String>, bool)> = const { RefCell::new((None, false)) };
    }

    /// A key pressed while nobody plays on the keyboard: the room's card
    /// says how to join (card.rs; it nods when it already shows).
    fn key_hint() {
        app::web::log("keyboard: a key, nobody on it; Enter joins");
        KEY_HINT.with(|k| k.set(true));
    }

    /// In a game, a controller (or the keyboard: `keyboard`) nobody plays
    /// with was touched: "Press A to join", or, when the game takes no
    /// one mid-game, that A joins from the next game
    /// (`<html data-join-hint>`, see index.html).
    fn join_hint(keyboard: bool, keyboard_player: Option<String>) {
        thread_local! { static LAST: std::cell::Cell<Option<web_time::Instant>> = const { std::cell::Cell::new(None) }; }
        if LAST.with(|l| l.get().is_some_and(|t| t.elapsed().as_secs_f32() < 4.0)) { return; }
        LAST.with(|l| l.set(Some(web_time::Instant::now())));
        let (key, now) = (if keyboard { "Enter" } else { "A" }, app::web::game_takes_joins());
        // A pad while someone plays on the keyboard: A takes that player over.
        if let Some(who) = keyboard_player.filter(|_| !keyboard) { return show_hint(key, &format!("Play as {who} on this controller"), "Splitscreen Club is made for controllers"); }
        // The glyph says which button (DESIGN.md: glyph, then the verb).
        let text = if now { "Join this game".to_string() } else { "Join: you play from the next game".to_string() };
        show_hint(key, &text, "");
    }

    /// The player on the keyboard, if anyone plays on it: their name.
    fn keyboard_player(h: &Host) -> Option<String> {
        let names: Vec<String> = (0..h.bound.len()).filter(|&i| h.bound[i].is_some_and(|d| d.is_keys())).map(|i| name(h, i)).collect();
        (!names.is_empty()).then(|| names.join(" & "))
    }

    /// Who plays on the keyboard (and mouse) while the room is on screen;
    /// the room's card nudges them to a controller (card.rs). None: nobody,
    /// or a game on screen.
    fn controller_nudge(who: Option<String>, split: bool) { KEYBOARD.with(|k| *k.borrow_mut() = (who, split)); }

    /// Whether `game` declares keyboard play: its catalog entry's
    /// `players.keyboard` (playable on keys) or `players.mouse` (made for
    /// keyboard and mouse); gamenight.json, copied into library.json by
    /// build-web.py. Neither: made for controllers.
    fn plays_on_keyboard(party: &Value, game: &str) -> bool {
        game_meta(party, game).is_some_and(|g| g["keyboard"] == true || g["mouse"] == true)
    }

    /// `who` plays on the keyboard in `game` (it started so, or the
    /// keyboard took a seat in it): a game made for controllers says so,
    /// with how to take over on one. A game that declares keyboard play
    /// says nothing.
    fn keyboard_game_hint(h: &Host, game: &str, who: &str) {
        if plays_on_keyboard(&h.party, game) { return; }
        show_hint("A", &format!("{} is made for controllers", title(&h.party, game)), &format!("Connect one and press A to play as {who} on it"));
    }

    /// Someone joined a game that takes no one mid-game.
    fn next_game_hint(name: &str) { show_hint("✓", &format!("{name} plays from the next game"), ""); }

    /// The top hint: `key` as its glyph (A: the green disc), `text`, and a
    /// muted `detail` line under it ("": none).
    pub(crate) fn show_hint(key: &str, text: &str, detail: &str) {
        app::web::log(&format!("hint: {text}"));
        #[cfg(target_os = "android")]
        { app::web::banner_glyph(key, &if detail.is_empty() { text.to_string() } else { format!("{text}\n{detail}") }, 4.0); }
        #[cfg(target_arch = "wasm32")]
        {
            let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
            if let Some(e) = doc.get_element_by_id("join-key") {
                e.set_text_content(Some(key));
                let _ = match key { "A" => e.set_attribute("class", "pad-a"), "✓" => e.set_attribute("class", "tick"), _ => e.remove_attribute("class") };
            }
            if let Some(e) = doc.get_element_by_id("join-text") { e.set_text_content(Some(text)); }
            if let Some(e) = doc.get_element_by_id("join-detail") { e.set_text_content(Some(detail)); }
            let Some(root) = doc.document_element() else { return };
            let _ = root.remove_attribute("data-join-hint");
            let _ = root.get_bounding_client_rect();
            let _ = root.set_attribute("data-join-hint", "");
        }
    }

    /// The first game this page starts: once its first frame is on screen
    /// (past the loading card, the curtain, the first frame's compile), the
    /// page shows for a few seconds how to get back to the lobby, with the
    /// glyph of what the players hold: Back on a controller, Tab on the
    /// keyboard (Joep, 3 December 2026: shown at Play it played out behind
    /// the loading card). `<html data-back-hint>`, see index.html.
    fn back_hint(h: &mut Host, game: &str) {
        #[cfg(target_os = "android")]
        {
            let _ = (&h, game);
            thread_local! { static SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
            if !SHOWN.with(|s| s.replace(true)) { app::web::banner("Back on a controller brings you back to the lobby", Some(5.0)); }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) else { return };
            if !root.has_attribute("data-back-hint") { h.back_hint = Some((game.to_string(), app::web::on_screen_count())); }
        }
    }

    /// The Back hint once its game is on screen ([`back_hint`]); dropped
    /// when that game is no longer the one on screen (it never showed).
    /// The way back to the lobby for who sits at the table: the glyph, its
    /// class (index.html `kbd`, `kbd.pill`) and a muted line for a second
    /// kind of device (DESIGN.md "Hint": glyph first, then the verb).
    #[cfg(target_arch = "wasm32")]
    fn back_glyph(h: &Host) -> (&'static str, Option<&'static str>, &'static str) {
        let pads = h.bound.iter().any(|b| matches!(b, Some(Device::Pad(_))));
        let halves = h.bound.iter().any(|b| matches!(b, Some(Device::KeyHalf(_))));
        let keys = halves || h.bound.contains(&Some(Device::Keyboard));
        match (pads, keys) {
            (false, true) if halves => ("Tab", None, "<kbd>Backspace</kbd> on the right half"),
            (false, true) => ("Tab", None, ""),
            (true, true) => ("Back", Some("pill"), "<kbd>Tab</kbd> on the keyboard"),
            _ => ("Back", Some("pill"), ""),
        }
    }

    /// Put `glyph` (with `class`) in the page's `kbd` `id`.
    #[cfg(target_arch = "wasm32")]
    fn set_glyph(doc: &web_sys::Document, id: &str, glyph: &str, class: Option<&str>) {
        if let Some(e) = doc.get_element_by_id(id) {
            e.set_text_content(Some(glyph));
            let _ = match class { Some(c) => e.set_attribute("class", c), None => e.remove_attribute("class") };
        }
    }

    fn show_back_hint(h: &mut Host) {
        #[cfg(target_arch = "wasm32")]
        {
            let Some((game, at)) = h.back_hint.clone() else { return };
            if h.on_screen.as_deref() != Some(game.as_str()) { h.back_hint = None; return; }
            if app::web::on_screen_count() <= at { return; }
            let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
            h.back_hint = None;
            let Some(root) = doc.document_element() else { return };
            if root.has_attribute("data-back-hint") { return; }
            let (glyph, class, detail) = back_glyph(h);
            set_glyph(&doc, "back-key", glyph, class);
            if let Some(e) = doc.get_element_by_id("back-detail") { e.set_inner_html(detail); }
            app::web::log(&format!("hint: {glyph}, back to the lobby"));
            let _ = root.set_attribute("data-back-hint", "");
            // The keyboard hint for this game comes after it (its 7 s), in the same place.
            if let Some((g, at)) = &mut h.kb_hint && *g == game { *at = (*at).max(web_time::Instant::now() + std::time::Duration::from_secs_f32(7.5)); }
        }
        #[cfg(not(target_arch = "wasm32"))]
        { let _ = h; }
    }

    /// The room on screen: its lobby, and the page's host answering it.
    struct Room { lobby: Lobby }

    impl Room {
        /// Publish the host's current party without advancing time or consuming input.
        fn sync_party(&mut self) {
            if let Some(mut party) = with(|h| std::mem::take(&mut h.dirty).then(|| h.party.clone())) {
                let ids = party["players"].as_array().map(|l| l.iter().filter_map(|p| p["id"].as_str().map(String::from)).collect()).unwrap_or_default();
                self.lobby.set_local(ids);
                // The other couches' people stand in the room too (`remote`).
                let others = with(|h| h.others.clone());
                if !others.is_empty() {
                    party["remote"] = json!(others.iter().map(|p| p["id"].clone()).collect::<Vec<_>>());
                    if let Some(list) = party["players"].as_array_mut() { list.extend(others); }
                }
                self.lobby.set_party(party);
            }
        }

        fn command(&mut self, msg: &Value) {
            let game = msg["game"].as_str().unwrap_or_default().to_string();
            match msg["type"].as_str().unwrap_or_default() {
                "queue_next" => with(|h| queue(h, &game, true)),
                "queue_game" => with(|h| queue(h, &game, msg["first"] == true)),
                "remove_playlist_entry" => with(|h| {
                    let i = msg["index"].as_u64().unwrap_or(0) as usize;
                    let Some(entries) = h.party["playlist"]["entries"].as_array_mut() else { return };
                    // Skipped games go to the back: the queue never runs dry.
                    if i < entries.len() { let e = entries.remove(i); entries.push(e); }
                    h.dirty = true;
                }),
                "next" => next_game(msg["game"].as_str()),
                "previous" => previous_game(),
                "close_overlay" => resume(),
                "leave_party" => with(|h| leave_party(h, msg["player_id"].as_str().unwrap_or_default())),
                // Moved on the couch (the room's mouse menu): whoever sat there swaps.
                "set_couch_position" => with(|h| {
                    let Some(i) = msg["player_id"].as_str().and_then(|p| seat_of(h, p)) else { return };
                    let (from, to) = (h.party["players"][i]["couch"].clone(), msg["position"].clone());
                    let Some(list) = h.party["players"].as_array_mut() else { return };
                    for p in list.iter_mut() { if p["couch"] == to { p["couch"] = from.clone(); } }
                    list[i]["couch"] = to;
                    h.dirty = true;
                }),
                // The online switch (Public / Private).
                // (Online couches are browser only, host/src/online.rs.)
                "set_public" => {
                    #[cfg(target_arch = "wasm32")]
                    super::online::set_public(msg["public"].as_bool().unwrap_or(false));
                }
                // Public the first time: the page asks (strangers.js
                // splitscreenConfirmPublic), and a yes comes back through
                // `confirm_public`.
                "confirm_public" => {
                    #[cfg(target_arch = "wasm32")]
                    if let Some(f) = { use wasm_bindgen::JsCast; web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"splitscreenConfirmPublic".into()).ok()).and_then(|f| f.dyn_into::<js_sys::Function>().ok()) } { let _ = f.call0(&wasm_bindgen::JsValue::NULL); }
                }
                _ => {}
            }
        }
    }

    impl Game for Room {
        #[cfg(target_arch = "wasm32")]
        fn web_parked(&mut self, parked: bool) {
            // Back draws before the first tick. Replace the old Play/loading
            // snapshot immediately, after the outgoing game has been parked.
            if parked { return; }
            self.sync_party();
            if let Some(id) = self.lobby.host.party["active_session"]["game"].as_str()
                && self.lobby.host.party["active_session"]["phase"] == "paused" {
                app::web::log(if self.lobby.host.loading_session(id).is_none() {
                    "Game Room: paused game available before the first draw"
                } else {
                    "Game Room: paused game still marked as loading"
                });
            }
        }

        fn local_players(&self) -> usize { self.lobby.local_players() }
        // The lobby's own choice (60 fps at full sharpness on phones and
        // tablets). Without it the host chased 120 fps and the room fell to
        // ~60% of the panel's lines (Joep's Tab S9+, 10 December).
        fn quality_policy(&self) -> app::QualityPolicy { self.lobby.quality_policy() }
        fn tick(&mut self, controls: &[Controls]) {
            // The shell only ticks us after setup installed the adapter.
            #[cfg(target_arch = "wasm32")]
            if let Some(game) = with(|h| h.after_gpu.take()) { start(game); }
            follow_loading();
            if PUBLIC_OK.with(|p| p.replace(false)) {
                self.lobby.host.public_confirmed = true;
                self.lobby.set_public(true);
            }
            // The page's notice (strangers.js), drawn by the room as a card.
            if let Some(notice) = NOTICE.with(|n| n.borrow_mut().take()) { self.lobby.notice = notice; }
            #[cfg(target_arch = "wasm32")]
            for id in std::mem::take(&mut self.lobby.notice_pressed) {
                use wasm_bindgen::JsCast;
                let Some(window) = web_sys::window() else { continue };
                if let Ok(f) = js_sys::Reflect::get(&window, &"splitscreenNotice".into()).and_then(|f| f.dyn_into::<js_sys::Function>()) { let _ = f.call1(&window, &id.into()); }
            }
            // Bigger overlay on a phone: the screen is small in the hand.
            if let Some(dp) = app::web::short_side_dp() { game_room::hud::set_ui_scale(game_room::hud::ui_for_dp(dp)); }
            with(|h| if h.load_error_at.is_some_and(|t| t.elapsed().as_secs_f32() > 15.0) {
                h.load_error_at = None;
                h.party["load_error"] = Value::Null;
                h.dirty = true;
            });
            self.sync_party();
            if let Some(links) = with(|h| std::mem::take(&mut h.links_dirty).then(|| h.links.clone())) { self.lobby.set_links(links); }
            if KEY_HINT.with(|k| k.replace(false)) { self.lobby.key_hint(); }
            if app::web::take_tap() { self.lobby.screen_tapped(); }
            let (who, split) = KEYBOARD.with(|k| k.borrow().clone());
            self.lobby.set_keyboard_players(who, split);
            // A game picked before anyone joined starts once it can.
            if let Some(game) = with(|h| (h.players > 0 && h.on_screen.is_none() && h.loading.is_none()).then(|| h.waiting.clone()).flatten().filter(|g| fits(&h.party, g, h.players))) {
                with(|h| h.waiting = None);
                start(game);
            }
            if let Some(code) = with(|h| h.key.take()) { self.lobby.key_pressed(code); }
            if with(|h| std::mem::take(&mut h.pad_heard)) { self.lobby.pad_heard(); }
            self.lobby.set_idle_controllers(with(|h| h.idle_pads));
            // The table's join prompt: A only while a controller is there;
            // without one, Enter, then G for a second player on the keyboard.
            let pad = with(|h| h.idle_pads > 0 || h.bound.iter().any(|d| d.is_some_and(|d| d.is_pad())));
            // Android lists a connected controller before it sends anything.
            #[cfg(target_os = "android")]
            let pad = pad || app::web::pads_connected() > 0;
            pad_present(pad);
            self.lobby.join_with = with(|h| {
                if pad { game_room::live::JoinWith::Pad }
                else if h.bound.contains(&Some(Device::Keyboard)) { game_room::live::JoinWith::Key("JOIN2") }
                else if h.bound.iter().any(|d| d.is_some_and(|d| d.is_keys())) { game_room::live::JoinWith::Nobody }
                // A phone or tablet has no keyboard until one types: nothing
                // to join with yet, so no prompt. (A browser assumes one.)
                else if cfg!(target_os = "android") && h.last_keys.is_none() { game_room::live::JoinWith::Nobody }
                else { game_room::live::JoinWith::Key("ENTER") }
            });
            for (game, png) in with(|h| std::mem::take(&mut h.covers)) { self.lobby.set_cover(&game, &png); }
            for (game, png) in with(|h| std::mem::take(&mut h.shots)) { self.lobby.set_screenshot(&game, &png); }
            fetch_ahead();
            #[cfg(target_arch = "wasm32")]
            first_cover_check();
            // A paused game can resume. Its successor warms only after
            // this visit to the room has presented and settled.
            #[cfg(target_arch = "wasm32")]
            super::worker_game::poll(with(|h| (h.on_screen.is_none() && h.loading.is_none() && h.waiting.is_none()).then_some(h.players.max(1))));
            if app::web::take_report_key() { with(|h| h.chord = Some(Chord::ReportBug)); }
            match with(|h| h.chord.take()) {
                Some(Chord::Next) => next_game(None),
                Some(Chord::Previous) => previous_game(),
                Some(Chord::ReportBug) => report_room_bug(),
                None => {}
            }
            self.lobby.tick(controls);
            super::sync_poses(&mut self.lobby.world);
            for request in self.lobby.embedded.as_mut().map(|e| e.take()).unwrap_or_default() {
                match request {
                    game_room::embed::Request::Command(msg) => {
                        // Following another couch: its host picks the games.
                        #[cfg(target_arch = "wasm32")]
                        if super::online::following() && matches!(msg["type"].as_str(), Some("next" | "previous" | "close_overlay")) { continue; }
                        self.command(&msg);
                    }
                    game_room::embed::Request::ControllerTimeout(id) => with(|h| controller_timeout(h, &id)),
                    game_room::embed::Request::RoomPickup { pending, player_id, swap: _ } => {
                        if let Some(seat) = with(|h| seat_of(h, &player_id)) { super::cloud::pickup(pending, seat); }
                    }
                    game_room::embed::Request::VisitRoom(code) => {
                        // This page follows that room's games (online.rs `?follow=CODE`).
                        #[cfg(target_arch = "wasm32")]
                        if let Some(w) = web_sys::window() { let _ = w.location().set_search(&format!("?follow={code}")); }
                        #[cfg(not(target_arch = "wasm32"))]
                        let _ = code;
                    }
                }
            }
        }
        fn pointer(&mut self, pointer: app::Pointer, size: [u32; 2]) { self.lobby.pointer(pointer, size); }
        fn rests(&mut self, focused: bool, covered: bool) -> bool { self.lobby.rests(focused, covered) }
        // The visit field over the QR code types with the keyboard.
        fn text_input(&self) -> bool { self.lobby.text_input() }
        fn text(&mut self, event: app::TextEvent) { self.lobby.text(event); }
        // The cursor points and clicks in the room: never captured.
        fn mouse_capture(&self) -> Option<bool> { Some(false) }
        fn draw(&mut self, frame: &mut Frame) -> Result<Draw, String> {
            // Only a direct launch can skip the room. When the already visible
            // room switches from compact to full lighting during Play, this
            // draw must replace its renderer before the host parks the room.
            // Otherwise Back has to compile the entire room on the first frame.
            let skip = frame.renderer().is_none() && with(|h| h.loading.is_some());
            #[cfg(target_arch = "wasm32")]
            if skip && app::web::room_shown() {
                app::web::log("Game Room: completing the lighting switch during Play");
            }
            #[cfg(target_arch = "wasm32")]
            let skip = skip && !app::web::room_shown();
            if skip {
                return Ok(Draw { cameras: Vec::new(), light: Default::default(), hud: render::hud::HudDrawList::new(frame.size) });
            }
            // The screen and GPU, for the catalog's "May stutter here".
            let device = game_room::host::HostDevice { gpu: frame.gpu.info.name.clone(), size: frame.size, phone: app::web::mobile() };
            // Logged again once the shelf arrives (the first frames come before it).
            let total = self.lobby.host.library().len();
            if self.lobby.host.device.as_ref() != Some(&device) || NOTED.with(|n| n.replace(total)) != total {
                let measured = self.lobby.host.library().iter().filter(|g| g["bench"][device.gpu.as_str()].is_object()).count();
                self.lobby.host.device = Some(device.clone());
                let stutter: Vec<String> = self.lobby.host.library().iter().filter(|g| !self.lobby.host.runs_smoothly(g)).map(|g| g["id"].as_str().unwrap_or("?").to_string()).collect();
                app::web::log(&format!("hardware notes: GPU '{}' {}x{}, {measured} of {total} games measured on it, may stutter: {}", device.gpu, device.size[0], device.size[1], if stutter.is_empty() { "none".into() } else { stutter.join(", ") }));
            }
            #[cfg(target_arch = "wasm32")]
            if frame.renderer().is_none() {
                // A Luau game can have installed its surface while the room's
                // own pipelines were compiling. Match the room's stock shaders
                // for both its stand-in and the renderer we keep for Back.
                let hooks = render::take_game_hooks();
                let result = self.lobby.draw(frame);
                render::put_game_hooks(hooks);
                return result;
            }
            self.lobby.draw(frame)
        }
        fn title(&self) -> Option<String> { self.lobby.title() }
        fn escape(&mut self) -> bool { self.lobby.escape() }
    }

    fn room_config() -> Config {
        // From native resolution, as the desktop room (src/main.rs): text and
        // pixel art read soft upscaled from the browser's default 1440 lines
        // (Joep, 27 November: "the lobby still renders in a pretty low res").
        // Adaptive quality still lowers it when the GPU can't keep 60 fps.
        Config { title: "Splitscreen Club".into(), size: [1600, 900], keyboard: true, pointer: true, max_render_height: Some(0), ..Default::default() }
    }

    /// Load `game` (its store id or folder; fetching its files the first
    /// time) and switch to it; the room waits behind it. A paused game is
    /// dropped, unless it is `game`: that one resumes.
    pub(crate) fn start(game: String) {
        // The paused game itself (the page's button, a phone's pick): resume it.
        let paused = with(|h| {
            let id = game_meta(&h.party, &game).and_then(|m| m["id"].as_str()).map(String::from)?;
            (h.on_screen.is_none() && h.paused.as_ref().is_some_and(|(p, _)| *p == id)).then_some(())
        });
        if paused.is_some() { return resume(); }
        // Following another couch: its host starts the game, for every couch
        // (online.rs). Joep, 8 December: Play on one couch started nothing
        // on the other.
        #[cfg(target_arch = "wasm32")]
        {
            let folder = with(|h| game_meta(&h.party, &game).and_then(|m| m["folder"].as_str()).map(String::from)).unwrap_or_else(|| game.clone());
            if super::online::ask_host(&game, &folder) { return; }
        }
        // A game needs a player: nobody here yet, so the room asks for one.
        // Started with nobody playing (the mouse on Play): whoever started it
        // plays. One seat waits for them, claimed by the first key or mouse
        // look in the game, or A on a pad, as a game link's seat is. A phone
        // or tablet has no keyboard: there the game waits for A.
        if !app::web::mobile() && with(|h| h.players == 0 && h.on_screen.is_none() && h.loading.is_none()) {
            app::web::log(&format!("{game}: started with nobody playing; the first key, mouse or A plays"));
            with(|h| { add_player(h, false); });
        }
        if with(|h| h.players == 0) {
            app::web::log(&format!("{game}: starts when someone joins; fetching it now"));
            prefetch(game);
            return;
        }
        // Not a game for fewer people than it needs (Relay Keepers with one).
        // (Following another couch: its host counts everyone's people.)
        #[cfg(target_arch = "wasm32")]
        let following = super::online::following() || super::online::picked_by_other_couch();
        #[cfg(not(target_arch = "wasm32"))]
        let following = false;
        if let Some(need) = with(|h| (!following && !fits(&h.party, &game, h.players)).then(|| min_players(&h.party, &game))) {
            app::web::log(&format!("{game}: needs {need} players; press a button on another controller to join"));
            return;
        }
        let found = with(|h| {
            let meta = game_meta(&h.party, &game)?;
            let entry = meta["web_entry"].as_str().map(String::from);
            let (id, folder) = (meta["id"].as_str()?.to_string(), meta["folder"].as_str()?.to_string());
            if h.loading.is_some() { return None; }
            h.loading = Some(id.clone());
            h.waiting = None;
            // Play next: the paused game stops now, not once the new one is
            // ready (its voices end too, before the new one starts its own).
            if h.paused.take().is_some() {
                warp::web::hush(None);
                set_session(h, None, "");
            }
            h.party["warm_session"] = json!({"game": id, "phase": "preparing", "progress": 50, "progress_label": "Loading"});
            h.dirty = true;
            h.cloud.refresh = true;
            Some((id, folder, h.players, entry))
        });
        let Some((game, folder, players, entry)) = found else { app::web::log(&format!("{game}: not on this page, or a game is loading")); return };
        #[cfg(target_arch = "wasm32")]
        let plan = super::quality::plan(&folder, players);
        #[cfg(target_arch = "wasm32")]
        NEXT_LOAD.with_borrow_mut(super::up_next::Queue::play);
        // Timed step by step (app::load_report): the bar follows what this
        // device took before, and the load goes to GlitchTip once its first
        // frame is on screen (app::web's on_screen, Android's first frame
        // after the switch).
        app::load_report::begin(&game);
        app::web::progress(Some(0.05), &format!("Loading {}", with(|h| title(&h.party, &game))));
        // Firefox (and Zen): behind the page's curtain, the room not drawn
        // while the game compiles (app::web::curtain). An HTML game not
        // opened ahead too, in any browser: its engine starts on the
        // page's thread.
        #[cfg(target_arch = "wasm32")]
        {
            let html_cold = entry.as_deref().is_some_and(|e| !super::html_game::opened_ahead(e, players));
            if app::web::curtain_wanted() || html_cold {
                let (name, cover) = with(|h| (title(&h.party, &game), game_meta(&h.party, &game).filter(|m| m["has_cover"] == true || m["web_cover"].is_string())
                    .map(|m| m["web_cover"].as_str().map(String::from).unwrap_or_else(|| format!("games/{folder}/cover.png")))));
                // The curtain's hints: the way back, with this table's glyph.
                if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                    let (glyph, class, _) = with(|h| back_glyph(h));
                    set_glyph(&doc, "curtain-back-key", glyph, class);
                }
                app::web::curtain(Some((&name, cover.as_deref())));
            }
        }
        // Its sound waits for its first frame on screen.
        #[cfg(target_arch = "wasm32")]
        app::web::hold_audio();
        app::web::spawn(async move {
            let t0 = web_time::Instant::now();
            // Not a Luau game (HTML, a built-in Rust game): it stays on this couch.
            let local = || {
                #[cfg(target_arch = "wasm32")]
                super::online::local_game(&folder);
            };
            #[cfg(target_arch = "wasm32")]
            let html = entry.map(|entry| super::html_game::HtmlGame::load(entry, with(|h| title(&h.party, &game)), players));
            #[cfg(target_arch = "wasm32")]
            if html.is_none() { super::html_game::drop_ahead(); }
            #[cfg(not(target_arch = "wasm32"))]
            let html = { let _ = entry; None };
            // Warmed in a worker (worker_game.rs, ?warm=worker): built and drawn already.
            #[cfg(target_arch = "wasm32")]
            let warmed = if html.is_none() && !super::online::couches() { super::worker_game::take(&plan, &with(|h| title(&h.party, &game))) } else { None };
            #[cfg(not(target_arch = "wasm32"))]
            let warmed: Option<(Config, Box<dyn Game>)> = None;
            let loaded = if let Some(w) = warmed { local(); Ok(w) } else if let Some(html) = html { local(); Ok(html) } else {
                // Prepared on the page while the room ran (worker_game.rs).
                #[cfg(target_arch = "wasm32")]
                let built = match super::worker_game::take_builtin(&plan).await {
                    Some(g) => Some(Ok(g)),
                    None => app::web::building_at(plan.level, super::worker_game::load_builtin_warm(&folder, players)).await,
                };
                #[cfg(not(target_arch = "wasm32"))]
                let built = super::builtin::load(&folder, players).await;
                match built {
                // A Rust game that plays online itself (rollback): it gets
                // the page's couches; the others stay on this couch.
                Some(Ok((c, mut g))) => {
                    #[cfg(target_arch = "wasm32")]
                    let online = super::online::wire_for(&folder, &with(|h| h.cloud.room_code().to_string())).is_some_and(|w| g.go_online(w));
                    #[cfg(not(target_arch = "wasm32"))]
                    let online = false;
                    if !online { local(); }
                    Ok((c, g))
                }
                Some(l) => { local(); l }
                // Online for other couches, or following another couch's
                // game (online.rs, engine/docs/online.md).
                None => {
                    // Online needs the room's code, which the cloud gives
                    // shortly after the page opens; a game that loads
                    // faster than that (a player's own, from a link) waits
                    // for it a moment, or it would stay off line.
                    #[cfg(target_arch = "wasm32")]
                    if warp::web::param("cloud").as_deref() != Some("off") && warp::web::param("online").as_deref() != Some("off") {
                        for _ in 0..50 {
                            if !with(|h| h.cloud.room_code().is_empty()) { break; }
                            app::web::sleep(100).await;
                        }
                    }
                    // Prepared on the page while the room or the game before
                    // it ran (worker_game.rs): only its graphics are left.
                    #[cfg(target_arch = "wasm32")]
                    let prepared = super::worker_game::take_prepared(&folder, players).await;
                    #[cfg(not(target_arch = "wasm32"))]
                    let prepared: Option<(warp::LuaGame, Option<app::Config>)> = None;
                    let loaded = match prepared {
                        Some((g, Some(cfg))) => Ok((cfg, g)),
                        Some((g, None)) => warp::web::load_graphics(&folder, g).await,
                        None => warp::web::load(&folder, Some(players)).await,
                    };
                    loaded.map(|(mut c, mut g)| {
                    #[cfg(target_arch = "wasm32")]
                    super::online::loaded(&folder, &with(|h| h.cloud.room_code().to_string()), &mut c, &mut g);
                    (c, Box::new(g) as Box<dyn Game>)
                    })
                }
            } };

            // Its first frame compiles and uploads the scene, which can take
            // seconds on a tablet: the bar says so before that frame, and the
            // room draws it once (a frame or two) before the switch.
            if loaded.is_ok() {
                app::web::progress(Some(0.95), &format!("{}: preparing the graphics", with(|h| title(&h.party, &game))));
                follow_loading();
                app::web::sleep(60).await;
            }
            with(|h| {
                h.loading = None;
                h.party["warm_session"] = Value::Null;
                h.dirty = true;
                let (cfg, game_box) = match loaded {
                    Ok(l) => l,
                    Err(e) => {
                        app::web::log(&format!("{folder}: {e}"));
                        app::load_report::cancel();
                        #[cfg(not(target_arch = "wasm32"))]
                        app::web::progress(None, "Could not load");
                        #[cfg(target_arch = "wasm32")]
                        app::web::load_failed();
                        // Said in the room, on every host: the game and why
                        // (Joep, 10 December 2026: a game that didn't load
                        // was skipped without a word).
                        show_load_error(h, &game, &e.to_string());
                        return;
                    }
                };
                if h.load_error_at.take().is_some() { h.party["load_error"] = Value::Null; }
                app::web::log(&format!("{folder}: ready {:.0} ms after Play", t0.elapsed().as_secs_f32() * 1000.0));
                h.paused = None;
                // From the room: keep it. From another game (the page's
                // buttons): that game goes, the room is already kept.
                // The renderer made ahead (worker_game.rs): only in a browser.
                #[cfg(target_arch = "wasm32")]
                {
                    let keep: Option<app::web::Keep> = if h.on_screen.is_none() {
                        Some(Box::new(|p| with(|h| h.room = Some(p))))
                    } else { None };
                    app::web::switch_planned(cfg, game_box, super::worker_game::take_renderer(), plan, keep);
                }
                #[cfg(not(target_arch = "wasm32"))]
                if h.on_screen.is_none() { app::web::switch_keeping(cfg, game_box, |p| with(|h| h.room = Some(p))); } else { app::web::switch(cfg, game_box); }
                h.on_screen = Some(game.clone()); app::web::set_in_game(true);
                // Direct starts and the page picker bypass next_game. Keep the
                // TV queue in the same order for every successful start.
                #[cfg(target_arch = "wasm32")]
                if let Some(entries) = h.party["playlist"]["entries"].as_array_mut()
                    && let Some(i) = entries.iter().position(|e| e["game"] == game) {
                    let entry = entries.remove(i);
                    entries.push(entry);
                }
                set_session(h, Some(&game), "running");
                h.played.retain(|g| *g != game);
                h.played.push(game.clone());
                let text = format!("Started {}", title(&h.party, &game));
                note(h, "game_started", &text, Some(&game));
                back_hint(h, &game);
                // An open beta: say so as it starts (Joep, 27 November 2026).
                if game_meta(&h.party, &game).is_some_and(|m| m["beta"] == true) {
                    h.beta_started = Some((game.clone(), web_time::Instant::now()));
                    show_hint("✓", &format!("{} is a beta", title(&h.party, &game)), "Afterwards the table is asked how it was");
                }
                // After the Back hint (the first game's 7 s) in the same place.
                h.kb_hint = Some((game.clone(), web_time::Instant::now() + std::time::Duration::from_secs_f32(if h.played.len() == 1 { 7.5 } else { 1.0 })));
            });
        });
    }

    /// The game being started reports its steps ([`app::web::progress`]):
    /// the room's loading card follows them, every phase counted, instead
    /// of a fixed 50% (Joep: it sat at 200/200, then waited uncounted).
    fn follow_loading() {
        with(|h| {
            let Some(id) = h.loading.clone() else { return };
            let (Some(f), step) = app::web::loading() else { return };
            let progress = (f.clamp(0.0, 1.0) * 100.0).round() as i64;
            let label = step.split_once(": ").map_or(step.as_str(), |(_, s)| s).to_string();
            let warm = &h.party["warm_session"];
            if warm["game"] == id.as_str() && (warm["progress"] != progress || warm["progress_label"] != label.as_str()) {
                h.party["warm_session"] = json!({"game": id, "phase": "preparing", "progress": progress, "progress_label": label});
                h.dirty = true;
            }
        });
    }

    /// Picked with nobody here: fetch the game's files ahead (the TV shows
    /// the bar), and start it once someone joins ([`Room::tick`]).
    fn prefetch(game: String) {
        let found = with(|h| {
            let meta = game_meta(&h.party, &game)?;
            let id = meta["id"].as_str()?.to_string();
            let folder = meta["folder"].as_str()?.to_string();
            let html = meta["web_entry"].is_string();
            if h.waiting.as_deref() == Some(id.as_str()) { return None; }
            h.waiting = Some(id.clone());
            Some((id, folder, html))
        });
        let Some((id, folder, html)) = found else { return };
        app::web::clear_prefetched();
        let name = with(|h| title(&h.party, &id));
        let status = move |progress: u32, label: &str| with(|h| if h.waiting.as_deref() == Some(id.as_str()) && h.loading.is_none() {
            h.party["warm_session"] = json!({"game": id, "phase": if progress >= 100 { "ready" } else { "preparing" }, "progress": progress, "progress_label": label});
            h.dirty = true;
            // The page's card too: the bar while it loads, then out of the
            // way (the room says to press A).
            if progress >= 100 { app::web::progress(None, label) } else { app::web::progress(Some(progress as f32 / 100.0), &format!("{name}: {label}")) }
        });
        if html || with(|h| game_meta(&h.party, &game).is_some_and(|m| m["own_files"].is_string())) { return status(100, "Press A to join"); }
        status(0, "Loading");
        app::web::spawn(async move {
            let list = match app::web::fetch(&format!("games/{folder}/files.json")).await.and_then(|b| serde_json::from_slice::<Vec<String>>(&b).map_err(|e| e.to_string())) {
                Ok(l) => l,
                Err(e) => { app::web::log(&format!("{folder}: {e}")); return status(100, "Press A to join"); }
            };
            for (i, rel) in list.iter().enumerate() {
                // Picked something else meanwhile: stop.
                if with(|h| h.waiting.as_deref() != Some(folder_id(&h.party, &folder).as_str())) { return; }
                if let Err(e) = app::web::prefetch(&format!("games/{folder}/{rel}")).await { app::web::log(&e); }
                status((i + 1) as u32 * 99 / list.len().max(1) as u32, "Loading · press A to join");
            }
            status(100, "Press A to join");
        });
    }

    #[cfg(target_arch = "wasm32")]
    thread_local! {
        static NEXT_LOAD: RefCell<super::up_next::Queue> = RefCell::new(Default::default());
        static CHECKED: std::cell::Cell<Option<web_time::Instant>> = const { std::cell::Cell::new(None) };
    }

    /// The TV's first compatible title. A paused or playing title already has
    /// its own renderer and is not another scene to prepare.
    #[cfg(target_arch = "wasm32")]
    fn selection(h: &Host) -> Option<(String, super::up_next::Target, Option<String>)> {
        let players = h.players.max(1);
        let current = h.on_screen.as_deref().or_else(|| h.paused.as_ref().map(|p| p.0.as_str()));
        let id = h.party["playlist"]["entries"].as_array()?.iter().filter_map(|e| e["game"].as_str())
            .find(|id| Some(*id) != current && fits(&h.party, id, players))?;
        let meta = game_meta(&h.party, id)?;
        if meta["own_files"].is_string() { return None; }
        let target = super::up_next::Target { folder: meta["folder"].as_str()?.into(), players };
        Some((id.into(), target, meta["web_entry"].as_str().map(String::from)))
    }

    #[cfg(target_arch = "wasm32")]
    fn fetch_ahead() {
        use super::up_next::Action;
        if CHECKED.get().is_some_and(|t| t.elapsed().as_millis() < 250) { return; }
        if with(|h| h.loading.is_some() || h.waiting.is_some()) { return; }
        if !app::web::in_game() && !app::web::room_shown() { return; }
        CHECKED.set(Some(web_time::Instant::now()));
        let pick = with(|h| selection(h));
        if let Some((id, next, Some(entry))) = &pick
            && !app::web::in_game() && app::web::room_steady() {
            super::html_game::preload(id, entry, &with(|h| title(&h.party, id)), next.players);
        }
        let next = pick.as_ref().and_then(|(_, target, entry)| entry.is_none().then(|| target.clone()));
        let action = NEXT_LOAD.with_borrow_mut(|q| q.select(next.clone()));
        super::worker_game::want(next.as_ref().filter(|_| action == Action::Prepare));
        if !app::web::in_game() {
            let status = match pick {
                Some((id, target, None)) => {
                    let label = if action == Action::Prepare {
                        super::worker_game::preparation_label(&target.folder, target.players)
                    } else { "FETCHING" };
                    json!({"game": id, "label": label})
                }
                _ => Value::Null,
            };
            with(|h| if h.party["up_next_status"] != status {
                h.party["up_next_status"] = status;
                h.dirty = true;
            });
        }
        let Some(next) = next.filter(|_| action == Action::Download) else { return };
        let folder = next.folder;
        app::web::clear_prefetched();
        app::web::spawn(async move {
            let start = web_time::Instant::now();
            let result = fetch_selection(&folder).await;
            NEXT_LOAD.with_borrow_mut(|q| q.downloaded(&folder, result.is_ok()));
            match result {
                Ok(bytes) => app::web::log(&format!("{folder}: fetched ahead, {:.1} MB in {:.1} s", bytes as f64/1e6, start.elapsed().as_secs_f32())),
                Err(e) if NEXT_LOAD.with_borrow(|q| q.wants(&folder)) => {
                    app::web::log(&format!("{folder}: prefetch failed: {e}"));
                    CHECKED.set(Some(web_time::Instant::now() + std::time::Duration::from_secs(3)));
                }
                _ => {}
            }
        });
    }

    #[cfg(target_arch = "wasm32")]
    async fn fetch_selection(folder: &str) -> Result<usize, String> {
        let path = format!("games/{folder}/files.json");
        let manifest = app::web::fetch(&path).await?;
        let files = serde_json::from_slice::<Vec<String>>(&manifest).map_err(|e| e.to_string())?;
        let mut bytes = 0;
        for rel in files {
            if !NEXT_LOAD.with_borrow(|q| q.wants(folder)) { return Err("selection changed".into()); }
            bytes += app::web::prefetch(&format!("games/{folder}/{rel}")).await?;
        }
        if !NEXT_LOAD.with_borrow(|q| q.wants(folder)) { return Err("selection changed".into()); }
        app::web::keep_prefetched(path, manifest);
        Ok(bytes)
    }
    /// The native host on a phone downloads a game's files the first time
    /// it needs them (app::android keeps them on the phone): this fetches
    /// the next game the playlist would start for these players while the
    /// room or the current game runs, so starting it reads from the phone.
    /// Only files, no GPU work; one game at a time, checked every 2 s.
    #[cfg(target_os = "android")]
    fn fetch_ahead() {
        {
            thread_local! {
                static CHECKED: std::cell::Cell<Option<web_time::Instant>> = const { std::cell::Cell::new(None) };
                static FETCHED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
                static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
            }
            if BUSY.get() || CHECKED.get().is_some_and(|t| t.elapsed().as_secs_f32() < 0.5) { return; }
            // A game picked before anyone joined is fetching its own files.
            if with(|h| h.waiting.is_some() || h.loading.is_some()) { return; }
            CHECKED.set(Some(web_time::Instant::now()));
            let next = with(|h| {
                let players = h.players.max(1);
                h.party["playlist"]["entries"].as_array()?.iter().filter_map(|e| e["game"].as_str())
                    .filter(|g| h.on_screen.as_deref() != Some(*g) && fits(&h.party, g, players))
                    .find_map(|g| {
                        let meta = game_meta(&h.party, g)?;
                        if meta["web_entry"].is_string() || meta["own_files"].is_string() { return None; }
                        let folder = meta["folder"].as_str()?.to_string();
                        (!FETCHED.with(|f| f.borrow().contains(&folder))).then_some(folder)
                    })
            });
            // Only the first game up; once it is here, the next one waits
            // until it becomes first.
            let Some(folder) = next else { return };
            let first = with(|h| {
                let players = h.players.max(1);
                h.party["playlist"]["entries"].as_array().and_then(|l| l.iter().filter_map(|e| e["game"].as_str())
                    .find(|g| h.on_screen.as_deref() != Some(*g) && fits(&h.party, g, players))
                    .and_then(|g| game_meta(&h.party, g)?["folder"].as_str().map(String::from)))
            });
            if first.as_deref() != Some(folder.as_str()) { return; }
            BUSY.set(true);
            app::web::spawn(async move {
                let started = web_time::Instant::now();
                let mut bytes = 0;
                match app::web::fetch(&format!("games/{folder}/files.json")).await.and_then(|b| serde_json::from_slice::<Vec<String>>(&b).map_err(|e| e.to_string())) {
                    Ok(list) => for rel in &list {
                        match app::web::prefetch(&format!("games/{folder}/{rel}")).await { Ok(n) => bytes += n, Err(e) => app::web::log(&e) }
                    },
                    Err(e) => app::web::log(&format!("{folder}: {e}")),
                }
                app::web::log(&format!("{folder}: fetched ahead, {:.1} MB in {:.1} s", bytes as f64 / 1e6, started.elapsed().as_secs_f32()));
                FETCHED.with(|f| f.borrow_mut().push(folder));
                BUSY.set(false);
            });
        }
    }

    /// The page's first loading screen, held over the room in Firefox
    /// (app::web::hold_first_cover), goes once the game up next is ready
    /// with its shaders compiled behind it, there is none, or after 60 s.
    #[cfg(target_arch = "wasm32")]
    fn first_cover_check() {
        if !app::web::first_cover() || !app::web::room_shown() { return; }
        let next = with(|h| {
            let players = h.players.max(1);
            let g = h.party["playlist"]["entries"].as_array()?.iter().filter_map(|e| e["game"].as_str())
                .find(|g| fits(&h.party, g, players))?;
            let meta = game_meta(&h.party, g)?;
            if meta["own_files"].is_string() { return None; }
            Some((title(&h.party, g), meta["web_entry"].as_str().map(String::from), meta["folder"].as_str()?.to_string(), players))
        });
        let waited = app::web::shown_for();
        let done = match &next {
            None => true,
            Some((_, Some(entry), _, players)) => super::html_game::ready_ahead(entry, *players),
            Some((_, None, folder, players)) => super::worker_game::ready_ahead(folder, *players),
        };
        if done || waited > 60.0 || with(|h| h.loading.is_some() || h.on_screen.is_some()) { app::web::release_first_cover(); return; }
        if let Some((name, ..)) = next { app::web::first_cover_step(&format!("Getting {name} ready")); }
    }

    /// While a game is on screen the room doesn't tick: this keeps the game
    /// after it coming (its files, and warming it in a worker where the
    /// page does that) once the current one has run 3 s (Joep, 28 November
    /// 2026: the next game loads as soon as the current one is loaded).
    #[cfg(target_arch = "wasm32")]
    async fn while_playing() {
        let mut since: Option<(String, web_time::Instant)> = None;
        loop {
            app::web::sleep(500).await;
            let playing = with(|h| (h.paused.is_none() && h.loading.is_none()).then(|| h.on_screen.clone()).flatten());
            let Some(game) = playing.filter(|_| app::web::playing_steadily()) else { since = None; continue };
            if since.as_ref().is_none_or(|(g, _)| *g != game) { since = Some((game, web_time::Instant::now())); }
            if since.as_ref().is_some_and(|(_, t)| t.elapsed().as_secs_f32() < 3.0) { continue; }
            fetch_ahead();
            super::worker_game::poll(Some(with(|h| h.players.max(1))));
        }
    }

    /// The store id of the game in `folder`.
    fn folder_id(party: &Value, folder: &str) -> String {
        party["library"].as_array().into_iter().flatten().find(|g| g["folder"] == folder).and_then(|g| g["id"].as_str()).unwrap_or(folder).to_string()
    }

    /// TV Resume: the paused game comes back where it was.
    pub(crate) fn resume() {
        with(|h| {
            let Some((game, paused)) = h.paused.take() else { return };
            #[cfg(target_arch = "wasm32")]
            if let Some(session) = h.party["active_session"]["id"].as_str() {
                super::html_game::show_again(session);
            }
            #[cfg(target_arch = "wasm32")]
            app::web::hold_audio();
            app::web::resume(paused, Some(Box::new(|p| with(|h| h.room = Some(p)))));
            #[cfg(target_arch = "wasm32")]
            super::online::on_screen(true);
            warp::web::hush(Some(false));
            h.on_screen = Some(game.clone()); app::web::set_in_game(true);
            set_session(h, Some(&game), "running");
        });
    }

    /// One bug report per 10 seconds (a held chord, a key repeat).
    fn bug_allowed(h: &mut Host) -> bool {
        let now = web_time::Instant::now();
        if h.bug_at.is_some_and(|at| now.duration_since(at).as_secs() < 10) { return false; }
        h.bug_at = Some(now);
        true
    }

    /// Tell the table a bug was reported: the room log, and a hint on
    /// screen. What to do next comes with the cloud's answer (the bug
    /// panel), not here: a guest may have no phone linked.
    fn bug_noted(h: &mut Host, game: Option<&str>) {
        let text = match game {
            Some(g) => format!("Bug reported in {}", title(&h.party, g)),
            None => "Bug reported".to_string(),
        };
        note(h, "game", &format!("{text}."), game);
        show_hint("✓", &text, "");
    }

    /// The report never reached the cloud: say so, instead of a panel.
    pub(crate) fn bug_failed(why: &str) {
        with(|h| { h.links["bug"] = Value::Null; h.links_dirty = true; });
        app::web::tap_opens(None, 0.0);
        show_hint("!", why, "");
    }

    /// Back + Y or F4 in the room.
    fn report_room_bug() {
        if with(bug_allowed) { report_bug(None, None, false); }
    }

    /// Back + Y or F4 in a game: report the bug and keep playing.
    fn report_game_bug() {
        let Some((game, name, html)) = with(|h| {
            let game = h.on_screen.clone()?;
            if !bug_allowed(h) { return None; }
            let html = game_meta(&h.party, &game).is_some_and(|m| m["web_entry"].is_string());
            Some((game.clone(), title(&h.party, &game), html))
        }) else { return };
        report_bug(Some(game), Some(name), html);
    }

    fn report_bug(game: Option<String>, title: Option<String>, html: bool) {
        // An HTML game draws outside the engine's canvas: no screenshot.
        let capture = !html && app::web::can_capture();
        #[cfg(target_arch = "wasm32")]
        if super::cloud::report_playtest_bug(game.as_deref(), title.as_deref(), capture) { return; }
        with(|h| bug_noted(h, game.as_deref()));
        if !capture { super::cloud::report_bug(game, title, None); return; }
        app::web::capture_frame(Box::new(move |size, rgba| {
            let img = image::RgbaImage::from_raw(size[0], size[1], rgba);
            super::cloud::report_bug(game, title, img.as_ref());
        }));
    }

    fn leave(why: app::web::Exit) -> bool {
        if why == app::web::Exit::ReportBug { report_game_bug(); return false; }
        with(|h| {
            if h.on_screen.is_none() { return false; }
            let Some(room) = h.room.take() else { return false };
            let game = h.on_screen.take().unwrap_or_default();
            app::web::set_in_game(false);
            #[cfg(target_arch = "wasm32")]
            super::online::on_screen(false);
            if why != app::web::Exit::Quit {
                // Back + RB / LB in the game: straight on to another game
                // (the room plays the chord on its next tick).
                h.chord = match why {
                    app::web::Exit::Next => Some(Chord::Next),
                    app::web::Exit::Previous if !h.played.is_empty() => Some(Chord::Previous),
                    _ => None,
                };
            }
            let keep = why != app::web::Exit::Quit;
            #[cfg(target_arch = "wasm32")]
            let keep = super::html_game::pause() && keep;
            // Out of an open beta played a while: ask the table how it was,
            // once per page (cloud.rs `beta_played`).
            let beta = h.beta_started.take_if(|(g, _)| *g == game).is_some_and(|(_, at)| at.elapsed() >= BETA_PLAY);
            if beta && !h.beta_asked.contains(&game) && let Some(meta) = game_meta(&h.party, &game) {
                h.beta_asked.push(game.clone());
                super::cloud::beta_played(game.clone(), title(&h.party, &game), meta["version"].as_str().unwrap_or("").to_string());
            }
            let html = game_meta(&h.party, &game).is_some_and(|m| m["web_entry"].is_string());
            if keep {
                // Its last frame goes on the TV while it waits (an HTML game:
                // its own canvas, grabbed by html-game.js as it paused).
                #[cfg(target_arch = "wasm32")]
                if html {
                    let id = game.clone();
                    app::web::spawn(async move {
                        match super::html_game::take_shot().await {
                            Some(png) => { app::web::log(&format!("{id}: its last frame on the TV ({} KB)", png.len() / 1024)); with(|h| h.shots.push((id, png))); }
                            None => app::web::log(&format!("{id}: no picture of its last frame for the TV")),
                        }
                    });
                }
                if !html {
                    let id = game.clone();
                    app::web::capture_frame(Box::new(move |size, rgba| {
                        let Some(img) = image::RgbaImage::from_raw(size[0], size[1], rgba) else { return };
                        let small = image::imageops::thumbnail(&img, 640, (640 * size[1] / size[0].max(1)).max(1));
                        let mut png = Vec::new();
                        if small.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).is_ok() {
                            with(|h| h.shots.push((id, png)));
                        }
                    }));
                }
                let name = game.clone();
                app::web::resume(room, Some(Box::new(move |p| with(|h| h.paused = Some((name, p))))));
                // Its loops and music wait silently with it (Joep: the sound went on).
                warp::web::hush(Some(true));
                set_session(h, Some(&game), "paused");
            } else {
                app::web::resume(room, None);
                warp::web::hush(None);
                set_session(h, None, "");
            }
            true
        })
    }

    pub fn main() {
        #[cfg(target_arch = "wasm32")]
        script::web::init();
        app::web::install_panic_hook();
        // The loading screen: the browser page's (index.html), drawn by
        // the shared game_room::loading on the native phone host.
        #[cfg(target_os = "android")]
        {
            let poster = warp::web::param("game").is_none() && warp::web::param("project").is_none() && warp::web::param("poster").as_deref() != Some("off");
            app::web::loading_screen(move |s| super::cloud::JOIN.with(|j| {
                let join = j.borrow();
                game_room::loading::draw(s.list, &game_room::loading::Screen { size: s.size, css: s.css, fraction: s.fraction, step: s.step,
                    pads: s.pads, ready: s.ready, keyboard: false, join: join.as_ref(), poster, nod: s.nod, time: s.time });
            }));
        }
        // Loading a game shows the page's small card at the bottom (and the
        // TV): a pick from the catalog covers the TV, so the TV alone was
        // no feedback (2026-11-24).
        app::web::spawn(async {
            if let Err(e) = run().await { app::web::progress(Some(0.3), &format!("Could not start: {e}")); app::web::log(&e); }
        });
    }

    async fn run() -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        let bytes = super::html_game::catalog_json().await.map_err(|e| format!("Game catalog: {e:?}"))?
            .as_string().ok_or("Game catalog was not JSON")?.into_bytes();
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = app::web::fetch("games/library.json").await?;
        let mut library: Vec<Value> = serde_json::from_slice(&bytes).map_err(|e| format!("games/library.json: {e}"))?;
        // A player's own game (`?project=TOKEN`, the app's Play): fetched
        // from the cloud, first on the shelf, and started below.
        let own = match warp::web::param("project") {
            Some(token) if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) => {
                app::web::progress(Some(0.3), "Getting your game");
                let url = format!("{}/v1/game-files/{token}", own_origin());
                match warp::web::fetch_project(&url).await {
                    Ok((id, title)) => { library.insert(0, own_entry(&id, &title, &url)); Some(id) }
                    Err(e) => { app::web::log(&format!("Your game: {e}")); None }
                }
            }
            _ => None,
        };
        // Only what this host can start: a web export (Godot's, `web_entry`)
        // needs a browser page, and each host builds in only some Rust games
        // (builtin.rs). The rest stays off the shelf instead of being picked
        // and silently skipped.
        let (library, left_out): (Vec<Value>, Vec<Value>) = library.into_iter().partition(super::builtin::runs_here);
        if !left_out.is_empty() {
            app::web::log(&format!("Not on this host: {}", left_out.iter().filter_map(|g| g["title"].as_str()).collect::<Vec<_>>().join(", ")));
        }
        // A game link (`?game=`) seats one player unless `?players=` says
        // otherwise: the first key, mouse look or A on a pad claims it.
        let players = warp::web::param("players").and_then(|p| p.parse().ok())
            .unwrap_or(if warp::web::param("game").is_some() || own.is_some() { 1 } else { 0usize }).min(MAX_SEATS);
        // A reload keeps the table: the seats of a moment ago come back
        // (cloud.rs restored_seats), so the profiles on them stay put and
        // the first key or pad takes its seat again (Joep refreshed /play/
        // and lost his place). Not with an explicit `?players=`.
        let players = if warp::web::param("players").is_some() { players } else { players.max(super::cloud::restored_seats().len()).min(MAX_SEATS) };
        // The room's QR code on the loading screen while the room is built.
        super::cloud::register_early();
        app::web::progress(Some(0.31), "Building the Game Room");
        let t0 = web_time::Instant::now();
        let mut options = game_room::stage::Options::default();
        // The room's cheap tier wherever the shell's phone preset is on: a
        // phone or tablet browser, `?quality=low` or `?quality=mobile`
        // (`?quality=full` turns both off).
        options.low = app::web::mobile();
        // The light baked ahead (game-room bake-light): a page bakes on one
        // thread, which takes most of a minute. Without it, fewer rays.
        match app::web::fetch("room-light.bin").await {
            Ok(bytes) => options.light_cache = Some(bytes),
            Err(e) => { app::web::log(&format!("room-light.bin: {e}; baking the light here")); options.rays = 16; }
        }
        let mut lobby = Lobby::new(options, players, 0)?;
        // The page (or app) is the host: it closes with its tab, starts no
        // game for an empty room, a browser follows other rooms itself, and
        // a phone has no keyboard.
        lobby.embedded = Some(game_room::embed::Embedded::new(game_room::embed::Caps {
            no_quit: true,
            play_needs_player: true,
            follows_rooms: cfg!(target_arch = "wasm32"),
            // A phone or tablet has no keyboard to join with.
            no_keyboard: cfg!(target_os = "android"),
        }));
        lobby.host.no_jukebox = true;
        // Private until somebody opens the room to strangers (Joep,
        // 29 November 2026); the one-time 16+ yes is remembered here.
        lobby.host.public = false;
        lobby.host.public_confirmed = app::web::stored("splitscreen-public-ok").is_some();
        lobby.remember_view();
        app::web::log(&format!("Game Room built in {:.0} ms", t0.elapsed().as_secs_f32() * 1000.0));
        // The demo party, with this page's games, no phones and nothing loading.
        let mut party = lobby.host.party.clone();
        // A game this host loads for the TV always starts once loaded (or
        // once someone joins); it can't only load (host.rs tv_station).
        party["start_pending"] = json!(true);
        party["start_hold"] = json!(false);
        let library: Vec<Value> = library.into_iter().enumerate().map(|(i, mut g)| { if g["color"].is_null() { g["color"] = json!(COLORS[i % COLORS.len()]); } g }).collect();
        // The queue starts in a fresh random order each time (Joep: not the
        // same first game every evening).
        let mut entries: Vec<Value> = library.iter().map(|g| json!({"game": g["id"], "title": g["title"]})).collect();
        let mut seed = getrandom::u64().unwrap_or(0x9e37_79b9_7f4a_7c15);
        for i in (1..entries.len()).rev() {
            seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
            entries.swap(i, (seed % (i as u64 + 1)) as usize);
        }
        // One open beta (gamenight.json "beta") is suggested up front, so a
        // group gets to try it and tell its maker how it was.
        let beta = |id: &Value| library.iter().any(|g| g["id"] == *id && g["beta"] == true);
        if let Some(i) = entries.iter().position(|e| beta(&e["game"])) { let e = entries.remove(i); entries.insert(0, e); }
        // Your own game goes first in the queue.
        if let Some(id) = &own {
            if let Some(i) = entries.iter().position(|e| e["game"] == id.as_str()) { let e = entries.remove(i); entries.insert(0, e); }
        }
        party["playlist"] = json!({"entries": entries, "current": null});
        party["library"] = Value::Array(library);
        party["phones"] = json!([]);
        party["warm_session"] = Value::Null;
        party["active_session"] = Value::Null;
        if let Some(o) = party.as_object_mut() { o.remove("now_playing"); }
        if let Some(list) = party["players"].as_array_mut() {
            for (i, p) in list.iter_mut().enumerate() { p["name"] = json!(format!("Player {}", i + 1)); }
        }
        // A face and skin of its own per page (Joep, 29 November 2026: host
        // and joiner both had the same "random" face).
        let look_offset = (getrandom::u64().unwrap_or(0) % 60) as usize;
        if let Some(list) = party["players"].as_array_mut() {
            for (i, p) in list.iter_mut().enumerate() {
                p["avatar"] = json!(game_room::face::demo(i + look_offset));
                p["skin_color"] = json!(SKINS[(i + look_offset) % SKINS.len()]);
            }
        }
        let own_looks = party["players"].as_array().cloned().unwrap_or_default();
        lobby.set_party(party.clone());
        // Nobody at the doors until the cloud room reports someone.
        let links = json!({"room": {"pending": []}, "linked": {}});
        lobby.set_links(links.clone());
        with(|h| {
            h.party = party; h.players = players; h.base = players; h.bound = vec![None; players];
            h.phone = vec![false; players]; h.next_id = players; h.links = links; h.own_looks = own_looks; h.look_offset = look_offset;
            // A direct game load can finish before the room's first device tick.
            warp::web::set_seats(seats(h));
            app::web::set_players(players_named(h));
        });
        // The catalog's covers, fetched after the room is up (it shows a
        // title card until a cover arrives).
        let covers: Vec<(String, String)> = with(|h| h.party["library"].as_array().into_iter().flatten()
            .filter(|g| g["has_cover"] == true)
            .filter_map(|g| {
                let folder = g["folder"].as_str()?;
                let url = g["web_cover"].as_str().map(String::from).unwrap_or_else(|| format!("games/{folder}/cover.png"));
                Some((g["id"].as_str()?.to_string(), url))
            }).collect());
        // The TV's gameplay screenshots (build-web.py copies the store's).
        let shots: Vec<(String, String)> = with(|h| h.party["library"].as_array().into_iter().flatten()
            .filter(|g| g["has_screenshot"] == true)
            .filter_map(|g| Some((g["id"].as_str()?.to_string(), format!("games/{}/screenshot.png", g["folder"].as_str()?)))).collect());
        // Games built without a cover (no assets/gamenight/cover.png in
        // their folder: Neon Trails, Stack Together, Bombing Bugs) take the
        // store's, from the cloud's catalog (Joep, 30 November 2026).
        let missing: Vec<String> = with(|h| h.party["library"].as_array().into_iter().flatten()
            .filter(|g| g["has_cover"] != true).filter_map(|g| g["id"].as_str().map(String::from)).collect());
        app::web::spawn(async move {
            for (game, url) in covers {
                match app::web::fetch(&url).await {
                    Ok(png) => with(|h| h.covers.push((game, png))),
                    Err(e) => app::web::log(&format!("{url}: {e}")),
                }
            }
            if !missing.is_empty() && warp::web::param("cloud").as_deref() != Some("off") {
                let catalog = app::web::fetch(&format!("{}/v1/catalog", app::web::origin())).await.ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
                let list = catalog.as_ref().and_then(|c| c["games"].as_array().or_else(|| c.as_array())).cloned().unwrap_or_default();
                for game in missing {
                    let Some(url) = list.iter().find(|g| g["id"].as_str() == Some(game.as_str())).and_then(|g| g["cover"].as_str()) else { continue };
                    // From this page's origin, where the catalog came from (the
                    // cloud sends no CORS headers).
                    let url = url.find("/v1/").map_or(url.to_string(), |i| format!("{}{}", app::web::origin(), &url[i..]));
                    match app::web::fetch(&url).await {
                        Ok(png) => with(|h| h.covers.push((game, png))),
                        Err(e) => app::web::log(&format!("{url}: {e}")),
                    }
                }
            }
            // The screenshots (about 1 MB each) wait for the room's first
            // paint: they only dress the TV (Joep, 28 November 2026).
            #[cfg(target_arch = "wasm32")]
            while !app::web::room_shown() { app::web::sleep(250).await; }
            for (game, url) in shots {
                match app::web::fetch(&url).await {
                    Ok(png) => with(|h| h.shots.push((game, png))),
                    Err(e) => app::web::log(&format!("{url}: {e}")),
                }
            }
        });
        // `?idle=MINUTES`: how long without input until the room rests (0: never).
        if let Some(minutes) = app::web::query_param("idle").and_then(|v| v.parse().ok()) { splitscreen_club::idle::set_minutes(minutes); }
        app::web::on_exit(leave);
        app::web::on_devices(|d| with(|h| devices(h, d)));
        // Once the room is up, a game loading shows on the room's own card
        // and TV (follow_loading), not also on the page's box over it
        // (Joep: the same notice twice). Errors still show on the page.
        app::web::quiet_progress();
        app::web::run(room_config(), Box::new(Room { lobby }));
        #[cfg(target_arch = "wasm32")]
        app::web::spawn(while_playing());
        super::cloud::start(players);
        #[cfg(target_arch = "wasm32")]
        super::online::start();
        #[cfg(target_arch = "wasm32")]
        let following = super::online::following();
        #[cfg(not(target_arch = "wasm32"))]
        let following = false;
        let direct = own.or_else(|| warp::web::param("game")).filter(|_| !following);
        // `?cover=on` (Firefox, Zen): the game up next gets ready behind the
        // first loading screen. Off by default: the loading screen never
        // waits for a game, it goes to the room (Joep, Zen, 3 December 2026:
        // it ended on "Getting Dead Miles ready"). Without it the first Play
        // compiles behind the curtain (app::web::curtain).
        #[cfg(target_arch = "wasm32")]
        if direct.is_none() && app::web::curtain_wanted() && warp::web::param("cover").as_deref() == Some("on") { app::web::hold_first_cover(); }
        if let Some(game) = direct {
            // run() starts WebGPU asynchronously. Planning now would classify
            // every direct Auto link as an unknown adapter.
            #[cfg(target_arch = "wasm32")]
            if super::builtin::is_builtin(&game) && app::graphics::chosen().is_none() {
                with(|h| h.after_gpu = Some(game));
                return Ok(());
            }
            start(game);
        }
        Ok(())
    }

    /// Where the play link points: the cloud this page talks to.
    fn own_origin() -> String {
        match warp::web::param("cloud") {
            Some(o) if o != "off" => o.trim_end_matches('/').to_string(),
            _ => app::web::origin(),
        }
    }

    /// A shelf entry for a player's own game: its files are in the vfs
    /// already ([`warp::web::fetch_project`]), so nothing is fetched ahead.
    fn own_entry(id: &str, title: &str, url: &str) -> Value {
        json!({"id": id, "folder": id, "title": title, "own_files": url, "min_players": 1, "keyboard": true})
    }

    /// The play link of `game` when it is a player's own game, for a
    /// couch that follows this one (online.rs).
    #[allow(dead_code)]
    pub(crate) fn own_files(game: &str) -> Option<String> {
        with(|h| game_meta(&h.party, game)?["own_files"].as_str().map(String::from))
    }

    /// The host plays a player's own game: fetch it from its play link,
    /// put it on this page's shelf and play it (a following couch).
    #[allow(dead_code)]
    pub(crate) fn start_own(game: String, url: String) {
        app::web::spawn(async move {
            match warp::web::fetch_project(&url).await {
                Ok((id, title)) => {
                    with(|h| {
                        let entry = own_entry(&id, &title, &url);
                        if let Some(list) = h.party["library"].as_array_mut() {
                            list.retain(|g| g["id"] != id.as_str());
                            list.insert(0, entry);
                        }
                    });
                    start(if id == game { id } else { game });
                }
                Err(e) => app::web::log(&format!("{game}: {e}")),
            }
        });
    }

    /// The player's own game changed (the page's gamedev panel, after the
    /// Assistant saved it): fetch it again by its link and restart it,
    /// here and on the couches that follow.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn reload_own_game() {
        let found = with(|h| {
            let g = h.party["library"].as_array()?.iter().find(|g| g["own_files"].is_string())?;
            let id = g["id"].as_str()?.to_string();
            // Paused behind the room: drop it, or Play would resume the old one.
            if h.paused.as_ref().is_some_and(|(p, _)| *p == id) { h.paused = None; warp::web::hush(None); }
            Some((id, g["own_files"].as_str()?.to_string()))
        });
        match found {
            Some((id, url)) => { app::web::log(&format!("{id}: reloading your game")); start_own(id, url); }
            None => app::web::log("reload: no own game on this page"),
        }
    }

    /// Start game `name` (folder or store id) from the page (its buttons), as the shelf's Play does.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn switch_game(name: String) { start(name); }

    /// Author code runs in a disposable Web Worker with its own VM and memory.
    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen]
    pub fn evaluate_story(source: &str) -> Result<String, wasm_bindgen::JsValue> {
        if web_sys::window().is_some() { return Err("Story scripts run in the editor worker".into()); }
        warp::story::evaluate(source).map(|value| value.to_string()).map_err(Into::into)
    }

    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen]
    pub fn start_story(game: &str, data: &str) -> Result<(), wasm_bindgen::JsValue> {
        if !with(|h| h.on_screen.as_deref() == Some(game) && h.loading.is_none()) {
            return Err("Open the game before starting its story".into());
        }
        warp::web::queue_story(data).map_err(Into::into)
    }

    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen]
    pub fn story_reply() -> Option<String> { warp::web::story_reply() }

    thread_local! {
        static PUBLIC_OK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// The page's newest notice, until the room's next tick takes it:
        /// Some(None) takes the notice away.
        static NOTICE: std::cell::RefCell<Option<Option<game_room::card::Card>>> = const { std::cell::RefCell::new(None) };
    }

    /// A notice from the page (strangers.js), as JSON {kicker, title, line,
    /// busy, buttons: [{id, label, main}]}, or "" for none. The room draws
    /// it under its controller card; a clicked button calls the page's
    /// `window.splitscreenNotice(id)`.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn room_notice(json: String) {
        let v: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
        let card = v.is_object().then(|| {
            let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            let buttons = v["buttons"].as_array().into_iter().flatten().map(|b| game_room::card::CardButton {
                id: b["id"].as_str().unwrap_or_default().into(), label: b["label"].as_str().unwrap_or_default().into(), main: b["main"] == true,
            }).collect();
            game_room::card::Card { kicker: s("kicker"), title: s("title"), line: s("line"), hideable: false, hops: false, rim: game_room::card::Rim::Plain, glyph: None, buttons, busy: v["busy"] == true }
        });
        NOTICE.with(|n| *n.borrow_mut() = Some(card));
    }

    /// The page's yes to strangers (strangers.js): the room's switch goes to Public.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn confirm_public() { PUBLIC_OK.with(|p| p.set(true)); }

    /// Claim waiting profile `pending` (its id) for seat `seat`, as a player
    /// at a door does (for tests, and pages with their own controls).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn pick_up(pending: String, seat: usize) { super::cloud::pickup(pending, seat); }

    /// Back to the room, as Back on a pad does.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn back_to_room() { leave(app::web::Exit::Back); }

    /// TV Resume from the page, as the room's Resume does (for tests).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn resume_game() { resume(); }

    /// Where the room's people stand, as JSON: this couch's own (`own`) and
    /// the other couches' (`others`), [x, y, vx, vy, facing] by id. For
    /// engine/tools/follow-smoke.cjs: two couches see each other walk.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn online_poses() -> String {
        with(|h| serde_json::json!({"own": h.poses, "others": h.remote_poses}).to_string())
    }
}

/// The page's start (wasm-bindgen runs it when the module loads): the
/// room, on the page's thread. A worker loading the same module (a game
/// warming in the background, worker_game.rs) has no window and starts nothing.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
fn start() { if web_sys::window().is_some() { page::main(); } }

/// The room's people and the other couches': this page's own players'
/// places go out (online.rs sends them with their look), and the other
/// couches' people walk to where their couch says they are. Joep, 8
/// December: two couches saw each other's players but never saw them move.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn sync_poses(world: &mut game_room_sim::world::World) {
    page::with(|h| {
        let own: Vec<String> = h.party["players"].as_array().map(|l| l.iter().filter_map(|p| p["id"].as_str().map(String::from)).collect()).unwrap_or_default();
        h.poses = world.players.iter().filter(|p| own.contains(&p.id)).map(|p| (p.id.clone(), [p.x, p.y, p.vx, p.vy, p.facing])).collect();
        let now = world.time;
        for (id, target) in h.remote_poses.iter_mut() {
            let Some(p) = world.player_mut(id) else { continue };
            // On by its speed until the next message, then eased there.
            target[0] += target[2] * game_room_sim::world::DT;
            target[1] += target[3] * game_room_sim::world::DT;
            let far = (target[0] - p.x).abs() + (target[1] - p.y).abs() > 3.0;
            let k = if far { 1.0 } else { 0.35 };
            p.x += (target[0] - p.x) * k;
            p.y += (target[1] - p.y) * k;
            p.vx = target[2];
            p.vy = target[3];
            p.facing = target[4];
            p.last_input = now;
        }
    });
}
