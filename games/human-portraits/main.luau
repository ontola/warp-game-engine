-- Use the same camera and light for every adult, irrespective of height.
local v = vector.create
local function place_actor(id,x,z,yaw)
	humans.set(id,{pos=v(x,0,z),yaw=yaw,visible=true,pose="idle"})
	return humans.head(id)
end

local function place_subject(i,x,z,yaw)
	return place_actor(state.actors[i],x,z,yaw)
end

local function show(cut)
	local i=state.choice
	for j,id in state.actors do
		-- Reintroduce the subjects on a cut so the change of marks
		-- doesn't register as a stride between the two cameras.
		if cut or (state.view==4 and j~=3) or (state.view==3 and j>4) or (state.view<3 and j~=i) then
			humans.set(id,{visible=false})
		end
	end
	if state.view~=4 then humans.set(state.strong,{visible=false}) end
	if state.view==4 then
		place_subject(3,-.48,0,state.yaw)
		place_actor(state.strong,.48,0,state.yaw)
		camera.set(1,{pos=v(0,.96,4.35),target=v(0,.85,0),fov=26})
	elseif state.view==3 then
		for j=1,math.min(4,#state.actors) do place_subject(j,(j-2.5)*.92,0,state.yaw) end
		camera.set(1,{pos=v(0,1.05,5.1),target=v(0,.98,0),fov=26})
	else
		local head=place_subject(i,0,0,state.yaw)
		if state.view==2 then
			camera.set(1,{pos=v(0,1.14,4.7),target=v(0,head.y*.56,0),fov=27})
		else
			camera.set(1,{pos=head+v(0,-.015,1.38),target=head+v(0,-.10,0),fov=23})
		end
	end
	if cut then camera.cut(1) end
end

local function init()
	world.clear()
	state.actors={}
	state.choice,state.yaw,state.view=1,.24,1
	local function box(pos,size,color)
		world.spawn("cube",{pos=pos,size=size,color=color,solid=false})
	end
	box(v(0,-.1,0),v(36,.2,28),"#a6947c")
	box(v(0,3,-4),v(36,8,.2),"#3b5560")
	box(v(-3.55,3,-3.82),v(4.3,8,.18),"#ae704b")
	box(v(3.55,3,-3.82),v(4.3,8,.18),"#233b49")
	light.set({sun=v(.71,.48,.74),sun_lux=62000,sky_lux=24500,exposure=13.95})
	post.set({bloom=.045,saturation=1.03})
	for _,pool in {"studio","senior","round","tall","sample","sample","sample","sample","sample","sample","sample","sample"} do
		local id=humans.spawn(pool,{pos=v(0,0,0),yaw=0})
		if id then table.insert(state.actors,id) end
	end
	state.strong=humans.spawn("strong",{pos=v(0,0,0),yaw=0})
	show(true)
end

local function tick(dt,input)
	local pad=input[1]
	if not pad then return end
	local p=pad.pressed
	local next=if p.right then 1 elseif p.left then -1 else 0
	if next~=0 then
		state.choice=(state.choice-1+next)%#state.actors+1
		if state.view>=3 then state.view=1 end
	end
	if p.south then state.view=state.view%4+1 end
	if p.north then state.yaw=.24 end
	if p.west then state.clean=not state.clean end
	state.yaw+=pad.move_x*dt*1.65+(pad.look_x or 0)
	if not state.capture then show(next~=0 or p.south) end
end

local function draw()
	if state.clean or state.capture then return end
	local w,h=hud.size()
	local k=math.min(w/1120,h/700)
	local n=state.choice
	local name=if state.view==4 then "Same weight" elseif state.view==3 then "Lineup" elseif n<=4 then "Study" else "Sample"
	local no=if state.view==4 then "91 kg   /   More muscle on right" elseif state.view==3 then "01 – 04" else string.format("%02d",if n<=4 then n else n-4)
	hud.text("WARP   /   HUMANS",30*k,30*k,{size=15*k,color="#fbd692"})
	hud.text(name.."   "..no,28*k,52*k,{size=30*k,color="#fffaf0"})
	hud.text("←  →   Select      A / Space   View      Stick / WASD   Turn      X / R   Hide UI",30*k,h-46*k,{size=15*k,color="#fffaf0"})
end
return {init=init,tick=tick,draw=draw,place_subject=place_subject}
