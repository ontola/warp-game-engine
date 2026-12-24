local controller = require("kit/controller")
local station = require("station")
local parkour = require("parkour")
local boarding = require("boarding")
local cameraKit = require("kit/camera")
local panel = require("lift_panel")
local util = require("kit/util")
local city = require("world")
local cape = require("west-cape")
local models = require("vehicles")
local catalog = require("vehicle_catalog")
local detachment = require("detachment")
local weapons = require("weapon_catalog")
local v = vector.create
local mobility = {}
local HIP = v(0,.85,0)
local QUERY = { tag="city" }
local CABIN = { tag="lift" }
local BOARD = 3.7
local FAST = 2.0
local HAIL = 10

function mobility.add_car(m, pos, yaw, paint, modelId)
	local index=(m.lastCarId or #m.vehicles)+1
	local id = modelId or catalog.streetModel(index,m.layout.seed)
	local car = models.car(pos,yaw,index,paint,id)
	car.motorSound=catalog.models[id].motorSound
	if m.lastCarId then m.lastCarId=index end
	m.vehicles[index]=car
	return car
end

function mobility.new(layout)
	city.resetVehicles(layout)
	catalog.register()
	if layout.gripAreas then vehicles.grip_areas(layout.gripAreas) end
	models.prepareContacts()
	cape.installSolids(layout.cape)
	local m = {players={}, vehicles={}, layout=layout}
	for _, spawn in city.vehicle_spawns(layout) do
		if spawn.kind == "car" then
			local car=mobility.add_car(m,spawn.pos,spawn.yaw)
			if spawn.waitingDriver then m.waitingDriverCar=car.index end
		else
			local helicopter=models.helicopter(spawn.pos,spawn.yaw)
			helicopter.index=#m.vehicles+1
			table.insert(m.vehicles,helicopter)
		end
	end
	return m
end

-- Only ordinary circuit traffic has both an AI driver and that same
-- resident seated by the traffic cast. Never hail a story or crew vehicle.
local function civilian(car)
	return car.driverActor and car.driver and car.auto and car.storyDriver==car.driverActor
		and not (car.owner or car.passenger or car.storyPassenger or car.patrolLights
			or car.burnRemaining or car.damage.disabled)
end

local function nearest(m, p)
	local best, distance = nil, BOARD
	local hail, range = nil, HAIL
	for i, car in m.vehicles do
		if car.wrecked then continue end
		if car.kind=="helicopter" then
			if not car.grounded or (car.owner and (not car.turret or car.gunner)) then continue end
		elseif (car.owner and (car.passenger or car.storyPassenger)) or
			(car.storyDriver and car.storyDriver~=car.driverActor) then continue end
		local d = vector.magnitude(p.pos-car.pos)
		if m.layout.precinct and civilian(car) then
			if car.driver.evacuate or math.abs(p.pos.y-car.pos.y)>1.5 then continue end
			if d<range and d>.01 and not world.raycast(p.pos+HIP,car.pos-p.pos,d,QUERY) then
				hail,range=i,d
			end
			continue
		end
		if math.abs(car.speed)>FAST then continue end
		if car.kind=="helicopter" then
			local cabin=car.pos+util.forward(car.yaw)*(if car.owner then 1.67 else .66)*models.apacheScale
			local delta=p.pos-cabin
			d=vector.magnitude(v(math.abs(vector.dot(delta,util.right(car.yaw)))-models.apacheHull.x*.5,delta.y,vector.dot(delta,util.forward(car.yaw))))
		end
		if d < distance then best, distance = i, d end
	end
	-- Keep the usual enter/exit action at a parked car or a partner's door.
	if hail and (not best or range<distance) then return hail,true end
	return best,false
end

function mobility.join(m, id)
	if m.players[id] then return end
	local pos = city.spawn(m.layout,id)
	local yaw=0
	local atStation=m.layout.station and m.layout.precinct
	if atStation then
		pos,yaw=station.spawn(m.layout,id)
		world.set(m.layout.buildings[m.layout.station.room].shell,{solid=false})
	end
	local body = world.spawn("cube", {pos=pos+HIP, size=v(.64,1.7,.64), solid=false, visible=false, tag="walker"})
	local p = { id=id, body=body, pos=pos, yaw=yaw, view=yaw, pitch=if atStation then .18 else 0, speed=0, mode="walk", health=100,
		walk=controller.walker(body, {speed=3.8,accel=30,turn=11,step_height=.18}), cam=cameraKit.rig(id,{smooth=10}) }
	m.players[id] = p
	p.walk.yaw=yaw
	local i,confiscate = nearest(m,p)
	p.nearbyConfiscate=confiscate
	p.nearby = if i then m.vehicles[i].kind else nil
	p.nearbyModel = if i then m.vehicles[i].modelId else nil
	p.nearbyPassenger = i and p.nearby=="car" and m.vehicles[i].owner~=nil
end

function mobility.unseat(m,p,car,forced)
	if car.kind=="car" then
		if car.owner==p.id then
			local passenger=not car.wrecked and car.passenger and m.players[car.passenger]
			car.owner=if passenger then passenger.id else nil
			if passenger then
				passenger.mode,passenger.view,passenger.pitch="drive",car.yaw,0
				passenger.cam:snap()
			else
				models.releaseDriver(car,forced)
			end
		end
		car.passenger=nil
	elseif car.gunner==p.id then
		car.gunner=nil
	elseif car.owner==p.id then
		local nextPilot=car.gunner and m.players[car.gunner]
		car.owner,car.gunner=if nextPilot then nextPilot.id else nil,nil
		if nextPilot then
			nextPilot.flightRole,nextPilot.view,nextPilot.pitch="pilot",car.yaw,0
			nextPilot.cam:snap()
		end
	end
	p.vehicle,p.flightRole,p.mountPos,p.mountDir=nil,nil,nil,nil
	p.turretYaw,p.turretPitch,p.opticFov=nil,nil,nil
	p.sightYaw,p.sightPitch=nil,nil
end

-- Custody can start at a car door and end in a streamed office. Move
-- only this seat, returning the controls of a shared car to its passenger.
function mobility.relocate(m,p,pos,yaw,floorId,keepView)
	if p.vehicle then mobility.unseat(m,p,m.vehicles[p.vehicle]) end
	parkour.cancel(p)
	p.mode,p.pos,p.speed,p.floorId="walk",pos,0,floorId
	p.hailed,p.seatedPos,p.seatedYaw,p.donutTime=nil,nil,nil,nil
	p.yaw,p.view,p.pitch=yaw,yaw,.12
	p.walk.vel,p.walk.yaw,p.walk.grounded=util.ZERO,yaw,true
	p.previousFeet=nil
	world.place(p.body,pos+HIP,yaw)
	if not keepView then
		p.cam:snap()
		if camera.cut then camera.cut(p.id) end
	end
end

function mobility.leave(m, id)
	local p = m.players[id]
	if not p then return end
	if p.vehicle then mobility.unseat(m,p,m.vehicles[p.vehicle],true) end
	world.remove(p.body)
	m.players[id] = nil
end

function mobility.exitAt(m, car, side)
	if math.abs(car.speed)>FAST or (car.kind=="helicopter" and not car.grounded) then return nil end
	local right, forward = util.right(car.yaw), util.forward(car.yaw)
	local width = if car.kind=="car" then 1.62 else models.apacheHull.x*.5+.85
	local length = if car.kind=="car" then 3.3 else models.apacheHull.z*.5+.95
	right *= side or 1
	for _, delta in {right*width,-right*width,-forward*length,forward*length} do
		local pos = car.pos+delta
		local y = city.roof(m.layout,pos.x,pos.z,.34)
		if math.abs(y-car.pos.y)>1.15 or city.blocked(m.layout,pos.x,pos.z,.34,y) then continue end
		pos = util.with_y(pos,y+.02)
		local clear = true
		for _, other in m.vehicles do
			if other~=car and vector.magnitude(other.pos-pos)<2.3 then clear=false; break end
		end
		if clear then
			for _,seat in m.players do
				if seat.mode=="walk" and vector.magnitude(seat.pos-pos)<.75 then clear=false; break end
			end
		end
		if clear then return pos end
	end
	return nil
end

local function enter(m,p,car)
	if car.kind=="car" and car.owner then
		car.passenger=p.id
	elseif car.kind=="helicopter" and car.owner then
		car.gunner,p.flightRole=p.id,"gunner"
		p.turretYaw,p.turretPitch=0,-.17
	else
		car.owner,car.auto,car.driver,car.panic=p.id,nil,nil,nil
		if car.kind=="helicopter" and car.turret then p.flightRole="pilot" end
	end
	p.cam:snap()
	p.mode = if car.kind=="helicopter" then "fly" elseif car.passenger==p.id then "ride" else "drive"
	p.vehicle, p.nearby, p.view, p.pitch = car.index, nil, car.yaw, 0
	p.nearbyConfiscate,p.hailed=nil,nil
	parkour.cancel(p)
	boarding.start(m,p,car)
end

local function interact(m,p)
	if p.vehicle then
		local car = m.vehicles[p.vehicle]
		local pos = mobility.exitAt(m,car,if p.flightRole=="gunner" or p.mode=="drive" then -1 else 1)
		if pos then
			boarding.start(m,p,car,pos)
			mobility.unseat(m,p,car)
			p.mode="walk"
			p.cam:snap()
			p.pos, p.view, p.walk.yaw, p.speed = pos, car.yaw, car.yaw, 0
			p.walk.vel = util.ZERO
			world.place(p.body,pos+HIP,car.yaw)
		end
	else
		local i,confiscate = nearest(m,p)
		if i then
			local car = m.vehicles[i]
			if not car.owner and car.driverActor then
				local key=tostring(i)
				if confiscate then
					p.radio,p.radioUntil="POLICE! I NEED YOUR VEHICLE!",game.time()+3.6
					if math.abs(car.speed)>FAST or vector.magnitude(p.pos-car.pos)>BOARD then
						-- Traffic brakes in native physics and its normal exit routine
						-- walks the same driver to a clear side of the road.
						car.driver.evacuate=true
						m.drivers.people[key].escapeSource=p.pos
						p.hailed={index=i,untilTime=p.radioUntil}
						return
					end
				end
				if not m.drivers:dismount(key,true) then return end
				m.drivers.people[key].escapeSource=p.pos
			end
			enter(m,p,car)
		end
	end
end

-- A single press can complete a handover at walking distance. Once the
-- driver is out, a more distant car stays parked for ordinary boarding.
local function yielded(m,p)
	local order=p.hailed
	if not order then return false end
	local car=m.vehicles[order.index]
	if m.layout.precinct and car and not (car.owner or car.wrecked or car.burnRemaining or car.damage.disabled)
		and p.mode=="walk" and not (p.inAir or p.climb or p.impact or p.respawnIn) and game.time()<=order.untilTime then
		if car.driverActor then return false end
		if not (car.auto or car.storyDriver or car.storyPassenger) and math.abs(car.speed)<=FAST
			and vector.magnitude(p.pos-car.pos)<=BOARD then
			enter(m,p,car)
			return true
		end
	end
	p.hailed=nil
	return false
end

local function walk(m,p,inp,dt)
	p.view -= inp.look_x or 0
	p.pitch = math.clamp(p.pitch+(inp.look_y or 0),-.7,.35)
	p.walk.speed = if inp.held and inp.held.right_shoulder then 6.5 else 3.8
	parkour.walk(p,inp,dt,m.layout,m.vehicles)
	-- On foot the bottom face button belongs to traversal, including
	-- the held part after landing. Menus and lift controls run first.
	if inp.pressed then inp.pressed.south=false end
	if inp.held then inp.held.south=false end
end

local function cameraFor(p, inp, dt, layout)
	if p.bot then return end
	p.aiming=p.mode=="walk" and not p.impact and not p.traversing and inp.held~=nil and inp.held.aim==true
	if p.inLift then
		-- Keep a raised third-person view over the shoulder, sliding along
		-- the inner walls. The open doorway lets the boom follow us inside.
		local c=layout.towers[p.inLift].car
		local forward,right=util.forward(p.view),util.right(p.view)
		local eye=p.pos-forward*1.72+right*.62
		local entry=if c.open>.95 and math.abs(eye.x-c.x)<.8 then math.clamp(p.pos.z-c.z-.64,0,1) else 0
		eye=v(math.clamp(eye.x,c.x-1.53,c.x+1.53),c.y+2.10,
			math.clamp(eye.z,c.z-1.30,c.z+1.26+entry*2.35))
		local target=p.pos+forward*1.18+right*.48+v(0,1.40+1.9*math.sin(p.pitch),0)
		if panel.camera(p,c,eye,target) then return end
		p.cam:look(eye,target,dt,70)
		return
	end
	if p.panelNear then camera.set(p.id,{near=.05}); p.panelNear=nil end
	if p.flightRole=="gunner" and p.mountPos then
		-- A seat-local optics view follows the same pivot and axis used for the hit.
		local eye=p.mountPos+p.mountDir*.035
		local zoom=inp.held and inp.held.aim
		p.opticFov=util.damp(p.opticFov or 51,if zoom then 23 else 51,14,dt)
		p.cam:look(eye,eye+p.mountDir*24,0,p.opticFov)
		return
	end
	if p.aiming then
		local focus=p.pos+v(0,1.42,0)
		local forward=util.forward(p.view)
		local offset=-forward*1.45+util.right(p.view)*.46+v(0,.15,0)
		local hit=world.raycast(focus,offset,vector.magnitude(offset),QUERY)
		local eye=if hit then focus+vector.normalize(offset)*math.max(.12,hit.distance-.14) else focus+offset
		local ray=forward*math.cos(p.pitch)+v(0,math.sin(p.pitch),0)
		p.cam:look(eye,eye+ray*15,dt,weapons.get(p.weapon,p).aimFov or 49)
		return
	end
	local passenger = p.mode=="ride"
	local drive, fly = p.mode=="drive" or passenger, p.mode=="fly"
	local doorBlend = p.doorBlend or 0
	local h, d = 2.7-.65*doorBlend, 4.3-1.6*doorBlend
	if drive or fly then
		local follow = if passenger then p.vehicleTurn or 0 else util.angle_diff(p.yaw,p.view)*(1-math.exp(-5*dt))
		p.view += follow - (if drive then inp.look_x or 0 else 0)
		p.pitch = math.clamp((if passenger then p.pitch else util.damp(p.pitch,0,1.7,dt))+(if drive then inp.look_y or 0 else 0),-.55,.20)
		h, d = if drive then 3.2 else 5.0*models.apacheScale, if drive then 6.8 else 10*models.apacheScale
	end
	local target = if p.impact and p.impact.hips then p.impact.hips
		else (if passenger then p.seatedPos else p.pos) + v(0,if fly then 1.5*models.apacheScale elseif drive then 1.05 else 1.33,0)
	local offset = -util.forward(p.view)*d + v(0,h-(target.y-p.pos.y)-d*math.sin(p.pitch),0)
	if p.boardPose then target,offset=boarding.camera(p,target,offset) end
	local hit = world.raycast(target,offset,vector.magnitude(offset)+.2,QUERY)
	if p.building or p.floorId then
		local cab = world.raycast(target,offset,vector.magnitude(offset)+.2,CABIN)
		if cab and (not hit or cab.distance<hit.distance) then hit=cab end
	end
	local cam = target+offset
	if hit then
		cam = target+vector.normalize(offset)*math.max(.18,hit.distance-.23)
		p.cam:snap()
	end
	-- A pursuit pulls the lens wide with speed and lets the road through.
	p.heat=util.damp(p.heat or 0,if drive then p.chaseHeat or 0 else 0,2.2,dt)
	local heat=p.heat
	p.cam:look(cam,target,dt,if fly then 65 elseif drive then 62+15*heat else 58)
	if heat>.05 then
		local t=game.time()
		local k=.028*heat*heat
		local jolt=v(math.sin(t*31)+.6*math.sin(t*53+1),math.sin(t*37+2)+.6*math.sin(t*61),0)*k
		local eye,aim=p.cam.pos,p.cam.target
		camera.set(p.id,{pos=eye+jolt*.35,target=aim+jolt})
	end
end

-- A story car currently driven by a player belongs to that player until
-- they get out. Other mission-owned cars can be removed immediately.
function mobility.release_car(m,car)
	if car.owner then car.releaseWhenEmpty=true; return end
	models.stopMotor(car)
	vehicles.remove(car.native)
	world.remove(car.body)
	m.vehicles[car.index]=nil
end

function mobility.tick(m,dt,input)
	local ids = {}
	for id in m.players do table.insert(ids,id) end
	table.sort(ids)
	-- A simultaneous request for the last seat is resolved by stable player ID.
	for _,id in ids do
		local p, inp = m.players[id], input[id] or {}
		p.pistolCooldown=math.max(0,(p.pistolCooldown or 0)-dt)
		-- A seated character's root is under the cushion, inside the chair
		-- collider. Resume walking only once the player is in the aisle.
		if p.donutBreak then continue end
		local boarded=yielded(m,p)
		if not p.impact and not p.respawnIn then
			if not boarded and not p.climb and not p.inAir and inp.pressed and inp.pressed.north then interact(m,p) end
			if not p.vehicle then walk(m,p,inp,dt) end
		else
			parkour.cancel(p)
		end
	end
	for _, car in m.vehicles do
		car.prevPos, car.prevYaw = car.pos, car.yaw
		local inp = if car.owner then input[car.owner] or {} else nil
		if car.kind=="car" then
			if inp and inp.pressed and inp.pressed.up then models.setAssists(car,not car.assists) end
			local controls = if car.auto then car.auto(car,dt) else models.drive(inp)
			controls=models.damagedControls(car,controls)
			if controls or car.wasDriven then vehicles.drive(car.native,controls) end
			car.wasDriven = controls~=nil
			car.throttle = if controls then controls.throttle or 0 else 0
			if controls then car.active=true end
		elseif car.owner or not car.grounded then models.fly(car,inp,dt,city) end
	end
	-- Cars far from every player touch the ground with rays (cheaper).
	local near={}
	for _,id in ids do table.insert(near,m.players[id].pos) end
	vehicles.detail(near)
	vehicles.step(dt)
	local contacts=vehicles.impacts()
	for _, car in m.vehicles do
		if car.kind=="car" then
			if car.active then models.sync(car) end
			local contact=contacts[car.native]
			if contact then
				if car.driver and contact.deltaV>=3 and (car.panic or (car.driver.slowdownUntil or 0)>game.time()) then
					-- A crash near the end of a panic can leave the driver pinned
					-- after gunfire stops. Give them time to escape on foot.
					car.driver.crashWatchUntil=game.time()+7
				end
				models.hit(car,contact.point,math.clamp((contact.deltaV-1.2)/14,0,1))
			end
		end
		if car.releaseWhenEmpty and not car.owner then mobility.release_car(m,car) end
	end
	detachment.tick(m,dt)
	models.streamDamage(m,dt)
	for _,id in ids do
		local p = m.players[id]
		p.cushion=nil
		if p.vehicle then
			local car = m.vehicles[p.vehicle]
			p.pos, p.yaw, p.speed = car.pos, car.yaw, math.abs(car.speed)
			if p.mode=="drive" or p.mode=="ride" then
				p.seatedPos,p.seatedYaw,p.cushion=models.seat(car,if p.mode=="ride" then 1 else -1,true)
				p.vehicleTurn=util.angle_diff(car.yaw,car.prevYaw)
			elseif p.flightRole then
				local gunner=p.flightRole=="gunner"
				local anchor=if gunner then car.gunnerSeat else car.pilotSeat
				p.seatedPos=world.get(anchor).world_pos-v(0,1,0)
				p.seatedYaw=car.yaw+math.pi
				if gunner then models.aimTurret(car,p,input[id] or {}) else models.aimRocket(car,p) end
			else p.seatedPos,p.seatedYaw=nil,nil end
		elseif p.donutBreak then
			p.seatedPos,p.seatedYaw=p.pos,0
		elseif not p.impact and not p.respawnIn then
			p.seatedPos,p.seatedYaw=nil,nil
			local i,confiscate = nearest(m,p)
			p.nearbyConfiscate=confiscate
			p.nearby = if i then m.vehicles[i].kind else nil
			p.nearbyModel = if i then m.vehicles[i].modelId else nil
			p.nearbyPassenger=i and p.nearby=="car" and m.vehicles[i].owner~=nil
			p.nearbyGunner=i and p.nearby=="helicopter" and m.vehicles[i].owner~=nil
		end
	end
	boarding.tick(m,dt)
	for _,p in m.players do
		p.traversing=p.climb~=nil or p.inAir or (p.landTime or 0)>0 or p.boardPose~=nil
	end
end

-- Raycast after streaming, including the first frame out of the lift.
function mobility.cameras(m,dt,input)
	for id,p in m.players do
		if not p.donutBreak then cameraFor(p,input[id] or {},dt,m.layout) end
	end
end

return mobility
