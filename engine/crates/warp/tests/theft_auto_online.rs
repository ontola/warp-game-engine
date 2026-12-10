//! Warp Theft Auto with a second couch online (loopback, no GPU): the
//! follower sees every Warp Human, gets into the host's car and flies.
use app::{Buttons, Controls, Game};
use std::path::PathBuf;
use warp::{api::HudItem, LuaGame, Overrides};

fn wta() -> LuaGame {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut g = LuaGame::load(&dir, &Overrides { seed: Some(1948), players: Some(1), ..Default::default() }, None).unwrap();
    g.echo = false;
    g
}

struct Pair { host: LuaGame, follower: LuaGame }

impl Pair {
    fn step(&mut self, hc: Controls, fc: Controls, ticks: usize) {
        for _ in 0..ticks {
            self.host.tick(&vec![hc; self.host.local_players()]);
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.follower.tick(&vec![fc; self.follower.local_players()]);
        }
    }

    fn ask(&mut self, code: &str) -> String { self.host.luau(code).unwrap() }

    /// Step until the host's `code` returns true.
    fn until(&mut self, code: &str, ticks: usize) -> bool {
        for _ in 0..ticks {
            if self.ask(code) == "true" { return true; }
            self.step(Controls::default(), Controls::default(), 1);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        false
    }

    /// Put `player` around the vehicle until the host's `near` holds, then press F / Y.
    fn board(&mut self, player: u32, vehicle: &str, near: &str, seated: &str) {
        let press = Controls { pressed: Buttons(Buttons::NORTH), ..Default::default() };
        let mut found = false;
        for k in 0..32 {
            let a = k as f32 * std::f32::consts::TAU / 32.0;
            self.ask(&format!("world.place(state.fleet.players[{player}].body,{vehicle}.pos+vector.create({},.85,{}))", 3.0 * a.cos(), 3.0 * a.sin()));
            self.step(Controls::default(), Controls::default(), 2);
            if self.ask(&format!("return {near}")) == "true" { found = true; break; }
        }
        assert!(found, "player {player} never stood by {vehicle}");
        let (h, f) = if player == 1 { (press, Controls::default()) } else { (Controls::default(), press) };
        self.step(h, f, 1);
        assert!(self.until(&format!("return {seated}"), 120), "player {player} did not board {vehicle}: {}", self.ask(&format!("return state.fleet.players[{player}].mode")));
    }

    fn texts(&self) -> Vec<(String, [f32; 2])> {
        self.follower.online_hud().into_iter().filter_map(|h| if let HudItem::Text { text, pos, .. } = h { Some((text, pos)) } else { None }).collect()
    }

    /// Let the follower catch up with the host's last frames.
    fn settle(&mut self) {
        self.step(Controls::default(), Controls::default(), 4);
        for _ in 0..20 { std::thread::sleep(std::time::Duration::from_millis(5)); self.follower.tick(&[Controls::default()]); }
    }
}

#[test]
fn second_couch_sees_the_people_rides_along_and_mans_the_apache_gun() {
    let (mut host, mut follower) = (wta(), wta());
    let ticket = host.host_online(true).unwrap();
    follower.follow_online(&ticket, true, [1280, 720]).unwrap();
    let mut p = Pair { host, follower };
    for _ in 0..400 {
        p.step(Controls::default(), Controls::default(), 1);
        if p.host.core().roster.iter().any(|q| q.remote.is_some()) { break; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(p.until("return state.fleet.players[2] ~= nil", 200), "the second couch never joined");
    p.step(Controls::default(), Controls::default(), 60);
    p.settle();

    // Every Warp Human (both players, drivers, pedestrians) shows on the follower where the host has it.
    {
        let (h, f) = (p.host.core(), p.follower.core());
        assert!(h.humans.people.len() >= 2, "the host has {} people", h.humans.people.len());
        for (id, person) in &h.humans.people {
            let mirrored = f.humans.people.get(id).unwrap_or_else(|| panic!("the follower lacks person {id}"));
            assert!(person.pos.distance(mirrored.pos) < 0.5, "person {id} at {} on the host, {} on the follower", person.pos, mirrored.pos);
        }
        assert_eq!(f.humans.people.len(), h.humans.people.len(), "the follower has people the host lacks");
    }

    // The host drives the sedan; the follower takes its passenger seat.
    p.ask("for _,v in state.fleet.vehicles do if v.kind=='car' and not v.driverActor then state.testCar=v break end end");
    p.ask("for _,v in state.fleet.vehicles do if v.kind=='helicopter' then state.testHeli=v break end end");
    p.board(1, "state.testCar", "state.fleet.players[1].nearby == 'car' and not state.fleet.players[1].nearbyPassenger", "state.fleet.players[1].mode == 'drive'");
    p.board(2, "state.testCar", "state.fleet.players[2].nearbyPassenger == true", "state.fleet.players[2].mode == 'ride'");

    // Both get out; the host flies the Apache and the follower mans its gun.
    let press = Controls { pressed: Buttons(Buttons::NORTH), ..Default::default() };
    p.step(press, press, 1);
    assert!(p.until("return state.fleet.players[1].mode == 'walk' and state.fleet.players[2].mode == 'walk'", 120));
    p.board(1, "state.testHeli", "state.fleet.players[1].nearby == 'helicopter'", "state.fleet.players[1].flightRole == 'pilot'");
    p.board(2, "state.testHeli", "state.fleet.players[2].nearbyGunner == true", "state.fleet.players[2].flightRole == 'gunner'");
    p.step(Controls::default(), Controls::default(), 20);
    p.settle();
    let texts = p.texts();
    assert!(texts.iter().any(|(t, _)| t.contains("30 MM CANNON")), "the follower's HUD lacks the gunner's sight: {texts:?}");
    assert!(!texts.iter().any(|(t, _)| t.contains("PILOT")), "the host's pilot HUD leaked onto the follower: {texts:?}");
    // The gunner's sight is centred on the follower's screen.
    let boxes: Vec<[f32; 4]> = p.follower.online_hud().into_iter().filter_map(|h| if let HudItem::Box { rect, .. } = h { Some(rect) } else { None }).collect();
    assert!(boxes.iter().any(|r| (r[0] - 640.0).abs() < 2.0 && r[1] < 360.0 && r[1] + r[3] > 300.0), "no sight line above the centre");
    assert!(p.host.errors().is_empty() && p.follower.errors().is_empty(), "host {:?} follower {:?}", p.host.errors(), p.follower.errors());
}
