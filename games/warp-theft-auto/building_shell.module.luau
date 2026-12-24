-- Ordinary lots stay within one street block. Their collision, roof queries and
-- skyline change together. The lift tower never joins this collection.
local shells = {}
local v = vector.create
local RIM = "assets/ruins/roof-edge.glb"
local WALL = "assets/ruins/wall-piece.glb"

function shells.init(s)
    s.shellBlocks = {}
    world.warm(RIM)
    world.warm(WALL)
end

function shells.begin(s,b,base,index)
    b.structure = {block=index,base=base,parts={},trim={}}
    local block = s.shellBlocks[index]
    if not block then
        block = {}
        s.shellBlocks[index] = block
    end
    table.insert(block,b)
end

-- Awnings and shop signs stay with the door until the ground floor goes.
function shells.trim(b,id)
    table.insert(b.structure.trim,id)
end

function shells.part(b,id,hit,solid)
    table.insert(b.structure.parts,{id=id,hit=hit,solid=if solid==nil then hit~=nil else solid})
    if hit then b.top = math.max(b.top,hit.top) end
end

function shells.body(b,tone,surface,id,hit)
    local a = b.structure
    a.w, a.d, a.h = hit.x1-hit.x0, hit.z1-hit.z0, hit.top-a.base.top
    a.tone, a.surface = tone, surface
    shells.part(b,id,hit)
end

-- A lane house is one solid box all the way to the eaves. Move its lower
-- face up to the ceiling while the occupied room supplies the walls.
function shells.expose(lot,open)
    lot.open=open
    local bottom=lot.y+(if open then lot.h else 0)
    local h=lot.base.top-bottom
    local visible=lot.damage~=4 and h>.01
    world.set(lot.shell,{pos=v(lot.x,bottom+h/2,lot.z),size=v(lot.w,math.max(.01,h),lot.d),
        visible=visible,solid=visible})
    world.set(lot.shutter,{visible=not open and lot.damage~=4})
end

-- The streamed lobby can be non-solid when occupied. Cars still need a
-- stable facade there. Replacing just this block preserves live car bodies.
local function solids(b,ids)
    for _,part in b.structure.parts do
        if part.solid then table.insert(ids,part.id) end
    end
end

local function refresh(s,index)
    local ids,boxes = {},{}
    for _,b in s.shellBlocks[index] do
        if b.damage < 4 then
            table.insert(boxes,{pos=v(b.x,b.y+b.h/2,b.z),size=v(b.w,b.h,b.d)})
            if b.annexes then
                for _,lot in b.annexes do
                    local h=lot.base.top-lot.y
                    table.insert(boxes,{pos=v(lot.x,lot.y+h/2,lot.z),size=v(lot.w,h,lot.d),yaw=lot.yaw})
                end
            end
            if b.court then
                for _,wing in b.court.wings do
                    table.insert(boxes,{pos=v(wing.x,b.y+b.h/2,wing.z),size=v(b.court.width,b.h,b.court.depth)})
                end
            end
        end
        solids(b,ids)
    end
    vehicles.set_static_region("city-"..index,ids,boxes)
end

function shells.resetVehicles(s)
    local excluded = table.clone(s.cape.solids)
    for _,b in s.buildings do
        if b.structure then
            table.insert(excluded,b.shell)
            if b.annexes then
                for _,lot in b.annexes do table.insert(excluded,lot.shell) end
            end
            if b.court then
                for _,wing in b.court.wings do table.insert(excluded,wing.id) end
            end
            solids(b,excluded)
        end
    end
    vehicles.reset("city",excluded)
    for i=1,#s.blocks do
        if s.shellBlocks[i] then refresh(s,i) end
    end
    s.vehiclesInstalled = true
end

local function unindex(s,block,hit)
    if hit.buckets then
        for _,key in hit.buckets do
            local entries=s.blocks[key]
            table.remove(entries,assert(table.find(entries,hit)))
        end
    else
        table.remove(block,assert(table.find(block,hit)))
    end
end

-- A seeded cut leaves the skyline asymmetrical. Both pieces have their
-- own closed, landable roof. The last stage exposes the old lobby ceiling.
local function terraces(s,b,stage,obstacle)
    local a = b.structure
    local alongX = b.seed%3 ~= 0
    local side = if b.seed%2 == 0 then -1 else 1
    local fraction = .34 + (b.seed%251)/1000
    local cut = if stage == 1 then fraction+.14 else fraction-.05
    local tall = if stage == 1 then a.h*.86 elseif stage == 2 then a.h*.52 else math.min(3.2,a.h*.23)
    local low = if stage == 1 then a.h*.61 elseif stage == 2 then a.h*.25 else 0
    local function terrace(f,dir,h)
        local w,d = if alongX then f*a.w else a.w, if alongX then a.d else f*a.d
        local x,z = b.x+dir*(a.w-w)/2,b.z+dir*(a.d-d)/2
        local y = a.base.top
        if h>0 then
            shells.part(b,obstacle(s,x,y+h/2,z,w,h,d,a.tone,a.surface))
        end
        local depth = math.clamp(h,.22,1.35)
        shells.part(b,world.spawn(RIM,{pos=v(x,y+h,z),rot=v(0,if dir<0 then math.pi else 0,0),
            size=v(w,depth,d),solid=false,tag="scenery"}))
    end
    terrace(cut,side,tall)
    terrace(1-cut,-side,low)
end

local function remnants(s,b,obstacle)
    local side = if b.seed%2 == 0 then -1 else 1
    local function wall(dir,back,f,h)
        local w,d = b.w*f,.68
        local x,z = b.x+dir*(b.w-w)/2,b.z+back*(b.d-d)/2
        shells.part(b,obstacle(s,x,b.y+h/2,z,w,h,d,nil,nil,nil,WALL))
    end
    wall(side,-1,.37,1.68+b.seed%7*.11)
    wall(-side,-1,.23,.85)
    wall(-side,1,.20,.52)
end

function shells.damage(s,b,stage,obstacle)
    local a = b.structure
    if not a or stage<=b.damage or stage>4 or stage%1~=0 then return false end
    local block = s.blocks[a.block]
    for _,part in a.parts do
        if part.hit then unindex(s,block,part.hit) end
        world.remove(part.id)
    end
    table.clear(a.parts)
    if b.facade and b.damage==0 then world.set(b.facade,{visible=false}) end
    -- Retire generated geometry in place. Removing even one such mesh
    -- rebuilds the scene for every player during the impact.
    if b.masonry and b.damage==0 then
        for _,id in b.masonry do world.set(id,{visible=false}) end
        for _,lot in b.annexes do
            lot.base.top=lot.y+lot.h
            shells.expose(lot,lot.open)
        end
        if b.market and s.oldTown.lines then
            for _,id in s.oldTown.lines do world.set(id,{visible=false}) end
            s.oldTown.lines=nil
        end
    end
    b.damage = stage
    if stage == 4 then
        unindex(s,block,a.base)
        if b.annexes then
            for _,lot in b.annexes do
                unindex(s,block,lot.base)
                lot.damage=4
                world.set(lot.shell,{visible=false,solid=false})
                world.set(lot.shutter,{visible=false})
            end
        end
        if b.court then
            for _,wing in b.court.wings do
                unindex(s,block,wing.hit)
                world.set(wing.id,{visible=false,solid=false})
            end
        end
        world.set(b.shell,{visible=false,solid=false,coverage=false,hide_views=0})
        for _,id in a.trim do world.remove(id) end
        table.clear(a.trim)
        b.top = b.y
        remnants(s,b,obstacle)
    else
        b.top = a.base.top
        terraces(s,b,stage,obstacle)
    end
    if s.vehiclesInstalled then refresh(s,a.block) end
    return true
end

return shells
