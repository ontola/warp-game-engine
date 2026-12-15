-- Local seat health belongs to this play session. There is no queue of past
-- wrecks to replay when a player rejoins or returns to the street.
local mobility = require("mobility")
local city = require("world")
local sidewalk = require("sidewalk")
local v = vector.create
local health = {}
local FULL, RETURN_DELAY = 100, 2.5

local function retire(state,p)
	local fleet, avatars = state.fleet, state.population.avatars
	if p.vehicle then mobility.unseat(fleet,p,fleet.vehicles[p.vehicle],true) end
	if avatars[p.id] then
		if p.impact then
			-- A fallen walker may still own a ragdoll. Release that rig before
			-- the ordinary avatar pool refits this seat.
			humans.remove(avatars[p.id])
			avatars[p.id]=nil
		else
			humans.set(avatars[p.id],{visible=false})
		end
	end
	p.impact,p.externalPose,p.previousFeet=nil,nil,nil
	p.seatedPos,p.seatedYaw,p.nearby,p.aiming=nil,nil,nil,nil
	p.speed,p.walk.vel=0,v(0,0,0)
	p.mode,p.respawnIn="respawn",RETURN_DELAY
end

-- Called only by the car's successful, one-shot transition to a wreck.
-- Snapshot both seats before releasing either. Someone who stepped out on
-- this very tick is already on foot and receives only distance falloff.
function health.wreck(state,car,center,radius,blocked)
	local driver,passenger=car.owner,car.passenger
	for id,p in state.fleet.players do
		-- The arrest has taken control of this seat until the hearing.
		-- A wreck near the curb cannot start a second relocation.
		if p.respawnIn or p.cuffed then continue end
		if p.vehicle==car.index and (id==driver or id==passenger) then
			p.health=0
		else
			local contact=(p.seatedPos or p.pos)+v(0,if p.seatedPos then .625 else .97,0)
			local delta=contact-center
			local distance=vector.magnitude(delta)
			if distance>=radius or blocked(state.fleet,center,delta,distance,nil,car) then continue end
			p.health=math.max(0,(p.health or FULL)-FULL*(1-distance/radius)^2)
		end
		if p.health<=0 then retire(state,p) end
	end
end

-- The original kerb can have acquired a parked car or another player.
-- Try the other ordinary crew starts before returning to that spot.
local function returning(state,id)
	local first=city.spawn(state.city,id)
	for i=-1,3 do
		local spot=if i<0 then first else sidewalk.start((id+i)%4)
		local clear=not city.blocked(state.city,spot.x,spot.z,.4,spot.y)
		for _,car in state.fleet.vehicles do
			local limit=if car.kind=="helicopter" then 6 else 2.45
			if vector.magnitude(spot-car.pos)<limit then clear=false; break end
		end
		for other,seat in state.fleet.players do
			if other~=id and not seat.respawnIn and vector.magnitude(spot-seat.pos)<.85 then clear=false end
		end
		if clear then return spot end
	end
	return first
end

function health.tick(state,dt)
	for id,p in state.fleet.players do
		if not p.respawnIn then continue end
		p.respawnIn-=dt
		if p.respawnIn>0 then continue end
		p.pos=returning(state,id)
		p.yaw,p.view,p.pitch,p.walk.yaw=0,0,0,0
		p.mode,p.health,p.respawnIn="walk",FULL,nil
		p.previousFeet,p.floorId,p.walk.query=nil,nil,nil
		world.place(p.body,p.pos+v(0,.85,0),0)
		p.cam:snap()
	end
end

return health
