-- Street props that a car (or a blast) knocks flying. Every registered prop
-- keeps its own entity: a hit makes it non-solid and throws it with the car's
-- velocity, it tumbles, bounces off the pavement and walls and comes to rest
-- on a face. A heavy prop (hydrant, bollard, meter, bench) costs the car
-- momentum and a dent; a hydrant leaves a water column behind. Props come
-- back where they stood once nobody is near. Cars never collide with these
-- entities themselves: they are not in the fleet's "city" collision snapshot.
local util = require("kit/util")
local sidewalk = require("sidewalk")
local models = require("vehicles")
local breakables = {}
local v = vector.create
local UP, DOWN = v(0,1,0), v(0,-1,0)
local CITY = {tag="city"}
local CELL = 8
local FLYING = 40      -- props simulated at once; the oldest lands when full
local RESPAWN = 70     -- seconds before a knocked prop may return
local CLEAR = 45       -- ... and only when no player is this close to it
local CAR_HALF = v(1.01,.65,2.22)
local CAR_MASS = 1300

-- half: half extents in the model's frame (y up); mass in kg; give: how
-- much momentum a prop takes from the car before it lets go (N s), on top
-- of what it carries away; sound: material voice; bits: fragment bursts.
local WOOD, CARD, PLASTIC, METAL, FRUIT = "wood", "card", "plastic", "metal", "fruit"
breakables.kinds = {
	cone={half=v(.19,.35,.19), mass=3.5, sound=PLASTIC, lift=.45},
	barrier={half=v(.62,.52,.34), mass=14, sound=WOOD, bits={{"#c41614",6},{"#e8e8e2",6}}, lift=.35},
	["jersey-red"]={half=v(.62,.40,.23), mass=40, give=180, sound=PLASTIC, water=true, lift=.25},
	["jersey-white"]={half=v(.62,.40,.23), mass=40, give=180, sound=PLASTIC, water=true, lift=.25},
	box={half=v(.25,.18,.20), mass=4, sound=CARD, bits={{"#8a5c32",8}}, lift=.55},
	crate={half=v(.30,.15,.20), mass=5, sound=WOOD, bits={{"#7a5634",10}}, lift=.5},
	["crate-oranges"]={half=v(.30,.18,.20), mass=14, sound=WOOD, bits={{"#7a5634",8},{"#e0701a",16,"sphere"}}, lift=.5},
	["crate-apples"]={half=v(.30,.18,.20), mass=13, sound=WOOD, bits={{"#7a5634",8},{"#a8201a",16,"sphere"}}, lift=.5},
	wheelie={half=v(.32,.52,.40), mass=18, sound=PLASTIC, bits={{"#3b3d36",6},{"#6e6a5c",5}}, lift=.4},
	["cafe-table"]={half=v(.31,.38,.31), mass=16, sound=METAL, lift=.4},
	["cafe-chair"]={half=v(.21,.44,.24), mass=5, sound=METAL, lift=.55},
	bin={half=v(.37,.49,.37), mass=30, give=120, sound=METAL, bits={{"#3b3d36",8},{"#dfe2dc",6}}, lift=.35},
	newsbox={half=v(.26,.55,.24), mass=35, give=150, sound=METAL, bits={{"#e8e6dc",10}}, lift=.3},
	bench={half=v(.92,.47,.30), mass=55, give=600, sound=WOOD, bits={{"#5a3a20",8}}, lift=.25},
	meter={half=v(.14,.75,.14), mass=25, give=900, sound=METAL, lift=.2, tall=true},
	stop={half=v(.36,1.25,.06), mass=12, give=500, sound=METAL, lift=.2, tall=true},
	bollard={half=v(.10,.45,.10), mass=30, give=1400, sound=METAL, lift=.15},
	hydrant={half=v(.22,.40,.22), mass=80, give=2600, sound=METAL, lift=.15, geyser=true},
}

breakables.current = nil

local function cell(x, z) return math.floor(x/CELL)*4096+math.floor(z/CELL) end

function breakables.new()
	local s = {items={}, grid={}, flying={}, geysers={}}
	breakables.current = s
	world.warm("cube",{color="#cfe6ee",emissive=.04,roughness=.1})
	for _,kind in breakables.kinds do
		for _,b in kind.bits or {} do world.warm(b[3] or "cube",{color=b[1]}) end
	end
	world.warm("cube",{color="#d9d4c4"})
	return s
end

-- Register a prop that was just spawned. `pos` is its foot point.
function breakables.add(s, kindName, id, pos, yaw, solid)
	local kind = assert(breakables.kinds[kindName], kindName)
	local item = {id=id, kind=kind, name=kindName, home=pos, yaw=yaw or 0, solid=solid~=false,
		pos=pos, rot=v(0,yaw or 0,0), standing=true}
	table.insert(s.items,item)
	local key = cell(pos.x,pos.z)
	local list = s.grid[key]
	if not list then list={}; s.grid[key]=list end
	table.insert(list,item)
	return item
end

-- Spawn and register in one call (for scattered props that need nothing else).
function breakables.spawn(s, kindName, model, pos, yaw, solid)
	local id = world.spawn(model,{pos=pos,rot=v(0,yaw,0),solid=solid~=false,tag="street-"..kindName})
	return breakables.add(s,kindName,id,pos,yaw,solid)
end

local function supportHeight(item)
	local half = item.kind.half
	local rx, rz = item.rot.x, item.rot.z
	local cx = math.abs(math.cos(rx))
	return cx*(math.abs(math.sin(rz))*half.x+math.abs(math.cos(rz))*half.y)+math.abs(math.sin(rx))*half.z
end

-- Model origins are foot points, so the entity turns about its base: the
-- foot sits this far below the ground when the box's centre rests on it.
local function footY(item)
	return supportHeight(item)-math.cos(item.rot.x)*math.cos(item.rot.z)*item.kind.half.y
end

local function bits(item, at, speed)
	for _,b in item.kind.bits or {} do
		fx.burst(at,{color=b[1],shape=b[3] or "cube",count=b[2],speed=2+speed*.35,life=1.4,
			size=if b[3] then .08 else .07,gravity=9.81})
	end
end

-- Throw a standing prop. vel: its new world velocity; at: contact point.
local function knock(s, item, vel, at, strength)
	item.standing = false
	item.brokenAt = game.time()
	item.vel = vel
	item.life, item.nextProbe, item.rest, item.settle = 0, 0, nil, nil
	-- Tumble about the horizontal axis across the throw, faster for a
	-- light prop; a tall pole topples more than it spins.
	local flat = util.flat(vel)
	local speed = vector.magnitude(flat)
	local across = if speed>.1 then v(flat.z,0,-flat.x)/speed else v(1,0,0)
	local spin = math.min(16,(2+speed*1.1)*(if item.kind.tall then .45 else 1)*math.clamp(30/item.kind.mass,.35,1.6))
	local twist = ((item.id*7)%11-5)*.35
	item.spin = v(across.x*spin, twist, across.z*spin)
	-- Lift the base so the first frame does not start inside the pavement.
	item.pos = item.pos + UP*.02
	world.set(item.id,{solid=false})
	if #s.flying>=FLYING then
		local old = table.remove(s.flying,1)
		old.rest = true
	end
	table.insert(s.flying,item)
	local m = item.kind.sound
	sound.play("prop_"..m,{at=at,db=-6+math.clamp(strength,0,1)*6})
	bits(item,at,speed)
	if item.kind.geyser then
		table.insert(s.geysers,{pos=item.home,untilT=game.time()+14,next=0})
		sound.play("hydrant_burst",{at=item.home,db=-4})
	elseif item.kind.water then
		fx.burst(at+UP*.3,{color="#cfe6ee",emissive=.04,count=22,speed=4,life=.9,size=.09,gravity=9.81})
	end
end

-- Test every moving car's chassis against the props in the cells it covers.
local function carHits(s, fleet, dt)
	for _,car in fleet.vehicles do
		if car.kind~="car" or not car.prevPos then continue end
		local vel = (car.pos-car.prevPos)/dt
		local speed = vector.magnitude(util.flat(vel))
		if speed<1.2 then continue end
		local right, forward = util.right(car.yaw), util.forward(car.yaw)
		local x0, x1 = math.floor((car.pos.x-3.4)/CELL), math.floor((car.pos.x+3.4)/CELL)
		local z0, z1 = math.floor((car.pos.z-3.4)/CELL), math.floor((car.pos.z+3.4)/CELL)
		for cx=x0,x1 do
			for cz=z0,z1 do
				local list = s.grid[cx*4096+cz]
				if not list then continue end
				for _,item in list do
					if not item.standing then continue end
					local d = item.pos-car.pos
					if d.y>1.5 or d.y< -2.5 then continue end
					local r = math.max(item.kind.half.x,item.kind.half.z)*.8
					local lx, lz = vector.dot(d,right), vector.dot(d,forward)
					if math.abs(lx)>CAR_HALF.x+r or math.abs(lz)>CAR_HALF.z+r then continue end
					local kind = item.kind
					-- Momentum exchange along the car's velocity: the prop leaves a
					-- little faster than the bumper, pushed out to the side it was on.
					local share = CAR_MASS/(CAR_MASS+kind.mass)
					local dir = vel/math.max(speed,.01)
					local side = right*(math.clamp(lx/(CAR_HALF.x+r),-1,1)*speed*.35)
					local throw = util.flat(vel)*(1.25*share)+side+UP*(1.2+speed*kind.lift)
					local at = item.pos+UP*math.min(kind.half.y,.6)
					local strength = math.clamp(speed/18,0,1)
					knock(s,item,throw,at,strength)
					if car.native then
						local loss = kind.mass*speed*1.25*share+(kind.give or 0)*math.clamp(speed/10,.3,1)
						local point = models.closestPoint(car,at) or at
						vehicles.impulse_at(car.native,-dir*loss,point)
						if (kind.give or 0)>=400 then
							models.hit(car,point,math.clamp(loss/9000,.04,.28))
						end
					end
					if car.owner then
						players.rumble(car.owner,math.clamp(.25+(kind.give or 0)/2600+kind.mass/80,.2,1),.12+math.clamp((kind.give or 0)/6000,0,.25))
					end
				end
			end
		end
	end
end

-- Push every standing prop within reach of a blast away from it.
function breakables.blast(s, pos, radius)
	s = s or breakables.current
	if not s then return end
	local reach = radius*2.2+2
	local n = math.ceil(reach/CELL)
	local cx0, cz0 = math.floor(pos.x/CELL), math.floor(pos.z/CELL)
	for cx=cx0-n,cx0+n do
		for cz=cz0-n,cz0+n do
			for _,item in s.grid[cx*4096+cz] or {} do
				if not item.standing then continue end
				local d = item.pos+UP*.4-pos
				local dist = vector.magnitude(d)
				if dist>reach then continue end
				local power = (1-dist/reach)*math.clamp(140/(item.kind.mass+(item.kind.give or 0)/40),3,24)
				local away = if dist>.05 then d/dist else UP
				knock(s,item,util.flat(away)*power+UP*(3+power*.6),item.pos+UP*.4,1-dist/reach)
			end
		end
	end
end

local function integrate(item, dt)
	if item.settle then
		local follow = math.min(1,9*dt)
		local x = item.rot.x+util.angle_diff(item.rot.x,item.settle.x)*follow
		local z = item.rot.z+util.angle_diff(item.rot.z,item.settle.z)*follow
		item.rot = v(x,item.rot.y,z)
		item.pos = v(item.pos.x,item.floor+footY(item),item.pos.z)
		item.rest = math.abs(util.angle_diff(x,item.settle.x))+math.abs(util.angle_diff(z,item.settle.z))<.02
		world.set(item.id,{pos=item.pos,rot=item.rot})
		return
	end
	item.vel += DOWN*(9.81*dt)
	-- Ground comes from the pavement model; walls and kerb-side solids from
	-- one ray along the next 0.12 s of flight.
	if item.life>=item.nextProbe then
		local horizon = .12
		local ahead = item.pos+UP*.4
		local arc = item.vel*horizon
		local wall = world.raycast(ahead,arc,vector.magnitude(arc)+.25,CITY)
		item.wall = if wall and math.abs(wall.normal.y)<.65 then wall else nil
		item.nextProbe = item.life+horizon
	end
	item.floor = sidewalk.at(item.pos.x,item.pos.z)
	item.rot += item.spin*dt
	local nextPos = item.pos+item.vel*dt
	local wall = item.wall
	if wall and vector.dot(item.vel,wall.normal)<0 then
		local depth = .3-vector.dot(nextPos+UP*.4-wall.point,wall.normal)
		if depth>0 then
			nextPos += wall.normal*depth
			item.vel = (item.vel-wall.normal*(1.4*vector.dot(item.vel,wall.normal)))*.6
			item.spin *= .6
			item.wall, item.nextProbe = nil, 0
		end
	end
	local lowest = item.floor+footY(item)
	if nextPos.y<lowest and item.vel.y<0 then
		nextPos = v(nextPos.x,lowest,nextPos.z)
		local drag = if item.kind.mass<10 then .7 else .55
		item.vel = v(item.vel.x*drag,-item.vel.y*.28,item.vel.z*drag)
		item.spin *= drag
		if vector.magnitude(item.vel)<.7 then
			-- Rest on the nearest face: upright, on a side or end.
			local q = math.pi*.5
			item.settle = v(math.round(item.rot.x/q)*q,0,math.round(item.rot.z/q)*q)
		end
	end
	item.pos = nextPos
	world.set(item.id,{pos=nextPos,rot=item.rot})
end

local function nearAnyPlayer(fleet, pos)
	for _,p in fleet.players do
		if p.pos and vector.magnitude(util.flat(p.pos-pos))<CLEAR then return true end
	end
	return false
end

function breakables.tick(s, fleet, dt)
	if not s then return end
	carHits(s,fleet,dt)
	for i=#s.flying,1,-1 do
		local item = s.flying[i]
		item.life += dt
		if item.rest or item.life>12 or item.pos.y< -8 then
			table.remove(s.flying,i)
		else integrate(item,dt) end
	end
	-- A broken hydrant: a column of spray that thins out over 14 s.
	local now = game.time()
	for i=#s.geysers,1,-1 do
		local g = s.geysers[i]
		if now>=g.untilT then table.remove(s.geysers,i); continue end
		if now<g.next then continue end
		g.next = now+.05
		local left = (g.untilT-now)/14
		local height = 1+5*left
		for k=0,2 do
			fx.burst(g.pos+UP*(.4+height*(k+random.float())/3),{color="#cfe6ee",emissive=.04,count=3,
				speed=1.2+left,life=.8,size=.11*(.6+left*.6),gravity=9.81,stretch=.03})
		end
	end
	-- Put props back a few at a time, out of everyone's sight.
	if game.tick()%30==0 then
		local returned = 0
		for _,item in s.items do
			if item.standing or not item.brokenAt or now-item.brokenAt<RESPAWN then continue end
			if nearAnyPlayer(fleet,item.home) or nearAnyPlayer(fleet,item.pos) then continue end
			item.standing, item.brokenAt, item.rest, item.settle = true, nil, nil, nil
			item.pos, item.rot = item.home, v(0,item.yaw,0)
			world.set(item.id,{pos=item.home,rot=item.rot,solid=item.solid})
			local at = table.find(s.flying,item)
			if at then table.remove(s.flying,at) end
			returned += 1
			if returned>=12 then break end
		end
	end
end

function breakables.count(s)
	local standing = 0
	for _,item in s.items do if item.standing then standing += 1 end end
	return #s.items, standing
end

return breakables
