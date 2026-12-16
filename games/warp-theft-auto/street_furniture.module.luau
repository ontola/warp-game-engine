-- Curbside furniture occupies the strip between the asphalt edge (6 m from
-- the street axis) and the pedestrian circuit (8 m). Models share mesh data.
local furniture = {}
local sidewalk = require("sidewalk")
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
local function prop(city, model, pos, direction, solid, tag, gap)
    if not clearFrontage(city,pos) or taken(city,pos,gap or 1.2) then return false end
    pos += v(0,sidewalk.at(pos.x,pos.z),0)
    world.spawn(model,{pos=pos,rot=v(0,math.atan2(direction.x,direction.z),0),solid=solid,tag=tag})
    table.insert(city.furnitureSites,pos)
    return true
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
    world.spawn(BIN,{pos=pos,rot=v(0,yaw,0),solid=true,tag="street-bin"})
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
                    prop(city,STOP,at(nearEnd),-ahead,false,"street-sign")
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
end

return furniture
