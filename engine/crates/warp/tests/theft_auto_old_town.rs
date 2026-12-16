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
        assert(t.x==56 and t.z==112 and #t.houses==28)
        for id in t.rooms do assert(not state.interiors.active[id]) end
        state.testDoors={}
        local inns,seen=0,{}
        for n,lot in t.houses do
            -- Only the market has exactly one door of each type per side.
            local i=if n<=6 then 2*(lot.index-1)+(if lot.side<0 then 1 else 2) else n
            assert(not seen[lot.id] and not state.testDoors[i])
            seen[lot.id]=true
            if lot.index==1 then
                assert(state.city.buildings[lot.id].door==lot.door)
                inns+=1
            else assert(t.rooms[lot.id]==lot) end
            state.testDoors[i]=lot
        end
        assert(inns==8)
    "#,
    );
    game
}

#[test]
fn lanes_and_both_pedestrian_tracks_cross_the_old_streets_without_clipping() {
    for seed in [1948, 925, 53154] {
        let mut game = city(1, seed);
        eval(
            &mut game,
            r#"
            local v,t=vector.create,state.city.oldTown
            local issues={}
            local function clear(a,b,margin)
                local d=b-a
                local side=vector.normalize(v(-d.z,0,d.x))
                for _,s in {-margin,0,margin} do
                    local hit=world.raycast(a+v(0,.69,0)+side*s,d,vector.magnitude(d),{tag="city"})
                    if hit then
                        table.insert(issues,string.format("%.1f,%.1f -> %.1f,%.1f at %.1f,%.1f",
                            a.x,a.z,b.x,b.z,hit.point.x,hit.point.z))
                        break
                    end
                end
            end
            for _,lane in t.lanes do
                for i=2,#lane do
                    local a,b=lane[i-1],lane[i]
                    clear(v(a[1],.12,a[2]),v(b[1],.12,b[2]),.4)
                end
            end
            for i,loop in state.city.walkLoops do
                if #loop==4 then continue end
                for j=1,2 do
                    for _,leg in state.population.paths[4*(i-1)+j] do
                        clear(leg.a,leg.a+leg.delta,.24)
                    end
                end
            end
            assert(#issues==0,table.concat(issues," / "))
            for _,car in state.fleet.vehicles do
                assert(car.pos.x<6 or car.pos.x>106 or car.pos.z<62 or car.pos.z>162,"inside district")
            end
            for _,axis in {v(0,0,1),v(1,0,0)} do
                local pos=v(t.x,.97,t.z)-axis*6
                local body=state.fleet.players[1].body
                world.place(body,pos)
                for i=1,120 do
                    local _,ground=world.move(body,axis*6-v(0,.5,0),1/60,{tag="city"})
                    assert(ground and vector.magnitude(world.get(body).pos-(pos+axis*(i*.1)))<.02)
                end
            end
        "#,
        );
    }
}

#[test]
fn enter_and_release_all_28_doors_in_groups_without_new_meshes() {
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
        let quarters = (7..=28).step_by(4).map(|first| {
            let count = (29 - first).min(4);
            let mut input = [idle; 4];
            input[..count].fill(ahead);
            (first, count, input)
        });
        for (first, count, input) in [
            (1, 2, [ahead, ahead, idle, idle]),
            (3, 4, [west, east, west, east]),
        ]
        .into_iter()
        .chain(quarters)
        {
            eval(
                &mut game,
                &format!(
                    r#"
                state.visit={{}}
                for i=1,{count} do
                    local lot,p=state.testDoors[{first}+i-1],state.fleet.players[i]
                    local yaw=if lot.index==1 then 0 else lot.yaw-lot.side*math.pi/2
                    local inward=vector.create(-math.sin(yaw),0,-math.cos(yaw))
                    local approach=if {first}==3 then vector.create(lot.side*1.8,0,0)
                        else inward*(if {first}==1 then 1.8 else 1.65)
                    state.visit[i]={{lot=lot,start=p.pos,inward=inward}}
                    p.view,p.walk.vel=if {first}==3 then 0 else yaw,vector.zero
                    world.place(p.body,lot.door-approach+vector.create(0,.85,0))
                end
            "#
                ),
            );
            run(&mut game, 4, &[idle; 4]);
            eval(
                &mut game,
                "for i in state.visit do assert(not state.fleet.players[i].building) end",
            );
            run(&mut game, if first > 6 { 53 } else { 50 }, &input);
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
                    assert(vector.dot(delta,visit.inward)>.8,"stuck in door "..lot.id)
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
                    local shell=world.get(lot.shell)
                    assert(shell.solid and world.get(lot.shutter).visible)
                    assert(math.abs(shell.pos.y-shell.size.y/2-lot.y)<.002)
                end
            "#,
            );
        }
    }
}

#[test]
fn crossing_the_harbor_lane_releases_the_shop_before_opening_the_opposite_home() {
    let mut game = city(1, 1948);
    let ahead = Controls {
        mv: [0., 1.],
        ..Default::default()
    };
    eval(
        &mut game,
        r#"
        local p=state.fleet.players[1]
        for _,lot in state.city.oldTown.houses do
            if lot.quarter=="harbor" and math.abs(lot.z-139)<2 then
                if lot.side<0 then state.shop=lot else state.home=lot end
            end
        end
        local across=vector.normalize(state.home.door-state.shop.door)
        p.view=math.atan2(across.x,across.z)
        world.place(p.body,state.shop.door+across*1.65+vector.create(0,.85,0))
    "#,
    );
    run(&mut game, 53, &[ahead]);
    eval(
        &mut game,
        r#"
        local p=state.fleet.players[1]
        assert(p.building==state.shop.id)
        p.view+=math.pi
        p.walk.vel=vector.zero
    "#,
    );
    run(&mut game, 125, &[ahead]);
    eval(
        &mut game,
        r#"
        local p=state.fleet.players[1]
        assert(p.walk.grounded and not p.building and state.interiors.count==0,tostring(p.pos))
        assert(world.get(state.shop.shell).solid and world.get(state.home.shell).solid)
    "#,
    );
    run(&mut game, 110, &[ahead]);
    eval(
        &mut game,
        r#"
        local p=state.fleet.players[1]
        assert(p.building==state.home.id and state.interiors.count==1,tostring(p.pos))
        local upper=world.get(state.home.shell)
        assert(upper.solid and math.abs(upper.pos.y-upper.size.y/2-state.home.y-state.home.h)<.002)
        assert(world.get(state.shop.shutter).visible and world.get(state.shop.shell).solid)
    "#,
    );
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
        local upper=world.get(b.shell)
        assert(state.interiors.active[b.id]==state.shared and upper.solid)
        assert(math.abs(upper.pos.y-upper.size.y/2-b.y-b.h)<.002)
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
