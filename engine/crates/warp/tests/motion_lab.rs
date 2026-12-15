use app::{Buttons, Controls, Game};
use std::path::Path;
use warp::LuaGame;

fn lab() -> LuaGame {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/motion-lab");
    LuaGame::load(&dir, &Default::default(), None).unwrap()
}

#[test]
fn tour_and_reset_without_a_renderer() {
    let mut game = lab();
    for i in 1..=4 {
        for tick in 0..180 {
            let pressed = if tick == 0 && i > 1 {
                Buttons::RIGHT
            } else if tick == 165 {
                Buttons::WEST
            } else {
                0
            };
            game.tick(&[Controls {
                pressed: Buttons(pressed),
                ..Default::default()
            }]);
        }
        assert!(game.errors().is_empty(), "{:?}", game.logs());
        assert_eq!(game.luau("return state.view").unwrap(), i.to_string());
    }
    game.command_line("restart").unwrap();
    game.tick(&[Controls::default()]);
    assert!(game.errors().is_empty(), "{:?}", game.logs());
}

#[test]
fn custom_rig_and_recovery_from_invalid_height() {
    let mut game = lab();
    game.luau(r#"
        local v = vector.create
        local rig = {height = 1, stride = 0.4, lift = 0.1, swing_time = 0.17, legs = {}}
        for i = 1, 6 do
            local x,z = (i%2 - 0.5)*0.46, math.floor((i-1)/2) - 1
            rig.legs[i] = {hip=v(x,0,z), stance=v(x*2,0,z), pole=v(x,0,1), upper=0.6, lower=0.7, group=0}
        end
        assert(not pcall(motion.walker,rig))
        for i,leg in rig.legs do leg.group = (i+math.floor((i-1)/2))%2 end
        local walk = motion.walker(rig,true)
        local pos = v(0,0,0)
        assert(not pcall(walk, pos, 0, function() return math.huge end))
        local pose = walk(pos, 0, function(x,z) return 0.1*z end)
        assert(#pose.legs==6 and pose.up.z<0)
        for _,leg in pose.legs do
            assert(leg.planted and math.abs(leg.foot.y-0.1*leg.foot.z)<0.0001)
        end
    "#).unwrap();
}
