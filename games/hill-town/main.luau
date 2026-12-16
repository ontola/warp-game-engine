-- Borgo del Sole. Walk from the landing to the loggia, or toggle the
-- hillside view. The camera never moves the player's collision body.
local B=require("kit/building")
local controller=require("kit/controller")
local util=require("kit/util")
local streets=require("streets")
local houses=require("houses")
local rooms=require("rooms")
local v=vector.create
local hip=v(0,.84,0)

local function join(player)
	local feet=v(-2.2+(player.id-1)*.52,.01,18.9)
	local id=world.spawn("cube",{pos=feet+hip,size=v(.48,1.68,.48),solid=false,visible=false,tag="walker"})
	state.visitors[player.id]={feet=feet,yaw=0,facing=util.forward(0),pitch=.054,eye=feet.y+1.53,
		walk=controller.walker(id,{speed=3,accel=36,friction=36,step_height=.18})}
end

local function init()
	state.visitors={}
	state.town={homes={},partyWalls=0,open=0}
	streets.build()
	houses.build(state.town)
	rooms.prepare(state.town)
	for _,player in players.list() do join(player) end
	-- Start each view in daylight before metering the room behind a door.
	light.set({sun=v(.57,.72,.69),sun_lux=57000,sky_lux=20800,exposure=12.8,
		fog_start=45,fog_end=190,fog_density=.0015})
	light.set({exposure="auto",exposure_min=8.5,exposure_max=13.45,adapt_speed=5,exposure_bias=.38})
	post.set({saturation=1.09,bloom=.048,grain=0})
end

local function step(id,p,dt,input)
	if input.pressed and input.pressed.north then
		p.overview=not p.overview
		if not p.overview then rooms.stream(state.town,state.visitors) end
		if camera.cut then camera.cut(id) end
	end
	if p.overview then
		camera.set(id,{pos=v(20,18.9,32),target=v(-1.6,3,-2.3),fov=47,near=.2})
		return
	end
	p.yaw-=input.look_x or 0
	p.pitch=math.clamp(p.pitch+(input.look_y or 0),-1.42,1.40)
	p.walk.speed=if input.held and input.held.right_shoulder then 4.65 else 3
	p.walk:update(input,dt,p.yaw)
	p.feet=world.get(p.walk.body).pos-hip
	p.inside,p.gallery=nil,false
	for _,building in state.town.rows do
		local level,zone=B.at(building,p.feet)
		if level then
			p.inside,p.gallery=zone,level==state.town.homes[zone].deck
			break
		end
	end
	-- Smooth individual risers while the walker keeps exact foot contact.
	p.eye+=(p.feet.y+1.53-p.eye)*(1-math.exp(-13*dt))
	local eye=v(p.feet.x,p.eye,p.feet.z)
	p.facing=util.forward(p.yaw)
	local ray=p.facing*math.cos(p.pitch)+v(0,math.sin(p.pitch),0)
	camera.set(id,{pos=eye,target=eye+ray,fov=68,near=.045})
end

local function tick(dt,input)
	for id,p in state.visitors do step(id,p,dt,input[id] or {}) end
	rooms.stream(state.town,state.visitors)
end

local function leave(player)
	local p=state.visitors[player.id]
	if p then world.remove(p.walk.body); state.visitors[player.id]=nil end
end

return {init=init,tick=tick,player_joined=join,player_left=leave}
