-- Cosmetic damage only. A few tilted slabs persist with the building.
-- The four closest piles share prebuilt detail meshes, with no simulation
-- bodies or changes to street or doorway collision.
local sidewalk = require("sidewalk")
local destruction = {}
local v = vector.create
local STONE, SOOT, BRICK, FRAME, GLASS = "#b9a994","#4f4947","#a65c44","#465a60","#88a4a4"
local RESERVE = 96

-- A section of a fallen window, broken facing bricks and chips of masonry.
-- Build once at load time. No mesh allocation when a building changes.
local function heap()
    local parts={}
    local function material(color,metal)
        local m={color=color,metal=metal or 0,roughness=if metal then .36 else .93,
            positions={},normals={},indices={}}
        table.insert(parts,m)
        return m
    end
    local stone,soot,brick=material(STONE),material(SOOT),material(BRICK)
    local metal,glass=material(FRAME,.62),material(GLASS,.28)
    local function facet(m,points)
        local normal=vector.normalize(vector.cross(points[2]-points[1],points[3]-points[1]))
        local start=#m.positions+1
        for i,p in points do
            table.insert(m.positions,p)
            table.insert(m.normals,normal)
            if i>=3 then
                table.insert(m.indices,start)
                table.insert(m.indices,start+i-2)
                table.insert(m.indices,start+i-1)
            end
        end
    end
    local rectangle={{-.5,-.5},{-.5,.5},{.5,.5},{.5,-.5}}
    local fracture={{-.5,-.16},{-.39,.5},{.27,.44},{.5,.14},{.35,-.5},{-.30,-.45}}
    local function block(m,x,y,z,w,h,d,yaw,lean,outline)
        local a,b=math.cos(yaw),math.sin(yaw)
        local top,bottom={},{}
        for i,q in outline or rectangle do
            local u,t=q[1]*w,q[2]*d
            top[i]=v(x+a*u+b*t,y+lean*u+h,z-b*u+a*t)
            bottom[i]=top[i]-v(0,h,0)
        end
        facet(m,top)
        for i,p in top do
            local j=i%#top+1
            facet(m,{bottom[i],bottom[j],top[j],p})
        end
    end
    block(soot,-.15,-.04,0,2.52,.23,.96,.04,.055,fracture)
    block(stone,.36,.15,-.03,1.66,.25,.71,-.12,-.12,fracture)
    block(brick,-.85,.07,.07,.83,.31,.51,.27,.12,fracture)
    -- Fractured blue glass remains in one side of the bent mullion.
    for i=-1,1 do block(metal,i*.72,.32-.12*i,-.04,.061,.10,.95,0,0) end
    block(metal,.03,.35,-.49,1.57,.087,.07,0,-.17)
    block(metal,-.44,.41,.42,.80,.069,.07,-.04,-.17)
    block(glass,-.36,.41,-.09,.69,.026,.81,0,-.17,{{-.5,-.5},{-.5,.5},{.21,.06},{.5,-.5}})
    local seed=317
    local function draw()
        seed=(seed*48271)%2147483647
        return seed/2147483647
    end
    for i=1,28 do
        local angle=i*2.4
        local x=(1.03+.74*draw())*math.sin(angle)
        local z=(.40+.25*draw())*math.cos(angle)
        local w=.11+.34*draw()
        local color=if i%3==0 then stone elseif i%4==0 then soot else brick
        block(color,x,-.025,z,w,.06+.44*w,.61*w,draw()*6,draw()*.55-.28,fracture)
    end
    return parts
end

function destruction.new(low)
    world.warm("assets/ruins/debris-field.glb")
    for _,color in {STONE,SOOT,BRICK,FRAME} do world.warm("cube",{color=color}) end
    local parts=heap()
    local pool={}
    for _=1,4 do
        local id=world.mesh(parts,{solid=false,visible=false,tag="rubble-detail"})
        if not id then break end
        table.insert(pool,{id=id})
    end
    -- This small shared set is an animation budget, independent of the
    -- number of lots. No debris is added to the physics or traffic worlds.
    local chips={}
    for i=1,if low then 3 else 14 do
        local tint=if i%3==0 then BRICK elseif i%2==0 then FRAME else STONE
        chips[i]={id=world.spawn("cube",{solid=false,visible=false,color=tint,tag="rubble-fx"})}
    end
    return {pool=pool,sites={},events={},refresh=0,chips=chips,nextChip=1}
end

local function base(b)
    return b.y or sidewalk.at(b.x,b.z)
end

-- Keep the door and the cross through a cleared lot free of large pieces.
-- The same seeded side takes damage first at every quality setting.
local function anchor(b,stage)
    local side=if (b.seed or b.id)%2==0 then -1 else 1
    local x=side*b.w*.30
    local z=if stage==4 then b.d*.29 else b.d*.5+.77
    return v(b.x+x,base(b),b.z+z),side
end

function destruction.rubble(b,stage,low)
    local ids={}
    if stage<=0 then return ids end
    local budget=world.capacity()-world.count()-RESERVE
    local at,side=anchor(b,stage)
    local accent=if b.kind=="hotel" then BRICK elseif b.kind=="warehouse" then FRAME else STONE
    local function slab(point,size,color,roll,yaw)
        if #ids>=budget then return end
        table.insert(ids,world.spawn("cube",{pos=point,size=size,color=color,solid=false,
            rot=v(if roll==0 then 0 else .035,yaw,roll),tag="rubble"}))
    end
    if stage<4 then
        local width=math.min(3.2,b.w*.17)
        slab(at+v(0,.10,-.12),v(width,.24,.63),accent,-.08*side,.13*side)
        if stage>=2 then
            slab(at+v(-side*b.w*.60,.085,.06),v(width*.74,.19,.61),STONE,.07*side,-.21*side)
        end
        if stage==3 and not low then
            slab(at+v(0,.24,.13),v(width*.67,.14,.44),FRAME,.18*side,-.28*side)
        end
    elseif budget>0 then
        -- Four banks on a 24 m reference lot, with the entrance and both
        -- centre lines open. The three upright remnants own all collision.
        local height=if b.kind=="office" then 1.12 elseif b.kind=="hotel" then .84 else .94
        ids[1]=world.spawn("assets/ruins/debris-field.glb",{
            pos=v(b.x,base(b),b.z),size=v(b.w/24,height,b.d/24),
            rot=v(0,if side<0 then math.pi else 0,0),solid=false,tag="rubble"})
    end
    return ids
end

-- Register the current damage once. Stage zero forgets a restored site.
-- Fold repeated changes to the same building into the latest short cascade.
function destruction.impact(state,b,stage,previousTop)
    local events=state.events
    for i=#events,1,-1 do
        if events[i].id==b.id then table.remove(events,i) end
    end
    state.refresh=0
    local old=state.sites[b.id]
    if stage<=0 then state.sites[b.id]=nil; return end
    local at,side=anchor(b,stage)
    local top=math.max(base(b)+(b.h or 4.2),b.top or 0)
    local span=if stage==4 then math.min(b.w*.12,3) else math.min(b.w*.055,.64+.16*stage)
    state.sites[b.id]={id=b.id,at=at,side=side,stage=stage,span=span,top=top}
    if #events==4 then table.remove(events,1) end
    table.insert(events,{id=b.id,stage=stage,point=at,side=side,width=b.w,
        center=v(b.x,base(b),b.z),seed=b.seed,top=top,
        from=previousTop or (if old then math.max(old.top,top) else top),step=0,delay=0})
end

-- Reserve one heap per nearby viewer before spending spare slots.
local function details(state,players,low)
    local picks={}
    local function nearest(eyes)
        local best,range=nil,if low then 21^2 else 43^2
        for id,site in state.sites do
            if picks[id] then continue end
            for _,eye in eyes do
                local d=site.at-eye
                local score=vector.dot(d,d)*(if site.showing then .78 else 1)
                if score<range or (best and score==range and id<best.id) then
                    best,range=site,score
                end
            end
        end
        if best then picks[best.id]=best end
    end
    for _,eye in players do nearest({eye}) end
    if not low then
        for i=#players+1,#state.pool do nearest(players) end
    end
    -- Keep existing assignments stable even if the nearest two swap.
    for _,slot in state.pool do
        local site=slot.site
        if site and picks[site.id]==site then
            picks[site.id]=nil
        elseif site then
            site.showing,slot.site=nil,nil
            world.set(slot.id,{visible=false})
        end
    end
    for _,slot in state.pool do
        if slot.site then continue end
        local id,site=next(picks)
        if not site then break end
        local width=site.span
        local offset=if site.stage==4 then v(0,.15,.65) else v(0,.02,.22)
        world.set(slot.id,{visible=true,pos=site.at+offset,
            rot=v(0,.18*site.side,0),size=v(width,width,width)})
        site.showing,slot.site=true,site
        picks[id]=nil
    end
end

local function fragments(state,event,low)
    local previous=event.from-event.center.y
    local target=if event.stage==4 then 0 else event.top-event.center.y
    local n=if low then 3 else #state.chips
    for i=1,n do
        local slot=state.chips[state.nextChip]
        state.nextChip=1+state.nextChip%#state.chips
        local angle=i*2.39996+event.seed%11
        local dir=v(math.cos(angle),0,math.sin(angle))
        local height=target+(previous-target)*(.48+.48*math.sin(1.7*i))
        slot.origin=event.center+v(0,height,0)+dir*(event.width*.47)
        slot.shift=dir*(1.9+1.6*math.cos(3.1*i))
        slot.height,slot.age,slot.phase=height,0,angle
        slot.lifetime=.55+.19*(i%4)
        slot.size=v(.47+.25*(i%5),.17+.09*(i%3),.34+.16*(i%4))
    end
end

local function pulse(state,event,players,low,count)
    local t=math.min(1,event.step/(count-1))
    local origin=event.point
    local y=(event.from-origin.y)*(1-t)^2
    local across=if event.stage==1 then 0 else event.width*.60*event.side
    local point=origin+v(-across*t,.65+y,if event.stage==4 then -t*event.width*.28 else .22)
    local nearest=math.huge
    for _,eye in players do
        local delta=point-eye
        nearest=math.min(nearest,vector.dot(delta,delta))
    end
    if nearest>(if low then 48^2 else 105^2) then return end
    if event.step==0 and nearest<(if low then 30^2 else 85^2) then fragments(state,event,low) end
    local radius=(.57+event.stage*.43)*(if nearest<3^2 then .40 else 1)
    fx.exhaust_smoke(point,radius)
    if not low and nearest<56^2 and fx.particles then
        fx.particles(point,{preset="dust",count=9+event.stage*4,radius=radius*.55,
            direction=v(0,1,0),speed={.6,2.1},spread=1.5,life={.45,1.35},color="#b6a48b"})
    end
end

function destruction.tick(state,dt,players,low)
    state.refresh-=dt
    if state.refresh<=0 then
        state.refresh=if low then .5 else .28
        details(state,players,low)
    end
    for i=#state.events,1,-1 do
        local event=state.events[i]
        event.delay-=dt
        if event.delay>0 then continue end
        local count=if low then 2+math.floor(event.stage/2) else 2+event.stage
        pulse(state,event,players,low,count)
        event.delay=.11
        event.step+=1
        if event.step>=count then table.remove(state.events,i) end
    end
    for _,chip in state.chips do
        if not chip.age then continue end
        chip.age+=dt
        local t=chip.age/chip.lifetime
        if t>=1 then
            chip.age=nil
            world.set(chip.id,{visible=false})
        else
            local drop=v(0,3.8*t*(1-t)-chip.height*t*t,0)
            world.set(chip.id,{visible=true,pos=chip.origin+chip.shift*t+drop,
                rot=v(chip.phase+4*t,chip.phase-1.6*t,5*t),
                size=chip.size*math.min(1,4*(1-t))})
        end
    end
end

return destruction
