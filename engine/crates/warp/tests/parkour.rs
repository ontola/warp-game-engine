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
