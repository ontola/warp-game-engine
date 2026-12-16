//! Exercise the built-in Luau library without a renderer or a game.
use mlua::{Lua, Table};

fn check(test: &str) {
    let lua = Lua::new();
    let (_, source) = warp::kit::FILES
        .iter()
        .find(|(name, _)| *name == "kit/footprint")
        .expect("kit/footprint must be available to games");
    let module: Table = lua.load(*source).set_name("footprint.luau").eval().unwrap();
    lua.globals().set("F", module).unwrap();
    lua.load(
        r#"
        function v(x,z) return vector.create(x,0,z) end
        function near(a,b) assert(math.abs(a-b)<.001, `{a} differs from {b}`) end
        function verify(plan, area, perimeter, partitions, count)
            near(F.area(plan),area)
            for _,cell in plan.cells do
                local points=cell.points
                assert(#points>=3)
                for i,a in points do
                    local b=points[i%#points+1]
                    assert(a~=b and a.y==0)
                    for _,p in points do
                        assert((b.x-a.x)*(p.z-a.z)-(b.z-a.z)*(p.x-a.x)>=-.001,"nonconvex cell")
                    end
                end
            end
            assert(F.finish(plan)==plan)
            local outside,inside,integral=0,0,0
            local edges=plan.edges
            assert(#edges==count,`expected {count} walls, found {#edges}`)
            for _,e in edges do
                local a,b,n=e.a,e.b,e.normal
                near(vector.magnitude(n),1)
                near(vector.dot(n,b-a),0)
                near(vector.magnitude(b-a),e.length)
                local mid=(a+b)*.5
                local p,q=mid-n*.005,mid+n*.005
                assert(F.zoneAt(plan,p.x,p.z)==e.zone and e.zone~=e.other)
                assert(F.zoneAt(plan,q.x,q.z)==e.other,"wrong neighbour or outward normal")
                if e.other==nil then
                    outside+=e.length
                    integral+=a.x*b.z-b.x*a.z
                else
                    inside+=e.length
                end
            end
            near(outside,perimeter)
            near(inside,partitions)
            near(integral*.5,area)
            F.finish(plan)
            assert(#plan.edges==#edges)
            for i,e in edges do
                local copy=plan.edges[i]
                assert(copy.a==e.a and copy.b==e.b and copy.zone==e.zone and copy.other==e.other)
            end
        end
        "#,
    )
    .exec()
    .unwrap();
    lua.load(test).exec().unwrap();
}

#[test]
fn overlap_preserves_the_first_room_and_merges_collinear_facades() {
    check(
        r#"
        for _,zone in {"hall","annex"} do
            local plan=F.new()
            local rect=F.rect(0,0,8,6)
            assert(rect[1]==v(-4,-3) and rect[2]==v(4,-3))
            F.add(plan,rect,"hall")
            rect[1]=v(0,0)
            F.add(plan,F.rect(5,0,6,6),zone)
            F.add(plan,F.rect(4,0,3,2),"covered")
            assert(F.zoneAt(plan,4,0)=="hall" and F.zoneAt(plan,6,0)==zone)
            assert(not F.zoneAt(plan,9,0))
            if zone=="hall" then verify(plan,72,36,0,4)
            else verify(plan,72,36,6,7) end
        end
        "#,
    );
}

#[test]
fn two_rooms_meet_part_of_one_long_wall() {
    check(
        r#"
        local plan=F.new()
        F.add(plan,F.rect(0,0,4,10))
        F.add(plan,F.rect(4,-1,4,4),2)
        F.add(plan,F.rect(4,2,4,2),3)
        assert(#plan.cells==3 and F.zoneAt(plan,0,0)==1)
        verify(plan,64,36,10,12)
        local pairs={}
        for _,e in plan.edges do
            if e.other then pairs[10*math.min(e.zone,e.other)+math.max(e.zone,e.other)]=e.length end
        end
        assert(pairs[12]==4 and pairs[13]==2 and pairs[23]==4)
        "#,
    );
}

#[test]
fn courtyard_notch_refill_and_erasure_are_area_preserving() {
    check(
        r#"
        local plan=F.new()
        F.add(plan,F.rect(0,0,10,8))
        F.cut(plan,F.rect(6,0,2,4))
        assert(#plan.cells==1,"a touching cutter split an untouched floor")
        local patio=F.rect(0,0,4,2)
        F.cut(plan,patio)
        assert(not F.zoneAt(plan,0,0))
        verify(plan,72,48,0,8)
        F.cut(plan,F.rect(0,4,2,2))
        assert(#plan.edges==0 and not F.zoneAt(plan,0,3.8))
        verify(plan,70,50,0,12)
        F.add(plan,patio,2)
        verify(plan,78,38,12,12)
        F.cut(plan,F.rect(0,0,12,12))
        verify(plan,0,0,0,0)
        "#,
    );
}

#[test]
fn rotated_courtyard_splits_a_diagonal_partition_into_two_spans() {
    check(
        r#"
        local function p(x,z) return v(317+.8*x-.6*z,-219+.6*x+.8*z) end
        local plan=F.new()
        F.add(plan,{p(0,0),p(6,0),p(0,6)},"a")
        F.add(plan,{p(0,0),p(6,0),p(6,6),p(0,6)},"b")
        verify(plan,36,24,6*math.sqrt(2),5)
        F.cut(plan,{p(3,1),p(5,3),p(3,5),p(1,3)})
        -- Four outside spans, six courtyard spans (two change rooms), two partitions.
        verify(plan,28,24+8*math.sqrt(2),4*math.sqrt(2),12)
        "#,
    );
}

#[test]
fn invalid_input_leaves_the_finished_plan_intact() {
    check(
        r#"
        local plan=F.new()
        F.add(plan,{v(0,0),v(2,0),v(2,0),v(4,0),v(4,3),v(0,3),v(0,0)})
        F.finish(plan)
        assert(not pcall(F.add,plan,{v(0,0),v(0,1),v(1,0)}))
        assert(not pcall(F.cut,plan,{v(0,0),v(2,0),v(1,1),v(2,2),v(0,2)}))
        assert(not pcall(F.add,plan,{v(0,0),v(1,0),v(2,0)}))
        assert(#plan.edges==4)
        verify(plan,12,14,0,4)
        "#,
    );
}
