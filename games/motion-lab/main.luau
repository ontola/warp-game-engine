-- Warp Motion. A shared, reproducible course with manual override.
local models = require("models")
local course = require("course")
local v, pi = vector.create, math.pi
local names = {"Orb weaver", "Survey walker", "Human", "Swarm"}
local ground, walkers, rigs, actors
local function reset(i)
	local x = 48+32*i
	actors[i] = { x=x, z=if i==3 then -4 else -2.35, y=0, vy=0, yaw=0, dir=1, pause=0, manual=false, speed=0 }
	if i<3 then walkers[i] = motion.walker(if i==1 then "spider" else "robot",true) end
end

local function cameraFor(i,cut)
	local target,offset,fov
	if i==4 then
		target = if state.detail then v(-60,0.28,5) else v(-60,0,13)
		offset = if state.detail then v(0,1.35,-4) else v(0,52,54)
		fov = if state.detail then 40 else 55
	else
		local a = actors[i]
		local elevation = if i==3 then 1.03 + a.y*0.52 else a.center.y-(if i==1 then 0.06 else 0.24)
		target = v(a.x,elevation,a.z)
		offset = if i==1 then v(3.98,1.92,3.18) elseif i==2 then v(5.15,1.85,4.0) else v(4.78,0.5,-1.62)
		if state.detail then offset = v(0.01,if i==3 then 4.65 else 6.05,-0.98) end
		fov = if i==3 then 34 else 38
	end
	camera.set(1,{pos=target+offset,target=target,fov=fov})
	if cut then camera.cut(1) end
end

local function place(i)
	local a=actors[i]
	if i==3 then
		humans.set(state.runner,{pos=v(a.x,a.y,a.z),yaw=a.yaw,motion=true,grounded=a.y<=0})
		return
	end
	local pose=walkers[i](v(a.x,ground(a.x,a.z),a.z),a.yaw,ground)
	a.center=pose.center
	a.contact={}
	for j,leg in pose.legs do a.contact[j]=leg.planted end
	models.pose(rigs[i],pose)
end

local function init()
	world.clear()
	if state.runner then humans.remove(state.runner) end
	ground = course.build()
	rigs = {models.build(false),models.build(true)}
	walkers,actors = {},{}
	state.runner = humans.spawn("runner",{pos=v(144,0,-4),yaw=0})
	state.view = state.view or 1
	state.detail = false
	state.current = state.view
	for i=1,3 do reset(i) place(i) end
	cameraFor(state.view,true)
end

local function move(i,pad,dt)
	local a=actors[i]
	local x0 = 48+32*i
	local speed = if i==1 then 1.62 elseif i==2 then 1.95 else 4.1
	local dz,dx=pad.move_y,pad.move_x
	local push = math.sqrt(dx*dx+dz*dz)
	if push>0.14 then a.manual=true end
	local jump = pad.pressed.south
	local limit = if i==3 then 3.80 else 6.7
	local start = if i==3 then -4.14 else -limit
	if not a.manual then
		-- Slow down to turn at the far end. The human runs into a padded wall.
		if a.pause>0 then
			a.pause=math.max(0,a.pause-dt)
			dz=0
			if a.pause==0 then a.dir=-a.dir end
		else
			dz=a.dir
		end
		dx=if i==3 then 0 else math.cos(a.z*0.86)*0.46*dz
		if i==3 and a.dir==1 and a.z < -1.5 and a.z+speed*dt>=-1.5 then jump=true end
	elseif push<=0.14 then
		dx,dz=0,0
	end
	local desired = if dx*dx+dz*dz>0.001 then math.atan2(dx,dz) else a.yaw
	local turn = (desired-a.yaw+pi)%(2*pi)-pi
	a.yaw += math.clamp(turn,-dt*5.2,dt*5.2)
	local gain = speed*dt*math.max(0,math.cos(turn))/math.max(1,math.sqrt(dx*dx+dz*dz))
	local x = math.clamp(a.x+gain*dx,x0-1.34,x0+1.34)
	local z = math.clamp(a.z+gain*dz,start,limit)
	a.speed=math.sqrt((x-a.x)^2+(z-a.z)^2)/dt
	a.impact=math.max(0,(a.impact or 0)-dt)
	if z==limit and a.z<limit and i==3 then
		humans.hit(state.runner,v(0,0,-1))
		a.impact=0.46
	end
	if not a.manual and (z==limit or z==start) and dz*z>0 then a.pause=if i==3 then 0.61 else 0.28 end
	a.x,a.z=x,z
	if i==3 then
		local wasUp=a.y>0
		if jump and a.y==0 then a.vy=4.75 end
		a.vy -= dt*15.0
		a.y=math.max(0,a.y+a.vy*dt)
		a.landing=if wasUp and a.y==0 then 0.36 else math.max(0,(a.landing or 0)-dt)
		if a.y==0 then a.vy=0 end
	end
	place(i)
end

local function tick(dt,input)
	local pad=input[1]
	if not pad then return end
	local b=pad.pressed
	if b.right then state.view=state.view%4+1 end
	if b.left then state.view=(state.view-2)%4+1 end
	local i=state.view
	local cut=i~=state.current or b.north or b.west or (b.south and i~=3)
	if state.current~=i then state.detail=false end
	if b.north or (b.south and i~=3) then state.detail=not state.detail end
	if b.west then
		if i<4 then reset(i) end
		state.detail=false
	end
	if i<4 then move(i,pad,dt) end
	cameraFor(i,cut)
	state.current=i
end

local function draw()
	if state.clean then return end
	local w,h=hud.size()
	local i=state.view
	local a=actors[i]
	local s=math.min(w/1150,h/670)
	local function text(str,x,y,size,color)
		hud.text(str,x*s,y*s,{size=size*s,color=color or "#f7f6f1"})
	end
	local accent="#ff9451"
	hud.box(24*s,24*s,256*s,94*s,"#101a23f4",8*s)
	text("WARP   /   MOTION",43,37,13,accent)
	text(names[i],42,58,27)
	for j=1,4 do hud.box((43+55*(j-1))*s,101*s,49*s,3*s,if i==j then accent else "#49535e") end
	local label = if i==4 then "1,000   /   GPU" elseif a.manual then "MANUAL" else "AUTO"
	local detail = if i==4 then "8,000 legs" else string.format("%.2f m/s", a.speed)
	if i==3 then
		if (a.impact or 0)>0 then detail="Impact"
		elseif a.y>0 then detail="Airborne"
		elseif (a.landing or 0)>0 then detail="Landing" end
	end
	local x = w/s-187
	hud.box(x*s,24*s,163*s,94*s,"#101a23f4",8*s)
	text(label,x+16,37,13,accent)
	text(detail,x+16,58,20)
	if i<=2 then
		local n=#a.contact
		for j,planted in a.contact do
			hud.box((x+16+(j-1)*132/n)*s,95*s,(132/n-4)*s,7*s,if planted then "#86e4cb" else "#43535d",2*s)
		end
	end
	local y=h/s-68
	local help = if i==3 then "Space / A    Jump" elseif state.detail then "Space / A    Wide view" elseif i==4 then "Space / A    Close view" else "Space / A    Top view"
	hud.box(24*s,y*s, (if i==4 then 413 else 728)*s,44*s,"#101a23eb",7*s)
	text("Left / Right    Subject",42,y+12,15)
	text(help,226,y+12,15)
	if i<4 then
		text("WASD    Steer",428,y+12,15)
		text("R / X    Reset",590,y+12,15)
	end
end

return {init=init,tick=tick,draw=draw,reload=init}
