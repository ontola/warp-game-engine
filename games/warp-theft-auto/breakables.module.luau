-- Street props that a car (or a blast) knocks flying, on the engine's shared
-- `props` module (physics::knockdown, also behind Sideways' hay bales). The
-- engine tests every fleet car against the props each tick, throws what it
-- reaches, takes the momentum off the car, tumbles the props and lands them
-- on a face. This module names the kinds, registers the entities and adds
-- what the game wants on top: sounds, splinters and fruit, a hydrant's water
-- column, dents for heavy hits, pad rumble, and props coming back where they
-- stood once nobody is near. Cars never collide with these entities
-- themselves: they are not in the fleet's "city" collision snapshot.
local sidewalk = require("sidewalk")
local models = require("vehicles")
local breakables = {}
local v = vector.create
local UP = v(0,1,0)
local RESPAWN = 70     -- seconds before a knocked prop may return
local CLEAR = 45       -- ... and only when no player is this close to it

-- half: half extents in the model's frame (y up); mass in kg; give: how
-- much momentum a prop takes from the car before it lets go (N s), on top
-- of what it carries away; sound: material voice; bits: fragment bursts.
local WOOD, CARD, PLASTIC, METAL = "wood", "card", "plastic", "metal"
breakables.kinds = {
	cone={half=v(.19,.35,.19), mass=3.5, sound=PLASTIC, lift=.45, pointed=true},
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

function breakables.new()
	local s = {count=0, geysers={}, homes={}, items={}}
	breakables.current = s
	world.warm("cube",{color="#cfe6ee",emissive=.04,roughness=.1})
	for name,kind in breakables.kinds do
		props.kind(name,{half=kind.half,mass=kind.mass,give=kind.give or 0,lift=kind.lift,tall=kind.tall or false,pointed=kind.pointed or false})
		for _,b in kind.bits or {} do world.warm(b[3] or "cube",{color=b[1]}) end
	end
	return s
end

-- Register a prop that was just spawned at its foot point.
function breakables.add(s, kindName, id, pos, yaw, solid)
	assert(breakables.kinds[kindName], kindName)
	props.add(id,kindName)
	s.count += 1
	s.homes[id] = pos
	table.insert(s.items,{id=id, name=kindName, pos=pos, yaw=yaw})
end

local function bits(kind, at, speed)
	for _,b in kind.bits or {} do
		fx.burst(at,{color=b[1],shape=b[3] or "cube",count=b[2],speed=2+speed*.35,life=1.4,
			size=if b[3] then .08 else .07,gravity=9.81})
	end
end

-- What the game adds to a knock: sound, fragments, water, dents, rumble.
local function react(s, fleet, hit)
	local kind = breakables.kinds[hit.kind]
	sound.play("prop_"..kind.sound,{at=hit.point,db=-6+math.clamp(hit.strength,0,1)*6})
	bits(kind,hit.point,hit.speed)
	if kind.geyser then
		table.insert(s.geysers,{pos=s.homes[hit.id] or hit.point,untilT=game.time()+14,next=0})
		sound.play("hydrant_burst",{at=hit.point,db=-4})
	elseif kind.water then
		fx.burst(hit.point+UP*.3,{color="#cfe6ee",emissive=.04,count=22,speed=4,life=.9,size=.09,gravity=9.81})
	end
	if not hit.car or not fleet then return end
	local car = fleet.byNative and fleet.byNative[hit.car]
	if not car then
		for _,c in fleet.vehicles do if c.native==hit.car then car=c break end end
	end
	if not car then return end
	local loss = vector.magnitude(hit.impulse)
	if (kind.give or 0)>=400 then
		models.hit(car,models.closestPoint(car,hit.point) or hit.point,math.clamp(loss/9000,.04,.28))
	end
	if car.owner then
		players.rumble(car.owner,math.clamp(.25+(kind.give or 0)/2600+kind.mass/80,.2,1),.12+math.clamp((kind.give or 0)/6000,0,.25))
	end
end

-- Push every standing prop within reach of a blast away from it.
function breakables.blast(s, pos, radius)
	s = s or breakables.current
	if not s then return end
	for _,hit in props.blast(pos,radius) do react(s,nil,hit) end
end

local function floor(x, z) return sidewalk.at(x,z) end
local STEP = {floor=floor, walls="city"}

function breakables.tick(s, fleet, dt)
	if not s then return end
	for _,hit in props.step(dt,STEP) do react(s,fleet,hit) end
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
			fx.burst(g.pos+UP*(.4+height*(k+(now*7.31+k*.37)%1)/3),{color="#cfe6ee",emissive=.04,count=3,
				speed=1.2+left,life=.8,size=.11*(.6+left*.6),gravity=9.81,stretch=.03})
		end
	end
	-- Put props back a few at a time, out of everyone's sight.
	if game.tick()%30==0 then
		local eyes = {}
		for _,p in fleet.players do if p.pos then table.insert(eyes,p.pos) end end
		props.restore_away(eyes,RESPAWN,CLEAR,12)
	end
end

function breakables.count(s)
	return props.count()
end

return breakables
