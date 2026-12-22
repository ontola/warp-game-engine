-- One bank alarm for the whole shift. The getaway wagon drives the same
-- physical streets as the patrol car, even when nobody has it in view.
local util = require("kit/util")
local crowd = require("kit/crowd")
local mobility = require("mobility")
local models = require("vehicles")
local heist = require("heist")
local step = require("world").STEP
local v = vector.create
local pursuit = {}
local CITY = {tag="city"}
local TRACK_SECONDS = 5

-- Right-hand lanes. The first run heads north from the bank on Exchange.
-- Stay on the ring around Old Town. Air response shadows the eastern docks.
local function circuit(air)
	local left, right = if air then 2*step else 0, if air then 3*step else 2*step
	local north, south = if air then -2*step else -step, if air then 2*step else 3*step
	local lane = 1.8
	local nw, ne = v(left+lane,0,north+lane),v(right-lane,0,north+lane)
	local sw, se = v(left+lane,0,south-lane),v(right-lane,0,south-lane)
	return if air then {se,sw,nw,ne} else {nw,ne,se,sw}
end

-- On replay a parked car or a previous pursuer can be at the bank.
local function startLane(fleet, path)
	for i,goal in path do
		local from = path[(i-2)%4+1]
		local dir = vector.normalize(goal-from)
		local length = vector.magnitude(goal-from)
		for _,distance in {32,42,20,58,78,94} do
			if distance>=length-5.4 then continue end
			local pos = goal-dir*distance
			local free = true
			for _,other in fleet.vehicles do
				if vector.magnitude(pos-other.pos)<6 then free=false; break end
			end
			if not free then continue end
			for _,seat in fleet.players do
				if vector.magnitude(pos-seat.pos)<4 then free=false; break end
			end
			if free then return pos,util.yaw_to(dir),i end
		end
	end
end

local function drive(car)
	local d = car.escape
	local speed = math.abs(car.speed)
	if not d.running or d.stop then
		return {brake=if speed>1 then 1 else 0,handbrake=1}
	end
	local goal = d.path[d.leg]
	local delta = util.flat(goal-car.pos)
	local incoming = goal-d.path[(d.leg-2)%4+1]
	if vector.magnitude(delta)<5.4 or vector.dot(delta,incoming)<=0 then
		d.leg = d.leg%4+1
		delta = util.flat(d.path[d.leg]-car.pos)
	end
	local turn = util.angle_diff(util.yaw_to(delta),car.yaw)
	-- Ease off before a right turn and avoid accelerating across the curb.
	local target = math.min(d.pace,6+math.max(0,vector.magnitude(delta)-8)*.48)
	if math.abs(turn)>.48 then target=math.min(target,6) end
	return {
		throttle=math.clamp((target-speed)*.32,0,.92),
		brake=math.clamp((speed-target)*.38,0,1),
		steer=math.clamp(-turn*1.7,-1,1),
	}
end

local function launch(chase,fleet)
	local path = circuit(chase.airOnly)
	local pos,yaw,leg = startLane(fleet,path)
	if not pos then return end
	local car = mobility.add_car(fleet,pos,yaw,"vermilion","wagon")
	car.escape = {path=path,leg=leg,pace=if chase.airOnly then 16 else 13}
	car.auto = drive
	local feet,facing = models.seat(car,-1)
	-- The same person occupies the seat and receives hits. Do not mark this
	-- car as ordinary traffic, which would let officers hail it mid-pursuit.
	local key = tostring(car.index)
	local driver = fleet.drivers:person(key,{name="Getaway driver",pos=feet,yaw=facing,
		look=if chase.airOnly then 1 else 0,deferWalker=true},crowd.new("ravioli"))
	if driver then
		driver.trafficCar=car.index
		fleet.drivers:ride(key,car,"driver")
	else
		car.storyDriver=-1
	end
	chase.target,chase.pos,chase.suspect = car.index,pos,driver
end

function pursuit.start(fleet,airOnly)
	local chase = {airOnly=airOnly==true,progress=0,tracking=false,air=false,
		pos=if airOnly then v(3*step-1.8,0,2*step-1.8-32) else v(1.8,0,-step+33.8)}
	launch(chase,fleet)
	return chase
end

function pursuit.stop(chase,fleet)
	if not chase then return end
	heist.stop(chase,fleet)
	if chase.suspect then
		fleet.drivers:remove(tostring(chase.target))
		chase.suspect=nil
	elseif chase.driver then
		-- A live reload can inherit the old display-only driver.
		humans.remove(chase.driver)
		chase.driver=nil
	end
	local car = fleet.vehicles[chase.target]
	if car and car.escape then
		car.auto,car.escape,car.storyDriver = nil,nil,nil
		mobility.release_car(fleet,car)
	end
	chase.target=nil
end

-- A second couch player can take over at any bend, but two players on
-- the same bumper cannot double the clock. Break sight briefly to turn.
local function contact(chase,fleet)
	local officer,air,score = nil,false,math.huge
	local deployed = false
	for id,seat in fleet.players do
		if seat.bot or seat.respawnIn then continue end
		local flying = seat.mode=="fly" and seat.flightRole~="gunner"
		local altitude = seat.pos.y-chase.pos.y
		if flying then
			if altitude<3 then continue end
		elseif seat.mode~="drive" or chase.airOnly then continue end
		deployed = true
		if flying and altitude>95 then continue end
		local d = util.flat_distance(seat.pos,chase.pos)/(if flying then 42 else 22)
		if d>1 or d>score or (d==score and officer and id>officer) then continue end
		local ray = chase.pos-seat.pos
		if vector.magnitude(ray)>.01 and world.raycast(seat.pos+v(0,1,0),ray,vector.magnitude(ray),CITY) then continue end
		officer,air,score = id,flying,d
	end
	return deployed,officer,air
end

function pursuit.tick(chase,fleet,dt)
	heist.tick(chase,fleet,dt)
	if chase.caught then return "caught" end
	if not chase.target then launch(chase,fleet) end
	local car = fleet.vehicles[chase.target]
	if not car or not car.escape then return "waiting" end
	chase.pos = car.pos
	if car.wrecked or (chase.suspect and chase.suspect.dead) then
		-- An uncredited crash must not leave the officers tracking a wreck.
		chase.caught,chase.defeated=true,"GETAWAY STOPPED"
		return "caught"
	end
	if chase.driver then
		local feet,yaw = models.seat(car,-1)
		humans.set(chase.driver,{pos=feet,yaw=yaw,pose="sit",visible=not car.wrecked})
	end
	local d = car.escape
	car.auto=drive
	if d.stop then
		if math.abs(car.speed)<1.2 then
			chase.caught=true
			return "caught"
		end
		return "chasing"
	end
	local deployed,officer,air = contact(chase,fleet)
	chase.deployed=deployed
	if deployed then d.running=true end
	chase.tracking = officer~=nil
	if officer then
		chase.officer,chase.air,chase.grace = officer,air,1.2
		chase.progress = math.min(1,chase.progress+dt/TRACK_SECONDS)
		if chase.progress>=1 then d.stop=true end
	elseif (chase.grace or 0)>0 then
		chase.grace-=dt
	else
		chase.progress = math.max(0,chase.progress-dt*.12)
	end
	return if deployed then "chasing" else "waiting"
end

return pursuit
