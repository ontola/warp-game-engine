//! Donut Patrol's mission shots: who watches, what they pause, how a seat
//! skips, and that the takedown is filmed before the wagon leaves.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn tick(game: &mut LuaGame, count: usize) {
    for _ in 0..count {
        game.tick(&[Controls::default(); 2]);
    }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn eval(game: &mut LuaGame, script: &str) {
    game.luau(script).unwrap_or_else(|e| panic!("{script}\n{e}"));
}

fn bank_run() -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let options = Overrides { players: Some(2), fresh: true, ..Default::default() };
    let mut game = LuaGame::load(&dir, &options, None).unwrap();
    game.echo = false;
    tick(&mut game, 3);
    for key in [Buttons::NORTH, Buttons::SOUTH] {
        game.tick(&[Controls { pressed: Buttons(key), ..Default::default() }, Controls::default()]);
    }
    eval(&mut game, r#"
        assert(state.job.shift=="bank" and state.job.chase)
        for id=1,2 do
            local r=assert(state.director[id],"seat "..id.." watches the case open")
            assert(r.spec.name=="bank" and r.total>6)
        end
        draw()
    "#);
    game
}

#[test]
fn the_case_opens_on_film_and_each_seat_skips_on_its_own() {
    let mut game = bank_run();
    eval(&mut game, "state.before=state.fleet.players[1].pos");
    // Walking is paused while the shot plays.
    for _ in 0..30 {
        game.tick(&[Controls { mv: [0.0, 1.0], ..Default::default() }, Controls::default()]);
    }
    eval(&mut game, r#"
        assert(vector.magnitude(state.fleet.players[1].pos-state.before)<.05,"controls rest during the shot")
        local cam=camera.get(1)
        assert(cam.f_stop>0 and cam.film==36,"the shot opens a lens")
    "#);
    // The partner skips; Frank keeps watching.
    game.tick(&[Controls::default(), Controls { pressed: Buttons(Buttons::NORTH), ..Default::default() }]);
    tick(&mut game, 60);
    eval(&mut game, r#"
        assert(state.director[1] and not state.director[2])
        assert(camera.get(2).f_stop==0,"a skipped seat closes its lens")
    "#);
    tick(&mut game, 60 * 8);
    eval(&mut game, r#"assert(not state.director[1] and camera.get(1).f_stop==0); draw()"#);
}

#[test]
fn the_takedown_is_filmed_before_the_case_closes() {
    let mut game = bank_run();
    tick(&mut game, 60 * 8);
    eval(&mut game, r#"
        local c=state.job.chase
        local car=state.fleet.vehicles[c.target]
        state.wagon=c.target
        car.escape.running,car.escape.stop=true,true
    "#);
    tick(&mut game, 2);
    eval(&mut game, r#"
        local r=assert(state.director[1])
        assert(r.spec.name=="takedown" and state.job.closing>0)
    "#);
    tick(&mut game, 60 * 3);
    eval(&mut game, r#"
        assert(state.job.shift=="bank" and state.fleet.vehicles[state.wagon],"the wagon stays while it is filmed")
    "#);
    tick(&mut game, 60 * 4);
    eval(&mut game, r#"
        local j=state.job
        assert(j.nextCase=="air" and not j.chase and not state.fleet.vehicles[state.wagon])
        assert(not state.director[1])
    "#);
}

#[test]
fn cutscenes_off_keeps_straight_play() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let options = Overrides { players: Some(1), fresh: true, ..Default::default() };
    let mut game = LuaGame::load(&dir, &options, None).unwrap();
    game.echo = false;
    eval(&mut game, "state.cutscenes=false");
    game.tick(&[Controls::default()]);
    for key in [Buttons::NORTH, Buttons::SOUTH] {
        game.tick(&[Controls { pressed: Buttons(key), ..Default::default() }]);
    }
    eval(&mut game, r#"assert(state.job.shift=="bank" and next(state.director or {})==nil)"#);
}

#[test]
fn the_robber_makes_the_car_and_the_crew_gives_up_on_foot() {
    let mut game = bank_run();
    eval(&mut game, r#"
        local c=state.job.chase
        state.wagon=c.target
        assert(c.partner and c.bag,"a robber leaves the bank with the bag")
        assert(not state.waypoint,"no floating marker in the film")
    "#);
    tick(&mut game, 60 * 5);
    eval(&mut game, r#"
        local c=state.job.chase
        assert(c.partner.rideId and not c.bag,"the robber boarded")
        assert(vector.magnitude(state.fleet.vehicles[c.target].pos-c.partner.pos)<4)
    "#);
    tick(&mut game, 60 * 4);
    eval(&mut game, r#"
        local c=state.job.chase
        assert(state.waypoint and not c.caught)
        assert(not state.fleet.vehicles[c.target].escape.running,"the wagon lies low until a unit rolls out")
        state.fleet.vehicles[c.target].escape.stop=true
    "#);
    tick(&mut game, 60 * 4);
    eval(&mut game, r#"
        local people=state.fleet.drivers.people
        for _,key in {tostring(state.wagon),"loot"} do
            assert(people[key].pose=="raise" and not people[key].rideId,key.." surrenders on foot")
        end
    "#);
    tick(&mut game, 60 * 4);
    eval(&mut game, r#"
        assert(not state.job.chase and not state.fleet.drivers.people.loot)
    "#);
}

fn fresh_start(players: usize) -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let options = Overrides { players: Some(players), fresh: true, ..Default::default() };
    let mut game = LuaGame::load(&dir, &options, None).unwrap();
    game.echo = false;
    game
}

#[test]
fn a_solo_start_suggests_a_partner_once_without_holding_up_play() {
    let mut game = fresh_start(1);
    tick(&mut game, 60);
    eval(&mut game, r#"
        assert(game.title()=="Collateral Damage")
        assert(state.partnerTip and not state.partnerTip.hidden,"alone at the start: the card shows")
        draw()
    "#);
    // The case board opens at once, and the card waits behind it.
    game.tick(&[Controls { pressed: Buttons(Buttons::NORTH), ..Default::default() }]);
    tick(&mut game, 2);
    eval(&mut game, r#"
        assert(state.storyBoard.owner==1 and state.partnerTip.hidden)
        state.left=state.partnerTip.left
        draw()
    "#);
    tick(&mut game, 60);
    eval(&mut game, r#"
        assert(state.partnerTip.left==state.left,"time only runs while the card can be read")
        state.storyBoard.owner=nil
    "#);
    tick(&mut game, 60 * 9);
    eval(&mut game, r#"assert(state.partnerTip==nil,"the card leaves by itself"); draw()"#);
}

#[test]
fn a_crew_gets_no_partner_card() {
    let mut game = fresh_start(2);
    tick(&mut game, 2);
    eval(&mut game, "assert(state.partnerTip==nil)");
}
