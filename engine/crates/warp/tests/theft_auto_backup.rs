//! A downed officer releases the arrest, then a different unit takes over.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn tick(game: &mut LuaGame, count: usize) {
    for _ in 0..count {
        game.tick(&[Controls::default()]);
    }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

#[test]
fn officer_down_cancels_the_grab_and_dispatches_a_fresh_unit_after_a_pause() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let options = Overrides { players: Some(1), fresh: true, ..Default::default() };
    let mut game = LuaGame::load(&dir, &options, None).unwrap();
    game.echo = false;
    tick(&mut game, 3);
    game.luau(r#"
        local p=state.fleet.players[1]
        world.place(p.body,vector.create(7.30,.98,11))
    "#).unwrap();
    tick(&mut game, 4);
    game.luau("local p=state.fleet.players[1]; p.pending=1; p.dispatchAt=game.time()").unwrap();
    for _ in 0..1400 {
        tick(&mut game, 1);
        if game.luau("local u=state.fleet.internalAffairs; return u and (u.grab or 0)>0").unwrap() == "true" {
            break;
        }
    }
    game.luau(r#"
        local f=state.fleet
        local u,p=f.internalAffairs,f.players[1]
        assert(u and u.grab>0 and not state.job.custody)
        local delta=u.cop.feet-p.pos
        p.view,p.pitch=math.atan2(-delta.x,-delta.z),0
        state.firstCop,state.walker,state.cruiser=u.cop.actor,u.body,f.vehicles[u.index].body
    "#).unwrap();
    game.tick(&[Controls {
        pressed: Buttons(Buttons::RIGHT_TRIGGER),
        held: Buttons(Buttons::RIGHT_TRIGGER),
        ..Default::default()
    }]);
    assert!(game.errors().is_empty(), "{:?}", game.errors());
    game.luau(r#"
        local f=state.fleet
        assert(not f.internalAffairs and not state.job.custody and state.job.wanted==1)
        assert(not world.exists(state.walker) and world.exists(state.cruiser))
        assert(state.population.corpses[state.firstCop].person.dead)
        assert(f.backupAt>game.time()+5)
    "#).unwrap();
    tick(&mut game, 300);
    game.luau("assert(not state.fleet.internalAffairs and not state.job.review)").unwrap();
    tick(&mut game, 75);
    game.luau(r#"
        local f=state.fleet
        local u=f.internalAffairs
        assert(u and u.id==1 and u.cop.actor~=state.firstCop and not f.backupAt)
        assert(not state.population.corpses[state.firstCop] and not world.exists(state.cruiser))
        assert(f.vehicles[u.index].storyDriver==u.cop.actor and not state.job.review)
    "#).unwrap();
}
