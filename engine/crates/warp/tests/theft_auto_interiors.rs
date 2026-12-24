//! Exercise street and tower rooms through real controller, collision and seat hooks.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn eval(game: &mut LuaGame, code: &str) -> String {
    game.luau(code).unwrap_or_else(|err| panic!("{code}\n{err}"))
}

// Keep an exact count for the city and its rooms while separately accounting
// for rival bodies, their markers, the pistols, per-view facade proxies and
// the glass door leaves near players (four entities each).
fn eval_entities(game: &mut LuaGame, code: &str) -> String {
    let counts = r#"
        local extras = 0
        for _, actor in state.combat.cast.people do
            assert(world.exists(actor.body))
            extras += 1
        end
        for _, enemy in state.combat.enemies do
            if enemy.marker then assert(world.exists(enemy.marker)); extras += 1 end
        end
        for _, gear in state.combat.players do
            if gear.prop then assert(world.exists(gear.prop)); extras += 6 end
        end
        local copies = 0
        for _, facade in state.interiors.facades do
            for _, copy in facade.copies do assert(world.exists(copy.id)); copies += 1 end
        end
        assert(copies<=4, "at most one extra facade per view")
        extras += copies
        for _, door in state.doors.doors do
            for _, leaf in door.leaves do
                assert(world.exists(leaf.panel))
                for _, id in leaf.parts do assert(world.exists(id)) end
                extras += 1 + #leaf.parts
            end
        end
        local base = (state.baseCount or 0) + extras
    "#;
    eval(game, &format!("{counts}\n{code}"))
}

fn run(game: &mut LuaGame, ticks: usize, inputs: &[Controls]) {
    for _ in 0..ticks {
        game.tick(inputs);
    }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn start(players: usize, seed: u64) -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(
        &dir,
        &Overrides { players: Some(players), seed: Some(seed), ..Default::default() },
        None,
    ).unwrap();
    game.echo = false;
    run(&mut game, 12, &vec![Controls::default(); players]);
    eval_entities(&mut game, r#"
        assert(state.interiors.count == 0 and next(state.interiors.active) == nil)
        state.testLots = {}
        for _, b in state.city.buildings do
            if b.kind == "office" and state.testLots.office and not state.testLots.other then
                state.testLots.other = b
            end
            if not state.testLots[b.kind] then state.testLots[b.kind] = b end
            local shell = world.get(b.shell)
            assert(shell.solid and shell.visible and shell.coverage==nil and shell.hide_views==0)
        end
        state.baseCount = world.count() - extras
    "#);
    game
}

fn stage(game: &mut LuaGame, seat: usize, kind: &str, dx: f32, dz: f32) {
    eval(game, &format!(r#"
        local p, b = state.fleet.players[{seat}], state.testLots.{kind}
        p.view = 0
        p.walk.vel = vector.create(0, 0, 0)
        world.place(p.body, b.door + vector.create({dx}, .85, {dz}))
    "#));
}

// Travel to a signed distance from the door along its centerline. Sample every
// few ticks so the checks tolerate tuning the walker without hiding a blocked door.
fn walk_to(game: &mut LuaGame, input: Controls, target: f32) {
    let entering = input.mv[1] > 0.;
    let mut distance = 0.0;
    for _ in 0..120 {
        run(game, 6, &[input]);
        distance = eval(game, "return state.fleet.players[1].pos.z - state.lot.door.z")
            .parse::<f32>().unwrap();
        if (entering && distance <= target) || (!entering && distance >= target) {
            return;
        }
    }
    panic!("walker stopped {distance:.2} m from the door while moving toward {target:.2} m");
}

// Ignore the enclosing box and capture actual furnishings. Position is relative
// to the building; transient entity IDs are deliberately excluded.
fn furnishings(game: &mut LuaGame, kind: &str) -> String {
    eval(game, &format!(r#"
        local b = state.testLots.{kind}
        local pieces = {{}}
        for _, id in state.interiors.active[b.id] do
            local e = world.get(id)
            local dx, dy, dz = e.pos.x - b.x, e.pos.y - b.y, e.pos.z - b.z
            if e.tag~="resident_prop" and math.abs(dx) < b.w / 2 - .5 and math.abs(dz) < b.d / 2 - .5
                and dy > .15 and dy < 3 and e.size.y > .15 then
                table.insert(pieces, {{dx, dy, dz, e.size, e.rot, e.shape, e.color}})
            end
        end
        assert(#pieces > 2, "expected several pieces of furniture")
        return pieces
    "#))
}

#[test]
fn seeded_guest_starts_repeat_and_have_walking_space() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut starts = Vec::new();
    for seed in [1948, 925, 53154, 1948] {
        let mut game = LuaGame::load(&dir, &Overrides {
            players: Some(1), seed: Some(seed), ..Default::default()
        }, None).unwrap();
        run(&mut game, 9, &[Controls::default()]);
        eval(&mut game, r#"
            local p=state.fleet.players[1]
            assert(p.walk.grounded and p.nearby=="car" and not p.building)
            assert(math.abs(p.pos.y-.12)<.002,"start on the flat, off the kerb")
            assert(state.population.avatars[1] and not state.job.intro)
            for _,id in world.overlap(p.pos+vector.create(0,.84,0),.34) do
                assert(not world.get(id).solid,"obstructed spawn")
            end
        "#);
        starts.push((eval(&mut game,"return state.fleet.players[1].pos"),
            eval(&mut game,"return state.fleet.players[1].look")));
    }
    assert_eq!(starts[0], starts[3]);
    assert_ne!(starts[0].0, starts[1].0);
    assert_ne!(starts[1].0, starts[2].0);
    assert_eq!(starts[0].1, starts[1].1, "Frank keeps his look across city seeds");
}

#[test]
fn named_party_member_keeps_their_look_when_the_city_changes() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let appearance = |seed| {
        let player = warp::party::SeatInfo {
            seat: 0, name: "Test Visitor".into(), color: Some([0.3,0.6,0.9]), bot: false,
            couch: Some(1), skin: String::new(), avatar: String::new(), profile: String::new(),
        };
        let mut game = LuaGame::load(&dir, &Overrides {
            seats: Some(vec![player]), seed: Some(seed), ..Default::default()
        }, None).unwrap();
        run(&mut game, 6, &[Controls::default()]);
        eval(&mut game, r#"
            local player=players.get(1)
            assert(player.name=="Test Visitor" and player.seat==0)
            assert(vector.magnitude(player.color-vector.create(.3,.6,.9))<.001)
            return assert(state.fleet.players[1].look)
        "#)
    };
    assert_eq!(appearance(1948),appearance(925));
}

#[test]
fn meridian_from_the_street_to_the_helipad_and_back() {
    let mut game = start(1, 1948);
    let idle = Controls::default();
    let press = |key| Controls { pressed: Buttons(key), ..idle };
    let forward = Controls { mv: [0., 1.], ..idle };
    let back = Controls { mv: [0., -1.], ..idle };
    eval(&mut game, r#"
        local tower=state.city.towers[1]
        assert(#tower.rooms==20)
        state.cab=tower.car
        state.lot=state.city.buildings[tower.rooms[0]]
        assert(math.abs(state.lot.y-.12)<.001 and math.abs(state.cab.y-state.lot.y)<.001)
        assert(math.abs(state.fleet.vehicles[8].pos.y-state.lot.y)<.002)
        state.rider=state.fleet.players[1]
        world.place(state.rider.body,state.lot.door+vector.create(0,.85,3.8))
    "#);
    let goal = eval(&mut game, "return state.cab.z-state.lot.door.z+.48").parse().unwrap();
    walk_to(&mut game, forward, goal);
    run(&mut game, 6, &[idle]);
    game.core().views = vec![[0.,0.,800.,600.]];
    eval(&mut game, r#"
        local c=state.cab
        assert(state.rider.inLift==1 and c.open==1)
        assert(not world.get(c.floor).visible and world.get(c.floor).solid)
        local tile=world.get(c.finish)
        assert(not tile.solid and math.abs(tile.world_pos.y+tile.size.y/2-c.y-.024)<.001)
        draw()
    "#);
    assert!(game.core().hud.iter().any(|item| matches!(item,
        warp::api::HudItem::Text { text,pos,.. } if (text=="Y" || text=="F") && pos[0]>0. && pos[0]<800.)));
    run(&mut game, 1, &[press(Buttons::NORTH)]);
    eval(&mut game, "assert(state.rider.panel and not state.cab.dest); draw()");
    for _ in 0..13 { run(&mut game, 1, &[press(Buttons::UP)]); }
    run(&mut game, 1, &[press(Buttons::NORTH)]);
    run(&mut game, 50, &[idle]);
    // Walk into the closed door as the car accelerates. No intermediate
    // floor should catch the walker or briefly replace the cabin.
    for _ in 0..16 {
        run(&mut game, 8, &[back]);
        eval(&mut game, r#"
            local p,c=state.rider,state.cab
            assert(c.open==0 and not c.level and p.inLift and not p.building)
            assert(math.abs(p.pos.y-c.y)<.003 and p.pos.z<c.z+1.4)
            local previous=state.lastY or state.lot.y
            assert(c.y>previous and c.y-previous<2.1)
            assert(math.abs(p.cam.pos.y-c.y-2.10)<.01)
            assert(state.interiors.count==0)
            state.lastY=c.y
        "#);
    }
    run(&mut game, 126, &[idle]);
    eval(&mut game, r#"
        local t=state.city.towers[1]
        assert(state.interiors.active[t.rooms[13]] and not state.rider.building)
        assert(not state.cab.level and state.cab.open==0)
        draw()
    "#);
    run(&mut game, 60, &[idle]);
    eval(&mut game, r#"
        local p=state.rider
        assert(p.inLift and p.building==state.city.towers[1].rooms[13])
        assert(state.cab.open==1 and p.walk.grounded)
    "#);
    run(&mut game, 56, &[back]);
    run(&mut game, 10, &[idle]);
    eval(&mut game, "assert(not state.rider.inLift and state.rider.building==state.city.towers[1].rooms[13])");
    walk_to(&mut game, forward, goal);
    run(&mut game, 8, &[idle]);
    for key in [Buttons::RIGHT, Buttons::SOUTH] { run(&mut game, 1, &[press(key)]); }
    run(&mut game, 290, &[idle]);
    eval(&mut game, r#"
        local p=state.rider
        local roof=state.city.towers[1].roof
        assert(math.abs(roof.door.y-state.lot.y-68.5)<.01)
        assert(p.inLift and not p.building and math.abs(p.pos.y-roof.door.y)<.01)
        assert(state.interiors.count==0 and not p.nearby)
    "#);
    run(&mut game, 93, &[back]);
    run(&mut game, 1, &[press(Buttons::NORTH)]);
    run(&mut game, 3, &[idle]);
    eval(&mut game, "assert(state.rider.vehicle==9)");
    run(&mut game, 1, &[press(Buttons::NORTH)]);
    run(&mut game, 3, &[idle]);
    eval(&mut game, "assert(state.rider.mode=='walk' and state.rider.pos.y>68)");
    run(&mut game, 1, &[press(Buttons::NORTH)]);
    run(&mut game, 60, &[forward]);
    eval(&mut game, r#"
        local h=state.fleet.vehicles[9]
        assert(h.owner==1 and not h.grounded and h.pos.y>73)
        assert(state.interiors.count==0)
    "#);
}

#[test]
fn meridian_carries_both_riders_and_leaves_the_walker_at_their_stop() {
    let mut game = start(3, 1948);
    let idle = Controls::default();
    let press = |key| Controls { pressed: Buttons(key), ..idle };
    let forward = Controls { mv: [0., 1.], ..idle };
    let back = Controls { mv: [0., -1.], ..idle };
    eval(&mut game, r#"
        local c=state.city.towers[1].car
        state.cab=c
        for i,p in state.fleet.players do
            world.place(p.body,vector.create(c.x+(i-1.5)*.8,c.y+.85,c.z+5))
        end
    "#);
    run(&mut game, 76, &[forward,forward,idle]);
    run(&mut game, 8, &[idle;3]);
    for key in [Buttons::UP, Buttons::SOUTH] { run(&mut game, 1, &[press(key),idle,idle]); }
    run(&mut game, 60, &[idle;3]);
    eval(&mut game, r#"
        local p,q,r=unpack(state.fleet.players)
        assert(p.inLift and q.inLift and not r.inLift)
        local lobby=state.city.buildings[state.city.towers[1].rooms[0]]
        assert(p.pos.y>lobby.y and math.abs(p.pos.y-q.pos.y)<.002 and math.abs(r.pos.y-lobby.y)<.01)
        local beyond=state.city.floors[state.city.towers[1].rooms[10]]
        assert(world.get(beyond.shell).hide_views==3)
        draw()
    "#);
    run(&mut game, 114, &[idle;3]);
    run(&mut game, 72, &[back,idle,idle]);
    for key in [Buttons::LEFT, Buttons::SOUTH] { run(&mut game, 1, &[idle,press(key),idle]); }
    run(&mut game, 165, &[idle;3]);
    eval(&mut game, r#"
        local p,q,r=unpack(state.fleet.players)
        assert(p.building==state.city.towers[1].rooms[1] and not p.inLift and p.pos.y>4)
        assert(q.inLift and q.building==r.building and not r.inLift and state.cab.level==0)
        assert(math.abs(q.pos.y-r.pos.y)<.003)
        assert(state.interiors.count==2)
    "#);
}

#[test]
fn meridian_streams_only_the_occupied_floors_and_repeats_the_cast_and_furniture() {
    let mut game = start(4, 1948);
    let still = [Controls::default(); 4];
    eval(&mut game, r#"
        local tower=state.city.towers[1]
        -- Stage four simultaneous occupants, bypassing only the journey.
        state.arrive=function(first,shared)
            for i,p in state.fleet.players do
                local level=if shared then first else first+i-1
                local id=tower.rooms[level]
                local b=state.city.floors[id]
                world.set(b.shell,{solid=false})
                p.pos=vector.create(b.x,b.y+.024,b.z+i-2)
                p.building,p.floorId=id,id
                world.place(p.body,p.pos+vector.create(0,.85,0))
            end
        end
        state.signature=function()
            local id=tower.rooms[1]
            -- Door travel and gestures follow the live clock. Compare the
            -- installed landing positions and all permanent furnishings.
            local data, mounting={},{}
            for _,leaf in state.city.floors[id].leaves do mounting[leaf.id]=leaf.pos end
            for _,piece in state.interiors.active[id] do
                local e=world.get(piece)
                if e.tag~="resident_prop" and e.tag~="floor_contact" then
                    table.insert(data,{mounting[piece] or e.pos,e.size,e.color,e.solid})
                end
            end
            for _,worker in state.population.rooms[id] do
                local c=state.population.residents[worker]
                table.insert(data,{worker,c.look,c.role,c.phase})
            end
            return data
        end
    "#);
    let mut signature = String::new();
    for first in [1, 5, 9, 13, 17] {
        eval(&mut game, &format!("state.arrive({first},false)"));
        run(&mut game, 27, &still);
        eval(&mut game, r#"
            assert(state.interiors.count==4 and world.capacity()-world.count()>=300)
            for i,p in state.fleet.players do
                local b=assert(state.city.floors[p.building])
                local shell=world.get(b.shell)
                assert(not shell.solid and shell.hide_views==2^players.get(i).view)
                assert(p.walk.grounded and math.abs(p.pos.y-b.y-.024)<.002)
                local workers=state.population.rooms[b.id]
                assert(#workers>=4)
                local visible=0
                for _,id in workers do
                    local c=state.population.residents[id]
                    assert(math.abs(c.pos.y-p.pos.y)<.002)
                    if state.population.pedestrians.active[id] then visible+=1 end
                end
                assert(visible>0)
            end
        "#);
        if first == 1 { signature = eval(&mut game, "return state.signature()"); }
    }
    eval(&mut game, "state.arrive(1,true)");
    run(&mut game, 27, &still);
    assert_eq!(signature, eval(&mut game, "return state.signature()"));
    eval(&mut game, r#"
        assert(state.interiors.count==1)
        local floor=state.city.towers[1].rooms[1]
        for i,p in state.fleet.players do
            assert(p.building==floor)
            for j,q in state.fleet.players do
                assert(i==j or vector.magnitude(p.pos-q.pos)>.75)
            end
        end
        for i=1,3 do player_left(players.get(i)) end
    "#);
    run(&mut game, 2, &still);
    eval(&mut game, "assert(state.interiors.count==1); player_left(players.get(4))");
    run(&mut game, 2, &still);
    eval(&mut game, r#"
        assert(state.interiors.count==0 and not next(state.population.rooms))
        for _,b in state.city.floors do assert(world.get(b.shell).solid) end
    "#);
}

#[test]
fn each_door_can_be_walked_through_and_regenerates_the_same_furnishings() {
    let mut game = start(1, 1948);
    let still = Controls::default();
    let enter = Controls { mv: [0., 1.], ..still };
    let leave = Controls { mv: [0., -1.], ..still };
    let mut warehouse = String::new();

    for kind in ["hotel", "office", "warehouse"] {
        eval(&mut game, &format!("state.lot = state.testLots.{kind}"));
        stage(&mut game, 1, kind, 0., 5.65);
        run(&mut game, 12, &[still]);
        eval_entities(&mut game, "assert(state.interiors.count == 0 and world.count() == base)");

        walk_to(&mut game, enter, 3.8);
        eval_entities(&mut game, r#"
            local b, p = state.lot, state.fleet.players[1]
            assert(p.pos.z > b.door.z and p.pos.z < b.door.z + 4.5)
            assert(state.interiors.count == 1 and p.building == nil)
            state.roomIds = state.interiors.active[b.id]
            assert(world.count() == base + #state.roomIds)
            local shell = world.get(b.shell)
            assert(shell.visible and not shell.solid and shell.coverage>0 and shell.coverage<1)
            local ray = vector.create(0, 0, -1)
            for _, x in {-3.5, 0, 3.5} do
                local hit = world.raycast(b.door + vector.create(x, 1, 1), ray, 2, {tag="city"})
                assert((hit ~= nil) == (x ~= 0), "wall and open doorway must match the facade")
            end
        "#);
        let layout = furnishings(&mut game, kind);
        if kind == "warehouse" {
            warehouse.clone_from(&layout);
        }
        walk_to(&mut game, enter, -8.2);
        eval(&mut game, r#"
            local b, p = state.lot, state.fleet.players[1]
            assert(p.pos.z < b.door.z - 7 and p.building == b.id)
            assert(math.abs(p.pos.y-b.door.y)<.003 and math.abs(b.door.y-b.y)<.001)
            assert(state.interiors.active[b.id] == state.roomIds)
        "#);
        walk_to(&mut game, leave, 5.4);
        eval(&mut game, r#"
            local b, p = state.lot, state.fleet.players[1]
            assert(p.pos.z > b.door.z + 4.5 and p.pos.z < b.door.z + 7)
            assert(p.building == nil and state.interiors.active[b.id] == state.roomIds)
            assert(world.get(b.shell).coverage==1, "far facade covers the room before eviction")
        "#);
        walk_to(&mut game, leave, 8.5);
        eval_entities(&mut game, r#"
            local b = state.lot
            assert(state.interiors.count == 0 and not state.interiors.active[b.id])
            assert(world.count() == base)
            for _, id in state.roomIds do assert(not world.exists(id)) end
            local shell = world.get(b.shell)
            assert(shell.solid and shell.visible and shell.coverage==nil and shell.hide_views==0)
        "#);
        walk_to(&mut game, enter, 3.4);
        assert_eq!(furnishings(&mut game, kind), layout, "{kind} changed on re-entry");
        walk_to(&mut game, leave, 8.5);
        eval(&mut game, "assert(state.interiors.count == 0)");
    }

    // Warehouse footprint is constant across seeds; this comparison isolates
    // variation in the cargo arrangement and finish.
    let mut other = start(1, 925);
    stage(&mut other, 1, "warehouse", 0., 3.);
    run(&mut other, 12, &[still]);
    assert_ne!(furnishings(&mut other, "warehouse"), warehouse);
}

#[test]
fn multiplayer_visitors_share_rooms_and_release_them_on_departure() {
    let mut game = start(4, 1948);
    let still = [Controls::default(); 4];
    stage(&mut game, 1, "hotel", -0.5, 3.);
    stage(&mut game, 2, "hotel", 0.5, 3.);
    run(&mut game, 12, &still);
    eval_entities(&mut game, r#"
        state.hotelRoom = state.interiors.active[state.testLots.hotel.id]
        assert(state.interiors.count == 1)
        assert(world.count() == base + #state.hotelRoom)
    "#);

    let mut walk = still;
    walk[0].mv = [0., 1.];
    walk[1].mv = [0., 1.];
    run(&mut game, 125, &walk);
    eval(&mut game, r#"
        for i = 1, 2 do assert(state.fleet.players[i].building == state.testLots.hotel.id) end
    "#);
    stage(&mut game, 1, "office", 0., 3.);
    stage(&mut game, 3, "warehouse", 0., 3.);
    stage(&mut game, 4, "other", 0., 3.);
    run(&mut game, 12, &still);
    let peak = eval_entities(&mut game, r#"
        local total = base
        assert(state.interiors.count == 4)
        assert(state.interiors.active[state.testLots.hotel.id] == state.hotelRoom)
        for _, b in state.testLots do
            local ids = state.interiors.active[b.id]
            for _, id in ids do assert(world.exists(id)) end
            total += #ids
        end
        assert(world.count() == total, "untracked room entities")
        assert(world.capacity()-total >= 300, "four-room entity count: "..total)
        return total
    "#);
    assert_eq!(game.state_json()["room_lighting"]["active"], 4);
    eprintln!("Four simultaneous rooms use {peak} entities");
    eval(&mut game, "player_left(players.get(2))");
    run(&mut game, 12, &still);
    assert_eq!(game.state_json()["room_lighting"]["active"], 3);
    eval(&mut game, r#"
        assert(state.interiors.count == 3 and not state.interiors.active[state.testLots.hotel.id])
        for _, id in state.hotelRoom do assert(not world.exists(id)) end
        for _, i in {1, 3, 4} do player_left(players.get(i)) end
    "#);
    run(&mut game, 12, &still);
    eval_entities(&mut game, r#"
        assert(state.interiors.count == 0 and next(state.interiors.active) == nil)
        for _, b in state.testLots do assert(world.get(b.shell).solid) end
        assert(world.count() == base - 4)
    "#);
    assert_eq!(game.state_json()["room_lighting"]["active"], 0);
}

#[test]
fn absent_window_occupants_follow_split_views_and_room_streaming() {
    let mut game = start(2, 1948);
    let still = [Controls::default(); 2];
    for kind in ["office", "hotel", "warehouse"] {
        stage(&mut game, 1, kind, 0., 3.);
        run(&mut game, 4, &still);
        eval(&mut game, &format!(r#"
            local b = state.testLots.{kind}
            local pop = state.population
            local first = if b.kind=="warehouse" then 5 else 1
            local ids = pop.rooms[b.id]
            state.windowWorker = ids[first]
            state.otherWorker = ids[first+2]
            assert(world.get(b.shell).metal==0)
            pop.residents[state.windowWorker].shotUntil = pop.elapsed+300
            pop.residents[state.otherWorker].shotUntil = pop.elapsed+300
            pop.selectionIn = 0
        "#));
        run(&mut game, 1, &still);
        // The person at the entrance and their remote companion see the same absences.
        let check_views = format!(r#"
            local b = state.testLots.{kind}
            local copy = state.interiors.facades[b.id].copies[players.get(1).view]
            assert(copy and math.round(world.get(copy.id).metal*7)==5)
            assert(math.round(world.get(b.shell).metal*7)==5)
        "#);
        eval(&mut game, &check_views);
        stage(&mut game, 1, kind, 0., 1.);
        run(&mut game, 2, &still);
        stage(&mut game, 1, kind, 0., 3.);
        run(&mut game, 2, &still);
        eval(&mut game, &check_views); // The fading view's copy was recreated.
        stage(&mut game, 1, kind, 0., 16.);
        run(&mut game, 4, &still);
        eval(&mut game, &format!(r#"
            local b = state.testLots.{kind}
            local pop = state.population
            assert(not pop.rooms[b.id] and math.round(world.get(b.shell).metal*7)==5)
            pop.absentWorkers[state.windowWorker] = pop.elapsed
            pop.selectionIn = 0
        "#));
        run(&mut game, 1, &still);
        eval(&mut game, &format!("assert(math.round(world.get(state.testLots.{kind}.shell).metal*7)==4)"));
        stage(&mut game, 1, kind, 0., 3.);
        run(&mut game, 2, &still);
        eval(&mut game, &format!(r#"
            local b = state.testLots.{kind}
            local copy = state.interiors.facades[b.id].copies[players.get(1).view]
            assert(math.round(world.get(copy.id).metal*7)==4)
            assert(state.population.residents[state.windowWorker].active)
        "#));
    }
}

#[test]
fn live_party_moves_release_rooms_and_trunks_in_the_same_tick() {
    let mut game = start(4, 53154);
    let idle = [Controls::default(); 4];
    for _ in 0..2 {
        eval(&mut game, r#"
            local pos={{-685,-91},{-735,-61},{-901,84},{-936,120}}
            for i,p in state.fleet.players do
                world.place(p.body,vector.create(pos[i][1],.85,pos[i][2]))
            end
        "#);
        run(&mut game, 1, &idle);
        eval(&mut game, "assert(state.interiors.count==0 and next(state.city.cape.active)~=nil)");
        for (i, kind) in ["office", "hotel", "warehouse", "other"].iter().enumerate() {
            stage(&mut game, i + 1, kind, 0., 2.);
        }
        run(&mut game, 1, &idle);
        eval(&mut game, "assert(state.interiors.count==4 and next(state.city.cape.active)==nil)");
    }
}

#[test]
fn facade_coverage_is_reversible_and_follows_the_rendered_view() {
    let mut game = start(2, 1948);
    let still = [Controls::default(); 2];
    let sample = |game: &mut LuaGame, dz: f32| -> f64 {
        stage(game, 1, "office", 0., dz);
        run(game, 4, &still);
        eval(game, r#"
            local b = state.testLots.office
            local f = state.interiors.facades[b.id]
            local base = world.get(b.shell)
            assert(f and base.solid==false and base.coverage==1)
            local view = players.get(1).view
            if bit32.band(base.hide_views,2^view)==0 then return base.coverage end
            local copy = f.copies[view]
            if not copy then return 0 end
            local e = world.get(copy.id)
            assert(e.hide_views==255-2^view and e.solid==false)
            assert(math.abs(e.pos.y-base.pos.y)<.001)
            return e.coverage
        "#).parse().unwrap()
    };
    let first = sample(&mut game, 4.49);
    let middle = sample(&mut game, 3.);
    let nearer = sample(&mut game, 2.);
    assert!(first > 0.98 && (0.5..0.6).contains(&middle) && (0.0..0.2).contains(&nearer));
    assert_eq!(sample(&mut game, 1.), 0.);
    assert_eq!(sample(&mut game, 3.), middle);

    // View indices can change even though both player IDs persist.
    eval(&mut game, "camera.views({[1]=2,[2]=1})");
    assert_eq!(sample(&mut game, 3.), middle);
    eval(&mut game, r#"
        local b = state.testLots.office
        local f = state.interiors.facades[b.id]
        assert(world.get(b.shell).hide_views==2)
        assert(not f.copies[0] and f.copies[1])
    "#);

    // Once both seats share a camera the facade follows its first owner.
    eval(&mut game, "camera.views({[1]=1,[2]=1})");
    run(&mut game, 2, &still);
    eval(&mut game, r#"
        local b = state.testLots.office
        local f = state.interiors.facades[b.id]
        local shell = world.get(b.shell)
        assert(next(f.copies)==nil and shell.hide_views==0 and shell.coverage>0 and shell.coverage<1)
    "#);
    stage(&mut game, 1, "office", 0., 9.);
    run(&mut game, 4, &still);
    eval(&mut game, r#"
        local b=state.testLots.office
        assert(state.interiors.count==0 and next(state.interiors.facades)==nil)
        local shell=world.get(b.shell)
        assert(shell.visible and shell.solid and shell.coverage==nil)
    "#);
}

#[test]
fn neighboring_hotel_windows_close_their_previews_at_the_room_handoff() {
    let mut game = start(1, 1948);
    eval(&mut game, r#"
        local b = state.testLots.hotel
        local other = state.city.buildings[b.id+1]
        assert(other.kind=="hotel" and other.z==b.z)
        state.alley = vector.create((b.x+b.w/2+other.x-other.w/2)/2,b.y+.85,b.z+1.4)
        state.rightHotel = other
    "#);
    for (dx, expected) in [(-0.08, "state.testLots.hotel"), (0.08, "state.rightHotel")] {
        eval(&mut game, &format!(
            "world.place(state.fleet.players[1].body, state.alley+vector.create({dx},0,0))"
        ));
        run(&mut game, 4, &[Controls::default()]);
        eval(&mut game, &format!(r#"
            local b = {expected}
            assert(state.interiors.count==1 and state.fleet.players[1].nearRoom==b.id)
            assert(world.get(b.shell).coverage>.93)
        "#));
    }
}

#[test]
fn roofs_cars_and_helicopters_do_not_stream_a_ground_floor() {
    let mut game = start(2, 1948);
    let still = [Controls::default(); 2];
    let board = Controls { pressed: Buttons(Buttons::NORTH), ..still[0] };
    eval(&mut game, r#"
        local b = state.testLots.hotel
        local down = vector.create(0, -1, 0)
        local roof = world.raycast(vector.create(b.x, 90, b.door.z - 1), down, 90, {tag="city"})
        assert(roof and roof.point.y > 4)
        world.place(state.fleet.players[1].body, roof.point + vector.create(0, .85, 0))
    "#);
    run(&mut game, 18, &still);
    eval(&mut game, "assert(state.fleet.players[1].pos.y > 4 and state.interiors.count == 0)");

    // Stage a parked car within streaming distance. Its driver boards from
    // beyond the load radius. Pilot the city's existing helicopter at the docks.
    eval(&mut game, r#"
        local b = state.testLots.hotel
        local car = state.fleet.vehicles[1]
        car.pos, car.yaw = b.door + vector.create(0, 0, 3.1), math.pi / 2
        car.native = vehicles.spawn(car.pos, car.yaw)
        world.place(car.body, car.pos + vector.create(0, .33, 0), car.yaw)
        for _, c in state.fleet.vehicles do
            if c.kind == "helicopter" then state.pilotHeli = c; break end
        end
        world.place(state.fleet.players[2].body, state.pilotHeli.pos + vector.create(2.6, .85, 0))
    "#);
    stage(&mut game, 1, "hotel", 0., 6.2);
    run(&mut game, 12, &still);
    run(&mut game, 1, &[board, board]);
    eval(&mut game, r#"
        assert(state.fleet.players[1].mode == "drive" and state.fleet.players[2].mode == "fly")
        local heli = state.pilotHeli
        heli.pos = state.testLots.warehouse.door + vector.create(0, 0, 3.5)
        world.place(heli.body, heli.pos + vector.create(0, 1, 0))
    "#);
    run(&mut game, 15, &still);
    eval(&mut game, r#"
        assert(vector.magnitude(state.fleet.players[1].pos - state.testLots.hotel.door) < 4.5)
        assert(vector.magnitude(state.fleet.players[2].pos - state.testLots.warehouse.door) < 4.5)
        assert(state.interiors.count == 0 and next(state.interiors.active) == nil)
    "#);
}

#[test]
fn approaching_glass_streams_the_room_and_the_pane_blocks_both_directions() {
    let mut game = start(1, 1948);
    let still = [Controls::default()];
    for kind in ["office", "hotel", "warehouse"] {
        eval(&mut game, &format!(r#"
            local b, p = state.testLots.{kind}, state.fleet.players[1]
            local blockX = (math.floor(b.x/56)+.5)*56
            -- Choose the outward wall of a paired hotel, and the quay's city-facing side.
            local side = if b.kind=="warehouse" or (b.kind=="hotel" and b.x<blockX) then -1 else 1
            local centerZ = if b.kind=="warehouse" then 0 else 1.4
            state.windowSide = side
            state.aisleZ = b.z+centerZ+1.05
            p.view = 0
            p.walk.vel = vector.create(0,0,0)
            world.place(p.body,vector.create(b.x+side*(b.w/2+9),b.y+.85,state.aisleZ))
        "#));
        run(&mut game, 8, &still);
        eval(&mut game, &format!("assert(not state.interiors.active[state.testLots.{kind}.id])"));
        eval(&mut game, &format!(r#"
            local b = state.testLots.{kind}
            world.place(state.fleet.players[1].body,vector.create(b.x+state.windowSide*(b.w/2+3),b.y+.85,state.aisleZ))
        "#));
        run(&mut game, 8, &still);
        let side = eval(&mut game, &format!(r#"
            local b, p = state.testLots.{kind}, state.fleet.players[1]
            assert(state.interiors.active[b.id] and not p.doorway and not p.building)
            local function glass_at(point, normal)
                local id
                for _, sign in {{-1,1}} do
                    local hit = world.raycast(point+sign*.4*normal,-sign*normal,.8,{{tag="city"}})
                    assert(hit and math.abs(hit.distance-.398)<.008, "expected the thin glazing")
                    local e = world.get(hit.id)
                    assert(e.shape=="pane" and e.solid and e.glass>0 and e.glass<.10)
                    assert(not id or id==hit.id)
                    id = hit.id
                end
            end
            local side = state.windowSide
            local y = if b.kind=="warehouse" then 2.98 else 1.55
            glass_at(vector.create(b.x+side*(b.w/2-.115),b.y+y,state.aisleZ),vector.create(side,0,0))
            glass_at(vector.create(b.x+2.43,b.y+1.55,b.door.z-.115),vector.create(0,0,1))
            return side
        "#)).parse::<f32>().unwrap();
        run(&mut game, 120, &[Controls { mv: [-side,0.], ..Default::default() }]);
        eval(&mut game, &format!(r#"
            local b, p = state.testLots.{kind}, state.fleet.players[1]
            local dist = (p.pos.x-b.x)*state.windowSide-b.w/2
            assert(dist>.25 and dist<.55 and not p.building, "walker crossed the glazed wall")
        "#));
    }
}

#[test]
fn room_activities_place_people_on_chairs_or_clear_floor() {
    for seed in [1948, 925] {
        let mut game = start(1, seed);
        for kind in ["office", "hotel", "warehouse"] {
            stage(&mut game, 1, kind, 0., 3.);
            run(&mut game, 10, &[Controls::default()]);
            eval(&mut game, &format!(r#"
                local b = state.testLots.{kind}
                local stations = state.interiors.activities[b.id]
                assert(#stations>=8)
                -- The GPU preview decodes this key without consulting the live room.
                local key = world.get(b.shell).surface-64
                local archetype = if b.kind=="office" then 0 elseif b.kind=="hotel" then 1 else 2
                assert(key>=0 and key<36 and key%3==archetype)
                local variant = math.floor(key/3)
                local mirror = if variant%2==1 then -1 else 1
                assert((stations[1].pos.x-b.x)*mirror<0, "proxy furniture is mirrored")
                if b.kind~="warehouse" then
                    local fabrics = {{vector.create(67,140,135),vector.create(184,93,70),vector.create(86,111,136)}}
                    local upholstery = fabrics[math.floor(variant/2)%3+1]/255
                    local wood = (if variant>=6 then vector.create(129,87,61) else vector.create(172,118,77))/255
                    local foundSofa, foundDesk = false, false
                    for _, id in state.interiors.active[b.id] do
                        local piece=world.get(id)
                        if math.abs(piece.size.x-1.03)<.001 and math.abs(piece.pos.y-b.y-.32)<.001 then
                            assert(vector.magnitude(piece.color-upholstery)<.001)
                            foundSofa=true
                        elseif math.abs(piece.size.z-.94)<.001 and math.abs(piece.pos.y-b.y-.46)<.001 then
                            assert(vector.magnitude(piece.color-wood)<.001)
                            foundDesk=true
                        end
                    end
                    assert(foundSofa and foundDesk)
                end
                local walkers, sitters = 0, 0
                local function clear(p,role)
                    assert(math.abs(p.x-b.x)<b.w/2-.45 and math.abs(p.z-b.z)<b.d/2-.45)
                    for _, y in {{.43,.94,1.49}} do
                        for _, id in world.overlap(p+vector.create(0,y,0),.26,{{tag="city"}}) do
                            assert(not world.get(id).solid, role.." intersects blocker "..id)
                        end
                    end
                end
                for _, a in stations do
                    assert(a.role and a.pose and math.abs(a.pos.y-b.y)<.001)
                    if a.pose=="sit" then
                        local chair = world.raycast(a.pos+vector.create(0,1.0,0),vector.create(0,-1,0),.8,{{tag="city"}})
                        assert(chair and chair.distance>.30 and chair.distance<.55, "missing seat under "..a.role)
                        sitters+=1
                    else
                        clear(a.pos,a.role)
                    end
                    if a.to then
                        assert(a.pose=="walk")
                        local length = vector.magnitude(a.to-a.pos)
                        assert(length>2)
                        local steps = math.ceil(length/.22)
                        for i=1,steps do clear(a.pos+(a.to-a.pos)*(i/steps),a.role) end
                        walkers+=1
                    end
                end
                assert(walkers>=2 and (b.kind=="warehouse" or sitters>=3))
            "#));
        }
    }
}
