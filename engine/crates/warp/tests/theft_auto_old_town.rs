//! Walk through the Old Town gate and every doorway, then fly over the lane.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn eval(game: &mut LuaGame, code: &str) {
    game.luau(code).unwrap_or_else(|e| panic!("{code}\n{e}"));
}

fn run(game: &mut LuaGame, ticks: usize, input: &[Controls]) {
    for _ in 0..ticks {
        game.tick(input);
    }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn city(players: usize, seed: u64) -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(
        &dir,
        &Overrides {
            players: Some(players),
            seed: Some(seed),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    game.echo = false;
    run(&mut game, 6, &vec![Controls::default(); players]);
    eval(
        &mut game,
        r#"
        local t=state.city.oldTown
        assert(t.x==28 and t.z==84 and #t.houses==6 and state.interiors.count==0)
        state.testDoors={}
        for _,lot in t.houses do
            local i=2*(lot.index-1)+(if lot.side<0 then 1 else 2)
            if lot.index==1 then assert(state.city.buildings[lot.id].door==lot.door)
            else assert(t.rooms[lot.id]==lot) end
            state.testDoors[i]=lot
        end
    "#,
    );
    game
}

#[test]
fn enter_both_hotels_then_four_lane_doors_at_once_without_new_meshes() {
    let idle = Controls::default();
    let ahead = Controls {
        mv: [0., 1.],
        ..idle
    };
    let west = Controls {
        mv: [-1., 0.],
        ..idle
    };
    let east = Controls {
        mv: [1., 0.],
        ..idle
    };
    for seed in [1948, 925] {
        let mut game = city(4, seed);
        let warmed = game.core().world.scene.meshes.len();
        for (first, count, input) in [
            (1, 2, [ahead, ahead, idle, idle]),
            (3, 4, [west, east, west, east]),
        ] {
            eval(
                &mut game,
                &format!(
                    r#"
                state.visit={{}}
                for i=1,{count} do
                    local lot,p=state.testDoors[{first}+i-1],state.fleet.players[i]
                    local dx,dz=0,1.8
                    if lot.index~=1 then dx,dz=-lot.side*1.8,0 end
                    state.visit[i]={{lot=lot,start=p.pos}}
                    p.view,p.walk.vel=0,vector.zero
                    world.place(p.body,lot.door+vector.create(dx,.85,dz))
                end
            "#
                ),
            );
            run(&mut game, 4, &[idle; 4]);
            eval(
                &mut game,
                "for i in state.visit do assert(not state.fleet.players[i].building) end",
            );
            run(&mut game, 50, &input);
            eval(
                &mut game,
                r#"
                local s=state.interiors
                assert(s.count==#state.visit,tostring(s.count))
                state.pieces={}
                for i,visit in state.visit do
                    local lot,p=visit.lot,state.fleet.players[i]
                    assert(p.building==lot.id and p.walk.grounded,"door "..lot.id.." "..tostring(p.pos))
                    local delta=p.pos-lot.door
                    assert((if lot.index==1 then -delta.z else delta.x*lot.side)>.8)
                    assert(#s.active[lot.id]>40)
                    for _,id in s.active[lot.id] do table.insert(state.pieces,id) end
                    p.walk.vel=vector.zero
                    world.place(p.body,visit.start+vector.create(0,.85,0))
                end
            "#,
            );
            assert_eq!(
                game.core().world.scene.meshes.len(),
                warmed,
                "seed {seed}, door {first}"
            );
            run(&mut game, 6, &[idle; 4]);
            eval(
                &mut game,
                r#"
                local s=state.interiors
                assert(s.count==0 and not next(s.active) and not next(s.activities))
                for _,id in state.pieces do assert(not world.exists(id)) end
                for _,lot in state.city.oldTown.rooms do
                    assert(world.get(lot.shell).solid and world.get(lot.shutter).visible)
                end
            "#,
            );
        }
    }
}

#[test]
fn espresso_bar_stays_furnished_for_the_last_visitor_even_above_counter_height() {
    let mut game = city(2, 925);
    let idle = [Controls::default(); 2];
    eval(
        &mut game,
        r#"
        local b,v=state.testDoors[4],vector.create
        assert(b.use=="espresso")
        for i=1,2 do
            world.place(state.fleet.players[i].body,b.door+v(-1.6,.85,i-1.5))
        end
    "#,
    );
    run(&mut game, 3, &idle);
    eval(
        &mut game,
        r#"
        local b,v=state.testDoors[4],vector.create
        assert(state.interiors.count==1)
        state.shared=assert(state.interiors.active[b.id])
        world.place(state.fleet.players[1].body,v(28.8,.97,63))
        -- Mid-jump, with feet above the usual street approach band.
        world.place(state.fleet.players[2].body,v(b.x,b.y+2.7,b.z))
    "#,
    );
    run(&mut game, 3, &idle);
    eval(
        &mut game,
        r#"
        local b,p=state.testDoors[4],state.fleet.players[2]
        assert(p.building==b.id and p.pos.y>b.y+1.5)
        assert(state.interiors.active[b.id]==state.shared and not world.get(b.shell).solid)
        world.place(p.body,vector.create(28.8,.97,65))
    "#,
    );
    run(&mut game, 3, &idle);
    eval(
        &mut game,
        "assert(state.interiors.count==0 and world.get(state.testDoors[4].shell).solid)",
    );
}

#[test]
fn gate_and_square_are_walkable_and_flying_over_the_doors_opens_nothing() {
    let mut game = city(1, 1948);
    let idle = Controls::default();
    eval(
        &mut game,
        r#"
        local body,v=state.fleet.players[1].body,vector.create
        local query={tag="city"}
        world.place(body,v(28.8,.97,105))
        for step=1,410 do
            local _,grounded=world.move(body,v(0,-.5,-6),1/60,query)
            assert(grounded and vector.magnitude(world.get(body).pos-v(28.8,.97,105-step*.1))<.02,
                "blocked lane at "..tostring(world.get(body).pos))
        end
        local h=state.fleet.vehicles[8]
        world.place(body,h.pos+v(2.8,.85,0))
    "#,
    );
    run(&mut game, 2, &[idle]);
    run(
        &mut game,
        1,
        &[Controls {
            pressed: Buttons(Buttons::NORTH),
            ..idle
        }],
    );
    eval(
        &mut game,
        r#"
        assert(state.fleet.players[1].mode=="fly")
        local h,v=state.fleet.vehicles[8],vector.create
        h.pos,h.vel,h.grounded=v(state.testDoors[3].door.x,78,107),v(0,0,-65),false
        world.place(h.body,h.pos+v(0,1,0))
    "#,
    );
    for _ in 0..10 {
        run(&mut game, 5, &[idle]);
        eval(
            &mut game,
            "assert(state.interiors.count==0 and not next(state.interiors.active))",
        );
    }
    eval(&mut game, "assert(state.fleet.players[1].pos.z<64)");
}
