//! Exercise the shipped city with two controller seats and the real shared fleet.
//! Runs entirely on the CPU. The test moves directly to the distant heliport to
//! isolate boarding and pilot departure from the length of the drive there.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

#[test]
fn cape_trunks_stream_for_two_seats_and_custom_routes_reach_the_lookout() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides { seed: Some(1948), players: Some(2), ..Default::default() }, None).unwrap();
    let idle = [Controls::default(); 2];
    let settle = |g: &mut LuaGame| {
        for _ in 0..3 { g.tick(&idle); }
        assert!(g.errors().is_empty(), "{:?}", g.errors());
    };
    settle(&mut game);
    {
        let core = game.core();
        let suffix = if warp::phone() { "-low" } else { "" };
        let mut meshes = 0;
        for (tag, name, ext, count) in [
            ("woodland", "forest-stand", "glb", 2),
            ("trail-woodland", "trail-copse", "gltf", 1),
            ("woodland-tree", "slope-tree", "gltf", 3),
            ("street-tree", "street-tree", "glb", 3),
        ] {
            let forms = [format!("assets/plants/{name}{suffix}.{ext}"),
                format!("assets/plants/{name}-b{suffix}.gltf"), format!("assets/plants/{name}-c{suffix}.gltf")];
            let seen = core.world.find(tag).into_iter().map(|id| core.world.entities[&id].shape.name())
                .collect::<std::collections::BTreeSet<_>>();
            assert!(seen.iter().all(|asset| forms[..count].contains(asset)), "{tag}: {seen:?}");
            assert_eq!(seen.len(), count, "exercise every {tag} arrangement");
            meshes += seen.len();
        }
        assert_eq!(core.world.scene.tree_wind_meshes.len(), if warp::phone() { 0 } else { meshes });
    }
    game.luau(r#"
        local c=state.city.cape
        assert(c.stands>20 and c.slopeTrees>0 and c.trailStands>=24 and next(c.active)==nil)
        assert(c.trees==c.stands*15+c.slopeTrees+c.trailStands*4 and #world.find("trail-woodland")==c.trailStands)
        assert(#world.find("woodland")==c.stands and #world.find("woodland-tree")==c.slopeTrees)
        local trunk=nil
        for _,cell in c.cells do
            for _,t in cell do
                assert(t[4]>t[5])
                if trunk==nil or t[5]>trunk[5] then trunk=t end
            end
        end
        assert(trunk and trunk[5]>10, "check the elevated woodland collision grid")
        local ground=world.raycast(vector.create(trunk[1],trunk[4]+1,trunk[2]),vector.create(0,-1,0),70,{tag="city"})
        assert(ground and math.abs(ground.point.y-trunk[5]-.04)<.01)
        state.highAbove=function(seat)
            world.place(state.fleet.players[seat].body,vector.create(trunk[1],trunk[4]+40,trunk[2]))
        end
        state.atTree=function(seat)
            world.place(state.fleet.players[seat].body,vector.create(trunk[1]+1.5,trunk[5]+.95,trunk[2]))
        end
        state.away=function(seat)
            world.place(state.fleet.players[seat].body,vector.create(6.1,.85,11))
        end
        state.nearTrees=function()
            local count=0
            for _,ids in c.active do
                for _,id in ids do assert(world.exists(id)); count+=1 end
            end
            return count
        end
        state.atTree(1)
    "#).unwrap();
    settle(&mut game);
    game.luau("state.firstTreeCount=state.nearTrees(); assert(state.firstTreeCount>0 and state.firstTreeCount<state.city.cape.trees); state.atTree(2)").unwrap();
    settle(&mut game);
    game.luau("assert(state.nearTrees()==state.firstTreeCount); state.away(1)").unwrap();
    settle(&mut game);
    game.luau("assert(state.nearTrees()==state.firstTreeCount); state.highAbove(2)").unwrap();
    settle(&mut game);
    game.luau("assert(state.nearTrees()==0); state.away(2)").unwrap();
    settle(&mut game);
    let cape_story = serde_json::json!({
        "id":"cape", "title":"Cape route", "cast":[],
        "steps":[{"op":"checkpoint","pos":[-1093,0,0],"text":"Reach the lookout"}]
    });
    assert_eq!(game.apply_story_data(cape_story.clone()).unwrap(), "Cape route");
    let mut offshore = cape_story;
    offshore["steps"][0]["pos"] = serde_json::json!([-1208,0,190]);
    assert!(game.apply_story_data(offshore.clone()).is_err());
    // Shore clearance is measured perpendicular to this steep bank.
    offshore["steps"][0]["pos"] = serde_json::json!([-1200,0,-48]);
    assert!(game.apply_story_data(offshore.clone()).is_err());
    offshore["steps"][0]["pos"] = serde_json::json!([-1200,0,-46.9]);
    assert!(game.apply_story_data(offshore).is_ok());
}

#[test]
fn both_city_lawns_follow_their_diagonal_walks_and_tree_grates() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides { seed: Some(1948), ..Default::default() }, None).unwrap();
    game.tick(&[Controls::default()]);
    assert!(game.errors().is_empty(), "{:?}", game.errors());

    let core = game.core();
    assert_eq!(core.plants.status().0, 0, "the playtest uses static tree meshes");
    assert_eq!(core.world.find("street-tree").len(), 52);
    assert!(!core.world.find("cape-hedge").is_empty());
    let field = core.world.scene.meadow.as_ref().expect("city lawn meadow");
    let sample = |x: f32, z: f32| {
        let ix = ((x - field.origin[0]) / field.cell).round() as usize;
        let iz = ((z - field.origin[1]) / field.cell).round() as usize;
        field.samples[iz * field.width as usize + ix]
    };
    for (x,z) in [(-84.,84.), (84.,-84.)] {
        let slab = core.world.entities.values().find(|e| {
            e.look.surface == Some(4) && e.pos.x == x && e.pos.z == z
        }).expect("lawn surface under the blades");
        for (dx,dz) in [(8.,0.), (0.,8.), (-8.,0.), (0.,-8.)] {
            let root = sample(x+dx,z+dz);
            assert_eq!(root[2], 1.);
            assert!((root[0] - slab.pos.y - slab.size.y / 2.).abs() < 0.001);
            assert!(root[1] > 0.9, "expected grass at {}, {}", x+dx,z+dz);
        }
        for dx in [-1.,1.] {
            for dz in [-1.,1.] {
                assert!(sample(x+dx*7.,z+dz*7.)[1] < 0.9, "paved diagonal");
                // The grate sits in the turf, clear of the diagonal path.
                let grate = sample(x+dx*13.5,z+dz*8.5);
                assert!(grate[2] == 0. || grate[1] < 0.6, "tree grate clearance {grate:?}");
                let path_x = x + dx*13.;
                let path_z = z + dz*13.;
                assert!(core.world.entities.values().all(|e| !e.solid || (e.pos.x-path_x).abs() > 1. || (e.pos.z-path_z).abs() > 1.),
                    "tree trunk obstructs the diagonal path");
            }
        }
    }
    for (x,z) in [(0.,0.), (28.,28.), (-84.,64.), (84.,-64.)] {
        let hardscape = sample(x,z);
        assert!(hardscape[2] == 0. || hardscape[1] < 0.9, "grass outside the lawns at {x}, {z}");
    }
}

#[test]
fn city_weather_follows_the_seed_and_survives_the_day_cycle() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let load_city = |seed| {
        let mut game = LuaGame::load(&dir, &Overrides { seed: Some(seed), ..Default::default() }, None).unwrap();
        game.tick(&[Controls::default()]);
        assert!(game.errors().is_empty(), "{:?}", game.errors());
        game
    };
    let mut game = load_city(1948);
    let clouds = game.state_json()["clouds"].clone();
    assert!((0.0..1.0).contains(&clouds["coverage"].as_f64().unwrap()));
    assert!(clouds["thickness"].as_f64().unwrap() > 0.0);
    assert!(clouds["wind"][0].as_f64().unwrap() > 0.0);
    assert_eq!(clouds["aerial"], false);

    for (hour, phase) in [(19, "sunset"), (22, "night"), (6, "sunrise"), (9, "morning"), (12, "noon"), (16, "afternoon")] {
        game.luau(&format!("state.clock.hour = {hour}")).unwrap();
        game.tick(&[Controls::default()]);
        let state = game.state_json();
        assert_eq!(state["sky"], "clock:clear");
        assert_eq!(state["state"]["clock"]["phase"], phase);
        assert!(state["sun_direction"][1].as_f64().unwrap().is_finite());
        assert_eq!(state["clouds"], clouds);
    }
    // In a forty-minute day each 60 Hz step advances the sun by 2Ï€ / 144,000.
    // Cross a former preset change and midnight during ordinary simulation ticks.
    for hour in [17.99, 23.99] {
        game.luau(&format!("state.clock.hour = {hour}")).unwrap();
        let mut last: Option<glam::DVec3> = None;
        for _ in 0..24 {
            game.tick(&[Controls::default()]);
            let warp::sky::SkyChoice::Clock { hour, .. } = game.core().sky else { panic!("clock lost"); };
            let dir = render::daylight::sun_at(hour).direction();
            if let Some(previous) = last {
                let distance = dir.distance(previous);
                assert!((0.000038..0.00005).contains(&distance), "solar step {distance} at {hour}");
            }
            last = Some(dir);
        }
    }
    game.restart();
    assert_eq!(game.state_json()["clouds"], clouds);
    assert_ne!(load_city(1949).state_json()["clouds"], clouds);
}

#[test]
fn sport_door_hinges_and_closes_on_both_entry_and_exit() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(1), seed: Some(1948), ..Default::default() }, None).unwrap();
    g.echo = false;
    let idle = Controls::default();
    let board = Controls { pressed: Buttons(Buttons::NORTH), ..idle };
    let run = |g: &mut LuaGame, ticks, input| {
        for i in 0..ticks { g.tick(&[if i == 0 { input } else { idle }]); }
        assert!(g.errors().is_empty(), "{:?}", g.errors());
    };
    run(&mut g, 3, idle);
    g.luau(r#"
        local f=state.fleet
        local car=f.vehicles[2]
        assert(car.modelId=="sport" and not car.owner)
        world.place(f.players[1].body,car.pos+vector.create(-1.6,.87,1.0))
    "#).unwrap();
    run(&mut g, 1, idle);
    for entering in [true, false] {
        run(&mut g, 30, board);
        g.luau(r#"
            local f=state.fleet
            local p,c=f.players[1],f.vehicles[2]
            local pose=assert(p.boardPose)
            assert(pose.pose=="board" and pose.t>0 and pose.t<1)
            local door=assert(f.boardings[1].door)
            assert(world.get(door).rot.y<-.9 and c.openDoors==4 and c.dentActive)
            assert((c.missingParts or 0)==0)
        "#).unwrap();
        run(&mut g, 60, idle);
        g.luau(r#"
            local f=state.fleet
            assert(not f.players[1].boardPose and not f.boardings[1])
            assert(not f.vehicles[2].openDoors and not f.vehicles[2].dentActive and #world.find("car-door")==0)
            assert((f.vehicles[2].missingParts or 0)==0)
            local pop=state.population
            local crown=world.get(pop.caps[1].parts[2])
            assert(crown.visible and vector.magnitude(crown.world_pos-humans.head(pop.avatars[1]))<.1)
        "#).unwrap();
        g.luau(if entering {
            "assert(state.fleet.players[1].mode=='drive' and state.fleet.vehicles[2].owner==1)"
        } else {
            "assert(state.fleet.players[1].mode=='walk' and not state.fleet.vehicles[2].owner)"
        }).unwrap();
    }
}

#[test]
fn an_office_door_turns_with_the_palm_and_closes_behind_the_walker() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides { seed: Some(1948), players: Some(1), ..Default::default() }, None).unwrap();
    for _ in 0..30 { game.tick(&[Controls::default()]); }
    game.luau(r#"
        local d
        for _,x in state.doors.doors do if x.id==35 then d=x end end
        assert(d and math.abs(d.door.x-28)<.01, "office 35 keeps its street door")
        state.testDoor=d
        local p=state.fleet.players[1]
        local pos=vector.create(28.4,.12,-10.2)
        world.place(p.body,pos+vector.create(0,.85,0),0)
        p.pos,p.yaw,p.view,p.walk.yaw,p.walk.vel,p.holstered=pos,0,0,0,vector.create(0,0,0),true
    "#).unwrap();
    let mut widest: f32 = 0.;
    let mut pushed = false;
    for i in 0..200 {
        let mv = if i < 170 { [0., 0.6] } else { [0., 0.] };
        game.tick(&[Controls { mv, ..Default::default() }]);
        assert!(game.errors().is_empty(), "{:?}", game.errors());
        let out = game.luau(r#"
            local d,p=state.testDoor,state.fleet.players[1]
            -- The walker's half opens inward; the other leaf stays shut.
            assert(math.abs(d.leaves[1].angle)<1e-3 and d.leaves[2].angle<=0)
            return -d.leaves[2].angle, p.doorPush~=nil and p.doorPush.t>.5
        "#).unwrap();
        let mut parts = out.split('\t');
        widest = widest.max(parts.next().unwrap().parse().unwrap());
        pushed |= parts.next().unwrap() == "true";
    }
    assert!(pushed && widest > 1.3, "pushed {pushed}, widest {widest}");
    for _ in 0..120 { game.tick(&[Controls::default()]); }
    game.luau(r#"
        assert(math.abs(state.testDoor.leaves[2].angle)<1e-3, "the closer shuts it")
        assert(state.fleet.players[1].pos.z< -14, "walked inside")
    "#).unwrap();
}

#[test]
fn shared_car_then_helicopter_with_an_abrupt_pilot_departure() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(2), seed: Some(1948), ..Default::default() }, None).unwrap();
    g.echo = false;
    let none = Controls::default();
    let board = Controls { pressed: Buttons(Buttons::NORTH), ..none };
    let north = Controls { mv: [0., 1.], ..none };
    let rise = Controls { held: Buttons(Buttons::SOUTH), ..none };
    let descend = Controls { held: Buttons(Buttons::RIGHT_SHOULDER), ..none };
    let run = |g: &mut LuaGame, ticks, a, b| {
        for _ in 0..ticks { g.tick(&[a,b]); }
        assert!(g.errors().is_empty(), "{:?}", g.errors());
    };
    let check = |g: &mut LuaGame, s: &str| { g.luau(&format!("assert({s})")).unwrap_or_else(|e| panic!("{s}: {e}")); };

    // The second pedestrian walks up the curb to the same parked car.
    run(&mut g, 157, none, north);
    g.luau(r#"
        local fleet=state.fleet
        local toyama=fleet.vehicles[1]
        local waiting=assert(fleet.drivers.people["1"])
        state.waitingActor=waiting.actor
        assert(toyama.modelId=="sedan" and not toyama.auto and math.abs(toyama.speed)<.2)
        assert(toyama.driverActor==waiting.actor and toyama.storyDriver==waiting.actor)
        assert(waiting.rideId==1 and waiting.pose=="sit" and waiting.visible)
        local head=assert(humans.head(waiting.actor))
        assert(head.x<toyama.pos.x and head.y-toyama.pos.y>.75 and head.y-toyama.pos.y<1.45)
        for _,id in fleet.traffic do
            local driver=assert(fleet.drivers.people[tostring(id)])
            assert(driver.actor~=waiting.actor and fleet.vehicles[id].driverActor==driver.actor)
        end
        assert(not fleet.vehicles[2].driverActor and not fleet.vehicles[3].driverActor)
    "#).unwrap();
    check(&mut g,"state.fleet.players[2].nearby == 'car' and state.fleet.players[2].pos.z < 13");
    // Walk into its door. The physical model blocks further progress.
    run(&mut g, 36, none, Controls { mv: [-1.,0.], ..none });
    check(&mut g,"state.fleet.players[2].pos.x > 4.7 and state.fleet.players[2].pos.x < 5.8");
    run(&mut g, 1, board, board);
    check(&mut g,"state.fleet.vehicles[1].owner == 1 and state.fleet.vehicles[1].passenger == 2 and state.fleet.players[2].mode == 'ride'");
    g.luau(r#"
        local f=state.fleet
        local former=f.drivers.people["1"]
        assert(not f.vehicles[1].driverActor and not f.vehicles[1].storyDriver)
        assert(not former.rideId and former.exitStep and former.body and world.exists(former.body))
        assert(f.players[1].boardPose and f.players[2].boardPose)
    "#).unwrap();
    // The first player starts across the car from their assigned door.
    // Occupancy is immediate, the visual actor needs time to walk around it.
    run(&mut g, 175, none, none);
    g.luau(r#"
        local f=state.fleet
        local former=f.drivers.people["1"]
        for i=1,2 do
            assert(not f.players[i].boardPose)
            local avatar=state.population.avatars[i]
            local head=assert(humans.head(avatar))
            local seat=f.players[i].seatedPos
            assert(avatar~=former.actor and head.y-seat.y>.85 and head.y-seat.y<1.45)
            assert(math.abs(head.x-seat.x)<.3 and math.abs(head.z-seat.z)<.4)
        end
    "#).unwrap();
    run(&mut g, 24, none, Controls { mv: [1., 1.], look: [0.05, 0.], ..none });
    check(&mut g,"state.fleet.vehicles[1].throttle == 0 and math.abs(state.fleet.players[2].view-state.fleet.players[1].view)>0.7");
    check(&mut g,"vector.magnitude(camera.get(1).pos-camera.get(2).pos)>2");
    run(&mut g, 120, north, none);
    check(&mut g,"state.fleet.players[1].speed > 3 and state.fleet.vehicles[1].rpm > 1200");
    check(&mut g,"state.fleet.players[1].pos == state.fleet.players[2].pos and vector.magnitude(state.fleet.players[1].seatedPos-state.fleet.players[2].seatedPos) > 0.8");
    run(&mut g, 1, board, board);
    check(&mut g,"state.fleet.players[1].mode == 'drive'");
    check(&mut g,"state.fleet.players[2].mode == 'ride'");
    run(&mut g, 160, Controls { held: Buttons(Buttons::SOUTH), ..none }, none);
    run(&mut g, 1, none, board);
    check(&mut g,"state.fleet.players[2].mode == 'walk' and not state.fleet.vehicles[1].passenger and state.fleet.vehicles[1].owner == 1");
    run(&mut g, 1, board, none);
    check(&mut g,"state.fleet.players[1].mode == 'walk' and state.fleet.vehicles[1].owner == nil");
    g.luau(r#"
        local f=state.fleet
        local former=f.drivers.people["1"]
        assert(not former.rideId and humans.head(former.actor) and not former.exitStep)
        assert(not f.players[1].seatedPos and not f.players[2].seatedPos)
        assert(not f.vehicles[1].driverActor and not f.vehicles[1].storyDriver and not f.vehicles[1].passenger)
        assert(former.actor==state.waitingActor)
    "#).unwrap();

    g.luau("for _,h in state.fleet.vehicles do if h.kind=='helicopter' then state.testHeli=h; break end end; world.place(state.fleet.players[1].body,state.testHeli.pos+vector.create(2.6,.85,0))").unwrap();
    run(&mut g, 1, none, none);
    run(&mut g, 1, board, none);
    run(&mut g, 100, rise, none);
    check(&mut g,"state.fleet.players[1].mode == 'fly' and state.testHeli.pos.y > 7");
    run(&mut g, 1, board, none);
    check(&mut g,"state.testHeli.owner == 1");
    run(&mut g, 240, descend, none);
    run(&mut g, 1, board, none);
    check(&mut g,"state.fleet.players[1].mode == 'walk' and state.testHeli.grounded == true");

    run(&mut g, 1, board, none);
    run(&mut g, 90, rise, none);
    g.luau("player_left(players.get(1))").unwrap();
    check(&mut g,"state.testHeli.owner == nil and state.fleet.players[1] == nil");
    run(&mut g, 230, none, none);
    check(&mut g,"state.testHeli.grounded and math.abs(state.testHeli.pos.y-.12) < .01 and state.testHeli.speed < 0.1");
    g.restart();
    run(&mut g, 1, none, none);
    check(&mut g,"state.fleet.vehicles[1].native == 1 and state.fleet.players[1].mode == 'walk'");
}

#[test]
fn traffic_completes_turns_and_waits_for_boarding_at_intersections() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut g = LuaGame::load(&dir, &Overrides { players: Some(3), seed: Some(1948), ..Default::default() }, None).unwrap();
    g.echo = false;
    let count: usize = g.luau("return #state.fleet.traffic").unwrap().parse().unwrap();
    assert_eq!(count, 12);
    let parked: usize = g.luau("return #state.fleet.vehicles-#state.fleet.traffic-2").unwrap().parse().unwrap();
    assert!(parked >= 25);
    eprintln!("Fleet starts with {parked} parked cars and {count} autonomous drivers");
    assert_eq!(g.luau("return state.fleet.vehicles[8].kind == 'helicopter' and state.fleet.vehicles[9].kind == 'helicopter'").unwrap(), "true");
    assert_eq!(g.luau("local cars=state.fleet.vehicles; for i,a in cars do for j=i+1,#cars do if vector.magnitude(a.pos-cars[j].pos)<5.9 then return false end end end; return true").unwrap(), "true");
    let mut stops = vec![0; count];
    let mut turns = vec![0; count];
    let mut travel = vec![0.0_f64; count];
    let mut waiting = vec![false; count];
    let mut prev_dir = vec![None; count];
    let mut prev_pos = vec![None; count];
    let mut last = String::new();
    for sample in 0..=240 {
        let rows = g.luau("local t={} for _,c in state.fleet.vehicles do if c.auto then table.insert(t,{c.pos.x,c.pos.z,c.yaw,c.speed}) end end return t").unwrap();
        let data: Vec<[f64;4]> = serde_json::from_str(&rows).unwrap();
        assert_eq!(data.len(), count);
        for (i, [x,z,yaw,speed]) in data.into_iter().enumerate() {
            if let Some((px,pz)) = prev_pos[i] { travel[i] += f64::hypot(x-px,z-pz); }
            prev_pos[i] = Some((x,z));
            let on_crossing = |p: f64| (p - (p/56.).round()*56.).abs() < 15.;
            if sample > 8 && speed.abs() < 1.0 && on_crossing(x) && on_crossing(z) { waiting[i] = true; }
            if speed > 3. {
                if waiting[i] { stops[i] += 1; waiting[i] = false; }
                let quarter = yaw / std::f64::consts::FRAC_PI_2;
                if (quarter - quarter.round()).abs() < 0.18 {
                    let dir = (quarter.round() as i32).rem_euclid(4);
                    if prev_dir[i].is_some_and(|old| old != dir) { turns[i] += 1; }
                    prev_dir[i] = Some(dir);
                }
            }
        }
        if sample % 20 == 0 { last = rows; }
        if sample != 240 { for _ in 0..15 { g.tick(&[Controls::default();3]); } }
    }
    eprintln!("Traffic over 60 s: metres {travel:.0?}, stops and restarts {stops:?}, turns {turns:?}, final {last}");
    assert!(g.errors().is_empty(), "{:?}",g.errors());
    for i in 0..count {
        assert!(travel[i] > 145. && stops[i] >= 2 && turns[i] >= 2, "traffic car {i} must progress between intersections");
    }

    // Put a waiting pedestrian at each car's next stop, then press the same
    // controller button a local player uses. Taking one car must leave the
    // other drivers' circuits running.
    let mut taken = [false;3];
    for _ in 0..240 {
        for (slot, owned) in taken.iter_mut().enumerate() {
            if *owned { continue; }
            let id = slot+1;
            let car = format!("state.fleet.vehicles[state.fleet.traffic[{id}]]");
            let stage = format!("local c={car} if math.abs(c.speed)>1 then return false end world.place(state.fleet.players[{id}].body,c.pos+vector.create(2.2*math.cos(c.yaw),.85,-2.2*math.sin(c.yaw))) return true");
            if g.luau(&stage).unwrap() == "true" {
                g.tick(&[Controls::default();3]);
                let mut inputs = [Controls::default();3];
                inputs[slot].pressed = Buttons(Buttons::NORTH);
                g.tick(&inputs);
                assert_eq!(g.luau(&format!("return {car}.owner=={id} and {car}.auto==nil")).unwrap(),"true");
                *owned = true;
            }
        }
        if taken.iter().all(|t| *t) { break; }
        for _ in 0..15 { g.tick(&[Controls::default();3]); }
    }
    assert_eq!(taken,[true;3], "every traffic car must offer a boarding window");
    assert!(g.errors().is_empty(), "{:?}", g.errors());
}

fn traffic_game() -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(2), seed: Some(1948), ..Default::default()
    }, None).unwrap();
    game.echo = false;
    game.luau(r#"
        local fleet=state.fleet
        state.motorist=fleet.vehicles[fleet.traffic[1]]
        -- Stand behind the moving car, in the roadway. A lateral offset
        -- gives us a clean near miss from the same shooter at the same range.
        state.lineUp=function(car,side,away)
            local v=vector.create
            local heading=v(-math.sin(car.yaw),0,-math.cos(car.yaw))
            local right=v(math.cos(car.yaw),0,-math.sin(car.yaw))
            local seat=fleet.players[2]
            world.place(seat.body,car.pos-heading*13+right*side+v(0,.85,0))
            seat.view=car.yaw+(if away then math.pi else 0)
            seat.pitch=-.035
        end
    "#).unwrap();
    game
}

fn traffic_ticks(game: &mut LuaGame, count: usize) {
    for _ in 0..count { game.tick(&[Controls::default();2]); }
    assert!(game.errors().is_empty(), "{:?}",game.logs());
}

fn shoot_from_second_seat(game: &mut LuaGame) {
    let shot=Controls { pressed:Buttons(Buttons::RIGHT_TRIGGER), ..Controls::default() };
    game.tick(&[Controls::default(),shot]);
    assert!(game.errors().is_empty(), "{:?}",game.logs());
}

#[test]
fn drivers_react_to_a_hit_or_close_pass_and_recover_after_the_last_threat() {
    let mut g=traffic_game();
    // Use the clear dock approach here; the obstruction case exercises collisions.
    g.luau("state.motorist=state.fleet.vehicles[state.fleet.traffic[2]]").unwrap();
    traffic_ticks(&mut g,12);
    g.luau(r#"
        local c=state.motorist
        state.lineUp(c,0,false)
        state.fleet.players[2].pistolCooldown=1
    "#).unwrap();
    shoot_from_second_seat(&mut g);
    g.luau(r#"
        assert(not state.combat.players[2].shotNumber and not state.motorist.panic)
        state.fleet.players[2].pistolCooldown=0
        state.lineUp(state.motorist,0,true)
    "#).unwrap();
    shoot_from_second_seat(&mut g);
    g.luau("assert(state.combat.players[2].shotNumber==1 and not state.motorist.panic)").unwrap();
    traffic_ticks(&mut g,28);

    g.luau(r#"
        local c=state.motorist
        state.lineUp(c,0,false)
        local behind=vector.create(math.sin(c.yaw),0,math.cos(c.yaw))
        state.cover=world.spawn("cube",{tag="city",solid=true,pos=c.pos+behind*8+vector.create(0,1.2,0),size=vector.create(5,3,.3)})
    "#).unwrap();
    shoot_from_second_seat(&mut g);
    g.luau(r#"
        assert(state.combat.players[2].shotNumber==2 and not state.motorist.panic)
        world.remove(state.cover)
    "#).unwrap();
    traffic_ticks(&mut g,28);
    g.luau("state.lineUp(state.motorist,-2.3,false); state.beforeDamage=state.motorist.damage.total").unwrap();
    shoot_from_second_seat(&mut g);
    g.luau(r#"
        local f,c=state.fleet,state.motorist
        assert(state.combat.players[2].shotNumber==3 and c.panic,"a shot beside the car should frighten its driver")
        assert(c.damage.total==state.beforeDamage,"the near miss should leave the car intact")
        for _,other in f.vehicles do
            if not other.auto or vector.magnitude(other.pos-c.pos)>100 then assert(not other.panic) end
        end
    "#).unwrap();
    traffic_ticks(&mut g,28);
    g.luau("state.lineUp(state.motorist,0,false); state.beforeDamage=state.motorist.damage.total; state.calmAt=state.motorist.panic.untilTime").unwrap();
    shoot_from_second_seat(&mut g);
    g.luau("local c=state.motorist; assert(c.damage.total>state.beforeDamage and c.panic.untilTime>state.calmAt,\"a direct hit should renew the alarm\")").unwrap();
    traffic_ticks(&mut g,660);
    g.luau("local c=state.motorist; assert(c.auto and c.driverActor and not c.panic,\"a safe driver should resume the circuit\")").unwrap();
}

#[test]
fn a_shot_at_a_car_taken_by_another_seat_leaves_that_player_in_control() {
    let mut g=traffic_game();
    g.luau(r#"
        local c=state.motorist
        local v=vector.create
        local forward=v(-math.sin(c.yaw),0,-math.cos(c.yaw))
        local right=v(math.cos(c.yaw),0,-math.sin(c.yaw))
        -- Leave the native boxes separate but obstruct all four dismount points.
        for i,offset in {right*2.9,-right*2.9,forward*5.2,-forward*5.2} do
            assert(state.combat.cast:car("block-"..i,{pos=c.pos+offset,yaw=c.yaw}))
        end
        world.place(state.fleet.players[1].body,c.pos+right*1.35+v(0,.85,0))
    "#).unwrap();
    traffic_ticks(&mut g,1);
    g.luau(r#"
        local c=state.motorist
        state.originalDriver=state.fleet.drivers.people[tostring(c.index)]
        local p=state.originalDriver
        assert(p.rideId==c.index and c.storyDriver==p.actor and humans.head(p.actor))
    "#).unwrap();
    let board=Controls { pressed:Buttons(Buttons::NORTH), ..Controls::default() };
    g.tick(&[board,Controls::default()]);
    g.luau(r#"
        local c,p=state.motorist,state.originalDriver
        assert(not c.owner and p.rideId==c.index and c.storyDriver==p.actor,
            "a blocked driver must keep the seat until they can step out safely")
        for i=1,4 do assert(state.combat.cast:remove("block-"..i)) end
        world.place(state.fleet.players[1].body,c.pos+vector.create(2.2,.85,0))
        world.place(state.fleet.players[2].body,c.pos+vector.create(-2.2,.85,0))
    "#).unwrap();
    traffic_ticks(&mut g,1);
    // The second player stays outside the shared car to fire the test shot.
    g.tick(&[board,Controls::default()]);
    g.luau(r#"
        local c,p=state.motorist,state.originalDriver
        assert(c.owner==1 and state.fleet.players[2].mode=="walk")
        assert(not c.auto and not c.storyDriver and not p.rideId)
        assert(not p.dead and humans.head(p.actor))
        state.exitFeet=p.pos
        state.lineUp(c,0,false)
    "#).unwrap();
    shoot_from_second_seat(&mut g);
    g.luau("local c=state.motorist; assert(c.damage.total>0 and c.owner==1 and not c.auto and not c.panic)").unwrap();
    traffic_ticks(&mut g,70);
    g.luau("local p=state.originalDriver; assert(not p.dead and humans.head(p.actor) and vector.magnitude(p.pos-state.exitFeet)>.9)").unwrap();
}

#[test]
fn a_threatened_driver_accelerates_and_takes_less_care_around_a_stopped_car() {
    let drive=|under_fire:bool| {
        let mut g=traffic_game();
        traffic_ticks(&mut g,90);
        g.luau(r#"
            local c=state.motorist
            local forward=vector.create(-math.sin(c.yaw),0,-math.cos(c.yaw))
            state.stopped=state.combat.cast:car("obstruction",{pos=c.pos+forward*18,yaw=c.yaw})
            state.lineUp(c,-2.3,false)
        "#).unwrap();
        if under_fire { shoot_from_second_seat(&mut g); } else { traffic_ticks(&mut g,1); }
        let mut peak=0_f64;
        for _ in 0..75 {
            traffic_ticks(&mut g,3);
            let speed:f64=g.luau("return math.abs(state.motorist.speed)").unwrap().parse().unwrap();
            peak=peak.max(speed);
        }
        let damage:f64=g.luau("return state.stopped.damage.total").unwrap().parse().unwrap();
        (peak,damage)
    };
    let (calm_speed,calm_damage)=drive(false);
    let (fleeing_speed,fleeing_damage)=drive(true);
    eprintln!("Stopped-car scenario: peak speeds {calm_speed:.2}/{fleeing_speed:.2} m/s and damage {calm_damage:.3}/{fleeing_damage:.3} (calm/panic)");
    assert!(fleeing_speed>calm_speed+1.5,"peak speeds {fleeing_speed} fleeing, {calm_speed} calm");
    assert!(fleeing_damage>calm_damage+0.025,"parked car damage {fleeing_damage} fleeing, {calm_damage} calm");
}

#[test]
fn an_airborne_grenade_only_frightens_the_driver_when_it_actually_passes_the_car() {
    let mut g=traffic_game();
    traffic_ticks(&mut g,12);
    g.luau(r#"
        local c=state.motorist
        state.lineUp(c,-2.3,false)
        state.fleet.players[2].weapon="launcher"
        local forward=vector.create(-math.sin(c.yaw),0,-math.cos(c.yaw))
        world.spawn("cube",{tag="city",solid=true,pos=c.pos+forward*12+vector.create(-2.3,1.2,0),size=vector.create(4,3,.3)})
    "#).unwrap();
    shoot_from_second_seat(&mut g);
    g.luau("assert(#state.combat.projectiles==1 and not state.motorist.panic)").unwrap();
    for _ in 0..45 {
        traffic_ticks(&mut g,1);
        if g.luau("return state.motorist.panic~=nil").unwrap()=="true" { break; }
    }
    g.luau(r#"
        local c=state.motorist
        assert(c.panic and not c.wrecked and c.damage.total==0)
        assert(#state.combat.projectiles==1,"a passing grenade should alarm the driver before it explodes")
    "#).unwrap();
}

#[test]
fn shots_through_an_open_sightline_hit_the_driver_while_door_metal_takes_the_hit() {
    let mut g=traffic_game();
    g.luau(r#"
        local c=state.motorist
        world.place(state.fleet.players[2].body,c.pos+vector.create(-5,.85,0))
    "#).unwrap();
    traffic_ticks(&mut g,8);
    g.luau(r#"
        local f,c=state.fleet,state.motorist
        local p=f.drivers.people[tostring(c.index)]
        assert(p and p.rideId==c.index and p.actor==c.storyDriver)
        state.testDriver=p
        state.driverShot=function(height)
            local right=vector.create(math.cos(c.yaw),0,-math.sin(c.yaw))
            local start=p.pos-right*4.8
            local seat=f.players[2]
            world.place(seat.body,start+vector.create(0,.85,0))
            seat.view=c.yaw-math.pi/2
            seat.pitch=math.atan2(height-1.25,4.8)
        end
        state.driverShot(.64)
    "#).unwrap();
    shoot_from_second_seat(&mut g);
    g.luau(r#"
        local c,p=state.motorist,state.testDriver
        assert(c.damage.total>0 and p.rideId==c.index and not p.dead,"the lower door should shield its occupant")
    "#).unwrap();
    traffic_ticks(&mut g,24);
    g.luau("state.driverShot(1.15)").unwrap();
    shoot_from_second_seat(&mut g);
    g.luau(r#"
        local c,p=state.motorist,state.testDriver
        assert(p.dead and not p.rideId and not c.storyDriver and not c.auto,"the side window gives a clear shot at its driver")
        assert(p.corpse==p.actor and state.combat.players[2].defeats==1,"the seated character keeps their ragdoll when hit")
    "#).unwrap();
}

#[test]
fn a_living_driver_gets_out_before_their_burning_car_explodes() {
    let mut g=traffic_game();
    traffic_ticks(&mut g,16);
    g.luau(r#"
        local c=state.motorist
        state.testDriver=state.fleet.drivers.people[tostring(c.index)]
        assert(state.testDriver.rideId==c.index)
        c.damage.total=.81
        state.lineUp(c,0,false)
    "#).unwrap();
    shoot_from_second_seat(&mut g);
    g.luau("assert(state.motorist.burnRemaining>0 and not state.testDriver.dead)").unwrap();
    traffic_ticks(&mut g,155);
    g.luau(r#"
        local c,p=state.motorist,state.testDriver
        assert(c.burnRemaining>0 and not c.wrecked and not c.auto)
        assert(not p.rideId and not p.dead and humans.head(p.actor) and vector.magnitude(p.pos-c.pos)>3)
    "#).unwrap();
}

#[test]
fn threatened_traffic_rolls_through_its_usual_stop() {
    let run=|threatened:bool| {
        let mut game=traffic_game();
        let mut stopped=false;
        for _ in 0..110 {
            traffic_ticks(&mut game,6);
            if game.luau("local c=state.motorist; return c.driver.waiting>0 and math.abs(c.speed)<.7").unwrap()=="true" {
                stopped=true;
                break;
            }
        }
        assert!(stopped,"driver missed the first routine stop");
        game.luau("state.stopAt=state.motorist.pos; state.lineUp(state.motorist,-2.3,false)").unwrap();
        if threatened { shoot_from_second_seat(&mut game); } else { traffic_ticks(&mut game,1); }
        traffic_ticks(&mut game,80);
        game.luau("return vector.magnitude(state.motorist.pos-state.stopAt)").unwrap().parse::<f64>().unwrap()
    };
    let calm=run(false);
    let fleeing=run(true);
    assert!(calm<1. && fleeing>calm+3.,"intersection travel after 1.35s: {calm:.2} m calm, {fleeing:.2} m frightened");
}

#[test]
fn a_driver_pinned_while_slowing_after_an_escape_leaves_the_car() {
    let mut game=traffic_game();
    traffic_ticks(&mut game,22);
    game.luau(r#"
        local f,c=state.fleet,state.motorist
        local heading=vector.create(-math.sin(c.yaw),0,-math.cos(c.yaw))
        local seat=f.players[2]
        world.place(seat.body,c.pos+heading*16+vector.create(0,.85,0))
        seat.view,seat.pitch=math.atan2(heading.x,heading.z),-.048
        state.runner=f.drivers.people[tostring(c.index)]
    "#).unwrap();
    traffic_ticks(&mut game,1);
    shoot_from_second_seat(&mut game);
    game.luau("assert(state.motorist.panic and state.motorist.driver.step==-1)").unwrap();
    let mut crashed_while_slowing=false;
    for _ in 0..135 {
        traffic_ticks(&mut game,7);
        // Once the panic is over and the driver slows down, a parked car stands
        // across the lane just ahead. (Before 27 November the slippery cars ran wide out of
        // the next corner by themselves; a road car now makes that corner.)
        game.luau(r#"
            local c=state.motorist
            if not c.panic and not state.blocker and math.abs(c.speed)>6 then
                local heading=vector.create(-math.sin(c.yaw),0,-math.cos(c.yaw))
                state.blocker=vehicles.spawn(c.pos+heading*7,c.yaw+math.pi/2)
            end
        "#).unwrap();
        let crashed=game.luau("local c=state.motorist; return not c.panic and c.damage.total>.20").unwrap();
        if crashed=="true" { crashed_while_slowing=true; }
        if game.luau("return state.runner.rideId==nil").unwrap()=="true" { break; }
    }
    assert!(crashed_while_slowing);
    game.luau("assert(not state.runner.dead and not state.runner.rideId and not state.motorist.auto)").unwrap();
}

#[test]
fn cape_gravel_tires_climb_the_same_ridge_as_walking_and_story_markers() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut g = LuaGame::load(&dir, &Overrides { seed: Some(1948), ..Default::default() }, None).unwrap();
    let gate = serde_json::json!({"id":"ridge","title":"Mariner Wood","cast":[],
        "steps":[{"op":"checkpoint","pos":[-591,0,-68.16],"text":"Climb the pass"}]});
    assert_eq!(g.apply_story_data(gate).unwrap(), "Mariner Wood");
    g.luau(r#"
        local start=state.story.target
        assert(start.y>12 and start.y<13)
        local down=vector.create(0,-1,0)
        local floor=world.raycast(start+vector.create(0,3,0),down,5,{tag="city"})
        assert(floor and math.abs(floor.point.y-start.y)<.015)
        state.testRallyCar=vehicles.spawn(start,math.atan2(24.39,.66))
        vehicles.drive(state.testRallyCar,{throttle=1})
    "#).unwrap();
    // The stock compact is a front-wheel-drive road car on road-tyre gravel
    // grip: like a driver, hold the heading up the pass while it climbs.
    let mut climb_ticks = 0;
    for _ in 0..600 {
        g.luau(r#"
            local c=vehicles.get(state.testRallyCar)
            local want=math.atan2(24.39,.66)
            local err=(c.rot.y-want+math.pi)%(2*math.pi)-math.pi
            vehicles.drive(state.testRallyCar,{throttle=1,steer=math.clamp(err*3,-1,1)})
        "#).unwrap();
        g.tick(&[Controls::default()]);
        climb_ticks += 1;
        if g.luau("return vehicles.get(state.testRallyCar).pos.x < -603").unwrap()=="true" { break; }
    }
    eprintln!("Mariner Wood climb took {climb_ticks} ticks");
    let sample = g.luau(r#"
        local car=vehicles.get(state.testRallyCar)
        local ground=world.raycast(car.pos+vector.create(0,2,0),vector.create(0,-1,0),4,{tag="city"})
        assert(car.pos.x< -603 and ground and car.pos.y>14)
        assert(car.pos.y-ground.point.y>.05 and car.pos.y-ground.point.y<.75)
        assert(car.contact>.4 and car.loose>.4, "expected gravel under the tyres")
        return {x=car.pos.x,height=ground.point.y,loose=car.loose,contact=car.contact}
    "#).unwrap();
    eprintln!("Mariner Wood climb: {sample}");
    g.luau(r#"
        local p=state.fleet.players[1]
        p.view=math.atan2(24.39,.66)
        world.place(p.body,state.story.target+vector.create(0,.85,0))
    "#).unwrap();
    for _ in 0..100 { g.tick(&[Controls { mv:[0.,1.], ..Default::default() }]); }
    g.luau(r#"
        local p=state.fleet.players[1]
        local floor=world.raycast(p.pos+vector.create(0,2,0),vector.create(0,-1,0),4,{tag="city"})
        assert(p.pos.x< -595 and p.pos.y>13 and floor and math.abs(p.pos.y-floor.point.y)<.06)
    "#).unwrap();
    assert!(g.errors().is_empty(), "{:?}",g.errors());
}


#[test]
fn live_gravel_width_changes_the_surface_under_a_cars_wheels() {
    let dir=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game=LuaGame::load(&dir,&Overrides {seed:Some(1948),..Default::default()},None).unwrap();
    let idle=[Controls::default()];
    game.tick(&idle);
    let spawn=r#"
        local ground=world.raycast(vector.create(-603,35,-64.3),vector.create(0,-1,0),40,{tag="city"})
        assert(ground)
        state.probeCar=vehicles.spawn(ground.point,math.atan2(24.39,.66))
        vehicles.drive(state.probeCar,{throttle=.2})
    "#;
    game.luau(spawn).unwrap();
    for _ in 0..25 { game.tick(&idle); }
    let before=game.luau(r#"
        local p=vehicles.get(state.probeCar)
        assert(p.contact>.4 and p.soft>.6 and p.loose<.2,"should start on grass")
        vehicles.remove(state.probeCar)
        return {soft=p.soft,loose=p.loose,contact=p.contact}
    "#).unwrap();
    game.luau(r#"
        local edit=get_layout()
        edit.rally.width=12
        assert(apply_layout(edit))
        assert(world.get(world.find("west-cape")[1]).shape=="mesh")
    "#).unwrap();
    game.luau(spawn).unwrap();
    for _ in 0..25 { game.tick(&idle); }
    let after=game.luau(r#"
        local p=vehicles.get(state.probeCar)
        assert(p.contact>.4 and p.loose>.6 and p.soft<.2,"should now be on gravel")
        return {soft=p.soft,loose=p.loose,contact=p.contact}
    "#).unwrap();
    eprintln!("Same wheel position before {before} after {after}");
    assert!(game.errors().is_empty(),"{:?}",game.errors());
}

#[test]
fn reversing_sedan_headlight_stays_ahead_of_its_interpolated_bumper() {
    use glam::Vec3;

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(2), seed: Some(1948), ..Default::default()
    }, None).unwrap();
    let idle = Controls::default();
    let car: u32 = game.luau(r#"
        local car=state.fleet.vehicles[4]
        world.place(state.fleet.players[1].body,car.pos+vector.create(3.6,.85,9))
        world.place(state.fleet.players[2].body,car.pos+vector.create(1.25,.85,0))
        state.clock.hour=5.75
        return car.body
    "#).unwrap().parse().unwrap();
    game.tick(&[idle, idle]);
    game.tick(&[idle, Controls { pressed: Buttons(Buttons::NORTH), ..idle }]);
    game.luau("assert(state.fleet.players[1].mode=='walk' and state.fleet.vehicles[4].owner==2)").unwrap();

    let mut previous = game.core().world.get(car).unwrap().world_pose();
    let start_forward = previous.0 * Vec3::NEG_Z;
    let local_mount = Vec3::new(0., 0.31, -2.29);
    let local_aim = Vec3::new(0., -0.13, -1.).normalize();
    let mut reversed_fast = false;
    let mut turned = false;
    for tick in 0..161 {
        let steer = if (90..151).contains(&tick) { -0.16 } else { 0.0 };
        game.tick(&[idle, Controls { mv: [steer, -1.0], ..idle }]);
        let core = game.core();
        assert_eq!(core.spots.len(), 1);
        assert_eq!(core.spots[0].parent, Some(car));
        let (rot, pos) = core.world.get(car).unwrap().world_pose();
        reversed_fast |= (pos - previous.1).dot(rot * Vec3::Z) * core.tick_rate > 9.4;
        turned |= (rot * Vec3::NEG_Z).distance(start_forward) > 0.08;
        for alpha in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let drawn_rot = previous.0.slerp(rot, alpha);
            let drawn_pos = previous.1.lerp(pos, alpha);
            let beam = core.render_spots(alpha).next().expect("second seat's headlight");
            assert!(beam.pos.distance(drawn_pos + drawn_rot * local_mount) < 0.001,
                "beam slipped behind the drawn nose at tick {tick}, alpha {alpha}");
            assert!(beam.dir.distance(drawn_rot * local_aim) < 0.001,
                "beam did not follow the tilted body at tick {tick}, alpha {alpha}");
            assert!((0.0..beam.range).contains(&(-beam.pos.y / beam.dir.y)),
                "the light should reach the road");
        }
        previous = (rot, pos);
    }
    assert!(reversed_fast && turned, "exercise reverse at 34 km/h through a turn");
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

#[test]
fn shipped_trees_use_the_vegetation_cook_and_fit_the_city_triangle_budgets() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto/assets/plants");
    for (suffix, tier, stand_cap, trail_cap, street_cap) in [
        ("", "standard", 14_270, 3_048, 7_294),
        ("-low", "phone", 1_810, 468, 256),
    ] {
        let mut scene = render::Scene::default();
        let mut forest = std::collections::BTreeSet::new();
        let mut oaks = std::collections::BTreeSet::new();
        for (name, ext, cap) in [
            ("forest-stand", "glb", stand_cap),
            ("forest-stand-b", "gltf", stand_cap),
            ("trail-copse", "gltf", trail_cap),
            ("street-tree", "glb", street_cap),
            ("street-tree-b", "gltf", street_cap),
            ("street-tree-c", "gltf", street_cap),
            ("slope-tree", "gltf", street_cap),
            ("slope-tree-b", "gltf", street_cap),
            ("slope-tree-c", "gltf", street_cap),
        ] {
            let path = root.join(format!("{name}{suffix}.{ext}"));
            assets::gltf::read(&mut scene, &path).unwrap();
            let bytes = std::fs::read(path).unwrap();
            let json = if ext == "glb" {
                assert_eq!(&bytes[..4], b"glTF");
                let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
                &bytes[20..20 + len]
            } else {
                bytes.as_slice()
            };
            let doc: serde_json::Value = serde_json::from_slice(json).unwrap();
            let cook = &doc["asset"]["extras"]["warpVegetation"];
            assert_eq!(cook["tier"], tier, "{name}{suffix} needs a {tier} cook");
            assert_eq!(cook["trees"].as_array().unwrap().len(), if name.contains("-tree") { 1 } else { 3 });
            for tree in cook["trees"].as_array().unwrap() {
                assert_eq!(tree["source"], "cards", "{name}{suffix}");
                assert_eq!(tree["forms"].as_array().unwrap().len(), assets::woodland::VARIANTS);
            }
            // The same materials travel with both standalone trees and
            // alternate arrangements referencing another GLB's buffer.
            let materials = doc["materials"].as_array().unwrap();
            let trees = cook["trees"].as_array().unwrap().len();
            assert!(materials.iter().filter(|m| m["extras"]["warpBark"].is_number()).count() >= trees);
            assert!(materials.iter().any(|m| m["alphaMode"] == "MASK"
                && m["doubleSided"] == true && m["extras"]["warpThinFoliage"] == true));
            if name.starts_with("slope-tree") {
                assert_eq!(doc["nodes"].as_array().unwrap().len(), 1, "no paving on a slope");
            }
            let nodes = doc["nodes"].as_array().unwrap();
            if name.starts_with("forest-stand") {
                forest.extend(nodes.iter().take(15).map(|n| n["mesh"].as_u64().unwrap()));
            } else if name.contains("-tree") {
                oaks.insert(nodes[0]["mesh"].as_u64().unwrap());
            }
            let mut triangles = 0;
            for node in nodes {
                let Some(mesh) = node["mesh"].as_u64() else { continue };
                for prim in doc["meshes"][mesh as usize]["primitives"].as_array().unwrap() {
                    let index = prim["indices"].as_u64().unwrap() as usize;
                    triangles += doc["accessors"][index]["count"].as_u64().unwrap() / 3;
                }
            }
            assert!(triangles > 0 && triangles <= cap, "{name}{suffix}: {triangles} triangles, budget {cap}");
        }
        assert_eq!(forest.len(), 3 * assets::woodland::VARIANTS);
        assert_eq!(oaks.len(), assets::woodland::VARIANTS);
        assert_eq!(scene.textures.len(), 4, "share one atlas per species across arrangements");
        for t in &scene.textures {
            if tier == "standard" {
                let map = t.normal.as_ref().expect("standard foliage needs its blade pivots");
                assert_eq!(map.dimensions(), (512, 512));
                assert!(map.pixels().any(|p| p[2] > 0 && p[0] != 128 && p[1] != 128));
            } else {
                assert!(t.normal.is_none(), "phone foliage keeps just its albedo");
            }
        }
    }
}

/// Put the actual starter cars on three parallel lanes and play back identical controls.
#[test]
fn street_fleet_models_have_distinct_repeatable_handling() {
    let drive = || {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
        let mut game = LuaGame::load(&dir, &Overrides { seed: Some(1948), players: Some(2), ..Default::default() }, None).unwrap();
        game.tick(&[Controls::default(); 2]);
        assert!(game.errors().is_empty(), "{:?}", game.errors());
        game.luau(r#"
            local f=state.fleet
            assert(f.players[1].nearbyModel=="sedan" and f.players[2].nearbyModel=="sport")
            local present={}
            for _,i in f.traffic do present[f.vehicles[i].modelId]=true end
            assert(present.wagon and present.sport and present.sedan)
            local v=vector.create
            vehicles.set_static_region("fleet-course",{},{{pos=v(2000,-.5,-200),size=v(200,1,700)}})
            assert(not pcall(vehicles.profile,"typo",{weigth=1}))
            assert(not pcall(vehicles.profile,"bad",{mass=0}))
            assert(not pcall(vehicles.profile,"bad",{gears={}}))
            assert(not pcall(vehicles.spawn,v(0,0,0),0,"missing"))
            for i,model in {"sedan","sport","wagon"} do
                local car=f.vehicles[i]
                assert(car.modelId==model)
                vehicles.relocate(car.native,v(2000+10*i,0,0),0)
                vehicles.drive(car.native,{throttle=1})
            end
            for _=1,360 do vehicles.step(1/60) end
            local speed={}
            for i=1,3 do speed[i]=vehicles.get(f.vehicles[i].native).speed end
            assert(speed[2]>speed[1]+.7 and speed[1]>speed[3]+.7,
                string.format("six-second acceleration: sedan %.2f sport %.2f wagon %.2f",unpack(speed)))
            for i=1,3 do vehicles.drive(f.vehicles[i].native,{steer=.27,throttle=.3}) end
            for _=1,45 do vehicles.step(1/60) end
            local trace={}
            for i=1,3 do
                local car=vehicles.get(f.vehicles[i].native)
                table.insert(trace,string.format("%.6f/%.6f/%.6f",speed[i],car.rot.y,car.pos.z))
            end
            return table.concat(trace,",")
        "#).unwrap()
    };
    let first=drive();
    assert_eq!(drive(), first);
    println!("six-second speeds (m/s), yaw after steering (rad), final z (m), sedan/sport/wagon: {first}");
}

/// Floored with full lock from a standstill, every street car drives a brisk
/// circle (the driving aids must not bog it down), and a straight launch puts
/// the Comet Sport ahead of the others to 50 and 100 km/h.
#[test]
fn every_street_car_floored_at_full_lock_drives_a_brisk_circle_and_launches_quickly() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides { seed: Some(1948), players: Some(2), ..Default::default() }, None).unwrap();
    game.tick(&[Controls::default(); 2]);
    assert!(game.errors().is_empty(), "{:?}", game.errors());
    let report = game.luau(r#"
        local f=state.fleet
        local v=vector.create
        -- Flat pads far from the city, one per car, so the cars never meet.
        vehicles.set_static_region("circle-pads",{},{{pos=v(2000,-.5,0),size=v(400,1,400)}})
        local out={}
        for i,model in {"sedan","sport","wagon"} do
            assert(f.vehicles[i].modelId==model and f.vehicles[i].assists)
            for _,steer in {1,-1} do
                -- A fresh chassis at rest, with the street car's driving aids on.
                local car={native=vehicles.spawn(v(1900+60*i,0,steer*60),0,model)}
                vehicles.drive(car.native,{throttle=1,steer=steer})
                local slow,sum,n,yaw,last=math.huge,0,0,0,vehicles.get(car.native).rot.y
                local trace={}
                for tick=1,600 do
                    vehicles.step(1/60)
                    local p=vehicles.get(car.native)
                    local d=p.rot.y-last
                    if d>math.pi then d-=2*math.pi elseif d< -math.pi then d+=2*math.pi end
                    yaw+=math.abs(d); last=p.rot.y
                    if tick>180 then slow=math.min(slow,p.speed); sum+=p.speed; n+=1 end
                    if tick%30==0 then table.insert(trace,string.format("%.1f",p.speed)) end
                end
                print(model,steer,table.concat(trace," "))
                local mean=sum/n
                -- 25 km/h never drops below 20 km/h once it is going.
                assert(mean>7 and slow>5.5,string.format("%s steer %d circles at mean %.2f, min %.2f m/s",model,steer,mean,slow))
                assert(yaw>2.5*math.pi,string.format("%s steer %d turned only %.1f rad in 10 s (under 1.25 laps)",model,steer,yaw))
                table.insert(out,string.format("%s circle %d: mean %.1f min %.1f m/s, %.1f laps",model,steer,mean,slow,yaw/(2*math.pi)))
                vehicles.remove(car.native)
            end
            local car={native=vehicles.spawn(v(1900+60*i,0,-150),0,model)}
            vehicles.drive(car.native,{throttle=1})
            local t50,t100
            for tick=1,900 do
                vehicles.step(1/60)
                local s=vehicles.get(car.native).speed*3.6
                if not t50 and s>=50 then t50=tick/60 end
                if not t100 and s>=100 then t100=tick/60; break end
            end
            assert(t50 and t100,model.." never reached 100 km/h")
            out[model]={t50,t100}
            table.insert(out,string.format("%s 0-50 %.2f s, 0-100 %.2f s",model,t50,t100))
        end
        local s,a,w=out.sport,out.sedan,out.wagon
        assert(s[1]<=2.15 and s[2]<=5.2,string.format("Comet Sport 0-50 %.2f s, 0-100 %.2f s",s[1],s[2]))
        assert(s[1]<a[1] and s[1]<w[1] and s[2]<a[2] and s[2]<w[2],"the Comet Sport launches quickest")
        return table.concat(out,"\n")
    "#).unwrap();
    println!("{report}");
}

/// Every seated driver's head fits under their car's roof, the low Comet
/// Sport included: a ray up from the top of the head meets the roof's skin.
#[test]
fn seated_drivers_heads_stay_under_the_roof_of_every_car_model() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides { seed: Some(1948), players: Some(2), ..Default::default() }, None).unwrap();
    for _ in 0..30 { game.tick(&[Controls::default(); 2]); }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
    let report = game.luau(r#"
        local f=state.fleet
        local v=vector.create
        local out,seen,bad={},{},{}
        for id,person in f.drivers.people do
            local car=f.vehicles[tonumber(id)]
            local head=car and person.pose=="sit" and humans.head(person.actor)
            if head then
                -- The head joint is the middle of the skull; its top is 13 cm up.
                local top=head+v(0,.13,0)
                local up=vehicles.raycast(car.native,car.contactProfile,top,v(0,1,0),2)
                local clear=up or -1
                seen[car.modelId]=true
                table.insert(out,string.format("%s %s head top %.2f m over the car, %.3f m under the roof",car.modelId,id,top.y-car.pos.y,clear))
                if not up or up<.02 then table.insert(bad,out[#out]) end
            end
        end
        assert(seen.sedan and seen.sport and seen.wagon,"drivers in every model")
        return table.concat(out,"\n").."\nBAD\n"..table.concat(bad,"\n")
    "#).unwrap();
    println!("{report}");
    assert!(report.ends_with("BAD\n"), "{report}");
}

/// The contact profiles describe the outer shell, not the inner lining.
/// Check the seated officers against the lower edge of the roof over each
/// seat in the shipped meshes, including when one side is up on a kerb.
#[test]
fn seated_officers_and_caps_clear_the_lining_of_a_moving_or_banked_car() {
    use glam::Vec3;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(2), seed: Some(1948), ..Default::default()
    }, None).unwrap();
    game.echo = false;
    let idle = Controls::default();
    for _ in 0..6 { game.tick(&[idle; 2]); }
    game.luau(r#"
        local v=vector.create
        vehicles.set_static_region("cabins",{},{{pos=v(2000,-.5,0),size=v(400,1,400)},
            {pos=v(2002,.08,0),size=v(4,.16,200)}})
    "#).unwrap();
    for (model, ceiling, seat_x) in [("sedan", 1.37, 0.44), ("sport", 1.23, 0.416), ("wagon", 1.47, 0.414)] {
        let ids: [u32; 5] = serde_json::from_str(&game.luau(&format!(r#"
            local f,p=state.fleet,state.population
            local car
            for _,c in f.vehicles do
                if c.modelId=="{model}" and not c.auto and not c.driverActor then car=c; break end
            end
            if state.previousCar then
                local old=state.previousCar
                old.owner,old.passenger=nil,nil
                vehicles.relocate(old.native,vector.create(1900,0,old.index*5),0)
            end
            state.previousCar=car
            car.owner,car.passenger=1,2
            f.players[1].vehicle,f.players[1].mode=car.index,"drive"
            f.players[2].vehicle,f.players[2].mode=car.index,"ride"
            assert(vehicles.relocate(car.native,vector.create(2040,0,0),.7))
            return {{car.body,p.avatars[1],p.caps[1].parts[2],p.avatars[2],p.caps[2].parts[2]}}
        "#)).unwrap()).unwrap();
        let mut banked = false;
        let mut moving = false;
        let mut prev = Vec3::ZERO;
        for step in 0..185 {
            if step == 30 {
                game.luau("assert(vehicles.relocate(state.previousCar.native,vector.create(2000,.16,0),0))").unwrap();
            }
            if step == 80 {
                game.luau("assert(vehicles.relocate(state.previousCar.native,vector.create(2040,0,0),.7))").unwrap();
            }
            let driver = if step >= 80 { Controls { mv: [0., 1.], ..idle } } else { idle };
            game.tick(&[driver, idle]);
            assert!(game.errors().is_empty(), "{:?}", game.errors());
            let core = game.core();
            let (rot, pos) = core.world.get(ids[0]).unwrap().world_pose();
            let up = rot * Vec3::Y;
            banked |= (rot * Vec3::X).y.abs() > 0.06;
            moving |= step > 90 && pos.distance(prev) * core.tick_rate > 3.;
            prev = pos;
            for (i, pair) in ids[1..].chunks_exact(2).enumerate() {
                let head = core.humans.head(pair[0]).unwrap();
                let cap = core.world.get(pair[1]).unwrap();
                let (hat, crown) = cap.world_pose();
                assert!(cap.visible && crown.distance(head) < 0.1, "{model} seat {i} cap");
                let local = rot.conjugate() * (head - pos);
                let x = if i == 0 { -seat_x } else { seat_x };
                assert!((local.x - x).abs() < 0.03, "{model} seat {i} shifted to {local}");
                // Project the cap's tilted ellipsoid onto chassis up. The
                // mesh origin is 33 cm above the nominal road surface.
                let radius = (hat.conjugate() * up * cap.size * 0.5).length();
                let top = 0.33 + (local.y + 0.13).max(up.dot(crown - pos) + radius);
                assert!((ceiling - 0.2..ceiling).contains(&top), "{model} seat {i} tick {step}: {top}");
                for foot in ["foot_l", "foot_r"] {
                    let ankle = core.humans.joint(pair[0], foot).unwrap();
                    let height = 0.33 + up.dot(ankle - pos);
                    assert!(height > 0.24, "{model} seat {i} tick {step} {foot} at {height} m");
                }
            }
        }
        assert!(banked && moving, "{model} banked={banked} moving={moving}");
    }
}

