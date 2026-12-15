local ui = require("kit/ui")
local city = require("world")
local lift = require("lift")
local dispatch = require("dispatch")
local opening = require("opening")
local cinematic = require("cinematic")
local success = require("objective_success")
local sidearm = require("sidearm")
local optics = require("apache_hud")
local wheel = require("weapon_wheel")
local catalog = require("vehicle_catalog")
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

local function minimap(fleet, id, goal, x, y, size, intro)
    local layout=geography.layout()
    if mappedLayout~=layout then prepareMap(layout) end
    local me = fleet.players[id]
    -- Keep the city overview around downtown. On the west approach the centre
    -- follows each player continuously and opens up to show more of the route.
    local t = math.clamp((-me.pos.x-55)/180,0,1)
    local follow = t*t*(3-2*t)
    local radius = city.BOUND+12+follow*67
    if me.mode=="fly" then radius+=math.clamp(me.pos.y*.45,0,80) end
    if intro and goal then
        local delta = goal.pos-me.pos
        radius=math.clamp(math.max(math.abs(delta.x),math.abs(delta.z))*1.36,42,radius)
        follow=1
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
        if not car.owner and onMap(car.pos) then
            local heli = car.kind=="helicopter"
            dot(car.pos.x,car.pos.z,if heli then size*.046 else size*.025,if heli then aqua else muted)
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
    dot(me.pos.x,me.pos.z,d+2,panel)
    dot(me.pos.x,me.pos.z,d,"#ffffff")
    local nose = radius*.065
    dot(me.pos.x-math.sin(me.yaw)*nose,me.pos.z-math.cos(me.yaw)*nose,d*.52,"#ffffff")
end
local venue = {office = "Office lobby", hotel = "Hotel lobby", warehouse = "Freight warehouse"}
local verbs = {recover = "Take marked car ", drive = "Drive to ", fly = "Land at ", walk = "Meet on foot at "}
local function drawStories(menu, titles, x, y, w, h, s)
	local panelW = math.min(w * .9, 345*s)
	local lh = 30*s
	local panelH = (112+30*#titles)*s
	local left, top = x+(w-panelW)/2, y+(h-panelH)/2
	hud.box(left,top,panelW,panelH,"#11232af8")
	text("STORIES",left+14*s,top+9*s,20*s,gold)
	for i, title in titles do
		local py = top + (18+i*30)*s
		if menu.choice == i then hud.box(left+6*s,py-2*s,panelW-12*s,lh,"#355454") end
		text(title,left+16*s,py,18*s,ink)
	end
	text(menu.message or "Ã¢â€ â€˜ Ã¢â€ â€œ / D-pad   Choose     Space / A   Play",
		left+14*s,top+panelH-47*s,14*s,if menu.message then gold else muted)
	text("R / X   Close",left+14*s,top+panelH-25*s,14*s,muted)
end

local function objective(story, left, top, width, s)
	local headline = if story.status=="active" then story.title .. "   " .. story.step .. "/" .. story.total else story.title
	if story.raceTime then headline ..= string.format("   %d:%04.1f", math.floor(story.raceTime / 60), story.raceTime % 60) end
	local info = if story.status=="complete" then "Mission complete" elseif story.status=="failed" then "Mission failed Ã‚Â· " .. (story.objective or "") else story.objective or ""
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
	local title=if goal.kind=="ship" then "SHIP" else "CLUBHOUSE"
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
local function instructions(id)
	local function label(key,gamepad,both)
		return (hud.key and hud.key(id,key)) or (if players.get(id).seat then gamepad else both)
	end
	return label("Y","Y","Y / F"),label("A","A","A / Space"),
		label("move","Left stick","Stick / WASD"),label("B","B","B / Backspace")
end

local function focusedPanel(seat,c,x,y,w,h,intro)
	local f=seat.finger
	if f.blend<.47 then return end
	local _,go,move,cancel=instructions(seat.id)
	local n=f.hover
	local mark=if n==nil then "Point to a button" elseif n==0 then "G    Lobby" elseif n==c.top then "R    Roof"
		else string.format("%02d    %s",n,c.names[n])
	if f.pressed then mark="Confirmed     /     "..mark
	elseif f.reject and f.reject>0 and n==c.level then mark="Already here"
	elseif n==c.level then mark=mark.."    /    Here" end
	local goal=""
	if intro and intro.status=="active" and not f.pressed then
		if intro.step<=3 and n~=13 then goal="13   Private lounge"
		elseif (intro.step==4 or intro.pickup and intro.pickup.roof) and n~=c.top then goal="R   Roof" end
	end
	local legend=move.."   Point       "..go.."   Press       "..cancel.."   Back"
	local function strip(label,top,size,ink)
		local scale=math.min(1,(w-14)/math.max(1,hud.measure(label,size)))
		local font=size*scale
		local width=hud.measure(label,font)
		hud.box(x+(w-width)/2-font*.63,top,width+font*1.26,font*1.60,panel,font*.27)
		text(label,x+(w-width)/2,top+font*.18,font,ink)
	end
	local font=math.min(h*.043,w*.055)
	strip(if goal=="" then mark else mark.."      |      Target   "..goal,y+h*.016,font,if f.pressed then gold else aqua)
	strip(legend,y+h*.914,font,ink)
end

local function cabinPrompt(seat,c,x,y,w,h,s)
	local activate,go,move=instructions(seat.id)
	local button=activate
	local title="Use lift panel"
	local help=move.."   Point     "..go.."   Press"
	if seat.quick and c.choice~=c.level then
		button=go
		title=if c.choice==c.top then "Go to roof" elseif c.choice==0 then "Go to lobby" else "Go to floor "..c.choice
		help=activate.."   Confirm"
	end
	if c.dest then
		button=tostring(c.display)
		title=if c.dest==c.top then "To the roof" elseif c.dest==0 then "To the lobby" else "To floor "..c.dest
		help=if c.level then "Stand clear of the doors" else "Doors open on arrival"
	elseif seat.arrived and not seat.panel then
		title="Walk out or use panel"
	end
	local function measure(scale)
		return math.max(hud.measure(help,17*scale)+34*scale,
			hud.measure(button,21*scale)+hud.measure(title,24*scale)+58*scale)
	end
	s=math.min(s*1.17,s*(w*.88)/measure(s))
	local bw=hud.measure(button,21*s)+22*s
	local width=measure(s)
	local left,top=x+(w-width)/2,y+h*.762-36*s
	hud.box(left,top,width,76*s,"#0a1a21f5",8*s)
	local bx=x+(w-bw-hud.measure(title,24*s)-12*s)/2
	hud.box(bx,top+7*s,bw,32*s,gold,6*s)
	text(button,bx+11*s,top+9*s,21*s,"#14212a")
	text(title,bx+bw+12*s,top+7*s,24*s,ink)
	text(help,x+(w-hud.measure(help,17*s))/2,top+46*s,17*s,aqua)
end

function instruments.draw(cityState, fleet, clock, job, player, story, menu, titles, weapon)
	local id = player.id
	local seat = fleet.players[id]
	if not seat then return end
	local intro = if not story then job.intro else nil
	local goal = if story then (if story.target then {pos=story.target} else nil) elseif job.pause == 0 then dispatch.stop(job,fleet,seat) else nil
	local x,y,w,h = ui.area(id)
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
	-- Fit labels to the individual viewport, including vertically stacked splits.
	if seat.inLift and seat.finger then
		focusedPanel(seat,cityState.towers[seat.inLift].car,x,y,w,h,intro)
		return
	end
	local s = math.max(.49, math.min(h / 610, w / 810, 1.7))
	local margin = 15*s
	local left, top = x + margin, y + margin
	local width = math.min(w*0.61, 318*s)
	if seat.weaponWheelOpen and menu.owner~=id then
		wheel.draw(seat,x,y,w,h,s)
		success.draw(story or job,left,top,width,s)
		return
	end
	local objectiveBottom=top+63*s
	local free=intro and intro.status=="complete" and intro.elapsed>=5
	if free then
		objectiveBottom=top
	elseif story or intro then
		width=math.min(w*.61,420*s)
		objectiveBottom=top+objective(story or opening.caption(intro,seat,goal),left,top,width,s)
	else
		hud.box(left,top,width,63*s,panel)
		hud.box(left,top,3*s,63*s,gold)
		text(if job.pause > 0 then "DELIVERY COMPLETE" else string.upper(dispatch.title(job)) .. "   " .. job.leg .. "/3",left+12*s,top+7*s,15*s,gold)
		text(if job.pause > 0 then "+$750  |  Crew $" .. job.cash else verbs[goal.kind] .. goal.name,left+12*s,top+29*s,19*s,ink)
	end
	objectiveBottom += success.draw(story or job,left,objectiveBottom,width,s)
	local hour = math.floor(clock.hour)
	local label = string.format("%02d:%02d", hour, math.floor(clock.hour % 1 * 60))
	local towerId,level = lift.location(cityState,seat)
	local hint,controls = lift.hint(cityState,seat)
	local district
	if towerId then
		local tower = cityState.towers[towerId]
		local floor = if level==0 then "Lobby" elseif level>#tower.rooms then "Roof" else string.format("%02d",level)
		district = tower.name.."  /  "..floor
	elseif seat.building then district=venue[cityState.buildings[seat.building].kind]
	else district=city.district(seat.pos.x,seat.pos.z) end
	local dw = hud.measure(district,19*s)
	local tt = x+w-margin
	hud.box(tt-math.max(dw+22*s,99*s),top,math.max(dw+22*s,99*s),61*s,panel)
	text(label,tt-65*s,top+6*s,18*s,aqua)
	text(district,tt-dw-10*s,top+30*s,19*s,ink)
	if seat.health and seat.health<100 then
		local hp=math.ceil(seat.health)
		hud.box(tt-99*s,top+63*s,99*s,27*s,panel)
		hud.box(tt-99*s,top+87*s,.99*s*hp,3*s,if hp<35 then "#ff7963" else aqua)
		text("HP  "..hp,tt-89*s,top+65*s,15*s,ink)
	end
	local size = 117*s
	local mx,my = left,y+h-size-margin
	minimap(fleet,id,goal,mx,my,size,intro)
	local mapCaption = if goal then tostring(math.floor(vector.magnitude(seat.pos-goal.pos)+.5)).." m" else ""
	hud.box(mx,my-19*s,size,18*s,panel)
	text("N",mx+4*s,my-19*s,15*s,muted)
	text(mapCaption,mx+size-hud.measure(mapCaption,15*s)-3*s,my-19*s,15*s,gold)
	local action
	local mode
	if seat.mode == "walk" then
		mode = "ON FOOT"
		local model = seat.nearbyModel and catalog.models[seat.nearbyModel]
		action = if seat.nearby then "F / Y   Take " .. (if seat.nearbyPassenger then "passenger seat" elseif model then model.name elseif seat.nearby == "car" then "car" elseif seat.nearbyGunner then "Apache gunner seat" else "Apache pilot seat") elseif seat.doorway then "Walk through the doorway" else "WASD / stick   Move"
		if seat.climb then
			local kind=seat.climb.kind
			mode=if kind=="hang" then "HANGING" elseif kind=="vault" then "VAULT" else "CLIMB"
			action=if kind=="hang" then "Space / A   Pull up      Move away   Drop" else "Grabbing the edge"
			if kind=="vault" then action="Clearing obstacle" elseif kind=="pull" then action="Pulling up" end
		elseif seat.inAir then mode,action="AIRBORNE","Move toward a ledge to grab it"
		elseif seat.boardPose then mode,action="ON FOOT","Getting out"
		elseif hint then mode,action = hint,controls or "Walk to the lift"
		elseif seat.doorway and cityState.buildings[seat.doorway].lift then action = "Meridian Tower   /   Lift inside"
		elseif not seat.nearby and not seat.doorway then action="WASD / stick   Move     Space / A   Jump" end
	elseif seat.mode=="ride" then
		mode=string.format("PASSENGER   %d km/h",math.floor(math.abs(seat.speed)*3.6+.5))
		action=if math.abs(seat.speed)<=2 then "F / Y   Exit" else "Mouse / right stick   Look around"
	else
		mode = if seat.mode == "drive" then string.format("%d km/h", math.floor(math.abs(seat.speed)*3.6+.5)) else string.format("%d m ALT", math.floor(seat.pos.y+.5))
		action = if seat.mode == "fly" then "Space / A   Rise     Shift / RB   Lower" else "W / RT   Gas     S / LT   Brake"
		if seat.mode == "drive" and math.abs(seat.speed) < 2 then action = "W / RT   Gas     F / Y   Exit" end
		local car=if seat.mode=="drive" and seat.vehicle then fleet.vehicles[seat.vehicle] else nil
		if car then
			local model = catalog.models[car.modelId or "sedan"]
			if model then mode = model.name .. "   " .. mode end
			if car.assists==false then mode=mode.."   TCS OFF" end
			action=action.."     Up / D-pad up   TCS "..(if car.assists==false then "on" else "off")
		end
	end
	if seat.flightRole then
		local car=fleet.vehicles[seat.vehicle]
		local gunner=seat.flightRole=="gunner"
		mode=if gunner then "APACHE  /  30 MM CANNON" else string.format("APACHE  /  PILOT   %d m",math.floor(seat.pos.y+.5))
		action=if gunner then "Mouse / RS   Aim     RMB / LT   Zoom" else "WASD / LS   Lift, yaw     Arrows / RS   Tilt"
		if car.grounded and math.abs(car.speed)<2 then
			action=if gunner then "RMB / LT   Zoom     F / Y   Exit" else "W / LS up   Lift     F / Y   Exit"
		end
		if menu.owner~=id and weapon then
			optics.draw(seat,car,id,x,y,w,h,s,left+width,objectiveBottom)
			if gunner then hitmark(weapon,id,x,y,w,h,s) else reticle(weapon,seat,id,x,y,w,h,s) end
		end
	end
	local armed = seat.mode == "walk" and not hint and not seat.impact and not seat.traversing and weapon ~= nil
	local gunHint = if seat.flightRole=="pilot" then "LMB / RT   Rockets" elseif seat.flightRole=="gunner" then "LMB / RT   Fire" else "RMB / LT   Aim     LMB / RT   Fire"
	if armed then
		mode = string.upper(wheel.name(seat))
		if weapon.ammo~=nil and weapon.magazine then
			mode ..= string.format("   %d / %d",weapon.ammo,weapon.magazine)
		end
		if (weapon.reloadRemaining or 0)>0 then
			gunHint=string.format("Reloading   %.1f s",weapon.reloadRemaining)
		end
	end
	if armed and menu.owner~=id then reticle(weapon,seat,id,x,y,w,h,s) end
	if not seat.inLift then text("R / X   Stories",mx+2*s,my-39*s,14*s,ink) end
	if armed then text("Hold Q / LB   Weapons",mx+2*s,my-57*s,14*s,ink) end
	local gunHintVisible=armed or seat.flightRole~=nil
	if seat.wave and (not intro or intro.status=="complete") then
		local stage=cityState.buildings[seat.wave].damage
		gunHint="Hold Tab / Back   Gnocchi Wave   "..stage.."/4"
	end
	local aw = math.max(hud.measure(action,16*s), hud.measure(mode,23*s), if gunHintVisible then hud.measure(gunHint,15*s) else 0) + 24*s
	local height = (if gunHintVisible then 80 else 58)*s
	local ax, ay = tt-aw, y+h-margin-height
	hud.box(ax,ay,aw,height,panel)
	text(mode,ax+12*s,ay+3*s,23*s,if hint then gold else ink)
	text(action,ax+12*s,ay+34*s,16*s,if hint then ink else muted)
	if gunHintVisible then text(gunHint,ax+12*s,ay+55*s,15*s,muted) end
	if seat.inLift then cabinPrompt(seat,cityState.towers[seat.inLift].car,x,y,w,h,s) end
	if intro and goal and (goal.kind=="ship" or goal.kind=="club") and menu.owner~=id and seat.mode=="fly" then
		flightGuide(seat,goal,intro.flight,x,y,w,h,s,objectiveBottom)
	end
	if menu.owner==id then drawStories(menu,titles,x,y,w,h,s) end
end

return instruments
