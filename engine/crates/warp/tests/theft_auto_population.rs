//! Ambient Warp Humans follow shared street schedules and streamed room furniture.
use app::{Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn eval(game: &mut LuaGame, code: &str) -> String {
    game.luau(code).unwrap_or_else(|e| panic!("{code}\n{e}"))
}

fn tick(game: &mut LuaGame, count: usize) {
    for _ in 0..count { game.tick(&[Controls::default(); 4]); }
    assert!(game.errors().is_empty(), "{:?}", game.logs());
}

fn load(seats: usize, seed: u64) -> LuaGame {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&folder, &Overrides {
        players: Some(seats), seed: Some(seed), ..Default::default()
    }, None).unwrap();
    game.echo = false;
    tick(&mut game, 36);
    game
}

#[test]
fn downtown_draws_a_full_crowd_from_deterministic_sidewalk_schedules() {
    let sample = |seed| {
        let mut game = load(1, seed);
        eval(&mut game, r#"
            local p = state.population
            local seat = state.fleet.players[1]
            local close, active = 0, 0
            for id, actor in p.pedestrians.active do
                local c = p.residents[id]
                local distance = vector.magnitude(c.pos - seat.pos)
                if distance < 18 then close += 1 end
                assert(not c.building and distance < 75 and humans.head(actor))
                active += 1
            end
            -- Nobody outside the fitted set stands nearer than the farthest
            -- fitted person: detail never skips a nearer resident.
            local farthest, nearestCoarse = 0, math.huge
            for id, c in p.residents do
                if c.building or c.active == false then continue end
                if c.role=="neighbour" then assert(math.abs(c.pos.y-state.city.parks[1].y)<.001) end
                local d = vector.magnitude(c.pos - seat.pos)
                if p.pedestrians.active[id] then farthest = math.max(farthest, d)
                elseif d < 72 then nearestCoarse = math.min(nearestCoarse, d) end
            end
            assert(farthest <= nearestCoarse*1.12, `fitted to {farthest} m with a silhouette at {nearestCoarse} m`)
            assert(p.streetCount > 650 and active >= 16 and active <= 40 and close >= 4, `{active} fitted, {close} close`)
            state.reach = {farthest, nearestCoarse}
            assert(state.interiors.count == 0 and next(p.rooms) == nil)
            local routes = {}
            for i = 1, 6 do routes[i] = {p.residents[i].pos, p.residents[i].yaw} end
            return {p.streetCount, active, close, routes, state.reach}
        "#)
    };
    let current = sample(1948);
    assert_eq!(current, sample(1948));
    assert_ne!(current, sample(2075));
    let stats: serde_json::Value = serde_json::from_str(&current).unwrap();
    eprintln!("{} outdoor residents, {} live, {} within 18 m, fitted to {} m", stats[0], stats[1], stats[2], stats[4]);
}

#[test]
fn multiple_visitors_share_workers_and_four_rooms_get_moving_residents() {
    let mut game = load(4, 1948);
    eval(&mut game, r#"
        state.testRooms = {}
        for _, b in state.city.buildings do
            if b.kind=="hotel" and not state.testRooms[1] then state.testRooms[1]=b
            elseif b.kind=="office" and not state.testRooms[2] then state.testRooms[2]=b
            elseif b.kind=="warehouse" and not state.testRooms[3] then state.testRooms[3]=b
            elseif b.kind=="office" and not state.testRooms[4] then state.testRooms[4]=b end
        end
        for i=1,2 do
            world.place(state.fleet.players[i].body,state.testRooms[1].door + vector.create(i-.5,.85,2.5))
        end
    "#);
    tick(&mut game, 2);
    eval(&mut game, r#"
        local b, p = state.testRooms[1], state.population
        assert(state.interiors.count==1 and #p.rooms[b.id]==#state.interiors.activities[b.id])
        state.hotelIdentities = {}
        for _, idx in p.rooms[b.id] do
            local actor = p.pedestrians.active[idx]
            if actor then state.hotelIdentities[idx] = actor end
        end
        assert(next(state.hotelIdentities))
        for i, b in state.testRooms do
            world.place(state.fleet.players[i].body, b.door + vector.create(0,.85,2.5))
        end
    "#);
    tick(&mut game, 2);
    eval(&mut game, r#"
        for i, b in state.testRooms do
            world.place(state.fleet.players[i].body, b.door + vector.create(0,.85,-3))
        end
    "#);
    tick(&mut game, 32);
    let occupants = eval(&mut game, r#"
        local p = state.population
        local counts = {}
        state.walkers = {}
        local reused = 0
        for idx, old in state.hotelIdentities do
            if p.pedestrians.active[idx]==old then reused+=1 end
        end
        assert(reused >= 3, "the first visitor's neighbours keep their actors as other seats move")
        for i, b in state.testRooms do
            assert(state.fleet.players[i].building==b.id)
            local count, seated, walkers = 0, 0, 0
            for _, idx in p.rooms[b.id] do
                local c, actor = p.residents[idx], p.pedestrians.active[idx]
                if actor then
                    assert(humans.head(actor) and c.building==b.id)
                    if c.action=="sit" then
                        local hips = humans.joint(actor,"hips")
                        assert(hips and hips.y < c.pos.y + .90, "seated resident's hips are lowered")
                        seated+=1
                    elseif c.delta then
                        state.walkers[idx] = c.pos
                        walkers+=1
                    end
                    count+=1
                end
            end
            assert(count>=6 and walkers>=1)
            if b.kind~="warehouse" then assert(seated>=1) end
            counts[i]=count
        end
        return counts
    "#);
    tick(&mut game, 300);
    eval(&mut game, r#"
        local moved=0
        for idx, old in state.walkers do
            if vector.magnitude(state.population.residents[idx].pos-old)>.7 then moved+=1 end
        end
        assert(moved>=4, "indoor workers should walk their assigned aisles")
        state.hotelIds = state.population.rooms[state.testRooms[1].id]
        state.hotelActors = {}
        for _, idx in state.hotelIds do
            table.insert(state.hotelActors,state.population.pedestrians.active[idx])
        end
        player_left(players.get(1))
    "#);
    tick(&mut game, 3);
    eval(&mut game, r#"
        assert(state.population.rooms[state.testRooms[1].id]==nil and state.interiors.count==3)
        for _, idx in state.hotelIds do assert(state.population.residents[idx]==nil) end
        for _, actor in state.hotelActors do assert(humans.head(actor)==nil) end
        for i=2,4 do player_left(players.get(i)) end
    "#);
    tick(&mut game, 30);
    eval(&mut game, r#"
        assert(next(state.population.rooms)==nil and next(state.population.pedestrians.active)==nil)
        assert(humans.room("resident")==40 and humans.room("local")==3 and humans.room("partner")==1)
        assert(state.interiors.count==0)
    "#);
    eprintln!("Assigned indoor residents across four split-screen rooms: {occupants}");
}

#[test]
fn people_are_visible_through_a_window_and_unload_when_the_observer_walks_away() {
    let mut game = load(1, 1948);
    eval(&mut game, r#"
        for _, b in state.city.buildings do
            if b.kind=="office" and b.x>0 and b.z<0 then state.displayOffice=b; break end
        end
        local b, seat = state.displayOffice, state.fleet.players[1]
        seat.view = math.pi/2
        world.place(seat.body, vector.create(b.x+b.w/2+2,b.y+.85,b.z+1.4))
    "#);
    tick(&mut game, 26);
    eval(&mut game, r#"
        local b, p, seat = state.displayOffice, state.population, state.fleet.players[1]
        assert(seat.nearRoom==b.id and not seat.building and not seat.doorway)
        state.windowActors = {}
        for _, idx in p.rooms[b.id] do
            local actor = p.pedestrians.active[idx]
            if actor then table.insert(state.windowActors,actor) end
        end
        assert(#state.windowActors >= 6, "a lone observer outside the glass must see people indoors")
    "#);
    let away = Controls { mv: [0., -1.], ..Default::default() };
    for _ in 0..150 { game.tick(&[away]); }
    assert!(game.errors().is_empty(), "{:?}", game.logs());
    eval(&mut game, r#"
        local b, p = state.displayOffice, state.population
        assert(state.fleet.players[1].pos.x>b.x+b.w/2+7)
        assert(not p.rooms[b.id] and state.interiors.count==0)
        for _, actor in state.windowActors do assert(not humans.head(actor)) end
        for idx in p.pedestrians.active do assert(not p.residents[idx].building) end
    "#);
}

#[test]
fn walking_between_views_preserves_one_body_and_appearance_per_resident() {
    for seats in 1..=4 {
        let mut game = load(seats, 1948);
        let read = |game: &mut LuaGame, expr: &str| -> Vec<u32> {
            serde_json::from_str(&eval(game, expr)).unwrap()
        };
        let initial = read(&mut game, r#"
            local p, nearest, distance = state.population, nil, math.huge
            local viewer = state.fleet.players[1].pos
            for id, actor in p.pedestrians.active do
                local c = p.residents[id]
                local d = vector.magnitude(c.pos - viewer)
                if c.path and d < distance then nearest, distance = id, d end
            end
            state.tracked = nearest
            local c = p.residents[nearest]
            local looks = {}
            for _, row in p.street do looks[row.look] = true end
            local count=0
            for _ in looks do count += 1 end
            assert(count==72)
            for i=1,#p.street-1 do assert(p.street[i].look~=p.street[i+1].look) end
            local fitted = 0
            for _ in p.pedestrians.active do fitted += 1 end
            return {nearest, p.pedestrians.active[nearest], c.look, p.streetCount, fitted}
        "#);
        let (id, actor, look) = (initial[0] as usize, initial[1], initial[2] as usize);
        {
            let core = game.core();
            assert_eq!(core.humans.people[&actor].look, look);
            assert!(core.humans.distant_pose("resident", id, 1.).is_none());
            let distant = (1..=initial[3] as usize).filter(|&i| core.humans.distant_pose("resident", i, 1.).is_some()).count();
            assert_eq!(distant, (initial[3] - initial[4]) as usize);
        }
        eval(&mut game, r#"
            for _, seat in state.fleet.players do world.place(seat.body, vector.create(147,.12+.85,150)) end
        "#);
        tick(&mut game, 28);
        let (start, background_look) = game.core().humans.distant_pose("resident", id, 1.).unwrap();
        assert_eq!(background_look, look);
        // This gait advances between the low-frequency roster updates.
        tick(&mut game, 6);
        let (end, _) = game.core().humans.distant_pose("resident", id, 1.).unwrap();
        assert!(end.distance(start) < 0.28);
        eval(&mut game, r#"
            local c = state.population.residents[state.tracked]
            world.place(state.fleet.players[1].body,c.pos+vector.create(0,.85,0))
        "#);
        tick(&mut game, 27);
        let handle = read(&mut game, "return {state.population.pedestrians.active[state.tracked]}")[0];
        let core = game.core();
        assert_ne!(handle, actor);
        assert_eq!(core.humans.people[&handle].look, look);
        assert!(core.humans.distant_pose("resident", id, 1.).is_none());
        assert!(core.humans.people[&handle].pos.distance(end) < 1.15);
    }
}

#[test]
fn residents_finish_different_shifts_away_from_observers() {
    let mut game = load(1, 1948);
    let sample = |g: &mut LuaGame, hour: f32| -> usize {
        eval(g, &format!("state.clock.hour={hour}; state.population.selectionIn=0"));
        tick(g, 1);
        eval(g, r#"
            local count=0
            for _,c in state.population.street do if c.active then count+=1 end end
            return count
        "#).parse().unwrap()
    };
    eval(&mut game, r#"
        local p, viewer = state.population, state.fleet.players[1].pos
        state.kept = {}
        for id,c in p.street do
            if not c.night and vector.magnitude(c.pos-viewer)<60 then table.insert(state.kept,id) end
        end
        assert(#state.kept>=4)
    "#);
    let counts: Vec<_> = [17.9, 18.5, 19.0, 19.5, 20.0, 20.5, 21.1].into_iter().map(|h| sample(&mut game,h)).collect();
    assert!(counts.windows(2).all(|p| p[0] > p[1]), "{counts:?}");
    eval(&mut game, "for _,id in state.kept do assert(state.population.street[id].active) end");
    let morning: Vec<_> = [5.2, 6., 7., 8.].into_iter().map(|h| sample(&mut game,h)).collect();
    assert!(morning.windows(2).all(|p| p[0] < p[1]), "{morning:?}");
}

fn trigger_from_second_seat(game: &mut LuaGame, fire: bool) {
    let trigger = if fire { app::Buttons::RIGHT_TRIGGER } else { 0 };
    let shooter = Controls {
        held: app::Buttons(app::Buttons::LEFT_TRIGGER | trigger),
        pressed: app::Buttons(trigger),
        ..Controls::default()
    };
    game.tick(&[Controls::default(), shooter]);
    assert!(game.errors().is_empty(), "{:?}", game.logs());
}

#[test]
fn old_town_walkers_keep_individual_paces_and_space_through_an_alarm() {
    let mut game = load(2, 1948);
    eval(&mut game, r#"
        local v=vector.create
        local seats=state.fleet.players
        world.place(seats[1].body,v(55,.97,112))
        world.place(seats[2].body,v(56,.97,112))
        seats[2].pitch=.75
        -- Measure against the survey, independent of how each person's route
        -- offsets the centre line or reverses on hearing the alarm.
        local legs={}
        for _,loop in state.city.walkLoops do
            if #loop<=4 then continue end
            for i,a in loop do
                local d=loop[i%#loop+1]-a
                table.insert(legs,{a=a,d=d,length=vector.magnitude(d)})
            end
        end
        assert(#legs>20)
        local function nearest(pos)
            local best,length,margin=math.huge,0,0
            for _,leg in legs do
                local f=math.clamp(vector.dot(pos-leg.a,leg.d)/(leg.length*leg.length),0,1)
                local gap=vector.magnitude(pos-(leg.a+leg.d*f))
                if gap<best then best,length,margin=gap,leg.length,math.min(f,1-f)*leg.length end
            end
            return best,length,margin
        end
        local previous,scared={},{}
        local stats={closest=100,branches=0}
        for _,phase in {"walk","run","stop","resume"} do
            stats[phase]={samples=0,pairs=0,short=0,long=0,matched=0,spread=0,slow=100,fast=0}
        end
        function sampleSquare()
            local pop=state.population
            local now={}
            for id in pop.pedestrians.active do
                local c=pop.street[id]
                if not c or not c.path or c.impact or c.dead then continue end
                local gap,length,margin=nearest(c.pos)
                if gap>3 then continue end
                local stride=assert(c.stride,"missing stride on an Old Town walker")
                if c.panic and not scared[id] then
                    if c.panic.link>0 then stats.branches+=1 end
                    assert(c.panic.speed==stride.speed)
                    scared[id]=true
                end
                local phase=if c.pose=="idle" then "stop" elseif c.panic then "run"
                    elseif scared[id] then "resume" else "walk"
                local s=stats[phase]
                s.samples+=1
                if gap>.65 then s.spread+=1 end
                local old=previous[id]
                if old and phase==old.phase and phase~="stop" and margin>1 then
                    local speed=vector.magnitude(c.pos-old.pos)/(pop.elapsed-old.time)
                    local pace=if c.panic then c.panic.speed else c.walkSpeed
                    -- Corners and yielding are allowed. A shared time per leg
                    -- makes speed proportional to length on these uneven lanes.
                    if speed>pace*.72 and speed<pace*1.28 then
                        s.matched+=1
                        s.slow,s.fast=math.min(s.slow,speed),math.max(s.fast,speed)
                        if length<12 then s.short+=1 end
                        if length>15 then s.long+=1 end
                    end
                end
                for other,b in now do
                    local distance=vector.magnitude(c.pos-b.pos)
                    if distance>1.6 then continue end
                    s.pairs+=1
                    if phase~=b.phase then stats[b.phase].pairs+=1 end
                    stats.closest=math.min(stats.closest,distance)
                    assert(distance>=stride.radius+b.radius-.02,
                        `overlap {id}/{other} at {c.pos} ({phase}/{b.phase}), {distance} m`)
                end
                now[id]={pos=c.pos,time=pop.elapsed,radius=stride.radius,phase=phase}
            end
            previous=now
        end
        squareStats=stats
    "#);
    tick(&mut game, 36);
    for _ in 0..35 {
        tick(&mut game, 6);
        eval(&mut game, "sampleSquare()");
    }
    for _ in 0..26 { trigger_from_second_seat(&mut game, false); }
    trigger_from_second_seat(&mut game, true);
    for _ in 0..115 {
        tick(&mut game, 6);
        eval(&mut game, "sampleSquare()");
    }
    let stats = eval(&mut game, "return squareStats");
    eprintln!("Old Town belfry: {stats}");
    let s: serde_json::Value = serde_json::from_str(&stats).unwrap();
    for phase in ["walk", "run", "stop", "resume"] {
        let p = &s[phase];
        assert!(p["samples"].as_u64().unwrap() > 20 && p["pairs"].as_u64().unwrap() > 0, "{phase}: {p}");
        if phase != "stop" {
            assert!(p["short"].as_u64().unwrap() > 10 && p["long"].as_u64().unwrap() > 10, "{phase}: {p}");
            assert!(p["fast"].as_f64().unwrap() - p["slow"].as_f64().unwrap() > 0.4, "{phase}: {p}");
        }
    }
    assert!(s["run"]["spread"].as_u64().unwrap() > 20, "runners stuck to the original lanes: {stats}");
    assert!(s["branches"].as_u64().unwrap() > 0, "nobody used a connecting street: {stats}");
}

#[test]
fn fleeing_walkers_keep_their_place_when_the_observer_leaves_and_returns() {
    let mut game = load(2, 1948);
    eval(&mut game, r#"
        for _,s in state.fleet.players do world.place(s.body,vector.create(56,.97,112)) end
        state.fleet.players[2].pitch=.75
    "#);
    for _ in 0..30 { trigger_from_second_seat(&mut game, false); }
    trigger_from_second_seat(&mut game, true);
    let tracked: Vec<usize> = serde_json::from_str(&eval(&mut game, r#"
        local pop,ids=state.population,{}
        for id,c in pop.street do
            if c.path and c.panic and not c.impact and not c.dead and pop.pedestrians.active[id] then
                table.insert(ids,id)
            end
        end
        runners=ids
        return ids
    "#)).unwrap();
    assert!(tracked.len() >= 5);
    let mut previous = vec![None; tracked.len()];
    let mut returning = 0;
    for frame in 0..130 {
        if frame == 22 || frame == 82 {
            let pos = if frame == 22 { "-78,.97,-30" } else { "56,.97,112" };
            eval(&mut game, &format!("for _,s in state.fleet.players do world.place(s.body,vector.create({pos})) end; state.population.selectionIn=0"));
        }
        tick(&mut game, 1);
        let actors: Vec<u32> = serde_json::from_str(&eval(&mut game, r#"
            local active,ids=state.population.pedestrians.active,{}
            for i,id in runners do ids[i]=active[id] or 0 end
            return ids
        "#)).unwrap();
        let core = game.core();
        for ((&id, last), actor) in tracked.iter().zip(&mut previous).zip(actors) {
            let pos = if actor != 0 {
                if frame == 82 { returning+=1; }
                core.humans.people[&actor].pos
            } else {
                core.humans.distant_pose("resident",id,1.).unwrap().0
            };
            if let Some(before) = last.replace(pos) {
                assert!(pos.distance(before)<0.42, "resident {id} jumped on frame {frame}: {before} to {pos}");
            }
        }
    }
    assert!(returning>0);
}

#[test]
fn a_discharged_shot_scatters_nearby_walkers_then_their_schedules_resume() {
    let mut game = load(2, 1948);
    eval(&mut game, r#"
        local seats=state.fleet.players
        world.place(seats[1].body,vector.create(147,.12+.85,150))
        seats[2].weapon,seats[2].pitch="shotgun",.75
    "#);
    for _ in 0..26 { trigger_from_second_seat(&mut game, false); }
    eval(&mut game, r#"
        local gun=state.combat.players[2].magazines.shotgun
        gun.ammo,gun.reloadAt=0,game.time()+2
    "#);
    trigger_from_second_seat(&mut game, true);
    eval(&mut game, r#"
        for _,c in state.population.residents do assert(not c.panic,"an empty gun frightened a bystander") end
        local gun=state.combat.players[2].magazines.shotgun
        gun.ammo,gun.reloadAt=gun.capacity,nil
        assert(not state.combat.players[2].shotNumber)
        state.origin=state.fleet.players[2].pos
    "#);
    trigger_from_second_seat(&mut game, true);
    eval(&mut game, r#"
        local pop=state.population
        local near,distant=0,0
        state.watch={}
        for id,c in pop.street do
            local d=vector.magnitude(c.pos-state.origin)
            if c.panic then
                assert(d<56 and c.active and not c.dead)
                if c.path and d<21 and pop.pedestrians.active[id] then
                    state.watch[id]=c.pos
                    near+=1
                elseif not pop.pedestrians.active[id] then
                    distant+=1
                end
            elseif d<8 and c.active and not c.impact then
                error("an active bystander beside the shooter ignored the shot")
            end
        end
        assert(near>=3 and distant>=1,near.." fitted, "..distant.." background bystanders")
        assert(state.combat.players[2].shotNumber==1 and not state.combat.players[1].shotNumber)
    "#);
    tick(&mut game, 80);
    eval(&mut game, r#"
        local pop=state.population
        local ran=0
        for id,before in state.watch do
            local c=pop.street[id]
            if c.panic and not c.impact and not c.dead then
                local distance=vector.magnitude(c.pos-state.origin)
                if distance>vector.magnitude(before-state.origin)+2 then
                    ran+=1
                    if not state.runner and pop.pedestrians.active[id] then state.runner=id end
                end
            end
        end
        assert(ran>=2 and state.runner,"nearby people should sprint away from the shooter")
        state.quietBeforeRepeat=pop.street[state.runner].panic.quiet
    "#);
    trigger_from_second_seat(&mut game, true);
    eval(&mut game, r#"
        assert(state.combat.players[2].shotNumber==2)
        local runner=state.population.street[state.runner]
        assert(runner.panic.quiet>state.quietBeforeRepeat+1,"a second shot should keep the runner scared")
        state.quietAfterRepeat,state.runnerPos=runner.panic.quiet,runner.pos
    "#);
    trigger_from_second_seat(&mut game, true);
    eval(&mut game, r#"
        assert(state.combat.players[2].shotNumber==2)
        assert(state.population.street[state.runner].panic.quiet==state.quietAfterRepeat,
            "a trigger press during cooldown should be silent")
    "#);
    let mut resumed = false;
    for _ in 0..240 {
        tick(&mut game, 8);
        let calm = eval(&mut game, r#"
            local pop,id=state.population,state.runner
            local c=pop.street[id]
            -- Fitted people have an exact simulation sample every tick.
            if pop.pedestrians.active[id] and state.runnerFitted and not c.impact and not c.dead then
                assert(vector.magnitude(c.pos-state.runnerPos)<1.5,"walker jumped to a stale route position")
            end
            state.runnerPos,state.runnerFitted=c.pos,pop.pedestrians.active[id]
            return not c.panic and not c.impact and not c.dead and (c.pose=="walk" or c.pose=="idle")
        "#);
        if calm == "true" { resumed = true; break; }
    }
    assert!(resumed, "walking did not resume after the neighbourhood fell quiet");
}

#[test]
fn a_grenade_launch_is_heard_by_the_occupants_of_the_shooters_room() {
    let mut game = load(2, 1948);
    eval(&mut game, r#"
        for _,b in state.city.buildings do
            if b.kind=="hotel" then state.testHotel=b; break end
        end
        local seat,b=state.fleet.players[2],state.testHotel
        world.place(seat.body,b.door+vector.create(0,.85,2.5))
        seat.weapon,seat.pitch="launcher",.75
    "#);
    tick(&mut game, 3);
    eval(&mut game, r#"
        world.place(state.fleet.players[2].body,state.testHotel.door+vector.create(0,.85,-3))
    "#);
    tick(&mut game, 28);
    eval(&mut game, r#"
        assert(state.fleet.players[2].building==state.testHotel.id)
        for _,c in state.population.residents do assert(not c.panic) end
        local a,b=state.interiors.activities[state.testHotel.id][3].seat,state.interiors.activities[state.testHotel.id][4].seat
        assert(a.clock==b.clock and a.offset~=b.offset,"a shared conversation with separate motion phases")
        assert(a.gaze*b.gaze<0,"the two guests should turn towards one another")
    "#);
    trigger_from_second_seat(&mut game, true);
    eval(&mut game, r#"
        assert(#state.combat.projectiles==1,"the launch should be audible before the grenade lands")
        -- Remove the in-flight grenade so this case isolates the sound of firing.
        world.remove(table.remove(state.combat.projectiles).entity)
        local p,total,scared=state.population,0,0
        state.seated={}
        for _,id in p.rooms[state.testHotel.id] do
            local c=p.residents[id]
            if c.active then
                total+=1
                if c.panic and c.panic.exit then scared+=1 end
                if c.action=="sit" then state.seated[id]=c.pos end
            end
        end
        assert(scared>=3 and scared==total,scared.."/"..total.." hotel occupants heard the launcher")
    "#);
    tick(&mut game, 88);
    eval(&mut game, r#"
        local guests=0
        for id,chair in state.seated do
            local c=state.population.residents[id]
            if c.panic and vector.magnitude(c.pos-chair)>1.5 and c.pose~="sit" then guests+=1 end
        end
        assert(guests>0,"seated guests should get up and leave their chairs")
        world.place(state.fleet.players[2].body,vector.create(147,.12+.85,150))
    "#);
    tick(&mut game, 32);
    eval(&mut game, r#"
        assert(not state.population.rooms[state.testHotel.id])
        for id in state.seated do assert(state.population.absentWorkers[id].panic) end
        world.place(state.fleet.players[2].body,state.testHotel.door+vector.create(0,.85,2.5))
    "#);
    tick(&mut game, 3);
    eval(&mut game, r#"
        world.place(state.fleet.players[2].body,state.testHotel.door+vector.create(0,.85,-3))
    "#);
    tick(&mut game, 6);
    eval(&mut game, r#"
        for id in state.seated do assert(state.population.residents[id].panic,"lost the guest's escape route on reload") end
    "#);
    for _ in 0..120 {
        tick(&mut game, 10);
        eval(&mut game, r#"
            for id in state.seated do
                local c=state.population.residents[id]
                if c.last then assert(vector.magnitude(c.pos-c.last)<1.2,"resident teleported") end
                if c.panic and c.panic.where==0 and c.pos.z>state.testHotel.door.z+.6 then c.outside=true end
                c.last=c.pos
            end
        "#);
    }
    eval(&mut game, r#"
        for id,chair in state.seated do
            local c=state.population.residents[id]
            assert(c.outside and not c.panic and c.pose=="sit" and vector.magnitude(c.pos-chair)<.15,
                "the guest should walk back to their own chair after hearing a single shot")
        end
    "#);
}


#[test]
fn evacuees_ride_the_shared_car_and_leave_through_the_lobby_after_the_floor_unloads() {
    let mut game=load(2,1948);
    eval(&mut game,r#"
        local tower=state.city.towers[1]
        local lobby=state.city.buildings[tower.rooms[0]]
        local b=state.city.floors[tower.rooms[2]]
        local guest,up=state.fleet.players[1],state.fleet.players[2]
        world.place(guest.body,lobby.door+vector.create(0,.85,2.4))
        -- Stage an arrival, leaving the car at street level.
        world.set(b.shell,{solid=false})
        up.pos,up.floorId=vector.create(b.x,b.y+.024,b.z+.5),b.id
        world.place(up.body,up.pos+vector.create(0,.85,0))
        up.weapon,up.pitch="launcher",.75
    "#);
    tick(&mut game,4);
    eval(&mut game,r#"
        local lobby=state.city.buildings[state.city.towers[1].rooms[0]]
        world.place(state.fleet.players[1].body,lobby.door+vector.create(0,.85,-3))
    "#);
    tick(&mut game,32);
    eval(&mut game,r#"
        local id=state.city.towers[1].rooms[2]
        assert(state.fleet.players[2].building==id and state.interiors.count==2)
        for _,a in state.interiors.activities[id] do
            if a.seat and a.seat.phone then state.testPhone=a.seat.phone end
        end
        assert(state.testPhone.held and world.get(state.testPhone.screen).visible)
    "#);
    trigger_from_second_seat(&mut game,true);
    eval(&mut game,r#"
        world.remove(table.remove(state.combat.projectiles).entity)
        local pop=state.population
        state.escape={}
        for _,id in pop.rooms[state.city.towers[1].rooms[2]] do
            local c=pop.residents[id]
            if c.active then
                assert(c.panic and c.panic.ride)
                state.escape[id]=c
            end
        end
        assert(next(state.escape))
    "#);
    tick(&mut game,3);
    eval(&mut game,"assert(not state.testPhone.held and not world.get(state.testPhone.screen).visible)");
    for _ in 0..110 {
        tick(&mut game,10);
        let all_out=eval(&mut game,r#"
            local t=state.city.towers[1]
            local car,pop=t.car,state.population
            if not car.level and car.dest==0 and not state.down then
                state.down=true
                local up=state.fleet.players[2]
                up.floorId,up.pos=nil,vector.create(147,.12,151)
                world.place(up.body,up.pos+vector.create(0,.85,0))
            elseif state.down then
                assert(not pop.rooms[t.rooms[2]],"the passengers should not stream in their home")
            end
            local all=true
            for id,c in state.escape do
                local p=c.panic
                if car.dest==0 and not car.level and p.leg==p.ride then
                    assert(math.abs(c.pos.y-car.y)<.01)
                    c.rode=true
                end
                if p.where==t.rooms[0] and pop.pedestrians.active[id] then
                    assert(math.abs(c.pos.y-state.city.buildings[t.rooms[0]].y)<.01)
                    state.inLobby=true
                end
                if p.where==0 and c.pos.z>state.city.buildings[t.rooms[0]].door.z+.6 then
                    assert(c.rode and pop.absentWorkers[id]==c)
                    c.outside=true
                end
                if not c.outside then all=false end
            end
            return all and state.inLobby
        "#);
        if all_out=="true" { return; }
    }
    panic!("the office workers did not reach the street");
}

#[test]
fn a_visible_runover_panics_fitted_and_distant_witnesses_on_the_street() {
    let mut game=load(2,1948);
    game.tick(&[Controls { pressed:app::Buttons(app::Buttons::NORTH), ..Controls::default() },Controls::default()]);
    let gas=Controls { mv:[0.,1.], ..Controls::default() };
    for _ in 0..320 {
        game.tick(&[gas,Controls::default()]);
        if eval(&mut game,"return state.fleet.vehicles[1].speed>10")=="true" { break; }
    }
    eval(&mut game,r#"
        local v=vector.create
        local pop,car=state.population,state.fleet.vehicles[1]
        assert(car.owner==1 and car.speed>10)
        local d=vector.normalize(v(car.pos.x-car.prevPos.x,0,car.pos.z-car.prevPos.z))
        local right=v(d.z,0,-d.x)
        local incident=car.pos+d*4.8
        local ids={}
        for id in pop.pedestrians.active do table.insert(ids,id) end
        table.sort(ids)
        state.by={}
        local function place(slot,pos,faces)
            local id=ids[slot]
            local c=pop.residents[id]
            c.path,c.delta,c.impact,c.panic=nil,nil,nil,nil
            c.pos,c.nextPos,c.action,c.active=pos,pos,"idle",true
            c.yaw=math.atan2(faces.x,faces.z)
            c.refuge={x0=pos.x-7,x1=pos.x+7,z0=pos.z-7,z1=pos.z+7,obstacles={}}
            state.by[slot]=c
            return id
        end
        place(1,incident,d)
        place(2,incident+d*9+right,-d)
        local distant=place(3,incident+d*8-right,-d)
        humans.remove(pop.pedestrians.active[distant])
        pop.pedestrians.active[distant]=nil
        place(4,incident+d*9,d)
        place(5,incident+right*8,-right)
        place(6,incident+d*43,-d)
        place(7,incident-right*8,right)
        local cover=state.combat.cast:car("parked-cover",{pos=incident-right*4,yaw=math.atan2(-right.x,-right.z),model="wagon"})
        local cast=state.fleet.drivers
        local driver=assert(cast.people["1"])
        assert(not driver.rideId and cast:ride("1",cover,"driver"))
        driver.trafficCar,cover.driverActor=cover.index,driver.actor
        state.parkedWitness=driver
        -- The screen cuts only the fifth person's view of the bumper.
        world.spawn("cube",{tag="city",solid=true,pos=incident+right*4+v(0,1.3,0),size=v(.9,3.2,.9)})
        pop.selectionIn=2
        pop.streetRevision+=1
        humans.distant("resident",pop.street,pop.pedestrians.active,.4)
        for _,c in state.by do assert(not c.panic) end
    "#);
    for _ in 0..55 {
        game.tick(&[gas,Controls::default()]);
        if eval(&mut game,"return state.by[1].impact~=nil")=="true" { break; }
    }
    eval(&mut game,r#"
        local w=state.by
        assert(w[1].impact and not w[1].panic,"the person hit by the real car should fall")
        assert(w[2].panic and w[3].panic,"both fitted and distant onlookers should run")
        assert(not w[4].panic,"a person facing away should not witness the crash")
        assert(not w[5].panic,"a wall should block the view")
        assert(not w[6].panic,"the incident should stay local")
        assert(not w[7].panic,"a parked wagon between the witness and the victim should block sight")
        local driver=state.parkedWitness
        assert(not driver.rideId and driver.exitStep and driver.route,"the parked driver sees through their own windscreen and flees")
        state.scaredUntil=w[2].panic.quiet
    "#);
    tick(&mut game,6);
    eval(&mut game,"assert(state.by[2].panic.quiet==state.scaredUntil and not state.by[5].panic)");
}
