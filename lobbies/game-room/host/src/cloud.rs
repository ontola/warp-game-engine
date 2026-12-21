//! The page host's line to the Splitscreen Club cloud room, as the native
//! host's cloud bridge (gamenight `crates/gamenight-local-web/src/cloud.rs`)
//! does it: register a room once (`/v1/lobbies/register`, by a device id the
//! page keeps), then poll every few seconds (`/v1/lobbies/poll`) with this
//! table's seats and games. The reply carries the room code (shown with its
//! QR code in the room), the profiles waiting at the doors, the profiles on
//! seats, and a game a phone picked. A door pickup in the room claims a
//! waiting profile for a seat (`/v1/lobbies/pickup`). The page must come
//! from the cloud's own origin (it sends no CORS headers), or name it with
//! `?cloud=`; `?cloud=off` plays without.

use super::page::{game_meta, queue, with, Host};
use serde_json::{json, Value};

/// Polls this often, and at once after a pickup or a change of game. A
/// phone's profile shows at its door only with a poll: 3 s made a pickup
/// feel slow (Joep, 8 December).
const POLL_MS: u32 = 1500;

#[derive(Default)]
pub(crate) struct Cloud {
    origin: String,
    token: Option<String>,
    room_code: String,
    /// Each seat: its index, player id (stable for the page) and revision.
    seats: Vec<Value>,
    /// The last phone selection this host took.
    acknowledged: Option<String>,
    /// Poll now instead of waiting.
    pub(crate) refresh: bool,
    /// The early registration (`register_early`) is under way.
    registering: bool,
    /// Seats a profile holds, with its account and profile revision.
    applied: Vec<Option<(String, u64)>>,
    /// Phones that asked to play on the phone alone, by their waiting id:
    /// the player made for them, and whether it was claimed for them yet.
    phone_seats: std::collections::HashMap<String, (String, bool)>,
    /// When each seat's device last did anything: the cloud takes a profile
    /// off a seat nobody touched for half an hour while its phone was away
    /// too (the poll's `idle`).
    heard: Vec<web_time::Instant>,
    /// The device's main profile went to the only player once ([`main_player`]).
    main_claimed: bool,
    /// Seats kept over a page reload wait this long for a device; then the
    /// ones nobody took leave, and their profiles go back to the doors.
    restored_until: Option<web_time::Instant>,
}

/// Where the page keeps its seats, for a reload ([`restored_seats`]).
const SEATS_KEY: &str = "splitscreen-club-seats";
/// How old kept seats may be: the cloud keeps a room's profiles on its seats
/// over a re-register for 5 minutes (relay.rs SEATS_RESTORE_SECONDS).
const SEATS_KEPT_MS: u64 = 4 * 60 * 1000;
/// How long kept seats wait for someone to take them.
const RESTORED_CLAIM_S: u64 = 120;

fn now_ms() -> u64 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The seats this page had just before a reload (each its index, player id
/// and revision, as the cloud knows them), when they are recent enough for
/// the cloud to still have their profiles.
pub(crate) fn restored_seats() -> Vec<Value> {
    let Some(kept) = app::web::stored(SEATS_KEY).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return vec![] };
    if now_ms().saturating_sub(kept["at"].as_u64().unwrap_or(0)) > SEATS_KEPT_MS { return vec![]; }
    kept["seats"].as_array().cloned().unwrap_or_default().into_iter().take(8).collect()
}

/// Keep this page's seats for a reload (every poll, with the time).
fn keep_seats(h: &Host) {
    app::web::store(SEATS_KEY, &json!({"at": now_ms(), "seats": h.cloud.seats}).to_string());
}

/// Seats kept over a reload that no device took in time leave the table.
fn drop_unclaimed(h: &mut Host) {
    let Some(until) = h.cloud.restored_until else { return };
    if web_time::Instant::now() < until { return; }
    h.cloud.restored_until = None;
    let idle: Vec<String> = (0..h.bound.len()).filter(|&i| h.bound[i].is_none() && h.phone.get(i) != Some(&true))
        .filter_map(|i| h.party["players"][i]["id"].as_str().map(String::from)).collect();
    // From the back, so the seats before each stay where they are.
    for id in idle.into_iter().rev() {
        app::web::log(&format!("cloud room: kept seat of {id} was not taken again; it leaves"));
        super::page::leave_party(h, &id);
    }
}

impl Cloud {
    /// The cloud room's code (empty until registered): also the room other
    /// couches follow this page's games in (online.rs).
    pub(crate) fn room_code(&self) -> &str { &self.room_code }

    /// A seat for a player who joined with a pad.
    pub(crate) fn add_seat(&mut self) {
        self.seats.push(json!({"index": self.seats.len(), "player": random_hex(16), "revision": 1}));
        self.applied.push(None);
        self.heard.push(web_time::Instant::now());
        self.refresh = true;
    }

    /// Seat `index`'s player left the table; the seats after it move up.
    pub(crate) fn remove_seat(&mut self, index: usize) {
        if index >= self.seats.len() { return; }
        self.seats.remove(index);
        self.applied.remove(index);
        if index < self.heard.len() { self.heard.remove(index); }
        for (k, seat) in self.seats.iter_mut().enumerate() { seat["index"] = json!(k); }
        self.refresh = true;
    }

    /// Seat `index` has someone else now: a profile on it goes back to the doors.
    pub(crate) fn free_seat(&mut self, index: usize) {
        let Some(seat) = self.seats.get_mut(index) else { return };
        seat["player"] = json!(random_hex(16));
        seat["revision"] = json!(seat["revision"].as_u64().unwrap_or(1) + 1);
        if let Some(at) = self.heard.get_mut(index) { *at = web_time::Instant::now(); }
        self.refresh = true;
    }

    /// Seat `index`'s device pressed, held or moved something.
    pub(crate) fn heard(&mut self, index: usize) {
        if let Some(at) = self.heard.get_mut(index) { *at = web_time::Instant::now(); }
    }

    /// Seconds since each seat's last input, by seat index.
    fn idle(&self) -> Value {
        let idle: serde_json::Map<String, Value> = self.heard.iter().enumerate().map(|(i, at)| (i.to_string(), json!(at.elapsed().as_secs()))).collect();
        Value::Object(idle)
    }
}

/// Where the cloud room lives: this page's origin, `?cloud=URL`, or
/// none with `?cloud=off`.
fn cloud_origin() -> Option<String> {
    // A page that follows another room (`?follow=CODE`, Play on this
    // screen) plays in that room: it never registers one of its own.
    if warp::web::param("follow").is_some() { return None; }
    match warp::web::param("cloud") {
        Some(o) if o == "off" => None,
        Some(o) => Some(o.trim_end_matches('/').to_string()),
        None => Some(app::web::origin()),
    }
}

/// Register the room at once, while the Game Room is still being built, so
/// the loading screen shows its QR code (`show_join`); the poll loop
/// (`start`) goes on with the same token.
pub(crate) fn register_early() {
    let Some(origin) = cloud_origin() else { return };
    with(|h| h.cloud.registering = true);
    app::web::spawn(async move {
        let registered = match page_room(&origin).await { Some(r) => Ok(r), None => register(&origin).await };
        match registered {
            Ok((token, code)) => {
                with(|h| { h.cloud.token = Some(token); h.cloud.acknowledged = None; });
                show_join(&origin, &code);
            }
            Err(e) => app::web::log(&format!("cloud room: {e}")),
        }
        with(|h| h.cloud.registering = false);
    });
}

/// The Android host has no loading page: it registers itself.
#[cfg(target_os = "android")]
async fn page_room(_: &str) -> Option<(String, String)> { None }

/// The room the loading page registered while the engine downloaded
/// (index.html `window.splitscreenRoom`, a promise), when it is for this origin.
#[cfg(target_arch = "wasm32")]
async fn page_room(origin: &str) -> Option<(String, String)> {
    use wasm_bindgen::JsCast;
    let window = web_sys::window()?;
    let promise = js_sys::Reflect::get(&window, &"splitscreenRoom".into()).ok()?.dyn_into::<js_sys::Promise>().ok()?;
    let room = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
    let text = |k: &str| js_sys::Reflect::get(&room, &k.into()).ok()?.as_string();
    if text("origin")? != origin { return None; }
    Some((text("token")?, text("room_code")?))
}

/// A new room for this device (its id kept in the browser): the token and room code.
async fn register(origin: &str) -> Result<(String, String), String> {
    let device = app::web::stored("splitscreen-club-device").filter(|d| d.len() == 64).unwrap_or_else(|| {
        let d = random_hex(32);
        app::web::store("splitscreen-club-device", &d);
        d
    });
    // Opened with the player's own link (the app's Host, or a game's play
    // link): the room is theirs, their profile first at the door.
    let mut body = json!({"device": device});
    if let Some(owner) = warp::web::param("owner").or_else(|| warp::web::param("project")) { body["owner"] = json!(owner); }
    let (status, body) = app::web::request("POST", &format!("{origin}/v1/lobbies/register"), &[], Some(&body.to_string())).await?;
    if !(200..300).contains(&status) { return Err(format!("register: HTTP {status}")); }
    let reply: Value = serde_json::from_slice(&body).map_err(|e| format!("register: {e}"))?;
    let token = reply["token"].as_str().ok_or("register: no token")?.to_string();
    let code = reply["room_code"].as_str().unwrap_or_default().to_string();
    app::web::log(&format!("cloud room {} at {origin}", if code.is_empty() { "?" } else { &code }));
    Ok((token, code))
}

/// The loading screen's "Join with your phone": the room's QR code and code
/// (index.html `#warp-join`).
/// A page following another room (`?follow=CODE`): its plaque and loading
/// screen show that room's code and QR code, so phones on this couch join
/// the same room. The address bar and the hosted-room memory stay as they
/// are: this page hosts nothing.
pub(crate) fn show_followed(code: &str) {
    let code = code.to_ascii_uppercase();
    let origin = match warp::web::param("cloud") { Some(o) if o != "off" => o.trim_end_matches('/').to_string(), _ => app::web::origin() };
    let url = format!("{origin}/?r={code}");
    with(|h| {
        h.links["room"]["room_code"] = json!(code);
        h.links["room"]["qr_svg"] = json!(qr_svg(&url));
        h.links["room"]["join_url"] = json!(url);
        h.links_dirty = true;
    });
    show_code(&origin, &code);
}

fn show_join(origin: &str, code: &str) {
    if code.is_empty() { return; }
    show_code(origin, code);
    // The address bar shows the room too (index.html splitscreenSetRoom).
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        if let Some(set) = web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"splitscreenSetRoom".into()).ok()).and_then(|f| f.dyn_into::<js_sys::Function>().ok()) {
            let _ = set.call1(&wasm_bindgen::JsValue::NULL, &code.into());
        }
    }
}

fn show_code(origin: &str, code: &str) {
    if code.is_empty() { return; }
    // The Android host has no loading page: the room shows its code itself.
    #[cfg(target_arch = "wasm32")]
    {
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
        if let Some(e) = doc.get_element_by_id("warp-qr") { e.set_inner_html(&qr_svg(&format!("{origin}/?r={code}"))); }
        if let Some(e) = doc.get_element_by_id("warp-code") { e.set_text_content(Some(code)); }
        let host = origin.split("://").nth(1).unwrap_or(origin);
        if let Some(e) = doc.get_element_by_id("warp-host") { e.set_text_content(Some(host)); }
        if let Some(e) = doc.get_element_by_id("warp-join") { let _ = e.remove_attribute("hidden"); }
        if let Some(root) = doc.document_element() { let _ = root.set_attribute("data-qr", ""); }
    }
    // The Android host draws its loading screen itself (game_room::loading).
    #[cfg(target_os = "android")]
    {
        let host = origin.split("://").nth(1).unwrap_or(origin).to_string();
        let join = game_room::loading::Join { host, code: code.to_string(), qr_svg: qr_svg(&format!("{origin}/?r={code}")) };
        JOIN.with(|j| *j.borrow_mut() = Some(join));
    }
}

#[cfg(target_os = "android")]
thread_local! {
    /// The room's code for the loading screen, once registered.
    pub(crate) static JOIN: std::cell::RefCell<Option<game_room::loading::Join>> = const { std::cell::RefCell::new(None) };
}

/// Start the room's poll loop for `players` seats.
pub(crate) fn start(players: usize) {
    let Some(origin) = cloud_origin() else { return };
    with(|h| {
        h.cloud.origin = origin;
        let restored = if warp::web::param("players").is_some() { vec![] } else { restored_seats() };
        h.cloud.seats = (0..players).map(|i| restored.get(i).cloned().unwrap_or_else(|| json!({"index": i, "player": random_hex(16), "revision": 1}))).collect();
        if !restored.is_empty() {
            app::web::log(&format!("cloud room: {} seat(s) kept over the reload", restored.len().min(players)));
            h.cloud.restored_until = Some(web_time::Instant::now() + std::time::Duration::from_secs(RESTORED_CLAIM_S));
        }
        h.cloud.applied = vec![None; players];
        h.cloud.heard = vec![web_time::Instant::now(); players];
    });
    app::web::spawn(async {
        let mut failures = 0u32;
        loop {
            match poll().await {
                Ok(()) => failures = 0,
                Err(e) => {
                    failures += 1;
                    // Once, then now and then: a page without a cloud plays on.
                    if failures == 1 || failures % 20 == 0 { app::web::log(&format!("cloud room: {e}")); }
                }
            }
            let wait = if failures > 3 { POLL_MS * 10 } else { POLL_MS };
            let mut waited = 0;
            while waited < wait && !with(|h| std::mem::take(&mut h.cloud.refresh)) {
                sleep(250).await;
                waited += 250;
            }
        }
    });
}

/// Only an explicitly marked local playtest without a cloud session uses
/// the page's local store. Keep identities, links and the room QR out.
#[cfg(target_arch = "wasm32")]
pub(crate) fn report_playtest_bug(game: Option<&str>, title: Option<&str>, capture: bool) -> bool {
    if !app::web::local_playtest() || warp::web::param("follow").is_some() { return false; }
    let hostname = web_sys::window().and_then(|w| w.location().hostname().ok());
    if !matches!(hostname.as_deref(), Some("localhost" | "127.0.0.1" | "[::1]")) { return false; }
    let Some(players) = with(|h| {
        (h.cloud.token.is_none() && h.cloud.room_code.is_empty() && !h.cloud.registering).then_some(h.players)
    }) else { return false };
    let slug = game.unwrap_or("room");
    let valid = slug.len() <= 64 && slug.starts_with(|c: char| c.is_ascii_alphanumeric())
        && slug.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'));
    let title: String = title.unwrap_or("Game Room").chars()
        .filter(|c| c.is_alphanumeric() || " .,'’!+&:()_-".contains(*c)).take(80).collect();
    let payload = json!({
        "game": if valid { slug } else { "custom" },
        "title": title,
        "players": players,
        "profile": app::web::device_level().name(),
        "screenshot": null,
        "diagnostics": {
            "graphics_mode": app::graphics::chosen().map_or("auto", |level| level.name()),
            "quality_slider": app::web::quality_slider(),
            "room_headroom": app::web::room_headroom(),
            "frame_width": null,
            "frame_height": null
        }
    });
    if !capture || game.is_none() || !valid {
        save_playtest(payload);
        return true;
    }

    // A failed GPU readback may never call back. Whichever finishes first
    // takes the report, so a late frame cannot create a duplicate.
    let pending = std::rc::Rc::new(std::cell::Cell::new(Some(payload)));
    let readback = pending.clone();
    app::web::capture_frame(Box::new(move |size, rgba| {
        let Some(mut payload) = readback.take() else { return };
        if with(|h| h.on_screen.as_deref() == payload["game"].as_str()) {
            payload["diagnostics"]["frame_width"] = json!(size[0]);
            payload["diagnostics"]["frame_height"] = json!(size[1]);
            let img = image::RgbaImage::from_raw(size[0], size[1], rgba);
            payload["screenshot"] = json!(img.as_ref().and_then(jpeg_data_uri));
        }
        save_playtest(payload);
    }));
    app::web::spawn(async move {
        sleep(2000).await;
        if let Some(payload) = pending.take() { save_playtest(payload); }
    });
    true
}

#[cfg(target_arch = "wasm32")]
fn save_playtest(payload: Value) {
    use wasm_bindgen::JsCast;
    app::web::spawn(async move {
        let saved = async {
            let window = web_sys::window()?;
            let save = js_sys::Reflect::get(&window, &"warpSaveLocalReport".into()).ok()?
                .dyn_into::<js_sys::Function>().ok()?;
            let data = js_sys::JSON::parse(&payload.to_string()).ok()?;
            let promise = save.call1(&window, &data).ok()?.dyn_into::<js_sys::Promise>().ok()?;
            wasm_bindgen_futures::JsFuture::from(promise).await.ok()?.as_string()
        }.await;
        if saved.is_some_and(|id| !id.trim().is_empty()) {
            super::page::show_hint("✓", "Bug report saved locally", "");
        } else {
            super::page::bug_failed("Could not save the bug report locally");
        }
    });
}

/// Report a bug to the cloud room (`/v1/lobbies/bug-report`), as the
/// desktop host's Back + Y does: the game on screen (None: the room), its
/// title and a JPEG of `shot`. The cloud answers how many phones at the
/// table it asked and a describe link: the room then shows the bug panel
/// with that link's QR code (hud.rs `bug_panel`), so a table without a
/// linked phone is never told to use one.
pub(crate) fn report_bug(game: Option<String>, title: Option<String>, shot: Option<&image::RgbaImage>) {
    // Let the page associate manual feedback with an already reported
    // freeze. The room's screenshot and bug report follow the cloud path.
    #[cfg(target_arch = "wasm32")]
    app::web::report("bug-report", game.as_deref().unwrap_or("room"));
    let screenshot = shot.and_then(jpeg_data_uri);
    let with_shot = screenshot.is_some();
    let id = uuid();
    let report = json!({
        "id": id,
        "app_version": env!("CARGO_PKG_VERSION"),
        "platform": if cfg!(target_os = "android") { "android-host" } else { "web" },
        "game": game,
        "title": title,
        "screenshot": screenshot,
    });
    app::web::spawn(async move {
        let Some((origin, token)) = with(|h| Some((h.cloud.origin.clone(), h.cloud.token.clone()?))) else {
            app::web::log("bug report: no cloud room, nothing sent");
            super::page::bug_failed("This room is offline, so the bug report was not sent");
            return;
        };
        let body = report.to_string();
        for attempt in 0..3 {
            match app::web::request("POST", &format!("{origin}/v1/lobbies/bug-report"), &[("authorization", &format!("Bearer {token}"))], Some(&body)).await {
                Ok((status, reply)) if (200..300).contains(&status) => {
                    app::web::log("bug report sent");
                    let reply: Value = serde_json::from_slice(&reply).unwrap_or_default();
                    with(|h| bug_panel(h, &origin, &id, title.as_deref(), with_shot, &reply));
                    return;
                }
                Ok((status, _)) if status == 400 || status == 413 => { app::web::log(&format!("bug report refused (HTTP {status})")); return; }
                Ok((status, _)) => app::web::log(&format!("bug report: HTTP {status}")),
                Err(e) => app::web::log(&format!("bug report: {e}")),
            }
            sleep(2000 * (attempt + 1)).await;
        }
        super::page::bug_failed("Could not reach Splitscreen Club, so the bug report was not sent");
    });
}

/// An open beta was just played here (gamenight.json "beta"): the cloud
/// room (`/v1/lobbies/beta-played`) asks every seated phone in the app.
/// The room's own notice (lobby.rs `watch_beta`) tells the table.
pub(crate) fn beta_played(game: String, title: String, version: String) {
    let body = json!({"game": game, "title": title, "version": version}).to_string();
    app::web::spawn(async move {
        let Some((origin, token)) = with(|h| Some((h.cloud.origin.clone(), h.cloud.token.clone()?))) else {
            app::web::log("beta feedback: no cloud room, nobody asked");
            return;
        };
        match app::web::request("POST", &format!("{origin}/v1/lobbies/beta-played"), &[("authorization", &format!("Bearer {token}"))], Some(&body)).await {
            Ok((status, reply)) if (200..300).contains(&status) => {
                let reply: Value = serde_json::from_slice(&reply).unwrap_or_default();
                app::web::log(&format!("beta feedback: asked {} phone(s) about {game}", reply["asked"].as_u64().unwrap_or(0)));
            }
            Ok((status, _)) => app::web::log(&format!("beta feedback: HTTP {status}")),
            Err(e) => app::web::log(&format!("beta feedback: {e}")),
        }
    });
}

/// The room's bug panel for the cloud's answer to a bug report: who to ask
/// (`asked` phones in the app) and the describe link's QR code. The kicker
/// says when a screenshot went with the report, so the table knows what
/// was sent (Ontola app rules: make visible what is sent along).
fn bug_panel(h: &mut Host, origin: &str, id: &str, title: Option<&str>, with_shot: bool, reply: &Value) {
    let Some(path) = reply["link"].as_str().filter(|p| p.starts_with('/')) else { return };
    let url = format!("{origin}{path}");
    let short = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest).to_string();
    let phones = reply["asked"].as_u64().unwrap_or(0) > 0;
    let tap = cfg!(target_os = "android");
    let line = match (phones, tap) {
        (true, true) => "Say it in the Splitscreen Club app, scan the code with any phone, or tap the screen to type it here",
        (true, false) => "Say it in the Splitscreen Club app, or scan the code with any phone",
        (false, true) => "Scan the code with any phone, or tap the screen to type it here · no account needed",
        (false, false) => "Scan the code with any phone to say what happened · no account needed",
    };
    app::web::tap_opens(Some(&url), game_room::paint::BUG_SECONDS);
    h.links["bug"] = json!({
        "id": id,
        "kicker": if with_shot { "BUG REPORTED · SCREENSHOT SENT" } else { "BUG REPORTED" },
        "title": match title { Some(t) => format!("What went wrong in {t}?"), None => "What went wrong?".to_string() },
        "line": line,
        "link": short,
        "qr_svg": qr_svg(&url),
    });
    h.links_dirty = true;
}

/// A JPEG data URI of a bug screenshot: up to 1920 wide, under the cloud's 3 MB.
fn jpeg_data_uri(img: &image::RgbaImage) -> Option<String> {
    use base64::Engine;
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 { return None; }
    let width = w.min(1920);
    let height = ((u64::from(h) * u64::from(width)) / u64::from(w)).max(1) as u32;
    let rgb = image::DynamicImage::ImageRgba8(if width == w { img.clone() } else { image::imageops::resize(img, width, height, image::imageops::FilterType::Triangle) }).to_rgb8();
    for quality in [85, 70, 50] {
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality).encode_image(&rgb).ok()?;
        if jpeg.len() <= 2_500_000 {
            return Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg)));
        }
    }
    None
}

/// Claim waiting profile `pending` for seat `index` (a door pickup in the room).
pub(crate) fn pickup(pending: String, index: usize) {
    app::web::spawn(async move {
        let Some((origin, token, seat)) = with(|h| Some((h.cloud.origin.clone(), h.cloud.token.clone()?, h.cloud.seats.get(index)?.clone()))) else { return };
        let body = json!({"pending": pending, "seat": seat}).to_string();
        let t0 = web_time::Instant::now();
        match app::web::request("POST", &format!("{origin}/v1/lobbies/pickup"), &[("authorization", &format!("Bearer {token}"))], Some(&body)).await {
            Ok((status, _)) if (200..300).contains(&status) => {
                // The profile comes with the next poll: that poll now, not
                // after the one in flight (Joep, 8 December: a pickup took
                // long). The times say where any wait still is.
                let asked = t0.elapsed().as_millis();
                let polled = poll().await;
                app::web::log(&format!("cloud room: picked up in {} ms (pickup {asked} ms, then the poll){}", t0.elapsed().as_millis(), polled.err().map(|e| format!(": {e}")).unwrap_or_default()));
            }
            Ok((status, _)) => app::web::log(&format!("cloud room: pickup refused (HTTP {status})")),
            Err(e) => app::web::log(&format!("cloud room: pickup: {e}")),
        }
        with(|h| h.cloud.refresh = true);
    });
}

async fn poll() -> Result<(), String> {
    let origin = with(|h| h.cloud.origin.clone());
    let token = match with(|h| h.cloud.token.clone()) {
        Some(t) => t,
        // The early registration has not answered yet: next round.
        None if with(|h| h.cloud.registering) => return Ok(()),
        None => {
            let (token, code) = register(&origin).await?;
            with(|h| { h.cloud.token = Some(token.clone()); h.cloud.acknowledged = None; });
            show_join(&origin, &code);
            token
        }
    };
    // Leaving the page (Back, a closed tab) closes the room after a short
    // grace, so the phones in it are let go (Joep 2026-11-28); a sleeping
    // tablet only stops polling, and the room goes after 2 minutes.
    app::web::farewell(Some(app::web::Farewell {
        url: format!("{origin}/v1/lobbies/close"),
        headers: vec![("authorization".into(), format!("Bearer {token}"))],
        json: None,
    }));
    let body = with(|h| { drop_unclaimed(h); keep_seats(h); snapshot(h) }).to_string();
    let (status, reply) = app::web::request("POST", &format!("{origin}/v1/lobbies/poll"), &[("authorization", &format!("Bearer {token}"))], Some(&body)).await?;
    if status == 401 {
        // The cloud forgot the room (a restart, or it expired): register again.
        app::web::farewell(None);
        with(|h| { h.cloud.token = None; h.cloud.refresh = true; });
        return Ok(());
    }
    if !(200..300).contains(&status) { return Err(format!("poll: HTTP {status}")); }
    let reply: Value = serde_json::from_slice(&reply).map_err(|e| format!("poll: {e}"))?;
    super::mods::from_poll(&origin, &reply);
    if let Some((game, now)) = with(|h| apply(h, &reply)) {
        if now { super::page::start(game); }
    }
    Ok(())
}

/// What the cloud needs of this table: seats and the games it can play.
fn snapshot(h: &Host) -> Value {
    let party = &h.party;
    let people = h.cloud.seats.len() as u64;
    let session = party["active_session"].as_object().map(|s| s["game"].clone()).unwrap_or(Value::Null);
    let games: Vec<Value> = party["library"].as_array().into_iter().flatten().map(|g| {
        let id = g["id"].as_str().unwrap_or_default();
        let fits = super::page::fits(party, id, people as usize) && people <= g["max_players"].as_u64().unwrap_or(8);
        let state = if session == g["id"] { "playing" } else if h.loading.as_deref() == g["id"].as_str() { "loading" } else if fits { "available" } else { "unavailable" };
        // Why not, in words (Joep: the app said 'Not on this Splitscreen
        // Club' for games this page has but that wanted a controller).
        let why = if fits { None } else { super::page::unfit_reason(party, id, people as usize) };
        match why {
            Some(why) => json!({"id": g["id"], "selectable": fits, "state": state, "failure": why}),
            None => json!({"id": g["id"], "selectable": fits, "state": state}),
        }
    }).collect();
    let current = if session.is_null() { h.loading.clone().map(Value::from).unwrap_or(Value::Null) } else { session.clone() };
    let next = party["playlist"]["entries"].get(0).map(|e| e["game"].clone()).unwrap_or(Value::Null);
    // The session with its clock (play time, frames per hardware) for the
    // cloud's insights, as the native host's daemon sends it.
    let mut active = party["active_session"].clone();
    if let Some(d) = active["id"].as_str().and_then(splitscreen_club::perf::diagnostics) { active["diagnostics"] = d; }
    json!({"seats": h.cloud.seats, "discovery": {"games": games, "playlist": party["playlist"], "session": active,
        "current": current, "next": next, "acknowledged": h.cloud.acknowledged}, "activity": h.activity, "idle": h.cloud.idle(),
        "open": open_to_strangers(&h.cloud.room_code)})
}

/// Online play with strangers is the browser page's (online.rs): a phone
/// host stays a room of its own.
#[cfg(target_arch = "wasm32")]
fn open_to_strangers(code: &str) -> Value { super::online::open_to_strangers(code) }
#[cfg(not(target_arch = "wasm32"))]
fn open_to_strangers(_code: &str) -> Value { Value::Null }

/// Take a poll reply: the room's links, profiles on seats, a phone's pick.
/// Returns a game to start now.
fn apply(h: &mut Host, reply: &Value) -> Option<(String, bool)> {
    // The room code, its QR code and the profiles waiting at the doors.
    let code = reply["room_code"].as_str().unwrap_or_default().to_string();
    let mut room = h.links["room"].clone();
    if code != h.cloud.room_code && !code.is_empty() {
        h.cloud.room_code = code.clone();
        let url = format!("{}/?r={code}", h.cloud.origin);
        room["room_code"] = json!(code);
        room["qr_svg"] = json!(qr_svg(&url));
        room["join_url"] = json!(url);
        show_join(&h.cloud.origin, &code);
    }
    room["pending"] = reply["pending"].clone();
    if room != h.links["room"] {
        h.links["room"] = room;
        h.links_dirty = true;
    }
    // Profiles on seats: the player there takes its name, skin and face.
    let mut held = vec![None; h.cloud.seats.len()];
    for u in reply["updates"].as_array().into_iter().flatten() {
        let Some(index) = u["seat"]["index"].as_u64().map(|i| i as usize) else { continue };
        if h.cloud.seats.get(index) != Some(&u["seat"]) { continue; }
        held[index] = Some((u["account"].as_str().unwrap_or_default().to_string(), u["profile_revision"].as_u64().unwrap_or(0), u["profile"].clone()));
    }
    for (index, now) in held.iter().enumerate() {
        let key = now.as_ref().map(|(a, r, _)| (a.clone(), *r));
        if h.cloud.applied[index] == key { continue; }
        h.cloud.applied[index] = key;
        let Some(player) = h.party["players"].get_mut(index) else { continue };
        match now {
            Some((_, _, p)) => {
                player["name"] = p["display_name"].clone();
                player["skin_color"] = p["skin_color"].clone();
                player["avatar"] = p["avatar"].clone();
                if p["preferred_color"].is_string() { player["color"] = p["preferred_color"].clone(); }
            }
            // The profile left the seat: the player looks as before.
            None => if let Some(own) = h.own_looks.get(index) { *player = own.clone(); },
        }
        h.dirty = true;
    }
    phones(h, reply, &held);
    main_player(h, reply, &held);
    // A game a phone on a seat picked (first in the queue, or started now),
    // or its change to the queue.
    let s = &reply["selection"];
    let id = s["id"].as_str()?.to_string();
    if h.cloud.acknowledged.as_deref() == Some(id.as_str()) || !s["command"].is_null() || !s["game_command"].is_null() { return None; }
    let seat = s["seat"]["index"].as_u64().map(|i| i as usize)?;
    if h.cloud.seats.get(seat) != Some(&s["seat"]) || held[seat].is_none() { return None; }
    if let Some(edit) = s["edit"].as_object() {
        h.cloud.acknowledged = Some(id);
        h.cloud.refresh = true;
        h.dirty = true;
        let entries = h.party["playlist"]["entries"].as_array_mut()?;
        let from = edit.get("from")?.as_u64()? as usize;
        if from >= entries.len() { return None; }
        let entry = entries.remove(from);
        if let Some(to) = edit.get("to").and_then(Value::as_u64) { entries.insert((to as usize).min(entries.len()), entry); }
        return None;
    }
    let game = s["game"].as_str()?.to_string();
    game_meta(&h.party, &game)?;
    h.cloud.acknowledged = Some(id);
    h.cloud.refresh = true;
    queue(h, &game, true);
    Some((game, s["start"] == true))
}

/// Phones that asked to play on the phone alone (the cloud's phone seat,
/// as the native host's bridge does it): a player without a controller is
/// added for each, and claimed for it once a poll has reported that seat. A
/// phone player whose profile left, or whose phone gave up waiting before
/// the claim, leaves the table again.
fn phones(h: &mut Host, reply: &Value, held: &[Option<(String, u64, Value)>]) {
    let waiting: Vec<&Value> = reply["pending"].as_array().into_iter().flatten().filter(|p| p["phone_seat"] == true).collect();
    let mut leave = vec![];
    for p in &waiting {
        let Some(id) = p["id"].as_str() else { continue };
        match h.cloud.phone_seats.get(id).cloned() {
            None if h.cloud.seats.len() < 8 => {
                let seat = super::page::add_player(h, true);
                let player = h.party["players"][seat]["id"].as_str().unwrap_or_default().to_string();
                if let Some(name) = p["profile"]["display_name"].as_str() { h.party["players"][seat]["name"] = json!(name); }
                h.cloud.phone_seats.insert(id.to_string(), (player, false));
            }
            // The poll that brought this reply already reported the new seat.
            Some((player, false)) => if let Some(seat) = super::page::seat_of(h, &player) {
                pickup(id.to_string(), seat);
                h.cloud.phone_seats.insert(id.to_string(), (player, true));
            },
            _ => {}
        }
    }
    let gone: Vec<String> = h.cloud.phone_seats.keys().filter(|id| !waiting.iter().any(|p| p["id"] == id.as_str())).cloned().collect();
    for id in gone {
        let Some((player, _)) = h.cloud.phone_seats.remove(&id) else { continue };
        let linked = super::page::seat_of(h, &player).is_some_and(|seat| held.get(seat).is_some_and(Option::is_some));
        if !linked { leave.push(player); }
    }
    // A phone player whose profile left its seat.
    for (seat, now) in held.iter().enumerate() {
        if now.is_none() && h.phone.get(seat) == Some(&true) && !h.cloud.phone_seats.values().any(|(p, _)| h.party["players"][seat]["id"] == p.as_str()) {
            if let Some(id) = h.party["players"][seat]["id"].as_str() { leave.push(id.to_string()); }
        }
    }
    for player in leave { super::page::leave_party(h, &player); }
}

/// One player in a game, playing as nobody yet: they are this device's
/// main profile (Joep, 2026-11-26: "if there's only one player, the first
/// controller should be the main signed-in account"), with a notice saying
/// so; Back and the doors switch profile. Once per page: a profile the
/// player put back stays at the doors. With two or more players nobody
/// gets it, since then the first controller may well be someone else's
/// (the 2026-10-17 playtest). Clouds before the `main` flag: the one
/// profile waiting, when exactly one waits.
fn main_player(h: &mut Host, reply: &Value, held: &[Option<(String, u64, Value)>]) {
    if h.cloud.main_claimed || h.cloud.seats.len() != 1 || held.first().is_none_or(Option::is_some) { return; }
    if h.phone.first() == Some(&true) || (h.on_screen.is_none() && h.loading.is_none()) { return; }
    let waiting: Vec<&Value> = reply["pending"].as_array().into_iter().flatten().filter(|p| p["phone_seat"] != true).collect();
    let main = if waiting.iter().any(|p| p.get("main").is_some()) {
        waiting.iter().find(|p| p["main"] == true).copied()
    } else if waiting.len() == 1 { waiting.first().copied() } else { None };
    let Some(main) = main else { return };
    let Some(id) = main["id"].as_str() else { return };
    h.cloud.main_claimed = true;
    let name = main["profile"]["display_name"].as_str().unwrap_or("you").to_string();
    app::web::log(&format!("cloud room: the only player plays as the main profile {name}"));
    pickup(id.to_string(), 0);
    super::page::show_hint("✓", &format!("Playing as {name}"), "Not you? Press Back and pick your profile at the door");
}

/// The room's QR code as the native host draws it (game_room::qr reads it back).
fn qr_svg(url: &str) -> String {
    use qrcode::{render::svg, QrCode};
    QrCode::new(url.as_bytes()).map(|qr| qr.render::<svg::Color>().quiet_zone(true).min_dimensions(256, 256).build()).unwrap_or_default()
}

pub(crate) fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    let _ = getrandom::fill(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// A random (version 4) UUID.
pub(crate) fn uuid() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

async fn sleep(ms: u32) { app::web::sleep(ms).await }
