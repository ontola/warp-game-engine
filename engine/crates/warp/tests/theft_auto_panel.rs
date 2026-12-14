//! A controller at the lift panel must never capture another local seat.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn eval(game: &mut LuaGame, code: &str) -> String {
    game.luau(code).unwrap_or_else(|err| panic!("{code}\n{err}"))
}

fn run(game: &mut LuaGame, ticks: usize, inputs: &[Controls]) {
    for _ in 0..ticks {
        game.tick(inputs);
    }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn start() -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto");
    let mut game = LuaGame::load(
        &dir,
        &Overrides { players: Some(2), seed: Some(1948), ..Default::default() },
        None,
    ).unwrap();
    game.echo = false;
    let keys = game.key_layout().expect("interaction aliases on a whole keyboard");
    for key in [app::KeyCode::KeyI, app::KeyCode::KeyF] {
        assert!(keys.contains(&(key, Buttons::NORTH)));
    }
    let idle = Controls::default();
    let forward = Controls { mv: [0., 1.], ..idle };
    run(&mut game, 12, &[idle; 2]);
    eval(&mut game, r#"
        local tower=state.city.towers[1]
        state.cab=tower.car
        state.lobby=state.city.buildings[tower.rooms[0]]
        state.rider,state.walker=unpack(state.fleet.players)
        world.place(state.walker.body,state.lobby.door+vector.create(0,.85,1))
    "#);
    run(&mut game, 3, &[idle; 2]);
    eval(&mut game, r#"
        local c=state.cab
        assert(state.interiors.active[state.lobby.id])
        world.place(state.rider.body,vector.create(c.x,c.y+.85,c.z+5))
    "#);
    run(&mut game, 76, &[forward, forward]);
    run(&mut game, 8, &[idle; 2]);
    eval(&mut game, r#"
        assert(state.rider.inLift==1 and state.cab.open==1 and state.cab.level==0)
        assert(state.walker.building==state.lobby.id and not state.walker.inLift)
        state.walkerStart=state.walker.pos
    "#);
    game
}

fn press(key: u32) -> Controls {
    Controls { pressed: Buttons(key), ..Default::default() }
}

fn center(n: u32) -> [f32; 2] {
    [((n % 4) as f32 + 0.5) * 1.35 / 4., ((n / 4) as f32 + 0.5) * 1.42 / 6.]
}

fn focus(game: &mut LuaGame, level: u32) {
    let idle = Controls::default();
    eval(game, "state.feet=state.rider.pos");
    run(game, 1, &[press(Buttons::NORTH), idle]);
    run(game, 30, &[idle; 2]);
    let [x, y] = center(level);
    eval(game, &format!(r#"
        local p=state.rider
        assert(p.panel==true and p.finger.hover=={level} and not state.cab.dest)
        assert(math.abs(p.finger.x-{x})<.001 and math.abs(p.finger.y-{y})<.001)
        assert(not state.walker.panel and not state.walker.finger)
    "#));
}

fn travel(game: &mut LuaGame, from: u32, to: u32, confirm: u32) {
    focus(game, from);
    // Aim directly at the target, including diagonal trips. One full
    // stick tick moves 15.8 mm, so rounding costs at most 8 mm.
    let [x, y] = center(to);
    let [u, v] = center(from);
    let distance = (x - u).hypot(y - v);
    let ticks = (distance * 60. / 0.95).round() as usize;
    let idle = Controls::default();
    let stick = Controls { mv: [(x - u) / distance, (y - v) / distance], ..idle };
    let other = if from == 0 { Controls { mv: [0., 1.], ..idle } } else { idle };
    run(game, ticks, &[stick, other]);
    eval(game, &format!(r#"
        local p,q=state.rider,state.walker
        assert(p.panel and p.finger.hover=={to} and not state.cab.dest)
        assert(math.abs(p.finger.x-{x})<.009 and math.abs(p.finger.y-{y})<.009)
        assert(vector.magnitude(p.pos-state.feet)<.003,"stick moved the rider")
        assert(q.pos.z<state.walkerStart.z-2 and q.building==state.lobby.id and not q.panel)
    "#));
    run(game, 1, &[press(confirm), idle]);
    run(game, 30, &[idle; 2]);
    eval(game, "assert(not state.rider.panel and state.rider.finger==nil)");
    run(game, 45, &[idle; 2]);
    eval(game, &format!(r#"
        local c,p=state.cab,state.rider
        assert(c.dest=={to} and not c.level and c.open==0)
        assert(p.inLift==1 and p.walk.grounded and math.abs(p.pos.y-c.y)<.003)
    "#));
    for _ in 0..55 {
        run(game, 10, &[idle; 2]);
        if eval(game, "return state.cab.level~=nil and state.cab.open==1") == "true" {
            break;
        }
    }
    eval(game, &format!(r#"
        local t,p,q=state.city.towers[1],state.rider,state.walker
        assert(t.car.level=={to} and t.car.open==1 and not t.car.dest)
        assert(p.inLift==1 and p.walk.grounded and p.building==t.rooms[{to}])
        local y=if {to}==21 then t.roof.door.y elseif {to}==0 then state.lobby.y
            else state.city.floors[t.rooms[{to}]].y+.024
        assert(math.abs(p.pos.y-y)<.003)
        assert(not q.inLift and q.building==state.lobby.id and math.abs(q.pos.y-state.lobby.y)<.003)
    "#));
}

#[test]
fn free_stick_can_cancel_then_ride_from_lobby_to_thirteen_roof_and_back() {
    let mut game = start();
    let idle = Controls::default();
    let right = Controls { mv: [1., 0.], ..idle };
    focus(&mut game, 0);
    run(&mut game, 8, &[right, idle]);
    eval(&mut game, r#"
        local f=state.rider.finger
        assert(math.abs(f.x-1.35/8-.95*8/60)<.001 and math.abs(f.y-1.42/12)<.001)
        state.stopX,state.stopY=f.x,f.y
    "#);
    run(&mut game, 6, &[idle; 2]);
    run(&mut game, 6, &[Controls { mv: [0.08, -0.08], ..idle }, idle]);
    eval(&mut game, r#"
        local f=state.rider.finger
        assert(f.x==state.stopX and f.y==state.stopY,"drift on release or in the dead zone")
    "#);
    run(&mut game, 13, &[right, idle]);
    eval(&mut game, "assert(state.rider.finger.hover==1)");
    run(&mut game, 1, &[press(Buttons::EAST), idle]);
    run(&mut game, 30, &[idle; 2]);
    eval(&mut game, r#"
        local p,c=state.rider,state.cab
        assert(not p.panel and p.finger==nil and not c.dest and c.level==0 and c.open==1)
        assert(vector.magnitude(p.pos-state.feet)<.003)
    "#);
    travel(&mut game, 0, 13, Buttons::SOUTH);
    travel(&mut game, 13, 21, Buttons::NORTH);
    travel(&mut game, 21, 0, Buttons::SOUTH);
}

#[test]
fn two_fingers_have_independent_highlights_and_one_shared_destination() {
    let mut game = start();
    let idle = Controls::default();
    game.core().views = vec![[0.,0.,390.,700.], [390.,0.,390.,700.]];
    eval(&mut game, r#"
        local c=state.cab
        world.place(state.walker.body,vector.create(c.x-.66,c.y+.85,c.z+.3))
    "#);
    run(&mut game, 3, &[idle; 2]);
    run(&mut game, 1, &[press(Buttons::NORTH); 2]);
    run(&mut game, 23, &[idle; 2]);
    run(&mut game, 20, &[Controls { mv:[1.,0.], ..idle }, Controls { mv:[0.,1.], ..idle }]);
    eval(&mut game, r#"
        local c=state.cab
        assert(state.rider.finger.hover==1 and state.walker.finger.hover==4)
        assert(world.get(c.panel).hide_views==3 and c.choice==0)
        for i=0,1 do
            local tools=c.tools[i]
            local hand,buttons=world.get(tools.mesh),world.get(tools.face)
            assert(hand.visible and buttons.visible and hand.hide_views==255-2^i and buttons.hide_views==hand.hide_views)
            local cam=camera.get(i+1)
            assert(cam.near>.1 and cam.near<.2)
            local plate=world.get(c.panel).size
            for _,x in {.64-plate.x/2,.64+plate.x/2} do
                for _,y in {1.36-plate.y/2,1.36+plate.y/2} do
                    local u,v=hud.project(vector.create(c.x+x,c.y+y,c.z-1.46),i+1)
                    assert(u and u>390*i and u<390*(i+1) and v>60 and v<640)
                end
            end
        end
        draw()
    "#);
    run(&mut game, 1, &[press(Buttons::SOUTH),press(Buttons::NORTH)]);
    run(&mut game, 30, &[idle; 2]);
    eval(&mut game, r#"
        local c=state.cab
        assert(c.dest==1 and not state.walker.finger and not state.rider.finger)
        assert(world.get(c.panel).hide_views==0)
        for i=0,1 do
            assert(not world.get(c.tools[i].mesh).visible and math.abs(camera.get(i+1).near-.05)<.001)
        end
    "#);
}
