//! Street widths, pedestrian routes and the nighttime light pool use the generated city.
use app::{Controls, Game};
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
                starterLamp=starterLamp or vector.magnitude(p-vector.create(6.74,0,17.4))<.002
            end
            for _,id in bins do
                local p,e=check(id,6.78)
                assert(e.solid,"bin should have a compact collision footprint")
                starterBin=starterBin or vector.magnitude(p-vector.create(6.78,0,14.1))<.002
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
                    && (lamp.pos.y - 5.23).abs() < 0.002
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

#[test]
fn shuttering_a_shop_removes_only_its_own_exterior_light() {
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

    game.luau(r#"
        local city = state.city
        local owners = {}
        for _,building in city.buildings do
            if building.exteriorShop then table.insert(owners,building) end
        end
        assert(#owners==2 and owners[1].x<0 and owners[2].x>0)
        local function checkStore(owner,on)
            local shop=owner.exteriorShop
            assert(shop.enabled==on)
            local road=world.get(city.pavement)
            local pair=math.round(road.metal*255)
            local code=if owner.x<0 then pair%16 else math.floor(pair/16)
            assert(road.surface==0 and code==(if on then shop.front else 0))
            assert(shop.front>0 and 11+(shop.front-1)/4<=math.abs(owner.x)-owner.w/2)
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
