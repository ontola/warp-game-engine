//! The room's controller card, top centre (DESIGN.md "Hint (notice)"): the
//! empty room's "Grab a controller" / "Press A to join", a key pressed with
//! nobody on the keyboard ("Press Enter to join"), and the nudge while
//! someone plays on the keyboard. Drawn by the lobby, so it is the same on
//! every host (it was index.html `#club-notice`, `#key-hint`, `#kb-nudge`
//! in the browser and app::android's notice on Android).

use crate::godot::Color;
use crate::live::Lobby;
use crate::paint::Canvas;
use crate::room::{AMBER, TEXT};
use render::hud::TextAlign;

/// The muted line wraps at this width (points at 720 lines, as index.html's card).
pub const MAX_LINE: f32 = 520.0;

/// `text` in lines no wider than `max` at `size` (Outfit 600).
fn wrap(text: &str, size: f32, max: f32) -> Vec<String> {
    let face = crate::fonts::faces().regular;
    let mut lines: Vec<String> = vec![];
    for para in text.split('\n').filter(|p| !p.is_empty()) {
        let mut line = String::new();
        for word in para.split(' ').filter(|w| !w.is_empty()) {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && render::hud::measure(&next, face, size)[0] > max { lines.push(std::mem::replace(&mut line, word.to_string())); } else { line = next; }
        }
        if !line.is_empty() { lines.push(line); }
    }
    lines
}

/// Seconds the key hint stays.
const KEY_HINT: f32 = 4.0;

/// What the card says.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// Amber, upper case: "BEST WITH A CONTROLLER", "KEYBOARD · JOEP".
    pub kicker: String,
    /// Bold; " A " in it is A's green disc.
    pub title: String,
    /// Muted, under the title ("" none).
    pub line: String,
    /// The mouse can hide it (the keyboard nudge).
    pub hideable: bool,
    /// The whole card hops when its nod plays, as a pad on the table does
    /// (the catalog's "Controller found": that controller was moved).
    pub hops: bool,
    /// Its rim: plain, amber once a controller is there, green once
    /// players are ready (the loading screen, index.html `.found`/`.ready`).
    pub rim: Rim,
    /// A button's glyph instead of the controller icon, and its key on the
    /// keyboard when everyone plays there (DESIGN.md "Hint": glyph first,
    /// then the verb).
    pub glyph: Option<(String, Option<String>)>,
    /// Buttons side by side along the bottom (the page's notices: "Play
    /// with strangers" with Sign in / Not now), for the mouse and a tap.
    pub buttons: Vec<CardButton>,
    /// A spinner instead of the controller icon (still looking).
    pub busy: bool,
}

/// A card's button: `id` goes back to whoever showed the card, `main` is
/// violet (DESIGN.md "Button"), the rest the panel's grey.
#[derive(Clone, Debug, PartialEq)]
pub struct CardButton { pub id: String, pub label: String, pub main: bool }

/// The way back to the lobby, the same words on every host: this card in
/// the room while a game loads, and the browser page's `#back-hint` and
/// curtain (tests/loading.rs).
pub const BACK_HINT: &str = "Back to the lobby";

/// The card's rim (index.html `.pad-card`, `.found`, `.ready`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Rim { #[default] Plain, Found, Ready }

/// The empty room's card: how to join (`pads`: a controller is there,
/// `keyboard`: this host takes a keyboard player).
fn join_card(pads: bool, keyboard: bool) -> Card {
    let phone = "scan the QR code with your phone";
    let line = match (pads, keyboard) {
        (true, false) => format!("Or {phone}."),
        (true, true) => format!("Or press Enter to play on the keyboard, or {phone}."),
        (false, false) => format!("Connect one to join. Or {phone}."),
        (false, true) => format!("Connect one to join. Or press Enter to play on the keyboard, or {phone}."),
    };
    Card { kicker: "Best with a controller".into(), title: if pads { "Press A to join".into() } else { "Grab a controller".into() }, line, hideable: false, hops: false, rim: Rim::Plain, glyph: None, buttons: vec![], busy: false }
}

/// The loading screen's card (crate::loading, and index.html `#pad-hint`,
/// which tests/loading.rs holds to these words): the empty room's card,
/// amber once `pads` are connected, and once `ready` players pressed A (or
/// Enter), how many are in: they join as the room opens.
pub fn loading(pads: usize, ready: usize, keyboard: bool) -> Card {
    if ready > 0 {
        let title = if ready == 1 { "1 player ready".to_string() } else { format!("{ready} players ready") };
        return Card { kicker: "Best with a controller".into(), title, line: "You join when the room opens.".into(), hideable: false, hops: false, rim: Rim::Ready, glyph: None, buttons: vec![], busy: false };
    }
    Card { rim: if pads > 0 { Rim::Found } else { Rim::Plain }, ..join_card(pads > 0, keyboard) }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Hint { #[default] Key, Tap }

/// The card's state the host feeds (lobby fields).
#[derive(Clone, Debug, Default)]
pub struct CardState {
    /// Until when the card shows in a room with players (a key pressed with
    /// nobody on the keyboard, a tap on a phone's screen), and why.
    hint_until: f32,
    hint: Hint,
    /// When the card nodded (a key or tap while it already shows).
    nod_at: f32,
    /// Who plays on the keyboard (the browser host says), and whether two
    /// share it (then the "Two on one keyboard?" line goes).
    keyboard: Option<(String, bool)>,
    /// The nudge hidden for these keyboard players (a click on Hide).
    hidden_for: Option<String>,
}

impl Lobby {
    /// A key was pressed and nobody plays on the keyboard: the card says
    /// how to join (it nods when it already shows).
    pub fn key_hint(&mut self) { self.hint(Hint::Key); }

    /// The screen was tapped (a phone or tablet host: the screen is the TV
    /// and a finger plays nobody): the card says how to join.
    pub fn screen_tapped(&mut self) { self.hint(Hint::Tap); }

    fn hint(&mut self, hint: Hint) {
        if self.room_card().is_some() { self.card.nod_at = self.time; return; }
        self.card.hint = hint;
        self.card.hint_until = self.time + KEY_HINT;
    }

    /// 0..1 through the card's nod (index.html's `nod`, 0.9 s), None: still.
    pub fn card_nod(&self) -> Option<f32> {
        let t = (self.time - self.card.nod_at) / 0.9;
        (self.card.nod_at > 0.0 && (0.0..1.0).contains(&t)).then_some(t)
    }

    /// `who` plays on the keyboard (`split`: two share it); None: nobody.
    /// The card nudges them to a controller (a host whose pads take a
    /// keyboard player over says so: the browser and Android hosts).
    pub fn set_keyboard_players(&mut self, who: Option<String>, split: bool) {
        if who.is_none() || self.card.hidden_for != who { self.card.hidden_for = None; }
        self.card.keyboard = who.map(|w| (w, split));
    }

    /// Hide the keyboard nudge until the keyboard players change.
    pub fn hide_card(&mut self) {
        if let Some((who, _)) = &self.card.keyboard { self.card.hidden_for = Some(who.clone()); }
    }

    /// A controller that hasn't joined did something (not A): in the
    /// catalog view, where the table can't be seen, the card says it was
    /// found and hops with each move (Joep, 2026-12-05).
    pub(crate) fn unjoined_heard(&mut self) {
        if self.catalog_open() && self.room_card().is_some() { self.card.nod_at = self.time; }
    }

    /// The catalog view's card: a controller or the keyboard that hasn't
    /// joined was just used (the table's pads would jiggle, but the table
    /// can't be seen), so say how to join.
    fn catalog_card(&self) -> Option<Card> {
        let line = "Then pick a game together.".to_string();
        if self.mood.pad_activity > 0.0 {
            return Some(Card { kicker: "Controller found".into(), title: "Press A to join".into(), line, hideable: false, hops: true, rim: Rim::Plain, glyph: None, buttons: vec![], busy: false });
        }
        // The keyboard, while nobody plays on it (someone typing on it in
        // the catalog is already in).
        let second = matches!(&self.join_with, crate::live::JoinWith::Key(k) if *k == "JOIN2");
        if self.key_activity > 0.0 && !second && self.card.keyboard.is_none() {
            return Some(Card { kicker: "Keyboard found".into(), title: "Press Enter to join".into(), line, hideable: false, hops: true, rim: Rim::Plain, glyph: None, buttons: vec![], busy: false });
        }
        None
    }

    /// While a game loads for the table: how to come back from it, with
    /// the glyph of what they hold (Back, or Tab / Backspace when everyone
    /// plays on those keys). The browser's curtain and its first-game hint
    /// say the same (host lib.rs back_glyph).
    fn back_card(&self) -> Option<Card> {
        let game = self.host.current_game()?;
        let id = game["id"].as_str()?;
        self.host.loading_session(id)?;
        let title = game["title"].as_str().unwrap_or("the game");
        let key = self.room_button("BACK");
        let cap = (key != "BACK").then_some(key);
        // Pads and the keyboard at one table: the key for the keyboard too.
        let some_keys = self.world.players.iter().any(|p| self.keyboard_half(&p.id).is_some());
        let line = if cap.is_none() && some_keys { "Tab on the keyboard".to_string() } else { String::new() };
        Some(Card { kicker: format!("Loading {title}"), title: BACK_HINT.into(), line, hideable: false, hops: false, rim: Rim::Plain, glyph: Some(("BACK".into(), cap)), buttons: vec![], busy: false })
    }

    /// What the card shows now, if anything.
    pub fn room_card(&self) -> Option<Card> {
        if !self.accepts_input() || self.visit_typing() { return None; }
        if self.catalog_open() { return self.catalog_card(); }
        let caps = self.caps();
        // A host in the program says whether a controller is there
        // (join_with); the daemon's controllers are on the table.
        let pads = if self.embedded.is_some() { self.join_with == crate::live::JoinWith::Pad } else { self.table.count() > 0 };
        if self.world.players.is_empty() || self.time < self.card.hint_until {
            let card = join_card(pads, !caps.no_keyboard);
            if !self.world.players.is_empty() && self.card.hint == Hint::Tap {
                return Some(Card { line: "The screen is the TV: connect a controller, or scan the QR code with your phone.".into(), ..card });
            }
            return Some(card);
        }
        if let Some(card) = self.back_card() { return Some(card); }
        if let Some((who, split)) = &self.card.keyboard && self.card.hidden_for.as_ref() != Some(who) {
            let mut line = "Best with a controller: connect one and your player moves to it.".to_string();
            if !split { line += "\nTwo on one keyboard? Player 2 presses , (their A)"; }
            let kicker = if *split { format!("Keyboard · {who}") } else { format!("Keyboard & mouse · {who}") };
            return Some(Card { kicker, title: if pads { "Press A to take over".into() } else { "Grab a controller".into() }, line, hideable: true, hops: false, rim: Rim::Plain, glyph: None, buttons: vec![], busy: false });
        }
        None
    }
}

/// Where the card is on a `size` screen at `scale` (1 at 1080 lines), and
/// its Hide button (a hideable card): top centre, the hint zone.
pub fn layout(card: &Card, size: [u32; 2], scale: f32) -> ([f32; 4], Option<[f32; 4]>) {
    let [w, h] = measure(card, scale, MAX_LINE, size[0] as f32 - 48.0 * scale);
    let r = [(size[0] as f32 - w) / 2.0, 28.0 * scale, w, h];
    (r, hide_button(card, r, scale))
}

/// Where the page's notice goes: top centre, under the controller card
/// when one shows (they never overlap), else where that card would be.
pub fn notice_rect(lobby: &Lobby, notice: &Card, size: [u32; 2], scale: f32) -> [f32; 4] {
    let s = scale * 1.5;
    let [w, h] = measure(notice, scale, MAX_LINE, size[0] as f32 - 48.0 * scale);
    let top = lobby.room_card().map_or(28.0 * scale, |card| { let r = layout(&card, size, scale).0; r[1] + r[3] + 8.0 * s });
    [(size[0] as f32 - w) / 2.0, top, w, h]
}

/// The card's Hide button in `r` (a hideable card).
fn hide_button(card: &Card, r: [f32; 4], scale: f32) -> Option<[f32; 4]> {
    let s = scale * 1.5;
    let (lf, pr) = (16.0 * s, 24.0 * s);
    let hide_w = render::hud::measure("Hide", crate::fonts::faces().bold, lf)[0] + 36.0 * s;
    card.hideable.then(|| [r[0] + r[2] - pr - hide_w + 12.0 * s, r[1] + (r[3] - lf * 2.0) / 2.0, hide_w - 12.0 * s, lf * 2.0])
}

/// The card's width and height at `scale`, its muted line wrapped at
/// `max_line` points (at 720 lines), no wider than `max_w` pixels.
pub fn measure(card: &Card, scale: f32, max_line: f32, max_w: f32) -> [f32; 2] {
    let s = scale * 1.5;
    let (kf, tf, lf) = (13.0 * s, 22.0 * s, 16.0 * s);
    let (bold, body) = (crate::fonts::faces().bold, crate::fonts::faces().regular);
    let disc = tf * 1.05;
    let title_w = match card.title.split_once(" A ") {
        Some((a, b)) => render::hud::measure(&format!("{a} "), bold, tf)[0] + disc + render::hud::measure(&format!(" {b}"), bold, tf)[0],
        None => render::hud::measure(&card.title, bold, tf)[0],
    };
    let kicker = card.kicker.to_uppercase();
    let kw = render::hud::measure(&kicker, bold, kf)[0] + kicker.len() as f32 * 0.04 * kf;
    let lines = wrap(&card.line, lf, max_line * s);
    let lw = lines.iter().map(|l| render::hud::measure(l, body, lf)[0]).fold(0.0, f32::max);
    let icon = icon_width(card, s);
    let (gap, pl, pr, pv) = (18.0 * s, 18.0 * s, 24.0 * s, 16.0 * s);
    let hide_w = if card.hideable { render::hud::measure("Hide", bold, lf)[0] + 36.0 * s } else { 0.0 };
    let bw = buttons_width(card, s);
    let w = (pl + icon + gap + kw.max(title_w).max(lw).max(bw) + 4.0 + pr + hide_w).min(max_w);
    let text_h = kf * 1.25 + tf * 1.3 + lines.len() as f32 * lf * 1.35;
    [w, text_h.max(56.0 * s * 0.7) + button_row(card, s) + 2.0 * pv]
}

/// The height the buttons' row adds under the text (0 without buttons).
fn button_row(card: &Card, s: f32) -> f32 { if card.buttons.is_empty() { 0.0 } else { 14.0 * s + button_h(s) } }
fn button_h(s: f32) -> f32 { 16.0 * s * 2.3 }
fn button_w(label: &str, s: f32) -> f32 { render::hud::measure(label, crate::fonts::faces().bold, 16.0 * s)[0] + 32.0 * s }
fn buttons_width(card: &Card, s: f32) -> f32 {
    card.buttons.iter().map(|b| button_w(&b.label, s)).sum::<f32>() + 10.0 * s * card.buttons.len().saturating_sub(1) as f32
}

/// Where `card`'s buttons are when it is drawn over `r` at `scale`: along
/// its bottom, side by side, from where the text starts.
pub fn button_rects(card: &Card, r: [f32; 4], scale: f32) -> Vec<(String, [f32; 4])> {
    let s = scale * 1.5;
    let (pl, gap, pv) = (18.0 * s, 18.0 * s, 16.0 * s);
    let mut x = r[0] + pl + icon_width(card, s) + gap;
    let (h, y) = (button_h(s), r[1] + r[3] - pv - button_h(s));
    card.buttons.iter().map(|b| {
        let w = button_w(&b.label, s);
        let rect = [x, y, w, h];
        x += w + 10.0 * s;
        (b.id.clone(), rect)
    }).collect()
}

/// The buttons of `card` over `r`, `hover` the one under the mouse.
pub fn paint_buttons(c: &mut Canvas, card: &Card, r: [f32; 4], scale: f32, hover: Option<&str>) {
    let s = scale * 1.5;
    let lf = 16.0 * s;
    for ((id, b), button) in button_rects(card, r, scale).into_iter().zip(&card.buttons) {
        let fill = if button.main { crate::room::VIOLET_DEEP } else { crate::room::PANEL_SOLID };
        let on = hover == Some(id.as_str());
        if on { crate::paint::hover_pill(c, b, 2.0 * s); } else { c.style_box(b, [b[3] / 2.0; 4], fill, Some(((1.0 * scale).max(1.0), crate::room::LINE))); }
        c.text(crate::fonts::faces().bold, [b[0], b[1] + b[3] / 2.0 + lf * 0.36], &button.label, TextAlign::Center, b[2], lf, TEXT);
    }
}

/// The glyph's radius on a card: as tall as the title's line (1.4 x).
fn glyph_radius(s: f32) -> f32 { 22.0 * s * 0.7 }

/// The controller icon's width, or the glyph's.
fn icon_width(card: &Card, s: f32) -> f32 {
    match &card.glyph {
        Some((key, cap)) => crate::paint::glyph_width(key, cap.as_deref(), glyph_radius(s)),
        None => 56.0 * s,
    }
}

/// Draw `card` in the hint zone (DESIGN.md: the panel with a thin rim, the
/// controller icon, amber kicker, bold title, muted line). `hover`: the
/// mouse is on Hide.
pub fn draw(c: &mut Canvas, card: &Card, size: [u32; 2], scale: f32, hover: bool, nod: Option<f32>) {
    let (r, hide) = layout(card, size, scale);
    paint(c, card, r, hide, scale, MAX_LINE, hover, nod);
}

/// Draw `card` over `r` (from [`measure`] with the same `scale` and
/// `max_line`): the room's hint zone ([`draw`]) or the loading screen's column.
#[allow(clippy::too_many_arguments)]
pub fn paint(c: &mut Canvas, card: &Card, mut r: [f32; 4], mut hide: Option<[f32; 4]>, scale: f32, max_line: f32, hover: bool, nod: Option<f32>) {
    let s = scale * 1.5;
    // A card that hops: up and back once, as a pad on the table hops when
    // its controller is moved.
    if card.hops && let Some(t) = nod {
        // One small, calm bob (Joep: the first one moved too much and shook).
        let dx = 0.0;
        let dy = -(t * std::f32::consts::PI).sin().powi(2) * 3.0 * s;
        r = [r[0] + dx, r[1] + dy, r[2], r[3]];
        hide = hide.map(|h| [h[0] + dx, h[1] + dy, h[2], h[3]]);
    }
    let (kf, tf, lf) = (13.0 * s, 22.0 * s, 16.0 * s);
    let (bold, body) = (crate::fonts::faces().bold, crate::fonts::faces().regular);
    let (icon, gap, pl, pr) = (icon_width(card, s), 18.0 * s, 18.0 * s, 24.0 * s);
    let edge = match card.rim {
        Rim::Plain => crate::room::LINE,
        Rim::Found => AMBER.with_alpha(0.6),
        Rim::Ready => crate::room::GREEN.with_alpha(0.7),
    };
    crate::paint::panel_with(c, r, scale, crate::room::PANEL, edge);
    // The text and icon sit over the buttons' row.
    let body_h = r[3] - button_row(card, s);
    match &card.glyph {
        Some((key, cap)) => crate::paint::glyph(c, [r[0] + pl + icon / 2.0, r[1] + body_h / 2.0], glyph_radius(s), key, cap.as_deref(), true, 0.0, 0.0),
        None if card.busy => spinner(c, [r[0] + pl + icon / 2.0, r[1] + body_h / 2.0], icon * 0.32, s),
        None => pad_icon(c, [r[0] + pl, r[1] + (body_h - icon) / 2.0], icon),
    }
    let tx = r[0] + pl + icon + gap;
    let tw = r[0] + r[2] - pr - tx - hide.map_or(0.0, |h| h[2] + 12.0 * s);
    let lines = wrap(&card.line, lf, max_line * s);
    let text_h = kf * 1.25 + tf * 1.3 + lines.len() as f32 * lf * 1.35;
    let mut y = r[1] + (body_h - text_h) / 2.0;
    c.text(bold, [tx, y + kf], &card.kicker.to_uppercase(), TextAlign::Left, tw, kf, AMBER);
    y += kf * 1.25;
    // The nod: the title shakes and lights lilac for a moment.
    let (tx, title_color) = match nod {
        Some(t) => (tx + (t * std::f32::consts::TAU).sin() * 4.0 * s, TEXT.lerp(crate::room::NIGHT_LILAC, (t * std::f32::consts::PI).sin())),
        None => (tx, TEXT),
    };
    match card.title.split_once(" A ") {
        Some((a, b)) => {
            let a = format!("{a} ");
            let aw = render::hud::measure(&a, bold, tf)[0];
            let disc = tf * 1.05;
            c.text(bold, [tx, y + tf], &a, TextAlign::Left, aw + 4.0, tf, title_color);
            let center = [tx + aw + disc / 2.0, y + tf * 0.62];
            crate::paint::glyph(c, center, disc / 2.0, "A", None, true, 0.0, 0.0);
            c.text(bold, [tx + aw + disc, y + tf], &format!(" {b}"), TextAlign::Left, tw, tf, title_color);
        }
        None => c.text(bold, [tx, y + tf], &card.title, TextAlign::Left, tw, tf, title_color),
    }
    y += tf * 1.3;
    for line in &lines {
        c.text(body, [tx, y + lf], line, TextAlign::Left, tw, lf, crate::room::DIM);
        y += lf * 1.35;
    }
    if let Some(h) = hide {
        // A button the mouse clicks: lit when hovered, as every button in the room.
        if hover { crate::paint::hover_pill(c, h, 2.0 * s); }
        c.text(bold, [h[0], h[1] + h[3] / 2.0 + lf * 0.36], "Hide", TextAlign::Center, h[2], lf, if hover { TEXT } else { crate::room::DIM });
    }
}

/// A turning ring: amber arc on a faint ring, `radius` at `at`.
fn spinner(c: &mut Canvas, at: [f32; 2], radius: f32, s: f32) {
    let t = crate::lobby::monotonic() as f32;
    let dot = 2.2 * s;
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        c.circle([at[0] + a.cos() * radius, at[1] + a.sin() * radius], dot, TEXT.with_alpha(0.15));
    }
    for i in 0..4 {
        let a = t * 7.0 + i as f32 * 0.35;
        c.circle([at[0] + a.cos() * radius, at[1] + a.sin() * radius], dot, AMBER.with_alpha(1.0 - i as f32 * 0.2));
    }
}

/// The controller icon (index.html's), `size` square at `at`, in amber.
fn pad_icon(c: &mut Canvas, at: [f32; 2], size: f32) {
    let u = size / 48.0;
    let p = |x: f32, y: f32| [at[0] + x * u, at[1] + y * u];
    let dark = Color::hex("0d1020");
    c.style_box([at[0] + 4.0 * u, at[1] + 12.0 * u, 40.0 * u, 22.0 * u], [10.0 * u; 4], AMBER, None);
    c.circle(p(12.0, 30.0), 9.0 * u, AMBER);
    c.circle(p(36.0, 30.0), 9.0 * u, AMBER);
    c.style_box([at[0] + 9.0 * u, at[1] + 21.0 * u, 10.0 * u, 3.5 * u], [1.75 * u; 4], dark, None);
    c.style_box([at[0] + 12.25 * u, at[1] + 17.75 * u, 3.5 * u, 10.0 * u], [1.75 * u; 4], dark, None);
    c.circle(p(33.0, 19.5), 2.6 * u, dark);
    c.circle(p(38.0, 24.5), 2.6 * u, dark);
}

/// Whether `p` is in `r` (x, y, w, h).
pub fn inside(r: [f32; 4], p: [f32; 2]) -> bool { p[0] >= r[0] && p[0] <= r[0] + r[2] && p[1] >= r[1] && p[1] <= r[1] + r[3] }
