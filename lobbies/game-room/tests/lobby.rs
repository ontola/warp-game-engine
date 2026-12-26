//! The live lobby against a fake Splitscreen Club host: party snapshots seat
//! players, controller frames move them, and stations send host commands.

use game_room::live::Lobby;
use game_room::stage::Options;
use serde_json::{json, Value};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tungstenite::Message;

fn options() -> Options { Options { probes: false, fog: false, ..Default::default() } }

/// A host that welcomes the lobby, hands it the screen, then sends what the
/// test queues and reports every message the lobby sends.
fn fake_host(party: Value) -> (String, mpsc::Sender<Value>, mpsc::Receiver<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let (to_lobby, outbox) = mpsc::channel::<Value>();
    let (inbox, from_lobby) = mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
        let mut socket = tungstenite::accept(stream).unwrap();
        let mut welcomed = false;
        loop {
            match socket.read() {
                Ok(Message::Text(t)) => {
                    let m: Value = serde_json::from_str(&t).unwrap();
                    if m["type"] == "hello" && !welcomed {
                        welcomed = true;
                        socket.send(Message::Text(json!({"type": "welcome", "protocol_version": 1, "party": party}).to_string().into())).unwrap();
                    } else if m["type"] == "lobby_ready" {
                        socket.send(Message::Text(json!({"type": "lobby_focus", "active": true}).to_string().into())).unwrap();
                    }
                    if inbox.send(m).is_err() { return; }
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(_) => return,
            }
            while let Ok(m) = outbox.try_recv() { socket.send(Message::Text(m.to_string().into())).unwrap(); }
        }
    });
    (url, to_lobby, from_lobby)
}

fn run_until(lobby: &mut Lobby, mut done: impl FnMut(&mut Lobby) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        lobby.update(1.0 / 60.0);
        if done(lobby) { return; }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out");
}

fn tick(lobby: &mut Lobby) { app::Game::tick(lobby, &[]); }

#[test]
fn a_seated_player_starts_the_queued_game_at_the_tv() {
    let party = json!({
        "players": [{"id": "p0", "name": "Joep", "color": "#e36c76", "skin_color": "#f5e9be", "couch": 0}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}, "controller": "pad-a"}],
        "library": [{"id": "spaceracer", "title": "Space Racer", "color": "#38d6ff"}],
        "playlist": {"entries": [{"game": "spaceracer", "title": "Space Racer"}], "current": null},
    });
    let (url, to_lobby, from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.world.player("p0").is_some() && l.host.connected);
    let hello = from_lobby.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(hello, json!({"type": "hello", "role": "lobby", "game": "game-room", "music_beat": true, "token": "secret"}));
    // Let the player land, then press Y in front of the TV.
    let p = lobby.world.player_mut("p0").unwrap();
    p.x = 0.0;
    p.y = 0.0;
    for _ in 0..30 { tick(&mut lobby); }
    run_until(&mut lobby, |l| l.accepts_input());
    for buttons in [0, 8, 0] {
        to_lobby.send(json!({"type": "controller_frame", "controllers": [{"controller": "pad-a", "buttons": buttons, "axes": [0, 0, 0, 0, 0, 0]}]})).unwrap();
        let before = lobby.world.player("p0").map(|p| p.last_input);
        run_until(&mut lobby, |l| l.world.player("p0").map(|p| p.last_input) != before || buttons == 0);
        tick(&mut lobby);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut sent = vec![];
    while Instant::now() < deadline && !sent.iter().any(|m: &Value| m["type"] == "next") {
        lobby.update(1.0 / 60.0);
        while let Ok(m) = from_lobby.try_recv() { sent.push(m); }
    }
    assert!(sent.iter().any(|m| m == &json!({"type": "next"})), "the TV starts the next game: {sent:?}");
}

#[test]
fn the_mouse_is_nobody_but_works_the_room() {
    let party = json!({
        "players": [],
        "seats": [],
        "library": [{"id": "spaceracer", "title": "Space Racer", "color": "#38d6ff"}, {"id": "neon-siege", "title": "Neon Siege", "color": "#ff3df0"}],
        "playlist": {"entries": [{"game": "spaceracer", "title": "Space Racer"}], "current": null},
    });
    let (url, _to_lobby, from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input());
    let size = [1920, 1080];
    let point = |lobby: &mut Lobby, at: [f32; 2], pressed: bool, wheel: f32| {
        app::Game::pointer(lobby, app::Pointer { position: Some(at), moved: true, pressed, held: false, wheel, ..Default::default() }, size);
        lobby.update(1.0 / 60.0);
    };
    let sent = |from: &mpsc::Receiver<Value>, kind: &str| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(m) = from.recv_timeout(Duration::from_millis(50)) && m["type"] == kind { return m; }
        }
        panic!("no {kind} sent");
    };

    // Pointing at the TV lights its buttons; nobody joins.
    let tv = lobby.screen_point(glam::Vec3::new(0.0, 3.95, -2.0), size).unwrap();
    point(&mut lobby, tv, false, 0.0);
    assert!(lobby.prompt_active["tv"], "the TV's buttons show for the mouse");
    assert!(lobby.world.players.is_empty() && lobby.profiles.is_empty(), "the mouse is not a player");
    // A click does Y: start the next game.
    point(&mut lobby, tv, true, 0.0);
    sent(&from_lobby, "next");
    assert!(lobby.prompts["tv"].mouse, "for the mouse the buttons show a mouse, not Y/X");

    // The wheel over the shelf browses it.
    let shelf_x = ((game_room_sim::layout::GAME_SHELF.0 + game_room_sim::layout::GAME_SHELF.1) / 2.0) as f32;
    let shelf = lobby.screen_point(glam::Vec3::new(shelf_x, 1.5, -2.0), size).unwrap();
    point(&mut lobby, shelf, false, 0.0);
    assert!(lobby.prompt_active["shelf"]);
    let offset = lobby.host.shelf_offset;
    point(&mut lobby, shelf, false, -1.0);
    assert_ne!(lobby.host.shelf_offset, offset, "the wheel browses the shelf");

    // The exit door quits for the mouse, on a second click.
    let door = lobby.screen_point(glam::Vec3::new(game_room_sim::layout::EXIT_DOOR as f32, 1.5, -2.0), size).unwrap();
    point(&mut lobby, door, false, 0.0);
    assert!(lobby.prompt_active["exit"] && lobby.prompts["exit"].mouse);
    assert_eq!(lobby.prompts["exit"].items[0].1, "Quit Splitscreen Club");
    point(&mut lobby, door, true, 0.0);
    assert_eq!(lobby.prompts["exit"].items[0].1, "Click again to quit");
    point(&mut lobby, door, true, 0.0);
    sent(&from_lobby, "quit_party");
    point(&mut lobby, tv, false, 0.0);

    // Escape opens the room's own menu; clicking Quit twice quits Splitscreen Club.
    // (Not in the first moments after taking the screen: that Escape may
    // be the one that closed the game in front.)
    std::thread::sleep(Duration::from_millis(800));
    assert!(app::Game::escape(&mut lobby), "Escape never closes the room");
    assert!(lobby.mouse_menu_open());
    let (_, rows) = game_room::hud::mouse_menu_rows(&lobby, size).unwrap();
    let quit = rows.last().unwrap();
    let at = [quit[0] + quit[2] / 2.0, quit[1] + quit[3] / 2.0];
    point(&mut lobby, at, true, 0.0);
    point(&mut lobby, at, true, 0.0);
    sent(&from_lobby, "quit_party");
}

#[test]
fn new_rooms_show_where_to_start_and_where_scanned_profiles_wait() {
    let party = json!({
        "players": [],
        "seats": [],
        "library": [{"id": "spaceracer", "title": "Space Racer", "color": "#38d6ff"}],
        "playlist": {"entries": [{"game": "spaceracer", "title": "Space Racer"}], "current": null},
    });
    let (url, to_lobby, _from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input());
    // An empty room nudges nobody, even with a profile waiting.
    lobby.set_links(json!({"room": {"pending": [{"id": "w1", "profile": {"display_name": "Sanne"}}]}}));
    for _ in 0..10 { lobby.update(1.0 / 60.0); }
    assert!(lobby.nudges.is_empty() && !lobby.prompt_active["tv"], "nothing hops before someone joins");

    // Someone joins and stands away from the TV and the doors.
    to_lobby.send(json!({"type": "party_state", "party": {
        "players": [{"id": "p0", "name": "Joep", "color": "#e36c76", "couch": 0}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}, "controller": "pad-a"}],
        "library": [{"id": "spaceracer", "title": "Space Racer", "color": "#38d6ff"}],
        "playlist": {"entries": [{"game": "spaceracer", "title": "Space Racer"}], "current": null}}})).unwrap();
    run_until(&mut lobby, |l| l.world.player("p0").is_some());
    let p = lobby.world.player_mut("p0").unwrap();
    p.x = -9.0;
    for _ in 0..30 { tick(&mut lobby); }
    run_until(&mut lobby, |l| l.nudges.contains("door0"));
    assert_eq!(lobby.prompts["tv"].items[0].1, "Play");
    assert!(!lobby.prompt_active["tv"], "the TV's Play shows only to someone standing there");
    assert!(lobby.prompt_active["door0"] && lobby.prompts["door0"].enabled, "a scanned profile's door shows Pick up");
    assert!(!lobby.nudges.contains("door1"), "only doors with a profile waiting");

    // Walking up to the TV shows its button.
    lobby.world.player_mut("p0").unwrap().x = 0.0;
    run_until(&mut lobby, |l| { tick(l); l.prompt_active["tv"] });
    assert_eq!(lobby.prompts["tv"].conceal, 0.0);

    // Once everyone has a profile, the doors stop hopping.
    lobby.set_links(json!({"room": {"pending": [{"id": "w1", "profile": {"display_name": "Sanne"}}]}, "linked": ["p0"]}));
    lobby.update(1.0 / 60.0);
    assert!(!lobby.nudges.contains("door0"), "nobody left to pick a profile up");

    // Once a game has run, the TV is no longer nudged.
    to_lobby.send(json!({"type": "party_state", "party": {"players": [], "seats": [],
        "library": [{"id": "spaceracer", "title": "Space Racer"}],
        "active_session": {"game": "spaceracer", "phase": "running"},
        "playlist": {"entries": [], "current": null}}})).unwrap();
    run_until(&mut lobby, |l| l.started_once);
    to_lobby.send(json!({"type": "party_state", "party": {"players": [], "seats": [],
        "library": [{"id": "spaceracer", "title": "Space Racer"}],
        "playlist": {"entries": [{"game": "spaceracer", "title": "Space Racer"}], "current": null}}})).unwrap();
    run_until(&mut lobby, |l| l.host.current_game().is_none());
    lobby.update(1.0 / 60.0);
    assert!(!lobby.nudges.contains("tv"));
}

#[test]
fn the_mouse_clicks_a_player_to_remove_them() {
    let party = json!({
        "players": [{"id": "p0", "name": "Sanne", "color": "#e36c76", "couch": 0}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}, "controller": "pad-a"}],
        "library": [], "playlist": {"entries": [], "current": null},
    });
    let (url, _to_lobby, from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input() && l.world.player("p0").is_some());
    lobby.world.player_mut("p0").unwrap().x = -4.0;
    for _ in 0..30 { tick(&mut lobby); }
    let size = [1920, 1080];
    let p = lobby.world.player("p0").unwrap();
    let body = lobby.screen_point(glam::Vec3::new(p.x as f32, p.y as f32 + 1.0, lobby.actor_depth("p0")), size).unwrap();
    assert_eq!(lobby.player_at(body, size).as_deref(), Some("p0"));
    let click = |lobby: &mut Lobby, at: [f32; 2]| {
        app::Game::pointer(lobby, app::Pointer { position: Some(at), moved: true, pressed: true, ..Default::default() }, size);
        lobby.update(1.0 / 60.0);
    };
    click(&mut lobby, body);
    assert!(lobby.mouse_menu_open(), "a click on a player opens their menu");
    let items = lobby.menu_items(game_room::mouse::MOUSE);
    let remove = items.iter().position(|i| i.action == "remove").unwrap();
    assert!(items[remove].label.contains("Sanne"));
    let (_, rows) = game_room::hud::mouse_menu_rows(&lobby, size).unwrap();
    let row = rows[remove];
    let at = [row[0] + row[2] / 2.0, row[1] + row[3] / 2.0];
    click(&mut lobby, at);
    click(&mut lobby, at);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Ok(m) = from_lobby.recv_timeout(Duration::from_millis(50)) && m["type"] == "leave_party" {
            assert_eq!(m["player_id"], "p0");
            assert!(!lobby.mouse_menu_open());
            return;
        }
    }
    panic!("no leave_party sent");
}

#[test]
fn the_catalog_shows_every_game_and_plays_the_middle_one() {
    use base64::Engine;
    let mut png = vec![];
    image::RgbaImage::from_pixel(6, 8, image::Rgba([200, 40, 90, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let cover = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
    let party = json!({
        "players": [{"id": "p0", "name": "Sanne", "color": "#e36c76"}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}, "controller": "pad-a"}],
        "library": [{"id": "a", "title": "Alpha", "color": "#38d6ff", "cover": cover}, {"id": "b", "title": "Bravo", "color": "#ff3df0"}, {"id": "c", "title": "Charlie", "color": "#7cff6b"}],
        "playlist": {"entries": [], "current": null},
    });
    let (url, to_lobby, from_lobby) = fake_host(party.clone());
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input() && l.world.player("p0").is_some());
    let press = |lobby: &mut Lobby, buttons: u32| {
        lobby.input("p0", buttons, [0.0; 2]);
        lobby.update(1.0 / 60.0);
        lobby.input("p0", 0, [0.0; 2]);
        lobby.update(1.0 / 60.0);
    };
    use game_room_sim::world::{BTN_A, BTN_B, BTN_BACK, BTN_DOWN, BTN_LEFT, BTN_RB, BTN_RS};
    // A player that joined holds nothing at first (input waits for a release).
    lobby.input("p0", 0, [0.0; 2]);
    assert_eq!(lobby.host.shelf_games().len(), 3);
    press(&mut lobby, BTN_BACK);
    assert!(!lobby.catalog_open(), "Back does nothing in the room");
    press(&mut lobby, BTN_RS);
    assert!(lobby.catalog_open(), "R3 anywhere switches to the catalog view");
    press(&mut lobby, BTN_RS);
    assert!(!lobby.catalog_open(), "and back");
    // Walk left until the shelf is in front of them.
    for _ in 0..600 {
        if lobby.station_for("p0").is_some_and(|s| s.kind == "shelf") { break; }
        lobby.input("p0", 0, [-1.0, 0.0]);
        tick(&mut lobby);
    }
    lobby.input("p0", 0, [0.0; 2]);
    for _ in 0..10 { tick(&mut lobby); }
    lobby.update(1.0 / 60.0);
    assert_eq!(lobby.station_for("p0").map(|s| s.kind), Some("shelf".into()));
    assert!(lobby.prompts["shelf"].items.iter().any(|i| i.0 == "R3"), "the shelf offers the big catalog on R3");
    press(&mut lobby, BTN_RS);
    assert!(lobby.catalog_open(), "R3 at the shelf opens the catalog");
    // A controller nobody plays with: the table can't be seen here, so the
    // card says it was found, and hops with each press.
    assert!(lobby.room_card().is_none());
    lobby.controllers_changed(&[json!({"controller": "pad-a", "buttons": 0, "axes": [0, 0, 0, 0, 0, 0]}), json!({"controller": "pad-z", "buttons": BTN_B, "axes": [0, 0, 0, 0, 0, 0]})]);
    let card = lobby.room_card().expect("a card for the unjoined controller");
    assert_eq!((card.kicker.as_str(), card.title.as_str()), ("Controller found", "Press A to join"));
    assert!(card.hops, "it hops with each press");
    lobby.controllers_changed(&[json!({"controller": "pad-a", "buttons": 0, "axes": [0, 0, 0, 0, 0, 0]})]);
    for _ in 0..150 { lobby.update(1.0 / 60.0); }
    assert!(lobby.room_card().is_none(), "and goes once it is left alone");
    for _ in 0..4 { lobby.update(1.0 / 60.0); }
    assert!(lobby.catalog.covers.get("a").is_some_and(|c| c.is_some()), "the data URI cover decodes");
    assert!(lobby.catalog.covers.get("b").and_then(|c| c.as_ref()).is_none(), "no cover: a title card");
    // A cover the host sends later (a store cover it downloaded first)
    // shows; the desktop host sends a PNG file's path, not the image.
    let file = std::env::temp_dir().join(format!("game-room-cover-{}.png", std::process::id()));
    std::fs::write(&file, &png).unwrap();
    let mut later = party.clone();
    later["library"][1]["cover"] = file.to_string_lossy().into_owned().into();
    to_lobby.send(json!({"type": "party_state", "party": later})).unwrap();
    for _ in 0..30 {
        if lobby.catalog.covers.get("b").is_some_and(|c| c.is_some()) { break; }
        std::thread::sleep(Duration::from_millis(10));
        lobby.update(1.0 / 60.0);
    }
    assert!(lobby.catalog.covers.get("b").is_some_and(|c| c.is_some()), "a cover file that arrives later decodes");
    let _ = std::fs::remove_file(&file);
    let start = lobby.host.shelf_offset;
    press(&mut lobby, BTN_RB);
    assert_eq!(lobby.host.shelf_offset, (start + 1) % 3, "RB browses");
    press(&mut lobby, BTN_DOWN);
    assert_eq!(lobby.host.shelf_offset, (start + 1) % 3, "one row of three: down stays");
    press(&mut lobby, BTN_LEFT);
    assert_eq!(lobby.host.shelf_offset, start, "left browses back");
    let _ = game_room::hud::draw(&lobby, [1920, 1080], 1.0);

    // The mouse clicks another cover to choose it.
    let size = [1920, 1080];
    for _ in 0..60 { lobby.update(1.0 / 60.0); }
    let layout = game_room::catalog::catalog_layout(&lobby, size);
    let &(side, r) = layout.cards.iter().find(|(i, _)| *i != lobby.host.shelf_offset).unwrap();
    app::Game::pointer(&mut lobby, app::Pointer { position: Some([r[0] + 4.0, r[1] + r[3] / 2.0]), moved: true, pressed: true, ..Default::default() }, size);
    lobby.update(1.0 / 60.0);
    assert_eq!(lobby.host.shelf_offset, side, "a click on another cover chooses it");

    // A plays it now; the room stays in the catalog view for after the game.
    let game = lobby.show.shelf[side].id.clone();
    press(&mut lobby, BTN_A);
    assert!(lobby.catalog_open());
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "no queue_next sent");
        if let Ok(m) = from_lobby.recv_timeout(Duration::from_millis(50)) && m["type"] == "queue_next" { assert_eq!(m["game"], game.as_str()); break; }
    }
    // And starts that game by name, never just the next one that fits
    // (Joep, 10 December: Spellstorm on the tablet started Space Racer).
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "no next sent");
        if let Ok(m) = from_lobby.recv_timeout(Duration::from_millis(50)) && m["type"] == "next" { assert_eq!(m["game"], game.as_str(), "Play now names its game"); break; }
    }
    press(&mut lobby, BTN_B);
    assert!(!lobby.catalog_open(), "B goes back to the room view");
}

#[test]
fn the_back_panel_shows_the_hosts_chords_for_its_player() {
    let mut lobby = Lobby::new(options(), 0, 2).unwrap();
    let player = lobby.world.players[0].id.clone();
    assert!(game_room::hud::back_rows(&lobby).is_none(), "no back_menu, no panel");
    let mut party = lobby.host.party.clone();
    party["back_menu"] = json!({"player": player, "confirm_leave": false, "chords": [
        {"button": "rb", "action": "next", "label": "Play next game"}, {"button": "b", "action": "leave"}]});
    lobby.set_party(party.clone());
    let (who, rows) = game_room::hud::back_rows(&lobby).unwrap();
    assert_eq!(who.as_deref(), Some(player.as_str()));
    assert_eq!(rows, vec![("RB".to_string(), "Play next game".to_string(), false), ("B".into(), "Leave the party".into(), false)]);
    party["back_menu"]["confirm_leave"] = json!(true);
    lobby.set_party(party.clone());
    assert_eq!(game_room::hud::back_rows(&lobby).unwrap().1[1], ("B".into(), "Press B again to leave".into(), true));
    let _ = game_room::hud::draw(&lobby, [1920, 1080], 1.0);
    party["back_menu"] = Value::Null;
    lobby.set_party(party);
    assert!(game_room::hud::back_rows(&lobby).is_none(), "an empty back_menu hides it");
}

#[test]
fn a_keyboard_player_sees_keys() {
    let mut lobby = Lobby::new(options(), 0, 1).unwrap();
    let mut party = lobby.host.party.clone();
    party["seats"][0]["controller"] = json!("web:keyboard");
    lobby.set_party(party);
    let id = lobby.world.players[0].id.clone();
    assert!(lobby.on_keyboard(&id));
    assert_eq!(lobby.button_name(&id, "A"), "Space");
    assert_eq!(game_room::paint::key_cap("Y"), Some("F"));
}

#[test]
fn a_keyboard_player_walking_off_keeps_keycaps() {
    let mut lobby = Lobby::new(options(), 0, 1).unwrap();
    let mut party = lobby.host.party.clone();
    party["players"] = json!([party["players"][0].clone()]);
    party["seats"] = json!([party["seats"][0].clone()]);
    party["seats"][0]["controller"] = json!("web:keyboard");
    party["warm_session"] = json!(null);
    party["library"] = json!([{"id": "spaceracer", "title": "Space Racer", "color": "#38d6ff", "keyboard": true, "shared_keyboard": 2}]);
    party["playlist"] = json!({"entries": [{"game": "spaceracer", "title": "Space Racer"}]});
    lobby.set_party(party);
    lobby.started_once = false;
    let id = lobby.world.players[0].id.clone();
    lobby.world.player_mut(&id).unwrap().x = 0.0;
    for _ in 0..20 { tick(&mut lobby); lobby.update(1.0 / 60.0); }
    lobby.world.player_mut(&id).unwrap().x = -9.0;
    for t in 0..40 {
        tick(&mut lobby); lobby.update(1.0 / 60.0);
        assert!(lobby.prompts["tv"].keys, "the TV's nudge keeps its keycap as it tucks away (tick {t})");
    }
}

#[test]
fn a_game_that_stops_fitting_keeps_its_place_in_the_open_catalog() {
    let mut lobby = Lobby::new(options(), 0, 0).unwrap();
    let mut party = lobby.host.party.clone();
    party["library"] = json!([
        {"id": "relay-keepers", "title": "Relay Keepers", "min_players": 2},
        {"id": "dead-miles", "title": "Dead Miles"},
        {"id": "spellstorm", "title": "Spellstorm"}]);
    party["seats"] = json!([]);
    lobby.set_party(party.clone());
    let ids = |l: &Lobby| l.host.shelf_games().iter().map(|g| g["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(ids(&lobby)[0], "relay-keepers", "nobody here: everything fits");
    lobby.open_catalog();
    // Someone sits down to play (the mouse started a game): two are needed.
    party["seats"] = json!([{"index": 0, "occupant": {"player_id": "p1"}, "controller": "demo:0"}]);
    lobby.set_party(party);
    assert_eq!(ids(&lobby)[0], "relay-keepers", "stays put while the catalog is open");
    lobby.close_catalog();
    lobby.open_catalog();
    assert_eq!(ids(&lobby).last().unwrap(), "relay-keepers", "opened again: last, dimmed");
}

#[test]
fn the_wall_screens_light_under_the_mouse_and_the_plaque_copies() {
    app::clipboard::memory_only();
    let party = json!({"players": [], "seats": [], "library": [], "playlist": {"entries": [], "current": null}});
    let (url, _to_lobby, _from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input());
    let size = [1920, 1080];
    let point = |lobby: &mut Lobby, at: [f32; 2], pressed: bool| {
        lobby.show.room_code = "KJX4Z9".into();
        app::Game::pointer(lobby, app::Pointer { position: Some(at), moved: true, pressed, held: false, ..Default::default() }, size);
    };
    let middle = |r: [f32; 4]| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
    let plaque = middle(lobby.plaque_rect(size).unwrap());
    let visit = middle(lobby.visit_rect(size).unwrap());

    // Over the plaque: the plaque lights its copy button, not the visit field.
    point(&mut lobby, plaque, false);
    assert!(lobby.show.plaque_hover && !lobby.show.visit.hover);
    // Over the visit field: that one lights instead.
    point(&mut lobby, visit, false);
    assert!(!lobby.show.plaque_hover && lobby.show.visit.hover);
    // Away from both: neither.
    point(&mut lobby, [10.0, 10.0], false);
    assert!(!lobby.show.plaque_hover && !lobby.show.visit.hover);
    // A click on the plaque copies the code (no join link here), on any host.
    point(&mut lobby, plaque, true);
    assert_eq!(app::clipboard::get(), "KJX4Z9");
}

#[test]
fn a_host_in_the_program_says_what_it_can_do() {
    use game_room::embed::{Caps, Embedded, Request};
    let quit = |lobby: &Lobby| { lobby.menu_items(game_room::mouse::MOUSE).iter().any(|i| i.action == "quit") };
    let mut lobby = Lobby::new(options(), 0, 0).unwrap();
    app::Game::escape(&mut lobby);
    assert!(quit(&lobby), "the desktop host quits from the mouse's menu");

    // A page closes with its tab, and follows another room itself.
    lobby.embedded = Some(Embedded::new(Caps { no_quit: true, play_needs_player: true, follows_rooms: true, no_keyboard: false }));
    assert!(!quit(&lobby), "a page has no Quit");
    lobby.open_visit(None);
    lobby.visit_text(app::TextEvent::Insert("ab2cd3".into()));
    lobby.visit_text(app::TextEvent::Enter);
    let asked = lobby.embedded.as_mut().unwrap().take();
    assert_eq!(asked, vec![Request::VisitRoom("AB2CD3".into())]);
}

#[test]
fn the_room_draws_its_own_controller_card() {
    use game_room::embed::{Caps, Embedded};
    let mut lobby = Lobby::new(options(), 0, 0).unwrap();
    let card = lobby.room_card().expect("an empty room says how to join");
    assert_eq!(card.title, "Grab a controller");
    assert!(card.line.contains("Enter"), "a computer can join on the keyboard: {}", card.line);

    // A phone host has no keyboard, and a pad there says A.
    lobby.embedded = Some(Embedded::new(Caps { no_keyboard: true, ..Default::default() }));
    let card = lobby.room_card().unwrap();
    assert_eq!(card.title, "Press A to join");
    assert!(!card.line.contains("Enter"));

    // Someone on the keyboard: the nudge, until Hide.
    let mut lobby = Lobby::new(options(), 1, 0).unwrap();
    assert!(lobby.room_card().is_none(), "a room with a player and nobody on the keyboard is quiet");
    lobby.set_keyboard_players(Some("Joep".into()), false);
    let card = lobby.room_card().unwrap();
    assert_eq!(card.kicker, "Keyboard & mouse · Joep");
    assert!(card.hideable);
    lobby.hide_card();
    assert!(lobby.room_card().is_none());
    lobby.set_keyboard_players(Some("Joep & Sanne".into()), true);
    assert!(lobby.room_card().is_some(), "new keyboard players see it again");
}

#[test]
fn the_windows_hosts_keyboard_is_no_controller_on_the_table() {
    // The Windows host sends its keyboard as one more controller frame
    // (`local:keyboard`). Joep, 2026-12-04: keys jiggled a controller on the
    // table instead of the keyboard there.
    let frame = |token: &str, buttons: u32| serde_json::json!({"controller": token, "buttons": buttons, "axes": [0, 0, 0, 0, 0, 0]});
    let mut lobby = Lobby::new(options(), 0, 0).unwrap();
    lobby.controllers_changed(&[frame("local:keyboard", 0)]);
    lobby.controllers_changed(&[frame("local:keyboard", 8)]);
    assert_eq!(lobby.mood.pad_activity, 0.0, "a key jiggles no controller");
    let card = lobby.room_card().unwrap();
    assert_eq!(card.title, "Grab a controller", "the keyboard alone puts no controller on the table");

    // A real pad next to it: one controller on the table, and its buttons jiggle it.
    lobby.controllers_changed(&[frame("ordinal:0", 0), frame("local:keyboard", 0)]);
    assert_eq!(lobby.mood.pad_activity, 0.0);
    assert_eq!(lobby.room_card().unwrap().title, "Press A to join");
    lobby.controllers_changed(&[frame("ordinal:0", 8), frame("local:keyboard", 0)]);
    assert!(lobby.mood.pad_activity > 0.0, "the pad's Y jiggles the pads");
}

#[test]
fn on_the_ledge_under_the_join_sign_y_enters_a_room_code() {
    let party = json!({
        "players": [{"id": "p0", "name": "Sanne", "color": "#e36c76"}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}, "controller": "pad-a"}],
        "library": [], "playlist": {"entries": [], "current": null},
    });
    let (url, _to_lobby, _from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input() && l.world.player("p0").is_some());
    // From the floor under it: nothing (Y there is the doors' pickup).
    let x = game_room_sim::layout::stand_x(game_room_sim::layout::PLAQUE_CENTER[0]);
    for _ in 0..30 {
        if let Some(p) = lobby.world.player_mut("p0") { p.x = x; }
        tick(&mut lobby);
    }
    lobby.update(1.0 / 60.0);
    assert_ne!(lobby.prompt_active.get("visit"), Some(&true), "no code prompt from the floor");
    lobby.input("p0", 0, [0.0; 2]);
    lobby.input("p0", game_room_sim::world::BTN_X, [0.0; 2]);
    tick(&mut lobby);
    assert!(!lobby.visit.open, "X from the floor no longer opens it");
    lobby.input("p0", 0, [0.0; 2]);
    // On the ledge right under the JOIN sign.
    let ledge = game_room_sim::layout::JOIN_LEDGE;
    for _ in 0..30 {
        if let Some(p) = lobby.world.player_mut("p0") { p.x = game_room_sim::layout::PLAQUE_CENTER[0]; p.y = ledge.top; p.vy = 0.0; }
        tick(&mut lobby);
    }
    lobby.update(1.0 / 60.0);
    assert_eq!(lobby.prompt_active.get("visit"), Some(&true), "the code prompt shows");
    assert_eq!(lobby.prompts["visit"].items[0].0, "Y", "Y, as at every station");
    lobby.input("p0", 0, [0.0; 2]);
    lobby.input("p0", game_room_sim::world::BTN_Y, [0.0; 2]);
    tick(&mut lobby);
    assert!(lobby.visit.open, "Y opens the code field");
}

#[test]
fn a_game_that_would_not_start_is_said_in_the_room() {
    let mut lobby = Lobby::new(options(), 0, 0).unwrap();
    let mut party = lobby.host.party.clone();
    party["library"] = json!([{"id": "growing-guns", "title": "Growing Guns"}]);
    lobby.set_party(party.clone());
    assert!(lobby.load_error.is_none());
    // The desktop daemon's report.
    party["game_issues"] = json!([{"game": "growing-guns", "kind": "failed_to_start"}]);
    lobby.set_party(party.clone());
    assert_eq!(lobby.load_error.as_ref().map(|e| e.0.as_str()), Some("Growing Guns"));
    // The same report again says nothing new.
    lobby.load_error = None;
    lobby.set_party(party.clone());
    assert!(lobby.load_error.is_none());
    // A browser or Android host's report, with its reason.
    party["load_error"] = json!({"title": "Sideways", "error": "sideways: no WebGPU"});
    lobby.set_party(party.clone());
    assert_eq!(lobby.load_error.as_ref().map(|e| e.1.as_str()), Some("sideways: no WebGPU"));
    party["load_error"] = serde_json::Value::Null;
    lobby.set_party(party);
    assert!(lobby.load_error.is_none(), "it goes when the host clears it");
}

#[test]
fn the_pages_notice_is_a_card_under_the_controller_card_with_buttons() {
    use game_room::card::{Card, CardButton, Rim};
    let mut lobby = Lobby::new(options(), 0, 0).unwrap();
    for _ in 0..30 { lobby.update(1.0 / 60.0); }
    let size = [1920, 1080];
    let scale = game_room::hud::ui(size[1] as f32);
    let notice = Card { kicker: "Play with strangers".into(), title: "Sign in first".into(), line: "So everybody here knows who they talk to.".into(),
        hideable: false, hops: false, rim: Rim::Plain, glyph: None, busy: false,
        buttons: vec![CardButton { id: "b0".into(), label: "Sign in".into(), main: true }, CardButton { id: "b1".into(), label: "Not now".into(), main: false }] };
    lobby.notice = Some(notice.clone());
    let card = lobby.room_card().expect("the empty room's card");
    let above = game_room::card::layout(&card, size, scale).0;
    let r = game_room::card::notice_rect(&lobby, &notice, size, scale);
    assert!(r[1] >= above[1] + above[3], "under the controller card, never over it: {above:?} {r:?}");
    let buttons = game_room::card::button_rects(&notice, r, scale);
    assert_eq!(buttons.len(), 2);
    assert_eq!(buttons[0].1[1], buttons[1].1[1], "side by side");
    assert!(buttons[0].1[1] + buttons[0].1[3] <= r[1] + r[3], "along the bottom, inside the card");
    let _ = game_room::hud::draw(&lobby, size, 1.0);
    let b = buttons[1].1;
    app::Game::pointer(&mut lobby, app::Pointer { position: Some([b[0] + b[2] / 2.0, b[1] + b[3] / 2.0]), moved: true, pressed: true, ..Default::default() }, size);
    lobby.update(1.0 / 60.0);
    assert_eq!(lobby.notice_pressed, vec!["b1".to_string()], "a click goes back to the page");
}

/// Holding X at the jukebox fades from both in full to music only, and the
/// next hold back; without a track or on a host that can't, X does nothing.
#[test]
fn x_and_the_stick_at_the_jukebox_crossfade() {
    let party = json!({
        "players": [{"id": "p0", "name": "Sanne", "color": "#e36c76"}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}, "controller": "pad-a"}],
        "library": [], "playlist": {"entries": [], "current": null},
        "now_playing": {"title": "Song", "artist": "Band", "playing": true, "source": "Spotify"}, "game_volume": 100,
    });
    let (url, _to_lobby, from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input() && l.world.player("p0").is_some() && l.host.game_volume() == Some(100));
    let x = game_room_sim::layout::stand_x(game_room_sim::layout::JUKEBOX);
    let hold = |lobby: &mut Lobby, buttons: u32, x_axis: f32, ticks: u32| for _ in 0..ticks {
        if let Some(p) = lobby.world.player_mut("p0") { p.x = x; p.y = 0.0; p.grounded = true; }
        lobby.input("p0", buttons, [x_axis, 0.0]);
        tick(lobby);
        lobby.update(1.0 / 60.0);
    };
    let volumes = |from: &mpsc::Receiver<Value>| {
        std::thread::sleep(Duration::from_millis(300));
        from.try_iter().filter(|m| m["type"] == "set_game_volume").map(|m| m["volume"].as_u64().unwrap()).collect::<Vec<_>>()
    };
    for _ in 0..30 { if let Some(p) = lobby.world.player_mut("p0") { p.x = x; } tick(&mut lobby); }
    hold(&mut lobby, 0, 0.0, 2);
    assert_eq!(lobby.prompt_active.get("music"), Some(&true), "stands at the jukebox");
    assert!(lobby.prompts["music"].items.iter().any(|i| i.0 == "X"), "{:?}", lobby.prompts["music"].items);
    let x_down = game_room_sim::world::BTN_X;
    hold(&mut lobby, x_down, 0.0, 90);
    assert_eq!(volumes(&from_lobby), Vec::<u64>::new(), "X alone moves nothing");
    assert!(lobby.prompts["music"].items[0].1.starts_with("Music 50%"), "it shows the balance: {:?}", lobby.prompts["music"].items);
    hold(&mut lobby, x_down, -1.0, 60);
    let left = volumes(&from_lobby);
    assert!(left.len() > 5 && left.is_sorted_by(|a, b| a > b), "{left:?}");
    assert!((40..=60).contains(left.last().unwrap()), "half way after half the time: {left:?}");
    assert_eq!(lobby.world.player("p0").unwrap().vx, 0.0, "the player stands still");
    hold(&mut lobby, x_down, 0.0, 200);
    assert_eq!(volumes(&from_lobby), Vec::<u64>::new(), "the stick in the middle leaves it");
    assert_eq!(lobby.prompts["music"].items[0].0, "LS", "still shown while X is down");
    hold(&mut lobby, x_down, 1.0, 20);
    let right = volumes(&from_lobby);
    assert!(right.is_sorted_by(|a, b| a < b) && right.first() > left.last(), "right goes back: {right:?}");
    // X up with the stick still over: no walking off until it was centred.
    hold(&mut lobby, 0, -1.0, 20);
    assert_eq!(lobby.world.player("p0").unwrap().vx, 0.0, "stands until the stick is centred");
    assert_eq!(volumes(&from_lobby), Vec::<u64>::new(), "without X the stick moves nothing");
    hold(&mut lobby, 0, 0.0, 1);
    hold(&mut lobby, 0, -1.0, 5);
    let vx = lobby.world.player("p0").unwrap().vx;
    assert!(vx < 0.0, "then it walks again: {vx}");
    hold(&mut lobby, 0, 0.0, 60);
    hold(&mut lobby, x_down | game_room_sim::world::BTN_LEFT, 0.0, 240);
    assert_eq!(volumes(&from_lobby).last(), Some(&0), "stops at music only");
}

/// Joep, 24 December 2026: Y at the couch takes a break; the character stays.
#[test]
fn y_at_the_couch_takes_a_break_and_y_comes_back() {
    let party = |on_break: Value, pad: Value| json!({
        "players": [{"id": "p0", "name": "Joep", "color": "#e36c76", "skin_color": "#f5e9be", "couch": 0}, {"id": "p1", "name": "Ada", "color": "#38d6ff", "skin_color": "#f5e9be", "couch": 1}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}, "controller": pad}, {"index": 1, "occupant": {"kind": "local", "player_id": "p1"}, "controller": "pad-b"}],
        "library": [{"id": "duel", "title": "Duel", "color": "#38d6ff", "min_players": 2}], "playlist": {"entries": [], "current": null}, "on_break": on_break,
    });
    let (url, to_lobby, from_lobby) = fake_host(party(json!([]), json!("pad-a")));
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input() && l.world.player("p0").is_some());
    let press = |lobby: &mut Lobby, buttons: u32, axis: i32| {
        for b in [0, buttons, 0] {
            lobby.controllers_changed(&[json!({"controller": "pad-a", "axes": [axis, 0, 0, 0, 0, 0], "buttons": b})]);
            for _ in 0..3 { tick(lobby); lobby.update(1.0 / 60.0); }
        }
    };
    let breaks = |from: &mpsc::Receiver<Value>| { std::thread::sleep(Duration::from_millis(80)); from.try_iter().filter(|m| m["type"] == "set_break").collect::<Vec<_>>() };
    let snapshot = |lobby: &mut Lobby, party: Value| {
        let want = party["on_break"].as_array().unwrap().len();
        to_lobby.send(json!({"type": "party_state", "party": party})).unwrap();
        run_until(lobby, |l| l.host.on_break().len() == want);
    };
    let p = lobby.world.player_mut("p0").unwrap();
    (p.x, p.y) = (game_room_sim::layout::stand_x(6.4), 0.0);
    for _ in 0..60 { tick(&mut lobby); lobby.update(1.0 / 60.0); }
    assert_eq!(lobby.prompts["couch"].items[0].1, "Take a break");
    press(&mut lobby, game_room_sim::world::BTN_Y, 0);
    assert_eq!(breaks(&from_lobby), vec![json!({"type": "set_break", "player_id": "p0", "on": true})]);
    assert_eq!(lobby.host.human_count(), 2);

    // The host agrees, and the pad switches itself off meanwhile.
    snapshot(&mut lobby, party(json!(["p0"]), Value::Null));
    for _ in 0..(60 * 40) { lobby.update(1.0 / 60.0); }
    tick(&mut lobby);
    let p = lobby.world.player("p0").expect("still in the room");
    assert!(p.sitting.is_some() && !p.sleeping);
    assert!(from_lobby.try_iter().all(|m| m["type"] != "leave_party"), "a break is no leaving");
    assert_eq!(lobby.host.human_count(), 1, "games count without them");
    assert!(!lobby.host.shortfall(&json!({"min_players": 2})).is_empty());

    // The stick doesn't walk them off; Y gets up.
    snapshot(&mut lobby, party(json!([]), json!("pad-a")));
    snapshot(&mut lobby, party(json!(["p0"]), json!("pad-a")));
    press(&mut lobby, 0, 32000);
    assert_eq!(lobby.world.player("p0").unwrap().y, game_room_sim::layout::COUCH_SPOTS[1].1);
    press(&mut lobby, game_room_sim::world::BTN_Y, 0);
    assert_eq!(breaks(&from_lobby).last(), Some(&json!({"type": "set_break", "player_id": "p0", "on": false})));
    snapshot(&mut lobby, party(json!([]), json!("pad-a")));
    for _ in 0..60 { tick(&mut lobby); }
    let p = lobby.world.player("p0").unwrap();
    assert!(p.sitting.is_none() && p.grounded && p.y > 0.5, "stands on the couch: {}", p.y);
    // The Start menu has it too, for wherever you stand.
    assert!(lobby.menu_items("p0").iter().any(|i| i.label == "Take a break"));
}

/// Nobody holds a controller: a player on a phone is in the room, walks to
/// the couch and sits; their page's stick gets them up and walks them.
#[test]
fn a_player_on_a_phone_alone_sits_down_and_walks_with_their_page() {
    let party = json!({
        "players": [{"id": "p0", "name": "Mara", "color": "#e36c76", "skin_color": "#f5e9be", "couch": 0}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}}],
        "phones": ["p0"],
        "library": [{"id": "goose-trail", "title": "Goose Trail", "color": "#38d6ff"}],
        "playlist": {"entries": [{"game": "goose-trail", "title": "Goose Trail"}], "current": null},
    });
    let (url, to_lobby, from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.world.player("p0").is_some() && l.accepts_input());
    let mut ticks = 0;
    while lobby.world.player("p0").unwrap().sitting.is_none() {
        tick(&mut lobby);
        ticks += 1;
        assert!(ticks < 60 * 30, "walks to the couch by themselves");
    }

    let page = |data: Value| json!({"type": "companion_message", "game": "game-room", "player_id": "p0", "data": data});
    to_lobby.send(json!({"type": "companion_presence", "player_id": "p0", "connected": true})).unwrap();
    let heard = |lobby: &mut Lobby, what: &dyn Fn(&Value) -> bool| {
        let mut last = Value::Null;
        for _ in 0..2000 {
            lobby.update(1.0 / 60.0);
            tick(lobby);
            while let Ok(m) = from_lobby.try_recv() {
                if m["type"] == "companion_message" { assert_eq!(m["player_id"], "p0"); last = m["data"].clone(); }
            }
            if what(&last) { return last; }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the page heard only {last}");
    };
    heard(&mut lobby, &|v| v["a"] == "Get up");

    // A push of the stick: up, and to the right for as long as it is held.
    to_lobby.send(page(json!({"b": 0, "x": 1.0, "y": 0.0}))).unwrap();
    heard(&mut lobby, &|v| v["use"] == "Punch");
    let from = lobby.world.player("p0").unwrap().x;
    for _ in 0..30 { tick(&mut lobby); }
    let to = lobby.world.player("p0").unwrap().x;
    assert!(to > from + 0.5, "the stick walks them: {from} to {to}");

    // A press jumps, once.
    to_lobby.send(page(json!({"b": 1, "x": 0, "y": 0}))).unwrap();
    run_until(&mut lobby, |l| { tick(l); let p = l.world.player("p0").unwrap(); p.held == 1 && !p.grounded });
    to_lobby.send(page(json!({"b": 0, "x": 0, "y": 0}))).unwrap();

    // Left alone they sit down again, once the page let go of the button.
    run_until(&mut lobby, |l| { tick(l); l.world.player("p0").unwrap().held == 0 });
    let mut ticks = 0;
    while lobby.world.player("p0").unwrap().sitting.is_none() {
        lobby.update(1.0 / 60.0);
        tick(&mut lobby);
        ticks += 1;
        let p = lobby.world.player("p0").unwrap();
        assert!(ticks < 60 * 60, "still not back on the couch, at {}, {}", p.x, p.y);
    }
    assert!(ticks > 60 * 15, "not while they may still be looking at the room");
}

/// Nobody there: the room goes dark and is not drawn, but still hears the
/// host. The press that wakes it does nothing else, and the next one counts.
#[test]
fn the_press_that_wakes_a_dark_room_only_wakes_it() {
    let party = json!({
        "players": [{"id": "p0", "name": "Joep", "color": "#e36c76", "skin_color": "#f5e9be", "couch": 0}],
        "seats": [{"index": 0, "occupant": {"kind": "local", "player_id": "p0"}, "controller": "pad-a"}],
        "library": [{"id": "spaceracer", "title": "Space Racer", "color": "#38d6ff"}],
        "playlist": {"entries": [{"game": "spaceracer", "title": "Space Racer"}], "current": null},
    });
    let (url, to_lobby, from_lobby) = fake_host(party);
    let config = splitscreen_club::lobby::Config { url, lobby_id: "game-room".into(), token: "secret".into(), links_base: String::new() };
    let mut lobby = Lobby::connect_with(options(), config).unwrap();
    run_until(&mut lobby, |l| l.accepts_input() && l.world.player("p0").is_some());
    for _ in 0..60 { tick(&mut lobby); }
    let press = |b: u32| json!({"type": "controller_frame", "controllers": [{"controller": "pad-a", "buttons": b, "axes": [0, 0, 0, 0, 0, 0]}]});
    let start = |m: &Value| m["type"] == "next" || m["type"] == "play_next";
    lobby.world.player_mut("p0").unwrap().x = 0.0;
    to_lobby.send(press(0)).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    lobby.update(1.0 / 60.0);
    lobby.go_dark();
    // Y at the TV starts the next game, but this one lights the room.
    to_lobby.send(press(8)).unwrap();
    run_until(&mut lobby, |l| !l.is_dark());
    for _ in 0..10 { tick(&mut lobby); lobby.update(1.0 / 60.0); }
    std::thread::sleep(Duration::from_millis(100));
    assert!(!from_lobby.try_iter().any(|m| start(&m)), "the wake press started a game");
    to_lobby.send(press(0)).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    lobby.update(1.0 / 60.0);
    to_lobby.send(press(8)).unwrap();
    let mut started = false;
    run_until(&mut lobby, |_| { started |= from_lobby.try_iter().any(|m| start(&m)); started });
}
