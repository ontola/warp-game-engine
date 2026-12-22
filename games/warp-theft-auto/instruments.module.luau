local ui = require("kit/ui")
local city = require("world")
local lift = require("lift")
local dispatch = require("dispatch")
local opening = require("opening")
local cinematic = require("cinematic")
local donutShop = require("donut_shop")
local success = require("objective_success")
local sidearm = require("sidearm")
local optics = require("apache_hud")
local wheel = require("weapon_wheel")
local interactions = require("interaction_hint")
local instruments = {}
local ink, muted, panel = "#fff6df", "#b9cbd0", "#101e26ec"
local gold, aqua = "#ffd360", "#6bdfd0"

local function text(label, x, y, size, color)
	hud.text(label, x, y, {size = size, color = color or ink})
end

-- Rasterize the cape's actual coastline and road curves once into narrow columns.
-- The HUD draws rectangles; each seat only visits the columns inside its map.
local geography = require("west-cape")
local columnWidth = 12
local capeWest, mappedLayout
local mapColumns = {}
local parks = {{-84,84},{84,-84}}

local function prepareMap(cape)
    capeWest=cape.coast[1][1]
    mapColumns={}
    local coastIndex = 1
    local east = cape.coast[#cape.coast][1]
    for left=capeWest,east-1,columnWidth do
        local right = math.min(left+columnWidth,east)
        local mid = (left+right)*.5
        while cape.coast[coastIndex+1][1]<mid do coastIndex+=1 end
        local a,b = cape.coast[coastIndex],cape.coast[coastIndex+1]
        local t = (mid-a[1])/(b[1]-a[1])
        local col = {{a[2]+(b[2]-a[2])*t, a[3]+(b[3]-a[3])*t, "#47574a"}}
        for _,g in cape.groves do
            local r = (mid-g[1])/g[3]
            if math.abs(r)<1 then
                local span = g[4]*math.sqrt(1-r*r)
                table.insert(col,{g[2]-span,g[2]+span,"#234938"})
            end
        end
        local roadSpans = {}
        for route,road in cape.roads do
            for i=2,#road do
                local p,q = road[i-1],road[i]
                if math.min(p[1],q[1])<right and math.max(p[1],q[1])>=left then
                    local z0,z1 = p[2],q[2]
                    local dx = q[1]-p[1]
                    if dx~=0 then
                        z0 = p[2]+(q[2]-p[2])*math.clamp((left-p[1])/dx,0,1)
                        z1 = p[2]+(q[2]-p[2])*math.clamp((right-p[1])/dx,0,1)
                    end
                    local gravel = route==3
                    local width = .5*(if gravel then cape.widths.gravel else cape.widths.asphalt)
                    local color = if gravel then "#d1a16e" else "#bdba9a"
                    table.insert(roadSpans,{math.min(z0,z1)-width,math.max(z0,z1)+width,color})
                end
            end
        end
        table.sort(roadSpans,function(a,b) return a[1]<b[1] end)
        local merged
        for _,span in roadSpans do
            if merged and merged[3]==span[3] and merged[2]>=span[1] then
                merged[2]=math.max(merged[2],span[2])
            else
                merged=span
                table.insert(col,merged)
            end
        end
        table.insert(mapColumns,col)
    end
    mappedLayout=cape
end

local patrol=require("duty_hud")
local function minimap(fleet, id, goal, x, y, size, intro, job)
    local layout=geography.layout()
    if mappedLayout~=layout then prepareMap(layout) end
    local me = fleet.players[id]
    local unit=fleet.internalAffairs
    local patrolCar=unit and fleet.vehicles[unit.index]
    local pursuer=patrolCar and (unit.pos or patrolCar.pos)
    -- Keep the city overview around downtown. On the west approach the centre
    -- follows each player continuously and opens up to show more of the route.
    local t = math.clamp((-me.pos.x-55)/180,0,1)
    local follow = t*t*(3-2*t)
    local radius = city.BOUND+12+follow*67
    if me.mode=="fly" then radius+=math.clamp(me.pos.y*.45,0,80) end
    if job.wanted==id and pursuer then
        -- Separate the two markers at street distances. Keep enough road
        -- ahead to plan a turn while driving.
        local delta=pursuer-me.pos
        radius=math.clamp(math.max(math.abs(delta.x),math.abs(delta.z))*1.45,
            if me.mode=="walk" then 34 else 88,radius)
        follow=1
    elseif intro and goal then
        local delta = goal.pos-me.pos
        radius=math.clamp(math.max(math.abs(delta.x),math.abs(delta.z))*1.36,42,radius)
        follow=1
    elseif me.atStation and not goal then
        radius,follow=76,1
    end
    local inside = radius*.86
    local cx = math.clamp(me.pos.x*follow,me.pos.x-inside,me.pos.x+inside)
    local cz = math.clamp(me.pos.z*follow,me.pos.z-inside,me.pos.z+inside)
    local left,top = cx-radius,cz-radius
    local right,bottom = cx+radius,cz+radius
    local zoom = size/(2*radius)
    local function rect(x0,z0,x1,z1,color)
        local l,r = math.max(x0,left),math.min(x1,right)
        local u,d = math.max(z0,top),math.min(z1,bottom)
        if r>l and d>u then hud.box(x+(l-left)*zoom,y+(u-top)*zoom,(r-l)*zoom,(d-u)*zoom,color) end
    end
    local function dot(wx,wz,width,color)
        local half = width/(2*zoom)
        rect(wx-half,wz-half,wx+half,wz+half,color)
    end
    hud.box(x-2,y-2,size+4,size+4,"#adc2bca0")
    hud.box(x,y,size,size,"#1c3944")

    for i=math.max(1,math.floor((left-capeWest)/columnWidth)+1),math.min(#mapColumns,math.ceil((right-capeWest)/columnWidth)) do
        local edge = capeWest+(i-1)*columnWidth
        for _,span in mapColumns[i] do
            rect(edge,span[1],math.min(edge+columnWidth,-city.BOUND),span[2],span[3])
        end
    end
    local bound = city.BOUND
    if right > -bound and left < bound and bottom > -bound and top < bound then
        rect(-bound,-bound,bound,bound,"#283f40")
        for _,park in parks do rect(park[1]-18.5,park[2]-18.5,park[1]+18.5,park[2]+18.5,"#466349") end
        local edge = math.max(.6,size*.0065)/zoom
        for n=-3,3 do
            local p = n*city.STEP
            rect(p-edge,-bound,p+edge,bound,"#738c8b")
            rect(-bound,p-edge,bound,p+edge,"#738c8b")
        end
        local t = fleet.layout.oldTown
        if t and left<106 and right>6 and bottom>62 and top<162 then
            rect(6,62,106,162,"#8a7057")
            if t.strokes then
                local points={}
                for _,segment in t.strokes do
                    for i,p in segment do
                        points[i*2-1]=x+math.clamp((p.x-left)*zoom,0,size)
                        points[i*2]=y+math.clamp((p.z-top)*zoom,0,size)
                    end
                    if points[1]~=points[5] and points[2]~=points[6] then hud.polygon(points,"#dfbc81") end
                end
            end
            for _,lot in t.houses do
                local b=city.groundRoom(fleet.layout,lot.id)
                if b.damage<4 then rect(lot.x-lot.w/2,lot.z-lot.d/2,lot.x+lot.w/2,lot.z+lot.d/2,"#cf7954") end
            end
            rect(52,108,60,116,"#ffdf99")
        end
    end
    if intro and intro.step<=5 then
        local b=fleet.layout.buildings[fleet.layout.towers[1].rooms[0]]
        rect(b.x-b.w/2,b.z-b.d/2,b.x+b.w/2,b.z+b.d/2,"#456869")
        rect(b.x-2,b.door.z-1,b.x+2,b.door.z+1,"#fff6df")
    end
    local function onMap(p)
        return p.x>=left and p.x<=right and p.z>=top and p.z<=bottom
    end
    for _,car in fleet.vehicles do
        if not car.owner and car~=patrolCar and onMap(car.pos) then
            local heli = car.kind=="helicopter"
            dot(car.pos.x,car.pos.z,if heli then size*.046 else size*.025,if heli then aqua else muted)
        end
    end
    if job.shift and not (job.wanted or job.review) then
        if job.call and onMap(job.call.pos) then
            dot(job.call.pos.x,job.call.pos.z,size*.052,"#ff7789")
        end
        for _,c in job.reports or {} do
            if c.active and not (c.dead or c.bookedUntil or c.building or c.impact) and onMap(c.pos) then
                dot(c.pos.x,c.pos.z,size*.031,"#ff7789")
            end
        end
    end
    for pid,seat in fleet.players do
        if pid~=id and onMap(seat.pos) then dot(seat.pos.x,seat.pos.z,size*.055,"#ec8a87") end
    end
    if goal then
        local p = goal.pos
        if onMap(p) then
            if intro then
                local pulse = .115+.025*math.sin(5*game.time())
                dot(p.x,p.z,size*pulse,"#ffd36090")
            end
            dot(p.x,p.z,size*.077,gold)
            dot(p.x,p.z,size*.033,panel)
        else
            -- Intersect the direction FROM this seat with the inset map edge.
            local dx,dz = p.x-me.pos.x,p.z-me.pos.z
            local inset = radius*.075
            local kx = if dx==0 then math.huge else ((if dx>0 then right-inset else left+inset)-me.pos.x)/dx
            local kz = if dz==0 then math.huge else ((if dz>0 then bottom-inset else top+inset)-me.pos.z)/dz
            local k = math.max(0,math.min(kx,kz))
            local tx,tz = me.pos.x+k*dx,me.pos.z+k*dz
            local back = radius*.066/math.sqrt(dx*dx+dz*dz)
            dot(tx,tz,size*.043,gold)
            dot(tx-back*dx-back*dz*.44,tz-back*dz+back*dx*.44,size*.031,gold)
            dot(tx-back*dx+back*dz*.44,tz-back*dz-back*dx*.44,size*.031,gold)
        end
    end
    if intro and intro.flight and intro.flight.rivals and goal and (goal.kind=="ship" or goal.kind=="club") then
        for _,p in intro.flight.rivals do
            dot(p.x,p.z,size*.048,panel)
            dot(p.x,p.z,size*.031,"#ff5a6c")
        end
    end
    local d = size*.053
    local hq=fleet.layout.station
    if hq and onMap(hq.door) then
        local bx,by=x+(hq.door.x-left)*zoom,y+(hq.door.z-top)*zoom
        hud.circle(bx,by,d*1.14,"#166fba")
        text("P",bx-d*.48,by-d*1.04,d*1.74,ink)
    end
    if pursuer and onMap(pursuer) then
        dot(pursuer.x,pursuer.z,d*1.35,panel)
        dot(pursuer.x,pursuer.z,d,if math.floor(game.time()*4)%2==0 then "#49adff" else "#ff3955")
    end
    dot(me.pos.x,me.pos.z,d+2,panel)
    dot(me.pos.x,me.pos.z,d,"#ffffff")
    local nose = radius*.065
    dot(me.pos.x-math.sin(me.yaw)*nose,me.pos.z-math.cos(me.yaw)*nose,d*.52,"#ffffff")
end
local verbs = {recover = "Take marked car ", drive = "Drive to ", fly = "Land at ", walk = "Meet on foot at "}
-- Close-up of the nine pinned slips. Only the reader's view changes.
local descriptions={
	"Alarm on Exchange Avenue. Follow the red wagon until the crew pulls over.",
	"Take the Apache. Keep the dock crew in sight.",
	"Arrest two wanted suspects and write one parking ticket.",
	"Take the next radio call. Even movie piracy gets a response.",
	"Give Mara a ride to the ferry before it sails.",
	"Borrow the department's sports car. Bring it back in one piece.",
	"Take the Kestrel through the gravel gates at Mariner Ridge.",
	"Visit Biscotti on floor 13. Play along with the cat.",
	"A car, a helicopter and a handoff. A quiet day at the docks.",
}
local papers={"#ffdfa1","#bde3ed","#feeac4","#ffb5af","#cbe7c6","#f5d490","#e8e4ba","#f7c8b7","#c1dfdd"}
local function drawStories(menu, titles, x, y, w, h, s)
	local left,top=x+w*.5-289*s,y+h*.5-200*s
	local dark="#182739"
	hud.box(left-6*s,top-6*s,590*s,412*s,"#30241d",8*s)
	hud.box(left,top,578*s,400*s,"#916345",5*s)
	hud.box(left,top,578*s,45*s,dark)
	text("PORT MERIDIAN    /    CASE FILES",left+17*s,top+9*s,21*s,ink)
	text("PMPD",left+513*s,top+10*s,19*s,gold)
	for i,title in titles do
		local px=left+(16+184*((i-1)%3))*s
		local py=top+(57+77*math.floor((i-1)/3))*s
		local chosen=menu.choice==i
		hud.box(px+3*s,py+4*s,173*s,66*s,"#382218a0")
		if chosen then hud.box(px-4*s,py-4*s,181*s,74*s,"#ffdc59",3*s) end
		hud.box(px,py,173*s,66*s,if chosen then dark else papers[i])
		text(string.format("PM / %02d",i),px+10*s,py+7*s,13*s,if chosen then gold else "#584d45")
		hud.circle(px+88*s,py+7*s,4*s,if chosen then gold else "#ac3a34")
		local f=math.min(19*s,19*s*154*s/math.max(1,hud.measure(title,19*s)))
		text(title,px+10*s,py+32*s,f,if chosen then ink else dark)
	end
	hud.box(left,top+292*s,578*s,108*s,dark)
	hud.text(menu.message or descriptions[menu.choice],left+16*s,top+316*s,{color=ink,size=19*s,width=546*s})
end

local function objective(story, left, top, width, s)
	local headline = if story.status=="active" then story.title .. "   " .. story.step .. "/" .. story.total else story.title
	if story.raceTime then headline ..= string.format("   %d:%04.1f", math.floor(story.raceTime / 60), story.raceTime % 60) end
	local info = if story.status=="complete" then "Mission complete" elseif story.status=="failed" then "Mission failed   /   " .. (story.objective or "") else story.objective or ""
	local lines, line = {}, ""
	for word in string.gmatch(info, "%S+") do
		local nextLine = if line=="" then word else line .. " " .. word
		if line~="" and hud.measure(nextLine, 17*s) > width-22*s then
			table.insert(lines,line)
			line = word
		else line = nextLine end
	end
	table.insert(lines,line)
	local height = (36+#lines*20+(if story.progress then 22 else 0))*s
	hud.box(left,top,width,height,panel)
	hud.box(left,top,3*s,height,gold)
	hud.text(string.upper(headline),left+11*s,top+6*s,{size=15*s,color=gold,width=width-22*s})
	for i, part in lines do text(part,left+11*s,top+(8+i*20)*s,17*s,ink) end
	if story.progress then
		local progress=story.progress
		local count=math.clamp(progress.count,0,progress.total)
		local label=string.format("%s   %d/%d",progress.label,count,progress.total)
		local start=left+22*s+hud.measure(label,15*s)
		local span=left+width-12*s-start
		text(label,left+11*s,top+height-24*s,15*s,aqua)
		if span>0 then
			hud.box(start,top+height-18*s,span,5*s,"#395962")
			if count>0 then hud.box(start,top+height-18*s,span*count/progress.total,5*s,aqua) end
		end
	end
	return height
end

-- A projected destination for each view. When it drops behind the player,
-- keep a turn cue at the edge instead of taking their flight camera away.
local function flightGuide(seat,goal,wave,x,y,w,h,s,below)
	local id=seat.id
	local px,py=hud.project(goal.pos+vector.create(0,8,0),id)
	local distance=math.floor(vector.magnitude(seat.pos-goal.pos)+.5)
	local title=if goal.kind=="station" then "POLICE" elseif goal.kind=="pursuit" then "GETAWAY" elseif goal.kind=="heli" then "APACHE" elseif goal.kind=="ship" then "SHIP" else "CLUBHOUSE"
	local label=title.."   "..distance.." m"
	local size=math.min(16*s,w*.033)
	local width=hud.measure(label,size)+size*1.6
	local cx,cy=x+w*.5,y+h*.5
	local margin=math.min(w*.42,width*.5+22*s)
	local top=math.min(cy-2*size,math.max(below+14*s,y+h*.19))
	local bottom=y+h*.68
	local dx,dy
	if px then
		dx,dy=px-cx,py-cy
	else
		-- Behind the camera, choose the shorter horizontal turn.
		local cam=camera.get(id)
		local forward=cam.target-cam.pos
		local delta=goal.pos-cam.pos
		dx,dy=if forward.x*delta.z-forward.z*delta.x<0 then -w else w,0
	end
	local k=math.min(1,(w*.5-margin)/math.max(.001,math.abs(dx)),
		(if dy>0 then bottom-cy else cy-top)/math.max(.001,math.abs(dy)))
	local tx,ty=cx+k*dx,cy+k*dy
	local accent=if wave.near then aqua else gold
	if k>=1 then
		ty=math.max(top,ty-size*1.8)
	else
		local len=math.max(.001,math.sqrt(dx*dx+dy*dy))
		local u,v=dx/len,dy/len
		local ax,ay=tx+u*(width*.5+6*s),ty+v*(size+4*s)
		-- Two rising rows of dots give the arrow a dark outline on water
		-- and sky and are supported on older embedded browser previews.
		for i=0,4 do
			for _,side in {-1,1} do
				local sx=ax+s*((5-2*i)*u+side*i*v)
				local sy=ay+s*((5-2*i)*v-side*i*u)
				hud.circle(sx,sy,2.4*s,panel)
				hud.circle(sx,sy,1.5*s,accent)
			end
		end
	end
	hud.box(tx-width/2,ty-size*.84,width,size*1.65,panel,4*s)
	text(label,tx-width/2+size*.8,ty-size*.55,size,accent)
end

local function hitmark(gun,id,x,y,w,h,s)
	if gun.hitPoint then
		local hx,hy=hud.project(gun.hitPoint,id)
		if hx and hx>x+14*s and hx<x+w-14*s and hy>y+14*s and hy<y+h-14*s then
			for _,dx in {-1,1} do
				for _,dy in {-1,1} do
					for k=5,9,2 do hud.box(hx+(dx*k-1)*s,hy+(dy*k-1)*s,2.5*s,2.5*s,"#ffe0bd") end
				end
			end
		end
	end
end

local function reticle(gun,seat,id,x,y,w,h,s)
	local cx,cy=x+w*.5,y+h*.5
	if gun.aiming then
		local c = if gun.onTarget then "#ff9774" else ink
		local gap = 8+36*(gun.shotFlash or 0)
		for _,d in {-1,1} do
			hud.box(cx+(d*gap-1)*s,cy-s,3*s,2*s,c)
			hud.box(cx-s,cy+(d*gap-1)*s,2*s,3*s,c)
		end
	else
		-- The exploration camera looks down toward the avatar. Project the hip
		-- shot direction into this seat's view, where the player can actually fire.
		local origin,ray=seat.mountPos,seat.mountDir
		if not origin then origin,ray=sidearm.hipRay(seat) end
		cx,cy=hud.project(origin+ray*25,id)
		if cx and cx>x+4*s and cx<x+w-4*s and cy>y+4*s and cy<y+h-4*s then
			local radius=(1.4+9*(gun.shotFlash or 0))*s
			hud.box(cx-radius-s,cy-radius-s,(radius+s)*2,(radius+s)*2,"#18202898")
			hud.box(cx-radius,cy-radius,radius*2,radius*2,ink)
		end
	end
	hitmark(gun,id,x,y,w,h,s)
end

-- Draw last in the rider's own viewport. A world-space marker alone
-- disappears when the camera is facing the doors or a second rider.
local function focusedPanel(seat,c,x,y,w,h,intro)
	local f=seat.finger
	if f.blend<.47 then return end
	local n=f.hover
	local mark=if n==nil then "Point to a button" elseif n==0 then "G    Lobby" elseif n==c.top then "R    Roof"
		else string.format("%02d    %s",n,c.names[n])
	if f.pressed then mark="Confirmed     /     "..mark
	elseif f.reject and f.reject>0 and n==c.level then mark="Already here"
	elseif n==c.level then mark=mark.."    /    Here" end
	local goal=""
	if intro and not intro.review and intro.status=="active" and not f.pressed then
		if intro.step<=3 and n~=13 then goal="13   Private lounge"
		elseif (intro.step==4 or intro.pickup and intro.pickup.roof) and n~=c.top then goal="R   Roof" end
	end
	local function strip(label,top,size,ink)
		local scale=math.min(1,(w-14)/math.max(1,hud.measure(label,size)))
		local font=size*scale
		local width=hud.measure(label,font)
		hud.box(x+(w-width)/2-font*.63,top,width+font*1.26,font*1.60,panel,font*.27)
		text(label,x+(w-width)/2,top+font*.18,font,ink)
	end
	local font=math.min(h*.043,w*.055)
	strip(if goal=="" then mark else mark.."      |      Target   "..goal,y+h*.016,font,if f.pressed then gold else aqua)
end

-- Case details are available on pause, leaving the world clear during play.
function instruments.caseFile(state,left,top,width,s)
	local job,story=state.job,state.story
	local p=state.fleet.players[job.review or job.wanted or 1]
	if not p then
		for _,seat in state.fleet.players do
			if not seat.bot and (not p or seat.id<p.id) then p=seat end
		end
	end
	if not p then return end
	local goal=dispatch.stop(job,state.fleet,p)
	if story then objective(story,left,top,width,s)
	elseif job.intro then objective(opening.caption(job.intro,p,goal),left,top,width,s)
	elseif job.shift then patrol.draw(job,p,goal,left,top,width,s)
	elseif goal then objective({title=dispatch.title(job),objective=verbs[goal.kind]..goal.name},left,top,width,s) end
end

function instruments.draw(cityState, fleet, job, player, story, menu, titles, weapon)
	local id = player.id
	local seat = fleet.players[id]
	if not seat then return end
	local intro = if not story then job.intro else nil
	local goal = if story then (if story.target then {pos=story.target} else nil) elseif job.pause == 0 then dispatch.stop(job,fleet,seat) else nil
	local x,y,w,h = ui.area(id)
	if menu.owner==id then
		drawStories(menu,titles,x,y,w,h,math.min(w/650,h/495,1.9))
		return
	end
	if seat.locateHQ and not job.wanted and not job.review then
		local hq=cityState.station
		goal={kind="station",name="Police station",pos=if seat.atStation then hq.pos else hq.door}
	end
	if seat.respawnIn then
		local s=math.max(.49,math.min(h/610,w/810,1.7))
		local label=string.format("BACK IN %.1f s",math.ceil(10*seat.respawnIn)/10)
		hud.box(x,y,w,h,"#101e2677")
		text(label,x+(w-hud.measure(label,26*s))/2,y+h*.63,26*s,ink)
		return
	end
	if intro and intro.scene and intro.scene.id==id then
		cinematic.draw(intro.scene,x,y,w,h)
		return
	end
	if seat.donutBreak then
		donutShop.draw(seat,x,y,w,h)
		return
	end
	-- Fit labels to the individual viewport, including vertically stacked splits.
	local s = math.max(.49, math.min(h / 610, w / 810, 1.7))
	local margin = 15*s
	local left, top = x + margin, y + margin
	local width = math.min(w*0.61, 318*s)
	local size=math.min(124*s,w*.26,h*.25)
	local mx,my=left,y+h-size-margin
	if job.custody and job.review==id then
		patrol.custody(id,job.custody,x,y,w,h,s)
		return
	end
	minimap(fleet,id,goal,mx,my,size,intro,job)
	if seat.inLift and seat.finger then
		focusedPanel(seat,cityState.towers[seat.inLift].car,x,y,w,h,intro)
		return
	end
	if job.shift and (seat.wanted or 0)>0 then patrol.stars(seat.wanted,x+w-margin,top,s) end
	if seat.weaponWheelOpen and menu.owner~=id then
		wheel.draw(seat,x,y,w,h,s)
		success.draw(story or job,left,top,width,s)
		return
	end
	local notices=success.draw(story or job,left,top,width,s)
	if seat.health and seat.health<100 then
		hud.box(mx,y+h-margin+3*s,size,3*s,panel)
		hud.box(mx,y+h-margin+3*s,size*math.max(0,seat.health)/100,3*s,if seat.health<35 then "#ff7963" else aqua)
	end
	if seat.flightRole and weapon then
		local car=fleet.vehicles[seat.vehicle]
		optics.draw(seat,car,id,x,y,w,h,s,left,top+notices)
		if not job.shift then
			local role=if seat.flightRole=="gunner" then "APACHE  /  30 MM CANNON" else "APACHE  /  PILOT"
			text(role,x+w-margin-hud.measure(role,15*s),y+h-margin-18*s,15*s,ink)
		end
		if seat.flightRole=="gunner" then hitmark(weapon,id,x,y,w,h,s) else reticle(weapon,seat,id,x,y,w,h,s) end
	elseif seat.mode=="walk" and not seat.holstered and not lift.hint(cityState,seat)
		and not seat.impact and not seat.traversing and weapon then
		reticle(weapon,seat,id,x,y,w,h,s)
	end
	interactions.draw(cityState,seat,job,menu,x,y,w,h,s)
	if seat.inLift then
		local c=cityState.towers[seat.inLift].car
		if c.dest or seat.quick then
			local label="Floor "..(c.dest or c.choice)
			text(label,x+(w-hud.measure(label,18*s))/2,y+h*.76,18*s,ink)
		end
		return
	end
	if seat.locateHQ and goal then
		flightGuide(seat,goal,{},x,y,w,h,s,top+notices)
	elseif intro and goal and (goal.kind=="ship" or goal.kind=="club") and seat.mode=="fly" then
		flightGuide(seat,goal,intro.flight,x,y,w,h,s,top+notices)
	elseif job.shift and not (job.wanted or job.review) then
		if goal and goal.kind=="pursuit" and seat.mode~="walk" then
			flightGuide(seat,goal,job.chase,x,y,w,h,s,top+notices)
		end
		patrol.report(seat,job.call,x,y,w,h,s,top+notices)
	end
	if job.shift then patrol.radio(seat,job,x,y,w,h,s) end
end

return instruments
