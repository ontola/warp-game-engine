-- One live dispatch for all seats. Street calls borrow the existing
-- pedestrians and traffic. They never add a second simulation of the city.
local scene=require("street_scene")
local success=require("objective_success")
local shots=require("mission_shots")
local calls={warm=scene.warm}
local list={
	{"snatch","Street robbery"}, {"speed","Speeding"}, {"graffiti","Graffiti"},
	{"shop","Shop robbery"}, {"parking","Illegal parking"}, {"fight","Street fight"},
	{"stolen","Stolen car"}, {"deal","Drug deal"}, {"reckless","Reckless driving"},
	{"movie","Movie piracy"},
}
local function schedule(state,dt)
	local job=state.job
	if not job.nextCall then job.nextCall=22 end
	-- Keep the first incident for when an officer reaches the street.
	if not job.callIndex then
		local outside=false
		for _,p in state.fleet.players do if not p.bot and not p.building then outside=true; break end end
		if not outside and job.nextCall>0 then return end
	end
	job.nextCall-=dt
	if job.nextCall>0 then return end
	local seat
	for _,p in state.fleet.players do
		if not (p.bot or p.inLift or p.respawnIn or p.mode=="fly") and (not p.building or p.building==state.city.station.room)
			and (not seat or (seat.building and not p.building) or (seat.building==p.building and p.id<seat.id)) then seat=p end
	end
	if not seat then job.nextCall=3; return end
	local index=job.callIndex or 1
	local kind,label=list[index][1],list[index][2]
	local event
	if kind=="speed" or kind=="stolen" or kind=="reckless" or kind=="parking" then
		local park=kind=="parking"
		local best,distance
		for i,car in state.fleet.vehicles do
			if car.kind~="car" or car.owner or car.passenger or car.wrecked or car.escape or car.tail or car.patrolLights
				or car.storyPassenger or car.burnRemaining or (car.damage and car.damage.disabled) then continue end
			if park then
				if car.auto or car.storyDriver or car.driverActor or car.ticket or math.abs(car.speed)>.35 then continue end
			elseif not (car.auto and car.driverActor and car.driver) or car.driver.evacuate then continue end
			local d=vector.magnitude(car.pos-seat.pos)
			if not distance or d<distance or (d==distance and i<best.index) then best,distance=car,d end
		end
		if best then
			event={car=best,park=park,progress=0,pos=best.pos}
			if not park then
				-- Keep the actual driver, even when a hit releases the seat
				-- before combat reports who was stopped.
				event.driver=state.fleet.drivers.people[tostring(best.index)]
				event.pace=best.driver.pace
				best.driver.pace=if kind=="reckless" then 13 else 18
				best.driver.weaving=kind=="reckless"
			end
		end
	else
		event=scene.start(state,kind,seat)
		if event then
			local c=event.suspect
			event.old,event.pos=c.offense,c.pos
			c.offense=label
		end
	end
	-- A missing candidate should never stall the rest of the rotation.
	job.callIndex=index%#list+1
	if not event then job.nextCall=4; return end
	event.kind,event.label,event.left=kind,label,165
	job.call=event
	-- Average five minutes between calls, independent of simulation FPS.
	job.nextCall=270+(state.population.seed+index*47)%61
	sound.play("dispatch",{db=-7})
	-- The camera feed introduces each kind of incident once. Later calls of
	-- that kind stay on the radio, so nobody sits through the same cutaway.
	job.seenCalls=job.seenCalls or {}
	if not job.seenCalls[kind] and shots.streetCall(state,event)>0 then job.seenCalls[kind]=true end
end

function calls.stop(state)
	local job=state.job
	local e=job.call
	if not e then return end
	if e.suspect then
		e.suspect.offense=e.old
		if not e.fleeing then scene.stop(e,state) end
	elseif e.car.driver and e.pace then
		e.car.driver.pace,e.car.driver.weaving=e.pace,nil
	end
	job.call=nil
end

function calls.tick(state,dt)
	local job=state.job
	local e=job.call
	if not e then schedule(state,dt); return end
	e.left-=dt
	job.nextCall-=dt
	local solved,invalid
	if e.suspect then
		local c=e.suspect
		solved=c.bookedUntil~=nil
		invalid=c.dead or not c.active
		if not solved and not invalid then
			-- A startled or fallen suspect stops acting out the scene, but
			-- stays on dispatch while they run or get back up.
			if not e.fleeing and (c.panic or c.impact) then
				scene.stop(e,state)
				e.fleeing=true
			end
			if not e.fleeing then invalid=not scene.tick(e,state,dt) end
			e.pos=c.pos
		end
	else
		local car=e.car
		e.pos=car.pos
		invalid=car.wrecked or state.fleet.vehicles[car.index]~=car or (e.driver and e.driver.dead)
		if e.park then
			solved=car.ticket
			invalid=invalid or car.owner
		else
			solved=car.owner~=nil
			if not solved and not invalid then
				local near=false
				for _,p in state.fleet.players do
					if not p.bot and (p.mode=="drive" or p.mode=="fly") and vector.magnitude(p.pos-car.pos)<24 then near=true; break end
				end
				e.progress=math.clamp(e.progress+dt*(if near then .25 else -.12),0,1)
				if e.progress>=1 then
					if car.driver then car.driver.evacuate=true end
					solved=true
				end
			end
		end
	end
	if solved then
		if not e.suspect then job.ledger.solved+=1 end
		job.ledger.calls+=1
		success.mark(job,string.upper(e.label).."   /   CLOSED")
		sound.play("dispatch",{db=-8})
	end
	if solved or invalid or e.left<=0 then calls.stop(state) end
end

return calls
