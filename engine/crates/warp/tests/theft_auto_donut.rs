//! A seated officer can eat while a second player walks through the same room.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn run(game: &mut LuaGame, ticks: usize, first: Controls, partner: Controls) {
    for _ in 0..ticks {
        game.tick(&[first, partner]);
    }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

#[test]
fn officer_eats_at_the_table_then_walks_away() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let options = Overrides { players: Some(2), fresh: true, ..Default::default() };
    let mut game = LuaGame::load(&dir, &options, None).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    let idle = Controls::default();
    run(&mut game, 3, idle, idle);
    game.core().views = vec![[0., 0., 640., 720.], [640., 0., 640., 720.]];
    game.luau(r#"
        state.job.review=1
        state.job.intro={review=1,status="complete"}
        state.otherStart=state.fleet.players[2].pos
    "#).unwrap();
    run(&mut game, 1, idle, idle);
    let walk = Controls { mv: [0., 1.], ..idle };
    let distracted = Controls { held: Buttons(Buttons::LEFT_SHOULDER), ..walk };
    run(&mut game, 36, distracted, Controls { mv: [0., -1.], ..idle });
    game.luau(r#"
        local shop=state.city.donutShop
        local p=state.fleet.players[1]
        assert(p.building==shop.room and p.pos==shop.seat and not p.weaponWheelOpen)
        assert(vector.magnitude(state.fleet.players[2].pos-state.otherStart)>1)
        assert(world.get(state.city.buildings[shop.room].donutCounter).visible)
        local function surface(z)
            local hit=world.raycast(p.pos+vector.create(0,1.3,z),vector.create(0,-1,0),1.2,{tag="city"})
            return 1.3-assert(hit).distance
        end
        assert(math.abs(surface(0)-.535)<.01 and math.abs(surface(.89)-.787)<.01)
        local actor=state.population.avatars[1]
        local hips=humans.joint(actor,"hips")
        assert(hips.y-p.pos.y>.55 and hips.y-p.pos.y<.8)
        assert(humans.joint(actor,"knee_r").z-hips.z>.25)
        state.hip=hips
        state.pastry=state.population.caps[1].snack.root
        state.startHeight=world.get(state.pastry).pos.y
        draw()
    "#).unwrap();
    run(&mut game, 60, idle, idle);
    game.luau(r#"
        local actor=state.population.avatars[1]
        local snack=world.get(state.pastry)
        local wrists=(humans.joint(actor,"hand_r")+humans.joint(actor,"hand_l"))*.5
        assert(vector.magnitude(humans.joint(actor,"hips")-state.hip)<.01)
        assert(snack.pos.y>state.startHeight+.12 and vector.magnitude(snack.pos-wrists)<.07)
        assert(vector.magnitude(snack.pos-humans.head(actor))<.30)
        local x,y,w,h=hud.view(1)
        local u,v=hud.project(snack.pos,1)
        assert(u>x and u<x+w and v>y and v<y+h)
    "#).unwrap();
    run(&mut game, 48, idle, idle);
    game.luau("assert(world.get(state.pastry).size.x<.12)").unwrap();
    run(&mut game, 49, idle, idle);
    game.luau("assert(not world.exists(state.pastry) and state.fleet.players[1].seatedPos)").unwrap();
    run(&mut game, 72, idle, idle);
    game.luau(r#"
        local p=state.fleet.players[1]
        assert(not p.donutBreak and not p.seatedPos and not state.job.review)
        assert(state.job.ledger.donuts==1 and state.job.shift=="beat")
        assert(humans.joint(state.population.avatars[1],"hips").y-p.pos.y>.84)
        state.aisle=p.pos
    "#).unwrap();
    run(&mut game, 36, walk, idle);
    game.luau("assert(vector.magnitude(state.fleet.players[1].pos-state.aisle)>1)").unwrap();
}
