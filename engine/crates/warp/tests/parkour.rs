use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn game() -> LuaGame {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut g = LuaGame::load(
        &path,
        &Overrides {
            seed: Some(1948),
            players: Some(1),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    g.echo = false;
    run(&mut g, 4, [0., 0.], false);
    g
}

fn run(g: &mut LuaGame, ticks: usize, mv: [f32; 2], jump: bool) {
    for tick in 0..ticks {
        g.tick(&[Controls {
            mv,
            pressed: Buttons(if tick == 0 && jump { Buttons::SOUTH } else { 0 }),
            ..Default::default()
        }]);
    }
    assert!(g.errors().is_empty(), "{:?} {:?}", g.errors(), g.logs());
}

fn phase(g: &mut LuaGame, expected: &str) {
    let status=g.luau(r#"local p=state.fleet.players[1]
        return (if p.climb then p.climb.kind elseif p.inAir then "air" else "walk").." "..tostring(p.pos)"#).unwrap();
    assert!(
        status.starts_with(expected),
        "expected {expected}, got {status}"
    );
}

fn kiosk(g: &mut LuaGame) {
    g.luau("local p=state.fleet.players[1]; world.place(p.body,vector.create(17,.97,-8.70));p.view=0;p.walk.yaw=0").unwrap();
    run(g, 3, [0., 0.], false);
    run(g, 32, [0., 1.], true);
    phase(g, "hang");
}

#[test]
fn grab_shimmy_release_and_pull_up() {
    let mut g = game();
    kiosk(&mut g);
    run(&mut g, 45, [0., 0.], false);
    phase(&mut g, "hang");
    g.luau(
        r#"local id=state.population.avatars[1]
        for _,name in {"hand_l","hand_r"} do
            local hand=humans.joint(id,name)
            assert(math.abs(hand.y-2.435)<.075 and math.abs(hand.z+9.44)<.09,tostring(hand))
        end"#,
    )
    .unwrap();
    run(&mut g, 40, [1., 0.], false);
    phase(&mut g, "hang");
    g.luau("assert(state.fleet.players[1].pos.x>17.55)")
        .unwrap();
    run(&mut g, 1, [0., -1.], false);
    phase(&mut g, "air");
    run(&mut g, 27, [0., 0.], false);
    phase(&mut g, "walk");
    kiosk(&mut g);
    run(&mut g, 12, [0., 0.], true);
    phase(&mut g, "pull");
    run(&mut g, 66, [0., 0.], false);
    phase(&mut g, "walk");
    g.luau("local p=state.fleet.players[1]; assert(p.walk.grounded and math.abs(p.pos.y-2.435)<.03 and p.pos.z< -9.8,tostring(p.pos))").unwrap();
}

#[test]
fn drop_follows_the_wall_normal_even_if_the_camera_turns() {
    let mut g = game();
    kiosk(&mut g);
    g.luau("state.fleet.players[1].view=math.pi/2").unwrap();
    run(&mut g, 8, [0., -1.], false);
    phase(&mut g, "hang");
    // At a quarter turn, left on the stick points away from the wall.
    run(&mut g, 1, [-1., 0.], false);
    phase(&mut g, "air");
    run(&mut g, 35, [0., 0.], false);
    phase(&mut g, "walk");
}

#[test]
fn jumping_from_under_the_canopy_still_catches_the_lip() {
    let mut g = game();
    g.luau("local p=state.fleet.players[1]; world.place(p.body,vector.create(17,.97,-9.38));p.view=0;p.walk.yaw=0").unwrap();
    run(&mut g, 4, [0., 0.], false);
    run(&mut g, 25, [0., 1.], true);
    phase(&mut g, "hang");
}

#[test]
fn occupied_roof_and_disappearing_support() {
    let mut g = game();
    kiosk(&mut g);
    g.luau(
        r#"
        local v=vector.create
        state.blocker=world.spawn("cube",{pos=v(17,3.2,-10),size=v(1,1,1),solid=true})
    "#,
    )
    .unwrap();
    run(&mut g, 6, [0., 0.], true);
    phase(&mut g, "hang");
    g.luau("world.remove(state.blocker)").unwrap();
    run(&mut g, 8, [0., 0.], true);
    phase(&mut g, "pull");
    // A solid can also appear after we have committed to pulling up.
    g.luau(
        "local v=vector.create; world.spawn('cube',{pos=v(17,3.2,-10),size=v(1,1,1),solid=true})",
    )
    .unwrap();
    run(&mut g, 60, [0., 0.], false);
    phase(&mut g, "hang");
    g.luau("world.remove(state.fleet.players[1].climb.id)")
        .unwrap();
    run(&mut g, 1, [0., 0.], false);
    phase(&mut g, "air");
}

#[test]
fn vault_clears_the_bench_and_jump_in_open_space_returns_to_ground() {
    let mut g = game();
    g.luau("local p=state.fleet.players[1]; world.place(p.body,vector.create(8.27,.97,33.23115));p.view=math.pi/2;p.walk.yaw=p.view").unwrap();
    run(&mut g, 3, [0., 0.], false);
    run(&mut g, 7, [0., 1.], true);
    phase(&mut g, "vault");
    run(&mut g, 60, [0., 0.], false);
    phase(&mut g, "walk");
    g.luau(
        "local p=state.fleet.players[1]; assert(p.pos.x<6.65 and p.walk.grounded,tostring(p.pos))",
    )
    .unwrap();
    run(&mut g, 9, [0., 0.], true);
    phase(&mut g, "air");
    run(&mut g, 45, [0., 0.], false);
    phase(&mut g, "walk");
}

// A hotel's side wall in seed 1948: the string course over the ground
// floor, the cornice, then window sills and hoods up to the roof parapet.
#[test]
fn climbs_a_hotel_wall_ledge_by_ledge_onto_the_roof() {
    let mut g = game();
    g.luau("local p=state.fleet.players[1]; world.place(p.body,vector.create(-67.3,.97,-140.3),math.pi/2);p.view=math.pi/2;p.walk.yaw=p.view").unwrap();
    run(&mut g, 4, [0., 0.], false);
    run(&mut g, 30, [0., 1.], true);
    phase(&mut g, "hang");
    g.luau("local c=state.fleet.players[1].climb; assert(c.hold and c.hold.kind=='band',c.hold and c.hold.kind)").unwrap();
    let mut heights = Vec::new();
    for _ in 0..14 {
        run(&mut g, 45, [0., 1.], true);
        let y: f64 = g.luau("return state.fleet.players[1].pos.y").unwrap().parse().unwrap();
        heights.push(y);
        if g.luau("return state.fleet.players[1].climb==nil").unwrap() == "true" {
            break;
        }
    }
    run(&mut g, 40, [0., 0.], false);
    phase(&mut g, "walk");
    g.luau("local p=state.fleet.players[1]; assert(p.walk.grounded and p.pos.y>15.9 and p.pos.x< -68.3,tostring(p.pos))").unwrap();
    assert!(heights.windows(2).all(|w| w[1] >= w[0] - 0.05), "never slides down: {heights:?}");
}

#[test]
fn a_ruined_building_loses_its_holds() {
    let mut g = game();
    g.luau("local p=state.fleet.players[1]; world.place(p.body,vector.create(-67.3,.97,-140.3),math.pi/2);p.view=math.pi/2;p.walk.yaw=p.view").unwrap();
    run(&mut g, 4, [0., 0.], false);
    run(&mut g, 30, [0., 1.], true);
    phase(&mut g, "hang");
    g.luau("local b=state.city.buildings[state.fleet.players[1].climb.hold.building]; b.damage=1").unwrap();
    run(&mut g, 2, [0., 0.], false);
    phase(&mut g, "air");
}

// Stand in front of a hold that `pick` (Luau, returning a hold and the feet
// height to stand at) chooses, face it, then jump and keep climbing up.
// Returns the feet height after the climber has stood up on top.
fn climb_from(g: &mut LuaGame, pick: &str) -> f64 {
    g.luau(&format!(
        r#"local function pick() {pick} end
        local h,feet=pick()
        assert(h,"no hold")
        local p=state.fleet.players[1]
        local pos=vector.create(h.mid.x,feet,h.mid.z)+h.out*.7
        local yaw=math.atan2(h.out.x,h.out.z)
        world.place(p.body,pos+vector.create(0,.85,0),yaw)
        p.pos,p.view,p.yaw,p.walk.yaw,p.walk.vel=pos,yaw,yaw,yaw,vector.zero"#
    ))
    .unwrap();
    run(g, 4, [0., 0.], false);
    run(g, 30, [0., 1.], true);
    phase(g, "hang");
    for _ in 0..40 {
        run(g, 45, [0., 1.], true);
        if g.luau("return state.fleet.players[1].climb==nil").unwrap() == "true" {
            break;
        }
    }
    run(g, 30, [0., 0.], false);
    phase(g, "walk");
    g.luau("return state.fleet.players[1].pos.y").unwrap().parse().unwrap()
}

// All holds of one building (or of none, for the bell tower), lowest first.
const HOLDS: &str = r#"local function holds(test)
            local list,seen={}, {}
            for _,cell in state.city.holds.cells do
                for _,h in cell do
                    if not seen[h] and test(h) then seen[h]=true table.insert(list,h) end
                end
            end
            table.sort(list,function(a,b) return a.mid.y<b.mid.y or (a.mid.y==b.mid.y and a.mid.x<b.mid.x) end)
            return list
        end"#;

#[test]
fn climbs_the_bell_tower_from_a_pier_to_the_eaves() {
    let mut g = game();
    let y = climb_from(&mut g, &format!(r#"{HOLDS}
        local list=holds(function(h) return h.building==nil and h.out.z< -.9 and h.mid.x>57 end)
        return list[1],.12"#));
    assert!(y > 16.8, "stood at {y}");
}

#[test]
fn climbs_an_old_town_house_onto_its_roof_terrace() {
    let mut g = game();
    // A flat-roofed market house, from a ground-floor window hood.
    let y = climb_from(&mut g, &format!(r#"{HOLDS}
        local lot
        for _,l in state.city.oldTown.houses do if not l.rise and not l.quarter and l.index~=1 then lot=l break end end
        local function rel(h) return h.mid-vector.create(lot.x,h.mid.y,lot.z) end
        local list=holds(function(h)
            local along=vector.create(h.out.z,0,-h.out.x)
            return h.kind=="hood" and h.mid.y<lot.y+3.1 and math.abs(vector.dot(rel(h),h.out)-lot.d/2)<.5
                and math.abs(vector.dot(rel(h),along))<lot.w/2 end)
        return list[1],lot.y"#));
    assert!(y > 7.3, "stood at {y}");
}

#[test]
fn climbs_the_wedge_tower_and_the_rounded_hotel() {
    let mut g = game();
    // From the wedge tower's lobby roof, up an oblique wall.
    let y = climb_from(&mut g, &format!(r#"{HOLDS}
        local b
        for _,x in state.city.buildings do if x.shape=="flatiron" then b=x end end
        local list=holds(function(h) return h.building==b.id and h.kind=="sill" and math.abs(h.out.x)>.3 and math.abs(h.out.x)<.95 end)
        return list[1],b.y+4.2"#));
    assert!(y > 20., "stood at {y}");
    let mut g = game();
    // The rounded hotel from its side street.
    let y = climb_from(&mut g, &format!(r#"{HOLDS}
        local b
        for _,x in state.city.buildings do if x.shape=="deco" then b=x end end
        local list=holds(function(h) return h.building==b.id and h.kind=="band" and math.abs(h.out.x)>.99 end)
        return list[1],b.y"#));
    assert!(y > 12., "stood at {y}");
}

fn two_seats() -> LuaGame {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut g = LuaGame::load(&path, &Overrides { seed: Some(1948), players: Some(2), ..Default::default() }, None).unwrap();
    g.echo = false;
    g.tick(&[Controls::default(); 2]);
    g
}

fn tick2(g: &mut LuaGame, ticks: usize, one: Controls, two: Controls) {
    for tick in 0..ticks {
        let first = |c: Controls| if tick == 0 { c } else { Controls { pressed: Buttons(0), ..c } };
        g.tick(&[first(one), first(two)]);
    }
    assert!(g.errors().is_empty(), "{:?} {:?}", g.errors(), g.logs());
}

/// Vault onto a parked Comet's roof from the side, ride it while another
/// seat drives off, then slide off the bonnet when the driver stands on
/// the brakes, and tumble onto the road.
#[test]
fn ride_a_car_roof_until_hard_braking_throws_the_rider_off() {
    let mut g = two_seats();
    let idle = Controls::default();
    g.luau(r#"
        local f=state.fleet
        local car=f.vehicles[2]
        assert(car.modelId=="sport" and not car.owner)
        -- Clear the kerb lane ahead: the sedan parked in front goes away.
        local away=f.vehicles[1]
        vehicles.relocate(away.native,vector.create(2000,0,0),0)
        away.pos,away.prevPos=vector.create(2000,0,0),vector.create(2000,0,0)
        world.set(away.body,{pos=vector.create(2000,.33,0)})
        vehicles.set_static_region("ride-test",{},{{pos=vector.create(2000,-.5,0),size=vector.create(20,1,20)}})
        local p=f.players[1]
        local v=vector.create
        -- The chassis' +X in the world (detachment.worldPoint's rotation).
        local x=v(math.cos(car.yaw),0,-math.sin(car.yaw))
        local z=v(math.sin(car.yaw),0,math.cos(car.yaw))
        local side=car.pos-x*1.55+z*.25
        world.place(p.body,side+v(0,.85,0))
        local d=car.pos-side
        p.view=math.atan2(-d.x,-d.z)
        p.walk.yaw=p.view
        -- The driver waits by the other door.
        world.place(f.players[2].body,car.pos+x*1.6+z*1.0+v(0,.87,0))
    "#).unwrap();
    tick2(&mut g, 3, idle, idle);
    let toward = Controls { mv: [0., 1.], ..idle };
    tick2(&mut g, 1, Controls { pressed: Buttons(Buttons::SOUTH), ..toward }, idle);
    tick2(&mut g, 16, toward, idle);
    let vaulting = g.luau("local p=state.fleet.players[1]; return tostring(p.climb and p.climb.car~=nil)").unwrap();
    assert_eq!(vaulting, "true", "the jump toward the car starts a vault onto it");
    tick2(&mut g, 60, idle, idle);
    let on = g.luau(r#"
        local f=state.fleet
        local p,car=f.players[1],f.vehicles[2]
        assert(p.deck and p.deck.car==car, "standing on the car")
        -- The Comet's roof skin is 1.31 m above car.pos (coachwork top .977).
        local h=p.pos.y-car.pos.y
        assert(h>1.15 and h<1.36, "on the roof skin: "..h)
        state.rideStart=car.pos
        return string.format("%.2f m up at z %.2f",p.pos.y-car.pos.y,p.deck.z)
    "#).unwrap();
    println!("rider on the roof: {on}");
    // The second seat gets in and floors it.
    tick2(&mut g, 70, idle, Controls { pressed: Buttons(Buttons::NORTH), ..idle });
    g.luau("assert(state.fleet.players[2].mode=='drive', state.fleet.players[2].mode)").unwrap();
    tick2(&mut g, 270, idle, Controls { mv: [0., 0.6], ..idle });
    let riding = g.luau(r#"
        local f=state.fleet
        local p,car=f.players[1],f.vehicles[2]
        assert(p.deck, "a gentle launch carries the rider")
        local d=car.pos-state.rideStart
        local moved=math.sqrt(d.x*d.x+d.z*d.z)
        assert(moved>8, "the car moved "..moved.." at "..car.speed.." pos "..tostring(car.pos))
        assert(math.abs(car.speed)>9, "speed "..car.speed)
        return string.format("%.1f m at %.1f m/s, rider at z %.2f",moved,math.abs(car.speed),p.deck.z)
    "#).unwrap();
    println!("riding: {riding}");
    let mut thrown = false;
    for _ in 0..150 {
        tick2(&mut g, 1, idle, Controls { mv: [0., -1.], ..idle });
        if g.luau("return tostring(state.fleet.players[1].deck==nil)").unwrap() == "true" { thrown = true; break; }
    }
    assert!(thrown, "hard braking slides the rider off");
    tick2(&mut g, 30, idle, idle);
    let down = g.luau(r#"
        local p=state.fleet.players[1]
        return tostring(p.impact and p.impact.stage)
    "#).unwrap();
    assert_eq!(down, "down", "thrown off at speed, the rider tumbles");
}

/// Street furniture other than benches is vaultable too: a wheelie bin
/// and a newspaper box.
#[test]
fn vaults_a_wheelie_bin_and_a_newspaper_box() {
    for tag in ["street-wheelie", "street-newsbox"] {
        let mut g = game();
        let placed = g.luau(&format!(r#"
            local p=state.fleet.players[1]
            local v=vector.create
            local best
            for _,id in world.find("{tag}") do
                local c,h,yaw=world.solid_box(id)
                if not c then continue end
                -- An open approach: nothing else solid stands in front of it.
                for i=0,3 do
                    local a=yaw+i*math.pi/2
                    local f=v(-math.sin(a),0,-math.cos(a))
                    local start=v(c.x,c.y-h.y,c.z)+f*((if i%2==0 then h.z else h.x)+1.05)
                    local ground=world.raycast(start+v(0,1.5,0),v(0,-1,0),3)
                    if ground then start=ground.point end
                    local clear=true
                    -- Around the start and along the run-up.
                    for _,q in {{ {{start+v(0,.9,0),.9}},{{start-f*.55+v(0,.9,0),.6}} }} do
                        for _,o in world.overlap(q[1],q[2]) do
                            local oc,oh=world.solid_box(o)
                            if o~=id and oc and oc.y+oh.y>start.y+.1 then clear=false end
                        end
                    end
                    if clear then best={{id=id,start=start,f=f}}; break end
                end
                if best then break end
            end
            assert(best, "no open {tag}")
            world.place(p.body,best.start+v(0,.85,0))
            p.view=math.atan2(best.f.x,best.f.z)
            p.walk.yaw=p.view
            return tostring(best.start)
        "#)).unwrap();
        run(&mut g, 3, [0., 0.], false);
        run(&mut g, 1, [0., 1.], true);
        let mut kind = String::new();
        for _ in 0..20 {
            run(&mut g, 1, [0., 1.], false);
            kind = g.luau("local p=state.fleet.players[1]; return tostring(p.climb and p.climb.kind)").unwrap();
            if kind == "vault" { break; }
        }
        assert_eq!(kind, "vault", "{tag} from {placed}");
    }
}
