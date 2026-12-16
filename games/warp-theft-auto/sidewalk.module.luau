-- The street is the datum. The full block is one kerb higher, including
-- private forecourts and the doorway threshold. Only the outer 1.5 m
-- contains ramps. Pedestrians walk on the level at 7.6..8.4 m from the axis.
local sidewalk = {step=56, height=.12}
local town = require("old_town_plan")
local STEP, H, KERB = sidewalk.step, sidewalk.height, 6
local WIDTH, RISE = STEP-2*KERB, 1.5
local v = vector.create

-- Leave room for the four local starts and for getting out of a starter car.
-- All four stand clear of the half-metre tyre transition at the kerb.
function sidewalk.start(slot)
    return v(7.30,H,11+slot*10)
end

-- A five-metre vehicle crossing on the south side of each service yard.
function sidewalk.driveway(ix,iz)
    if iz< -3 or iz>2 then return nil end
    if ix==2 then return (ix+.5)*STEP+(if iz==0 then 0 else 10) end
    if ix==-3 and iz==-2 then return (ix+.5)*STEP end
    return nil
end

function sidewalk.onDrive(x,z,margin)
    local ix,iz=math.floor(x/STEP),math.round((z+KERB)/STEP)-1
    local center=sidewalk.driveway(ix,iz)
    margin=margin or 0
    return center~=nil and math.abs(x-center)<=3.5+margin
        and math.abs(z-((iz+1)*STEP-KERB))<=RISE+margin
end

-- Smooth the vertical kerb over one tyre contact. At a lowered crossing the
-- apron and the two triangular wings follow the visible faces exactly.
local function profile(u,t,driveDist)
    if u<=0 then return 0 end
    if u>=RISE then return H end
    local opening=math.min(t,driveDist or math.huge)
    return H*math.min(1,u*2,math.max(u/RISE,opening-2.5))
end

function sidewalk.at(x,z)
    if math.max(math.abs(x),math.abs(z))>=STEP*3 then return 0 end
    if x>=7.5 and x<=104.5 and z>=63.5 and z<=160.5 then return H end
    local ix,iz=math.floor(x/STEP),math.floor(z/STEP)
    local dx=WIDTH/2-math.abs(x-(ix+.5)*STEP)
    local dz=WIDTH/2-math.abs(z-(iz+.5)*STEP)
    local drive=if z>=(iz+.5)*STEP then sidewalk.driveway(ix,iz) else nil
    return profile(math.min(dx,dz),math.max(dx,dz),if drive then math.abs(x-drive) else nil)
end

-- Only the ramp strip needs sampled collision. Keep the centre on a solid
-- box so that tyre queries still pick up grass and path grip overrides.
local function contacts()
    local pitch, span = STEP*2, WIDTH*2
    local columns,rows = 257,129
    local left,top = (columns-1-pitch-span)/2,(rows-1-span)/2
    -- Keep walking lanes a fraction of a millimetre off raycast cell seams.
    local offset=v(1/1024,0,1/2048)
    local cache={}
    for ix=-3,2,2 do
        for iz=-3,2 do
            local drive=sidewalk.driveway(ix,iz) or sidewalk.driveway(ix+1,iz)
            local key=if drive then drive-ix*STEP else 0
            local heights=cache[key]
            if not heights then
                heights=table.create(columns*rows,-.001)
                for side=0,1 do
                    for j=0,span do
                        local row=(j+top)*columns+left+1+side*pitch
                        local z=math.min(j,span-j)*.5
                        for i=0,span do
                            local x=math.min(i,span-i)*.5
                            local u=math.min(x,z)
                            if u<=RISE then
                                local toDrive=if drive and j>span/2 then math.abs(side*STEP+KERB+i*.5-key) else nil
                                heights[row+i]=profile(u,math.max(x,z),toDrive)
                            else
                                -- world.move follows the last slope down even over
                                -- a box. Continue level under the block, recessed
                                -- 1 mm so tyre casts hit the painted box first.
                                heights[row+i]=H-.001
                            end
                        end
                    end
                end
                cache[key]=heights
            end
            world.heightfield({origin=v(ix*STEP+KERB-left*.5,0,iz*STEP+KERB-top*.5)+offset,
                columns=columns,spacing=.5,heights=heights,tag="city",grip="asphalt"})
        end
    end
end

local function face(part,a,b,c,d)
    local normal=vector.normalize(vector.cross(b-a,c-a))
    local k=#part.positions
    for _,p in {a,b,c,d} do
        table.insert(part.positions,p)
        table.insert(part.normals,normal)
    end
    local indices=part.indices
    table.insert(indices,k+1)
    table.insert(indices,k+2)
    table.insert(indices,k+3)
    if d then
        table.insert(indices,k+1)
        table.insert(indices,k+3)
        table.insert(indices,k+4)
    end
end

-- Each side owns a trapezoid, mitred at its two corner crossings.
local function edge(tiles,stone,center,inward,drive)
    local along=v(-inward.z,0,inward.x)
    local start=center-(inward+along)*(WIDTH/2)
    local function p(t,u,y)
        return start+along*t+inward*u+v(0,y,0)
    end
    local function flat(a,b)
        face(tiles,p(a+1,0,H),p(b-1,0,H),p(b,RISE,H),p(a,RISE,H))
        face(tiles,p(a,0,0),p(a+1,0,H),p(a,RISE,H))
        face(tiles,p(b-1,0,H),p(b,0,0),p(b,RISE,H))
        face(stone,p(a,0,0),p(b,0,0),p(b-1,0,H),p(a+1,0,H))
    end
    local function ramp(a,b)
        face(tiles,p(a,0,0),p(b,0,0),p(math.min(b,WIDTH-RISE),RISE,H),p(math.max(a,RISE),RISE,H))
    end
    ramp(0,2.5)
    ramp(WIDTH-2.5,WIDTH)
    if drive and inward.z<0 then
        local t=drive-start.x
        flat(2.5,t-2.5)
        ramp(t-2.5,t+2.5)
        flat(t+2.5,WIDTH-2.5)
    else
        flat(2.5,WIDTH-2.5)
    end
end

function sidewalk.build()
    local slabs={}
    -- One level district replaces the four pads and both interior roads.
    -- Retain the perimeter kerbs and their lowered corner crossings.
    local historic=world.spawn("cube",{pos=v(56,H/2,112),size=v(97,H,97),
        color="#c9ab88",surface=24,tag="city",solid=true})
    local tiles={positions={},normals={},indices={},color="#61666a",surface=0}
    local stone={positions={},normals={},indices={},color="#dfd5ba"}
    local sides={v(1,0,0),v(-1,0,0),v(0,0,1),v(0,0,-1)}
    for ix=-3,2 do
        for iz=-3,2 do
            local center=v((ix+.5)*STEP,0,(iz+.5)*STEP)
            local size=WIDTH-2*RISE
            local old=town.quarter(ix,iz)
            slabs[(ix+3)*6+iz+4]=if old then historic else world.spawn("cube",{pos=center+v(0,H/2,0),size=v(size,H,size),
                color=tiles.color,surface=0,tag="city",solid=true})
            local drive=sidewalk.driveway(ix,iz)
            for _,inward in sides do
                if old and town.quarter(ix-inward.x,iz-inward.z) then continue end
                edge(tiles,stone,center,inward,drive)
            end
        end
    end
    assert(world.mesh({tiles,stone},{tag="sidewalk",solid=false}))
    contacts()
    return slabs
end

return sidewalk
