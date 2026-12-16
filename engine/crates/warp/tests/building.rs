//! Run the built-in building kit against the actual Luau world without a GPU.
use std::path::Path;
use warp::{LuaGame, Overrides};

fn check(name: &str, body: &str) {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("building-{name}-{}.luau", std::process::id()));
    let source = format!(
        r#"
        local B = require("kit/building")
        local F = require("kit/footprint")
        local controller = require("kit/controller")
        local v = vector.create
        local function near(x, y) assert(math.abs(x-y) < 0.0001, tostring(x).." ~= "..tostring(y)) end
        return {{init = function()
            {body}
            state.checked = true
        end}}
        "#
    );
    std::fs::write(&path, source).unwrap();
    let mut game = LuaGame::load(&path, &Overrides::default(), None).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(game.errors().is_empty(), "{:?}", game.errors());
    game.luau("assert(state.checked)").unwrap();
}

#[test]
fn angled_walls_and_openings_respect_world_elevations_and_edge_offsets() {
    check(
        "openings",
        r##"
        local a, b = v(2, 9, 0), v(8, -8, 8)
        local opts = {color = "#884433", surface = 2}
        local wall = B.wall(a, b, 2, 3, 0.2, opts)
        local e = world.get(wall)
        assert(e.shape == "cube" and e.tag == "city" and e.solid and e.surface == 2)
        assert(e.pos == v(5, 3.5, 4))
        near(e.size.x, 10)
        near(e.size.z, 0.2)
        assert(not opts.pos and not opts.rot and not opts.size and not opts.tag and opts.solid == nil)

        local across = v(-0.8, 0, 0.6)
        local function cast(offset, y)
            local p = v(2, y, 0) + v(0.6, 0, 0.8)*offset
            return world.raycast(p-across, across, 2)
        end
        assert(cast(9.8, 3).id == wall and not cast(10.2, 3))
        world.remove(wall)
        local edge = {a = a, b = b}
        local door = B.opening(edge, 2, 3, 0.2, 2, 1.6, 0, 2.2, opts)
        assert(#door == 3 and not cast(2, 2.1) and not cast(2.75, 4.1))
        assert(cast(1.1, 3) and cast(2.9, 3) and cast(2, 4.3))
        for _, id in door do world.remove(id) end
        local window = B.opening(edge, 2, 3, 0.2, nil, 2, 0.8, 2.1)
        assert(#window == 4 and cast(5, 2.7) and not cast(5, 3.5) and cast(5, 4.2))
        assert(#B.opening(edge, 2, 3, 0.2, nil, 10, 0, 3) == 0)
        assert(not pcall(B.opening, edge, 2, 3, 0.2, 0, 2, 0, 2))
        assert(world.count() == 4)
        "##,
    );
}

#[test]
fn stacked_floors_leave_the_stairwell_open_and_select_the_highest_room() {
    check(
        "floors",
        r#"
        local lower = F.finish(F.add(F.new(), F.rect(10, -5, 8, 6), "hall"))
        local upper = F.add(F.new(), F.rect(10, -5, 8, 6), "gallery")
        F.finish(F.cut(upper, F.rect(10, -5, 2, 2)))
        local house = B.new()
        local high = B.level(house, upper, 3, 3)
        local low = B.level(house, lower, 0, 4)
        local level, zone = B.at(house, v(12, 2.9, -5))
        assert(level == high and zone == "gallery")
        assert(B.at(house, v(12, 2.89, -5)) == low)
        assert(B.at(house, v(10, 3.1, -5)) == low)
        assert(not B.at(house, v(10, 4, -5)))
        assert(not B.at(house, v(12, 6, -5)))
        assert(not B.at(house, v(0, 3, 0)))
        local ground = B.slab(lower, 0, 0.25)
        local floor = B.slab(upper, 3, 0.2, {tag = "upper"})
        assert(#ground == 1 and #floor == 4)
        for _, id in floor do
            local e = world.get(id)
            assert(e.solid and e.visible and e.shape == "cube" and e.tag == "upper")
            near(e.pos.y, 2.9)
        end
        local down = v(0,-1,0)
        assert(world.raycast(v(10, 5, -5), down, 8).id == ground[1])
        near(world.raycast(v(11.02, 5, -5), down, 8).point.y, 3)
        local diamond = F.finish(F.add(F.new(), {v(0,0,-2), v(2,0,0), v(0,0,2), v(-2,0,0)}))
        local rotated = B.slab(diamond, 1, 0.1)
        assert(#rotated == 1 and world.get(rotated[1]).solid)
        assert(world.raycast(v(0, 2, 1.9), down, 2) and not world.raycast(v(1.5, 2, 1.5), down, 2))
        "#,
    );
}

#[test]
fn joined_upper_floor_spans_a_walkable_lane() {
    check(
        "bridge",
        r#"
        local street = F.add(F.new(), F.rect(-3,0,4,8), "west")
        F.finish(F.add(street, F.rect(3,0,4,8), "east"))
        local upper = F.add(F.new(), F.rect(-3,0,4,8), "west")
        F.add(upper, F.rect(3,0,4,8), "east")
        F.finish(F.add(upper, F.rect(0,0,4,3), "bridge"))
        local house = B.new()
        B.level(house, street, 0, 3.2)
        local level = B.level(house, upper, 3.2, 2.8)
        B.slab(upper, 3.2, .20)
        local joins = 0
        for _,edge in upper.edges do
            if edge.other then
                joins += 1
                near(edge.length, 3)
                B.opening(edge, 3.2, 2.8, .18, nil, 1.65, 0, 2.2)
            end
        end
        assert(joins==2)
        assert(not B.at(house, v(0,0,0)))
        local found,zone = B.at(house, v(0,3.2,0))
        assert(found==level and zone=="bridge")
        assert(not world.raycast(v(0,1.7,-5),v(0,0,1),10))
        assert(not world.raycast(v(-3,4,0),v(1,0,0),6))
        near(world.raycast(v(0,0,0),v(0,1,0),5).point.y,3)
        assert(not world.raycast(v(0,0,2),v(0,1,0),5))
        "#,
    );
}

#[test]
fn sloping_edges_get_a_mesh_and_contacts_only_inside_the_plan() {
    check(
        "diagonal",
        r#"
        local plan = F.finish(F.add(F.new(), {v(4,0,0), v(8,0,0), v(8,0,3)}))
        local ids = B.slab(plan, 1, 0.2, {tag = "porch", surface = 1})
        local mesh = world.get(ids[1])
        assert(mesh.shape == "mesh" and mesh.visible and not mesh.solid and #ids > 1)
        for i = 2, #ids do
            local e = world.get(ids[i])
            assert(e.solid and not e.visible and e.tag == "porch")
            local x = v(math.cos(e.rot.y), 0, -math.sin(e.rot.y))*e.size.x/2
            local z = v(math.sin(e.rot.y), 0, math.cos(e.rot.y))*e.size.z/2
            for _, p in {e.pos+x+z, e.pos+x-z, e.pos-x+z, e.pos-x-z} do
                assert(F.zoneAt(plan, p.x, p.z), "contact protrudes beyond the diagonal")
            end
        end
        local down = v(0,-1,0)
        near(world.raycast(v(7, 3, 1), down, 4).point.y, 1)
        assert(not world.raycast(v(5, 3, 2), down, 4))
        local visual = B.slab(plan, 2, 0.1, {solid = false})
        assert(#visual == 1 and not world.get(visual[1]).solid)
        near(world.raycast(v(7, 3, 1), down, 4).point.y, 1)
        "#,
    );
}

#[test]
fn contact_spacing_merges_the_straight_part_of_a_rotated_slab() {
    check(
        "merged",
        r#"
        local function at(x, z)
            return v(55+0.8*x-0.6*z, 0, -37+0.6*x+0.8*z)
        end
        local plan = F.finish(F.add(F.new(), {at(0,0), at(10,0), at(10,3), at(9,4), at(0,4)}))
        local opts = {contact_spacing = 0.5}
        local ids = B.slab(plan, 3, 0.2, opts)
        -- One mesh, one contact for the straight 3 m, two for the bevel.
        assert(#ids == 4 and opts.contact_spacing == 0.5)
        near(world.get(ids[2]).size.z, 3)
        near(world.get(ids[3]).size.z, 0.5)
        near(world.get(ids[4]).size.z, 0.5)
        assert(not pcall(B.slab, plan, 3, 0.2, {contact_spacing = 0}))
        assert(world.count() == 4)
        "#,
    );
}

#[test]
fn a_grounded_walker_can_ascend_a_full_flight_without_jumping() {
    check(
        "steps",
        r#"
        B.wall(v(0,0,2), v(0,0,0), -0.25, 0.25, 2)
        local flight = B.steps(v(0,0,0), v(0,0,-4.5), 0, 2.1, 1.65)
        B.wall(v(0,0,-4.5), v(0,0,-8), 1.85, 0.25, 2)
        assert(#flight == 14)
        for i, id in flight do
            local e = world.get(id)
            near(e.pos.y+e.size.y/2, i*0.15)
            near(e.size.z, 1.65)
        end
        local query = {tag = "city"}
        local function walk(step)
            local id = world.spawn("cube", {pos = v(0, 0.85, 1), size = v(0.6, 1.7, 0.6), solid = false})
            local walker = controller.walker(id, {step_height = step, query = query, speed = 3})
            for i = 1, 135 do walker:update({move_y = 1}, 1/60) end
            assert(walker.grounded and not query.step_height and query.grounded == nil)
            return world.get(id).pos
        end
        local stopped, climbed = walk(nil), walk(0.18)
        assert(stopped.z > 0 and climbed.z < -5.2)
        near(stopped.y, 0.85)
        near(climbed.y, 2.95)
        "#,
    );
}
