-- Curbside furniture occupies the strip between the asphalt edge (6 m from
-- the street axis) and the pedestrian circuit (8 m). Models share mesh data.
local furniture = {}
local sidewalk = require("sidewalk")
local breakables = require("breakables")
local v = vector.create
local LAMP = "assets/street/lamp.glb"
local BIN = "assets/street/bin.glb"
-- Blender recipes in scripts/source/street/blender, modelled against
-- reference photos; each has detail levels in NAME.lods.json. Each model's
-- front faces +Z.
local HYDRANT = "assets/street/hydrant.glb"
local BOLLARD = "assets/street/bollard.glb"
local BENCH = "assets/street/bench.glb"
local METER = "assets/street/meter.glb"
local NEWSBOX = "assets/street/newsbox.glb"
local STOP = "assets/street/stop-sign.glb"
-- Loose props, all of them breakable: roadworks, shop fronts, deliveries.
local LOOSE = {
    cone="assets/street/cone.glb", barrier="assets/street/barrier.glb",
    ["jersey-red"]="assets/street/jersey-red.glb", ["jersey-white"]="assets/street/jersey-white.glb",
    box="assets/street/box.glb", crate="assets/street/crate.glb",
    ["crate-oranges"]="assets/street/crate-oranges.glb", ["crate-apples"]="assets/street/crate-apples.glb",
    wheelie="assets/street/wheelie.glb", ["cafe-table"]="assets/street/cafe-table.glb",
    ["cafe-chair"]="assets/street/cafe-chair.glb",
}

local function clearFrontage(city, pos)
    if sidewalk.onDrive(pos.x,pos.z,1.2) then return false end
    for slot=0,3 do
        if vector.magnitude(pos-sidewalk.start(slot))<1.6 then return false end
    end
    for _, building in city.buildings do
        local door = building.door
        if math.abs(pos.x-door.x) < 1.8 and pos.z >= door.z-.5 and pos.z < door.z+16 then
            return false
        end
    end
    for _, tree in city.plantSites do
        if vector.magnitude(pos-tree) < 1.65 then return false end
    end
    return true
end

local function taken(city, pos, gap)
    for _,other in city.furnitureSites do
        if vector.magnitude(other-pos) < gap then return true end
    end
    return false
end

local function site(city, curbStart, tangent, step, offset)
    for _,along in {offset,step-offset,13,step-13} do
        local pos = curbStart+tangent*along
        if clearFrontage(city,pos) and not taken(city,pos,1.8) then
            return pos
        end
    end
    return nil
end

-- A small prop at one exact spot, or nothing when the spot is in use.
-- Every one of them can be knocked flying (see breakables.module.luau).
local function prop(city, model, pos, direction, solid, tag, gap, kind)
    if not clearFrontage(city,pos) or taken(city,pos,gap or 1.2) then return false end
    pos += v(0,sidewalk.at(pos.x,pos.z),0)
    local yaw = math.atan2(direction.x,direction.z)
    local id = world.spawn(model,{pos=pos,rot=v(0,yaw,0),solid=solid,tag=tag})
    breakables.add(city.breakables,kind or string.sub(tag,8),id,pos,yaw,solid)
    table.insert(city.furnitureSites,pos)
    return true
end

-- A loose prop with its own small clearance (crates stack, chairs tuck in).
-- `y` lifts it onto another prop; road props stand on the asphalt.
local function loose(city, kind, pos, yaw, opts)
    opts = opts or {}
    if not opts.road then
        if not clearFrontage(city,pos) then return false end
        if not opts.y and taken(city,pos,opts.gap or .55) then return false end
    end
    pos = v(pos.x,sidewalk.at(pos.x,pos.z)+(opts.y or 0),pos.z)
    local solid = opts.solid~=false
    local id = world.spawn(LOOSE[kind],{pos=pos,rot=v(0,yaw,0),solid=solid,tag="street-"..kind})
    breakables.add(city.breakables,kind,id,pos,yaw,solid)
    if not opts.y then table.insert(city.furnitureSites,pos) end
    return true
end

-- Roadworks in the kerb lane: a line of water barriers behind cones, a
-- sawhorse closing each end. Traffic passes beside; a player can plough
-- straight through.
local function roadworks(city, start, towardsRoad, tangent, along, length, noise)
    local function at(r, a) return start-towardsRoad*r+tangent*a end
    local across = math.atan2(tangent.x,tangent.z)
    local facing = math.atan2(towardsRoad.x,towardsRoad.z)
    loose(city,"barrier",at(4.9,along-1.2),facing,{road=true,solid=false})
    loose(city,"barrier",at(4.9,along+length+1.2),facing,{road=true,solid=false})
    local n = math.floor(length/1.25)
    for i=0,n-1 do
        loose(city,if i%2==0 then "jersey-red" else "jersey-white",at(5.45,along+.62+i*1.25),across,{road=true,solid=false})
    end
    for a=0,length,2.4 do
        loose(city,"cone",at(4.55,along+a),noise(city.seed,math.floor(a*10),math.floor(along*10),17)*6.28,{road=true,solid=false})
    end
end

-- In front of a shop: a café terrace, a fruit display, deliveries waiting
-- to go in, or the building's wheelie bins. Doors face +Z, onto the street.
local function frontage(city, b, step, noise)
    local door = b.door
    local axis = math.ceil((door.z+.01)/step)*step
    local far = axis-9.1
    if far-door.z<1.6 then return end
    local pick = math.floor(noise(city.seed,b.id,7,151)*4)
    local reach = math.max(2.4,b.w/2-.9)
    for _,side in {-1,1} do
        local x = door.x+side*(2.3+noise(city.seed,b.id,side,152)*(reach-2.3))
        local z = math.min(door.z+1.4,far)
        local kind = (pick+(if side>0 then 1 else 0))%4
        if b.kind=="warehouse" then kind=2 end
        if kind==0 then
            -- Two tables with a chair either side, along the facade.
            for k=0,1 do
                local p = v(x+side*k*1.9,0,math.min(door.z+1.5,far))
                if loose(city,"cafe-table",p,0,{gap=.9}) then
                    loose(city,"cafe-chair",p+v(-.62,0,0),-math.pi/2,{y=0})
                    loose(city,"cafe-chair",p+v(.62,0,0),math.pi/2,{y=0})
                end
            end
        elseif kind==1 then
            -- Fruit crates two high under the shop window.
            for k=0,2 do
                local p = v(x+side*k*.64,0,door.z+.45)
                local fruit = if (b.id+k)%2==0 then "crate-oranges" else "crate-apples"
                if loose(city,"crate",p,0,{gap=.3}) then loose(city,fruit,p,0,{y=.30}) end
            end
        elseif kind==2 then
            -- A delivery: boxes on boxes and an empty crate.
            local p = v(x,0,z)
            if loose(city,"box",p,noise(city.seed,b.id,1,153)*.6,{gap=.3}) then
                loose(city,"box",p,noise(city.seed,b.id,2,153)*.8,{y=.36})
                loose(city,"box",p+v(side*.56,0,.05),noise(city.seed,b.id,3,153),{gap=.1})
                loose(city,"crate",p+v(-side*.7,0,.1),0,{gap=.1})
            end
        else
            for k=0,1 do loose(city,"wheelie",v(x+side*k*.7,0,door.z+.5),math.pi,{gap=.3}) end
        end
    end
end

local function lamp(city, pos, direction, blockIndex)
    pos += v(0,sidewalk.at(pos.x,pos.z),0)
    local yaw = math.atan2(direction.x,direction.z)
    world.spawn(LAMP,{pos=pos,rot=v(0,yaw,0),solid=false,tag="street-lamp"})
    table.insert(city.furnitureSites,pos)
    local head = pos+direction*1.87+v(0,5.23,0)
    table.insert(city.lamps,head)
    -- Only moving actors need analytic fill. Its support ends before the
    -- nearest building, even if a player stands against the opposite wall.
    local range = 8.5
    -- Each reserved site is at least 13m from a cross-street, so this sphere
    -- can reach only the two blocks along its road. Perimeter sites share one.
    local here=blockIndex(head.x,head.z)
    local across=blockIndex(head.x+direction.x*8.5,head.z+direction.z*8.5)
    for i=1,(if here==across then 1 else 2) do
        for _,wall in city.blocks[if i==1 then here else across] do
            -- Ground-floor shells, kiosks and containers are all indexed as
            -- solid blocks. Small street fittings need no exclusion volume.
            if wall.top<1.6 then continue end
            local dx=math.max(wall.x0-head.x,0,head.x-wall.x1)
            local dz=math.max(wall.z0-head.z,0,head.z-wall.z1)
            if dx<range and dz<range then
                range=math.min(range,math.sqrt(dx*dx+dz*dz)-.12)
            end
        end
    end
    table.insert(city.lampRanges,math.max(0,range))
end

local function bin(city, pos, direction)
    pos += v(0,sidewalk.at(pos.x,pos.z),0)
    local yaw = math.atan2(direction.x,direction.z)
    local id = world.spawn(BIN,{pos=pos,rot=v(0,yaw,0),solid=true,tag="street-bin"})
    breakables.add(city.breakables,"bin",id,pos,yaw,true)
    table.insert(city.furnitureSites,pos)
end

function furniture.build(city, step, noise, blockIndex)
    for axis=1,2 do
        local vertical = axis==1
        local tangent = if vertical then v(0,0,1) else v(1,0,0)
        for street=-3,3 do
            local line = street*step
            for block=-3,2 do
                -- Alternate opposite curbs on successive blocks. Perimeter
                -- furniture faces the road from the inhabited side of the island.
                local side = if street==-3 then 1 elseif street==3 then -1
                    elseif (street+block+city.seed+axis)%2==0 then 1 else -1
                local base = block*step
                local offset = 16+24*noise(city.seed,street,block,101+axis)
                local binOffset = if offset<28 then 34+6*noise(city.seed,street,block,105+axis)
                    else 16+6*noise(city.seed,street,block,105+axis)

                local starter = vertical and street==0 and block==0
                local busStop = vertical and street==0 and block==-1
                if starter then side, binOffset = 1, 14.1
                elseif busStop then side, binOffset = -1, 31.9 end

                local towardsRoad = if vertical then v(-side,0,0) else v(0,0,-side)
                local start = if vertical then v(line,0,base) else v(base,0,line)
                -- The public lighting grid is also sampled by pm_lamp_axis in
                -- surface.wgsl. These reserved sites are clear of doors and
                -- driveway cuts. Other furniture can move around the poles.
                local phase = city.seed+street*3+axis
                local streetRing = math.abs(street)
                for slot=0,(if streetRing<=1 then 1 else 0) do
                    local lampSide = if street==-3 then 1 elseif street==3 then -1
                        elseif (street+block+axis+slot)%2==0 then 1 else -1
                    local along = if slot==0 then 13 else step-13
                    if starter then
                        lampSide=if slot==0 then 1 else -1
                        if slot==0 then along=17.4 end
                    elseif busStop then
                        lampSide=if slot==0 then -1 else 1
                        if slot==0 then along=19 end
                    end
                    local direction = if vertical then v(-lampSide,0,0) else v(0,0,-lampSide)
                    lamp(city,start-direction*6.74+tangent*along,direction,blockIndex)
                end

                -- Every central transit block gets a bin. Secondary streets
                -- use a service interval of three or six blocks per curb.
                local hasBin = if streetRing==0 then (block>=-2 and block<=1)
                        or block==(if phase%2==0 then -3 else 2)
                    elseif streetRing==1 then (block+phase)%3==0
                    elseif streetRing==2 or street==3 then (block+phase)%6==0
                    else false
                if hasBin then
                    -- Align with the bollards so walkers can pass the bin
                    -- without being pushed into the oncoming pedestrian lane.
                    local basket = site(city,start-towardsRoad*6.55,tangent,step,binOffset)
                    if basket then bin(city,basket,-towardsRoad) end
                end

                -- Inside the pedestrian district keep the public lighting
                -- and bins, without signs or parking equipment for old roads.
                if (vertical and street==1 and (block==1 or block==2))
                    or (not vertical and street==2 and (block==0 or block==1)) then continue end

                -- About one kerb in six has roadworks in its lane.
                if streetRing>=1 and noise(city.seed,street,block,141+axis)<.17 then
                    roadworks(city,start,towardsRoad,tangent,18+8*noise(city.seed,street,block,142+axis),10,noise)
                end

                local curb = start-towardsRoad*6.9
                local at = function(along) return curb+tangent*along end
                -- Right-hand traffic: the lane beside this kerb drives along
                -- `ahead` and reaches the crossing at that end of the block.
                local away = -towardsRoad
                local ahead = v(away.z,0,-away.x)
                local nearEnd = if vector.dot(ahead,tangent)>0 then step-8.3 else 8.3

                -- A hydrant near one corner of every other kerb.
                if (block+phase)%2==0 then
                    local along = if noise(city.seed,street,block,111+axis)<.5 then 10.6 else step-10.6
                    prop(city,HYDRANT,at(along),towardsRoad,true,"street-hydrant")
                end
                -- Downtown corners get bollards where people wait to cross.
                if streetRing==0 then
                    for _,along in {7.2,8.6,step-8.6,step-7.2} do
                        prop(city,BOLLARD,start-towardsRoad*6.55+tangent*along,towardsRoad,true,"street-bollard",.9)
                    end
                end
                -- Side streets stop at the main grid: a sign faces the
                -- arriving lane on the outer two rings.
                if streetRing>=2 and (block+phase)%2==1 then
                    prop(city,STOP,at(nearEnd),-ahead,false,"street-sign",nil,"stop")
                end
                -- Pay-and-display meters on the central rings, a pair per kerb.
                if streetRing<=1 and (block+phase+axis)%2==0 then
                    local along = 22+8*noise(city.seed,street,block,121+axis)
                    -- Display and coin slot face the pavement, where people stand.
                    prop(city,METER,at(along),-towardsRoad,true,"street-meter")
                    prop(city,METER,at(along+6.5),-towardsRoad,true,"street-meter")
                end
                -- Benches face the shops on busy kerbs, with a newspaper box
                -- beside some of them.
                if streetRing<=2 and (block+phase)%3==1 then
                    local along = 30+10*noise(city.seed,street,block,131+axis)
                    local seat = start-towardsRoad*7.25+tangent*along
                    if prop(city,BENCH,seat,away,true,"street-bench",2.2) and streetRing<=1 then
                        prop(city,NEWSBOX,seat+tangent*1.6+towardsRoad*.1,away,true,"street-newsbox")
                    end
                end
            end
        end
    end
    for _,b in city.buildings do
        if b.kind=="hotel" or b.kind=="office" or b.kind=="warehouse" then frontage(city,b,step,noise) end
    end
end

return furniture
