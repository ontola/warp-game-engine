//! Drive both pursuit legs through Donut Patrol's normal shared tick and native fleet.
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

fn patrol() -> LuaGame {
    // Cargo runs integration tests in the crate directory. Resolve a relative
    // bundle override from the workspace root, just like the normal game path.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
        .join(std::env::var_os("WARP_TEST_PATROL_GAME").unwrap_or_else(|| "games/warp-theft-auto".into()));
    let options = Overrides { players: Some(2), fresh: true, ..Default::default() };
    let mut game = LuaGame::load(&dir, &options, None).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    tick(&mut game, 3);
    eval(&mut game, r#"
        local p=state.fleet.players[1]
        assert(p.building==state.city.station.room and p.byNotes)
        assert(state.job.shift=="watch" and not state.job.chase)
        draw()
    "#);
    for key in [Buttons::NORTH, Buttons::SOUTH] {
        game.tick(&[Controls { pressed: Buttons(key), ..Default::default() }, Controls::default()]);
    }
    eval(&mut game, r#"
        assert(state.job.shift=="bank" and not state.storyBoard.owner)
        for i,p in state.fleet.players do
            world.place(p.body,vector.create(7.30,.98,1+i*10))
        end
    "#);
    tick(&mut game, 4);
    game
}

#[test]
fn shared_bank_pursuit_hands_off_to_air_response_then_returns_to_the_beat() {
    let mut game = patrol();
    eval(&mut game, r#"
        local f,c=state.fleet,state.job.chase
        local unit,car=f.vehicles[1],f.vehicles[c.target]
        assert(state.job.shift=="bank" and state.job.phase=="waiting")
        assert(unit.patrolLights and unit.paint=="pearl" and not unit.storyDriver)
        assert(car.storyDriver and car.escape and not car.escape.running)
        state.bankStart,state.bankId,state.bankBody=c.pos,c.target,car.body
        -- Place the first unit in the same lane, behind the actual moving car.
        local forward=vector.normalize(car.escape.path[car.escape.leg]-car.pos)
        vehicles.remove(unit.native)
        unit.native=vehicles.spawn(car.pos-forward*11,car.yaw)
        unit.active,unit.owner=true,1
        f.players[1].mode,f.players[1].vehicle="drive",1
    "#);
    tick(&mut game, 12);
    eval(&mut game, r#"
        local c=state.job.chase
        assert(c.tracking and c.officer==1 and not c.air and c.progress>0)
        state.first=c.progress
        local p,h=state.fleet.players[2],state.fleet.vehicles[8]
        p.mode,p.vehicle,p.flightRole="fly",8,"pilot"
        h.owner,h.grounded=2,false
        world.place(h.body,c.pos+vector.create(0,20,0))
    "#);
    tick(&mut game, 12);
    eval(&mut game, r#"
        local c=state.job.chase
        assert(c.tracking and c.officer==2 and c.air)
        assert(math.abs(c.progress-state.first-12/300)<.0001,"two seats doubled progress")
        draw()
    "#);
    tick(&mut game, 64);
    eval(&mut game, r#"
        local c=state.job.chase
        assert(vector.magnitude(c.pos-state.bankStart)>1,"getaway did not move")
        assert(c.tracking and c.air)
        c.progress=.999
    "#);
    tick(&mut game, 120);
    eval(&mut game, r#"
        local j,f=state.job,state.fleet
        assert(j.ledger.solved==1 and j.nextCase=="air" and not j.chase)
        assert(not f.vehicles[state.bankId] and not world.exists(state.bankBody))
        assert(humans.room("ravioli")==3)
        -- Leave the ground unit on patrol. It cannot start the second call.
        local p,h=f.players[2],f.vehicles[8]
        p.mode,p.vehicle,p.flightRole="walk",nil,nil
        h.owner,h.grounded=nil,true
        j.pause=.001
    "#);
    tick(&mut game, 5);
    eval(&mut game, r#"
        local f,j=state.fleet,state.job
        local c=j.chase
        assert(c.airOnly and j.phase=="waiting" and c.progress==0)
        assert(not f.vehicles[c.target].escape.running and c.target~=state.bankId)
        assert(vector.magnitude(c.pos-state.bankStart)>20)
        state.airId=c.target
        local p,h=f.players[2],f.vehicles[8]
        p.mode,p.vehicle,p.flightRole="fly",8,"pilot"
        h.owner,h.grounded=2,false
        world.place(h.body,c.pos+vector.create(0,20,0))
    "#);
    tick(&mut game, 18);
    eval(&mut game, r#"
        local c=state.job.chase
        assert(c.tracking and c.officer==2 and c.air and c.progress>0)
        c.progress=.999
    "#);
    tick(&mut game, 90);
    eval(&mut game, r#"
        assert(state.job.ledger.solved==2 and state.job.nextCase=="beat")
        assert(not state.fleet.vehicles[state.airId] and humans.room("ravioli")==3)
        state.job.pause=.001
    "#);
    tick(&mut game, 3);
    eval(&mut game, r#"assert(state.job.shift=="beat" and not state.job.chase)"#);
}

fn check_shoulder_shot(game: &mut LuaGame, seat: usize) {
    let (clip, greeting) = if seat == 1 { ("arrest_frank", "Sorry, Frank.") } else { ("arrest_officer", "Sorry, officer.") };
    let explanation = "I've gotta take you to see the commissioner.";
    let caption = |game: &LuaGame, line: &str| {
        game.core().hud.iter().any(|item| matches!(item, warp::api::HudItem::Text { text, .. } if text == line))
    };
    assert!(game.core().sounds.bank.is_sampled(clip), "{clip} must be ready before the scene");
    // Sample the whole move from the chase camera, including a driver
    // stepping out of the car. A good final frame can still hide a cut.
    let mut previous = game.core().roster[seat-1].cam;
    game.core().sounds.record = Some(Vec::new());
    for frame in 1..=120 {
        tick(game, 1);
        // 1.62 seconds lies between ticks 97 and 98 at 60 Hz.
        if matches!(frame, 97 | 98) {
            game.core().hud.clear();
            eval(game, "draw()");
            let started = game.core().sounds.record.as_ref().unwrap().iter().any(|e| e.name == clip);
            assert_eq!(started, frame == 98, "{clip} on tick {frame}");
            assert_eq!(caption(game, greeting), started, "{greeting} on tick {frame}");
        }
        let next = game.core().roster[seat-1].cam;
        assert!(next.pos.distance(previous.pos)<0.35 && next.target.is_finite()
            && (next.fov-previous.fov).abs()<3., "camera jumped {previous:?} -> {next:?}");
        previous = next;
    }
    game.core().hud.clear();
    eval(game, &format!(r#"
        local id={seat}
        local unit=state.fleet.internalAffairs
        assert(state.job.review==id and not state.job.intro)
        local wrist=humans.joint(unit.cop.actor,"hand_r")
        local shoulder=humans.joint(state.population.avatars[id],"shoulder_l")
        local forward=vector.create(math.sin(unit.yaw),0,math.cos(unit.yaw))
        local palm=wrist+forward*.079-vector.create(0,.015,0)
        assert(vector.magnitude(palm-shoulder-vector.create(0,.075,0))<.02)
        local cam=camera.get(id)
        assert(math.abs(cam.near-.18)<.001 and camera.get(3-id).near<.18)
        local head=humans.head(unit.cop.actor)
        assert(vector.magnitude(cam.pos-head)<1.3)
        local x,y,w,h=hud.view(id)
        local fx,fy=hud.project(head+forward*.074-vector.create(0,.05,0),id)
        local px,py=hud.project(palm,id)
        assert(fx>x+.1*w and fx<x+.48*w and fy>y+.06*h and fy<y+.5*h)
        assert(px>fx and px<x+.9*w and py>fy and py<y+.95*h)
        draw()
    "#));
    assert!(caption(game, greeting));
    // The console cannot import modules. Exercise the shipped curve reader
    // with the bundle's own jaw samples across the breath between sentences.
    let module = |name: &str| std::fs::read_to_string(game.core().world.dir().join(format!("{name}.module.luau"))).unwrap();
    let check_jaw = format!(r#"
        local function require(name)
            assert(name=="movie_mouth")
            {}
        end
        local audio=(function()
            {}
        end)()
        local function jaw(at) return audio.clipLevel("{clip}",at) end
        assert(jaw(.40)>.5 and jaw(1.50)==0 and jaw(1.68)>.4 and jaw(3.90)==0)
    "#, module("movie_mouth"), module("movie_sound"));
    eval(game, &check_jaw);
    // The second caption starts at 3.22 seconds, between ticks 193 and 194.
    tick(game, 73);
    game.core().hud.clear();
    eval(game, "draw()");
    assert!(caption(game, greeting) && !caption(game, explanation));
    // The officer holds the pose before the fade. Only the cut to the
    // tower may release the unit, its vehicle and the cuffed player.
    tick(game, 1);
    game.core().hud.clear();
    eval(game, "assert(state.job.custody and state.fleet.internalAffairs and not state.job.intro); draw()");
    assert!(!caption(game, greeting) && caption(game, explanation));
    for _ in 0..240 {
        tick(game, 1);
        if game.luau("return state.job.intro~=nil").unwrap()=="true" {
            let events = game.core().sounds.record.take().unwrap();
            let voices: Vec<_> = events.iter().map(|e| e.name.as_str()).filter(|s| s.starts_with("arrest_")).collect();
            assert_eq!(voices, [clip]);
            return;
        }
    }
    panic!("arrest never reached the hearing");
}

#[test]
fn only_a_witnessed_civilian_casualty_reaches_dispatch() {
    let mut game = patrol();
    // Two isolated incidents with identical civilian outcomes. A single
    // pedestrian can see the second. Both still count in the combat score.
    for (index, x) in [(1, 0), (2, 60)] {
        eval(&mut game, &format!(r#"
            local f,pop=state.fleet,state.population
            local function place(id,dx)
                local c=pop.street[id]
                c.offense,c.path,c.delta,c.action,c.night=nil,nil,nil,"idle",true
                c.pos,c.yaw=vector.create({x}+dx,55,0),-math.pi/2
                c.nextPos,c.nextYaw=c.pos,c.yaw
                return c
            end
            state.victim=place({index}+4,3)
            if {index}==2 then state.witness=place(7,21) end
            pop.selectionIn=0
            local car=f.vehicles[{index}+1]
            vehicles.relocate(car.native,vector.create({x},55,0),0)
            car.active,car.fireOwner,car.burnRemaining=true,2,.001
        "#));
        tick(&mut game, 1);
        eval(&mut game, &format!(r#"
            local p=state.fleet.players[2]
            assert(state.victim.dead and state.combat.players[2].defeats=={index})
            assert(p.pending=={index}-1 and (p.callAt~=nil)==({index}==2))
            assert(not state.job.wanted and p.wanted==0)
        "#));
    }
    tick(&mut game, 185);
    eval(&mut game, r#"
        local p=state.fleet.players[2]
        assert(not p.callAt and p.dispatchAt and p.wanted==3 and p.pending==1)
        assert(not state.job.wanted and not state.fleet.internalAffairs)
        assert(not state.fleet.players[1].dispatchAt and state.job.chase)
    "#);
    tick(&mut game, 360);
    eval(&mut game, "assert(state.job.wanted==2 and state.fleet.internalAffairs.id==2)");
}

#[test]
fn old_town_dispatch_uses_the_perimeter_and_continues_on_foot() {
    let mut game = patrol();
    eval(&mut game, r#"
        local p=state.fleet.players[2]
        world.place(p.body,vector.create(56,.97,112))
        p.pending,p.callAt=1,game.time()
    "#);
    tick(&mut game, 3);
    eval(&mut game, "state.fleet.players[2].dispatchAt=game.time()");
    for _ in 0..60 {
        tick(&mut game, 10);
        eval(&mut game, r#"
            local f=state.fleet
            local car=f.vehicles[assert(f.internalAffairs).index]
            assert(car.pos.x<6 or car.pos.x>106 or car.pos.z<62 or car.pos.z>162,"on the square")
        "#);
        if game.luau("return state.fleet.internalAffairs.pos~=nil").unwrap()=="true" {
            return;
        }
    }
    panic!("the Old Town unit never stopped at the perimeter");
}

#[test]
fn internal_affairs_follows_the_accused_and_recalls_the_whole_unit() {
    let mut game = patrol();
    // The combat counter alone says nothing about eyewitnesses.
    eval(&mut game, "state.combat.players[2].defeats=1");
    tick(&mut game, 3);
    eval(&mut game, r#"
        local p=state.fleet.players[2]
        assert(not state.job.wanted and not state.fleet.internalAffairs and p.wanted==0)
        p.pending,p.callAt=1,game.time()+3
    "#);
    tick(&mut game, 170);
    eval(&mut game, "assert(not state.job.wanted and state.job.chase and state.fleet.players[2].wanted==0)");
    tick(&mut game, 20);
    eval(&mut game, r#"
        local f=state.fleet
        assert(not state.job.wanted and not f.internalAffairs and f.players[2].wanted==3)
        assert(f.players[2].dispatchAt>game.time()+5)
        f.players[2].dispatchAt=game.time()
    "#);
    tick(&mut game, 3);
    eval(&mut game, r#"
        local f=state.fleet
        assert(state.job.wanted==2 and not state.job.chase and not state.job.intro)
        assert(f.players[2].wanted==3 and f.players[1].wanted==0)
        assert(humans.room("constable")==0)
        local car=f.vehicles[f.internalAffairs.index]
        assert(car.auto and car.storyDriver and car.patrolLights)
        state.iaIndex,state.iaBody,state.iaLamp=car.index,car.body,car.patrolLights.red
        state.gap=vector.magnitude(car.pos-f.players[2].pos)
    "#);
    tick(&mut game, 90);
    eval(&mut game, r#"
        local f=state.fleet
        local car=f.vehicles[state.iaIndex]
        assert(vector.magnitude(car.pos-f.players[2].pos)<state.gap-1,"backup parked")
        assert(not state.job.review and not state.job.intro)
        f.players[2].reportedInjuries=1
    "#);
    tick(&mut game, 3);
    eval(&mut game, "assert(state.fleet.players[2].wanted==5)");
    for _ in 0..50 {
        tick(&mut game, 12);
        if game.luau("return state.fleet.internalAffairs.pos~=nil").unwrap()=="true" {break;}
    }
    eval(&mut game, r#"
        local u=state.fleet.internalAffairs
        assert(u.exit and u.pos and u.body and not state.job.review)
        state.officerBody=u.body
        state.startingPoint=u.pos
    "#);
    for _ in 0..720 {
        tick(&mut game, 1);
        if game.luau("return state.job.custody~=nil").unwrap()=="true" {break;}
    }
    eval(&mut game, r#"
        local f=state.fleet
        local u=f.internalAffairs
        assert(not u.exit and vector.magnitude(u.pos-state.startingPoint)>2)
        assert(vector.magnitude(u.pos-f.players[2].pos)<1.17)
        assert(state.job.custody and state.job.review==2 and not state.job.intro)
        assert(f.players[2].cuffed and not f.players[1].cuffed)
        draw()
    "#);
    check_shoulder_shot(&mut game, 2);
    eval(&mut game, r#"
        assert(state.job.intro.scene.hearing and state.job.intro.count==1)
        assert(camera.get(2).near<.18)
        assert(not world.exists(state.officerBody) and humans.room("constable")==1)
        assert(not state.fleet.internalAffairs and not state.fleet.vehicles[state.iaIndex])
        assert(not world.exists(state.iaBody) and not world.exists(state.iaLamp))
    "#);
}

#[test]
fn officer_reaches_the_stopped_drivers_door_and_leaves_the_partner_in_control() {
    let mut game = patrol();
    eval(&mut game, r#"
        local f=state.fleet
        local car=f.vehicles[1]
        car.owner,car.passenger=1,2
        f.players[1].mode,f.players[1].vehicle="drive",1
        f.players[2].mode,f.players[2].vehicle="ride",1
        f.players[1].complaints=1
        f.players[1].dispatchAt=game.time()
    "#);
    tick(&mut game, 3);
    eval(&mut game, "assert(state.job.wanted==1 and not state.job.review)");
    for _ in 0..1100 {
        tick(&mut game, 1);
        if game.luau("return state.job.custody~=nil").unwrap()=="true" {break;}
    }
    eval(&mut game, r#"
        local f=state.fleet
        local u=f.internalAffairs
        assert(u and u.pos and state.job.custody and state.job.review==1)
        assert(f.players[1].cuffed and not f.players[1].vehicle)
        assert(f.players[2].mode=="drive" and f.vehicles[1].owner==2)
        assert(not f.vehicles[1].passenger)
    "#);
    check_shoulder_shot(&mut game, 1);
    eval(&mut game, r#"
        assert(state.job.intro.scene.hearing and state.job.intro.count==0)
        assert(camera.get(1).near<.18)
        assert(not string.find(state.job.intro.scene.hearing[1][2],"killed"))
        assert(state.fleet.players[2].vehicle==1)
    "#);
}

#[test]
fn street_calls_rotate_and_release_all_borrowed_people_and_props() {
    let mut game = patrol();
    eval(&mut game, r#"
        assert(state.job.nextCall>20 and state.job.nextCall<=22)
        assert(state.population.avatars[1] and state.population.avatars[2])
    "#);
    {
        let core = game.core();
        let people = &core.humans.people;
        assert_eq!(people.values().filter(|p| p.pool == "local").count(), 1);
        assert_eq!(people.values().filter(|p| p.pool == "partner").count(), 1);
    }
    for kind in ["snatch","speed","graffiti","shop","parking","fight","stolen","deal","reckless","movie"] {
        eval(&mut game, "state.job.nextCall=0");
        tick(&mut game, 3);
        eval(&mut game, &format!(r#"
            local e=assert(state.job.call, "missing {kind}")
            assert(e.kind=="{kind}" and e.pos)
            assert(state.job.nextCall>269 and state.job.nextCall<=330)
            if e.suspect then
                assert(e.suspect.streetScene and e.suspect.offense==e.label)
                state.sceneProps=table.clone(e.props)
            else
                assert(e.park or (e.car.driver and e.car.driver.pace>=13))
            end
            draw()
            state.event=e
        "#));
        tick(&mut game, 41);
        eval(&mut game, "state.event.left=.001");
        tick(&mut game, 2);
        eval(&mut game, r#"
            local e=state.event
            assert(not state.job.call)
            if e.suspect then
                assert(not e.suspect.streetScene and e.suspect.offense==e.old)
                assert(not e.partner or not e.partner.streetScene)
                for _,id in state.sceneProps do assert(not world.exists(id)) end
            elseif e.pace and e.car.driver then
                assert(e.car.driver.pace==e.pace and not e.car.driver.weaving)
            end
        "#);
    }
}

#[test]
fn hail_moving_traffic_once_and_take_the_wheel_after_the_driver_yields() {
    let mut game = patrol();
    eval(&mut game, r#"
        local f=state.fleet
        assert(not f.players[1].nearbyConfiscate,"flagged our own unit")
        local getaway=f.vehicles[state.job.chase.target]
        world.place(f.players[2].body,getaway.pos+vector.create(2.2,.85,0))
    "#);
    tick(&mut game, 65);
    eval(&mut game, r#"
        local f=state.fleet
        assert(not f.players[2].nearbyConfiscate,"flagged a case vehicle")
        local car=f.vehicles[f.traffic[1]]
        local forward=vector.create(-math.sin(car.yaw),0,-math.cos(car.yaw))
        local right=vector.create(math.cos(car.yaw),0,-math.sin(car.yaw))
        assert(car.driverActor and car.speed>2,"traffic should already be moving")
        state.hailedId,state.civilian=car.index,car.driverActor
        world.place(f.players[1].body,car.pos+right*2.25+forward*(car.speed^2/15)+vector.create(0,.85,0))
    "#);
    tick(&mut game, 2);
    eval(&mut game, "assert(state.fleet.players[1].nearbyConfiscate)");
    let press = Controls { pressed: Buttons(Buttons::NORTH), ..Default::default() };
    game.tick(&[press, Controls::default()]);
    eval(&mut game, r#"
        local p=state.fleet.players[1]
        assert(p.mode=="walk" and p.hailed.index==state.hailedId,"boarded at speed")
        assert(p.radio=="POLICE! I NEED YOUR VEHICLE!" and p.radioUntil>game.time())
    "#);
    tick(&mut game, 110);
    eval(&mut game, r#"
        local f=state.fleet
        local car=f.vehicles[state.hailedId]
        local former=f.drivers.people[tostring(car.index)]
        assert(not former.rideId and former.actor==state.civilian and former.body and not former.dead)
        assert(not car.auto and not car.driverActor and car.owner==1)
        assert(f.players[1].vehicle==car.index and f.players[1].mode=="drive")
        local right=vector.create(math.cos(car.yaw),0,-math.sin(car.yaw))
        world.place(f.players[2].body,car.pos+right*1.8+vector.create(0,.85,0))
    "#);
    tick(&mut game, 2);
    eval(&mut game, "assert(state.fleet.players[2].nearbyPassenger and not state.fleet.players[2].nearbyConfiscate)");
    game.tick(&[Controls::default(), press]);
    tick(&mut game, 1);
    eval(&mut game, "assert(state.fleet.players[2].mode=='ride' and state.fleet.players[1].mode=='drive')");
}
