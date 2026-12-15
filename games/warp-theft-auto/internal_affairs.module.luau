-- Internal Affairs sends one tail, even in split-screen. Follow the road
-- nearest the accused and wait at the curb if they leave the street.
local util = require("kit/util")
local mobility = require("mobility")
local models = require("vehicles")
local cruiser = require("cruiser")
local step = require("world").STEP
local extent = 3*step
local v = vector.create
local affairs = {}

local function grid(x)
	return math.clamp(math.round(x/step)*step,-extent,extent)
end

local function road(pos)
	local x,z = grid(pos.x),grid(pos.z)
	if math.abs(x-pos.x)<math.abs(z-pos.z) then
		return v(x,0,math.clamp(pos.z,-extent,extent)),false
	end
	return v(math.clamp(pos.x,-extent,extent),0,z),true
end

local function clear(fleet,pos)
	if math.max(math.abs(pos.x),math.abs(pos.z))>extent then return false end
	for _,p in fleet.players do
		if util.flat_distance(p.pos,pos)<10 then return false end
	end
	for _,car in fleet.vehicles do
		if util.flat_distance(car.pos,pos)<7 then return false end
	end
	return true
end

-- Travel along one street to the target or its nearest intersection. Latch
-- the turn before entering the junction so we never cut across a city block.
local function plan(car,goal)
	local tail = car.tail
	local along = if tail.eastWest then goal.x else goal.z
	local across = if tail.eastWest then goal.z else goal.x
	if math.abs(across-tail.street)<.5 then return goal,false end
	local corner = grid(along)
	local turn = if tail.eastWest then v(corner,0,tail.street) else v(tail.street,0,corner)
	if util.flat_distance(turn,car.pos)>5.5 then return turn,true end
	tail.eastWest,tail.street = not tail.eastWest,corner
	if math.abs(corner-along)<.5 then return goal,false end
	return if tail.eastWest then v(grid(across),0,corner) else v(corner,0,grid(across)),true
end

local function drive(car)
	local tail = car.tail
	local delta = util.flat(tail.goal-car.pos)
	local gap = vector.magnitude(delta)
	local speed = math.abs(car.speed)
	local turn = util.angle_diff(util.yaw_to(delta),car.yaw)
	local pace = math.min(17,math.max(0,(tail.distance-7)*.85))
	if tail.corner then pace=math.min(pace,5+math.max(0,gap-8)*.48)
	else pace=math.min(pace,math.max(0,(gap-6)*.87)) end
	if math.abs(turn)>.5 then pace=math.min(pace,5) end
	if pace<.5 then return {brake=if speed>1 then 1 else 0,handbrake=1} end
	return {
		throttle=math.clamp((pace-speed)*.3,0,.78),
		brake=math.clamp((speed-pace)*.42,0,1),
		steer=math.clamp(-turn*1.7,-1,1),
	}
end

local function send(fleet,suspect,goal,eastWest)
	local axis = if eastWest then v(1,0,0) else v(0,0,1)
	local direction = if vector.dot(axis,util.forward(suspect.yaw or 0))<0 then -axis else axis
	for _,distance in {34,46,26,-34,-46,-26} do
		local p = goal-direction*distance
		if not clear(fleet,p) then continue end
		local car = mobility.add_car(fleet,p,util.yaw_to(goal-p),"pearl","sedan")
		car.badges=fleet.badges[2]
		car.auto = drive
		car.tail = {eastWest=eastWest,street=if eastWest then goal.z else goal.x}
		local feet,yaw = models.seat(car,-1)
		local actor = if humans.room("driver")>0 then humans.spawn("driver",{pos=feet,yaw=yaw}) else nil
		car.storyDriver = actor or -1
		fleet.internalAffairs = {index=car.index,actor=actor}
		return car
	end
end

local function recall(fleet)
	local unit = fleet.internalAffairs
	if not unit then return end
	if unit.actor then humans.remove(unit.actor) end
	local car = fleet.vehicles[unit.index]
	if car and car.tail then
		cruiser.detach(car)
		mobility.release_car(fleet,car)
	end
	fleet.internalAffairs=nil
end

function affairs.tick(fleet,id,dt)
	local suspect = fleet.players[id]
	if not suspect then recall(fleet); return end
	local goal,eastWest = road(suspect.pos)
	if util.flat_distance(suspect.pos,goal)>44 then recall(fleet); return end
	local unit = fleet.internalAffairs
	local car = unit and fleet.vehicles[unit.index]
	if not car then
		recall(fleet)
		car = send(fleet,suspect,goal,eastWest)
		if not car then return end
		unit = fleet.internalAffairs
	end
	cruiser.update(car,true)
	if unit.actor then
		local feet,yaw = models.seat(car,-1)
		humans.set(unit.actor,{pos=feet,yaw=yaw,pose="sit",visible=not car.wrecked})
	end
	local tail = car.tail
	tail.distance = util.flat_distance(car.pos,suspect.pos)
	tail.goal,tail.corner = plan(car,goal)
	-- Give other drivers and pedestrians room to cross the road.
	local heading = util.forward(car.yaw)
	local function yieldFor(pos,width)
		if math.abs(pos.y-car.pos.y)>2.5 then return end
		local delta=util.flat(pos-car.pos)
		local ahead=vector.dot(heading,delta)
		if ahead>0 and ahead<tail.distance and vector.magnitude(delta-heading*ahead)<width then
			tail.distance=ahead
		end
	end
	for _,other in fleet.vehicles do
		if other~=car then yieldFor(other.pos,2.1) end
	end
	for _,p in fleet.players do
		if p.mode=="walk" then yieldFor(p.pos,1.8) end
	end
	-- Dispatch a replacement only after the crew has left this unit behind.
	unit.lost = if util.flat_distance(car.pos,suspect.pos)>135 then (unit.lost or 0)+dt else 0
	if unit.lost>3 then recall(fleet) end
end

return affairs
