//! A confirmed defeat must reach the same dispatch as a normal stop, exactly once.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn tick(game: &mut LuaGame, key: u32) {
    game.tick(&[
        Controls {
            pressed: Buttons(key),
            ..Default::default()
        },
        Controls::default(),
    ]);
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn patrol() -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let options = Overrides {
        players: Some(2),
        fresh: true,
        ..Default::default()
    };
    let mut game = LuaGame::load(&dir, &options, None).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    for _ in 0..3 {
        tick(&mut game, 0);
    }
    game
}

fn eval(game: &mut LuaGame, script: &str) {
    game.luau(script)
        .unwrap_or_else(|e| panic!("{script}\n{e}"));
}

#[test]
fn a_witness_reports_the_civilian_but_the_same_hit_on_a_suspect_earns_a_bonus() {
    for suspect in [true, false] {
        let mut game = patrol();
        eval(&mut game, r#"
            local seat,pop=state.fleet.players[1],state.population
            world.place(seat.body,vector.create(0,55.85,7))
            seat.view,seat.pitch=0,0
            local function place(id,x)
                local c=pop.street[id]
                c.offense,c.path,c.delta,c.action,c.night=nil,nil,nil,"idle",true
                c.pos,c.yaw=vector.create(x,55,0),-math.pi/2
                c.nextPos,c.nextYaw=c.pos,c.yaw
                return c
            end
            state.target=place(5,0)
            state.witness=place(6,14)
            state.before=state.job.cash
            pop.selectionIn=0
        "#);
        if suspect {
            eval(&mut game, "state.target.offense='Bike thief'; state.marked=true");
        }
        tick(&mut game, 0);
        tick(&mut game, Buttons::RIGHT_TRIGGER);
        eval(&mut game, r#"
            local p,j=state.fleet.players[1],state.job
            assert(state.target.dead and not state.witness.dead)
            assert(not state.fleet.players[2].callAt and not j.wanted)
            if state.marked then
                assert(not p.callAt and p.pending==0 and j.cash==state.before+250)
                assert(j.patrolArrests==1 and j.ledger.solved==1)
            else
                assert(p.callAt and p.pending==1 and j.cash==state.before)
                assert(j.patrolArrests==0 and j.ledger.solved==0)
            end
        "#);
    }
}

// Keep the incident above the intersection so no random passer-by or other
// vehicle can be involved. The second player gets the real fire attribution.
fn resolve(game: &mut LuaGame) {
    eval(
        game,
        r#"
        local car=state.testCar
        local height=if state.target.trafficCar then 65+20*state.job.ledger.calls else 40
        assert(vehicles.relocate(car.native,vector.create(0,height,0),0))
        car.active,car.fireOwner,car.burnRemaining=true,2,.001
        state.target.nextExit=game.time()+1
        state.before=state.job.cash
    "#,
    );
    tick(game, 0);
    eval(
        game,
        r#"
        local job=state.job
        assert(state.target.dead and not state.target.rideId)
        assert(not job.wanted and not job.review)
        local p=state.fleet.players[2]
        assert(p.pending==0 and not p.callAt and not p.dispatchAt)
        assert(job.cash==state.before+250 and job.ledger.busts==0)
        assert(string.find(job.success[1].label,"+$250 BONUS",1,true))
    "#,
    );
    tick(game, 0);
    eval(game, "assert(state.job.cash==state.before+250)");
}

#[test]
fn each_getaway_driver_is_a_real_occupant_and_finishes_the_case_once() {
    let mut game = patrol();
    tick(&mut game, Buttons::NORTH);
    tick(&mut game, Buttons::SOUTH);
    for (count, next) in [(1, "air"), (2, "beat")] {
        eval(
            &mut game,
            r#"
            local f,c=state.fleet,assert(state.job.chase)
            state.testCar=f.vehicles[c.target]
            state.target=assert(c.suspect)
            assert(f.drivers.people[tostring(c.target)]==state.target)
            assert(state.testCar.storyDriver==state.target.actor and state.target.rideId==c.target)
        "#,
        );
        resolve(&mut game);
        eval(
            &mut game,
            &format!(
                r#"
            local j,f=state.job,state.fleet
            assert(not j.chase and j.nextCase=="{next}" and j.completed=={count})
            assert(j.ledger.solved=={count} and j.ledger.calls==0)
            assert(not f.drivers.people[tostring(state.testCar.index)] and not f.vehicles[state.testCar.index])
            j.pause=.001
        "#
            ),
        );
        tick(&mut game, 0);
    }
}

#[test]
fn active_dispatch_credits_the_person_after_the_seat_or_scene_is_released() {
    let mut game = patrol();
    for (count, index) in [2, 7, 9, 3].into_iter().enumerate() {
        eval(
            &mut game,
            &format!("state.job.nextCall,state.job.callIndex=0,{index}"),
        );
        tick(&mut game, 0);
        eval(
            &mut game,
            r#"
            local f,e=state.fleet,assert(state.job.call)
            state.event=e
            if e.suspect then
                assert(e.kind=="graffiti")
                state.target=e.suspect
                e.suspect.pos=vector.create(3,40,0)
                state.population.selectionIn=0
                state.testCar=f.vehicles[2]
            else
                state.testCar=e.car
                state.target=assert(e.driver)
                assert(e.driver.rideId==e.car.index)
            end
        "#,
        );
        resolve(&mut game);
        eval(
            &mut game,
            &format!(
                r#"
            local j,e=state.job,state.event
            assert(not j.call and j.ledger.calls=={0} and j.ledger.solved=={0})
            if e.suspect then
                assert(e.suspect.offense==e.old and not e.suspect.streetScene and #e.props==0)
            end
        "#,
                count + 1
            ),
        );
    }
}
