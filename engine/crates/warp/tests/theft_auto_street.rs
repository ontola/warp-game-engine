//! Street widths, pedestrian routes and the nighttime light pool use the generated city.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

#[test]
fn street_furniture_stays_at_the_curb_and_lights_are_shared_across_seats() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut layouts = Vec::new();
    for seed in [1948, 925, 53154, 1948] {
        let mut game = LuaGame::load(
            &dir,
            &Overrides {
                seed: Some(seed),
                players: Some(4),
                ..Default::default()
            },
            None,
        )
        .unwrap();
        game.echo = false;
        for _ in 0..5 {
            game.tick(&[Controls::default(); 4]);
        }
        assert!(game.errors().is_empty(), "{:?}", game.errors());
        let layout = game.luau(r#"
            local city=state.city
            for tag,radius in {["street-tree"]=3.75,["shrub-bed"]=2} do
                local plants=world.find(tag)
                assert(#plants==(if tag=="street-tree" then 52 else 27))
                for _,id in plants do
                    local plant=world.get(id)
                    local reach=plant.size.x*radius
                    for _,b in city.buildings do
                        local dx,dz=math.abs(plant.pos.x-b.x),plant.pos.z-b.z
                        local u,v=math.max(dx-b.w/2,0),math.max(math.abs(dz)-b.d/2,0)
                        assert(u*u+v*v>reach*reach,"foliage through a wall")
                        if dz>=b.d/2 and dz<=28 then
                            assert(dx>1.8+reach,"foliage across an entrance")
                        end
                    end
                end
            end
            local lamps,bins=world.find("street-lamp"),world.find("street-bin")
            local layout={}
            local function check(id,offset)
                local e=world.get(id)
                local p=e.pos
                local x=math.abs(p.x-56*math.round(p.x/56))
                local z=math.abs(p.z-56*math.round(p.z/56))
                assert(math.abs(math.min(x,z)-offset)<.001 and math.max(x,z)>12,"curb/crossing")
                for _,b in city.buildings do
                    assert(math.abs(p.x-b.door.x)>=1.8 or p.z<b.door.z-.5 or p.z>=b.door.z+16,"door")
                end
                table.insert(layout,string.format("%.2f,%.2f",p.x,p.z))
                return p,e
            end
            local byBlock={}
            local starterLamp,starterBin=false,false
            for i,id in lamps do
                local p,e=check(id,6.74)
                local d=vector.create(math.sin(e.rot.y),0,math.cos(e.rot.y))
                local head=p+1.87*d+vector.create(0,5.23,0)
                assert(vector.magnitude(head-city.lamps[i])<.002)
                local across=math.min(math.abs(head.x-56*math.round(head.x/56)),math.abs(head.z-56*math.round(head.z/56)))
                assert(across<5,"lamp must overhang the road")
                local vertical=math.abs(d.x)>.5
                local line=math.round((if vertical then p.x else p.z)/56)
                local block=math.floor((if vertical then p.z else p.x)/56)
                local key=string.format("%s,%d,%d",tostring(vertical),line,block)
                byBlock[key]=(byBlock[key] or 0)+1
                local range=city.lampRanges[i]
                assert(range>=0 and range<=8.5)
                for _,b in city.buildings do
                    local dx=math.max(0,math.abs(head.x-b.x)-b.w/2)
                    local dz=math.max(0,math.abs(head.z-b.z)-b.d/2)
                    assert(range*range<=dx*dx+dz*dz,"street accent reaches behind a wall")
                end
                starterLamp=starterLamp or vector.magnitude(p-vector.create(6.74,.12,17.4))<.002
            end
            for _,id in bins do
                local p,e=check(id,6.55)
                assert(e.solid,"bin should have a compact collision footprint")
                starterBin=starterBin or vector.magnitude(p-vector.create(6.55,.12,14.1))<.002
                for _,lamp in lamps do assert(vector.magnitude(p-world.get(lamp).pos)>1.75) end
            end
            assert(starterLamp and starterBin and #city.lamps==#lamps)
            assert(#lamps==120 and #bins>=22)
            for _,vertical in {true,false} do
                for line=-3,3 do
                    for block=-3,2 do
                        local key=string.format("%s,%d,%d",tostring(vertical),line,block)
                        assert(byBlock[key]==(if math.abs(line)<=1 then 2 else 1),"unlit road segment")
                    end
                end
            end
            return table.concat(layout,";")
        "#).unwrap();
        game.luau(r#"
            state.clock.hour=23
            for _,p in state.fleet.players do world.place(p.body,vector.create(5,.85,17.4)) end
        "#).unwrap();
        for _ in 0..16 {
            game.tick(&[Controls::default(); 4]);
        }
        assert!(
            game.core()
                .lamps
                .iter()
                .any(|lamp| (lamp.pos.x - 4.87).abs() < 0.002
                    && (lamp.pos.y - 5.35).abs() < 0.002
                    && (lamp.pos.z - 17.4).abs() < 0.002
                    && lamp.intensity > 0.
                    && lamp.range > 0.
                    && lamp.range <= 8.5),
            "the starter lamp must light the street after dusk"
        );
        assert!(game.core().lamps.len() <= 2, "one pool for overlapping seats");
        let counts=game.luau("return {lamps=#world.find('street-lamp'), bins=#world.find('street-bin'), base=world.count()}").unwrap();
        game.luau(
            r#"
            for i,index in {1,25,60,95} do
                local head=state.city.lamps[index]
                world.place(state.fleet.players[i].body,vector.create(head.x,.85,head.z))
            end
        "#,
        )
        .unwrap();
        for _ in 0..16 {
            game.tick(&[Controls::default(); 4]);
        }
        let night = game.core().lamps.len();
        println!("street seed {seed} {counts}, four districts at night {night}");
        assert!((4..=8).contains(&night));
        game.luau("state.clock.hour=12").unwrap();
        for _ in 0..16 {
            game.tick(&[Controls::default(); 4]);
        }
        assert!(game.core().lamps.is_empty());
        assert!(game.errors().is_empty(), "{:?}", game.errors());
        layouts.push(layout);
    }
    assert_eq!(layouts[0], layouts[3]);
    assert_ne!(layouts[0], layouts[1]);
    assert_ne!(layouts[1], layouts[2]);
}

fn street_game() -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(
        &dir,
        &Overrides { seed: Some(1948), ..Default::default() },
        None,
    )
    .unwrap();
    game.echo = false;
    game.tick(&[Controls::default()]);
    assert!(game.errors().is_empty(), "{:?}", game.errors());
    game
}

#[test]
fn shuttering_a_shop_removes_only_its_own_exterior_light() {
    let mut game = street_game();
    game.luau(r#"
        local city = state.city
        local owners = {}
        for _,building in city.buildings do
            if building.exteriorShop then table.insert(owners,building) end
        end
        assert(#owners==2 and owners[1].x<0 and owners[2].x>0)
        assert(owners[1].exteriorShop.pavement~=owners[2].exteriorShop.pavement)
        local function checkStore(owner,on)
            local shop=owner.exteriorShop
            assert(shop.enabled==on)
            assert(world.get(shop.pavement).surface==(if on then shop.pavementSurface else 0))
            assert(shop.pavementSurface>=42 and shop.pavementSurface<=54)
            assert(11+(shop.pavementSurface-42)/4<=math.abs(owner.x)-owner.w/2)
            for _,id in shop.awnings do
                if world.exists(id) then assert(world.get(id).surface==(if on then 55 else 18)) end
            end
            assert(#shop.displays==2)
            for _,id in shop.displays do
                assert(world.get(id).surface==(if on then 56 else 57))
            end
        end
        local a,b=owners[1],owners[2]
        checkStore(a,true)
        checkStore(b,true)
        world.remove(a.exteriorShop.awnings[1])
        assert(set_shop_lights(a.id,false))
        checkStore(a,false)
        checkStore(b,true)
        assert(set_shop_lights(a.id,true))
        checkStore(a,true)
        assert(set_shop_lights(b.id,false))
        checkStore(a,true)
        checkStore(b,false)
        assert(not set_shop_lights(-1,false))
    "#).unwrap();
}

#[test]
fn raised_blocks_support_both_walking_lanes_and_stay_level_to_the_doors() {
    let mut game = street_game();
    game.luau(r#"
        local v, city = vector.create, state.city
        local query = {tag="city"}
        local function height(x,z)
            return assert(world.raycast(v(x,.45,z),v(0,-1,0),1,query)).point.y
        end
        local function check(x,z,y)
            local actual=height(x,z)
            assert(math.abs(actual-y)<.002,
                string.format("at (%.2f,%.2f), expected %.3f, got %.3f",x,z,y,actual))
        end
        assert(#world.find("sidewalk")>0 and #city.walkLoops==36)
        for _,loop in city.walkLoops do
            local center=(loop[1]+loop[3])*.5
            for _,p in loop do
                assert(math.abs(p.y-.12)<.001)
                for _,d in {-.4,0,.4} do
                    check(p.x+d*math.sign(p.x-center.x),p.z+d*math.sign(p.z-center.z),.12)
                end
            end
        end
        for _,b in city.buildings do
            assert(math.abs(b.door.y-.12)<.001 and math.abs(b.y-.12)<.001)
            local street=56*math.ceil(b.door.z/56)
            -- Include the old inside edge of the sidewalk and the forecourt.
            for z=b.door.z+.55,street-7.6,.5 do check(b.door.x,z,.12) end
        end
        local tower=city.towers[1]
        local lobby=city.buildings[tower.rooms[0]]
        assert(math.abs(city.floors[tower.rooms[1]].y-lobby.h-.12)<.002)
        for _,b in city.floors do
            local shell=world.get(b.shell)
            assert(math.abs(shell.pos.y-shell.size.y*.5-b.y)<.002)
        end
        -- Five dock yards and two helipads have a dropped kerb on their south side.
        local function driveway(x,z)
            check(x,z+.5,0)
            for _,dx in {-2,0,2} do
                check(x+dx,z-.5,.04)
                check(x+dx,z-1,.08)
                check(x+dx,z-1.6,.12)
            end
            check(x-4,z-.5,.12)
            check(x+4,z-.5,.12)
        end
        for iz=-3,2 do driveway(if iz==0 then 140 else 150,(iz+1)*56-6) end
        driveway(-140,-62)
        -- Compare the low zebra apron with the ordinary kerb on the same block.
        check(6.5,7,.04)
        check(6.5,11,.12)
        local body=state.fleet.players[1].body
        for _,z in {7,11,26} do
            check(5.5,z,0)
            world.place(body,v(5.5,.85,z))
            for _,direction in {1,-1} do
                for step=1,45 do
                    local _,grounded=world.move(body,v(6*direction,-.5,0),1/60,query)
                    local pos=world.get(body).pos
                    local floor=height(pos.x,z)
                    assert(grounded and math.abs(pos.y-.85-floor)<.003,
                        string.format("walk at (%.6f, %d), feet %.4f, floor %.4f, grounded %s",
                            pos.x,z,pos.y-.85,floor,tostring(grounded)))
                end
                assert(math.abs(world.get(body).pos.x-(if direction==1 then 10 else 5.5))<.002)
            end
        end
    "#)
    .unwrap();
}

#[test]
fn stepping_out_onto_the_pavement_and_walking_from_the_kerb_into_meridian() {
    let mut game = street_game();
    let idle = Controls::default();
    let board = Controls { pressed: Buttons(Buttons::NORTH), ..idle };
    game.luau(r#"
        local v, f=vector.create,state.fleet
        -- Face the driver's door towards the pavement, away from moving traffic.
        local car=f.vehicles[2]
        vehicles.relocate(car.native,v(6.38,.12,11),math.pi)
        car.active=true
        world.place(f.players[1].body,v(8,.97,11))
    "#).unwrap();
    game.tick(&[idle]);
    game.tick(&[board]);
    game.luau("assert(state.fleet.players[1].vehicle==2)").unwrap();
    game.tick(&[idle]);
    game.tick(&[board]);
    game.luau(r#"
        local p=state.fleet.players[1]
        assert(p.mode=="walk" and p.pos.x>7.6 and p.pos.x<8.4 and math.abs(p.pos.z-11)<.1)
        assert(p.pos.y>=.118 and p.pos.y<=.142,"exited below or above the pavement")
    "#).unwrap();
    for _ in 0..5 { game.tick(&[idle]); }
    game.luau(r#"
        local p=state.fleet.players[1]
        assert(p.walk.grounded and math.abs(p.pos.y-.12)<.002)
        local lobby=state.city.buildings[state.city.towers[1].rooms[0]]
        p.view=0
        world.place(p.body,vector.create(lobby.x,.97,-8))
    "#).unwrap();
    for _ in 0..150 {
        game.tick(&[Controls { mv: [0.,1.], ..idle }]);
        game.luau(r#"
            local p=state.fleet.players[1]
            assert(p.walk.grounded and math.abs(p.pos.y-.12)<.003,
                string.format("lost level contact at z=%.3f, y=%.3f",p.pos.z,p.pos.y))
        "#).unwrap();
    }
    game.luau(r#"
        local p=state.fleet.players[1]
        local lobby=state.city.buildings[state.city.towers[1].rooms[0]]
        assert(p.building==lobby.id and p.pos.z<lobby.door.z-1)
    "#).unwrap();
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

#[test]
fn road_tyres_follow_the_driveway_onto_the_raised_heliport() {
    let mut game = street_game();
    game.luau(r#"
        -- Keep the generated city's actual collision fields, isolate the
        -- approach from parked cars and passing traffic.
        vehicles.reset("city")
        local car=vehicles.spawn(vector.create(140,0,56),0)
        vehicles.drive(car,{throttle=.45})
        local road,apron
        for step=1,360 do
            vehicles.step(1/60)
            local p=vehicles.get(car)
            -- Average hub height cancels pitch and roll. The compact's
            -- wheel radius is 33 cm and wheels[i].x is suspension travel.
            if p.contact==1 then
                local y=p.pos.y-.33
                for _,wheel in p.wheels do y+=wheel.x/4 end
                if p.pos.z>53 then road=y end
                if p.pos.z<44 then apron=y; break end
            end
        end
        assert(road and math.abs(road)<.015,"tyres missed the road")
        assert(apron and math.abs(apron-.12)<.015,"tyres missed the raised helipad approach")
    "#).unwrap();
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}
