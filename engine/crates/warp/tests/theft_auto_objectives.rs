//! World geometry must follow exactly the same objective that advances the mission.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

const PASSENGER: &str = include_str!("../../../../games/warp-theft-auto/story_passenger.module.luau");

fn two_seats() -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(
        &dir,
        &Overrides { players: Some(2), seed: Some(1948), ..Default::default() },
        None,
    ).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    tick(&mut game, 2);
    game
}

fn tick(game: &mut LuaGame, count: usize) {
    for _ in 0..count { game.tick(&[Controls::default(); 2]); }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn eval(game: &mut LuaGame, script: &str) {
    game.luau(script).unwrap_or_else(|err| panic!("{script}\n{err}"));
}

fn press(game: &mut LuaGame, seat: usize, key: u32) {
    let mut controls = vec![Controls::default(); game.core().roster.len()];
    controls[seat].pressed = Buttons(key);
    game.tick(&controls);
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn undercover(game: &mut LuaGame) {
    press(game, 0, Buttons::NORTH);
    press(game, 0, Buttons::LEFT);
    press(game, 0, Buttons::LEFT);
    press(game, 0, Buttons::SOUTH);
    eval(game, "assert(state.job.intro and not state.job.shift); state.storyBoard.choice=1");
}

#[test]
fn street_enforcement_uses_one_booking_per_citizen_and_one_fine_per_vehicle() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(2), fresh: true, ..Default::default()
    }, None).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    tick(&mut game, 3);
    eval(&mut game, r#"
        local p=state.fleet.players[1]
        assert(state.job.shift=="watch" and p.byNotes and p.holstered)
        draw()
    "#);
    // At the pinboard only the map and the contextual button should remain.
    assert!(game.core().hud.iter().any(|item| matches!(item,
        warp::api::HudItem::Text { text,.. } if text=="P")));
    assert!(game.core().hud.iter().any(|item| matches!(item,
        warp::api::HudItem::Text { text,.. } if text=="Y" || text=="F")));
    assert!(!game.core().hud.iter().any(|item| matches!(item,
        warp::api::HudItem::Text { text,.. } if text.len()>1)));
    press(&mut game, 0, Buttons::WEST);
    eval(&mut game, "assert(not state.storyBoard.owner)");
    press(&mut game, 0, Buttons::NORTH);
    eval(&mut game, "assert(state.storyBoard.owner==1); draw()");
    press(&mut game, 0, Buttons::SOUTH);
    eval(&mut game, r#"
        assert(state.job.shift=="bank" and state.waypoint.kind=="pursuit")
        local car=state.fleet.vehicles[1]
        world.place(state.fleet.players[1].body,car.pos+vector.create(0,.98,-2.8))
    "#);
    tick(&mut game, 4);
    press(&mut game, 0, Buttons::WEST);
    eval(&mut game, r#"
        local p=state.fleet.players[1]
        assert(not state.storyBoard.owner and p.locateHQ and p.ticketable)
        p.health=70
        draw()
    "#);
    press(&mut game, 0, Buttons::DOWN);
    press(&mut game, 0, Buttons::DOWN);
    press(&mut game, 0, Buttons::LEFT);
    eval(&mut game, r#"
        local p=state.fleet.players[1]
        assert(state.job.cash==85 and state.job.ledger.tickets==1)
        assert(state.job.ledger.donuts==1 and p.donutTime>0 and p.health==85)
        draw()
    "#);
    tick(&mut game, 125);
    press(&mut game, 1, Buttons::NORTH);
    press(&mut game, 1, Buttons::RIGHT);
    press(&mut game, 1, Buttons::RIGHT);
    press(&mut game, 1, Buttons::SOUTH);
    tick(&mut game, 2);
    eval(&mut game, r#"
        local p=state.fleet.players[1]
        assert(state.job.shift=="beat" and p.report and not state.job.chase)
        assert(state.job.ledger.tickets==1,"the board issued a fine")
        -- Reports get priority over innocents even at zero distance.
        -- Isolate this encounter from the randomly assigned street reports.
        for id in state.population.pedestrians.active do
            local c=state.population.street[id]
            if c then c.offense=nil end
            if c and c.active and c.path and not (state.citizen or c.dead or c.impact or c.building or c.externalPose) then
                state.citizen=c
                c.pos=p.pos
            end
        end
        assert(state.citizen)
    "#);
    press(&mut game, 0, Buttons::EAST);
    eval(&mut game, r#"
        assert(state.citizen.bookedUntil and state.job.ledger.complaints==1)
        assert(not state.job.wanted and state.fleet.players[1].wanted==1)
        assert(state.fleet.players[1].dispatchAt>game.time()+5)
        assert(state.job.patrolArrests==0)
        local p=state.fleet.players[1]
        for id in state.population.pedestrians.active do
            local c=state.population.street[id]
            if c and c.active and c.path and not (c.dead or c.bookedUntil or c.impact or c.building or c.externalPose) then
                state.suspect=c
                c.offense,c.pos="Pickpocket",p.pos
                break
            end
        end
        assert(state.suspect)
    "#);
    press(&mut game, 0, Buttons::EAST);
    eval(&mut game, "assert(state.suspect.bookedUntil and state.job.patrolArrests==1); draw()");
    tick(&mut game, 180);
    eval(&mut game, "assert(not state.citizen.active and not state.suspect.active)");
}

#[test]
fn arrest_takes_only_the_responsible_officer_upstairs_and_counts_new_deaths() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(2), fresh: true, ..Default::default()
    }, None).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    tick(&mut game, 2);
    game.core().views = vec![[0.,0.,640.,720.], [640.,0.,640.,720.]];
    eval(&mut game, "world.place(state.fleet.players[2].body,vector.create(7.3,.98,11))");
    tick(&mut game, 3);
    eval(&mut game, "local p=state.fleet.players[2]; p.pending,p.dispatchAt=3,game.time()");
    tick(&mut game, 3);
    press(&mut game, 0, Buttons::NORTH);
    eval(&mut game, r#"
        assert(not state.storyBoard.owner and state.job.wanted==2)
        assert(not state.job.review and not state.job.intro and not state.waypoint)
        assert(state.fleet.players[2].wanted==5)
        draw()
    "#);
    assert_eq!(game.core().hud.iter().filter(|item| matches!(item,
        warp::api::HudItem::Polygon { points,color } if points.len()==10 && color[0]>0.95
            && points.iter().all(|p| p[0]>640. && p[1]<40.))).count(), 5);
    for _ in 0..65 {
        tick(&mut game, 20);
        if game.luau("return state.job.intro~=nil").unwrap()=="true" {break;}
    }
    tick(&mut game, 8);
    eval(&mut game, r#"
        assert(state.job.review==2 and not state.waypoint)
        assert(state.fleet.players[1].byNotes and state.fleet.players[2].floorId==state.city.towers[1].rooms[13])
        assert(state.city.towers[1].car.level==0 and not state.city.towers[1].car.dest)
        local s=state.job.intro.scene
        assert(s.id==2 and s.shot=="cat" and s.line==0 and not s.asking)
        local cat=state.interiors.activities[s.room][1].cat
        local head=world.get(cat.head).pos
        local x,y,w,h=hud.view(2)
        local cx,cy=hud.project(head,2)
        assert(cx>x+.15*w and cx<x+.85*w and cy>y+.15*h and cy<y+.85*h,"cat cropped")
        local cam=camera.get(2)
        local depth=vector.dot(head-cam.pos,vector.normalize(cam.target-cam.pos))
        assert(depth>cam.near)
        state.catExtent=depth*math.tan(math.rad(cam.fov)*.5)
        draw()
    "#);
    let mut previous = game.core().roster[1].cam;
    for _ in 0..185 {
        tick(&mut game, 1);
        let next = game.core().roster[1].cam;
        assert!(next.pos.distance(previous.pos)<0.2 && next.target.is_finite(),
            "cat pull-back jumped {previous:?} -> {next:?}");
        previous = next;
    }
    eval(&mut game, r#"
        local s=state.job.intro.scene
        assert(s.shot=="host" and s.asking and s.line==0)
        assert(s.question[2]=="You know why you're here, son?")
        local host=state.interiors.activities[s.room][1]
        local x,y,w,h=hud.view(2)
        local hx,hy=hud.project(host.cast.headPos,2)
        assert(hx>x+.1*w and hx<x+.9*w and hy>y+.1*h and hy<y+.8*h,"commissioner cropped")
        local cam=camera.get(2)
        local depth=vector.dot(world.get(host.cat.head).pos-cam.pos,vector.normalize(cam.target-cam.pos))
        assert(depth*math.tan(math.rad(cam.fov)*.5)>state.catExtent*1.5,"no zoom out")
        draw()
    "#);
    tick(&mut game, 155);
    eval(&mut game, r#"
        local s=state.job.intro.scene
        assert(not s.asking and s.line==1 and s.hearing[1][2]=="You killed 3 people. The press is all over this.")
        draw()
        s.t=14.5
    "#);
    tick(&mut game, 1);
    eval(&mut game, "assert(state.job.intro.scene.line==5); draw()");
    press(&mut game, 1, Buttons::NORTH);
    tick(&mut game, 26);
    eval(&mut game, r#"
        local p=state.fleet.players[2]
        assert(state.job.review==2 and not state.job.intro and not state.fleet.internalAffairs)
        assert(p.donutBreak and not state.fleet.players[1].donutBreak)
        assert(p.pending==0 and not p.dispatchAt and state.job.ledger.days==3)
        assert(not p.byNotes and p.wanted==0 and state.job.ledger.donuts==1)
        draw()
    "#);
    tick(&mut game, 265);
    eval(&mut game, r#"
        local p=state.fleet.players[2]
        assert(state.job.shift=="beat" and not state.job.review)
        assert(not p.donutBreak and not p.byNotes and not p.cuffed)
        assert(math.abs(camera.get(2).near-.05)<.001 and camera.get(2).fov==58)
        p.pending,p.dispatchAt=1,game.time()
    "#);
    tick(&mut game, 2);
    eval(&mut game, "assert(state.fleet.players[2].pending==1 and state.job.wanted==2 and not state.job.review)");
}

#[test]
fn undercover_meets_the_don_and_finishes_both_waves_in_the_air_before_opting_into_harbor() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(2), fresh: true, ..Default::default()
    }, None).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    tick(&mut game, 2);
    undercover(&mut game);
    // One crew member can finish the mission while the other stays outside.
    // Stage the walks between stops, and take both physical lift journeys.
    let press = |game: &mut LuaGame, key| {
        game.tick(&[Controls { pressed: Buttons(key), ..Default::default() }, Controls::default()]);
    };
    let board_lift = |game: &mut LuaGame| {
        eval(game, r#"
            local c=state.city.towers[1].car
            world.place(state.walker.body,vector.create(c.x,c.y+.85,c.z))
        "#);
        tick(game, 3);
        eval(game, "assert(state.walker.inLift==1); draw()");
    };
    eval(&mut game, r#"
        local tower=state.city.towers[1]
        local lobby=state.city.buildings[tower.rooms[0]]
        state.walker=state.fleet.players[1]
        assert(game.fresh() and state.job.intro.step==2 and state.waypoint.kind=="lift")
        assert(state.walker.building==lobby.id)
        draw()
        world.place(state.walker.body,lobby.door+vector.create(0,.88,2))
    "#);
    tick(&mut game, 2);
    eval(&mut game, "world.place(state.walker.body,state.job.intro.stops[1].pos+vector.create(0,.88,-2))");
    tick(&mut game, 2);
    eval(&mut game, "assert(state.job.intro.step==2 and state.waypoint.kind=='lift')");
    board_lift(&mut game);
    for _ in 0..13 { press(&mut game, Buttons::UP); }
    press(&mut game, Buttons::SOUTH);
    tick(&mut game, 110);
    eval(&mut game, "assert(state.job.intro.step==2 and state.walker.inLift); draw()");
    tick(&mut game, 260);
    eval(&mut game, r#"
        assert(state.walker.building==state.city.towers[1].rooms[13])
        assert(state.job.intro.step==3 and state.waypoint.kind=="boss")
        assert(not state.job.intro.scene)
        state.walker.view=0
    "#);
    // Back out of the car. The scene must leave the threshold clear, start
    // without an interaction and take over only its participant's viewport.
    let back = Controls { mv: [0., -1.], ..Default::default() };
    for _ in 0..44 { game.tick(&[back, Controls::default()]); }
    eval(&mut game, "assert(not state.walker.inLift and not state.job.intro.scene)");
    let mut previous = game.core().roster[0].cam;
    for _ in 0..64 {
        game.tick(&[back, Controls::default()]);
        let next = game.core().roster[0].cam;
        assert!(next.pos.distance(previous.pos)<0.35 && next.target.is_finite(), "camera jumped {previous:?} -> {next:?}");
        previous = next;
    }
    eval(&mut game, r#"
        local s=state.job.intro.scene
        assert(s and s.id==1 and s.line==1 and not state.waypoint)
        assert(camera.get(1).near>1 and camera.get(2).fov==58)
        state.otherView=state.fleet.players[2].view
        state.here=state.walker.pos
        -- Fill the street and keep every ordinary actor close to an observer.
        -- No lounge guest can lend a compatible slot to the street.
        local pop=state.population
        local observers,extras={},{}
        for id in pop.pedestrians.active do
            if not pop.profiles[id] then table.insert(observers,pop.residents[id].pos) end
        end
        while humans.room("resident")>0 do
            table.insert(extras,assert(humans.spawn("resident",{pos=vector.zero})))
        end
        for i,name in {"host","valet","steward"} do
            local id=pop.rooms[s.room][i]
            local person=pop.residents[id]
            local opts={pos=person.pos,yaw=0,look=person.look}
            local loan=pop.pedestrians:allocate(opts,pop.residents,observers)
            assert(not loan and pop.pedestrians.active[id]==pop.profiles[id] and humans.room(name)==0)
        end
        for _,id in extras do humans.remove(id) end
    "#);
    for (i, name) in ["host","valet","steward"].iter().enumerate() {
        let query = format!("return state.population.profiles[state.population.rooms[state.job.intro.scene.room][{}]]",i+1);
        let id = game.luau(&query).unwrap().parse::<u32>().unwrap();
        assert_eq!(&game.core().humans.people[&id].pool, name);
    }
    {
        let mut core = game.core();
        core.hud.clear();
        core.views = vec![[0.,0.,640.,360.], [640.,0.,640.,360.]];
    }
    eval(&mut game, "draw()");
    {
        use warp::api::HudItem;
        let core = game.core();
        let speakers: Vec<_> = core.hud.iter().filter_map(|item| match item {
            HudItem::Text { text, pos, .. } if text=="DON BISCOTTI" => Some(pos[0]),
            _ => None,
        }).collect();
        assert_eq!(speakers.len(), 1);
        assert!(speakers[0] < 640.);
    }
    let turn = Controls { look: [0.2,0.], ..back };
    game.tick(&[turn, turn]);
    tick(&mut game, 22);
    eval(&mut game, r#"
        assert(state.job.intro.scene.line==1 and not state.job.intro.scene.out)
        assert(state.walker.view==0 and vector.magnitude(state.walker.pos-state.here)<.02)
        assert(math.abs(state.fleet.players[2].view-state.otherView)>.1,"other player's camera input ignored")
        state.job.intro.scene.t=6.1
    "#);
    tick(&mut game, 1);
    {
        let core = game.core();
        let seat = &core.roster[0];
        assert_eq!(seat.cam_prev, seat.cam, "a reverse cut should not interpolate through the room");
    }
    eval(&mut game, r#"
        local s=state.job.intro.scene
        local p=state.walker
        assert(s.line==2 and camera.get(2).fov==58)
        state.pauseTime,state.pauseVoice=s.t,s.voice
        local head=humans.head(state.population.avatars[s.id])
        local x,y=hud.project(head,1)
        assert(x and x>180 and x<340 and y>70 and y<210,"visitor outside the first player's frame")
        local f=vector.create(-math.sin(p.yaw),0,-math.cos(p.yaw))
        local don=s.mark+vector.create(1.70,0,0)-p.pos
        assert(vector.dot(f,vector.normalize(don))>.98,"backwards exit left the visitor facing away")
        assert(vector.dot(f,vector.normalize(camera.get(1).pos-head))>.82,"reverse must show the face")
        draw()
    "#);
    press(&mut game, Buttons::START);
    tick(&mut game, 18);
    eval(&mut game, r#"
        local s=state.job.intro.scene
        assert(s.t==state.pauseTime and s.line==2 and s.voice==state.pauseVoice)
    "#);
    press(&mut game, Buttons::START);
    tick(&mut game, 1);
    eval(&mut game, r#"
        local s=state.job.intro.scene
        assert(s.t>state.pauseTime and s.t<state.pauseTime+.02 and s.voice==state.pauseVoice)
        s.t=11.7
    "#);
    tick(&mut game, 1);
    {
        let core = game.core();
        let seat = &core.roster[0];
        assert_eq!(seat.cam_prev, seat.cam, "the return cut should start on the couch");
    }
    eval(&mut game, "assert(state.job.intro.scene.line==4 and camera.get(1).fov<29); draw()");
    press(&mut game, Buttons::NORTH);
    tick(&mut game, 22);
    for _ in 0..10 { game.tick(&[back, Controls::default()]); }
    eval(&mut game, r#"
        assert(state.job.intro.step==4 and state.waypoint.kind=="lift" and not state.job.intro.scene)
        assert(camera.get(1).fov==58 and math.abs(camera.get(1).near-.05)<.001 and state.walker.pos.z>state.here.z+.2)
    "#);
    tick(&mut game, 10);
    board_lift(&mut game);
    press(&mut game, Buttons::RIGHT);
    press(&mut game, Buttons::SOUTH);
    tick(&mut game, 290);
    eval(&mut game, r#"
        assert(state.job.intro.step==5 and state.waypoint.kind=="heli")
        local h=state.fleet.vehicles[9]
        world.place(state.walker.body,h.pos+vector.create(0,.90,2.4))
    "#);
    tick(&mut game, 3);
    press(&mut game, Buttons::NORTH);
    tick(&mut game, 1);
    eval(&mut game, r#"
        local m=state.job.intro
        assert(m.step==6 and m.total==7 and state.waypoint.kind=="ship")
        assert(m.flight.total==3 and m.flight.cleared==0 and state.city.buildings[m.flight.club])
        assert(vector.magnitude(state.waypoint.pos-world.get(state.city.ferry).pos)<26)
        assert(state.waypoint.pos==m.flight.pos and not state.waypoint.radius)
        state.combat.players[1].defeats+=1
        draw()
    "#);
    tick(&mut game, 1);
    eval(&mut game, r#"
        assert(state.job.intro.step==6 and state.job.intro.flight.cleared==0,"unrelated score counted")
        local h=state.fleet.vehicles[9]
        world.place(h.body,state.waypoint.pos+vector.create(0,world.get(h.body).size.y/2+15,0))
    "#);
    // Both waves advance automatically while the player remains nearby.
    tick(&mut game, 105);
    eval(&mut game, r#"
        local f=state.job.intro.flight
        assert(f.near and f.cleared==1 and not state.fleet.vehicles[9].grounded)
        draw()
    "#);
    tick(&mut game, 181);
    eval(&mut game, r#"
        local m,h=state.job.intro,state.fleet.vehicles[9]
        assert(m.step==7 and m.flight.total==4 and state.waypoint.kind=="club")
        assert(m.flight.pos==state.waypoint.pos and state.job.success[1].label=="SHIP CLEARED")
        local b=state.city.buildings[m.flight.club]
        assert(math.abs(m.flight.pos.x-b.x)<=b.w/2 and math.abs(m.flight.pos.z-b.z)<=b.d/2)
        world.place(h.body,m.flight.pos+vector.create(0,world.get(h.body).size.y/2+15,0))
        draw()
    "#);
    tick(&mut game, 425);
    eval(&mut game, r#"
        assert(state.job.intro.status=='complete' and not state.waypoint)
        assert(state.job.success[1].label=="CLUBHOUSE CLEARED" and not state.fleet.vehicles[9].grounded)
        draw()
    "#);
    tick(&mut game, 330);
    eval(&mut game, r#"
        assert(state.job.intro.status=="complete" and not state.waypoint and not state.job.success)
        assert(state.walker.mode=="fly" and state.walker.vehicle==9)
        draw()
    "#);
    // The partner stayed at the station and can take another note.
    for key in [Buttons::NORTH, Buttons::LEFT, Buttons::SOUTH] {
        game.tick(&[Controls::default(), Controls { pressed: Buttons(key), ..Default::default() }]);
    }
    tick(&mut game, 1);
    eval(&mut game, r#"
        assert(not state.job.intro and state.job.leg==1 and state.job.completed==0)
        assert(state.waypoint.pos==state.job.stops.drive[2].pos)
    "#);
    game.restart();
    tick(&mut game, 3);
    undercover(&mut game);
    eval(&mut game, r#"
        local m=state.job.intro
        assert(m.step==2 and m.flight.lot.damage==0 and m.flight.lot.reserved)
        assert(humans.room("ravioli")==3)
        m.step=5
        for id=1,2 do
            local p,h=state.fleet.players[id],state.fleet.vehicles[10-id]
            p.mode,p.vehicle,p.flightRole="fly",10-id,"pilot"
            h.owner,h.grounded=id,false
        end
    "#);
    tick(&mut game, 2);
    eval(&mut game, r#"
        local m=state.job.intro
        assert(m.step==6 and m.flight.cleared==0)
        for i=8,9 do
            local h=state.fleet.vehicles[i]
            world.place(h.body,m.flight.pos+vector.create(if i==8 then 14 else -14,20,0))
        end
    "#);
    tick(&mut game, 100);
    eval(&mut game, r#"
        local m=state.job.intro
        assert(m.flight.cleared==1 and humans.room("ravioli")==1,"two crews advanced the same wave twice")
    "#);
}

#[test]
fn flight_recovery_marks_a_spare_and_waits_for_a_clear_pad() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(2), fresh: true, ..Default::default()
    }, None).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    tick(&mut game, 3);
    undercover(&mut game);
    eval(&mut game, r#"
        local m,h,p=state.job.intro,state.fleet.vehicles[9],state.fleet.players[1]
        m.step=5
        h.pos,h.grounded=vector.create(205,.5,59),false
        world.place(h.body,h.pos+vector.create(0,world.get(h.body).size.y/2,0))
        world.place(p.body,m.homes[9].pos+vector.create(0,.88,1))
    "#);
    tick(&mut game, 4);
    eval(&mut game, r#"
        local m=state.job.intro
        assert(m.pickup.kind=="heli" and state.waypoint.pos==state.fleet.vehicles[8].pos)
        m.lost[9]=7.99
        draw()
    "#);
    tick(&mut game, 3);
    eval(&mut game, r#"
        local m,h,p=state.job.intro,state.fleet.vehicles[9],state.fleet.players[1]
        assert(h.pos.x>178 and state.waypoint.pos==state.fleet.vehicles[8].pos)
        world.place(p.body,m.homes[9].pos+vector.create(0,.88,6))
    "#);
    tick(&mut game, 3);
    eval(&mut game, r#"
        local m,h=state.job.intro,state.fleet.vehicles[9]
        assert(h.pos==m.homes[9].pos and h.grounded and not h.owner)
        assert(state.waypoint.pos==h.pos and m.pickup.roof)
    "#);
}

#[test]
fn private_lounge_finishes_without_input_and_plays_once() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(1), fresh: true, ..Default::default()
    }, None).unwrap();
    game.echo = false;
    // Logic tests drive the controls the mission shots would pause.
    game.luau("state.cutscenes=false").unwrap();
    let solo = |game: &mut LuaGame, count: usize| {
        for _ in 0..count { game.tick(&[Controls::default()]); }
        assert!(game.errors().is_empty(), "{:?}", game.errors());
    };
    solo(&mut game, 2);
    undercover(&mut game);
    eval(&mut game, r#"
        local b=state.city.floors[state.city.towers[1].rooms[13]]
        local p=state.fleet.players[1]
        state.job.intro.step=3
        world.set(b.shell,{solid=false})
        p.floorId=b.id
        p.view,p.walk.yaw=math.pi,math.pi
        world.place(p.body,vector.create(b.x-.64,b.y+.88,b.z-1.42))
    "#);
    solo(&mut game, 46);
    for (line, seconds) in [(1,1.),(1,2.95),(1,4.4),(2,5.),(2,7.),(3,7.7),(3,9.9),(4,11.8),(5,14.),(5,18.9)] {
        // The second establishing frame uses a side-by-side viewport.
        let w = if seconds == 2.95 { 638. } else { 1280. };
        game.core().views = vec![[0.,0.,w,720.]];
        eval(&mut game, &format!("state.job.intro.scene.t={seconds}"));
        solo(&mut game, 1);
        eval(&mut game, &format!(r#"
            local s=state.job.intro.scene
            assert(s.line=={line})
            local pop=state.population
            local host=state.interiors.activities[s.room][1]
            local cast,cat=host.cast,host.cat
            assert(#cast.guards==2)
            for i,name in {{"host","valet","steward"}} do
                local id=pop.rooms[s.room][i]
                local actor=assert(pop.pedestrians.active[id])
                assert(actor==pop.profiles[id] and pop.residents[id].profile==name)
                local free,capacity=humans.room(name)
                assert(free==0 and capacity==1,"missing fitted actor in "..name)
                assert(humans.head(actor) and humans.joint(actor,"hand_r"))
            end
            local focus=if s.line==4 then world.get(cat.head).pos
                elseif s.line==2 then humans.head(pop.avatars[s.id]) else cast.headPos
            local x,y=hud.project(focus,1)
            local _,_,w,h=hud.view(1)
            assert(x and x>.16*w and x<.84*w and y>.16*h and y<.76*h,"speaker outside frame")
            local cam=camera.get(1)
            local pos=cam.pos
            local ray=focus-pos
            local axis=vector.normalize(cam.target-pos)
            assert(vector.dot(ray,axis)>cam.near)
            if s.shot=="company" then
                assert(math.abs(x/w-.5)<.055 and axis.x>.99)
                for _,guard in cast.guards do
                    for _,point in {{guard.pos,guard.pos+vector.create(0,1.9,0)}} do
                        local a,b=hud.project(point,1)
                        assert(a>.08*w and a<.92*w and b>.11*h and b<.85*h,"entourage cropped")
                        local path=point-pos
                        assert(vector.dot(path,axis)>cam.near)
                        if point.y>guard.pos.y then
                            assert(not world.raycast(pos,path,vector.magnitude(path),{{tag="city"}}))
                        end
                    end
                end
            elseif s.line==1 then
                local a,b=hud.project(world.get(cat.head).pos,1)
                assert(a>.15*w and a<.85*w and b>.45*h and b<.83*h,"cat absent from close-up")
            end
            if s.line==2 then
                local p=state.fleet.players[s.id]
                local f=vector.create(-math.sin(p.yaw),0,-math.cos(p.yaw))
                assert(vector.dot(f,vector.normalize(-ray))>.82 and vector.magnitude(ray)<2)
                assert(vector.dot(f,vector.normalize(cast.headPos-focus))>.97)
            else
                -- A passer-by at the lift should be behind the near plane
                -- or clear of the line to the host, even on a narrow view.
                local function clear(feet)
                    local delta=feet-pos
                    if vector.dot(delta,axis)+.4<cam.near then return true end
                    local flat=vector.create(ray.x,0,ray.z)
                    local t=math.clamp(vector.dot(flat,delta)/vector.dot(flat,flat),0,1)
                    local gap=delta-flat*t
                    return gap.x^2+gap.z^2>.38^2
                end
                assert(clear(state.fleet.players[1].pos))
                for _,id in pop.rooms[s.room] do
                    local c=pop.residents[id]
                    if c.pose=="walk" and c.active then assert(clear(c.pos),"passer-by blocks the host") end
                end
            end
            assert(not world.raycast(pos,ray,vector.magnitude(ray),{{tag="city"}}),"blocked shot")
            draw()
        "#));
    }
    eval(&mut game, "state.job.intro.scene.t=19.14");
    let mut previous = game.core().roster[0].cam;
    for _ in 0..62 {
        solo(&mut game, 1);
        let next = game.core().roster[0].cam;
        assert!(next.pos.distance(previous.pos)<0.35 && next.target.is_finite(), "camera jumped {previous:?} -> {next:?}");
        previous = next;
    }
    eval(&mut game, r#"
        assert(state.job.intro.step==4 and not state.job.intro.scene)
        local cam,p=camera.get(1),state.fleet.players[1]
        assert(cam.fov==58 and math.abs(cam.near-.05)<.001 and state.job.success[1].label=="DEAL SEALED")
        assert(vector.magnitude(cam.pos-p.cam.pos)<.01 and math.abs(p.view-math.pi)<.001)
    "#);
}

#[test]
fn dispatch_and_moving_passenger_share_one_world_marker_between_views() {
    let mut game = two_seats();
    eval(&mut game, r#"
        assert(#world.find("objective-anchor") == 1 and #world.find("objective-beacon") == 2)
        local zone = world.get(world.find("objective-zone")[1])
        assert(zone.parent == state.waypoint.root and not zone.solid and zone.visible and zone.size.x == 18)
        assert(world.get(state.waypoint.root).pos == state.job.stops.drive[2].pos)
        state.testDispatchRoot = state.waypoint.root
        state.job.pause = 1
    "#);
    tick(&mut game, 1);
    eval(&mut game, r#"assert(not state.job.success and not state.waypoint and not world.exists(state.testDispatchRoot) and #world.find("objective-beacon")==0)"#);
    game.apply_story(PASSENGER).unwrap();
    tick(&mut game, 1);
    eval(&mut game, r#"
        assert(#world.find("objective-anchor") == 1 and #world.find("objective-zone") == 0)
        state.testPersonRoot = state.waypoint.root
        state.testPersonStart = world.get(state.waypoint.root).pos
    "#);
    tick(&mut game, 80);
    eval(&mut game, r#"
        local p = world.get(state.testPersonRoot).pos
        assert(p == state.storyCast:position("mara") and vector.magnitude(p-state.testPersonStart)>1)
        for _,id in world.find("objective-beacon") do
            local b=world.get(id)
            assert(b.parent==state.testPersonRoot and b.visible and not b.solid and b.world_pos.y>p.y+2)
        end
        assert(not state.story.success and state.storyCast:pose("mara","idle"))
    "#);
    tick(&mut game, 1);
    eval(&mut game, r#"
        assert(state.story.step==2 and state.story.action=="pickup")
        assert(state.story.success[1].label=="OBJECTIVE 1/4 COMPLETE")
    "#);
}

#[test]
fn completed_drive_and_landing_remain_visible_beside_the_next_order_in_both_views() {
    use warp::api::HudItem;
    let mut game = two_seats();
    // Put the first two destinations under parked vehicles. The second player
    // can finish the flight just one tick after the first finishes the drive.
    eval(&mut game, r#"
        local f = state.fleet
        local car, heli = f.vehicles[2], f.vehicles[8]
        state.job.stops.drive[2].pos = car.pos
        state.job.stops.fly[2].pos = heli.pos
        world.place(f.players[1].body, car.pos+vector.create(1.7,.85,0))
        world.place(f.players[2].body, heli.pos+vector.create(2.4,.85,0))
    "#);
    tick(&mut game, 2);
    let board = Controls { pressed: Buttons(Buttons::NORTH), ..Default::default() };
    game.tick(&[board, board]);
    tick(&mut game, 16);
    {
        let mut core = game.core();
        core.hud.clear();
        core.views = vec![[0.,0.,640.,360.], [640.,0.,640.,360.]];
    }
    eval(&mut game, "assert(state.job.leg==3 and state.job.lastDriver==2); draw()");
    {
        let core = game.core();
        for x in [0., 640.] {
            for label in ["DRIVE COMPLETE", "LANDING COMPLETE"] {
                assert!(core.hud.iter().any(|item| matches!(item, HudItem::Text { text, pos, .. }
                    if text==label && pos[0]>=x && pos[0]<x+640.)), "missing {label} in view at {x}");
            }
        }
    }
    // The full-screen wheel must not hide another player's progress.
    game.core().hud.clear();
    eval(&mut game, r#"
        local q=state.fleet.players[2]
        q.weaponWheelOpen=true
        draw()
        q.weaponWheelOpen=nil
    "#);
    assert_eq!(game.core().hud.iter().filter(|item| matches!(item,
        HudItem::Text { text, .. } if text=="LANDING COMPLETE")).count(), 2);
    tick(&mut game, 70);
    eval(&mut game, "assert(not state.job.success and state.job.leg==3)");
}

#[test]
fn custom_checkpoint_draws_the_authored_radius_and_clears_on_crossing() {
    let mut game = two_seats();
    game.apply_story(r#"
        local v = vector.create
        return {id="gate",title="Gate",cast={},steps={
            {op="checkpoint",pos=v(0,0,-38),radius=4.5,text="Through the gate."}
        }}
    "#).unwrap();
    tick(&mut game, 1);
    eval(&mut game,r#"
        local m = state.waypoint
        assert(m.kind=="checkpoint" and world.get(m.root).pos==state.story.target)
        assert(world.get(world.find("objective-zone")[1]).size.x==9 and #world.find("objective-post")==4)
        for _,id in world.find("objective-post") do
            local post=world.get(id)
            assert(not post.solid and math.abs(vector.magnitude(vector.create(post.pos.x,0,post.pos.z))-4.5)<.001)
        end
        local car=state.fleet.vehicles[1]
        world.place(state.fleet.players[1].body,car.pos+vector.create(1.4,.85,0))
    "#);
    tick(&mut game, 2);
    game.tick(&[Controls{pressed:Buttons(Buttons::NORTH),..Default::default()},Controls::default()]);
    tick(&mut game, 1);
    for offset in [10, 0] {
        eval(&mut game, &format!(r#"
            local seat=state.fleet.players[1]
            assert(seat.mode=="drive")
            local car=state.fleet.vehicles[seat.vehicle]
            vehicles.remove(car.native)
            car.native=vehicles.spawn(state.story.target+vector.create(0,0,{offset}),0)
            car.active=true
        "#));
        tick(&mut game, 1);
    }
    eval(&mut game, r#"
        assert(state.story.status=="complete" and not state.waypoint)
        assert(state.story.success[1].label=="OBJECTIVE 1/1 COMPLETE")
        for _,tag in {"objective-anchor","objective-zone","objective-post","objective-beacon"} do
            assert(#world.find(tag)==0)
        end
    "#);
}
