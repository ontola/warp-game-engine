-- Port Meridian. Streets, sidewalk loops and collision all use metres in the
-- same coordinate system. Buildings and civic landmarks are generated once.
local room = require("room")
local sea = require("harbor")
local roof = require("tower_roof")
local refuge = require("refuge")
local furniture = require("street_furniture")
local breakables = require("breakables")
local cape = require("west-cape")
local sidewalk = require("sidewalk")
local shells = require("building_shell")
local architecture = require("architecture")
local oldTown = require("old_town")
local townPlan = require("old_town_plan")
local facade = require("facade")
local city = { STEP = sidewalk.step, BOUND = 178, pavement = sidewalk.at }
local v = vector.create
local STEP = city.STEP
local BOUND = city.BOUND
local BLOCK_Y = sidewalk.height

local ASPHALT, OFFICE, HOTEL, WAREHOUSE, LAWN, WATER, PAD, PLAZA, CONTAINER = 0, 1, 2, 3, 4, 5, 6, 7, 8
local PARK_WIDTH, DIAGONAL_PATH, TREE_GRATE = 37, 1.15, 1.8
local GROUND_HEIGHT = 4.2
local OFFICE_COLORS = { "#738f96", "#63868b", "#83999d", "#797f8c" }
local HOTEL_COLORS = { "#d79d81", "#dfc79a", "#bbc3a9", "#c89783", "#dfb5a3" }
local DOCK_COLORS = { "#97a7a3", "#bf8a71", "#bcb498" }
local CONTAINERS = { "#ba5f46", "#477479", "#b49152", "#6c8392" }
local METAL, LIMESTONE, TARMAC = "#42626c", "#e1d4ae", "#4b6260"

local function box(x,y,z,w,h,d,color,surface,solid,extra)
    local opts = extra or {}
    opts.pos, opts.size = v(x,y,z), v(w,h,d)
    opts.color, opts.surface = color, surface
    opts.solid, opts.tag = solid == true, if solid then "city" else "scenery"
    return world.spawn("cube", opts)
end

-- Index by street block. Clamp includes objects on the outer promenade.
local function index(x)
    return math.clamp(math.floor(x / STEP) + 4, 1, 6)
end

function city.block_index(x,z)
    return (index(x)-1)*6+index(z)
end

local function obstacle(s,x,y,z,w,h,d,color,surface,extra,model)
    local id = if model then world.spawn(model,{pos=v(x,y,z),size=v(w,h,d),solid=true,tag="city"})
        else box(x,y,z,w,h,d,color,surface,true,extra)
    if extra and extra.rot then
        local c,t=math.abs(math.cos(extra.rot.y)),math.abs(math.sin(extra.rot.y))
        w,d=w*c+d*t,d*c+w*t
    end
    local r = { x0=x-w/2, x1=x+w/2, z0=z-d/2, z1=z+d/2, top=y+h/2 }
    if index(r.x0)~=index(r.x1) or index(r.z0)~=index(r.z1) then r.buckets={} end
    for ix=index(r.x0),index(r.x1) do
        for iz=index(r.z0),index(r.z1) do
            local key=(ix-1)*6+iz
            table.insert(s.blocks[key],r)
            if r.buckets then table.insert(r.buckets,key) end
        end
    end
    return id,r
end

city.resetVehicles = shells.resetVehicles

-- Climbable relief on the walls and clutter on the roof of one building.
-- Rooftop solids join the roof index and fall with the building.
local function dress(s,b,walls,roofs)
    for _,opts in walls do facade.dress(s,b,opts) end
    for _,r in roofs do
        for _,c in facade.roof(b,r.opts,b.seed+r.salt,r.keep) do
            local id,hit=obstacle(s,c.x,c.y,c.z,c.w,c.h,c.d,c.color)
            if b.structure then table.insert(b.structure.parts,{id=id,hit=hit,solid=true}) end
        end
    end
    facade.finish(b)
end

-- A live script reload can still be running a city built before Old Town.
function city.groundRoom(s,id)
    return s.buildings[id] or (s.oldTown and s.oldTown.rooms[id])
end

function city.setDamage(s,b,stage)
    if not shells.damage(s,b,stage,obstacle) then return false end
    if stage==4 and b.exteriorShop then
        city.set_shop_lights(s,b.id,false)
        b.exteriorShop=nil
    end
    return true
end

function city.roof(s,x,z,radius)
    local r = math.max(radius or 0, 0)
    local top = if s.cape and x < -BOUND then math.max(cape.height(x,z),cape.roof(s.cape,x,z,r)) else sidewalk.at(x,z)
    for ix=index(x-r),index(x+r) do
        for iz=index(z-r),index(z+r) do
            for _,b in s.blocks[(ix-1)*6+iz] do
                local dx = math.max(b.x0-x, 0, x-b.x1)
                local dz = math.max(b.z0-z, 0, z-b.z1)
                if dx*dx + dz*dz <= r*r and b.top>top
                    and (not b.plan or architecture.touches(b.plan,x,z,r)) then top=b.top end
            end
        end
    end
    return top
end

function city.on_land(x,z,r)
    if x < -BOUND then return cape.contains(x,z,r) end
    return x+r <= BOUND and math.abs(z)+r <= BOUND
end

function city.flight_bounds(center)
    local west,north=cape.flightBounds()
    return v(math.clamp(center.x,west,210),center.y,math.clamp(center.z,-north,north))
end

function city.blocked(s,x,z,radius,bottomY)
    local r = radius or 0
    return not city.on_land(x,z,r)
        or city.roof(s,x,z,r) > (bottomY or 0) + 0.05
end

-- Start on the pavement alongside an existing parked car. A crew stays
-- together on Exchange Avenue. A solo visitor can start across town too.
function city.spawn(layout,id)
    local offset = (layout.seed+1)%4
    if players.count()==1 and offset~=0 then
        local site = ({v(-64,0,-89),v(120,0,77),v(-81,0,120)})[offset]
        local x,z = site.x,site.z
        local clear = not city.blocked(layout,x,z,.55,sidewalk.height)
        for _,prop in layout.furnitureSites do
            if vector.magnitude(site-prop)<1.55 then clear=false; break end
        end
        if clear then return v(x,sidewalk.at(x,z),z) end
    end
    return sidewalk.start((id-1+offset)%4)
end

function city.vehicle_spawns(layout)
    local seed, deck = layout.seed, layout.towers[1].roof
    local spawns = {}
    for i=0,3 do table.insert(spawns,{ kind="car", pos=v(3.7,0,11+i*10), yaw=0, waitingDriver=i==0 }) end
    if layout.precinct then
        -- Face east towards Exchange, just outside the south entrance.
        local door=layout.station.door
        spawns[1]={kind="car",pos=v(door.x,0,math.round(door.z/STEP)*STEP-4.55),yaw=-math.pi/2}
    end
    table.insert(spawns,{kind="car", pos=v(-60.85,0,-89), yaw=math.pi})
    table.insert(spawns,{kind="car", pos=v(116.85,0,77), yaw=0})
    table.insert(spawns,{kind="car", pos=v(-81,0,116.85), yaw=-math.pi/2})
    table.insert(spawns,{ kind="helicopter", pos=v(154,BLOCK_Y,26), yaw=0 })
    table.insert(spawns,{ kind="helicopter", pos=deck.pos, yaw=deck.yaw })
    -- Park in marked curb lanes, well clear of intersections and both heliports.
    -- Keep the starter cars and aircraft at their stable fleet indices.
    for row=-2,2 do
        for col=-3,2 do
            if (row-col)%5==0 then continue end
            local variant=((seed or 0)+row*127+col*179)%13
            local along=(col+.5)*STEP+variant-6
            local side=if (row+col)%3==0 then -1 else 1
            local curb=row*STEP+side*4.85
            local vertical=(row+col)%2==0
            -- The disused east-west street is now the bell square.
            if row==2 and col==1 then curb=3*STEP-4.85 end
            -- The south driveway opens onto the north parking lane.
            -- Leave half a car length beyond each flared edge.
            if not vertical and side<0 then
                local drive=sidewalk.driveway(col,row-1)
                if drive and math.abs(along-drive)<6 then
                    along=drive+(if along>drive then 6 else -6)
                end
            end
            local pos=if vertical then v(curb,0,along) else v(along,0,curb)
            local free=true
            for _,other in spawns do
                if vector.magnitude(other.pos-pos)<7 then free=false; break end
            end
            if free then
                local yaw=if vertical then (if side>0 then 0 else math.pi) else -side*math.pi*.5
                table.insert(spawns,{kind="car",pos=pos,yaw=yaw})
            end
        end
    end
    return spawns
end

function city.district(x,z)
    if x < -BOUND then
        if cape.wooded(x,z) then return "Mariner Wood" end
        return if x < cape.layout().places.lookoutStop[1]+93 then "Cape Lookout" else "West Cape"
    end
    if x >= STEP*2 then return "East Docks" end
    if x < -STEP then return "Lido Gardens" end
    if townPlan.quarter(math.floor(x/STEP),math.floor(z/STEP)) then return "Old Town" end
    if z > STEP or z < -STEP then return "Old Meridian" end
    return "Civic Center"
end

-- A hash per lot keeps the skyline reproducible when another city system
-- adds a random draw. Inputs and intermediate products fit in 53 bits.
local function lotSeed(seed,ix,iz,salt)
    local n = (seed%2147483647 + (ix+8)*7385609 + (iz+8)*1934963 + salt*834927) % 2147483647
    n = (n*48271)%2147483647
    return (n*16807)%2147483647
end
local function noise(seed,ix,iz,salt)
    return lotSeed(seed,ix,iz,salt)/2147483647
end
local function sample(colors,f)
    return colors[1+math.floor(f*#colors)]
end

-- Shop signs and the wider MERIDIAN nameplate use the facade shader.
local function sign(x,y,z,w,h,color,word,yaw)
    return box(x,y,z,w,h,0.28,color,10+word,false,{rot=v(0,yaw or 0,0)})
end

-- Only this ground-floor box is replaced while an interior is occupied.
-- The index keeps its footprint for cars, rotorcraft and roof queries.
local function groundFloor(s,kind,x,z,w,d,color,surface,seed,use)
    local front = z+d/2
    local proxySurface = room.proxy_surface(kind,seed,use)
    local shell,base = obstacle(s,x,BLOCK_Y+GROUND_HEIGHT/2,z,w,GROUND_HEIGHT,d,color,proxySurface)
    local b = {
        id=#s.buildings+1, kind=kind, seed=seed, shell=shell, door=v(x,BLOCK_Y,front),
        x=x, y=BLOCK_Y, z=z, w=w, h=GROUND_HEIGHT, d=d, color=color, surface=surface, proxySurface=proxySurface,
        damage=0, top=base.top, use=use,
    }
    table.insert(s.buildings,b)
    -- A lit transom marks the same opening before and after streaming.
    if use=="headquarters" then
        box(x,BLOCK_Y+2.63,front+.83,8.75,.22,1.72,"#c28a4b",23)
    else
        shells.begin(s,b,base,city.block_index(x,z))
        shells.trim(b,box(x,BLOCK_Y+2.59,front+.20,3.10,.18,.48,METAL,23))
    end
    return b
end

-- The permanent skyline is one solid box per storey. Only occupied boxes
-- hand collision to their walls and furniture. The landing index stays put.
local function storeys(s,tower,x,y,z,w,height,d,count,tone,seed,ix,iz)
    local h = height/count
    for i=1,count do
        local level = #s.floors+1-tower.first
        local base = y+(i-1)*h
        local shell = obstacle(s,x,base+h/2,z,w,h,d,tone,OFFICE)
        table.insert(s.floors,{
            lift=#s.towers, level=level, kind="office", shell=shell,
            suite=level==tower.suite,
            seed=lotSeed(seed,ix,iz,100+level), color=tone, surface=OFFICE,
            x=x, y=base, z=z, w=w, h=h, d=d,
        })
    end
end

local function office(s,x,z,ix,iz,seed)
    local landmark = ix == -1 and iz == -1
    local h = if landmark then 53 else 14 + math.floor(noise(seed,ix,iz,1)*14)*2.9
    local w = 22 + 6*noise(seed,ix,iz,2)
    local d = 22 + 7*noise(seed,ix,iz,3)
    local tone = sample(OFFICE_COLORS,noise(seed,ix,iz,4))
    local use=architecture.program(city.district(x,z),"office",ix,iz,nil,noise(seed,ix,iz,71))
    local lobby = groundFloor(s,"office",x,z,w+6,d+4,LIMESTONE,29,lotSeed(seed,ix,iz,61),use)
    if ix==1 and iz==-1 then
        local plan=architecture.tower(s,lobby,"flatiron",w,d,h,tone,OFFICE)
        shells.trim(lobby,sign(x,BLOCK_Y+3.44,z+d/2+2.16,6.0,1.20,"#24616a",1))
        local base=BLOCK_Y+GROUND_HEIGHT
        local rim={top=base+h+.4,overhang=0,depth=.4}
        dress(s,lobby,{
            {style="lobby",x=x,z=z,w=w+6,d=d+4,base=BLOCK_Y,top=base,street=BLOCK_Y,front=true,
                rim={top=base,overhang=0,depth=1}},
            {style="office",walls=facade.polygon(plan),x=x,z=z,base=base,top=base+h,street=BLOCK_Y,
                fascia=false,from=base,rim=rim},
        },{{salt=7,keep={},opts={style="office",x=x,z=z,w=w,d=d,rim=rim,
            inside=function(px,pz) return architecture.touches(plan,px,pz,0) end}}})
        return
    end
    local tower
    if landmark then
        tower = {name="Meridian Tower", first=#s.floors, rooms={[0]=lobby.id},suite=13}
        table.insert(s.towers,tower)
        lobby.lift, lobby.level = #s.towers, 0
        -- Match the 3.1 m rows in the office facade, including the setback.
        storeys(s,tower,x,BLOCK_Y+GROUND_HEIGHT,z,w,h,d,17,tone,seed,ix,iz)
    else
        shells.body(lobby,tone,OFFICE,obstacle(s,x,BLOCK_Y+h/2+GROUND_HEIGHT,z,w,h,d,tone,OFFICE))
    end
    if landmark then
        room.slab(w+.6,d+.6,function(dx,dz,width,depth)
            obstacle(s,x+dx,BLOCK_Y+h+4.55,z+dz,width,.7,depth,LIMESTONE)
        end)
    else shells.part(lobby,obstacle(s,x,BLOCK_Y+h+4.55,z,w+.6,.7,d+.6,LIMESTONE)) end
    if landmark or noise(seed,ix,iz,5)>.38 then
        local crown = if landmark then 10 else 4.6
        if landmark then
            storeys(s,tower,x,BLOCK_Y+h+4.9,z,w*.69,crown,d*.72,3,tone,seed,ix,iz)
            tower.roof = roof.build(s,x,BLOCK_Y+h+5.5+crown,z,w*.72,d*.75,box,obstacle)
            lobby.top = BLOCK_Y+h+5.5+crown
        else
            shells.part(lobby,obstacle(s,x,BLOCK_Y+h+4.9+crown/2,z,w*.69,crown,d*.72,tone,OFFICE))
            shells.part(lobby,obstacle(s,x,BLOCK_Y+h+5.2+crown,z,w*.72,.6,d*.75,LIMESTONE))
        end
    end
    if landmark then
        -- Brass fins pick out the entrance face from across the city.
        for _,side in {-1,1} do
            box(x+side*(w/2-.23),BLOCK_Y+GROUND_HEIGHT+h/2,z+d/2+.18,.46,h,.36,
                "#d79949",nil,false,{emissive=.008})
        end
        box(x,BLOCK_Y+3.46,z+d/2+2.16,8.3,1.30,.28,"#153f4d",33)
    else
        shells.trim(lobby,sign(x,BLOCK_Y+3.44,z+d/2+2.16,6.0,1.20,"#24616a",1))
    end
    local rim={top=BLOCK_Y+h+4.9,overhang=.3,depth=.7}
    local crown=if landmark or noise(seed,ix,iz,5)>.38 then {{x=x,z=z,w=w*.72,d=d*.75}} else {}
    dress(s,lobby,{
        {style="lobby",x=x,z=z,w=w+6,d=d+4,base=BLOCK_Y,top=BLOCK_Y+GROUND_HEIGHT,street=BLOCK_Y,front=true,
            rim={top=BLOCK_Y+GROUND_HEIGHT,overhang=0,depth=1}},
        {style="office",x=x,z=z,w=w,d=d,base=BLOCK_Y+GROUND_HEIGHT,top=BLOCK_Y+GROUND_HEIGHT+h,street=BLOCK_Y,
            fascia=false,from=BLOCK_Y+GROUND_HEIGHT,rim=rim},
    },{{salt=7,keep=crown,opts={style="office",x=x,z=z,w=w+.6,d=d+.6,rim=rim}}})
end

local function hotel(s,x,z,ix,iz,seed)
    -- Two narrow buildings on separate lots, small courts between them.
    for side=-1,1,2 do
        local u = x+side*9
        local salt = 12+side*5
        local h = 3.1 * (2+math.floor(noise(seed,ix,iz,salt)*4))
        local d = 18+noise(seed,ix,iz,salt+1)*10
        local w = 12+noise(seed,ix,iz,salt+2)*3.5
        local tone = sample(HOTEL_COLORS,noise(seed,ix,iz,salt+3))
        local use=architecture.program(city.district(x,z),"hotel",ix,iz,side,noise(seed,ix,iz,72))
        local home=use=="apartment"
        local depth=if home then math.min(8.6,d*.38) else 0
        local center=z+depth/2
        local b = groundFloor(s,"hotel",u,center,w,d-depth,tone,32,lotSeed(seed,ix,iz,63+side),use)
        if home then
            h=math.max(h,9.3)
            architecture.court(s,b,depth,obstacle)
            architecture.wings(s,b,h-GROUND_HEIGHT,tone,HOTEL,obstacle)
        end
        if ix==-1 and iz==1 and side<0 then
            h=math.max(12.4,h)
            local plan=architecture.tower(s,b,"deco",w,d,h-GROUND_HEIGHT,tone,HOTEL)
            shells.part(b,obstacle(s,u,BLOCK_Y+h+1.93,z-2,w*.67,3.06,d*.54,tone,HOTEL))
            shells.part(b,obstacle(s,u,BLOCK_Y+h+3.63,z-2,w*.7,.34,d*.56,LIMESTONE))
            local base=BLOCK_Y+GROUND_HEIGHT
            local rim={top=BLOCK_Y+h+.4,overhang=0,depth=.4}
            dress(s,b,{
                {style="lobby",x=u,z=center,w=w,d=b.d,base=BLOCK_Y,top=base,street=BLOCK_Y,front=true,
                    rim={top=base,overhang=0,depth=.3}},
                {style="hotel",walls=facade.polygon(plan),x=u,z=center,base=base,top=BLOCK_Y+h,street=BLOCK_Y,
                    fascia=false,from=base,rim=rim},
            },{{salt=11,keep={{x=u,z=z-2,w=w*.7,d=d*.56}},opts={style="hotel",x=u,z=center,w=w,d=d,rim=rim,
                inside=function(px,pz) return architecture.touches(plan,px,pz,0) end}}})
        else
            shells.body(b,tone,HOTEL,obstacle(s,u,BLOCK_Y+(h+GROUND_HEIGHT)/2,center,w,h-GROUND_HEIGHT,b.d,tone,HOTEL))
            shells.part(b,obstacle(s,u,BLOCK_Y+h+.2,center,w+.5,.4,b.d+(if home then 0 else .55),LIMESTONE))
            shells.part(b,obstacle(s,u,BLOCK_Y+h+.95,center-2,w*.28,1.5,b.d*.29,"#919e99"))
            local rim={top=BLOCK_Y+h+.4,overhang=.25,depth=.4}
            dress(s,b,{{style="hotel",x=u,z=center,w=w,d=b.d,base=BLOCK_Y+GROUND_HEIGHT,top=BLOCK_Y+h,
                street=BLOCK_Y,ground=BLOCK_Y+GROUND_HEIGHT,front=true,rim=rim}},
                {{salt=11,keep={{x=u,z=center-2,w=w*.28,d=b.d*.29}},opts={style="hotel",x=u,z=center,w=w,d=b.d,rim=rim}}})
        end
        if home then
            shells.trim(b,box(u,BLOCK_Y+2.78,z+d/2+.36,3.65,.18,1.12,"#397c7c"))
        else
            shells.trim(b,box(u,BLOCK_Y+2.78,z+d/2+.56,w*.82,.24,1.35,if side<0 then "#397c7c" else "#bc6149"))
            if side < 0 then shells.trim(b,sign(u,BLOCK_Y+3.37,z+d/2+.18,w*.44,1.18,"#a34e40",if ix < -1 then 2 else 3)) end
        end
    end
end

local function docks(s,x,z,ix,iz,seed)
    local tone = sample(DOCK_COLORS,noise(seed,ix,iz,32))
    local h = 5.5 + 3*noise(seed,ix,iz,31)
    local use=architecture.program(city.district(x,z),"warehouse",ix,iz,nil,noise(seed,ix,iz,73))
    local b = groundFloor(s,"warehouse",x-5,z-3,22,23,tone,WAREHOUSE,lotSeed(seed,ix,iz,65),use)
    shells.body(b,tone,WAREHOUSE,obstacle(s,x-5,BLOCK_Y+(h+GROUND_HEIGHT)/2,z-3,22,h-GROUND_HEIGHT,23,tone,WAREHOUSE))
    shells.part(b,obstacle(s,x-5,BLOCK_Y+h+.2,z-3,23,.4,24,METAL))
    shells.part(b,sign(x-5,BLOCK_Y+h-.85,z+8.7,8.5,1.4,"#365767",0))
    if b.use=="factory" then
        for _,side in {-1,1} do
            shells.part(b,obstacle(s,x-5+side*4,BLOCK_Y+h+1.5,z-8,1.4,2.2,1.4,METAL))
        end
    end
    local rim={top=BLOCK_Y+h+.4,overhang=.5,depth=.4}
    local stacks={}
    if b.use=="factory" then
        for _,side in {-1,1} do table.insert(stacks,{x=x-5+side*4,z=z-8,w=1.4,d=1.4}) end
    end
    dress(s,b,{{style="warehouse",x=x-5,z=z-3,w=22,d=23,base=BLOCK_Y,top=BLOCK_Y+h,street=BLOCK_Y,front=true,rim=rim}},
        {{salt=13,keep=stacks,opts={style="warehouse",x=x-5,z=z-3,w=22,d=23,rim=rim}}})
    for i=0,2 do
        local c = sample(CONTAINERS,noise(seed,ix,iz,33+i))
        local units = if noise(seed,ix,iz,37+i)>.53 then 2 else 1
        for n=1,units do obstacle(s,x+11,BLOCK_Y+(n-.5)*2.6,z-8+i*7,8,2.58,3.15,c,CONTAINER) end
    end
end

local function helipad(x,z)
    local side = if x>0 then 1 else -1
    local berth = x+14*side
    box(berth,BLOCK_Y+.012,z-2,8,.024,13,TARMAC)
    box(x,BLOCK_Y+.018,z,29,.036,29,TARMAC,PAD)
    for _,edge in {-1,1} do
        box(berth+edge*3.4,BLOCK_Y+.042,z-2,.16,.016,10,"#d8bf80")
        box(berth,BLOCK_Y+.042,z-2+edge*5,6.9,.016,.16,"#d8bf80")
    end
    for _,i in {-1,1} do
        for _,j in {-1,1} do
            box(x+13.1*i,BLOCK_Y+.18,z+13.1*j,.36,.36,.36,"#a1f0d6",nil,false,{emissive=.7})
        end
    end
end

-- All four faces use the world clock shared by local players and spectators.
local function clockHands(s,x,y,z)
    s.clockFaces={}
    for i=0,3 do
        local yaw=i*math.pi/2
        local normal=v(math.sin(yaw),0,math.cos(yaw))
        local center=v(x,y,z)+normal*1.60
        local hour=box(center.x,center.y,center.z,.072,.34,.025,"#273f45")
        local minute=box(center.x,center.y,center.z,.049,.50,.025,"#273f45")
        table.insert(s.clockFaces,{center=center, right=v(normal.z,0,-normal.x), normal=normal,
            yaw=yaw, hour=hour, minute=minute})
    end
end

function city.set_clock(s,hour)
    local minute=math.floor(hour*60)%1440
    if minute==s.clockMinute then return end
    s.clockMinute=minute
    local function place(face,hand,angle,length,offset)
        local dir=face.right*math.sin(angle)+v(0,math.cos(angle),0)
        world.set(hand,{pos=face.center+dir*(length/2)+face.normal*offset,rot=v(0,face.yaw,-angle)})
    end
    for _,face in s.clockFaces do
        place(face,face.hour,minute*math.pi/360,.34,0)
        place(face,face.minute,(minute%60)*math.pi/30,.50,.028)
    end
end
local function park(s,x,z,plaza,lawns)
    box(x,BLOCK_Y+.018,z,PARK_WIDTH,.036,PARK_WIDTH,if plaza then "#d0b78f" else "#657d49",if plaza then PLAZA else LAWN)
    local area = refuge.area(x,z,PARK_WIDTH,PARK_WIDTH)
    table.insert(s.parks,{x=x,y=BLOCK_Y,z=z,refuge=area})
    if plaza then
        -- Ferry exchange: an illuminated four-faced clock on a stepped pier.
        obstacle(s,x,BLOCK_Y+.27,z,5.4,.54,5.4,LIMESTONE)
        obstacle(s,x,BLOCK_Y+2.75,z,1.8,4.5,1.8,"#66918c")
        obstacle(s,x,BLOCK_Y+5.8,z,3.15,1.6,3.15,"#d8cdb3",9)
        clockHands(s,x,BLOCK_Y+5.8,z)
        obstacle(s,x,BLOCK_Y+6.76,z,3.5,.34,3.5,METAL)
        obstacle(s,x,BLOCK_Y+7.38,z,1.1,.92,1.1,"#5c8685")
    else
        local center = v(x,BLOCK_Y+.036,z)
        table.insert(lawns.patches,{pos=center,width=PARK_WIDTH,depth=PARK_WIDTH})
        -- surface.wgsl paints the paths where abs(localX ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â± localZ) <= 1.15.
        -- Its diagonal coordinate is sqrt(2) times the perpendicular distance.
        for _,turn in {-1,1} do
            table.insert(lawns.cutouts,{pos=center,width=DIAGONAL_PATH*math.sqrt(2),
                depth=PARK_WIDTH*math.sqrt(2),yaw=turn*math.pi/4})
        end
        for _,i in {-1,1} do
            box(x+9*i,BLOCK_Y+.52,z+11,3.5,.22,.8,"#976d4e")
            refuge.block(area,x+9*i,z+11,3.5,.8)
            for _,endX in {-1,1} do box(x+9*i+endX*1.1,BLOCK_Y+.23,z+11,.22,.46,.6,METAL) end
        end
    end
end

-- Keep the full crown in parks. Trim only the spread of trees and shrubs
-- along narrow frontages, using the largest radius of either mesh tier.
-- A door keeps a clear 3.6 m approach all the way to its street.
local function plantingScale(s,x,z,scale,radius)
    local space=scale*radius+.15
    for _,b in s.buildings do
        local dx,dz=math.abs(x-b.x),z-b.z
        if dx>b.w/2+space or math.abs(dz)>STEP/2 then continue end
        local gapX,gapZ=math.max(dx-b.w/2,0),math.max(math.abs(dz)-b.d/2,0)
        space=math.min(space,math.sqrt(gapX*gapX+gapZ*gapZ))
        if dz>=b.d/2 then space=math.min(space,dx-1.8) end
    end
    return math.max(0,(space-.15)/radius)
end

-- Each placement shares a small mesh. Only the woody trunk blocks movement.
local streetTrees = if game.phone and game.phone() then {
    "assets/plants/street-tree-low.glb", "assets/plants/street-tree-b-low.gltf", "assets/plants/street-tree-c-low.gltf"
} else {
    "assets/plants/street-tree.glb", "assets/plants/street-tree-b.gltf", "assets/plants/street-tree-c.gltf"
}
local function streetTree(s,x,z,yaw,scale,garden)
    local spread=plantingScale(s,x,z,scale,3.75)
    if spread==0 then return end
    local pos=v(x,if garden then BLOCK_Y+.036 else sidewalk.at(x,z),z)
    -- Buildings shelter narrow strips. Parks grow the two open crowns.
    local roll=noise(s.seed,math.floor(x*4),math.floor(z*4),91)
    local form=if not garden and (spread<.9*scale or roll<.35) then 3 elseif roll<.65 then 1 else 2
    world.spawn(streetTrees[form],{pos=pos,rot=v(0,yaw,0),
        size=v(spread,scale,spread),solid=false,tag="street-tree"})
    obstacle(s,x,pos.y+1.65*scale,z,.38*spread,3.3*scale,.38*spread,"#635445",nil,{visible=false})
    if garden then table.insert(garden.cutouts,{pos=pos,width=1.35*scale,depth=1.35*scale}) end
end

local function shrubBed(s,x,z,yaw,scale,garden,area)
    scale=plantingScale(s,x,z,scale,2)
    if scale==0 then return end
    local pos=v(x,if garden then BLOCK_Y+.036 else sidewalk.at(x,z),z)
    world.spawn("assets/plants/shrub-bed.glb",{pos=pos,rot=v(0,yaw,0),
        size=v(scale,scale,scale),solid=false,tag="shrub-bed"})
    local width, depth=3.8*scale,1.6*scale
    if garden then table.insert(garden.cutouts,{pos=pos,width=width,depth=depth,yaw=yaw}) end
    if area then
        local s,c=math.abs(math.sin(yaw)),math.abs(math.cos(yaw))
        refuge.block(area,x,z,width*c+depth*s,width*s+depth*c)
    end
end

local function plantBlock(s,ix,iz,x,z,plaza,garden,pad,lawns)
    local turn=noise(s.seed,ix,iz,81)*2*math.pi
    local scale=.87+.23*noise(s.seed,ix,iz,82)
    if plaza or garden then
        local turf=if garden then lawns else nil
        local area=s.parks[#s.parks].refuge
        for _,side in {-1,1} do
            streetTree(s,x+side*13.5,z+side*2.8,turn+side,scale,turf)
            shrubBed(s,x+side*3.4,z+side*15.5,turn*.05,1.1,turf,area)
            if garden then shrubBed(s,x+side*15.7,z-side*4.8,math.pi*.5,1,turf,area) end
        end
    elseif ix==0 and iz==2 then
        streetTree(s,11.5,115,turn,scale,nil)
        shrubBed(s,12.5,118.6,turn*.05,.87,nil)
    elseif ix==1 and iz==1 then
        streetTree(s,88,69,turn,scale,nil)
        shrubBed(s,87.7,72.8,turn*.05,.7,nil)
    elseif not pad and ix<2 and (ix+iz)%2==0 then
        -- Behind the houses, in the furnishing strip inside the sidewalk loop.
        local dx=7.5+2.5*noise(s.seed,ix,iz,83)
        if ix%2==0 then dx=-dx end
        streetTree(s,x+dx,z-17.9,turn,scale,nil)
        shrubBed(s,x-dx,z-17.6,0,scale,nil)
    end
end

-- Furnish the corners where Exchange Avenue meets the tram route. The small
-- plinths and tree grates sit behind the continuous sidewalk patrol loops.
local function crossing(s,x,z,side)
    -- Pole and two back-to-back heads come from the Blender recipe
    -- scripts/source/street/blender/signal.py. The lenses are flattened
    -- spheres in its dark lens wells, under the visors; amber is lit.
    local baseY = sidewalk.at(x,z)
    world.spawn("assets/street/signal.glb",{pos=v(x,baseY,z),solid=false,tag="street-signal"})
    for _,face in {-1,1} do
        local lz=z+.156*face
        local function lens(y,color,extra)
            local opts=extra or {}
            opts.pos,opts.size,opts.color,opts.solid,opts.tag=v(x,baseY+y,lz),v(.25,.25,.03),color,false,"scenery"
            world.spawn("sphere",opts)
        end
        lens(3.33,"#5a1a14")
        lens(3.02,"#ffba47",{emissive=.84})
        lens(2.71,"#1d3b2c")
    end
    sign(x+side*.50,baseY+3.80,z,1.72,.50,"#286660",1)
    table.insert(s.furnitureSites,v(x,baseY,z))
end

-- The building owner switches both its exterior fixture and its receiver.
-- This remains valid after removal of individual awnings.
function city.set_shop_lights(s, buildingId, enabled)
    local building=s.buildings[buildingId]
    local shop=building and building.exteriorShop
    if not shop then return false end
    if world.exists(shop.pavement) then
        world.set(shop.pavement,{surface=if enabled then shop.pavementSurface else ASPHALT})
    end
    for _,id in shop.awnings do
        if world.exists(id) then world.set(id,{surface=if enabled then 55 else 18}) end
    end
    for _,id in shop.displays do
        if world.exists(id) then world.set(id,{surface=if enabled then 56 else 57}) end
    end
    shop.enabled=enabled
    return true
end

local function avenue(s,slabs)
    -- Grates and storefronts occupy the furnishing strip, clear of traffic.
    for _,z in {-130,-92,-70,-42,-16,7} do
        local x=if z==-16 then 9.35 else -9.35
        table.insert(s.plantSites,v(x,sidewalk.at(x,z),z))
        if z<0 then table.insert(s.plantSites,v(-x,sidewalk.at(-x,z-4),z-4)) end
    end
    for i,z in {23,43,70,96,137} do
        local x=if i%2==0 then 10.1 else -10.1
        local scale=.88+.18*noise(s.seed,0,i,84)
        streetTree(s,x,z,i*2.4,scale,nil)
        if i%2==1 then shrubBed(s,x,z+5,math.pi*.5,.90,nil) end
    end
    crossing(s,-7.15,-7.15,-1)
    crossing(s,7.15,7.15,1)
    crossing(s,7.15,-49,1)
    -- Covered bus stop, lit timetable and a bench, with an open sightline
    -- down the road. Riders can walk between it and the curb on either side.
    -- The shelter is scripts/source/street/blender/shelter.py: round back
    -- posts and glass on the shop side, the roof cantilevered over the kerb.
    local x,z=-10.1,-27
    world.spawn("assets/street/shelter.glb",{pos=v(x+.45,BLOCK_Y,z),rot=v(0,math.pi/2,0),solid=false,tag="bus-shelter"})
    box(x+.12,BLOCK_Y+1.42,z-1.65,.22,1.47,.67,"#e4d8b9",19)
    for _,endZ in {-2.15,0,2.15} do table.insert(s.furnitureSites,v(x+.3,BLOCK_Y,z+endZ)) end
    -- Facade-mounted awnings and named storefronts face the avenue.
    for _,side in {-1,1} do
        local ix=if side<0 then -1 else 0
        local owner
        for _,building in s.buildings do
            if building.x==side*28 and building.z==-28 then owner=building; break end
        end
        if not owner then continue end
        local function fixture(id)
            if owner.structure then shells.trim(owner,id) end
            return id
        end
        local front=owner.x-side*owner.w/2
        -- Kinds 42..54 encode the facade offset in quarter metres. Round
        -- towards the street, so even the last lit pixel is outside the wall.
        local shop={pavement=slabs[city.block_index(owner.x,owner.z)],awnings={},displays={},
            pavementSurface=42+math.clamp(math.floor((math.abs(front)-11)*4),0,12)}
        owner.exteriorShop=shop
        local shade=if side<0 then "#c96644" else "#358780"
        for j=0,1 do
            local shopZ=-30+j*12
            fixture(box(front-side*.76,BLOCK_Y+2.94,shopZ,1.52,.24,9.85,shade,18))
            table.insert(shop.awnings,fixture(box(front-side*1.47,BLOCK_Y+2.72,shopZ,.10,.32,9.85,shade,18)))
            -- Glazed display cases on the solid masonry beside the existing
            -- side aperture. The streamed interior window stays unobstructed.
            local displayZ=if j==0 then -32.9 else -17.8
            table.insert(shop.displays,fixture(box(front-side*.08,BLOCK_Y+1.50,displayZ,
                .16,1.76,if j==0 then 3.32 else 4.36,shade,56)))
            fixture(sign(front-side*.17,BLOCK_Y+3.61,shopZ,5.18,1.04,shade,if side<0 then 4+j else 3-j,-side*math.pi/2))
        end
        city.set_shop_lights(s,owner.id,true)
    end
    -- Small corner kiosk with a striped canopy and newspaper racks.
    local kx,kz=17,-10.6
    obstacle(s,kx,BLOCK_Y+1.04,kz,3.4,2.08,1.8,"#345e65",16)
    obstacle(s,kx,BLOCK_Y+2.20,kz,3.85,.23,2.32,"#398783",18)
    sign(kx,BLOCK_Y+1.74,kz+1.01,2.8,.68,"#39615f",3)
end

local function harbor()
    sea.breakwater()
    -- Two dockside gantries break the eastern silhouette above the sheds.
    for _,z in {-114,108} do
        box(181,-2.1,z,12,4.2,19,"#819190")
        for _,x in {176.8,184.8} do
            for _,j in {-1,1} do box(x,8.1,z+6*j,.72,16.2,.8,"#cd7049") end
        end
        for _,j in {-1,1} do box(187,16,z+j*6,24,.85,.95,"#de8856") end
        box(192,16,z,2.8,1.05,12.7,"#be6547")
        box(179,17,z-5,3.4,2.0,2.4,"#436d77",OFFICE)
        box(192,12.9,z,.18,5.7,.18,METAL)
        box(192,10,z,4.4,.4,2.0,"#c7aa66")
    end
    -- A shared generated headland with beaches, rock shelves and a hilly spine.
    -- Split the far shore into overlapping capes around three separate bays.
    for _,p in {
        {435,-175,330,41,205,.58}, {527,-265,365,63,225,-.43},
        {-465,-745,620,72,250,-.32}, {-685,-813,410,87,205,.26},
        {-410,760,460,48,215,-.47}, {-583,838,470,62,228,.19},
        {680,420,520,74,230,-.53},
    } do
        world.spawn("assets/cape.glb",{pos=v(p[1],-3.3,p[2]),size=v(p[3],p[4],p[5]),
            rot=v(0,p[6],0),solid=false,tag="scenery"})
    end
end

local function mooredFerry()
    local root=world.spawn("cube",{visible=false,solid=false,tag="ferry"})
    local function part(x,y,z,w,h,d,color,surface)
        world.spawn("cube",{pos=v(x,y,z),size=v(w,h,d),color=color,surface=surface,
            tag="scenery",solid=false},root)
    end
    part(0,-1.85,0,11,4.9,50,"#3f5962")
    part(0,.68,0,10.8,.34,49,"#c0aa86")
    for i=0,3 do
        part(-2.35,2.1,-15+i*6,3.6,2.6,5.4,CONTAINERS[1+i],CONTAINER)
        part(2.1,2.1,-15+i*6,3.6,2.6,5.4,CONTAINERS[4-i],CONTAINER)
    end
    part(0,3.15,15,9.5,4.7,9,LIMESTONE,HOTEL)
    part(0,6.12,16,10.4,1.4,7.9,"#728f97",OFFICE)
    return root
end

local function positionCapePlaces(s)
    local places=cape.layout().places
    local terminal=places.ferryTerminal
    local x,z,nx,nz=cape.shoreFrame(terminal[1],terminal[2])
    world.place(s.ferry,v(x+32*nx+13*nz,0,z+32*nz-13*nx),math.atan2(-nz,nx))
    for _,stop in s.landmarks do
        local p=stop.place and places[stop.place]
        if p then stop.pos=v(p[1],cape.height(p[1],p[2]),p[2]) end
    end
end

function city.replaceLayout(s,data,baked)
    local nextCape,err=cape.build(s.seed,data,baked,s.cape)
    if not nextCape then return nil,err end
    s.cape=nextCape
    positionCapePlaces(s)
    return true
end

function city.build(seed,data,baked)
    seed = math.floor(seed or 1)
    local lawns = {patches={}, cutouts={}, seed=seed, growth=.30, distance=16}
    local s = { seed=seed, blocks={}, buildings={}, parks={}, walkLoops={}, plantSites={}, lamps={}, lampRanges={}, landmarks={}, furnitureSites={} }
    s.towers, s.floors = {}, {}
    shells.init(s)
    facade.init(s)
    for i=1,36 do s.blocks[i]={} end
    box(0,-3.9,0,30000,.8,30000,"#467e84",WATER)
    box(0,-2,0,BOUND*2,4,BOUND*2,"#61666a",ASPHALT,true)
    local slabs = sidewalk.build()
    -- Keep walking and driving on the island, including along perimeter roads.
    for _,side in {-1,1} do
        if side==1 then
            box(BOUND-.2,.35,0,.45,.7,BOUND*2,"#bcc6b9")
            box(BOUND+.16,1.4,0,.32,3,BOUND*2,"#74898a",nil,true,{visible=false})
        end
        box(0,.35,side*(BOUND-.2),BOUND*2,.7,.45,"#bcc6b9")
        box(0,1.4,side*(BOUND+.16),BOUND*2,3,.32,"#74898a",nil,true,{visible=false})
    end
    for ix=-3,2 do
        for iz=-3,2 do
            local x,z = (ix+.5)*STEP,(iz+.5)*STEP
            local pad = (ix==2 and iz==0) or (ix==-3 and iz==-2)
            local plaza = ix==0 and iz==0
            local garden = (ix==-2 and iz==1) or (ix==1 and iz==-2)
            local quarter = townPlan.quarter(ix,iz)
            if pad then helipad(x,z)
            elseif plaza or garden then park(s,x,z,plaza,lawns)
            elseif ix==2 then docks(s,x,z,ix,iz,seed)
            elseif (ix==-1 or ix==0 or ix==1) and (iz==-1 or iz==0) then office(s,x,z,ix,iz,seed)
            elseif quarter then oldTown.build(s,ix,iz,x,BLOCK_Y,z,groundFloor,obstacle,lotSeed)
            else hotel(s,x,z,ix,iz,seed) end
            plantBlock(s,ix,iz,x,z,plaza,garden,pad,lawns)
            -- The two walking lanes stay on the flat of the pavement.
            local reach=STEP/2-8
            local y=sidewalk.height
            table.insert(s.walkLoops,if quarter then townPlan.walk(quarter,y) else
                {v(x-reach,y,z-reach),v(x+reach,y,z-reach),v(x+reach,y,z+reach),v(x-reach,y,z+reach)})
            if plaza or garden then
                -- In a lawn the trunks and their grates sit beside the diagonal paths.
                local treeZ=if garden then 9 else 13
                for _,dx in {-13,13} do
                    for _,dz in {-treeZ,treeZ} do
                        local pos=v(x+dx,BLOCK_Y,z+dz)
                        table.insert(s.plantSites,pos)
                        if garden then table.insert(lawns.cutouts,{pos=pos,width=TREE_GRATE,depth=TREE_GRATE}) end
                    end
                end
            elseif iz==0 and not pad then
                -- Leave the path from the sidewalk to the front lobby clear.
                local treeX = if ix==-1 or ix==1 then x+5 else x
                table.insert(s.plantSites,v(treeX,BLOCK_Y,z+18))
            end
        end
    end
    -- Preserve ground-floor IDs, including the window preview bit mapping.
    local floors = s.floors
    oldTown.register(s.oldTown,#s.buildings+#floors)
    s.floors = {}
    for index,b in floors do
        b.id = #s.buildings+index
        s.floors[b.id] = b
        s.towers[b.lift].rooms[b.level] = b.id
    end
    grass.set(lawns)
    -- Tyres grip the lawns as grass; the paths cut through them stay paved.
    s.gripAreas = {}
    for _,patch in lawns.patches do
        table.insert(s.gripAreas,{pos=patch.pos,width=patch.width,depth=patch.depth,yaw=patch.yaw or 0,grip="grass"})
    end
    for _,cut in lawns.cutouts do
        table.insert(s.gripAreas,{pos=cut.pos,width=cut.width,depth=cut.depth,yaw=cut.yaw or 0,grip="asphalt"})
    end
    avenue(s,slabs)
    s.breakables = breakables.new()
    furniture.build(s,STEP,noise,city.block_index)
    for i,pos in ipairs(s.plantSites) do
        local phase = (seed % 283 + i * 173) % 283
        box(pos.x,pos.y+.035,pos.z,TREE_GRATE,.04,TREE_GRATE,"#747e75",17)
        streetTree(s,pos.x,pos.z,phase*2*math.pi/283,.74+.40*phase/283,nil)
    end
    -- Street-tree trunks, clock plinths and street furniture are already
    -- indexed by block. The lawn and plaza both fit inside a single block.
    for _,p in s.parks do
        for _,b in s.blocks[city.block_index(p.x,p.z)] do
            refuge.block(p.refuge,(b.x0+b.x1)/2,(b.z0+b.z1)/2,b.x1-b.x0,b.z1-b.z0)
        end
    end
    harbor()
    s.ferry=mooredFerry()
    local built,err=cape.build(seed,data,baked)
    assert(built,err)
    s.cape=built
    s.landmarks = {
        {name="Exchange Clock",pos=v(22,BLOCK_Y,28),kind="walk"},
        {name="Lido Gardens",pos=v(-84,BLOCK_Y,84),kind="walk"},
        {name="Market Green",pos=v(84,BLOCK_Y,-84),kind="walk"},
        {name="Tide Market",pos=v(-53,0,87),kind="drive"},
        {name="Ferry Terminal",place="ferryTerminal",kind="drive"},
        {name="Meridian Tower",pos=v(-28,0,-3),kind="drive"},
        {name="Harbor Heliport",pos=v(140,BLOCK_Y,28),kind="fly"},
        {name="West Field",pos=v(-140,BLOCK_Y,-84),kind="fly"},
        {name="Mariner Wood",place="marinerWood",kind="walk"},
        {name="Cape Lookout",place="lookoutStop",kind="drive"},
        {name="Lookout Meadow",place="lookoutMeadow",kind="fly"},
    }
    positionCapePlaces(s)
    return s
end

return city
