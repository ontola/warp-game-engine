//! The shipped city uses the same fitted body for firing, impacts and all paint variants.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn city() -> LuaGame {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(&path, &Overrides { seed: Some(1948), players: Some(2), ..Default::default() }, None).unwrap();
    game.echo = false;
    tick(&mut game, Controls::default(), 1);
    game
}

fn tick(game: &mut LuaGame, input: Controls, n: usize) {
    for _ in 0..n { game.tick(&[input, Controls::default()]); }
    assert!(game.errors().is_empty(), "{:?}", game.logs());
}

#[test]
fn a_real_crash_dents_both_body_ends_and_streams_only_the_hit_meshes() {
    let mut game = city();
    game.luau(r#"
        local v=vector.create
        local car=state.fleet.vehicles[1]
        assert(car.damage.total==0)
        local other=state.combat.cast:car("parked-test",{pos=car.pos+v(0,0,-22),yaw=0,paint="pearl"})
        state.crashOther=other.index
        local twin=state.combat.cast:car("unhit-test",{pos=other.pos+v(-8,0,0),yaw=0,paint="pearl"})
        state.crashTwin=twin.index
        local origin=other.pos+v(0,1.1,5)
        assert(vehicles.raycast(other.native,"toyama",origin,v(0,0,-1),10))
        assert(not vehicles.raycast(other.native,"toyama",origin+v(0,.55,0),v(0,0,-1),10))
        state.initialRear=vehicles.raycast(other.native,"toyama",other.pos+v(0,.7,5),v(0,0,-1),10)
        local surface=vehicles.closest_point(other.native,"toyama",other.pos+v(0,.55,6))
        assert(surface.z-other.pos.z>2 and surface.z-other.pos.z<2.3)
    "#).unwrap();
    let gas=Controls { mv:[0.,1.], ..Controls::default() };
    tick(&mut game, Controls { pressed:Buttons(Buttons::NORTH), ..Controls::default() },1);
    for _ in 0..320 {
        tick(&mut game,gas,1);
        if game.luau("return state.fleet.vehicles[state.crashOther].damage.total>.04").unwrap()=="true" { break; }
    }
    tick(&mut game,Controls::default(),16);
    game.luau(r#"
        local f=state.fleet; local a,b=f.vehicles[1],f.vehicles[state.crashOther]
        assert(a.damage.zones.front>.055 and b.damage.zones.rear>.055)
        assert(a.damage.zones.front>a.damage.zones.rear and b.damage.zones.rear>b.damage.zones.front)
        assert(a.dentActive and b.dentActive and world.get(b.body).visible and world.get(b.wheels[1]).visible)
        local dent=b.damage.dents[1]
        assert(dent and dent.depth>.05 and #b.damage.dents<=8)
        local v=vector.create
        local twin=f.vehicles[state.crashTwin]
        assert(twin.damage.total==0 and not twin.dentActive)
        local probe=dent.center+v(0,.33,0)-dent.inward*2
        local before=vehicles.raycast(twin.native,"toyama",twin.pos+probe,dent.inward,4)
        local after=vehicles.raycast(b.native,"toyama",b.pos+probe,dent.inward,4)
        assert(before and after and after>before+.035,"hit at actual contact must sink locally")
        local far=v(if dent.center.x<0 then .59 else -.59,.65,5)
        local d1=vehicles.raycast(b.native,"toyama",b.pos+far,v(0,0,-1),8)
        local d2=vehicles.raycast(twin.native,"toyama",twin.pos+far,v(0,0,-1),8)
        assert(d1 and d2 and math.abs(d1-d2)<.12,"opposite end of the bumper should keep its shape")
        state.savedDamage=b.damage.total
        -- The same parked car keeps its damage after both cameras leave.
        for _,p in f.players do
            if p.vehicle then f.vehicles[p.vehicle].owner=nil; p.vehicle=nil; p.mode="walk" end
            world.place(p.body,vector.create(400,.85,400))
        end
    "#).unwrap();
    tick(&mut game,Controls::default(),22);
    game.luau(r#"
        local b=state.fleet.vehicles[state.crashOther]
        assert(not b.dentActive and world.get(b.body).visible and b.damage.total==state.savedDamage)
        world.place(state.fleet.players[1].body,b.pos+vector.create(3,.85,3))
    "#).unwrap();
    tick(&mut game,Controls::default(),22);
    game.luau("local b=state.fleet.vehicles[state.crashOther]; assert(b.dentActive and world.get(b.body).visible and b.damage.total==state.savedDamage)").unwrap();
}

#[test]
fn damaged_sport_can_still_turn_brake_and_change_direction_repeatedly() {
    #[derive(serde::Deserialize)]
    struct Reading { speed: f64, yaw: f64, gear: i32 }

    let mut game = city();
    game.luau(r#"
        local v=vector.create
        vehicles.set_static_region("damage-course",{},{{pos=v(2000,-.5,0),size=v(600,1,600)}})
        -- Both seats drive the same course, with and without a crushed nose.
        for id,seat in state.fleet.players do
            local car=state.combat.cast:car("sport-"..id,{model="sport",pos=v(1850+100*id,0,0)})
            assert(car.assists and not car.missingWheels)
            car.owner,seat.vehicle,seat.mode=id,car.index,"drive"
            if id==2 then
                car.damage.total=.671554
                car.damage.zones.front,car.damage.zones.left=1,.065158
            end
        end
    "#).unwrap();
    let mut drive = |steer, pedal, ticks| {
        let input = Controls { mv: [steer, pedal], ..Controls::default() };
        for _ in 0..ticks { game.tick(&[input; 2]); }
        assert!(game.errors().is_empty(), "{:?}", game.logs());
        let data = game.luau(r#"
            local f=state.fleet
            local function sample(i)
                local c=f.vehicles[f.players[i].vehicle]
                return {speed=c.speed,yaw=c.yaw,gear=c.gear}
            end
            return {sample(1),sample(2)}
        "#).unwrap();
        eprintln!("steer={steer} pedal={pedal} ticks={ticks} clean and damaged: {data}");
        serde_json::from_str::<[Reading; 2]>(&data).unwrap()
    };
    let launch = drive(0., 1., 90);
    let stop = drive(0., -1., 90);
    let reverse = drive(0., -1., 90);
    let forward = drive(0., 1., 150);
    // Repeat with partial pedals just above each automatic shift threshold.
    let reverse_shift = drive(0., -0.55, 150);
    let reverse_again = drive(0., -1., 60);
    let forward_shift = drive(0., 0.45, 150);
    let forward_again = drive(0., 1., 60);
    let turn = drive(1., 1., 360);
    let end = drive(1., 1., 120);
    let [clean, dented] = launch;
    assert!(clean.speed > 8. && dented.speed > clean.speed * 0.75 && dented.speed < clean.speed);
    for i in 0..2 {
        assert!(stop[i].speed < 1.);
        assert!(reverse_shift[i].gear < 0 && forward_shift[i].gear > 0);
        for sample in [&reverse[i], &reverse_again[i]] {
            assert!(sample.gear < 0 && sample.speed < -3.);
        }
        for sample in [&forward[i], &forward_again[i]] {
            assert!(sample.gear > 0 && sample.speed > 2.);
        }
        // After six seconds of full lock, still turn at least 60° in two seconds.
        assert!(turn[i].speed > 5.5 && end[i].speed > 5.5);
        assert!((end[i].yaw - turn[i].yaw).cos() < 0.5);
    }
}

#[test]
fn scripted_fleet_damage_stays_bounded_across_split_screen() {
    let mut game = city();
    game.luau(r#"
        local f=state.fleet
        for i=1,13 do
            local car=state.combat.cast:car("damage-stream-"..i,{pos=vector.create(1+3*i,0,-8),yaw=.2})
            car.damage.total=.7
            car.damage.zones.front=.75
            car.damage.zones.right=.4
            car.damage.dents={{center=vector.create(-.6,.4,-2),inward=vector.create(.1,0,1),radius=.85,depth=.32}}
            if i==13 then car.missingParts=4 end
        end
    "#).unwrap();
    tick(&mut game,Controls::default(),20);
    game.luau(r#"
        local cars=0
        for _,car in state.fleet.vehicles do if car.dentActive then cars+=1 end end
        assert(cars==8 and #world.find("damage-panel")==0 and #world.find("vehicle-detail")==0)
        assert(world.count()+96<=world.capacity())
    "#).unwrap();
}

#[test]
fn ordinary_damage_starts_a_shared_fire_that_finishes_after_everyone_leaves() {
    let mut game = city();
    game.luau(r#"
        local car=state.fleet.vehicles[1]
        car.damage.total=.78
        local seat=state.fleet.players[1]
        world.place(seat.body,car.pos+vector.create(0,.85,5.6))
        seat.view,seat.pitch=0,-.14
        state.fireBody,state.fireNative=car.body,car.native
    "#).unwrap();
    let fire = Controls { pressed: Buttons(Buttons::RIGHT_TRIGGER), ..Default::default() };
    tick(&mut game, fire, 1);
    game.luau(r#"
        local car=state.fleet.vehicles[1]
        assert(car.damage.total>.78 and car.damage.total<.82 and not car.burnRemaining)
    "#).unwrap();
    tick(&mut game, Controls::default(), 25);
    tick(&mut game, fire, 1);
    game.luau(r#"
        local car=state.fleet.vehicles[1]
        assert(car.burnRemaining>5.9 and car.fireOwner==1 and not car.wrecked)
        world.place(state.fleet.players[1].body,vector.create(0,.85,-150))
        world.place(state.fleet.players[2].body,car.pos+vector.create(3,.85,3))
    "#).unwrap();
    tick(&mut game, Controls::default(), 155);
    game.luau(r#"
        local f=state.fleet
        local car=f.vehicles[1]
        assert(f.firePulse>10 and car.burnRemaining>3 and car.burnRemaining<3.6)
        assert(not car.wrecked and car.body==state.fireBody and car.native==state.fireNative)
        state.lastFirePulse=f.firePulse
        world.place(f.players[2].body,vector.create(2,.85,-150))
    "#).unwrap();
    tick(&mut game, Controls::default(), 55);
    game.luau(r#"
        local f=state.fleet
        local car=f.vehicles[1]
        assert(f.firePulse==state.lastFirePulse and not car.wrecked)
        assert(car.burnRemaining<3 and not car.charred and world.get(car.body).visible)
        assert(world.get(car.body).shape==car.model and not string.find(car.model,"wreck"))
    "#).unwrap();
    tick(&mut game, Controls::default(), 160);
    game.luau(r#"
        local car=state.fleet.vehicles[1]
        assert(car.wrecked and car.charred and not car.burnRemaining)
        assert(car.damage.disabled and car.damage.total==1 and not car.voice)
        assert(car.native==state.fireNative and car.body==state.fireBody and world.exists(car.body))
        assert(car.missingParts==126 and car.missingWheels==15)
        assert(car.wreckFireRemaining>23 and state.fleet.firePulse==state.lastFirePulse)
        world.place(state.fleet.players[2].body,car.pos+vector.create(5,.85,5))
    "#).unwrap();

    // The distant blast has passed. A returning observer sees fresh wreck
    // effects until the same shared timer runs out, without a second explosion.
    tick(&mut game, Controls::default(), 300);
    let effects = |game: &LuaGame| game.core().world.explosions.as_ref().unwrap().len();
    assert!(effects(&game) >= 4);
    game.luau(r#"
        local car=state.fleet.vehicles[1]
        assert(car.wreckFireRemaining>18 and car.wreckFireRemaining<19)
        assert(state.fleet.firePulse>state.lastFirePulse)
    "#).unwrap();
    tick(&mut game, Controls::default(), 720);
    game.luau("assert(state.fleet.vehicles[1].wreckFireRemaining < 7)").unwrap();
    assert!(effects(&game) > 0);
    tick(&mut game, Controls::default(), 650);
    game.luau("assert(not state.fleet.vehicles[1].wreckFireRemaining and state.fleet.vehicles[1].charred)").unwrap();
    assert_eq!(effects(&game), 0);
    assert_eq!(game.core().world.explosions.as_ref().unwrap().explosion_stats().full, 1);
}

// The second parked car has no waiting driver. Put the two local players at
// opposite doors so these checks do not depend on the session's spawn order.
fn at_car_doors() -> LuaGame {
    let mut game = city();
    game.luau(r#"
        local f,v=state.fleet,vector.create
        local c=f.vehicles[2]
        world.place(f.players[1].body,c.pos+v(-2,.85,0))
        world.place(f.players[2].body,c.pos+v(2,.85,0))
    "#).unwrap();
    tick(&mut game, Controls::default(), 1);
    game
}

#[test]
fn losing_the_driver_keeps_one_motor_until_the_next_deliberate_exit() {
    let mut game = at_car_doors();
    let board = Controls { pressed: Buttons(Buttons::NORTH), ..Controls::default() };
    tick(&mut game, board, 1);
    tick(&mut game, Controls::default(), 5);
    game.luau(r#"
        local c=state.fleet.vehicles[2]
        assert(c.owner==1 and not c.passenger and c.voice and c.voiceFull)
        state.originalVoice=c.voice
        c.speed,c.rpm=6,4200
        player_left(players.get(1))
        assert(not c.owner and c.runOn and c.voice==state.originalVoice)
        c.speed=0
    "#).unwrap();
    tick(&mut game, Controls::default(), 20);
    game.luau(r#"
        local c=state.fleet.vehicles[2]
        assert(c.voice==state.originalVoice and c.runOn.rpm>900 and c.runOn.rpm<4200)
    "#).unwrap();
    tick(&mut game, Controls::default(), 120);
    game.luau(r#"
        local c=state.fleet.vehicles[2]
        local idle=({motor_sport=850,motor_wagon=800})[c.motorSound] or 900
        assert(c.voice==state.originalVoice and math.abs(c.runOn.rpm-idle)<4)
    "#).unwrap();
    game.tick(&[Controls::default(), board]);
    tick(&mut game, Controls::default(), 5);
    game.luau("local c=state.fleet.vehicles[2]; assert(c.owner==2 and not c.runOn and c.voice==state.originalVoice)").unwrap();
    game.tick(&[Controls::default(), board]);
    tick(&mut game, Controls::default(), 1);
    game.luau("local c=state.fleet.vehicles[2]; assert(not c.owner and not c.runOn and not c.voice)").unwrap();
}

#[test]
fn both_occupied_seats_retire_on_the_wreck_tick_and_return_once() {
    let mut game = at_car_doors();
    let board = Controls { pressed: Buttons(Buttons::NORTH), ..Controls::default() };
    game.tick(&[board,board]);
    tick(&mut game, Controls::default(), 5);
    game.luau(r#"
        local c=state.fleet.vehicles[2]
        assert(c.owner==1 and c.passenger==2 and c.voice)
        c.burnRemaining=.025
        state.originalPaint=world.get(c.body).shape
    "#).unwrap();
    tick(&mut game, Controls::default(), 1);
    game.luau(r#"
        local c=state.fleet.vehicles[2]
        assert(c.burnRemaining>0 and not c.wrecked and not c.charred)
        assert(world.get(c.body).shape==state.originalPaint)
    "#).unwrap();
    tick(&mut game, Controls::default(), 1);
    game.luau(r#"
        local c=state.fleet.vehicles[2]
        assert(c.wrecked and c.charred and world.get(c.body).shape~=state.originalPaint)
        assert(not c.owner and not c.passenger and not c.voice and not c.runOn)
        for _,p in state.fleet.players do
            assert(p.health==0 and p.respawnIn and not p.vehicle and not p.seatedPos)
        end
    "#).unwrap();
    tick(&mut game, board, 1);
    tick(&mut game, Controls::default(), 160);
    game.luau(r#"
        assert(state.fleet.vehicles[2].wreckFireRemaining)
        for _,p in state.fleet.players do
            assert(p.health==100 and not p.respawnIn and p.mode=="walk" and not p.vehicle)
            assert(vector.magnitude(world.get(p.body).pos-p.pos-vector.create(0,.85,0))<.01)
        end
    "#).unwrap();
}

#[test]
fn leaving_on_the_last_tick_gives_only_one_distance_based_health_change() {
    let mut game = at_car_doors();
    let board = Controls { pressed: Buttons(Buttons::NORTH), ..Controls::default() };
    tick(&mut game, board, 1);
    game.luau(r#"
        local f=state.fleet
        assert(f.vehicles[2].owner==1)
        world.place(f.players[2].body,f.vehicles[2].pos+vector.create(-7,.85,0))
        f.vehicles[2].burnRemaining=.001
    "#).unwrap();
    tick(&mut game, board, 1);
    game.luau(r#"
        local f,v=state.fleet,vector.create
        local c=f.vehicles[2]
        assert(c.wrecked and not c.owner and f.players[1].mode=="walk")
        assert(0<f.players[1].health and f.players[1].health<f.players[2].health and f.players[2].health<100)
        state.afterWreck={}
        for i,p in f.players do
            local d=vector.magnitude(p.pos+v(0,.97,0)-(c.pos+v(0,.76,0)))
            assert(math.abs(p.health-(100-100*(1-d/14)^2))<.001)
            state.afterWreck[i]=p.health
        end
    "#).unwrap();
    tick(&mut game, Controls::default(), 20);
    game.luau("for i,p in state.fleet.players do assert(p.health==state.afterWreck[i]) end").unwrap();
}

#[test]
fn a_wreck_releases_both_cast_seats_and_preserves_bystander_falloff() {
    let mut game = city();
    game.luau(r#"
        local f,s,v=state.fleet,state.combat,vector.create
        local c=f.vehicles[1]
        local driver=assert(f.drivers.people["1"])
        assert(driver.rideId==1 and s.cast:ride("rook",c,"passenger"))
        driver.nextExit=game.time()+1
        local other=assert(s.cast.people.vex)
        other.route,other.arrived,other.pose=nil,false,"idle"
        other.pos=c.pos+v(-9,0,0)
        world.place(other.body,other.pos+v(0,.85,0))
        c.burnRemaining=.001
    "#).unwrap();
    tick(&mut game, Controls::default(), 1);
    game.luau(r#"
        local f,s=state.fleet,state.combat
        local c=f.vehicles[1]
        assert(c.wrecked and not c.storyDriver and not c.storyPassenger)
        assert(f.drivers.people["1"].dead and s.enemies.rook.health==0)
        assert(s.enemies.vex.health>0 and s.enemies.vex.health<2)
    "#).unwrap();
}

#[test]
fn a_road_strike_leaves_a_stain_on_the_moving_car() {
    let mut game = city();
    let idle = Controls::default();
    tick(&mut game, Controls { pressed: Buttons(Buttons::NORTH), ..idle }, 1);
    let gas = Controls { mv: [0., 1.], ..idle };
    for _ in 0..260 {
        tick(&mut game, gas, 1);
        if game.luau("return state.fleet.vehicles[1].speed > 11").unwrap() == "true" { break; }
    }
    game.luau(r#"
        local car=state.fleet.vehicles[1]
        assert(car.speed>11)
        local heading=vector.normalize(car.pos-car.prevPos)
        world.place(state.fleet.players[2].body,car.pos+heading*6+vector.create(.24,.85,0))
        assert(#world.find("car-stain")==0)
    "#).unwrap();
    for _ in 0..90 {
        tick(&mut game, gas, 1);
        if game.luau("return #world.find('car-stain')>0").unwrap() == "true" { break; }
    }
    game.luau(r#"
        local c=state.fleet.vehicles[1]
        local m=assert(state.combat.effects.carStains and state.combat.effects.carStains[1],"missing bumper stain")
        local e=world.get(m.id)
        assert(m.body==c.body and m.car==1 and e and m.anchor.z < -1.5)
        state.stainId,state.stainStart,state.localStain=m.id,e.world_pos,e.pos
    "#).unwrap();
    tick(&mut game, gas, 8);
    game.luau(r#"
        local e=assert(world.get(state.stainId))
        assert(vector.magnitude(e.world_pos-state.stainStart)>.6)
        assert(vector.magnitude(e.pos-state.localStain)<.025)
        assert(#world.find("car-stain")==1)
        state.combat.effects.carStains[1].life=0
    "#).unwrap();
    tick(&mut game, idle, 1);
    assert_eq!(game.luau("return world.exists(state.stainId)").unwrap(), "false");
}
