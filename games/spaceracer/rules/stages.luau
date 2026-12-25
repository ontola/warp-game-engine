-- Stage recipes translated from SpaceRacer's MIT scenery.gd, city_layout.gd,
-- When an edit applies: at the next race (the stage is built when it starts).
-- city_accents.gd, forest.gd, cell.gd, desert.gd and ocean.gd.
-- Geometry kernels, spatial queries and PCG stay native; composition lives here.
local V=vector.create
local Z=V(0,0,0)
local U=V(0,1,0)
local TAU=math.pi*2
-- Placement policy lives here; mesh/height-field queries run in native code.
local reefPlantClearance={root_band=.035,max_slope_degrees=45,clearance=.25,road_margin=8}
-- The venue's shell and seat decks take each world's own material (stage.rs
-- "shell_<biome>", "deck_<biome>"); set by build.
local SKIN={shell="shell",deck="deck"}
local function R(a,b) return a+(b-a)*random() end
-- Everything placed is solid (Joep, 10 December 2026: "every single mesh
-- should clip"); only pass false for foliage, the cell membrane and parts
-- that sit inside another solid part.
local function put(mesh,mat,p,s,r,solid) emit(mesh,mat,p,s,r or Z,solid~=false) end
local function box(mat,p,s,solid) put("box",mat,p,s,Z,solid) end
local function part(mat,c,x,y,z,w,h,d) box(mat,c+V(x,y,z),V(w,h,d),true) end
local function line(mat,a,b,w) beam(mat,a,b,w) end
-- Roof decorations are anchored to the stand, never to the road edge.
local function team(c,f,o,yaw,k)
    local color=k%2==0 and "silk_coral" or "silk_blue"
    for _,side in {-1,1} do
        local p=c+f*(side*3.8)
        line("metal",p,p+U*6,.13)
        for j=0,3 do
            local q=p+f*(side*(.4+j*.79))+U*(5-j*.1)+o*(.19*math.sin(j*2))
            put("box",j==2 and SKIN.shell or color,q,V(.85,1.8,.12),V(0,yaw,0))
        end
    end
    if k%3==0 then
        -- Inflatable astronaut with two raised mittens.
        put("sphere",color,c+U*1.9,V(4,4.6,3.8))
        put("sphere",SKIN.shell,c+U*5,V(5.5,5,5))
        put("sphere","glass",c+U*5-o*1.7,V(4.7,2.9,2.4),V(0,yaw,0))
        for _,side in {-1,1} do
            local glove=c+f*(side*3.1)+U*4
            line(color,c+U*1.6,glove,1.15)
            put("sphere",SKIN.shell,glove,V(1.7,1.7,1.7))
        end
    else
        local eye=c+U*5-o*3
        local function drone(mesh,m,p,size)
            moving(mesh,m,eye+p,size,V(0,yaw,0),"drift",k,1.2,1.6)
        end
        drone("sphere",SKIN.shell,Z,V(2.3,1.6,1.7))
        drone("sphere","glass",-o*.68,V(1.25,1.25,1.1))
        drone("sphere","beacon",-o*1.19,V(.36,.36,.25))
        for _,side in {-1,1} do
            drone("octagon",color,f*(side*1.45),V(1.45,.42,1.45))
        end
    end
end

local function roof(b,terrace)
    local w,d,h=b.w,b.d,b.h
    local c=b.c+U*h
    if b.kind==0 then w*=.78;d*=.82
    elseif b.kind==3 then c+=U*h*.04;w*=.55;d*=.55
    elseif b.kind==7 then c+=V(-w*.29,0,0);w*=.42
    elseif b.kind==6 then c+=V(w*.21,0,-d*.12);w*=.48;d*=.65
    elseif b.kind==2 then w*=.54;d*=.54
    elseif b.kind==5 then w*=.42;d*=.55
    elseif b.kind==1 then c+=V(-w*.255,0,0);w*=.36;d*=.72
    elseif b.kind==4 then c+=V(w*.12,-h*.01,0);w*=.72;d*=.74 end
    local top=b.top;local m=b.mat
    if terrace and b.roof==0 and math.min(w,d)>30 and b.h<450 and clear(c+U*5,V(15,6,15)) then
        local patio=c+V(0,0,d*.22)
        box("deck",patio,V(26,1,10))
        for i=-1,1 do
            local p=patio+V(i*8,0,0)
            line("shell",p,p+U*5,.35)
            put("octagon",b.neon,p+U*5,V(7,.65,7))
            put("octagon","shell",p+U*1.2,V(3,1,3))
        end
        for i=-5,5 do put("spark","neon2",patio+V(i*2.4,1,4.8),V(.7,.7,.7)) end
    end
    if b.roof==0 then part("metal",c,w*.17,4,-d*.18,w*.26,8,d*.22)
    elseif b.roof==1 then part(m,c,w*.11,top*.5,d*.08,w*.65,top,d*.64);c+=U*top
    elseif b.roof==2 then part(m,c,-w*.21,top*.5,0,w*.34,top,d*.62);part("metal",c,w*.21,top*.27,d*.15,w*.32,top*.54,d*.36)
    elseif b.roof==3 then part("metal",c,0,8,0,w*.55,16,d*.48);c+=U*16
    elseif b.roof==4 then part(m,c,0,top*.35,0,w*.74,top*.7,d*.74);part("metal",c,0,top*.84,0,w*.38,top*.28,d*.38);c+=U*top*.98
    else part("metal",c,0,4,0,w*.4,8,d*.4) end
    if b.roof==1 or b.roof==4 then part(b.neon,c,0,1,d*.32,w*.65,1.2,1.4) end
    if b.roof>=3 then
        local mast=b.antenna
        part("metal",c,0,mast*.5,0,1.8,mast,1.8)
        part("beacon",c,0,mast+1,0,2.6,2.6,2.6)
        for _,level in { .45,.72 } do part("metal",c,0,mast*level,0,math.min(w*.6,16),1.2,1.2) end
        if b.roof==3 then for _,side in {-1,1} do part("metal",c,side*w*.22,mast*.32,0,1.2,mast*.64,1.2) end end
    end
end
local function architecture(b)
    local c,w,d,h,m=b.c,b.w,b.d,b.h,b.mat
    part(m,c,0,h*.07,0,w*.98,h*.14,d*.98)
    if b.kind==0 then part(m,c,0,h*.54,0,w*.78,h*.92,d*.82)
    elseif b.kind==1 then for _,side in {-1,1} do part(m,c,side*w*.255,h*.55,0,w*.36,h*.9,d*.72) end
    elseif b.kind==2 then for tier=0,2 do local s=1-tier*.23;part(m,c,0,h*(.2+tier*.3),0,w*s,h*.4,d*s);part(b.neon,c,0,h*(.4+tier*.3),0,w*s-.5,1.8,d*s-.5) end
    elseif b.kind==3 then put("octagon",m,c+U*h*.48,V(w*.92,h*.96,d*.92),Z,true);put("octagon",m,c+U*h*.98,V(w*.55,h*.12,d*.55),Z,true)
    elseif b.kind==4 then for tier=0,2 do part(m,c,w*(tier%2==0 and .12 or -.12),h*(.22+tier*.28),0,w*.72,h*.42,d*(.82-tier*.04)) end
    elseif b.kind==5 then part(m,c,0,h*.23,0,w,h*.46,d);part(m,c,0,h*.65,0,w*.42,h*.7,d*.55);part(b.neon,c,w*.22,h*.64,0,2,h*.65,3)
    elseif b.kind==6 then part(m,c,0,h*.32,0,w,h*.64,d);part(m,c,w*.21,h*.82,-d*.12,w*.48,h*.36,d*.65)
    else part(m,c,-w*.29,h*.5,0,w*.42,h,d);part(m,c,w*.205,h*.32,d*.29,w*.57,h*.64,d*.42) end
    roof(b,b.terrace)
    if b.landmark then
        for _,side in {-1,1} do for _,z in {-1,1} do part("metal",c,side*w*.39,h*.54,z*d*.41,1.2,h*.92,1.2) end end
        for j=1,6 do part("metal",c,0,h*j/7,0,w*.79,2.5,d*.83) end
    end
end
local function facade(b)
    local c,s=b.c,V(b.w,b.h,b.d)
    if b.kind==0 then c+=U*b.h*.54;s*=V(.78,.92,.82)
    elseif b.kind==1 then c+=V(-b.w*.255,b.h*.55,0);s*=V(.36,.9,.72)
    elseif b.kind==2 then c+=U*b.h*.8;s*=V(.54,.4,.54)
    elseif b.kind==4 then c+=V(b.w*.12,b.h*.78,0);s*=V(.72,.42,.74)
    elseif b.kind==5 then c+=U*b.h*.65;s*=V(.42,.7,.55)
    elseif b.kind==6 then c+=V(b.w*.21,b.h*.82,-b.d*.12);s*=V(.48,.36,.65)
    elseif b.kind==7 then c+=V(-b.w*.29,b.h*.5,0);s*=V(.42,1,1)
    else return nil end
    return c,s
end
local function city(ctx)
    seed(ctx.seed+170)
    local buildings={}
    local function add(c,w,d,h,kind,landmark)
        if not free(c+U*(h+180)*.5,V(w,h+180,d)*.5) then return false end
        occupy(c+U*(h+180)*.5,V(w,h+180,d)*.5+V(1,0,1))
        local b={c=c,w=w,d=d,h=h,kind=kind,terrace=ctx.venue,roof=integer(0,5),top=R(22,55),antenna=R(35,80),mat="facade"..integer(0,31),neon="neon"..integer(0,5),landmark=landmark}
        table.insert(buildings,b);architecture(b);return true
    end
    for i,u in {.018,.04,.06,.078,.10,.12} do
        local n=sample(u);local direction=vector.normalize(V(n.r.x,0,n.r.z))*(i%2==1 and 1 or -1)
        for _,offset in {100,140,180} do
            local c=n.p+direction*(n.w+offset);c=V(math.round(c.x/120)*120,-180,math.round(c.z/120)*120)
            if add(c,88+((i-1)%3)*3,82+((i-1)%2)*10,math.max(450+(i-1)*65,n.p.y+440),0,true) then break end
        end
    end
    for x=-18,18 do for z=-18,18 do
        if random()<.035 then continue end
        local center=V(x*120,-180,z*120);local pattern=random();local plots={}
        if pattern<.16 then plots={{0,0,94,94}}
        elseif pattern<.5 then for _,side in {-1,1} do table.insert(plots,(x+z)%2==0 and {side*25,0,44,94} or {0,side*25,94,44}) end
        else for _,side in {-1,1} do for _,en in {-1,1} do table.insert(plots,{side*25,en*25,44,44}) end end end
        local before=#buildings
        for _,plot in plots do
            local kind=integer(0,7);local w,d=plot[3],plot[4];local h=#plots>1 and R(150,530) or R(280,740)
            if kind==6 then h*=.7 elseif kind==3 then w=math.min(w,R(26,36));d=math.min(d,w) end
            if random()<.08 then h=R(650,920) end
            local c=center+V(plot[1],0,plot[2]);local oh=h
            for i=0,14 do local p=sample(i*.01).p;if vector.magnitude(V(p.x-c.x,0,p.z-c.z))<360 then h=math.max(h,p.y+180+oh*.55) end end
            add(c,w,d,h,kind,false)
        end
        if #buildings>before and #plots>1 then local h=R(12,24);if clear(center+U*h*.5,V(48,h*.5,48)) then box("facade12",center+U*h*.5,V(96,h,96),true) end end
    end end
    -- Select screens near the racing route first; generation order is a city grid.
    for _,b in buildings do local n=nearest(b.c);b.distance=vector.magnitude(V(n.p.x-b.c.x,0,n.p.z-b.c.z)) end
    table.sort(buildings,function(a,b) if a.landmark~=b.landmark then return a.landmark end;return a.distance<b.distance end)
    local signs=0
    -- Facade-mounted source artwork on the two road-facing sides, not random walls.
    for index,b in buildings do
        local c,s=facade(b)
        if c==nil then continue end
        local n=nearest(c);local distance=vector.magnitude(V(n.p.x-c.x,0,n.p.z-c.z))
        if distance>850 then continue end
        if index%4~=3 or b.landmark then
            for _,side in {-1,1} do
                for tier=0,2 do
                    local y=c.y+s.y*(-.3+tier*.3)
                    for _,zs in {-1,1} do box(b.neon,V(c.x+side*(s.x*.5-1.2),y,c.z+zs*(s.z*.5+.18)),V(1.5,s.y*.23,.48)) end
                end
                box(b.neon,c+V(0,s.y*.5-.9,side*(s.z*.5+.18)),V(s.x-.8,1.5,.48))
            end
        end
        if distance>750 or signs>=640 then continue end
        for face=0,1 do
            local normal=face==0 and V(n.p.x>=c.x and 1 or -1,0,0) or V(0,0,n.p.z>=c.z and 1 or -1)
            local width=math.min((face==0 and s.z or s.x)*.84,72)
            local height=math.min(width*2,s.y*.72,s.y-12.1,160);width=height*.5
            local pos=c+normal*((face==0 and s.x or s.z)*.5+.55)
            pos=V(pos.x,math.clamp(n.p.y+65,c.y-s.y*.5+height*.5+6,c.y+s.y*.5-height*.5-6),pos.z)
            local yaw=math.atan2(normal.x,normal.z);local rot=V(0,yaw,0)
            if width>10 then
                put("box","metal",pos,V(width+1,height+1,1),rot)
                put("poster"..((index*7+face*5+ctx.seed)%6),"poster",pos+normal*.55,V(width,height,1),rot)
                -- Marquee bulbs follow selected billboards instead of filling every facade.
                if width>24 and (b.landmark or index%5==0) then
                    local across=V(normal.z,0,-normal.x)
                    for k=-3,3 do
                        local pt=pos+normal*1.1+across*(width*.135*k)+U*(height*.5+1.6)
                        put("sphere",k%2==0 and "neon2" or b.neon,pt,V(1.7,1.7,1.7))
                    end
                end
                signs+=1
                if signs%8==0 or b.landmark then lamp(pos+normal*5,V(.55,.72,1),10000,150) end
            end
            if b.landmark and face==0 then
                local p=pos+U*(height*.5+55)
                put("poster"..(6+index%4),"poster",p,V(width,math.min(180,width*2.5),1),rot)
            end
        end
    end
    -- Separate street lanes and stacked air corridors from the source layout.
    seed(ctx.seed+9407)
    for row=-17,17 do for level=0,3 do for _,dir in {-1,1} do
        local y=level==0 and -178 or (-35+(level-1)*145)
        local z=row*120+60+dir*8
        local start=nil;local length=0
        local function flush()
            if not start or length<240 then return end
            local spacing=level==0 and R(24,38) or R(60,85);local speed=level==0 and R(15,25) or R(42,78)
            if ctx.venue and level==2 and row%4==0 and length>=480 then
                -- A single train per clear corridor. Reverse outside the car envelope.
                local mid=start+V(length*.5,0,0)
                for car=-2,2 do
                    local function panel(m,y,size)
                        moving("box",m,mid+V(car*23,y,0),size,Z,"metro",row,dir*.21,length*.5-60)
                    end
                    panel("shell",0,V(22,6,6))
                    panel("glass",.55,V(20,2.6,6.1))
                    panel("neon3",-1.45,V(22,.6,6.2))
                end
                return
            end
            for k=0,math.floor(length/spacing)-1 do
                moving("traffic"..integer(0,3),"traffic"..integer(0,5),start,V(1,1,1),V(0,dir*math.pi*.5,0),"traffic",k*spacing,speed*dir,length)
            end
        end
        for block=-9,9 do
            local p=V(block*240,y,z)
            if block<9 and free(p+V(120,0,0),V(129,5,5)) then if not start then start=p end;length+=240
            else flush();start=nil;length=0 end
        end
    end end end
end
local function forest(ctx)
    seed(ctx.seed+80441)
    for x=-20,20 do for z=-20,20 do
        if random()<.12 then continue end
        local age=random();local h=age>.32 and R(340,650) or (age>.1 and R(190,340) or R(80,190))
        local variant=random()<.7 and 0 or 1
        local p=V(x*125+R(-62,62),0,z*125+R(-62,62));p=V(p.x,ground(p.x,p.z),p.z)
        if p.y<ctx.water+4 then continue end
        local rw=h*.022
        for _,o in {V(rw,0,0),V(-rw,0,0),V(0,0,rw),V(0,0,-rw)} do p=V(p.x,math.min(p.y,ground(p.x+o.x,p.z+o.z)),p.z) end
        if p.y<ctx.water+2 then continue end
        local rotation=V(0,R(0,TAU),0);local size=V(R(.92,1.08),1,R(.92,1.08))*h
        -- Alternating grid cells use the second baked model of the kind (no extra random draws).
        local model=variant+2*((x+z)%2)
        if not tree_clear(model,p,size,rotation) then continue end
        put("tree"..model,"tree",p-U*.5,size,rotation,true)
        if ctx.venue and (x*7+z)%13==0 then
            local n=nearest(p)
            local y=math.clamp(n.p.y-p.y+9,24,h*.40)
            local c=p+U*y
            if vector.magnitude(n.p-c)<330 and clear(c,V(32,18,32)) then
                local face=vector.normalize(V(n.p.x-p.x,0,n.p.z-p.z))
                local cabin=c+face*(rw+7)
                put("octagon","wood",c,V(2*rw+32,2,2*rw+32))
                put("octagon","wood",cabin+U*6,V(15,11,15))
                put("octagon","honey",cabin+U*7,V(15.2,4,15.2))
                put("octagon","moss",cabin+U*12,V(19,3,19))
                for j=1,10 do
                    local a=j*2.4
                    moving("spark","firefly",c+V(math.sin(a)*22,j,math.cos(a)*22),V(.85,.85,.85),Z,"drift",a,1.3,3)
                end
            end
        end
        for plant=1,integer(3,8) do
            local angle=plant*TAU/5+random();local spot=p+V(math.cos(angle),0,math.sin(angle))*h*.065
            spot=V(spot.x,ground(spot.x,spot.z)-.15,spot.z);local s=R(2,18)
            if spot.y>ctx.water+1.5 and clear(spot+U*s*.7,V(s*1.4,s*.7,s*1.4)) then put("fern","fern",spot,V(R(.65,1.3),R(.55,1.4),R(.65,1.3))*s,V(0,angle,0),false) end
        end
    end end
    -- Understory follows the route and shoreline rather than a uniform grid.
    -- Shared rock/fern templates keep this inexpensive; the ribbon stays clear.
    seed(ctx.seed+29173)
    for i=0,279 do
        local n=sample(i/280)
        local side=i%2==0 and -1 or 1
        local p=n.p+n.r*side*(n.w+R(35,155))
        p=V(p.x,ground(p.x,p.z)-.3,p.z)
        if p.y<ctx.water-2 then continue end
        local size=R(5,18)
        local scale=V(size*R(1.2,1.8),size*.65,size)
        local rotation=V(0,R(0,TAU),0)
        if mesh_clear("rock2",p,scale,rotation) then put("rock2","moss",p,scale,rotation,true) end
        for k=1,4 do
            local a=R(0,TAU);local q=p+V(math.cos(a),0,math.sin(a))*R(size*.6,size*1.8)
            q=V(q.x,ground(q.x,q.z)-.2,q.z)
            local h=R(4,10)
            if q.y>ctx.water+1 and clear(q+U*h*.5,V(h,h*.5,h)) then put("fern","fern",q,V(h,h*.7,h),V(0,a,0),false) end
        end
    end
end
local function cell(ctx)
    local lowest,highest,reach=math.huge,-math.huge,0
    for i=0,ctx.nodes-1 do local p=node(i).p;lowest=math.min(lowest,p.y);highest=math.max(highest,p.y);reach=math.max(reach,vector.magnitude(V(p.x,0,p.z))) end
    put("membrane","membrane",V(0,(highest+lowest)*.5,0),V((reach+1200)*2,math.max(2800,highest-lowest+2000),(reach+1200)*2),Z,false)
    seed(ctx.seed+92273)
    local colors={"tissue0","tissue1","tissue2","tissue3"}
    for i=0,ctx.nodes-1,9 do
        local n=node(i);local side=random()>.5 and 1 or -1;local size=R(110,230)
        local kind=i%45==0 and "dna" or (random()<.5 and "protein" or "mitochondrion")
        if kind=="dna" then size=R(330,590) end
        local p=n.p+n.r*side*R(125,370)+U*R(-100,110)
        local rot=V(R(-.45,.45),R(0,TAU),R(-.35,.35))
        local s=V(size,size,size)*(kind=="mitochondrion" and V(.78,.55,1.35) or V(1,1,1))
        if not mesh_clear(kind,p,s,rot) then continue end
        local m=colors[integer(1,4)]
        put(kind,m,p,s,rot)
        if kind=="mitochondrion" then put("cristae","fold",p,s,rot,false) end
    end
    local p=V(0,80,0);local s=V(720,630,720)
    if clear(p,s*.5+V(15,15,15)) then
        put("sphere","nucleus",p,s,Z,true)
        for i=0,33 do local y=1-2*(i+.5)/34;local a=i*2.39996;local n=V(math.sqrt(1-y*y)*math.cos(a),y,math.sqrt(1-y*y)*math.sin(a));pore(p+n*s*.499,n) end
    end
    for i=0,ctx.nodes-1,24 do
        local n=node(i);local size=R(32,52);local c=n.p+n.r*(i%48==0 and 245 or -245)-U*25
        if clear(c+U*(size*1.3),V(100,size*1.3+16,100)) then
            walker(c,size,R(0,TAU))
            if ctx.venue then
                for j=0,2 do
                    moving("spark","charge",c+V(11,-8,0),V(10,10,14),Z,"pulse",j*TAU/3,1.65,60)
                end
            end
            local a=c-V(0,8,66);local b=c+V(0,-8,66)
            line("microtubule",a,b,9)
            for bead=0,17 do put("sphere","tissue2",a+(b-a)*bead/17,V(14,11,7)) end
        end
    end
    for i=0,41 do
        local a=i*TAU/42;local c=V(math.cos(a)*R(1500,1950),R(60,600),math.sin(a)*R(1500,1950));local size=R(240,410);local rot=V(R(0,TAU),R(0,TAU),0)
        if mesh_clear("reticulum",c,V(size,size,size),rot) then put("reticulum",i%2==0 and "tissue0" or "tissue2",c,V(size,size,size),rot) end
    end
    for i=1,180 do local c=V(R(-1800,1800),R(-180,650),R(-1800,1800));local size=R(10,34);if clear(c,V(size,size,size)*.5+V(8,8,8)) then put("sphere",colors[i%4+1],c,V(size,size,size),Z,true) end end
end
local function dry(ctx,ocean)
    seed(ctx.seed+51713)
    for x=-24,24 do for z=-24,24 do
        local p=V(x*130+R(-60,60),0,z*130+R(-60,60));if vector.magnitude(p)>3300 then continue end
        p=V(p.x,ground(p.x,p.z),p.z);local roll=random()
        if roll<(ocean and .2 or .5) then
            local variant=roll<.16 and integer(0,1) or integer(2,3)
            local h=variant<2 and R(35,120) or R(6,26);local size=V(h*R(.75,1.25),h,h*R(.8,1.2))
            local rot=V(0,R(0,TAU),0);if mesh_clear("rock"..variant,p,size,rot) then put("rock"..variant,ocean and "reef" or "sandstone",p,size,rot,true) end
        elseif not ocean and roll<.78 then
            for k=1,integer(1,4) do local spot=p+V(R(-45,45),0,R(-45,45));spot=V(spot.x,ground(spot.x,spot.z)-.3,spot.z);local h=R(9,17);if clear(spot+U*h*.5,V(h*.25,h*.5,h*.25)) then put("cactus","cactus",spot,V(h,h,h),V(0,R(0,TAU),0),true) end end
        elseif ocean and roll<.8 then
            local kind=roll<.5 and "kelp" or (roll<.6 and "lantern" or (roll<.7 and "fan" or "sponge"))
            local count=kind=="kelp" and integer(4,8) or integer(1,3)
            for k=1,count do
                local spot=p+V(R(-55,55),0,R(-55,55));spot=V(spot.x,ground(spot.x,spot.z)-.5,spot.z)
                local h=kind=="kelp" and R(40,115) or (kind=="lantern" and R(40,85) or R(18,42));local size=V(h,h,h);local rot=V(0,R(0,TAU),0)
                if mesh_clear(kind,spot,size,rot,reefPlantClearance) then put(kind,kind,spot,size,rot,false) end
            end
        end
    end end
    -- Source natural arches: a continuous rock tube over a clear opening.
    for i=0,7 do
        local n=sample((i+.35)/8);local p=n.p+n.r*(i%2==0 and 200 or -200);p=V(p.x,ground(p.x,p.z)-3,p.z)
        local size=V(R(150,240),R(110,180),R(45,65))
        local rot=V(0,R(0,TAU),0)
        -- The two feet can be on opposite canyon slopes. Bury both rims,
        -- sampling the scaled tube after yaw around the vertical axis.
        local right=V(math.cos(rot.y),0,-math.sin(rot.y))
        local forward=V(math.sin(rot.y),0,math.cos(rot.y))
        local base=p.y
        for _,side in {-1,1} do
            local foot=p+right*(side*size.x*.5)
            for k=0,9 do
                local angle=TAU*k/10
                local q=foot+(right*(math.cos(angle)*size.x)+forward*(math.sin(angle)*size.z))*.095
                base=math.min(base,ground(q.x,q.z)-4)
            end
        end
        p=V(p.x,base,p.z)
        if mesh_clear("arch",p,size,rot) then put("arch",ocean and "reef" or "sandstone",p,size,rot,true) end
    end
    if not ocean then
        -- Small rallies of hot-air balloons over the canyon rim.
        for group=0,7 do
            local n=sample((group+.55)/8)
            for k=0,2 do
                local p=n.p+n.r*((group%2==0 and 1 or -1)*(98+48*k))+U*(58+22*k)+n.f*(k*53)
                local size=34+((group*7+k*11)%16)
                p=V(p.x,math.max(p.y,ground(p.x,p.z)+size+12),p.z)
                if clear(p,V(size,size,size)) then
                    put("balloon",(group+k)%2==0 and "silk_coral" or "silk_blue",p,V(size,size*1.25,size))
                    box("metal",p-U*(size*.74),V(5,3.8,5))
                    for _,s in {-1,1} do
                        line("metal",p-U*(size*.55)+n.r*(s*size*.10),p-U*(size*.72)+n.r*(s*2),.34)
                    end
                end
            end
        end
    end
    if ocean then
        seed(ctx.seed+81919)
        -- Giant animals are landmarks, not obstacles across the racing line.
        -- Reserve the complete tentacle envelope, including their animation.
        for _,fraction in {.035,.27,.53,.78} do
            local best=nil;local score=math.huge
            for attempt=0,79 do
                local n=sample(fraction+(attempt//4)*.006)
                local side=attempt%2==0 and -1 or 1
                local size=R(22,30)
                local p=n.p+n.r*side*(n.w+size*6.4+45+(attempt%4)*12)
                p=V(p.x,ground(p.x,p.z)+size*1.5,p.z)
                -- Prefer low shelves visible from the road, not hidden behind
                -- the tall canyon walls. Keep a fallback for steep seeds.
                local cost=math.abs(p.y+size*1.2-n.p.y)+attempt*.3
                if cost<score and clear(p+U*size*2.5,V(size*6.2,size*3.5,size*6.2)) then
                    local facing=n.p-p
                    best={p=p,size=size,yaw=math.atan2(-facing.x,-facing.z)};score=cost
                end
            end
            if best then octopus(best.p,best.size,best.yaw,R(0,TAU)) end
        end
        for vent=0,15 do
            local n=sample((vent+.4)/16)
            local p=n.p+n.r*(vent%2==0 and 100 or -100)
            p=V(p.x,ground(p.x,p.z)+2,p.z)
            for k=0,19 do
                local r=R(.3,1.1)
                moving("bubble","bubble",p+V(R(-5,5),0,R(-5,5)),V(r,r,r),Z,"bubble",k*6,R(4,7),120)
            end
        end
        for school=0,11 do
            local n=sample((school+R(.1,.9))/12);local p=n.p+n.r*(school%2==0 and 130 or -130)+U*R(10,45)
            if clear(p,V(82,45,70)) then
                for k=0,59 do
                    local offset=V(R(-35,35),R(-14,14),R(-35,35))
                    moving("fish","fish"..(school%5),p+offset,V(5,5,5),Z,"swim",school+k*.003,.14,42)
                end
            end
        end
        for swarm=0,6 do
            local n=sample((swarm+.5)/7)
            local p=n.p+n.r*(swarm%2==0 and 122 or -122)+U*34
            for k=1,16 do
                local at=p+V(R(-38,38),R(-24,42),R(-38,38))
                local size=10+(k*7+swarm)%19
                if not clear(at,V(30,44,30)) then at+=U*90 end
                moving("jelly",k%3==0 and "jelly_rose" or "jelly",at,V(size,size,size),Z,"drift",R(0,TAU),.2,12)
            end
        end
        for i=0,5 do local n=sample((i+.3)/6);moving("manta","manta",n.p+n.r*190+U*70,V(45,45,45),Z,"swim",R(0,TAU),.08,90) end
    end
end

-- The start/finish venue: grandstands of Warp Humans along both sides of the
-- line, longest after it, under cantilevered composite roofs, plus the
-- finish gantry. Built before the biome scenery, which keeps out of it.
local function start_venue(ctx)
    seed(ctx.seed+5150)
    local L=10 -- segment length along the track
    local function frame(d)
        local n=at(d)
        local f=vector.normalize(V(n.f.x,0,n.f.z));local r=vector.normalize(V(n.r.x,0,n.r.z))
        return n,f,r
    end
    for _,side in {-1,1} do
        local d=-450
        while d<700 do
            local n,f,r=frame(d+L*.5)
            local near=math.abs(d+L*.5-60)<300
            local rows=near and 12 or 8
            -- An aisle every 60 m, a gap for the gantry legs at the line.
            local gap=math.abs(d+L*.5)<12
            local o=r*side
            local yaw=math.atan2(o.x,o.z)
            local base=n.p.y
            local e=n.w+4 -- front of the stand from the centreline
            local depth=2+rows*1.0
            local top=base+3.5+rows*.55
            local mid=n.p+o*(e+depth*.5)
            local g=math.min(ground(mid.x,mid.z),ground((n.p+o*e).x,(n.p+o*e).z),ground((n.p+o*(e+depth)).x,(n.p+o*(e+depth)).z))
            -- Stands hang beside an elevated deck (the forest road runs at
            -- canopy height) on columns to the ground; none in a cutting.
            if gap or n.flight or g>base+3 then d+=L;continue end
            local floor=base-1.5
            local function at_o(x,y) local c=n.p+o*(e+x);return V(c.x,y,c.z) end
            venue(V(mid.x,(floor+top+10)*.5,mid.z),V(L*.5+2,(top+10-floor)*.5,L*.5+2)+V(math.abs(o.x)*depth*.5,0,math.abs(o.z)*depth*.5))
            -- Front podium: smoked glass on a white base, a cyan strip on top.
            put("box",SKIN.shell,at_o(1,(floor+base+1)*.5),V(L+.02,base+1-floor,2),V(0,yaw,0))
            put("box","glass",at_o(1,base+2.25),V(L+.02,2.5,2),V(0,yaw,0))
            put("box","neon3",at_o(.05,base+3.55),V(L+.02,.12,.12),V(0,yaw,0))
            -- Tiers: dark decks with a white lip, a glowing one every fourth row.
            for k=0,rows-1 do
                local y=base+3.5+k*.55
                put("box",SKIN.deck,at_o(2+k+.5,(floor+y)*.5),V(L+.02,y-floor,1),V(0,yaw,0))
                put("box",k%4==3 and "neon0" or SKIN.shell,at_o(2+k+.03,y+.02),V(L+.02,.06,.06),V(0,yaw,0))
                local occupancy=near and .86 or .5
                local count=math.floor(L/.7)
                for s=0,count-1 do
                    if random()>occupancy then continue end
                    local along=(s+.5)/count-.5
                    local p=at_o(2+k+.5+R(-.12,.12),y)+f*(along*L+R(-.1,.1))
                    spectator(p,math.atan2(-o.x,-o.z)+R(-.3,.3),R(1.55,1.95))
                end
            end
            -- Back wall and a roof that sweeps up toward the track.
            local back=2+rows
            put("box",SKIN.shell,at_o(back+.3,(floor+top+7)*.5),V(L+.02,top+7-floor,.6),V(0,yaw,0))
            -- White underside, and paired columns down to the ground.
            put("box",SKIN.shell,at_o(depth*.5,floor-.3),V(L+.02,.6,depth+.4),V(0,yaw,0))
            if g<floor-1 and (d//L)%3==0 then
                for _,x in {2.5,depth-1} do
                    local c=at_o(x,floor)
                    line(SKIN.shell,V(c.x,g-2,c.z),c,1.1)
                    line("neon3",V(c.x,g,c.z)-o*.6,c-o*.6,.12)
                end
            end
            local roofy=top+7.5
            -- Each world's roof (one per segment, so the stand reads as built
            -- from that world's material): the plate rises toward the track.
            local lip=at_o(-.55,roofy+back*.09+(back*.5+1.15)*.18+.05)
            local segment=d//L
            if ctx.biome=="forest" then
                -- A timber shed roof on exposed glulam rafters and V posts.
                put("box",SKIN.shell,at_o(back*.5+.6,roofy+back*.09+.55),V(L+.02,.3,back+2.4),V(.18,yaw,0))
                for k=0,3 do
                    local along=f*((k+.5)/4-.5)*L
                    line(SKIN.deck,at_o(back+.3,roofy+back*.09+.05-(back*.5)*.18)+along,at_o(-.4,roofy+back*.09+.3+(back*.5+.6)*.18)+along,.32)
                end
                put("box",SKIN.deck,lip+U*.25,V(L+.02,.5,.4),V(0,yaw,0))
                if segment%2==0 then
                    local foot=at_o(back+.3,top+1)
                    line(SKIN.shell,foot,at_o(back*.4,roofy+back*.15)+f*L*.3,.4)
                    line(SKIN.shell,foot,at_o(back*.4,roofy+back*.15)-f*L*.3,.4)
                end
            elseif ctx.biome=="desert" then
                -- Shade sails: half-segment panels tilted alternately along
                -- the track, a saw of terracotta canvas, on masts and stays.
                for k=0,1 do
                    local along=f*((k+.5)/2-.5)*L
                    put("box",SKIN.shell,at_o(back*.5+.6,roofy+back*.09+.6)+along,V(L*.5+.3,.12,back+2.4),V(.18,yaw,(k*2-1)*.2))
                end
                if segment%2==0 then
                    local mast=at_o(back+.6,top+1)
                    line("metal",mast,mast+U*(roofy-top+5),.35)
                    line("metal",mast+U*(roofy-top+5),at_o(-.4,roofy+back*.09+(back*.5+.6)*.18+.6),.06)
                end
                put("box","neon3",lip,V(L+.02,.12,.12),V(0,yaw,0))
            elseif ctx.biome=="ocean" then
                -- A wave: the plate rolls along the track, each segment a
                -- step of one swell, on curved alloy ribs.
                local swell=math.sin(segment*.7)
                put("box",SKIN.shell,at_o(back*.5+.6,roofy+back*.09+swell*1.2),V(L+.4,.4,back+2.4),V(.18+swell*.05,yaw,math.cos(segment*.7)*.12))
                put("box","neon3",lip+U*swell*1.2,V(L+.02,.18,.18),V(0,yaw,0))
                if segment%2==0 then
                    line("metal",at_o(back+.3,top+1),at_o(back*.6,roofy+back*.12+swell),.4)
                    line("metal",at_o(back*.6,roofy+back*.12+swell),at_o(back*.2,roofy+back*.15+swell*1.2),.4)
                end
            elseif ctx.biome=="cell" then
                -- Membrane: a run of swollen cells instead of a plate.
                put("sphere",SKIN.shell,at_o(back*.5+.4,roofy+back*.09+.4),V(L*.62,2.6+(segment%3)*.5,back+3.2),V(.18,yaw,0))
                put("sphere","neon0",at_o(back*.5+.4,roofy+back*.09-.9),V(L*.2,.25,back*.7),V(.18,yaw,0))
            else
                put("box",SKIN.shell,at_o(back*.5+.6,roofy+back*.09),V(L+.02,.45,back+2.4),V(.18,yaw,0))
                put("box","neon3",lip,V(L+.02,.18,.18),V(0,yaw,0))
                put("box","neon0",at_o(back*.5,roofy+back*.09-.3),V(.25,.08,back),V(.18,yaw,0))
                -- Raked struts from the back wall to the roof's leading third.
                if segment%2==0 then
                    line("metal",at_o(back+.3,top+1),at_o(back*.35,roofy+back*.15),.45)
                end
            end
            if (d//L)%10==3 then
                team(at_o(3,roofy+back*.09+(back*.5-2.4)*.18),f,o,yaw,d//100)
            end
            -- Billboards above the back wall, a lamp under the roof.
            if (d//L)%6==0 then
                put("poster"..integer(0,9),"poster",at_o(back+.7,roofy+back*.2+6),V(L*1.6,L*.7,1),V(0,yaw+math.pi,0))
            end
            if (d//L)%8==0 then lamp(at_o(back*.5,roofy-2),V(.75,.9,1),9000,60) end
            d+=L
        end
    end
    -- Light pylons with hovering rings between the stands and the scenery.
    for d=-280,680,120 do
        for _,side in {-1,1} do
            local n,f,r=frame(d)
            local o=r*side
            local c=n.p+o*(n.w+30)
            local g=ground(c.x,c.z)
            local h=n.p.y+48-g
            if h<20 or h>260 then continue end
            venue(V(c.x,g+h*.5,c.z),V(4,h*.5,4))
            put("octagon",SKIN.shell,V(c.x,g+h*.5,c.z),V(2.2,h,2.2))
            put("box","neon3",V(c.x,g+h*.5,c.z),V(.35,h,2.3))
            -- A glowing beacon capsule on top.
            put("sphere","neon3",V(c.x,g+h+4,c.z),V(3,7,3))
            put("octagon",SKIN.shell,V(c.x,g+h,c.z),V(4.5,1.2,4.5))
            lamp(V(c.x,g+h+6,c.z),V(.6,.9,1),40000,120)
        end
    end
    -- The finish gantry: two leaning pylons and a lit bridge over the line.
    local n,f,r=frame(0)
    local yaw=math.atan2(f.x,f.z)
    local span=n.w+5
    -- Portal rings the track runs through: a white one over the line, thin
    -- light rings over the straight after it.
    local function ring(d,radius,mat,width,glow)
        local m,mf,mr=frame(d)
        local centre=m.p+U*(radius*.35)
        local steps=40
        for i=0,steps-1 do
            local a0,a1=i/steps*TAU,(i+1)/steps*TAU
            local p0=centre+mr*math.cos(a0)*radius+U*math.sin(a0)*radius
            local p1=centre+mr*math.cos(a1)*radius+U*math.sin(a1)*radius
            -- Only the arc above the deck: the rest would hang under the road.
            if p0.y>m.p.y-1 and p1.y>m.p.y-1 then
                line(mat,p0,p1,width)
                if glow then line("neon3",p0-mf*(width*.55),p1-mf*(width*.55),.3);line("neon3",p0+mf*(width*.55),p1+mf*(width*.55),.3) end
            end
        end
    end
    ring(0,span+6,SKIN.shell,2.2,true)
    for _,d in {140,280,420} do ring(d,span+8,"neon3",.45,false) end
    local R0=span+6
    local c=n.p+U*(R0*.35+R0*.55)
    -- The banner hangs inside the ring, just clear of it.
    span=R0*math.sqrt(1-.55*.55)-2.5
    put("box","glass",c,V(span*2,4.5,2.4),V(0,yaw,0))
    put("box",SKIN.shell,c+U*2.6,V(span*2,.7,3.2),V(0,yaw,0))
    put("box",SKIN.shell,c-U*2.6,V(span*2,.7,3.2),V(0,yaw,0))
    -- Chequered light band on both faces.
    local tiles=math.floor(span*2/2.2)
    for i=0,tiles-1 do
        for row=0,1 do
            if (i+row)%2==0 then
                local x=(i+.5)/tiles-.5
                for _,face in {-1,1} do
                    put("box","checker",c+r*x*span*2+U*(row-.5)*1.9+f*face*1.22,V(2.2*span*2/tiles/2.2,1.9,.05),V(0,yaw,0))
                end
            end
        end
    end
    for _,face in {-1,1} do put("box","neon3",c+U*3.05+f*face*1.62,V(span*2,.15,.15),V(0,yaw,0)) end
end

-- Elite viewing spots: small seeded loges, terraces and towers at seemingly
-- random places beside the road on every stage, full of Warp Humans who
-- watch the race. Placed before the biome scenery, which keeps out of them
-- (`venue`). Same graphics level as the start venue (ctx.venue).
local function elite_spots(ctx)
    seed(ctx.seed+7717)
    local length=ctx.length
    local count=math.clamp(math.floor(length/450),6,16)
    local placed={}
    local floating=ctx.biome=="cell"
    local RD,RS=1.1,.6 -- tier depth and rise
    -- A ring of posts and a top rail: nobody walks off a balcony.
    local function railing(c,radius,y,steps,mat)
        for i=0,steps-1 do
            local a0,a1=i/steps*TAU,(i+1)/steps*TAU
            local p0=V(c.x+math.sin(a0)*radius,y,c.z+math.cos(a0)*radius)
            local p1=V(c.x+math.sin(a1)*radius,y,c.z+math.cos(a1)*radius)
            line(mat,p0+U*1.05,p1+U*1.05,.14)
            line("glass",p0+U*.5,p1+U*.5,.06)
            if i%2==0 then line("metal",p0,p0+U*1.05,.12) end
        end
    end
    local function try(d,side,kind)
        local n=at(d)
        if n.flight or at(d-60).flight or at(d+60).flight then return false end
        local f=vector.normalize(V(n.f.x,0,n.f.z));local r=vector.normalize(V(n.r.x,0,n.r.z))
        local o=r*side
        local yaw=math.atan2(o.x,o.z)
        local face=math.atan2(-o.x,-o.z)
        local tower=kind==2
        local L=tower and 0 or (kind==0 and R(34,46) or R(42,58))
        local rows=kind==0 and 5 or (kind==1 and 8 or 0)
        local radius=tower and R(13,17) or 0
        local e=n.w+R(6,14)
        local depth=tower and radius*2 or 2.4+rows*RD+.6
        local base=n.p.y+(tower and R(3,10) or R(0,5))
        local floor=base-1.5
        local mid=n.p+o*(e+depth*.5)
        local span=math.max(L,depth)
        -- Nothing else of the track may pass by: the closest road everywhere
        -- on the spot's footprint is this stretch, and it stays off the deck.
        for _,x in {-1,depth*.25,depth*.5,depth*.75,depth+1} do for _,a in {-.55,-.28,0,.28,.55} do
            local q=n.p+o*(e+x)+f*(a*span)
            local nn=nearest(q)
            if vector.magnitude(nn.p-n.p)>160 then return false end
            local h=V(q.x-nn.p.x,0,q.z-nn.p.z)
            if vector.magnitude(h)<nn.w+4 then return false end
            -- Road width changes along the stretch (tubes are wider).
            for dd=-180,180,20 do
                local m=at(d+dd);local hm=V(q.x-m.p.x,0,q.z-m.p.z)
                if vector.magnitude(hm)<m.w+4 then return false end
            end
        end end
        for _,p in placed do if vector.magnitude(p-mid)<300 then return false end end
        local g=floating and -math.huge or math.min(ground(mid.x,mid.z),ground((n.p+o*e).x,(n.p+o*e).z),ground((n.p+o*(e+depth)).x,(n.p+o*(e+depth)).z))
        if g>base-2 then return false end -- in a cutting or a hill: no view
        if ctx.water and g<ctx.water and ctx.biome~="ocean" and ctx.biome~="forest" then g=ctx.water end
        local hover=floating or floor-g>260
        local neon="neon"..integer(0,5)
        local top=base+3.5+math.max(rows-1,1)*RS
        local roofy=tower and floor+8 or top+(kind==0 and 4.2 or 3.6)
        local up=roofy+(kind==1 and 6 or 3)
        local low=hover and floor-8 or g
        venue(V(mid.x,(low+up)*.5,mid.z),V(span*.5+5,(up-low)*.5+2,span*.5+5))
        table.insert(placed,mid)
        viewing_spot(mid,n.p)
        local function at_o(x,y) local c=n.p+o*(e+x);return V(c.x,y,c.z) end
        if tower then
            -- A column with a round balcony: people on an outer ring and a
            -- raised inner dais, railings round both, a canopy disc on three
            -- poles. The column is the building's lift core.
            local c=V(mid.x,base,mid.z)
            if not hover then
                put("octagon","shell",V(c.x,(g-2+floor)*.5,c.z),V(7,floor-g+2,7))
                for k=0,2 do
                    local a=k*TAU/3
                    put("box",neon,V(c.x+math.sin(a)*3.55,(g+floor)*.5,c.z+math.cos(a)*3.55),V(.3,floor-g,.3))
                end
            else
                put("sphere",neon,V(c.x,floor-2.2,c.z),V(radius*1.1,2.4,radius*1.1))
            end
            put("octagon","shell",V(c.x,floor-.5,c.z),V(radius*2+1.2,1,radius*2+1.2))
            put("octagon","deck",V(c.x,floor+.3,c.z),V(radius*2,.6,radius*2))
            put("octagon",neon,V(c.x,floor-.05,c.z),V(radius*2+1.4,.18,radius*2+1.4))
            local inner=radius*.55
            put("octagon","shell",V(c.x,floor+1.2,c.z),V(inner*2,1.2,inner*2))
            railing(c,radius-.3,floor+.6,28,neon)
            railing(c,inner-.25,floor+1.8,18,"shell")
            local toward=math.atan2(-o.x,-o.z)
            for ring=0,1 do
                local rr=ring==0 and radius-1.3 or inner-1.1
                local y=ring==0 and floor+.6 or floor+1.8
                local seats=math.floor(rr*TAU*.62/.75)
                for s=0,seats-1 do
                    local a=toward+((s+.5)/seats-.5)*TAU*.62
                    if random()>.9 then continue end
                    local p=V(c.x+math.sin(a)*rr,y,c.z+math.cos(a)*rr)
                    local to=n.p-p
                    spectator(p,math.atan2(to.x,to.z)+R(-.25,.25),R(1.55,1.95))
                end
            end
            for k=0,2 do
                local a=toward+math.pi+(k-1)*1.1
                local p=V(c.x+math.sin(a)*(inner-.4),0,c.z+math.cos(a)*(inner-.4))
                line("metal",V(p.x,floor+1.8,p.z),V(p.x,roofy,p.z),.35)
            end
            put("octagon","shell",V(c.x,roofy,c.z),V(radius*2+3,.6,radius*2+3))
            put("octagon",neon,V(c.x,roofy-.4,c.z),V(radius*2+3.2,.18,radius*2+3.2))
            -- No lamp: local lights popped in close up (Joep, 10 December 2026).
            return true
        end
        -- Loge (closed box with a flat roof) or terrace (open, under a sail
        -- roof). Both have full side walls and a glass balustrade in front,
        -- so the people stand inside the building, not on a ledge.
        local back=2.4+rows*RD
        local inside=L-1
        put("box","shell",at_o(1.1,(floor+base+3.5)*.5),V(L,base+3.5-floor,2.2),V(0,yaw,0))
        put("box",neon,at_o(.02,base+3.55),V(L,.14,.14),V(0,yaw,0))
        put("box","glass",at_o(1.9,base+4.05),V(inside,1.05,.12),V(0,yaw,0))
        line("metal",at_o(1.9,base+4.6)+f*(-inside*.5),at_o(1.9,base+4.6)+f*(inside*.5),.12)
        for k=0,rows-1 do
            local y=base+3.5+k*RS
            put("box","deck",at_o(2.4+k*RD+RD*.5,(floor+y)*.5),V(inside,y-floor,RD),V(0,yaw,0))
            put("box",k==rows-1 and neon or "shell",at_o(2.4+k*RD+.03,y+.02),V(inside,.06,.06),V(0,yaw,0))
            local seats=math.floor((inside-1)/.75)
            for s=0,seats-1 do
                if random()>.9 then continue end
                local along=(s+.5)/seats-.5
                if math.abs(along*(inside-1))<.9 then continue end -- the aisle
                spectator(at_o(2.4+k*RD+RD*.5+R(-.12,.12),y)+f*(along*(inside-1)+R(-.1,.1)),face+R(-.3,.3),R(1.55,1.95))
            end
        end
        local wall=kind==0 and roofy or top+2.6
        put("box","shell",at_o(back+.3,(floor+wall)*.5),V(L,wall-floor,.6),V(0,yaw,0))
        put("box","shell",at_o(depth*.5,floor-.3),V(L,.6,depth+.4),V(0,yaw,0))
        -- Open sides: people see up and down the track. A railing follows
        -- the tiers down each end (posts, a top rail, a low glass panel),
        -- slim columns carry the roof's front corners, and stairs climb the
        -- aisle in the middle.
        for _,sgn in {-1,1} do
            local sc=f*(sgn*(L*.5-.2))
            for k=0,rows-1 do
                local y=base+3.5+k*RS
                local x0,x1=2.4+k*RD,2.4+(k+1)*RD
                line("metal",at_o(x0,y+1.05)+sc,at_o(x1,y+1.05+(k<rows-1 and RS or 0))+sc,.12)
                line("glass",at_o(x0,y+.45)+sc,at_o(x1,y+.45)+sc,.05)
                line("metal",at_o(x0,y)+sc,at_o(x0,y+1.05)+sc,.1)
            end
            line(neon,at_o(2.4,top+1.1)+sc,at_o(2.4+rows*RD,top+1.1)+sc,.08)
            put("box","shell",at_o(depth*.5,floor+.6)+sc,V(.4,1.2,depth),V(0,yaw,0))
            if kind==0 then line("shell",at_o(.6,base+3.5)+sc,at_o(.6,roofy)+sc,.45) end
        end
        for k=0,rows-1 do
            local y=base+3.5+k*RS
            put("box","shell",at_o(2.4+k*RD+RD*.5,y+.02),V(1.6,.08,RD),V(0,yaw,0))
        end
        if kind==0 then
            put("box","shell",at_o(depth*.5-.8,roofy+.3),V(L+.8,.6,depth+2),V(0,yaw,0))
            put("box",neon,at_o(-.75,roofy+.3),V(L+.9,.2,.2),V(0,yaw,0))
            if random()<.6 then put("poster"..integer(0,9),"poster",at_o(back+.7,roofy+L*.22+.8),V(L*.8,L*.4,1),V(0,yaw+math.pi,0)) end
        else
            -- The sail: rises toward the road, on two raked masts.
            local sail=V(.22,yaw,0)
            put("box","shell",at_o(back*.5,roofy+back*.11),V(L+1.5,.4,back+4),sail)
            put("box",neon,at_o(-1.6,roofy+back*.11+(back*.5+1.6)*.22),V(L+1.5,.16,.16),V(0,yaw,0))
            for _,sgn in {-.4,.4} do line("metal",at_o(back+.3,wall)+f*(sgn*L),at_o(back*.4,roofy+back*.2)+f*(sgn*L),.4) end
        end
        if hover then
            put("box",neon,at_o(depth*.5,floor-.75),V(L*.8,.15,depth*.7),V(0,yaw,0))
            for _,sgn in {-.3,.3} do put("sphere",neon,at_o(depth*.5,floor-1.6)+f*(sgn*L),V(4,2,4)) end
        else
            for _,sgn in {-.38,0,.38} do
                for _,x in {depth*.25,depth*.8} do
                    local c=at_o(x,floor)+f*(sgn*L)
                    line("shell",V(c.x,g-2,c.z),c,1.2)
                end
            end
        end
        -- No lamp: local lights popped in close up (Joep, 10 December 2026).
        return true
    end
    for i=0,count-1 do
        local d0=(i+R(.15,.85))/count*length
        local side=random()<.5 and -1 or 1
        local kind=integer(0,2)
        for attempt=0,5 do
            local d=d0+attempt*70
            -- Keep clear of the start/finish venue.
            local m=d%length
            if m<760 or m>length-480 then continue end
            if try(d,attempt%2==0 and side or -side,kind) then break end
        end
    end
end
-- Reserve a few separated sights before scattering trees, rocks and buildings.
-- All motion stays inside each reservation. No random draws from the biome stream.
local function sights(ctx)
    if ctx.biome=="cell" then return end
    for i=0,11 do
        if ctx.biome~="desert" and i%2==0 then continue end
        for attempt=0,5 do
            local n=sample((i+.25+attempt*.08)/12)
            local o=vector.normalize(V(n.r.x,0,n.r.z))*((i+attempt)%2==0 and 1 or -1)
            local f=V(o.z,0,-o.x)
            local yaw=math.atan2(o.x,o.z)
            local p=n.p+o*(n.w+96+attempt*13)
            local g=ground(p.x,p.z)
            if ctx.biome=="city" then
                local c=p+U*(78+14*(i%4))
                if not free(c,V(54,27,54)) then continue end
                venue(c,V(54,27,54))
                -- One shared mesh per livery. Local +X is the bow.
                moving("airship",i%4==1 and "linerRed" or "linerBlue",c,V(1,1,1),V(0,yaw,0),"drift",i,.21,4.5)
            elseif ctx.biome=="forest" then
                local bottom=math.max(g,ctx.water)
                local h=math.clamp(n.p.y-bottom+36,54,220)
                if bottom>n.p.y+18 or not clear(V(p.x,bottom+h*.5,p.z),V(69,h*.5+24,69)) then continue end
                p=V(p.x,bottom,p.z)
                venue(p+U*h*.5,V(69,h*.5+24,69))
                local rot=V(0,yaw,0)
                -- Overlapping rock shelves break the silhouette above and below the lip.
                for j=-2,2 do
                    local edge=math.abs(j)==2
                    local q=p+f*(j*16)+o*(edge and 0 or 18)
                    local top=h+(edge and 12+4*math.sin(i+j) or 0)
                    local layers=math.ceil(top/28)
                    for k=0,layers do
                        local a=i*3+k*5+j
                        local ledge=q+U*(k*top/layers-9)+o*(4*math.cos(a))
                        put("rock2","moss",ledge,V(38+6*math.cos(a),57,43),V(0,a,0))
                    end
                    put("fern","fern",q+U*(top+13),V(22,16,22),rot,false)
                end
                for j=-3,3 do
                    local q=p+f*(j*5)-o*(9+math.cos(j))
                    local width=7+math.sin(j+i)
                    put("rod",j%3==0 and "foam" or "cascade",q+U*(h*.5+2),V(width,h+6,width),rot,false)
                    put("sphere","cascade",q+U*(h+3)+o*6,V(9,8,20),rot,false)
                    -- Clumps that slide down in the strand's own water, so they only swell it.
                    moving("spark",j%3==0 and "foam" or "cascade",q+U*h-o*3.0,V(2,13,2),rot,"cascade",j*23,36+j,h)
                    put("sphere","foam",q,V(15,9,21),Z,false)
                end
            elseif ctx.biome=="desert" then
                p=V(p.x,g,p.z)
                if i%3~=2 then
                    local flat=true
                    for k=0,11 do
                        local a=k*TAU/12
                        if math.abs(ground(p.x+34*math.cos(a),p.z+34*math.sin(a))-g)>6 then flat=false end
                    end
                    if not flat then continue end
                end
                if not clear(p+U*28,V(64,49,64)) then continue end
                venue(p+U*28,V(64,49,64))
                if i%3==0 then
                    for j=-3,3 do
                        local c=p+f*(j*10)
                        local height=32-j*j*1.6
                        if j<3 then line("ivory",c+U*height,c+f*10+U*(32-(j+1)^2*1.6),5) end
                        put("sphere","ivory",c+U*height,V(7,7,7))
                        for _,side in {-1,1} do
                            local last=c+U*height
                            for a=1,6 do
                                local t=a*.32
                                local q=c+o*(side*height*.65*math.sin(t))+U*height*math.cos(t)
                                line("ivory",last,q,4-a*.39)
                                last=q
                            end
                        end
                    end
                    local head=p+f*41+U*12
                    local rot=V(0,yaw,0)
                    put("sphere","ivory",head,V(19,22,25),rot)
                    put("sphere","ivory",head+f*9-U*4,V(19,10,14),rot)
                    for _,side in {-1,1} do
                        put("sphere","metal",head+o*side*11+U*2,V(8,9,4),rot)
                        for tooth=1,4 do
                            local tip=head+f*(5+tooth*3)+o*side*4-U*7
                            line("ivory",tip,tip-U*(tooth+1),1.6)
                        end
                    end
                elseif i%3==1 then
                    put("octagon","sandstone",p-U*9,V(83,20,83))
                    for j=0,6 do
                        local a=j*TAU/7
                        local q=p+V(math.sin(a),0,math.cos(a))*26
                        local cloth=j%2==0 and "silk_blue" or "silk_coral"
                        for _,side in {-1,1} do
                            put("box",cloth,q+V(math.cos(a),0,-math.sin(a))*side*3+U*4,V(9,.5,14),V(0,a,-side*.8))
                        end
                        line("metal",q,q+U*11,.28)
                        put("spark","shell",q+U*11,V(1,1,1))
                    end
                else
                    for j=1,36 do
                        moving("spark","dust",p,V(4,2.4,4),Z,"vortex",j*2.39,3,68)
                    end
                end
            else
                local c=p+U*14
                if g>c.y-19 or not clear(c,V(43,38,43)) then continue end
                local foot=V(c.x,g,c.z)
                if not clear((foot+c)*.5,V(8,(c.y-g)*.5,8)) then continue end
                venue(c,V(43,38,43))
                line("metal",foot,c,10)
                put("observatory","shell",c,V(1,1,1),V(0,yaw,0))
                put("octagon","deck",foot,V(15,3,15))
                put("octagon","shell",foot+U*2,V(12,1,12))
                local dish=c+U*23+f*12
                line("shell",c+U*11+f*12,dish,1.5)
                put("sphere","shell",dish,V(16,3,16),V(-.7,yaw,0))
                line("metal",dish,dish-o*5+U*6,.6)
                put("spark","charge",dish-o*5+U*6,V(2,2,2))
                line("shell",c+U*18,c+U*32,1)
                put("spark","beacon",c+U*32,V(3,3,3))
            end
            break
        end
    end
end

return {build=function(ctx)
    if ctx.biome=="city" or ctx.biome=="forest" or ctx.biome=="desert" or ctx.biome=="cell" or ctx.biome=="ocean" then
        SKIN.shell="shell_"..ctx.biome;SKIN.deck="deck_"..ctx.biome
    end
    -- The venue is high graphics only (ctx.venue), like Growing Guns' stadium.
    if ctx.venue then start_venue(ctx) end
    if ctx.venue then elite_spots(ctx) end
    if ctx.venue then sights(ctx) end
    if ctx.biome=="city" then city(ctx)
    elseif ctx.biome=="forest" then forest(ctx)
    elseif ctx.biome=="cell" then cell(ctx)
    else dry(ctx,ctx.biome=="ocean") end
end}

