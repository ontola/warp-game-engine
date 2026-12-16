//! The measured route uses the regular walker all the way from the quay.
use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::{LuaGame, Overrides};

fn walk(game: &mut LuaGame, direction: [f32; 2], ticks: usize) {
    let controls = Controls {
        mv: direction,
        ..Default::default()
    };
    for _ in 0..ticks {
        game.tick(&[controls]);
    }
    for _ in 0..12 {
        game.tick(&[Controls::default()]);
    }
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}

fn town(players: usize) -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/hill-town");
    let opts = Overrides {
        players: Some(players),
        ..Default::default()
    };
    let mut game = LuaGame::load(&dir, &opts, None).unwrap();
    game.echo = false;
    walk(&mut game, [0., 0.], 2);
    game
}

#[test]
fn climb_from_the_harbour_and_look_down_into_the_living_room() {
    let mut game = town(1);
    let ahead = [0., 1.];
    game.luau("assert(state.town.open==0 and #world.find('interior')==0)")
        .unwrap();
    walk(&mut game, ahead, 446);
    game.luau(
        r#"
        local p=state.visitors[1]
        assert(p.walk.grounded and math.abs(p.feet.y-2.1)<.02, tostring(p.feet))
        assert(math.abs(p.feet.z+3.4)<.07, tostring(p.feet))
    "#,
    )
    .unwrap();
    walk(&mut game, [1., 0.], 102);
    walk(&mut game, ahead, 228);
    game.luau(
        r#"
        local p=state.visitors[1]
        assert(p.inside==state.town.gallery and not p.gallery, tostring(p.feet))
        assert(math.abs(p.feet.y-4.2)<.03, tostring(p.feet))
    "#,
    )
    .unwrap();
    walk(&mut game, ahead, 138);
    game.luau(
        r#"
        local p=state.visitors[1]
        assert(p.walk.grounded and p.gallery and math.abs(p.feet.y-6.6)<.02,tostring(p.feet))
        local h=state.town.homes[p.inside]
        local v=vector.create
        local function floor(x,d)
            local hit=assert(world.raycast(h.door+v(x,4,-d),v(0,-1,0),5))
            return hit.point.y-h.base
        end
        assert(math.abs(floor(0,7.8)-2.4)<.02)
        assert(math.abs(floor(1.7,3.8)-2.4)<.02)
        assert(floor(-1.68,2.1)<.1,"the room below must stay open to the gallery")
        state.full=world.count()
    "#,
    )
    .unwrap();
    let toggle = Controls {
        pressed: Buttons(Buttons::NORTH),
        ..Default::default()
    };
    game.tick(&[toggle]);
    game.luau(
        r#"
        assert(state.town.open==0 and #world.find("interior")==0)
        assert(world.count()<state.full-60)
    "#,
    )
    .unwrap();
    game.tick(&[toggle]);
    game.luau("assert(state.visitors[1].gallery and world.count()==state.full)")
        .unwrap();
    walk(&mut game, [0., -1.], 188);
    game.luau(
        r#"
        local p=state.visitors[1]
        assert(not p.inside and math.abs(p.feet.y-4.2)<.02,tostring(p.feet))
    "#,
    )
    .unwrap();
}

#[test]
fn every_front_door_opens_to_a_furnished_room() {
    let mut game = town(1);
    game.luau("assert(#state.town.homes==11 and state.town.partyWalls==6)")
        .unwrap();
    for id in 1..=11 {
        game.luau(&format!(
            r#"
            local h,p=state.town.homes[{id}],state.visitors[1]
            local at=h.door+h.n*1.35
            world.place(p.walk.body,at+vector.create(0,.84,0))
            p.walk.vel=vector.create(0,0,0)
            p.yaw=math.atan2(h.n.x,h.n.z)
        "#
        ))
        .unwrap();
        walk(&mut game, [0., 1.], 47);
        game.luau(&format!(
            r#"
            local h,p=state.town.homes[{id}],state.visitors[1]
            assert(p.inside==h.id and h.items and #h.items>18,"house {id} "..tostring(p.feet))
            assert(vector.dot(h.door-p.feet,h.n)>.83,"blocked threshold {id}")
        "#
        ))
        .unwrap();
    }
}

#[test]
fn two_views_share_the_room_until_the_last_visitor_leaves() {
    let mut game = town(2);
    game.luau(
        r#"
        assert(state.town.open==0)
        local h=state.town.homes[state.town.gallery]
        for id=1,2 do
            local p=state.visitors[id]
            world.place(p.walk.body,h.door+vector.create(id-1.5,.84,3))
        end
    "#,
    )
    .unwrap();
    let idle = Controls::default();
    let overview = Controls {
        pressed: Buttons(Buttons::NORTH),
        ..idle
    };
    game.tick(&[idle, idle]);
    game.luau(
        r#"
        local h=state.town.homes[state.town.gallery]
        assert(state.town.open==1 and h.items and #world.find("interior")==#h.items)
        state.first=h.items[1]
    "#,
    )
    .unwrap();
    game.tick(&[overview, idle]);
    game.luau(
        r#"
        local h=state.town.homes[state.town.gallery]
        assert(state.town.open==1 and h.items[1]==state.first)
    "#,
    )
    .unwrap();
    game.tick(&[idle, overview]);
    game.luau("assert(state.town.open==0 and #world.find('interior')==0)")
        .unwrap();
    assert!(game.errors().is_empty(), "{:?}", game.errors());
}
