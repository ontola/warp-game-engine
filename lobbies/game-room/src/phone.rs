//! Players who joined on a phone, without a controller. They are in the room
//! like everyone else: they walk to the couch by themselves and sit there on
//! their phone. The room's own phone page (`phone/`, a small stick and
//! buttons) gets them up and walks them; left alone, they sit down again.
//!
//! The page goes to the host as the lobby's phone screen
//! (`declare_companion`), the way games offer theirs.

use crate::lobby::short;
use game_room_sim::layout;
use game_room_sim::world::*;
use serde_json::{json, Value};

use crate::live::{Lobby, MAX_ACTORS};

/// A phone left alone this long: its player walks back to the couch.
const IDLE_SECONDS: f64 = 20.0;
/// How often a phone hears what its buttons do, at most.
const TELL_SECONDS: f64 = 0.1;
/// The buttons the page has; anything else a phone sends is dropped.
const BUTTONS: u32 = BTN_A | BTN_B | BTN_X | BTN_Y | BTN_LB | BTN_RB | BTN_START | BTN_RT;

/// One player on a phone.
#[derive(Default)]
pub(crate) struct Phone {
    buttons: u32,
    stick: [f32; 2],
    /// World time until which the player walks themselves.
    awake_until: f64,
    /// Sits on the couch with their phone; not a break, they still play.
    pub(crate) lounging: bool,
    /// Pages open now.
    open: u32,
    told: Value,
    told_at: f64,
}

/// The page's files, in a folder of this process the host can serve from.
fn page_folder() -> std::io::Result<std::path::PathBuf> {
    let dir = std::env::temp_dir().join(format!("splitscreen-club-room-phone-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    for (name, text) in [("index.html", include_str!("../phone/index.html")), ("pad.css", include_str!("../phone/pad.css")), ("pad.js", include_str!("../phone/pad.js"))] {
        std::fs::write(dir.join(name), text)?;
    }
    Ok(dir)
}

impl Lobby {
    /// Offer the room's phone page. The host says with GAMENIGHT_LOBBY_PHONE=1
    /// that it takes one from a lobby; an older one would answer an error.
    pub(crate) fn offer_phone_page(&self) {
        if std::env::var("GAMENIGHT_LOBBY_PHONE").as_deref() != Ok("1") { return; }
        let Some(client) = &self.client else { return };
        match page_folder() {
            Ok(root) => { let _ = client.command(json!({"type": "declare_companion", "root": root, "entry": "index.html"})); }
            Err(e) => eprintln!("room phone page: {e}"),
        }
    }

    /// Who plays on a phone alone. They join the room while it has places;
    /// returns those it has not (they stay on the bench list).
    pub(crate) fn seat_phones(&mut self, phone_only: Vec<String>, others: usize) -> Vec<String> {
        let room = MAX_ACTORS.saturating_sub(others);
        let mut inside = phone_only;
        let bench = inside.split_off(room.min(inside.len()));
        self.on_phone.retain(|id, _| inside.contains(id));
        for id in inside { self.on_phone.entry(id).or_default(); }
        bench
    }

    pub(crate) fn lounging(&self, id: &str) -> bool { self.on_phone.get(id).is_some_and(|p| p.lounging) }

    /// What a player's phone page sent: its buttons and stick.
    pub(crate) fn phone_message(&mut self, id: &str, data: &Value) {
        let now = self.world.time;
        let Some(phone) = self.on_phone.get_mut(id) else { return };
        let axis = |key: &str| data[key].as_f64().filter(|v| v.is_finite()).unwrap_or(0.0).clamp(-1.0, 1.0) as f32;
        phone.buttons = data["b"].as_u64().unwrap_or(0) as u32 & BUTTONS;
        phone.stick = [axis("x"), axis("y")];
        if phone.active() { phone.awake_until = now + IDLE_SECONDS; }
    }

    pub(crate) fn phone_presence(&mut self, id: &str, connected: bool) {
        let Some(phone) = self.on_phone.get_mut(id) else { return };
        phone.open = if connected { phone.open + 1 } else { phone.open.saturating_sub(1) };
        phone.told = Value::Null;
        if phone.open == 0 { phone.buttons = 0; phone.stick = [0.0; 2]; }
    }

    /// Once a tick: the phones' input, or the walk to the couch.
    pub(crate) fn phone_inputs(&mut self) {
        let on_break = self.host.on_break();
        for id in self.on_phone.keys().cloned().collect::<Vec<_>>() {
            let now = self.world.time;
            let Some(p) = self.world.player(&id) else { continue };
            let (sitting, held_up) = (p.sitting.is_some(), p.carried_by.is_some() || p.stun > 0.0);
            let phone = self.on_phone.get_mut(&id).unwrap();
            let (buttons, stick, active) = (phone.buttons, phone.stick, phone.active());
            if active { phone.awake_until = now + IDLE_SECONDS; }
            let awake = active || now < phone.awake_until;
            // A break is the host's: Y ends it, as on a controller.
            if on_break.contains(&id) { phone.lounging = false; self.input(&id, buttons, stick); continue; }
            if !self.accepts_input() { self.input(&id, buttons, stick); continue; }
            // Hands off since the room got the screen: the next push counts.
            if !active { self.input_blocked.remove(&id); }
            let menu = self.menus.contains_key(&id) || self.catalog_open() || self.visit.owner.as_deref() == Some(&id);
            if sitting {
                let fresh = buttons & !self.held.get(&id).copied().unwrap_or(0) != 0;
                if awake && (menu || buttons & BTN_START != 0) { self.input(&id, buttons, stick); }
                else if fresh || stick[0].hypot(stick[1]) > 0.3 { self.get_up(&id, buttons); }
                else { self.held.insert(id, buttons); }
                continue;
            }
            if awake {
                let before = self.held.get(&id).copied().unwrap_or(0);
                let couch = !menu && self.station_for(&id).is_some_and(|s| s.kind == "couch");
                if couch && buttons & !before & BTN_Y != 0 {
                    self.held.insert(id.clone(), buttons);
                    self.lounge(&id);
                } else { self.input(&id, buttons, stick); }
                continue;
            }
            if menu { self.menus.remove(&id); }
            if !held_up { self.stroll(&id); }
        }
        self.tell_phones();
    }

    fn lounge(&mut self, id: &str) {
        self.on_phone.get_mut(id).unwrap().lounging = true;
        self.world.set_input(id, 0, [0.0; 2]);
        self.world.sit(id, true);
    }

    fn get_up(&mut self, id: &str, buttons: u32) {
        self.on_phone.get_mut(id).unwrap().lounging = false;
        self.world.sit(id, false);
        // The press that got them up is no jump or punch as well.
        self.held.insert(id.into(), buttons);
        if let Some(p) = self.world.player_mut(id) { p.held = buttons; }
    }

    /// One tick of walking to the couch, down from a ledge if need be.
    fn stroll(&mut self, id: &str) {
        let p = self.world.player(id).unwrap();
        let (x, y, grounded) = (p.x, p.y, p.grounded);
        let near_couch = (layout::COUCH.0..=layout::COUCH.1).contains(&x);
        if grounded && near_couch && y < 1.7 { self.lounge(id); return; }
        if grounded && y > 1.0 {
            // Down and A drops through a ledge; A only counts when pressed anew.
            let press = if self.world.ticks % 8 == 0 { BTN_A } else { 0 };
            self.world.set_input(id, BTN_DOWN | press, [0.0; 2]);
            return;
        }
        let to = (layout::COUCH.0 + layout::COUCH.1) / 2.0;
        self.world.set_input(id, 0, [(to - x).signum() as f32 * 0.55, 0.0]);
        self.world.player_mut(id).unwrap().sleeping = false;
    }

    /// Tell each open page what its buttons do where the player is now.
    fn tell_phones(&mut self) {
        let now = self.world.time;
        for id in self.on_phone.keys().cloned().collect::<Vec<_>>() {
            let phone = &self.on_phone[&id];
            if phone.open == 0 || now - phone.told_at < TELL_SECONDS && !phone.told.is_null() { continue; }
            let view = self.phone_view(&id);
            let phone = self.on_phone.get_mut(&id).unwrap();
            if phone.told == view { continue; }
            phone.told = view.clone();
            phone.told_at = now;
            if let Some(client) = &self.client { let _ = client.command(json!({"type": "companion_message", "player_id": id, "data": view})); }
        }
    }

    /// The page's labels: `y` and `x` for the station, `turn` for its left
    /// and right, `use` for the item in hand.
    pub fn phone_view(&self, id: &str) -> Value {
        let color = self.profile(id).map(|p| p.color.clone()).unwrap_or_default();
        let mut view = json!({"type": "room", "color": color, "line": ""});
        if self.host.on_break().iter().any(|p| p == id) {
            view["line"] = json!("You are on a break. The others play on.");
            view["y"] = json!("Back in the game");
            return view;
        }
        if self.menus.contains_key(id) {
            view["menu"] = json!(true);
            view["line"] = json!("Choose on the TV with the stick");
            (view["a"], view["b"]) = (json!("OK"), json!("Back"));
            return view;
        }
        if self.catalog_open() {
            view["line"] = json!("Browse on the TV with the stick");
            (view["a"], view["b"], view["x"]) = (json!("Play"), json!("Back"), json!("Queue"));
            return view;
        }
        if self.lounging(id) {
            view["line"] = json!("On the couch with your phone. Move to get up.");
            view["a"] = json!("Get up");
            return view;
        }
        let Some(p) = self.world.player(id) else { return view };
        let i = self.world.players.iter().position(|q| q.id == id).unwrap();
        if let Some(item) = p.item.and_then(|item| self.world.items.iter().find(|i| i.id == item)) {
            view["use"] = json!(format!("Use {}", item.kind.name()));
            view["b"] = json!("Throw");
        } else {
            view["use"] = json!("Punch");
            if self.world.pickup_target(i).is_none() { view["b"] = json!("Grab"); }
        }
        if let Some(s) = self.station_for(id) {
            if s.kind == "couch" { view["y"] = json!("Sit down"); }
            else if s.enabled { view["y"] = json!(short(&s.label, 40)); }
            else { view["line"] = json!(s.label); }
            match s.kind.as_str() {
                "shelf" => { view["x"] = json!("Queue"); view["turn"] = json!(true); }
                "tv" if s.quit => view["x"] = json!("Quit"),
                "music" => view["turn"] = json!(true),
                _ => {}
            }
        }
        view
    }
}

impl Phone {
    fn active(&self) -> bool { self.buttons != 0 || self.stick[0].hypot(self.stick[1]) > 0.3 }
}
