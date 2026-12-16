-- One marked car for the crew. The same officer drives, gets out and
-- gives chase on foot. Only physical contact can start a booking.
local util = require("kit/util")
local mobility = require("mobility")
local constable = require("constable")
local corpses = require("corpses")
local audio = require("movie_sound")
local cruiser = require("cruiser")
local city = require("world")
local architecture = require("architecture")
local step = city.STEP
local extent = 3*step
local squareX,squareZ = step,2*step
local v = vector.create
local affairs = {}

local function grid(x)
	return math.clamp(math.round(x/step)*step,-extent,extent)
end

local function insideRing(pos)
	return math.abs(pos.x-squareX)<step and math.abs(pos.z-squareZ)<step
end

local function road(pos)
	local x,z = grid(pos.x),grid(pos.z)
	-- The old north-south street ends at the square. At the waterfront
	-- the only possible approach is along the southern perimeter road.
	if pos.z>=extent and x==squareX then return v(pos.x,0,extent),true,false end
	-- Meet pedestrians on the closest side of the four-block ring.
	local town = insideRing(pos)
	if town then
		x = if pos.x<squareX then squareX-step else squareX+step
		z = if pos.z<squareZ then squareZ-step else squareZ+step
	end
	if math.abs(x-pos.x)<math.abs(z-pos.z) then
		return v(x,0,math.clamp(pos.z,-extent,extent)),false,town
	end
	return v(math.clamp(pos.x,-extent,extent),0,z),true,town
end

-- Only the two streets through the former central junction are severed.
local function crossesTown(eastWest,street,from,to)
	if street~=(if eastWest then squareZ else squareX) then return false end
	local middle = if eastWest then squareX else squareZ
	return math.min(from,to)<middle+step-6 and math.max(from,to)>middle-step+6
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
	-- Recheck the outgoing street as well as the incoming one. If it
	-- ends at the square, stay on the ring as far as its next corner.
	for _=1,3 do
		local east = tail.eastWest
		local along = if east then goal.x else goal.z
		local across = if east then goal.z else goal.x
		local here = if east then car.pos.x else car.pos.z
		local direct = math.abs(across-tail.street)<.5
		local corner = tail.via or (if direct then along else grid(along))
		local via
		if crossesTown(east,tail.street,here,corner) then
			local middle = if east then squareX else squareZ
			corner = if here<middle then middle-step else middle+step
			via = tail.street+(if across<tail.street then -step else step)
		elseif direct and not tail.via then
			return goal,false
		end
		local turn = if east then v(corner,0,tail.street) else v(tail.street,0,corner)
		if util.flat_distance(turn,car.pos)>5.5 then return turn,true end
		tail.eastWest,tail.street,tail.via = not east,corner,via
	end
	return goal,false
end

local function drive(car)
	local tail = car.tail
	local delta = util.flat(tail.goal-car.pos)
	local gap = vector.magnitude(delta)
	local speed = math.abs(car.speed)
	local turn = util.angle_diff(util.yaw_to(delta),car.yaw)
	if tail.park then return {brake=if speed>1 then 1 else 0,handbrake=1} end
	local pace = math.min(tail.limit,math.max(0,(tail.distance-7)*.85))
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

local function send(state,suspect,goal,eastWest)
	local fleet=state.fleet
	local axis = if eastWest then v(1,0,0) else v(0,0,1)
	local street = if eastWest then goal.z else goal.x
	local direction = if vector.dot(axis,util.forward(suspect.yaw or 0))<0 then -axis else axis
	for _,distance in {34,46,26,-34,-46,-26} do
		local p = goal-direction*distance
		if insideRing(p) or not clear(fleet,p) then continue end
		-- One fitted uniform is reserved even in a full city. Keep the
		-- previous ragdoll until the replacement actually needs its slot.
		if humans.room("constable")==0 then
			corpses.freeLook(state.population,fleet,"constable",0)
		end
		local car = mobility.add_car(fleet,p,util.yaw_to(goal-p),"pearl","sedan")
		car.badges=fleet.badges[2]
		car.auto = drive
		car.tail = {eastWest=eastWest,street=street}
		local cop=constable.spawn(car)
		if not cop then mobility.release_car(fleet,car); return end
		car.storyDriver=cop.actor
		fleet.internalAffairs={index=car.index,cop=cop,id=suspect.id}
		return car
	end
end

function affairs.recall(fleet)
	local unit = fleet.internalAffairs
	if not unit and not fleet.backupCar then return end
	local car = fleet.vehicles[unit and unit.index or fleet.backupCar]
	if unit then
		audio.stop(unit)
		constable.remove(unit.cop,car)
		if unit.body then world.remove(unit.body) end
	end
	if car and car.tail then
		cruiser.detach(car)
		mobility.release_car(fleet,car)
	end
	fleet.internalAffairs,fleet.backupCar,fleet.backupAt=nil,nil,nil
end

-- During the exit the walking collider waits at the kerb. Use the actual
-- animated position instead. The shoulder shot is locked once in custody.
function affairs.visit(state,visit)
	local unit=state.fleet.internalAffairs
	if not unit or not unit.pos or state.job.custody then return end
	local cop=unit.cop
	visit("constable",cop.actor,cop,cop.feet,cop.actor)
end

function affairs.down(state,cop,push,gibbed,point)
	local fleet=state.fleet
	local unit=fleet.internalAffairs
	if not unit or not unit.pos or unit.cop~=cop or cop.dead or state.job.custody then return false end
	if not gibbed and not humans.ragdoll_impact(cop.actor,point,push) then return false end
	cop.pos=cop.feet
	corpses.retain(state.population,fleet,cop,cop.actor,"constable",gibbed)
	local car=fleet.vehicles[unit.index]
	constable.remove(cop,car)
	world.remove(unit.body)
	-- Leave the parked cruiser in place while dispatch finds another unit.
	-- As with the getaway car, -1 reserves the empty driver's seat.
	if car then
		car.storyDriver=-1
		cruiser.update(car,false)
	end
	fleet.internalAffairs=nil
	fleet.backupCar,fleet.backupAt=unit.index,game.time()+6
	return true
end

local hip=v(0,.85,0)
local function route(unit,target)
	local delta=util.flat(target-unit.pos)
	local gap=vector.magnitude(delta)
	if gap<.02 then return util.ZERO end
	local dir=delta/gap
	-- A short feeler, then skirt the obstructed side until the direct
	-- path opens. Keep the chosen side when passing a parked car.
	local from=unit.pos+hip
	if not world.raycast(from,dir,math.min(gap,1.35)) then
		unit.side=nil
		return dir
	end
	for _,angle in {.65,1.25,1.72,2.2} do
		for _,sign in {unit.side or 1,-(unit.side or 1)} do
			local detour=dir*math.cos(angle)+v(dir.z,0,-dir.x)*(sign*math.sin(angle))
			if not world.raycast(from,detour,.93) then
				unit.side=sign
				return detour
			end
		end
	end
	return util.ZERO
end

local function onFoot(fleet,unit,suspect,dt)
	local car=suspect.vehicle and fleet.vehicles[suspect.vehicle]
	local target=suspect.pos
	if car then
		-- The officer must reach the occupied door of a stopped vehicle.
		target+=util.right(car.yaw)*(if car.passenger==suspect.id then 1.55 else -1.55)
	end
	local delta=target-unit.pos
	local gap=vector.magnitude(delta)
	local accessible=not (suspect.inAir or suspect.climb or suspect.inLift or suspect.impact
		or suspect.respawnIn or suspect.boardPose or suspect.floorId)
		and (not car or (car.kind=="car" and math.abs(car.speed)<.8))
	local reach=accessible and gap<1.17 and math.abs(delta.y)<.64
		and (gap<.01 or not world.raycast(unit.pos+hip,delta,gap))
	-- Rushing past the officer gives the player a chance to break contact.
	unit.grab=if reach then (unit.grab or 0)+dt else 0
	local goal=target
	local room=city.groundRoom(fleet.layout,suspect.building)
	if room and util.flat_distance(unit.pos,room.door)>1.1
		and not architecture.inside(room,unit.pos) then
		goal=room.door
	end
	local dir=if reach and gap<.81 then util.ZERO else route(unit,goal)
	local pace=math.min(4.7+.36*suspect.wanted,math.max(0,(gap-.76)*9))
	local before=unit.pos
	world.move(unit.body,dir*pace-v(0,3,0),dt)
	unit.pos=world.get(unit.body).pos-hip
	local speed=util.flat_distance(before,unit.pos)/dt
	local face=if reach then delta else dir
	if vector.magnitude(face)>.01 then
		unit.yaw=util.turn_towards(unit.yaw,math.atan2(face.x,face.z),dt*10)
	end
	constable.foot(unit.cop,unit.pos,unit.yaw,speed,reach)
	if unit.grab>=.38 then return target end
	unit.stuck=if speed<.25 and not reach and gap>2 then (unit.stuck or 0)+dt else 0
end

function affairs.tick(state,suspect,dt)
	local fleet=state.fleet
	if fleet.backupAt and game.time()<fleet.backupAt then return end
	local room=city.groundRoom(fleet.layout,suspect.building)
	local goal,eastWest,town=road(if room then room.door else suspect.pos)
	local footRange=if town then step+20 else 40
	local unit = fleet.internalAffairs
	if unit and unit.id~=suspect.id then affairs.recall(fleet); unit=nil end
	if util.flat_distance(suspect.pos,goal)>footRange+4 then affairs.recall(fleet); return end
	local car = unit and fleet.vehicles[unit.index]
	if not car then
		affairs.recall(fleet)
		car = send(state,suspect,goal,eastWest)
		if not car then return end
		unit = fleet.internalAffairs
	end
	cruiser.update(car,true)
	if car.wrecked or car.damage.disabled then affairs.recall(fleet); return end
	if unit.pos then
		if unit.exit then
			unit.exit+=dt/unit.duration
			constable.exit(unit.cop,car,unit.pos,unit.yaw,math.min(unit.exit,1))
			if unit.exit>=1 then unit.exit=nil end
			return
		end
		if util.flat_distance(unit.pos,suspect.pos)>footRange or (unit.stuck or 0)>5 then
			affairs.recall(fleet)
			return
		end
		return onFoot(fleet,unit,suspect,dt)
	end
	constable.seated(unit.cop,car)
	local tail = car.tail
	local gap=util.flat_distance(car.pos,suspect.pos)
	tail.distance,tail.limit=gap,15+2*suspect.wanted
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
	local slow=math.abs(car.speed)<1.9
	unit.stopped=if slow then (unit.stopped or 0)+dt else 0
	local canApproach=suspect.mode=="walk" or (suspect.mode~="fly" and suspect.speed<2)
	tail.park=canApproach and gap<14
	if canApproach and slow and (gap<16 or (gap<footRange and unit.stopped>1.3)) then
		local pos=mobility.exitAt(fleet,car,-1)
		if pos then
			tail.park=true
			local dir=suspect.pos-pos
			unit.pos,unit.yaw,unit.exit=pos,math.atan2(dir.x,dir.z),0
			unit.duration=constable.duration(car,pos)
			unit.body=world.spawn("cube",{pos=pos+hip,size=v(.56,1.7,.56),solid=false,visible=false,tag="patrol-officer"})
		end
	end
	unit.lost=if gap>135 then (unit.lost or 0)+dt else 0
	if unit.lost>3 or unit.stopped>5 then affairs.recall(fleet) end
end

return affairs
