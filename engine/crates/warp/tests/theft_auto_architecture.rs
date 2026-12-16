//! Streaming, occupiable courtyards, storey changes and a high-speed flyover.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn eval(game: &mut LuaGame, code: &str) -> String {
    game.luau(code).unwrap_or_else(|e| panic!("{code}\n{e}"))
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
        state.homes={}
        state.uses={}
        for _,b in state.city.buildings do
            state.uses[b.use]=b
            if b.court then table.insert(state.homes,b) end
            if b.shape then state.uses[b.shape]=b end
        end
        for _,use in {"headquarters","apartment","storage","factory","hotel",
            "openOffice","meetingOffice","flatiron","deco"} do
            assert(state.uses[use],use)
        end
        assert(#state.homes>=4)
        assert(state.interiors.count==0)
    "#,
    );
    game
}

#[test]
fn enter_from_street_climb_both_wings_and_release_the_last_piece() {
    for seed in [1948, 925] {
        let mut game = city(1, seed);
        let idle = Controls::default();
        let ahead = Controls {
            mv: [0., 1.],
            ..idle
        };
        eval(
            &mut game,
            r#"
            local b,p=state.uses.apartment,state.fleet.players[1]
            local v=vector.create
            local rear=b.z-b.d/2
            local down=v(0,-1,0)
            local function roof(x,z)
                return assert(world.raycast(v(x,80,z),down,85,{tag="city"})).point.y
            end
            assert(math.abs(roof(b.x,rear-4)-b.y)<.01,"courtyard roofed over")
            for _,wing in b.court.wings do
                assert(roof(wing.x,wing.z)>b.h+b.y)
            end
            local t=state.uses.flatiron
            assert(math.abs(roof(t.x,t.z)-t.top)<.01,"missing wedge")
            assert(math.abs(roof(t.x+t.w*.34,t.z+t.d*.34)-t.y-t.h)<.01,"ghost corner")
            world.place(p.body,v(b.x,b.y+.85,rear-4))
        "#,
        );
        run(&mut game, 4, &[idle]);
        eval(
            &mut game,
            r#"
            local b,p=state.uses.apartment,state.fleet.players[1]
            assert(not p.building and state.interiors.count==0,"pavement became a room")
            world.place(p.body,b.door+vector.create(0,.85,5))
            p.view=0
        "#,
        );
        run(&mut game, 128, &[ahead]);
        run(&mut game, 8, &[idle]);
        let pieces = eval(
            &mut game,
            r#"
            local b,p=state.uses.apartment,state.fleet.players[1]
            assert(p.building==b.id and state.interiors.count==1,tostring(p.pos))
            state.pieces=table.clone(state.interiors.active[b.id])
            assert(#state.pieces>70)
            state.hand=if (b.proxySurface-65)%6==3 then -1 else 1
            world.place(p.body,vector.create(b.x-state.hand*b.court.offset,b.y+.85,b.z-b.d/2+.92))
            return #state.pieces
        "#,
        );
        run(&mut game, 56, &[ahead]);
        run(&mut game, 9, &[idle]);
        eval(
            &mut game,
            r#"
            local b,p=state.uses.apartment,state.fleet.players[1]
            assert(p.building==b.id and p.walk.grounded and math.abs(p.pos.y-b.y-.45)<.01,
                "kitchen "..tostring(p.pos))
            local x=b.court.offset-(b.court.width-.46)/2+.7
            world.place(p.body,vector.create(b.x+state.hand*x,b.y+.85,b.z-b.d/2+.96))
        "#,
        );
        run(&mut game, 104, &[ahead]);
        run(&mut game, 9, &[idle]);
        eval(
            &mut game,
            r#"
            local b,p=state.uses.apartment,state.fleet.players[1]
            assert(p.building==b.id and p.walk.grounded and math.abs(p.pos.y-b.y-2.04)<.01,
                "loft "..tostring(p.pos))
            assert(p.pos.z<b.z-b.d/2-4.5)
        "#,
        );
        run(
            &mut game,
            113,
            &[Controls {
                mv: [0., -1.],
                ..idle
            }],
        );
        run(&mut game, 8, &[idle]);
        eval(
            &mut game,
            r#"
            local b,p=state.uses.apartment,state.fleet.players[1]
            assert(p.building==b.id and math.abs(p.pos.y-b.y)<.01,"descent "..tostring(p.pos))
            world.place(p.body,b.door+vector.create(0,.85,8.5))
        "#,
        );
        run(&mut game, 6, &[idle]);
        eval(
            &mut game,
            r#"
            local s=state.interiors
            assert(s.count==0 and not next(s.active) and not next(s.activities))
            assert(not next(s.contacts) and not next(s.facades) and not next(state.population.rooms))
            for _,id in state.pieces do assert(not world.exists(id)) end
            for _,wing in state.uses.apartment.court.wings do assert(world.get(wing.id).solid) end
        "#,
        );
        eprintln!("Seed {seed}, active interior pieces on the route: 0 -> {pieces} -> 0");
    }
}

#[test]
fn all_lots_share_the_four_view_budget() {
    let mut game = city(4, 1948);
    let idle = [Controls::default(); 4];
    let warmed = game.core().world.scene.meshes.len();
    for start in (1..=53).step_by(4) {
        eval(
            &mut game,
            &format!(
                r#"
            for i=1,4 do
                local b=if {start}==53 then state.homes[i] else state.city.buildings[{start}+i-1]
                local p=state.fleet.players[i]
                p.view=0
                p.walk.vel=vector.zero
                world.place(p.body,b.door+vector.create(0,.85,1.7))
            end
        "#
            ),
        );
        run(&mut game, 4, &idle);
        run(
            &mut game,
            50,
            &[Controls {
                mv: [0., 1.],
                ..idle[0]
            }; 4],
        );
        eval(
            &mut game,
            r#"
            local s=state.interiors
            assert(s.count==4,tostring(s.count))
            for i=1,4 do
                local id=state.fleet.players[i].building
                assert(id and #s.active[id]>28 and #s.activities[id]>=1,
                    "door "..i.." "..tostring(state.fleet.players[i].pos))
            end
            state.peak=math.max(state.peak or 0,world.count())
            assert(world.capacity()-world.count()>=300,tostring(world.count()))
        "#,
        );
        assert_eq!(
            game.core().world.scene.meshes.len(),
            warmed,
            "opening the group at door {start} introduced a new renderer mesh"
        );
    }
    eprintln!(
        "52 doors, four simultaneous interiors, peak {} entities",
        eval(&mut game, "return state.peak")
    );
}

#[test]
fn flying_across_the_city_keeps_the_room_pool_empty() {
    let mut game = city(1, 1948);
    let idle = Controls::default();
    eval(
        &mut game,
        "local h=state.fleet.vehicles[8]; world.place(state.fleet.players[1].body,h.pos+vector.create(2.8,.85,0))",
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
        local h=state.fleet.vehicles[8]
        h.pos,h.vel,h.grounded=vector.create(-143,78,-28),vector.create(65,0,0),false
        world.place(h.body,h.pos+vector.create(0,1,0))
    "#,
    );
    for _ in 0..14 {
        run(&mut game, 20, &[idle]);
        eval(
            &mut game,
            r#"
            local s=state.interiors
            assert(s.count==0 and not next(s.active) and not next(s.activities))
            assert(not next(s.contacts) and not next(s.facades) and not next(state.population.rooms))
            assert(#world.find("interior_detail")==0 and #world.find("floor_contact")==0)
        "#,
        );
    }
    eval(
        &mut game,
        "assert(state.fleet.players[1].pos.x>20,tostring(state.fleet.players[1].pos))",
    );
}
