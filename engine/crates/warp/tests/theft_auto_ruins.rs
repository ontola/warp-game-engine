//! Ground-floor streaming and landable, driveable lots after skyline changes.
//! CPU only. Exercise the district entry point independently of input and FX.
use app::{Controls, Game};
use glam::Vec3;
use std::{fs, path::{Path, PathBuf}};
use warp::{LuaGame, Overrides, world::{LevelView, Shape, Spawn, World}};

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto")
}

fn copy_game(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_game(&entry.path(), &path);
        } else {
            fs::copy(entry.path(), path).unwrap();
        }
    }
}

fn eval(game: &mut LuaGame, code: &str) -> String {
    game.luau(code).unwrap_or_else(|err| panic!("{code}\n{err}"))
}

fn run(game: &mut LuaGame, ticks: usize, input: &[Controls]) {
    for _ in 0..ticks {
        game.tick(input);
    }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn with_city(players: usize, test: impl FnOnce(&mut LuaGame)) {
    // Warp resolves require only at module load. Expose the game's actual
    // imports to console checks in a private fixture, leaving main untouched.
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ruins-{}-{stamp}", std::process::id()));
    copy_game(&source(), &dir);
    let main = dir.join("main.luau");
    let script = fs::read_to_string(&main).unwrap();
    fs::write(main, format!(r#"testDistrict = require("district")
testCity = require("world")
testReactions = require("reactions")
{script}"#)).unwrap();
    let mut game = LuaGame::load(&dir, &Overrides {
        players: Some(players), seed: Some(1948), ..Default::default()
    }, None).unwrap();
    game.echo = false;
    run(&mut game, 6, &vec![Controls::default(); players]);
    eval(&mut game, r#"
        local t = {lots={}, peak=world.count()}
        state.ruinsTest = t
        for _,b in state.city.buildings do
            assert(b.damage==0)
            if b.lift then
                t.tower = b
            else
                table.insert(t.lots,b)
                if b.kind=="office" and t.office then t.other = b end
                t[b.kind] = t[b.kind] or b
            end
        end
        assert(#t.lots==51 and t.tower and t.hotel and t.office and t.other and t.warehouse)
        function testPlace(i,b,x,z)
            local p = state.fleet.players[i]
            p.view, p.walk.vel = 0, vector.zero
            world.place(p.body, b.door+vector.create(x,.85,z))
        end
    "#);
    test(&mut game);
    drop(game);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn street_voices_follow_game_time_and_use_a_private_bag() {
    with_city(2, |game| {
        let still = [Controls::default(); 2];
        eval(game, r#"
            local p=state.population
            assert(not p.reactions)
            local at=state.fleet.players[1].pos
            for i=1,40 do testReactions.hear(p,at+vector.create(i%4,0,0)) end
            local s=p.reactions
            assert(#s.queue==2 and not s.last)
            assert(s.queue[1].at-p.elapsed>=.2 and s.queue[2].at-s.queue[1].at>.24)
            state.voiceStart=p.elapsed
        "#);
        run(game, 6, &still);
        let pause = [Controls {pressed:app::Buttons(app::Buttons::START), ..Default::default()}, still[1]];
        run(game, 1, &pause);
        run(game, 60, &still);
        eval(game, r#"
            local p=state.population
            assert(p.elapsed-state.voiceStart<.15 and not p.reactions.last)
        "#);
        run(game, 1, &pause);
        run(game, 26, &still);
        eval(game, "assert(state.population.reactions.last and #state.population.reactions.queue==1)");
        run(game, 48, &still);
        eval(game, r#"
            local s=state.population.reactions
            assert(#s.queue==0 and #s.bag==10)
            local a,b={elapsed=0,seed=100},{elapsed=0,seed=100}
            local zero=vector.zero
            local seen,last={},nil
            for i=1,24 do
                for _,p in {a,b} do
                    testReactions.hear(p,zero)
                    for j=1,90 do
                        testReactions.hear(p,vector.create(45*j,0,0))
                    end
                    assert(#p.reactions.queue<=5)
                    p.elapsed+=.46
                    testReactions.tick(p,{zero,zero})
                    p.elapsed+=2
                    testReactions.tick(p,{zero,zero})
                    assert(#p.reactions.queue==0)
                    sound.play("dispatch",{db=-60})
                end
                local name=a.reactions.last
                assert(name and name==b.reactions.last and name~=last and not seen[name])
                last,seen[name]=name,true
                if i%12==0 then
                    for k=1,12 do assert(seen["panic_cry."..k]) end
                    table.clear(seen)
                end
            end
            local cancelled={elapsed=0,seed=5}
            local person={pos=zero}
            testReactions.hear(cancelled,zero,person)
            person.dead=true
            cancelled.elapsed=.46
            testReactions.tick(cancelled,{zero})
            assert(not cancelled.reactions.last and #cancelled.reactions.queue==0)
            testReactions.hear(state.population,vector.create(80,0,20))
            assert(#state.population.reactions.queue>0)
        "#);
        game.restart();
        run(game, 90, &still);
        eval(game, "assert(not state.population.reactions and state.population.elapsed<2)");
    });
}

#[test]
fn two_pilots_charge_one_lot_once_and_release_the_button_to_abort() {
    with_city(2, |game| {
        let still = [Controls::default(); 2];
        let both = [Controls { held: app::Buttons(app::Buttons::SELECT), ..Default::default() }; 2];
        eval(game, r#"
            local b=state.ruinsTest.office
            assert(not state.job.intro)
            for id=1,2 do
                local p,h=state.fleet.players[id],state.fleet.vehicles[id+7]
                p.mode,p.vehicle,p.flightRole="fly",id+7,"pilot"
                h.owner,h.grounded=id,false
                world.place(h.body,vector.create(b.x+(if id==1 then 9 else -9),b.top+10,b.z))
            end
        "#);
        run(game, 4, &still);
        run(game, 51, &both);
        eval(game, r#"
            local b=state.ruinsTest.office
            assert(b.damage==0 and state.district.charging[b.id]>.8)
            for _,p in state.fleet.players do assert(p.wave==b.id) end
        "#);
        run(game, 3, &still);
        eval(game, "assert(not next(state.district.charging))");
        run(game, 73, &both);
        eval(game, "assert(state.ruinsTest.office.damage==1)");
        run(game, 72, &[both[0], still[1]]);
        eval(game, "assert(state.ruinsTest.office.damage==2)");
    });
}

#[test]
fn shared_waves_have_a_bounded_visual_budget_and_no_leftover_animation() {
    with_city(2, |game| {
        let still = [Controls::default(); 2];
        let low = eval(game, "return tostring(state.district.low)");
        eval(game, r#"
            local t=state.ruinsTest
            testPlace(1,t.lots[1],0,6)
            testPlace(2,t.lots[2],0,6)
            local d=state.district
            assert(#d.fx.chips==(if d.low then 3 else 14))
            function applyWave()
                for i=10,1,-1 do assert(testDistrict.impact(state,t.lots[i])) end
                assert(#d.fx.events==4)
            end
        "#);
        run(game, 4, &still);
        let start = std::time::Instant::now();
        let mut counts = vec![];
        for _ in 1..=4 {
            eval(game,"applyWave()");
            run(game, 6, &still);
            counts.push(eval(game, r#"
                local d=state.district
                local chips,slabs=0,0
                for _,c in d.fx.chips do if c.age then chips+=1 end end
                for i=1,10 do slabs+=#state.ruinsTest.lots[i].debris end
                assert(chips<=#d.fx.chips)
                return string.format("%d/%d/%d",world.count(),slabs,chips)
            "#));
        }
        eprintln!("10 lots, 2 observers, low={low}, entities/slabs/animated {counts:?}, CPU game and console wall time {:?}",start.elapsed());
        run(game,100,&still);
        eval(game, r#"
            local d=state.district
            assert(#d.fx.events==0)
            for _,c in d.fx.chips do assert(not c.age and not world.get(c.id).visible) end
            for i=1,10 do assert(state.ruinsTest.lots[i].damage==4) end
        "#);
    });
}

#[test]
fn all_lots_change_roofs_and_contacts_with_four_active_rooms_in_budget() {
    with_city(4, |game| {
        let still = [Controls::default(); 4];
        eval(game, r#"
            local t = state.ruinsTest
            assert(not testDistrict.impact(state,t.tower))
            assert(not testCity.setDamage(state.city,t.tower,4))
            assert(not testCity.setDamage(state.city,t.office,5))
            for i,b in {t.hotel,t.office,t.other,t.warehouse} do testPlace(i,b,0,3) end
            function checkBudget()
                t.peak = math.max(t.peak,world.count())
                -- Street props (breakables) carry their own fixed count; the
                -- ruins budget covers rooms, debris and chips on top of it, plus
                -- 240 for the facade meshes and rooftop solids (one mesh and up
                -- to six solids a building).
                local props = #state.city.breakables.items
                assert(t.peak<=world.capacity() and t.peak<=2544+props, "entity budget: "..t.peak.." with "..props.." street props")
                assert(#state.district.fx.events<=4)
            end
            function checkLot(b,stage)
                local v,city = vector.create,state.city
                local label = b.kind.." "..b.id.." stage "..stage
                local oldTop,old = b.top,b.structure.parts
                local removed = table.clone(old)
                local shop = b.exteriorShop
                local fixtures = shop and table.clone(b.structure.trim)
                assert(b.damage==stage-1 and testDistrict.impact(state,b), label)
                assert(b.damage==stage and b.top<oldTop, label)
                if shop then
                    assert(world.exists(shop.pavement))
                    local lit = stage < 4
                    assert(shop.enabled==lit)
                    assert(world.get(shop.pavement).surface==(if lit then shop.pavementSurface else 0))
                    for _,id in fixtures do assert(world.exists(id)==lit, "detached shop fixture") end
                    if not lit then
                        assert(not b.exteriorShop and not testCity.set_shop_lights(city,b.id,true))
                        t.darkPavement=shop.pavement
                    end
                end
                assert(not testCity.setDamage(city,b,stage) and not testCity.setDamage(city,b,stage-1))
                for _,part in removed do assert(not world.exists(part.id), "stale part: "..label) end
                local high,solids,edges = b.y,0,0
                for _,part in b.structure.parts do
                    local e = world.get(part.id)
                    assert(e.visible, label)
                    if e.solid then
                        solids += 1
                        local x,z = e.pos.x,e.pos.z
                        local top = testCity.roof(city,x,z,0)
                        local ray = assert(world.raycast(v(x,90,z),v(0,-1,0),95,{tag="city"}), label)
                        assert(ray.id==part.id and math.abs(ray.point.y-top)<.004, "roof contact: "..label)
                        assert(math.abs(top-(e.pos.y+e.size.y/2))<.004, label)
                        high = math.max(high,top)
                        if stage==4 then assert(e.shape=="assets/ruins/wall-piece.glb",label) end
                    else
                        edges += 1
                        assert(e.shape=="assets/ruins/roof-edge.glb",label)
                    end
                end
                assert(math.abs(high-b.top)<.004, label)
                if stage==4 then
                    assert(solids==3 and edges==0 and not testDistrict.impact(state,b),label)
                    assert(math.abs(testCity.roof(city,b.x,b.z,0)-b.y)<.004, "old footprint: "..label)
                    assert(#b.structure.trim==0)
                else
                    assert(solids==(if stage==3 then 1 else 2) and edges==2,label)
                    assert(#b.structure.trim>0 and world.exists(b.structure.trim[1]))
                end
                checkBudget()
            end
        "#);
        run(game, 6, &still);
        eval(game, "assert(state.interiors.count==4)");
        for stage in 1..=4 {
            // Separate console budgets, but no intervening ticks to hide a
            // peak, drain the event queue or repair stale collision data.
            for i in 1..=51 {
                eval(game, &format!("checkLot(state.ruinsTest.lots[{i}],{stage})"));
            }
            run(game, 1, &still);
            eval(game, "checkBudget()");
            let rooms = if stage == 4 { 0 } else { 4 };
            assert_eq!(eval(game, "return state.interiors.count"), rooms.to_string());
        }
        run(game, 8, &still);
        let peak = eval(game, r#"
            local t = state.ruinsTest
            for _,b in t.lots do
                local shell = world.get(b.shell)
                assert(b.damage==4 and not shell.visible and not shell.solid)
                local hit = assert(world.raycast(vector.create(b.x,90,b.z),vector.create(0,-1,0),95,{tag="city"}))
                assert(math.abs(hit.point.y-b.y)<.004, "closed lot "..b.id)
            end
            local shell = world.get(t.tower.shell)
            assert(t.tower.damage==0 and shell.visible and shell.solid)
            local west=t.tower.exteriorShop
            assert(west.enabled and world.get(west.pavement).surface==west.pavementSurface)
            assert(t.darkPavement and world.get(t.darkPavement).surface==0)
            assert(next(state.interiors.active)==nil and next(state.interiors.facades)==nil)
            checkBudget()
            return t.peak
        "#);
        eprintln!("51 lots, four concurrent rooms, peak {peak} entities");
        game.restart();
        run(game, 8, &still);
        eval(game, r#"
            for _,b in state.city.buildings do assert(b.damage==0) end
            assert(#state.district.fx.events==0 and not state.ruinsTest)
        "#);
    });
}

#[test]
fn clearing_one_old_town_row_releases_only_its_rooms_and_roof_contacts() {
    with_city(4, |game| {
        let still = [Controls::default(); 4];
        eval(game, r#"
            local t=state.city.oldTown
            assert(testCity.district(t.x,t.z)=="Old Town")
            for i,index in {2,3,5,6} do
                local b=t.houses[index]
                local p=state.fleet.players[i]
                world.place(p.body,b.door+vector.create(-b.side*1.6,.85,0))
                local expected=b.top+(b.rise or 0)
                assert(math.abs(testCity.roof(state.city,b.x,b.z,0)-expected)<.01)
                local ray=assert(world.raycast(vector.create(b.x,90,b.z),vector.create(0,-1,0),95,{tag="city"}))
                assert(math.abs(ray.point.y-expected)<.01)
            end
        "#);
        run(game, 5, &still);
        eval(game, r#"
            local t,s=state.city.oldTown,state.interiors
            assert(s.count==4)
            local row=state.city.buildings[t.houses[1].id]
            local line=t.lines[1]
            for stage=1,4 do
                assert(testDistrict.impact(state,row))
                assert(not world.get(line).visible)
                for _,id in row.masonry do assert(not world.get(id).visible) end
                assert(s.count==(if stage==4 then 2 else 4))
            end
        "#);
        run(game, 3, &still);
        eval(game, r#"
            local t,s=state.city.oldTown,state.interiors
            assert(s.count==2)
            for id,b in t.rooms do
                if b.quarter then
                    assert(b.damage==0 and not s.active[id] and world.get(b.shell).solid)
                elseif b.side<0 then
                    assert(not s.active[id] and not world.get(b.shell).solid and not world.get(b.shutter).visible)
                    assert(math.abs(testCity.roof(state.city,b.x,b.z,0)-b.y)<.01)
                else
                    assert(s.active[id] and b.damage==0)
                end
            end
        "#);
    });
}

#[test]
fn occupied_office_releases_shared_room_and_private_facade_without_reappearing() {
    with_city(4, |game| {
        let still = [Controls::default(); 4];
        eval(game, r#"
            local t = state.ruinsTest
            for _=1,3 do assert(testDistrict.impact(state,t.office)) end
            testPlace(1,t.office,-.45,3)
            testPlace(2,t.office,.45,3)
            testPlace(3,t.office,1.35,3)
            testPlace(4,t.hotel,0,3)
        "#);
        run(game, 6, &still);
        let mut walk = still;
        walk[0].mv = [0.,1.];
        walk[1].mv = [0.,1.];
        run(game, 110, &walk);
        eval(game, r#"
            local t,s = state.ruinsTest,state.interiors
            local id = t.office.id
            assert(t.office.damage==3 and s.count==2 and state.population.rooms[id])
            for i=1,2 do assert(state.fleet.players[i].building==id) end
            t.room = table.clone(s.active[id])
            t.copy = assert(s.facades[id].copies[players.get(3).view]).id
            t.otherRoom = assert(s.active[t.hotel.id])
            assert(world.exists(t.copy) and testDistrict.impact(state,t.office))
        "#);
        run(game, 1, &still);
        eval(game, r#"
            local t,s = state.ruinsTest,state.interiors
            local id = t.office.id
            assert(s.count==1 and s.active[t.hotel.id]==t.otherRoom)
            assert(not s.active[id] and not s.facades[id] and not s.activities[id])
            assert(not state.population.rooms[id] and not world.exists(t.copy))
            for _,piece in t.room do assert(not world.exists(piece)) end
            for i=1,3 do
                local p = state.fleet.players[i]
                assert(p.building~=id and p.nearRoom~=id and p.doorway~=id)
                testPlace(i,t.office,i-2,9)
            end
        "#);
        run(game, 8, &still);
        eval(game, r#"
            local b = state.ruinsTest.office
            testPlace(1,b,0,2)
            testPlace(2,b,0,-1)
            testPlace(3,b,1.4,3)
        "#);
        run(game, 10, &still);
        eval(game, r#"
            local b = state.ruinsTest.office
            local e = world.get(b.shell)
            assert(not e.visible and not e.solid and state.interiors.count==1)
            assert(not state.interiors.facades[b.id] and not state.population.rooms[b.id])
            assert(not world.raycast(b.door+vector.create(0,1,1),vector.create(0,0,-1),4,{tag="city"}))
            assert(math.abs(state.fleet.players[2].pos.y-b.y)<.004)
        "#);
        assert_eq!(game.state_json()["room_lighting"]["active"], 1);
    });
}

#[test]
fn vehicle_region_keeps_lobby_until_the_last_stage_then_opens_the_lot() {
    with_city(2, |game| {
        eval(game, "testPlace(1,state.ruinsTest.warehouse,0,3)");
        run(game, 5, &[Controls::default(); 2]);
        eval(game, r#"
            local b,city = state.ruinsTest.warehouse,state.city
            assert(state.interiors.active[b.id] and not world.get(b.shell).solid)
            assert(testCity.setDamage(city,b,3))
            -- Keep the live vehicle regions: the initial city collider must
            -- disappear even though the lobby was open for pedestrians.
            local start = b.door+vector.create(0,0,5)
            local car = vehicles.spawn(start,0)
            local function approach()
                assert(vehicles.relocate(car,start,0))
                vehicles.drive(car,{throttle=.45})
                local nearest = 5
                for _=1,240 do
                    vehicles.step(1/60)
                    nearest = math.min(nearest, vehicles.get(car).pos.z-b.door.z)
                    if nearest< -3 then break end
                end
                return nearest
            end
            local stop = approach()
            assert(stop>0 and stop<3, "missing vehicle facade: "..stop)
            assert(testCity.setDamage(city,b,4))
            assert(approach()< -3,"vehicle still hits the empty lot")
        "#);
    });
}

#[test]
fn a_close_split_view_restores_full_detail_without_changing_contacts() {
    for (name, size, solid) in [
        ("roof-edge", Vec3::new(8.,1.,18.), false),
        ("wall-piece", Vec3::new(5.,2.,0.68), true),
        ("debris-field", Vec3::new(1.0,1.,0.9), false),
    ] {
        let mut world = World::new(&source(), 1);
        let id = world.spawn(Spawn {
            shape: Shape::Model(format!("assets/ruins/{name}.glb")),
            size, solid, ..Default::default()
        }).unwrap();
        let mesh = |world: &World| {
            let slot = &world.scene.instances[0];
            (slot.first_cluster, slot.cluster_count)
        };
        let near = LevelView {pos: Vec3::Z*2., pixels: 500.};
        let far = LevelView {pos: Vec3::Z*2500., pixels: 500.};
        let full = mesh(&world);
        let bounds = world.get(id).unwrap().bounds();
        world.choose_levels(&[far]);
        let coarse = mesh(&world);
        assert_ne!(coarse.0, full.0, "{name} did not switch meshes");
        assert!(coarse.1 < full.1, "{name} far mesh must be cheaper");
        world.choose_levels(&[far,near]);
        assert_eq!(mesh(&world), full);
        let e = world.get(id).unwrap();
        assert_eq!(e.solid, solid);
        assert_eq!(e.bounds().half, bounds.half);
        assert_eq!(e.bounds().center, bounds.center);
        if solid {
            assert!((bounds.half*2.-size).length()<0.001);
        }
    }
}
